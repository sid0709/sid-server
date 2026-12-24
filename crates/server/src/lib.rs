//! The Sid account service: sign-up and sign-in, end-to-end encrypted sync and send-tab.
//!
//! `docs/protocol.md` is the contract with the client library (`crates/account` in the Sid repository);
//! `docs/security.md` says what the design protects. The binary is `sid-server`; this library holds everything
//! else so that tests and the interop suite can start the real service in-process.

pub mod auth;
pub mod config;
pub mod db;
pub mod error;
pub mod hub;
pub mod key_copy;
pub mod limits;
pub mod mail;
pub mod maintenance;
pub mod oidc;
pub mod push;
pub mod routes;
pub mod state;
pub mod store;
pub mod util;
pub mod validate;

use std::{net::SocketAddr, sync::Arc};

use sid_token::{Signer, Verifier};
use tokio::{net::TcpListener, sync::watch, task::JoinHandle};

pub use config::Config;
pub use rusqlite;
pub use state::AppState;

use crate::{
    limits::{Lockouts, RateLimiter},
    mail::Mailer,
    push::PushProvider,
    state::Inner,
};

#[derive(Debug, thiserror::Error)]
pub enum StartupError {
    #[error("database: {0}")]
    Database(#[from] rusqlite::Error),
    #[error("{0}")]
    Mail(#[from] mail::MailError),
    #[error("token key: {0}")]
    Token(#[from] sid_token::TokenError),
    #[error("{0}")]
    Io(#[from] std::io::Error),
    #[error("{0}")]
    Providers(#[from] oidc::KeyError),
}

/// The state of a service built from `config`.
pub fn build_state(config: Config) -> Result<AppState, StartupError> {
    let mailer = mail::from_config(&config)?;
    let push = push::from_config(&config.push);
    build_state_with(config, mailer, push)
}

/// The same with the mailer and the push provider given (tests).
pub fn build_state_with(
    config: Config,
    mailer: Arc<dyn Mailer>,
    push: Arc<dyn PushProvider>,
) -> Result<AppState, StartupError> {
    let db = db::Db::open(&config.database)?;
    let signer = Signer::from_seed(*config.token_seed);
    let verifier = Verifier::from_public_key(signer.public_key())?;
    let hashing = tokio::sync::Semaphore::new(config.hash_concurrency);
    let (shutdown, _) = watch::channel(false);
    let providers = oidc::Providers::from_config(&config.oidc)?;
    let key_copies = config
        .key_copies
        .then(|| key_copy::KeyCopies::from_seed(&config.token_seed));
    Ok(AppState(Arc::new(Inner {
        db,
        signer,
        verifier,
        hub: Arc::new(hub::Hub::default()),
        limits: RateLimiter::default(),
        lockouts: Lockouts::default(),
        mailer,
        push,
        providers,
        key_copies,
        hashing,
        dummy: auth::dummy_verifier(),
        clock: util::Clock::default(),
        shutdown,
        config,
    })))
}

/// The router of a service.
pub fn app(state: AppState) -> axum::Router {
    routes::router(state)
}

/// Serves until the process is asked to stop (Ctrl-C or SIGTERM), then lets open streams finish.
pub async fn serve(state: AppState, listener: TcpListener) -> std::io::Result<()> {
    let stopping = state.clone();
    let service = app(state).into_make_service_with_connect_info::<SocketAddr>();
    axum::serve(listener, service)
        .with_graceful_shutdown(async move {
            wait_for_stop_signal().await;
            let _ = stopping.shutdown.send(true);
        })
        .await
}

async fn wait_for_stop_signal() {
    let ctrl_c = async {
        let _ = tokio::signal::ctrl_c().await;
    };
    #[cfg(unix)]
    {
        let mut terminate =
            tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
                .expect("a SIGTERM handler can be installed");
        tokio::select! {
            () = ctrl_c => {}
            _ = terminate.recv() => {}
        }
    }
    #[cfg(not(unix))]
    ctrl_c.await;
}

/// A service running in this process on an ephemeral port: for tests and the interop suite.
pub struct RunningServer {
    pub base_url: String,
    pub state: AppState,
    task: JoinHandle<()>,
}

impl RunningServer {
    /// Starts `state` on `127.0.0.1` with a free port.
    pub async fn start(state: AppState) -> std::io::Result<Self> {
        let listener = TcpListener::bind("127.0.0.1:0").await?;
        let address = listener.local_addr()?;
        let service = app(state.clone()).into_make_service_with_connect_info::<SocketAddr>();
        let mut stop = state.stop_signal();
        let task = tokio::spawn(async move {
            let _ = axum::serve(listener, service)
                .with_graceful_shutdown(async move {
                    let _ = stop.changed().await;
                })
                .await;
        });
        Ok(Self {
            base_url: format!("http://{address}"),
            state,
            task,
        })
    }

    /// Stops the service and waits for it.
    pub async fn stop(self) {
        let _ = self.state.shutdown.send(true);
        let _ = self.task.await;
    }
}
