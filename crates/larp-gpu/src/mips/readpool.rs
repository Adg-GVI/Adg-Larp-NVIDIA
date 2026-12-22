//! The bytes of a transient buffer ([`super::Buffer`]): the destination of one read of a mip handle.
//!
//! CGBJ C3BV (`sixty::CUT_SCRATCH`): with the cut they come from blocks earlier reads gave back, by size class, and are
//! not zeroed again. Streaming reads 70-85 MB a second into them, every page of it new, cleared, written once and given
//! back to Windows. What a block held before is never seen: a buffer is read only once each of its bytes has landed
//! without a failed request, and the storage side clears what a request leaves of its own (`larp_hle` dstorage,
//! `into_destination`).
//!
//! After vodka's `crates/larp-gpu/src/mips.rs` (`Memory::for_read`), GPL-3.0-or-later. See docs/topics/bv-ports.md
//! "Background processor work".

use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, Mutex};

/// The smallest class: 4 KiB; each next is twice as large.
const LEAST_SHIFT: u32 = 12;
/// The classes: 4 KiB to 32 MiB. A larger buffer has its own memory.
const CLASSES: usize = 14;
/// The most bytes kept for later buffers.
const KEPT: usize = 64 << 20;

/// A transient buffer's bytes, let go with the last reference to them: the
/// map's, and one per storage request that names memory in them, from the
/// request's enqueue to its end ([`super::Hold`]).
pub(super) struct Memory {
    pub(super) at: *mut u8,
    pub(super) len: usize,
    /// The bytes allocated at `at`, and whether they go to the pool.
    whole: usize,
    pooled: bool,
}

// SAFETY: plain heap memory, written by the storage workers through their
// requests' destinations (each request its own bytes) and read by the
// detiling once every byte has landed.
unsafe impl Send for Memory {}
// SAFETY: as above.
unsafe impl Sync for Memory {}

/// Blocks given back, by class; their addresses, and all their bytes.
struct Pool {
    free: [Vec<usize>; CLASSES],
    bytes: usize,
}

static POOL: Mutex<Pool> = Mutex::new(Pool { free: [const { Vec::new() }; CLASSES], bytes: 0 });

/// Buffers since the line before: all; from the pool; made to go there; of their own; the bytes not cleared. Then the
/// bytes the pool holds now.
static COUNTS: [AtomicU64; 6] = [const { AtomicU64::new(0) }; 6];

/// [`COUNTS`]; the next begin.
pub fn read_buffers() -> [u64; 6] {
    std::array::from_fn(|i| if i < 5 { COUNTS[i].swap(0, Relaxed) } else { COUNTS[i].load(Relaxed) })
}

/// The class of `len` bytes and its blocks' size; none past the largest.
fn class_of(len: usize) -> Option<(usize, usize)> {
    let whole = len.checked_next_power_of_two()?.max(1 << LEAST_SHIFT);
    let class = (whole.trailing_zeros() - LEAST_SHIFT) as usize;
    (class < CLASSES).then_some((class, whole))
}

fn zeroed(len: usize) -> *mut u8 {
    Box::into_raw(vec![0u8; len].into_boxed_slice()).cast::<u8>()
}

/// # Safety
/// `at` is [`zeroed`]'s, of `len` bytes, and nothing refers to it.
unsafe fn free(at: *mut u8, len: usize) {
    // SAFETY: the caller's.
    drop(unsafe { Box::from_raw(std::ptr::slice_from_raw_parts_mut(at, len)) });
}

