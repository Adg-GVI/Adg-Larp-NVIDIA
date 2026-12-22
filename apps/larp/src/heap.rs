//! CGBJ C3LMB: mimalloc for our side's allocations, in place of the process heap, whose one lock every thread
//! shares (from larp-more-better v0.8.1). `LARP_HEAP=system` keeps the process heap, for a comparison; read once,
//! at the first allocation, so memory always goes back to the heap it came from. docs/topics/lmb-ports.md.

use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicU8, Ordering::Relaxed};

use mimalloc::MiMalloc;

pub struct Heap;

const UNREAD: u8 = 0;
const MIMALLOC: u8 = 1;
const SYSTEM: u8 = 2;
static CHOSEN: AtomicU8 = AtomicU8::new(UNREAD);

#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetEnvironmentVariableW(name: *const u16, buffer: *mut u16, size: u32) -> u32;
}

/// Reads the switch without allocating (`std::env` does).
#[cold]
fn choose() -> u8 {
    const NAME: [u16; 10] = [76, 65, 82, 80, 95, 72, 69, 65, 80, 0]; // LARP_HEAP
    const WORD: [u16; 6] = [115, 121, 115, 116, 101, 109]; // system
    let mut said = [0u16; 8];
    // SAFETY: a name ending in 0 and a buffer of the length given.
    let n = unsafe { GetEnvironmentVariableW(NAME.as_ptr(), said.as_mut_ptr(), said.len() as u32) } as usize;
    let to = if n == WORD.len() && said[..n] == WORD { SYSTEM } else { MIMALLOC };
    // (Two threads at once read the same value; the first to store it decides.)
    CHOSEN.compare_exchange(UNREAD, to, Relaxed, Relaxed).map_or_else(|before| before, |_| to)
}

#[inline(always)]
fn system() -> bool {
    match CHOSEN.load(Relaxed) {
        MIMALLOC => false,
        SYSTEM => true,
        _ => choose() == SYSTEM,
    }
}

unsafe extern "C" {
    fn mi_option_set(option: i32, value: std::ffi::c_long);
    fn mi_option_get(option: i32) -> std::ffi::c_long;
}
/// `mi_option_purge_delay` (the sixteenth of mimalloc.h, versions 2 and 3).
const PURGE_DELAY: i32 = 15;

/// Memory our side frees stays ours: mimalloc gives a free block's pages back to Windows after a second and takes
/// them again, each page then a fault and 4 KB of zeros. The storage lanes' buffers did that all the time: 110,000
/// page faults a second and 0.93 of a processor in the lanes, 51,000 and 0.5 without it (runs c3lmb6, c3lmb7), for
/// 1.4 GB more held. Only where the PC has 47 GB or more; `LARP_HEAP_KEEP=0` leaves it out, `1` does it anywhere.
/// Whether it is done.
pub fn keep(ram: u64) -> bool {
    let wanted = match std::env::var("LARP_HEAP_KEEP").ok().as_deref().map(str::trim) {
        Some("0") => false,
        Some("1") => true,
        _ => ram >= 47 << 30,
    };
    if !wanted || system() {
        return false;
    }
    // SAFETY: mimalloc's own setter, for any thread at any time.
    unsafe {
        mi_option_set(PURGE_DELAY, -1);
        mi_option_get(PURGE_DELAY) == -1
    }
}

/// Said at the start, for a run's log.
pub fn name() -> &'static str {
    if system() { "the process heap (LARP_HEAP=system)" } else { "mimalloc" }
}

// SAFETY: each call goes whole to one of two allocators, the same one for the life of the process.
unsafe impl GlobalAlloc for Heap {
    #[inline]
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        unsafe { if system() { System.alloc(layout) } else { MiMalloc.alloc(layout) } }
    }
    #[inline]
    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        unsafe { if system() { System.alloc_zeroed(layout) } else { MiMalloc.alloc_zeroed(layout) } }
    }
    #[inline]
    unsafe fn dealloc(&self, at: *mut u8, layout: Layout) {
        unsafe { if system() { System.dealloc(at, layout) } else { MiMalloc.dealloc(at, layout) } }
    }
    #[inline]
    unsafe fn realloc(&self, at: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        unsafe { if system() { System.realloc(at, layout, size) } else { MiMalloc.realloc(at, layout, size) } }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn freed_pages_are_kept_on_a_pc_with_room() {
        if std::env::var_os("LARP_HEAP_KEEP").is_some() || super::system() {
            return;
        }
        assert!(!super::keep(16 << 30));
        // (true: the option read back is the one set, so its number is right.)
        assert!(super::keep(96 << 30));
    }
}
