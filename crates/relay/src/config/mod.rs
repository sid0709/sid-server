//! The relay's settings: environment variables with the prefix `SID_RELAY_` (see `docs/relay.md`
//! for the table), and `SID_TOKEN_PUBLIC_KEY` from the account service.

use std::{net::SocketAddr, path::PathBuf, sync::Arc, time::Duration};

use sid_svc::{
    config::{ConfigError, Env},
    http::TokenAuth,
};
use sid_token::scope;

use crate::target::{NEVER_PORTS, is_private_name};

/// A chained relay in front of the destination (`SID_RELAY_UPSTREAM`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UpstreamConfig {
    /// Speak TLS to it.
    pub tls: bool,
    pub host: String,
    pub port: u16,
    /// What to present to it as `Proxy-Authorization: Bearer ...` (a peer secret of its).
    pub token: Option<String>,
}

/// A way to look names up other than the system's. Tests use it; nothing reads one from the
/// environment.
pub type ResolverFn = Arc<dyn Fn(&str, u16) -> Vec<SocketAddr> + Send + Sync>;

#[derive(Clone)]
pub struct Config {
    /// The proxy listener, plain TCP.
    pub bind: SocketAddr,
    /// A second proxy listener with TLS, when there is a certificate.
    pub tls_bind: Option<SocketAddr>,
    pub tls_cert: Option<PathBuf>,
    pub tls_key: Option<PathBuf>,
    /// How often the certificate files are looked at for a change.
    pub tls_reload: Duration,
    /// The operator's listener: `/healthz`, `/metrics`, `/abuse`.
    pub http_bind: SocketAddr,
    pub metrics_token: Option<String>,
    pub allowed_ports: Vec<u16>,
    pub max_conns_per_account: usize,
    /// Open tunnels in all.
    pub max_conns_total: usize,
    /// Connections that have not logged in yet, in all (they do not count against the tunnels).
    pub max_preauth: usize,
    /// ... and from one source address.
    pub max_preauth_per_address: usize,
    pub rate_bps_per_account: u64,
    pub daily_bytes_per_account: u64,
    pub connect_timeout: Duration,
    pub header_timeout: Duration,
    pub idle_timeout: Duration,
    pub max_lifetime: Duration,
    pub drain: Duration,
    pub denylist: Option<PathBuf>,
    pub denylist_reload: Duration,
    pub abuse_log: PathBuf,
    pub trust_proxy_hops: usize,
    pub peer_secrets: Vec<String>,
    pub upstream: Option<UpstreamConfig>,
    pub token_auth: TokenAuth,
    /// Lets private and loopback destinations through. Tests set it in code; no environment
    /// variable reads it, so a deployment cannot switch the protection off.
    #[doc(hidden)]
    pub allow_private_destinations: bool,
    /// Answers names instead of the system's resolver. Tests only.
    #[doc(hidden)]
    pub resolver: Option<ResolverFn>,
    /// Extra trust anchors (DER) for the TLS connection to an `https://` upstream. Tests only.
    #[doc(hidden)]
    pub extra_roots: Vec<Vec<u8>>,
    /// Name look-ups that may be running at once (each holds a blocking thread until the system
    /// resolver answers, however long that takes). Tests lower it.
    #[doc(hidden)]
    pub max_lookups: usize,
}

impl Config {
    /// The defaults, with the account service's key to check tokens against.
    pub fn new(token_auth: TokenAuth) -> Self {
        Self {
            bind: SocketAddr::from(([127, 0, 0, 1], 3128)),
            tls_bind: None,
            tls_cert: None,
            tls_key: None,
            tls_reload: Duration::from_secs(300),
            http_bind: SocketAddr::from(([127, 0, 0, 1], 8083)),
            metrics_token: None,
            allowed_ports: vec![80, 443],
            max_conns_per_account: 64,
            max_conns_total: 20_000,
            max_preauth: 2000,
            max_preauth_per_address: 32,
            rate_bps_per_account: 8 << 20,
            daily_bytes_per_account: 20 << 30,
            connect_timeout: Duration::from_secs(10),
            header_timeout: Duration::from_secs(5),
            idle_timeout: Duration::from_secs(300),
            max_lifetime: Duration::from_secs(2 * 3600),
            drain: Duration::from_secs(30),
            denylist: None,
            denylist_reload: Duration::from_secs(30),
            abuse_log: PathBuf::from("./data/abuse.jsonl"),
            trust_proxy_hops: 0,
            peer_secrets: Vec::new(),
            upstream: None,
            token_auth,
            allow_private_destinations: false,
            resolver: None,
            extra_roots: Vec::new(),
            max_lookups: 128,
        }
    }

