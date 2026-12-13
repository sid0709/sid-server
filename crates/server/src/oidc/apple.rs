//! Sign in with Apple's own tokens (`docs/federated-sign-in.md` 4.9). Apple asks that deleting an account made with Sign
//! in with Apple revokes the tokens Apple gave for it. So the app sends the authorization code with the ID token; the
//! server trades it for a refresh token with a client secret it signs with Sid's Sign in with Apple key, keeps that
//! token with the identity, and revokes it when the identity or its account goes. Nothing else uses the token.
//!
//! Without a key (`SID_APPLE_TEAM_ID`, `SID_APPLE_KEY_ID`, `SID_APPLE_KEY_FILE`) sign-in still works; nothing is traded
//! or revoked, and the server says so once at start.

use std::time::Duration;

use base64::{
    Engine as _,
    engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD},
};
use bytes::Bytes;
use http_body_util::{BodyExt as _, Full, Limited};
use hyper::{Request, header};
use hyper_rustls::{HttpsConnector, HttpsConnectorBuilder};
use hyper_util::{
    client::legacy::{Client, connect::HttpConnector},
    rt::TokioExecutor,
};
use ring::{
    rand::SystemRandom,
    signature::{ECDSA_P256_SHA256_FIXED_SIGNING, EcdsaKeyPair},
};
use serde::Deserialize;
use zeroize::Zeroizing;

/// Apple's address for both calls.
pub const APPLE: &str = "https://appleid.apple.com";
const TIMEOUT: Duration = Duration::from_secs(10);
const MAX_BODY: usize = 64 * 1024;
/// How long a client secret is good for (Apple allows up to six months; each call signs a new one).
const SECRET_SECONDS: u64 = 300;

/// A token a provider gave for an identity. Never printed: `Debug` hides it.
#[derive(Clone, PartialEq, Eq)]
pub struct ProviderToken(pub String);

impl std::fmt::Debug for ProviderToken {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("ProviderToken(..)")
    }
}

/// Sid's Sign in with Apple key, from the configuration.
#[derive(Clone)]
pub struct AppleKeyConfig {
    pub team_id: String,
    pub key_id: String,
    /// The key file Apple gave (`AuthKey_<id>.p8`): PKCS #8, in PEM.
    pub pem: Zeroizing<String>,
}

impl std::fmt::Debug for AppleKeyConfig {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AppleKeyConfig")
            .field("team_id", &self.team_id)
            .field("key_id", &self.key_id)
            .finish_non_exhaustive()
    }
}

struct AppleKey {
    team_id: String,
    key_id: String,
    pair: EcdsaKeyPair,
}

type HttpsClient = Client<HttpsConnector<HttpConnector>, Full<Bytes>>;

/// Trades Apple's authorization codes for refresh tokens and revokes them.
pub struct AppleTokens {
    key: Option<AppleKey>,
    base: String,
    client: HttpsClient,
    random: SystemRandom,
}

#[derive(Deserialize)]
struct TokenAnswer {
    #[serde(default)]
    refresh_token: Option<String>,
}

impl AppleTokens {
    /// `base` is Apple's address; a test gives a loopback one, which may be plain HTTP.
    pub fn new(key: Option<&AppleKeyConfig>, base: &str) -> Result<Self, String> {
        let key = key.map(load_key).transpose()?;
        #[allow(deprecated)]
        let provider = rustls::crypto::ring::default_provider();
        let builder = HttpsConnectorBuilder::new()
            .with_provider_and_webpki_roots(provider)
            .map_err(|error| error.to_string())?;
        let loopback =
            base.starts_with("http://127.0.0.1:") || base.starts_with("http://localhost:");
        let https = if loopback {
            builder.https_or_http().enable_all_versions().build()
        } else {
            builder.https_only().enable_all_versions().build()
        };
        Ok(Self {
            key,
            base: base.trim_end_matches('/').to_owned(),
            client: Client::builder(TokioExecutor::new()).build(https),
            random: SystemRandom::new(),
        })
    }

    /// Whether codes can be traded and tokens revoked.
    pub fn enabled(&self) -> bool {
        self.key.is_some()
    }

    /// The refresh token for an authorization code the app had with its ID token, or none (no key, or Apple refused):
    /// sign-in goes on either way.
    pub async fn exchange(&self, client_id: &str, code: &str, now: u64) -> Option<ProviderToken> {
        let secret = self.client_secret(client_id, now)?;
        let answer = self
            .post(
                "/auth/token",
                &[
                    ("client_id", client_id),
                    ("client_secret", &secret),
                    ("code", code),
                    ("grant_type", "authorization_code"),
                ],
            )
            .await;
        let body = match answer {
            Ok((200, body)) => body,
            Ok((status, _)) => {
                tracing::warn!(status, "Apple refused an authorization code");
                return None;
            }
            Err(error) => {
                tracing::warn!(%error, "Apple could not be reached to trade a code");
                return None;
            }
        };
        serde_json::from_slice::<TokenAnswer>(&body)
            .ok()
            .and_then(|answer| answer.refresh_token)
            .filter(|token| !token.is_empty() && token.len() <= 4096)
            .map(ProviderToken)
    }

