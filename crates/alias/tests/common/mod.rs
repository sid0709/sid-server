//! A running alias service on ephemeral ports, with a recording outbound relay and small HTTP
//! and SMTP clients to talk to it.

#![allow(dead_code)]

use std::{net::SocketAddr, sync::Arc, time::Duration};

use base64::{Engine as _, engine::general_purpose::STANDARD};
use sid_alias::{AppState, Config, outbound::Capture};
use sid_svc::{config::Env, shutdown::Shutdown};
use sid_token::{Claims, Signer, scope};
use tokio::{
    io::{AsyncBufReadExt as _, AsyncReadExt as _, AsyncWriteExt as _, BufReader},
    net::{TcpListener, TcpStream},
};

pub const DOMAIN: &str = "alias.test";
pub const ADMIN: &str = "admin-token-for-tests-0123456789";

pub struct Harness {
    pub http: SocketAddr,
    pub smtp: SocketAddr,
    pub state: AppState,
    pub capture: Arc<Capture>,
    pub signer: Signer,
    pub shutdown: Shutdown,
    pub dir: tempfile::TempDir,
    pub server: tokio::task::JoinHandle<Result<(), String>>,
}

impl Harness {
    pub async fn start() -> Self {
        Self::start_with(&[]).await
    }

    pub async fn start_with(extra: &[(&str, &str)]) -> Self {
        let http = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let smtp = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let (http_addr, smtp_addr) = (http.local_addr().unwrap(), smtp.local_addr().unwrap());
        let dir = tempfile::tempdir().unwrap();
        let signer = Signer::from_seed([5; 32]);
        let mut pairs: Vec<(String, String)> = vec![
            ("SID_ALIAS_DOMAIN".into(), DOMAIN.into()),
            ("SID_ALIAS_PUBLIC_URL".into(), format!("http://{http_addr}")),
            ("SID_ALIAS_KEY".into(), STANDARD.encode([7u8; 32])),
            (
                "SID_TOKEN_PUBLIC_KEY".into(),
                STANDARD.encode(signer.public_key()),
            ),
            ("SID_ALIAS_OUT_HOST".into(), "unused.invalid".into()),
            (
                "SID_ALIAS_DATA_DIR".into(),
                dir.path().to_str().unwrap().into(),
            ),
            ("SID_ALIAS_ADMIN_TOKEN".into(), ADMIN.into()),
            (
                "SID_ALIAS_OPERATOR_EMAIL".into(),
                "ops@operator.example".into(),
            ),
            ("SID_ALIAS_IDLE_TIMEOUT".into(), "5s".into()),
            ("SID_ALIAS_RATE_CONNECT".into(), "1000".into()),
        ];
        for (key, value) in extra {
            pairs.retain(|(name, _)| name != key);
            pairs.push(((*key).into(), (*value).into()));
        }
        let config = Config::from_env(&Env::from_pairs(pairs).unwrap()).unwrap();
        let capture = Arc::new(Capture::default());
        let state = sid_alias::build_state(config, capture.clone()).unwrap();
        let shutdown = Shutdown::new();
        let server = tokio::spawn(sid_alias::serve(
            state.clone(),
            http,
            smtp,
            shutdown.clone(),
        ));
        Self {
            http: http_addr,
            smtp: smtp_addr,
            state,
            capture,
            signer,
            shutdown,
            dir,
            server,
        }
    }

    /// An access token for `account` with the alias scope.
    pub fn token(&self, account: &str) -> String {
        self.token_with(account, &[scope::ALIAS])
    }

    pub fn token_with(&self, account: &str, scopes: &[&str]) -> String {
        let now = sid_svc::time::unix_now();
        self.signer.sign(&Claims {
            sub: account.into(),
            dev: "dev_1".into(),
            scp: scopes.iter().map(|scope| (*scope).to_owned()).collect(),
            iat: now,
            exp: now + 900,
        })
    }

    pub async fn api(
        &self,
        method: &str,
        path: &str,
        token: Option<&str>,
        body: Option<serde_json::Value>,
    ) -> Http {
        http(
            self.http,
            method,
            path,
            token.map(|token| format!("Bearer {token}")),
            body.map(|body| ("application/json", body.to_string())),
        )
        .await
    }

    /// Sets and confirms a real address for `account` through the API and the link.
    pub async fn verify(&self, account: &str, email: &str) {
        let token = self.token(account);
        let before = self.capture.sent().len();
        let put = self
            .api(
                "PUT",
                "/v1/address",
                Some(&token),
                Some(serde_json::json!({"email": email})),
            )
            .await;
        assert_eq!(put.status, 202, "{}", put.body);
        let sent = self.capture.sent();
        assert_eq!(sent.len(), before + 1);
        assert_eq!(sent[before].to, email);
        // The message is quoted-printable: read it the way a mail program does.
        let parsed = mail_parser::MessageParser::default()
            .parse(&sent[before].raw)
            .expect("a readable confirmation message");
        let message = parsed.body_text(0).expect("a text body").into_owned();
        let link = message
            .split_whitespace()
            .find(|word| word.contains("/confirm?token="))
            .expect("a link in the confirmation message")
            .to_owned();
        let path = link
            .split_once(&self.http.to_string())
            .unwrap()
            .1
            .to_owned();
        let page = http(self.http, "GET", &path, None, None).await;
        assert_eq!(page.status, 200);
        assert!(page.body.contains("<form"), "{}", page.body);
        let value = path.split_once("token=").unwrap().1;
        let done = http(
            self.http,
            "POST",
            "/confirm",
            None,
            Some((
                "application/x-www-form-urlencoded",
                format!("token={value}"),
            )),
        )
        .await;
        assert_eq!(done.status, 200, "{}", done.body);
    }

