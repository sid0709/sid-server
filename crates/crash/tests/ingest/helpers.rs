//! Helpers shared by the topic files: a dump on disk, the files in a directory, a reply
//! body, a request sent through the shared client, and a connection left half-sent.

use super::*;

pub(super) fn dump_file(dir: &Path, dump: &[u8]) -> std::path::PathBuf {
    let sha = format!("{:x}", Sha256::digest(dump));
    dir.join("dumps")
        .join(&sha[0..2])
        .join(&sha[2..4])
        .join(format!("{sha}.dmp"))
}

pub(super) fn all_files(dir: &Path) -> Vec<std::path::PathBuf> {
    let mut found = Vec::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(next) = stack.pop() {
        for entry in std::fs::read_dir(next).unwrap().flatten() {
            let path = entry.path();
            if path.is_dir() {
                stack.push(path);
            } else {
                found.push(path);
            }
        }
    }
    found
}

pub(super) fn contains(haystack: &[u8], needle: &[u8]) -> bool {
    haystack
        .windows(needle.len())
        .any(|window| window == needle)
}

pub(super) fn error_code(reply: &Reply) -> String {
    reply.json()["error"]["code"]
        .as_str()
        .unwrap_or_default()
        .to_owned()
}

/// A crash dump of 2000 bytes plus `extra`: different `extra`, different dump.
pub(super) fn windows_dump(extra: usize) -> Vec<u8> {
    crash_dump(&DumpSpec::windows_access_violation(), 2000 + extra)
}

pub(super) async fn post(
    addr: std::net::SocketAddr,
    target: &str,
    headers: &[(&str, &str)],
    body: &[u8],
) -> Reply {
    send(addr, "POST", target, headers, body).await
}

/// A connection that has sent a head announcing `announced` bytes and only `partial` of them.
pub(super) async fn open_partial(
    addr: std::net::SocketAddr,
    target: &str,
    announced: usize,
    partial: &[u8],
) -> TcpStream {
    let head = format!(
        "POST {target} HTTP/1.1\r\nHost: crash.test\r\nConnection: close\r\nContent-Type: {}\r\nContent-Length: {announced}\r\n\r\n",
        content_type()
    );
    let mut stream = TcpStream::connect(addr).await.unwrap();
    stream.write_all(head.as_bytes()).await.unwrap();
    stream.write_all(partial).await.unwrap();
    stream
}
