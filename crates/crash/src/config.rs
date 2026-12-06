//! The service's settings, read from the environment (`SID_CRASH_*`, see `docs/crash.md`).

use std::{fmt, net::SocketAddr, path::PathBuf, time::Duration};

use sid_svc::config::{ConfigError, Env};

const KIB: u64 = 1024;
const MIB: u64 = 1024 * KIB;
const GIB: u64 = 1024 * MIB;

/// One ingest key: the label is stored with each report, the key itself never is.
#[derive(Clone)]
pub struct IngestKey {
    pub label: String,
    key: String,
}

impl IngestKey {
    /// Checks the shapes: a label is `[A-Za-z0-9_.-]` (1 to 64 characters), a key is
    /// `[A-Za-z0-9_.~-]` (16 to 128 characters: it travels in a URL, so nothing that needs escaping).
    pub fn new(label: &str, key: &str) -> Result<Self, String> {
        let label_ok = (1..=64).contains(&label.len())
            && label
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'.' | b'-'));
        if !label_ok {
            return Err("a label is 1 to 64 letters, digits, '_', '.' or '-'".into());
        }
        let key_ok = (16..=128).contains(&key.len())
            && key
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'.' | b'~' | b'-'));
        if !key_ok {
            return Err(
                "a key is 16 to 128 characters from letters, digits, '_', '.', '~' and '-'".into(),
            );
        }
        Ok(Self {
            label: label.to_owned(),
            key: key.to_owned(),
        })
    }

    pub fn key(&self) -> &str {
        &self.key
    }
}

impl fmt::Debug for IngestKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("IngestKey")
            .field("label", &self.label)
            .field("key", &"<hidden>")
            .finish()
    }
}

#[derive(Clone)]
pub struct Config {
    pub bind: SocketAddr,
    /// Holds `crash.db`, `dumps/` and `tmp/`.
    pub data_dir: PathBuf,
    pub ingest_keys: Vec<IngestKey>,
    /// Without it the admin API and page answer 404.
    pub admin_token: Option<String>,
    /// The largest minidump accepted, in bytes.
    pub max_dump: u64,
    /// Uploads per client address per `rate_window`.
    pub rate_per_ip: u32,
    /// Uploads from everybody per `rate_window`.
    pub rate_global: u32,
    pub rate_window: Duration,
    /// How many reverse proxies stand in front (see `sid_svc::ip::client_ip`).
    pub trust_proxy_hops: usize,
    pub retention: Duration,
    /// Over this many bytes stored (each distinct dump once, plus every report's annotations and
    /// a fixed charge per report), uploads are refused with 503.
    pub max_storage: u64,
    /// Over this many reports, uploads are refused with 503.
    pub max_reports: u64,
    /// A `minidump-stackwalk` binary, used to group by the top frames when set.
    pub stackwalk: Option<PathBuf>,
    pub max_concurrent_uploads: usize,
    /// How many uploads one client may have running at once (so that a slow client cannot hold
    /// every place).
    pub max_uploads_per_client: u32,
    /// An upload that pauses longer than this between two pieces of its body is dropped.
    /// Not an environment setting: tests shorten it.
    pub body_idle_timeout: Duration,
    /// The longest an upload may take in all (`SID_CRASH_UPLOAD_TIMEOUT`).
    pub body_total_timeout: Duration,
    /// After `rate_grace`, an upload slower than this many bytes per second is dropped (0 turns
    /// the check off).
    pub min_upload_rate: u64,
    /// How long an upload may be slow before `min_upload_rate` applies. Not an environment
    /// setting: tests shorten it.
    pub rate_grace: Duration,
    /// After a stop is asked for, uploads still running are given this long to finish.
    pub shutdown_grace: Duration,
}

