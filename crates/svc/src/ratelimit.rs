//! A sliding-window rate limiter keyed by anything hashable.
//!
//! Two counters per key (this window and the last) with the last one's weight shrinking as the
//! window passes, so there is no burst of twice the limit at a window's edge. The table is
//! bounded: idle keys are swept, and when a flood of distinct keys still fills it, some entries
//! are dropped (a dropped key starts again from zero) rather than let memory grow.

use std::{
    collections::HashMap,
    hash::Hash,
    sync::{Mutex, MutexGuard},
    time::{Duration, Instant},
};

/// A refusal, with how long to wait.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Limited {
    pub retry_after: Duration,
}

impl Limited {
    /// For a `Retry-After` header: whole seconds, at least one.
    pub fn retry_after_secs(&self) -> u64 {
        self.retry_after.as_secs().max(1)
    }
}

#[derive(Clone, Copy)]
struct Counter {
    start: Instant,
    current: u32,
    previous: u32,
}

pub struct RateLimiter<K> {
    max: u32,
    window: Duration,
    max_keys: usize,
    table: Mutex<HashMap<K, Counter>>,
}

impl<K: Hash + Eq + Clone> RateLimiter<K> {
    /// At most `max` units per `window` for each key.
    pub fn new(max: u32, window: Duration) -> Self {
        Self {
            max,
            window: window.max(Duration::from_millis(1)),
            max_keys: 100_000,
            table: Mutex::new(HashMap::new()),
        }
    }

    /// How many distinct keys are remembered at most (default 100 000).
    pub fn with_max_keys(mut self, max_keys: usize) -> Self {
        self.max_keys = max_keys.max(1);
        self
    }

    pub fn max(&self) -> u32 {
        self.max
    }

    pub fn window(&self) -> Duration {
        self.window
    }

    /// Counts one unit for `key`.
    pub fn check(&self, key: &K) -> Result<(), Limited> {
        self.check_n_at(key, 1, Instant::now())
    }

    /// Counts `cost` units for `key`.
    pub fn check_n(&self, key: &K, cost: u32) -> Result<(), Limited> {
        self.check_n_at(key, cost, Instant::now())
    }

    pub fn check_at(&self, key: &K, now: Instant) -> Result<(), Limited> {
        self.check_n_at(key, 1, now)
    }

    pub fn check_n_at(&self, key: &K, cost: u32, now: Instant) -> Result<(), Limited> {
        let mut table = self.lock();
        if !table.contains_key(key) && table.len() >= self.max_keys {
            self.make_room(&mut table, now);
        }
        let counter = table.entry(key.clone()).or_insert(Counter {
            start: now,
            current: 0,
            previous: 0,
        });
        self.rotate(counter, now);
        let elapsed = now
            .saturating_duration_since(counter.start)
            .min(self.window);
        let carried = u128::from(counter.previous) * (self.window - elapsed).as_nanos()
            / self.window.as_nanos();
        let estimate = u64::try_from(carried).unwrap_or(u64::MAX) + u64::from(counter.current);
        if estimate + u64::from(cost) > u64::from(self.max) {
            return Err(Limited {
                retry_after: (self.window - elapsed).max(Duration::from_secs(1).min(self.window)),
            });
        }
        counter.current = counter.current.saturating_add(cost);
        Ok(())
    }

    /// Forgets keys that have been idle for two windows. Cheap enough to call from a timer.
    pub fn sweep(&self) {
        self.sweep_at(Instant::now());
    }

    pub fn sweep_at(&self, now: Instant) {
        let window = self.window;
        self.lock()
            .retain(|_, counter| now.saturating_duration_since(counter.start) < window * 2);
    }

    /// The number of keys remembered.
    pub fn len(&self) -> usize {
        self.lock().len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    fn lock(&self) -> MutexGuard<'_, HashMap<K, Counter>> {
        self.table.lock().unwrap_or_else(|error| error.into_inner())
    }

    fn rotate(&self, counter: &mut Counter, now: Instant) {
        let elapsed = now.saturating_duration_since(counter.start);
        if elapsed >= self.window * 2 {
            *counter = Counter {
                start: now,
                current: 0,
                previous: 0,
            };
        } else if elapsed >= self.window {
            counter.start += self.window;
            counter.previous = counter.current;
            counter.current = 0;
        }
    }

    fn make_room(&self, table: &mut HashMap<K, Counter>, now: Instant) {
        let window = self.window;
        table.retain(|_, counter| now.saturating_duration_since(counter.start) < window * 2);
        if table.len() >= self.max_keys {
            // A flood of distinct keys: forget a tenth of them (any ones), so memory stays bounded.
            let doomed: Vec<K> = table
                .keys()
                .take(self.max_keys.div_ceil(10))
                .cloned()
                .collect();
            for key in doomed {
                table.remove(&key);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(base: Instant, seconds: u64) -> Instant {
        base + Duration::from_secs(seconds)
    }

    #[test]
    fn the_limit_holds_within_a_window_and_each_key_has_its_own() {
        let limiter = RateLimiter::new(3, Duration::from_secs(60));
        let now = Instant::now();
        for _ in 0..3 {
            assert!(limiter.check_at(&"a", now).is_ok());
        }
        let refused = limiter.check_at(&"a", now).unwrap_err();
        assert!(refused.retry_after_secs() >= 1 && refused.retry_after <= Duration::from_secs(60));
        assert!(limiter.check_at(&"b", now).is_ok());
    }

    #[test]
    fn the_last_window_fades_out_smoothly() {
        let limiter = RateLimiter::new(10, Duration::from_secs(100));
        let base = Instant::now();
        assert!(limiter.check_n_at(&1, 10, base).is_ok());
        assert!(limiter.check_at(&1, at(base, 50)).is_err());
        // Just into the next window the old window still weighs almost fully ...
        assert!(limiter.check_n_at(&1, 2, at(base, 101)).is_err());
        // ... and half way through it only half.
        assert!(limiter.check_n_at(&1, 5, at(base, 150)).is_ok());
        assert!(limiter.check_at(&1, at(base, 150)).is_err());
        // Two windows of silence forget everything.
        assert!(limiter.check_n_at(&1, 10, at(base, 400)).is_ok());
    }

    #[test]
    fn a_cost_above_the_limit_never_passes() {
        let limiter = RateLimiter::new(5, Duration::from_secs(10));
        assert!(limiter.check_n(&"x", 6).is_err());
        assert!(limiter.check_n(&"x", 5).is_ok());
    }

    #[test]
    fn idle_keys_are_swept_and_the_table_stays_bounded() {
        let limiter = RateLimiter::new(1, Duration::from_secs(10)).with_max_keys(50);
        let base = Instant::now();
        for key in 0..40 {
            assert!(limiter.check_at(&key, base).is_ok());
        }
        assert_eq!(limiter.len(), 40);
        limiter.sweep_at(at(base, 5));
        assert_eq!(limiter.len(), 40);
        limiter.sweep_at(at(base, 25));
        assert!(limiter.is_empty());
        for key in 0..1000 {
            let _ = limiter.check_at(&key, base);
            assert!(limiter.len() <= 50);
        }
    }
}
