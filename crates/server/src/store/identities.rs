//! The identities an account signs in with: one person at one provider (`docs/federated-sign-in.md`). The server
//! keeps the SHA-256 of the provider, its issuer and the person's subject there, never the subject itself.

use rusqlite::{Connection, OptionalExtension, Row, Transaction, params};

use super::{db_int, from_db};
use crate::error::ApiResult;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IdentityRow {
    pub id: String,
    pub account_id: String,
    pub provider: String,
    pub identity_hash: Vec<u8>,
    pub email: Option<String>,
    pub created_at: u64,
}

const COLUMNS: &str = "id, account_id, provider, identity_hash, email, created_at";

fn read(row: &Row<'_>) -> rusqlite::Result<IdentityRow> {
    Ok(IdentityRow {
        id: row.get(0)?,
        account_id: row.get(1)?,
        provider: row.get(2)?,
        identity_hash: row.get(3)?,
        email: row.get(4)?,
        created_at: from_db(row.get(5)?),
    })
}

pub fn insert(tx: &Transaction<'_>, identity: &IdentityRow) -> rusqlite::Result<()> {
    tx.execute(
        "INSERT INTO identities (id, account_id, provider, identity_hash, email, created_at) \
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        params![
            identity.id,
            identity.account_id,
            identity.provider,
            identity.identity_hash,
            identity.email,
            db_int(identity.created_at)
        ],
    )?;
    Ok(())
}

pub fn by_hash(conn: &Connection, hash: &[u8]) -> ApiResult<Option<IdentityRow>> {
    Ok(conn
        .query_row(
            &format!("SELECT {COLUMNS} FROM identities WHERE identity_hash = ?1"),
            [hash],
            read,
        )
        .optional()?)
}

pub fn list(conn: &Connection, account: &str) -> ApiResult<Vec<IdentityRow>> {
    let mut statement = conn.prepare(&format!(
        "SELECT {COLUMNS} FROM identities WHERE account_id = ?1 ORDER BY created_at, id"
    ))?;
    let rows = statement.query_map([account], read)?;
    Ok(rows.collect::<Result<_, _>>()?)
}

/// The address the provider gave, refreshed at each sign-in (people change it at the provider).
pub fn set_email(conn: &Connection, id: &str, email: Option<&str>) -> ApiResult<()> {
    conn.execute(
        "UPDATE identities SET email = ?2 WHERE id = ?1",
        params![id, email],
    )?;
    Ok(())
}

/// Removes an identity of the account; false when it has none with this id.
pub fn delete(tx: &Transaction<'_>, account: &str, id: &str) -> rusqlite::Result<bool> {
    Ok(tx.execute(
        "DELETE FROM identities WHERE id = ?1 AND account_id = ?2",
        params![id, account],
    )? > 0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        config::DatabaseLocation,
        db::Db,
        store::accounts::{self, tests::sample},
    };

    fn identity(id: &str, account: &str, hash: u8) -> IdentityRow {
        IdentityRow {
            id: id.into(),
            account_id: account.into(),
            provider: "google".into(),
            identity_hash: vec![hash; 32],
            email: Some("kim@gmail.com".into()),
            created_at: 7,
        }
    }

    #[tokio::test]
    async fn identities_are_unique_found_and_removed_with_their_account() {
        let db = Db::open(&DatabaseLocation::Memory).unwrap();
        db.run(|conn| {
            let tx = conn.transaction()?;
            accounts::insert(&tx, &sample("a1", "kim@example.com"))?;
            insert(&tx, &identity("i1", "a1", 1))?;
            // One person at one provider belongs to one account.
            assert!(insert(&tx, &identity("i2", "a1", 1)).is_err());
            insert(&tx, &identity("i3", "a1", 2))?;
            tx.commit()?;
            assert_eq!(by_hash(conn, &[1; 32])?.unwrap().id, "i1");
            assert!(by_hash(conn, &[5; 32])?.is_none());
            assert_eq!(list(conn, "a1")?.len(), 2);
            set_email(conn, "i1", None)?;
            assert_eq!(by_hash(conn, &[1; 32])?.unwrap().email, None);
            let tx = conn.transaction()?;
            assert!(delete(&tx, "a1", "i3")?);
            assert!(!delete(&tx, "other", "i1")?);
            accounts::delete(&tx, "a1")?;
            tx.commit()?;
            assert!(by_hash(conn, &[1; 32])?.is_none());
            Ok(())
        })
        .await
        .unwrap();
    }
}
