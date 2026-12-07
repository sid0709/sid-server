use crate::common::{DOMAIN, Harness, message};
use super::support::{SENDER, ready};

#[tokio::test]
async fn a_message_that_has_been_round_a_loop_is_stopped() {
    let harness = Harness::start().await;
    let (alias, _) = ready(&harness, "acct_a").await;
    let before = harness.capture.sent().len();
    let mut smtp = harness.smtp().await;
    smtp.ehlo().await;
    let hops = |count: usize| {
        "Received: from a.example by b.example; Sun, 06 Dec 2026 10:00:00 +0000\r\n".repeat(count)
    };
    let looping = format!("{}{}", hops(60), message(SENDER, &alias, "loop", "again"));
    let (code, text) = smtp.deliver(SENDER, &alias, &looping).await;
    assert_eq!((code, text.contains("5.4.6")), (554, true), "{text}");
    assert_eq!(harness.capture.sent().len(), before);
    let fine = format!(
        "{}{}",
        hops(20),
        message(SENDER, &alias, "long way", "but fine")
    );
    assert_eq!(smtp.deliver(SENDER, &alias, &fine).await.0, 250);
    harness.stop().await;
}

#[tokio::test]
async fn a_failing_outbound_relay_gives_a_temporary_or_a_permanent_answer() {
    let harness = Harness::start().await;
    let (alias, id) = ready(&harness, "acct_a").await;
    let token = harness.token("acct_a");
    let mut smtp = harness.smtp().await;
    smtp.ehlo().await;
    harness.capture.fail_with(Some(true));
    let (code, text) = smtp
        .deliver(SENDER, &alias, &message(SENDER, &alias, "x", "y"))
        .await;
    assert_eq!((code, text.contains("4.3.0")), (451, true), "{text}");
    harness.capture.fail_with(Some(false));
    let (code, text) = smtp
        .deliver(SENDER, &alias, &message(SENDER, &alias, "x", "y"))
        .await;
    assert_eq!((code, text.contains("5.3.0")), (554, true), "{text}");
    harness.capture.fail_with(None);
    assert_eq!(
        smtp.deliver(SENDER, &alias, &message(SENDER, &alias, "x", "y"))
            .await
            .0,
        250
    );
    let shown = harness
        .api("GET", &format!("/v1/aliases/{id}"), Some(&token), None)
        .await
        .json();
    assert_eq!(
        (shown["forwarded"].as_u64(), shown["blocked"].as_u64()),
        (Some(1), Some(1))
    );
    harness.stop().await;
}

#[tokio::test]
async fn postmaster_is_accepted_only_when_an_operator_is_configured() {
    let harness = Harness::start_with(&[("SID_ALIAS_OPERATOR_EMAIL", "")]).await;
    let mut smtp = harness.smtp().await;
    smtp.ehlo().await;
    let (code, _) = smtp
        .deliver(SENDER, &format!("postmaster@{DOMAIN}"), "x")
        .await;
    assert_eq!(code, 550);
    harness.stop().await;
    let harness = Harness::start().await;
    let mut smtp = harness.smtp().await;
    smtp.ehlo().await;
    let (code, _) = smtp
        .deliver(
            SENDER,
            &format!("postmaster@{DOMAIN}"),
            &message(SENDER, "postmaster", "hello", "ops"),
        )
        .await;
    assert_eq!(code, 250);
    assert_eq!(harness.capture.sent()[0].to, "ops@operator.example");
    harness.stop().await;
}

#[tokio::test]
async fn shutdown_ends_open_sessions_politely_and_the_server_returns() {
    let harness = Harness::start().await;
    let mut smtp = harness.smtp().await;
    smtp.ehlo().await;
    harness.shutdown.trigger();
    let (code, text) = smtp.read_reply().await;
    assert_eq!((code, text.contains("4.3.2")), (421, true), "{text}");
    let finished = tokio::time::timeout(std::time::Duration::from_secs(15), harness.server)
        .await
        .expect("the server stops")
        .unwrap();
    assert!(finished.is_ok());
}
