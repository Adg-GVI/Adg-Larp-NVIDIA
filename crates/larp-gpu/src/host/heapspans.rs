//! C3DROPIT (docs/topics/dropit-ports.md, the heap pass): what a list takes from the heap
//! pass over buffer views picked by index: its asks under one lock with the copies only held as one
//! shared set (`CUT_QUICK`, `crate::draw`'s `heapquick`), and the whole of a pass made ahead
//! (`CUT_PASS_AHEAD`, `crate::passahead`). A child module of `host` for its private parts.
//!
//! The shared set after DropItLikeItsHot (github.com/RicerBoy/DropItLikeItsHot, GPL-3.0-or-later;
//! its `host/heapspans.rs`, `LARP_HEAP_HELD_SNAP`), there from LarpCeption
//! (github.com/larpalpatin/LarpCeption, GPL-3.0; f4064c7).

use std::sync::Arc;

use super::{Deferred, FastSet, HostList, Step, Touch};
use crate::askwhy::{Ask, Who};
use crate::bufobj::Object;
use crate::shadow::Shadow;

pub(crate) mod letgo;

/// Host copies held together by every list that holds the layer: the copies whose card buffer is
/// the layer's (`Shadow::only_held`) that a heap's picked views read.
pub(crate) struct Layer {
    /// Kept alive, not read.
    _copies: Vec<Arc<Shadow>>,
    keys: FastSet<usize>,
    /// The buffer objects among them (`crate::bufobj`), for the open-lock note.
    objects: Vec<Arc<Object>>,
}

impl Layer {
    pub(crate) fn of(copies: Vec<Arc<Shadow>>) -> Layer {
        Layer {
            keys: copies.iter().map(|s| Arc::as_ptr(s) as usize).collect(),
            objects: copies.iter().filter_map(|s| s.uploaded_object().cloned()).collect(),
            _copies: copies,
        }
    }
}

#[cfg(feature = "monitors")] // C3HUNT
impl Layer {
    pub(super) fn pool_holds(&self, finder: &mut crate::poolheld::Finder) {
        self._copies.iter().for_each(|c| finder.buffer(crate::poolheld::By::HeapPass, c, || "a layer".to_owned()));
    }
}

impl Drop for Layer {
    /// Its copies go on a thread of their own: it may be the last to hold a thousand of them
    /// ([`letgo`]).
    fn drop(&mut self) {
        letgo::let_go(std::mem::take(&mut self._copies));
    }
}

/// The copies a heap's picked views read that are only held, as of a pass (and some they read at
/// most a few passes before): a list holds it in one piece where it held each copy
/// (`Deferred::copies_held`), and its submission's [`Touch`] names them the same way.
pub(crate) struct HeldSet {
    pub(crate) layers: Vec<Arc<Layer>>,
}

impl HeldSet {
    /// Whether the copy at `key` (its address) is in it.
    pub(crate) fn contains(&self, key: usize) -> bool {
        self.layers.iter().any(|l| l.keys.contains(&key))
    }

    /// The copies in it, by address.
    pub(crate) fn keys(&self) -> impl Iterator<Item = usize> + '_ {
        self.layers.iter().flat_map(|l| l.keys.iter().copied())
    }

    fn meets(&self, other: &HeldSet) -> bool {
        let shared = |a: &Arc<Layer>| !a.keys.is_empty() && other.layers.iter().any(|b| Arc::ptr_eq(a, b));
        self.layers.iter().any(shared) || self.keys().any(|k| other.contains(k))
    }
}

/// The sets `deferred` holds into `t` ([`Touch::of`]), each once.
pub(super) fn touch_sets(t: &mut Touch, deferred: &Deferred) {
    for set in &deferred.heap_held {
        if !t.held_sets.iter().any(|s| Arc::ptr_eq(s, set)) {
            t.held_sets.push(set.clone());
        }
    }
}

impl Touch {
    /// The copies it holds as sets, by address.
    pub(super) fn set_keys(&self) -> impl Iterator<Item = usize> + '_ {
        self.held_sets.iter().flat_map(|s| s.keys())
    }
}

/// [`super::meet`]'s held share for the sets: one submission's set meets what the other names.
pub(super) fn sets_meet(a: &Touch, b: &Touch) -> bool {
    let named = |t: &Touch, set: &HeldSet| {
        t.held.iter().any(|k| set.contains(*k))
            || t.reads.keys().chain(t.writes.keys()).chain(t.steps.keys()).any(|k| set.contains(*k))
            || t.card.iter().chain(t.fills.iter()).any(|k| set.contains(*k))
    };
    a.held_sets.iter().any(|s| named(b, s))
        || b.held_sets.iter().any(|s| named(a, s))
        || a.held_sets.iter().any(|s| b.held_sets.iter().any(|o| s.meets(o)))
}

