//! The HTTP API: aliases, the real address and its confirmation, the operator's tools.
//!
//! Every `/v1` route needs `Authorization: Bearer <access token with scope alias>` from the account
//! service; the account is the token's `sub`. Errors are `{"error":{"code","message"}}`.

use std::net::SocketAddr;

use axum::{
    Json, Router,
    extract::{ConnectInfo, DefaultBodyLimit, Path, Query, State},
    http::{HeaderMap, HeaderValue, StatusCode, header},
    response::{Html, IntoResponse, Response},
    routing::{delete, get, post},
};
use lettre::{
    Message,
    message::{Mailbox, header::ContentType},
};
use serde::{Deserialize, Serialize};
use sid_svc::{
    http::{ApiError, Authed},
    ip::client_ip,
    secret::{ct_eq, random_hex},
};
use sid_token::Claims;

use crate::{
    address::{normalize, split, valid_address},
    crypto::sha256,
    outbound::{OutMail, SendError},
    service::AppState,
    store::{AddressInfo, Alias, BlockError, ConfirmOutcome, CreateError, MAX_LABEL, StoreError},
};

pub fn router(state: AppState) -> Router {
    Router::new()
        .route("/healthz", get(healthz))
        .route("/v1/address", get(get_address).put(put_address))
        .route("/v1/address/resend", post(resend_address))
        .route("/v1/aliases", get(list_aliases).post(create_alias))
        .route(
            "/v1/aliases/{id}",
            get(get_alias).patch(patch_alias).delete(delete_alias),
        )
        .route("/v1/aliases/{id}/blocks", get(list_blocks).post(add_block))
        .route("/v1/aliases/{id}/blocks/{block}", delete(delete_block))
        .route("/v1/account", delete(delete_account))
        .route("/confirm", get(confirm_page).post(confirm_submit))
        .route("/admin/stats", get(admin_stats))
        .route("/admin/complaints", post(admin_complaint))
        .route("/admin/accounts/{id}/disabled", post(admin_disable_account))
        .layer(DefaultBodyLimit::max(16 * 1024))
        .with_state(state)
}

async fn healthz() -> &'static str {
    "ok"
}

fn server_error(error: StoreError) -> ApiError {
    tracing::error!(%error, "a database call failed");
    ApiError::internal()
}

/// The account of a request, after its rate limit.
async fn account(state: &AppState, claims: &Claims) -> Result<String, ApiError> {
    state
        .limits
        .api
        .check(&claims.sub)
        .map_err(|limited| ApiError::too_many(limited.retry_after_secs()))?;
    state
        .store
        .ensure_account(&claims.sub, state.now())
        .await
        .map_err(server_error)?;
    Ok(claims.sub.clone())
}

// ---- the real address ----------------------------------------------------------------------

#[derive(Serialize)]
struct AddressBody {
    #[serde(flatten)]
    info: AddressInfo,
    domain: String,
}

async fn get_address(
    State(state): State<AppState>,
    Authed(claims): Authed,
) -> Result<Json<AddressBody>, ApiError> {
    let account = account(&state, &claims).await?;
    let info = state
        .store
        .address_info(&account)
        .await
        .map_err(server_error)?;
    Ok(Json(AddressBody {
        info,
        domain: state.config.domain.clone(),
    }))
}

#[derive(Deserialize)]
struct PutAddress {
    email: String,
}

async fn put_address(
    State(state): State<AppState>,
    Authed(claims): Authed,
    Json(body): Json<PutAddress>,
) -> Result<(StatusCode, Json<AddressBody>), ApiError> {
    let account = account(&state, &claims).await?;
    let email = body.email.trim().to_owned();
    if !valid_address(&email) {
        return Err(ApiError::bad_request(
            "invalid_address",
            "That does not look like an email address.",
        ));
    }
    if split(&email).is_some_and(|(_, domain)| domain.eq_ignore_ascii_case(&state.config.domain)) {
        return Err(ApiError::bad_request(
            "address_loop",
            "Aliases cannot forward to themselves.",
        ));
    }
    send_confirmation(&state, &account, &email).await?;
    let info = state
        .store
        .address_info(&account)
        .await
        .map_err(server_error)?;
    Ok((
        StatusCode::ACCEPTED,
        Json(AddressBody {
            info,
            domain: state.config.domain.clone(),
        }),
    ))
}

