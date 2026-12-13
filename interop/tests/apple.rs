//! Sign in with Apple (`docs/federated-sign-in.md` 4.9): the app sends Apple's authorization code with the ID token, the
//! service trades it for a refresh token with Sid's Sign in with Apple key, keeps it with the identity, and revokes it
//! when the identity or its account goes, as Apple asks. Apple is played by a small local server that answers its two
//! calls and keeps what it was asked.

use std::{
    collections::HashMap,
    io::{BufRead as _, BufReader, Read as _, Write as _},
    net::TcpListener,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use account::{Account, AccountConfig, IdentityToken, ProviderSignIn, Reauth};
use serde_json::json;
use sid_interop::TestServer;
use sid_server::oidc::testing;

const BUNDLE: &str = "org.sid.browser";

/// Apple's two calls, as a local server answers them: each code gives a new refresh token (`r-1`, `r-2`, ...).
struct FakeApple {
    url: String,
    asked: Arc<Mutex<Vec<(String, HashMap<String, String>)>>>,
}

impl FakeApple {
    fn start() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let asked = Arc::new(Mutex::new(Vec::new()));
        let log = asked.clone();
        std::thread::spawn(move || {
            let mut issued = 0;
            for stream in listener.incoming() {
                let Ok(mut stream) = stream else { continue };
                let Some((path, form)) = read_request(&mut stream) else {
                    continue;
                };
                let answer = if path == "/auth/token" {
                    issued += 1;
                    format!(
                        r#"{{"access_token":"a","token_type":"Bearer","expires_in":3600,"refresh_token":"r-{issued}","id_token":"x"}}"#
                    )
                } else {
                    String::new()
                };
                log.lock().unwrap().push((path, form));
                let _ = write!(
                    stream,
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{answer}",
                    answer.len()
                );
            }
        });
        Self { url, asked }
    }

    fn calls(&self, path: &str) -> Vec<HashMap<String, String>> {
        self.asked
            .lock()
            .unwrap()
            .iter()
            .filter(|(at, _)| at == path)
            .map(|(_, form)| form.clone())
            .collect()
    }

    /// The tokens revoked so far, waiting a little for the service's background revocations.
    fn revoked(&self, count: usize) -> Vec<String> {
        let start = Instant::now();
        loop {
            let revoked: Vec<String> = self
                .calls("/auth/revoke")
                .into_iter()
                .map(|form| form["token"].clone())
                .collect();
            if revoked.len() >= count || start.elapsed() > Duration::from_secs(5) {
                return revoked;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
    }
}

fn read_request(stream: &mut std::net::TcpStream) -> Option<(String, HashMap<String, String>)> {
    let mut reader = BufReader::new(stream.try_clone().ok()?);
    let mut first = String::new();
    reader.read_line(&mut first).ok()?;
    let path = first.split_whitespace().nth(1)?.to_owned();
    let mut length = 0;
    loop {
        let mut line = String::new();
        reader.read_line(&mut line).ok()?;
        let line = line.trim_end();
        if line.is_empty() {
            break;
        }
        if let Some((name, value)) = line.split_once(':')
            && name.eq_ignore_ascii_case("content-length")
        {
            length = value.trim().parse().ok()?;
        }
    }
    let mut body = vec![0; length];
    reader.read_exact(&mut body).ok()?;
    let form = String::from_utf8(body)
        .ok()?
        .split('&')
        .filter_map(|pair| pair.split_once('='))
        .map(|(name, value)| (decode(name), decode(value)))
        .collect();
    Some((path, form))
}

/// `application/x-www-form-urlencoded` decoding, for the fields these tests read.
fn decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::new();
    let mut at = 0;
    while at < bytes.len() {
        match bytes[at] {
            b'+' => out.push(b' '),
            b'%' if at + 2 < bytes.len() => {
                let hex = std::str::from_utf8(&bytes[at + 1..at + 3]).unwrap_or("00");
                out.push(u8::from_str_radix(hex, 16).unwrap_or(b'?'));
                at += 2;
            }
            byte => out.push(byte),
        }
        at += 1;
    }
    String::from_utf8(out).unwrap()
}

fn apple_server(apple: &FakeApple, with_key: bool) -> TestServer {
    let base = apple.url.clone();
    TestServer::with(move |config| {
        config.oidc.apple_client_ids = vec![BUNDLE.into()];
        config.oidc.fixed_keys = Some(testing::jwks());
        config.oidc.apple_base = Some(base);
        if with_key {
            config.oidc.apple_key = Some(testing::apple_key().0);
        }
    })
}

/// What Sign in with Apple gives the app for `subject`: the ID token for a fresh nonce of the service, and a code.
fn apple_token(server: &TestServer, subject: &str, code: &str) -> IdentityToken {
    let nonce = Account::provider_nonce(&server.config("any")).expect("a nonce");
    let now = server.state.clock.now();
    IdentityToken {
        provider: "apple".into(),
        id_token: testing::sign(&json!({
            "iss": "https://appleid.apple.com", "sub": subject, "aud": BUNDLE, "exp": now + 600, "iat": now,
            "nonce": nonce, "email": "x7@privaterelay.appleid.com", "email_verified": "true",
            "is_private_email": "true",
        })),
        nonce,
        code: Some(code.into()),
    }
}

fn phone(server: &TestServer) -> AccountConfig {
    AccountConfig::new(server.url.clone(), "Sid (iPhone)", "ios")
}

#[test]
fn an_account_made_with_apple_revokes_its_tokens_when_deleted_in_the_app() {
    let apple = FakeApple::start();
    let server = apple_server(&apple, true);
    let token = apple_token(&server, "001.apple", "code-1");
    let ProviderSignIn::NoAccount(signup) =
        Account::sign_in_with_provider(phone(&server), &token).unwrap()
    else {
        panic!("a new Apple identity is offered an account");
    };
    assert_eq!(signup.email(), Some("x7@privaterelay.appleid.com"));
    let made = signup.create().unwrap();
    let traded = apple.calls("/auth/token");
    assert_eq!(traded.len(), 1, "the code was traded once");
    assert_eq!(traded[0]["code"], "code-1");
    assert_eq!(traded[0]["client_id"], BUNDLE);
    assert_eq!(traded[0]["grant_type"], "authorization_code");
    assert_eq!(
        traded[0]["client_secret"].split('.').count(),
        3,
        "a signed JWT"
    );

    // Deleting in the app proves the person with a fresh Sign in with Apple: its token takes the place of the first
    // (which is revoked), and the account's goes when the account does.
    let fresh = apple_token(&server, "001.apple", "code-2");
    made.account
        .delete_account_with(Reauth::Identity(&fresh))
        .unwrap();
    let mut revoked = apple.revoked(2);
    revoked.sort();
    assert_eq!(revoked, ["r-1", "r-2"]);
    assert!(
        apple
            .calls("/auth/revoke")
            .iter()
            .all(|form| form["client_id"] == BUNDLE && form["token_type_hint"] == "refresh_token")
    );
}

#[test]
fn unlinking_apple_revokes_its_token() {
    let apple = FakeApple::start();
    let server = apple_server(&apple, true);
    let made = Account::register(phone(&server), "kim@example.com", "a long password").unwrap();
    let linked = made
        .account
        .link_identity(&apple_token(&server, "002.apple", "code-1"))
        .unwrap();
    std::thread::sleep(Duration::from_millis(200));
    assert!(
        apple.calls("/auth/revoke").is_empty(),
        "nothing is revoked while it is linked"
    );
    made.account.unlink_identity(&linked.id).unwrap();
    assert_eq!(apple.revoked(1), ["r-1"]);
}

#[test]
fn without_sids_apple_key_sign_in_works_and_nothing_goes_to_apple() {
    let apple = FakeApple::start();
    let server = apple_server(&apple, false);
    let token = apple_token(&server, "003.apple", "code-1");
    let ProviderSignIn::NoAccount(signup) =
        Account::sign_in_with_provider(phone(&server), &token).unwrap()
    else {
        panic!("a new Apple identity is offered an account");
    };
    let made = signup.create().unwrap();
    made.account
        .delete_account_with(Reauth::Identity(&apple_token(
            &server,
            "003.apple",
            "code-2",
        )))
        .unwrap();
    std::thread::sleep(Duration::from_millis(300));
    assert!(apple.asked.lock().unwrap().is_empty());
}