    pub fn from_env(env: &Env) -> Result<Self, ConfigError> {
        let mut config = Self::new(TokenAuth::from_env(env, scope::RELAY)?);
        config.bind = env.parse("SID_RELAY_BIND", config.bind)?;
        config.tls_bind = match env.get("SID_RELAY_TLS_BIND") {
            None => None,
            Some(text) => Some(text.parse().map_err(|_| {
                ConfigError::invalid("SID_RELAY_TLS_BIND", "not an address and port")
            })?),
        };
        config.tls_cert = env.get("SID_RELAY_TLS_CERT").map(PathBuf::from);
        config.tls_key = env.get("SID_RELAY_TLS_KEY").map(PathBuf::from);
        if config.tls_bind.is_some() {
            if config.tls_cert.is_none() {
                return Err(ConfigError::Missing("SID_RELAY_TLS_CERT".into()));
            }
            if config.tls_key.is_none() {
                return Err(ConfigError::Missing("SID_RELAY_TLS_KEY".into()));
            }
        }
        config.tls_reload = at_least(env, "SID_RELAY_TLS_RELOAD", config.tls_reload, MIN_RELOAD)?;
        config.http_bind = env.parse("SID_RELAY_HTTP_BIND", config.http_bind)?;
        config.metrics_token = env.get("SID_RELAY_METRICS_TOKEN").map(str::to_owned);
        config.allowed_ports = parse_ports(env, config.allowed_ports)?;
        config.max_conns_per_account = positive(
            env,
            "SID_RELAY_MAX_CONNS_PER_ACCOUNT",
            config.max_conns_per_account,
        )?;
        config.max_conns_total =
            positive(env, "SID_RELAY_MAX_CONNS_TOTAL", config.max_conns_total)?;
        config.max_preauth = positive(env, "SID_RELAY_MAX_PREAUTH", config.max_preauth)?;
        config.max_preauth_per_address = positive(
            env,
            "SID_RELAY_MAX_PREAUTH_PER_ADDRESS",
            config.max_preauth_per_address,
        )?;
        config.rate_bps_per_account = env.bytes(
            "SID_RELAY_RATE_BPS_PER_ACCOUNT",
            config.rate_bps_per_account,
        )?;
        config.daily_bytes_per_account = env.bytes(
            "SID_RELAY_DAILY_BYTES_PER_ACCOUNT",
            config.daily_bytes_per_account,
        )?;
        let tick = Duration::from_millis(1);
        config.connect_timeout = at_least(
            env,
            "SID_RELAY_CONNECT_TIMEOUT",
            config.connect_timeout,
            tick,
        )?;
        config.header_timeout =
            at_least(env, "SID_RELAY_HEADER_TIMEOUT", config.header_timeout, tick)?;
        config.idle_timeout = at_least(env, "SID_RELAY_IDLE_TIMEOUT", config.idle_timeout, tick)?;
        config.max_lifetime = at_least(env, "SID_RELAY_MAX_LIFETIME", config.max_lifetime, tick)?;
        config.drain = env.duration("SID_RELAY_DRAIN", config.drain)?;
        config.denylist = env.get("SID_RELAY_DENYLIST").map(PathBuf::from);
        config.denylist_reload = at_least(
            env,
            "SID_RELAY_DENYLIST_RELOAD",
            config.denylist_reload,
            MIN_RELOAD,
        )?;
        config.abuse_log = env
            .get("SID_RELAY_ABUSE_LOG")
            .map_or(config.abuse_log, PathBuf::from);
        config.trust_proxy_hops =
            env.parse("SID_RELAY_TRUST_PROXY_HOPS", config.trust_proxy_hops)?;
        config.peer_secrets = env.list("SID_RELAY_PEER_SECRETS");
        if config.peer_secrets.iter().any(|secret| secret.len() < 24) {
            return Err(ConfigError::invalid(
                "SID_RELAY_PEER_SECRETS",
                "every secret must be at least 24 characters (use 32 random bytes as hex)",
            ));
        }
        if let Some(text) = env.get("SID_RELAY_UPSTREAM") {
            let mut upstream = parse_upstream(text).ok_or_else(|| {
                ConfigError::invalid(
                    "SID_RELAY_UPSTREAM",
                    "expected host:port, http://host:port or https://host:port",
                )
            })?;
            upstream.token = env.get("SID_RELAY_UPSTREAM_TOKEN").map(str::to_owned);
            if !upstream.tls
                && !is_private_host(&upstream.host)
                && !env.flag("SID_RELAY_UPSTREAM_INSECURE", false)?
            {
                return Err(ConfigError::invalid(
                    "SID_RELAY_UPSTREAM",
                    "a plain (non-TLS) upstream on another network would send the peer secret and every destination in the clear; use https:// or, if that link is private and encrypted some other way, set SID_RELAY_UPSTREAM_INSECURE=true",
                ));
            }
            config.upstream = Some(upstream);
        }
        Ok(config)
    }
}

