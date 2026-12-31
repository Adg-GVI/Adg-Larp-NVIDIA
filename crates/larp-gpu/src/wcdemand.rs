//! The title's write-combined heap, committed as it is used.
//!
//! The title commits the whole heap at start (`xmem_init_memtype_heaps`,
//! the console's size for it) and its allocator hands out ranges of it;
//! an allocation that finds no room stops the title at a break. The
//! allocator keeps its books beside the heap, not in it, and takes and
//! frees through two entries of its class (`xmem_extheap_alloc_vfn`,
//! `xmem_extheap_free_vfn`).
//! Nothing of the title's needs a byte of the heap
//! outside a live allocation, and none can rely on an allocation's memory
//! being cleared: the console does not clear it. `XMemVirtualAlloc` hands
//! out pages of 2 MiB uninitialised (the GDK's "memory manager technical
//! details"), the title commits the heap with one such call at start
//! (title+0x1E1D4D6), and its two entries (title+0x221A620, +0x53EA000)
//! and the range list under them (+0x10CA6D0, +0x53EA050, which call
//! nothing) write the allocator's own table only, so a range handed out
//! again holds what its last allocation left.
//!
//! So the heap is only reserved here ([`on_demand`], asked by
//! `XMemVirtualAlloc`), at a size no quality option reaches, and the two
//! entries are detoured: an allocation's pages are committed when the
//! allocator hands it out ([`allocated`]), and when it is freed the pages
//! no neighbour shares are given back ([`freeing`]). The process then
//! holds what the title has allocated, not the console's worst case.
//!
//! The pages are given back before the allocator hears of the free: until
//! then no other allocation can be handed their range, and one handed a
//! neighbouring range meanwhile commits its own pages again before its
//! caller has the address.
//!
//! On the console a freed range stays readable. A read or write of the
//! heap outside a live allocation (the title's after a free, or one of
//! ours of a buffer just released) faults here; the handler commits the
//! page and has the instruction run again, and the count is in the memory
//! line ([`figures`]).

use std::collections::BTreeMap;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering::Relaxed};

use windows_sys::Win32::System::Memory::{MEM_COMMIT, MEM_DECOMMIT, VirtualAlloc, VirtualFree};

/// The host's page.
const PAGE: usize = 4096;

/// The title's allocator object for the heap, 0 until [`arm`].
static ALLOCATOR: AtomicUsize = AtomicUsize::new(0);
/// The heap's reservation and the protection its pages are committed with,
/// zeros until [`reserved`].
static RANGE: [AtomicUsize; 2] = [const { AtomicUsize::new(0) }; 2];
static PROTECT: AtomicUsize = AtomicUsize::new(0);
/// Live allocations by address: their lengths.
static LIVE: Mutex<BTreeMap<usize, usize>> = Mutex::new(BTreeMap::new());
/// Bytes committed now and at most, pages committed by the handler, and
/// commits the host refused; then, since [`figures`] last took them, the
/// commits of [`allocated`], nanoseconds in them, the decommits of
/// [`freeing`] and nanoseconds in them (each under the live allocations'
/// lock, in every build).
static COUNTS: [AtomicU64; 8] = [const { AtomicU64::new(0) }; 8];
const COMMITS: usize = 4;
const COMMIT_NS: usize = 5;
const DECOMMITS: usize = 6;
const DECOMMIT_NS: usize = 7;
/// Frames presented when [`figures`] last took the per-frame counts.
static FIGURES_FRAME: AtomicU64 = AtomicU64::new(0);

/// The detours on the allocator's entries are in place for the allocator
/// object at `allocator`: from now on the heap's reservation is not
/// committed. Call before the title runs.
pub fn arm(allocator: usize) {
    ALLOCATOR.store(allocator, Relaxed);
}

/// Whether a reservation with these arguments of `XMemVirtualAlloc` is the
/// heap's and is to be made without its commit.
pub fn on_demand(kind: u32, flags: u64, protect: u32) -> bool {
    ALLOCATOR.load(Relaxed) != 0 && crate::regions::is_wc_heap(kind, flags, protect)
}

