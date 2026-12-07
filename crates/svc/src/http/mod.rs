//! axum helpers every service uses: one error body, the bearer-token check, serving with a
//! graceful stop.

mod auth;
mod error;
mod serve;
#[cfg(test)]
mod tests;

pub use auth::{AuthFailure, AuthState, Authed, TokenAuth};
pub use error::ApiError;
pub use serve::{ServeOptions, serve, serve_with};
