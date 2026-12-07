//! The relay as a client sees it: bytes over real sockets, an in-process relay on ephemeral ports.

mod common;

mod basics;
mod lifecycle;
mod limits;
mod refusals;
mod support;
mod upstream;
