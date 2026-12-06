//! The two-way copy of an open tunnel, with the clocks and limits that bound it.
//!
//! One task per tunnel. It ends when both directions are done, when nothing moved for the idle
//! time, when the tunnel is as old as the lifetime allows, when the account's day is used up, or
//! when the relay has been asked to stop and the drain time is over.

use std::{
    io,
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
    time::{Duration, Instant},
};

use sid_svc::shutdown::Shutdown;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};

use crate::{
    limits::{Charge, TunnelGuard},
    metrics::{Direction, Metrics},
};

/// Anything a tunnel can run over: a TCP stream, or one inside TLS.
pub trait Stream: AsyncRead + AsyncWrite + Unpin + Send {}
impl<T: AsyncRead + AsyncWrite + Unpin + Send> Stream for T {}
pub type BoxedStream = Box<dyn Stream>;

/// How much is read and written at a time.
const CHUNK: usize = 16 * 1024;

/// What a tunnel needs to know besides its two ends.
pub struct TunnelContext {
    pub guard: TunnelGuard,
    pub metrics: Arc<Metrics>,
    pub idle: Duration,
    pub lifetime: Duration,
    pub shutdown: Shutdown,
    pub drain: Duration,
}

/// When something last moved, for the idle clock.
pub(crate) struct Activity {
    start: Instant,
    last_ms: AtomicU64,
}

impl Activity {
    pub(crate) fn new() -> Self {
        Self {
            start: Instant::now(),
            last_ms: AtomicU64::new(0),
        }
    }

    pub(crate) fn touch(&self) {
        let ms = u64::try_from(self.start.elapsed().as_millis()).unwrap_or(u64::MAX);
        self.last_ms.store(ms, Ordering::Relaxed);
    }

    /// Resolves when nothing has moved for `limit`.
    pub(crate) async fn idle(&self, limit: Duration) {
        loop {
            let last = Duration::from_millis(self.last_ms.load(Ordering::Relaxed));
            let deadline = self.start + last + limit;
            let now = Instant::now();
            if now >= deadline {
                return;
            }
            tokio::time::sleep(deadline - now).await;
        }
    }
}

/// Sends `bytes` on, after paying for them: the account's day, and its share of the bandwidth.
/// Fails when the day's allowance is used up or the write fails.
pub(crate) async fn send_charged<W: AsyncWrite + Unpin>(
    to: &mut W,
    bytes: &[u8],
    direction: Direction,
    ctx: &TunnelContext,
    activity: &Activity,
) -> io::Result<()> {
    match ctx.guard.charge(bytes.len() as u64, Instant::now()) {
        Charge::DailyCapReached => return Err(io::Error::other("the daily allowance is used up")),
        Charge::Wait(wait) if !wait.is_zero() => tokio::time::sleep(wait).await,
        Charge::Wait(_) => {}
    }
    to.write_all(bytes).await?;
    ctx.metrics.bytes(direction, bytes.len() as u64);
    activity.touch();
    Ok(())
}

/// Copies `from` into `to` until `from` ends, charging what it moves to the account.
pub(crate) async fn copy_half<R, W>(
    mut from: R,
    mut to: W,
    direction: Direction,
    ctx: &TunnelContext,
    activity: &Activity,
) -> io::Result<()>
where
    R: AsyncRead + Unpin,
    W: AsyncWrite + Unpin,
{
    let mut buffer = vec![0u8; CHUNK];
    loop {
        let count = from.read(&mut buffer).await?;
        if count == 0 {
            // The sender is done: pass that on, and let the other direction finish.
            let _ = to.shutdown().await;
            return Ok(());
        }
        activity.touch();
        send_charged(&mut to, &buffer[..count], direction, ctx, activity).await?;
    }
}

/// After a stop was asked for, how long the tunnel still gets.
pub(crate) async fn hard_stop(shutdown: &Shutdown, drain: Duration) {
    shutdown.wait().await;
    tokio::time::sleep(drain).await;
}

