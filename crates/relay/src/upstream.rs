//! Chaining: a connection to the destination made through another relay (the egress hop) with
//! `CONNECT`, presenting a peer secret as `Proxy-Authorization: Bearer ...`.
//!
//! This hop does not look the destination up: the egress hop does, and it judges the addresses.

use std::time::{Duration, Instant};

use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpStream,
    time::timeout,
};
use tokio_rustls::TlsConnector;

use crate::{config::UpstreamConfig, target::Target, tls, tunnel::BoxedStream};

/// Why the upstream did not give a tunnel.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UpstreamError {
    /// The upstream could not be reached, or did not answer in time.
    Unreachable,
    /// It answered something that is not HTTP.
    Protocol,
    /// It did not accept our credentials (407).
    Credentials,
    /// It refused the destination (403): its own policy said no.
    Forbidden,
    /// It is busy or limiting us (429, 503).
    Busy,
    /// Any other answer.
    Failed(u16),
}

pub struct UpstreamClient {
    config: UpstreamConfig,
    tls: Option<TlsConnector>,
    timeout: Duration,
}

impl UpstreamClient {
    pub fn new(
        config: UpstreamConfig,
        timeout: Duration,
        extra_roots: &[Vec<u8>],
    ) -> Result<Self, String> {
        let tls = config
            .tls
            .then(|| tls::client_connector(extra_roots))
            .transpose()?;
        Ok(Self {
            config,
            tls,
            timeout,
        })
    }

    /// A tunnel to `target` through the upstream.
    pub async fn connect(&self, target: &Target) -> Result<BoxedStream, UpstreamError> {
        let deadline = Instant::now() + self.timeout;
        let left = || deadline.saturating_duration_since(Instant::now());
        let tcp = timeout(
            left(),
            TcpStream::connect((self.config.host.as_str(), self.config.port)),
        )
        .await
        .map_err(|_| UpstreamError::Unreachable)?
        .map_err(|_| UpstreamError::Unreachable)?;
        let _ = tcp.set_nodelay(true);
        let mut stream: BoxedStream = match &self.tls {
            None => Box::new(tcp),
            Some(connector) => {
                let name =
                    tls::server_name(&self.config.host).map_err(|_| UpstreamError::Unreachable)?;
                let secured = timeout(left(), connector.connect(name, tcp))
                    .await
                    .map_err(|_| UpstreamError::Unreachable)?
                    .map_err(|_| UpstreamError::Unreachable)?;
                Box::new(secured)
            }
        };
        let authority = target.authority();
        let mut request = format!("CONNECT {authority} HTTP/1.1\r\nHost: {authority}\r\n");
        if let Some(token) = &self.config.token {
            request.push_str(&format!("Proxy-Authorization: Bearer {token}\r\n"));
        }
        request.push_str("\r\n");
        timeout(left(), stream.write_all(request.as_bytes()))
            .await
            .map_err(|_| UpstreamError::Unreachable)?
            .map_err(|_| UpstreamError::Unreachable)?;
        let status = timeout(left(), read_status(&mut stream))
            .await
            .map_err(|_| UpstreamError::Unreachable)??;
        match status {
            200..=299 => Ok(stream),
            407 => Err(UpstreamError::Credentials),
            403 => Err(UpstreamError::Forbidden),
            429 | 503 => Err(UpstreamError::Busy),
            other => Err(UpstreamError::Failed(other)),
        }
    }
}

