//! Tests of the prescan: what is a dump, what is over a bound, and that nothing panics on a damaged one.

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
