//! The website's account page against the real service: the requests `account-web` (the WebAssembly module the page
//! runs) writes must be accepted by sid-server and must make an account the apps can open, exactly as the page sends
//! them (web/lib/account/flows.ts).

use account::Account;
use serde_json::{Value, json};
use sid_interop::TestServer;

const EMAIL: &str = "web@example.com";
const PASSWORD: &str = "a long web password";

/// One request to the service: status and JSON body (`null` when there is none).
fn call(server: &TestServer, method: &str, path: &str, body: Option<Value>, token: Option<&str>) -> (u16, Value) {
    let agent: ureq::Agent = ureq::Agent::config_builder().http_status_as_error(false).build().into();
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
        ("DELETE", None) => agent.delete(&url).header("Authorization", bearer.as_deref().unwrap_or("")).call(),
        (method, body) => {
            let text = body.unwrap_or(Value::Null).to_string();
            let request = match method {
                "POST" => agent.post(&url),
                "PATCH" => agent.patch(&url),
                other => panic!("no {other} here"),
            };
            let request = request.content_type("application/json");
            match &bearer {
                Some(bearer) => request.header("Authorization", bearer).send(text.as_bytes()),
                None => request.send(text.as_bytes()),
            }
        }
    }
    .expect("the service answers");
    let status = response.status().as_u16();
    let text = response.body_mut().read_to_string().unwrap_or_default();
    (status, serde_json::from_str(&text).unwrap_or(Value::Null))
}

/// What the page's worker answers for one request to the module.
fn keys(request: Value) -> Value {
    let answer: Value = serde_json::from_str(&account_web::run(&request.to_string())).unwrap();
    assert!(answer.get("error").is_none(), "{answer}");
    answer["ok"].clone()
}

/// The page trades a sign-in's tokens for ones that may only manage the account (lib/account/api.ts `narrow`).
fn narrow(server: &TestServer, session: &Value) -> String {
    let (status, answer) = call(
        server,
        "POST",
        "/v1/sessions/refresh",
        Some(json!({ "refresh_token": session["refresh_token"], "scopes": ["account"] })),
        None,
    );
    assert_eq!(status, 200, "{answer}");
    assert_eq!(answer["session"]["scopes"], json!(["account"]));
    answer["session"]["access_token"].as_str().unwrap().to_owned()
}

fn sign_up_on_the_web(server: &TestServer) -> (String, String) {
    let (_, info) = call(server, "GET", "/v1/info", None, None);
    let made = keys(json!({
        "op": "register", "email": EMAIL, "password": PASSWORD, "kdf": info["kdf"], "device_name": "Sid website",
    }));
    let (status, answer) = call(server, "POST", "/v1/accounts", Some(made["body"].clone()), None);
    assert_eq!(status, 201, "{answer}");
    let token = narrow(server, &answer["session"]);
    (token, made["recovery_key"].as_str().unwrap().to_owned())
}

#[test]
fn an_account_made_on_the_website_opens_in_the_app() {
    let server = TestServer::start();
    let (token, _) = sign_up_on_the_web(&server);

    // The narrowed session manages the account and nothing else.
    let (status, account) = call(&server, "GET", "/v1/account", None, Some(&token));
    assert_eq!((status, account["email"].as_str()), (200, Some(EMAIL)));
    let (status, _) = call(&server, "GET", "/v1/sync/bookmarks?after=0", None, Some(&token));
    assert_eq!(status, 403);

    // The app signs in with the same email and password, and trusts the website's device key.
    let mac = Account::login(server.config("MacBook"), EMAIL, PASSWORD).expect("the app opens the web account");
    let devices = mac.devices().unwrap();
    let web = devices.iter().find(|device| device.name == "Sid website").expect("the website is a device");
    assert!(web.verified, "the website's key proof checks out in the app");
}

#[test]
fn a_website_sign_in_proves_its_device_like_the_apps() {
    let server = TestServer::start();
    let registration = Account::register(server.config("MacBook"), EMAIL, PASSWORD).unwrap();

    let (_, prelogin) = call(&server, "POST", "/v1/accounts/prelogin", Some(json!({ "email": EMAIL })), None);
    let begun = keys(json!({
        "op": "login", "email": EMAIL, "password": PASSWORD, "kdf": prelogin["kdf"], "device_name": "Sid website",
    }));
    let (status, answer) = call(&server, "POST", "/v1/sessions", Some(begun["body"].clone()), None);
    assert_eq!(status, 200, "{answer}");
    let device_id = answer["device_id"].as_str().unwrap();
    let proof = keys(json!({
        "op": "login_proof", "email": EMAIL, "wrapped_ak": answer["wrapped_ak"], "device_id": device_id,
    }));
    let full = answer["session"]["access_token"].as_str().unwrap();
    let (status, _) = call(&server, "PATCH", &format!("/v1/devices/{device_id}"), Some(proof), Some(full));
    assert_eq!(status, 204);
    let token = narrow(&server, &answer["session"]);

    let devices = registration.account.devices().unwrap();
    assert!(devices.iter().any(|device| device.id == device_id && device.verified));

    // Signing out removes the website's device.
    let (status, _) = call(&server, "DELETE", "/v1/sessions", None, Some(&token));
    assert_eq!(status, 204);
    assert!(registration.account.devices().unwrap().iter().all(|device| device.id != device_id));
}

#[test]
fn the_websites_recovery_key_works_in_the_app() {
    let server = TestServer::start();
    let (_, recovery_key) = sign_up_on_the_web(&server);
    Account::recover(server.config("iPhone"), EMAIL, &recovery_key, "a brand new password").expect("recovery works");
    assert!(Account::login(server.config("MacBook"), EMAIL, "a brand new password").is_ok());
}

#[test]
fn deleting_on_the_website_deletes_the_account() {
    let server = TestServer::start();
    let (token, _) = sign_up_on_the_web(&server);
    let (_, account) = call(&server, "GET", "/v1/account", None, Some(&token));

    let wrong = keys(json!({ "op": "auth_key", "email": EMAIL, "password": "not the password", "kdf": account["kdf"] }));
    let (status, _) = call(&server, "POST", "/v1/account/delete", Some(wrong), Some(&token));
    assert_eq!(status, 401);

    let right = keys(json!({ "op": "auth_key", "email": EMAIL, "password": PASSWORD, "kdf": account["kdf"] }));
    let (status, _) = call(&server, "POST", "/v1/account/delete", Some(right), Some(&token));
    assert_eq!(status, 204);
    assert!(Account::login(server.config("MacBook"), EMAIL, PASSWORD).is_err());
}
