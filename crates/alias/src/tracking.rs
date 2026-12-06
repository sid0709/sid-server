//! Removes tracking pixels from the HTML parts of a message.
//!
//! A tracking pixel is an image the sender's server counts the loading of: it tells the sender
//! that, when and from where the message was opened. Removed here: `<img>` tags that are one pixel
//! (or zero) in size, hidden by their style, or whose address is one of a handful of well-known
//! open-tracking paths. Nothing else in the message is touched, and a message without a pixel is
//! returned byte for byte, so its signatures stay valid.

use mail_parser::{Encoding, MessageParser, MimeHeaders as _, PartType};

/// Path fragments of the open-tracking addresses of common mailing services.
const TRACKER_PATHS: &[&str] = &[
    "list-manage.com/track/open",
    "mandrillapp.com/track/open",
    "sendgrid.net/wf/open",
    "/e2t/o/",
    "/track/open.php",
    "/trk?t=",
    "open.aspx?",
    "/openrate/",
    "pixel.gif",
    "/beacon/open",
    "/emimp/",
    "/wf/open?",
];

/// `<img` openings that never close, after which the rest of a part is left alone.
const MAX_FAILED_TAGS: usize = 64;

/// The attributes of an `<img>` tag the decision needs.
#[derive(Default, Debug)]
struct ImgAttrs {
    width: Option<String>,
    height: Option<String>,
    style: Option<String>,
    src: Option<String>,
}

/// Whether the tag is a tracking pixel.
fn is_tracker(attrs: &ImgAttrs) -> bool {
    let size = |value: &Option<String>| -> Option<i64> {
        let text = value.as_deref()?.trim().to_ascii_lowercase();
        let digits: String = text.chars().take_while(|c| c.is_ascii_digit()).collect();
        let rest = text[digits.len()..].trim();
        (rest.is_empty() || rest == "px").then(|| digits.parse().ok())?
    };
    let (width, height) = (size(&attrs.width), size(&attrs.height));
    let tiny = |dimension: Option<i64>| dimension.is_some_and(|value| value <= 1);
    let missing = |dimension: Option<i64>| dimension.is_none();
    if (tiny(width) && tiny(height))
        || (tiny(width) && missing(height))
        || (missing(width) && tiny(height))
    {
        return true;
    }
    if let Some(style) = &attrs.style {
        let style: String = style
            .to_ascii_lowercase()
            .chars()
            .filter(|c| !c.is_whitespace())
            .collect();
        if style.contains("display:none")
            || style.contains("visibility:hidden")
            || style.contains("width:0")
            || style.contains("height:0")
            || (style.contains("width:1px") && style.contains("height:1px"))
        {
            // `width:0` also matches `width:0.5em`; both are not an image anyone is meant to see.
            return true;
        }
    }
    if let Some(src) = &attrs.src {
        let src = src.trim().to_ascii_lowercase();
        if src.starts_with("data:") || src.starts_with("cid:") {
            return false;
        }
        return TRACKER_PATHS.iter().any(|path| src.contains(path));
    }
    false
}

fn eq_ignore_case(bytes: &[u8], word: &str) -> bool {
    bytes.len() == word.len() && bytes.eq_ignore_ascii_case(word.as_bytes())
}

