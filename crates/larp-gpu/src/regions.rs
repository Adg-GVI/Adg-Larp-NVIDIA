//! The title's reservations of memory, with the labels the title gave them.
//!
//! On the console every reservation says who may touch the memory:
//! `XMemVirtualAlloc`'s flags name the processors that reach it (CPU, GPU or
//! both) and its protection carries, above the host's bits, the GPU's access
//! (none, read-only, read-write), write-combining and coherence. The host has
//! no such bits and `larp_hle` drops them when it makes the reservation;
//! this table keeps them, by address.
//!
//! In diagnostics builds it also counts, per reservation, what this crate
//! does with the memory: the refreshes asked of its host copies of buffers,
//! the bytes read from it into them, the bytes read from it for any purpose
//! (textures, compares and diagnostics too), and the bytes fetched back and
//! compared after submissions. That is the title's own classification of memory set against
//! our copying, logged with the copy statistics.

// Only diagnostics builds count and log.
#![cfg_attr(not(feature = "diagnostics"), allow(dead_code))]

use std::collections::BTreeMap;
use std::sync::RwLock;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};

// C3DROPIT: the ranges read without a lock.
mod fast;
use fast::{Ask, OwnedFast, OwnedTable, Ranges};
mod gap; // C3BV

/// What is counted per reservation.
#[derive(Clone, Copy)]
enum Count {
    /// Refreshes of a host copy whose range starts here.
    Refreshes,
    /// The bytes those refreshes were asked about.
    Asked,
    /// Their time in microseconds.
    RefreshUs,
    /// Reads of title memory into a buffer's host copy that start here.
    Reads,
    /// Bytes read from here into buffers' host copies.
    Read,
    /// Reads of title memory for any purpose that start here.
    AllReads,
    /// Bytes read from here for any purpose.
    AllRead,
    /// Ranges compared after a submission that start here.
    Compares,
    /// Bytes of here compared after submissions.
    Compared,
    /// Bytes of those written back into title memory.
    WrittenBack,
    /// Microseconds refreshes that start here spent asking the write watch
    /// or the guards which pages were written.
    AskUs,
    /// Bytes read into buffers' host copies, by [`Why`] ([`WHYS`] counts).
    Why,
    /// In memory the GPU owns ([`owned`]): refreshes of
    /// its host copies asked for and not made, and their bytes.
    Kept = 16,
    KeptBytes,
    /// Shader writes declared on its host copies and not compared or put
    /// back, and their bytes.
    Unbacked,
    UnbackedBytes,
    /// The title's GPU copies with a side here, done on the card between
    /// host copies instead of in title memory, and their bytes.
    OnCard,
    OnCardBytes,
    /// Bytes written into title memory here by copies done in title memory
    /// (`crate::host::copy_mapped`), counted only in memory the GPU owns
    /// (copy-backs are [`Count::WrittenBack`]).
    Into,
}

const COUNTS: usize = 23;

/// Why a buffer's host copy read title memory.
#[derive(Clone, Copy)]
pub(crate) enum Why {
    /// The page was never copied before.
    First,
    /// The write watch or the guards said the page was written since.
    Written,
    /// The memory is not watched: copied whole at every refresh.
    Unwatched,
    /// A root view read by the engine's size: copied whole, nothing asked.
    BySize,
    /// A final range, copied once per generation (`crate::finals`).
    Final,
}

const WHYS: usize = 5;
const WHY_WORDS: [&str; WHYS] =
    ["never copied before", "said written", "not watched", "a root view by size", "a final range's one copy"];

struct Region {
    base: usize,
    len: usize,
    /// The allocation type, XMem flags and protection as the title passed
    /// them.
    kind: u32,
    flags: u64,
    protect: u32,
    counts: [AtomicU64; COUNTS],
}

static REGIONS: RwLock<Vec<Region>> = RwLock::new(Vec::new());
/// The same counts for memory in no reservation.
static OUTSIDE: [AtomicU64; COUNTS] = [const { AtomicU64::new(0) }; COUNTS];

/// The title's alias pool is owned by the GPU: its host copies are the
/// only holders of its bytes.
///
/// The pool is the reservation `xmem_aliaspool_reserve_va` makes for the
/// render targets and pass-lifetime buffers of the alias groups; the
/// placer maps the same physical pages under resources whose pass ranges
/// do not overlap. No CPU write or read of a pool resource's bytes is in
/// the title's code, and no resource there gets initial data.
/// Mirrored like other title memory, every
/// copy-back into one resource's range marked the pages of every resource
/// sharing them as written, and the next refresh of each read them again
/// (128 MB a frame, with no write of the title's there).
///
/// A host copy of a range wholly in the pool is a buffer in the card's
/// memory with no CPU side: it is never refreshed from title memory,
/// shader writes to it are not snapshotted, compared or put back, and the
/// title's GPU copies to or from it are done on the card between host
/// copies (`crate::list`). What still reads or writes pool bytes in title
/// memory is counted per reservation ([`log`]).
///
/// How the title reserves its alias pool: `XMemVirtualAlloc(0, size,
/// MEM_RESERVE | 64 KiB pages, 0x23, 0x2404)` (`xmem_aliaspool_reserve_va`
/// 0x145EB1FA0, its only call). Of the title's 23 calls of
/// `XMemVirtualAlloc` no other passes these three: the pager's pool view
/// reserves with 0x23 and 0x2004 (GPU read-write, not write-combined), the
/// write-combined heap and the graphics heap's region 3 commit, and the
/// latter with flags 0x27. Write-combined, GPU read-write memory that only
/// physical pages ever back.
const POOL: (u32, u64, u32) = (0x2040_2000, 0x23, 0x2404);

/// Who made a range of [`OWNED`] the GPU's.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Owner {
    /// An alias pool reservation.
    Pool,
    /// A buffer of the write-combined heap taken from its creation to its
    /// release (`crate::wcheap`).
    Taken,
}

/// The ranges the GPU owns, by start: (end, who made it the GPU's). They do
/// not overlap, so the range an address lies in is the last one starting
/// at or below it: a lookup by address, however many buffers are taken.
/// The alias pool's reservation alive: the title gives a pool back with
/// `VirtualFree` ([`given_back`]: its pages go, its range stays the GPU's,
/// as lists the card has not run may still name its targets); its next
/// pool's reservation, or
/// another reservation over its addresses, is what says it is gone
/// ([`reserved`]). Taken buffers come and
/// go with the title's creation and release ([`take`], [`untake`]).
static OWNED: RwLock<OwnedTable> = RwLock::new(OwnedTable::new());
/// C3DROPIT: [`OWNED`]'s counts and bounds, read without its lock
/// (published under its write lock by every change of it).
static OWNED_FAST: OwnedFast = OwnedFast::new();
/// Whether [`OWNED`] holds any range (asked first by [`owned`] and
/// [`touches_owned`], which draws and copies call).
static ANY_OWNED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// Whether [`OWNED`] holds a taken buffer (asked first by [`touches_taken`],
/// which every read of title memory calls): never set without the heap's
/// hooks.
static ANY_TAKEN: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// Taken buffers now, and their bytes.
static TAKEN_NOW: [AtomicU64; 2] = [const { AtomicU64::new(0) }; 2];
/// The frame each taken buffer was taken in, by start: said with what met
/// the buffer ([`taken_met`]). Locked after [`OWNED`], never before it.
static TAKEN_FRAME: std::sync::Mutex<BTreeMap<usize, u64>> = std::sync::Mutex::new(BTreeMap::new());

/// The taken buffers sharing a byte with `[at, at + len)`, for a log line:
/// of each its start, its length and the frame it was taken in.
fn taken_met(at: usize, len: usize) -> String {
    let end = at.saturating_add(len.max(1));
    let owned = owned_map();
    let frames = TAKEN_FRAME.lock().unwrap_or_else(|e| e.into_inner());
    let mut met: Vec<String> = meeting(&owned, at, end)
        .filter(|r| r.2 == Owner::Taken)
        .map(|r| match frames.get(&r.0) {
            Some(frame) => format!("{:#x}+{:#x} taken in frame {frame}", r.0, r.1 - r.0),
            None => format!("{:#x}+{:#x}", r.0, r.1 - r.0),
        })
        .collect();
    met.reverse();
    met.join(", ")
}

/// How many of a kind of read of bytes the GPU does not keep in title
/// memory are said one by one ([`stale_read`], [`window_over_taken`]);
/// after them, each one that doubles the count.
const SAID_EACH: u64 = 16;

fn owned_map() -> std::sync::RwLockReadGuard<'static, OwnedTable> {
    OWNED.read().unwrap_or_else(|e| e.into_inner())
}

/// The ranges of `map` sharing a byte with `[at, end)`, highest first.
fn meeting(map: &BTreeMap<usize, (usize, Owner)>, at: usize, end: usize) -> impl Iterator<Item = (usize, usize, Owner)> + '_ {
    map.range(..end).rev().take_while(move |(_, v)| v.0 > at).map(|(&s, &(e, o))| (s, e, o))
}

/// How the title reserves its write-combined heap: `XMemVirtualAlloc(0,
/// size, MEM_COMMIT | MEM_RESERVE | 2 MiB pages, 0x283, 0x2404)` (memtype
/// 2, 0x141E1D4D6, its only call; `xmem_alloc_from_wc_heap` allocates from
/// it). Of the title's 23 calls of `XMemVirtualAlloc` no other passes these
/// three: the coherent heaps pass 0x183 and 0x22004, the nocache arena 64
/// KiB pages and 0x42404, the depth targets' private allocations 0x2004,
/// the alias pool 64 KiB pages and 0x23. CPU write-combined, GPU
/// read-write memory that the title's buffers with cpu_kind 0/1 are
/// allocated from (`crate::wcheap`).
const WC_HEAP: (u32, u64, u32) = (0x2000_3000, 0x283, 0x2404);

/// The write-combined heap's reservations.
static WC_HEAPS: Ranges = Ranges::new();

/// Whether all of `[at, at + len)` lies in the write-combined heap's
/// reservation; a `len` of 0 asks about the byte at `at`.
pub(crate) fn in_wc_heap(at: usize, len: usize) -> bool {
    WC_HEAPS.holds(at, len)
}

/// Whether any of `[at, at + len)` lies in the write-combined heap.
pub(crate) fn meets_wc_heap(at: usize, len: usize) -> bool {
    WC_HEAPS.meets(at, len)
}

