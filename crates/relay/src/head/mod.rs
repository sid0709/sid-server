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
mod tests;
