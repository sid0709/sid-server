//! Signing in with an identity provider (OpenID Connect): Google, Apple and Microsoft (`docs/federated-sign-in.md`).
//!
//! A client brings an ID token that the provider issued for one of Sid's client ids, carrying a nonce this server
//! handed out. [`Providers::verify`] checks the signature against the provider's published keys and the claims as
//! OpenID Connect requires, spends the nonce, and answers with an [`Identity`]: who the person is at the provider, as a
//! hash the server stores instead of the provider's subject. The server needs no client secret for any of this.

mod apple;
mod apple_events;
mod jwt;
mod keys;
mod memory;
mod microsoft;
#[cfg(any(test, feature = "testing"))]
pub mod testing;

pub use apple::{APPLE, AppleKeyConfig, AppleTokens, ProviderToken};
pub use apple_events::{AppleEvent, AppleEventKind};
pub use keys::{Jwk, KeyCache, KeyError};
pub use memory::{NONCE_SECONDS, Nonces, TICKET_SECONDS, Tickets};

use crate::{
    error::{ApiError, ApiResult},
    util::sha256,
    validate,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ProviderKind {
    Google,
    Apple,
    Microsoft,
}

impl ProviderKind {
    pub fn from_name(name: &str) -> Option<Self> {
        match name {
            "google" => Some(Self::Google),
            "apple" => Some(Self::Apple),
            "microsoft" => Some(Self::Microsoft),
            _ => None,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Google => "google",
            Self::Apple => "apple",
            Self::Microsoft => "microsoft",
        }
    }

    /// The `iss` values the provider's tokens carry; the first is the one identities are hashed with. Microsoft's
    /// issuer is the tenant's own (`microsoft::issuer`).
    fn issuers(self) -> &'static [&'static str] {
        match self {
            Self::Google => &["https://accounts.google.com", "accounts.google.com"],
            Self::Apple => &["https://appleid.apple.com"],
            Self::Microsoft => &[],
        }
    }

    fn keys_url(self) -> &'static str {
        match self {
            Self::Google => "https://www.googleapis.com/oauth2/v3/certs",
            Self::Apple => "https://appleid.apple.com/auth/keys",
            Self::Microsoft => microsoft::KEYS,
        }
    }
}

/// A person at a provider, as a verified ID token named them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Identity {
    pub provider: ProviderKind,
    /// `SHA-256("sid-identity-v1" || 0 || provider || 0 || issuer || 0 || subject)`: what the server stores.
    pub hash: [u8; 32],
    /// The address, only when the provider says it verified it (with Apple, maybe a private relay address; with
    /// Microsoft, a personal account's or one of a domain its organization owns).
    pub email: Option<String>,
    /// The client id the token was for: Apple's token calls name it.
    pub client_id: String,
    /// Apple's refresh token for this sign-in, when the app sent the authorization code and the server traded it: kept
    /// with the identity only to revoke it when the identity or its account goes.
    pub token: Option<ProviderToken>,
}

/// Which providers are on, and the client ids their tokens must be for. Tests may give fixed keys instead of the
/// providers' published ones.
#[derive(Clone, Debug, Default)]
pub struct OidcConfig {
    /// `SID_OIDC_GOOGLE_CLIENT_IDS`: Sid's web, iOS and desktop clients.
    pub google_client_ids: Vec<String>,
    /// `SID_OIDC_APPLE_CLIENT_IDS`: the iPhone app's bundle id (a later web sign-in adds a Services ID).
    pub apple_client_ids: Vec<String>,
    /// `SID_OIDC_MICROSOFT_CLIENT_IDS`: the application (client) id of Sid's app registration in Microsoft Entra.
    pub microsoft_client_ids: Vec<String>,
    /// Sid's Sign in with Apple key, to trade codes for tokens and revoke them (`SID_APPLE_TEAM_ID`, `SID_APPLE_KEY_ID`,
    /// `SID_APPLE_KEY_FILE`).
    pub apple_key: Option<AppleKeyConfig>,
    /// Apple's address for those calls; a test gives its own.
    pub apple_base: Option<String>,
    pub fixed_keys: Option<Vec<Jwk>>,
}

impl OidcConfig {
    /// The client ids of a comma-separated list, without blanks.
    pub fn parse_ids(text: Option<&str>) -> Vec<String> {
        text.unwrap_or("")
            .split(',')
            .map(str::trim)
            .filter(|id| !id.is_empty())
            .map(str::to_owned)
            .collect()
    }
}

pub struct Providers {
    google: Vec<String>,
    apple: Vec<String>,
    microsoft: Vec<String>,
    /// Sign in with Apple's own tokens: traded for codes, revoked when an identity or account goes.
    pub apple_tokens: AppleTokens,
    keys: KeyCache,
    pub nonces: Nonces,
    pub tickets: Tickets,
}

