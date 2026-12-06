//! Push notifications for send-tab (protocol 8). A notification carries no content; it only wakes the app, which
//! then fetches and opens the message itself.
//!
//! The senders for Apple (APNs) and Google (FCM) need keys the operator holds, so this build ships the trait, the
//! configuration and the call site, and the providers below only report that they are not implemented. `docs/deploy.md`
//! says what an implementation needs. A provider must never block: it queues the work and returns.

use std::sync::Arc;

use crate::config::PushConfig;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PushKind {
    Apns,
    Fcm,
}

impl PushKind {
    pub fn from_name(name: &str) -> Option<Self> {
        match name {
            "apns" => Some(Self::Apns),
            "fcm" => Some(Self::Fcm),
            _ => None,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Apns => "apns",
            Self::Fcm => "fcm",
        }
    }
}

/// Where to send a wake-up.
#[derive(Clone, Debug)]
pub struct PushTarget {
    pub kind: PushKind,
    pub token: String,
}

pub trait PushProvider: Send + Sync {
    /// Which kinds this provider can send (shown in `GET /v1/info`).
    fn kinds(&self) -> Vec<PushKind>;

    /// Wakes the device. Returns at once.
    fn wake(&self, target: &PushTarget);
}

/// No keys configured: nothing is sent.
pub struct NoPush;

impl PushProvider for NoPush {
    fn kinds(&self) -> Vec<PushKind> {
        Vec::new()
    }

    fn wake(&self, _target: &PushTarget) {}
}

/// Keys are configured, but the sender is a stub: the wake-up is counted in the log (never its token) and dropped.
pub struct StubPush {
    kinds: Vec<PushKind>,
}

impl PushProvider for StubPush {
    fn kinds(&self) -> Vec<PushKind> {
        self.kinds.clone()
    }

    fn wake(&self, target: &PushTarget) {
        tracing::info!(
            kind = target.kind.name(),
            "push wake-up not sent: the provider is a stub"
        );
    }
}

/// The provider the configuration asks for.
pub fn from_config(config: &PushConfig) -> Arc<dyn PushProvider> {
    let mut kinds = Vec::new();
    if config.apns_key_file.is_some()
        && config.apns_key_id.is_some()
        && config.apns_team_id.is_some()
        && config.apns_topic.is_some()
    {
        kinds.push(PushKind::Apns);
    }
    if config.fcm_credentials_file.is_some() {
        kinds.push(PushKind::Fcm);
    }
    if kinds.is_empty() {
        Arc::new(NoPush)
    } else {
        Arc::new(StubPush { kinds })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn providers_follow_the_configuration() {
        assert!(from_config(&PushConfig::default()).kinds().is_empty());
        let fcm = PushConfig {
            fcm_credentials_file: Some(PathBuf::from("/x.json")),
            ..PushConfig::default()
        };
        assert_eq!(from_config(&fcm).kinds(), [PushKind::Fcm]);
        // APNs needs all four settings.
        let partial = PushConfig {
            apns_key_file: Some(PathBuf::from("/k.p8")),
            ..PushConfig::default()
        };
        assert!(from_config(&partial).kinds().is_empty());
        assert_eq!(PushKind::from_name("apns"), Some(PushKind::Apns));
        assert_eq!(PushKind::from_name("sms"), None);
    }
}
