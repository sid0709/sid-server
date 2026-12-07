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
mod tests;
