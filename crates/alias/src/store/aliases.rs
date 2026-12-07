//! Aliases: listing, creating, updating and deleting them.

use sid_svc::rusqlite::{OptionalExtension as _, params};
use sid_svc::secret::random_hex;

use super::{ALIAS_COLUMNS, Alias, CreateError, Store, StoreError, names, to_i64};

impl Store {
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
}