impl fmt::Debug for Config {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Config")
            .field("bind", &self.bind)
            .field("data_dir", &self.data_dir)
            .field("ingest_keys", &self.ingest_keys)
            .field(
                "admin_token",
                &self.admin_token.as_ref().map(|_| "<hidden>"),
            )
            .field("max_dump", &self.max_dump)
            .field("rate_per_ip", &self.rate_per_ip)
            .field("rate_global", &self.rate_global)
            .field("rate_window", &self.rate_window)
            .field("trust_proxy_hops", &self.trust_proxy_hops)
            .field("retention", &self.retention)
            .field("max_storage", &self.max_storage)
            .field("max_reports", &self.max_reports)
            .field("stackwalk", &self.stackwalk)
            .field("max_concurrent_uploads", &self.max_concurrent_uploads)
            .field("max_uploads_per_client", &self.max_uploads_per_client)
            .field("body_idle_timeout", &self.body_idle_timeout)
            .field("body_total_timeout", &self.body_total_timeout)
            .field("min_upload_rate", &self.min_upload_rate)
            .field("rate_grace", &self.rate_grace)
            .field("shutdown_grace", &self.shutdown_grace)
            .finish()
    }
}

impl Config {
    /// The defaults, for a data directory and keys (what tests and `from_env` start from).
    pub fn new(data_dir: PathBuf, ingest_keys: Vec<IngestKey>) -> Self {
        Self {
            bind: SocketAddr::from(([127, 0, 0, 1], 8082)),
            data_dir,
            ingest_keys,
            admin_token: None,
            max_dump: 20 * MIB,
            rate_per_ip: 10,
            rate_global: 2000,
            rate_window: Duration::from_secs(3600),
            trust_proxy_hops: 0,
            retention: Duration::from_secs(90 * 86_400),
            max_storage: 5 * GIB,
            max_reports: 500_000,
            stackwalk: None,
            max_concurrent_uploads: 8,
            max_uploads_per_client: 2,
            body_idle_timeout: Duration::from_secs(30),
            body_total_timeout: Duration::from_secs(120),
            min_upload_rate: 10 * KIB,
            rate_grace: Duration::from_secs(10),
            shutdown_grace: Duration::from_secs(20),
        }
    }

    /// What the body of one upload may be at most: the dump plus room for the annotations.
    pub fn max_body(&self) -> u64 {
        self.max_dump + MIB
    }