    /// Makes an alias for `account` and returns its address.
    pub async fn alias(&self, account: &str, label: &str) -> serde_json::Value {
        let token = self.token(account);
        let created = self
            .api(
                "POST",
                "/v1/aliases",
                Some(&token),
                Some(serde_json::json!({"label": label})),
            )
            .await;
        assert_eq!(created.status, 201, "{}", created.body);
        created.json()
    }

    pub async fn smtp(&self) -> Smtp {
        Smtp::connect(self.smtp).await
    }

    pub async fn stop(self) {
        self.shutdown.trigger();
        let _ = tokio::time::timeout(Duration::from_secs(15), self.server).await;
    }
}

pub struct Http {
    pub status: u16,
    pub headers: Vec<(String, String)>,
    pub body: String,
}

impl Http {
    pub fn json(&self) -> serde_json::Value {
        serde_json::from_str(&self.body).unwrap_or_else(|_| panic!("not JSON: {}", self.body))
    }

    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(key, _)| key.eq_ignore_ascii_case(name))
            .map(|(_, value)| value.as_str())
    }
}

/// One HTTP/1.1 request on its own connection.
pub async fn http(
    addr: SocketAddr,
    method: &str,
    path: &str,
    authorization: Option<String>,
    body: Option<(&str, String)>,
) -> Http {
    let mut stream = TcpStream::connect(addr).await.unwrap();
    let mut request = format!("{method} {path} HTTP/1.1\r\nHost: {addr}\r\nConnection: close\r\n");
    if let Some(authorization) = authorization {
        request.push_str(&format!("Authorization: {authorization}\r\n"));
    }
    match &body {
        Some((content_type, body)) => request.push_str(&format!(
            "Content-Type: {content_type}\r\nContent-Length: {}\r\n\r\n{body}",
            body.len()
        )),
        None => request.push_str("\r\n"),
    }
    stream.write_all(request.as_bytes()).await.unwrap();
    let mut raw = Vec::new();
    stream.read_to_end(&mut raw).await.unwrap();
    let text = String::from_utf8_lossy(&raw).into_owned();
    let (head, body) = text.split_once("\r\n\r\n").unwrap_or((&text, ""));
    let mut lines = head.lines();
    let status = lines
        .next()
        .and_then(|line| line.split_whitespace().nth(1))
        .and_then(|code| code.parse().ok())
        .unwrap();
    let headers = lines
        .filter_map(|line| line.split_once(':'))
        .map(|(key, value)| (key.trim().to_owned(), value.trim().to_owned()))
        .collect();
    Http {
        status,
        headers,
        body: body.to_owned(),
    }
}

/// A line-by-line SMTP client.
pub struct Smtp {
    pub stream: BufReader<TcpStream>,
    pub greeting: (u16, String),
}

impl Smtp {
    pub async fn connect(addr: SocketAddr) -> Self {
        let stream = TcpStream::connect(addr).await.unwrap();
        let mut client = Self {
            stream: BufReader::new(stream),
            greeting: (0, String::new()),
        };
        client.greeting = client.read_reply().await;
        client
    }

    pub async fn read_reply(&mut self) -> (u16, String) {
        let mut text = String::new();
        loop {
            let mut line = String::new();
            let read =
                tokio::time::timeout(Duration::from_secs(10), self.stream.read_line(&mut line))
                    .await
                    .expect("a reply in time")
                    .unwrap();
            if read == 0 {
                return (0, text);
            }
            text.push_str(&line);
            let code: u16 = line[..3].parse().unwrap();
            if line.as_bytes().get(3) != Some(&b'-') {
                return (code, text);
            }
        }
    }

    pub async fn send_raw(&mut self, bytes: &[u8]) {
        self.stream.get_mut().write_all(bytes).await.unwrap();
    }

    pub async fn cmd(&mut self, line: &str) -> (u16, String) {
        self.send_raw(format!("{line}\r\n").as_bytes()).await;
        self.read_reply().await
    }

    pub async fn ehlo(&mut self) -> (u16, String) {
        self.cmd("EHLO client.sender.example").await
    }

    /// The message body (CRLF line breaks) with dot-stuffing and the terminator.
    pub async fn data(&mut self, body: &str) -> (u16, String) {
        let (code, text) = self.cmd("DATA").await;
        assert_eq!(code, 354, "{text}");
        let mut stuffed = String::new();
        let body = body.strip_suffix("\r\n").unwrap_or(body);
        for line in body.split("\r\n") {
            if line.starts_with('.') {
                stuffed.push('.');
            }
            stuffed.push_str(line);
            stuffed.push_str("\r\n");
        }
        self.send_raw(stuffed.as_bytes()).await;
        self.send_raw(b".\r\n").await;
        self.read_reply().await
    }

    /// A whole transaction on a fresh connection state: returns the reply that ended it.
    pub async fn deliver(&mut self, from: &str, to: &str, body: &str) -> (u16, String) {
        let (code, text) = self.cmd(&format!("MAIL FROM:<{from}>")).await;
        if code != 250 {
            return (code, text);
        }
        let (code, text) = self.cmd(&format!("RCPT TO:<{to}>")).await;
        if code != 250 {
            let _ = self.cmd("RSET").await;
            return (code, text);
        }
        self.data(body).await
    }
}

/// A plain test message.
pub fn message(from: &str, to: &str, subject: &str, body: &str) -> String {
    format!(
        "From: Ann Sender <{from}>\r\nTo: {to}\r\nSubject: {subject}\r\nDate: Sun, 06 Dec 2026 10:00:00 +0000\r\nMessage-ID: <orig-1@sender.example>\r\n\r\n{body}\r\n"
    )
}
