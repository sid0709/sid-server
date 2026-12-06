//! The relay against curl: a client written by someone else, speaking HTTP proxy the way
//! browsers and tools do. The tests are skipped (with a note) where curl is not installed.

mod common;

use common::*;

fn has_curl() -> bool {
    std::process::Command::new("curl")
        .arg("--version")
        .output()
        .is_ok()
}

struct Curl {
    code: i32,
    out: String,
    err: String,
}

async fn curl(args: Vec<String>) -> Curl {
    tokio::task::spawn_blocking(move || {
        let output = std::process::Command::new("curl")
            .args(["-sS", "--max-time", "15"])
            .args(args)
            .env_remove("http_proxy")
            .env_remove("https_proxy")
            .env_remove("all_proxy")
            .env_remove("HTTP_PROXY")
            .env_remove("HTTPS_PROXY")
            .env_remove("ALL_PROXY")
            .output()
            .expect("curl runs");
        Curl {
            code: output.status.code().unwrap_or(-1),
            out: String::from_utf8_lossy(&output.stdout).into_owned(),
            err: String::from_utf8_lossy(&output.stderr).into_owned(),
        }
    })
    .await
    .unwrap()
}

fn strings(args: &[&str]) -> Vec<String> {
    args.iter().map(|arg| (*arg).to_owned()).collect()
}

#[tokio::test]
async fn curl_through_the_relay_in_every_mode() {
    if !has_curl() {
        eprintln!("curl is not installed: skipped");
        return;
    }
    let signer = signer();
    let origin = http_origin().await;
    let port = origin.addr.port();
    let running = start(lax_config(&signer, "curl", &[port])).await;
    let proxy = format!("http://127.0.0.1:{}", running.proxy().port());
    let url = format!("http://127.0.0.1:{port}/from/curl?x=1");
    let user = format!("sid:{}", relay_token(&signer, "acct_curl"));

    // A plain request, logging in with Basic from the first request.
    let result = curl(strings(&["--proxy", &proxy, "--proxy-user", &user, &url])).await;
    assert_eq!(
        (result.code, result.out.as_str()),
        (0, "origin got 0 bytes"),
        "{}",
        result.err
    );
    {
        let seen = origin.seen.lock().unwrap();
        let request = seen.last().unwrap();
        assert!(
            request.starts_with("GET /from/curl?x=1 HTTP/1.1\r\n"),
            "{request}"
        );
        assert!(request.contains(&format!("Host: 127.0.0.1:{port}\r\n")));
        assert!(request.contains("User-Agent: curl/"));
        assert!(!request.to_ascii_lowercase().contains("proxy-"));
        assert!(request.ends_with("Connection: close\r\n\r\n"));
    }

    // The same, the way a browser starts: without credentials, then the 407 offers Bearer and
    // Basic, and the client picks the one it can do.
    let result = curl(strings(&[
        "--proxy",
        &proxy,
        "--proxy-anyauth",
        "--proxy-user",
        &user,
        &url,
    ]))
    .await;
    assert_eq!(
        (result.code, result.out.as_str()),
        (0, "origin got 0 bytes"),
        "{}",
        result.err
    );

    // A POST with a body.
    let result = curl(strings(&[
        "--proxy",
        &proxy,
        "--proxy-user",
        &user,
        "-d",
        "hello=world&more=data",
        &url,
    ]))
    .await;
    assert_eq!(
        (result.code, result.out.as_str()),
        (0, "origin got 21 bytes"),
        "{}",
        result.err
    );

    // A tunnel (CONNECT) to the same server, with plain HTTP inside it.
    let result = curl(strings(&[
        "--proxy",
        &proxy,
        "--proxytunnel",
        "--proxy-user",
        &user,
        &url,
    ]))
    .await;
    assert_eq!(
        (result.code, result.out.as_str()),
        (0, "origin got 0 bytes"),
        "{}",
        result.err
    );

    // No credentials: the 407 shows, for a plain request and for a tunnel.
    let result = curl(strings(&["-i", "--proxy", &proxy, &url])).await;
    assert!(
        result
            .out
            .starts_with("HTTP/1.1 407 Proxy Authentication Required"),
        "{}",
        result.out
    );
    assert!(
        result
            .out
            .contains("Proxy-Authenticate: Bearer realm=\"sid-relay\"")
    );
    assert!(
        result
            .out
            .contains("Proxy-Authenticate: Basic realm=\"sid-relay\"")
    );
    let result = curl(strings(&["--proxy", &proxy, "--proxytunnel", &url])).await;
    assert_ne!(result.code, 0);
    assert!(result.err.contains("407"), "{}", result.err);

    // A wrong token is the same 407.
    let result = curl(strings(&[
        "--proxy",
        &proxy,
        "--proxytunnel",
        "--proxy-user",
        "sid:not-a-token",
        &url,
    ]))
    .await;
    assert_ne!(result.code, 0);
    assert!(result.err.contains("407"), "{}", result.err);

    // A private destination is refused, as the real protections would.
    let strict = start(config(&signer, "curl-strict")).await;
    let strict_proxy = format!("http://127.0.0.1:{}", strict.proxy().port());
    let result = curl(strings(&[
        "-i",
        "--proxy",
        &strict_proxy,
        "--proxy-user",
        &user,
        "http://169.254.169.254/latest/meta-data/",
    ]))
    .await;
    assert!(
        result.out.starts_with("HTTP/1.1 403 Forbidden"),
        "{}",
        result.out
    );
    assert!(result.out.contains("address_not_allowed"));
    strict.stop().await;
    running.stop().await;
}

