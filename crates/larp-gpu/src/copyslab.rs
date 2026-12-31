//! Host copies of small title buffers cut from standing heaps (cut `slabs`,
//! `crate::sixty::CUT_SLABS`).
//!
//! Ported from the cnf-extras public package's `crates/larp-gpu/src/copyslab.rs`
//! (`LARP_COPY_SLABS`, with the stock kept ahead of bursts; GPL-3.0-or-later,
//! as this workspace); docs/topics/dropit-ports.md "Third: long frames while
//! the city streams in".
//!
//! A title buffer's host copy is made at its first use, on the recording
//! thread that meets it, as a committed buffer: a call into the graphics
//! kernel, which the long heap passes of c3beat1 waited in for about half
//! their time. Here a worker makes heaps ahead and places a buffer of each
//! piece, and a copy takes one that is ready.
//!
//! **A piece is a buffer of its own**, of exactly the width the committed
//! copy has (a class for each multiple of 64 KiB under 1 MiB): every bind,
//! view and range copy of a copy begins at its buffer's offset 0, and a
//! view's first element could not say the offset of a range of a larger
//! buffer for every stride. Buffers placed beside each other need no
//! barrier (`crate::heaps` `Tiles`).
//!
//! **Two kinds**: the PC's memory (`crate::shadow` `mirrored`; mapped for
//! the run) and the card's (`Shadow::uploaded_copy`, `Shadow::owned_copy`).
//!
//! **Zeroed, as a committed buffer starts.** A heap is made zeroed, so a
//! piece never handed out is. One that comes back in the PC's memory is
//! zeroed by the worker, or by the asking thread where the stock has only
//! such. One in the card's memory holds what its last copy left: its next
//! copy's first upload writes it whole ([`Slab::fill`], `crate::shadow`
//! `lookup`), ahead of every list that may read it: the title's bytes and
//! zeros after them, or, where there are none or no upload memory for them,
//! zeros out of one standing buffer of them. Until that buffer is made no
//! piece comes back on the card, so a copy never shows another's bytes.
//!
//! **A piece goes to another copy only once nothing names it.** A dropped
//! [`Slab`] parks its piece; the worker looks for the parked ones whose
//! buffer has no reference but the piece's own (no copy, no view slot, no
//! list, no flight: each holds one), retires them behind the submissions
//! started by then (`crate::host::retire`), and only what comes out of there
//! with that still so is in stock again.
//!
//! **Bounds.** The heaps stay for the run: at most [`PC_MOST`] in the PC's
//! memory and [`CARD_MOST`] on the card, where one is made only while the
//! card's use stays under the layer's target with it
//! (`crate::cardmem::may_grow`). They are counted whole with the host copies
//! (`crate::hostmem::Pool::Copies`), so the pieces are not counted again.
//! Past the bounds, and where the stock is out, a copy is committed as
//! without the cut. (C3HUNT: the card's bound was half the reference's, and
//! play at the doubled object distance reaches it: up to 566 copies in five
//! seconds were committed past it, 1 ms each on average and 19 at most. That
//! some of those made the heap pass hold the picks' lock for the 93 and 99 ms
//! a submission waited for it at two jumps of c3hunt24 is inferred until a
//! run's `picks_wait_by=` names the holder: beside its 566 and its 395 no wait
//! passed 21 ms. `slabroom=0` in a trial has the bound as it was: [`roomy`],
//! docs/topics/card-memory.md "Copies past the heaps' bound".) The pieces in
//! use take what the committed copies would (64 KiB is a committed buffer's
//! step too): what the heaps add is the stock, kept at a few heaps of a class
//! at most ([`low_water`]).
//!
//! The cut may change at any time: it decides only where the next copy comes
//! from; a piece handed out comes back the same way under either state. The
//! heaps are there from the start where the run asks for the cut in any pass
//! ([`prepare`]). The worker runs below normal priority: it makes, looks and
//! zeroes with no lock held, and holds a class's for moving lists; an ask
//! that finds it held goes on without a piece.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::sync::{Condvar, Mutex, MutexGuard, OnceLock};
use std::time::{Duration, Instant};

