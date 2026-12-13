# rsalloc

`rsalloc` is a port of [mimalloc](https://github.com/microsoft/mimalloc)
v3.7.2 to Rust, by WALLIX, inspired by
[rusty_alloc](https://github.com/Remade-With-Rust/rusty_alloc). It is meant
to be used from safe Rust, with as little `unsafe` as the
job allows and C-level performance; the mimalloc C ABI (`mi_*`, `malloc`
override) is a secondary surface. It tracks upstream mimalloc's structure
and semantics and is checked against it by a differential oracle. MIT licensed; see
[LICENSE](LICENSE) and [NOTICE](NOTICE).

## Rust

Add `rsalloc` to your application's `Cargo.toml` (Rust 1.88 or later).
It pulls in the implementation crate, `rsalloc-core`, automatically.

```toml
[dependencies]
rsalloc = "0.1"
```

```rust
use rsalloc::RsAlloc;

#[global_allocator]
static ALLOC: RsAlloc = RsAlloc;
```

For a thread-owned heap, use `rsalloc::Heap`. With Rust 1.100 or later,
enable the `allocator-api` feature to use `Vec::new_in(&heap)` and
`Box::new_in(value, RsAlloc)`. See the [API crate README](crates/rsalloc/README.md).

## C ABI and Linux interposition

`rsalloc-ffi` builds shared and static libraries. The
[C header](include/rsalloc.h) lists the supported subset of the mimalloc
v3.7.2 ABI, including aligned allocation, heaps, arenas, options and statistics.

```c
#include "rsalloc.h"

int main(void) {
    void *p = mi_malloc(64);
    if (!p) return 1;
    mi_free(p);
    return 0;
}
```

On Linux, save the example as `example.c` and run from the repository root.

```sh
cargo build --release -p rsalloc-ffi
cc -Iinclude example.c -Ltarget/release -lrsalloc_ffi -o example
LD_LIBRARY_PATH="$PWD/target/release" ./example
```

The thread-local heap pointer costs least when the allocator is linked into
the executable. The linker then turns its TLS accesses into local-exec ones.

```sh
cc -Iinclude example.c target/release/librsalloc_ffi.a -lpthread -ldl -lm -o example
```

To replace `malloc` and `free` in a dynamically linked Linux program, preload
the separate `rsalloc-override` library. On x86-64 glibc, use the build that
`task build:preload` packages. It uses the pinned nightly with
`-Z tls-model=initial-exec`, so `malloc` and `free` read the heap slot as
upstream mimalloc does. The stable build calls `__tls_get_addr` twice per
`malloc`/`free` pair, which costs about 38 extra instructions.

```sh
task build:preload
LD_PRELOAD="$PWD/target/preload-ie/dist/librsalloc_override.so" ./your-program
```

Load the initial-exec library at startup, through `LD_PRELOAD` or as a
dependency of the executable. It sets `DF_STATIC_TLS`, so a later `dlopen`
works only while glibc's surplus static TLS lasts. For `dlopen`, and on other
targets, use the general-dynamic build (`cargo build --release -p
rsalloc-override`, `target/release/librsalloc_override.so`).

## Architecture

The [allocator core](crates/rsalloc-core/README.md) groups blocks by size in pages.
Arenas supply pages in 64 KiB slices on 64-bit hosts
and 32 KiB slices on 32-bit hosts. A small allocation
pops a free block from a page. A large block can occupy a page by itself.
The allocator locates page metadata through aligned addresses or a page map.

Threads share heaps. Each thread allocates through its own local view of a
heap (a *theap*). Remote frees join an atomic list on the page. A thread
exiting with live blocks abandons their pages for the same heap to reclaim.

On Unix and Windows the default purge delay is 1000 ms. The allocator checks
for expired ranges during later frees and collection. An idle thread can call
`mi_collect(true)` to purge pending memory before it parks. Set
`RSALLOC_PURGE_DELAY=0` for immediate purging or `-1` to disable it.
The allocator also accepts `MIMALLOC_` option names. The
[options table](crates/rsalloc-core/src/options.rs) lists which settings affect behavior.

## Cargo features

| Core feature | Effect |
| --- | --- |
| `std` (default) | Enables thread-local heaps and environment options. |
| `debug_checks` | Enables debug diagnostics and extra decommit checks on Unix. |
| `secure` | Adds encoded free lists, block padding and canaries, randomized reuse and metadata protection. |
| `guarded` | Enables sampled trailing guard pages where the backend supports page protection. |
| `stats`, `stats_detailed` | Count allocations and pages, with per-bin and requested sizes at the detailed level. |
| `profile` | Keeps the unwind guard on `Allocator` trait calls in profiling builds. |

## Upgrading C callers

**Recompile against [rsalloc.h](include/rsalloc.h).** Arena IDs are
pointers, subprocess IDs are structs, option numbers change from 26 on and
the statistics layout is version 6. Use the `mi_theap_*` defaults and
guarded setters. The [migration guide](docs/v3-migration.md#decisions)
lists the removed entry points.

- A detected double free is reported with `EAGAIN` and dropped. Detection
  depends on the build and the state of the page. Invalid frees can still
  corrupt memory, fault or trigger a fatal corruption check. Only pass
  null or a live allocation to `free`.
- With `guarded`, `RSALLOC_GUARDED_SAMPLE_RATE` counts bytes. Its default
  is zero, which disables sampling. Set the size bounds with
  `RSALLOC_GUARDED_MIN` and `RSALLOC_GUARDED_MAX`.
- Heap delete and destroy refuse immediate teardown while another thread
  has a theap attached. The request consumes the handle, prevents new
  attachments and finishes on the last detach. Quiesce users before
  destroy, which invalidates every block of the heap.

See the [threat model](docs/threat-model.md) and
[unsafe code inventory](crates/rsalloc-core/UNSAFE.md).

## Bare metal and WebAssembly

For bare metal, depend directly on `rsalloc-core` for region setup.
Its Rust library name is `rsalloc_core`. Disable default features on both crates.

```toml
[dependencies]
rsalloc = { version = "0.1", default-features = false }
rsalloc-core = { version = "0.1", default-features = false }
```

Set `panic = "abort"` in the firmware profile. Use
`RUSTFLAGS="--cfg rsalloc_single_threaded"` to assert a single allocation context.
Keep allocator calls out of interrupt handlers. Give the allocator a static
region before the first allocation. A region is a whole number of 8 KiB
slices, aligned to one. The core carves it into arenas of 128 KiB (one slice
of each holds its bookkeeping on a 32-bit target), takes what is left as
pages directly, and keeps a page-map slice at the top; the smallest region is
24 KiB on a 32-bit target. `rsalloc_core::fixed` sizes a region at compile time:
`region_for_allocs(size, count)` for `count` live blocks of `size` bytes,
`region_for(bytes)` for a number of usable bytes, `good_region_size(budget)`
for the best region within a budget, and `shape_of(size)` for the page a
size gets.

```rust
use rsalloc_core::fixed::{Region, region_for_allocs};

// Three live 16 KiB tables, and room for everything smaller.
static HEAP: Region<{ region_for_allocs(16 * 1024, 3) }> = Region::new();

fn init_heap() {
    HEAP.give().expect("register heap region");
}
```

On `wasm32-unknown-unknown`, the single-threaded backend uses `memory.grow`
and recycles freed space within linear memory. Linear memory cannot shrink.
Budget for arena rounding in 16 MiB chunks. A 20 MiB allocation can grow
linear memory by 48 MiB and a 33 MiB allocation by 64 MiB. The
[wasm self-test](bench/wasm-selftest.mjs) bounds marginal growth and
checks that repeated cycles reuse the space.
Neither the wasm nor the fixed-region backend supports guard pages. Run the
`rsalloc-wasm` self-test with Node.js.

```sh
task wasm:selftest
```

## Tests and benchmarks

Every check is a task of [`Taskfile.yml`](Taskfile.yml), run with
[task-rs](https://github.com/wallix/task-rs): `task --list`. CI runs the same
tasks, in the pinned image of `.devcontainer/Dockerfile`, which holds `task`,
the toolchains and every tool the checks call.

```sh
task gates   # the pre-merge gates
task ci      # everything a pull request must pass
task test    # the tests alone
```

The workspace tests use the debug profile: some tests use allocation counters
that only debug builds maintain.

The `rsalloc-bench` harness runs allocation workloads and replays traces.
Run the same workload with `rs` and `sys` to compare against the system
allocator.

```sh
task bench:harness -- malloc-small rs 1000000 42
task bench:harness -- malloc-small sys 1000000 42
```

For per-operation instruction counts on Linux, `bench:opscan` checks out the
`oracle/mimalloc-v3` submodule, builds the C mimalloc reference with CMake and the
override shim, and runs the comparison under Valgrind's Callgrind.
`bench:icount` does the same for whole programs.

```sh
task bench:opscan
task bench:icount
```