impl Memory {
    /// `len` bytes (not 0) for a read: with `keep` (the cut) zeros or an
    /// earlier read's, else zeros. Not under the module's lock.
    pub(super) fn for_read(len: usize, keep: bool) -> Arc<Memory> {
        COUNTS[0].fetch_add(1, Relaxed);
        if !keep && COUNTS[5].load(Relaxed) != 0 {
            empty();
        }
        let Some((class, whole)) = class_of(len).filter(|_| keep) else {
            COUNTS[3].fetch_add(1, Relaxed);
            return Arc::new(Memory { at: zeroed(len), len, whole: len, pooled: false });
        };
        let kept = {
            let mut pool = POOL.lock().unwrap_or_else(|e| e.into_inner());
            let kept = pool.free[class].pop();
            if kept.is_some() {
                pool.bytes -= whole;
                COUNTS[5].store(pool.bytes as u64, Relaxed);
            }
            kept
        };
        let at = match kept {
            Some(at) => {
                COUNTS[1].fetch_add(1, Relaxed);
                COUNTS[4].fetch_add(len as u64, Relaxed);
                at as *mut u8
            }
            None => {
                COUNTS[2].fetch_add(1, Relaxed);
                zeroed(whole)
            }
        };
        Arc::new(Memory { at, len, whole, pooled: true })
    }

    /// The bytes, to read.
    ///
    /// # Safety
    /// Every byte has landed: no request writes them but one that brings
    /// bytes already landed again (said, [`super::OUTSIDE`]).
    pub(super) unsafe fn bytes(&self) -> &[u8] {
        // SAFETY: `zeroed`'s allocation of at least `len` bytes, live while `self` is; the caller's.
        unsafe { std::slice::from_raw_parts(self.at, self.len) }
    }
}

impl Drop for Memory {
    fn drop(&mut self) {
        if self.pooled && let Some((class, whole)) = class_of(self.len) {
            let mut pool = POOL.lock().unwrap_or_else(|e| e.into_inner());
            if pool.bytes + whole <= KEPT {
                pool.free[class].push(self.at as usize);
                pool.bytes += whole;
                COUNTS[5].store(pool.bytes as u64, Relaxed);
                return;
            }
        }
        // SAFETY: this was the last reference, and the pool did not take it.
        unsafe { free(self.at, self.whole) };
    }
}

/// Gives Windows back what the pool holds (the cut is off).
fn empty() {
    let mut pool = POOL.lock().unwrap_or_else(|e| e.into_inner());
    for class in 0..CLASSES {
        for at in std::mem::take(&mut pool.free[class]) {
            // SAFETY: a block of the pool's, of its class's size.
            unsafe { free(at as *mut u8, 1 << (class as u32 + LEAST_SHIFT)) };
        }
    }
    pool.bytes = 0;
    COUNTS[5].store(0, Relaxed);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classes_hold_their_lengths() {
        assert_eq!(class_of(1), Some((0, 4096)));
        assert_eq!(class_of(4096), Some((0, 4096)));
        assert_eq!(class_of(4097), Some((1, 8192)));
        assert_eq!(class_of(32 << 20), Some((13, 32 << 20)));
        assert_eq!(class_of((32 << 20) + 1), None);
        assert_eq!(class_of(usize::MAX), None);
    }

    /// A block given back serves a later read of its class, and only one at a
    /// time; without the cut a buffer is zeros and the pool goes. (One test:
    /// the pool is the process's.)
    #[test]
    fn a_block_given_back_is_read_into_again() {
        let fill = |m: &Memory, by: u8| {
            // SAFETY: `len` bytes of this test's own.
            unsafe { std::ptr::write_bytes(m.at, by, m.len) }
        };
        let odd = 21 << 20; // (A class no other test reads into.)
        let first = Memory::for_read(odd, true);
        fill(&first, 0xEE);
        let at = first.at;
        let held = first.clone();
        drop(first);
        // Still named by a request: not given to another.
        let second = Memory::for_read(odd, true);
        assert_ne!(second.at, at);
        drop(held);
        let third = Memory::for_read(odd - 5, true);
        assert_eq!((third.at, third.len), (at, odd - 5));
        drop(third);
        // Two of 32 MiB fill the pool: the next goes.
        drop(second);
        let more = Memory::for_read(odd + 1, true);
        drop(more);
        assert!(POOL.lock().unwrap().bytes <= KEPT);
        let plain = Memory::for_read(odd, false);
        // SAFETY: this test's own.
        assert!(unsafe { plain.bytes() }.iter().all(|&b| b == 0));
        assert!(POOL.lock().unwrap().free[13].is_empty());
        drop(plain);
        assert!(POOL.lock().unwrap().free[13].is_empty());
    }
}
