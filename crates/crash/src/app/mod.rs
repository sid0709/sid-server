//! The service: shared state, the upload handler, the router and the background upkeep.

mod errors;
mod serve;
mod state;
mod submit;
#[cfg(test)]
mod tests;
mod values;

pub use serve::{router, run};
pub use state::{AppState, RunError, Stats};

use std::{
    collections::{BTreeMap, HashMap},
    io,
    net::SocketAddr,
    sync::{
        Arc, Mutex,
        atomic::{AtomicU64, Ordering},
    },
    time::Duration,
};

use axum::{
    Router,
    body::{Body, Bytes},
    extract::{ConnectInfo, State},
    http::{
        HeaderMap, StatusCode, Uri,
        header::{CONTENT_LENGTH, CONTENT_TYPE, WWW_AUTHENTICATE},
    },
    response::{IntoResponse, Response},
    routing::{get, post},
};
use sid_svc::{
    http::ApiError,
    ip::{AddressKeys, client_ip},
    ratelimit::RateLimiter,
    rusqlite,
    secret::ct_eq,
    shutdown::Shutdown,
    time::unix_now,
};
use tokio::{net::TcpListener, sync::Semaphore};

use crate::{
    admin,
    config::Config,
    ingest::{self, BodyLimits, IngestError, Upload},
    signature,
    store::{NewReport, Store, StoreError, new_report_id, sha256_hex},
};

/// The longest value kept in a column of the reports table.
const COLUMN_MAX: usize = 128;
/// The annotations of one report take at most this much JSON, measured as stored.
pub const ANNOTATIONS_MAX: usize = 16 * 1024;
/// How often the limiters are swept and how often the retention sweep runs.
/// A refused upload's body is read and dropped for at most this long (idle, in all).
const DRAIN_IDLE: Duration = Duration::from_secs(5);
const DRAIN_TOTAL: Duration = Duration::from_secs(60);
const UPKEEP_EVERY: Duration = Duration::from_secs(600);
const RETENTION_EVERY: Duration = Duration::from_secs(3600);
