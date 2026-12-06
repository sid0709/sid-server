//! The SMTP mailer against a tiny SMTP server written here: the verification mail really goes out in the format
//! mail servers expect.
#![cfg(feature = "smtp")]

use std::{
    io::{BufRead, BufReader, Write},
    net::TcpListener,
    thread,
};

use sid_server::mail::{Mailer, SmtpMailer, verification_mail};

/// Accepts one connection, speaks just enough SMTP, and returns what it was sent.
fn fake_smtp_server() -> (u16, thread::JoinHandle<Vec<String>>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let handle = thread::spawn(move || {
        let (stream, _) = listener.accept().unwrap();
        let mut writer = stream.try_clone().unwrap();
        let mut reader = BufReader::new(stream);
        let mut lines = Vec::new();
        let mut in_data = false;
        writer.write_all(b"220 fake.test ESMTP\r\n").unwrap();
        loop {
            let mut line = String::new();
            if reader.read_line(&mut line).unwrap() == 0 {
                break;
            }
            let line = line.trim_end().to_owned();
            if in_data {
                if line == "." {
                    in_data = false;
                    writer.write_all(b"250 queued\r\n").unwrap();
                } else {
                    lines.push(line);
                }
                continue;
            }
            let upper = line.to_uppercase();
            lines.push(line);
            if upper.starts_with("EHLO") {
                writer
                    .write_all(b"250-fake.test\r\n250 8BITMIME\r\n")
                    .unwrap();
            } else if upper.starts_with("DATA") {
                in_data = true;
                writer.write_all(b"354 go ahead\r\n").unwrap();
            } else if upper.starts_with("QUIT") {
                writer.write_all(b"221 bye\r\n").unwrap();
                break;
            } else {
                writer.write_all(b"250 ok\r\n").unwrap();
            }
        }
        lines
    });
    (port, handle)
}

#[test]
fn the_verification_mail_goes_out_over_smtp() {
    let (port, server) = fake_smtp_server();
    let mailer = SmtpMailer::new(
        &format!("smtp://127.0.0.1:{port}"),
        "Sid <no-reply@example.com>",
        "sid.example",
    )
    .unwrap();
    mailer
        .send(verification_mail(
            "kim@example.net",
            "https://sid.example/v1/verify?token=abc123",
        ))
        .unwrap();
    let seen = server.join().unwrap().join("\n");
    assert!(seen.contains("MAIL FROM:<no-reply@example.com>"), "{seen}");
    assert!(seen.contains("RCPT TO:<kim@example.net>"), "{seen}");
    assert!(
        seen.contains("Subject: Confirm your email address for Sid"),
        "{seen}"
    );
    // The body is quoted-printable (`=` is `=3D`); a mail client decodes it.
    assert!(
        seen.contains("https://sid.example/v1/verify?token=3Dabc123"),
        "{seen}"
    );
    assert!(
        seen.contains("EHLO sid.example"),
        "the machine's own host name must not be sent: {seen}"
    );
}

#[test]
fn a_bad_address_or_an_unreachable_server_is_an_error_not_a_panic() {
    assert!(SmtpMailer::new("not a url", "Sid <no-reply@example.com>", "sid.example").is_err());
    assert!(SmtpMailer::new("smtp://127.0.0.1:9", "not an address", "sid.example").is_err());
    let mailer = SmtpMailer::new(
        "smtp://127.0.0.1:9",
        "Sid <no-reply@example.com>",
        "sid.example",
    )
    .unwrap();
    assert!(
        mailer
            .send(verification_mail("kim@example.net", "x"))
            .is_err()
    );
    let (port, _server) = fake_smtp_server();
    let mailer = SmtpMailer::new(
        &format!("smtp://127.0.0.1:{port}"),
        "Sid <no-reply@example.com>",
        "sid.example",
    )
    .unwrap();
    assert!(
        mailer
            .send(verification_mail("not an address", "x"))
            .is_err()
    );
}
