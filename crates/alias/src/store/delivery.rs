//! Delivery: routing a local part, counters, bounces and complaints.

use sid_svc::rusqlite::{OptionalExtension as _, params};

use super::{Counter, Route, Store, StoreError, Target, to_i64};

impl Store {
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
}
