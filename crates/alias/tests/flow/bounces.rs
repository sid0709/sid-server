use super::support::{REAL, SENDER, ready};
use crate::common;
use crate::common::{DOMAIN, Harness, message};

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
