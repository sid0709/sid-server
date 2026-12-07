//! What a stored upload looks like: the list, the download, identical dumps and gzip bodies.

use super::*;

#[tokio::test]
async fn a_crashpad_upload_is_stored_grouped_listed_downloaded_and_deleted() {
    let app = start().await;
    let addr = app.addr;
    let dump = windows_dump(3000);

    let reply = upload(addr, &dump, KEY).await;
    assert_eq!(reply.status, 200, "{}", reply.text());
    assert!(
        reply
            .header("content-type")
            .unwrap()
            .starts_with("text/plain")
    );
    let id = reply.text();
    assert_eq!(id.len(), 16);
    assert!(
        id.bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    );
    let file = dump_file(app.data_dir(), &dump);
    assert_eq!(std::fs::read(&file).unwrap(), dump);

    let listing = admin_get(addr, "/admin/reports").await;
    assert_eq!(listing.status, 200);
    assert_eq!(listing.header("cache-control"), Some("no-store"));
    let listing = listing.json();
    let reports = listing["reports"].as_array().unwrap();
    assert_eq!(reports.len(), 1);
    let report = &reports[0];
    assert_eq!(report["id"], id.as_str());
    assert_eq!(report["product"], "Sid");
    assert_eq!(report["version"], "2.0.0");
    assert_eq!(report["platform"], "Mac OS X");
    assert_eq!(report["process_type"], "browser");
    assert_eq!(report["channel"], "stable");
    assert_eq!(report["key_label"], "macos");
    assert_eq!(report["size"], dump.len());
    assert_eq!(
        report["signature_text"],
        "EXCEPTION_ACCESS_VIOLATION_READ | chrome_elf.dll+0x1a2b3c"
    );
    assert!(listing["next_before"].is_null());

    // The detail has every annotation but the install's own id, which is only hashed.
    let detail = admin_get(addr, &format!("/admin/reports/{id}"))
        .await
        .json();
    assert_eq!(detail["sha256"], format!("{:x}", Sha256::digest(&dump)));
    assert_eq!(detail["annotations"]["prod"], "Sid");
    assert_eq!(detail["annotations"]["switch-2"], "--lang=ko");
    assert!(detail["annotations"].get("guid").is_none());
    assert!(detail["annotations"].get("sid_key").is_none());
    let client_hash = detail["client_hash"].as_str().unwrap();
    assert_eq!(client_hash.len(), 16);
    assert!(
        !detail.to_string().contains("e5f2c1d0"),
        "the install id is not stored"
    );

    // Groups: the same crash from the same install, then from another install.
    let again = upload(addr, &windows_dump(3001), KEY).await;
    assert_eq!(again.status, 200);
    let body = multipart(
        &crashpad_fields()
            .into_iter()
            .map(|(name, value)| {
                if name == "guid" {
                    (name, "00000000-other-install")
                } else {
                    (name, value)
                }
            })
            .collect::<Vec<_>>(),
        Some(&windows_dump(3002)),
    );
    let third = post(
        addr,
        &format!("/submit?key={KEY}"),
        &[("Content-Type", &content_type())],
        &body,
    )
    .await;
    assert_eq!(third.status, 200);
    let groups = admin_get(addr, "/admin/groups").await.json();
    let groups = groups["groups"].as_array().unwrap();
    assert_eq!(groups.len(), 1, "one crash, one group");
    assert_eq!(groups[0]["count"], 3);
    assert_eq!(groups[0]["installs"], 2);
    assert_eq!(groups[0]["versions"][0], "2.0.0");

    // The filters and the page cursor.
    let page = admin_get(addr, "/admin/reports?limit=2").await.json();
    assert_eq!(page["reports"].as_array().unwrap().len(), 2);
    let cursor = page["next_before"].as_i64().unwrap();
    let rest = admin_get(addr, &format!("/admin/reports?limit=2&before={cursor}"))
        .await
        .json();
    assert_eq!(rest["reports"].as_array().unwrap().len(), 1);
    assert_eq!(
        rest["reports"][0]["id"],
        id.as_str(),
        "the oldest comes last"
    );
    let none = admin_get(addr, "/admin/reports?version=9.9.9").await.json();
    assert!(none["reports"].as_array().unwrap().is_empty());
    assert_eq!(
        admin_get(addr, "/admin/reports?limit=abc").await.status,
        400
    );

    // Download.
    let download = admin_get(addr, &format!("/admin/reports/{id}/minidump")).await;
    assert_eq!(download.status, 200);
    assert_eq!(download.body, dump);
    assert_eq!(
        download.header("content-type"),
        Some("application/octet-stream")
    );
    assert_eq!(
        download.header("content-disposition"),
        Some(format!("attachment; filename=\"{id}.dmp\"").as_str())
    );
    assert_eq!(download.header("x-content-type-options"), Some("nosniff"));

    // The page.
    let page = admin_get(addr, "/admin").await;
    assert_eq!(page.status, 200);
    assert!(
        page.header("content-type")
            .unwrap()
            .starts_with("text/html")
    );
    assert!(
        page.header("content-security-policy")
            .unwrap()
            .contains("default-src 'none'")
    );
    let html = page.text();
    assert!(html.contains("Sid crash reports") && html.contains(&id));
    assert!(html.contains("chrome_elf.dll+0x1a2b3c"));
    assert!(!html.contains("<script"));

    let stats = admin_get(addr, "/admin/stats").await.json();
    assert_eq!(stats["reports"], 3);
    assert_eq!(stats["since_start"]["accepted"], 3);

    // Delete.
    let (name, value) = bearer();
    let deleted = send(
        addr,
        "DELETE",
        &format!("/admin/reports/{id}"),
        &[(name, value.as_str())],
        b"",
    )
    .await;
    assert_eq!(deleted.status, 204);
    assert_eq!(
        admin_get(addr, &format!("/admin/reports/{id}"))
            .await
            .status,
        404
    );
    assert!(!file.exists(), "no other report shared the dump");
    let repeated = send(
        addr,
        "DELETE",
        &format!("/admin/reports/{id}"),
        &[(name, value.as_str())],
        b"",
    )
    .await;
    assert_eq!(repeated.status, 404);
    assert_eq!(
        admin_get(addr, "/admin/reports/not-an-id").await.status,
        404
    );
    assert_eq!(
        admin_get(addr, "/admin/reports/..%2f..%2fetc").await.status,
        404
    );
    app.stop().await;
}

