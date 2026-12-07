//! Opening the store, its counters and the per-install client hash.

use std::{
    io,
    path::Path,
    sync::{Arc, atomic::AtomicU64},
};

use sha2::{Digest, Sha256};
use sid_svc::{
    db::{Db, Options},
    rusqlite::{self, Connection, OptionalExtension},
    secret::random_bytes,
};

use std::sync::atomic::Ordering;

use super::{MIGRATIONS, ROW_CHARGE_SQL, Store, StoreError, files::create_private_dir, hash::hex};

impl Store {

    /// Opens (creating what is missing) the database and directories under `data_dir`.
    pub fn open(data_dir: &Path) -> Result<Self, StoreError> {
        let dumps = data_dir.join("dumps");
        let tmp = data_dir.join("tmp");
        for dir in [data_dir, dumps.as_path(), tmp.as_path()] {
            create_private_dir(dir)?;
        }
        let path = data_dir.join("crash.db");
        let db = Db::open(&path, Options::default(), MIGRATIONS)?;
        let reader = Db::open(
            &path,
            Options {
                secure_delete: false,
            },
            MIGRATIONS,
        )?;
        // The write-ahead log is kept short: checkpointed after about 1 MiB and cut back to that
        // size, so that it never adds more than a megabyte to what the files on disk weigh.
        for connection in [&db, &reader] {
            connection.run_blocking(|conn| -> rusqlite::Result<()> {
                conn.pragma_update(None, "journal_size_limit", 1_048_576)?;
                conn.pragma_update(None, "wal_autocheckpoint", 256)
            })?;
        }
        let salt = db.run_blocking(load_or_create_salt)?;
        let (stored, rows) = db.run_blocking(|conn| (stored_bytes(conn), row_count(conn)));
        Ok(Self {
            db,
            reader,
            dumps: Arc::new(dumps),
            tmp: Arc::new(tmp),
            stored: Arc::new(AtomicU64::new(stored)),
            rows: Arc::new(AtomicU64::new(rows)),
            salt: Arc::new(salt),
        })
    }

    /// Where the stack-walking tool's temporary copies go.
    pub fn tmp_dir(&self) -> &Path {
        &self.tmp
    }

    /// Bytes charged to the storage cap: the dumps on disk (each distinct dump once), and for
    /// every report its annotations, its other text and [`ROW_OVERHEAD`].
    pub fn stored_bytes(&self) -> u64 {
        self.stored.load(Ordering::Relaxed)
    }

    /// How many reports there are.
    pub fn report_count(&self) -> u64 {
        self.rows.load(Ordering::Relaxed)
    }

    /// `first 16 hex of SHA-256(salt || guid)`: the same install gives the same value, and
    /// nothing but this server's own salt links it to the install's real id.
    pub fn client_hash(&self, guid: &str) -> String {
        let mut hasher = Sha256::new();
        hasher.update(self.salt.as_slice());
        hasher.update(guid.as_bytes());
        hex(&hasher.finalize())[..16].to_owned()
    }

}

fn load_or_create_salt(conn: &mut Connection) -> Result<[u8; 32], StoreError> {
    let read = |conn: &Connection| -> rusqlite::Result<Option<Vec<u8>>> {
        conn.query_row("SELECT value FROM meta WHERE key = 'salt'", [], |row| {
            row.get(0)
        })
        .optional()
    };
    if read(conn)?.is_none() {
        conn.execute(
            "INSERT OR IGNORE INTO meta (key, value) VALUES ('salt', ?1)",
            [random_bytes::<32>().to_vec()],
        )?;
    }
    let bytes = read(conn)?.unwrap_or_default();
    bytes.try_into().map_err(|_| {
        StoreError::Io(io::Error::new(
            io::ErrorKind::InvalidData,
            "the stored salt has the wrong length",
        ))
    })
}

/// What the storage cap counts, from the table: each distinct dump once, and every row's cost.
pub(super) fn stored_bytes(conn: &Connection) -> u64 {
    let sum = |sql: &str| {
        conn.query_row(sql, [], |row| row.get::<_, i64>(0))
            .map_or(0, |total| u64::try_from(total).unwrap_or(0))
    };
    sum("SELECT COALESCE(SUM(size), 0) FROM (SELECT DISTINCT sha256, size FROM reports)")
        + sum(&format!(
            "SELECT COALESCE(SUM({ROW_CHARGE_SQL}), 0) FROM reports"
        ))
}

pub(super) fn row_count(conn: &Connection) -> u64 {
    conn.query_row("SELECT COUNT(*) FROM reports", [], |row| {
        row.get::<_, i64>(0)
    })
    .map_or(0, |total| u64::try_from(total).unwrap_or(0))
}
