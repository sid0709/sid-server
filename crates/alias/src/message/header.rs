//! Header values: safe display names and phrases, and the fields made from them.

use super::*;

// ---- header values ---------------------------------------------------------------------------

/// A display name that is safe in a header: no control characters, quotes, backslashes or angle
/// brackets, single spaces, at most `limit` characters.
pub fn sanitize_display(text: &str, limit: usize) -> String {
    let cleaned: String = text
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .filter(|c| !matches!(c, '"' | '\\' | '<' | '>'))
        .collect();
    let collapsed = cleaned.split_whitespace().collect::<Vec<_>>().join(" ");
    collapsed.chars().take(limit).collect()
}

/// `text` as a header phrase: a quoted string when it is plain ASCII, otherwise RFC 2047
/// encoded-words (UTF-8, base64) of at most 75 characters each, folded onto continuation lines.
pub fn phrase(text: &str) -> String {
    if text.is_ascii() {
        return format!("\"{text}\"");
    }
    let mut words: Vec<String> = Vec::new();
    let mut chunk = String::new();
    for c in text.chars() {
        if chunk.len() + c.len_utf8() > 45 {
            words.push(encoded_word(&chunk));
            chunk.clear();
        }
        chunk.push(c);
    }
    if !chunk.is_empty() {
        words.push(encoded_word(&chunk));
    }
    words.join("\r\n ")
}

fn encoded_word(text: &str) -> String {
    format!("=?UTF-8?B?{}?=", STANDARD.encode(text.as_bytes()))
}

/// The `From` field naming the real sender, sent from `address`.
pub fn from_field(sender: Option<&Mailbox>, address: &str) -> Vec<u8> {
    let display = match sender {
        Some(sender) => {
            let name = sanitize_display(sender.name.as_deref().unwrap_or(""), 80);
            if name.is_empty() || name.eq_ignore_ascii_case(&sender.address) {
                sender.address.clone()
            } else {
                format!("{name} ({})", sender.address)
            }
        }
        None => "unknown sender".to_owned(),
    };
    format!("From: {} <{address}>\r\n", phrase(&display)).into_bytes()
}

pub(super) fn field(name: &str, value: &str) -> Vec<u8> {
    debug_assert!(!value.contains(['\r', '\n']));
    format!("{name}: {value}\r\n").into_bytes()
}
