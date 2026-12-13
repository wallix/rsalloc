# rsalloc

`rsalloc` provides a safe Rust API for WALLIX's port of mimalloc v3.7.2.
Add it to your `Cargo.toml` to pull in the implementation crate,
[`rsalloc-core`](https://crates.io/crates/rsalloc-core).

```toml
[dependencies]
rsalloc = "0.1"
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

The default build requires Rust 1.88 or later. All features except
`allocator-api` forward to the core crate. See the
[repository README](https://github.com/wallix/rsalloc#readme) for
hardening and the single-threaded `no_std` configuration.

MIT licensed. See [LICENSE](LICENSE) and [NOTICE](NOTICE).
