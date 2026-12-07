use super::*;
use crate::{
    auth::Principal,
    limits::{LimitConfig, Limits},
    metrics::Metrics,
};
use sid_svc::shutdown::Shutdown;
use std::{sync::Arc, time::Instant};
use tokio::io::{DuplexStream, duplex};

fn context(idle: Duration) -> TunnelContext {
    let limits = Limits::new(LimitConfig {
        max_per_account: 10,
        max_total: 10,
        rate_bps: 0,
        daily_bytes: 0,
        daily_window: Duration::from_secs(3600),
        max_preauth: 10,
        max_preauth_per_address: 10,
    });
    TunnelContext {
        guard: limits
            .open_tunnel(&Principal::Account("a".into()), Instant::now())
            .unwrap(),
        metrics: Arc::new(Metrics::default()),
        idle,
        lifetime: Duration::from_secs(30),
        shutdown: Shutdown::new(),
        drain: Duration::from_millis(100),
    }
}

/// A client end, an origin end, and the exchange between them running.
fn start(idle: Duration) -> (DuplexStream, DuplexStream, tokio::task::JoinHandle<Ended>) {
    let (client_end, relay_client) = duplex(64 * 1024);
    let (relay_remote, origin_end) = duplex(64 * 1024);
    let ctx = context(idle);
    let task = tokio::spawn(run(Box::new(relay_client), Box::new(relay_remote), ctx));
    (client_end, origin_end, task)
}

async fn read_until_closed(stream: &mut DuplexStream) -> String {
    let mut out = Vec::new();
    tokio::time::timeout(Duration::from_secs(3), stream.read_to_end(&mut out))
        .await
        .expect("the relay closes the client side")
        .unwrap();
    String::from_utf8_lossy(&out).into_owned()
}

async fn read_exactly(stream: &mut DuplexStream, length: usize) -> String {
    let mut out = vec![0u8; length];
    tokio::time::timeout(Duration::from_secs(3), stream.read_exact(&mut out))
        .await
        .expect("the bytes arrive")
        .unwrap();
    String::from_utf8(out).unwrap()
}

#[tokio::test]
async fn a_keep_alive_answer_is_turned_into_close_and_the_clients_later_bytes_go_nowhere() {
    let (mut client, mut origin, task) = start(Duration::from_secs(5));
    origin
        .write_all(
            b"HTTP/1.1 200 OK\r\nContent-Length: 5\r\nConnection: keep-alive\r\nKeep-Alive: timeout=60\r\nProxy-Connection: keep-alive\r\nX-Kept: yes\r\n\r\nhello",
        )
        .await
        .unwrap();
    let expected =
        "HTTP/1.1 200 OK\r\nContent-Length: 5\r\nX-Kept: yes\r\nConnection: close\r\n\r\nhello";
    assert_eq!(read_exactly(&mut client, expected.len()).await, expected);

    // The client (wrongly) reuses the socket: nothing of it reaches the origin.
    client
        .write_all(b"GET http://bank.example/ HTTP/1.1\r\nProxy-Authorization: Bearer secret\r\nCookie: s=1\r\n\r\n")
        .await
        .unwrap();
    let mut seen = vec![0u8; 64];
    let got = tokio::time::timeout(Duration::from_millis(300), origin.read(&mut seen)).await;
    assert!(got.is_err(), "the origin was sent {:?}", got);
    // The exchange ends when the client closes.
    drop(client);
    assert_eq!(
        tokio::time::timeout(Duration::from_secs(3), task)
            .await
            .unwrap()
            .unwrap(),
        Ended::Served
    );
}

#[tokio::test]
async fn the_body_of_the_request_reaches_the_origin_until_the_answer_is_there() {
    let (mut client, mut origin, task) = start(Duration::from_secs(5));
    client.write_all(b"first half of a body, ").await.unwrap();
    assert_eq!(
        read_exactly(&mut origin, 22).await,
        "first half of a body, "
    );
    client.write_all(b"second half").await.unwrap();
    assert_eq!(read_exactly(&mut origin, 11).await, "second half");
    origin
        .write_all(b"HTTP/1.1 201 Created\r\nContent-Length: 0\r\n\r\n")
        .await
        .unwrap();
    let expected = "HTTP/1.1 201 Created\r\nContent-Length: 0\r\nConnection: close\r\n\r\n";
    assert_eq!(read_exactly(&mut client, expected.len()).await, expected);
    drop(client);
    drop(origin);
    assert_eq!(task.await.unwrap(), Ended::Served);
}

#[tokio::test]
async fn interim_answers_go_through_unchanged_and_the_final_one_is_rewritten() {
    let (mut client, mut origin, task) = start(Duration::from_secs(5));
    client
        .write_all(b"the body the origin asked for")
        .await
        .unwrap();
    origin
        .write_all(
            b"HTTP/1.1 100 Continue\r\nConnection: keep-alive\r\n\r\nHTTP/1.1 103 Early Hints\r\nLink: </a.css>; rel=preload\r\n\r\nHTTP/1.1 200 OK\r\nConnection: keep-alive, X-Hop\r\nX-Hop: 1\r\nUpgrade: h2c\r\nProxy-Authenticate: Basic realm=\"x\"\r\nSet-Cookie: a=b\r\n\r\n",
        )
        .await
        .unwrap();
    drop(origin);
    let got = read_until_closed(&mut client).await;
    assert_eq!(
        got,
        "HTTP/1.1 100 Continue\r\nConnection: keep-alive\r\n\r\nHTTP/1.1 103 Early Hints\r\nLink: </a.css>; rel=preload\r\n\r\nHTTP/1.1 200 OK\r\nSet-Cookie: a=b\r\nConnection: close\r\n\r\n"
    );
    assert_eq!(task.await.unwrap(), Ended::Served);
}

