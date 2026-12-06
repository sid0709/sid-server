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
mod tests {
    use super::*;
    use crate::{
        auth::Principal,
        limits::{LimitConfig, Limits},
        metrics::Metrics,
    };
    use sid_svc::shutdown::Shutdown;
    use std::{sync::Arc, time::Instant};
    use tokio::io::{DuplexStream, duplex};

    fn context(idle: Duration) -> TunnelContext {
        let limits = Limits::new(LimitConfig {
            max_per_account: 10,
            max_total: 10,
            rate_bps: 0,
            daily_bytes: 0,
            daily_window: Duration::from_secs(3600),
            max_preauth: 10,
            max_preauth_per_address: 10,
        });
        TunnelContext {
            guard: limits
                .open_tunnel(&Principal::Account("a".into()), Instant::now())
                .unwrap(),
            metrics: Arc::new(Metrics::default()),
            idle,
            lifetime: Duration::from_secs(30),
            shutdown: Shutdown::new(),
            drain: Duration::from_millis(100),
        }
    }

    /// A client end, an origin end, and the exchange between them running.
    fn start(idle: Duration) -> (DuplexStream, DuplexStream, tokio::task::JoinHandle<Ended>) {
        let (client_end, relay_client) = duplex(64 * 1024);
        let (relay_remote, origin_end) = duplex(64 * 1024);
        let ctx = context(idle);
        let task = tokio::spawn(run(Box::new(relay_client), Box::new(relay_remote), ctx));
        (client_end, origin_end, task)
    }

    async fn read_until_closed(stream: &mut DuplexStream) -> String {
        let mut out = Vec::new();
        tokio::time::timeout(Duration::from_secs(3), stream.read_to_end(&mut out))
            .await
            .expect("the relay closes the client side")
            .unwrap();
        String::from_utf8_lossy(&out).into_owned()
    }

    async fn read_exactly(stream: &mut DuplexStream, length: usize) -> String {
        let mut out = vec![0u8; length];
        tokio::time::timeout(Duration::from_secs(3), stream.read_exact(&mut out))
            .await
            .expect("the bytes arrive")
            .unwrap();
        String::from_utf8(out).unwrap()
    }

    #[tokio::test]
    async fn a_keep_alive_answer_is_turned_into_close_and_the_clients_later_bytes_go_nowhere() {
        let (mut client, mut origin, task) = start(Duration::from_secs(5));
        origin
            .write_all(
                b"HTTP/1.1 200 OK\r\nContent-Length: 5\r\nConnection: keep-alive\r\nKeep-Alive: timeout=60\r\nProxy-Connection: keep-alive\r\nX-Kept: yes\r\n\r\nhello",
            )
            .await
            .unwrap();
        let expected =
            "HTTP/1.1 200 OK\r\nContent-Length: 5\r\nX-Kept: yes\r\nConnection: close\r\n\r\nhello";
        assert_eq!(read_exactly(&mut client, expected.len()).await, expected);

        // The client (wrongly) reuses the socket: nothing of it reaches the origin.
        client
            .write_all(b"GET http://bank.example/ HTTP/1.1\r\nProxy-Authorization: Bearer secret\r\nCookie: s=1\r\n\r\n")
            .await
            .unwrap();
        let mut seen = vec![0u8; 64];
        let got = tokio::time::timeout(Duration::from_millis(300), origin.read(&mut seen)).await;
        assert!(got.is_err(), "the origin was sent {:?}", got);
        // The exchange ends when the client closes.
        drop(client);
        assert_eq!(
            tokio::time::timeout(Duration::from_secs(3), task)
                .await
                .unwrap()
                .unwrap(),
            Ended::Served
        );
    }

    #[tokio::test]
    async fn the_body_of_the_request_reaches_the_origin_until_the_answer_is_there() {
        let (mut client, mut origin, task) = start(Duration::from_secs(5));
        client.write_all(b"first half of a body, ").await.unwrap();
        assert_eq!(
            read_exactly(&mut origin, 22).await,
            "first half of a body, "
        );
        client.write_all(b"second half").await.unwrap();
        assert_eq!(read_exactly(&mut origin, 11).await, "second half");
        origin
            .write_all(b"HTTP/1.1 201 Created\r\nContent-Length: 0\r\n\r\n")
            .await
            .unwrap();
        let expected = "HTTP/1.1 201 Created\r\nContent-Length: 0\r\nConnection: close\r\n\r\n";
        assert_eq!(read_exactly(&mut client, expected.len()).await, expected);
        drop(client);
        drop(origin);
        assert_eq!(task.await.unwrap(), Ended::Served);
    }

    #[tokio::test]
    async fn interim_answers_go_through_unchanged_and_the_final_one_is_rewritten() {
        let (mut client, mut origin, task) = start(Duration::from_secs(5));
        client
            .write_all(b"the body the origin asked for")
            .await
            .unwrap();
        origin
            .write_all(
                b"HTTP/1.1 100 Continue\r\nConnection: keep-alive\r\n\r\nHTTP/1.1 103 Early Hints\r\nLink: </a.css>; rel=preload\r\n\r\nHTTP/1.1 200 OK\r\nConnection: keep-alive, X-Hop\r\nX-Hop: 1\r\nUpgrade: h2c\r\nProxy-Authenticate: Basic realm=\"x\"\r\nSet-Cookie: a=b\r\n\r\n",
            )
            .await
            .unwrap();
        drop(origin);
        let got = read_until_closed(&mut client).await;
        assert_eq!(
            got,
            "HTTP/1.1 100 Continue\r\nConnection: keep-alive\r\n\r\nHTTP/1.1 103 Early Hints\r\nLink: </a.css>; rel=preload\r\n\r\nHTTP/1.1 200 OK\r\nSet-Cookie: a=b\r\nConnection: close\r\n\r\n"
        );
        assert_eq!(task.await.unwrap(), Ended::Served);
    }

