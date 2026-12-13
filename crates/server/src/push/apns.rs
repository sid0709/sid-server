//! Apple's push sender (APNs): HTTP/2 to Apple with the team's provider token. A sent tab makes one alert push whose
//! words are the app's own, named by key, with no content of the tab, plus `content-available` so that iOS may also
//! wake the app to fetch it. A token from a development build belongs to Apple's sandbox: a production push that Apple
//! answers `BadDeviceToken` is tried there once, and such tokens go to the sandbox first from then on.

use std::{
    collections::HashSet,
    sync::{Arc, Mutex},
    time::{SystemTime, UNIX_EPOCH},
};

use bytes::Bytes;
use http_body_util::{BodyExt as _, Full};
use hyper::{Request, StatusCode};
use hyper_rustls::{HttpsConnector, HttpsConnectorBuilder};
use hyper_util::{
    client::legacy::{Client, connect::HttpConnector},
    rt::TokioExecutor,
};

use super::{
    Wake,
    apns_token::{ProviderToken, TokenError},
};
use crate::config::PushConfig;

const PRODUCTION: &str = "api.push.apple.com";
const SANDBOX: &str = "api.sandbox.push.apple.com";
/// What a sent tab's push says. The app's `Localizable.strings` holds the words of both keys (`ios_push_title`,
/// `ios_push_body`); `sid: inbox` tells the app the push is Sid's.
const PAYLOAD: &[u8] = br#"{"aps":{"alert":{"title-loc-key":"ios_push_title","loc-key":"ios_push_body"},"sound":"default","content-available":1,"thread-id":"sid.account"},"sid":"inbox"}"#;
/// What a join request's push says: another device asks for the account key (`docs/federated-sign-in.md` 4.3). The
/// app holds the words of `ios_push_join_title` and `ios_push_join_body`; `sid: join` makes it open the approval.
const JOIN_PAYLOAD: &[u8] = br#"{"aps":{"alert":{"title-loc-key":"ios_push_join_title","loc-key":"ios_push_join_body"},"sound":"default","content-available":1,"thread-id":"sid.account"},"sid":"join"}"#;
/// Several tabs sent before the person looks show as one notification; so do several join requests.
const COLLAPSE_ID: &str = "sid-inbox";
const JOIN_COLLAPSE_ID: &str = "sid-join";
/// What a deletion request's push says: someone asked to delete the account, and this device may confirm or keep it
/// (`docs/federated-sign-in.md` 4.6). The app holds the words of `ios_push_delete_title` and `ios_push_delete_body`.
const DELETION_PAYLOAD: &[u8] = br#"{"aps":{"alert":{"title-loc-key":"ios_push_delete_title","loc-key":"ios_push_delete_body"},"sound":"default","content-available":1,"thread-id":"sid.account"},"sid":"deletion"}"#;
const DELETION_COLLAPSE_ID: &str = "sid-deletion";
/// Apple keeps a push this long for a device that is off (the inbox keeps the tab longer).
const KEEP_SECONDS: u64 = 24 * 60 * 60;
/// Tokens are remembered as sandbox ones up to this many.
const SANDBOX_TOKENS: usize = 10_000;

