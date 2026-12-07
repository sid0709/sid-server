//! The head of a collection: its last sequence number, epoch and tombstone horizon.

use rusqlite::{Connection, OptionalExtension, params};

use crate::{error::ApiResult, store::from_db};

#[derive(Clone, Debug)]
pub struct Head {
    pub seq: u64,
    pub epoch: u64,
    pub horizon: u64,
}

pub(super) fn head_of(tx: &Connection, account: &str, collection: &str) -> rusqlite::Result<Head> {
    let read = || {
        tx.query_row(
            "SELECT seq, epoch, horizon FROM heads WHERE account_id = ?1 AND collection = ?2",
            params![account, collection],
            |row| {
                Ok(Head {
                    seq: from_db(row.get(0)?),
                    epoch: from_db(row.get(1)?),
                    horizon: from_db(row.get(2)?),
                })
            },
        )
        .optional()
    };
    // A pull only reads: the row is made the first time a collection is touched.
    if let Some(head) = read()? {
        return Ok(head);
    }
    tx.execute(
        "INSERT OR IGNORE INTO heads (account_id, collection) VALUES (?1, ?2)",
        params![account, collection],
    )?;
    Ok(read()?.unwrap_or(Head {
        seq: 0,
        epoch: 0,
        horizon: 0,
    }))
}

/// The head of every collection that has one.
pub fn heads(conn: &Connection, account: &str) -> ApiResult<Vec<(String, Head)>> {
    let mut statement =
        conn.prepare("SELECT collection, seq, epoch, horizon FROM heads WHERE account_id = ?1")?;
    let rows = statement.query_map([account], |row| {
        Ok((
            row.get::<_, String>(0)?,
            Head {
                seq: from_db(row.get(1)?),
                epoch: from_db(row.get(2)?),
                horizon: from_db(row.get(3)?),
            },
        ))
    })?;
    Ok(rows.collect::<Result<_, _>>()?)
}

pub fn head(conn: &Connection, account: &str, collection: &str) -> ApiResult<Head> {
    Ok(head_of(conn, account, collection)?)
}
