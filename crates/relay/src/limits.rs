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
mod tests {
    use super::*;

    fn config() -> LimitConfig {
        LimitConfig {
            max_per_account: 2,
            max_total: 3,
            rate_bps: 1000,
            daily_bytes: 5000,
            daily_window: Duration::from_secs(100),
            max_preauth: 4,
            max_preauth_per_address: 2,
        }
    }

    fn account(name: &str) -> Principal {
        Principal::Account(name.into())
    }

    #[test]
    fn the_bucket_lets_a_second_through_then_makes_callers_wait() {
        let start = Instant::now();
        let mut bucket = Bucket::new(1000, start);
        assert_eq!(bucket.reserve(600, start), Duration::ZERO);
        assert_eq!(bucket.reserve(400, start), Duration::ZERO);
        // The bucket is empty: the next 500 bytes wait half a second, the 500 after that a second.
        assert_eq!(bucket.reserve(500, start), Duration::from_millis(500));
        assert_eq!(bucket.reserve(500, start), Duration::from_millis(1000));
        // Time pays the debt back; it never saves more than a second's worth.
        let later = start + Duration::from_secs(10);
        assert_eq!(bucket.reserve(1000, later), Duration::ZERO);
        assert_eq!(bucket.reserve(1, later), Duration::from_millis(1));
        let mut free = Bucket::new(0, start);
        assert_eq!(free.reserve(u64::MAX, start), Duration::ZERO);
    }

    #[test]
    fn the_daily_amount_counts_from_the_first_byte_and_starts_over() {
        let window = Duration::from_secs(100);
        let start = Instant::now();
        let mut daily = Daily::default();
        assert!(!daily.add(3000, 5000, start, window));
        assert!(!daily.add(2000, 5000, start + Duration::from_secs(10), window));
        assert!(daily.exhausted(5000, start + Duration::from_secs(20), window));
        assert!(daily.add(1, 5000, start + Duration::from_secs(20), window));
        assert_eq!(
            daily.resets_in(start + Duration::from_secs(40), window),
            Duration::from_secs(60)
        );
        // The window is over: a new day.
        let next = start + Duration::from_secs(101);
        assert!(!daily.exhausted(5000, next, window));
        assert!(!daily.add(10, 5000, next, window));
        // No cap at all.
        let mut open = Daily::default();
        assert!(!open.add(u64::MAX, 0, start, window));
    }

    #[test]
    fn tunnels_per_account_are_limited_and_given_back() {
        let limits = Limits::new(config());
        let now = Instant::now();
        let first = limits.open_tunnel(&account("a"), now).unwrap();
        let _second = limits.open_tunnel(&account("a"), now).unwrap();
        assert_eq!(
            limits.open_tunnel(&account("a"), now).err(),
            Some(LimitRefusal::AccountConcurrency)
        );
        // Another account has its own.
        let _other = limits.open_tunnel(&account("b"), now).unwrap();
        drop(first);
        let _again = limits.open_tunnel(&account("a"), now).unwrap();
        assert_eq!(limits.accounts(), 2);
    }

    #[test]
    fn tunnels_are_limited_in_total_and_given_back() {
        let limits = Limits::new(config());
        let now = Instant::now();
        let a = limits.open_tunnel(&account("a"), now).unwrap();
        let _b = limits.open_tunnel(&account("a"), now).unwrap();
        let _c = limits.open_tunnel(&account("b"), now).unwrap();
        assert_eq!(
            limits.open_tunnel(&account("c"), now).err(),
            Some(LimitRefusal::Capacity)
        );
        assert_eq!(limits.tunnels(), 3);
        drop(a);
        assert_eq!(limits.tunnels(), 2);
        assert!(limits.open_tunnel(&account("c"), now).is_ok());
    }

