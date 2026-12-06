//! The client library against the real service: everything a person does with an account, end to end.

use std::{
    collections::BTreeMap,
    sync::{Arc, Mutex, atomic::AtomicBool, mpsc},
    time::Duration,
};

use account::{
    Account, Collection, Error, ErrorKind, PlainRecord, SyncEngine, SyncStore,
    events::ServerEvent,
    schema::{
        BookmarkKind, BookmarkRecord, HistoryRecord, PasswordRecord, RecordIds, RemoteTab, Schema,
        SettingRecord, TabsRecord,
    },
    sync::MemoryStore,
};
use sid_interop::TestServer;

const PASSWORD: &str = "correct horse battery";
const EMAIL: &str = "kim@example.com";

fn sign_up(server: &TestServer, email: &str) -> (Account, String) {
    let registration =
        Account::register(server.config("MacBook"), email, PASSWORD).expect("registration works");
    (registration.account, registration.recovery_key)
}

fn engine(account: &Account) -> SyncEngine<MemoryStore> {
    SyncEngine::new(
        account.clone(),
        MemoryStore::new(account.device_id().unwrap()),
    )
}

fn bookmark(ids: &RecordIds, title: &str, url: &str, at: u64) -> (String, PlainRecord) {
    let id = ids.random();
    let record = BookmarkRecord {
        kind: BookmarkKind::Page,
        title: title.into(),
        url: Some(url.into()),
        parent: None,
        position: 0.0,
        added_at: Some(at),
        visited_at: None,
    }
    .to_record(id.clone(), at)
    .unwrap();
    (id, record)
}

fn history(ids: &RecordIds, url: &str, title: &str, at: u64, visits: u32) -> PlainRecord {
    let page = HistoryRecord {
        url: url.into(),
        title: title.into(),
        last_visit: at,
        visits,
    };
    let id = ids.keyed(Collection::History, &page.natural_key().unwrap());
    page.to_record(id, at).unwrap()
}

fn titles(engine: &SyncEngine<MemoryStore>) -> Vec<String> {
    let mut titles: Vec<String> = engine
        .store()
        .live(Collection::Bookmarks)
        .iter()
        .map(|record| BookmarkRecord::from_record(record).unwrap().title)
        .collect();
    titles.sort();
    titles
}

fn now_ms(server: &TestServer) -> u64 {
    server.state.clock.now() * 1000
}

