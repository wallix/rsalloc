//! `vec_heap`: the collection work of `alloc_work.rs` inside a first-class
//! heap, borrowed by every collection. Argument: steps.
#[global_allocator]
static A: rsalloc::RsAlloc = rsalloc::RsAlloc;

#[path = "../alloc_work.rs"]
mod alloc_work;

fn main() {
    let heap = rsalloc::Heap::new();
    println!("{}", alloc_work::work(&heap, alloc_work::steps()));
}
