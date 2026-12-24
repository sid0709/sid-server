//! Every SQL statement of the service. Handlers call these functions; nothing else touches the database.
//!
//! Times are Unix seconds, `updated_at` of records is Unix milliseconds, byte strings are blobs. Counts and ids
//! cross the SQLite boundary as `i64`; the `u64` helpers below make that conversion in one place.

pub mod accounts;
pub mod deletions;
pub mod devices;
pub mod identities;
pub mod inbox;
pub mod joins;
pub mod key_copies;
pub mod provider_tokens;
pub mod records;
pub mod tokens;

/// A `u64` as SQLite's `i64` (values here never come near the limit).
pub(crate) fn db_int(value: u64) -> i64 {
    i64::try_from(value).unwrap_or(i64::MAX)
}

/// The inverse; a negative value (never written) reads as 0.
pub(crate) fn from_db(value: i64) -> u64 {
    u64::try_from(value).unwrap_or(0)
}
