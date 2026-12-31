//! C3EHOOK (cut `bvhhead`): of a prebuilt ray-tracing structure the header alone is inflated.
//! docs/topics/enginehook-ports.md "Prebuilt structures: the header alone".
//!
//! The archives whose names end in `_bvh4.rpf` hold the console's own bottom levels, up to 16 MB each. The title streams one in,
//! reads two sizes of its memory's header (+0x20, +0x28) and the first word of the console's header they lead to, and hands that
//! address to the console's rehydrate. That is ours: it builds a structure of its own from the title's meshes and never looks
//! at the bytes (`larp-gpu` `rt.rs`; a diagnostics build reads the leaves, so there the cut does nothing). So nobody reads what
//! lies past the header, and most of what such a request costs is making it.
//!
//! **How a request is known to be one structure.** Not by its header: a second structure can lie inside the 64 KiB a request's
//! size is rounded to. The file says it. Its objects are a zlib stream of their own that ends (to 16 bytes) where the
//! structures' stream begins, and their root has the number of structures and the size of each. So the file is read from a
//! little before the request; anything but one whole structure, told by its file, goes the whole way: a file of two, a second
//! piece of a large one, a start in the middle, a header that asks for something else.
//!
//! **What the rest of the destination holds:** what the title's streaming memory held before. The range is announced as written
//! from end to end, as ever, so whatever of the layer's looked at those addresses lets go of them; the request ends with the
//! same status. In a dev build (`monitors`) the rest is filled with a pattern (`UNREAD`): a reader nobody knows of shows itself.
//!
//! **What is kept** (`super::again`) is only ever whole: a request served here neither asks there nor leaves anything.
//!
//! One difference: a structure damaged past its first KiB ends well here, where inflating it whole fails the request.
//!
//! After EngineHook 3.2 (`packed_bvh`, GPL-3.0-or-later), whose rule goes by the header alone; the code is ours.
//!
//! On the line `c3dropit cpu: cut=stream`, of the requests on such archives, with the cut on and off: `bvh4_n`, `bvh4_mb_asked`,
//! `bvh4_mb_inflated` (none for a block that was kept), `bvh4_ms` (the workers' time from the first look to the bytes in place),
//! `bvh4_head` and `bvh4_whole`, and the latter by reason ([`How`]).

use std::cell::RefCell;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::time::Instant;

use larp_gpu::mips::Destination;
use larp_gpu::sixty::{CUT_BVHHEAD, cut};

use super::super::dropit_cpu;
use super::stats::Phase;
use super::{Request, ZLIB};

/// What is written of a structure: its memory's header (0x100 bytes) and the console's behind it.
const HEAD: usize = 0x100 + CONSOLE;
const CONSOLE: usize = 0x40;
/// How much of the file is read before the request's place (the objects of a structure's file: 64 to 192 bytes) and from it on
/// (its header: 256 bytes at most).
const NEAR: usize = 512;
const AHEAD: usize = 1024;
/// A request of no more than this goes the whole way: nothing to win.
const SMALL: u32 = 16 << 10;
/// The title rounds a large structure's request up to this.
const GRAIN: u64 = 64 << 10;

/// The addresses a file's root is made for: its objects' and its structures' first byte.
const OBJECTS: u64 = 0x5000_0000;
const STRUCTURES: u64 = 0x6000_0000;
/// A structure's size in the root's word for it (the rest are flags).
const SIZE_BITS: u64 = 0x3F_FFFF_FFFF;

/// The console header's first word: to be rehydrated (else the title uses the bytes as they lie), and of no use.
const REHYDRATE: u32 = 1 << 24;
const UNUSABLE: u32 = 1 << 19;

/// The rest of the destination in a dev build: as a header it asks for nothing, as an address it is none.
#[cfg(feature = "monitors")]
const UNREAD: u8 = 0xB4;

/// How a request went: its header alone, or the whole way and why.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(usize)]
enum How {
    Head,
    /// The cut is off.
    Off,
    /// Not a zlib stream into title memory.
    Kind,
    /// No more than [`SMALL`].
    Small,
    /// No objects end where it begins: a second piece, a start in the middle, another kind of file.
    Root,
    /// Not one structure.
    Two,
    /// The structure is larger than the request, or the request holds more than it.
    Part,
    /// The header is not one the title rehydrates, or could not be read.
    Odd,
}