/// Reads the answer's head a byte at a time (so that nothing of the tunnel behind it is taken)
/// and returns its status code.
async fn read_status(stream: &mut BoxedStream) -> Result<u16, UpstreamError> {
    let mut head = Vec::with_capacity(256);
    let mut byte = [0u8; 1];
    while !head.ends_with(b"\r\n\r\n") {
        if head.len() > 16 * 1024 {
            return Err(UpstreamError::Protocol);
        }
        match stream.read(&mut byte).await {
            Ok(1) => head.push(byte[0]),
            _ => return Err(UpstreamError::Unreachable),
        }
    }
    let line = head.split(|byte| *byte == b'\r').next().unwrap_or(&[]);
    let line = String::from_utf8_lossy(line);
    let mut parts = line.split_whitespace();
    match (
        parts.next(),
        parts.next().and_then(|code| code.parse::<u16>().ok()),
    ) {
        (Some(version), Some(code)) if version.starts_with("HTTP/1.") => Ok(code),
        _ => Err(UpstreamError::Protocol),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::target::parse_authority;
    use tokio::net::TcpListener;

    /// A fake egress relay: reads the request head, answers `reply`, then echoes.
    async fn fake(reply: &'static str) -> (std::net::SocketAddr, tokio::task::JoinHandle<String>) {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let task = tokio::spawn(async move {
            let (mut socket, _) = listener.accept().await.unwrap();
            let mut head = Vec::new();
            let mut byte = [0u8; 1];
            while !head.ends_with(b"\r\n\r\n") {
                socket.read_exact(&mut byte).await.unwrap();
                head.push(byte[0]);
            }
            socket.write_all(reply.as_bytes()).await.unwrap();
            let mut buffer = [0u8; 64];
            if let Ok(count) = socket.read(&mut buffer).await {
                let _ = socket.write_all(&buffer[..count]).await;
            }
            String::from_utf8(head).unwrap()
        });
        (address, task)
    }

    fn client(address: std::net::SocketAddr, token: Option<&str>) -> UpstreamClient {
        UpstreamClient::new(
            UpstreamConfig {
                tls: false,
                host: address.ip().to_string(),
                port: address.port(),
                token: token.map(str::to_owned),
            },
            Duration::from_secs(2),
            &[],
        )
        .unwrap()
    }

    #[tokio::test]
    async fn the_request_names_the_destination_and_carries_the_secret() {
        let (address, seen) = fake("HTTP/1.1 200 Connection Established\r\n\r\n").await;
        let target = parse_authority("Example.com:443", None).unwrap();
        let mut stream = client(address, Some("peer-secret"))
            .connect(&target)
            .await
            .unwrap();
        // What follows the answer belongs to the tunnel and is not eaten by the reader.
        stream.write_all(b"ping").await.unwrap();
        let mut echoed = [0u8; 4];
        stream.read_exact(&mut echoed).await.unwrap();
        assert_eq!(&echoed, b"ping");
        let head = seen.await.unwrap();
        assert_eq!(
            head,
            "CONNECT example.com:443 HTTP/1.1\r\nHost: example.com:443\r\nProxy-Authorization: Bearer peer-secret\r\n\r\n"
        );
    }

    #[tokio::test]
    async fn answers_other_than_success_are_told_apart() {
        for (reply, expected) in [
            (
                "HTTP/1.1 407 Proxy Authentication Required\r\n\r\n",
                UpstreamError::Credentials,
            ),
            ("HTTP/1.1 403 Forbidden\r\n\r\n", UpstreamError::Forbidden),
            (
                "HTTP/1.1 429 Too Many Requests\r\n\r\n",
                UpstreamError::Busy,
            ),
            (
                "HTTP/1.1 503 Service Unavailable\r\n\r\n",
                UpstreamError::Busy,
            ),
            (
                "HTTP/1.1 502 Bad Gateway\r\n\r\n",
                UpstreamError::Failed(502),
            ),
            ("SSH-2.0-OpenSSH_9.6\r\n\r\n", UpstreamError::Protocol),
        ] {
            let (address, _seen) = fake(reply).await;
            let target = parse_authority("example.com:443", None).unwrap();
            let result = client(address, None).connect(&target).await;
            assert_eq!(result.err(), Some(expected), "{reply}");
        }
    }

    #[tokio::test]
    async fn an_upstream_that_is_not_there_is_unreachable() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        drop(listener);
        let target = parse_authority("example.com:443", None).unwrap();
        assert_eq!(
            client(address, None).connect(&target).await.err(),
            Some(UpstreamError::Unreachable)
        );
    }
}
