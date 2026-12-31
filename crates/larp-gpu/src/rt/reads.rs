// C3BV. SPDX-License-Identifier: GPL-3.0-or-later
//! What a build call of the title's reads and asks, once each (cut `rtread`,
//! `crate::sixty::CUT_RTREAD`; docs/topics/bv-ports.md "Ray-tracing builds").
//! After bandaid's `rt/opt.rs` (the descriptions read whole, the prebuild's
//! sizes kept, the kept place) and vodka's `rt/prebuild.rs` (the kept sizes
//! asked again now and then), both GPL-3.0-or-later.
//!
//! - **Whole reads** ([`whole`]): a build's 80 bytes, the 24 bytes of its
//!   inputs, a geometry's 56 and a post-build ask's 12 are each one read in
//!   place of one a field. Where the whole read fails the fields are read one
//!   by one as before, so a description that ends at a page that is not there
//!   is taken or refused for the same reason.
//! - **Kept sizes** ([`sizes`]): the driver's prebuild sizes by the shape of
//!   what it was asked: every field of the inputs, and of an address only
//!   whether there is one, which is all D3D12 lets the prebuild look at of a
//!   card address (its page on the call). The shape is compared whole; its
//!   hash only finds it. Some answers are asked of the driver all the same,
//!   and one that differs is given as the driver says it, said once, and ends
//!   the keeping for the run.
//! - **The kept place** (`super::Structure::place`): a structure built again
//!   at its size where it stands goes where [`super::placed`] put it.
//!
//! **Switched while the run goes.** A kept size is a function of its shape
//! and the device, which the process has one of, so what is kept stands
//! whether the cut is on or off. The place is read from the record of the
//! structure, which both ways keep the same. Nothing else outlives a call.
//!
//! The line `c3bv rtread:` (every 5 s) has the counts a frame and where a
//! build call's time goes; the parts add up to the call by their making, and
//! `check` says so.

use std::cell::Cell;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::sync::{Mutex, OnceLock};
use std::time::Instant;

use windows::Win32::Graphics::Direct3D12::*;

use crate::host::FastMap;
use crate::itemorder::tsc;
use crate::sixty::CUT_RTREAD;
use crate::threadset::Held;

/// Whether the cut is on now: asked once a call, and one answer for all of it.
pub(super) fn on() -> bool {
    crate::sixty::cut(CUT_RTREAD)
}

/// A `T` of title memory read whole; none without `once` (the cut) or where
/// it cannot be: the caller then reads its fields one by one.
pub(super) fn whole<T: Copy + Default>(once: bool, at: u64) -> Option<T> {
    if !once {
        return None;
    }
    let all = super::read::<T>(at);
    add(if all.is_some() { N::Whole } else { N::Fields }, 1);
    all
}

/// The qword at dword `i` of what was read whole.
pub(super) fn qword(words: &[u32], i: usize) -> u64 {
    u64::from(words[i]) | u64::from(words[i + 1]) << 32
}

// ---- the kept sizes ----

type Inputs = D3D12_BUILD_RAYTRACING_ACCELERATION_STRUCTURE_INPUTS;
type Geometry = D3D12_RAYTRACING_GEOMETRY_DESC;
type Sizes = D3D12_RAYTRACING_ACCELERATION_STRUCTURE_PREBUILD_INFO;

/// A structure of more geometries asks the driver each time.
const MOST_GEOMETRIES: usize = 64;
/// Parts of [`Memo`], each behind a lock of its own (the recording threads
/// ask side by side), and the shapes one keeps: full, it starts again.
const SHARDS: usize = 16;
const MOST_SHAPES: usize = 1024;
/// The first answers from what is kept are asked of the driver too, then one
/// of so many.
const CHECKED_FIRST: u64 = 64;
const CHECKED_EACH: u64 = 256;

struct Kept {
    shape: Box<[u64]>,
    sizes: Sizes,
}

struct Memo {
    shards: [Mutex<Option<FastMap<u64, Kept>>>; SHARDS],
    answers: AtomicU64,
    /// The driver said something else once: nothing is kept any more.
    off: AtomicBool,
}

static MEMO: Memo = Memo::new();

thread_local! {
    /// The shape being asked for; its memory is used again.
    static SHAPE: Cell<Vec<u64>> = const { Cell::new(Vec::new()) };
}

