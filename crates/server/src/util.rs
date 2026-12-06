//! Small helpers: time, random identifiers, base64url, hashing.

use std::sync::{
    Arc,
    atomic::{AtomicI64, Ordering},
};
use std::time::{SystemTime, UNIX_EPOCH};

use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
use sha2::{Digest, Sha256};

/// The server's clock. Tests move it with [`Clock::advance`].
#[derive(Clone, Default)]
pub struct Clock {
    offset: Arc<AtomicI64>,
}

impl Clock {
    /// Unix seconds.
    pub fn now(&self) -> u64 {
        let real = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |elapsed| elapsed.as_secs() as i64);
        (real + self.offset.load(Ordering::Relaxed)).max(0) as u64
    }

    /// Unix milliseconds.
    pub fn now_millis(&self) -> u64 {
        let real = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |elapsed| elapsed.as_millis() as i64);
        (real + self.offset.load(Ordering::Relaxed) * 1000).max(0) as u64
    }

    /// Moves the clock forward (tests).
    pub fn advance(&self, seconds: i64) {
        self.offset.fetch_add(seconds, Ordering::Relaxed);
    }
}

/// `N` random bytes from the operating system.
pub fn random_bytes<const N: usize>() -> [u8; N] {
    let mut bytes = [0u8; N];
    getrandom::fill(&mut bytes).expect("the system random number generator failed");
    bytes
}

/// A new 16-byte identifier as base64url (22 characters).
pub fn random_id() -> String {
    encode(random_bytes::<16>())
}

pub fn encode(bytes: impl AsRef<[u8]>) -> String {
    URL_SAFE_NO_PAD.encode(bytes)
}

/// Strict base64url without padding.
pub fn decode(text: &str) -> Option<Vec<u8>> {
    URL_SAFE_NO_PAD.decode(text).ok()
}

pub fn decode_exact(text: &str, len: usize) -> Option<Vec<u8>> {
    decode(text).filter(|bytes| bytes.len() == len)
}

/// Whether `text` is a 16-byte identifier in base64url.
pub fn is_id(text: &str) -> bool {
    text.len() == 22 && decode_exact(text, 16).is_some()
}

pub fn sha256(data: &[u8]) -> [u8; 32] {
    Sha256::digest(data).into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identifiers_are_22_characters_and_valid() {
        let id = random_id();
        assert_eq!(id.len(), 22);
        assert!(is_id(&id));
        assert_ne!(id, random_id());
        assert!(!is_id("short"));
        assert!(!is_id(&"=".repeat(22)));
        assert!(decode("ab=").is_none());
    }

    #[test]
    fn the_clock_can_be_moved() {
        let clock = Clock::default();
        let before = clock.now();
        clock.advance(100);
        assert!(clock.now() >= before + 100);
        assert!(clock.now_millis() >= (before + 100) * 1000);
    }
}
