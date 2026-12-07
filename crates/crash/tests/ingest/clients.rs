//! Upload allowances per client and for everybody, and that no client address is kept.

use super::*;

#[tokio::test]
async fn uploads_are_limited_per_client_and_for_everybody() {
    let app = start_with(|config| {
        config.trust_proxy_hops = 1;
        config.rate_per_ip = 3;
        config.rate_global = 5;
    })
    .await;
    let addr = app.addr;
    let dump = windows_dump(0);
    let from = |client: &'static str| {
        let body = multipart(&crashpad_fields(), Some(&dump));
        async move {
            post(
                addr,
                &format!("/submit?key={KEY}"),
                &[
                    ("Content-Type", &content_type()),
                    ("X-Forwarded-For", client),
                ],
                &body,
            )
            .await
        }
    };
    for _ in 0..3 {
        assert_eq!(from("198.51.100.1").await.status, 200);
    }
    let limited = from("198.51.100.1").await;
    assert_eq!(
        (limited.status, error_code(&limited).as_str()),
        (429, "rate_limited")
    );
    assert!(
        limited
            .header("retry-after")
            .unwrap()
            .parse::<u64>()
            .unwrap()
            >= 1
    );
    // A claim of the client about itself (an extra, earlier entry) changes nothing: the proxy's
    // own entry, the last, is the one that counts.
    assert_eq!(from("203.0.113.9, 198.51.100.2").await.status, 200);
    assert_eq!(from("198.51.100.3").await.status, 200);
    let global = from("198.51.100.4").await;
    assert_eq!(
        global.status, 429,
        "the fifth upload used the global allowance"
    );
    assert!(global.header("retry-after").is_some());
    // The admin is not limited by upload limits.
    assert_eq!(admin_get(addr, "/admin/stats").await.status, 200);
    let stats = admin_get(addr, "/admin/stats").await.json();
    assert_eq!(stats["since_start"]["accepted"], 5);
    assert_eq!(stats["since_start"]["refused_rate_limit"], 2);
    app.stop().await;
}

#[tokio::test]
async fn requests_with_a_wrong_key_do_not_use_up_everyone_elses_allowance() {
    let app = start_with(|config| config.rate_global = 2).await;
    let dump = windows_dump(0);
    for _ in 0..6 {
        assert_eq!(
            upload(app.addr, &dump, "sidmac-0123456789abcdeX")
                .await
                .status,
            401
        );
    }
    assert_eq!(upload(app.addr, &windows_dump(1), KEY).await.status, 200);
    assert_eq!(upload(app.addr, &windows_dump(2), KEY).await.status, 200);
    assert_eq!(upload(app.addr, &windows_dump(3), KEY).await.status, 429);
    app.stop().await;
}

#[tokio::test]
async fn no_client_address_reaches_the_database_the_files_or_the_answers() {
    let app = start_with(|config| {
        config.trust_proxy_hops = 1;
        config.rate_per_ip = 2;
    })
    .await;
    let addr = app.addr;
    for n in 0..4 {
        let body = multipart(&crashpad_fields(), Some(&windows_dump(n)));
        let reply = post(
            addr,
            &format!("/submit?key={KEY}"),
            &[
                ("Content-Type", &content_type()),
                ("X-Forwarded-For", "203.0.113.77"),
            ],
            &body,
        )
        .await;
        assert_eq!(reply.status, if n < 2 { 200 } else { 429 });
        assert!(!reply.text().contains("203.0.113.77") && !reply.text().contains("127.0.0.1"));
    }
    let dir = app.stop().await;
    let files = all_files(dir.path());
    assert!(files.iter().any(|file| file.ends_with("crash.db")));
    for file in files {
        let bytes = std::fs::read(&file).unwrap();
        for needle in [&b"203.0.113.77"[..], b"127.0.0.1", b"::1"] {
            // A dump is arbitrary bytes made by this test, which has none of these in it.
            assert!(
                !contains(&bytes, needle),
                "{:?} holds {:?}",
                file,
                String::from_utf8_lossy(needle)
            );
        }
    }
}
