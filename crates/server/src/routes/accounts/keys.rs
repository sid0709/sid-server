//! Provider accounts and the account key's way onto a device that has none (`docs/federated-sign-in.md` 4.2, 4.4,
//! 4.5, 4.7): creating an account with a sign-up ticket, the first keys of an account made on the website, unlocking
//! with the recovery key, and starting over when every device and the recovery key are lost.

use axum::{Json, extract::State, http::StatusCode};
use serde::Deserialize;
use serde_json::{Value, json};
use sid_token::scope;

use super::{ParsedDevice, RecoveryBody, announce_removal, is_constraint, manage::load_account};
use crate::{
    auth::{Auth, ClientAddr, allowed_scopes, hash_secret, issue_session, verify_secret},
    error::{ApiError, ApiResult},
    routes::{
        ApiJson,
        provider::{IdentityProof, identity_of_account},
        provider_tokens,
        sessions::enter_device,
    },
    state::AppState,
    store::{
        accounts::{self, AccountRow, Recovery},
        devices,
        identities::{self, IdentityRow},
        joins, key_copies, records,
    },
    util::{encode, random_id},
    validate::{self, WRAPPED_KEY_LEN},
};

/// Keys a device made: the recovery key's verifier input and wrap, and the account-key check.
pub struct NewKeys {
    pub recovery_auth: Vec<u8>,
    pub recovery_wrapped: Vec<u8>,
    pub ak_check: Vec<u8>,
}

impl NewKeys {
    pub fn parse(recovery: &RecoveryBody, ak_check: &str) -> ApiResult<Self> {
        Ok(Self {
            recovery_auth: validate::bytes(&recovery.auth, 32, "recovery.auth")?,
            recovery_wrapped: validate::bytes(
                &recovery.wrapped_ak,
                WRAPPED_KEY_LEN,
                "recovery.wrapped_ak",
            )?,
            ak_check: validate::bytes(ak_check, 32, "ak_check")?,
        })
    }

    async fn recovery(self, state: &AppState) -> ApiResult<(Recovery, Vec<u8>)> {
        let verifier = hash_secret(state, self.recovery_auth).await?;
        Ok((
            Recovery {
                verifier,
                wrapped_ak: self.recovery_wrapped,
            },
            self.ak_check,
        ))
    }
}

/// `POST /v1/accounts` with a sign-up ticket. With keys (an app), the account is made with them and the device holds
/// the account key; without (the website), the account is keyless until its first app device makes them.
pub async fn register_with_identity(
    state: &AppState,
    ticket: &str,
    account_id: Option<String>,
    keys: Option<NewKeys>,
    device: ParsedDevice,
) -> ApiResult<(StatusCode, Json<Value>)> {
    let now = state.clock.now();
    if let Some(id) = &account_id {
        validate::identifier(id, "account_id")?;
    }
    let holds_key = keys.is_some();
    if holds_key != account_id.is_some() || holds_key != device.key_proof.is_some() {
        return Err(ApiError::bad_request(
            "keys need account_id, recovery, ak_check and the device's key_proof together",
        ));
    }
    if holds_key && device.platform == "web" {
        // The website manages an account; it never holds its key.
        return Err(ApiError::forbidden());
    }
    let identity = state
        .providers
        .tickets
        .take(ticket, now)
        .ok_or_else(ApiError::invalid_ticket)?;
    let (recovery, ak_check) = match keys {
        Some(keys) => {
            let (recovery, check) = keys.recovery(state).await?;
            (Some(recovery), Some(check))
        }
        None => (None, None),
    };
    let row = AccountRow {
        id: account_id.unwrap_or_else(random_id),
        email: identity.email.clone(),
        created_at: now,
        verified_at: identity.email.as_ref().map(|_| now),
        password: None,
        recovery,
        ak_check,
        used_bytes: 0,
        quota_bytes: None,
    };
    let linked = IdentityRow {
        id: random_id(),
        account_id: row.id.clone(),
        provider: identity.provider.name().to_owned(),
        identity_hash: identity.hash.to_vec(),
        email: identity.email.clone(),
        created_at: now,
    };
    let family = random_id();
    let shared = state.clone();
    let (account_id, entered, session) = state
        .db
        .run(move |conn| {
            let tx = conn.transaction()?;
            if let Some(email) = &row.email
                && accounts::by_email(&tx, email)?.is_some()
            {
                // Never joined by address: the person signs in with the password and links the provider there.
                return Err(ApiError::email_taken());
            }
            match accounts::insert(&tx, &row) {
                Ok(()) => {}
                Err(error) if is_constraint(&error) => {
                    return Err(ApiError::bad_request("account_id is taken; make another"));
                }
                Err(error) => return Err(error.into()),
            }
            match identities::insert(&tx, &linked) {
                Ok(()) => {}
                Err(error) if is_constraint(&error) => return Err(ApiError::identity_taken()),
                Err(error) => return Err(error.into()),
            }
            // A new identity has no older token to revoke.
            provider_tokens::keep(&tx, &identity, &linked.id, &row.id, now)?;
            let entered = enter_device(&tx, &shared, &row.id, device, holds_key, now)?;
            let scopes = allowed_scopes(&entered.row);
            let session = issue_session(
                &tx,
                &shared,
                &row.id,
                &entered.row.id,
                &family,
                &scopes,
                now,
            )?;
            tx.commit()?;
            Ok((row.id, entered, session))
        })
        .await?;
    Ok((
        StatusCode::CREATED,
        Json(json!({
            "account_id": account_id,
            "device_id": entered.row.id,
            "session": session,
            "enrolled": entered.row.enrolled,
            "email_verification": "off",
        })),
    ))
}

