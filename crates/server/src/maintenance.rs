//! Housekeeping: old tombstones, expired inbox messages, spent tokens, forgotten limits.

use std::time::Duration;

use crate::{
    error::ApiResult,
    hub::Event,
    state::AppState,
    store::{accounts, deletions, inbox, joins, provider_tokens, records, tokens},
};

/// What one pass removed.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Removed {
    pub tombstones: usize,
    pub messages: usize,
    pub refresh_tokens: usize,
    pub action_tokens: usize,
    pub join_requests: usize,
    /// Accounts deleted because their 72 hours ran out (`docs/federated-sign-in.md` 4.6).
    pub accounts_deleted: usize,
}

/// One pass.
pub async fn run_once(state: &AppState) -> ApiResult<Removed> {
    let now = state.clock.now();
    let cutoff = now.saturating_sub(state.config.tombstone_days * 86_400);
    let (removed, gone, revoke) = state
        .db
        .run(move |conn| {
            deletions::prune(conn, now)?;
            let due = deletions::due(conn, now)?;
            let tx = conn.transaction()?;
            let mut revoke = Vec::new();
            for account in &due {
                revoke.extend(provider_tokens::of_account(&tx, account)?);
                accounts::delete(&tx, account)?;
            }
            tx.commit()?;
            let removed = Removed {
                tombstones: records::prune_tombstones(conn, cutoff)?,
                messages: inbox::prune(conn, now)?,
                refresh_tokens: tokens::prune_refresh(conn, now)?,
                action_tokens: tokens::prune_actions(conn, now)?,
                join_requests: joins::prune(conn, now)?,
                accounts_deleted: due.len(),
            };
            Ok((removed, due, revoke))
        })
        .await?;
    crate::routes::provider_tokens::revoke_later(state, revoke);
    for account in gone {
        state.hub.publish(&account, Event::AccountDeleted);
    }
    state.limits.purge(state.clock.now_millis(), 3600);
    state.lockouts.purge(now);
    state.providers.purge(now);
    Ok(removed)
}

/// Runs a pass every ten minutes until the service stops.
pub async fn run(state: AppState) {
    let mut stop = state.stop_signal();
    let mut ticker = tokio::time::interval(Duration::from_secs(600));
    loop {
        tokio::select! {
            _ = ticker.tick() => {
                match run_once(&state).await {
                    Ok(removed) if removed != Removed::default() => {
                        tracing::info!(
                            tombstones = removed.tombstones,
                            messages = removed.messages,
                            refresh_tokens = removed.refresh_tokens,
                            "maintenance removed old rows"
                        );
                    }
                    Ok(_) => {}
                    Err(error) => tracing::warn!(%error, "maintenance failed"),
                }
            }
            _ = stop.changed() => return,
        }
    }
}
