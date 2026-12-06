//! The whole service, in process, on an ephemeral port with a temporary data directory: what
//! Crashpad's upload does, what the admin sees, and every refusal.

mod common;

use std::{path::Path, time::Duration};

use base64::{Engine as _, engine::general_purpose::STANDARD};
use common::*;
use sha2::{Digest as _, Sha256};
use tokio::{io::AsyncWriteExt, net::TcpStream};

fn dump_file(dir: &Path, dump: &[u8]) -> std::path::PathBuf {
    let sha = format!("{:x}", Sha256::digest(dump));
    dir.join("dumps")
        .join(&sha[0..2])
        .join(&sha[2..4])
        .join(format!("{sha}.dmp"))
}

fn all_files(dir: &Path) -> Vec<std::path::PathBuf> {
    let mut found = Vec::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(next) = stack.pop() {
        for entry in std::fs::read_dir(next).unwrap().flatten() {
            let path = entry.path();
            if path.is_dir() {
                stack.push(path);
            } else {
                found.push(path);
            }
        }
    }
    found
}

fn contains(haystack: &[u8], needle: &[u8]) -> bool {
    haystack
        .windows(needle.len())
        .any(|window| window == needle)
}

fn error_code(reply: &Reply) -> String {
    reply.json()["error"]["code"]
        .as_str()
        .unwrap_or_default()
        .to_owned()
}

/// A crash dump of 2000 bytes plus `extra`: different `extra`, different dump.
fn windows_dump(extra: usize) -> Vec<u8> {
    crash_dump(&DumpSpec::windows_access_violation(), 2000 + extra)
}

async fn post(
    addr: std::net::SocketAddr,
    target: &str,
    headers: &[(&str, &str)],
    body: &[u8],
) -> Reply {
    send(addr, "POST", target, headers, body).await
}

/// A connection that has sent a head announcing `announced` bytes and only `partial` of them.
async fn open_partial(
    addr: std::net::SocketAddr,
    target: &str,
    announced: usize,
    partial: &[u8],
) -> TcpStream {
    let head = format!(
        "POST {target} HTTP/1.1\r\nHost: crash.test\r\nConnection: close\r\nContent-Type: {}\r\nContent-Length: {announced}\r\n\r\n",
        content_type()
    );
    let mut stream = TcpStream::connect(addr).await.unwrap();
    stream.write_all(head.as_bytes()).await.unwrap();
    stream.write_all(partial).await.unwrap();
    stream
}

#[tokio::test]
async fn a_crashpad_upload_is_stored_grouped_listed_downloaded_and_deleted() {
    let app = start().await;
    let addr = app.addr;
    let dump = windows_dump(3000);

    let reply = upload(addr, &dump, KEY).await;
    assert_eq!(reply.status, 200, "{}", reply.text());
    assert!(
        reply
            .header("content-type")
            .unwrap()
            .starts_with("text/plain")
    );
    let id = reply.text();
    assert_eq!(id.len(), 16);
    assert!(
        id.bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    );
    let file = dump_file(app.data_dir(), &dump);
    assert_eq!(std::fs::read(&file).unwrap(), dump);

    let listing = admin_get(addr, "/admin/reports").await;
    assert_eq!(listing.status, 200);
    assert_eq!(listing.header("cache-control"), Some("no-store"));
    let listing = listing.json();
    let reports = listing["reports"].as_array().unwrap();
    assert_eq!(reports.len(), 1);
    let report = &reports[0];
    assert_eq!(report["id"], id.as_str());
    assert_eq!(report["product"], "Sid");
    assert_eq!(report["version"], "2.0.0");
    assert_eq!(report["platform"], "Mac OS X");
    assert_eq!(report["process_type"], "browser");
    assert_eq!(report["channel"], "stable");
    assert_eq!(report["key_label"], "macos");
    assert_eq!(report["size"], dump.len());
    assert_eq!(
        report["signature_text"],
        "EXCEPTION_ACCESS_VIOLATION_READ | chrome_elf.dll+0x1a2b3c"
    );
    assert!(listing["next_before"].is_null());

    // The detail has every annotation but the install's own id, which is only hashed.
    let detail = admin_get(addr, &format!("/admin/reports/{id}"))
        .await
        .json();
    assert_eq!(detail["sha256"], format!("{:x}", Sha256::digest(&dump)));
    assert_eq!(detail["annotations"]["prod"], "Sid");
    assert_eq!(detail["annotations"]["switch-2"], "--lang=ko");
    assert!(detail["annotations"].get("guid").is_none());
    assert!(detail["annotations"].get("sid_key").is_none());
    let client_hash = detail["client_hash"].as_str().unwrap();
    assert_eq!(client_hash.len(), 16);
    assert!(
        !detail.to_string().contains("e5f2c1d0"),
        "the install id is not stored"
    );

    // Groups: the same crash from the same install, then from another install.
    let again = upload(addr, &windows_dump(3001), KEY).await;
    assert_eq!(again.status, 200);
    let body = multipart(
        &crashpad_fields()
            .into_iter()
            .map(|(name, value)| {
                if name == "guid" {
                    (name, "00000000-other-install")
                } else {
                    (name, value)
                }
            })
            .collect::<Vec<_>>(),
        Some(&windows_dump(3002)),
    );
    let third = post(
        addr,
        &format!("/submit?key={KEY}"),
        &[("Content-Type", &content_type())],
        &body,
    )
    .await;
    assert_eq!(third.status, 200);
    let groups = admin_get(addr, "/admin/groups").await.json();
    let groups = groups["groups"].as_array().unwrap();
    assert_eq!(groups.len(), 1, "one crash, one group");
    assert_eq!(groups[0]["count"], 3);
    assert_eq!(groups[0]["installs"], 2);
    assert_eq!(groups[0]["versions"][0], "2.0.0");

    // The filters and the page cursor.
    let page = admin_get(addr, "/admin/reports?limit=2").await.json();
    assert_eq!(page["reports"].as_array().unwrap().len(), 2);
    let cursor = page["next_before"].as_i64().unwrap();
    let rest = admin_get(addr, &format!("/admin/reports?limit=2&before={cursor}"))
        .await
        .json();
    assert_eq!(rest["reports"].as_array().unwrap().len(), 1);
    assert_eq!(
        rest["reports"][0]["id"],
        id.as_str(),
        "the oldest comes last"
    );
    let none = admin_get(addr, "/admin/reports?version=9.9.9").await.json();
    assert!(none["reports"].as_array().unwrap().is_empty());
    assert_eq!(
        admin_get(addr, "/admin/reports?limit=abc").await.status,
        400
    );

    // Download.
    let download = admin_get(addr, &format!("/admin/reports/{id}/minidump")).await;
    assert_eq!(download.status, 200);
    assert_eq!(download.body, dump);
    assert_eq!(
        download.header("content-type"),
        Some("application/octet-stream")
    );
    assert_eq!(
        download.header("content-disposition"),
        Some(format!("attachment; filename=\"{id}.dmp\"").as_str())
    );
    assert_eq!(download.header("x-content-type-options"), Some("nosniff"));

    // The page.
    let page = admin_get(addr, "/admin").await;
    assert_eq!(page.status, 200);
    assert!(
        page.header("content-type")
            .unwrap()
            .starts_with("text/html")
    );
    assert!(
        page.header("content-security-policy")
            .unwrap()
            .contains("default-src 'none'")
    );
    let html = page.text();
    assert!(html.contains("Sid crash reports") && html.contains(&id));
    assert!(html.contains("chrome_elf.dll+0x1a2b3c"));
    assert!(!html.contains("<script"));

    let stats = admin_get(addr, "/admin/stats").await.json();
    assert_eq!(stats["reports"], 3);
    assert_eq!(stats["since_start"]["accepted"], 3);

    // Delete.
    let (name, value) = bearer();
    let deleted = send(
        addr,
        "DELETE",
        &format!("/admin/reports/{id}"),
        &[(name, value.as_str())],
        b"",
    )
    .await;
    assert_eq!(deleted.status, 204);
    assert_eq!(
        admin_get(addr, &format!("/admin/reports/{id}"))
            .await
            .status,
        404
    );
    assert!(!file.exists(), "no other report shared the dump");
    let repeated = send(
        addr,
        "DELETE",
        &format!("/admin/reports/{id}"),
        &[(name, value.as_str())],
        b"",
    )
    .await;
    assert_eq!(repeated.status, 404);
    assert_eq!(
        admin_get(addr, "/admin/reports/not-an-id").await.status,
        404
    );
    assert_eq!(
        admin_get(addr, "/admin/reports/..%2f..%2fetc").await.status,
        404
    );
    app.stop().await;
}

