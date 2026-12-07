use super::*;
use base64::{Engine as _, engine::general_purpose::STANDARD};

fn env(extra: &[(&str, &str)]) -> Env {
    let key = sid_token::Signer::from_seed([1; 32]).public_key();
    let mut pairs = vec![("SID_TOKEN_PUBLIC_KEY".to_owned(), STANDARD.encode(key))];
    pairs.extend(
        extra
            .iter()
            .map(|(k, v)| ((*k).to_owned(), (*v).to_owned())),
    );
    Env::from_pairs(pairs).unwrap()
}

#[test]
fn defaults_match_the_documentation() {
    let config = Config::from_env(&env(&[])).unwrap();
    assert_eq!(config.bind, "127.0.0.1:3128".parse().unwrap());
    assert_eq!(config.http_bind, "127.0.0.1:8083".parse().unwrap());
    assert!(config.tls_bind.is_none());
    assert_eq!(config.allowed_ports, [80, 443]);
    assert_eq!(config.max_conns_per_account, 64);
    assert_eq!(config.max_conns_total, 20_000);
    assert_eq!(config.rate_bps_per_account, 8 << 20);
    assert_eq!(config.daily_bytes_per_account, 20 << 30);
    assert_eq!(config.connect_timeout, Duration::from_secs(10));
    assert_eq!(config.header_timeout, Duration::from_secs(5));
    assert_eq!(config.max_preauth, 2000);
    assert_eq!(config.max_preauth_per_address, 32);
    assert_eq!(config.idle_timeout, Duration::from_secs(300));
    assert_eq!(config.max_lifetime, Duration::from_secs(7200));
    assert_eq!(config.drain, Duration::from_secs(30));
    assert!(!config.allow_private_destinations);
    assert!(config.upstream.is_none());
}

#[test]
fn settings_are_read() {
    let config = Config::from_env(&env(&[
        ("SID_RELAY_BIND", "0.0.0.0:3129"),
        ("SID_RELAY_TLS_BIND", "0.0.0.0:8443"),
        ("SID_RELAY_TLS_CERT", "/certs/a.crt"),
        ("SID_RELAY_TLS_KEY", "/certs/a.key"),
        ("SID_RELAY_ALLOWED_PORTS", "80, 443,8080"),
        ("SID_RELAY_MAX_CONNS_PER_ACCOUNT", "5"),
        ("SID_RELAY_RATE_BPS_PER_ACCOUNT", "1MiB"),
        ("SID_RELAY_DAILY_BYTES_PER_ACCOUNT", "0"),
        ("SID_RELAY_IDLE_TIMEOUT", "90s"),
        (
            "SID_RELAY_PEER_SECRETS",
            "aaaaaaaaaaaaaaaaaaaaaaaaaaaa,bbbbbbbbbbbbbbbbbbbbbbbbbbbb",
        ),
        ("SID_RELAY_UPSTREAM", "https://egress.example:8443"),
        ("SID_RELAY_UPSTREAM_TOKEN", "tok"),
        ("SID_RELAY_TRUST_PROXY_HOPS", "1"),
        ("SID_RELAY_DENYLIST", "/etc/deny.txt"),
    ]))
    .unwrap();
    assert_eq!(config.bind.port(), 3129);
    assert_eq!(config.tls_bind.unwrap().port(), 8443);
    assert_eq!(config.allowed_ports, [80, 443, 8080]);
    assert_eq!(config.max_conns_per_account, 5);
    assert_eq!(config.rate_bps_per_account, 1 << 20);
    assert_eq!(config.daily_bytes_per_account, 0);
    assert_eq!(config.idle_timeout, Duration::from_secs(90));
    assert_eq!(config.peer_secrets.len(), 2);
    assert_eq!(config.trust_proxy_hops, 1);
    assert_eq!(
        config.upstream,
        Some(UpstreamConfig {
            tls: true,
            host: "egress.example".into(),
            port: 8443,
            token: Some("tok".into())
        })
    );
    assert_eq!(config.denylist, Some(PathBuf::from("/etc/deny.txt")));
}

#[test]
fn bad_settings_are_refused_by_name() {
    for (name, value) in [
        ("SID_RELAY_BIND", "nonsense"),
        ("SID_RELAY_ALLOWED_PORTS", "80,25"),
        ("SID_RELAY_ALLOWED_PORTS", "587"),
        ("SID_RELAY_ALLOWED_PORTS", "80,http"),
        ("SID_RELAY_ALLOWED_PORTS", "0"),
        ("SID_RELAY_MAX_CONNS_PER_ACCOUNT", "0"),
        ("SID_RELAY_MAX_CONNS_TOTAL", "many"),
        ("SID_RELAY_IDLE_TIMEOUT", "soon"),
        ("SID_RELAY_PEER_SECRETS", "tooshort"),
        ("SID_RELAY_UPSTREAM", "ftp://x:1"),
        ("SID_RELAY_UPSTREAM", "no-port"),
        ("SID_RELAY_TLS_BIND", "nonsense"),
    ] {
        let error = Config::from_env(&env(&[(name, value)]))
            .err()
            .unwrap_or_else(|| panic!("{name}={value}"));
        assert!(error.to_string().contains("SID_RELAY_"), "{error}");
        assert!(
            !error.to_string().contains(value) || value.len() < 5,
            "{error}"
        );
    }
    // A TLS listener needs its certificate and key.
    assert_eq!(
        Config::from_env(&env(&[("SID_RELAY_TLS_BIND", "0.0.0.0:8443")])).err(),
        Some(ConfigError::Missing("SID_RELAY_TLS_CERT".into()))
    );
    assert!(Config::from_env(&Env::default()).is_err());
}

