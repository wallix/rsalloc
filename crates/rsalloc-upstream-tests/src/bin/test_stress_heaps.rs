//! Runs upstream `test-stress-heaps` (see the crate docs).

#![forbid(unsafe_code)]

#[cfg(target_os = "linux")]
fn main() {
    rsalloc_upstream_tests::run(rsalloc_upstream_tests::up_test_stress_heaps_main)
}

#[cfg(not(target_os = "linux"))]
fn main() {}
