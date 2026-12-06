//! One client connection: read the request, check who asks and what for, connect, and hand the
//! two ends to the tunnel.
//!
//! The order matters. Nothing is said about the relay's rules to a client that has not proved who
//! it is, and nothing is looked up or connected before every cheap check has passed.
//!
//! Nothing here logs a destination, an address or an account. Refusals and tunnels are counted by
//! kind and that is all.

use std::{
    net::{SocketAddr, ToSocketAddrs},
    sync::Arc,
    time::Duration,
};

use sid_svc::{shutdown::Shutdown, time::unix_now};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpStream,
    time::{Instant, timeout},
};

use crate::{
    auth::{Authenticator, Denied},
    config::ResolverFn,
    denylist::{Denylist, DenylistFile},
    exchange::{self, Ended},
    head::{Head, HeadError, parse_absolute_uri, read_head, rewrite_for_origin},
    limits::{LimitRefusal, Limits, PreauthPermit},
    metrics::{Metrics, Outcome, Reason},
    target::{Host, Policy, Refusal, Target, parse_authority},
    tunnel::{self, BoxedStream, TunnelContext},
    upstream::{UpstreamClient, UpstreamError},
};

/// What every connection shares.
pub struct Shared {
    pub metrics: Arc<Metrics>,
    pub limits: Arc<Limits>,
    pub auth: Authenticator,
    pub policy: Policy,
    pub denylist: Arc<DenylistFile>,
    pub shutdown: Shutdown,
    pub upstream: Option<UpstreamClient>,
    pub resolver: Option<ResolverFn>,
    /// Name look-ups that may run at once: each holds a blocking thread until the system
    /// resolver has really answered, which a timeout cannot cut short.
    pub lookups: Arc<tokio::sync::Semaphore>,
    /// Turns a peer address into the key the pre-login limit counts by (the address is not kept).
    pub keys: sid_svc::ip::AddressKeys,
    pub header_timeout: Duration,
    pub connect_timeout: Duration,
    pub idle_timeout: Duration,
    pub max_lifetime: Duration,
    pub drain: Duration,
}

/// A refusal, with everything needed to say it and count it.
#[derive(Debug)]
struct Refuse {
    status: u16,
    code: &'static str,
    outcome: Outcome,
    reason: Reason,
    retry_after: Option<u64>,
}

impl Refuse {
    const fn new(status: u16, code: &'static str, outcome: Outcome, reason: Reason) -> Self {
        Self {
            status,
            code,
            outcome,
            reason,
            retry_after: None,
        }
    }

    fn auth() -> Self {
        // The same words for every kind of failure.
        Self::new(
            407,
            "proxy_authentication_required",
            Outcome::Auth,
            Reason::Auth,
        )
    }

    fn from_target(refusal: Refusal) -> Self {
        match refusal {
            Refusal::Syntax(code) => Self::new(400, code, Outcome::BadRequest, Reason::Syntax),
            Refusal::Policy(code) => {
                let reason = match code {
                    "port_not_allowed" => Reason::Port,
                    "name_not_allowed" => Reason::Name,
                    _ => Reason::Address,
                };
                Self::new(403, code, Outcome::Forbidden, reason)
            }
        }
    }

    fn from_limit(refusal: LimitRefusal) -> Self {
        match refusal {
            LimitRefusal::Capacity => Self {
                retry_after: Some(5),
                ..Self::new(503, "relay_busy", Outcome::Limit, Reason::Capacity)
            },
            LimitRefusal::AccountConcurrency => Self {
                retry_after: Some(1),
                ..Self::new(
                    429,
                    "too_many_tunnels",
                    Outcome::Limit,
                    Reason::AccountLimit,
                )
            },
            LimitRefusal::DailyCap { retry_after } => Self {
                retry_after: Some(retry_after),
                ..Self::new(429, "daily_limit_reached", Outcome::Limit, Reason::DailyCap)
            },
        }
    }

