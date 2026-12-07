//! Offline queues, paging, schema newer than the client, and the runner.

use super::*;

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
