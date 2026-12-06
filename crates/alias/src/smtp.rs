//! A small SMTP server (RFC 5321) for receiving mail, with STARTTLS.
//!
//! It speaks the protocol and nothing else: what to do with a sender, a recipient or a message is
//! decided by a [`Handler`]. Built for a forwarder, so on purpose:
//! - a transaction has one recipient (a second `RCPT` gets `452`, and a correct sending server
//!   retries the others in another transaction), so the answer to `DATA` is the answer for that
//!   recipient and nothing is accepted that cannot be delivered;
//! - the end of the data is exactly CRLF "." CRLF, and nothing is delivered before it;
//! - nothing is written to disk: a message lives in memory from `DATA` to the handler's answer;
//! - `STARTTLS` closes the connection when the client sent anything after the command (the
//!   plaintext-injection trick);
//! - every wait has a limit, and a client that makes too many mistakes is dropped.

use std::{future::Future, net::SocketAddr, sync::Arc, time::Duration};

use sid_svc::shutdown::Shutdown;
use tokio::{
    io::{AsyncRead, AsyncReadExt as _, AsyncWrite, AsyncWriteExt as _},
    net::{TcpListener, TcpStream},
    sync::Semaphore,
    time::{Instant, timeout, timeout_at},
};

use crate::{
    address::{after_keyword, parse_path},
    tls::TlsState,
};

pub trait Io: AsyncRead + AsyncWrite + Unpin + Send {}
impl<T: AsyncRead + AsyncWrite + Unpin + Send> Io for T {}

/// An SMTP reply: a three-digit code and text that starts with the enhanced status code
/// (`5.1.1 No such user`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reply {
    pub code: u16,
    pub text: String,
}

impl Reply {
    pub fn new(code: u16, text: impl Into<String>) -> Self {
        Self {
            code,
            text: text.into(),
        }
    }

    pub fn ok(text: impl Into<String>) -> Self {
        Self::new(250, text)
    }
}

/// Who is connected.
#[derive(Clone, Debug)]
pub struct Peer {
    pub addr: SocketAddr,
    pub tls: bool,
    /// What the client called itself in `EHLO` (never trusted).
    pub helo: String,
}

/// What has been accepted so far in the current transaction.
#[derive(Clone, Debug, Default)]
pub struct Transaction {
    /// The sender; empty for the null sender (a bounce).
    pub from: String,
    pub rcpts: Vec<String>,
}

/// What a server does with what it receives. The futures must be `Send`.
pub trait Handler: Send + Sync + 'static {
    /// A client connected. `Err` sends the reply and closes the connection.
    fn connect(&self, peer: &Peer) -> impl Future<Output = Result<(), Reply>> + Send;
    /// The connection of a client that `connect` accepted has ended. Does nothing by default.
    fn disconnect(&self, _peer: &Peer) {}
    /// `MAIL FROM`: `Err` refuses the sender.
    fn mail(
        &self,
        peer: &Peer,
        from: &str,
        size: Option<u64>,
    ) -> impl Future<Output = Result<(), Reply>> + Send;
    /// `RCPT TO` (the first recipient only): `Err` refuses the recipient.
    fn rcpt(
        &self,
        peer: &Peer,
        tx: &Transaction,
        to: &str,
    ) -> impl Future<Output = Result<(), Reply>> + Send;
    /// The complete message, CRLF line breaks as received, dots unstuffed. The reply is final.
    fn data(
        &self,
        peer: &Peer,
        tx: Transaction,
        body: Vec<u8>,
    ) -> impl Future<Output = Reply> + Send;
}

pub struct ServerConfig {
    pub hostname: String,
    /// Largest message accepted, in bytes (announced in `SIZE`).
    pub max_size: u64,
    pub max_connections: usize,
    /// How long a silent client may stay.
    pub idle_timeout: Duration,
    /// How long one `DATA` may take in all.
    pub data_timeout: Duration,
    pub tls: Option<Arc<TlsState>>,
    /// Mistakes (bad commands, refused recipients) before the client is dropped.
    pub max_errors: u32,
    /// Messages being received or handled at once: a message is held in memory, so this bounds
    /// the memory the server can be made to use. A client that asks for more waits (`451`).
    pub data_slots: usize,
}

