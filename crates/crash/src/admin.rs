//! The admin side: list, read, download and delete reports, group them, and a small HTML page.
//!
//! Everything under `/admin` needs the admin token: `Authorization: Bearer <token>`, or HTTP
//! Basic with the token as the password (any user name), which is what a browser sends after
//! its own login prompt. Without a configured token the whole area answers 404. Wrong tokens
//! are counted per client and, past a few, answered 429; the right token is never locked out.

use std::{net::SocketAddr, sync::Arc};

use axum::{
    Json, Router,
    extract::{ConnectInfo, Path, Query, Request, State, rejection::QueryRejection},
    http::{
        HeaderMap, HeaderName, HeaderValue, StatusCode,
        header::{
            AUTHORIZATION, CACHE_CONTROL, CONTENT_DISPOSITION, CONTENT_SECURITY_POLICY,
            CONTENT_TYPE, REFERRER_POLICY, WWW_AUTHENTICATE,
        },
    },
    middleware::{self, Next},
    response::{IntoResponse, Response},
    routing::get,
};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use serde::Deserialize;
use serde_json::json;
use sid_svc::{http::ApiError, secret::ct_eq};

use crate::{
    app::AppState,
    page,
    store::{ListFilter, StoreError},
};

const NOSNIFF: HeaderName = HeaderName::from_static("x-content-type-options");

pub fn router(state: Arc<AppState>) -> Router<Arc<AppState>> {
    Router::new()
        .route("/admin", get(overview))
        .route("/admin/", get(overview))
        .route("/admin/reports", get(list))
        .route("/admin/reports/{id}", get(detail).delete(remove))
        .route("/admin/reports/{id}/minidump", get(download))
        .route("/admin/groups", get(groups))
        .route("/admin/stats", get(stats))
        // Only the admin's own routes: the rest of the service must not answer with a login prompt.
        .route_layer(middleware::from_fn_with_state(state, guard))
}

/// Lets the admin token through, and nothing else.
async fn guard(
    State(state): State<Arc<AppState>>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    request: Request,
    next: Next,
) -> Response {
    let Some(token) = state.config.admin_token.as_deref() else {
        return ApiError::not_found("not_found", "Not found.").into_response();
    };
    let allowed = presented_token(request.headers())
        .is_some_and(|presented| ct_eq(presented.as_bytes(), token.as_bytes()));
    if !allowed {
        let client = state.client_key(peer, request.headers());
        if let Err(limited) = state.admin_failures.check(&client) {
            return ApiError::too_many(limited.retry_after_secs()).into_response();
        }
        let mut response = ApiError::unauthorized().into_response();
        response.headers_mut().insert(
            WWW_AUTHENTICATE,
            HeaderValue::from_static("Basic realm=\"sid-crash\", Bearer"),
        );
        return response;
    }
    let mut response = next.run(request).await;
    let headers = response.headers_mut();
    headers.insert(CACHE_CONTROL, HeaderValue::from_static("no-store"));
    headers.insert(NOSNIFF, HeaderValue::from_static("nosniff"));
    response
}

/// The token in `Authorization: Bearer <token>` or in the password of `Authorization: Basic`.
fn presented_token(headers: &HeaderMap) -> Option<String> {
    let value = headers.get(AUTHORIZATION)?.to_str().ok()?.trim();
    let (scheme, rest) = value.split_once(' ')?;
    let rest = rest.trim();
    if scheme.eq_ignore_ascii_case("bearer") {
        return Some(rest.to_owned());
    }
    if scheme.eq_ignore_ascii_case("basic") {
        let decoded = String::from_utf8(STANDARD.decode(rest).ok()?).ok()?;
        return decoded
            .split_once(':')
            .map(|(_, password)| password.to_owned());
    }
    None
}

fn failure(error: StoreError) -> ApiError {
    tracing::error!(%error, "admin request failed");
    ApiError::internal()
}

