//! `sid-server`: `serve` (the default), `keygen`, `backup <file>`, `check`, `version`.

use std::{path::PathBuf, process::ExitCode};

use base64::{Engine as _, engine::general_purpose::STANDARD};
use sid_server::{Config, build_state, config::DatabaseLocation, maintenance, serve, util};
use sid_token::Signer;
use tracing_subscriber::EnvFilter;

const USAGE: &str = "\
sid-server: accounts, end-to-end encrypted sync and send-tab

USAGE:
    sid-server [serve]           run the service (configuration comes from SID_* environment variables)
    sid-server keygen            print a new SID_TOKEN_SEED and the SID_TOKEN_PUBLIC_KEY that checks its tokens
    sid-server backup <file>     write a consistent copy of the database to <file> (the service may keep running)
    sid-server check             read the configuration and open the database, then exit
    sid-server healthcheck [addr] ask a running service on this machine (SID_BIND, or addr) whether it is well; exit 0 if so
    sid-server version
";

fn main() -> ExitCode {
    let mut args = std::env::args().skip(1);
    let command = args.next().unwrap_or_else(|| "serve".into());
    match command.as_str() {
        "keygen" => {
            keygen();
            ExitCode::SUCCESS
        }
        "version" | "--version" | "-V" => {
            println!("sid-server {}", env!("CARGO_PKG_VERSION"));
            ExitCode::SUCCESS
        }
        "help" | "--help" | "-h" => {
            print!("{USAGE}");
            ExitCode::SUCCESS
        }
        "healthcheck" => healthcheck(args.next()),
        "serve" | "backup" | "check" => run(&command, args.next()),
        other => {
            eprintln!("unknown command `{other}`\n\n{USAGE}");
            ExitCode::from(2)
        }
    }
}

fn keygen() {
    let seed = util::random_bytes::<32>();
    let public = Signer::from_seed(seed).public_key();
    println!("SID_TOKEN_SEED={}", STANDARD.encode(seed));
    println!("SID_TOKEN_PUBLIC_KEY={}", STANDARD.encode(public));
    eprintln!(
        "Keep SID_TOKEN_SEED secret (it signs every access token). Give SID_TOKEN_PUBLIC_KEY to the other services."
    );
}

/// A plain HTTP/1.0 request to `/healthz`, for container health checks (no curl in the image).
fn healthcheck(address: Option<String>) -> ExitCode {
    use std::{
        io::{Read, Write},
        net::{SocketAddr, TcpStream},
        time::Duration,
    };
    let address: Option<SocketAddr> = address
        .or_else(|| std::env::var("SID_BIND").ok())
        .unwrap_or_else(|| "127.0.0.1:8787".into())
        .parse()
        .ok();
    let Some(mut address) = address else {
        eprintln!("the address is not host:port");
        return ExitCode::from(2);
    };
    if address.ip().is_unspecified() {
        address.set_ip(std::net::Ipv4Addr::LOCALHOST.into());
    }
    let answer = (|| -> std::io::Result<String> {
        let mut stream = TcpStream::connect_timeout(&address, Duration::from_secs(3))?;
        stream.set_read_timeout(Some(Duration::from_secs(3)))?;
        stream.write_all(b"GET /healthz HTTP/1.0\r\nHost: localhost\r\n\r\n")?;
        let mut text = String::new();
        stream.read_to_string(&mut text)?;
        Ok(text)
    })();
    match answer {
        Ok(text) if text.starts_with("HTTP/1.0 200") || text.starts_with("HTTP/1.1 200") => {
            ExitCode::SUCCESS
        }
        Ok(_) => ExitCode::FAILURE,
        Err(error) => {
            eprintln!("not answering: {error}");
            ExitCode::FAILURE
        }
    }
}

fn run(command: &str, argument: Option<String>) -> ExitCode {
    init_logging();
    let config = match Config::from_env() {
        Ok(config) => config,
        Err(error) => {
            eprintln!("configuration error: {error}");
            return ExitCode::from(2);
        }
    };
    let runtime = match tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
    {
        Ok(runtime) => runtime,
        Err(error) => {
            eprintln!("cannot start the runtime: {error}");
            return ExitCode::FAILURE;
        }
    };
    match runtime.block_on(execute(command, argument, config)) {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("{message}");
            ExitCode::FAILURE
        }
    }
}

async fn execute(command: &str, argument: Option<String>, config: Config) -> Result<(), String> {
    let bind = config.bind;
    let location = config.database.clone();
    let state = build_state(config).map_err(|error| error.to_string())?;
    match command {
        "check" => {
            println!("configuration and database are fine");
            Ok(())
        }
        "backup" => {
            let target = PathBuf::from(argument.ok_or("usage: sid-server backup <file>")?);
            if matches!(location, DatabaseLocation::Memory) {
                return Err("an in-memory database cannot be backed up".into());
            }
            if target.exists() {
                return Err(format!("{} exists already", target.display()));
            }
            state
                .db
                .backup_to(&target)
                .map_err(|error| error.to_string())?;
            println!("wrote {}", target.display());
            Ok(())
        }
        _ => {
            let listener = tokio::net::TcpListener::bind(bind)
                .await
                .map_err(|error| format!("cannot listen on {bind}: {error}"))?;
            tracing::info!(address = %bind, "sid-server is listening");
            tokio::spawn(maintenance::run(state.clone()));
            serve(state, listener)
                .await
                .map_err(|error| error.to_string())?;
            tracing::info!("sid-server stopped");
            Ok(())
        }
    }
}

fn init_logging() {
    let filter = EnvFilter::try_from_env("SID_LOG").unwrap_or_else(|_| EnvFilter::new("info"));
    let builder = tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_target(false);
    if std::env::var("SID_LOG_FORMAT").is_ok_and(|format| format == "json") {
        builder.json().init();
    } else {
        builder.init();
    }
}
