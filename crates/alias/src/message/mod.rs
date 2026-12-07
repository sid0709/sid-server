//! Turning a received message into the one that is sent on.
//!
//! Forwarding: the message goes to the real address nearly untouched. Added: `X-Sid-Alias` and a
//! `Received` line. Removed: headers that claim a path or a verdict the message no longer has
//! (`Return-Path`, signatures and authentication results of the original sender). With
//! `rewrite_from` on, `From` becomes the alias's own reply address (so the message passes
//! DMARC from our domain and a reply goes back through us), with the real sender's name and
//! address in the display name.
//!
//! Replying: the message the person wrote is rebuilt from an allow-list of headers (subject,
//! threading, MIME structure) with a new `From` (the alias), `Date` and `Message-ID`, so nothing
//! of the real address or the person's mail program travels along.
//!
//! Every value that reaches a header is checked for line breaks first: a sender cannot add a
//! header, a recipient or a body line through a display name.

mod forward;
mod header;
mod parse;
mod reply;
mod stamp;

#[cfg(test)]
mod tests;

use base64::{Engine as _, engine::general_purpose::STANDARD};
use mail_parser::{Address, MessageParser};

use crate::address::valid_address;

/// A sender or a recipient as the message names them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Mailbox {
    pub name: Option<String>,
    /// Always passes `valid_address`.
    pub address: String,
}

/// One header field, as it was written (folded lines included, ending in CRLF).
#[derive(Clone, Debug)]
pub struct Field {
    /// Lowercase.
    pub name: String,
    pub raw: Vec<u8>,
}

/// A received message: its header fields, and where its body starts in `raw`.
#[derive(Debug)]
pub struct Parsed {
    pub raw: Vec<u8>,
    body_start: usize,
    pub fields: Vec<Field>,
    pub from: Option<Mailbox>,
    pub reply_to: Option<Mailbox>,
}

pub use forward::{ForwardOptions, build_forward};
pub use header::{from_field, phrase, sanitize_display};
pub use parse::normalize_newlines;
pub use reply::build_reply;
pub use stamp::{new_message_id, received_line, rfc2822};
