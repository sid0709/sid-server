//! The copy of the account key kept for an account without end-to-end encryption (`docs/federated-sign-in.md` 4.12):
//! a new device that signs in is handed it, with nothing to approve. Each copy is sealed under a key made from the
//! token seed, which is neither in the database nor in its backups, and is bound to its account.

use ring::{
    aead::{self, Aad, LessSafeKey, Nonce, UnboundKey},
    hkdf,
    rand::{SecureRandom, SystemRandom},
};
use zeroize::Zeroizing;

pub struct KeyCopies {
    key: LessSafeKey,
}

impl KeyCopies {
    pub fn from_seed(seed: &[u8; 32]) -> Self {
        let prk = hkdf::Salt::new(hkdf::HKDF_SHA256, b"sid key copy v1").extract(seed);
        let okm = prk
            .expand(&[b"sealing"], &aead::CHACHA20_POLY1305)
            .expect("one key is well within what HKDF can give");
        Self {
            key: LessSafeKey::new(UnboundKey::from(okm)),
        }
    }

    /// `nonce || ciphertext || tag`; none when the system gives no randomness.
    pub fn seal(&self, account_id: &str, key: &[u8]) -> Option<Vec<u8>> {
        let mut nonce = [0u8; aead::NONCE_LEN];
        SystemRandom::new().fill(&mut nonce).ok()?;
        let mut sealed = Zeroizing::new(key.to_vec());
        self.key
            .seal_in_place_append_tag(
                Nonce::assume_unique_for_key(nonce),
                Aad::from(account_id.as_bytes()),
                &mut *sealed,
            )
            .ok()?;
        Some([&nonce[..], &sealed].concat())
    }

    /// The key in `sealed`, if it was sealed for `account_id` under this server's seed.
    pub fn open(&self, account_id: &str, sealed: &[u8]) -> Option<Zeroizing<Vec<u8>>> {
        let (nonce, body) = sealed.split_at_checked(aead::NONCE_LEN)?;
        let nonce = Nonce::try_assume_unique_for_key(nonce).ok()?;
        let mut body = Zeroizing::new(body.to_vec());
        let length = self
            .key
            .open_in_place(nonce, Aad::from(account_id.as_bytes()), &mut body)
            .ok()?
            .len();
        body.truncate(length);
        Some(body)
    }
}

#[cfg(test)]
mod tests {
    use super::KeyCopies;

    #[test]
    fn a_copy_opens_for_its_account_and_this_server_alone() {
        let copies = KeyCopies::from_seed(&[1; 32]);
        let sealed = copies.seal("account-a", &[7; 32]).unwrap();
        assert!(!sealed.windows(32).any(|window| window == [7; 32]));
        assert_eq!(
            copies.open("account-a", &sealed).unwrap().as_slice(),
            [7; 32]
        );
        assert!(copies.open("account-b", &sealed).is_none());
        assert!(
            KeyCopies::from_seed(&[2; 32])
                .open("account-a", &sealed)
                .is_none()
        );
        let mut changed = sealed.clone();
        changed[20] ^= 1;
        assert!(copies.open("account-a", &changed).is_none());
        assert!(copies.open("account-a", &sealed[..8]).is_none());
    }
}
