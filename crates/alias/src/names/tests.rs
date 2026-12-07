use super::*;
use std::collections::HashSet;

#[test]
fn local_parts_have_the_documented_shape() {
    for _ in 0..200 {
        let local = random_local();
        let parts: Vec<&str> = local.split('-').collect();
        assert_eq!(parts.len(), 3, "{local}");
        assert!(parts[0].len() >= 2 && parts[1].len() >= 2, "{local}");
        assert!(parts[0].bytes().all(|b| b.is_ascii_lowercase()), "{local}");
        assert!(parts[1].bytes().all(|b| b.is_ascii_lowercase()), "{local}");
        assert_eq!(parts[2].len(), 6, "{local}");
        assert!(parts[2].bytes().all(|b| READABLE.contains(&b)), "{local}");
        assert!(local.len() <= 40);
        assert!(crate::address::valid_address(&format!(
            "{local}@alias.test"
        )));
    }
}

#[test]
fn they_do_not_repeat() {
    let seen: HashSet<String> = (0..5000).map(|_| random_local()).collect();
    assert_eq!(seen.len(), 5000);
}

#[test]
fn the_word_lists_have_no_empty_or_clashing_entries() {
    for list in [&ADJECTIVES, &NOUNS] {
        assert!(list.iter().all(|entry| {
            entry.len() >= 2 && entry.bytes().all(|byte| byte.is_ascii_lowercase())
        }));
        let words: HashSet<&&str> = list.iter().collect();
        assert_eq!(words.len(), 256, "a word is listed twice");
    }
}
