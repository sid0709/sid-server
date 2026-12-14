//! `POST /v1/auth/apple/notifications`: Sign in with Apple's server-to-server notifications (`docs/protocol.md` 14.7,
//! `docs/federated-sign-in.md` 4.10). Apple posts `{"payload": "<JWS>"}`; once the payload has passed, the answer is
//! 200 whatever the server did with it, so that Apple does not send it again.
//!
//! - `consent-revoked` and `account-deleted`: Apple's tokens for the identity no longer work, so the server forgets the
//!   one it kept. The identity is unlinked when the account has another way in (a password or another identity), as
//!   unlinking in the app does. Otherwise it stays, without the address Apple gave, so that the person is not locked
//!   out of their account and its data: signing in with Apple again reaches it.
//! - `email-enabled` and `email-disabled`: nothing Sid keeps depends on Hide My Email forwarding (its mail goes to the
//!   account's address), so they are only logged.
//!
//! An event from before the identity was linked (it was unlinked and linked again since) changes nothing.

use axum::{body::Bytes, extract::State, http::StatusCode};
use rusqlite::{Connection, TransactionBehavior};
use serde::Deserialize;

use crate::{
    auth::ClientAddr,
    error::{ApiError, ApiResult},
    oidc::{AppleEvent, AppleEventKind},
    state::AppState,
    store::{accounts, identities, provider_tokens},
};

/// The clock difference allowed between Apple's event times and this server's, in seconds.
const LEEWAY: u64 = 60;

#[derive(Deserialize)]
struct NotificationBody {
    payload: String,
}

/// What a notification changed, for the log.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Outcome {
    NoIdentity,
    Stale,
    Unlinked,
    Kept,
    Logged,
}

/// `POST /v1/auth/apple/notifications`.
pub async fn receive(
    State(state): State<AppState>,
    ClientAddr(address): ClientAddr,
    body: Bytes,
) -> ApiResult<StatusCode> {
    state.rate(&format!("apple-events:{address}"), 60, 60)?;
    // JSON, as Apple sends it, whatever its content type says.
    let body: NotificationBody =
        serde_json::from_slice(&body).map_err(|_| ApiError::bad_request("notification"))?;
    let Some(event) = state
        .providers
        .apple_event(&body.payload, state.clock.now())
        .await?
    else {
        return Ok(StatusCode::OK);
    };
    let kind = event.kind;
    let outcome = state.db.run(move |conn| apply(conn, &event)).await?;
    tracing::info!(
        event = kind.name(),
        outcome = ?outcome,
        "a Sign in with Apple notification"
    );
    Ok(StatusCode::OK)
}

fn apply(conn: &mut Connection, event: &AppleEvent) -> ApiResult<Outcome> {
    let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let Some(identity) = identities::by_hash(&tx, &event.hash)? else {
        return Ok(Outcome::NoIdentity);
    };
    if event.time + LEEWAY < identity.created_at {
        return Ok(Outcome::Stale);
    }
    let outcome = match event.kind {
        AppleEventKind::EmailEnabled | AppleEventKind::EmailDisabled => Outcome::Logged,
        AppleEventKind::ConsentRevoked | AppleEventKind::AccountDeleted => {
            let account = &identity.account_id;
            let password = accounts::by_id(&tx, account)?.is_some_and(|row| row.password.is_some());
            if password || identities::list(&tx, account)?.len() > 1 {
                // Its token goes with it (ON DELETE CASCADE); Apple has already made it useless.
                identities::delete(&tx, account, &identity.id)?;
                Outcome::Unlinked
            } else {
                provider_tokens::forget(&tx, &identity.id)?;
                identities::set_email(&tx, &identity.id, None)?;
                Outcome::Kept
            }
        }
    };
    tx.commit()?;
    Ok(outcome)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        config::DatabaseLocation,
        db::Db,
        oidc::ProviderToken,
        store::{
            accounts::tests::sample,
            identities::IdentityRow,
            provider_tokens::{ProviderTokenRow, of_identity, put},
        },
    };

    const APPLE: [u8; 32] = [7; 32];
    const GOOGLE: [u8; 32] = [8; 32];

    fn identity(id: &str, hash: [u8; 32], provider: &str) -> IdentityRow {
        IdentityRow {
            id: id.into(),
            account_id: "a-1".into(),
            provider: provider.into(),
            identity_hash: hash.to_vec(),
            email: Some("x7@privaterelay.appleid.com".into()),
            created_at: 1_000,
        }
    }

    /// An account whose way in is Apple, with Apple's token kept, and maybe Google too.
    async fn account(with_google: bool) -> Db {
        let db = Db::open(&DatabaseLocation::Memory).unwrap();
        db.run(move |conn| {
            let tx = conn.transaction()?;
            let mut row = sample("a-1", "x7@privaterelay.appleid.com");
            row.password = None;
            accounts::insert(&tx, &row)?;
            identities::insert(&tx, &identity("i-apple", APPLE, "apple"))?;
            if with_google {
                identities::insert(&tx, &identity("i-google", GOOGLE, "google"))?;
            }
            put(
                &tx,
                &ProviderTokenRow {
                    identity_id: "i-apple".into(),
                    account_id: "a-1".into(),
                    provider: "apple".into(),
                    client_id: "org.sid.browser".into(),
                    token: ProviderToken("r-1".into()),
                    created_at: 1_000,
                },
            )?;
            tx.commit()?;
            Ok(())
        })
        .await
        .unwrap();
        db
    }

    async fn notify(db: &Db, kind: AppleEventKind, time: u64) -> Outcome {
        let event = AppleEvent {
            kind,
            hash: APPLE,
            time,
        };
        db.run(move |conn| apply(conn, &event)).await.unwrap()
    }

    /// The Apple identity's address and whether its token is kept, or none when it is unlinked.
    async fn apple(db: &Db) -> Option<(Option<String>, bool)> {
        db.run(|conn| {
            let row = identities::by_hash(conn, &APPLE)?;
            let token = of_identity(conn, "i-apple")?.is_some();
            Ok(row.map(|row| (row.email, token)))
        })
        .await
        .unwrap()
    }

    #[tokio::test]
    async fn with_another_way_in_apple_is_unlinked() {
        let db = account(true).await;
        assert_eq!(
            notify(&db, AppleEventKind::ConsentRevoked, 2_000).await,
            Outcome::Unlinked
        );
        assert_eq!(apple(&db).await, None);
        // Sent again: nothing is left to change.
        assert_eq!(
            notify(&db, AppleEventKind::ConsentRevoked, 2_000).await,
            Outcome::NoIdentity
        );
    }

    #[tokio::test]
    async fn as_the_only_way_in_apple_stays_without_its_token_and_address() {
        let db = account(false).await;
        assert_eq!(
            notify(&db, AppleEventKind::AccountDeleted, 2_000).await,
            Outcome::Kept
        );
        assert_eq!(apple(&db).await, Some((None, false)));
    }

    #[tokio::test]
    async fn address_events_and_events_older_than_the_identity_change_nothing() {
        let db = account(true).await;
        let before = apple(&db).await;
        assert_eq!(
            notify(&db, AppleEventKind::EmailDisabled, 2_000).await,
            Outcome::Logged
        );
        assert_eq!(
            notify(&db, AppleEventKind::ConsentRevoked, 1_000 - LEEWAY - 1).await,
            Outcome::Stale
        );
        assert_eq!(apple(&db).await, before);
        assert_eq!(
            before,
            Some((Some("x7@privaterelay.appleid.com".into()), true))
        );
    }
}