/// The parts of `[from, to)` in the write-combined heap, in order.
#[cfg(feature = "diagnostics")]
pub(crate) fn wc_heap_parts(from: usize, to: usize) -> Vec<(usize, usize)> {
    if from >= to {
        return Vec::new();
    }
    let mut parts: Vec<(usize, usize)> = WC_HEAPS
        .all()
        .into_iter()
        .filter(|&(base, end)| base < to && from < end)
        .map(|(base, end)| (from.max(base), to.min(end)))
        .collect();
    parts.sort_unstable();
    parts
}

/// Whether these arguments of `XMemVirtualAlloc` are the write-combined
/// heap's ([`WC_HEAP`]).
pub(crate) fn is_wc_heap(kind: u32, flags: u64, protect: u32) -> bool {
    (kind, flags, protect) == WC_HEAP
}

/// A reservation of `[base, base + len)` with these arguments: noted if it
/// is the write-combined heap's.
fn wc_heap(base: usize, len: usize, kind: u32, flags: u64, protect: u32) {
    if (kind, flags, protect) != WC_HEAP {
        return;
    }
    if !WC_HEAPS.add(base, len) {
        return;
    }
    tracing::debug!(
        base = format_args!("{base:#x}"),
        len = format_args!("{len:#x}"),
        "write-combined heap: its reservation (its buffers' final ranges)"
    );
}

/// The console's "GPU coherent" label in a reservation's protection. The
/// title's coherent heaps (memtypes 0, 4 and 5, its general heap) are made
/// with flags 0x183 and protection 0x22004; buffers with cpu_kind 2 or 3
/// are allocated from them.
const GPU_COHERENT: u32 = 0x2_0000;

/// The reservations whose protection carries [`GPU_COHERENT`].
static COHERENT: Ranges = Ranges::new();

/// Whether all of `[at, at + len)` lies in one reservation labelled GPU
/// coherent; a `len` of 0 asks about the byte at `at`.
pub(crate) fn in_coherent(at: usize, len: usize) -> bool {
    COHERENT.holds(at, len)
}

/// A reservation of `[base, base + len)` with protection `protect`: noted
/// if it is labelled GPU coherent.
fn coherent(base: usize, len: usize, protect: u32) {
    if protect & GPU_COHERENT == 0 {
        return;
    }
    COHERENT.add(base, len);
}

/// The title's heaps committed at their reservation: the write-combined
/// heap and the coherent heaps, each made by one call that reserves and
/// commits it read-write (memtype 2,
/// and memtypes 0, 4 and 5, "commit 2 MB"). The runtime answers such a call
/// with plain committed memory and maps no view into it, the title has no
/// call that changes a protection, and it frees them only as it ends: their
/// bytes are readable for the run (`crate::safecopy::read`). The
/// write-combined heap committed as it is used (`crate::wcdemand`) stays
/// one of them: a read outside a live allocation commits its page.
static COMMITTED: Ranges = Ranges::new();

/// Whether all of `[at, at + len)` lies in one of the title's heaps
/// committed at their reservation; a `len` of 0 asks about the byte at
/// `at`.
pub(crate) fn in_committed_heap(at: usize, len: usize) -> bool {
    COMMITTED.holds(at, len)
}

/// A reservation of `[base, base + len)` with these arguments: noted if it
/// is the write-combined heap's or one labelled GPU coherent, and the call
/// commits it readable and writable.
fn committed_heap(base: usize, len: usize, kind: u32, flags: u64, protect: u32) {
    const MEM_COMMIT: u32 = 0x1000;
    const PAGE_READWRITE: u32 = 4;
    let heap = (kind, flags, protect) == WC_HEAP || protect & GPU_COHERENT != 0;
    if !heap || kind & MEM_COMMIT == 0 || protect & 0xff != PAGE_READWRITE {
        return;
    }
    COMMITTED.add(base, len);
}

/// Whether all of `[at, at + len)` is memory the GPU owns;
/// a `len` of 0 asks about the byte at `at`.
pub(crate) fn owned(at: usize, len: usize) -> bool {
    if !ANY_OWNED.load(Relaxed) {
        return false;
    }
    let end = at.saturating_add(len.max(1));
    if let Some(answer) = OWNED_FAST.answer(Ask::Owned, at, end) {
        return answer;
    }
    owned_map().range(..=at).next_back().is_some_and(|(_, v)| end <= v.0)
}

/// Whether any of `[at, at + len)` is memory the GPU owns.
pub(crate) fn touches_owned(at: usize, len: usize) -> bool {
    if !ANY_OWNED.load(Relaxed) {
        return false;
    }
    let end = at.saturating_add(len.max(1));
    if let Some(answer) = OWNED_FAST.answer(Ask::Touches, at, end) {
        return answer;
    }
    meeting(&owned_map(), at, end).next().is_some()
}

/// Whether any of `[at, at + len)` lies in a taken buffer
/// (`crate::wcheap`): a read of title memory there reads bytes the GPU no
/// longer keeps in it. One relaxed load while no buffer is taken.
#[inline]
pub(crate) fn touches_taken(at: usize, len: usize) -> bool {
    if !ANY_TAKEN.load(Relaxed) {
        return false;
    }
    let end = at.saturating_add(len.max(1));
    // C3BV (cut `gap`): from the thread's own last answers first.
    let on = crate::sixty::cut(crate::sixty::CUT_GAP);
    gap::GAPS.with(|gaps| gap::touches_taken(on, &OWNED_FAST, &OWNED, gaps, at, end))
}

/// Whether all of `[at, at + len)` lies in one taken buffer.
pub(crate) fn in_taken(at: usize, len: usize) -> bool {
    if !ANY_TAKEN.load(Relaxed) {
        return false;
    }
    let end = at.saturating_add(len.max(1));
    owned_map().range(..=at).next_back().is_some_and(|(_, v)| end <= v.0 && v.1 == Owner::Taken)
}

/// The starts of the taken buffers sharing a byte with `[at, at + len)`.
pub(crate) fn taken_meeting(at: usize, len: usize) -> Vec<usize> {
    if !ANY_TAKEN.load(Relaxed) {
        return Vec::new();
    }
    let end = at.saturating_add(len.max(1));
    meeting(&owned_map(), at, end).filter(|r| r.2 == Owner::Taken).map(|r| r.0).collect()
}

/// C3NORT errors71 (docs/topics/card-memory.md "Windows asked before a
/// take"): the parts of `[from, to)` outside every taken buffer, in order,
/// what a host copy of title memory may read (`crate::shadow` `Shadow::copy`):
/// a taken buffer's bytes are its copy's on the card, title memory there is
/// not what the GPU holds. All of `[from, to)` while none meets it.
pub(crate) fn outside_taken(from: usize, to: usize) -> Vec<(usize, usize)> {
    if from >= to {
        return Vec::new();
    }
    if !touches_taken(from, to - from) {
        return vec![(from, to)];
    }
    let taken: Vec<(usize, usize)> =
        meeting(&owned_map(), from, to).filter(|r| r.2 == Owner::Taken).map(|r| (r.0, r.1)).collect();
    crate::shadow::outside(from, to, taken)
}

/// The buffer at `[start, start + len)` of the write-combined heap is the
/// GPU's from now on (`crate::wcheap`). False, and nothing changes, if any
/// of it is the GPU's already.
pub(crate) fn take(start: usize, len: usize) -> bool {
    let Some(end) = start.checked_add(len).filter(|_| len > 0) else { return false };
    gap::begun(); // C3BV
    let mut owned = OWNED.write().unwrap_or_else(|e| e.into_inner());
    if !owned.insert_taken(start, end) {
        return false;
    }
    OWNED_FAST.publish(&owned);
    TAKEN_FRAME.lock().unwrap_or_else(|e| e.into_inner()).insert(start, crate::frame::current());
    ANY_OWNED.store(true, Relaxed);
    ANY_TAKEN.store(true, Relaxed);
    TAKEN_NOW[0].fetch_add(1, Relaxed);
    TAKEN_NOW[1].fetch_add(len as u64, Relaxed);
    true
}

/// The taken buffer at `start` is no longer the GPU's (its release, or a
/// creation that failed). False if none was taken there.
pub(crate) fn untake(start: usize) -> bool {
    let mut owned = OWNED.write().unwrap_or_else(|e| e.into_inner());
    let Some(end) = owned.remove_taken(start) else { return false };
    OWNED_FAST.publish(&owned);
    TAKEN_FRAME.lock().unwrap_or_else(|e| e.into_inner()).remove(&start);
    TAKEN_NOW[0].fetch_sub(1, Relaxed);
    TAKEN_NOW[1].fetch_sub((end - start) as u64, Relaxed);
    ANY_OWNED.store(!owned.is_empty(), Relaxed);
    true
}

/// Taken buffers now and their bytes.
pub(crate) fn taken_now() -> [u64; 2] {
    std::array::from_fn(|i| TAKEN_NOW[i].load(Relaxed))
}

/// The alias pool's reservations now: (start, end).
pub(crate) fn pool_ranges() -> Vec<(usize, usize)> {
    owned_map().iter().filter(|(_, v)| v.1 == Owner::Pool).map(|(&s, v)| (s, v.0)).collect()
}

/// The alias pool's reservations the title has made ([`own`]): one for each
/// time it places the pool, the first and at every frame reset.
static POOL_PLACEMENTS: AtomicU64 = AtomicU64::new(0);

/// How many times the title has reserved its alias pool: a reservation at
/// addresses an earlier one had is another placement, with other pages
/// under them.
pub(crate) fn pool_placements() -> u64 {
    POOL_PLACEMENTS.load(Relaxed)
}

/// The alias pool's reservation that holds `address`.
pub(crate) fn pool_range_of(address: usize) -> Option<(usize, usize)> {
    owned_map().range(..=address).next_back().filter(|(_, v)| v.1 == Owner::Pool && address < v.0).map(|(&s, v)| (s, v.0))
}

/// The pages of title memory in `[from, to)` that show a physical page now,
/// in address order, each with that page's name ([`MappedPages`]). `None`
/// where `larp_hle` cannot say without waiting, or gave no way to ask.
pub(crate) fn pool_pages(from: usize, to: usize) -> Option<Vec<(usize, [usize; 2])>> {
    let mut pages = Vec::new();
    MAPPED_PAGES.get()?(from, to, &mut pages).then_some(pages)
}

/// What `larp_hle`, which maps the title's physical pages
/// (`XMemMapPhysicalPages`), says is mapped in `[from, to)` now: for each
/// 64 KiB page of title memory there that shows a physical page, its
/// address and that page as two numbers, the same for one physical page
/// at every address it is mapped at. `false`, with nothing listed, where
/// it cannot say now without waiting.
pub type MappedPages = fn(from: usize, to: usize, out: &mut Vec<(usize, [usize; 2])>) -> bool;

