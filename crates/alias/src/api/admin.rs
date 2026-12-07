//! The operator's tools, behind the admin token.

use super::aliases::no_such_alias;
use super::*;

// ---- the operator's tools ------------------------------------------------------------------

/// The admin token, from `Authorization: Bearer`.
fn admin(state: &AppState, headers: &HeaderMap) -> Result<(), ApiError> {
    let Some(expected) = &state.config.admin_token else {
        return Err(ApiError::not_found("not_found", "Not found."));
    };
    let given = headers
        .get(header::AUTHORIZATION)
        .and_then(|value| value.to_str().ok())
        .and_then(sid_token::bearer);
    match given {
        Some(given) if ct_eq(given.as_bytes(), expected.as_bytes()) => Ok(()),
        _ => Err(ApiError::unauthorized()),
    }
}

pub(super) async fn admin_stats(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<crate::store::Stats>, ApiError> {
    admin(&state, &headers)?;
    Ok(Json(state.store.stats().await.map_err(server_error)?))
}

#[derive(Deserialize)]
pub(super) struct Complaint {
    /// The alias address the complaint is about (`calm-otter-k7p2xq@alias.example`).
    alias: String,
}

/// A complaint from a feedback loop or a mail provider's notification (Amazon SES sends them as
/// SNS messages: a small relay in front of this endpoint turns them into calls). The alias is
/// switched off after `SID_ALIAS_COMPLAINT_LIMIT` of them.
pub(super) async fn admin_complaint(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(body): Json<Complaint>,
) -> Result<Json<serde_json::Value>, ApiError> {
    admin(&state, &headers)?;
    let address = normalize(&body.alias);
    let local = split(&address)
        .filter(|(_, domain)| domain.eq_ignore_ascii_case(&state.config.domain))
        .map(|(local, _)| local.to_owned())
        .ok_or_else(|| ApiError::bad_request("invalid_alias", "Not an alias of this service."))?;
    match state
        .store
        .record_complaint(&local, state.config.complaint_limit)
        .await
        .map_err(server_error)?
    {
        Some((_, switched_off)) => Ok(Json(serde_json::json!({ "switched_off": switched_off }))),
        None => Err(no_such_alias()),
    }
}

#[derive(Deserialize)]
pub(super) struct Disabled {
    disabled: bool,
}

/// Stops (or resumes) all forwarding for an account, for an abusive one.
pub(super) async fn admin_disable_account(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<String>,
    Json(body): Json<Disabled>,
) -> Result<StatusCode, ApiError> {
    admin(&state, &headers)?;
    if state
        .store
        .set_account_disabled(&id, body.disabled)
        .await
        .map_err(server_error)?
    {
        Ok(StatusCode::NO_CONTENT)
    } else {
        Err(ApiError::not_found(
            "no_such_account",
            "There is no such account.",
        ))
    }
}
