//! Devices.

use rusqlite::{Connection, OptionalExtension, Row, Transaction, params};

use super::{db_int, from_db, records};
use crate::error::ApiResult;

#[derive(Clone, Debug)]
pub struct DeviceRow {
    pub id: String,
    pub account_id: String,
    pub name: String,
    pub platform: String,
    pub public_key: Vec<u8>,
    pub key_proof: Option<Vec<u8>>,
    pub created_at: u64,
    pub last_seen_at: u64,
    pub push_provider: Option<String>,
    pub push_token: Option<String>,
    /// Whether the device holds the account key (signed in with a password, made the keys, or was granted them). Only
    /// such a device gets the `sync`, `inbox`, `alias` and `relay` scopes.
    pub enrolled: bool,
}

const COLUMNS: &str = "id, account_id, name, platform, public_key, key_proof, created_at, last_seen_at, push_provider, push_token, enrolled";

fn read(row: &Row<'_>) -> rusqlite::Result<DeviceRow> {
    Ok(DeviceRow {
        id: row.get(0)?,
        account_id: row.get(1)?,
        name: row.get(2)?,
        platform: row.get(3)?,
        public_key: row.get(4)?,
        key_proof: row.get(5)?,
        created_at: from_db(row.get(6)?),
        last_seen_at: from_db(row.get(7)?),
        push_provider: row.get(8)?,
        push_token: row.get(9)?,
        enrolled: row.get::<_, i64>(10)? != 0,
    })
}

pub fn get(conn: &Connection, id: &str) -> ApiResult<Option<DeviceRow>> {
    Ok(conn
        .query_row(
            &format!("SELECT {COLUMNS} FROM devices WHERE id = ?1"),
            [id],
            read,
        )
        .optional()?)
}

pub fn in_account(conn: &Connection, account: &str, id: &str) -> ApiResult<Option<DeviceRow>> {
    Ok(conn
        .query_row(
            &format!("SELECT {COLUMNS} FROM devices WHERE id = ?1 AND account_id = ?2"),
            params![id, account],
            read,
        )
        .optional()?)
}

pub fn list(conn: &Connection, account: &str) -> ApiResult<Vec<DeviceRow>> {
    let mut statement = conn.prepare(&format!(
        "SELECT {COLUMNS} FROM devices WHERE account_id = ?1 ORDER BY created_at, id"
    ))?;
    let rows = statement.query_map([account], read)?;
    Ok(rows.collect::<Result<_, _>>()?)
}

pub fn count(conn: &Connection, account: &str) -> ApiResult<usize> {
    let count: i64 = conn.query_row(
        "SELECT COUNT(*) FROM devices WHERE account_id = ?1",
        [account],
        |row| row.get(0),
    )?;
    Ok(count as usize)
}

pub fn insert(tx: &Transaction<'_>, device: &DeviceRow) -> rusqlite::Result<()> {
    tx.execute(
        "INSERT INTO devices (id, account_id, name, platform, public_key, key_proof, created_at, last_seen_at, enrolled) \
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?7, ?8)",
        params![
            device.id,
            device.account_id,
            device.name,
            device.platform,
            device.public_key,
            device.key_proof,
            db_int(device.created_at),
            device.enrolled
        ],
    )?;
    Ok(())
}

/// A device that signs in again: its name, platform, last-seen time and (when given) its key proof are refreshed.
pub fn refresh_on_login(
    tx: &Transaction<'_>,
    id: &str,
    name: &str,
    platform: &str,
    key_proof: Option<&[u8]>,
    now: u64,
) -> rusqlite::Result<()> {
    tx.execute(
        "UPDATE devices SET name = ?2, platform = ?3, last_seen_at = ?4, \
         key_proof = COALESCE(?5, key_proof) WHERE id = ?1",
        params![id, name, platform, db_int(now), key_proof],
    )?;
    Ok(())
}

/// The device now holds the account key: with the key proof an enrolled device made for it (a grant), or none yet
/// (the device sets its own with `PATCH /v1/devices/{id}`).
pub fn enroll(tx: &Transaction<'_>, id: &str, proof: Option<&[u8]>) -> rusqlite::Result<()> {
    tx.execute(
        "UPDATE devices SET enrolled = 1, key_proof = COALESCE(?2, key_proof) WHERE id = ?1",
        params![id, proof],
    )?;
    Ok(())
}

pub fn set_proof(conn: &Connection, id: &str, proof: &[u8]) -> ApiResult<()> {
    conn.execute(
        "UPDATE devices SET key_proof = ?2 WHERE id = ?1",
        params![id, proof],
    )?;
    Ok(())
}

pub fn rename(conn: &Connection, id: &str, name: &str) -> ApiResult<()> {
    conn.execute(
        "UPDATE devices SET name = ?2 WHERE id = ?1",
        params![id, name],
    )?;
    Ok(())
}

pub fn touch(conn: &Connection, id: &str, now: u64) -> ApiResult<()> {
    conn.execute(
        "UPDATE devices SET last_seen_at = ?2 WHERE id = ?1 AND last_seen_at < ?2 - 60",
        params![id, db_int(now)],
    )?;
    Ok(())
}

pub fn set_push(
    conn: &Connection,
    id: &str,
    provider: Option<&str>,
    token: Option<&str>,
) -> ApiResult<()> {
    conn.execute(
        "UPDATE devices SET push_provider = ?2, push_token = ?3 WHERE id = ?1",
        params![id, provider, token],
    )?;
    Ok(())
}

/// What removing devices did to the synced data.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Removal {
    /// The devices that were removed.
    pub removed: Vec<String>,
    /// The head of `tabs`, when a removed device's open tabs were deleted from it (the other devices are nudged to
    /// notice).
    pub tabs_head: Option<u64>,
}

/// Removes devices of an account: their sessions and inbox go with them (cascade), and so do the open tabs they
/// shared (a tombstone, so other devices drop them too).
pub fn remove(tx: &Transaction<'_>, account: &str, ids: &[String]) -> ApiResult<Removal> {
    let mut removal = Removal::default();
    for id in ids {
        let deleted = tx.execute(
            "DELETE FROM devices WHERE id = ?1 AND account_id = ?2",
            params![id, account],
        )?;
        if deleted == 0 {
            continue;
        }
        removal.removed.push(id.clone());
        if let Some(head) = records::delete_tabs_of(tx, account, id)? {
            removal.tabs_head = Some(head);
        }
    }
    Ok(removal)
}

pub fn ids_except(conn: &Connection, account: &str, keep: Option<&str>) -> ApiResult<Vec<String>> {
    Ok(list(conn, account)?
        .into_iter()
        .map(|device| device.id)
        .filter(|id| Some(id.as_str()) != keep)
        .collect())
}
