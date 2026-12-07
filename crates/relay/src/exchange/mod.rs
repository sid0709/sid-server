//! A forwarded plain-HTTP request: one request, one answer, then the connection is over.
//!
//! The relay does not trust an origin to end the connection. A hostile origin can answer with
//! keep-alive and say nothing more, and a browser (which keeps its sockets to a proxy for reuse)
//! would then send its next request, with its proxy login and cookies and for any other site,
//! down the same socket, and the origin would read it. So the relay reads the origin's answer
//! itself:
//!
//! - its head is parsed, and the final one is rewritten: `Connection`, `Keep-Alive`,
//!   `Proxy-Connection`, `Upgrade` and every header named by `Connection` are removed, so are the
//!   `Proxy-Authenticate` ones that would make the browser ask the person for the relay's login on
//!   an origin's say, and `Connection: close` is added, so the browser does not reuse the socket;
//! - interim answers (`100 Continue`, `103 Early Hints`) go through as they are, `101` and `407`
//!   from an origin are refused (502), and so is a head that is not HTTP or is too large;
//! - once the final head has been sent on, the direction from the client to the origin is shut:
//!   whatever the client sends after that is read and thrown away, never forwarded.
//!
//! The body of the request goes to the origin as it comes until then (an upload, or what follows
//! `Expect: 100-continue`); the body of the answer goes back as it comes.

use std::{
    io,
    sync::atomic::{AtomicBool, Ordering},
    time::Duration,
};

use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};

use crate::{
    head::{MAX_HEAD, find_blank_line},
    metrics::Direction,
    tunnel::{Activity, BoxedStream, TunnelContext, copy_half, hard_stop, send_charged},
};

/// How many interim (1xx) answers are passed on before the origin is given up on.
const MAX_INTERIM: usize = 8;
/// The idle clock of the whole exchange runs this much longer than the wait for each piece of
/// the origin's head, so that an origin that falls silent is answered with a 502 before the
/// exchange is simply cut.
const ANSWER_GRACE: Duration = Duration::from_secs(2);
const MAX_HEADERS: usize = 64;

/// Why no usable answer came from the origin.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Failure {
    /// Not an HTTP answer, or a head over 16 KiB or with over 64 headers.
    Malformed,
    /// `101`: a change of protocol, which this relay does not carry for plain requests.
    Switching,
    /// `407` from an origin: the browser would take it for the relay asking for a login.
    ProxyChallenge,
    /// The origin closed or fell silent before a final head.
    NoAnswer,
}

impl Failure {
    pub fn code(self) -> &'static str {
        match self {
            Self::Malformed => "bad_origin_response",
            Self::Switching => "origin_switching_protocols",
            Self::ProxyChallenge => "origin_asked_for_proxy_login",
            Self::NoAnswer => "origin_gave_no_answer",
        }
    }
}

/// How an exchange ended.
#[derive(Debug, PartialEq, Eq)]
pub enum Ended {
    /// The final head went to the client.
    Served,
    /// It did not: the origin's answer was refused (the client was told with a 502).
    Failed(Failure),
    /// It did not: the client left, the clocks ran out or the relay was stopped first.
    Dropped,
}

/// A final head and the bytes of the answer that came behind it.
struct Answer {
    head: Vec<u8>,
    body_start: Vec<u8>,
}

struct Parsed {
    status: u16,
    minor: u8,
    reason: String,
    headers: Vec<(String, Vec<u8>)>,
    length: usize,
}

fn parse_response(head: &[u8]) -> Result<Parsed, Failure> {
    let mut storage = [httparse::EMPTY_HEADER; MAX_HEADERS];
    let mut response = httparse::Response::new(&mut storage);
    match response.parse(head) {
        Ok(httparse::Status::Complete(length)) => {
            let (Some(status), Some(minor)) = (response.code, response.version) else {
                return Err(Failure::Malformed);
            };
            if !(100..=599).contains(&status) {
                return Err(Failure::Malformed);
            }
            Ok(Parsed {
                status,
                minor,
                reason: response.reason.unwrap_or("").to_owned(),
                headers: response
                    .headers
                    .iter()
                    .map(|header| (header.name.to_owned(), header.value.to_vec()))
                    .collect(),
                length,
            })
        }
        _ => Err(Failure::Malformed),
    }
}