/// [`MappedPages`], once `larp_hle` gives it ([`mapped_pages_from`]).
static MAPPED_PAGES: std::sync::OnceLock<MappedPages> = std::sync::OnceLock::new();

/// `larp_hle` gives the way to ask what physical pages are mapped where
/// ([`MappedPages`]): for the alias pool's layout on the host
/// ([`pool_pages`]) and its line ([`log_pool`]).
pub fn mapped_pages_from(pages: MappedPages) {
    let _ = MAPPED_PAGES.set(pages);
}

/// Logs what the alias pool's reservation holds on the card and in
/// physical pages: the host copies of buffers in it (`crate::shadow`), of
/// textures in it (`textures`: each one's title memory, start and end, and
/// its host copy's bytes, from `crate::resource::census`), and the
/// physical pages the title mapped under it ([`MappedPages`]): how many
/// distinct ones, how many of its addresses show one, and which of them
/// lie under a host copy. The title maps one physical page under several
/// resources whose passes do not overlap; a host copy is memory of its own
/// per resource.
///
/// `LARP_ALIAS_POOL_DUMP=1`: with it, a line for each resource of the
/// pool the layer knows (`all`: every texture whose object lies in it,
/// with its host copy's bytes or 0 and its kind; and the buffers' host
/// copies), with the physical pages under it as numbers of this dump's own
/// (runs `a-b`): which resources the title has share pages, for working out
/// offline how the host could share memory between them.
#[cfg(feature = "diagnostics")]
pub(crate) fn log_pool(textures: &[(usize, usize, u64)], all: &[(usize, usize, u64, usize)]) {
    const PAGE: usize = 64 << 10;
    let mib = |v: u64| v as f64 / (1 << 20) as f64;
    let pool = pool_ranges();
    if pool.is_empty() {
        tracing::debug!("memory of the alias pool: no reservation of it alive");
        return;
    }
    let reserved: usize = pool.iter().map(|&(s, e)| e - s).sum();
    // The ranges of each kind of host copy, by start, each with the
    // highest end up to it (windows may overlap): an address page lies
    // under one of them if the highest end among those starting before the
    // page's end is past the page's start.
    fn under(mut ranges: Vec<(usize, usize)>) -> Vec<(usize, usize)> {
        ranges.sort_unstable();
        let mut high = 0;
        for range in &mut ranges {
            high = high.max(range.1);
            range.1 = high;
        }
        ranges
    }
    fn lies(ranges: &[(usize, usize)], at: usize) -> bool {
        let i = ranges.partition_point(|&(s, _)| s < at + PAGE);
        i > 0 && ranges[i - 1].1 > at
    }
    // Buffers' copies and windows', each as `crate::shadow` makes it in
    // the card's memory (64 KiB steps).
    let mut buffers = [0u64; 4];
    let mut buffer_ranges = Vec::new();
    static DUMP: std::sync::LazyLock<bool> = std::sync::LazyLock::new(|| std::env::var_os("LARP_ALIAS_POOL_DUMP").is_some_and(|v| v == "1"));
    let mut window_ranges = Vec::new();
    for &(from, to) in &pool {
        for (start, len, window) in crate::shadow::owned_in(from as u64, to as u64) {
            let i = if window { 2 } else { 0 };
            buffers[i] += 1;
            buffers[i + 1] += len.next_multiple_of(PAGE as u64);
            let range = (start as usize, (start + len) as usize);
            if window { window_ranges.push(range) } else { buffer_ranges.push(range) }
        }
    }
    let buffer_raw = buffer_ranges.clone();
    let buffer_ranges = under(buffer_ranges);
    let window_ranges = under(window_ranges);
    let texture_ranges = under(textures.iter().map(|&(s, e, _)| (s, e)).collect());
    let texture_host: u64 = textures.iter().map(|t| t.2).sum();
    let texture_title: u64 = textures.iter().map(|t| (t.1 - t.0) as u64).sum();
    let pages = match MAPPED_PAGES.get() {
        None => "physical pages not known: larp_hle gave no way to ask".to_owned(),
        Some(ask) => {
            // Asked with no lock of ours held: `larp_hle` calls into
            // this crate under its own lock.
            let mut mapped = Vec::new();
            let known = pool.iter().all(|&(from, to)| ask(from, to, &mut mapped));
            if known && *DUMP {
                // The physical pages by a number of this dump's, in the
                // order of their own names.
                let mut names: Vec<[usize; 2]> = mapped.iter().map(|m| m.1).collect();
                names.sort_unstable();
                names.dedup();
                let number: std::collections::HashMap<[usize; 2], usize> = names.iter().enumerate().map(|(i, &n)| (n, i)).collect();
                let by_address: std::collections::BTreeMap<usize, usize> = mapped.iter().map(|&(at, page)| (at, number[&page])).collect();
                let line = |kind: &str, start: usize, end: usize, host: u64| {
                    let mut runs = String::new();
                    let mut run: Option<(usize, usize)> = None;
                    let close = |run: (usize, usize), runs: &mut String| {
                        if !runs.is_empty() {
                            runs.push(',');
                        }
                        if run.0 == run.1 { runs.push_str(&run.0.to_string()) } else { runs.push_str(&format!("{}-{}", run.0, run.1)) }
                    };
                    for (_, &page) in by_address.range(start & !(PAGE - 1)..end) {
                        run = match run {
                            Some((a, b)) if page == b + 1 => Some((a, page)),
                            Some(r) => {
                                close(r, &mut runs);
                                Some((page, page))
                            }
                            None => Some((page, page)),
                        };
                    }
                    if let Some(r) = run {
                        close(r, &mut runs);
                    }
                    tracing::debug!("alias pool dump: {kind} at {start:#x} title bytes {} host bytes {host} pages {runs}", end - start);
                };
                tracing::debug!("alias pool dump: begins, {} physical pages, {} textures, {} buffers", names.len(), all.len(), buffer_raw.len());
                for &(start, end, host, kind) in all {
                    line(crate::resource::KINDS[kind], start, end, host);
                }
                for &(start, end) in &buffer_raw {
                    line("buffer", start, end, ((end - start) as u64).next_multiple_of(PAGE as u64));
                }
                tracing::debug!("alias pool dump: ends");
            }
            // Per address page: under a buffer's copy (1), a texture's (2),
            // a window's (4). Per physical page: how many address pages
            // show it, and the kinds of copy any of them lies under.
            let mut by_address = [0u64; 4];
            let mut physical: std::collections::HashMap<[usize; 2], (u64, u8)> =
                std::collections::HashMap::with_capacity(mapped.len());
            for &(at, page) in &mapped {
                let kinds = u8::from(lies(&buffer_ranges, at))
                    | u8::from(lies(&texture_ranges, at)) << 1
                    | u8::from(lies(&window_ranges, at)) << 2;
                for (bit, n) in by_address.iter_mut().take(3).enumerate() {
                    *n += u64::from(kinds >> bit & 1);
                }
                by_address[3] += u64::from(kinds == 0);
                let entry = physical.entry(page).or_default();
                entry.0 += 1;
                entry.1 |= kinds;
            }
            let shared: u64 = physical.values().filter(|p| p.0 > 1).map(|p| p.0).sum();
            let most = physical.values().map(|p| p.0).max().unwrap_or(0);
            // Distinct physical pages any of whose address pages lies under
            // a buffer's copy, a texture's, either, a window's, none of
            // these at any address.
            let mut distinct = [0u64; 5];
            for &(_, kinds) in physical.values() {
                distinct[0] += u64::from(kinds & 1 != 0);
                distinct[1] += u64::from(kinds & 2 != 0);
                distinct[2] += u64::from(kinds & 3 != 0);
                distinct[3] += u64::from(kinds & 4 != 0);
                distinct[4] += u64::from(kinds == 0);
            }
            let page_mib = |n: u64| mib(n * PAGE as u64);
            let [b, t, e, w, none] = distinct;
            if !known {
                "physical pages not known this time: a mapping call held their table".to_owned()
            } else {
                format!(
                    "address pages mapped {} ({:.1} MiB) of {}; distinct physical pages under them {} ({:.1} MiB); \
                     address pages whose physical page another address page of the pool shows too {}, the most address \
                     pages one physical page shows at {most}; distinct physical pages any of whose address pages lies \
                     under a buffer's host copy {b} ({:.1} MiB), a texture's {t} ({:.1} MiB), either {e} ({:.1} MiB), a \
                     window's {w} ({:.1} MiB), none of these at any address {none} ({:.1} MiB); address pages under a \
                     buffer's host copy {}, a texture's {}, a window's {}, none {}",
                    mapped.len(),
                    page_mib(mapped.len() as u64),
                    reserved / PAGE,
                    physical.len(),
                    page_mib(physical.len() as u64),
                    shared,
                    page_mib(b),
                    page_mib(t),
                    page_mib(e),
                    page_mib(w),
                    page_mib(none),
                    by_address[0],
                    by_address[1],
                    by_address[2],
                    by_address[3],
                )
            }
        }
    };
    tracing::debug!(
        "memory of the alias pool: reserved {} ({:.1} MiB); host copies of buffers in it {} {:.1} MiB, of windows \
         outside buffers {} {:.1} MiB, of textures {} {:.1} MiB ({:.1} MiB of title memory); {pages}",
        pool.iter().map(|&(s, e)| format!("{s:#x}+{:#x}", e - s)).collect::<Vec<_>>().join(", "),
        mib(reserved as u64),
        buffers[0],
        mib(buffers[1]),
        buffers[2],
        mib(buffers[3]),
        textures.len(),
        mib(texture_host),
        mib(texture_title),
    );
}

