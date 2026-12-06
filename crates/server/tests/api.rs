//! The service through its HTTP interface, in-process (no sockets except where a test streams events). The
//! client library is not used here: keys and ciphertext are random bytes, because the server treats them as such.
//! The interop suite (`interop/`) runs the real client against the real service.

use std::sync::Arc;

use axum::{
    Router,
    body::Body,
    http::{HeaderMap, Request, StatusCode},
};
use serde_json::{Value, json};
use sid_server::{
    AppState, Config, app, build_state_with,
    mail::MemoryMailer,
    maintenance,
    push::NoPush,
    util::{encode, random_bytes, random_id},
};
use tower::ServiceExt;

struct Harness {
    state: AppState,
    app: Router,
    mailer: Arc<MemoryMailer>,
}

impl Harness {
    fn new() -> Self {
        Self::with(|_| {})
    }

    fn with(adjust: impl FnOnce(&mut Config)) -> Self {
        let mut config = Config::for_tests();
        adjust(&mut config);
        let mailer = Arc::new(MemoryMailer::default());
        let state = build_state_with(config, mailer.clone(), Arc::new(NoPush)).unwrap();
        Self {
            app: app(state.clone()),
            state,
            mailer,
        }
    }

    async fn call(
        &self,
        method: &str,
        path: &str,
        token: Option<&str>,
        body: Option<Value>,
    ) -> (StatusCode, Value, HeaderMap) {
        let mut request = Request::builder().method(method).uri(path);
        if let Some(token) = token {
            request = request.header("authorization", format!("Bearer {token}"));
        }
        let body = match body {
            Some(body) => {
                request = request.header("content-type", "application/json");
                Body::from(body.to_string())
            }
            None => Body::empty(),
        };
        let response = self
            .app
            .clone()
            .oneshot(request.body(body).unwrap())
            .await
            .unwrap();
        let (parts, body) = response.into_parts();
        let bytes = axum::body::to_bytes(body, 64 * 1024 * 1024).await.unwrap();
        let value = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
        (parts.status, value, parts.headers)
    }

    async fn json(
        &self,
        method: &str,
        path: &str,
        token: Option<&str>,
        body: Option<Value>,
    ) -> (StatusCode, Value) {
        let (status, value, _) = self.call(method, path, token, body).await;
        (status, value)
    }

    /// Registers an account with random keys; the keys are what a client would have derived.
    async fn register(&self, email: &str) -> Signed {
        let person = Person::new(email);
        let (status, answer) = self
            .json("POST", "/v1/accounts", None, Some(person.register_body()))
            .await;
        assert_eq!(status, StatusCode::CREATED, "{answer}");
        person.signed_in(&answer)
    }

    async fn login(&self, person: &Person, device: &Kit) -> (StatusCode, Value) {
        self.json(
            "POST",
            "/v1/sessions",
            None,
            Some(person.login_body(device)),
        )
        .await
    }
}

#[derive(Clone)]
struct Kit {
    id: String,
    public_key: String,
}

impl Kit {
    fn new() -> Self {
        Self {
            id: random_id(),
            public_key: encode(random_bytes::<32>()),
        }
    }

    fn body(&self, name: &str) -> Value {
        json!({ "id": self.id, "name": name, "platform": "macos", "public_key": self.public_key })
    }
}

#[derive(Clone)]
struct Person {
    email: String,
    auth_key: String,
    wrapped_ak: String,
    recovery_auth: String,
    recovery_wrapped: String,
    kit: Kit,
}

struct Signed {
    person: Person,
    account_id: String,
    access: String,
    refresh: String,
}

impl Person {
    fn new(email: &str) -> Self {
        Self {
            email: email.to_owned(),
            auth_key: encode(random_bytes::<32>()),
            wrapped_ak: encode(random_bytes::<73>()),
            recovery_auth: encode(random_bytes::<32>()),
            recovery_wrapped: encode(random_bytes::<73>()),
            kit: Kit::new(),
        }
    }

    fn register_body(&self) -> Value {
        json!({
            "email": self.email,
            "auth_key": self.auth_key,
            "kdf": { "alg": "argon2id", "m": 65536, "t": 3, "p": 1 },
            "wrapped_ak": self.wrapped_ak,
            "recovery": { "auth": self.recovery_auth, "wrapped_ak": self.recovery_wrapped },
            "device": self.kit.body("First"),
        })
    }

