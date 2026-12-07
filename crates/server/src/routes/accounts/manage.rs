//! The account itself: reading it, changing the password and recovery key, deletion and export.

use axum::{
    Json,
    extract::State,
    http::{HeaderValue, StatusCode, header},
    response::{IntoResponse, Response},
};
use serde::Deserialize;
use serde_json::{Value, json};
use sid_token::scope;

use super::RecoveryBody;
use crate::{
    auth::{Auth, hash_secret, verify_secret},
    error::{ApiError, ApiResult},
    hub::Event,
    routes::ApiJson,
    state::AppState,
    store::{
        accounts::{self, AccountRow},
        devices, inbox, records,
    },
    util::encode,
    validate::{self, Kdf, WRAPPED_KEY_LEN},
};

/// Checks the password-equivalent of a signed-in person again before a sensitive change, with the same lock-out as a
/// sign-in.
pub async fn reauthenticate(
    state: &AppState,
    account: &AccountRow,
    auth_key: &str,
) -> ApiResult<()> {
    let now = state.clock.now();
    state
        .lockouts
        .check(&account.email, now)
        .map_err(ApiError::locked)?;
    let key = validate::bytes(auth_key, 32, "auth_key")?;
    if verify_secret(state, key, account.auth.clone()).await? {
        state.lockouts.success(&account.email);
        Ok(())
    } else {
        state.lockouts.failure(&account.email, now);
        Err(ApiError::invalid_credentials())
    }
}

pub(super) async fn load_account(state: &AppState, auth: &Auth) -> ApiResult<AccountRow> {
    let id = auth.account_id.clone();
    state
        .db
        .run(move |conn| accounts::by_id(conn, &id)?.ok_or_else(ApiError::unauthorized))
        .await
}

pub async fn show(State(state): State<AppState>, auth: Auth) -> ApiResult<Json<Value>> {
    auth.require(scope::ACCOUNT)?;
    let id = auth.account_id.clone();
    let default_quota = state.config.quota_bytes;
    let (account, count, (used, limit)) = state
        .db
        .run(move |conn| {
            let account = accounts::by_id(conn, &id)?.ok_or_else(ApiError::unauthorized)?;
            let count = devices::count(conn, &id)?;
            let usage = accounts::usage(conn, &id, default_quota)?;
            Ok((account, count, usage))
        })
        .await?;
    let (m, t, p) = account.kdf;
    Ok(Json(json!({
        "id": account.id,
        "email": account.email,
        "created_at": account.created_at,
        "verified": account.verified_at.is_some(),
        "kdf": Kdf::standard((m, t, p)),
        "quota": { "used": used, "limit": limit },
        "devices": count,
    })))
}

#[derive(Deserialize)]
pub struct PasswordBody {
    auth_key: String,
    new_auth_key: String,
    kdf: Kdf,
    wrapped_ak: String,
}

pub async fn change_password(
    State(state): State<AppState>,
    auth: Auth,
    ApiJson(body): ApiJson<PasswordBody>,
) -> ApiResult<StatusCode> {
    auth.require(scope::ACCOUNT)?;
    let account = load_account(&state, &auth).await?;
    reauthenticate(&state, &account, &body.auth_key).await?;
    body.kdf.validate()?;
    let new_key = validate::bytes(&body.new_auth_key, 32, "new_auth_key")?;
    let wrapped = validate::bytes(&body.wrapped_ak, WRAPPED_KEY_LEN, "wrapped_ak")?;
    let verifier = hash_secret(&state, new_key).await?;
    let (account_id, keep) = (auth.account_id.clone(), auth.device_id.clone());
    let kdf = (body.kdf.m, body.kdf.t, body.kdf.p);
    let removal = state
        .db
        .run(move |conn| {
            let tx = conn.transaction()?;
            accounts::set_password(&tx, &account_id, kdf, &verifier, &wrapped)?;
            let others = devices::ids_except(&tx, &account_id, Some(&keep))?;
            let removal = devices::remove(&tx, &account_id, &others)?;
            tx.commit()?;
            Ok(removal)
        })
        .await?;
    announce_removal(&state, &auth.account_id, &removal);
    Ok(StatusCode::NO_CONTENT)
}

/// Tells open streams that devices went away and that the open-tabs list changed.
pub fn announce_removal(state: &AppState, account: &str, removal: &devices::Removal) {
    for device in &removal.removed {
        state.hub.publish(
            account,
            Event::DeviceRemoved {
                device: device.clone(),
            },
        );
    }
    if let Some(head) = removal.tabs_head {
        state.hub.publish(
            account,
            Event::Sync {
                collection: "tabs".into(),
                head,
            },
        );
    }
}

