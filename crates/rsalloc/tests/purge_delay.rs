//! With a long positive purge delay, freeing the first batch should
//! reduce RSS by less than half the batch size. With `set_purge_delay(0)`,
//! freeing the second batch should return at least half.
//!
//! This test runs in its own binary because it changes a process-wide
//! option and concurrent tests can change the resident set.

use rsalloc::RsAlloc;
use std::alloc::{GlobalAlloc, Layout};

/// Number of [`BLOCK`]-byte blocks held at once. Each 1 MiB block gets
/// its own page. With the standard geometry and no fallback to direct OS
/// mappings, these arena pages fall below the immediate-purge threshold.
const COUNT: usize = 64;
const BLOCK: usize = 1 << 20;

/// The delay outlasts the test so no scheduled purge comes due.
const NEVER_IN_THIS_TEST: i64 = 3_600_000;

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

/// Return the resident set after writing [`COUNT`] newly allocated
/// blocks and again after freeing them.
fn churn() -> (usize, usize) {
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
    (live, rss())
}

#[test]
#[cfg_attr(miri, ignore)] // no resident set there
fn the_delay_decides_when_freed_memory_returns() {
    rsalloc::set_purge_delay(NEVER_IN_THIS_TEST);
    let (live, after) = churn();
    if live == 0 {
        return; // no `smaps_rollup` (not Linux, or before 4.14)
    }
    let returned = live.saturating_sub(after);
    assert!(
        returned < COUNT * BLOCK / 2,
        "freeing {} bytes under a purge delay returned {returned} at once \
         (resident {live} -> {after})",
        COUNT * BLOCK
    );
    // Purge pending ranges before zero disables their collection.
    rsalloc::collect(true);

    rsalloc::set_purge_delay(0);
    let (live, after) = churn();
    let returned = live.saturating_sub(after);
    assert!(
        returned >= COUNT * BLOCK / 2,
        "freeing {} bytes under a zero purge delay returned only {returned} \
         (resident {live} -> {after})",
        COUNT * BLOCK
    );
}
