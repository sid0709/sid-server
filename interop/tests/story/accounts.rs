//! Passwords, recovery, sessions, erasure, deletion and verification.

use super::*;

#[test]
fn changing_the_password_keeps_the_data_and_signs_the_other_devices_out() {
    let server = TestServer::start();
    let (mac, _) = sign_up(&server, EMAIL);
    let phone = Account::login(server.config("iPhone"), EMAIL, PASSWORD).unwrap();
    let mut on_mac = engine(&mac);
    let (_, record) = bookmark(
        &mac.record_ids(),
        "kept",
        "https://k.example/",
        now_ms(&server),
    );
    on_mac.store_mut().put(Collection::Bookmarks, record);
    on_mac.sync_all();

    let wrong = mac
        .change_password("not the password", "a brand new passphrase")
        .unwrap_err();
    assert_eq!(wrong.kind(), ErrorKind::InvalidCredentials);
    assert!(matches!(
        mac.change_password(PASSWORD, "short"),
        Err(Error::Invalid(_))
    ));
    mac.change_password(PASSWORD, "a brand new passphrase")
        .unwrap();

    // The phone is out; the Mac is still in; the old password is dead and the new one works.
    assert_eq!(phone.devices().unwrap_err().kind(), ErrorKind::SignedOut);
    assert!(!phone.is_signed_in());
    assert!(mac.devices().is_ok());
    assert_eq!(
        Account::login(server.config("iPad"), EMAIL, PASSWORD)
            .err()
            .unwrap()
            .kind(),
        ErrorKind::InvalidCredentials
    );
    let ipad = Account::login(server.config("iPad"), EMAIL, "a brand new passphrase").unwrap();
    // The data was not re-encrypted and is readable on the new device.
    let mut on_ipad = engine(&ipad);
    on_ipad.sync_all();
    assert_eq!(titles(&on_ipad), ["kept"]);
}

#[test]
fn the_recovery_key_brings_back_an_account_whose_password_is_lost() {
    let server = TestServer::start();
    let (mac, recovery_key) = sign_up(&server, EMAIL);
    assert_eq!(recovery_key.split('-').count(), 14);
    let mut on_mac = engine(&mac);
    let (_, record) = bookmark(
        &mac.record_ids(),
        "survives",
        "https://s.example/",
        now_ms(&server),
    );
    on_mac.store_mut().put(Collection::Bookmarks, record);
    on_mac.sync_all();

    // A typo is caught before anything is sent; a wrong key is refused like a wrong password.
    let mut typo = recovery_key.clone().into_bytes();
    typo[0] = if typo[0] == b'A' { b'B' } else { b'A' };
    let typo = String::from_utf8(typo).unwrap();
    assert!(matches!(
        Account::recover(
            server.config("New Mac"),
            EMAIL,
            &typo,
            "another long password"
        ),
        Err(Error::RecoveryKeyTypo)
    ));
    let other_key = account::RecoveryKey::generate().display();
    assert_eq!(
        Account::recover(
            server.config("New Mac"),
            EMAIL,
            &other_key,
            "another long password"
        )
        .err()
        .unwrap()
        .kind(),
        ErrorKind::InvalidCredentials
    );

    let revived = Account::recover(
        server.config("New Mac"),
        EMAIL,
        &recovery_key.to_lowercase().replace('-', " "),
        "another long password",
    )
    .unwrap();
    // Every older session is gone; the data decrypts with the account key that came out of the recovery wrap.
    assert_eq!(mac.info().unwrap_err().kind(), ErrorKind::SignedOut);
    assert_eq!(
        Account::login(server.config("x"), EMAIL, PASSWORD)
            .err()
            .unwrap()
            .kind(),
        ErrorKind::InvalidCredentials
    );
    let mut on_revived = engine(&revived);
    on_revived.sync_all();
    assert_eq!(titles(&on_revived), ["survives"]);
    assert_eq!(revived.devices().unwrap().len(), 1);

    // The same key still works, and can be replaced; the replaced one stops working.
    let new_key = revived
        .rotate_recovery_key("another long password")
        .unwrap();
    assert_ne!(new_key, recovery_key);
    assert_eq!(
        Account::recover(
            server.config("Again"),
            EMAIL,
            &recovery_key,
            "yet another password"
        )
        .err()
        .unwrap()
        .kind(),
        ErrorKind::InvalidCredentials
    );
    Account::recover(
        server.config("Again"),
        EMAIL,
        &new_key,
        "yet another password",
    )
    .unwrap();
}

