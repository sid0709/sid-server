//! Removing records: a device's `tabs` record, wipes and tombstone pruning.

use rusqlite::{Connection, OptionalExtension, Transaction, params};

use super::{COLLECTIONS, heads::head_of};
use crate::{error::ApiResult, store::db_int};

/// Deletes a removed device's `tabs` record. The server cannot make a tombstone (deletions are sealed with the account
/// key), so the other devices drop it when they notice that the device is gone from the device list. The head of
/// `tabs` when a record was removed, to nudge them.
pub fn delete_tabs_of(tx: &Transaction<'_>, account: &str, device: &str) -> ApiResult<Option<u64>> {
    let size: Option<i64> = tx
        .query_row(
            "SELECT size FROM records WHERE account_id = ?1 AND collection = 'tabs' AND id = ?2",
            params![account, device],
            |row| row.get(0),
        )
        .optional()?;
    let Some(size) = size else {
        return Ok(None);
    };
    tx.execute(
        "DELETE FROM records WHERE account_id = ?1 AND collection = 'tabs' AND id = ?2",
        params![account, device],
    )?;
    tx.execute(
        "UPDATE accounts SET used_bytes = CASE WHEN used_bytes > ?2 THEN used_bytes - ?2 ELSE 0 END WHERE id = ?1",
        params![account, size],
    )?;
    Ok(Some(head_of(tx, account, "tabs")?.seq))
}

/// Erases a collection. Its sequence numbers never go back; its epoch rises, so devices that had it start over.
pub fn wipe(tx: &Transaction<'_>, account: &str, collection: &str) -> ApiResult<u64> {
    head_of(tx, account, collection)?;
    tx.execute(
        "DELETE FROM records WHERE account_id = ?1 AND collection = ?2",
        params![account, collection],
    )?;
    tx.execute(
        "UPDATE heads SET epoch = epoch + 1, horizon = seq WHERE account_id = ?1 AND collection = ?2",
        params![account, collection],
    )?;
    recount(tx, account)?;
    Ok(head_of(tx, account, collection)?.epoch)
}

/// Erases every collection of the account.
pub fn wipe_all(tx: &Transaction<'_>, account: &str) -> ApiResult<()> {
    for collection in COLLECTIONS {
        wipe(tx, account, collection)?;
    }
    Ok(())
}

fn recount(tx: &Connection, account: &str) -> rusqlite::Result<()> {
    tx.execute(
        "UPDATE accounts SET used_bytes = \
         (SELECT COALESCE(SUM(size), 0) FROM records WHERE account_id = ?1) WHERE id = ?1",
        [account],
    )?;
    Ok(())
}

/// Removes tombstones written before `cutoff` and raises the horizon of the collections they were in.
pub fn prune_tombstones(conn: &mut Connection, cutoff: u64) -> ApiResult<usize> {
    let tx = conn.transaction()?;
    let groups: Vec<(String, String, i64)> = {
        let mut statement = tx.prepare(
            "SELECT account_id, collection, MAX(seq) FROM records \
             WHERE deleted = 1 AND server_time < ?1 GROUP BY account_id, collection",
        )?;
        statement
            .query_map([db_int(cutoff)], |row| {
                Ok((row.get(0)?, row.get(1)?, row.get(2)?))
            })?
            .collect::<Result<_, _>>()?
    };
    let mut removed = 0;
    for (account, collection, highest) in &groups {
        removed += tx.execute(
            "DELETE FROM records WHERE account_id = ?1 AND collection = ?2 AND deleted = 1 AND server_time < ?3",
            params![account, collection, db_int(cutoff)],
        )?;
        tx.execute(
            "UPDATE heads SET horizon = CASE WHEN horizon < ?3 THEN ?3 ELSE horizon END \
             WHERE account_id = ?1 AND collection = ?2",
            params![account, collection, highest],
        )?;
        recount(&tx, account)?;
    }
    tx.commit()?;
    Ok(removed)
}
