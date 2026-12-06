//! What the integration tests share: a relay started in-process on ephemeral ports, small test
//! servers, and clients that speak the bytes by hand.
#![allow(dead_code)]

use std::{
    net::SocketAddr,
    path::PathBuf,
    sync::{
        Arc, Mutex,
        atomic::{AtomicUsize, Ordering},
    },
    time::Duration,
};

use base64::{Engine as _, engine::general_purpose::STANDARD};
use sid_relay::{Config, Relay};
use sid_svc::{http::TokenAuth, shutdown::Shutdown, time::unix_now};
use sid_token::{Claims, Signer, Verifier, scope};
use tokio::{
    io::{AsyncRead, AsyncReadExt, AsyncWriteExt},
    net::{TcpListener, TcpStream},
};

pub fn signer() -> Signer {
    Signer::from_seed([42; 32])
}

/// A token for `sub` that is valid for `lifetime` seconds (negative: already expired).
pub fn token(signer: &Signer, sub: &str, scopes: &[&str], lifetime: i64) -> String {
    let now = unix_now();
    let exp = if lifetime >= 0 {
        now + lifetime as u64
    } else {
        now - lifetime.unsigned_abs()
    };
    signer.sign(&Claims {
        sub: sub.into(),
        dev: "device".into(),
        scp: scopes.iter().map(|scope| (*scope).to_owned()).collect(),
        iat: now - 100,
        exp,
    })
}

pub fn relay_token(signer: &Signer, sub: &str) -> String {
    token(signer, sub, &[scope::RELAY], 900)
}

pub fn bearer(token: &str) -> String {
    format!("Bearer {token}")
}

pub fn basic(user: &str, password: &str) -> String {
    format!("Basic {}", STANDARD.encode(format!("{user}:{password}")))
}

static COUNTER: AtomicUsize = AtomicUsize::new(0);

/// A fresh directory for one test.
pub fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "sid-relay-it-{}-{}-{name}",
        std::process::id(),
        COUNTER.fetch_add(1, Ordering::Relaxed)
    ));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// A configuration for tests: ephemeral ports, short clocks, no bandwidth or daily limit, the
/// real protections on (a test that needs loopback destinations sets `allow_private_destinations`).
pub fn config(signer: &Signer, name: &str) -> Config {
    let mut config = Config::new(TokenAuth::new(
        Verifier::from_public_key(signer.public_key()).unwrap(),
        scope::RELAY,
    ));
    config.bind = "127.0.0.1:0".parse().unwrap();
    config.http_bind = "127.0.0.1:0".parse().unwrap();
    config.abuse_log = temp_dir(name).join("abuse.jsonl");
    config.drain = Duration::from_millis(300);
    config.header_timeout = Duration::from_secs(2);
    config.connect_timeout = Duration::from_secs(2);
    config.idle_timeout = Duration::from_secs(20);
    config.rate_bps_per_account = 0;
    config.daily_bytes_per_account = 0;
    config.denylist_reload = Duration::from_millis(100);
    config
}

/// A config that may connect to loopback test servers on `ports`.
pub fn lax_config(signer: &Signer, name: &str, ports: &[u16]) -> Config {
    let mut config = config(signer, name);
    config.allow_private_destinations = true;
    config.allowed_ports = ports.to_vec();
    config
}

pub struct Running {
    pub relay: Relay,
    pub shutdown: Shutdown,
}

pub async fn start(config: Config) -> Running {
    let shutdown = Shutdown::new();
    let relay = Relay::start(config, shutdown.clone()).await.unwrap();
    Running { relay, shutdown }
}

impl Running {
    pub fn proxy(&self) -> SocketAddr {
        self.relay.proxy_addr
    }

    pub fn ops(&self) -> SocketAddr {
        self.relay.http_addr
    }

    /// Stops the relay and waits for it (tunnels get the short drain of the test config).
    pub async fn stop(self) {
        self.shutdown.trigger();
        tokio::time::timeout(Duration::from_secs(10), self.relay.finished())
            .await
            .expect("the relay stops within the drain time");
    }
}

/// A TCP server that sends back what it gets.
pub async fn echo_server() -> SocketAddr {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    tokio::spawn(async move {
        loop {
            let Ok((socket, _)) = listener.accept().await else {
                return;
            };
            tokio::spawn(async move {
                let (mut read, mut write) = socket.into_split();
                let _ = tokio::io::copy(&mut read, &mut write).await;
            });
        }
    });
    address
}

/// An HTTP server that records the requests it gets (head and body) and answers with the length
/// of the body.
pub struct Origin {
    pub addr: SocketAddr,
    pub seen: Arc<Mutex<Vec<String>>>,
}

