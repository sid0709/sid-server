//! Splitting a received message into its header fields and its body.

use super::*;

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
