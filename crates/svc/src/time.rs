//! The clock, in the one form every service needs.

use std::time::{SystemTime, UNIX_EPOCH};

/// Seconds since the Unix epoch (zero if the clock is set before it).
pub fn unix_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_secs())
}

/// Milliseconds since the Unix epoch.
pub fn unix_now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| {
            u64::try_from(elapsed.as_millis()).unwrap_or(u64::MAX)
        })
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_clock_is_after_2024() {
        assert!(super::unix_now() > 1_700_000_000);
        assert!(super::unix_now_ms() / 1000 >= super::unix_now() - 1);
    }
}
