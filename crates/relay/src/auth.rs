//! Who is asking: the `Proxy-Authorization` header, read two ways.
//!
//! `Bearer <access token>` is what the protocol says. `Basic base64(user:token)` is accepted as
//! well, with the token as the password (or as the user name when the password is empty),
//! because Chromium and the proxy relay inside Sid can log in to a proxy with Basic only.

use base64::{
    Engine as _,
    engine::general_purpose::{STANDARD, STANDARD_NO_PAD},
};
use sid_svc::{
    http::{AuthFailure, TokenAuth},
    secret::ct_eq,
};

/// Who a request came from, as far as limits are concerned.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Principal {
    /// An account (the token's `sub`).
    Account(String),
    /// Another relay of the operator's, chained in front of this one.
    Peer,
}

/// Why a request was not let in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Denied {
    /// No credential, or one that does not check out (407, the same answer for every cause).
    Invalid,
    /// A genuine token that is not for the relay (403).
    WrongScope,
}

/// The token (or peer secret) in a `Proxy-Authorization` header value.
pub fn credential(value: &[u8]) -> Option<String> {
    let text = std::str::from_utf8(value).ok()?.trim();
    let (scheme, rest) = text.split_once(' ')?;
    let rest = rest.trim();
    if rest.is_empty() {
        return None;
    }
    if scheme.eq_ignore_ascii_case("bearer") {
        return Some(rest.to_owned());
    }
    if scheme.eq_ignore_ascii_case("basic") {
        let decoded = STANDARD
            .decode(rest)
            .or_else(|_| STANDARD_NO_PAD.decode(rest))
            .ok()?;
        let decoded = String::from_utf8(decoded).ok()?;
        let (user, password) = decoded.split_once(':').unwrap_or((decoded.as_str(), ""));
        let token = if password.is_empty() { user } else { password };
        return (!token.is_empty()).then(|| token.to_owned());
    }
    None
}

/// Checks credentials against the account service's public key and the peer secrets.
pub struct Authenticator {
    tokens: TokenAuth,
    peer_secrets: Vec<Vec<u8>>,
}

impl Authenticator {
    pub fn new(tokens: TokenAuth, peer_secrets: &[String]) -> Self {
        Self {
            tokens,
            peer_secrets: peer_secrets
                .iter()
                .map(|secret| secret.as_bytes().to_vec())
                .collect(),
        }
    }

    /// `header` is the value of `Proxy-Authorization`; `now` is Unix seconds.
    pub fn check(&self, header: Option<&[u8]>, now: u64) -> Result<Principal, Denied> {
        let secret = header.and_then(credential).ok_or(Denied::Invalid)?;
        // Every peer secret is compared, so the time taken does not say which one matched.
        let mut peer = false;
        for known in &self.peer_secrets {
            peer |= ct_eq(known, secret.as_bytes());
        }
        if peer {
            return Ok(Principal::Peer);
        }
        match self.tokens.check_token(&secret, now) {
            Ok(claims) => Ok(Principal::Account(claims.sub)),
            Err(AuthFailure::WrongScope) => Err(Denied::WrongScope),
            Err(AuthFailure::Invalid) => Err(Denied::Invalid),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sid_token::{Claims, Signer, Verifier, scope};

    const NOW: u64 = 1_800_000_000;

    fn token(signer: &Signer, scopes: &[&str], sub: &str, exp: u64) -> String {
        signer.sign(&Claims {
            sub: sub.into(),
            dev: "dev".into(),
            scp: scopes.iter().map(|scope| (*scope).to_owned()).collect(),
            iat: NOW,
            exp,
        })
    }

    fn authenticator(signer: &Signer) -> Authenticator {
        Authenticator::new(
            TokenAuth::new(
                Verifier::from_public_key(signer.public_key()).unwrap(),
                scope::RELAY,
            ),
            &["peer-secret-that-is-long-enough".to_owned()],
        )
    }

    #[test]
    fn credentials_are_read_from_both_schemes() {
        assert_eq!(credential(b"Bearer abc.def"), Some("abc.def".into()));
        assert_eq!(credential(b"bearer   abc "), Some("abc".into()));
        let basic = |text: &str| format!("Basic {}", STANDARD.encode(text));
        assert_eq!(
            credential(basic("sid:thetoken").as_bytes()),
            Some("thetoken".into())
        );
        assert_eq!(
            credential(basic("thetoken:").as_bytes()),
            Some("thetoken".into())
        );
        assert_eq!(
            credential(basic("thetoken").as_bytes()),
            Some("thetoken".into())
        );
        assert_eq!(credential(basic("a:b:c").as_bytes()), Some("b:c".into()));
        assert_eq!(
            credential(format!("Basic {}", STANDARD_NO_PAD.encode("u:p")).as_bytes()),
            Some("p".into())
        );
        for bad in [
            &b""[..],
            b"Bearer",
            b"Bearer ",
            b"Digest abc",
            b"Basic !!!",
            b"Basic ",
            &[0xff, 0xfe, 0x20, 0x61],
        ] {
            assert_eq!(credential(bad), None, "{bad:?}");
        }
        assert_eq!(credential(basic(":").as_bytes()), None);
    }

    #[test]
    fn tokens_and_peers_are_told_apart_and_failures_are_alike() {
        let signer = Signer::from_seed([5; 32]);
        let auth = authenticator(&signer);
        let good = token(&signer, &[scope::RELAY], "acct_9", NOW + 60);
        assert_eq!(
            auth.check(Some(format!("Bearer {good}").as_bytes()), NOW),
            Ok(Principal::Account("acct_9".into()))
        );
        let basic = format!("Basic {}", STANDARD.encode(format!("x:{good}")));
        assert_eq!(
            auth.check(Some(basic.as_bytes()), NOW),
            Ok(Principal::Account("acct_9".into()))
        );
        assert_eq!(
            auth.check(Some(b"Bearer peer-secret-that-is-long-enough"), NOW),
            Ok(Principal::Peer)
        );
        assert_eq!(auth.check(None, NOW), Err(Denied::Invalid));
        assert_eq!(
            auth.check(Some(b"Bearer nonsense"), NOW),
            Err(Denied::Invalid)
        );
        assert_eq!(
            auth.check(Some(b"Bearer peer-secret-that-is-long-enougH"), NOW),
            Err(Denied::Invalid)
        );
        assert_eq!(
            auth.check(Some(format!("Bearer {good}").as_bytes()), NOW + 61),
            Err(Denied::Invalid)
        );
        let forged = token(
            &Signer::from_seed([6; 32]),
            &[scope::RELAY],
            "acct_9",
            NOW + 60,
        );
        assert_eq!(
            auth.check(Some(format!("Bearer {forged}").as_bytes()), NOW),
            Err(Denied::Invalid)
        );
        let wrong = token(&signer, &[scope::SYNC, scope::ALIAS], "acct_9", NOW + 60);
        assert_eq!(
            auth.check(Some(format!("Bearer {wrong}").as_bytes()), NOW),
            Err(Denied::WrongScope)
        );
    }
}
