//! Readable random local parts for aliases: `calm-otter-k7p2xq`.
//!
//! An adjective and a noun from lists of 256 each (16 bits), then six characters from a 31-letter
//! alphabet without look-alikes (about 30 bits): 46 bits in all. The words make the address easy
//! to read out and to recognise in a list; the characters make it impossible to guess.

mod adjectives;
mod nouns;

#[cfg(test)]
mod tests;

use adjectives::ADJECTIVES;
use nouns::NOUNS;
use sid_svc::secret::{READABLE, random_bytes, random_string};

fn pick(words: &[&'static str; 256]) -> &'static str {
    // 256 words and a byte: every word is equally likely.
    words[usize::from(random_bytes::<1>()[0])]
}

/// A new local part. The caller makes sure it is not taken (and tries again when it is).
pub fn random_local() -> String {
    let adjective = pick(&ADJECTIVES);
    let noun = pick(&NOUNS);
    format!("{}-{}-{}", adjective, noun, random_string(READABLE, 6))
}
