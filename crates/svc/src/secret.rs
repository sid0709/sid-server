//! Randomness and comparisons for secrets.

use subtle::ConstantTimeEq;

/// Whether two byte strings are equal, taking the same time wherever they differ. (A difference
/// in length shows, which is fine for tokens of one fixed length.)
pub fn ct_eq(a: &[u8], b: &[u8]) -> bool {
    a.ct_eq(b).into()
}

/// `N` random bytes from the operating system.
///
/// # Panics
/// When the system has no randomness at all, which is not a state to carry on from.
pub fn random_bytes<const N: usize>() -> [u8; N] {
    let mut bytes = [0u8; N];
    getrandom::fill(&mut bytes).expect("the operating system provides randomness");
    bytes
}

/// `len` random bytes as lowercase hexadecimal (`2 * len` characters).
pub fn random_hex(len: usize) -> String {
    let mut bytes = vec![0u8; len];
    getrandom::fill(&mut bytes).expect("the operating system provides randomness");
    let mut text = String::with_capacity(len * 2);
    for byte in bytes {
        text.push(char::from(b"0123456789abcdef"[usize::from(byte >> 4)]));
        text.push(char::from(b"0123456789abcdef"[usize::from(byte & 15)]));
    }
    text
}

/// `len` characters drawn evenly from `alphabet` (at most 256 symbols), without the bias a plain
/// remainder would add.
pub fn random_string(alphabet: &[u8], len: usize) -> String {
    assert!(!alphabet.is_empty() && alphabet.len() <= 256);
    let usable = 256 - 256 % alphabet.len();
    let mut text = String::with_capacity(len);
    let mut pool = [0u8; 64];
    let mut used = pool.len();
    while text.len() < len {
        if used == pool.len() {
            getrandom::fill(&mut pool).expect("the operating system provides randomness");
            used = 0;
        }
        let byte = usize::from(pool[used]);
        used += 1;
        if byte < usable {
            text.push(char::from(alphabet[byte % alphabet.len()]));
        }
    }
    text
}

/// The characters of readable codes: no `i`, `l`, `o`, `0` or `1`, which are easy to confuse.
pub const READABLE: &[u8] = b"abcdefghjkmnpqrstuvwxyz23456789";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn comparison_and_randomness_behave() {
        assert!(ct_eq(b"abc", b"abc"));
        assert!(!ct_eq(b"abc", b"abd"));
        assert!(!ct_eq(b"abc", b"ab"));
        assert_eq!(random_hex(16).len(), 32);
        assert_ne!(random_hex(16), random_hex(16));
        assert_ne!(random_bytes::<16>(), random_bytes::<16>());
        let text = random_string(READABLE, 500);
        assert_eq!(text.len(), 500);
        assert!(text.bytes().all(|byte| READABLE.contains(&byte)));
        // Every symbol shows up in 500 draws from 31 (the chance of one missing is below 1e-6).
        assert!(
            READABLE
                .iter()
                .all(|symbol| text.as_bytes().contains(symbol))
        );
    }
}
