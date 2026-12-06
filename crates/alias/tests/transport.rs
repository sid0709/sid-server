//! The two SMTP ends over real sockets: STARTTLS on the receiving side, and the `lettre` sender
//! talking to a fake outbound relay (this crate's own SMTP server with a recording handler).

mod common;

use std::{
    sync::{Arc, Mutex},
    time::Duration,
};

use common::{DOMAIN, Harness, message};
use sid_alias::{
    config::{OutConfig, OutTls},
    outbound::{OutMail, Outbound, SendError, SmtpOutbound},
    smtp::{self, Handler, Peer, Reply, ServerConfig, Transaction},
};
use sid_svc::shutdown::Shutdown;
use tokio::{
    io::{AsyncBufReadExt as _, AsyncWriteExt as _, BufReader},
    net::{TcpListener, TcpStream},
};

// ---- a fake outbound relay -----------------------------------------------------------------

/// An envelope sender, the recipients and the message.
type Mail = (String, Vec<String>, Vec<u8>);

#[derive(Default)]
struct Sink {
    mails: Mutex<Vec<Mail>>,
    refuse_rcpt: Mutex<Option<Reply>>,
}

/// The handler is a newtype so that the test crate may implement the library's trait for it.
struct SinkHandler(Arc<Sink>);

impl Handler for SinkHandler {
    async fn connect(&self, _peer: &Peer) -> Result<(), Reply> {
        Ok(())
    }

    async fn mail(&self, _peer: &Peer, _from: &str, _size: Option<u64>) -> Result<(), Reply> {
        Ok(())
    }

    async fn rcpt(&self, _peer: &Peer, _tx: &Transaction, _to: &str) -> Result<(), Reply> {
        match self.0.refuse_rcpt.lock().unwrap().clone() {
            Some(reply) => Err(reply),
            None => Ok(()),
        }
    }

    async fn data(&self, _peer: &Peer, tx: Transaction, body: Vec<u8>) -> Reply {
        self.0.mails.lock().unwrap().push((tx.from, tx.rcpts, body));
        Reply::ok("2.0.0 Queued")
    }
}

async fn fake_relay() -> (std::net::SocketAddr, Arc<Sink>, Shutdown) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let sink = Arc::new(Sink::default());
    let shutdown = Shutdown::new();
    let config = Arc::new(ServerConfig {
        hostname: "relay.test".into(),
        max_size: 30 << 20,
        max_connections: 10,
        idle_timeout: Duration::from_secs(10),
        data_timeout: Duration::from_secs(30),
        tls: None,
        max_errors: 10,
        data_slots: 4,
    });
    tokio::spawn(smtp::serve(
        listener,
        Arc::new(SinkHandler(Arc::clone(&sink))),
        config,
        shutdown.clone(),
    ));
    (addr, sink, shutdown)
}

fn out_config(addr: std::net::SocketAddr) -> OutConfig {
    OutConfig {
        host: addr.ip().to_string(),
        port: addr.port(),
        tls: OutTls::None,
        user: None,
        password: None,
        timeout: Duration::from_secs(10),
    }
}

// lettre's connection pool is blocking: on a one-thread runtime its drop would wait for the
// fake relay that shares the thread.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn lettre_hands_a_message_to_the_relay_with_the_envelope_and_every_byte_intact() {
    let (addr, sink, shutdown) = fake_relay().await;
    let outbound = SmtpOutbound::new(&out_config(addr)).unwrap();
    // Dot lines, 8-bit text and a long line must all arrive as they went in.
    let mut raw = b"From: a@b.example\r\nSubject: x\r\n\r\nline\r\n.\r\n..two dots\r\n".to_vec();
    raw.extend_from_slice("한국어 본문\r\n".as_bytes());
    raw.extend_from_slice(&[b'y'; 5000]);
    raw.extend_from_slice(b"\r\nlast\r\n");
    let mail = OutMail {
        from: "bounce+x@alias.test".into(),
        to: "real@example.org".into(),
        raw: raw.clone(),
    };
    outbound.send(mail).await.unwrap();
    let mails = sink.mails.lock().unwrap().clone();
    assert_eq!(mails.len(), 1);
    assert_eq!(mails[0].0, "bounce+x@alias.test");
    assert_eq!(mails[0].1, ["real@example.org"]);
    assert_eq!(mails[0].2, raw);
    // The null sender works too.
    outbound
        .send(OutMail {
            from: String::new(),
            to: "real@example.org".into(),
            raw: b"Subject: y\r\n\r\nz\r\n".to_vec(),
        })
        .await
        .unwrap();
    assert_eq!(sink.mails.lock().unwrap()[1].0, "");
    shutdown.trigger();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn relay_refusals_are_told_apart_and_say_nothing_about_the_address() {
    let (addr, sink, shutdown) = fake_relay().await;
    let outbound = SmtpOutbound::new(&out_config(addr)).unwrap();
    let mail = || OutMail {
        from: "bounce+x@alias.test".into(),
        to: "secret.person@example.org".into(),
        raw: b"Subject: x\r\n\r\ny\r\n".to_vec(),
    };
    *sink.refuse_rcpt.lock().unwrap() = Some(Reply::new(
        550,
        "5.1.1 <secret.person@example.org> no such user",
    ));
    let error = outbound.send(mail()).await.unwrap_err();
    assert!(matches!(error, SendError::Permanent(_)), "{error}");
    assert!(!error.to_string().contains("secret.person"), "{error}");
    *sink.refuse_rcpt.lock().unwrap() = Some(Reply::new(450, "4.2.0 try later"));
    let error = outbound.send(mail()).await.unwrap_err();
    assert!(matches!(error, SendError::Temporary(_)), "{error}");
    shutdown.trigger();

    // A relay that is not there is a temporary problem too.
    let closed = TcpListener::bind("127.0.0.1:0")
        .await
        .unwrap()
        .local_addr()
        .unwrap();
    let outbound = SmtpOutbound::new(&out_config(closed)).unwrap();
    assert!(matches!(
        outbound.send(mail()).await.unwrap_err(),
        SendError::Temporary(_)
    ));
}