/// The heap was reserved at `[base, base + len)`, its pages to be
/// committed with the host protection `protect`.
pub fn reserved(base: usize, len: usize, protect: u32) {
    PROTECT.store(protect as usize, Relaxed);
    RANGE[1].store(base + len, Relaxed);
    RANGE[0].store(base, Relaxed);
    install();
}

fn in_range(at: usize) -> bool {
    let base = RANGE[0].load(Relaxed);
    base != 0 && base <= at && at < RANGE[1].load(Relaxed)
}

fn live() -> std::sync::MutexGuard<'static, BTreeMap<usize, usize>> {
    LIVE.lock().unwrap_or_else(|e| e.into_inner())
}

/// C3HUNT: the requested length at an exact live allocation base.
pub fn live_length(at: usize) -> Option<usize> {
    live().get(&at).copied()
}

/// C3HUNT: a point-in-time account of requested bytes. The title's charge can include padding.
/// Snapshot only the sums and large-size counts under LIVE, never reset the memory log's counters.
#[cfg(feature = "monitors")]
pub fn live_heap() -> Result<String, String> {
    use std::fmt::Write as _;
    let (base, end) = heap();
    if base == 0 || end <= base {
        return Err("WC heap reservation not available".into());
    }
    let entries = live();
    let before = crate::hostmem::title_wc_heap_use().ok_or("WC allocator not available")?;
    let present = crate::queue::presented();
    let (totals, large) = sizes(base, end, &entries).ok_or("WC live ranges overlap or leave the reservation")?;
    let after = crate::hostmem::title_wc_heap_use();
    let count = entries.len();
    drop(entries);
    let [used, capacity, largest] = before;
    let stable = u8::from(after == Some(before));
    let [allocated, free, gap, gap256, small_count, small_bytes] = totals;
    let mut out = format!(
        "{present} {count} {allocated} {free} {gap} {gap256} {small_count} {small_bytes} {used} {capacity} {largest} {} {stable}",
        end - base,
    );
    for (size, n) in large {
        let _ = write!(out, "\n{size} {n}");
    }
    Ok(out)
}

/// The request trace uses 256-byte alignment. Include gaps at both ends of the reservation.
#[cfg(feature = "monitors")]
fn sizes(base: usize, end: usize, entries: &BTreeMap<usize, usize>) -> Option<([usize; 6], BTreeMap<usize, usize>)> {
    let mut large = BTreeMap::new();
    let mut cursor = base;
    let (mut allocated, mut free, mut gap, mut gap256, mut small_count, mut small_bytes) = (0, 0, 0, 0, 0, 0);
    for (&start, &len) in entries.iter().chain(std::iter::once((&end, &0usize))) {
        let hole = start.checked_sub(cursor)?;
        cursor = start.checked_add(len)?;
        if cursor > end || (len == 0 && start != end) {
            return None;
        }
        free += hole;
        gap = gap.max(hole);
        gap256 = gap256.max(start.saturating_sub((start - hole).checked_next_multiple_of(256).unwrap_or(usize::MAX)));
        allocated += len;
        if len >= 250 << 20 {
            *large.entry(len).or_insert(0) += 1;
        } else if len != 0 {
            small_count += 1;
            small_bytes += len;
        }
    }
    Some(([allocated, free, gap, gap256, small_count, small_bytes], large))
}

#[cfg(all(test, feature = "monitors"))]
#[test]
fn wc_live_heap_counts_large_sizes_and_aligned_holes() {
    let n = 250 << 20;
    let end = 4 * n + 2048;
    let entries = BTreeMap::from([(512, 1), (1024, n), (1024 + n, 2 * n), (1024 + 3 * n, n)]);
    let (totals, large) = sizes(256, end, &entries).unwrap();
    assert_eq!(totals, [4 * n + 1, 1791, 1024, 1024, 1, 1]);
    assert_eq!(large, BTreeMap::from([(n, 2), (2 * n, 1)]));
    assert_eq!(sizes(256, 1024, &BTreeMap::from([(256, 1)])).unwrap().0, [1, 767, 767, 512, 1, 1]);
    assert_eq!(sizes(256, 1024, &BTreeMap::new()).unwrap().0, [0, 768, 768, 768, 0, 0]);
    assert!(sizes(256, 1024, &BTreeMap::from([(256, 256), (508, 4)])).is_none());
    assert!(sizes(256, 1024, &BTreeMap::from([(1024, 1)])).is_none());
}

