use crate::common;
use crate::common::Harness;
use super::support::{SENDER, ready, sent_text};

#[tokio::test]
async fn an_account_the_operator_disabled_forwards_nothing() {
    let harness = Harness::start().await;
    let (alias, _) = ready(&harness, "acct_bad").await;
    let admin = format!("Bearer {}", common::ADMIN);
    let off = common::http(
        harness.http,
        "POST",
        "/admin/accounts/acct_bad/disabled",
        Some(admin.clone()),
        Some(("application/json", r#"{"disabled":true}"#.into())),
    )
    .await;
    assert_eq!(off.status, 204);
    let mut smtp = harness.smtp().await;
    smtp.ehlo().await;
    let (code, text) = smtp.deliver(SENDER, &alias, "x").await;
    assert_eq!((code, text.contains("5.2.1")), (550, true), "{text}");
    let missing = common::http(
        harness.http,
        "POST",
        "/admin/accounts/nobody/disabled",
        Some(admin),
        Some(("application/json", r#"{"disabled":true}"#.into())),
    )
    .await;
    assert_eq!(missing.status, 404);
    harness.stop().await;
}

#[tokio::test]
async fn tracking_pixels_are_removed_from_forwarded_html_and_nothing_else_changes() {
    let harness = Harness::start().await;
    let (alias, _) = ready(&harness, "acct_a").await;
    let before = harness.capture.sent().len();
    let mut smtp = harness.smtp().await;
    smtp.ehlo().await;
    let html = format!(
        "From: Shop <{SENDER}>\r\nTo: {alias}\r\nSubject: Sale\r\nMIME-Version: 1.0\r\nContent-Type: text/html; charset=utf-8\r\n\r\n<p>Big sale</p><img src=\"https://cdn.shop.example/banner.png\" width=\"600\" height=\"200\"><img src=\"https://t.shop.example/o.gif\" width=\"1\" height=\"1\">\r\n"
    );
    assert_eq!(smtp.deliver(SENDER, &alias, &html).await.0, 250);
    let text = sent_text(&harness, before);
    assert!(text.contains("<p>Big sale</p><img src=\"https://cdn.shop.example/banner.png\" width=\"600\" height=\"200\">\r\n"), "{text}");
    assert!(!text.contains("t.shop.example"));
    harness.stop().await;

    // With the switch off the message is left alone.
    let harness = Harness::start_with(&[("SID_ALIAS_STRIP_TRACKING", "false")]).await;
    let (alias, _) = ready(&harness, "acct_a").await;
    let before = harness.capture.sent().len();
    let mut smtp = harness.smtp().await;
    smtp.ehlo().await;
    assert_eq!(smtp.deliver(SENDER, &alias, &html).await.0, 250);
    assert!(sent_text(&harness, before).contains("t.shop.example/o.gif"));
    harness.stop().await;
}

#[tokio::test]
async fn smuggling_shaped_data_and_hostile_headers_cannot_inject_anything() {
    let harness = Harness::start().await;
    let (alias, _) = ready(&harness, "acct_a").await;
    let before = harness.capture.sent().len();
    let mut smtp = harness.smtp().await;
    smtp.ehlo().await;
    // A body with bare-LF "end of data" lookalikes and an attempt to start a second message.
    let evil = "From: \"Evil\\\r\n Bcc: victim@x.example\" <evil@evil.example>\r\nTo: x\r\nSubject: s\r\n\r\nline\n.\nMAIL FROM:<a@b.example>\nRCPT TO:<victim@x.example>\nDATA\n";
    assert_eq!(smtp.deliver("evil@evil.example", &alias, evil).await.0, 250);
    let sent = harness.capture.sent();
    assert_eq!(sent.len(), before + 1, "exactly one message goes out");
    let text = sent_text(&harness, before);
    // Every line break is CRLF now, so the outbound relay sees one message too.
    assert!(!text.replace("\r\n", "").contains('\n'));
    assert!(!text.replace("\r\n", "").contains('\r'));
    assert!(
        text.contains("\r\n.\r\n"),
        "the lookalike became an ordinary line in the body"
    );
    assert_eq!(text.matches("\r\nBcc:").count(), 0, "{text}");
    harness.stop().await;
}