// ---- STARTTLS ------------------------------------------------------------------------------

#[allow(deprecated)]
fn client_config(cert_der: Vec<u8>) -> Arc<rustls::ClientConfig> {
    let mut roots = rustls::RootCertStore::empty();
    roots
        .add(rustls::pki_types::CertificateDer::from(cert_der))
        .unwrap();
    Arc::new(
        rustls::ClientConfig::builder_with_provider(Arc::new(
            rustls::crypto::ring::default_provider(),
        ))
        .with_safe_default_protocol_versions()
        .unwrap()
        .with_root_certificates(roots)
        .with_no_client_auth(),
    )
}

async fn read_reply<S: tokio::io::AsyncBufRead + Unpin>(stream: &mut S) -> (u16, String) {
    let mut text = String::new();
    loop {
        let mut line = String::new();
        let read = tokio::time::timeout(Duration::from_secs(10), stream.read_line(&mut line))
            .await
            .expect("a reply in time")
            .unwrap();
        if read == 0 {
            return (0, text);
        }
        text.push_str(&line);
        if line.as_bytes().get(3) != Some(&b'-') {
            return (line[..3].parse().unwrap(), text);
        }
    }
}

fn certificate(dir: &std::path::Path) -> (String, String, Vec<u8>) {
    let key = rcgen::KeyPair::generate().unwrap();
    let params = rcgen::CertificateParams::new(vec![DOMAIN.to_owned()]).unwrap();
    let cert = params.self_signed(&key).unwrap();
    let (cert_path, key_path) = (dir.join("smtp.crt"), dir.join("smtp.key"));
    std::fs::write(&cert_path, cert.pem()).unwrap();
    std::fs::write(&key_path, key.serialize_pem()).unwrap();
    (
        cert_path.to_str().unwrap().to_owned(),
        key_path.to_str().unwrap().to_owned(),
        cert.der().to_vec(),
    )
}

