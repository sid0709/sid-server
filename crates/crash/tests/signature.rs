//! The signature from real (small) minidumps, read by the same parser the service uses.

mod common;

use common::{DumpSpec, bogus_dump, bomb_dump, crash_dump, header_only_dump};
use sid_crash::signature::{Signature, from_dump};

#[test]
fn a_windows_access_violation_names_the_module_and_the_offset_inside_it() {
    let dump = crash_dump(&DumpSpec::windows_access_violation(), 0);
    let signature = from_dump(&dump);
    assert_eq!(
        signature.text,
        "EXCEPTION_ACCESS_VIOLATION_READ | chrome_elf.dll+0x1a2b3c"
    );
    assert_eq!(signature.id.len(), 16);
}

#[test]
fn a_mac_exception_reads_as_the_mach_exception_it_is() {
    let dump = crash_dump(&DumpSpec::mac_bad_access(), 0);
    let signature = from_dump(&dump);
    assert_eq!(
        signature.text,
        "EXC_BAD_ACCESS / KERN_INVALID_ADDRESS | libcef.dylib+0x2468"
    );
}

#[test]
fn the_same_crash_at_another_load_address_is_the_same_signature() {
    let moved = |base: u64| {
        let spec = DumpSpec {
            module_base: base,
            instruction: base + 0x1a2b3c,
            ..DumpSpec::windows_access_violation()
        };
        from_dump(&crash_dump(&spec, 0))
    };
    assert_eq!(moved(0x7ff6_0000_0000), moved(0x7ff7_1234_0000));
    // Another place in the module is another crash.
    let elsewhere = DumpSpec {
        instruction: DumpSpec::windows_access_violation().module_base + 0x99,
        ..DumpSpec::windows_access_violation()
    };
    assert_ne!(
        from_dump(&crash_dump(&elsewhere, 0)).id,
        moved(0x7ff6_0000_0000).id
    );
}

#[test]
fn an_instruction_outside_every_module_is_an_unknown_module() {
    let spec = DumpSpec {
        instruction: 0x42,
        ..DumpSpec::windows_access_violation()
    };
    let signature = from_dump(&crash_dump(&spec, 0));
    assert_eq!(
        signature.text,
        "EXCEPTION_ACCESS_VIOLATION_READ | unknown module"
    );
}

#[test]
fn padding_after_the_streams_changes_nothing() {
    let plain = from_dump(&crash_dump(&DumpSpec::windows_access_violation(), 0));
    let padded = from_dump(&crash_dump(&DumpSpec::windows_access_violation(), 100_000));
    assert_eq!(plain, padded);
}

#[test]
fn a_dump_without_an_exception_and_a_broken_one_are_told_apart() {
    assert_eq!(from_dump(&header_only_dump()), Signature::no_exception());
    assert_eq!(from_dump(&bogus_dump()), Signature::unparsed());
    // A dump cut in the middle of its streams.
    let whole = crash_dump(&DumpSpec::windows_access_violation(), 0);
    for cut in [33, 60, 100, 200, whole.len() - 1] {
        let signature = from_dump(&whole[..cut]);
        assert!(
            signature == Signature::unparsed() || signature.text.contains('|'),
            "cut at {cut}: {signature:?}"
        );
    }
}

#[test]
fn a_dump_whose_modules_share_one_huge_record_is_refused_unread() {
    // 100 modules, each naming the same 2 MiB region as its CodeView record: read by the
    // `minidump` crate that is 200 MiB, and at the service's limit hundreds of gigabytes.
    let bomb = bomb_dump(100, 2 << 20, 0x1000);
    assert!(bomb.len() < 3 << 20);
    let signature = from_dump(&bomb);
    assert_eq!(signature.id, "unparsed");
    assert_eq!(
        signature.text,
        "unparsed: a module record is larger than expected"
    );
    // Many tiny modules do not get past the count bound.
    let many = bomb_dump(5000, 0, 0x1000);
    assert_eq!(
        from_dump(&many).text,
        "unparsed: more modules than expected"
    );
    // The same shape within every bound is an ordinary dump, read as one.
    let fine = bomb_dump(100, 4096, 0x1000);
    assert_eq!(
        from_dump(&fine).text,
        "EXCEPTION_ACCESS_VIOLATION_READ | libcef.dylib+0x100"
    );
}

#[test]
fn what_is_over_a_bound_is_told_apart_from_what_is_not_a_dump() {
    assert_eq!(from_dump(&bogus_dump()), Signature::unparsed());
    let bomb = from_dump(&bomb_dump(10, 1 << 20, 0x1000));
    assert_ne!(bomb, Signature::unparsed());
    assert_eq!(
        bomb.id,
        Signature::unparsed().id,
        "grouped with the unreadable ones"
    );
    assert!(bomb.text.starts_with("unparsed: "));
}