/// Puts the shape of `inputs` (a bottom level's descriptions: `geometries`)
/// in `shape`, empty before: every field, and of an address whether it is
/// null. False where it has none here: too many geometries, or a form the
/// layer does not make.
fn shape_of(inputs: &Inputs, geometries: &[Geometry], shape: &mut Vec<u64>) -> bool {
    let top = inputs.Type == D3D12_RAYTRACING_ACCELERATION_STRUCTURE_TYPE_TOP_LEVEL;
    let geometries: &[Geometry] = if top { &[] } else { geometries };
    if inputs.DescsLayout != D3D12_ELEMENTS_LAYOUT_ARRAY
        || geometries.len() > MOST_GEOMETRIES
        || (!top && geometries.len() != inputs.NumDescs as usize)
        || geometries.iter().any(|g| g.Type != D3D12_RAYTRACING_GEOMETRY_TYPE_TRIANGLES)
    {
        return false;
    }
    // SAFETY: a top level's inputs hold the instances' address.
    let instances = top && unsafe { inputs.Anonymous.InstanceDescs } != 0;
    shape.push(u64::from(inputs.Type.0 as u32) | u64::from(inputs.Flags.0 as u32) << 32);
    shape.push(u64::from(inputs.NumDescs) | u64::from(instances) << 32);
    for g in geometries {
        // SAFETY: a triangles' description, by its type above.
        let t = unsafe { g.Anonymous.Triangles };
        let there = [t.Transform3x4, t.IndexBuffer, t.VertexBuffer.StartAddress].map(|a| u64::from(a != 0));
        shape.push(u64::from(g.Flags.0 as u32) | there[0] << 32 | there[1] << 33 | there[2] << 34);
        shape.push(u64::from(t.IndexFormat.0 as u32) | u64::from(t.VertexFormat.0 as u32) << 32);
        shape.push(u64::from(t.IndexCount) | u64::from(t.VertexCount) << 32);
        shape.push(t.VertexBuffer.StrideInBytes);
    }
    true
}

/// Where a shape is looked for.
fn hashed(shape: &[u64]) -> u64 {
    shape.iter().fold(shape.len() as u64, |h, &w| mixed(h, w))
}

pub(super) fn mixed(h: u64, w: u64) -> u64 {
    let h = (h ^ w ^ (w >> 32)).wrapping_mul(0x9E37_79B9_7F4A_7C15);
    h ^ (h >> 29)
}

impl Memo {
    const fn new() -> Self {
        Self {
            shards: [const { Mutex::new(None) }; SHARDS],
            answers: AtomicU64::new(0),
            off: AtomicBool::new(false),
        }
    }

    /// The sizes of `shape`: those kept, else what `ask` (the driver, called
    /// with no lock held) says, kept from then on.
    fn sizes(&self, shape: &[u64], ask: impl Fn() -> Sizes) -> Sizes {
        let hash = hashed(shape);
        let shard = &self.shards[(hash >> 60) as usize % SHARDS];
        let lock = || shard.lock().unwrap_or_else(|e| e.into_inner());
        let kept = lock().as_ref().and_then(|m| m.get(&hash)).filter(|k| *k.shape == *shape).map(|k| k.sizes);
        if let Some(sizes) = kept {
            add(N::SizesKept, 1);
            let n = self.answers.fetch_add(1, Relaxed);
            if n >= CHECKED_FIRST && !n.is_multiple_of(CHECKED_EACH) {
                return sizes;
            }
            add(N::SizesChecked, 1);
            let now = ask();
            if now != sizes {
                add(N::SizesDiffered, 1);
                if !self.off.swap(true, Relaxed) {
                    tracing::warn!(
                        kept = ?sizes,
                        driver = ?now,
                        shape = ?shape,
                        "host ray tracing: the driver's prebuild sizes of a shape are not those it gave before; its \
                         own are taken, and every prebuild is asked of it from now on"
                    );
                }
            }
            return now;
        }
        add(N::SizesAsked, 1);
        let sizes = ask();
        // (what a full part held is freed after its lock)
        let full = {
            let mut m = lock();
            let m = m.get_or_insert_with(FastMap::default);
            let full = (m.len() >= MOST_SHAPES && !m.contains_key(&hash)).then(|| std::mem::take(m));
            m.insert(hash, Kept { shape: shape.into(), sizes });
            full
        };
        drop(full);
        sizes
    }

    fn len(&self) -> usize {
        let of = |s: &Mutex<Option<FastMap<u64, Kept>>>| {
            s.lock().unwrap_or_else(|e| e.into_inner()).as_ref().map_or(0, |m| m.len())
        };
        self.shards.iter().map(of).sum()
    }
}