/// C3HUNT: the largest gap a request can fit, before the title rounds its blocks.
/// The live map still excludes the request, even on success. The title's count
/// already includes it. A concurrent change can make the observations differ.
#[cfg(feature = "monitors")]
pub fn large_request(allocator: usize, len: usize, align: usize, at: usize, before: Option<[u64; 3]>) {
    if allocator != ALLOCATOR.load(Relaxed) || allocator == 0 {
        return;
    }
    let (base, end) = heap();
    let entries = live();
    let Some([used, total, _]) = before else { return };
    let Some([after, capacity, _]) = crate::hostmem::title_wc_heap_use() else { return };
    let mut cursor = base;
    let (mut allocated, mut free, mut gap) = (0usize, 0usize, 0usize);
    let mut valid = end > base && total == capacity && total == end.saturating_sub(base) as u64;
    for (&start, &size) in entries.iter().chain(std::iter::once((&end, &0usize))) {
        valid &= start >= cursor && start <= end;
        free += start.saturating_sub(cursor);
        let aligned = cursor.checked_next_multiple_of(align.max(1)).unwrap_or(usize::MAX);
        gap = gap.max(start.saturating_sub(aligned));
        allocated += size;
        cursor = start.saturating_add(size);
    }
    drop(entries);
    valid &= allocated + free == total as usize && used <= total && after <= total;
    let delta = after as i64 - used as i64;
    tracing::info!(
        len, align, at, used, after, total, delta, allocated, free, gap, valid,
        "C3HUNT WC request"
    );
}

#[cfg(feature = "monitors")]
pub fn before_large_request() -> Option<[u64; 3]> {
    crate::hostmem::title_wc_heap_use()
}

/// The allocator object `allocator` handed out `[at, at + len)`: its pages
/// are committed before the caller has the address.
pub fn allocated(allocator: usize, at: usize, len: usize) {
    if at == 0 || allocator != ALLOCATOR.load(Relaxed) || !in_range(at) {
        return;
    }
    let len = len.max(1);
    let (from, to) = (at & !(PAGE - 1), (at + len).next_multiple_of(PAGE));
    let mut live = live();
    let keep = crate::wckeep::keeps(heap(), give_back); // C3DROPIT
    live.insert(at, len);
    if keep && crate::wckeep::taken(from, to) {
        let now = COUNTS[0].fetch_add((to - from) as u64, Relaxed) + (to - from) as u64;
        COUNTS[1].fetch_max(now, Relaxed);
        return;
    }
    let started = std::time::Instant::now();
    // SAFETY: pages of the heap's reservation; committing a committed page
    // leaves it as it is.
    let done = unsafe { VirtualAlloc(from as *const _, to - from, MEM_COMMIT, PROTECT.load(Relaxed) as u32) };
    COUNTS[COMMIT_NS].fetch_add(started.elapsed().as_nanos() as u64, Relaxed);
    COUNTS[COMMITS].fetch_add(1, Relaxed);
    if done.is_null() {
        let error = std::io::Error::last_os_error();
        COUNTS[3].fetch_add(1, Relaxed);
        tracing::error!(at = format_args!("{at:#x}"), len, %error, "write-combined heap: an allocation's pages could not be committed");
        return;
    }
    if keep {
        crate::wckeep::committed(from, to);
    }
    let now = COUNTS[0].fetch_add((to - from) as u64, Relaxed) + (to - from) as u64;
    COUNTS[1].fetch_max(now, Relaxed);
}

