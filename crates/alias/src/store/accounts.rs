//! Accounts and the real address: pending, confirmed, deleted.

use rusqlite::{OptionalExtension as _, params};
use sid_svc::rusqlite;

use super::{AddressInfo, CONFIRM_TTL, ConfirmOutcome, Store, StoreError, hint, to_i64, to_u64};

impl Store {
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
}
