//! Settings of the alias service, all from `SID_ALIAS_*` variables (see `docs/alias.md`).

use std::{net::SocketAddr, path::PathBuf, time::Duration};

use sid_svc::{
    config::{ConfigError, Env},
    http::TokenAuth,
};
use sid_token::scope;

/// How the connection to the outbound relay is secured.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OutTls {
    /// Plain SMTP, upgraded with STARTTLS (usually port 587).
    StartTls,
    /// TLS from the first byte (usually port 465).
    Tls,
    /// No TLS: only for a relay on the same host or a private network.
    None,
}

/// The mail server forwarded messages are handed to (Amazon SES, SendGrid, Postfix, any SMTP).
#[derive(Clone, Debug)]
pub struct OutConfig {
    pub host: String,
    pub port: u16,
    pub tls: OutTls,
    pub user: Option<String>,
    pub password: Option<String>,
    pub timeout: Duration,
}

#[derive(Clone)]
pub struct Config {
    /// The domain aliases live at, lowercase (`alias.example.com`).
    pub domain: String,
    /// The name this server gives in its SMTP greeting and in `Received` lines.
    pub hostname: String,
    /// Where the HTTP API is reached from outside, without a trailing slash: confirmation links
    /// start with it.
    pub public_url: String,
    pub http_bind: SocketAddr,
    pub smtp_bind: SocketAddr,
    pub data_dir: PathBuf,
    /// The master secret the encryption and MAC keys are derived from.
    pub master_key: [u8; 32],
    pub token_auth: TokenAuth,
    pub out: OutConfig,
    /// The sender of confirmation messages.
    pub notify_from: String,
    /// Where `postmaster@` and `abuse@` mail goes (nowhere when unset: those are refused).
    pub operator_email: Option<String>,
    pub max_message: u64,
    /// Aliases one account may have at once.
    pub max_aliases: usize,
    /// Messages per alias per hour.
    pub rate_alias: u32,
    /// Messages per account per hour.
    pub rate_account: u32,
    /// Aliases an account may create per hour.
    pub rate_create: u32,
    /// API requests per account per minute.
    pub rate_api: u32,
    /// SMTP connections per client address per minute.
    pub rate_connect: u32,
    /// SMTP connections one client address may have open at once.
    pub max_connections_per_address: usize,
    /// Confirmation messages per hour, all accounts together.
    pub rate_confirm: u32,
    /// Refused recipients per client address per hour before the connection is dropped.
    pub rate_unknown: u32,
    pub trust_proxy_hops: usize,
    pub tls_cert: Option<PathBuf>,
    pub tls_key: Option<PathBuf>,
    pub max_connections: usize,
    pub idle_timeout: Duration,
    pub data_timeout: Duration,
    /// Show the correspondent's address in a rewritten `From` and send replies through the alias.
    pub rewrite_from: bool,
    pub strip_tracking: bool,
    pub replies: bool,
    /// A file of sender addresses and domains refused for everyone.
    pub blocklist: Option<PathBuf>,
    pub admin_token: Option<String>,
    /// Complaints about one alias before it is switched off.
    pub complaint_limit: u32,
    /// Bounces of one alias in a day before it is switched off.
    pub bounce_limit: u32,
}