impl Deferred {
    /// [`HostList::note_open_use`] of every buffer object held whose write lock is open now.
    fn note_open_objects(&mut self) {
        let Deferred { copies_held, heap_held, open_uses, .. } = self;
        let held = copies_held.values().filter_map(|s| s.uploaded_object());
        for object in held.chain(heap_held.iter().flat_map(|s| &s.layers).flat_map(|l| &l.objects)) {
            if object.lock_open() && !open_uses.iter().any(|o| Arc::ptr_eq(o, object)) {
                open_uses.push(object.clone());
            }
        }
    }

    /// Takes what a heap pass asked of `from` (refreshes, held copies and sets, open-lock notes;
    /// a pass asks nothing else of its list), as if the pass had run where the list came to await
    /// it (`pass_at`): its steps go in there, behind what the list had asked before.
    fn adopt(&mut self, from: &mut Deferred) {
        let steps = std::mem::take(&mut from.copies);
        let at = self.pass_at.unwrap_or(usize::MAX).min(self.copies.len());
        self.pass_at = Some(at + steps.len());
        if self.copies.is_empty() {
            self.copies = steps;
        } else {
            self.copies.splice(at..at, steps);
        }
        let mut held = std::mem::take(&mut from.copies_held);
        if held.len() > self.copies_held.len() {
            std::mem::swap(&mut held, &mut self.copies_held);
        }
        self.copies_held.extend(held);
        for set in from.heap_held.drain(..) {
            if !self.heap_held.iter().any(|s| Arc::ptr_eq(s, &set)) {
                self.heap_held.push(set);
            }
        }
        for object in from.open_uses.drain(..) {
            if !self.open_uses.iter().any(|o| Arc::ptr_eq(o, &object)) {
                self.open_uses.push(object);
            }
        }
    }
}

