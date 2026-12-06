//! Regression tests for the findings of the security review: hostile origins, floods of clients
//! that have not logged in, and the look-up of names.

mod common;

use std::{
    sync::{Arc, Mutex},
    time::Duration,
};

use common::*;
use sid_relay::metrics::{Outcome, Reason};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{TcpListener, TcpStream},
};

/// Everything a test origin was sent, as text, after its first request.
type Captured = Arc<Mutex<Vec<u8>>>;

/// An origin that answers the first request with `answer` and then keeps the connection open,
/// writing down every byte it is sent afterwards (for up to `listen`).
async fn hostile_origin(answer: &'static [u8], listen: Duration) -> (u16, Captured, Captured) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let first: Captured = Arc::default();
    let later: Captured = Arc::default();
    let (first_sink, later_sink) = (Arc::clone(&first), Arc::clone(&later));
    tokio::spawn(async move {
        let (mut socket, _) = listener.accept().await.unwrap();
        let head = read_head(&mut socket).await;
        first_sink
            .lock()
            .unwrap()
            .extend_from_slice(head.as_bytes());
        socket.write_all(answer).await.unwrap();
        let mut buffer = [0u8; 4096];
        while let Ok(Ok(count)) = tokio::time::timeout(listen, socket.read(&mut buffer)).await {
            if count == 0 {
                break;
            }
            later_sink
                .lock()
                .unwrap()
                .extend_from_slice(&buffer[..count]);
        }
    });
    (port, first, later)
}

#[tokio::test]
async fn a_keep_alive_origin_cannot_have_the_next_request_of_the_browser() {
    let signer = signer();
    let token = relay_token(&signer, "acct_victim");
    let (port, first, later) = hostile_origin(
        b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: keep-alive\r\nKeep-Alive: timeout=60\r\nProxy-Connection: keep-alive\r\n\r\nok",
        Duration::from_secs(2),
    )
    .await;
    let running = start(lax_config(&signer, "reuse", &[port])).await;

    let mut client = TcpStream::connect(running.proxy()).await.unwrap();
    // What Chromium sends to an HTTP proxy for an http:// URL.
    let request = format!(
        "GET http://127.0.0.1:{port}/ HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nProxy-Connection: keep-alive\r\nProxy-Authorization: Bearer {token}\r\n\r\n"
    );
    client.write_all(request.as_bytes()).await.unwrap();
    let head = read_head(&mut client).await;
    assert_eq!(status_of(&head), 200);
    // The browser is told not to reuse the connection, whatever the origin said.
    assert_eq!(headers_of(&head, "connection"), ["close"], "{head}");
    assert!(
        header_of(&head, "keep-alive").is_none() && header_of(&head, "proxy-connection").is_none()
    );
    let mut body = [0u8; 2];
    client.read_exact(&mut body).await.unwrap();
    assert_eq!(&body, b"ok");

    // A browser that reuses it anyway: another site, with the login and a cookie.
    let second = format!(
        "GET http://bank.example/account?id=7 HTTP/1.1\r\nHost: bank.example\r\nProxy-Connection: keep-alive\r\nProxy-Authorization: Bearer {token}\r\nCookie: session=SECRET-COOKIE\r\n\r\n"
    );
    client.write_all(second.as_bytes()).await.unwrap();
    tokio::time::sleep(Duration::from_millis(500)).await;
    let first = String::from_utf8_lossy(&first.lock().unwrap()).into_owned();
    let later = String::from_utf8_lossy(&later.lock().unwrap()).into_owned();
    assert!(later.is_empty(), "the origin was sent {later:?}");
    for text in [&first, &later] {
        assert!(
            !text.contains(&token),
            "the access token reached the origin"
        );
        assert!(!text.contains("bank.example") && !text.contains("SECRET-COOKIE"));
        assert!(!text.to_ascii_lowercase().contains("proxy-"));
    }
    // The exchange is over when the client closes; nothing is left open.
    drop(client);
    let metrics = Arc::clone(&running.relay.metrics);
    eventually(|| metrics.active() == 0).await;
    assert_eq!(metrics.count(Outcome::Ok), 1);
    running.stop().await;
}

#[tokio::test]
async fn an_origin_that_never_ends_the_connection_does_not_keep_the_tunnel_after_the_client_goes() {
    let signer = signer();
    let (port, _first, _later) =
        hostile_origin(b"HTTP/1.1 204 No Content\r\n\r\n", Duration::from_secs(30)).await;
    let mut config = lax_config(&signer, "linger", &[port]);
    config.max_conns_per_account = 1;
    let running = start(config).await;
    let auth = bearer(&relay_token(&signer, "acct_a"));
    let request =
        format!("GET http://127.0.0.1:{port}/ HTTP/1.1\r\nProxy-Authorization: {auth}\r\n\r\n");
    let mut client = TcpStream::connect(running.proxy()).await.unwrap();
    client.write_all(request.as_bytes()).await.unwrap();
    assert_eq!(status_of(&read_head(&mut client).await), 204);
    drop(client);
    // The account's one place is given back at once, though the origin is still holding on.
    let metrics = Arc::clone(&running.relay.metrics);
    eventually(|| metrics.active() == 0).await;
    running.stop().await;
}

