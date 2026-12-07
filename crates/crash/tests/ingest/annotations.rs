//! Annotations are charged against the storage cap, control characters are priced, and the report count is capped.

use super::*;

/// An upload of the tiniest valid dump with `count` annotations of `size` bytes each.
async fn upload_with_annotations(
    addr: std::net::SocketAddr,
    count: usize,
    size: usize,
    byte: u8,
) -> Reply {
    let mut body = Vec::new();
    for n in 0..count {
        body.extend_from_slice(
            format!("--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"a{n:03}\"\r\n\r\n")
                .as_bytes(),
        );
        body.extend(std::iter::repeat_n(byte, size));
        body.extend_from_slice(b"\r\n");
    }
    body.extend_from_slice(
        format!("--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"upload_file_minidump\"; filename=\"a.dmp\"\r\n\r\n").as_bytes(),
    );
    body.extend_from_slice(&header_only_dump());
    body.extend_from_slice(format!("\r\n--{BOUNDARY}--\r\n").as_bytes());
    post(
        addr,
        &format!("/submit?key={KEY}"),
        &[("Content-Type", &content_type())],
        &body,
    )
    .await
}

fn size_on_disk(dir: &Path, names: &[&str]) -> u64 {
    names
        .iter()
        .map(|name| std::fs::metadata(dir.join(name)).map_or(0, |meta| meta.len()))
        .sum()
}

#[tokio::test]
async fn identical_tiny_dumps_with_large_annotations_still_fill_the_storage_cap() {
    // The dump is 32 bytes and every report has the same one (one file), but each report keeps
    // about 12 KiB of annotations: that is what grows the database, and what the cap counts.
    let cap = 200 * 1024;
    let app = start_with(|config| config.max_storage = cap).await;
    let addr = app.addr;
    let mut accepted = 0;
    let mut refused = None;
    for _ in 0..40 {
        let reply = upload_with_annotations(addr, 15, 4096, b'x').await;
        match reply.status {
            200 => accepted += 1,
            503 => {
                refused = Some(error_code(&reply));
                break;
            }
            other => panic!("{other}: {}", reply.text()),
        }
    }
    assert_eq!(
        refused.as_deref(),
        Some("storage_full"),
        "after {accepted} reports"
    );
    assert!(
        (10..=20).contains(&accepted),
        "{accepted} reports fit in 200 KiB"
    );
    let stats = admin_get(addr, "/admin/stats").await.json();
    let stored = stats["stored_bytes"].as_u64().unwrap();
    assert!(stored <= cap, "{stored}");
    assert!(
        stored >= accepted * 12_000,
        "annotations are counted: {stored} for {accepted} reports"
    );
    assert_eq!(stats["since_start"]["refused_storage"], 1);
    // What is on disk is of the order of what was counted, not many times it.
    let dir = app.stop().await;
    let on_disk = size_on_disk(dir.path(), &["crash.db", "crash.db-wal"]);
    assert!(
        on_disk < 4 * cap,
        "{on_disk} bytes of database for a cap of {cap}"
    );
}

#[tokio::test]
async fn control_characters_cost_what_they_cost_as_json_and_never_more_than_the_cap_of_the_annotations()
 {
    let app = start().await;
    let addr = app.addr;
    // 15 annotations of 4096 bytes of U+0001: 6 bytes each once written as JSON.
    let reply = upload_with_annotations(addr, 15, 4096, 1).await;
    assert_eq!(reply.status, 200, "{}", reply.text());
    let id = reply.text();
    let detail = admin_get(addr, &format!("/admin/reports/{id}"))
        .await
        .json();
    assert!(
        detail["annotations"].as_object().unwrap().is_empty(),
        "none of them fits as written: {} annotations kept",
        detail["annotations"].as_object().unwrap().len()
    );
    // Plain text of the same size is kept up to the bound.
    let plain = upload_with_annotations(addr, 15, 4096, b'x').await;
    let detail = admin_get(addr, &format!("/admin/reports/{}", plain.text()))
        .await
        .json();
    assert_eq!(detail["annotations"].as_object().unwrap().len(), 3);
    let dir = app.stop().await;
    let db = sid_svc::rusqlite::Connection::open(dir.path().join("crash.db")).unwrap();
    let largest: i64 = db
        .query_row(
            "SELECT MAX(LENGTH(CAST(annotations AS BLOB))) FROM reports",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert!(largest <= 16 * 1024, "{largest}");
}

#[tokio::test]
async fn the_number_of_reports_is_capped_too() {
    let app = start_with(|config| config.max_reports = 3).await;
    let addr = app.addr;
    for n in 0..3 {
        assert_eq!(upload(addr, &windows_dump(n), KEY).await.status, 200);
    }
    let full = upload(addr, &windows_dump(3), KEY).await;
    assert_eq!(
        (full.status, error_code(&full).as_str()),
        (503, "reports_full")
    );
    assert_eq!(full.header("retry-after"), Some("3600"));
    let stats = admin_get(addr, "/admin/stats").await.json();
    assert_eq!(stats["reports"], 3);
    assert_eq!(stats["max_reports"], 3);
    assert_eq!(stats["since_start"]["refused_storage"], 1);

    // A deleted report makes room.
    let first = admin_get(addr, "/admin/reports").await.json()["reports"][2]["id"]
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
    assert_eq!(upload(addr, &windows_dump(4), KEY).await.status, 200);
    assert_eq!(upload(addr, &windows_dump(5), KEY).await.status, 503);
    app.stop().await;
}
