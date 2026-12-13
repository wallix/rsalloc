//! `vec_direct`: the collection work of `alloc_work.rs` on `RsAlloc` as an
//! `Allocator`, called directly and not through the `__rust_alloc` shims.
//! The global allocator is rsalloc too, so everything outside the
//! collections is the same program as `vec_global`. Argument: steps.
#[global_allocator]
static A: rsalloc::RsAlloc = rsalloc::RsAlloc;

#[path = "../alloc_work.rs"]
mod alloc_work;

fn main() {
    println!("{}", alloc_work::work(rsalloc::RsAlloc, alloc_work::steps()));
}
