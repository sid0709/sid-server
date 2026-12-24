//! The database: one SQLite connection behind a mutex, used from blocking threads.
//!
//! SQLite serializes writers anyway; WAL mode lets the backup and the operator read while the service writes.
//! All SQL lives in `store/` as plain functions over a connection, so moving to PostgreSQL later means
//! rewriting that directory, not the handlers.

use std::sync::{Arc, Mutex};

use rusqlite::Connection;

use crate::{
    config::DatabaseLocation,
    error::{ApiError, ApiResult},
};

const MIGRATIONS: &[&str] = &[
    include_str!("../migrations/001_init.sql"),
    include_str!("../migrations/002_providers.sql"),
    include_str!("../migrations/003_deletions.sql"),
    include_str!("../migrations/004_provider_tokens.sql"),
    include_str!("../migrations/005_key_copies.sql"),
];

#[derive(Clone)]
pub struct Db {
    conn: Arc<Mutex<Connection>>,
}

impl Db {
    /// Opens (creating if needed) and migrates the database.
    pub fn open(location: &DatabaseLocation) -> Result<Self, rusqlite::Error> {
        let mut conn = match location {
            DatabaseLocation::Memory => Connection::open_in_memory()?,
            DatabaseLocation::File(path) => Connection::open(path)?,
        };
        conn.busy_timeout(std::time::Duration::from_secs(5))?;
        conn.pragma_update(None, "foreign_keys", "ON")?;
        // What is deleted (a record, an account) is overwritten, not just unlinked.
        conn.pragma_update(None, "secure_delete", "ON")?;
        if matches!(location, DatabaseLocation::File(_)) {
            conn.pragma_update(None, "journal_mode", "WAL")?;
            conn.pragma_update(None, "synchronous", "NORMAL")?;
        }
        migrate(&mut conn)?;
        if let DatabaseLocation::File(path) = location {
            // The file exists once the first table does.
            owner_only(path);
        }
        Ok(Self {
            conn: Arc::new(Mutex::new(conn)),
        })
    }

    /// Runs `work` on a blocking thread with the connection.
    pub async fn run<T, F>(&self, work: F) -> ApiResult<T>
    where
        T: Send + 'static,
        F: FnOnce(&mut Connection) -> ApiResult<T> + Send + 'static,
    {
        let conn = Arc::clone(&self.conn);
        tokio::task::spawn_blocking(move || {
            let mut guard = conn.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
            work(&mut guard)
        })
        .await
        .map_err(|_| ApiError::internal("a database task failed"))?
    }

    /// A consistent copy of the whole database in a new file (SQLite's `VACUUM INTO`), for backups. Requests wait
    /// while it is made.
    pub fn backup_to(&self, path: &std::path::Path) -> Result<(), rusqlite::Error> {
        let guard = self
            .conn
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        guard.execute("VACUUM INTO ?1", [path.to_string_lossy().as_ref()])?;
        owner_only(path);
        Ok(())
    }
}

/// The database and its copies are readable by the service's user only (best effort; the files are made by SQLite).
fn owner_only(path: &std::path::Path) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600));
    }
    #[cfg(not(unix))]
    let _ = path;
}

/// Brings the schema up to date. A migration may rebuild a table that others point at (002 does: SQLite cannot drop
/// NOT NULL), so foreign keys are off while migrations run, as SQLite's documentation prescribes for such changes,
/// and each migration commits only when `foreign_key_check` finds nothing broken.
fn migrate(conn: &mut Connection) -> Result<(), rusqlite::Error> {
    let current: i64 = conn.pragma_query_value(None, "user_version", |row| row.get(0))?;
    if current.max(0) as usize >= MIGRATIONS.len() {
        return Ok(());
    }
    conn.pragma_update(None, "foreign_keys", "OFF")?;
    let result = run_migrations(conn, current.max(0) as usize);
    conn.pragma_update(None, "foreign_keys", "ON")?;
    result
}

