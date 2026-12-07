//! The retention sweep.

use super::*;

#[tokio::test]
async fn the_sweep_removes_old_reports_orphans_and_stale_temp_files_only() {
    let (dir, store) = fresh();
    let day = 86_400;
    let now = 1_800_000_000;
    let old = b"MDMP-old-dump-0123456789";
    let fresh = b"MDMP-fresh-dump-0123456789";
    let shared = b"MDMP-shared-0123456789-by-old-and-fresh";
    store
        .insert(report("0000000000000001", old, now - 100 * day), put(old))
        .await
        .unwrap();
    store
        .insert(report("0000000000000002", fresh, now - day), put(fresh))
        .await
        .unwrap();
    store
        .insert(
            report("0000000000000003", shared, now - 100 * day),
            put(shared),
        )
        .await
        .unwrap();
    store
        .insert(report("0000000000000004", shared, now - day), put(shared))
        .await
        .unwrap();

    // A file without a row (a crash between the file and the row) and temp files.
    let orphan_sha = sha256_hex(b"orphan");
    let orphan = dump_path(&dir.path().join("dumps"), &orphan_sha);
    fs::create_dir_all(orphan.parent().unwrap()).unwrap();
    fs::write(&orphan, b"orphan").unwrap();
    let stale_tmp = dir.path().join("tmp").join("stale.dmp");
    let fresh_tmp = dir.path().join("tmp").join("fresh.dmp");
    fs::write(&stale_tmp, b"x").unwrap();
    fs::write(&fresh_tmp, b"x").unwrap();
    let long_ago = SystemTime::now() - Duration::from_secs(3600);
    fs::File::options()
        .write(true)
        .open(&stale_tmp)
        .unwrap()
        .set_modified(long_ago)
        .unwrap();

    let swept = store
        .sweep(Duration::from_secs(90 * 86_400), now)
        .await
        .unwrap();
    assert_eq!(swept.reports_removed, 2);
    assert_eq!(
        swept.files_removed, 1,
        "only the dump nobody needs any more"
    );
    assert_eq!(swept.orphans_removed, 1);
    assert_eq!(swept.temp_removed, 1);
    assert!(!orphan.exists() && !stale_tmp.exists());
    assert!(fresh_tmp.exists());
    assert!(store.get("0000000000000001").await.unwrap().is_none());
    assert!(store.get("0000000000000004").await.unwrap().is_some());
    assert!(store.read_dump("0000000000000004").await.unwrap().is_some());
    assert!(store.read_dump("0000000000000002").await.unwrap().is_some());
    assert_eq!(files_in(&dir.path().join("dumps")).len(), 2);
    assert_eq!(
        store.stored_bytes(),
        (fresh.len() + shared.len()) as u64 + 2 * row()
    );
    // Nothing left to do the second time.
    assert_eq!(
        store
            .sweep(Duration::from_secs(90 * 86_400), now)
            .await
            .unwrap(),
        SweepReport::default()
    );
}

#[tokio::test]
async fn the_sweep_works_in_steps_of_a_bounded_size() {
    let (_dir, store) = fresh();
    let dump = b"MDMP-one-dump-for-1200-reports-0123456789";
    for n in 0..1200u64 {
        let mut r = report(&format!("{n:016}"), dump, 10);
        r.annotations = "{}".into();
        store.insert(r, put(dump)).await.unwrap();
    }
    // One call removes at most SWEEP_BATCH rows; the lock is free between calls.
    let step = |store: &Store| {
        let copy = store.clone();
        store
            .db
            .run_blocking(move |conn| copy.expire_batch(conn, 1_000))
            .unwrap()
    };
    let (first, second, third) = (step(&store), step(&store), step(&store));
    assert_eq!((first.rows, second.rows, third.rows), (500, 500, 200));
    assert_eq!(step(&store).rows, 0);
    assert_eq!(store.report_count(), 0);
    // The last step took the file with the last row.
    assert_eq!((first.files, second.files, third.files), (0, 0, 1));
    assert_eq!(store.stored_bytes(), 0);

    // And the whole sweep, with writers getting in between its steps.
    for n in 0..1200u64 {
        let mut r = report(&format!("{:016}", 5000 + n), dump, 10);
        r.annotations = "{}".into();
        store.insert(r, put(dump)).await.unwrap();
    }
    let sweeping = {
        let store = store.clone();
        tokio::spawn(async move { store.sweep(Duration::from_secs(60), 1_000).await })
    };
    for n in 0..30u64 {
        let mut r = report(
            &format!("{:016}", 9000 + n),
            b"MDMP-newer-0123456789-0123456789",
            990,
        );
        r.annotations = "{}".into();
        store
            .insert(r, put(b"MDMP-newer-0123456789-0123456789"))
            .await
            .unwrap();
    }
    let swept = sweeping.await.unwrap().unwrap();
    assert_eq!(swept.reports_removed, 1200);
    assert_eq!(store.report_count(), 30);
}
