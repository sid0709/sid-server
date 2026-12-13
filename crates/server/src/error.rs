//! API errors: one type, one table (`docs/protocol.md`, section 11).

use axum::{
    Json,
    http::{HeaderValue, StatusCode, header::RETRY_AFTER},
    response::{IntoResponse, Response},
};
use serde_json::{Value, json};

/// An error answer: the HTTP status, a stable code and a message for logs.
#[derive(Debug)]
pub struct ApiError {
    pub status: StatusCode,
    pub code: &'static str,
    pub message: String,
    pub retry_after: Option<u64>,
    pub extra: Option<Value>,
}

pub type ApiResult<T> = Result<T, ApiError>;

impl ApiError {
    fn new(status: StatusCode, code: &'static str, message: impl Into<String>) -> Self {
        Self {
            status,
            code,
            message: message.into(),
            retry_after: None,
            extra: None,
        }
    }

    pub fn bad_request(message: impl Into<String>) -> Self {
        Self::new(StatusCode::BAD_REQUEST, "bad_request", message)
    }

    pub fn bad_kdf() -> Self {
        Self::new(
            StatusCode::BAD_REQUEST,
            "bad_kdf",
            "key derivation parameters out of range",
        )
    }

    pub fn unauthorized() -> Self {
        Self::new(StatusCode::UNAUTHORIZED, "unauthorized", "sign in again")
    }

    pub fn invalid_credentials() -> Self {
        Self::new(
            StatusCode::UNAUTHORIZED,
            "invalid_credentials",
            "wrong email or password",
        )
    }

    pub fn invalid_refresh() -> Self {
        Self::new(
            StatusCode::UNAUTHORIZED,
            "invalid_refresh",
            "refresh token refused",
        )
    }

    pub fn forbidden() -> Self {
        Self::new(
            StatusCode::FORBIDDEN,
            "forbidden",
            "the token lacks the scope",
        )
    }

    pub fn email_unverified() -> Self {
        Self::new(
            StatusCode::FORBIDDEN,
            "email_unverified",
            "verify the email address first",
        )
    }

    pub fn registration_closed() -> Self {
        Self::new(
            StatusCode::FORBIDDEN,
            "registration_closed",
            "sign-up is closed",
        )
    }

    pub fn not_found() -> Self {
        Self::new(StatusCode::NOT_FOUND, "not_found", "not found")
    }

    pub fn unknown_collection() -> Self {
        Self::new(
            StatusCode::NOT_FOUND,
            "unknown_collection",
            "no such collection",
        )
    }

    pub fn email_taken() -> Self {
        Self::new(
            StatusCode::CONFLICT,
            "email_taken",
            "the address has an account",
        )
    }

    pub fn device_exists() -> Self {
        Self::new(
            StatusCode::CONFLICT,
            "device_exists",
            "the device id belongs to another account or key",
        )
    }

    pub fn device_limit() -> Self {
        Self::new(
            StatusCode::CONFLICT,
            "device_limit",
            "too many devices; remove one first",
        )
    }

    /// An ID token, or the identity it names, was refused (`docs/federated-sign-in.md`).
    pub fn invalid_identity() -> Self {
        Self::new(
            StatusCode::UNAUTHORIZED,
            "invalid_identity",
            "the provider's sign-in was refused",
        )
    }

    pub fn invalid_ticket() -> Self {
        Self::new(
            StatusCode::UNAUTHORIZED,
            "invalid_ticket",
            "the sign-up ticket was refused; sign in again",
        )
    }

    pub fn identity_taken() -> Self {
        Self::new(
            StatusCode::CONFLICT,
            "identity_taken",
            "the identity belongs to another account",
        )
    }

    pub fn keys_exist() -> Self {
        Self::new(
            StatusCode::CONFLICT,
            "keys_exist",
            "the account has its keys already",
        )
    }

    pub fn no_keys() -> Self {
        Self::new(
            StatusCode::CONFLICT,
            "no_keys",
            "the account has no keys yet; a device must make them",
        )
    }

    pub fn has_password() -> Self {
        Self::new(
            StatusCode::CONFLICT,
            "has_password",
            "the account has a password; use the password's recovery",
        )
    }

