use crate::common::{Harness, message};
use super::support::{SENDER, ready};

#[tokio::test]
async fn too_much_mail_for_one_alias_is_told_to_wait() {
    let harness = Harness::start_with(&[("SID_ALIAS_RATE_ALIAS", "2")]).await;
    let (alias, id) = ready(&harness, "acct_a").await;
    let mut smtp = harness.smtp().await;
    smtp.ehlo().await;
    for _ in 0..2 {
        assert_eq!(
            smtp.deliver(SENDER, &alias, &message(SENDER, &alias, "x", "y"))
                .await
                .0,
            250
        );
    }
    let (code, text) = smtp
        .deliver(SENDER, &alias, &message(SENDER, &alias, "x", "y"))
        .await;
    assert_eq!((code, text.contains("4.7.1")), (450, true), "{text}");
    let token = harness.token("acct_a");
    let shown = harness
        .api("GET", &format!("/v1/aliases/{id}"), Some(&token), None)
        .await
        .json();
    assert_eq!(
        (shown["forwarded"].as_u64(), shown["blocked"].as_u64()),
        (Some(2), Some(1))
    );
    harness.stop().await;
}

#[tokio::test]
async fn blocked_senders_are_refused_for_one_alias_or_for_everyone() {
    let dir = tempfile::tempdir().unwrap();
    let list = dir.path().join("blocklist.txt");
    std::fs::write(
        &list,
        "# the operator's list\n*.spammy.example\nbad@elsewhere.example\n",
    )
    .unwrap();
    let harness = Harness::start_with(&[("SID_ALIAS_BLOCKLIST", list.to_str().unwrap())]).await;
    let (alias, id) = ready(&harness, "acct_a").await;
    let token = harness.token("acct_a");
    let mut smtp = harness.smtp().await;
    smtp.ehlo().await;
    // The operator's list is applied at MAIL FROM.
    for sender in ["x@a.spammy.example", "bad@elsewhere.example"] {
        let (code, text) = smtp.cmd(&format!("MAIL FROM:<{sender}>")).await;
        assert_eq!(
            (code, text.contains("5.7.1")),
            (550, true),
            "{sender}: {text}"
        );
    }
    // The person's own list is applied at RCPT, per alias, and counts as blocked.
    let added = harness
        .api(
            "POST",
            &format!("/v1/aliases/{id}/blocks"),
            Some(&token),
            Some(serde_json::json!({"sender": "@Newsletter.example"})),
        )
        .await;
    assert_eq!(added.status, 201, "{}", added.body);
    let (code, text) = smtp.deliver("deals@newsletter.example", &alias, "x").await;
    assert_eq!((code, text.contains("5.7.1")), (550, true), "{text}");
    assert_eq!(
        smtp.deliver(SENDER, &alias, &message(SENDER, &alias, "x", "y"))
            .await
            .0,
        250
    );
    let blocks = harness
        .api(
            "GET",
            &format!("/v1/aliases/{id}/blocks"),
            Some(&token),
            None,
        )
        .await
        .json();
    assert_eq!(blocks[0]["pattern"], "@newsletter.example");
    let block_id = blocks[0]["id"].as_i64().unwrap();
    assert_eq!(
        harness
            .api(
                "DELETE",
                &format!("/v1/aliases/{id}/blocks/{block_id}"),
                Some(&token),
                None
            )
            .await
            .status,
        204
    );
    assert_eq!(
        smtp.deliver(
            "deals@newsletter.example",
            &alias,
            &message("deals@newsletter.example", &alias, "x", "y")
        )
        .await
        .0,
        250
    );
    let shown = harness
        .api("GET", &format!("/v1/aliases/{id}"), Some(&token), None)
        .await
        .json();
    assert_eq!(shown["blocked"], 1);
    harness.stop().await;
}
