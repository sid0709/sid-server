//! Writing records: last-writer-wins batches within the account quota.

use rusqlite::{Connection, OptionalExtension, params};

use super::{FUTURE_MILLIS, MAX_PAYLOAD, RECORD_OVERHEAD, heads::head_of};
use crate::{
    error::{ApiError, ApiResult},
    store::{db_int, from_db},
};

/// A record as a client sent it, already decoded.
#[derive(Clone, Debug)]
pub struct Incoming {
    pub id: String,
    pub updated_at: u64,
    pub deleted: bool,
    pub schema: u16,
    pub payload: Vec<u8>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    Applied(u64),
    Stale(u64),
    Rejected(&'static str),
}

#[derive(Debug)]
pub struct Pushed {
    pub results: Vec<(String, Outcome)>,
    pub head: u64,
    pub epoch: u64,
    pub used: u64,
    pub limit: u64,
    pub applied: usize,
}

/// Stores a batch from `device`. Last writer wins by `(updated_at, device)`; the whole batch is refused when it
/// would take the account over its quota (a batch that frees space is always accepted).
#[allow(clippy::too_many_arguments)]
pub fn push(
    conn: &mut Connection,
    account: &str,
    collection: &str,
    device: &str,
    incoming: Vec<Incoming>,
    now_secs: u64,
    now_millis: u64,
    default_quota: u64,
) -> ApiResult<Pushed> {
    let tx = conn.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
    let mut head = head_of(&tx, account, collection)?;
    let (used_before, limit) = super::accounts::usage(&tx, account, default_quota)?;
    let mut used = used_before;
    let mut results = Vec::with_capacity(incoming.len());
    let mut applied = 0usize;
    let mut live_applied = 0usize;

    for record in incoming {
        if let Some(reason) = reject(collection, device, &record, now_millis) {
            results.push((record.id, Outcome::Rejected(reason)));
            continue;
        }
        let existing: Option<(u64, String, u64, u64)> = tx
            .query_row(
                "SELECT updated_at, device, size, seq FROM records \
                 WHERE account_id = ?1 AND collection = ?2 AND id = ?3",
                params![account, collection, record.id],
                |row| {
                    Ok((
                        from_db(row.get(0)?),
                        row.get(1)?,
                        from_db(row.get(2)?),
                        from_db(row.get(3)?),
                    ))
                },
            )
            .optional()?;
        if let Some((updated_at, writer, _, seq)) = &existing
            && (record.updated_at, device) <= (*updated_at, writer.as_str())
        {
            results.push((record.id, Outcome::Stale(*seq)));
            continue;
        }
        head.seq += 1;
        let size = record.payload.len() as u64 + RECORD_OVERHEAD;
        let old_size = existing.as_ref().map_or(0, |(_, _, size, _)| *size);
        used = used + size - old_size.min(used + size);
        tx.execute(
            "INSERT INTO records (account_id, collection, id, seq, updated_at, device, deleted, schema, payload, size, server_time) \
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11) \
             ON CONFLICT (account_id, collection, id) DO UPDATE SET \
             seq = excluded.seq, updated_at = excluded.updated_at, device = excluded.device, \
             deleted = excluded.deleted, schema = excluded.schema, payload = excluded.payload, \
             size = excluded.size, server_time = excluded.server_time",
            params![
                account,
                collection,
                record.id,
                db_int(head.seq),
                db_int(record.updated_at),
                device,
                i64::from(record.deleted),
                record.schema,
                record.payload,
                db_int(size),
                db_int(now_secs),
            ],
        )?;
        applied += 1;
        live_applied += usize::from(!record.deleted);
        results.push((record.id, Outcome::Applied(head.seq)));
    }

    // A batch that only deletes is always welcome, even though a sealed deletion can weigh a little more than the
    // small record it replaces.
    if live_applied > 0 && used > used_before && used > limit {
        return Err(ApiError::quota_exceeded(used_before, limit));
    }
    if applied > 0 {
        tx.execute(
            "UPDATE heads SET seq = ?3 WHERE account_id = ?1 AND collection = ?2",
            params![account, collection, db_int(head.seq)],
        )?;
        tx.execute(
            "UPDATE accounts SET used_bytes = ?2 WHERE id = ?1",
            params![account, db_int(used)],
        )?;
    }
    tx.commit()?;
    Ok(Pushed {
        results,
        head: head.seq,
        epoch: head.epoch,
        used,
        limit,
        applied,
    })
}

/// Why a record is refused for itself (the rest of the batch is unaffected).
fn reject(
    collection: &str,
    device: &str,
    record: &Incoming,
    now_millis: u64,
) -> Option<&'static str> {
    if !crate::util::is_id(&record.id) {
        return Some("bad_id");
    }
    if record.schema == 0 {
        return Some("bad_schema");
    }
    if record.updated_at > now_millis + FUTURE_MILLIS {
        return Some("bad_timestamp");
    }
    // Every record, a deletion too, is sealed on the client: at least a format byte, a nonce and a tag.
    if record.payload.len() < 41 || record.payload.len() > MAX_PAYLOAD {
        return Some("bad_request");
    }
    if collection == "tabs" && record.id != device {
        return Some("forbidden");
    }
    None
}
