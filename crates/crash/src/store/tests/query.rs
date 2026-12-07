//! Lists, groups, the client hash and reads while writing.

use super::*;

#[tokio::test]
async fn lists_page_newest_first_and_filter() {
    let (_dir, store) = fresh();
    for n in 1..=5u8 {
        let mut r = report(
            &format!("000000000000000{n}"),
            format!("MDMP-dump-number-{n}-xxxxxxxx").as_bytes(),
            100 + i64::from(n),
        );
        if n % 2 == 0 {
            r.version = "2.1.0".into();
            r.signature = "1111222233334444".into();
        }
        store
            .insert(r, put(format!("MDMP-dump-number-{n}-xxxxxxxx").as_bytes()))
            .await
            .unwrap();
    }
    let all = store.list(ListFilter::default()).await.unwrap();
    assert_eq!(
        all.iter().map(|r| r.id.as_str()).collect::<Vec<_>>(),
        [
            "0000000000000005",
            "0000000000000004",
            "0000000000000003",
            "0000000000000002",
            "0000000000000001"
        ]
    );
    let page = store
        .list(ListFilter {
            limit: 2,
            before: Some(all[1].seq),
            ..Default::default()
        })
        .await
        .unwrap();
    assert_eq!(
        page.iter().map(|r| r.id.as_str()).collect::<Vec<_>>(),
        ["0000000000000003", "0000000000000002"]
    );
    let by_version = store
        .list(ListFilter {
            version: Some("2.1.0".into()),
            ..Default::default()
        })
        .await
        .unwrap();
    assert_eq!(by_version.len(), 2);
    let by_signature = store
        .list(ListFilter {
            signature: Some("aaaabbbbccccdddd".into()),
            platform: Some("Mac OS X".into()),
            ..Default::default()
        })
        .await
        .unwrap();
    assert_eq!(by_signature.len(), 3);
    // A value that looks like SQL is only ever a value.
    let tricky = store
        .list(ListFilter {
            product: Some("x' OR '1'='1".into()),
            ..Default::default()
        })
        .await
        .unwrap();
    assert!(tricky.is_empty());
    assert_eq!(
        store
            .list(ListFilter {
                limit: 1000,
                ..Default::default()
            })
            .await
            .unwrap()
            .len(),
        5
    );
}

#[tokio::test]
async fn groups_count_reports_and_distinct_installs() {
    let (_dir, store) = fresh();
    // (number, time, install, version, signature)
    let rows = [
        (1, 100, "aaaaaaaaaaaaaaaa", "2.0.0", "aaaabbbbccccdddd"),
        (2, 200, "aaaaaaaaaaaaaaaa", "2.1.0", "aaaabbbbccccdddd"),
        (3, 300, "bbbbbbbbbbbbbbbb", "2.0.0", "aaaabbbbccccdddd"),
        (4, 150, "", "2.0.0", "9999999999999999"),
    ];
    for (n, at, install, version, signature) in rows {
        let dump = format!("MDMP-dump-{n}-xxxxxxxxxxxxxxxxxxxx");
        let mut r = report(&format!("{n:016}"), dump.as_bytes(), at);
        r.client_hash = install.into();
        r.version = version.into();
        r.signature = signature.into();
        store.insert(r, put(dump.as_bytes())).await.unwrap();
    }
    let groups = store.groups().await.unwrap();
    assert_eq!(groups.len(), 2);
    assert_eq!(groups[0].signature, "aaaabbbbccccdddd");
    assert_eq!((groups[0].count, groups[0].installs), (3, 2));
    assert_eq!((groups[0].first_seen, groups[0].last_seen), (100, 300));
    let mut versions = groups[0].versions.clone();
    versions.sort();
    assert_eq!(versions, ["2.0.0", "2.1.0"]);
    assert_eq!((groups[1].count, groups[1].installs), (1, 0));
}

#[tokio::test]
async fn the_client_hash_is_stable_per_store_and_hides_the_id() {
    let (dir, store) = fresh();
    let one = store.client_hash("0f1e2d3c-guid");
    assert_eq!(one.len(), 16);
    assert_eq!(one, store.client_hash("0f1e2d3c-guid"));
    assert_ne!(one, store.client_hash("another-guid"));
    assert!(!one.contains("guid"));
    drop(store);
    // The salt lives in the database, so a restart keeps the hashes.
    let reopened = Store::open(dir.path()).unwrap();
    assert_eq!(one, reopened.client_hash("0f1e2d3c-guid"));
    // Another database has another salt.
    let (_other_dir, other) = fresh();
    assert_ne!(one, other.client_hash("0f1e2d3c-guid"));
}

#[tokio::test]
async fn the_admin_reads_do_not_wait_for_a_write_in_progress() {
    let (_dir, store) = fresh();
    store
        .insert(
            report("0000000000000001", b"MDMP-reader-test-0123456789", 1),
            put(b"MDMP-reader-test-0123456789"),
        )
        .await
        .unwrap();
    // The writer connection is held for a second, as a long sweep step or upload would.
    let holder = {
        let store = store.clone();
        std::thread::spawn(move || {
            store
                .db
                .run_blocking(|_conn| std::thread::sleep(Duration::from_millis(1000)));
        })
    };
    std::thread::sleep(Duration::from_millis(100));
    let started = std::time::Instant::now();
    assert_eq!(store.groups().await.unwrap().len(), 1);
    assert!(store.get("0000000000000001").await.unwrap().is_some());
    assert_eq!(store.list(ListFilter::default()).await.unwrap().len(), 1);
    assert_eq!(store.count().await.unwrap(), 1);
    assert!(
        started.elapsed() < Duration::from_millis(600),
        "{:?}",
        started.elapsed()
    );
    holder.join().unwrap();
}

#[tokio::test]
async fn a_group_shows_the_plainest_text_of_its_reports() {
    let (_dir, store) = fresh();
    for (n, text) in [
        (1, "unparsed: a module record is larger than expected"),
        (2, "unparsed"),
        (3, "unparsed: more modules than expected"),
    ] {
        let dump = format!("MDMP-group-text-{n}-0123456789");
        let mut r = report(&format!("{n:016}"), dump.as_bytes(), n);
        r.signature = "unparsed".into();
        r.signature_text = text.into();
        store.insert(r, put(dump.as_bytes())).await.unwrap();
    }
    let groups = store.groups().await.unwrap();
    assert_eq!(groups.len(), 1);
    assert_eq!(groups[0].signature_text, "unparsed");
    assert_eq!(groups[0].count, 3);
}