use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::DXGI_SAMPLE_DESC;

use crate::hostmem::Pool;

/// What a buffer is placed on, and the step of a copy's size.
const STEP: u64 = 64 << 10;
/// Classes of pieces: 64 KiB to 960 KiB (from 1 MiB a copy is committed).
const CLASSES: usize = 15;
/// The heaps' bytes at most, pieces in use and in stock together. On the
/// card as the reference has it: 16,384 copies of 64 KiB.
const PC_MOST: u64 = 256 << 20;
const CARD_MOST: u64 = 1 << 30;
/// What it was on the card until C3HUNT, and is by `slabroom=0` in a trial.
const CARD_MOST_WAS: u64 = 512 << 20;
/// Pieces placed before they go to the stock together.
const BATCH: usize = 32;
/// Heaps of a class the worker makes in one turn at most.
const HEAPS_A_TURN: usize = 4;
/// The window the bursts of asks are counted in.
const WINDOW: Duration = Duration::from_millis(250);

/// Whether the card's heaps may pass [`CARD_MOST_WAS`]. Where not, no heap is
/// made past it, and a piece of one made before is not handed out: the two
/// states compare by turns in one run, whichever came first.
fn roomy() -> bool {
    crate::trial::on(crate::trial::Name::SlabRoom, true)
}

/// Where a piece lies.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(usize)]
pub(crate) enum Place {
    Pc = 0,
    Card = 1,
}

/// The class of a copy of `size` bytes, if it has one.
fn class_of(size: u64) -> Option<usize> {
    (size > 0 && size.is_multiple_of(STEP) && size / STEP <= CLASSES as u64).then(|| (size / STEP - 1) as usize)
}

/// The bytes of a piece of class `i`.
fn class_bytes(i: usize) -> u64 {
    (i as u64 + 1) * STEP
}

/// Pieces in a heap of class `i`: about 4 MiB in the PC's memory; on the
/// card 16 MiB for 64 KiB, nearly all the copies there (the reference: 16,491
/// of 16,510), and 2 MiB for the others; never fewer than 4.
fn per_heap(place: Place, i: usize) -> u64 {
    let bytes: u64 = match place {
        Place::Pc => 4 << 20,
        Place::Card if i == 0 => 16 << 20,
        Place::Card => 2 << 20,
    };
    (bytes / class_bytes(i)).max(4)
}

/// The stock a class is filled to: its base and a quarter heap, raised to
/// twice the most asks a window had lately when bursts ask for more, at most
/// four heaps.
fn low_water(per_heap: u64, base: u64, peak: u64) -> u64 {
    (base + per_heap / 4).max(peak.saturating_mul(2)).min(per_heap * 4)
}

/// The peak after a window of `asks`: those if more, else an eighth lower.
fn decayed(peak: u64, asks: u64) -> u64 {
    asks.max(peak - peak / 8)
}

/// A placed buffer of its class.
struct Piece {
    buffer: ID3D12Resource,
    /// Its mapping in the PC's memory; null on the card.
    data: *mut u8,
    /// Never handed out: zero as its heap was made.
    fresh: bool,
    /// Of a heap past [`CARD_MOST_WAS`] ([`roomy`]).
    past: bool,
}

// SAFETY: D3D12 resources are free-threaded; `data` maps `buffer` and lives
// as long as it.
unsafe impl Send for Piece {}

/// The pieces of a class in one place, each in one of the lists or counted
/// `out` (a copy has it) or `coming` (retired, or being zeroed).
#[derive(Default)]
struct Class {
    free: Vec<Piece>,
    /// Free, of heaps past [`CARD_MOST_WAS`]: handed out only where no other
    /// is free, which is where the old bound left a copy to be committed.
    free_past: Vec<Piece>,
    /// In the PC's memory: free, not zeroed yet.
    dirty: Vec<Piece>,
    /// Let go by their copy; something may still name them.
    parked: Vec<Piece>,
    out: u64,
    coming: u64,
    made: u64,
    asked: u64,
    served: u64,
    missed: u64,
}

