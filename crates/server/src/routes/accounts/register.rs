//! Registration and the key-derivation parameters a client asks for before it.

use axum::{Json, extract::State, http::StatusCode};
use rusqlite::ErrorCode;
use serde::Deserialize;
use serde_json::{Value, json};
use subtle::ConstantTimeEq;

use super::{
    keys::{NewKeys, register_with_identity},
    verify::send_verification_mail,
};
use crate::{
    auth::{ClientAddr, default_scopes, hash_secret, issue_session},
    config::EmailVerification,
    error::{ApiError, ApiResult},
    routes::ApiJson,
    state::AppState,
    store::{
        accounts::{self, AccountRow, Password, Recovery},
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
pub struct TicketBody {
    ticket: String,
}

/// A password account (`email`, `auth_key`, `kdf`, `wrapped_ak`, `recovery`), or a provider account (`identity`
/// with a sign-up ticket, and when an app makes the keys `account_id`, `recovery`, `ak_check` and the device's proof).
#[derive(Deserialize)]
pub struct RegisterBody {
    #[serde(default)]
    email: Option<String>,
    #[serde(default)]
    auth_key: Option<String>,
    #[serde(default)]
    kdf: Option<Kdf>,
    #[serde(default)]
    wrapped_ak: Option<String>,
    #[serde(default)]
    recovery: Option<RecoveryBody>,
    device: DeviceBody,
    #[serde(default)]
    invite: Option<String>,
    #[serde(default)]
    identity: Option<TicketBody>,
    #[serde(default)]
    account_id: Option<String>,
    #[serde(default)]
    ak_check: Option<String>,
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
    if let Some(identity) = &body.identity {
        let device = body.device.parse()?;
        let keys = match (&body.recovery, &body.ak_check) {
            (Some(recovery), Some(check)) => Some(NewKeys::parse(recovery, check)?),
            (None, None) => None,
            _ => return Err(ApiError::bad_request("recovery and ak_check go together")),
        };
        return register_with_identity(&state, &identity.ticket, body.account_id, keys, device)
            .await;
    }
    let missing = || ApiError::bad_request("email, auth_key, kdf, wrapped_ak and recovery");
    let (Some(email), Some(auth_key), Some(kdf), Some(wrapped_ak), Some(recovery)) = (
        &body.email,
        &body.auth_key,
        &body.kdf,
        &body.wrapped_ak,
        &body.recovery,
    ) else {
        return Err(missing());
    };
    let email = validate::email(email)?;
    kdf.validate()?;
    let auth_key = validate::bytes(auth_key, 32, "auth_key")?;
    let wrapped_ak = validate::bytes(wrapped_ak, WRAPPED_KEY_LEN, "wrapped_ak")?;
    let recovery_auth = validate::bytes(&recovery.auth, 32, "recovery.auth")?;
    let recovery_wrapped =
        validate::bytes(&recovery.wrapped_ak, WRAPPED_KEY_LEN, "recovery.wrapped_ak")?;
    let device = body.device.parse()?;

    let auth = hash_secret(&state, auth_key).await?;
    let recovery = hash_secret(&state, recovery_auth).await?;
    let now = state.clock.now();
    let account_id = random_id();
    let family = random_id();
    let row = AccountRow {
        id: account_id.clone(),
        email: Some(email.clone()),
        created_at: now,
        verified_at: None,
        password: Some(Password {
            kdf: (kdf.m, kdf.t, kdf.p),
            verifier: auth,
            wrapped_ak,
        }),
        recovery: Some(Recovery {
            verifier: recovery,
            wrapped_ak: recovery_wrapped,
        }),
        ak_check: None,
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
                enrolled: true,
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
            .and_then(|account| account.password)
            .map_or(defaults, |password| Kdf::standard(password.kdf)),
    };
    Ok(Json(json!({ "kdf": kdf })))
}
