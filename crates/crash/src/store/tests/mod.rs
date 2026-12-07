use axum::body::Bytes;

use super::{
    open::{row_count, stored_bytes},
    *,
};

mod charge;
mod query;
mod storage;
mod sweep;

fn report(id: &str, dump: &[u8], at: i64) -> NewReport {
    NewReport {
        id: id.to_owned(),
        received_at: at,
        key_label: "macos".into(),
        sha256: sha256_hex(dump),
        size: dump.len() as u64,
        product: "Sid".into(),
        version: "2.0.0".into(),
        platform: "Mac OS X".into(),
        process_type: "browser".into(),
        channel: "stable".into(),
        client_hash: "0123456789abcdef".into(),
        signature: "aaaabbbbccccdddd".into(),
        signature_text: "EXC_BAD_ACCESS | CEF+0x10".into(),
        annotations: r#"{"prod":"Sid"}"#.into(),
    }
}

/// What each report made by `report()` costs besides its dump.
fn row() -> u64 {
    report("0000000000000000", b"", 0).row_bytes()
}

fn fresh() -> (tempfile::TempDir, Store) {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(dir.path()).unwrap();
    (dir, store)
}

fn put(dump: &[u8]) -> Bytes {
    Bytes::copy_from_slice(dump)
}

fn files_in(dir: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(next) = stack.pop() {
        for entry in fs::read_dir(next).unwrap().flatten() {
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
