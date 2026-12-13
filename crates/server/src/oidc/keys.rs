//! The providers' signing keys (JSON Web Key Sets), fetched over TLS from the address the provider publishes and kept
//! for as long as its `Cache-Control` allows. A token that names a key the set does not have makes one early fetch
//! (providers rotate keys), at most once a minute.

use std::{collections::HashMap, time::Duration};

use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
use bytes::Bytes;
use http_body_util::{BodyExt as _, Empty, Limited};
use hyper::{Request, StatusCode, header};
use hyper_rustls::{HttpsConnector, HttpsConnectorBuilder};
use hyper_util::{
    client::legacy::{Client, connect::HttpConnector},
    rt::TokioExecutor,
};
use serde::{Deserialize, Serialize};
use tokio::sync::Mutex;

/// The largest key set read.
const MAX_BODY: usize = 256 * 1024;
/// How long a fetch may take.
const FETCH_TIMEOUT: Duration = Duration::from_secs(10);
/// How long a set is kept when the provider says nothing, and the bounds put on what it says.
const DEFAULT_MAX_AGE: u64 = 3600;
const MIN_MAX_AGE: u64 = 300;
const MAX_MAX_AGE: u64 = 86_400;
/// The shortest time between two fetches of one set.
const REFETCH_GAP: u64 = 60;

/// One key of a set (RFC 7517). Only RSA signing keys are used.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
pub struct Jwk {
    pub kty: String,
    #[serde(default)]
    pub kid: Option<String>,
    #[serde(default)]
    pub alg: Option<String>,
    #[serde(default)]
    pub n: Option<String>,
    #[serde(default)]
    pub e: Option<String>,
}

impl Jwk {
    /// The modulus and exponent, big-endian without leading zeros, when this is an RSA key for RS256.
    pub fn rsa(&self) -> Option<(Vec<u8>, Vec<u8>)> {
        if self.kty != "RSA" || self.alg.as_deref().is_some_and(|alg| alg != "RS256") {
            return None;
        }
        let number = |text: &Option<String>| -> Option<Vec<u8>> {
            let bytes = URL_SAFE_NO_PAD.decode(text.as_deref()?).ok()?;
            let start = bytes.iter().position(|byte| *byte != 0)?;
            Some(bytes[start..].to_vec())
        };
        Some((number(&self.n)?, number(&self.e)?))
    }
}

#[derive(Deserialize)]
struct JwkSet {
    keys: Vec<Jwk>,
}

#[derive(Debug, thiserror::Error)]
pub enum KeyError {
    #[error("the provider's keys could not be fetched: {0}")]
    Fetch(String),
}

enum Source {
    Https(Box<Client<HttpsConnector<HttpConnector>, Empty<Bytes>>>),
    /// Tests: the same keys for every address.
    Fixed(Vec<Jwk>),
}

struct Cached {
    keys: Vec<Jwk>,
    fresh_until: u64,
    fetched_at: u64,
}

pub struct KeyCache {
    source: Source,
    sets: Mutex<HashMap<&'static str, Cached>>,
}

impl KeyCache {
    /// A cache that fetches over HTTPS (HTTP/2 or 1.1), checking certificates against the web PKI roots.
    pub fn https() -> Result<Self, KeyError> {
        // ring, as the service's mail and push senders use.
        #[allow(deprecated)]
        let provider = rustls::crypto::ring::default_provider();
        let https = HttpsConnectorBuilder::new()
            .with_provider_and_webpki_roots(provider)
            .map_err(|error| KeyError::Fetch(error.to_string()))?
            .https_only()
            .enable_all_versions()
            .build();
        Ok(Self {
            source: Source::Https(Box::new(Client::builder(TokioExecutor::new()).build(https))),
            sets: Mutex::new(HashMap::new()),
        })
    }

    pub fn fixed(keys: Vec<Jwk>) -> Self {
        Self {
            source: Source::Fixed(keys),
            sets: Mutex::new(HashMap::new()),
        }
    }

