//! The service's rate limits and the open-connection counts.

use std::{
    collections::HashMap,
    net::IpAddr,
    sync::Mutex,
    time::Duration,
};

use sid_svc::{ip::AddressKeys, ratelimit::RateLimiter};

use crate::config::Config;

/// The service's rate limits, one table each.
pub struct Limits {
    pub alias: RateLimiter<String>,
    pub account: RateLimiter<String>,
    pub create: RateLimiter<String>,
    pub api: RateLimiter<String>,
    pub confirm: RateLimiter<String>,
    /// Confirmation messages to one destination, from any account (a hash of the address).
    pub confirm_target: RateLimiter<String>,
    /// Confirmation messages in all, from any account.
    pub confirm_global: RateLimiter<u8>,
    pub connect: RateLimiter<u64>,
    pub unknown: RateLimiter<u64>,
    pub web: RateLimiter<u64>,
    pub keys: AddressKeys,
    /// SMTP connections open now, by hashed client address.
    open: Mutex<HashMap<u64, usize>>,
    max_open: usize,
}

impl Limits {
    pub fn new(config: &Config) -> Self {
        let hour = Duration::from_secs(3600);
        let minute = Duration::from_secs(60);
        Self {
            alias: RateLimiter::new(config.rate_alias, hour),
            account: RateLimiter::new(config.rate_account, hour),
            create: RateLimiter::new(config.rate_create, hour),
            api: RateLimiter::new(config.rate_api, minute),
            confirm: RateLimiter::new(5, hour),
            confirm_target: RateLimiter::new(3, hour),
            confirm_global: RateLimiter::new(config.rate_confirm, hour),
            connect: RateLimiter::new(config.rate_connect, minute),
            unknown: RateLimiter::new(config.rate_unknown, hour),
            web: RateLimiter::new(60, minute),
            keys: AddressKeys::new(),
            open: Mutex::new(HashMap::new()),
            max_open: config.max_connections_per_address.max(1),
        }
    }

    /// Counts one more open connection for the client, unless it has too many already.
    pub(super) fn enter(&self, key: u64) -> bool {
        let mut open = self.open.lock().unwrap_or_else(|e| e.into_inner());
        let count = open.entry(key).or_insert(0);
        if *count >= self.max_open {
            return false;
        }
        *count += 1;
        true
    }

    /// A connection of the client ended.
    pub(super) fn leave(&self, key: u64) {
        let mut open = self.open.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(count) = open.get_mut(&key) {
            *count = count.saturating_sub(1);
            if *count == 0 {
                open.remove(&key);
            }
        }
    }

    /// Forgets idle entries.
    pub fn sweep(&self) {
        self.alias.sweep();
        self.account.sweep();
        self.create.sweep();
        self.api.sweep();
        self.confirm.sweep();
        self.confirm_target.sweep();
        self.confirm_global.sweep();
        self.connect.sweep();
        self.unknown.sweep();
        self.web.sweep();
    }

    pub fn key(&self, ip: IpAddr) -> u64 {
        self.keys.key(ip)
    }
}