    /// Revokes a refresh token. True when Apple took it (it answers 200 for a token it no longer knows, too).
    pub async fn revoke(&self, client_id: &str, token: &ProviderToken, now: u64) -> bool {
        let Some(secret) = self.client_secret(client_id, now) else {
            return false;
        };
        let answer = self
            .post(
                "/auth/revoke",
                &[
                    ("client_id", client_id),
                    ("client_secret", &secret),
                    ("token", &token.0),
                    ("token_type_hint", "refresh_token"),
                ],
            )
            .await;
        match answer {
            Ok((200, _)) => true,
            Ok((status, _)) => {
                tracing::warn!(status, "Apple refused to revoke a token");
                false
            }
            Err(error) => {
                tracing::warn!(%error, "Apple could not be reached to revoke a token");
                false
            }
        }
    }

    /// The client secret of a call (RFC 7523 JWT, ES256, signed with Sid's key), or none without a key.
    fn client_secret(&self, client_id: &str, now: u64) -> Option<Zeroizing<String>> {
        let key = self.key.as_ref()?;
        let header = serde_json::json!({ "alg": "ES256", "kid": key.key_id });
        let claims = serde_json::json!({
            "iss": key.team_id,
            "iat": now,
            "exp": now + SECRET_SECONDS,
            "aud": APPLE,
            "sub": client_id,
        });
        let input = format!(
            "{}.{}",
            URL_SAFE_NO_PAD.encode(header.to_string()),
            URL_SAFE_NO_PAD.encode(claims.to_string())
        );
        let signature = key.pair.sign(&self.random, input.as_bytes()).ok()?;
        Some(Zeroizing::new(format!(
            "{input}.{}",
            URL_SAFE_NO_PAD.encode(signature.as_ref())
        )))
    }

    async fn post(&self, path: &str, form: &[(&str, &str)]) -> Result<(u16, Vec<u8>), String> {
        let body = Zeroizing::new(
            form_urlencoded::Serializer::new(String::new())
                .extend_pairs(form)
                .finish(),
        );
        let request = Request::post(format!("{}{path}", self.base))
            .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
            .header(header::ACCEPT, "application/json")
            .body(Full::new(Bytes::from(body.as_bytes().to_vec())))
            .map_err(|error| error.to_string())?;
        let response = tokio::time::timeout(TIMEOUT, self.client.request(request))
            .await
            .map_err(|_| "timed out".to_owned())?
            .map_err(|error| error.to_string())?;
        let status = response.status().as_u16();
        let body = tokio::time::timeout(
            TIMEOUT,
            Limited::new(response.into_body(), MAX_BODY).collect(),
        )
        .await
        .map_err(|_| "timed out".to_owned())?
        .map_err(|error| error.to_string())?
        .to_bytes()
        .to_vec();
        Ok((status, body))
    }
}

fn load_key(config: &AppleKeyConfig) -> Result<AppleKey, String> {
    let base64: String = config
        .pem
        .lines()
        .filter(|line| !line.starts_with("-----"))
        .map(str::trim)
        .collect();
    let der = Zeroizing::new(
        STANDARD
            .decode(base64.as_bytes())
            .map_err(|_| "the Sign in with Apple key is not PEM".to_owned())?,
    );
    let pair =
        EcdsaKeyPair::from_pkcs8(&ECDSA_P256_SHA256_FIXED_SIGNING, &der, &SystemRandom::new())
            .map_err(|_| "the Sign in with Apple key is not a P-256 PKCS #8 key".to_owned())?;
    Ok(AppleKey {
        team_id: config.team_id.clone(),
        key_id: config.key_id.clone(),
        pair,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::oidc::testing::apple_key as test_key;
    use ring::signature::{ECDSA_P256_SHA256_FIXED, UnparsedPublicKey};

    #[test]
    fn the_client_secret_is_an_es256_jwt_for_apple_signed_with_sids_key() {
        let (config, public) = test_key();
        let tokens = AppleTokens::new(Some(&config), APPLE).unwrap();
        let secret = tokens
            .client_secret("org.sid.browser", 1_800_000_000)
            .unwrap();
        let parts: Vec<&str> = secret.split('.').collect();
        assert_eq!(parts.len(), 3);
        let header: serde_json::Value =
            serde_json::from_slice(&URL_SAFE_NO_PAD.decode(parts[0]).unwrap()).unwrap();
        let claims: serde_json::Value =
            serde_json::from_slice(&URL_SAFE_NO_PAD.decode(parts[1]).unwrap()).unwrap();
        assert_eq!(header["alg"], "ES256");
        assert_eq!(header["kid"], "KEY1234567");
        assert_eq!(claims["iss"], "TEAM123456");
        assert_eq!(claims["sub"], "org.sid.browser");
        assert_eq!(claims["aud"], APPLE);
        assert_eq!(claims["exp"], 1_800_000_000_u64 + SECRET_SECONDS);
        let signed = format!("{}.{}", parts[0], parts[1]);
        UnparsedPublicKey::new(&ECDSA_P256_SHA256_FIXED, &public)
            .verify(
                signed.as_bytes(),
                &URL_SAFE_NO_PAD.decode(parts[2]).unwrap(),
            )
            .expect("signed with the key");
    }

    #[test]
    fn without_a_key_nothing_is_signed_and_a_bad_key_is_refused() {
        let none = AppleTokens::new(None, APPLE).unwrap();
        assert!(!none.enabled());
        assert!(none.client_secret("org.sid.browser", 1).is_none());
        let bad = AppleKeyConfig {
            team_id: "T".into(),
            key_id: "K".into(),
            pem: Zeroizing::new(
                "-----BEGIN PRIVATE KEY-----\nAAAA\n-----END PRIVATE KEY-----".into(),
            ),
        };
        assert!(AppleTokens::new(Some(&bad), APPLE).is_err());
        assert_eq!(
            format!("{:?}", ProviderToken("secret".into())),
            "ProviderToken(..)"
        );
    }
}