pub async fn http_origin() -> Origin {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let seen = Arc::new(Mutex::new(Vec::new()));
    let log = Arc::clone(&seen);
    tokio::spawn(async move {
        loop {
            let Ok((mut socket, _)) = listener.accept().await else {
                return;
            };
            let log = Arc::clone(&log);
            tokio::spawn(async move {
                let head = read_head(&mut socket).await;
                let length = head
                    .lines()
                    .find_map(|line| {
                        let (name, value) = line.split_once(':')?;
                        name.eq_ignore_ascii_case("content-length")
                            .then(|| value.trim().parse::<usize>().ok())?
                    })
                    .unwrap_or(0);
                let mut body = vec![0u8; length];
                socket.read_exact(&mut body).await.unwrap();
                log.lock()
                    .unwrap()
                    .push(format!("{head}{}", String::from_utf8_lossy(&body)));
                let reply = format!("origin got {length} bytes");
                let response = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: text/plain\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{reply}",
                    reply.len()
                );
                let _ = socket.write_all(response.as_bytes()).await;
            });
        }
    });
    Origin { addr, seen }
}

/// Reads up to and including the blank line, a byte at a time.
pub async fn read_head<R: AsyncRead + Unpin>(stream: &mut R) -> String {
    let mut head = Vec::new();
    let mut byte = [0u8; 1];
    while !head.ends_with(b"\r\n\r\n") {
        let count = stream.read(&mut byte).await.unwrap();
        assert_eq!(
            count,
            1,
            "the connection ended inside a head: {:?}",
            String::from_utf8_lossy(&head)
        );
        head.push(byte[0]);
        assert!(head.len() < 64 * 1024);
    }
    String::from_utf8(head).unwrap()
}

pub fn status_of(head: &str) -> u16 {
    head.split_whitespace().nth(1).unwrap().parse().unwrap()
}

pub fn header_of<'a>(head: &'a str, name: &str) -> Option<&'a str> {
    head.lines().skip(1).find_map(|line| {
        let (have, value) = line.split_once(':')?;
        have.eq_ignore_ascii_case(name).then(|| value.trim())
    })
}

/// All values of a header.
pub fn headers_of<'a>(head: &'a str, name: &str) -> Vec<&'a str> {
    head.lines()
        .skip(1)
        .filter_map(|line| {
            let (have, value) = line.split_once(':')?;
            have.eq_ignore_ascii_case(name).then(|| value.trim())
        })
        .collect()
}

/// Sends `CONNECT authority` and returns the answer's head and the stream.
pub async fn connect_via(
    proxy: SocketAddr,
    authority: &str,
    authorization: Option<&str>,
) -> (String, TcpStream) {
    let mut stream = TcpStream::connect(proxy).await.unwrap();
    let mut request = format!("CONNECT {authority} HTTP/1.1\r\nHost: {authority}\r\n");
    if let Some(value) = authorization {
        request.push_str(&format!("Proxy-Authorization: {value}\r\n"));
    }
    request.push_str("\r\n");
    stream.write_all(request.as_bytes()).await.unwrap();
    let head = read_head(&mut stream).await;
    (head, stream)
}

/// Sends the bytes as they are and reads the answer to the end of the connection.
pub async fn raw_exchange(proxy: SocketAddr, request: &[u8]) -> Vec<u8> {
    let mut stream = TcpStream::connect(proxy).await.unwrap();
    stream.write_all(request).await.unwrap();
    let mut answer = Vec::new();
    tokio::time::timeout(Duration::from_secs(5), stream.read_to_end(&mut answer))
        .await
        .expect("the relay closes the connection")
        .ok();
    answer
}

/// An answer split into head and body.
pub struct Reply {
    pub status: u16,
    pub head: String,
    pub body: String,
}

pub fn split_reply(answer: &[u8]) -> Reply {
    let text = String::from_utf8_lossy(answer).into_owned();
    let (head, body) = text.split_once("\r\n\r\n").unwrap_or((&text, ""));
    Reply {
        status: status_of(head),
        head: format!("{head}\r\n\r\n"),
        body: body.to_owned(),
    }
}

/// A request to the operator's HTTP server.
pub async fn ops_request(
    ops: SocketAddr,
    method: &str,
    path: &str,
    headers: &[(&str, &str)],
    body: &[u8],
) -> Reply {
    let mut request = format!("{method} {path} HTTP/1.1\r\nHost: relay\r\nConnection: close\r\n");
    for (name, value) in headers {
        request.push_str(&format!("{name}: {value}\r\n"));
    }
    request.push_str(&format!("Content-Length: {}\r\n\r\n", body.len()));
    let mut bytes = request.into_bytes();
    bytes.extend_from_slice(body);
    split_reply(&raw_exchange(ops, &bytes).await)
}

/// Waits (up to a few seconds) until `check` is true.
pub async fn eventually(mut check: impl FnMut() -> bool) {
    for _ in 0..100 {
        if check() {
            return;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    panic!("the condition did not become true in time");
}
