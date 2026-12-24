//! Signing in with Google, end to end (`docs/federated-sign-in.md`): the client library against the real service, with
//! a pretend Google whose test key the service trusts. Every promise of the design's section 3 that the server alone
//! cannot break is tried here against a server that does its worst through SQL.

use account::{
    Account, ApprovalProgress, Collection, ErrorKind, JoinProgress, Reauth, SyncEngine,
    crypto::ApproverKeys,
    schema::{BookmarkKind, BookmarkRecord, Schema},
    sync::MemoryStore,
};
use serde_json::json;

#[path = "providers/support.rs"]
mod support;

use support::*;

/// Why a call that had to fail failed.
fn failure<T>(result: account::Result<T>) -> ErrorKind {
    match result {
        Ok(_) => panic!("the call worked"),
        Err(error) => error.kind(),
    }
}

fn engine(account: &Account) -> SyncEngine<MemoryStore> {
    SyncEngine::new(
        account.clone(),
        MemoryStore::new(account.device_id().unwrap()),
    )
}

fn put_bookmark(engine: &mut SyncEngine<MemoryStore>, account: &Account, title: &str, at: u64) {
    let record = BookmarkRecord {
        kind: BookmarkKind::Page,
        title: title.into(),
        url: Some("https://example.com/".into()),
        parent: None,
        position: 0.0,
        added_at: Some(at),
        visited_at: None,
    }
    .to_record(account.record_ids().random(), at)
    .unwrap();
    engine.store_mut().put(Collection::Bookmarks, record);
    assert!(engine.sync_all().is_ok());
}

fn titles(engine: &mut SyncEngine<MemoryStore>) -> Vec<String> {
    assert!(engine.sync_all().is_ok());
    engine
        .store()
        .live(Collection::Bookmarks)
        .iter()
        .map(|record| BookmarkRecord::from_record(record).unwrap().title)
        .collect()
}

#[test]
fn a_google_account_reaches_a_second_device_through_a_join() {
    let server = google_server();
    let (mac, _) = make_account(&server, "g-100", "kim@gmail.com");
    let mut on_mac = engine(&mac);
    put_bookmark(
        &mut on_mac,
        &mac,
        "from the Mac",
        server.state.clock.now() * 1000,
    );

    let phone = pending(&server, "Phone", "g-100", "kim@gmail.com");
    assert!(phone.account_has_keys() && !phone.account_has_password());
    let phone = join(&mac, phone);
    assert_eq!(titles(&mut engine(&phone)), ["from the Mac"]);
    // The Mac sees the phone as a device with a proof made with the account key: a send-tab target.
    let devices = mac.devices().unwrap();
    assert!(
        devices
            .iter()
            .any(|device| device.name == "Phone" && device.verified)
    );
}

#[test]
fn a_device_without_the_key_may_not_sync_or_widen_its_session() {
    let server = google_server();
    make_account(&server, "g-200", "lee@gmail.com");
    let token = token(&server, "g-200", "lee@gmail.com");
    let (status, answer) = http(
        &server,
        "POST",
        "/v1/auth/provider",
        Some(json!({
            "provider": "google", "id_token": token.id_token, "nonce": token.nonce,
            "device": wire_device("Tablet", "ios"),
        })),
        None,
    );
    assert_eq!(status, 200, "{answer}");
    assert_eq!(answer["enrolled"], false);
    assert_eq!(answer["session"]["scopes"], json!(["account", "join"]));
    let access = answer["session"]["access_token"].as_str().unwrap();
    assert_eq!(http(&server, "GET", "/v1/sync", None, Some(access)).0, 403);
    assert_eq!(http(&server, "GET", "/v1/join", None, Some(access)).0, 403);
    let (status, _) = http(
        &server,
        "POST",
        "/v1/sessions/refresh",
        Some(json!({ "refresh_token": answer["session"]["refresh_token"], "scopes": ["sync"] })),
        None,
    );
    assert_eq!(
        status, 403,
        "a refresh cannot give a scope the device may not hold"
    );
    // The same nonce again: spent.
    let (status, answer) = http(
        &server,
        "POST",
        "/v1/auth/provider",
        Some(json!({
            "provider": "google", "id_token": token.id_token, "nonce": token.nonce,
            "device": wire_device("Tablet", "ios"),
        })),
        None,
    );
    assert_eq!(
        (status, answer["error"]["code"].as_str()),
        (401, Some("invalid_identity"))
    );
}

