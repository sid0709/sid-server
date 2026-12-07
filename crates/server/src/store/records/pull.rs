//! Reading records: pull pages and the full dump for the export.

use rusqlite::{Connection, params};

use super::{PULL_BYTES, heads::head_of};
use crate::{
    error::ApiResult,
    store::{db_int, from_db},
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StoredRecord {
    pub id: String,
    pub seq: u64,
    pub updated_at: u64,
    pub device: String,
    pub deleted: bool,
    pub schema: u16,
    pub payload: Vec<u8>,
}

#[derive(Debug)]
pub struct PullPage {
    pub records: Vec<StoredRecord>,
    pub next: u64,
    pub more: bool,
    pub head: u64,
    pub epoch: u64,
    pub reset: Option<&'static str>,
}

/// A page of records after `after`. A client whose `epoch` is not the collection's, or whose cursor is older than
/// the pruned tombstones, is told to start again and is served from the beginning.
pub fn pull(
    conn: &Connection,
    account: &str,
    collection: &str,
    after: u64,
    limit: usize,
    client_epoch: Option<u64>,
) -> ApiResult<PullPage> {
    let head = head_of(conn, account, collection)?;
    let mut after = after;
    let mut reset = None;
    if client_epoch.is_some_and(|epoch| epoch != head.epoch) {
        reset = Some("wipe");
        after = 0;
    } else if after > 0 && after < head.horizon {
        reset = Some("horizon");
        after = 0;
    }
    let mut statement = conn.prepare(
        "SELECT id, seq, updated_at, device, deleted, schema, payload FROM records \
         WHERE account_id = ?1 AND collection = ?2 AND seq > ?3 ORDER BY seq LIMIT ?4",
    )?;
    let rows = statement.query_map(
        params![account, collection, db_int(after), db_int(limit as u64 + 1)],
        |row| {
            Ok(StoredRecord {
                id: row.get(0)?,
                seq: from_db(row.get(1)?),
                updated_at: from_db(row.get(2)?),
                device: row.get(3)?,
                deleted: row.get::<_, i64>(4)? != 0,
                schema: row.get::<_, i64>(5)? as u16,
                payload: row.get(6)?,
            })
        },
    )?;
    let mut records = Vec::new();
    let mut bytes = 0usize;
    let mut more = false;
    for row in rows {
        let record = row?;
        if records.len() >= limit
            || (!records.is_empty() && bytes + record.payload.len() > PULL_BYTES)
        {
            more = true;
            break;
        }
        bytes += record.payload.len();
        records.push(record);
    }
    let next = records.last().map_or(after, |record| record.seq);
    Ok(PullPage {
        records,
        next,
        more,
        head: head.seq,
        epoch: head.epoch,
        reset,
    })
}

/// Every record of an account as stored, for the export: `(collection, record)`.
pub fn all(conn: &Connection, account: &str) -> ApiResult<Vec<(String, StoredRecord)>> {
    let mut statement = conn.prepare(
        "SELECT collection, id, seq, updated_at, device, deleted, schema, payload FROM records \
         WHERE account_id = ?1 ORDER BY collection, seq",
    )?;
    let rows = statement.query_map([account], |row| {
        Ok((
            row.get::<_, String>(0)?,
            StoredRecord {
                id: row.get(1)?,
                seq: from_db(row.get(2)?),
                updated_at: from_db(row.get(3)?),
                device: row.get(4)?,
                deleted: row.get::<_, i64>(5)? != 0,
                schema: row.get::<_, i64>(6)? as u16,
                payload: row.get(7)?,
            },
        ))
    })?;
    Ok(rows.collect::<Result<_, _>>()?)
}
