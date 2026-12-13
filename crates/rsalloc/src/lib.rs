//! Safe Rust API for [`rsalloc-core`](https://docs.rs/rsalloc-core), a Rust port of mimalloc v3.7.2.
//!
//! [`RsAlloc`] is a real [`core::alloc::GlobalAlloc`]:
//!
//! ```ignore
//! #[global_allocator]
//! static ALLOC: rsalloc::RsAlloc = rsalloc::RsAlloc;
//! ```
//!
//! The program's `#[global_allocator]` selects when to return freed memory
//! to the OS. On Unix and Windows, [`RsAlloc`] defaults to `balanced`,
//! which can return memory between collections after a short delay.
//! [`RsAlloc::throughput`] uses upstream mimalloc's defaults, with a longer
//! delay and checks at collection. `RSALLOC_PROFILE` overrides the
//! program's choice.
//!
//! [`Heap`] is a first-class heap. With the `allocator-api` feature (Rust
//! 1.100 and later) both it and [`RsAlloc`] implement
//! [`core::alloc::Allocator`], so `Vec::new_in(&heap)` and
//! `Box::new_in(x, RsAlloc)` work; the `allocator` module's docs go through
//! the trait's contract clause by clause. This crate stays a thin veneer over
//! the same internals as the C ABI — no separate code path, so corpus numbers
//! speak for Rust users too.

#![cfg_attr(not(test), no_std)]
#![deny(missing_docs)]

use core::alloc::{GlobalAlloc, Layout};
use core::sync::atomic::{AtomicBool, Ordering};

use rsalloc_core::api::LiveBlock;

pub use rsalloc_core::{MI_COMPAT_VERSION, VERSION, version};

// The one module above the crate's `rust-version`, which is why it is a
// feature. Telling clippy its real floor keeps `incompatible_msrv` checking
// the rest of the crate against 1.88, and this module against 1.100.
#[cfg(feature = "allocator-api")]
#[clippy::msrv = "1.100"]
mod allocator;

/// The global allocator handle (zero-sized).
///
/// It holds no state: every `RsAlloc` is the same allocator, so copying
/// one, or making another, gives a handle that frees what any other
/// allocated.
///
/// The default profile is `balanced`. A [`Throughput`] global allocator
/// selects `throughput`. `RSALLOC_PROFILE` overrides either choice.
///
/// On Unix and Windows, the default delay before returning freed memory
/// to the OS is 100 ms (400 ms for the larger ranges the allocator
/// reserves). Reusing memory during that time can avoid a system call.
///
/// To reduce resident memory in multithreaded programs, `balanced` can
/// skip the delay when a thread gets its first page of a given size,
/// releases its last page of that size or exits with unused pages.
/// Freed memory can stay resident while the program makes no allocator
/// calls. Use [`collect`] before going idle.
#[derive(Clone, Copy, Debug, Default)]
pub struct RsAlloc;

impl RsAlloc {
    /// The handle of the `balanced` profile: `RsAlloc` itself.
    pub const fn balanced() -> RsAlloc {
        RsAlloc
    }

    /// The handle of the `throughput` profile, for the program's
    /// `#[global_allocator]`:
    ///
    /// ```ignore
    /// #[global_allocator]
    /// static ALLOC: rsalloc::Throughput = rsalloc::RsAlloc::throughput();
    /// ```
    pub const fn throughput() -> Throughput {
        Throughput
    }
}

/// Zero-sized global allocator handle for `throughput`, upstream mimalloc
/// v3.7.2's defaults.
///
/// On Unix and Windows, the default delay before returning freed memory
/// to the OS is 1000 ms (4000 ms for the larger ranges the allocator
/// reserves). The allocator checks for memory due for release only at
/// collection. Reusing memory before then can avoid a system call, but
/// multithreaded programs may retain more memory. When allocations stop,
/// freed memory may stay resident until you call [`collect`].
///
/// The first allocation through this handle requests `throughput` for the
/// process. As `#[global_allocator]`, it does so on the first global
/// allocation. `RSALLOC_PROFILE` overrides that choice.
/// `RSALLOC_PURGE_DELAY` or [`set_purge_delay`] overrides either profile's
/// delay. [`RsAlloc`] shares this allocator, can free its blocks and
/// supports collections through the `allocator-api` feature.
#[derive(Clone, Copy, Debug, Default)]
pub struct Throughput;

