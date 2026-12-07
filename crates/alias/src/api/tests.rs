use super::aliases::clean_label;
use super::confirm::token_is_plausible;

use super::*;

#[test]
fn the_confirmation_message_has_both_languages_the_link_and_valid_headers() {
    let raw = confirmation_message(
        "no-reply@alias.test",
        "me@example.org",
        "https://api.alias.test/confirm?token=00112233445566778899aabbccddeeff",
        "alias.test",
    )
    .unwrap();
    let text = String::from_utf8_lossy(&raw);
    assert!(text.contains("From: no-reply@alias.test"));
    assert!(text.contains("To: me@example.org"));
    assert!(text.contains("Message-ID: <"));
    assert!(text.contains("Subject: "));
    let parsed = mail_parser::MessageParser::default().parse(&raw).unwrap();
    let body = parsed.body_text(0).unwrap();
    assert!(
        body.contains("https://api.alias.test/confirm?token=00112233445566778899aabbccddeeff")
    );
    assert!(body.contains("이메일 별칭"));
    assert!(parsed.subject().unwrap().contains("확인"));
}

#[test]
fn labels_are_trimmed_and_limited() {
    assert_eq!(clean_label("  Shopping ").unwrap(), "Shopping");
    assert_eq!(clean_label("").unwrap(), "");
    assert!(clean_label(&"x".repeat(MAX_LABEL + 1)).is_err());
    assert!(clean_label("a\nb").is_err());
    assert!(clean_label(&"가".repeat(MAX_LABEL)).is_ok());
}

#[test]
fn tokens_in_links_have_one_shape() {
    assert!(token_is_plausible(&random_hex(16)));
    assert!(!token_is_plausible("short"));
    assert!(!token_is_plausible(&"g".repeat(32)));
    assert!(!token_is_plausible(&format!("{}\"", "a".repeat(31))));
}
