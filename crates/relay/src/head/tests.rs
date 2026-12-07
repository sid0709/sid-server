use super::*;
use crate::target::Host;

fn head(text: &str) -> Head {
    parse_head(text.as_bytes()).unwrap().unwrap()
}

#[test]
fn a_connect_head_is_read_with_what_follows_it() {
    let parsed = head(
        "CONNECT example.com:443 HTTP/1.1\r\nHost: example.com:443\r\nProxy-Authorization: Bearer abc\r\n\r\n\x16\x03\x01hello",
    );
    assert_eq!(parsed.method, "CONNECT");
    assert_eq!(parsed.target, "example.com:443");
    assert_eq!(parsed.minor_version, 1);
    assert_eq!(
        parsed.header("proxy-authorization"),
        Some(&b"Bearer abc"[..])
    );
    assert_eq!(
        parsed.header("PROXY-AUTHORIZATION"),
        Some(&b"Bearer abc"[..])
    );
    assert_eq!(parsed.header("x-none"), None);
    assert_eq!(parsed.rest, b"\x16\x03\x01hello");
}

#[test]
fn partial_heads_wait_and_bad_ones_fail() {
    assert!(parse_head(b"").unwrap().is_none());
    assert!(
        parse_head(b"CONNECT example.com:443 HTTP/1.1\r\nHost: a")
            .unwrap()
            .is_none()
    );
    assert!(
        parse_head(b"CONNECT example.com:443 HTTP/1.1\r\n\r")
            .unwrap()
            .is_none()
    );
    for bad in [
        &b"GARBAGE\r\n\r\n"[..],
        b"CONNECT example.com:443 HTTP/9.9\r\n\r\n",
        b"CONNECT example.com:443 HTTP/1.1\r\nBad Header: x\r\n\r\n",
        b"\x16\x03\x01\x02\x00\x01\x00\x01\xfc\x03\x03\r\n\r\n",
    ] {
        assert_eq!(parse_head(bad).err(), Some(HeadError::Malformed), "{bad:?}");
    }
}

#[test]
fn oversized_heads_and_too_many_headers_are_too_large() {
    let mut huge = b"CONNECT example.com:443 HTTP/1.1\r\nX-Pad: ".to_vec();
    huge.extend(std::iter::repeat_n(b'a', MAX_HEAD + 10));
    assert_eq!(parse_head(&huge).err(), Some(HeadError::TooLarge));
    let mut many = String::from("CONNECT example.com:443 HTTP/1.1\r\n");
    for index in 0..=MAX_HEADERS {
        many.push_str(&format!("X-{index}: v\r\n"));
    }
    many.push_str("\r\n");
    assert_eq!(parse_head(many.as_bytes()).err(), Some(HeadError::TooLarge));
    // A head that is complete but over the cap is refused as well.
    let mut complete = b"CONNECT example.com:443 HTTP/1.1\r\nX-Pad: ".to_vec();
    complete.extend(std::iter::repeat_n(b'a', MAX_HEAD));
    complete.extend_from_slice(b"\r\n\r\n");
    assert_eq!(parse_head(&complete).err(), Some(HeadError::TooLarge));
    // A head just under the cap is fine.
    let mut fits = b"CONNECT example.com:443 HTTP/1.1\r\nX-Pad: ".to_vec();
    fits.extend(std::iter::repeat_n(b'a', MAX_HEAD - 100));
    fits.extend_from_slice(b"\r\n\r\n");
    assert!(parse_head(&fits).unwrap().is_some());
}

#[tokio::test]
async fn heads_are_read_from_a_stream_in_pieces_within_a_deadline() {
    use tokio::io::AsyncWriteExt;
    let (mut client, mut server) = tokio::io::duplex(64);
    let writer = tokio::spawn(async move {
        client.write_all(b"CONNECT a.example:443 HT").await.unwrap();
        tokio::time::sleep(Duration::from_millis(30)).await;
        client.write_all(b"TP/1.1\r\n\r\nearly").await.unwrap();
        client
    });
    let parsed = read_head(&mut server, Duration::from_secs(2))
        .await
        .unwrap();
    assert_eq!(parsed.target, "a.example:443");
    assert_eq!(parsed.rest, b"early");
    let _client = writer.await.unwrap();

    // Nothing comes: a timeout. The peer leaves: closed.
    let (_idle, mut server) = tokio::io::duplex(64);
    assert_eq!(
        read_head(&mut server, Duration::from_millis(50))
            .await
            .err(),
        Some(HeadError::Timeout)
    );
    let (gone, mut server) = tokio::io::duplex(64);
    drop(gone);
    assert_eq!(
        read_head(&mut server, Duration::from_secs(1)).await.err(),
        Some(HeadError::Closed)
    );
}

#[test]
fn a_trickled_head_costs_a_linear_amount_of_work() {
    let mut head = b"CONNECT example.com:443 HTTP/1.1\r\nX-Pad: ".to_vec();
    head.extend(std::iter::repeat_n(b'a', 16_000));
    head.extend_from_slice(b"\r\n\r\n");
    let mut reader = HeadReader::new();
    let mut parsed = None;
    for byte in &head {
        assert!(parsed.is_none());
        parsed = reader.push(std::slice::from_ref(byte)).unwrap();
    }
    assert_eq!(parsed.unwrap().target, "example.com:443");
    // One look at every byte, and a little overlap for a blank line split between pieces.
    assert!(
        reader.scanned() < 5 * head.len() as u64,
        "{} for {}",
        reader.scanned(),
        head.len()
    );
}

