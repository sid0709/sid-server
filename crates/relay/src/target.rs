//! What a client may ask the relay to connect to.
//!
//! A relay that connects wherever it is told is a way into the operator's own network (the cloud
//! metadata service at 169.254.169.254, the database on 10.x, a service on the loopback). So the
//! rules here are strict and in one place:
//!
//! 1. The target must be written the way a host and port are written: a strict DNS name, a strict
//!    dotted-quad IPv4 address or a bracketed IPv6 address. Every spelling that some resolver
//!    would turn into an address behind the author's back (`0x7f.1`, `2130706433`, `127.1`,
//!    `0177.0.0.1`) is refused as malformed.
//! 2. Only the configured ports are allowed, and never the mail ports.
//! 3. Names that only mean something on a private network are refused.
//! 4. After the name is resolved (by the caller, on this machine), every address that is not
//!    globally routable is dropped, and only what is left is connected to.

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};

/// Ports that are never allowed, even when the operator lists them: mail submission and relay.
/// A relay that can reach port 25 is a spam cannon with someone else's address on it.
pub const NEVER_PORTS: [u16; 4] = [25, 465, 587, 2525];

/// Names (and everything below them) that only mean something on a private network.
const PRIVATE_SUFFIXES: [&str; 10] = [
    "localhost",
    "local",
    "internal",
    "lan",
    "home.arpa",
    "localdomain",
    "intranet",
    "corp",
    "home",
    "private",
];

/// The host of a target.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Host {
    /// A DNS name, lower case, without a trailing dot.
    Name(String),
    /// An address written out.
    Ip(IpAddr),
}

/// Where a client wants to go.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Target {
    pub host: Host,
    pub port: u16,
}

impl Target {
    /// `host:port`, with brackets around an IPv6 address.
    pub fn authority(&self) -> String {
        match &self.host {
            Host::Name(name) => format!("{name}:{}", self.port),
            Host::Ip(IpAddr::V4(ip)) => format!("{ip}:{}", self.port),
            Host::Ip(IpAddr::V6(ip)) => format!("[{ip}]:{}", self.port),
        }
    }

    /// The host as it is written in a `Host` header (no port).
    pub fn host_text(&self) -> String {
        match &self.host {
            Host::Name(name) => name.clone(),
            Host::Ip(IpAddr::V4(ip)) => ip.to_string(),
            Host::Ip(IpAddr::V6(ip)) => format!("[{ip}]"),
        }
    }
}

/// Why a target was turned down. The text is a stable code that is safe to show.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// Not written the way a host and port are written (answered with 400).
    Syntax(&'static str),
    /// Well formed but not allowed (answered with 403).
    Policy(&'static str),
}

impl Refusal {
    pub fn code(&self) -> &'static str {
        match self {
            Self::Syntax(code) | Self::Policy(code) => code,
        }
    }
}

/// `host:port` (the form of a `CONNECT` target; with `default_port` the port may be left out,
/// which is how an absolute `http://` URL is written).
pub fn parse_authority(text: &str, default_port: Option<u16>) -> Result<Target, Refusal> {
    let (host_text, port_text) = if let Some(rest) = text.strip_prefix('[') {
        let close = rest.find(']').ok_or(Refusal::Syntax("bad_host"))?;
        let host = &text[..close + 2];
        match &rest[close + 1..] {
            "" => (host, None),
            after => (
                host,
                Some(after.strip_prefix(':').ok_or(Refusal::Syntax("bad_port"))?),
            ),
        }
    } else {
        match text.rsplit_once(':') {
            Some((host, port)) if !host.contains(':') => (host, Some(port)),
            // An IPv6 address without brackets cannot be told from host and port.
            Some(_) => return Err(Refusal::Syntax("bad_host")),
            None => (text, None),
        }
    };
    let port = match (port_text, default_port) {
        (Some(port), _) => parse_port(port)?,
        (None, Some(port)) => port,
        (None, None) => return Err(Refusal::Syntax("missing_port")),
    };
    Ok(Target {
        host: parse_host(host_text)?,
        port,
    })
}

fn parse_port(text: &str) -> Result<u16, Refusal> {
    if text.is_empty() || text.len() > 5 || !text.bytes().all(|byte| byte.is_ascii_digit()) {
        return Err(Refusal::Syntax("bad_port"));
    }
    match text.parse::<u16>() {
        Ok(port) if port != 0 => Ok(port),
        _ => Err(Refusal::Syntax("bad_port")),
    }
}

/// A host: a strict DNS name, a strict dotted quad, or an IPv6 address in brackets.
pub fn parse_host(text: &str) -> Result<Host, Refusal> {
    if let Some(inner) = text
        .strip_prefix('[')
        .and_then(|rest| rest.strip_suffix(']'))
    {
        return inner
            .parse::<Ipv6Addr>()
            .map(|ip| Host::Ip(IpAddr::V6(ip)))
            .map_err(|_| Refusal::Syntax("bad_host"));
    }
    if text.is_empty() {
        return Err(Refusal::Syntax("bad_host"));
    }
    // Digits and dots only: it has to be a dotted quad, written strictly. `127.1`, `2130706433`
    // and `0177.0.0.1` are addresses to some resolvers and a host name to none.
    if text
        .bytes()
        .all(|byte| byte.is_ascii_digit() || byte == b'.')
    {
        return strict_ipv4(text)
            .map(|ip| Host::Ip(IpAddr::V4(ip)))
            .ok_or(Refusal::Syntax("bad_host"));
    }
    parse_name(text).map(Host::Name)
}

