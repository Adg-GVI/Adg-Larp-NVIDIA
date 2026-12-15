//! Host buffers cut from heaps of ours, for the buffers a frame makes and
//! lets go.
//!
//! A committed buffer is an allocation of the graphics kernel's on
//! Microsoft's runtime (`crate::made`): made and freed every frame by the
//! hundred, they keep the card at paging work. A placed buffer is a piece of
//! a heap that stays: making one maps nothing, and letting it go gives its
//! piece back for the next. vkd3d-proton cuts its buffers so by itself.
//!
//! A piece is whole multiples of 64 KiB, the alignment D3D12 places a
//! buffer on; it is given back when the host destroys the buffer, by a
//! private-data object of the buffer's that the host releases then (as
//! `crate::host`'s `Gone`). The layer lets a buffer go only once the
//! submissions that name it have finished (`crate::host::retire`, a list's
//! reset), so a piece is never taken again while the card may use it.
//!
//! What a piece holds when it is taken again is what the buffer before it
//! held: a committed buffer starts zeroed, a placed one does not. So only
//! buffers whose taker writes every byte it reads later are cut here: upload
//! memory the CPU fills, read-back buffers a copy fills, ray tracing's
//! structures, scratch, decoded inputs, instance arrays and compacted sizes
//! (zeroed by their maker), and a list's indirect arguments. Host copies of
//! title memory, which are read where nothing was written, stay committed
//! (the fed graphics heap's is placed over a heap of its own, new and
//! zeroed: `Host::uav_buffer_in_heap`).
//!
//! A piece may also be taken with no buffer in it ([`Tiles`]): the memory
//! that tiles of a reserved buffer are mapped to, ray tracing's structure
//! memory and positions' pool (`crate::sparse`), whose takers write every
//! byte before it is read too.
//!
//! **Heaps go back.** A piece is taken from the fullest heap that has room
//! for it, so that pieces gather in few heaps and the others empty. A heap
//! with every piece free is released, but for one spare of each kind kept
//! empty for the next buffers: made and let go every frame, they would
//! otherwise make and release a heap at the boundary, also while the card's
//! use is past the layer's target, where it stays on a small card. So
//! memory the reserved buffers give back is the card's again, but for one
//! heap. A heap's number stays its own while it lives (pieces name it); a released
//! one's number is taken by the next heap made. Releasing is safe once every
//! piece is free: a buffer's piece is given back when the host destroys the
//! buffer, and a [`Tiles`] only once no tile is mapped to it and no
//! submission may use it.
//!
//! **The lock.** `TABLE` protects the table of heaps and their free pieces.
//! The driver call that makes a heap is made with no lock held; the heap is
//! installed under the lock afterwards, its number looked for again there
//! ([`take`]). A heap is released after the lock is let go ([`put_back`]).
//!
//! **One making a kind at a time** (CGBJ C3DROPIT). A take that finds no room
//! while a heap of its kind is being made waits for that one, or for a piece
//! given back meanwhile ([`Table::take`]). Each made its own before: 14 heaps
//! in one go after a jump, 22 held before and 21 after, in the second of a
//! frame of 1537 ms (c3dropit3; `crate::onemaking` says what asked for them).
//! Waiting cannot lock up: the maker needs no lock a waiter may hold, and runs
//! at normal priority until the others are told.
//!
//! **Ahead** (CGBJ C3DROPIT, cut `ahead`): where a kind has no room left for
//! the longest piece, a worker makes its next heap before a take finds none
//! (`crate::heapahead`, which says why that stays bounded).