/// The driver's prebuild sizes of `inputs` (a bottom level's descriptions:
/// `geometries`), which `ask` asks it for: with `once` (the cut) those it
/// gave for the same shape before.
pub(super) fn sizes(once: bool, inputs: &Inputs, geometries: &[Geometry], ask: impl Fn() -> Sizes) -> Sizes {
    if once && !MEMO.off.load(Relaxed) {
        let mut shape = SHAPE.take();
        shape.clear();
        let kept = shape_of(inputs, geometries, &mut shape).then(|| MEMO.sizes(&shape, &ask));
        SHAPE.set(shape);
        if let Some(sizes) = kept {
            return sizes;
        }
    }
    add(N::SizesAsked, 1);
    ask()
}

// ---- the counts ----

/// What is counted; from [`N::Read`] on the parts of a build call's time.
#[derive(Clone, Copy)]
#[repr(usize)]
pub(super) enum N {
    /// Build calls, and their structures and geometries.
    Calls,
    Structures,
    Geometries,
    /// Whole reads, and those whose fields were read one by one after all
    /// (builds, rehydrates and prebuilds; none with the cut off).
    Whole,
    Fields,
    /// Prebuild sizes from what is kept and from the driver (builds,
    /// rehydrates and the title's own asks); of the kept those asked of the
    /// driver too, and those it said otherwise of.
    SizesKept,
    SizesAsked,
    SizesChecked,
    SizesDiffered,
    /// Places from the structure's record, and by its block.
    PlacesKept,
    PlacesAsked,
    /// The calls' time, whole.
    All,
    /// The descriptions read, with the host copies of their buffers found.
    Read,
    /// The sizes.
    Sizes,
    /// The places.
    Places,
    /// The title's scratch.
    Scratch,
    /// The title's list: its companion's work awaited, its state's lock.
    List,
    /// The copies refreshed on the list.
    Refresh,
    /// Transforms, decoded indices and positions.
    Inputs,
    /// The top levels' instances.
    Tops,
    /// The buffer of the compacted sizes, made for the call.
    Post,
    /// The structures' records, ranges and holds.
    Records,
    /// The positions' copies.
    Copies,
    /// The builds given to the list.
    Builds,
    /// What is left: the barriers, the sizes the title asked for.
    Rest,
}

const COUNT: usize = N::Rest as usize + 1;
const PARTS: [&str; COUNT - N::Read as usize] = [
    "read", "sizes", "places", "scratch", "list", "refresh", "inputs", "tops", "post", "records", "copies", "builds", "rest",
];

struct Totals {
    n: [u64; COUNT],
    /// The longest call (cycles).
    longest: u64,
}

impl Totals {
    const NONE: Totals = Totals { n: [0; COUNT], longest: 0 };
}

static TOTALS: Mutex<Totals> = Mutex::new(Totals::NONE);
/// The run has the cut on in some pass: the counts are handed over and the
/// calls timed.
static ASKED: AtomicBool = AtomicBool::new(false);
/// A moment and the time stamp counter then, for its rate.
static START: OnceLock<(Instant, u64)> = OnceLock::new();

thread_local! {
    static LOCAL: [Cell<u64>; COUNT] = const { [const { Cell::new(0) }; COUNT] };
    /// When the last part of the call under way ended; 0 outside a timed one.
    static LAST: Cell<u64> = const { Cell::new(0) };
}

/// Adds `by` to `n` on this thread.
pub(super) fn add(n: N, by: u64) {
    LOCAL.with(|l| l[n as usize].set(l[n as usize].get() + by));
}

/// The time since the last mark of the call under way was `part`'s.
pub(super) fn mark(part: N) {
    let last = LAST.get();
    if last == 0 {
        return;
    }
    let now = tsc();
    add(part, now.saturating_sub(last));
    LAST.set(now);
}

/// This thread's counts go to the totals, all at once: a line never has a
/// part of a call. `call`: what one took, if it was one.
fn hand_over(call: u64) {
    let mut t = TOTALS.lock().unwrap_or_else(|e| e.into_inner());
    LOCAL.with(|l| {
        for (total, mine) in t.n.iter_mut().zip(l) {
            *total += mine.replace(0);
        }
    });
    t.longest = t.longest.max(call);
}

/// Work outside a build call (a rehydrate, a prebuild of the title's) is done:
/// its counts go to the totals.
pub(super) fn counted() {
    if ASKED.load(Relaxed) {
        hand_over(0);
    }
}

/// A build call, timed until it is dropped (when it began, 0 without a line).
pub(super) struct Call(u64);

pub(super) fn call() -> Call {
    let now = if ASKED.load(Relaxed) { tsc() } else { 0 };
    LAST.set(now);
    Call(now)
}

impl Drop for Call {
    fn drop(&mut self) {
        if self.0 == 0 {
            return;
        }
        mark(N::Rest);
        let all = LAST.replace(0).saturating_sub(self.0);
        add(N::Calls, 1);
        add(N::All, all);
        hand_over(all);
    }
}

