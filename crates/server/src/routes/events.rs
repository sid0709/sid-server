//! The event stream and its long-poll fallback (protocol 9).

use std::{collections::BTreeMap, convert::Infallible, time::Duration};

use axum::{
    Json,
    extract::State,
    response::{
        IntoResponse, Response,
        sse::{Event as SseEvent, KeepAlive, Sse},
    },
};
use serde::Deserialize;
use serde_json::{Value, json};
use sid_token::scope;
use tokio::sync::{broadcast::error::RecvError, mpsc};
use tokio_stream::{StreamExt as _, wrappers::ReceiverStream};

use super::ApiQuery;
use crate::{
    auth::Auth,
    error::{ApiError, ApiResult},
    hub::Event,
    state::AppState,
    store::{inbox, records},
};

/// A stream ends after this long even when nothing is wrong, so that clients come back with a fresh token.
const MAX_STREAM_SECONDS: u64 = 5 * 60;
const PING_SECONDS: u64 = 20;

/// The heads of every collection and the newest inbox `seq` of a device.
fn snapshot(
    conn: &rusqlite::Connection,
    account: &str,
    device: &str,
    now: u64,
) -> ApiResult<(BTreeMap<String, u64>, u64)> {
    let mut heads: BTreeMap<String, u64> = records::COLLECTIONS
        .iter()
        .map(|name| ((*name).to_owned(), 0))
        .collect();
    for (collection, head) in records::heads(conn, account)? {
        heads.insert(collection, head.seq);
    }
    Ok((heads, inbox::latest_seq(conn, device, now)?))
}

fn sse(name: &str, data: &Value) -> SseEvent {
    SseEvent::default().event(name).data(data.to_string())
}

pub async fn stream(State(state): State<AppState>, auth: Auth) -> Result<Response, ApiError> {
    if !auth
        .scopes
        .iter()
        .any(|have| have == scope::SYNC || have == scope::INBOX)
    {
        return Err(ApiError::forbidden());
    }
    let subscription = state
        .hub
        .subscribe(
            &auth.account_id,
            &auth.device_id,
            state.config.max_streams_per_account,
        )
        .ok_or_else(|| ApiError::rate_limited(30))?;
    let (account, device) = (auth.account_id.clone(), auth.device_id.clone());
    let now = state.clock.now();
    let (heads, inbox_seq) = state
        .db
        .run({
            let (account, device) = (account.clone(), device.clone());
            move |conn| snapshot(conn, &account, &device, now)
        })
        .await?;

    let (tx, rx) = mpsc::channel::<SseEvent>(16);
    let mut shutdown = state.stop_signal();
    let deadline = (auth.expires_at.saturating_sub(now)).min(MAX_STREAM_SECONDS);
    tokio::spawn(async move {
        // Take the whole subscription, not just its receiver: its place at the hub is freed when the task ends.
        let mut subscription = subscription;
        let ready = json!({ "device": device, "heads": heads, "inbox": inbox_seq });
        if tx.send(sse("ready", &ready)).await.is_err() {
            return;
        }
        let end = tokio::time::sleep(Duration::from_secs(deadline.max(1)));
        tokio::pin!(end);
        loop {
            let event = tokio::select! {
                () = &mut end => return,
                _ = shutdown.changed() => return,
                received = subscription.events.recv() => received,
            };
            let message = match event {
                Ok(Event::Sync { collection, head }) => {
                    sse("sync", &json!({ "collection": collection, "head": head }))
                }
                Ok(Event::Inbox {
                    device: target,
                    id,
                    seq,
                }) => {
                    if target != device {
                        continue;
                    }
                    sse("inbox", &json!({ "id": id, "seq": seq }))
                }
                Ok(Event::DeviceRemoved { device: removed }) => {
                    if removed == device {
                        return;
                    }
                    continue;
                }
                Ok(Event::AccountDeleted) => return,
                // A device without the account key asks for it (docs/federated-sign-in.md 4.3). Every stream
                // here belongs to an enrolled device: a pending one has neither `sync` nor `inbox`.
                Ok(Event::Join { id }) => sse("join", &json!({ "id": id })),
                Ok(Event::JoinUpdate { id }) => sse("join-update", &json!({ "id": id })),
                Ok(Event::Deletion) => sse("deletion", &json!({})),
                Err(RecvError::Lagged(_)) => sse("resync", &json!({})),
                Err(RecvError::Closed) => return,
            };
            if tx.send(message).await.is_err() {
                return;
            }
        }
    });

    let body = ReceiverStream::new(rx).map(Ok::<_, Infallible>);
    let keep_alive = KeepAlive::new()
        .interval(Duration::from_secs(PING_SECONDS))
        .text("ping");
    Ok(Sse::new(body).keep_alive(keep_alive).into_response())
}

