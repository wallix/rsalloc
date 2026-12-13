# rsalloc

`rsalloc` provides a safe Rust API for WALLIX's port of mimalloc v3.7.2.
Add it to your `Cargo.toml` to pull in the implementation crate,
[`rsalloc-core`](https://crates.io/crates/rsalloc-core).

```toml
[dependencies]
rsalloc = "0.2"
```

Register `RsAlloc` once in your binary to use it for ordinary Rust allocations.

```rust
use rsalloc::RsAlloc;

#[global_allocator]
static ALLOC: RsAlloc = RsAlloc;
```

`Heap::new()` creates a thread-owned heap. On drop it moves live allocations
to the main heap. Use `Heap::new_destroyable()` to free them all
on drop.

With Rust 1.100 or later, enable the `allocator-api` feature to use either
handle with collections. A collection that borrows a heap cannot outlive it.

```rust
use rsalloc::Heap;

let heap = Heap::new_destroyable();
let mut values = Vec::new_in(&heap);
values.push(42);
```

`RsAlloc` defaults to `balanced` to reduce resident memory in multithreaded
programs. On Unix and Windows, the default delay before returning freed
memory to the OS is 100 ms (400 ms for the larger ranges the allocator
reserves). Between collections, the allocator checks for memory due for
release when freeing pages and periodically during allocation.

The allocator can skip the delay when a thread gets its first page of a
given size, releases its last page of that size or exits with unused pages.

`throughput` uses upstream mimalloc's defaults. On Unix and Windows the
delay is one second (four seconds for the larger ranges). The allocator
checks for memory due for release only at collection. Automatic collection
stops when allocations stop.

The global allocator selects the profile. The environment variable
`RSALLOC_PROFILE=balanced|throughput` overrides that choice.

```rust
#[global_allocator]
static ALLOC: rsalloc::Throughput = rsalloc::RsAlloc::throughput();
```

A `throughput` server can call `rsalloc::collect(false)` on a timer or
`rsalloc::collect(true)` when it goes idle. `rsalloc::set_purge_delay` sets
the delay of either profile.

The default build requires Rust 1.88 or later. All features except
`allocator-api` forward to the core crate. See the
[repository README](https://github.com/wallix/rsalloc#readme) for
hardening and the single-threaded `no_std` configuration.

MIT licensed. See [LICENSE](LICENSE) and [NOTICE](NOTICE).
