//! Small helpers: values from the query string, bounded columns and the annotations as JSON.

use super::*;

/// The value of `name` in a query string, with `%XX` escapes decoded.
pub(super) fn query_value(query: Option<&str>, name: &str) -> Option<String> {
    query?
        .split('&')
        .filter_map(|pair| pair.split_once('='))
        .find(|(key, _)| *key == name)
        .and_then(|(_, value)| percent_decode(value))
}

fn percent_decode(text: &str) -> Option<String> {
    let bytes = text.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while at < bytes.len() {
        if bytes[at] == b'%' {
            let digits = text.get(at + 1..at + 3)?;
            decoded.push(u8::from_str_radix(digits, 16).ok()?);
            at += 3;
        } else {
            decoded.push(bytes[at]);
            at += 1;
        }
    }
    String::from_utf8(decoded).ok()
}

/// `text` cut to at most `max` characters.
pub(super) fn clip(text: &str, max: usize) -> String {
    text.chars().take(max).collect()
}

/// The annotations as a JSON object of at most [`ANNOTATIONS_MAX`] bytes *as written* (a control
/// character costs six bytes there, not one). An annotation that does not fit is left out and the
/// next, smaller one still gets its chance.
pub(super) fn annotations_json(fields: &BTreeMap<String, String>) -> String {
    let mut kept = serde_json::Map::new();
    // `{}`, then for each pair `"name":"value"` and a comma between pairs.
    let mut size = 2;
    for (name, value) in fields {
        let pair = json_len(name) + 1 + json_len(value);
        let comma = usize::from(!kept.is_empty());
        if size + comma + pair > ANNOTATIONS_MAX {
            continue;
        }
        size += comma + pair;
        kept.insert(name.clone(), serde_json::Value::String(value.clone()));
    }
    serde_json::Value::Object(kept).to_string()
}

/// The length of `text` as a JSON string, quotes and escapes included.
fn json_len(text: &str) -> usize {
    serde_json::to_string(text).map_or(usize::MAX / 4, |json| json.len())
}