fn strict_ipv4(text: &str) -> Option<Ipv4Addr> {
    let mut octets = [0u8; 4];
    let mut parts = text.split('.');
    for octet in &mut octets {
        let part = parts.next()?;
        if part.is_empty() || part.len() > 3 || (part.len() > 1 && part.starts_with('0')) {
            return None;
        }
        *octet = part.parse().ok()?;
    }
    parts.next().is_none().then(|| Ipv4Addr::from(octets))
}

fn parse_name(text: &str) -> Result<String, Refusal> {
    let name = text.strip_suffix('.').unwrap_or(text);
    if name.is_empty() || name.len() > 253 {
        return Err(Refusal::Syntax("bad_host"));
    }
    let name = name.to_ascii_lowercase();
    let labels: Vec<&str> = name.split('.').collect();
    for label in &labels {
        let valid = !label.is_empty()
            && label.len() <= 63
            && label
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
            && !label.starts_with('-')
            && !label.ends_with('-');
        if !valid {
            return Err(Refusal::Syntax("bad_host"));
        }
    }
    let last = labels.last().copied().unwrap_or("");
    if last.bytes().all(|byte| byte.is_ascii_digit()) {
        return Err(Refusal::Syntax("bad_host"));
    }
    // `0x7f.0x0.0x0.0x1` is a dotted quad to inet_aton, which some resolvers still use.
    if labels.iter().all(|label| is_numeric_label(label)) {
        return Err(Refusal::Syntax("bad_host"));
    }
    Ok(name)
}

/// A label that inet_aton reads as a number: decimal or octal digits, or `0x` and hex digits.
fn is_numeric_label(label: &str) -> bool {
    label.bytes().all(|byte| byte.is_ascii_digit())
        || label
            .strip_prefix("0x")
            .is_some_and(|hex| hex.bytes().all(|byte| byte.is_ascii_hexdigit()))
}

/// Whether a name is one that only means something on a private network (or has no dot at all,
/// which could only be a name on the relay's own network).
pub fn is_private_name(name: &str) -> bool {
    !name.contains('.')
        || PRIVATE_SUFFIXES.iter().any(|suffix| {
            name == *suffix
                || name
                    .strip_suffix(suffix)
                    .is_some_and(|front| front.ends_with('.'))
        })
}

/// The part of the policy that needs no look-up: ports, private names, literal addresses.
#[derive(Clone, Debug)]
pub struct Policy {
    pub allowed_ports: Vec<u16>,
    /// Lets private and loopback addresses through. Only tests set it, in code.
    pub allow_private: bool,
}

impl Policy {
    pub fn check_port(&self, port: u16) -> Result<(), Refusal> {
        if NEVER_PORTS.contains(&port) || !self.allowed_ports.contains(&port) {
            return Err(Refusal::Policy("port_not_allowed"));
        }
        Ok(())
    }

    /// Everything that can be decided before a name is looked up.
    pub fn check(&self, target: &Target) -> Result<(), Refusal> {
        self.check_port(target.port)?;
        match &target.host {
            Host::Name(name) => {
                if is_private_name(name) && !self.allow_private {
                    return Err(Refusal::Policy("name_not_allowed"));
                }
            }
            Host::Ip(ip) => {
                if !self.allow_private && is_forbidden_ip(*ip) {
                    return Err(Refusal::Policy("address_not_allowed"));
                }
            }
        }
        Ok(())
    }

    /// The addresses a name resolved to, without the ones that may not be connected to.
    pub fn keep_allowed(&self, addresses: Vec<SocketAddr>) -> Vec<SocketAddr> {
        if self.allow_private {
            return addresses;
        }
        addresses
            .into_iter()
            .filter(|address| !is_forbidden_ip(address.ip()))
            .collect()
    }
}

/// Whether an address is one the relay must never connect to: not globally routable.
pub fn is_forbidden_ip(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(ip) => forbidden_v4(ip),
        IpAddr::V6(ip) => forbidden_v6(ip),
    }
}

fn forbidden_v4(ip: Ipv4Addr) -> bool {
    let [a, b, c, d] = ip.octets();
    match a {
        // "This network", private, loopback.
        0 | 10 | 127 => true,
        // Carrier-grade NAT (100.64.0.0/10, which holds 100.100.100.200 of some clouds).
        100 => b & 0xc0 == 64,
        // Link-local, which holds the metadata service at 169.254.169.254.
        169 => b == 254,
        // Azure's virtual public address of the host agent (WireServer, on port 80): the one public
        // address that answers for the platform, the way a metadata service does.
        168 => b == 63 && c == 129 && d == 16,
        172 => b & 0xf0 == 16,
        // Protocol assignments, documentation, the old 6to4 relay anycast, private.
        192 => matches!((b, c), (0, 0) | (0, 2) | (88, 99) | (168, _)),
        // Benchmarking, documentation.
        198 => b & 0xfe == 18 || (b == 51 && c == 100),
        203 => b == 0 && c == 113,
        // Multicast, reserved, and the broadcast address.
        224.. => true,
        _ => false,
    }
}

