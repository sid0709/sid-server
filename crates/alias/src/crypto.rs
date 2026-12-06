//! The service's secrets at rest and in addresses.
//!
//! One master key (`SID_ALIAS_KEY`, 32 random bytes) gives two keys by HMAC-SHA256 with a label:
//! one encrypts what must be readable later (a person's real address, the address of someone who
//! wrote to an alias), the other makes keyed hashes (to find a record without storing the value in
//! the clear) and the check codes in bounce addresses. Sealed values are
//! `0x01 || nonce(24) || XChaCha20-Poly1305(ciphertext || tag)`, with the purpose and the owner
//! of the value as associated data, so a value cannot be moved to another column or account.

use chacha20poly1305::{
    XChaCha20Poly1305, XNonce,
    aead::{Aead, KeyInit, Payload},
};
use hmac::{Hmac, Mac};
use sha2::Sha256;
use sid_svc::secret::{ct_eq, random_bytes};

const FORMAT: u8 = 1;
const NONCE_LEN: usize = 24;
const TAG_LEN: usize = 16;

pub struct Vault {
    enc: [u8; 32],
    mac: [u8; 32],
}

fn hmac_sha256(key: &[u8], parts: &[&[u8]]) -> [u8; 32] {
    let mut mac = <Hmac<Sha256> as hmac::KeyInit>::new_from_slice(key)
        .expect("HMAC takes a key of any length");
    for part in parts {
        mac.update(part);
    }
    mac.finalize().into_bytes().into()
}

impl Vault {
    pub fn new(master: &[u8; 32]) -> Self {
        Self {
            enc: hmac_sha256(master, &[b"sid-alias encryption key v1"]),
            mac: hmac_sha256(master, &[b"sid-alias mac key v1"]),
        }
    }

    fn aad(purpose: &str, owner: &str) -> Vec<u8> {
        format!("sid-alias v1|{purpose}|{owner}").into_bytes()
    }

    /// Encrypts `plaintext` for `purpose` (a column) of `owner` (an account or alias id).
    pub fn seal(&self, purpose: &str, owner: &str, plaintext: &[u8]) -> Vec<u8> {
        let cipher =
            XChaCha20Poly1305::new_from_slice(&self.enc).expect("the key has the right length");
        let nonce = random_bytes::<NONCE_LEN>();
        let sealed = cipher
            .encrypt(
                &XNonce::from(nonce),
                Payload {
                    msg: plaintext,
                    aad: &Self::aad(purpose, owner),
                },
            )
            .expect("encryption of a short value cannot fail");
        let mut out = Vec::with_capacity(1 + NONCE_LEN + sealed.len());
        out.push(FORMAT);
        out.extend_from_slice(&nonce);
        out.extend_from_slice(&sealed);
        out
    }

    /// The plaintext of a sealed value, or `None` when it was changed, belongs elsewhere or was
    /// made with another key.
    pub fn open(&self, purpose: &str, owner: &str, sealed: &[u8]) -> Option<Vec<u8>> {
        if sealed.len() < 1 + NONCE_LEN + TAG_LEN || sealed[0] != FORMAT {
            return None;
        }
        let cipher = XChaCha20Poly1305::new_from_slice(&self.enc).ok()?;
        let nonce: [u8; NONCE_LEN] = sealed[1..=NONCE_LEN].try_into().ok()?;
        cipher
            .decrypt(
                &XNonce::from(nonce),
                Payload {
                    msg: &sealed[1 + NONCE_LEN..],
                    aad: &Self::aad(purpose, owner),
                },
            )
            .ok()
    }

    pub fn seal_text(&self, purpose: &str, owner: &str, text: &str) -> Vec<u8> {
        self.seal(purpose, owner, text.as_bytes())
    }

    pub fn open_text(&self, purpose: &str, owner: &str, sealed: &[u8]) -> Option<String> {
        String::from_utf8(self.open(purpose, owner, sealed)?).ok()
    }

    /// A keyed hash of `data` for `purpose`: the same input always gives the same output, and
    /// without the key the output says nothing about the input.
    pub fn hash(&self, purpose: &str, data: &[u8]) -> Vec<u8> {
        hmac_sha256(&self.mac, &[purpose.as_bytes(), b"\0", data]).to_vec()
    }

