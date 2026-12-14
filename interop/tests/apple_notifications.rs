//! Sign in with Apple's server-to-server notifications (`docs/protocol.md` 14.7): Apple posts a signed payload when a
//! person stops using their Apple Account with Sid or deletes it. The service unlinks Apple from an account that has
//! another way in, and keeps it (without the address) on an account that has no other.

use account::{Account, AccountConfig, IdentityToken, ProviderSignIn};
use serde_json::{Value, json};
use sid_interop::TestServer;
use sid_server::oidc::testing;

#[path = "providers/support.rs"]
mod support;

use support::http;

const BUNDLE: &str = "org.sid.browser";

fn apple_server() -> TestServer {
    TestServer::with(|config| {
        config.oidc.apple_client_ids = vec![BUNDLE.into()];
        config.oidc.fixed_keys = Some(testing::jwks());
    })
}

fn apple_token(server: &TestServer, subject: &str) -> IdentityToken {
    let nonce = Account::provider_nonce(&server.config("any")).expect("a nonce");
    let now = server.state.clock.now();
    IdentityToken {
        provider: "apple".into(),
        id_token: testing::sign(&json!({
            "iss": "https://appleid.apple.com", "sub": subject, "aud": BUNDLE, "exp": now + 600, "iat": now,
            "nonce": nonce, "email": "x7@privaterelay.appleid.com", "email_verified": "true",
        })),
        nonce,
        code: None,
    }
}

fn phone(server: &TestServer) -> AccountConfig {
    let mut config = server.config("Sid (iPhone)");
    config.device.platform = "ios".into();
    config
}

/// What Apple posts for `subject`, as its servers send it: `events` a string, the time in milliseconds.
fn notification(server: &TestServer, kind: &str, subject: &str, audience: &str) -> Value {
    let now = server.state.clock.now();
    let events = json!({ "type": kind, "sub": subject, "event_time": now * 1000 }).to_string();
    json!({
        "payload": testing::sign(&json!({
            "iss": "https://appleid.apple.com", "aud": audience, "iat": now, "jti": "j-1", "events": events,
        })),
    })
}

fn notify(server: &TestServer, body: Value) -> u16 {
    http(
        server,
        "POST",
        "/v1/auth/apple/notifications",
        Some(body),
        None,
    )
    .0
}

/// The Apple identities the service holds: account and address.
fn apple_identities(server: &TestServer) -> Vec<(String, Option<String>)> {
    server.sql(|conn| {
        let mut statement = conn
            .prepare("SELECT account_id, email FROM identities WHERE provider = 'apple' ORDER BY account_id")
            .unwrap();
        statement
            .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))
            .unwrap()
            .collect::<rusqlite::Result<Vec<_>>>()
            .unwrap()
    })
}

#[test]
fn stopping_apple_unlinks_it_where_the_account_has_another_way_in_and_keeps_it_where_not() {
    let server = apple_server();
    // An account with a password that linked Apple, and one made with Apple alone.
    let with_password = Account::register(phone(&server), "kim@example.com", "a long password")
        .unwrap()
        .account;
    with_password
        .link_identity(&apple_token(&server, "100.apple"))
        .unwrap();
    let ProviderSignIn::NoAccount(signup) =
        Account::sign_in_with_provider(phone(&server), &apple_token(&server, "200.apple")).unwrap()
    else {
        panic!("a new Apple identity is offered an account");
    };
    let apple_only = signup.create().unwrap().account;
    assert_eq!(apple_identities(&server).len(), 2);

    assert_eq!(
        notify(
            &server,
            notification(&server, "consent-revoked", "100.apple", BUNDLE)
        ),
        200
    );
    assert_eq!(
        notify(
            &server,
            notification(&server, "account-deleted", "200.apple", BUNDLE)
        ),
        200
    );
    let left = apple_identities(&server);
    assert_eq!(left.len(), 1, "the password account's Apple is unlinked");
    assert_eq!(left[0].1, None, "the one that stays has no address");
    // The Apple-only account is still there, and signing in with Apple again reaches it (a new device, which waits
    // for the key), not a new account.
    assert!(apple_only.info().is_ok());
    assert!(matches!(
        Account::sign_in_with_provider(phone(&server), &apple_token(&server, "200.apple")).unwrap(),
        ProviderSignIn::Pending(_)
    ));
}

#[test]
fn only_apples_signed_notifications_for_sid_are_taken() {
    let server = apple_server();
    // Someone Sid does not know: taken, nothing to do.
    assert_eq!(
        notify(
            &server,
            notification(&server, "consent-revoked", "999.apple", BUNDLE)
        ),
        200
    );
    // Another app's notification, or no payload at all.
    assert_eq!(
        notify(
            &server,
            notification(&server, "consent-revoked", "999.apple", "com.other.app")
        ),
        400
    );
    assert_eq!(notify(&server, json!({ "payload": "a.b.c" })), 400);
    assert_eq!(notify(&server, json!({})), 400);
    // With Sign in with Apple off there is nothing at this address.
    let off = TestServer::start();
    assert_eq!(
        notify(
            &off,
            notification(&off, "consent-revoked", "999.apple", BUNDLE)
        ),
        404
    );
}
