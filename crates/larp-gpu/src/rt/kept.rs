// C3EHOOK. SPDX-License-Identifier: GPL-3.0-or-later
//! What a bottom level that is updated keeps from one update to the next (docs/topics/enginehook-ports.md): its
//! decoded indices (cut `rtkeep`, `crate::sixty::CUT_RTKEEP`, after EngineHook's `xdxr/static_indices.rs`,
//! GPL-3.0-or-later), and what its last update asked (cut `rtsame`, `crate::sixty::CUT_RTSAME`). At the end the count of
//! the updates whose corners no program reads (cut `rtsuncopy`, `crate::sixty::CUT_RTSUNCOPY`, which changes nothing).
//!
//! # The decoded indices
//!
//! The title gives the triangles of a model packed (format 53), and [`super::DECODE`] makes 16-bit indices of them for
//! the build. An update moves vertices alone: D3D12 wants its indices to be those of the build it updates, and the
//! title's updates copy the build's inputs whole and write new vertices into them (its 0x144ee1870 and 0x14503caa0).
//! So the indices are decoded once, into memory that stays with the structure ([`Kept`]), and every update after reads
//! them there: no read of the packed list's records, no look-up of its host copy, no pass.
//!
//! - **When it is kept**: at a full build that takes updates, and at an update that finds none, which decodes them all
//!   as before, into the memory that stays. So the structures that stand when the cut comes on have theirs after one
//!   update each, and that update costs what it did. Only with the cut `rtwaits`: its barrier names no buffer, and the
//!   memory here is shared by structures, some written and some read by one list.
//! - **When it is used**: the update names, for each packed geometry, the same list (its address), triangles and corner
//!   swap, which are all that [`super::DECODE`] is told, and the list holds the same bytes at its start ([`Key`]) and at
//!   three places further on ([`Further`]): four short reads find an address given to another model, and a list that was
//!   not whole yet. A list in a streamed piece that a program was declared to write is never kept (outside the pieces
//!   nobody asks: none is known there). What differs is decoded as before, counted (`idx_changed`), and the next update
//!   keeps the structure's anew.
//! - **How long**: a structure's record holds it, and so does a compacted or cloned copy's; it goes with the last. Every
//!   list whose passes write it or whose builds read it holds it too, until its reset ([`hold`]), which comes after the
//!   card has run it. Only then is the range another's.
//! - **Order on the card**: it is written once, by passes ahead of the build of the call that keeps it, and
//!   `Site::Inputs` stands behind them, before every build and pass that follows on the queue. Whatever reads it later is
//!   an update of the structure that build makes, or of its copy, and the title has that wait for the build already. No
//!   update reads it before the list that writes it has been sent ([`Kept::sent`]): until then it decodes its own, as
//!   before (`idx_waits`), so a list that is recorded and never run leaves no update without indices.
//! - **The check**: of some structures the indices of the title's bytes are decoded again on the CPU now and then and
//!   compared with those of the moment they were kept (`idx_differed`, which must be 0); of all, at every use, with
//!   `LARP_RT_SAME_CHECK=1`. The update that finds a difference decodes that list for itself. What the card holds is
//!   compared in the tests.
//!
//! # The last update
//!
//! Some 330 structures are updated a frame, most of them bending trees, and each asks what it asked the frame before but
//! for where its vertices are. Everything else then follows from the last update ([`Memo`]): the host's sizes, the place,
//! the record. Only with the cut `rtread`, whose reads and place it goes on from.
//!
//! - **What is compared**: the title's descriptions, all their bytes, read in one read, but for the address of the
//!   vertices and that of the transform, of each of which only whether there is one is compared ([`fixed`]; the host's
//!   sizes ask no more of an address). Two updates in a row have to be alike before anything is kept, so that a
//!   structure that changes each time costs no memory.
//! - **What is not kept**: anything an address leads to. The vertices, the indices and the transform's 48 bytes are
//!   looked up and read as before, with the holds, refreshes and barriers that hang on them (the title copies the
//!   inputs, transforms too, into a ring for each update: one address has other bytes a few frames later). So a heap that
//!   moves changes nothing here.
//! - **What it saves**: the sizes' look-up, a lock or two of the map and six or seven searches in it, and the record made
//!   anew: the standing one takes what moves (the slot of its compacted size) under one lock.
//! - **How long**: the record holds it, and an update alone hands it on: a full build, a rehydrate and a copy make a
//!   record without it, and a record that is another by the time the call is recorded is told by it ([`Same::is_of`]).
//! - **The check**: now and then, and always with `LARP_RT_SAME_CHECK=1`, an update that could go the short way goes the
//!   long one, and the sizes and the record it comes to are compared with those the short way would have left
//!   (`same_differed`, which must be 0).
//!
//! # Whose corners are read
//!
//! Each update copies its triangles' corners for the few programs that read them ([`READ_CORNERS`]), also for a
//! structure that stands in the sun's scene alone, whose rays read none. To leave those copies out is not safe, so the
//! cut only counts them ([`tops`]): a structure that is not updated in a frame (the title holds some over frames; one
//! whose update the layer refuses stays as it was) can come before the camera in it, and by then the vertices its copy
//! was to be made of lie in memory that is another's. `held_read` counts those that would have wanted it.

use std::cell::Cell;
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, Mutex, OnceLock};

use windows::Win32::Graphics::Direct3D12::{
    D3D12_RAYTRACING_ACCELERATION_STRUCTURE_PREBUILD_INFO as Sizes, D3D12_RESOURCE_STATE_UNORDERED_ACCESS, ID3D12Resource,
};

use super::reads::{self, N, mixed};
use super::{Job, Pass, Runs, Structure};
use crate::host::HostList;
use crate::pieces::Reader;
use crate::sixty::{CUT_RTKEEP, CUT_RTSAME, CUT_RTSUNCOPY, CUT_RTWAITS, cut};
use crate::sparse::Span;

/// Whether indices are kept now (the module's notes).
fn on() -> bool {
    cut(CUT_RTKEEP) && cut(CUT_RTWAITS)
}

// ---- what is kept ----

/// The bytes of a [`Key`]'s `head`.
const HEAD: u64 = size_of::<[u32; 8]>() as u64;

/// What a geometry's decoded indices follow from.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) struct Key {
    /// The title's address of the packed list.
    list: u64,
    triangles: u32,
    swap: bool,
    /// The list's first bytes: its header (the block records' and the triangles' counts), its first block record and the
    /// dword behind it.
    head: [u32; 8],
    /// Where its bytes are read now (a piece's in its copy): not compared.
    from: u64,
}

impl Key {
    /// `None`: the list is not to be kept, as a program was declared to write it or it cannot be read.
    fn of(list: u64, triangles: u32, swap: bool) -> Option<Key> {
        let from = crate::pieces::readable_unwritten(list, HEAD, Reader::PackedIndices)?;
        Some(Key { list, triangles, swap, head: super::read::<[u32; 8]>(from)?, from })
    }

    fn is(&self, other: &Key) -> bool {
        (self.list, self.triangles, self.swap, self.head) == (other.list, other.triangles, other.swap, other.head)
    }
}

/// What stands further on in a list whose indices are kept, and where: in the middle of its triangles, at their end with
/// the first indices behind them, and at the first indices of the block whose indices lie last.
struct Further {
    at: [u64; 3],
    words: [[u32; 8]; 3],
}

impl Further {
    /// `None`: the list cannot be read there, and its key alone tells it.
    fn of(key: &Key) -> Option<Further> {
        let (blocks, triangles) = (u64::from(key.head[0] & 0x1_FFFF), u64::from(key.head[1]));
        let first = 12 + 16 * blocks;
        // (What `crate::bvh::packed_indices` gives ends 256 + 4 bytes behind that block's first index.)
        let last = crate::bvh::packed_indices(key.list).checked_sub(260)?;
        let at = [first + 4 * (triangles / 2), (first + 4 * triangles).saturating_sub(16), last];
        Some(Further { at, words: Further::words(key.from, at)? })
    }

    fn words(from: u64, at: [u64; 3]) -> Option<[[u32; 8]; 3]> {
        let [middle, end, last] = at.map(|at| super::read::<[u32; 8]>(from + at));
        Some([middle?, end?, last?])
    }

    fn stands(&self, key: &Key) -> bool {
        Further::words(key.from, self.at) == Some(self.words)
    }
}

/// Where one geometry's indices are.
struct Slot {
    /// Its number in the structure; the slots are in this order.
    geometry: usize,
    key: Key,
    further: Option<Further>,
    /// The card address, on 256 bytes.
    gpu: u64,
}

/// The decoded indices of a structure's packed geometries: a range of a [`Chunk`], free again when its last holder
/// drops it (the module's notes).
pub(super) struct Kept {
    chunk: u64,
    at: u64,
    len: u64,
    slots: Box<[Slot]>,
    /// Of a structure that is checked: what [`folded`] made of each slot's list then.
    sums: Option<Box<[Option<u64>]>>,
    /// The list whose passes write it has been sent ([`hold`]); the updates that decoded their own until then.
    sent: AtomicBool,
    waited: AtomicU32,
}

/// The size of a [`Chunk`]; indices over half of it have one of their own, as the prebuilt structures' slabs.
const CHUNK: u64 = 4 << 20;
const OWN: u64 = CHUNK / 2;
/// The chunks' bytes at most: past them a structure's indices are decoded for each update, as before (`idx_full`).
/// Not measured: 0.9 to 1.1 million vertices are bent a frame (c3fpsnewday2, c3fpsnewnight), some 13 MB of indices.
const MOST: u64 = 128 << 20;

