//! `collect(true)` can return freed memory to the OS before a positive
//! purge delay expires. With no background purge, an idle process can
//! keep that memory resident until a thread collects.
//!
//! These tests share a separate binary because the RSS test changes a
//! process-wide option. The live-block test can also affect the resident
//! set and collect pending ranges.

use rsalloc::RsAlloc;
use std::alloc::{GlobalAlloc, Layout};

/// Number of [`BLOCK`]-byte blocks held at once. Each 1 MiB block gets
/// its own page. With the standard geometry and no fallback to direct OS
/// mappings, these arena pages fall below the immediate-purge threshold.
const COUNT: usize = 64;
const BLOCK: usize = 1 << 20;

/// The resident set, exact (`smaps_rollup` walks the page tables); 0 where
/// it cannot be read.
fn rss() -> usize {
    std::fs::read_to_string("/proc/self/smaps_rollup")
        .ok()
        .and_then(|s| {
            s.lines()
                .find_map(|l| l.strip_prefix("Rss:"))
                .and_then(|v| v.trim().trim_end_matches("kB").trim().parse::<usize>().ok())
        })
        .map_or(0, |kib| kib * 1024)
}

#[test]
#[cfg_attr(miri, ignore)] // no resident set there
fn a_forced_collect_returns_freed_memory() {
    // The delay outlasts the test so the freed ranges stay pending.
    rsalloc::set_purge_delay(3_600_000);
    let layout = Layout::from_size_align(BLOCK, 8).unwrap();
    let blocks: Vec<*mut u8> = (0..COUNT)
        .map(|_| {
            // SAFETY: a valid layout; the block is freed once, below.
            let p = unsafe { RsAlloc.alloc(layout) };
            assert!(!p.is_null());
            // SAFETY: a live block of `BLOCK` bytes; every page made resident.
            unsafe { p.write_bytes(0x5A, BLOCK) };
            p
        })
        .collect();
    let live = rss();
    for p in blocks {
        // SAFETY: allocated above with `layout`, freed once.
        unsafe { RsAlloc.dealloc(p, layout) };
    }
    rsalloc::collect(true);
    let after = rss();
    if live == 0 {
        return; // no `smaps_rollup` (not Linux, or before 4.14)
    }
    let returned = live.saturating_sub(after);
    assert!(
        returned >= COUNT * BLOCK / 2,
        "a forced collect returned only {returned} of {} freed bytes \
         (resident {live} -> {after})",
        COUNT * BLOCK
    );
}

#[test]
fn live_blocks_survive_a_collect() {
    let sizes = [16usize, 200, 4096, 70_000, 600_000];
    let blocks: Vec<(*mut u8, Layout)> = sizes
        .iter()
        .map(|&size| {
            let layout = Layout::from_size_align(size, 8).unwrap();
            // SAFETY: a valid layout; the block is freed once, below.
            let p = unsafe { RsAlloc.alloc(layout) };
            assert!(!p.is_null());
            // SAFETY: a live block of `size` bytes.
            unsafe { p.write_bytes(0xC3, size) };
            (p, layout)
        })
        .collect();
    rsalloc::collect(false);
    rsalloc::collect(true);
    for (p, layout) in blocks {
        // SAFETY: a live block of `layout.size()` bytes, freed once.
        unsafe {
            assert_eq!(p.read(), 0xC3);
            assert_eq!(p.add(layout.size() - 1).read(), 0xC3);
            RsAlloc.dealloc(p, layout);
        }
    }
}
