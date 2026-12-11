//! The HTTP API: who may call it, what it refuses, how the address confirmation works.

#[path = "api/access.rs"]
mod access;
#[path = "api/account.rs"]
mod account;
#[path = "api/aliases.rs"]
mod aliases;
mod common;
#[path = "api/confirmation.rs"]
mod confirmation;
