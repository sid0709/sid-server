use std::{io, net::SocketAddr, sync::Arc, time::Duration};

use super::*;
use crate::{shutdown::Shutdown, time::unix_now};
use axum::{
    Router,
    body::Body,
    extract::{ConnectInfo, State},
    http::{
        Request, StatusCode,
        header::{AUTHORIZATION, RETRY_AFTER, WWW_AUTHENTICATE},
    },
    response::IntoResponse,
    routing::get,
};
use sid_token::{Claims, Signer, Verifier, scope};

const NOW: u64 = 1_800_000_000;

struct App(TokenAuth);
impl AuthState for Arc<App> {
    fn token_auth(&self) -> &TokenAuth {
        &self.0
    }
}

fn token(scopes: &[&str], signer: &Signer) -> String {
    signer.sign(&Claims {
        sub: "acct_1".into(),
        dev: "dev_1".into(),
        scp: scopes.iter().map(|scope| (*scope).to_owned()).collect(),
        iat: unix_now(),
        exp: unix_now() + 900,
    })
}

#[test]
fn headers_are_checked_for_token_and_scope() {
    let signer = Signer::from_seed([3; 32]);
    let auth = TokenAuth::new(
        Verifier::from_public_key(signer.public_key()).unwrap(),
        scope::ALIAS,
    );
    let good = signer.sign(&Claims {
        sub: "a".into(),
        dev: "d".into(),
        scp: vec![scope::ALIAS.into()],
        iat: NOW,
        exp: NOW + 60,
    });
    assert_eq!(
        auth.check_header(Some(&format!("Bearer {good}")), NOW)
            .unwrap()
            .sub,
        "a"
    );
    assert_eq!(auth.check_header(None, NOW), Err(AuthFailure::Invalid));
    assert_eq!(
        auth.check_header(Some("Basic abc"), NOW),
        Err(AuthFailure::Invalid)
    );
    assert_eq!(
        auth.check_header(Some(&format!("Bearer {good}")), NOW + 61),
        Err(AuthFailure::Invalid)
    );
    let other = signer.sign(&Claims {
        sub: "a".into(),
        dev: "d".into(),
        scp: vec![scope::RELAY.into()],
        iat: NOW,
        exp: NOW + 60,
    });
    assert_eq!(
        auth.check_header(Some(&format!("Bearer {other}")), NOW),
        Err(AuthFailure::WrongScope)
    );
}

#[tokio::test]
async fn the_extractor_answers_401_403_and_lets_good_tokens_in() {
    use tower_service::Service as _;
    let signer = Signer::from_seed([4; 32]);
    let state = Arc::new(App(TokenAuth::new(
        Verifier::from_public_key(signer.public_key()).unwrap(),
        scope::ALIAS,
    )));
    async fn who(Authed(claims): Authed, State(_): State<Arc<App>>) -> String {
        claims.sub
    }
    let mut app: Router = Router::new().route("/who", get(who)).with_state(state);
    let call = |app: &mut Router, header: Option<String>| {
        let mut request = Request::builder().uri("/who");
        if let Some(header) = header {
            request = request.header(AUTHORIZATION, header);
        }
        app.call(request.body(Body::empty()).unwrap())
    };
    let response = call(&mut app, None).await.unwrap();
    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
    assert_eq!(response.headers()[WWW_AUTHENTICATE], "Bearer");
    let relay_only = token(&[scope::RELAY], &signer);
    let response = call(&mut app, Some(format!("Bearer {relay_only}")))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::FORBIDDEN);
    let good = token(&[scope::ALIAS], &signer);
    let response = call(&mut app, Some(format!("Bearer {good}")))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
}

async fn start(
    options: ServeOptions,
) -> (
    SocketAddr,
    Shutdown,
    tokio::task::JoinHandle<io::Result<()>>,
) {
    async fn hello(ConnectInfo(peer): ConnectInfo<SocketAddr>) -> String {
        format!("hello {}", peer.ip())
    }
    async fn slow() -> &'static str {
        tokio::time::sleep(Duration::from_millis(400)).await;
        "done"
    }
    let app = Router::new()
        .route("/hello", get(hello))
        .route("/slow", get(slow));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let shutdown = Shutdown::new();
    let task = tokio::spawn(serve_with(listener, app, shutdown.clone(), options));
    (addr, shutdown, task)
}

async fn get_text(addr: SocketAddr, path: &str) -> String {
    use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
    let mut stream = tokio::net::TcpStream::connect(addr).await.unwrap();
    stream
        .write_all(
            format!("GET {path} HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n").as_bytes(),
        )
        .await
        .unwrap();
    let mut text = String::new();
    stream.read_to_string(&mut text).await.unwrap();
    text
}

#[tokio::test]
async fn a_client_that_dribbles_its_request_head_is_cut_off() {
    use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
    let (addr, shutdown, task) = start(ServeOptions {
        header_timeout: Duration::from_millis(300),
        ..ServeOptions::default()
    })
    .await;
    assert!(get_text(addr, "/hello").await.ends_with("hello 127.0.0.1"));
    let mut stream = tokio::net::TcpStream::connect(addr).await.unwrap();
    stream
        .write_all(b"GET /hello HTTP/1.1\r\nHost: x\r\n")
        .await
        .unwrap();
    // The rest of the head never comes: the server closes the connection by itself.
    let mut rest = Vec::new();
    let outcome =
        tokio::time::timeout(Duration::from_secs(5), stream.read_to_end(&mut rest)).await;
    assert!(outcome.is_ok(), "the half-sent request was held open");
    shutdown.trigger();
    task.await.unwrap().unwrap();
}

#[tokio::test]
async fn connections_over_the_cap_are_closed_and_a_stop_lets_requests_finish() {
    use tokio::io::AsyncReadExt as _;
    let (addr, shutdown, task) = start(ServeOptions {
        max_connections: 2,
        ..ServeOptions::default()
    })
    .await;
    // Two idle connections fill the cap; a third is closed at once.
    let (_a, _b) = (
        tokio::net::TcpStream::connect(addr).await.unwrap(),
        tokio::net::TcpStream::connect(addr).await.unwrap(),
    );
    tokio::time::sleep(Duration::from_millis(100)).await;
    let mut third = tokio::net::TcpStream::connect(addr).await.unwrap();
    let mut buf = [0u8; 1];
    let read = tokio::time::timeout(Duration::from_secs(5), third.read(&mut buf)).await;
    assert!(matches!(read, Ok(Ok(0)) | Ok(Err(_))), "{read:?}");
    drop((_a, _b));
    tokio::time::sleep(Duration::from_millis(100)).await;

    // A request in flight when the stop comes still gets its answer.
    let slow = tokio::spawn(get_text(addr, "/slow"));
    tokio::time::sleep(Duration::from_millis(100)).await;
    shutdown.trigger();
    assert!(slow.await.unwrap().ends_with("done"));
    tokio::time::timeout(Duration::from_secs(10), task)
        .await
        .expect("the server stops")
        .unwrap()
        .unwrap();
}

#[tokio::test]
async fn errors_have_one_body_and_a_retry_after() {
    let response = ApiError::too_many(30).into_response();
    assert_eq!(response.status(), StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(response.headers()[RETRY_AFTER], "30");
    let bytes = axum::body::to_bytes(response.into_body(), 4096)
        .await
        .unwrap();
    let value: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(value["error"]["code"], "rate_limited");
}
