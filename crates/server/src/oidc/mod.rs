//! Signing in with an identity provider (OpenID Connect): Google now, Microsoft later (`docs/federated-sign-in.md`).
//!
//! A client brings an ID token that the provider issued for one of Sid's client ids, carrying a nonce this server
//! handed out. [`Providers::verify`] checks the signature against the provider's published keys and the claims as
//! OpenID Connect requires, spends the nonce, and answers with an [`Identity`]: who the person is at the provider, as a
//! hash the server stores instead of the provider's subject. The server needs no client secret for any of this.

mod jwt;
mod keys;
mod memory;
#[cfg(any(test, feature = "testing"))]
pub mod testing;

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
}

impl ProviderKind {
    pub fn from_name(name: &str) -> Option<Self> {
        match name {
            "google" => Some(Self::Google),
            _ => None,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Google => "google",
        }
    }

    /// The `iss` values the provider's tokens carry; the first is the one identities are hashed with.
    fn issuers(self) -> &'static [&'static str] {
        match self {
            Self::Google => &["https://accounts.google.com", "accounts.google.com"],
        }
    }

    fn keys_url(self) -> &'static str {
        match self {
            Self::Google => "https://www.googleapis.com/oauth2/v3/certs",
        }
    }
}

/// A person at a provider, as a verified ID token named them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Identity {
    pub provider: ProviderKind,
    /// `SHA-256("sid-identity-v1" || 0 || provider || 0 || issuer || 0 || subject)`: what the server stores.
    pub hash: [u8; 32],
    /// The address, only when the provider says it verified it.
    pub email: Option<String>,
}

/// Which providers are on, and the client ids their tokens must be for. Tests may give fixed keys instead of the
/// providers' published ones.
#[derive(Clone, Debug, Default)]
pub struct OidcConfig {
    /// `SID_OIDC_GOOGLE_CLIENT_IDS`: Sid's web, iOS and desktop clients.
    pub google_client_ids: Vec<String>,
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
        Ok(Self {
            google: config.google_client_ids.clone(),
            keys,
            nonces: Nonces::default(),
            tickets: Tickets::default(),
        })
    }

    fn client_ids(&self, kind: ProviderKind) -> &[String] {
        match kind {
            ProviderKind::Google => &self.google,
        }
    }

    /// The providers that are on (`GET /v1/info`).
    pub fn names(&self) -> Vec<&'static str> {
        [ProviderKind::Google]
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
        let candidates = self
            .keys
            .candidates(kind.keys_url(), token.header.kid.as_deref(), now)
            .await
            .map_err(|error| {
                tracing::warn!(%error, "an ID token could not be checked");
                ApiError::unavailable()
            })?;
        let signed = candidates
            .iter()
            .any(|key| key.rsa().is_some_and(|(n, e)| token.signed_by(&n, &e)));
        if !signed {
            return Err(refuse(jwt::Refusal::Signature));
        }
        jwt::check(
            &token.claims,
            &jwt::Expected {
                issuers: kind.issuers(),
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
        let verified = claims
            .email_verified
            .as_ref()
            .is_some_and(jwt::Flag::is_true);
        let email = claims
            .email
            .filter(|_| verified)
            .and_then(|email| validate::email(&email).ok());
        Ok(Identity {
            provider: kind,
            hash: identity_hash(kind, &claims.sub),
            email,
        })
    }

    /// Forgets nonces and tickets that ran out.
    pub fn purge(&self, now: u64) {
        self.nonces.purge(now);
        self.tickets.purge(now);
    }
}

fn identity_hash(kind: ProviderKind, subject: &str) -> [u8; 32] {
    let mut input = b"sid-identity-v1\0".to_vec();
    for part in [kind.name(), kind.issuers()[0], subject] {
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
            fixed_keys: Some(testing::jwks()),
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
        assert_eq!(providers.names(), ["google"]);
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
            google_client_ids: Vec::new(),
            fixed_keys: Some(Vec::new()),
        })
        .unwrap();
        assert!(!none.any());
        assert_eq!(OidcConfig::parse_ids(Some(" a, ,b ")), ["a", "b"]);
    }

    #[test]
    fn identities_differ_by_subject_and_not_by_issuer_spelling() {
        assert_ne!(
            identity_hash(ProviderKind::Google, "1"),
            identity_hash(ProviderKind::Google, "2")
        );
    }
}
