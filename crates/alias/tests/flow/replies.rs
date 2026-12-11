use super::support::{REAL, SENDER, ready, sent_text};
use crate::common::{DOMAIN, Harness, message};

#[tokio::test]
async fn replying_through_the_alias_never_shows_the_real_address() {
    let harness = Harness::start().await;
    let (alias, id) = ready(&harness, "acct_a").await;
    let before = harness.capture.sent().len();
    let mut smtp = harness.smtp().await;
    smtp.ehlo().await;
    assert_eq!(
        smtp.deliver(
            SENDER,
            &alias,
            &message(SENDER, &alias, "Your order", "It shipped.")
        )
        .await
        .0,
        250
    );
    // The person presses Reply: the forwarded message's From is the reply address.
    let forwarded = sent_text(&harness, before);
    let reply_address = forwarded
        .split("<reply+")
        .nth(1)
        .and_then(|rest| rest.split_once('>'))
        .map(|(token, _)| format!("reply+{token}"))
        .unwrap();
    assert!(reply_address.ends_with(&format!("@{DOMAIN}")));

    // Someone else cannot write through it.
    let (code, text) = smtp
        .deliver("stranger@evil.example", &reply_address, "hi")
        .await;
    assert_eq!((code, text.contains("5.7.1")), (550, true), "{text}");
    assert_eq!(harness.capture.sent().len(), before + 1);

    // The person can.
    let reply = "From: Real Person <real.person@example.org>\r\nTo: reply@x\r\nSubject: Re: Your order\r\nMessage-ID: <mine@gmail.com>\r\nReceived: from laptop ([192.168.1.20])\r\nX-Mailer: Secret Client\r\nIn-Reply-To: <orig-1@sender.example>\r\nDate: Sun, 06 Dec 2026 03:00:00 +0900\r\n\r\nThank you!\r\n";
    let (code, text) = smtp.deliver(REAL, &reply_address, reply).await;
    assert_eq!(code, 250, "{text}");
    let sent = harness.capture.sent();
    assert_eq!(sent.len(), before + 2);
    assert_eq!(sent[before + 1].to, SENDER);
    assert!(sent[before + 1].from.starts_with("bounce+"));
    let text = sent_text(&harness, before + 1);
    assert!(
        text.starts_with(&format!("From: {alias}\r\nTo: {SENDER}\r\nDate: ")),
        "{text}"
    );
    for leak in [
        "real.person",
        "example.org",
        "gmail.com",
        "laptop",
        "192.168",
        "Secret Client",
        "+0900",
    ] {
        assert!(!text.contains(leak), "{leak} leaked: {text}");
    }
    assert!(
        text.contains("Subject: Re: Your order")
            && text.contains("In-Reply-To: <orig-1@sender.example>")
    );
    assert!(text.ends_with("\r\n\r\nThank you!\r\n"));

    let token = harness.token("acct_a");
    let shown = harness
        .api("GET", &format!("/v1/aliases/{id}"), Some(&token), None)
        .await
        .json();
    assert_eq!(
        (shown["forwarded"].as_u64(), shown["replied"].as_u64()),
        (Some(1), Some(1))
    );

    // A second message from the same sender gets the same reply address (a thread keeps its address).
    assert_eq!(
        smtp.deliver(SENDER, &alias, &message(SENDER, &alias, "Again", "Hello"))
            .await
            .0,
        250
    );
    assert!(sent_text(&harness, before + 2).contains(&format!("<{reply_address}>")));
    harness.stop().await;
}

#[tokio::test]
async fn with_replies_off_the_sender_is_still_rewritten_and_replies_go_to_them_directly() {
    let harness = Harness::start_with(&[("SID_ALIAS_REPLIES", "false")]).await;
    let (alias, _) = ready(&harness, "acct_a").await;
    let before = harness.capture.sent().len();
    let mut smtp = harness.smtp().await;
    smtp.ehlo().await;
    assert_eq!(
        smtp.deliver(SENDER, &alias, &message(SENDER, &alias, "x", "y"))
            .await
            .0,
        250
    );
    let text = sent_text(&harness, before);
    assert!(text.contains(&format!("<{alias}>\r\n")), "{text}");
    assert!(text.contains(&format!("Reply-To: {SENDER}\r\n")));
    // No reply address exists, so a reply attempt finds nothing.
    let (code, _) = smtp
        .deliver(REAL, &format!("reply+{}@{DOMAIN}", "0".repeat(24)), "x")
        .await;
    assert_eq!(code, 550);
    harness.stop().await;
}
