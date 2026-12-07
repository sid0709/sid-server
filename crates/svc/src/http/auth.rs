//! The bearer-token check and the extractor that applies it.

use axum::{
    extract::FromRequestParts,
    http::{header::AUTHORIZATION, request::Parts},
};
use sid_token::{Claims, TokenError, Verifier, bearer};

use super::ApiError;
use crate::{
    config::{ConfigError, Env},
    time::unix_now,
};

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