    fn from_upstream(error: UpstreamError) -> Self {
        match error {
            UpstreamError::Forbidden => Self::new(
                403,
                "refused_by_egress",
                Outcome::Forbidden,
                Reason::Upstream,
            ),
            UpstreamError::Busy => Self {
                retry_after: Some(5),
                ..Self::new(503, "egress_busy", Outcome::Limit, Reason::Upstream)
            },
            UpstreamError::Credentials => Self::new(
                502,
                "egress_rejected_credentials",
                Outcome::Error,
                Reason::Upstream,
            ),
            UpstreamError::Unreachable | UpstreamError::Protocol | UpstreamError::Failed(_) => {
                Self::new(502, "egress_unreachable", Outcome::Error, Reason::Upstream)
            }
        }
    }
}

fn phrase(status: u16) -> &'static str {
    match status {
        200 => "Connection Established",
        400 => "Bad Request",
        403 => "Forbidden",
        405 => "Method Not Allowed",
        407 => "Proxy Authentication Required",
        408 => "Request Timeout",
        429 => "Too Many Requests",
        431 => "Request Header Fields Too Large",
        502 => "Bad Gateway",
        503 => "Service Unavailable",
        504 => "Gateway Timeout",
        _ => "Error",
    }
}

/// Says no, counts it, and closes without losing what was said to a client that is still
/// sending.
async fn refuse(client: &mut BoxedStream, metrics: &Metrics, refusal: &Refuse) {
    metrics.outcome(refusal.outcome);
    metrics.refused(refusal.reason);
    let body = format!("{}\n", refusal.code);
    let mut text = format!("HTTP/1.1 {} {}\r\n", refusal.status, phrase(refusal.status));
    if refusal.status == 407 {
        text.push_str("Proxy-Authenticate: Bearer realm=\"sid-relay\"\r\n");
        text.push_str("Proxy-Authenticate: Basic realm=\"sid-relay\"\r\n");
    }
    if let Some(seconds) = refusal.retry_after {
        text.push_str(&format!("Retry-After: {seconds}\r\n"));
    }
    text.push_str(&format!(
        "Content-Type: text/plain\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    ));
    let _ = timeout(Duration::from_secs(5), client.write_all(text.as_bytes())).await;
    let _ = timeout(Duration::from_secs(2), client.shutdown()).await;
    // A client that is still sending (a request body) would see the connection reset, and the
    // answer with it, if the socket were closed with unread data in it. Read a little first.
    let mut sink = [0u8; 4096];
    let mut taken = 0usize;
    let _ = timeout(Duration::from_secs(1), async {
        loop {
            match client.read(&mut sink).await {
                Ok(0) | Err(_) => break,
                Ok(count) => {
                    taken += count;
                    if taken > 64 * 1024 {
                        break;
                    }
                }
            }
        }
    })
    .await;
}

/// What is left to do once everything has been checked and the far end is connected.
struct Ready {
    remote: BoxedStream,
    guard: crate::limits::TunnelGuard,
    /// Sent to the client first (the 200 of a CONNECT).
    to_client: Vec<u8>,
    /// Sent to the far end first (a forwarded request, or what the client sent after CONNECT).
    to_remote: Vec<u8>,
    one_shot: bool,
}

/// Serves one accepted connection to its end.
pub async fn handle(mut client: BoxedStream, shared: Arc<Shared>, preauth: PreauthPermit) {
    let head = match read_head(&mut client, shared.header_timeout).await {
        Ok(head) => head,
        Err(HeadError::Closed) => return,
        Err(error) => {
            let refusal = match error {
                HeadError::TooLarge => Refuse::new(
                    431,
                    "request_header_fields_too_large",
                    Outcome::BadRequest,
                    Reason::HeadTooLarge,
                ),
                HeadError::Timeout => Refuse::new(
                    408,
                    "request_timeout",
                    Outcome::BadRequest,
                    Reason::HeadTimeout,
                ),
                _ => Refuse::new(400, "bad_request", Outcome::BadRequest, Reason::Syntax),
            };
            refuse(&mut client, &shared.metrics, &refusal).await;
            return;
        }
    };
    let mut ready = match prepare(head, &shared, preauth).await {
        Ok(ready) => ready,
        Err(refusal) => {
            refuse(&mut client, &shared.metrics, &refusal).await;
            return;
        }
    };
    if !ready.to_client.is_empty() && client.write_all(&ready.to_client).await.is_err() {
        return;
    }
    if !ready.to_remote.is_empty() && ready.remote.write_all(&ready.to_remote).await.is_err() {
        return;
    }
    let context = TunnelContext {
        guard: ready.guard,
        metrics: Arc::clone(&shared.metrics),
        idle: shared.idle_timeout,
        lifetime: shared.max_lifetime,
        shutdown: shared.shutdown.clone(),
        drain: shared.drain,
    };
    if ready.one_shot {
        // A plain request: its answer is read and rewritten (see `exchange`), and it counts as
        // served when the answer's head has been passed on.
        match exchange::run(client, ready.remote, context).await {
            Ended::Served => shared.metrics.outcome(Outcome::Ok),
            Ended::Failed(_) | Ended::Dropped => {
                shared.metrics.outcome(Outcome::Error);
                shared.metrics.refused(Reason::BadResponse);
            }
        }
    } else {
        shared.metrics.outcome(Outcome::Ok);
        tunnel::run(client, ready.remote, context).await;
    }
}

/// Everything between "a head was read" and "the far end is connected".
async fn prepare(head: Head, shared: &Shared, preauth: PreauthPermit) -> Result<Ready, Refuse> {
    // 1. Who is asking. Nothing about the rules is told before this passes.
    let principal = shared
        .auth
        .check(head.header("proxy-authorization"), unix_now())
        .map_err(|denied| match denied {
            Denied::Invalid => Refuse::auth(),
            Denied::WrongScope => {
                Refuse::new(403, "wrong_scope", Outcome::Auth, Reason::WrongScope)
            }
        })?;

    // The client has proved who it is: it no longer counts among the connections that have not
    // logged in yet (it is a tunnel from here on, counted against its account).
    drop(preauth);

    // 2. What kind of request: a tunnel, or a plain request to forward.
    let (target, plain) = if head.method.eq_ignore_ascii_case("CONNECT") {
        (
            parse_authority(&head.target, None).map_err(Refuse::from_target)?,
            None,
        )
    } else if head.target.starts_with('/') || head.target == "*" {
        return Err(Refuse::new(
            400,
            "not_a_proxy_request",
            Outcome::BadRequest,
            Reason::Method,
        ));
    } else if head
        .target
        .get(..7)
        .is_some_and(|scheme| scheme.eq_ignore_ascii_case("http://"))
    {
        if head.header("upgrade").is_some() {
            return Err(Refuse::new(
                400,
                "upgrade_not_supported",
                Outcome::BadRequest,
                Reason::Method,
            ));
        }
        let uri = parse_absolute_uri(&head.target).map_err(Refuse::from_target)?;
        (uri.target.clone(), Some(uri))
    } else {
        return Err(Refuse::new(
            405,
            "method_not_allowed",
            Outcome::BadRequest,
            Reason::Method,
        ));
    };

    // 3. Whether the destination may be reached, as far as it can be told without a look-up.
    shared.policy.check(&target).map_err(Refuse::from_target)?;
    let denylist = shared.denylist.get();
    let listed = match &target.host {
        Host::Name(name) => denylist.matches_name(name),
        Host::Ip(ip) => denylist.matches_ip(*ip),
    };
    if listed {
        return Err(Refuse::new(
            403,
            "destination_denied",
            Outcome::Forbidden,
            Reason::Denylist,
        ));
    }

    // 4. Whether this account may have one more tunnel.
    let guard = shared
        .limits
        .open_tunnel(&principal, std::time::Instant::now())
        .map_err(Refuse::from_limit)?;

    // 5. The far end.
    let remote = match &shared.upstream {
        Some(upstream) => upstream
            .connect(&target)
            .await
            .map_err(Refuse::from_upstream)?,
        None => connect_direct(&target, shared, &denylist).await?,
    };

    // 6. What to say and send first.
    let (to_client, mut to_remote, one_shot) = match &plain {
        None => (
            b"HTTP/1.1 200 Connection Established\r\n\r\n".to_vec(),
            Vec::new(),
            false,
        ),
        Some(uri) => (Vec::new(), rewrite_for_origin(&head, uri), true),
    };
    to_remote.extend_from_slice(&head.rest);
    Ok(Ready {
        remote,
        guard,
        to_client,
        to_remote,
        one_shot,
    })
}

/// Looks the name up here, keeps only the addresses that may be connected to, and connects to
/// one of those. The addresses that were judged are the ones used: the name is never looked up a
/// second time.
async fn connect_direct(
    target: &Target,
    shared: &Shared,
    denylist: &Denylist,
) -> Result<BoxedStream, Refuse> {
    let addresses = match &target.host {
        Host::Ip(ip) => vec![SocketAddr::new(*ip, target.port)],
        Host::Name(name) => resolve(name, target.port, shared).await?,
    };
    let kept: Vec<SocketAddr> = shared
        .policy
        .keep_allowed(addresses)
        .into_iter()
        .filter(|address| !denylist.matches_ip(address.ip()))
        .collect();
    if kept.is_empty() {
        return Err(Refuse::new(
            403,
            "address_not_allowed",
            Outcome::Forbidden,
            Reason::Address,
        ));
    }
    let stream = connect_any(&kept, shared.connect_timeout).await?;
    Ok(Box::new(stream))
}

async fn resolve(name: &str, port: u16, shared: &Shared) -> Result<Vec<SocketAddr>, Refuse> {
    let not_found = || Refuse::new(502, "name_not_found", Outcome::Error, Reason::Unreachable);
    let addresses: Vec<SocketAddr> = if let Some(resolver) = &shared.resolver {
        resolver(name, port)
    } else {
        // The system resolver blocks its thread until it answers, and a timeout only stops the
        // waiting, not the thread. So the number of look-ups in progress is bounded, and the
        // permit travels into the thread: it is given back when the resolver really returns.
        let permit = Arc::clone(&shared.lookups)
            .try_acquire_owned()
            .map_err(|_| Refuse {
                retry_after: Some(1),
                ..Refuse::new(503, "relay_busy", Outcome::Limit, Reason::Capacity)
            })?;
        let name = name.to_owned();
        let lookup = tokio::task::spawn_blocking(move || {
            let _permit = permit;
            (name.as_str(), port)
                .to_socket_addrs()
                .map(Iterator::collect::<Vec<_>>)
        });
        match timeout(shared.connect_timeout, lookup).await {
            Ok(Ok(Ok(found))) => found,
            _ => return Err(not_found()),
        }
    };
    if addresses.is_empty() {
        return Err(not_found());
    }
    Ok(addresses)
}

async fn connect_any(addresses: &[SocketAddr], total: Duration) -> Result<TcpStream, Refuse> {
    let deadline = Instant::now() + total;
    // With several addresses one that does not answer must not use the whole time.
    let per_attempt = if addresses.len() == 1 {
        total
    } else {
        (total / 3).max(Duration::from_millis(500))
    };
    let mut timed_out = false;
    for address in addresses {
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            timed_out = true;
            break;
        }
        match timeout(left.min(per_attempt), TcpStream::connect(address)).await {
            Ok(Ok(stream)) => {
                let _ = stream.set_nodelay(true);
                return Ok(stream);
            }
            Ok(Err(_)) => {}
            Err(_) => timed_out = true,
        }
    }
    Err(if timed_out {
        Refuse::new(504, "connect_timeout", Outcome::Error, Reason::Unreachable)
    } else {
        Refuse::new(502, "unreachable", Outcome::Error, Reason::Unreachable)
    })
}
