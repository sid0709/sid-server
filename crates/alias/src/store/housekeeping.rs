//! Housekeeping: purging old rows, statistics and raw access for tests.

#[cfg(test)]
use rusqlite::Connection;
use rusqlite::params;
use sid_svc::rusqlite;

use super::{CONTACT_TTL, Stats, Store, StoreError, to_i64, to_u64};

impl Store {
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