    /// The keys of the set at `url` that may have signed a token naming `kid` (every RSA key when it names none).
    pub async fn candidates(
        &self,
        url: &'static str,
        kid: Option<&str>,
        now: u64,
    ) -> Result<Vec<Jwk>, KeyError> {
        let mut sets = self.sets.lock().await;
        let stale = match sets.get(url) {
            None => true,
            Some(set) if set.fresh_until <= now => true,
            Some(set) => {
                kid.is_some_and(|kid| !set.keys.iter().any(|key| key.kid.as_deref() == Some(kid)))
                    && now >= set.fetched_at + REFETCH_GAP
            }
        };
        if stale {
            match self.fetch(url).await {
                Ok((keys, max_age)) => {
                    sets.insert(
                        url,
                        Cached {
                            keys,
                            fresh_until: now + max_age,
                            fetched_at: now,
                        },
                    );
                }
                // Keys fetched earlier still check tokens while the provider cannot be reached.
                Err(error) if sets.contains_key(url) => {
                    tracing::warn!(%error, "keeping the provider's keys fetched earlier");
                }
                Err(error) => return Err(error),
            }
        }
        let set = sets.get(url).map_or(&[][..], |set| set.keys.as_slice());
        Ok(set
            .iter()
            .filter(|key| kid.is_none_or(|kid| key.kid.as_deref() == Some(kid)))
            .cloned()
            .collect())
    }

    async fn fetch(&self, url: &str) -> Result<(Vec<Jwk>, u64), KeyError> {
        let client = match &self.source {
            Source::Fixed(keys) => return Ok((keys.clone(), DEFAULT_MAX_AGE)),
            Source::Https(client) => client,
        };
        let failed = |why: &dyn std::fmt::Display| KeyError::Fetch(why.to_string());
        let request = Request::get(url)
            .header(header::ACCEPT, "application/json")
            .body(Empty::new())
            .map_err(|error| failed(&error))?;
        let response = tokio::time::timeout(FETCH_TIMEOUT, client.request(request))
            .await
            .map_err(|_| failed(&"timed out"))?
            .map_err(|error| failed(&error))?;
        if response.status() != StatusCode::OK {
            return Err(failed(&response.status()));
        }
        let max_age = response
            .headers()
            .get(header::CACHE_CONTROL)
            .and_then(|value| value.to_str().ok())
            .and_then(max_age)
            .unwrap_or(DEFAULT_MAX_AGE)
            .clamp(MIN_MAX_AGE, MAX_MAX_AGE);
        let body = tokio::time::timeout(
            FETCH_TIMEOUT,
            Limited::new(response.into_body(), MAX_BODY).collect(),
        )
        .await
        .map_err(|_| failed(&"timed out"))?
        .map_err(|error| failed(&error))?
        .to_bytes();
        let set: JwkSet = serde_json::from_slice(&body).map_err(|error| failed(&error))?;
        Ok((set.keys, max_age))
    }
}

/// `max-age` of a `Cache-Control` value.
fn max_age(value: &str) -> Option<u64> {
    value.split(',').find_map(|directive| {
        directive
            .trim()
            .strip_prefix("max-age=")
            .and_then(|seconds| seconds.trim().parse().ok())
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::oidc::testing;

    #[test]
    fn rsa_keys_are_read_and_others_ignored() {
        let key = &testing::jwks()[0];
        let (n, e) = key.rsa().unwrap();
        assert_eq!(n.len(), 256);
        assert_eq!(e, vec![1, 0, 1]);
        // A leading zero is dropped, as RSA wants it.
        let padded = Jwk {
            n: Some(URL_SAFE_NO_PAD.encode([&[0u8][..], &n].concat())),
            ..key.clone()
        };
        assert_eq!(padded.rsa().unwrap().0, n);
        let elliptic = Jwk {
            kty: "EC".into(),
            ..key.clone()
        };
        assert!(elliptic.rsa().is_none());
        let other_alg = Jwk {
            alg: Some("RS512".into()),
            ..key.clone()
        };
        assert!(other_alg.rsa().is_none());
    }

    #[test]
    fn cache_control_says_how_long() {
        assert_eq!(
            max_age("public, max-age=19302, must-revalidate"),
            Some(19_302)
        );
        assert_eq!(max_age("no-cache"), None);
    }

    #[tokio::test]
    async fn candidates_follow_the_kid() {
        let cache = KeyCache::fixed(testing::jwks());
        let url = "https://keys.example/certs";
        assert_eq!(
            cache
                .candidates(url, Some(testing::KID), 10)
                .await
                .unwrap()
                .len(),
            1
        );
        assert_eq!(cache.candidates(url, None, 10).await.unwrap().len(), 1);
        assert!(
            cache
                .candidates(url, Some("rotated-away"), 20)
                .await
                .unwrap()
                .is_empty()
        );
    }
}
