//! The service's SQLite database: accounts (with the real address, encrypted), aliases (with
//! counters), the people who wrote to an alias (so replies can go back) and per-alias block lists.
//!
//! What is stored, and what is not:
//! - the real address and the address of a correspondent are encrypted (see `crypto`);
//! - an alias label is encrypted (it often says what the alias is for);
//! - mail is never stored: not its text, not its subject, not who wrote when;
//! - a deleted alias keeps only its address (so nobody else is ever given it), with no link to an
//!   account, no label and no contacts.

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

    // ---- accounts and the real address -------------------------------------------------------

    /// Makes sure the account has a row (accounts are created by their first request).
    pub async fn ensure_account(&self, account: &str, now: u64) -> Result<(), StoreError> {
        let account = account.to_owned();
        self.with(move |conn, _, _| {
            conn.execute(
                "INSERT OR IGNORE INTO accounts (id, created_at) VALUES (?1, ?2)",
                params![account, to_i64(now)],
            )
            .map(|_| ())
        })
        .await
    }

    pub async fn address_info(&self, account: &str) -> Result<AddressInfo, StoreError> {
        let account = account.to_owned();
        self.with(move |conn, vault, _| {
            type Sealed = Option<Vec<u8>>;
            let row: Option<(Sealed, Sealed)> = conn
                .query_row(
                    "SELECT email_enc, pending_enc FROM accounts WHERE id = ?1",
                    params![account],
                    |row| Ok((row.get(0)?, row.get(1)?)),
                )
                .optional()?;
            let (verified, pending) = row.unwrap_or((None, None));
            let open = |sealed: Option<Vec<u8>>| {
                sealed
                    .and_then(|sealed| vault.open_text("email", &account, &sealed))
                    .map(|address| hint(&address))
            };
            let (verified, pending) = (open(verified), open(pending));
            Ok(AddressInfo {
                state: if verified.is_some() {
                    "verified"
                } else if pending.is_some() {
                    "pending"
                } else {
                    "none"
                },
                verified,
                pending,
            })
        })
        .await
    }

    /// The address waiting for confirmation, in full (for sending the link again).
    pub async fn pending_address(&self, account: &str) -> Result<Option<String>, StoreError> {
        let account = account.to_owned();
        self.with(move |conn, vault, _| {
            let sealed: Option<Option<Vec<u8>>> = conn
                .query_row(
                    "SELECT pending_enc FROM accounts WHERE id = ?1",
                    params![account],
                    |row| row.get(0),
                )
                .optional()?;
            Ok(sealed
                .flatten()
                .and_then(|sealed| vault.open_text("email", &account, &sealed)))
        })
        .await
    }

    /// Starts confirming `email` for the account: `token_hash` is the hash of the token that went
    /// into the link. A verified address keeps working until the new one is confirmed.
    pub async fn set_pending_address(
        &self,
        account: &str,
        email: &str,
        token_hash: [u8; 32],
        now: u64,
    ) -> Result<(), StoreError> {
        let (account, email) = (account.to_owned(), email.to_owned());
        self.with(move |conn, vault, _| {
            conn.execute(
                "INSERT OR IGNORE INTO accounts (id, created_at) VALUES (?1, ?2)",
                params![account, to_i64(now)],
            )?;
            conn.execute(
                "UPDATE accounts SET pending_enc = ?2, confirm_hash = ?3, confirm_expires = ?4 WHERE id = ?1",
                params![
                    account,
                    vault.seal_text("email", &account, &email),
                    token_hash.to_vec(),
                    to_i64(now + CONFIRM_TTL)
                ],
            )
            .map(|_| ())
        })
        .await
    }

    /// Completes a confirmation. The token is single-use.
    pub async fn confirm_address(
        &self,
        token_hash: [u8; 32],
        now: u64,
    ) -> Result<ConfirmOutcome, StoreError> {
        self.with(move |conn, _, _| {
            let found: Option<(String, i64)> = conn
                .query_row(
                    "SELECT id, confirm_expires FROM accounts WHERE confirm_hash = ?1 AND pending_enc IS NOT NULL",
                    params![token_hash.to_vec()],
                    |row| Ok((row.get(0)?, row.get(1)?)),
                )
                .optional()?;
            let Some((account, expires)) = found else {
                return Ok(ConfirmOutcome::Invalid);
            };
            if to_u64(expires) <= now {
                conn.execute(
                    "UPDATE accounts SET pending_enc = NULL, confirm_hash = NULL, confirm_expires = NULL WHERE id = ?1",
                    params![account],
                )?;
                return Ok(ConfirmOutcome::Invalid);
            }
            conn.execute(
                "UPDATE accounts SET email_enc = pending_enc, verified_at = ?2, pending_enc = NULL, confirm_hash = NULL, confirm_expires = NULL WHERE id = ?1",
                params![account, to_i64(now)],
            )?;
            Ok(ConfirmOutcome::Confirmed)
        })
        .await
    }

    /// Everything of the account goes: the real address, contacts, blocks, the labels; the aliases
    /// stay behind as reserved addresses with no owner.
    pub async fn delete_account(&self, account: &str, now: u64) -> Result<(), StoreError> {
        let account = account.to_owned();
        self.with(move |conn, _, _| {
            let tx = conn.transaction()?;
            tx.execute(
                "DELETE FROM contacts WHERE alias_id IN (SELECT id FROM aliases WHERE account_id = ?1)",
                params![account],
            )?;
            tx.execute(
                "DELETE FROM blocks WHERE alias_id IN (SELECT id FROM aliases WHERE account_id = ?1)",
                params![account],
            )?;
            tx.execute(
                "UPDATE aliases SET enabled = 0, label_enc = NULL, account_id = NULL, deleted_at = COALESCE(deleted_at, ?2) WHERE account_id = ?1",
                params![account, to_i64(now)],
            )?;
            tx.execute("DELETE FROM accounts WHERE id = ?1", params![account])?;
            tx.commit()
        })
        .await
    }

    /// Stops all forwarding for an account (an operator's tool against abuse).
    pub async fn set_account_disabled(
        &self,
        account: &str,
        disabled: bool,
    ) -> Result<bool, StoreError> {
        let account = account.to_owned();
        self.with(move |conn, _, _| {
            conn.execute(
                "UPDATE accounts SET disabled = ?2 WHERE id = ?1",
                params![account, i64::from(disabled)],
            )
            .map(|changed| changed > 0)
        })
        .await
    }

    // ---- aliases -----------------------------------------------------------------------------

    pub async fn list_aliases(&self, account: &str) -> Result<Vec<Alias>, StoreError> {
        let account = account.to_owned();
        self.with(move |conn, vault, domain| {
            let mut statement = conn.prepare(&format!(
                "SELECT {ALIAS_COLUMNS} FROM aliases WHERE account_id = ?1 AND deleted_at IS NULL ORDER BY created_at DESC, id"
            ))?;
            statement
                .query_map(params![account], |row| Self::alias_from_row(row, vault, domain))?
                .collect()
        })
        .await
    }

    pub async fn get_alias(&self, account: &str, id: &str) -> Result<Option<Alias>, StoreError> {
        let (account, id) = (account.to_owned(), id.to_owned());
        self.with(move |conn, vault, domain| {
            conn.query_row(
                &format!(
                    "SELECT {ALIAS_COLUMNS} FROM aliases WHERE id = ?1 AND account_id = ?2 AND deleted_at IS NULL"
                ),
                params![id, account],
                |row| Self::alias_from_row(row, vault, domain),
            )
            .optional()
        })
        .await
    }

    /// A new alias with a random readable address, unless the account is at its limit.
    pub async fn create_alias(
        &self,
        account: &str,
        label: &str,
        max_aliases: usize,
        now: u64,
    ) -> Result<Alias, CreateError> {
        let (account, label) = (account.to_owned(), label.to_owned());
        let result = self
            .with(move |conn, vault, domain| {
                let tx = conn.transaction()?;
                tx.execute(
                    "INSERT OR IGNORE INTO accounts (id, created_at) VALUES (?1, ?2)",
                    params![account, to_i64(now)],
                )?;
                let count: i64 = tx.query_row(
                    "SELECT COUNT(*) FROM aliases WHERE account_id = ?1 AND deleted_at IS NULL",
                    params![account],
                    |row| row.get(0),
                )?;
                if usize::try_from(count).unwrap_or(usize::MAX) >= max_aliases {
                    return Ok(Err(CreateError::LimitReached));
                }
                let id = format!("al_{}", random_hex(8));
                for _ in 0..8 {
                    let local = names::random_local();
                    let inserted = tx.execute(
                        "INSERT INTO aliases (id, account_id, local, label_enc, created_at) VALUES (?1, ?2, ?3, ?4, ?5) ON CONFLICT (local) DO NOTHING",
                        params![
                            id,
                            account,
                            local,
                            (!label.is_empty()).then(|| vault.seal_text("label", &id, &label)),
                            to_i64(now)
                        ],
                    )?;
                    if inserted == 1 {
                        tx.commit()?;
                        return Ok(Ok(Alias {
                            id,
                            address: format!("{local}@{domain}"),
                            label,
                            enabled: true,
                            created_at: now,
                            forwarded: 0,
                            blocked: 0,
                            replied: 0,
                            last_forwarded_at: None,
                        }));
                    }
                }
                Ok(Err(CreateError::Store("no free address".into())))
            })
            .await;
        match result {
            Ok(outcome) => outcome,
            Err(error) => Err(CreateError::Store(error.to_string())),
        }
    }

    /// Turns an alias on or off and/or renames it. `None` when the account has no such alias.
    pub async fn update_alias(
        &self,
        account: &str,
        id: &str,
        enabled: Option<bool>,
        label: Option<String>,
    ) -> Result<Option<Alias>, StoreError> {
        let (account, id) = (account.to_owned(), id.to_owned());
        self.with(move |conn, vault, domain| {
            let tx = conn.transaction()?;
            let owned: Option<i64> = tx
                .query_row(
                    "SELECT 1 FROM aliases WHERE id = ?1 AND account_id = ?2 AND deleted_at IS NULL",
                    params![id, account],
                    |row| row.get(0),
                )
                .optional()?;
            if owned.is_none() {
                return Ok(None);
            }
            if let Some(enabled) = enabled {
                tx.execute(
                    "UPDATE aliases SET enabled = ?2 WHERE id = ?1",
                    params![id, i64::from(enabled)],
                )?;
            }
            if let Some(label) = label {
                tx.execute(
                    "UPDATE aliases SET label_enc = ?2 WHERE id = ?1",
                    params![
                        id,
                        (!label.is_empty()).then(|| vault.seal_text("label", &id, &label))
                    ],
                )?;
            }
            let alias = tx.query_row(
                &format!("SELECT {ALIAS_COLUMNS} FROM aliases WHERE id = ?1"),
                params![id],
                |row| Self::alias_from_row(row, vault, domain),
            )?;
            tx.commit()?;
            Ok(Some(alias))
        })
        .await
    }

    /// Deletes an alias. Its address stays reserved. False when the account has no such alias.
    pub async fn delete_alias(
        &self,
        account: &str,
        id: &str,
        now: u64,
    ) -> Result<bool, StoreError> {
        let (account, id) = (account.to_owned(), id.to_owned());
        self.with(move |conn, _, _| {
            let tx = conn.transaction()?;
            let changed = tx.execute(
                "UPDATE aliases SET enabled = 0, label_enc = NULL, account_id = NULL, deleted_at = ?3 WHERE id = ?1 AND account_id = ?2 AND deleted_at IS NULL",
                params![id, account, to_i64(now)],
            )?;
            if changed > 0 {
                tx.execute("DELETE FROM contacts WHERE alias_id = ?1", params![id])?;
                tx.execute("DELETE FROM blocks WHERE alias_id = ?1", params![id])?;
            }
            tx.commit()?;
            Ok(changed > 0)
        })
        .await
    }

    // ---- delivery ----------------------------------------------------------------------------

    /// What to do with a message for `local@domain`.
    pub async fn route(&self, local: &str) -> Result<Route, StoreError> {
        let local = local.to_ascii_lowercase();
        self.with(move |conn, vault, _| {
            let row: Option<(String, Option<String>, i64, Option<i64>)> = conn
                .query_row(
                    "SELECT id, account_id, enabled, deleted_at FROM aliases WHERE local = ?1",
                    params![local],
                    |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
                )
                .optional()?;
            let Some((alias_id, account_id, enabled, deleted_at)) = row else {
                return Ok(Route::Unknown);
            };
            let Some(account_id) = account_id.filter(|_| deleted_at.is_none()) else {
                return Ok(Route::Deleted);
            };
            let (email_enc, account_disabled): (Option<Vec<u8>>, i64) = conn.query_row(
                "SELECT email_enc, disabled FROM accounts WHERE id = ?1",
                params![account_id],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )?;
            if enabled == 0 || account_disabled != 0 {
                return Ok(Route::Disabled { alias_id });
            }
            let real = email_enc.and_then(|sealed| vault.open_text("email", &account_id, &sealed));
            Ok(match real {
                Some(real_address) => Route::Active(Target {
                    alias_id,
                    local,
                    account_id,
                    real_address,
                }),
                None => Route::Unverified {
                    alias_id,
                    account_id,
                },
            })
        })
        .await
    }

    pub async fn bump(&self, alias_id: &str, counter: Counter, now: u64) -> Result<(), StoreError> {
        let alias_id = alias_id.to_owned();
        self.with(move |conn, _, _| {
            let sql = match counter {
                Counter::Forwarded => {
                    "UPDATE aliases SET forwarded = forwarded + 1, last_forwarded_at = ?2 WHERE id = ?1"
                }
                Counter::Blocked => {
                    "UPDATE aliases SET blocked = blocked + 1 WHERE id = ?1 AND ?2 >= 0"
                }
                Counter::Replied => {
                    "UPDATE aliases SET replied = replied + 1, last_forwarded_at = ?2 WHERE id = ?1"
                }
            };
            conn.execute(sql, params![alias_id, to_i64(now)]).map(|_| ())
        })
        .await
    }

    /// Records a bounce of a message sent for the alias. Returns true when the alias has now
    /// bounced `limit` times today and was switched off.
    pub async fn record_bounce(
        &self,
        alias_id: &str,
        now: u64,
        limit: u32,
    ) -> Result<bool, StoreError> {
        let alias_id = alias_id.to_owned();
        let day = to_i64(now / 86_400);
        self.with(move |conn, _, _| {
            let today: Option<i64> = conn
                .query_row(
                    "UPDATE aliases SET bounced = bounced + 1, bounces_today = CASE WHEN bounced_day = ?2 THEN bounces_today + 1 ELSE 1 END, bounced_day = ?2 WHERE id = ?1 AND deleted_at IS NULL RETURNING bounces_today",
                    params![alias_id, day],
                    |row| row.get(0),
                )
                .optional()?;
            let Some(today) = today else { return Ok(false) };
            if limit > 0 && today >= i64::from(limit) {
                conn.execute("UPDATE aliases SET enabled = 0 WHERE id = ?1", params![alias_id])?;
                return Ok(true);
            }
            Ok(false)
        })
        .await
    }

    /// Records a complaint about the alias at `local`. Returns the alias id and whether the alias
    /// was switched off by it, or `None` for an address that is not a live alias.
    pub async fn record_complaint(
        &self,
        local: &str,
        limit: u32,
    ) -> Result<Option<(String, bool)>, StoreError> {
        let local = local.to_ascii_lowercase();
        self.with(move |conn, _, _| {
            let row: Option<(String, i64)> = conn
                .query_row(
                    "UPDATE aliases SET complaints = complaints + 1 WHERE local = ?1 AND deleted_at IS NULL RETURNING id, complaints",
                    params![local],
                    |row| Ok((row.get(0)?, row.get(1)?)),
                )
                .optional()?;
            let Some((id, complaints)) = row else { return Ok(None) };
            let switched_off = complaints >= i64::from(limit.max(1));
            if switched_off {
                conn.execute("UPDATE aliases SET enabled = 0 WHERE id = ?1", params![id])?;
            }
            Ok(Some((id, switched_off)))
        })
        .await
    }

    /// Like [`Store::record_complaint`], for a report that names the alias by its id (a feedback
    /// report that came back to a bounce address). True when the alias was switched off by it.
    pub async fn record_complaint_by_id(
        &self,
        alias_id: &str,
        limit: u32,
    ) -> Result<bool, StoreError> {
        let alias_id = alias_id.to_owned();
        self.with(move |conn, _, _| {
            let complaints: Option<i64> = conn
                .query_row(
                    "UPDATE aliases SET complaints = complaints + 1 WHERE id = ?1 AND deleted_at IS NULL RETURNING complaints",
                    params![alias_id],
                    |row| row.get(0),
                )
                .optional()?;
            let Some(complaints) = complaints else {
                return Ok(false);
            };
            let switched_off = complaints >= i64::from(limit.max(1));
            if switched_off {
                conn.execute("UPDATE aliases SET enabled = 0 WHERE id = ?1", params![alias_id])?;
            }
            Ok(switched_off)
        })
        .await
    }

    // ---- correspondents (reply addresses) ----------------------------------------------------

    /// The token of the reply address for `address` writing to the alias, made on first use.
    pub async fn contact_token(
        &self,
        alias_id: &str,
        address: &str,
        now: u64,
    ) -> Result<String, StoreError> {
        let (alias_id, address) = (alias_id.to_owned(), address.to_ascii_lowercase());
        self.with(move |conn, vault, _| {
            let hash = vault.hash("contact", address.as_bytes());
            let tx = conn.transaction()?;
            let existing: Option<String> = tx
                .query_row(
                    "SELECT token FROM contacts WHERE alias_id = ?1 AND address_hash = ?2",
                    params![alias_id, hash],
                    |row| row.get(0),
                )
                .optional()?;
            if let Some(token) = existing {
                tx.execute(
                    "UPDATE contacts SET last_used_at = ?3 WHERE alias_id = ?1 AND address_hash = ?2",
                    params![alias_id, hash, to_i64(now)],
                )?;
                tx.commit()?;
                return Ok(token);
            }
            let count: i64 = tx.query_row(
                "SELECT COUNT(*) FROM contacts WHERE alias_id = ?1",
                params![alias_id],
                |row| row.get(0),
            )?;
            if count >= MAX_CONTACTS {
                tx.execute(
                    "DELETE FROM contacts WHERE id = (SELECT id FROM contacts WHERE alias_id = ?1 ORDER BY last_used_at LIMIT 1)",
                    params![alias_id],
                )?;
            }
            let token = random_hex(12);
            tx.execute(
                "INSERT INTO contacts (alias_id, token, address_enc, address_hash, created_at, last_used_at) VALUES (?1, ?2, ?3, ?4, ?5, ?5)",
                params![
                    alias_id,
                    token,
                    vault.seal_text("contact", &alias_id, &address),
                    hash,
                    to_i64(now)
                ],
            )?;
            tx.commit()?;
            Ok(token)
        })
        .await
    }

    /// Who a reply address leads to, and the alias's owner's real address.
    pub async fn reply_route(
        &self,
        token: &str,
        now: u64,
    ) -> Result<Option<ReplyRoute>, StoreError> {
        let token = token.to_ascii_lowercase();
        self.with(move |conn, vault, _| {
            type ContactRow = (String, String, Vec<u8>, Option<String>, i64, Option<i64>);
            let row: Option<ContactRow> = conn
                .query_row(
                    "SELECT a.id, a.local, c.address_enc, a.account_id, a.enabled, a.deleted_at FROM contacts c JOIN aliases a ON a.id = c.alias_id WHERE c.token = ?1",
                    params![token],
                    |row| {
                        Ok((
                            row.get(0)?,
                            row.get(1)?,
                            row.get(2)?,
                            row.get(3)?,
                            row.get(4)?,
                            row.get(5)?,
                        ))
                    },
                )
                .optional()?;
            let Some((alias_id, local, address_enc, Some(account_id), enabled, None)) = row else {
                return Ok(None);
            };
            let Some(contact_address) = vault.open_text("contact", &alias_id, &address_enc) else {
                return Ok(None);
            };
            let (email_enc, disabled): (Option<Vec<u8>>, i64) = conn.query_row(
                "SELECT email_enc, disabled FROM accounts WHERE id = ?1",
                params![account_id],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )?;
            let Some(real_address) =
                email_enc.and_then(|sealed| vault.open_text("email", &account_id, &sealed))
            else {
                return Ok(None);
            };
            conn.execute(
                "UPDATE contacts SET last_used_at = ?2 WHERE token = ?1",
                params![token, to_i64(now)],
            )?;
            Ok(Some(ReplyRoute {
                target: Target {
                    alias_id,
                    local,
                    account_id,
                    real_address,
                },
                active: enabled != 0 && disabled == 0,
                contact_address,
            }))
        })
        .await
    }

    // ---- per-alias block lists ---------------------------------------------------------------

    /// Whether `sender` is blocked for the alias (by its address or by its domain).
    pub async fn is_blocked(&self, alias_id: &str, sender: &str) -> Result<bool, StoreError> {
        let (alias_id, sender) = (alias_id.to_owned(), sender.to_ascii_lowercase());
        self.with(move |conn, vault, _| {
            let domain = sender.rsplit_once('@').map_or("", |(_, domain)| domain);
            let found: Option<i64> = conn
                .query_row(
                    "SELECT 1 FROM blocks WHERE alias_id = ?1 AND ((kind = 'address' AND hash = ?2) OR (kind = 'domain' AND hash = ?3)) LIMIT 1",
                    params![
                        alias_id,
                        vault.hash("block-address", sender.as_bytes()),
                        vault.hash("block-domain", domain.as_bytes())
                    ],
                    |row| row.get(0),
                )
                .optional()?;
            Ok(found.is_some())
        })
        .await
    }

    /// Blocks `pattern` (`user@host` or `@host`) for an alias of the account.
    pub async fn add_block(
        &self,
        account: &str,
        alias_id: &str,
        pattern: &str,
        now: u64,
    ) -> Result<Result<(), BlockError>, StoreError> {
        let (account, alias_id, pattern) = (
            account.to_owned(),
            alias_id.to_owned(),
            pattern.to_ascii_lowercase(),
        );
        self.with(move |conn, vault, _| {
            let tx = conn.transaction()?;
            let owned: Option<i64> = tx
                .query_row(
                    "SELECT 1 FROM aliases WHERE id = ?1 AND account_id = ?2 AND deleted_at IS NULL",
                    params![alias_id, account],
                    |row| row.get(0),
                )
                .optional()?;
            if owned.is_none() {
                return Ok(Err(BlockError::NoSuchAlias));
            }
            let count: i64 = tx.query_row(
                "SELECT COUNT(*) FROM blocks WHERE alias_id = ?1",
                params![alias_id],
                |row| row.get(0),
            )?;
            if usize::try_from(count).unwrap_or(usize::MAX) >= MAX_BLOCKS {
                return Ok(Err(BlockError::TooMany));
            }
            let (kind, key) = match pattern.strip_prefix('@') {
                Some(domain) => ("domain", domain.to_owned()),
                None => ("address", pattern.clone()),
            };
            tx.execute(
                "INSERT OR IGNORE INTO blocks (alias_id, kind, hash, pattern_enc, created_at) VALUES (?1, ?2, ?3, ?4, ?5)",
                params![
                    alias_id,
                    kind,
                    vault.hash(&format!("block-{kind}"), key.as_bytes()),
                    vault.seal_text("block", &alias_id, &pattern),
                    to_i64(now)
                ],
            )?;
            tx.commit()?;
            Ok(Ok(()))
        })
        .await
    }

    /// The block list of an alias of the account (`None` when it has no such alias).
    pub async fn list_blocks(
        &self,
        account: &str,
        alias_id: &str,
    ) -> Result<Option<Vec<(i64, String)>>, StoreError> {
        let (account, alias_id) = (account.to_owned(), alias_id.to_owned());
        self.with(move |conn, vault, _| {
            let owned: Option<i64> = conn
                .query_row(
                    "SELECT 1 FROM aliases WHERE id = ?1 AND account_id = ?2 AND deleted_at IS NULL",
                    params![alias_id, account],
                    |row| row.get(0),
                )
                .optional()?;
            if owned.is_none() {
                return Ok(None);
            }
            let mut statement =
                conn.prepare("SELECT id, pattern_enc FROM blocks WHERE alias_id = ?1 ORDER BY id")?;
            let rows = statement
                .query_map(params![alias_id], |row| {
                    Ok((row.get::<_, i64>(0)?, row.get::<_, Vec<u8>>(1)?))
                })?
                .collect::<Result<Vec<_>, _>>()?;
            Ok(Some(
                rows.into_iter()
                    .filter_map(|(id, sealed)| {
                        vault.open_text("block", &alias_id, &sealed).map(|text| (id, text))
                    })
                    .collect(),
            ))
        })
        .await
    }

    pub async fn delete_block(
        &self,
        account: &str,
        alias_id: &str,
        block_id: i64,
    ) -> Result<bool, StoreError> {
        let (account, alias_id) = (account.to_owned(), alias_id.to_owned());
        self.with(move |conn, _, _| {
            conn.execute(
                "DELETE FROM blocks WHERE id = ?3 AND alias_id = ?1 AND alias_id IN (SELECT id FROM aliases WHERE id = ?1 AND account_id = ?2)",
                params![alias_id, account, block_id],
            )
            .map(|changed| changed > 0)
        })
        .await
    }

    // ---- housekeeping ------------------------------------------------------------------------

    /// Forgets confirmations that ran out and correspondents nobody has used for a year.
    /// Returns how many of each.
    pub async fn purge(&self, now: u64) -> Result<(usize, usize), StoreError> {
        self.with(move |conn, _, _| {
            let confirmations = conn.execute(
                "UPDATE accounts SET pending_enc = NULL, confirm_hash = NULL, confirm_expires = NULL WHERE confirm_expires IS NOT NULL AND confirm_expires <= ?1",
                params![to_i64(now)],
            )?;
            let contacts = conn.execute(
                "DELETE FROM contacts WHERE last_used_at < ?1",
                params![to_i64(now.saturating_sub(CONTACT_TTL))],
            )?;
            Ok((confirmations, contacts))
        })
        .await
    }

    /// Totals for the operator. No personal data.
    pub async fn stats(&self) -> Result<Stats, StoreError> {
        self.with(|conn, _, _| {
            let one = |sql: &str| -> Result<u64, rusqlite::Error> {
                conn.query_row(sql, [], |row| row.get::<_, i64>(0))
                    .map(to_u64)
            };
            Ok(Stats {
                accounts: one("SELECT COUNT(*) FROM accounts")?,
                verified_accounts: one(
                    "SELECT COUNT(*) FROM accounts WHERE email_enc IS NOT NULL",
                )?,
                aliases: one("SELECT COUNT(*) FROM aliases WHERE deleted_at IS NULL")?,
                aliases_enabled: one(
                    "SELECT COUNT(*) FROM aliases WHERE deleted_at IS NULL AND enabled = 1",
                )?,
                forwarded: one("SELECT COALESCE(SUM(forwarded), 0) FROM aliases")?,
                blocked: one("SELECT COALESCE(SUM(blocked), 0) FROM aliases")?,
                replied: one("SELECT COALESCE(SUM(replied), 0) FROM aliases")?,
                bounced: one("SELECT COALESCE(SUM(bounced), 0) FROM aliases")?,
                complaints: one("SELECT COALESCE(SUM(complaints), 0) FROM aliases")?,
            })
        })
        .await
    }

    /// Runs `work` against the raw connection (for tests that look at the file).
    #[cfg(test)]
    pub async fn raw<T: Send + 'static>(
        &self,
        work: impl FnOnce(&mut Connection) -> T + Send + 'static,
    ) -> T {
        self.db.run(work).await.unwrap()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::crypto::sha256;

    const NOW: u64 = 1_800_000_000;

    fn store() -> Store {
        Store::open_in_memory(Arc::new(Vault::new(&[3; 32])), "alias.test").unwrap()
    }

    async fn verified(store: &Store, account: &str, email: &str) {
        let hash = sha256(format!("token-{account}").as_bytes());
        store
            .set_pending_address(account, email, hash, NOW)
            .await
            .unwrap();
        assert_eq!(
            store.confirm_address(hash, NOW + 5).await.unwrap(),
            ConfirmOutcome::Confirmed
        );
    }

    fn local_of(alias: &Alias) -> String {
        alias.address.split('@').next().unwrap().to_owned()
    }

    #[tokio::test]
    async fn the_confirmation_flow_verifies_once_and_expires() {
        let store = store();
        assert_eq!(store.address_info("a").await.unwrap().state, "none");
        let hash = sha256(b"t1");
        store
            .set_pending_address("a", "me@example.org", hash, NOW)
            .await
            .unwrap();
        let info = store.address_info("a").await.unwrap();
        assert_eq!(
            (info.state, info.pending.as_deref()),
            ("pending", Some("m***@example.org"))
        );
        assert_eq!(
            store.confirm_address(sha256(b"other"), NOW).await.unwrap(),
            ConfirmOutcome::Invalid
        );
        assert_eq!(
            store.confirm_address(hash, NOW + 10).await.unwrap(),
            ConfirmOutcome::Confirmed
        );
        // The token works once.
        assert_eq!(
            store.confirm_address(hash, NOW + 11).await.unwrap(),
            ConfirmOutcome::Invalid
        );
        let info = store.address_info("a").await.unwrap();
        assert_eq!(
            (info.state, info.verified.as_deref()),
            ("verified", Some("m***@example.org"))
        );

        // A new address waits; the old one keeps working until it is confirmed, and a late link is dead.
        let hash2 = sha256(b"t2");
        store
            .set_pending_address("a", "new@example.org", hash2, NOW + 100)
            .await
            .unwrap();
        let info = store.address_info("a").await.unwrap();
        assert_eq!(info.state, "verified");
        assert_eq!(info.pending.as_deref(), Some("n***@example.org"));
        assert_eq!(
            store
                .confirm_address(hash2, NOW + 100 + CONFIRM_TTL)
                .await
                .unwrap(),
            ConfirmOutcome::Invalid
        );
        assert_eq!(store.address_info("a").await.unwrap().pending, None);
    }

    #[tokio::test]
    async fn the_real_address_is_encrypted_in_the_file() {
        let store = store();
        verified(&store, "a", "secret.person@example.org").await;
        let dump = store
            .raw(|conn| {
                let mut all = Vec::new();
                for table in ["accounts", "aliases", "contacts", "blocks"] {
                    let mut statement = conn.prepare(&format!("SELECT * FROM {table}")).unwrap();
                    let columns = statement.column_count();
                    let mut rows = statement.query([]).unwrap();
                    while let Some(row) = rows.next().unwrap() {
                        for column in 0..columns {
                            match row.get_ref(column).unwrap() {
                                rusqlite::types::ValueRef::Blob(bytes) => {
                                    all.extend_from_slice(bytes)
                                }
                                rusqlite::types::ValueRef::Text(bytes) => {
                                    all.extend_from_slice(bytes)
                                }
                                _ => {}
                            }
                        }
                    }
                }
                all
            })
            .await;
        let text = String::from_utf8_lossy(&dump);
        assert!(!text.contains("secret.person"));
        assert!(!text.contains("example.org"));
    }

    #[tokio::test]
    async fn aliases_are_created_listed_renamed_switched_and_deleted() {
        let store = store();
        let first = store.create_alias("a", "Shopping", 3, NOW).await.unwrap();
        assert!(first.address.ends_with("@alias.test"));
        assert!(first.enabled && first.label == "Shopping");
        store.create_alias("a", "", 3, NOW + 1).await.unwrap();
        store.create_alias("a", "", 3, NOW + 2).await.unwrap();
        // The cap counts live aliases.
        assert_eq!(
            store.create_alias("a", "", 3, NOW + 3).await,
            Err(CreateError::LimitReached)
        );
        assert_eq!(store.list_aliases("a").await.unwrap().len(), 3);
        assert!(store.list_aliases("b").await.unwrap().is_empty());

        let updated = store
            .update_alias("a", &first.id, Some(false), Some("Shops".into()))
            .await
            .unwrap()
            .unwrap();
        assert!(!updated.enabled);
        assert_eq!(updated.label, "Shops");
        // Another account cannot touch it.
        assert!(
            store
                .update_alias("b", &first.id, Some(true), None)
                .await
                .unwrap()
                .is_none()
        );
        assert!(!store.delete_alias("b", &first.id, NOW).await.unwrap());

        assert!(store.delete_alias("a", &first.id, NOW + 10).await.unwrap());
        assert!(!store.delete_alias("a", &first.id, NOW + 11).await.unwrap());
        assert_eq!(store.list_aliases("a").await.unwrap().len(), 2);
        // Room for a new one now, and the deleted address stays reserved and answers "deleted".
        store.create_alias("a", "", 3, NOW + 12).await.unwrap();
        assert_eq!(
            store.route(&local_of(&first)).await.unwrap(),
            Route::Deleted
        );
    }

    #[tokio::test]
    async fn routing_tells_unknown_deleted_disabled_unverified_and_active_apart() {
        let store = store();
        assert_eq!(store.route("nobody").await.unwrap(), Route::Unknown);
        let alias = store.create_alias("a", "", 5, NOW).await.unwrap();
        let local = local_of(&alias);
        assert!(matches!(
            store.route(&local).await.unwrap(),
            Route::Unverified { .. }
        ));
        verified(&store, "a", "me@example.org").await;
        match store.route(&local.to_ascii_uppercase()).await.unwrap() {
            Route::Active(target) => {
                assert_eq!(target.real_address, "me@example.org");
                assert_eq!(target.account_id, "a");
                assert_eq!(target.alias_id, alias.id);
            }
            other => panic!("{other:?}"),
        }
        store
            .update_alias("a", &alias.id, Some(false), None)
            .await
            .unwrap();
        assert!(matches!(
            store.route(&local).await.unwrap(),
            Route::Disabled { .. }
        ));
        store
            .update_alias("a", &alias.id, Some(true), None)
            .await
            .unwrap();
        assert!(store.set_account_disabled("a", true).await.unwrap());
        assert!(matches!(
            store.route(&local).await.unwrap(),
            Route::Disabled { .. }
        ));
        store.set_account_disabled("a", false).await.unwrap();
        assert!(matches!(
            store.route(&local).await.unwrap(),
            Route::Active(_)
        ));
    }

    #[tokio::test]
    async fn counters_complaints_and_bounces_count_and_switch_off() {
        let store = store();
        let alias = store.create_alias("a", "", 5, NOW).await.unwrap();
        let local = local_of(&alias);
        store
            .bump(&alias.id, Counter::Forwarded, NOW + 5)
            .await
            .unwrap();
        store
            .bump(&alias.id, Counter::Forwarded, NOW + 6)
            .await
            .unwrap();
        store
            .bump(&alias.id, Counter::Blocked, NOW + 7)
            .await
            .unwrap();
        store
            .bump(&alias.id, Counter::Replied, NOW + 8)
            .await
            .unwrap();
        let shown = store.get_alias("a", &alias.id).await.unwrap().unwrap();
        assert_eq!((shown.forwarded, shown.blocked, shown.replied), (2, 1, 1));
        assert_eq!(shown.last_forwarded_at, Some(NOW + 8));

        // Bounces: the third in one day (limit 3) switches the alias off; a new day starts again.
        assert!(!store.record_bounce(&alias.id, NOW, 3).await.unwrap());
        assert!(!store.record_bounce(&alias.id, NOW + 1, 3).await.unwrap());
        assert!(store.record_bounce(&alias.id, NOW + 2, 3).await.unwrap());
        assert!(
            !store
                .get_alias("a", &alias.id)
                .await
                .unwrap()
                .unwrap()
                .enabled
        );
        store
            .update_alias("a", &alias.id, Some(true), None)
            .await
            .unwrap();
        assert!(
            !store
                .record_bounce(&alias.id, NOW + 86_400 * 2, 3)
                .await
                .unwrap()
        );

        // A complaint switches it off at the limit; an unknown address is not an alias.
        assert_eq!(
            store.record_complaint(&local, 2).await.unwrap(),
            Some((alias.id.clone(), false))
        );
        assert!(
            store
                .get_alias("a", &alias.id)
                .await
                .unwrap()
                .unwrap()
                .enabled
        );
        assert_eq!(
            store.record_complaint(&local, 2).await.unwrap(),
            Some((alias.id.clone(), true))
        );
        assert!(
            !store
                .get_alias("a", &alias.id)
                .await
                .unwrap()
                .unwrap()
                .enabled
        );
        assert_eq!(store.record_complaint("nobody", 1).await.unwrap(), None);
        // By id: the same counter, and an id that is not a live alias is nothing.
        store
            .update_alias("a", &alias.id, Some(true), None)
            .await
            .unwrap();
        assert!(store.record_complaint_by_id(&alias.id, 3).await.unwrap());
        assert!(
            !store
                .get_alias("a", &alias.id)
                .await
                .unwrap()
                .unwrap()
                .enabled
        );
        assert!(!store.record_complaint_by_id("al_missing", 1).await.unwrap());

        let stats = store.stats().await.unwrap();
        assert_eq!(
            (stats.aliases, stats.forwarded, stats.complaints),
            (1, 2, 3)
        );
        assert_eq!(stats.bounced, 4);
    }

    #[tokio::test]
    async fn contacts_give_stable_reply_tokens_and_lead_back_to_the_real_address() {
        let store = store();
        verified(&store, "a", "me@example.org").await;
        let alias = store.create_alias("a", "", 5, NOW).await.unwrap();
        let t1 = store
            .contact_token(&alias.id, "Sender@Shop.example", NOW)
            .await
            .unwrap();
        let again = store
            .contact_token(&alias.id, "sender@shop.example", NOW + 5)
            .await
            .unwrap();
        let other = store
            .contact_token(&alias.id, "other@shop.example", NOW + 6)
            .await
            .unwrap();
        assert_eq!(t1, again);
        assert_ne!(t1, other);
        assert_eq!(t1.len(), 24);
        let route = store
            .reply_route(&t1.to_ascii_uppercase(), NOW + 10)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(route.contact_address, "sender@shop.example");
        assert_eq!(route.target.real_address, "me@example.org");
        assert!(route.active);
        assert!(
            store
                .reply_route("0".repeat(24).as_str(), NOW)
                .await
                .unwrap()
                .is_none()
        );
        store
            .update_alias("a", &alias.id, Some(false), None)
            .await
            .unwrap();
        assert!(!store.reply_route(&t1, NOW).await.unwrap().unwrap().active);
        // Deleting the alias deletes its contacts.
        store.delete_alias("a", &alias.id, NOW + 20).await.unwrap();
        assert!(store.reply_route(&t1, NOW).await.unwrap().is_none());
    }

    #[tokio::test]
    async fn blocks_match_addresses_and_domains_and_belong_to_their_owner() {
        let store = store();
        let alias = store.create_alias("a", "", 5, NOW).await.unwrap();
        assert_eq!(
            store
                .add_block("b", &alias.id, "x@spam.example", NOW)
                .await
                .unwrap(),
            Err(BlockError::NoSuchAlias)
        );
        store
            .add_block("a", &alias.id, "News@Spam.example", NOW)
            .await
            .unwrap()
            .unwrap();
        store
            .add_block("a", &alias.id, "@bad.example", NOW)
            .await
            .unwrap()
            .unwrap();
        assert!(
            store
                .is_blocked(&alias.id, "news@spam.example")
                .await
                .unwrap()
        );
        assert!(
            store
                .is_blocked(&alias.id, "ANYONE@bad.example")
                .await
                .unwrap()
        );
        assert!(
            !store
                .is_blocked(&alias.id, "other@spam.example")
                .await
                .unwrap()
        );
        assert!(
            !store
                .is_blocked(&alias.id, "news@sub.bad.example")
                .await
                .unwrap()
        );
        let listed = store.list_blocks("a", &alias.id).await.unwrap().unwrap();
        assert_eq!(
            listed
                .iter()
                .map(|(_, text)| text.as_str())
                .collect::<Vec<_>>(),
            ["news@spam.example", "@bad.example"]
        );
        assert!(store.list_blocks("b", &alias.id).await.unwrap().is_none());
        assert!(
            !store
                .delete_block("b", &alias.id, listed[0].0)
                .await
                .unwrap()
        );
        assert!(
            store
                .delete_block("a", &alias.id, listed[0].0)
                .await
                .unwrap()
        );
        assert!(
            !store
                .is_blocked(&alias.id, "news@spam.example")
                .await
                .unwrap()
        );
        for index in 0..MAX_BLOCKS {
            let _ = store
                .add_block("a", &alias.id, &format!("u{index}@x.example"), NOW)
                .await
                .unwrap();
        }
        assert_eq!(
            store
                .add_block("a", &alias.id, "last@x.example", NOW)
                .await
                .unwrap(),
            Err(BlockError::TooMany)
        );
    }

    #[tokio::test]
    async fn deleting_an_account_removes_what_is_personal_and_keeps_addresses_reserved() {
        let store = store();
        verified(&store, "a", "me@example.org").await;
        let alias = store
            .create_alias("a", "Private label", 5, NOW)
            .await
            .unwrap();
        store
            .contact_token(&alias.id, "x@y.example", NOW)
            .await
            .unwrap();
        store
            .add_block("a", &alias.id, "@bad.example", NOW)
            .await
            .unwrap()
            .unwrap();
        store.delete_account("a", NOW + 1).await.unwrap();
        assert_eq!(store.address_info("a").await.unwrap().state, "none");
        assert!(store.list_aliases("a").await.unwrap().is_empty());
        assert_eq!(
            store.route(&local_of(&alias)).await.unwrap(),
            Route::Deleted
        );
        let counts = store
            .raw(|conn| {
                let n = |sql: &str| conn.query_row(sql, [], |row| row.get::<_, i64>(0)).unwrap();
                (
                    n("SELECT COUNT(*) FROM accounts"),
                    n("SELECT COUNT(*) FROM contacts"),
                    n("SELECT COUNT(*) FROM blocks"),
                    n("SELECT COUNT(*) FROM aliases WHERE account_id IS NOT NULL OR label_enc IS NOT NULL"),
                    n("SELECT COUNT(*) FROM aliases"),
                )
            })
            .await;
        assert_eq!(counts, (0, 0, 0, 0, 1));
    }

    #[tokio::test]
    async fn purge_forgets_old_confirmations_and_contacts() {
        let store = store();
        let alias = store.create_alias("a", "", 5, NOW).await.unwrap();
        store
            .set_pending_address("a", "me@example.org", sha256(b"x"), NOW)
            .await
            .unwrap();
        store
            .contact_token(&alias.id, "x@y.example", NOW)
            .await
            .unwrap();
        assert_eq!(store.purge(NOW + 10).await.unwrap(), (0, 0));
        assert_eq!(store.purge(NOW + CONFIRM_TTL + 1).await.unwrap(), (1, 0));
        assert_eq!(store.address_info("a").await.unwrap().state, "none");
        assert_eq!(store.purge(NOW + CONTACT_TTL + 1).await.unwrap(), (0, 1));
    }
}
