use super::command::{Command, parse_command};
use super::conn::{Conn, Stop};
use super::data::{Data, read_data};

use super::*;
use tokio::io::duplex;

fn config(max_size: u64) -> ServerConfig {
    ServerConfig {
        hostname: "mx.test".into(),
        max_size,
        max_connections: 10,
        idle_timeout: Duration::from_secs(2),
        data_timeout: Duration::from_secs(5),
        tls: None,
        max_errors: 5,
        data_slots: 4,
    }
}

async fn read_body(input: &[u8], max: u64) -> (Result<Data, Stop>, Vec<u8>) {
    let (mut client, server) = duplex(1 << 16);
    client.write_all(input).await.unwrap();
    client.write_all(b"NEXT\r\n").await.unwrap();
    drop(client);
    let mut conn = Conn::new(Box::new(server));
    let result = read_data(&mut conn, &config(max)).await;
    let rest = conn.buf[conn.start..].to_vec();
    (result, rest)
}

fn complete(result: Result<Data, Stop>) -> Vec<u8> {
    match result {
        Ok(Data::Complete(body)) => body,
        Ok(Data::TooBig) => panic!("too big"),
        Err(stop) => panic!("{stop:?}"),
    }
}

#[tokio::test]
async fn data_ends_at_crlf_dot_crlf_and_dots_are_unstuffed() {
    let (result, rest) =
        read_body(b"Subject: x\r\n\r\nline\r\n..dot\r\n...two\r\n.\r\n", 1000).await;
    assert_eq!(
        complete(result),
        b"Subject: x\r\n\r\nline\r\n.dot\r\n..two\r\n"
    );
    assert_eq!(rest, b"NEXT\r\n");
    // An empty message.
    let (result, _) = read_body(b".\r\n", 1000).await;
    assert_eq!(complete(result), b"");
}

#[tokio::test]
async fn the_smuggling_shapes_do_not_end_the_data() {
    // LF-dot-LF, CR-dot-CR and a dot inside a line are data, not the end.
    let (result, rest) = read_body(b"a\n.\nb\r.\rc\r\nx.\r\n.\r\n", 1000).await;
    assert_eq!(complete(result), b"a\n.\nb\r.\rc\r\nx.\r\n");
    assert_eq!(rest, b"NEXT\r\n");
}

#[tokio::test]
async fn a_dot_alone_split_across_reads_still_ends_it() {
    let (mut client, server) = duplex(1 << 16);
    let mut conn = Conn::new(Box::new(server));
    let writer = tokio::spawn(async move {
        for piece in [&b"hello\r"[..], b"\n", b".", b"\r", b"\n"] {
            client.write_all(piece).await.unwrap();
            client.flush().await.unwrap();
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        client
    });
    let result = read_data(&mut conn, &config(1000)).await;
    assert_eq!(complete(result), b"hello\r\n");
    let _client = writer.await.unwrap();
}

#[tokio::test]
async fn too_big_messages_are_read_to_the_end_and_flagged() {
    let mut input = vec![b'x'; 5000];
    input.extend_from_slice(b"\r\n.\r\n");
    let (result, rest) = read_body(&input, 1000).await;
    assert!(matches!(result, Ok(Data::TooBig)));
    assert_eq!(rest, b"NEXT\r\n");
}

#[tokio::test]
async fn a_client_that_never_stops_is_cut_off() {
    let (mut client, server) = duplex(1 << 20);
    let mut conn = Conn::new(Box::new(server));
    let writer = tokio::spawn(async move {
        let block = vec![b'y'; 64 * 1024];
        while client.write_all(&block).await.is_ok() {}
    });
    let result = read_data(&mut conn, &config(1000)).await;
    assert!(matches!(result, Err(Stop::TooLong)));
    drop(conn);
    writer.await.unwrap();
}

#[tokio::test]
async fn command_lines_are_read_with_or_without_cr_and_have_a_limit() {
    let (mut client, server) = duplex(1 << 16);
    client.write_all(b"EHLO a\r\nNOOP\nQUIT\r\n").await.unwrap();
    client.write_all(&vec![b'x'; 5000]).await.unwrap();
    let mut conn = Conn::new(Box::new(server));
    let wait = Duration::from_secs(1);
    assert_eq!(conn.read_line(wait, 4096).await.unwrap(), "EHLO a");
    assert_eq!(conn.read_line(wait, 4096).await.unwrap(), "NOOP");
    assert_eq!(conn.read_line(wait, 4096).await.unwrap(), "QUIT");
    assert_eq!(conn.read_line(wait, 4096).await, Err(Stop::TooLong));
}

#[tokio::test]
async fn a_command_line_dribbled_out_slowly_is_cut_off_in_total() {
    let (mut client, server) = duplex(1 << 16);
    let mut conn = Conn::new(Box::new(server));
    // A byte every 100 ms never idles for 500 ms, but the line as a whole may not take that long.
    let writer = tokio::spawn(async move {
        for _ in 0..40 {
            if client.write_all(b"E").await.is_err() {
                break;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        client
    });
    let started = std::time::Instant::now();
    let result = conn.read_line(Duration::from_millis(500), 4096).await;
    assert_eq!(result, Err(Stop::Timeout));
    assert!(started.elapsed() < Duration::from_millis(1500));
    writer.abort();
}

#[test]
fn commands_are_recognised_in_any_case() {
    assert_eq!(
        parse_command("ehlo client.example"),
        Command::Ehlo("client.example")
    );
    assert_eq!(
        parse_command("MAIL FROM:<a@b.co>"),
        Command::Mail("FROM:<a@b.co>")
    );
    assert_eq!(
        parse_command("Rcpt   TO:<a@b.co>"),
        Command::Rcpt("TO:<a@b.co>")
    );
    assert_eq!(parse_command("quit"), Command::Quit);
    assert_eq!(parse_command("STARTTLS"), Command::StartTls);
    assert_eq!(parse_command("FOO bar"), Command::Unknown);
    assert_eq!(parse_command(""), Command::Unknown);
}