impl Class {
    fn give(&mut self, piece: Piece) {
        if piece.past { self.free_past.push(piece) } else { self.free.push(piece) }
    }

    /// The newest free piece, and where `roomy` one past the old bound once
    /// there is no other.
    fn free_piece(&mut self, roomy: bool) -> Option<Piece> {
        self.free.pop().or_else(|| if roomy { self.free_past.pop() } else { None })
    }

    /// How many [`Class::free_piece`] has.
    fn ready(&self, roomy: bool) -> u64 {
        (self.free.len() + if roomy { self.free_past.len() } else { 0 }) as u64
    }
}

pub(crate) struct Slabs {
    /// By place, then class.
    classes: [[Mutex<Class>; CLASSES]; 2],
    bytes: [AtomicU64; 2],
    /// Whether the class is stocked: a copy asked for one, or from the start.
    wanted: [[AtomicBool; CLASSES]; 2],
    /// Asks in the window under way, and the decaying peak of a window's.
    asks: [[AtomicU64; CLASSES]; 2],
    peaks: [[AtomicU64; CLASSES]; 2],
    window: Mutex<Instant>,
    /// The heaps, kept for the run.
    heaps: Mutex<Vec<ID3D12Heap>>,
    wake: (Mutex<bool>, Condvar),
    /// Pieces in stock that something held at their hand-out (a fault).
    busy: AtomicU64,
    /// Misses at the bound, and pieces zeroed by the asking thread.
    over_bound: AtomicU64,
    zeroed_here: AtomicU64,
    /// Pieces handed out of heaps past [`CARD_MOST_WAS`], where no other was
    /// free: each would have been committed.
    past: AtomicU64,
    /// Heaps made and the nanoseconds that took, their pieces' placing with
    /// it; the longest since the line before.
    makings: [AtomicU64; 2],
    making_top: AtomicU64,
    /// Asks that found their class's lock held.
    contended: AtomicU64,
    /// Zeros, as long as the longest piece, in upload memory ([`Slab::fill`]).
    zeros: OnceLock<ID3D12Resource>,
}

// SAFETY: D3D12 heaps are free-threaded; the rest is behind locks or atomic.
unsafe impl Send for Slabs {}
// SAFETY: as above.
unsafe impl Sync for Slabs {}

/// The pieces of one place over its classes, for the line
/// (`crate::copyline`).
#[derive(Clone, Default)]
pub(crate) struct KindBooks {
    pub(crate) made: u64,
    pub(crate) free: u64,
    pub(crate) dirty: u64,
    pub(crate) parked: u64,
    pub(crate) coming: u64,
    pub(crate) out: u64,
    pub(crate) asked: u64,
    pub(crate) served: u64,
    pub(crate) missed: u64,
    pub(crate) bytes: u64,
}

/// The stock's figures: the PC's memory, then the card's.
#[derive(Clone, Default)]
pub(crate) struct Books {
    pub(crate) kinds: [KindBooks; 2],
    pub(crate) busy: u64,
    over_bound: u64,
    zeroed_here: u64,
    past: u64,
    makings: [u64; 2],
    contended: u64,
}

/// Of them, what the line shows since the one before.
#[derive(Clone, Copy, Default)]
pub(crate) struct Totals {
    pub(crate) missed: u64,
    pub(crate) over_bound: u64,
    pub(crate) zeroed_here: u64,
    pub(crate) past: u64,
    pub(crate) heaps: u64,
    pub(crate) heap_ns: u64,
    pub(crate) contended: u64,
}

impl Books {
    pub(crate) fn totals(&self) -> Totals {
        Totals {
            missed: self.kinds.iter().map(|k| k.missed).sum(),
            over_bound: self.over_bound,
            zeroed_here: self.zeroed_here,
            past: self.past,
            heaps: self.makings[0],
            heap_ns: self.makings[1],
            contended: self.contended,
        }
    }
}