/// The host side of ray tracing is made: the line is written from now on, if
/// the run has the cut on in any pass.
pub(super) fn ready() {
    if crate::sixty::cut_asked(CUT_RTREAD) {
        START.get_or_init(|| (Instant::now(), tsc()));
        ASKED.store(true, Relaxed);
        FRAME.store(crate::frame::current(), Relaxed);
        crate::threadset::each_step(line);
    }
}

/// The frame of the last line, or when the counting began.
static FRAME: AtomicU64 = AtomicU64::new(0);

fn line() {
    static HELD: Held = Held::new();
    let on = HELD.over(CUT_RTREAD);
    let Totals { n, longest } =
        std::mem::replace(&mut *TOTALS.lock().unwrap_or_else(|e| e.into_inner()), Totals::NONE);
    let now = crate::frame::current();
    let frames = now.saturating_sub(FRAME.swap(now, Relaxed)).max(1) as f64;
    let Some(&(at, then)) = START.get() else { return };
    let per_us = (tsc().saturating_sub(then) as f64 / (at.elapsed().as_secs_f64() * 1e6)).max(1.0);
    let a_frame = |k: N| n[k as usize] as f64 / frames;
    let calls = n[N::Calls as usize].max(1) as f64;
    let us = |cycles: u64| cycles as f64 / per_us;
    let parts = &n[N::Read as usize..];
    let said: Vec<String> = PARTS.iter().zip(parts).map(|(name, &c)| format!("{name}={:.1}", us(c) / calls)).collect();
    let (sum, all) = (parts.iter().sum::<u64>(), n[N::All as usize]);
    tracing::info!(
        target: "larp_gpu::dropit",
        "c3bv rtread: cut={on} calls={:.1} structures={:.1} geometries={:.1} whole={:.0} fields={:.0} sizes_kept={:.1} \
         sizes_asked={:.1} places_kept={:.1} places_asked={:.1} ms={:.2} (a frame) | us a call: all={:.1} {} \
         longest={:.0} | sizes: shapes={} checked={} differed={} | {} | {} | {} | {} | {} | check={}",
        a_frame(N::Calls),
        a_frame(N::Structures),
        a_frame(N::Geometries),
        a_frame(N::Whole),
        a_frame(N::Fields),
        a_frame(N::SizesKept),
        a_frame(N::SizesAsked),
        a_frame(N::PlacesKept),
        a_frame(N::PlacesAsked),
        us(all) / 1e3 / frames,
        us(all) / calls,
        said.join(" "),
        us(longest),
        MEMO.len(),
        n[N::SizesChecked as usize],
        n[N::SizesDiffered as usize],
        super::spares::said(frames),
        super::join::said(frames), // C4RTJOIN (and the next)
        super::join::asks_said(frames),
        super::upkeep_said(), // C3LIGHT
        super::kept::said(frames), // C3EHOOK
        // (a thread moved between two processors may read a counter a few cycles behind)
        if sum.abs_diff(all) <= all / 1000 { "ok" } else { "bad" },
    );
}

#[cfg(test)]
mod tests {
    use super::super::{Header, Refusal, Structure, describe, header, job, post_asks, read};
    use super::*;
    use windows::Win32::Graphics::Dxgi::Common::*;
    use windows::core::Interface;

