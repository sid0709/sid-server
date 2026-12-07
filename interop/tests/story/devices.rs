//! Two or more devices: sharing, edits, deletions, events and random edits.

use super::*;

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
