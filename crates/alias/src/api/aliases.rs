//! Aliases and their block lists.

use super::*;

// ---- aliases -------------------------------------------------------------------------------

#[derive(Serialize)]
pub(super) struct AliasList {
    domain: String,
    limit: usize,
    address: AddressInfo,
    aliases: Vec<Alias>,
}

pub(super) async fn list_aliases(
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
pub(super) struct NewAlias {
    #[serde(default)]
    label: String,
}

pub(super) fn clean_label(label: &str) -> Result<String, ApiError> {
    let label = label.trim();
    if label.chars().count() > MAX_LABEL || label.chars().any(char::is_control) {
        return Err(ApiError::bad_request(
            "invalid_label",
            format!("A label is at most {MAX_LABEL} characters, without control characters."),
        ));
    }
    Ok(label.to_owned())
}

pub(super) async fn create_alias(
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

pub(super) fn no_such_alias() -> ApiError {
    ApiError::not_found("no_such_alias", "There is no such alias.")
}

pub(super) async fn get_alias(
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
pub(super) struct PatchAlias {
    enabled: Option<bool>,
    label: Option<String>,
}

pub(super) async fn patch_alias(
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

pub(super) async fn delete_alias(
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
pub(super) struct BlockEntry {
    id: i64,
    pattern: String,
}

pub(super) async fn list_blocks(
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
pub(super) struct NewBlock {
    /// `user@host` or `@host`
    sender: String,
}

pub(super) async fn add_block(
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

pub(super) async fn delete_block(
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
pub(super) async fn delete_account(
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
