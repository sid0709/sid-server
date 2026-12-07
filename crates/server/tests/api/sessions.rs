//! Registering, signing in, sessions, refresh and device removal.

use super::*;

#[tokio::test]
async fn health_and_info_need_no_login() {
    let h = Harness::new();
    let (status, body) = h.json("GET", "/healthz", None, None).await;
    assert_eq!(
        (status, body["status"].as_str()),
        (StatusCode::OK, Some("ok"))
    );
    let (status, info) = h.json("GET", "/v1/info", None, None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(info["api"], 1);
    assert_eq!(info["kdf"]["m"], 65536);
    assert_eq!(info["collections"].as_array().unwrap().len(), 10);
    let (status, body) = h.json("GET", "/v1/nothing", None, None).await;
    assert_eq!(
        (status, body["error"]["code"].as_str()),
        (StatusCode::NOT_FOUND, Some("not_found"))
    );
}

#[tokio::test]
async fn answers_are_never_cached_and_the_html_page_is_locked_down() {
    let h = Harness::new();
    let (_, _, headers) = h.call("GET", "/v1/info", None, None).await;
    assert_eq!(headers["cache-control"], "no-store");
    assert_eq!(headers["x-content-type-options"], "nosniff");
    assert_eq!(headers["referrer-policy"], "no-referrer");
    let token = encode(random_bytes::<32>());
    let request = Request::builder()
        .uri(format!("/v1/verify?token={token}"))
        .body(Body::empty())
        .unwrap();
    let page = h.app.clone().oneshot(request).await.unwrap();
    assert!(
        page.headers()["content-security-policy"]
            .to_str()
            .unwrap()
            .contains("default-src 'none'")
    );
    assert_eq!(page.headers()["x-frame-options"], "DENY");
}

#[tokio::test]
async fn registering_signing_in_and_the_session_work() {
    let h = Harness::new();
    let first = h.register("Kim@Example.com").await;
    // The access token opens the account, and the answer shows the server's view.
    let (status, account) = h
        .json("GET", "/v1/account", Some(&first.access), None)
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(account["email"], "kim@example.com");
    assert_eq!(account["id"], first.account_id);
    assert_eq!(account["devices"], 1);
    assert_eq!(account["verified"], false);
    // The same address twice is refused.
    let (status, body) = h
        .json(
            "POST",
            "/v1/accounts",
            None,
            Some(Person::new("kim@example.com").register_body()),
        )
        .await;
    assert_eq!(
        (status, body["error"]["code"].as_str()),
        (StatusCode::CONFLICT, Some("email_taken"))
    );
    // A second device signs in with the password only and gets the wrapped key back.
    let second = Kit::new();
    let (status, answer) = h.login(&first.person, &second).await;
    assert_eq!(status, StatusCode::OK, "{answer}");
    assert_eq!(answer["wrapped_ak"], first.person.wrapped_ak);
    assert_eq!(answer["new_device"], true);
    assert_eq!(answer["kdf"]["m"], 65536);
    let session = first.person.signed_in(&answer);
    let (_, devices) = h
        .json("GET", "/v1/devices", Some(&session.access), None)
        .await;
    let list = devices["devices"].as_array().unwrap();
    assert_eq!(list.len(), 2);
    assert_eq!(list.iter().filter(|d| d["current"] == true).count(), 1);
    // The same device signing in again is recognized, not duplicated.
    let (_, again) = h.login(&first.person, &second).await;
    assert_eq!(again["new_device"], false);
    let (_, devices) = h
        .json("GET", "/v1/devices", Some(&session.access), None)
        .await;
    assert_eq!(devices["devices"].as_array().unwrap().len(), 2);
    // Another account cannot take over a device id.
    let stranger = h.register("other@example.com").await;
    let mut theirs = stranger.person.clone();
    theirs.kit = second.clone();
    let (status, body) = h.login(&theirs, &second).await;
    assert_eq!(
        (status, body["error"]["code"].as_str()),
        (StatusCode::CONFLICT, Some("device_exists"))
    );
}

#[tokio::test]
async fn wrong_passwords_and_unknown_accounts_look_the_same_and_lock() {
    let h = Harness::new();
    let person = h.register("kim@example.com").await.person;
    let device = Kit::new();
    let mut wrong = person.clone();
    wrong.auth_key = encode(random_bytes::<32>());
    let (status, known) = h.login(&wrong, &device).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let mut unknown = wrong.clone();
    unknown.email = "nobody@example.com".into();
    let (status, stranger) = h.login(&unknown, &device).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_eq!(known, stranger);
    assert_eq!(known["error"]["code"], "invalid_credentials");
    // The fifth wrong try in a row locks the address for a moment, for the right password too, and the same
    // for an email without an account.
    for _ in 0..4 {
        h.login(&wrong, &device).await;
        h.login(&unknown, &device).await;
    }
    for who in [&person, &unknown] {
        let (status, body, headers) = h
            .call("POST", "/v1/sessions", None, Some(who.login_body(&device)))
            .await;
        assert_eq!(status, StatusCode::TOO_MANY_REQUESTS, "{body}");
        assert_eq!(body["error"]["code"], "locked");
        assert!(headers.contains_key("retry-after"));
    }
    h.state.clock.advance(5);
    let (status, _) = h.login(&person, &device).await;
    assert_eq!(status, StatusCode::OK);
}

#[tokio::test]
async fn refreshing_rotates_and_a_reused_token_removes_the_device() {
    let h = Harness::with(|config| config.refresh_leeway_seconds = 0);
    let first = h.register("kim@example.com").await;
    let (status, answer) = h
        .json(
            "POST",
            "/v1/sessions/refresh",
            None,
            Some(json!({ "refresh_token": first.refresh })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{answer}");
    let rotated = answer["session"]["refresh_token"]
        .as_str()
        .unwrap()
        .to_owned();
    assert_ne!(rotated, first.refresh);
    h.state.clock.advance(1);
    // The new pair works.
    let access = answer["session"]["access_token"].as_str().unwrap();
    assert_eq!(
        h.json("GET", "/v1/account", Some(access), None).await.0,
        StatusCode::OK
    );
    // The old refresh token coming back means two holders: refused, and the device and its sessions are gone.
    let (status, body) = h
        .json(
            "POST",
            "/v1/sessions/refresh",
            None,
            Some(json!({ "refresh_token": first.refresh })),
        )
        .await;
    assert_eq!(
        (status, body["error"]["code"].as_str()),
        (StatusCode::UNAUTHORIZED, Some("invalid_refresh"))
    );
    assert_eq!(
        h.json("GET", "/v1/account", Some(access), None).await.0,
        StatusCode::UNAUTHORIZED
    );
    let (status, _) = h
        .json(
            "POST",
            "/v1/sessions/refresh",
            None,
            Some(json!({ "refresh_token": rotated })),
        )
        .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn a_retry_within_the_leeway_is_not_a_theft() {
    let h = Harness::new();
    let first = h.register("kim@example.com").await;
    let refresh = |token: &str| json!({ "refresh_token": token });
    let (status, one) = h
        .json(
            "POST",
            "/v1/sessions/refresh",
            None,
            Some(refresh(&first.refresh)),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    // The answer was lost; the client asks again with the same token a moment later.
    h.state.clock.advance(3);
    let (status, two) = h
        .json(
            "POST",
            "/v1/sessions/refresh",
            None,
            Some(refresh(&first.refresh)),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{two}");
    assert_ne!(
        one["session"]["refresh_token"],
        two["session"]["refresh_token"]
    );
    // Much later the same old token is a reuse.
    h.state.clock.advance(60);
    let (status, _) = h
        .json(
            "POST",
            "/v1/sessions/refresh",
            None,
            Some(refresh(&first.refresh)),
        )
        .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn expired_tokens_and_narrow_scopes_are_refused() {
    let h = Harness::new();
    let first = h.register("kim@example.com").await;
    // A token for the relay only cannot sync.
    let (_, narrow) = h
        .json(
            "POST",
            "/v1/sessions/refresh",
            None,
            Some(json!({ "refresh_token": first.refresh, "scopes": ["relay"] })),
        )
        .await;
    let relay = narrow["session"]["access_token"]
        .as_str()
        .unwrap()
        .to_owned();
    assert_eq!(
        h.json("GET", "/v1/sync", Some(&relay), None).await.0,
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        h.json("GET", "/v1/devices", Some(&relay), None).await.0,
        StatusCode::FORBIDDEN
    );
    let (status, _) = h
        .json(
            "POST",
            "/v1/sessions/refresh",
            None,
            Some(json!({ "refresh_token": "AAAA", "scopes": ["root"] })),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    // Fifteen minutes later the access token has expired.
    h.state.clock.advance(901);
    assert_eq!(
        h.json("GET", "/v1/sync", Some(&first.access), None).await.0,
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        h.json("GET", "/v1/sync", None, None).await.0,
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        h.json("GET", "/v1/sync", Some("garbage"), None).await.0,
        StatusCode::UNAUTHORIZED
    );
}

#[tokio::test]
async fn removing_a_device_ends_its_sessions_at_once() {
    let h = Harness::new();
    let first = h.register("kim@example.com").await;
    let second_kit = Kit::new();
    let (_, answer) = h.login(&first.person, &second_kit).await;
    let second = first.person.signed_in(&answer);
    // The second device shares its tabs, then the first removes it.
    let tabs = json!({ "records": [record(&second_kit.id, now_millis(&h), 1)] });
    let (status, _) = h
        .json("POST", "/v1/sync/tabs", Some(&second.access), Some(tabs))
        .await;
    assert_eq!(status, StatusCode::OK);
    let (status, _) = h
        .json(
            "DELETE",
            &format!("/v1/devices/{}", second_kit.id),
            Some(&first.access),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    assert_eq!(
        h.json("GET", "/v1/sync", Some(&second.access), None)
            .await
            .0,
        StatusCode::UNAUTHORIZED
    );
    let (status, _) = h
        .json(
            "POST",
            "/v1/sessions/refresh",
            None,
            Some(json!({ "refresh_token": second.refresh })),
        )
        .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    // Its open tabs are gone from the shared list (the other devices drop them when they see the device is gone).
    let (_, page) = h
        .json("GET", "/v1/sync/tabs?after=0", Some(&first.access), None)
        .await;
    assert!(page["records"].as_array().unwrap().is_empty());
    let (status, _) = h
        .json(
            "DELETE",
            &format!("/v1/devices/{}", second_kit.id),
            Some(&first.access),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

