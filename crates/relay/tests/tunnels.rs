//! The relay as a client sees it: bytes over real sockets, an in-process relay on ephemeral ports.

mod common;

use std::{
    net::SocketAddr,
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
    time::Duration,
};

use common::*;
use sid_relay::{
    config::UpstreamConfig,
    metrics::{Direction, Outcome, Reason},
};
use sid_token::scope;
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{TcpListener, TcpStream},
};

/// Sends a request that is expected to be refused and returns the status and the refusal's code.
async fn refusal(proxy: SocketAddr, request: &str) -> (u16, String, String) {
    let answer = raw_exchange(proxy, request.as_bytes()).await;
    let reply = split_reply(&answer);
    (reply.status, reply.body.trim().to_owned(), reply.head)
}

fn connect_request(authority: &str, authorization: &str) -> String {
    format!(
        "CONNECT {authority} HTTP/1.1\r\nHost: {authority}\r\nProxy-Authorization: {authorization}\r\n\r\n"
    )
}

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

#[tokio::test]
async fn without_a_good_token_every_failure_gets_the_same_answer() {
    let signer = signer();
    let echo = echo_server().await;
    let running = start(lax_config(&signer, "auth", &[echo.port()])).await;
    let authority = format!("127.0.0.1:{}", echo.port());
    let expired = token(&signer, "acct_a", &[scope::RELAY], -60);
    let forged = relay_token(&sid_token::Signer::from_seed([7; 32]), "acct_a");
    let mut answers = Vec::new();
    for authorization in [
        None,
        Some("Bearer nonsense".to_owned()),
        Some(bearer(&expired)),
        Some(bearer(&forged)),
        Some("Basic !!!".to_owned()),
        Some("Digest abc".to_owned()),
        Some(basic("sid", "")),
    ] {
        let mut request = format!("CONNECT {authority} HTTP/1.1\r\n");
        if let Some(value) = &authorization {
            request.push_str(&format!("Proxy-Authorization: {value}\r\n"));
        }
        request.push_str("\r\n");
        let answer = raw_exchange(running.proxy(), request.as_bytes()).await;
        let reply = split_reply(&answer);
        assert_eq!(reply.status, 407, "{authorization:?}");
        assert_eq!(
            headers_of(&reply.head, "proxy-authenticate"),
            ["Bearer realm=\"sid-relay\"", "Basic realm=\"sid-relay\""]
        );
        assert_eq!(header_of(&reply.head, "connection"), Some("close"));
        answers.push(answer);
    }
    assert!(
        answers.windows(2).all(|pair| pair[0] == pair[1]),
        "the answers differ"
    );

    // A genuine token for another service is told so.
    let other = token(&signer, "acct_a", &[scope::SYNC, scope::ALIAS], 900);
    let (status, body, _) = refusal(
        running.proxy(),
        &connect_request(&authority, &bearer(&other)),
    )
    .await;
    assert_eq!((status, body.as_str()), (403, "wrong_scope"));

    let metrics = &running.relay.metrics;
    assert_eq!(metrics.count(Outcome::Auth), 8);
    assert_eq!(metrics.count(Outcome::Ok), 0);
    assert_eq!(metrics.refusals(Reason::Auth), 7);
    assert_eq!(metrics.refusals(Reason::WrongScope), 1);
    running.stop().await;
}

