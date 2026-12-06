//! Sid's IP-protection relay: an authenticated HTTP forward proxy.
//!
//! A client proves who it is with an access token (scope `relay`) in `Proxy-Authorization`, asks
//! for `CONNECT host:port` (or sends a plain `http://` request), and the relay connects to the
//! destination from its own address and carries the bytes. What it refuses, how it limits and what
//! it can and cannot hide is written down in `docs/relay.md`.

pub mod auth;
pub mod config;
pub mod denylist;
pub mod exchange;
pub mod head;
pub mod limits;
pub mod metrics;
pub mod ops;
pub mod proxy;
pub mod target;
pub mod tls;
pub mod tunnel;
pub mod upstream;

use std::{io, net::SocketAddr, sync::Arc, time::Duration};

use sid_svc::{ip::AddressKeys, shutdown::Shutdown};
use tokio::{
    io::AsyncWriteExt,
    net::{TcpListener, TcpStream},
    task::{JoinHandle, JoinSet},
};

pub use config::Config;

use crate::{
    auth::Authenticator,
    denylist::DenylistFile,
    limits::{LimitConfig, Limits, PreauthPermit, PreauthRefusal},
    metrics::Metrics,
    proxy::Shared,
    target::Policy,
    tls::TlsState,
    tunnel::BoxedStream,
    upstream::UpstreamClient,
};

/// A relay that is running.
pub struct Relay {
    /// Where the plain proxy listener is.
    pub proxy_addr: SocketAddr,
    /// Where the TLS proxy listener is, if there is one.
    pub tls_addr: Option<SocketAddr>,
    /// Where `/healthz`, `/metrics` and `/abuse` are.
    pub http_addr: SocketAddr,
    pub metrics: Arc<Metrics>,
    tasks: Vec<JoinHandle<()>>,
}

