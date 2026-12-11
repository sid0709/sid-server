//! Mail through the whole service: the HTTP API sets things up, an SMTP client plays the sending
//! server, and a recording outbound relay shows what would be sent to the real address.

#[path = "flow/bounces.rs"]
mod bounces;
mod common;
#[path = "flow/content.rs"]
mod content;
#[path = "flow/edge_cases.rs"]
mod edge_cases;
#[path = "flow/forwarding.rs"]
mod forwarding;
#[path = "flow/limits.rs"]
mod limits;
#[path = "flow/refusals.rs"]
mod refusals;
#[path = "flow/replies.rs"]
mod replies;
#[path = "flow/support.rs"]
mod support;
