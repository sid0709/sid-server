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

mod command;
mod conn;
mod data;
mod server;
mod session;
mod types;

#[cfg(test)]
mod tests;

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

pub use server::serve;
pub use types::{Handler, Io, Peer, Reply, ServerConfig, Transaction};
