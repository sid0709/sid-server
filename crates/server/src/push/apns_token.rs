//! The provider token APNs asks for with every request: a JWT signed with ES256 by the team's `.p8` key, naming the
//! key and the team. Apple refuses one older than an hour and one made anew more often than every 20 minutes, so it is
//! kept for 40 minutes and made again only then, or when Apple says it has expired.

use std::{
    sync::Mutex,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use base64::{
    Engine as _,
    engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD},
};
use ring::{
    rand::SystemRandom,
    signature::{ECDSA_P256_SHA256_FIXED_SIGNING, EcdsaKeyPair},
};

/// How long a token is used before a new one is made.
const KEEP: Duration = Duration::from_secs(40 * 60);

#[derive(Debug, thiserror::Error)]
pub enum TokenError {
    #[error("the APNs key is not a PEM private key")]
    NotPem,
    #[error("the APNs key is not a P-256 key in PKCS#8")]
    NotP256,
    #[error("the APNs key could not sign")]
    Sign,
}

pub struct ProviderToken {
    key: EcdsaKeyPair,
    key_id: String,
    team_id: String,
    rng: SystemRandom,
    kept: Mutex<Option<(String, Instant)>>,
}

impl ProviderToken {
    /// The key as Apple gives it (`AuthKey_<key id>.p8`: PEM, PKCS#8, P-256).
    pub fn from_pem(pem: &str, key_id: &str, team_id: &str) -> Result<Self, TokenError> {
        let der = pkcs8_from_pem(pem).ok_or(TokenError::NotPem)?;
        let rng = SystemRandom::new();
        let key = EcdsaKeyPair::from_pkcs8(&ECDSA_P256_SHA256_FIXED_SIGNING, &der, &rng)
            .map_err(|_| TokenError::NotP256)?;
        Ok(Self {
            key,
            key_id: key_id.to_owned(),
            team_id: team_id.to_owned(),
            rng,
            kept: Mutex::new(None),
        })
    }

    /// The token to send now: the kept one while it is younger than `KEEP`, else a new one.
    pub fn current(&self) -> Result<String, TokenError> {
        let mut kept = self.kept.lock().unwrap_or_else(|error| error.into_inner());
        if let Some((token, made)) = kept.as_ref()
            && made.elapsed() < KEEP
        {
            return Ok(token.clone());
        }
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |time| time.as_secs());
        let token = self.make(now)?;
        *kept = Some((token.clone(), Instant::now()));
        Ok(token)
    }

    /// Apple said the token has expired: the next `current` makes a new one.
    pub fn renew(&self) {
        *self.kept.lock().unwrap_or_else(|error| error.into_inner()) = None;
    }

    /// `header.claims.signature`, each base64url without padding; the signature is ES256's raw r || s.
    fn make(&self, issued_at: u64) -> Result<String, TokenError> {
        let header = serde_json::json!({ "alg": "ES256", "kid": self.key_id });
        let claims = serde_json::json!({ "iss": self.team_id, "iat": issued_at });
        let input = format!(
            "{}.{}",
            URL_SAFE_NO_PAD.encode(header.to_string()),
            URL_SAFE_NO_PAD.encode(claims.to_string())
        );
        let signature = self
            .key
            .sign(&self.rng, input.as_bytes())
            .map_err(|_| TokenError::Sign)?;
        Ok(format!(
            "{input}.{}",
            URL_SAFE_NO_PAD.encode(signature.as_ref())
        ))
    }
}

/// The DER inside a PEM `PRIVATE KEY` block.
fn pkcs8_from_pem(pem: &str) -> Option<Vec<u8>> {
    let begin = pem.find("-----BEGIN PRIVATE KEY-----")?;
    let rest = &pem[begin + "-----BEGIN PRIVATE KEY-----".len()..];
    let body = &rest[..rest.find("-----END PRIVATE KEY-----")?];
    let text: String = body.chars().filter(|c| !c.is_whitespace()).collect();
    STANDARD.decode(text).ok().filter(|der| !der.is_empty())
}

#[cfg(test)]
pub(super) fn test_key_pem() -> String {
    let der = EcdsaKeyPair::generate_pkcs8(&ECDSA_P256_SHA256_FIXED_SIGNING, &SystemRandom::new())
        .expect("a test key");
    let body = STANDARD.encode(der.as_ref());
    let lines: Vec<&str> = body
        .as_bytes()
        .chunks(64)
        .map(|line| std::str::from_utf8(line).expect("base64 is ascii"))
        .collect();
    format!(
        "-----BEGIN PRIVATE KEY-----\n{}\n-----END PRIVATE KEY-----\n",
        lines.join("\n")
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use ring::signature::{ECDSA_P256_SHA256_FIXED, KeyPair as _, UnparsedPublicKey};

    fn part(token: &str, index: usize) -> serde_json::Value {
        let bytes = URL_SAFE_NO_PAD
            .decode(token.split('.').nth(index).expect("three parts"))
            .expect("base64url");
        serde_json::from_slice(&bytes).expect("json")
    }

    #[test]
    fn a_token_names_the_key_and_team_and_verifies() {
        let signer = ProviderToken::from_pem(&test_key_pem(), "ABC123DEFG", "MKYG9C684S").unwrap();
        let token = signer.make(1_800_000_000).unwrap();
        assert_eq!(token.split('.').count(), 3);
        assert_eq!(
            part(&token, 0),
            serde_json::json!({ "alg": "ES256", "kid": "ABC123DEFG" })
        );
        assert_eq!(
            part(&token, 1),
            serde_json::json!({ "iss": "MKYG9C684S", "iat": 1_800_000_000u64 })
        );
        let (input, signature) = token.rsplit_once('.').unwrap();
        let signature = URL_SAFE_NO_PAD.decode(signature).unwrap();
        assert_eq!(signature.len(), 64);
        UnparsedPublicKey::new(&ECDSA_P256_SHA256_FIXED, signer.key.public_key().as_ref())
            .verify(input.as_bytes(), &signature)
            .expect("the signature verifies");
    }

    #[test]
    fn a_token_is_kept_until_renewed() {
        let signer = ProviderToken::from_pem(&test_key_pem(), "K", "T").unwrap();
        let first = signer.current().unwrap();
        assert_eq!(signer.current().unwrap(), first);
        signer.renew();
        assert!(signer.kept.lock().unwrap().is_none());
        assert!(signer.current().is_ok());
    }

    #[test]
    fn only_a_p256_pkcs8_pem_is_a_key() {
        assert!(matches!(
            ProviderToken::from_pem("not a key", "K", "T"),
            Err(TokenError::NotPem)
        ));
        let junk = "-----BEGIN PRIVATE KEY-----\nAAAA\n-----END PRIVATE KEY-----\n";
        assert!(matches!(
            ProviderToken::from_pem(junk, "K", "T"),
            Err(TokenError::NotP256)
        ));
        let pem = test_key_pem();
        assert!(pkcs8_from_pem(&format!("comment\r\n{pem}")).is_some());
    }
}