impl Relay {
    /// Binds the listeners and starts serving. Returns once they are bound.
    pub async fn start(config: Config, shutdown: Shutdown) -> io::Result<Self> {
        let metrics = Arc::new(Metrics::default());
        let limits = Limits::new(LimitConfig {
            max_per_account: config.max_conns_per_account,
            max_total: config.max_conns_total,
            rate_bps: config.rate_bps_per_account,
            daily_bytes: config.daily_bytes_per_account,
            daily_window: limits::DAILY_WINDOW,
            max_preauth: config.max_preauth,
            max_preauth_per_address: config.max_preauth_per_address,
        });
        let denylist = Arc::new(DenylistFile::load(config.denylist.clone()));
        let upstream = config
            .upstream
            .clone()
            .map(|upstream| {
                UpstreamClient::new(upstream, config.connect_timeout, &config.extra_roots)
            })
            .transpose()
            .map_err(io::Error::other)?;
        let tls_state = match (&config.tls_bind, &config.tls_cert, &config.tls_key) {
            (Some(_), Some(cert), Some(key)) => Some((
                Arc::new(TlsState::new(
                    tls::build_acceptor(cert, key).map_err(io::Error::other)?,
                )),
                cert.clone(),
                key.clone(),
            )),
            (None, ..) => None,
            _ => {
                return Err(io::Error::other(
                    "a TLS listener needs a certificate and a key",
                ));
            }
        };
        let shared = Arc::new(Shared {
            metrics: Arc::clone(&metrics),
            limits: Arc::clone(&limits),
            auth: Authenticator::new(config.token_auth.clone(), &config.peer_secrets),
            policy: Policy {
                allowed_ports: config.allowed_ports.clone(),
                allow_private: config.allow_private_destinations,
            },
            denylist: Arc::clone(&denylist),
            shutdown: shutdown.clone(),
            upstream,
            resolver: config.resolver.clone(),
            lookups: Arc::new(tokio::sync::Semaphore::new(config.max_lookups)),
            keys: AddressKeys::new(),
            header_timeout: config.header_timeout,
            connect_timeout: config.connect_timeout,
            idle_timeout: config.idle_timeout,
            max_lifetime: config.max_lifetime,
            drain: config.drain,
        });

        // Everything is bound before anything is started, so that a failure leaves nothing behind.
        let proxy_listener = TcpListener::bind(config.bind).await?;
        let proxy_addr = proxy_listener.local_addr()?;
        let tls_listener = match (&tls_state, config.tls_bind) {
            (Some(_), Some(bind)) => Some(TcpListener::bind(bind).await?),
            _ => None,
        };
        let tls_addr = tls_listener
            .as_ref()
            .map(TcpListener::local_addr)
            .transpose()?;
        let http_listener = TcpListener::bind(config.http_bind).await?;
        let http_addr = http_listener.local_addr()?;

        let mut tasks = vec![tokio::spawn(accept_loop(
            proxy_listener,
            None,
            Arc::clone(&shared),
        ))];
        if let (Some(listener), Some((state, cert, key))) = (tls_listener, tls_state) {
            tasks.push(tokio::spawn(accept_loop(
                listener,
                Some(Arc::clone(&state)),
                Arc::clone(&shared),
            )));
            tasks.push(tokio::spawn(tls::watch(
                state,
                cert,
                key,
                config.tls_reload,
                shutdown.clone(),
            )));
        }

        let ops_state = Arc::new(ops::OpsState::new(
            Arc::clone(&metrics),
            config.metrics_token.clone(),
            config.trust_proxy_hops,
            config.abuse_log.clone(),
        ));
        let ops_for_sweeping = Arc::clone(&ops_state);
        let ops_shutdown = shutdown.clone();
        let ops_grace = config.drain + Duration::from_secs(5);
        tasks.push(tokio::spawn(async move {
            let serving =
                sid_svc::http::serve(http_listener, ops::router(ops_state), ops_shutdown.clone());
            // A client that holds a request open must not keep the process from stopping.
            let gave_up = async {
                ops_shutdown.wait().await;
                tokio::time::sleep(ops_grace).await;
            };
            tokio::select! {
                result = serving => {
                    if let Err(error) = result {
                        tracing::error!(%error, "the operator HTTP server stopped");
                    }
                }
                () = gave_up => {}
            }
        }));

        tasks.push(tokio::spawn(housekeeping(
            limits,
            denylist,
            ops_for_sweeping,
            config.denylist_reload,
            shutdown,
        )));
        tracing::info!("the relay is listening");
        Ok(Self {
            proxy_addr,
            tls_addr,
            http_addr,
            metrics,
            tasks,
        })
    }

    /// Waits until everything has stopped (after the shutdown signal and the drain time).
    pub async fn finished(self) {
        for task in self.tasks {
            let _ = task.await;
        }
    }
}

/// What `sid-relay healthcheck` does: asks the operator listener of the relay running on this
/// machine for `/healthz`. For container health checks in images that have no curl.
pub fn healthcheck(bind: SocketAddr) -> bool {
    use std::io::{Read, Write};
    let address = if bind.ip().is_unspecified() {
        let local: std::net::IpAddr = if bind.is_ipv6() {
            std::net::Ipv6Addr::LOCALHOST.into()
        } else {
            std::net::Ipv4Addr::LOCALHOST.into()
        };
        SocketAddr::new(local, bind.port())
    } else {
        bind
    };
    let wait = Duration::from_secs(3);
    let Ok(mut stream) = std::net::TcpStream::connect_timeout(&address, wait) else {
        return false;
    };
    let _ = stream.set_read_timeout(Some(wait));
    let _ = stream.set_write_timeout(Some(wait));
    let request = b"GET /healthz HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n";
    if stream.write_all(request).is_err() {
        return false;
    }
    let mut answer = [0u8; 64];
    let mut length = 0;
    while length < answer.len() {
        match stream.read(&mut answer[length..]) {
            Ok(0) | Err(_) => break,
            Ok(count) => length += count,
        }
        if answer[..length].starts_with(b"HTTP/1.1 200") {
            return true;
        }
    }
    answer[..length].starts_with(b"HTTP/1.1 200")
}