/// Carries bytes between `client` and `remote` until the tunnel is over.
pub async fn run(client: BoxedStream, remote: BoxedStream, ctx: TunnelContext) {
    let _open = ctx.metrics.tunnel_open();
    let (client_read, client_write) = tokio::io::split(client);
    let (remote_read, remote_write) = tokio::io::split(remote);
    let activity = Activity::new();
    activity.touch();
    let up = copy_half(client_read, remote_write, Direction::Up, &ctx, &activity);
    let down = copy_half(remote_read, client_write, Direction::Down, &ctx, &activity);
    let both_done = async {
        let _ = tokio::try_join!(up, down);
    };
    tokio::select! {
        () = both_done => {}
        () = activity.idle(ctx.idle) => {}
        () = tokio::time::sleep(ctx.lifetime) => {}
        () = hard_stop(&ctx.shutdown, ctx.drain) => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        auth::Principal,
        limits::{LimitConfig, Limits},
    };

    fn context(limits: &Arc<Limits>, idle: Duration) -> TunnelContext {
        TunnelContext {
            guard: limits
                .open_tunnel(&Principal::Account("a".into()), Instant::now())
                .unwrap(),
            metrics: Arc::new(Metrics::default()),
            idle,
            lifetime: Duration::from_secs(30),
            shutdown: Shutdown::new(),
            drain: Duration::from_millis(100),
        }
    }

    fn limits(rate: u64, daily: u64) -> Arc<Limits> {
        Limits::new(LimitConfig {
            max_per_account: 10,
            max_total: 10,
            rate_bps: rate,
            daily_bytes: daily,
            daily_window: Duration::from_secs(3600),
            max_preauth: 10,
            max_preauth_per_address: 10,
        })
    }

    async fn pair() -> (
        tokio::io::DuplexStream,
        BoxedStream,
        BoxedStream,
        tokio::io::DuplexStream,
    ) {
        let (client_end, relay_client) = tokio::io::duplex(64 * 1024);
        let (relay_remote, remote_end) = tokio::io::duplex(64 * 1024);
        (
            client_end,
            Box::new(relay_client),
            Box::new(relay_remote),
            remote_end,
        )
    }

    #[tokio::test]
    async fn bytes_go_both_ways_and_a_half_close_is_passed_on() {
        let limits = limits(0, 0);
        let ctx = context(&limits, Duration::from_secs(5));
        let metrics = Arc::clone(&ctx.metrics);
        let (mut client, relay_client, relay_remote, mut remote) = pair().await;
        let task = tokio::spawn(run(relay_client, relay_remote, ctx));

        client.write_all(b"hello remote").await.unwrap();
        let mut buffer = [0u8; 12];
        remote.read_exact(&mut buffer).await.unwrap();
        assert_eq!(&buffer, b"hello remote");
        remote.write_all(b"hello client!").await.unwrap();
        let mut buffer = [0u8; 13];
        client.read_exact(&mut buffer).await.unwrap();
        assert_eq!(&buffer, b"hello client!");

        // The client finishes sending; the remote sees the end but can still answer.
        client.shutdown().await.unwrap();
        let mut rest = Vec::new();
        remote.read_to_end(&mut rest).await.unwrap();
        assert!(rest.is_empty());
        remote.write_all(b"late").await.unwrap();
        remote.shutdown().await.unwrap();
        let mut late = Vec::new();
        client.read_to_end(&mut late).await.unwrap();
        assert_eq!(late, b"late");
        task.await.unwrap();
        assert_eq!(metrics.total_bytes(Direction::Up), 12);
        assert_eq!(metrics.total_bytes(Direction::Down), 13 + 4);
        assert_eq!(metrics.active(), 0);
    }

    #[tokio::test]
    async fn a_tunnel_with_nothing_moving_ends_at_the_idle_time() {
        let limits = limits(0, 0);
        let ctx = context(&limits, Duration::from_millis(150));
        let (_client, relay_client, relay_remote, _remote) = pair().await;
        let started = Instant::now();
        run(relay_client, relay_remote, ctx).await;
        let took = started.elapsed();
        assert!(
            took >= Duration::from_millis(150) && took < Duration::from_secs(3),
            "{took:?}"
        );
    }

    #[tokio::test]
    async fn traffic_keeps_a_tunnel_from_going_idle() {
        let limits = limits(0, 0);
        let ctx = context(&limits, Duration::from_millis(300));
        let (mut client, relay_client, relay_remote, mut remote) = pair().await;
        let task = tokio::spawn(run(relay_client, relay_remote, ctx));
        for _ in 0..5 {
            tokio::time::sleep(Duration::from_millis(120)).await;
            client.write_all(b"x").await.unwrap();
            let mut byte = [0u8; 1];
            remote.read_exact(&mut byte).await.unwrap();
        }
        assert!(!task.is_finished());
        task.abort();
    }

    #[tokio::test]
    async fn the_daily_allowance_ends_a_tunnel() {
        let limits = limits(0, 1000);
        let ctx = context(&limits, Duration::from_secs(5));
        let (mut client, relay_client, relay_remote, mut remote) = pair().await;
        let task = tokio::spawn(run(relay_client, relay_remote, ctx));
        client.write_all(&[7u8; 800]).await.unwrap();
        let mut buffer = vec![0u8; 800];
        remote.read_exact(&mut buffer).await.unwrap();
        // The next chunk goes over 1000 bytes: it is not sent and the tunnel ends.
        client.write_all(&[7u8; 800]).await.unwrap();
        tokio::time::timeout(Duration::from_secs(3), task)
            .await
            .unwrap()
            .unwrap();
        let mut rest = Vec::new();
        remote.read_to_end(&mut rest).await.unwrap();
        assert!(rest.is_empty());
    }

    #[tokio::test]
    async fn the_bandwidth_limit_slows_a_tunnel() {
        // 20 000 bytes per second: 30 000 bytes take about half a second beyond the first second's worth.
        let limits = limits(20_000, 0);
        let ctx = context(&limits, Duration::from_secs(5));
        let (mut client, relay_client, relay_remote, mut remote) = pair().await;
        let task = tokio::spawn(run(relay_client, relay_remote, ctx));
        let started = Instant::now();
        client.write_all(&vec![1u8; 30_000]).await.unwrap();
        let mut buffer = vec![0u8; 30_000];
        remote.read_exact(&mut buffer).await.unwrap();
        let took = started.elapsed();
        assert!(took >= Duration::from_millis(400), "{took:?}");
        assert!(took < Duration::from_secs(5), "{took:?}");
        task.abort();
    }

    #[tokio::test]
    async fn a_stop_gives_the_tunnel_its_drain_time_and_no_more() {
        let limits = limits(0, 0);
        let ctx = context(&limits, Duration::from_secs(30));
        let shutdown = ctx.shutdown.clone();
        let (_client, relay_client, relay_remote, _remote) = pair().await;
        let task = tokio::spawn(run(relay_client, relay_remote, ctx));
        tokio::time::sleep(Duration::from_millis(50)).await;
        assert!(!task.is_finished());
        shutdown.trigger();
        tokio::time::sleep(Duration::from_millis(40)).await;
        assert!(!task.is_finished(), "the drain time has not passed");
        tokio::time::timeout(Duration::from_secs(3), task)
            .await
            .unwrap()
            .unwrap();
    }
}