/// Makes a confirmation token for `email`, stores it, and mails the link.
async fn send_confirmation(state: &AppState, account: &str, email: &str) -> Result<(), ApiError> {
    state
        .limits
        .confirm
        .check(&account.to_owned())
        .map_err(|limited| ApiError::too_many(limited.retry_after_secs()))?;
    // The one kind of mail this service starts itself: it must not be a way to bother a stranger
    // (from many accounts) or to burn the sending reputation (from many addresses at once).
    let target = state
        .store
        .vault()
        .code("confirm-target", &[&normalize(email)], 8);
    let too_many =
        |limited: sid_svc::ratelimit::Limited| ApiError::too_many(limited.retry_after_secs());
    state
        .limits
        .confirm_target
        .check(&target)
        .map_err(too_many)?;
    state.limits.confirm_global.check(&0).map_err(too_many)?;
    let token = random_hex(16);
    state
        .store
        .set_pending_address(account, email, sha256(token.as_bytes()), state.now())
        .await
        .map_err(server_error)?;
    let link = format!("{}/confirm?token={token}", state.config.public_url);
    let raw = confirmation_message(
        &state.config.notify_from,
        email,
        &link,
        &state.config.domain,
    )
    .ok_or_else(ApiError::internal)?;
    let sent = state
        .outbound
        .send(OutMail {
            from: state.config.notify_from.clone(),
            to: email.to_owned(),
            raw,
        })
        .await;
    match sent {
        Ok(()) => Ok(()),
        Err(SendError::Permanent(_)) => Err(ApiError::bad_request(
            "address_refused",
            "The mail server refused that address.",
        )),
        Err(SendError::Temporary(reason)) => {
            tracing::warn!(%reason, "a confirmation message could not be sent");
            Err(ApiError::new(
                StatusCode::BAD_GATEWAY,
                "mail_unavailable",
                "The confirmation message could not be sent. Try again in a moment.",
            ))
        }
    }
}

/// The confirmation message: plain text, English and Korean.
pub fn confirmation_message(from: &str, to: &str, link: &str, domain: &str) -> Option<Vec<u8>> {
    let text = format!(
        "Someone (hopefully you) asked to use this address for Sid email aliases.\n\
         \n\
         To confirm, open this link:\n{link}\n\
         \n\
         The link works once, for 24 hours. If you did not ask for this, ignore this message: \
         nothing happens until the link is opened.\n\
         \n\
         ---\n\
         Sid 이메일 별칭에 이 주소를 사용하도록 요청하셨습니다.\n\
         \n\
         확인하려면 아래 링크를 여세요:\n{link}\n\
         \n\
         링크는 24시간 동안 한 번만 사용할 수 있습니다. 요청하지 않으셨다면 이 메일을 무시하세요. \
         링크를 열기 전에는 아무 일도 일어나지 않습니다.\n"
    );
    Message::builder()
        .from(from.parse::<Mailbox>().ok()?)
        .to(to.parse::<Mailbox>().ok()?)
        .subject("Confirm your address for Sid email aliases / Sid 이메일 별칭 주소 확인")
        .message_id(Some(format!("<{}@{domain}>", random_hex(12))))
        .header(ContentType::TEXT_PLAIN)
        .body(text)
        .ok()
        .map(|message| message.formatted())
}

