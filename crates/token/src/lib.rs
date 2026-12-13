//! Access tokens of the Sid server.
//!
//! The account service signs a token; every other service (sync, aliases, relay) only checks it
//! with the account service's public key (`SID_TOKEN_PUBLIC_KEY`, base64 of 32 bytes).
//!
//! ```text
//! v1.<payload>.<signature>
//!   payload   = base64url(JSON of Claims), no padding
//!   signature = base64url(Ed25519(b"sid-token-v1\n" + payload)), no padding
//! ```
//!
//! The signature covers the payload exactly as transmitted, so no canonical JSON is needed. The
//! prefix `sid-token-v1\n` keeps a signature made here from being valid for anything else the same
//! key might sign.

use base64::{
    Engine as _,
    engine::general_purpose::{STANDARD, STANDARD_NO_PAD, URL_SAFE, URL_SAFE_NO_PAD},
};
use ed25519_dalek::{Signature, Signer as _, SigningKey, VerifyingKey};
use serde::{Deserialize, Serialize};

/// The version in front of every token.
pub const VERSION: &str = "v1";
/// What the signature is made over, in front of the payload.
const DOMAIN: &[u8] = b"sid-token-v1\n";
/// Longest token accepted, in bytes.
pub const MAX_TOKEN_LEN: usize = 2048;
/// How far a token's `iat` may lie in the future, in seconds (clock skew between hosts).
pub const SKEW_SECONDS: u64 = 30;

/// Scopes a token can carry.
pub mod scope {
    /// Account management (devices, password change, deletion).
    pub const ACCOUNT: &str = "account";
    /// Reading and writing synced records.
    pub const SYNC: &str = "sync";
    /// The send-tab inbox.
    pub const INBOX: &str = "inbox";
    /// Email aliases.
    pub const ALIAS: &str = "alias";
    /// The IP-protection relay.
    pub const RELAY: &str = "relay";
    /// What a device that does not hold the account key yet may do: ask an enrolled device for it, or unlock it with
    /// the recovery key (`docs/federated-sign-in.md`).
    pub const JOIN: &str = "join";
}

/// What a token says.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Claims {
    /// The account's id (opaque, URL-safe).
    pub sub: String,
    /// The device's id (opaque, URL-safe).
    pub dev: String,
    /// What the token may be used for (see [`scope`]).
    pub scp: Vec<String>,
    /// When it was made, in Unix seconds.
    pub iat: u64,
    /// When it stops being valid, in Unix seconds.
    pub exp: u64,
}

impl Claims {
    /// Whether the token may be used for `scope`.
    pub fn has_scope(&self, scope: &str) -> bool {
        self.scp.iter().any(|have| have == scope)
    }
}

/// Why a token was refused. The messages are safe to log; none is safe to tell a stranger apart.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum TokenError {
    /// Not a token of this format.
    #[error("malformed token")]
    Malformed,
    /// The signature does not match.
    #[error("bad signature")]
    BadSignature,
    /// Past its expiry.
    #[error("token expired")]
    Expired,
    /// Made in the future beyond the allowed skew.
    #[error("token not yet valid")]
    NotYetValid,
    /// Valid, but not for what it is being used for.
    #[error("token lacks the scope")]
    MissingScope,
    /// The configured public key is not usable.
    #[error("invalid public key")]
    InvalidKey,
}

/// Makes tokens. Only the account service holds one.
pub struct Signer {
    key: SigningKey,
}

impl Signer {
    /// A signer from a 32-byte secret seed (from `SID_TOKEN_SEED`; made by `sid-server keygen`).
    pub fn from_seed(seed: [u8; 32]) -> Self {
        Self {
            key: SigningKey::from_bytes(&seed),
        }
    }

    /// The public key that checks this signer's tokens.
    pub fn public_key(&self) -> [u8; 32] {
        self.key.verifying_key().to_bytes()
    }

    /// The token for `claims`.
    pub fn sign(&self, claims: &Claims) -> String {
        let json = serde_json::to_vec(claims).expect("claims always serialize");
        let payload = URL_SAFE_NO_PAD.encode(json);
        let signature = self.key.sign(&signing_input(&payload));
        format!(
            "{VERSION}.{payload}.{}",
            URL_SAFE_NO_PAD.encode(signature.to_bytes())
        )
    }
}

