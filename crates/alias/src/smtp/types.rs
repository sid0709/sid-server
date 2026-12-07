//! What a server and its handler share: the reply, the peer, the transaction and the handler.

use super::*;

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
