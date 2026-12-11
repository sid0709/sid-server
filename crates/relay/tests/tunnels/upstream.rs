use std::{
    net::SocketAddr,
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
};

use super::support::{connect_request, refusal};
use crate::common::*;
use sid_relay::{config::UpstreamConfig, metrics::Outcome};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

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