#[tokio::test]
async fn starttls_upgrades_the_connection_and_mail_flows_inside_it() {
    let certs = tempfile::tempdir().unwrap();
    let (cert, key, der) = certificate(certs.path());
    let harness = Harness::start_with(&[
        ("SID_ALIAS_SMTP_TLS_CERT", &cert),
        ("SID_ALIAS_SMTP_TLS_KEY", &key),
    ])
    .await;
    harness.verify("acct_a", "real.person@example.org").await;
    let alias = harness.alias("acct_a", "").await["address"]
        .as_str()
        .unwrap()
        .to_owned();
    let before = harness.capture.sent().len();

    let stream = TcpStream::connect(harness.smtp).await.unwrap();
    let mut plain = BufReader::new(stream);
    assert_eq!(read_reply(&mut plain).await.0, 220);
    plain
        .get_mut()
        .write_all(b"EHLO client.example\r\n")
        .await
        .unwrap();
    let (code, ehlo) = read_reply(&mut plain).await;
    assert_eq!(code, 250);
    assert!(ehlo.contains("STARTTLS"), "{ehlo}");
    plain.get_mut().write_all(b"STARTTLS\r\n").await.unwrap();
    assert_eq!(read_reply(&mut plain).await.0, 220);

    let connector = tokio_rustls::TlsConnector::from(client_config(der));
    let name = rustls::pki_types::ServerName::try_from(DOMAIN.to_owned()).unwrap();
    let tls = connector.connect(name, plain.into_inner()).await.unwrap();
    let mut tls = BufReader::new(tls);
    // The session starts over: it must say EHLO again, and STARTTLS is no longer offered.
    tls.get_mut()
        .write_all(b"MAIL FROM:<ann@sender.example>\r\n")
        .await
        .unwrap();
    assert_eq!(read_reply(&mut tls).await.0, 503);
    tls.get_mut()
        .write_all(b"EHLO client.example\r\n")
        .await
        .unwrap();
    let (code, ehlo) = read_reply(&mut tls).await;
    assert_eq!(code, 250);
    assert!(!ehlo.contains("STARTTLS"), "{ehlo}");
    tls.get_mut().write_all(b"STARTTLS\r\n").await.unwrap();
    assert_eq!(read_reply(&mut tls).await.0, 502);
    tls.get_mut()
        .write_all(
            format!("MAIL FROM:<ann@sender.example>\r\nRCPT TO:<{alias}>\r\nDATA\r\n").as_bytes(),
        )
        .await
        .unwrap();
    assert_eq!(read_reply(&mut tls).await.0, 250);
    assert_eq!(read_reply(&mut tls).await.0, 250);
    assert_eq!(read_reply(&mut tls).await.0, 354);
    let body = message("ann@sender.example", &alias, "Over TLS", "Secret.");
    tls.get_mut()
        .write_all(format!("{body}.\r\n").as_bytes())
        .await
        .unwrap();
    assert_eq!(read_reply(&mut tls).await.0, 250);

    let sent = harness.capture.sent();
    assert_eq!(sent.len(), before + 1);
    let text = String::from_utf8_lossy(&sent[before].raw);
    assert!(text.contains("with ESMTPS id"), "{text}");
    harness.stop().await;
}

#[tokio::test]
async fn bytes_sent_before_the_starttls_answer_end_the_connection() {
    let certs = tempfile::tempdir().unwrap();
    let (cert, key, _) = certificate(certs.path());
    let harness = Harness::start_with(&[
        ("SID_ALIAS_SMTP_TLS_CERT", &cert),
        ("SID_ALIAS_SMTP_TLS_KEY", &key),
    ])
    .await;
    let stream = TcpStream::connect(harness.smtp).await.unwrap();
    let mut plain = BufReader::new(stream);
    assert_eq!(read_reply(&mut plain).await.0, 220);
    plain
        .get_mut()
        .write_all(b"EHLO client.example\r\n")
        .await
        .unwrap();
    read_reply(&mut plain).await;
    // The injection: a command that would run on the encrypted side of the connection.
    plain
        .get_mut()
        .write_all(b"STARTTLS\r\nMAIL FROM:<evil@evil.example>\r\n")
        .await
        .unwrap();
    let (code, text) = read_reply(&mut plain).await;
    assert_eq!((code, text.contains("5.5.0")), (554, true), "{text}");
    assert_eq!(
        read_reply(&mut plain).await.0,
        0,
        "the connection is closed"
    );
    harness.stop().await;
}

#[tokio::test]
async fn a_bad_certificate_file_stops_the_service_from_starting() {
    use base64::{Engine as _, engine::general_purpose::STANDARD};
    let dir = tempfile::tempdir().unwrap();
    let bad = dir.path().join("empty.pem");
    std::fs::write(&bad, "not a certificate").unwrap();
    let http = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let smtp = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let public_key = STANDARD.encode(sid_token::Signer::from_seed([5; 32]).public_key());
    let env = sid_svc::config::Env::from_pairs([
        ("SID_ALIAS_DOMAIN", DOMAIN),
        ("SID_ALIAS_PUBLIC_URL", "http://127.0.0.1:1"),
        ("SID_ALIAS_KEY", &STANDARD.encode([7u8; 32])),
        ("SID_TOKEN_PUBLIC_KEY", &public_key),
        ("SID_ALIAS_OUT_HOST", "unused.invalid"),
        ("SID_ALIAS_DATA_DIR", dir.path().to_str().unwrap()),
        ("SID_ALIAS_SMTP_TLS_CERT", bad.to_str().unwrap()),
        ("SID_ALIAS_SMTP_TLS_KEY", bad.to_str().unwrap()),
    ])
    .unwrap();
    let config = sid_alias::Config::from_env(&env).unwrap();
    let state =
        sid_alias::build_state(config, Arc::new(sid_alias::outbound::Capture::default())).unwrap();
    // It must say no, never silently run without the TLS it was told to offer.
    let result = sid_alias::serve(state, http, smtp, Shutdown::new()).await;
    assert!(result.is_err());
}