impl Slabs {
    fn new() -> Slabs {
        Slabs {
            classes: std::array::from_fn(|_| std::array::from_fn(|_| Mutex::default())),
            bytes: [const { AtomicU64::new(0) }; 2],
            wanted: [const { [const { AtomicBool::new(false) }; CLASSES] }; 2],
            asks: [const { [const { AtomicU64::new(0) }; CLASSES] }; 2],
            peaks: [const { [const { AtomicU64::new(0) }; CLASSES] }; 2],
            window: Mutex::new(Instant::now()),
            heaps: Mutex::new(Vec::new()),
            wake: (Mutex::new(false), Condvar::new()),
            busy: AtomicU64::new(0),
            over_bound: AtomicU64::new(0),
            zeroed_here: AtomicU64::new(0),
            past: AtomicU64::new(0),
            makings: [const { AtomicU64::new(0) }; 2],
            making_top: AtomicU64::new(0),
            contended: AtomicU64::new(0),
            zeros: OnceLock::new(),
        }
    }

    fn class(&self, place: Place, i: usize) -> MutexGuard<'_, Class> {
        self.classes[place as usize][i].lock().unwrap_or_else(|e| e.into_inner())
    }

    fn low(&self, place: Place, i: usize) -> u64 {
        let per = per_heap(place, i);
        let base = match place {
            Place::Pc => per / 4 + 1,
            Place::Card => per / 2,
        };
        low_water(per, base, self.peaks[place as usize][i].load(Relaxed))
    }

    /// Whether another heap of class `i` stays in the bound.
    fn room(&self, place: Place, i: usize, roomy: bool) -> bool {
        let most = match place {
            Place::Pc => PC_MOST,
            Place::Card if roomy => CARD_MOST,
            Place::Card => CARD_MOST_WAS,
        };
        self.bytes[place as usize].load(Relaxed) + class_bytes(i) * per_heap(place, i) <= most
    }

    fn nudge(&self) {
        *self.wake.0.lock().unwrap_or_else(|e| e.into_inner()) = true;
        self.wake.1.notify_one();
    }

    /// A piece for a copy of `size` bytes; `None` where the stock has none
    /// (counted) or the size has no class.
    fn take(&'static self, place: Place, size: u64) -> Option<Slab> {
        self.take_of(place, size, roomy())
    }

    /// [`Slabs::take`], out of heaps past [`CARD_MOST_WAS`] too where `roomy`.
    fn take_of(&'static self, place: Place, size: u64, roomy: bool) -> Option<Slab> {
        let i = class_of(size)?;
        self.wanted[place as usize][i].store(true, Relaxed);
        self.asks[place as usize][i].fetch_add(1, Relaxed);
        let low = self.low(place, i);
        let (got, stock) = {
            let Some(mut c) = crate::bufahead::quick(&self.classes[place as usize][i]) else {
                self.contended.fetch_add(1, Relaxed);
                return None;
            };
            c.asked += 1;
            let got = loop {
                let next = match c.free_piece(roomy) {
                    Some(piece) => Some((piece, false)),
                    None => c.dirty.pop().map(|piece| (piece, true)),
                };
                let Some((piece, zero)) = next else { break None };
                if crate::host::references(&piece.buffer) == 1 {
                    break Some((piece, zero));
                }
                // Something took a reference on a piece nothing named: left
                // out until it lets go (the line's check says so).
                self.busy.fetch_add(1, Relaxed);
                c.parked.push(piece);
            };
            if got.is_some() {
                c.served += 1;
                c.out += 1;
            } else {
                c.missed += 1;
            }
            (got, c.ready(roomy))
        };
        if stock <= low {
            self.nudge();
        }
        let Some((piece, zero)) = got else {
            if !self.room(place, i, roomy) {
                self.over_bound.fetch_add(1, Relaxed);
            }
            return None;
        };
        self.past.fetch_add(u64::from(piece.past), Relaxed);
        if zero {
            zeroed(&piece, class_bytes(i));
            self.zeroed_here.fetch_add(1, Relaxed);
        }
        Some(Slab { slabs: self, piece: Some(piece), place, class: i })
    }

    /// A turn of the worker: what came back goes on its way to the stock,
    /// and a class under its low-water mark gets heaps. `may`: whether the
    /// card may grow by so many bytes.
    fn turn(&'static self, device: &ID3D12Device, may: impl Fn(u64) -> bool) {
        {
            let mut window = self.window.lock().unwrap_or_else(|e| e.into_inner());
            if window.elapsed() >= WINDOW {
                *window = Instant::now();
                for (asks, peak) in self.asks.iter().flatten().zip(self.peaks.iter().flatten()) {
                    peak.store(decayed(peak.load(Relaxed), asks.swap(0, Relaxed)), Relaxed);
                }
            }
        }
        if self.zeros.get().is_none()
            && let Some(zeros) = zeros(device)
        {
            let _ = self.zeros.set(zeros);
        }
        // (The card's first: their asks come in the larger bursts.)
        for place in [Place::Card, Place::Pc] {
            for i in 0..CLASSES {
                self.back_to_stock(place, i);
                if !self.wanted[place as usize][i].load(Relaxed) {
                    continue;
                }
                for _ in 0..HEAPS_A_TURN {
                    let stock = {
                        let c = self.class(place, i);
                        c.ready(true) + c.dirty.len() as u64
                    };
                    let bytes = class_bytes(i) * per_heap(place, i);
                    if stock >= self.low(place, i)
                        || !self.room(place, i, roomy())
                        || (place == Place::Card && !may(bytes))
                        || !self.heap(device, place, i)
                    {
                        break;
                    }
                }
            }
        }
    }

    /// The parked pieces nothing names any more are retired, and the dirty
    /// ones zeroed (on the card only once there are zeros to fill them with).
    /// The class's lock is held to take the lists and to give back, not for
    /// the work between.
    fn back_to_stock(&'static self, place: Place, i: usize) {
        let (parked, dirty) = {
            let mut c = self.class(place, i);
            if c.parked.is_empty() && c.dirty.is_empty() || place == Place::Card && self.zeros.get().is_none() {
                return;
            }
            c.coming += (c.parked.len() + c.dirty.len()) as u64;
            (std::mem::take(&mut c.parked), std::mem::take(&mut c.dirty))
        };
        let (unnamed, named): (Vec<Piece>, Vec<Piece>) =
            parked.into_iter().partition(|p| crate::host::references(&p.buffer) == 1);
        for piece in &dirty {
            zeroed(piece, class_bytes(i));
        }
        {
            let mut c = self.class(place, i);
            c.coming -= (named.len() + dirty.len()) as u64;
            c.parked.extend(named);
            c.free.extend(dirty);
        }
        for piece in unnamed {
            crate::host::retire(Back { slabs: self, piece: Some(piece), place, class: i });
        }
    }

    /// Makes a heap of class `i` and its pieces. Whether any came of it.
    fn heap(&self, device: &ID3D12Device, place: Place, i: usize) -> bool {
        let began = Instant::now();
        let (piece, n) = (class_bytes(i), per_heap(place, i));
        let desc = D3D12_HEAP_DESC {
            SizeInBytes: piece * n,
            Properties: match place {
                Place::Pc => D3D12_HEAP_PROPERTIES {
                    Type: D3D12_HEAP_TYPE_CUSTOM,
                    CPUPageProperty: D3D12_CPU_PAGE_PROPERTY_WRITE_BACK,
                    MemoryPoolPreference: D3D12_MEMORY_POOL_L0,
                    ..Default::default()
                },
                Place::Card => D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_DEFAULT, ..Default::default() },
            },
            Alignment: 0,
            Flags: D3D12_HEAP_FLAG_ALLOW_ONLY_BUFFERS,
        };
        let mut heap: Option<ID3D12Heap> = None;
        // SAFETY: plain creation.
        let made = unsafe { device.CreateHeap(&desc, &mut heap) };
        let Some(heap) = made.as_ref().ok().and(heap) else {
            static SAID: std::sync::Once = std::sync::Once::new();
            SAID.call_once(|| {
                tracing::warn!(
                    error = ?made.err(),
                    bytes = piece * n,
                    ?place,
                    "host copies: no standing heap could be made, copies are committed (said once)"
                );
            });
            return false;
        };
        crate::host::name(&heap, || format!("host copies of {} KiB", piece >> 10));
        crate::hostmem::heap(Pool::Copies, &heap);
        let bytes = self.bytes[place as usize].fetch_add(piece * n, Relaxed) + piece * n;
        let past = place == Place::Card && bytes > CARD_MOST_WAS;
        let mut placed = 0u64;
        let mut batch = Vec::with_capacity(BATCH);
        for k in 0..n {
            let Some(p) = place_piece(device, &heap, k * piece, piece, place) else { break };
            placed += 1;
            batch.push(Piece { past, ..p });
            if batch.len() == BATCH {
                self.stock(place, i, &mut batch);
            }
        }
        self.stock(place, i, &mut batch);
        let ns = began.elapsed().as_nanos() as u64;
        self.makings[0].fetch_add(1, Relaxed);
        self.makings[1].fetch_add(ns, Relaxed);
        self.making_top.fetch_max(ns, Relaxed);
        self.heaps.lock().unwrap_or_else(|e| e.into_inner()).push(heap);
        placed > 0
    }

    /// New pieces into the stock.
    fn stock(&self, place: Place, i: usize, batch: &mut Vec<Piece>) {
        let mut c = self.class(place, i);
        c.made += batch.len() as u64;
        for piece in batch.drain(..) {
            c.give(piece);
        }
    }

    fn books(&self) -> Books {
        let mut books = Books {
            busy: self.busy.load(Relaxed),
            over_bound: self.over_bound.load(Relaxed),
            zeroed_here: self.zeroed_here.load(Relaxed),
            past: self.past.load(Relaxed),
            makings: self.makings.each_ref().map(|m| m.load(Relaxed)),
            contended: self.contended.load(Relaxed),
            ..Default::default()
        };
        for place in [Place::Pc, Place::Card] {
            let k = &mut books.kinds[place as usize];
            k.bytes = self.bytes[place as usize].load(Relaxed);
            for i in 0..CLASSES {
                let c = self.class(place, i);
                k.made += c.made;
                k.free += c.ready(true);
                k.dirty += c.dirty.len() as u64;
                k.parked += c.parked.len() as u64;
                k.coming += c.coming;
                k.out += c.out;
                k.asked += c.asked;
                k.served += c.served;
                k.missed += c.missed;
            }
        }
        books
    }
}

