//! The service through its HTTP interface, in-process (no sockets except where a test streams events). The
//! client library is not used here: keys and ciphertext are random bytes, because the server treats them as such.
//! The interop suite (`interop/`) runs the real client against the real service.

use std::sync::Arc;

use axum::{
    Router,
    body::Body,
    http::{HeaderMap, Request, StatusCode},
};
use serde_json::{Value, json};
use sid_server::{
    AppState, Config, app, build_state_with,
    mail::MemoryMailer,
    maintenance,
    push::NoPush,
    util::{encode, random_bytes, random_id},
};
use tower::ServiceExt;

#[path = "api/lifecycle.rs"]
mod lifecycle;
#[path = "api/passwords.rs"]
mod passwords;
#[path = "api/requests.rs"]
mod requests;
#[path = "api/send_tab.rs"]
mod send_tab;
#[path = "api/sessions.rs"]
mod sessions;
#[path = "api/support.rs"]
mod support;
#[path = "api/sync.rs"]
mod sync;

use support::*;