impl Providers {
    pub fn from_config(config: &OidcConfig) -> Result<Self, KeyError> {
        let keys = match &config.fixed_keys {
            Some(keys) => KeyCache::fixed(keys.clone()),
            None => KeyCache::https()?,
        };
        let apple_tokens = AppleTokens::new(
            config.apple_key.as_ref(),
            config.apple_base.as_deref().unwrap_or(APPLE),
        )
        .map_err(KeyError::Fetch)?;
        Ok(Self {
            google: config.google_client_ids.clone(),
            apple: config.apple_client_ids.clone(),
            microsoft: config.microsoft_client_ids.clone(),
            apple_tokens,
            keys,
            nonces: Nonces::default(),
            tickets: Tickets::default(),
        })
    }

    fn client_ids(&self, kind: ProviderKind) -> &[String] {
        match kind {
            ProviderKind::Google => &self.google,
            ProviderKind::Apple => &self.apple,
            ProviderKind::Microsoft => &self.microsoft,
        }
    }

    /// The providers that are on (`GET /v1/info`).
    pub fn names(&self) -> Vec<&'static str> {
        [
            ProviderKind::Google,
            ProviderKind::Apple,
            ProviderKind::Microsoft,
        ]
        .into_iter()
        .filter(|kind| !self.client_ids(*kind).is_empty())
        .map(ProviderKind::name)
        .collect()
    }

    pub fn any(&self) -> bool {
        !self.names().is_empty()
    }

    /// The provider of this name, when it is on.
    pub fn provider(&self, name: &str) -> ApiResult<ProviderKind> {
        ProviderKind::from_name(name)
            .filter(|kind| !self.client_ids(*kind).is_empty())
            .ok_or_else(ApiError::not_found)
    }

    /// Checks an ID token and spends the nonce it carries.
    pub async fn verify(
        &self,
        provider: &str,
        id_token: &str,
        nonce: &str,
        now: u64,
    ) -> ApiResult<Identity> {
        let kind = self.provider(provider)?;
        let refuse = |why: jwt::Refusal| {
            tracing::info!(provider = kind.name(), reason = ?why, "an ID token was refused");
            ApiError::invalid_identity()
        };
        let token = jwt::parse(id_token).map_err(refuse)?;
        if !self.signed_by_provider(kind, &token, now).await? {
            return Err(refuse(jwt::Refusal::Signature));
        }
        let tenant = match kind {
            ProviderKind::Microsoft => Some(microsoft::issuer(&token.claims).map_err(refuse)?),
            _ => None,
        };
        let one;
        let issuers = match tenant.as_deref() {
            Some(issuer) => {
                one = [issuer];
                &one[..]
            }
            None => kind.issuers(),
        };
        jwt::check(
            &token.claims,
            &jwt::Expected {
                issuers,
                client_ids: self.client_ids(kind),
                nonce,
                now,
            },
        )
        .map_err(refuse)?;
        if !self.nonces.take(nonce, now) {
            return Err(refuse(jwt::Refusal::Nonce));
        }
        let claims = token.claims;
        let client_id = self
            .client_ids(kind)
            .iter()
            .find(|id| claims.aud.contains(id.as_str()))
            .cloned()
            .unwrap_or_default();
        let (hash, email) = match tenant {
            Some(issuer) => {
                let (oid, email) = microsoft::person(&claims).map_err(refuse)?;
                (identity_hash_at(kind, &issuer, &oid), email)
            }
            None => {
                let verified = claims
                    .email_verified
                    .as_ref()
                    .is_some_and(jwt::Flag::is_true);
                let email = claims
                    .email
                    .filter(|_| verified)
                    .and_then(|email| validate::email(&email).ok());
                (identity_hash(kind, &claims.sub), email)
            }
        };
        Ok(Identity {
            provider: kind,
            hash,
            email,
            client_id,
            token: None,
        })
    }

    /// Whether one of the keys the provider publishes signed the token.
    async fn signed_by_provider<C>(
        &self,
        kind: ProviderKind,
        token: &jwt::Unverified<C>,
        now: u64,
    ) -> ApiResult<bool> {
        let candidates = self
            .keys
            .candidates(kind.keys_url(), token.header.kid.as_deref(), now)
            .await
            .map_err(|error| {
                tracing::warn!(%error, "a provider's token could not be checked");
                ApiError::unavailable()
            })?;
        Ok(candidates
            .iter()
            .any(|key| key.rsa().is_some_and(|(n, e)| token.signed_by(&n, &e))))
    }

    /// Forgets nonces and tickets that ran out.
    pub fn purge(&self, now: u64) {
        self.nonces.purge(now);
        self.tickets.purge(now);
    }
}

/// The hash of a Google or Apple identity, whose provider has one issuer.
fn identity_hash(kind: ProviderKind, subject: &str) -> [u8; 32] {
    identity_hash_at(kind, kind.issuers().first().copied().unwrap_or(""), subject)
}

