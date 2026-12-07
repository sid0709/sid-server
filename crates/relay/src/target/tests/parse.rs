use super::*;

#[test]
fn well_formed_targets_are_read() {
    assert_eq!(
        target("Example.COM:443").unwrap(),
        Target {
            host: Host::Name("example.com".into()),
            port: 443
        }
    );
    assert_eq!(
        target("example.com.:443").unwrap().host,
        Host::Name("example.com".into())
    );
    assert_eq!(
        target("93.184.216.34:80").unwrap().host,
        Host::Ip(ip("93.184.216.34"))
    );
    assert_eq!(
        target("[2606:4700::1111]:443").unwrap().host,
        Host::Ip(ip("2606:4700::1111"))
    );
    assert_eq!(target("a-b.example.org:8080").unwrap().port, 8080);
    assert_eq!(
        target("xn--80ak6aa92e.com:443").unwrap().host,
        Host::Name("xn--80ak6aa92e.com".into())
    );
    assert_eq!(parse_authority("example.com", Some(80)).unwrap().port, 80);
    assert_eq!(
        parse_authority("example.com:8080", Some(80)).unwrap().port,
        8080
    );
    assert_eq!(
        parse_authority("[::1]", Some(80)).unwrap().host,
        Host::Ip(ip("::1"))
    );
}

#[test]
fn authority_text_round_trips() {
    for text in ["example.com:443", "1.2.3.4:80", "[2606:4700::1111]:443"] {
        assert_eq!(target(text).unwrap().authority(), text);
    }
    assert_eq!(
        target("[2606:4700::1111]:443").unwrap().host_text(),
        "[2606:4700::1111]"
    );
}

#[test]
fn malformed_targets_are_refused_as_syntax() {
    for text in [
        "",
        ":443",
        "example.com", // no port
        "example.com:",
        "example.com:0",
        "example.com:65536",
        "example.com:-1",
        "example.com:+80",
        "example.com:8o",
        "example.com:443:443",
        "::1:443", // IPv6 without brackets
        "[::1",    // unterminated
        "[::1]443",
        "[::1]:",
        "[::zz]:443",
        "[::1%eth0]:443",
        "exa mple.com:443",
        "exa_mple.com:443",
        "-example.com:443",
        "example-.com:443",
        "exam..ple.com:443",
        "example.com..:443",
        ".example.com:443",
        ".:443",
        "ex\u{e4}mple.com:443", // IDN must come as punycode
        "example.com/path:443",
        "user@example.com:443",
        "example.com:443/",
        "http://example.com:443",
    ] {
        assert!(
            matches!(target(text), Err(Refusal::Syntax(_))),
            "{text:?} gave {:?}",
            target(text)
        );
    }
    let long_label = format!("{}.com:443", "a".repeat(64));
    assert!(matches!(target(&long_label), Err(Refusal::Syntax(_))));
    let long_name = format!("{}.com:443", vec!["a".repeat(60); 5].join("."));
    assert!(matches!(target(&long_name), Err(Refusal::Syntax(_))));
    let ok_label = format!("{}.com:443", "a".repeat(63));
    assert!(target(&ok_label).is_ok());
}

#[test]
fn odd_ways_to_write_an_address_are_refused() {
    for text in [
        "0x7f.1:443",
        "0x7f.0x0.0x0.0x1:443",
        "0X7F.0.0.1:443",
        "2130706433:443",
        "127.1:443",
        "127.0.1:443",
        "0177.0.0.1:443",
        "0177.0.0.01:443",
        "00.0.0.1:443",
        "01.1.1.1:443",
        "1.2.3.4.5:443",
        "1.2.3:443",
        "1.2.3.:443",
        ".1.2.3.4:443",
        "256.1.1.1:443",
        "1.1.1.256:443",
        "999.1.1.1:443",
        "4294967295:443",
        "0x7f000001:443",
        "0:443",
        "0x:443",
        "1.2.3.4.:443",
        "example.123:443",
    ] {
        assert!(
            matches!(target(text), Err(Refusal::Syntax(_))),
            "{text:?} gave {:?}",
            target(text)
        );
    }
    // A dotted quad written strictly is fine (the address check comes after).
    assert!(target("0.0.0.0:443").is_ok());
    assert!(target("255.255.255.255:443").is_ok());
    // A name that merely contains numbers or looks hexadecimal is a name.
    assert!(target("cafe.example:443").is_ok());
    assert!(target("0x7f.example.com:443").is_ok());
    assert!(target("1.2.3.4.nip.io:443").is_ok());
}
