//! Linking a provider to an account and unlinking it (`docs/federated-sign-in.md` 4.7). Linking takes a fresh
//! sign-in at the new provider, made while signed in here; accounts are never joined by matching addresses.

use axum::{
    Json,
    extract::{Path, State},
    http::StatusCode,
};
use serde_json::{Value, json};
use sid_token::scope;

use super::is_constraint;
use crate::{
    auth::Auth,
    error::{ApiError, ApiResult},
    routes::{
        ApiJson,
        provider::{IdentityProof, verify_identity},
        provider_tokens::{keep, revoke_later},
    },
    state::AppState,
    store::{
        accounts,
        identities::{self, IdentityRow},
        provider_tokens,
    },
    util::{is_id, random_id},
};

/// The most identities one account may have.
const MAX_IDENTITIES: usize = 10;

fn answer(identity: &IdentityRow) -> Value {
    json!({
        "id": identity.id,
        "provider": identity.provider,
        "email": identity.email,
        "created_at": identity.created_at,
    })
}

/// `POST /v1/account/identities`.
pub async fn link(
    State(state): State<AppState>,
    auth: Auth,
    ApiJson(body): ApiJson<IdentityProof>,
) -> ApiResult<(StatusCode, Json<Value>)> {
    auth.require(scope::ACCOUNT)?;
    let identity = verify_identity(&state, &body).await?;
    let now = state.clock.now();
    let row = IdentityRow {
        id: random_id(),
        account_id: auth.account_id.clone(),
        provider: identity.provider.name().to_owned(),
        identity_hash: identity.hash.to_vec(),
        email: identity.email.clone(),
        created_at: now,
    };
    let (status, linked, older) = state
        .db
        .run(move |conn| {
            let tx = conn.transaction()?;
            if let Some(existing) = identities::by_hash(&tx, &row.identity_hash)? {
                if existing.account_id != row.account_id {
                    return Err(ApiError::identity_taken());
                }
                let older = keep(&tx, &identity, &existing.id, &row.account_id, now)?;
                tx.commit()?;
                return Ok((StatusCode::OK, existing, older));
            }
            if identities::list(&tx, &row.account_id)?.len() >= MAX_IDENTITIES {
                return Err(ApiError::bad_request("too many identities"));
            }
            match identities::insert(&tx, &row) {
                Ok(()) => {}
                Err(error) if is_constraint(&error) => return Err(ApiError::identity_taken()),
                Err(error) => return Err(error.into()),
            }
            keep(&tx, &identity, &row.id, &row.account_id, now)?;
            tx.commit()?;
            Ok((StatusCode::CREATED, row, None))
        })
        .await?;
    revoke_later(&state, older.into_iter().collect());
    Ok((status, Json(answer(&linked))))
}

/// `DELETE /v1/account/identities/{id}`. An account keeps at least one way to sign in.
pub async fn unlink(
    State(state): State<AppState>,
    auth: Auth,
    Path(id): Path<String>,
) -> ApiResult<StatusCode> {
    auth.require(scope::ACCOUNT)?;
    if !is_id(&id) {
        return Err(ApiError::not_found());
    }
    let account = auth.account_id.clone();
    let token = state
        .db
        .run(move |conn| {
            let tx = conn.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
            let row = accounts::by_id(&tx, &account)?.ok_or_else(ApiError::unauthorized)?;
            let linked = identities::list(&tx, &account)?;
            if !linked.iter().any(|identity| identity.id == id) {
                return Err(ApiError::not_found());
            }
            if row.password.is_none() && linked.len() == 1 {
                return Err(ApiError::last_sign_in());
            }
            // Its token goes with it (ON DELETE CASCADE): read first, to revoke.
            let token = provider_tokens::of_identity(&tx, &id)?;
            identities::delete(&tx, &account, &id)?;
            tx.commit()?;
            Ok(token)
        })
        .await?;
    revoke_later(&state, token.into_iter().collect());
    Ok(StatusCode::NO_CONTENT)
}
