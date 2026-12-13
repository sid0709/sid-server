//! Sign-in, refresh, sign-out and the recovery flow (protocol 4.3, 4.5, 5).

use axum::{Json, extract::State, http::StatusCode};
use serde::Deserialize;
use serde_json::{Value, json};
use sid_token::scope;

use super::{
    ApiJson,
    accounts::{DeviceBody, ParsedDevice, announce_removal, is_constraint},
};
use crate::{
    auth::{
        ALL_SCOPES, Auth, ClientAddr, allowed_scopes, default_scopes, hash_secret, issue_session,
        verify_secret,
    },
    error::{ApiError, ApiResult},
    state::AppState,
    store::{
        accounts::{self, AccountRow, Password},
        devices::{self, DeviceRow},
        tokens,
    },
    util::{decode_exact, encode, random_bytes, random_id, sha256},
    validate::{self, Kdf, WRAPPED_KEY_LEN},
};

#[derive(Deserialize)]
pub struct LoginBody {
    email: String,
    auth_key: String,
    device: DeviceBody,
}

/// The device a sign-in brought: its row as it is now, and whether it is new.
pub struct Entered {
    pub row: DeviceRow,
    pub new_device: bool,
}

/// Registers the device of a sign-in, or recognizes one this client used before (same account, same key). A sign-in
/// that gives the device the account key (a password's) enrolls it; a provider's sign-in leaves a new device pending
/// and a known one as it was.
pub fn enter_device(
    tx: &rusqlite::Transaction<'_>,
    state: &AppState,
    account: &str,
    device: ParsedDevice,
    holds_key: bool,
    now: u64,
) -> ApiResult<Entered> {
    let id = device.id.clone();
    let new_device = match devices::get(tx, &device.id)? {
        Some(existing)
            if existing.account_id == account && existing.public_key == device.public_key =>
        {
            devices::refresh_on_login(
                tx,
                &device.id,
                &device.name,
                &device.platform,
                device.key_proof.as_deref(),
                now,
            )?;
            if holds_key {
                devices::enroll(tx, &device.id, None)?;
            }
            false
        }
        Some(_) => return Err(ApiError::device_exists()),
        None => {
            if devices::count(tx, account)? >= state.config.max_devices_per_account {
                return Err(ApiError::device_limit());
            }
            let row = DeviceRow {
                id: device.id.clone(),
                account_id: account.to_owned(),
                name: device.name,
                platform: device.platform,
                public_key: device.public_key,
                key_proof: device.key_proof,
                created_at: now,
                last_seen_at: now,
                push_provider: None,
                push_token: None,
                enrolled: holds_key,
            };
            match devices::insert(tx, &row) {
                Ok(()) => true,
                Err(error) if is_constraint(&error) => return Err(ApiError::device_exists()),
                Err(error) => return Err(error.into()),
            }
        }
    };
    let row = devices::get(tx, &id)?.ok_or_else(|| ApiError::internal("device vanished"))?;
    Ok(Entered { row, new_device })
}

/// The answer to a password sign-in (or a recovery, which sets a password): the account's password wrap of the key.
fn sign_in_answer(
    account: &AccountRow,
    password: &Password,
    device_id: &str,
    session: &crate::auth::SessionJson,
    new_device: bool,
) -> Value {
    json!({
        "account_id": account.id,
        "device_id": device_id,
        "session": session,
        "email": account.email,
        "kdf": Kdf::standard(password.kdf),
        "wrapped_ak": encode(&password.wrapped_ak),
        "verified": account.verified_at.is_some(),
        "new_device": new_device,
        "ak_check": account.ak_check.as_ref().map(encode),
    })
}

pub async fn login(
    State(state): State<AppState>,
    ClientAddr(address): ClientAddr,
    ApiJson(body): ApiJson<LoginBody>,
) -> ApiResult<Json<Value>> {
    state.rate(&format!("login:{address}"), 20, 60)?;
    // An address that cannot be an email gets the same answer as a wrong password.
    let email = validate::email(&body.email).map_err(|_| ApiError::invalid_credentials())?;
    let now = state.clock.now();
    state
        .lockouts
        .check(&email, now)
        .map_err(ApiError::locked)?;
    let auth_key = validate::bytes(&body.auth_key, 32, "auth_key")?;
    let device = body.device.parse()?;

    let lookup = email.clone();
    let account = state
        .db
        .run(move |conn| accounts::by_email(conn, &lookup))
        .await?;
    // An account without a password (a provider's) is checked against the dummy, like an unknown address.
    let password = account.as_ref().and_then(|row| row.password.clone());
    let verifier = password
        .as_ref()
        .map_or_else(|| state.dummy.clone(), |password| password.verifier.clone());
    let matches = verify_secret(&state, auth_key, verifier).await?;
    let (Some(account), Some(password)) = (account.filter(|_| matches), password) else {
        state.lockouts.failure(&email, now);
        return Err(ApiError::invalid_credentials());
    };
    state.lockouts.success(&email);

    let family = random_id();
    let scopes = default_scopes();
    let shared = state.clone();
    let for_answer = account.clone();
    let (device_id, session, new_device) = state
        .db
        .run(move |conn| {
            let tx = conn.transaction()?;
            let entered = enter_device(&tx, &shared, &account.id, device, true, now)?;
            let session = issue_session(
                &tx,
                &shared,
                &account.id,
                &entered.row.id,
                &family,
                &scopes,
                now,
            )?;
            tx.commit()?;
            Ok((entered.row.id, session, entered.new_device))
        })
        .await?;
    Ok(Json(sign_in_answer(
        &for_answer,
        &password,
        &device_id,
        &session,
        new_device,
    )))
}

