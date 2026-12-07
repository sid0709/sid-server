//! Shared by the integration tests: a started service, a tiny HTTP client over a raw socket, a
//! multipart body builder and a builder of small but real minidumps.
#![allow(dead_code)]

use std::{net::SocketAddr, time::Duration};

use minidump::format as md;
use scroll::{LE, Pwrite, ctx::SizeWith};
use sid_crash::{Config, IngestKey};
use sid_svc::shutdown::Shutdown;
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{TcpListener, TcpStream},
    task::JoinHandle,
};

mod app;
mod dumps;
mod http;
mod multipart;

#[allow(unused_imports)]
pub use app::*;
pub use dumps::*;
pub use http::*;
#[allow(unused_imports)]
pub use multipart::*;

pub const KEY: &str = "sidmac-0123456789abcdef";
pub const WINDOWS_KEY: &str = "sidwin-fedcba9876543210";
pub const ADMIN: &str = "test-admin-token-0123456789";
pub const BOUNDARY: &str = "---MultipartBoundary-00112233445566778899aabbccddeeff---";
