use crate::common::{DOMAIN, Harness, message};
use super::support::{SENDER, ready};

#[tokio::test]
async fn unknown_disabled_deleted_and_foreign_recipients_are_refused_at_rcpt_time() {
    let harness = Harness::start().await;
    let (alias, id) = ready(&harness, "acct_a").await;
    let token = harness.token("acct_a");
    let mut smtp = harness.smtp().await;
    smtp.ehlo().await;
    let unknown = format!("nobody-here@{DOMAIN}");
    let (code, text) = smtp.deliver(SENDER, &unknown, "x").await;
    assert_eq!((code, text.contains("5.1.1")), (550, true), "{text}");
    let (code, text) = smtp.deliver(SENDER, "someone@elsewhere.example", "x").await;
    assert_eq!((code, text.contains("5.7.1")), (550, true), "{text}");

    // Switched off: refused, and counted as blocked.
    let off = harness
        .api(
            "PATCH",
            &format!("/v1/aliases/{id}"),
            Some(&token),
            Some(serde_json::json!({"enabled": false})),
        )
        .await;
    assert_eq!(off.status, 200);
    let (code, text) = smtp
        .deliver(SENDER, &alias, &message(SENDER, &alias, "x", "y"))
        .await;
    assert_eq!((code, text.contains("5.2.1")), (550, true), "{text}");
    let shown = harness
        .api("GET", &format!("/v1/aliases/{id}"), Some(&token), None)
        .await
        .json();
    assert_eq!(shown["blocked"], 1);
    harness
        .api(
            "PATCH",
            &format!("/v1/aliases/{id}"),
            Some(&token),
            Some(serde_json::json!({"enabled": true})),
        )
        .await;
    assert_eq!(
        smtp.deliver(SENDER, &alias, &message(SENDER, &alias, "x", "y"))
            .await
            .0,
        250
    );

    // Deleted: unknown from then on, and the address is never given out again.
    assert_eq!(
        harness
            .api("DELETE", &format!("/v1/aliases/{id}"), Some(&token), None)
            .await
            .status,
        204
    );
    let (code, text) = smtp.deliver(SENDER, &alias, "x").await;
    assert_eq!((code, text.contains("5.1.1")), (550, true), "{text}");
    assert_eq!(
        harness.capture.sent().len(),
        2,
        "one confirmation and one forwarded message"
    );
    harness.stop().await;
}

#[tokio::test]
async fn protocol_rules_one_recipient_size_order_and_data_without_recipients() {
    let harness = Harness::start_with(&[("SID_ALIAS_MAX_MESSAGE", "2KiB")]).await;
    let (alias, _) = ready(&harness, "acct_a").await;
    let other = harness.alias("acct_a", "second").await["address"]
        .as_str()
        .unwrap()
        .to_owned();
    let mut smtp = harness.smtp().await;
    // Order: MAIL before EHLO is refused.
    assert_eq!(smtp.cmd(&format!("MAIL FROM:<{SENDER}>")).await.0, 503);
    assert_eq!(smtp.ehlo().await.0, 250);
    assert_eq!(smtp.cmd(&format!("RCPT TO:<{alias}>")).await.0, 503);
    assert_eq!(smtp.cmd("DATA").await.0, 503);
    // A declared size over the limit is refused at MAIL.
    assert_eq!(
        smtp.cmd(&format!("MAIL FROM:<{SENDER}> SIZE=999999"))
            .await
            .0,
        552
    );
    // One recipient per transaction: the second gets a temporary refusal.
    assert_eq!(
        smtp.cmd(&format!("MAIL FROM:<{SENDER}> SIZE=100")).await.0,
        250
    );
    assert_eq!(smtp.cmd(&format!("RCPT TO:<{alias}>")).await.0, 250);
    let (code, text) = smtp.cmd(&format!("RCPT TO:<{other}>")).await;
    assert_eq!((code, text.contains("4.5.3")), (452, true), "{text}");
    assert_eq!(smtp.cmd("RSET").await.0, 250);
    // DATA without a recipient.
    assert_eq!(smtp.cmd(&format!("MAIL FROM:<{SENDER}>")).await.0, 250);
    assert_eq!(smtp.cmd("DATA").await.0, 554);
    smtp.cmd("RSET").await;
    // A message over the limit is refused after the data, and the connection stays usable.
    let big = message(SENDER, &alias, "big", &"x".repeat(4000));
    let (code, text) = smtp.deliver(SENDER, &alias, &big).await;
    assert_eq!((code, text.contains("5.3.4")), (552, true), "{text}");
    let (code, _) = smtp
        .deliver(SENDER, &alias, &message(SENDER, &alias, "small", "ok"))
        .await;
    assert_eq!(code, 250);
    // Odd commands.
    assert_eq!(smtp.cmd("VRFY someone").await.0, 252);
    assert_eq!(smtp.cmd("AUTH PLAIN").await.0, 502);
    assert_eq!(smtp.cmd("STARTTLS").await.0, 502);
    assert_eq!(smtp.cmd("BOGUS").await.0, 500);
    assert_eq!(smtp.cmd("MAIL FROM:not-a-path").await.0, 501);
    assert_eq!(smtp.cmd("QUIT").await.0, 221);
    harness.stop().await;
}

#[tokio::test]
async fn a_client_that_keeps_making_mistakes_is_dropped() {
    let harness = Harness::start().await;
    let mut smtp = harness.smtp().await;
    smtp.ehlo().await;
    let mut dropped = false;
    for _ in 0..30 {
        let (code, _) = smtp.cmd("NONSENSE").await;
        if code == 421 || code == 0 {
            dropped = true;
            break;
        }
    }
    assert!(dropped);
    harness.stop().await;
}

#[tokio::test]
async fn one_address_cannot_hold_all_the_connections() {
    let harness = Harness::start_with(&[("SID_ALIAS_MAX_CONNECTIONS_PER_ADDRESS", "2")]).await;
    let first = harness.smtp().await;
    let second = harness.smtp().await;
    assert_eq!((first.greeting.0, second.greeting.0), (220, 220));
    let third = harness.smtp().await;
    assert_eq!(third.greeting.0, 421, "{}", third.greeting.1);
    assert!(third.greeting.1.contains("open connections"));
    // A place frees up when a connection ends (even one that never said goodbye).
    drop(first);
    let mut again = None;
    for _ in 0..50 {
        let candidate = harness.smtp().await;
        if candidate.greeting.0 == 220 {
            again = Some(candidate);
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
    assert!(again.is_some(), "the freed place was never given out again");
    harness.stop().await;
}

#[tokio::test]
async fn trying_addresses_at_the_domain_ends_the_connection() {
    let harness = Harness::start_with(&[("SID_ALIAS_RATE_UNKNOWN", "3")]).await;
    let mut smtp = harness.smtp().await;
    smtp.ehlo().await;
    assert_eq!(smtp.cmd(&format!("MAIL FROM:<{SENDER}>")).await.0, 250);
    let mut codes = Vec::new();
    for guess in 0..6 {
        let (code, _) = smtp.cmd(&format!("RCPT TO:<guess-{guess}@{DOMAIN}>")).await;
        codes.push(code);
        if code == 421 || code == 0 {
            break;
        }
    }
    assert_eq!(&codes[..3], &[550, 550, 550]);
    assert_eq!(codes[3], 421, "{codes:?}");
    // The next connection from the same address is not welcome for a while either, but a message
    // to a real alias still works from other addresses (the limiter is per address and per hour).
    harness.stop().await;
}
