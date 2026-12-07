use crate::common;
use crate::common::{Harness, http};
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
