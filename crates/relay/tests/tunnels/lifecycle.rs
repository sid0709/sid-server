use std::{
    time::Duration,
};

use crate::common::*;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use sid_relay::{metrics::{Reason}};
use tokio::{net::{TcpStream}};
use super::support::{connect_request, refusal};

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
