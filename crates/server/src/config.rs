//! Configuration, all from the environment (`docs/deploy.md` lists every variable).

use std::{net::SocketAddr, path::PathBuf};

use base64::{
    Engine as _,
    engine::general_purpose::{STANDARD, STANDARD_NO_PAD, URL_SAFE, URL_SAFE_NO_PAD},
};
use zeroize::Zeroizing;

/// What the server does about email verification.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EmailVerification {
    /// No mail is sent; nothing is blocked (development).
    Off,
    /// A mail is sent; nothing is blocked.
    Optional,
    /// Sync and send-tab wait for a verified address.
    Required,
}

impl EmailVerification {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Off => "off",
            Self::Optional => "optional",
            Self::Required => "required",
        }
    }
}

/// Where the database lives.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DatabaseLocation {
    Memory,
    File(PathBuf),
}

/// An SMTP account for verification mail.
#[derive(Clone)]
pub struct SmtpConfig {
    /// `smtps://user:password@host:465` or `smtp://host:587` (STARTTLS).
    pub url: String,
    /// The `From` address.
    pub from: String,
}

impl std::fmt::Debug for SmtpConfig {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SmtpConfig")
            .field("url", &"[redacted]")
            .field("from", &self.from)
            .finish()
    }
}

/// Push notification providers that are configured (APNs sends; FCM is still a stub; see `docs/deploy.md`).
#[derive(Clone, Debug, Default)]
pub struct PushConfig {
    pub apns_key_file: Option<PathBuf>,
    pub apns_key_id: Option<String>,
    pub apns_team_id: Option<String>,
    pub apns_topic: Option<String>,
    pub fcm_credentials_file: Option<PathBuf>,
}

#[derive(Clone)]
pub struct Config {
    pub bind: SocketAddr,
    pub database: DatabaseLocation,
    /// The Ed25519 seed that signs access tokens.
    pub token_seed: Zeroizing<[u8; 32]>,
    /// Whether accounts may keep a copy of their key here, so that new devices need only the sign-in
    /// (`docs/federated-sign-in.md` 4.12).
    pub key_copies: bool,
    /// The public address of the service, for links in mail.
    pub public_url: String,
    pub quota_bytes: u64,
    pub registration_open: bool,
    pub invite_code: Option<String>,
    pub email_verification: EmailVerification,
    pub smtp: Option<SmtpConfig>,
    pub push: PushConfig,
    /// Read the client address from the last `X-Forwarded-For` entry (set when a reverse proxy is in front).
    pub trust_proxy: bool,
    pub access_ttl_seconds: u64,
    pub refresh_ttl_seconds: u64,
    pub refresh_leeway_seconds: u64,
    /// Argon2 parameters handed to new accounts: memory KiB, passes, lanes.
    pub kdf: (u32, u32, u32),
    pub tombstone_days: u64,
    pub inbox_ttl_days: u64,
    pub max_streams_per_account: usize,
    pub max_devices_per_account: usize,
    /// How many password hashes may run at once.
    pub hash_concurrency: usize,
    /// Identity providers (`docs/federated-sign-in.md`): off unless their client ids are set.
    pub oidc: crate::oidc::OidcConfig,
}

#[derive(Debug, thiserror::Error)]
#[error("{0}")]
pub struct ConfigError(pub String);

/// Sid's Sign in with Apple key: the team, the key's id and the file Apple gave, all three or none. The file is read
/// once, at start (it must be readable by the service's user).
fn apple_key(
    team: Option<String>,
    key_id: Option<String>,
    file: Option<String>,
) -> Result<Option<crate::oidc::AppleKeyConfig>, ConfigError> {
    match (team, key_id, file) {
        (None, None, None) => Ok(None),
        (Some(team_id), Some(key_id), Some(file)) => {
            let pem = std::fs::read_to_string(&file)
                .map(zeroize::Zeroizing::new)
                .map_err(|_| invalid("SID_APPLE_KEY_FILE", "cannot be read"))?;
            Ok(Some(crate::oidc::AppleKeyConfig {
                team_id,
                key_id,
                pem,
            }))
        }
        _ => Err(ConfigError(
            "SID_APPLE_TEAM_ID, SID_APPLE_KEY_ID and SID_APPLE_KEY_FILE go together".into(),
        )),
    }
}

