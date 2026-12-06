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

use axum::body::Bytes;
use serde::Serialize;
use sha2::{Digest, Sha256};
use sid_svc::{
    db::{Db, DbError, Options},
    rusqlite::{self, Connection, OptionalExtension, params, params_from_iter, types::Value},
    secret::{random_bytes, random_hex},
};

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

/// What the handler hands over for a new report.
#[derive(Clone, Debug)]
pub struct NewReport {
    pub id: String,
    pub received_at: i64,
    pub key_label: String,
    pub sha256: String,
    pub size: u64,
    pub product: String,
    pub version: String,
    pub platform: String,
    pub process_type: String,
    pub channel: String,
    pub client_hash: String,
    pub signature: String,
    pub signature_text: String,
    /// A JSON object.
    pub annotations: String,
}

impl NewReport {
    /// What the row costs the storage cap, without the dump: [`ROW_OVERHEAD`] and the bytes of
    /// every text it holds (the annotations above all).
    pub fn row_bytes(&self) -> u64 {
        [
            &self.annotations,
            &self.signature_text,
            &self.product,
            &self.version,
            &self.platform,
            &self.process_type,
            &self.channel,
            &self.key_label,
        ]
        .iter()
        .map(|text| text.len() as u64)
        .sum::<u64>()
            + ROW_OVERHEAD
    }

