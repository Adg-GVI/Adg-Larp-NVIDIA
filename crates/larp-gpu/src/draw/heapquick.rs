//! C3DROPIT, `CUT_QUICK` (docs/topics/dropit-ports.md, the heap pass): the end of the heap
//! pass, its asks of the list, made cheaper with the same result.
//!
//! A pass asks its list for every host copy the heap's picked views read, some 6,400 a frame, each
//! by a lock and a hashed entry of its own (c3beat1 `heap_pass_ask` 1.5-2.1 ms a frame). Nearly all
//! of them are copies that are only held (`Shadow::only_held`; `heap_pass_held` equals
//! `heap_pass_copies` there). With the cut the pass's kept slots ([`super::Picks`]) also keep
//! - the copies that are only held as layers ([`crate::host::heapspans::Layer`]) that lists share:
//!   a pass makes a layer of the copies new since the last one, and all layers are made one anew
//!   every [`LAYERS_MOST`] passes while copies come or go (sooner when many in them went);
//! - the others' spans apart, so that only they are walked;
//!
//! and everything goes to the list under one lock of its work.
//!
//! A copy that went stays held until its layer is made anew: more holds for at most
//! [`LAYERS_MOST`] passes, never fewer; a layer that ends lets its copies go on a thread of their
//! own ([`letgo`]).
//!
//! After DropItLikeItsHot (github.com/RicerBoy/DropItLikeItsHot, GPL-3.0-or-later; its
//! `heappass.rs`, `LARP_FAST_HEAP_PASS` and `LARP_HEAP_HELD_SNAP`), there from LarpCeption
//! (github.com/larpalpatin/LarpCeption, GPL-3.0; 53abddc, f4064c7). Theirs keeps 64 buckets and
//! makes again each that changed; with some hundred copies new a frame that is all of them.

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};

use super::{Picks, Span};
use crate::host::heapspans::{HeldSet, Layer, letgo};
use crate::host::{FastMap, FastSet, HostList};
use crate::shadow::Shadow;

/// Passes after which the layers are made one, if a copy came or went; their number at most.
const LAYERS_MOST: usize = 16;
/// Copies in the layers that no view reads any more, at which they are made one sooner.
const GONE_MOST: usize = 1024;

/// What [`Picks`] keeps beside its spans while the cut is on.
#[derive(Default)]
pub(super) struct Quick {
    /// The copies that are not only held, by address: what the picked views read of them.
    others: FastMap<usize, (Arc<Shadow>, u64, u64)>,
    /// Copies only held that views read now; the bytes the views read of all copies.
    held: usize,
    bytes: u64,
    /// The copies only held that are in `set` or `fresh`, by address (alive there, so that an
    /// address names one copy), and how many of them no view reads any more.
    layered: FastSet<usize>,
    gone: usize,
    /// Passes since the layers were made one.
    passes: usize,
    fresh: Vec<Arc<Shadow>>,
    set: Option<Arc<HeldSet>>,
}

impl Quick {
    /// C3HUNT: the copies it holds, for `crate::poolheld`.
    #[cfg(feature = "monitors")]
    pub(super) fn pool_holds(&self, finder: &mut crate::poolheld::Finder) {
        use crate::poolheld::By::HeapPass;
        self.others.values().for_each(|c| finder.buffer(HeapPass, &c.0, || "a copy read".to_owned()));
        self.fresh.iter().for_each(|c| finder.buffer(HeapPass, c, || "a copy not in a layer yet".to_owned()));
        if let Some(set) = &self.set {
            set.pool_holds(finder);
        }
    }

    /// The views' span of `shadow` (`only_held` of it) was `before` and is `now` (none: no view
    /// read it, or reads it).
    pub(super) fn span(&mut self, shadow: &Arc<Shadow>, only_held: bool, before: Option<(u64, u64)>, now: Option<(u64, u64)>) {
        let bytes = |s: Option<(u64, u64)>| s.map_or(0, |(from, to)| to - from);
        self.bytes = self.bytes + bytes(now) - bytes(before);
        let key = Arc::as_ptr(shadow) as usize;
        if !only_held {
            match now {
                Some((from, to)) => {
                    self.others.insert(key, (shadow.clone(), from, to));
                }
                None => {
                    self.others.remove(&key);
                }
            }
            return;
        }
        match (before, now) {
            (None, Some(_)) => {
                self.held += 1;
                if self.layered.insert(key) {
                    self.fresh.push(shadow.clone());
                } else {
                    self.gone -= 1;
                }
            }
            (Some(_), None) => {
                self.held -= 1;
                self.gone += 1;
            }
            _ => {}
        }
    }

