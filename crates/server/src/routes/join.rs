//! Join requests (`docs/federated-sign-in.md` 4.3). A device without the account key asks for it with a commitment to
//! a nonce; the enrolled device the person opens the request on gives its own nonce; the asking device then reveals
//! its nonce, and both devices show the match code those three values make. When the person has compared the codes,
//! that enrolled device answers with the key sealed to the asking device. The server passes everything along and
//! cannot open the answer; the order of the steps keeps it from choosing a key that would show the same code.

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

/// The request as the caller may see it: the nonces only to its own device and to its approver; the grant only to
/// its own device.
fn request_json(
    join: &JoinRow,
    device: Option<&devices::DeviceRow>,
    caller: &str,
    now: u64,
) -> Value {
    let own = join.device_id == caller;
    let involved = own || join.approver.as_deref() == Some(caller);
    let mut answer = json!({
        "id": join.id,
        "state": join.shown_state(now),
        "stage": join.stage(now),
        "created_at": join.created_at,
        "expires_at": join.expires_at,
        "commitment": encode(&join.commitment),
        "approver": join.approver,
        "device": device.map(|device| json!({
            "id": device.id,
            "name": device.name,
            "platform": device.platform,
            "public_key": encode(&join.public_key),
        })),
    });
    if involved {
        answer["approver_key"] = json!(join.approver_key.as_ref().map(encode));
        answer["approver_nonce"] = json!(join.approver_nonce.as_ref().map(encode));
        answer["requester_nonce"] = json!(join.requester_nonce.as_ref().map(encode));
    }
    if own && join.state == JoinState::Granted {
        answer["sealed"] = json!(join.sealed.as_ref().map(encode));
        answer["key_proof"] = json!(join.key_proof.as_ref().map(encode));
    }
    answer
}

#[derive(Deserialize)]
pub struct AskBody {
    commitment: String,
}

/// `POST /v1/join`: the calling device asks for the account key. An open request of the device is answered again.
pub async fn ask(
    State(state): State<AppState>,
    auth: Auth,
    ApiJson(body): ApiJson<AskBody>,
) -> ApiResult<(StatusCode, Json<Value>)> {
    auth.require(scope::JOIN)?;
    let commitment = validate::bytes(&body.commitment, 32, "commitment")?;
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
                commitment,
                approver: None,
                approver_key: None,
                approver_nonce: None,
                requester_nonce: None,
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
    let (account, caller) = (auth.account_id.clone(), auth.device_id.clone());
    let requests = state
        .db
        .run(move |conn| {
            let mut out = Vec::new();
            for join in joins::open_of_account(conn, &account, now)? {
                let device = devices::get(conn, &join.device_id)?;
                out.push(request_json(&join, device.as_ref(), &caller, now));
            }
            Ok(out)
        })
        .await?;
    Ok(Json(json!({ "requests": requests })))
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
    let id = id.to_owned();
    let (join, device) = state
        .db
        .run(move |conn| {
            let join = joins::get(conn, &id)?.ok_or_else(ApiError::not_found)?;
            let device = devices::get(conn, &join.device_id)?;
            Ok((join, device))
        })
        .await?;
    let own = join.device_id == auth.device_id;
    if join.account_id != auth.account_id || !(own || auth.enrolled) {
        return Err(ApiError::not_found());
    }
    Ok((join, device))
}

#[derive(Deserialize)]
pub struct WaitQuery {
    #[serde(default)]
    wait: Option<u64>,
    /// The stage the caller has seen; the answer comes once the request is past it.
    #[serde(default)]
    after: Option<u8>,
}

