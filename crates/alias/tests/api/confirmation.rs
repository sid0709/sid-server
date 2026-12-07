use crate::common::{DOMAIN, Harness, http};
use serde_json::json;

#[tokio::test]
async fn the_address_is_confirmed_by_a_link_that_works_once() {
    let harness = Harness::start().await;
    let token = harness.token("acct_a");
    let put = |email: &'static str| {
        harness.api(
            "PUT",
            "/v1/address",
            Some(&token),
            Some(json!({ "email": email })),
        )
    };

    // Nothing yet, and nothing to resend.
    let first = harness
        .api("GET", "/v1/address", Some(&token), None)
        .await
        .json();
    assert_eq!(first["state"], "none");
    assert_eq!(first["domain"], DOMAIN);
    assert_eq!(
        harness
            .api("POST", "/v1/address/resend", Some(&token), None)
            .await
            .status,
        409
    );

    // Bad addresses.
    for bad in [
        "not an address",
        "a@localhost",
        "",
        &format!("me@{DOMAIN}"),
        "x@example.org\r\nBcc: y@z.example",
    ] {
        let response = harness
            .api(
                "PUT",
                "/v1/address",
                Some(&token),
                Some(json!({ "email": bad })),
            )
            .await;
        assert_eq!(response.status, 400, "{bad:?}: {}", response.body);
    }
    assert_eq!(put("me@example.org").await.status, 202);
    let pending = harness
        .api("GET", "/v1/address", Some(&token), None)
        .await
        .json();
    assert_eq!(
        (pending["state"].as_str(), pending["pending"].as_str()),
        (Some("pending"), Some("m***@example.org"))
    );
    assert_eq!(pending["verified"], serde_json::Value::Null);
    // The message names the address it goes to and nothing is in the clear on the server's side.
    assert_eq!(harness.capture.sent()[0].to, "me@example.org");

    // The link opens a page with a button; looking at it confirms nothing (mail scanners follow links).
    let sent = harness.capture.sent();
    let parsed = mail_parser::MessageParser::default()
        .parse(&sent[0].raw)
        .unwrap();
    let body = parsed.body_text(0).unwrap().into_owned();
    let link = body
        .split_whitespace()
        .find(|word| word.contains("/confirm?token="))
        .unwrap();
    let path = &link[link.find("/confirm").unwrap()..];
    let page = http(harness.http, "GET", path, None, None).await;
    assert_eq!(page.status, 200);
    assert!(page.body.contains("method=\"post\""));
    assert!(
        page.header("content-security-policy")
            .unwrap()
            .contains("default-src 'none'")
    );
    assert_eq!(page.header("referrer-policy"), Some("no-referrer"));
    assert_eq!(
        harness
            .api("GET", "/v1/address", Some(&token), None)
            .await
            .json()["state"],
        "pending"
    );

    // Pressing the button confirms; a second press does not.
    let value = path.split_once("token=").unwrap().1.to_owned();
    let form = || {
        Some((
            "application/x-www-form-urlencoded",
            format!("token={value}"),
        ))
    };
    assert_eq!(
        http(harness.http, "POST", "/confirm", None, form())
            .await
            .status,
        200
    );
    assert_eq!(
        http(harness.http, "POST", "/confirm", None, form())
            .await
            .status,
        410
    );
    let verified = harness
        .api("GET", "/v1/address", Some(&token), None)
        .await
        .json();
    assert_eq!(
        (verified["state"].as_str(), verified["verified"].as_str()),
        (Some("verified"), Some("m***@example.org"))
    );

    // Garbage tokens.
    for bad in ["", "zzzz", &"g".repeat(32), &"0".repeat(32)] {
        let response = http(
            harness.http,
            "POST",
            "/confirm",
            None,
            Some(("application/x-www-form-urlencoded", format!("token={bad}"))),
        )
        .await;
        assert!(
            response.status == 400 || response.status == 410,
            "{bad:?}: {}",
            response.status
        );
    }
    assert_eq!(
        http(harness.http, "GET", "/confirm", None, None)
            .await
            .status,
        400
    );

    // A new address waits; the old one stays verified until the new one is confirmed.
    assert_eq!(put("new@example.org").await.status, 202);
    let changing = harness
        .api("GET", "/v1/address", Some(&token), None)
        .await
        .json();
    assert_eq!(changing["state"], "verified");
    assert_eq!(changing["pending"], "n***@example.org");
    assert_eq!(
        harness
            .api("POST", "/v1/address/resend", Some(&token), None)
            .await
            .status,
        202
    );
    assert_eq!(harness.capture.sent().last().unwrap().to, "new@example.org");
    harness.stop().await;
}

