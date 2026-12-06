//! Configuration from the environment.
//!
//! Every setting is an environment variable (`SID_...`). A variable `NAME_FILE` that points at a
//! file stands for `NAME` with the file's text as its value, so that container secrets (Docker
//! and Kubernetes mount them as files) never need to sit in the process environment.
//!
//! Errors name the variable and never its value: a value may be a secret.

use std::{collections::HashMap, str::FromStr, time::Duration};

use base64::{
    Engine as _,
    engine::general_purpose::{STANDARD, STANDARD_NO_PAD, URL_SAFE, URL_SAFE_NO_PAD},
};

/// Why a setting could not be used.
#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum ConfigError {
    #[error("{0} must be set")]
    Missing(String),
    #[error("{name} is not valid: {reason}")]
    Invalid { name: String, reason: String },
}

impl ConfigError {
    pub fn invalid(name: &str, reason: impl Into<String>) -> Self {
        Self::Invalid {
            name: name.to_owned(),
            reason: reason.into(),
        }
    }
}

/// The longest time span a setting may name.
pub const MAX_SPAN: Duration = Duration::from_secs(10 * 366 * 86_400);

/// A snapshot of the settings, made once at start-up.
#[derive(Clone, Debug, Default)]
pub struct Env {
    vars: HashMap<String, String>,
}

impl Env {
    /// The process environment, with every `NAME_FILE` read.
    pub fn from_process() -> Result<Self, ConfigError> {
        Self::from_pairs(std::env::vars()).and_then(Self::with_files)
    }

    /// Settings from pairs (tests, and the one place that builds a configuration by hand).
    pub fn from_pairs<I, K, V>(pairs: I) -> Result<Self, ConfigError>
    where
        I: IntoIterator<Item = (K, V)>,
        K: Into<String>,
        V: Into<String>,
    {
        Ok(Self {
            vars: pairs
                .into_iter()
                .map(|(key, value)| (key.into(), value.into()))
                .collect(),
        })
    }

    /// Replaces each `SID_*_FILE` by the variable it stands for, unless that is set already.
    fn with_files(mut self) -> Result<Self, ConfigError> {
        let files: Vec<(String, String)> = self
            .vars
            .iter()
            .filter(|(name, _)| name.starts_with("SID_") && name.ends_with("_FILE"))
            .map(|(name, path)| (name.clone(), path.clone()))
            .collect();
        for (name, path) in files {
            let target = name.trim_end_matches("_FILE").to_owned();
            if self.vars.contains_key(&target) || path.trim().is_empty() {
                continue;
            }
            let text = std::fs::read_to_string(path.trim()).map_err(|error| {
                ConfigError::invalid(&name, format!("cannot read the file ({error})"))
            })?;
            self.vars.insert(target, text.trim().to_owned());
        }
        Ok(self)
    }

    /// The value, trimmed. An empty value counts as not set.
    pub fn get(&self, name: &str) -> Option<&str> {
        self.vars
            .get(name)
            .map(|value| value.trim())
            .filter(|value| !value.is_empty())
    }

    pub fn require(&self, name: &str) -> Result<&str, ConfigError> {
        self.get(name)
            .ok_or_else(|| ConfigError::Missing(name.to_owned()))
    }

    pub fn text(&self, name: &str, default: &str) -> String {
        self.get(name).unwrap_or(default).to_owned()
    }

    /// Any value that implements `FromStr` (numbers, socket addresses, ...).
    pub fn parse<T: FromStr>(&self, name: &str, default: T) -> Result<T, ConfigError> {
        match self.get(name) {
            None => Ok(default),
            Some(text) => text
                .parse()
                .map_err(|_| ConfigError::invalid(name, "not in the expected form")),
        }
    }

    /// `true`, `false`, `1`, `0`, `yes`, `no`, `on`, `off`.
    pub fn flag(&self, name: &str, default: bool) -> Result<bool, ConfigError> {
        match self.get(name).map(str::to_ascii_lowercase).as_deref() {
            None => Ok(default),
            Some("1" | "true" | "yes" | "on") => Ok(true),
            Some("0" | "false" | "no" | "off") => Ok(false),
            Some(_) => Err(ConfigError::invalid(name, "expected true or false")),
        }
    }

    /// A size: `25MiB`, `20M`, `1048576`. Units are powers of 1024.
    pub fn bytes(&self, name: &str, default: u64) -> Result<u64, ConfigError> {
        match self.get(name) {
            None => Ok(default),
            Some(text) => parse_bytes(text)
                .ok_or_else(|| ConfigError::invalid(name, "expected a size such as 25MiB")),
        }
    }

