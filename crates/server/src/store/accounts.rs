//! Accounts. An account may have a password, a recovery key and an account-key check, or any of them may be absent:
//! a provider account has no password, and an account made on the website has no keys until its first device makes
//! them (`docs/federated-sign-in.md`).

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

/// A password: the parameters its keys come from, the verifier of its `auth_key` and its wrap of the account key.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Password {
    pub kdf: (u32, u32, u32),
    pub verifier: Verifier,
    pub wrapped_ak: Vec<u8>,
}

/// A recovery key: the verifier of its `recovery_auth` and its wrap of the account key.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Recovery {
    pub verifier: Verifier,
    pub wrapped_ak: Vec<u8>,
}

#[derive(Clone, Debug)]
pub struct AccountRow {
    pub id: String,
    /// The address shown and used for mail; a provider account without a verified address has none.
    pub email: Option<String>,
    pub created_at: u64,
    pub verified_at: Option<u64>,
    pub password: Option<Password>,
    pub recovery: Option<Recovery>,
    /// Lets a device check that a key it was handed is this account's (protocol of provider accounts).
    pub ak_check: Option<Vec<u8>>,
    pub used_bytes: u64,
    pub quota_bytes: Option<u64>,
}

impl AccountRow {
    /// Whether some device made the account key: a password account always did; a provider account did once it
    /// has an account-key check.
    pub fn has_keys(&self) -> bool {
        self.password.is_some() || self.ak_check.is_some()
    }
}

const COLUMNS: &str = "id, email, created_at, verified_at, kdf_m, kdf_t, kdf_p, \
    auth_salt, auth_hash, auth_m, auth_t, auth_p, wrapped_ak, \
    recovery_salt, recovery_hash, recovery_m, recovery_t, recovery_p, recovery_wrapped_ak, ak_check, used_bytes, quota_bytes";

fn int(row: &Row<'_>, index: usize) -> rusqlite::Result<u32> {
    Ok(from_db(row.get(index)?) as u32)
}

/// The verifier whose salt, hash and parameters start at column `at`, when its hash is there.
fn verifier(row: &Row<'_>, at: usize) -> rusqlite::Result<Option<Verifier>> {
    let Some(hash) = row.get::<_, Option<Vec<u8>>>(at + 1)? else {
        return Ok(None);
    };
    Ok(Some(Verifier {
        salt: row.get(at)?,
        hash,
        m: int(row, at + 2)?,
        t: int(row, at + 3)?,
        p: int(row, at + 4)?,
    }))
}

fn read(row: &Row<'_>) -> rusqlite::Result<AccountRow> {
    let password = match verifier(row, 7)? {
        Some(verifier) => Some(Password {
            kdf: (int(row, 4)?, int(row, 5)?, int(row, 6)?),
            verifier,
            wrapped_ak: row.get(12)?,
        }),
        None => None,
    };
    let recovery = match verifier(row, 13)? {
        Some(verifier) => Some(Recovery {
            verifier,
            wrapped_ak: row.get(18)?,
        }),
        None => None,
    };
    Ok(AccountRow {
        id: row.get(0)?,
        email: row.get(1)?,
        created_at: from_db(row.get(2)?),
        verified_at: row.get::<_, Option<i64>>(3)?.map(from_db),
        password,
        recovery,
        ak_check: row.get(19)?,
        used_bytes: from_db(row.get(20)?),
        quota_bytes: row.get::<_, Option<i64>>(21)?.map(from_db),
    })
}

