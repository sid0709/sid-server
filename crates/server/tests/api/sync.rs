//! Sync over HTTP, deletions, full accounts, wipes and tombstones.

use super::*;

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

