//! Pull, push and the heads of the synced collections (protocol 7).

use axum::{
    Json,
    extract::{Path, State},
    http::StatusCode,
};
use rusqlite::Connection;
use serde::Deserialize;
use serde_json::{Value, json};
use sid_token::scope;

use super::{ApiJson, ApiQuery};
use crate::{
    auth::Auth,
    config::EmailVerification,
    error::{ApiError, ApiResult},
    hub::Event,
    state::AppState,
    store::{
        accounts,
        records::{self, COLLECTIONS, Incoming, Outcome},
    },
    util::{decode, encode},
};

/// The most records in a pull page or a push batch.
const BATCH: usize = 500;

fn known(collection: &str) -> ApiResult<()> {
    if records::is_collection(collection) {
        Ok(())
    } else {
        Err(ApiError::unknown_collection())
    }
}

/// With verification required, an unverified account does not sync.
fn check_verified(conn: &Connection, required: bool, account: &str) -> ApiResult<()> {
    if required {
        let verified = accounts::by_id(conn, account)?.is_some_and(|row| row.verified_at.is_some());
        if !verified {
            return Err(ApiError::email_unverified());
        }
    }
    Ok(())
}

fn limit_hits(state: &AppState, account: &str) -> ApiResult<()> {
    state.rate(&format!("sync:{account}"), 600, 60)
}

pub async fn heads(State(state): State<AppState>, auth: Auth) -> ApiResult<Json<Value>> {
    auth.require(scope::SYNC)?;
    limit_hits(&state, &auth.account_id)?;
    let account = auth.account_id.clone();
    let required = state.config.email_verification == EmailVerification::Required;
    let default_quota = state.config.quota_bytes;
    let (heads, (used, limit)) = state
        .db
        .run(move |conn| {
            check_verified(conn, required, &account)?;
            Ok((
                records::heads(conn, &account)?,
                accounts::usage(conn, &account, default_quota)?,
            ))
        })
        .await?;
    let mut collections = serde_json::Map::new();
    for name in COLLECTIONS {
        let (seq, epoch) = heads
            .iter()
            .find(|(collection, _)| collection == name)
            .map_or((0, 0), |(_, head)| (head.seq, head.epoch));
        collections.insert(name.to_owned(), json!({ "head": seq, "epoch": epoch }));
    }
    Ok(Json(
        json!({ "collections": collections, "usage": { "used": used, "quota": limit } }),
    ))
}

#[derive(Deserialize)]
pub struct PullQuery {
    #[serde(default)]
    after: u64,
    #[serde(default)]
    limit: Option<usize>,
    #[serde(default)]
    epoch: Option<u64>,
}

pub async fn pull(
    State(state): State<AppState>,
    auth: Auth,
    Path(collection): Path<String>,
    ApiQuery(query): ApiQuery<PullQuery>,
) -> ApiResult<Json<Value>> {
    auth.require(scope::SYNC)?;
    known(&collection)?;
    limit_hits(&state, &auth.account_id)?;
    let limit = query.limit.unwrap_or(BATCH).clamp(1, BATCH);
    let account = auth.account_id.clone();
    let required = state.config.email_verification == EmailVerification::Required;
    let page = state
        .db
        .run(move |conn| {
            check_verified(conn, required, &account)?;
            records::pull(conn, &account, &collection, query.after, limit, query.epoch)
        })
        .await?;
    let records: Vec<Value> = page
        .records
        .iter()
        .map(|record| {
            json!({
                "id": record.id,
                "seq": record.seq,
                "updated_at": record.updated_at,
                "device": record.device,
                "deleted": record.deleted,
                "schema": record.schema,
                "payload": encode(&record.payload),
            })
        })
        .collect();
    Ok(Json(json!({
        "records": records,
        "next": page.next,
        "more": page.more,
        "head": page.head,
        "epoch": page.epoch,
        "reset": page.reset,
    })))
}

#[derive(Deserialize)]
pub struct PushBody {
    records: Vec<WireRecord>,
}