async fn resend_address(
    State(state): State<AppState>,
    Authed(claims): Authed,
) -> Result<(StatusCode, Json<AddressBody>), ApiError> {
    let account = account(&state, &claims).await?;
    let pending = state
        .store
        .pending_address(&account)
        .await
        .map_err(server_error)?;
    let Some(email) = pending else {
        return Err(ApiError::conflict(
            "nothing_pending",
            "There is no address waiting for confirmation.",
        ));
    };
    send_confirmation(&state, &account, &email).await?;
    let info = state
        .store
        .address_info(&account)
        .await
        .map_err(server_error)?;
    Ok((
        StatusCode::ACCEPTED,
        Json(AddressBody {
            info,
            domain: state.config.domain.clone(),
        }),
    ))
}

// ---- aliases -------------------------------------------------------------------------------

#[derive(Serialize)]
struct AliasList {
    domain: String,
    limit: usize,
    address: AddressInfo,
    aliases: Vec<Alias>,
}

async fn list_aliases(
    State(state): State<AppState>,
    Authed(claims): Authed,
) -> Result<Json<AliasList>, ApiError> {
    let account = account(&state, &claims).await?;
    let address = state
        .store
        .address_info(&account)
        .await
        .map_err(server_error)?;
    let aliases = state
        .store
        .list_aliases(&account)
        .await
        .map_err(server_error)?;
    Ok(Json(AliasList {
        domain: state.config.domain.clone(),
        limit: state.config.max_aliases,
        address,
        aliases,
    }))
}

#[derive(Deserialize, Default)]
struct NewAlias {
    #[serde(default)]
    label: String,
}

fn clean_label(label: &str) -> Result<String, ApiError> {
    let label = label.trim();
    if label.chars().count() > MAX_LABEL || label.chars().any(char::is_control) {
        return Err(ApiError::bad_request(
            "invalid_label",
            format!("A label is at most {MAX_LABEL} characters, without control characters."),
        ));
    }
    Ok(label.to_owned())
}

async fn create_alias(
    State(state): State<AppState>,
    Authed(claims): Authed,
    body: Option<Json<NewAlias>>,
) -> Result<(StatusCode, Json<Alias>), ApiError> {
    let account = account(&state, &claims).await?;
    let label = clean_label(&body.map(|Json(body)| body).unwrap_or_default().label)?;
    state
        .limits
        .create
        .check(&account)
        .map_err(|limited| ApiError::too_many(limited.retry_after_secs()))?;
    match state
        .store
        .create_alias(&account, &label, state.config.max_aliases, state.now())
        .await
    {
        Ok(alias) => Ok((StatusCode::CREATED, Json(alias))),
        Err(CreateError::LimitReached) => Err(ApiError::conflict(
            "alias_limit",
            format!(
                "You have reached the limit of {} aliases. Delete one to make another.",
                state.config.max_aliases
            ),
        )),
        Err(CreateError::Store(error)) => {
            tracing::error!(%error, "an alias could not be created");
            Err(ApiError::internal())
        }
    }
}

fn no_such_alias() -> ApiError {
    ApiError::not_found("no_such_alias", "There is no such alias.")
}

async fn get_alias(
    State(state): State<AppState>,
    Authed(claims): Authed,
    Path(id): Path<String>,
) -> Result<Json<Alias>, ApiError> {
    let account = account(&state, &claims).await?;
    state
        .store
        .get_alias(&account, &id)
        .await
        .map_err(server_error)?
        .map(Json)
        .ok_or_else(no_such_alias)
}

#[derive(Deserialize)]
struct PatchAlias {
    enabled: Option<bool>,
    label: Option<String>,
}

async fn patch_alias(
    State(state): State<AppState>,
    Authed(claims): Authed,
    Path(id): Path<String>,
    Json(body): Json<PatchAlias>,
) -> Result<Json<Alias>, ApiError> {
    let account = account(&state, &claims).await?;
    let label = body.label.as_deref().map(clean_label).transpose()?;
    state
        .store
        .update_alias(&account, &id, body.enabled, label)
        .await
        .map_err(server_error)?
        .map(Json)
        .ok_or_else(no_such_alias)
}

