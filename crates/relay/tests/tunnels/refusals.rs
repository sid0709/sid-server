use std::{
    net::SocketAddr,
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
    time::Duration,
};

use super::support::{connect_request, refusal};
use crate::common::*;
use sid_relay::metrics::{Outcome, Reason};
use sid_token::scope;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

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
