//! `sid-alias`: the email-alias service. Settings come from `SID_ALIAS_*` variables (see
//! `docs/alias.md`); `sid-alias --healthcheck` asks a running instance if it is up.

use std::{process::ExitCode, sync::Arc};

use sid_alias::{Config, outbound::SmtpOutbound};
use sid_svc::{config::Env, shutdown::Shutdown};

#[tokio::main]
async fn main() -> ExitCode {
    sid_svc::logging::init();
    let env = match Env::from_process() {
        Ok(env) => env,
        Err(error) => return fail(&error),
    };
    if std::env::args().nth(1).as_deref() == Some("--healthcheck") {
        return healthcheck(&env).await;
    }
    let config = match Config::from_env(&env) {
        Ok(config) => config,
        Err(error) => return fail(&error),
    };
    let outbound = match SmtpOutbound::new(&config.out) {
        Ok(outbound) => Arc::new(outbound),
        Err(error) => return fail(&error),
    };
    let (http_bind, smtp_bind) = (config.http_bind, config.smtp_bind);
    let http = match tokio::net::TcpListener::bind(http_bind).await {
        Ok(listener) => listener,
        Err(error) => return fail(&format!("cannot listen on {http_bind}: {error}")),
    };
    let smtp = match tokio::net::TcpListener::bind(smtp_bind).await {
        Ok(listener) => listener,
        Err(error) => return fail(&format!("cannot listen on {smtp_bind}: {error}")),
    };
    let state = match sid_alias::build_state(config, outbound) {
        Ok(state) => state,
        Err(error) => return fail(&error),
    };
    tracing::info!(http = %http_bind, smtp = %smtp_bind, "listening");
    let shutdown = Shutdown::new();
    shutdown.spawn_signal_listener();
    match sid_alias::serve(state, http, smtp, shutdown).await {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => fail(&error),
    }
}

fn fail(error: &dyn std::fmt::Display) -> ExitCode {
    eprintln!("sid-alias: {error}");
    ExitCode::from(2)
}

/// For a container's health check: `GET /healthz` on the HTTP port, over loopback.
async fn healthcheck(env: &Env) -> ExitCode {
    use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
    let bind = match env.parse(
        "SID_ALIAS_HTTP_BIND",
        std::net::SocketAddr::from(([127, 0, 0, 1], 8081)),
    ) {
        Ok(bind) => bind,
        Err(error) => return fail(&error),
    };
    let address = std::net::SocketAddr::from(([127, 0, 0, 1], bind.port()));
    let check = async {
        let mut stream = tokio::net::TcpStream::connect(address).await.ok()?;
        stream
            .write_all(b"GET /healthz HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n")
            .await
            .ok()?;
        let mut answer = Vec::new();
        stream.take(1024).read_to_end(&mut answer).await.ok()?;
        answer.starts_with(b"HTTP/1.1 200").then_some(())
    };
    match tokio::time::timeout(std::time::Duration::from_secs(5), check).await {
        Ok(Some(())) => ExitCode::SUCCESS,
        _ => ExitCode::FAILURE,
    }
}