fn buffer_desc(bytes: u64) -> D3D12_RESOURCE_DESC {
    D3D12_RESOURCE_DESC {
        Dimension: D3D12_RESOURCE_DIMENSION_BUFFER,
        Width: bytes,
        Height: 1,
        DepthOrArraySize: 1,
        MipLevels: 1,
        SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
        Layout: D3D12_TEXTURE_LAYOUT_ROW_MAJOR,
        Flags: D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS,
        ..Default::default()
    }
}

/// A buffer of `bytes` at `at` of `heap`, described as the committed copy it
/// stands for (`Host::shared_buffer`, `Host::uav_buffer`).
fn place_piece(device: &ID3D12Device, heap: &ID3D12Heap, at: u64, bytes: u64, place: Place) -> Option<Piece> {
    let desc = buffer_desc(bytes);
    let mut buffer: Option<ID3D12Resource> = None;
    // SAFETY: a heap of ours and a piece of it nothing else lies in.
    unsafe { device.CreatePlacedResource(heap, at, &desc, D3D12_RESOURCE_STATE_COMMON, None, &mut buffer) }.ok()?;
    let buffer = buffer?;
    let mut data = std::ptr::null_mut();
    if place == Place::Pc {
        // SAFETY: a live buffer in memory the CPU maps, mapped whole.
        unsafe { buffer.Map(0, None, Some(&mut data)) }.ok()?;
    }
    Some(Piece { buffer, data: data.cast(), fresh: true, past: false })
}