/// The owned ranges as they change with a reservation of `[base, base +
/// len)`: added if it is the pool's, else, where we chose the address (not
/// a part of a reservation the title placed itself), cut out of the pool's
/// ranges: the pool that held those addresses was given back. Taken buffers
/// lie in the write-combined heap, which is never given back.
fn own(base: usize, len: usize, kind: u32, flags: u64, protect: u32, title_placed: bool) {
    if title_placed && (kind, flags, protect) != POOL {
        return;
    }
    let mut owned = OWNED.write().unwrap_or_else(|e| e.into_inner());
    let end = base + len;
    if (kind, flags, protect) == POOL {
        POOL_PLACEMENTS.fetch_add(1, Relaxed);
        let held = owned.range(..=base).next_back().is_some_and(|(_, v)| end <= v.0);
        if !held {
            // One pool at a time: the title releases the whole pool before
            // it reserves the next (a frame reset, a rebuild), so the
            // ranges of an earlier one are free addresses by now.
            let gone: Vec<(usize, usize)> =
                owned.iter().filter(|(_, v)| v.1 == Owner::Pool).map(|(&b, v)| (b, v.0)).collect();
            for (b, e) in gone {
                owned.remove(&b);
                tracing::debug!(
                    base = format_args!("{b:#x}"),
                    len = format_args!("{:#x}", e - b),
                    "alias pool: a reservation of it was given back: the title reserved its next pool"
                );
            }
            owned.insert(base, (end, Owner::Pool));
            tracing::debug!(
                base = format_args!("{base:#x}"),
                len = format_args!("{len:#x}"),
                "alias pool: its reservation (its memory is the GPU's)"
            );
        }
    } else {
        let cut: Vec<(usize, usize)> =
            meeting(&owned, base, end).filter(|r| r.2 == Owner::Pool).map(|r| (r.0, r.1)).collect();
        for (b, e) in cut {
            tracing::debug!(
                base = format_args!("{b:#x}"),
                len = format_args!("{:#x}", e - b),
                by = format_args!("{base:#x}+{len:#x}"),
                "alias pool: a reservation of it was given back: another reservation lies over it"
            );
            owned.remove(&b);
            if b < base {
                owned.insert(b, (base, Owner::Pool));
            }
            if end < e {
                owned.insert(end, (e, Owner::Pool));
            }
        }
    }
    owned.recount();
    OWNED_FAST.publish(&owned);
    ANY_OWNED.store(!owned.is_empty(), Relaxed);
}

/// The title reserved `[base, base + len)` with these arguments of
/// `XMemVirtualAlloc`. A reservation inside an earlier one (the parts of a
/// placeholder the title split, each with its own protection) is kept beside
/// it: an address belongs to the smallest reservation that holds it.
/// `title_placed`: the title gave the address (a part of a reservation of
/// its own), we did not choose it.
pub fn reserved(base: usize, len: usize, kind: u32, flags: u64, protect: u32, title_placed: bool) {
    if len == 0 {
        return;
    }
    RESERVED.fetch_add(1, Relaxed);
    own(base, len, kind, flags, protect, title_placed);
    wc_heap(base, len, kind, flags, protect);
    coherent(base, len, protect);
    committed_heap(base, len, kind, flags, protect);
    let mut regions = REGIONS.write().unwrap_or_else(|e| e.into_inner());
    if let Some(r) = regions.iter_mut().find(|r| r.base == base && r.len == len) {
        (r.kind, r.flags, r.protect) = (kind, flags, protect);
        return;
    }
    regions.push(Region {
        base,
        len,
        kind,
        flags,
        protect,
        counts: [const { AtomicU64::new(0) }; COUNTS],
    });
}

/// C3HUNT, since the start: reservations of physical pages the title gave
/// back ([`given_back`]), and the microseconds that took.
static GIVEN_BACK: [AtomicU64; 2] = [const { AtomicU64::new(0) }; 2];

/// [`GIVEN_BACK`].
pub(crate) fn given_back_so_far() -> [u64; 2] {
    GIVEN_BACK.each_ref().map(|c| c.load(Relaxed))
}

/// C3HUNT: the title gave the reservation `[base, base + len)` back and
/// `larp_hle` took the `views` in it away, in `took` (`xmem::give_back`);
/// `alive` views of title memory are left, and `kept` such ranges are held
/// back empty. Its line goes, so that the counts do not look through one
/// more at each frame reset. Said each time: once a frame reset.
pub fn given_back(base: usize, len: usize, views: usize, alive: usize, kept: usize, took: std::time::Duration) {
    GIVEN_BACK[0].fetch_add(1, Relaxed);
    GIVEN_BACK[1].fetch_add(took.as_micros() as u64, Relaxed);
    crate::staleslots::given_back();
    let left = {
        let mut regions = REGIONS.write().unwrap_or_else(|e| e.into_inner());
        regions.retain(|r| (r.base, r.len) != (base, len));
        regions.len()
    };
    tracing::info!(
        "title memory given back (C3HUNT): {} MB of addresses at {base:#x} with {views} views in {:.1} ms; views left {alive}, \
         reservations left {left}, ranges kept empty {kept}",
        len >> 20,
        took.as_secs_f64() * 1e3,
    );
}

fn smallest(regions: &[Region], at: usize) -> Option<&Region> {
    regions.iter().filter(|r| r.base <= at && at - r.base < r.len).min_by_key(|r| r.len)
}

/// The counters of the reservation `at` lies in, and where the next border
/// of any reservation above `at` is.
fn counters(regions: &[Region], at: usize) -> (&[AtomicU64; COUNTS], usize) {
    let border = regions
        .iter()
        .flat_map(|r| [r.base, r.base + r.len])
        .filter(|&b| b > at)
        .min()
        .unwrap_or(usize::MAX);
    (smallest(regions, at).map_or(&OUTSIDE, |r| &r.counts), border)
}

/// One event at `from` with `bytes[from..to)` split at the borders of the
/// reservations.
fn count(from: usize, to: usize, event: Count, bytes: Count) {
    let regions = REGIONS.read().unwrap_or_else(|e| e.into_inner());
    let mut at = from;
    while at < to {
        let (c, border) = counters(&regions, at);
        if at == from {
            c[event as usize].fetch_add(1, Relaxed);
        }
        let upto = border.min(to);
        c[bytes as usize].fetch_add((upto - at) as u64, Relaxed);
        at = upto;
    }
}

/// The console's "GPU execute-read" label in a reservation's protection:
/// on the graphics heap only the transient pool carries it (R2;
/// the census line of reservation
/// 0xce90000+0x1b00000, protection 0x8404). The GPU never writes such
/// memory.
const GPU_EXECUTE_READ: u32 = 0x8000;

/// Whether all of `[at, at + len)` lies in one reservation labelled GPU
/// execute-read that is the smallest holding each of its bytes (no
/// reservation with labels of its own inside it meets the range).
pub(crate) fn in_execute_read(at: usize, len: usize) -> bool {
    let end = at.saturating_add(len.max(1));
    let regions = REGIONS.read().unwrap_or_else(|e| e.into_inner());
    let Some(holder) = smallest(&regions, at) else {
        return false;
    };
    holder.protect & GPU_EXECUTE_READ != 0
        && end <= holder.base + holder.len
        && !regions.iter().any(|r| r.base > at && r.base < end && r.len < holder.len)
}

/// The base of the smallest reservation that holds `address`, 0 if none does.
#[cfg(feature = "diagnostics")]
pub(crate) fn base_of(address: usize) -> usize {
    let regions = REGIONS.read().unwrap_or_else(|e| e.into_inner());
    regions
        .iter()
        .filter(|r| r.base <= address && address - r.base < r.len)
        .min_by_key(|r| r.len)
        .map_or(0, |r| r.base)
}

/// The reservation at `base` (as [`base_of`] gives it) in words: its range
/// and what it is, by the class the layer knows it as, else by its labels.
#[cfg(feature = "diagnostics")]
pub(crate) fn describe(base: usize) -> String {
    let regions = REGIONS.read().unwrap_or_else(|e| e.into_inner());
    let Some(r) = regions.iter().filter(|r| r.base == base).min_by_key(|r| r.len) else {
        return "memory in no reservation".to_owned();
    };
    let class = if in_wc_heap(r.base, r.len) {
        "the write-combined heap".to_owned()
    } else if owned(r.base, r.len) {
        "the alias pool".to_owned()
    } else {
        format!("flags {:#x}, protection {:#x}: {}", r.flags, r.protect, words(r.flags, r.protect))
    };
    format!("reservation {:#x}+{:#x} ({class})", r.base, r.len)
}

/// A refresh of a host copy was asked about title memory `[from, from + len)`
/// and took `us`. The time goes to the reservation the range starts in.
pub(crate) fn refreshed(from: usize, len: usize, us: u64) {
    count(from, from + len, Count::Refreshes, Count::Asked);
    let regions = REGIONS.read().unwrap_or_else(|e| e.into_inner());
    counters(&regions, from).0[Count::RefreshUs as usize].fetch_add(us, Relaxed);
}

/// Title memory `[from, to)` was read into a buffer's host copy.
pub(crate) fn read(from: usize, to: usize) {
    count(from, to, Count::Reads, Count::Read);
}

/// Title memory `[from, to)` is read into a buffer's host copy for this
/// reason (counted beside [`read`]; what no caller gives a reason for shows
/// as the difference).
pub(crate) fn why(from: usize, to: usize, why: Why) {
    #[cfg(feature = "diagnostics")]
    crate::finals::reading(match why {
        Why::First | Why::Written | Why::Unwatched => crate::finals::Reader::Refresh,
        Why::BySize => crate::finals::Reader::BySize,
        Why::Final => crate::finals::Reader::Once,
    });
    let regions = REGIONS.read().unwrap_or_else(|e| e.into_inner());
    let mut at = from;
    while at < to {
        let (c, border) = counters(&regions, at);
        let upto = border.min(to);
        c[Count::Why as usize + why as usize].fetch_add((upto - at) as u64, Relaxed);
        at = upto;
    }
}

/// A refresh that starts at `from` spent `us` asking which pages were
/// written.
pub(crate) fn asked(from: usize, us: u64) {
    let regions = REGIONS.read().unwrap_or_else(|e| e.into_inner());
    counters(&regions, from).0[Count::AskUs as usize].fetch_add(us, Relaxed);
}

/// Reservations told since the start ([`reserved`]): what a list taken
/// from [`with_flags`] is as old as.
static RESERVED: AtomicU64 = AtomicU64::new(0);

/// The count of reservations told so far.
pub(crate) fn told() -> u64 {
    RESERVED.load(Relaxed)
}

/// The reservations made with these XMem flags, as (base, bytes).
pub(crate) fn with_flags(flags: u64) -> Vec<(usize, usize)> {
    let regions = REGIONS.read().unwrap_or_else(|e| e.into_inner());
    regions.iter().filter(|r| r.flags == flags).map(|r| (r.base, r.len)).collect()
}

/// The flags of the title's reservations that make up its graphics heap.
const GRAPHICS_HEAP: u64 = 0x27;

/// Whether `[at, end)` lies in the title's graphics heap.
pub(crate) fn in_graphics_heap(at: usize, end: usize) -> bool {
    let mut regions = with_flags(GRAPHICS_HEAP);
    regions.sort_unstable();
    let mut reached = at;
    for (base, len) in regions {
        if base <= reached && base + len > reached {
            reached = base + len;
        }
    }
    reached >= end
}

