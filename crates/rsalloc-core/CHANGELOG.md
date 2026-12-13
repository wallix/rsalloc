# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.0.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [0.2.0] - 2026-12-14

### Changed

- On Unix and Windows, all entry points now default to `balanced` to reduce
  resident memory in multithreaded programs. This includes the `mi_*` C ABI
  and the `malloc` override. `purge_delay` drops from 1000 ms to 100 ms.
  The allocator can now return freed memory to the OS between collections
  as threads allocate or free pages. It can skip the delay for a thread's
  first and last pages of a given size and for unused pages left when a
  thread exits. Set `RSALLOC_PROFILE=throughput` or call
  `api::set_profile(Profile::Throughput)` to restore upstream mimalloc's
  defaults.
- `mi_option_set_default(mi_option_purge_delay, ..)` preserves an explicit
  delay from the environment or a setter even when it equals the default.

### Added

- `api::Profile`, `api::set_profile` and `api::profile` select and report
  the `balanced` or `throughput` defaults and purge policy. `RSALLOC_PROFILE`
  overrides `set_profile`. Each option's own variable overrides the profile.
- `api::collect` (`mi_collect`) and `api::set_purge_delay`.

### Fixed

- Where `long` is 64 bits, `mi_option_set` stores `i64::MIN` (`LONG_MIN`)
  as `i64::MIN + 1` to keep the value explicit. `mi_option_set_default`
  does the same when it sets a value. The environment now accepts
  `i64::MIN` and stores it as `i64::MIN + 1`, except that options measured
  in KiB still map negative inputs to 0. Any negative `purge_delay`
  disables purging.
- The safety contract of `process::set_destroy_on_exit` applies to every
  nonzero value. Negative values enable teardown at exit just like 1.

## [0.1.0]

First release (0.1.0) of `rsalloc-core`, the implementation of `rsalloc`.
The Rust library name is `rsalloc_core`.

### Added

- Arenas of slices, page metadata lookup, shared heaps with a theap per
  thread, remote frees and per-heap abandoned page reclaim.
- Backends for Linux, macOS, Windows, `wasm32-unknown-unknown` (linear
  memory) and bare metal (a static `fixed::Region`), with mimalloc's
  geometry on 32- and 64-bit targets.
- Features `debug_checks`, `secure` (upstream
  `MI_SECURE=4`) and sampled guard pages; fork handlers on Linux and macOS.
- A public surface of `good_size`, `VERSION`, `MI_COMPAT_VERSION`,
  `version` and the `fixed` module; the internal modules are crate-private.

### Changed

- Import the core as `rsalloc_core`. Use the `RSALLOC_` prefix for runtime
  options and `--cfg rsalloc_single_threaded` for single-threaded firmware.
  The `MIMALLOC_*` options remain supported.
- Link C programs with `-lrsalloc_ffi` and use `rsalloc_version()` for
  the project version. The `mi_*` symbols keep their upstream names.
- The C ABI follows v3.7.2. Rebuild callers against `rsalloc.h` for
  the new IDs, option indices, theap operations and version 6 statistics.
- Detected double frees report `EAGAIN` and drop the duplicate. Guarded
  sampling counts bytes and defaults to off. Delete and destroy defer
  teardown while another thread has a theap attached.
- The default purge delay on Unix and Windows is now 1000 ms. Set
  `RSALLOC_PURGE_DELAY=10` to restore the previous delay.
- Wasm reserves arenas in 16 MiB chunks. A 20 MiB block can cost 48 MiB
  of linear memory. Repeated cycles reuse that reservation.

- `fixed` sizes a region for the v3 core's fixed geometry: 8 KiB slices,
  arenas of 128 KiB and a page map, instead of 2.4.5 segments. A `Region` is
  a whole number of slices and is slice-aligned (`REGION_ALIGN` is 8 KiB,
  was 16 bytes: the page map indexes slices by address, and the backend
  aligns by address); `MIN_REGION` is the theap, a page and the page map
  (24 KiB on a 32-bit target). `usable_bytes` counts the bytes left for
  pages after the arenas' bookkeeping, the theap and the page map;
  `good_region_size` returns the smallest region serving the most within the
  budget; `region_for`, `region_for_allocs` and `region_capacity` count
  slices and arenas instead of segments.
- `fixed::dedicated_segments` is `fixed::singleton_slices`, and
  `Shape::dedicated_segments` is `Shape::singleton_slices`: the slices of the
  page a block above `LARGEST_SHARED_ALLOC` (10 KiB, was 2 MiB) takes for
  itself. `Shape` adds `from_arena`; `fixed::ARENA_SLICE_SIZE` is new.