/// The zeros a piece of the card's memory is filled with: upload memory of
/// the longest piece's length.
fn zeros(device: &ID3D12Device) -> Option<ID3D12Resource> {
    let bytes = class_bytes(CLASSES - 1);
    let heap = D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_UPLOAD, ..Default::default() };
    let desc = D3D12_RESOURCE_DESC { Flags: D3D12_RESOURCE_FLAG_NONE, ..buffer_desc(bytes) };
    let mut made: Option<ID3D12Resource> = None;
    // SAFETY: plain creation; a map of the whole buffer, written once here.
    let made = unsafe {
        device
            .CreateCommittedResource(&heap, D3D12_HEAP_FLAG_NONE, &desc, D3D12_RESOURCE_STATE_GENERIC_READ, None, &mut made)
            .and_then(|()| {
                let mut data = std::ptr::null_mut();
                let buffer = made.as_ref().ok_or_else(windows::core::Error::empty)?;
                buffer.Map(0, None, Some(&mut data))?;
                std::ptr::write_bytes(data.cast::<u8>(), 0, bytes as usize);
                buffer.Unmap(0, None);
                Ok(())
            })
            .map(|()| made)
    };
    match made {
        Ok(made) => made.inspect(|buffer| {
            crate::host::name(buffer, || "host copies: zeros".into());
            crate::hostmem::committed(Pool::Copies, &heap, buffer);
        }),
        Err(e) => {
            static SAID: std::sync::Once = std::sync::Once::new();
            SAID.call_once(|| {
                tracing::warn!(error = %e, "host copies: no zeros in upload memory, card pieces serve once (said once)");
            });
            None
        }
    }
}