/// Why reading from a client stopped.
#[derive(Debug, PartialEq, Eq)]
enum Stop {
    Closed,
    Timeout,
    TooLong,
    Shutdown,
}

struct Conn {
    io: Box<dyn Io>,
    buf: Vec<u8>,
    start: usize,
}

impl Conn {
    fn new(io: Box<dyn Io>) -> Self {
        Self {
            io,
            buf: Vec::with_capacity(4096),
            start: 0,
        }
    }

    fn buffered(&self) -> bool {
        self.start < self.buf.len()
    }

    async fn fill(&mut self, wait: Duration) -> Result<(), Stop> {
        if self.start > 0 && self.start == self.buf.len() {
            self.buf.clear();
            self.start = 0;
        } else if self.start > 64 * 1024 {
            self.buf.drain(..self.start);
            self.start = 0;
        }
        match timeout(wait, self.io.read_buf(&mut self.buf)).await {
            Err(_) => Err(Stop::Timeout),
            Ok(Err(_)) | Ok(Ok(0)) => Err(Stop::Closed),
            Ok(Ok(_)) => Ok(()),
        }
    }

    /// One command line, without its line break. Lines longer than `limit` are an error.
    ///
    /// `wait` is the time for the whole line, from the call: a client that sends a byte every
    /// 100 seconds cannot keep a connection busy for days on one line.
    async fn read_line(&mut self, wait: Duration, limit: usize) -> Result<String, Stop> {
        let deadline = Instant::now() + wait;
        loop {
            if let Some(end) = self.buf[self.start..]
                .iter()
                .position(|byte| *byte == b'\n')
            {
                let mut line = &self.buf[self.start..self.start + end];
                self.start += end + 1;
                if line.ends_with(b"\r") {
                    line = &line[..line.len() - 1];
                }
                if line.len() > limit {
                    return Err(Stop::TooLong);
                }
                return Ok(String::from_utf8_lossy(line).into_owned());
            }
            if self.buf.len() - self.start > limit {
                return Err(Stop::TooLong);
            }
            self.fill(deadline.saturating_duration_since(Instant::now()))
                .await?;
        }
    }

    async fn write(&mut self, bytes: &[u8]) -> Result<(), Stop> {
        match timeout(Duration::from_secs(60), async {
            self.io.write_all(bytes).await?;
            self.io.flush().await
        })
        .await
        {
            Ok(Ok(())) => Ok(()),
            Ok(Err(_)) => Err(Stop::Closed),
            Err(_) => Err(Stop::Timeout),
        }
    }

    async fn reply(&mut self, reply: &Reply) -> Result<(), Stop> {
        let text = format!(
            "{} {}\r\n",
            reply.code,
            reply.text.replace(['\r', '\n'], " ")
        );
        self.write(text.as_bytes()).await
    }

    async fn reply_lines(&mut self, code: u16, lines: &[String]) -> Result<(), Stop> {
        let mut text = String::new();
        for (index, line) in lines.iter().enumerate() {
            let separator = if index + 1 == lines.len() { ' ' } else { '-' };
            text.push_str(&format!("{code}{separator}{line}\r\n"));
        }
        self.write(text.as_bytes()).await
    }
}

enum Data {
    Complete(Vec<u8>),
    TooBig,
}

/// Where the reader of `DATA` is in the line it is reading.
#[derive(Clone, Copy)]
enum Scan {
    Normal,
    Cr,
    LineStart,
    /// A dot at the start of a line.
    Stuffed,
    /// A dot and a CR at the start of a line: one LF from the end of the data.
    Ending,
}

