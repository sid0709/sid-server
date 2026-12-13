//! Join requests (`docs/federated-sign-in.md` 4.3): a device without the account key asks for it; an enrolled device
//! shows the request with its match code and, once the person compares the codes and approves, answers with the key
//! sealed to the asking device. The server passes the request and the answer along and cannot open the answer.

use std::time::Duration;

use axum::{
    Json,
    extract::{Path, State},
    http::StatusCode,
};
use serde::Deserialize;
use serde_json::{Value, json};
use sid_token::scope;

use super::{ApiJson, ApiQuery};
use crate::{
    auth::Auth,
    error::{ApiError, ApiResult},
    hub::Event,
    push::{PushKind, PushTarget, Wake},
    state::AppState,
    store::{
        accounts, devices,
        joins::{self, JoinRow, JoinState, TTL_SECONDS},
    },
    util::{decode, encode, is_id, random_id},
    validate,
};

/// Requests one account may make in a day, and refused or unanswered ones after which it may make none that day.
const MAX_A_DAY: usize = 10;
const MAX_REFUSED_A_DAY: usize = 5;
/// The shortest grant: the format byte, an ephemeral key, a nonce, the 32-byte account key and the tag.
const MIN_GRANT: usize = 1 + 32 + 24 + 32 + 16;
const MAX_GRANT: usize = 1024;

fn request_json(join: &JoinRow, device: Option<&devices::DeviceRow>, now: u64) -> Value {
    json!({
        "id": join.id,
        "state": join.shown_state(now),
        "created_at": join.created_at,
        "expires_at": join.expires_at,
        "device": device.map(|device| json!({
            "id": device.id,
            "name": device.name,
            "platform": device.platform,
            "public_key": encode(&join.public_key),
        })),
    })
}

/// `POST /v1/join`: the calling device asks for the account key. An open request of the device is answered again.
pub async fn ask(
    State(state): State<AppState>,
    auth: Auth,
) -> ApiResult<(StatusCode, Json<Value>)> {
    auth.require(scope::JOIN)?;
    let now = state.clock.now();
    let (account, device_id) = (auth.account_id.clone(), auth.device_id.clone());
    let (join, fresh, wake) = state
        .db
        .run(move |conn| {
            let device = devices::get(conn, &device_id)?.ok_or_else(ApiError::unauthorized)?;
            if device.enrolled {
                return Err(ApiError::already_enrolled());
            }
            let row = accounts::by_id(conn, &account)?.ok_or_else(ApiError::unauthorized)?;
            if !row.has_keys() {
                return Err(ApiError::no_keys());
            }
            if let Some(open) = joins::open_of_device(conn, &device_id, now)? {
                return Ok((open, false, Vec::new()));
            }
            let (made, refused) =
                joins::made_and_refused(conn, &account, now.saturating_sub(86_400), now)?;
            if made >= MAX_A_DAY || refused >= MAX_REFUSED_A_DAY {
                return Err(ApiError::rate_limited(3600));
            }
            let join = JoinRow {
                id: random_id(),
                account_id: account.clone(),
                device_id: device.id.clone(),
                public_key: device.public_key.clone(),
                state: JoinState::Open,
                sealed: None,
                key_proof: None,
                answered_by: None,
                created_at: now,
                expires_at: now + TTL_SECONDS,
            };
            let tx = conn.transaction()?;
            joins::insert(&tx, &join)?;
            tx.commit()?;
            // The enrolled devices that can be woken by a push.
            let wake: Vec<(String, PushTarget)> = devices::list(conn, &account)?
                .into_iter()
                .filter(|other| other.enrolled)
                .filter_map(|other| {
                    let kind = PushKind::from_name(other.push_provider.as_deref()?)?;
                    Some((
                        other.id,
                        PushTarget {
                            kind,
                            token: other.push_token?,
                        },
                    ))
                })
                .collect();
            Ok((join, true, wake))
        })
        .await?;
    if fresh {
        state.hub.publish(
            &auth.account_id,
            Event::Join {
                id: join.id.clone(),
            },
        );
        for (device, target) in wake {
            if !state.hub.is_online(&auth.account_id, &device) {
                state.push.wake(&target, Wake::Join);
            }
        }
    }
    let status = if fresh {
        StatusCode::CREATED
    } else {
        StatusCode::OK
    };
    Ok((
        status,
        Json(
            json!({ "id": join.id, "created_at": join.created_at, "expires_at": join.expires_at }),
        ),
    ))
}

/// `GET /v1/join`: the requests an enrolled device can answer.
pub async fn list(State(state): State<AppState>, auth: Auth) -> ApiResult<Json<Value>> {
    auth.require(scope::SYNC)?;
    let now = state.clock.now();
    let account = auth.account_id.clone();
    let requests = state
        .db
        .run(move |conn| {
            let mut out = Vec::new();
            for join in joins::open_of_account(conn, &account, now)? {
                let device = devices::get(conn, &join.device_id)?;
                out.push(request_json(&join, device.as_ref(), now));
            }
            Ok(out)
        })
        .await?;
    Ok(Json(json!({ "requests": requests })))
}

#[derive(Deserialize)]
pub struct WaitQuery {
    #[serde(default)]
    wait: Option<u64>,
}

