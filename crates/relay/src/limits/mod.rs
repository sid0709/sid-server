//! What one account (or one client connection) may use: concurrent tunnels, bandwidth, a daily
//! amount. All of it is in memory and none of it is written anywhere.
//!
//! Accounts are known here by the token's `sub` and nothing else; the table is swept of accounts
//! that are idle and whose day has passed.

use std::{
    collections::HashMap,
    sync::{
        Arc, Mutex,
        atomic::{AtomicUsize, Ordering},
    },
    time::{Duration, Instant},
};

use crate::auth::Principal;

/// How long a day's allowance lasts after its first use.
pub const DAILY_WINDOW: Duration = Duration::from_secs(24 * 3600);

/// A token bucket that is paid in advance: a caller reserves bytes and sleeps for as long as the
/// bucket says, so concurrent tunnels of one account share the rate between them.
#[derive(Debug)]
pub struct Bucket {
    rate: f64,
    capacity: f64,
    tokens: f64,
    last: Instant,
}

impl Bucket {
    /// `bytes_per_second == 0` is no limit. A second's worth of bytes may go at once.
    pub fn new(bytes_per_second: u64, now: Instant) -> Self {
        let rate = bytes_per_second as f64;
        Self {
            rate,
            capacity: rate,
            tokens: rate,
            last: now,
        }
    }

    /// Takes `bytes` and says how long to wait before sending them.
    pub fn reserve(&mut self, bytes: u64, now: Instant) -> Duration {
        if self.rate <= 0.0 {
            return Duration::ZERO;
        }
        let elapsed = now.saturating_duration_since(self.last).as_secs_f64();
        self.last = now;
        self.tokens = (self.tokens + elapsed * self.rate).min(self.capacity) - bytes as f64;
        if self.tokens >= 0.0 {
            Duration::ZERO
        } else {
            Duration::try_from_secs_f64(-self.tokens / self.rate)
                .unwrap_or(Duration::from_secs(3600))
        }
    }
}

/// What has been moved today, from the first byte until [`DAILY_WINDOW`] later.
#[derive(Debug, Default)]
pub struct Daily {
    start: Option<Instant>,
    used: u64,
}

impl Daily {
    fn roll(&mut self, now: Instant, window: Duration) {
        if let Some(start) = self.start
            && now.saturating_duration_since(start) >= window
        {
            *self = Self::default();
        }
    }

    /// Adds `bytes`; true when that takes the day past `cap` (0 is no cap).
    pub fn add(&mut self, bytes: u64, cap: u64, now: Instant, window: Duration) -> bool {
        self.roll(now, window);
        self.start.get_or_insert(now);
        self.used = self.used.saturating_add(bytes);
        cap != 0 && self.used > cap
    }

    /// True when the cap is used up already.
    pub fn exhausted(&mut self, cap: u64, now: Instant, window: Duration) -> bool {
        self.roll(now, window);
        cap != 0 && self.used >= cap
    }

    /// When the allowance starts again, from `now`.
    pub fn resets_in(&self, now: Instant, window: Duration) -> Duration {
        self.start.map_or(Duration::ZERO, |start| {
            (start + window).saturating_duration_since(now)
        })
    }
}

struct Shaping {
    bucket: Bucket,
    daily: Daily,
}

/// One account's state.
pub struct AccountState {
    active: AtomicUsize,
    shaping: Mutex<Shaping>,
    /// Peers (other relays) have no per-account limits, only the total.
    peer: bool,
}

/// The settings of the limits.
#[derive(Clone, Copy, Debug)]
pub struct LimitConfig {
    pub max_per_account: usize,
    /// Open tunnels in all (connections that have not logged in yet do not count here).
    pub max_total: usize,
    pub rate_bps: u64,
    pub daily_bytes: u64,
    pub daily_window: Duration,
    /// Connections that have not logged in yet, in all.
    pub max_preauth: usize,
    /// ... and from one source address.
    pub max_preauth_per_address: usize,
}

/// Why a tunnel was not opened.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LimitRefusal {
    /// The relay is full (503).
    Capacity,
    /// The account has as many tunnels open as it may (429).
    AccountConcurrency,
    /// The account's day is used up; try again after this many seconds (429).
    DailyCap { retry_after: u64 },
}

pub struct Limits {
    config: LimitConfig,
    tunnels: AtomicUsize,
    preauth: AtomicUsize,
    /// Connections that have not logged in yet, by a keyed hash of their source address. An
    /// entry exists only while the source has such a connection open.
    sources: Mutex<HashMap<u64, usize>>,
    accounts: Mutex<HashMap<String, Arc<AccountState>>>,
    peer: Arc<AccountState>,
}

/// Why a connection that has not logged in yet was turned away.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PreauthRefusal {
    /// Too many such connections in all (503).
    Busy,
    /// Too many from this source (429).
    Source,
}

/// A place among the connections that have not logged in yet; given back when dropped (the
/// moment the login is checked, or the connection ends).
pub struct PreauthPermit {
    limits: Arc<Limits>,
    source: u64,
}

impl Drop for PreauthPermit {
    fn drop(&mut self) {
        self.limits.preauth.fetch_sub(1, Ordering::AcqRel);
        let mut sources = self
            .limits
            .sources
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        if let Some(count) = sources.get_mut(&self.source) {
            *count -= 1;
            if *count == 0 {
                sources.remove(&self.source);
            }
        }
    }
}

/// An open tunnel's claim on its account; gives it back when dropped.
pub struct TunnelGuard {
    account: Arc<AccountState>,
    limits: Arc<Limits>,
}

