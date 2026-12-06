//! Refresh tokens and one-time action tokens. Only SHA-256 of a token is stored.

use rusqlite::{Connection, OptionalExtension, Transaction, params};

use super::{db_int, from_db};
use crate::error::ApiResult;

#[derive(Clone, Debug)]
pub struct RefreshRow {
    pub family: String,
    pub device_id: String,
    pub account_id: String,
    pub expires_at: u64,
    pub used_at: Option<u64>,
}

pub fn insert_refresh(
    tx: &Transaction<'_>,
    hash: &[u8; 32],
    family: &str,
    device: &str,
    account: &str,
    now: u64,
    expires_at: u64,
) -> rusqlite::Result<()> {
    tx.execute(
        "INSERT INTO refresh_tokens (token_hash, family, device_id, account_id, created_at, expires_at) \
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        params![
            hash.as_slice(),
            family,
            device,
            account,
            db_int(now),
            db_int(expires_at)
        ],
    )?;
    Ok(())
}

pub fn find_refresh(conn: &Connection, hash: &[u8; 32]) -> ApiResult<Option<RefreshRow>> {
    Ok(conn
        .query_row(
            "SELECT family, device_id, account_id, expires_at, used_at FROM refresh_tokens WHERE token_hash = ?1",
            [hash.as_slice()],
            |row| {
                Ok(RefreshRow {
                    family: row.get(0)?,
                    device_id: row.get(1)?,
                    account_id: row.get(2)?,
                    expires_at: from_db(row.get(3)?),
                    used_at: row.get::<_, Option<i64>>(4)?.map(from_db),
                })
            },
        )
        .optional()?)
}

/// Marks a token as rotated (spent); the first use wins and later uses see `used_at`.
pub fn mark_used(tx: &Transaction<'_>, hash: &[u8; 32], now: u64) -> rusqlite::Result<()> {
    tx.execute(
        "UPDATE refresh_tokens SET used_at = ?2 WHERE token_hash = ?1 AND used_at IS NULL",
        params![hash.as_slice(), db_int(now)],
    )?;
    Ok(())
}

pub fn revoke_family(tx: &Transaction<'_>, family: &str) -> rusqlite::Result<()> {
    tx.execute("DELETE FROM refresh_tokens WHERE family = ?1", [family])?;
    Ok(())
}

pub fn revoke_device(tx: &Transaction<'_>, device: &str) -> rusqlite::Result<()> {
    tx.execute("DELETE FROM refresh_tokens WHERE device_id = ?1", [device])?;
    Ok(())
}

pub fn prune_refresh(conn: &Connection, now: u64) -> ApiResult<usize> {
    Ok(conn.execute(
        "DELETE FROM refresh_tokens WHERE expires_at < ?1",
        [db_int(now)],
    )?)
}

pub fn insert_action(
    tx: &Transaction<'_>,
    hash: &[u8; 32],
    account: &str,
    purpose: &str,
    expires_at: u64,
) -> rusqlite::Result<()> {
    tx.execute(
        "INSERT INTO action_tokens (token_hash, account_id, purpose, expires_at) VALUES (?1, ?2, ?3, ?4)",
        params![hash.as_slice(), account, purpose, db_int(expires_at)],
    )?;
    Ok(())
}

/// Spends a one-time token: the account it was made for, when it exists, has the purpose and has not expired.
pub fn take_action(
    tx: &Transaction<'_>,
    hash: &[u8; 32],
    purpose: &str,
    now: u64,
) -> rusqlite::Result<Option<String>> {
    let found: Option<(String, i64)> = tx
        .query_row(
            "SELECT account_id, expires_at FROM action_tokens WHERE token_hash = ?1 AND purpose = ?2",
            params![hash.as_slice(), purpose],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()?;
    let Some((account, expires_at)) = found else {
        return Ok(None);
    };
    tx.execute(
        "DELETE FROM action_tokens WHERE token_hash = ?1",
        [hash.as_slice()],
    )?;
    Ok((from_db(expires_at) > now).then_some(account))
}

pub fn prune_actions(conn: &Connection, now: u64) -> ApiResult<usize> {
    Ok(conn.execute(
        "DELETE FROM action_tokens WHERE expires_at < ?1",
        [db_int(now)],
    )?)
}