#[tokio::test]
async fn identical_dumps_from_two_installs_share_one_file() {
    let app = start().await;
    let dump = windows_dump(100);
    let first = upload(app.addr, &dump, KEY).await;
    let second = upload(app.addr, &dump, WINDOWS_KEY).await;
    assert_eq!((first.status, second.status), (200, 200));
    assert_ne!(first.text(), second.text());
    assert_eq!(all_files(&app.data_dir().join("dumps")).len(), 1);
    let (name, value) = bearer();
    let labels = admin_get(app.addr, "/admin/reports").await.json();
    let labels: Vec<&str> = labels["reports"]
        .as_array()
        .unwrap()
        .iter()
        .map(|report| report["key_label"].as_str().unwrap())
        .collect();
    assert!(labels.contains(&"macos") && labels.contains(&"windows"));

    let one = send(
        app.addr,
        "DELETE",
        &format!("/admin/reports/{}", first.text()),
        &[(name, value.as_str())],
        b"",
    )
    .await;
    assert_eq!(one.status, 204);
    assert_eq!(
        all_files(&app.data_dir().join("dumps")).len(),
        1,
        "the other report still needs it"
    );
    let two = send(
        app.addr,
        "DELETE",
        &format!("/admin/reports/{}", second.text()),
        &[(name, value.as_str())],
        b"",
    )
    .await;
    assert_eq!(two.status, 204);
    assert!(all_files(&app.data_dir().join("dumps")).is_empty());
    app.stop().await;
}

#[tokio::test]
async fn gzip_bodies_are_accepted_and_bombs_and_junk_are_not() {
    let app = start_with(|config| config.max_dump = 64 * 1024).await;
    let addr = app.addr;
    let dump = windows_dump(500);
    let body = multipart(&crashpad_fields(), Some(&dump));
    let url = format!("/submit?key={KEY}");
    let ct = content_type();

    let packed = gzip(&body);
    assert!(packed.len() < body.len());
    let reply = post(
        addr,
        &url,
        &[("Content-Type", &ct), ("Content-Encoding", "gzip")],
        &packed,
    )
    .await;
    assert_eq!(reply.status, 200, "{}", reply.text());
    assert_eq!(
        std::fs::read(dump_file(app.data_dir(), &dump)).unwrap(),
        dump
    );

    // 3 MiB of zeros in a few kilobytes: past the limit once unpacked.
    let bomb = gzip(&vec![0u8; 3 << 20]);
    assert!(bomb.len() < 100_000, "{}", bomb.len());
    let reply = post(
        addr,
        &url,
        &[("Content-Type", &ct), ("Content-Encoding", "gzip")],
        &bomb,
    )
    .await;
    assert_eq!(
        (reply.status, error_code(&reply).as_str()),
        (413, "too_large")
    );

    let junk = post(
        addr,
        &url,
        &[("Content-Type", &ct), ("Content-Encoding", "gzip")],
        b"this is not gzip data",
    )
    .await;
    assert_eq!(
        (junk.status, error_code(&junk).as_str()),
        (400, "bad_encoding")
    );

    let brotli = post(
        addr,
        &url,
        &[("Content-Type", &ct), ("Content-Encoding", "br")],
        &body,
    )
    .await;
    assert_eq!(
        (brotli.status, error_code(&brotli).as_str()),
        (415, "unsupported_encoding")
    );
    let identity = post(
        addr,
        &url,
        &[("Content-Type", &ct), ("Content-Encoding", "identity")],
        &body,
    )
    .await;
    assert_eq!(identity.status, 200);
    app.stop().await;
}

