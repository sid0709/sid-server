//! Reports: a row of metadata in SQLite and the minidump itself in a content-addressed file.
//!
//! ```text
//! <data dir>/crash.db                           metadata
//! <data dir>/dumps/ab/cd/abcd....<64 hex>.dmp   the dump named by its SHA-256 (identical dumps share a file)
//! <data dir>/tmp/                               copies handed to the stack-walking tool, removed at once
//! ```
//!
//! Every change goes through one closure that holds the database lock, so a file is never
//! removed while a row that needs it is being written, and the other way round.

mod files;
mod hash;
mod insert;
mod open;
mod query;
mod remove;
#[cfg(test)]
mod tests;
mod types;

use std::{
    fs,
    io::{self, Write as _},
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
    time::{Duration, SystemTime},
};

use sid_svc::{
    db::{Db, DbError},
    rusqlite::{self, Connection, OptionalExtension, params_from_iter, types::Value},
    secret::random_hex,
};

pub use files::{dump_path, write_temp_copy};
pub use hash::{hex, is_sha256_hex, new_report_id, sha256_hex};
pub use types::{Group, ListFilter, NewReport, ReportDetail, ReportSummary, SweepReport};

const MIGRATIONS: &[&str] = &["
CREATE TABLE meta (
    key   TEXT PRIMARY KEY,
    value BLOB NOT NULL
) WITHOUT ROWID;

CREATE TABLE reports (
    seq            INTEGER PRIMARY KEY AUTOINCREMENT,
    id             TEXT NOT NULL UNIQUE,
    received_at    INTEGER NOT NULL,
    key_label      TEXT NOT NULL,
    sha256         TEXT NOT NULL,
    size           INTEGER NOT NULL,
    product        TEXT NOT NULL,
    version        TEXT NOT NULL,
    platform       TEXT NOT NULL,
    process_type   TEXT NOT NULL,
    channel        TEXT NOT NULL,
    client_hash    TEXT NOT NULL,
    signature      TEXT NOT NULL,
    signature_text TEXT NOT NULL,
    annotations    TEXT NOT NULL
);
CREATE INDEX reports_by_time ON reports (received_at);
CREATE INDEX reports_by_signature ON reports (signature, received_at);
CREATE INDEX reports_by_sha ON reports (sha256);
"];

/// What a report costs the storage cap besides its dump and its text: the row, its index
/// entries and the bookkeeping around them.
pub const ROW_OVERHEAD: u64 = 512;
/// The cost of a stored row in bytes, as SQL: the fixed charge plus every text column.
const ROW_CHARGE_SQL: &str = "(512 + LENGTH(CAST(annotations AS BLOB)) + LENGTH(CAST(signature_text AS BLOB)) \
    + LENGTH(CAST(product AS BLOB)) + LENGTH(CAST(version AS BLOB)) + LENGTH(CAST(platform AS BLOB)) \
    + LENGTH(CAST(process_type AS BLOB)) + LENGTH(CAST(channel AS BLOB)) + LENGTH(CAST(key_label AS BLOB)))";
/// Rows removed per step of the retention sweep (the database lock is let go between steps).
const SWEEP_BATCH: usize = 500;
/// Files looked at per step when searching for dump files no row names.
const ORPHAN_BATCH: usize = 200;
/// The pause between two steps, in which uploads and admin requests get the lock.
const BATCH_PAUSE: Duration = Duration::from_millis(5);

/// A leftover temporary file older than this is removed by the sweep.
const STALE_TEMP: Duration = Duration::from_secs(600);

#[derive(Debug, thiserror::Error)]
pub enum StoreError {
    #[error(transparent)]
    Db(#[from] DbError),
    #[error("database error: {0}")]
    Sqlite(#[from] rusqlite::Error),
    #[error("file error: {0}")]
    Io(#[from] io::Error),
}

#[derive(Clone)]
pub struct Store {
    /// Every change goes through this one connection.
    db: Db,
    /// Reads for the admin (lists, groups, details), on a connection of their own: the database
    /// is in WAL mode, so they never wait for an upload and an upload never waits for them.
    reader: Db,
    dumps: Arc<PathBuf>,
    tmp: Arc<PathBuf>,
    /// Bytes charged to the storage cap: each distinct dump once, and every row's
    /// [`NewReport::row_bytes`].
    stored: Arc<AtomicU64>,
    rows: Arc<AtomicU64>,
    salt: Arc<[u8; 32]>,
}
