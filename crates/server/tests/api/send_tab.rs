//! Send-tab limits and the per-minute sender limit.

use super::*;

#[tokio::test]
async fn send_tab_stays_inside_the_account_and_inside_its_limits() {
    let h = Harness::with(|config| config.inbox_ttl_days = 7);
    let first = h.register("kim@example.com").await;
    let kit = Kit::new();
    let (_, answer) = h.login(&first.person, &kit).await;
    let second = first.person.signed_in(&answer);
    let message = |size: usize| json!({ "payload": encode(vec![7u8; size]) });

    let (status, sent) = h
        .json(
            "POST",
            &format!("/v1/devices/{}/inbox", kit.id),
            Some(&first.access),
            Some(message(200)),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{sent}");
    let (_, inbox) = h
        .json("GET", "/v1/inbox?after=0", Some(&second.access), None)
        .await;
    assert_eq!(inbox["messages"].as_array().unwrap().len(), 1);
    assert_eq!(inbox["messages"][0]["from"], first.person.kit.id);
    // The sender's own inbox is separate.
    let (_, mine) = h
        .json("GET", "/v1/inbox?after=0", Some(&first.access), None)
        .await;
    assert!(mine["messages"].as_array().unwrap().is_empty());
    // Another account's device cannot be reached, nor can a made-up one; sizes are bounded.
    let stranger = h.register("other@example.com").await;
    let (status, _) = h
        .json(
            "POST",
            &format!("/v1/devices/{}/inbox", stranger.person.kit.id),
            Some(&first.access),
            Some(message(100)),
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _) = h
        .json(
            "POST",
            &format!("/v1/devices/{}/inbox", random_id()),
            Some(&first.access),
            Some(message(100)),
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, body) = h
        .json(
            "POST",
            &format!("/v1/devices/{}/inbox", kit.id),
            Some(&first.access),
            Some(message(64 * 1024 + 1)),
        )
        .await;
    assert_eq!(
        (status, body["error"]["code"].as_str()),
        (StatusCode::PAYLOAD_TOO_LARGE, Some("payload_too_large"))
    );
    assert_eq!(
        h.json(
            "POST",
            &format!("/v1/devices/{}/inbox", kit.id),
            Some(&first.access),
            Some(message(10))
        )
        .await
        .0,
        StatusCode::BAD_REQUEST
    );
    // The receiver acknowledges; a second acknowledgment finds nothing.
    let id = inbox["messages"][0]["id"].as_str().unwrap().to_owned();
    assert_eq!(
        h.json(
            "DELETE",
            &format!("/v1/inbox/{id}"),
            Some(&second.access),
            None
        )
        .await
        .0,
        StatusCode::NO_CONTENT
    );
    assert_eq!(
        h.json(
            "DELETE",
            &format!("/v1/inbox/{id}"),
            Some(&second.access),
            None
        )
        .await
        .0,
        StatusCode::NOT_FOUND
    );
    // Messages expire after seven days.
    h.json(
        "POST",
        &format!("/v1/devices/{}/inbox", kit.id),
        Some(&first.access),
        Some(message(100)),
    )
    .await;
    h.state.clock.advance(8 * 86_400);
    let (_, answer) = h.login(&first.person, &kit).await;
    let token = answer["session"]["access_token"].as_str().unwrap();
    assert!(
        h.json("GET", "/v1/inbox?after=0", Some(token), None)
            .await
            .1["messages"]
            .as_array()
            .unwrap()
            .is_empty()
    );
    assert_eq!(maintenance::run_once(&h.state).await.unwrap().messages, 1);
}

#[tokio::test]
async fn a_sender_is_limited_per_minute() {
    let h = Harness::new();
    let first = h.register("kim@example.com").await;
    let kit = Kit::new();
    h.login(&first.person, &kit).await;
    let message = json!({ "payload": encode(vec![7u8; 100]) });
    let mut last = StatusCode::CREATED;
    for _ in 0..31 {
        last = h
            .json(
                "POST",
                &format!("/v1/devices/{}/inbox", kit.id),
                Some(&first.access),
                Some(message.clone()),
            )
            .await
            .0;
    }
    assert_eq!(last, StatusCode::TOO_MANY_REQUESTS);
}