/// The title's graphics heap as runs of addresses `[start, end)`, in
/// order, reservations that touch joined: its transient pool and its frame
/// heaps, with the pools and record regions beside them.
/// The title hands memory there out anew
/// every frame; the reservations themselves stand for the run.
pub(crate) fn graphics_heap() -> Vec<(u64, u64)> {
    let mut regions = with_flags(GRAPHICS_HEAP);
    regions.sort_unstable();
    let mut runs: Vec<(u64, u64)> = Vec::new();
    for (base, len) in regions {
        let (start, end) = (base as u64, (base + len) as u64);
        match runs.last_mut() {
            Some(run) if start <= run.1 => run.1 = run.1.max(end),
            _ => runs.push((start, end)),
        }
    }
    runs
}

/// `len` bytes at `from` were read by one of the two functions every read
/// of title memory goes through (`crate::host::copy_mapped`, `read_into`).
pub(crate) fn read_any(from: usize, len: usize) {
    count(from, from + len, Count::AllReads, Count::AllRead);
    #[cfg(feature = "diagnostics")]
    crate::finals::read(from, len);
}

/// Title memory `[from, from + len)` was compared with what shaders left in
/// its host copy after a submission, and `written` bytes of it put back.
pub(crate) fn compared(from: usize, len: usize, written: usize) {
    count(from, from + len, Count::Compares, Count::Compared);
    let regions = REGIONS.read().unwrap_or_else(|e| e.into_inner());
    counters(&regions, from).0[Count::WrittenBack as usize].fetch_add(written as u64, Relaxed);
}

/// A refresh of a host copy of memory the GPU owns was
/// asked for `[from, from + len)` and not made.
pub(crate) fn kept(from: usize, len: usize) {
    count(from, from + len, Count::Kept, Count::KeptBytes);
}

/// Shaders of a list may write `[from, from + len)` of
/// a host copy of memory the GPU owns; nothing is snapshotted, compared or
/// put back.
pub(crate) fn unbacked(from: usize, len: usize) {
    count(from, from + len, Count::Unbacked, Count::UnbackedBytes);
}

/// A GPU copy of the title's of `len` bytes from `src`
/// to `dst` was done on the card between host copies; counted where the
/// side the GPU owns is (the destination if both are).
pub(crate) fn on_card(dst: usize, src: usize, len: usize) {
    let at = if owned(dst, len) { dst } else { src };
    count(at, at + len, Count::OnCard, Count::OnCardBytes);
}

/// A copy done in title memory writes `[to, to + len)`.
pub(crate) fn into(to: usize, len: usize) {
    if !touches_owned(to, len) {
        return;
    }
    let regions = REGIONS.read().unwrap_or_else(|e| e.into_inner());
    let mut at = to;
    while at < to + len {
        let (c, border) = counters(&regions, at);
        let upto = border.min(to + len);
        // (Only where the GPU owns the memory: the line is the pool's.)
        if owned(at, 1) {
            c[Count::Into as usize].fetch_add((upto - at) as u64, Relaxed);
        }
        at = upto;
    }
}

/// What still went through title memory where the GPU
/// owns it, by kind ([`REFUSED_WORDS`]): left undone, or done as before
/// where nothing else can be. Counted in every build, said once each.
pub(crate) static REFUSED: [AtomicU64; 9] = [const { AtomicU64::new(0) }; 9];

const REFUSED_WORDS: [&str; 9] = [
    "rectangle lists whose vertices lie in it not drawn",
    "read backs into it not made (a pitch or offset the host cannot copy to)",
    "bottom-of-pipe writes into it made in title memory only",
    "constants in it read from title memory (no room on the card for the list)",
    "title copies over it not made (no host copy)",
    "windows of title memory outside buffers made in it",
    "windows of title memory made partly over a taken buffer (mirrored: their bytes there are title memory's)",
    "windows of title memory already asked for a buffer's bytes when it was taken (mirrored as before)",
    "title copies partly over it made in title memory (a side neither wholly the GPU's nor wholly not)",
];

/// Kinds of [`REFUSED`].
#[derive(Clone, Copy)]
pub(crate) enum Refused {
    Rects,
    ReadBack,
    Write,
    Constants,
    Copy,
    Window,
    /// A window outside buffers made partly over a taken buffer.
    WindowPart,
    /// A window outside buffers asked for bytes of a buffer, in frames
    /// whose lists may not have run, when it was taken (C3ERRORS,
    /// C3REGIONS: one only lying over it is [`taken_beside_window`], one
    /// whose asks have run [`taken_after_window_asks`]); said each by
    /// [`taken_over_window`].
    WindowBefore,
    /// A title copy with a side partly in memory the GPU owns.
    CopyPart,
}

/// Something of kind `kind` at `[at, at + len)` went through title memory
/// that the GPU owns ([`REFUSED`]); said once per kind.
pub(crate) fn refused(kind: Refused, at: usize, len: usize) {
    if REFUSED[kind as usize].fetch_add(1, Relaxed) == 0 {
        tracing::warn!(
            at = format_args!("{at:#x}"),
            len,
            "memory the GPU owns: {} (said once; diagnostics builds count them with the reservations)",
            REFUSED_WORDS[kind as usize]
        );
    }
}

thread_local! {
    /// C3OPEN: the title's view-heap slot this thread's heap pass
    /// (`crate::draw` `State::heap_pass`) looks at; none outside it.
    static PASS_SLOT: std::cell::Cell<Option<u32>> = const { std::cell::Cell::new(None) };
}

/// C3OPEN: the heap pass on this thread looks at title slot `slot`
/// (none: it is done), which the lines of the asks it makes name.
pub(crate) fn pass_looks(slot: Option<u32>) {
    PASS_SLOT.set(slot);
}

/// C3OPEN: the title slot an ask made now on this thread is for, if
/// the heap pass makes it ([`pass_looks`]).
pub(crate) fn pass_slot() -> Option<u32> {
    PASS_SLOT.get()
}

/// An ask of `[at, at + len)` made at `asker`, answered by the window of
/// title memory outside buffers `[start, start + bytes)`, meets a taken
/// buffer: the window is mirrored as any window, so on the card the ask
/// reads title memory's bytes there and not what the GPU wrote into the
/// buffer. (C3ERRORS: asked of the ask's own bytes, at the window's
/// making and at every later ask of it; a window that only lies beside a
/// taken buffer is [`window_beside_taken`].)
/// Counted with [`REFUSED`] and said as an error, the first [`SAID_EACH`]
/// one by one with the buffers met and the frame; `slot`: the view-heap
/// slot of an ask of the heap pass ([`pass_slot`]).
#[cold]
pub(crate) fn window_over_taken(at: usize, len: usize, start: usize, bytes: usize, asker: &'static std::panic::Location<'static>) {
    let nth = REFUSED[Refused::WindowPart as usize].fetch_add(1, Relaxed) + 1;
    if nth <= SAID_EACH || nth.is_power_of_two() {
        tracing::error!(
            at = format_args!("{at:#x}"),
            len,
            window = format_args!("{start:#x}+{bytes:#x}"),
            asker = %asker,
            slot = pass_slot(),
            nth,
            frame = crate::frame::current(),
            buffers = %taken_met(start, bytes),
            // C3REGIONS: the buffers let go under the ask.
            released = %gone_meeting(at, at.saturating_add(len.max(1))),
            "memory the GPU owns: an ask answered by a window of title memory outside buffers meets a buffer \
             the GPU owns: it reads title memory's bytes there, not what the GPU holds (the first 16 said, then \
             each that doubles the count)"
        );
    }
}

// C3ERRORS (docs/topics/core3-additions.md "Errors"): a window
// made beside a taken buffer, the ask itself outside every taken buffer.
/// Windows of title memory outside buffers made over a taken buffer for an
/// ask that meets none (since the start): the ask's bytes are mirrored
/// title memory as for any window, and the window's bytes over the taken
/// buffer are read by no ask (an ask inside a taken buffer finds the
/// buffer's own copy; one that meets one is [`window_over_taken`]), nor
/// refreshed (a refresh copies the asked range only).
pub(crate) static WINDOWS_BESIDE_TAKEN: AtomicU64 = AtomicU64::new(0);

/// A window `[start, start + bytes)` made for an ask of `[at, at + len)`
/// that meets no taken buffer lies partly over one ([`WINDOWS_BESIDE_TAKEN`]):
/// said as information, the first [`SAID_EACH`] one by one, then each that
/// doubles the count. (larpplay3 said two such windows as errors, both
/// after the upscaler's context was made again: asks of 124 bytes at
/// 0x165fefe00 and 0x120000 at 0x16e02c280, each wholly outside the taken
/// buffers its line listed.)
#[cold]
pub(crate) fn window_beside_taken(at: usize, len: usize, start: usize, bytes: usize, asker: &'static std::panic::Location<'static>) {
    let nth = WINDOWS_BESIDE_TAKEN.fetch_add(1, Relaxed) + 1;
    if nth <= SAID_EACH || nth.is_power_of_two() {
        tracing::info!(
            at = format_args!("{at:#x}"),
            len,
            window = format_args!("{start:#x}+{bytes:#x}"),
            asker = %asker,
            nth,
            frame = crate::frame::current(),
            buffers = %taken_met(start, bytes),
            // C3REGIONS: the buffers let go under the ask (a view of
            // one read after its release).
            released = %gone_meeting(at, at.saturating_add(len.max(1))),
            // C3ERRORS: the title's call that asked (its view's maker
            // or the draw that reads it).
            chain = %crate::descriptor::host::title_frames(),
            "memory the GPU owns: a window of title memory outside buffers is made beside a buffer the GPU owns; \
             the ask meets none of it (its bytes are title memory's, as in any window)"
        );
    }
}

/// C3ERRORS (docs/topics/core3-additions.md "Errors"): buffers taken
/// under a window of title memory outside buffers whose asks met none of
/// their bytes (since the start).
pub(crate) static TAKEN_BESIDE_WINDOWS: AtomicU64 = AtomicU64::new(0);