/// A report id is 16 lowercase hex digits; anything else cannot exist.
fn valid_id(id: &str) -> bool {
    id.len() == 16
        && id
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

#[derive(Debug, Default, Deserialize)]
struct ListParams {
    limit: Option<u32>,
    before: Option<i64>,
    signature: Option<String>,
    product: Option<String>,
    version: Option<String>,
    platform: Option<String>,
}

async fn list(
    State(state): State<Arc<AppState>>,
    params: Result<Query<ListParams>, QueryRejection>,
) -> Result<Json<serde_json::Value>, ApiError> {
    let Query(params) =
        params.map_err(|_| ApiError::bad_request("bad_query", "The query string is not valid."))?;
    let limit = match params.limit {
        None | Some(0) => 50,
        Some(limit) => limit.min(200),
    };
    let reports = state
        .store
        .list(ListFilter {
            limit,
            before: params.before,
            signature: params.signature,
            product: params.product,
            version: params.version,
            platform: params.platform,
        })
        .await
        .map_err(failure)?;
    // A full page may have more behind it: its last `seq` is where to continue.
    let next_before = (reports.len() == usize::try_from(limit).unwrap_or(usize::MAX))
        .then(|| reports.last().map(|report| report.seq))
        .flatten();
    Ok(Json(
        json!({ "reports": reports, "next_before": next_before }),
    ))
}

async fn detail(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
) -> Result<Json<crate::store::ReportDetail>, ApiError> {
    if !valid_id(&id) {
        return Err(no_such_report());
    }
    state
        .store
        .get(&id)
        .await
        .map_err(failure)?
        .map(Json)
        .ok_or_else(no_such_report)
}

async fn download(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
) -> Result<Response, ApiError> {
    if !valid_id(&id) {
        return Err(no_such_report());
    }
    let dump = state
        .store
        .read_dump(&id)
        .await
        .map_err(failure)?
        .ok_or_else(no_such_report)?;
    let disposition = HeaderValue::from_str(&format!("attachment; filename=\"{id}.dmp\""))
        .map_err(|_| ApiError::internal())?;
    Ok((
        [
            (
                CONTENT_TYPE,
                HeaderValue::from_static("application/octet-stream"),
            ),
            (CONTENT_DISPOSITION, disposition),
            (NOSNIFF, HeaderValue::from_static("nosniff")),
        ],
        dump,
    )
        .into_response())
}

async fn remove(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
) -> Result<StatusCode, ApiError> {
    if !valid_id(&id) {
        return Err(no_such_report());
    }
    if state.store.delete(&id).await.map_err(failure)? {
        tracing::info!(report = %id, "crash report deleted by the admin");
        Ok(StatusCode::NO_CONTENT)
    } else {
        Err(no_such_report())
    }
}

fn no_such_report() -> ApiError {
    ApiError::not_found("not_found", "There is no such report.")
}

async fn groups(State(state): State<Arc<AppState>>) -> Result<Json<serde_json::Value>, ApiError> {
    let groups = state.store.groups().await.map_err(failure)?;
    Ok(Json(json!({ "groups": groups })))
}

async fn stats(State(state): State<Arc<AppState>>) -> Result<Json<serde_json::Value>, ApiError> {
    use std::sync::atomic::Ordering::Relaxed;
    let counters = &state.stats;
    Ok(Json(json!({
        "reports": state.store.count().await.map_err(failure)?,
        "stored_bytes": state.store.stored_bytes(),
        "max_storage": state.config.max_storage,
        "max_reports": state.config.max_reports,
        "since_start": {
            "accepted": counters.accepted.load(Relaxed),
            "refused_rate_limit": counters.refused_rate.load(Relaxed),
            "refused_key": counters.refused_key.load(Relaxed),
            "refused_invalid": counters.refused_invalid.load(Relaxed),
            "refused_storage": counters.refused_storage.load(Relaxed),
            "refused_busy": counters.refused_busy.load(Relaxed),
        },
    })))
}

async fn overview(State(state): State<Arc<AppState>>) -> Result<Response, ApiError> {
    let groups = state.store.groups().await.map_err(failure)?;
    let latest = state
        .store
        .list(ListFilter {
            limit: 100,
            ..ListFilter::default()
        })
        .await
        .map_err(failure)?;
    let total = state.store.count().await.map_err(failure)?;
    let html = page::render(total, state.store.stored_bytes(), &groups, &latest);
    Ok((
        [
            (CONTENT_TYPE, HeaderValue::from_static("text/html; charset=utf-8")),
            (
                CONTENT_SECURITY_POLICY,
                HeaderValue::from_static(
                    "default-src 'none'; style-src 'unsafe-inline'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'",
                ),
            ),
            (NOSNIFF, HeaderValue::from_static("nosniff")),
            (REFERRER_POLICY, HeaderValue::from_static("no-referrer")),
        ],
        html,
    )
        .into_response())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn headers(value: &str) -> HeaderMap {
        let mut map = HeaderMap::new();
        map.insert(AUTHORIZATION, HeaderValue::from_str(value).unwrap());
        map
    }

    #[test]
    fn the_token_comes_from_bearer_or_the_basic_password() {
        assert_eq!(
            presented_token(&headers("Bearer abc")).as_deref(),
            Some("abc")
        );
        assert_eq!(
            presented_token(&headers("bearer  abc ")).as_deref(),
            Some("abc")
        );
        let basic = format!("Basic {}", STANDARD.encode("anyone:the-token:with-colon"));
        assert_eq!(
            presented_token(&headers(&basic)).as_deref(),
            Some("the-token:with-colon")
        );
        assert_eq!(
            presented_token(&headers(&format!("Basic {}", STANDARD.encode("no-colon")))),
            None
        );
        assert_eq!(presented_token(&headers("Basic !!!")), None);
        assert_eq!(presented_token(&headers("Digest abc")), None);
        assert_eq!(presented_token(&headers("Bearer")), None);
        assert_eq!(presented_token(&HeaderMap::new()), None);
    }

    #[test]
    fn only_sixteen_lowercase_hex_digits_are_report_ids() {
        assert!(valid_id("0123456789abcdef"));
        assert!(!valid_id("0123456789ABCDEF"));
        assert!(!valid_id("0123456789abcde"));
        assert!(!valid_id("../../etc/passwd"));
        assert!(!valid_id("0123456789abcdeg"));
        assert!(!valid_id(""));
    }
}