    pub fn no_password() -> Self {
        Self::new(
            StatusCode::CONFLICT,
            "no_password",
            "the account has no password",
        )
    }

    pub fn last_sign_in() -> Self {
        Self::new(
            StatusCode::CONFLICT,
            "last_sign_in",
            "the account would have no way left to sign in",
        )
    }

    pub fn already_enrolled() -> Self {
        Self::new(
            StatusCode::CONFLICT,
            "already_enrolled",
            "the device holds the account key already",
        )
    }

    pub fn join_claimed() -> Self {
        Self::new(
            StatusCode::CONFLICT,
            "join_claimed",
            "another device is answering this request",
        )
    }

    pub fn join_closed() -> Self {
        Self::new(
            StatusCode::CONFLICT,
            "join_closed",
            "the request was answered or ran out",
        )
    }

    pub fn payload_too_large(message: impl Into<String>) -> Self {
        Self::new(StatusCode::PAYLOAD_TOO_LARGE, "payload_too_large", message)
    }

    pub fn quota_exceeded(used: u64, limit: u64) -> Self {
        let mut error = Self::new(
            StatusCode::PAYLOAD_TOO_LARGE,
            "quota_exceeded",
            "the account's storage is full",
        );
        error.extra = Some(json!({ "used": used, "limit": limit }));
        error
    }

    pub fn rate_limited(retry_after: u64) -> Self {
        let mut error = Self::new(
            StatusCode::TOO_MANY_REQUESTS,
            "rate_limited",
            "too many requests",
        );
        error.retry_after = Some(retry_after.max(1));
        error
    }

    pub fn locked(retry_after: u64) -> Self {
        let mut error = Self::new(
            StatusCode::TOO_MANY_REQUESTS,
            "locked",
            "too many wrong tries; wait",
        );
        error.retry_after = Some(retry_after.max(1));
        error
    }

    pub fn internal(message: impl Into<String>) -> Self {
        Self::new(StatusCode::INTERNAL_SERVER_ERROR, "internal", message)
    }

    pub fn unavailable() -> Self {
        Self::new(
            StatusCode::SERVICE_UNAVAILABLE,
            "unavailable",
            "the server is busy or stopping",
        )
    }
}

impl std::fmt::Display for ApiError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "{} {}: {}",
            self.status.as_u16(),
            self.code,
            self.message
        )
    }
}

impl std::error::Error for ApiError {}

impl From<rusqlite::Error> for ApiError {
    fn from(error: rusqlite::Error) -> Self {
        // Never put row data in a log line: the error kind is enough.
        tracing::error!(kind = %sqlite_kind(&error), "database error");
        Self::internal("database error")
    }
}

fn sqlite_kind(error: &rusqlite::Error) -> String {
    match error {
        rusqlite::Error::SqliteFailure(failure, _) => format!("{:?}", failure.code),
        other => other.to_string().chars().take(40).collect(),
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let mut body = json!({ "error": { "code": self.code, "message": self.message } });
        if let Some(retry_after) = self.retry_after {
            body["error"]["retry_after"] = json!(retry_after);
        }
        if let Some(Value::Object(extra)) = self.extra {
            for (key, value) in extra {
                body["error"][key] = value;
            }
        }
        let mut response = (self.status, Json(body)).into_response();
        if let Some(retry_after) = self.retry_after
            && let Ok(value) = HeaderValue::from_str(&retry_after.to_string())
        {
            response.headers_mut().insert(RETRY_AFTER, value);
        }
        response
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn errors_carry_a_stable_code_and_retry_hints() {
        let response = ApiError::locked(30).into_response();
        assert_eq!(response.status(), StatusCode::TOO_MANY_REQUESTS);
        assert_eq!(response.headers()[RETRY_AFTER], "30");
        assert_eq!(ApiError::invalid_credentials().code, "invalid_credentials");
        assert_eq!(
            ApiError::quota_exceeded(5, 4).status,
            StatusCode::PAYLOAD_TOO_LARGE
        );
        assert_eq!(ApiError::unknown_collection().status, StatusCode::NOT_FOUND);
    }
}
