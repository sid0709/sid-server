//! Registration and the key-derivation parameters a client asks for before it.

use axum::{Json, extract::State, http::StatusCode};
use rusqlite::ErrorCode;
use serde::Deserialize;
use serde_json::{Value, json};
use subtle::ConstantTimeEq;

use super::verify::send_verification_mail;
use crate::{
    auth::{ClientAddr, default_scopes, hash_secret, issue_session},
    config::EmailVerification,
    error::{ApiError, ApiResult},
    routes::ApiJson,
    state::AppState,
    store::{
        accounts::{self, AccountRow},
        devices::{self, DeviceRow},
    },
    util::random_id,
    validate::{self, Kdf, WRAPPED_KEY_LEN},
};

#[derive(Deserialize)]
pub struct DeviceBody {
    pub id: String,
    pub name: String,
    pub platform: String,
    pub public_key: String,
    #[serde(default)]
    pub key_proof: Option<String>,
}

/// A device description whose fields have been checked.
pub struct ParsedDevice {
    pub id: String,
    pub name: String,
    pub platform: String,
    pub public_key: Vec<u8>,
    pub key_proof: Option<Vec<u8>>,
}

impl DeviceBody {
    pub fn parse(&self) -> ApiResult<ParsedDevice> {
        validate::identifier(&self.id, "device id")?;
        Ok(ParsedDevice {
            id: self.id.clone(),
            name: validate::device_name(&self.name)?,
            platform: validate::platform(&self.platform)?,
            public_key: validate::bytes(&self.public_key, 32, "device public key")?,
            key_proof: self
                .key_proof
                .as_deref()
                .map(|proof| validate::bytes(proof, 32, "device key proof"))
                .transpose()?,
        })
    }
}

#[derive(Deserialize)]
pub struct RecoveryBody {
    pub auth: String,
    pub wrapped_ak: String,
}

#[derive(Deserialize)]
pub struct RegisterBody {
    email: String,
    auth_key: String,
    kdf: Kdf,
    wrapped_ak: String,
    recovery: RecoveryBody,
    device: DeviceBody,
    #[serde(default)]
    invite: Option<String>,
}

/// Whether an insert failed on a uniqueness or key constraint.
pub fn is_constraint(error: &rusqlite::Error) -> bool {
    matches!(error, rusqlite::Error::SqliteFailure(failure, _) if failure.code == ErrorCode::ConstraintViolation)
}

pub async fn register(
    State(state): State<AppState>,
    ClientAddr(address): ClientAddr,
    ApiJson(body): ApiJson<RegisterBody>,
) -> ApiResult<(StatusCode, Json<Value>)> {
    if !state.config.registration_open {
        return Err(ApiError::registration_closed());
    }
    state.rate(&format!("register:{address}"), 5, 3600)?;
    if let Some(code) = &state.config.invite_code {
        let given = body.invite.as_deref().unwrap_or("");
        if !bool::from(given.as_bytes().ct_eq(code.as_bytes())) {
            return Err(ApiError::registration_closed());
        }
    }
    let email = validate::email(&body.email)?;
    body.kdf.validate()?;
    let auth_key = validate::bytes(&body.auth_key, 32, "auth_key")?;
    let wrapped_ak = validate::bytes(&body.wrapped_ak, WRAPPED_KEY_LEN, "wrapped_ak")?;
    let recovery_auth = validate::bytes(&body.recovery.auth, 32, "recovery.auth")?;
    let recovery_wrapped = validate::bytes(
        &body.recovery.wrapped_ak,
        WRAPPED_KEY_LEN,
        "recovery.wrapped_ak",
    )?;
    let device = body.device.parse()?;

    let auth = hash_secret(&state, auth_key).await?;
    let recovery = hash_secret(&state, recovery_auth).await?;
    let now = state.clock.now();
    let account_id = random_id();
    let family = random_id();
    let row = AccountRow {
        id: account_id.clone(),
        email: email.clone(),
        created_at: now,
        verified_at: None,
        kdf: (body.kdf.m, body.kdf.t, body.kdf.p),
        auth,
        wrapped_ak,
        recovery,
        recovery_wrapped_ak: recovery_wrapped,
        used_bytes: 0,
        quota_bytes: None,
    };
    let scopes = default_scopes();
    let device_id = device.id.clone();
    let shared = state.clone();
    let session = state
        .db
        .run(move |conn| {
            let tx = conn.transaction()?;
            match accounts::insert(&tx, &row) {
                Ok(()) => {}
                Err(error) if is_constraint(&error) => return Err(ApiError::email_taken()),
                Err(error) => return Err(error.into()),
            }
            let device_row = DeviceRow {
                id: device.id,
                account_id: row.id.clone(),
                name: device.name,
                platform: device.platform,
                public_key: device.public_key,
                key_proof: device.key_proof,
                created_at: now,
                last_seen_at: now,
                push_provider: None,
                push_token: None,
            };
            match devices::insert(&tx, &device_row) {
                Ok(()) => {}
                Err(error) if is_constraint(&error) => return Err(ApiError::device_exists()),
                Err(error) => return Err(error.into()),
            }
            let session =
                issue_session(&tx, &shared, &row.id, &device_row.id, &family, &scopes, now)?;
            tx.commit()?;
            Ok(session)
        })
        .await?;

    let verification = match state.config.email_verification {
        EmailVerification::Off => "off",
        EmailVerification::Optional => "sent",
        EmailVerification::Required => "required",
    };
    if state.config.email_verification != EmailVerification::Off {
        send_verification_mail(&state, &account_id, &email).await;
    }
    Ok((
        StatusCode::CREATED,
        Json(json!({
            "account_id": account_id,
            "device_id": device_id,
            "session": session,
            "email_verification": verification,
        })),
    ))
}

#[derive(Deserialize)]
pub struct PreloginBody {
    email: String,
}

/// The key-derivation parameters to use for an email. An unknown email gets the defaults, so the answer does not
/// tell whether an account exists.
pub async fn prelogin(
    State(state): State<AppState>,
    ClientAddr(address): ClientAddr,
    ApiJson(body): ApiJson<PreloginBody>,
) -> ApiResult<Json<Value>> {
    state.rate(&format!("prelogin:{address}"), 60, 60)?;
    let defaults = Kdf::standard(state.config.kdf);
    let kdf = match validate::email(&body.email) {
        Err(_) => defaults,
        Ok(email) => state
            .db
            .run(move |conn| accounts::by_email(conn, &email))
            .await?
            .map_or(defaults, |account| Kdf::standard(account.kdf)),
    };
    Ok(Json(json!({ "kdf": kdf })))
}
