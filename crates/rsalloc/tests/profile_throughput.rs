//! A `Throughput` global allocator selects upstream's `throughput` defaults
//! for the process. `RSALLOC_PROFILE` overrides the profile and
//! `RSALLOC_PURGE_DELAY` overrides the delay.
//!
//! A separate binary isolates the global allocator and process-wide profile.
//! Each environment case runs in a child because the allocator reads the
//! environment once per process.

use rsalloc::{RsAlloc, Throughput};
use rsalloc_core::api::{Profile, profile};
use rsalloc_core::capi::options::option_get;
use std::process::Command;

#[global_allocator]
static ALLOC: Throughput = RsAlloc::throughput();

/// `mi_option_purge_delay`.
const PURGE_DELAY: usize = 15;

const MARKER: &str = "RSALLOC_PROFILE_THROUGHPUT_CHILD";
const CHILD_OK: i32 = 42;

/// The profile and the purge delay this process must run with.
fn expect(want: Profile, delay: i64) {
    // The harness has allocated long before a test runs.
    assert_eq!(profile(), want);
    // Miri's mock purges nothing: the delay is off in both profiles.
    if !cfg!(miri) {
        assert_eq!(option_get(PURGE_DELAY), delay);
    }
    // Both handles are one allocator.
    let v: Vec<u8> = vec![7; 4096];
    assert_eq!(v[4095], 7);
}

#[test]
fn the_handle_selects_throughput() {
    match std::env::var(MARKER).as_deref() {
        Ok("env_balanced") => expect(Profile::Balanced, 100),
        Ok("env_delay") => expect(Profile::Throughput, 5),
        Ok(other) => panic!("unknown case {other}"),
        Err(_) => {
            expect(Profile::Throughput, 1000);
            return;
        }
    }
    std::process::exit(CHILD_OK);
}

#[test]
#[cfg_attr(miri, ignore)] // spawns child processes
fn the_environment_overrides_the_handle() {
    if std::env::var(MARKER).is_ok() {
        return; // a child runs the test above
    }
    let exe = std::env::current_exe().expect("current_exe");
    for (case, var, value) in [
        ("env_balanced", "RSALLOC_PROFILE", "balanced"),
        ("env_delay", "RSALLOC_PURGE_DELAY", "5"),
    ] {
        let out = Command::new(&exe)
            .env(MARKER, case)
            .env_remove("RSALLOC_PROFILE")
            .env_remove("RSALLOC_PURGE_DELAY")
            .env_remove("MIMALLOC_PURGE_DELAY")
            .env_remove("MIMALLOC_RESET_DELAY")
            .env(var, value)
            .args(["--test-threads=1", "the_handle_selects_throughput"])
            .output()
            .expect("spawn child");
        assert_eq!(
            out.status.code(),
            Some(CHILD_OK),
            "case {case}\nstdout:\n{}\nstderr:\n{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
    }
}
