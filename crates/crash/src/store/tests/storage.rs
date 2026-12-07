//! Dump files and the rows next to them.

use super::*;

#[tokio::test]
async fn a_dump_is_stored_once_under_its_hash_and_the_row_reads_back() {
    let (dir, store) = fresh();
    let dump = b"MDMP-first-dump-with-some-bytes-in-it";
    store
        .insert(report("0000000000000001", dump, 100), put(dump))
        .await
        .unwrap();
    let sha = sha256_hex(dump);
    let path = dir
        .path()
        .join("dumps")
        .join(&sha[0..2])
        .join(&sha[2..4])
        .join(format!("{sha}.dmp"));
    assert_eq!(fs::read(&path).unwrap(), dump);
    assert_eq!(store.stored_bytes(), dump.len() as u64 + row());

    let detail = store.get("0000000000000001").await.unwrap().unwrap();
    assert_eq!(detail.summary.product, "Sid");
    assert_eq!(detail.sha256, sha);
    assert_eq!(detail.annotations["prod"], "Sid");
    assert!(store.get("ffffffffffffffff").await.unwrap().is_none());
    assert_eq!(
        store.read_dump("0000000000000001").await.unwrap().unwrap(),
        dump
    );
    assert!(store.read_dump("ffffffffffffffff").await.unwrap().is_none());

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(
            fs::metadata(&path).unwrap().permissions().mode() & 0o777,
            0o600
        );
    }
}

#[tokio::test]
async fn identical_dumps_share_a_file_that_goes_with_the_last_report() {
    let (dir, store) = fresh();
    let dump = b"MDMP-shared-dump-bytes-0123456789";
    store
        .insert(report("0000000000000001", dump, 100), put(dump))
        .await
        .unwrap();
    store
        .insert(report("0000000000000002", dump, 101), put(dump))
        .await
        .unwrap();
    assert_eq!(files_in(&dir.path().join("dumps")).len(), 1);
    assert_eq!(
        store.stored_bytes(),
        dump.len() as u64 + 2 * row(),
        "the dump counted once, each row once"
    );
    assert_eq!(store.count().await.unwrap(), 2);

    assert!(store.delete("0000000000000001").await.unwrap());
    assert_eq!(
        files_in(&dir.path().join("dumps")).len(),
        1,
        "the other report still needs it"
    );
    assert!(store.read_dump("0000000000000002").await.unwrap().is_some());
    assert!(store.delete("0000000000000002").await.unwrap());
    assert!(files_in(&dir.path().join("dumps")).is_empty());
    assert_eq!(store.stored_bytes(), 0);
    assert_eq!(store.report_count(), 0);
    assert!(!store.delete("0000000000000002").await.unwrap());
    // The empty hash directories are gone too.
    assert!(
        fs::read_dir(dir.path().join("dumps"))
            .unwrap()
            .next()
            .is_none()
    );
}

#[tokio::test]
async fn a_duplicate_id_leaves_no_new_file_behind() {
    let (dir, store) = fresh();
    store
        .insert(
            report("0000000000000001", b"MDMP-one-0123456789", 1),
            put(b"MDMP-one-0123456789"),
        )
        .await
        .unwrap();
    let again = store
        .insert(
            report("0000000000000001", b"MDMP-two-0123456789", 2),
            put(b"MDMP-two-0123456789"),
        )
        .await;
    assert!(again.is_err());
    assert_eq!(files_in(&dir.path().join("dumps")).len(), 1);
    assert_eq!(
        store.stored_bytes(),
        b"MDMP-one-0123456789".len() as u64 + row()
    );
}
