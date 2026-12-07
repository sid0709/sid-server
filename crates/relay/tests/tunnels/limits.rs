use std::{
    sync::{Arc},
    time::Duration,
};

use crate::common::*;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use sid_relay::{metrics::{Outcome, Reason}};
use super::support::{connect_request};

#[tokio::test]
async fn an_account_cannot_open_more_tunnels_than_allowed() {
    let signer = signer();
    let echo = echo_server().await;
    let mut config = lax_config(&signer, "concurrency", &[echo.port()]);
    config.max_conns_per_account = 2;
    let running = start(config).await;
    let authority = format!("127.0.0.1:{}", echo.port());
    let first = bearer(&relay_token(&signer, "acct_a"));
    let second = bearer(&relay_token(&signer, "acct_b"));

    let (head, a1) = connect_via(running.proxy(), &authority, Some(&first)).await;
    assert_eq!(status_of(&head), 200);
    let (head, _a2) = connect_via(running.proxy(), &authority, Some(&first)).await;
    assert_eq!(status_of(&head), 200);
    let answer = raw_exchange(
        running.proxy(),
        connect_request(&authority, &first).as_bytes(),
    )
    .await;
    let reply = split_reply(&answer);
    assert_eq!(reply.status, 429);
    assert_eq!(reply.body.trim(), "too_many_tunnels");
    assert!(header_of(&reply.head, "retry-after").is_some());
    // Another account has its own tunnels.
    let (head, _b1) = connect_via(running.proxy(), &authority, Some(&second)).await;
    assert_eq!(status_of(&head), 200);
    // Closing one gives the place back.
    drop(a1);
    let metrics = Arc::clone(&running.relay.metrics);
    let mut again = None;
    for _ in 0..60 {
        let (head, stream) = connect_via(running.proxy(), &authority, Some(&first)).await;
        if status_of(&head) == 200 {
            again = Some(stream);
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert!(again.is_some(), "the place was not given back");
    assert!(metrics.count(Outcome::Limit) >= 1);
    assert!(metrics.refusals(Reason::AccountLimit) >= 1);
    running.stop().await;
}

#[tokio::test]
async fn when_the_tunnels_are_all_taken_a_login_gets_a_503() {
    let signer = signer();
    let echo = echo_server().await;
    let mut config = lax_config(&signer, "full", &[echo.port()]);
    config.max_conns_total = 2;
    let running = start(config).await;
    let authority = format!("127.0.0.1:{}", echo.port());
    let auth = bearer(&relay_token(&signer, "acct_a"));
    let (_, _t1) = connect_via(running.proxy(), &authority, Some(&auth)).await;
    let (_, _t2) = connect_via(running.proxy(), &authority, Some(&auth)).await;
    let other = bearer(&relay_token(&signer, "acct_b"));
    let answer = raw_exchange(
        running.proxy(),
        connect_request(&authority, &other).as_bytes(),
    )
    .await;
    let reply = split_reply(&answer);
    assert_eq!((reply.status, reply.body.trim()), (503, "relay_busy"));
    assert!(header_of(&reply.head, "retry-after").is_some());
    assert_eq!(running.relay.metrics.refusals(Reason::Capacity), 1);
    running.stop().await;
}

#[tokio::test]
async fn a_tunnel_that_moves_nothing_is_closed_at_the_idle_time() {
    let signer = signer();
    let echo = echo_server().await;
    let mut config = lax_config(&signer, "idle", &[echo.port()]);
    config.idle_timeout = Duration::from_millis(300);
    let running = start(config).await;
    let auth = bearer(&relay_token(&signer, "acct_a"));
    let (head, mut tunnel) = connect_via(
        running.proxy(),
        &format!("127.0.0.1:{}", echo.port()),
        Some(&auth),
    )
    .await;
    assert_eq!(status_of(&head), 200);
    let mut buffer = [0u8; 1];
    let read = tokio::time::timeout(Duration::from_secs(3), tunnel.read(&mut buffer))
        .await
        .expect("the relay closes an idle tunnel");
    assert_eq!(read.unwrap(), 0);
    running.stop().await;
}

#[tokio::test]
async fn the_lifetime_caps_even_a_busy_tunnel() {
    let signer = signer();
    let echo = echo_server().await;
    let mut config = lax_config(&signer, "lifetime", &[echo.port()]);
    config.max_lifetime = Duration::from_millis(500);
    let running = start(config).await;
    let auth = bearer(&relay_token(&signer, "acct_a"));
    let (_, mut tunnel) = connect_via(
        running.proxy(),
        &format!("127.0.0.1:{}", echo.port()),
        Some(&auth),
    )
    .await;
    let started = std::time::Instant::now();
    let mut buffer = [0u8; 1];
    loop {
        if tunnel.write_all(b"x").await.is_err() {
            break;
        }
        match tokio::time::timeout(Duration::from_secs(3), tunnel.read(&mut buffer)).await {
            Ok(Ok(1)) => tokio::time::sleep(Duration::from_millis(50)).await,
            _ => break,
        }
        assert!(
            started.elapsed() < Duration::from_secs(5),
            "the tunnel outlived its lifetime"
        );
    }
    assert!(started.elapsed() >= Duration::from_millis(400));
    running.stop().await;
}

#[tokio::test]
async fn the_daily_allowance_ends_tunnels_and_refuses_new_ones() {
    let signer = signer();
    let echo = echo_server().await;
    let mut config = lax_config(&signer, "daily", &[echo.port()]);
    config.daily_bytes_per_account = 4000;
    let running = start(config).await;
    let authority = format!("127.0.0.1:{}", echo.port());
    let auth = bearer(&relay_token(&signer, "acct_d"));
    let (_, mut tunnel) = connect_via(running.proxy(), &authority, Some(&auth)).await;
    // 1500 up and 1500 back use 3000 of the 4000.
    tunnel.write_all(&[1u8; 1500]).await.unwrap();
    let mut buffer = [0u8; 1500];
    tunnel.read_exact(&mut buffer).await.unwrap();
    // The next 1500 would go over: the tunnel is ended instead.
    tunnel.write_all(&[1u8; 1500]).await.unwrap();
    let mut rest = Vec::new();
    tokio::time::timeout(Duration::from_secs(3), tunnel.read_to_end(&mut rest))
        .await
        .expect("the relay ends the tunnel")
        .ok();
    assert!(
        rest.len() < 1500,
        "the second chunk must not come back whole"
    );
    let answer = raw_exchange(
        running.proxy(),
        connect_request(&authority, &auth).as_bytes(),
    )
    .await;
    let reply = split_reply(&answer);
    assert_eq!(reply.status, 429);
    assert_eq!(reply.body.trim(), "daily_limit_reached");
    assert!(
        header_of(&reply.head, "retry-after")
            .unwrap()
            .parse::<u64>()
            .unwrap()
            > 3000
    );
    // Another account is not affected.
    let other = bearer(&relay_token(&signer, "acct_e"));
    let (head, _t) = connect_via(running.proxy(), &authority, Some(&other)).await;
    assert_eq!(status_of(&head), 200);
    running.stop().await;
}

#[tokio::test]
async fn the_bandwidth_of_an_account_is_shared_by_its_tunnels() {
    let signer = signer();
    let echo = echo_server().await;
    let mut config = lax_config(&signer, "bandwidth", &[echo.port()]);
    config.rate_bps_per_account = 30_000;
    let running = start(config).await;
    let authority = format!("127.0.0.1:{}", echo.port());
    let auth = bearer(&relay_token(&signer, "acct_a"));
    let (_, mut tunnel) = connect_via(running.proxy(), &authority, Some(&auth)).await;
    // 20 000 up and 20 000 back are 40 000 bytes against 30 000 per second: more than 300 ms.
    let started = std::time::Instant::now();
    tunnel.write_all(&vec![3u8; 20_000]).await.unwrap();
    let mut buffer = vec![0u8; 20_000];
    tunnel.read_exact(&mut buffer).await.unwrap();
    let took = started.elapsed();
    assert!(took >= Duration::from_millis(250), "{took:?}");
    assert!(took < Duration::from_secs(5), "{took:?}");
    running.stop().await;
}