#[derive(Deserialize)]
pub struct RefreshBody {
    refresh_token: String,
    #[serde(default)]
    scopes: Option<Vec<String>>,
}

enum Refreshed {
    Session(crate::auth::SessionJson),
    Refused,
    Reuse(devices::Removal, String),
}

pub async fn refresh(
    State(state): State<AppState>,
    ClientAddr(address): ClientAddr,
    ApiJson(body): ApiJson<RefreshBody>,
) -> ApiResult<Json<Value>> {
    state.rate(&format!("refresh:{address}"), 60, 60)?;
    let asked = match body.scopes {
        None => None,
        Some(scopes) => {
            if scopes.is_empty()
                || scopes
                    .iter()
                    .any(|scope| !ALL_SCOPES.contains(&scope.as_str()))
            {
                return Err(ApiError::bad_request("scopes"));
            }
            Some(scopes)
        }
    };
    let token = decode_exact(&body.refresh_token, 32).ok_or_else(ApiError::invalid_refresh)?;
    let hash = sha256(&token);
    let now = state.clock.now();
    let leeway = state.config.refresh_leeway_seconds;
    let shared = state.clone();
    let outcome = state
        .db
        .run(move |conn| {
            let tx = conn.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
            let Some(row) = tokens::find_refresh(&tx, &hash)? else {
                return Ok(Refreshed::Refused);
            };
            if row.expires_at <= now {
                return Ok(Refreshed::Refused);
            }
            if let Some(used_at) = row.used_at
                && now.saturating_sub(used_at) > leeway
            {
                // A token that was already rotated came back: two parties hold this family. Remove the device
                // (its sessions go with it, the open access token stops working) and make the person sign in.
                tokens::revoke_family(&tx, &row.family)?;
                let removal =
                    devices::remove(&tx, &row.account_id, std::slice::from_ref(&row.device_id))?;
                tx.commit()?;
                return Ok(Refreshed::Reuse(removal, row.account_id));
            }
            // What the device may hold now (a device that was granted the key since gets the rest), and of that what
            // was asked for.
            let device =
                devices::get(&tx, &row.device_id)?.ok_or_else(ApiError::invalid_refresh)?;
            let allowed = allowed_scopes(&device);
            let scopes: Vec<String> = match &asked {
                None => allowed,
                Some(asked) => asked
                    .iter()
                    .filter(|scope| allowed.contains(scope))
                    .cloned()
                    .collect(),
            };
            if scopes.is_empty() {
                return Err(ApiError::forbidden());
            }
            tokens::mark_used(&tx, &hash, now)?;
            let session = issue_session(
                &tx,
                &shared,
                &row.account_id,
                &row.device_id,
                &row.family,
                &scopes,
                now,
            )?;
            tx.commit()?;
            Ok(Refreshed::Session(session))
        })
        .await?;
    match outcome {
        Refreshed::Session(session) => Ok(Json(json!({ "session": session }))),
        Refreshed::Refused => Err(ApiError::invalid_refresh()),
        Refreshed::Reuse(removal, account) => {
            tracing::warn!("a refresh token was reused; its device was removed");
            announce_removal(&state, &account, &removal);
            Err(ApiError::invalid_refresh())
        }
    }
}

pub async fn logout(State(state): State<AppState>, auth: Auth) -> ApiResult<StatusCode> {
    let (account, device) = (auth.account_id.clone(), auth.device_id.clone());
    let removal = state
        .db
        .run(move |conn| {
            let tx = conn.transaction()?;
            let removal = devices::remove(&tx, &account, &[device])?;
            tx.commit()?;
            Ok(removal)
        })
        .await?;
    announce_removal(&state, &auth.account_id, &removal);
    Ok(StatusCode::NO_CONTENT)
}