    /// The copies only held, as layers; `all` gives those views read now, to make them one.
    fn set<'a>(&mut self, all: impl Iterator<Item = &'a Arc<Shadow>>) -> Arc<HeldSet> {
        let layers = self.set.as_ref().map_or(&[][..], |s| &s.layers);
        self.passes += 1;
        let most = layers.len() >= LAYERS_MOST && !self.fresh.is_empty();
        if most || self.gone > GONE_MOST || self.gone > 0 && self.passes >= LAYERS_MOST {
            let one: Vec<_> = all.cloned().collect();
            self.layered = one.iter().map(|s| Arc::as_ptr(s) as usize).collect();
            (self.gone, self.passes) = (0, 0);
            letgo::let_go(std::mem::take(&mut self.fresh));
            let set = Arc::new(HeldSet { layers: vec![Arc::new(Layer::of(one))] });
            self.set = Some(set.clone());
            STATS[ANEW].fetch_add(1, Relaxed);
            return set;
        }
        if let Some(set) = &self.set
            && self.fresh.is_empty()
        {
            return set.clone();
        }
        let mut layers = layers.to_vec();
        STATS[FRESH].fetch_add(self.fresh.len() as u64, Relaxed);
        layers.push(Arc::new(Layer::of(std::mem::take(&mut self.fresh))));
        let set = Arc::new(HeldSet { layers });
        self.set = Some(set.clone());
        set
    }
}

/// With the cut on, the pass's asks of `list`: each copy not only held over its span (one not
/// write-watched at most once a `frame`, by `whole`), those only held as one set. The copies,
/// their bytes and those only held; `None` with the cut off, and what it kept is let go. (Off in
/// diagnostics builds, whose repeat checks look for each held copy on the list.)
pub(super) fn ask(picks: &mut Picks, list: &HostList, whole: &mut FastMap<usize, u64>, frame: u64) -> Option<(u64, u64, u64)> {
    if cfg!(feature = "diagnostics") || !crate::sixty::cut(crate::sixty::CUT_QUICK) {
        picks.quick = None;
        return None;
    }
    let Picks { quick, spans, .. } = picks;
    let quick = quick.get_or_insert_with(|| Box::new(of_spans(spans)));
    let set = quick.set(spans.values().map(|s| &s.shadow).filter(|s| s.only_held()));
    let others = quick.others.values().filter(|(shadow, ..)| {
        !shadow.unwatched() || whole.insert(shadow.id() as usize, frame).is_none_or(|last| last != frame)
    });
    list.heap_asks(&set, others);
    if quick.held + quick.others.len() != spans.len() {
        STATS[OFF].fetch_add(1, Relaxed);
    }
    STATS[GONE].fetch_add(quick.gone as u64, Relaxed);
    Some((spans.len() as u64, quick.bytes, quick.held as u64))
}

/// The state for `spans` as they stand: the cut went on, or the heap's first pass.
fn of_spans(spans: &FastMap<usize, Span>) -> Quick {
    let mut quick = Quick::default();
    for s in spans.values() {
        quick.span(&s.shadow, s.shadow.only_held(), None, Some((s.lo, s.hi)));
    }
    quick
}

/// Since the last line: passes, of them quick; the microseconds of their asks; copies asked and
/// those only held; copies in new layers; layers made one; quick passes whose copies did not add up;
/// copies in the layers no view read any more.
static STATS: [AtomicU64; 9] = [const { AtomicU64::new(0) }; 9];
const PASSES: usize = 0;
const QUICK: usize = 1;
const ASK_US: usize = 2;
const COPIES: usize = 3;
const HELD: usize = 4;
const FRESH: usize = 5;
const ANEW: usize = 6;
const OFF: usize = 7;
const GONE: usize = 8;

/// A pass asked its list for `copies`, `held` of them only held, in `us`.
pub(super) fn asked(quick: bool, us: u64, copies: u64, held: u64) {
    for (at, n) in [(PASSES, 1), (QUICK, u64::from(quick)), (ASK_US, us), (COPIES, copies), (HELD, held)] {
        STATS[at].fetch_add(n, Relaxed);
    }
}