/// Checks tokens. Every service holds one.
#[derive(Clone)]
pub struct Verifier {
    key: VerifyingKey,
}

impl Verifier {
    /// A verifier from the 32 bytes of the public key.
    pub fn from_public_key(bytes: [u8; 32]) -> Result<Self, TokenError> {
        VerifyingKey::from_bytes(&bytes)
            .map(|key| Self { key })
            .map_err(|_| TokenError::InvalidKey)
    }

    /// A verifier from the key as configured: base64 (standard or URL-safe, with or without
    /// padding) of 32 bytes.
    pub fn from_base64(text: &str) -> Result<Self, TokenError> {
        let text = text.trim();
        let bytes = [&STANDARD, &STANDARD_NO_PAD, &URL_SAFE, &URL_SAFE_NO_PAD]
            .iter()
            .find_map(|engine| engine.decode(text).ok())
            .ok_or(TokenError::InvalidKey)?;
        let bytes: [u8; 32] = bytes.try_into().map_err(|_| TokenError::InvalidKey)?;
        Self::from_public_key(bytes)
    }

    /// The claims of a token that is genuine and valid at `now` (Unix seconds).
    pub fn verify(&self, token: &str, now: u64) -> Result<Claims, TokenError> {
        if token.len() > MAX_TOKEN_LEN {
            return Err(TokenError::Malformed);
        }
        let mut parts = token.split('.');
        let (Some(version), Some(payload), Some(signature), None) =
            (parts.next(), parts.next(), parts.next(), parts.next())
        else {
            return Err(TokenError::Malformed);
        };
        if version != VERSION {
            return Err(TokenError::Malformed);
        }
        let signature = URL_SAFE_NO_PAD
            .decode(signature)
            .map_err(|_| TokenError::Malformed)?;
        let signature = Signature::from_slice(&signature).map_err(|_| TokenError::Malformed)?;
        self.key
            .verify_strict(&signing_input(payload), &signature)
            .map_err(|_| TokenError::BadSignature)?;
        let json = URL_SAFE_NO_PAD
            .decode(payload)
            .map_err(|_| TokenError::Malformed)?;
        let claims: Claims = serde_json::from_slice(&json).map_err(|_| TokenError::Malformed)?;
        if claims.iat > now.saturating_add(SKEW_SECONDS) {
            return Err(TokenError::NotYetValid);
        }
        if now >= claims.exp {
            return Err(TokenError::Expired);
        }
        Ok(claims)
    }

    /// Like [`Verifier::verify`], and the token must carry `scope`.
    pub fn verify_scope(&self, token: &str, now: u64, scope: &str) -> Result<Claims, TokenError> {
        let claims = self.verify(token, now)?;
        if claims.has_scope(scope) {
            Ok(claims)
        } else {
            Err(TokenError::MissingScope)
        }
    }
}

fn signing_input(payload: &str) -> Vec<u8> {
    let mut input = Vec::with_capacity(DOMAIN.len() + payload.len());
    input.extend_from_slice(DOMAIN);
    input.extend_from_slice(payload.as_bytes());
    input
}

