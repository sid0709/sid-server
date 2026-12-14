//! Microsoft's ID tokens (`docs/federated-sign-in.md` 4.11): Sid's one app registration in Microsoft Entra signs in
//! personal Microsoft accounts (Outlook.com, Hotmail, Xbox) and work or school accounts of any organization, so a token
//! comes from the tenant the person belongs to. Its issuer names that tenant, and the person is `oid` within it (the
//! same for all of Sid's clients), not `sub`, which differs from one app registration to another.

use super::jwt::{Claims, Flag, Refusal};
use crate::validate;

/// Where Microsoft publishes the keys of every tenant's tokens.
pub(super) const KEYS: &str = "https://login.microsoftonline.com/common/discovery/v2.0/keys";

/// The tenant of personal Microsoft accounts.
pub(super) const CONSUMERS: &str = "9188040d-6c67-4c5b-b112-36a304b66dad";

/// The issuer a token must carry: the one of the tenant it names (Microsoft's rule for an app open to every tenant).
pub(super) fn issuer(claims: &Claims) -> Result<String, Refusal> {
    let tenant = claims
        .tid
        .as_deref()
        .filter(|tid| is_guid(tid))
        .ok_or(Refusal::Issuer)?;
    Ok(format!("https://login.microsoftonline.com/{tenant}/v2.0"))
}

/// Who the token names, and the address kept with them. The address names the account only when it is known to be
/// the person's: a personal account's, which Microsoft verified, or one whose domain the tenant proved it owns
/// (`xms_edov`). An organization can write any address into its accounts, so without that proof none is kept.
pub(super) fn person(claims: &Claims) -> Result<(String, Option<String>), Refusal> {
    let oid = claims
        .oid
        .as_deref()
        .filter(|oid| is_guid(oid))
        .ok_or(Refusal::Subject)?
        .to_ascii_lowercase();
    let trusted = claims.tid.as_deref() == Some(CONSUMERS)
        || claims.xms_edov.as_ref().is_some_and(Flag::is_true);
    let email = claims
        .email
        .as_deref()
        .filter(|_| trusted)
        .and_then(|email| validate::email(email).ok());
    Ok((oid, email))
}

