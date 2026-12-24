//! The HTTP routes (`docs/protocol.md`).

mod accounts;
mod apple_events;
mod devices;
mod events;
mod inbox;
mod join;
mod provider;
pub(crate) mod provider_tokens;
mod sessions;
mod sync;

use std::time::Instant;

use axum::{
    Json, Router,
    extract::{
        DefaultBodyLimit, FromRequest, FromRequestParts, MatchedPath, Query, Request,
        rejection::JsonRejection,
    },
    http::{HeaderValue, StatusCode, header, request::Parts},
    middleware::{self, Next},
    response::Response,
    routing::{delete, get, patch, post, put},
};
use serde::de::DeserializeOwned;
use serde_json::{Value, json};

use crate::{
    error::{ApiError, ApiResult},
    state::AppState,
    store::records::{COLLECTIONS, MAX_PAYLOAD},
};

/// A JSON body, with errors in the protocol's own shape.
pub struct ApiJson<T>(pub T);

impl<S, T> FromRequest<S> for ApiJson<T>
where
    S: Send + Sync,
    T: DeserializeOwned,
{
    type Rejection = ApiError;

    async fn from_request(request: Request, state: &S) -> Result<Self, ApiError> {
        match Json::<T>::from_request(request, state).await {
            Ok(Json(value)) => Ok(Self(value)),
            Err(rejection) => Err(match rejection {
                JsonRejection::BytesRejection(_)
                    if rejection.status() == StatusCode::PAYLOAD_TOO_LARGE =>
                {
                    ApiError::payload_too_large("body too large")
                }
                _ => ApiError::bad_request("malformed JSON body"),
            }),
        }
    }
}

/// Query parameters, with errors in the protocol's own shape.
pub struct ApiQuery<T>(pub T);

impl<S, T> FromRequestParts<S> for ApiQuery<T>
where
    S: Send + Sync,
    T: DeserializeOwned,
{
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, ApiError> {
        Query::<T>::from_request_parts(parts, state)
            .await
            .map(|Query(value)| Self(value))
            .map_err(|_| ApiError::bad_request("query parameters"))
    }
}

/// What a record batch may weigh: 1 MiB of records and the JSON around them.
pub const SYNC_BODY_LIMIT: usize = 1024 * 1024 + 64 * 1024;
/// What every other request may weigh.
pub const BODY_LIMIT: usize = 64 * 1024;

pub fn router(state: AppState) -> Router {
    Router::new()
        .route("/healthz", get(health))
        .route("/v1/info", get(info))
        .route("/v1/auth/nonce", post(provider::nonce))
        .route("/v1/auth/provider", post(provider::sign_in))
        .route("/v1/auth/apple/notifications", post(apple_events::receive))
        .route("/v1/accounts", post(accounts::register))
        .route("/v1/accounts/prelogin", post(accounts::prelogin))
        .route("/v1/account", get(accounts::show))
        .route("/v1/account/password", post(accounts::change_password))
        .route(
            "/v1/account/key-copy",
            put(accounts::store_key_copy).delete(accounts::delete_key_copy),
        )
        .route("/v1/account/key-copy/take", post(accounts::take_key_copy))
        .route(
            "/v1/account/recovery-key",
            post(accounts::rotate_recovery_key),
        )
        .route("/v1/account/delete", post(accounts::delete))
        .route("/v1/account/deletion", get(accounts::deletion))
        .route(
            "/v1/account/deletion/confirm",
            post(accounts::confirm_deletion),
        )
        .route(
            "/v1/account/deletion/cancel",
            post(accounts::cancel_deletion),
        )
        .route("/v1/account/keys", post(accounts::first_keys))
        .route("/v1/account/reset-keys", post(accounts::reset_keys))
        .route("/v1/account/identities", post(accounts::link))
        .route("/v1/account/identities/{id}", delete(accounts::unlink))
        .route("/v1/account/export", post(accounts::export))
        .route(
            "/v1/account/verification",
            post(accounts::send_verification),
        )
        .route(
            "/v1/verify",
            get(accounts::verify_page).post(accounts::verify),
        )
        .route(
            "/v1/sessions",
            post(sessions::login).delete(sessions::logout),
        )
        .route("/v1/sessions/refresh", post(sessions::refresh))
        .route("/v1/sessions/revoke-others", post(sessions::revoke_others))
        .route("/v1/recovery/begin", post(sessions::recovery_begin))
        .route("/v1/recovery/complete", post(sessions::recovery_complete))
        .route("/v1/recovery/enroll", post(accounts::recovery_enroll))
        .route("/v1/join", get(join::list).post(join::ask))
        .route("/v1/join/{id}", get(join::show))
        .route("/v1/join/{id}/nonce", post(join::approver_nonce))
        .route("/v1/join/{id}/reveal", post(join::reveal))
        .route("/v1/join/{id}/grant", post(join::grant))
        .route("/v1/join/{id}/deny", post(join::deny))
        .route("/v1/devices", get(devices::list))
        .route(
            "/v1/devices/{id}",
            patch(devices::patch).delete(devices::remove),
        )
        .route(
            "/v1/devices/{id}/push",
            put(devices::set_push).delete(devices::clear_push),
        )
        .route("/v1/devices/{id}/inbox", post(inbox::post))
        .route("/v1/inbox", get(inbox::list))
        .route("/v1/inbox/{id}", delete(inbox::ack))
        .route("/v1/sync", get(sync::heads).delete(sync::wipe_all))
        .route(
            "/v1/sync/{collection}",
            get(sync::pull)
                .delete(sync::wipe_one)
                .post(sync::push)
                .layer(DefaultBodyLimit::max(SYNC_BODY_LIMIT)),
        )
        .route("/v1/events", get(events::stream))
        .route("/v1/events/poll", get(events::poll))
        .fallback(not_found)
        .layer(DefaultBodyLimit::max(BODY_LIMIT))
        .layer(middleware::from_fn(log_requests))
        .layer(middleware::from_fn(security_headers))
        .with_state(state)
}