fn run_migrations(conn: &mut Connection, from: usize) -> Result<(), rusqlite::Error> {
    for (index, sql) in MIGRATIONS.iter().enumerate().skip(from) {
        let tx = conn.transaction()?;
        tx.execute_batch(sql)?;
        let broken = tx
            .prepare("PRAGMA foreign_key_check")?
            .query([])?
            .next()?
            .is_some();
        if broken {
            return Err(rusqlite::Error::SqliteFailure(
                rusqlite::ffi::Error::new(rusqlite::ffi::SQLITE_CONSTRAINT),
                Some(format!(
                    "migration {} leaves a broken foreign key",
                    index + 1
                )),
            ));
        }
        tx.pragma_update(None, "user_version", (index + 1) as i64)?;
        tx.commit()?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_database_is_migrated_once() {
        let db = Db::open(&DatabaseLocation::Memory).unwrap();
        let version: i64 = db
            .conn
            .lock()
            .unwrap()
            .pragma_query_value(None, "user_version", |row| row.get(0))
            .unwrap();
        assert_eq!(version, MIGRATIONS.len() as i64);
        let tables: i64 = db
            .conn
            .lock()
            .unwrap()
            .query_row(
                "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name IN ('accounts','devices','records','inbox','heads','refresh_tokens','action_tokens','identities','join_requests','deletion_requests','provider_tokens')",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(tables, 11);
    }

    #[cfg(unix)]
    #[test]
    fn the_database_and_its_backup_are_for_the_service_alone() {
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!("sid-db-{}", crate::util::random_id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("private.db");
        let db = Db::open(&DatabaseLocation::File(path.clone())).unwrap();
        let copy = dir.join("private-copy.db");
        db.backup_to(&copy).unwrap();
        for file in [&path, &copy] {
            assert_eq!(
                std::fs::metadata(file).unwrap().permissions().mode() & 0o777,
                0o600
            );
        }
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn migrating_twice_changes_nothing() {
        let dir = std::env::temp_dir().join(format!("sid-db-{}", crate::util::random_id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("test.db");
        let location = DatabaseLocation::File(path.clone());
        drop(Db::open(&location).unwrap());
        let again = Db::open(&location).unwrap();
        let copy = dir.join("copy.db");
        again.backup_to(&copy).unwrap();
        assert!(copy.exists());
        std::fs::remove_dir_all(dir).ok();
    }

    /// A database of schema 1 with an account, a device, a session and a record becomes schema 2 with all of them,
    /// and deleting the account still takes what belongs to it (the rebuilt table kept its foreign keys).
    #[test]
    fn schema_1_data_survives_the_move_to_schema_2() {
        let mut conn = Connection::open_in_memory().unwrap();
        conn.pragma_update(None, "foreign_keys", "ON").unwrap();
        conn.execute_batch(MIGRATIONS[0]).unwrap();
        conn.pragma_update(None, "user_version", 1).unwrap();
        conn.execute_batch(
            "INSERT INTO accounts (id, email, created_at, kdf_m, kdf_t, kdf_p, auth_salt, auth_hash, auth_m, auth_t, \
             auth_p, wrapped_ak, recovery_salt, recovery_hash, recovery_m, recovery_t, recovery_p, recovery_wrapped_ak) \
             VALUES ('a1', 'kim@example.com', 5, 65536, 3, 1, x'01', x'02', 19456, 2, 1, x'03', x'04', x'05', 19456, 2, \
             1, x'06');
             INSERT INTO devices (id, account_id, name, platform, public_key, created_at, last_seen_at) \
             VALUES ('d1', 'a1', 'Mac', 'macos', x'07', 5, 5);
             INSERT INTO refresh_tokens (token_hash, family, device_id, account_id, created_at, expires_at) \
             VALUES (x'08', 'f1', 'd1', 'a1', 5, 9);
             INSERT INTO records (account_id, collection, id, seq, updated_at, device, deleted, schema, payload, size, \
             server_time) VALUES ('a1', 'bookmarks', 'r1', 1, 5, 'd1', 0, 1, x'09', 1, 5);",
        )
        .unwrap();
        migrate(&mut conn).unwrap();
        let version: i64 = conn
            .pragma_query_value(None, "user_version", |row| row.get(0))
            .unwrap();
        assert_eq!(version, MIGRATIONS.len() as i64);
        let foreign_keys: i64 = conn
            .pragma_query_value(None, "foreign_keys", |row| row.get(0))
            .unwrap();
        assert_eq!(foreign_keys, 1);
        let (email, wrapped, check): (String, Vec<u8>, Option<Vec<u8>>) = conn
            .query_row(
                "SELECT email, wrapped_ak, ak_check FROM accounts WHERE id = 'a1'",
                [],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )
            .unwrap();
        assert_eq!(
            (email.as_str(), wrapped, check),
            ("kim@example.com", vec![3], None)
        );
        let enrolled: i64 = conn
            .query_row("SELECT enrolled FROM devices WHERE id = 'd1'", [], |row| {
                row.get(0)
            })
            .unwrap();
        assert_eq!(enrolled, 1);
        // A half password is refused by the new table's checks.
        assert!(
            conn.execute(
                "INSERT INTO accounts (id, email, created_at, auth_hash) VALUES ('a2', 'x@example.com', 1, x'01')",
                [],
            )
            .is_err()
        );
        conn.execute("DELETE FROM accounts WHERE id = 'a1'", [])
            .unwrap();
        for table in ["devices", "refresh_tokens", "records"] {
            let left: i64 = conn
                .query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |row| {
                    row.get(0)
                })
                .unwrap();
            assert_eq!(left, 0, "{table}");
        }
    }

    #[tokio::test]
    async fn work_runs_on_a_blocking_thread() {
        let db = Db::open(&DatabaseLocation::Memory).unwrap();
        let one: i64 = db
            .run(|conn| Ok(conn.query_row("SELECT 1", [], |row| row.get(0))?))
            .await
            .unwrap();
        assert_eq!(one, 1);
    }
}
