//! The send-tab inbox (protocol 8).

use rusqlite::{Connection, OptionalExtension, Transaction, params};

use super::{db_int, from_db};
use crate::error::ApiResult;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Message {
    pub id: String,
    pub seq: u64,
    pub from: String,
    pub created_at: u64,
    pub payload: Vec<u8>,
}

pub fn pending(conn: &Connection, device: &str) -> ApiResult<usize> {
    let count: i64 = conn.query_row(
        "SELECT COUNT(*) FROM inbox WHERE device_id = ?1",
        [device],
        |row| row.get(0),
    )?;
    Ok(count as usize)
}

/// A message to store.
pub struct NewMessage<'a> {
    pub id: &'a str,
    pub account: &'a str,
    pub device: &'a str,
    pub from: &'a str,
    pub payload: &'a [u8],
    pub now: u64,
    pub expires_at: u64,
}

/// Stores a message; its `seq`.
pub fn insert(tx: &Transaction<'_>, message: &NewMessage<'_>) -> rusqlite::Result<u64> {
    tx.execute(
        "INSERT INTO inbox (id, account_id, device_id, from_device, payload, created_at, expires_at) \
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        params![
            message.id,
            message.account,
            message.device,
            message.from,
            message.payload,
            db_int(message.now),
            db_int(message.expires_at)
        ],
    )?;
    Ok(from_db(tx.last_insert_rowid()))
}

/// The messages of a device after `after`, oldest first; whether more follow.
pub fn list(
    conn: &Connection,
    device: &str,
    after: u64,
    limit: usize,
    now: u64,
) -> ApiResult<(Vec<Message>, bool)> {
    let mut statement = conn.prepare(
        "SELECT id, seq, from_device, created_at, payload FROM inbox \
         WHERE device_id = ?1 AND seq > ?2 AND expires_at > ?3 ORDER BY seq LIMIT ?4",
    )?;
    let rows = statement.query_map(
        params![device, db_int(after), db_int(now), db_int(limit as u64 + 1)],
        |row| {
            Ok(Message {
                id: row.get(0)?,
                seq: from_db(row.get(1)?),
                from: row.get(2)?,
                created_at: from_db(row.get(3)?),
                payload: row.get(4)?,
            })
        },
    )?;
    let mut messages: Vec<Message> = rows.collect::<Result<_, _>>()?;
    let more = messages.len() > limit;
    messages.truncate(limit);
    Ok((messages, more))
}

/// The newest `seq` in a device's inbox (0 when empty).
pub fn latest_seq(conn: &Connection, device: &str, now: u64) -> ApiResult<u64> {
    let seq: Option<i64> = conn
        .query_row(
            "SELECT MAX(seq) FROM inbox WHERE device_id = ?1 AND expires_at > ?2",
            params![device, db_int(now)],
            |row| row.get(0),
        )
        .optional()?
        .flatten();
    Ok(seq.map_or(0, from_db))
}

pub fn delete(conn: &Connection, device: &str, id: &str) -> ApiResult<bool> {
    Ok(conn.execute(
        "DELETE FROM inbox WHERE id = ?1 AND device_id = ?2",
        params![id, device],
    )? > 0)
}

pub fn prune(conn: &Connection, now: u64) -> ApiResult<usize> {
    Ok(conn.execute("DELETE FROM inbox WHERE expires_at <= ?1", [db_int(now)])?)
}

/// Everything pending for an account, for the export: `(device, message)`.
pub fn all(conn: &Connection, account: &str) -> ApiResult<Vec<(String, Message)>> {
    let mut statement = conn.prepare(
        "SELECT device_id, id, seq, from_device, created_at, payload FROM inbox WHERE account_id = ?1 ORDER BY seq",
    )?;
    let rows = statement.query_map([account], |row| {
        Ok((
            row.get::<_, String>(0)?,
            Message {
                id: row.get(1)?,
                seq: from_db(row.get(2)?),
                from: row.get(3)?,
                created_at: from_db(row.get(4)?),
                payload: row.get(5)?,
            },
        ))
    })?;
    Ok(rows.collect::<Result<_, _>>()?)
}
