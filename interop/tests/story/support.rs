use super::*;

pub(super) const PASSWORD: &str = "correct horse battery";
pub(super) const EMAIL: &str = "kim@example.com";

pub(super) fn sign_up(server: &TestServer, email: &str) -> (Account, String) {
    let registration =
        Account::register(server.config("MacBook"), email, PASSWORD).expect("registration works");
    (registration.account, registration.recovery_key)
}

pub(super) fn engine(account: &Account) -> SyncEngine<MemoryStore> {
    SyncEngine::new(
        account.clone(),
        MemoryStore::new(account.device_id().unwrap()),
    )
}

pub(super) fn bookmark(ids: &RecordIds, title: &str, url: &str, at: u64) -> (String, PlainRecord) {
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

pub(super) fn history(ids: &RecordIds, url: &str, title: &str, at: u64, visits: u32) -> PlainRecord {
    let page = HistoryRecord {
        url: url.into(),
        title: title.into(),
        last_visit: at,
        visits,
    };
    let id = ids.keyed(Collection::History, &page.natural_key().unwrap());
    page.to_record(id, at).unwrap()
}

pub(super) fn titles(engine: &SyncEngine<MemoryStore>) -> Vec<String> {
    let mut titles: Vec<String> = engine
        .store()
        .live(Collection::Bookmarks)
        .iter()
        .map(|record| BookmarkRecord::from_record(record).unwrap().title)
        .collect();
    titles.sort();
    titles
}

pub(super) fn now_ms(server: &TestServer) -> u64 {
    server.state.clock.now() * 1000
}
