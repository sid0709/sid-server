//! Everything a handler shares.

use std::{ops::Deref, sync::Arc};

use sid_token::{Signer, Verifier};
use tokio::sync::{Semaphore, watch};

use crate::{
    config::Config,
    db::Db,
    error::{ApiError, ApiResult},
    hub::Hub,
    key_copy::KeyCopies,
    limits::{Lockouts, RateLimiter},
    mail::Mailer,
    oidc::Providers,
    push::PushProvider,
    store::accounts::Verifier as PasswordVerifier,
    util::Clock,
};

pub struct Inner {
    pub config: Config,
    pub db: Db,
    pub signer: Signer,
    pub verifier: Verifier,
    pub hub: Arc<Hub>,
    pub limits: RateLimiter,
    pub lockouts: Lockouts,
    pub mailer: Arc<dyn Mailer>,
    pub push: Arc<dyn PushProvider>,
    /// The identity providers that are on, their keys, nonces and sign-up tickets.
    pub providers: Providers,
    /// Seals the key copies of accounts without end-to-end encryption; none when they are off.
    pub key_copies: Option<KeyCopies>,
    /// Caps how many password hashes run at once (each takes 19 MiB).
    pub hashing: Semaphore,
    /// What an unknown email is checked against, so that the time taken does not tell.
    pub dummy: PasswordVerifier,
    pub clock: Clock,
    pub shutdown: watch::Sender<bool>,
}

#[derive(Clone)]
pub struct AppState(pub Arc<Inner>);

impl Deref for AppState {
    type Target = Inner;

    fn deref(&self) -> &Inner {
        &self.0
    }
}

impl AppState {
    /// A receiver that wakes when the service is asked to stop (not before: the current value counts as seen).
    pub fn stop_signal(&self) -> watch::Receiver<bool> {
        let mut receiver = self.shutdown.subscribe();
        let _ = receiver.borrow_and_update();
        receiver
    }

    /// Counts a hit against `key`; a refusal says when to try again.
    pub fn rate(&self, key: &str, max: usize, window_secs: u64) -> ApiResult<()> {
        self.limits
            .check(key, max, window_secs, self.clock.now_millis())
            .map_err(ApiError::rate_limited)
    }
}