    #[test]
    fn connections_that_have_not_logged_in_have_their_own_budget_in_total_and_per_source() {
        let limits = Limits::new(config());
        let now = Instant::now();
        // They do not use up the tunnels' places, nor the other way round.
        let _tunnels: Vec<_> = (0..3)
            .map(|n| limits.open_tunnel(&account(&format!("t{n}")), now).unwrap())
            .collect();
        let first = limits.try_preauth(1).unwrap();
        let _second = limits.try_preauth(1).unwrap();
        // The source has its two.
        assert_eq!(limits.try_preauth(1).err(), Some(PreauthRefusal::Source));
        let _other = limits.try_preauth(2).unwrap();
        let _another = limits.try_preauth(3).unwrap();
        // Four in all is the budget.
        assert_eq!(limits.try_preauth(4).err(), Some(PreauthRefusal::Busy));
        assert_eq!(limits.preauth_open(), 4);
        assert_eq!(limits.preauth_sources(), 3);
        // A refusal takes nothing; giving one back opens a place for that source again.
        drop(first);
        assert_eq!(limits.preauth_open(), 3);
        assert!(limits.try_preauth(1).is_ok());
    }

    #[test]
    fn no_trace_of_a_source_is_left_when_its_connections_are_gone() {
        let limits = Limits::new(config());
        let permits: Vec<_> = (0..4u64)
            .map(|source| limits.try_preauth(source).unwrap())
            .collect();
        assert_eq!(limits.preauth_sources(), 4);
        drop(permits);
        assert_eq!(limits.preauth_sources(), 0);
        assert_eq!(limits.preauth_open(), 0);
    }

    #[test]
    fn a_tunnel_is_charged_for_its_bytes_and_stopped_at_the_daily_cap() {
        let limits = Limits::new(config());
        let now = Instant::now();
        let guard = limits.open_tunnel(&account("a"), now).unwrap();
        assert_eq!(guard.charge(1000, now), Charge::Wait(Duration::ZERO));
        assert_eq!(
            guard.charge(1000, now),
            Charge::Wait(Duration::from_secs(1))
        );
        assert_eq!(
            guard.charge(3000, now),
            Charge::Wait(Duration::from_secs(4))
        );
        assert_eq!(guard.charge(1, now), Charge::DailyCapReached);
        // No new tunnel for the account until the day is over, and the answer says when.
        match limits.open_tunnel(&account("a"), now + Duration::from_secs(40)) {
            Err(LimitRefusal::DailyCap { retry_after }) => assert_eq!(retry_after, 60),
            other => panic!("{:?}", other.err()),
        }
        assert!(
            limits
                .open_tunnel(&account("a"), now + Duration::from_secs(101))
                .is_ok()
        );
        // Another account is not affected.
        assert!(limits.open_tunnel(&account("b"), now).is_ok());
    }

    #[test]
    fn peers_have_no_per_account_limit_but_the_total() {
        let limits = Limits::new(config());
        let now = Instant::now();
        let guards: Vec<_> = (0..3)
            .map(|_| limits.open_tunnel(&Principal::Peer, now).unwrap())
            .collect();
        assert_eq!(
            guards[0].charge(10_000_000, now),
            Charge::Wait(Duration::ZERO)
        );
        assert_eq!(
            limits.open_tunnel(&Principal::Peer, now).err(),
            Some(LimitRefusal::Capacity)
        );
    }

    #[test]
    fn idle_accounts_are_swept_when_their_day_is_over() {
        let limits = Limits::new(config());
        let now = Instant::now();
        let busy = limits.open_tunnel(&account("busy"), now).unwrap();
        let idle = limits.open_tunnel(&account("idle"), now).unwrap();
        assert_eq!(idle.charge(10, now), Charge::Wait(Duration::ZERO));
        drop(idle);
        limits.sweep(now + Duration::from_secs(50));
        assert_eq!(limits.accounts(), 2);
        limits.sweep(now + Duration::from_secs(150));
        // The idle one is gone; the one with a tunnel open stays.
        assert_eq!(limits.accounts(), 1);
        drop(busy);
    }
}