pub async fn revoke_others(State(state): State<AppState>, auth: Auth) -> ApiResult<Json<Value>> {
    auth.require(scope::ACCOUNT)?;
    let (account, keep) = (auth.account_id.clone(), auth.device_id.clone());
    let removal = state
        .db
        .run(move |conn| {
            let tx = conn.transaction()?;
            let others = devices::ids_except(&tx, &account, Some(&keep))?;
            let removal = devices::remove(&tx, &account, &others)?;
            tx.commit()?;
            Ok(removal)
        })
        .await?;
    announce_removal(&state, &auth.account_id, &removal);
    Ok(Json(json!({ "removed": removal.removed.len() })))
}

#[derive(Deserialize)]
pub struct RecoveryBeginBody {
    email: String,
    recovery_auth: String,
}

const RECOVERY_SESSION_SECONDS: u64 = 600;

pub async fn recovery_begin(
    State(state): State<AppState>,
    ClientAddr(address): ClientAddr,
    ApiJson(body): ApiJson<RecoveryBeginBody>,
) -> ApiResult<Json<Value>> {
    state.rate(&format!("recovery:{address}"), 5, 3600)?;
    let email = validate::email(&body.email).map_err(|_| ApiError::invalid_credentials())?;
    let now = state.clock.now();
    let lock_key = format!("recovery:{email}");
    state
        .lockouts
        .check(&lock_key, now)
        .map_err(ApiError::locked)?;
    let secret = validate::bytes(&body.recovery_auth, 32, "recovery_auth")?;

    let lookup = email.clone();
    let account = state
        .db
        .run(move |conn| accounts::by_email(conn, &lookup))
        .await?;
    let recovery = account.as_ref().and_then(|row| row.recovery.clone());
    let verifier = recovery
        .as_ref()
        .map_or_else(|| state.dummy.clone(), |recovery| recovery.verifier.clone());
    let matches = verify_secret(&state, secret, verifier).await?;
    let (Some(account), Some(recovery)) = (account.filter(|_| matches), recovery) else {
        state.lockouts.failure(&lock_key, now);
        return Err(ApiError::invalid_credentials());
    };
    state.lockouts.success(&lock_key);

    let session = random_bytes::<32>();
    let hash = sha256(&session);
    let id = account.id.clone();
    let expires_at = now + RECOVERY_SESSION_SECONDS;
    state
        .db
        .run(move |conn| {
            let tx = conn.transaction()?;
            tokens::insert_action(&tx, &hash, &id, "recovery", expires_at)?;
            tx.commit()?;
            Ok(())
        })
        .await?;
    Ok(Json(json!({
        "recovery_session": encode(session),
        "wrapped_ak": encode(&recovery.wrapped_ak),
        "expires_at": expires_at,
    })))
}

#[derive(Deserialize)]
pub struct RecoveryCompleteBody {
    recovery_session: String,
    new_auth_key: String,
    kdf: Kdf,
    wrapped_ak: String,
    device: DeviceBody,
}

pub async fn recovery_complete(
    State(state): State<AppState>,
    ClientAddr(address): ClientAddr,
    ApiJson(body): ApiJson<RecoveryCompleteBody>,
) -> ApiResult<Json<Value>> {
    state.rate(&format!("recovery-complete:{address}"), 10, 3600)?;
    body.kdf.validate()?;
    let token =
        decode_exact(&body.recovery_session, 32).ok_or_else(ApiError::invalid_credentials)?;
    let hash = sha256(&token);
    let new_key = validate::bytes(&body.new_auth_key, 32, "new_auth_key")?;
    let wrapped = validate::bytes(&body.wrapped_ak, WRAPPED_KEY_LEN, "wrapped_ak")?;
    let device = body.device.parse()?;
    let kdf = (body.kdf.m, body.kdf.t, body.kdf.p);
    let now = state.clock.now();
    let password = Password {
        kdf,
        verifier: hash_secret(&state, new_key).await?,
        wrapped_ak: wrapped,
    };
    let family = random_id();
    let scopes = default_scopes();
    let shared = state.clone();
    let for_answer = password.clone();
    let (account, device_id, session, removal) = state
        .db
        .run(move |conn| {
            let tx = conn.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
            let account_id = tokens::take_action(&tx, &hash, "recovery", now)?
                .ok_or_else(ApiError::invalid_credentials)?;
            accounts::set_password(&tx, &account_id, &password)?;
            // Whoever held the old password or a session no longer does: every device goes, this one comes in.
            let all = devices::ids_except(&tx, &account_id, None)?;
            let removal = devices::remove(&tx, &account_id, &all)?;
            let device_id = enter_device(&tx, &shared, &account_id, device, true, now)?
                .row
                .id;
            let session =
                issue_session(&tx, &shared, &account_id, &device_id, &family, &scopes, now)?;
            let account = accounts::by_id(&tx, &account_id)?
                .ok_or_else(|| ApiError::internal("account vanished"))?;
            tx.commit()?;
            Ok((account, device_id, session, removal))
        })
        .await?;
    announce_removal(&state, &account.id, &removal);
    Ok(Json(sign_in_answer(
        &account,
        &for_answer,
        &device_id,
        &session,
        true,
    )))
}