#[test]
fn a_server_that_swaps_the_joining_key_shows_two_different_codes() {
    let server = google_server();
    let (mac, _) = make_account(&server, "g-300", "park@gmail.com");
    let phone = pending(&server, "Phone", "g-300", "park@gmail.com");
    let mut request = phone.request_join().unwrap();
    // The operator puts its own key and a commitment it can open in the request before the Mac looks.
    let intruder = account::DeviceKeys::generate();
    let intruder_nonce = [7u8; 32];
    let intruder_key = intruder.public_key();
    let commitment = account::crypto::join_commitment(&intruder_key, &intruder_nonce);
    let id = request.id.clone();
    server.sql(move |conn| {
        conn.execute(
            "UPDATE join_requests SET public_key = ?2, commitment = ?3 WHERE id = ?1",
            sid_server::rusqlite::params![id, intruder_key.to_vec(), commitment.to_vec()],
        )
        .unwrap();
    });
    let entry = mac.join_requests().unwrap().remove(0);
    let mut approval = mac.begin_approval(entry).unwrap();
    let JoinProgress::Code(phone_code) = phone.wait_for_join(&mut request, 5).unwrap() else {
        panic!("the phone shows no code");
    };
    // The phone revealed its own nonce, which does not open the operator's commitment: the Mac refuses to show a
    // code at all. An operator that also swaps the revealed nonce for its own gets a code, but another one.
    assert_eq!(
        mac.approval_code(&mut approval, 0).unwrap_err().kind(),
        ErrorKind::Protocol
    );
    let id = request.id.clone();
    server.sql(move |conn| {
        conn.execute(
            "UPDATE join_requests SET requester_nonce = ?2 WHERE id = ?1",
            sid_server::rusqlite::params![id, intruder_nonce.to_vec()],
        )
        .unwrap();
    });
    let ApprovalProgress::Code(mac_code) = mac.approval_code(&mut approval, 0).unwrap() else {
        panic!("the Mac shows no code");
    };
    assert_ne!(phone_code, mac_code);
}

#[test]
fn a_grant_the_server_made_itself_does_not_open() {
    let server = google_server();
    let (mac, _) = make_account(&server, "g-400", "choi@gmail.com");
    let phone = pending(&server, "Phone", "g-400", "choi@gmail.com");
    let mut request = phone.request_join().unwrap();
    let entry = mac.join_requests().unwrap().remove(0);
    let mut approval = mac.begin_approval(entry).unwrap();
    assert!(matches!(
        phone.wait_for_join(&mut request, 5).unwrap(),
        JoinProgress::Code(_)
    ));
    assert!(matches!(
        mac.approval_code(&mut approval, 5).unwrap(),
        ApprovalProgress::Code(_)
    ));
    mac.grant_join(&approval).unwrap();
    // The operator swaps the grant for a key of its own, sealed to the phone's public key, under the approver's name.
    let phone_key: Vec<u8> = {
        let device = phone.device_id().to_owned();
        server.sql(move |conn| {
            conn.query_row(
                "SELECT public_key FROM devices WHERE id = ?1",
                [device],
                |row| row.get(0),
            )
            .unwrap()
        })
    };
    let forger = ApproverKeys::generate();
    let mut forged = forger
        .seal_grant(
            &phone_key.try_into().unwrap(),
            phone.device_id(),
            &request.id,
            &account::AccountKey::generate(),
        )
        .unwrap();
    let id = request.id.clone();
    let real_approver: Vec<u8> = server.sql(move |conn| {
        conn.query_row(
            "SELECT approver_key FROM join_requests WHERE id = ?1",
            [id],
            |row| row.get(0),
        )
        .unwrap()
    });
    forged[1..33].copy_from_slice(&real_approver);
    let id = request.id.clone();
    server.sql(move |conn| {
        conn.execute(
            "UPDATE join_requests SET sealed = ?2 WHERE id = ?1",
            sid_server::rusqlite::params![id, forged],
        )
        .unwrap();
    });
    assert_eq!(
        phone.wait_for_join(&mut request, 0).unwrap(),
        JoinProgress::Granted
    );
    assert_eq!(failure(phone.finish_join(&request)), ErrorKind::Protocol);
}

