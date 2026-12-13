//! Deleting an account from the website with a Google sign-in alone (`docs/federated-sign-in.md` 4.6): it waits for
//! an app device to confirm, or 72 hours when there is none, and any device can cancel. The one thing a stolen Google
//! account could otherwise do at once.

use account::{Account, ProviderSignIn, Reauth};
use serde_json::{Value, json};

#[path = "providers/support.rs"]
mod support;

use support::*;

/// The website signed in with Google: its access token.
fn website(server: &sid_interop::TestServer, subject: &str, email: &str) -> String {
    let token = token(server, subject, email);
    let (status, answer) = http(
        server,
        "POST",
        "/v1/auth/provider",
        Some(json!({
            "provider": "google", "id_token": token.id_token, "nonce": token.nonce,
            "device": wire_device("Sid website", "web"),
        })),
        None,
    );
    assert_eq!(status, 200, "{answer}");
    answer["session"]["access_token"]
        .as_str()
        .unwrap()
        .to_owned()
}

/// The website asks to delete, proving it with a fresh Google sign-in.
fn ask_to_delete(
    server: &sid_interop::TestServer,
    web: &str,
    subject: &str,
    email: &str,
) -> (u16, Value) {
    let token = token(server, subject, email);
    http(
        server,
        "POST",
        "/v1/account/delete",
        Some(
            json!({ "identity": { "provider": "google", "id_token": token.id_token, "nonce": token.nonce } }),
        ),
        Some(web),
    )
}

#[test]
fn a_deletion_from_the_website_waits_for_the_mac_which_confirms_it() {
    let server = google_server();
    let (mac, _) = make_account(&server, "d-1", "kwon@gmail.com");
    let web = website(&server, "d-1", "kwon@gmail.com");
    let (status, asked) = ask_to_delete(&server, &web, "d-1", "kwon@gmail.com");
    assert_eq!(
        (status, asked["status"].as_str()),
        (202, Some("confirm")),
        "{asked}"
    );
    // Nothing is gone yet, even after the maintenance runs.
    assert_eq!(server.run_maintenance().accounts_deleted, 0);
    let waiting = mac.deletion().unwrap().expect("the Mac sees the request");
    assert_eq!((waiting.status.as_str(), waiting.due_at), ("confirm", None));
    // The website cannot confirm its own request.
    let (status, _) = http(
        &server,
        "POST",
        "/v1/account/deletion/confirm",
        Some(json!({})),
        Some(&web),
    );
    assert_eq!(status, 403);
    mac.confirm_deletion().unwrap();
    assert!(!mac.is_signed_in());
    assert_eq!(http(&server, "GET", "/v1/account", None, Some(&web)).0, 401);
}

#[test]
fn the_mac_keeps_the_account_and_the_request_goes() {
    let server = google_server();
    let (mac, _) = make_account(&server, "d-2", "nam@gmail.com");
    let web = website(&server, "d-2", "nam@gmail.com");
    assert_eq!(ask_to_delete(&server, &web, "d-2", "nam@gmail.com").0, 202);
    mac.cancel_deletion().unwrap();
    assert!(mac.deletion().unwrap().is_none());
    let (_, shown) = http(&server, "GET", "/v1/account/deletion", None, Some(&web));
    assert_eq!(shown["status"], "none");
    // Seven days on, a request nobody confirmed would have lapsed anyway; the account is still there.
    server.advance(8 * 86_400);
    assert_eq!(server.run_maintenance().accounts_deleted, 0);
    assert!(mac.info().is_ok());
}

#[test]
fn without_an_app_device_the_account_goes_after_72_hours_unless_cancelled() {
    let server = google_server();
    // An account made on the website: keyless, no app device that could confirm.
    let token = token(&server, "d-3", "ha@gmail.com");
    let (_, signed) = http(
        &server,
        "POST",
        "/v1/auth/provider",
        Some(json!({
            "provider": "google", "id_token": token.id_token, "nonce": token.nonce,
            "device": wire_device("Sid website", "web"),
        })),
        None,
    );
    let (_, made) = http(
        &server,
        "POST",
        "/v1/accounts",
        Some(
            json!({ "identity": { "ticket": signed["signup"] }, "device": wire_device("Sid website", "web") }),
        ),
        None,
    );
    let web = made["session"]["access_token"].as_str().unwrap().to_owned();
    let (status, asked) = ask_to_delete(&server, &web, "d-3", "ha@gmail.com");
    assert_eq!(
        (status, asked["status"].as_str()),
        (202, Some("scheduled")),
        "{asked}"
    );
    let due = asked["due_at"].as_u64().unwrap();
    assert_eq!(due, asked["requested_at"].as_u64().unwrap() + 72 * 3600);
    // Cancelled, then asked again, then left: it goes when its time comes, not before.
    assert_eq!(
        http(
            &server,
            "POST",
            "/v1/account/deletion/cancel",
            Some(json!({})),
            Some(&web)
        )
        .0,
        204
    );
    assert_eq!(ask_to_delete(&server, &web, "d-3", "ha@gmail.com").0, 202);
    server.advance(71 * 3600);
    assert_eq!(server.run_maintenance().accounts_deleted, 0);
    server.advance(2 * 3600);
    assert_eq!(server.run_maintenance().accounts_deleted, 1);
    let mac = account::AccountConfig::new(server.url.clone(), "Mac", "macos");
    let again =
        Account::sign_in_with_provider(mac, &support::token(&server, "d-3", "ha@gmail.com"))
            .unwrap();
    assert!(
        matches!(again, ProviderSignIn::NoAccount(_)),
        "the identity has no account any more"
    );
}

#[test]
fn an_app_device_with_the_key_deletes_at_once() {
    let server = google_server();
    let (mac, _) = make_account(&server, "d-4", "oh@gmail.com");
    mac.delete_account_with(Reauth::Identity(&token(&server, "d-4", "oh@gmail.com")))
        .unwrap();
    assert!(!mac.is_signed_in());
    let (_, info) = http(&server, "GET", "/v1/info", None, None);
    assert_eq!(info["invite"], false);
}
