//! The disk budget, uploads received at once, stalled uploads, old reports, and what a restart keeps.

use super::*;

#[tokio::test]
async fn a_full_disk_budget_answers_503_and_counts_it() {
    let app = start_with(|config| {
        config.max_dump = 4096;
        config.max_storage = 7000;
    })
    .await;
    let addr = app.addr;
    // Dumps of about 2000 bytes, and about 800 more for each report's row and annotations: two
    // fit in 7000, a third does not.
    assert_eq!(upload(addr, &windows_dump(0), KEY).await.status, 200);
    assert_eq!(upload(addr, &windows_dump(1), KEY).await.status, 200);
    let full = upload(addr, &windows_dump(2), KEY).await;
    assert_eq!(
        (full.status, error_code(&full).as_str()),
        (503, "storage_full")
    );
    assert_eq!(full.header("retry-after"), Some("3600"));
    let stats = admin_get(addr, "/admin/stats").await.json();
    assert_eq!(stats["since_start"]["refused_storage"], 1);
    assert!(stats["stored_bytes"].as_u64().unwrap() > 5000);

    // Deleting makes room again.
    let first = admin_get(addr, "/admin/reports").await.json()["reports"][1]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let (name, value) = bearer();
    assert_eq!(
        send(
            addr,
            "DELETE",
            &format!("/admin/reports/{first}"),
            &[(name, value.as_str())],
            b""
        )
        .await
        .status,
        204
    );
    assert_eq!(upload(addr, &windows_dump(3), KEY).await.status, 200);
    app.stop().await;
}

#[tokio::test]
async fn only_so_many_uploads_are_received_at_once() {
    let app = start_with(|config| config.max_concurrent_uploads = 1).await;
    let addr = app.addr;
    let slow = open_partial(addr, &format!("/submit?key={KEY}"), 5000, &[b'x'; 100]).await;
    tokio::time::sleep(Duration::from_millis(300)).await;

    let busy = upload(addr, &windows_dump(0), KEY).await;
    assert_eq!((busy.status, error_code(&busy).as_str()), (503, "busy"));
    assert!(busy.header("retry-after").is_some());

    // Hanging up frees the place.
    drop(slow);
    let mut accepted = false;
    for _ in 0..50 {
        if upload(addr, &windows_dump(1), KEY).await.status == 200 {
            accepted = true;
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    assert!(accepted, "the place was freed when the slow client left");
    app.stop().await;
}

#[tokio::test]
async fn an_upload_that_stalls_is_dropped_with_a_408() {
    let app = start_with(|config| config.body_idle_timeout = Duration::from_millis(300)).await;
    let mut stream =
        open_partial(app.addr, &format!("/submit?key={KEY}"), 5000, &[b'x'; 100]).await;
    let reply = read_reply(&mut stream).await;
    assert_eq!(
        (reply.status, error_code(&reply).as_str()),
        (408, "timeout")
    );
    // The service is fine afterwards.
    assert_eq!(upload(app.addr, &windows_dump(0), KEY).await.status, 200);
    app.stop().await;
}

#[tokio::test]
async fn old_reports_are_removed_when_the_service_starts() {
    let app = start().await;
    let dump = windows_dump(0);
    let kept = windows_dump(1);
    assert_eq!(upload(app.addr, &dump, KEY).await.status, 200);
    assert_eq!(upload(app.addr, &kept, KEY).await.status, 200);
    let old_id = admin_get(app.addr, "/admin/reports").await.json()["reports"][1]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let dir = app.stop().await;

    // The first of the two is made 100 days older than the 90 days of retention.
    let db = sid_svc::rusqlite::Connection::open(dir.path().join("crash.db")).unwrap();
    db.execute(
        "UPDATE reports SET received_at = received_at - ?1 WHERE id = ?2",
        sid_svc::rusqlite::params![100 * 86_400, old_id],
    )
    .unwrap();
    drop(db);

    let app = start_in(dir, |_| {}).await;
    let mut ids = Vec::new();
    for _ in 0..50 {
        let listing = admin_get(app.addr, "/admin/reports").await.json();
        ids = listing["reports"]
            .as_array()
            .unwrap()
            .iter()
            .map(|r| r["id"].as_str().unwrap().to_owned())
            .collect();
        if ids.len() == 1 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    assert_eq!(ids.len(), 1);
    assert!(!ids.contains(&old_id));
    let old_file = dump_file(app.data_dir(), &dump);
    let kept_file = dump_file(app.data_dir(), &kept);
    assert!(kept_file.exists());
    assert!(!old_file.exists(), "the old report's dump went with it");
    app.stop().await;
}

#[tokio::test]
async fn dumps_that_are_not_crashes_or_not_readable_are_kept_and_grouped_apart() {
    let app = start().await;
    let addr = app.addr;
    let ct = content_type();
    let url = format!("/submit?key={KEY}");
    for dump in [header_only_dump(), bogus_dump()] {
        let reply = post(
            addr,
            &url,
            &[("Content-Type", &ct)],
            &multipart(&crashpad_fields(), Some(&dump)),
        )
        .await;
        assert_eq!(reply.status, 200, "{}", reply.text());
    }
    let mac = crash_dump(&DumpSpec::mac_bad_access(), 0);
    assert_eq!(upload(addr, &mac, KEY).await.status, 200);
    let groups = admin_get(addr, "/admin/groups").await.json();
    let mut signatures: Vec<String> = groups["groups"]
        .as_array()
        .unwrap()
        .iter()
        .map(|group| group["signature_text"].as_str().unwrap().to_owned())
        .collect();
    signatures.sort();
    assert_eq!(
        signatures,
        [
            "EXC_BAD_ACCESS / KERN_INVALID_ADDRESS | libcef.dylib+0x2468",
            "no-exception",
            "unparsed"
        ]
    );
    let filtered = admin_get(addr, "/admin/reports?signature=unparsed")
        .await
        .json();
    assert_eq!(filtered["reports"].as_array().unwrap().len(), 1);
    app.stop().await;
}

#[tokio::test]
async fn uploads_survive_a_restart_with_the_same_install_hash() {
    let app = start().await;
    let first = upload(app.addr, &windows_dump(0), KEY).await;
    assert_eq!(first.status, 200);
    let hash_before = admin_get(app.addr, &format!("/admin/reports/{}", first.text()))
        .await
        .json()["client_hash"]
        .as_str()
        .unwrap()
        .to_owned();
    let dir = app.stop().await;
    let app = start_in(dir, |_| {}).await;
    let second = upload(app.addr, &windows_dump(1), KEY).await;
    assert_eq!(second.status, 200);
    let hash_after = admin_get(app.addr, &format!("/admin/reports/{}", second.text()))
        .await
        .json()["client_hash"]
        .as_str()
        .unwrap()
        .to_owned();
    assert_eq!(
        hash_before, hash_after,
        "the same install keeps its hash across restarts"
    );
    let groups = admin_get(app.addr, "/admin/groups").await.json();
    assert_eq!(groups["groups"][0]["installs"], 1);
    app.stop().await;
}
