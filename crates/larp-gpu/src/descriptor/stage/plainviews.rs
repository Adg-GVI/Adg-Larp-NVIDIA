//! C3BV: the views a table's list needs only the slot of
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
use std::sync::atomic::AtomicU64;
use std::sync::atomic::Ordering::{Acquire, Relaxed};

use super::{
    Entry, KIND_SHIFT, Kept, Live, MIP, PLACED, PLACED_TABLE, Record, TEXTURE, View, answers, carried, carried_bytes,
    carried_entry, entry_made, kept_answering, live_ref, now, of_nothing, touch,
};
use crate::descriptor::host::{TextureSide, TextureUse};
use crate::descriptor::{CONSTANT, constant_of};
use crate::shadow::Shadow;

/// The flag of [`Entry::key`] beside [`TEXTURE`], in the generation's kind
/// bits (0 for every entry's): the view is plain.
pub(super) const PLAIN: u32 = 1 << 30;

/// C3CPU: the heap slot in the low half of an [`Entry::key`] (a view heap has under 2^20).
const SLOT: u32 = (1 << 20) - 1;
/// Over it: a list that names the view for a read (for unordered access) has nothing to do for it but to name its slot
/// ([`Kept::needs`]); the view is of a buffer object's bytes, whose mark ([`object_mark`]) is in the bits between.
const READS: u32 = 1 << 31;
const WRITES: u32 = 1 << 30;
const OBJECT: u32 = 1 << 29;
const MARK_AT: u32 = 20;
/// C4NATIVE: without [`OBJECT`] (in the bits of its mark): a list that names the view for a read has only the note of a
/// read to make that moves no barrier ([`texture_needs`]); looked at where the caller asks for it ([`word`]).
const OVER: u32 = 1 << MARK_AT;
/// How many marks buffer objects have ([`object_mark`]).
const MARKS: u32 = 1 << (29 - MARK_AT);

/// C3CPU: beside a per-frame view's place in its set, in the words its record carries (`super::carry`): a list has
/// nothing to do for the view but to name its slot, whatever the stage does with it. Above any place in a set and in none
/// of the marks of a record that carries something else.
pub(super) const SLOT_ALONE: u32 = 1 << 16;

/// The heap slot of an [`Entry::key`].
#[inline]
pub(super) fn slot_of(key: u64) -> u32 {
    key as u32 & SLOT
}

/// C3CPU: the mark of the buffer object that starts at `start`: what a list notes of the objects it reads, one bit of
/// [`MARKS`] each (`crate::host::HostList::reads_object`), so that its submission knows which of the few whose write lock
/// is open then it may read. Objects share marks; one sent up for nothing costs its bytes.
fn object_mark(start: usize) -> u32 {
    ((start as u64 >> 8).wrapping_mul(0x9E37_79B9_7F4A_7C15) >> 40) as u32 % MARKS
}

/// C3CPU: the marks of the buffer objects a list's tables read, a bit each. Set by the one thread that records it.
pub(crate) struct Marks([AtomicU64; MARKS as usize / 64]);

impl Default for Marks {
    fn default() -> Self {
        Marks([const { AtomicU64::new(0) }; MARKS as usize / 64])
    }
}

impl Marks {
    #[inline]
    pub(crate) fn set(&self, mark: u32) {
        let word = &self.0[mark as usize / 64 % (MARKS as usize / 64)];
        let had = word.load(Relaxed);
        let bit = 1 << (mark % 64);
        if had & bit == 0 {
            word.store(had | bit, Relaxed);
        }
    }

    /// Whether an object with the mark of the one that starts at `start` was read.
    pub(crate) fn may_have(&self, start: usize) -> bool {
        let mark = object_mark(start);
        self.0[mark as usize / 64].load(Relaxed) & 1 << (mark % 64) != 0
    }

    pub(crate) fn clear(&self) {
        self.0.iter().for_each(|word| word.store(0, Relaxed));
    }
}

