//! Accounts.

use rusqlite::{Connection, OptionalExtension, Row, Transaction, params};

use super::{db_int, from_db};
use crate::error::ApiResult;

/// What proves a secret without storing it: `Argon2id(secret, salt)` with the parameters it was made with.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Verifier {
    pub salt: Vec<u8>,
    pub hash: Vec<u8>,
    pub m: u32,
    pub t: u32,
    pub p: u32,
}

#[derive(Clone, Debug)]
pub struct AccountRow {
    pub id: String,
    pub email: String,
    pub created_at: u64,
    pub verified_at: Option<u64>,
    pub kdf: (u32, u32, u32),
    pub auth: Verifier,
    pub wrapped_ak: Vec<u8>,
    pub recovery: Verifier,
    pub recovery_wrapped_ak: Vec<u8>,
    pub used_bytes: u64,
    pub quota_bytes: Option<u64>,
}

const COLUMNS: &str = "id, email, created_at, verified_at, kdf_m, kdf_t, kdf_p, \
    auth_salt, auth_hash, auth_m, auth_t, auth_p, wrapped_ak, \
    recovery_salt, recovery_hash, recovery_m, recovery_t, recovery_p, recovery_wrapped_ak, used_bytes, quota_bytes";

fn read(row: &Row<'_>) -> rusqlite::Result<AccountRow> {
    let int = |index: usize| -> rusqlite::Result<u64> { Ok(from_db(row.get(index)?)) };
    Ok(AccountRow {
        id: row.get(0)?,
        email: row.get(1)?,
        created_at: int(2)?,
        verified_at: row.get::<_, Option<i64>>(3)?.map(from_db),
        kdf: (int(4)? as u32, int(5)? as u32, int(6)? as u32),
        auth: Verifier {
            salt: row.get(7)?,
            hash: row.get(8)?,
            m: int(9)? as u32,
            t: int(10)? as u32,
            p: int(11)? as u32,
        },
        wrapped_ak: row.get(12)?,
        recovery: Verifier {
            salt: row.get(13)?,
            hash: row.get(14)?,
            m: int(15)? as u32,
            t: int(16)? as u32,
            p: int(17)? as u32,
        },
        recovery_wrapped_ak: row.get(18)?,
        used_bytes: int(19)?,
        quota_bytes: row.get::<_, Option<i64>>(20)?.map(from_db),
    })
}

pub fn insert(tx: &Transaction<'_>, account: &AccountRow) -> rusqlite::Result<()> {
    tx.execute(
        "INSERT INTO accounts (id, email, created_at, verified_at, kdf_m, kdf_t, kdf_p, \
         auth_salt, auth_hash, auth_m, auth_t, auth_p, wrapped_ak, \
         recovery_salt, recovery_hash, recovery_m, recovery_t, recovery_p, recovery_wrapped_ak, used_bytes, quota_bytes) \
         VALUES (?1, ?2, ?3, NULL, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18, 0, NULL)",
        params![
            account.id,
            account.email,
            db_int(account.created_at),
            account.kdf.0,
            account.kdf.1,
            account.kdf.2,
            account.auth.salt,
            account.auth.hash,
            account.auth.m,
            account.auth.t,
            account.auth.p,
            account.wrapped_ak,
            account.recovery.salt,
            account.recovery.hash,
            account.recovery.m,
            account.recovery.t,
            account.recovery.p,
            account.recovery_wrapped_ak,
        ],
    )?;
    Ok(())
}

pub fn by_email(conn: &Connection, email: &str) -> ApiResult<Option<AccountRow>> {
    Ok(conn
        .query_row(
            &format!("SELECT {COLUMNS} FROM accounts WHERE email = ?1"),
            [email],
            read,
        )
        .optional()?)
}

pub fn by_id(conn: &Connection, id: &str) -> ApiResult<Option<AccountRow>> {
    Ok(conn
        .query_row(
            &format!("SELECT {COLUMNS} FROM accounts WHERE id = ?1"),
            [id],
            read,
        )
        .optional()?)
}

