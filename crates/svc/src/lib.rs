//! Small pieces every Sid service binary (aliases, crash reports, relay) shares, so that the three
//! of them read their configuration, limit rates, check tokens and shut down the same way.
//!
//! Nothing here knows what a service does. Nothing here logs or stores anything personal.

pub mod config;
pub mod ip;
pub mod logging;
pub mod ratelimit;
pub mod secret;
pub mod shutdown;
pub mod time;

#[cfg(feature = "http")]
pub mod http;

#[cfg(feature = "sqlite")]
pub mod db;

/// The SQLite binding every service uses; depend on it through here so that the version is
/// chosen in one place.
#[cfg(feature = "sqlite")]
pub use rusqlite;