/// Zeroes a piece of the PC's memory, `bytes` long, that no copy has.
fn zeroed(piece: &Piece, bytes: u64) {
    debug_assert!(!piece.data.is_null());
    // SAFETY: the piece's mapping, `bytes` long; nothing names the piece.
    unsafe { std::ptr::write_bytes(piece.data, 0, bytes as usize) };
}

/// A piece retired: once the submissions started by then have finished it is
/// in stock again (the PC's: to be zeroed), or parked once more if something
/// took it up meanwhile.
struct Back {
    slabs: &'static Slabs,
    piece: Option<Piece>,
    place: Place,
    class: usize,
}

impl Drop for Back {
    fn drop(&mut self) {
        let Some(mut piece) = self.piece.take() else { return };
        piece.fresh = false;
        let mut c = self.slabs.class(self.place, self.class);
        c.coming -= 1;
        if crate::host::references(&piece.buffer) != 1 {
            c.parked.push(piece);
        } else if self.place == Place::Pc {
            c.dirty.push(piece);
        } else {
            c.give(piece);
        }
    }
}

/// A piece a copy has; parked when dropped (with the copy, whose own
/// reference on the buffer may go after it).
pub(crate) struct Slab {
    slabs: &'static Slabs,
    piece: Option<Piece>,
    place: Place,
    class: usize,
}

impl Slab {
    fn piece(&self) -> &Piece {
        self.piece.as_ref().expect("a slab has its piece until it is dropped")
    }

    /// Of a piece in the card's memory that held another copy: its bytes,
    /// all of which the new copy's first upload must write, and zeros for as
    /// many, for where it has nothing else to write.
    pub(crate) fn fill(&self) -> Option<(ID3D12Resource, u64)> {
        if self.place != Place::Card || self.piece().fresh {
            return None;
        }
        // (It came back, so they were made: [`Slabs::back_to_stock`].)
        let zeros = self.slabs.zeros.get().expect("no piece of the card's comes back before its zeros are made");
        Some((zeros.clone(), class_bytes(self.class)))
    }
}

impl Drop for Slab {
    fn drop(&mut self) {
        let Some(piece) = self.piece.take() else { return };
        let mut c = self.slabs.class(self.place, self.class);
        c.out -= 1;
        c.parked.push(piece);
    }
}

