//! Crashpad-shaped multipart bodies, gzip, and the upload request built from them.

use super::*;

// ---------------------------------------------------------------- multipart

pub fn content_type() -> String {
    format!("multipart/form-data; boundary={BOUNDARY}")
}

/// A body like Crashpad's: annotations first, then the dump as a file part.
pub fn multipart(fields: &[(&str, &str)], dump: Option<&[u8]>) -> Vec<u8> {
    let mut body = Vec::new();
    for (name, value) in fields {
        body.extend_from_slice(
            format!(
                "--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"{name}\"\r\n\r\n{value}\r\n"
            )
            .as_bytes(),
        );
    }
    if let Some(dump) = dump {
        body.extend_from_slice(
            format!(
                "--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"upload_file_minidump\"; filename=\"0123abcd.dmp\"\r\nContent-Type: application/octet-stream\r\n\r\n"
            )
            .as_bytes(),
        );
        body.extend_from_slice(dump);
        body.extend_from_slice(b"\r\n");
    }
    body.extend_from_slice(format!("--{BOUNDARY}--\r\n").as_bytes());
    body
}

pub fn gzip(bytes: &[u8]) -> Vec<u8> {
    use std::io::Write as _;
    let mut encoder = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
    encoder.write_all(bytes).unwrap();
    encoder.finish().unwrap()
}

/// What Crashpad sends for the browser process of Sid on a Mac.
pub fn crashpad_fields() -> Vec<(&'static str, &'static str)> {
    vec![
        ("prod", "Sid"),
        ("ver", "2.0.0"),
        ("plat", "Mac OS X"),
        ("ptype", "browser"),
        ("channel", "stable"),
        ("guid", "e5f2c1d0-7b3a-4c1e-9d55-0a1b2c3d4e5f"),
        ("num-switches", "2"),
        ("switch-1", "--no-sandbox-is-not-here"),
        ("switch-2", "--lang=ko"),
    ]
}

/// A valid upload request for `target` (with the key in the query).
pub async fn upload(addr: SocketAddr, dump: &[u8], key: &str) -> Reply {
    let body = multipart(&crashpad_fields(), Some(dump));
    send(
        addr,
        "POST",
        &format!("/submit?key={key}"),
        &[("Content-Type", &content_type())],
        &body,
    )
    .await
}
