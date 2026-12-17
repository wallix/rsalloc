//! Fuzz lock-free cross-thread frees under libFuzzer and ASan.
//! The main thread allocates each block. The input selects which thread
//! checks its fill byte and frees it, exposing silent handoff corruption.
//! Remote frees queue blocks on each page's `xthread_free` list for
//! later collection by the owner.
//!
//! ASan retains state for every thread, so the pool lives for the
//! process lifetime (#14). Workers only free blocks and have no theap
//! to abandon on exit.
#![no_main]

use std::sync::OnceLock;
use std::sync::mpsc;

use libfuzzer_sys::fuzz_target;
use rsalloc_core::tooling::alloc;
use rsalloc_core::tooling::free;

const MAX_BLOCKS: usize = 96;
const MAX_THREADS: usize = 4;

struct Handoff(Vec<(usize, usize, u8)>); // addr, usable, fill — Send by construction
// SAFETY: the addresses are live blocks handed off with unique ownership —
// exactly the cross-thread free contract the allocator documents; nothing
// else retains or touches them after the send.
unsafe impl Send for Handoff {}

/// A batch and the channel the worker signals after freeing it.
type Job = (Handoff, mpsc::SyncSender<()>);

/// Check each block's fill at its start, middle and end, then free it.
fn verify_free(batch: Vec<(usize, usize, u8)>, what: &str) {
    for (addr, usable, fill) in batch {
        let p = core::ptr::with_exposed_provenance_mut::<u8>(addr);
        // SAFETY: the batch uniquely owns this live block. The producer
        // filled all `usable` bytes. The checks precede the sole free.
        unsafe {
            for off in [0, usable / 2, usable - 1] {
                assert_eq!(*p.add(off), fill, "{what} corruption");
            }
            free::free(p);
        }
    }
}

/// Senders for the `MAX_THREADS - 1` workers spawned on the first iteration.
fn workers() -> &'static [mpsc::Sender<Job>] {
    static WORKERS: OnceLock<Vec<mpsc::Sender<Job>>> = OnceLock::new();
    WORKERS.get_or_init(|| {
        (1..MAX_THREADS)
            .map(|_| {
                let (tx, rx) = mpsc::channel::<Job>();
                std::thread::spawn(move || {
                    for (h, done) in rx {
                        verify_free(h.0, "cross-thread");
                        done.send(()).expect("producer gone");
                    }
                });
                tx
            })
            .collect()
    })
}

fuzz_target!(|data: &[u8]| {
    let mut it = data.iter().copied();
    let nthreads = 1 + (it.next().unwrap_or(0) as usize % MAX_THREADS);
    let mut batches: Vec<Vec<(usize, usize, u8)>> = (0..nthreads).map(|_| Vec::new()).collect();
    let mut fill: u8 = 0x11;

    // Producer (main thread): allocate and route each block to a fuzzer-chosen
    // freeing thread; some stay local (index 0 frees on this thread).
    while let Some(op) = it.next() {
        let size = 1 + (((op as usize) << 6) | (it.next().unwrap_or(0) as usize % 64)) % 8192;
        if batches.iter().map(Vec::len).sum::<usize>() >= MAX_BLOCKS {
            break;
        }
        let p = alloc::malloc(size);
        if p.is_null() {
            continue;
        }
        // SAFETY: live block, filled across its usable extent.
        let usable = unsafe { free::usable_size(p) };
        fill = fill.wrapping_add(3);
        unsafe { core::ptr::write_bytes(p, fill, usable) };
        let dest = it.next().unwrap_or(0) as usize % nthreads;
        // expose_provenance (not bare addr): the freeing thread reconstructs
        // the pointer with with_exposed_provenance_mut.
        batches[dest].push((p.expose_provenance(), usable, fill));
    }

    let local = batches.remove(0);
    let (done_tx, done_rx) = mpsc::sync_channel(MAX_THREADS);
    for (w, batch) in workers().iter().zip(batches) {
        w.send((Handoff(batch), done_tx.clone()))
            .expect("worker gone");
    }
    drop(done_tx);

    // Interleave local frees with the remote ones.
    verify_free(local, "local");
    // The loop ends after each assigned worker replies and drops its sender.
    // The libfuzzer-sys panic hook aborts the process if a worker panics.
    for () in done_rx {}
});