fn invalid(name: &str, why: &str) -> ConfigError {
    ConfigError(format!("{name}: {why}"))
}

/// The bytes of a base64 value in any of the usual alphabets.
pub fn decode_base64(text: &str) -> Option<Vec<u8>> {
    let text = text.trim();
    [&STANDARD, &STANDARD_NO_PAD, &URL_SAFE, &URL_SAFE_NO_PAD]
        .iter()
        .find_map(|engine| engine.decode(text).ok())
}

impl Config {
    /// The configuration of the process environment.
    pub fn from_env() -> Result<Self, ConfigError> {
        Self::from_lookup(&|name| std::env::var(name).ok())
    }

    /// The configuration of any key-value source (tests pass a map).
    pub fn from_lookup(get: &dyn Fn(&str) -> Option<String>) -> Result<Self, ConfigError> {
        let text = |name: &str| {
            get(name)
                .map(|value| value.trim().to_owned())
                .filter(|v| !v.is_empty())
        };
        let number = |name: &str, default: u64| -> Result<u64, ConfigError> {
            match text(name) {
                None => Ok(default),
                Some(value) => value.parse().map_err(|_| invalid(name, "not a number")),
            }
        };
        let flag = |name: &str, default: bool| -> Result<bool, ConfigError> {
            match text(name).as_deref() {
                None => Ok(default),
                Some("1" | "true" | "yes" | "on") => Ok(true),
                Some("0" | "false" | "no" | "off") => Ok(false),
                Some(_) => Err(invalid(name, "expected true or false")),
            }
        };

        let bind = text("SID_BIND")
            .unwrap_or_else(|| "127.0.0.1:8787".into())
            .parse()
            .map_err(|_| invalid("SID_BIND", "expected host:port"))?;

        let database = match text("SID_DATABASE_URL") {
            None => DatabaseLocation::File(PathBuf::from("sid.db")),
            Some(url) => parse_database(&url)?,
        };

        let seed = text("SID_TOKEN_SEED").ok_or_else(|| {
            ConfigError(
                "SID_TOKEN_SEED is not set; run `sid-server keygen` and put its output in the environment".into(),
            )
        })?;
        let seed: [u8; 32] = decode_base64(&seed)
            .and_then(|bytes| bytes.try_into().ok())
            .ok_or_else(|| invalid("SID_TOKEN_SEED", "expected base64 of 32 bytes"))?;

        let email_verification = match text("SID_EMAIL_VERIFICATION").as_deref() {
            None | Some("off") => EmailVerification::Off,
            Some("optional") => EmailVerification::Optional,
            Some("required") => EmailVerification::Required,
            Some(_) => {
                return Err(invalid(
                    "SID_EMAIL_VERIFICATION",
                    "expected off, optional or required",
                ));
            }
        };
        let smtp = match (text("SID_SMTP_URL"), text("SID_SMTP_FROM")) {
            (Some(url), Some(from)) => Some(SmtpConfig { url, from }),
            (None, None) => None,
            _ => {
                return Err(invalid(
                    "SID_SMTP_URL",
                    "set it together with SID_SMTP_FROM",
                ));
            }
        };
        if let Some(smtp) = &smtp {
            check_smtp_url(&smtp.url)?;
        }
        if email_verification != EmailVerification::Off && smtp.is_none() {
            return Err(invalid(
                "SID_EMAIL_VERIFICATION",
                "needs SID_SMTP_URL and SID_SMTP_FROM",
            ));
        }

        let registration_open = match text("SID_REGISTRATION").as_deref() {
            None | Some("open") => true,
            Some("closed") => false,
            Some(_) => return Err(invalid("SID_REGISTRATION", "expected open or closed")),
        };

        let kdf = (
            number("SID_KDF_MEMORY_KIB", 65_536)? as u32,
            number("SID_KDF_PASSES", 3)? as u32,
            number("SID_KDF_LANES", 1)? as u32,
        );
        if !(19_456..=1_048_576).contains(&kdf.0)
            || !(2..=12).contains(&kdf.1)
            || !(1..=4).contains(&kdf.2)
        {
            return Err(invalid(
                "SID_KDF_MEMORY_KIB, SID_KDF_PASSES or SID_KDF_LANES",
                "outside the range the protocol allows",
            ));
        }

        let path = |name: &str| text(name).map(PathBuf::from);
        Ok(Self {
            bind,
            database,
            token_seed: Zeroizing::new(seed),
            key_copies: flag("SID_KEY_COPIES", true)?,
            public_url: text("SID_PUBLIC_URL")
                .unwrap_or_else(|| "http://localhost:8787".into())
                .trim_end_matches('/')
                .to_owned(),
            quota_bytes: number("SID_QUOTA_BYTES", 100 * 1024 * 1024)?,
            registration_open,
            invite_code: text("SID_INVITE_CODE"),
            email_verification,
            smtp,
            push: PushConfig {
                apns_key_file: path("SID_APNS_KEY_FILE"),
                apns_key_id: text("SID_APNS_KEY_ID"),
                apns_team_id: text("SID_APNS_TEAM_ID"),
                apns_topic: text("SID_APNS_TOPIC"),
                fcm_credentials_file: path("SID_FCM_CREDENTIALS_FILE"),
            },
            trust_proxy: flag("SID_TRUST_PROXY", false)?,
            access_ttl_seconds: number("SID_ACCESS_TTL_SECONDS", 900)?,
            refresh_ttl_seconds: number("SID_REFRESH_TTL_DAYS", 90)? * 86_400,
            refresh_leeway_seconds: number("SID_REFRESH_LEEWAY_SECONDS", 10)?,
            kdf,
            tombstone_days: number("SID_TOMBSTONE_DAYS", 90)?,
            inbox_ttl_days: number("SID_INBOX_TTL_DAYS", 7)?,
            max_streams_per_account: number("SID_MAX_STREAMS_PER_ACCOUNT", 8)? as usize,
            max_devices_per_account: number("SID_MAX_DEVICES_PER_ACCOUNT", 50)? as usize,
            hash_concurrency: number("SID_HASH_CONCURRENCY", 4)?.max(1) as usize,
            oidc: crate::oidc::OidcConfig {
                google_client_ids: crate::oidc::OidcConfig::parse_ids(
                    text("SID_OIDC_GOOGLE_CLIENT_IDS").as_deref(),
                ),
                apple_client_ids: crate::oidc::OidcConfig::parse_ids(
                    text("SID_OIDC_APPLE_CLIENT_IDS").as_deref(),
                ),
                microsoft_client_ids: crate::oidc::OidcConfig::parse_ids(
                    text("SID_OIDC_MICROSOFT_CLIENT_IDS").as_deref(),
                ),
                apple_key: apple_key(
                    text("SID_APPLE_TEAM_ID"),
                    text("SID_APPLE_KEY_ID"),
                    text("SID_APPLE_KEY_FILE"),
                )?,
                apple_base: None,
                fixed_keys: None,
            },
        })
    }

