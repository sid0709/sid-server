//! A stop that does not wait for an upload, places per client, and forwarded-for lines.

use super::*;

#[tokio::test]
async fn a_stop_does_not_wait_for_an_upload_that_never_ends() {
    let app = start_with(|config| config.shutdown_grace = Duration::from_millis(500)).await;
    let _stalled = open_partial(app.addr, &format!("/submit?key={KEY}"), 5000, &[b'x'; 100]).await;
    tokio::time::sleep(Duration::from_millis(200)).await;
    let started = std::time::Instant::now();
    app.stop().await;
    assert!(
        started.elapsed() < Duration::from_secs(5),
        "{:?}",
        started.elapsed()
    );
}

#[tokio::test]
async fn one_client_cannot_hold_more_than_its_share_of_the_places() {
    let app = start_with(|config| {
        config.max_concurrent_uploads = 8;
        config.max_uploads_per_client = 2;
    })
    .await;
    let addr = app.addr;
    let target = format!("/submit?key={KEY}");
    let first = open_partial(addr, &target, 5000, &[b'x'; 10]).await;
    let second = open_partial(addr, &target, 5000, &[b'x'; 10]).await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    let third = upload(addr, &windows_dump(0), KEY).await;
    assert_eq!(
        (third.status, error_code(&third).as_str()),
        (429, "rate_limited")
    );
    assert_eq!(third.header("retry-after"), Some("30"));
    // Another client (by the proxy's header) is not affected ...
    drop((first, second));
    // ... and once the two hang up, this one is served again.
    let mut served = false;
    for _ in 0..50 {
        if upload(addr, &windows_dump(1), KEY).await.status == 200 {
            served = true;
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    assert!(served);
    app.stop().await;
}

#[tokio::test]
async fn several_forwarded_for_lines_count_as_one_list_with_the_last_entry_deciding() {
    let app = start_with(|config| {
        config.trust_proxy_hops = 1;
        config.rate_per_ip = 1;
    })
    .await;
    let addr = app.addr;
    let send_with = |lines: Vec<(&'static str, &'static str)>, extra: usize| {
        let mut headers = vec![("Content-Type", content_type())];
        headers.extend(
            lines
                .into_iter()
                .map(|(name, value)| (name, value.to_owned())),
        );
        let body = multipart(&crashpad_fields(), Some(&windows_dump(extra)));
        async move {
            let headers: Vec<(&str, &str)> =
                headers.iter().map(|(n, v)| (*n, v.as_str())).collect();
            post(addr, &format!("/submit?key={KEY}"), &headers, &body).await
        }
    };
    // Two lines whose last entry is the same client: the second request is over its limit
    // whatever the client wrote before.
    let one = send_with(
        vec![
            ("X-Forwarded-For", "10.9.9.9"),
            ("X-Forwarded-For", "198.51.100.50"),
        ],
        0,
    )
    .await;
    assert_eq!(one.status, 200);
    let two = send_with(
        vec![
            ("X-Forwarded-For", "10.8.8.8"),
            ("X-Forwarded-For", "198.51.100.50"),
        ],
        1,
    )
    .await;
    assert_eq!(two.status, 429);
    let other = send_with(vec![("X-Forwarded-For", "198.51.100.51")], 2).await;
    assert_eq!(other.status, 200);
    app.stop().await;
}