#[tokio::test]
async fn private_and_odd_destinations_and_forbidden_ports_are_refused() {
    let signer = signer();
    // The real protections: no allow_private_destinations, the default ports.
    let running = start(config(&signer, "refuse")).await;
    let auth = bearer(&relay_token(&signer, "acct_r"));
    for (authority, status, code) in [
        ("127.0.0.1:443", 403, "address_not_allowed"),
        ("127.0.0.1:80", 403, "address_not_allowed"),
        ("10.1.2.3:443", 403, "address_not_allowed"),
        ("172.16.0.9:80", 403, "address_not_allowed"),
        ("192.168.1.1:443", 403, "address_not_allowed"),
        ("169.254.169.254:80", 403, "address_not_allowed"),
        ("100.100.100.200:80", 403, "address_not_allowed"),
        ("0.0.0.0:80", 403, "address_not_allowed"),
        ("[::1]:443", 403, "address_not_allowed"),
        ("[::ffff:127.0.0.1]:443", 403, "address_not_allowed"),
        ("[::ffff:7f00:1]:443", 403, "address_not_allowed"),
        ("[fd00:ec2::254]:80", 403, "address_not_allowed"),
        ("[fe80::1]:443", 403, "address_not_allowed"),
        ("[2002:7f00:1::1]:443", 403, "address_not_allowed"),
        ("localhost:443", 403, "name_not_allowed"),
        ("LocalHost.:443", 403, "name_not_allowed"),
        ("api.localhost:443", 403, "name_not_allowed"),
        ("printer.local:80", 403, "name_not_allowed"),
        ("db.internal:443", 403, "name_not_allowed"),
        ("singlelabel:443", 403, "name_not_allowed"),
        ("0x7f.1:443", 400, "bad_host"),
        ("0x7f.0x0.0x0.0x1:443", 400, "bad_host"),
        ("2130706433:443", 400, "bad_host"),
        ("127.1:443", 400, "bad_host"),
        ("0177.0.0.1:443", 400, "bad_host"),
        ("[::1:443", 400, "bad_host"),
        ("example.com", 400, "missing_port"),
        ("example.com:0", 400, "bad_port"),
        ("exa_mple.com:443", 400, "bad_host"),
        ("8.8.8.8:22", 403, "port_not_allowed"),
        ("8.8.8.8:25", 403, "port_not_allowed"),
        ("8.8.8.8:465", 403, "port_not_allowed"),
        ("8.8.8.8:587", 403, "port_not_allowed"),
        ("8.8.8.8:2525", 403, "port_not_allowed"),
        ("8.8.8.8:8080", 403, "port_not_allowed"),
        ("example.com:3306", 403, "port_not_allowed"),
        ("127.0.0.1:22", 403, "port_not_allowed"),
    ] {
        let (got, body, _) = refusal(running.proxy(), &connect_request(authority, &auth)).await;
        assert_eq!((got, body.as_str()), (status, code), "CONNECT {authority}");
    }
    // The same rules for plain requests.
    for (url, status, code) in [
        ("http://127.0.0.1/", 403, "address_not_allowed"),
        (
            "http://169.254.169.254/latest/meta-data/",
            403,
            "address_not_allowed",
        ),
        ("http://[::1]/", 403, "address_not_allowed"),
        ("http://localhost/admin", 403, "name_not_allowed"),
        ("http://8.8.8.8:25/", 403, "port_not_allowed"),
        ("http://8.8.8.8:8080/", 403, "port_not_allowed"),
        ("http://2130706433/", 400, "bad_host"),
    ] {
        let request = format!("GET {url} HTTP/1.1\r\nProxy-Authorization: {auth}\r\n\r\n");
        let (got, body, _) = refusal(running.proxy(), &request).await;
        assert_eq!((got, body.as_str()), (status, code), "GET {url}");
    }
    let metrics = &running.relay.metrics;
    assert_eq!(metrics.count(Outcome::Ok), 0);
    assert!(metrics.refusals(Reason::Address) >= 14);
    assert!(metrics.refusals(Reason::Port) >= 8);
    assert!(metrics.refusals(Reason::Name) >= 6);
    running.stop().await;
}

