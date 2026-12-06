//! axum helpers every service uses: one error body, the bearer-token check, serving with a
//! graceful stop.

use std::{io, net::SocketAddr, sync::Arc, time::Duration};

use axum::{
    Json, Router,
    extract::FromRequestParts,
    http::{
        HeaderValue, StatusCode,
        header::{AUTHORIZATION, RETRY_AFTER, WWW_AUTHENTICATE},
        request::Parts,
    },
    response::{IntoResponse, Response},
};
use hyper_util::{
    rt::{TokioExecutor, TokioIo, TokioTimer},
    server::{conn::auto::Builder as AutoBuilder, graceful::GracefulShutdown},
    service::TowerToHyperService,
};
use serde::Serialize;
use sid_token::{Claims, TokenError, Verifier, bearer};
use tokio::sync::Semaphore;
use tower_service::Service as _;

use crate::{
    config::{ConfigError, Env},
    shutdown::Shutdown,
    time::unix_now,
};

/// An error as the clients see it: a status, a stable machine-readable code and a sentence.
///
/// ```json
/// { "error": { "code": "rate_limited", "message": "Too many requests, try again later." } }
/// ```
#[derive(Debug)]
pub struct ApiError {
    pub status: StatusCode,
    pub code: &'static str,
    pub message: String,
    pub retry_after: Option<u64>,
}

#[derive(Serialize)]
struct ErrorBody<'a> {
    error: ErrorInner<'a>,
}

#[derive(Serialize)]
struct ErrorInner<'a> {
    code: &'a str,
    message: &'a str,
}

impl ApiError {
    pub fn new(status: StatusCode, code: &'static str, message: impl Into<String>) -> Self {
        Self {
            status,
            code,
            message: message.into(),
            retry_after: None,
        }
    }

    pub fn bad_request(code: &'static str, message: impl Into<String>) -> Self {
        Self::new(StatusCode::BAD_REQUEST, code, message)
    }

    pub fn unauthorized() -> Self {
        Self::new(
            StatusCode::UNAUTHORIZED,
            "unauthorized",
            "A valid access token is required.",
        )
    }

    pub fn forbidden(code: &'static str, message: impl Into<String>) -> Self {
        Self::new(StatusCode::FORBIDDEN, code, message)
    }

    pub fn not_found(code: &'static str, message: impl Into<String>) -> Self {
        Self::new(StatusCode::NOT_FOUND, code, message)
    }

    pub fn conflict(code: &'static str, message: impl Into<String>) -> Self {
        Self::new(StatusCode::CONFLICT, code, message)
    }

    pub fn too_many(retry_after_secs: u64) -> Self {
        Self {
            retry_after: Some(retry_after_secs),
            ..Self::new(
                StatusCode::TOO_MANY_REQUESTS,
                "rate_limited",
                "Too many requests, try again later.",
            )
        }
    }

    /// A failure that is the server's fault. The cause is logged by the caller, never sent.
    pub fn internal() -> Self {
        Self::new(
            StatusCode::INTERNAL_SERVER_ERROR,
            "internal",
            "Something went wrong on the server.",
        )
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let body = Json(ErrorBody {
            error: ErrorInner {
                code: self.code,
                message: &self.message,
            },
        });
        let mut response = (self.status, body).into_response();
        if let Some(seconds) = self.retry_after
            && let Ok(value) = HeaderValue::from_str(&seconds.to_string())
        {
            response.headers_mut().insert(RETRY_AFTER, value);
        }
        if self.status == StatusCode::UNAUTHORIZED {
            response
                .headers_mut()
                .insert(WWW_AUTHENTICATE, HeaderValue::from_static("Bearer"));
        }
        response
    }
}

/// Checks `Authorization: Bearer <access token>` for one scope.
#[derive(Clone)]
pub struct TokenAuth {
    verifier: Verifier,
    scope: &'static str,
}

/// Why a request was not let in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AuthFailure {
    /// No usable token (absent, malformed, forged, expired): the same answer for all of them.
    Invalid,
    /// A genuine token that is not for this service.
    WrongScope,
}

impl TokenAuth {
    pub fn new(verifier: Verifier, scope: &'static str) -> Self {
        Self { verifier, scope }
    }

    /// The account service's public key from `SID_TOKEN_PUBLIC_KEY`.
    pub fn from_env(env: &Env, scope: &'static str) -> Result<Self, ConfigError> {
        let text = env.require("SID_TOKEN_PUBLIC_KEY")?;
        let verifier = Verifier::from_base64(text).map_err(|_| {
            ConfigError::invalid("SID_TOKEN_PUBLIC_KEY", "expected 32 bytes as base64")
        })?;
        Ok(Self::new(verifier, scope))
    }

