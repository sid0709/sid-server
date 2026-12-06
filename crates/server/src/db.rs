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

const MIGRATIONS: &[&str] = &[include_str!("../migrations/001_init.sql")];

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

fn migrate(conn: &mut Connection) -> Result<(), rusqlite::Error> {
    let current: i64 = conn.pragma_query_value(None, "user_version", |row| row.get(0))?;
    for (index, sql) in MIGRATIONS.iter().enumerate().skip(current.max(0) as usize) {
        let tx = conn.transaction()?;
        tx.execute_batch(sql)?;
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
                "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name IN ('accounts','devices','records','inbox','heads','refresh_tokens','action_tokens')",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(tables, 7);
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