async fn delete_alias(
    State(state): State<AppState>,
    Authed(claims): Authed,
    Path(id): Path<String>,
) -> Result<StatusCode, ApiError> {
    let account = account(&state, &claims).await?;
    if state
        .store
        .delete_alias(&account, &id, state.now())
        .await
        .map_err(server_error)?
    {
        Ok(StatusCode::NO_CONTENT)
    } else {
        Err(no_such_alias())
    }
}

#[derive(Serialize)]
struct BlockEntry {
    id: i64,
    pattern: String,
}

async fn list_blocks(
    State(state): State<AppState>,
    Authed(claims): Authed,
    Path(id): Path<String>,
) -> Result<Json<Vec<BlockEntry>>, ApiError> {
    let account = account(&state, &claims).await?;
    let blocks = state
        .store
        .list_blocks(&account, &id)
        .await
        .map_err(server_error)?
        .ok_or_else(no_such_alias)?;
    Ok(Json(
        blocks
            .into_iter()
            .map(|(id, pattern)| BlockEntry { id, pattern })
            .collect(),
    ))
}

#[derive(Deserialize)]
struct NewBlock {
    /// `user@host` or `@host`
    sender: String,
}

async fn add_block(
    State(state): State<AppState>,
    Authed(claims): Authed,
    Path(id): Path<String>,
    Json(body): Json<NewBlock>,
) -> Result<StatusCode, ApiError> {
    let account = account(&state, &claims).await?;
    let pattern = normalize(&body.sender);
    let valid = match pattern.strip_prefix('@') {
        Some(domain) => crate::config::valid_domain(domain),
        None => valid_address(&pattern),
    };
    if !valid {
        return Err(ApiError::bad_request(
            "invalid_sender",
            "Give an address (news@example.com) or a domain (@example.com).",
        ));
    }
    match state
        .store
        .add_block(&account, &id, &pattern, state.now())
        .await
        .map_err(server_error)?
    {
        Ok(()) => Ok(StatusCode::CREATED),
        Err(BlockError::NoSuchAlias) => Err(no_such_alias()),
        Err(BlockError::TooMany) => Err(ApiError::conflict(
            "block_limit",
            "That alias has as many blocked senders as it can hold.",
        )),
    }
}

async fn delete_block(
    State(state): State<AppState>,
    Authed(claims): Authed,
    Path((id, block)): Path<(String, i64)>,
) -> Result<StatusCode, ApiError> {
    let account = account(&state, &claims).await?;
    if state
        .store
        .delete_block(&account, &id, block)
        .await
        .map_err(server_error)?
    {
        Ok(StatusCode::NO_CONTENT)
    } else {
        Err(ApiError::not_found(
            "no_such_block",
            "There is no such entry.",
        ))
    }
}

/// Deletes everything of the account here: the real address, the labels, the correspondents. The
/// alias addresses stay reserved, ownerless, so that nobody else is ever given them.
async fn delete_account(
    State(state): State<AppState>,
    Authed(claims): Authed,
) -> Result<StatusCode, ApiError> {
    let account = account(&state, &claims).await?;
    state
        .store
        .delete_account(&account, state.now())
        .await
        .map_err(server_error)?;
    Ok(StatusCode::NO_CONTENT)
}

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
struct TokenQuery {
    token: Option<String>,
}