/// The line of `frames` frames (`crate::passahead`'s every 5 s).
pub(crate) fn line(frames: f64) -> String {
    let n = STATS.each_ref().map(|s| s.swap(0, Relaxed));
    let passes = n[PASSES].max(1) as f64;
    let (freed, adds_up) = letgo::line(frames);
    format!(
        "c3dropit quick: frames={frames:.0} on={:.2} passes={:.2} ask_ms={:.3} copies={:.0} held={:.0} fresh={:.1} gone={:.1} anew={:.3} {freed} check={}",
        n[QUICK] as f64 / passes,
        n[PASSES] as f64 / frames,
        n[ASK_US] as f64 / 1e3 / frames,
        n[COPIES] as f64 / passes,
        n[HELD] as f64 / passes,
        n[FRESH] as f64 / passes,
        n[GONE] as f64 / passes,
        n[ANEW] as f64 / passes,
        if adds_up && n[OFF] == 0 && n[HELD] <= n[COPIES] && n[QUICK] <= n[PASSES] { "ok" } else { "off" },
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Random puts and takes of copies, some only held: at every pass the quick state asks the
    /// copies the spans hold, the others over the same bytes, and holds every copy only held
    /// that a view reads; the layers are made one in time.
    #[test]
    fn the_quick_ask_is_the_ask_of_every_span() {
        let card = crate::ported::testcard::Card::new();
        let (buffer, _, _) = card.shared(1 << 16);
        // (Whether a copy is only held is told here: these are all made the one way.)
        let copies: Vec<(Arc<Shadow>, bool)> =
            (0..400u64).map(|i| (Arc::new(Shadow::pieces(buffer.clone(), 0x10_0000 * (i + 1), 0x1_0000)), i % 5 != 0)).collect();
        let mut seed = 0x2545_f491_4f6c_dd1du64;
        let mut next = move |n: u64| {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed % n
        };
        let mut spans: std::collections::BTreeMap<usize, (u64, u64)> = Default::default();
        let mut quick = Quick::default();
        let mut most = 0;
        let mut one = 0;
        for pass in 0..200 {
            for _ in 0..next(60) {
                let at = next(400) as usize;
                let before = spans.get(&at).copied();
                let now = (next(3) != 0).then(|| {
                    let from = next(100) * 16;
                    (from, from + 16 + next(50) * 16)
                });
                if before.is_none() && now.is_none() {
                    continue;
                }
                quick.span(&copies[at].0, copies[at].1, before, now);
                match now {
                    Some(span) => spans.insert(at, span),
                    None => spans.remove(&at),
                };
            }
            let set = quick.set(spans.keys().filter(|&&i| copies[i].1).map(|&i| &copies[i].0));
            let mut others: Vec<_> = quick.others.values().map(|(s, a, b)| (Arc::as_ptr(s) as usize, *a, *b)).collect();
            others.sort_unstable();
            let mut want: Vec<_> =
                spans.iter().filter(|(i, _)| !copies[**i].1).map(|(&i, s)| (Arc::as_ptr(&copies[i].0) as usize, s.0, s.1)).collect();
            want.sort_unstable();
            assert_eq!(others, want, "pass {pass}");
            for (i, (shadow, only_held)) in copies.iter().enumerate() {
                let key = Arc::as_ptr(shadow) as usize;
                if spans.contains_key(&i) {
                    assert_eq!(set.contains(key), *only_held, "pass {pass} copy {i}");
                }
            }
            // Each copy once, and those no view reads are the ones counted.
            let keys: Vec<usize> = set.keys().collect();
            assert_eq!(keys.len(), keys.iter().collect::<std::collections::HashSet<_>>().len());
            assert_eq!(keys.len(), quick.held + quick.gone, "pass {pass}");
            assert_eq!(quick.held + quick.others.len(), spans.len());
            assert_eq!(quick.bytes, spans.values().map(|s| s.1 - s.0).sum::<u64>());
            most = most.max(set.layers.len());
            one += usize::from(set.layers.len() == 1);
        }
        // Copies go and none comes: the layers let them go in time.
        let went: Vec<usize> = spans.keys().copied().filter(|&i| copies[i].1).take(20).collect();
        for i in went {
            quick.span(&copies[i].0, true, spans.remove(&i), None);
        }
        let mut set = None;
        for _ in 0..LAYERS_MOST {
            set = Some(quick.set(spans.keys().filter(|&&i| copies[i].1).map(|&i| &copies[i].0)));
        }
        assert_eq!((quick.gone, set.map(|s| s.keys().count())), (0, Some(quick.held)));
        assert!(most <= LAYERS_MOST && most > 2 && one > 1, "layers: the most {most}, made one {one} times");
    }
}