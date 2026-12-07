//! Unit tests of the block list.

use std::time::Duration;

use super::*;

#[test]
fn the_block_list_matches_addresses_domains_and_whole_trees() {
    let state = Blocklist::build(
        "# comment\nnews@spam.example\n@bad.example\n*.tracker.example # all below\n\nWorse.Example\n",
    );
    let list = Blocklist {
        path: None,
        state: RwLock::new((state, None)),
    };
    for blocked in [
        "News@Spam.example",
        "x@bad.example",
        "a@tracker.example",
        "a@mail.tracker.example",
        "a@deep.mail.tracker.example",
        "a@worse.example",
    ] {
        assert!(list.is_blocked(blocked), "{blocked}");
    }
    for fine in [
        "other@spam.example",
        "a@sub.bad.example",
        "a@nottracker.example",
        "a@tracker.example.org",
        "a@good.example",
    ] {
        assert!(!list.is_blocked(fine), "{fine}");
    }
}

#[test]
fn the_block_list_file_is_reloaded_when_it_changes() {
    let dir = std::env::temp_dir().join(format!("sid-alias-block-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("blocklist.txt");
    std::fs::write(&path, "@a.example\n").unwrap();
    let list = Blocklist::new(Some(path.clone()));
    assert!(list.is_blocked("x@a.example") && !list.is_blocked("x@b.example"));
    std::thread::sleep(Duration::from_millis(1100));
    std::fs::write(&path, "@b.example\n").unwrap();
    list.reload_if_changed();
    assert!(!list.is_blocked("x@a.example") && list.is_blocked("x@b.example"));
    // A missing file keeps what was loaded.
    std::fs::remove_file(&path).unwrap();
    list.reload_if_changed();
    assert!(list.is_blocked("x@b.example"));
    std::fs::remove_dir_all(dir).unwrap();
    assert_eq!(Blocklist::parse("a\n#b\n\nc # d\n"), 2);
}

#[test]
fn complaints_name_the_alias_in_a_report() {
    let report = b"Content-Type: multipart/report\r\n\r\n--b\r\n\r\nX-Sid-Alias: <Calm-Otter-abc234@alias.test>\r\nSubject: spam\r\n--b--\r\n";
    assert_eq!(
        find_complaint(report, "alias.test").as_deref(),
        Some("calm-otter-abc234")
    );
    assert_eq!(find_complaint(report, "other.test"), None);
    assert_eq!(
        find_complaint(b"x-sid-alias: not an address\r\n", "alias.test"),
        None
    );
    assert_eq!(find_complaint(b"", "alias.test"), None);
}

#[test]
fn abuse_reports_are_told_from_other_mail() {
    let arf = b"From: fbl@provider.example\r\nContent-Type: multipart/report; boundary=x;\r\n report-type=feedback-report\r\n\r\nbody";
    assert!(is_feedback_report(arf));
    assert!(is_feedback_report(
        b"Content-Type: Multipart/Report; report-type=\"feedback-report\"\r\n\r\n"
    ));
    assert!(!is_feedback_report(
        b"Content-Type: multipart/report; report-type=delivery-status\r\n\r\n"
    ));
    assert!(!is_feedback_report(
        b"Subject: report-type=feedback-report\r\n\r\nbody"
    ));
    assert!(!is_feedback_report(b""));
}

#[test]
fn html_may_hide_in_messages_without_a_content_type_or_with_html_or_multipart() {
    assert!(message_may_hold_html(b"Subject: x\r\n\r\nbody"));
    assert!(message_may_hold_html(
        b"Content-Type: text/html\r\n\r\nbody"
    ));
    assert!(message_may_hold_html(
        b"Content-Type: multipart/mixed; boundary=x\r\n\r\n"
    ));
    assert!(!message_may_hold_html(
        b"Content-Type: text/plain\r\n\r\nbody <img>"
    ));
}
