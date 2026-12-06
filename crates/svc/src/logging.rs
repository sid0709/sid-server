//! Structured logs on standard error. The level comes from `SID_LOG` (default `info`, any
//! `tracing` filter works); `SID_LOG_FORMAT=json` switches to one JSON object per line.
//!
//! Services log events and counts. They never log addresses, destinations or contents.

use tracing_subscriber::EnvFilter;

/// What is logged when `SID_LOG` is not set. The minidump parser warns once per odd module in a
/// dump, and a hostile dump can have tens of thousands: only its errors are wanted.
const DEFAULT_FILTER: &str = "info,minidump=error,minidump_common=error";

/// Starts logging. Calling it twice is harmless (the first call wins).
pub fn init() {
    use std::io::IsTerminal as _;
    let filter = std::env::var("SID_LOG")
        .ok()
        .and_then(|text| EnvFilter::try_new(text).ok())
        .unwrap_or_else(|| EnvFilter::new(DEFAULT_FILTER));
    let json = std::env::var("SID_LOG_FORMAT").is_ok_and(|text| text.eq_ignore_ascii_case("json"));
    let builder = tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_writer(std::io::stderr)
        .with_ansi(std::io::stderr().is_terminal())
        .with_target(false);
    let _ = if json {
        builder.json().try_init()
    } else {
        builder.try_init()
    };
}
