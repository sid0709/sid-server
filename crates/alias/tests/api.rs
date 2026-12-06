//! The HTTP API: who may call it, what it refuses, how the address confirmation works.

mod common;

use common::{DOMAIN, Harness, http};
use serde_json::json;
use sid_token::{Claims, scope};

#[tokio::test]
async fn only_a_valid_token_with_the_alias_scope_gets_in() {
    let harness = Harness::start().await;
    let none = http(harness.http, "GET", "/v1/aliases", None, None).await;
    assert_eq!(none.status, 401);
    assert_eq!(none.header("www-authenticate"), Some("Bearer"));
    assert_eq!(none.json()["error"]["code"], "unauthorized");

    for bad in ["Bearer garbage", "Basic abc", "Bearer ", "Bearer v1.a.b"] {
        let response = http(harness.http, "GET", "/v1/aliases", Some(bad.into()), None).await;
        assert_eq!(response.status, 401, "{bad}");
    }
    let wrong = harness.token_with("acct_a", &[scope::SYNC, scope::RELAY]);
    let response = harness.api("GET", "/v1/aliases", Some(&wrong), None).await;
    assert_eq!(response.status, 403);
    assert_eq!(response.json()["error"]["code"], "wrong_scope");

    let now = sid_svc::time::unix_now();
    let expired = harness.signer.sign(&Claims {
        sub: "acct_a".into(),
        dev: "d".into(),
        scp: vec![scope::ALIAS.into()],
        iat: now - 2000,
        exp: now - 1000,
    });
    assert_eq!(
        harness
            .api("GET", "/v1/aliases", Some(&expired), None)
            .await
            .status,
        401
    );
    let stranger = sid_token::Signer::from_seed([99; 32]).sign(&Claims {
        sub: "acct_a".into(),
        dev: "d".into(),
        scp: vec![scope::ALIAS.into()],
        iat: now,
        exp: now + 100,
    });
    assert_eq!(
        harness
            .api("GET", "/v1/aliases", Some(&stranger), None)
            .await
            .status,
        401
    );

    assert_eq!(
        http(harness.http, "GET", "/healthz", None, None).await.body,
        "ok"
    );
    harness.stop().await;
}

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

#[tokio::test]
async fn aliases_have_a_cap_labels_owners_and_a_clean_delete() {
    let harness = Harness::start_with(&[("SID_ALIAS_MAX_ALIASES", "2")]).await;
    let (a, b) = (harness.token("acct_a"), harness.token("acct_b"));

    let first = harness
        .api(
            "POST",
            "/v1/aliases",
            Some(&a),
            Some(json!({"label": "Shopping"})),
        )
        .await;
    assert_eq!(first.status, 201);
    let first = first.json();
    let address = first["address"].as_str().unwrap();
    assert!(address.ends_with(&format!("@{DOMAIN}")), "{address}");
    assert_eq!(
        (first["label"].as_str(), first["enabled"].as_bool()),
        (Some("Shopping"), Some(true))
    );
    assert_eq!(
        (first["forwarded"].as_u64(), first["blocked"].as_u64()),
        (Some(0), Some(0))
    );
    // No body at all is fine; a bad label is not.
    assert_eq!(
        harness
            .api("POST", "/v1/aliases", Some(&a), None)
            .await
            .status,
        201
    );
    let capped = harness.api("POST", "/v1/aliases", Some(&a), None).await;
    assert_eq!(
        (
            capped.status,
            capped.json()["error"]["code"].as_str().map(str::to_owned)
        ),
        (409, Some("alias_limit".into()))
    );
    let long = "x".repeat(65);
    assert_eq!(
        harness
            .api(
                "POST",
                "/v1/aliases",
                Some(&b),
                Some(json!({"label": long}))
            )
            .await
            .status,
        400
    );
    assert_eq!(
        harness
            .api(
                "POST",
                "/v1/aliases",
                Some(&b),
                Some(json!({"label": "tab\there"}))
            )
            .await
            .status,
        400
    );

    let list = harness
        .api("GET", "/v1/aliases", Some(&a), None)
        .await
        .json();
    assert_eq!(
        (list["domain"].as_str(), list["limit"].as_u64()),
        (Some(DOMAIN), Some(2))
    );
    assert_eq!(list["aliases"].as_array().unwrap().len(), 2);
    assert_eq!(list["address"]["state"], "none");

    let id = first["id"].as_str().unwrap();
    // Another account sees and changes nothing of it.
    assert_eq!(
        harness
            .api("GET", &format!("/v1/aliases/{id}"), Some(&b), None)
            .await
            .status,
        404
    );
    assert_eq!(
        harness
            .api(
                "PATCH",
                &format!("/v1/aliases/{id}"),
                Some(&b),
                Some(json!({"enabled": false}))
            )
            .await
            .status,
        404
    );
    assert_eq!(
        harness
            .api("DELETE", &format!("/v1/aliases/{id}"), Some(&b), None)
            .await
            .status,
        404
    );
    assert!(
        harness
            .api("GET", "/v1/aliases", Some(&b), None)
            .await
            .json()["aliases"]
            .as_array()
            .unwrap()
            .is_empty()
    );

    // Rename and switch.
    let patched = harness
        .api(
            "PATCH",
            &format!("/v1/aliases/{id}"),
            Some(&a),
            Some(json!({"label": "Shops", "enabled": false})),
        )
        .await
        .json();
    assert_eq!(
        (patched["label"].as_str(), patched["enabled"].as_bool()),
        (Some("Shops"), Some(false))
    );
    assert_eq!(
        harness
            .api(
                "PATCH",
                &format!("/v1/aliases/{id}"),
                Some(&a),
                Some(json!({"label": long}))
            )
            .await
            .status,
        400
    );

    // Delete frees a place; the deleted alias is gone from the list and the address is not reused.
    assert_eq!(
        harness
            .api("DELETE", &format!("/v1/aliases/{id}"), Some(&a), None)
            .await
            .status,
        204
    );
    assert_eq!(
        harness
            .api("DELETE", &format!("/v1/aliases/{id}"), Some(&a), None)
            .await
            .status,
        404
    );
    assert_eq!(
        harness
            .api("GET", &format!("/v1/aliases/{id}"), Some(&a), None)
            .await
            .status,
        404
    );
    let again = harness.api("POST", "/v1/aliases", Some(&a), None).await;
    assert_eq!(again.status, 201);
    assert_ne!(again.json()["address"].as_str().unwrap(), address);
    harness.stop().await;
}

