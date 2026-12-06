//! Reading one upload: the body (bounded in size and in time), gzip (bounded), and the
//! multipart form (strict about the framing, zero-copy: the dump is a slice of the body).
//!
//! A Crashpad upload looks like this (`\r\n` line ends, the boundary is random):
//!
//! ```text
//! --BOUNDARY
//! Content-Disposition: form-data; name="prod"
//!
//! Sid
//! --BOUNDARY
//! Content-Disposition: form-data; name="upload_file_minidump"; filename="abc.dmp"
//! Content-Type: application/octet-stream
//!
//! MDMP....
//! --BOUNDARY--
//! ```

use std::{collections::BTreeMap, io::Read as _, time::Duration};

use axum::body::{Body, Bytes};
use http_body_util::BodyExt as _;
use memchr::memmem;

/// The name of the part that holds the dump.
pub const MINIDUMP_FIELD: &str = "upload_file_minidump";
/// How many annotations are kept.
pub const MAX_FIELDS: usize = 200;
/// The longest annotation name kept.
pub const MAX_NAME: usize = 64;
/// How much of an annotation's value is kept, in bytes.
pub const MAX_VALUE: usize = 4096;
/// A dump starts with these four bytes ...
pub const MINIDUMP_MAGIC: &[u8; 4] = b"MDMP";
/// ... and has at least a header's worth of bytes.
pub const MIN_DUMP: usize = 32;
/// Parts looked at before the request is called abusive.
const MAX_PARTS: usize = 2000;
/// The headers of one part may not be longer than this.
const MAX_PART_HEADERS: usize = 8 * 1024;
/// The longest boundary accepted (the RFC allows 70).
const MAX_BOUNDARY: usize = 200;

