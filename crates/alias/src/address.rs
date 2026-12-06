//! Email addresses: a strict check, and the `<path> PARAM=value` form SMTP commands use.
//!
//! The check is deliberately narrower than RFC 5322: ASCII only, no quoted local parts, no
//! comments, no address literals. Anything outside it is refused, which is what a forwarder wants:
//! an address that can carry a line break or a second recipient never reaches a header or a command.

use crate::config::valid_domain;

/// Characters allowed in a local part besides letters and digits.
const LOCAL_SPECIALS: &[u8] = b"!#$%&'*+/=?^_`{|}~.-";

/// Whether `text` is a plain `local@domain` address.
pub fn valid_address(text: &str) -> bool {
    split(text).is_some()
}

/// The local part and the domain of a plain address.
pub fn split(text: &str) -> Option<(&str, &str)> {
    if text.len() > 254 {
        return None;
    }
    let (local, domain) = text.rsplit_once('@')?;
    let local_ok = !local.is_empty()
        && local.len() <= 64
        && !local.starts_with('.')
        && !local.ends_with('.')
        && !local.contains("..")
        && local
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || LOCAL_SPECIALS.contains(&byte));
    (local_ok && valid_domain(&domain.to_ascii_lowercase())).then_some((local, domain))
}

/// An address as it is compared: ASCII lowercase.
pub fn normalize(text: &str) -> String {
    text.trim().to_ascii_lowercase()
}

/// What follows `MAIL FROM:` or `RCPT TO:`.
#[derive(Debug, PartialEq, Eq)]
pub struct PathArgs {
    /// The address between the angle brackets; empty for the null path `<>`.
    pub address: String,
    /// Parameters after it, names in uppercase.
    pub params: Vec<(String, String)>,
}

impl PathArgs {
    pub fn param(&self, name: &str) -> Option<&str> {
        self.params
            .iter()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.as_str())
    }
}

/// Reads `<user@example.com> SIZE=1000 BODY=8BITMIME`. A leading space is tolerated (some clients
/// send `MAIL FROM: <...>`). Source routes and quoted local parts are refused.
pub fn parse_path(text: &str, allow_null: bool) -> Option<PathArgs> {
    let text = text.trim_start();
    let rest = text.strip_prefix('<')?;
    let (inside, after) = rest.split_once('>')?;
    let address = inside.trim();
    if address.is_empty() {
        if !allow_null {
            return None;
        }
    } else if !valid_address(address) {
        return None;
    }
    let mut params = Vec::new();
    for word in after.split_ascii_whitespace() {
        let (key, value) = word.split_once('=').unwrap_or((word, ""));
        if key.is_empty() || value.len() > 256 {
            return None;
        }
        params.push((key.to_ascii_uppercase(), value.to_owned()));
        if params.len() > 8 {
            return None;
        }
    }
    Some(PathArgs {
        address: address.to_owned(),
        params,
    })
}

/// The part of `text` after `prefix`, when `text` starts with it in any case (`MAIL FROM:` ...).
pub fn after_keyword<'a>(text: &'a str, prefix: &str) -> Option<&'a str> {
    let head = text.get(..prefix.len())?;
    head.eq_ignore_ascii_case(prefix)
        .then(|| &text[prefix.len()..])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plain_addresses_pass_and_odd_ones_do_not() {
        for good in [
            "a@example.com",
            "first.last+tag@sub.example.co.kr",
            "o'brien@example.com",
            "x_y-z@example.com",
        ] {
            assert!(valid_address(good), "{good}");
        }
        for bad in [
            "",
            "a",
            "a@",
            "@example.com",
            "a@localhost",
            "a b@example.com",
            "a@exa mple.com",
            ".a@example.com",
            "a.@example.com",
            "a..b@example.com",
            "\"a b\"@example.com",
            "a@example.com\r\nBcc: x@y.com",
            "a@example.com>",
            "<a@example.com>",
            "a,b@example.com",
            "a@b@example.com",
            "ünï@example.com",
            "a@[127.0.0.1]",
            &format!("{}@example.com", "a".repeat(65)),
        ] {
            assert!(!valid_address(bad), "{bad:?}");
        }
    }

    #[test]
    fn paths_and_parameters_are_read() {
        let path = parse_path(" <Alice@Example.com> size=1234 BODY=8BITMIME", true).unwrap();
        assert_eq!(path.address, "Alice@Example.com");
        assert_eq!(path.param("SIZE"), Some("1234"));
        assert_eq!(path.param("BODY"), Some("8BITMIME"));
        assert_eq!(path.param("AUTH"), None);
        assert_eq!(parse_path("<>", true).unwrap().address, "");
        assert!(parse_path("<>", false).is_none());
        assert!(parse_path("alice@example.com", true).is_none());
        assert!(parse_path("<@relay.example:alice@example.com>", true).is_none());
        assert!(parse_path("<alice@example.com", true).is_none());
        assert!(parse_path("<a@example.com> =oops", true).is_none());
    }

    #[test]
    fn keywords_match_in_any_case() {
        assert_eq!(
            after_keyword("mail from:<a@b.co>", "MAIL FROM:"),
            Some("<a@b.co>")
        );
        assert_eq!(after_keyword("RCPT TO:<a@b.co>", "MAIL FROM:"), None);
        assert_eq!(after_keyword("MAIL", "MAIL FROM:"), None);
    }

    #[test]
    fn splitting_and_normalising() {
        assert_eq!(split("a@b.example"), Some(("a", "b.example")));
        assert_eq!(normalize(" A@B.Example "), "a@b.example");
    }
}
