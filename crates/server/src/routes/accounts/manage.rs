//! The account itself: reading it, changing the password and recovery key, deletion and export. A sensitive change
//! is proved again with the password or, for an account linked to a provider, a fresh sign-in there.

use axum::{
    Json,
    extract::State,
    http::{HeaderValue, StatusCode, header},
    response::{IntoResponse, Response},
};

use super::deletion;
use serde::Deserialize;
use serde_json::{Value, json};
use sid_token::scope;

use super::RecoveryBody;
use crate::{
    auth::{Auth, hash_secret, verify_secret},
    error::{ApiError, ApiResult},
    hub::Event,
    routes::{
        ApiJson,
        provider::{IdentityProof, identity_of_account},
        provider_tokens::revoke_later,
    },
    state::AppState,
    store::{
        accounts::{self, AccountRow, Password, Recovery},
        deletions, devices, identities, inbox, key_copies, provider_tokens, records,
    },
    util::encode,
    validate::{self, Kdf, WRAPPED_KEY_LEN},
};

/// What proves the person again: the password's `auth_key`, or a sign-in at one of the account's providers made for a
/// nonce of this server (so in the last five minutes).
#[derive(Deserialize, Default)]
pub struct Proof {
    #[serde(default)]
    pub auth_key: Option<String>,
    #[serde(default)]
    pub identity: Option<IdentityProof>,
}

/// Checks the person again before a sensitive change. A wrong password counts toward the same lock-out as a sign-in.
pub async fn reauthenticate(
    state: &AppState,
    account: &AccountRow,
    proof: &Proof,
) -> ApiResult<()> {
    if let Some(auth_key) = &proof.auth_key {
        return check_password(state, account, auth_key).await;
    }
    if let Some(identity) = &proof.identity {
        return identity_of_account(state, &account.id, identity).await;
    }
    Err(ApiError::bad_request("auth_key or identity"))
}

