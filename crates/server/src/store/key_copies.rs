//! The sealed copies of account keys (`docs/federated-sign-in.md` 4.12).

use rusqlite::{Connection, OptionalExtension, params};

use super::db_int;

pub fn put(conn: &Connection, account: &str, sealed: &[u8], now: u64) -> rusqlite::Result<()> {
    conn.execute(
        "INSERT INTO key_copies (account_id, sealed, stored_at) VALUES (?1, ?2, ?3) \
         ON CONFLICT (account_id) DO UPDATE SET sealed = excluded.sealed, stored_at = excluded.stored_at",
        params![account, sealed, db_int(now)],
    )?;
    Ok(())
}

pub fn get(conn: &Connection, account: &str) -> rusqlite::Result<Option<Vec<u8>>> {
    conn.query_row(
        "SELECT sealed FROM key_copies WHERE account_id = ?1",
        [account],
        |row| row.get(0),
    )
    .optional()
}

pub fn delete(conn: &Connection, account: &str) -> rusqlite::Result<()> {
    conn.execute("DELETE FROM key_copies WHERE account_id = ?1", [account])?;
    Ok(())
}