/// Reads the message after `DATA` up to CRLF "." CRLF, removing the dot-stuffing.
async fn read_data(conn: &mut Conn, config: &ServerConfig) -> Result<Data, Stop> {
    let deadline = Instant::now() + config.data_timeout;
    let max = usize::try_from(config.max_size).unwrap_or(usize::MAX);
    // A client that goes on far beyond the limit is cut off rather than read to the end.
    let hard_cap = max.saturating_mul(2).saturating_add(1 << 20);
    let mut out: Vec<u8> = Vec::new();
    let mut overflow = false;
    let mut seen = 0usize;
    let mut state = Scan::LineStart;
    loop {
        if !conn.buffered() {
            match timeout_at(deadline, conn.fill(config.idle_timeout)).await {
                Err(_) => return Err(Stop::Timeout),
                Ok(result) => result?,
            }
        }
        let chunk_len = conn.buf.len() - conn.start;
        let mut used = chunk_len;
        for (offset, byte) in conn.buf[conn.start..].iter().copied().enumerate() {
            let mut emit: [u8; 3] = [0; 3];
            let mut emitted = 0;
            let mut push = |bytes: &[u8]| {
                emit[emitted..emitted + bytes.len()].copy_from_slice(bytes);
                emitted += bytes.len();
            };
            let mut done = false;
            state = match (state, byte) {
                (Scan::Normal, b'\r') => {
                    push(b"\r");
                    Scan::Cr
                }
                (Scan::Normal, other) => {
                    push(&[other]);
                    Scan::Normal
                }
                (Scan::Cr, b'\n') => {
                    push(b"\n");
                    Scan::LineStart
                }
                (Scan::Cr, b'\r') => {
                    push(b"\r");
                    Scan::Cr
                }
                (Scan::Cr, other) => {
                    push(&[other]);
                    Scan::Normal
                }
                (Scan::LineStart, b'.') => Scan::Stuffed,
                (Scan::LineStart, b'\r') => {
                    push(b"\r");
                    Scan::Cr
                }
                (Scan::LineStart, other) => {
                    push(&[other]);
                    Scan::Normal
                }
                (Scan::Stuffed, b'\r') => Scan::Ending,
                (Scan::Stuffed, b'.') => {
                    push(b".");
                    Scan::Normal
                }
                (Scan::Stuffed, other) => {
                    push(&[b'.', other]);
                    Scan::Normal
                }
                (Scan::Ending, b'\n') => {
                    done = true;
                    Scan::LineStart
                }
                (Scan::Ending, b'\r') => {
                    push(b".\r");
                    Scan::Cr
                }
                (Scan::Ending, other) => {
                    push(&[b'.', b'\r', other]);
                    Scan::Normal
                }
            };
            seen += emitted;
            if overflow || seen > max {
                overflow = true;
                out = Vec::new();
            } else {
                out.extend_from_slice(&emit[..emitted]);
            }
            if done {
                used = offset + 1;
                conn.start += used;
                return Ok(if overflow {
                    Data::TooBig
                } else {
                    Data::Complete(out)
                });
            }
            if seen > hard_cap {
                return Err(Stop::TooLong);
            }
        }
        conn.start += used;
    }
}

/// Commands in one session before it is closed: a client that has more to say connects again
/// (a session that never ends holds a place that others need).
const MAX_COMMANDS: u32 = 1000;

