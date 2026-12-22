//! CGBJ C3BV: the views a table's list needs only the slot of
//! ([`crate::sixty::CUT_PLAIN`]). `docs/topics/bv-ports.md`.
//!
//! After bandaid's `PLAIN` (github.com/dasidk/bandaid,
//! `crates/larp-gpu/src/descriptor/stage.rs`, GPL-3.0-or-later).
//!
//! The first time a list names a staged view it takes the view and makes its
//! memory readable (`crate::draw`'s `readable`): the view's copy asked for,
//! its texture noted as the list's. For most of what the title's tables show
//! that leaves nothing behind that anything reads. Those are the plain views
//! ([`Kept::plain`]), told at their making, when all that decides it is
//! found, by a bit of their entry's key ([`PLAIN`]). The bit is set whether
//! the cut is on or not and means nothing to the ways beside [`plain`]
//! ([`super::answers`] masks it), so a view made under either state is right
//! under both. A view stands while its entry answers, and a change that makes
//! it another makes it again with a bit of its own.

use std::sync::Arc;
use std::sync::atomic::Ordering::Acquire;

use super::{
    Entry, KIND_SHIFT, Kept, Live, MIP, PLACED, PLACED_TABLE, Record, TEXTURE, View, answers, carried_bytes,
    carried_entry, entry_made, kept_answering, live_ref, now, of_nothing, touch,
};
use crate::descriptor::host::{TextureSide, TextureUse};
use crate::descriptor::{CONSTANT, constant_of};
use crate::shadow::Shadow;

/// The flag of [`Entry::key`] beside [`TEXTURE`], in the generation's kind
/// bits (0 for every entry's): the view is plain.
pub(super) const PLAIN: u32 = 1 << 30;

impl Kept {
    /// Whether a list that names the view for a read has nothing to do for
    /// it but, of the fed heap's bytes, to hold the heap's one copy.
    pub(super) fn plain(&self) -> bool {
        plain_view(&self.view, self.resolved.as_ref().map(|(copy, ..)| copy.fed()), self.texture.as_ref())
    }
}

/// [`Kept::plain`] of `view`, a buffer view whose copy is the fed heap's or
/// another's (`fed`), or a texture view that a use finds to be `texture`.
///
/// - A view of nothing.
/// - A shader view of a buffer in the fed heap: its card buffer is the
///   layer's for the run. (Not a buffer object's copy, whose use under an
///   open lock the list notes; no piece, whose release ends it; no memory
///   the card owns; no copy refreshed at each submission.)
/// - A shader view of a texture object the card neither draws to nor writes
///   (no target, depth or unordered access flag) and that is not a texture
///   of the layer's own at rest: only copies write it. The note of a read
///   moves no barrier of the title's; it is read for the order between the
///   host's queues. There a copy back's layout change waits for the whole
///   flight where the texture is not named (`crate::host`'s `untold`,
///   `bracketed`); a copy into it against this read would be ordered by the
///   title's fences alone, so the cut is not used once the host's compute
///   queue is (`crate::draw`'s `plain::on`).
/// - A view of a placed texture the registry took (`crate::texevents`):
///   `readable` finds no texture object there and does nothing.
///
/// Every other view has work in each list: one placed over a texture object,
/// a view in another format of a texture the card writes (`cast`), one that
/// shows another texture's texels (`alias`), a depth texture's twin, and any
/// unordered view but the null one.
fn plain_view(view: &View, fed: Option<bool>, texture: Option<&TextureUse>) -> bool {
    if of_nothing(view) {
        return true;
    }
    if !matches!(view, View::Shader(..) | View::Placed(false, ..)) {
        return false;
    }
    if let Some(fed) = fed {
        return fed;
    }
    let Some(TextureUse { placed: None, side: TextureSide { cast: false, copy, twin: None, alias: None } }) = texture else {
        return false;
    };
    match (view, copy) {
        (View::Shader(..), Some(copy)) => only_copies_write(copy.rest().is_some(), copy.flags()),
        (View::Placed(..), None) => true,
        _ => false,
    }
}

/// Whether a texture with the creation `flags`, `at_rest` in a state of the
/// layer's or not, is written by copies alone: no target, depth or unordered
/// access (`D3D12_RESOURCE_FLAGS`).
fn only_copies_write(at_rest: bool, flags: u32) -> bool {
    !at_rest && flags & 0x7 == 0
}