    /// What this report adds to the storage cap, counting its dump as new.
    pub fn charge(&self) -> u64 {
        self.size + self.row_bytes()
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct ReportSummary {
    /// Grows with every report: the cursor of `before`.
    pub seq: i64,
    pub id: String,
    pub received_at: i64,
    pub key_label: String,
    pub product: String,
    pub version: String,
    pub platform: String,
    pub process_type: String,
    pub channel: String,
    pub signature: String,
    pub signature_text: String,
    pub size: u64,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct ReportDetail {
    #[serde(flatten)]
    pub summary: ReportSummary,
    pub sha256: String,
    pub client_hash: String,
    pub annotations: serde_json::Value,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Group {
    pub signature: String,
    pub signature_text: String,
    pub count: u64,
    /// Distinct installs (by the hashed client id; reports without one are not counted).
    pub installs: u64,
    pub first_seen: i64,
    pub last_seen: i64,
    pub versions: Vec<String>,
}

#[derive(Clone, Debug, Default)]
pub struct ListFilter {
    /// At most this many (1 to 200; 0 means 50).
    pub limit: u32,
    /// Only reports with a `seq` below this.
    pub before: Option<i64>,
    pub signature: Option<String>,
    pub product: Option<String>,
    pub version: Option<String>,
    pub platform: Option<String>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SweepReport {
    pub reports_removed: u64,
    pub files_removed: u64,
    pub orphans_removed: u64,
    pub temp_removed: u64,
    pub bytes_freed: u64,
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

    /// Stores the dump (once per distinct content) and the row.
    pub async fn insert(&self, report: NewReport, dump: Bytes) -> Result<(), StoreError> {
        let store = self.clone();
        self.db
            .run(move |conn| store.insert_now(conn, &report, &dump))
            .await?
    }

    fn insert_now(
        &self,
        conn: &Connection,
        report: &NewReport,
        dump: &[u8],
    ) -> Result<(), StoreError> {
        let path = dump_path(&self.dumps, &report.sha256);
        let created = write_dump(&path, dump)?;
        let size = i64::try_from(report.size).unwrap_or(i64::MAX);
        let inserted = conn.execute(
            "INSERT INTO reports (id, received_at, key_label, sha256, size, product, version, platform, \
             process_type, channel, client_hash, signature, signature_text, annotations) \
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)",
            params![
                report.id,
                report.received_at,
                report.key_label,
                report.sha256,
                size,
                report.product,
                report.version,
                report.platform,
                report.process_type,
                report.channel,
                report.client_hash,
                report.signature,
                report.signature_text,
                report.annotations,
            ],
        );
        match inserted {
            Ok(_) => {
                let dump_bytes = if created { report.size } else { 0 };
                self.stored
                    .fetch_add(dump_bytes + report.row_bytes(), Ordering::Relaxed);
                self.rows.fetch_add(1, Ordering::Relaxed);
                Ok(())
            }
            Err(error) => {
                if created {
                    let _ = fs::remove_file(&path);
                }
                Err(error.into())
            }
        }
    }

    pub async fn count(&self) -> Result<u64, StoreError> {
        Ok(self
            .reader
            .run(|conn| {
                conn.query_row("SELECT COUNT(*) FROM reports", [], |row| {
                    row.get::<_, i64>(0)
                })
            })
            .await??
            .try_into()
            .unwrap_or(0))
    }

    pub async fn get(&self, id: &str) -> Result<Option<ReportDetail>, StoreError> {
        let id = id.to_owned();
        Ok(self
            .reader
            .run(move |conn| {
                conn.query_row(
                    "SELECT seq, id, received_at, key_label, product, version, platform, process_type, \
                     channel, signature, signature_text, size, sha256, client_hash, annotations \
                     FROM reports WHERE id = ?1",
                    [id],
                    |row| {
                        let annotations: String = row.get(14)?;
                        Ok(ReportDetail {
                            summary: summary_from(row)?,
                            sha256: row.get(12)?,
                            client_hash: row.get(13)?,
                            annotations: serde_json::from_str(&annotations)
                                .unwrap_or(serde_json::Value::Null),
                        })
                    },
                )
                .optional()
            })
            .await??)
    }

    pub async fn list(&self, filter: ListFilter) -> Result<Vec<ReportSummary>, StoreError> {
        let limit = match filter.limit {
            0 => 50,
            n => n.min(200),
        };
        Ok(self
            .reader
            .run(move |conn| {
                let mut sql = String::from(
                    "SELECT seq, id, received_at, key_label, product, version, platform, process_type, \
                     channel, signature, signature_text, size FROM reports WHERE 1 = 1",
                );
                let mut args: Vec<Value> = Vec::new();
                if let Some(before) = filter.before {
                    sql.push_str(" AND seq < ?");
                    args.push(Value::Integer(before));
                }
                for (column, wanted) in [
                    ("signature", &filter.signature),
                    ("product", &filter.product),
                    ("version", &filter.version),
                    ("platform", &filter.platform),
                ] {
                    if let Some(wanted) = wanted {
                        sql.push_str(&format!(" AND {column} = ?"));
                        args.push(Value::Text(wanted.clone()));
                    }
                }
                sql.push_str(" ORDER BY seq DESC LIMIT ?");
                args.push(Value::Integer(i64::from(limit)));
                let mut statement = conn.prepare(&sql)?;
                let rows = statement.query_map(params_from_iter(args), summary_from)?;
                rows.collect::<Result<Vec<_>, _>>()
            })
            .await??)
    }

    /// Reports grouped by signature, the most recently seen group first (at most 200). A group
    /// shows the alphabetically first text of its reports (they are the same, except for the
    /// reasons that come after `unparsed`).
    pub async fn groups(&self) -> Result<Vec<Group>, StoreError> {
        Ok(self
            .reader
            .run(|conn| {
                let mut statement = conn.prepare(
                    "SELECT signature, MIN(signature_text), COUNT(*), \
                     COUNT(DISTINCT CASE WHEN client_hash <> '' THEN client_hash END), \
                     MIN(received_at), MAX(received_at), GROUP_CONCAT(DISTINCT version) \
                     FROM reports GROUP BY signature \
                     ORDER BY MAX(received_at) DESC, signature LIMIT 200",
                )?;
                let rows = statement.query_map([], |row| {
                    let versions: Option<String> = row.get(6)?;
                    Ok(Group {
                        signature: row.get(0)?,
                        signature_text: row.get(1)?,
                        count: row.get::<_, i64>(2)?.try_into().unwrap_or(0),
                        installs: row.get::<_, i64>(3)?.try_into().unwrap_or(0),
                        first_seen: row.get(4)?,
                        last_seen: row.get(5)?,
                        versions: versions
                            .unwrap_or_default()
                            .split(',')
                            .filter(|version| !version.is_empty())
                            .map(str::to_owned)
                            .collect(),
                    })
                })?;
                rows.collect::<Result<Vec<_>, _>>()
            })
            .await??)
    }

    /// The bytes of a report's minidump.
    pub async fn read_dump(&self, id: &str) -> Result<Option<Vec<u8>>, StoreError> {
        let id = id.to_owned();
        let dumps = Arc::clone(&self.dumps);
        self.reader
            .run(move |conn| {
                let sha: Option<String> = conn
                    .query_row("SELECT sha256 FROM reports WHERE id = ?1", [id], |row| {
                        row.get(0)
                    })
                    .optional()?;
                match sha {
                    None => Ok(None),
                    Some(sha) => match fs::read(dump_path(&dumps, &sha)) {
                        Ok(bytes) => Ok(Some(bytes)),
                        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
                        Err(error) => Err(StoreError::Io(error)),
                    },
                }
            })
            .await?
    }

    /// Removes a report, and its dump when no other report shares it. False when there is none.
    pub async fn delete(&self, id: &str) -> Result<bool, StoreError> {
        let id = id.to_owned();
        let store = self.clone();
        self.db
            .run(move |conn| {
                let row: Option<(String, i64, i64)> = conn
                    .query_row(
                        &format!(
                            "SELECT sha256, size, {ROW_CHARGE_SQL} FROM reports WHERE id = ?1"
                        ),
                        [&id],
                        |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
                    )
                    .optional()?;
                let Some((sha, size, charge)) = row else {
                    return Ok(false);
                };
                conn.execute("DELETE FROM reports WHERE id = ?1", [&id])?;
                store.forget_row(charge);
                store.remove_unreferenced(conn, &sha, size)?;
                Ok(true)
            })
            .await?
    }

    /// Takes one row, which cost `charge` bytes, off the counters.
    fn forget_row(&self, charge: i64) {
        let charge = u64::try_from(charge).unwrap_or(0);
        let _ = self
            .stored
            .fetch_update(Ordering::Relaxed, Ordering::Relaxed, |now| {
                Some(now.saturating_sub(charge))
            });
        let _ = self
            .rows
            .fetch_update(Ordering::Relaxed, Ordering::Relaxed, |now| {
                Some(now.saturating_sub(1))
            });
    }

    /// Removes rows older than `retention` (counted back from `now`, in Unix seconds), the dumps
    /// nothing refers to any more, files left behind by a crash between file and row, and stale
    /// temporary files.
    ///
    /// It works in small steps and lets the database go between them, so that a sweep over a
    /// large table or a large tree never holds up uploads for longer than one step.
    pub async fn sweep(&self, retention: Duration, now: i64) -> Result<SweepReport, StoreError> {
        let mut report = SweepReport::default();
        let cutoff = now.saturating_sub(i64::try_from(retention.as_secs()).unwrap_or(i64::MAX));

        // 1. Expired rows, a batch at a time.
        loop {
            let store = self.clone();
            let step = self
                .db
                .run(move |conn| store.expire_batch(conn, cutoff))
                .await??;
            report.reports_removed += step.rows;
            report.files_removed += step.files;
            report.bytes_freed += step.freed;
            if step.rows < SWEEP_BATCH as u64 {
                break;
            }
            tokio::time::sleep(BATCH_PAUSE).await;
        }

        // 2. Files that no row names: the tree is listed without the lock, and each batch of
        //    what was found is checked against the table under it.
        let dumps = Arc::clone(&self.dumps);
        let files = tokio::task::spawn_blocking(move || list_dump_files(&dumps))
            .await
            .map_err(|error| StoreError::Io(io::Error::other(error.to_string())))?;
        for chunk in files.chunks(ORPHAN_BATCH) {
            let (store, chunk) = (self.clone(), chunk.to_vec());
            let step = self
                .db
                .run(move |conn| store.remove_orphans(conn, &chunk))
                .await??;
            report.orphans_removed += step.orphans;
            report.temp_removed += step.temp;
            report.bytes_freed += step.freed;
            tokio::time::sleep(BATCH_PAUSE).await;
        }

        // 3. The stack-walking tool's stale copies (nothing else uses that directory).
        let tmp = Arc::clone(&self.tmp);
        report.temp_removed += tokio::task::spawn_blocking(move || remove_stale_files(&tmp))
            .await
            .unwrap_or(0);

        // 4. The counters are made again from the table, in one short step.
        let store = self.clone();
        self.db.run(move |conn| store.recount(conn)).await?;
        Ok(report)
    }

    /// Removes up to [`SWEEP_BATCH`] expired rows, and the dumps nothing else refers to.
    fn expire_batch(&self, conn: &Connection, cutoff: i64) -> Result<Step, StoreError> {
        let removed: Vec<(String, i64, i64)> = {
            let mut statement = conn.prepare(&format!(
                "DELETE FROM reports WHERE seq IN (SELECT seq FROM reports WHERE received_at < ?1 \
                 ORDER BY received_at LIMIT {SWEEP_BATCH}) RETURNING sha256, size, {ROW_CHARGE_SQL}"
            ))?;
            statement
                .query_map([cutoff], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))?
                .collect::<Result<_, _>>()?
        };
        let mut step = Step {
            rows: removed.len() as u64,
            ..Step::default()
        };
        let mut seen = std::collections::HashSet::new();
        for (sha, size, charge) in removed {
            self.forget_row(charge);
            if seen.insert(sha.clone()) && self.remove_unreferenced(conn, &sha, size)? {
                step.files += 1;
                step.freed += u64::try_from(size).unwrap_or(0);
            }
        }
        Ok(step)
    }

    /// Sets the counters from the table.
    fn recount(&self, conn: &Connection) {
        self.stored.store(stored_bytes(conn), Ordering::Relaxed);
        self.rows.store(row_count(conn), Ordering::Relaxed);
    }

    /// Removes the file of `sha` when no row refers to it. True when a file was removed.
    fn remove_unreferenced(
        &self,
        conn: &Connection,
        sha: &str,
        size: i64,
    ) -> Result<bool, StoreError> {
        let remaining: i64 = conn.query_row(
            "SELECT COUNT(*) FROM reports WHERE sha256 = ?1",
            [sha],
            |row| row.get(0),
        )?;
        if remaining > 0 || !is_sha256_hex(sha) {
            return Ok(false);
        }
        let path = dump_path(&self.dumps, sha);
        match fs::remove_file(&path) {
            Ok(()) => {
                let size = u64::try_from(size).unwrap_or(0);
                let _ = self
                    .stored
                    .fetch_update(Ordering::Relaxed, Ordering::Relaxed, |now| {
                        Some(now.saturating_sub(size))
                    });
                remove_empty_parents(&path, &self.dumps);
                Ok(true)
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(false),
            Err(error) => Err(error.into()),
        }
    }

    /// Of `files` (found in the dump tree a moment ago), removes the dumps no row names and the
    /// leftover temporary files. Runs under the database lock, so a file that an upload has just
    /// made is either already named by its row or not in the list.
    fn remove_orphans(&self, conn: &Connection, files: &[PathBuf]) -> Result<Step, StoreError> {
        let mut step = Step::default();
        for path in files {
            let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
                continue;
            };
            let removed = if let Some(sha) =
                name.strip_suffix(".dmp").filter(|sha| is_sha256_hex(sha))
            {
                let used: bool = conn
                    .query_row(
                        "SELECT EXISTS (SELECT 1 FROM reports WHERE sha256 = ?1)",
                        [sha],
                        |row| row.get(0),
                    )
                    .unwrap_or(true);
                let size = fs::metadata(path).map_or(0, |meta| meta.len());
                if !used && fs::remove_file(path).is_ok() {
                    step.orphans += 1;
                    step.freed += size;
                    true
                } else {
                    false
                }
            } else if name.ends_with(".tmp") && is_stale_file(path) && fs::remove_file(path).is_ok()
            {
                step.temp += 1;
                true
            } else {
                false
            };
            if removed {
                remove_empty_parents(path, &self.dumps);
            }
        }
        Ok(step)
    }
}

/// What one step of the sweep did.
#[derive(Default)]
struct Step {
    rows: u64,
    files: u64,
    orphans: u64,
    temp: u64,
    freed: u64,
}

/// Every file two levels below `dumps` (`ab/cd/<name>`), without the database lock.
fn list_dump_files(dumps: &Path) -> Vec<PathBuf> {
    let mut files = Vec::new();
    for first in read_dirs(dumps) {
        for second in read_dirs(&first) {
            if let Ok(entries) = fs::read_dir(&second) {
                files.extend(
                    entries
                        .flatten()
                        .map(|entry| entry.path())
                        .filter(|path| path.is_file()),
                );
            }
        }
    }
    files
}

/// The path of the dump with this SHA-256 (64 lowercase hex digits).
pub fn dump_path(dumps: &Path, sha: &str) -> PathBuf {
    debug_assert!(is_sha256_hex(sha));
    dumps
        .join(&sha[0..2])
        .join(&sha[2..4])
        .join(format!("{sha}.dmp"))
}

pub fn is_sha256_hex(text: &str) -> bool {
    text.len() == 64
        && text
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}

pub fn hex(bytes: &[u8]) -> String {
    const DIGITS: &[u8; 16] = b"0123456789abcdef";
    let mut text = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        text.push(char::from(DIGITS[usize::from(byte >> 4)]));
        text.push(char::from(DIGITS[usize::from(byte & 15)]));
    }
    text
}

/// SHA-256 of `bytes` as 64 lowercase hex digits.
pub fn sha256_hex(bytes: &[u8]) -> String {
    hex(&Sha256::digest(bytes))
}

/// A fresh report id: 16 hex digits.
pub fn new_report_id() -> String {
    random_hex(8)
}

fn summary_from(row: &rusqlite::Row<'_>) -> rusqlite::Result<ReportSummary> {
    Ok(ReportSummary {
        seq: row.get(0)?,
        id: row.get(1)?,
        received_at: row.get(2)?,
        key_label: row.get(3)?,
        product: row.get(4)?,
        version: row.get(5)?,
        platform: row.get(6)?,
        process_type: row.get(7)?,
        channel: row.get(8)?,
        signature: row.get(9)?,
        signature_text: row.get(10)?,
        size: row.get::<_, i64>(11)?.try_into().unwrap_or(0),
    })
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
fn stored_bytes(conn: &Connection) -> u64 {
    let sum = |sql: &str| {
        conn.query_row(sql, [], |row| row.get::<_, i64>(0))
            .map_or(0, |total| u64::try_from(total).unwrap_or(0))
    };
    sum("SELECT COALESCE(SUM(size), 0) FROM (SELECT DISTINCT sha256, size FROM reports)")
        + sum(&format!(
            "SELECT COALESCE(SUM({ROW_CHARGE_SQL}), 0) FROM reports"
        ))
}

fn row_count(conn: &Connection) -> u64 {
    conn.query_row("SELECT COUNT(*) FROM reports", [], |row| {
        row.get::<_, i64>(0)
    })
    .map_or(0, |total| u64::try_from(total).unwrap_or(0))
}

/// Writes `bytes` to `path` through a temporary file next to it (so the rename cannot cross a
/// file system) unless the file exists already. True when a new file was made.
fn write_dump(path: &Path, bytes: &[u8]) -> io::Result<bool> {
    if path.exists() {
        return Ok(false);
    }
    let dir = path
        .parent()
        .ok_or_else(|| io::Error::other("a dump path has a directory"))?;
    create_private_dir(dir)?;
    let temp = dir.join(format!(".{}.tmp", random_hex(8)));
    let written = (|| {
        let mut file = private_file(&temp)?;
        file.write_all(bytes)?;
        file.sync_all()?;
        drop(file);
        fs::rename(&temp, path)
    })();
    if written.is_err() {
        let _ = fs::remove_file(&temp);
    }
    written.map(|()| true)
}

/// Writes a temporary copy of a dump for a tool that needs a path. The caller removes it.
pub fn write_temp_copy(tmp_dir: &Path, bytes: &[u8]) -> io::Result<PathBuf> {
    let path = tmp_dir.join(format!("{}.dmp", random_hex(8)));
    let result = (|| {
        let mut file = private_file(&path)?;
        file.write_all(bytes)?;
        file.sync_all()
    })();
    match result {
        Ok(()) => Ok(path),
        Err(error) => {
            let _ = fs::remove_file(&path);
            Err(error)
        }
    }
}

#[cfg(unix)]
fn private_file(path: &Path) -> io::Result<fs::File> {
    use std::os::unix::fs::OpenOptionsExt;
    fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(path)
}

#[cfg(not(unix))]
fn private_file(path: &Path) -> io::Result<fs::File> {
    fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
}

#[cfg(unix)]
fn create_private_dir(path: &Path) -> io::Result<()> {
    use std::os::unix::fs::DirBuilderExt;
    fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(path)
}

#[cfg(not(unix))]
fn create_private_dir(path: &Path) -> io::Result<()> {
    fs::create_dir_all(path)
}

fn read_dirs(dir: &Path) -> Vec<PathBuf> {
    fs::read_dir(dir)
        .map(|entries| {
            entries
                .flatten()
                .map(|entry| entry.path())
                .filter(|path| path.is_dir())
                .collect()
        })
        .unwrap_or_default()
}

/// Removes the (now perhaps empty) two directory levels above a dump file, never `root` itself.
fn remove_empty_parents(file: &Path, root: &Path) {
    let mut dir = file.parent();
    for _ in 0..2 {
        match dir {
            Some(path) if path != root && path.starts_with(root) => {
                if fs::remove_dir(path).is_err() {
                    return;
                }
                dir = path.parent();
            }
            _ => return,
        }
    }
}

/// Whether a file was last written more than [`STALE_TEMP`] ago.
fn is_stale(entry: &fs::DirEntry) -> bool {
    entry.metadata().is_ok_and(|meta| is_stale_meta(&meta))
}

fn is_stale_file(path: &Path) -> bool {
    fs::metadata(path).is_ok_and(|meta| is_stale_meta(&meta))
}

fn is_stale_meta(meta: &fs::Metadata) -> bool {
    meta.modified()
        .ok()
        .and_then(|modified| SystemTime::now().duration_since(modified).ok())
        .is_some_and(|age| age >= STALE_TEMP)
}

/// Removes the stale files directly inside `dir`; returns how many.
fn remove_stale_files(dir: &Path) -> u64 {
    let Ok(entries) = fs::read_dir(dir) else {
        return 0;
    };
    let mut removed = 0;
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_file() && is_stale(&entry) && fs::remove_file(&path).is_ok() {
            removed += 1;
        }
    }
    removed
}

#[cfg(test)]
mod tests {
    use super::*;

    fn report(id: &str, dump: &[u8], at: i64) -> NewReport {
        NewReport {
            id: id.to_owned(),
            received_at: at,
            key_label: "macos".into(),
            sha256: sha256_hex(dump),
            size: dump.len() as u64,
            product: "Sid".into(),
            version: "2.0.0".into(),
            platform: "Mac OS X".into(),
            process_type: "browser".into(),
            channel: "stable".into(),
            client_hash: "0123456789abcdef".into(),
            signature: "aaaabbbbccccdddd".into(),
            signature_text: "EXC_BAD_ACCESS | CEF+0x10".into(),
            annotations: r#"{"prod":"Sid"}"#.into(),
        }
    }

    /// What each report made by `report()` costs besides its dump.
    fn row() -> u64 {
        report("0000000000000000", b"", 0).row_bytes()
    }

    fn fresh() -> (tempfile::TempDir, Store) {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(dir.path()).unwrap();
        (dir, store)
    }

    fn put(dump: &[u8]) -> Bytes {
        Bytes::copy_from_slice(dump)
    }

    fn files_in(dir: &Path) -> Vec<PathBuf> {
        let mut found = Vec::new();
        let mut stack = vec![dir.to_path_buf()];
        while let Some(next) = stack.pop() {
            for entry in fs::read_dir(next).unwrap().flatten() {
                let path = entry.path();
                if path.is_dir() {
                    stack.push(path);
                } else {
                    found.push(path);
                }
            }
        }
        found
    }

    #[tokio::test]
    async fn a_dump_is_stored_once_under_its_hash_and_the_row_reads_back() {
        let (dir, store) = fresh();
        let dump = b"MDMP-first-dump-with-some-bytes-in-it";
        store
            .insert(report("0000000000000001", dump, 100), put(dump))
            .await
            .unwrap();
        let sha = sha256_hex(dump);
        let path = dir
            .path()
            .join("dumps")
            .join(&sha[0..2])
            .join(&sha[2..4])
            .join(format!("{sha}.dmp"));
        assert_eq!(fs::read(&path).unwrap(), dump);
        assert_eq!(store.stored_bytes(), dump.len() as u64 + row());

        let detail = store.get("0000000000000001").await.unwrap().unwrap();
        assert_eq!(detail.summary.product, "Sid");
        assert_eq!(detail.sha256, sha);
        assert_eq!(detail.annotations["prod"], "Sid");
        assert!(store.get("ffffffffffffffff").await.unwrap().is_none());
        assert_eq!(
            store.read_dump("0000000000000001").await.unwrap().unwrap(),
            dump
        );
        assert!(store.read_dump("ffffffffffffffff").await.unwrap().is_none());

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(
                fs::metadata(&path).unwrap().permissions().mode() & 0o777,
                0o600
            );
        }
    }

    #[tokio::test]
    async fn identical_dumps_share_a_file_that_goes_with_the_last_report() {
        let (dir, store) = fresh();
        let dump = b"MDMP-shared-dump-bytes-0123456789";
        store
            .insert(report("0000000000000001", dump, 100), put(dump))
            .await
            .unwrap();
        store
            .insert(report("0000000000000002", dump, 101), put(dump))
            .await
            .unwrap();
        assert_eq!(files_in(&dir.path().join("dumps")).len(), 1);
        assert_eq!(
            store.stored_bytes(),
            dump.len() as u64 + 2 * row(),
            "the dump counted once, each row once"
        );
        assert_eq!(store.count().await.unwrap(), 2);

        assert!(store.delete("0000000000000001").await.unwrap());
        assert_eq!(
            files_in(&dir.path().join("dumps")).len(),
            1,
            "the other report still needs it"
        );
        assert!(store.read_dump("0000000000000002").await.unwrap().is_some());
        assert!(store.delete("0000000000000002").await.unwrap());
        assert!(files_in(&dir.path().join("dumps")).is_empty());
        assert_eq!(store.stored_bytes(), 0);
        assert_eq!(store.report_count(), 0);
        assert!(!store.delete("0000000000000002").await.unwrap());
        // The empty hash directories are gone too.
        assert!(
            fs::read_dir(dir.path().join("dumps"))
                .unwrap()
                .next()
                .is_none()
        );
    }

    #[tokio::test]
    async fn a_duplicate_id_leaves_no_new_file_behind() {
        let (dir, store) = fresh();
        store
            .insert(
                report("0000000000000001", b"MDMP-one-0123456789", 1),
                put(b"MDMP-one-0123456789"),
            )
            .await
            .unwrap();
        let again = store
            .insert(
                report("0000000000000001", b"MDMP-two-0123456789", 2),
                put(b"MDMP-two-0123456789"),
            )
            .await;
        assert!(again.is_err());
        assert_eq!(files_in(&dir.path().join("dumps")).len(), 1);
        assert_eq!(
            store.stored_bytes(),
            b"MDMP-one-0123456789".len() as u64 + row()
        );
    }

    #[tokio::test]
    async fn the_sweep_removes_old_reports_orphans_and_stale_temp_files_only() {
        let (dir, store) = fresh();
        let day = 86_400;
        let now = 1_800_000_000;
        let old = b"MDMP-old-dump-0123456789";
        let fresh = b"MDMP-fresh-dump-0123456789";
        let shared = b"MDMP-shared-0123456789-by-old-and-fresh";
        store
            .insert(report("0000000000000001", old, now - 100 * day), put(old))
            .await
            .unwrap();
        store
            .insert(report("0000000000000002", fresh, now - day), put(fresh))
            .await
            .unwrap();
        store
            .insert(
                report("0000000000000003", shared, now - 100 * day),
                put(shared),
            )
            .await
            .unwrap();
        store
            .insert(report("0000000000000004", shared, now - day), put(shared))
            .await
            .unwrap();

        // A file without a row (a crash between the file and the row) and temp files.
        let orphan_sha = sha256_hex(b"orphan");
        let orphan = dump_path(&dir.path().join("dumps"), &orphan_sha);
        fs::create_dir_all(orphan.parent().unwrap()).unwrap();
        fs::write(&orphan, b"orphan").unwrap();
        let stale_tmp = dir.path().join("tmp").join("stale.dmp");
        let fresh_tmp = dir.path().join("tmp").join("fresh.dmp");
        fs::write(&stale_tmp, b"x").unwrap();
        fs::write(&fresh_tmp, b"x").unwrap();
        let long_ago = SystemTime::now() - Duration::from_secs(3600);
        fs::File::options()
            .write(true)
            .open(&stale_tmp)
            .unwrap()
            .set_modified(long_ago)
            .unwrap();

        let swept = store
            .sweep(Duration::from_secs(90 * 86_400), now)
            .await
            .unwrap();
        assert_eq!(swept.reports_removed, 2);
        assert_eq!(
            swept.files_removed, 1,
            "only the dump nobody needs any more"
        );
        assert_eq!(swept.orphans_removed, 1);
        assert_eq!(swept.temp_removed, 1);
        assert!(!orphan.exists() && !stale_tmp.exists());
        assert!(fresh_tmp.exists());
        assert!(store.get("0000000000000001").await.unwrap().is_none());
        assert!(store.get("0000000000000004").await.unwrap().is_some());
        assert!(store.read_dump("0000000000000004").await.unwrap().is_some());
        assert!(store.read_dump("0000000000000002").await.unwrap().is_some());
        assert_eq!(files_in(&dir.path().join("dumps")).len(), 2);
        assert_eq!(
            store.stored_bytes(),
            (fresh.len() + shared.len()) as u64 + 2 * row()
        );
        // Nothing left to do the second time.
        assert_eq!(
            store
                .sweep(Duration::from_secs(90 * 86_400), now)
                .await
                .unwrap(),
            SweepReport::default()
        );
    }

    #[tokio::test]
    async fn lists_page_newest_first_and_filter() {
        let (_dir, store) = fresh();
        for n in 1..=5u8 {
            let mut r = report(
                &format!("000000000000000{n}"),
                format!("MDMP-dump-number-{n}-xxxxxxxx").as_bytes(),
                100 + i64::from(n),
            );
            if n % 2 == 0 {
                r.version = "2.1.0".into();
                r.signature = "1111222233334444".into();
            }
            store
                .insert(r, put(format!("MDMP-dump-number-{n}-xxxxxxxx").as_bytes()))
                .await
                .unwrap();
        }
        let all = store.list(ListFilter::default()).await.unwrap();
        assert_eq!(
            all.iter().map(|r| r.id.as_str()).collect::<Vec<_>>(),
            [
                "0000000000000005",
                "0000000000000004",
                "0000000000000003",
                "0000000000000002",
                "0000000000000001"
            ]
        );
        let page = store
            .list(ListFilter {
                limit: 2,
                before: Some(all[1].seq),
                ..Default::default()
            })
            .await
            .unwrap();
        assert_eq!(
            page.iter().map(|r| r.id.as_str()).collect::<Vec<_>>(),
            ["0000000000000003", "0000000000000002"]
        );
        let by_version = store
            .list(ListFilter {
                version: Some("2.1.0".into()),
                ..Default::default()
            })
            .await
            .unwrap();
        assert_eq!(by_version.len(), 2);
        let by_signature = store
            .list(ListFilter {
                signature: Some("aaaabbbbccccdddd".into()),
                platform: Some("Mac OS X".into()),
                ..Default::default()
            })
            .await
            .unwrap();
        assert_eq!(by_signature.len(), 3);
        // A value that looks like SQL is only ever a value.
        let tricky = store
            .list(ListFilter {
                product: Some("x' OR '1'='1".into()),
                ..Default::default()
            })
            .await
            .unwrap();
        assert!(tricky.is_empty());
        assert_eq!(
            store
                .list(ListFilter {
                    limit: 1000,
                    ..Default::default()
                })
                .await
                .unwrap()
                .len(),
            5
        );
    }

    #[tokio::test]
    async fn groups_count_reports_and_distinct_installs() {
        let (_dir, store) = fresh();
        // (number, time, install, version, signature)
        let rows = [
            (1, 100, "aaaaaaaaaaaaaaaa", "2.0.0", "aaaabbbbccccdddd"),
            (2, 200, "aaaaaaaaaaaaaaaa", "2.1.0", "aaaabbbbccccdddd"),
            (3, 300, "bbbbbbbbbbbbbbbb", "2.0.0", "aaaabbbbccccdddd"),
            (4, 150, "", "2.0.0", "9999999999999999"),
        ];
        for (n, at, install, version, signature) in rows {
            let dump = format!("MDMP-dump-{n}-xxxxxxxxxxxxxxxxxxxx");
            let mut r = report(&format!("{n:016}"), dump.as_bytes(), at);
            r.client_hash = install.into();
            r.version = version.into();
            r.signature = signature.into();
            store.insert(r, put(dump.as_bytes())).await.unwrap();
        }
        let groups = store.groups().await.unwrap();
        assert_eq!(groups.len(), 2);
        assert_eq!(groups[0].signature, "aaaabbbbccccdddd");
        assert_eq!((groups[0].count, groups[0].installs), (3, 2));
        assert_eq!((groups[0].first_seen, groups[0].last_seen), (100, 300));
        let mut versions = groups[0].versions.clone();
        versions.sort();
        assert_eq!(versions, ["2.0.0", "2.1.0"]);
        assert_eq!((groups[1].count, groups[1].installs), (1, 0));
    }

    #[tokio::test]
    async fn the_client_hash_is_stable_per_store_and_hides_the_id() {
        let (dir, store) = fresh();
        let one = store.client_hash("0f1e2d3c-guid");
        assert_eq!(one.len(), 16);
        assert_eq!(one, store.client_hash("0f1e2d3c-guid"));
        assert_ne!(one, store.client_hash("another-guid"));
        assert!(!one.contains("guid"));
        drop(store);
        // The salt lives in the database, so a restart keeps the hashes.
        let reopened = Store::open(dir.path()).unwrap();
        assert_eq!(one, reopened.client_hash("0f1e2d3c-guid"));
        // Another database has another salt.
        let (_other_dir, other) = fresh();
        assert_ne!(one, other.client_hash("0f1e2d3c-guid"));
    }

    #[tokio::test]
    async fn opening_again_recounts_the_stored_bytes() {
        let (dir, store) = fresh();
        let dump = b"MDMP-persisted-0123456789";
        store
            .insert(report("0000000000000001", dump, 1), put(dump))
            .await
            .unwrap();
        drop(store);
        let reopened = Store::open(dir.path()).unwrap();
        assert_eq!(reopened.stored_bytes(), dump.len() as u64 + row());
        assert_eq!(reopened.report_count(), 1);
    }

    #[tokio::test]
    async fn every_report_is_charged_for_its_annotations_and_the_counters_match_a_recount() {
        let (dir, store) = fresh();
        let dump = b"MDMP-shared-by-all-the-reports-0123456789";
        let mut expected = dump.len() as u64;
        for n in 1..=5u64 {
            let mut r = report(&format!("{n:016}"), dump, 100 + n as i64);
            r.annotations = format!("{{\"a\":\"{}\"}}", "x".repeat(1000 * n as usize));
            expected += r.row_bytes();
            store.insert(r, put(dump)).await.unwrap();
        }
        assert_eq!(store.stored_bytes(), expected);
        assert_eq!(store.report_count(), 5);
        assert!(
            store.stored_bytes() > 15_000 + 5 * ROW_OVERHEAD,
            "the annotations are charged"
        );

        // What was counted along the way is what a recount from the table gives.
        let recount = |store: &Store| {
            store
                .db
                .run_blocking(|conn| (stored_bytes(conn), row_count(conn)))
        };
        assert_eq!(
            recount(&store),
            (store.stored_bytes(), store.report_count())
        );
        assert!(store.delete(&format!("{:016}", 3)).await.unwrap());
        assert_eq!(
            recount(&store),
            (store.stored_bytes(), store.report_count())
        );
        assert_eq!(store.report_count(), 4);
        let swept = store.sweep(Duration::from_secs(10), 113).await.unwrap();
        assert_eq!(
            swept.reports_removed, 2,
            "the reports at 101 and 102 are older than 10 s"
        );
        assert_eq!(
            recount(&store),
            (store.stored_bytes(), store.report_count())
        );
        drop(store);
        let reopened = Store::open(dir.path()).unwrap();
        assert_eq!(reopened.report_count(), 2);
        assert_eq!(
            recount(&reopened),
            (reopened.stored_bytes(), reopened.report_count())
        );
    }

    #[tokio::test]
    async fn the_charge_in_sql_is_the_charge_in_rust_for_text_of_any_width() {
        let (_dir, store) = fresh();
        let mut r = report("0000000000000001", b"MDMP-charge-test-0123456789", 1);
        r.annotations = r#"{"name":"h\u00e9llo \u2713 \ud83d\ude00"}"#.into();
        r.signature_text = "EXC_BAD_ACCESS | libcef+0x1 \u{2713}\u{1f600} h\u{e9}llo".into();
        r.product = "S\u{ef}d".into();
        r.key_label = "mac\u{f6}s".into();
        let charge = r.row_bytes();
        store
            .insert(r, put(b"MDMP-charge-test-0123456789"))
            .await
            .unwrap();
        let in_sql: u64 = store
            .db
            .run_blocking(|conn| {
                conn.query_row(
                    &format!("SELECT {ROW_CHARGE_SQL} FROM reports"),
                    [],
                    |row| row.get::<_, i64>(0),
                )
            })
            .map(|total| total as u64)
            .unwrap();
        assert_eq!(in_sql, charge);
    }

    #[tokio::test]
    async fn the_sweep_works_in_steps_of_a_bounded_size() {
        let (_dir, store) = fresh();
        let dump = b"MDMP-one-dump-for-1200-reports-0123456789";
        for n in 0..1200u64 {
            let mut r = report(&format!("{n:016}"), dump, 10);
            r.annotations = "{}".into();
            store.insert(r, put(dump)).await.unwrap();
        }
        // One call removes at most SWEEP_BATCH rows; the lock is free between calls.
        let step = |store: &Store| {
            let copy = store.clone();
            store
                .db
                .run_blocking(move |conn| copy.expire_batch(conn, 1_000))
                .unwrap()
        };
        let (first, second, third) = (step(&store), step(&store), step(&store));
        assert_eq!((first.rows, second.rows, third.rows), (500, 500, 200));
        assert_eq!(step(&store).rows, 0);
        assert_eq!(store.report_count(), 0);
        // The last step took the file with the last row.
        assert_eq!((first.files, second.files, third.files), (0, 0, 1));
        assert_eq!(store.stored_bytes(), 0);

        // And the whole sweep, with writers getting in between its steps.
        for n in 0..1200u64 {
            let mut r = report(&format!("{:016}", 5000 + n), dump, 10);
            r.annotations = "{}".into();
            store.insert(r, put(dump)).await.unwrap();
        }
        let sweeping = {
            let store = store.clone();
            tokio::spawn(async move { store.sweep(Duration::from_secs(60), 1_000).await })
        };
        for n in 0..30u64 {
            let mut r = report(
                &format!("{:016}", 9000 + n),
                b"MDMP-newer-0123456789-0123456789",
                990,
            );
            r.annotations = "{}".into();
            store
                .insert(r, put(b"MDMP-newer-0123456789-0123456789"))
                .await
                .unwrap();
        }
        let swept = sweeping.await.unwrap().unwrap();
        assert_eq!(swept.reports_removed, 1200);
        assert_eq!(store.report_count(), 30);
    }

    #[tokio::test]
    async fn the_admin_reads_do_not_wait_for_a_write_in_progress() {
        let (_dir, store) = fresh();
        store
            .insert(
                report("0000000000000001", b"MDMP-reader-test-0123456789", 1),
                put(b"MDMP-reader-test-0123456789"),
            )
            .await
            .unwrap();
        // The writer connection is held for a second, as a long sweep step or upload would.
        let holder = {
            let store = store.clone();
            std::thread::spawn(move || {
                store
                    .db
                    .run_blocking(|_conn| std::thread::sleep(Duration::from_millis(1000)));
            })
        };
        std::thread::sleep(Duration::from_millis(100));
        let started = std::time::Instant::now();
        assert_eq!(store.groups().await.unwrap().len(), 1);
        assert!(store.get("0000000000000001").await.unwrap().is_some());
        assert_eq!(store.list(ListFilter::default()).await.unwrap().len(), 1);
        assert_eq!(store.count().await.unwrap(), 1);
        assert!(
            started.elapsed() < Duration::from_millis(600),
            "{:?}",
            started.elapsed()
        );
        holder.join().unwrap();
    }

    #[tokio::test]
    async fn a_group_shows_the_plainest_text_of_its_reports() {
        let (_dir, store) = fresh();
        for (n, text) in [
            (1, "unparsed: a module record is larger than expected"),
            (2, "unparsed"),
            (3, "unparsed: more modules than expected"),
        ] {
            let dump = format!("MDMP-group-text-{n}-0123456789");
            let mut r = report(&format!("{n:016}"), dump.as_bytes(), n);
            r.signature = "unparsed".into();
            r.signature_text = text.into();
            store.insert(r, put(dump.as_bytes())).await.unwrap();
        }
        let groups = store.groups().await.unwrap();
        assert_eq!(groups.len(), 1);
        assert_eq!(groups[0].signature_text, "unparsed");
        assert_eq!(groups[0].count, 3);
    }
}