/// A buffer that kept indices lie in, several structures' to it.
struct Chunk {
    resource: ID3D12Resource,
    gpu: u64,
    len: u64,
    free: Runs,
    /// Bytes taken.
    used: u64,
}

/// The chunks in the order they were made, which is the order a range is looked for in. Its lock comes after
/// `super::MAP`'s (a record dropped under that gives its range back here), and takes none of that module.
struct Chunks {
    by_id: BTreeMap<u64, Chunk>,
    next: u64,
    /// The chunks' bytes; those taken; the structures they are of.
    bytes: u64,
    used: u64,
    structures: u64,
}

static CHUNKS: Mutex<Chunks> = Mutex::new(Chunks { by_id: BTreeMap::new(), next: 0, bytes: 0, used: 0, structures: 0 });

fn chunks() -> std::sync::MutexGuard<'static, Chunks> {
    CHUNKS.lock().unwrap_or_else(|e| e.into_inner())
}

impl Chunks {
    /// `len` bytes of chunk `id`, if it has them: its number, the place in it, the card address.
    fn give(&mut self, id: u64, len: u64) -> Option<(u64, u64, u64)> {
        let b = self.by_id.get_mut(&id)?;
        let at = b.free.take(len)?;
        b.used += len;
        self.used += len;
        self.structures += 1;
        Some((id, at, b.gpu + at))
    }
}

/// `len` bytes of a chunk, as [`Chunks::give`] has them; `None` where there is no room (counted).
fn placed(len: u64) -> Option<(u64, u64, u64)> {
    let whole = if len > OWN { len } else { CHUNK };
    {
        let mut c = chunks();
        let there = c.by_id.iter().filter(|_| len <= OWN).find(|(_, b)| b.free.fits(len)).map(|(&id, _)| id);
        if let Some(found) = there.and_then(|id| c.give(id, len)) {
            return Some(found);
        }
        if c.bytes + whole > MOST {
            COUNTS[FULL].fetch_add(1, Relaxed);
            return None;
        }
        c.bytes += whole;
    }
    // (Made with the lock let go, which whoever drops a record wants, with `super::MAP`'s held.)
    let Some(resource) = super::buffer(whole, D3D12_RESOURCE_STATE_UNORDERED_ACCESS, "ray tracing kept indices") else {
        chunks().bytes -= whole;
        COUNTS[FULL].fetch_add(1, Relaxed);
        return None;
    };
    crate::host::name(&resource, || "host ray tracing: kept indices".into());
    // SAFETY: a live buffer.
    let gpu = unsafe { resource.GetGPUVirtualAddress() };
    let mut c = chunks();
    let id = c.next;
    c.next += 1;
    c.by_id.insert(id, Chunk { resource, gpu, len: whole, free: Runs::new(whole), used: 0 });
    c.give(id, len)
}

impl Kept {
    /// Room for the indices of the geometries `wanted` names (in their order); `checked`: their lists are decoded on
    /// the CPU for the check ([`Asked::find`]). `None` where there is none (counted).
    fn take(wanted: impl Iterator<Item = (usize, Key)>, checked: bool) -> Option<Kept> {
        // (The room first: where there is none, the lists are not read for nothing at each update.)
        let wanted: Vec<(usize, Key)> = wanted.collect();
        let len = wanted.iter().map(|(_, key)| super::decoded_indices(key.triangles)).sum::<u64>().max(256);
        let (chunk, at, mut next) = placed(len)?;
        let slots: Box<[Slot]> = wanted
            .into_iter()
            .map(|(geometry, key)| {
                let gpu = next;
                next += super::decoded_indices(key.triangles);
                Slot { geometry, further: Further::of(&key), key, gpu }
            })
            .collect();
        let sums = checked.then(|| slots.iter().map(|s| folded(&s.key)).collect());
        Some(Kept { chunk, at, len, slots, sums, sent: AtomicBool::new(false), waited: AtomicU32::new(0) })
    }
}

impl Drop for Kept {
    fn drop(&mut self) {
        let emptied = {
            let mut c = chunks();
            c.used -= self.len;
            c.structures -= 1;
            let empty = c.by_id.get_mut(&self.chunk).is_some_and(|b| {
                b.free.give(self.at, self.len);
                b.used -= self.len;
                b.used == 0
            });
            // (One that is empty stays for the next.)
            let common = |b: &Chunk| b.len == CHUNK && b.used == 0;
            let goes = empty && (self.len > OWN || c.by_id.values().filter(|b| common(b)).count() > 1);
            let emptied = if goes { c.by_id.remove(&self.chunk) } else { None };
            c.bytes -= emptied.as_ref().map_or(0, |b| b.len);
            emptied
        };
        // (With the lock let go.)
        if let Some(chunk) = emptied {
            crate::host::retire(chunk.resource);
        }
    }
}

// ---- a call's side ----

/// What a job asks of the kept indices ([`super::job`]) and what it found.
#[derive(Default)]
pub(super) struct Asked {
    /// The structure takes updates and indices are kept now.
    on: bool,
    /// What its geometries read: an update's from the structure's record, then what [`decode`] kept.
    from: Option<Arc<Kept>>,
    /// A geometry's indices are not those kept: the record keeps none.
    changed: bool,
    /// Geometries whose indices were found.
    found: u32,
    /// Whether what is found is held against the title's bytes, once it is decided.
    check: Option<bool>,
    /// Without `from`: what each of [`Job`]'s `decodes` is of, in their order.
    keys: Vec<Option<Key>>,
    /// What the record keeps and this update does not read yet ([`Kept::sent`]).
    stays: Option<Arc<Kept>>,
}

/// The updates that wait for the list that writes a structure's indices to be sent; then it is taken for one that is
/// not, and the next update keeps them anew.
const WAITS: u32 = 64;

/// Of a job for the structure at `dest` with the title's build `flags`: what it asks of the indices kept with it and of
/// its last update, from one look at its record. `once`: the call's descriptions are read whole (the cut `rtread`);
/// `rehydrate`: it is built in full from a blob, which keeps nothing.
pub(super) fn asked(dest: u64, top: bool, flags: u32, once: bool, rehydrate: bool) -> (Asked, Same) {
    if rehydrate {
        return Default::default();
    }
    let update = !top && flags & 0x20 != 0;
    let (keeps, same) = (!top && flags & 0x1 != 0 && on(), update && once && cut(CUT_RTSAME));
    let (kept, same) = if update && (keeps || same) {
        let m = super::map();
        let s = m.as_ref().and_then(|m| m.get(&dest)).filter(|s| !s.top && s.updatable);
        let kept = s.filter(|_| keeps).and_then(|s| s.kept.clone());
        (kept, if same { Same::over(dest, s) } else { Same::default() })
    } else {
        (None, Same::default())
    };
    (if keeps { Asked::over(kept) } else { Asked::default() }, same)
}

impl Asked {
    /// Of a job for a structure that takes updates, whose record has `kept` (`None` for a full build, which keeps its
    /// own).
    fn over(kept: Option<Arc<Kept>>) -> Asked {
        match kept {
            Some(kept) if !kept.sent.load(Relaxed) => {
                COUNTS[WAITING].fetch_add(1, Relaxed);
                let late = kept.waited.fetch_add(1, Relaxed) >= WAITS;
                Asked { stays: if late { None } else { Some(kept) }, ..Asked::default() }
            }
            from => Asked { on: true, from, ..Asked::default() },
        }
    }

    /// The key of a geometry's packed list, where one is asked for.
    pub(super) fn key(&self, list: u64, triangles: u32, swap: bool) -> Option<Key> {
        if self.on { Key::of(list, triangles, swap) } else { None }
    }

    /// The card address of geometry `g`'s indices, if the structure keeps them for `key`. Now and then what the title's
    /// bytes make now is compared first; where they differ, the record keeps nothing and this update decodes its own.
    pub(super) fn find(&mut self, g: usize, key: Option<&Key>) -> Option<u64> {
        let from = self.from.as_ref()?;
        let n = from.slots.binary_search_by_key(&g, |s| s.geometry).ok();
        match (n.map(|n| &from.slots[n]), key) {
            (Some(slot), Some(key)) if slot.key.is(key) && slot.further.as_ref().is_none_or(|f| f.stands(key)) => {
                let sum = from.sums.as_ref().zip(n).and_then(|(sums, n)| sums[n]);
                if *self.check.get_or_insert_with(|| from.sums.is_some() && this_use())
                    && sum.is_some_and(|then| differs(key, then))
                {
                    self.changed = true;
                    return None;
                }
                self.found += 1;
                Some(slot.gpu)
            }
            // (one that was not kept at the build, and is not to be)
            (None, None) => None,
            _ => {
                self.changed = true;
                None
            }
        }
    }

    /// The next of the job's `decodes` is of `key`.
    pub(super) fn decoding(&mut self, key: Option<Key>) {
        if self.on && self.from.is_none() {
            self.keys.push(key);
        }
    }

    /// What the structure's record is to keep of a build recorded now.
    pub(super) fn stands(&mut self) -> Option<Arc<Kept>> {
        let changed = self.changed;
        self.from.take().filter(|_| !changed).or_else(|| self.stays.take())
    }
}

