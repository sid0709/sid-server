//! Per-alias block lists.

use sid_svc::rusqlite::{OptionalExtension as _, params};

use super::{BlockError, MAX_BLOCKS, Store, StoreError, to_i64};

impl Store {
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
}