const NAMES: [&str; 8] = ["head", "off", "kind", "small", "root", "two", "part", "odd"];

static N: [AtomicU64; NAMES.len()] = [const { AtomicU64::new(0) }; NAMES.len()];
static ASKED: AtomicU64 = AtomicU64::new(0);
static MADE: AtomicU64 = AtomicU64::new(0);
static NS: AtomicU64 = AtomicU64::new(0);

/// Whether `archive` holds prebuilt structures, by its name.
pub(super) fn named(archive: &str) -> bool {
    const END: &str = "_bvh4.rpf";
    archive.len().checked_sub(END.len()).is_some_and(|at| archive.as_bytes()[at..].eq_ignore_ascii_case(END.as_bytes()))
}

fn on() -> bool {
    #[cfg(test)]
    if let Some(on) = tests::ON.get() {
        return on;
    }
    // (A diagnostics build reads the leaves.)
    !cfg!(feature = "diagnostics") && cut(CUT_BVHHEAD)
}

/// A request on an archive of prebuilt structures, counted when it ends.
pub(super) struct Asked {
    since: Option<Instant>,
    size: u64,
    made: u64,
    how: How,
}

/// `request`, if it reads an archive of prebuilt structures.
pub(super) fn asked(request: &Request) -> Option<Asked> {
    super::prebuilt(request).then(|| Asked {
        since: dropit_cpu::clock(),
        size: u64::from(request.destination_size),
        made: 0,
        how: How::Off,
    })
}

impl Asked {
    /// Serves the request by its header alone, where that is all anybody reads. `false`: it goes the whole way, and nothing is
    /// written yet.
    pub(super) fn by_its_header(&mut self, request: &Request, into: Option<&Destination>) -> bool {
        let head = match header(request, into) {
            Ok(head) => head,
            Err(how) => {
                self.how = how;
                return false;
            }
        };
        let size = request.destination_size as usize;
        // The whole range is announced: whatever looked at these addresses before lets go of all of it, as ever.
        let written = super::timed(Phase::Write, || {
            super::into_destination(request, into, size, |out| {
                out[..HEAD].copy_from_slice(&head);
                #[cfg(feature = "monitors")]
                {
                    let began = Instant::now();
                    out[HEAD..].fill(UNREAD);
                    // (Not the cut's own time.)
                    self.since = self.since.map(|since| since + began.elapsed());
                }
                Ok(HEAD)
            })
        });
        if written.is_err() {
            self.how = How::Kind;
            return false;
        }
        (self.how, self.made) = (How::Head, HEAD as u64);
        true
    }

    /// It went the whole way, and `n` bytes were made.
    pub(super) fn inflated(&mut self, n: usize) {
        self.made = n as u64;
    }
}

impl Drop for Asked {
    fn drop(&mut self) {
        // (`None`: a run that counts nothing.)
        let Some(since) = self.since else { return };
        NS.fetch_add(since.elapsed().as_nanos() as u64, Relaxed);
        ASKED.fetch_add(self.size, Relaxed);
        MADE.fetch_add(self.made, Relaxed);
        N[self.how as usize].fetch_add(1, Relaxed);
    }
}

/// The header of the one structure `request` holds, or why it goes the whole way.
fn header(request: &Request, into: Option<&Destination>) -> Result<[u8; HEAD], How> {
    if !on() {
        return Err(How::Off);
    }
    if request.options != ZLIB || !matches!(into, Some(Destination::Title)) {
        return Err(How::Kind);
    }
    if request.destination_size <= SMALL {
        return Err(How::Small);
    }
    // (The archive's pieces begin at multiples of 16.)
    if !request.offset.is_multiple_of(16) {
        return Err(How::Root);
    }
    let at = request.offset.min(NEAR as u64) as usize;
    let mut near = [0u8; NEAR + AHEAD];
    let near = &mut near[..at + AHEAD.min(request.source_size as usize)];
    let from = Request { offset: request.offset - at as u64, ..*request };
    // (What the file does not give, the whole way says.)
    super::read_into(&from, near).map_err(|_| How::Odd)?;
    super::timed(Phase::Inflate, || head_of(near, at, u64::from(request.destination_size)))
}