/// Decodes the packed indices of `job`'s geometries into memory that stays with its structure, and takes them out of
/// its `decodes`; those with no key, and all where there is no room, stay there for the call's own buffer. Whether a
/// pass (`pass`: [`super::DECODE`]) was recorded.
pub(super) fn decode(pass: &Pass, l: &HostList, job: &mut Job) -> bool {
    let Job { decodes, geometries, kept: asked, .. } = job;
    let keys = std::mem::take(&mut asked.keys);
    if keys.len() != decodes.len() || keys.iter().all(Option::is_none) {
        return false;
    }
    static KEEPS: AtomicU64 = AtomicU64::new(0);
    let n = KEEPS.fetch_add(1, Relaxed);
    let checked = n < WATCHED_FIRST || n.is_multiple_of(WATCHED_EACH) || all_checked();
    let wanted = decodes.iter().zip(&keys).filter_map(|(d, key)| key.map(|key| (d.0, key)));
    let Some(kept) = Kept::take(wanted, checked) else { return false };
    pass.bind(l);
    let (mut keys, mut slots) = (keys.iter(), kept.slots.iter());
    decodes.retain(|&(g, source, triangles, swap)| {
        if keys.next().is_none_or(Option::is_none) {
            return true;
        }
        let Some(slot) = slots.next() else { return true };
        super::decode_list(l, source, triangles, swap, slot.gpu);
        geometries[g].Anonymous.Triangles.IndexBuffer = slot.gpu;
        false
    });
    asked.from = Some(Arc::new(kept));
    true
}

/// `l` holds the kept indices `jobs` read until it is reset, in one hold: whatever becomes of the jobs and of the
/// records, nothing else is written there before the card has run it. Those it writes are updates' to read once it is
/// sent.
pub(super) fn hold(l: &HostList, jobs: &[Job]) {
    let held: Vec<Arc<Kept>> = jobs.iter().filter_map(|j| j.kept.from.clone()).collect();
    if held.is_empty() {
        return;
    }
    // (What a record gave has been sent: the others are this call's.)
    let written: Vec<Arc<Kept>> = held.iter().filter(|k| !k.sent.load(Relaxed)).cloned().collect();
    if !written.is_empty() {
        l.defer_host(move || written.iter().for_each(|k| k.sent.store(true, Relaxed)));
    }
    l.hold(Box::new(held));
}

// ---- the check ----

/// The first structures that keep their indices are checked, then one of so many.
const WATCHED_FIRST: u64 = 32;
const WATCHED_EACH: u64 = 64;
/// Their first uses are, then one of so many: with some 40 of them updated a frame under one check a frame, of a few
/// thousand triangles.
const CHECKED_FIRST: u64 = 64;
const CHECKED_EACH: u64 = 64;
/// A longer list is not read for the check.
const LONGEST: u64 = 16 << 20;

/// `LARP_RT_SAME_CHECK=1`: the indices of every structure that keeps them are checked at every use, and every update that
/// could go the short way is.
fn all_checked() -> bool {
    static ALL: OnceLock<bool> = OnceLock::new();
    *ALL.get_or_init(|| std::env::var_os("LARP_RT_SAME_CHECK").is_some_and(|v| v == "1"))
}

/// Whether this use of kept indices is checked.
fn this_use() -> bool {
    static USES: AtomicU64 = AtomicU64::new(0);
    let n = USES.fetch_add(1, Relaxed);
    n < CHECKED_FIRST || n.is_multiple_of(CHECKED_EACH) || all_checked()
}

/// Whether the title's bytes make other indices of `key`'s list now than `then`, when they were kept.
fn differs(key: &Key, then: u64) -> bool {
    let Some(now) = folded(key) else { return false };
    COUNTS[CHECKED].fetch_add(1, Relaxed);
    if then == now {
        return false;
    }
    COUNTS[DIFFERED].fetch_add(1, Relaxed);
    static SAID: std::sync::Once = std::sync::Once::new();
    SAID.call_once(|| {
        tracing::warn!(
            list = format_args!("{:#x}", key.list),
            triangles = key.triangles,
            "host ray tracing: a packed index list changed under a structure that keeps its indices, where its key does \
             not look; it is decoded again (said once, counted in idx_differed)"
        );
    });
    true
}

thread_local! {
    /// The bytes of the list being checked; their memory is used again.
    static BYTES: Cell<Vec<u8>> = const { Cell::new(Vec::new()) };
}

/// The indices the title's bytes make of `key`'s list now, folded into one number.
fn folded(key: &Key) -> Option<u64> {
    let len = crate::bvh::packed_indices(key.list);
    let from = crate::pieces::readable_unwritten(key.list, len, Reader::PackedIndices)?;
    if len == 0 || len > LONGEST {
        return None;
    }
    let mut bytes = BYTES.take();
    bytes.clear();
    bytes.resize(len as usize, 0);
    let read = crate::host::read_into(from as *const u8, &mut bytes);
    let mut sum = 0;
    if read {
        indices(&bytes, key.triangles, key.swap, |w| sum = mixed(sum, u64::from(w)));
    }
    BYTES.set(bytes);
    read.then_some(sum)
}

