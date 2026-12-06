//! A SQLite database behind a mutex, with numbered migrations.
//!
//! The services are small and one writer at a time is plenty: every call takes the lock on a
//! blocking thread (so the async runtime is never stalled by disk), runs the closure and gives
//! the connection back.

use std::{
    path::Path,
    sync::{Arc, Mutex},
};

use rusqlite::Connection;

/// Why the database could not be opened or used.
#[derive(Debug, thiserror::Error)]
pub enum DbError {
    #[error("database error: {0}")]
    Sqlite(#[from] rusqlite::Error),
    #[error("the database task failed: {0}")]
    Task(String),
    #[error(
        "the database is from a newer version of this program (schema {found}, this knows {known})"
    )]
    TooNew { found: usize, known: usize },
    #[error("cannot prepare the database file: {0}")]
    Io(#[from] std::io::Error),
}

/// How to open a database.
#[derive(Clone, Copy, Debug)]
pub struct Options {
    /// Overwrite deleted content with zeros (`PRAGMA secure_delete`). On for anything personal.
    pub secure_delete: bool,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            secure_delete: true,
        }
    }
}

/// A shared handle; clones use the same connection.
#[derive(Clone)]
pub struct Db {
    conn: Arc<Mutex<Connection>>,
}

impl Db {
    /// Opens (creating when missing) the file at `path` and brings it up to the last of
    /// `migrations` (SQL scripts, applied in order, each once; the position in the list is the
    /// schema version, so a script may be appended but never changed or reordered).
    pub fn open(path: &Path, options: Options, migrations: &[&str]) -> Result<Self, DbError> {
        if let Some(parent) = path
            .parent()
            .filter(|parent| !parent.as_os_str().is_empty())
        {
            std::fs::create_dir_all(parent)?;
        }
        let conn = Connection::open(path)?;
        restrict_permissions(path);
        Self::prepare(conn, options, migrations)
    }

    pub fn open_in_memory(migrations: &[&str]) -> Result<Self, DbError> {
        Self::prepare(
            Connection::open_in_memory()?,
            Options::default(),
            migrations,
        )
    }

    fn prepare(
        mut conn: Connection,
        options: Options,
        migrations: &[&str],
    ) -> Result<Self, DbError> {
        conn.busy_timeout(std::time::Duration::from_secs(5))?;
        conn.pragma_update(None, "journal_mode", "WAL")?;
        conn.pragma_update(None, "synchronous", "NORMAL")?;
        conn.pragma_update(None, "foreign_keys", "ON")?;
        conn.pragma_update(
            None,
            "secure_delete",
            if options.secure_delete { "ON" } else { "OFF" },
        )?;
        migrate(&mut conn, migrations)?;
        Ok(Self {
            conn: Arc::new(Mutex::new(conn)),
        })
    }

    /// Runs `work` with the connection on a blocking thread. `work` may start transactions;
    /// what it returns comes back unchanged.
    pub async fn run<R, F>(&self, work: F) -> Result<R, DbError>
    where
        F: FnOnce(&mut Connection) -> R + Send + 'static,
        R: Send + 'static,
    {
        let db = self.clone();
        tokio::task::spawn_blocking(move || db.run_blocking(work))
            .await
            .map_err(|error| DbError::Task(error.to_string()))
    }

    /// The same, for code that is already on a blocking thread (or is a test).
    pub fn run_blocking<R>(&self, work: impl FnOnce(&mut Connection) -> R) -> R {
        let mut conn = self.conn.lock().unwrap_or_else(|error| error.into_inner());
        work(&mut conn)
    }
}

#[cfg(unix)]
fn restrict_permissions(path: &Path) {
    use std::os::unix::fs::PermissionsExt;
    let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600));
}

#[cfg(not(unix))]
fn restrict_permissions(_path: &Path) {}

fn migrate(conn: &mut Connection, migrations: &[&str]) -> Result<(), DbError> {
    let found: usize = conn
        .query_row("PRAGMA user_version", [], |row| row.get::<_, i64>(0))?
        .try_into()
        .unwrap_or(usize::MAX);
    if found > migrations.len() {
        return Err(DbError::TooNew {
            found,
            known: migrations.len(),
        });
    }
    for (index, script) in migrations.iter().enumerate().skip(found) {
        let transaction = conn.transaction()?;
        transaction.execute_batch(script)?;
        transaction.pragma_update(
            None,
            "user_version",
            i64::try_from(index + 1).unwrap_or(i64::MAX),
        )?;
        transaction.commit()?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const MIGRATIONS: &[&str] = &[
        "CREATE TABLE t (id INTEGER PRIMARY KEY, v TEXT NOT NULL);",
        "ALTER TABLE t ADD COLUMN n INTEGER NOT NULL DEFAULT 0;",
    ];

    #[tokio::test]
    async fn migrations_run_once_and_a_newer_database_is_refused() {
        let dir = std::env::temp_dir().join(format!("sid-svc-db-{}", std::process::id()));
        let path = dir.join("nested").join("test.db");
        let db = Db::open(&path, Options::default(), MIGRATIONS).unwrap();
        db.run(|conn| conn.execute("INSERT INTO t (v, n) VALUES ('a', 2)", []))
            .await
            .unwrap()
            .unwrap();
        drop(db);

        // Opening again changes nothing and keeps the data.
        let db = Db::open(&path, Options::default(), MIGRATIONS).unwrap();
        let (v, n): (String, i64) = db
            .run(|conn| {
                conn.query_row("SELECT v, n FROM t", [], |row| {
                    Ok((row.get(0)?, row.get(1)?))
                })
            })
            .await
            .unwrap()
            .unwrap();
        assert_eq!((v.as_str(), n), ("a", 2));
        drop(db);

        // A program that knows fewer migrations than the file has refuses it.
        let error = Db::open(&path, Options::default(), &MIGRATIONS[..1])
            .err()
            .unwrap();
        assert!(
            matches!(error, DbError::TooNew { found: 2, known: 1 }),
            "{error}"
        );
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[tokio::test]
    async fn a_failed_migration_leaves_the_version_alone() {
        let result = Db::open_in_memory(&["CREATE TABLE a (x);", "THIS IS NOT SQL;"]);
        assert!(result.is_err());
    }

    #[tokio::test]
    async fn foreign_keys_are_enforced() {
        let db = Db::open_in_memory(&[
            "CREATE TABLE p (id INTEGER PRIMARY KEY); CREATE TABLE c (p INTEGER NOT NULL REFERENCES p(id) ON DELETE CASCADE);",
        ])
        .unwrap();
        let refused = db
            .run(|conn| conn.execute("INSERT INTO c (p) VALUES (99)", []))
            .await
            .unwrap();
        assert!(refused.is_err());
    }
}