/// C3CPU: [`Kept::needs`] of a buffer view (`unordered` or a shader's) whose copy is `copy`.
fn buffer_needs(unordered: bool, copy: &Shadow) -> u32 {
    if !copy.only_held() || copy.is_window() {
        return 0;
    }
    if unordered {
        return if copy.writes_need_nothing() { WRITES } else { 0 };
    }
    match copy.uploaded_object() {
        Some(object) => READS | OBJECT | object_mark(object.start) << MARK_AT,
        None => READS,
    }
}

/// C3CPU: [`Kept::needs`] of `view`, a texture view that a use finds to be `texture`.
///
/// C4NATIVE: of a view placed over a texture object, [`OVER`] where all `crate::draw`'s `readable` does for a read is to note it:
/// the texture is in no state of the layer's own (at rest), so the note moves no barrier; nothing of another texture's is
/// copied for it (alias), and no twin written. What else reads the note is the copy of an alias, made where the
/// source's last use is another than at the copy before (`crate::texture::alias`): a read not noted there can only leave
/// a write as the last use, and the copy is made.
fn texture_needs(view: &View, texture: Option<&TextureUse>) -> u32 {
    if let Some(TextureUse { placed: Some(View::Shader(..)), side: TextureSide { copy: Some(copy), twin: None, alias: None, .. } }) =
        texture
    {
        return if matches!(view, View::Placed(false, ..)) && copy.rest().is_none() { OVER } else { 0 };
    }
    let Some(TextureUse { placed: None, side: TextureSide { cast: false, copy, twin: None, alias: None } }) = texture else {
        return 0;
    };
    match (view, copy) {
        (View::Shader(..), Some(copy)) if copy.rest().is_none() => READS,
        (View::Placed(false, ..), None) => READS,
        _ => 0,
    }
}

impl Kept {
    /// C3CPU (cut `native`): what a list has to do for the view beside naming its slot, as bits over the slot in
    /// [`Entry::key`]: with [`READS`] nothing where a stage reads it, with [`WRITES`] nothing where one has unordered
    /// access, with [`OBJECT`] and its mark to note that mark.
    ///
    /// Wider than [`Kept::plain`], since of what the other way leaves with a list only this is read while the host's
    /// compute queue has not run (`crate::draw`'s `native::on`):
    /// - of a buffer whose card buffer is the layer's: the hold of its copy keeps it alive, which this view does as long as
    ///   any list is live that may name its slot ([`super::retire`]). A buffer object's bytes go up at the submission of a
    ///   list that reads it under an open write lock: the list notes the object's mark, and its submission asks the
    ///   objects whose lock is open then (`crate::bufobj::open_now`).
    /// - of a texture with no work of the layer's own (cast, alias, twin, at rest, placed over an object), whatever the card
    ///   may do with it: the note of a read moves no barrier, and orders nothing but the two queues.
    pub(super) fn needs(&self) -> u32 {
        if of_nothing(&self.view) {
            return READS | WRITES;
        }
        let unordered = matches!(self.view, View::Unordered(..) | View::Placed(true, ..));
        if !unordered && !matches!(self.view, View::Shader(..) | View::Placed(false, ..)) {
            return 0;
        }
        debug_assert!(self.staged.index <= SLOT, "a view heap's slot past the bits it has in a key");
        match &self.resolved {
            Some((copy, ..)) => buffer_needs(unordered, copy),
            None => texture_needs(&self.view, self.texture.as_ref()),
        }
    }

    /// Whether a list that names the view for a read has nothing to do for
    /// it but, of the fed heap's bytes, to hold the heap's one copy.
    pub(super) fn plain(&self) -> bool {
        plain_view(&self.view, self.resolved.as_ref().map(|(copy, ..)| copy.fed()), self.texture.as_ref())
    }