pub fn insert(tx: &Transaction<'_>, account: &AccountRow) -> rusqlite::Result<()> {
    tx.execute(
        "INSERT INTO accounts (id, email, created_at, verified_at, ak_check, used_bytes) \
         VALUES (?1, ?2, ?3, ?4, ?5, 0)",
        params![
            account.id,
            account.email,
            db_int(account.created_at),
            account.verified_at.map(db_int),
            account.ak_check,
        ],
    )?;
    if let Some(password) = &account.password {
        set_password(tx, &account.id, password)?;
    }
    if let Some(recovery) = &account.recovery {
        set_recovery(tx, &account.id, recovery)?;
    }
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

pub fn set_password(tx: &Transaction<'_>, id: &str, password: &Password) -> rusqlite::Result<()> {
    let (kdf, auth) = (password.kdf, &password.verifier);
    tx.execute(
        "UPDATE accounts SET kdf_m = ?2, kdf_t = ?3, kdf_p = ?4, auth_salt = ?5, auth_hash = ?6, \
         auth_m = ?7, auth_t = ?8, auth_p = ?9, wrapped_ak = ?10 WHERE id = ?1",
        params![
            id,
            kdf.0,
            kdf.1,
            kdf.2,
            auth.salt,
            auth.hash,
            auth.m,
            auth.t,
            auth.p,
            password.wrapped_ak
        ],
    )?;
    Ok(())
}

pub fn set_recovery(tx: &Transaction<'_>, id: &str, recovery: &Recovery) -> rusqlite::Result<()> {
    let verifier = &recovery.verifier;
    tx.execute(
        "UPDATE accounts SET recovery_salt = ?2, recovery_hash = ?3, recovery_m = ?4, recovery_t = ?5, \
         recovery_p = ?6, recovery_wrapped_ak = ?7 WHERE id = ?1",
        params![
            id,
            verifier.salt,
            verifier.hash,
            verifier.m,
            verifier.t,
            verifier.p,
            recovery.wrapped_ak
        ],
    )?;
    Ok(())
}

/// The keys a device made for an account that had none, or made anew (`reset-keys`): the recovery key's wrap and
/// verifier and the account-key check.
pub fn set_keys(
    tx: &Transaction<'_>,
    id: &str,
    recovery: &Recovery,
    ak_check: &[u8],
) -> rusqlite::Result<()> {
    set_recovery(tx, id, recovery)?;
    tx.execute(
        "UPDATE accounts SET ak_check = ?2 WHERE id = ?1",
        params![id, ak_check],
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

    fn verifier(fill: u8) -> Verifier {
        Verifier {
            salt: vec![fill; 16],
            hash: vec![fill + 1; 32],
            m: 19_456,
            t: 2,
            p: 1,
        }
    }

    pub(crate) fn sample(id: &str, email: &str) -> AccountRow {
        AccountRow {
            id: id.into(),
            email: Some(email.into()),
            created_at: 100,
            verified_at: None,
            password: Some(Password {
                kdf: (65_536, 3, 1),
                verifier: verifier(1),
                wrapped_ak: vec![3; 73],
            }),
            recovery: Some(Recovery {
                verifier: verifier(4),
                wrapped_ak: vec![6; 73],
            }),
            ak_check: None,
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
            assert_eq!(found.password.as_ref().unwrap().verifier.m, 19_456);
            assert_eq!(found.recovery.as_ref().unwrap().verifier.t, 2);
            assert!(found.has_keys());
            assert!(by_email(conn, "other@example.com")?.is_none());
            let tx = conn.transaction()?;
            let new = Password {
                kdf: (65_536, 4, 1),
                verifier: verifier(8),
                wrapped_ak: vec![7; 73],
            };
            set_password(&tx, "a1", &new)?;
            mark_verified(&tx, "a1", 500)?;
            tx.commit()?;
            let changed = by_id(conn, "a1")?.unwrap();
            assert_eq!(changed.password, Some(new));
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

    #[tokio::test]
    async fn a_provider_account_starts_without_a_password_or_keys() {
        let db = Db::open(&DatabaseLocation::Memory).unwrap();
        db.run(|conn| {
            let keyless = AccountRow {
                email: None,
                password: None,
                recovery: None,
                ..sample("a1", "unused@example.com")
            };
            let other = AccountRow {
                email: None,
                ..keyless.clone()
            };
            let tx = conn.transaction()?;
            insert(&tx, &keyless)?;
            // Accounts without an address do not collide on it.
            insert(
                &tx,
                &AccountRow {
                    id: "a2".into(),
                    ..other
                },
            )?;
            tx.commit()?;
            let found = by_id(conn, "a1")?.unwrap();
            assert!(found.password.is_none() && found.recovery.is_none() && found.email.is_none());
            assert!(!found.has_keys());
            let tx = conn.transaction()?;
            let recovery = Recovery {
                verifier: verifier(4),
                wrapped_ak: vec![6; 73],
            };
            set_keys(&tx, "a1", &recovery, &[9; 32])?;
            tx.commit()?;
            let keyed = by_id(conn, "a1")?.unwrap();
            assert_eq!(keyed.recovery, Some(recovery));
            assert_eq!(keyed.ak_check, Some(vec![9; 32]));
            assert!(keyed.has_keys() && keyed.password.is_none());
            Ok(())
        })
        .await
        .unwrap();
    }
}