/// [`super::DECODE`] on the CPU: the dwords it writes for the packed list in `bytes`, given to `out` in their order.
/// Past the end of `bytes` it reads 0.
fn indices(bytes: &[u8], triangles: u32, swap: bool, mut out: impl FnMut(u32)) {
    let dword = |at: u64| {
        let at = at as usize;
        bytes.get(at..at + 4).map_or(0, |b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    };
    let half = |at: u64| {
        let at = at as usize;
        bytes.get(at..at + 2).map_or(0, |b| u32::from(u16::from_le_bytes([b[0], b[1]])))
    };
    let (triangles, words) = (u64::from(triangles), u64::from(dword(4)));
    let first = 12 + 16 * u64::from(dword(0) & 0x1_FFFF);
    let corners = |t: u64| -> [u32; 3] {
        if t >= triangles || t >= words {
            return [0; 3];
        }
        let triangle = dword(first + 4 * t);
        let record = 12 + 16 * u64::from(triangle >> 21);
        let base = (((dword(record) >> 14) & 1) << 16) | (dword(record + 4) & 0xFFFF);
        let at = first + 4 * words;
        let mut c = [triangle & 0x7F, (triangle >> 7) & 0x7F, (triangle >> 14) & 0x7F];
        if swap {
            c.swap(0, 2);
        }
        c.map(|c| half(at + 2 * u64::from(base + c)))
    };
    for pair in 0..triangles.div_ceil(2) {
        let (a, b) = (corners(2 * pair), corners(2 * pair + 1));
        out(a[0] | (a[1] << 16));
        out(a[2] | (b[0] << 16));
        out(b[1] | (b[2] << 16));
    }
}

// ---- the last update ----

/// A geometry description of the title's.
type Words = [u32; 14];

/// An update of more geometries is not held against the last.
const MOST_SAME: u32 = 64;

/// A description without what an update may change and be the last one again: of the vertices' address and the
/// transform's only whether there is one stays.
fn fixed(w: &Words) -> Words {
    let mut w = *w;
    for at in [2, 10] {
        (w[at], w[at + 1]) = (u32::from((w[at] | w[at + 1]) != 0), 0);
    }
    w
}

/// The build flags and descriptions of an update in one number, but for what may change.
fn summed(flags: u32, words: &[Words]) -> u64 {
    words.iter().flat_map(fixed).fold(u64::from(flags), |sum, w| mixed(sum, u64::from(w)))
}

/// What two updates of a structure in a row asked, and what the host answered.
pub(super) struct Memo {
    flags: u32,
    /// The descriptions ([`fixed`]).
    words: Box<[Words]>,
    /// The host's sizes of them (`super::size_job`).
    sizes: Sizes,
}

impl Memo {
    fn is(&self, flags: u32, words: &[Words]) -> bool {
        self.flags == flags
            && self.words.len() == words.len()
            && self.words.iter().zip(words).all(|(was, now)| *was == fixed(now))
    }
}

/// What a structure's record remembers of its newest update, for the next.
#[derive(Clone, Default)]
pub(super) enum Last {
    /// Nothing: it was built or copied last, or the cut was off.
    #[default]
    None,
    /// What the update asked ([`summed`]): it was not what the one before it did.
    Once(u64),
    Kept(Arc<Memo>),
}

/// An update's side of it (`super::job`): nothing for any other build, and with the cut off.
#[derive(Default)]
pub(super) struct Same {
    on: bool,
    /// Of the structure's record: what it remembers, and where the structure lies (buffer, span, size;
    /// `super::Structure::place`).
    last: Last,
    place: Option<(ID3D12Resource, Option<Arc<Span>>, u64)>,
    /// The update is the last one again; it goes the long way for the check.
    again: Option<Arc<Memo>>,
    checked: bool,
    /// The second in a row that asks the same: its descriptions, until there are sizes to them.
    learnt: Option<Box<[Words]>>,
    /// What the record is to remember of this one.
    next: Last,
}

thread_local! {
    /// The descriptions of the update being read; their memory is used again.
    static WORDS: Cell<Vec<Words>> = const { Cell::new(Vec::new()) };
}

impl Same {
    /// Of an update of the structure at `dest`; `s`: its record, if it has one that takes updates.
    fn over(dest: u64, s: Option<&Structure>) -> Same {
        SAME[ASKED].fetch_add(1, Relaxed);
        let Some(s) = s else { return Same { on: true, ..Same::default() } };
        let Some((block, span)) = s.place(dest, s.size) else {
            SAME[RECORD].fetch_add(1, Relaxed);
            return Same::default();
        };
        Same { on: true, last: s.last.clone(), place: Some((block, span, s.size)), ..Same::default() }
    }

    /// The update's `count` descriptions at `at` in one read, held against the last update's; none where they are to be
    /// read one by one. They go back to [`words_read`].
    pub(super) fn words(&mut self, flags: u32, at: u64, count: u32) -> Vec<Words> {
        if !self.on {
            return Vec::new();
        }
        let mut words = WORDS.take();
        words.clear();
        words.resize(if count <= MOST_SAME { count as usize } else { 0 }, [0; 14]);
        // SAFETY: plain data of that many bytes.
        let bytes = unsafe { std::slice::from_raw_parts_mut(words.as_mut_ptr().cast::<u8>(), size_of::<Words>() * words.len()) };
        if bytes.is_empty() || !super::read_to(at, bytes) {
            WORDS.set(words);
            SAME[UNREAD].fetch_add(1, Relaxed);
            *self = Same::default();
            return Vec::new();
        }
        reads::add(N::Whole, 1);
        self.meet(flags, &words);
        words
    }

    /// Holds the update's descriptions against what the record remembers.
    fn meet(&mut self, flags: u32, words: &[Words]) {
        self.next = match std::mem::take(&mut self.last) {
            Last::Kept(memo) if memo.is(flags, words) => {
                static USES: AtomicU64 = AtomicU64::new(0);
                let n = USES.fetch_add(1, Relaxed);
                self.checked = n < CHECKED_FIRST || n.is_multiple_of(CHECKED_EACH) || all_checked();
                self.again = Some(memo.clone());
                Last::Kept(memo)
            }
            last => {
                let sum = summed(flags, words);
                let alike = matches!(last, Last::Once(was) if was == sum);
                if alike {
                    self.learnt = Some(words.iter().map(fixed).collect());
                }
                SAME[if alike || matches!(last, Last::None) { NEW } else { OTHER }].fetch_add(1, Relaxed);
                Last::Once(sum)
            }
        };
    }

    /// The host's sizes, of an update that is the last one again (and is not checked).
    pub(super) fn sizes(&self) -> Option<Sizes> {
        self.again.as_ref().filter(|_| !self.checked).map(|memo| memo.sizes)
    }

    /// The host was asked for the `sizes` of the update with the build `flags`.
    pub(super) fn sized(&mut self, flags: u32, sizes: Sizes) {
        if let Some(words) = self.learnt.take() {
            self.next = Last::Kept(Arc::new(Memo { flags, words, sizes }));
        }
        let Some(kept) = self.again.as_ref().map(|memo| memo.sizes) else { return };
        SAME[BESIDE].fetch_add(1, Relaxed);
        if kept != sizes {
            self.differs("the host's sizes");
        }
    }

    /// Where the structure of such an update lies, and its size.
    pub(super) fn place(&mut self) -> Option<(ID3D12Resource, Option<Arc<Span>>, u64)> {
        self.place.take().filter(|_| self.again.is_some() && !self.checked)
    }

    /// The update is the last one again.
    pub(super) fn again(&self) -> bool {
        self.again.is_some()
    }

    /// It goes the long way, and what it comes to is compared.
    pub(super) fn checked(&self) -> bool {
        self.checked
    }

    /// Whether `last`, of the record as it is now, is what the update was held against: no other build has made that
    /// record since.
    pub(super) fn is_of(&self, last: &Last) -> bool {
        matches!((&self.again, last), (Some(memo), Last::Kept(of)) if Arc::ptr_eq(memo, of))
    }

    /// What the record of the update is to remember.
    pub(super) fn stands(&mut self) -> Last {
        std::mem::take(&mut self.next)
    }

    /// The long way came to another `what` than the short one would have: it stands, and nothing is remembered.
    pub(super) fn differs(&mut self, what: &str) {
        SAME[UNLIKE].fetch_add(1, Relaxed);
        (self.again, self.next) = (None, Last::None);
        static SAID: std::sync::Once = std::sync::Once::new();
        SAID.call_once(|| {
            tracing::warn!(
                what,
                "host ray tracing: an update that asks what the last one did came to something else than was kept of that; \
                 what it came to is used (said once, counted in same_differed)"
            );
        });
    }
}

/// The update's descriptions ([`Same::words`]) are read.
pub(super) fn words_read(words: Vec<Words>) {
    if words.capacity() > 0 {
        WORDS.set(words);
    }
}

/// An update that is the last one again is recorded: `in_place`, or like any other, as its record or scratch is not what
/// it was.
pub(super) fn recorded(in_place: bool) {
    SAME[if in_place { SHORT } else { RECORD }].fetch_add(1, Relaxed);
}

/// Since the last line: updates held against the last one's; of these those that went the short way, those that went the
/// long way to be checked, those whose structure remembered nothing yet, those that asked something else, those whose
/// record or scratch was not as it was, those whose descriptions were not read in one; and the checks that came to
/// something else. The parts add up to the first but for updates refused on the way (`same_left`).
const ASKED: usize = 0;
const SHORT: usize = 1;
const BESIDE: usize = 2;
const NEW: usize = 3;
const OTHER: usize = 4;
const RECORD: usize = 5;
const UNREAD: usize = 6;
const UNLIKE: usize = 7;
static SAME: [AtomicU64; 8] = [const { AtomicU64::new(0) }; 8];

/// The part of the line about these: a frame, but for what differed.
fn same_said(frames: f64) -> String {
    let n = SAME.each_ref().map(|c| c.swap(0, Relaxed));
    let a_frame = |n: u64| n as f64 / frames;
    let not: u64 = n[NEW..=UNREAD].iter().sum();
    format!(
        "same: rtsame={} same_asked={:.1} same={:.1} same_checked={:.2} same_not={:.1} same_new={:.1} same_changed={:.1} \
         same_record={:.2} same_unread={:.2} same_left={:.2} same_differed={}",
        u8::from(cut(CUT_RTSAME)),
        a_frame(n[ASKED]),
        a_frame(n[SHORT]),
        a_frame(n[BESIDE]),
        a_frame(not),
        a_frame(n[NEW]),
        a_frame(n[OTHER]),
        a_frame(n[RECORD]),
        a_frame(n[UNREAD]),
        // (below 0 where the line falls into a call)
        a_frame(n[ASKED]) - a_frame(n[SHORT] + n[BESIDE] + not),
        n[UNLIKE],
    )
}

// ---- whose corners are read ----

/// The programs that read corners, by hash, and the structure views they read them of: the replacements whose `.views`
/// file says `positions` (a test compares them), and the path tracer by its name.
const READ_CORNERS: [(&str, &[u32]); 7] = [
    ("08e50a381bf0a55d", &[0]),
    ("0fa0a1fcb90a8d21", &[0]),
    ("381ef16494cc782d", &[0, 1]),
    ("41d9434155880e8a", &[0]),
    ("6d7fe7745ab9c6d8", &[0, 1]),
    ("8e5d070d8d4793ea", &[0, 1]),
    ("c397000000000001", &[0, 1]),
];

/// The number of the next call that builds top levels, from 1. The title builds a frame's bottom levels, then the top
/// levels of all its scenes in one call (its 0x143260db0), so that what was updated since the call before is the frame's.
static TOPS: AtomicU64 = AtomicU64::new(1);

/// One call in so many is looked at: the instances, some thousand of 64 bytes, may lie in memory that is slow to read.
const LOOKED_EACH: u64 = 16;

/// A bottom level as an update left it, at a call that is looked at.
struct Stood {
    name: u64,
    triangles: u64,
    /// That update was for this call's top levels.
    moved: bool,
    /// The call's top levels it stands in, a bit each.
    tops: u32,
}

struct Corners {
    /// The top levels whose corners a program was given to read, and before which call last.
    read: Vec<(u64, u64)>,
    /// The call looked at last, until the next one: its number, its top levels, and the bottom levels. Only then have
    /// the programs that trace them been recorded.
    looked: Option<(u64, Vec<u64>, Vec<Stood>)>,
    said: Said,
}

/// Since the last line: calls looked at, their top levels and those whose corners are read; updated structures, those in
/// a top level whose corners are read, those in others alone (the sun's), those in none; the triangles of the updated,
/// and of those in no top level whose corners are read; structures last updated for a call before that stand in one
/// whose corners are.
#[derive(Default)]
struct Said {
    looks: u64,
    tops: u64,
    tops_read: u64,
    updated: u64,
    read: u64,
    sun_only: u64,
    nowhere: u64,
    triangles: u64,
    triangles_unread: u64,
    held: u64,
    /// Calls with top levels and updates both, looked at or not: what is updated there counts as held (0 expected).
    mixed: u64,
}

static CORNERS: Mutex<Corners> = Mutex::new(Corners {
    read: Vec::new(),
    looked: None,
    said: Said {
        looks: 0,
        tops: 0,
        tops_read: 0,
        updated: 0,
        read: 0,
        sun_only: 0,
        nowhere: 0,
        triangles: 0,
        triangles_unread: 0,
        held: 0,
        mixed: 0,
    },
});

fn corners() -> std::sync::MutexGuard<'static, Corners> {
    CORNERS.lock().unwrap_or_else(|e| e.into_inner())
}

/// The call of top levels that what is updated now is for.
pub(super) fn moved() -> u64 {
    TOPS.load(Relaxed)
}

/// The program `hash` traces the top level at `title` as its structure view `view`.
pub(super) fn bound(title: u64, hash: &str, view: u32) {
    if !cut(CUT_RTSUNCOPY) || !READ_CORNERS.iter().any(|p| p.0 == hash && p.1.contains(&view)) {
        return;
    }
    corners().binds(title, moved());
}

/// The build call of `jobs` is about to be recorded: if it builds top levels, the one looked at before is counted, and
/// this may be the next.
pub(super) fn tops(jobs: &[Job]) {
    if !jobs.iter().any(|j| j.top) {
        return;
    }
    let call = TOPS.fetch_add(1, Relaxed);
    if !cut(CUT_RTSUNCOPY) {
        return;
    }
    {
        let mut c = corners();
        c.count(call);
        c.said.mixed += u64::from(jobs.iter().any(Job::updates));
    }
    if call.is_multiple_of(LOOKED_EACH) {
        let looked = look(jobs, call);
        corners().looked = looked;
    }
}

