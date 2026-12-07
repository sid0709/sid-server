//! The router, the run loop of the service and the background upkeep.

use super::{submit::submit, *};

pub fn router(state: Arc<AppState>) -> Router {
    Router::new()
        .route("/", post(submit))
        .route("/submit", post(submit))
        .route("/submit/", post(submit))
        .route("/healthz", get(|| async { "ok" }))
        .merge(admin::router(Arc::clone(&state)))
        .with_state(state)
}

/// Runs the service on `listener` until `shutdown` fires.
pub async fn run(
    config: Config,
    listener: TcpListener,
    shutdown: Shutdown,
) -> Result<(), RunError> {
    let state = AppState::new(config)?;
    tracing::info!(
        keys = state.config.ingest_keys.len(),
        admin = state.config.admin_token.is_some(),
        stackwalk = state.config.stackwalk.is_some(),
        "crash-report service starting"
    );
    let upkeep = tokio::spawn(upkeep(Arc::clone(&state), shutdown.clone()));
    let grace = state.config.shutdown_grace;
    let served = {
        let serving = sid_svc::http::serve(listener, router(state), shutdown.clone());
        tokio::pin!(serving);
        tokio::select! {
            result = &mut serving => result,
            // A stop was asked for and some upload is still going: wait a while, then leave.
            () = async {
                shutdown.wait().await;
                tokio::time::sleep(grace).await;
            } => {
                tracing::warn!("uploads still running at the end of the grace period were dropped");
                Ok(())
            }
        }
    };
    shutdown.trigger();
    let _ = upkeep.await;
    served.map_err(RunError::Serve)
}

/// Retention at the start and every hour; the limiters' tables swept every ten minutes.
async fn upkeep(state: Arc<AppState>, shutdown: Shutdown) {
    let mut last_retention: Option<tokio::time::Instant> = None;
    loop {
        if last_retention.is_none_or(|at| at.elapsed() >= RETENTION_EVERY) {
            last_retention = Some(tokio::time::Instant::now());
            match state
                .store
                .sweep(
                    state.config.retention,
                    i64::try_from(unix_now()).unwrap_or(i64::MAX),
                )
                .await
            {
                Ok(swept) => tracing::info!(
                    reports = swept.reports_removed,
                    files = swept.files_removed,
                    orphans = swept.orphans_removed,
                    temp = swept.temp_removed,
                    freed = swept.bytes_freed,
                    stored = state.store.stored_bytes(),
                    accepted = state.stats.accepted.load(Ordering::Relaxed),
                    refused_storage = state.stats.refused_storage.load(Ordering::Relaxed),
                    "retention sweep"
                ),
                Err(error) => tracing::warn!(%error, "retention sweep failed"),
            }
        }
        state.per_ip.sweep();
        state.global.sweep();
        state.admin_failures.sweep();
        tokio::select! {
            () = tokio::time::sleep(UPKEEP_EVERY) => {}
            () = shutdown.wait() => return,
        }
    }
}
