//! The operator's HTTP side: `GET /healthz`, `GET /metrics` and the public `POST /abuse`.

use std::{io::Write as _, net::SocketAddr, path::PathBuf, sync::Arc, time::Duration};

use axum::{
    Json, Router,
    body::Bytes,
    extract::{ConnectInfo, DefaultBodyLimit, State},
    http::{HeaderMap, StatusCode, header},
    response::{IntoResponse, Response},
    routing::{get, post},
};
use serde::Deserialize;
use sid_svc::{
    http::ApiError,
    ip::{AddressKeys, client_ip},
    ratelimit::RateLimiter,
    secret::ct_eq,
    time::unix_now,
};

use crate::metrics::Metrics;

/// The largest abuse report accepted, in bytes.
pub const MAX_REPORT_BYTES: usize = 8 * 1024;
/// The abuse log stops growing here: a flood of reports must not fill the disk.
const MAX_LOG_BYTES: u64 = 16 * 1024 * 1024;
/// Reports one address may send in an hour.
const REPORTS_PER_ADDRESS_PER_HOUR: u32 = 5;
/// Reports all addresses together may send in an hour.
const REPORTS_PER_HOUR: u32 = 100;

pub struct OpsState {
    pub metrics: Arc<Metrics>,
    pub metrics_token: Option<String>,
    pub trust_hops: usize,
    pub keys: AddressKeys,
    pub per_address: RateLimiter<u64>,
    pub global: RateLimiter<()>,
    pub log_path: PathBuf,
    pub log_lock: tokio::sync::Mutex<()>,
}

impl OpsState {
    pub fn new(
        metrics: Arc<Metrics>,
        metrics_token: Option<String>,
        trust_hops: usize,
        log_path: PathBuf,
    ) -> Self {
        let hour = Duration::from_secs(3600);
        Self {
            metrics,
            metrics_token,
            trust_hops,
            keys: AddressKeys::new(),
            per_address: RateLimiter::new(REPORTS_PER_ADDRESS_PER_HOUR, hour),
            global: RateLimiter::new(REPORTS_PER_HOUR, hour),
            log_path,
            log_lock: tokio::sync::Mutex::new(()),
        }
    }
}

pub fn router(state: Arc<OpsState>) -> Router {
    Router::new()
        .route("/healthz", get(healthz))
        .route("/metrics", get(metrics))
        .route(
            "/abuse",
            post(abuse).layer(DefaultBodyLimit::max(MAX_REPORT_BYTES)),
        )
        .with_state(state)
}

async fn healthz() -> &'static str {
    "ok\n"
}

/// Every `X-Forwarded-For` line, joined in order as one list. A proxy may add its own entry as a
/// separate line (HAProxy does) or to the client's (Caddy does); the last entry is the proxy's
/// either way, and everything before it is whatever the client claimed.
fn forwarded_for(headers: &HeaderMap) -> Option<String> {
    let lines: Vec<&str> = headers
        .get_all("x-forwarded-for")
        .iter()
        .filter_map(|value| value.to_str().ok())
        .collect();
    (!lines.is_empty()).then(|| lines.join(", "))
}

/// Whether the request came through a reverse proxy: one of the headers proxies add is there.
fn came_through_a_proxy(headers: &HeaderMap) -> bool {
    ["x-forwarded-for", "forwarded", "via", "x-real-ip"]
        .iter()
        .any(|name| headers.contains_key(*name))
}