/// The IPv4 address inside an IPv6 one that is made from it: IPv4-mapped (`::ffff:a.b.c.d`),
/// IPv4-translated (`::ffff:0:a.b.c.d`), NAT64 (`64:ff9b::/96`) and 6to4 (`2002::/16`).
pub fn embedded_ipv4(ip: Ipv6Addr) -> Option<Ipv4Addr> {
    let s = ip.segments();
    let mapped = s[..5] == [0; 5] && s[5] == 0xffff;
    let translated = s[..4] == [0; 4] && s[4] == 0xffff && s[5] == 0;
    let nat64 = s[0] == 0x64 && s[1] == 0xff9b && s[2..6] == [0; 4];
    if mapped || translated || nat64 {
        return Some(embedded_v4(s[6], s[7]));
    }
    (s[0] == 0x2002).then(|| embedded_v4(s[1], s[2]))
}

fn embedded_v4(high: u16, low: u16) -> Ipv4Addr {
    let [a, b] = high.to_be_bytes();
    let [c, d] = low.to_be_bytes();
    Ipv4Addr::new(a, b, c, d)
}

fn forbidden_v6(ip: Ipv6Addr) -> bool {
    let s = ip.segments();
    // Addresses made from an IPv4 one are judged by the IPv4 address inside.
    if let Some(inner) = embedded_ipv4(ip) {
        return forbidden_v4(inner);
    }
    // Only 2000::/3 is global unicast. Everything else is refused: :: and ::1, the old
    // IPv4-compatible ::a.b.c.d, local-use NAT64 (64:ff9b:1::/48), discard-only (100::/64),
    // SRv6 (5f00::/16), unique local (fc00::/7), link-local (fe80::/10), site-local (fec0::/10)
    // and multicast (ff00::/8).
    if s[0] & 0xe000 != 0x2000 {
        return true;
    }
    // 2001::/23 is for protocol assignments: Teredo (2001::/32), benchmarking (2001:2::/48),
    // ORCHID and others, none of them hosts.
    if s[0] == 0x2001 && s[1] < 0x0200 {
        return true;
    }
    // Documentation: 2001:db8::/32 and 3fff::/20.
    if (s[0] == 0x2001 && s[1] == 0x0db8) || (s[0] == 0x3fff && s[1] < 0x1000) {
        return true;
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ip(text: &str) -> IpAddr {
        text.parse().unwrap()
    }

    fn target(text: &str) -> Result<Target, Refusal> {
        parse_authority(text, None)
    }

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

    fn policy() -> Policy {
        Policy {
            allowed_ports: vec![80, 443],
            allow_private: false,
        }
    }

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

    /// A small deterministic generator, so that a failure can be repeated.
    struct Xorshift(u64);

    impl Xorshift {
        fn next(&mut self) -> u64 {
            let mut x = self.0;
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            self.0 = x;
            x
        }

        fn pick<'a>(&mut self, items: &'a [&'a str]) -> &'a str {
            items[(self.next() % items.len() as u64) as usize]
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

    #[test]
    fn random_text_never_panics_and_what_parses_is_stable() {
        let pieces = [
            "0",
            "1",
            "7",
            "127",
            "255",
            "256",
            ".",
            ".",
            ":",
            ":",
            "[",
            "]",
            "::",
            "::1",
            "x",
            "0x",
            "a",
            "example",
            "-",
            "_",
            "%",
            "@",
            "/",
            "\\",
            "#",
            " ",
            "\t",
            "\u{e4}",
            "com",
            "localhost",
            "443",
            "99999",
            "ffff",
            "::ffff:",
            "xn--",
        ];
        let mut random = Xorshift(0x9e37_79b9_7f4a_7c15);
        let mut parsed = 0;
        for _ in 0..60_000 {
            let mut text = String::new();
            for _ in 0..(random.next() % 9) {
                text.push_str(random.pick(&pieces));
            }
            for default in [None, Some(80)] {
                if let Ok(target) = parse_authority(&text, default) {
                    parsed += 1;
                    // Writing a target down and reading it again gives the same target.
                    assert_eq!(
                        parse_authority(&target.authority(), None),
                        Ok(target.clone()),
                        "{text:?}"
                    );
                    if let Host::Name(name) = &target.host {
                        assert!(
                            name.len() <= 253 && !name.ends_with('.') && !name.starts_with('.'),
                            "{text:?}"
                        );
                        assert_eq!(name, &name.to_ascii_lowercase());
                        assert!(
                            name.bytes()
                                .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'.'),
                            "{text:?}"
                        );
                    }
                }
            }
        }
        assert!(
            parsed > 100,
            "the generator should produce some valid targets ({parsed})"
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
}
