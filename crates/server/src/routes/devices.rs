//! The device list and what a device may change about itself (protocol 6).

use axum::{
    Json,
    extract::{Path, State},
    http::StatusCode,
};
use serde::Deserialize;
use serde_json::{Value, json};
use sid_token::scope;

use super::{ApiJson, accounts::announce_removal};
use crate::{
    auth::Auth,
    error::{ApiError, ApiResult},
    push::PushKind,
    state::AppState,
    store::devices,
    util::{encode, is_id},
    validate,
};

pub async fn list(State(state): State<AppState>, auth: Auth) -> ApiResult<Json<Value>> {
    auth.require(scope::ACCOUNT)?;
    let account = auth.account_id.clone();
    let rows = state
        .db
        .run(move |conn| devices::list(conn, &account))
        .await?;
    let devices: Vec<Value> = rows
        .into_iter()
        .map(|device| {
            json!({
                "id": device.id,
                "name": device.name,
                "platform": device.platform,
                "public_key": encode(&device.public_key),
                "key_proof": device.key_proof.as_ref().map(encode),
                "created_at": device.created_at,
                "last_seen_at": device.last_seen_at,
                "current": device.id == auth.device_id,
            })
        })
        .collect();
    Ok(Json(json!({ "devices": devices })))
}

#[derive(Deserialize)]
pub struct PatchBody {
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    key_proof: Option<String>,
}

pub async fn patch(
    State(state): State<AppState>,
    auth: Auth,
    Path(id): Path<String>,
    ApiJson(body): ApiJson<PatchBody>,
) -> ApiResult<StatusCode> {
    auth.require(scope::ACCOUNT)?;
    if !is_id(&id) {
        return Err(ApiError::not_found());
    }
    let name = body
        .name
        .as_deref()
        .map(validate::device_name)
        .transpose()?;
    let proof = body
        .key_proof
        .as_deref()
        .map(|proof| validate::bytes(proof, 32, "key_proof"))
        .transpose()?;
    if proof.is_some() && id != auth.device_id {
        return Err(ApiError::forbidden());
    }
    let account = auth.account_id.clone();
    state
        .db
        .run(move |conn| {
            devices::in_account(conn, &account, &id)?.ok_or_else(ApiError::not_found)?;
            if let Some(name) = &name {
                devices::rename(conn, &id, name)?;
            }
            if let Some(proof) = &proof {
                devices::set_proof(conn, &id, proof)?;
            }
            Ok(())
        })
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

pub async fn remove(
    State(state): State<AppState>,
    auth: Auth,
    Path(id): Path<String>,
) -> ApiResult<StatusCode> {
    auth.require(scope::ACCOUNT)?;
    if !is_id(&id) {
        return Err(ApiError::not_found());
    }
    let account = auth.account_id.clone();
    let removal = state
        .db
        .run(move |conn| {
            let tx = conn.transaction()?;
            let removal = devices::remove(&tx, &account, &[id])?;
            tx.commit()?;
            Ok(removal)
        })
        .await?;
    if removal.removed.is_empty() {
        return Err(ApiError::not_found());
    }
    announce_removal(&state, &auth.account_id, &removal);
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
pub struct PushBody {
    provider: String,
    token: String,
}

/// Registers the token a push provider gave the app, so that send-tab can wake it (only the device itself may).
pub async fn set_push(
    State(state): State<AppState>,
    auth: Auth,
    Path(id): Path<String>,
    ApiJson(body): ApiJson<PushBody>,
) -> ApiResult<StatusCode> {
    auth.require(scope::ACCOUNT)?;
    if id != auth.device_id {
        return Err(ApiError::forbidden());
    }
    let kind =
        PushKind::from_name(&body.provider).ok_or_else(|| ApiError::bad_request("provider"))?;
    if body.token.is_empty() || body.token.len() > 4096 || body.token.chars().any(char::is_control)
    {
        return Err(ApiError::bad_request("push token"));
    }
    state
        .db
        .run(move |conn| {
            devices::set_push(conn, &id, Some(kind.name()), Some(&body.token))?;
            Ok(())
        })
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

pub async fn clear_push(
    State(state): State<AppState>,
    auth: Auth,
    Path(id): Path<String>,
) -> ApiResult<StatusCode> {
    auth.require(scope::ACCOUNT)?;
    if id != auth.device_id {
        return Err(ApiError::forbidden());
    }
    state
        .db
        .run(move |conn| {
            devices::set_push(conn, &id, None, None)?;
            Ok(())
        })
        .await?;
    Ok(StatusCode::NO_CONTENT)
}