async fn metrics(
    State(state): State<Arc<OpsState>>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
) -> Result<Response, ApiError> {
    let allowed = match &state.metrics_token {
        // With a token, the token decides (from anywhere).
        Some(token) => headers
            .get(header::AUTHORIZATION)
            .and_then(|value| value.to_str().ok())
            .and_then(sid_token::bearer)
            .is_some_and(|given| ct_eq(given.as_bytes(), token.as_bytes())),
        // Without one, only the operator on the machine itself: a loopback peer that came through
        // no reverse proxy. A proxy in front of this port (which is how /abuse is published)
        // connects from the loopback too, so the headers it adds say that the real client is
        // somebody else.
        None => peer.ip().to_canonical().is_loopback() && !came_through_a_proxy(&headers),
    };
    if !allowed {
        return Err(if state.metrics_token.is_some() {
            ApiError::unauthorized()
        } else {
            ApiError::forbidden(
                "local_only",
                "Metrics are served to the local machine only.",
            )
        });
    }
    Ok((
        [(
            header::CONTENT_TYPE,
            "text/plain; version=0.0.4; charset=utf-8",
        )],
        state.metrics.render(),
    )
        .into_response())
}

#[derive(Deserialize)]
struct Report {
    #[serde(default)]
    contact: String,
    message: String,
    #[serde(default)]
    when: String,
    #[serde(default)]
    destination: String,
}

fn too_long(text: &str, limit: usize) -> bool {
    text.chars().count() > limit
}

async fn abuse(
    State(state): State<Arc<OpsState>>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    body: Bytes,
) -> Result<(StatusCode, Json<serde_json::Value>), ApiError> {
    let forwarded = forwarded_for(&headers);
    let address = client_ip(peer.ip(), forwarded.as_deref(), state.trust_hops);
    // The limiter holds a keyed hash of the address, not the address, and forgets it after the
    // window.
    state
        .per_address
        .check(&state.keys.key(address))
        .map_err(|limited| ApiError::too_many(limited.retry_after_secs()))?;
    state
        .global
        .check(&())
        .map_err(|limited| ApiError::too_many(limited.retry_after_secs()))?;
    let report: Report = serde_json::from_slice(&body).map_err(|_| {
        ApiError::bad_request(
            "invalid_json",
            "The report is not the JSON that is expected.",
        )
    })?;
    if report.message.trim().is_empty()
        || too_long(&report.message, 4000)
        || too_long(&report.contact, 200)
        || too_long(&report.when, 100)
        || too_long(&report.destination, 255)
    {
        return Err(ApiError::bad_request(
            "invalid_report",
            "A message is required; message (4000), contact (200), when (100) and destination (255) have length limits.",
        ));
    }
    let line = serde_json::to_string(&serde_json::json!({
        "received": unix_now(),
        "contact": report.contact,
        "message": report.message,
        "when": report.when,
        "destination": report.destination,
    }))
    .map_err(|_| ApiError::internal())?
        + "\n";
    append(&state, line).await?;
    state.metrics.abuse_report();
    Ok((
        StatusCode::ACCEPTED,
        Json(serde_json::json!({ "status": "received" })),
    ))
}

/// Adds one line to the abuse log.
async fn append(state: &OpsState, line: String) -> Result<(), ApiError> {
    let _one_at_a_time = state.log_lock.lock().await;
    let path = state.log_path.clone();
    let result = tokio::task::spawn_blocking(move || -> std::io::Result<bool> {
        if let Some(parent) = path
            .parent()
            .filter(|parent| !parent.as_os_str().is_empty())
        {
            std::fs::create_dir_all(parent)?;
        }
        let size = std::fs::metadata(&path).map_or(0, |meta| meta.len());
        if size + line.len() as u64 > MAX_LOG_BYTES {
            return Ok(false);
        }
        let mut options = std::fs::OpenOptions::new();
        options.create(true).append(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        options.open(&path)?.write_all(line.as_bytes())?;
        Ok(true)
    })
    .await;
    match result {
        Ok(Ok(true)) => Ok(()),
        Ok(Ok(false)) => Err(ApiError::new(
            StatusCode::SERVICE_UNAVAILABLE,
            "log_full",
            "The report inbox is full; please write to the operator instead.",
        )),
        _ => {
            tracing::warn!("an abuse report could not be written");
            Err(ApiError::internal())
        }
    }
}