#[test]
fn a_removed_device_is_signed_out_at_once_and_its_tabs_disappear() {
    let server = TestServer::start();
    let (mac, _) = sign_up(&server, EMAIL);
    let states: Arc<Mutex<Vec<bool>>> = Arc::default();
    let mut config = server.config("iPhone");
    let seen = Arc::clone(&states);
    config.on_state = Some(Arc::new(move |state| {
        seen.lock().unwrap().push(state.is_some())
    }));
    let phone = Account::login(config, EMAIL, PASSWORD).unwrap();
    let (mut on_mac, mut on_phone) = (engine(&mac), engine(&phone));
    let t = now_ms(&server);
    on_phone.store_mut().put(
        Collection::Tabs,
        TabsRecord::of("iPhone", "ios", vec![], t)
            .to_record(phone.device_id().unwrap(), t)
            .unwrap(),
    );
    assert!(on_phone.sync_all().is_ok());
    on_mac.sync_all();
    assert_eq!(on_mac.store().live(Collection::Tabs).len(), 1);

    mac.remove_device(&phone.device_id().unwrap()).unwrap();
    assert_eq!(phone.info().unwrap_err().kind(), ErrorKind::SignedOut);
    assert_eq!(
        states.lock().unwrap().last(),
        Some(&false),
        "the host was told to forget the session"
    );
    on_mac.sync_all();
    assert!(
        on_mac.store().live(Collection::Tabs).is_empty(),
        "its open tabs are no longer listed"
    );
    assert_eq!(mac.devices().unwrap().len(), 1);

    // Signing out everywhere signs the Mac out too.
    let again = Account::login(server.config("iPad"), EMAIL, PASSWORD).unwrap();
    mac.sign_out_everywhere().unwrap();
    assert!(!mac.is_signed_in());
    assert_eq!(again.info().unwrap_err().kind(), ErrorKind::SignedOut);
}

