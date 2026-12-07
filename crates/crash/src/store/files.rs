//! The dump files on disk: paths, private permissions, temporary copies and clean-up.

use super::*;

/// Every file two levels below `dumps` (`ab/cd/<name>`), without the database lock.
pub(super) fn list_dump_files(dumps: &Path) -> Vec<PathBuf> {
    let mut files = Vec::new();
    for first in read_dirs(dumps) {
        for second in read_dirs(&first) {
            if let Ok(entries) = fs::read_dir(&second) {
                files.extend(
                    entries
                        .flatten()
                        .map(|entry| entry.path())
                        .filter(|path| path.is_file()),
                );
            }
        }
    }
    files
}

/// The path of the dump with this SHA-256 (64 lowercase hex digits).
pub fn dump_path(dumps: &Path, sha: &str) -> PathBuf {
    debug_assert!(is_sha256_hex(sha));
    dumps
        .join(&sha[0..2])
        .join(&sha[2..4])
        .join(format!("{sha}.dmp"))
}

/// Writes `bytes` to `path` through a temporary file next to it (so the rename cannot cross a
/// file system) unless the file exists already. True when a new file was made.
pub(super) fn write_dump(path: &Path, bytes: &[u8]) -> io::Result<bool> {
    if path.exists() {
        return Ok(false);
    }
    let dir = path
        .parent()
        .ok_or_else(|| io::Error::other("a dump path has a directory"))?;
    create_private_dir(dir)?;
    let temp = dir.join(format!(".{}.tmp", random_hex(8)));
    let written = (|| {
        let mut file = private_file(&temp)?;
        file.write_all(bytes)?;
        file.sync_all()?;
        drop(file);
        fs::rename(&temp, path)
    })();
    if written.is_err() {
        let _ = fs::remove_file(&temp);
    }
    written.map(|()| true)
}

/// Writes a temporary copy of a dump for a tool that needs a path. The caller removes it.
pub fn write_temp_copy(tmp_dir: &Path, bytes: &[u8]) -> io::Result<PathBuf> {
    let path = tmp_dir.join(format!("{}.dmp", random_hex(8)));
    let result = (|| {
        let mut file = private_file(&path)?;
        file.write_all(bytes)?;
        file.sync_all()
    })();
    match result {
        Ok(()) => Ok(path),
        Err(error) => {
            let _ = fs::remove_file(&path);
            Err(error)
        }
    }
}

#[cfg(unix)]
fn private_file(path: &Path) -> io::Result<fs::File> {
    use std::os::unix::fs::OpenOptionsExt;
    fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(path)
}

#[cfg(not(unix))]
fn private_file(path: &Path) -> io::Result<fs::File> {
    fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
}

#[cfg(unix)]
pub(super) fn create_private_dir(path: &Path) -> io::Result<()> {
    use std::os::unix::fs::DirBuilderExt;
    fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(path)
}

#[cfg(not(unix))]
pub(super) fn create_private_dir(path: &Path) -> io::Result<()> {
    fs::create_dir_all(path)
}

fn read_dirs(dir: &Path) -> Vec<PathBuf> {
    fs::read_dir(dir)
        .map(|entries| {
            entries
                .flatten()
                .map(|entry| entry.path())
                .filter(|path| path.is_dir())
                .collect()
        })
        .unwrap_or_default()
}

/// Removes the (now perhaps empty) two directory levels above a dump file, never `root` itself.
pub(super) fn remove_empty_parents(file: &Path, root: &Path) {
    let mut dir = file.parent();
    for _ in 0..2 {
        match dir {
            Some(path) if path != root && path.starts_with(root) => {
                if fs::remove_dir(path).is_err() {
                    return;
                }
                dir = path.parent();
            }
            _ => return,
        }
    }
}

/// Whether a file was last written more than [`STALE_TEMP`] ago.
fn is_stale(entry: &fs::DirEntry) -> bool {
    entry.metadata().is_ok_and(|meta| is_stale_meta(&meta))
}

pub(super) fn is_stale_file(path: &Path) -> bool {
    fs::metadata(path).is_ok_and(|meta| is_stale_meta(&meta))
}

fn is_stale_meta(meta: &fs::Metadata) -> bool {
    meta.modified()
        .ok()
        .and_then(|modified| SystemTime::now().duration_since(modified).ok())
        .is_some_and(|age| age >= STALE_TEMP)
}

/// Removes the stale files directly inside `dir`; returns how many.
pub(super) fn remove_stale_files(dir: &Path) -> u64 {
    let Ok(entries) = fs::read_dir(dir) else {
        return 0;
    };
    let mut removed = 0;
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_file() && is_stale(&entry) && fs::remove_file(&path).is_ok() {
            removed += 1;
        }
    }
    removed
}
