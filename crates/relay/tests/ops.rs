//! `/healthz`, `/metrics` and `/abuse` on the operator's listener.

mod common;

use common::*;

#[tokio::test]
async fn health_is_open_and_unknown_paths_are_not_found() {
    let signer = signer();
    let running = start(config(&signer, "health")).await;
    let reply = ops_request(running.ops(), "GET", "/healthz", &[], b"").await;
    assert_eq!((reply.status, reply.body.as_str()), (200, "ok\n"));
    let reply = ops_request(running.ops(), "GET", "/nothing", &[], b"").await;
    assert_eq!(reply.status, 404);
    // The proxy listener is not an HTTP server: a request for a page is turned away.
    let answer = raw_exchange(
        running.proxy(),
        b"GET /healthz HTTP/1.1\r\nHost: relay\r\n\r\n",
    )
    .await;
    assert_eq!(split_reply(&answer).status, 407);
    running.stop().await;
}

#[tokio::test]
async fn metrics_go_to_the_local_machine_or_to_the_holder_of_the_token() {
    let signer = signer();

    // No token: only the machine itself (and, behind a proxy, only what the proxy says is local).
    let mut config_local = config(&signer, "metrics-local");
    config_local.trust_proxy_hops = 1;
    let running = start(config_local).await;
    let reply = ops_request(running.ops(), "GET", "/metrics", &[], b"").await;
    assert_eq!(reply.status, 200);
    assert!(
        header_of(&reply.head, "content-type")
            .unwrap()
            .starts_with("text/plain")
    );
    for name in [
        "sid_relay_tunnels_active 0",
        "sid_relay_tunnels_total{result=\"ok\"} 0",
        "sid_relay_bytes_total{direction=\"up\"} 0",
        "sid_relay_refused_total{reason=\"port\"} 0",
        "sid_relay_abuse_reports_total 0",
        "sid_relay_build_info{version=",
    ] {
        assert!(
            reply.body.contains(name),
            "{name} is missing:\n{}",
            reply.body
        );
    }
    let reply = ops_request(
        running.ops(),
        "GET",
        "/metrics",
        &[("X-Forwarded-For", "203.0.113.9")],
        b"",
    )
    .await;
    assert_eq!(reply.status, 403);
    // The address a client puts first is never believed: the proxy's own entry is the last.
    let reply = ops_request(
        running.ops(),
        "GET",
        "/metrics",
        &[("X-Forwarded-For", "127.0.0.1, 203.0.113.9")],
        b"",
    )
    .await;
    assert_eq!(reply.status, 403);
    // A proxy in front of this port connects from the loopback too, so whatever it says about
    // the client, however it says it, means the client is not the operator.
    for headers in [
        vec![("X-Forwarded-For", "203.0.113.9, 127.0.0.1")],
        vec![("X-Forwarded-For", "127.0.0.1")],
        // HAProxy's way: the client's own line first, the proxy's entry as a second line.
        vec![
            ("X-Forwarded-For", "127.0.0.1"),
            ("X-Forwarded-For", "203.0.113.9"),
        ],
        vec![("Forwarded", "for=203.0.113.9")],
        vec![("Via", "1.1 proxy")],
        vec![("X-Real-IP", "203.0.113.9")],
    ] {
        let reply = ops_request(running.ops(), "GET", "/metrics", &headers, b"").await;
        assert_eq!(reply.status, 403, "{headers:?}");
    }
    running.stop().await;

    // With a token, the token decides, from anywhere.
    let mut config_token = config(&signer, "metrics-token");
    config_token.metrics_token = Some("scrape-token-0123456789".into());
    let running = start(config_token).await;
    for headers in [
        vec![],
        vec![("Authorization", "Bearer wrong")],
        vec![("Authorization", "Basic c2NyYXBlLXRva2Vu")],
        vec![("Authorization", "Bearer scrape-token-0123456780")],
    ] {
        let reply = ops_request(running.ops(), "GET", "/metrics", &headers, b"").await;
        assert_eq!(reply.status, 401, "{headers:?}");
    }
    let reply = ops_request(
        running.ops(),
        "GET",
        "/metrics",
        &[("Authorization", "Bearer scrape-token-0123456789")],
        b"",
    )
    .await;
    assert_eq!(reply.status, 200);
    running.stop().await;
}

#[tokio::test]
async fn an_abuse_report_becomes_one_line_in_the_log() {
    let signer = signer();
    let config = config(&signer, "abuse");
    let log = config.abuse_log.clone();
    let running = start(config).await;
    let report = br#"{"contact":"admin@victim.example","message":"Your relay hit my site.\nTwo lines, and a \"quote\".","when":"2026-12-06T12:00:00Z","destination":"victim.example"}"#;
    let reply = ops_request(
        running.ops(),
        "POST",
        "/abuse",
        &[("Content-Type", "application/json")],
        report,
    )
    .await;
    assert_eq!(reply.status, 202, "{}", reply.body);
    assert!(reply.body.contains("received"));
    // Only the message is required.
    let reply = ops_request(
        running.ops(),
        "POST",
        "/abuse",
        &[],
        br#"{"message":"spam from your address"}"#,
    )
    .await;
    assert_eq!(reply.status, 202);

    let text = std::fs::read_to_string(&log).unwrap();
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(lines.len(), 2, "{text:?}");
    let first: serde_json::Value = serde_json::from_str(lines[0]).unwrap();
    assert_eq!(first["contact"], "admin@victim.example");
    assert_eq!(first["destination"], "victim.example");
    assert_eq!(first["when"], "2026-12-06T12:00:00Z");
    assert_eq!(
        first["message"],
        "Your relay hit my site.\nTwo lines, and a \"quote\"."
    );
    assert!(first["received"].as_u64().unwrap() > 1_700_000_000);
    // Nothing in the line says who sent it.
    assert!(!lines[0].contains("127.0.0.1"));
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(
            std::fs::metadata(&log).unwrap().permissions().mode() & 0o777,
            0o600
        );
    }
    assert_eq!(
        running
            .relay
            .metrics
            .render()
            .matches("sid_relay_abuse_reports_total 2")
            .count(),
        1
    );
    running.stop().await;
}