use std::collections::BTreeMap;
use std::ffi::c_void;
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use std::sync::{Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use crate::onemaking::AtNormal;

use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::DXGI_SAMPLE_DESC;
use windows::core::{GUID, HRESULT, IUnknown, Interface};

/// A heap's size, and the largest buffer cut from one (larger ones are
/// committed, as before).
pub(crate) const HEAP: u64 = 128 << 20;
pub(crate) const MOST: u64 = 32 << 20;
/// What a buffer is placed on (`D3D12_DEFAULT_RESOURCE_PLACEMENT_ALIGNMENT`).
pub(crate) const STEP: u64 = 64 << 10;

/// Where a buffer's memory is and how it is reached.
#[derive(Clone, Copy, PartialEq, Eq)]
#[repr(usize)]
pub(crate) enum Kind {
    /// The card's memory; shaders may write it.
    Card = 0,
    /// Upload memory, mapped for writing.
    Upload = 1,
    /// Read-back memory.
    ReadBack = 2,
    /// System memory the CPU maps (write-back) and shaders read and write
    /// (`Host::shared_buffer`'s).
    Shared = 3,
}

impl Kind {
    /// Where its heaps lie, for `crate::hostmem`.
    fn place(self) -> crate::hostmem::Place {
        if self == Kind::Card { crate::hostmem::Place::Card } else { crate::hostmem::Place::Pc }
    }
}

pub(crate) struct Heap<H = ID3D12Heap> {
    heap: H,
    /// Free pieces: offset to length, none touching another.
    free: BTreeMap<u64, u64>,
    /// Their bytes.
    free_bytes: u64,
}

impl<H> Heap<H> {
    fn empty(&self) -> bool {
        self.free_bytes == HEAP
    }
}

/// The heaps of a kind (`H`: the host's heap; the rules on free pieces ask
/// nothing of it).
pub(crate) struct Pool<H = ID3D12Heap> {
    /// By number; `None`: released, the number free for the next heap made.
    heaps: Vec<Option<Heap<H>>>,
    /// Said once: no more heaps of this kind can be made.
    refused: bool,
    /// A heap is asked for ahead (`crate::heapahead`).
    ahead: bool,
    /// A heap is being made: the others wait for it ([`Table::take`]).
    making: bool,
}
// SAFETY: D3D12 heaps are free-threaded.
unsafe impl Send for Pool {}

/// Every kind's heaps, and the word that a making ended.
struct Table<H = ID3D12Heap> {
    pools: Mutex<[Pool<H>; 4]>,
    ended: Condvar,
}

static TABLE: Table = Table::new();

/// A piece taken: the heap, its number and the offset.
type Cut<H> = (H, usize, u64);

impl<H> Table<H> {
    const fn new() -> Table<H> {
        Table { pools: Mutex::new([const { Pool::new() }; 4]), ended: Condvar::new() }
    }

    fn lock(&self) -> MutexGuard<'_, [Pool<H>; 4]> {
        self.pools.lock().unwrap_or_else(|e| e.into_inner())
    }
}

impl<H: Clone> Table<H> {
    /// A piece of `len` bytes of a heap of `kind`, and how long it waited for
    /// another thread's making. `found` is told the pool it was cut from,
    /// under the lock. With no room, one thread makes a heap (`make`, with no
    /// lock held) and the others wait for it, then look again. `None`: there
    /// is no room and no heap can be made.
    fn take(
        &self,
        kind: usize,
        len: u64,
        found: impl FnOnce(&mut Pool<H>),
        make: impl FnOnce() -> Option<H>,
    ) -> (Option<Cut<H>>, Option<Duration>) {
        let mut since: Option<Instant> = None;
        let mut pools = self.lock();
        loop {
            let pool = &mut pools[kind];
            if let Some(piece) = pool.cut(len) {
                found(pool);
                return (Some(piece), since.map(|s| s.elapsed()));
            }
            if pool.refused {
                return (None, since.map(|s| s.elapsed()));
            }
            if !pool.making {
                pool.making = true;
                break;
            }
            since.get_or_insert_with(Instant::now);
            pools = self.ended.wait(pools).unwrap_or_else(|e| e.into_inner());
        }
        drop(pools);
        let waited = since.map(|s| s.elapsed());
        let making = Making { table: self, kind, _normal: AtNormal::new() };
        let heap = make();
        let mut pools = self.lock();
        let pool = &mut pools[kind];
        let piece = heap.map(|heap| {
            let number = pool.install(heap.clone(), len);
            (heap, number, 0)
        });
        pool.refused |= piece.is_none();
        drop(pools);
        drop(making);
        (piece, waited)
    }

    /// Puts the next heap of `kind` in the table empty (`make`, with no lock
    /// held), unless one is being made or is empty there. The heap made where
    /// one had emptied meanwhile: the caller lets it go.
    fn ahead(&self, kind: usize, make: impl FnOnce() -> Option<H>) -> Option<H> {
        let mut pools = self.lock();
        let pool = &mut pools[kind];
        if pool.making || pool.room().1 {
            pool.ahead = false;
            return None;
        }
        pool.making = true;
        drop(pools);
        let making = Making { table: self, kind, _normal: AtNormal::new() };
        let heap = make();
        let mut pools = self.lock();
        let pool = &mut pools[kind];
        pool.ahead = false;
        let spare = match heap {
            Some(heap) if !pool.room().1 => {
                pool.install(heap, 0);
                None
            }
            heap => heap,
        };
        drop(pools);
        drop(making);
        spare
    }
}

