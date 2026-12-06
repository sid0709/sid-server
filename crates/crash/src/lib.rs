//! The crash-report service of the Sid server.
//!
//! Sid's browser engine (CEF) writes a minidump when a process crashes and, if the person agreed,
//! uploads it with a few annotations. This service receives those uploads, keeps each dump in a
//! content-addressed file and its metadata in SQLite, groups reports by a signature taken from
//! the dump, and lets the operator (and nobody else) list, read and delete them. See
//! `docs/crash.md` for the protocol, the settings and what a minidump can contain.
//!
//! An upload needs no account: Sid also crashes while nobody is signed in. It carries a public
//! ingest key (one per product build), which keeps casual noise out; it does not make the
//! endpoint safe against a determined flood, which the rate limits and the storage cap handle.

pub mod admin;
pub mod app;
pub mod config;
pub mod ingest;
pub mod page;
pub mod prescan;
pub mod signature;
pub mod store;

pub use app::{AppState, RunError, router, run};
pub use config::{Config, IngestKey};