/// The stock, with its worker, made at the first call where the run asks for
/// the cut in any pass.
fn slabs() -> Option<&'static Slabs> {
    static SLABS: OnceLock<Option<&'static Slabs>> = OnceLock::new();
    *SLABS.get_or_init(|| {
        if !crate::sixty::cut_asked(crate::sixty::CUT_SLABS) {
            return None;
        }
        let slabs: &'static Slabs = Box::leak(Box::new(Slabs::new()));
        // Every class of the PC's memory (4 MiB each), and on the card the
        // 64 KiB one; the others once asked for.
        slabs.wanted[Place::Pc as usize].iter().for_each(|w| w.store(true, Relaxed));
        slabs.wanted[Place::Card as usize][0].store(true, Relaxed);
        match std::thread::Builder::new().name("larp-copy-slabs".into()).spawn(move || worker(slabs)) {
            Ok(_) => Some(slabs),
            Err(e) => {
                tracing::warn!(error = %e, "host copies: no thread for the standing heaps, copies are committed");
                None
            }
        }
    })
}

/// Makes the stock ready where the run asks for the cut in any pass.
pub(crate) fn prepare() {
    slabs();
}

fn worker(slabs: &'static Slabs) {
    crate::copyline::below_normal();
    let Some(host) = crate::host::host() else { return };
    loop {
        slabs.turn(&host.device, crate::cardmem::may_grow);
        let mut woken = slabs.wake.0.lock().unwrap_or_else(|e| e.into_inner());
        if !*woken {
            woken = slabs.wake.1.wait_timeout(woken, Duration::from_millis(50)).unwrap_or_else(|e| e.into_inner()).0;
        }
        *woken = false;
    }
}

/// The stock's figures, where there is one.
pub(crate) fn books() -> Option<Books> {
    slabs().map(Slabs::books)
}

/// The longest making of a heap since it was last asked, in nanoseconds.
pub(crate) fn heap_top() -> u64 {
    slabs().map_or(0, |s| s.making_top.swap(0, Relaxed))
}

/// A piece for a copy of `size` bytes, with the cut on.
fn take(place: Place, size: u64) -> Option<Slab> {
    if !crate::sixty::cut(crate::sixty::CUT_SLABS) {
        return None;
    }
    slabs()?.take(place, size)
}

/// The buffer of a mirrored copy of `size` bytes (a multiple of 64 KiB) in
/// the PC's memory, zeroed, with its mapping: a piece, which the copy keeps
/// while it lives, or a committed one.
#[track_caller]
pub(crate) fn pc_buffer(size: u64) -> Option<(ID3D12Resource, *mut u8, Option<Slab>)> {
    let at = crate::copyline::begin();
    let slab = take(Place::Pc, size);
    let served = slab.is_some();
    let made = match slab {
        Some(slab) => (slab.piece().buffer.clone(), slab.piece().data, Some(slab)),
        None => {
            let (buffer, data) = crate::host::host()?.shared_buffer(Pool::Copies, size)?;
            (buffer, data, None)
        }
    };
    crate::copyline::copy(at, crate::copyline::Made::Pc, served);
    Some(made)
}

/// The buffer of a copy of `size` bytes in the card's memory: a piece (whose
/// [`Slab::fill`] the copy's first upload answers), or a committed one, as
/// always where the copy may not have a piece (`may`, asked with the cut on).
#[track_caller]
pub(crate) fn card_buffer(
    kind: crate::copyline::Made,
    size: u64,
    may: impl FnOnce() -> bool,
) -> Option<(ID3D12Resource, Option<Slab>)> {
    let at = crate::copyline::begin();
    let slab = if crate::sixty::cut(crate::sixty::CUT_SLABS) && may() { take(Place::Card, size) } else { None };
    let served = slab.is_some();
    let made = match slab {
        Some(slab) => (slab.piece().buffer.clone(), Some(slab)),
        None => (crate::host::host()?.uav_buffer(Pool::Copies, size)?, None),
    };
    crate::copyline::copy(at, kind, served);
    Some(made)
}

#[cfg(test)]
pub(crate) mod tests;