/// `GET /v1/join/{id}?wait=25&after=1`: the request, at once or (with `wait`, at most 30 seconds) once it has moved
/// past the stage `after`.
pub async fn show(
    State(state): State<AppState>,
    auth: Auth,
    Path(id): Path<String>,
    ApiQuery(query): ApiQuery<WaitQuery>,
) -> ApiResult<Json<Value>> {
    // The asking device reads its answer with the session it has: once granted, the device holds the key and its
    // scopes are an enrolled device's, without `join`. Who may read at all is `load`'s to say.
    if !auth
        .scopes
        .iter()
        .any(|have| have == scope::JOIN || have == scope::SYNC || have == scope::ACCOUNT)
    {
        return Err(ApiError::forbidden());
    }
    state.rate(&format!("join-read:{}", auth.device_id), 120, 60)?;
    let (mut join, mut device) = load(&state, &auth, &id).await?;
    let wait = query.wait.unwrap_or(0).min(30);
    let after = query.after.unwrap_or(u8::MAX);
    if wait > 0 && join.stage(state.clock.now()) <= after {
        // Subscribe, then look again: a step between the look and the wait still wakes this one.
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
        while join.stage(state.clock.now()) <= after {
            tokio::select! {
                () = &mut deadline => break,
                _ = shutdown.changed() => break,
                received = subscription.events.recv() => match received {
                    Ok(Event::JoinUpdate { id: moved }) if moved == join.id => {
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
    Ok(Json(request_json(
        &join,
        device.as_ref(),
        &auth.device_id,
        now,
    )))
}

#[derive(Deserialize)]
pub struct NonceBody {
    nonce: String,
}

#[derive(Deserialize)]
pub struct ApproverBody {
    nonce: String,
    /// The one-time X25519 public key the grant will be sealed from.
    public_key: String,
}

/// `POST /v1/join/{id}/nonce`: the enrolled device the person opened the request on gives its nonce and one-time key,
/// and becomes the one device that may grant it. Giving the same again is answered the same.
pub async fn approver_nonce(
    State(state): State<AppState>,
    auth: Auth,
    Path(id): Path<String>,
    ApiJson(body): ApiJson<ApproverBody>,
) -> ApiResult<StatusCode> {
    auth.require(scope::SYNC)?;
    let nonce = validate::bytes(&body.nonce, 32, "nonce")?;
    let key = validate::bytes(&body.public_key, 32, "public_key")?;
    let (join, _) = load(&state, &auth, &id).await?;
    if join.device_id == auth.device_id {
        return Err(ApiError::forbidden());
    }
    if join.approver.as_deref() == Some(auth.device_id.as_str()) {
        return if join.approver_nonce.as_deref() == Some(nonce.as_slice())
            && join.approver_key.as_deref() == Some(key.as_slice())
        {
            Ok(StatusCode::NO_CONTENT)
        } else {
            Err(ApiError::join_claimed())
        };
    }
    let now = state.clock.now();
    let by = auth.device_id.clone();
    step(&state, &auth, &join.id, move |tx, id| {
        joins::set_approver(tx, id, &by, &key, &nonce, now)
    })
    .await
    .map_err(|error| {
        if error.code == "join_closed" && join.is_open(now) {
            ApiError::join_claimed()
        } else {
            error
        }
    })
}

/// `POST /v1/join/{id}/reveal`: the asking device reveals its nonce, after the approver gave one.
pub async fn reveal(
    State(state): State<AppState>,
    auth: Auth,
    Path(id): Path<String>,
    ApiJson(body): ApiJson<NonceBody>,
) -> ApiResult<StatusCode> {
    auth.require(scope::JOIN)?;
    let nonce = validate::bytes(&body.nonce, 32, "nonce")?;
    let (join, _) = load(&state, &auth, &id).await?;
    if join.device_id != auth.device_id {
        return Err(ApiError::forbidden());
    }
    let now = state.clock.now();
    step(&state, &auth, &join.id, move |tx, id| {
        joins::reveal(tx, id, &nonce, now)
    })
    .await
}

#[derive(Deserialize)]
pub struct GrantBody {
    sealed: String,
    key_proof: String,
}

/// `POST /v1/join/{id}/grant`: the approver hands the account key over, sealed to the asking device, with the key
/// proof it made for that device. Only once both nonces are in (both devices could show the code). The asking device
/// holds the key from now on.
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
    let (join, _) = load(&state, &auth, &id).await?;
    let now = state.clock.now();
    if join.approver.as_deref() != Some(auth.device_id.as_str()) {
        return Err(ApiError::forbidden());
    }
    if join.stage(now) != 2 {
        return Err(ApiError::join_closed());
    }
    // The grant is sealed from the one-time key the codes were made with.
    if join.approver_key.as_deref() != Some(&sealed[1..33]) {
        return Err(ApiError::bad_request("sealed"));
    }
    let (by, device) = (auth.device_id.clone(), join.device_id.clone());
    step(&state, &auth, &join.id, move |tx, id| {
        let answered = joins::answer(
            tx,
            id,
            JoinState::Granted,
            Some((&sealed, &proof)),
            &by,
            now,
        )?;
        if answered {
            devices::enroll(tx, &device, Some(&proof))?;
        }
        Ok(answered)
    })
    .await
}

/// `POST /v1/join/{id}/deny`: any enrolled device refuses the request, or the asking device withdraws it.
pub async fn deny(
    State(state): State<AppState>,
    auth: Auth,
    Path(id): Path<String>,
) -> ApiResult<StatusCode> {
    let (join, _) = load(&state, &auth, &id).await?;
    let own = join.device_id == auth.device_id;
    if !own {
        auth.require(scope::SYNC)?;
    }
    let now = state.clock.now();
    let by = auth.device_id.clone();
    step(&state, &auth, &join.id, move |tx, id| {
        joins::answer(tx, id, JoinState::Denied, None, &by, now)
    })
    .await
}

/// Runs one step on the request in a transaction, refusing when it does not apply any more, and tells whoever waits.
async fn step(
    state: &AppState,
    auth: &Auth,
    id: &str,
    work: impl FnOnce(&rusqlite::Transaction<'_>, &str) -> rusqlite::Result<bool> + Send + 'static,
) -> ApiResult<StatusCode> {
    let owned = id.to_owned();
    state
        .db
        .run(move |conn| {
            let tx = conn.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
            if !work(&tx, &owned)? {
                return Err(ApiError::join_closed());
            }
            tx.commit()?;
            Ok(())
        })
        .await?;
    state
        .hub
        .publish(&auth.account_id, Event::JoinUpdate { id: id.to_owned() });
    Ok(StatusCode::NO_CONTENT)
}