    pub fn from_env(env: &Env) -> Result<Self, ConfigError> {
        let mut config = Self::new(PathBuf::from("./data"), Vec::new());
        config.bind = env.parse("SID_CRASH_BIND", config.bind)?;
        config.data_dir = PathBuf::from(env.text("SID_CRASH_DATA_DIR", "./data"));

        let keys = env.list("SID_CRASH_INGEST_KEYS");
        if keys.is_empty() {
            return Err(ConfigError::Missing("SID_CRASH_INGEST_KEYS".into()));
        }
        for item in keys {
            let Some((label, key)) = item.split_once(':') else {
                return Err(ConfigError::invalid(
                    "SID_CRASH_INGEST_KEYS",
                    "expected label:key pairs separated by commas",
                ));
            };
            let key = IngestKey::new(label.trim(), key.trim())
                .map_err(|reason| ConfigError::invalid("SID_CRASH_INGEST_KEYS", reason))?;
            if config
                .ingest_keys
                .iter()
                .any(|other| other.key() == key.key())
            {
                return Err(ConfigError::invalid(
                    "SID_CRASH_INGEST_KEYS",
                    "two labels share one key",
                ));
            }
            config.ingest_keys.push(key);
        }

        config.admin_token = match env.get("SID_CRASH_ADMIN_TOKEN") {
            None => None,
            Some(token) if token.len() >= 24 => Some(token.to_owned()),
            Some(_) => {
                return Err(ConfigError::invalid(
                    "SID_CRASH_ADMIN_TOKEN",
                    "must be at least 24 characters",
                ));
            }
        };

        config.max_dump = env.bytes("SID_CRASH_MAX_DUMP", config.max_dump)?;
        if config.max_dump < KIB {
            return Err(ConfigError::invalid("SID_CRASH_MAX_DUMP", "at least 1KiB"));
        }
        config.rate_per_ip = env.parse("SID_CRASH_RATE_PER_IP", config.rate_per_ip)?;
        config.rate_global = env.parse("SID_CRASH_RATE_GLOBAL", config.rate_global)?;
        if config.rate_per_ip == 0 || config.rate_global == 0 {
            return Err(ConfigError::invalid(
                "SID_CRASH_RATE_PER_IP",
                "the rate limits must be at least 1",
            ));
        }
        config.rate_window = env.duration("SID_CRASH_RATE_WINDOW", config.rate_window)?;
        if config.rate_window < Duration::from_secs(1) {
            return Err(ConfigError::invalid(
                "SID_CRASH_RATE_WINDOW",
                "at least one second",
            ));
        }
        config.trust_proxy_hops =
            env.parse("SID_CRASH_TRUST_PROXY_HOPS", config.trust_proxy_hops)?;
        config.retention = env.duration("SID_CRASH_RETENTION", config.retention)?;
        if config.retention < Duration::from_secs(60) {
            return Err(ConfigError::invalid(
                "SID_CRASH_RETENTION",
                "at least one minute",
            ));
        }
        config.max_storage = env.bytes("SID_CRASH_MAX_STORAGE", config.max_storage)?;
        if config.max_storage < config.max_dump {
            return Err(ConfigError::invalid(
                "SID_CRASH_MAX_STORAGE",
                "must hold at least one dump of SID_CRASH_MAX_DUMP",
            ));
        }
        config.max_reports = env.parse("SID_CRASH_MAX_REPORTS", config.max_reports)?;
        if config.max_reports == 0 {
            return Err(ConfigError::invalid("SID_CRASH_MAX_REPORTS", "at least 1"));
        }
        config.body_total_timeout =
            env.duration("SID_CRASH_UPLOAD_TIMEOUT", config.body_total_timeout)?;
        if config.body_total_timeout < Duration::from_secs(5) {
            return Err(ConfigError::invalid(
                "SID_CRASH_UPLOAD_TIMEOUT",
                "at least five seconds",
            ));
        }
        config.min_upload_rate = env.bytes("SID_CRASH_MIN_UPLOAD_RATE", config.min_upload_rate)?;
        config.stackwalk = env.get("SID_CRASH_STACKWALK").map(PathBuf::from);
        config.max_concurrent_uploads = env.parse(
            "SID_CRASH_MAX_CONCURRENT_UPLOADS",
            config.max_concurrent_uploads,
        )?;
        if config.max_concurrent_uploads == 0 {
            return Err(ConfigError::invalid(
                "SID_CRASH_MAX_CONCURRENT_UPLOADS",
                "at least 1",
            ));
        }
        config.max_uploads_per_client = env.parse(
            "SID_CRASH_MAX_UPLOADS_PER_CLIENT",
            config.max_uploads_per_client,
        )?;
        if config.max_uploads_per_client == 0 {
            return Err(ConfigError::invalid(
                "SID_CRASH_MAX_UPLOADS_PER_CLIENT",
                "at least 1",
            ));
        }
        Ok(config)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const KEY: &str = "sidmac-0123456789abcdef";

    fn env(pairs: &[(&str, &str)]) -> Env {
        Env::from_pairs(pairs.iter().copied()).unwrap()
    }

    #[test]
    fn defaults_are_the_documented_ones() {
        let config =
            Config::from_env(&env(&[("SID_CRASH_INGEST_KEYS", &format!("macos:{KEY}"))])).unwrap();
        assert_eq!(config.bind.to_string(), "127.0.0.1:8082");
        assert_eq!(config.max_dump, 20 << 20);
        assert_eq!(config.max_body(), 21 << 20);
        assert_eq!(config.rate_per_ip, 10);
        assert_eq!(config.rate_global, 2000);
        assert_eq!(config.retention, Duration::from_secs(90 * 86_400));
        assert_eq!(config.max_storage, 5 << 30);
        assert_eq!(config.max_reports, 500_000);
        assert_eq!(config.body_total_timeout, Duration::from_secs(120));
        assert_eq!(config.min_upload_rate, 10 << 10);
        assert_eq!(config.max_concurrent_uploads, 8);
        assert_eq!(config.max_uploads_per_client, 2);
        assert_eq!(config.trust_proxy_hops, 0);
        assert!(config.admin_token.is_none() && config.stackwalk.is_none());
        assert_eq!(config.ingest_keys[0].label, "macos");
        assert_eq!(config.ingest_keys[0].key(), KEY);
    }

    #[test]
    fn settings_are_read_and_checked() {
        let config = Config::from_env(&env(&[
            ("SID_CRASH_INGEST_KEYS", &format!("a:{KEY}, b:{KEY}x")),
            ("SID_CRASH_ADMIN_TOKEN", "an-admin-token-of-24-chars+"),
            ("SID_CRASH_BIND", "0.0.0.0:9000"),
            ("SID_CRASH_MAX_DUMP", "10MiB"),
            ("SID_CRASH_RETENTION", "30d"),
            ("SID_CRASH_TRUST_PROXY_HOPS", "1"),
            ("SID_CRASH_STACKWALK", "/usr/local/bin/minidump-stackwalk"),
            ("SID_CRASH_MAX_REPORTS", "1000"),
            ("SID_CRASH_UPLOAD_TIMEOUT", "5m"),
            ("SID_CRASH_MIN_UPLOAD_RATE", "64KiB"),
        ]))
        .unwrap();
        assert_eq!(config.max_reports, 1000);
        assert_eq!(config.body_total_timeout, Duration::from_secs(300));
        assert_eq!(config.min_upload_rate, 64 << 10);
        assert_eq!(config.ingest_keys.len(), 2);
        assert_eq!(config.bind.port(), 9000);
        assert_eq!(config.max_dump, 10 << 20);
        assert_eq!(config.retention, Duration::from_secs(30 * 86_400));
        assert_eq!(config.trust_proxy_hops, 1);
        assert!(config.stackwalk.is_some());

        let bad = |pairs: &[(&str, &str)]| Config::from_env(&env(pairs)).unwrap_err().to_string();
        let keys = format!("a:{KEY}");
        assert!(bad(&[]).contains("SID_CRASH_INGEST_KEYS"));
        assert!(bad(&[("SID_CRASH_INGEST_KEYS", "nokey")]).contains("label:key"));
        assert!(bad(&[("SID_CRASH_INGEST_KEYS", "a:short")]).contains("16 to 128"));
        assert!(
            bad(&[("SID_CRASH_INGEST_KEYS", "a:has spaces and is long enough")])
                .contains("16 to 128")
        );
        assert!(
            bad(&[("SID_CRASH_INGEST_KEYS", &format!("a:{KEY},b:{KEY}"))])
                .contains("share one key")
        );
        assert!(
            bad(&[
                ("SID_CRASH_INGEST_KEYS", &keys),
                ("SID_CRASH_ADMIN_TOKEN", "short")
            ])
            .contains("24")
        );
        assert!(
            bad(&[
                ("SID_CRASH_INGEST_KEYS", &keys),
                ("SID_CRASH_MAX_DUMP", "10")
            ])
            .contains("1KiB")
        );
        assert!(
            bad(&[
                ("SID_CRASH_INGEST_KEYS", &keys),
                ("SID_CRASH_RATE_PER_IP", "0")
            ])
            .contains("at least 1")
        );
        assert!(
            bad(&[
                ("SID_CRASH_INGEST_KEYS", &keys),
                ("SID_CRASH_MAX_STORAGE", "1MiB")
            ])
            .contains("MAX_DUMP")
        );
        assert!(
            bad(&[
                ("SID_CRASH_INGEST_KEYS", &keys),
                ("SID_CRASH_MAX_REPORTS", "0")
            ])
            .contains("SID_CRASH_MAX_REPORTS")
        );
        assert!(
            bad(&[
                ("SID_CRASH_INGEST_KEYS", &keys),
                ("SID_CRASH_UPLOAD_TIMEOUT", "1s")
            ])
            .contains("five seconds")
        );
    }

    #[test]
    fn secrets_do_not_show_in_debug_output_or_errors() {
        let config = Config::from_env(&env(&[
            ("SID_CRASH_INGEST_KEYS", &format!("macos:{KEY}")),
            ("SID_CRASH_ADMIN_TOKEN", "an-admin-token-of-24-chars+"),
        ]))
        .unwrap();
        let text = format!("{config:?}");
        assert!(!text.contains(KEY) && !text.contains("an-admin-token"));
        assert!(text.contains("macos"));
        let error = Config::from_env(&env(&[(
            "SID_CRASH_INGEST_KEYS",
            "a:bad key with spaces!!",
        )]))
        .unwrap_err()
        .to_string();
        assert!(!error.contains("bad key"));
    }
}