/// Why an upload was refused.
#[derive(Debug, PartialEq, Eq)]
pub enum IngestError {
    /// More bytes than allowed, as sent or once unpacked.
    TooLarge,
    /// The client was too slow.
    Timeout,
    /// The connection broke while the body was read.
    BadBody,
    /// The gzip data is damaged.
    BadEncoding,
    /// The form is not well formed (what is wrong, in a few words).
    BadMultipart(&'static str),
    /// No part named `upload_file_minidump`.
    NoMinidump,
    /// More than one.
    DuplicateMinidump,
    /// The part is not a minidump (wrong magic, or too short).
    NotAMinidump,
}

/// What a form held.
#[derive(Debug, Default)]
pub struct Upload {
    /// The dump part's bytes, shared with the body.
    pub dump: Option<Bytes>,
    /// Annotations by name (the first of a repeated name); values cut to [`MAX_VALUE`] bytes.
    pub fields: BTreeMap<String, String>,
    /// Parts looked at and left out: attachments, names that do not qualify, annotations beyond
    /// [`MAX_FIELDS`].
    pub ignored: usize,
}

/// The `boundary` of a `multipart/form-data` content type, or `None` when it is another type or
/// has no usable boundary.
pub fn boundary_of(content_type: &str) -> Option<String> {
    let (kind, params) = content_type.split_once(';')?;
    if !kind.trim().eq_ignore_ascii_case("multipart/form-data") {
        return None;
    }
    let mut rest = params;
    loop {
        rest = rest.trim_start_matches([' ', '\t', ';']);
        if rest.is_empty() {
            return None;
        }
        let equals = rest.find('=')?;
        let key = rest[..equals].trim();
        let after = rest[equals + 1..].trim_start();
        let (value, remainder) = match after.strip_prefix('"') {
            Some(quoted) => unquote(quoted)?,
            None => {
                let end = after.find(';').unwrap_or(after.len());
                (after[..end].trim().to_owned(), &after[end..])
            }
        };
        if key.eq_ignore_ascii_case("boundary") {
            let valid = !value.is_empty()
                && value.len() <= MAX_BOUNDARY
                && value
                    .bytes()
                    .all(|b| (0x20..0x7f).contains(&b) && b != b'"');
            return valid.then_some(value);
        }
        rest = remainder;
    }
}

/// The text of a quoted string after its opening quote (with `\` escapes), and what follows it.
fn unquote(text: &str) -> Option<(String, &str)> {
    let mut value = String::new();
    let mut escaped = false;
    for (index, character) in text.char_indices() {
        if escaped {
            value.push(character);
            escaped = false;
        } else if character == '\\' {
            escaped = true;
        } else if character == '"' {
            return Some((value, &text[index + 1..]));
        } else {
            value.push(character);
        }
    }
    None
}

/// How much of a body is read, and how fast it has to arrive.
#[derive(Clone, Copy, Debug)]
pub struct BodyLimits {
    /// At most this many bytes.
    pub limit: usize,
    /// What the client announced (it only sizes the buffer).
    pub expected: Option<usize>,
    /// No pause longer than this between two pieces.
    pub idle: Duration,
    /// All of it within this time, however steadily it comes.
    pub total: Duration,
    /// After `grace`, at least this many bytes per second on average (0: no such rule).
    pub min_rate: u64,
    pub grace: Duration,
}

impl BodyLimits {
    /// Whether, `elapsed` after the start with `received` bytes in, the body is arriving too
    /// slowly: it has been going for longer than the grace and has less than `min_rate` bytes for
    /// every second beyond it.
    fn too_slow(&self, elapsed: Duration, received: usize) -> bool {
        self.min_rate > 0
            && elapsed > self.grace
            && (received as u128) * 1000
                < u128::from(self.min_rate) * (elapsed - self.grace).as_millis()
    }
}

/// How often a body that has gone quiet is looked at again.
const TICK: Duration = Duration::from_millis(250);

/// Reads the body of a request within `limits`. A client that sends one byte now and then (each
/// within the idle time) is cut by the total time and by the minimum rate: a place for an upload
/// is not for it to hold.
pub async fn read_body(mut body: Body, limits: &BodyLimits) -> Result<Bytes, IngestError> {
    let started = tokio::time::Instant::now();
    let deadline = started + limits.total;
    let mut last_piece = started;
    let mut data: Vec<u8> = Vec::with_capacity(limits.expected.unwrap_or(0).min(limits.limit));
    loop {
        let now = tokio::time::Instant::now();
        if now >= deadline
            || now.duration_since(last_piece) >= limits.idle
            || limits.too_slow(now.duration_since(started), data.len())
        {
            return Err(IngestError::Timeout);
        }
        let wake = (now + TICK).min(deadline).min(last_piece + limits.idle);
        let frame = match tokio::time::timeout_at(wake, body.frame()).await {
            Err(_) => continue,
            Ok(None) => break,
            Ok(Some(Err(_))) => return Err(IngestError::BadBody),
            Ok(Some(Ok(frame))) => frame,
        };
        last_piece = tokio::time::Instant::now();
        if let Ok(chunk) = frame.into_data() {
            if data.len() + chunk.len() > limits.limit {
                return Err(IngestError::TooLarge);
            }
            data.extend_from_slice(&chunk);
        }
    }
    Ok(Bytes::from(data))
}

/// Reads and drops what is left of a body, within the same kinds of limits as [`read_body`].
/// Nothing is kept, and what goes wrong is of no interest: the answer has been decided.
pub async fn drain(mut body: Body, limit: usize, idle: Duration, total: Duration) {
    let deadline = tokio::time::Instant::now() + total;
    let mut seen = 0usize;
    loop {
        let wait = idle.min(deadline.saturating_duration_since(tokio::time::Instant::now()));
        match tokio::time::timeout(wait, body.frame()).await {
            Ok(Some(Ok(frame))) => {
                seen = seen.saturating_add(frame.data_ref().map_or(0, Bytes::len));
                if seen > limit {
                    return;
                }
            }
            _ => return,
        }
    }
}

/// Unpacks gzip data, producing at most `limit` bytes: a small file that expands to gigabytes is
/// stopped after `limit + 1` bytes of output.
pub fn gunzip_bounded(compressed: &[u8], limit: usize) -> Result<Vec<u8>, IngestError> {
    let mut decoder = flate2::read::GzDecoder::new(compressed).take(limit as u64 + 1);
    let mut data = Vec::new();
    decoder
        .read_to_end(&mut data)
        .map_err(|_| IngestError::BadEncoding)?;
    if data.len() > limit {
        return Err(IngestError::TooLarge);
    }
    Ok(data)
}

/// Splits a multipart body into its annotations and its dump.
pub fn parse_multipart(body: &Bytes, boundary: &str) -> Result<Upload, IngestError> {
    let data: &[u8] = body;
    let delimiter = [b"--".as_slice(), boundary.as_bytes()].concat();
    let line_delimiter = [b"\r\n".as_slice(), &delimiter].concat();
    let finder = memmem::Finder::new(&line_delimiter);

    // The first delimiter starts the body or follows a line end (a preamble may come before).
    let mut at = 0;
    let first = loop {
        let candidate = memmem::find(&data[at..], &delimiter)
            .map(|offset| at + offset)
            .ok_or(IngestError::BadMultipart("no boundary found"))?;
        if (candidate == 0 || data[..candidate].ends_with(b"\r\n"))
            && delimiter_ends_here(data, candidate + delimiter.len())
        {
            break candidate;
        }
        at = candidate + 1;
    };

    let mut upload = Upload::default();
    let mut parts = 0;
    let mut pos = first + delimiter.len();
    loop {
        if data[pos..].starts_with(b"--") {
            break; // the closing delimiter; whatever follows is an epilogue
        }
        // Optional blanks, then the end of the delimiter line.
        while matches!(data.get(pos), Some(b' ' | b'\t')) {
            pos += 1;
        }
        if !data[pos..].starts_with(b"\r\n") {
            return Err(IngestError::BadMultipart("a delimiter line is damaged"));
        }
        pos += 2;

        // The part's headers (possibly none), then its content up to the next delimiter.
        let (headers, content_start) = if data[pos..].starts_with(b"\r\n") {
            (&data[pos..pos], pos + 2)
        } else {
            let window = &data[pos..data.len().min(pos + MAX_PART_HEADERS)];
            let end = memmem::find(window, b"\r\n\r\n")
                .ok_or(IngestError::BadMultipart("a part has no complete headers"))?;
            (&data[pos..pos + end], pos + end + 4)
        };
        let (content, next) = if data[content_start..].starts_with(&delimiter)
            && delimiter_ends_here(data, content_start + delimiter.len())
        {
            // No content at all: the line end before the delimiter closed the headers.
            (
                content_start..content_start,
                content_start + delimiter.len(),
            )
        } else {
            let mut search = content_start;
            let end = loop {
                let candidate = finder
                    .find(&data[search..])
                    .map(|offset| search + offset)
                    .ok_or(IngestError::BadMultipart("a part is not closed"))?;
                if delimiter_ends_here(data, candidate + line_delimiter.len()) {
                    break candidate;
                }
                // A line that only starts like the boundary is content.
                search = candidate + 1;
            };
            (content_start..end, end + line_delimiter.len())
        };
        pos = next;

        parts += 1;
        if parts > MAX_PARTS {
            return Err(IngestError::BadMultipart("too many parts"));
        }
        add_part(&mut upload, body, headers, content)?;
    }
    Ok(upload)
}

/// Whether a delimiter that ends at `end` is a whole one: followed by `--`, or by optional
/// blanks and a line end.
fn delimiter_ends_here(data: &[u8], end: usize) -> bool {
    let rest = data.get(end..).unwrap_or_default();
    if rest.starts_with(b"--") {
        return true;
    }
    let blanks = rest
        .iter()
        .take_while(|byte| matches!(byte, b' ' | b'\t'))
        .count();
    rest[blanks..].starts_with(b"\r\n")
}

fn add_part(
    upload: &mut Upload,
    body: &Bytes,
    headers: &[u8],
    content: std::ops::Range<usize>,
) -> Result<(), IngestError> {
    let disposition = headers
        .split(|byte| *byte == b'\n')
        .filter_map(|line| {
            let line = String::from_utf8_lossy(line);
            let (name, value) = line.split_once(':')?;
            name.trim()
                .eq_ignore_ascii_case("content-disposition")
                .then(|| value.trim().to_owned())
        })
        .next()
        .and_then(|value| parse_disposition(&value));
    let Some(Disposition {
        name: Some(name),
        filename,
    }) = disposition
    else {
        upload.ignored += 1;
        return Ok(());
    };

    if name == MINIDUMP_FIELD {
        if upload.dump.is_some() {
            return Err(IngestError::DuplicateMinidump);
        }
        upload.dump = Some(body.slice(content));
        return Ok(());
    }
    let name_ok = !name.is_empty()
        && name.len() <= MAX_NAME
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'.' | b'-'));
    if filename.is_some() || !name_ok || upload.fields.len() >= MAX_FIELDS {
        upload.ignored += 1;
        return Ok(());
    }
    let value = &body[content.start..content.end.min(content.start + MAX_VALUE)];
    upload
        .fields
        .entry(name)
        .or_insert_with(|| String::from_utf8_lossy(value).into_owned());
    Ok(())
}

