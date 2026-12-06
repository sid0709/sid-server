//! Client addresses: which one to believe behind a reverse proxy, and how to rate-limit by address
//! without keeping addresses.

use std::{
    collections::hash_map::RandomState,
    hash::BuildHasher,
    net::{IpAddr, Ipv6Addr},
};

/// The address of the client of a request.
///
/// `peer` is the address of the TCP peer. Behind `trusted_hops` reverse proxies (Caddy, a load
/// balancer) the peer is the last proxy, and each proxy appended the address it saw to
/// `X-Forwarded-For`: the client is the entry `trusted_hops` places from the right. Entries
/// further left are whatever the client claimed and are never believed. With no trusted proxy
/// (`trusted_hops == 0`) or a header that does not parse, the peer is the answer.
pub fn client_ip(peer: IpAddr, forwarded_for: Option<&str>, trusted_hops: usize) -> IpAddr {
    // A dual-stack listener reports an IPv4 client as `::ffff:a.b.c.d`: it is the IPv4 address.
    let peer = peer.to_canonical();
    if trusted_hops == 0 {
        return peer;
    }
    let Some(header) = forwarded_for else {
        return peer;
    };
    let entries: Vec<&str> = header.split(',').map(str::trim).collect();
    let Some(entry) = entries
        .len()
        .checked_sub(trusted_hops)
        .map(|at| entries[at])
    else {
        return peer;
    };
    parse_forwarded(entry)
        .map(|ip| ip.to_canonical())
        .unwrap_or(peer)
}

/// `1.2.3.4`, `::1`, `[::1]`, `1.2.3.4:5678` or `[::1]:5678` as an address.
fn parse_forwarded(entry: &str) -> Option<IpAddr> {
    if let Ok(ip) = entry.parse::<IpAddr>() {
        return Some(ip);
    }
    if let Ok(socket) = entry.parse::<std::net::SocketAddr>() {
        return Some(socket.ip());
    }
    entry
        .strip_prefix('[')
        .and_then(|rest| rest.strip_suffix(']'))
        .and_then(|inner| inner.parse::<Ipv6Addr>().ok())
        .map(IpAddr::V6)
}

/// An IPv6 address as its /64 (one household or one server holds the whole /64, so a limit per
/// full address would be no limit); an IPv4 address as it is.
pub fn mask(ip: IpAddr) -> IpAddr {
    // An IPv4 address written as `::ffff:a.b.c.d` must stay one client, not collapse with every
    // other IPv4 client into one /64.
    match ip.to_canonical() {
        v4 @ IpAddr::V4(_) => v4,
        IpAddr::V6(v6) => {
            let mut octets = v6.octets();
            octets[8..].fill(0);
            IpAddr::V6(Ipv6Addr::from(octets))
        }
    }
}

/// Turns addresses into keys for a rate limiter without keeping them: the key is a keyed hash
/// whose key lives only in this process's memory, so the limiter's table holds no address and a
/// restart makes every key unlinkable to the one before.
#[derive(Clone, Debug, Default)]
pub struct AddressKeys {
    state: RandomState,
}

impl AddressKeys {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn key(&self, ip: IpAddr) -> u64 {
        self.state.hash_one(mask(ip))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ip(text: &str) -> IpAddr {
        text.parse().unwrap()
    }

    #[test]
    fn without_a_trusted_proxy_the_peer_is_the_client() {
        assert_eq!(
            client_ip(ip("203.0.113.9"), Some("198.51.100.1"), 0),
            ip("203.0.113.9")
        );
        assert_eq!(client_ip(ip("203.0.113.9"), None, 1), ip("203.0.113.9"));
    }

    #[test]
    fn behind_one_proxy_the_last_entry_counts_and_the_rest_is_ignored() {
        // The client sent `X-Forwarded-For: 10.0.0.1` itself; the proxy appended what it saw.
        let header = "10.0.0.1, 198.51.100.7";
        assert_eq!(
            client_ip(ip("172.18.0.2"), Some(header), 1),
            ip("198.51.100.7")
        );
        assert_eq!(client_ip(ip("172.18.0.2"), Some(header), 2), ip("10.0.0.1"));
        // More hops than entries: the header cannot be trusted at all.
        assert_eq!(
            client_ip(ip("172.18.0.2"), Some(header), 3),
            ip("172.18.0.2")
        );
    }

    #[test]
    fn odd_entries_fall_back_to_the_peer_and_ports_are_dropped() {
        assert_eq!(
            client_ip(ip("172.18.0.2"), Some("garbage"), 1),
            ip("172.18.0.2")
        );
        assert_eq!(
            client_ip(ip("172.18.0.2"), Some("[2001:db8::1]:443"), 1),
            ip("2001:db8::1")
        );
        assert_eq!(
            client_ip(ip("172.18.0.2"), Some("[2001:db8::1]"), 1),
            ip("2001:db8::1")
        );
        assert_eq!(
            client_ip(ip("172.18.0.2"), Some("192.0.2.5:1234"), 1),
            ip("192.0.2.5")
        );
    }

    #[test]
    fn a_v6_address_is_limited_as_its_64() {
        assert_eq!(
            mask(ip("2001:db8:1:2:aaaa:bbbb:cccc:dddd")),
            ip("2001:db8:1:2::")
        );
        assert_eq!(mask(ip("192.0.2.1")), ip("192.0.2.1"));
        let keys = AddressKeys::new();
        assert_eq!(
            keys.key(ip("2001:db8:1:2:1::1")),
            keys.key(ip("2001:db8:1:2:2::2"))
        );
        assert_ne!(
            keys.key(ip("2001:db8:1:3::1")),
            keys.key(ip("2001:db8:1:2::1"))
        );
        assert_ne!(keys.key(ip("192.0.2.1")), keys.key(ip("192.0.2.2")));
    }

    #[test]
    fn an_ipv4_client_seen_through_a_dual_stack_socket_is_still_one_ipv4_client() {
        assert_eq!(mask(ip("::ffff:192.0.2.7")), ip("192.0.2.7"));
        assert_eq!(client_ip(ip("::ffff:192.0.2.7"), None, 0), ip("192.0.2.7"));
        assert_eq!(
            client_ip(ip("172.18.0.2"), Some("::ffff:198.51.100.9"), 1),
            ip("198.51.100.9")
        );
        let keys = AddressKeys::new();
        assert_eq!(keys.key(ip("::ffff:192.0.2.7")), keys.key(ip("192.0.2.7")));
        assert_ne!(
            keys.key(ip("::ffff:192.0.2.7")),
            keys.key(ip("::ffff:192.0.2.8"))
        );
    }

    #[test]
    fn keys_differ_between_processes() {
        // Two key sets never agree, so a key from one run means nothing in another.
        let (a, b) = (AddressKeys::new(), AddressKeys::new());
        assert_ne!(a.key(ip("192.0.2.1")), b.key(ip("192.0.2.1")));
    }
}
