//! Push notifications for send-tab (protocol 8). A notification carries no content: it tells the device that a tab
//! was sent, in the app's own words, and the app then fetches and opens the message itself.
//!
//! Apple's sender is in `apns` (it needs the operator's `.p8` key, `docs/deploy.md` section 7). Google's (FCM) is still
//! a stub that only logs. A provider must never block: it queues the work and returns.

mod apns;
mod apns_token;

use std::sync::Arc;

use crate::config::PushConfig;

use apns::{Apns, ApnsSettings};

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

/// Why a device is woken: a sent tab in its inbox, or another device asking for the account key.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wake {
    Inbox,
    Join,
    /// A deletion of the account asks for this device's confirmation.
    Deletion,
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
    fn wake(&self, target: &PushTarget, reason: Wake);
}

/// No keys configured: nothing is sent.
pub struct NoPush;

impl PushProvider for NoPush {
    fn kinds(&self) -> Vec<PushKind> {
        Vec::new()
    }

    fn wake(&self, _target: &PushTarget, _reason: Wake) {}
}

/// The senders the configuration gave: APNs when its key loaded; FCM, when configured, is a stub that counts the
/// wake-up in the log (never its token) and drops it.
struct Senders {
    apns: Option<Apns>,
    fcm: bool,
}

impl PushProvider for Senders {
    fn kinds(&self) -> Vec<PushKind> {
        let mut kinds = Vec::new();
        if self.apns.is_some() {
            kinds.push(PushKind::Apns);
        }
        if self.fcm {
            kinds.push(PushKind::Fcm);
        }
        kinds
    }

    fn wake(&self, target: &PushTarget, reason: Wake) {
        match (target.kind, &self.apns) {
            (PushKind::Apns, Some(apns)) => apns.wake(&target.token, reason),
            (kind, _) => tracing::info!(
                kind = kind.name(),
                "push wake-up not sent: the provider is not configured or is a stub"
            ),
        }
    }
}

/// The provider the configuration asks for. APNs needs all four of its settings and a key that loads; a key that does
/// not load is logged at start and leaves APNs off.
pub fn from_config(config: &PushConfig) -> Arc<dyn PushProvider> {
    let apns = ApnsSettings::from_config(config).and_then(|settings| match Apns::new(settings) {
        Ok(apns) => Some(apns),
        Err(error) => {
            tracing::error!(%error, "APNs is configured but cannot start; push for Apple devices is off");
            None
        }
    });
    let fcm = config.fcm_credentials_file.is_some();
    if apns.is_none() && !fcm {
        Arc::new(NoPush)
    } else {
        Arc::new(Senders { apns, fcm })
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
        // All four, but a key that does not load: APNs stays off.
        let unreadable = PushConfig {
            apns_key_file: Some(PathBuf::from("/nonexistent/AuthKey_X.p8")),
            apns_key_id: Some("X".into()),
            apns_team_id: Some("T".into()),
            apns_topic: Some("org.sid.browser".into()),
            ..PushConfig::default()
        };
        assert!(from_config(&unreadable).kinds().is_empty());
        assert_eq!(PushKind::from_name("apns"), Some(PushKind::Apns));
        assert_eq!(PushKind::from_name("sms"), None);
    }
}
