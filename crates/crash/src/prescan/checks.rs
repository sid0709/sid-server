//! The checks on each stream the service reads: the sizes it may have, and the names and records it points at.

use super::*;

use super::raw::{readable_string_len, u32_at};

pub(super) fn check_system_info(bytes: &[u8], stream: &[u8]) -> Result<(), Reject> {
    if stream.len() > MAX_SMALL_STREAM as usize {
        return Err(Reject::OverLimit("a stream is larger than expected"));
    }
    // The service-pack text: `csd_version_rva` is the u32 at offset 24 of the 56-byte record.
    if let Some(csd_rva) = u32_at(stream, 24)
        && readable_string_len(bytes, csd_rva).is_some_and(|len| len > MAX_NAME)
    {
        return Err(Reject::OverLimit("a name is longer than expected"));
    }
    Ok(())
}

pub(super) fn check_exception(stream: &[u8]) -> Result<(), Reject> {
    if stream.len() > MAX_SMALL_STREAM as usize {
        return Err(Reject::OverLimit("a stream is larger than expected"));
    }
    // The CPU context's location is the last eight bytes of the 168-byte record.
    if let Some(context_size) = u32_at(stream, 160)
        && context_size > MAX_CONTEXT
    {
        return Err(Reject::OverLimit("a CPU context is larger than expected"));
    }
    Ok(())
}

pub(super) fn check_modules(bytes: &[u8], stream: &[u8]) -> Result<(), Reject> {
    // A stream with no room for its own count reads as nothing.
    let Some(count) = u32_at(stream, 0) else {
        return Ok(());
    };
    if count > MAX_MODULES {
        return Err(Reject::OverLimit("more modules than expected"));
    }
    let mut total: u64 = 0;
    for index in 0..count as usize {
        let at = 4 + index * MODULE;
        let Some(entry) = stream.get(at..at + MODULE) else {
            break; // the parser stops here too (and refuses the list)
        };
        // The parser skips a module without an image size before it reads anything of it.
        if u32_at(entry, 8) == Some(0) {
            continue;
        }
        let (Some(name_rva), Some(code_view), Some(misc)) =
            (u32_at(entry, 20), u32_at(entry, 76), u32_at(entry, 84))
        else {
            break;
        };
        if code_view > MAX_RECORD || misc > MAX_RECORD {
            return Err(Reject::OverLimit("a module record is larger than expected"));
        }
        let name = readable_string_len(bytes, name_rva).unwrap_or(0);
        if name > MAX_NAME {
            return Err(Reject::OverLimit("a name is longer than expected"));
        }
        total += u64::from(name) + u64::from(code_view) + u64::from(misc);
        if total > MAX_MODULE_DATA {
            return Err(Reject::OverLimit("the module list is larger than expected"));
        }
    }
    Ok(())
}