/// C3ERRORS: a buffer taken at `[at, at + len)` lies under the window
/// `[start, start + bytes)`, whose asks so far span `[low, high)` (empty:
/// none) and met none of the buffer ([`TAKEN_BESIDE_WINDOWS`]): the
/// window's asked bytes stay title memory's, as before, and later asks
/// in the buffer find its own copy. Said as information as
/// [`window_beside_taken`] is. (c3bench10 at 313 s warned of the buffer
/// 0x15e404720+388 under the window 0x15e400000+0x400000 made that frame
/// for an ask of 104 bytes at 0x15e40fda0.)
#[cold]
pub(crate) fn taken_beside_window(at: usize, len: usize, start: usize, bytes: usize, low: u64, high: u64) {
    let nth = TAKEN_BESIDE_WINDOWS.fetch_add(1, Relaxed) + 1;
    if nth <= SAID_EACH || nth.is_power_of_two() {
        let asked = if low < high { format!("{low:#x}..{high:#x}") } else { "nothing".to_owned() };
        tracing::info!(
            at = format_args!("{at:#x}"),
            len,
            window = format_args!("{start:#x}+{bytes:#x}"),
            asked = %asked,
            nth,
            frame = crate::frame::current(),
            // The title's creation of the buffer.
            chain = %crate::descriptor::host::title_frames(),
            "memory the GPU owns: a buffer is taken under a window of title memory outside buffers whose asks meet \
             none of it (the buffer answers for its bytes from now on)"
        );
    }
}

/// C3REGIONS (docs/topics/card-memory.md "Windows asked before a
/// take"): a buffer taken at `[at, at + len)` lies under the window
/// `[start, start + bytes)`, an ask of which met the buffer's bytes in the
/// frames whose lists may not have run yet (`crate::shadow::ASK_FLIGHT_FRAMES`),
/// or one the window's records can no longer rule out
/// ([`Refused::WindowBefore`]). Such a list reads the window's bytes there,
/// title memory from before the buffer, where the console reads the
/// buffer. `asks` gives the words naming those asks (range, frame, asker)
/// and `[from, to)`, what they span: made only for a line said (C3TAKES:
/// they look through the let-gos). Said as a warning, the first
/// [`SAID_EACH`] one by one with the frame, the title's creation of the
/// buffer and the buffers let go under the asks ([`gone_meeting`]), then
/// each that doubles the count.
#[cold]
pub(crate) fn taken_over_window(
    at: usize,
    len: usize,
    start: usize,
    bytes: usize,
    asks: impl FnOnce() -> (String, (usize, usize)),
) {
    let nth = REFUSED[Refused::WindowBefore as usize].fetch_add(1, Relaxed) + 1;
    if nth <= SAID_EACH || nth.is_power_of_two() {
        let (asks, (from, to)) = asks();
        tracing::warn!(
            at = format_args!("{at:#x}"),
            len,
            window = format_args!("{start:#x}+{bytes:#x}"),
            asks = %asks,
            nth,
            frame = crate::frame::current(),
            released = %gone_meeting(from, to),
            // The title's creation of the buffer.
            chain = %crate::descriptor::host::title_frames(),
            "memory the GPU owns: a buffer is taken under a window of title memory outside buffers asked for its \
             bytes in frames whose lists may not have run (they read title memory's bytes from before the buffer) \
             (the first 16 said, then each that doubles the count)"
        );
    }
}

/// C3REGIONS: buffers taken under a window of title memory outside
/// buffers whose asks met their bytes only in frames whose lists have run
/// (since the start).
pub(crate) static TAKEN_AFTER_ASKS: AtomicU64 = AtomicU64::new(0);

/// C3REGIONS (docs/topics/card-memory.md "Windows asked before a
/// take"): a buffer taken at `[at, at + len)` lies under the window
/// `[start, start + bytes)`, whose asks met its bytes only in frames whose
/// lists have run ([`TAKEN_AFTER_ASKS`]): what they read was the memory's
/// before the buffer (in play, a mirrored buffer let go there, read in the
/// frame of its release), the console read the same, and from now on asks
/// in the buffer find its copy (the take tells `crate::descriptor::stage`,
/// whose staged views are found again). `asks` gives the words naming them
/// and what they span, made only for a line said ([`taken_over_window`]);
/// `since` is the frames from the newest to the take. Said as
/// information, the first [`SAID_EACH`] one by one, then each that doubles
/// the count. (The play run of 2026-12-07, 185 s: the buffer
/// 0x15ceb1740+548 taken in frame 6350 under the window
/// 0x15cc00000+0x400000, asked for 0x15ceb18f0+0x8e in frame 6311, where the
/// mirrored buffer 0x15ceb18f0+0x8e was let go that frame.)
#[cold]
#[allow(clippy::too_many_arguments)]
pub(crate) fn taken_after_window_asks(
    at: usize,
    len: usize,
    start: usize,
    bytes: usize,
    asks: impl FnOnce() -> (String, (usize, usize)),
    since: u64,
) {
    let nth = TAKEN_AFTER_ASKS.fetch_add(1, Relaxed) + 1;
    if nth <= SAID_EACH || nth.is_power_of_two() {
        let (asks, (from, to)) = asks();
        tracing::info!(
            at = format_args!("{at:#x}"),
            len,
            window = format_args!("{start:#x}+{bytes:#x}"),
            asks = %asks,
            since,
            nth,
            frame = crate::frame::current(),
            released = %gone_meeting(from, to),
            chain = %crate::descriptor::host::title_frames(),
            "memory the GPU owns: a buffer is taken under a window of title memory outside buffers whose asks met \
             its bytes only in frames whose lists have run (they read the memory before the buffer; the buffer \
             answers for its bytes from now on)"
        );
    }
}

/// C3REGIONS: a title buffer of the write-combined or coherent heaps
/// the layer let go (its release, or a buffer registered over it), for the
/// lines of windows whose asks meet it ([`gone_meeting`]).
struct Gone {
    start: usize,
    end: usize,
    /// The frames it was registered and let go in.
    made: u64,
    gone: u64,
    /// The GPU owned it (`crate::wcheap`).
    taken: bool,
    /// C3TAKES: its number among all let-gos ([`let_gos`]), which
    /// orders it against window asks in the same frame.
    nth: u64,
}

/// C3TAKES (docs/topics/card-memory.md "Windows asked before a
/// take"): the [`Gone`] buffers so far, counted under [`GONE`]'s lock.
static LET_GOS: AtomicU64 = AtomicU64::new(0);

/// C3TAKES: how many buffers were let go so far ([`buffer_gone`]): an
/// ask made with this count came after every let-go numbered up to it.
pub(crate) fn let_gos() -> u64 {
    LET_GOS.load(Relaxed)
}

/// C3TAKES: of the let-gos up to number `gones`, the newest whose
/// buffer holds all of `[at, end)`.
fn let_go_holding(all: &std::collections::VecDeque<Gone>, at: usize, end: usize, gones: u64) -> Option<&Gone> {
    all.iter().rev().find(|g| g.nth <= gones && g.start <= at && end <= g.end)
}

/// C3TAKES: for a window ask of `[at, end)` made after `gones`
/// let-gos, the buffer let go before it that held it all (range, frame,
/// number): the ask read the memory of a buffer already gone.
pub(crate) fn asked_after_let_go(at: usize, end: usize, gones: u64) -> Option<String> {
    let all = GONE.lock().unwrap_or_else(|e| e.into_inner());
    let_go_holding(&all, at, end, gones)
        .map(|g| format!("after the let-go #{} of {:#x}+{:#x} in frame {}", g.nth, g.start, g.end - g.start, g.gone))
}

/// C3OPEN: the ranges of the let-gos kept, for many questions at once
/// ([`let_go_holding`] looks through all of them at each): in order of
/// their starts, each with the furthest end of those up to it.
pub(crate) struct LetGone(Vec<(usize, usize)>);

impl LetGone {
    /// The let-gos kept now. Copied under the lock that the title's
    /// releases take, into room made before it; put in order after it.
    pub(crate) fn now() -> LetGone {
        let mut ranges = Vec::with_capacity(GONE_KEPT);
        ranges.extend(GONE.lock().unwrap_or_else(|e| e.into_inner()).iter().map(|g| (g.start, g.end)));
        LetGone::of(ranges)
    }

    fn of(mut ranges: Vec<(usize, usize)>) -> LetGone {
        ranges.sort_unstable();
        let mut furthest = 0;
        for range in &mut ranges {
            furthest = furthest.max(range.1);
            range.1 = furthest;
        }
        LetGone(ranges)
    }

    /// Whether one of them held all of `[at, end)`.
    pub(crate) fn held(&self, at: usize, end: usize) -> bool {
        let begun = self.0.partition_point(|r| r.0 <= at);
        self.0[..begun].last().is_some_and(|r| end <= r.1)
    }
}

/// C3NORT errors71: whether a buffer let go before a window ask of
/// `[at, end)` made after `gones` let-gos in `frame` held all of it, let go
/// at most `crate::shadow::ASK_FLIGHT_FRAMES` frames before the ask
/// ([`asked_after_let_go`] without the words): a view of a buffer just gone.
/// (An ask long after the let-go may be of memory the title uses again
/// outside buffers: that stays in flight. c3nort70play's asks were in the
/// frame of their let-go.)
pub(crate) fn held_by_let_go(at: usize, end: usize, gones: u64, frame: u64) -> bool {
    let all = GONE.lock().unwrap_or_else(|e| e.into_inner());
    held_by_recent(&all, at, end, gones, frame)
}

/// [`held_by_let_go`] over the let-gos `all`.
fn held_by_recent(all: &std::collections::VecDeque<Gone>, at: usize, end: usize, gones: u64, frame: u64) -> bool {
    let_go_holding(all, at, end, gones).is_some_and(|g| frame.saturating_sub(g.gone) <= crate::shadow::ASK_FLIGHT_FRAMES)
}

/// C3NORT errors71: buffers taken under a window of title memory
/// outside buffers whose asks of its bytes in frames whose lists may not
/// have run were all of buffers let go before them (since the start).
pub(crate) static TAKEN_AFTER_GONE_ASKS: AtomicU64 = AtomicU64::new(0);

