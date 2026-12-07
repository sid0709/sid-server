//! What the service does with what the SMTP server receives, and the state the HTTP API shares.
//!
//! A message for an alias is checked at `RCPT` time (so a sender who is not welcome is told
//! right away, by their own server's bounce), and delivered before the `DATA` answer (so the
//! answer is the truth and no message is kept anywhere). Replies and bounces use addresses at the
//! same domain: `reply+<token>` and `bounce+<alias>.<day>.<code>`.

mod blocklist;
mod deliver;
mod limits;
mod recipient;
mod reports;

#[cfg(test)]
mod tests;

pub use limits::Limits;
pub use reports::find_complaint;

#[cfg(test)]
use deliver::message_may_hold_html;
#[cfg(test)]
use reports::is_feedback_report;

use std::{
    collections::HashSet,
    ops::Deref,
    path::PathBuf,
    sync::{Arc, RwLock},
    time::SystemTime,
};

use sid_svc::{
    http::{AuthState, TokenAuth},
    time::unix_now,
};

use crate::{
    config::Config,
    outbound::Outbound,
    smtp::{Handler, Peer, Reply, Transaction},
    store::Store,
};

#[derive(Default)]
struct BlockState {
    addresses: HashSet<String>,
    domains: HashSet<String>,
    /// `*.example.com`: the domain and everything under it.
    suffixes: Vec<String>,
}

/// Senders refused for everyone, from a file the operator keeps: one entry per line, an address
/// (`news@spam.example`), a domain (`@spam.example`), or a domain with everything under it
/// (`*.spam.example`); `#` starts a comment. Reloaded when the file changes.
pub struct Blocklist {
    path: Option<PathBuf>,
    state: RwLock<(BlockState, Option<SystemTime>)>,
}

pub struct Inner {
    pub config: Config,
    pub store: Store,
    pub outbound: Arc<dyn Outbound>,
    pub limits: Limits,
    pub blocklist: Blocklist,
}

/// Everything the HTTP API and the SMTP handler share. Cheap to clone.
#[derive(Clone)]
pub struct AppState {
    inner: Arc<Inner>,
}

impl Deref for AppState {
    type Target = Inner;

    fn deref(&self) -> &Inner {
        &self.inner
    }
}

impl AuthState for AppState {
    fn token_auth(&self) -> &TokenAuth {
        &self.inner.config.token_auth
    }
}

/// What a recipient address at our domain is for.
#[derive(Debug, PartialEq, Eq)]
enum Kind {
    /// `postmaster` and `abuse`.
    Operator(String),
    /// `bounce+<alias id>.<day>.<code>`
    Bounce { alias_id: String },
    /// `reply+<token>`
    Reply { token: String },
    /// Anything else: an alias.
    Alias { local: String },
}

fn temp(text: &str) -> Reply {
    Reply::new(450, text)
}

impl AppState {
    pub fn new(config: Config, store: Store, outbound: Arc<dyn Outbound>) -> Self {
        let limits = Limits::new(&config);
        let blocklist = Blocklist::new(config.blocklist.clone());
        Self {
            inner: Arc::new(Inner {
                config,
                store,
                outbound,
                limits,
                blocklist,
            }),
        }
    }

    pub fn now(&self) -> u64 {
        unix_now()
    }

    /// `local@domain` of an alias.
    pub fn address_of(&self, local: &str) -> String {
        format!("{local}@{}", self.config.domain)
    }

    /// The envelope sender of a forwarded message: a bounce address that says which alias the
    /// message was for, signed so that nobody can make one up.
    pub fn bounce_address(&self, alias_id: &str, now: u64) -> String {
        let day = format!("{:x}", now / 86_400);
        let code = self.store.vault().code("bounce", &[alias_id, &day], 5);
        format!("bounce+{alias_id}.{day}.{code}@{}", self.config.domain)
    }
}

impl Handler for AppState {
    async fn connect(&self, peer: &Peer) -> Result<(), Reply> {
        let key = self.limits.key(peer.addr.ip());
        if self.limits.connect.check(&key).is_err() {
            return Err(Reply::new(
                421,
                "4.7.0 Too many connections from your address, try later",
            ));
        }
        if !self.limits.enter(key) {
            return Err(Reply::new(
                421,
                "4.7.0 Too many open connections from your address, try later",
            ));
        }
        Ok(())
    }

    fn disconnect(&self, peer: &Peer) {
        self.limits.leave(self.limits.key(peer.addr.ip()));
    }

    async fn mail(&self, _peer: &Peer, from: &str, _size: Option<u64>) -> Result<(), Reply> {
        if !from.is_empty() && self.blocklist.is_blocked(from) {
            return Err(Reply::new(550, "5.7.1 This sender is not accepted"));
        }
        Ok(())
    }

    async fn rcpt(&self, peer: &Peer, tx: &Transaction, to: &str) -> Result<(), Reply> {
        self.check_recipient(peer, tx, to).await
    }

    async fn data(&self, peer: &Peer, tx: Transaction, body: Vec<u8>) -> Reply {
        self.deliver(peer, tx, body).await
    }
}
