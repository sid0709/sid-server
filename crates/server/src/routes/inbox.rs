//! Send-tab: sealed messages between a person's own devices (protocol 8).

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
    config::EmailVerification,
    error::{ApiError, ApiResult},
    hub::Event,
    push::{PushKind, PushTarget, Wake},
    state::AppState,
    store::{
        accounts, devices,
        inbox::{self, NewMessage},
    },
    util::{decode, encode, is_id, random_id},
};

/// The largest message, as bytes before base64.
pub const MAX_MESSAGE: usize = 64 * 1024;
/// The shortest sealed message: format, ephemeral key, nonce, tag.
const MIN_MESSAGE: usize = 1 + 32 + 24 + 16;
/// Messages waiting for one device.
const MAX_PENDING: usize = 100;

#[derive(Deserialize)]
pub struct PostBody {
    payload: String,
}

pub async fn post(
    State(state): State<AppState>,
    auth: Auth,
    Path(target): Path<String>,
    ApiJson(body): ApiJson<PostBody>,
) -> ApiResult<(StatusCode, Json<Value>)> {
    auth.require(scope::INBOX)?;
    if !is_id(&target) {
        return Err(ApiError::not_found());
    }
    state.rate(&format!("inbox:{}", auth.device_id), 30, 60)?;
    let payload = decode(&body.payload).ok_or_else(|| ApiError::bad_request("payload"))?;
    if payload.len() > MAX_MESSAGE {
        return Err(ApiError::payload_too_large("message too large"));
    }
    if payload.len() < MIN_MESSAGE {
        return Err(ApiError::bad_request("payload"));
    }
    let id = random_id();
    let now = state.clock.now();
    let expires_at = now + state.config.inbox_ttl_days * 86_400;
    let (account, sender) = (auth.account_id.clone(), auth.device_id.clone());
    let required = state.config.email_verification == EmailVerification::Required;
    let (message_id, device_id) = (id.clone(), target.clone());
    let (seq, push) = state
        .db
        .run(move |conn| {
            if required
                && accounts::by_id(conn, &account)?.is_none_or(|row| row.verified_at.is_none())
            {
                return Err(ApiError::email_unverified());
            }
            let device =
                devices::in_account(conn, &account, &device_id)?.ok_or_else(ApiError::not_found)?;
            if inbox::pending(conn, &device_id)? >= MAX_PENDING {
                return Err(ApiError::rate_limited(3600));
            }
            let tx = conn.transaction()?;
            let seq = inbox::insert(
                &tx,
                &NewMessage {
                    id: &message_id,
                    account: &account,
                    device: &device_id,
                    from: &sender,
                    payload: &payload,
                    now,
                    expires_at,
                },
            )?;
            tx.commit()?;
            let push = device
                .push_provider
                .as_deref()
                .and_then(PushKind::from_name)
                .zip(device.push_token)
                .map(|(kind, token)| PushTarget { kind, token });
            Ok((seq, push))
        })
        .await?;
    state.hub.publish(
        &auth.account_id,
        Event::Inbox {
            device: target.clone(),
            id: id.clone(),
            seq,
        },
    );
    if let Some(push) = push
        && !state.hub.is_online(&auth.account_id, &target)
    {
        state.push.wake(&push, Wake::Inbox);
    }
    Ok((StatusCode::CREATED, Json(json!({ "id": id, "seq": seq }))))
}

#[derive(Deserialize)]
pub struct ListQuery {
    #[serde(default)]
    after: u64,
    #[serde(default)]
    limit: Option<usize>,
}

pub async fn list(
    State(state): State<AppState>,
    auth: Auth,
    ApiQuery(query): ApiQuery<ListQuery>,
) -> ApiResult<Json<Value>> {
    auth.require(scope::INBOX)?;
    state.rate(&format!("inbox-read:{}", auth.device_id), 120, 60)?;
    let limit = query.limit.unwrap_or(100).clamp(1, 100);
    let device = auth.device_id.clone();
    let now = state.clock.now();
    let (messages, more) = state
        .db
        .run(move |conn| inbox::list(conn, &device, query.after, limit, now))
        .await?;
    let next = messages.last().map_or(query.after, |message| message.seq);
    let messages: Vec<Value> = messages
        .iter()
        .map(|message| {
            json!({
                "id": message.id,
                "seq": message.seq,
                "from": message.from,
                "created_at": message.created_at,
                "payload": encode(&message.payload),
            })
        })
        .collect();
    Ok(Json(
        json!({ "messages": messages, "next": next, "more": more }),
    ))
}

pub async fn ack(
    State(state): State<AppState>,
    auth: Auth,
    Path(id): Path<String>,
) -> ApiResult<StatusCode> {
    auth.require(scope::INBOX)?;
    if !is_id(&id) {
        return Err(ApiError::not_found());
    }
    let device = auth.device_id.clone();
    let deleted = state
        .db
        .run(move |conn| inbox::delete(conn, &device, &id))
        .await?;
    if deleted {
        Ok(StatusCode::NO_CONTENT)
    } else {
        Err(ApiError::not_found())
    }
}
