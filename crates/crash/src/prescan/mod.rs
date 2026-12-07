//! A look at the raw bytes of a minidump before any parser sees them.
//!
//! The `minidump` crate is written to read dumps that a crash handler made. Handed a stranger's
//! bytes it allocates what the file asks for, once for every record that asks: a thousand module
//! records whose CodeView record all point at one 2 MiB region make it copy that region a thousand
//! times, and a 20 MiB upload can ask for hundreds of gigabytes. A time limit does not help (a
//! blocking thread cannot be stopped) and an out-of-memory abort cannot be caught.
//!
//! So nothing reaches the crate until this module has walked, on the raw bytes and with its own
//! arithmetic, every part of the file the service reads, and found every count and size within
//! generous bounds. A real dump is far inside them (a browser with 1500 loaded libraries is a few
//! hundred kilobytes of module records); anything beyond is not read at all and gets the signature
//! `unparsed` with the reason. The report itself is still stored.
//!
//! What the service reads, and so what is checked, is the header and the stream directory (which
//! the crate walks in full), the system-info stream (which the crate reads as soon as the dump is
//! opened), the exception stream, the miscellaneous-info stream and the module list. The crate is
//! never asked for any other stream.

/// Streams in the directory (a Crashpad dump has about thirty).
pub const MAX_STREAMS: u32 = 1024;
/// Entries in the module list.
pub const MAX_MODULES: u32 = 4096;
/// One module's CodeView record, and its miscellaneous record, in bytes.
pub const MAX_RECORD: u32 = 8 * 1024;
/// One name (a module's, or the service-pack text), in bytes of UTF-16.
pub const MAX_NAME: u32 = 8 * 1024;
/// All the names and records of all the modules together.
pub const MAX_MODULE_DATA: u64 = 2 * 1024 * 1024;
/// The system-info, exception and miscellaneous-info streams.
pub const MAX_SMALL_STREAM: u32 = 4 * 1024;
/// A CPU context.
pub const MAX_CONTEXT: u32 = 64 * 1024;

const SIGNATURE: &[u8; 4] = b"MDMP";
const VERSION: u32 = 0xa793;
const DIRECTORY_ENTRY: usize = 12;
const MODULE: usize = 108;

const SYSTEM_INFO: u32 = 7;
const EXCEPTION: u32 = 6;
const MISC_INFO: u32 = 15;
const MODULE_LIST: u32 = 4;

/// What was wrong with a dump.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reject {
    /// Not something the parser could read either: no signature, a wrong version, a directory
    /// outside the file.
    NotADump,
    /// Structured like a dump but past a bound of what the service reads.
    OverLimit(&'static str),
}

/// Which of the streams the service reads are in the directory and within their bounds.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Scan {
    pub system_info: bool,
    pub exception: bool,
    pub misc_info: bool,
    pub modules: bool,
}


mod checks;
mod raw;
#[cfg(test)]
mod tests;

use checks::{check_exception, check_modules, check_system_info};
use raw::{stream_bytes, u32_at};

/// Checks `bytes` and says which streams may be handed to the parser.
pub fn scan(bytes: &[u8]) -> Result<Scan, Reject> {
    // Little-endian dumps only; the parser also reads big-endian ones, which nothing here makes.
    if bytes.get(..4) != Some(SIGNATURE) {
        return Err(Reject::NotADump);
    }
    let version = u32_at(bytes, 4).ok_or(Reject::NotADump)?;
    if version & 0xffff != VERSION {
        return Err(Reject::NotADump);
    }
    let count = u32_at(bytes, 8).ok_or(Reject::NotADump)?;
    let directory = usize::try_from(u32_at(bytes, 12).ok_or(Reject::NotADump)?)
        .map_err(|_| Reject::NotADump)?;
    if count > MAX_STREAMS {
        return Err(Reject::OverLimit("more streams than expected"));
    }
    let directory_end = directory
        .checked_add(count as usize * DIRECTORY_ENTRY)
        .ok_or(Reject::NotADump)?;
    if directory_end > bytes.len() {
        return Err(Reject::NotADump);
    }

    // The parser keeps the last entry of a type: that is the one to look at.
    let mut system_info = None;
    let mut exception = None;
    let mut misc_info = None;
    let mut modules = None;
    for index in 0..count as usize {
        let at = directory + index * DIRECTORY_ENTRY;
        let (Some(kind), Some(size), Some(rva)) = (
            u32_at(bytes, at),
            u32_at(bytes, at + 4),
            u32_at(bytes, at + 8),
        ) else {
            return Err(Reject::NotADump);
        };
        match kind {
            SYSTEM_INFO => system_info = Some((size, rva)),
            EXCEPTION => exception = Some((size, rva)),
            MISC_INFO => misc_info = Some((size, rva)),
            MODULE_LIST => modules = Some((size, rva)),
            _ => {}
        }
    }

    // A stream counts as present only when it lies whole inside the file and is within its
    // bounds: the parser is asked for no other.
    let mut scan = Scan::default();
    if let Some((size, rva)) = system_info
        && let Some(stream) = stream_bytes(bytes, size, rva)
    {
        check_system_info(bytes, stream)?;
        scan.system_info = true;
    }
    if let Some((size, rva)) = exception {
        // What crashed is the point of the dump: a dump that cannot say is damaged.
        let stream = stream_bytes(bytes, size, rva).ok_or(Reject::NotADump)?;
        check_exception(stream)?;
        scan.exception = true;
    }
    if let Some((size, rva)) = misc_info
        && stream_bytes(bytes, size, rva).is_some()
    {
        if size > MAX_SMALL_STREAM {
            return Err(Reject::OverLimit("a stream is larger than expected"));
        }
        scan.misc_info = true;
    }
    if let Some((size, rva)) = modules
        && let Some(stream) = stream_bytes(bytes, size, rva)
    {
        check_modules(bytes, stream)?;
        scan.modules = true;
    }
    Ok(scan)
}
