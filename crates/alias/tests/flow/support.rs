use crate::common::Harness;

pub(super) const REAL: &str = "real.person@example.org";
pub(super) const SENDER: &str = "ann@sender.example";

/// An account with a confirmed address and one alias: the alias's address.
pub(super) async fn ready(harness: &Harness, account: &str) -> (String, String) {
    harness.verify(account, REAL).await;
    let alias = harness.alias(account, "Shopping").await;
    (
        alias["address"].as_str().unwrap().to_owned(),
        alias["id"].as_str().unwrap().to_owned(),
    )
}

pub(super) fn sent_text(harness: &Harness, index: usize) -> String {
    String::from_utf8_lossy(&harness.capture.sent()[index].raw).into_owned()
}
