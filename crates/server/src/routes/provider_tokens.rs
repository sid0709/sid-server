//! The tokens a provider gave for an identity (Sign in with Apple's): kept with the identity, revoked when it or its
//! account goes (`docs/federated-sign-in.md` 4.9). Revoking runs in the background: no answer waits for Apple.

use rusqlite::Transaction;

use crate::{
    error::ApiResult,
    oidc::Identity,
    state::AppState,
    store::provider_tokens::{self, ProviderTokenRow},
};

/// Keeps the token a verified identity brought, if any, in place of an older one, which is returned to revoke.
pub fn keep(
    tx: &Transaction<'_>,
    identity: &Identity,
    identity_id: &str,
    account_id: &str,
    now: u64,
) -> ApiResult<Option<ProviderTokenRow>> {
    let Some(token) = identity.token.clone() else {
        return Ok(None);
    };
    provider_tokens::put(
        tx,
        &ProviderTokenRow {
            identity_id: identity_id.to_owned(),
            account_id: account_id.to_owned(),
            provider: identity.provider.name().to_owned(),
            client_id: identity.client_id.clone(),
            token,
            created_at: now,
        },
    )
}

/// Revokes tokens in the background, one after another. Without Sid's Sign in with Apple key nothing can be.
pub fn revoke_later(state: &AppState, tokens: Vec<ProviderTokenRow>) {
    if tokens.is_empty() || !state.providers.apple_tokens.enabled() {
        return;
    }
    let state = state.clone();
    tokio::spawn(async move {
        let now = state.clock.now();
        for row in tokens {
            state
                .providers
                .apple_tokens
                .revoke(&row.client_id, &row.token, now)
                .await;
        }
    });
}