/// Runs the relay until `shutdown` fires and the tunnels are done or out of drain time.
pub async fn run(config: Config, shutdown: Shutdown) -> io::Result<()> {
    Relay::start(config, shutdown).await?.finished().await;
    Ok(())
}

/// Takes connections from a listener until the relay is stopped, then waits for them to finish
/// (a tunnel is cut off by its own clock when the drain time is over).
async fn accept_loop(listener: TcpListener, tls: Option<Arc<TlsState>>, shared: Arc<Shared>) {
    let mut connections: JoinSet<()> = JoinSet::new();
    loop {
        tokio::select! {
            () = shared.shutdown.wait() => break,
            accepted = listener.accept() => match accepted {
                Ok((tcp, peer)) => {
                    // The source is known only as a keyed hash, and only while it has a
                    // connection open that has not logged in yet.
                    let source = shared.keys.key(peer.ip());
                    match shared.limits.try_preauth(source) {
                        Ok(permit) => {
                            connections.spawn(serve_connection(tcp, tls.clone(), Arc::clone(&shared), permit));
                        }
                        Err(refusal) => turn_away(tcp, refusal, &shared).await,
                    }
                }
                Err(error) => {
                    // Out of file handles, say: wait rather than spin.
                    tracing::warn!(%error, "accept failed");
                    tokio::time::sleep(Duration::from_millis(100)).await;
                }
            },
            Some(_) = connections.join_next(), if !connections.is_empty() => {}
        }
    }
    drop(listener);
    let grace = shared.drain + Duration::from_secs(2);
    let waited = tokio::time::timeout(grace, async {
        while connections.join_next().await.is_some() {}
    })
    .await;
    if waited.is_err() {
        connections.abort_all();
    }
}

/// Too many connections that have not logged in yet: a few bytes of answer, and closed.
async fn turn_away(mut tcp: TcpStream, refusal: PreauthRefusal, shared: &Shared) {
    shared.metrics.outcome(metrics::Outcome::Limit);
    let answer: &[u8] = match refusal {
        PreauthRefusal::Busy => {
            shared.metrics.refused(metrics::Reason::Capacity);
            b"HTTP/1.1 503 Service Unavailable\r\nRetry-After: 5\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
        }
        PreauthRefusal::Source => {
            shared.metrics.refused(metrics::Reason::SourceLimit);
            b"HTTP/1.1 429 Too Many Requests\r\nRetry-After: 1\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
        }
    };
    let _ = tokio::time::timeout(Duration::from_secs(1), tcp.write_all(answer)).await;
}

async fn serve_connection(
    tcp: TcpStream,
    tls: Option<Arc<TlsState>>,
    shared: Arc<Shared>,
    permit: PreauthPermit,
) {
    let _ = tcp.set_nodelay(true);
    let stream: BoxedStream = match tls {
        None => Box::new(tcp),
        Some(state) => {
            match tokio::time::timeout(shared.header_timeout, state.acceptor().accept(tcp)).await {
                Ok(Ok(secured)) => Box::new(secured),
                // A failed handshake is a client that is not speaking TLS, or does not trust us:
                // nothing to answer.
                _ => return,
            }
        }
    };
    proxy::handle(stream, shared, permit).await;
}

/// The jobs that run now and then: forget idle accounts and addresses that have gone quiet, read
/// the denylist again.
async fn housekeeping(
    limits: Arc<Limits>,
    denylist: Arc<DenylistFile>,
    ops: Arc<ops::OpsState>,
    denylist_every: Duration,
    shutdown: Shutdown,
) {
    let mut sweep = tokio::time::interval(Duration::from_secs(60));
    let mut reload = tokio::time::interval(denylist_every.max(Duration::from_millis(50)));
    loop {
        tokio::select! {
            () = shutdown.wait() => return,
            _ = sweep.tick() => {
                limits.sweep(std::time::Instant::now());
                ops.per_address.sweep();
                ops.global.sweep();
            }
            _ = reload.tick() => { denylist.reload_if_changed(); }
        }
    }
}