pub fn set_password(
    tx: &Transaction<'_>,
    id: &str,
    kdf: (u32, u32, u32),
    auth: &Verifier,
    wrapped_ak: &[u8],
) -> rusqlite::Result<()> {
    tx.execute(
        "UPDATE accounts SET kdf_m = ?2, kdf_t = ?3, kdf_p = ?4, auth_salt = ?5, auth_hash = ?6, \
         auth_m = ?7, auth_t = ?8, auth_p = ?9, wrapped_ak = ?10 WHERE id = ?1",
        params![
            id, kdf.0, kdf.1, kdf.2, auth.salt, auth.hash, auth.m, auth.t, auth.p, wrapped_ak
        ],
    )?;
    Ok(())
}

pub fn set_recovery(
    tx: &Transaction<'_>,
    id: &str,
    recovery: &Verifier,
    wrapped: &[u8],
) -> rusqlite::Result<()> {
    tx.execute(
        "UPDATE accounts SET recovery_salt = ?2, recovery_hash = ?3, recovery_m = ?4, recovery_t = ?5, \
         recovery_p = ?6, recovery_wrapped_ak = ?7 WHERE id = ?1",
        params![
            id,
            recovery.salt,
            recovery.hash,
            recovery.m,
            recovery.t,
            recovery.p,
            wrapped
        ],
    )?;
    Ok(())
}

pub fn mark_verified(tx: &Transaction<'_>, id: &str, now: u64) -> rusqlite::Result<()> {
    tx.execute(
        "UPDATE accounts SET verified_at = ?2 WHERE id = ?1 AND verified_at IS NULL",
        params![id, db_int(now)],
    )?;
    Ok(())
}

pub fn delete(tx: &Transaction<'_>, id: &str) -> rusqlite::Result<()> {
    tx.execute("DELETE FROM accounts WHERE id = ?1", [id])?;
    Ok(())
}

/// Bytes used and the limit that applies to the account.
pub fn usage(conn: &Connection, id: &str, default_quota: u64) -> ApiResult<(u64, u64)> {
    let (used, quota): (i64, Option<i64>) = conn.query_row(
        "SELECT used_bytes, quota_bytes FROM accounts WHERE id = ?1",
        [id],
        |row| Ok((row.get(0)?, row.get(1)?)),
    )?;
    Ok((from_db(used), quota.map_or(default_quota, from_db)))
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::{config::DatabaseLocation, db::Db};

    pub(crate) fn sample(id: &str, email: &str) -> AccountRow {
        AccountRow {
            id: id.into(),
            email: email.into(),
            created_at: 100,
            verified_at: None,
            kdf: (65_536, 3, 1),
            auth: Verifier {
                salt: vec![1; 16],
                hash: vec![2; 32],
                m: 19_456,
                t: 2,
                p: 1,
            },
            wrapped_ak: vec![3; 73],
            recovery: Verifier {
                salt: vec![4; 16],
                hash: vec![5; 32],
                m: 19_456,
                t: 2,
                p: 1,
            },
            recovery_wrapped_ak: vec![6; 73],
            used_bytes: 0,
            quota_bytes: None,
        }
    }

    #[tokio::test]
    async fn accounts_are_stored_found_and_changed() {
        let db = Db::open(&DatabaseLocation::Memory).unwrap();
        db.run(|conn| {
            let tx = conn.transaction()?;
            insert(&tx, &sample("a1", "kim@example.com"))?;
            assert!(insert(&tx, &sample("a2", "kim@example.com")).is_err());
            tx.commit()?;
            let found = by_email(conn, "kim@example.com")?.unwrap();
            assert_eq!(found.id, "a1");
            assert_eq!(found.auth.m, 19_456);
            assert_eq!(found.recovery.t, 2);
            assert!(by_email(conn, "other@example.com")?.is_none());
            let tx = conn.transaction()?;
            let new = Verifier {
                salt: vec![9; 16],
                hash: vec![8; 32],
                m: 19_456,
                t: 2,
                p: 1,
            };
            set_password(&tx, "a1", (65_536, 4, 1), &new, &[7; 73])?;
            mark_verified(&tx, "a1", 500)?;
            tx.commit()?;
            let changed = by_id(conn, "a1")?.unwrap();
            assert_eq!(changed.kdf, (65_536, 4, 1));
            assert_eq!(changed.wrapped_ak, vec![7; 73]);
            assert_eq!(changed.verified_at, Some(500));
            assert_eq!(usage(conn, "a1", 1000)?, (0, 1000));
            let tx = conn.transaction()?;
            delete(&tx, "a1")?;
            tx.commit()?;
            assert!(by_id(conn, "a1")?.is_none());
            Ok(())
        })
        .await
        .unwrap();
    }
}