#[tokio::test]
async fn an_origin_that_answers_early_and_closes_still_gets_its_answer_to_the_client() {
    let (mut client, mut origin, task) = start(Duration::from_secs(5));
    origin
        .write_all(
            b"HTTP/1.1 413 Payload Too Large\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
        )
        .await
        .unwrap();
    drop(origin);
    // The client is still sending its upload, into a connection the origin has closed.
    for _ in 0..4 {
        let _ = client.write_all(&[7u8; 8192]).await;
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    let got = read_until_closed(&mut client).await;
    assert_eq!(
        got,
        "HTTP/1.1 413 Payload Too Large\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
    );
    assert_eq!(task.await.unwrap(), Ended::Served);
}

#[tokio::test]
async fn an_http_1_0_answer_keeps_its_version_and_its_reason() {
    let (mut client, mut origin, task) = start(Duration::from_secs(5));
    origin
        .write_all(b"HTTP/1.0 404 Not Here\r\nContent-Type: text/plain\r\n\r\ngone")
        .await
        .unwrap();
    drop(origin);
    assert_eq!(
        read_until_closed(&mut client).await,
        "HTTP/1.0 404 Not Here\r\nContent-Type: text/plain\r\nConnection: close\r\n\r\ngone"
    );
    assert_eq!(task.await.unwrap(), Ended::Served);
}

#[tokio::test]
async fn answers_the_relay_will_not_carry_become_a_502() {
    let big = format!(
        "HTTP/1.1 200 OK\r\nX-Pad: {}\r\n\r\n",
        "a".repeat(MAX_HEAD + 100)
    );
    let many = {
        let mut head = String::from("HTTP/1.1 200 OK\r\n");
        for index in 0..=MAX_HEADERS {
            head.push_str(&format!("X-{index}: v\r\n"));
        }
        head.push_str("\r\n");
        head
    };
    let cases: Vec<(&str, Vec<u8>, Failure)> = vec![
        ("a protocol switch", b"HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n\r\n".to_vec(), Failure::Switching),
        ("a proxy login asked by an origin", b"HTTP/1.1 407 Proxy Authentication Required\r\nProxy-Authenticate: Basic realm=\"bank\"\r\n\r\n".to_vec(), Failure::ProxyChallenge),
        ("not HTTP", b"SSH-2.0-OpenSSH_9.6\r\n\r\n".to_vec(), Failure::Malformed),
        ("HTTP/0.9 style", b"<html>no head</html>\r\n\r\n".to_vec(), Failure::Malformed),
        ("a status below 100", b"HTTP/1.1 099 Low\r\n\r\n".to_vec(), Failure::Malformed),
        ("a status above 599", b"HTTP/1.1 600 High\r\n\r\n".to_vec(), Failure::Malformed),
        ("a head over 16 KiB", big.into_bytes(), Failure::Malformed),
        ("over 64 headers", many.into_bytes(), Failure::Malformed),
        ("too many interim answers", "HTTP/1.1 100 Continue\r\n\r\n".repeat(MAX_INTERIM + 1).into_bytes(), Failure::Malformed),
    ];
    for (what, bytes, failure) in cases {
        let (mut client, mut origin, task) = start(Duration::from_secs(5));
        origin.write_all(&bytes).await.unwrap();
        let got = read_until_closed(&mut client).await;
        assert!(
            got.ends_with(&format!("\r\n\r\n{}\n", failure.code())),
            "{what}: {got}"
        );
        assert!(
            got.contains("HTTP/1.1 502 Bad Gateway\r\n"),
            "{what}: {got}"
        );
        assert!(got.contains("Connection: close\r\n"), "{what}");
        assert_eq!(task.await.unwrap(), Ended::Failed(failure), "{what}");
    }
}

#[tokio::test]
async fn an_origin_that_closes_or_stalls_before_an_answer_is_a_502() {
    let (mut client, origin, task) = start(Duration::from_secs(5));
    drop(origin);
    let got = read_until_closed(&mut client).await;
    assert!(
        got.contains("502 Bad Gateway") && got.contains("origin_gave_no_answer"),
        "{got}"
    );
    assert_eq!(task.await.unwrap(), Ended::Failed(Failure::NoAnswer));

    // Half a head, then silence: the idle time ends the wait.
    let (mut client, mut origin, task) = start(Duration::from_millis(200));
    origin
        .write_all(b"HTTP/1.1 200 OK\r\nContent-Le")
        .await
        .unwrap();
    let got = read_until_closed(&mut client).await;
    assert!(got.contains("origin_gave_no_answer"), "{got}");
    assert_eq!(task.await.unwrap(), Ended::Failed(Failure::NoAnswer));
    drop(origin);
}

#[tokio::test]
async fn the_client_leaving_first_is_not_an_answer() {
    let (client, _origin, task) = start(Duration::from_secs(5));
    drop(client);
    // No request body and no answer: with the client gone the exchange waits for the answer
    // (the client may only have half-closed), and the idle time or the origin ends it.
    let ended = tokio::time::timeout(Duration::from_millis(300), task).await;
    assert!(ended.is_err());
}

#[test]
fn a_head_with_no_body_is_rewritten_too() {
    let rewritten = rewrite_head(
        &parse_response(b"HTTP/1.1 204 No Content\r\nConnection: close\r\n\r\n").unwrap(),
    );
    assert_eq!(
        rewritten,
        b"HTTP/1.1 204 No Content\r\nConnection: close\r\n\r\n"
    );
}
