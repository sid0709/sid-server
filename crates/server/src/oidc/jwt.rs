//! ID tokens: the JWTs an OpenID Connect provider signs (RFC 7519; RS256 only, the one algorithm Google and Microsoft
//! sign ID tokens with), and the checks of OpenID Connect Core 3.1.3.7 that apply to them. Nothing here is trusted
//! until both the signature and the claims have passed.

use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
use ring::{rsa::PublicKeyComponents, signature::RSA_PKCS1_2048_8192_SHA256};
use serde::Deserialize;

/// The longest ID token accepted.
pub const MAX_TOKEN_LEN: usize = 8 * 1024;
/// The clock difference allowed with the provider, in seconds.
pub const LEEWAY: u64 = 60;
/// An ID token issued longer ago than this is not a sign-in that just happened.
pub const MAX_AGE: u64 = 10 * 60;

#[derive(Debug, Deserialize)]
pub struct Header {
    pub alg: String,
    #[serde(default)]
    pub kid: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(untagged)]
pub enum Audience {
    One(String),
    Many(Vec<String>),
}

impl Audience {
    pub(super) fn contains(&self, id: &str) -> bool {
        match self {
            Self::One(one) => one == id,
            Self::Many(many) => many.iter().any(|one| one == id),
        }
    }

    fn len(&self) -> usize {
        match self {
            Self::One(_) => 1,
            Self::Many(many) => many.len(),
        }
    }
}

/// A claim that some providers write as a boolean and others (Google, once) as the string `"true"`.
#[derive(Debug, Deserialize)]
#[serde(untagged)]
pub enum Flag {
    Bool(bool),
    Text(String),
}

impl Flag {
    pub fn is_true(&self) -> bool {
        match self {
            Self::Bool(value) => *value,
            Self::Text(text) => text == "true",
        }
    }
}

#[derive(Debug, Deserialize)]
pub struct Claims {
    pub iss: String,
    pub sub: String,
    pub aud: Audience,
    pub exp: u64,
    pub iat: u64,
    #[serde(default)]
    pub nonce: Option<String>,
    #[serde(default)]
    pub azp: Option<String>,
    #[serde(default)]
    pub email: Option<String>,
    #[serde(default)]
    pub email_verified: Option<Flag>,
    /// Microsoft: the tenant (directory) the person signed in with, and the person's id in it.
    #[serde(default)]
    pub tid: Option<String>,
    #[serde(default)]
    pub oid: Option<String>,
    /// Microsoft's optional claim: the tenant has proved it owns the domain of `email`.
    #[serde(default)]
    pub xms_edov: Option<Flag>,
}

/// Why a token was refused. Logged by kind; never shown with any part of the token.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    Malformed,
    Algorithm,
    Signature,
    Issuer,
    Audience,
    Expired,
    Stale,
    Future,
    Nonce,
    Subject,
}

/// A token split into its parts, not yet trusted. Its claims are an ID token's unless another shape is asked for
/// ([`parse_as`]).
#[derive(Debug)]
pub struct Unverified<C = Claims> {
    pub header: Header,
    pub claims: C,
    signing_input: Vec<u8>,
    signature: Vec<u8>,
}

fn part<T: serde::de::DeserializeOwned>(text: &str) -> Result<T, Refusal> {
    let bytes = URL_SAFE_NO_PAD
        .decode(text)
        .map_err(|_| Refusal::Malformed)?;
    serde_json::from_slice(&bytes).map_err(|_| Refusal::Malformed)
}

/// Splits a compact JWS into its header, claims and signature.
pub fn parse(token: &str) -> Result<Unverified, Refusal> {
    parse_as(token)
}

/// [`parse`], for a JWS whose claims have another shape than an ID token's (Apple's notifications).
pub fn parse_as<C: serde::de::DeserializeOwned>(token: &str) -> Result<Unverified<C>, Refusal> {
    if token.is_empty() || token.len() > MAX_TOKEN_LEN {
        return Err(Refusal::Malformed);
    }
    let mut parts = token.split('.');
    let (Some(header), Some(claims), Some(signature), None) =
        (parts.next(), parts.next(), parts.next(), parts.next())
    else {
        return Err(Refusal::Malformed);
    };
    let unverified = Unverified {
        header: part(header)?,
        claims: part(claims)?,
        signing_input: format!("{header}.{claims}").into_bytes(),
        signature: URL_SAFE_NO_PAD
            .decode(signature)
            .map_err(|_| Refusal::Malformed)?,
    };
    if unverified.header.alg != "RS256" {
        return Err(Refusal::Algorithm);
    }
    Ok(unverified)
}

impl<C> Unverified<C> {
    /// Whether the token was signed by the RSA key with modulus `n` and exponent `e` (big-endian bytes). Keys under
    /// 2048 bits are refused.
    pub fn signed_by(&self, n: &[u8], e: &[u8]) -> bool {
        PublicKeyComponents { n, e }
            .verify(
                &RSA_PKCS1_2048_8192_SHA256,
                &self.signing_input,
                &self.signature,
            )
            .is_ok()
    }
}

/// What the claims must say.
pub struct Expected<'a> {
    pub issuers: &'a [&'a str],
    pub client_ids: &'a [String],
    pub nonce: &'a str,
    pub now: u64,
}