#[tokio::test]
async fn the_ingest_key_is_taken_from_the_url_a_header_or_the_form_and_wrong_ones_all_look_alike() {
    let app = start().await;
    let addr = app.addr;
    let dump = windows_dump(0);
    let ct = content_type();
    let plain = multipart(&crashpad_fields(), Some(&dump));

    let by_header = post(
        addr,
        "/submit",
        &[("Content-Type", &ct), ("X-Sid-Key", WINDOWS_KEY)],
        &plain,
    )
    .await;
    assert_eq!(by_header.status, 200);
    let mut fields = crashpad_fields();
    fields.push(("sid_key", KEY));
    let by_form = post(
        addr,
        "/submit",
        &[("Content-Type", &ct)],
        &multipart(&fields, Some(&windows_dump(1))),
    )
    .await;
    assert_eq!(by_form.status, 200, "{}", by_form.text());
    let escaped = post(
        addr,
        "/submit?x=1&key=sidmac-0123456789abcdef",
        &[("Content-Type", &ct)],
        &plain,
    )
    .await;
    assert_eq!(escaped.status, 200);
    for path in ["/", "/submit/"] {
        let reply = post(
            addr,
            &format!("{path}?key={KEY}"),
            &[("Content-Type", &ct)],
            &plain,
        )
        .await;
        assert_eq!(reply.status, 200, "{path}");
    }

    // The label of the key that was used is what is stored; the key never is.
    let listing = admin_get(addr, "/admin/reports?limit=200").await;
    assert!(!listing.text().contains(KEY) && !listing.text().contains(WINDOWS_KEY));
    let detail_ids: Vec<(String, String)> = listing.json()["reports"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| {
            (
                r["id"].as_str().unwrap().to_owned(),
                r["key_label"].as_str().unwrap().to_owned(),
            )
        })
        .collect();
    assert!(
        detail_ids
            .iter()
            .any(|(id, label)| *id == by_header.text() && label == "windows")
    );
    assert!(
        detail_ids
            .iter()
            .any(|(id, label)| *id == by_form.text() && label == "macos")
    );
    let stored = admin_get(addr, &format!("/admin/reports/{}", by_form.text()))
        .await
        .json();
    assert!(
        stored["annotations"].get("sid_key").is_none(),
        "the key is not an annotation"
    );

    // Missing, unknown, wrong in the form, and right-looking-but-longer keys: one answer.
    let none = post(addr, "/submit", &[("Content-Type", &ct)], &plain).await;
    let wrong = post(
        addr,
        "/submit?key=sidmac-0123456789abcdeX",
        &[("Content-Type", &ct)],
        &plain,
    )
    .await;
    let longer = post(
        addr,
        &format!("/submit?key={KEY}0"),
        &[("Content-Type", &ct)],
        &plain,
    )
    .await;
    let header_wrong = post(
        addr,
        "/submit",
        &[("Content-Type", &ct), ("X-Sid-Key", "nope")],
        &plain,
    )
    .await;
    let mut bad_form = crashpad_fields();
    bad_form.push(("sid_key", "wrong-key-wrong-key-wrong"));
    let form_wrong = post(
        addr,
        "/submit",
        &[("Content-Type", &ct)],
        &multipart(&bad_form, Some(&dump)),
    )
    .await;
    for reply in [&none, &wrong, &longer, &header_wrong, &form_wrong] {
        assert_eq!(reply.status, 401);
        assert_eq!(error_code(reply), "unauthorized");
        assert_eq!(reply.body, none.body, "the same body whatever was wrong");
        assert!(reply.header("www-authenticate").is_none());
    }
    app.stop().await;
}

#[tokio::test]
async fn bad_uploads_are_refused_with_the_right_status() {
    let app = start_with(|config| config.max_dump = 2048).await;
    let addr = app.addr;
    let url = format!("/submit?key={KEY}");
    let ct = content_type();
    let good_dump = windows_dump(0);

    let not_form = post(addr, &url, &[("Content-Type", "application/json")], b"{}").await;
    assert_eq!(
        (not_form.status, error_code(&not_form).as_str()),
        (415, "unsupported_media_type")
    );
    let no_boundary = post(addr, &url, &[("Content-Type", "multipart/form-data")], b"x").await;
    assert_eq!(no_boundary.status, 415);
    let no_type = post(addr, &url, &[], b"x").await;
    assert_eq!(no_type.status, 415);

    let no_dump = post(
        addr,
        &url,
        &[("Content-Type", &ct)],
        &multipart(&crashpad_fields(), None),
    )
    .await;
    assert_eq!(
        (no_dump.status, error_code(&no_dump).as_str()),
        (400, "no_minidump")
    );
    let not_a_dump = post(
        addr,
        &url,
        &[("Content-Type", &ct)],
        &multipart(&crashpad_fields(), Some(&[b'X'; 100])),
    )
    .await;
    assert_eq!(
        (not_a_dump.status, error_code(&not_a_dump).as_str()),
        (400, "not_a_minidump")
    );
    let too_short = post(
        addr,
        &url,
        &[("Content-Type", &ct)],
        &multipart(&[], Some(b"MDMP short")),
    )
    .await;
    assert_eq!(
        (too_short.status, error_code(&too_short).as_str()),
        (400, "not_a_minidump")
    );
    let mut two = multipart(&[], Some(&good_dump));
    two.truncate(two.len() - format!("--{BOUNDARY}--\r\n").len());
    two.extend_from_slice(&multipart(&[], Some(&good_dump)));
    let twice = post(addr, &url, &[("Content-Type", &ct)], &two).await;
    assert_eq!(
        (twice.status, error_code(&twice).as_str()),
        (400, "bad_multipart")
    );
    let broken = post(addr, &url, &[("Content-Type", &ct)], b"--nope\r\nbroken").await;
    assert_eq!(
        (broken.status, error_code(&broken).as_str()),
        (400, "bad_multipart")
    );

    // Larger than max_dump, though the body as a whole is within its room.
    let big_dump = crash_dump(&DumpSpec::windows_access_violation(), 5000);
    let too_big = post(
        addr,
        &url,
        &[("Content-Type", &ct)],
        &multipart(&crashpad_fields(), Some(&big_dump)),
    )
    .await;
    assert_eq!(
        (too_big.status, error_code(&too_big).as_str()),
        (413, "too_large")
    );
    // A body that announces more than any report may be: refused before it is read.
    let announced = send_head_only(addr, &url, &[("Content-Type", &ct)], 500_000_000).await;
    assert_eq!(
        (announced.status, error_code(&announced).as_str()),
        (413, "too_large")
    );

    let get = send(addr, "GET", "/submit", &[], b"").await;
    assert_eq!(get.status, 405);
    assert_eq!(
        send(addr, "GET", "/nothing-here", &[], b"").await.status,
        404
    );
    let health = send(addr, "GET", "/healthz", &[], b"").await;
    assert_eq!((health.status, health.text().as_str()), (200, "ok"));

    // Nothing of the above was kept.
    let listing = admin_get(addr, "/admin/reports").await.json();
    assert!(listing["reports"].as_array().unwrap().is_empty());
    assert!(all_files(&app.data_dir().join("dumps")).is_empty());
    let stats = admin_get(addr, "/admin/stats").await.json();
    assert!(stats["since_start"]["refused_invalid"].as_u64().unwrap() >= 8);
    app.stop().await;
}