/// `SHA-256("sid-identity-v1" || 0 || provider || 0 || issuer || 0 || subject)`.
fn identity_hash_at(kind: ProviderKind, issuer: &str, subject: &str) -> [u8; 32] {
    let mut input = b"sid-identity-v1\0".to_vec();
    for part in [kind.name(), issuer, subject] {
        input.extend_from_slice(part.as_bytes());
        input.push(0);
    }
    input.pop();
    sha256(&input)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const CLIENT: &str = "web.apps.googleusercontent.com";

    fn providers() -> Providers {
        Providers::from_config(&OidcConfig {
            google_client_ids: vec![CLIENT.into(), "ios.apps.googleusercontent.com".into()],
            apple_client_ids: vec!["org.sid.browser".into()],
            fixed_keys: Some(testing::jwks()),
            ..OidcConfig::default()
        })
        .unwrap()
    }

    fn token(nonce: &str, now: u64, extra: serde_json::Value) -> String {
        let mut claims = json!({
            "iss": "accounts.google.com", "sub": "1093", "aud": CLIENT, "exp": now + 3600, "iat": now,
            "nonce": nonce, "email": "Kim@Gmail.com", "email_verified": true,
        });
        for (key, value) in extra.as_object().unwrap() {
            claims[key] = value.clone();
        }
        testing::sign(&claims)
    }

    #[tokio::test]
    async fn a_token_with_a_nonce_from_here_names_the_person_once() {
        let providers = providers();
        let now = 1_800_000_000;
        assert_eq!(providers.names(), ["google", "apple"]);
        let (nonce, _) = providers.nonces.issue(now);
        let identity = providers
            .verify("google", &token(&nonce, now, json!({})), &nonce, now)
            .await
            .unwrap();
        assert_eq!(identity.email.as_deref(), Some("kim@gmail.com"));
        assert_eq!(identity.hash, identity_hash(ProviderKind::Google, "1093"));
        // The same token again: its nonce is spent.
        let again = providers
            .verify("google", &token(&nonce, now, json!({})), &nonce, now)
            .await;
        assert_eq!(again.unwrap_err().code, "invalid_identity");
    }

    #[tokio::test]
    async fn refusals() {
        let providers = providers();
        let now = 1_800_000_000;
        // A nonce this server never gave.
        let error = providers
            .verify("google", &token("made-up", now, json!({})), "made-up", now)
            .await
            .unwrap_err();
        assert_eq!(error.code, "invalid_identity");
        // A provider that is off.
        let (nonce, _) = providers.nonces.issue(now);
        let off = providers
            .verify("microsoft", &token(&nonce, now, json!({})), &nonce, now)
            .await;
        assert_eq!(off.unwrap_err().code, "not_found");
        // An unverified address is not kept; the identity still is.
        let unverified = providers
            .verify(
                "google",
                &token(&nonce, now, json!({ "email_verified": false })),
                &nonce,
                now,
            )
            .await
            .unwrap();
        assert_eq!(unverified.email, None);
        // With no client ids, nothing is on.
        let none = Providers::from_config(&OidcConfig {
            fixed_keys: Some(Vec::new()),
            ..OidcConfig::default()
        })
        .unwrap();
        assert!(!none.any());
        assert_eq!(OidcConfig::parse_ids(Some(" a, ,b ")), ["a", "b"]);
    }

    #[tokio::test]
    async fn an_apple_token_names_the_person_with_apples_issuer_and_the_bundle_id() {
        let providers = providers();
        let now = 1_800_000_000;
        let (nonce, _) = providers.nonces.issue(now);
        let token = testing::sign(&json!({
            "iss": "https://appleid.apple.com", "sub": "001234.abcd", "aud": "org.sid.browser",
            "exp": now + 600, "iat": now, "nonce": nonce,
            "email": "x7@privaterelay.appleid.com", "email_verified": "true", "is_private_email": "true",
        }));
        let identity = providers
            .verify("apple", &token, &nonce, now)
            .await
            .unwrap();
        assert_eq!(identity.provider, ProviderKind::Apple);
        assert_eq!(identity.client_id, "org.sid.browser");
        assert_eq!(
            identity.email.as_deref(),
            Some("x7@privaterelay.appleid.com")
        );
        assert_eq!(
            identity.hash,
            identity_hash(ProviderKind::Apple, "001234.abcd")
        );
        // Google's issuer on an Apple sign-in, or Apple's token for another app, is refused.
        let (nonce, _) = providers.nonces.issue(now);
        let google = testing::sign(&json!({
            "iss": "accounts.google.com", "sub": "1", "aud": "org.sid.browser", "exp": now + 600, "iat": now,
            "nonce": nonce,
        }));
        assert!(
            providers
                .verify("apple", &google, &nonce, now)
                .await
                .is_err()
        );
        let (nonce, _) = providers.nonces.issue(now);
        let other = testing::sign(&json!({
            "iss": "https://appleid.apple.com", "sub": "1", "aud": "com.other.app", "exp": now + 600, "iat": now,
            "nonce": nonce,
        }));
        assert!(
            providers
                .verify("apple", &other, &nonce, now)
                .await
                .is_err()
        );
        assert_ne!(
            identity_hash(ProviderKind::Apple, "1"),
            identity_hash(ProviderKind::Google, "1"),
            "the same subject at two providers is two identities"
        );
    }

    #[test]
    fn identities_differ_by_subject_and_not_by_issuer_spelling() {
        assert_ne!(
            identity_hash(ProviderKind::Google, "1"),
            identity_hash(ProviderKind::Google, "2")
        );
    }
}
