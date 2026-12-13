//! Deletion requests: an account to delete once an enrolled device confirms, or at a set time when it has none that
//! could (`docs/federated-sign-in.md` 4.6).

use rusqlite::{Connection, OptionalExtension, Row, Transaction, params};

use super::{db_int, from_db};
use crate::error::ApiResult;

/// How long a request waits for an enrolled device's confirmation before it lapses.
pub const CONFIRM_SECONDS: u64 = 7 * 24 * 3600;
/// How long an account without an enrolled device that could confirm waits before it goes.
pub const GRACE_SECONDS: u64 = 72 * 3600;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeletionRow {
    pub account_id: String,
    pub requested_by: String,
    pub requested_at: u64,
    pub due_at: Option<u64>,
    pub expires_at: u64,
}

impl DeletionRow {
    /// `confirm` while an enrolled device must say yes; `scheduled` when the account goes at `due_at`.
    pub fn status(&self) -> &'static str {
        if self.due_at.is_some() {
            "scheduled"
        } else {
            "confirm"
        }
    }
}

const COLUMNS: &str = "account_id, requested_by, requested_at, due_at, expires_at";

fn read(row: &Row<'_>) -> rusqlite::Result<DeletionRow> {
    Ok(DeletionRow {
        account_id: row.get(0)?,
        requested_by: row.get(1)?,
        requested_at: from_db(row.get(2)?),
        due_at: row.get::<_, Option<i64>>(3)?.map(from_db),
        expires_at: from_db(row.get(4)?),
    })
}

/// The account's request still in force at `now`.
pub fn get(conn: &Connection, account: &str, now: u64) -> ApiResult<Option<DeletionRow>> {
    Ok(conn
        .query_row(
            &format!(
                "SELECT {COLUMNS} FROM deletion_requests WHERE account_id = ?1 AND expires_at > ?2"
            ),
            params![account, db_int(now)],
            read,
        )
        .optional()?)
}

/// Records a request, replacing one that lapsed.
pub fn insert(tx: &Transaction<'_>, row: &DeletionRow) -> rusqlite::Result<()> {
    tx.execute(
        "INSERT OR REPLACE INTO deletion_requests (account_id, requested_by, requested_at, due_at, expires_at) \
         VALUES (?1, ?2, ?3, ?4, ?5)",
        params![
            row.account_id,
            row.requested_by,
            db_int(row.requested_at),
            row.due_at.map(db_int),
            db_int(row.expires_at)
        ],
    )?;
    Ok(())
}

/// Takes the request back; false when there was none.
pub fn cancel(tx: &Transaction<'_>, account: &str) -> rusqlite::Result<bool> {
    Ok(tx.execute(
        "DELETE FROM deletion_requests WHERE account_id = ?1",
        [account],
    )? > 0)
}

/// The accounts whose time has come.
pub fn due(conn: &Connection, now: u64) -> ApiResult<Vec<String>> {
    let mut statement = conn.prepare(
        "SELECT account_id FROM deletion_requests WHERE due_at IS NOT NULL AND due_at <= ?1 ORDER BY due_at",
    )?;
    let rows = statement.query_map([db_int(now)], |row| row.get(0))?;
    Ok(rows.collect::<Result<_, _>>()?)
}

/// Removes requests that lapsed unconfirmed.
pub fn prune(conn: &Connection, now: u64) -> ApiResult<usize> {
    Ok(conn.execute(
        "DELETE FROM deletion_requests WHERE due_at IS NULL AND expires_at <= ?1",
        [db_int(now)],
    )?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        config::DatabaseLocation,
        db::Db,
        store::accounts::{self, tests::sample},
    };

    #[tokio::test]
    async fn requests_wait_lapse_or_come_due() {
        let db = Db::open(&DatabaseLocation::Memory).unwrap();
        db.run(|conn| {
            let tx = conn.transaction()?;
            accounts::insert(&tx, &sample("a1", "one@example.com"))?;
            accounts::insert(&tx, &sample("a2", "two@example.com"))?;
            let confirm = DeletionRow {
                account_id: "a1".into(),
                requested_by: "web".into(),
                requested_at: 100,
                due_at: None,
                expires_at: 100 + CONFIRM_SECONDS,
            };
            insert(&tx, &confirm)?;
            insert(
                &tx,
                &DeletionRow {
                    account_id: "a2".into(),
                    due_at: Some(100 + GRACE_SECONDS),
                    expires_at: 100 + GRACE_SECONDS + 1,
                    ..confirm.clone()
                },
            )?;
            tx.commit()?;
            assert_eq!(get(conn, "a1", 200)?.unwrap().status(), "confirm");
            assert_eq!(get(conn, "a2", 200)?.unwrap().status(), "scheduled");
            assert!(due(conn, 200)?.is_empty());
            assert_eq!(due(conn, 100 + GRACE_SECONDS)?, ["a2"]);
            // The unconfirmed one lapses; the scheduled one does not lapse, it comes due.
            assert!(get(conn, "a1", 100 + CONFIRM_SECONDS)?.is_none());
            assert_eq!(prune(conn, 100 + CONFIRM_SECONDS)?, 1);
            let tx = conn.transaction()?;
            assert!(cancel(&tx, "a2")?);
            assert!(!cancel(&tx, "a2")?);
            tx.commit()?;
            assert!(due(conn, u64::MAX / 2)?.is_empty());
            Ok(())
        })
        .await
        .unwrap();
    }
}
