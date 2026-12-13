# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.0.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [0.2.0] - 2026-12-14

### Changed

- Unix and Windows now default to `balanced` to reduce resident memory in
  multithreaded programs. The purge delay drops from 1000 ms to 100 ms.
  The allocator can now return freed memory to the OS between collections
  as threads allocate or free pages. It can skip the delay for a thread's
  first and last pages of a given size and for unused pages left when a
  thread exits. Use `RsAlloc::throughput()` as the global allocator or set
  `RSALLOC_PROFILE=throughput` to restore upstream mimalloc's defaults.

### Added

- `RsAlloc::balanced()`, `RsAlloc::throughput()` and the `Throughput` global
  allocator handle, which selects the `throughput` profile (upstream
  mimalloc's defaults) for the process. `RSALLOC_PROFILE=balanced|throughput`
  overrides the program's choice, and `RSALLOC_PURGE_DELAY` wins over both.
- `collect(force)` (mimalloc's `mi_collect`) frees unused pages in the
  calling thread's default heap. With a positive delay, it also tries to
  return freed memory to the OS once the delay expires. Use `collect(true)`
  to include memory still waiting for release. Neither profile runs a
  background purge.
- `set_purge_delay(millis)`, the `purge_delay` option of either profile.
  Any negative value, `i64::MIN` included, disables purging.

## [0.1.0]

First release (0.1.0) of `rsalloc`, the safe Rust API for the mimalloc v3.7.2
port in `rsalloc-core`. Add `rsalloc = "0.1"` and import `rsalloc::{RsAlloc, Heap}`.

### Added

- `RsAlloc`, a `GlobalAlloc` and, with the `allocator-api` feature on Rust
  1.100 or later, an `Allocator`.
- `Heap`, a thread-owned first-class heap whose live blocks move to the
  main heap on drop, and `Heap::new_destroyable`, which frees them all.
  Callers need no `unsafe`.
- Features `std`, `debug_checks`, `secure` and `profile`, forwarded to the
  core.

### Changed

- Use `RSALLOC_*` for allocator options and `--cfg rsalloc_single_threaded`
  for single-threaded firmware. The `MIMALLOC_*` options remain supported.
- `RsAlloc` and `Heap` now use the v3.7.2 core. A Rust `Heap` remains
  thread-bound and keeps its theap pinned until drop.
