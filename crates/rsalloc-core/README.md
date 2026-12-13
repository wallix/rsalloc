# rsalloc-core

`rsalloc-core` implements WALLIX's Rust port of mimalloc v3.7.2.
For a global allocator or a thread-owned heap, depend on the safe API
[`rsalloc`](https://crates.io/crates/rsalloc).

```toml
[dependencies]
rsalloc = "0.2"
```

The core manages slice arenas, size classes, heaps and their per-thread
theaps, and cross-thread frees. Unix and Windows use OS mappings. WebAssembly uses linear
memory. Bare-metal firmware supplies a fixed region.

If you depend directly on `rsalloc-core`, import it as `rsalloc_core`.
`good_size` returns the usable size for a request without allocating a block.

```rust
let capacity = rsalloc_core::good_size(37);
assert!(capacity >= 37);
```

See the [repository README](https://github.com/wallix/rsalloc#readme) for Cargo features, double-free
checks by build, bare-metal setup and the C interface.

MIT licensed. See [LICENSE](LICENSE) and [NOTICE](NOTICE).
