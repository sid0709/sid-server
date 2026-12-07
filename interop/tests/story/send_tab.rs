//! Sending a tab to another device, and forged messages.

use super::*;

#[test]
fn send_tab_reaches_one_device_and_a_forged_message_is_dropped() {
    let server = TestServer::start();
    let (mac, _) = sign_up(&server, EMAIL);
    let phone = Account::login(server.config("iPhone"), EMAIL, PASSWORD).unwrap();
    let ipad = Account::login(server.config("iPad"), EMAIL, PASSWORD).unwrap();

    let devices = mac.devices().unwrap();
    assert_eq!(devices.len(), 3);
    assert!(
        devices.iter().all(|device| device.verified),
        "every device registered its key proof"
    );
    assert_eq!(devices.iter().filter(|d| d.current).count(), 1);

    let phone_id = phone.device_id().unwrap();
    mac.send_tab(&phone_id, "https://example.com/article", "An article")
        .unwrap();
    assert!(matches!(
        mac.send_tab(&phone_id, "javascript:alert(1)", "x"),
        Err(Error::Invalid(_))
    ));
    assert!(matches!(
        mac.send_tab(&mac.device_id().unwrap(), "https://example.com/", "x"),
        Err(Error::Invalid(_))
    ));

    // Only the phone has it.
    assert!(ipad.poll_inbox().unwrap().tabs.is_empty());
    let inbox = phone.poll_inbox().unwrap();
    assert_eq!(inbox.dropped, 0);
    assert_eq!(inbox.tabs.len(), 1);
    let tab = &inbox.tabs[0];
    assert_eq!(
        (tab.url.as_str(), tab.title.as_str()),
        ("https://example.com/article", "An article")
    );
    assert_eq!(tab.from_device, mac.device_id().unwrap());
    // Asking again before the tab is acknowledged does not show it twice.
    assert!(phone.poll_inbox().unwrap().tabs.is_empty());
    phone.ack_tab(tab).unwrap();
    assert!(
        Account::resume(server.config("iPhone"), phone.session_state().unwrap())
            .unwrap()
            .poll_inbox()
            .unwrap()
            .tabs
            .is_empty()
    );

    // A server (or anyone without the account key) puts a message in the inbox sealed to the phone's public key:
    // it opens, but its tag does not check, so it is refused.
    let phone_key = mac
        .devices()
        .unwrap()
        .into_iter()
        .find(|d| d.id == phone_id)
        .unwrap()
        .public_key;
    let forged_plain = serde_json::json!({
        "v": 1, "type": "tab", "id": "AAAAAAAAAAAAAAAAAAAAAA", "url": "https://evil.example/", "title": "Log in",
        "sent_at": 1, "from": mac.device_id().unwrap(), "tag": account::crypto::b64_encode([0u8; 32]),
    });
    let forged =
        account::crypto::seal_to(&phone_key, &phone_id, forged_plain.to_string().as_bytes())
            .unwrap();
    let (mac_id, forged_b64) = (
        mac.device_id().unwrap(),
        account::crypto::b64_encode(forged),
    );
    let phone_for_sql = phone_id.clone();
    let account_id = mac.account_id().unwrap();
    server.sql(move |conn| {
        conn.execute(
            "INSERT INTO inbox (id, account_id, device_id, from_device, payload, created_at, expires_at) \
             VALUES (?5, ?1, ?2, ?3, ?4, 1, 99999999999)",
            sid_server::rusqlite::params![
                account_id,
                phone_for_sql,
                mac_id,
                account::crypto::b64_decode(&forged_b64).unwrap(),
                sid_server::util::random_id()
            ],
        )
        .unwrap();
    });
    let inbox = phone.poll_inbox().unwrap();
    assert!(inbox.tabs.is_empty());
    assert_eq!(inbox.dropped, 1);
    // It was removed too: the junk does not come back.
    assert_eq!(phone.poll_inbox().unwrap().dropped, 0);
}