#[tokio::test]
async fn identical_dumps_from_two_installs_share_one_file() {
    let app = start().await;
    let dump = windows_dump(100);
    let first = upload(app.addr, &dump, KEY).await;
    let second = upload(app.addr, &dump, WINDOWS_KEY).await;
    assert_eq!((first.status, second.status), (200, 200));
    assert_ne!(first.text(), second.text());
    assert_eq!(all_files(&app.data_dir().join("dumps")).len(), 1);
    let (name, value) = bearer();
    let labels = admin_get(app.addr, "/admin/reports").await.json();
    let labels: Vec<&str> = labels["reports"]
        .as_array()
        .unwrap()
        .iter()
        .map(|report| report["key_label"].as_str().unwrap())
        .collect();
    assert!(labels.contains(&"macos") && labels.contains(&"windows"));

    let one = send(
        app.addr,
        "DELETE",
        &format!("/admin/reports/{}", first.text()),
        &[(name, value.as_str())],
        b"",
    )
    .await;
    assert_eq!(one.status, 204);
    assert_eq!(
        all_files(&app.data_dir().join("dumps")).len(),
        1,
        "the other report still needs it"
    );
    let two = send(
        app.addr,
        "DELETE",
        &format!("/admin/reports/{}", second.text()),
        &[(name, value.as_str())],
        b"",
    )
    .await;
    assert_eq!(two.status, 204);
    assert!(all_files(&app.data_dir().join("dumps")).is_empty());
    app.stop().await;
}

#[tokio::test]
async fn gzip_bodies_are_accepted_and_bombs_and_junk_are_not() {
    let app = start_with(|config| config.max_dump = 64 * 1024).await;
    let addr = app.addr;
    let dump = windows_dump(500);
    let body = multipart(&crashpad_fields(), Some(&dump));
    let url = format!("/submit?key={KEY}");
    let ct = content_type();

    let packed = gzip(&body);
    assert!(packed.len() < body.len());
    let reply = post(
        addr,
        &url,
        &[("Content-Type", &ct), ("Content-Encoding", "gzip")],
        &packed,
    )
    .await;
    assert_eq!(reply.status, 200, "{}", reply.text());
    assert_eq!(
        std::fs::read(dump_file(app.data_dir(), &dump)).unwrap(),
        dump
    );

    // 3 MiB of zeros in a few kilobytes: past the limit once unpacked.
    let bomb = gzip(&vec![0u8; 3 << 20]);
    assert!(bomb.len() < 100_000, "{}", bomb.len());
    let reply = post(
        addr,
        &url,
        &[("Content-Type", &ct), ("Content-Encoding", "gzip")],
        &bomb,
    )
    .await;
    assert_eq!(
        (reply.status, error_code(&reply).as_str()),
        (413, "too_large")
    );

    let junk = post(
        addr,
        &url,
        &[("Content-Type", &ct), ("Content-Encoding", "gzip")],
        b"this is not gzip data",
    )
    .await;
    assert_eq!(
        (junk.status, error_code(&junk).as_str()),
        (400, "bad_encoding")
    );

    let brotli = post(
        addr,
        &url,
        &[("Content-Type", &ct), ("Content-Encoding", "br")],
        &body,
    )
    .await;
    assert_eq!(
        (brotli.status, error_code(&brotli).as_str()),
        (415, "unsupported_encoding")
    );
    let identity = post(
        addr,
        &url,
        &[("Content-Type", &ct), ("Content-Encoding", "identity")],
        &body,
    )
    .await;
    assert_eq!(identity.status, 200);
    app.stop().await;
}