/// Whether a [`Throughput`] handle has selected its profile.
///
/// `Relaxed`: the flag only spares a second call of an idempotent store. A
/// thread that reads it late selects the same profile again.
static THROUGHPUT_SELECTED: AtomicBool = AtomicBool::new(false);

/// Select `throughput` before the handle's first allocation can read options.
#[inline(always)]
fn select_throughput() {
    if !THROUGHPUT_SELECTED.load(Ordering::Relaxed) {
        select_throughput_slow();
    }
}

#[cold]
#[inline(never)]
fn select_throughput_slow() {
    rsalloc_core::api::set_profile(rsalloc_core::api::Profile::Throughput);
    THROUGHPUT_SELECTED.store(true, Ordering::Relaxed);
}

/// One machine word: every block the allocator hands out is aligned this far.
const WORD: usize = core::mem::size_of::<usize>();

/// The alignment the size classes already give every block of MORE than one
/// word: `page_queue::bin` rounds word counts up to even ones (upstream's
/// `MI_ALIGN2W`), and every page area starts on a slice boundary, so a block
/// of two words or more sits on a two-word boundary — 16 bytes on a 64-bit
/// target, `MAX_ALIGN_SIZE`. Only the one-word class is not, which is why a
/// request aligned between one and two words is raised to two words.
///
/// This is the alignment hashbrown asks for on every table (its SSE2 control
/// group is 16 bytes); without the raise, a Rust `HashMap` would go through
/// the aligned path on every allocation and through allocate-copy-free on
/// every realloc.
const NATURAL_ALIGN: usize = 2 * WORD;

/// Try to return unused memory to the OS (`mi_collect`).
///
/// Both modes free unused pages in the calling thread's default heap,
/// even those it just set aside for reuse. Other threads keep their pages.
///
/// With a positive purge delay, either mode can also return memory freed
/// by any thread to the OS. The allocator may return several pages
/// together as soon as the first is due for release.
///
/// - `collect(false)` limits how many groups of pages it returns, so
///   some pages already due for release may wait for a later call.
/// - `collect(true)` tries to return all pages waiting for release, even
///   before the delay expires.
///
/// Both skip pages the program has since reused. If another thread is
/// already returning memory to the OS, this call may skip that step.
///
/// Both profiles collect periodically as threads allocate. Between
/// collections, `balanced` also checks for memory due for release when
/// freeing pages and periodically during allocation. [`Throughput`] checks
/// only at collection. Neither runs a background thread. A server can
/// call `collect(false)` on a timer or `collect(true)` before going idle.
pub fn collect(force: bool) {
    rsalloc_core::api::collect(force);
}

/// Set how long the allocator waits before returning freed memory to the
/// OS (`purge_delay`, in milliseconds). This affects the whole process.
///
/// On Unix and Windows, the usual defaults are 100 ms in `balanced` and
/// 1000 ms in [`Throughput`]. By default, the larger ranges the allocator
/// reserves wait four times as long. With `std`, you can also set
/// `RSALLOC_PURGE_DELAY` in the environment. On bare metal with a fixed
/// memory pool, this call has no effect. See the [options table] for
/// platform defaults and settings.
///
/// - A positive delay allows time for reuse. The allocator may return
///   large blocks sooner, and `balanced` can skip the delay for some pages.
/// - Zero requests a purge as soon as a page is released. This can reduce
///   resident memory but cost extra system calls and page faults on reuse.
/// - A negative value disables purging, except that `i64::MIN` restores
///   the profile default. Memory obtained directly from the OS still goes
///   back when freed.
///
/// Set the delay before freeing memory. Changing it to zero or below
/// does not flush pending purges. Even `collect(true)` skips them unless
/// the delay is positive. At zero, `balanced` can still purge memory
/// waiting for release just before reusing it.
///
/// [options table]:
///   https://docs.rs/crate/rsalloc-core/latest/source/src/options.rs
pub fn set_purge_delay(millis: i64) {
    rsalloc_core::api::set_purge_delay(millis);
}