#[test]
fn a_plain_upstream_is_only_for_a_private_link_unless_the_owner_says_otherwise() {
    let upstream = |value: &str, extra: &[(&str, &str)]| {
        let mut pairs = vec![("SID_RELAY_UPSTREAM", value)];
        pairs.extend_from_slice(extra);
        Config::from_env(&env(&pairs))
    };
    // Private and local places are fine in the clear.
    for fine in [
        "127.0.0.1:3128",
        "localhost:3128",
        "10.1.2.3:3128",
        "172.20.0.5:3128",
        "192.168.0.9:3128",
        "169.254.1.1:3128",
        "100.100.1.1:3128",
        "[::1]:3128",
        "[fd00::5]:3128",
        "[fe80::1]:3128",
        "egress:3128",
        "egress.internal:3128",
        "http://egress.lan:3128",
    ] {
        assert!(upstream(fine, &[]).is_ok(), "{fine}");
    }
    // Another network is not, and TLS always is.
    for plain in [
        "203.0.113.9:3128",
        "http://203.0.113.9:3128",
        "egress.example.com:3128",
        "http://egress.example.com:3128",
        "[2606:4700::1111]:3128",
        "100.128.0.1:3128",
    ] {
        let error = upstream(plain, &[])
            .err()
            .unwrap_or_else(|| panic!("{plain}"));
        assert!(error.to_string().contains("SID_RELAY_UPSTREAM"), "{error}");
        assert!(error.to_string().contains("clear"), "{error}");
        assert!(
            upstream(plain, &[("SID_RELAY_UPSTREAM_INSECURE", "true")]).is_ok(),
            "{plain}"
        );
        assert!(upstream(plain, &[("SID_RELAY_UPSTREAM_INSECURE", "no")]).is_err());
    }
    assert!(upstream("https://egress.example.com:8443", &[]).is_ok());
    assert!(upstream("https://203.0.113.9:8443", &[]).is_ok());
    assert!(
        upstream(
            "egress.example.com:3128",
            &[("SID_RELAY_UPSTREAM_INSECURE", "maybe")]
        )
        .is_err()
    );
}

#[test]
fn pre_login_budgets_floors_and_zero_clocks() {
    let config = Config::from_env(&env(&[
        ("SID_RELAY_MAX_PREAUTH", "50"),
        ("SID_RELAY_MAX_PREAUTH_PER_ADDRESS", "4"),
        ("SID_RELAY_TLS_RELOAD", "1s"),
        ("SID_RELAY_DENYLIST_RELOAD", "90s"),
    ]))
    .unwrap();
    assert_eq!(
        (config.max_preauth, config.max_preauth_per_address),
        (50, 4)
    );
    assert_eq!(config.tls_reload, Duration::from_secs(1));
    for (name, value) in [
        ("SID_RELAY_MAX_PREAUTH", "0"),
        ("SID_RELAY_MAX_PREAUTH_PER_ADDRESS", "0"),
        // A zero or tiny interval is a busy loop.
        ("SID_RELAY_TLS_RELOAD", "0"),
        ("SID_RELAY_TLS_RELOAD", "999ms"),
        ("SID_RELAY_DENYLIST_RELOAD", "0s"),
        ("SID_RELAY_DENYLIST_RELOAD", "100ms"),
        // A clock of zero would end every request at once.
        ("SID_RELAY_HEADER_TIMEOUT", "0"),
        ("SID_RELAY_IDLE_TIMEOUT", "0"),
        ("SID_RELAY_MAX_LIFETIME", "0"),
        ("SID_RELAY_CONNECT_TIMEOUT", "0"),
    ] {
        let error = Config::from_env(&env(&[(name, value)]))
            .err()
            .unwrap_or_else(|| panic!("{name}={value}"));
        assert!(error.to_string().contains(name), "{error}");
    }
    // No drain at all is allowed.
    assert_eq!(
        Config::from_env(&env(&[("SID_RELAY_DRAIN", "0")]))
            .unwrap()
            .drain,
        Duration::ZERO
    );
}

#[test]
fn upstream_addresses_are_read_in_three_forms() {
    let up = |text| parse_upstream(text);
    assert_eq!(up("relay.example:3128").unwrap().port, 3128);
    assert!(!up("relay.example:3128").unwrap().tls);
    assert!(up("https://relay.example:443/").unwrap().tls);
    assert_eq!(up("http://[2001:db8::1]:3128").unwrap().host, "2001:db8::1");
    assert_eq!(up("10.0.0.5:3128").unwrap().host, "10.0.0.5");
    for bad in [
        "",
        "relay.example",
        "relay.example:0",
        "relay.example:99999",
        "http://:80",
        "https://a@b:80",
        "ftp://a:1",
        "a b:80",
    ] {
        assert!(up(bad).is_none(), "{bad:?}");
    }
}
