//! The program itself: it starts from its environment, answers its own health check, stops
//! cleanly on SIGTERM, and a bad setting stops it with a message that does not repeat secrets.

#![cfg(unix)]

use std::{
    io::Read as _,
    process::{Child, Command, Stdio},
    time::{Duration, Instant},
};

const KEY: &str = "sidmac-0123456789abcdef";

fn free_port() -> u16 {
    std::net::TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port()
}

fn program(dir: &std::path::Path, port: u16) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_sid-crash"));
    command
        .env_clear()
        .env("SID_CRASH_BIND", format!("127.0.0.1:{port}"))
        .env("SID_CRASH_DATA_DIR", dir)
        .env("SID_CRASH_INGEST_KEYS", format!("macos:{KEY}"))
        .env(
            "SID_CRASH_ADMIN_TOKEN",
            "a-long-enough-admin-token-for-tests",
        )
        .stdout(Stdio::null())
        .stderr(Stdio::piped());
    command
}

/// Starts the program on a free port and returns it with the port.
///
/// A free port is found by binding one and letting it go, so in a busy test run (other tests of
/// this file, other crates' tests) something else can take it before the program binds it: the
/// program then stops at once with "cannot listen", and the start is tried again on another port.
/// Any other early stop is a real failure and is reported with what the program said.
fn start(dir: &std::path::Path) -> (Child, u16) {
    for _ in 0..8 {
        let port = free_port();
        let mut child = program(dir, port).spawn().unwrap();
        let Some(status) = wait_for_exit(&mut child, Duration::from_millis(500)) else {
            return (child, port);
        };
        let mut said = String::new();
        if let Some(mut stderr) = child.stderr.take() {
            let _ = stderr.read_to_string(&mut said);
        }
        assert!(
            said.contains("cannot listen"),
            "the program stopped by itself ({status:?}): {said}"
        );
    }
    panic!("the program could not listen on any of 8 free ports");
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

fn healthcheck(dir: &std::path::Path, port: u16) -> bool {
    program(dir, port)
        .arg("--healthcheck")
        .status()
        .unwrap()
        .success()
}

#[test]
fn it_starts_answers_its_health_check_and_stops_on_sigterm() {
    let dir = tempfile::tempdir().unwrap();
    let (mut child, port) = start(dir.path());

    let started = Instant::now();
    while !healthcheck(dir.path(), port) {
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

    Command::new("kill")
        .args(["-TERM", &child.id().to_string()])
        .status()
        .unwrap();
    let status = wait_for_exit(&mut child, Duration::from_secs(10)).expect("it stops on SIGTERM");
    assert!(status.success(), "{status:?}");
    // Nothing answers any more.
    assert!(!healthcheck(dir.path(), port));
}

#[test]
fn a_bad_setting_stops_it_with_a_message_and_no_secret() {
    let dir = tempfile::tempdir().unwrap();
    let output = program(dir.path(), free_port())
        .env("SID_CRASH_ADMIN_TOKEN", "too-short-secret")
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(2));
    let message = String::from_utf8_lossy(&output.stderr);
    assert!(message.contains("SID_CRASH_ADMIN_TOKEN"), "{message}");
    assert!(!message.contains("too-short-secret"), "{message}");

    let missing = Command::new(env!("CARGO_BIN_EXE_sid-crash"))
        .env_clear()
        .output()
        .unwrap();
    assert_eq!(missing.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&missing.stderr).contains("SID_CRASH_INGEST_KEYS"));
}

#[test]
fn the_health_check_fails_when_nothing_listens() {
    let dir = tempfile::tempdir().unwrap();
    // Port 1: no unprivileged program listens there, so the connection is refused. (A port
    // that was free a moment ago could be the one a test running beside this one has just taken.)
    assert!(!healthcheck(dir.path(), 1));
}

#[test]
fn a_data_directory_that_cannot_be_made_stops_it_with_a_message() {
    let dir = tempfile::tempdir().unwrap();
    let blocker = dir.path().join("a-file");
    std::fs::write(&blocker, b"not a directory").unwrap();
    // Port 0 lets the system pick a free port when the program binds it, so no other test can
    // take it first and turn this failure into a "cannot listen" one. The blocker is a file, so
    // the directory cannot be made whoever runs the test (root included) and on any machine.
    let output = program(&blocker.join("data"), 0).output().unwrap();
    assert_eq!(output.status.code(), Some(2));
    let said = String::from_utf8_lossy(&output.stderr);
    assert!(said.contains("data directory"), "{said}");
}
