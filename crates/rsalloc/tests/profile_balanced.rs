//! With the default `balanced` profile, an arena free after the short
//! delay can return memory to the OS without an explicit collection or
//! option setting. The environment can select `throughput` instead.
//!
//! A separate binary isolates the global allocator and process-wide
//! profile. Concurrent tests could change the process's resident set.

use rsalloc::RsAlloc;
use rsalloc_core::api::{Profile, profile};
use rsalloc_core::capi::options::option_get;
use std::process::Command;

#[global_allocator]
static ALLOC: RsAlloc = RsAlloc::balanced();

/// `mi_option_purge_delay`.
const PURGE_DELAY: usize = 15;
/// `mi_option_arena_purge_mult`.
const ARENA_PURGE_MULT: usize = 24;

const MARKER: &str = "RSALLOC_PROFILE_BALANCED_CHILD";
const CHILD_OK: i32 = 42;

/// Number of [`BLOCK`]-byte allocations held at once. Each 1 MiB block gets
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
#[cfg_attr(miri, ignore)] // no resident set there, and no purge
fn the_default_returns_memory_after_its_delay() {
    if std::env::var(MARKER).is_ok() {
        return; // the child of the test below
    }
    assert_eq!(profile(), Profile::Balanced);
    let delay = option_get(PURGE_DELAY) * option_get(ARENA_PURGE_MULT);
    assert_eq!(delay, 400);
    let mut blocks: Vec<Vec<u8>> = (0..COUNT).map(|_| vec![0x5A; BLOCK]).collect();
    // Read back, so the fill is not optimised into untouched zero pages.
    assert!(blocks.iter().all(|b| b[BLOCK - 1] == 0x5A));
    let live = rss();
    blocks.clear();
    let freed = rss();
    // Expiry alone does no work. Allocate and free a page to trigger
    // an expiry check.
    std::thread::sleep(std::time::Duration::from_millis(delay as u64 + 100));
    drop(std::hint::black_box(vec![0x5Au8; BLOCK]));
    let after = rss();
    if live == 0 {
        return; // no `smaps_rollup` (not Linux, or before 4.14)
    }
    let returned = live.saturating_sub(after);
    assert!(
        returned >= COUNT * BLOCK / 2,
        "freeing {} bytes in the balanced profile returned only {returned} \
         (resident {live} -> {freed} -> {after})",
        COUNT * BLOCK
    );
}

#[test]
#[cfg_attr(miri, ignore)] // spawns a child process
fn the_environment_selects_throughput() {
    if std::env::var(MARKER).is_ok() {
        assert_eq!(profile(), Profile::Throughput);
        assert_eq!(option_get(PURGE_DELAY), 1000);
        std::process::exit(CHILD_OK);
    }
    let exe = std::env::current_exe().expect("current_exe");
    let out = Command::new(exe)
        .env(MARKER, "1")
        .env("RSALLOC_PROFILE", "throughput")
        .env_remove("RSALLOC_PURGE_DELAY")
        .env_remove("MIMALLOC_PURGE_DELAY")
        .env_remove("MIMALLOC_RESET_DELAY")
        .args(["--test-threads=1", "the_environment_selects_throughput"])
        .output()
        .expect("spawn child");
    assert_eq!(
        out.status.code(),
        Some(CHILD_OK),
        "stdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
}