#[tokio::test]
async fn a_name_that_resolves_only_to_private_addresses_is_never_connected_to() {
    let signer = signer();
    let spy = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let spy_address = spy.local_addr().unwrap();
    let lookups = Arc::new(AtomicUsize::new(0));
    let mut config = config(&signer, "rebind");
    config.allowed_ports = vec![spy_address.port()];
    let counted = Arc::clone(&lookups);
    config.resolver = Some(Arc::new(move |_name: &str, port: u16| -> Vec<SocketAddr> {
        counted.fetch_add(1, Ordering::SeqCst);
        // A public-looking name that points inside: loopback and a private address.
        vec![
            SocketAddr::new(spy_address.ip(), port),
            SocketAddr::from(([10, 0, 0, 7], port)),
        ]
    }));
    let running = start(config).await;
    let auth = bearer(&relay_token(&signer, "acct_r"));
    let authority = format!("rebind.example.com:{}", spy_address.port());
    let (status, body, _) = refusal(running.proxy(), &connect_request(&authority, &auth)).await;
    assert_eq!((status, body.as_str()), (403, "address_not_allowed"));
    assert!(
        tokio::time::timeout(Duration::from_millis(300), spy.accept())
            .await
            .is_err(),
        "the relay connected to a private address"
    );
    assert_eq!(lookups.load(Ordering::SeqCst), 1);
    running.stop().await;
}

#[tokio::test]
async fn a_name_is_looked_up_once_and_the_address_that_was_judged_is_used() {
    let signer = signer();
    let echo = echo_server().await;
    let lookups = Arc::new(AtomicUsize::new(0));
    let mut config = lax_config(&signer, "lookup", &[echo.port()]);
    let counted = Arc::clone(&lookups);
    config.resolver = Some(Arc::new(move |name: &str, port: u16| -> Vec<SocketAddr> {
        assert_eq!(name, "app.example.com");
        counted.fetch_add(1, Ordering::SeqCst);
        vec![SocketAddr::new(echo.ip(), port)]
    }));
    let running = start(config).await;
    let auth = bearer(&relay_token(&signer, "acct_a"));
    let (head, mut tunnel) = connect_via(
        running.proxy(),
        &format!("App.Example.COM.:{}", echo.port()),
        Some(&auth),
    )
    .await;
    assert_eq!(status_of(&head), 200);
    tunnel.write_all(b"ping").await.unwrap();
    let mut buffer = [0u8; 4];
    tunnel.read_exact(&mut buffer).await.unwrap();
    assert_eq!(&buffer, b"ping");
    assert_eq!(lookups.load(Ordering::SeqCst), 1);
    // A name that does not resolve is a bad gateway, not a hang.
    let mut empty = lax_config(&signer, "nolookup", &[443]);
    empty.resolver = Some(Arc::new(|_: &str, _: u16| -> Vec<SocketAddr> {
        Vec::new()
    }));
    let other = start(empty).await;
    let (status, body, _) = refusal(
        other.proxy(),
        &connect_request("nowhere.example.com:443", &auth),
    )
    .await;
    assert_eq!((status, body.as_str()), (502, "name_not_found"));
    other.stop().await;
    running.stop().await;
}

#[tokio::test]
async fn a_destination_that_does_not_answer_is_reported() {
    let signer = signer();
    // A port nobody listens on.
    let closed = {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        listener.local_addr().unwrap().port()
    };
    let running = start(lax_config(&signer, "closed", &[closed])).await;
    let auth = bearer(&relay_token(&signer, "acct_a"));
    let (status, body, _) = refusal(
        running.proxy(),
        &connect_request(&format!("127.0.0.1:{closed}"), &auth),
    )
    .await;
    assert_eq!((status, body.as_str()), (502, "unreachable"));
    assert_eq!(running.relay.metrics.count(Outcome::Error), 1);
    running.stop().await;
}