#[tokio::test]
async fn uploads_are_limited_per_client_and_for_everybody() {
    let app = start_with(|config| {
        config.trust_proxy_hops = 1;
        config.rate_per_ip = 3;
        config.rate_global = 5;
    })
    .await;
    let addr = app.addr;
    let dump = windows_dump(0);
    let from = |client: &'static str| {
        let body = multipart(&crashpad_fields(), Some(&dump));
        async move {
            post(
                addr,
                &format!("/submit?key={KEY}"),
                &[
                    ("Content-Type", &content_type()),
                    ("X-Forwarded-For", client),
                ],
                &body,
            )
            .await
        }
    };
    for _ in 0..3 {
        assert_eq!(from("198.51.100.1").await.status, 200);
    }
    let limited = from("198.51.100.1").await;
    assert_eq!(
        (limited.status, error_code(&limited).as_str()),
        (429, "rate_limited")
    );
    assert!(
        limited
            .header("retry-after")
            .unwrap()
            .parse::<u64>()
            .unwrap()
            >= 1
    );
    // A claim of the client about itself (an extra, earlier entry) changes nothing: the proxy's
    // own entry, the last, is the one that counts.
    assert_eq!(from("203.0.113.9, 198.51.100.2").await.status, 200);
    assert_eq!(from("198.51.100.3").await.status, 200);
    let global = from("198.51.100.4").await;
    assert_eq!(
        global.status, 429,
        "the fifth upload used the global allowance"
    );
    assert!(global.header("retry-after").is_some());
    // The admin is not limited by upload limits.
    assert_eq!(admin_get(addr, "/admin/stats").await.status, 200);
    let stats = admin_get(addr, "/admin/stats").await.json();
    assert_eq!(stats["since_start"]["accepted"], 5);
    assert_eq!(stats["since_start"]["refused_rate_limit"], 2);
    app.stop().await;
}

#[tokio::test]
async fn requests_with_a_wrong_key_do_not_use_up_everyone_elses_allowance() {
    let app = start_with(|config| config.rate_global = 2).await;
    let dump = windows_dump(0);
    for _ in 0..6 {
        assert_eq!(
            upload(app.addr, &dump, "sidmac-0123456789abcdeX")
                .await
                .status,
            401
        );
    }
    assert_eq!(upload(app.addr, &windows_dump(1), KEY).await.status, 200);
    assert_eq!(upload(app.addr, &windows_dump(2), KEY).await.status, 200);
    assert_eq!(upload(app.addr, &windows_dump(3), KEY).await.status, 429);
    app.stop().await;
}

#[tokio::test]
async fn no_client_address_reaches_the_database_the_files_or_the_answers() {
    let app = start_with(|config| {
        config.trust_proxy_hops = 1;
        config.rate_per_ip = 2;
    })
    .await;
    let addr = app.addr;
    for n in 0..4 {
        let body = multipart(&crashpad_fields(), Some(&windows_dump(n)));
        let reply = post(
            addr,
            &format!("/submit?key={KEY}"),
            &[
                ("Content-Type", &content_type()),
                ("X-Forwarded-For", "203.0.113.77"),
            ],
            &body,
        )
        .await;
        assert_eq!(reply.status, if n < 2 { 200 } else { 429 });
        assert!(!reply.text().contains("203.0.113.77") && !reply.text().contains("127.0.0.1"));
    }
    let dir = app.stop().await;
    let files = all_files(dir.path());
    assert!(files.iter().any(|file| file.ends_with("crash.db")));
    for file in files {
        let bytes = std::fs::read(&file).unwrap();
        for needle in [&b"203.0.113.77"[..], b"127.0.0.1", b"::1"] {
            // A dump is arbitrary bytes made by this test, which has none of these in it.
            assert!(
                !contains(&bytes, needle),
                "{:?} holds {:?}",
                file,
                String::from_utf8_lossy(needle)
            );
        }
    }
}