#[test]
fn two_devices_share_bookmarks_history_passwords_settings_and_tabs() {
    let server = TestServer::start();
    let (mac, _) = sign_up(&server, EMAIL);
    // The second device knows only the email and the password.
    let phone = Account::login(server.config("iPhone"), "  Kim@Example.com ", PASSWORD)
        .expect("sign-in works");
    assert_ne!(mac.device_id().unwrap(), phone.device_id().unwrap());
    let (mut on_mac, mut on_phone) = (engine(&mac), engine(&phone));
    let t = now_ms(&server);

    // The Mac makes a folder with a page in it, history, a password, a setting and shares its tabs.
    let ids = mac.record_ids();
    let folder_id = ids.random();
    let folder = BookmarkRecord {
        kind: BookmarkKind::Folder,
        title: "Work".into(),
        url: None,
        parent: None,
        position: 0.0,
        added_at: Some(t),
        visited_at: None,
    };
    on_mac.store_mut().put(
        Collection::Bookmarks,
        folder.to_record(folder_id.clone(), t).unwrap(),
    );
    let page_id = ids.random();
    let page = BookmarkRecord {
        kind: BookmarkKind::Page,
        title: "Rust".into(),
        url: Some("https://www.rust-lang.org/".into()),
        parent: Some(folder_id.clone()),
        position: 1.0,
        added_at: Some(t),
        visited_at: None,
    };
    on_mac.store_mut().put(
        Collection::Bookmarks,
        page.to_record(page_id.clone(), t + 1).unwrap(),
    );
    on_mac.store_mut().put(
        Collection::History,
        history(&ids, "https://example.com/a", "A", t, 3),
    );
    let login = PasswordRecord {
        origin: "https://mail.example".into(),
        username: "kim".into(),
        password: "hunter2-hunter2".into(),
        totp: None,
    };
    on_mac.store_mut().put(
        Collection::Passwords,
        login
            .to_record(
                ids.keyed(Collection::Passwords, &login.natural_key().unwrap()),
                t,
            )
            .unwrap(),
    );
    let setting = SettingRecord {
        key: "theme".into(),
        value: serde_json::json!("dark"),
    };
    on_mac.store_mut().put(
        Collection::Settings,
        setting
            .to_record(ids.keyed(Collection::Settings, "theme"), t)
            .unwrap(),
    );
    let tabs = TabsRecord::of(
        "MacBook",
        "macos",
        vec![RemoteTab {
            title: "Docs".into(),
            url: "https://docs.rs/".into(),
            pinned: false,
            last_used: Some(t),
            group: None,
        }],
        t,
    );
    on_mac.store_mut().put(
        Collection::Tabs,
        tabs.to_record(mac.device_id().unwrap(), t).unwrap(),
    );

    let report = on_mac.sync_all();
    assert!(report.is_ok(), "{:?}", report.first_error());
    assert_eq!(report.pushed(), 6);
    let again = on_mac.sync_all();
    assert_eq!(again.pushed(), 0, "nothing is pushed twice");
    assert_eq!(again.applied(), 0, "and nothing comes back");

    // The phone gets all of it, decrypted and typed.
    let report = on_phone.sync_all();
    assert!(report.is_ok(), "{:?}", report.first_error());
    assert_eq!(report.applied(), 6);
    assert_eq!(titles(&on_phone), ["Rust", "Work"]);
    let got = BookmarkRecord::from_record(
        on_phone
            .store()
            .get(Collection::Bookmarks, &page_id)
            .unwrap(),
    )
    .unwrap();
    assert_eq!(got, page);
    let got = PasswordRecord::from_record(
        on_phone
            .store()
            .get(
                Collection::Passwords,
                &phone
                    .record_ids()
                    .keyed(Collection::Passwords, &login.natural_key().unwrap()),
            )
            .unwrap(),
    )
    .unwrap();
    assert_eq!(got, login);
    let remote = TabsRecord::from_record(
        on_phone
            .store()
            .get(Collection::Tabs, &mac.device_id().unwrap())
            .unwrap(),
    )
    .unwrap();
    assert_eq!(remote.device_name, "MacBook");
    assert_eq!(remote.tabs[0].url, "https://docs.rs/");
    assert_eq!(
        on_phone.store().live(Collection::History).len(),
        1,
        "history has one record a page"
    );

    // What the server holds is ciphertext: none of the words appears in an export of the whole account.
    let export = mac.export_server_data(PASSWORD).unwrap().to_string();
    for secret in [
        "rust-lang",
        "hunter2",
        "mail.example",
        "kim\\u0000",
        "dark",
        "docs.rs",
    ] {
        assert!(
            !export.contains(secret),
            "{secret} is visible to the server"
        );
    }
    assert!(export.contains("sid-export-v1"));
}

