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

fn u32_at(bytes: &[u8], at: usize) -> Option<u32> {
    let end = at.checked_add(4)?;
    Some(u32::from_le_bytes(bytes.get(at..end)?.try_into().ok()?))
}

/// The bytes of a stream, when the location lies inside the file.
fn stream_bytes(bytes: &[u8], size: u32, rva: u32) -> Option<&[u8]> {
    let start = usize::try_from(rva).ok()?;
    let end = start.checked_add(usize::try_from(size).ok()?)?;
    bytes.get(start..end)
}

/// The length of the UTF-16 string at `rva` when the parser would read it (an even length that
/// fits in the file), which is the only time it allocates anything for it.
fn readable_string_len(bytes: &[u8], rva: u32) -> Option<u32> {
    let at = usize::try_from(rva).ok()?;
    let len = u32_at(bytes, at)?;
    let end = at.checked_add(4)?.checked_add(usize::try_from(len).ok()?)?;
    (len % 2 == 0 && end <= bytes.len()).then_some(len)
}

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

fn check_system_info(bytes: &[u8], stream: &[u8]) -> Result<(), Reject> {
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

fn check_exception(stream: &[u8]) -> Result<(), Reject> {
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

fn check_modules(bytes: &[u8], stream: &[u8]) -> Result<(), Reject> {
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

#[cfg(test)]
mod tests {
    use super::*;

    /// A dump of `streams` (type, bytes), in that order, right after the directory.
    fn dump(streams: &[(u32, Vec<u8>)]) -> Vec<u8> {
        let mut out = Vec::new();
        out.extend_from_slice(b"MDMP");
        out.extend_from_slice(&0xa793u32.to_le_bytes());
        out.extend_from_slice(&(streams.len() as u32).to_le_bytes());
        out.extend_from_slice(&32u32.to_le_bytes());
        out.extend_from_slice(&[0; 16]);
        let mut rva = 32 + streams.len() * DIRECTORY_ENTRY;
        for (kind, data) in streams {
            out.extend_from_slice(&kind.to_le_bytes());
            out.extend_from_slice(&(data.len() as u32).to_le_bytes());
            out.extend_from_slice(&(rva as u32).to_le_bytes());
            rva += data.len();
        }
        for (_, data) in streams {
            out.extend_from_slice(data);
        }
        out
    }

    /// A UTF-16 string as a minidump stores it: a byte length, then the characters.
    fn string(text: &str) -> Vec<u8> {
        let units: Vec<u8> = text.encode_utf16().flat_map(u16::to_le_bytes).collect();
        let mut out = (units.len() as u32).to_le_bytes().to_vec();
        out.extend_from_slice(&units);
        out
    }

    fn module(image: u32, name_rva: u32, cv_size: u32, cv_rva: u32, misc_size: u32) -> Vec<u8> {
        let mut entry = vec![0u8; MODULE];
        entry[8..12].copy_from_slice(&image.to_le_bytes());
        entry[20..24].copy_from_slice(&name_rva.to_le_bytes());
        entry[76..80].copy_from_slice(&cv_size.to_le_bytes());
        entry[80..84].copy_from_slice(&cv_rva.to_le_bytes());
        entry[84..88].copy_from_slice(&misc_size.to_le_bytes());
        entry
    }

    fn module_list(modules: &[Vec<u8>]) -> Vec<u8> {
        let mut out = (modules.len() as u32).to_le_bytes().to_vec();
        for entry in modules {
            out.extend_from_slice(entry);
        }
        out
    }

    /// A dump with a name stream first (so that its position is known) and a module list made
    /// by `make` from that name's rva.
    fn with_modules(name: &str, make: impl Fn(u32) -> Vec<Vec<u8>>) -> Vec<u8> {
        // Two streams: the name, then the list.
        let name_rva = (32 + 2 * DIRECTORY_ENTRY) as u32;
        dump(&[
            (0x1234, string(name)),
            (MODULE_LIST, module_list(&make(name_rva))),
        ])
    }

    #[test]
    fn the_sizes_the_scan_assumes_are_the_parsers() {
        use minidump::format as md;
        use scroll::{LE, ctx::SizeWith};
        assert_eq!(MODULE, md::MINIDUMP_MODULE::size_with(&LE));
        assert_eq!(56, md::MINIDUMP_SYSTEM_INFO::size_with(&LE));
        assert_eq!(168, md::MINIDUMP_EXCEPTION_STREAM::size_with(&LE));
        assert_eq!(12, md::MINIDUMP_DIRECTORY::size_with(&LE));
        assert_eq!(
            md::MINIDUMP_STREAM_TYPE::ModuleListStream as u32,
            MODULE_LIST
        );
        assert_eq!(md::MINIDUMP_STREAM_TYPE::ExceptionStream as u32, EXCEPTION);
        assert_eq!(
            md::MINIDUMP_STREAM_TYPE::SystemInfoStream as u32,
            SYSTEM_INFO
        );
        assert_eq!(md::MINIDUMP_STREAM_TYPE::MiscInfoStream as u32, MISC_INFO);
        assert_eq!(md::MINIDUMP_VERSION, VERSION);
    }

    #[test]
    fn a_dump_within_every_bound_passes_and_says_what_it_has() {
        let good = with_modules("libcef.dylib", |name| {
            vec![
                module(0x1000, name, 200, 0, 0),
                module(0x1000, name, 0, 0, 40),
            ]
        });
        assert_eq!(
            scan(&good),
            Ok(Scan {
                modules: true,
                ..Scan::default()
            })
        );
        assert_eq!(scan(&dump(&[])), Ok(Scan::default()));
        let all = dump(&[
            (SYSTEM_INFO, vec![0; 56]),
            (EXCEPTION, vec![0; 168]),
            (MISC_INFO, vec![0; 300]),
            (MODULE_LIST, module_list(&[])),
        ]);
        assert_eq!(
            scan(&all),
            Ok(Scan {
                system_info: true,
                exception: true,
                misc_info: true,
                modules: true
            })
        );
    }

    #[test]
    fn what_is_not_a_dump_is_said_so_without_reading_further() {
        assert_eq!(scan(b""), Err(Reject::NotADump));
        assert_eq!(scan(b"MDMP"), Err(Reject::NotADump));
        assert_eq!(scan(&[0xff; 100]), Err(Reject::NotADump));
        let mut wrong_version = dump(&[]);
        wrong_version[4] = 0;
        assert_eq!(scan(&wrong_version), Err(Reject::NotADump));
        let mut big_endian = dump(&[]);
        big_endian[..4].copy_from_slice(b"PMDM");
        assert_eq!(scan(&big_endian), Err(Reject::NotADump));
        // A directory that runs past the end of the file.
        let mut cut = dump(&[(MODULE_LIST, vec![0; 8])]);
        cut.truncate(40);
        assert_eq!(scan(&cut), Err(Reject::NotADump));
        let mut far = dump(&[]);
        far[12..16].copy_from_slice(&u32::MAX.to_le_bytes());
        far[8..12].copy_from_slice(&5u32.to_le_bytes());
        assert_eq!(scan(&far), Err(Reject::NotADump));
    }

    #[test]
    fn a_directory_of_millions_of_streams_is_refused_before_it_is_read() {
        let mut huge = dump(&[]);
        huge[8..12].copy_from_slice(&u32::MAX.to_le_bytes());
        assert!(matches!(scan(&huge), Err(Reject::OverLimit(_))));
        let mut edge = vec![(0x1234u32, vec![0u8])];
        edge.resize(MAX_STREAMS as usize, (0x1234, vec![0u8]));
        assert!(scan(&dump(&edge)).is_ok());
        edge.push((0x1234, vec![0u8]));
        assert!(matches!(scan(&dump(&edge)), Err(Reject::OverLimit(_))));
    }

    #[test]
    fn the_module_count_is_bounded() {
        let many = |count: u32| {
            let name = 32 + 2 * DIRECTORY_ENTRY as u32;
            dump(&[
                (0x1234, string("a")),
                (
                    MODULE_LIST,
                    module_list(&vec![module(0x1000, name, 0, 0, 0); count as usize]),
                ),
            ])
        };
        assert!(scan(&many(MAX_MODULES)).is_ok());
        assert_eq!(
            scan(&many(MAX_MODULES + 1)),
            Err(Reject::OverLimit("more modules than expected"))
        );
        // A count that the stream does not hold is the parser's to refuse, and costs it nothing.
        let mut lying = dump(&[(MODULE_LIST, vec![0xff; 8])]);
        assert!(matches!(scan(&lying), Err(Reject::OverLimit(_))));
        lying = dump(&[(MODULE_LIST, 3u32.to_le_bytes().to_vec())]);
        assert!(scan(&lying).is_ok());
    }

    #[test]
    fn one_record_shared_by_many_modules_is_the_bomb_and_is_refused() {
        // 100 modules whose CodeView record is the same 2 MiB region.
        let bomb = with_modules("libcef.dylib", |name| {
            vec![module(0x1000, name, 2 << 20, 0, 0); 100]
        });
        assert_eq!(
            scan(&bomb),
            Err(Reject::OverLimit("a module record is larger than expected"))
        );
        // The same with the miscellaneous record.
        let misc = with_modules("libcef.dylib", |name| {
            vec![module(0x1000, name, 0, 0, MAX_RECORD + 1); 3]
        });
        assert!(matches!(scan(&misc), Err(Reject::OverLimit(_))));
        // Each record at its bound is fine.
        let edge = with_modules("libcef.dylib", |name| {
            vec![module(0x1000, name, MAX_RECORD, 0, MAX_RECORD); 3]
        });
        assert!(scan(&edge).is_ok());
    }

    #[test]
    fn many_records_that_are_each_small_still_add_up_to_a_bound() {
        // 200 modules x (8 KiB + 8 KiB) = 3.2 MiB, though every record is within its own bound.
        let sum = with_modules("a", |name| {
            vec![module(0x1000, name, MAX_RECORD, 0, MAX_RECORD); 200]
        });
        assert_eq!(
            scan(&sum),
            Err(Reject::OverLimit("the module list is larger than expected"))
        );
        // Names count too: 4096 modules sharing one 8 KiB name.
        let long = "x".repeat(MAX_NAME as usize / 2);
        let names = with_modules(&long, |name| vec![module(0x1000, name, 0, 0, 0); 4096]);
        assert_eq!(
            scan(&names),
            Err(Reject::OverLimit("the module list is larger than expected"))
        );
        // Under the sum it passes.
        let fine = with_modules("a", |name| {
            vec![module(0x1000, name, MAX_RECORD, 0, 0); 200]
        });
        assert!(scan(&fine).is_ok());
    }

    #[test]
    fn a_name_longer_than_the_bound_is_refused_and_one_the_parser_cannot_read_costs_nothing() {
        let long = "x".repeat(MAX_NAME as usize / 2 + 1);
        let refused = with_modules(&long, |name| vec![module(0x1000, name, 0, 0, 0)]);
        assert_eq!(
            scan(&refused),
            Err(Reject::OverLimit("a name is longer than expected"))
        );
        let edge = "x".repeat(MAX_NAME as usize / 2);
        assert!(
            scan(&with_modules(&edge, |name| vec![module(
                0x1000, name, 0, 0, 0
            )]))
            .is_ok()
        );
        // A name whose position is outside the file, or whose length is odd or runs off the end:
        // the parser reads none of it.
        for rva in [u32::MAX, 5_000_000] {
            let nowhere = with_modules("a", |_| vec![module(0x1000, rva, 0, 0, 0); 4096]);
            assert!(scan(&nowhere).is_ok());
        }
        let mut odd = with_modules("abcd", |name| vec![module(0x1000, name, 0, 0, 0)]);
        let at = 32 + 2 * DIRECTORY_ENTRY;
        odd[at..at + 4].copy_from_slice(&7u32.to_le_bytes());
        assert!(scan(&odd).is_ok());
    }

    #[test]
    fn modules_without_an_image_size_are_skipped_as_the_parser_skips_them() {
        let skipped = with_modules("a", |name| vec![module(0, name, 2 << 20, 0, 2 << 20); 4096]);
        assert!(scan(&skipped).is_ok());
    }

    #[test]
    fn the_last_directory_entry_of_a_type_is_the_one_that_counts() {
        let huge = module_list(&[module(0x1000, 0, 2 << 20, 0, 0)]);
        let small = module_list(&[module(0x1000, 0, 10, 0, 0)]);
        // The parser keeps the last: a hostile first entry is never read.
        assert!(
            scan(&dump(&[
                (MODULE_LIST, huge.clone()),
                (MODULE_LIST, small.clone())
            ]))
            .is_ok()
        );
        // And a hostile last one is the one to refuse.
        assert!(matches!(
            scan(&dump(&[(MODULE_LIST, small), (MODULE_LIST, huge)])),
            Err(Reject::OverLimit(_))
        ));
    }

    #[test]
    fn the_small_streams_and_the_names_in_them_are_bounded() {
        for kind in [SYSTEM_INFO, EXCEPTION, MISC_INFO] {
            let big = dump(&[(kind, vec![0; MAX_SMALL_STREAM as usize + 1])]);
            assert_eq!(
                scan(&big),
                Err(Reject::OverLimit("a stream is larger than expected")),
                "stream {kind}"
            );
            assert!(scan(&dump(&[(kind, vec![0; MAX_SMALL_STREAM as usize])])).is_ok());
        }
        // The service-pack text in the system info: rva 0 (no text) is fine, a long text is not.
        let name_rva = (32 + 2 * DIRECTORY_ENTRY + 56) as u32;
        let mut info = vec![0u8; 56];
        info[24..28].copy_from_slice(&name_rva.to_le_bytes());
        let long = "x".repeat(MAX_NAME as usize / 2 + 1);
        let refused = dump(&[(SYSTEM_INFO, info.clone()), (0x1234, string(&long))]);
        assert_eq!(
            scan(&refused),
            Err(Reject::OverLimit("a name is longer than expected"))
        );
        let fine = dump(&[(SYSTEM_INFO, info), (0x1234, string("Service Pack 1"))]);
        assert!(scan(&fine).is_ok());
        // The CPU context of the exception.
        let mut exception = vec![0u8; 168];
        exception[160..164].copy_from_slice(&(MAX_CONTEXT + 1).to_le_bytes());
        assert_eq!(
            scan(&dump(&[(EXCEPTION, exception)])),
            Err(Reject::OverLimit("a CPU context is larger than expected"))
        );
    }

    #[test]
    fn a_stream_that_is_not_whole_inside_the_file_is_not_handed_to_the_parser() {
        let mut far = dump(&[
            (MODULE_LIST, vec![0; 8]),
            (SYSTEM_INFO, vec![0; 56]),
            (MISC_INFO, vec![0; 100]),
        ]);
        // Point all three far outside the file.
        for entry in 0..3 {
            let at = 32 + entry * DIRECTORY_ENTRY + 8;
            far[at..at + 4].copy_from_slice(&u32::MAX.to_le_bytes());
        }
        assert_eq!(scan(&far), Ok(Scan::default()));
        // One that starts inside and runs out of the file is not whole either.
        let mut cut = dump(&[(MODULE_LIST, vec![0; 8])]);
        cut.truncate(cut.len() - 1);
        assert_eq!(scan(&cut), Ok(Scan::default()));
        // A dump that cannot say what crashed is damaged.
        let mut lost = dump(&[(EXCEPTION, vec![0; 168])]);
        let at = 32 + 8;
        lost[at..at + 4].copy_from_slice(&u32::MAX.to_le_bytes());
        assert_eq!(scan(&lost), Err(Reject::NotADump));
    }

    #[test]
    fn no_prefix_and_no_mutation_of_a_dump_makes_the_scan_panic() {
        let good = with_modules("libcef.dylib", |name| {
            vec![module(0x1000, name, 100, 0, 20); 5]
        });
        for length in 0..=good.len() {
            let _ = scan(&good[..length]);
        }
        let mut state = 0x9e37_79b9_7f4a_7c15u64;
        let mut next = move || {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            state
        };
        for _ in 0..20_000 {
            let mut mutated = good.clone();
            for _ in 0..=(next() % 6) {
                let at = (next() % mutated.len() as u64) as usize;
                mutated[at] = match next() % 3 {
                    0 => 0xff,
                    1 => 0,
                    _ => (next() % 256) as u8,
                };
            }
            let _ = scan(&mutated);
        }
    }
}