/// A making of a heap of `kind`, over when dropped: the others look again.
struct Making<'a, H> {
    table: &'a Table<H>,
    kind: usize,
    /// (Goes after the others are told.)
    _normal: AtNormal,
}

impl<H> Drop for Making<'_, H> {
    fn drop(&mut self) {
        self.table.lock()[self.kind].making = false;
        self.table.ended.notify_all();
    }
}

impl<H> Pool<H> {
    pub(crate) const fn new() -> Pool<H> {
        Pool { heaps: Vec::new(), refused: false, ahead: false, making: false }
    }

    /// A heap just made, with its first `len` bytes taken, under a free
    /// number, which is returned.
    pub(crate) fn install(&mut self, heap: H, len: u64) -> usize {
        let mut free = BTreeMap::new();
        if HEAP > len {
            free.insert(len, HEAP - len);
        }
        let made = Heap { heap, free, free_bytes: HEAP - len };
        match self.heaps.iter().position(Option::is_none) {
            Some(i) => {
                self.heaps[i] = Some(made);
                i
            }
            None => {
                self.heaps.push(Some(made));
                self.heaps.len() - 1
            }
        }
    }

    /// The kind's free bytes, and whether a heap of it is empty.
    pub(crate) fn room(&self) -> (u64, bool) {
        self.heaps.iter().flatten().fold((0, false), |(free, empty), h| (free + h.free_bytes, empty || h.empty()))
    }

    /// Whether a piece of `len` bytes would find room.
    pub(crate) fn fits(&self, len: u64) -> bool {
        self.heaps.iter().flatten().any(|h| h.free_bytes >= len && h.free.values().any(|&n| n >= len))
    }

    /// Heaps of it that are empty (its spare: one at most).
    #[cfg(test)]
    pub(crate) fn empties(&self) -> usize {
        self.heaps.iter().flatten().filter(|h| h.empty()).count()
    }

    /// Heaps held.
    pub(crate) fn held(&self) -> usize {
        self.heaps.iter().flatten().count()
    }
}

impl<H: Clone> Pool<H> {
    /// `len` bytes of the fullest heap with a free piece that long, first
    /// fit within it: the heap, its number and the offset.
    pub(crate) fn cut(&mut self, len: u64) -> Option<(H, usize, u64)> {
        let (_, i, at, n) = self
            .heaps
            .iter()
            .enumerate()
            .filter_map(|(i, h)| {
                let h = h.as_ref()?;
                let (&at, &n) = h.free.iter().find(|&(_, &n)| n >= len)?;
                Some((h.free_bytes, i, at, n))
            })
            .min_by_key(|&(free, ..)| free)?;
        let h = self.heaps[i].as_mut()?;
        h.free.remove(&at);
        if n > len {
            h.free.insert(at + len, n - len);
        }
        h.free_bytes -= len;
        Some((h.heap.clone(), i, at))
    }

    /// A piece free again: joined with the free pieces beside it. The heap
    /// it leaves empty, out of the table, unless it is the kind's spare.
    pub(crate) fn back(&mut self, heap: usize, mut at: u64, mut len: u64) -> Option<Heap<H>> {
        let Some(Some(h)) = self.heaps.get_mut(heap) else { return None };
        h.free_bytes += len;
        if let Some((&before, &n)) = h.free.range(..at).next_back()
            && before + n == at
        {
            h.free.remove(&before);
            at = before;
            len += n;
        }
        if let Some(&n) = h.free.get(&(at + len)) {
            h.free.remove(&(at + len));
            len += n;
        }
        h.free.insert(at, len);
        let other_empty = || self.heaps.iter().enumerate().any(|(i, h)| i != heap && h.as_ref().is_some_and(Heap::empty));
        if self.heaps[heap].as_ref().is_some_and(Heap::empty) && other_empty() { self.heaps[heap].take() } else { None }
    }
}

/// Buffers placed, buffers given back, pieces lost (a buffer that took no
/// private data), heaps released.
static COUNT: [AtomicU64; 4] = [const { AtomicU64::new(0) }; 4];