/// A first-class heap: `Drop` runs `mi_heap_delete` semantics
/// (blocks migrate to the main heap and stay valid) unless built
/// with [`Heap::new_destroyable`], where `Drop` releases every block at once.
/// The destroyable form inherits C's contract for the raw methods below:
/// callers must not touch its blocks after drop. With the `allocator-api`
/// feature that is unrepresentable in safe code: a collection made with
/// `Vec::new_in(&heap)` borrows the heap and cannot outlive it.
///
/// A `Heap` is bound to the thread that made it (neither `Send` nor
/// `Sync`): it holds that thread's theap of its heap, so a call pays no
/// lookup of the thread's theaps. On musl, a `Heap` in a `thread_local!`
/// can outlive allocator teardown. Teardown abandons the heap's live
/// blocks, which remain valid, and keeps the handle's theap: the handle
/// allocates again and releases the theap on drop.
pub struct Heap {
    h: rsalloc_core::api::HeapHandle,
}

impl Heap {
    /// New heap; dropped ⇒ blocks migrate to the main heap.
    ///
    /// # Panics
    /// When the OS refuses the heap's backing mapping (memory exhaustion) —
    /// a defined panic, matching std's convention for infallible
    /// constructors, rather than a null pointer carried into later use.
    pub fn new() -> Heap {
        Self::make(false)
    }

    /// New heap; dropped ⇒ every allocation is released wholesale
    /// (arena-style teardown).
    ///
    /// # Panics
    /// As [`Heap::new`], on memory exhaustion.
    pub fn new_destroyable() -> Heap {
        Self::make(true)
    }

    fn make(destroy_on_drop: bool) -> Heap {
        let h = rsalloc_core::api::HeapHandle::new(destroy_on_drop);
        Heap {
            h: h.expect("rsalloc: heap creation failed (OOM)"),
        }
    }

    /// Allocate `layout`, borrowing the heap (so the block cannot outlive it).
    ///
    /// `#[inline]`, like the `GlobalAlloc` methods below and for their reason:
    /// the fast path is a pop from the heap's direct table, and it belongs in
    /// the caller. Out of line through `heap_malloc` it costs 28 instructions
    /// and a call on every allocation, against the global handle's inline
    /// pop: a `Vec` in a heap measured 6.6 % behind one on the global
    /// allocator.
    #[inline]
    pub fn alloc(&self, layout: core::alloc::Layout) -> Option<core::ptr::NonNull<u8>> {
        // The three tiers are `GlobalAlloc::alloc`'s. They are stated in
        // words, not as `<= 8`: on a 32-bit target a one-word block is four
        // bytes and only four-aligned, so `<= 8` would hand an eight-aligned
        // layout of four bytes or fewer a block that can sit on an odd
        // word. Up to `NATURAL_ALIGN` the size classes carry the alignment
        // once the request is two words long.
        let p = if layout.align() <= WORD {
            self.h.malloc(layout.size())
        } else if layout.align() <= NATURAL_ALIGN {
            self.h.malloc(layout.size().max(NATURAL_ALIGN))
        } else {
            self.h.malloc_aligned(layout.size(), layout.align())
        };
        core::ptr::NonNull::new(p)
    }

    /// Zeroed variant of [`alloc`](Self::alloc).
    #[inline]
    pub fn alloc_zeroed(&self, layout: core::alloc::Layout) -> Option<core::ptr::NonNull<u8>> {
        let p = if layout.align() <= WORD {
            self.h.zalloc(layout.size())
        } else if layout.align() <= NATURAL_ALIGN {
            self.h.zalloc(layout.size().max(NATURAL_ALIGN))
        } else {
            self.h.zalloc_aligned(layout.size(), layout.align())
        };
        core::ptr::NonNull::new(p)
    }

    /// Free a block previously allocated from this heap.
    ///
    /// # Safety
    /// `p` came from this heap's alloc methods and is freed exactly once.
    #[inline]
    pub unsafe fn dealloc(&self, p: core::ptr::NonNull<u8>) {
        // SAFETY: forwarded contract; a block is freed by its page's owner,
        // whichever heap of this thread it came from.
        unsafe { rsalloc_core::api::free(p.as_ptr()) }
    }

