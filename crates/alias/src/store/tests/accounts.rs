//! Tests of the confirmation flow, the encrypted address and account deletion.

use super::*;

#[tokio::test]
async fn the_confirmation_flow_verifies_once_and_expires() {
    let store = store();
    assert_eq!(store.address_info("a").await.unwrap().state, "none");
    let hash = sha256(b"t1");
    store
        .set_pending_address("a", "me@example.org", hash, NOW)
        .await
        .unwrap();
    let info = store.address_info("a").await.unwrap();
    assert_eq!(
        (info.state, info.pending.as_deref()),
        ("pending", Some("m***@example.org"))
    );
    assert_eq!(
        store.confirm_address(sha256(b"other"), NOW).await.unwrap(),
        ConfirmOutcome::Invalid
    );
    assert_eq!(
        store.confirm_address(hash, NOW + 10).await.unwrap(),
        ConfirmOutcome::Confirmed
    );
    // The token works once.
    assert_eq!(
        store.confirm_address(hash, NOW + 11).await.unwrap(),
        ConfirmOutcome::Invalid
    );
    let info = store.address_info("a").await.unwrap();
    assert_eq!(
        (info.state, info.verified.as_deref()),
        ("verified", Some("m***@example.org"))
    );

    // A new address waits; the old one keeps working until it is confirmed, and a late link is dead.
    let hash2 = sha256(b"t2");
    store
        .set_pending_address("a", "new@example.org", hash2, NOW + 100)
        .await
        .unwrap();
    let info = store.address_info("a").await.unwrap();
    assert_eq!(info.state, "verified");
    assert_eq!(info.pending.as_deref(), Some("n***@example.org"));
    assert_eq!(
        store
            .confirm_address(hash2, NOW + 100 + CONFIRM_TTL)
            .await
            .unwrap(),
        ConfirmOutcome::Invalid
    );
    assert_eq!(store.address_info("a").await.unwrap().pending, None);
}

#[tokio::test]
async fn the_real_address_is_encrypted_in_the_file() {
    let store = store();
    verified(&store, "a", "secret.person@example.org").await;
    let dump = store
        .raw(|conn| {
            let mut all = Vec::new();
            for table in ["accounts", "aliases", "contacts", "blocks"] {
                let mut statement = conn.prepare(&format!("SELECT * FROM {table}")).unwrap();
                let columns = statement.column_count();
                let mut rows = statement.query([]).unwrap();
                while let Some(row) = rows.next().unwrap() {
                    for column in 0..columns {
                        match row.get_ref(column).unwrap() {
                            rusqlite::types::ValueRef::Blob(bytes) => {
                                all.extend_from_slice(bytes)
                            }
                            rusqlite::types::ValueRef::Text(bytes) => {
                                all.extend_from_slice(bytes)
                            }
                            _ => {}
                        }
                    }
                }
            }
            all
        })
        .await;
    let text = String::from_utf8_lossy(&dump);
    assert!(!text.contains("secret.person"));
    assert!(!text.contains("example.org"));
}

#[tokio::test]
async fn deleting_an_account_removes_what_is_personal_and_keeps_addresses_reserved() {
    let store = store();
    verified(&store, "a", "me@example.org").await;
    let alias = store
        .create_alias("a", "Private label", 5, NOW)
        .await
        .unwrap();
    store
        .contact_token(&alias.id, "x@y.example", NOW)
        .await
        .unwrap();
    store
        .add_block("a", &alias.id, "@bad.example", NOW)
        .await
        .unwrap()
        .unwrap();
    store.delete_account("a", NOW + 1).await.unwrap();
    assert_eq!(store.address_info("a").await.unwrap().state, "none");
    assert!(store.list_aliases("a").await.unwrap().is_empty());
    assert_eq!(
        store.route(&local_of(&alias)).await.unwrap(),
        Route::Deleted
    );
    let counts = store
        .raw(|conn| {
            let n = |sql: &str| conn.query_row(sql, [], |row| row.get::<_, i64>(0)).unwrap();
            (
                n("SELECT COUNT(*) FROM accounts"),
                n("SELECT COUNT(*) FROM contacts"),
                n("SELECT COUNT(*) FROM blocks"),
                n("SELECT COUNT(*) FROM aliases WHERE account_id IS NOT NULL OR label_enc IS NOT NULL"),
                n("SELECT COUNT(*) FROM aliases"),
            )
        })
        .await;
    assert_eq!(counts, (0, 0, 0, 0, 1));
}