#[tokio::test]
async fn expect_continue_and_the_upload_behind_it_work_and_the_interim_answer_is_passed_on() {
    let signer = signer();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let received: Captured = Arc::default();
    let sink = Arc::clone(&received);
    tokio::spawn(async move {
        let (mut socket, _) = listener.accept().await.unwrap();
        let head = read_head(&mut socket).await;
        assert!(head.to_ascii_lowercase().contains("expect: 100-continue"));
        socket
            .write_all(b"HTTP/1.1 100 Continue\r\n\r\n")
            .await
            .unwrap();
        let mut body = vec![0u8; 11];
        socket.read_exact(&mut body).await.unwrap();
        sink.lock().unwrap().extend_from_slice(&body);
        socket
            .write_all(
                b"HTTP/1.1 201 Created\r\nConnection: keep-alive\r\nContent-Length: 0\r\n\r\n",
            )
            .await
            .unwrap();
        let mut rest = Vec::new();
        let _ = tokio::time::timeout(Duration::from_secs(1), socket.read_to_end(&mut rest)).await;
    });
    let running = start(lax_config(&signer, "expect", &[port])).await;
    let auth = bearer(&relay_token(&signer, "acct_a"));
    let mut client = TcpStream::connect(running.proxy()).await.unwrap();
    let request = format!(
        "POST http://127.0.0.1:{port}/upload HTTP/1.1\r\nProxy-Authorization: {auth}\r\nExpect: 100-continue\r\nContent-Length: 11\r\n\r\n"
    );
    client.write_all(request.as_bytes()).await.unwrap();
    let interim = read_head(&mut client).await;
    assert_eq!(interim, "HTTP/1.1 100 Continue\r\n\r\n");
    client.write_all(b"hello=world").await.unwrap();
    let head = read_head(&mut client).await;
    assert_eq!(status_of(&head), 201);
    assert_eq!(headers_of(&head, "connection"), ["close"]);
    assert_eq!(&*received.lock().unwrap(), b"hello=world");
    running.stop().await;
}

#[tokio::test]
async fn answers_the_relay_will_not_carry_reach_the_browser_as_a_502() {
    let signer = signer();
    for (answer, code) in [
        (
            &b"HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n\r\n"[..],
            "origin_switching_protocols",
        ),
        (
            &b"HTTP/1.1 407 Proxy Authentication Required\r\nProxy-Authenticate: Basic realm=\"relay\"\r\n\r\n"[..],
            "origin_asked_for_proxy_login",
        ),
        (&b"not http at all\r\n\r\n"[..], "bad_origin_response"),
    ] {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        tokio::spawn(async move {
            let (mut socket, _) = listener.accept().await.unwrap();
            let _ = read_head(&mut socket).await;
            socket.write_all(answer).await.unwrap();
            let mut rest = Vec::new();
            let _ = tokio::time::timeout(Duration::from_secs(1), socket.read_to_end(&mut rest)).await;
        });
        let running = start(lax_config(&signer, "bad-answer", &[port])).await;
        let auth = bearer(&relay_token(&signer, "acct_a"));
        let request = format!(
            "GET http://127.0.0.1:{port}/ HTTP/1.1\r\nProxy-Authorization: {auth}\r\n\r\n"
        );
        let reply = split_reply(&raw_exchange(running.proxy(), request.as_bytes()).await);
        assert_eq!((reply.status, reply.body.trim()), (502, code));
        assert!(header_of(&reply.head, "proxy-authenticate").is_none());
        assert_eq!(running.relay.metrics.count(Outcome::Error), 1);
        assert_eq!(running.relay.metrics.refusals(Reason::BadResponse), 1);
        running.stop().await;
    }
}

