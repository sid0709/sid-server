use super::*;

#[test]
fn address_ranges_table() {
    let forbidden = [
        // IPv4: first, last and a middle address of every listed range.
        "0.0.0.0",
        "0.255.255.255",
        "0.1.2.3",
        "10.0.0.0",
        "10.255.255.255",
        "10.9.8.7",
        "100.64.0.0",
        "100.127.255.255",
        "100.100.100.200",
        "127.0.0.0",
        "127.255.255.255",
        "127.0.0.1",
        "169.254.0.0",
        "169.254.255.255",
        "169.254.169.254",
        "172.16.0.0",
        "172.31.255.255",
        "172.20.1.1",
        "192.0.0.0",
        "192.0.0.255",
        "192.0.0.8",
        "192.0.2.0",
        "192.0.2.255",
        "192.0.2.10",
        "192.88.99.0",
        "192.88.99.255",
        "192.88.99.1",
        "192.168.0.0",
        "192.168.255.255",
        "192.168.1.1",
        "198.18.0.0",
        "198.19.255.255",
        "198.18.5.5",
        "198.51.100.0",
        "198.51.100.255",
        "198.51.100.7",
        "203.0.113.0",
        "203.0.113.255",
        "203.0.113.9",
        // Azure's host agent, plain and made into IPv6.
        "168.63.129.16",
        "::ffff:168.63.129.16",
        "64:ff9b::a83f:8110",
        "2002:a83f:8110::1",
        "224.0.0.0",
        "239.255.255.255",
        "224.0.0.251",
        "240.0.0.0",
        "255.255.255.254",
        "255.255.255.255",
        // IPv6.
        "::",
        "::1",
        "::2",
        "::a00:1",
        "::ffff:0.0.0.0",
        "::ffff:127.0.0.1",
        "::ffff:10.0.0.1",
        "::ffff:169.254.169.254",
        "::ffff:192.168.0.1",
        "::ffff:0:127.0.0.1",
        "64:ff9b::7f00:1",
        "64:ff9b::a00:1",
        "64:ff9b::a9fe:a9fe",
        "64:ff9b::c0a8:1",
        "64:ff9b:1::1",
        "64:ff9b:1:ffff::1",
        "100::",
        "100::1",
        "100:0:0:0:ffff:ffff:ffff:ffff",
        "2001::",
        "2001:0:4136:e378:8000:63bf:3fff:fdd2",
        "2001:2::1",
        "2001:1::1",
        "2001:10::1",
        "2001:1ff:ffff::1",
        "2001:db8::",
        "2001:db8::1",
        "2001:db8:ffff:ffff::1",
        "2002:7f00:1::1",
        "2002:a00:1::1",
        "2002:a9fe:a9fe::1",
        "2002:c0a8:101::1",
        "3fff::1",
        "3fff:fff:ffff::1",
        "5f00::1",
        "fc00::",
        "fd00::1",
        "fd00:ec2::254",
        "fdff:ffff::1",
        "fe80::1",
        "febf::1",
        "fec0::1",
        "feff::1",
        "ff00::",
        "ff02::1",
        "ffff::1",
        // Outside 2000::/3 altogether.
        "4000::1",
        "8000::1",
        "c000::1",
        "e000::1",
        "1::1",
    ];
    for text in forbidden {
        assert!(is_forbidden_ip(ip(text)), "{text} should be forbidden");
    }
    let allowed = [
        "168.63.129.15",
        "168.63.129.17",
        "168.63.128.16",
        "168.62.129.16",
        "168.64.129.16",
        "1.1.1.1",
        "8.8.8.8",
        "93.184.216.34",
        "9.255.255.255",
        "11.0.0.0",
        "100.63.255.255",
        "100.128.0.0",
        "126.255.255.255",
        "128.0.0.1",
        "169.253.255.255",
        "169.255.0.0",
        "172.15.255.255",
        "172.32.0.0",
        "192.0.1.1",
        "192.0.3.1",
        "192.88.98.1",
        "192.88.100.1",
        "192.167.255.255",
        "192.169.0.0",
        "198.17.255.255",
        "198.20.0.0",
        "198.51.99.255",
        "198.51.101.0",
        "203.0.112.255",
        "203.0.114.0",
        "223.255.255.255",
        "::ffff:8.8.8.8",
        "::ffff:0:8.8.8.8",
        "64:ff9b::808:808",
        "2001:200::1",
        "2001:4860:4860::8888",
        "2001:67c:2e8::1",
        "2002:808:808::1",
        "2606:4700:4700::1111",
        "2a00:1450:4001:81b::200e",
        "2400:cb00::1",
        "2620:fe::fe",
        "3ffe::1",
        "3fff:1000::1",
    ];
    for text in allowed {
        assert!(!is_forbidden_ip(ip(text)), "{text} should be allowed");
    }
}

#[test]
fn whatever_std_calls_private_is_forbidden_here_too() {
    for a in 0..=255u8 {
        for b in 0..=255u8 {
            for c in [0u8, 1, 128, 255] {
                for d in [0u8, 1, 254, 255] {
                    let ip = Ipv4Addr::new(a, b, c, d);
                    let std_says_no = ip.is_private()
                        || ip.is_loopback()
                        || ip.is_link_local()
                        || ip.is_multicast()
                        || ip.is_broadcast()
                        || ip.is_documentation()
                        || ip.is_unspecified();
                    if std_says_no {
                        assert!(is_forbidden_ip(IpAddr::V4(ip)), "{ip}");
                        // The same address in its IPv6 spellings.
                        assert!(
                            is_forbidden_ip(IpAddr::V6(ip.to_ipv6_mapped())),
                            "{ip} mapped"
                        );
                    }
                }
            }
        }
    }
    for first in 0..=0xffffu16 {
        for second in [0u16, 1, 0xff9b, 0xffff, 0x0db8, 0x0200] {
            let ip = Ipv6Addr::new(first, second, 0, 0, 0, 0, 0, 1);
            let std_says_no = ip.is_loopback()
                || ip.is_unspecified()
                || ip.is_multicast()
                || ip.is_unique_local()
                || ip.is_unicast_link_local();
            if std_says_no {
                assert!(is_forbidden_ip(IpAddr::V6(ip)), "{ip}");
            }
            if let Some(inner) = ip.to_ipv4_mapped() {
                assert_eq!(is_forbidden_ip(IpAddr::V6(ip)), forbidden_v4(inner), "{ip}");
            }
        }
    }
    // And what is outside 2000::/3 is never let through.
    for first in (0..=0xffffu16).filter(|first| first & 0xe000 != 0x2000) {
        let ip = Ipv6Addr::new(first, 0x1234, 0x5678, 0, 0, 0, 0, 9);
        if !(first == 0x64 || first == 0) {
            assert!(is_forbidden_ip(IpAddr::V6(ip)), "{ip}");
        }
    }
}
