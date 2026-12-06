//! Registration, the account itself, verification, deletion and export.

use axum::{
    Json,
    extract::State,
    http::{HeaderValue, StatusCode, header},
    response::{Html, IntoResponse, Response},
};
use rusqlite::ErrorCode;
use serde::Deserialize;
use serde_json::{Value, json};
use sid_token::scope;
use subtle::ConstantTimeEq;

use super::{ApiJson, ApiQuery};
use crate::{
    auth::{Auth, ClientAddr, default_scopes, hash_secret, issue_session, verify_secret},
    config::EmailVerification,
    error::{ApiError, ApiResult},
    hub::Event,
    mail,
    state::AppState,
    store::{
        accounts::{self, AccountRow},
        devices::{self, DeviceRow},
        inbox, records, tokens,
    },
    util::{decode_exact, encode, random_bytes, random_id, sha256},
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

/// Makes a verification token and mails the link. Failures are logged (without the address) and not reported: the
/// person can ask for the mail again.
async fn send_verification_mail(state: &AppState, account: &str, email: &str) {
    let token = random_bytes::<32>();
    let hash = sha256(&token);
    let expires_at = state.clock.now() + 24 * 3600;
    let id = account.to_owned();
    let stored = state
        .db
        .run(move |conn| {
            let tx = conn.transaction()?;
            tokens::insert_action(&tx, &hash, &id, "verify_email", expires_at)?;
            tx.commit()?;
            Ok(())
        })
        .await;
    if stored.is_err() {
        return;
    }
    let link = format!(
        "{}/v1/verify?token={}",
        state.config.public_url,
        encode(token)
    );
    let message = mail::verification_mail(email, &link);
    let mailer = state.mailer.clone();
    let sent = tokio::task::spawn_blocking(move || mailer.send(message)).await;
    if !matches!(sent, Ok(Ok(()))) {
        tracing::warn!("verification mail could not be sent");
    }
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

async fn load_account(state: &AppState, auth: &Auth) -> ApiResult<AccountRow> {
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

pub async fn send_verification(State(state): State<AppState>, auth: Auth) -> ApiResult<StatusCode> {
    auth.require(scope::ACCOUNT)?;
    if state.config.email_verification == EmailVerification::Off {
        return Err(ApiError::bad_request(
            "this server does not verify addresses",
        ));
    }
    state.rate(&format!("verify:{}", auth.account_id), 3, 3600)?;
    let account = load_account(&state, &auth).await?;
    if account.verified_at.is_some() {
        return Ok(StatusCode::NO_CONTENT);
    }
    send_verification_mail(&state, &account.id, &account.email).await;
    Ok(StatusCode::ACCEPTED)
}

#[derive(Deserialize)]
pub struct VerifyQuery {
    token: String,
}

fn is_token(text: &str) -> bool {
    text.len() == 43 && decode_exact(text, 32).is_some()
}

/// The page the mailed link opens: a button that confirms (so a mail scanner that opens links does not).
pub async fn verify_page(ApiQuery(query): ApiQuery<VerifyQuery>) -> Response {
    if !is_token(&query.token) {
        return (
            StatusCode::BAD_REQUEST,
            Html("<p>This link is not valid.</p>"),
        )
            .into_response();
    }
    Html(format!(
        "<!doctype html><meta charset=utf-8><meta name=viewport content=\"width=device-width\"><title>Sid</title>\
         <body style=\"font-family:system-ui;max-width:28rem;margin:4rem auto;padding:0 1rem\">\
         <h1>Confirm your email address</h1>\
         <form method=post action=\"/v1/verify\"><input type=hidden name=token value=\"{}\">\
         <button style=\"font-size:1rem;padding:.6rem 1.2rem\">Confirm</button></form></body>",
        query.token
    ))
    .into_response()
}

/// Confirms an address: JSON `{"token"}` from an app, or the form the page above posts.
pub async fn verify(
    State(state): State<AppState>,
    ClientAddr(address): ClientAddr,
    headers: axum::http::HeaderMap,
    body: axum::body::Bytes,
) -> Response {
    if let Err(error) = state.rate(&format!("verify-token:{address}"), 20, 3600) {
        return error.into_response();
    }
    let is_json = headers
        .get(header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .is_some_and(|value| value.starts_with("application/json"));
    let token = if is_json {
        serde_json::from_slice::<Value>(&body)
            .ok()
            .and_then(|value| {
                value
                    .get("token")
                    .and_then(Value::as_str)
                    .map(str::to_owned)
            })
    } else {
        std::str::from_utf8(&body)
            .ok()
            .and_then(|text| text.split('&').find_map(|pair| pair.strip_prefix("token=")))
            .map(str::to_owned)
    };
    let Some(token) = token.filter(|token| is_token(token)) else {
        return ApiError::bad_request("token").into_response();
    };
    let hash = sha256(&decode_exact(&token, 32).unwrap_or_default());
    let now = state.clock.now();
    let confirmed = state
        .db
        .run(move |conn| {
            let tx = conn.transaction()?;
            let Some(account) = tokens::take_action(&tx, &hash, "verify_email", now)? else {
                return Ok(false);
            };
            accounts::mark_verified(&tx, &account, now)?;
            tx.commit()?;
            Ok(true)
        })
        .await;
    match confirmed {
        Ok(true) if is_json => StatusCode::NO_CONTENT.into_response(),
        Ok(true) => Html("<!doctype html><meta charset=utf-8><title>Sid</title><body style=\"font-family:system-ui;max-width:28rem;margin:4rem auto\"><h1>Your address is confirmed</h1><p>You can close this page.</p></body>").into_response(),
        Ok(false) => ApiError::bad_request("the link is not valid or has expired").into_response(),
        Err(error) => error.into_response(),
    }
}
