//! Housekeeping: old tombstones, expired inbox messages, spent tokens, forgotten limits.

use std::time::Duration;

use crate::{
    error::ApiResult,
    state::AppState,
    store::{inbox, joins, records, tokens},
};

/// What one pass removed.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Removed {
    pub tombstones: usize,
    pub messages: usize,
    pub refresh_tokens: usize,
    pub action_tokens: usize,
    pub join_requests: usize,
}

/// One pass.
pub async fn run_once(state: &AppState) -> ApiResult<Removed> {
    let now = state.clock.now();
    let cutoff = now.saturating_sub(state.config.tombstone_days * 86_400);
    let removed = state
        .db
        .run(move |conn| {
            Ok(Removed {
                tombstones: records::prune_tombstones(conn, cutoff)?,
                messages: inbox::prune(conn, now)?,
                refresh_tokens: tokens::prune_refresh(conn, now)?,
                action_tokens: tokens::prune_actions(conn, now)?,
                join_requests: joins::prune(conn, now)?,
            })
        })
        .await?;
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