/// A piece of `len` bytes of a heap of `kind`: the heap, its number and the
/// offset. Taken from the fullest heap with a free piece that long (module
/// comment, "Heaps go back"), first fit within it; a heap is made when none
/// has room.
///
/// `TABLE` protects the table only: the heap is made with no lock held, so
/// that a creation (a driver call of 128 MiB) never holds up the buffers the
/// host gives back ([`put_back`]) or another take that finds room. The made
/// heap is then installed under the lock, in a free number looked for again
/// (one may have been released meanwhile), with its first piece cut from it.
/// A heap is in `TABLE` only once installed, so nothing cuts from it or
/// releases it before. Takes short of room at once share one making (module
/// comment, "One making a kind at a time").
#[track_caller]
fn take(device: &ID3D12Device, kind: Kind, len: u64) -> Option<(ID3D12Heap, usize, u64)> {
    let mut tried = false;
    let mut made = false;
    let (piece, waited) = TABLE.take(
        kind as usize,
        len,
        |pool| {
            // CGBJ C3DROPIT: the next heap made before a take finds no room.
            let ask = crate::sixty::cut(crate::sixty::CUT_AHEAD) && !pool.refused && !pool.ahead && crate::heapahead::low(pool);
            if ask {
                pool.ahead = crate::heapahead::ask(kind);
            }
        },
        || {
            tried = true;
            let at = crate::copyline::begin();
            let heap = heap_of(device, kind)?;
            crate::copyline::heap(at, false);
            crate::copyline::heap_kind(kind as usize);
            // (Counted before it is in the table: a return may follow at once.)
            crate::hostmem::heap_of_pieces(kind.place(), HEAP);
            crate::host::name(&heap, || "a heap of placed buffers".into());
            made = true;
            Some(heap)
        },
    );
    if let Some(waited) = waited {
        crate::copyline::heap_waited(waited);
    }
    if made {
        crate::made::at("heap of placed buffers", HEAP);
    } else if tried {
        tracing::warn!(kind = kind as usize, "no heap for placed buffers: buffers of this kind are committed from now on");
    }
    piece
}

/// A new heap of `kind`, not in the table.
fn heap_of(device: &ID3D12Device, kind: Kind) -> Option<ID3D12Heap> {
    let desc = D3D12_HEAP_DESC {
        SizeInBytes: HEAP,
        Properties: match kind {
            Kind::Card => D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_DEFAULT, ..Default::default() },
            Kind::Upload => D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_UPLOAD, ..Default::default() },
            Kind::ReadBack => D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_READBACK, ..Default::default() },
            Kind::Shared => D3D12_HEAP_PROPERTIES {
                Type: D3D12_HEAP_TYPE_CUSTOM,
                CPUPageProperty: D3D12_CPU_PAGE_PROPERTY_WRITE_BACK,
                MemoryPoolPreference: D3D12_MEMORY_POOL_L0,
                ..Default::default()
            },
        },
        Alignment: 0,
        Flags: D3D12_HEAP_FLAG_ALLOW_ONLY_BUFFERS,
    };
    let mut heap: Option<ID3D12Heap> = None;
    // SAFETY: plain creation.
    unsafe { device.CreateHeap(&desc, &mut heap) }.ok().and(heap)
}

/// CGBJ C3DROPIT: makes the next heap of `kind` (`crate::heapahead`'s
/// worker), with no lock held, and puts it in the table empty, unless one is
/// empty or being made there. One that cannot be made is left to the take that
/// needs it, which says so.
pub(crate) fn make_ahead(device: &ID3D12Device, kind: Kind) {
    // (Asked before the others are made to wait.)
    let may = kind != Kind::Card || crate::cardmem::may_grow(HEAP);
    let spare = TABLE.ahead(kind as usize, || {
        if !may {
            return None;
        }
        let at = crate::copyline::begin();
        let heap = heap_of(device, kind)?;
        crate::copyline::heap(at, true);
        crate::made::at("heap of placed buffers", HEAP);
        crate::host::name(&heap, || "a heap of placed buffers".into());
        // (Counted before it is in the table: a take and its return may follow at once.)
        crate::hostmem::heap_of_pieces(kind.place(), HEAP);
        Some(heap)
    });
    if let Some(heap) = spare {
        crate::copyline::heap_spare();
        crate::hostmem::heap_of_pieces_gone(kind.place(), HEAP);
        drop(heap);
    }
}