/// A GUID as Microsoft writes tenant and object ids: 8-4-4-4-12 hexadecimal digits.
fn is_guid(text: &str) -> bool {
    text.len() == 36
        && text.char_indices().all(|(at, c)| match at {
            8 | 13 | 18 | 23 => c == '-',
            _ => c.is_ascii_hexdigit(),
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const WORK: &str = "72f988bf-86f1-41af-91ab-2d7cd011db47";

    fn claims(extra: serde_json::Value) -> Claims {
        let mut base = json!({
            "iss": format!("https://login.microsoftonline.com/{CONSUMERS}/v2.0"), "sub": "pairwise-sub",
            "aud": "11111111-2222-3333-4444-555555555555", "exp": 2_000, "iat": 1_000, "nonce": "n1",
            "tid": CONSUMERS, "oid": "00000000-0000-0000-66F3-3332ECA7EA81", "email": "Kim@Outlook.com",
        });
        for (key, value) in extra.as_object().unwrap() {
            base[key] = value.clone();
        }
        serde_json::from_value(base).unwrap()
    }

    #[test]
    fn the_issuer_is_the_tenants_own() {
        assert_eq!(
            issuer(&claims(json!({}))).unwrap(),
            format!("https://login.microsoftonline.com/{CONSUMERS}/v2.0")
        );
        assert_eq!(
            issuer(&claims(json!({ "tid": WORK }))).unwrap(),
            format!("https://login.microsoftonline.com/{WORK}/v2.0")
        );
        for tid in [
            json!(null),
            json!("common"),
            json!("{tenantid}"),
            json!("../x"),
        ] {
            assert_eq!(issuer(&claims(json!({ "tid": tid }))), Err(Refusal::Issuer));
        }
    }

    #[test]
    fn the_person_is_the_object_id_and_a_personal_address_is_kept() {
        let (oid, email) = person(&claims(json!({}))).unwrap();
        assert_eq!(oid, "00000000-0000-0000-66f3-3332eca7ea81");
        assert_eq!(email.as_deref(), Some("kim@outlook.com"));
        assert_eq!(
            person(&claims(json!({ "oid": null }))),
            Err(Refusal::Subject)
        );
        assert_eq!(
            person(&claims(json!({ "oid": "not-a-guid" }))),
            Err(Refusal::Subject)
        );
    }

    #[tokio::test]
    async fn a_sign_in_names_the_person_within_their_tenant() {
        use crate::oidc::{OidcConfig, ProviderKind, Providers, identity_hash_at, testing};
        const CLIENT: &str = "11111111-2222-3333-4444-555555555555";
        let providers = Providers::from_config(&OidcConfig {
            microsoft_client_ids: vec![CLIENT.into()],
            fixed_keys: Some(testing::jwks()),
            ..OidcConfig::default()
        })
        .unwrap();
        assert_eq!(providers.names(), ["microsoft"]);
        let now = 1_800_000_000;
        let sign_in = |extra: serde_json::Value| {
            let (nonce, _) = providers.nonces.issue(now);
            let mut claims = json!({
                "iss": format!("https://login.microsoftonline.com/{CONSUMERS}/v2.0"), "sub": "pairwise-1",
                "aud": CLIENT, "exp": now + 3600, "iat": now, "nonce": nonce, "tid": CONSUMERS,
                "oid": "00000000-0000-0000-66f3-3332eca7ea81", "email": "kim@outlook.com",
            });
            for (key, value) in extra.as_object().unwrap() {
                claims[key] = value.clone();
            }
            let token = testing::sign(&claims);
            let providers = &providers;
            async move { providers.verify("microsoft", &token, &nonce, now).await }
        };
        let identity = sign_in(json!({})).await.unwrap();
        assert_eq!(identity.provider, ProviderKind::Microsoft);
        assert_eq!(identity.client_id, CLIENT);
        assert_eq!(identity.email.as_deref(), Some("kim@outlook.com"));
        let consumers = format!("https://login.microsoftonline.com/{CONSUMERS}/v2.0");
        assert_eq!(
            identity.hash,
            identity_hash_at(
                ProviderKind::Microsoft,
                &consumers,
                "00000000-0000-0000-66f3-3332eca7ea81"
            )
        );
        // Another `sub` for the same person (another app registration) is the same identity.
        let again = sign_in(json!({ "sub": "pairwise-2" })).await.unwrap();
        assert_eq!(again.hash, identity.hash);
        // The same object id in another tenant is another person.
        let work = sign_in(json!({
            "tid": WORK, "iss": format!("https://login.microsoftonline.com/{WORK}/v2.0"),
        }))
        .await
        .unwrap();
        assert_ne!(work.hash, identity.hash);
        assert_eq!(work.email, None);
        // An issuer of another tenant than the token names, Google's issuer, another app, no object id: refused.
        for extra in [
            json!({ "tid": WORK }),
            json!({ "iss": "https://accounts.google.com" }),
            json!({ "aud": "99999999-2222-3333-4444-555555555555" }),
            json!({ "oid": null }),
        ] {
            let refused = sign_in(extra).await.unwrap_err();
            assert_eq!(refused.code, "invalid_identity");
        }
    }

    #[test]
    fn a_work_address_is_kept_only_when_the_tenant_owns_its_domain() {
        let work = |extra: serde_json::Value| {
            let mut claims = claims(extra);
            claims.tid = Some(WORK.into());
            person(&claims).unwrap().1
        };
        assert_eq!(work(json!({})), None);
        assert_eq!(work(json!({ "xms_edov": false })), None);
        assert_eq!(
            work(json!({ "xms_edov": true })).as_deref(),
            Some("kim@outlook.com")
        );
        assert_eq!(
            work(json!({ "xms_edov": "true" })).as_deref(),
            Some("kim@outlook.com")
        );
    }
}
