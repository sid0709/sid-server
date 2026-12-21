//! Synced records: heads, pull, push with last-writer-wins, wipes, tombstone pruning (protocol 7).

// `push` reaches the account store as `super::accounts`.
use super::accounts;

mod heads;
mod prune;
mod pull;
mod push;
#[cfg(test)]
mod tests;

pub use heads::{Head, head, heads};
pub use prune::{delete_tabs_of, prune_tombstones, wipe, wipe_all};
pub use pull::{PullPage, StoredRecord, all, pull};
pub use push::{Incoming, Outcome, Pushed, push};

/// The collections the server accepts (protocol 7.1).
pub const COLLECTIONS: [&str; 11] = [
    "bookmarks",
    "history",
    "passwords",
    "autofill",
    "settings",
    "tabs",
    "extensions",
    "reading_list",
    "collections",
    "annotations",
    "site_icons",
];

pub fn is_collection(name: &str) -> bool {
    COLLECTIONS.contains(&name)
}

/// What a record costs against the quota besides its payload.
pub const RECORD_OVERHEAD: u64 = 64;
/// The largest payload of one record.
pub const MAX_PAYLOAD: usize = 256 * 1024;
/// The most payload bytes a pull page carries.
pub const PULL_BYTES: usize = 4 * 1024 * 1024;
/// How far ahead of the server's clock a record's `updated_at` may be: one day.
pub const FUTURE_MILLIS: u64 = 24 * 3600 * 1000;
