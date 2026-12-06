//! Synced records: heads, pull, push with last-writer-wins, wipes, tombstone pruning (protocol 7).

use rusqlite::{Connection, OptionalExtension, Transaction, params};

use super::{db_int, from_db};
use crate::error::{ApiError, ApiResult};

/// The collections the server accepts (protocol 7.1).
pub const COLLECTIONS: [&str; 10] = [
    "bookmarks",
    "history",
    "passwords",
    "autofill",
    "settings",
    "tabs",
    "extensions",
    "reading_list",
    "collections",
    "annotations",
];

pub fn is_collection(name: &str) -> bool {
    COLLECTIONS.contains(&name)
}

/// What a record costs against the quota besides its payload.
pub const RECORD_OVERHEAD: u64 = 64;
/// The largest payload of one record.
pub const MAX_PAYLOAD: usize = 256 * 1024;
/// The most payload bytes a pull page carries.
pub const PULL_BYTES: usize = 4 * 1024 * 1024;
/// How far ahead of the server's clock a record's `updated_at` may be: one day.
pub const FUTURE_MILLIS: u64 = 24 * 3600 * 1000;

#[derive(Clone, Debug)]
pub struct Head {
    pub seq: u64,
    pub epoch: u64,
    pub horizon: u64,
}

fn head_of(tx: &Connection, account: &str, collection: &str) -> rusqlite::Result<Head> {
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        config::DatabaseLocation,
        db::Db,
        store::accounts::{self, tests::sample},
        util::random_id,
    };

    fn live(id: &str, updated_at: u64, fill: u8) -> Incoming {
        Incoming {
            id: id.to_owned(),
            updated_at,
            deleted: false,
            schema: 1,
            payload: vec![fill; 60],
        }
    }

    /// A deletion as a client sends it: sealed like any record, so it has a payload (smaller than the 60 bytes of
    /// the live records here).
    fn dead(id: &str, updated_at: u64) -> Incoming {
        Incoming {
            id: id.to_owned(),
            updated_at,
            deleted: true,
            schema: 1,
            payload: vec![9; 45],
        }
    }

    async fn account() -> (Db, String) {
        let db = Db::open(&DatabaseLocation::Memory).unwrap();
        let id = random_id();
        let copy = id.clone();
        db.run(move |conn| {
            let tx = conn.transaction()?;
            accounts::insert(&tx, &sample(&copy, "kim@example.com"))?;
            tx.commit()?;
            Ok(())
        })
        .await
        .unwrap();
        (db, id)
    }

    fn push_one(
        conn: &mut Connection,
        account: &str,
        collection: &str,
        device: &str,
        record: Incoming,
        quota: u64,
    ) -> ApiResult<Pushed> {
        push(
            conn,
            account,
            collection,
            device,
            vec![record],
            1_000,
            1_800_000_000_000,
            quota,
        )
    }

    const QUOTA: u64 = 10_000_000;

    #[tokio::test]
    async fn the_newest_write_wins_and_a_stale_one_is_said_to_be_stale() {
        let (db, account) = account().await;
        let id = random_id();
        db.run(move |conn| {
            let first = push_one(
                conn,
                &account,
                "bookmarks",
                "dev-a",
                live(&id, 100, 1),
                QUOTA,
            )?;
            assert_eq!(first.results[0].1, Outcome::Applied(1));
            // Older edit from another device: stale, and it says which version the server holds.
            let old = push_one(
                conn,
                &account,
                "bookmarks",
                "dev-b",
                live(&id, 99, 2),
                QUOTA,
            )?;
            assert_eq!(old.results[0].1, Outcome::Stale(1));
            // The same record again (a replay): stale, nothing changes.
            let replay = push_one(
                conn,
                &account,
                "bookmarks",
                "dev-a",
                live(&id, 100, 1),
                QUOTA,
            )?;
            assert_eq!(replay.results[0].1, Outcome::Stale(1));
            assert_eq!(replay.head, 1);
            // The same time from a device that sorts later wins the tie; the one that sorts earlier loses it.
            let tie_win = push_one(
                conn,
                &account,
                "bookmarks",
                "dev-b",
                live(&id, 100, 3),
                QUOTA,
            )?;
            assert_eq!(tie_win.results[0].1, Outcome::Applied(2));
            let tie_loss = push_one(
                conn,
                &account,
                "bookmarks",
                "dev-a",
                live(&id, 100, 4),
                QUOTA,
            )?;
            assert_eq!(tie_loss.results[0].1, Outcome::Stale(2));
            // A newer edit wins and gets a new seq.
            let newer = push_one(
                conn,
                &account,
                "bookmarks",
                "dev-a",
                live(&id, 200, 5),
                QUOTA,
            )?;
            assert_eq!(newer.results[0].1, Outcome::Applied(3));
            let page = pull(conn, &account, "bookmarks", 0, 500, None)?;
            assert_eq!(page.records.len(), 1);
            assert_eq!(page.records[0].payload, vec![5; 60]);
            assert_eq!(page.records[0].device, "dev-a");
            assert_eq!(page.head, 3);
            Ok(())
        })
        .await
        .unwrap();
    }

    #[tokio::test]
    async fn delete_against_edit_is_decided_by_time() {
        let (db, account) = account().await;
        let id = random_id();
        db.run(move |conn| {
            push_one(conn, &account, "history", "dev-a", live(&id, 100, 1), QUOTA)?;
            // A delete newer than the edit wins...
            let delete = push_one(conn, &account, "history", "dev-b", dead(&id, 150), QUOTA)?;
            assert_eq!(delete.results[0].1, Outcome::Applied(2));
            // ...an edit older than the delete does not bring it back...
            let late = push_one(conn, &account, "history", "dev-a", live(&id, 120, 2), QUOTA)?;
            assert_eq!(late.results[0].1, Outcome::Stale(2));
            // ...and an edit made after the delete does.
            let revive = push_one(conn, &account, "history", "dev-a", live(&id, 160, 3), QUOTA)?;
            assert_eq!(revive.results[0].1, Outcome::Applied(3));
            let page = pull(conn, &account, "history", 0, 500, None)?;
            assert!(!page.records[0].deleted);
            Ok(())
        })
        .await
        .unwrap();
    }

    #[tokio::test]
    async fn pulling_pages_in_seq_order_and_resumes_from_the_cursor() {
        let (db, account) = account().await;
        db.run(move |conn| {
            let ids: Vec<String> = (0..5).map(|_| random_id()).collect();
            let batch: Vec<Incoming> = ids.iter().map(|id| live(id, 10, 1)).collect();
            push(
                conn,
                &account,
                "settings",
                "dev-a",
                batch,
                1000,
                1_800_000_000_000,
                QUOTA,
            )?;
            let first = pull(conn, &account, "settings", 0, 2, None)?;
            assert_eq!(first.records.len(), 2);
            assert!(first.more);
            assert_eq!(first.next, 2);
            let second = pull(conn, &account, "settings", first.next, 2, None)?;
            assert_eq!(
                second.records.iter().map(|r| r.seq).collect::<Vec<_>>(),
                [3, 4]
            );
            let last = pull(conn, &account, "settings", second.next, 2, None)?;
            assert_eq!(last.records.len(), 1);
            assert!(!last.more);
            assert_eq!(last.next, 5);
            let nothing = pull(conn, &account, "settings", 5, 2, None)?;
            assert!(nothing.records.is_empty());
            assert_eq!(nothing.next, 5);
            assert_eq!(nothing.reset, None);
            Ok(())
        })
        .await
        .unwrap();
    }

    #[tokio::test]
    async fn a_batch_that_exceeds_the_quota_is_refused_whole_and_a_delete_is_always_welcome() {
        let (db, account) = account().await;
        db.run(move |conn| {
            let quota = 320; // room for two records of 60 + 64 bytes, not three
            let (a, b, c) = (random_id(), random_id(), random_id());
            push_one(conn, &account, "history", "d", live(&a, 1, 1), quota)?;
            push_one(conn, &account, "history", "d", live(&b, 1, 1), quota)?;
            let error =
                push_one(conn, &account, "history", "d", live(&c, 1, 1), quota).unwrap_err();
            assert_eq!(error.code, "quota_exceeded");
            // Nothing of the refused batch was stored.
            assert_eq!(
                pull(conn, &account, "history", 0, 500, None)?.records.len(),
                2
            );
            // A delete frees space and is accepted even at the limit.
            push_one(conn, &account, "history", "d", dead(&a, 5), quota)?;
            let (used, _) = accounts::usage(conn, &account, quota)?;
            assert_eq!(used, 124 + 45 + 64);
            // Even a deletion that weighs more than the record it replaces is accepted at the limit.
            let mut heavy = dead(&b, 6);
            heavy.payload = vec![9; 200];
            push_one(conn, &account, "history", "d", heavy, 124 + 45 + 64)?;
            // The deletions freed the room again.
            push_one(conn, &account, "history", "d", live(&c, 6, 1), 1_000)?;
            Ok(())
        })
        .await
        .unwrap();
    }

    #[tokio::test]
    async fn bad_records_are_rejected_one_by_one() {
        let (db, account) = account().await;
        db.run(move |conn| {
            let good = random_id();
            let mut tombstone_without_seal = dead(&random_id(), 1);
            tombstone_without_seal.payload = Vec::new();
            let mut tiny = live(&random_id(), 1, 1);
            tiny.payload = vec![1; 10];
            let mut no_schema = live(&random_id(), 1, 1);
            no_schema.schema = 0;
            let batch = vec![
                live("not an id", 1, 1),
                tombstone_without_seal,
                tiny,
                no_schema,
                live(&random_id(), 1_800_000_000_000 + FUTURE_MILLIS + 1, 1),
                live(&good, 1, 1),
            ];
            let pushed = push(
                conn,
                &account,
                "history",
                "d",
                batch,
                1000,
                1_800_000_000_000,
                QUOTA,
            )?;
            let reasons: Vec<_> = pushed.results.iter().map(|(_, o)| o.clone()).collect();
            assert_eq!(
                reasons,
                [
                    Outcome::Rejected("bad_id"),
                    Outcome::Rejected("bad_request"),
                    Outcome::Rejected("bad_request"),
                    Outcome::Rejected("bad_schema"),
                    Outcome::Rejected("bad_timestamp"),
                    Outcome::Applied(1)
                ]
            );
            assert_eq!(pushed.applied, 1);
            Ok(())
        })
        .await
        .unwrap();
    }

    #[tokio::test]
    async fn a_device_writes_only_its_own_tabs_record() {
        let (db, account) = account().await;
        db.run(move |conn| {
            let mine = random_id();
            let theirs = random_id();
            let own = push_one(conn, &account, "tabs", &mine, live(&mine, 1, 1), QUOTA)?;
            assert_eq!(own.results[0].1, Outcome::Applied(1));
            let other = push_one(conn, &account, "tabs", &mine, live(&theirs, 1, 1), QUOTA)?;
            assert_eq!(other.results[0].1, Outcome::Rejected("forbidden"));
            Ok(())
        })
        .await
        .unwrap();
    }

    #[tokio::test]
    async fn a_wipe_starts_the_devices_over_and_never_reuses_a_seq() {
        let (db, account) = account().await;
        db.run(move |conn| {
            let id = random_id();
            push_one(conn, &account, "bookmarks", "d", live(&id, 1, 1), QUOTA)?;
            push_one(conn, &account, "bookmarks", "d", live(&id, 2, 2), QUOTA)?;
            let tx = conn.transaction()?;
            let epoch = wipe(&tx, &account, "bookmarks")?;
            tx.commit()?;
            assert_eq!(epoch, 1);
            // A client that knew epoch 0 is told to upload again and gets the empty collection from the start.
            let page = pull(conn, &account, "bookmarks", 2, 500, Some(0))?;
            assert_eq!(page.reset, Some("wipe"));
            assert!(page.records.is_empty());
            assert_eq!(page.epoch, 1);
            // New writes continue the numbering.
            let again = push_one(conn, &account, "bookmarks", "d", live(&id, 3, 3), QUOTA)?;
            assert_eq!(again.results[0].1, Outcome::Applied(3));
            assert_eq!(accounts::usage(conn, &account, QUOTA)?.0, 124);
            Ok(())
        })
        .await
        .unwrap();
    }

    #[tokio::test]
    async fn old_tombstones_are_pruned_and_late_devices_are_told_to_reconcile() {
        let (db, account) = account().await;
        db.run(move |conn| {
            let (keep, gone) = (random_id(), random_id());
            push(
                conn,
                &account,
                "history",
                "d",
                vec![live(&keep, 10, 1), live(&gone, 10, 1)],
                1_000,
                1_800_000_000_000,
                QUOTA,
            )?;
            push(
                conn,
                &account,
                "history",
                "d",
                vec![dead(&gone, 20)],
                1_000,
                1_800_000_000_000,
                QUOTA,
            )?;
            // Not old enough yet.
            assert_eq!(prune_tombstones(conn, 900)?, 0);
            assert_eq!(prune_tombstones(conn, 2_000)?, 1);
            let page = pull(conn, &account, "history", 0, 500, None)?;
            assert_eq!(page.records.len(), 1);
            assert_eq!(page.records[0].id, keep);
            // A fresh device is not told anything; one whose cursor is before the pruned tombstone is.
            assert_eq!(page.reset, None);
            let late = pull(conn, &account, "history", 1, 500, None)?;
            assert_eq!(late.reset, Some("horizon"));
            // A device that has seen up to the pruned tombstone's seq (3) is fine.
            let current = pull(conn, &account, "history", 3, 500, None)?;
            assert_eq!(current.reset, None);
            assert_eq!(accounts::usage(conn, &account, QUOTA)?.0, 124);
            Ok(())
        })
        .await
        .unwrap();
    }

    #[tokio::test]
    async fn the_collections_are_a_closed_list() {
        assert!(is_collection("bookmarks"));
        assert!(is_collection("reading_list"));
        assert!(!is_collection("cards"));
        assert!(!is_collection("../etc"));
        assert_eq!(COLLECTIONS.len(), 10);
    }
}