/// Reads the attributes of the tag whose text (without `<` and `>`) is `inner`, which starts
/// right after `img`.
fn read_attrs(inner: &[u8]) -> ImgAttrs {
    let mut attrs = ImgAttrs::default();
    let mut at = 0;
    while at < inner.len() {
        while at < inner.len() && (inner[at].is_ascii_whitespace() || inner[at] == b'/') {
            at += 1;
        }
        let name_start = at;
        while at < inner.len()
            && !inner[at].is_ascii_whitespace()
            && inner[at] != b'='
            && inner[at] != b'/'
        {
            at += 1;
        }
        let name = &inner[name_start..at];
        while at < inner.len() && inner[at].is_ascii_whitespace() {
            at += 1;
        }
        let mut value: &[u8] = b"";
        if at < inner.len() && inner[at] == b'=' {
            at += 1;
            while at < inner.len() && inner[at].is_ascii_whitespace() {
                at += 1;
            }
            if at < inner.len() && (inner[at] == b'"' || inner[at] == b'\'') {
                let quote = inner[at];
                at += 1;
                let start = at;
                while at < inner.len() && inner[at] != quote {
                    at += 1;
                }
                value = &inner[start..at.min(inner.len())];
                at += 1;
            } else {
                let start = at;
                while at < inner.len() && !inner[at].is_ascii_whitespace() {
                    at += 1;
                }
                value = &inner[start..at];
            }
        }
        let text = || Some(String::from_utf8_lossy(value).into_owned());
        if eq_ignore_case(name, "width") {
            attrs.width = text();
        } else if eq_ignore_case(name, "height") {
            attrs.height = text();
        } else if eq_ignore_case(name, "style") {
            attrs.style = text();
        } else if eq_ignore_case(name, "src") {
            attrs.src = text();
        }
    }
    attrs
}

/// The end of the tag that starts at `start` (the index of `<`): the index just after its `>`,
/// not counting a `>` inside a quoted attribute value.
fn tag_end(html: &[u8], start: usize) -> Option<usize> {
    let mut quote: Option<u8> = None;
    for (offset, byte) in html[start..].iter().enumerate() {
        match (quote, *byte) {
            (Some(open), byte) if byte == open => quote = None,
            (Some(_), _) => {}
            (None, b'"' | b'\'') => quote = Some(*byte),
            (None, b'>') => return Some(start + offset + 1),
            (None, _) => {}
        }
        // A tag that runs on for kilobytes is not worth looking into.
        if offset > 8192 {
            return None;
        }
    }
    None
}

/// `html` without its tracking pixels, and how many were removed (`None` when there were none).
pub fn strip_html(html: &[u8]) -> Option<(Vec<u8>, usize)> {
    let mut out: Vec<u8> = Vec::with_capacity(html.len());
    let mut removed = 0;
    let mut failed = 0;
    let mut at = 0;
    let mut copied = 0;
    while at < html.len() {
        let Some(offset) = html[at..].iter().position(|byte| *byte == b'<') else {
            break;
        };
        let start = at + offset;
        at = start + 1;
        let Some(name) = html.get(start + 1..start + 4) else {
            break;
        };
        let after = html.get(start + 4).copied().unwrap_or(b'>');
        if !name.eq_ignore_ascii_case(b"img")
            || !(after.is_ascii_whitespace() || after == b'/' || after == b'>')
        {
            continue;
        }
        let Some(end) = tag_end(html, start) else {
            // A tag with no end costs a long look each time; a few are a broken page, thousands
            // are an attack on this loop. Stop looking: what is left is passed through unchanged.
            failed += 1;
            if failed > MAX_FAILED_TAGS {
                break;
            }
            continue;
        };
        let attrs = read_attrs(&html[start + 4..end - 1]);
        if is_tracker(&attrs) {
            out.extend_from_slice(&html[copied..start]);
            copied = end;
            removed += 1;
        }
        at = end;
    }
    if removed == 0 {
        return None;
    }
    out.extend_from_slice(&html[copied..]);
    Some((out, removed))
}

fn base64_wrapped(bytes: &[u8]) -> Vec<u8> {
    use base64::{Engine as _, engine::general_purpose::STANDARD};
    let text = STANDARD.encode(bytes);
    let mut out = Vec::with_capacity(text.len() + text.len() / 76 * 2 + 2);
    for chunk in text.as_bytes().chunks(76) {
        out.extend_from_slice(chunk);
        out.extend_from_slice(b"\r\n");
    }
    out
}

