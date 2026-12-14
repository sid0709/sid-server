//! Tokens a provider gave for an identity (`migrations/004_provider_tokens.sql`): Sign in with Apple's refresh tokens,
//! kept only so that they can be revoked when the identity or its account goes.

use rusqlite::{Connection, OptionalExtension, Row, Transaction, params};

use super::{db_int, from_db};
use crate::{error::ApiResult, oidc::ProviderToken};

#[derive(Clone, Debug)]
pub struct ProviderTokenRow {
    pub identity_id: String,
    pub account_id: String,
    pub provider: String,
    pub client_id: String,
    pub token: ProviderToken,
    pub created_at: u64,
}

const COLUMNS: &str = "identity_id, account_id, provider, client_id, token, created_at";

fn read(row: &Row<'_>) -> rusqlite::Result<ProviderTokenRow> {
    Ok(ProviderTokenRow {
        identity_id: row.get(0)?,
        account_id: row.get(1)?,
        provider: row.get(2)?,
        client_id: row.get(3)?,
        token: ProviderToken(row.get(4)?),
        created_at: from_db(row.get(5)?),
    })
}

/// Keeps the token of an identity, in place of an older one: the older one is returned, to revoke.
pub fn put(tx: &Transaction<'_>, row: &ProviderTokenRow) -> ApiResult<Option<ProviderTokenRow>> {
    let older = of_identity(tx, &row.identity_id)?.filter(|older| older.token != row.token);
    tx.execute(
        "INSERT OR REPLACE INTO provider_tokens (identity_id, account_id, provider, client_id, token, created_at) \
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        params![
            row.identity_id,
            row.account_id,
            row.provider,
            row.client_id,
            row.token.0,
            db_int(row.created_at)
        ],
    )?;
    Ok(older)
}

/// Forgets the token of an identity without revoking it: Apple said it no longer works.
pub fn forget(tx: &Transaction<'_>, identity: &str) -> rusqlite::Result<bool> {
    Ok(tx.execute(
        "DELETE FROM provider_tokens WHERE identity_id = ?1",
        [identity],
    )? > 0)
}

pub fn of_identity(conn: &Connection, identity: &str) -> ApiResult<Option<ProviderTokenRow>> {
    Ok(conn
        .query_row(
            &format!("SELECT {COLUMNS} FROM provider_tokens WHERE identity_id = ?1"),
            [identity],
            read,
        )
        .optional()?)
}

pub fn of_account(conn: &Connection, account: &str) -> ApiResult<Vec<ProviderTokenRow>> {
    let mut statement = conn.prepare(&format!(
        "SELECT {COLUMNS} FROM provider_tokens WHERE account_id = ?1 ORDER BY created_at, identity_id"
    ))?;
    let rows = statement
        .query_map([account], read)?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(rows)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        config::DatabaseLocation,
        db::Db,
        store::{
            accounts::{self, tests::sample},
            identities::{self, IdentityRow},
        },
    };

    #[tokio::test]
    async fn a_token_is_kept_per_identity_and_goes_with_its_account() {
        let db = Db::open(&DatabaseLocation::Memory).unwrap();
        db.run(|conn| {
            let tx = conn.transaction()?;
            accounts::insert(&tx, &sample("a-1", "kim@icloud.com"))?;
            identities::insert(
                &tx,
                &IdentityRow {
                    id: "i-1".into(),
                    account_id: "a-1".into(),
                    provider: "apple".into(),
                    identity_hash: vec![1; 32],
                    email: None,
                    created_at: 1,
                },
            )?;
            let row = |token: &str| ProviderTokenRow {
                identity_id: "i-1".into(),
                account_id: "a-1".into(),
                provider: "apple".into(),
                client_id: "org.sid.browser".into(),
                token: ProviderToken(token.into()),
                created_at: 2,
            };
            assert!(put(&tx, &row("r-1"))?.is_none());
            let older = put(&tx, &row("r-2"))?.expect("the first token, to revoke");
            assert_eq!(older.token, ProviderToken("r-1".into()));
            assert_eq!(of_account(&tx, "a-1")?.len(), 1);
            accounts::delete(&tx, "a-1")?;
            assert!(of_identity(&tx, "i-1")?.is_none(), "gone with the account");
            Ok(())
        })
        .await
        .unwrap();
    }
}