    /// C3CPU: of a shader's view of a buffer with a card buffer of the layer's for its address alone (a buffer
    /// object's, memory the card owns): the copy, all that a list has to do for it being to hold it
    /// ([`Shadow::owned_use`]). Not a window's, whose every use is noted.
    fn held(&self) -> Option<(&Arc<Shadow>, u64, u64)> {
        // (As `super::Taken::answer`.)
        let ((copy, at, len), _) = self.resolved.as_ref().zip(self.range)?;
        let read = matches!(self.view, View::Shader(..) | View::Placed(false, ..));
        (read && copy.only_held() && !copy.fed() && !copy.is_window()).then_some((copy, *at, *len))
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
    /// A buffer view's slot that is not plain: what the list has to do for it, [`Buffer::held`] may say.
    Buffer(Buffer<'a>),
}

/// C3CPU: a kept buffer view that is not plain, found by the load of its entry's key.
pub(crate) struct Buffer<'a> {
    pub(crate) index: u32,
    e: &'a Entry,
    key: u64,
    generation: u32,
    words: Option<u64>,
}

impl<'a> Buffer<'a> {
    /// The copy a list that reads the view has only to hold ([`Kept::held`]); none: there is more to do.
    pub(crate) fn held(&self) -> Option<(&'a Arc<Shadow>, u64, u64)> {
        let kept: &'a Kept = live_ref(kept_answering(self.e, self.key, self.generation, self.words)?);
        kept.held()
    }
}

/// What record `r` names plainly for a list that is `live`; `None`: the ways
/// for any view say. `slots`: a staged view's slot may be named (the staging
/// region is in the view heap, and the entry's stage only reads it).
///
/// A slot is found as [`super::quick`] finds one, by the load of its entry's
/// key: the list was live before that look, so the view stays at the slot
/// until the list ends (the module notes, "The order of lists"). Its use is
/// noted as [`super::take`] notes one, at every look.
///
/// C3CPU: with `buffers` also [`Plain::Buffer`].
pub(crate) fn plain<'a>(r: &Record, (slots, buffers): (bool, bool), live: &Live) -> Option<Plain<'a>> {
    debug_assert!(live.serial() != 0, "a plain view named for a list not live");
    let words = u64::from(r.generation) << 32 | u64::from(r.i);
    match r.generation >> KIND_SHIFT {
        0 if slots => slot(entry_made(r.i)?, r.generation, None, buffers),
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
            slot(PLACED_TABLE.made(i)?, generation, Some(words), buffers)
        }
        _ => None,
    }
}

/// The slot entry `e` answers with for records of `generation`, if its view
/// is plain (`words`: as for [`kept_answering`]).
fn slot<'a>(e: &'a Entry, generation: u32, words: Option<u64>, buffers: bool) -> Option<Plain<'a>> {
    let key = e.key.load(Acquire);
    let flags = (key >> 32) as u32;
    if !answers(key, generation) {
        return None;
    }
    if flags & PLAIN == 0 {
        if !buffers || flags & TEXTURE != 0 {
            return None;
        }
        touch(&e.used, now());
        return Some(Plain::Buffer(Buffer { index: slot_of(key), e, key, generation, words }));
    }
    let copy = if flags & TEXTURE != 0 {
        None
    } else {
        let kept: &'a Kept = live_ref(kept_answering(e, key, generation, words)?);
        kept.resolved.as_ref().map(|(copy, at, len)| (copy, *at, *len))
    };
    touch(&e.used, now());
    Some(Plain::Slot { index: slot_of(key), copy })
}

/// C3CPU: what a record alone says of an entry that a list has nothing to do for but to name it ([`word`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Word {
    /// A view's heap slot.
    Slot(u32),
    /// The heap slot of a view of a buffer object's bytes, and the object's mark, which the list notes.
    Object(u32, u32),
    /// Bytes of the fed heap, by their place ([`Plain::Bytes`]).
    Bytes { at: u64, len: u32 },
    /// Constants, by their place where the fed heap has them ([`Plain::Constants`]).
    Constants { at: u64, size: u32 },
    /// The null view of constants (no address, or no bytes), which reads zeros.
    NoConstants,
}