/// C3NORT errors71 (docs/topics/card-memory.md "Windows asked before a
/// take"): a buffer taken at `[at, at + len)` lies under the window
/// `[start, start + bytes)`, whose asks of its bytes in frames whose lists
/// may not have run each came after the let-go of a buffer that held all of
/// it, at most `crate::shadow::ASK_FLIGHT_FRAMES` frames after it
/// ([`held_by_let_go`], [`TAKEN_AFTER_GONE_ASKS`]): a view of a buffer already gone (in play a
/// heap slot that still holds it, picked by `crate::draw`'s heap pass), which
/// the title's lists do not read; a list that held the buffer before its
/// let-go reads the memory as the console does, from before the take, and
/// from the take on nothing copies title memory into the window there
/// (`crate::shadow` `Shadow::copy`). Said as information as
/// [`taken_after_window_asks`] is. (c3nort70play's two WARNs at 530 and 623 s:
/// heap picks, `draw.rs` `heap_pass`, in the frames of the let-gos, 2 and 6
/// frames before the take.)
#[cold]
#[allow(clippy::too_many_arguments)]
pub(crate) fn taken_after_gone_asks(
    at: usize,
    len: usize,
    start: usize,
    bytes: usize,
    asks: impl FnOnce() -> (String, (usize, usize)),
    since: u64,
) {
    let nth = TAKEN_AFTER_GONE_ASKS.fetch_add(1, Relaxed) + 1;
    if nth <= SAID_EACH || nth.is_power_of_two() {
        let (asks, (from, to)) = asks();
        tracing::info!(
            at = format_args!("{at:#x}"),
            len,
            window = format_args!("{start:#x}+{bytes:#x}"),
            asks = %asks,
            since,
            nth,
            frame = crate::frame::current(),
            released = %gone_meeting(from, to),
            chain = %crate::descriptor::host::title_frames(),
            "memory the GPU owns: a buffer is taken under a window of title memory outside buffers whose recent asks \
             of its bytes were of buffers already let go (views of gone buffers, which the title's lists do not read; \
             the buffer answers for its bytes from now on)"
        );
    }
}

/// The [`Gone`] buffers, newest last, at most [`GONE_KEPT`].
static GONE: std::sync::Mutex<std::collections::VecDeque<Gone>> =
    std::sync::Mutex::new(std::collections::VecDeque::new());
/// How many [`Gone`] buffers are kept.
const GONE_KEPT: usize = 16384;
/// The frame the newest buffer no longer kept was let go in (0: none
/// dropped): before it, [`gone_meeting`] cannot say.
static GONE_SINCE: AtomicU64 = AtomicU64::new(0);

/// C3REGIONS: the layer let go the title buffer `[start, end)`,
/// registered in frame `made` (`taken`: the GPU owned it). Kept only in
/// the write-combined and coherent heaps, where taken buffers and windows
/// over them lie.
pub(crate) fn buffer_gone(start: usize, end: usize, made: u64, taken: bool) {
    if end <= start || !(meets_wc_heap(start, end - start) || in_coherent(start, 0)) {
        return;
    }
    let gone = crate::frame::current();
    let mut all = GONE.lock().unwrap_or_else(|e| e.into_inner());
    if all.len() >= GONE_KEPT
        && let Some(old) = all.pop_front()
    {
        GONE_SINCE.store(old.gone, Relaxed);
    }
    let nth = LET_GOS.fetch_add(1, Relaxed) + 1;
    all.push_back(Gone { start, end, made, gone, taken, nth });
}

/// C3REGIONS: the buffers let go lately ([`buffer_gone`]) sharing a
/// byte with `[from, to)`, newest first (at most 6), each with its range,
/// the frames it was registered and let go in, and whether the GPU owned
/// it; else that none was since the oldest kept.
fn gone_meeting(from: usize, to: usize) -> String {
    let all = GONE.lock().unwrap_or_else(|e| e.into_inner());
    let met: Vec<String> = all
        .iter()
        .rev()
        .filter(|g| g.start < to && from < g.end)
        .take(6)
        .map(|g| {
            format!(
                "{:#x}+{:#x} registered in frame {}, let go in frame {} as #{}{}",
                g.start,
                g.end - g.start,
                g.made,
                g.gone,
                g.nth,
                if g.taken { " (taken)" } else { "" }
            )
        })
        .collect();
    if met.is_empty() {
        format!("none let go there since frame {}", GONE_SINCE.load(Relaxed))
    } else {
        met.join("; ")
    }
}

/// Reads of title memory inside taken buffers by the layer
/// (`crate::host::copy_mapped`, `read_into`): bytes the GPU no longer keeps
/// there, read all the same by a reader with no path to the card. Since the
/// start: reads, bytes; and per frame (taken by the frame lines).
pub(crate) static STALE: [AtomicU64; 4] = [const { AtomicU64::new(0) }; 4];

/// [`STALE`] by where in the layer the read was made.
static STALE_AT: std::sync::Mutex<Vec<(&'static std::panic::Location<'static>, u64, u64)>> =
    std::sync::Mutex::new(Vec::new());

/// A read of title memory `[at, at + len)` made at `from` met a taken
/// buffer ([`touches_taken`]): counted, and said as an error, a reader's
/// first [`SAID_EACH`] one by one with the buffers met and the frame: what
/// was read is not what the GPU holds, and whatever is made of it (a
/// buffer's copy on the card, a compare) is wrong from there on. (Said
/// once per reader as a warning, it stood unread at the second of the
/// upscaler's level change in three runs.)
#[cold]
pub(crate) fn stale_read(at: usize, len: usize, from: &'static std::panic::Location<'static>) {
    STALE[0].fetch_add(1, Relaxed);
    STALE[1].fetch_add(len as u64, Relaxed);
    STALE[2].fetch_add(1, Relaxed);
    STALE[3].fetch_add(len as u64, Relaxed);
    let nth = {
        let mut by = STALE_AT.lock().unwrap_or_else(|e| e.into_inner());
        match by.iter_mut().find(|e| std::ptr::eq(e.0, from)) {
            Some(e) => {
                e.1 += 1;
                e.2 += len as u64;
                e.1
            }
            None => {
                by.push((from, 1, len as u64));
                1
            }
        }
    };
    if nth <= SAID_EACH || nth.is_power_of_two() {
        tracing::error!(
            at = format_args!("{at:#x}"),
            len,
            reader = %from,
            nth,
            frame = crate::frame::current(),
            buffers = %taken_met(at, len),
            "title memory read inside a buffer the GPU owns: the bytes there are not what the GPU holds \
             (a reader's first 16 said, then each that doubles its count)"
        );
    }
}

/// The stale reads by reader since the start, most bytes first.
pub(crate) fn stale_readers() -> Vec<(String, u64, u64)> {
    let by = STALE_AT.lock().unwrap_or_else(|e| e.into_inner());
    let mut out: Vec<(String, u64, u64)> = by.iter().map(|e| (e.0.to_string(), e.1, e.2)).collect();
    out.sort_by(|a, b| b.2.cmp(&a.2));
    out
}

/// The console's protection bits in words.
fn words(flags: u64, protect: u32) -> String {
    let mut w = Vec::new();
    w.push(match flags & 3 {
        1 => "reached by the CPU only",
        2 => "reached by the GPU only",
        3 => "reached by both",
        _ => "reached by neither",
    });
    w.push(match protect & 0xff {
        1 => "CPU no access",
        2 => "CPU read-only",
        4 => "CPU read-write",
        _ => "CPU other",
    });
    for (bit, word) in [
        (0x400, "write-combined"),
        (0x800, "GPU no access"),
        (0x1000, "GPU read-only"),
        (0x2000, "GPU read-write"),
        (0x4000, "GPU execute"),
        (0x8000, "GPU execute-read"),
        (0x1_0000, "GPU execute-read-write"),
        (0x2_0000, "GPU coherent"),
        (0x4_0000, "GPU uncached"),
    ] {
        if protect & bit != 0 {
            w.push(word);
        }
    }
    w.join(", ")
}

/// Logs the counts per frame, the reservations with most bytes read first,
/// and once the whole table.
pub(crate) fn log(frames: f64) {
    let regions = REGIONS.read().unwrap_or_else(|e| e.into_inner());
    static TABLE: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    if TABLE.swap(regions.len(), Relaxed) != regions.len() {
        tracing::debug!("  the title's reservations: {} (an address belongs to the smallest that holds it)", regions.len());
        let mut all: Vec<&Region> = regions.iter().collect();
        all.sort_by_key(|r| (r.base, std::cmp::Reverse(r.len)));
        for r in all {
            tracing::debug!(
                "  reservation {:#x}+{:#x} ({:.1} MB): allocation type {:#x}, XMem flags {:#x}, protection {:#x} ({})",
                r.base,
                r.len,
                r.len as f64 / 1e6,
                r.kind,
                r.flags,
                r.protect,
                words(r.flags, r.protect),
            );
        }
    }
    let take = |c: &[AtomicU64; COUNTS]| -> [f64; COUNTS] { std::array::from_fn(|i| c[i].swap(0, Relaxed) as f64 / frames) };
    let mut rows: Vec<(String, [f64; COUNTS])> = regions
        .iter()
        .map(|r| {
            (
                format!("{:#x}+{:#x} (flags {:#x}, protection {:#x}: {})", r.base, r.len, r.flags, r.protect, words(r.flags, r.protect)),
                take(&r.counts),
            )
        })
        .collect();
    rows.push(("none (memory in no reservation)".to_string(), take(&OUTSIDE)));
    rows.retain(|(_, c)| c.iter().any(|&v| v > 0.0));
    rows.sort_by(|a, b| b.1[Count::AllRead as usize].total_cmp(&a.1[Count::AllRead as usize]));
    let sum = |i: Count| rows.iter().map(|(_, c)| c[i as usize]).sum::<f64>();
    tracing::debug!(
        "  title memory by the title's reservations, per frame: {:.0} refreshes of buffers' host copies asked about {:.1} MB \
         in {:.1} ms; {:.1} MB read into those copies in {:.0} reads; {:.1} MB read for any purpose in {:.0} reads; {:.1} MB \
         compared after submissions in {:.0} ranges, {:.2} MB of it written back (bytes are split at the reservations' \
         borders; a refresh's time and a range's written-back bytes go where it starts)",
        sum(Count::Refreshes),
        sum(Count::Asked) / 1e6,
        sum(Count::RefreshUs) / 1e3,
        sum(Count::Read) / 1e6,
        sum(Count::Reads),
        sum(Count::AllRead) / 1e6,
        sum(Count::AllReads),
        sum(Count::Compared) / 1e6,
        sum(Count::Compares),
        sum(Count::WrittenBack) / 1e6,
    );
    for (name, c) in rows {
        let v = |i: Count| c[i as usize];
        tracing::debug!(
            "  by reservation {name}: {:.0} refreshes asked about {:.1} MB in {:.1} ms; {:.2} MB read into copies in {:.0} \
             reads; {:.2} MB read for any purpose in {:.0} reads; {:.2} MB compared in {:.0} ranges, {:.3} MB written back",
            v(Count::Refreshes),
            v(Count::Asked) / 1e6,
            v(Count::RefreshUs) / 1e3,
            v(Count::Read) / 1e6,
            v(Count::Reads),
            v(Count::AllRead) / 1e6,
            v(Count::AllReads),
            v(Count::Compared) / 1e6,
            v(Count::Compares),
            v(Count::WrittenBack) / 1e6,
        );
        let given: f64 = (0..WHYS).map(|i| c[Count::Why as usize + i]).sum();
        if v(Count::Read) > 0.0 || v(Count::AskUs) > 0.0 {
            let whys: Vec<String> = (0..WHYS)
                .filter(|&i| c[Count::Why as usize + i] > 0.0)
                .map(|i| format!("{} {:.2} MB", WHY_WORDS[i], c[Count::Why as usize + i] / 1e6))
                .collect();
            tracing::debug!(
                "    its refreshes asked what was written for {:.1} ms; read into copies because: {}; no reason given {:.2} MB",
                v(Count::AskUs) / 1e3,
                if whys.is_empty() { "nothing".to_owned() } else { whys.join(", ") },
                (v(Count::Read) - given).max(0.0) / 1e6,
            );
        }
        if (Count::Kept as usize..=Count::Into as usize).any(|i| c[i] > 0.0) {
            tracing::debug!(
                "    owned by the GPU: {:.0} refreshes of its host copies not made ({:.1} MB asked); {:.0} ranges shaders \
                 may write not compared ({:.1} MB); {:.1} of the title's copies done on the card between host copies \
                 ({:.2} MB); {:.3} MB written into its title memory by copies done there",
                v(Count::Kept),
                v(Count::KeptBytes) / 1e6,
                v(Count::Unbacked),
                v(Count::UnbackedBytes) / 1e6,
                v(Count::OnCard),
                v(Count::OnCardBytes) / 1e6,
                v(Count::Into) / 1e6,
            );
        }
    }
    {
        let owned: Vec<(usize, usize)> =
            owned_map().iter().filter(|(_, v)| v.1 == Owner::Pool).map(|(&s, v)| (s, v.0 - s)).collect();
        let [copies, bytes, windows] = crate::shadow::owned_copies();
        let refused: Vec<String> = REFUSED
            .iter()
            .zip(REFUSED_WORDS)
            .filter(|(n, _)| n.load(Relaxed) > 0)
            .map(|(n, w)| format!("{} {w}", n.load(Relaxed)))
            .collect();
        let [taken, taken_bytes] = taken_now();
        tracing::debug!(
            "  memory the GPU owns: {} alias pool ranges ({}) and {taken} taken buffers of the write-combined heap \
             ({:.1} MB); {copies} host copies alive in the card's memory ({:.1} MB), {windows} of them windows \
             outside buffers; since the start: {}",
            owned.len(),
            owned.iter().map(|(b, n)| format!("{b:#x}+{n:#x}")).collect::<Vec<_>>().join(", "),
            taken_bytes as f64 / 1e6,
            bytes as f64 / 1e6,
            if refused.is_empty() { "nothing went through title memory".to_owned() } else { refused.join("; ") },
        );
        if ANY_TAKEN.load(Relaxed) || STALE[0].load(Relaxed) > 0 {
            let frame = [STALE[2].swap(0, Relaxed), STALE[3].swap(0, Relaxed)];
            let readers = stale_readers();
            tracing::debug!(
                "  memory the GPU owns, title memory read inside taken buffers by readers with no path to the card \
                 (stale bytes): per frame {:.1} reads, {:.3} MB; since the start {} reads, {:.2} MB; by reader: {}",
                frame[0] as f64 / frames,
                frame[1] as f64 / 1e6 / frames,
                STALE[0].load(Relaxed),
                STALE[1].load(Relaxed) as f64 / 1e6,
                if readers.is_empty() {
                    "none".to_owned()
                } else {
                    readers.iter().take(12).map(|(at, n, b)| format!("{at} {n} reads {:.2} MB", *b as f64 / 1e6)).collect::<Vec<_>>().join(", ")
                },
            );
        }
    }
}

