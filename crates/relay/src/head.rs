//! The head of a client's request: read with a hard size cap and a deadline, parsed, and (for a
//! plain HTTP request) rewritten for the origin.
//!
//! The relay serves one request per connection: a `CONNECT` that turns into a tunnel, or an
//! absolute-form `http://` request that is forwarded once. So nothing here frames bodies: the
//! bytes after the head go to the other side as they come.

use std::time::Duration;

use tokio::{
    io::{AsyncRead, AsyncReadExt},
    time::{Instant, timeout},
};

use crate::target::{Refusal, Target, parse_authority};

/// The largest request head accepted (request line and headers), in bytes.
pub const MAX_HEAD: usize = 16 * 1024;
const MAX_HEADERS: usize = 64;

/// A parsed request head.
#[derive(Debug)]
pub struct Head {
    pub method: String,
    /// The request target as written: `host:port` for CONNECT, a URL for a plain request.
    pub target: String,
    pub minor_version: u8,
    pub headers: Vec<(String, Vec<u8>)>,
    /// Bytes that came after the blank line (the start of a body, or of a tunnel).
    pub rest: Vec<u8>,
}

impl Head {
    /// The first header called `name` (ASCII case does not matter).
    pub fn header(&self, name: &str) -> Option<&[u8]> {
        self.headers
            .iter()
            .find(|(have, _)| have.eq_ignore_ascii_case(name))
            .map(|(_, value)| value.as_slice())
    }
}

/// Why no usable head was read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HeadError {
    /// More than [`MAX_HEAD`] bytes or [`MAX_HEADERS`] headers (431).
    TooLarge,
    /// Not HTTP (400).
    Malformed,
    /// The deadline passed (408).
    Timeout,
    /// The client went away; there is nobody to answer.
    Closed,
}

/// Parses `buf` as a request head: `Ok(None)` while it is incomplete.
pub fn parse_head(buf: &[u8]) -> Result<Option<Head>, HeadError> {
    let mut storage = [httparse::EMPTY_HEADER; MAX_HEADERS];
    let mut request = httparse::Request::new(&mut storage);
    match request.parse(buf) {
        Ok(httparse::Status::Complete(length)) => {
            if length > MAX_HEAD {
                return Err(HeadError::TooLarge);
            }
            let (Some(method), Some(target), Some(version)) =
                (request.method, request.path, request.version)
            else {
                return Err(HeadError::Malformed);
            };
            Ok(Some(Head {
                method: method.to_owned(),
                target: target.to_owned(),
                minor_version: version,
                headers: request
                    .headers
                    .iter()
                    .map(|header| (header.name.to_owned(), header.value.to_vec()))
                    .collect(),
                rest: buf[length..].to_vec(),
            }))
        }
        Ok(httparse::Status::Partial) => {
            if buf.len() > MAX_HEAD {
                Err(HeadError::TooLarge)
            } else {
                Ok(None)
            }
        }
        Err(httparse::Error::TooManyHeaders) => Err(HeadError::TooLarge),
        Err(_) => Err(HeadError::Malformed),
    }
}

/// Where the blank line that ends a head is: the index just after `\r\n\r\n`, searching
/// from `from`.
pub fn find_blank_line(buf: &[u8], from: usize) -> Option<usize> {
    buf.get(from..)?
        .windows(4)
        .position(|window| window == b"\r\n\r\n")
        .map(|at| from + at + 4)
}

/// Collects the bytes of a request head and parses them once, when the blank line that ends it
/// has arrived. Each new piece is searched from just before where the last one ended, so that a
/// head trickled in a byte at a time costs a linear amount of work, not a quadratic one.
#[derive(Default)]
pub struct HeadReader {
    buf: Vec<u8>,
    searched: usize,
    scanned: u64,
}

impl HeadReader {
    pub fn new() -> Self {
        Self {
            buf: Vec::with_capacity(2048),
            ..Self::default()
        }
    }

    /// How many bytes have been looked at so far (for tests of the cost).
    pub fn scanned(&self) -> u64 {
        self.scanned
    }

    /// Adds what arrived. `Ok(None)` while the head is not complete.
    pub fn push(&mut self, bytes: &[u8]) -> Result<Option<Head>, HeadError> {
        self.buf.extend_from_slice(bytes);
        let from = self.searched.saturating_sub(3);
        match find_blank_line(&self.buf, from) {
            Some(end) => {
                self.scanned += (end - from) as u64;
                if end > MAX_HEAD {
                    return Err(HeadError::TooLarge);
                }
                // The blank line is there, so the parser must finish; anything else is not HTTP.
                match parse_head(&self.buf)? {
                    Some(head) => Ok(Some(head)),
                    None => Err(HeadError::Malformed),
                }
            }
            None => {
                self.scanned += (self.buf.len() - from) as u64;
                self.searched = self.buf.len();
                if self.buf.len() > MAX_HEAD {
                    Err(HeadError::TooLarge)
                } else {
                    Ok(None)
                }
            }
        }
    }
}