/// C3CPU (cut `native`): the word of record `r` for a stage that reads the view, or with `write` has unordered access
/// to it; `None`: the list has work of its own for it, or the view is not made yet. `staged`: a staged view's slot may be
/// named (the staging region is in the bound view heap). `used`: the frame a use is noted at ([`noted`]). `over`: also the
/// slot of a view placed over a texture object whose read has only a note that moves nothing ([`OVER`]).
///
/// One load of an entry's key, or of a slot's owner: the caller's list is live before this look, as for [`plain`].
#[inline]
pub(crate) fn word(r: &Record, write: bool, staged: bool, used: u64, over: bool) -> Option<Word> {
    let kept = |e: &Entry, generation: u32| {
        let key = e.key.load(Acquire);
        let low = key as u32;
        let named = if write { low & WRITES != 0 } else { low & READS != 0 || over && low & (OVER | OBJECT) == OVER };
        if !answers(key, generation) || !named {
            return None;
        }
        touch(&e.used, used);
        let slot = low & SLOT;
        Some(if low & OBJECT != 0 { Word::Object(slot, low >> MARK_AT & (MARKS - 1)) } else { Word::Slot(slot) })
    };
    match r.generation >> KIND_SHIFT {
        0 if staged => kept(entry_made(r.i)?, r.generation),
        CONSTANT => match constant_of(r.i, r.generation) {
            View::Constant(at, size) if at != 0 && size != 0 => Some(Word::Constants { at, size }),
            View::Constant(..) => Some(Word::NoConstants),
            _ => None,
        },
        PLACED | MIP => {
            if let Some((at, len)) = carried_bytes(r) {
                return Some(Word::Bytes { at, len });
            }
            if !staged {
                return None;
            }
            if let Some((i, generation)) = carried_entry(r) {
                return kept(PLACED_TABLE.made(i)?, generation);
            }
            carried(r).filter(|c| c.position & SLOT_ALONE != 0).map(|c| Word::Slot(c.index))
        }
        _ => None,
    }
}

/// The frame a use is noted at now, for [`word`].
pub(crate) fn noted() -> u64 {
    now()
}

/// C3CPU: why [`plain`] names nothing for a record a build then finds the other way, by the first reason that
/// holds in the order [`plain`] and [`plain_view`] ask: what is left to make cheap (`docs/topics/core3-cpu.md`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub(crate) enum Other {
    /// The slot holds no record of a view.
    NoRecord,
    /// An unordered entry, or a staging region in another heap than the bound one.
    Unordered,
    /// Constants outside the fed heap.
    Constants,
    /// A placed view or a mip handle whose record carries nothing.
    PerFrame,
    /// Its entry does not answer: not made yet, or ended.
    NotMade,
    /// A buffer's copy that a list holds (a buffer object's), or one refreshed at each submission.
    HeldCopy,
    Refreshed,
    /// A texture view placed over a texture object, of a cast format, with a depth twin, of another texture's texels.
    OverObject,
    Cast,
    Twin,
    Alias,
    /// A texture of the layer's own at rest; one the card may draw to, use as depth, write unordered.
    AtRest,
    Target,
    Depth,
    Written,
    /// None of these.
    Rest,
    /// C4NATIVE: the null view of constants.
    NoConstants,
    /// A placed view of bytes of the fed heap that do not begin on 16 bytes.
    BytesOff,
    /// A placed view whose record carries the slot of a per-frame view that is not its set's any more; or one that is, but
    /// that a list has work for.
    SetEnded,
    NotAlone,
}

impl Other {
    pub(crate) const NAMES: [&str; 20] = [
        "no_record", "unordered", "constants", "per_frame", "not_made", "held_copy", "refreshed", "over_object", "cast", "twin",
        "alias", "at_rest", "target", "depth", "written", "rest", "null_constants", "bytes_off", "set_ended", "not_alone",
    ];
}

