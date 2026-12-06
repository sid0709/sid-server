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

/// Line breaks as CRLF, and only CRLF: a bare LF or CR is turned into one. Every program that
/// reads the message later (here and at the outbound relay) then agrees where lines and the end of
/// the data are, which closes the "SMTP smuggling" trick of ending the data in a way only one of
/// two servers recognises. A message that is clean already is returned as it is, without a copy.
pub fn normalize_newlines(raw: Vec<u8>) -> Vec<u8> {
    let clean = raw.iter().enumerate().all(|(at, byte)| match byte {
        b'\n' => at > 0 && raw[at - 1] == b'\r',
        b'\r' => raw.get(at + 1) == Some(&b'\n'),
        _ => true,
    });
    if clean {
        return raw;
    }
    let mut out = Vec::with_capacity(raw.len() + raw.len() / 64);
    let mut at = 0;
    while at < raw.len() {
        match raw[at] {
            b'\r' if raw.get(at + 1) == Some(&b'\n') => {
                out.extend_from_slice(b"\r\n");
                at += 2;
            }
            b'\r' | b'\n' => {
                out.extend_from_slice(b"\r\n");
                at += 1;
            }
            byte => {
                out.push(byte);
                at += 1;
            }
        }
    }
    out
}

/// The length of the header block (with its final CRLF) and where the body starts, in a
/// CRLF-normalised message.
fn split_blocks(raw: &[u8]) -> (usize, usize) {
    if raw.starts_with(b"\r\n") {
        return (0, 2);
    }
    match raw.windows(4).position(|window| window == b"\r\n\r\n") {
        Some(at) => (at + 2, at + 4),
        None => (raw.len(), raw.len()),
    }
}

fn split_fields(headers: &[u8]) -> Vec<Field> {
    let mut fields: Vec<Field> = Vec::new();
    for line in headers.split_inclusive(|byte| *byte == b'\n') {
        let continuation = matches!(line.first(), Some(b' ' | b'\t'));
        if continuation {
            if let Some(last) = fields.last_mut() {
                last.raw.extend_from_slice(line);
            }
            continue;
        }
        let Some(colon) = line.iter().position(|byte| *byte == b':') else {
            continue;
        };
        let name = &line[..colon];
        let valid = !name.is_empty()
            && name
                .iter()
                .all(|byte| byte.is_ascii_graphic() && *byte != b':');
        if !valid {
            continue;
        }
        let mut raw = line.to_vec();
        if !raw.ends_with(b"\r\n") {
            raw.extend_from_slice(b"\r\n");
        }
        fields.push(Field {
            name: String::from_utf8_lossy(name).to_ascii_lowercase(),
            raw,
        });
    }
    fields
}

fn mailbox_of(address: Option<&Address<'_>>) -> Option<Mailbox> {
    let addr = address?.iter().find(|addr| addr.address().is_some())?;
    let email = addr.address()?.trim();
    valid_address(email).then(|| Mailbox {
        name: addr
            .name()
            .map(|name| name.trim().to_owned())
            .filter(|name| !name.is_empty()),
        address: email.to_owned(),
    })
}

impl Parsed {
    /// Splits a message that already uses CRLF line breaks (see [`normalize_newlines`]). `None`
    /// when it has no header field at all (then it is not a message).
    pub fn parse(raw: Vec<u8>) -> Option<Self> {
        let (header_len, body_start) = split_blocks(&raw);
        let headers = &raw[..header_len];
        let fields = split_fields(headers);
        if fields.is_empty() {
            return None;
        }
        let parsed = MessageParser::default().parse_headers(headers);
        let (from, reply_to) = match &parsed {
            Some(message) => (mailbox_of(message.from()), mailbox_of(message.reply_to())),
            None => (None, None),
        };
        Some(Self {
            raw,
            body_start,
            fields,
            from,
            reply_to,
        })
    }

    pub fn body(&self) -> &[u8] {
        &self.raw[self.body_start..]
    }

    /// Whom a reply to this message should go to: `Reply-To`, else `From`.
    pub fn contact(&self) -> Option<&Mailbox> {
        self.reply_to.as_ref().or(self.from.as_ref())
    }
}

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

fn field(name: &str, value: &str) -> Vec<u8> {
    debug_assert!(!value.contains(['\r', '\n']));
    format!("{name}: {value}\r\n").into_bytes()
}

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

/// A `Message-ID` value (with angle brackets) at `domain`.
pub fn new_message_id(domain: &str) -> String {
    format!("<{}@{domain}>", sid_svc::secret::random_hex(12))
}

