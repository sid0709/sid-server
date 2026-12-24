//! A service with Google sign-in on, a pretend Google that signs ID tokens with the test key the service trusts, and
//! the steps every test repeats.
//!
//! Shared by `providers.rs` and `deletion.rs`, each of which uses part of it.
#![allow(dead_code)]

use account::{
    Account, ApprovalProgress, IdentityToken, JoinProgress, PendingDevice, ProviderSignIn,
};
use serde_json::{Value, json};
use sid_interop::TestServer;
use sid_server::oidc::testing;

pub const CLIENT: &str = "sid-test.apps.googleusercontent.com";

pub fn google_server() -> TestServer {
    TestServer::with(|config| {
        config.oidc.google_client_ids = vec![CLIENT.into()];
        config.oidc.fixed_keys = Some(testing::jwks());
    })
}

/// The ID token Google would give `subject` for a fresh nonce of the service.
pub fn token(server: &TestServer, subject: &str, email: &str) -> IdentityToken {
    let nonce = Account::provider_nonce(&server.config("any")).expect("a nonce");
    let now = server.state.clock.now();
    IdentityToken {
        provider: "google".into(),
        id_token: testing::sign(&json!({
            "iss": "https://accounts.google.com", "sub": subject, "aud": CLIENT, "azp": CLIENT,
            "exp": now + 3600, "iat": now, "nonce": nonce, "email": email, "email_verified": true,
        })),
        nonce,
        code: None,
    }
}

pub fn device(server: &TestServer, name: &str, platform: &str) -> account::AccountConfig {
    let mut config = server.config(name);
    config.device.platform = platform.into();
    config
}

/// A new account made with Google on a Mac: the account and its recovery key.
pub fn make_account(server: &TestServer, subject: &str, email: &str) -> (Account, String) {
    let signup = match Account::sign_in_with_provider(
        device(server, "Mac", "macos"),
        &token(server, subject, email),
    )
    .expect("the sign-in works")
    {
        ProviderSignIn::NoAccount(signup) => signup,
        ProviderSignIn::Pending(_) => panic!("the identity had an account already"),
    };
    assert_eq!(signup.email(), Some(email));
    let made = signup.create().expect("the account is made");
    (made.account, made.recovery_key)
}

/// A second device signed in with the same Google identity: pending.
pub fn pending(server: &TestServer, name: &str, subject: &str, email: &str) -> PendingDevice {
    match Account::sign_in_with_provider(
        device(server, name, "ios"),
        &token(server, subject, email),
    )
    .expect("the sign-in works")
    {
        ProviderSignIn::Pending(pending) => *pending,
        ProviderSignIn::NoAccount(_) => panic!("the identity has no account"),
    }
}

/// The whole join: the phone asks, the Mac opens it, both show the code, the Mac grants, the phone takes the key.
pub fn join(mac: &Account, phone: PendingDevice) -> Account {
    let mut request = phone.request_join().expect("the request is made");
    assert_eq!(
        phone.wait_for_join(&mut request, 0).unwrap(),
        JoinProgress::Waiting
    );
    let entry = mac
        .join_requests()
        .unwrap()
        .into_iter()
        .find(|entry| entry.id == request.id)
        .expect("the Mac sees the request");
    let mut approval = mac.begin_approval(entry).expect("the Mac opens it");
    assert_eq!(
        mac.approval_code(&mut approval, 0).unwrap(),
        ApprovalProgress::Waiting
    );
    let JoinProgress::Code(phone_code) = phone.wait_for_join(&mut request, 5).unwrap() else {
        panic!("the phone shows no code");
    };
    let ApprovalProgress::Code(mac_code) = mac.approval_code(&mut approval, 5).unwrap() else {
        panic!("the Mac shows no code");
    };
    assert_eq!(
        phone_code, mac_code,
        "both devices show the same six digits"
    );
    mac.grant_join(&approval).expect("the Mac grants");
    assert_eq!(
        phone.wait_for_join(&mut request, 5).unwrap(),
        JoinProgress::Granted
    );
    phone
        .finish_join(&request)
        .expect("the phone takes the key")
}

/// One request to the service: status and JSON body (`null` when there is none).
pub fn http(
    server: &TestServer,
    method: &str,
    path: &str,
    body: Option<Value>,
    token: Option<&str>,
) -> (u16, Value) {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .http_status_as_error(false)
        .build()
        .into();
    let url = format!("{}{path}", server.url);
    let bearer = token.map(|token| format!("Bearer {token}"));
    let mut response = match (method, body) {
        ("GET", None) => {
            let request = agent.get(&url);
            match &bearer {
                Some(bearer) => request.header("Authorization", bearer).call(),
                None => request.call(),
            }
        }
        ("DELETE", None) => {
            let request = agent.delete(&url);
            match &bearer {
                Some(bearer) => request.header("Authorization", bearer).call(),
                None => request.call(),
            }
        }
        (method, body) => {
            let text = body.unwrap_or(Value::Null).to_string();
            let request = match method {
                "POST" => agent.post(&url),
                "PUT" => agent.put(&url),
                other => panic!("no {other} here"),
            };
            let request = request.content_type("application/json");
            match &bearer {
                Some(bearer) => request
                    .header("Authorization", bearer)
                    .send(text.as_bytes()),
                None => request.send(text.as_bytes()),
            }
        }
    }
    .expect("the service answers");
    let status = response.status().as_u16();
    let text = response.body_mut().read_to_string().unwrap_or_default();
    (status, serde_json::from_str(&text).unwrap_or(Value::Null))
}

/// A device as the website or a test describes it on the wire.
pub fn wire_device(name: &str, platform: &str) -> Value {
    use sid_server::util::{encode, random_bytes, random_id};
    json!({ "id": random_id(), "name": name, "platform": platform, "public_key": encode(random_bytes::<32>()) })
}
