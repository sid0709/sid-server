//! Signing in with an identity provider (`docs/federated-sign-in.md` 4.1): the client takes a nonce from here, gets an
//! ID token for it from the provider, and brings both back. A device that is new to the account is signed in without
//! the account key; an identity that has no account gets a sign-up ticket instead.

use axum::{Json, extract::State};
use serde::Deserialize;
use serde_json::{Value, json};

use super::{
    ApiJson,
    accounts::DeviceBody,
    provider_tokens,
    sessions::{Entered, enter_device},
};
use crate::{
    auth::{ClientAddr, SessionJson, allowed_scopes, issue_session},
    error::{ApiError, ApiResult},
    oidc::{Identity, ProviderKind, TICKET_SECONDS},
    state::AppState,
    store::{
        accounts::{self, AccountRow},
        identities, key_copies,
    },
    util::{encode, random_id},
};

/// A sign-in at a provider, for a nonce this server gave: what sign-in, linking, deletion and starting over bring.
#[derive(Deserialize)]
pub struct IdentityProof {
    pub provider: String,
    pub id_token: String,
    pub nonce: String,
    /// Sign in with Apple's authorization code, which the server trades for the refresh token it must revoke when the
    /// account goes (`docs/federated-sign-in.md` 4.9). Other providers send none.
    #[serde(default)]
    pub code: Option<String>,
}

/// The identity an ID token names, once its signature, its claims and its nonce have passed.
pub async fn verify_identity(state: &AppState, proof: &IdentityProof) -> ApiResult<Identity> {
    let now = state.clock.now();
    let mut identity = state
        .providers
        .verify(&proof.provider, &proof.id_token, &proof.nonce, now)
        .await?;
    if identity.provider == ProviderKind::Apple
        && let Some(code) = proof
            .code
            .as_deref()
            .filter(|code| !code.is_empty() && code.len() <= 1024)
    {
        identity.token = state
            .providers
            .apple_tokens
            .exchange(&identity.client_id, code, now)
            .await;
    }
    Ok(identity)
}

/// Whether the identity of `proof` is one of the account's: the check before deleting it or starting over. A token the
/// sign-in brought (Apple's) is kept with the identity, so that it is revoked with the rest.
pub async fn identity_of_account(
    state: &AppState,
    account: &str,
    proof: &IdentityProof,
) -> ApiResult<()> {
    let identity = verify_identity(state, proof).await?;
    let account = account.to_owned();
    let now = state.clock.now();
    let older = state
        .db
        .run(move |conn| {
            let tx = conn.transaction()?;
            let row = identities::by_hash(&tx, &identity.hash)?
                .filter(|row| row.account_id == account)
                .ok_or_else(ApiError::invalid_identity)?;
            let older = provider_tokens::keep(&tx, &identity, &row.id, &account, now)?;
            tx.commit()?;
            Ok(older)
        })
        .await?;
    provider_tokens::revoke_later(state, older.into_iter().collect());
    Ok(())
}

/// `POST /v1/auth/nonce`.
pub async fn nonce(
    State(state): State<AppState>,
    ClientAddr(address): ClientAddr,
) -> ApiResult<Json<Value>> {
    if !state.providers.any() {
        return Err(ApiError::not_found());
    }
    state.rate(&format!("nonce:{address}"), 20, 60)?;
    let (nonce, expires_at) = state.providers.nonces.issue(state.clock.now());
    Ok(Json(json!({ "nonce": nonce, "expires_at": expires_at })))
}

#[derive(Deserialize)]
pub struct ProviderSignInBody {
    #[serde(flatten)]
    identity: IdentityProof,
    device: DeviceBody,
}

/// `POST /v1/auth/provider`.
pub async fn sign_in(
    State(state): State<AppState>,
    ClientAddr(address): ClientAddr,
    ApiJson(body): ApiJson<ProviderSignInBody>,
) -> ApiResult<Json<Value>> {
    state.rate(&format!("provider:{address}"), 10, 60)?;
    let device = body.device.parse()?;
    let identity = verify_identity(&state, &body.identity).await?;
    state.rate(
        &format!("provider-identity:{}", encode(identity.hash)),
        10,
        60,
    )?;
    let now = state.clock.now();
    let hash = identity.hash.to_vec();
    let linked = state
        .db
        .run(move |conn| identities::by_hash(conn, &hash))
        .await?;
    let Some(linked) = linked else {
        let email = identity.email.clone();
        let ticket = state.providers.tickets.issue(identity, now);
        return Ok(Json(json!({
            "status": "none",
            "signup": ticket,
            "email": email,
            "expires_at": now + TICKET_SECONDS,
        })));
    };
    let family = random_id();
    let shared = state.clone();
    let (account, entered, session, older, copy) = state
        .db
        .run(move |conn| {
            let tx = conn.transaction()?;
            let account =
                accounts::by_id(&tx, &linked.account_id)?.ok_or_else(ApiError::invalid_identity)?;
            if linked.email != identity.email {
                identities::set_email(&tx, &linked.id, identity.email.as_deref())?;
            }
            let older = provider_tokens::keep(&tx, &identity, &linked.id, &account.id, now)?;
            let entered = enter_device(&tx, &shared, &account.id, device, false, now)?;
            let scopes = allowed_scopes(&entered.row);
            let session = issue_session(
                &tx,
                &shared,
                &account.id,
                &entered.row.id,
                &family,
                &scopes,
                now,
            )?;
            let copy = shared.key_copies.is_some() && key_copies::get(&tx, &account.id)?.is_some();
            tx.commit()?;
            Ok((account, entered, session, older, copy))
        })
        .await?;
    provider_tokens::revoke_later(&state, older.into_iter().collect());
    Ok(Json(signed_in(&account, &entered, &session, copy)))
}

/// What a device signed in through a provider learns: whether it holds the key, and which ways to it the account has.
pub fn signed_in(
    account: &AccountRow,
    entered: &Entered,
    session: &SessionJson,
    key_copy: bool,
) -> Value {
    json!({
        "status": "account",
        "account_id": account.id,
        "device_id": entered.row.id,
        "email": account.email,
        "enrolled": entered.row.enrolled,
        "new_device": entered.new_device,
        "keys": account.has_keys(),
        "password": account.password.is_some(),
        "recovery": account.recovery.is_some(),
        "ak_check": account.ak_check.as_ref().map(encode),
        // The device may take the kept copy of the account key, and needs no other device.
        "key_copy": key_copy,
        "session": session,
    })
}