/// The header of the one structure of a request of `size` bytes that begins at `near[at]`, by the file around that place.
fn head_of(near: &[u8], at: usize, size: u64) -> Result<[u8; HEAD], How> {
    let (count, first) = root(&near[..at]).ok_or(How::Root)?;
    if count != 1 {
        return Err(How::Two);
    }
    if first > size || size - first >= GRAIN {
        return Err(How::Part);
    }
    let mut head = [0u8; HEAD];
    match some_of(&near[at..], &mut head) {
        Some((HEAD, _)) if asks_rehydrate(&head, first) => Ok(head),
        _ => Err(How::Odd),
    }
}

/// The root of the objects whose stream ends where `before` does: how many structures the file has, and the first one's size.
fn root(before: &[u8]) -> Option<(u16, u64)> {
    // (208 bytes for one structure, 256 for two.)
    let mut objects = [0u8; 4096];
    for from in (1..=before.len() / 16).map(|k| before.len() - 16 * k) {
        let stream = &before[from..];
        if begins(stream)
            && let Some((made, Some(taken))) = some_of(stream, &mut objects)
            && taken.next_multiple_of(16) == stream.len()
        {
            return structures(&objects[..made]);
        }
    }
    None
}

fn structures(objects: &[u8]) -> Option<(u16, u64)> {
    let word = |at: usize| -> Option<u64> { Some(u64::from_le_bytes(objects.get(at..at.checked_add(8)?)?.try_into().ok()?)) };
    if word(0x20)? != STRUCTURES {
        return None;
    }
    let sizes = usize::try_from(word(0x18)?.checked_sub(OBJECTS)?).ok()?;
    Some((word(0x10)? as u16, word(sizes)? & SIZE_BITS))
}

/// Whether `head` leads the title to a console header it has rehydrated, of a structure of no more than `size` bytes.
fn asks_rehydrate(head: &[u8; HEAD], size: u64) -> bool {
    let word = |at: usize| u64::from_le_bytes(head[at..at + 8].try_into().unwrap_or_default());
    let (total, live, pointers) = (word(0x20), word(0x28), word(0x30));
    if live == 0 || live > total || total > size || pointers != 0 || total - live > (HEAD - CONSOLE) as u64 {
        return false;
    }
    let at = (total - live) as usize;
    let flags = u32::from_le_bytes(head[at..at + 4].try_into().unwrap_or_default());
    flags & (REHYDRATE | UNUSABLE) == REHYDRATE
}

/// Whether a zlib stream can begin with `bytes`.
fn begins(bytes: &[u8]) -> bool {
    matches!(*bytes, [0x78, flags, ..] if u16::from_be_bytes([0x78, flags]).is_multiple_of(31))
}

/// As much of the zlib stream `source` as `out` holds: the bytes made, and those it took if it ended. `None`: a damaged one.
fn some_of(source: &[u8], out: &mut [u8]) -> Option<(usize, Option<usize>)> {
    thread_local! {
        static INFLATE: RefCell<zlib_rs::Inflate> = RefCell::new(zlib_rs::Inflate::new(true, 15));
    }
    INFLATE.with_borrow_mut(|state| {
        state.reset(true);
        let (mut taken, mut made) = (0, 0);
        loop {
            let status = state.decompress(&source[taken..], &mut out[made..], zlib_rs::InflateFlush::NoFlush).ok()?;
            let was = (taken, made);
            (taken, made) = (state.total_in() as usize, state.total_out() as usize);
            if matches!(status, zlib_rs::Status::StreamEnd) {
                return Some((made, Some(taken)));
            }
            if made == out.len() || (taken, made) == was {
                return Some((made, None));
            }
        }
    })
}

/// For the line, after its other fields: what was counted since the last.
pub(crate) fn report() -> String {
    let n = std::array::from_fn(|i| N[i].swap(0, Relaxed));
    line(&n, [&ASKED, &MADE, &NS].map(|count| count.swap(0, Relaxed)))
}

