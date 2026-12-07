//! The multipart form: the boundary of its Content-Type, and its parts (strict about the framing,
//! zero-copy: the dump is a slice of the body).

use axum::body::Bytes;
use memchr::memmem;

use super::*;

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

pub(super) struct Disposition {
    pub(super) name: Option<String>,
    pub(super) filename: Option<String>,
}

/// `form-data; name="x"; filename="y"`. `None` for any other disposition or a damaged one.
pub(super) fn parse_disposition(value: &str) -> Option<Disposition> {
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
