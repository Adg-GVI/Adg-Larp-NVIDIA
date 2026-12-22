//! CGBJ C3BV: which title slots may show a texture of the registry, asked
//! without its lock (cut `slots`, `crate::sixty::CUT_SLOTS`). After vodka's
//! `texevents::shown` (github.com/skuza-oss/vodka, GPL-3.0-or-later).
//! docs/topics/bv-ports.md.
//!
//! Every making of a slot from a record that is not the registry's (a buffer
//! view, a structure's, another texture's) tells the registry that the slot
//! shows nothing of it ([`super::not_shown`], [`super::unshown`]): its lock
//! taken for a slot that, as a rule, never showed such a texture. A
//! [`Filter`] counts, by a number made of the slot's place, the entries of
//! the two maps whose entries name a slot: what slots show (`by_handle`) and
//! what released textures they still show (`lingering`). A count of 0 says
//! that neither map has the slot, so there is nothing to forget. Slots that
//! share a number only cost the lock as before.
//!
//! **A 0 is never wrong.** The maps are only reached through [`Counted`]: an
//! entry's count goes up before it is put in and down after it is taken out,
//! and an entry that moves from one map to the other is counted twice
//! meanwhile ([`hand_over`]). So at every point in the order of a count's
//! changes it is at least the entries with its number then. A making notes a
//! slot (`super::hold`) and takes it back under the lock over the made keys,
//! as every other making of the slot is under it: the ask here comes after
//! the note, reads the count at the note's rise or later, and a 0 there means
//! that the entry has gone since. A making that is still to come rises after
//! the ask and is judged after it, as if the lock had been taken here first.
//! A making also counts its slot before it asks for the registry's lock
//! ([`claim`]), so an ask never passes one that waits for that lock.
//!
//! `super::slot_freed` takes the lock as before: it also takes the slot's own
//! record out (`written`), which is not counted, as the forgetting here does
//! not touch it. The counts are kept whatever the cut says, so it may change
//! at any time: it only decides whether they are asked.
//!
//! The maps themselves are hash maps now, where they were ordered ones:
//! nothing walks them.

use std::cell::Cell;
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};

use crate::host::FastMap;
use crate::sixty::{CUT_SLOTS, cut, cut_asked};
use crate::threadset::Held;

/// The numbers slots are counted by, half a megabyte of them. Slots next to
/// each other have numbers next to each other: a table's are asked together.
const NUMBERS: usize = 1 << 17;
/// Slots a map has room for from the start.
const ROOM: usize = 1 << 14;

/// How many entries (and makings under way) each number has.
struct Filter([AtomicU32; NUMBERS]);

/// The registry's.
static SHOWN: Filter = Filter::new();

impl Filter {
    const fn new() -> Filter {
        Filter([const { AtomicU32::new(0) }; NUMBERS])
    }

    fn of(&self, handle: u64) -> &AtomicU32 {
        // (A slot's record is 32 bytes.)
        &self.0[(handle >> 5) as usize % NUMBERS]
    }

    fn raise(&self, handle: u64) {
        self.of(handle).fetch_add(1, Ordering::AcqRel);
    }

    fn lower(&self, handle: u64) {
        self.of(handle).fetch_sub(1, Ordering::AcqRel);
    }

    /// Whether an entry may name the slot at `handle`: no means that none
    /// does.
    fn may_have(&self, handle: u64) -> bool {
        self.of(handle).load(Ordering::Acquire) != 0
    }
}

/// A slot counted until this goes.
pub(super) struct Claim {
    filter: &'static Filter,
    handle: u64,
}

impl Claim {
    fn of(filter: &'static Filter, handle: u64) -> Claim {
        filter.raise(handle);
        Claim { filter, handle }
    }
}

impl Drop for Claim {
    fn drop(&mut self) {
        self.filter.lower(self.handle);
    }
}

/// The slot at `handle` is about to be judged, and may be noted as showing a
/// texture.
pub(super) fn claim(handle: u64) -> Claim {
    Claim::of(&SHOWN, handle)
}

/// A map by title slot whose entries a [`Filter`] counts.
pub(super) struct Counted<V> {
    map: FastMap<u64, V>,
    filter: &'static Filter,
}

impl<V> Default for Counted<V> {
    fn default() -> Self {
        Counted::of(&SHOWN)
    }
}

impl<V> Counted<V> {
    fn of(filter: &'static Filter) -> Self {
        Counted { map: FastMap::with_capacity_and_hasher(ROOM, Default::default()), filter }
    }

    pub(super) fn get(&self, handle: &u64) -> Option<&V> {
        self.map.get(handle)
    }

    pub(super) fn contains_key(&self, handle: &u64) -> bool {
        self.map.contains_key(handle)
    }

    pub(super) fn len(&self) -> usize {
        self.map.len()
    }

    pub(super) fn insert(&mut self, handle: u64, value: V) {
        self.filter.raise(handle);
        if self.map.insert(handle, value).is_some() {
            // One entry in place of another.
            self.filter.lower(handle);
        }
    }

