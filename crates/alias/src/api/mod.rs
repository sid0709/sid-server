//! The HTTP API: aliases, the real address and its confirmation, the operator's tools.
//!
//! Every `/v1` route needs `Authorization: Bearer <access token with scope alias>` from the account
//! service; the account is the token's `sub`. Errors are `{"error":{"code","message"}}`.

mod address;
mod admin;
mod aliases;
mod confirm;

#[cfg(test)]
mod tests;

use std::net::SocketAddr;

use axum::{
    Json, Router,
    extract::{ConnectInfo, DefaultBodyLimit, Path, Query, State},
    http::{HeaderMap, HeaderValue, StatusCode, header},
    response::{Html, IntoResponse, Response},
    routing::{delete, get, post},
};
use lettre::{
    Message,
    message::{Mailbox, header::ContentType},
};
use serde::{Deserialize, Serialize};
use sid_svc::{
    http::{ApiError, Authed},
    ip::client_ip,
    secret::{ct_eq, random_hex},
};
use sid_token::Claims;

use crate::{
    address::{normalize, split, valid_address},
    crypto::sha256,
    outbound::{OutMail, SendError},
    service::AppState,
    store::{AddressInfo, Alias, BlockError, ConfirmOutcome, CreateError, MAX_LABEL, StoreError},
};
use address::{get_address, put_address, resend_address};
use admin::{admin_complaint, admin_disable_account, admin_stats};
use aliases::{
    add_block, create_alias, delete_account, delete_alias, delete_block, get_alias, list_aliases,
    list_blocks, patch_alias,
};
use confirm::{confirm_page, confirm_submit};

pub use address::confirmation_message;

pub fn router(state: AppState) -> Router {
    Router::new()
        .route("/healthz", get(healthz))
        .route("/v1/address", get(get_address).put(put_address))
        .route("/v1/address/resend", post(resend_address))
        .route("/v1/aliases", get(list_aliases).post(create_alias))
        .route(
            "/v1/aliases/{id}",
            get(get_alias).patch(patch_alias).delete(delete_alias),
        )
        .route("/v1/aliases/{id}/blocks", get(list_blocks).post(add_block))
        .route("/v1/aliases/{id}/blocks/{block}", delete(delete_block))
        .route("/v1/account", delete(delete_account))
        .route("/confirm", get(confirm_page).post(confirm_submit))
        .route("/admin/stats", get(admin_stats))
        .route("/admin/complaints", post(admin_complaint))
        .route("/admin/accounts/{id}/disabled", post(admin_disable_account))
        .layer(DefaultBodyLimit::max(16 * 1024))
        .with_state(state)
}

async fn healthz() -> &'static str {
    "ok"
}

fn server_error(error: StoreError) -> ApiError {
    tracing::error!(%error, "a database call failed");
    ApiError::internal()
}

/// The account of a request, after its rate limit.
async fn account(state: &AppState, claims: &Claims) -> Result<String, ApiError> {
    state
        .limits
        .api
        .check(&claims.sub)
        .map_err(|limited| ApiError::too_many(limited.retry_after_secs()))?;
    state
        .store
        .ensure_account(&claims.sub, state.now())
        .await
        .map_err(server_error)?;
    Ok(claims.sub.clone())
}
