//! The program itself: it starts from its environment, answers its own health check and the SMTP
//! greeting, stops cleanly on SIGTERM, and a bad setting stops it with a message that does not
//! repeat secrets.

#![cfg(unix)]

use std::{
    io::{Read as _, Write as _},
    net::TcpStream,
    process::{Child, Command, Stdio},
    time::{Duration, Instant},
};

use base64::{Engine as _, engine::general_purpose::STANDARD};

fn free_port() -> u16 {
    std::net::TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port()
}

fn program(dir: &std::path::Path, http: u16, smtp: u16) -> Command {
    let public_key = STANDARD.encode(sid_token::Signer::from_seed([5; 32]).public_key());
    let mut command = Command::new(env!("CARGO_BIN_EXE_sid-alias"));
    command
        .env_clear()
        .env("SID_ALIAS_DOMAIN", "alias.test")
        .env("SID_ALIAS_PUBLIC_URL", format!("http://127.0.0.1:{http}"))
        .env("SID_ALIAS_KEY", STANDARD.encode([7u8; 32]))
        .env("SID_TOKEN_PUBLIC_KEY", public_key)
        .env("SID_ALIAS_OUT_HOST", "relay.invalid")
        .env("SID_ALIAS_DATA_DIR", dir)
        .env("SID_ALIAS_HTTP_BIND", format!("127.0.0.1:{http}"))
        .env("SID_ALIAS_SMTP_BIND", format!("127.0.0.1:{smtp}"))
        .stdout(Stdio::null())
        .stderr(Stdio::piped());
    command
}

fn wait_for_exit(child: &mut Child, within: Duration) -> Option<std::process::ExitStatus> {
    let started = Instant::now();
    while started.elapsed() < within {
        if let Some(status) = child.try_wait().unwrap() {
            return Some(status);
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    None
}

/// Starts the program on two free ports. A free port is found by binding one and letting it go,
/// so in a busy test run something else can take it first: the program then stops at once with
/// "cannot listen", and the start is tried again on other ports.
fn start(dir: &std::path::Path) -> (Child, u16, u16) {
    for _ in 0..8 {
        let (http, smtp) = (free_port(), free_port());
        let mut child = program(dir, http, smtp).spawn().unwrap();
        let Some(status) = wait_for_exit(&mut child, Duration::from_millis(600)) else {
            return (child, http, smtp);
        };
        let mut said = String::new();
        if let Some(mut stderr) = child.stderr.take() {
            let _ = stderr.read_to_string(&mut said);
        }
        assert!(
            said.contains("cannot listen") || http == smtp,
            "the program stopped by itself ({status:?}): {said}"
        );
    }
    panic!("the program could not listen on any free ports");
}

fn healthcheck(dir: &std::path::Path, http: u16) -> bool {
    program(dir, http, 0)
        .arg("--healthcheck")
        .status()
        .unwrap()
        .success()
}

fn greeting(smtp: u16) -> String {
    let mut stream = TcpStream::connect(("127.0.0.1", smtp)).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(5)))
        .unwrap();
    let mut line = [0u8; 128];
    let read = stream.read(&mut line).unwrap();
    let _ = stream.write_all(b"QUIT\r\n");
    String::from_utf8_lossy(&line[..read]).into_owned()
}

#[test]
fn it_starts_greets_answers_its_health_check_and_stops_on_sigterm() {
    let dir = tempfile::tempdir().unwrap();
    let (mut child, http, smtp) = start(dir.path());

    let started = Instant::now();
    while !healthcheck(dir.path(), http) {
        assert!(
            started.elapsed() < Duration::from_secs(20),
            "the program never came up"
        );
        assert!(
            child.try_wait().unwrap().is_none(),
            "the program stopped by itself"
        );
        std::thread::sleep(Duration::from_millis(100));
    }
    let hello = greeting(smtp);
    assert!(hello.starts_with("220 alias.test ESMTP"), "{hello}");
    assert!(dir.path().join("alias.db").exists());

    Command::new("kill")
        .args(["-TERM", &child.id().to_string()])
        .status()
        .unwrap();
    let status = wait_for_exit(&mut child, Duration::from_secs(15)).expect("it stops on SIGTERM");
    assert!(status.success(), "{status:?}");
    assert!(!healthcheck(dir.path(), http), "nothing answers any more");
}

#[test]
fn a_bad_or_missing_setting_stops_it_with_a_message_and_no_secret() {
    let dir = tempfile::tempdir().unwrap();
    let output = program(dir.path(), 0, 0)
        .env("SID_ALIAS_ADMIN_TOKEN", "too-short-secret")
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(2));
    let message = String::from_utf8_lossy(&output.stderr);
    assert!(message.contains("SID_ALIAS_ADMIN_TOKEN"), "{message}");
    assert!(!message.contains("too-short-secret"), "{message}");

    let missing = Command::new(env!("CARGO_BIN_EXE_sid-alias"))
        .env_clear()
        .output()
        .unwrap();
    assert_eq!(missing.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&missing.stderr).contains("SID_ALIAS_DOMAIN"));
}

#[test]
fn the_health_check_fails_when_nothing_listens() {
    let dir = tempfile::tempdir().unwrap();
    // Port 1: no unprivileged program listens there, so the connection is refused.
    assert!(!healthcheck(dir.path(), 1));
}

#[test]
fn a_data_directory_that_cannot_be_made_stops_it_with_a_message() {
    let dir = tempfile::tempdir().unwrap();
    let blocker = dir.path().join("a-file");
    std::fs::write(&blocker, b"not a directory").unwrap();
    // Port 0 lets the system pick free ports when the program binds, so no other test can take
    // them first. The blocker is a file, so the directory cannot be made whoever runs the test.
    let output = program(&blocker.join("data"), 0, 0).output().unwrap();
    assert_eq!(output.status.code(), Some(2));
    let said = String::from_utf8_lossy(&output.stderr);
    assert!(said.contains("cannot open the database"), "{said}");
}