#[test]
fn a_full_account_a_wrong_clock_and_wrong_passwords_are_reported_as_what_they_are() {
    let server = TestServer::with(|config| config.quota_bytes = 3_000);
    let (mac, _) = sign_up(&server, EMAIL);
    let mut on_mac = engine(&mac);
    let t = now_ms(&server);

    // A clock three days ahead: the record is refused by itself and the report says why.
    let (_, ahead) = bookmark(
        &mac.record_ids(),
        "future",
        "https://f.example/",
        t + 3 * 86_400_000,
    );
    on_mac.store_mut().put(Collection::Bookmarks, ahead);
    let report = on_mac.sync_all();
    assert!(
        report
            .report(Collection::Bookmarks)
            .unwrap()
            .clock_is_ahead()
    );

    // More than the account may hold: the error says so, and the edits wait for the next pass.
    for index in 0..40 {
        let (_, record) = bookmark(
            &mac.record_ids(),
            &format!("page {index}"),
            &format!("https://p{index}.example/"),
            t,
        );
        on_mac.store_mut().put(
            Collection::History,
            PlainRecord::new(record.id, t, 1, record.data),
        );
    }
    let report = on_mac.sync_all();
    let error = report.first_error().expect("the quota is hit");
    assert_eq!(error.kind(), ErrorKind::QuotaExceeded);
    assert!(!error.is_transient());
    assert!(mac.info().unwrap().quota.limit == 3_000);

    // Wrong passwords: the same error for a known and an unknown email, then a lock.
    let known = Account::login(server.config("x"), EMAIL, "wrong password!")
        .err()
        .unwrap();
    let unknown = Account::login(server.config("x"), "nobody@example.com", "wrong password!")
        .err()
        .unwrap();
    assert_eq!(
        (known.kind(), unknown.kind()),
        (ErrorKind::InvalidCredentials, ErrorKind::InvalidCredentials)
    );
    for _ in 0..4 {
        let _ = Account::login(server.config("x"), EMAIL, "wrong password!");
    }
    let locked = Account::login(server.config("x"), EMAIL, "wrong password!")
        .err()
        .unwrap();
    assert_eq!(locked.kind(), ErrorKind::Locked);
    assert!(locked.retry_after().is_some());
    let even_right = Account::login(server.config("x"), EMAIL, PASSWORD)
        .err()
        .unwrap();
    assert_eq!(
        even_right.kind(),
        ErrorKind::Locked,
        "a lock does not reveal the password"
    );
    server.advance(60);
    assert!(Account::login(server.config("x"), EMAIL, PASSWORD).is_ok());

    // An address that is taken, a password that is too short, an http address that is not on this machine.
    assert_eq!(
        Account::register(server.config("y"), EMAIL, PASSWORD)
            .err()
            .unwrap()
            .kind(),
        ErrorKind::EmailTaken
    );
    assert!(matches!(
        Account::register(server.config("y"), "new@example.com", "short"),
        Err(Error::Invalid(_))
    ));
    let remote = account::AccountConfig::new("http://sid.example", "z", "linux");
    assert!(matches!(
        Account::register(remote, "new@example.com", PASSWORD),
        Err(Error::Invalid(_))
    ));
}

#[test]
fn sessions_refresh_themselves_and_survive_a_restart() {
    let server = TestServer::start();
    let saved: Arc<Mutex<Vec<account::SessionState>>> = Arc::default();
    let mut config = server.config("MacBook");
    let keep = Arc::clone(&saved);
    config.on_state = Some(Arc::new(move |state| {
        if let Some(state) = state {
            keep.lock().unwrap().push(state.clone());
        }
    }));
    let mac = Account::register(config.clone(), EMAIL, PASSWORD)
        .unwrap()
        .account;
    assert_eq!(saved.lock().unwrap().len(), 1);
    let first = saved.lock().unwrap()[0].clone();

    // Twenty minutes later the access token has expired: the next call refreshes, and the host is told of the
    // rotated refresh token.
    server.advance(20 * 60);
    assert!(mac.info().is_ok());
    let states = saved.lock().unwrap().clone();
    assert!(states.len() >= 2);
    let latest = states.last().unwrap().clone();
    assert_ne!(latest.refresh_token, first.refresh_token);
    assert_ne!(latest.access_token, first.access_token);

    // After a restart the host hands the latest state back and the session continues.
    let resumed = Account::resume(config.clone(), latest).unwrap();
    assert_eq!(resumed.device_id().unwrap(), mac.device_id().unwrap());
    assert!(resumed.info().is_ok());

    // A token for another service carries only what it needs, and the account's own session goes on.
    let relay = resumed.scoped_access_token(&["relay"]).unwrap();
    assert!(relay.access_token.starts_with("v1."));
    assert!(resumed.info().is_ok());

    // The state the host saved first holds a refresh token that was already used: a stolen copy would be refused.
    server.advance(60);
    let stale = Account::resume(config, first).unwrap();
    assert_eq!(stale.info().unwrap_err().kind(), ErrorKind::SignedOut);
    // ... and the replay is taken as a theft: both holders of that session lose it, the real one too.
    assert_eq!(resumed.info().unwrap_err().kind(), ErrorKind::SignedOut);
}

