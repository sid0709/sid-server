//! Mail through the whole service: the HTTP API sets things up, an SMTP client plays the sending
//! server, and a recording outbound relay shows what would be sent to the real address.

mod common;

use common::{DOMAIN, Harness, message};

const REAL: &str = "real.person@example.org";
const SENDER: &str = "ann@sender.example";

/// An account with a confirmed address and one alias: the alias's address.
async fn ready(harness: &Harness, account: &str) -> (String, String) {
    harness.verify(account, REAL).await;
    let alias = harness.alias(account, "Shopping").await;
    (
        alias["address"].as_str().unwrap().to_owned(),
        alias["id"].as_str().unwrap().to_owned(),
    )
}

fn sent_text(harness: &Harness, index: usize) -> String {
    String::from_utf8_lossy(&harness.capture.sent()[index].raw).into_owned()
}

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

#[tokio::test]
async fn bounces_are_counted_not_forwarded_and_too_many_switch_the_alias_off() {
    let harness = Harness::start_with(&[("SID_ALIAS_BOUNCE_LIMIT", "2")]).await;
    let (alias, id) = ready(&harness, "acct_a").await;
    let before = harness.capture.sent().len();
    let mut smtp = harness.smtp().await;
    smtp.ehlo().await;
    assert_eq!(
        smtp.deliver(SENDER, &alias, &message(SENDER, &alias, "x", "y"))
            .await
            .0,
        250
    );
    let bounce_to = harness.capture.sent()[before].from.clone();

    // A forged bounce address is refused, a genuine one accepted; the report mentions the real
    // address, which must go nowhere.
    let (local, host) = bounce_to.split_once('@').unwrap();
    let forged = format!("{}0000000000@{host}", &local[..local.len() - 10]);
    let (code, _) = smtp.deliver("", &forged, "x").await;
    assert_eq!(code, 550);
    let report = format!(
        "From: MAILER-DAEMON@mx.example.org\r\nSubject: Undelivered\r\n\r\n550 5.1.1 <{REAL}> user unknown\r\n"
    );
    assert_eq!(smtp.deliver("", &bounce_to, &report).await.0, 250);
    assert_eq!(
        harness.capture.sent().len(),
        before + 1,
        "a delivery report is never forwarded"
    );
    let token = harness.token("acct_a");
    let shown = harness
        .api("GET", &format!("/v1/aliases/{id}"), Some(&token), None)
        .await
        .json();
    assert_eq!(shown["enabled"], true);
    assert_eq!(smtp.deliver("", &bounce_to, &report).await.0, 250);
    let shown = harness
        .api("GET", &format!("/v1/aliases/{id}"), Some(&token), None)
        .await
        .json();
    assert_eq!(
        shown["enabled"], false,
        "two bounces in a day switch it off"
    );
    harness.stop().await;
}

#[tokio::test]
async fn a_feedback_report_that_comes_back_to_a_bounce_address_is_a_complaint() {
    let harness = Harness::start().await;
    let (alias, id) = ready(&harness, "acct_a").await;
    let before = harness.capture.sent().len();
    let mut smtp = harness.smtp().await;
    smtp.ehlo().await;
    assert_eq!(
        smtp.deliver(SENDER, &alias, &message(SENDER, &alias, "x", "y"))
            .await
            .0,
        250
    );
    let bounce_to = harness.capture.sent()[before].from.clone();
    // One ordinary bounce does not switch the alias off (the limit is five a day) ...
    let report =
        "From: MAILER-DAEMON@mx.example.org\r\nSubject: Undelivered\r\n\r\nno such user\r\n";
    assert_eq!(smtp.deliver("", &bounce_to, report).await.0, 250);
    let token = harness.token("acct_a");
    let shown = harness
        .api("GET", &format!("/v1/aliases/{id}"), Some(&token), None)
        .await
        .json();
    assert_eq!(shown["enabled"], true);
    // ... but an abuse report does (the limit is one complaint).
    let arf = "From: complaints@provider.example\r\nSubject: Complaint\r\nContent-Type: multipart/report; report-type=feedback-report; boundary=\"b\"\r\n\r\n--b\r\nContent-Type: text/plain\r\n\r\nA complaint.\r\n--b--\r\n";
    assert_eq!(smtp.deliver("", &bounce_to, arf).await.0, 250);
    let shown = harness
        .api("GET", &format!("/v1/aliases/{id}"), Some(&token), None)
        .await
        .json();
    assert_eq!(shown["enabled"], false);
    harness.stop().await;
}

#[tokio::test]
async fn complaints_by_mail_or_by_the_operators_api_switch_an_alias_off() {
    let harness = Harness::start().await;
    let (alias, id) = ready(&harness, "acct_a").await;
    let second = harness.alias("acct_a", "other").await;
    let (second_address, second_id) = (
        second["address"].as_str().unwrap().to_owned(),
        second["id"].as_str().unwrap().to_owned(),
    );
    let token = harness.token("acct_a");
    let mut smtp = harness.smtp().await;
    smtp.ehlo().await;

    // A feedback-loop report mailed to abuse@ carries the forwarded message's X-Sid-Alias header.
    let report = format!(
        "From: fbl@provider.example\r\nSubject: complaint\r\nContent-Type: text/plain\r\n\r\nThe original message had:\r\nX-Sid-Alias: {alias}\r\n"
    );
    let before = harness.capture.sent().len();
    assert_eq!(
        smtp.deliver("fbl@provider.example", &format!("abuse@{DOMAIN}"), &report)
            .await
            .0,
        250
    );
    let shown = harness
        .api("GET", &format!("/v1/aliases/{id}"), Some(&token), None)
        .await
        .json();
    assert_eq!(shown["enabled"], false);
    // The operator gets a copy.
    let sent = harness.capture.sent();
    assert_eq!(sent.len(), before + 1);
    assert_eq!(sent[before].to, "ops@operator.example");

    // The operator's API does the same for the other alias; it needs the admin token.
    let body = serde_json::json!({"alias": second_address});
    let refused = common::http(
        harness.http,
        "POST",
        "/admin/complaints",
        Some("Bearer wrong".into()),
        Some(("application/json", body.to_string())),
    )
    .await;
    assert_eq!(refused.status, 401);
    let done = common::http(
        harness.http,
        "POST",
        "/admin/complaints",
        Some(format!("Bearer {}", common::ADMIN)),
        Some(("application/json", body.to_string())),
    )
    .await;
    assert_eq!(done.status, 200, "{}", done.body);
    assert_eq!(done.json()["switched_off"], true);
    let shown = harness
        .api(
            "GET",
            &format!("/v1/aliases/{second_id}"),
            Some(&token),
            None,
        )
        .await
        .json();
    assert_eq!(shown["enabled"], false);

    // Stats: no personal data.
    let stats = common::http(
        harness.http,
        "GET",
        "/admin/stats",
        Some(format!("Bearer {}", common::ADMIN)),
        None,
    )
    .await
    .json();
    assert_eq!(stats["complaints"], 2);
    assert_eq!(stats["aliases"], 2);
    harness.stop().await;
}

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
