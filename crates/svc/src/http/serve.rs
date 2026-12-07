//! Serving with connection limits and a graceful stop.

use std::{io, net::SocketAddr, sync::Arc, time::Duration};

use axum::Router;
use hyper_util::{
    rt::{TokioExecutor, TokioIo, TokioTimer},
    server::{conn::auto::Builder as AutoBuilder, graceful::GracefulShutdown},
    service::TowerToHyperService,
};
use tokio::sync::Semaphore;
use tower_service::Service as _;

use crate::shutdown::Shutdown;

/// How a server treats connections.
#[derive(Clone, Copy, Debug)]
pub struct ServeOptions {
    /// How long a client may take to send the head of a request. A client that dribbles it out
    /// is cut off (the usual slow-connection attack holds a socket for as long as it is let).
    pub header_timeout: Duration,
    /// Connections open at once; one more is closed at once.
    pub max_connections: usize,
    /// After a stop is asked for, how long requests in flight may take to finish.
    pub drain: Duration,
}

impl Default for ServeOptions {
    fn default() -> Self {
        Self {
            header_timeout: Duration::from_secs(10),
            max_connections: 10_000,
            drain: Duration::from_secs(30),
        }
    }
}

/// Serves `app` on `listener` until `shutdown` fires, letting requests in flight finish.
/// Handlers can read the peer address with `ConnectInfo<SocketAddr>`.
pub async fn serve(
    listener: tokio::net::TcpListener,
    app: Router,
    shutdown: Shutdown,
) -> io::Result<()> {
    serve_with(listener, app, shutdown, ServeOptions::default()).await
}

/// [`serve`] with its limits chosen.
///
/// `axum::serve` sets no timer on its connections, so hyper's header timeout never runs and a
/// client that sends half a request head keeps its socket forever; this loop sets one, and
/// counts connections.
pub async fn serve_with(
    listener: tokio::net::TcpListener,
    app: Router,
    shutdown: Shutdown,
    options: ServeOptions,
) -> io::Result<()> {
    let mut make_service = app.into_make_service_with_connect_info::<SocketAddr>();
    let slots = Arc::new(Semaphore::new(options.max_connections.max(1)));
    let graceful = GracefulShutdown::new();
    loop {
        let accepted = tokio::select! {
            () = shutdown.wait() => break,
            accepted = listener.accept() => accepted,
        };
        let (stream, peer) = match accepted {
            Ok(pair) => pair,
            Err(_) => {
                // Out of file handles, say: wait rather than spin.
                tokio::time::sleep(Duration::from_millis(100)).await;
                continue;
            }
        };
        let Ok(permit) = Arc::clone(&slots).try_acquire_owned() else {
            // Full: refuse by closing, which costs nothing to hold.
            drop(stream);
            continue;
        };
        let _ = stream.set_nodelay(true);
        let service = match make_service.call(peer).await {
            Ok(service) => TowerToHyperService::new(service),
            Err(never) => match never {},
        };
        let mut builder = AutoBuilder::new(TokioExecutor::new());
        builder
            .http1()
            .timer(TokioTimer::new())
            .header_read_timeout(options.header_timeout);
        let connection = graceful.watch(
            builder
                .serve_connection_with_upgrades(TokioIo::new(stream), service)
                .into_owned(),
        );
        tokio::spawn(async move {
            let _permit = permit;
            let _ = connection.await;
        });
    }
    // No new connections; give the requests in flight time to finish.
    let _ = tokio::time::timeout(options.drain, graceful.shutdown()).await;
    Ok(())
}