async fn check_password(state: &AppState, account: &AccountRow, auth_key: &str) -> ApiResult<()> {
    let now = state.clock.now();
    let lock = account.email.clone().unwrap_or_else(|| account.id.clone());
    state.lockouts.check(&lock, now).map_err(ApiError::locked)?;
    let key = validate::bytes(auth_key, 32, "auth_key")?;
    let verifier = account
        .password
        .as_ref()
        .map_or_else(|| state.dummy.clone(), |password| password.verifier.clone());
    if verify_secret(state, key, verifier).await? && account.password.is_some() {
        state.lockouts.success(&lock);
        Ok(())
    } else {
        state.lockouts.failure(&lock, now);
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

fn identity_json(identity: &identities::IdentityRow) -> Value {
    json!({
        "id": identity.id,
        "provider": identity.provider,
        "email": identity.email,
        "created_at": identity.created_at,
    })
}

pub async fn show(State(state): State<AppState>, auth: Auth) -> ApiResult<Json<Value>> {
    auth.require(scope::ACCOUNT)?;
    let id = auth.account_id.clone();
    let default_quota = state.config.quota_bytes;
    let now = state.clock.now();
    let keeps_copies = state.key_copies.is_some();
    let (account, count, (used, limit), linked, deletion, copy) = state
        .db
        .run(move |conn| {
            let account = accounts::by_id(conn, &id)?.ok_or_else(ApiError::unauthorized)?;
            let copy = keeps_copies
                .then(|| key_copies::get(conn, &id).map(|sealed| sealed.is_some()))
                .transpose()?;
            let count = devices::count(conn, &id)?;
            let usage = accounts::usage(conn, &id, default_quota)?;
            let deletion = deletions::get(conn, &id, now)?;
            Ok((
                account,
                count,
                usage,
                identities::list(conn, &id)?,
                deletion,
                copy,
            ))
        })
        .await?;
    Ok(Json(json!({
        "id": account.id,
        "email": account.email,
        "created_at": account.created_at,
        "verified": account.verified_at.is_some(),
        "kdf": account.password.as_ref().map(|password| Kdf::standard(password.kdf)),
        "quota": { "used": used, "limit": limit },
        "devices": count,
        "password": account.password.is_some(),
        "keys": account.has_keys(),
        "enrolled": auth.enrolled,
        "identities": linked.iter().map(identity_json).collect::<Vec<_>>(),
        "deletion": deletion.as_ref().map(deletion::deletion_json),
        // Whether the server keeps a copy of the account key; absent when it keeps none for anyone.
        "key_copy": copy,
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
    if account.password.is_none() {
        return Err(ApiError::no_password());
    }
    check_password(&state, &account, &body.auth_key).await?;
    body.kdf.validate()?;
    let new_key = validate::bytes(&body.new_auth_key, 32, "new_auth_key")?;
    let password = Password {
        kdf: (body.kdf.m, body.kdf.t, body.kdf.p),
        verifier: hash_secret(&state, new_key).await?,
        wrapped_ak: validate::bytes(&body.wrapped_ak, WRAPPED_KEY_LEN, "wrapped_ak")?,
    };
    let (account_id, keep) = (auth.account_id.clone(), auth.device_id.clone());
    let removal = state
        .db
        .run(move |conn| {
            let tx = conn.transaction()?;
            accounts::set_password(&tx, &account_id, &password)?;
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
    #[serde(flatten)]
    proof: Proof,
    recovery: RecoveryBody,
}

pub async fn rotate_recovery_key(
    State(state): State<AppState>,
    auth: Auth,
    ApiJson(body): ApiJson<RotateBody>,
) -> ApiResult<StatusCode> {
    auth.require(scope::ACCOUNT)?;
    let account = load_account(&state, &auth).await?;
    reauthenticate(&state, &account, &body.proof).await?;
    let secret = validate::bytes(&body.recovery.auth, 32, "recovery.auth")?;
    let recovery = Recovery {
        wrapped_ak: validate::bytes(
            &body.recovery.wrapped_ak,
            WRAPPED_KEY_LEN,
            "recovery.wrapped_ak",
        )?,
        verifier: hash_secret(&state, secret).await?,
    };
    let id = auth.account_id.clone();
    state
        .db
        .run(move |conn| {
            let tx = conn.transaction()?;
            accounts::set_recovery(&tx, &id, &recovery)?;
            tx.commit()?;
            Ok(())
        })
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Deletes the account. Proved by a provider sign-in alone from a device without the key (the website), it waits for
/// a confirmation or 72 hours instead (`202` with the request; `deletion`).
pub async fn delete(
    State(state): State<AppState>,
    auth: Auth,
    ApiJson(body): ApiJson<Proof>,
) -> ApiResult<Response> {
    auth.require(scope::ACCOUNT)?;
    let account = load_account(&state, &auth).await?;
    reauthenticate(&state, &account, &body).await?;
    if body.auth_key.is_none() && !auth.enrolled {
        let row = deletion::request(&state, &auth).await?;
        return Ok((StatusCode::ACCEPTED, Json(deletion::deletion_json(&row))).into_response());
    }
    let id = auth.account_id.clone();
    let tokens = state
        .db
        .run(move |conn| {
            let tx = conn.transaction()?;
            // The provider tokens go with the account (ON DELETE CASCADE): read first, to revoke.
            let tokens = provider_tokens::of_account(&tx, &id)?;
            accounts::delete(&tx, &id)?;
            tx.commit()?;
            Ok(tokens)
        })
        .await?;
    revoke_later(&state, tokens);
    state.hub.publish(&auth.account_id, Event::AccountDeleted);
    Ok(StatusCode::NO_CONTENT.into_response())
}

/// Everything the server holds for the account, ciphertext as stored (protocol 4.6).
pub async fn export(
    State(state): State<AppState>,
    auth: Auth,
    ApiJson(body): ApiJson<Proof>,
) -> ApiResult<Response> {
    auth.require(scope::ACCOUNT)?;
    let account = load_account(&state, &auth).await?;
    reauthenticate(&state, &account, &body).await?;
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
                        "enrolled": device.enrolled,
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
            let linked: Vec<Value> = identities::list(conn, &id)?
                .iter()
                .map(|identity| {
                    let mut entry = identity_json(identity);
                    entry["identity_hash"] = json!(encode(&identity.identity_hash));
                    entry
                })
                .collect();
            let (used, limit) = accounts::usage(conn, &id, default_quota)?;
            Ok(json!({
                "format": "sid-export-v1",
                "account": {
                    "id": account.id, "email": account.email, "created_at": account.created_at,
                    "verified_at": account.verified_at,
                    "kdf": account.password.as_ref().map(|password| Kdf::standard(password.kdf)),
                    "wrapped_ak": account.password.as_ref().map(|password| encode(&password.wrapped_ak)),
                    "recovery_wrapped_ak": account.recovery.as_ref().map(|recovery| encode(&recovery.wrapped_ak)),
                    "ak_check": account.ak_check.as_ref().map(encode),
                    "quota": { "used": used, "limit": limit },
                },
                "identities": linked,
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