/// The bottom levels an update made last, and which of the top levels `jobs` builds each stands in, by the title's
/// instances. `None` where some cannot be read.
fn look(jobs: &[Job], call: u64) -> Option<(u64, Vec<u64>, Vec<Stood>)> {
    // (in the order of their names, which are searched below)
    let mut stood: Vec<Stood> = {
        let m = super::map();
        let bottoms = m.iter().flatten().filter(|(_, s)| !s.top && s.moved != 0);
        let of = |(&name, s): (&u64, &Structure)| {
            let triangles = s.range.as_ref().map_or(0, |r| r.triangles);
            Stood { name, triangles, moved: s.moved == call, tops: 0 }
        };
        bottoms.map(of).collect()
    };
    let (mut tops, mut instances) = (Vec::new(), Vec::<[u32; 16]>::new());
    for job in jobs.iter().filter(|j| j.top).take(32) {
        let bit = 1 << tops.len();
        tops.push(job.dest);
        if job.count == 0 {
            continue;
        }
        instances.clear();
        instances.resize(job.count.min(1 << 16) as usize, [0; 16]);
        // SAFETY: plain data of that many bytes.
        let bytes = unsafe { std::slice::from_raw_parts_mut(instances.as_mut_ptr().cast::<u8>(), 64 * instances.len()) };
        // (as the title wrote them, which is what the build reads: `super::job`)
        if !crate::host::read_title(job.instances_at as *const u8, bytes) {
            return None;
        }
        stand_in(&mut stood, &instances, bit);
    }
    Some((call, tops, stood))
}

/// Notes in `stood` which bottom levels the `instances` of the top level `bit` name.
fn stand_in(stood: &mut [Stood], instances: &[[u32; 16]], bit: u32) {
    for i in instances {
        if let Ok(n) = stood.binary_search_by_key(&reads::qword(i, 14), |s| s.name) {
            stood[n].tops |= bit;
        }
    }
}

impl Corners {
    /// A program that reads corners is given the top level at `title` to trace, before the call `call` of top levels.
    fn binds(&mut self, title: u64, call: u64) {
        match self.read.iter_mut().find(|r| r.0 == title) {
            Some(r) => r.1 = call,
            None => {
                self.read.retain(|r| r.1 + LOOKED_EACH > call);
                self.read.push((title, call));
            }
        }
    }

    /// Counts what was looked at, at the call `call` after it: the frame's programs have bound their top levels, before
    /// that call's builds were recorded or after.
    fn count(&mut self, call: u64) {
        let Some((of, tops, stood)) = self.looked.take().filter(|l| l.0 + 1 == call) else { return };
        let is_read = |top: &u64| self.read.iter().any(|r| r.0 == *top && r.1 >= of);
        let read = tops.iter().enumerate().filter(|(_, top)| is_read(top)).fold(0u32, |bits, (n, _)| bits | 1 << n);
        let said = &mut self.said;
        said.looks += 1;
        said.tops += tops.len() as u64;
        said.tops_read += u64::from(read.count_ones());
        for s in &stood {
            let before_the_camera = s.tops & read != 0;
            if !s.moved {
                said.held += u64::from(before_the_camera);
                continue;
            }
            said.updated += 1;
            said.triangles += s.triangles;
            if before_the_camera {
                said.read += 1;
                continue;
            }
            said.triangles_unread += s.triangles;
            if s.tops == 0 {
                said.nowhere += 1;
            } else {
                said.sun_only += 1;
            }
        }
    }
}

/// The part of the line about these: a call looked at (a frame).
fn corners_said() -> String {
    let said = std::mem::take(&mut corners().said);
    let a_look = |n: u64| n as f64 / said.looks.max(1) as f64;
    format!(
        "corners: rtsuncopy={} looks={} tops={:.1} tops_read={:.1} moved={:.1} moved_read={:.1} sun_only={:.1} nowhere={:.1} \
         held_read={:.1} mixed={} ktris={:.1} ktris_unread={:.1}",
        u8::from(cut(CUT_RTSUNCOPY)),
        said.looks,
        a_look(said.tops),
        a_look(said.tops_read),
        a_look(said.updated),
        a_look(said.read),
        a_look(said.sun_only),
        a_look(said.nowhere),
        a_look(said.held),
        said.mixed,
        a_look(said.triangles) / 1e3,
        a_look(said.triangles_unread) / 1e3,
    )
}

// ---- the counts ----

/// Since the last line: geometries whose indices were found kept; packed lists decoded, in the calls' own buffers and
/// into kept memory, and of these those of updates; updates of structures whose lists are not those kept; structures
/// there was no room for; updates of structures whose kept indices' list was not sent yet; lists checked and those that
/// differed.
const FOUND: usize = 0;
const DECODED: usize = 1;
const ON_UPDATES: usize = 2;
const CHANGED: usize = 3;
const FULL: usize = 4;
const WAITING: usize = 5;
const CHECKED: usize = 6;
const DIFFERED: usize = 7;
static COUNTS: [AtomicU64; 8] = [const { AtomicU64::new(0) }; 8];

/// Counts what `jobs`, about to be recorded, found and have to decode (with the cut off too: the figure it is to move).
pub(super) fn count(jobs: &[Job]) {
    let mut n = [0; 4];
    for job in jobs {
        let decodes = job.decodes.len() as u64;
        n[FOUND] += u64::from(job.kept.found);
        n[DECODED] += decodes;
        n[ON_UPDATES] += if job.updates() { decodes } else { 0 };
        n[CHANGED] += u64::from(job.kept.changed);
    }
    for (count, n) in COUNTS.iter().zip(n).filter(|c| c.1 > 0) {
        count.fetch_add(n, Relaxed);
    }
}

/// The parts of the line `c3bv rtread:` about this module; this one a frame, but for the checks (since the last line)
/// and the memory (now).
pub(super) fn said(frames: f64) -> String {
    let n = COUNTS.each_ref().map(|c| c.swap(0, Relaxed));
    let a_frame = |which: usize| n[which] as f64 / frames;
    let (structures, used, bytes) = {
        let c = chunks();
        (c.structures, c.used, c.bytes)
    };
    format!(
        "kept: rtkeep={} idx_kept={:.1} idx_decoded={:.1} idx_on_updates={:.1} idx_changed={:.2} idx_full={:.2} \
         idx_waits={:.2} idx_checked={} idx_differed={} kept_n={structures} kept_mb={:.1} of_mb={:.1} | {} | {}",
        u8::from(on()),
        a_frame(FOUND),
        a_frame(DECODED),
        a_frame(ON_UPDATES),
        a_frame(CHANGED),
        a_frame(FULL),
        a_frame(WAITING),
        n[CHECKED],
        n[DIFFERED],
        used as f64 / 1e6,
        bytes as f64 / 1e6,
        same_said(frames),
        corners_said(),
    )
}

/// What the tests of passes on lists of the layer's share: a queue of their own on the host's device.
#[cfg(test)]
pub(super) mod bench {
    use std::cell::Cell;

    use windows::Win32::Foundation::HANDLE;
    use windows::Win32::Graphics::Direct3D12::*;
    use windows::core::Interface;

    use crate::host::{HostList, host};

    /// Numbers of a seed.
    pub(in crate::rt) fn random(seed: u64) -> impl FnMut() -> u32 {
        let mut x = seed;
        move || {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            (x >> 16) as u32
        }
    }

    /// A buffer the CPU maps and the card reads and writes.
    pub(in crate::rt) struct Shared {
        pub(in crate::rt) buffer: ID3D12Resource,
        pub(in crate::rt) gpu: u64,
        data: *mut u8,
        words: usize,
    }

    impl Shared {
        /// Its words, once what writes them has run.
        pub(in crate::rt) fn words(&self) -> &[u32] {
            // SAFETY: the mapping of a buffer of that many words, alive while `self` is.
            unsafe { std::slice::from_raw_parts(self.data.cast::<u32>(), self.words) }
        }
    }

    pub(in crate::rt) struct Bench {
        queue: ID3D12CommandQueue,
        /// Signalled behind each list sent, up to `sent`.
        fence: ID3D12Fence,
        sent: Cell<u64>,
        /// What [`Bench::shut`] has the queue stand at.
        gate: ID3D12Fence,
    }

    impl Bench {
        pub(in crate::rt) fn new() -> Bench {
            let device = &host().expect("a host device").device;
            let desc = D3D12_COMMAND_QUEUE_DESC { Type: D3D12_COMMAND_LIST_TYPE_DIRECT, ..Default::default() };
            // SAFETY: plain creations.
            unsafe {
                Bench {
                    queue: device.CreateCommandQueue(&desc).expect("a queue"),
                    fence: device.CreateFence(0, D3D12_FENCE_FLAG_NONE).expect("a fence"),
                    sent: Cell::new(0),
                    gate: device.CreateFence(0, D3D12_FENCE_FLAG_NONE).expect("a fence"),
                }
            }
        }

        pub(in crate::rt) fn device(&self) -> &'static ID3D12Device {
            &host().expect("a host device").device
        }

        /// A list of the layer's, open.
        pub(in crate::rt) fn list(&self) -> HostList {
            host().expect("a host device").new_list().expect("a list")
        }

        /// `len` bytes the CPU maps, all zero.
        pub(in crate::rt) fn room(&self, len: u64) -> Shared {
            let made = host().expect("a host device").shared_buffer(crate::hostmem::Pool::RayTracing, len);
            let (buffer, data) = made.expect("a mapped buffer");
            // SAFETY: a live buffer.
            let gpu = unsafe { buffer.GetGPUVirtualAddress() };
            Shared { buffer, gpu, data, words: len as usize / 4 }
        }

