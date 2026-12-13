//! What a provider sign-in needs to remember for a few minutes, in memory only: the nonces the server hands out (each
//! works once, for five minutes) and the sign-up tickets it gives a person whose identity has no account yet (one
//! use, ten minutes), so that creating the account does not take a second sign-in at the provider. A restart forgets
//! both; the client then starts the sign-in again.

use std::{
    collections::HashMap,
    sync::{Mutex, MutexGuard},
};

use super::Identity;
use crate::util::{encode, random_bytes, sha256};

pub const NONCE_SECONDS: u64 = 5 * 60;
pub const TICKET_SECONDS: u64 = 10 * 60;
/// The most of each kept at once; past it, the oldest are forgotten first.
const MOST: usize = 100_000;

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Removes expired entries, then the soonest to expire until there is room for one more.
fn make_room<V>(map: &mut HashMap<[u8; 32], (V, u64)>, now: u64) {
    map.retain(|_, (_, expires_at)| *expires_at > now);
    while map.len() >= MOST {
        let Some(oldest) = map
            .iter()
            .min_by_key(|(_, (_, expires_at))| *expires_at)
            .map(|(key, _)| *key)
        else {
            break;
        };
        map.remove(&oldest);
    }
}

#[derive(Default)]
pub struct Nonces {
    issued: Mutex<HashMap<[u8; 32], ((), u64)>>,
}

impl Nonces {
    /// A new nonce and when it stops working.
    pub fn issue(&self, now: u64) -> (String, u64) {
        let nonce = encode(random_bytes::<32>());
        let expires_at = now + NONCE_SECONDS;
        let mut issued = lock(&self.issued);
        make_room(&mut issued, now);
        issued.insert(sha256(nonce.as_bytes()), ((), expires_at));
        (nonce, expires_at)
    }

    /// Whether the nonce was issued here and has not been used or run out; it cannot be used again either way.
    pub fn take(&self, nonce: &str, now: u64) -> bool {
        lock(&self.issued)
            .remove(&sha256(nonce.as_bytes()))
            .is_some_and(|(_, expires_at)| expires_at > now)
    }

    pub fn purge(&self, now: u64) {
        lock(&self.issued).retain(|_, (_, expires_at)| *expires_at > now);
    }
}

#[derive(Default)]
pub struct Tickets {
    issued: Mutex<HashMap<[u8; 32], (Identity, u64)>>,
}

impl Tickets {
    /// A ticket that stands for `identity` when the account is created.
    pub fn issue(&self, identity: Identity, now: u64) -> String {
        let ticket = encode(random_bytes::<32>());
        let mut issued = lock(&self.issued);
        make_room(&mut issued, now);
        issued.insert(sha256(ticket.as_bytes()), (identity, now + TICKET_SECONDS));
        ticket
    }

    /// The identity of an unused, unexpired ticket. The ticket is spent either way.
    pub fn take(&self, ticket: &str, now: u64) -> Option<Identity> {
        lock(&self.issued)
            .remove(&sha256(ticket.as_bytes()))
            .filter(|(_, expires_at)| *expires_at > now)
            .map(|(identity, _)| identity)
    }

    pub fn purge(&self, now: u64) {
        lock(&self.issued).retain(|_, (_, expires_at)| *expires_at > now);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::oidc::ProviderKind;

    #[test]
    fn a_nonce_works_once_and_not_after_its_time() {
        let nonces = Nonces::default();
        let (nonce, expires_at) = nonces.issue(100);
        assert_eq!(expires_at, 100 + NONCE_SECONDS);
        assert!(nonces.take(&nonce, 101));
        assert!(!nonces.take(&nonce, 102));
        let (late, _) = nonces.issue(100);
        assert!(!nonces.take(&late, 100 + NONCE_SECONDS));
        assert!(!nonces.take("never-issued", 100));
    }

    #[test]
    fn a_ticket_gives_its_identity_once() {
        let tickets = Tickets::default();
        let identity = Identity {
            provider: ProviderKind::Google,
            hash: [7; 32],
            email: Some("kim@gmail.com".into()),
            client_id: "web.apps.googleusercontent.com".into(),
            token: None,
        };
        let ticket = tickets.issue(identity.clone(), 10);
        assert_eq!(tickets.take(&ticket, 11), Some(identity.clone()));
        assert_eq!(tickets.take(&ticket, 12), None);
        let expired = tickets.issue(identity, 10);
        tickets.purge(10 + TICKET_SECONDS);
        assert_eq!(tickets.take(&expired, 10), None);
    }
}