    pub(super) fn remove(&mut self, handle: &u64) -> Option<V> {
        let gone = self.map.remove(handle)?;
        self.filter.lower(*handle);
        Some(gone)
    }
}

/// The entry of the slot at `handle`, if `from` has one, moves to `to` as
/// `with` makes it, counted all the while.
pub(super) fn hand_over<A, B>(from: &mut Counted<A>, to: &mut Counted<B>, handle: u64, with: impl FnOnce(A) -> B) {
    let Some(value) = from.map.remove(&handle) else { return };
    to.insert(handle, with(value));
    from.filter.lower(handle);
}

/// What a thread has asked since it last added to [`ASKED`]: asks, and those
/// that took no lock. (Every recording thread asks, thousands of times a
/// frame: a count they all wrote each time would pass between them.)
const STEP: u32 = 256;
thread_local! {
    static MINE: Cell<(u32, u32)> = const { Cell::new((0, 0)) };
}
static ASKED: AtomicU64 = AtomicU64::new(0);
static SKIPPED: AtomicU64 = AtomicU64::new(0);

/// Whether no entry names the slot at `handle`, as the counts say: the
/// registry need not be asked to forget it. Never with the cut off.
pub(super) fn never_shown(handle: u64) -> bool {
    let skip = cut(CUT_SLOTS) && !SHOWN.may_have(handle);
    MINE.with(|mine| {
        let (asked, skipped) = mine.get();
        let now = (asked + 1, skipped + u32::from(skip));
        if now.0 == STEP {
            ASKED.fetch_add(u64::from(now.0), Ordering::Relaxed);
            SKIPPED.fetch_add(u64::from(now.1), Ordering::Relaxed);
            mine.set((0, 0));
        } else {
            mine.set(now);
        }
    });
    skip
}

/// The registry is made: the line is written every 5 s where the run asks
/// for the cut.
pub(super) fn registry_made() {
    if cut_asked(CUT_SLOTS) {
        crate::threadset::each_step(line);
    }
}

