//! Tests of alias management, routing and counters.

use super::*;

#[tokio::test]
async fn aliases_are_created_listed_renamed_switched_and_deleted() {
    let store = store();
    let first = store.create_alias("a", "Shopping", 3, NOW).await.unwrap();
    assert!(first.address.ends_with("@alias.test"));
    assert!(first.enabled && first.label == "Shopping");
    store.create_alias("a", "", 3, NOW + 1).await.unwrap();
    store.create_alias("a", "", 3, NOW + 2).await.unwrap();
    // The cap counts live aliases.
    assert_eq!(
        store.create_alias("a", "", 3, NOW + 3).await,
        Err(CreateError::LimitReached)
    );
    assert_eq!(store.list_aliases("a").await.unwrap().len(), 3);
    assert!(store.list_aliases("b").await.unwrap().is_empty());

    let updated = store
        .update_alias("a", &first.id, Some(false), Some("Shops".into()))
        .await
        .unwrap()
        .unwrap();
    assert!(!updated.enabled);
    assert_eq!(updated.label, "Shops");
    // Another account cannot touch it.
    assert!(
        store
            .update_alias("b", &first.id, Some(true), None)
            .await
            .unwrap()
            .is_none()
    );
    assert!(!store.delete_alias("b", &first.id, NOW).await.unwrap());

    assert!(store.delete_alias("a", &first.id, NOW + 10).await.unwrap());
    assert!(!store.delete_alias("a", &first.id, NOW + 11).await.unwrap());
    assert_eq!(store.list_aliases("a").await.unwrap().len(), 2);
    // Room for a new one now, and the deleted address stays reserved and answers "deleted".
    store.create_alias("a", "", 3, NOW + 12).await.unwrap();
    assert_eq!(
        store.route(&local_of(&first)).await.unwrap(),
        Route::Deleted
    );
}

#[tokio::test]
async fn routing_tells_unknown_deleted_disabled_unverified_and_active_apart() {
    let store = store();
    assert_eq!(store.route("nobody").await.unwrap(), Route::Unknown);
    let alias = store.create_alias("a", "", 5, NOW).await.unwrap();
    let local = local_of(&alias);
    assert!(matches!(
        store.route(&local).await.unwrap(),
        Route::Unverified { .. }
    ));
    verified(&store, "a", "me@example.org").await;
    match store.route(&local.to_ascii_uppercase()).await.unwrap() {
        Route::Active(target) => {
            assert_eq!(target.real_address, "me@example.org");
            assert_eq!(target.account_id, "a");
            assert_eq!(target.alias_id, alias.id);
        }
        other => panic!("{other:?}"),
    }
    store
        .update_alias("a", &alias.id, Some(false), None)
        .await
        .unwrap();
    assert!(matches!(
        store.route(&local).await.unwrap(),
        Route::Disabled { .. }
    ));
    store
        .update_alias("a", &alias.id, Some(true), None)
        .await
        .unwrap();
    assert!(store.set_account_disabled("a", true).await.unwrap());
    assert!(matches!(
        store.route(&local).await.unwrap(),
        Route::Disabled { .. }
    ));
    store.set_account_disabled("a", false).await.unwrap();
    assert!(matches!(
        store.route(&local).await.unwrap(),
        Route::Active(_)
    ));
}

#[tokio::test]
async fn counters_complaints_and_bounces_count_and_switch_off() {
    let store = store();
    let alias = store.create_alias("a", "", 5, NOW).await.unwrap();
    let local = local_of(&alias);
    store
        .bump(&alias.id, Counter::Forwarded, NOW + 5)
        .await
        .unwrap();
    store
        .bump(&alias.id, Counter::Forwarded, NOW + 6)
        .await
        .unwrap();
    store
        .bump(&alias.id, Counter::Blocked, NOW + 7)
        .await
        .unwrap();
    store
        .bump(&alias.id, Counter::Replied, NOW + 8)
        .await
        .unwrap();
    let shown = store.get_alias("a", &alias.id).await.unwrap().unwrap();
    assert_eq!((shown.forwarded, shown.blocked, shown.replied), (2, 1, 1));
    assert_eq!(shown.last_forwarded_at, Some(NOW + 8));

    // Bounces: the third in one day (limit 3) switches the alias off; a new day starts again.
    assert!(!store.record_bounce(&alias.id, NOW, 3).await.unwrap());
    assert!(!store.record_bounce(&alias.id, NOW + 1, 3).await.unwrap());
    assert!(store.record_bounce(&alias.id, NOW + 2, 3).await.unwrap());
    assert!(
        !store
            .get_alias("a", &alias.id)
            .await
            .unwrap()
            .unwrap()
            .enabled
    );
    store
        .update_alias("a", &alias.id, Some(true), None)
        .await
        .unwrap();
    assert!(
        !store
            .record_bounce(&alias.id, NOW + 86_400 * 2, 3)
            .await
            .unwrap()
    );

    // A complaint switches it off at the limit; an unknown address is not an alias.
    assert_eq!(
        store.record_complaint(&local, 2).await.unwrap(),
        Some((alias.id.clone(), false))
    );
    assert!(
        store
            .get_alias("a", &alias.id)
            .await
            .unwrap()
            .unwrap()
            .enabled
    );
    assert_eq!(
        store.record_complaint(&local, 2).await.unwrap(),
        Some((alias.id.clone(), true))
    );
    assert!(
        !store
            .get_alias("a", &alias.id)
            .await
            .unwrap()
            .unwrap()
            .enabled
    );
    assert_eq!(store.record_complaint("nobody", 1).await.unwrap(), None);
    // By id: the same counter, and an id that is not a live alias is nothing.
    store
        .update_alias("a", &alias.id, Some(true), None)
        .await
        .unwrap();
    assert!(store.record_complaint_by_id(&alias.id, 3).await.unwrap());
    assert!(
        !store
            .get_alias("a", &alias.id)
            .await
            .unwrap()
            .unwrap()
            .enabled
    );
    assert!(!store.record_complaint_by_id("al_missing", 1).await.unwrap());

    let stats = store.stats().await.unwrap();
    assert_eq!(
        (stats.aliases, stats.forwarded, stats.complaints),
        (1, 2, 3)
    );
    assert_eq!(stats.bounced, 4);
}