/// The token in an `Authorization: Bearer <token>` header value.
pub fn bearer(header: &str) -> Option<&str> {
    let (scheme, token) = header.trim().split_once(' ')?;
    (scheme.eq_ignore_ascii_case("bearer") && !token.trim().is_empty()).then(|| token.trim())
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: u64 = 1_800_000_000;

    fn claims() -> Claims {
        Claims {
            sub: "acct_1".into(),
            dev: "dev_1".into(),
            scp: vec![scope::SYNC.into(), scope::ALIAS.into()],
            iat: NOW,
            exp: NOW + 900,
        }
    }

    fn pair() -> (Signer, Verifier) {
        let signer = Signer::from_seed([7; 32]);
        let verifier = Verifier::from_public_key(signer.public_key()).unwrap();
        (signer, verifier)
    }

    #[test]
    fn a_signed_token_round_trips() {
        let (signer, verifier) = pair();
        let token = signer.sign(&claims());
        assert!(token.starts_with("v1."));
        assert_eq!(verifier.verify(&token, NOW + 1).unwrap(), claims());
    }

    #[test]
    fn a_changed_payload_or_signature_is_refused() {
        let (signer, verifier) = pair();
        let token = signer.sign(&claims());
        let parts: Vec<&str> = token.split('.').collect();

        let mut other = claims();
        other.sub = "acct_2".into();
        let forged_payload = URL_SAFE_NO_PAD.encode(serde_json::to_vec(&other).unwrap());
        let forged = format!("v1.{forged_payload}.{}", parts[2]);
        assert_eq!(verifier.verify(&forged, NOW), Err(TokenError::BadSignature));

        let mut signature = URL_SAFE_NO_PAD.decode(parts[2]).unwrap();
        signature[0] ^= 1;
        let tampered = format!("v1.{}.{}", parts[1], URL_SAFE_NO_PAD.encode(signature));
        assert_eq!(
            verifier.verify(&tampered, NOW),
            Err(TokenError::BadSignature)
        );
    }

    #[test]
    fn another_key_is_refused() {
        let (signer, _) = pair();
        let stranger = Verifier::from_public_key(Signer::from_seed([9; 32]).public_key()).unwrap();
        assert_eq!(
            stranger.verify(&signer.sign(&claims()), NOW),
            Err(TokenError::BadSignature)
        );
    }

    #[test]
    fn time_is_checked_with_a_little_skew() {
        let (signer, verifier) = pair();
        let token = signer.sign(&claims());
        assert!(verifier.verify(&token, NOW - SKEW_SECONDS).is_ok());
        assert_eq!(
            verifier.verify(&token, NOW - SKEW_SECONDS - 1),
            Err(TokenError::NotYetValid)
        );
        assert!(verifier.verify(&token, NOW + 899).is_ok());
        assert_eq!(verifier.verify(&token, NOW + 900), Err(TokenError::Expired));
    }

    #[test]
    fn scopes_are_checked() {
        let (signer, verifier) = pair();
        let token = signer.sign(&claims());
        assert!(verifier.verify_scope(&token, NOW, scope::ALIAS).is_ok());
        assert_eq!(
            verifier.verify_scope(&token, NOW, scope::RELAY),
            Err(TokenError::MissingScope)
        );
    }

    #[test]
    fn malformed_tokens_are_refused() {
        let (signer, verifier) = pair();
        let token = signer.sign(&claims());
        for bad in [
            "",
            "v1",
            "v1.a",
            "v1.a.b.c",
            "v2.a.b",
            "v1..",
            &token.replacen("v1", "v0", 1),
            &"x".repeat(MAX_TOKEN_LEN + 1),
        ] {
            assert_eq!(
                verifier.verify(bad, NOW),
                Err(TokenError::Malformed),
                "{bad}"
            );
        }
    }

    #[test]
    fn the_public_key_can_be_configured_in_any_base64() {
        let (signer, _) = pair();
        let key = signer.public_key();
        for text in [
            STANDARD.encode(key),
            STANDARD_NO_PAD.encode(key),
            URL_SAFE.encode(key),
            URL_SAFE_NO_PAD.encode(key),
            format!("  {}\n", STANDARD.encode(key)),
        ] {
            assert!(Verifier::from_base64(&text).is_ok(), "{text}");
        }
        assert_eq!(
            Verifier::from_base64("not base64!").err(),
            Some(TokenError::InvalidKey)
        );
        assert_eq!(
            Verifier::from_base64(&STANDARD.encode([1u8; 31])).err(),
            Some(TokenError::InvalidKey)
        );
    }

    #[test]
    fn bearer_headers_are_read() {
        assert_eq!(bearer("Bearer abc"), Some("abc"));
        assert_eq!(bearer("bearer   abc "), Some("abc"));
        assert_eq!(bearer("Basic abc"), None);
        assert_eq!(bearer("Bearer"), None);
        assert_eq!(bearer("Bearer  "), None);
    }
}
