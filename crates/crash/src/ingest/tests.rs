//! Tests of the ingest module: framing, limits, gzip and the minidump check.

use std::{io::Write as _, time::Duration};

use axum::body::Body;

use super::{multipart::parse_disposition, *};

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