#[tokio::test]
async fn requests_are_rate_limited_per_account() {
    let harness =
        Harness::start_with(&[("SID_ALIAS_RATE_API", "3"), ("SID_ALIAS_RATE_CREATE", "2")]).await;
    let token = harness.token("acct_a");
    let other = harness.token("acct_b");
    for _ in 0..3 {
        assert_eq!(
            harness
                .api("GET", "/v1/aliases", Some(&token), None)
                .await
                .status,
            200
        );
    }
    let limited = harness.api("GET", "/v1/aliases", Some(&token), None).await;
    assert_eq!(limited.status, 429);
    assert_eq!(limited.json()["error"]["code"], "rate_limited");
    assert!(limited.header("retry-after").is_some());
    // Another account is not affected, and creating aliases has its own, lower limit.
    assert_eq!(
        harness
            .api("POST", "/v1/aliases", Some(&other), None)
            .await
            .status,
        201
    );
    assert_eq!(
        harness
            .api("POST", "/v1/aliases", Some(&other), None)
            .await
            .status,
        201
    );
    assert_eq!(
        harness
            .api("POST", "/v1/aliases", Some(&other), None)
            .await
            .status,
        429
    );
    harness.stop().await;
}

#[tokio::test]
async fn deleting_the_account_removes_everything_and_keeps_the_addresses_unusable() {
    let harness = Harness::start().await;
    harness.verify("acct_a", "me@example.org").await;
    let alias = harness.alias("acct_a", "Private").await;
    let address = alias["address"].as_str().unwrap().to_owned();
    let token = harness.token("acct_a");
    assert_eq!(
        harness
            .api("DELETE", "/v1/account", Some(&token), None)
            .await
            .status,
        204
    );
    let list = harness
        .api("GET", "/v1/aliases", Some(&token), None)
        .await
        .json();
    assert!(list["aliases"].as_array().unwrap().is_empty());
    assert_eq!(list["address"]["state"], "none");
    let mut smtp = harness.smtp().await;
    smtp.ehlo().await;
    let (code, _) = smtp.deliver("ann@sender.example", &address, "x").await;
    assert_eq!(code, 550);
    // Nothing of the account is left in the database file's tables that holds a person's data.
    let database = std::fs::read(harness.dir.path().join("alias.db")).unwrap();
    let wal = std::fs::read(harness.dir.path().join("alias.db-wal")).unwrap_or_default();
    for bytes in [database, wal] {
        let text = String::from_utf8_lossy(&bytes);
        assert!(!text.contains("me@example.org"));
        assert!(!text.contains("Private"));
    }
    harness.stop().await;
}

#[tokio::test]
async fn the_operators_tools_need_the_admin_token_and_are_off_without_one() {
    let harness = Harness::start().await;
    let stats = |auth: Option<String>| http(harness.http, "GET", "/admin/stats", auth, None);
    assert_eq!(stats(None).await.status, 401);
    assert_eq!(stats(Some("Bearer nope".into())).await.status, 401);
    // An access token is not an admin token.
    assert_eq!(
        stats(Some(format!("Bearer {}", harness.token("acct_a"))))
            .await
            .status,
        401
    );
    let ok = stats(Some(format!("Bearer {}", common::ADMIN))).await;
    assert_eq!(ok.status, 200);
    assert_eq!(ok.json()["accounts"], 0);
    harness.stop().await;

    let harness = Harness::start_with(&[("SID_ALIAS_ADMIN_TOKEN", "")]).await;
    assert_eq!(
        http(
            harness.http,
            "GET",
            "/admin/stats",
            Some("Bearer anything".into()),
            None
        )
        .await
        .status,
        404
    );
    harness.stop().await;
}

#[tokio::test]
async fn big_request_bodies_are_refused() {
    let harness = Harness::start().await;
    let token = harness.token("acct_a");
    let big = json!({ "label": "x".repeat(40_000) });
    let response = harness
        .api("POST", "/v1/aliases", Some(&token), Some(big))
        .await;
    assert_eq!(response.status, 413);
    harness.stop().await;
}
