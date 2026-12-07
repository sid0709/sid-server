//! The service's SQLite database: accounts (with the real address, encrypted), aliases (with
//! counters), the people who wrote to an alias (so replies can go back) and per-alias block lists.
//!
//! What is stored, and what is not:
//! - the real address and the address of a correspondent are encrypted (see `crypto`);
//! - an alias label is encrypted (it often says what the alias is for);
//! - mail is never stored: not its text, not its subject, not who wrote when;
//! - a deleted alias keeps only its address (so nobody else is ever given it), with no link to an
//!   account, no label and no contacts.

mod accounts;
mod aliases;
mod blocks;
mod contacts;
mod delivery;
mod housekeeping;

#[cfg(test)]
mod tests;

use std::sync::Arc;

use rusqlite::{Connection, OptionalExtension as _, params};
use serde::Serialize;
use sid_svc::{
    db::{Db, DbError},
    rusqlite,
    secret::random_hex,
};

use crate::{crypto::Vault, names};

pub const MIGRATIONS: &[&str] = &["
CREATE TABLE accounts (
    id TEXT PRIMARY KEY,
    created_at INTEGER NOT NULL,
    email_enc BLOB,
    verified_at INTEGER,
    pending_enc BLOB,
    confirm_hash BLOB,
    confirm_expires INTEGER,
    disabled INTEGER NOT NULL DEFAULT 0
) STRICT;
CREATE UNIQUE INDEX accounts_confirm ON accounts (confirm_hash) WHERE confirm_hash IS NOT NULL;

CREATE TABLE aliases (
    id TEXT PRIMARY KEY,
    account_id TEXT REFERENCES accounts (id) ON DELETE SET NULL,
    local TEXT NOT NULL UNIQUE,
    label_enc BLOB,
    enabled INTEGER NOT NULL DEFAULT 1,
    created_at INTEGER NOT NULL,
    deleted_at INTEGER,
    forwarded INTEGER NOT NULL DEFAULT 0,
    blocked INTEGER NOT NULL DEFAULT 0,
    replied INTEGER NOT NULL DEFAULT 0,
    bounced INTEGER NOT NULL DEFAULT 0,
    bounced_day INTEGER NOT NULL DEFAULT 0,
    bounces_today INTEGER NOT NULL DEFAULT 0,
    complaints INTEGER NOT NULL DEFAULT 0,
    last_forwarded_at INTEGER
) STRICT;
CREATE INDEX aliases_account ON aliases (account_id) WHERE account_id IS NOT NULL;

CREATE TABLE contacts (
    id INTEGER PRIMARY KEY,
    alias_id TEXT NOT NULL REFERENCES aliases (id) ON DELETE CASCADE,
    token TEXT NOT NULL UNIQUE,
    address_enc BLOB NOT NULL,
    address_hash BLOB NOT NULL,
    created_at INTEGER NOT NULL,
    last_used_at INTEGER NOT NULL,
    UNIQUE (alias_id, address_hash)
) STRICT;

CREATE TABLE blocks (
    id INTEGER PRIMARY KEY,
    alias_id TEXT NOT NULL REFERENCES aliases (id) ON DELETE CASCADE,
    kind TEXT NOT NULL CHECK (kind IN ('address', 'domain')),
    hash BLOB NOT NULL,
    pattern_enc BLOB NOT NULL,
    created_at INTEGER NOT NULL,
    UNIQUE (alias_id, kind, hash)
) STRICT;
"];

/// Longest alias label, in characters.
pub const MAX_LABEL: usize = 64;
/// Block-list entries one alias may have.
pub const MAX_BLOCKS: usize = 100;
/// Correspondents remembered per alias (the least recently used go first).
pub const MAX_CONTACTS: i64 = 1000;
/// How long a confirmation link works, in seconds.
pub const CONFIRM_TTL: u64 = 24 * 3600;
/// How long an unused correspondent is remembered, in seconds.
pub const CONTACT_TTL: u64 = 365 * 24 * 3600;

#[derive(Debug, thiserror::Error)]
pub enum StoreError {
    #[error(transparent)]
    Db(#[from] DbError),
    #[error("database error: {0}")]
    Sql(#[from] rusqlite::Error),
}

/// An alias as the API shows it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Alias {
    pub id: String,
    pub address: String,
    pub label: String,
    pub enabled: bool,
    pub created_at: u64,
    pub forwarded: u64,
    pub blocked: u64,
    pub replied: u64,
    pub last_forwarded_at: Option<u64>,
}

/// Where an account's real address stands.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct AddressInfo {
    /// `none`, `pending` (a confirmation mail is out) or `verified`.
    pub state: &'static str,
    /// The verified address with most of it hidden (`m***@example.org`).
    pub verified: Option<String>,
    /// The address waiting for confirmation, hidden the same way.
    pub pending: Option<String>,
}

/// Where a message for an alias goes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Target {
    pub alias_id: String,
    pub local: String,
    pub account_id: String,
    pub real_address: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Route {
    /// No such alias.
    Unknown,
    /// It existed and was deleted: its address stays reserved.
    Deleted,
    /// Switched off by its owner (or by an operator).
    Disabled {
        alias_id: String,
    },
    /// Its owner has not confirmed a real address yet.
    Unverified {
        alias_id: String,
        account_id: String,
    },
    Active(Target),
}

/// Who a reply address (`reply+<token>`) leads to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReplyRoute {
    pub target: Target,
    /// The alias's owner may send, the alias is on.
    pub active: bool,
    /// The correspondent the reply goes to.
    pub contact_address: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Counter {
    Forwarded,
    Blocked,
    Replied,
}

#[derive(Debug, PartialEq, Eq)]
pub enum CreateError {
    LimitReached,
    Store(String),
}

#[derive(Debug, PartialEq, Eq)]
pub enum ConfirmOutcome {
    Confirmed,
    /// Unknown, used or expired.
    Invalid,
}

#[derive(Debug, PartialEq, Eq)]
pub enum BlockError {
    NoSuchAlias,
    TooMany,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Stats {
    pub accounts: u64,
    pub verified_accounts: u64,
    pub aliases: u64,
    pub aliases_enabled: u64,
    pub forwarded: u64,
    pub blocked: u64,
    pub replied: u64,
    pub bounced: u64,
    pub complaints: u64,
}

#[derive(Clone)]
pub struct Store {
    db: Db,
    vault: Arc<Vault>,
    domain: Arc<str>,
}

fn hint(address: &str) -> String {
    match address.split_once('@') {
        Some((local, domain)) => {
            let first: String = local.chars().take(1).collect();
            format!("{first}***@{domain}")
        }
        None => "***".into(),
    }
}

fn to_u64(value: i64) -> u64 {
    u64::try_from(value).unwrap_or(0)
}

fn to_i64(value: u64) -> i64 {
    i64::try_from(value).unwrap_or(i64::MAX)
}

const ALIAS_COLUMNS: &str =
    "id, local, label_enc, enabled, created_at, forwarded, blocked, replied, last_forwarded_at";

impl Store {
    pub fn new(db: Db, vault: Arc<Vault>, domain: &str) -> Self {
        Self {
            db,
            vault,
            domain: domain.into(),
        }
    }

    pub fn open_in_memory(vault: Arc<Vault>, domain: &str) -> Result<Self, StoreError> {
        Ok(Self::new(Db::open_in_memory(MIGRATIONS)?, vault, domain))
    }

    pub fn vault(&self) -> &Vault {
        &self.vault
    }

    async fn with<T: Send + 'static>(
        &self,
        work: impl FnOnce(&mut Connection, &Vault, &str) -> Result<T, rusqlite::Error> + Send + 'static,
    ) -> Result<T, StoreError> {
        let vault = Arc::clone(&self.vault);
        let domain = Arc::clone(&self.domain);
        Ok(self
            .db
            .run(move |conn| work(conn, &vault, &domain))
            .await??)
    }

    fn alias_from_row(
        row: &rusqlite::Row<'_>,
        vault: &Vault,
        domain: &str,
    ) -> Result<Alias, rusqlite::Error> {
        let id: String = row.get(0)?;
        let local: String = row.get(1)?;
        let label_enc: Option<Vec<u8>> = row.get(2)?;
        let label = label_enc
            .and_then(|sealed| vault.open_text("label", &id, &sealed))
            .unwrap_or_default();
        Ok(Alias {
            address: format!("{local}@{domain}"),
            label,
            enabled: row.get::<_, i64>(3)? != 0,
            created_at: to_u64(row.get(4)?),
            forwarded: to_u64(row.get(5)?),
            blocked: to_u64(row.get(6)?),
            replied: to_u64(row.get(7)?),
            last_forwarded_at: row.get::<_, Option<i64>>(8)?.map(to_u64),
            id,
        })
    }
}
