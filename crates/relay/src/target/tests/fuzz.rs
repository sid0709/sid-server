use super::*;

/// A small deterministic generator, so that a failure can be repeated.
struct Xorshift(u64);

impl Xorshift {
    fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }

    fn pick<'a>(&mut self, items: &'a [&'a str]) -> &'a str {
        items[(self.next() % items.len() as u64) as usize]
    }
}

#[test]
fn random_text_never_panics_and_what_parses_is_stable() {
    let pieces = [
        "0",
        "1",
        "7",
        "127",
        "255",
        "256",
        ".",
        ".",
        ":",
        ":",
        "[",
        "]",
        "::",
        "::1",
        "x",
        "0x",
        "a",
        "example",
        "-",
        "_",
        "%",
        "@",
        "/",
        "\\",
        "#",
        " ",
        "\t",
        "\u{e4}",
        "com",
        "localhost",
        "443",
        "99999",
        "ffff",
        "::ffff:",
        "xn--",
    ];
    let mut random = Xorshift(0x9e37_79b9_7f4a_7c15);
    let mut parsed = 0;
    for _ in 0..60_000 {
        let mut text = String::new();
        for _ in 0..(random.next() % 9) {
            text.push_str(random.pick(&pieces));
        }
        for default in [None, Some(80)] {
            if let Ok(target) = parse_authority(&text, default) {
                parsed += 1;
                // Writing a target down and reading it again gives the same target.
                assert_eq!(
                    parse_authority(&target.authority(), None),
                    Ok(target.clone()),
                    "{text:?}"
                );
                if let Host::Name(name) = &target.host {
                    assert!(
                        name.len() <= 253 && !name.ends_with('.') && !name.starts_with('.'),
                        "{text:?}"
                    );
                    assert_eq!(name, &name.to_ascii_lowercase());
                    assert!(
                        name.bytes()
                            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'.'),
                        "{text:?}"
                    );
                }
            }
        }
    }
    assert!(
        parsed > 100,
        "the generator should produce some valid targets ({parsed})"
    );
}