#[tokio::test]
async fn bad_reports_are_refused_and_not_written() {
    let signer = signer();
    let config = config(&signer, "abuse-bad");
    let log = config.abuse_log.clone();
    let running = start(config).await;
    let long = |length: usize| "x".repeat(length);
    for body in [
        "not json".to_owned(),
        r#"{"contact":"a@b.example"}"#.to_owned(),
        r#"{"message":"   "}"#.to_owned(),
        format!(r#"{{"message":"{}"}}"#, long(4001)),
        // (Five requests: the sixth from one address in an hour would be refused for its rate.)
        format!(r#"{{"message":"m","destination":"{}"}}"#, long(256)),
    ] {
        let reply = ops_request(running.ops(), "POST", "/abuse", &[], body.as_bytes()).await;
        assert_eq!(reply.status, 400, "{}", &body[..body.len().min(60)]);
        assert!(reply.body.contains("\"error\""));
    }
    // Too big a body is refused before it is read.
    let big = format!(r#"{{"message":"{}"}}"#, long(9000));
    let reply = ops_request(running.ops(), "POST", "/abuse", &[], big.as_bytes()).await;
    assert_eq!(reply.status, 413);
    assert!(!log.exists(), "something was written");
    // A GET is not how reports are made.
    let reply = ops_request(running.ops(), "GET", "/abuse", &[], b"").await;
    assert_eq!(reply.status, 405);
    running.stop().await;
}

#[tokio::test]
async fn reports_are_limited_per_address_and_the_limit_does_not_keep_the_address() {
    let signer = signer();
    let mut config = config(&signer, "abuse-rate");
    config.trust_proxy_hops = 1;
    let running = start(config).await;
    let post = |forwarded: &'static str| {
        let ops = running.ops();
        async move {
            ops_request(
                ops,
                "POST",
                "/abuse",
                &[("X-Forwarded-For", forwarded)],
                br#"{"message":"hello"}"#,
            )
            .await
        }
    };
    for _ in 0..5 {
        assert_eq!(post("198.51.100.1").await.status, 202);
    }
    let limited = post("198.51.100.1").await;
    assert_eq!(limited.status, 429);
    assert!(
        header_of(&limited.head, "retry-after")
            .unwrap()
            .parse::<u64>()
            .unwrap()
            > 0
    );
    // Another address has its own allowance.
    assert_eq!(post("198.51.100.2").await.status, 202);
    running.stop().await;
}

#[tokio::test]
async fn the_healthcheck_command_asks_the_operator_listener() {
    let signer = signer();
    let running = start(config(&signer, "healthcheck")).await;
    let ops = running.ops();
    let healthy = tokio::task::spawn_blocking(move || sid_relay::healthcheck(ops))
        .await
        .unwrap();
    assert!(healthy);
    // Something that is not the relay on that port is not healthy.
    let proxy = running.proxy();
    let wrong = tokio::task::spawn_blocking(move || sid_relay::healthcheck(proxy))
        .await
        .unwrap();
    assert!(!wrong);
    running.stop().await;
    let gone = tokio::task::spawn_blocking(move || sid_relay::healthcheck(ops))
        .await
        .unwrap();
    assert!(!gone);
}

#[tokio::test]
async fn the_abuse_limit_counts_every_forwarded_for_line_so_a_forged_first_one_changes_nothing() {
    let signer = signer();
    let mut config = config(&signer, "abuse-lines");
    config.trust_proxy_hops = 1;
    let running = start(config).await;
    let mut accepted = 0;
    for n in 0..12 {
        // The client's own line differs every time; the proxy's, added as a second line, is
        // the one real address.
        let forged = format!("10.9.8.{n}");
        let reply = ops_request(
            running.ops(),
            "POST",
            "/abuse",
            &[
                ("X-Forwarded-For", &forged),
                ("X-Forwarded-For", "203.0.113.9"),
            ],
            br#"{"message":"spam"}"#,
        )
        .await;
        if reply.status == 202 {
            accepted += 1;
        } else {
            assert_eq!(reply.status, 429);
        }
    }
    assert_eq!(accepted, 5, "the limit is five per address and hour");
    // The same, with the proxy's entry on the client's line.
    let reply = ops_request(
        running.ops(),
        "POST",
        "/abuse",
        &[("X-Forwarded-For", "10.1.1.1, 203.0.113.9")],
        br#"{"message":"spam"}"#,
    )
    .await;
    assert_eq!(reply.status, 429);
    running.stop().await;
}