        /// Words in memory the card reads.
        pub(in crate::rt) fn shared(&self, words: &[u32]) -> Shared {
            let made = self.room(4 * words.len() as u64);
            // SAFETY: the mapping of a buffer of that many words, which nothing uses yet.
            unsafe { std::ptr::copy_nonoverlapping(words.as_ptr(), made.data.cast::<u32>(), words.len()) };
            made
        }

        /// Closes `l` and sends it, without waiting for it.
        pub(in crate::rt) fn send(&self, l: &HostList) {
            self.sent.set(self.sent.get() + 1);
            // SAFETY: the test's list, queue and fence.
            unsafe {
                l.list.Close().expect("closed");
                self.queue.ExecuteCommandLists(&[Some(l.list.cast::<ID3D12CommandList>().expect("a command list"))]);
                self.queue.Signal(&self.fence, self.sent.get()).expect("signalled");
            }
        }

        /// Waits for what was sent.
        pub(in crate::rt) fn wait(&self) {
            // SAFETY: the test's fence; without an event the call returns once it has the value.
            unsafe {
                self.fence.SetEventOnCompletion(self.sent.get(), HANDLE::default()).expect("waited");
                self.device().GetDeviceRemovedReason().expect("the device is there");
            }
        }

        pub(in crate::rt) fn run(&self, l: &HostList) {
            self.send(l);
            self.wait();
        }

        /// The queue runs nothing sent from here on until [`Bench::open`].
        pub(in crate::rt) fn shut(&self) {
            // SAFETY: the test's queue and fence.
            unsafe { self.queue.Wait(&self.gate, 1) }.expect("a wait");
        }