/// Why `r` (none: the slot holds no record) is found the other way ([`Other`]); `slots` as for [`plain`].
pub(crate) fn other(r: Option<&Record>, slots: bool) -> Other {
    let Some(r) = r else { return Other::NoRecord };
    let words = u64::from(r.generation) << 32 | u64::from(r.i);
    let (e, generation, words) = match r.generation >> KIND_SHIFT {
        CONSTANT => {
            return match constant_of(r.i, r.generation) {
                View::Constant(at, size) if at == 0 || size == 0 => Other::NoConstants,
                _ => Other::Constants,
            };
        }
        _ if !slots => return Other::Unordered,
        0 => (entry_made(r.i), r.generation, None),
        _ => match carried_entry(r) {
            Some((i, generation)) => (PLACED_TABLE.made(i), generation, Some(words)),
            None if carried_bytes(r).is_some() => return Other::BytesOff,
            None if carried(r).is_some() => return Other::NotAlone,
            None if r.carried[4] != 0 => return Other::SetEnded,
            None => return Other::PerFrame,
        },
    };
    let Some(kept) = e.and_then(|e| kept_answering(e, e.key.load(Acquire), generation, words)) else {
        return Other::NotMade;
    };
    let kept = live_ref(kept);
    if let Some((copy, ..)) = &kept.resolved {
        return if copy.fed() {
            Other::Rest
        } else if copy.only_held() {
            Other::HeldCopy
        } else {
            Other::Refreshed
        };
    }
    let Some(TextureUse { placed, side: TextureSide { cast, copy, twin, alias } }) = &kept.texture else {
        return Other::Rest;
    };
    let flags = copy.as_ref().map_or(0, |copy| copy.flags());
    match () {
        _ if placed.is_some() => Other::OverObject,
        _ if *cast => Other::Cast,
        _ if twin.is_some() => Other::Twin,
        _ if alias.is_some() => Other::Alias,
        _ if copy.as_ref().is_some_and(|copy| copy.rest().is_some()) => Other::AtRest,
        _ if flags & 1 != 0 => Other::Target,
        _ if flags & 2 != 0 => Other::Depth,
        _ if flags & 4 != 0 => Other::Written,
        _ => Other::Rest,
    }
}