    /// A time span: `90d`, `5m`, `30s`, `250ms`, `1h30m`; a bare number is seconds. At most ten
    /// years: a larger value is a typo, and would overflow the clock where it is added to "now".
    pub fn duration(&self, name: &str, default: Duration) -> Result<Duration, ConfigError> {
        match self.get(name) {
            None => Ok(default),
            Some(text) => {
                let span = parse_duration(text).ok_or_else(|| {
                    ConfigError::invalid(name, "expected a duration such as 90d or 30s")
                })?;
                if span > MAX_SPAN {
                    return Err(ConfigError::invalid(name, "longer than ten years"));
                }
                Ok(span)
            }
        }
    }

    /// A comma-separated list; blanks are dropped.
    pub fn list(&self, name: &str) -> Vec<String> {
        self.get(name)
            .map(|text| {
                text.split(',')
                    .map(str::trim)
                    .filter(|item| !item.is_empty())
                    .map(str::to_owned)
                    .collect()
            })
            .unwrap_or_default()
    }

    /// A 32-byte key given as base64.
    pub fn key32(&self, name: &str) -> Result<[u8; 32], ConfigError> {
        decode_key32(self.require(name)?)
            .ok_or_else(|| ConfigError::invalid(name, "expected 32 bytes as base64"))
    }
}

/// 32 bytes from base64 in any of the usual alphabets, with or without padding.
pub fn decode_key32(text: &str) -> Option<[u8; 32]> {
    let text = text.trim();
    [&STANDARD, &STANDARD_NO_PAD, &URL_SAFE, &URL_SAFE_NO_PAD]
        .iter()
        .find_map(|engine| engine.decode(text).ok())
        .and_then(|bytes| bytes.try_into().ok())
}

/// `25MiB`, `25 MiB`, `25M`, `25MB` (all 25 * 1024 * 1024), `512K`, `2G`, or plain bytes.
pub fn parse_bytes(text: &str) -> Option<u64> {
    let text = text.trim();
    let split = text
        .find(|c: char| !c.is_ascii_digit())
        .unwrap_or(text.len());
    if split == 0 {
        return None;
    }
    let (number, unit) = text.split_at(split);
    let number: u64 = number.parse().ok()?;
    let factor: u64 = match unit.trim().to_ascii_lowercase().as_str() {
        "" | "b" => 1,
        "k" | "kb" | "kib" => 1 << 10,
        "m" | "mb" | "mib" => 1 << 20,
        "g" | "gb" | "gib" => 1 << 30,
        "t" | "tb" | "tib" => 1 << 40,
        _ => return None,
    };
    number.checked_mul(factor)
}