    struct Rng(u64);
    impl Rng {
        fn next(&mut self) -> u64 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            self.0
        }
        fn of<T: Copy>(&mut self, all: &[T]) -> T {
            all[(self.next() % all.len() as u64) as usize]
        }
    }

    /// Two pages, the second not there: what reads past the first fails.
    fn page() -> &'static mut [u32] {
        use windows_sys::Win32::System::Memory::{MEM_COMMIT, MEM_RESERVE, PAGE_READWRITE, VirtualAlloc};
        // SAFETY: two pages reserved, the first committed; kept for the process.
        unsafe {
            let at = VirtualAlloc(std::ptr::null(), 8192, MEM_RESERVE, PAGE_READWRITE);
            assert!(!at.is_null() && !VirtualAlloc(at, 4096, MEM_COMMIT, PAGE_READWRITE).is_null());
            std::slice::from_raw_parts_mut(at.cast::<u32>(), 1024)
        }
    }

    /// The dword a description of `dwords` begins at: in the page, or cut by its end.
    fn place(rng: &mut Rng, dwords: usize) -> usize {
        if rng.next().is_multiple_of(4) { 1024 - rng.next() as usize % (dwords + 1) } else { rng.next() as usize % (1024 - dwords) }
    }

    /// Writes what of `words` lies in the page from dword `at` on.
    fn put(page: &mut [u32], at: usize, words: &[u32]) {
        page.iter_mut().skip(at).zip(words).for_each(|(p, w)| *p = *w);
    }

    /// The fields of a header or a description are the same read whole and
    /// one by one, and so is why one is refused, also where the page ends
    /// inside it.
    #[test]
    fn rtread_descriptions_read_whole_are_those_read_by_field() {
        let mut rng = Rng(0x5EED_0C3B);
        let page = page();
        let base = page.as_ptr() as u64;
        let fields = |h: Result<Header, Refusal>| h.map(|h| (h.top, h.flags, h.count, h.descs));
        let (mut taken, mut refused, mut cut) = (0, [0; 8], 0);
        for _ in 0..40_000 {
            let edge = [0u32, 1, 3, 12, 0x3F, 0xFFFF_FFFF];
            let words: [u32; 6] = [
                rng.of(&[0, 1, 1, 1, 7]),
                rng.next() as u32,
                rng.of(&edge),
                rng.of(&[0, 0, 0, 1]),
                rng.next() as u32,
                rng.next() as u32 & 0xFF,
            ];
            let at = place(&mut rng, 6);
            put(page, at, &words);
            let at = base + at as u64 * 4;
            assert_eq!(fields(header(at, whole(true, at))), fields(header(at, None)));

            let words: [u32; 14] = [
                rng.of(&[0, 0, 0, 0, 0, 0, 0, 1]),
                rng.next() as u32 & 7,
                rng.of(&[0, 0, 0x1000]),
                rng.of(&[0, 0, 1]),
                rng.of(&[0, 57, 42, 53, 53, 9]),
                rng.of(&[6, 16, 24, 10, 34, 13, 37, 11, 35, 28, 31, 49, 51, 2]),
                rng.of(&edge),
                rng.of(&edge),
                rng.next() as u32,
                rng.next() as u32 & 0xFF,
                rng.next() as u32,
                rng.next() as u32 & 0xFF,
                rng.of(&[0, 12, 16, 7, 0x8000 | 12, 0xFFFF_FFFF]),
                rng.of(&[0, 0, 1]),
            ];
            let at = place(&mut rng, 14);
            put(page, at, &words);
            cut += usize::from(at + 14 > 1024);
            let at = base + at as u64 * 4;
            let stand_in = rng.of(&[0u64, 0x1_2345_0000]);
            match (describe(at, stand_in, true), describe(at, stand_in, false)) {
                (Ok(a), Ok(b)) => {
                    taken += 1;
                    let said = |d: &super::super::Described| {
                        // SAFETY: `describe` makes triangles' descriptions.
                        let t = unsafe { d.desc.Anonymous.Triangles };
                        let title = (d.index_format, d.vertex_format, d.transform, d.indices, d.vertices);
                        (d.desc.Type, d.desc.Flags, t, title, (d.ib, d.vb, d.stride, d.swap))
                    };
                    assert_eq!(said(&a), said(&b));
                }
                (Err(a), Err(b)) => {
                    assert_eq!(a, b);
                    refused[a.index()] += 1;
                }
                (a, b) => panic!("{at:#x}: whole {:?}, by field {:?}", a.err(), b.err()),
            }
        }
        let seen = [Refusal::Procedural, Refusal::VertexFormat, Refusal::IndexFormat, Refusal::Alignment, Refusal::Unreadable];
        assert!(taken > 1_000 && cut > 1_000 && seen.iter().all(|r| refused[r.index()] > 0), "{taken} {cut} {refused:?}");
    }

    /// A build description read whole gives the destination, the scratch and
    /// the asks for compacted sizes that its fields give.
    #[test]
    fn rtread_build_descriptions_read_whole_are_those_read_by_field() {
        let mut rng = Rng(0x5EED_0D3B);
        let (descs, asks) = (page(), page());
        let (d0, a0) = (descs.as_ptr() as u64, asks.as_ptr() as u64);
        let mut answered = 0;
        for _ in 0..4_000 {
            for w in asks.iter_mut() {
                *w = rng.of(&[0, 0, 0, 1, 2, 0x9000]);
            }
            let ask = a0 + 4 * (rng.next() % 1030);
            let mut words: [u32; 20] = std::array::from_fn(|_| rng.next() as u32);
            words[12] = rng.of(&[0, 1, 2, 5, 16, 17, 400]);
            (words[14], words[15]) = (ask as u32, (ask >> 32) as u32);
            let at = place(&mut rng, 20);
            put(descs, at, &words);
            let d = d0 + at as u64 * 4;
            let all = whole::<[u32; 20]>(true, d);
            assert_eq!(all.is_some(), at + 20 <= 1024);
            let by_field = post_asks(d, None);
            answered += by_field.len();
            assert_eq!(post_asks(d, all.as_ref()), by_field);
            if let Some(w) = all {
                assert_eq!(Some(qword(&w, 0)), read::<u64>(d));
                assert_eq!(Some(qword(&w, 10)), read::<u64>(d + 0x28));
                assert_eq!(Some([w[2], w[3], w[4], w[5], w[6], w[7]]), read::<[u32; 6]>(d + 8));
            }
        }
        assert!(answered > 1_000);
    }

    /// Random geometry descriptions as `describe` and `geometry` make them.
    fn geometries(rng: &mut Rng, n: usize) -> Vec<Geometry> {
        (0..n)
            .map(|_| {
                let mut at = |none: u64| if rng.next().is_multiple_of(none) { 0 } else { (1 + rng.next() % 0xFFFF) << 16 };
                let (transform, ib, vb) = (at(2), at(3), at(9));
                let index = if ib == 0 { DXGI_FORMAT_UNKNOWN } else { rng.of(&[DXGI_FORMAT_R16_UINT, DXGI_FORMAT_R32_UINT]) };
                let (format, stride) = rng.of(&[
                    (DXGI_FORMAT_R32G32B32_FLOAT, 12u64),
                    (DXGI_FORMAT_R32G32B32_FLOAT, 32),
                    (DXGI_FORMAT_R16G16B16A16_FLOAT, 8),
                    (DXGI_FORMAT_R16G16_SNORM, 4),
                ]);
                Geometry {
                    Type: D3D12_RAYTRACING_GEOMETRY_TYPE_TRIANGLES,
                    Flags: D3D12_RAYTRACING_GEOMETRY_FLAGS((rng.next() % 4) as i32),
                    Anonymous: D3D12_RAYTRACING_GEOMETRY_DESC_0 {
                        Triangles: D3D12_RAYTRACING_GEOMETRY_TRIANGLES_DESC {
                            Transform3x4: transform,
                            IndexFormat: index,
                            VertexFormat: format,
                            IndexCount: if ib == 0 { 0 } else { rng.of(&[3u32, 6, 300, 9_000]) },
                            VertexCount: if vb == 0 { 0 } else { rng.of(&[3u32, 6, 300, 9_000]) },
                            IndexBuffer: ib,
                            VertexBuffer: D3D12_GPU_VIRTUAL_ADDRESS_AND_STRIDE { StartAddress: vb, StrideInBytes: stride },
                        },
                    },
                }
            })
            .collect()
    }

    /// The same shape at other addresses.
    fn moved(geometries: &[Geometry], by: u64) -> Vec<Geometry> {
        let mut out = geometries.to_vec();
        for g in &mut out {
            // SAFETY: triangles' descriptions ([`geometries`]).
            let t = unsafe { &mut g.Anonymous.Triangles };
            for a in [&mut t.Transform3x4, &mut t.IndexBuffer, &mut t.VertexBuffer.StartAddress] {
                *a += if *a == 0 { 0 } else { by };
            }
        }
        out
    }

    fn shape(inputs: &Inputs, geometries: &[Geometry]) -> Vec<u64> {
        let mut shape = Vec::new();
        assert!(shape_of(inputs, geometries, &mut shape));
        shape
    }

    /// Every field of the inputs is in the shape, and of an address only
    /// whether there is one.
    #[test]
    fn rtread_shapes_differ_by_every_field_and_by_no_address() {
        let mut rng = Rng(0x5EED_0E3B);
        for _ in 0..200 {
            let n = 1 + (rng.next() % 5) as usize;
            let all = geometries(&mut rng, n);
            let of = |g: &[Geometry]| shape(&super::super::host_inputs(false, 5, 0, g, 0), g);
            let was = of(&all);
            assert_eq!(was, of(&moved(&all, 0x7_0000)));
            assert_ne!(was, of(&all[..n - 1]));
            assert_ne!(was, shape(&super::super::host_inputs(false, 4, 0, &all, 0), &all));
            type Change = fn(&mut Geometry);
            let changes: [Change; 10] = [
                |g| g.Flags.0 ^= 1,
                |g| g.Flags.0 ^= 2,
                // SAFETY (each below): triangles' descriptions ([`geometries`]).
                |g| unsafe { g.Anonymous.Triangles.IndexFormat.0 ^= 1 },
                |g| unsafe { g.Anonymous.Triangles.VertexFormat.0 ^= 1 },
                |g| unsafe { g.Anonymous.Triangles.IndexCount ^= 1 },
                |g| unsafe { g.Anonymous.Triangles.VertexCount ^= 1 << 31 },
                |g| unsafe { g.Anonymous.Triangles.VertexBuffer.StrideInBytes ^= 4 },
                |g| unsafe { g.Anonymous.Triangles.Transform3x4 = u64::from(g.Anonymous.Triangles.Transform3x4 == 0) },
                |g| unsafe { g.Anonymous.Triangles.IndexBuffer = u64::from(g.Anonymous.Triangles.IndexBuffer == 0) },
                |g| unsafe {
                    let v = &mut g.Anonymous.Triangles.VertexBuffer.StartAddress;
                    *v = u64::from(*v == 0);
                },
            ];
            for (i, change) in changes.iter().enumerate() {
                let mut other = all.clone();
                change(&mut other[(rng.next() % n as u64) as usize]);
                assert_ne!(was, of(&other), "change {i}");
            }
        }
        // Top levels: the count, the flags, whether there are instances.
        let top = |flags, count, instances| shape(&super::super::host_inputs(true, flags, count, &[], instances), &[]);
        assert_eq!(top(4, 9, 64), top(4, 9, 128));
        let all = [top(4, 9, 64), top(4, 9, 0), top(4, 8, 64), top(5, 9, 64), top(4, 0, 0)];
        assert!((0..all.len()).all(|i| !all[..i].contains(&all[i])));
        assert_ne!(top(4, 0, 0), shape(&super::super::host_inputs(false, 4, 0, &[], 0), &[]));
        // Too many geometries: no shape, the driver is asked.
        let many = geometries(&mut rng, MOST_GEOMETRIES + 1);
        assert!(!shape_of(&super::super::host_inputs(false, 4, 0, &many, 0), &many, &mut Vec::new()));
    }

    /// Past its bound, asked by several threads at once and with shapes of
    /// one hash, the memo answers as the driver does (here a function of the
    /// shape).
    #[test]
    fn rtread_kept_sizes_are_the_askeds_own() {
        let answer = |shape: &[u64]| {
            let n = shape.iter().fold(7u64, |h, &w| h.rotate_left(5).wrapping_mul(31) ^ w);
            Sizes { ResultDataMaxSizeInBytes: n, ScratchDataSizeInBytes: n ^ 1, UpdateScratchDataSizeInBytes: !n }
        };
        let memo = Memo::new();
        let asked = AtomicU64::new(0);
        std::thread::scope(|s| {
            for t in 0..4u64 {
                let (memo, asked) = (&memo, &asked);
                s.spawn(move || {
                    let mut rng = Rng(0x5EED_1F3B + t);
                    for _ in 0..60_000 {
                        // (half from a few that come again, half from more than it holds)
                        let word = if rng.next().is_multiple_of(2) { rng.next() % 50 } else { rng.next() % 40_000 };
                        let shape = [word, word << 32 | 1];
                        let sizes = memo.sizes(&shape, || {
                            asked.fetch_add(1, Relaxed);
                            answer(&shape)
                        });
                        assert_eq!(sizes, answer(&shape));
                    }
                });
            }
        });
        assert!(asked.load(Relaxed) < 200_000 && !memo.off.load(Relaxed));
        assert!(memo.len() <= SHARDS * MOST_SHAPES && memo.len() > 0);
        // Two shapes of one hash: the second word makes up for the first
        // (`w ^ (w >> 32)`, as [`mixed`] takes a word, undoes itself).
        let own = |w: u64| w ^ (w >> 32);
        let (a, b) = ([1u64, 2], [5u64, own(mixed(2, 1) ^ mixed(2, 5) ^ own(2))]);
        assert_eq!(hashed(&a), hashed(&b));
        for shape in [&a, &b, &a, &b] {
            assert_eq!(memo.sizes(shape, || answer(shape)), answer(shape));
        }
    }

    /// A driver that changes its mind is believed, and nothing is kept after.
    #[test]
    fn rtread_a_size_the_driver_says_otherwise_of_is_the_drivers() {
        let of = |n: u64| Sizes { ResultDataMaxSizeInBytes: n, ..Default::default() };
        let memo = Memo::new();
        assert_eq!(memo.sizes(&[1], || of(5)), of(5));
        assert_eq!(memo.sizes(&[1], || of(5)), of(5));
        assert!(!memo.off.load(Relaxed));
        assert_eq!(memo.sizes(&[1], || of(6)), of(6));
        assert!(memo.off.load(Relaxed));
    }

    /// The stand-ins a job's sizes are asked with are those of a copy of its
    /// geometries, and what they stood for is there again after.
    #[test]
    fn rtread_stand_ins_are_put_and_taken_back() {
        // SAFETY (each use): triangles' descriptions ([`geometries`]).
        let of = |g: &[Geometry]| g.iter().map(|g| unsafe { g.Anonymous.Triangles }).collect::<Vec<_>>();
        let mut rng = Rng(0x5EED_2A3B);
        let inputs = [1u32, 5, 0, 0, 0, 0];
        for _ in 0..500 {
            let mut job = job(0x1000, inputs.as_ptr() as u64, None, false, false).expect("an empty bottom level");
            job.geometries = geometries(&mut rng, 6);
            for g in 0..6 {
                // (as `geometry` leaves what is set later: null)
                let t = &mut job.geometries[g].Anonymous;
                if rng.next().is_multiple_of(2) {
                    t.Triangles.Transform3x4 = 0;
                    job.transforms.push((g, 0x9000, [0; 12]));
                }
                if rng.next().is_multiple_of(2) {
                    t.Triangles.IndexBuffer = 0;
                    job.decodes.push((g, (0, 0), 1, false));
                }
                if rng.next().is_multiple_of(2) {
                    t.Triangles.VertexBuffer.StartAddress = 0;
                    job.positions.push((g, (0, 0), 3, 8));
                }
            }
            let was = of(&job.geometries);
            let mut copy = job.geometries.clone();
            for t in &job.transforms {
                copy[t.0].Anonymous.Triangles.Transform3x4 = 64;
            }
            for d in &job.decodes {
                copy[d.0].Anonymous.Triangles.IndexBuffer = 64;
            }
            for p in &job.positions {
                copy[p.0].Anonymous.Triangles.VertexBuffer.StartAddress = 64;
            }
            job.stand_ins(64);
            assert_eq!(of(&job.geometries), of(&copy));
            job.stand_ins(0);
            assert_eq!(of(&job.geometries), was);
        }
    }

    /// The record of a structure says where one goes only at its own name and
    /// size; anything else is placed anew.
    #[test]
    fn rtread_a_place_is_kept_at_its_own_name_and_size_only() {
        let card = crate::ported::testcard::Card::new();
        let (resource, _, _) = card.shared(64 << 10);
        let mut s = Structure {
            resource: resource.clone(),
            gpu: 0x5000,
            size: 4096,
            lease: None,
            span: Some(std::sync::Arc::new(crate::sparse::Span::unregistered(resource.clone(), crate::sparse::Class::Structures))),
            top: false,
            updatable: true,
            holds: None,
            range: None,
            compactable: false,
            compacted: None,
            updated: None,
            kept: None,
            last: super::super::kept::Last::None,
            moved: 0,
        };
        assert!(s.place(0x5000, 4096).is_some_and(|(r, span)| r == resource && span.is_some()));
        for (at, need) in [(0x5000, 4095), (0x5000, 4097), (0x5000, 0), (0x5100, 4096), (0, 4096)] {
            assert!(s.place(at, need).is_none(), "{at:#x} {need}");
        }
        // No span: nothing says that its size was held against the title's range.
        s.span = None;
        assert!(s.place(0x5000, 4096).is_none());
    }

    /// The card's driver gives a shape the same sizes at any address, now and
    /// asked again, so a size kept is the size asked for.
    #[test]
    fn rtread_the_cards_driver_sizes_a_shape_the_same_at_any_address() {
        let card = crate::ported::testcard::Card::new();
        let device: ID3D12Device5 = card.device.cast().expect("a device with ray tracing");
        let ask = |inputs: &Inputs| {
            let mut sizes = Sizes::default();
            // SAFETY: inputs whose descriptions live through the call; D3D12 reads no address.
            unsafe { device.GetRaytracingAccelerationStructurePrebuildInfo(inputs, &mut sizes) };
            sizes
        };
        let memo = Memo::new();
        let mut rng = Rng(0x5EED_3A3B);
        let mut built = 0;
        for step in 0..3_000u64 {
            let flags = rng.of(&[0u32, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10]);
            let n = (rng.next() % 4) as usize;
            let all = geometries(&mut rng, n);
            for by in [0, 0x10_0000, step << 16] {
                let other = moved(&all, by);
                let inputs = super::super::host_inputs(false, flags, 0, &other, 0);
                let sizes = memo.sizes(&shape(&inputs, &other), || ask(&inputs));
                assert_eq!(sizes, ask(&inputs), "step {step}, flags {flags}");
                built += usize::from(sizes.ResultDataMaxSizeInBytes > 0);
            }
            let count = (rng.next() % 500) as u32;
            for instances in [0x1_0000, 0x2_0000 + (step << 8)] {
                let inputs = super::super::host_inputs(true, flags & 7, count, &[], instances);
                assert_eq!(memo.sizes(&shape(&inputs, &[]), || ask(&inputs)), ask(&inputs), "{count} instances");
            }
        }
        assert!(built > 1_000 && !memo.off.load(Relaxed));
    }
}