/// Gives a placed buffer's piece back ([`put_back`]), counted.
fn give(kind: usize, heap: usize, at: u64, len: u64) {
    put_back(kind, heap, at, len);
    COUNT[1].fetch_add(1, Ordering::Relaxed);
}

/// A piece free again: joined with the free pieces beside it. A heap it
/// leaves empty is released unless it is its kind's spare (module comment,
/// "Heaps go back").
fn put_back(kind: usize, heap: usize, at: u64, len: u64) {
    let (released, awaited) = {
        let mut pools = TABLE.lock();
        (pools[kind].back(heap, at, len), pools[kind].making)
    };
    if awaited {
        TABLE.ended.notify_all();
    }
    // Dropped outside the lock: the host's release of the heap.
    if let Some(h) = released {
        let place = if kind == Kind::Card as usize { crate::hostmem::Place::Card } else { crate::hostmem::Place::Pc };
        crate::hostmem::heap_of_pieces_gone(place, HEAP);
        COUNT[3].fetch_add(1, Ordering::Relaxed);
        drop(h);
    }
}

/// The piece a placed buffer lies in, given back when the host destroys the
/// buffer: private data of the buffer, a minimal COM object (its first
/// field the table of `IUnknown`'s three methods). Its bytes are counted in
/// `pool` (`crate::hostmem`) while it is taken.
#[repr(C)]
struct Piece {
    methods: &'static Methods,
    refs: AtomicU32,
    pool: crate::hostmem::Pool,
    kind: Kind,
    heap: usize,
    at: u64,
    len: u64,
}

#[repr(C)]
struct Methods {
    query: unsafe extern "system" fn(*mut c_void, *const GUID, *mut *mut c_void) -> HRESULT,
    add_ref: unsafe extern "system" fn(*mut c_void) -> u32,
    release: unsafe extern "system" fn(*mut c_void) -> u32,
}

static METHODS: Methods = Methods { query: Piece::query, add_ref: Piece::add_ref, release: Piece::release };

/// The key of a [`Piece`] in a buffer's private data.
const KEY: GUID = GUID::from_u128(0x8f3a_2c51_6d0b_4e7a_9c14_5b2e_71d8_a6f3);

impl Piece {
    unsafe extern "system" fn query(this: *mut c_void, iid: *const GUID, out: *mut *mut c_void) -> HRESULT {
        let _api = api!("heaps::query"); // CGBJ C3MAP
        if out.is_null() {
            return windows::Win32::Foundation::E_POINTER;
        }
        // SAFETY: the caller's pointers; `this` is a live `Piece`.
        unsafe {
            if !iid.is_null() && *iid == IUnknown::IID {
                Piece::add_ref(this);
                *out = this;
                return windows::Win32::Foundation::S_OK;
            }
            *out = std::ptr::null_mut();
        }
        windows::Win32::Foundation::E_NOINTERFACE
    }

    unsafe extern "system" fn add_ref(this: *mut c_void) -> u32 {
        let _api = api!("heaps::add_ref"); // CGBJ C3MAP
        // SAFETY: a live `Piece`.
        unsafe { &*this.cast::<Piece>() }.refs.fetch_add(1, Ordering::Relaxed) + 1
    }

    unsafe extern "system" fn release(this: *mut c_void) -> u32 {
        let _api = api!("heaps::release"); // CGBJ C3MAP
        // SAFETY: a live `Piece`.
        let left = unsafe { &*this.cast::<Piece>() }.refs.fetch_sub(1, Ordering::AcqRel) - 1;
        if left == 0 {
            // SAFETY: the last reference: made by `Box::into_raw` in `buffer`.
            let piece = unsafe { Box::from_raw(this.cast::<Piece>()) };
            crate::hostmem::piece_back(piece.pool, piece.kind.place(), piece.len);
            give(piece.kind as usize, piece.heap, piece.at, piece.len);
        }
        left
    }
}

