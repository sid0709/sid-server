//! Forwarding: the message as it is sent on to the real address.

use super::header::field;
use super::*;

/// Which headers the original sender's mail system vouched for or put on the path; after a
/// forward they would be wrong.
const DROP_ON_FORWARD: &[&str] = &[
    "return-path",
    "delivered-to",
    "x-original-to",
    "x-sid-alias",
];
/// What is dropped as well when `From` is rewritten (the signatures cover the old `From`).
const DROP_WHEN_REWRITTEN: &[&str] = &[
    "dkim-signature",
    "domainkey-signature",
    "authentication-results",
    "received-spf",
    "arc-seal",
    "arc-message-signature",
    "arc-authentication-results",
];

/// What the forwarded message is built from.
pub struct ForwardOptions<'a> {
    /// `alias@domain`
    pub alias_address: &'a str,
    /// The address a reply goes to (`reply+<token>@domain`); `None` when replies are off.
    pub reply_address: Option<&'a str>,
    pub rewrite_from: bool,
    /// `Received: from ...` without its line break.
    pub received: &'a str,
    /// For a `Message-ID` and `Date` the message lacks.
    pub domain: &'a str,
    pub now: u64,
}

/// The message as it is sent to the real address.
pub fn build_forward(parsed: &Parsed, options: &ForwardOptions<'_>) -> Vec<u8> {
    let mut out: Vec<u8> = Vec::with_capacity(parsed.body().len() + 1024);
    out.extend_from_slice(&field("X-Sid-Alias", options.alias_address));
    out.extend_from_slice(&field("Received", options.received));
    let mut wrote_from = false;
    let (mut has_date, mut has_id) = (false, false);
    for item in &parsed.fields {
        let name = item.name.as_str();
        if DROP_ON_FORWARD.contains(&name) {
            continue;
        }
        if options.rewrite_from {
            if DROP_WHEN_REWRITTEN.contains(&name) || name.starts_with("arc-") {
                continue;
            }
            if name == "from" {
                if !wrote_from {
                    let address = options.reply_address.unwrap_or(options.alias_address);
                    out.extend_from_slice(&from_field(parsed.from.as_ref(), address));
                    wrote_from = true;
                }
                continue;
            }
            if name == "reply-to" {
                continue;
            }
        }
        has_date |= name == "date";
        has_id |= name == "message-id";
        out.extend_from_slice(&item.raw);
    }
    if options.rewrite_from {
        if !wrote_from {
            let address = options.reply_address.unwrap_or(options.alias_address);
            out.splice(0..0, from_field(parsed.from.as_ref(), address));
        }
        if options.reply_address.is_none()
            && let Some(contact) = parsed.contact()
        {
            // Replies are off: a reply goes straight to the sender (and from the person's own
            // address, which is why this mode is not the default).
            out.extend_from_slice(&field("Reply-To", &contact.address));
        }
    }
    if !has_date {
        out.extend_from_slice(&field("Date", &rfc2822(options.now)));
    }
    if !has_id {
        out.extend_from_slice(&field("Message-ID", &new_message_id(options.domain)));
    }
    out.extend_from_slice(b"\r\n");
    out.extend_from_slice(parsed.body());
    out
}