/// What a list names for a record with nothing of its own to do.
pub(crate) enum Plain<'a> {
    /// Bytes of the fed heap ([`carried_bytes`]), by their place.
    Bytes { at: u64, len: u32 },
    /// The constants of a constant buffer view (not the null one): by their
    /// place, where the fed heap has them.
    Constants { at: u64, size: u32 },
    /// A plain view's slot in the shader-visible heap; of a buffer view, the
    /// fed heap's copy it reads (its address and bytes there), which the
    /// list holds.
    Slot { index: u32, copy: Option<(&'a Arc<Shadow>, u64, u64)> },
}

/// What record `r` names plainly for a list that is `live`; `None`: the ways
/// for any view say. `slots`: a staged view's slot may be named (the staging
/// region is in the view heap, and the entry's stage only reads it).
///
/// A slot is found as [`super::quick`] finds one, by the load of its entry's
/// key: the list was live before that look, so the view stays at the slot
/// until the list ends (the module notes, "The order of lists"). Its use is
/// noted as [`super::take`] notes one, at every look.
pub(crate) fn plain<'a>(r: &Record, slots: bool, live: &Live) -> Option<Plain<'a>> {
    debug_assert!(live.serial() != 0, "a plain view named for a list not live");
    let words = u64::from(r.generation) << 32 | u64::from(r.i);
    match r.generation >> KIND_SHIFT {
        0 if slots => slot(entry_made(r.i)?, r.generation, None),
        CONSTANT => match constant_of(r.i, r.generation) {
            View::Constant(at, size) if at != 0 && size != 0 => Some(Plain::Constants { at, size }),
            _ => None,
        },
        PLACED | MIP => {
            if let Some((at, len)) = carried_bytes(r) {
                return Some(Plain::Bytes { at, len });
            }
            if !slots {
                return None;
            }
            let (i, generation) = carried_entry(r)?;
            slot(PLACED_TABLE.made(i)?, generation, Some(words))
        }
        _ => None,
    }
}

/// The slot entry `e` answers with for records of `generation`, if its view
/// is plain (`words`: as for [`kept_answering`]).
fn slot<'a>(e: &Entry, generation: u32, words: Option<u64>) -> Option<Plain<'a>> {
    let key = e.key.load(Acquire);
    let flags = (key >> 32) as u32;
    if flags & PLAIN == 0 || !answers(key, generation) {
        return None;
    }
    let copy = if flags & TEXTURE != 0 {
        None
    } else {
        let kept: &'a Kept = live_ref(kept_answering(e, key, generation, words)?);
        kept.resolved.as_ref().map(|(copy, at, len)| (copy, *at, *len))
    };
    touch(&e.used, now());
    Some(Plain::Slot { index: key as u32, copy })
}

#[cfg(test)]
mod tests {
    use super::super::{TABLE, bytes_words, entry_words, quick};
    use super::*;
    use crate::descriptor::words_for;

    fn live() -> Live {
        let mut live = Live::default();
        live.begin();
        live
    }

    #[test]
    fn c3bv_plain_an_entry_answers_the_same_with_the_bit_and_without() {
        for generation in [1u32, 2, 77, (1 << 30) - 1] {
            for flags in [0, TEXTURE] {
                for asked in [generation, generation ^ 1, generation | TEXTURE, generation | PLAIN, 0] {
                    let key = |flags: u32| u64::from(generation | flags) << 32 | 0x1234;
                    assert_eq!(answers(key(flags), asked), answers(key(flags | PLAIN), asked), "{generation:#x} {asked:#x}");
                    assert_eq!(answers(key(flags | PLAIN), asked), asked == generation);
                }
            }
        }
    }

    #[test]
    fn c3bv_plain_a_slot_is_the_one_the_other_way_finds_and_only_of_a_plain_view() {
        // (An entry of the last page: no view of the other tests' lies there.)
        let i = (super::super::PAGE * super::super::PAGES - 1) as u32;
        let e = TABLE.entry(i).expect("a page");
        let live = live();
        let record = |generation: u32| Record { i, generation, carried: [0; 5] };
        for index in [0u32, 5, 0xF_FFFF] {
            for (flags, named) in [(PLAIN | TEXTURE, true), (TEXTURE, false), (0, false), (PLAIN, false)] {
                e.key.store(u64::from(9 | flags) << 32 | u64::from(index), std::sync::atomic::Ordering::Release);
                let found = plain(&record(9), true, &live);
                let slot = match &found {
                    Some(Plain::Slot { index, copy: None }) => Some(*index),
                    None => None,
                    Some(_) => panic!("neither bytes nor constants, and no copy"),
                };
                // (A buffer's with no view in its entry's place goes the other way.)
                assert_eq!(slot, named.then_some(index), "flags {flags:#x}");
                assert_eq!(quick(&record(9)).map(|q| q.index), Some(index), "the other way finds each");
                assert!(plain(&record(9), false, &live).is_none(), "no slot where none may be named");
                assert!(plain(&record(8), true, &live).is_none(), "nor for another generation");
            }
        }
        e.key.store(0, std::sync::atomic::Ordering::Release);
        assert!(plain(&record(9), true, &live).is_none(), "nor of an entry that ended");
        e.used.store(0, std::sync::atomic::Ordering::Release);
    }

    #[test]
    fn c3bv_plain_a_record_read_whole_is_the_one_the_counted_read_gives() {
        #[repr(align(32))]
        struct Slot([u64; 4]);
        for generation in [5, PLACED << KIND_SHIFT | 0x123, MIP << KIND_SHIFT | 9, 0x3FFF_FFFF] {
            let mut slot = Slot([0; 4]);
            let at = std::ptr::from_mut(&mut slot);
            assert!(crate::descriptor::record_in(&[0; 4]).is_none(), "a slot nothing was written into");
            crate::descriptor::write_words(at as u64, 0xDEAD_BEEF, generation, Some([1, 2, 0x8000_0003, 4, u32::MAX]));
            let counted = crate::descriptor::staged_record(at as u64).expect("a record");
            // SAFETY: the local above.
            let whole = crate::descriptor::record_in(&unsafe { (*at).0 }).expect("a record");
            let words = |r: &Record| (r.i, r.generation, r.carried);
            assert_eq!(words(&whole), words(&counted));
            assert_eq!(words(&whole), (0xDEAD_BEEF, generation, [1, 2, 0x8000_0003, 4, u32::MAX]));
        }
    }

    #[test]
    fn c3bv_plain_bytes_and_constants_are_the_ones_the_record_names() {
        let live = live();
        for (at, len) in [(0x12_3456_7800u64, 64u32), (0x10, 1), (0xFF_FFFF_FFF0, u32::MAX)] {
            for generation in [PLACED << KIND_SHIFT | 0x155, MIP << KIND_SHIFT | 7] {
                let mut r = Record { i: at as u32, generation, carried: [0; 5] };
                assert!(plain(&r, true, &live).is_none(), "a record that carries nothing");
                r.carried = bytes_words(&r, at, len);
                let Some(Plain::Bytes { at: a, len: l }) = plain(&r, false, &live) else { panic!("bytes") };
                assert_eq!((a, l), (at, len));
                assert_eq!(carried_bytes(&r), Some((at, len)));
                r.carried[0] ^= 1;
                assert!(plain(&r, true, &live).is_none(), "words that are not the record's");
                // (An entry never given out.)
                r.carried = entry_words(&r, u32::MAX, 3);
                assert!(plain(&r, true, &live).is_none());
            }
        }
        for (at, size) in [(0x1_0000u64, 256u32), (0x7F_1234_5670, 16), (0x4000, 80 << 10)] {
            let [i, generation] = words_for(View::Constant(at, size));
            let r = Record { i, generation, carried: [0; 5] };
            let Some(Plain::Constants { at: a, size: s }) = plain(&r, false, &live) else { panic!("constants") };
            assert_eq!((a, s), (at, size));
        }
        for null in [View::Constant(0, 256), View::Constant(0x1000, 0)] {
            let [i, generation] = words_for(null);
            assert!(plain(&Record { i, generation, carried: [0; 5] }, true, &live).is_none(), "the null view of constants");
        }
    }

    #[test]
    fn c3bv_plain_only_a_view_no_list_has_work_for_is_marked() {
        let texture = |placed, cast, alias| TextureUse { placed, side: TextureSide { cast, copy: None, twin: None, alias } };
        let mut resource = [0u32; 14];
        resource[0] = 3;
        let placed = View::Placed(false, resource, [0; 16]);
        let shader = View::Shader(0x1000, None);
        for view in [View::Shader(0, None), View::Shader(0, Some([7; 10])), View::Unordered(0, 0, None)] {
            assert!(plain_view(&view, None, None), "a view of nothing: {view:?}");
        }
        assert!(plain_view(&shader, Some(true), None), "a buffer of the fed heap");
        assert!(!plain_view(&shader, Some(false), None), "a buffer with a copy of its own");
        assert!(!plain_view(&shader, None, None), "nothing kept of it");
        assert!(plain_view(&placed, None, Some(&texture(None, false, None))), "a texture of the registry's");
        assert!(!plain_view(&placed, None, Some(&texture(Some(shader.clone()), false, None))), "one over an object");
        assert!(!plain_view(&placed, None, Some(&texture(None, true, None))), "a cast");
        assert!(!plain_view(&placed, None, Some(&texture(None, false, Some(1)))), "an alias");
        assert!(!plain_view(&shader, None, Some(&texture(None, false, None))), "a texture with no host copy yet");
        assert!(only_copies_write(false, 0) && only_copies_write(false, 0x8), "(0x8: no shader reads it)");
        for flags in 1..8 {
            assert!(!only_copies_write(false, flags), "the card writes it: {flags:#x}");
        }
        assert!(!only_copies_write(true, 0), "one at rest");
        for view in [View::Unordered(0x1000, 0, None), View::Placed(true, resource, [0; 16])] {
            assert!(!plain_view(&view, Some(true), Some(&texture(None, false, None))), "an unordered view: {view:?}");
        }
    }
}