/// The request, when the caller is its device or an enrolled device of its account.
async fn load(
    state: &AppState,
    auth: &Auth,
    id: &str,
) -> ApiResult<(JoinRow, Option<devices::DeviceRow>)> {
    if !is_id(id) {
        return Err(ApiError::not_found());
    }
    let (id, account) = (id.to_owned(), auth.account_id.clone());
    let (join, device) = state
        .db
        .run(move |conn| {
            let join = joins::get(conn, &id)?.ok_or_else(ApiError::not_found)?;
            let device = devices::get(conn, &join.device_id)?;
            Ok((join, device))
        })
        .await?;
    let own = join.device_id == auth.device_id;
    if join.account_id != account || !(own || auth.enrolled) {
        return Err(ApiError::not_found());
    }
    Ok((join, device))
}

/// `GET /v1/join/{id}?wait=25`: the request's state. Its own device gets the grant once there is one, and may wait
/// up to 30 seconds for an answer.
pub async fn show(
    State(state): State<AppState>,
    auth: Auth,
    Path(id): Path<String>,
    ApiQuery(query): ApiQuery<WaitQuery>,
) -> ApiResult<Json<Value>> {
    if !auth
        .scopes
        .iter()
        .any(|have| have == scope::JOIN || have == scope::SYNC)
    {
        return Err(ApiError::forbidden());
    }
    state.rate(&format!("join-read:{}", auth.device_id), 120, 60)?;
    let (mut join, mut device) = load(&state, &auth, &id).await?;
    let own = join.device_id == auth.device_id;
    let wait = query.wait.unwrap_or(0).min(30);
    if own && wait > 0 && join.is_open(state.clock.now()) {
        // Subscribe, then look again: an answer between the look and the wait still wakes this one.
        let mut subscription = state
            .hub
            .subscribe(
                &auth.account_id,
                &auth.device_id,
                state.config.max_streams_per_account,
            )
            .ok_or_else(|| ApiError::rate_limited(30))?;
        (join, device) = load(&state, &auth, &id).await?;
        let deadline = tokio::time::sleep(Duration::from_secs(wait));
        tokio::pin!(deadline);
        let mut shutdown = state.stop_signal();
        while join.is_open(state.clock.now()) {
            tokio::select! {
                () = &mut deadline => break,
                _ = shutdown.changed() => break,
                received = subscription.events.recv() => match received {
                    Ok(Event::JoinAnswer { id: answered }) if answered == join.id => {
                        (join, device) = load(&state, &auth, &id).await?;
                    }
                    Ok(Event::DeviceRemoved { device: removed }) if removed == auth.device_id => {
                        return Err(ApiError::unauthorized());
                    }
                    Ok(Event::AccountDeleted) => return Err(ApiError::unauthorized()),
                    _ => {}
                },
            }
        }
    }
    let now = state.clock.now();
    let mut answer = request_json(&join, device.as_ref(), now);
    if own && join.state == JoinState::Granted {
        answer["sealed"] = json!(join.sealed.as_ref().map(encode));
        answer["key_proof"] = json!(join.key_proof.as_ref().map(encode));
    }
    Ok(Json(answer))
}

#[derive(Deserialize)]
pub struct GrantBody {
    sealed: String,
    key_proof: String,
}

/// `POST /v1/join/{id}/grant`: an enrolled device hands the account key over, sealed to the asking device, with the
/// key proof it made for that device. The asking device holds the key from now on.
pub async fn grant(
    State(state): State<AppState>,
    auth: Auth,
    Path(id): Path<String>,
    ApiJson(body): ApiJson<GrantBody>,
) -> ApiResult<StatusCode> {
    auth.require(scope::SYNC)?;
    let sealed = decode(&body.sealed)
        .filter(|sealed| (MIN_GRANT..=MAX_GRANT).contains(&sealed.len()))
        .ok_or_else(|| ApiError::bad_request("sealed"))?;
    let proof = validate::bytes(&body.key_proof, 32, "key_proof")?;
    answer(&state, &auth, &id, Some((sealed, proof))).await
}

/// `POST /v1/join/{id}/deny`.
pub async fn deny(
    State(state): State<AppState>,
    auth: Auth,
    Path(id): Path<String>,
) -> ApiResult<StatusCode> {
    auth.require(scope::SYNC)?;
    answer(&state, &auth, &id, None).await
}

async fn answer(
    state: &AppState,
    auth: &Auth,
    id: &str,
    grant: Option<(Vec<u8>, Vec<u8>)>,
) -> ApiResult<StatusCode> {
    let (join, _) = load(state, auth, id).await?;
    if join.device_id == auth.device_id {
        // A device does not answer its own request.
        return Err(ApiError::forbidden());
    }
    let now = state.clock.now();
    let by = auth.device_id.clone();
    state
        .db
        .run(move |conn| {
            let tx = conn.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
            let state_now = if grant.is_some() {
                JoinState::Granted
            } else {
                JoinState::Denied
            };
            let given = grant
                .as_ref()
                .map(|(sealed, proof)| (sealed.as_slice(), proof.as_slice()));
            if !joins::answer(&tx, &join.id, state_now, given, &by, now)? {
                return Err(ApiError::join_closed());
            }
            if let Some((_, proof)) = &grant {
                devices::enroll(&tx, &join.device_id, Some(proof))?;
            }
            tx.commit()?;
            Ok(())
        })
        .await?;
    state
        .hub
        .publish(&auth.account_id, Event::JoinAnswer { id: id.to_owned() });
    Ok(StatusCode::NO_CONTENT)
}