#[test]
fn the_blank_line_is_found_across_pieces_and_a_missing_one_never_parses() {
    let mut reader = HeadReader::new();
    assert!(
        reader
            .push(b"CONNECT a.example:443 HTTP/1.1\r\nHost: a\r")
            .unwrap()
            .is_none()
    );
    assert!(reader.push(b"\n\r").unwrap().is_none());
    let head = reader.push(b"\nearly").unwrap().unwrap();
    assert_eq!(head.target, "a.example:443");
    assert_eq!(head.rest, b"early");
    // A head with bare line feeds never shows a blank line of the proper kind.
    let mut reader = HeadReader::new();
    assert!(
        reader
            .push(b"CONNECT a.example:443 HTTP/1.1\nHost: a\n\n")
            .unwrap()
            .is_none()
    );
    // Too big: with or without the blank line.
    let mut reader = HeadReader::new();
    assert_eq!(
        reader.push(&vec![b'a'; MAX_HEAD + 1]).err(),
        Some(HeadError::TooLarge)
    );
    let mut reader = HeadReader::new();
    let mut big = b"GET / HTTP/1.1\r\nX: ".to_vec();
    big.extend(std::iter::repeat_n(b'a', MAX_HEAD));
    big.extend_from_slice(b"\r\n\r\n");
    assert_eq!(reader.push(&big).err(), Some(HeadError::TooLarge));
}

#[test]
fn random_bytes_never_panic_the_parsers() {
    let pieces: [&[u8]; 14] = [
        b"CONNECT ",
        b"GET ",
        b"http://",
        b"example.com",
        b":443",
        b" HTTP/1.1",
        b"\r\n",
        b"\r\n\r\n",
        b"Host: x",
        b"\x00",
        b"\xff",
        b"%",
        b"[::1]",
        b" ",
    ];
    let mut state = 0x2545_f491_4f6c_dd1du64;
    let mut next = move || {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        state
    };
    for _ in 0..30_000 {
        let mut bytes = Vec::new();
        for _ in 0..(next() % 12) {
            bytes.extend_from_slice(pieces[(next() % pieces.len() as u64) as usize]);
        }
        let _ = parse_head(&bytes);
        let text = String::from_utf8_lossy(&bytes);
        let _ = parse_absolute_uri(&text);
        let _ = parse_absolute_uri(&format!("http://{text}"));
    }
}

#[test]
fn absolute_uris_are_taken_apart_strictly() {
    let ok = parse_absolute_uri("http://Example.com/a/b?c=d").unwrap();
    assert_eq!(ok.target.host, Host::Name("example.com".into()));
    assert_eq!(ok.target.port, 80);
    assert_eq!(ok.path_and_query, "/a/b?c=d");
    let ok = parse_absolute_uri("HTTP://example.com:8080").unwrap();
    assert_eq!(ok.target.port, 8080);
    assert_eq!(ok.path_and_query, "/");
    let ok = parse_absolute_uri("http://example.com?x=1").unwrap();
    assert_eq!(ok.path_and_query, "/?x=1");
    let ok = parse_absolute_uri("http://[2606:4700::1111]:81/p").unwrap();
    assert_eq!(ok.target.authority(), "[2606:4700::1111]:81");
    for bad in [
        "https://example.com/",
        "/just/a/path",
        "example.com:80",
        "ftp://example.com/",
        "http://user@example.com/",
        "http://user:pw@example.com/",
        "http://example.com/a#frag",
        "http://example.com/a b",
        "http://example.com/\u{e4}",
        "http://example.com\\@evil.example/",
        "http://example.com:99999/",
        "http://127.1/",
        "http:///path",
        "http://",
    ] {
        assert!(parse_absolute_uri(bad).is_err(), "{bad:?}");
    }
}

#[test]
fn the_request_for_the_origin_has_nothing_that_names_the_client() {
    let parsed = head(concat!(
        "POST http://Example.com:8080/submit?a=1 HTTP/1.1\r\n",
        "Host: other.example\r\n",
        "Proxy-Authorization: Bearer secret\r\n",
        "Proxy-Connection: keep-alive\r\n",
        "Connection: keep-alive, X-Hop\r\n",
        "X-Hop: 1\r\n",
        "Keep-Alive: timeout=5\r\n",
        "X-Forwarded-For: 10.0.0.1\r\n",
        "Forwarded: for=10.0.0.1\r\n",
        "Via: 1.1 proxy\r\n",
        "X-Real-IP: 10.0.0.1\r\n",
        "Upgrade: h2c\r\n",
        "TE: trailers\r\n",
        "User-Agent: Test/1\r\n",
        "Content-Length: 5\r\n",
        "Accept: */*\r\n",
        "\r\nhello"
    ));
    let uri = parse_absolute_uri(&parsed.target).unwrap();
    let out = String::from_utf8(rewrite_for_origin(&parsed, &uri)).unwrap();
    assert_eq!(
        out,
        "POST /submit?a=1 HTTP/1.1\r\nHost: example.com:8080\r\nUser-Agent: Test/1\r\nContent-Length: 5\r\nAccept: */*\r\nConnection: close\r\n\r\n"
    );
    assert_eq!(parsed.rest, b"hello");
    // Port 80 is left out of Host.
    let plain = head("GET http://example.com/ HTTP/1.1\r\nHost: example.com\r\n\r\n");
    let uri = parse_absolute_uri(&plain.target).unwrap();
    let out = String::from_utf8(rewrite_for_origin(&plain, &uri)).unwrap();
    assert!(
        out.starts_with("GET / HTTP/1.1\r\nHost: example.com\r\n"),
        "{out}"
    );
}