#[derive(Debug, thiserror::Error)]
pub enum ApnsError {
    #[error("the APNs key file cannot be read: {0}")]
    Read(#[from] std::io::Error),
    #[error(transparent)]
    Key(#[from] TokenError),
}

/// The four settings APNs needs (`SID_APNS_*`), with the key's text.
pub struct ApnsSettings {
    key_pem: String,
    key_id: String,
    team_id: String,
    topic: String,
}

impl ApnsSettings {
    /// None unless all four are set. The key file is read here, at start.
    pub fn from_config(config: &PushConfig) -> Option<Result<Self, ApnsError>> {
        let (file, key_id, team_id, topic) = (
            config.apns_key_file.as_ref()?,
            config.apns_key_id.as_ref()?,
            config.apns_team_id.as_ref()?,
            config.apns_topic.as_ref()?,
        );
        Some(
            std::fs::read_to_string(file)
                .map_err(ApnsError::from)
                .map(|key_pem| Self {
                    key_pem,
                    key_id: key_id.trim().to_owned(),
                    team_id: team_id.trim().to_owned(),
                    topic: topic.trim().to_owned(),
                }),
        )
    }
}

/// What Apple's answer means for this push.
#[derive(Debug, PartialEq, Eq)]
enum Outcome {
    Delivered,
    /// `BadDeviceToken`: the token may be the other environment's (a development build's goes to the sandbox).
    OtherEnvironment,
    /// The provider token expired or was refused: make a new one and try once more.
    RenewToken,
    /// Not sent, for this reason (`Unregistered`: the app was removed; `TooManyRequests`; ...).
    Dropped(String),
}

fn outcome(status: StatusCode, body: &[u8]) -> Outcome {
    if status == StatusCode::OK {
        return Outcome::Delivered;
    }
    let reason = serde_json::from_slice::<serde_json::Value>(body)
        .ok()
        .and_then(|answer| answer.get("reason")?.as_str().map(str::to_owned))
        .unwrap_or_else(|| status.as_u16().to_string());
    match reason.as_str() {
        "BadDeviceToken" => Outcome::OtherEnvironment,
        "ExpiredProviderToken" | "InvalidProviderToken" => Outcome::RenewToken,
        _ => Outcome::Dropped(reason),
    }
}

/// An APNs device token: hex, as the app sends it (32 bytes today; Apple may lengthen it).
fn valid_device_token(token: &str) -> bool {
    !token.is_empty() && token.len() <= 200 && token.bytes().all(|b| b.is_ascii_hexdigit())
}

fn request(
    device: &str,
    sandbox: bool,
    jwt: &str,
    topic: &str,
    now: u64,
    reason: Wake,
) -> Request<Full<Bytes>> {
    let host = if sandbox { SANDBOX } else { PRODUCTION };
    let (payload, collapse) = match reason {
        Wake::Inbox => (PAYLOAD, COLLAPSE_ID),
        Wake::Join => (JOIN_PAYLOAD, JOIN_COLLAPSE_ID),
        Wake::Deletion => (DELETION_PAYLOAD, DELETION_COLLAPSE_ID),
    };
    Request::post(format!("https://{host}/3/device/{device}"))
        .header("authorization", format!("bearer {jwt}"))
        .header("apns-topic", topic)
        .header("apns-push-type", "alert")
        .header("apns-priority", "10")
        .header("apns-expiration", (now + KEEP_SECONDS).to_string())
        .header("apns-collapse-id", collapse)
        .header("content-type", "application/json")
        .body(Full::new(Bytes::from_static(payload)))
        .expect("a request of fixed parts")
}

pub struct Apns {
    inner: Arc<Inner>,
}

struct Inner {
    client: Client<HttpsConnector<HttpConnector>, Full<Bytes>>,
    token: ProviderToken,
    topic: String,
    sandbox_tokens: Mutex<HashSet<String>>,
}

impl Apns {
    pub fn new(settings: Result<ApnsSettings, ApnsError>) -> Result<Self, ApnsError> {
        let settings = settings?;
        let token =
            ProviderToken::from_pem(&settings.key_pem, &settings.key_id, &settings.team_id)?;
        // ring, the provider the service's mail (lettre) already uses; rustls 0.23.48 marks it deprecated for lacking
        // post-quantum key exchange, which a wake-up with no content does not need.
        #[allow(deprecated)]
        let provider = rustls::crypto::ring::default_provider();
        let https = HttpsConnectorBuilder::new()
            .with_provider_and_webpki_roots(provider)
            .map_err(|error| ApnsError::Read(std::io::Error::other(error)))?
            .https_only()
            .enable_http2()
            .build();
        let client = Client::builder(TokioExecutor::new())
            .http2_only(true)
            .build(https);
        Ok(Self {
            inner: Arc::new(Inner {
                client,
                token,
                topic: settings.topic,
                sandbox_tokens: Mutex::new(HashSet::new()),
            }),
        })
    }

    /// Sends the push in the background; returns at once. Outside a Tokio runtime (never in the service) it does nothing.
    pub fn wake(&self, device: &str, reason: Wake) {
        if !valid_device_token(device) {
            tracing::warn!("push wake-up not sent: the APNs token is not hex");
            return;
        }
        let Ok(runtime) = tokio::runtime::Handle::try_current() else {
            return;
        };
        let (inner, device) = (Arc::clone(&self.inner), device.to_owned());
        runtime.spawn(async move { inner.deliver(&device, reason).await });
    }
}

impl Inner {
    async fn deliver(&self, device: &str, reason: Wake) {
        let mut sandbox = self
            .sandbox_tokens
            .lock()
            .is_ok_and(|known| known.contains(device));
        let (mut switched, mut renewed) = (false, false);
        loop {
            let jwt = match self.token.current() {
                Ok(jwt) => jwt,
                Err(error) => {
                    tracing::error!(%error, "push wake-up not sent: no provider token");
                    return;
                }
            };
            let now = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_or(0, |time| time.as_secs());
            let answer = match self
                .client
                .request(request(device, sandbox, &jwt, &self.topic, now, reason))
                .await
            {
                Ok(response) => {
                    let status = response.status();
                    let body = response
                        .into_body()
                        .collect()
                        .await
                        .map(|body| body.to_bytes());
                    outcome(status, &body.unwrap_or_default())
                }
                Err(error) => {
                    tracing::warn!(%error, "push wake-up not sent: APNs could not be reached");
                    return;
                }
            };
            match answer {
                Outcome::Delivered => {
                    if sandbox {
                        self.remember_sandbox(device);
                    }
                    tracing::info!(kind = "apns", sandbox, "push wake-up sent");
                    return;
                }
                Outcome::OtherEnvironment if !switched => {
                    (sandbox, switched) = (!sandbox, true);
                }
                Outcome::RenewToken if !renewed => {
                    self.token.renew();
                    renewed = true;
                }
                Outcome::OtherEnvironment | Outcome::RenewToken => {
                    tracing::warn!(?answer, "push wake-up not sent: APNs refused it twice");
                    return;
                }
                Outcome::Dropped(reason) => {
                    tracing::warn!(%reason, "push wake-up not sent: APNs refused it");
                    return;
                }
            }
        }
    }

    fn remember_sandbox(&self, device: &str) {
        if let Ok(mut known) = self.sandbox_tokens.lock()
            && known.len() < SANDBOX_TOKENS
        {
            known.insert(device.to_owned());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn apples_answers_are_read() {
        assert_eq!(outcome(StatusCode::OK, b""), Outcome::Delivered);
        let bad = br#"{"reason":"BadDeviceToken"}"#;
        assert_eq!(
            outcome(StatusCode::BAD_REQUEST, bad),
            Outcome::OtherEnvironment
        );
        let expired = br#"{"reason":"ExpiredProviderToken"}"#;
        assert_eq!(outcome(StatusCode::FORBIDDEN, expired), Outcome::RenewToken);
        let gone = br#"{"reason":"Unregistered","timestamp":1}"#;
        assert_eq!(
            outcome(StatusCode::GONE, gone),
            Outcome::Dropped("Unregistered".into())
        );
        assert_eq!(
            outcome(StatusCode::BAD_GATEWAY, b"<html>"),
            Outcome::Dropped("502".into())
        );
    }

    #[test]
    fn a_push_says_nothing_of_the_tab() {
        let push = request("a1b2", false, "jwt", "org.sid.browser", 1_000, Wake::Inbox);
        assert_eq!(push.uri(), "https://api.push.apple.com/3/device/a1b2");
        let header = |name: &str| push.headers()[name].to_str().unwrap().to_owned();
        assert_eq!(header("authorization"), "bearer jwt");
        assert_eq!(header("apns-topic"), "org.sid.browser");
        assert_eq!(header("apns-push-type"), "alert");
        assert_eq!(
            header("apns-expiration"),
            (1_000 + KEEP_SECONDS).to_string()
        );
        assert_eq!(header("apns-collapse-id"), COLLAPSE_ID);
        let sandbox = request("a1b2", true, "jwt", "t", 0, Wake::Inbox);
        assert_eq!(sandbox.uri().host(), Some(SANDBOX));
        let payload: serde_json::Value = serde_json::from_slice(PAYLOAD).unwrap();
        assert_eq!(payload["sid"], "inbox");
        assert_eq!(payload["aps"]["alert"]["loc-key"], "ios_push_body");
        assert_eq!(payload["aps"]["content-available"], 1);
        assert_eq!(payload.as_object().unwrap().len(), 2);
        // A join request's push names no device and carries no key.
        let join = request("a1b2", false, "jwt", "t", 0, Wake::Join);
        assert_eq!(join.headers()["apns-collapse-id"], JOIN_COLLAPSE_ID);
        let payload: serde_json::Value = serde_json::from_slice(JOIN_PAYLOAD).unwrap();
        assert_eq!(payload["sid"], "join");
        assert_eq!(payload["aps"]["alert"]["loc-key"], "ios_push_join_body");
        assert_eq!(payload.as_object().unwrap().len(), 2);
        let deletion = request("a1b2", false, "jwt", "t", 0, Wake::Deletion);
        assert_eq!(deletion.headers()["apns-collapse-id"], DELETION_COLLAPSE_ID);
        let payload: serde_json::Value = serde_json::from_slice(DELETION_PAYLOAD).unwrap();
        assert_eq!(payload["sid"], "deletion");
        assert_eq!(payload.as_object().unwrap().len(), 2);
    }

    #[test]
    fn only_a_hex_token_is_sent() {
        assert!(valid_device_token(&"ab".repeat(32)));
        assert!(!valid_device_token(""));
        assert!(!valid_device_token("../push"));
        assert!(!valid_device_token(&"a".repeat(201)));
    }

    #[test]
    fn apns_starts_from_a_key_file() {
        let dir = std::env::temp_dir().join(format!("sid-apns-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("AuthKey_TEST.p8");
        std::fs::write(&file, super::super::apns_token::test_key_pem()).unwrap();
        let config = |key: PathBuf| PushConfig {
            apns_key_file: Some(key),
            apns_key_id: Some("TEST".into()),
            apns_team_id: Some("TEAM".into()),
            apns_topic: Some("org.sid.browser".into()),
            ..PushConfig::default()
        };
        let settings = ApnsSettings::from_config(&config(file.clone())).unwrap();
        assert!(Apns::new(settings).is_ok());
        let missing = ApnsSettings::from_config(&config(dir.join("none.p8"))).unwrap();
        assert!(matches!(Apns::new(missing), Err(ApnsError::Read(_))));
        assert!(ApnsSettings::from_config(&PushConfig::default()).is_none());
        std::fs::remove_dir_all(&dir).ok();
    }
}