/// Reads a request head from `stream` within `limit`. A head is parsed only once its blank line
/// has been seen.
pub async fn read_head<R: AsyncRead + Unpin>(
    stream: &mut R,
    limit: Duration,
) -> Result<Head, HeadError> {
    let deadline = Instant::now() + limit;
    let mut reader = HeadReader::new();
    let mut chunk = [0u8; 4096];
    loop {
        let read = timeout_at(deadline, stream.read(&mut chunk)).await;
        match read {
            None => return Err(HeadError::Timeout),
            Some(Ok(0) | Err(_)) => return Err(HeadError::Closed),
            Some(Ok(count)) => {
                if let Some(head) = reader.push(&chunk[..count])? {
                    return Ok(head);
                }
            }
        }
    }
}

async fn timeout_at<F: Future>(deadline: Instant, future: F) -> Option<F::Output> {
    timeout(deadline.saturating_duration_since(Instant::now()), future)
        .await
        .ok()
}

/// A plain-HTTP request target, `http://host[:port]/path?query`, taken apart.
#[derive(Debug, PartialEq, Eq)]
pub struct AbsoluteUri {
    pub target: Target,
    /// What goes on the origin's request line: always starts with `/`.
    pub path_and_query: String,
}

/// Reads the target of an absolute-form request. Only `http://` is forwarded (a client reaches
/// an `https://` site with CONNECT); user names in the URL and fragments are refused.
pub fn parse_absolute_uri(uri: &str) -> Result<AbsoluteUri, Refusal> {
    let rest = match uri.get(..7) {
        Some(scheme) if scheme.eq_ignore_ascii_case("http://") => &uri[7..],
        _ => return Err(Refusal::Syntax("not_absolute_http")),
    };
    if rest
        .bytes()
        .any(|byte| byte <= b' ' || byte >= 0x7f || byte == b'\\' || byte == b'#')
    {
        return Err(Refusal::Syntax("bad_uri"));
    }
    let end = rest.find(['/', '?']).unwrap_or(rest.len());
    let (authority, tail) = rest.split_at(end);
    if authority.contains('@') {
        return Err(Refusal::Syntax("bad_uri"));
    }
    let path_and_query = if tail.starts_with('/') {
        tail.to_owned()
    } else {
        format!("/{tail}")
    };
    Ok(AbsoluteUri {
        target: parse_authority(authority, Some(80))?,
        path_and_query,
    })
}

/// Headers the relay never passes on: hop-by-hop ones, ones the relay sets itself, and ones that
/// would tell the origin who the client is.
fn is_dropped(name: &str, named_by_connection: &[String]) -> bool {
    let name = name.to_ascii_lowercase();
    const DROPPED: [&str; 12] = [
        "host",
        "connection",
        "keep-alive",
        "te",
        "upgrade",
        "forwarded",
        "via",
        "x-real-ip",
        "x-client-ip",
        "true-client-ip",
        "cf-connecting-ip",
        "client-ip",
    ];
    DROPPED.contains(&name.as_str())
        || name.starts_with("proxy-")
        || name.starts_with("x-forwarded-")
        || named_by_connection.contains(&name)
}

/// The request as the origin gets it: origin-form request line, `Host` from the URL, the
/// client's other headers minus what [`is_dropped`] lists, and `Connection: close`.
pub fn rewrite_for_origin(head: &Head, uri: &AbsoluteUri) -> Vec<u8> {
    let named_by_connection: Vec<String> = head
        .headers
        .iter()
        .filter(|(name, _)| name.eq_ignore_ascii_case("connection"))
        .flat_map(|(_, value)| {
            String::from_utf8_lossy(value)
                .split(',')
                .map(|token| token.trim().to_ascii_lowercase())
                .filter(|token| !token.is_empty())
                .collect::<Vec<_>>()
        })
        .collect();
    let host = if uri.target.port == 80 {
        uri.target.host_text()
    } else {
        uri.target.authority()
    };
    let mut out = Vec::with_capacity(512);
    out.extend_from_slice(
        format!(
            "{} {} HTTP/1.1\r\nHost: {host}\r\n",
            head.method, uri.path_and_query
        )
        .as_bytes(),
    );
    for (name, value) in &head.headers {
        if is_dropped(name, &named_by_connection) {
            continue;
        }
        out.extend_from_slice(name.as_bytes());
        out.extend_from_slice(b": ");
        out.extend_from_slice(value);
        out.extend_from_slice(b"\r\n");
    }
    out.extend_from_slice(b"Connection: close\r\n\r\n");
    out
}

#[cfg(test)]
mod tests {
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
}