#[derive(Deserialize)]
pub struct RotateBody {
    auth_key: String,
    recovery: RecoveryBody,
}

pub async fn rotate_recovery_key(
    State(state): State<AppState>,
    auth: Auth,
    ApiJson(body): ApiJson<RotateBody>,
) -> ApiResult<StatusCode> {
    auth.require(scope::ACCOUNT)?;
    let account = load_account(&state, &auth).await?;
    reauthenticate(&state, &account, &body.auth_key).await?;
    let secret = validate::bytes(&body.recovery.auth, 32, "recovery.auth")?;
    let wrapped = validate::bytes(
        &body.recovery.wrapped_ak,
        WRAPPED_KEY_LEN,
        "recovery.wrapped_ak",
    )?;
    let verifier = hash_secret(&state, secret).await?;
    let id = auth.account_id.clone();
    state
        .db
        .run(move |conn| {
            let tx = conn.transaction()?;
            accounts::set_recovery(&tx, &id, &verifier, &wrapped)?;
            tx.commit()?;
            Ok(())
        })
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
pub struct ReauthBody {
    auth_key: String,
}

pub async fn delete(
    State(state): State<AppState>,
    auth: Auth,
    ApiJson(body): ApiJson<ReauthBody>,
) -> ApiResult<StatusCode> {
    auth.require(scope::ACCOUNT)?;
    let account = load_account(&state, &auth).await?;
    reauthenticate(&state, &account, &body.auth_key).await?;
    let id = auth.account_id.clone();
    state
        .db
        .run(move |conn| {
            let tx = conn.transaction()?;
            accounts::delete(&tx, &id)?;
            tx.commit()?;
            Ok(())
        })
        .await?;
    state.hub.publish(&auth.account_id, Event::AccountDeleted);
    Ok(StatusCode::NO_CONTENT)
}

/// Everything the server holds for the account, ciphertext as stored (protocol 4.6).
pub async fn export(
    State(state): State<AppState>,
    auth: Auth,
    ApiJson(body): ApiJson<ReauthBody>,
) -> ApiResult<Response> {
    auth.require(scope::ACCOUNT)?;
    let account = load_account(&state, &auth).await?;
    reauthenticate(&state, &account, &body.auth_key).await?;
    let id = auth.account_id.clone();
    let default_quota = state.config.quota_bytes;
    let document = state
        .db
        .run(move |conn| {
            let account = accounts::by_id(conn, &id)?.ok_or_else(ApiError::unauthorized)?;
            let devices: Vec<Value> = devices::list(conn, &id)?
                .into_iter()
                .map(|device| {
                    json!({
                        "id": device.id, "name": device.name, "platform": device.platform,
                        "public_key": encode(&device.public_key),
                        "key_proof": device.key_proof.as_ref().map(encode),
                        "created_at": device.created_at, "last_seen_at": device.last_seen_at,
                    })
                })
                .collect();
            let mut collections = serde_json::Map::new();
            for (collection, record) in records::all(conn, &id)? {
                collections
                    .entry(collection)
                    .or_insert_with(|| Value::Array(Vec::new()))
                    .as_array_mut()
                    .expect("an array was just inserted")
                    .push(json!({
                        "id": record.id, "seq": record.seq, "updated_at": record.updated_at,
                        "device": record.device, "deleted": record.deleted, "schema": record.schema,
                        "payload": encode(&record.payload),
                    }));
            }
            let inbox: Vec<Value> = inbox::all(conn, &id)?
                .into_iter()
                .map(|(device, message)| {
                    json!({
                        "id": message.id, "device": device, "from": message.from,
                        "created_at": message.created_at, "payload": encode(&message.payload),
                    })
                })
                .collect();
            let (used, limit) = accounts::usage(conn, &id, default_quota)?;
            let (m, t, p) = account.kdf;
            Ok(json!({
                "format": "sid-export-v1",
                "account": {
                    "id": account.id, "email": account.email, "created_at": account.created_at,
                    "verified_at": account.verified_at, "kdf": Kdf::standard((m, t, p)),
                    "wrapped_ak": encode(&account.wrapped_ak),
                    "recovery_wrapped_ak": encode(&account.recovery_wrapped_ak),
                    "quota": { "used": used, "limit": limit },
                },
                "devices": devices,
                "collections": collections,
                "inbox": inbox,
            }))
        })
        .await?;
    let mut response = Json(document).into_response();
    response.headers_mut().insert(
        header::CONTENT_DISPOSITION,
        HeaderValue::from_static("attachment; filename=\"sid-account-export.json\""),
    );
    Ok(response)
}
