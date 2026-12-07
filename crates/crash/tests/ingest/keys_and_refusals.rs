//! Where the ingest key may come from, and the uploads that are refused with the right status.

use super::*;

#[tokio::test]
async fn the_ingest_key_is_taken_from_the_url_a_header_or_the_form_and_wrong_ones_all_look_alike() {
    let app = start().await;
    let addr = app.addr;
    let dump = windows_dump(0);
    let ct = content_type();
    let plain = multipart(&crashpad_fields(), Some(&dump));

    let by_header = post(
        addr,
        "/submit",
        &[("Content-Type", &ct), ("X-Sid-Key", WINDOWS_KEY)],
        &plain,
    )
    .await;
    assert_eq!(by_header.status, 200);
    let mut fields = crashpad_fields();
    fields.push(("sid_key", KEY));
    let by_form = post(
        addr,
        "/submit",
        &[("Content-Type", &ct)],
        &multipart(&fields, Some(&windows_dump(1))),
    )
    .await;
    assert_eq!(by_form.status, 200, "{}", by_form.text());
    let escaped = post(
        addr,
        "/submit?x=1&key=sidmac-0123456789abcdef",
        &[("Content-Type", &ct)],
        &plain,
    )
    .await;
    assert_eq!(escaped.status, 200);
    for path in ["/", "/submit/"] {
        let reply = post(
            addr,
            &format!("{path}?key={KEY}"),
            &[("Content-Type", &ct)],
            &plain,
        )
        .await;
        assert_eq!(reply.status, 200, "{path}");
    }

    // The label of the key that was used is what is stored; the key never is.
    let listing = admin_get(addr, "/admin/reports?limit=200").await;
    assert!(!listing.text().contains(KEY) && !listing.text().contains(WINDOWS_KEY));
    let detail_ids: Vec<(String, String)> = listing.json()["reports"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| {
            (
                r["id"].as_str().unwrap().to_owned(),
                r["key_label"].as_str().unwrap().to_owned(),
            )
        })
        .collect();
    assert!(
        detail_ids
            .iter()
            .any(|(id, label)| *id == by_header.text() && label == "windows")
    );
    assert!(
        detail_ids
            .iter()
            .any(|(id, label)| *id == by_form.text() && label == "macos")
    );
    let stored = admin_get(addr, &format!("/admin/reports/{}", by_form.text()))
        .await
        .json();
    assert!(
        stored["annotations"].get("sid_key").is_none(),
        "the key is not an annotation"
    );

    // Missing, unknown, wrong in the form, and right-looking-but-longer keys: one answer.
    let none = post(addr, "/submit", &[("Content-Type", &ct)], &plain).await;
    let wrong = post(
        addr,
        "/submit?key=sidmac-0123456789abcdeX",
        &[("Content-Type", &ct)],
        &plain,
    )
    .await;
    let longer = post(
        addr,
        &format!("/submit?key={KEY}0"),
        &[("Content-Type", &ct)],
        &plain,
    )
    .await;
    let header_wrong = post(
        addr,
        "/submit",
        &[("Content-Type", &ct), ("X-Sid-Key", "nope")],
        &plain,
    )
    .await;
    let mut bad_form = crashpad_fields();
    bad_form.push(("sid_key", "wrong-key-wrong-key-wrong"));
    let form_wrong = post(
        addr,
        "/submit",
        &[("Content-Type", &ct)],
        &multipart(&bad_form, Some(&dump)),
    )
    .await;
    for reply in [&none, &wrong, &longer, &header_wrong, &form_wrong] {
        assert_eq!(reply.status, 401);
        assert_eq!(error_code(reply), "unauthorized");
        assert_eq!(reply.body, none.body, "the same body whatever was wrong");
        assert!(reply.header("www-authenticate").is_none());
    }
    app.stop().await;
}

#[tokio::test]
async fn bad_uploads_are_refused_with_the_right_status() {
    let app = start_with(|config| config.max_dump = 2048).await;
    let addr = app.addr;
    let url = format!("/submit?key={KEY}");
    let ct = content_type();
    let good_dump = windows_dump(0);

    let not_form = post(addr, &url, &[("Content-Type", "application/json")], b"{}").await;
    assert_eq!(
        (not_form.status, error_code(&not_form).as_str()),
        (415, "unsupported_media_type")
    );
    let no_boundary = post(addr, &url, &[("Content-Type", "multipart/form-data")], b"x").await;
    assert_eq!(no_boundary.status, 415);
    let no_type = post(addr, &url, &[], b"x").await;
    assert_eq!(no_type.status, 415);

    let no_dump = post(
        addr,
        &url,
        &[("Content-Type", &ct)],
        &multipart(&crashpad_fields(), None),
    )
    .await;
    assert_eq!(
        (no_dump.status, error_code(&no_dump).as_str()),
        (400, "no_minidump")
    );
    let not_a_dump = post(
        addr,
        &url,
        &[("Content-Type", &ct)],
        &multipart(&crashpad_fields(), Some(&[b'X'; 100])),
    )
    .await;
    assert_eq!(
        (not_a_dump.status, error_code(&not_a_dump).as_str()),
        (400, "not_a_minidump")
    );
    let too_short = post(
        addr,
        &url,
        &[("Content-Type", &ct)],
        &multipart(&[], Some(b"MDMP short")),
    )
    .await;
    assert_eq!(
        (too_short.status, error_code(&too_short).as_str()),
        (400, "not_a_minidump")
    );
    let mut two = multipart(&[], Some(&good_dump));
    two.truncate(two.len() - format!("--{BOUNDARY}--\r\n").len());
    two.extend_from_slice(&multipart(&[], Some(&good_dump)));
    let twice = post(addr, &url, &[("Content-Type", &ct)], &two).await;
    assert_eq!(
        (twice.status, error_code(&twice).as_str()),
        (400, "bad_multipart")
    );
    let broken = post(addr, &url, &[("Content-Type", &ct)], b"--nope\r\nbroken").await;
    assert_eq!(
        (broken.status, error_code(&broken).as_str()),
        (400, "bad_multipart")
    );

    // Larger than max_dump, though the body as a whole is within its room.
    let big_dump = crash_dump(&DumpSpec::windows_access_violation(), 5000);
    let too_big = post(
        addr,
        &url,
        &[("Content-Type", &ct)],
        &multipart(&crashpad_fields(), Some(&big_dump)),
    )
    .await;
    assert_eq!(
        (too_big.status, error_code(&too_big).as_str()),
        (413, "too_large")
    );
    // A body that announces more than any report may be: refused before it is read.
    let announced = send_head_only(addr, &url, &[("Content-Type", &ct)], 500_000_000).await;
    assert_eq!(
        (announced.status, error_code(&announced).as_str()),
        (413, "too_large")
    );

    let get = send(addr, "GET", "/submit", &[], b"").await;
    assert_eq!(get.status, 405);
    assert_eq!(
        send(addr, "GET", "/nothing-here", &[], b"").await.status,
        404
    );
    let health = send(addr, "GET", "/healthz", &[], b"").await;
    assert_eq!((health.status, health.text().as_str()), (200, "ok"));

    // Nothing of the above was kept.
    let listing = admin_get(addr, "/admin/reports").await.json();
    assert!(listing["reports"].as_array().unwrap().is_empty());
    assert!(all_files(&app.data_dir().join("dumps")).is_empty());
    let stats = admin_get(addr, "/admin/stats").await.json();
    assert!(stats["since_start"]["refused_invalid"].as_u64().unwrap() >= 8);
    app.stop().await;
}