#[cfg(test)]
mod tests {
    use super::super::{Carried, TABLE, bytes_words, entry_words, quick};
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
                let found = plain(&record(9), (true, false), &live);
                let slot = match &found {
                    Some(Plain::Slot { index, copy: None }) => Some(*index),
                    None => None,
                    Some(Plain::Buffer(_)) => panic!("not asked for"),
                    Some(_) => panic!("neither bytes nor constants, and no copy"),
                };
                // (A buffer's with no view in its entry's place goes the other way.)
                assert_eq!(slot, named.then_some(index), "flags {flags:#x}");
                // C3CPU: a buffer's that is not plain, where those are asked for; with no view there nothing to hold.
                match plain(&record(9), (true, true), &live) {
                    Some(Plain::Buffer(b)) => assert!(flags == 0 && b.index == index && b.held().is_none()),
                    other => assert!(flags != 0 && other.is_some() == named),
                }
                assert_eq!(quick(&record(9)).map(|q| q.index), Some(index), "the other way finds each");
                assert!(plain(&record(9), (false, false), &live).is_none(), "no slot where none may be named");
                assert!(plain(&record(8), (true, false), &live).is_none(), "nor for another generation");
            }
        }
        e.key.store(0, std::sync::atomic::Ordering::Release);
        assert!(plain(&record(9), (true, false), &live).is_none(), "nor of an entry that ended");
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
                assert!(plain(&r, (true, false), &live).is_none(), "a record that carries nothing");
                r.carried = bytes_words(&r, at, len);
                let Some(Plain::Bytes { at: a, len: l }) = plain(&r, (false, false), &live) else { panic!("bytes") };
                assert_eq!((a, l), (at, len));
                assert_eq!(carried_bytes(&r), Some((at, len)));
                r.carried[0] ^= 1;
                assert!(plain(&r, (true, false), &live).is_none(), "words that are not the record's");
                // (An entry never given out.)
                r.carried = entry_words(&r, u32::MAX, 3);
                assert!(plain(&r, (true, false), &live).is_none());
            }
        }
        for (at, size) in [(0x1_0000u64, 256u32), (0x7F_1234_5670, 16), (0x4000, 80 << 10)] {
            let [i, generation] = words_for(View::Constant(at, size));
            let r = Record { i, generation, carried: [0; 5] };
            let Some(Plain::Constants { at: a, size: s }) = plain(&r, (false, false), &live) else { panic!("constants") };
            assert_eq!((a, s), (at, size));
        }
        for null in [View::Constant(0, 256), View::Constant(0x1000, 0)] {
            let [i, generation] = words_for(null);
            assert!(plain(&Record { i, generation, carried: [0; 5] }, (true, false), &live).is_none(), "the null view of constants");
        }
    }

    #[test]
    fn c3cpu_what_goes_the_other_way_is_told_by_its_first_reason() {
        let [i, generation] = words_for(View::Constant(0x1_0000, 256));
        assert_eq!(other(None, true), Other::NoRecord);
        assert_eq!(other(Some(&Record { i, generation, carried: [0; 5] }), true), Other::Constants);
        let r = Record { i: u32::MAX, generation: 5, carried: [0; 5] };
        assert_eq!((other(Some(&r), false), other(Some(&r), true)), (Other::Unordered, Other::NotMade));
        let r = Record { i: 1, generation: PLACED << KIND_SHIFT | 5, carried: [0; 5] };
        assert_eq!(other(Some(&r), true), Other::PerFrame);
        let bytes = Record { carried: bytes_words(&r, 0x12_3456_7804, 64), ..r };
        assert_eq!(other(Some(&bytes), true), Other::BytesOff);
        let slot = Record { carried: super::super::carried_words(&r, &Carried { index: 0, slot: 3, serial: u64::MAX, position: 1 }), ..r };
        assert_eq!(other(Some(&slot), true), Other::SetEnded, "no set has this number");
        let [i, generation] = words_for(View::Constant(0, 256));
        assert_eq!(other(Some(&Record { i, generation, carried: [0; 5] }), true), Other::NoConstants);
        assert_eq!(Other::NAMES[Other::NotAlone as usize], "not_alone");
        assert_eq!(Other::NAMES[Other::NoConstants as usize], "null_constants");
        assert_eq!(Other::NAMES[Other::Rest as usize], "rest");
        assert_eq!(Other::NAMES[Other::AtRest as usize], "at_rest");
    }

    #[test]
    fn c3cpu_native_a_word_is_a_slot_only_where_the_use_needs_no_more() {
        use std::sync::atomic::Ordering::Release;
        // (An entry of the last page: no view of the other tests' lies there.)
        let i = (super::super::PAGE * super::super::PAGES - 2) as u32;
        let e = TABLE.entry(i).expect("a page");
        let record = |generation: u32| Record { i, generation, carried: [0; 5] };
        let mark = 0x155;
        for index in [0u32, 7, SLOT] {
            for (needs, reads, writes) in [
                (0, None, None),
                (READS, Some(Word::Slot(index)), None),
                (WRITES, None, Some(Word::Slot(index))),
                (READS | WRITES, Some(Word::Slot(index)), Some(Word::Slot(index))),
                (READS | OBJECT | mark << MARK_AT, Some(Word::Object(index, mark)), None),
                (READS | OBJECT | (MARKS - 1) << MARK_AT, Some(Word::Object(index, MARKS - 1)), None),
            ] {
                for flags in [0, TEXTURE, PLAIN, TEXTURE | PLAIN] {
                    e.key.store(u64::from(9 | flags) << 32 | u64::from(index | needs), Release);
                    e.used.store(0, Release);
                    assert_eq!(word(&record(9), false, true, 41, false), reads, "{needs:#x} {flags:#x}");
                    assert_eq!(e.used.load(Relaxed) == 41, reads.is_some(), "a use is noted, and nothing else");
                    assert_eq!(word(&record(9), true, true, 42, true), writes, "{needs:#x} {flags:#x}");
                    assert_eq!(word(&record(9), false, true, 42, true), reads, "a mark of an object is no `OVER`: {needs:#x}");
                    assert_eq!(word(&record(9), false, false, 43, true), None, "no slot where none may be named");
                    assert_eq!(word(&record(8), false, true, 43, true), None, "nor for another generation");
                    assert_eq!(quick(&record(9)).map(|q| q.index), Some(index), "the slot is what it was to all others");
                    assert_eq!(slot_of(e.key.load(Relaxed)), index);
                }
            }
        }
        // C4NATIVE: a view over a texture object, for a read and where it is asked for alone.
        e.key.store(u64::from(9 | TEXTURE) << 32 | u64::from(77 | OVER), Release);
        assert_eq!(word(&record(9), false, true, 44, true), Some(Word::Slot(77)));
        assert_eq!(word(&record(9), false, true, 44, false), None);
        assert_eq!(word(&record(9), true, true, 44, true), None, "no write");
        assert_eq!(quick(&record(9)).map(|q| q.index), Some(77));
        e.key.store(0, Release);
        assert_eq!(word(&record(9), false, true, 44, true), None, "nor of an entry that ended");
        e.used.store(0, Release);
    }

    #[test]
    fn c3cpu_native_bytes_and_constants_come_from_the_record_alone() {
        let r = Record { i: 5, generation: PLACED << KIND_SHIFT | 0x155, carried: [0; 5] };
        assert_eq!(word(&r, false, true, 1, true), None, "a record that carries nothing");
        let r = Record { i: 5, generation: r.generation, carried: bytes_words(&r, 0x12_3456_7800, 64) };
        assert_eq!(word(&r, false, false, 1, false), Some(Word::Bytes { at: 0x12_3456_7800, len: 64 }));
        let [i, generation] = words_for(View::Constant(0x1_0000, 256));
        let r = Record { i, generation, carried: [0; 5] };
        assert_eq!(word(&r, false, false, 1, false), Some(Word::Constants { at: 0x1_0000, size: 256 }));
        for null in [View::Constant(0, 256), View::Constant(0x1000, 0)] {
            let [i, generation] = words_for(null);
            assert_eq!(word(&Record { i, generation, carried: [0; 5] }, false, true, 1, false), Some(Word::NoConstants));
        }
    }

    #[test]
    fn c3cpu_native_a_texture_the_layer_has_work_for_is_left_to_the_list() {
        let texture = |placed, cast, alias| TextureUse { placed, side: TextureSide { cast, copy: None, twin: None, alias } };
        let resource = [0u32; 14];
        let placed = View::Placed(false, resource, [0; 16]);
        let shader = View::Shader(0x1000, None);
        assert_eq!(texture_needs(&placed, Some(&texture(None, false, None))), READS, "one of the registry's");
        for side in [texture(Some(shader.clone()), false, None), texture(None, true, None), texture(None, false, Some(1))] {
            assert_eq!(texture_needs(&placed, Some(&side)), 0, "over an object with no host copy, a cast, an alias");
        }
        assert_eq!(OVER & (READS | WRITES | OBJECT | SLOT), 0, "a bit of its own");
        assert_eq!(texture_needs(&shader, Some(&texture(None, false, None))), 0, "one with no host copy yet");
        assert_eq!(texture_needs(&placed, None), 0, "nothing kept of it");
        for view in [View::Unordered(0x1000, 0, None), View::Placed(true, resource, [0; 16])] {
            assert_eq!(texture_needs(&view, Some(&texture(None, false, None))), 0, "unordered access orders passes: {view:?}");
        }
    }

    #[test]
    fn c3cpu_native_a_list_knows_the_objects_it_read_by_their_marks() {
        let marks = Marks::default();
        let read: Vec<usize> = (0..12).map(|n| 0x14_9600_0000 + n * 0x1_0000).collect();
        assert!(read.iter().all(|&start| object_mark(start) < MARKS && !marks.may_have(start)));
        read.iter().for_each(|&start| marks.set(object_mark(start)));
        assert!(read.iter().all(|&start| marks.may_have(start)), "every one read is found");
        // Objects side by side share few marks: under a tenth of those not read are taken for read.
        let others = (0..4_096).map(|n| 0x15_0000_0000usize + n * 0x4000).filter(|&start| marks.may_have(start)).count();
        assert!(others < 410, "{others} of 4096");
        marks.clear();
        assert!(read.iter().all(|&start| !marks.may_have(start)));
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
