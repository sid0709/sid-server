//! The HTTP API: who may call it, what it refuses, how the address confirmation works.


mod common;
#[path = "api/access.rs"]
mod access;
#[path = "api/confirmation.rs"]
mod confirmation;
#[path = "api/aliases.rs"]
mod aliases;
#[path = "api/account.rs"]
mod account;