#[tokio::test]
async fn curl_through_the_tls_listener() {
    if !has_curl() {
        eprintln!("curl is not installed: skipped");
        return;
    }
    let signer = signer();
    let origin = http_origin().await;
    let port = origin.addr.port();
    let dir = temp_dir("curl-tls");
    let certified = rcgen::generate_simple_self_signed(vec!["localhost".to_owned()]).unwrap();
    std::fs::write(dir.join("cert.pem"), certified.cert.pem()).unwrap();
    std::fs::write(dir.join("key.pem"), certified.signing_key.serialize_pem()).unwrap();
    let mut config = lax_config(&signer, "curl-tls", &[port]);
    config.tls_bind = Some("127.0.0.1:0".parse().unwrap());
    config.tls_cert = Some(dir.join("cert.pem"));
    config.tls_key = Some(dir.join("key.pem"));
    let running = start(config).await;
    let proxy = format!(
        "https://localhost:{}",
        running.relay.tls_addr.unwrap().port()
    );
    let url = format!("http://127.0.0.1:{port}/via/tls");
    let user = format!("sid:{}", relay_token(&signer, "acct_curl"));
    let cacert = dir.join("cert.pem").to_string_lossy().into_owned();

    let result = curl(strings(&[
        "--proxy",
        &proxy,
        "--proxy-cacert",
        &cacert,
        "--proxytunnel",
        "--proxy-user",
        &user,
        &url,
    ]))
    .await;
    if result.err.contains("not supported") || result.err.contains("unsupported") {
        // A curl whose TLS library cannot take a CA file for the proxy cannot run this check.
        eprintln!(
            "this curl cannot check a proxy certificate against a file: skipped ({})",
            result.err.trim()
        );
    } else {
        assert_eq!(
            (result.code, result.out.as_str()),
            (0, "origin got 0 bytes"),
            "{}",
            result.err
        );
        // Not trusting the certificate must fail before any login is sent.
        let result = curl(strings(&[
            "--proxy",
            &proxy,
            "--proxytunnel",
            "--proxy-user",
            &user,
            &url,
        ]))
        .await;
        assert_ne!(result.code, 0);
        assert_eq!(
            origin.seen.lock().unwrap().len(),
            1,
            "a request got through an untrusted proxy"
        );
    }
    running.stop().await;
}
