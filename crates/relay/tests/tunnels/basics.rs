use std::{
    sync::{Arc},
};

use crate::common::*;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use sid_relay::{metrics::{Direction, Outcome}};
use tokio::{net::{TcpStream}};
use super::support::{connect_request, refusal};

#[tokio::test]
async fn connect_carries_bytes_both_ways_and_counts_them() {
    let signer = signer();
    let echo = echo_server().await;
    let running = start(lax_config(&signer, "connect", &[echo.port()])).await;
    let token = relay_token(&signer, "acct_a");
    let (head, mut tunnel) = connect_via(
        running.proxy(),
        &format!("127.0.0.1:{}", echo.port()),
        Some(&bearer(&token)),
    )
    .await;
    assert!(
        head.starts_with("HTTP/1.1 200 Connection Established\r\n"),
        "{head}"
    );
    tunnel.write_all(b"hello through the relay").await.unwrap();
    let mut buffer = [0u8; 23];
    tunnel.read_exact(&mut buffer).await.unwrap();
    assert_eq!(&buffer, b"hello through the relay");
    let metrics = Arc::clone(&running.relay.metrics);
    assert_eq!(metrics.count(Outcome::Ok), 1);
    assert_eq!(metrics.active(), 1);
    drop(tunnel);
    eventually(|| metrics.active() == 0).await;
    assert_eq!(metrics.total_bytes(Direction::Up), 23);
    assert_eq!(metrics.total_bytes(Direction::Down), 23);
    running.stop().await;
}

#[tokio::test]
async fn bytes_sent_right_after_the_connect_head_are_not_lost() {
    let signer = signer();
    let echo = echo_server().await;
    let running = start(lax_config(&signer, "pipelined", &[echo.port()])).await;
    let token = relay_token(&signer, "acct_a");
    let authority = format!("127.0.0.1:{}", echo.port());
    let mut stream = TcpStream::connect(running.proxy()).await.unwrap();
    let mut request = connect_request(&authority, &bearer(&token)).into_bytes();
    request.extend_from_slice(b"early bytes");
    stream.write_all(&request).await.unwrap();
    let head = read_head(&mut stream).await;
    assert_eq!(status_of(&head), 200);
    let mut buffer = [0u8; 11];
    stream.read_exact(&mut buffer).await.unwrap();
    assert_eq!(&buffer, b"early bytes");
    running.stop().await;
}

#[tokio::test]
async fn both_forms_of_the_token_log_in() {
    let signer = signer();
    let echo = echo_server().await;
    let running = start(lax_config(&signer, "forms", &[echo.port()])).await;
    let token = relay_token(&signer, "acct_a");
    let authority = format!("127.0.0.1:{}", echo.port());
    for authorization in [
        bearer(&token),
        format!("bearer {token}"),
        basic("sid", &token),
        basic(&token, ""),
        basic("anything", &token),
    ] {
        let (head, _tunnel) = connect_via(running.proxy(), &authority, Some(&authorization)).await;
        assert_eq!(status_of(&head), 200, "{authorization}");
    }
    running.stop().await;
}

#[tokio::test]
async fn plain_http_requests_are_forwarded_without_anything_that_names_the_client() {
    let signer = signer();
    let origin = http_origin().await;
    let port = origin.addr.port();
    let running = start(lax_config(&signer, "plain", &[port])).await;
    let token = relay_token(&signer, "acct_a");

    let request = format!(
        "GET http://127.0.0.1:{port}/path/a?x=1 HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nProxy-Authorization: Bearer {token}\r\nProxy-Connection: keep-alive\r\nX-Forwarded-For: 10.9.8.7\r\nVia: 1.1 elsewhere\r\nUser-Agent: test-agent\r\nAccept: text/plain\r\n\r\n"
    );
    let reply = split_reply(&raw_exchange(running.proxy(), request.as_bytes()).await);
    assert_eq!(reply.status, 200);
    assert_eq!(reply.body, "origin got 0 bytes");
    assert_eq!(
        origin.seen.lock().unwrap()[0],
        format!(
            "GET /path/a?x=1 HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nUser-Agent: test-agent\r\nAccept: text/plain\r\nConnection: close\r\n\r\n"
        )
    );

    // A POST with a body sent in the same write as its head.
    let request = format!(
        "POST http://127.0.0.1:{port}/submit HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nProxy-Authorization: Basic {}\r\nContent-Type: text/plain\r\nContent-Length: 11\r\n\r\nhello=world",
        base64_of(&format!("u:{token}"))
    );
    let reply = split_reply(&raw_exchange(running.proxy(), request.as_bytes()).await);
    assert_eq!(reply.status, 200);
    assert_eq!(reply.body, "origin got 11 bytes");
    {
        let seen = origin.seen.lock().unwrap();
        assert!(
            seen[1].starts_with("POST /submit HTTP/1.1\r\n"),
            "{}",
            seen[1]
        );
        assert!(seen[1].ends_with("\r\n\r\nhello=world"));
        assert!(!seen[1].to_ascii_lowercase().contains("proxy-"));
    }
    assert_eq!(running.relay.metrics.count(Outcome::Ok), 2);
    running.stop().await;
}

fn base64_of(text: &str) -> String {
    use base64::{Engine as _, engine::general_purpose::STANDARD};
    STANDARD.encode(text)
}

#[tokio::test]
async fn requests_that_are_not_proxy_requests_are_turned_away() {
    let signer = signer();
    let origin = http_origin().await;
    let port = origin.addr.port();
    let running = start(lax_config(&signer, "methods", &[port])).await;
    let auth = bearer(&relay_token(&signer, "acct_a"));
    for (request, status, code) in [
        (
            format!("GET / HTTP/1.1\r\nHost: relay\r\nProxy-Authorization: {auth}\r\n\r\n"),
            400,
            "not_a_proxy_request",
        ),
        (
            format!("OPTIONS * HTTP/1.1\r\nProxy-Authorization: {auth}\r\n\r\n"),
            400,
            "not_a_proxy_request",
        ),
        (
            format!(
                "GET https://127.0.0.1:{port}/ HTTP/1.1\r\nProxy-Authorization: {auth}\r\n\r\n"
            ),
            405,
            "method_not_allowed",
        ),
        (
            format!("GET ftp://127.0.0.1:{port}/ HTTP/1.1\r\nProxy-Authorization: {auth}\r\n\r\n"),
            405,
            "method_not_allowed",
        ),
        (
            format!(
                "GET http://127.0.0.1:{port}/ HTTP/1.1\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nProxy-Authorization: {auth}\r\n\r\n"
            ),
            400,
            "upgrade_not_supported",
        ),
        (
            format!(
                "GET http://user:pw@127.0.0.1:{port}/ HTTP/1.1\r\nProxy-Authorization: {auth}\r\n\r\n"
            ),
            400,
            "bad_uri",
        ),
        (
            format!(
                "GET http://127.0.0.1:{port}/a#frag HTTP/1.1\r\nProxy-Authorization: {auth}\r\n\r\n"
            ),
            400,
            "bad_uri",
        ),
    ] {
        let (got, body, head) = refusal(running.proxy(), &request).await;
        assert_eq!((got, body.as_str()), (status, code), "{request:?}");
        assert_eq!(header_of(&head, "connection"), Some("close"));
    }
    assert!(origin.seen.lock().unwrap().is_empty());
    running.stop().await;
}