/// The heap's reservation.
fn heap() -> (usize, usize) {
    (RANGE[0].load(Relaxed), RANGE[1].load(Relaxed))
}

/// Gives the pages `[from, to)` back to the host: whole pages of the heap's reservation that no live
/// allocation reaches, under the live allocations' lock (none is handed them meanwhile).
fn give_back(from: usize, to: usize) {
    let started = std::time::Instant::now();
    // SAFETY: as the caller has it (above).
    unsafe { VirtualFree(from as *mut _, to - from, MEM_DECOMMIT) };
    COUNTS[DECOMMIT_NS].fetch_add(started.elapsed().as_nanos() as u64, Relaxed);
    COUNTS[DECOMMITS].fetch_add(1, Relaxed);
}

/// The allocator object `allocator` is about to free the allocation at
/// `at`: the pages no live neighbour shares are given back.
pub fn freeing(allocator: usize, at: usize) {
    if at == 0 || allocator != ALLOCATOR.load(Relaxed) || !in_range(at) {
        return;
    }
    let mut live = live();
    let keep = crate::wckeep::keeps(heap(), give_back); // C3DROPIT
    let Some(len) = live.remove(&at) else {
        return;
    };
    #[cfg(feature = "monitors")]
    if len >= 250 << 20 {
        tracing::info!(at, len, "C3HUNT WC free");
    }
    let below = live.range(..at).next_back().map_or(0, |(&a, &n)| a + n);
    let above = live.range(at..).next().map_or(usize::MAX, |(&a, _)| a);
    let from = (at & !(PAGE - 1)).max(below.next_multiple_of(PAGE));
    let to = (at + len).next_multiple_of(PAGE).min(above & !(PAGE - 1));
    // What the commit counted and this does not give back stays counted
    // with the neighbours that share it: the figure is pages, not bytes
    // asked for, and a page two allocations share was counted by each.
    COUNTS[0].fetch_sub(((at + len).next_multiple_of(PAGE) - (at & !(PAGE - 1))) as u64, Relaxed);
    if from < to {
        // (The allocator has not freed the range yet, so none is handed it meanwhile.)
        if keep {
            crate::wckeep::freed(&live, from, to, give_back);
        } else {
            give_back(from, to);
        }
    }
}

/// Bytes of the heap committed for live allocations now and at most (a
/// page two allocations share counted for each), pages the handler
/// committed for an access outside a live allocation, and commits the host
/// refused; then per frame since the last call, commits, milliseconds in
/// them, decommits and milliseconds in them. `None` while the heap is the
/// title's own commit.
pub(crate) fn figures() -> Option<([u64; 4], [f64; 4])> {
    if RANGE[0].load(Relaxed) == 0 {
        return None;
    }
    let now = crate::queue::presented();
    let frames = now.saturating_sub(FIGURES_FRAME.swap(now, Relaxed)).max(1) as f64;
    let per_frame = [COMMITS, COMMIT_NS, DECOMMITS, DECOMMIT_NS].map(|i| {
        let n = COUNTS[i].swap(0, Relaxed) as f64 / frames;
        if i == COMMIT_NS || i == DECOMMIT_NS { n / 1e6 } else { n }
    });
    Some((std::array::from_fn(|i| COUNTS[i].load(Relaxed)), per_frame))
}