fn token_is_plausible(token: &str) -> bool {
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
async fn confirm_page(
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
struct ConfirmForm {
    token: String,
}

async fn confirm_submit(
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

// ---- the operator's tools ------------------------------------------------------------------

/// The admin token, from `Authorization: Bearer`.
fn admin(state: &AppState, headers: &HeaderMap) -> Result<(), ApiError> {
    let Some(expected) = &state.config.admin_token else {
        return Err(ApiError::not_found("not_found", "Not found."));
    };
    let given = headers
        .get(header::AUTHORIZATION)
        .and_then(|value| value.to_str().ok())
        .and_then(sid_token::bearer);
    match given {
        Some(given) if ct_eq(given.as_bytes(), expected.as_bytes()) => Ok(()),
        _ => Err(ApiError::unauthorized()),
    }
}

async fn admin_stats(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<crate::store::Stats>, ApiError> {
    admin(&state, &headers)?;
    Ok(Json(state.store.stats().await.map_err(server_error)?))
}

#[derive(Deserialize)]
struct Complaint {
    /// The alias address the complaint is about (`calm-otter-k7p2xq@alias.example`).
    alias: String,
}

/// A complaint from a feedback loop or a mail provider's notification (Amazon SES sends them as
/// SNS messages: a small relay in front of this endpoint turns them into calls). The alias is
/// switched off after `SID_ALIAS_COMPLAINT_LIMIT` of them.
async fn admin_complaint(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(body): Json<Complaint>,
) -> Result<Json<serde_json::Value>, ApiError> {
    admin(&state, &headers)?;
    let address = normalize(&body.alias);
    let local = split(&address)
        .filter(|(_, domain)| domain.eq_ignore_ascii_case(&state.config.domain))
        .map(|(local, _)| local.to_owned())
        .ok_or_else(|| ApiError::bad_request("invalid_alias", "Not an alias of this service."))?;
    match state
        .store
        .record_complaint(&local, state.config.complaint_limit)
        .await
        .map_err(server_error)?
    {
        Some((_, switched_off)) => Ok(Json(serde_json::json!({ "switched_off": switched_off }))),
        None => Err(no_such_alias()),
    }
}

#[derive(Deserialize)]
struct Disabled {
    disabled: bool,
}

/// Stops (or resumes) all forwarding for an account, for an abusive one.
async fn admin_disable_account(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<String>,
    Json(body): Json<Disabled>,
) -> Result<StatusCode, ApiError> {
    admin(&state, &headers)?;
    if state
        .store
        .set_account_disabled(&id, body.disabled)
        .await
        .map_err(server_error)?
    {
        Ok(StatusCode::NO_CONTENT)
    } else {
        Err(ApiError::not_found(
            "no_such_account",
            "There is no such account.",
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_confirmation_message_has_both_languages_the_link_and_valid_headers() {
        let raw = confirmation_message(
            "no-reply@alias.test",
            "me@example.org",
            "https://api.alias.test/confirm?token=00112233445566778899aabbccddeeff",
            "alias.test",
        )
        .unwrap();
        let text = String::from_utf8_lossy(&raw);
        assert!(text.contains("From: no-reply@alias.test"));
        assert!(text.contains("To: me@example.org"));
        assert!(text.contains("Message-ID: <"));
        assert!(text.contains("Subject: "));
        let parsed = mail_parser::MessageParser::default().parse(&raw).unwrap();
        let body = parsed.body_text(0).unwrap();
        assert!(
            body.contains("https://api.alias.test/confirm?token=00112233445566778899aabbccddeeff")
        );
        assert!(body.contains("이메일 별칭"));
        assert!(parsed.subject().unwrap().contains("확인"));
    }

    #[test]
    fn labels_are_trimmed_and_limited() {
        assert_eq!(clean_label("  Shopping ").unwrap(), "Shopping");
        assert_eq!(clean_label("").unwrap(), "");
        assert!(clean_label(&"x".repeat(MAX_LABEL + 1)).is_err());
        assert!(clean_label("a\nb").is_err());
        assert!(clean_label(&"가".repeat(MAX_LABEL)).is_ok());
    }

    #[test]
    fn tokens_in_links_have_one_shape() {
        assert!(token_is_plausible(&random_hex(16)));
        assert!(!token_is_plausible("short"));
        assert!(!token_is_plausible(&"g".repeat(32)));
        assert!(!token_is_plausible(&format!("{}\"", "a".repeat(31))));
    }
}
