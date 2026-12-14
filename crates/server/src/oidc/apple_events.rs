//! Sign in with Apple's server-to-server notifications (`docs/federated-sign-in.md` 4.10). Apple posts one when a person
//! turns Hide My Email forwarding on or off, stops using their Apple Account with Sid, or deletes their Apple Account:
//! a JWS signed with the keys of its ID tokens, whose `events` claim says what happened and to whom.
//! [`Providers::apple_event`] checks it and names the identity it is about, hashed as the server stores identities.

use serde::Deserialize;
use serde_json::Value;

use super::{ProviderKind, Providers, identity_hash, jwt};
use crate::error::{ApiError, ApiResult};

/// A notification issued longer ago than this is refused: Apple sends them as things happen.
const MAX_AGE: u64 = 30 * 24 * 60 * 60;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AppleEventKind {
    /// Hide My Email forwards to the person's own address again.
    EmailEnabled,
    /// Hide My Email no longer forwards to the person's own address.
    EmailDisabled,
    /// The person stopped using their Apple Account with Sid; Apple's tokens for it no longer work.
    ConsentRevoked,
    /// The person asked Apple to delete their Apple Account for good.
    AccountDeleted,
}

impl AppleEventKind {
    fn from_name(name: &str) -> Option<Self> {
        match name {
            "email-enabled" => Some(Self::EmailEnabled),
            "email-disabled" => Some(Self::EmailDisabled),
            "consent-revoked" => Some(Self::ConsentRevoked),
            // Apple's article says `account-deleted`; its earlier documents said `account-delete`.
            "account-deleted" | "account-delete" => Some(Self::AccountDeleted),
            _ => None,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::EmailEnabled => "email-enabled",
            Self::EmailDisabled => "email-disabled",
            Self::ConsentRevoked => "consent-revoked",
            Self::AccountDeleted => "account-deleted",
        }
    }
}

/// What a notification says happened, once Apple's signature and the claims have passed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AppleEvent {
    pub kind: AppleEventKind,
    /// The identity it is about, hashed as [`super::Identity::hash`] is.
    pub hash: [u8; 32],
    /// When it happened, in seconds.
    pub time: u64,
}

#[derive(Deserialize)]
struct Claims {
    iss: String,
    aud: jwt::Audience,
    iat: u64,
    events: Events,
}

/// Apple's article shows `events` as a JSON object; what it sends is a string that holds one.
#[derive(Deserialize)]
#[serde(untagged)]
enum Events {
    Object(Event),
    Text(String),
}

#[derive(Deserialize)]
struct Event {
    #[serde(rename = "type")]
    kind: String,
    sub: String,
    #[serde(default)]
    event_time: Option<Value>,
}

impl Providers {
    /// Checks a notification Apple posted (`payload`, a JWS). `None` for an event of a kind Sid does not know, which is
    /// taken and ignored. Refused (`not_found`) while Sign in with Apple is off, and (`bad_request`) when the signature,
    /// the issuer, the audience or the time is wrong.
    pub async fn apple_event(&self, payload: &str, now: u64) -> ApiResult<Option<AppleEvent>> {
        let kind = self.provider(ProviderKind::Apple.name())?;
        let refuse = |why: &'static str| {
            tracing::info!(
                reason = why,
                "a Sign in with Apple notification was refused"
            );
            ApiError::bad_request("notification")
        };
        let token = jwt::parse_as::<Claims>(payload).map_err(|_| refuse("malformed"))?;
        if !self.signed_by_provider(kind, &token, now).await? {
            return Err(refuse("signature"));
        }
        let claims = token.claims;
        if !kind.issuers().contains(&claims.iss.as_str()) {
            return Err(refuse("issuer"));
        }
        if !self
            .client_ids(kind)
            .iter()
            .any(|id| claims.aud.contains(id))
        {
            return Err(refuse("audience"));
        }
        if claims.iat > now + jwt::LEEWAY || now > claims.iat + MAX_AGE {
            return Err(refuse("time"));
        }
        let event = match claims.events {
            Events::Object(event) => event,
            Events::Text(text) => serde_json::from_str(&text).map_err(|_| refuse("malformed"))?,
        };
        if event.sub.is_empty() || event.sub.len() > 255 {
            return Err(refuse("subject"));
        }
        let Some(event_kind) = AppleEventKind::from_name(&event.kind) else {
            tracing::info!(
                "a Sign in with Apple notification of a kind Sid does not know was ignored"
            );
            return Ok(None);
        };
        Ok(Some(AppleEvent {
            kind: event_kind,
            hash: identity_hash(kind, &event.sub),
            time: seconds(event.event_time.as_ref()).unwrap_or(claims.iat),
        }))
    }
}

