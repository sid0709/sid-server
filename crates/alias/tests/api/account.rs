use crate::common::Harness;

#[tokio::test]
async fn deleting_the_account_removes_everything_and_keeps_the_addresses_unusable() {
    let harness = Harness::start().await;
    harness.verify("acct_a", "me@example.org").await;
    let alias = harness.alias("acct_a", "Private").await;
    let address = alias["address"].as_str().unwrap().to_owned();
    let token = harness.token("acct_a");
    assert_eq!(
        harness
            .api("DELETE", "/v1/account", Some(&token), None)
            .await
            .status,
        204
    );
    let list = harness
        .api("GET", "/v1/aliases", Some(&token), None)
        .await
        .json();
    assert!(list["aliases"].as_array().unwrap().is_empty());
    assert_eq!(list["address"]["state"], "none");
    let mut smtp = harness.smtp().await;
    smtp.ehlo().await;
    let (code, _) = smtp.deliver("ann@sender.example", &address, "x").await;
    assert_eq!(code, 550);
    // Nothing of the account is left in the database file's tables that holds a person's data.
    let database = std::fs::read(harness.dir.path().join("alias.db")).unwrap();
    let wal = std::fs::read(harness.dir.path().join("alias.db-wal")).unwrap_or_default();
    for bytes in [database, wal] {
        let text = String::from_utf8_lossy(&bytes);
        assert!(!text.contains("me@example.org"));
        assert!(!text.contains("Private"));
    }
    harness.stop().await;
}
