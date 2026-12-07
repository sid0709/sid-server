//! The relay as a client sees it: bytes over real sockets, an in-process relay on ephemeral ports.

mod common;

// The topic modules live in `tests/tunnels/`; a test crate root looks for submodules next to
// itself, so each one names its file.
#[path = "tunnels/basics.rs"]
mod basics;
#[path = "tunnels/lifecycle.rs"]
mod lifecycle;
#[path = "tunnels/limits.rs"]
mod limits;
#[path = "tunnels/refusals.rs"]
mod refusals;
#[path = "tunnels/support.rs"]
mod support;
#[path = "tunnels/upstream.rs"]
mod upstream;