fn line(n: &[u64; NAMES.len()], [asked, made, ns]: [u64; 3]) -> String {
    use std::fmt::Write;
    let whole: u64 = n[1..].iter().sum();
    let mut line = format!(
        " bvh4_n={} bvh4_mb_asked={:.1} bvh4_mb_inflated={:.1} bvh4_ms={:.1} bvh4_head={} bvh4_whole={whole}",
        n[0] + whole,
        asked as f64 / 1e6,
        made as f64 / 1e6,
        ns as f64 / 1e6,
        n[0],
    );
    for (name, n) in NAMES.iter().zip(n).skip(1) {
        let _ = write!(line, " bvh4_{name}={n}");
    }
    line
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::sync::Mutex;

    use super::super::readers::Readers;
    use super::super::stats::Served;
    use super::super::store::FileId;
    use super::super::{FILE_VTABLE, File, Instance, Object, execute, inflate_into, read_file, release};
    use super::*;

    thread_local! {
        /// The cut in this thread's requests.
        pub(super) static ON: Cell<Option<bool>> = const { Cell::new(None) };
    }

    const FLAGS: u32 = 0x8102_0006;

    fn zlib(raw: &[u8]) -> Vec<u8> {
        let mut out = vec![0u8; zlib_rs::compress_bound(raw.len())];
        let (n, rc) = zlib_rs::compress_slice(&mut out, raw, zlib_rs::DeflateConfig::new(9));
        assert_eq!(rc, zlib_rs::ReturnCode::Ok);
        let n = n.len();
        out.truncate(n);
        out
    }

    /// A structure of `total` bytes with a body that is nowhere zero.
    fn structure(total: usize) -> Vec<u8> {
        let mut raw = vec![0u8; total];
        let mut x = total as u64 | 1;
        for byte in &mut raw[0x104..] {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            *byte = x as u8 & 0x3F | 1;
        }
        raw[0x20..0x28].copy_from_slice(&(total as u64).to_le_bytes());
        raw[0x28..0x30].copy_from_slice(&(total as u64 - 0x100).to_le_bytes());
        raw[0x100..0x104].copy_from_slice(&FLAGS.to_le_bytes());
        raw
    }

    /// `raw`, filled up with zeros to a multiple of `grain`.
    fn rounded(mut raw: Vec<u8>, grain: usize) -> Vec<u8> {
        raw.resize(raw.len().next_multiple_of(grain), 0);
        raw
    }

    /// An archive's bytes, and where each piece begins and how long it is stored.
    struct Packed {
        bytes: Vec<u8>,
        pieces: Vec<(usize, usize)>,
    }

    /// One file behind `lead` bytes of others: the objects of structures of `sizes`, then `parts`, a stream each.
    fn packed(lead: usize, sizes: &[u64], parts: &[&[u8]]) -> Packed {
        let mut root = vec![0u8; 0x60 + 8 * sizes.len()];
        root[0x10..0x12].copy_from_slice(&(sizes.len() as u16).to_le_bytes());
        root[0x18..0x20].copy_from_slice(&(OBJECTS + 0x60).to_le_bytes());
        root[0x20..0x28].copy_from_slice(&STRUCTURES.to_le_bytes());
        for (i, &size) in sizes.iter().enumerate() {
            // (With flags above it.)
            let word = size | 1u64 << 40 | 3u64 << 54;
            root[0x60 + 8 * i..0x68 + 8 * i].copy_from_slice(&word.to_le_bytes());
        }
        let mut file = Packed { bytes: vec![0xA5; lead.next_multiple_of(16)], pieces: Vec::new() };
        for part in std::iter::once(&root[..]).chain(parts.iter().copied()) {
            let stream = zlib(part);
            file.pieces.push((file.bytes.len(), stream.len()));
            file.bytes.extend(stream);
            file.bytes.resize(file.bytes.len().next_multiple_of(16), 0);
        }
        file
    }

    impl Packed {
        /// What is said of a request for `size` bytes at `offset`.
        fn head(&self, offset: usize, size: usize) -> Result<[u8; HEAD], How> {
            let at = offset.min(NEAR);
            head_of(&self.bytes[offset - at..self.bytes.len().min(offset + AHEAD)], at, size as u64)
        }
    }

    #[test]
    fn archives_of_prebuilt_structures_are_known_by_name() {
        for name in ["core_bvh4.rpf", r"pack\core_bvh4\core_bvh4.rpf", "pack/x_BVH4.RPF", "_bvh4.rpf"] {
            assert!(named(name), "{name}");
        }
        for name in ["", "core.rpf", "bvh4.rpf", "core_bvh4.rpf.bak", "core_bvh4/core.rpf", "\u{e9}bvh4.rpf"] {
            assert!(!named(name), "{name}");
        }
    }

    /// The short way's bytes are the whole stream's first, wherever in the archive the file lies and however its size is
    /// rounded.
    #[test]
    fn the_header_is_that_of_the_whole_stream() {
        for (total, grain) in [(20_480, 1), (47_000, 256), (300_000, 65_536), (1_000_000, 65_536)] {
            let part = rounded(structure(total), grain);
            for lead in [0, 48, 100_000] {
                // (The root's size is the structure's, or that to 256.)
                for size in [total, total.next_multiple_of(256)] {
                    let file = packed(lead, &[size as u64], &[&part]);
                    let (at, stored) = file.pieces[1];
                    let mut whole = vec![0u8; part.len()];
                    assert_eq!(inflate_into(&file.bytes[at..at + stored], &mut whole), Ok(part.len()));
                    let head = file.head(at, part.len()).unwrap_or_else(|how| panic!("{total} {grain} {lead} {size}: {how:?}"));
                    assert_eq!(head[..], whole[..HEAD]);
                }
            }
        }
    }

    /// Two structures, the second past the first one's rounding or inside it, where the request's size says nothing.
    #[test]
    fn two_structures_go_the_whole_way() {
        for (one, two) in [(70_000, 90_000), (47_000, 12_800)] {
            let mut part = rounded(structure(one), 256);
            let sizes = [part.len() as u64, two as u64];
            part.extend(structure(two));
            let part = rounded(part, 65_536);
            let file = packed(4096, &sizes, &[&part]);
            assert_eq!(file.head(file.pieces[1].0, part.len()), Err(How::Two));
        }
        assert_eq!(rounded(structure(47_000), 65_536).len(), 65_536);
    }

    /// The pieces of a structure stored in two, a start inside a piece, a piece with no objects before it, and one whose
    /// request holds more than the structure.
    #[test]
    fn pieces_and_other_starts_go_the_whole_way() {
        let raw = structure(200_000);
        let file = packed(64, &[200_000], &[&raw[..120_000], &raw[120_000..]]);
        let [_, (first, stored), (second, _)] = file.pieces[..] else { panic!("three pieces") };
        assert_eq!(file.head(first, 120_000), Err(How::Part));
        assert_eq!(file.head(second, 80_000), Err(How::Root));
        assert_eq!(file.head(first + (stored / 2).next_multiple_of(16), 80_000), Err(How::Root));
        assert_eq!(file.head(first, 200_000 + 65_536), Err(How::Part));

        let mut alone = file;
        alone.bytes.drain(..first);
        assert_eq!(alone.head(0, 200_000), Err(How::Root));
        // Structures, but another file's: a whole stream before it that is no root.
        let file = packed(64, &[200_000], &[&[7u8; 300], &raw]);
        assert_eq!(file.head(file.pieces[2].0, raw.len()), Err(How::Root));
    }

    #[test]
    fn a_header_that_is_not_to_be_rehydrated_goes_the_whole_way() {
        let odd = |change: &dyn Fn(&mut Vec<u8>)| {
            let mut raw = structure(100_000);
            change(&mut raw);
            let file = packed(64, &[100_000], &[&raw]);
            file.head(file.pieces[1].0, raw.len())
        };
        let put = |at: usize, value: u64| move |raw: &mut Vec<u8>| raw[at..at + 8].copy_from_slice(&value.to_le_bytes());
        assert!(odd(&|_| ()).is_ok());
        // Used as it lies; of no use; no sizes; a size past the root's; pointers; a console header past what is written.
        assert_eq!(odd(&|raw| raw[0x103] &= !1), Err(How::Odd));
        assert_eq!(odd(&|raw| raw[0x102] |= 8), Err(How::Odd));
        assert_eq!(odd(&put(0x28, 0)), Err(How::Odd));
        assert_eq!(odd(&put(0x20, 100_001)), Err(How::Odd));
        assert_eq!(odd(&put(0x28, 100_001)), Err(How::Odd));
        assert_eq!(odd(&put(0x30, 1)), Err(How::Odd));
        assert_eq!(odd(&put(0x28, 100_000 - 0x104)), Err(How::Odd));

        // A stream damaged at its start, and one that ends before the header does.
        let mut file = packed(64, &[100_000], &[&structure(100_000)]);
        let at = file.pieces[1].0;
        file.bytes[at] = 0;
        assert_eq!(file.head(at, 100_000), Err(How::Odd));
        let file = packed(64, &[100_000], &[&structure(100_000)[..0x120]]);
        assert_eq!(file.head(file.pieces[1].0, 100_000), Err(How::Odd));
    }

    /// Whole requests on an archive, the cut on and off by turns: on, the header is the same and the rest is left; off again,
    /// all of it is there (nothing short was kept for the next).
    #[test]
    fn requests_with_the_cut_on_and_off_by_turns() {
        let one = rounded(structure(300_000), 65_536);
        let mut two = rounded(structure(47_000), 256);
        let sizes = [two.len() as u64, 12_800];
        two.extend(structure(12_800));
        let two = rounded(two, 65_536);
        let (first, second) = (packed(64, &[300_032], &[&one]), packed(0, &sizes, &[&two]));
        let behind = first.bytes.len();
        let name = format!("larp-bvhhead-{}_bvh4.rpf", std::process::id());
        let path = std::env::temp_dir().join(&name);
        std::fs::write(&path, [&first.bytes[..], &second.bytes[..]].concat()).unwrap();
        let host = std::fs::File::open(&path).unwrap();
        let object = Instance::create(Object::new("dstorage file", &FILE_VTABLE), File {
            id: FileId::of(&name, &host),
            file: host,
            readers: Readers::new(),
            prebuilt: named(&name),
        });
        let run = |on: bool, offset: usize, stored: usize, size: usize| {
            let mut out = vec![0x11u8; size];
            let request = Request {
                options: ZLIB,
                destination: out.as_mut_ptr().cast(),
                _page_offset: 0,
                destination_size: size as u32,
                source: object.cast_const(),
                offset: offset as u64,
                source_size: stored as u32,
                intermediate_size: 0,
                tag: 0,
                name: std::ptr::null(),
            };
            ON.set(Some(on));
            let done = execute(&request, Some(&Destination::Title));
            ON.set(None);
            assert!(matches!(done, Ok(Served::Decoded | Served::Stored)), "on {on}, at {offset}");
            out
        };
        #[cfg(feature = "monitors")]
        let left = UNREAD;
        #[cfg(not(feature = "monitors"))]
        let left = 0x11u8;
        let ((at_one, stored_one), (at_two, stored_two)) = (first.pieces[1], second.pieces[1]);
        for on in [true, false, true, true, false, false] {
            let out = run(on, at_one, stored_one, one.len());
            if on {
                assert_eq!(out[..HEAD], one[..HEAD]);
                assert!(out[HEAD..].iter().all(|&byte| byte == left), "the rest was written");
            } else {
                assert!(out == one, "not the whole structure");
            }
            assert!(run(on, behind + at_two, stored_two, two.len()) == two, "not both structures, on {on}");
        }
        release(object.cast::<Instance<File>>());
        std::fs::remove_file(&path).unwrap();
    }

    #[test]
    fn the_line_adds_up() {
        let line = line(&[5, 0, 1, 2, 3, 4, 0, 6], [1_500_000, 260_000, 12_340_000]);
        assert_eq!(
            line,
            " bvh4_n=21 bvh4_mb_asked=1.5 bvh4_mb_inflated=0.3 bvh4_ms=12.3 bvh4_head=5 bvh4_whole=16 bvh4_off=0 bvh4_kind=1 \
             bvh4_small=2 bvh4_root=3 bvh4_two=4 bvh4_part=0 bvh4_odd=6"
        );
        assert_eq!(NAMES[How::Odd as usize], "odd");
        assert_eq!(NAMES[How::Two as usize], "two");
    }

    /// Every piece of the title's own archives, whole and by its header: the same bytes, and behind a structure served so
    /// nothing but zeros. (A request is taken to be as large as what its stream makes.) Run on the release build:
    /// `cargo test --release -p larp-hle --lib the_titles_own_structures -- --ignored --nocapture`.
    #[test]
    #[ignore = "inflates all of the title's prebuilt structures (8 GB stored): minutes"]
    fn the_titles_own_structures_agree() {
        const RANGE: usize = 64 << 20;
        /// No stream is longer, stored or made.
        const LONGEST: usize = 32 << 20;
        let title = larp_testkit::title().expect("the title's executable");
        let packs = std::fs::read_dir(title.parent().unwrap().join("pack")).unwrap();
        let archives: Vec<std::path::PathBuf> = packs
            .flatten()
            .filter_map(|pack| std::fs::read_dir(pack.path()).ok())
            .flat_map(|files| files.flatten())
            .map(|file| file.path())
            .filter(|path| named(&path.to_string_lossy()))
            .collect();
        // By [`How`]: pieces, and their bytes.
        let totals = Mutex::new([[0u64; 2]; NAMES.len()]);
        for path in &archives {
            let file = std::fs::File::open(path).unwrap();
            let len = file.metadata().unwrap().len();
            let next = AtomicU64::new(0);
            std::thread::scope(|s| {
                for _ in 0..4 {
                    s.spawn(|| {
                        let (mut held, mut made) = (vec![0u8; NEAR + RANGE + LONGEST], vec![0u8; LONGEST]);
                        let mut counts = [[0u64; 2]; NAMES.len()];
                        loop {
                            let start = next.fetch_add(RANGE as u64, Relaxed);
                            if start >= len {
                                break;
                            }
                            let from = start.saturating_sub(NEAR as u64);
                            let held = &mut held[..(NEAR + RANGE + LONGEST).min((len - from) as usize)];
                            read_file(&file, from, held).unwrap();
                            let mut at = (start - from) as usize;
                            let end = held.len().min(at + RANGE);
                            while at < end {
                                let stream = if begins(&held[at..]) { some_of(&held[at..], &mut made) } else { None };
                                assert!(!matches!(stream, Some((LONGEST, None))), "a longer stream at {}", from + at as u64);
                                let Some((n, Some(taken))) = stream else {
                                    at += 16;
                                    continue;
                                };
                                let how = judge(held, at, taken, &made[..n]);
                                counts[how as usize][0] += 1;
                                counts[how as usize][1] += n as u64;
                                at = (at + taken).next_multiple_of(16);
                            }
                        }
                        let mut totals = totals.lock().unwrap();
                        for (total, count) in totals.iter_mut().zip(counts) {
                            total[0] += count[0];
                            total[1] += count[1];
                        }
                    });
                }
            });
        }
        let totals = totals.into_inner().unwrap();
        for (name, [n, bytes]) in NAMES.iter().zip(totals) {
            println!("{name}: {n} pieces, {:.1} MB", bytes as f64 / 1e6);
        }
        println!("{} archives", archives.len());
        assert!(totals[How::Head as usize][0] > 0 && totals[How::Two as usize][0] > 0);
    }

    /// How the piece at `held[at]` goes, `taken` bytes stored and `whole` made; what the short way gives is checked against it.
    fn judge(held: &[u8], at: usize, taken: usize, whole: &[u8]) -> How {
        if whole.len() <= SMALL as usize {
            return How::Small;
        }
        let back = at.min(NEAR);
        match head_of(&held[at - back..at + taken.min(AHEAD)], back, whole.len() as u64) {
            Ok(head) => {
                assert_eq!(head[..], whole[..HEAD]);
                let total = u64::from_le_bytes(head[0x20..0x28].try_into().unwrap()) as usize;
                assert!(whole[total..].iter().all(|&byte| byte == 0), "something behind a structure of {total} bytes");
                How::Head
            }
            Err(how) => how,
        }
    }
}