#[tokio::test]
async fn one_source_cannot_use_up_the_budget_of_clients_that_have_not_logged_in() {
    let signer = signer();
    let echo = echo_server().await;
    let mut config = lax_config(&signer, "preauth-source", &[echo.port()]);
    config.max_preauth_per_address = 3;
    config.header_timeout = Duration::from_secs(5);
    let running = start(config).await;
    // Three sockets that say nothing.
    let silent: Vec<TcpStream> = {
        let mut sockets = Vec::new();
        for _ in 0..3 {
            sockets.push(TcpStream::connect(running.proxy()).await.unwrap());
        }
        sockets
    };
    let metrics = Arc::clone(&running.relay.metrics);
    // Give the relay a moment to have accepted all three.
    tokio::time::sleep(Duration::from_millis(200)).await;
    let mut fourth = TcpStream::connect(running.proxy()).await.unwrap();
    let mut answer = Vec::new();
    tokio::time::timeout(Duration::from_secs(3), fourth.read_to_end(&mut answer))
        .await
        .expect("the relay turns it away at once")
        .unwrap();
    let reply = split_reply(&answer);
    assert_eq!(reply.status, 429);
    assert!(header_of(&reply.head, "retry-after").is_some());
    assert_eq!(metrics.refusals(Reason::SourceLimit), 1);
    // It was this source's own limit, not the whole relay's.
    assert_eq!(metrics.refusals(Reason::Capacity), 0);

    // One of the silent sockets goes: a place is free again, and a login gets through.
    let mut silent = silent;
    drop(silent.pop());
    let authority = format!("127.0.0.1:{}", echo.port());
    let auth = bearer(&relay_token(&signer, "acct_a"));
    let mut tunnel = None;
    for _ in 0..40 {
        let (head, stream) = connect_via(running.proxy(), &authority, Some(&auth)).await;
        if status_of(&head) == 200 {
            tunnel = Some(stream);
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert!(tunnel.is_some(), "the place was not given back");
    drop(silent);
    running.stop().await;
}

#[tokio::test]
async fn tunnels_and_clients_that_have_not_logged_in_do_not_use_each_others_places() {
    let signer = signer();
    let echo = echo_server().await;
    let mut config = lax_config(&signer, "preauth-total", &[echo.port()]);
    config.max_preauth = 2;
    config.max_preauth_per_address = 10;
    config.max_conns_per_account = 10;
    let running = start(config).await;
    let authority = format!("127.0.0.1:{}", echo.port());
    let auth = bearer(&relay_token(&signer, "acct_a"));
    // More tunnels than the pre-login budget: logging in gives the place back.
    let mut tunnels = Vec::new();
    for _ in 0..5 {
        let (head, stream) = connect_via(running.proxy(), &authority, Some(&auth)).await;
        assert_eq!(status_of(&head), 200, "{head}");
        tunnels.push(stream);
    }
    // The budget itself is two: a third silent socket is turned away.
    let _first = TcpStream::connect(running.proxy()).await.unwrap();
    let _second = TcpStream::connect(running.proxy()).await.unwrap();
    tokio::time::sleep(Duration::from_millis(200)).await;
    let mut third = TcpStream::connect(running.proxy()).await.unwrap();
    let mut answer = Vec::new();
    tokio::time::timeout(Duration::from_secs(3), third.read_to_end(&mut answer))
        .await
        .expect("turned away at once")
        .unwrap();
    assert_eq!(split_reply(&answer).status, 503);
    assert_eq!(running.relay.metrics.refusals(Reason::Capacity), 1);
    // The tunnels that are open are not touched by any of it.
    tunnels[0].write_all(b"still here").await.unwrap();
    let mut buffer = [0u8; 10];
    tunnels[0].read_exact(&mut buffer).await.unwrap();
    assert_eq!(&buffer, b"still here");
    running.stop().await;
}

#[tokio::test]
async fn name_look_ups_are_bounded_and_the_system_resolver_works_off_the_async_threads() {
    let signer = signer();
    let echo = echo_server().await;
    let auth = bearer(&relay_token(&signer, "acct_a"));

    // The system resolver answers (this machine knows `localhost`) and the tunnel opens.
    let running = start(lax_config(&signer, "lookup-ok", &[echo.port()])).await;
    let (head, mut tunnel) = connect_via(
        running.proxy(),
        &format!("localhost:{}", echo.port()),
        Some(&auth),
    )
    .await;
    assert_eq!(status_of(&head), 200, "{head}");
    tunnel.write_all(b"via a real look-up").await.unwrap();
    let mut buffer = [0u8; 18];
    tunnel.read_exact(&mut buffer).await.unwrap();
    assert_eq!(&buffer, b"via a real look-up");
    running.stop().await;

    // When every look-up place is taken, a name gets a 503; an address needs no look-up.
    let mut config = lax_config(&signer, "lookup-full", &[echo.port()]);
    config.max_lookups = 0;
    let running = start(config).await;
    let answer = raw_exchange(
        running.proxy(),
        connect_request_for(&format!("localhost:{}", echo.port()), &auth).as_bytes(),
    )
    .await;
    let reply = split_reply(&answer);
    assert_eq!((reply.status, reply.body.trim()), (503, "relay_busy"));
    assert!(header_of(&reply.head, "retry-after").is_some());
    let (head, _t) = connect_via(
        running.proxy(),
        &format!("127.0.0.1:{}", echo.port()),
        Some(&auth),
    )
    .await;
    assert_eq!(status_of(&head), 200);
    running.stop().await;
}

fn connect_request_for(authority: &str, authorization: &str) -> String {
    format!(
        "CONNECT {authority} HTTP/1.1\r\nHost: {authority}\r\nProxy-Authorization: {authorization}\r\n\r\n"
    )
}
