//! Uploads that trickle or run too long are cut, fast ones are left alone, and a dump asking for more than is read is kept.

use super::*;

/// A connection that sends the head of an upload announcing `announced` bytes and then one byte
/// every `every`, for as long as the other side listens. Returns what the service answered.
async fn drip(addr: std::net::SocketAddr, announced: usize, every: Duration) -> (Reply, Duration) {
    use tokio::io::AsyncWriteExt as _;
    let head = format!(
        "POST /submit?key={KEY} HTTP/1.1\r\nHost: crash.test\r\nConnection: close\r\nContent-Type: {}\r\nContent-Length: {announced}\r\n\r\n",
        content_type()
    );
    let stream = TcpStream::connect(addr).await.unwrap();
    let (mut read, mut write) = stream.into_split();
    write.write_all(head.as_bytes()).await.unwrap();
    let writer = tokio::spawn(async move {
        loop {
            if write.write_all(b"x").await.is_err() {
                return;
            }
            tokio::time::sleep(every).await;
        }
    });
    let started = std::time::Instant::now();
    let mut raw = Vec::new();
    tokio::time::timeout(
        Duration::from_secs(30),
        tokio::io::AsyncReadExt::read_to_end(&mut read, &mut raw),
    )
    .await
    .expect("an answer in time")
    .ok();
    writer.abort();
    (parse_reply(&raw), started.elapsed())
}

#[tokio::test]
async fn an_upload_that_trickles_is_cut_by_the_minimum_rate_and_gives_its_place_back() {
    let app = start_with(|config| {
        config.max_concurrent_uploads = 1;
        config.min_upload_rate = 100_000;
        config.rate_grace = Duration::from_millis(300);
        // Neither the idle time nor the total time is what ends it.
        config.body_idle_timeout = Duration::from_secs(30);
        config.body_total_timeout = Duration::from_secs(60);
    })
    .await;
    let addr = app.addr;
    // One byte every 100 ms keeps the connection busy, and is 10 bytes a second.
    let (reply, took) = drip(addr, 1_000_000, Duration::from_millis(100)).await;
    assert_eq!(
        (reply.status, error_code(&reply).as_str()),
        (408, "timeout")
    );
    assert!(took < Duration::from_secs(5), "{took:?}");
    // The only place is free again, at once.
    assert_eq!(upload(addr, &windows_dump(0), KEY).await.status, 200);
    app.stop().await;
}

#[tokio::test]
async fn an_upload_is_cut_at_the_total_time_however_steadily_it_trickles() {
    let app = start_with(|config| {
        config.min_upload_rate = 0;
        config.body_idle_timeout = Duration::from_secs(30);
        config.body_total_timeout = Duration::from_millis(1200);
    })
    .await;
    let (reply, took) = drip(app.addr, 1_000_000, Duration::from_millis(100)).await;
    assert_eq!(
        (reply.status, error_code(&reply).as_str()),
        (408, "timeout")
    );
    assert!(
        took >= Duration::from_millis(1000) && took < Duration::from_secs(5),
        "{took:?}"
    );
    app.stop().await;
}

#[tokio::test]
async fn a_fast_upload_is_not_touched_by_the_minimum_rate() {
    let app = start_with(|config| {
        config.min_upload_rate = 1_000_000;
        config.rate_grace = Duration::from_millis(1);
    })
    .await;
    // A megabyte in one go is far above any rate the check could want within the run.
    let big = crash_dump(&DumpSpec::windows_access_violation(), 1 << 20);
    let reply = upload(app.addr, &big, KEY).await;
    assert_eq!(reply.status, 200, "{}", reply.text());
    app.stop().await;
}

#[tokio::test]
async fn a_dump_that_asks_for_more_than_the_service_reads_is_stored_unread_and_kept_from_the_tool()
{
    let dir = tempfile::tempdir().unwrap();
    let marker = dir.path().join("tool-ran");
    #[cfg(unix)]
    let tool = {
        use std::os::unix::fs::PermissionsExt;
        let tool = dir.path().join("fake-stackwalk");
        std::fs::write(
            &tool,
            format!(
                "#!/bin/sh\necho ran >> '{}'\necho '{{\"crashing_thread\": {{\"frames\": [{{\"module\": \"m\", \"function\": \"f\"}}]}}}}'\n",
                marker.display()
            ),
        )
        .unwrap();
        std::fs::set_permissions(&tool, std::fs::Permissions::from_mode(0o755)).unwrap();
        tool
    };
    #[cfg(not(unix))]
    let tool = dir.path().join("none");
    let app = start_in(dir, |config| {
        config.stackwalk = Some(tool.clone());
    })
    .await;
    let addr = app.addr;

    // 100 modules naming one 2 MiB region: stored (200), not read, not shown to the tool.
    let bomb = bomb_dump(100, 2 << 20, 0x1000);
    let started = std::time::Instant::now();
    let reply = upload(addr, &bomb, KEY).await;
    assert_eq!(reply.status, 200, "{}", reply.text());
    assert!(started.elapsed() < Duration::from_secs(10));
    let detail = admin_get(addr, &format!("/admin/reports/{}", reply.text()))
        .await
        .json();
    assert_eq!(detail["signature"], "unparsed");
    assert_eq!(
        detail["signature_text"],
        "unparsed: a module record is larger than expected"
    );
    #[cfg(unix)]
    assert!(
        !marker.exists(),
        "the tool was handed a dump that was not read"
    );

    // An ordinary dump is read, and on unix goes to the tool.
    let fine = upload(addr, &windows_dump(7), KEY).await;
    assert_eq!(fine.status, 200);
    let detail = admin_get(addr, &format!("/admin/reports/{}", fine.text()))
        .await
        .json();
    #[cfg(unix)]
    {
        assert_eq!(detail["signature_text"], "m!f");
        assert!(marker.exists());
    }
    #[cfg(not(unix))]
    assert!(
        detail["signature_text"]
            .as_str()
            .unwrap()
            .contains("chrome_elf.dll")
    );

    // The groups tell the two apart.
    let groups = admin_get(addr, "/admin/groups").await.json();
    assert_eq!(groups["groups"].as_array().unwrap().len(), 2);
    app.stop().await;
}
