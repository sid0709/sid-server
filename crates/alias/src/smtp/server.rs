//! The listener: accepting connections and starting sessions.

use super::conn::Conn;
use super::session::run_session;
use super::*;

/// Serves SMTP on `listener` until `shutdown`, then waits a little for sessions to end.
pub async fn serve<H: Handler>(
    listener: TcpListener,
    handler: Arc<H>,
    config: Arc<ServerConfig>,
    shutdown: Shutdown,
) {
    let slots = Arc::new(Semaphore::new(config.max_connections.max(1)));
    let data_slots = Arc::new(Semaphore::new(config.data_slots.max(1)));
    loop {
        let accepted = tokio::select! {
            () = shutdown.wait() => break,
            accepted = listener.accept() => accepted,
        };
        let (stream, addr) = match accepted {
            Ok(pair) => pair,
            Err(_) => {
                // Out of file handles, say: wait rather than spin.
                tokio::time::sleep(Duration::from_millis(100)).await;
                continue;
            }
        };
        let Ok(permit) = Arc::clone(&slots).try_acquire_owned() else {
            // Full: a short refusal, not a queue.
            let mut stream = stream;
            let _ = stream
                .write_all(b"421 4.3.2 Too many connections, try again later\r\n")
                .await;
            continue;
        };
        let (handler, config, shutdown, data_slots) = (
            Arc::clone(&handler),
            Arc::clone(&config),
            shutdown.clone(),
            Arc::clone(&data_slots),
        );
        tokio::spawn(async move {
            let _permit = permit;
            session(stream, addr, handler, config, shutdown, data_slots).await;
        });
    }
    // Let running sessions finish (they see the shutdown at their next command).
    let _ = timeout(
        Duration::from_secs(10),
        slots.acquire_many(u32::try_from(config.max_connections.max(1)).unwrap_or(u32::MAX)),
    )
    .await;
}

async fn session<H: Handler>(
    stream: TcpStream,
    addr: SocketAddr,
    handler: Arc<H>,
    config: Arc<ServerConfig>,
    shutdown: Shutdown,
    data_slots: Arc<Semaphore>,
) {
    let _ = stream.set_nodelay(true);
    let mut conn = Conn::new(Box::new(stream));
    let mut peer = Peer {
        addr,
        tls: false,
        helo: String::new(),
    };
    if let Err(reply) = handler.connect(&peer).await {
        let _ = conn.reply(&reply).await;
        return;
    }
    let _ = run_session(
        &mut conn,
        &mut peer,
        &*handler,
        &config,
        &shutdown,
        &data_slots,
    )
    .await;
    handler.disconnect(&peer);
}