    pub fn scope(&self) -> &'static str {
        self.scope
    }

    /// The claims of the token in an `Authorization` header value, at time `now`.
    pub fn check_header(&self, header: Option<&str>, now: u64) -> Result<Claims, AuthFailure> {
        let token = header.and_then(bearer).ok_or(AuthFailure::Invalid)?;
        self.check_token(token, now)
    }

    pub fn check_token(&self, token: &str, now: u64) -> Result<Claims, AuthFailure> {
        match self.verifier.verify_scope(token, now, self.scope) {
            Ok(claims) => Ok(claims),
            Err(TokenError::MissingScope) => Err(AuthFailure::WrongScope),
            Err(_) => Err(AuthFailure::Invalid),
        }
    }
}

/// Router state that can check tokens.
pub trait AuthState {
    fn token_auth(&self) -> &TokenAuth;
}

/// An extractor: the request's valid access token, or a 401 / 403 answer.
pub struct Authed(pub Claims);

impl<S: AuthState + Send + Sync> FromRequestParts<S> for Authed {
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, Self::Rejection> {
        let header = parts
            .headers
            .get(AUTHORIZATION)
            .and_then(|value| value.to_str().ok());
        match state.token_auth().check_header(header, unix_now()) {
            Ok(claims) => Ok(Self(claims)),
            Err(AuthFailure::Invalid) => Err(ApiError::unauthorized()),
            Err(AuthFailure::WrongScope) => Err(ApiError::forbidden(
                "wrong_scope",
                "This token is not for this service.",
            )),
        }
    }
}

/// How a server treats connections.
#[derive(Clone, Copy, Debug)]
pub struct ServeOptions {
    /// How long a client may take to send the head of a request. A client that dribbles it out
    /// is cut off (the usual slow-connection attack holds a socket for as long as it is let).
    pub header_timeout: Duration,
    /// Connections open at once; one more is closed at once.
    pub max_connections: usize,
    /// After a stop is asked for, how long requests in flight may take to finish.
    pub drain: Duration,
}

impl Default for ServeOptions {
    fn default() -> Self {
        Self {
            header_timeout: Duration::from_secs(10),
            max_connections: 10_000,
            drain: Duration::from_secs(30),
        }
    }
}

/// Serves `app` on `listener` until `shutdown` fires, letting requests in flight finish.
/// Handlers can read the peer address with `ConnectInfo<SocketAddr>`.
pub async fn serve(
    listener: tokio::net::TcpListener,
    app: Router,
    shutdown: Shutdown,
) -> io::Result<()> {
    serve_with(listener, app, shutdown, ServeOptions::default()).await
}

/// [`serve`] with its limits chosen.
///
/// `axum::serve` sets no timer on its connections, so hyper's header timeout never runs and a
/// client that sends half a request head keeps its socket forever; this loop sets one, and
/// counts connections.
pub async fn serve_with(
    listener: tokio::net::TcpListener,
    app: Router,
    shutdown: Shutdown,
    options: ServeOptions,
) -> io::Result<()> {
    let mut make_service = app.into_make_service_with_connect_info::<SocketAddr>();
    let slots = Arc::new(Semaphore::new(options.max_connections.max(1)));
    let graceful = GracefulShutdown::new();
    loop {
        let accepted = tokio::select! {
            () = shutdown.wait() => break,
            accepted = listener.accept() => accepted,
        };
        let (stream, peer) = match accepted {
            Ok(pair) => pair,
            Err(_) => {
                // Out of file handles, say: wait rather than spin.
                tokio::time::sleep(Duration::from_millis(100)).await;
                continue;
            }
        };
        let Ok(permit) = Arc::clone(&slots).try_acquire_owned() else {
            // Full: refuse by closing, which costs nothing to hold.
            drop(stream);
            continue;
        };
        let _ = stream.set_nodelay(true);
        let service = match make_service.call(peer).await {
            Ok(service) => TowerToHyperService::new(service),
            Err(never) => match never {},
        };
        let mut builder = AutoBuilder::new(TokioExecutor::new());
        builder
            .http1()
            .timer(TokioTimer::new())
            .header_read_timeout(options.header_timeout);
        let connection = graceful.watch(
            builder
                .serve_connection_with_upgrades(TokioIo::new(stream), service)
                .into_owned(),
        );
        tokio::spawn(async move {
            let _permit = permit;
            let _ = connection.await;
        });
    }
    // No new connections; give the requests in flight time to finish.
    let _ = tokio::time::timeout(options.drain, graceful.shutdown()).await;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::{
        Router,
        body::Body,
        extract::{ConnectInfo, State},
        http::Request,
        routing::get,
    };
    use sid_token::{Signer, scope};
    use std::sync::Arc;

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
}