#[test]
fn the_recovery_key_unlocks_a_device_without_signing_others_out() {
    let server = google_server();
    let (mac, recovery_key) = make_account(&server, "g-500", "jung@gmail.com");
    let mut on_mac = engine(&mac);
    put_bookmark(&mut on_mac, &mac, "kept", server.state.clock.now() * 1000);
    let phone = pending(&server, "Phone", "g-500", "jung@gmail.com");
    assert!(phone.account_has_recovery_key());
    let phone = phone.unlock_with_recovery_key(&recovery_key).unwrap();
    assert_eq!(titles(&mut engine(&phone)), ["kept"]);
    assert_eq!(mac.devices().unwrap().len(), 2, "the Mac stays signed in");
    // A wrong recovery key on another device: refused.
    let tablet = pending(&server, "Tablet", "g-500", "jung@gmail.com");
    let wrong = account::RecoveryKey::generate().display();
    assert_eq!(
        failure(tablet.unlock_with_recovery_key(&wrong)),
        ErrorKind::InvalidCredentials
    );
}

#[test]
fn an_account_made_on_the_website_gets_its_keys_from_its_first_app_device() {
    let server = google_server();
    let token = token(&server, "g-600", "han@gmail.com");
    let (_, signed) = http(
        &server,
        "POST",
        "/v1/auth/provider",
        Some(json!({
            "provider": "google", "id_token": token.id_token, "nonce": token.nonce,
            "device": wire_device("Sid website", "web"),
        })),
        None,
    );
    assert_eq!(signed["status"], "none");
    let (status, made) = http(
        &server,
        "POST",
        "/v1/accounts",
        Some(
            json!({ "identity": { "ticket": signed["signup"] }, "device": wire_device("Sid website", "web") }),
        ),
        None,
    );
    assert_eq!(status, 201, "{made}");
    assert_eq!(made["enrolled"], false);
    assert_eq!(made["session"]["scopes"], json!(["account"]));
    let web = made["session"]["access_token"].as_str().unwrap();
    assert_eq!(
        http(&server, "GET", "/v1/account", None, Some(web)).1["keys"],
        false
    );
    // The website may not make keys.
    let (status, _) = http(
        &server,
        "POST",
        "/v1/account/keys",
        Some(json!({})),
        Some(web),
    );
    assert!(status == 403 || status == 400, "{status}");

    let mac = pending(&server, "Mac", "g-600", "han@gmail.com");
    assert!(!mac.account_has_keys());
    let made = mac.make_keys().unwrap();
    let mac = made.account;
    let mut on_mac = engine(&mac);
    put_bookmark(&mut on_mac, &mac, "first", server.state.clock.now() * 1000);
    let phone = join(&mac, pending(&server, "Phone", "g-600", "han@gmail.com"));
    assert_eq!(titles(&mut engine(&phone)), ["first"]);
    // The recovery key of the keys the Mac made works too.
    let tablet = pending(&server, "Tablet", "g-600", "han@gmail.com");
    assert!(tablet.unlock_with_recovery_key(&made.recovery_key).is_ok());
}

