//! The confirmation page: the link in the confirmation message opens it.

use super::*;

// ---- the confirmation page -----------------------------------------------------------------

const PAGE_HEAD: &str = "<!doctype html><html lang=\"en\"><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width, initial-scale=1\"><meta name=\"robots\" content=\"noindex\"><title>Sid email aliases</title><style>body{font:16px/1.5 system-ui,sans-serif;max-width:32rem;margin:4rem auto;padding:0 1rem;color:#1c1c1e}button{font:inherit;padding:.5rem 1.2rem;border-radius:.5rem;border:0;background:#2f6bff;color:#fff;cursor:pointer}@media(prefers-color-scheme:dark){body{background:#111;color:#eee}}</style></head><body>";

fn page(status: StatusCode, body: &str) -> Response {
    let mut response = (status, Html(format!("{PAGE_HEAD}{body}</body></html>"))).into_response();
    let headers = response.headers_mut();
    headers.insert(
        header::CONTENT_SECURITY_POLICY,
        HeaderValue::from_static("default-src 'none'; style-src 'unsafe-inline'; form-action 'self'; base-uri 'none'; frame-ancestors 'none'"),
    );
    headers.insert(
        header::REFERRER_POLICY,
        HeaderValue::from_static("no-referrer"),
    );
    headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    headers.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    response
}

#[derive(Deserialize)]
pub(super) struct TokenQuery {
    token: Option<String>,
}

pub(super) fn token_is_plausible(token: &str) -> bool {
    token.len() == 32 && token.bytes().all(|byte| byte.is_ascii_hexdigit())
}

fn web_limit(state: &AppState, peer: SocketAddr, headers: &HeaderMap) -> Result<(), Box<Response>> {
    let forwarded = headers
        .get("x-forwarded-for")
        .and_then(|value| value.to_str().ok());
    let ip = client_ip(peer.ip(), forwarded, state.config.trust_proxy_hops);
    state.limits.web.check(&state.limits.key(ip)).map_err(|_| {
        Box::new(page(
            StatusCode::TOO_MANY_REQUESTS,
            "<p>Too many requests. Try again in a minute.</p>",
        ))
    })
}

/// The page the link in the confirmation message opens. It only shows a button: the address is
/// confirmed by pressing it, so that a program that opens every link in a message (a mail
/// scanner) does not confirm anything.
pub(super) async fn confirm_page(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Query(query): Query<TokenQuery>,
) -> Response {
    if let Err(response) = web_limit(&state, peer, &headers) {
        return *response;
    }
    match query.token.filter(|token| token_is_plausible(token)) {
        Some(token) => page(
            StatusCode::OK,
            &format!(
                "<h1>Confirm your address</h1><p>Press the button to use this address for Sid email aliases.</p><p lang=\"ko\">Sid 이메일 별칭에 이 주소를 사용하려면 버튼을 누르세요.</p><form method=\"post\" action=\"/confirm\"><input type=\"hidden\" name=\"token\" value=\"{token}\"><button type=\"submit\">Confirm / 확인</button></form>"
            ),
        ),
        None => page(
            StatusCode::BAD_REQUEST,
            "<h1>This link is not valid</h1><p>Ask for a new confirmation message in Sid.</p>",
        ),
    }
}

#[derive(Deserialize)]
pub(super) struct ConfirmForm {
    token: String,
}

pub(super) async fn confirm_submit(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    axum::Form(form): axum::Form<ConfirmForm>,
) -> Response {
    if let Err(response) = web_limit(&state, peer, &headers) {
        return *response;
    }
    if !token_is_plausible(&form.token) {
        return page(
            StatusCode::BAD_REQUEST,
            "<h1>This link is not valid</h1><p>Ask for a new confirmation message in Sid.</p>",
        );
    }
    match state
        .store
        .confirm_address(sha256(form.token.as_bytes()), state.now())
        .await
    {
        Ok(ConfirmOutcome::Confirmed) => page(
            StatusCode::OK,
            "<h1>Address confirmed</h1><p>Your aliases now forward to it. You can close this page.</p><p lang=\"ko\">주소가 확인되었습니다. 이제 별칭이 이 주소로 전달됩니다. 이 페이지를 닫아도 됩니다.</p>",
        ),
        Ok(ConfirmOutcome::Invalid) => page(
            StatusCode::GONE,
            "<h1>This link has been used or has expired</h1><p>Ask for a new confirmation message in Sid.</p><p lang=\"ko\">이 링크는 이미 사용되었거나 만료되었습니다. Sid에서 새 확인 메일을 요청하세요.</p>",
        ),
        Err(error) => {
            tracing::error!(%error, "a confirmation could not be saved");
            page(
                StatusCode::INTERNAL_SERVER_ERROR,
                "<h1>Something went wrong</h1><p>Try again in a moment.</p>",
            )
        }
    }
}