#[tokio::test]
async fn the_admin_area_needs_the_token_and_failed_guesses_are_limited() {
    let app = start().await;
    let addr = app.addr;
    let none = send(addr, "GET", "/admin/reports", &[], b"").await;
    assert_eq!(none.status, 401);
    let challenge = none.header("www-authenticate").unwrap();
    assert!(challenge.contains("Basic realm=\"sid-crash\"") && challenge.contains("Bearer"));
    for path in [
        "/admin",
        "/admin/",
        "/admin/groups",
        "/admin/stats",
        "/admin/reports/0123456789abcdef",
    ] {
        assert_eq!(
            send(addr, "GET", path, &[], b"").await.status,
            401,
            "{path}"
        );
    }
    let (_, good) = bearer();
    let delete_without = send(addr, "DELETE", "/admin/reports/0123456789abcdef", &[], b"").await;
    assert_eq!(delete_without.status, 401);

    let wrong = send(
        addr,
        "GET",
        "/admin/reports",
        &[("Authorization", "Bearer wrong")],
        b"",
    )
    .await;
    assert_eq!(wrong.status, 401);
    let almost = send(
        addr,
        "GET",
        "/admin/reports",
        &[("Authorization", &format!("{good}x"))],
        b"",
    )
    .await;
    assert_eq!(almost.status, 401);
    let basic = format!("Basic {}", STANDARD.encode(format!("anyone:{ADMIN}")));
    let by_basic = send(
        addr,
        "GET",
        "/admin/reports",
        &[("Authorization", &basic)],
        b"",
    )
    .await;
    assert_eq!(by_basic.status, 200);
    let bad_basic = format!("Basic {}", STANDARD.encode("anyone:wrong"));
    assert_eq!(
        send(
            addr,
            "GET",
            "/admin/reports",
            &[("Authorization", &bad_basic)],
            b""
        )
        .await
        .status,
        401
    );

    // Guessing is slowed down, and the right token is never locked out.
    let mut limited = false;
    for _ in 0..30 {
        let reply = send(
            addr,
            "GET",
            "/admin/reports",
            &[("Authorization", "Bearer guess")],
            b"",
        )
        .await;
        limited |= reply.status == 429;
    }
    assert!(limited, "failed guesses end up answered with 429");
    assert_eq!(admin_get(addr, "/admin/reports").await.status, 200);

    // Upload keys do not open the admin, and the admin token is no upload key.
    let key_as_admin = send(
        addr,
        "GET",
        "/admin/reports",
        &[("Authorization", &format!("Bearer {KEY}"))],
        b"",
    )
    .await;
    assert_ne!(key_as_admin.status, 200);
    assert_eq!(upload(addr, &windows_dump(0), ADMIN).await.status, 401);
    app.stop().await;
}

#[tokio::test]
async fn without_an_admin_token_there_is_no_admin_area() {
    let app = start_with(|config| config.admin_token = None).await;
    for path in ["/admin", "/admin/reports", "/admin/groups", "/admin/stats"] {
        let reply = admin_get(app.addr, path).await;
        assert_eq!(reply.status, 404, "{path}");
    }
    // Uploads still work.
    assert_eq!(upload(app.addr, &windows_dump(0), KEY).await.status, 200);
    app.stop().await;
}

#[tokio::test]
async fn a_full_disk_budget_answers_503_and_counts_it() {
    let app = start_with(|config| {
        config.max_dump = 4096;
        config.max_storage = 7000;
    })
    .await;
    let addr = app.addr;
    // Dumps of about 2000 bytes, and about 800 more for each report's row and annotations: two
    // fit in 7000, a third does not.
    assert_eq!(upload(addr, &windows_dump(0), KEY).await.status, 200);
    assert_eq!(upload(addr, &windows_dump(1), KEY).await.status, 200);
    let full = upload(addr, &windows_dump(2), KEY).await;
    assert_eq!(
        (full.status, error_code(&full).as_str()),
        (503, "storage_full")
    );
    assert_eq!(full.header("retry-after"), Some("3600"));
    let stats = admin_get(addr, "/admin/stats").await.json();
    assert_eq!(stats["since_start"]["refused_storage"], 1);
    assert!(stats["stored_bytes"].as_u64().unwrap() > 5000);

    // Deleting makes room again.
    let first = admin_get(addr, "/admin/reports").await.json()["reports"][1]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let (name, value) = bearer();
    assert_eq!(
        send(
            addr,
            "DELETE",
            &format!("/admin/reports/{first}"),
            &[(name, value.as_str())],
            b""
        )
        .await
        .status,
        204
    );
    assert_eq!(upload(addr, &windows_dump(3), KEY).await.status, 200);
    app.stop().await;
}