impl Drop for TunnelGuard {
    fn drop(&mut self) {
        self.account.active.fetch_sub(1, Ordering::AcqRel);
        self.limits.tunnels.fetch_sub(1, Ordering::AcqRel);
    }
}

/// What to do with the next chunk of a tunnel.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Charge {
    /// Send it after waiting this long.
    Wait(Duration),
    /// The day's allowance is used up: end the tunnel.
    DailyCapReached,
}

impl TunnelGuard {
    /// Accounts for `bytes` about to be sent.
    pub fn charge(&self, bytes: u64, now: Instant) -> Charge {
        let config = &self.limits.config;
        let mut shaping = self
            .account
            .shaping
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        if self.account.peer {
            return Charge::Wait(Duration::ZERO);
        }
        if shaping
            .daily
            .add(bytes, config.daily_bytes, now, config.daily_window)
        {
            return Charge::DailyCapReached;
        }
        Charge::Wait(shaping.bucket.reserve(bytes, now))
    }
}

impl Limits {
    pub fn new(config: LimitConfig) -> Arc<Self> {
        Arc::new(Self {
            peer: Arc::new(AccountState::new(&config, true, Instant::now())),
            config,
            tunnels: AtomicUsize::new(0),
            preauth: AtomicUsize::new(0),
            sources: Mutex::new(HashMap::new()),
            accounts: Mutex::new(HashMap::new()),
        })
    }

    /// A place for one more connection that has not logged in yet. `source` is a keyed hash of
    /// the peer address (see `sid_svc::ip::AddressKeys`): the address itself is never kept.
    pub fn try_preauth(self: &Arc<Self>, source: u64) -> Result<PreauthPermit, PreauthRefusal> {
        let before = self.preauth.fetch_add(1, Ordering::AcqRel);
        if before >= self.config.max_preauth {
            self.preauth.fetch_sub(1, Ordering::AcqRel);
            return Err(PreauthRefusal::Busy);
        }
        let mut sources = self
            .sources
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        let count = sources.entry(source).or_insert(0);
        if *count >= self.config.max_preauth_per_address {
            drop(sources);
            self.preauth.fetch_sub(1, Ordering::AcqRel);
            return Err(PreauthRefusal::Source);
        }
        *count += 1;
        Ok(PreauthPermit {
            limits: Arc::clone(self),
            source,
        })
    }

    /// Connections that have not logged in yet, now.
    pub fn preauth_open(&self) -> usize {
        self.preauth.load(Ordering::Acquire)
    }

    /// Sources with such a connection open now.
    pub fn preauth_sources(&self) -> usize {
        self.sources
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .len()
    }

    /// Tunnels open now.
    pub fn tunnels(&self) -> usize {
        self.tunnels.load(Ordering::Acquire)
    }

    /// Opens a tunnel for `principal` unless it may not have one more.
    pub fn open_tunnel(
        self: &Arc<Self>,
        principal: &Principal,
        now: Instant,
    ) -> Result<TunnelGuard, LimitRefusal> {
        let (account, max) = match principal {
            Principal::Peer => (Arc::clone(&self.peer), self.config.max_total),
            Principal::Account(sub) => {
                let mut accounts = self
                    .accounts
                    .lock()
                    .unwrap_or_else(|error| error.into_inner());
                let account = accounts
                    .entry(sub.clone())
                    .or_insert_with(|| Arc::new(AccountState::new(&self.config, false, now)));
                (Arc::clone(account), self.config.max_per_account)
            }
        };
        if !account.peer {
            let mut shaping = account
                .shaping
                .lock()
                .unwrap_or_else(|error| error.into_inner());
            if shaping
                .daily
                .exhausted(self.config.daily_bytes, now, self.config.daily_window)
            {
                let wait = shaping.daily.resets_in(now, self.config.daily_window);
                return Err(LimitRefusal::DailyCap {
                    retry_after: wait.as_secs().max(1),
                });
            }
        }
        let in_all = self.tunnels.fetch_add(1, Ordering::AcqRel);
        if in_all >= self.config.max_total {
            self.tunnels.fetch_sub(1, Ordering::AcqRel);
            return Err(LimitRefusal::Capacity);
        }
        let before = account.active.fetch_add(1, Ordering::AcqRel);
        if before >= max {
            account.active.fetch_sub(1, Ordering::AcqRel);
            self.tunnels.fetch_sub(1, Ordering::AcqRel);
            return Err(if account.peer {
                LimitRefusal::Capacity
            } else {
                LimitRefusal::AccountConcurrency
            });
        }
        Ok(TunnelGuard {
            account,
            limits: Arc::clone(self),
        })
    }

    /// Forgets accounts that have no tunnel and whose day is over.
    pub fn sweep(&self, now: Instant) {
        let window = self.config.daily_window;
        self.accounts
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .retain(|_, account| {
                if account.active.load(Ordering::Acquire) > 0 {
                    return true;
                }
                let mut shaping = account
                    .shaping
                    .lock()
                    .unwrap_or_else(|error| error.into_inner());
                shaping.daily.roll(now, window);
                shaping.daily.start.is_some()
            });
    }

    /// How many accounts are remembered.
    pub fn accounts(&self) -> usize {
        self.accounts
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .len()
    }
}

impl AccountState {
    fn new(config: &LimitConfig, peer: bool, now: Instant) -> Self {
        Self {
            active: AtomicUsize::new(0),
            shaping: Mutex::new(Shaping {
                bucket: Bucket::new(if peer { 0 } else { config.rate_bps }, now),
                daily: Daily::default(),
            }),
            peer,
        }
    }
}

#[cfg(test)]
mod tests;
