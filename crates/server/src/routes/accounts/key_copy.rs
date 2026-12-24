//! The copy of the account key (`docs/federated-sign-in.md` 4.12): a device that holds the key hands it over or takes
//! it away, and a device signed in without it takes the copy there is. An account without a copy is end-to-end
//! encrypted: its key reaches a new device only from a device that holds it, or from the recovery key.

use axum::{Json, extract::State, http::StatusCode};
use serde::Deserialize;
use serde_json::{Value, json};
use sid_token::scope;
use zeroize::Zeroizing;

use crate::{
    auth::Auth,
    error::{ApiError, ApiResult},
    key_copy::KeyCopies,
    routes::ApiJson,
    state::AppState,
    store::{accounts, devices, key_copies},
    util::encode,
    validate,
};

fn copies(state: &AppState) -> ApiResult<&KeyCopies> {
    state.key_copies.as_ref().ok_or_else(ApiError::not_found)
}

#[derive(Deserialize)]
pub struct KeyCopyBody {
    key: String,
    ak_check: String,
}

/// `PUT /v1/account/key-copy`: a device that holds the key has the server keep it, so that the account's new devices
/// need only the sign-in.
pub async fn store_key_copy(
    State(state): State<AppState>,
    auth: Auth,
    ApiJson(body): ApiJson<KeyCopyBody>,
) -> ApiResult<StatusCode> {
    auth.require(scope::SYNC)?;
    let key = Zeroizing::new(validate::bytes(&body.key, 32, "key")?);
    let check = validate::bytes(&body.ak_check, 32, "ak_check")?;
    let sealed = copies(&state)?
        .seal(&auth.account_id, &key)
        .ok_or_else(|| ApiError::internal("the key could not be sealed"))?;
    let (account, now) = (auth.account_id.clone(), state.clock.now());
    state
        .db
        .run(move |conn| {
            let tx = conn.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
            let row = accounts::by_id(&tx, &account)?.ok_or_else(ApiError::unauthorized)?;
            // Only a provider account has a check: a password account opens its key with the password and needs no
            // copy.
            if row.ak_check.as_deref() != Some(check.as_slice()) {
                return Err(ApiError::bad_request("ak_check is not this account's"));
            }
            key_copies::put(&tx, &account, &sealed, now)?;
            tx.commit()?;
            Ok(())
        })
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

/// `DELETE /v1/account/key-copy`: end-to-end encryption on.
pub async fn delete_key_copy(State(state): State<AppState>, auth: Auth) -> ApiResult<StatusCode> {
    auth.require(scope::SYNC)?;
    let account = auth.account_id.clone();
    state
        .db
        .run(move |conn| Ok(key_copies::delete(conn, &account)?))
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

/// `POST /v1/account/key-copy/take`: a device signed in without the key takes the kept copy and holds the key from
/// now on. No other device is asked.
pub async fn take_key_copy(State(state): State<AppState>, auth: Auth) -> ApiResult<Json<Value>> {
    auth.require(scope::JOIN)?;
    copies(&state)?;
    state.rate(&format!("key-copy:{}", auth.account_id), 10, 3600)?;
    let shared = state.clone();
    let (account, device) = (auth.account_id.clone(), auth.device_id.clone());
    let (key, check, email) = state
        .db
        .run(move |conn| {
            let tx = conn.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
            let asking = devices::get(&tx, &device)?.ok_or_else(ApiError::unauthorized)?;
            // The website manages an account; it never holds its key.
            if asking.platform == "web" {
                return Err(ApiError::forbidden());
            }
            let row = accounts::by_id(&tx, &account)?.ok_or_else(ApiError::unauthorized)?;
            let sealed = key_copies::get(&tx, &account)?.ok_or_else(ApiError::not_found)?;
            let key = copies(&shared)?
                .open(&account, &sealed)
                .ok_or_else(ApiError::not_found)?;
            devices::enroll(&tx, &device, None)?;
            tx.commit()?;
            Ok((key, row.ak_check, row.email))
        })
        .await?;
    Ok(Json(json!({
        "key": encode(key.as_slice()),
        "ak_check": check.map(encode),
        "email": email,
    })))
}