/// The final head as the client gets it.
fn rewrite_head(parsed: &Parsed) -> Vec<u8> {
    let named_by_connection: Vec<String> = parsed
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
    let mut out = format!(
        "HTTP/1.{} {} {}\r\n",
        parsed.minor.min(1),
        parsed.status,
        parsed.reason
    )
    .into_bytes();
    for (name, value) in &parsed.headers {
        let lower = name.to_ascii_lowercase();
        let dropped = matches!(
            lower.as_str(),
            "connection"
                | "keep-alive"
                | "proxy-connection"
                | "upgrade"
                | "proxy-authenticate"
                | "proxy-authentication-info"
                | "proxy-authorization"
        ) || named_by_connection.contains(&lower);
        if dropped {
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

/// Reads the origin's answer up to its final head, passing interim answers on to `to` as they
/// are. Each wait for more bytes may take as long as the idle time.
async fn read_answer<R, W>(
    from: &mut R,
    to: &mut W,
    idle: Duration,
    activity: &Activity,
) -> Result<Answer, Failure>
where
    R: AsyncRead + Unpin,
    W: AsyncWrite + Unpin,
{
    let mut buffer: Vec<u8> = Vec::with_capacity(4096);
    let mut searched = 0usize;
    let mut interim = 0usize;
    let mut chunk = [0u8; 4096];
    loop {
        if let Some(end) = find_blank_line(&buffer, searched.saturating_sub(3)) {
            if end > MAX_HEAD {
                return Err(Failure::Malformed);
            }
            let parsed = parse_response(&buffer[..end])?;
            if parsed.length != end {
                return Err(Failure::Malformed);
            }
            match parsed.status {
                101 => return Err(Failure::Switching),
                407 => return Err(Failure::ProxyChallenge),
                100..=199 => {
                    interim += 1;
                    if interim > MAX_INTERIM {
                        return Err(Failure::Malformed);
                    }
                    // An interim answer goes through exactly as it came.
                    to.write_all(&buffer[..end])
                        .await
                        .map_err(|_| Failure::NoAnswer)?;
                    buffer.drain(..end);
                    searched = 0;
                    continue;
                }
                _ => {
                    return Ok(Answer {
                        head: rewrite_head(&parsed),
                        body_start: buffer[end..].to_vec(),
                    });
                }
            }
        }
        searched = buffer.len();
        if buffer.len() > MAX_HEAD {
            return Err(Failure::Malformed);
        }
        match tokio::time::timeout(idle, from.read(&mut chunk)).await {
            Ok(Ok(count)) if count > 0 => {
                activity.touch();
                buffer.extend_from_slice(&chunk[..count]);
            }
            _ => return Err(Failure::NoAnswer),
        }
    }
}

/// What the client is told when the origin's answer cannot be used.
async fn refuse<W: AsyncWrite + Unpin>(to: &mut W, failure: Failure) {
    let body = format!("{}\n", failure.code());
    let text = format!(
        "HTTP/1.1 502 Bad Gateway\r\nContent-Type: text/plain\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    let _ = tokio::time::timeout(Duration::from_secs(5), to.write_all(text.as_bytes())).await;
    let _ = tokio::time::timeout(Duration::from_secs(2), to.shutdown()).await;
}

/// The request's body (and whatever else the client sends) to the origin, until the final head
/// of the answer has gone to the client; after that what the client sends is read and dropped.
async fn upload<R, W>(
    mut from: R,
    mut to: W,
    ctx: &TunnelContext,
    activity: &Activity,
    answered: &AtomicBool,
) -> io::Result<()>
where
    R: AsyncRead + Unpin,
    W: AsyncWrite + Unpin,
{
    let mut buffer = vec![0u8; 16 * 1024];
    loop {
        let count = from.read(&mut buffer).await?;
        if count == 0 {
            if !answered.load(Ordering::Acquire) {
                let _ = to.shutdown().await;
            }
            return Ok(());
        }
        if answered.load(Ordering::Acquire) {
            // The answer is on its way and said `Connection: close`: nothing more of the client's
            // belongs to this exchange. It is not forwarded, and it does not keep the exchange alive.
            continue;
        }
        activity.touch();
        send_charged(&mut to, &buffer[..count], Direction::Up, ctx, activity).await?;
    }
}

/// The origin's answer to the client.
async fn download<R, W>(
    mut from: R,
    mut to: W,
    ctx: &TunnelContext,
    activity: &Activity,
    answered: &AtomicBool,
) -> Result<(), Failure>
where
    R: AsyncRead + Unpin,
    W: AsyncWrite + Unpin,
{
    let answer = match read_answer(&mut from, &mut to, ctx.idle, activity).await {
        Ok(answer) => answer,
        Err(failure) => {
            refuse(&mut to, failure).await;
            return Err(failure);
        }
    };
    answered.store(true, Ordering::Release);
    if send_charged(&mut to, &answer.head, Direction::Down, ctx, activity)
        .await
        .is_err()
    {
        return Ok(());
    }
    if !answer.body_start.is_empty()
        && send_charged(&mut to, &answer.body_start, Direction::Down, ctx, activity)
            .await
            .is_err()
    {
        return Ok(());
    }
    let _ = copy_half(from, to, Direction::Down, ctx, activity).await;
    Ok(())
}

/// Carries one request and its answer between `client` and `remote` (the request's head, and any
/// of its body that was read with it, have been sent already).
pub async fn run(client: BoxedStream, remote: BoxedStream, ctx: TunnelContext) -> Ended {
    let _open = ctx.metrics.tunnel_open();
    let (client_read, client_write) = tokio::io::split(client);
    let (remote_read, remote_write) = tokio::io::split(remote);
    let activity = Activity::new();
    activity.touch();
    let answered = AtomicBool::new(false);
    let up = upload(client_read, remote_write, &ctx, &activity, &answered);
    let down = download(remote_read, client_write, &ctx, &activity, &answered);
    let both_done = async {
        let mut up = std::pin::pin!(up);
        let mut down = std::pin::pin!(down);
        tokio::select! {
            result = &mut down => result,
            _ = &mut up => {
                // The upload is over, because the client has sent all it has or because the
                // origin stopped taking it (an origin that answers early and closes does that).
                // Before the answer's head the answer may still be coming, and a client that only
                // half-closed waits for it, so wait for it. After the head, the client has read
                // `Connection: close` and closed its side: done.
                if answered.load(Ordering::Acquire) {
                    Ok(())
                } else {
                    down.await
                }
            }
        }
    };
    let result = tokio::select! {
        result = both_done => result,
        () = activity.idle(ctx.idle + ANSWER_GRACE) => Ok(()),
        () = tokio::time::sleep(ctx.lifetime) => Ok(()),
        () = hard_stop(&ctx.shutdown, ctx.drain) => Ok(()),
    };
    match result {
        Err(failure) => Ended::Failed(failure),
        Ok(()) if answered.load(Ordering::Acquire) => Ended::Served,
        Ok(()) => Ended::Dropped,
    }
}

#[cfg(test)]
mod tests;
