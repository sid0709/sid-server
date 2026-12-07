use crate::common::{DOMAIN, Harness, message};
use super::support::{REAL, SENDER, ready, sent_text};

#[tokio::test]
async fn a_message_to_an_alias_is_forwarded_with_a_rewritten_sender_and_counted() {
    let harness = Harness::start().await;
    let (alias, id) = ready(&harness, "acct_a").await;
    let before = harness.capture.sent().len();

    let mut smtp = harness.smtp().await;
    assert_eq!(smtp.greeting.0, 220);
    let (code, ehlo) = smtp.ehlo().await;
    assert_eq!(code, 250);
    assert!(
        ehlo.contains("SIZE 26214400") && ehlo.contains("PIPELINING") && ehlo.contains("8BITMIME")
    );
    assert!(!ehlo.contains("STARTTLS"), "no certificate configured");
    let (code, text) = smtp
        .deliver(
            SENDER,
            &alias,
            &message(SENDER, &alias, "Your order", "It shipped."),
        )
        .await;
    assert_eq!(code, 250, "{text}");
    assert_eq!(smtp.cmd("QUIT").await.0, 221);

    let sent = harness.capture.sent();
    assert_eq!(sent.len(), before + 1);
    let mail = &sent[before];
    assert_eq!(mail.to, REAL);
    // The envelope sender is a bounce address of ours, never the sender's.
    assert!(
        mail.from.starts_with("bounce+al_") && mail.from.ends_with(&format!("@{DOMAIN}")),
        "{}",
        mail.from
    );
    let text = sent_text(&harness, before);
    assert!(text.starts_with(&format!("X-Sid-Alias: {alias}\r\nReceived: from client.sender.example ([127.0.0.1]) by {DOMAIN} with ESMTP")), "{text}");
    assert!(text.contains(&format!("From: \"Ann Sender ({SENDER})\" <reply+")));
    assert!(text.contains("Subject: Your order\r\n"));
    assert!(text.ends_with("\r\n\r\nIt shipped.\r\n"));
    assert!(
        !text.contains(REAL),
        "the real address must not appear in the forwarded message"
    );

    // The API shows the counter.
    let token = harness.token("acct_a");
    let shown = harness
        .api("GET", &format!("/v1/aliases/{id}"), Some(&token), None)
        .await
        .json();
    assert_eq!(shown["forwarded"], 1);
    assert_eq!(shown["blocked"], 0);
    assert!(shown["last_forwarded_at"].as_u64().unwrap() > 1_700_000_000);
    harness.stop().await;
}

#[tokio::test]
async fn nothing_is_forwarded_before_the_address_is_confirmed() {
    let harness = Harness::start().await;
    let alias = harness.alias("acct_a", "").await["address"]
        .as_str()
        .unwrap()
        .to_owned();
    let mut smtp = harness.smtp().await;
    smtp.ehlo().await;
    let (code, text) = smtp
        .deliver(SENDER, &alias, &message(SENDER, &alias, "x", "y"))
        .await;
    assert_eq!(code, 450, "{text}");
    assert!(text.contains("4.2.1"));
    assert!(harness.capture.sent().is_empty());
    harness.stop().await;
}
