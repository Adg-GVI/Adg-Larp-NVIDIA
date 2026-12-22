//! CGBJ C3BV: the views of buffers the title's binder makes, named from the
//! few of their words that vary ([`crate::sixty::CUT_BINDER`]).
//! `docs/topics/bv-ports.md`.
//!
//! After bandaid's `placed_buffer` (github.com/dasidk/bandaid,
//! `crates/larp-gpu/src/descriptor.rs`, GPL-3.0-or-later).
//!
//! The title makes tens of thousands of shader views of buffers a frame
//! through [`super::create_placed_srv`], from three functions that build the
//! two descriptions on their stack in one pattern (the binder `0x144d9dce0`,
//! its compute twin `0x144e32500`, the maker of pending views
//! `0x144d9f200`). Only the buffer's size, the view's format, elements,
//! stride, flags and image format, and the address differ from view to view
//! ([`varying`]), and the words the console never reads
//! ([`super::without_junk`]). A view's shape is every word but the address
//! and those, so in the pattern it is a function of the words that vary: a
//! thread keeps the shapes' numbers by them, compared whole, where the way
//! for any view hashes and compares all 29 words of a shape and copies both
//! descriptions three times.
//!
//! The record is the one of the other way, word for word: the same number
//! ([`super::shape_number`] gives it at first, and a shape's number never
//! changes, so what a thread keeps stands while the cut is off), and the
//! same carried words ([`stage::carry_fed`] for bytes of the fed heap, asked
//! at each view; [`stage::carry`] for any other). What the other way does
//! beside it is for textures (`crate::texevents`, `crate::mips`), or done
//! here too (the counts of junk and shapes, the host slot of the title's
//! write). A description off the pattern, by whatever word, a mip handle for
//! an address, and an address past a record's bits go the other way.

use std::cell::{Cell, RefCell};
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};

use super::{PLACED_ADDRESS_BITS, Tally, View, host, placed_words, shape_number, shape_of, stage, tally, without_junk};
use crate::sixty::{CUT_BINDER, cut_asked};
use crate::threadset::Held;

/// The words of the resource description that are the same in every view of
/// the binder's: a buffer, one row, one slice and mip, one sample, laid out
/// in rows, no flags. Its size (4, 5) varies; 1 and 13 are padding.
const RESOURCE: [u32; 14] = [1, 0, 0, 0, 0, 0, 1, 0x0001_0001, 0, 1, 0, 1, 0, 0];
const RESOURCE_SAME: [u32; 14] = [!0, 0, !0, !0, 0, 0, !0, !0, !0, !0, !0, !0, !0, 0];

