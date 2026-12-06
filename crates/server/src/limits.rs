//! Rate limits and sign-in lock-outs. Counted in memory and forgotten after their window: no address and no
//! email is written anywhere.

use std::{
    collections::{HashMap, VecDeque},
    sync::Mutex,
};

use crate::util::sha256;

/// A sliding-window counter per key.
#[derive(Default)]
pub struct RateLimiter {
    windows: Mutex<HashMap<String, VecDeque<u64>>>,
}

/// Keys kept before the oldest are dropped, so a flood of distinct addresses cannot exhaust memory.
const MAX_KEYS: usize = 200_000;

impl RateLimiter {
    /// Counts one hit for `key`: `Ok` while fewer than `max` hits fall in the last `window_secs`; otherwise the
    /// seconds until the oldest hit leaves the window.
    pub fn check(&self, key: &str, max: usize, window_secs: u64, now_ms: u64) -> Result<(), u64> {
        let window_ms = window_secs * 1000;
        let mut windows = self
            .windows
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if windows.len() >= MAX_KEYS && !windows.contains_key(key) {
            windows.retain(|_, hits| {
                hits.back()
                    .is_some_and(|last| now_ms.saturating_sub(*last) < 3_600_000)
            });
            if windows.len() >= MAX_KEYS {
                windows.clear();
            }
        }
        let hits = windows.entry(key.to_owned()).or_default();
        while hits
            .front()
            .is_some_and(|first| now_ms.saturating_sub(*first) >= window_ms)
        {
            hits.pop_front();
        }
        if hits.len() >= max {
            let oldest = hits.front().copied().unwrap_or(now_ms);
            return Err((oldest + window_ms)
                .saturating_sub(now_ms)
                .div_ceil(1000)
                .max(1));
        }
        hits.push_back(now_ms);
        Ok(())
    }

    /// Forgets keys whose last hit is older than `older_than_secs`.
    pub fn purge(&self, now_ms: u64, older_than_secs: u64) {
        let mut windows = self
            .windows
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        windows.retain(|_, hits| {
            hits.back()
                .is_some_and(|last| now_ms.saturating_sub(*last) < older_than_secs * 1000)
        });
    }

    #[cfg(test)]
    fn len(&self) -> usize {
        self.windows.lock().unwrap().len()
    }
}

#[derive(Clone, Copy, Default)]
struct Lock {
    failures: u32,
    last_failure: u64,
    locked_until: u64,
}

/// Wrong-password counters per email (hashed in memory, and the same for emails that have no account, so a
/// lock does not tell whether an account exists).
#[derive(Default)]
pub struct Lockouts {
    locks: Mutex<HashMap<[u8; 32], Lock>>,
}

/// Free tries before a lock.
const FREE_TRIES: u32 = 4;
/// The longest lock, in seconds.
const MAX_LOCK: u64 = 900;
/// A failure is forgotten after this long without another.
const FORGET_AFTER: u64 = 3600;

fn lock_key(email: &str) -> [u8; 32] {
    sha256(email.as_bytes())
}

impl Lockouts {
    /// `Err(seconds)` while the email is locked.
    pub fn check(&self, email: &str, now: u64) -> Result<(), u64> {
        let locks = self
            .locks
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        match locks.get(&lock_key(email)) {
            Some(lock) if lock.locked_until > now => Err(lock.locked_until - now),
            _ => Ok(()),
        }
    }

    /// Records a wrong password: from the fifth in a row the email is locked for 2, 4, 8, ... seconds, at most 15
    /// minutes.
    pub fn failure(&self, email: &str, now: u64) {
        let mut locks = self
            .locks
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if locks.len() > 100_000 {
            locks.retain(|_, lock| now.saturating_sub(lock.last_failure) < FORGET_AFTER);
        }
        let lock = locks.entry(lock_key(email)).or_default();
        if now.saturating_sub(lock.last_failure) >= FORGET_AFTER {
            lock.failures = 0;
        }
        lock.failures += 1;
        lock.last_failure = now;
        if lock.failures > FREE_TRIES {
            let seconds = 1u64
                .checked_shl(lock.failures - FREE_TRIES)
                .unwrap_or(MAX_LOCK)
                .min(MAX_LOCK);
            lock.locked_until = now + seconds;
        }
    }

    pub fn success(&self, email: &str) {
        let mut locks = self
            .locks
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        locks.remove(&lock_key(email));
    }

    pub fn purge(&self, now: u64) {
        let mut locks = self
            .locks
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        locks.retain(|_, lock| now.saturating_sub(lock.last_failure) < FORGET_AFTER);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_window_admits_its_budget_and_then_says_when_to_retry() {
        let limiter = RateLimiter::default();
        for _ in 0..3 {
            assert!(limiter.check("k", 3, 60, 1_000).is_ok());
        }
        assert_eq!(limiter.check("k", 3, 60, 1_000), Err(60));
        assert_eq!(limiter.check("k", 3, 60, 31_000), Err(30));
        // Another key is unaffected; the first recovers when its hits leave the window.
        assert!(limiter.check("other", 3, 60, 31_000).is_ok());
        assert!(limiter.check("k", 3, 60, 61_000).is_ok());
    }

    #[test]
    fn idle_keys_are_forgotten() {
        let limiter = RateLimiter::default();
        limiter.check("a", 1, 10, 1_000).unwrap();
        limiter.check("b", 1, 10, 100_000).unwrap();
        limiter.purge(120_000, 60);
        assert_eq!(limiter.len(), 1);
    }

    #[test]
    fn four_wrong_tries_are_free_and_then_the_lock_doubles() {
        let locks = Lockouts::default();
        let now = 1_000;
        for _ in 0..4 {
            assert!(locks.check("a@b.c", now).is_ok());
            locks.failure("a@b.c", now);
        }
        assert!(locks.check("a@b.c", now).is_ok());
        locks.failure("a@b.c", now); // the fifth
        assert_eq!(locks.check("a@b.c", now), Err(2));
        assert!(locks.check("a@b.c", now + 2).is_ok());
        locks.failure("a@b.c", now + 2); // the sixth
        assert_eq!(locks.check("a@b.c", now + 2), Err(4));
        // Other emails are not affected, and a success clears the count.
        assert!(locks.check("other@b.c", now).is_ok());
        locks.success("a@b.c");
        assert!(locks.check("a@b.c", now + 2).is_ok());
    }

    #[test]
    fn the_lock_is_capped_and_failures_fade() {
        let locks = Lockouts::default();
        let mut now = 1_000;
        for _ in 0..40 {
            locks.failure("a@b.c", now);
            now += 1;
        }
        assert_eq!(locks.check("a@b.c", now), Err(900 - 1));
        // An hour of quiet and it starts over.
        locks.failure("a@b.c", now + 4_000);
        assert!(locks.check("a@b.c", now + 4_000).is_ok());
    }
}