/// A buffer of `size` bytes of `kind` for `pool`, placed in a heap of ours,
/// starting in `state` with `flags`; `None` where it is too large for one
/// or no heap can be made (the caller makes a committed one, as before).
/// Its bytes are not zeroed.
#[track_caller]
pub(crate) fn buffer(
    device: &ID3D12Device,
    kind: Kind,
    pool: crate::hostmem::Pool,
    size: u64,
    state: D3D12_RESOURCE_STATES,
    flags: D3D12_RESOURCE_FLAGS,
) -> Option<ID3D12Resource> {
    let len = size.max(1).next_multiple_of(STEP);
    if len > MOST {
        return None;
    }
    let (heap, number, at) = take(device, kind, len)?;
    let desc = D3D12_RESOURCE_DESC {
        Dimension: D3D12_RESOURCE_DIMENSION_BUFFER,
        Width: size.max(1),
        Height: 1,
        DepthOrArraySize: 1,
        MipLevels: 1,
        SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
        Layout: D3D12_TEXTURE_LAYOUT_ROW_MAJOR,
        Flags: flags,
        ..Default::default()
    };
    let mut made: Option<ID3D12Resource> = None;
    // SAFETY: a heap of ours and a piece of it nothing else lies in.
    let placed = unsafe { device.CreatePlacedResource(&heap, at, &desc, state, None, &mut made) };
    let Some(buffer) = placed.as_ref().ok().and(made) else {
        give(kind as usize, number, at, len);
        static SAID: std::sync::Once = std::sync::Once::new();
        SAID.call_once(|| {
            tracing::warn!(
                error = ?placed.err(),
                size,
                kind = kind as usize,
                "a buffer could not be placed in a heap of ours: committed instead (said once)"
            );
        });
        return None;
    };
    let piece = Box::into_raw(Box::new(Piece {
        methods: &METHODS,
        refs: AtomicU32::new(1),
        pool,
        kind,
        heap: number,
        at,
        len,
    }));
    // SAFETY: a COM object of ours, its first field its method table; the
    // `IUnknown` made here owns the reference it was made with.
    let unknown = unsafe { IUnknown::from_raw(piece.cast()) };
    // SAFETY: a plain call on a live buffer; the host takes a reference of
    // its own, and releases it when it destroys the buffer.
    if unsafe { buffer.SetPrivateDataInterface(&KEY, &unknown) }.is_err() {
        // The piece is given back when `unknown` goes, right here: keep it
        // out of the heap instead, so that nothing else is placed in it
        // while this buffer lives.
        std::mem::forget(unknown);
        COUNT[2].fetch_add(1, Ordering::Relaxed);
    }
    // Counted while taken; a lost piece stays counted, as it stays taken.
    crate::hostmem::piece(pool, kind.place(), len);
    COUNT[0].fetch_add(1, Ordering::Relaxed);
    Some(buffer)
}

/// A piece of a heap of ours with no buffer placed in it: memory that tiles of a reserved
/// resource are mapped to (`crate::sparse`). Counted in its pool (`crate::hostmem`) while it is
/// held, and given back when it is dropped: its holder drops it only once no tile is mapped to
/// it and no submission that may use it is running, so a piece is never another buffer's while
/// the card may reach it through a mapping.
/// A piece that was one buffer's is another's only in a later submission: D3D12 needs no
/// aliasing barrier there ("the synchronization definition of ExecuteCommandLists is equivalent
/// to an aliasing barrier", `CreatePlacedResource`), and a buffer needs no initialization.
pub(crate) struct Tiles {
    heap: ID3D12Heap,
    number: usize,
    at: u64,
    len: u64,
    kind: Kind,
    pool: crate::hostmem::Pool,
}

// SAFETY: D3D12 heaps are free-threaded.
unsafe impl Send for Tiles {}
// SAFETY: as above.
unsafe impl Sync for Tiles {}

impl Tiles {
    /// The heap it lies in.
    pub(crate) fn heap(&self) -> &ID3D12Heap {
        &self.heap
    }

    /// Its offset in the heap, in bytes (on 64 KiB, a tile's size).
    pub(crate) fn at(&self) -> u64 {
        self.at
    }
}

impl Drop for Tiles {
    fn drop(&mut self) {
        crate::hostmem::piece_back(self.pool, self.kind.place(), self.len);
        put_back(self.kind as usize, self.number, self.at, self.len);
    }
}

/// A piece of `len` bytes (whole 64 KiB tiles, at most the largest piece a buffer is cut from)
/// of a heap of `kind` for `pool`, with no buffer in it; `None` where it is larger or no heap
/// has room and none can be made.
pub(crate) fn tiles(device: &ID3D12Device, kind: Kind, pool: crate::hostmem::Pool, len: u64) -> Option<Tiles> {
    if len == 0 || !len.is_multiple_of(STEP) || len > MOST {
        return None;
    }
    let (heap, number, at) = take(device, kind, len)?;
    crate::hostmem::piece(pool, kind.place(), len);
    Some(Tiles { heap, number, at, len, kind, pool })
}

