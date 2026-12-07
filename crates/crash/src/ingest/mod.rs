//! Reading one upload: the body (bounded in size and in time), gzip (bounded), and the
//! multipart form (strict about the framing, zero-copy: the dump is a slice of the body).
//!
//! A Crashpad upload looks like this (`\r\n` line ends, the boundary is random):
//!
//! ```text
//! --BOUNDARY
//! Content-Disposition: form-data; name="prod"
//!
//! Sid
//! --BOUNDARY
//! Content-Disposition: form-data; name="upload_file_minidump"; filename="abc.dmp"
//! Content-Type: application/octet-stream
//!
//! MDMP....
//! --BOUNDARY--
//! ```

mod body;
mod multipart;
#[cfg(test)]
mod tests;

pub use body::{BodyLimits, drain, gunzip_bounded, read_body};
pub use multipart::{boundary_of, parse_multipart};

use std::collections::BTreeMap;

use axum::body::Bytes;

/// The name of the part that holds the dump.
pub const MINIDUMP_FIELD: &str = "upload_file_minidump";
/// How many annotations are kept.
pub const MAX_FIELDS: usize = 200;
/// The longest annotation name kept.
pub const MAX_NAME: usize = 64;
/// How much of an annotation's value is kept, in bytes.
pub const MAX_VALUE: usize = 4096;
/// A dump starts with these four bytes ...
pub const MINIDUMP_MAGIC: &[u8; 4] = b"MDMP";
/// ... and has at least a header's worth of bytes.
pub const MIN_DUMP: usize = 32;
/// Parts looked at before the request is called abusive.
const MAX_PARTS: usize = 2000;
/// The headers of one part may not be longer than this.
const MAX_PART_HEADERS: usize = 8 * 1024;
/// The longest boundary accepted (the RFC allows 70).
const MAX_BOUNDARY: usize = 200;

/// Why an upload was refused.
#[derive(Debug, PartialEq, Eq)]
pub enum IngestError {
    /// More bytes than allowed, as sent or once unpacked.
    TooLarge,
    /// The client was too slow.
    Timeout,
    /// The connection broke while the body was read.
    BadBody,
    /// The gzip data is damaged.
    BadEncoding,
    /// The form is not well formed (what is wrong, in a few words).
    BadMultipart(&'static str),
    /// No part named `upload_file_minidump`.
    NoMinidump,
    /// More than one.
    DuplicateMinidump,
    /// The part is not a minidump (wrong magic, or too short).
    NotAMinidump,
}

/// What a form held.
#[derive(Debug, Default)]
pub struct Upload {
    /// The dump part's bytes, shared with the body.
    pub dump: Option<Bytes>,
    /// Annotations by name (the first of a repeated name); values cut to [`MAX_VALUE`] bytes.
    pub fields: BTreeMap<String, String>,
    /// Parts looked at and left out: attachments, names that do not qualify, annotations beyond
    /// [`MAX_FIELDS`].
    pub ignored: usize,
}

/// Whether `dump` looks like a minidump: the magic and at least a header's length.
pub fn looks_like_minidump(dump: &[u8]) -> bool {
    dump.len() >= MIN_DUMP && dump.starts_with(MINIDUMP_MAGIC)
}
