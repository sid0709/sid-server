use std::net::SocketAddr;

use crate::common::*;

/// Sends a request that is expected to be refused and returns the status and the refusal's code.
pub(super) async fn refusal(proxy: SocketAddr, request: &str) -> (u16, String, String) {
    let answer = raw_exchange(proxy, request.as_bytes()).await;
    let reply = split_reply(&answer);
    (reply.status, reply.body.trim().to_owned(), reply.head)
}

pub(super) fn connect_request(authority: &str, authorization: &str) -> String {
    format!(
        "CONNECT {authority} HTTP/1.1\r\nHost: {authority}\r\nProxy-Authorization: {authorization}\r\n\r\n"
    )
}