/// OpenID Connect Core 3.1.3.7: the issuer is the provider; the audience is one of Sid's clients (with several
/// audiences, the authorized party must be one of them too); the token is unexpired, was issued in the last ten
/// minutes, and carries the nonce the server gave for this sign-in.
pub fn check(claims: &Claims, expected: &Expected<'_>) -> Result<(), Refusal> {
    if !expected.issuers.contains(&claims.iss.as_str()) {
        return Err(Refusal::Issuer);
    }
    let ours = |id: &str| expected.client_ids.iter().any(|client| client == id);
    if !expected
        .client_ids
        .iter()
        .any(|client| claims.aud.contains(client))
    {
        return Err(Refusal::Audience);
    }
    if claims.aud.len() > 1 && !claims.azp.as_deref().is_some_and(ours) {
        return Err(Refusal::Audience);
    }
    if let Some(azp) = &claims.azp
        && !ours(azp)
    {
        return Err(Refusal::Audience);
    }
    if expected.now >= claims.exp + LEEWAY {
        return Err(Refusal::Expired);
    }
    if claims.iat > expected.now + LEEWAY {
        return Err(Refusal::Future);
    }
    if expected.now > claims.iat + MAX_AGE {
        return Err(Refusal::Stale);
    }
    if claims.nonce.as_deref() != Some(expected.nonce) || expected.nonce.is_empty() {
        return Err(Refusal::Nonce);
    }
    if claims.sub.is_empty() || claims.sub.len() > 255 {
        return Err(Refusal::Subject);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::oidc::testing;
    use serde_json::json;

    const CLIENT: &str = "web.apps.googleusercontent.com";

    fn claims(extra: serde_json::Value) -> serde_json::Value {
        let mut base = json!({
            "iss": "https://accounts.google.com", "sub": "1234567890", "aud": CLIENT, "azp": CLIENT,
            "exp": 2_000, "iat": 1_000, "nonce": "n1", "email": "kim@gmail.com", "email_verified": true,
        });
        for (key, value) in extra.as_object().unwrap() {
            base[key] = value.clone();
        }
        base
    }

    fn expected<'a>(ids: &'a [String], now: u64) -> Expected<'a> {
        Expected {
            issuers: &["https://accounts.google.com", "accounts.google.com"],
            client_ids: ids,
            nonce: "n1",
            now,
        }
    }

    fn verdict(extra: serde_json::Value, now: u64) -> Result<(), Refusal> {
        let ids = [CLIENT.to_owned()];
        let token = testing::sign(&claims(extra));
        let parsed = parse(&token)?;
        let (n, e) = testing::public_key();
        assert!(parsed.signed_by(&n, &e));
        check(&parsed.claims, &expected(&ids, now))
    }

    #[test]
    fn a_good_token_passes_and_its_claims_are_read() {
        assert_eq!(verdict(json!({}), 1_100), Ok(()));
        assert_eq!(
            verdict(json!({ "iss": "accounts.google.com" }), 1_100),
            Ok(())
        );
        let parsed = parse(&testing::sign(&claims(json!({})))).unwrap();
        assert!(parsed.claims.email_verified.unwrap().is_true());
        assert_eq!(parsed.header.kid.as_deref(), Some(testing::KID));
    }

    #[test]
    fn each_claim_is_checked() {
        assert_eq!(
            verdict(json!({ "iss": "https://evil.example" }), 1_100),
            Err(Refusal::Issuer)
        );
        assert_eq!(
            verdict(json!({ "aud": "someone-else" }), 1_100),
            Err(Refusal::Audience)
        );
        assert_eq!(
            verdict(json!({ "aud": [CLIENT, "other"], "azp": "other" }), 1_100),
            Err(Refusal::Audience)
        );
        assert_eq!(verdict(json!({ "aud": [CLIENT, "other"] }), 1_100), Ok(()));
        assert_eq!(verdict(json!({}), 2_000 + LEEWAY), Err(Refusal::Expired));
        assert_eq!(
            verdict(json!({ "iat": 5_000, "exp": 9_000 }), 1_100),
            Err(Refusal::Future)
        );
        assert_eq!(
            verdict(json!({ "exp": 9_000 }), 1_000 + MAX_AGE + 1),
            Err(Refusal::Stale)
        );
        assert_eq!(
            verdict(json!({ "nonce": "other" }), 1_100),
            Err(Refusal::Nonce)
        );
        assert_eq!(
            verdict(json!({ "nonce": null }), 1_100),
            Err(Refusal::Nonce)
        );
        assert_eq!(verdict(json!({ "sub": "" }), 1_100), Err(Refusal::Subject));
    }

    #[test]
    fn a_changed_or_foreign_token_is_refused() {
        let token = testing::sign(&claims(json!({})));
        let (n, e) = testing::public_key();
        // The claims part swapped for others: the signature no longer covers them.
        let mut parts: Vec<&str> = token.split('.').collect();
        let forged = URL_SAFE_NO_PAD.encode(claims(json!({ "sub": "someone-else" })).to_string());
        parts[1] = &forged;
        let parsed = parse(&parts.join(".")).unwrap();
        assert!(!parsed.signed_by(&n, &e));
        // Another key's signature.
        let other_n = vec![0xc5; 256];
        assert!(!parse(&token).unwrap().signed_by(&other_n, &e));
        // Not RS256, not three parts, not base64, too long.
        let none = format!(
            "{}.{}.",
            URL_SAFE_NO_PAD.encode(r#"{"alg":"none"}"#),
            URL_SAFE_NO_PAD.encode(claims(json!({})).to_string())
        );
        assert_eq!(parse(&none).unwrap_err(), Refusal::Algorithm);
        assert_eq!(parse("a.b").unwrap_err(), Refusal::Malformed);
        assert_eq!(parse("a.b.c.d").unwrap_err(), Refusal::Malformed);
        assert_eq!(parse("!!.!!.!!").unwrap_err(), Refusal::Malformed);
        assert_eq!(
            parse(&"a".repeat(MAX_TOKEN_LEN + 1)).unwrap_err(),
            Refusal::Malformed
        );
    }
}