    /// The first `bytes` bytes of a keyed hash, as hexadecimal: a check code for an address.
    pub fn code(&self, purpose: &str, parts: &[&str], bytes: usize) -> String {
        let joined = parts.join("|");
        let full = self.hash(purpose, joined.as_bytes());
        hex(&full[..bytes.min(full.len())])
    }

    /// Whether `code` is the check code for these inputs (compared in constant time).
    pub fn code_matches(&self, purpose: &str, parts: &[&str], code: &str) -> bool {
        let bytes = code.len() / 2;
        ct_eq(self.code(purpose, parts, bytes).as_bytes(), code.as_bytes())
    }
}

pub fn hex(bytes: &[u8]) -> String {
    let mut text = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        text.push(char::from(b"0123456789abcdef"[usize::from(byte >> 4)]));
        text.push(char::from(b"0123456789abcdef"[usize::from(byte & 15)]));
    }
    text
}

/// SHA-256 of a token the service handed out, for storing instead of the token.
pub fn sha256(data: &[u8]) -> [u8; 32] {
    use sha2::Digest as _;
    Sha256::digest(data).into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sealed_values_open_only_for_their_purpose_and_owner() {
        let vault = Vault::new(&[1; 32]);
        let sealed = vault.seal_text("email", "acct_1", "me@example.org");
        assert_eq!(
            vault.open_text("email", "acct_1", &sealed).as_deref(),
            Some("me@example.org")
        );
        assert!(vault.open("email", "acct_2", &sealed).is_none());
        assert!(vault.open("contact", "acct_1", &sealed).is_none());
        assert!(!sealed.windows(14).any(|window| window == b"me@example.org"));
        // Two seals of one value differ (random nonce).
        assert_ne!(sealed, vault.seal_text("email", "acct_1", "me@example.org"));
    }

    #[test]
    fn tampering_and_other_keys_are_caught() {
        let vault = Vault::new(&[1; 32]);
        let mut sealed = vault.seal_text("email", "a", "x@y.zz");
        assert!(Vault::new(&[2; 32]).open("email", "a", &sealed).is_none());
        let last = sealed.len() - 1;
        sealed[last] ^= 1;
        assert!(vault.open("email", "a", &sealed).is_none());
        assert!(vault.open("email", "a", &[]).is_none());
        assert!(vault.open("email", "a", &[1; 20]).is_none());
        assert!(vault.open("email", "a", &[9; 60]).is_none());
    }

    #[test]
    fn hashes_are_keyed_and_separated_by_purpose() {
        let vault = Vault::new(&[1; 32]);
        assert_eq!(vault.hash("p", b"x"), vault.hash("p", b"x"));
        assert_ne!(vault.hash("p", b"x"), vault.hash("q", b"x"));
        assert_ne!(vault.hash("p", b"x"), Vault::new(&[2; 32]).hash("p", b"x"));
        // "ab" under purpose "c" must not equal "b" under purpose "ac".
        assert_ne!(vault.hash("c", b"ab"), vault.hash("ac", b"b"));
    }

    #[test]
    fn codes_check_in_constant_time_and_only_for_their_inputs() {
        let vault = Vault::new(&[1; 32]);
        let code = vault.code("bounce", &["alias_1", "20000"], 5);
        assert_eq!(code.len(), 10);
        assert!(vault.code_matches("bounce", &["alias_1", "20000"], &code));
        assert!(!vault.code_matches("bounce", &["alias_1", "20001"], &code));
        assert!(!vault.code_matches("bounce", &["alias_2", "20000"], &code));
        assert!(!vault.code_matches("reply", &["alias_1", "20000"], &code));
        assert!(!vault.code_matches("bounce", &["alias_1", "20000"], "0000000000"));
    }

    #[test]
    fn hmac_matches_rfc_4231_case_2() {
        let mac = hmac_sha256(b"Jefe", &[b"what do ya ", b"want for nothing?"]);
        assert_eq!(
            hex(&mac),
            "5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843"
        );
        assert_eq!(
            hex(&sha256(b"abc")),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }
}