#[test]
fn edits_deletions_and_replays_converge_on_every_device() {
    let server = TestServer::start();
    let (mac, _) = sign_up(&server, EMAIL);
    let phone = Account::login(server.config("iPhone"), EMAIL, PASSWORD).unwrap();
    let (mut on_mac, mut on_phone) = (engine(&mac), engine(&phone));
    let t = now_ms(&server);
    let (id, record) = bookmark(&mac.record_ids(), "first", "https://a.example/", t);
    on_mac
        .store_mut()
        .put(Collection::Bookmarks, record.clone());
    on_mac.sync_all();
    on_phone.sync_all();
    assert_eq!(titles(&on_phone), ["first"]);

    // Both edit while apart; the later edit wins on both, whichever syncs first.
    let mut edited = record.clone();
    edited.data["title"] = "mac edit".into();
    edited.updated_at = t + 10;
    on_mac.store_mut().put(Collection::Bookmarks, edited);
    let mut other = record.clone();
    other.data["title"] = "phone edit".into();
    other.updated_at = t + 20;
    on_phone.store_mut().put(Collection::Bookmarks, other);
    on_mac.sync_all();
    let report = on_phone.sync_all();
    assert!(
        report
            .collections
            .iter()
            .any(|(_, r)| r.pushed == 1 || r.kept_local == 1)
    );
    on_mac.sync_all();
    assert_eq!(titles(&on_mac), ["phone edit"]);
    assert_eq!(titles(&on_phone), ["phone edit"]);

    // A delete after an edit wins; an edit older than the delete does not bring the record back.
    on_mac
        .store_mut()
        .delete(Collection::Bookmarks, &id, t + 30);
    let mut late = record.clone();
    late.updated_at = t + 25;
    late.data["title"] = "late edit".into();
    on_phone.store_mut().put(Collection::Bookmarks, late);
    on_mac.sync_all();
    on_phone.sync_all();
    on_mac.sync_all();
    assert!(titles(&on_mac).is_empty(), "{:?}", titles(&on_mac));
    assert!(titles(&on_phone).is_empty(), "{:?}", titles(&on_phone));

    // The same pushes again change nothing: no new head, nothing applied anywhere.
    let before = mac.info().unwrap().quota.used;
    on_mac
        .store_mut()
        .mark_all_changed(Collection::Bookmarks)
        .unwrap();
    let replay = on_mac.sync_all();
    assert_eq!(replay.applied(), 0);
    assert_eq!(mac.info().unwrap().quota.used, before);
    assert!(replay.report(Collection::Bookmarks).unwrap().stale >= 1);

    // Two devices that never met derive one record for one page: no duplicates, the later visit wins.
    on_mac.store_mut().put(
        Collection::History,
        history(&mac.record_ids(), "https://x.example/", "X", t + 40, 2),
    );
    on_phone.store_mut().put(
        Collection::History,
        history(&phone.record_ids(), "https://x.example/", "X", t + 50, 5),
    );
    for _ in 0..2 {
        on_mac.sync_all();
        on_phone.sync_all();
    }
    for engine in [&on_mac, &on_phone] {
        let pages = engine.store().live(Collection::History);
        assert_eq!(pages.len(), 1);
        assert_eq!(HistoryRecord::from_record(pages[0]).unwrap().visits, 5);
    }
}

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
fn a_server_that_alters_or_moves_records_is_noticed() {
    let server = TestServer::start();
    let (mac, _) = sign_up(&server, EMAIL);
    let phone = Account::login(server.config("iPhone"), EMAIL, PASSWORD).unwrap();
    let (mut on_mac, mut on_phone) = (engine(&mac), engine(&phone));
    let t = now_ms(&server);
    let ids = mac.record_ids();
    let (_, good) = bookmark(&ids, "good", "https://good.example/", t);
    let (altered_id, altered) = bookmark(&ids, "altered", "https://altered.example/", t);
    let (moved_id, moved) = bookmark(&ids, "moved", "https://moved.example/", t);
    for record in [good, altered, moved] {
        on_mac.store_mut().put(Collection::Bookmarks, record);
    }
    assert!(on_mac.sync_all().is_ok());

    let account_id = mac.account_id().unwrap();
    server.sql(move |conn| {
        // Flip a byte of one record's ciphertext...
        conn.execute(
            "UPDATE records SET payload = CAST(substr(payload, 1, 40) || X'FF' || substr(payload, 42) AS BLOB) WHERE id = ?1",
            [&altered_id],
        )
        .unwrap();
        // ...and present another record under the name of a different collection.
        conn.execute(
            "INSERT INTO records (account_id, collection, id, seq, updated_at, device, deleted, schema, payload, size, server_time) \
             SELECT account_id, 'history', id, 1, updated_at, device, deleted, schema, payload, size, server_time \
             FROM records WHERE id = ?1 AND collection = 'bookmarks'",
            [&moved_id],
        )
        .unwrap();
        conn.execute("UPDATE heads SET seq = 1 WHERE account_id = ?1 AND collection = 'history'", [&account_id])
            .unwrap();
        conn.execute(
            "INSERT OR IGNORE INTO heads (account_id, collection, seq) VALUES (?1, 'history', 1)",
            [&account_id],
        )
        .unwrap();
    });

    let report = on_phone.sync_all();
    assert!(report.is_ok(), "{:?}", report.first_error());
    assert_eq!(
        report.report(Collection::Bookmarks).unwrap().undecryptable,
        1
    );
    assert_eq!(report.report(Collection::History).unwrap().undecryptable, 1);
    assert_eq!(
        titles(&on_phone),
        ["good", "moved"],
        "only what checks out was applied"
    );
    assert!(on_phone.store().live(Collection::History).is_empty());
}