#[test]
fn erasing_the_servers_copy_makes_every_device_upload_its_own_again() {
    let server = TestServer::start();
    let (mac, _) = sign_up(&server, EMAIL);
    let phone = Account::login(server.config("iPhone"), EMAIL, PASSWORD).unwrap();
    let (mut on_mac, mut on_phone) = (engine(&mac), engine(&phone));
    let t = now_ms(&server);
    let (_, record) = bookmark(&mac.record_ids(), "mine", "https://m.example/", t);
    on_mac.store_mut().put(Collection::Bookmarks, record);
    on_mac.sync_all();
    on_phone.sync_all();
    assert_eq!(titles(&on_phone), ["mine"]);

    // "Reset sync" on the Mac erases the server's copy. The phone notices, and puts its copy up again.
    mac.reset_sync_data().unwrap();
    let report = on_phone.sync_all();
    assert!(report.report(Collection::Bookmarks).unwrap().wiped);
    assert_eq!(report.report(Collection::Bookmarks).unwrap().pushed, 1);
    on_mac.sync_all();
    assert_eq!(titles(&on_mac), ["mine"]);
    assert_eq!(
        mac.info().unwrap().quota.used,
        phone.info().unwrap().quota.used
    );
}

#[test]
fn deleting_the_account_removes_everything_and_frees_the_address() {
    let server = TestServer::start();
    let (mac, _) = sign_up(&server, EMAIL);
    let mut on_mac = engine(&mac);
    let (_, record) = bookmark(
        &mac.record_ids(),
        "bye",
        "https://b.example/",
        now_ms(&server),
    );
    on_mac.store_mut().put(Collection::Bookmarks, record);
    on_mac.sync_all();
    assert_eq!(
        mac.delete_account("wrong password").unwrap_err().kind(),
        ErrorKind::InvalidCredentials
    );
    assert!(mac.is_signed_in());
    mac.delete_account(PASSWORD).unwrap();
    assert!(!mac.is_signed_in());
    assert_eq!(
        Account::login(server.config("x"), EMAIL, PASSWORD)
            .err()
            .unwrap()
            .kind(),
        ErrorKind::InvalidCredentials
    );
    let (fresh, _) = sign_up(&server, EMAIL);
    assert_eq!(
        engine(&fresh).sync_all().applied(),
        0,
        "nothing of the old account is left"
    );
}

#[test]
fn verification_mail_gates_the_account_until_the_link_is_used() {
    use sid_server::config::{EmailVerification, SmtpConfig};
    let server = TestServer::with(|config| {
        config.email_verification = EmailVerification::Required;
        config.smtp = Some(SmtpConfig {
            url: "smtp://unused".into(),
            from: "Sid <no-reply@example.com>".into(),
        });
        config.public_url = "http://sid.test".into();
    });
    let (mac, _) = sign_up(&server, EMAIL);
    let mut on_mac = engine(&mac);
    let (_, record) = bookmark(
        &mac.record_ids(),
        "waits",
        "https://w.example/",
        now_ms(&server),
    );
    on_mac.store_mut().put(Collection::Bookmarks, record);
    let report = on_mac.sync_all();
    assert_eq!(
        report.first_error().unwrap().kind(),
        ErrorKind::EmailUnverified
    );

    let mails = server.mailer.sent();
    assert_eq!(mails.len(), 1);
    let link = mails[0]
        .text
        .lines()
        .find(|line| line.starts_with("http://sid.test/"))
        .unwrap();
    let token = link.split("token=").nth(1).unwrap();
    // The link opens a page; confirming is a POST (what the page's button sends).
    let verify = format!("{}/v1/verify", server.url);
    let answer = ureq::post(&verify)
        .content_type("application/json")
        .send(format!("{{\"token\":\"{token}\"}}").as_bytes())
        .unwrap();
    assert_eq!(answer.status().as_u16(), 204);
    assert!(on_mac.sync_all().is_ok());
    assert!(mac.info().unwrap().verified);
    // Asking for the mail again when verified does nothing; the first call after reset-up works.
    mac.resend_verification().unwrap();
}
