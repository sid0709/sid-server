//! The TLS proxy listener, with a certificate made on the spot.
#![allow(deprecated)]

mod common;

use std::{path::Path, sync::Arc, time::Duration};

use common::*;
use rustls::pki_types::{CertificateDer, ServerName};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpStream,
};
use tokio_rustls::{TlsConnector, client::TlsStream};

fn connector(roots: &[CertificateDer<'static>]) -> TlsConnector {
    connector_with_alpn(roots, &[b"http/1.1"])
}

fn connector_with_alpn(roots: &[CertificateDer<'static>], alpn: &[&[u8]]) -> TlsConnector {
    let mut store = rustls::RootCertStore::empty();
    for cert in roots {
        store.add(cert.clone()).unwrap();
    }
    let mut config = rustls::ClientConfig::builder_with_provider(Arc::new(
        rustls::crypto::ring::default_provider(),
    ))
    .with_safe_default_protocol_versions()
    .unwrap()
    .with_root_certificates(store)
    .with_no_client_auth();
    config.alpn_protocols = alpn.iter().map(|protocol| protocol.to_vec()).collect();
    TlsConnector::from(Arc::new(config))
}

/// Writes a fresh self-signed certificate and key for `localhost`; returns the certificate.
fn write_pair(dir: &Path) -> CertificateDer<'static> {
    let certified = rcgen::generate_simple_self_signed(vec!["localhost".to_owned()]).unwrap();
    std::fs::write(dir.join("cert.pem"), certified.cert.pem()).unwrap();
    std::fs::write(dir.join("key.pem"), certified.signing_key.serialize_pem()).unwrap();
    certified.cert.der().clone()
}

async fn tls_connect(
    connector: &TlsConnector,
    address: std::net::SocketAddr,
) -> std::io::Result<TlsStream<TcpStream>> {
    let tcp = TcpStream::connect(address).await?;
    connector
        .connect(ServerName::try_from("localhost").unwrap(), tcp)
        .await
}

fn tls_config(
    signer: &sid_token::Signer,
    name: &str,
    ports: &[u16],
    dir: &Path,
) -> sid_relay::Config {
    let mut config = lax_config(signer, name, ports);
    config.tls_bind = Some("127.0.0.1:0".parse().unwrap());
    config.tls_cert = Some(dir.join("cert.pem"));
    config.tls_key = Some(dir.join("key.pem"));
    config
}

#[tokio::test]
async fn a_tunnel_through_the_tls_listener() {
    let signer = signer();
    let echo = echo_server().await;
    let dir = temp_dir("tls");
    let cert = write_pair(&dir);
    let running = start(tls_config(&signer, "tls", &[echo.port()], &dir)).await;
    let address = running.relay.tls_addr.expect("a TLS listener");
    let connector = connector(&[cert]);

    let mut tls = tls_connect(&connector, address).await.unwrap();
    assert_eq!(tls.get_ref().1.alpn_protocol(), Some(&b"http/1.1"[..]));
    let token = relay_token(&signer, "acct_t");
    let request = format!(
        "CONNECT 127.0.0.1:{port} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nProxy-Authorization: {}\r\n\r\n",
        basic("sid", &token),
        port = echo.port()
    );
    tls.write_all(request.as_bytes()).await.unwrap();
    let head = read_head(&mut tls).await;
    assert_eq!(status_of(&head), 200, "{head}");
    tls.write_all(b"secret words").await.unwrap();
    let mut buffer = [0u8; 12];
    tls.read_exact(&mut buffer).await.unwrap();
    assert_eq!(&buffer, b"secret words");

    // A refusal comes through TLS as well.
    let mut other = tls_connect(&connector, address).await.unwrap();
    other
        .write_all(b"CONNECT 127.0.0.1:1 HTTP/1.1\r\n\r\n")
        .await
        .unwrap();
    assert_eq!(status_of(&read_head(&mut other).await), 407);

    // A client that does not trust the certificate does not get in.
    let stranger = connector_without_roots();
    assert!(tls_connect(&stranger, address).await.is_err());
    // And plain bytes to the TLS port get no HTTP answer at all.
    let mut plain = TcpStream::connect(address).await.unwrap();
    plain
        .write_all(b"CONNECT 127.0.0.1:1 HTTP/1.1\r\n\r\n")
        .await
        .unwrap();
    let mut answer = Vec::new();
    let _ = tokio::time::timeout(Duration::from_secs(3), plain.read_to_end(&mut answer)).await;
    assert!(!String::from_utf8_lossy(&answer).starts_with("HTTP/1."));
    running.stop().await;
}

fn connector_without_roots() -> TlsConnector {
    connector(&[])
}

#[tokio::test]
async fn a_renewed_certificate_is_picked_up_and_a_broken_one_is_not() {
    let signer = signer();
    let echo = echo_server().await;
    let dir = temp_dir("tls-reload");
    let first = write_pair(&dir);
    let mut config = tls_config(&signer, "tls-reload", &[echo.port()], &dir);
    config.tls_reload = Duration::from_millis(100);
    let running = start(config).await;
    let address = running.relay.tls_addr.unwrap();

    async fn presented(
        address: std::net::SocketAddr,
        trusted: &[CertificateDer<'static>],
    ) -> Option<Vec<u8>> {
        let tls = tls_connect(&connector(trusted), address).await.ok()?;
        let certs = tls.get_ref().1.peer_certificates()?;
        Some(certs[0].as_ref().to_vec())
    }

    assert_eq!(
        presented(address, std::slice::from_ref(&first))
            .await
            .unwrap(),
        first.as_ref()
    );

    // The files change: a new certificate, as after a renewal.
    tokio::time::sleep(Duration::from_millis(1100)).await;
    let second = write_pair(&dir);
    assert_ne!(first.as_ref(), second.as_ref());
    let both = [first.clone(), second.clone()];
    let mut renewed = false;
    for _ in 0..60 {
        if presented(address, &both).await.as_deref() == Some(second.as_ref()) {
            renewed = true;
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    assert!(renewed, "the new certificate was not picked up");

    // A broken file leaves the certificate in use.
    tokio::time::sleep(Duration::from_millis(1100)).await;
    std::fs::write(dir.join("cert.pem"), "this is not a certificate").unwrap();
    tokio::time::sleep(Duration::from_millis(600)).await;
    assert_eq!(
        presented(address, &both).await.as_deref(),
        Some(second.as_ref())
    );
    running.stop().await;
}

#[tokio::test]
async fn a_listener_with_a_bad_certificate_does_not_start() {
    let signer = signer();
    let dir = temp_dir("tls-bad");
    std::fs::write(dir.join("cert.pem"), "nothing").unwrap();
    std::fs::write(dir.join("key.pem"), "nothing").unwrap();
    let config = tls_config(&signer, "tls-bad", &[443], &dir);
    let shutdown = sid_svc::shutdown::Shutdown::new();
    let result = sid_relay::Relay::start(config, shutdown).await;
    assert!(result.is_err());
}

#[tokio::test]
async fn a_relay_chained_to_an_https_upstream_checks_its_certificate() {
    let signer = signer();
    let echo = echo_server().await;
    let secret = "peer-secret-0123456789abcdef-0123456789";

    // The egress speaks TLS with a certificate for `localhost`.
    let dir = temp_dir("tls-chain");
    let cert = write_pair(&dir);
    let mut egress_config = tls_config(&signer, "tls-egress", &[echo.port()], &dir);
    egress_config.peer_secrets = vec![secret.to_owned()];
    let egress = start(egress_config).await;
    let egress_port = egress.relay.tls_addr.unwrap().port();

    let upstream = |trust: bool| {
        let mut config = lax_config(&signer, "tls-ingress", &[echo.port()]);
        config.upstream = Some(sid_relay::config::UpstreamConfig {
            tls: true,
            host: "localhost".into(),
            port: egress_port,
            token: Some(secret.to_owned()),
        });
        if trust {
            config.extra_roots = vec![cert.as_ref().to_vec()];
        }
        config
    };
    let auth = bearer(&relay_token(&signer, "acct_a"));
    let authority = format!("127.0.0.1:{}", echo.port());

    // With the egress's certificate trusted, the tunnel goes through.
    let ingress = start(upstream(true)).await;
    let (head, mut tunnel) = connect_via(ingress.proxy(), &authority, Some(&auth)).await;
    assert_eq!(status_of(&head), 200, "{head}");
    tunnel.write_all(b"over tls").await.unwrap();
    let mut buffer = [0u8; 8];
    tunnel.read_exact(&mut buffer).await.unwrap();
    assert_eq!(&buffer, b"over tls");
    drop(tunnel);
    ingress.stop().await;

    // Without it (the certificate is not signed by a public root) the relay refuses to send
    // the secret there.
    let ingress = start(upstream(false)).await;
    let answer = raw_exchange(
        ingress.proxy(),
        format!("CONNECT {authority} HTTP/1.1\r\nProxy-Authorization: {auth}\r\n\r\n").as_bytes(),
    )
    .await;
    let reply = split_reply(&answer);
    assert_eq!(
        (reply.status, reply.body.trim()),
        (502, "egress_unreachable")
    );
    ingress.stop().await;
    egress.stop().await;
}

#[tokio::test]
async fn clients_with_or_without_alpn_get_http_1_1() {
    let signer = signer();
    let echo = echo_server().await;
    let dir = temp_dir("tls-alpn");
    let cert = write_pair(&dir);
    let running = start(tls_config(&signer, "tls-alpn", &[echo.port()], &dir)).await;
    let address = running.relay.tls_addr.unwrap();
    let token = relay_token(&signer, "acct_t");
    // The bytes of the proxy relay inside Sid (`Kind::Https`): no ALPN at all, CONNECT with
    // `Proxy-Connection`, Basic login with the access token as the password.
    let sid_client = format!(
        "CONNECT 127.0.0.1:{port} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nProxy-Connection: keep-alive\r\nProxy-Authorization: {}\r\n\r\n",
        basic("sid", &token),
        port = echo.port()
    );
    for (alpn, expected) in [
        (vec![], None),
        (vec![&b"http/1.1"[..]], Some(&b"http/1.1"[..])),
        // Chromium offers HTTP/2 first; the relay speaks only HTTP/1.1 and says so.
        (vec![&b"h2"[..], &b"http/1.1"[..]], Some(&b"http/1.1"[..])),
    ] {
        let connector = connector_with_alpn(std::slice::from_ref(&cert), &alpn);
        let mut tls = tls_connect(&connector, address).await.unwrap();
        assert_eq!(tls.get_ref().1.alpn_protocol(), expected, "{alpn:?}");
        tls.write_all(sid_client.as_bytes()).await.unwrap();
        let head = read_head(&mut tls).await;
        assert_eq!(status_of(&head), 200, "{head}");
        tls.write_all(b"ok").await.unwrap();
        let mut buffer = [0u8; 2];
        tls.read_exact(&mut buffer).await.unwrap();
        assert_eq!(&buffer, b"ok");
    }
    // A client that offers only HTTP/2 is turned away at the handshake.
    let h2_only = connector_with_alpn(std::slice::from_ref(&cert), &[b"h2"]);
    assert!(tls_connect(&h2_only, address).await.is_err());
    running.stop().await;
}