/// What a command line asks for.
#[derive(Debug, PartialEq, Eq)]
enum Command<'a> {
    Ehlo(&'a str),
    Helo(&'a str),
    Mail(&'a str),
    Rcpt(&'a str),
    Data,
    Rset,
    Noop,
    Quit,
    StartTls,
    Vrfy,
    Help,
    Auth,
    Unknown,
}

fn parse_command(line: &str) -> Command<'_> {
    let verb = line.split_ascii_whitespace().next().unwrap_or("");
    let rest = line[verb.len()..].trim();
    match verb.to_ascii_uppercase().as_str() {
        "EHLO" => Command::Ehlo(rest),
        "HELO" => Command::Helo(rest),
        "MAIL" => Command::Mail(rest),
        "RCPT" => Command::Rcpt(rest),
        "DATA" => Command::Data,
        "RSET" => Command::Rset,
        "NOOP" => Command::Noop,
        "QUIT" => Command::Quit,
        "STARTTLS" => Command::StartTls,
        "VRFY" | "EXPN" => Command::Vrfy,
        "HELP" => Command::Help,
        "AUTH" => Command::Auth,
        _ => Command::Unknown,
    }
}

/// Serves SMTP on `listener` until `shutdown`, then waits a little for sessions to end.
pub async fn serve<H: Handler>(
    listener: TcpListener,
    handler: Arc<H>,
    config: Arc<ServerConfig>,
    shutdown: Shutdown,
) {
    let slots = Arc::new(Semaphore::new(config.max_connections.max(1)));
    let data_slots = Arc::new(Semaphore::new(config.data_slots.max(1)));
    loop {
        let accepted = tokio::select! {
            () = shutdown.wait() => break,
            accepted = listener.accept() => accepted,
        };
        let (stream, addr) = match accepted {
            Ok(pair) => pair,
            Err(_) => {
                // Out of file handles, say: wait rather than spin.
                tokio::time::sleep(Duration::from_millis(100)).await;
                continue;
            }
        };
        let Ok(permit) = Arc::clone(&slots).try_acquire_owned() else {
            // Full: a short refusal, not a queue.
            let mut stream = stream;
            let _ = stream
                .write_all(b"421 4.3.2 Too many connections, try again later\r\n")
                .await;
            continue;
        };
        let (handler, config, shutdown, data_slots) = (
            Arc::clone(&handler),
            Arc::clone(&config),
            shutdown.clone(),
            Arc::clone(&data_slots),
        );
        tokio::spawn(async move {
            let _permit = permit;
            session(stream, addr, handler, config, shutdown, data_slots).await;
        });
    }
    // Let running sessions finish (they see the shutdown at their next command).
    let _ = timeout(
        Duration::from_secs(10),
        slots.acquire_many(u32::try_from(config.max_connections.max(1)).unwrap_or(u32::MAX)),
    )
    .await;
}

async fn session<H: Handler>(
    stream: TcpStream,
    addr: SocketAddr,
    handler: Arc<H>,
    config: Arc<ServerConfig>,
    shutdown: Shutdown,
    data_slots: Arc<Semaphore>,
) {
    let _ = stream.set_nodelay(true);
    let mut conn = Conn::new(Box::new(stream));
    let mut peer = Peer {
        addr,
        tls: false,
        helo: String::new(),
    };
    if let Err(reply) = handler.connect(&peer).await {
        let _ = conn.reply(&reply).await;
        return;
    }
    let _ = run_session(
        &mut conn,
        &mut peer,
        &*handler,
        &config,
        &shutdown,
        &data_slots,
    )
    .await;
    handler.disconnect(&peer);
}

async fn run_session<H: Handler>(
    conn: &mut Conn,
    peer: &mut Peer,
    handler: &H,
    config: &ServerConfig,
    shutdown: &Shutdown,
    data_slots: &Arc<Semaphore>,
) -> Result<(), Stop> {
    conn.reply(&Reply::new(220, format!("{} ESMTP ready", config.hostname)))
        .await?;
    let mut greeted = false;
    let mut tx: Option<Transaction> = None;
    let mut errors = 0u32;
    let mut commands = 0u32;
    loop {
        let line = tokio::select! {
            () = shutdown.wait() => {
                conn.reply(&Reply::new(421, "4.3.2 Service shutting down")).await?;
                return Err(Stop::Shutdown);
            }
            line = conn.read_line(config.idle_timeout, 4096) => line,
        };
        let line = match line {
            Ok(line) => line,
            Err(Stop::TooLong) => {
                conn.reply(&Reply::new(500, "5.5.2 Line too long")).await?;
                return Err(Stop::TooLong);
            }
            Err(Stop::Timeout) => {
                let _ = conn.reply(&Reply::new(421, "4.4.2 Timeout, closing")).await;
                return Err(Stop::Timeout);
            }
            Err(other) => return Err(other),
        };
        commands += 1;
        if commands > MAX_COMMANDS {
            conn.reply(&Reply::new(421, "4.7.0 Too many commands, closing"))
                .await?;
            return Err(Stop::Closed);
        }
        if errors >= config.max_errors {
            conn.reply(&Reply::new(421, "4.7.0 Too many errors, closing"))
                .await?;
            return Err(Stop::Closed);
        }
        match parse_command(&line) {
            Command::Ehlo(name) | Command::Helo(name) => {
                let extended = matches!(parse_command(&line), Command::Ehlo(_));
                if name.is_empty() {
                    errors += 1;
                    conn.reply(&Reply::new(501, "5.5.4 A name is required"))
                        .await?;
                    continue;
                }
                peer.helo = name.chars().take(255).collect();
                greeted = true;
                tx = None;
                if extended {
                    let mut lines = vec![
                        format!("{} greets you", config.hostname),
                        format!("SIZE {}", config.max_size),
                        "8BITMIME".to_owned(),
                        "PIPELINING".to_owned(),
                        "ENHANCEDSTATUSCODES".to_owned(),
                    ];
                    if config.tls.is_some() && !peer.tls {
                        lines.push("STARTTLS".to_owned());
                    }
                    conn.reply_lines(250, &lines).await?;
                } else {
                    conn.reply(&Reply::ok(format!("{} greets you", config.hostname)))
                        .await?;
                }
            }
            Command::StartTls => {
                let Some(state) = config.tls.as_ref().filter(|_| !peer.tls) else {
                    conn.reply(&Reply::new(502, "5.5.1 STARTTLS is not available"))
                        .await?;
                    continue;
                };
                if conn.buffered() {
                    // Bytes the client sent before our answer would be read as if they came
                    // through TLS: a known attack. End the connection.
                    conn.reply(&Reply::new(554, "5.5.0 Unexpected data after STARTTLS"))
                        .await?;
                    return Err(Stop::Closed);
                }
                conn.reply(&Reply::new(220, "2.0.0 Ready to start TLS"))
                    .await?;
                let acceptor = state.acceptor();
                let old = std::mem::replace(
                    &mut conn.io,
                    Box::new(tokio::io::join(tokio::io::empty(), tokio::io::sink())),
                );
                let tls = match timeout(Duration::from_secs(30), acceptor.accept(old)).await {
                    Ok(Ok(stream)) => stream,
                    _ => return Err(Stop::Closed),
                };
                *conn = Conn::new(Box::new(tls));
                peer.tls = true;
                peer.helo.clear();
                greeted = false;
                tx = None;
            }
            Command::Mail(rest) => {
                if !greeted {
                    errors += 1;
                    conn.reply(&Reply::new(503, "5.5.1 Say EHLO first")).await?;
                    continue;
                }
                if tx.is_some() {
                    errors += 1;
                    conn.reply(&Reply::new(503, "5.5.1 A transaction is already open"))
                        .await?;
                    continue;
                }
                let Some(args) =
                    after_keyword(rest, "FROM:").and_then(|path| parse_path(path, true))
                else {
                    errors += 1;
                    conn.reply(&Reply::new(501, "5.5.4 Cannot read the sender address"))
                        .await?;
                    continue;
                };
                let size = args
                    .param("SIZE")
                    .and_then(|value| value.parse::<u64>().ok());
                if args.param("SIZE").is_some() && size.is_none() {
                    errors += 1;
                    conn.reply(&Reply::new(501, "5.5.4 Bad SIZE value")).await?;
                    continue;
                }
                if size.is_some_and(|size| size > config.max_size) {
                    conn.reply(&Reply::new(552, "5.3.4 Message size exceeds the limit"))
                        .await?;
                    continue;
                }
                match handler.mail(peer, &args.address, size).await {
                    Ok(()) => {
                        tx = Some(Transaction {
                            from: args.address,
                            rcpts: Vec::new(),
                        });
                        conn.reply(&Reply::ok("2.1.0 Sender ok")).await?;
                    }
                    Err(reply) => {
                        errors += 1;
                        let close = reply.code == 421;
                        conn.reply(&reply).await?;
                        if close {
                            return Err(Stop::Closed);
                        }
                    }
                }
            }
            Command::Rcpt(rest) => {
                let Some(open) = tx.as_mut() else {
                    errors += 1;
                    conn.reply(&Reply::new(503, "5.5.1 Need MAIL first"))
                        .await?;
                    continue;
                };
                let Some(args) =
                    after_keyword(rest, "TO:").and_then(|path| parse_path(path, false))
                else {
                    errors += 1;
                    conn.reply(&Reply::new(501, "5.5.4 Cannot read the recipient address"))
                        .await?;
                    continue;
                };
                if !open.rcpts.is_empty() {
                    conn.reply(&Reply::new(
                        452,
                        "4.5.3 One recipient per message, send the others separately",
                    ))
                    .await?;
                    continue;
                }
                match handler.rcpt(peer, open, &args.address).await {
                    Ok(()) => {
                        open.rcpts.push(args.address);
                        conn.reply(&Reply::ok("2.1.5 Recipient ok")).await?;
                    }
                    Err(reply) => {
                        errors += 1;
                        let close = reply.code == 421;
                        conn.reply(&reply).await?;
                        if close {
                            return Err(Stop::Closed);
                        }
                    }
                }
            }
            Command::Data => {
                let Some(open) = tx.take() else {
                    errors += 1;
                    conn.reply(&Reply::new(503, "5.5.1 Need MAIL first"))
                        .await?;
                    continue;
                };
                if open.rcpts.is_empty() {
                    errors += 1;
                    tx = Some(open);
                    conn.reply(&Reply::new(554, "5.5.1 No valid recipients"))
                        .await?;
                    continue;
                }
                let Ok(_slot) = Arc::clone(data_slots).try_acquire_owned() else {
                    tx = Some(open);
                    conn.reply(&Reply::new(451, "4.3.2 Busy, try again in a moment"))
                        .await?;
                    continue;
                };
                conn.reply(&Reply::new(354, "End data with <CR><LF>.<CR><LF>"))
                    .await?;
                match read_data(conn, config).await {
                    Ok(Data::Complete(body)) => {
                        let reply = handler.data(peer, open, body).await;
                        conn.reply(&reply).await?;
                    }
                    Ok(Data::TooBig) => {
                        conn.reply(&Reply::new(552, "5.3.4 Message size exceeds the limit"))
                            .await?;
                    }
                    Err(Stop::TooLong) => {
                        let _ = conn
                            .reply(&Reply::new(552, "5.3.4 Message size exceeds the limit"))
                            .await;
                        return Err(Stop::TooLong);
                    }
                    Err(other) => return Err(other),
                }
            }
            Command::Rset => {
                tx = None;
                conn.reply(&Reply::ok("2.0.0 Ok")).await?;
            }
            Command::Noop => conn.reply(&Reply::ok("2.0.0 Ok")).await?,
            Command::Quit => {
                conn.reply(&Reply::new(221, "2.0.0 Bye")).await?;
                return Ok(());
            }
            Command::Vrfy => {
                errors += 1;
                conn.reply(&Reply::new(
                    252,
                    "2.5.2 Cannot verify, but will try to deliver",
                ))
                .await?;
            }
            Command::Help => {
                conn.reply(&Reply::new(214, "2.0.0 See the operator's page"))
                    .await?
            }
            Command::Auth => {
                errors += 1;
                conn.reply(&Reply::new(502, "5.5.1 Authentication is not offered"))
                    .await?;
            }
            Command::Unknown => {
                errors += 1;
                conn.reply(&Reply::new(500, "5.5.2 Command not recognised"))
                    .await?;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::duplex;

    fn config(max_size: u64) -> ServerConfig {
        ServerConfig {
            hostname: "mx.test".into(),
            max_size,
            max_connections: 10,
            idle_timeout: Duration::from_secs(2),
            data_timeout: Duration::from_secs(5),
            tls: None,
            max_errors: 5,
            data_slots: 4,
        }
    }

    async fn read_body(input: &[u8], max: u64) -> (Result<Data, Stop>, Vec<u8>) {
        let (mut client, server) = duplex(1 << 16);
        client.write_all(input).await.unwrap();
        client.write_all(b"NEXT\r\n").await.unwrap();
        drop(client);
        let mut conn = Conn::new(Box::new(server));
        let result = read_data(&mut conn, &config(max)).await;
        let rest = conn.buf[conn.start..].to_vec();
        (result, rest)
    }

    fn complete(result: Result<Data, Stop>) -> Vec<u8> {
        match result {
            Ok(Data::Complete(body)) => body,
            Ok(Data::TooBig) => panic!("too big"),
            Err(stop) => panic!("{stop:?}"),
        }
    }

    #[tokio::test]
    async fn data_ends_at_crlf_dot_crlf_and_dots_are_unstuffed() {
        let (result, rest) =
            read_body(b"Subject: x\r\n\r\nline\r\n..dot\r\n...two\r\n.\r\n", 1000).await;
        assert_eq!(
            complete(result),
            b"Subject: x\r\n\r\nline\r\n.dot\r\n..two\r\n"
        );
        assert_eq!(rest, b"NEXT\r\n");
        // An empty message.
        let (result, _) = read_body(b".\r\n", 1000).await;
        assert_eq!(complete(result), b"");
    }

    #[tokio::test]
    async fn the_smuggling_shapes_do_not_end_the_data() {
        // LF-dot-LF, CR-dot-CR and a dot inside a line are data, not the end.
        let (result, rest) = read_body(b"a\n.\nb\r.\rc\r\nx.\r\n.\r\n", 1000).await;
        assert_eq!(complete(result), b"a\n.\nb\r.\rc\r\nx.\r\n");
        assert_eq!(rest, b"NEXT\r\n");
    }

    #[tokio::test]
    async fn a_dot_alone_split_across_reads_still_ends_it() {
        let (mut client, server) = duplex(1 << 16);
        let mut conn = Conn::new(Box::new(server));
        let writer = tokio::spawn(async move {
            for piece in [&b"hello\r"[..], b"\n", b".", b"\r", b"\n"] {
                client.write_all(piece).await.unwrap();
                client.flush().await.unwrap();
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
            client
        });
        let result = read_data(&mut conn, &config(1000)).await;
        assert_eq!(complete(result), b"hello\r\n");
        let _client = writer.await.unwrap();
    }

    #[tokio::test]
    async fn too_big_messages_are_read_to_the_end_and_flagged() {
        let mut input = vec![b'x'; 5000];
        input.extend_from_slice(b"\r\n.\r\n");
        let (result, rest) = read_body(&input, 1000).await;
        assert!(matches!(result, Ok(Data::TooBig)));
        assert_eq!(rest, b"NEXT\r\n");
    }

    #[tokio::test]
    async fn a_client_that_never_stops_is_cut_off() {
        let (mut client, server) = duplex(1 << 20);
        let mut conn = Conn::new(Box::new(server));
        let writer = tokio::spawn(async move {
            let block = vec![b'y'; 64 * 1024];
            while client.write_all(&block).await.is_ok() {}
        });
        let result = read_data(&mut conn, &config(1000)).await;
        assert!(matches!(result, Err(Stop::TooLong)));
        drop(conn);
        writer.await.unwrap();
    }

    #[tokio::test]
    async fn command_lines_are_read_with_or_without_cr_and_have_a_limit() {
        let (mut client, server) = duplex(1 << 16);
        client.write_all(b"EHLO a\r\nNOOP\nQUIT\r\n").await.unwrap();
        client.write_all(&vec![b'x'; 5000]).await.unwrap();
        let mut conn = Conn::new(Box::new(server));
        let wait = Duration::from_secs(1);
        assert_eq!(conn.read_line(wait, 4096).await.unwrap(), "EHLO a");
        assert_eq!(conn.read_line(wait, 4096).await.unwrap(), "NOOP");
        assert_eq!(conn.read_line(wait, 4096).await.unwrap(), "QUIT");
        assert_eq!(conn.read_line(wait, 4096).await, Err(Stop::TooLong));
    }

    #[tokio::test]
    async fn a_command_line_dribbled_out_slowly_is_cut_off_in_total() {
        let (mut client, server) = duplex(1 << 16);
        let mut conn = Conn::new(Box::new(server));
        // A byte every 100 ms never idles for 500 ms, but the line as a whole may not take that long.
        let writer = tokio::spawn(async move {
            for _ in 0..40 {
                if client.write_all(b"E").await.is_err() {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(100)).await;
            }
            client
        });
        let started = std::time::Instant::now();
        let result = conn.read_line(Duration::from_millis(500), 4096).await;
        assert_eq!(result, Err(Stop::Timeout));
        assert!(started.elapsed() < Duration::from_millis(1500));
        writer.abort();
    }

    #[test]
    fn commands_are_recognised_in_any_case() {
        assert_eq!(
            parse_command("ehlo client.example"),
            Command::Ehlo("client.example")
        );
        assert_eq!(
            parse_command("MAIL FROM:<a@b.co>"),
            Command::Mail("FROM:<a@b.co>")
        );
        assert_eq!(
            parse_command("Rcpt   TO:<a@b.co>"),
            Command::Rcpt("TO:<a@b.co>")
        );
        assert_eq!(parse_command("quit"), Command::Quit);
        assert_eq!(parse_command("STARTTLS"), Command::StartTls);
        assert_eq!(parse_command("FOO bar"), Command::Unknown);
        assert_eq!(parse_command(""), Command::Unknown);
    }
}