/// Replaces the `Content-Transfer-Encoding` field in a header block (which ends with CRLF) with
/// `base64`, adding it when there is none.
fn set_base64_encoding(headers: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(headers.len() + 40);
    let mut replaced = false;
    let mut skipping = false;
    for line in headers.split_inclusive(|byte| *byte == b'\n') {
        let continuation = line
            .first()
            .is_some_and(|byte| *byte == b' ' || *byte == b'\t');
        if continuation {
            if !skipping {
                out.extend_from_slice(line);
            }
            continue;
        }
        skipping = false;
        if line.len() >= 26 && line[..26].eq_ignore_ascii_case(b"content-transfer-encoding:") {
            if !replaced {
                out.extend_from_slice(b"Content-Transfer-Encoding: base64\r\n");
                replaced = true;
            }
            skipping = true;
            continue;
        }
        out.extend_from_slice(line);
    }
    if !replaced {
        out.extend_from_slice(b"Content-Transfer-Encoding: base64\r\n");
    }
    out
}

/// A part to rewrite: the start of its header block, the start and end of its body, a new header
/// block when the encoding changes, and the new body.
type Edit = (usize, usize, usize, Option<Vec<u8>>, Vec<u8>);

/// The message with tracking pixels removed from its HTML parts, and how many, or `None` when
/// there were none (or nothing could be changed safely).
pub fn strip_message(raw: &[u8]) -> Option<(Vec<u8>, usize)> {
    let message = MessageParser::default().parse(raw)?;
    // (start of the part's header block, start of its body, end of its body, new header block, new body)
    let mut edits: Vec<Edit> = Vec::new();
    let mut total = 0;
    for part in &message.parts {
        if !matches!(part.body, PartType::Html(_)) {
            continue;
        }
        let (start, body_start, end) = (
            part.offset_header as usize,
            part.offset_body as usize,
            part.offset_end as usize,
        );
        if body_start > end || end > raw.len() {
            continue;
        }
        if part
            .content_type()
            .and_then(|content_type| content_type.attribute("charset"))
            .is_some_and(|charset| {
                let charset = charset.to_ascii_lowercase();
                charset.starts_with("utf-16")
                    || charset.starts_with("utf-32")
                    || charset.starts_with("ucs")
            })
        {
            continue;
        }
        let body = &raw[body_start..end];
        let decoded = match part.encoding {
            Encoding::None => body.to_vec(),
            Encoding::QuotedPrintable => {
                match mail_parser::decoders::quoted_printable::quoted_printable_decode(body) {
                    Some(bytes) => bytes,
                    None => continue,
                }
            }
            Encoding::Base64 => match mail_parser::decoders::base64::base64_decode(body) {
                Some(bytes) => bytes,
                None => continue,
            },
        };
        let Some((stripped, removed)) = strip_html(&decoded) else {
            continue;
        };
        total += removed;
        match part.encoding {
            Encoding::None => edits.push((start, body_start, end, None, stripped)),
            Encoding::Base64 => {
                edits.push((start, body_start, end, None, base64_wrapped(&stripped)))
            }
            Encoding::QuotedPrintable => {
                let headers = set_base64_encoding(&raw[start..body_start]);
                edits.push((
                    start,
                    body_start,
                    end,
                    Some(headers),
                    base64_wrapped(&stripped),
                ));
            }
        }
    }
    if edits.is_empty() {
        return None;
    }
    // Apply from the last part to the first so that earlier offsets stay valid.
    edits.sort_by_key(|edit| std::cmp::Reverse(edit.0));
    let mut out = raw.to_vec();
    for (start, body_start, end, headers, body) in edits {
        let mut replacement = headers.unwrap_or_else(|| raw[start..body_start].to_vec());
        replacement.extend_from_slice(&body);
        // A body that did not end in a line break keeps what followed it (the boundary line).
        let tail_break = raw[body_start..end].ends_with(b"\r\n");
        if tail_break && !replacement.ends_with(b"\r\n") {
            replacement.extend_from_slice(b"\r\n");
        }
        out.splice(start..end, replacement);
    }
    Some((out, total))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn strip(html: &str) -> Option<(String, usize)> {
        strip_html(html.as_bytes()).map(|(bytes, n)| (String::from_utf8(bytes).unwrap(), n))
    }

    #[test]
    fn one_pixel_and_hidden_images_go_and_real_images_stay() {
        let html = r#"<p>Hi</p><img src="https://t.example/a.gif" width="1" height="1"><img src="https://cdn.example/logo.png" width="200" height="50" alt="Logo"><IMG SRC=https://t.example/b.gif WIDTH=0 HEIGHT=0 /><img style="display: none" src="https://t.example/c"><img src="https://x.example/p" style="width:1px; height:1px"><p>Bye</p>"#;
        let (out, removed) = strip(html).unwrap();
        assert_eq!(removed, 4);
        assert_eq!(
            out,
            r#"<p>Hi</p><img src="https://cdn.example/logo.png" width="200" height="50" alt="Logo"><p>Bye</p>"#
        );
    }

    #[test]
    fn known_tracking_paths_go_even_without_a_size() {
        let html = r#"<img src="https://us1.list-manage.com/track/open.php?u=1&id=2"><img src="https://img.example/photo.jpg"><img src="https://u.sendgrid.net/wf/open?upn=abc" alt="">"#;
        let (out, removed) = strip(html).unwrap();
        assert_eq!(removed, 2);
        assert_eq!(out, r#"<img src="https://img.example/photo.jpg">"#);
    }

    #[test]
    fn a_greater_than_inside_an_attribute_does_not_end_the_tag_early() {
        let html = r#"<img alt="a > b" src="https://t.example/x" width=1 height=1>text"#;
        assert_eq!(strip(html).unwrap(), ("text".to_owned(), 1));
        let html = r#"<img alt='1 > 0' src="https://cdn.example/x.png" width="10" height="10">"#;
        assert!(strip(html).is_none());
    }

    #[test]
    fn data_and_cid_images_and_lookalike_tags_are_left_alone() {
        for html in [
            r#"<img src="data:image/gif;base64,AAAA">"#,
            r#"<img src="cid:logo@example" alt="Logo">"#,
            r#"<imgx src="https://t.example/a" width="1" height="1">"#,
            r#"<image width="1" height="1">"#,
            r#"<img src="https://cdn.example/spacer.png" width="600" height="1">"#,
            r#"<img src="https://cdn.example/logo.png">"#,
            "plain text with <b>bold</b> and 1 < 2",
            "",
        ] {
            let outcome = strip(html);
            assert!(outcome.is_none(), "{html}: {outcome:?}");
        }
    }

    #[test]
    fn thousands_of_unfinished_tags_cannot_make_it_slow() {
        // 1.6 million openings with no end would be 13 billion steps without the cap.
        let html = "<img ".repeat(1_600_000);
        let started = std::time::Instant::now();
        assert!(strip_html(html.as_bytes()).is_none());
        assert!(started.elapsed() < std::time::Duration::from_secs(2));
        // A real pixel before the junk is still removed, and the junk is passed on as it was.
        let page = format!("<img width=1 height=1 src=x>{}", "<img ".repeat(100_000));
        let (out, removed) = strip_html(page.as_bytes()).unwrap();
        assert_eq!(removed, 1);
        assert_eq!(out.len(), "<img ".len() * 100_000);
    }

    #[test]
    fn an_unfinished_tag_is_not_an_endless_search() {
        let html = format!("<img src=\"{}", "a".repeat(20_000));
        assert!(strip(&html).is_none());
        assert!(strip("<img").is_none());
        assert!(strip("<").is_none());
    }

    const PIXEL: &str = r#"<html><body><p>Hello=20there</p><img src="https://t.example/o.gif" width="1" height="1"></body></html>"#;

    #[test]
    fn a_plain_message_loses_its_pixel_and_nothing_else() {
        let raw = format!(
            "From: a@b.example\r\nSubject: x\r\nContent-Type: text/html; charset=utf-8\r\n\r\n{PIXEL}\r\n"
        );
        let (out, removed) = strip_message(raw.as_bytes()).unwrap();
        assert_eq!(removed, 1);
        let out = String::from_utf8(out).unwrap();
        assert!(out.starts_with("From: a@b.example\r\nSubject: x\r\n"));
        assert!(out.contains("<p>Hello=20there</p></body></html>\r\n"));
        assert!(!out.contains("t.example"));
    }

    #[test]
    fn a_message_without_pixels_is_not_rebuilt() {
        let raw = b"From: a@b.example\r\nContent-Type: text/html\r\n\r\n<p>Hello</p>\r\n";
        assert!(strip_message(raw).is_none());
        assert!(strip_message(b"not a message at all").is_none());
    }

    #[test]
    fn quoted_printable_html_in_a_multipart_is_decoded_cleaned_and_resent_as_base64() {
        let html_qp = "<p>Caf=C3=A9</p><img src=3D\"https://t.example/o.gif\" width=3D\"1\" height=3D\"1\">=\r\n<p>end</p>";
        let raw = format!(
            "From: a@b.example\r\nMIME-Version: 1.0\r\nContent-Type: multipart/alternative; boundary=\"XX\"\r\n\r\n--XX\r\nContent-Type: text/plain; charset=utf-8\r\n\r\nplain Hello\r\n--XX\r\nContent-Type: text/html; charset=utf-8\r\nContent-Transfer-Encoding: quoted-printable\r\n\r\n{html_qp}\r\n--XX--\r\n"
        );
        let (out, removed) = strip_message(raw.as_bytes()).unwrap();
        assert_eq!(removed, 1);
        let parsed = MessageParser::default().parse(&out).unwrap();
        let html = parsed.body_html(0).unwrap();
        assert_eq!(html, "<p>Café</p><p>end</p>");
        assert_eq!(parsed.body_text(0).unwrap().trim(), "plain Hello");
        let out = String::from_utf8_lossy(&out);
        assert!(out.contains("Content-Transfer-Encoding: base64"));
        assert!(!out.contains("quoted-printable"));
        assert!(out.trim_end().ends_with("--XX--"));
    }

    #[test]
    fn base64_html_is_resent_as_base64_and_two_parts_are_both_cleaned() {
        use base64::{Engine as _, engine::general_purpose::STANDARD};
        let html_a =
            STANDARD.encode(r#"<p>A</p><img src="https://t.example/1" width="1" height="1">"#);
        let html_b = r#"<p>B</p><img width="0" height="0" src="https://t.example/2">"#;
        let raw = format!(
            "From: a@b.example\r\nContent-Type: multipart/mixed; boundary=\"B\"\r\n\r\n--B\r\nContent-Type: text/html\r\nContent-Transfer-Encoding: base64\r\n\r\n{html_a}\r\n--B\r\nContent-Type: text/html\r\n\r\n{html_b}\r\n--B--\r\n"
        );
        let (out, removed) = strip_message(raw.as_bytes()).unwrap();
        assert_eq!(removed, 2);
        let parsed = MessageParser::default().parse(&out).unwrap();
        assert_eq!(parsed.html_body_count(), 2);
        assert_eq!(parsed.body_html(0).unwrap(), "<p>A</p>");
        assert_eq!(parsed.body_html(1).unwrap(), "<p>B</p>");
    }

    #[test]
    fn utf_16_html_is_left_alone() {
        let raw = b"From: a@b.example\r\nContent-Type: text/html; charset=utf-16\r\n\r\n<img width=1 height=1 src=x>\r\n";
        assert!(strip_message(raw).is_none());
    }
}