#[derive(Deserialize)]
pub struct FirstKeysBody {
    recovery: RecoveryBody,
    ak_check: String,
    key_proof: String,
}

/// `POST /v1/account/keys`: the first app device of an account made on the website makes its keys.
pub async fn first_keys(
    State(state): State<AppState>,
    auth: Auth,
    ApiJson(body): ApiJson<FirstKeysBody>,
) -> ApiResult<StatusCode> {
    auth.require(scope::JOIN)?;
    let keys = NewKeys::parse(&body.recovery, &body.ak_check)?;
    let proof = validate::bytes(&body.key_proof, 32, "key_proof")?;
    let (recovery, ak_check) = keys.recovery(&state).await?;
    let (account, device) = (auth.account_id.clone(), auth.device_id.clone());
    state
        .db
        .run(move |conn| {
            let tx = conn.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
            let row = accounts::by_id(&tx, &account)?.ok_or_else(ApiError::unauthorized)?;
            if row.has_keys() {
                return Err(ApiError::keys_exist());
            }
            accounts::set_keys(&tx, &account, &recovery, &ak_check)?;
            devices::enroll(&tx, &device, Some(&proof))?;
            tx.commit()?;
            Ok(())
        })
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
pub struct EnrollBody {
    recovery_auth: String,
}

/// `POST /v1/recovery/enroll`: a device without the key unlocks it with the recovery key. Nothing else changes: no
/// other device is signed out, since no secret of the sign-in changed.
pub async fn recovery_enroll(
    State(state): State<AppState>,
    ClientAddr(address): ClientAddr,
    auth: Auth,
    ApiJson(body): ApiJson<EnrollBody>,
) -> ApiResult<Json<Value>> {
    auth.require(scope::JOIN)?;
    state.rate(&format!("recovery-enroll:{address}"), 5, 3600)?;
    let now = state.clock.now();
    let lock = format!("recovery:{}", auth.account_id);
    state.lockouts.check(&lock, now).map_err(ApiError::locked)?;
    let secret = validate::bytes(&body.recovery_auth, 32, "recovery_auth")?;
    let account = load_account(&state, &auth).await?;
    let verifier = account
        .recovery
        .as_ref()
        .map_or_else(|| state.dummy.clone(), |recovery| recovery.verifier.clone());
    let matches = verify_secret(&state, secret, verifier).await?;
    let Some(recovery) = account.recovery.clone().filter(|_| matches) else {
        state.lockouts.failure(&lock, now);
        return Err(ApiError::invalid_credentials());
    };
    state.lockouts.success(&lock);
    let device = auth.device_id.clone();
    state
        .db
        .run(move |conn| {
            let tx = conn.transaction()?;
            devices::enroll(&tx, &device, None)?;
            tx.commit()?;
            Ok(())
        })
        .await?;
    Ok(Json(json!({
        "wrapped_ak": encode(&recovery.wrapped_ak),
        "ak_check": account.ak_check.as_ref().map(encode),
        "email": account.email,
    })))
}

#[derive(Deserialize)]
pub struct ResetBody {
    identity: IdentityProof,
    recovery: RecoveryBody,
    ak_check: String,
    key_proof: String,
}

/// `POST /v1/account/reset-keys`: new keys made on a device that has none, when the old key is out of reach. Every
/// record, message, request and other device of the account goes; its identities stay.
pub async fn reset_keys(
    State(state): State<AppState>,
    auth: Auth,
    ApiJson(body): ApiJson<ResetBody>,
) -> ApiResult<StatusCode> {
    auth.require(scope::JOIN)?;
    let account = load_account(&state, &auth).await?;
    if account.password.is_some() {
        // The password's own recovery keeps the data: it needs the recovery key, which this is for lacking.
        return Err(ApiError::has_password());
    }
    identity_of_account(&state, &account.id, &body.identity).await?;
    let keys = NewKeys::parse(&body.recovery, &body.ak_check)?;
    let proof = validate::bytes(&body.key_proof, 32, "key_proof")?;
    let (recovery, ak_check) = keys.recovery(&state).await?;
    let (account_id, device) = (auth.account_id.clone(), auth.device_id.clone());
    let removal = state
        .db
        .run(move |conn| {
            let tx = conn.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
            let others = devices::ids_except(&tx, &account_id, Some(&device))?;
            let removal = devices::remove(&tx, &account_id, &others)?;
            records::wipe_all(&tx, &account_id)?;
            tx.execute("DELETE FROM inbox WHERE account_id = ?1", [&account_id])?;
            joins::delete_of_account(&tx, &account_id)?;
            // The kept copy is of the key that goes.
            key_copies::delete(&tx, &account_id)?;
            accounts::set_keys(&tx, &account_id, &recovery, &ak_check)?;
            devices::enroll(&tx, &device, Some(&proof))?;
            tx.commit()?;
            Ok(removal)
        })
        .await?;
    announce_removal(&state, &auth.account_id, &removal);
    Ok(StatusCode::NO_CONTENT)
}
