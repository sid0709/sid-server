//! A server that alters, moves, rewinds or restores records.

use super::*;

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