/// Apple's `event_time` in seconds: its article shows seconds, what it sends has been milliseconds.
fn seconds(time: Option<&Value>) -> Option<u64> {
    let time = time?;
    let time = time.as_u64().or_else(|| time.as_str()?.parse().ok())?;
    Some(if time >= 100_000_000_000 {
        time / 1000
    } else {
        time
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::oidc::{OidcConfig, testing};
    use serde_json::json;

    const NOW: u64 = 1_800_000_000;

    fn providers(apple: &[&str]) -> Providers {
        Providers::from_config(&OidcConfig {
            google_client_ids: vec!["web.apps.googleusercontent.com".into()],
            apple_client_ids: apple.iter().map(|id| (*id).to_owned()).collect(),
            fixed_keys: Some(testing::jwks()),
            ..OidcConfig::default()
        })
        .unwrap()
    }

    fn notification(events: Value, extra: Value) -> String {
        let mut claims = json!({
            "iss": "https://appleid.apple.com", "aud": "org.sid.browser", "iat": NOW, "jti": "j-1",
            "events": events,
        });
        for (key, value) in extra.as_object().unwrap() {
            claims[key] = value.clone();
        }
        testing::sign(&claims)
    }

    async fn event(payload: &str) -> ApiResult<Option<AppleEvent>> {
        providers(&["org.sid.browser"])
            .apple_event(payload, NOW + 5)
            .await
    }

    #[tokio::test]
    async fn a_notification_names_the_event_and_the_identity_as_sign_in_does() {
        // As Apple sends it: `events` a string, `event_time` in milliseconds.
        let sent = json!({ "type": "consent-revoked", "sub": "001.apple", "event_time": (NOW - 2) * 1000 });
        let found = event(&notification(json!(sent.to_string()), json!({})))
            .await
            .unwrap()
            .unwrap();
        assert_eq!(found.kind, AppleEventKind::ConsentRevoked);
        assert_eq!(found.hash, identity_hash(ProviderKind::Apple, "001.apple"));
        assert_eq!(found.time, NOW - 2);
        // As Apple's article shows it: an object, seconds, and the older name of the deletion event.
        let shown = json!({ "type": "account-delete", "sub": "001.apple", "event_time": NOW - 9 });
        let found = event(&notification(shown, json!({})))
            .await
            .unwrap()
            .unwrap();
        assert_eq!(found.kind, AppleEventKind::AccountDeleted);
        assert_eq!(found.time, NOW - 9);
        // Without an event time, the notification's own.
        let bare = json!({ "type": "email-disabled", "sub": "001.apple" });
        let found = event(&notification(bare, json!({})))
            .await
            .unwrap()
            .unwrap();
        assert_eq!(
            (found.kind, found.time),
            (AppleEventKind::EmailDisabled, NOW)
        );
        // A kind Sid does not know is taken and ignored.
        let unknown = json!({ "type": "something-new", "sub": "001.apple" });
        assert_eq!(
            event(&notification(unknown, json!({}))).await.unwrap(),
            None
        );
    }

    #[tokio::test]
    async fn refusals() {
        let events = json!({ "type": "consent-revoked", "sub": "001.apple" });
        let refused = |extra: Value| {
            let payload = notification(events.clone(), extra);
            async move { event(&payload).await.unwrap_err().code }
        };
        assert_eq!(
            refused(json!({ "aud": "com.other.app" })).await,
            "bad_request"
        );
        assert_eq!(
            refused(json!({ "iss": "https://accounts.google.com" })).await,
            "bad_request"
        );
        assert_eq!(refused(json!({ "iat": NOW + 3600 })).await, "bad_request");
        assert_eq!(
            refused(json!({ "iat": NOW - MAX_AGE - 60 })).await,
            "bad_request"
        );
        let no_subject = notification(json!({ "type": "consent-revoked", "sub": "" }), json!({}));
        assert_eq!(event(&no_subject).await.unwrap_err().code, "bad_request");
        // Claims that the signature does not cover.
        let token = notification(events.clone(), json!({}));
        let parts: Vec<&str> = token.split('.').collect();
        let other = notification(
            json!({ "type": "consent-revoked", "sub": "002.apple" }),
            json!({}),
        );
        let forged = format!(
            "{}.{}.{}",
            parts[0],
            other.split('.').nth(1).unwrap(),
            parts[2]
        );
        assert_eq!(event(&forged).await.unwrap_err().code, "bad_request");
        assert_eq!(event("not a token").await.unwrap_err().code, "bad_request");
        // While Sign in with Apple is off, there is nothing here.
        let off = providers(&[]).apple_event(&token, NOW).await.unwrap_err();
        assert_eq!(off.code, "not_found");
    }
}