/// The words of the view description that are: of a buffer, the plain
/// mapping, from its first element, the console's fields after the image
/// format 0. Format (0), elements (6), stride (7), flags (8) and image
/// format (12) vary, and the address (10, 11); 3 and 9 are padding.
const VIEW: [u32; 16] = [0, 1, 0x1688, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
const VIEW_SAME: [u32; 16] = [0, !0, !0, 0, !0, !0, 0, 0, 0, 0, 0, 0, 0, !0, !0, !0];

/// Whether the two descriptions are in the binder's pattern.
fn in_pattern(resource: &[u32; 14], desc: &[u32; 16]) -> bool {
    let mut off = 0;
    for ((word, same), mask) in resource.iter().zip(&RESOURCE).zip(&RESOURCE_SAME) {
        off |= (word ^ same) & mask;
    }
    for ((word, same), mask) in desc.iter().zip(&VIEW).zip(&VIEW_SAME) {
        off |= (word ^ same) & mask;
    }
    off == 0
}

/// The words a view in the pattern is told from the others by, the address
/// aside: the buffer's size, the view's format, elements, stride, flags and
/// image format.
fn varying(resource: &[u32; 14], desc: &[u32; 16]) -> [u32; 7] {
    [resource[4], resource[5], desc[0], desc[6], desc[7], desc[8], desc[12]]
}

/// What is kept of a view, by its [`varying`] words: its shape's number, and
/// the bytes it reads from its buffer's start as a raw or structured view (0:
/// a typed one, which no record carries as bytes, or none a record can say).
#[derive(Clone, Copy)]
struct Known {
    words: [u32; 7],
    shape: u32,
    bytes: u32,
}

/// Places of a thread's [`KNOWN`].
const PLACES: usize = 1 << 9;

/// A view's place in [`KNOWN`].
fn place(words: &[u32; 7]) -> usize {
    let two = |a: u32, b: u32| u64::from(a) | u64::from(b) << 32;
    let mut h = 0u64;
    for word in [two(words[0], words[3]), two(words[2], words[4]), two(words[1], words[5]), u64::from(words[6])] {
        h = (h ^ word).wrapping_mul(0x9E37_79B9_7F4A_7C15);
        h ^= h >> 32;
    }
    (h >> 16) as usize % PLACES
}

thread_local! {
    /// The views the thread named last, each at the place its words hash to.
    static KNOWN: RefCell<Vec<Option<Known>>> = const { RefCell::new(Vec::new()) };
}

/// What is kept of the view, whose descriptions are in the pattern; `None`
/// where its shape has no number (all of them given).
fn known(resource: &[u32; 14], desc: &[u32; 16]) -> Option<Known> {
    let words = varying(resource, desc);
    let at = place(&words);
    let kept = KNOWN.with_borrow(|known| known.get(at).copied().flatten()).filter(|k| k.words == words);
    if kept.is_some() {
        // (The other way finds it in the thread's own list too.)
        tally(Tally::Own);
        #[cfg(feature = "diagnostics")]
        super::SHAPES_NUMBERED[0].fetch_add(1, Relaxed);
        count(N::Kept);
        return kept;
    }
    let shape = shape_number(shape_of(false, resource, desc).0)?;
    let bytes = match host::untyped_window(&without_junk(false, resource, desc).1) {
        Some((0, bytes)) => u32::try_from(bytes).unwrap_or(0),
        _ => 0,
    };
    let new = Known { words, shape, bytes };
    KNOWN.with_borrow_mut(|known| {
        if known.is_empty() {
            known.resize(PLACES, None);
        }
        known[at] = Some(new);
    });
    count(N::New);
    Some(new)
}

/// The record of the title's view (its descriptions as it passed them)
/// written at the slot `handle` (not 0) as [`super::placed_record`] writes
/// it, if it is one of the binder's; else nothing is done.
pub(super) fn placed(resource: &[u32; 14], desc: &[u32; 16], handle: u64) -> bool {
    // (An address of the title's memory: a mip handle is past it.)
    const _: () = assert!(crate::mips::HANDLE >> PLACED_ADDRESS_BITS != 0);
    let address = u64::from(desc[10]) | u64::from(desc[11]) << 32;
    if address >> PLACED_ADDRESS_BITS != 0 || !in_pattern(resource, desc) {
        count(N::Off);
        return false;
    }
    let Some(known) = known(resource, desc) else {
        count(N::Off);
        return false;
    };
    #[cfg(feature = "diagnostics")]
    super::NAMED_WHOLE[1].fetch_add(1, Relaxed);
    let [i, generation] = placed_words(known.shape, address);
    let width = u64::from(resource[4]) | u64::from(resource[5]) << 32;
    let carried = match stage::carry_fed(address, width, known.bytes, i, generation) {
        Some(carried) => {
            count(N::Bytes);
            if checked() {
                let (resource, desc) = without_junk(false, resource, desc);
                let other = stage::carry(&View::Placed(false, resource, desc), i, generation);
                static SAID: std::sync::Once = std::sync::Once::new();
                if other != carried {
                    SAID.call_once(|| tracing::warn!("c3bv binder check: {carried:x?} here, {other:x?} the other way (said once)"));
                }
            }
            carried
        }
        None => {
            let (resource, desc) = without_junk(false, resource, desc);
            stage::carry(&View::Placed(false, resource, desc), i, generation)
        }
    };
    super::write_words(handle, i, generation, Some(carried));
    super::mirror(handle, host::By::Write);
    true
}

/// Whether the words of the fed heap's bytes are compared with the other
/// way's (`LARP_PLAIN_CHECK=1`): no unit test has a fed heap.
fn checked() -> bool {
    static CHECKED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *CHECKED.get_or_init(|| std::env::var_os("LARP_PLAIN_CHECK").is_some_and(|v| v == "1"))
}

/// What is counted while the cut is on.
#[derive(Clone, Copy)]
#[repr(usize)]
enum N {
    /// Views named from the thread's list, and through the shapes' own.
    Kept,
    New,
    /// Views that went the other way.
    Off,
    /// Of those named here: records that carry bytes of the fed heap.
    Bytes,
}
const KINDS: usize = 4;

static TOTAL: [AtomicU64; KINDS] = [const { AtomicU64::new(0) }; KINDS];

/// A thread's counts go to the totals after this many of a kind.
const TOGETHER: u32 = 256;

thread_local! {
    static COUNTS: Cell<[u32; KINDS]> = const { Cell::new([0; KINDS]) };
}

fn count(what: N) {
    COUNTS.with(|c| {
        let mut counts = c.get();
        let n = &mut counts[what as usize];
        *n += 1;
        if *n == TOGETHER {
            *n = 0;
            TOTAL[what as usize].fetch_add(u64::from(TOGETHER), Relaxed);
        }
        c.set(counts);
    });
}

/// Has the line written every 5 s where the run asks for the cut (once).
pub(super) fn begin() {
    static BEGUN: std::sync::Once = std::sync::Once::new();
    BEGUN.call_once(|| {
        if cut_asked(CUT_BINDER) {
            crate::threadset::each_step(line);
        }
    });
}

/// The line: over its window, the title's shader views of placed memory made
/// with the cut on (each thread's last few hundred not told yet).
fn line() {
    static HELD: Held = Held::new();
    static FRAMES: AtomicU64 = AtomicU64::new(0);
    let on = HELD.over(CUT_BINDER);
    let now = crate::frame::current();
    let frames = now.saturating_sub(FRAMES.swap(now, Relaxed));
    let [kept, new, off, bytes]: [u64; KINDS] = std::array::from_fn(|i| TOTAL[i].swap(0, Relaxed));
    tracing::info!(
        target: "larp_gpu::dropit",
        "c3bv binder: cut={on} frames={frames} views={} kept={kept} new={new} other_way={off} of_fed_bytes={bytes}",
        kept + new + off,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A slot of 32 bytes as the title has them.
    #[repr(align(32))]
    struct Slot([u32; 8]);

    /// The binder's descriptions of `elements` elements at `address`, with
    /// `junk` where it leaves its stack as it was.
    fn binders(
        (width, address): (u64, u64),
        (format, elements, stride, image): (u32, u32, u32, u32),
        junk: u32,
    ) -> ([u32; 14], [u32; 16]) {
        let resource =
            [1, junk, 0, 0, width as u32, (width >> 32) as u32, 1, 0x1_0001, 0, 1, 0, 1, 0, junk.rotate_left(7)];
        let flags = u32::from(format == 0x27 && stride == 0);
        let (low, high) = (address as u32, (address >> 32) as u32);
        let junk = (junk ^ 0x55, junk.rotate_left(13));
        let view = [format, 1, 0x1688, junk.0, 0, 0, elements, stride, flags, junk.1, low, high, image, 0, 0, 0];
        (resource, view)
    }

    /// The record the way for any view writes.
    fn other_way(resource: &[u32; 14], desc: &[u32; 16]) -> [u32; 8] {
        let mut slot = Slot([0xAAAA_AAAA; 8]);
        let at = std::ptr::from_mut(&mut slot);
        let (resource, desc) = without_junk(false, resource, desc);
        super::super::placed_record(at as u64, View::Placed(false, resource, desc));
        // SAFETY: the local above.
        unsafe { (*at).0 }
    }

    /// The record written here, if it is.
    fn this_way(resource: &[u32; 14], desc: &[u32; 16]) -> Option<[u32; 8]> {
        let mut slot = Slot([0xAAAA_AAAA; 8]);
        let at = std::ptr::from_mut(&mut slot);
        let done = placed(resource, desc, at as u64);
        // SAFETY: the local above.
        let words = unsafe { (*at).0 };
        assert!(done || words == [0xAAAA_AAAA; 8], "nothing written where it is not done here");
        done.then_some(words)
    }

    fn next(state: &mut u64) -> u32 {
        *state = state.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        (*state >> 33) as u32
    }

    #[test]
    fn c3bv_binder_records_are_the_other_ways_word_for_word() {
        let mut state = 0xC3B7;
        // (Formats: raw, structured, typed; as many of a set as meet at one place at times.)
        let formats = [(0x27, 0, 0x27), (0, 16, 0x4d), (0, 48, 0x4d), (0x1c, 0, 0x38), (0x2a, 0, 0x14), (0x02, 0, 0x4d)];
        for n in 0..6_000u32 {
            let (format, stride, image) = formats[next(&mut state) as usize % formats.len()];
            let elements = [0, 1, 4, 64, 1 << 20, u32::MAX][next(&mut state) as usize % 6].wrapping_add(n % 40);
            let width = match next(&mut state) % 4 {
                0 => 0,
                1 => 0x1_0000_0000 | u64::from(n),
                _ => u64::from(next(&mut state) % 700) * 16,
            };
            let address = u64::from(next(&mut state)) << 8 | u64::from(n & 0xF0);
            let (resource, desc) = binders((width, address), (format, elements, stride, image), next(&mut state));
            assert!(in_pattern(&resource, &desc));
            let here = this_way(&resource, &desc).expect("in the pattern");
            assert_eq!(here, other_way(&resource, &desc), "{resource:x?} {desc:x?}");
        }
    }

    #[test]
    fn c3bv_binder_every_word_of_a_view_tells_it_or_sends_it_the_other_way() {
        let (resource, desc) = binders((4096, 0x12_3456_0000), (0x27, 1024, 0, 0x27), 0x7ff6_1234);
        let first = this_way(&resource, &desc).expect("in the pattern");
        for word in 0..14 {
            for bit in [1u32, 1 << 9, 1 << 31] {
                let mut other = resource;
                other[word] ^= bit;
                match this_way(&other, &desc) {
                    Some(record) => {
                        assert_eq!(record, other_way(&other, &desc), "resource word {word}");
                        assert_eq!(record == first, matches!(word, 1 | 13), "resource word {word}");
                        assert!(matches!(word, 1 | 4 | 5 | 13), "resource word {word} is the pattern's");
                    }
                    None => assert!(!matches!(word, 1 | 4 | 5 | 13), "resource word {word} varies"),
                }
            }
        }
        for word in 0..16 {
            for bit in [1u32, 1 << 7, 1 << 31] {
                let mut other = desc;
                other[word] ^= bit;
                // (An address past the record's bits goes the other way.)
                let past = word == 11 && bit == 1 << 31;
                match this_way(&resource, &other) {
                    Some(record) => {
                        assert_eq!(record, other_way(&resource, &other), "view word {word}");
                        assert_eq!(record == first, matches!(word, 3 | 9), "view word {word}");
                        assert!(matches!(word, 0 | 3 | 6..=12) && !past, "view word {word} is the pattern's");
                    }
                    None => assert!(past || matches!(word, 1 | 2 | 4 | 5 | 13..=15), "view word {word} varies"),
                }
            }
        }
    }

    #[test]
    fn c3bv_binder_a_mip_handle_and_a_far_address_go_the_other_way() {
        for address in [crate::mips::HANDLE, crate::mips::HANDLE | 0x1000, 1 << PLACED_ADDRESS_BITS, u64::MAX] {
            let (resource, desc) = binders((256, address), (0x27, 64, 0, 0x27), 0);
            assert!(this_way(&resource, &desc).is_none(), "{address:#x}");
        }
        let last = (1 << PLACED_ADDRESS_BITS) - 1;
        let (resource, desc) = binders((256, last), (0x27, 64, 0, 0x27), 0);
        assert_eq!(this_way(&resource, &desc), Some(other_way(&resource, &desc)));
    }

    #[test]
    fn c3bv_binder_keeps_the_bytes_an_untyped_view_reads() {
        let bytes = |format: u32, elements: u32, stride: u32| {
            let (resource, desc) = binders((1 << 20, 0x5000), (format, elements, stride, 0), 0xFFFF_FFFF);
            known(&resource, &desc).expect("a shape").bytes
        };
        assert_eq!(bytes(0x27, 100, 0), 400);
        assert_eq!(bytes(0, 100, 48), 4800);
        assert_eq!(bytes(0x1c, 100, 0), 0, "a typed view");
        assert_eq!(bytes(0, 1 << 30, 16), 0, "more than a record says");
    }
}