#[derive(Deserialize)]
pub struct PollQuery {
    #[serde(default)]
    wait: Option<u64>,
    #[serde(default)]
    heads: String,
    #[serde(default)]
    inbox: u64,
}

fn parse_heads(text: &str) -> BTreeMap<String, u64> {
    text.split(',')
        .filter_map(|pair| {
            let (name, seq) = pair.split_once(':')?;
            Some((name.to_owned(), seq.parse().ok()?))
        })
        .collect()
}

/// Answers as soon as a head or the inbox differs from what the client knows, or after `wait` seconds.
pub async fn poll(
    State(state): State<AppState>,
    auth: Auth,
    ApiQuery(query): ApiQuery<PollQuery>,
) -> ApiResult<Json<Value>> {
    if !auth
        .scopes
        .iter()
        .any(|have| have == scope::SYNC || have == scope::INBOX)
    {
        return Err(ApiError::forbidden());
    }
    state.rate(&format!("poll:{}", auth.device_id), 120, 60)?;
    let known = parse_heads(&query.heads);
    let wait = Duration::from_secs(query.wait.unwrap_or(25).min(30));
    // Subscribe first, then look: a change between the look and the wait still wakes us.
    let mut subscription = state
        .hub
        .subscribe(
            &auth.account_id,
            &auth.device_id,
            state.config.max_streams_per_account,
        )
        .ok_or_else(|| ApiError::rate_limited(30))?;
    let (account, device) = (auth.account_id.clone(), auth.device_id.clone());
    let differs = |heads: &BTreeMap<String, u64>, inbox_seq: u64| {
        inbox_seq > query.inbox
            || heads.iter().any(|(name, head)| {
                known.get(name).is_some_and(|seen| head > seen)
                    || (!known.contains_key(name) && *head > 0)
            })
    };
    let look = {
        let state = state.clone();
        let (account, device) = (account.clone(), device.clone());
        move || {
            let state = state.clone();
            let (account, device) = (account.clone(), device.clone());
            async move {
                let now = state.clock.now();
                state
                    .db
                    .run(move |conn| snapshot(conn, &account, &device, now))
                    .await
            }
        }
    };
    let (heads, inbox_seq) = look().await?;
    if differs(&heads, inbox_seq) {
        return Ok(Json(
            json!({ "changed": true, "heads": heads, "inbox": inbox_seq }),
        ));
    }
    let deadline = tokio::time::sleep(wait);
    tokio::pin!(deadline);
    let mut shutdown = state.stop_signal();
    loop {
        tokio::select! {
            () = &mut deadline => return Ok(Json(json!({ "changed": false }))),
            _ = shutdown.changed() => return Ok(Json(json!({ "changed": false }))),
            received = subscription.events.recv() => {
                match received {
                    Ok(Event::Join { .. }) => {
                        return Ok(Json(json!({ "changed": true, "heads": heads, "inbox": inbox_seq, "join": true })));
                    }
                    Ok(Event::JoinUpdate { .. }) => continue,
                    Ok(Event::Deletion) => {
                        return Ok(Json(json!({ "changed": true, "heads": heads, "inbox": inbox_seq, "deletion": true })));
                    }
                    Ok(Event::Inbox { device: target, .. }) if target != device => continue,
                    Ok(Event::DeviceRemoved { device: removed }) if removed == device => return Err(ApiError::unauthorized()),
                    Ok(Event::DeviceRemoved { .. }) => continue,
                    Ok(Event::AccountDeleted) => return Err(ApiError::unauthorized()),
                    _ => {}
                }
                let (heads, inbox_seq) = look().await?;
                if differs(&heads, inbox_seq) {
                    return Ok(Json(json!({ "changed": true, "heads": heads, "inbox": inbox_seq })));
                }
            }
        }
    }
}
