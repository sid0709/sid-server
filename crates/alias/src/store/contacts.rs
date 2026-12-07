//! Correspondents: the reply tokens that lead back to the real address.

use sid_svc::rusqlite::{OptionalExtension as _, params};
use sid_svc::secret::random_hex;

use super::{MAX_CONTACTS, ReplyRoute, Store, StoreError, Target, to_i64};

impl Store {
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
}