/// C3ERRORS: larpplay3's two windows lay over taken buffers; the asks
/// they were made for met none.
#[cfg(test)]
mod c3errors_tests {
    use super::{take, touches_taken, untake};

    #[test]
    fn larpplay3_asks_meet_no_taken_buffer() {
        // The taken buffers the two error lines listed, and the asks.
        let buffers = [
            (0x1_65b1_bc00usize, 0x33_cc00usize),
            (0x1_65e5_8800, 0x17_7000),
            (0x1_65fd_b800, 0x8700),
            (0x1_65fe_9d20, 0x6000),
            (0x1_6e16_c280, 0x1c00),
            (0x1_6e16_de80, 0xe00),
            (0x1_6e16_ec80, 0x60_0000),
        ];
        for (start, len) in buffers {
            assert!(take(start, len));
        }
        // The windows meet them; the asks do not.
        assert!(touches_taken(0x1_65c0_0000, 0x40_0000));
        assert!(touches_taken(0x1_6e00_0000, 0x40_0000));
        assert!(!touches_taken(0x1_65fe_fe00, 124));
        assert!(!touches_taken(0x1_6e02_c280, 0x12_0000));
        // An ask that reaches into one does.
        assert!(touches_taken(0x1_65fe_fd00, 0x40));
        for (start, _) in buffers {
            assert!(untake(start));
        }
    }
}

/// C3NORT errors71: a host copy of title memory reads only the parts
/// outside taken buffers.
#[cfg(test)]
mod errors71_tests {
    use super::{outside_taken, take, touches_taken, untake};

    /// c3nort70play 116 s: the window's refresh read 0x15c7ea140+89644 over
    /// the seven taken buffers its ERROR listed.
    #[test]
    fn c3nort70plays_read_leaves_the_taken_buffers_out() {
        let buffers = [
            (0x1_5c7e_d780usize, 0x148usize),
            (0x1_5c7e_d9a0, 0xc4),
            (0x1_5c7e_dba0, 0x128),
            (0x1_5c7f_2a00, 0x4000),
            (0x1_5c7f_6a00, 0x4000),
            (0x1_5c7f_aa00, 0x1000),
            (0x1_5c7f_ba00, 0x1000),
        ];
        for (start, len) in buffers {
            assert!(take(start, len));
        }
        let (from, to) = (0x1_5c7e_a140usize, 0x1_5c7e_a140 + 89644);
        assert!(touches_taken(from, to - from), "the read met them");
        let parts = outside_taken(from, to);
        // Between the first three, after the third, after the last (the
        // four last touch one another).
        assert_eq!(
            parts,
            [
                (from, 0x1_5c7e_d780),
                (0x1_5c7e_d8c8, 0x1_5c7e_d9a0),
                (0x1_5c7e_da64, 0x1_5c7e_dba0),
                (0x1_5c7e_dcc8, 0x1_5c7f_2a00),
                (0x1_5c7f_ca00, to),
            ]
        );
        // The parts and the buffers add up to the read; no part meets one.
        let read: usize = parts.iter().map(|p| p.1 - p.0).sum();
        let taken: usize = buffers.iter().map(|b| b.1).sum();
        assert_eq!(read + taken, to - from);
        assert!(parts.iter().all(|&(a, b)| !touches_taken(a, b - a)));
        // Wholly outside: the range as it is; empty: nothing.
        assert_eq!(outside_taken(from, 0x1_5c7e_d780), [(from, 0x1_5c7e_d780)]);
        assert!(outside_taken(to, to).is_empty());
        for (start, _) in buffers {
            assert!(untake(start));
        }
    }

    /// c3nort70play 530 s: the ask 0x15c74e310+0x1de in frame 19290 came
    /// after the let-go #53006 of that range in frame 19290: held. Before
    /// the let-go, past it, or more than `ASK_FLIGHT_FRAMES` frames after
    /// it (memory the title may use again outside buffers): not.
    #[test]
    fn a_let_go_holds_only_asks_just_after_it() {
        use crate::shadow::ASK_FLIGHT_FRAMES;
        let (at, end) = (0x1_5c74_e310usize, 0x1_5c74_e310 + 0x1de);
        let gone = super::Gone { start: at, end, made: 19235, gone: 19290, taken: false, nth: 53_006 };
        let all: std::collections::VecDeque<super::Gone> = [gone].into_iter().collect();
        let held = |at, end, gones, frame| super::held_by_recent(&all, at, end, gones, frame);
        assert!(held(at, end, 53_006, 19290));
        assert!(held(at + 8, end - 8, 53_010, 19290 + ASK_FLIGHT_FRAMES));
        assert!(!held(at, end, 53_005, 19290), "asked before the let-go");
        assert!(!held(at, end + 1, 53_006, 19290), "past the buffer");
        assert!(!held(at, end, 53_006, 19291 + ASK_FLIGHT_FRAMES), "long after the let-go");
    }
}

/// C3TAKES: an ask is ordered against the let-gos by their numbers.
#[cfg(test)]
mod c3takes_tests {
    use super::{Gone, let_go_holding};

    /// c3ready1 475 s: the taken buffer 0x15e377eb0+0x184 let go in frame
    /// 21005, its whole range asked of the window that frame.
    #[test]
    fn an_ask_finds_the_buffer_let_go_before_it() {
        let gone = |start: usize, len: usize, nth: u64| Gone { start, end: start + len, made: 20553, gone: 21005, taken: true, nth };
        let all: std::collections::VecDeque<Gone> = [gone(0x15e3_77d00, 0x208, 7), gone(0x15e3_77eb0, 0x184, 9)].into();
        let (at, end) = (0x15e3_77eb0, 0x15e3_77eb0 + 0x184);
        // Asked after let-go 9: that buffer.
        assert_eq!(let_go_holding(&all, at, end, 9).map(|g| g.nth), Some(9));
        // Asked before it (8 let-gos seen): none held it.
        assert!(let_go_holding(&all, at, end, 8).is_none());
        // An ask reaching past the buffer is not held by it.
        assert!(let_go_holding(&all, at, end + 4, 9).is_none());
    }
}

/// C3OPEN: the let-gos' ranges answer many questions as a look
/// through all of them does.
#[cfg(test)]
mod c3open_tests {
    use super::LetGone;

    #[test]
    fn the_let_gos_ranges_answer_as_a_look_through_all() {
        // One inside another, two that meet, one twice, one apart.
        let ranges = [(0x100, 0x900), (0x200, 0x300), (0x900, 0xa00), (0x9f0, 0xb00), (0x200, 0x300), (0x1000, 0x1010)];
        let gone = LetGone::of(ranges.to_vec());
        for at in (0..0x1100usize).step_by(0x10) {
            for len in [1, 0x10, 0x11, 0x100, 0x700, 0x800, 0x801] {
                let end = at + len;
                let held = ranges.iter().any(|&(from, to)| from <= at && end <= to);
                assert_eq!(gone.held(at, end), held, "{at:#x}..{end:#x}");
            }
        }
        assert!(!LetGone::of(Vec::new()).held(0, 1));
    }
}