impl Config {
    pub fn from_env(env: &Env) -> Result<Self, ConfigError> {
        let domain = env.require("SID_ALIAS_DOMAIN")?.to_ascii_lowercase();
        if !valid_domain(&domain) {
            return Err(ConfigError::invalid(
                "SID_ALIAS_DOMAIN",
                "expected a domain name such as alias.example.com",
            ));
        }
        let public_url = env
            .require("SID_ALIAS_PUBLIC_URL")?
            .trim_end_matches('/')
            .to_owned();
        if !(public_url.starts_with("https://") || public_url.starts_with("http://")) {
            return Err(ConfigError::invalid(
                "SID_ALIAS_PUBLIC_URL",
                "expected an http:// or https:// address",
            ));
        }
        let admin_token = env.get("SID_ALIAS_ADMIN_TOKEN").map(str::to_owned);
        if admin_token.as_ref().is_some_and(|token| token.len() < 24) {
            return Err(ConfigError::invalid(
                "SID_ALIAS_ADMIN_TOKEN",
                "must be at least 24 characters",
            ));
        }
        let tls_cert = env.get("SID_ALIAS_SMTP_TLS_CERT").map(PathBuf::from);
        let tls_key = env.get("SID_ALIAS_SMTP_TLS_KEY").map(PathBuf::from);
        if tls_cert.is_some() != tls_key.is_some() {
            return Err(ConfigError::invalid(
                "SID_ALIAS_SMTP_TLS_CERT",
                "set the certificate and the key together",
            ));
        }
        let out_tls = match env.text("SID_ALIAS_OUT_TLS", "starttls").as_str() {
            "starttls" => OutTls::StartTls,
            "tls" => OutTls::Tls,
            "none" => OutTls::None,
            _ => {
                return Err(ConfigError::invalid(
                    "SID_ALIAS_OUT_TLS",
                    "expected starttls, tls or none",
                ));
            }
        };
        let notify_default = format!("no-reply@{domain}");
        let notify_from = env.text("SID_ALIAS_NOTIFY_FROM", &notify_default);
        if !crate::address::valid_address(&notify_from) {
            return Err(ConfigError::invalid(
                "SID_ALIAS_NOTIFY_FROM",
                "expected an email address",
            ));
        }
        let operator_email = env.get("SID_ALIAS_OPERATOR_EMAIL").map(str::to_owned);
        if operator_email
            .as_deref()
            .is_some_and(|address| !crate::address::valid_address(address))
        {
            return Err(ConfigError::invalid(
                "SID_ALIAS_OPERATOR_EMAIL",
                "expected an email address",
            ));
        }
        Ok(Self {
            hostname: env.text("SID_ALIAS_HOSTNAME", &domain),
            domain,
            public_url,
            http_bind: env.parse("SID_ALIAS_HTTP_BIND", ([127, 0, 0, 1], 8081).into())?,
            smtp_bind: env.parse("SID_ALIAS_SMTP_BIND", ([127, 0, 0, 1], 2525).into())?,
            data_dir: PathBuf::from(env.text("SID_ALIAS_DATA_DIR", "./data")),
            master_key: env.key32("SID_ALIAS_KEY")?,
            token_auth: TokenAuth::from_env(env, scope::ALIAS)?,
            out: OutConfig {
                host: env.require("SID_ALIAS_OUT_HOST")?.to_owned(),
                port: env.parse(
                    "SID_ALIAS_OUT_PORT",
                    match out_tls {
                        OutTls::Tls => 465,
                        OutTls::StartTls => 587,
                        OutTls::None => 25,
                    },
                )?,
                tls: out_tls,
                user: env.get("SID_ALIAS_OUT_USER").map(str::to_owned),
                password: env.get("SID_ALIAS_OUT_PASSWORD").map(str::to_owned),
                timeout: env.duration("SID_ALIAS_OUT_TIMEOUT", Duration::from_secs(60))?,
            },
            notify_from,
            operator_email,
            max_message: env.bytes("SID_ALIAS_MAX_MESSAGE", 25 << 20)?,
            max_aliases: env.parse("SID_ALIAS_MAX_ALIASES", 50)?,
            rate_alias: env.parse("SID_ALIAS_RATE_ALIAS", 60)?,
            rate_account: env.parse("SID_ALIAS_RATE_ACCOUNT", 300)?,
            rate_create: env.parse("SID_ALIAS_RATE_CREATE", 30)?,
            rate_api: env.parse("SID_ALIAS_RATE_API", 120)?,
            rate_connect: env.parse("SID_ALIAS_RATE_CONNECT", 30)?,
            max_connections_per_address: env.parse("SID_ALIAS_MAX_CONNECTIONS_PER_ADDRESS", 20)?,
            rate_confirm: env.parse("SID_ALIAS_RATE_CONFIRM", 300)?,
            rate_unknown: env.parse("SID_ALIAS_RATE_UNKNOWN", 20)?,
            trust_proxy_hops: env.parse("SID_ALIAS_TRUST_PROXY_HOPS", 0)?,
            tls_cert,
            tls_key,
            max_connections: env.parse("SID_ALIAS_MAX_CONNECTIONS", 200)?,
            idle_timeout: env.duration("SID_ALIAS_IDLE_TIMEOUT", Duration::from_secs(120))?,
            data_timeout: env.duration("SID_ALIAS_DATA_TIMEOUT", Duration::from_secs(600))?,
            rewrite_from: env.flag("SID_ALIAS_REWRITE_FROM", true)?,
            strip_tracking: env.flag("SID_ALIAS_STRIP_TRACKING", true)?,
            replies: env.flag("SID_ALIAS_REPLIES", true)?,
            blocklist: env.get("SID_ALIAS_BLOCKLIST").map(PathBuf::from),
            admin_token,
            complaint_limit: env.parse("SID_ALIAS_COMPLAINT_LIMIT", 1)?,
            bounce_limit: env.parse("SID_ALIAS_BOUNCE_LIMIT", 5)?,
        })
    }
}

