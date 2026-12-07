//! Tests of reply tokens, block lists and purging.

use super::*;

#[tokio::test]
async fn contacts_give_stable_reply_tokens_and_lead_back_to_the_real_address() {
    let store = store();
    verified(&store, "a", "me@example.org").await;
    let alias = store.create_alias("a", "", 5, NOW).await.unwrap();
    let t1 = store
        .contact_token(&alias.id, "Sender@Shop.example", NOW)
        .await
        .unwrap();
    let again = store
        .contact_token(&alias.id, "sender@shop.example", NOW + 5)
        .await
        .unwrap();
    let other = store
        .contact_token(&alias.id, "other@shop.example", NOW + 6)
        .await
        .unwrap();
    assert_eq!(t1, again);
    assert_ne!(t1, other);
    assert_eq!(t1.len(), 24);
    let route = store
        .reply_route(&t1.to_ascii_uppercase(), NOW + 10)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(route.contact_address, "sender@shop.example");
    assert_eq!(route.target.real_address, "me@example.org");
    assert!(route.active);
    assert!(
        store
            .reply_route("0".repeat(24).as_str(), NOW)
            .await
            .unwrap()
            .is_none()
    );
    store
        .update_alias("a", &alias.id, Some(false), None)
        .await
        .unwrap();
    assert!(!store.reply_route(&t1, NOW).await.unwrap().unwrap().active);
    // Deleting the alias deletes its contacts.
    store.delete_alias("a", &alias.id, NOW + 20).await.unwrap();
    assert!(store.reply_route(&t1, NOW).await.unwrap().is_none());
}

#[tokio::test]
async fn blocks_match_addresses_and_domains_and_belong_to_their_owner() {
    let store = store();
    let alias = store.create_alias("a", "", 5, NOW).await.unwrap();
    assert_eq!(
        store
            .add_block("b", &alias.id, "x@spam.example", NOW)
            .await
            .unwrap(),
        Err(BlockError::NoSuchAlias)
    );
    store
        .add_block("a", &alias.id, "News@Spam.example", NOW)
        .await
        .unwrap()
        .unwrap();
    store
        .add_block("a", &alias.id, "@bad.example", NOW)
        .await
        .unwrap()
        .unwrap();
    assert!(
        store
            .is_blocked(&alias.id, "news@spam.example")
            .await
            .unwrap()
    );
    assert!(
        store
            .is_blocked(&alias.id, "ANYONE@bad.example")
            .await
            .unwrap()
    );
    assert!(
        !store
            .is_blocked(&alias.id, "other@spam.example")
            .await
            .unwrap()
    );
    assert!(
        !store
            .is_blocked(&alias.id, "news@sub.bad.example")
            .await
            .unwrap()
    );
    let listed = store.list_blocks("a", &alias.id).await.unwrap().unwrap();
    assert_eq!(
        listed
            .iter()
            .map(|(_, text)| text.as_str())
            .collect::<Vec<_>>(),
        ["news@spam.example", "@bad.example"]
    );
    assert!(store.list_blocks("b", &alias.id).await.unwrap().is_none());
    assert!(
        !store
            .delete_block("b", &alias.id, listed[0].0)
            .await
            .unwrap()
    );
    assert!(
        store
            .delete_block("a", &alias.id, listed[0].0)
            .await
            .unwrap()
    );
    assert!(
        !store
            .is_blocked(&alias.id, "news@spam.example")
            .await
            .unwrap()
    );
    for index in 0..MAX_BLOCKS {
        let _ = store
            .add_block("a", &alias.id, &format!("u{index}@x.example"), NOW)
            .await
            .unwrap();
    }
    assert_eq!(
        store
            .add_block("a", &alias.id, "last@x.example", NOW)
            .await
            .unwrap(),
        Err(BlockError::TooMany)
    );
}

#[tokio::test]
async fn purge_forgets_old_confirmations_and_contacts() {
    let store = store();
    let alias = store.create_alias("a", "", 5, NOW).await.unwrap();
    store
        .set_pending_address("a", "me@example.org", sha256(b"x"), NOW)
        .await
        .unwrap();
    store
        .contact_token(&alias.id, "x@y.example", NOW)
        .await
        .unwrap();
    assert_eq!(store.purge(NOW + 10).await.unwrap(), (0, 0));
    assert_eq!(store.purge(NOW + CONFIRM_TTL + 1).await.unwrap(), (1, 0));
    assert_eq!(store.address_info("a").await.unwrap().state, "none");
    assert_eq!(store.purge(NOW + CONTACT_TTL + 1).await.unwrap(), (0, 1));
}