#[test]
fn deleting_needs_a_fresh_sign_in_with_the_accounts_own_identity() {
    let server = google_server();
    let (mac, _) = make_account(&server, "g-700", "yoon@gmail.com");
    make_account(&server, "g-701", "other@gmail.com");
    // Someone else's Google account, and a token whose nonce is spent: refused.
    let other = token(&server, "g-701", "other@gmail.com");
    assert_eq!(
        mac.delete_account_with(Reauth::Identity(&other))
            .unwrap_err()
            .kind(),
        ErrorKind::Server
    );
    let fresh = token(&server, "g-700", "yoon@gmail.com");
    let spent = fresh.clone();
    mac.link_identity(&fresh).unwrap();
    assert!(mac.delete_account_with(Reauth::Identity(&spent)).is_err());
    assert!(mac.is_signed_in());
    mac.delete_account_with(Reauth::Identity(&token(&server, "g-700", "yoon@gmail.com")))
        .unwrap();
    assert!(!mac.is_signed_in());
}

#[test]
fn starting_over_erases_everything_and_makes_new_keys() {
    let server = google_server();
    let (mac, _) = make_account(&server, "g-800", "kang@gmail.com");
    let mut on_mac = engine(&mac);
    put_bookmark(&mut on_mac, &mac, "lost", server.state.clock.now() * 1000);
    let phone = pending(&server, "Phone", "g-800", "kang@gmail.com");
    let started = phone
        .start_over(&token(&server, "g-800", "kang@gmail.com"))
        .unwrap();
    assert!(titles(&mut engine(&started.account)).is_empty());
    assert_eq!(mac.devices().unwrap_err().kind(), ErrorKind::SignedOut);
    // The new recovery key is the one that works now.
    let tablet = pending(&server, "Tablet", "g-800", "kang@gmail.com");
    assert!(
        tablet
            .unlock_with_recovery_key(&started.recovery_key)
            .is_ok()
    );
}

#[test]
fn a_password_account_links_google_and_is_never_joined_by_address() {
    let server = google_server();
    let registered =
        Account::register(server.config("MacBook"), "lim@gmail.com", "a long password").unwrap();
    let mac = registered.account;
    // Google with the same address does not reach the password account by itself.
    let signup = match Account::sign_in_with_provider(
        device(&server, "Phone", "ios"),
        &token(&server, "g-900", "lim@gmail.com"),
    )
    .unwrap()
    {
        account::ProviderSignIn::NoAccount(signup) => signup,
        account::ProviderSignIn::Pending(_) => panic!("joined by address"),
    };
    assert_eq!(failure(signup.create()), ErrorKind::EmailTaken);
    // Linked while signed in, Google then signs the phone in, and the password unlocks it.
    let linked = mac
        .link_identity(&token(&server, "g-900", "lim@gmail.com"))
        .unwrap();
    assert_eq!(linked.provider, "google");
    let phone = pending(&server, "Phone", "g-900", "lim@gmail.com");
    assert!(phone.account_has_password());
    let phone = phone.unlock_with_password("a long password").unwrap();
    assert!(
        phone
            .devices()
            .unwrap()
            .iter()
            .any(|device| device.current && device.verified)
    );
    // The last way in cannot be unlinked from an account without a password; this one has a password.
    mac.unlink_identity(&linked.id).unwrap();
    let info = mac.info().unwrap();
    assert!(info.identities.is_empty() && info.password);
}

#[test]
fn a_server_closed_to_the_public_takes_the_invite_with_a_google_sign_up() {
    let server = sid_interop::TestServer::with(|config| {
        config.oidc.google_client_ids = vec![CLIENT.into()];
        config.oidc.fixed_keys = Some(sid_server::oidc::testing::jwks());
        config.invite_code = Some("beta-123".into());
    });
    let signup = match Account::sign_in_with_provider(
        device(&server, "Mac", "macos"),
        &token(&server, "g-1000", "seo@gmail.com"),
    )
    .unwrap()
    {
        account::ProviderSignIn::NoAccount(signup) => signup,
        account::ProviderSignIn::Pending(_) => panic!("the identity had an account"),
    };
    // Without the invite, or with a wrong one, the server refuses before it spends the ticket: the same sign-up
    // tries again.
    assert_eq!(failure(signup.create()), ErrorKind::RegistrationClosed);
    assert_eq!(
        failure(signup.create_with_invite(Some("wrong"))),
        ErrorKind::RegistrationClosed
    );
    let made = signup.create_with_invite(Some(" beta-123 ")).unwrap();
    assert!(made.account.is_signed_in());
}