/// A `Received` field value for a message that came in over SMTP.
pub fn received_line(
    helo: &str,
    peer_ip: &str,
    hostname: &str,
    tls: bool,
    id: &str,
    alias: &str,
    now: u64,
) -> String {
    let helo: String = helo
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | ':' | '[' | ']'))
        .take(100)
        .collect();
    let helo = if helo.is_empty() {
        "unknown".into()
    } else {
        helo
    };
    format!(
        "from {helo} ([{peer_ip}]) by {hostname} with {} id {id} for <{alias}>; {}",
        if tls { "ESMTPS" } else { "ESMTP" },
        rfc2822(now)
    )
}

/// `Sat, 06 Dec 2026 11:49:00 +0000`
pub fn rfc2822(unix: u64) -> String {
    const DAYS: [&str; 7] = ["Thu", "Fri", "Sat", "Sun", "Mon", "Tue", "Wed"];
    const MONTHS: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    let days = i64::try_from(unix / 86_400).unwrap_or(0);
    let seconds = unix % 86_400;
    // Civil date from a day count (Howard Hinnant's algorithm).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let day_of_era = z.rem_euclid(146_097);
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_index = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_index + 2) / 5 + 1;
    let month = if month_index < 10 {
        month_index + 3
    } else {
        month_index - 9
    };
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    format!(
        "{}, {day:02} {} {year} {:02}:{:02}:{:02} +0000",
        DAYS[usize::try_from(days.rem_euclid(7)).unwrap_or(0)],
        MONTHS[usize::try_from(month - 1).unwrap_or(0)],
        seconds / 3600,
        seconds % 3600 / 60,
        seconds % 60
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: u64 = 1_796_557_740; // Sun, 06 Dec 2026 11:49:00 +0000

    fn parse(text: &str) -> Parsed {
        Parsed::parse(normalize_newlines(text.as_bytes().to_vec())).unwrap()
    }

    fn options<'a>(reply: Option<&'a str>, rewrite: bool) -> ForwardOptions<'a> {
        ForwardOptions {
            alias_address: "calm-otter-abc234@alias.test",
            reply_address: reply,
            rewrite_from: rewrite,
            received: "from mail.sender.example ([203.0.113.7]) by alias.test with ESMTP id x for <calm-otter-abc234@alias.test>; Sun, 06 Dec 2026 11:49:00 +0000",
            domain: "alias.test",
            now: NOW,
        }
    }

    fn text(bytes: &[u8]) -> String {
        String::from_utf8(bytes.to_vec()).unwrap()
    }

    #[test]
    fn dates_are_formatted_for_headers() {
        assert_eq!(rfc2822(NOW), "Sun, 06 Dec 2026 11:49:00 +0000");
        assert_eq!(rfc2822(0), "Thu, 01 Jan 1970 00:00:00 +0000");
        assert_eq!(rfc2822(951_782_400), "Tue, 29 Feb 2000 00:00:00 +0000");
        assert_eq!(rfc2822(1_709_164_800), "Thu, 29 Feb 2024 00:00:00 +0000");
    }

    #[test]
    fn line_endings_are_made_uniform() {
        let norm = |bytes: &[u8]| normalize_newlines(bytes.to_vec());
        assert_eq!(
            norm(b"a\nb\r\nc\rd\r\n\r\n.\n"),
            b"a\r\nb\r\nc\r\nd\r\n\r\n.\r\n"
        );
        assert_eq!(norm(b""), b"");
        assert_eq!(norm(b"clean\r\n"), b"clean\r\n");
        // The smuggling shapes all become a plain CRLF-dot-CRLF or nothing special.
        assert_eq!(norm(b"x\n.\ny"), b"x\r\n.\r\ny");
        assert_eq!(norm(b"x\r"), b"x\r\n");
    }

    #[test]
    fn a_message_is_split_into_fields_and_a_body() {
        let parsed = parse(
            "From: Ann <ann@sender.example>\nSubject: Hi\n there\nX-Odd\nTo: a@b.example\n\nBody line\n",
        );
        let names: Vec<&str> = parsed.fields.iter().map(|f| f.name.as_str()).collect();
        assert_eq!(names, ["from", "subject", "to"]);
        assert_eq!(text(&parsed.fields[1].raw), "Subject: Hi\r\n there\r\n");
        assert_eq!(text(parsed.body()), "Body line\r\n");
        assert_eq!(parsed.from.as_ref().unwrap().address, "ann@sender.example");
        assert_eq!(parsed.from.as_ref().unwrap().name.as_deref(), Some("Ann"));
        assert!(Parsed::parse(b"no header at all\r\n".to_vec()).is_none());
        assert!(Parsed::parse(Vec::new()).is_none());
    }

    #[test]
    fn the_contact_is_reply_to_before_from_and_must_be_a_plain_address() {
        let parsed = parse("From: a@x.example\nReply-To: list@x.example\n\n.\n");
        assert_eq!(parsed.contact().unwrap().address, "list@x.example");
        let parsed = parse("From: a@x.example\n\n");
        assert_eq!(parsed.contact().unwrap().address, "a@x.example");
        let parsed = parse("From: \"weird\" <not an address>\nSubject: x\n\n");
        assert!(parsed.contact().is_none());
        let parsed = parse("Subject: no from\n\n");
        assert!(parsed.contact().is_none());
    }

    #[test]
    fn forwarding_rewrites_from_to_the_reply_address_and_adds_the_trace() {
        let parsed = parse(
            "Return-Path: <bounce@sender.example>\nReceived: from a by b\nDKIM-Signature: v=1; d=sender.example\nAuthentication-Results: x; dkim=pass\nFrom: \"Ann Sender\" <ann@sender.example>\nReply-To: ann@elsewhere.example\nTo: calm-otter-abc234@alias.test\nSubject: Hello\nDate: Sun, 06 Dec 2026 10:00:00 +0000\nMessage-ID: <1@sender.example>\nX-Sid-Alias: forged@alias.test\n\nHi!\n",
        );
        let out = text(&build_forward(
            &parsed,
            &options(Some("reply+aabbcc@alias.test"), true),
        ));
        assert!(out.starts_with(
            "X-Sid-Alias: calm-otter-abc234@alias.test\r\nReceived: from mail.sender.example"
        ));
        assert!(
            out.contains("From: \"Ann Sender (ann@sender.example)\" <reply+aabbcc@alias.test>\r\n")
        );
        assert!(out.contains("To: calm-otter-abc234@alias.test\r\nSubject: Hello\r\n"));
        for gone in [
            "Return-Path",
            "DKIM-Signature",
            "Authentication-Results",
            "Reply-To",
            "forged@alias.test",
        ] {
            assert!(!out.contains(gone), "{gone} should be gone:\n{out}");
        }
        assert!(out.contains("Received: from a by b\r\n"));
        assert!(out.ends_with("\r\n\r\nHi!\r\n"));
        // Exactly one X-Sid-Alias, and the header block is well formed.
        assert_eq!(out.matches("X-Sid-Alias").count(), 1);
    }

    #[test]
    fn without_rewriting_the_message_keeps_its_from_and_signatures() {
        let parsed = parse(
            "DKIM-Signature: v=1; d=sender.example\nFrom: Ann <ann@sender.example>\nReply-To: r@sender.example\nSubject: Hi\n\nbody\n",
        );
        let out = text(&build_forward(&parsed, &options(None, false)));
        assert!(out.contains("DKIM-Signature: v=1; d=sender.example\r\n"));
        assert!(out.contains("From: Ann <ann@sender.example>\r\n"));
        assert!(out.contains("Reply-To: r@sender.example\r\n"));
        assert!(out.contains("X-Sid-Alias: calm-otter-abc234@alias.test\r\n"));
    }

    #[test]
    fn with_replies_off_a_rewritten_from_keeps_replies_going_to_the_sender() {
        let parsed = parse(
            "From: Ann <ann@sender.example>\nReply-To: list@sender.example\nSubject: Hi\n\nbody\n",
        );
        let out = text(&build_forward(&parsed, &options(None, true)));
        assert!(
            out.contains("From: \"Ann (ann@sender.example)\" <calm-otter-abc234@alias.test>\r\n")
        );
        assert!(out.contains("Reply-To: list@sender.example\r\n"));
    }

    #[test]
    fn a_missing_date_and_message_id_are_supplied_and_a_missing_from_is_added() {
        let parsed = parse("Subject: bare\n\nbody\n");
        let out = text(&build_forward(
            &parsed,
            &options(Some("reply+aa@alias.test"), true),
        ));
        assert!(out.contains("From: \"unknown sender\" <reply+aa@alias.test>\r\n"));
        assert!(out.contains("Date: Sun, 06 Dec 2026 11:49:00 +0000\r\n"));
        assert!(out.contains("@alias.test>\r\n\r\nbody"));
        assert!(out.contains("Message-ID: <"));
    }

    #[test]
    fn a_display_name_cannot_add_headers_or_break_out_of_its_quotes() {
        let mut parsed = parse("Subject: x\n\nb\n");
        parsed.from = Some(Mailbox {
            name: Some("Evil\r\nBcc: victim@x.example\" <x@y.example>".into()),
            address: "e@evil.example".into(),
        });
        let out = text(&build_forward(
            &parsed,
            &options(Some("reply+aa@alias.test"), true),
        ));
        assert_eq!(out.matches("Bcc:").count(), 1, "{out}");
        let from_line = out.lines().find(|line| line.starts_with("From:")).unwrap();
        assert!(
            from_line.contains("Evil Bcc: victim@x.example x@y.example (e@evil.example)"),
            "{from_line}"
        );
        assert!(!out.contains("\r\nBcc:"));
        assert_eq!(sanitize_display("a\tb\u{0}c  d", 10), "a b c d");
        assert_eq!(sanitize_display(&"x".repeat(200), 80).len(), 80);
    }

    #[test]
    fn non_ascii_names_become_encoded_words_that_fit_the_line_limit() {
        let parsed = parse("From: =?UTF-8?B?7ZmN6ri464+Z?= <hong@sender.example>\n\nb\n");
        let from = parsed.from.clone().unwrap();
        assert_eq!(from.name.as_deref(), Some("홍길동"));
        let out = text(&build_forward(
            &parsed,
            &options(Some("reply+aa@alias.test"), true),
        ));
        assert!(out.contains("From: =?UTF-8?B?"), "{out}");
        for line in out.split("\r\n") {
            assert!(line.len() <= 998);
        }
        // A long Korean name is split into several encoded words, none over 75 characters.
        let long = phrase(&"가나다라마바사".repeat(12));
        assert!(long.split("\r\n ").count() > 1);
        assert!(
            long.split("\r\n ")
                .all(|word| word.len() <= 75 && word.starts_with("=?UTF-8?B?"))
        );
    }

    #[test]
    fn a_reply_carries_only_what_belongs_to_the_message() {
        let parsed = parse(
            "Received: from laptop.home ([192.168.1.20]) by smtp.gmail.com\nX-Mailer: Secret Client 1.0\nX-Originating-IP: [198.51.100.9]\nMessage-ID: <real@gmail.com>\nFrom: Me <me@example.org>\nTo: reply+aabbcc@alias.test\nDate: Sun, 06 Dec 2026 01:00:00 +0900\nSubject: Re: Hello\nIn-Reply-To: <1@sender.example>\nReferences: <1@sender.example>\nMIME-Version: 1.0\nContent-Type: text/plain; charset=utf-8\nContent-Transfer-Encoding: 8bit\n\nThanks!\n",
        );
        let out = text(&build_reply(
            &parsed,
            "calm-otter-abc234@alias.test",
            "ann@sender.example",
            "alias.test",
            NOW,
        ));
        assert!(out.starts_with("From: calm-otter-abc234@alias.test\r\nTo: ann@sender.example\r\nDate: Sun, 06 Dec 2026 11:49:00 +0000\r\nMessage-ID: <"));
        for kept in [
            "Subject: Re: Hello",
            "In-Reply-To: <1@sender.example>",
            "References: <1@sender.example>",
            "Content-Type: text/plain; charset=utf-8",
            "MIME-Version: 1.0",
        ] {
            assert!(out.contains(kept), "{kept}");
        }
        for gone in [
            "me@example.org",
            "gmail",
            "laptop",
            "192.168",
            "198.51.100.9",
            "Secret Client",
            "real@gmail.com",
            "+0900",
        ] {
            assert!(!out.contains(gone), "{gone} leaked:\n{out}");
        }
        assert!(out.ends_with("\r\n\r\nThanks!\r\n"));
    }

    #[test]
    fn the_received_line_is_safe_whatever_the_client_says() {
        let line = received_line(
            "evil\r\nBcc: x@y.example",
            "203.0.113.7",
            "alias.test",
            true,
            "id1",
            "a@alias.test",
            NOW,
        );
        assert!(!line.contains('\r') && !line.contains('\n'));
        assert!(line.starts_with("from evilBcc:xy.example ([203.0.113.7]) by alias.test with ESMTPS id id1 for <a@alias.test>; Sun, 06 Dec 2026"));
        assert!(
            received_line("", "::1", "h.example", false, "i", "a@b.example", 0)
                .starts_with("from unknown ([::1]) by h.example with ESMTP")
        );
    }
}