    /// A configuration for tests: an in-memory database, fast hashing, everything open.
    pub fn for_tests() -> Self {
        let seed = |name: &str| match name {
            "SID_TOKEN_SEED" => Some(STANDARD.encode([42u8; 32])),
            "SID_DATABASE_URL" => Some("sqlite::memory:".into()),
            _ => None,
        };
        Self::from_lookup(&seed).expect("the test configuration is valid")
    }
}

/// A mail account over TLS (`smtps://`, or `smtp://` with `tls=required`), or on this machine. A plain connection to
/// another host would send the SMTP password in the clear.
fn check_smtp_url(url: &str) -> Result<(), ConfigError> {
    let (scheme, rest) = url
        .split_once("://")
        .ok_or_else(|| invalid("SID_SMTP_URL", "expected smtps://user:password@host:465"))?;
    let authority = rest.split(['/', '?']).next().unwrap_or("");
    let host = authority.rsplit('@').next().unwrap_or("");
    let host = host
        .rsplit_once(':')
        .map_or(host, |(name, _)| name)
        .trim_matches(['[', ']']);
    let here = matches!(host, "localhost" | "127.0.0.1" | "::1");
    let tls_required = url.contains("tls=required");
    match scheme {
        "smtps" => Ok(()),
        "smtp" if tls_required || here => Ok(()),
        "smtp" => Err(invalid(
            "SID_SMTP_URL",
            "use smtps:// or smtp://...?tls=required: a plain connection would send the password in the clear",
        )),
        _ => Err(invalid("SID_SMTP_URL", "expected smtps:// or smtp://")),
    }
}