/// The shortest time between two looks at a file: a smaller one would be a busy loop.
const MIN_RELOAD: Duration = Duration::from_secs(1);

/// A duration setting that may not be below `least`.
fn at_least(
    env: &Env,
    name: &str,
    default: Duration,
    least: Duration,
) -> Result<Duration, ConfigError> {
    let value = env.duration(name, default)?;
    if value < least {
        return Err(ConfigError::invalid(
            name,
            format!("must be at least {}ms", least.as_millis()),
        ));
    }
    Ok(value)
}

/// Whether a host is on this machine or a private network: a loopback, private (RFC 1918, unique
/// local), link-local or shared-address (100.64/10, as overlay networks use) address, or a name
/// that only means something on a private network (`localhost`, a name with no dot such as a
/// container's service name, `*.internal`, `*.lan`, ...).
pub fn is_private_host(host: &str) -> bool {
    match host.parse::<std::net::IpAddr>() {
        Ok(std::net::IpAddr::V4(ip)) => {
            let [a, b, ..] = ip.octets();
            ip.is_loopback()
                || ip.is_private()
                || ip.is_link_local()
                || (a == 100 && b & 0xc0 == 64)
        }
        Ok(std::net::IpAddr::V6(ip)) => {
            ip.is_loopback() || ip.is_unique_local() || ip.is_unicast_link_local()
        }
        Err(_) => is_private_name(&host.to_ascii_lowercase()),
    }
}

fn positive(env: &Env, name: &str, default: usize) -> Result<usize, ConfigError> {
    match env.parse(name, default)? {
        0 => Err(ConfigError::invalid(name, "must be at least 1")),
        value => Ok(value),
    }
}

fn parse_ports(env: &Env, default: Vec<u16>) -> Result<Vec<u16>, ConfigError> {
    let items = env.list("SID_RELAY_ALLOWED_PORTS");
    if items.is_empty() {
        return Ok(default);
    }
    let mut ports = Vec::new();
    for item in items {
        let port: u16 = item.parse().ok().filter(|port| *port != 0).ok_or_else(|| {
            ConfigError::invalid(
                "SID_RELAY_ALLOWED_PORTS",
                "expected a comma-separated list of ports",
            )
        })?;
        if NEVER_PORTS.contains(&port) {
            return Err(ConfigError::invalid(
                "SID_RELAY_ALLOWED_PORTS",
                "mail ports (25, 465, 587, 2525) can never be allowed",
            ));
        }
        ports.push(port);
    }
    Ok(ports)
}

/// `host:port`, `http://host:port` or `https://host:port` (the port is needed; IPv6 in brackets).
pub fn parse_upstream(text: &str) -> Option<UpstreamConfig> {
    let text = text.trim();
    let (tls, rest) = match text.split_once("://") {
        Some((scheme, rest)) if scheme.eq_ignore_ascii_case("https") => (true, rest),
        Some((scheme, rest)) if scheme.eq_ignore_ascii_case("http") => (false, rest),
        Some(_) => return None,
        None => (false, text),
    };
    let rest = rest.trim_end_matches('/');
    let (host, port) = rest.rsplit_once(':')?;
    let host = host
        .strip_prefix('[')
        .and_then(|h| h.strip_suffix(']'))
        .unwrap_or(host);
    let valid_host = !host.is_empty()
        && !host.contains(['/', '@', ' '])
        && (!host.contains(':') || host.parse::<std::net::Ipv6Addr>().is_ok());
    let port: u16 = port.parse().ok().filter(|port| *port != 0)?;
    valid_host.then(|| UpstreamConfig {
        tls,
        host: host.to_owned(),
        port,
        token: None,
    })
}

#[cfg(test)]
mod tests;
