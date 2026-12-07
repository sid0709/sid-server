//! The storage cap's counters and the cost of a row.

use super::*;

#[tokio::test]
async fn opening_again_recounts_the_stored_bytes() {
    let (dir, store) = fresh();
    let dump = b"MDMP-persisted-0123456789";
    store
        .insert(report("0000000000000001", dump, 1), put(dump))
        .await
        .unwrap();
    drop(store);
    let reopened = Store::open(dir.path()).unwrap();
    assert_eq!(reopened.stored_bytes(), dump.len() as u64 + row());
    assert_eq!(reopened.report_count(), 1);
}

#[tokio::test]
async fn every_report_is_charged_for_its_annotations_and_the_counters_match_a_recount() {
    let (dir, store) = fresh();
    let dump = b"MDMP-shared-by-all-the-reports-0123456789";
    let mut expected = dump.len() as u64;
    for n in 1..=5u64 {
        let mut r = report(&format!("{n:016}"), dump, 100 + n as i64);
        r.annotations = format!("{{\"a\":\"{}\"}}", "x".repeat(1000 * n as usize));
        expected += r.row_bytes();
        store.insert(r, put(dump)).await.unwrap();
    }
    assert_eq!(store.stored_bytes(), expected);
    assert_eq!(store.report_count(), 5);
    assert!(
        store.stored_bytes() > 15_000 + 5 * ROW_OVERHEAD,
        "the annotations are charged"
    );

    // What was counted along the way is what a recount from the table gives.
    let recount = |store: &Store| {
        store
            .db
            .run_blocking(|conn| (stored_bytes(conn), row_count(conn)))
    };
    assert_eq!(
        recount(&store),
        (store.stored_bytes(), store.report_count())
    );
    assert!(store.delete(&format!("{:016}", 3)).await.unwrap());
    assert_eq!(
        recount(&store),
        (store.stored_bytes(), store.report_count())
    );
    assert_eq!(store.report_count(), 4);
    let swept = store.sweep(Duration::from_secs(10), 113).await.unwrap();
    assert_eq!(
        swept.reports_removed, 2,
        "the reports at 101 and 102 are older than 10 s"
    );
    assert_eq!(
        recount(&store),
        (store.stored_bytes(), store.report_count())
    );
    drop(store);
    let reopened = Store::open(dir.path()).unwrap();
    assert_eq!(reopened.report_count(), 2);
    assert_eq!(
        recount(&reopened),
        (reopened.stored_bytes(), reopened.report_count())
    );
}

#[tokio::test]
async fn the_charge_in_sql_is_the_charge_in_rust_for_text_of_any_width() {
    let (_dir, store) = fresh();
    let mut r = report("0000000000000001", b"MDMP-charge-test-0123456789", 1);
    r.annotations = r#"{"name":"h\u00e9llo \u2713 \ud83d\ude00"}"#.into();
    r.signature_text = "EXC_BAD_ACCESS | libcef+0x1 \u{2713}\u{1f600} h\u{e9}llo".into();
    r.product = "S\u{ef}d".into();
    r.key_label = "mac\u{f6}s".into();
    let charge = r.row_bytes();
    store
        .insert(r, put(b"MDMP-charge-test-0123456789"))
        .await
        .unwrap();
    let in_sql: u64 = store
        .db
        .run_blocking(|conn| {
            conn.query_row(
                &format!("SELECT {ROW_CHARGE_SQL} FROM reports"),
                [],
                |row| row.get::<_, i64>(0),
            )
        })
        .map(|total| total as u64)
        .unwrap();
    assert_eq!(in_sql, charge);
}
