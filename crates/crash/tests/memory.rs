//! The memory a hostile dump can make the service use. This file holds one test and nothing else,
//! so that no other test of this process disturbs the measurement.

#![cfg(unix)]

mod common;

use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
    time::Duration,
};

use common::bomb_dump;

/// The resident memory of this process, in KiB, as `ps` says.
fn resident_kib() -> u64 {
    let output = std::process::Command::new("ps")
        .args(["-o", "rss=", "-p", &std::process::id().to_string()])
        .output()
        .unwrap();
    String::from_utf8_lossy(&output.stdout)
        .trim()
        .parse()
        .unwrap_or(0)
}

#[test]
fn a_small_hostile_dump_does_not_make_the_signature_allocate_hundreds_of_times_its_size() {
    // 100 modules naming one 2 MiB region: the dump is 2.1 MiB; the `minidump` crate, handed
    // it, grew the process by about 200 MiB.
    let dump = bomb_dump(100, 2 << 20, 0x1000);
    let dump_mib = dump.len() as f64 / 1_048_576.0;
    let before = resident_kib();
    let peak = Arc::new(AtomicU64::new(before));
    let stop = Arc::new(AtomicBool::new(false));
    let sampler = {
        let (peak, stop) = (Arc::clone(&peak), Arc::clone(&stop));
        std::thread::spawn(move || {
            while !stop.load(Ordering::Relaxed) {
                peak.fetch_max(resident_kib(), Ordering::Relaxed);
                std::thread::sleep(Duration::from_millis(2));
            }
        })
    };
    let started = std::time::Instant::now();
    for _ in 0..20 {
        let signature = sid_crash::signature::from_dump(&dump);
        assert_eq!(signature.id, "unparsed");
    }
    let took = started.elapsed();
    stop.store(true, Ordering::Relaxed);
    sampler.join().unwrap();
    let growth_mib = peak.load(Ordering::Relaxed).saturating_sub(before) as f64 / 1024.0;
    // Bounded: nowhere near the 200 MiB that one reading used to take (a margin for the sampler).
    assert!(
        growth_mib < dump_mib + 40.0,
        "the process grew by {growth_mib:.0} MiB for a {dump_mib:.1} MiB dump"
    );
    assert!(took < Duration::from_secs(5), "{took:?}");
}
