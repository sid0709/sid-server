//! Sid's email-alias service.
//!
//! An alias is an address at the service's own domain (`calm-otter-k7p2xq@alias.example`) that
//! forwards to a person's real address, so that a site gets an address that can be switched off
//! and says nothing about the person. The HTTP API (`api`) manages aliases; the SMTP server
//! (`smtp`) receives the mail and `service` decides what happens to it. See `docs/alias.md`.

pub mod address;
pub mod api;
pub mod config;
pub mod crypto;
pub mod message;
pub mod names;
pub mod outbound;
pub mod service;
pub mod smtp;
pub mod store;
pub mod tls;
pub mod tracking;

use std::{sync::Arc, time::Duration};

use sid_svc::{
    db::{Db, Options},
    shutdown::Shutdown,
};
use tokio::net::TcpListener;

pub use config::Config;
pub use service::AppState;

/// Opens the database and puts the service together.
pub fn build_state(
    config: Config,
    outbound: Arc<dyn outbound::Outbound>,
) -> Result<AppState, String> {
    let db = Db::open(
        &config.data_dir.join("alias.db"),
        Options::default(),
        store::MIGRATIONS,
    )
    .map_err(|error| format!("cannot open the database: {error}"))?;
    let vault = Arc::new(crypto::Vault::new(&config.master_key));
    let store = store::Store::new(db, vault, &config.domain);
    Ok(AppState::new(config, store, outbound))
}

/// Runs the HTTP API on `http` and the SMTP server on `smtp` until `shutdown`.
pub async fn serve(
    state: AppState,
    http: TcpListener,
    smtp: TcpListener,
    shutdown: Shutdown,
) -> Result<(), String> {
    let config = &state.config;
    let tls = match (&config.tls_cert, &config.tls_key) {
        (Some(cert), Some(key)) => {
            let acceptor = tls::build_acceptor(cert, key)?;
            let tls_state = Arc::new(tls::TlsState::new(acceptor));
            tokio::spawn(tls::watch(
                Arc::clone(&tls_state),
                cert.clone(),
                key.clone(),
                Duration::from_secs(300),
                shutdown.clone(),
            ));
            Some(tls_state)
        }
        _ => None,
    };
    let smtp_config = Arc::new(smtp::ServerConfig {
        hostname: config.hostname.clone(),
        max_size: config.max_message,
        max_connections: config.max_connections,
        idle_timeout: config.idle_timeout,
        data_timeout: config.data_timeout,
        tls,
        max_errors: 10,
        data_slots: 16,
    });
    tokio::spawn(maintenance(state.clone(), shutdown.clone()));
    let smtp_task = tokio::spawn(smtp::serve(
        smtp,
        Arc::new(state.clone()),
        smtp_config,
        shutdown.clone(),
    ));
    let result = sid_svc::http::serve(http, api::router(state), shutdown.clone()).await;
    shutdown.trigger();
    let _ = smtp_task.await;
    result.map_err(|error| format!("the HTTP server stopped: {error}"))
}

/// Housekeeping: the block list is read again when its file changes, idle rate-limit entries and
/// stale confirmations and correspondents are forgotten.
async fn maintenance(state: AppState, shutdown: Shutdown) {
    let mut ticks = 0u64;
    loop {
        tokio::select! {
            () = shutdown.wait() => return,
            () = tokio::time::sleep(Duration::from_secs(30)) => {}
        }
        ticks += 1;
        state.blocklist.reload_if_changed();
        if ticks.is_multiple_of(10) {
            state.limits.sweep();
        }
        if ticks.is_multiple_of(120) {
            match state.store.purge(state.now()).await {
                Ok((confirmations, contacts)) if confirmations + contacts > 0 => {
                    tracing::info!(confirmations, contacts, "old records were forgotten");
                }
                Ok(_) => {}
                Err(error) => tracing::warn!(%error, "the housekeeping failed"),
            }
        }
    }
}
