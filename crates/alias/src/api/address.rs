//! The real address of an account, and its confirmation by mail.

use super::*;

// ---- the real address ----------------------------------------------------------------------

#[derive(Serialize)]
pub(super) struct AddressBody {
    #[serde(flatten)]
    info: AddressInfo,
    domain: String,
}

pub(super) async fn get_address(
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
pub(super) struct PutAddress {
    email: String,
}

pub(super) async fn put_address(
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

pub(super) async fn resend_address(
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
