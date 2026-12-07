//! Error shapes, prelogin, the event stream and long polling.

use super::*;

#[tokio::test]
async fn bad_requests_get_the_error_shape_and_sizes_are_limited() {
    let h = Harness::new();
    let mut bad = Person::new("kim@example.com").register_body();
    bad["kdf"]["m"] = json!(1000);
    let (status, body) = h.json("POST", "/v1/accounts", None, Some(bad)).await;
    assert_eq!(
        (status, body["error"]["code"].as_str()),
        (StatusCode::BAD_REQUEST, Some("bad_kdf"))
    );
    for (field, value) in [
        ("auth_key", json!("short")),
        ("wrapped_ak", json!(encode([1u8; 10]))),
        ("email", json!("not an email")),
    ] {
        let mut body = Person::new("kim@example.com").register_body();
        body[field] = value;
        let (status, answer) = h.json("POST", "/v1/accounts", None, Some(body)).await;
        assert_eq!(
            (status, answer["error"]["code"].as_str()),
            (StatusCode::BAD_REQUEST, Some("bad_request")),
            "{field}"
        );
    }
    // A body over the limit of a small route is refused with the code, not a transport error.
    let huge = json!({ "email": "a@b.co", "junk": "x".repeat(70 * 1024) });
    let (status, body) = h
        .json("POST", "/v1/accounts/prelogin", None, Some(huge))
        .await;
    assert_eq!(
        (status, body["error"]["code"].as_str()),
        (StatusCode::PAYLOAD_TOO_LARGE, Some("payload_too_large"))
    );
    // Registration is limited per address and hour.
    let h = Harness::new();
    let mut statuses = Vec::new();
    for index in 0..6 {
        statuses.push(
            h.json(
                "POST",
                "/v1/accounts",
                None,
                Some(Person::new(&format!("user{index}@example.com")).register_body()),
            )
            .await
            .0,
        );
    }
    assert_eq!(
        statuses
            .iter()
            .filter(|s| **s == StatusCode::CREATED)
            .count(),
        5
    );
    assert_eq!(statuses[5], StatusCode::TOO_MANY_REQUESTS);
}

#[tokio::test]
async fn prelogin_gives_the_defaults_for_unknown_emails() {
    let h = Harness::new();
    let (status, known) = h
        .json(
            "POST",
            "/v1/accounts/prelogin",
            None,
            Some(json!({ "email": "kim@example.com" })),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    h.register("kim@example.com").await;
    let (_, after) = h
        .json(
            "POST",
            "/v1/accounts/prelogin",
            None,
            Some(json!({ "email": "KIM@example.com" })),
        )
        .await;
    assert_eq!(known, after);
    let (_, garbage) = h
        .json(
            "POST",
            "/v1/accounts/prelogin",
            None,
            Some(json!({ "email": "!!" })),
        )
        .await;
    assert_eq!(garbage, known);
}

#[tokio::test]
async fn the_event_stream_wakes_a_device_when_another_pushes() {
    use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
    let h = Harness::new();
    let server = sid_server::RunningServer::start(h.state.clone())
        .await
        .unwrap();
    let first = h.register("kim@example.com").await;
    let kit = Kit::new();
    let (_, answer) = h.login(&first.person, &kit).await;
    let second = first.person.signed_in(&answer);

    let address = server.base_url.trim_start_matches("http://").to_owned();
    let mut socket = tokio::net::TcpStream::connect(&address).await.unwrap();
    let request = format!(
        "GET /v1/events HTTP/1.0\r\nHost: {address}\r\nAuthorization: Bearer {}\r\nAccept: text/event-stream\r\n\r\n",
        second.access
    );
    socket.write_all(request.as_bytes()).await.unwrap();
    let mut lines = BufReader::new(socket).lines();
    let mut seen = Vec::new();
    // Headers, then the ready event.
    while let Some(line) =
        tokio::time::timeout(std::time::Duration::from_secs(5), lines.next_line())
            .await
            .unwrap()
            .unwrap()
    {
        seen.push(line.clone());
        if line.starts_with("data:") {
            break;
        }
    }
    assert!(
        seen.iter()
            .any(|line| line.to_lowercase().contains("text/event-stream"))
    );
    assert!(seen.iter().any(|line| line == "event: ready"));
    // The first device pushes; the second hears about it, and about nothing else.
    let t = now_millis(&h);
    h.json(
        "POST",
        "/v1/sync/history",
        Some(&first.access),
        Some(json!({ "records": [record(&random_id(), t, 1)] })),
    )
    .await;
    let mut event = Vec::new();
    while let Some(line) =
        tokio::time::timeout(std::time::Duration::from_secs(5), lines.next_line())
            .await
            .unwrap()
            .unwrap()
    {
        if line.is_empty() && !event.is_empty() {
            break;
        }
        if !line.is_empty() {
            event.push(line);
        }
    }
    assert_eq!(event[0], "event: sync");
    assert!(
        event[1].contains("\"collection\":\"history\"") && event[1].contains("\"head\":1"),
        "{event:?}"
    );
    // Removing the device closes its stream.
    h.json(
        "DELETE",
        &format!("/v1/devices/{}", kit.id),
        Some(&first.access),
        None,
    )
    .await;
    let end = tokio::time::timeout(std::time::Duration::from_secs(5), async {
        while let Ok(Some(_)) = lines.next_line().await {}
    })
    .await;
    assert!(end.is_ok(), "the stream did not end");
    server.stop().await;
}

#[tokio::test]
async fn long_polling_answers_on_change_and_after_the_wait() {
    let h = Harness::new();
    let first = h.register("kim@example.com").await;
    let (_, answer) = h.login(&first.person, &Kit::new()).await;
    let second = first.person.signed_in(&answer);
    // Nothing new: the answer comes after the wait.
    let started = std::time::Instant::now();
    let (status, quiet) = h
        .json(
            "GET",
            "/v1/events/poll?wait=1&heads=bookmarks:0&inbox=0",
            Some(&second.access),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(quiet["changed"], false);
    assert!(started.elapsed() >= std::time::Duration::from_millis(900));
    // A push during the wait ends it at once.
    let t = now_millis(&h);
    let waiting = {
        let app = h.app.clone();
        let token = second.access.clone();
        tokio::spawn(async move {
            let request = Request::builder()
                .uri("/v1/events/poll?wait=10&heads=bookmarks:0&inbox=0")
                .header("authorization", format!("Bearer {token}"))
                .body(Body::empty())
                .unwrap();
            let response = app.oneshot(request).await.unwrap();
            serde_json::from_slice::<Value>(
                &axum::body::to_bytes(response.into_body(), 1 << 20)
                    .await
                    .unwrap(),
            )
            .unwrap()
        })
    };
    tokio::time::sleep(std::time::Duration::from_millis(200)).await;
    h.json(
        "POST",
        "/v1/sync/bookmarks",
        Some(&first.access),
        Some(json!({ "records": [record(&random_id(), t, 1)] })),
    )
    .await;
    let woken = tokio::time::timeout(std::time::Duration::from_secs(5), waiting)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(woken["changed"], true);
    assert_eq!(woken["heads"]["bookmarks"], 1);
    // A client that is already behind is answered straight away.
    let (_, behind) = h
        .json(
            "GET",
            "/v1/events/poll?wait=10&heads=bookmarks:0&inbox=0",
            Some(&second.access),
            None,
        )
        .await;
    assert_eq!(behind["changed"], true);
}