    #[tokio::test]
    async fn an_origin_that_answers_early_and_closes_still_gets_its_answer_to_the_client() {
        let (mut client, mut origin, task) = start(Duration::from_secs(5));
        origin
            .write_all(
                b"HTTP/1.1 413 Payload Too Large\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
            )
            .await
            .unwrap();
        drop(origin);
        // The client is still sending its upload, into a connection the origin has closed.
        for _ in 0..4 {
            let _ = client.write_all(&[7u8; 8192]).await;
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        let got = read_until_closed(&mut client).await;
        assert_eq!(
            got,
            "HTTP/1.1 413 Payload Too Large\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
        );
        assert_eq!(task.await.unwrap(), Ended::Served);
    }

    #[tokio::test]
    async fn an_http_1_0_answer_keeps_its_version_and_its_reason() {
        let (mut client, mut origin, task) = start(Duration::from_secs(5));
        origin
            .write_all(b"HTTP/1.0 404 Not Here\r\nContent-Type: text/plain\r\n\r\ngone")
            .await
            .unwrap();
        drop(origin);
        assert_eq!(
            read_until_closed(&mut client).await,
            "HTTP/1.0 404 Not Here\r\nContent-Type: text/plain\r\nConnection: close\r\n\r\ngone"
        );
        assert_eq!(task.await.unwrap(), Ended::Served);
    }

    #[tokio::test]
    async fn answers_the_relay_will_not_carry_become_a_502() {
        let big = format!(
            "HTTP/1.1 200 OK\r\nX-Pad: {}\r\n\r\n",
            "a".repeat(MAX_HEAD + 100)
        );
        let many = {
            let mut head = String::from("HTTP/1.1 200 OK\r\n");
            for index in 0..=MAX_HEADERS {
                head.push_str(&format!("X-{index}: v\r\n"));
            }
            head.push_str("\r\n");
            head
        };
        let cases: Vec<(&str, Vec<u8>, Failure)> = vec![
            ("a protocol switch", b"HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n\r\n".to_vec(), Failure::Switching),
            ("a proxy login asked by an origin", b"HTTP/1.1 407 Proxy Authentication Required\r\nProxy-Authenticate: Basic realm=\"bank\"\r\n\r\n".to_vec(), Failure::ProxyChallenge),
            ("not HTTP", b"SSH-2.0-OpenSSH_9.6\r\n\r\n".to_vec(), Failure::Malformed),
            ("HTTP/0.9 style", b"<html>no head</html>\r\n\r\n".to_vec(), Failure::Malformed),
            ("a status below 100", b"HTTP/1.1 099 Low\r\n\r\n".to_vec(), Failure::Malformed),
            ("a status above 599", b"HTTP/1.1 600 High\r\n\r\n".to_vec(), Failure::Malformed),
            ("a head over 16 KiB", big.into_bytes(), Failure::Malformed),
            ("over 64 headers", many.into_bytes(), Failure::Malformed),
            ("too many interim answers", "HTTP/1.1 100 Continue\r\n\r\n".repeat(MAX_INTERIM + 1).into_bytes(), Failure::Malformed),
        ];
        for (what, bytes, failure) in cases {
            let (mut client, mut origin, task) = start(Duration::from_secs(5));
            origin.write_all(&bytes).await.unwrap();
            let got = read_until_closed(&mut client).await;
            assert!(
                got.ends_with(&format!("\r\n\r\n{}\n", failure.code())),
                "{what}: {got}"
            );
            assert!(
                got.contains("HTTP/1.1 502 Bad Gateway\r\n"),
                "{what}: {got}"
            );
            assert!(got.contains("Connection: close\r\n"), "{what}");
            assert_eq!(task.await.unwrap(), Ended::Failed(failure), "{what}");
        }
    }

    #[tokio::test]
    async fn an_origin_that_closes_or_stalls_before_an_answer_is_a_502() {
        let (mut client, origin, task) = start(Duration::from_secs(5));
        drop(origin);
        let got = read_until_closed(&mut client).await;
        assert!(
            got.contains("502 Bad Gateway") && got.contains("origin_gave_no_answer"),
            "{got}"
        );
        assert_eq!(task.await.unwrap(), Ended::Failed(Failure::NoAnswer));

        // Half a head, then silence: the idle time ends the wait.
        let (mut client, mut origin, task) = start(Duration::from_millis(200));
        origin
            .write_all(b"HTTP/1.1 200 OK\r\nContent-Le")
            .await
            .unwrap();
        let got = read_until_closed(&mut client).await;
        assert!(got.contains("origin_gave_no_answer"), "{got}");
        assert_eq!(task.await.unwrap(), Ended::Failed(Failure::NoAnswer));
        drop(origin);
    }

    #[tokio::test]
    async fn the_client_leaving_first_is_not_an_answer() {
        let (client, _origin, task) = start(Duration::from_secs(5));
        drop(client);
        // No request body and no answer: with the client gone the exchange waits for the answer
        // (the client may only have half-closed), and the idle time or the origin ends it.
        let ended = tokio::time::timeout(Duration::from_millis(300), task).await;
        assert!(ended.is_err());
    }

    #[test]
    fn a_head_with_no_body_is_rewritten_too() {
        let rewritten = rewrite_head(
            &parse_response(b"HTTP/1.1 204 No Content\r\nConnection: close\r\n\r\n").unwrap(),
        );
        assert_eq!(
            rewritten,
            b"HTTP/1.1 204 No Content\r\nConnection: close\r\n\r\n"
        );
    }
}