fn parse_database(url: &str) -> Result<DatabaseLocation, ConfigError> {
    if url == "sqlite::memory:" || url == ":memory:" {
        return Ok(DatabaseLocation::Memory);
    }
    let path = url
        .strip_prefix("sqlite://")
        .or_else(|| url.strip_prefix("sqlite:"))
        .unwrap_or(url);
    if path.is_empty() {
        return Err(invalid("SID_DATABASE_URL", "no path"));
    }
    Ok(DatabaseLocation::File(PathBuf::from(path)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    fn config(pairs: &[(&str, &str)]) -> Result<Config, ConfigError> {
        let map: HashMap<String, String> = pairs
            .iter()
            .map(|(key, value)| ((*key).to_owned(), (*value).to_owned()))
            .collect();
        Config::from_lookup(&|name| map.get(name).cloned())
    }

    const SEED: &str = "KioqKioqKioqKioqKioqKioqKioqKioqKioqKioqKio=";

    #[test]
    fn the_seed_is_required_and_checked() {
        assert!(config(&[]).is_err());
        assert!(config(&[("SID_TOKEN_SEED", "not base64!")]).is_err());
        assert!(config(&[("SID_TOKEN_SEED", "AAAA")]).is_err());
        let ok = config(&[("SID_TOKEN_SEED", SEED)]).unwrap();
        assert_eq!(*ok.token_seed, [42u8; 32]);
        assert_eq!(ok.quota_bytes, 100 * 1024 * 1024);
        assert_eq!(ok.refresh_ttl_seconds, 90 * 86_400);
        assert_eq!(ok.database, DatabaseLocation::File("sid.db".into()));
        assert!(ok.oidc.google_client_ids.is_empty());
        let google = config(&[
            ("SID_TOKEN_SEED", SEED),
            ("SID_OIDC_GOOGLE_CLIENT_IDS", "web.apps, ios.apps"),
        ])
        .unwrap();
        assert_eq!(google.oidc.google_client_ids, ["web.apps", "ios.apps"]);
        let apple = config(&[
            ("SID_TOKEN_SEED", SEED),
            ("SID_OIDC_APPLE_CLIENT_IDS", "org.sid.browser"),
        ])
        .unwrap();
        assert_eq!(apple.oidc.apple_client_ids, ["org.sid.browser"]);
        assert!(apple.oidc.apple_key.is_none());
        let microsoft = config(&[
            ("SID_TOKEN_SEED", SEED),
            ("SID_OIDC_MICROSOFT_CLIENT_IDS", "1-2-3"),
        ]);
        assert_eq!(microsoft.unwrap().oidc.microsoft_client_ids, ["1-2-3"]);
        // The key's three settings come together, and its file must be there.
        let half = config(&[
            ("SID_TOKEN_SEED", SEED),
            ("SID_APPLE_TEAM_ID", "TEAM123456"),
        ]);
        assert!(half.is_err());
        let missing = config(&[
            ("SID_TOKEN_SEED", SEED),
            ("SID_APPLE_TEAM_ID", "TEAM123456"),
            ("SID_APPLE_KEY_ID", "KEY1234567"),
            ("SID_APPLE_KEY_FILE", "/nonexistent/AuthKey.p8"),
        ]);
        assert!(missing.is_err());
    }

    #[test]
    fn values_parse_and_bad_ones_are_named() {
        let ok = config(&[
            ("SID_TOKEN_SEED", SEED),
            ("SID_BIND", "0.0.0.0:9000"),
            ("SID_DATABASE_URL", "sqlite:///data/sid.db"),
            ("SID_QUOTA_BYTES", "1000"),
            ("SID_REGISTRATION", "closed"),
            ("SID_TRUST_PROXY", "true"),
        ])
        .unwrap();
        assert_eq!(ok.bind.port(), 9000);
        assert_eq!(ok.database, DatabaseLocation::File("/data/sid.db".into()));
        assert_eq!(ok.quota_bytes, 1000);
        assert!(!ok.registration_open);
        assert!(ok.trust_proxy);
        for (name, value) in [
            ("SID_BIND", "nope"),
            ("SID_QUOTA_BYTES", "lots"),
            ("SID_REGISTRATION", "maybe"),
            ("SID_TRUST_PROXY", "perhaps"),
            ("SID_KDF_MEMORY_KIB", "1"),
            ("SID_EMAIL_VERIFICATION", "sometimes"),
        ] {
            let error = config(&[("SID_TOKEN_SEED", SEED), (name, value)])
                .err()
                .unwrap();
            assert!(error.0.contains(name), "{name}: {error}");
        }
    }

    #[test]
    fn verification_needs_a_mail_account() {
        assert!(
            config(&[
                ("SID_TOKEN_SEED", SEED),
                ("SID_EMAIL_VERIFICATION", "required")
            ])
            .is_err()
        );
        let ok = config(&[
            ("SID_TOKEN_SEED", SEED),
            ("SID_EMAIL_VERIFICATION", "required"),
            ("SID_SMTP_URL", "smtps://u:p@mail.example:465"),
            ("SID_SMTP_FROM", "Sid <no-reply@sid.example>"),
        ])
        .unwrap();
        assert_eq!(ok.email_verification, EmailVerification::Required);
        assert!(!format!("{:?}", ok.smtp).contains("u:p"));
        assert!(config(&[("SID_TOKEN_SEED", SEED), ("SID_SMTP_URL", "smtp://x")]).is_err());
    }

    #[test]
    fn the_mail_account_must_use_tls_unless_it_is_on_this_machine() {
        for good in [
            "smtps://u:p@mail.example:465",
            "smtp://u:p@mail.example:587?tls=required",
            "smtp://127.0.0.1:2525",
            "smtp://localhost",
        ] {
            assert!(check_smtp_url(good).is_ok(), "{good}");
        }
        for bad in [
            "smtp://u:p@mail.example:587",
            "smtp://u:p@mail.example:587?tls=opportunistic",
            "mail.example",
            "http://mail.example",
        ] {
            assert!(check_smtp_url(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn database_urls_are_understood() {
        assert_eq!(
            parse_database("sqlite::memory:").unwrap(),
            DatabaseLocation::Memory
        );
        assert_eq!(
            parse_database("sqlite://rel.db").unwrap(),
            DatabaseLocation::File("rel.db".into())
        );
        assert_eq!(
            parse_database("/var/lib/sid/sid.db").unwrap(),
            DatabaseLocation::File("/var/lib/sid/sid.db".into())
        );
        assert!(parse_database("sqlite://").is_err());
    }

    #[test]
    fn the_test_configuration_is_valid() {
        let config = Config::for_tests();
        assert_eq!(config.database, DatabaseLocation::Memory);
    }
}