#[test]
fn the_event_stream_tells_a_device_when_another_one_pushes() {
    let server = TestServer::start();
    let (mac, _) = sign_up(&server, EMAIL);
    let phone = Account::login(server.config("iPhone"), EMAIL, PASSWORD).unwrap();
    let stop = Arc::new(AtomicBool::new(false));
    let (tx, rx) = mpsc::channel();
    let watcher = {
        let (phone, stop) = (phone.clone(), Arc::clone(&stop));
        std::thread::spawn(move || {
            let _ = phone.watch(&stop, |event| {
                let _ = tx.send(event);
            });
        })
    };
    let wait = |rx: &mpsc::Receiver<ServerEvent>, wanted: &dyn Fn(&ServerEvent) -> bool| {
        let deadline = std::time::Instant::now() + Duration::from_secs(10);
        loop {
            let left = deadline.saturating_duration_since(std::time::Instant::now());
            match rx.recv_timeout(left) {
                Ok(event) if wanted(&event) => return event,
                Ok(_) => {}
                Err(_) => panic!("the event did not come"),
            }
        }
    };
    assert!(matches!(
        wait(&rx, &|e| matches!(e, ServerEvent::Ready { .. })),
        ServerEvent::Ready { .. }
    ));

    let mut on_mac = engine(&mac);
    let (_, record) = bookmark(
        &mac.record_ids(),
        "news",
        "https://n.example/",
        now_ms(&server),
    );
    on_mac.store_mut().put(Collection::Bookmarks, record);
    on_mac.sync_all();
    let event = wait(&rx, &|e| matches!(e, ServerEvent::Sync { .. }));
    assert_eq!(
        event,
        ServerEvent::Sync {
            collection: Collection::Bookmarks,
            head: 1
        }
    );

    mac.send_tab(&phone.device_id().unwrap(), "https://example.com/", "Hi")
        .unwrap();
    assert!(matches!(
        wait(&rx, &|e| matches!(e, ServerEvent::Inbox { .. })),
        ServerEvent::Inbox { seq: 1, .. }
    ));

    // The long-poll fallback sees the same changes.
    let mut known = BTreeMap::new();
    known.insert("bookmarks".to_owned(), 0);
    let outcome = phone.poll_changes(&known, 0, 1).unwrap();
    assert!(outcome.changed);
    assert_eq!(outcome.heads["bookmarks"], 1);
    let outcome = phone
        .poll_changes(&outcome.heads, outcome.inbox, 1)
        .unwrap();
    assert!(!outcome.changed);

    stop.store(true, std::sync::atomic::Ordering::Relaxed);
    drop(server);
    watcher.join().unwrap();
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

/// The library's own transport that can be told to lose the network.
struct Flaky {
    inner: account::transport::UreqTransport,
    offline: std::sync::atomic::AtomicBool,
}

impl Flaky {
    fn new() -> Arc<Self> {
        Arc::new(Self {
            inner: account::transport::UreqTransport::new(),
            offline: AtomicBool::new(false),
        })
    }

    fn set_offline(&self, offline: bool) {
        self.offline
            .store(offline, std::sync::atomic::Ordering::Relaxed);
    }

    fn check(&self) -> account::Result<()> {
        if self.offline.load(std::sync::atomic::Ordering::Relaxed) {
            Err(Error::Network("the network is down".into()))
        } else {
            Ok(())
        }
    }
}

impl account::Transport for Flaky {
    fn execute(&self, request: account::HttpRequest) -> account::Result<account::HttpResponse> {
        self.check()?;
        self.inner.execute(request)
    }

    fn stream(
        &self,
        request: account::HttpRequest,
    ) -> account::Result<account::transport::HttpStream> {
        self.check()?;
        self.inner.stream(request)
    }
}

#[test]
fn edits_made_offline_wait_in_the_queue_and_go_up_when_the_network_returns() {
    let server = TestServer::start();
    let network = Flaky::new();
    let mut config = server.config("MacBook");
    config.transport = Some(network.clone());
    let mac = Account::register(config, EMAIL, PASSWORD).unwrap().account;
    let phone = Account::login(server.config("iPhone"), EMAIL, PASSWORD).unwrap();
    let (mut on_mac, mut on_phone) = (engine(&mac), engine(&phone));
    let t = now_ms(&server);

    network.set_offline(true);
    for index in 0..3 {
        let (_, record) = bookmark(
            &mac.record_ids(),
            &format!("offline {index}"),
            &format!("https://o{index}.example/"),
            t + index,
        );
        on_mac.store_mut().put(Collection::Bookmarks, record);
    }
    let report = on_mac.sync_all();
    let error = report.first_error().expect("there is no network");
    assert_eq!(error.kind(), ErrorKind::Offline);
    assert!(error.is_transient());
    assert_eq!(
        report.errors.len(),
        1,
        "a network failure ends the pass instead of failing every collection"
    );
    assert!(on_phone.sync_all().applied() == 0);

    // Back online: the same edits go up, once.
    network.set_offline(false);
    let report = on_mac.sync_all();
    assert!(report.is_ok(), "{:?}", report.first_error());
    assert_eq!(report.pushed(), 3);
    on_phone.sync_all();
    assert_eq!(titles(&on_phone), ["offline 0", "offline 1", "offline 2"]);
    assert_eq!(on_mac.sync_all().pushed(), 0);
}

#[test]
fn a_device_that_was_away_longer_than_tombstones_are_kept_still_learns_of_deletions() {
    let server = TestServer::with(|config| config.refresh_ttl_seconds = 400 * 86_400);
    let (mac, _) = sign_up(&server, EMAIL);
    let phone = Account::login(server.config("iPhone"), EMAIL, PASSWORD).unwrap();
    let (mut on_mac, mut on_phone) = (engine(&mac), engine(&phone));
    let t = now_ms(&server);
    let ids = mac.record_ids();
    let (gone, doomed) = bookmark(&ids, "will be deleted", "https://d.example/", t);
    let (kept_id, kept) = bookmark(&ids, "stays", "https://s.example/", t);
    on_mac.store_mut().put(Collection::Bookmarks, doomed);
    on_mac.store_mut().put(Collection::Bookmarks, kept);
    on_mac.sync_all();
    on_phone.sync_all();
    assert_eq!(titles(&on_phone), ["stays", "will be deleted"]);

    // The Mac deletes while the phone is away; ninety-one days pass; the server forgets the tombstone.
    on_mac
        .store_mut()
        .delete(Collection::Bookmarks, &gone, t + 5);
    on_mac.sync_all();
    server.advance(91 * 86_400);
    assert_eq!(server.run_maintenance().tombstones, 1);

    // The phone also made a change of its own to another record in the meantime: it must survive.
    let mut edited = on_phone
        .store()
        .get(Collection::Bookmarks, &kept_id)
        .unwrap()
        .clone();
    edited.data["title"] = "stays, edited".into();
    edited.updated_at = server.state.clock.now() * 1000;
    on_phone.store_mut().put(Collection::Bookmarks, edited);

    let report = on_phone.sync_all();
    assert!(report.is_ok(), "{:?}", report.first_error());
    assert_eq!(
        report
            .report(Collection::Bookmarks)
            .unwrap()
            .deleted_elsewhere,
        1
    );
    assert_eq!(titles(&on_phone), ["stays, edited"]);
    on_mac.sync_all();
    assert_eq!(titles(&on_mac), ["stays, edited"]);
}

#[test]
fn many_records_travel_in_pages_and_batches() {
    let server = TestServer::start();
    let (mac, _) = sign_up(&server, EMAIL);
    let phone = Account::login(server.config("iPhone"), EMAIL, PASSWORD).unwrap();
    let (mut on_mac, mut on_phone) = (engine(&mac), engine(&phone));
    let t = now_ms(&server);
    for index in 0..1_300u64 {
        on_mac.store_mut().put(
            Collection::History,
            history(
                &mac.record_ids(),
                &format!("https://h.example/{index}"),
                "page",
                t + index,
                1,
            ),
        );
    }
    let report = on_mac.sync_all();
    assert!(report.is_ok(), "{:?}", report.first_error());
    assert_eq!(report.pushed(), 1_300);
    let report = on_phone.sync_all();
    assert!(report.is_ok(), "{:?}", report.first_error());
    assert_eq!(report.applied(), 1_300);
    assert_eq!(on_phone.store().live(Collection::History).len(), 1_300);
}

#[test]
fn a_record_of_a_newer_schema_is_left_alone_and_counted() {
    let server = TestServer::start();
    let (mac, _) = sign_up(&server, EMAIL);
    let phone = Account::login(server.config("iPhone"), EMAIL, PASSWORD).unwrap();
    let (mut on_mac, mut on_phone) = (engine(&mac), engine(&phone));
    let t = now_ms(&server);
    let future = PlainRecord::new(
        mac.record_ids().random(),
        t,
        2,
        serde_json::json!({ "from": "a newer Sid" }),
    );
    on_mac.store_mut().put(Collection::Bookmarks, future);
    assert!(on_mac.sync_all().is_ok());
    let report = on_phone.sync_all();
    assert_eq!(report.report(Collection::Bookmarks).unwrap().unsupported, 1);
    assert_eq!(report.applied(), 0);
    assert!(on_phone.store().live(Collection::Bookmarks).is_empty());
}

/// A store the test can look into while the runner owns the engine.
#[derive(Clone)]
struct Shared(Arc<Mutex<MemoryStore>>);

impl SyncStore for Shared {
    fn cursor(&self, c: Collection) -> account::Result<account::sync::Cursor> {
        self.0.lock().unwrap().cursor(c)
    }
    fn set_cursor(&mut self, c: Collection, cursor: account::sync::Cursor) -> account::Result<()> {
        self.0.lock().unwrap().set_cursor(c, cursor)
    }
    fn changes_since(
        &self,
        c: Collection,
        after: u64,
        limit: usize,
    ) -> account::Result<account::sync::LocalChanges> {
        self.0.lock().unwrap().changes_since(c, after, limit)
    }
    fn local_versions(
        &self,
        c: Collection,
        ids: &[String],
    ) -> account::Result<std::collections::HashMap<String, account::sync::LocalVersion>> {
        self.0.lock().unwrap().local_versions(c, ids)
    }
    fn apply(&mut self, c: Collection, records: Vec<PlainRecord>) -> account::Result<()> {
        self.0.lock().unwrap().apply(c, records)
    }
    fn mark_all_changed(&mut self, c: Collection) -> account::Result<()> {
        self.0.lock().unwrap().mark_all_changed(c)
    }
    fn synced_ids(&self, c: Collection) -> account::Result<Vec<String>> {
        self.0.lock().unwrap().synced_ids(c)
    }
}

#[test]
fn the_runner_keeps_a_device_current_by_itself() {
    use account::sync::{RunnerOptions, SyncRunner};
    let server = TestServer::start();
    let (mac, _) = sign_up(&server, EMAIL);
    let phone = Account::login(server.config("iPhone"), EMAIL, PASSWORD).unwrap();
    let store = Shared(Arc::new(Mutex::new(MemoryStore::new(
        phone.device_id().unwrap(),
    ))));
    let reports = Arc::new(Mutex::new(0usize));
    let counted = Arc::clone(&reports);
    let options = RunnerOptions {
        interval: Duration::from_secs(60),
        settle: Duration::from_millis(50),
    };
    let runner = SyncRunner::spawn(
        SyncEngine::new(phone.clone(), store.clone()).with_collections(&[Collection::Bookmarks]),
        options,
        move |_| *counted.lock().unwrap() += 1,
        |_| {},
    );
    let wait_for = |what: &mut dyn FnMut() -> bool| {
        let deadline = std::time::Instant::now() + Duration::from_secs(10);
        while !what() {
            assert!(
                std::time::Instant::now() < deadline,
                "the runner did not get there"
            );
            std::thread::sleep(Duration::from_millis(50));
        }
    };
    wait_for(&mut || *reports.lock().unwrap() >= 1);

    // The Mac pushes: the phone's runner is nudged by the event stream and pulls without being asked.
    let mut on_mac = engine(&mac);
    let (_, record) = bookmark(
        &mac.record_ids(),
        "pushed by the mac",
        "https://m.example/",
        now_ms(&server),
    );
    on_mac.store_mut().put(Collection::Bookmarks, record);
    on_mac.sync_all();
    wait_for(&mut || store.0.lock().unwrap().live(Collection::Bookmarks).len() == 1);

    // A local edit on the phone is pushed when the host pokes the runner.
    let (_, mine) = bookmark(
        &phone.record_ids(),
        "made on the phone",
        "https://p.example/",
        now_ms(&server),
    );
    store.0.lock().unwrap().put(Collection::Bookmarks, mine);
    runner.poke(Collection::Bookmarks);
    wait_for(&mut || {
        on_mac.sync_all();
        on_mac.store().live(Collection::Bookmarks).len() == 2
    });
    drop(server);
    runner.stop();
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

/// A small deterministic generator, so that a failing run can be repeated from its seed.
struct Random(u64);

impl Random {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    fn below(&mut self, limit: usize) -> usize {
        (self.next() % limit as u64) as usize
    }
}

/// Random edits and deletions on three devices, synced in random order and at random moments: in the end every
/// device holds exactly what last-writer-wins says, which here is the edit with the greatest time for each record.
#[test]
fn random_edits_on_three_devices_converge_to_what_last_writer_wins_says() {
    for seed in [
        1u64, 7, 42, 99, 123, 777, 2026, 4096, 9001, 31337, 65537, 1_000_003,
    ] {
        let server = TestServer::start();
        let (first, _) = sign_up(&server, EMAIL);
        let second = Account::login(server.config("B"), EMAIL, PASSWORD).unwrap();
        let third = Account::login(server.config("C"), EMAIL, PASSWORD).unwrap();
        let accounts = [first, second, third];
        let mut engines: Vec<SyncEngine<MemoryStore>> = accounts
            .iter()
            .map(|account| {
                SyncEngine::new(
                    account.clone(),
                    MemoryStore::new(account.device_id().unwrap()),
                )
                .with_collections(&[Collection::Bookmarks])
            })
            .collect();
        let devices: Vec<String> = accounts
            .iter()
            .map(|account| account.device_id().unwrap())
            .collect();
        let ids: Vec<String> = (0..8).map(|_| accounts[0].record_ids().random()).collect();
        let mut random = Random(seed);
        // The edit with the greatest time per record: (time, device index, deleted, title).
        let mut expected: BTreeMap<String, (u64, usize, bool, String)> = BTreeMap::new();
        let base = now_ms(&server);

        for step in 1..=240u64 {
            let device = random.below(3);
            let id = ids[random.below(ids.len())].clone();
            let time = base + step;
            if random.below(4) == 0 {
                engines[device]
                    .store_mut()
                    .delete(Collection::Bookmarks, &id, time);
                expected.insert(id, (time, device, true, String::new()));
            } else {
                let title = format!("edit {step} by {device}");
                let record = BookmarkRecord {
                    kind: BookmarkKind::Page,
                    title: title.clone(),
                    url: Some(format!("https://r{}.example/", random.below(100))),
                    parent: None,
                    position: 0.0,
                    added_at: None,
                    visited_at: None,
                }
                .to_record(id.clone(), time)
                .unwrap();
                engines[device]
                    .store_mut()
                    .put(Collection::Bookmarks, record);
                expected.insert(id, (time, device, false, title));
            }
            if random.below(2) == 0 {
                let who = random.below(3);
                let report = engines[who].sync_all();
                assert!(
                    report.is_ok(),
                    "seed {seed}, step {step}: {:?}",
                    report.first_error()
                );
            }
        }
        // Everyone syncs until nothing moves.
        for _ in 0..3 {
            for engine in &mut engines {
                let report = engine.sync_all();
                assert!(report.is_ok(), "seed {seed}: {:?}", report.first_error());
            }
        }
        for (index, engine) in engines.iter().enumerate() {
            for id in &ids {
                let held = engine.store().get(Collection::Bookmarks, id);
                match expected.get(id) {
                    None => assert!(
                        held.is_none(),
                        "seed {seed}, device {index}: {id} should not exist"
                    ),
                    Some((time, writer, deleted, title)) => {
                        let held = held.unwrap_or_else(|| {
                            panic!("seed {seed}, device {index}: {id} is missing")
                        });
                        assert_eq!(held.updated_at, *time, "seed {seed}, device {index}, {id}");
                        assert_eq!(held.deleted, *deleted, "seed {seed}, device {index}, {id}");
                        assert_eq!(
                            held.device, devices[*writer],
                            "seed {seed}, device {index}, {id}"
                        );
                        if !deleted {
                            assert_eq!(
                                held.data["title"],
                                title.as_str(),
                                "seed {seed}, device {index}, {id}"
                            );
                        }
                    }
                }
            }
        }
    }
}

#[test]
fn a_server_that_goes_back_in_time_is_noticed() {
    let server = TestServer::start();
    let (mac, _) = sign_up(&server, EMAIL);
    let phone = Account::login(server.config("iPhone"), EMAIL, PASSWORD).unwrap();
    let (mut on_mac, mut on_phone) = (engine(&mac), engine(&phone));
    let t = now_ms(&server);
    for index in 0..3 {
        let (_, record) = bookmark(
            &mac.record_ids(),
            &format!("b{index}"),
            "https://b.example/",
            t + index,
        );
        on_mac.store_mut().put(Collection::Bookmarks, record);
    }
    on_mac.sync_all();
    on_phone.sync_all();
    assert_eq!(titles(&on_phone).len(), 3);

    // The server is restored from an older backup: the phone has read further than the server's head.
    server.sql(|conn| {
        conn.execute("DELETE FROM records WHERE collection = 'bookmarks'", [])
            .unwrap();
        conn.execute(
            "UPDATE heads SET seq = 1 WHERE collection = 'bookmarks'",
            [],
        )
        .unwrap();
    });
    let report = on_phone.sync_all();
    let error = report.first_error().expect("the rollback is noticed");
    assert_eq!(error.kind(), ErrorKind::Protocol);
    assert_eq!(titles(&on_phone).len(), 3, "nothing local was touched");
}

#[test]
fn a_server_cannot_delete_a_record_or_make_an_old_version_look_new() {
    let server = TestServer::start();
    let (mac, _) = sign_up(&server, EMAIL);
    let phone = Account::login(server.config("iPhone"), EMAIL, PASSWORD).unwrap();
    let (mut on_mac, mut on_phone) = (engine(&mac), engine(&phone));
    let t = now_ms(&server);
    let (kept, first_version) = bookmark(&mac.record_ids(), "version one", "https://v.example/", t);
    let (doomed, other) = bookmark(
        &mac.record_ids(),
        "forged deletion",
        "https://f.example/",
        t,
    );
    on_mac
        .store_mut()
        .put(Collection::Bookmarks, first_version.clone());
    on_mac.store_mut().put(Collection::Bookmarks, other);
    assert!(on_mac.sync_all().is_ok());

    // The server keeps the first version's ciphertext, and the Mac then edits the record.
    let old_payload: Vec<u8> = server.sql({
        let kept = kept.clone();
        move |conn| {
            conn.query_row(
                "SELECT payload FROM records WHERE id = ?1",
                [&kept],
                |row| row.get(0),
            )
            .unwrap()
        }
    });
    let mut second = first_version;
    second.data["title"] = "version two".into();
    second.updated_at = t + 10;
    on_mac.store_mut().put(Collection::Bookmarks, second);
    assert!(on_mac.sync_all().is_ok());
    assert!(on_phone.sync_all().is_ok());
    assert_eq!(titles(&on_phone), ["forged deletion", "version two"]);

    // Now the server turns one record into a deletion, and puts the old ciphertext back under the new time.
    server.sql(move |conn| {
        conn.execute(
            "UPDATE records SET deleted = 1, payload = X'', seq = 50, updated_at = updated_at + 1000 WHERE id = ?1",
            [&doomed],
        )
        .unwrap();
        conn.execute(
            "UPDATE records SET payload = ?2, seq = 51 WHERE id = ?1",
            sid_server::rusqlite::params![kept, old_payload],
        )
        .unwrap();
        conn.execute("UPDATE heads SET seq = 51 WHERE collection = 'bookmarks'", []).unwrap();
    });
    let report = on_phone.sync_all();
    assert!(report.is_ok(), "{:?}", report.first_error());
    assert_eq!(
        report.report(Collection::Bookmarks).unwrap().undecryptable,
        2
    );
    assert_eq!(report.applied(), 0);
    assert_eq!(
        titles(&on_phone),
        ["forged deletion", "version two"],
        "the phone kept what it had"
    );
}

#[test]
fn a_message_the_server_keeps_beyond_its_time_is_taken_for_a_replay() {
    let server = TestServer::start();
    let (mac, _) = sign_up(&server, EMAIL);
    let phone = Account::login(server.config("iPhone"), EMAIL, PASSWORD).unwrap();
    mac.send_tab(
        &phone.device_id().unwrap(),
        "https://example.com/old",
        "Old news",
    )
    .unwrap();
    // Nine days later the server (which should have deleted it after seven) still offers it.
    server.advance(9 * 86_400);
    server.sql(|conn| {
        conn.execute("UPDATE inbox SET expires_at = expires_at + 100000000", [])
            .unwrap();
    });
    let inbox = phone.poll_inbox().unwrap();
    assert!(inbox.tabs.is_empty());
    assert_eq!(inbox.dropped, 1);
    // A fresh one still arrives.
    mac.send_tab(
        &phone.device_id().unwrap(),
        "https://example.com/new",
        "New",
    )
    .unwrap();
    assert_eq!(phone.poll_inbox().unwrap().tabs.len(), 1);
}

#[test]
fn after_a_backup_is_restored_a_new_epoch_makes_every_device_upload_what_the_backup_lacks() {
    let server = TestServer::start();
    let (mac, _) = sign_up(&server, EMAIL);
    let phone = Account::login(server.config("iPhone"), EMAIL, PASSWORD).unwrap();
    let (mut on_mac, mut on_phone) = (engine(&mac), engine(&phone));
    let t = now_ms(&server);
    let (_, before) = bookmark(&mac.record_ids(), "in the backup", "https://a.example/", t);
    on_mac.store_mut().put(Collection::Bookmarks, before);
    on_mac.sync_all();
    on_phone.sync_all();
    // The "backup" is the server as it is now; later records are written after it was taken.
    let (_, later) = bookmark(
        &mac.record_ids(),
        "after the backup",
        "https://b.example/",
        t + 5,
    );
    on_phone.store_mut().put(Collection::Bookmarks, later);
    on_phone.sync_all();
    on_mac.sync_all();
    assert_eq!(titles(&on_mac), ["after the backup", "in the backup"]);

    // The operator restores the older copy: the newer record is gone from the server, whose numbering went back.
    server.sql(|conn| {
        conn.execute(
            "DELETE FROM records WHERE collection = 'bookmarks' AND seq > 1",
            [],
        )
        .unwrap();
        conn.execute(
            "UPDATE heads SET seq = 1 WHERE collection = 'bookmarks'",
            [],
        )
        .unwrap();
    });
    assert_eq!(
        on_mac.sync_all().first_error().unwrap().kind(),
        ErrorKind::Protocol
    );

    // The documented step after a restore: a new epoch. Every device reads what the backup holds and uploads again
    // whatever it has that the backup lacks.
    server.sql(|conn| {
        conn.execute("UPDATE heads SET epoch = epoch + 1", [])
            .unwrap();
    });
    for round in 0..3 {
        let report = if round == 1 {
            on_phone.sync_all()
        } else {
            on_mac.sync_all()
        };
        assert!(report.is_ok(), "{:?}", report.first_error());
    }
    assert_eq!(titles(&on_mac), ["after the backup", "in the backup"]);
    assert_eq!(titles(&on_phone), ["after the backup", "in the backup"]);
    let server_holds: i64 = server.sql(|conn| {
        conn.query_row(
            "SELECT COUNT(*) FROM records WHERE collection = 'bookmarks' AND deleted = 0",
            [],
            |row| row.get(0),
        )
        .unwrap()
    });
    assert_eq!(
        server_holds, 2,
        "the record the backup lacked is on the server again"
    );
}