#[tokio::test]
async fn confirmation_mail_is_limited_and_a_refusing_relay_is_reported() {
    let harness = Harness::start().await;
    let token = harness.token("acct_a");
    // Five an hour per account (each to another address: one address gets three an hour).
    for number in 0..5 {
        let response = harness
            .api(
                "PUT",
                "/v1/address",
                Some(&token),
                Some(json!({"email": format!("me{number}@example.org")})),
            )
            .await;
        assert_eq!(response.status, 202);
    }
    let response = harness
        .api(
            "PUT",
            "/v1/address",
            Some(&token),
            Some(json!({"email": "me5@example.org"})),
        )
        .await;
    assert_eq!(response.status, 429);
    assert!(response.header("retry-after").is_some());

    let other = harness.token("acct_b");
    harness.capture.fail_with(Some(true));
    let response = harness
        .api(
            "PUT",
            "/v1/address",
            Some(&other),
            Some(json!({"email": "me@example.org"})),
        )
        .await;
    assert_eq!(response.status, 502);
    assert_eq!(response.json()["error"]["code"], "mail_unavailable");
    harness.capture.fail_with(Some(false));
    let response = harness
        .api(
            "PUT",
            "/v1/address",
            Some(&other),
            Some(json!({"email": "me@example.org"})),
        )
        .await;
    assert_eq!(response.status, 400);
    assert_eq!(response.json()["error"]["code"], "address_refused");
    harness.stop().await;
}

#[tokio::test]
async fn nobody_can_be_sent_confirmation_mail_again_and_again_from_many_accounts() {
    let harness = Harness::start().await;
    let victim = json!({"email": "victim@example.org"});
    for account in ["acct_1", "acct_2", "acct_3"] {
        let token = harness.token(account);
        let response = harness
            .api("PUT", "/v1/address", Some(&token), Some(victim.clone()))
            .await;
        assert_eq!(response.status, 202, "{account}");
    }
    let token = harness.token("acct_4");
    let response = harness
        .api("PUT", "/v1/address", Some(&token), Some(victim.clone()))
        .await;
    assert_eq!(response.status, 429, "{}", response.body);
    assert!(response.header("retry-after").is_some());
    // Another destination is not affected.
    let other = json!({"email": "someone.else@example.org"});
    assert_eq!(
        harness
            .api("PUT", "/v1/address", Some(&token), Some(other))
            .await
            .status,
        202
    );
    harness.stop().await;
}

#[tokio::test]
async fn the_service_as_a_whole_starts_only_so_many_confirmation_messages_an_hour() {
    let harness = Harness::start_with(&[("SID_ALIAS_RATE_CONFIRM", "2")]).await;
    for (account, email) in [("acct_1", "a@example.org"), ("acct_2", "b@example.org")] {
        let token = harness.token(account);
        let response = harness
            .api(
                "PUT",
                "/v1/address",
                Some(&token),
                Some(json!({"email": email})),
            )
            .await;
        assert_eq!(response.status, 202);
    }
    let token = harness.token("acct_3");
    let response = harness
        .api(
            "PUT",
            "/v1/address",
            Some(&token),
            Some(json!({"email": "c@example.org"})),
        )
        .await;
    assert_eq!(response.status, 429);
    assert_eq!(harness.capture.sent().len(), 2);
    harness.stop().await;
}