#[test]
fn while_the_server_keeps_a_copy_a_new_device_needs_only_the_sign_in() {
    let server = google_server();
    let (mac, _) = make_account(&server, "g-900", "min@gmail.com");
    // Nothing is kept until the person chooses: until then the account is end-to-end encrypted.
    assert_eq!(mac.info().unwrap().key_copy, Some(false));
    assert!(!pending(&server, "Tablet", "g-900", "min@gmail.com").account_has_key_copy());

    mac.store_key_copy().expect("the copy is kept");
    assert_eq!(mac.info().unwrap().key_copy, Some(true));
    let mut on_mac = engine(&mac);
    let now = server.state.clock.now() * 1000;
    put_bookmark(&mut on_mac, &mac, "from the Mac", now);

    let phone = pending(&server, "Phone", "g-900", "min@gmail.com");
    assert!(phone.account_has_key_copy());
    let phone = phone.unlock_with_key_copy().expect("the phone takes the copy");
    assert_eq!(titles(&mut engine(&phone)), ["from the Mac"]);
    let devices = mac.devices().unwrap();
    assert!(
        devices
            .iter()
            .any(|device| device.name == "Phone" && device.verified)
    );

    // End-to-end encryption on, from any device that holds the key: a new one must be let in.
    phone.delete_key_copy().expect("the copy goes");
    assert_eq!(mac.info().unwrap().key_copy, Some(false));
    let watch = pending(&server, "Watch", "g-900", "min@gmail.com");
    assert!(!watch.account_has_key_copy());
    assert_eq!(failure(watch.unlock_with_key_copy()), ErrorKind::Server);
}

#[test]
fn only_a_device_with_the_key_keeps_or_removes_a_copy_and_the_website_never_takes_it() {
    let server = google_server();
    let (mac, _) = make_account(&server, "g-910", "bae@gmail.com");
    mac.store_key_copy().unwrap();
    let sign_in = |platform: &str| {
        let token = token(&server, "g-910", "bae@gmail.com");
        let (status, answer) = http(
            &server,
            "POST",
            "/v1/auth/provider",
            Some(json!({
                "provider": "google", "id_token": token.id_token, "nonce": token.nonce,
                "device": wire_device("Elsewhere", platform),
            })),
            None,
        );
        assert_eq!(status, 200, "{answer}");
        answer["session"]["access_token"].as_str().unwrap().to_owned()
    };
    let pending_token = sign_in("windows");
    let body = json!({ "key": "A".repeat(43), "ak_check": "A".repeat(43) });
    let path = "/v1/account/key-copy";
    assert_eq!(
        http(&server, "PUT", path, Some(body), Some(&pending_token)).0,
        403,
        "a device without the key stores none"
    );
    assert_eq!(
        http(&server, "DELETE", path, None, Some(&pending_token)).0,
        403
    );
    let take = "/v1/account/key-copy/take";
    assert_eq!(
        http(&server, "POST", take, None, Some(&sign_in("web"))).0,
        403,
        "the website holds no key"
    );
    assert_eq!(http(&server, "POST", take, None, Some(&pending_token)).0, 200);
    assert_eq!(mac.info().unwrap().key_copy, Some(true));
}

#[test]
fn starting_over_drops_the_kept_copy() {
    let server = google_server();
    let (mac, _) = make_account(&server, "g-920", "oh@gmail.com");
    mac.store_key_copy().unwrap();
    let phone = pending(&server, "Phone", "g-920", "oh@gmail.com");
    let made = phone
        .start_over(&token(&server, "g-920", "oh@gmail.com"))
        .expect("new keys");
    assert_eq!(made.account.info().unwrap().key_copy, Some(false));
    assert!(!pending(&server, "Tablet", "g-920", "oh@gmail.com").account_has_key_copy());
}

