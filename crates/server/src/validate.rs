//! Checks on what clients send. Everything is refused rather than repaired.

use serde::Deserialize;

use crate::{
    error::{ApiError, ApiResult},
    util::{decode_exact, is_id},
};

/// The Argon2 parameters of an account (protocol 3.1).
#[derive(Clone, Debug, Deserialize, serde::Serialize, PartialEq, Eq)]
pub struct Kdf {
    pub alg: String,
    pub m: u32,
    pub t: u32,
    pub p: u32,
}

impl Kdf {
    pub fn validate(&self) -> ApiResult<()> {
        if self.alg == "argon2id"
            && (19_456..=1_048_576).contains(&self.m)
            && (2..=12).contains(&self.t)
            && (1..=4).contains(&self.p)
        {
            Ok(())
        } else {
            Err(ApiError::bad_kdf())
        }
    }

    pub fn standard((m, t, p): (u32, u32, u32)) -> Self {
        Self {
            alg: "argon2id".into(),
            m,
            t,
            p,
        }
    }
}

/// The address as the protocol writes it: trimmed, lower-cased, one `@`, no spaces or control characters.
pub fn email(text: &str) -> ApiResult<String> {
    let email = text.trim().to_lowercase();
    let bad = || ApiError::bad_request("email address");
    if email.len() < 3 || email.len() > 254 {
        return Err(bad());
    }
    if email
        .chars()
        .any(|c| c.is_control() || c.is_whitespace() || "<>,;\"()[]\\".contains(c))
    {
        return Err(bad());
    }
    let (local, domain) = email.split_once('@').ok_or_else(bad)?;
    if local.is_empty() || local.len() > 64 || domain.contains('@') || !domain.contains('.') {
        return Err(bad());
    }
    if domain.starts_with('.') || domain.ends_with('.') || domain.contains("..") {
        return Err(bad());
    }
    Ok(email)
}

/// A key or tag of exactly `len` bytes in base64url.
pub fn bytes(text: &str, len: usize, what: &'static str) -> ApiResult<Vec<u8>> {
    decode_exact(text, len).ok_or_else(|| ApiError::bad_request(what))
}

pub fn identifier(text: &str, what: &'static str) -> ApiResult<()> {
    if is_id(text) {
        Ok(())
    } else {
        Err(ApiError::bad_request(what))
    }
}

/// A device name: 1 to 64 characters, no control characters.
pub fn device_name(text: &str) -> ApiResult<String> {
    let name = text.trim();
    if name.is_empty() || name.chars().count() > 64 || name.chars().any(char::is_control) {
        return Err(ApiError::bad_request("device name"));
    }
    Ok(name.to_owned())
}

pub fn platform(text: &str) -> ApiResult<String> {
    // `web` is the website: it manages the account and never holds keys.
    if [
        "macos", "windows", "linux", "ios", "android", "web", "other",
    ]
    .contains(&text)
    {
        Ok(text.to_owned())
    } else {
        Err(ApiError::bad_request("platform"))
    }
}

/// The wrapped key every account stores: format byte, nonce, key, tag.
pub const WRAPPED_KEY_LEN: usize = 1 + 24 + 32 + 16;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn emails_are_normalized_and_odd_ones_refused() {
        assert_eq!(email("  Kim@Example.COM ").unwrap(), "kim@example.com");
        for bad in [
            "",
            "a",
            "a@b",
            "@b.c",
            "a@@b.c",
            "a b@c.d",
            "a@b..c",
            "a@.c.d",
            "a@b.c.",
            "<a>@b.c",
            &format!("{}@b.c", "x".repeat(65)),
        ] {
            assert!(email(bad).is_err(), "{bad}");
        }
        assert!(email("한국@예시.kr").is_ok());
    }

    #[test]
    fn kdf_parameters_have_a_floor_and_a_ceiling() {
        assert!(Kdf::standard((65_536, 3, 1)).validate().is_ok());
        for (m, t, p) in [
            (19_455, 3, 1),
            (1_048_577, 3, 1),
            (65_536, 1, 1),
            (65_536, 13, 1),
            (65_536, 3, 0),
            (65_536, 3, 5),
        ] {
            assert!(Kdf::standard((m, t, p)).validate().is_err());
        }
        let mut other = Kdf::standard((65_536, 3, 1));
        other.alg = "pbkdf2".into();
        assert!(other.validate().is_err());
    }

    #[test]
    fn names_and_platforms_are_checked() {
        assert_eq!(device_name("  MacBook Pro ").unwrap(), "MacBook Pro");
        assert!(device_name("").is_err());
        assert!(device_name(&"x".repeat(65)).is_err());
        assert!(device_name("a\nb").is_err());
        assert!(platform("ios").is_ok());
        assert!(platform("plan9").is_err());
        assert!(bytes("AAAA", 3, "k").is_ok());
        assert!(bytes("AAAA", 4, "k").is_err());
    }
}
