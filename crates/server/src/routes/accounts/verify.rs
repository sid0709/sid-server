//! Email verification: mailing the link, the confirmation page and the token check.

use axum::{
    extract::State,
    http::{StatusCode, header},
    response::{Html, IntoResponse, Response},
};
use serde::Deserialize;
use serde_json::Value;
use sid_token::scope;

use super::manage::load_account;
use crate::{
    auth::{Auth, ClientAddr},
    config::EmailVerification,
    error::{ApiError, ApiResult},
    mail,
    routes::ApiQuery,
    state::AppState,
    store::{accounts, tokens},
    util::{decode_exact, encode, random_bytes, sha256},
};

/// Makes a verification token and mails the link. Failures are logged (without the address) and not reported: the
/// person can ask for the mail again.
pub(super) async fn send_verification_mail(state: &AppState, account: &str, email: &str) {
    let token = random_bytes::<32>();
    let hash = sha256(&token);
    let expires_at = state.clock.now() + 24 * 3600;
    let id = account.to_owned();
    let stored = state
        .db
        .run(move |conn| {
            let tx = conn.transaction()?;
            tokens::insert_action(&tx, &hash, &id, "verify_email", expires_at)?;
            tx.commit()?;
            Ok(())
        })
        .await;
    if stored.is_err() {
        return;
    }
    let link = format!(
        "{}/v1/verify?token={}",
        state.config.public_url,
        encode(token)
    );
    let message = mail::verification_mail(email, &link);
    let mailer = state.mailer.clone();
    let sent = tokio::task::spawn_blocking(move || mailer.send(message)).await;
    if !matches!(sent, Ok(Ok(()))) {
        tracing::warn!("verification mail could not be sent");
    }
}

pub async fn send_verification(State(state): State<AppState>, auth: Auth) -> ApiResult<StatusCode> {
    auth.require(scope::ACCOUNT)?;
    if state.config.email_verification == EmailVerification::Off {
        return Err(ApiError::bad_request(
            "this server does not verify addresses",
        ));
    }
    state.rate(&format!("verify:{}", auth.account_id), 3, 3600)?;
    let account = load_account(&state, &auth).await?;
    if account.verified_at.is_some() {
        return Ok(StatusCode::NO_CONTENT);
    }
    // A provider account's address is the provider's, verified there; one without an address has nothing to verify.
    let Some(email) = &account.email else {
        return Err(ApiError::bad_request("the account has no address"));
    };
    send_verification_mail(&state, &account.id, email).await;
    Ok(StatusCode::ACCEPTED)
}

#[derive(Deserialize)]
pub struct VerifyQuery {
    token: String,
}

fn is_token(text: &str) -> bool {
    text.len() == 43 && decode_exact(text, 32).is_some()
}

/// The page the mailed link opens: a button that confirms (so a mail scanner that opens links does not).
pub async fn verify_page(ApiQuery(query): ApiQuery<VerifyQuery>) -> Response {
    if !is_token(&query.token) {
        return (
            StatusCode::BAD_REQUEST,
            Html("<p>This link is not valid.</p>"),
        )
            .into_response();
    }
    Html(format!(
        "<!doctype html><meta charset=utf-8><meta name=viewport content=\"width=device-width\"><title>Sid</title>\
         <body style=\"font-family:system-ui;max-width:28rem;margin:4rem auto;padding:0 1rem\">\
         <h1>Confirm your email address</h1>\
         <form method=post action=\"/v1/verify\"><input type=hidden name=token value=\"{}\">\
         <button style=\"font-size:1rem;padding:.6rem 1.2rem\">Confirm</button></form></body>",
        query.token
    ))
    .into_response()
}

/// Confirms an address: JSON `{"token"}` from an app, or the form the page above posts.
pub async fn verify(
    State(state): State<AppState>,
    ClientAddr(address): ClientAddr,
    headers: axum::http::HeaderMap,
    body: axum::body::Bytes,
) -> Response {
    if let Err(error) = state.rate(&format!("verify-token:{address}"), 20, 3600) {
        return error.into_response();
    }
    let is_json = headers
        .get(header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .is_some_and(|value| value.starts_with("application/json"));
    let token = if is_json {
        serde_json::from_slice::<Value>(&body)
            .ok()
            .and_then(|value| {
                value
                    .get("token")
                    .and_then(Value::as_str)
                    .map(str::to_owned)
            })
    } else {
        std::str::from_utf8(&body)
            .ok()
            .and_then(|text| text.split('&').find_map(|pair| pair.strip_prefix("token=")))
            .map(str::to_owned)
    };
    let Some(token) = token.filter(|token| is_token(token)) else {
        return ApiError::bad_request("token").into_response();
    };
    let hash = sha256(&decode_exact(&token, 32).unwrap_or_default());
    let now = state.clock.now();
    let confirmed = state
        .db
        .run(move |conn| {
            let tx = conn.transaction()?;
            let Some(account) = tokens::take_action(&tx, &hash, "verify_email", now)? else {
                return Ok(false);
            };
            accounts::mark_verified(&tx, &account, now)?;
            tx.commit()?;
            Ok(true)
        })
        .await;
    match confirmed {
        Ok(true) if is_json => StatusCode::NO_CONTENT.into_response(),
        Ok(true) => Html("<!doctype html><meta charset=utf-8><title>Sid</title><body style=\"font-family:system-ui;max-width:28rem;margin:4rem auto\"><h1>Your address is confirmed</h1><p>You can close this page.</p></body>").into_response(),
        Ok(false) => ApiError::bad_request("the link is not valid or has expired").into_response(),
        Err(error) => error.into_response(),
    }
}
