//! `sid-relay`: configured by environment (see `docs/relay.md`), stopped by SIGTERM or SIGINT.

use sid_relay::Config;
use sid_svc::{config::Env, shutdown::Shutdown};

/// `sid-relay healthcheck`: exit status 0 when the relay on this machine answers `/healthz`.
fn healthcheck() -> ! {
    let bind = Env::from_process().and_then(|env| {
        env.parse(
            "SID_RELAY_HTTP_BIND",
            std::net::SocketAddr::from(([127, 0, 0, 1], 8083)),
        )
    });
    let healthy = bind.is_ok_and(sid_relay::healthcheck);
    std::process::exit(if healthy { 0 } else { 1 });
}

#[tokio::main]
async fn main() {
    if std::env::args().nth(1).as_deref() == Some("healthcheck") {
        healthcheck();
    }
    sid_svc::logging::init();
    let config = match Env::from_process().and_then(|env| Config::from_env(&env)) {
        Ok(config) => config,
        Err(error) => {
            eprintln!("sid-relay: {error}");
            std::process::exit(2);
        }
    };
    let shutdown = Shutdown::new();
    shutdown.spawn_signal_listener();
    if let Err(error) = sid_relay::run(config, shutdown).await {
        eprintln!("sid-relay: {error}");
        std::process::exit(1);
    }
}