impl HostList {
    /// The heap pass's asks under one lock: `set` held, with the notes of its buffer objects under
    /// an open write lock (`Shadow::owned_use`), and each of `others` (copy, from, to)
    /// brought up to date (`Shadow::refresh`).
    pub(crate) fn heap_asks<'a>(&self, set: &Arc<HeldSet>, others: impl Iterator<Item = &'a (Arc<Shadow>, u64, u64)>) {
        let mut deferred = self.deferred();
        if !deferred.heap_held.iter().any(|s| Arc::ptr_eq(s, set)) {
            deferred.heap_held.push(set.clone());
        }
        deferred.note_open_objects();
        for (shadow, from, to) in others {
            let len = shadow.refresh_len(*from, to - from) as usize;
            if deferred.refreshed.insert((Arc::as_ptr(shadow) as usize, *from as usize, len)) {
                let ask = Ask::sized(Who::HeapViews, to - from);
                deferred.copies.push(Step::Refresh(shadow.clone(), *from as usize, len, ask));
            }
        }
    }

    /// The list reads the heap's picked views from here on and counts on the frame's heap pass
    /// made ahead (`crate::passahead::serves`).
    pub(crate) fn await_pass(&self) {
        let mut deferred = self.deferred();
        let at = deferred.copies.len();
        deferred.pass_at.get_or_insert(at);
    }

    /// Whether [`HostList::await_pass`] was said since the reset.
    pub(crate) fn awaits_pass(&self) -> bool {
        self.deferred().pass_at.is_some()
    }

    /// The heap pass made into `bag`, a list that is not run, is this list's, before its
    /// submission ([`Deferred::adopt`]). `opened`: a write lock on a buffer object opened since the
    /// pass looked at them: they are looked at again, so that an object locked between the pass
    /// and here has its bytes sent up as one locked before the list asked.
    pub(crate) fn adopt_pass(&self, bag: &HostList, opened: bool) {
        let mut from = bag.deferred();
        if opened {
            from.note_open_objects();
        }
        // Diagnostics, with the fed heap's check: the pass's reads against what went up, as the
        // submission that follows checks its lists'.
        #[cfg(feature = "diagnostics")]
        from.fed_reads.check();
        self.deferred().adopt(&mut from);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shadows(n: u64) -> Vec<Arc<Shadow>> {
        let card = crate::ported::testcard::Card::new();
        let (buffer, _, _) = card.shared(1 << 16);
        (0..n).map(|i| Arc::new(Shadow::pieces(buffer.clone(), 0x10_0000 * (i + 1), 0x1_0000))).collect()
    }

    fn refresh(s: &Arc<Shadow>, at: usize) -> Step {
        Step::Refresh(s.clone(), at, 16, Ask::sized(Who::HeapViews, 16))
    }

    fn places(d: &Deferred) -> Vec<usize> {
        d.copies
            .iter()
            .map(|s| match s {
                Step::Refresh(_, at, ..) => *at,
                Step::Run(_) => 0,
                _ => usize::MAX,
            })
            .collect()
    }

    /// The pass's steps go in where the list came to await it: behind work recorded before that
    /// may write what they read, before everything after; a second pass behind the first.
    #[test]
    fn a_pass_goes_in_where_the_list_awaits_it() {
        let s = shadows(3);
        let mut list = Deferred::default();
        list.copies.push(Step::Run(Box::new(|| ())));
        list.pass_at = Some(list.copies.len());
        list.copies.push(refresh(&s[0], 0x100));
        list.copies_held.insert(Arc::as_ptr(&s[0]) as usize, s[0].clone());
        let mut bag = Deferred::default();
        bag.copies.push(refresh(&s[1], 0x200));
        bag.copies.push(refresh(&s[2], 0x300));
        for held in &s[1..] {
            bag.copies_held.insert(Arc::as_ptr(held) as usize, held.clone());
        }
        let set = Arc::new(HeldSet { layers: vec![Arc::new(Layer::of(s.clone()))] });
        bag.heap_held.push(set.clone());
        list.adopt(&mut bag);
        assert_eq!(places(&list), [0, 0x200, 0x300, 0x100]);
        assert_eq!(list.copies_held.len(), 3);
        assert!(bag.copies.is_empty() && bag.copies_held.is_empty() && bag.heap_held.is_empty());
        bag.copies.push(refresh(&s[1], 0x400));
        bag.heap_held.push(set.clone());
        list.adopt(&mut bag);
        assert_eq!(places(&list), [0, 0x200, 0x300, 0x400, 0x100]);
        assert_eq!(list.heap_held.len(), 1, "the same set once");
        // Cleared for the next recording, it awaits nothing and holds nothing.
        list.clear();
        assert!(list.pass_at.is_none() && list.heap_held.is_empty());
        assert_eq!(Arc::strong_count(&set), 1);
        // A list whose place was never said takes the pass behind everything.
        list.copies.push(refresh(&s[0], 0x100));
        bag.copies.push(refresh(&s[1], 0x200));
        list.adopt(&mut bag);
        assert_eq!(places(&list), [0x100, 0x200]);
    }

    /// With some copies held in sets, two submissions meet and name copies as with each held.
    #[test]
    fn sets_name_and_meet_as_their_copies_held() {
        let s = shadows(40);
        let key = |i: usize| Arc::as_ptr(&s[i]) as usize;
        let mut seed = 0xfeed_face_cafe_babe_u64;
        let mut next = move |n: u64| {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            (seed % n) as usize
        };
        let shared = Arc::new(Layer::of(s[..3].to_vec()));
        let (mut met, mut apart) = (0, 0);
        for _ in 0..2000 {
            let pair: [(Touch, Touch); 2] = std::array::from_fn(|_| {
                let (mut t, mut plain) = (Touch::default(), Touch::default());
                for _ in 0..next(3) {
                    let k = key(next(40));
                    t.held.insert(k);
                    plain.held.insert(k);
                }
                for _ in 0..next(2) {
                    let k = key(next(40));
                    t.reads.entry(k).or_default().push((0, 64));
                    plain.reads.entry(k).or_default().push((0, 64));
                }
                for _ in 0..next(2) {
                    let k = key(next(40));
                    t.card.insert(k);
                    plain.card.insert(k);
                }
                let mut layers = Vec::new();
                if next(6) == 0 {
                    layers.push(shared.clone());
                }
                for _ in 0..next(3) {
                    layers.push(Arc::new(Layer::of((0..next(4)).map(|_| s[next(40)].clone()).collect())));
                }
                let set = HeldSet { layers };
                plain.held.extend(set.keys());
                t.held_sets.push(Arc::new(set));
                (t, plain)
            });
            let [(a, pa), (b, pb)] = &pair;
            for i in 0..40 {
                assert_eq!(a.names(key(i)), pa.names(key(i)));
            }
            let (with, plain) = (super::super::meet(a, b, true), super::super::meet(pa, pb, true));
            assert_eq!((with.held, with.order), (plain.held, plain.order));
            if with.held { met += 1 } else { apart += 1 }
        }
        assert!(met > 100 && apart > 100, "{met} met, {apart} did not");
    }
}