        pub(in crate::rt) fn open(&self) {
            // SAFETY: the test's fence.
            unsafe { self.gate.Signal(1) }.expect("signalled");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::{DECODE, DECODE_ROOT, Structure, gone, job, pass};
    use super::bench::{Bench, random};
    use super::*;
    use windows::Win32::Graphics::Direct3D12::*;

    /// A packed list as the console's builder reads it: `triangles` triangles of 1 to `blocks` block records.
    fn packed(next: &mut impl FnMut() -> u32, blocks: u32, triangles: u32) -> Vec<u32> {
        const INDICES: u32 = 4096;
        let mut w = vec![(next() & !0x1_FFFF) | blocks, triangles, next()];
        for _ in 0..blocks {
            w.extend([next() & !(1 << 14), (next() & !0xFFFF) | (next() % (INDICES - 128)), next(), next()]);
        }
        for _ in 0..triangles {
            w.push(((next() % blocks) << 21) | (next() & 0x1F_FFFF));
        }
        // (and past the last index what `crate::bvh::packed_indices` asks for)
        for _ in 0..INDICES / 2 + 128 {
            w.push(next());
        }
        w
    }

    fn at(list: &[u32]) -> u64 {
        list.as_ptr() as u64
    }

    fn triangles() -> D3D12_RAYTRACING_GEOMETRY_DESC {
        D3D12_RAYTRACING_GEOMETRY_DESC {
            Type: D3D12_RAYTRACING_GEOMETRY_TYPE_TRIANGLES,
            Flags: D3D12_RAYTRACING_GEOMETRY_FLAG_NONE,
            Anonymous: D3D12_RAYTRACING_GEOMETRY_DESC_0 { Triangles: Default::default() },
        }
    }

    /// An update that finds `kept` in its structure's record.
    fn update(kept: &Arc<Kept>) -> Asked {
        Asked { on: true, from: Some(kept.clone()), ..Asked::default() }
    }

    /// The indices a build keeps are, byte for byte on the card, what the packed lists decode to afresh at a later
    /// update that changed nothing, and that update is pointed at them.
    #[test]
    fn kept_indices_are_a_fresh_decode_of_a_list_unchanged() {
        let bench = Bench::new();
        let decode_pass = pass(bench.device(), "packed indices", DECODE, &DECODE_ROOT).expect("the pass");
        let mut next = random(0x5EED_0E10);
        // Triangles and corner swap of the structure's packed geometries (a pair's half too), block records.
        let shapes = [(1u32, false, 1u32), (2, true, 3), (777, false, 40), (4096, true, 300), (5001, false, 2047)];
        let lists: Vec<Vec<u32>> = shapes.iter().map(|s| packed(&mut next, s.2, s.0)).collect();
        // On the card, off 16 bytes.
        let (mut all, mut starts) = (Vec::<u32>::new(), Vec::new());
        for (n, list) in lists.iter().enumerate() {
            let start = all.len().next_multiple_of(4) + n % 4;
            all.resize(start, 0);
            starts.push(4 * start as u64);
            all.extend(list);
        }
        let card = bench.shared(&all);
        let source = |n: usize| ((card.gpu + starts[n]) & !15, (card.gpu + starts[n]) & 15);
        let key = |n: usize| Key::of(at(&lists[n]), shapes[n].0, shapes[n].1);

        // The build: every second geometry has a packed list.
        let inputs = [1u32, 5, 0, 0, 0, 0];
        let mut build = job(0x1000, inputs.as_ptr() as u64, None, false, false).expect("an empty bottom level");
        build.geometries = vec![triangles(); 2 * shapes.len()];
        build.decodes = (0..shapes.len()).map(|n| (2 * n, source(n), shapes[n].0, shapes[n].1)).collect();
        build.kept = Asked { on: true, ..Asked::default() };
        for n in 0..shapes.len() {
            assert_eq!(build.kept.find(2 * n, key(n).as_ref()), None);
            build.kept.decoding(key(n));
        }
        let l = bench.list();
        assert!(decode(&decode_pass, &l, &mut build) && build.decodes.is_empty());
        hold(&l, std::slice::from_ref(&build));
        let kept = build.kept.stands().expect("kept");
        for (g, desc) in build.geometries.iter().enumerate() {
            // SAFETY: a triangles' description.
            let buffer = unsafe { desc.Anonymous.Triangles.IndexBuffer };
            assert_eq!(buffer, if g % 2 == 0 { kept.slots[g / 2].gpu } else { 0 });
            assert!(buffer.is_multiple_of(256));
        }
        bench.run(&l);

        // The update.
        let mut later = update(&kept);
        for n in 0..shapes.len() {
            assert_eq!(later.find(2 * n, key(n).as_ref()), Some(kept.slots[n].gpu));
            assert_eq!(later.find(2 * n + 1, None), None);
        }
        assert!(!later.changed && later.found == shapes.len() as u32 && later.stands().is_some());

        // The same lists decoded anew, each at the same place in a buffer of its own.
        let base = kept.slots[0].gpu;
        let fresh = super::super::buffer(kept.len, D3D12_RESOURCE_STATE_UNORDERED_ACCESS, "a test's").expect("a buffer");
        let l = bench.list();
        decode_pass.bind(&l);
        for (n, slot) in kept.slots.iter().enumerate() {
            // SAFETY: a live buffer.
            let to = unsafe { fresh.GetGPUVirtualAddress() } + (slot.gpu - base);
            super::super::decode_list(&l, source(n), shapes[n].0, shapes[n].1, to);
        }
        bench.run(&l);
        let (from_kept, from_fresh) = (bench.room(kept.len), bench.room(kept.len));
        let l = bench.list();
        let chunk = chunks().by_id[&kept.chunk].resource.clone();
        // SAFETY: an open list; live buffers in the common state that hold the bytes named.
        unsafe {
            l.list.CopyBufferRegion(&from_kept.buffer, 0, &chunk, kept.at, kept.len);
            l.list.CopyBufferRegion(&from_fresh.buffer, 0, &fresh, 0, kept.len);
        }
        bench.run(&l);
        for (n, slot) in kept.slots.iter().enumerate() {
            let (from, mut cpu) = ((slot.gpu - base) as usize / 4, Vec::new());
            // SAFETY: the list's own words.
            let bytes = unsafe { std::slice::from_raw_parts(lists[n].as_ptr().cast::<u8>(), 4 * lists[n].len()) };
            indices(bytes, shapes[n].0, shapes[n].1, |w| cpu.push(w));
            assert_eq!(cpu.len(), 3 * shapes[n].0.div_ceil(2) as usize);
            assert!(cpu.iter().any(|&w| w != 0));
            assert!(from_kept.words()[from..][..cpu.len()] == cpu[..], "geometry {}: kept", 2 * n);
            assert!(from_fresh.words()[from..][..cpu.len()] == cpu[..], "geometry {}: decoded anew", 2 * n);
        }
    }

    /// One more triangle, another address, the other winding, other bytes at the list's start, a geometry that was
    /// not there: each is decoded as before, and the record keeps nothing.
    #[test]
    fn what_is_not_the_builds_is_decoded_again() {
        let mut next = random(0x5EED_0E11);
        let mut list = packed(&mut next, 7, 100);
        let copy = list.clone();
        let of = |list: &[u32], triangles, swap| Key::of(at(list), triangles, swap);
        let was = of(&list, 100, false).expect("a key");
        let kept = Arc::new(Kept::take([(0, was), (3, was)].into_iter(), false).expect("room"));
        let differs = |g: usize, key: Option<Key>| {
            let mut asked = update(&kept);
            assert!(asked.find(g, key.as_ref()).is_none() && asked.changed && asked.stands().is_none(), "{g} {key:?}");
        };
        differs(0, of(&list, 101, false));
        differs(3, of(&list, 100, true));
        differs(0, of(&copy, 100, false));
        differs(1, Some(was));
        differs(3, None);
        list[7] ^= 1;
        differs(3, of(&list, 100, false));
        list[7] ^= 1;
        let mut asked = update(&kept);
        assert!(asked.find(3, of(&list, 100, false).as_ref()).is_some() && asked.find(2, None).is_none() && !asked.changed);
        // Nothing is asked of a structure that takes no updates, nor with the cut off.
        let mut none = super::asked(0x1000, false, 0x20, false, false).0;
        assert!(none.key(at(&list), 100, false).is_none() && none.find(0, Some(&was)).is_none() && !none.changed);
        none.decoding(None);
        assert!(none.keys.is_empty());
    }

    /// An update reads kept indices only once the list that writes them has been sent; until then it decodes its own and
    /// they stay the structure's, and those of a list that never is are given up.
    #[test]
    fn kept_indices_are_read_once_their_list_is_sent() {
        let mut next = random(0x5EED_0E14);
        let list = packed(&mut next, 3, 20);
        let key = || Key::of(at(&list), 20, false).expect("a key");
        let kept = Arc::new(Kept::take([(0, key())].into_iter(), false).expect("room"));
        let early = |stays: bool| {
            let mut asked = Asked::over(Some(kept.clone()));
            assert!(asked.key(at(&list), 20, false).is_none() && asked.find(0, Some(&key())).is_none());
            asked.decoding(None);
            assert!(asked.keys.is_empty() && !asked.changed);
            assert_eq!(asked.stands().is_some_and(|k| Arc::ptr_eq(&k, &kept)), stays);
        };
        (0..WAITS).for_each(|_| early(true));
        early(false);
        kept.sent.store(true, Relaxed);
        let mut asked = Asked::over(Some(kept.clone()));
        assert_eq!(asked.find(0, asked.key(at(&list), 20, false).as_ref()), Some(kept.slots[0].gpu));
        assert!(asked.stands().is_some_and(|k| Arc::ptr_eq(&k, &kept)));
    }

    /// A list that changes behind its first bytes: at the middle or the end of its triangles and at its last block's
    /// indices every update sees it, elsewhere the check does. The update that finds it decodes its own.
    #[test]
    fn a_list_rewritten_past_its_start_is_seen() {
        let mut next = random(0x5EED_0E12);
        let mut list = packed(&mut next, 7, 100);
        let key = |list: &[u32]| Key::of(at(list), 100, true).expect("a key");
        let kept = Arc::new(Kept::take([(0, key(&list))].into_iter(), true).expect("room"));
        let finds = |list: &[u32], check: bool| {
            let mut asked = Asked { check: Some(check), ..update(&kept) };
            let found = asked.find(0, Some(&key(list)));
            assert_eq!((found.is_none(), asked.stands().is_none()), (asked.changed, asked.changed));
            found.is_some()
        };
        assert!(finds(&list, false) && finds(&list, true));
        let (was, first) = (key(&list), 3 + 4 * 7);
        let last = (crate::bvh::packed_indices(at(&list)) as usize - 260 + 8) / 4;
        for dword in [first + 52, first + 99, last] {
            list[dword] ^= 1;
            assert!(key(&list).is(&was) && !finds(&list, false), "dword {dword}");
            list[dword] ^= 1;
        }
        // (The corners of a triangle between those.)
        list[first + 30] ^= 0x1F_FFFF;
        assert!(finds(&list, false) && !finds(&list, true));
    }

    /// The chunks' memory: a chunk is made once for many, and the last of the common ones stays when it is empty.
    #[test]
    fn an_empty_chunk_stays_for_the_next() {
        let mut next = random(0x5EED_0E15);
        let list = packed(&mut next, 1, 4);
        let key = Key::of(at(&list), 100, false).expect("a key");
        let one = Kept::take([(0, key)].into_iter(), false).expect("room");
        let chunk = one.chunk;
        drop(one);
        // (Other tests may have ranges in it, or one of their own empty beside it.)
        let c = chunks();
        assert!(c.by_id.contains_key(&chunk) || c.by_id.values().any(|b| b.len == CHUNK));
        assert!(c.bytes >= c.by_id.values().map(|b| b.len).sum::<u64>());
    }

    /// A structure's indices outlive its compaction, as the copy's record shares them, and the lists that read them:
    /// their memory is let go with the last of these. No more than the bound is ever taken.
    #[test]
    fn kept_indices_go_with_the_last_that_reads_them() {
        let bench = Bench::new();
        let mut next = random(0x5EED_0E13);
        let list = packed(&mut next, 1, 4);
        // (Indices over half a chunk have one of their own, whose number no other test takes.)
        let key = Key::of(at(&list), 400_000, false).expect("a key");
        let kept = Arc::new(Kept::take([(0, key)].into_iter(), false).expect("room"));
        let chunk = kept.chunk;
        assert!(kept.len > OWN);
        let stands = || chunks().by_id.contains_key(&chunk);
        let somewhere = bench.room(64 << 10);
        let record = |gpu: u64, kept: Option<Arc<Kept>>| Structure {
            resource: somewhere.buffer.clone(),
            gpu,
            size: 4096,
            lease: None,
            span: None,
            top: false,
            updatable: true,
            holds: None,
            range: None,
            compactable: false,
            compacted: None,
            updated: None,
            kept,
            last: Last::None,
            moved: 0,
        };
        let (source, dest) = (0x7_0000_1000u64, 0x7_0000_9000u64);
        let mut m = BTreeMap::from([(source, record(source, Some(kept)))]);
        // As `super::super::copied` makes the copy's record.
        let shared = m[&source].kept.clone();
        m.insert(dest, record(dest, shared));
        gone(&mut m, source, "a test's");
        assert!(stands(), "the compacted copy reads them");
        let mut asked = update(m[&dest].kept.as_ref().expect("the copy's"));
        assert_eq!(asked.find(0, Some(&key)), Some(m[&dest].kept.as_ref().expect("the copy's").slots[0].gpu));
        let l = bench.list();
        let inputs = [1u32, 5, 0, 0, 0, 0];
        let mut reads = job(dest, inputs.as_ptr() as u64, None, false, false).expect("an empty bottom level");
        reads.kept = asked;
        hold(&l, std::slice::from_ref(&reads));
        drop(reads);
        gone(&mut m, dest, "a test's");
        assert!(stands(), "the list has not run");
        bench.run(&l);
        drop(l);
        assert!(!stands());

        let most = Key { triangles: (MOST / 6) as u32 + 100, ..key };
        assert!(Kept::take([(0, most)].into_iter(), false).is_none(), "over the bound");
    }

    /// The title's flags of an update of a tree: it takes updates, and this is one.
    const UPDATE: u32 = 0x21;

    /// An update with `flags` and `words` of a structure whose record remembers `last`, left to go the short way.
    fn met(last: Last, flags: u32, words: &[Words]) -> Same {
        let mut same = Same { on: true, last, ..Same::default() };
        same.meet(flags, words);
        same.checked = false;
        same
    }

    fn sizes(n: u64) -> Sizes {
        Sizes { ResultDataMaxSizeInBytes: 16 * n, ScratchDataSizeInBytes: 8 * n, UpdateScratchDataSizeInBytes: n }
    }

    /// What a record remembers after two updates that asked `words` and were told `sizes`.
    fn learnt(words: &[Words], sizes: Sizes) -> Last {
        let mut first = met(Last::None, UPDATE, words);
        first.sized(UPDATE, sizes);
        let mut second = met(first.stands(), UPDATE, words);
        assert!(!second.again() && second.sizes().is_none());
        second.sized(UPDATE, sizes);
        second.stands()
    }

    /// An update is the last one again when no byte of what it asks differs but the addresses of its vertices and
    /// transforms, whatever those are; then it has that one's sizes. Whatever else differs, it is not.
    #[test]
    fn an_update_is_the_last_one_again_but_for_where_its_vertices_are() {
        let mut next = random(0x5EED_0E20);
        for n in 1..=5usize {
            let mut words: Vec<Words> = (0..n).map(|_| std::array::from_fn(|_| next())).collect();
            // (Every second has a transform.)
            words.iter_mut().skip(1).step_by(2).for_each(|w| (w[2], w[3]) = (0, 0));
            let kept = learnt(&words, sizes(700));
            let Last::Kept(memo) = &kept else { panic!("two alike are kept") };
            for _ in 0..20 {
                let mut moved = words.clone();
                for w in &mut moved {
                    (w[10], w[11]) = (next(), next() | 1);
                    if w[2] | w[3] != 0 {
                        (w[2], w[3]) = (next() | 1, next());
                    }
                }
                let mut same = met(kept.clone(), UPDATE, &moved);
                assert!(same.again() && same.sizes() == Some(sizes(700)) && same.is_of(&kept));
                assert!(matches!(same.stands(), Last::Kept(of) if Arc::ptr_eq(&of, memo)));
            }
            let other = |flags: u32, words: &[Words], what: &str| {
                let mut same = met(kept.clone(), flags, words);
                assert!(!same.again() && same.sizes().is_none() && !same.is_of(&kept), "{what}");
                assert!(matches!(same.stands(), Last::Once(_)), "{what}");
            };
            for g in 0..n {
                for dword in (0..14).filter(|d| ![2, 3, 10, 11].contains(d)) {
                    let mut changed = words.clone();
                    changed[g][dword] ^= 1 << (next() % 32);
                    other(UPDATE, &changed, "a dword of a description");
                }
                for at in [2, 10] {
                    let mut changed = words.clone();
                    let none = (changed[g][at] | changed[g][at + 1]) == 0;
                    (changed[g][at], changed[g][at + 1]) = (u32::from(none), 0);
                    other(UPDATE, &changed, "an address or none");
                }
            }
            other(UPDATE ^ 4, &words, "the flags");
            other(UPDATE, &words[1..], "a geometry fewer");
            let more: Vec<Words> = words.iter().chain(&words[..1]).copied().collect();
            other(UPDATE, &more, "a geometry more");
        }
    }

    /// An update that changes each time is never kept; once two are alike they are, in place of what was.
    #[test]
    fn what_an_update_asks_is_kept_from_the_second_alike() {
        let (one, two) = ([[1u32; 14]], [[2u32; 14]]);
        let mut last = Last::None;
        for words in [&one, &two, &one, &two] {
            let mut same = met(last, UPDATE, words);
            assert!(same.learnt.is_none() && !same.again());
            same.sized(UPDATE, sizes(9));
            last = same.stands();
        }
        let kept = learnt(&one, sizes(9));
        let mut same = met(kept.clone(), UPDATE, &two);
        same.sized(UPDATE, sizes(11));
        let mut same = met(same.stands(), UPDATE, &two);
        same.sized(UPDATE, sizes(11));
        let now = same.stands();
        assert_eq!(met(now.clone(), UPDATE, &two).sizes(), Some(sizes(11)));
        // The record has been made anew since the update was held against it.
        let update = met(kept, UPDATE, &one);
        assert!(update.again() && !update.is_of(&now) && !update.is_of(&Last::None));
        // An update of a structure with no record, and any other build, remembers nothing.
        assert!(matches!(Same::over(0x1000, None).stands(), Last::None) && matches!(Same::default().stands(), Last::None));
    }

    /// The host's word on the sizes stands where it is not what was kept, and nothing is remembered.
    #[test]
    fn a_checked_update_with_other_sizes_is_the_hosts() {
        let words = [[7u32; 14]; 2];
        let kept = learnt(&words, sizes(9));
        for (told, stays) in [(sizes(9), true), (sizes(10), false)] {
            let mut same = met(kept.clone(), UPDATE, &words);
            same.checked = true;
            assert!(same.again() && same.sizes().is_none() && same.place().is_none());
            same.sized(UPDATE, told);
            assert_eq!((same.again(), matches!(same.stands(), Last::Kept(_))), (stays, stays));
        }
    }

    /// The descriptions are read as they lie there; where they cannot be, the update is as any other.
    #[test]
    fn descriptions_are_read_in_one() {
        let mut next = random(0x5EED_0E21);
        let words: Vec<Words> = (0..MOST_SAME).map(|_| std::array::from_fn(|_| next())).collect();
        let on = || Same { on: true, ..Same::default() };
        for count in [1, 7, MOST_SAME] {
            let mut same = on();
            assert_eq!(same.words(UPDATE, words.as_ptr() as u64, count), words[..count as usize]);
            assert!(matches!(same.stands(), Last::Once(_)));
        }
        for (at, count) in [(0u64, 1), (8, 1), (words.as_ptr() as u64, MOST_SAME + 1)] {
            let mut same = on();
            assert!(same.words(UPDATE, at, count).is_empty() && !same.on && matches!(same.stands(), Last::None));
        }
        assert!(Same::default().words(UPDATE, words.as_ptr() as u64, 1).is_empty());
    }

    /// The standing record takes an update that is the last one again only as that one left it, with the scratch the
    /// title gave and the range its copy fits; and what the update changes there is not what the check looks at.
    #[test]
    fn a_record_takes_an_update_as_the_last_one_left_it() {
        use super::super::{Range, again, looks};
        let bench = Bench::new();
        let somewhere = bench.room(64 << 10);
        let span = Arc::new(Span::unregistered(somewhere.buffer.clone(), crate::sparse::Class::Structures));
        // (Never dropped: the pool has not given it out.)
        let range = |len: u64| {
            let range = Arc::new(Range { at: 0, len, triangles: 3, array: false, span: None });
            std::mem::forget(range.clone());
            range
        };
        let (dest, words) = (0x7_0002_1000u64, [[3u32; 14]]);
        let mut s = Structure {
            resource: somewhere.buffer.clone(),
            gpu: dest,
            size: 4096,
            lease: None,
            span: Some(span),
            top: false,
            updatable: true,
            holds: None,
            range: Some(range(120)),
            compactable: false,
            compacted: None,
            updated: None,
            kept: None,
            last: learnt(&words, sizes(512)),
            moved: 0,
        };
        let inputs = [1u32, UPDATE, 0, 0, 0, 0];
        let mut update = job(dest, inputs.as_ptr() as u64, None, false, false).expect("an empty bottom level");
        update.same = Same::over(dest, Some(&s));
        update.same.meet(UPDATE, &words);
        update.same.checked = false;
        update.info = update.same.sizes().expect("the last one's");
        let (block, span, size) = update.same.place().expect("where it stands");
        assert!(block == somewhere.buffer && size == 4096);
        update.block = Some(block);
        update.span = span.map(|s| (s, size));
        update.scratch = Some((0x9000, 512));
        // Three triangles: a copy of 120 bytes.
        let mut three = triangles();
        three.Anonymous.Triangles.VertexCount = 9;
        three.Anonymous.Triangles.VertexBuffer.StartAddress = 0x100;
        update.geometries = vec![three];

        let own = s.range.clone().expect("its range");
        let (at, need, to) = again(&s, &update).expect("as the last one left it");
        assert!((at, need) == (0x9000, 512) && to.is_some_and(|to| Arc::ptr_eq(&to, &own)));
        let left = looks(&s);
        (s.updated, s.moved) = (None, 77);
        assert!(looks(&s) == left);
        // Another range, too short a one, none.
        s.range = Some(range(120));
        assert!(looks(&s) != left && again(&s, &update).is_some());
        s.range = Some(range(116));
        assert!(again(&s, &update).is_none());
        s.range = None;
        assert!(again(&s, &update).is_none());
        // No triangles, and no range.
        update.geometries = vec![triangles()];
        assert!(again(&s, &update).is_some_and(|(_, _, r)| r.is_none()));
        // The title's scratch is short, or was refused.
        update.scratch = Some((0x9000, 511));
        assert!(again(&s, &update).is_none());
        update.scratch = None;
        assert!(again(&s, &update).is_none());
        update.scratch = Some((0x9000, 512));
        // Another update's record, or a build's.
        for last in [learnt(&words, sizes(512)), Last::Once(1), Last::None] {
            s.last = last;
            assert!(again(&s, &update).is_none());
        }
    }

    /// The updates of a call that is looked at are sorted by the top levels they stand in, and the structures not
    /// updated that a program would read the corners of are seen.
    #[test]
    fn updates_are_counted_by_whose_corners_are_read() {
        let (camera, sun) = (0xA_0000_0000u64, 0xB_0000_0000u64);
        let base = 0x23_0000_0000u64;
        let looked = |call: u64| {
            let of = |n: u64| Stood { name: base + n, triangles: 10 * n, moved: n < 5, tops: 0 };
            let mut stood: Vec<Stood> = (1..=6).map(of).collect();
            let instance = |n: u64| {
                let mut i = [0u32; 16];
                (i[14], i[15]) = ((base + n) as u32, ((base + n) >> 32) as u32);
                i
            };
            stand_in(&mut stood, &[1, 2, 2, 5].map(instance), 1);
            stand_in(&mut stood, &[9, 3, 2, 6].map(instance), 2);
            Some((call, vec![camera, sun], stood))
        };
        let mut c = Corners { read: Vec::new(), looked: looked(32), said: Said::default() };
        c.binds(camera, 20);
        c.binds(camera, 33);
        c.count(33);
        let s = std::mem::take(&mut c.said);
        assert_eq!((s.looks, s.tops, s.tops_read, s.held), (1, 2, 1, 1));
        assert_eq!((s.updated, s.read, s.sun_only, s.nowhere), (4, 2, 1, 1));
        assert_eq!((s.triangles, s.triangles_unread), (100, 70));
        // Bound for frames before alone: nobody reads there now. Another call than the next: not counted.
        c.looked = looked(48);
        c.count(49);
        let s = std::mem::take(&mut c.said);
        assert_eq!((s.tops_read, s.read, s.sun_only, s.nowhere, s.held), (0, 0, 3, 1, 0));
        c.looked = looked(64);
        c.count(66);
        assert_eq!(c.said.looks, 0);
        // What has not been bound for long goes as another comes.
        c.binds(sun, 100);
        assert_eq!(c.read, [(sun, 100)]);
    }

    /// The programs whose updates' corners are read are those whose declarations ask for them.
    #[test]
    fn the_programs_that_read_corners_say_so() {
        let folder = format!("{}/../../shaders/replace", env!("CARGO_MANIFEST_DIR"));
        let mut found: Vec<(String, Vec<u32>)> = Vec::new();
        for file in std::fs::read_dir(&folder).unwrap_or_else(|e| panic!("{folder}: {e}")).flatten() {
            let name = file.file_name().to_string_lossy().into_owned();
            let Some(hash) = name.strip_suffix(".compute.views") else { continue };
            let text = std::fs::read_to_string(file.path()).expect("its declarations");
            let views = text.lines().filter(|l| !l.starts_with('#') && l.split_whitespace().nth(3) == Some("positions"));
            let views: Vec<u32> = views.map(|l| l.split_whitespace().next().unwrap().parse().unwrap()).collect();
            if !views.is_empty() {
                found.push((hash.to_owned(), views));
            }
        }
        found.sort();
        let all = READ_CORNERS;
        let (ours, tracer) = all.split_at(all.len() - 1);
        assert_eq!(found, ours.iter().map(|p| (p.0.to_owned(), p.1.to_vec())).collect::<Vec<_>>());
        assert_eq!(tracer[0].0, "c397000000000001");
    }
}
