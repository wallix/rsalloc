//! The profile supplies the default `purge_delay`. `RSALLOC_PROFILE`
//! overrides `set_profile`, and the delay's own variable overrides both.
//!
//! As in `options_env.rs`, each case starts a child with its own variables
//! because the allocator reads the environment once per process.

use std::process::Command;

use rsalloc_core::capi::options::{
    Profile, option_get, option_set, option_set_default, profile, set_profile,
};
use rsalloc_core::tooling::mimalloc as mi;

const MARKER: &str = "RSALLOC_PROFILE_CHILD";
const CHILD_OK: i32 = 42;

/// `mi_option_purge_delay`.
const PURGE_DELAY: usize = 15;

/// The delay of `balanced` and of `throughput` where a purge returns memory.
const BALANCED: i64 = 100;
const THROUGHPUT: i64 = 1000;

fn child(case: &str) -> ! {
    // Initialise the options before testing a late profile choice.
    let v = mi::malloc(64);
    // SAFETY: a live block or null, freed once.
    unsafe { mi::free(v) };
    match case {
        "default" => {
            assert_eq!(profile(), Profile::Balanced);
            assert_eq!(option_get(PURGE_DELAY), BALANCED);
            set_profile(Profile::Throughput);
            assert_eq!(profile(), Profile::Throughput);
            assert_eq!(option_get(PURGE_DELAY), THROUGHPUT);
            set_profile(Profile::Balanced);
            assert_eq!(option_get(PURGE_DELAY), BALANCED);
            // An explicit value outlives a change of profile.
            option_set(PURGE_DELAY, 250);
            set_profile(Profile::Throughput);
            assert_eq!(option_get(PURGE_DELAY), 250);
        }
        "set_default" => {
            // `mi_option_set_default` can set an unset delay.
            option_set_default(PURGE_DELAY, 30);
            assert_eq!(option_get(PURGE_DELAY), 30);
            set_profile(Profile::Throughput);
            assert_eq!(option_get(PURGE_DELAY), 30);
        }
        "set_min" => {
            // `i64::MIN` disables purging like any negative delay. A later
            // default or profile change must preserve that explicit choice.
            option_set(PURGE_DELAY, i64::MIN);
            assert_eq!(option_get(PURGE_DELAY), i64::MIN + 1);
            option_set_default(PURGE_DELAY, 30);
            set_profile(Profile::Throughput);
            assert_eq!(option_get(PURGE_DELAY), i64::MIN + 1);
            // Option 20 is `mi_option_max_warnings`, which defaults to 32.
            option_set(20, i64::MIN);
            assert!(option_get(20) < 0);
        }
        "set_default_min" => {
            // Setting a default for an unset delay makes it explicit,
            // even for `i64::MIN`.
            option_set_default(PURGE_DELAY, i64::MIN);
            assert_eq!(option_get(PURGE_DELAY), i64::MIN + 1);
            set_profile(Profile::Throughput);
            option_set_default(PURGE_DELAY, 30);
            assert_eq!(option_get(PURGE_DELAY), i64::MIN + 1);
        }
        "env_min" => {
            assert_eq!(option_get(PURGE_DELAY), i64::MIN + 1);
        }
        "env_throughput" => {
            assert_eq!(profile(), Profile::Throughput);
            assert_eq!(option_get(PURGE_DELAY), THROUGHPUT);
            set_profile(Profile::Balanced);
            assert_eq!(profile(), Profile::Throughput, "the environment wins");
            assert_eq!(option_get(PURGE_DELAY), THROUGHPUT);
        }
        "env_balanced" => {
            set_profile(Profile::Throughput);
            assert_eq!(profile(), Profile::Balanced, "the environment wins");
            assert_eq!(option_get(PURGE_DELAY), BALANCED);
        }
        "env_invalid" => {
            assert_eq!(profile(), Profile::Balanced);
            set_profile(Profile::Throughput);
            assert_eq!(profile(), Profile::Throughput);
        }
        "env_option" => {
            assert_eq!(profile(), Profile::Throughput);
            assert_eq!(option_get(PURGE_DELAY), 7, "the option's variable wins");
            // `mi_option_set_default` must preserve the environment's value.
            option_set_default(PURGE_DELAY, 30);
            assert_eq!(option_get(PURGE_DELAY), 7);
        }
        "env_option_balanced" => {
            assert_eq!(profile(), Profile::Balanced);
            assert_eq!(option_get(PURGE_DELAY), THROUGHPUT);
        }
        other => panic!("unknown case {other}"),
    }
    std::process::exit(CHILD_OK);
}

#[test]
#[cfg_attr(miri, ignore)] // spawns child processes
fn the_profile_decides_the_purge_delay() {
    if let Ok(case) = std::env::var(MARKER) {
        child(&case);
    }
    let cases: [(&str, &[(&str, &str)]); 10] = [
        ("default", &[]),
        ("set_default", &[]),
        ("set_min", &[]),
        ("set_default_min", &[]),
        (
            "env_min",
            &[("RSALLOC_PURGE_DELAY", "-9223372036854775808")],
        ),
        ("env_throughput", &[("RSALLOC_PROFILE", "Throughput")]),
        ("env_balanced", &[("RSALLOC_PROFILE", "balanced")]),
        // Not a profile, and `MIMALLOC_` is not the prefix of one.
        (
            "env_invalid",
            &[
                ("RSALLOC_PROFILE", "fast"),
                ("MIMALLOC_PROFILE", "throughput"),
            ],
        ),
        (
            "env_option",
            &[
                ("RSALLOC_PROFILE", "throughput"),
                ("RSALLOC_PURGE_DELAY", "7"),
            ],
        ),
        ("env_option_balanced", &[("MIMALLOC_PURGE_DELAY", "1000")]),
    ];
    let exe = std::env::current_exe().expect("current_exe");
    for (case, vars) in cases {
        let out = Command::new(&exe)
            .env(MARKER, case)
            .env_remove("RSALLOC_PROFILE")
            .env_remove("RSALLOC_PURGE_DELAY")
            .env_remove("MIMALLOC_PURGE_DELAY")
            .env_remove("MIMALLOC_RESET_DELAY")
            .envs(vars.iter().copied())
            .arg("--test-threads=1")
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
