//! Signing in with Microsoft (`docs/federated-sign-in.md` 4.11), through the client library against the service: a
//! personal Microsoft account makes a Sid account and reaches a second device through a join, a work account's address
//! is kept only when its organization owns the domain, and Microsoft linked to a Google account signs in to it.

use account::{Account, IdentityToken, ProviderSignIn};
use serde_json::{Value, json};
use sid_interop::TestServer;
use sid_server::oidc::testing;

#[path = "providers/support.rs"]
mod support;

use support::{device, join, make_account, token};

const APP: &str = "11111111-2222-3333-4444-555555555555";
const CONSUMERS: &str = "9188040d-6c67-4c5b-b112-36a304b66dad";
const WORK: &str = "72f988bf-86f1-41af-91ab-2d7cd011db47";

fn server() -> TestServer {
    TestServer::with(|config| {
        config.oidc.google_client_ids = vec![support::CLIENT.into()];
        config.oidc.microsoft_client_ids = vec![APP.into()];
        config.oidc.fixed_keys = Some(testing::jwks());
    })
}

/// The ID token Microsoft would give the person `oid` of `tenant` for a fresh nonce of the service.
fn microsoft(server: &TestServer, tenant: &str, oid: &str, extra: Value) -> IdentityToken {
    let nonce = Account::provider_nonce(&server.config("any")).expect("a nonce");
    let now = server.state.clock.now();
    let mut claims = json!({
        "iss": format!("https://login.microsoftonline.com/{tenant}/v2.0"), "sub": format!("pairwise-{oid}"),
        "aud": APP, "exp": now + 3600, "iat": now, "nonce": nonce, "tid": tenant, "oid": oid,
        "email": "kim@outlook.com", "name": "Kim",
    });
    for (key, value) in extra.as_object().unwrap() {
        claims[key] = value.clone();
    }
    IdentityToken {
        provider: "microsoft".into(),
        id_token: testing::sign(&claims),
        nonce,
        code: None,
    }
}

fn sign_in(server: &TestServer, name: &str, token: &IdentityToken) -> ProviderSignIn {
    Account::sign_in_with_provider(device(server, name, "macos"), token).expect("the sign-in works")
}

#[test]
fn a_personal_microsoft_account_makes_a_sid_account_and_a_second_device_joins() {
    let server = server();
    let oid = "00000000-0000-0000-66f3-3332eca7ea81";
    let ProviderSignIn::NoAccount(signup) = sign_in(
        &server,
        "Mac",
        &microsoft(&server, CONSUMERS, oid, json!({})),
    ) else {
        panic!("a first sign-in offers the sign-up");
    };
    assert_eq!(signup.email(), Some("kim@outlook.com"));
    let mac = signup.create().expect("the account is made").account;
    let info = mac.info().unwrap();
    assert_eq!(info.email.as_deref(), Some("kim@outlook.com"));
    assert!(
        info.identities
            .iter()
            .any(|one| one.provider == "microsoft")
    );

    // The same person through another of Sid's clients (another `sub`): the same account, waiting for the key.
    let again = microsoft(&server, CONSUMERS, oid, json!({ "sub": "another-app" }));
    let ProviderSignIn::Pending(phone) = sign_in(&server, "Phone", &again) else {
        panic!("the identity has an account");
    };
    assert!(phone.account_has_keys() && !phone.account_has_password());
    let phone = join(&mac, *phone);
    assert!(phone.is_signed_in());
}

#[test]
fn a_work_address_names_the_account_only_when_the_organization_owns_its_domain() {
    let server = server();
    let unproved = microsoft(
        &server,
        WORK,
        "aaaaaaaa-0000-0000-0000-000000000001",
        json!({}),
    );
    let ProviderSignIn::NoAccount(signup) = sign_in(&server, "Mac", &unproved) else {
        panic!("a first sign-in offers the sign-up");
    };
    assert_eq!(signup.email(), None);
    let proved = microsoft(
        &server,
        WORK,
        "aaaaaaaa-0000-0000-0000-000000000002",
        json!({ "email": "lee@contoso.com", "xms_edov": true }),
    );
    let ProviderSignIn::NoAccount(signup) = sign_in(&server, "Mac", &proved) else {
        panic!("a first sign-in offers the sign-up");
    };
    assert_eq!(signup.email(), Some("lee@contoso.com"));
    // A token of one tenant that claims another tenant's issuer is refused.
    let forged = microsoft(
        &server,
        WORK,
        "aaaaaaaa-0000-0000-0000-000000000003",
        json!({ "tid": CONSUMERS }),
    );
    assert!(Account::sign_in_with_provider(device(&server, "Mac", "macos"), &forged).is_err());
}

#[test]
fn microsoft_linked_to_a_google_account_signs_in_to_it() {
    let server = server();
    let (mac, _) = make_account(&server, "g-300", "park@gmail.com");
    let oid = "00000000-0000-0000-1234-56789abcdef0";
    let linked = mac
        .link_identity(&microsoft(&server, CONSUMERS, oid, json!({})))
        .unwrap();
    assert_eq!(linked.provider, "microsoft");
    let ProviderSignIn::Pending(phone) = sign_in(
        &server,
        "Phone",
        &microsoft(&server, CONSUMERS, oid, json!({})),
    ) else {
        panic!("Microsoft reaches the Google account");
    };
    assert_eq!(phone.email(), Some("park@gmail.com"));
    join(&mac, *phone);
    // Google still signs in too.
    assert!(matches!(
        sign_in(
            &server,
            "Laptop",
            &token(&server, "g-300", "park@gmail.com")
        ),
        ProviderSignIn::Pending(_)
    ));
}
