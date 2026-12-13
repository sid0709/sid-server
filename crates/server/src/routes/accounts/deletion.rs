//! Deleting an account from a device that does not hold its key, proved by a sign-in at a provider alone: the one thing
//! a stolen Google account could otherwise do at once (`docs/federated-sign-in.md` 4.6). The request waits for an
//! enrolled app device to confirm when one was seen in the last 30 days, and lapses after seven days unconfirmed;
//! without such a device the account goes after 72 hours. Any device of the account can cancel meanwhile.

use axum::{Json, extract::State, http::StatusCode};
use serde_json::{Value, json};
use sid_token::scope;

use crate::{
    auth::Auth,
    error::{ApiError, ApiResult},
    hub::Event,
    push::{PushKind, PushTarget, Wake},
    routes::provider_tokens::revoke_later,
    state::AppState,
    store::{
        accounts,
        deletions::{self, CONFIRM_SECONDS, DeletionRow, GRACE_SECONDS},
        devices, provider_tokens,
    },
};

/// How recently an enrolled device must have been seen to be asked.
const ACTIVE_SECONDS: u64 = 30 * 86_400;

pub fn deletion_json(row: &DeletionRow) -> Value {
    json!({
        "status": row.status(),
        "requested_at": row.requested_at,
        "due_at": row.due_at,
        "expires_at": row.expires_at,
    })
}

/// Records the request (or answers the one in force) and tells the devices that can confirm it.
pub(super) async fn request(state: &AppState, auth: &Auth) -> ApiResult<DeletionRow> {
    let now = state.clock.now();
    let (account, by) = (auth.account_id.clone(), auth.device_id.clone());
    let (row, fresh, wake) = state
        .db
        .run(move |conn| {
            if let Some(existing) = deletions::get(conn, &account, now)? {
                return Ok((existing, false, Vec::new()));
            }
            let active: Vec<devices::DeviceRow> = devices::list(conn, &account)?
                .into_iter()
                .filter(|device| {
                    device.enrolled
                        && device.platform != "web"
                        && device.last_seen_at + ACTIVE_SECONDS >= now
                })
                .collect();
            let row = if active.is_empty() {
                DeletionRow {
                    account_id: account.clone(),
                    requested_by: by,
                    requested_at: now,
                    due_at: Some(now + GRACE_SECONDS),
                    expires_at: now + GRACE_SECONDS + 86_400,
                }
            } else {
                DeletionRow {
                    account_id: account.clone(),
                    requested_by: by,
                    requested_at: now,
                    due_at: None,
                    expires_at: now + CONFIRM_SECONDS,
                }
            };
            let tx = conn.transaction()?;
            deletions::insert(&tx, &row)?;
            tx.commit()?;
            let wake: Vec<(String, PushTarget)> = active
                .into_iter()
                .filter_map(|device| {
                    let kind = PushKind::from_name(device.push_provider.as_deref()?)?;
                    Some((
                        device.id,
                        PushTarget {
                            kind,
                            token: device.push_token?,
                        },
                    ))
                })
                .collect();
            Ok((row, true, wake))
        })
        .await?;
    if fresh {
        state.hub.publish(&auth.account_id, Event::Deletion);
        for (device, target) in wake {
            if !state.hub.is_online(&auth.account_id, &device) {
                state.push.wake(&target, Wake::Deletion);
            }
        }
    }
    Ok(row)
}

/// `GET /v1/account/deletion`.
pub async fn status(State(state): State<AppState>, auth: Auth) -> ApiResult<Json<Value>> {
    auth.require(scope::ACCOUNT)?;
    let (account, now) = (auth.account_id.clone(), state.clock.now());
    let row = state
        .db
        .run(move |conn| deletions::get(conn, &account, now))
        .await?;
    Ok(Json(row.as_ref().map_or_else(
        || json!({ "status": "none" }),
        deletion_json,
    )))
}

/// `POST /v1/account/deletion/confirm`: an enrolled app device says yes; the account goes now.
pub async fn confirm(State(state): State<AppState>, auth: Auth) -> ApiResult<StatusCode> {
    auth.require(scope::SYNC)?;
    let (account, now) = (auth.account_id.clone(), state.clock.now());
    let tokens = state
        .db
        .run(move |conn| {
            if deletions::get(conn, &account, now)?.is_none() {
                return Err(ApiError::not_found());
            }
            let tx = conn.transaction()?;
            let tokens = provider_tokens::of_account(&tx, &account)?;
            accounts::delete(&tx, &account)?;
            tx.commit()?;
            Ok(tokens)
        })
        .await?;
    revoke_later(&state, tokens);
    state.hub.publish(&auth.account_id, Event::AccountDeleted);
    Ok(StatusCode::NO_CONTENT)
}

/// `POST /v1/account/deletion/cancel`: any device of the account keeps it.
pub async fn cancel(State(state): State<AppState>, auth: Auth) -> ApiResult<StatusCode> {
    auth.require(scope::ACCOUNT)?;
    let account = auth.account_id.clone();
    let cancelled = state
        .db
        .run(move |conn| {
            let tx = conn.transaction()?;
            let cancelled = deletions::cancel(&tx, &account)?;
            tx.commit()?;
            Ok(cancelled)
        })
        .await?;
    if !cancelled {
        return Err(ApiError::not_found());
    }
    state.hub.publish(&auth.account_id, Event::Deletion);
    Ok(StatusCode::NO_CONTENT)
}
