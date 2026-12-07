//! The whole service, in process, on an ephemeral port with a temporary data directory: what
//! Crashpad's upload does, what the admin sees, and every refusal.

mod common;

use std::{path::Path, time::Duration};

use base64::{Engine as _, engine::general_purpose::STANDARD};
use common::*;
use helpers::*;
use sha2::{Digest as _, Sha256};
use tokio::{io::AsyncWriteExt, net::TcpStream};

#[path = "ingest/admin.rs"]
mod admin;
#[path = "ingest/annotations.rs"]
mod annotations;
#[path = "ingest/clients.rs"]
mod clients;
#[path = "ingest/connections.rs"]
mod connections;
#[path = "ingest/helpers.rs"]
mod helpers;
#[path = "ingest/keys_and_refusals.rs"]
mod keys_and_refusals;
#[path = "ingest/slow_uploads.rs"]
mod slow_uploads;
#[path = "ingest/storage.rs"]
mod storage;
#[path = "ingest/uploads.rs"]
mod uploads;