fn line() {
    static HELD: Held = Held::new();
    static FRAMES: AtomicU64 = AtomicU64::new(0);
    let on = HELD.over(CUT_SLOTS);
    let now = crate::queue::presented();
    let frames = now.saturating_sub(FRAMES.swap(now, Ordering::Relaxed));
    let asked = ASKED.swap(0, Ordering::Relaxed);
    let skipped = SKIPPED.swap(0, Ordering::Relaxed);
    // Under the registry's lock no entry comes or goes: the counts are the
    // entries, and the makings that wait for the lock on top.
    let (shown, lingering, counted, numbers) = super::with_registry(|r| {
        let counts = || SHOWN.0.iter().map(|n| u64::from(n.load(Ordering::Acquire)));
        let (counted, numbers) = (counts().sum::<u64>(), counts().filter(|&n| n != 0).count());
        (r.by_handle.len() as u64, r.lingering.len() as u64, counted, numbers)
    });
    let entries = shown + lingering;
    // (With the cut off none is skipped but what the threads had still to add.)
    let ok = (entries..=entries + 256).contains(&counted)
        && skipped <= asked
        && (on != "0" || skipped <= asked / 8 + 8192);
    tracing::info!(
        target: "larp_gpu::dropit",
        "c3bv slots: cut={on} frames={frames} asked={asked} no_lock={skipped} locked={} slots_shown={shown} \
         lingering={lingering} counted={counted} numbers={numbers}/{NUMBERS} check={}",
        asked.saturating_sub(skipped),
        if ok { "ok" } else { "off" },
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;
    use std::sync::Mutex;

    /// The same numbers over and over.
    fn random(state: &mut u64) -> u64 {
        *state = state.wrapping_mul(0x5851_f42d_4c95_7f2d).wrapping_add(0x1405_7b7e_f767_814f);
        *state >> 33
    }

    /// Slots of two heaps, some of which share a number.
    fn slot(n: u64) -> u64 {
        0x2_0000_0000 + (n % 96) * 32 + (n / 96 % 3) * 32 * NUMBERS as u64
    }

    #[test]
    fn slots_that_share_a_number_are_told_apart_by_the_maps() {
        static FILTER: Filter = Filter::new();
        let mut map = Counted::of(&FILTER);
        let (a, b) = (slot(0), slot(96));
        assert!(a != b && std::ptr::eq(FILTER.of(a), FILTER.of(b)));
        map.insert(a, 1);
        assert!(FILTER.may_have(b), "asked with the lock, as before");
        assert!(!map.contains_key(&b));
        assert_eq!(map.remove(&b), None);
        assert!(FILTER.may_have(a), "a slot not there takes nothing off");
        assert_eq!(map.remove(&a), Some(1));
        assert!(!FILTER.may_have(a) && !FILTER.may_have(b));
    }

    /// The two maps against the ordered maps they were, through notes,
    /// forgettings, releases and lingers' ends, each forgetting skipped where
    /// the counts say so.
    #[test]
    fn the_registry_forgets_what_it_forgot_with_the_lock() {
        static FILTER: Filter = Filter::new();
        let (mut shown, mut lingering) = (Counted::of(&FILTER), Counted::of(&FILTER));
        let (mut was_shown, mut was_lingering) = (BTreeMap::new(), BTreeMap::new());
        let (mut state, mut skips) = (7u64, 0);
        for i in 0..200_000u64 {
            let handle = slot(random(&mut state));
            match random(&mut state) % 8 {
                // A making that notes the slot (`Registry::show`).
                0 | 1 => {
                    let _claim = Claim::of(&FILTER, handle);
                    lingering.remove(&handle);
                    shown.remove(&handle);
                    shown.insert(handle, i);
                    was_lingering.remove(&handle);
                    was_shown.insert(handle, i);
                }
                // A release of the texture it shows.
                2 => {
                    hand_over(&mut shown, &mut lingering, handle, |v| (v, !v));
                    if let Some(v) = was_shown.remove(&handle) {
                        was_lingering.insert(handle, (v, !v));
                    }
                }
                // The linger's end.
                3 => assert_eq!(lingering.remove(&handle), was_lingering.remove(&handle)),
                // The slot is made of something else (`Registry::forget_slot`).
                _ => {
                    let held = was_shown.contains_key(&handle) || was_lingering.contains_key(&handle);
                    if FILTER.may_have(handle) {
                        lingering.remove(&handle);
                        shown.remove(&handle);
                    } else {
                        assert!(!held, "step {i}: an entry was not counted");
                        skips += 1;
                    }
                    was_lingering.remove(&handle);
                    was_shown.remove(&handle);
                }
            }
            assert_eq!(shown.get(&handle), was_shown.get(&handle));
            assert_eq!(lingering.get(&handle), was_lingering.get(&handle));
            if i % 1000 == 0 {
                let counted: u64 = FILTER.0.iter().map(|n| u64::from(n.load(Ordering::Relaxed))).sum();
                assert_eq!(counted, (was_shown.len() + was_lingering.len()) as u64);
                assert_eq!((shown.len(), lingering.len()), (was_shown.len(), was_lingering.len()));
            }
        }
        assert!(skips > 1000, "{skips}");
    }

    /// Releases move entries from map to map while another thread asks: the
    /// slot is there all the time, and is never said not to be.
    #[test]
    fn an_entry_that_moves_is_counted_all_the_while() {
        static FILTER: Filter = Filter::new();
        let handle = slot(5);
        let maps = Mutex::new((Counted::of(&FILTER), Counted::of(&FILTER)));
        maps.lock().unwrap().0.insert(handle, 1u32);
        let done = std::sync::atomic::AtomicBool::new(false);
        std::thread::scope(|s| {
            for _ in 0..2 {
                s.spawn(|| {
                    while !done.load(Ordering::Relaxed) {
                        assert!(FILTER.may_have(handle));
                    }
                });
            }
            for _ in 0..50_000 {
                let mut maps = maps.lock().unwrap();
                let (a, b) = &mut *maps;
                hand_over(a, b, handle, |v| v);
                hand_over(b, a, handle, |v| v);
            }
            done.store(true, Ordering::Relaxed);
        });
    }

    /// Makings on several threads, each of slots of its own that share
    /// numbers with the others' (two makings of one slot are kept apart by
    /// the lock over the made keys): what a thread noted it finds counted
    /// until it takes it back.
    #[test]
    fn a_slot_noted_is_never_taken_for_one_that_was_not() {
        static FILTER: Filter = Filter::new();
        let maps = Mutex::new((Counted::of(&FILTER), Counted::of(&FILTER)));
        std::thread::scope(|s| {
            for t in 0..4u64 {
                let maps = &maps;
                s.spawn(move || {
                    let mut state = t + 1;
                    let mut noted = BTreeMap::new();
                    for i in 0..20_000u64 {
                        // The same 32 numbers for each thread.
                        let handle = 0x2_0000_0000 + (random(&mut state) % 32) * 32 + t * 32 * NUMBERS as u64;
                        match random(&mut state) % 4 {
                            0 => {
                                let _claim = Claim::of(&FILTER, handle);
                                maps.lock().unwrap().0.insert(handle, i);
                                noted.insert(handle, i);
                            }
                            1 => {
                                let mut maps = maps.lock().unwrap();
                                let (shown, lingering) = &mut *maps;
                                hand_over(shown, lingering, handle, |v| v);
                            }
                            _ => {
                                if FILTER.may_have(handle) {
                                    let mut maps = maps.lock().unwrap();
                                    maps.0.remove(&handle);
                                    maps.1.remove(&handle);
                                } else {
                                    assert!(!noted.contains_key(&handle), "a noted slot was said never shown");
                                }
                                noted.remove(&handle);
                            }
                        }
                    }
                });
            }
        });
        let maps = maps.lock().unwrap();
        let counted: u64 = FILTER.0.iter().map(|n| u64::from(n.load(Ordering::Relaxed))).sum();
        assert_eq!(counted, (maps.0.len() + maps.1.len()) as u64);
    }
}
