//! Replies: the message a correspondent gets when the person replies through an alias.

use super::header::field;
use super::*;

/// The fields of a message a reply carries over from what the person wrote.
const KEEP_ON_REPLY: &[&str] = &[
    "subject",
    "in-reply-to",
    "references",
    "mime-version",
    "content-type",
    "content-transfer-encoding",
    "content-disposition",
    "content-id",
    "content-description",
    "content-language",
    "importance",
];

/// The message sent to a correspondent when the person replies through an alias.
pub fn build_reply(
    parsed: &Parsed,
    alias_address: &str,
    to: &str,
    domain: &str,
    now: u64,
) -> Vec<u8> {
    let mut out: Vec<u8> = Vec::with_capacity(parsed.body().len() + 512);
    out.extend_from_slice(&field("From", alias_address));
    out.extend_from_slice(&field("To", to));
    out.extend_from_slice(&field("Date", &rfc2822(now)));
    out.extend_from_slice(&field("Message-ID", &new_message_id(domain)));
    for item in &parsed.fields {
        if KEEP_ON_REPLY.contains(&item.name.as_str()) {
            out.extend_from_slice(&item.raw);
        }
    }
    out.extend_from_slice(b"\r\n");
    out.extend_from_slice(parsed.body());
    out
}
