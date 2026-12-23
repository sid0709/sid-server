use rusqlite::Connection;

use super::*;
use crate::{
    config::DatabaseLocation,
    db::Db,
    error::ApiResult,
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
        let error = push_one(conn, &account, "history", "d", live(&c, 1, 1), quota).unwrap_err();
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
    assert!(is_collection("site_icons"));
    assert_eq!(COLLECTIONS.len(), 11);
}