/// `90d`, `36h`, `5m`, `30s`, `250ms`, `1h30m`, or a bare number of seconds.
pub fn parse_duration(text: &str) -> Option<Duration> {
    let text = text.trim();
    if text.is_empty() {
        return None;
    }
    if text.chars().all(|c| c.is_ascii_digit()) {
        return text.parse().ok().map(Duration::from_secs);
    }
    let mut total = Duration::ZERO;
    let mut rest = text;
    while !rest.is_empty() {
        let digits = rest.find(|c: char| !c.is_ascii_digit())?;
        if digits == 0 {
            return None;
        }
        let number: u64 = rest[..digits].parse().ok()?;
        rest = &rest[digits..];
        let unit_end = rest
            .find(|c: char| c.is_ascii_digit())
            .unwrap_or(rest.len());
        let part = match rest[..unit_end].trim().to_ascii_lowercase().as_str() {
            "ms" => Duration::from_millis(number),
            "s" => Duration::from_secs(number),
            "m" => Duration::from_secs(number.checked_mul(60)?),
            "h" => Duration::from_secs(number.checked_mul(3600)?),
            "d" => Duration::from_secs(number.checked_mul(86_400)?),
            _ => return None,
        };
        total = total.checked_add(part)?;
        rest = &rest[unit_end..];
    }
    Some(total)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn env(pairs: &[(&str, &str)]) -> Env {
        Env::from_pairs(pairs.iter().copied()).unwrap()
    }

    #[test]
    fn sizes_are_read_in_the_usual_spellings() {
        assert_eq!(parse_bytes("1048576"), Some(1 << 20));
        assert_eq!(parse_bytes("25MiB"), Some(25 << 20));
        assert_eq!(parse_bytes("25 mb"), Some(25 << 20));
        assert_eq!(parse_bytes("20M"), Some(20 << 20));
        assert_eq!(parse_bytes("512k"), Some(512 << 10));
        assert_eq!(parse_bytes("2G"), Some(2 << 30));
        assert_eq!(parse_bytes("0"), Some(0));
        assert_eq!(parse_bytes(""), None);
        assert_eq!(parse_bytes("MiB"), None);
        assert_eq!(parse_bytes("12 parsecs"), None);
        assert_eq!(parse_bytes("-1"), None);
        assert_eq!(parse_bytes("99999999999T"), None);
    }

    #[test]
    fn durations_are_read_in_the_usual_spellings() {
        assert_eq!(parse_duration("30"), Some(Duration::from_secs(30)));
        assert_eq!(parse_duration("30s"), Some(Duration::from_secs(30)));
        assert_eq!(parse_duration("250ms"), Some(Duration::from_millis(250)));
        assert_eq!(parse_duration("5m"), Some(Duration::from_secs(300)));
        assert_eq!(
            parse_duration("90d"),
            Some(Duration::from_secs(90 * 86_400))
        );
        assert_eq!(parse_duration("1h30m"), Some(Duration::from_secs(5400)));
        assert_eq!(parse_duration(""), None);
        assert_eq!(parse_duration("s"), None);
        assert_eq!(parse_duration("5x"), None);
        assert_eq!(parse_duration("5 m"), Some(Duration::from_secs(300)));
    }

    #[test]
    fn a_duration_too_long_to_be_real_is_refused() {
        let env = env(&[
            ("A", "18446744073709551615"),
            ("B", "3650d"),
            ("C", "99999d"),
        ]);
        assert!(env.duration("A", Duration::ZERO).is_err());
        assert!(env.duration("C", Duration::ZERO).is_err());
        assert_eq!(
            env.duration("B", Duration::ZERO),
            Ok(Duration::from_secs(3650 * 86_400))
        );
        let error = env.duration("A", Duration::ZERO).unwrap_err().to_string();
        assert!(
            error.contains('A') && error.contains("ten years"),
            "{error}"
        );
    }

    #[test]
    fn missing_and_invalid_settings_name_the_variable_but_not_the_value() {
        let env = env(&[("SID_N", "secret-looking-text"), ("SID_BLANK", "  ")]);
        assert_eq!(
            env.require("SID_ABSENT"),
            Err(ConfigError::Missing("SID_ABSENT".into()))
        );
        assert_eq!(env.get("SID_BLANK"), None);
        let error = env.parse::<u16>("SID_N", 1).unwrap_err();
        assert!(error.to_string().contains("SID_N"));
        assert!(!error.to_string().contains("secret-looking"));
        assert_eq!(env.parse::<u16>("SID_ABSENT", 7), Ok(7));
    }

    #[test]
    fn flags_and_lists() {
        let env = env(&[
            ("A", "Yes"),
            ("B", "off"),
            ("C", "maybe"),
            ("L", " a, b ,,c "),
        ]);
        assert_eq!(env.flag("A", false), Ok(true));
        assert_eq!(env.flag("B", true), Ok(false));
        assert!(env.flag("C", true).is_err());
        assert_eq!(env.flag("D", true), Ok(true));
        assert_eq!(env.list("L"), ["a", "b", "c"]);
        assert!(env.list("none").is_empty());
    }

    #[test]
    fn keys_are_32_bytes_of_base64() {
        let key = [9u8; 32];
        let good = STANDARD.encode(key);
        let env = env(&[("K", &good), ("SHORT", &STANDARD.encode([1u8; 31]))]);
        assert_eq!(env.key32("K"), Ok(key));
        assert!(env.key32("SHORT").is_err());
        assert!(env.key32("NONE").is_err());
        assert_eq!(decode_key32(&URL_SAFE_NO_PAD.encode(key)), Some(key));
    }

    #[test]
    fn a_file_variable_stands_for_the_variable_it_names() {
        let dir = std::env::temp_dir().join(format!("sid-svc-config-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("secret");
        std::fs::write(&file, "from-file\n").unwrap();
        let env = Env::from_pairs([
            ("SID_X_FILE", file.to_str().unwrap()),
            ("SID_Y_FILE", file.to_str().unwrap()),
            ("SID_Y", "from-env"),
        ])
        .unwrap()
        .with_files()
        .unwrap();
        assert_eq!(env.get("SID_X"), Some("from-file"));
        assert_eq!(env.get("SID_Y"), Some("from-env"));
        let bad = Env::from_pairs([("SID_Z_FILE", dir.join("missing").to_str().unwrap())])
            .unwrap()
            .with_files();
        assert!(bad.is_err());
        std::fs::remove_dir_all(dir).unwrap();
    }
}
