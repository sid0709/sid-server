//! Reading numbers and streams out of the raw bytes: every offset is checked, none is trusted.

pub(super) fn u32_at(bytes: &[u8], at: usize) -> Option<u32> {
    let end = at.checked_add(4)?;
    Some(u32::from_le_bytes(bytes.get(at..end)?.try_into().ok()?))
}

/// The bytes of a stream, when the location lies inside the file.
pub(super) fn stream_bytes(bytes: &[u8], size: u32, rva: u32) -> Option<&[u8]> {
    let start = usize::try_from(rva).ok()?;
    let end = start.checked_add(usize::try_from(size).ok()?)?;
    bytes.get(start..end)
}

/// The length of the UTF-16 string at `rva` when the parser would read it (an even length that
/// fits in the file), which is the only time it allocates anything for it.
pub(super) fn readable_string_len(bytes: &[u8], rva: u32) -> Option<u32> {
    let at = usize::try_from(rva).ok()?;
    let len = u32_at(bytes, at)?;
    let end = at.checked_add(4)?.checked_add(usize::try_from(len).ok()?)?;
    (len % 2 == 0 && end <= bytes.len()).then_some(len)
}
