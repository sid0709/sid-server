use super::*;

#[test]
fn ports_are_checked_and_mail_ports_never_pass() {
    let policy = policy();
    for port in [80, 443] {
        assert!(policy.check_port(port).is_ok());
    }
    for port in [
        1, 21, 22, 23, 25, 53, 110, 143, 465, 587, 993, 2525, 3306, 5432, 6379, 8080, 8443,
        65535,
    ] {
        assert_eq!(
            policy.check_port(port),
            Err(Refusal::Policy("port_not_allowed")),
            "{port}"
        );
    }
    // The operator cannot list a mail port into permission.
    let greedy = Policy {
        allowed_ports: vec![25, 465, 587, 2525, 443],
        allow_private: false,
    };
    for port in NEVER_PORTS {
        assert_eq!(
            greedy.check_port(port),
            Err(Refusal::Policy("port_not_allowed"))
        );
    }
    assert!(greedy.check_port(443).is_ok());
}

#[test]
fn private_names_are_refused() {
    let policy = policy();
    for text in [
        "localhost:443",
        "LOCALHOST:443",
        "localhost.:443",
        "foo.localhost:443",
        "a.b.localhost:443",
        "printer.local:443",
        "db.internal:443",
        "router.lan:443",
        "nas.home.arpa:443",
        "pc.localdomain:443",
        "wiki.intranet:443",
        "host.corp:443",
        "tv.home:443",
        "x.private:443",
        "singlelabel:443",
    ] {
        let parsed = target(text);
        let result = parsed.and_then(|target| policy.check(&target));
        assert_eq!(result, Err(Refusal::Policy("name_not_allowed")), "{text}");
    }
    // Names that merely end in the same letters are fine.
    for text in [
        "notlocalhost.com:443",
        "mylocal.com:443",
        "example.homepage.com:443",
        "internal.example.com:443",
    ] {
        let result = target(text).and_then(|target| policy.check(&target));
        assert_eq!(result, Ok(()), "{text}");
    }
    // The name rule lets a test through when private destinations are on.
    let lax = Policy {
        allowed_ports: vec![443],
        allow_private: true,
    };
    assert!(target("localhost:443").and_then(|t| lax.check(&t)).is_ok());
}

#[test]
fn literal_addresses_are_checked() {
    let policy = policy();
    for text in [
        "127.0.0.1:443",
        "10.1.2.3:80",
        "169.254.169.254:80",
        "100.100.100.200:80",
        "192.168.1.1:443",
        "172.16.0.1:443",
        "[::1]:443",
        "[::ffff:127.0.0.1]:443",
        "[fd00:ec2::254]:80",
        "0.0.0.0:80",
        "255.255.255.255:80",
    ] {
        let result = target(text).and_then(|target| policy.check(&target));
        assert_eq!(
            result,
            Err(Refusal::Policy("address_not_allowed")),
            "{text}"
        );
    }
    for text in [
        "8.8.8.8:443",
        "93.184.216.34:80",
        "[2606:4700:4700::1111]:443",
    ] {
        let result = target(text).and_then(|target| policy.check(&target));
        assert_eq!(result, Ok(()), "{text}");
    }
    // The port is judged before the address.
    assert_eq!(
        target("127.0.0.1:22").and_then(|target| policy.check(&target)),
        Err(Refusal::Policy("port_not_allowed"))
    );
}

#[test]
fn resolved_addresses_are_filtered() {
    let policy = policy();
    let addresses: Vec<SocketAddr> = [
        "127.0.0.1:443",
        "8.8.8.8:443",
        "[::1]:443",
        "[2606:4700::1111]:443",
        "10.0.0.1:443",
        "169.254.169.254:443",
    ]
    .iter()
    .map(|text| text.parse().unwrap())
    .collect();
    let kept = policy.keep_allowed(addresses.clone());
    assert_eq!(kept, vec![addresses[1], addresses[3]]);
    let only_private: Vec<SocketAddr> = vec![
        "127.0.0.1:443".parse().unwrap(),
        "[fd00::1]:443".parse().unwrap(),
    ];
    assert!(policy.keep_allowed(only_private).is_empty());
    let lax = Policy {
        allowed_ports: vec![443],
        allow_private: true,
    };
    assert_eq!(lax.keep_allowed(addresses.clone()).len(), addresses.len());
}