    fn login_body(&self, device: &Kit) -> Value {
        json!({ "email": self.email, "auth_key": self.auth_key, "device": device.body("Second") })
    }

    fn signed_in(&self, answer: &Value) -> Signed {
        Signed {
            person: self.clone(),
            account_id: answer["account_id"].as_str().unwrap().to_owned(),
            access: answer["session"]["access_token"]
                .as_str()
                .unwrap()
                .to_owned(),
            refresh: answer["session"]["refresh_token"]
                .as_str()
                .unwrap()
                .to_owned(),
        }
    }
}

fn record(id: &str, updated_at: u64, fill: u8) -> Value {
    json!({ "id": id, "updated_at": updated_at, "schema": 1, "payload": encode(vec![fill; 60]) })
}

fn now_millis(h: &Harness) -> u64 {
    h.state.clock.now_millis()
}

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

#[tokio::test]
async fn sync_over_http_applies_the_newest_and_reports_the_rest() {
    let h = Harness::new();
    let first = h.register("kim@example.com").await;
    let kit = Kit::new();
    let (_, answer) = h.login(&first.person, &kit).await;
    let second = first.person.signed_in(&answer);
    let id = random_id();
    let t = now_millis(&h);

    let (status, pushed) = h
        .json(
            "POST",
            "/v1/sync/bookmarks",
            Some(&first.access),
            Some(json!({ "records": [record(&id, t, 1)] })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{pushed}");
    assert_eq!(pushed["results"][0]["status"], "applied");
    assert_eq!(pushed["head"], 1);
    // The second device edits with an older clock: acknowledged as stale.
    let (_, stale) = h
        .json(
            "POST",
            "/v1/sync/bookmarks",
            Some(&second.access),
            Some(json!({ "records": [record(&id, t - 1, 2)] })),
        )
        .await;
    assert_eq!(stale["results"][0]["status"], "stale");
    assert_eq!(stale["results"][0]["seq"], 1);
    // A newer edit wins, and the first device pulls it.
    let (_, newer) = h
        .json(
            "POST",
            "/v1/sync/bookmarks",
            Some(&second.access),
            Some(json!({ "records": [record(&id, t + 5, 3)] })),
        )
        .await;
    assert_eq!(newer["results"][0]["status"], "applied");
    let (_, page) = h
        .json(
            "GET",
            "/v1/sync/bookmarks?after=1",
            Some(&first.access),
            None,
        )
        .await;
    assert_eq!(page["records"].as_array().unwrap().len(), 1);
    assert_eq!(page["records"][0]["device"], kit.id);
    assert_eq!(page["next"], 2);
    assert_eq!(page["more"], false);
    assert_eq!(page["reset"], Value::Null);
    // A record from far in the future is refused by itself; the rest of the batch is stored.
    let other = random_id();
    let batch =
        json!({ "records": [record(&random_id(), t + 3 * 86_400_000, 1), record(&other, t, 1)] });
    let (_, mixed) = h
        .json("POST", "/v1/sync/history", Some(&first.access), Some(batch))
        .await;
    assert_eq!(mixed["results"][0]["status"], "rejected");
    assert_eq!(mixed["results"][0]["error"], "bad_timestamp");
    assert_eq!(mixed["results"][1]["status"], "applied");
    // Unknown collections, bad batches and bad queries have their codes.
    assert_eq!(
        h.json("GET", "/v1/sync/cards", Some(&first.access), None)
            .await
            .1["error"]["code"],
        "unknown_collection"
    );
    let (status, body) = h
        .json(
            "POST",
            "/v1/sync/history",
            Some(&first.access),
            Some(json!({ "records": "nope" })),
        )
        .await;
    assert_eq!(
        (status, body["error"]["code"].as_str()),
        (StatusCode::BAD_REQUEST, Some("bad_request"))
    );
    let (status, _) = h
        .json(
            "GET",
            "/v1/sync/history?after=abc",
            Some(&first.access),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    // The heads of every collection in one call.
    let (_, heads) = h.json("GET", "/v1/sync", Some(&first.access), None).await;
    assert_eq!(heads["collections"]["bookmarks"]["head"], 2);
    assert_eq!(heads["collections"]["history"]["head"], 1);
    assert_eq!(heads["collections"]["passwords"]["head"], 0);
    assert!(heads["usage"]["used"].as_u64().unwrap() > 0);
}

#[tokio::test]
async fn a_deletion_without_a_seal_is_refused() {
    let h = Harness::new();
    let first = h.register("kim@example.com").await;
    let t = now_millis(&h);
    let bare = json!({ "records": [{ "id": random_id(), "updated_at": t, "schema": 1, "deleted": true }] });
    let (status, answer) = h
        .json("POST", "/v1/sync/history", Some(&first.access), Some(bare))
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(answer["results"][0]["status"], "rejected");
    assert_eq!(answer["results"][0]["error"], "bad_request");
}

#[tokio::test]
async fn a_full_account_says_so_clearly() {
    let h = Harness::with(|config| config.quota_bytes = 400);
    let first = h.register("kim@example.com").await;
    let t = now_millis(&h);
    let batch = |ids: &[&str]| json!({ "records": ids.iter().map(|id| record(id, t, 1)).collect::<Vec<_>>() });
    let (a, b, c, d) = (random_id(), random_id(), random_id(), random_id());
    let (status, _) = h
        .json(
            "POST",
            "/v1/sync/passwords",
            Some(&first.access),
            Some(batch(&[&a, &b])),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let (status, body) = h
        .json(
            "POST",
            "/v1/sync/passwords",
            Some(&first.access),
            Some(batch(&[&c, &d])),
        )
        .await;
    assert_eq!(status, StatusCode::PAYLOAD_TOO_LARGE);
    assert_eq!(body["error"]["code"], "quota_exceeded");
    assert_eq!(body["error"]["limit"], 400);
    assert_eq!(body["error"]["used"], 248);
    // Nothing of the refused batch was kept.
    let (_, page) = h
        .json(
            "GET",
            "/v1/sync/passwords?after=0",
            Some(&first.access),
            None,
        )
        .await;
    assert_eq!(page["records"].as_array().unwrap().len(), 2);
    // A delete is accepted at the limit.
    let tombstone = json!({ "records": [{
        "id": a, "updated_at": t + 1, "schema": 1, "deleted": true, "payload": encode(vec![9u8; 45]),
    }] });
    let (status, answer) = h
        .json(
            "POST",
            "/v1/sync/passwords",
            Some(&first.access),
            Some(tombstone),
        )
        .await;
    assert_eq!(answer["results"][0]["status"], "applied");
    assert_eq!(status, StatusCode::OK);
}

#[tokio::test]
async fn wiping_a_collection_starts_the_other_devices_over() {
    let h = Harness::new();
    let first = h.register("kim@example.com").await;
    let t = now_millis(&h);
    let id = random_id();
    h.json(
        "POST",
        "/v1/sync/settings",
        Some(&first.access),
        Some(json!({ "records": [record(&id, t, 1)] })),
    )
    .await;
    let (status, _) = h
        .json("DELETE", "/v1/sync/settings", Some(&first.access), None)
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (_, page) = h
        .json(
            "GET",
            "/v1/sync/settings?after=1&epoch=0",
            Some(&first.access),
            None,
        )
        .await;
    assert_eq!(page["reset"], "wipe");
    assert_eq!(page["epoch"], 1);
    assert!(page["records"].as_array().unwrap().is_empty());
    let (_, page) = h
        .json(
            "GET",
            "/v1/sync/settings?after=0&epoch=1",
            Some(&first.access),
            None,
        )
        .await;
    assert_eq!(page["reset"], Value::Null);
}

#[tokio::test]
async fn old_tombstones_go_and_late_devices_are_told() {
    let h = Harness::new();
    let first = h.register("kim@example.com").await;
    let t = now_millis(&h);
    let (keep, gone) = (random_id(), random_id());
    h.json(
        "POST",
        "/v1/sync/history",
        Some(&first.access),
        Some(json!({ "records": [record(&keep, t, 1), record(&gone, t, 1)] })),
    )
    .await;
    h.json("POST", "/v1/sync/history", Some(&first.access), Some(json!({ "records": [{ "id": gone, "updated_at": t + 1, "schema": 1, "deleted": true, "payload": encode(vec![9u8; 45]) }] }))).await;
    assert_eq!(maintenance::run_once(&h.state).await.unwrap().tombstones, 0);
    h.state.clock.advance(91 * 86_400);
    // The tokens expired too; sign in again for a fresh one.
    let (_, answer) = h.login(&first.person, &Kit::new()).await;
    let access = answer["session"]["access_token"]
        .as_str()
        .unwrap()
        .to_owned();
    let removed = maintenance::run_once(&h.state).await.unwrap();
    assert_eq!(removed.tombstones, 1);
    let (_, page) = h
        .json("GET", "/v1/sync/history?after=1", Some(&access), None)
        .await;
    assert_eq!(page["reset"], "horizon");
    assert_eq!(page["records"].as_array().unwrap().len(), 1);
}

#[tokio::test]
async fn changing_the_password_signs_the_other_devices_out() {
    let h = Harness::new();
    let first = h.register("kim@example.com").await;
    let kit = Kit::new();
    let (_, answer) = h.login(&first.person, &kit).await;
    let second = first.person.signed_in(&answer);
    let new_auth = encode(random_bytes::<32>());
    let new_wrapped = encode(random_bytes::<73>());
    let change = json!({
        "auth_key": first.person.auth_key, "new_auth_key": new_auth,
        "kdf": { "alg": "argon2id", "m": 32768, "t": 3, "p": 1 }, "wrapped_ak": new_wrapped,
    });
    // The old password is checked first.
    let mut wrong = change.clone();
    wrong["auth_key"] = json!(encode(random_bytes::<32>()));
    let (status, body) = h
        .json(
            "POST",
            "/v1/account/password",
            Some(&first.access),
            Some(wrong),
        )
        .await;
    assert_eq!(
        (status, body["error"]["code"].as_str()),
        (StatusCode::UNAUTHORIZED, Some("invalid_credentials"))
    );
    let (status, _) = h
        .json(
            "POST",
            "/v1/account/password",
            Some(&first.access),
            Some(change),
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    // The other device is out; this one stays; the new password and wrap and parameters are in force.
    assert_eq!(
        h.json("GET", "/v1/account", Some(&second.access), None)
            .await
            .0,
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        h.json("GET", "/v1/account", Some(&first.access), None)
            .await
            .0,
        StatusCode::OK
    );
    assert_eq!(
        h.login(&first.person, &Kit::new()).await.0,
        StatusCode::UNAUTHORIZED
    );
    let mut changed = first.person.clone();
    changed.auth_key = new_auth;
    let (status, answer) = h.login(&changed, &Kit::new()).await;
    assert_eq!(status, StatusCode::OK, "{answer}");
    assert_eq!(answer["wrapped_ak"], new_wrapped);
    assert_eq!(answer["kdf"]["m"], 32768);
    // Too weak parameters are refused.
    let weak = json!({ "auth_key": changed.auth_key, "new_auth_key": encode(random_bytes::<32>()),
        "kdf": { "alg": "argon2id", "m": 1024, "t": 1, "p": 1 }, "wrapped_ak": encode(random_bytes::<73>()) });
    let token = answer["session"]["access_token"].as_str().unwrap();
    let (status, body) = h
        .json("POST", "/v1/account/password", Some(token), Some(weak))
        .await;
    assert_eq!(
        (status, body["error"]["code"].as_str()),
        (StatusCode::BAD_REQUEST, Some("bad_kdf"))
    );
}

#[tokio::test]
async fn the_recovery_key_sets_a_new_password_and_removes_every_old_session() {
    let h = Harness::new();
    let first = h.register("kim@example.com").await;
    let begin = json!({ "email": "kim@example.com", "recovery_auth": first.person.recovery_auth });
    // A wrong recovery key and an unknown email are the same answer.
    let wrong =
        json!({ "email": "kim@example.com", "recovery_auth": encode(random_bytes::<32>()) });
    let (s1, b1) = h
        .json("POST", "/v1/recovery/begin", None, Some(wrong))
        .await;
    let unknown =
        json!({ "email": "nobody@example.com", "recovery_auth": encode(random_bytes::<32>()) });
    let (s2, b2) = h
        .json("POST", "/v1/recovery/begin", None, Some(unknown))
        .await;
    assert_eq!(
        (s1, s2),
        (StatusCode::UNAUTHORIZED, StatusCode::UNAUTHORIZED)
    );
    assert_eq!(b1, b2);
    let (status, started) = h
        .json("POST", "/v1/recovery/begin", None, Some(begin))
        .await;
    assert_eq!(status, StatusCode::OK, "{started}");
    assert_eq!(started["wrapped_ak"], first.person.recovery_wrapped);
    let session = started["recovery_session"].as_str().unwrap().to_owned();
    let new_auth = encode(random_bytes::<32>());
    let new_wrapped = encode(random_bytes::<73>());
    let new_kit = Kit::new();
    let complete = json!({
        "recovery_session": session, "new_auth_key": new_auth,
        "kdf": { "alg": "argon2id", "m": 65536, "t": 3, "p": 1 }, "wrapped_ak": new_wrapped,
        "device": new_kit.body("After recovery"),
    });
    let (status, done) = h
        .json(
            "POST",
            "/v1/recovery/complete",
            None,
            Some(complete.clone()),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{done}");
    assert_eq!(done["wrapped_ak"], new_wrapped);
    // The old device and the old password are gone; the recovery session works once.
    assert_eq!(
        h.json("GET", "/v1/account", Some(&first.access), None)
            .await
            .0,
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        h.login(&first.person, &Kit::new()).await.0,
        StatusCode::UNAUTHORIZED
    );
    let new_token = done["session"]["access_token"].as_str().unwrap();
    let (_, account) = h.json("GET", "/v1/account", Some(new_token), None).await;
    assert_eq!(account["devices"], 1);
    let (status, _) = h
        .json("POST", "/v1/recovery/complete", None, Some(complete))
        .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    // The recovery key still works afterwards, and can be replaced.
    let rotate = json!({ "auth_key": new_auth, "recovery": { "auth": encode(random_bytes::<32>()), "wrapped_ak": encode(random_bytes::<73>()) } });
    let (status, _) = h
        .json(
            "POST",
            "/v1/account/recovery-key",
            Some(new_token),
            Some(rotate),
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, _) = h
        .json(
            "POST",
            "/v1/recovery/begin",
            None,
            Some(
                json!({ "email": "kim@example.com", "recovery_auth": first.person.recovery_auth }),
            ),
        )
        .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
}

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

#[tokio::test]
async fn deleting_and_exporting_need_the_password_again() {
    let h = Harness::new();
    let first = h.register("kim@example.com").await;
    let t = now_millis(&h);
    h.json(
        "POST",
        "/v1/sync/bookmarks",
        Some(&first.access),
        Some(json!({ "records": [record(&random_id(), t, 1)] })),
    )
    .await;
    let wrong = json!({ "auth_key": encode(random_bytes::<32>()) });
    assert_eq!(
        h.json(
            "POST",
            "/v1/account/export",
            Some(&first.access),
            Some(wrong.clone())
        )
        .await
        .0,
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        h.json(
            "POST",
            "/v1/account/delete",
            Some(&first.access),
            Some(wrong)
        )
        .await
        .0,
        StatusCode::UNAUTHORIZED
    );
    let right = json!({ "auth_key": first.person.auth_key });
    let (status, export) = h
        .json(
            "POST",
            "/v1/account/export",
            Some(&first.access),
            Some(right.clone()),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(export["format"], "sid-export-v1");
    assert_eq!(export["account"]["wrapped_ak"], first.person.wrapped_ak);
    assert_eq!(
        export["collections"]["bookmarks"].as_array().unwrap().len(),
        1
    );
    assert_eq!(export["devices"].as_array().unwrap().len(), 1);
    let text = export.to_string();
    assert!(!text.contains(&first.person.auth_key) && !text.contains("auth_hash"));
    assert_eq!(
        h.json(
            "POST",
            "/v1/account/delete",
            Some(&first.access),
            Some(right)
        )
        .await
        .0,
        StatusCode::NO_CONTENT
    );
    assert_eq!(
        h.json("GET", "/v1/account", Some(&first.access), None)
            .await
            .0,
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        h.login(&first.person, &Kit::new()).await.0,
        StatusCode::UNAUTHORIZED
    );
    // The address can be used for a new account.
    assert_eq!(
        h.json(
            "POST",
            "/v1/accounts",
            None,
            Some(Person::new("kim@example.com").register_body())
        )
        .await
        .0,
        StatusCode::CREATED
    );
}

#[tokio::test]
async fn verification_by_mail_gates_sync_when_required() {
    use sid_server::config::{EmailVerification, SmtpConfig};
    let h = Harness::with(|config| {
        config.email_verification = EmailVerification::Required;
        config.smtp = Some(SmtpConfig {
            url: "smtp://unused".into(),
            from: "Sid <no-reply@example.com>".into(),
        });
        config.public_url = "https://sid.example".into();
    });
    let first = h.register("kim@example.com").await;
    let mails = h.mailer.sent();
    assert_eq!(mails.len(), 1);
    assert_eq!(mails[0].to, "kim@example.com");
    let link = mails[0]
        .text
        .lines()
        .find(|line| line.starts_with("https://sid.example/v1/verify?token="))
        .unwrap();
    let token = link.split("token=").nth(1).unwrap().to_owned();
    // Until the address is confirmed, sync and send-tab answer with the reason.
    let (status, body) = h
        .json("GET", "/v1/sync/bookmarks", Some(&first.access), None)
        .await;
    assert_eq!(
        (status, body["error"]["code"].as_str()),
        (StatusCode::FORBIDDEN, Some("email_unverified"))
    );
    // The mailed page shows a button, and posting the token confirms.
    let request = Request::builder()
        .uri(format!("/v1/verify?token={token}"))
        .body(Body::empty())
        .unwrap();
    let page = h.app.clone().oneshot(request).await.unwrap();
    assert_eq!(page.status(), StatusCode::OK);
    let html = String::from_utf8(
        axum::body::to_bytes(page.into_body(), 1 << 20)
            .await
            .unwrap()
            .to_vec(),
    )
    .unwrap();
    assert!(html.contains(&token) && html.contains("<form"));
    let form = Request::builder()
        .method("POST")
        .uri("/v1/verify")
        .header("content-type", "application/x-www-form-urlencoded")
        .body(Body::from(format!("token={token}")))
        .unwrap();
    assert_eq!(
        h.app.clone().oneshot(form).await.unwrap().status(),
        StatusCode::OK
    );
    assert_eq!(
        h.json("GET", "/v1/sync/bookmarks", Some(&first.access), None)
            .await
            .0,
        StatusCode::OK
    );
    // The token works once; a made-up one never.
    assert_eq!(
        h.json("POST", "/v1/verify", None, Some(json!({ "token": token })))
            .await
            .0,
        StatusCode::BAD_REQUEST
    );
    assert_eq!(
        h.json(
            "POST",
            "/v1/verify",
            None,
            Some(json!({ "token": encode(random_bytes::<32>()) }))
        )
        .await
        .0,
        StatusCode::BAD_REQUEST
    );
    assert_eq!(
        h.json("GET", "/v1/account", Some(&first.access), None)
            .await
            .1["verified"],
        true
    );
}

#[tokio::test]
async fn sign_up_can_be_closed_or_need_an_invite() {
    let closed = Harness::with(|config| config.registration_open = false);
    let (status, body) = closed
        .json(
            "POST",
            "/v1/accounts",
            None,
            Some(Person::new("a@b.co").register_body()),
        )
        .await;
    assert_eq!(
        (status, body["error"]["code"].as_str()),
        (StatusCode::FORBIDDEN, Some("registration_closed"))
    );
    let invited = Harness::with(|config| config.invite_code = Some("open-sesame".into()));
    let mut body = Person::new("a@b.co").register_body();
    assert_eq!(
        invited
            .json("POST", "/v1/accounts", None, Some(body.clone()))
            .await
            .0,
        StatusCode::FORBIDDEN
    );
    body["invite"] = json!("open-sesame");
    assert_eq!(
        invited
            .json("POST", "/v1/accounts", None, Some(body))
            .await
            .0,
        StatusCode::CREATED
    );
}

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
