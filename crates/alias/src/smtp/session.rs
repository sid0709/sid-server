//! One session: the command loop from the greeting to the end.

use super::command::{Command, MAX_COMMANDS, parse_command};
use super::conn::{Conn, Stop};
use super::data::{Data, read_data};
use super::*;

pub(super) async fn run_session<H: Handler>(
    conn: &mut Conn,
    peer: &mut Peer,
    handler: &H,
    config: &ServerConfig,
    shutdown: &Shutdown,
    data_slots: &Arc<Semaphore>,
) -> Result<(), Stop> {
    conn.reply(&Reply::new(220, format!("{} ESMTP ready", config.hostname)))
        .await?;
    let mut greeted = false;
    let mut tx: Option<Transaction> = None;
    let mut errors = 0u32;
    let mut commands = 0u32;
    loop {
        let line = tokio::select! {
            () = shutdown.wait() => {
                conn.reply(&Reply::new(421, "4.3.2 Service shutting down")).await?;
                return Err(Stop::Shutdown);
            }
            line = conn.read_line(config.idle_timeout, 4096) => line,
        };
        let line = match line {
            Ok(line) => line,
            Err(Stop::TooLong) => {
                conn.reply(&Reply::new(500, "5.5.2 Line too long")).await?;
                return Err(Stop::TooLong);
            }
            Err(Stop::Timeout) => {
                let _ = conn.reply(&Reply::new(421, "4.4.2 Timeout, closing")).await;
                return Err(Stop::Timeout);
            }
            Err(other) => return Err(other),
        };
        commands += 1;
        if commands > MAX_COMMANDS {
            conn.reply(&Reply::new(421, "4.7.0 Too many commands, closing"))
                .await?;
            return Err(Stop::Closed);
        }
        if errors >= config.max_errors {
            conn.reply(&Reply::new(421, "4.7.0 Too many errors, closing"))
                .await?;
            return Err(Stop::Closed);
        }
        match parse_command(&line) {
            Command::Ehlo(name) | Command::Helo(name) => {
                let extended = matches!(parse_command(&line), Command::Ehlo(_));
                if name.is_empty() {
                    errors += 1;
                    conn.reply(&Reply::new(501, "5.5.4 A name is required"))
                        .await?;
                    continue;
                }
                peer.helo = name.chars().take(255).collect();
                greeted = true;
                tx = None;
                if extended {
                    let mut lines = vec![
                        format!("{} greets you", config.hostname),
                        format!("SIZE {}", config.max_size),
                        "8BITMIME".to_owned(),
                        "PIPELINING".to_owned(),
                        "ENHANCEDSTATUSCODES".to_owned(),
                    ];
                    if config.tls.is_some() && !peer.tls {
                        lines.push("STARTTLS".to_owned());
                    }
                    conn.reply_lines(250, &lines).await?;
                } else {
                    conn.reply(&Reply::ok(format!("{} greets you", config.hostname)))
                        .await?;
                }
            }
            Command::StartTls => {
                let Some(state) = config.tls.as_ref().filter(|_| !peer.tls) else {
                    conn.reply(&Reply::new(502, "5.5.1 STARTTLS is not available"))
                        .await?;
                    continue;
                };
                if conn.buffered() {
                    // Bytes the client sent before our answer would be read as if they came
                    // through TLS: a known attack. End the connection.
                    conn.reply(&Reply::new(554, "5.5.0 Unexpected data after STARTTLS"))
                        .await?;
                    return Err(Stop::Closed);
                }
                conn.reply(&Reply::new(220, "2.0.0 Ready to start TLS"))
                    .await?;
                let acceptor = state.acceptor();
                let old = std::mem::replace(
                    &mut conn.io,
                    Box::new(tokio::io::join(tokio::io::empty(), tokio::io::sink())),
                );
                let tls = match timeout(Duration::from_secs(30), acceptor.accept(old)).await {
                    Ok(Ok(stream)) => stream,
                    _ => return Err(Stop::Closed),
                };
                *conn = Conn::new(Box::new(tls));
                peer.tls = true;
                peer.helo.clear();
                greeted = false;
                tx = None;
            }
            Command::Mail(rest) => {
                if !greeted {
                    errors += 1;
                    conn.reply(&Reply::new(503, "5.5.1 Say EHLO first")).await?;
                    continue;
                }
                if tx.is_some() {
                    errors += 1;
                    conn.reply(&Reply::new(503, "5.5.1 A transaction is already open"))
                        .await?;
                    continue;
                }
                let Some(args) =
                    after_keyword(rest, "FROM:").and_then(|path| parse_path(path, true))
                else {
                    errors += 1;
                    conn.reply(&Reply::new(501, "5.5.4 Cannot read the sender address"))
                        .await?;
                    continue;
                };
                let size = args
                    .param("SIZE")
                    .and_then(|value| value.parse::<u64>().ok());
                if args.param("SIZE").is_some() && size.is_none() {
                    errors += 1;
                    conn.reply(&Reply::new(501, "5.5.4 Bad SIZE value")).await?;
                    continue;
                }
                if size.is_some_and(|size| size > config.max_size) {
                    conn.reply(&Reply::new(552, "5.3.4 Message size exceeds the limit"))
                        .await?;
                    continue;
                }
                match handler.mail(peer, &args.address, size).await {
                    Ok(()) => {
                        tx = Some(Transaction {
                            from: args.address,
                            rcpts: Vec::new(),
                        });
                        conn.reply(&Reply::ok("2.1.0 Sender ok")).await?;
                    }
                    Err(reply) => {
                        errors += 1;
                        let close = reply.code == 421;
                        conn.reply(&reply).await?;
                        if close {
                            return Err(Stop::Closed);
                        }
                    }
                }
            }
            Command::Rcpt(rest) => {
                let Some(open) = tx.as_mut() else {
                    errors += 1;
                    conn.reply(&Reply::new(503, "5.5.1 Need MAIL first"))
                        .await?;
                    continue;
                };
                let Some(args) =
                    after_keyword(rest, "TO:").and_then(|path| parse_path(path, false))
                else {
                    errors += 1;
                    conn.reply(&Reply::new(501, "5.5.4 Cannot read the recipient address"))
                        .await?;
                    continue;
                };
                if !open.rcpts.is_empty() {
                    conn.reply(&Reply::new(
                        452,
                        "4.5.3 One recipient per message, send the others separately",
                    ))
                    .await?;
                    continue;
                }
                match handler.rcpt(peer, open, &args.address).await {
                    Ok(()) => {
                        open.rcpts.push(args.address);
                        conn.reply(&Reply::ok("2.1.5 Recipient ok")).await?;
                    }
                    Err(reply) => {
                        errors += 1;
                        let close = reply.code == 421;
                        conn.reply(&reply).await?;
                        if close {
                            return Err(Stop::Closed);
                        }
                    }
                }
            }
            Command::Data => {
                let Some(open) = tx.take() else {
                    errors += 1;
                    conn.reply(&Reply::new(503, "5.5.1 Need MAIL first"))
                        .await?;
                    continue;
                };
                if open.rcpts.is_empty() {
                    errors += 1;
                    tx = Some(open);
                    conn.reply(&Reply::new(554, "5.5.1 No valid recipients"))
                        .await?;
                    continue;
                }
                let Ok(_slot) = Arc::clone(data_slots).try_acquire_owned() else {
                    tx = Some(open);
                    conn.reply(&Reply::new(451, "4.3.2 Busy, try again in a moment"))
                        .await?;
                    continue;
                };
                conn.reply(&Reply::new(354, "End data with <CR><LF>.<CR><LF>"))
                    .await?;
                match read_data(conn, config).await {
                    Ok(Data::Complete(body)) => {
                        let reply = handler.data(peer, open, body).await;
                        conn.reply(&reply).await?;
                    }
                    Ok(Data::TooBig) => {
                        conn.reply(&Reply::new(552, "5.3.4 Message size exceeds the limit"))
                            .await?;
                    }
                    Err(Stop::TooLong) => {
                        let _ = conn
                            .reply(&Reply::new(552, "5.3.4 Message size exceeds the limit"))
                            .await;
                        return Err(Stop::TooLong);
                    }
                    Err(other) => return Err(other),
                }
            }
            Command::Rset => {
                tx = None;
                conn.reply(&Reply::ok("2.0.0 Ok")).await?;
            }
            Command::Noop => conn.reply(&Reply::ok("2.0.0 Ok")).await?,
            Command::Quit => {
                conn.reply(&Reply::new(221, "2.0.0 Bye")).await?;
                return Ok(());
            }
            Command::Vrfy => {
                errors += 1;
                conn.reply(&Reply::new(
                    252,
                    "2.5.2 Cannot verify, but will try to deliver",
                ))
                .await?;
            }
            Command::Help => {
                conn.reply(&Reply::new(214, "2.0.0 See the operator's page"))
                    .await?
            }
            Command::Auth => {
                errors += 1;
                conn.reply(&Reply::new(502, "5.5.1 Authentication is not offered"))
                    .await?;
            }
            Command::Unknown => {
                errors += 1;
                conn.reply(&Reply::new(500, "5.5.2 Command not recognised"))
                    .await?;
            }
        }
    }
}