    /// Whether `p` points into memory this heap owns.
    ///
    /// Walks the pages this handle's theap holds and tests whether the
    /// address lies in the blocks of one. Any address may be queried,
    /// including an interior or stale address. The result does not
    /// establish that a block is live, and pages a thread teardown
    /// abandoned are not looked at.
    pub fn contains(&self, p: core::ptr::NonNull<u8>) -> bool {
        self.h.contains(p.as_ptr())
    }

    /// Drain cross-thread frees and retire empty pages.
    pub fn collect(&self) {
        self.h.collect(true);
    }
}

impl Default for Heap {
    fn default() -> Self {
        Self::new()
    }
}

/// `GlobalAlloc::alloc` and `alloc_zeroed`: the size classes carry an
/// alignment up to [`NATURAL_ALIGN`] once a request above one word is two
/// words long (see there); above it only the aligned path can make the block.
#[inline(always)]
fn alloc_tiered(layout: Layout, zero: bool) -> *mut u8 {
    let (size, align) = (layout.size(), layout.align());
    match (align <= WORD, align <= NATURAL_ALIGN, zero) {
        (true, _, false) => rsalloc_core::api::malloc(size),
        (true, _, true) => rsalloc_core::api::zalloc(size),
        (false, true, false) => rsalloc_core::api::malloc(size.max(NATURAL_ALIGN)),
        (false, true, true) => rsalloc_core::api::zalloc(size.max(NATURAL_ALIGN)),
        (false, false, false) => rsalloc_core::api::malloc_aligned(size, align),
        (false, false, true) => rsalloc_core::api::zalloc_aligned(size, align),
    }
}

/// `GlobalAlloc::realloc` of a block made at `align`, which it keeps. The
/// block is taken in each arm, after the alignment test, as the raw entry
/// takes it: taken first, its page lookup precedes the test.
#[inline(always)]
fn realloc_tiered(b: impl FnOnce() -> Option<LiveBlock>, align: usize, new_size: usize) -> *mut u8 {
    if align <= WORD {
        rsalloc_core::api::realloc_live(b(), new_size)
    } else if align <= NATURAL_ALIGN {
        // Up to `NATURAL_ALIGN` the size classes carry the alignment: a
        // block that stays keeps its address, and a move lands in a class of
        // at least two words.
        rsalloc_core::api::realloc_live(b(), new_size.max(NATURAL_ALIGN))
    } else {
        rsalloc_core::api::realloc_aligned(b(), new_size, align)
    }
}

// SAFETY: GlobalAlloc contract — Layout-described allocation/free delegated to
// the rsalloc core, which returns blocks satisfying the layout's size and
// alignment (natural bins up to `NATURAL_ALIGN`; the aligned path above it)
// and accepts any such block back in `free` regardless of which thread frees
// it (per-thread theaps, no lock — `free` routes by the page's owner and
// hands cross-thread blocks to the loom-modeled remote protocol).
unsafe impl GlobalAlloc for RsAlloc {
    #[inline]
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        alloc_tiered(layout, false)
    }

    #[inline]
    unsafe fn dealloc(&self, ptr: *mut u8, _layout: Layout) {
        // SAFETY: GlobalAlloc contract — ptr came from `alloc` and is freed
        // once.
        unsafe { rsalloc_core::api::free(ptr) }
    }

    #[inline]
    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        alloc_tiered(layout, true)
    }

    #[inline]
    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        // SAFETY: GlobalAlloc contract — `ptr` is a live block made with
        // `layout`, handed over: invalidated on a move, left alone on failure.
        realloc_tiered(
            || unsafe { LiveBlock::from_raw(ptr) },
            layout.align(),
            new_size,
        )
    }
}

// SAFETY: `Throughput` shares `RsAlloc`'s allocation and release paths.
// Selecting the profile first changes purge timing and preserves the
// size, alignment and lifetime guarantees for live blocks.
unsafe impl GlobalAlloc for Throughput {
    #[inline]
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        select_throughput();
        alloc_tiered(layout, false)
    }

    #[inline]
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        // SAFETY: the caller's contract, forwarded.
        unsafe { RsAlloc.dealloc(ptr, layout) }
    }

    #[inline]
    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        select_throughput();
        alloc_tiered(layout, true)
    }

    #[inline]
    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        // SAFETY: the caller's contract, forwarded.
        unsafe { RsAlloc.realloc(ptr, layout, new_size) }
    }
}
