//! The relay's logs must never name a destination, an address or an account. This runs the relay
//! through every kind of request with all log levels on and looks for what must not be there.

mod common;

use std::sync::{Arc, Mutex};

use common::*;
use tokio::io::{AsyncReadExt, AsyncWriteExt};

#[derive(Clone, Default)]
struct Capture(Arc<Mutex<Vec<u8>>>);

impl std::io::Write for Capture {
    fn write(&mut self, buffer: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(buffer);
        Ok(buffer.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

// One thread, so that the log capture (which is per thread) sees every task.
#[tokio::test(flavor = "current_thread")]
async fn nothing_that_identifies_a_destination_or_an_account_is_logged() {
    let capture = Capture::default();
    let writer = capture.clone();
    let subscriber = tracing_subscriber::fmt()
        .with_max_level(tracing::Level::TRACE)
        .with_ansi(false)
        .without_time()
        .with_writer(move || writer.clone())
        .finish();
    let _guard = tracing::subscriber::set_default(subscriber);

    let signer = signer();
    let echo = echo_server().await;
    let origin = http_origin().await;
    let dir = temp_dir("logs");
    let list = dir.join("deny.txt");
    std::fs::write(&list, "forbidden-site.example\n").unwrap();
    let mut config = lax_config(&signer, "logs", &[echo.port(), origin.addr.port(), 443]);
    config.denylist = Some(list);
    let running = start(config).await;

    let sub = "acct_logtest_7f3a";
    let token = relay_token(&signer, sub);
    let auth = bearer(&token);
    // A tunnel with traffic, a plain request, a denied destination, a bad name, a wrong token,
    // a refused port, a bad abuse report and a good one.
    let (_, mut tunnel) = connect_via(
        running.proxy(),
        &format!("127.0.0.1:{}", echo.port()),
        Some(&auth),
    )
    .await;
    tunnel
        .write_all(b"payload-that-must-not-be-logged")
        .await
        .unwrap();
    let mut buffer = [0u8; 31];
    tunnel.read_exact(&mut buffer).await.unwrap();
    drop(tunnel);
    let request = format!(
        "GET http://127.0.0.1:{}/very/secret/path HTTP/1.1\r\nProxy-Authorization: {auth}\r\n\r\n",
        origin.addr.port()
    );
    raw_exchange(running.proxy(), request.as_bytes()).await;
    for authority in [
        "forbidden-site.example:443",
        "bad_name.example:443",
        "127.0.0.1:22",
    ] {
        let (_, _s) = connect_via(running.proxy(), authority, Some(&auth)).await;
    }
    let (_, _s) = connect_via(
        running.proxy(),
        "wrong-token.example:443",
        Some("Bearer not.a.token"),
    )
    .await;
    ops_request(
        running.ops(),
        "POST",
        "/abuse",
        &[],
        br#"{"message":"report-text-must-not-be-logged","contact":"reporter@example.org"}"#,
    )
    .await;
    ops_request(running.ops(), "POST", "/abuse", &[], b"garbage").await;
    running.stop().await;

    let logs = String::from_utf8(capture.0.lock().unwrap().clone()).unwrap();
    assert!(
        logs.contains("listening"),
        "the capture did not work:\n{logs}"
    );
    let forbidden = [
        token.as_str(),
        sub,
        "forbidden-site",
        "bad_name",
        "wrong-token",
        "payload-that-must-not",
        "very/secret/path",
        "report-text",
        "reporter@example.org",
        "127.0.0.1",
        "localhost",
        &echo.port().to_string(),
        &origin.addr.port().to_string(),
        "Bearer",
    ];
    for needle in forbidden {
        assert!(
            !logs.contains(needle),
            "the logs contain {needle:?}:\n{logs}"
        );
    }
}