/// For the line of `crate::made`: buffers placed and given back since the
/// start, pieces lost, heaps held, heaps released since the start.
pub(crate) fn counts() -> [u64; 5] {
    let heaps = TABLE.lock().iter().map(|p| p.held() as u64).sum();
    [
        COUNT[0].load(Ordering::Relaxed),
        COUNT[1].load(Ordering::Relaxed),
        COUNT[2].load(Ordering::Relaxed),
        heaps,
        COUNT[3].load(Ordering::Relaxed),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Barrier;
    use std::sync::atomic::AtomicUsize;

    // SAFETY: the tests' heaps are plain numbers.
    unsafe impl Send for Pool<usize> {}
    // SAFETY: as above.
    unsafe impl Send for Pool<u32> {}

    /// `n` threads take `len` bytes of one kind at once from `table`, a making
    /// taking a while: how many heaps were made, the pieces, how many waited.
    fn burst(table: &Table<usize>, n: usize, len: u64, fails: bool) -> (usize, Vec<Option<(usize, u64)>>, usize) {
        let (makes, start) = (AtomicUsize::new(0), Barrier::new(n));
        let got: Vec<_> = std::thread::scope(|s| {
            let threads: Vec<_> = (0..n)
                .map(|_| {
                    s.spawn(|| {
                        start.wait();
                        table.take(
                            1,
                            len,
                            |_| (),
                            || {
                                std::thread::sleep(Duration::from_millis(40));
                                let heap = makes.fetch_add(1, Ordering::Relaxed);
                                (!fails).then_some(heap)
                            },
                        )
                    })
                })
                .collect();
            threads.into_iter().map(|t| t.join().expect("a take")).collect()
        });
        let waited = got.iter().filter(|g| g.1.is_some()).count();
        (makes.into_inner(), got.into_iter().map(|g| g.0.map(|(_, number, at)| (number, at))).collect(), waited)
    }

    /// A jump's burst (c3dropit3: 14 takes short of room at once made 14 heaps):
    /// the takes share makings, each gets a piece of its own.
    #[test]
    fn takes_short_of_room_at_once_share_one_making() {
        for (len, heaps) in [(1 << 20, 1), (MOST, 4)] {
            let table = Table::new();
            let (made, pieces, waited) = burst(&table, 14, len, false);
            assert!(made == heaps && (1..14).contains(&waited), "pieces of {len}: {made} made, {waited} waited");
            let mut pieces: Vec<_> = pieces.into_iter().map(|p| p.expect("a piece")).collect();
            pieces.sort_unstable();
            pieces.dedup();
            assert_eq!(pieces.len(), 14, "each its own");
            let pool = &mut table.lock()[1];
            assert!(pool.held() == heaps && !pool.making);
            // All back: one heap stays, the spare.
            for (number, at) in pieces {
                pool.back(number, at, len);
            }
            assert_eq!((pool.held(), pool.empties()), (1, 1));
        }
    }

    /// A heap that cannot be made is tried once; nobody is left waiting.
    #[test]
    fn a_making_that_fails_ends_every_wait() {
        let table = Table::new();
        let (made, pieces, _) = burst(&table, 14, STEP, true);
        assert!(made == 1 && pieces.iter().all(Option::is_none));
    }

    /// A take waits for the heap being made ahead and cuts from it; one that
    /// could not be made ahead is made by the take.
    #[test]
    fn a_take_waits_for_the_heap_made_ahead() {
        for made_ahead in [true, false] {
            let table: Table<u32> = Table::new();
            let began = Barrier::new(2);
            let (piece, _) = std::thread::scope(|s| {
                s.spawn(|| {
                    let spare = table.ahead(0, || {
                        began.wait();
                        std::thread::sleep(Duration::from_millis(40));
                        made_ahead.then_some(7)
                    });
                    assert_eq!(spare, None);
                });
                began.wait();
                table.take(0, STEP, |_| (), || Some(8))
            });
            assert_eq!(piece, Some((if made_ahead { 7 } else { 8 }, 0, 0)));
            assert_eq!(table.lock()[0].held(), 1);
        }
    }
}