#[tokio::test]
async fn only_so_many_uploads_are_received_at_once() {
    let app = start_with(|config| config.max_concurrent_uploads = 1).await;
    let addr = app.addr;
    let slow = open_partial(addr, &format!("/submit?key={KEY}"), 5000, &[b'x'; 100]).await;
    tokio::time::sleep(Duration::from_millis(300)).await;

    let busy = upload(addr, &windows_dump(0), KEY).await;
    assert_eq!((busy.status, error_code(&busy).as_str()), (503, "busy"));
    assert!(busy.header("retry-after").is_some());

    // Hanging up frees the place.
    drop(slow);
    let mut accepted = false;
    for _ in 0..50 {
        if upload(addr, &windows_dump(1), KEY).await.status == 200 {
            accepted = true;
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    assert!(accepted, "the place was freed when the slow client left");
    app.stop().await;
}

#[tokio::test]
async fn an_upload_that_stalls_is_dropped_with_a_408() {
    let app = start_with(|config| config.body_idle_timeout = Duration::from_millis(300)).await;
    let mut stream =
        open_partial(app.addr, &format!("/submit?key={KEY}"), 5000, &[b'x'; 100]).await;
    let reply = read_reply(&mut stream).await;
    assert_eq!(
        (reply.status, error_code(&reply).as_str()),
        (408, "timeout")
    );
    // The service is fine afterwards.
    assert_eq!(upload(app.addr, &windows_dump(0), KEY).await.status, 200);
    app.stop().await;
}

#[tokio::test]
async fn old_reports_are_removed_when_the_service_starts() {
    let app = start().await;
    let dump = windows_dump(0);
    let kept = windows_dump(1);
    assert_eq!(upload(app.addr, &dump, KEY).await.status, 200);
    assert_eq!(upload(app.addr, &kept, KEY).await.status, 200);
    let old_id = admin_get(app.addr, "/admin/reports").await.json()["reports"][1]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let dir = app.stop().await;

    // The first of the two is made 100 days older than the 90 days of retention.
    let db = sid_svc::rusqlite::Connection::open(dir.path().join("crash.db")).unwrap();
    db.execute(
        "UPDATE reports SET received_at = received_at - ?1 WHERE id = ?2",
        sid_svc::rusqlite::params![100 * 86_400, old_id],
    )
    .unwrap();
    drop(db);

    let app = start_in(dir, |_| {}).await;
    let mut ids = Vec::new();
    for _ in 0..50 {
        let listing = admin_get(app.addr, "/admin/reports").await.json();
        ids = listing["reports"]
            .as_array()
            .unwrap()
            .iter()
            .map(|r| r["id"].as_str().unwrap().to_owned())
            .collect();
        if ids.len() == 1 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    assert_eq!(ids.len(), 1);
    assert!(!ids.contains(&old_id));
    let old_file = dump_file(app.data_dir(), &dump);
    let kept_file = dump_file(app.data_dir(), &kept);
    assert!(kept_file.exists());
    assert!(!old_file.exists(), "the old report's dump went with it");
    app.stop().await;
}

#[tokio::test]
async fn dumps_that_are_not_crashes_or_not_readable_are_kept_and_grouped_apart() {
    let app = start().await;
    let addr = app.addr;
    let ct = content_type();
    let url = format!("/submit?key={KEY}");
    for dump in [header_only_dump(), bogus_dump()] {
        let reply = post(
            addr,
            &url,
            &[("Content-Type", &ct)],
            &multipart(&crashpad_fields(), Some(&dump)),
        )
        .await;
        assert_eq!(reply.status, 200, "{}", reply.text());
    }
    let mac = crash_dump(&DumpSpec::mac_bad_access(), 0);
    assert_eq!(upload(addr, &mac, KEY).await.status, 200);
    let groups = admin_get(addr, "/admin/groups").await.json();
    let mut signatures: Vec<String> = groups["groups"]
        .as_array()
        .unwrap()
        .iter()
        .map(|group| group["signature_text"].as_str().unwrap().to_owned())
        .collect();
    signatures.sort();
    assert_eq!(
        signatures,
        [
            "EXC_BAD_ACCESS / KERN_INVALID_ADDRESS | libcef.dylib+0x2468",
            "no-exception",
            "unparsed"
        ]
    );
    let filtered = admin_get(addr, "/admin/reports?signature=unparsed")
        .await
        .json();
    assert_eq!(filtered["reports"].as_array().unwrap().len(), 1);
    app.stop().await;
}

#[tokio::test]
async fn uploads_survive_a_restart_with_the_same_install_hash() {
    let app = start().await;
    let first = upload(app.addr, &windows_dump(0), KEY).await;
    assert_eq!(first.status, 200);
    let hash_before = admin_get(app.addr, &format!("/admin/reports/{}", first.text()))
        .await
        .json()["client_hash"]
        .as_str()
        .unwrap()
        .to_owned();
    let dir = app.stop().await;
    let app = start_in(dir, |_| {}).await;
    let second = upload(app.addr, &windows_dump(1), KEY).await;
    assert_eq!(second.status, 200);
    let hash_after = admin_get(app.addr, &format!("/admin/reports/{}", second.text()))
        .await
        .json()["client_hash"]
        .as_str()
        .unwrap()
        .to_owned();
    assert_eq!(
        hash_before, hash_after,
        "the same install keeps its hash across restarts"
    );
    let groups = admin_get(app.addr, "/admin/groups").await.json();
    assert_eq!(groups["groups"][0]["installs"], 1);
    app.stop().await;
}

#[tokio::test]
async fn a_stop_does_not_wait_for_an_upload_that_never_ends() {
    let app = start_with(|config| config.shutdown_grace = Duration::from_millis(500)).await;
    let _stalled = open_partial(app.addr, &format!("/submit?key={KEY}"), 5000, &[b'x'; 100]).await;
    tokio::time::sleep(Duration::from_millis(200)).await;
    let started = std::time::Instant::now();
    app.stop().await;
    assert!(
        started.elapsed() < Duration::from_secs(5),
        "{:?}",
        started.elapsed()
    );
}

#[tokio::test]
async fn one_client_cannot_hold_more_than_its_share_of_the_places() {
    let app = start_with(|config| {
        config.max_concurrent_uploads = 8;
        config.max_uploads_per_client = 2;
    })
    .await;
    let addr = app.addr;
    let target = format!("/submit?key={KEY}");
    let first = open_partial(addr, &target, 5000, &[b'x'; 10]).await;
    let second = open_partial(addr, &target, 5000, &[b'x'; 10]).await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    let third = upload(addr, &windows_dump(0), KEY).await;
    assert_eq!(
        (third.status, error_code(&third).as_str()),
        (429, "rate_limited")
    );
    assert_eq!(third.header("retry-after"), Some("30"));
    // Another client (by the proxy's header) is not affected ...
    drop((first, second));
    // ... and once the two hang up, this one is served again.
    let mut served = false;
    for _ in 0..50 {
        if upload(addr, &windows_dump(1), KEY).await.status == 200 {
            served = true;
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    assert!(served);
    app.stop().await;
}

#[tokio::test]
async fn several_forwarded_for_lines_count_as_one_list_with_the_last_entry_deciding() {
    let app = start_with(|config| {
        config.trust_proxy_hops = 1;
        config.rate_per_ip = 1;
    })
    .await;
    let addr = app.addr;
    let send_with = |lines: Vec<(&'static str, &'static str)>, extra: usize| {
        let mut headers = vec![("Content-Type", content_type())];
        headers.extend(
            lines
                .into_iter()
                .map(|(name, value)| (name, value.to_owned())),
        );
        let body = multipart(&crashpad_fields(), Some(&windows_dump(extra)));
        async move {
            let headers: Vec<(&str, &str)> =
                headers.iter().map(|(n, v)| (*n, v.as_str())).collect();
            post(addr, &format!("/submit?key={KEY}"), &headers, &body).await
        }
    };
    // Two lines whose last entry is the same client: the second request is over its limit
    // whatever the client wrote before.
    let one = send_with(
        vec![
            ("X-Forwarded-For", "10.9.9.9"),
            ("X-Forwarded-For", "198.51.100.50"),
        ],
        0,
    )
    .await;
    assert_eq!(one.status, 200);
    let two = send_with(
        vec![
            ("X-Forwarded-For", "10.8.8.8"),
            ("X-Forwarded-For", "198.51.100.50"),
        ],
        1,
    )
    .await;
    assert_eq!(two.status, 429);
    let other = send_with(vec![("X-Forwarded-For", "198.51.100.51")], 2).await;
    assert_eq!(other.status, 200);
    app.stop().await;
}

/// An upload of the tiniest valid dump with `count` annotations of `size` bytes each.
async fn upload_with_annotations(
    addr: std::net::SocketAddr,
    count: usize,
    size: usize,
    byte: u8,
) -> Reply {
    let mut body = Vec::new();
    for n in 0..count {
        body.extend_from_slice(
            format!("--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"a{n:03}\"\r\n\r\n")
                .as_bytes(),
        );
        body.extend(std::iter::repeat_n(byte, size));
        body.extend_from_slice(b"\r\n");
    }
    body.extend_from_slice(
        format!("--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"upload_file_minidump\"; filename=\"a.dmp\"\r\n\r\n").as_bytes(),
    );
    body.extend_from_slice(&header_only_dump());
    body.extend_from_slice(format!("\r\n--{BOUNDARY}--\r\n").as_bytes());
    post(
        addr,
        &format!("/submit?key={KEY}"),
        &[("Content-Type", &content_type())],
        &body,
    )
    .await
}

fn size_on_disk(dir: &Path, names: &[&str]) -> u64 {
    names
        .iter()
        .map(|name| std::fs::metadata(dir.join(name)).map_or(0, |meta| meta.len()))
        .sum()
}

#[tokio::test]
async fn identical_tiny_dumps_with_large_annotations_still_fill_the_storage_cap() {
    // The dump is 32 bytes and every report has the same one (one file), but each report keeps
    // about 12 KiB of annotations: that is what grows the database, and what the cap counts.
    let cap = 200 * 1024;
    let app = start_with(|config| config.max_storage = cap).await;
    let addr = app.addr;
    let mut accepted = 0;
    let mut refused = None;
    for _ in 0..40 {
        let reply = upload_with_annotations(addr, 15, 4096, b'x').await;
        match reply.status {
            200 => accepted += 1,
            503 => {
                refused = Some(error_code(&reply));
                break;
            }
            other => panic!("{other}: {}", reply.text()),
        }
    }
    assert_eq!(
        refused.as_deref(),
        Some("storage_full"),
        "after {accepted} reports"
    );
    assert!(
        (10..=20).contains(&accepted),
        "{accepted} reports fit in 200 KiB"
    );
    let stats = admin_get(addr, "/admin/stats").await.json();
    let stored = stats["stored_bytes"].as_u64().unwrap();
    assert!(stored <= cap, "{stored}");
    assert!(
        stored >= accepted * 12_000,
        "annotations are counted: {stored} for {accepted} reports"
    );
    assert_eq!(stats["since_start"]["refused_storage"], 1);
    // What is on disk is of the order of what was counted, not many times it.
    let dir = app.stop().await;
    let on_disk = size_on_disk(dir.path(), &["crash.db", "crash.db-wal"]);
    assert!(
        on_disk < 4 * cap,
        "{on_disk} bytes of database for a cap of {cap}"
    );
}

#[tokio::test]
async fn control_characters_cost_what_they_cost_as_json_and_never_more_than_the_cap_of_the_annotations()
 {
    let app = start().await;
    let addr = app.addr;
    // 15 annotations of 4096 bytes of U+0001: 6 bytes each once written as JSON.
    let reply = upload_with_annotations(addr, 15, 4096, 1).await;
    assert_eq!(reply.status, 200, "{}", reply.text());
    let id = reply.text();
    let detail = admin_get(addr, &format!("/admin/reports/{id}"))
        .await
        .json();
    assert!(
        detail["annotations"].as_object().unwrap().is_empty(),
        "none of them fits as written: {} annotations kept",
        detail["annotations"].as_object().unwrap().len()
    );
    // Plain text of the same size is kept up to the bound.
    let plain = upload_with_annotations(addr, 15, 4096, b'x').await;
    let detail = admin_get(addr, &format!("/admin/reports/{}", plain.text()))
        .await
        .json();
    assert_eq!(detail["annotations"].as_object().unwrap().len(), 3);
    let dir = app.stop().await;
    let db = sid_svc::rusqlite::Connection::open(dir.path().join("crash.db")).unwrap();
    let largest: i64 = db
        .query_row(
            "SELECT MAX(LENGTH(CAST(annotations AS BLOB))) FROM reports",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert!(largest <= 16 * 1024, "{largest}");
}

#[tokio::test]
async fn the_number_of_reports_is_capped_too() {
    let app = start_with(|config| config.max_reports = 3).await;
    let addr = app.addr;
    for n in 0..3 {
        assert_eq!(upload(addr, &windows_dump(n), KEY).await.status, 200);
    }
    let full = upload(addr, &windows_dump(3), KEY).await;
    assert_eq!(
        (full.status, error_code(&full).as_str()),
        (503, "reports_full")
    );
    assert_eq!(full.header("retry-after"), Some("3600"));
    let stats = admin_get(addr, "/admin/stats").await.json();
    assert_eq!(stats["reports"], 3);
    assert_eq!(stats["max_reports"], 3);
    assert_eq!(stats["since_start"]["refused_storage"], 1);

    // A deleted report makes room.
    let first = admin_get(addr, "/admin/reports").await.json()["reports"][2]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let (name, value) = bearer();
    assert_eq!(
        send(
            addr,
            "DELETE",
            &format!("/admin/reports/{first}"),
            &[(name, value.as_str())],
            b""
        )
        .await
        .status,
        204
    );
    assert_eq!(upload(addr, &windows_dump(4), KEY).await.status, 200);
    assert_eq!(upload(addr, &windows_dump(5), KEY).await.status, 503);
    app.stop().await;
}

/// A connection that sends the head of an upload announcing `announced` bytes and then one byte
/// every `every`, for as long as the other side listens. Returns what the service answered.
async fn drip(addr: std::net::SocketAddr, announced: usize, every: Duration) -> (Reply, Duration) {
    use tokio::io::AsyncWriteExt as _;
    let head = format!(
        "POST /submit?key={KEY} HTTP/1.1\r\nHost: crash.test\r\nConnection: close\r\nContent-Type: {}\r\nContent-Length: {announced}\r\n\r\n",
        content_type()
    );
    let stream = TcpStream::connect(addr).await.unwrap();
    let (mut read, mut write) = stream.into_split();
    write.write_all(head.as_bytes()).await.unwrap();
    let writer = tokio::spawn(async move {
        loop {
            if write.write_all(b"x").await.is_err() {
                return;
            }
            tokio::time::sleep(every).await;
        }
    });
    let started = std::time::Instant::now();
    let mut raw = Vec::new();
    tokio::time::timeout(
        Duration::from_secs(30),
        tokio::io::AsyncReadExt::read_to_end(&mut read, &mut raw),
    )
    .await
    .expect("an answer in time")
    .ok();
    writer.abort();
    (parse_reply(&raw), started.elapsed())
}

#[tokio::test]
async fn an_upload_that_trickles_is_cut_by_the_minimum_rate_and_gives_its_place_back() {
    let app = start_with(|config| {
        config.max_concurrent_uploads = 1;
        config.min_upload_rate = 100_000;
        config.rate_grace = Duration::from_millis(300);
        // Neither the idle time nor the total time is what ends it.
        config.body_idle_timeout = Duration::from_secs(30);
        config.body_total_timeout = Duration::from_secs(60);
    })
    .await;
    let addr = app.addr;
    // One byte every 100 ms keeps the connection busy, and is 10 bytes a second.
    let (reply, took) = drip(addr, 1_000_000, Duration::from_millis(100)).await;
    assert_eq!(
        (reply.status, error_code(&reply).as_str()),
        (408, "timeout")
    );
    assert!(took < Duration::from_secs(5), "{took:?}");
    // The only place is free again, at once.
    assert_eq!(upload(addr, &windows_dump(0), KEY).await.status, 200);
    app.stop().await;
}

#[tokio::test]
async fn an_upload_is_cut_at_the_total_time_however_steadily_it_trickles() {
    let app = start_with(|config| {
        config.min_upload_rate = 0;
        config.body_idle_timeout = Duration::from_secs(30);
        config.body_total_timeout = Duration::from_millis(1200);
    })
    .await;
    let (reply, took) = drip(app.addr, 1_000_000, Duration::from_millis(100)).await;
    assert_eq!(
        (reply.status, error_code(&reply).as_str()),
        (408, "timeout")
    );
    assert!(
        took >= Duration::from_millis(1000) && took < Duration::from_secs(5),
        "{took:?}"
    );
    app.stop().await;
}

#[tokio::test]
async fn a_fast_upload_is_not_touched_by_the_minimum_rate() {
    let app = start_with(|config| {
        config.min_upload_rate = 1_000_000;
        config.rate_grace = Duration::from_millis(1);
    })
    .await;
    // A megabyte in one go is far above any rate the check could want within the run.
    let big = crash_dump(&DumpSpec::windows_access_violation(), 1 << 20);
    let reply = upload(app.addr, &big, KEY).await;
    assert_eq!(reply.status, 200, "{}", reply.text());
    app.stop().await;
}

#[tokio::test]
async fn a_dump_that_asks_for_more_than_the_service_reads_is_stored_unread_and_kept_from_the_tool()
{
    let dir = tempfile::tempdir().unwrap();
    let marker = dir.path().join("tool-ran");
    #[cfg(unix)]
    let tool = {
        use std::os::unix::fs::PermissionsExt;
        let tool = dir.path().join("fake-stackwalk");
        std::fs::write(
            &tool,
            format!(
                "#!/bin/sh\necho ran >> '{}'\necho '{{\"crashing_thread\": {{\"frames\": [{{\"module\": \"m\", \"function\": \"f\"}}]}}}}'\n",
                marker.display()
            ),
        )
        .unwrap();
        std::fs::set_permissions(&tool, std::fs::Permissions::from_mode(0o755)).unwrap();
        tool
    };
    #[cfg(not(unix))]
    let tool = dir.path().join("none");
    let app = start_in(dir, |config| {
        config.stackwalk = Some(tool.clone());
    })
    .await;
    let addr = app.addr;

    // 100 modules naming one 2 MiB region: stored (200), not read, not shown to the tool.
    let bomb = bomb_dump(100, 2 << 20, 0x1000);
    let started = std::time::Instant::now();
    let reply = upload(addr, &bomb, KEY).await;
    assert_eq!(reply.status, 200, "{}", reply.text());
    assert!(started.elapsed() < Duration::from_secs(10));
    let detail = admin_get(addr, &format!("/admin/reports/{}", reply.text()))
        .await
        .json();
    assert_eq!(detail["signature"], "unparsed");
    assert_eq!(
        detail["signature_text"],
        "unparsed: a module record is larger than expected"
    );
    #[cfg(unix)]
    assert!(
        !marker.exists(),
        "the tool was handed a dump that was not read"
    );

    // An ordinary dump is read, and on unix goes to the tool.
    let fine = upload(addr, &windows_dump(7), KEY).await;
    assert_eq!(fine.status, 200);
    let detail = admin_get(addr, &format!("/admin/reports/{}", fine.text()))
        .await
        .json();
    #[cfg(unix)]
    {
        assert_eq!(detail["signature_text"], "m!f");
        assert!(marker.exists());
    }
    #[cfg(not(unix))]
    assert!(
        detail["signature_text"]
            .as_str()
            .unwrap()
            .contains("chrome_elf.dll")
    );

    // The groups tell the two apart.
    let groups = admin_get(addr, "/admin/groups").await.json();
    assert_eq!(groups["groups"].as_array().unwrap().len(), 2);
    app.stop().await;
}
