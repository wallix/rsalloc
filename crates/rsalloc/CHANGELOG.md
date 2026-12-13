# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.0.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

### Added

- `collect(force)` (mimalloc's `mi_collect`) frees unused pages in the
  calling thread's default heap. `collect(false)` tries to return memory
  due for release to the OS. An idle server can call `collect(true)` to
  request all pending releases before a positive delay expires. The
  allocator runs no background purge.
- `set_purge_delay(millis)` lets you adjust how long freed memory waits
  for release (the `purge_delay` option).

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
