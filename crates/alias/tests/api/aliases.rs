use crate::common::{DOMAIN, Harness};
use serde_json::json;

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