/// One structured line a request: the route pattern (never the path, which holds ids), the status and the time.
async fn log_requests(request: Request, next: Next) -> Response {
    let method = request.method().clone();
    let route = request
        .extensions()
        .get::<MatchedPath>()
        .map_or_else(|| "(none)".to_owned(), |path| path.as_str().to_owned());
    let started = Instant::now();
    let response = next.run(request).await;
    tracing::info!(
        method = %method,
        route = %route,
        status = response.status().as_u16(),
        millis = started.elapsed().as_millis() as u64,
        "request"
    );
    response
}

/// Nothing the service answers is to be cached or sniffed; the one HTML page may not load or frame anything.
async fn security_headers(request: Request, next: Next) -> Response {
    let mut response = next.run(request).await;
    let is_html = response
        .headers()
        .get(header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .is_some_and(|value| value.starts_with("text/html"));
    let headers = response.headers_mut();
    headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    headers.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    headers.insert(
        header::REFERRER_POLICY,
        HeaderValue::from_static("no-referrer"),
    );
    if is_html {
        headers.insert(
            header::CONTENT_SECURITY_POLICY,
            HeaderValue::from_static(
                "default-src 'none'; style-src 'unsafe-inline'; form-action 'self'; frame-ancestors 'none'",
            ),
        );
        headers.insert(header::X_FRAME_OPTIONS, HeaderValue::from_static("DENY"));
    }
    response
}

async fn not_found() -> ApiError {
    ApiError::not_found()
}

async fn health(
    axum::extract::State(state): axum::extract::State<AppState>,
) -> ApiResult<Json<Value>> {
    state
        .db
        .run(|conn| Ok(conn.query_row("SELECT 1", [], |row| row.get::<_, i64>(0))?))
        .await?;
    Ok(Json(json!({ "status": "ok" })))
}

async fn info(axum::extract::State(state): axum::extract::State<AppState>) -> Json<Value> {
    let (m, t, p) = state.config.kdf;
    Json(json!({
        "api": 1,
        "name": "sid-server",
        "time": state.clock.now(),
        "registration": if state.config.registration_open { "open" } else { "closed" },
        // Whether sign-up needs an invite code (never the code itself).
        "invite": state.config.invite_code.is_some(),
        "email_verification": state.config.email_verification.as_str(),
        "kdf": { "alg": "argon2id", "m": m, "t": t, "p": p },
        "limits": {
            "record_batch": 500,
            "record_bytes": MAX_PAYLOAD,
            "body_bytes": SYNC_BODY_LIMIT,
            "inbox_bytes": 64 * 1024,
            "quota_bytes": state.config.quota_bytes,
        },
        "collections": COLLECTIONS,
        "push": state.push.kinds().iter().map(|kind| kind.name()).collect::<Vec<_>>(),
        "providers": state.providers.names(),
        "key_copies": state.key_copies.is_some(),
    }))
}