#[tokio::test]
async fn an_account_cannot_open_more_tunnels_than_allowed() {
    let signer = signer();
    let echo = echo_server().await;
    let mut config = lax_config(&signer, "concurrency", &[echo.port()]);
    config.max_conns_per_account = 2;
    let running = start(config).await;
    let authority = format!("127.0.0.1:{}", echo.port());
    let first = bearer(&relay_token(&signer, "acct_a"));
    let second = bearer(&relay_token(&signer, "acct_b"));

    let (head, a1) = connect_via(running.proxy(), &authority, Some(&first)).await;
    assert_eq!(status_of(&head), 200);
    let (head, _a2) = connect_via(running.proxy(), &authority, Some(&first)).await;
    assert_eq!(status_of(&head), 200);
    let answer = raw_exchange(
        running.proxy(),
        connect_request(&authority, &first).as_bytes(),
    )
    .await;
    let reply = split_reply(&answer);
    assert_eq!(reply.status, 429);
    assert_eq!(reply.body.trim(), "too_many_tunnels");
    assert!(header_of(&reply.head, "retry-after").is_some());
    // Another account has its own tunnels.
    let (head, _b1) = connect_via(running.proxy(), &authority, Some(&second)).await;
    assert_eq!(status_of(&head), 200);
    // Closing one gives the place back.
    drop(a1);
    let metrics = Arc::clone(&running.relay.metrics);
    let mut again = None;
    for _ in 0..60 {
        let (head, stream) = connect_via(running.proxy(), &authority, Some(&first)).await;
        if status_of(&head) == 200 {
            again = Some(stream);
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert!(again.is_some(), "the place was not given back");
    assert!(metrics.count(Outcome::Limit) >= 1);
    assert!(metrics.refusals(Reason::AccountLimit) >= 1);
    running.stop().await;
}

#[tokio::test]
async fn when_the_tunnels_are_all_taken_a_login_gets_a_503() {
    let signer = signer();
    let echo = echo_server().await;
    let mut config = lax_config(&signer, "full", &[echo.port()]);
    config.max_conns_total = 2;
    let running = start(config).await;
    let authority = format!("127.0.0.1:{}", echo.port());
    let auth = bearer(&relay_token(&signer, "acct_a"));
    let (_, _t1) = connect_via(running.proxy(), &authority, Some(&auth)).await;
    let (_, _t2) = connect_via(running.proxy(), &authority, Some(&auth)).await;
    let other = bearer(&relay_token(&signer, "acct_b"));
    let answer = raw_exchange(
        running.proxy(),
        connect_request(&authority, &other).as_bytes(),
    )
    .await;
    let reply = split_reply(&answer);
    assert_eq!((reply.status, reply.body.trim()), (503, "relay_busy"));
    assert!(header_of(&reply.head, "retry-after").is_some());
    assert_eq!(running.relay.metrics.refusals(Reason::Capacity), 1);
    running.stop().await;
}

#[tokio::test]
async fn a_tunnel_that_moves_nothing_is_closed_at_the_idle_time() {
    let signer = signer();
    let echo = echo_server().await;
    let mut config = lax_config(&signer, "idle", &[echo.port()]);
    config.idle_timeout = Duration::from_millis(300);
    let running = start(config).await;
    let auth = bearer(&relay_token(&signer, "acct_a"));
    let (head, mut tunnel) = connect_via(
        running.proxy(),
        &format!("127.0.0.1:{}", echo.port()),
        Some(&auth),
    )
    .await;
    assert_eq!(status_of(&head), 200);
    let mut buffer = [0u8; 1];
    let read = tokio::time::timeout(Duration::from_secs(3), tunnel.read(&mut buffer))
        .await
        .expect("the relay closes an idle tunnel");
    assert_eq!(read.unwrap(), 0);
    running.stop().await;
}

#[tokio::test]
async fn the_lifetime_caps_even_a_busy_tunnel() {
    let signer = signer();
    let echo = echo_server().await;
    let mut config = lax_config(&signer, "lifetime", &[echo.port()]);
    config.max_lifetime = Duration::from_millis(500);
    let running = start(config).await;
    let auth = bearer(&relay_token(&signer, "acct_a"));
    let (_, mut tunnel) = connect_via(
        running.proxy(),
        &format!("127.0.0.1:{}", echo.port()),
        Some(&auth),
    )
    .await;
    let started = std::time::Instant::now();
    let mut buffer = [0u8; 1];
    loop {
        if tunnel.write_all(b"x").await.is_err() {
            break;
        }
        match tokio::time::timeout(Duration::from_secs(3), tunnel.read(&mut buffer)).await {
            Ok(Ok(1)) => tokio::time::sleep(Duration::from_millis(50)).await,
            _ => break,
        }
        assert!(
            started.elapsed() < Duration::from_secs(5),
            "the tunnel outlived its lifetime"
        );
    }
    assert!(started.elapsed() >= Duration::from_millis(400));
    running.stop().await;
}

#[tokio::test]
async fn the_daily_allowance_ends_tunnels_and_refuses_new_ones() {
    let signer = signer();
    let echo = echo_server().await;
    let mut config = lax_config(&signer, "daily", &[echo.port()]);
    config.daily_bytes_per_account = 4000;
    let running = start(config).await;
    let authority = format!("127.0.0.1:{}", echo.port());
    let auth = bearer(&relay_token(&signer, "acct_d"));
    let (_, mut tunnel) = connect_via(running.proxy(), &authority, Some(&auth)).await;
    // 1500 up and 1500 back use 3000 of the 4000.
    tunnel.write_all(&[1u8; 1500]).await.unwrap();
    let mut buffer = [0u8; 1500];
    tunnel.read_exact(&mut buffer).await.unwrap();
    // The next 1500 would go over: the tunnel is ended instead.
    tunnel.write_all(&[1u8; 1500]).await.unwrap();
    let mut rest = Vec::new();
    tokio::time::timeout(Duration::from_secs(3), tunnel.read_to_end(&mut rest))
        .await
        .expect("the relay ends the tunnel")
        .ok();
    assert!(
        rest.len() < 1500,
        "the second chunk must not come back whole"
    );
    let answer = raw_exchange(
        running.proxy(),
        connect_request(&authority, &auth).as_bytes(),
    )
    .await;
    let reply = split_reply(&answer);
    assert_eq!(reply.status, 429);
    assert_eq!(reply.body.trim(), "daily_limit_reached");
    assert!(
        header_of(&reply.head, "retry-after")
            .unwrap()
            .parse::<u64>()
            .unwrap()
            > 3000
    );
    // Another account is not affected.
    let other = bearer(&relay_token(&signer, "acct_e"));
    let (head, _t) = connect_via(running.proxy(), &authority, Some(&other)).await;
    assert_eq!(status_of(&head), 200);
    running.stop().await;
}

#[tokio::test]
async fn the_bandwidth_of_an_account_is_shared_by_its_tunnels() {
    let signer = signer();
    let echo = echo_server().await;
    let mut config = lax_config(&signer, "bandwidth", &[echo.port()]);
    config.rate_bps_per_account = 30_000;
    let running = start(config).await;
    let authority = format!("127.0.0.1:{}", echo.port());
    let auth = bearer(&relay_token(&signer, "acct_a"));
    let (_, mut tunnel) = connect_via(running.proxy(), &authority, Some(&auth)).await;
    // 20 000 up and 20 000 back are 40 000 bytes against 30 000 per second: more than 300 ms.
    let started = std::time::Instant::now();
    tunnel.write_all(&vec![3u8; 20_000]).await.unwrap();
    let mut buffer = vec![0u8; 20_000];
    tunnel.read_exact(&mut buffer).await.unwrap();
    let took = started.elapsed();
    assert!(took >= Duration::from_millis(250), "{took:?}");
    assert!(took < Duration::from_secs(5), "{took:?}");
    running.stop().await;
}

#[tokio::test]
async fn heads_that_are_too_big_too_slow_or_not_http_get_the_right_answers() {
    let signer = signer();
    let mut config = config(&signer, "heads");
    config.header_timeout = Duration::from_millis(300);
    let running = start(config).await;

    let mut huge = b"CONNECT example.com:443 HTTP/1.1\r\nX-Pad: ".to_vec();
    huge.extend(std::iter::repeat_n(b'a', 20_000));
    huge.extend_from_slice(b"\r\n\r\n");
    let reply = split_reply(&raw_exchange(running.proxy(), &huge).await);
    assert_eq!(reply.status, 431);

    let reply = split_reply(
        &raw_exchange(
            running.proxy(),
            b"\x16\x03\x01\x02\x00\x01\x00\x01\xfc\x03\x03\r\n\r\n",
        )
        .await,
    );
    assert_eq!(reply.status, 400);

    // A client that connects and says nothing.
    let mut quiet = TcpStream::connect(running.proxy()).await.unwrap();
    let mut answer = Vec::new();
    tokio::time::timeout(Duration::from_secs(3), quiet.read_to_end(&mut answer))
        .await
        .expect("the relay gives up on a silent client")
        .unwrap();
    assert_eq!(split_reply(&answer).status, 408);

    // A client that leaves without a word is not counted as anything.
    drop(TcpStream::connect(running.proxy()).await.unwrap());
    let metrics = &running.relay.metrics;
    assert_eq!(metrics.refusals(Reason::HeadTooLarge), 1);
    assert_eq!(metrics.refusals(Reason::HeadTimeout), 1);
    running.stop().await;
}

#[tokio::test]
async fn the_denylist_keeps_everyone_away_and_is_read_again_when_it_changes() {
    let signer = signer();
    let echo = echo_server().await;
    let dir = temp_dir("denylist");
    let list = dir.join("deny.txt");
    std::fs::write(&list, "# nobody yet\n").unwrap();
    let mut config = lax_config(&signer, "denylist", &[echo.port(), 443, 80]);
    config.denylist = Some(list.clone());
    let running = start(config).await;
    let authority = format!("127.0.0.1:{}", echo.port());
    let auth = bearer(&relay_token(&signer, "acct_a"));
    let (head, _t) = connect_via(running.proxy(), &authority, Some(&auth)).await;
    assert_eq!(status_of(&head), 200);

    // The file's modification time is the signal, so make sure it differs from the first one.
    tokio::time::sleep(Duration::from_millis(1100)).await;
    std::fs::write(&list, "127.0.0.0/8\n*.blocked.example # an abuse report\n").unwrap();
    let proxy = running.proxy();
    let mut denied = false;
    for _ in 0..60 {
        // (Until the list is read again this opens a tunnel, which is dropped at once.)
        let (head, _stream) = connect_via(proxy, &authority, Some(&auth)).await;
        if status_of(&head) == 403 {
            denied = true;
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    assert!(denied, "the new denylist was not picked up");
    let (status, body, _) = refusal(proxy, &connect_request(&authority, &auth)).await;
    assert_eq!((status, body.as_str()), (403, "destination_denied"));
    let (status, body, _) =
        refusal(proxy, &connect_request("www.blocked.example:443", &auth)).await;
    assert_eq!((status, body.as_str()), (403, "destination_denied"));
    let (status, body, _) = refusal(proxy, &connect_request("blocked.example:443", &auth)).await;
    assert_eq!((status, body.as_str()), (403, "destination_denied"));
    // The same for a plain request.
    let request =
        format!("GET http://www.blocked.example/ HTTP/1.1\r\nProxy-Authorization: {auth}\r\n\r\n");
    let (status, body, _) = refusal(proxy, &request).await;
    assert_eq!((status, body.as_str()), (403, "destination_denied"));
    assert!(running.relay.metrics.refusals(Reason::Denylist) >= 4);
    running.stop().await;
}

#[tokio::test]
async fn a_stop_lets_tunnels_finish_within_the_drain_time_and_then_ends_them() {
    let signer = signer();
    let echo = echo_server().await;
    let mut config = lax_config(&signer, "drain", &[echo.port()]);
    config.drain = Duration::from_millis(800);
    let running = start(config).await;
    let proxy = running.proxy();
    let auth = bearer(&relay_token(&signer, "acct_a"));
    let (_, mut tunnel) =
        connect_via(proxy, &format!("127.0.0.1:{}", echo.port()), Some(&auth)).await;
    tunnel.write_all(b"one").await.unwrap();
    let mut buffer = [0u8; 3];
    tunnel.read_exact(&mut buffer).await.unwrap();

    running.shutdown.trigger();
    // No new clients: the listener is gone.
    let mut refused = false;
    for _ in 0..40 {
        if TcpStream::connect(proxy).await.is_err() {
            refused = true;
            break;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    assert!(refused, "the proxy listener still accepts");
    // The tunnel that was open still works during the drain.
    tunnel.write_all(b"two").await.unwrap();
    tunnel.read_exact(&mut buffer).await.unwrap();
    assert_eq!(&buffer, b"two");
    // And then it is cut, and the relay is done.
    let mut rest = Vec::new();
    tokio::time::timeout(Duration::from_secs(5), tunnel.read_to_end(&mut rest))
        .await
        .expect("the tunnel is ended after the drain time")
        .ok();
    tokio::time::timeout(Duration::from_secs(10), running.relay.finished())
        .await
        .expect("the relay finishes");
}

#[tokio::test]
async fn a_second_relay_in_front_carries_the_tunnel_and_the_egress_does_the_judging() {
    let signer = signer();
    let echo = echo_server().await;
    let origin = http_origin().await;
    let secret = "peer-secret-0123456789abcdef-0123456789";
    let ports = [echo.port(), origin.addr.port()];

    let mut egress_config = lax_config(&signer, "egress", &ports);
    egress_config.peer_secrets = vec![secret.to_owned()];
    let egress = start(egress_config).await;

    let upstream = |token: Option<&str>| UpstreamConfig {
        tls: false,
        host: "127.0.0.1".into(),
        port: egress.proxy().port(),
        token: token.map(str::to_owned),
    };
    let mut ingress_config = lax_config(&signer, "ingress", &ports);
    ingress_config.upstream = Some(upstream(Some(secret)));
    let ingress = start(ingress_config).await;

    let auth = bearer(&relay_token(&signer, "acct_a"));
    // A tunnel: user -> ingress -> egress -> echo.
    let (head, mut tunnel) = connect_via(
        ingress.proxy(),
        &format!("127.0.0.1:{}", echo.port()),
        Some(&auth),
    )
    .await;
    assert_eq!(status_of(&head), 200, "{head}");
    tunnel.write_all(b"through two hops").await.unwrap();
    let mut buffer = [0u8; 16];
    tunnel.read_exact(&mut buffer).await.unwrap();
    assert_eq!(&buffer, b"through two hops");
    assert_eq!(egress.relay.metrics.count(Outcome::Ok), 1);
    assert_eq!(ingress.relay.metrics.count(Outcome::Ok), 1);

    // A plain request goes the same way.
    let request = format!(
        "GET http://127.0.0.1:{}/x HTTP/1.1\r\nProxy-Authorization: {auth}\r\n\r\n",
        origin.addr.port()
    );
    let reply = split_reply(&raw_exchange(ingress.proxy(), request.as_bytes()).await);
    assert_eq!(
        (reply.status, reply.body.as_str()),
        (200, "origin got 0 bytes")
    );
    drop(tunnel);

    // An egress is a relay like any other: it takes ordinary access tokens too, and turns away
    // anything else.
    let (head, _s) = connect_via(
        egress.proxy(),
        &format!("127.0.0.1:{}", echo.port()),
        Some(&auth),
    )
    .await;
    assert_eq!(
        status_of(&head),
        200,
        "an access token also works at the egress"
    );
    let (head, _s) = connect_via(
        egress.proxy(),
        &format!("127.0.0.1:{}", echo.port()),
        Some("Bearer not-the-secret"),
    )
    .await;
    assert_eq!(status_of(&head), 407);

    // The ingress with the wrong secret: the egress says 407 and the user is told the egress is
    // misconfigured, not that their own login failed.
    let mut wrong_config = lax_config(&signer, "wrong", &ports);
    wrong_config.upstream = Some(upstream(Some("a-different-secret-0123456789abcdef")));
    let wrong = start(wrong_config).await;
    let (status, body, _) = refusal(
        wrong.proxy(),
        &connect_request(&format!("127.0.0.1:{}", echo.port()), &auth),
    )
    .await;
    assert_eq!(
        (status, body.as_str()),
        (502, "egress_rejected_credentials")
    );
    wrong.stop().await;

    // An egress with the real protections turns the destination down: the user hears a 403.
    let mut strict_egress_config = config(&signer, "strict-egress");
    strict_egress_config.peer_secrets = vec![secret.to_owned()];
    let strict_egress = start(strict_egress_config).await;
    let mut ingress2_config = lax_config(&signer, "ingress2", &[443]);
    ingress2_config.upstream = Some(UpstreamConfig {
        tls: false,
        host: "127.0.0.1".into(),
        port: strict_egress.proxy().port(),
        token: Some(secret.into()),
    });
    let ingress2 = start(ingress2_config).await;
    // The ingress is lax about literal addresses here only so that the question reaches the egress.
    let (status, body, _) =
        refusal(ingress2.proxy(), &connect_request("127.0.0.1:443", &auth)).await;
    assert_eq!((status, body.as_str()), (403, "refused_by_egress"));
    ingress2.stop().await;
    strict_egress.stop().await;

    ingress.stop().await;
    egress.stop().await;
}

#[tokio::test]
async fn the_ingress_hop_does_not_look_names_up_and_judges_only_what_it_can_see() {
    let signer = signer();
    // A stand-in egress: remembers what it was asked and says yes.
    let fake = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let fake_port = fake.local_addr().unwrap().port();
    let asked = Arc::new(std::sync::Mutex::new(Vec::<String>::new()));
    let record = Arc::clone(&asked);
    tokio::spawn(async move {
        loop {
            let Ok((mut socket, _)) = fake.accept().await else {
                return;
            };
            let head = read_head(&mut socket).await;
            record.lock().unwrap().push(head);
            let _ = socket
                .write_all(b"HTTP/1.1 200 Connection Established\r\n\r\n")
                .await;
        }
    });
    let lookups = Arc::new(AtomicUsize::new(0));
    let mut config = config(&signer, "ingress-only");
    config.upstream = Some(UpstreamConfig {
        tls: false,
        host: "127.0.0.1".into(),
        port: fake_port,
        token: Some("peer-secret-0123456789abcdef-0123456789".into()),
    });
    let counted = Arc::clone(&lookups);
    config.resolver = Some(Arc::new(move |_: &str, _: u16| -> Vec<SocketAddr> {
        counted.fetch_add(1, Ordering::SeqCst);
        Vec::new()
    }));
    let running = start(config).await;
    let auth = bearer(&relay_token(&signer, "acct_a"));

    let (head, _t) = connect_via(running.proxy(), "Some-Site.Example.org:443", Some(&auth)).await;
    assert_eq!(status_of(&head), 200);
    assert_eq!(
        lookups.load(Ordering::SeqCst),
        0,
        "the ingress hop resolved a name"
    );
    assert_eq!(
        asked.lock().unwrap()[0],
        "CONNECT some-site.example.org:443 HTTP/1.1\r\nHost: some-site.example.org:443\r\nProxy-Authorization: Bearer peer-secret-0123456789abcdef-0123456789\r\n\r\n"
    );

    // What it can see it still judges: ports, private names, literal addresses.
    for (authority, code) in [
        ("10.0.0.1:443", "address_not_allowed"),
        ("db.internal:443", "name_not_allowed"),
        ("example.org:22", "port_not_allowed"),
    ] {
        let (status, body, _) = refusal(running.proxy(), &connect_request(authority, &auth)).await;
        assert_eq!((status, body.as_str()), (403, code), "{authority}");
    }
    assert_eq!(
        asked.lock().unwrap().len(),
        1,
        "a refused request reached the egress"
    );
    running.stop().await;
}

#[tokio::test]
async fn an_unreachable_egress_is_a_bad_gateway() {
    let signer = signer();
    let closed = {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        listener.local_addr().unwrap().port()
    };
    let mut config = config(&signer, "no-egress");
    config.upstream = Some(UpstreamConfig {
        tls: false,
        host: "127.0.0.1".into(),
        port: closed,
        token: None,
    });
    let running = start(config).await;
    let auth = bearer(&relay_token(&signer, "acct_a"));
    let (status, body, _) =
        refusal(running.proxy(), &connect_request("example.org:443", &auth)).await;
    assert_eq!((status, body.as_str()), (502, "egress_unreachable"));
    running.stop().await;
}