/// Installs the handler for an access of the heap outside a live
/// allocation, once.
fn install() {
    use windows_sys::Win32::Foundation::{EXCEPTION_ACCESS_VIOLATION, NTSTATUS};
    use windows_sys::Win32::System::Diagnostics::Debug::{
        AddVectoredExceptionHandler, EXCEPTION_CONTINUE_EXECUTION, EXCEPTION_CONTINUE_SEARCH, EXCEPTION_POINTERS,
    };
    unsafe extern "system" fn outside(info: *mut EXCEPTION_POINTERS) -> i32 {
        // SAFETY: the system passes the exception being dispatched.
        let r = unsafe { &*(*info).ExceptionRecord };
        if r.ExceptionCode != EXCEPTION_ACCESS_VIOLATION as NTSTATUS || r.NumberParameters < 2 {
            return EXCEPTION_CONTINUE_SEARCH;
        }
        let (what, at) = (r.ExceptionInformation[0], r.ExceptionInformation[1]);
        if what > 1 || !in_range(at) {
            return EXCEPTION_CONTINUE_SEARCH;
        }
        let page = at & !(PAGE - 1);
        // SAFETY: a page of the heap's reservation. No lock is taken: a
        // free giving the same page back at this moment leaves it to fault
        // once more.
        if unsafe { VirtualAlloc(page as *const _, PAGE, MEM_COMMIT, PROTECT.load(Relaxed) as u32) }.is_null() {
            return EXCEPTION_CONTINUE_SEARCH;
        }
        if COUNTS[2].fetch_add(1, Relaxed) < 8 {
            tracing::warn!(
                at = format_args!("{at:#x}"),
                code = format_args!("{:#x}", r.ExceptionAddress as usize),
                write = what == 1,
                "write-combined heap: an access outside a live allocation, its page committed"
            );
        }
        EXCEPTION_CONTINUE_EXECUTION
    }
    static ONCE: std::sync::Once = std::sync::Once::new();
    // SAFETY: a handler that reads the record it is given and commits
    // memory of ours.
    ONCE.call_once(|| unsafe {
        AddVectoredExceptionHandler(1, Some(outside));
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows_sys::Win32::System::Memory::{MEM_RELEASE, MEM_RESERVE, MEMORY_BASIC_INFORMATION, PAGE_READWRITE, VirtualQuery};

    /// C3DROPIT: on a reservation of the test's own, what a free leaves committed serves the next
    /// allocation there with what was in it; with the cut off it is given back, kept pages too.
    #[test]
    fn a_frees_pages_serve_the_next_allocation_with_the_cut_on() {
        const LEN: usize = 1 << 20;
        // SAFETY: a reservation of our own, released below.
        let base = unsafe { VirtualAlloc(std::ptr::null(), LEN, MEM_RESERVE, PAGE_READWRITE) } as usize;
        assert_ne!(base, 0);
        let is_committed = |at: usize| {
            let mut m = MEMORY_BASIC_INFORMATION::default();
            // SAFETY: a plain query into memory of ours.
            unsafe { VirtualQuery(at as *const _, &mut m, size_of_val(&m)) };
            m.State == MEM_COMMIT
        };
        let owner = 0x77;
        let cut = |on: bool| crate::texcut::tests::ON.set(Some(on));
        arm(owner);
        reserved(base, LEN, PAGE_READWRITE);
        cut(false);
        allocated(owner, base, 3 * PAGE);
        assert!(is_committed(base + 2 * PAGE) && !is_committed(base + 3 * PAGE));
        freeing(owner, base);
        assert!(!is_committed(base), "given back with the cut off");
        cut(true);
        allocated(owner, base, 3 * PAGE);
        // SAFETY: committed just now.
        unsafe { (base as *mut u32).write(7) };
        freeing(owner, base);
        assert!(is_committed(base) && crate::wckeep::kept_bytes() == 3 * PAGE as u64, "kept");
        allocated(owner, base, 2 * PAGE);
        // SAFETY: committed above, and kept.
        assert_eq!(unsafe { (base as *const u32).read() }, 7);
        assert_eq!(crate::wckeep::kept_bytes(), PAGE as u64, "the third page stays kept");
        cut(false);
        allocated(owner, base + 8 * PAGE, PAGE);
        assert!(!is_committed(base + 2 * PAGE), "kept pages go back once the cut is off");
        assert!(is_committed(base) && is_committed(base + 8 * PAGE));
        freeing(owner, base);
        freeing(owner, base + 8 * PAGE);
        assert!(!is_committed(base) && !is_committed(base + 8 * PAGE));
        arm(0);
        RANGE[0].store(0, Relaxed);
        // SAFETY: the reservation above; nothing names it any more.
        unsafe { VirtualFree(base as *mut _, 0, MEM_RELEASE) };
    }
}