#[derive(Deserialize)]
struct WireRecord {
    id: String,
    updated_at: u64,
    #[serde(default)]
    deleted: bool,
    schema: u16,
    #[serde(default)]
    payload: String,
}

pub async fn push(
    State(state): State<AppState>,
    auth: Auth,
    Path(collection): Path<String>,
    ApiJson(body): ApiJson<PushBody>,
) -> ApiResult<Json<Value>> {
    auth.require(scope::SYNC)?;
    known(&collection)?;
    limit_hits(&state, &auth.account_id)?;
    if body.records.len() > BATCH {
        return Err(ApiError::payload_too_large("too many records in one batch"));
    }
    // A record whose payload is not base64url is refused by itself; the id stays so the answer can name it.
    let mut malformed = Vec::new();
    let mut incoming = Vec::with_capacity(body.records.len());
    for record in body.records {
        match decode(&record.payload) {
            Some(payload) => incoming.push(Incoming {
                id: record.id,
                updated_at: record.updated_at,
                deleted: record.deleted,
                schema: record.schema,
                payload,
            }),
            None => malformed.push(record.id),
        }
    }
    let (account, device) = (auth.account_id.clone(), auth.device_id.clone());
    let (now, now_millis) = (state.clock.now(), state.clock.now_millis());
    let default_quota = state.config.quota_bytes;
    let required = state.config.email_verification == EmailVerification::Required;
    let name = collection.clone();
    let pushed = state
        .db
        .run(move |conn| {
            check_verified(conn, required, &account)?;
            records::push(
                conn,
                &account,
                &name,
                &device,
                incoming,
                now,
                now_millis,
                default_quota,
            )
        })
        .await?;
    if pushed.applied > 0 {
        state.hub.publish(
            &auth.account_id,
            Event::Sync {
                collection: collection.clone(),
                head: pushed.head,
            },
        );
    }
    let mut results: Vec<Value> = pushed
        .results
        .iter()
        .map(|(id, outcome)| match outcome {
            Outcome::Applied(seq) => json!({ "id": id, "status": "applied", "seq": seq }),
            Outcome::Stale(seq) => json!({ "id": id, "status": "stale", "seq": seq }),
            Outcome::Rejected(reason) => json!({ "id": id, "status": "rejected", "error": reason }),
        })
        .collect();
    results.extend(
        malformed
            .into_iter()
            .map(|id| json!({ "id": id, "status": "rejected", "error": "bad_request" })),
    );
    Ok(Json(json!({
        "results": results,
        "head": pushed.head,
        "epoch": pushed.epoch,
        "used": pushed.used,
        "quota": pushed.limit,
    })))
}

pub async fn wipe_one(
    State(state): State<AppState>,
    auth: Auth,
    Path(collection): Path<String>,
) -> ApiResult<StatusCode> {
    auth.require(scope::SYNC)?;
    known(&collection)?;
    wipe(&state, &auth, &[collection]).await
}

pub async fn wipe_all(State(state): State<AppState>, auth: Auth) -> ApiResult<StatusCode> {
    auth.require(scope::SYNC)?;
    wipe(&state, &auth, &COLLECTIONS.map(str::to_owned)).await
}

async fn wipe(state: &AppState, auth: &Auth, collections: &[String]) -> ApiResult<StatusCode> {
    let account = auth.account_id.clone();
    let names = collections.to_vec();
    let heads = state
        .db
        .run(move |conn| {
            let tx = conn.transaction()?;
            let mut heads = Vec::new();
            for name in &names {
                records::wipe(&tx, &account, name)?;
                heads.push((name.clone(), records::head(&tx, &account, name)?.seq));
            }
            tx.commit()?;
            Ok(heads)
        })
        .await?;
    for (collection, head) in heads {
        state
            .hub
            .publish(&auth.account_id, Event::Sync { collection, head });
    }
    Ok(StatusCode::NO_CONTENT)
}