/// A host name: labels of letters, digits and hyphens, at least one dot.
pub fn valid_domain(text: &str) -> bool {
    text.len() <= 253
        && text.contains('.')
        && text.split('.').all(|label| {
            !label.is_empty()
                && label.len() <= 63
                && !label.starts_with('-')
                && !label.ends_with('-')
                && label
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use base64::{Engine as _, engine::general_purpose::STANDARD};

    pub(crate) fn env(extra: &[(&str, &str)]) -> Env {
        let signer = sid_token::Signer::from_seed([5; 32]);
        let mut pairs: Vec<(String, String)> = vec![
            ("SID_ALIAS_DOMAIN".into(), "alias.test".into()),
            (
                "SID_ALIAS_PUBLIC_URL".into(),
                "https://api.alias.test/".into(),
            ),
            ("SID_ALIAS_KEY".into(), STANDARD.encode([7u8; 32])),
            (
                "SID_TOKEN_PUBLIC_KEY".into(),
                STANDARD.encode(signer.public_key()),
            ),
            ("SID_ALIAS_OUT_HOST".into(), "smtp.relay.test".into()),
        ];
        for (key, value) in extra {
            pairs.retain(|(name, _)| name != key);
            pairs.push(((*key).into(), (*value).into()));
        }
        Env::from_pairs(pairs).unwrap()
    }

    #[test]
    fn defaults_are_the_documented_ones() {
        let config = Config::from_env(&env(&[])).unwrap();
        assert_eq!(config.domain, "alias.test");
        assert_eq!(config.public_url, "https://api.alias.test");
        assert_eq!(config.max_message, 25 << 20);
        assert_eq!(config.out.port, 587);
        assert_eq!(config.out.tls, OutTls::StartTls);
        assert_eq!(config.notify_from, "no-reply@alias.test");
        assert!(config.rewrite_from && config.strip_tracking && config.replies);
        assert_eq!(config.complaint_limit, 1);
    }

    #[test]
    fn bad_settings_are_refused_with_the_variable_named() {
        for (name, value) in [
            ("SID_ALIAS_DOMAIN", "not a domain"),
            ("SID_ALIAS_PUBLIC_URL", "ftp://x"),
            ("SID_ALIAS_ADMIN_TOKEN", "short"),
            ("SID_ALIAS_OUT_TLS", "maybe"),
            ("SID_ALIAS_SMTP_TLS_CERT", "/only/the/cert.pem"),
            ("SID_ALIAS_NOTIFY_FROM", "nobody"),
            ("SID_ALIAS_MAX_MESSAGE", "lots"),
        ] {
            let error = Config::from_env(&env(&[(name, value)])).err().unwrap();
            assert!(error.to_string().contains(name), "{name}: {error}");
        }
        assert!(Config::from_env(&env(&[("SID_ALIAS_KEY", "AAAA")])).is_err());
    }

    #[test]
    fn domains_are_checked() {
        assert!(valid_domain("alias.example.com"));
        assert!(!valid_domain("localhost"));
        assert!(!valid_domain("a..b"));
        assert!(!valid_domain("-a.example"));
        assert!(!valid_domain("a b.example"));
    }
}
