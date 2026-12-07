//! The command lines of a session.

/// Commands in one session before it is closed: a client that has more to say connects again
/// (a session that never ends holds a place that others need).
pub(super) const MAX_COMMANDS: u32 = 1000;

/// What a command line asks for.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum Command<'a> {
    Ehlo(&'a str),
    Helo(&'a str),
    Mail(&'a str),
    Rcpt(&'a str),
    Data,
    Rset,
    Noop,
    Quit,
    StartTls,
    Vrfy,
    Help,
    Auth,
    Unknown,
}

pub(super) fn parse_command(line: &str) -> Command<'_> {
    let verb = line.split_ascii_whitespace().next().unwrap_or("");
    let rest = line[verb.len()..].trim();
    match verb.to_ascii_uppercase().as_str() {
        "EHLO" => Command::Ehlo(rest),
        "HELO" => Command::Helo(rest),
        "MAIL" => Command::Mail(rest),
        "RCPT" => Command::Rcpt(rest),
        "DATA" => Command::Data,
        "RSET" => Command::Rset,
        "NOOP" => Command::Noop,
        "QUIT" => Command::Quit,
        "STARTTLS" => Command::StartTls,
        "VRFY" | "EXPN" => Command::Vrfy,
        "HELP" => Command::Help,
        "AUTH" => Command::Auth,
        _ => Command::Unknown,
    }
}