struct Disposition {
    name: Option<String>,
    filename: Option<String>,
}

/// `form-data; name="x"; filename="y"`. `None` for any other disposition or a damaged one.
fn parse_disposition(value: &str) -> Option<Disposition> {
    let (kind, mut rest) = value.split_once(';').unwrap_or((value, ""));
    if !kind.trim().eq_ignore_ascii_case("form-data") {
        return None;
    }
    let mut disposition = Disposition {
        name: None,
        filename: None,
    };
    loop {
        rest = rest.trim_start_matches([' ', '\t', ';']);
        if rest.is_empty() {
            return Some(disposition);
        }
        let equals = rest.find('=')?;
        let key = rest[..equals].trim().to_ascii_lowercase();
        let after = rest[equals + 1..].trim_start();
        let (value, remainder) = match after.strip_prefix('"') {
            Some(quoted) => unquote(quoted)?,
            None => {
                let end = after.find(';').unwrap_or(after.len());
                (after[..end].trim().to_owned(), &after[end..])
            }
        };
        match key.as_str() {
            "name" => disposition.name = Some(value),
            "filename" | "filename*" => disposition.filename = Some(value),
            _ => {}
        }
        rest = remainder;
    }
}

/// Whether `dump` looks like a minidump: the magic and at least a header's length.
pub fn looks_like_minidump(dump: &[u8]) -> bool {
    dump.len() >= MIN_DUMP && dump.starts_with(MINIDUMP_MAGIC)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write as _;

    const B: &str = "---MultipartBoundary-0123456789abcdef---";

    fn form(parts: &[(&str, Option<&str>, &[u8])]) -> Vec<u8> {
        let mut body = Vec::new();
        for (name, filename, content) in parts {
            body.extend_from_slice(format!("--{B}\r\n").as_bytes());
            match filename {
                Some(file) => body.extend_from_slice(
                    format!("Content-Disposition: form-data; name=\"{name}\"; filename=\"{file}\"\r\nContent-Type: application/octet-stream\r\n\r\n").as_bytes(),
                ),
                None => body.extend_from_slice(
                    format!("Content-Disposition: form-data; name=\"{name}\"\r\n\r\n").as_bytes(),
                ),
            }
            body.extend_from_slice(content);
            body.extend_from_slice(b"\r\n");
        }
        body.extend_from_slice(format!("--{B}--\r\n").as_bytes());
        body
    }

    fn dump() -> Vec<u8> {
        let mut dump = b"MDMP".to_vec();
        dump.extend_from_slice(&[0u8; 60]);
        dump
    }

    fn parse(body: Vec<u8>) -> Result<Upload, IngestError> {
        parse_multipart(&Bytes::from(body), B)
    }

    #[test]
    fn a_crashpad_shaped_form_is_read() {
        let dump = dump();
        let upload = parse(form(&[
            ("prod", None, b"Sid"),
            ("ver", None, b"2.0.0"),
            ("guid", None, b"0123-guid"),
            (MINIDUMP_FIELD, Some("abc.dmp"), &dump),
            ("ptype", None, b"browser"),
        ]))
        .unwrap();
        assert_eq!(upload.dump.as_deref(), Some(dump.as_slice()));
        assert_eq!(upload.fields["prod"], "Sid");
        assert_eq!(upload.fields["ptype"], "browser");
        assert_eq!(upload.fields.len(), 4);
        assert_eq!(upload.ignored, 0);
    }

    #[test]
    fn the_dump_is_a_slice_of_the_body_not_a_copy() {
        let body = Bytes::from(form(&[(MINIDUMP_FIELD, Some("a.dmp"), &dump())]));
        let upload = parse_multipart(&body, B).unwrap();
        let slice = upload.dump.unwrap();
        let start = slice.as_ptr() as usize - body.as_ptr() as usize;
        assert!(start < body.len());
    }

    #[test]
    fn a_preamble_an_epilogue_and_blanks_after_the_boundary_are_fine() {
        let mut body = b"This is a preamble.\r\n".to_vec();
        body.extend_from_slice(&form(&[("prod", None, b"Sid")]));
        body.extend_from_slice(b"epilogue text");
        assert_eq!(parse(body).unwrap().fields["prod"], "Sid");
        let blanks =
            format!("--{B}  \t\r\nContent-Disposition: form-data; name=\"a\"\r\n\r\nx\r\n--{B}--");
        assert_eq!(parse(blanks.into_bytes()).unwrap().fields["a"], "x");
    }

    #[test]
    fn content_may_hold_line_ends_dashes_and_lookalike_boundaries() {
        let mut dump = dump();
        dump.extend_from_slice(b"\r\n--");
        dump.extend_from_slice(B.as_bytes());
        dump.extend_from_slice(b"X and more\r\n--\r\n----\r\n");
        let upload = parse(form(&[
            (MINIDUMP_FIELD, Some("a.dmp"), &dump),
            ("prod", None, b"Sid"),
        ]))
        .unwrap();
        assert_eq!(upload.dump.as_deref(), Some(dump.as_slice()));
        assert_eq!(upload.fields["prod"], "Sid");
    }

    #[test]
    fn a_second_dump_is_refused_and_a_missing_one_is_for_the_caller_to_judge() {
        let dump = dump();
        let twice = form(&[
            (MINIDUMP_FIELD, Some("a"), &dump),
            (MINIDUMP_FIELD, Some("b"), &dump),
        ]);
        assert_eq!(parse(twice).unwrap_err(), IngestError::DuplicateMinidump);
        assert!(
            parse(form(&[("prod", None, b"Sid")]))
                .unwrap()
                .dump
                .is_none()
        );
    }

    #[test]
    fn annotations_are_bounded_in_number_name_and_value() {
        let many: Vec<(String, Vec<u8>)> = (0..250)
            .map(|n| (format!("switch-{n}"), vec![b'x']))
            .collect();
        let parts: Vec<(&str, Option<&str>, &[u8])> = many
            .iter()
            .map(|(name, value)| (name.as_str(), None, value.as_slice()))
            .collect();
        let upload = parse(form(&parts)).unwrap();
        assert_eq!(upload.fields.len(), MAX_FIELDS);
        assert_eq!(upload.ignored, 50);
        assert!(
            upload.fields.contains_key("switch-0") && !upload.fields.contains_key("switch-249")
        );

        let long_name = "n".repeat(MAX_NAME + 1);
        let ok_name = "n".repeat(MAX_NAME);
        let long_value = vec![b'v'; MAX_VALUE + 100];
        let upload = parse(form(&[
            (long_name.as_str(), None, b"1"),
            (ok_name.as_str(), None, &long_value),
            ("has space", None, b"2"),
            ("sl/ash", None, b"3"),
            ("pct%22", None, b"4"),
            ("", None, b"5"),
            ("dup", None, b"first"),
            ("dup", None, b"second"),
        ]))
        .unwrap();
        assert_eq!(upload.fields.len(), 2);
        assert_eq!(upload.fields[&ok_name].len(), MAX_VALUE);
        assert_eq!(upload.fields["dup"], "first");
        assert_eq!(upload.ignored, 5);
    }

    #[test]
    fn other_attachments_and_odd_parts_are_ignored_not_stored() {
        let upload = parse(form(&[
            ("upload_file_log", Some("browser.log"), b"lots of log text"),
            ("prod", None, b"Sid"),
        ]))
        .unwrap();
        assert_eq!(upload.fields.len(), 1);
        assert_eq!(upload.ignored, 1);
        // A part without Content-Disposition and one with another disposition.
        let odd = format!(
            "--{B}\r\nX-Other: 1\r\n\r\nbody\r\n--{B}\r\nContent-Disposition: attachment; name=\"a\"\r\n\r\nx\r\n--{B}\r\n\r\nno headers at all\r\n--{B}--\r\n"
        );
        let upload = parse(odd.into_bytes()).unwrap();
        assert!(upload.fields.is_empty());
        assert_eq!(upload.ignored, 3);
    }

    #[test]
    fn values_that_are_not_utf8_are_kept_lossily() {
        let upload = parse(form(&[("v", None, &[b'a', 0xff, b'b'])])).unwrap();
        assert_eq!(upload.fields["v"], "a\u{fffd}b");
    }

    #[test]
    fn disposition_headers_in_their_variants() {
        let parse_name = |value: &str| parse_disposition(value).and_then(|d| d.name);
        assert_eq!(parse_name(r#"form-data; name="a""#).as_deref(), Some("a"));
        assert_eq!(parse_name("form-data; name=a").as_deref(), Some("a"));
        assert_eq!(
            parse_name(r#"FORM-DATA ;  NAME = "a";x=1"#).as_deref(),
            Some("a")
        );
        assert_eq!(
            parse_name(r#"form-data; name="a\"b""#).as_deref(),
            Some("a\"b")
        );
        assert_eq!(
            parse_name(r#"form-data; filename="x"; name="y""#).as_deref(),
            Some("y")
        );
        assert_eq!(
            parse_disposition(r#"form-data; filename*=UTF-8''x.dmp; name="y""#)
                .unwrap()
                .filename
                .as_deref(),
            Some("UTF-8''x.dmp")
        );
        assert!(parse_disposition("attachment; name=\"a\"").is_none());
        assert!(parse_disposition("form-data; name").is_none());
        assert!(parse_disposition(r#"form-data; name="unterminated"#).is_none());
        assert!(parse_name("form-data").is_none());
    }

    #[test]
    fn boundaries_come_from_the_content_type() {
        assert_eq!(
            boundary_of("multipart/form-data; boundary=abc").as_deref(),
            Some("abc")
        );
        assert_eq!(
            boundary_of("Multipart/Form-Data;Boundary=\"a b\"").as_deref(),
            Some("a b")
        );
        assert_eq!(
            boundary_of(&format!("multipart/form-data; boundary={B}")).as_deref(),
            Some(B)
        );
        assert_eq!(
            boundary_of("multipart/form-data; charset=utf-8; boundary=abc; x=y").as_deref(),
            Some("abc")
        );
        assert!(boundary_of("multipart/form-data").is_none());
        assert!(boundary_of("multipart/form-data; boundary=").is_none());
        assert!(boundary_of("multipart/mixed; boundary=abc").is_none());
        assert!(boundary_of("application/json").is_none());
        assert!(
            boundary_of(&format!(
                "multipart/form-data; boundary={}",
                "b".repeat(300)
            ))
            .is_none()
        );
        assert!(boundary_of("multipart/form-data; boundary=\"open").is_none());
    }

    #[test]
    fn broken_forms_are_errors_and_never_panics() {
        assert!(matches!(
            parse(Vec::new()),
            Err(IngestError::BadMultipart(_))
        ));
        assert!(matches!(
            parse(b"just text".to_vec()),
            Err(IngestError::BadMultipart(_))
        ));
        assert!(matches!(
            parse(
                format!("--{B}\r\nContent-Disposition: form-data; name=\"a\"\r\n\r\nunterminated")
                    .into_bytes()
            ),
            Err(IngestError::BadMultipart(_))
        ));
        assert!(matches!(
            parse(format!("--{B}\r\nContent-Disposition: form-data; name=\"a\"").into_bytes()),
            Err(IngestError::BadMultipart(_))
        ));
        assert!(matches!(
            parse(format!("--{B}junk\r\n").into_bytes()),
            Err(IngestError::BadMultipart(_))
        ));
        // Part headers that never end.
        let mut endless = format!("--{B}\r\n").into_bytes();
        endless.extend(std::iter::repeat_n(b'x', MAX_PART_HEADERS * 2));
        assert!(matches!(parse(endless), Err(IngestError::BadMultipart(_))));
        // Too many parts.
        let mut flood = Vec::new();
        for _ in 0..=MAX_PARTS {
            flood.extend_from_slice(format!("--{B}\r\n\r\nx\r\n").as_bytes());
        }
        flood.extend_from_slice(format!("--{B}--\r\n").as_bytes());
        assert_eq!(
            parse(flood).unwrap_err(),
            IngestError::BadMultipart("too many parts")
        );
    }

    #[test]
    fn no_prefix_and_no_mutation_of_a_good_form_panics() {
        let good = form(&[
            ("prod", None, b"Sid"),
            (MINIDUMP_FIELD, Some("a.dmp"), &dump()),
            ("ver", None, b"1"),
        ]);
        for length in 0..=good.len() {
            let _ = parse(good[..length].to_vec());
        }
        // A small deterministic generator: every run mutates the same way.
        let mut state = 0x2545_f491_4f6c_dd1du64;
        let mut next = move || {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            state
        };
        for _ in 0..3000 {
            let mut mutated = good.clone();
            for _ in 0..=(next() % 4) {
                let at = (next() % mutated.len() as u64) as usize;
                match next() % 3 {
                    0 => mutated[at] = (next() % 256) as u8,
                    1 => {
                        mutated.remove(at);
                    }
                    _ => mutated.insert(at, b"\r\n-"[(next() % 3) as usize]),
                }
            }
            let _ = parse(mutated);
        }
    }

    #[test]
    fn gzip_is_unpacked_within_its_limit_and_bombs_are_stopped() {
        let pack = |data: &[u8]| {
            let mut encoder =
                flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
            encoder.write_all(data).unwrap();
            encoder.finish().unwrap()
        };
        let text = b"crash crash crash crash".repeat(100);
        assert_eq!(gunzip_bounded(&pack(&text), text.len()).unwrap(), text);
        assert_eq!(
            gunzip_bounded(&pack(&text), text.len() - 1).unwrap_err(),
            IngestError::TooLarge
        );
        // 200 MiB of zeros packs to a couple of hundred kilobytes.
        let bomb = pack(&vec![0u8; 200 << 20]);
        assert!(bomb.len() < 1 << 20);
        assert_eq!(
            gunzip_bounded(&bomb, 1 << 20).unwrap_err(),
            IngestError::TooLarge
        );
        assert_eq!(
            gunzip_bounded(b"not gzip at all", 100).unwrap_err(),
            IngestError::BadEncoding
        );
        let mut cut = pack(&text);
        cut.truncate(cut.len() / 2);
        assert_eq!(
            gunzip_bounded(&cut, 1 << 20).unwrap_err(),
            IngestError::BadEncoding
        );
    }

    fn limits(limit: usize) -> BodyLimits {
        BodyLimits {
            limit,
            expected: None,
            idle: Duration::from_secs(5),
            total: Duration::from_secs(5),
            min_rate: 0,
            grace: Duration::from_secs(1),
        }
    }

    #[tokio::test]
    async fn bodies_are_read_up_to_their_limit() {
        let read = |data: Vec<u8>, limit: usize| async move {
            read_body(Body::from(data), &limits(limit)).await
        };
        assert_eq!(read(vec![7; 1000], 1000).await.unwrap().len(), 1000);
        assert_eq!(
            read(vec![7; 1001], 1000).await.unwrap_err(),
            IngestError::TooLarge
        );
        assert!(read(Vec::new(), 10).await.unwrap().is_empty());
    }

    #[test]
    fn the_minimum_rate_starts_after_the_grace_and_counts_what_came_since_then() {
        let rule = BodyLimits {
            min_rate: 10_000,
            grace: Duration::from_secs(10),
            ..limits(1 << 20)
        };
        let secs = Duration::from_secs;
        // Nothing is asked inside the grace, however little came.
        assert!(!rule.too_slow(secs(10), 0));
        // A second past it: 10 000 bytes are due.
        assert!(rule.too_slow(secs(11), 9_999));
        assert!(!rule.too_slow(secs(11), 10_000));
        assert!(rule.too_slow(secs(30), 199_999));
        assert!(!rule.too_slow(secs(30), 200_000));
        // No rule, no cut.
        assert!(
            !BodyLimits {
                min_rate: 0,
                ..rule
            }
            .too_slow(secs(3600), 0)
        );
    }

    /// A body that delivers one byte each `every`, for ever (until it is dropped).
    fn dripping(every: Duration) -> Body {
        let (mut sender, channel) = http_body_util::channel::Channel::<Bytes>::new(1);
        tokio::spawn(async move {
            while sender.send_data(Bytes::from_static(b"x")).await.is_ok() {
                tokio::time::sleep(every).await;
            }
        });
        Body::new(channel)
    }

    #[tokio::test]
    async fn a_body_that_only_drips_is_cut_by_the_rate_the_total_and_the_idle_time() {
        let started = std::time::Instant::now();
        // One byte every 50 ms: never idle, but 20 bytes a second against 100 000 asked.
        let by_rate = BodyLimits {
            min_rate: 100_000,
            grace: Duration::from_millis(300),
            total: Duration::from_secs(30),
            idle: Duration::from_secs(30),
            ..limits(1 << 20)
        };
        assert_eq!(
            read_body(dripping(Duration::from_millis(50)), &by_rate)
                .await
                .unwrap_err(),
            IngestError::Timeout
        );
        assert!(
            started.elapsed() < Duration::from_secs(3),
            "{:?}",
            started.elapsed()
        );
        // The same drip with no rate rule runs into the total time.
        let started = std::time::Instant::now();
        let by_total = BodyLimits {
            total: Duration::from_millis(700),
            idle: Duration::from_secs(30),
            ..limits(1 << 20)
        };
        assert_eq!(
            read_body(dripping(Duration::from_millis(50)), &by_total)
                .await
                .unwrap_err(),
            IngestError::Timeout
        );
        assert!(started.elapsed() < Duration::from_secs(3));
        // A body that goes quiet is cut by the idle time.
        let started = std::time::Instant::now();
        let by_idle = BodyLimits {
            idle: Duration::from_millis(400),
            total: Duration::from_secs(30),
            ..limits(1 << 20)
        };
        assert_eq!(
            read_body(dripping(Duration::from_secs(60)), &by_idle)
                .await
                .unwrap_err(),
            IngestError::Timeout
        );
        assert!(started.elapsed() < Duration::from_secs(3));
    }

    #[test]
    fn a_minidump_has_the_magic_and_a_header() {
        assert!(looks_like_minidump(&dump()));
        assert!(!looks_like_minidump(b"MDMP"));
        assert!(!looks_like_minidump(&[b'X'; 100]));
        let mut almost = dump();
        almost[0] = b'N';
        assert!(!looks_like_minidump(&almost));
    }
}
