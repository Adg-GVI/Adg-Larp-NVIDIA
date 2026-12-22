// CGBJ C3BV. SPDX-License-Identifier: GPL-3.0-or-later
//! Whether a read of title memory meets a taken buffer, answered from the
//! thread's own last answers (cut `gap`, `crate::sixty::CUT_GAP`;
//! docs/topics/bv-ports.md "The gap between taken buffers"). After vodka's
//! `regions.rs` (`taken_epoch`, `taken_gap`) and `host.rs` (`TakenGap`),
//! GPL-3.0-or-later, which keep one gap; here a thread keeps [`KEPT`], and
//! the epoch is the number the lock-free bounds have already
//! (`super::fast::OwnedFast`).
//!
//! A look at the map that meets no taken buffer has found a stretch with
//! none in it: from the end of the last taken buffer before the ask to the
//! start of the first after it. The thread keeps the stretch with the number
//! of the last publish, read before the map. A later ask that lies in it,
//! while the number stands, needs neither the bounds nor the map.
//!
//! **Never older than the map.** Every change of the map is published before
//! its write lock is let go, and a publish changes the number. The number a
//! stretch is kept with is read before the map is, so a stretch found in a
//! newer map carries an older number and is never used. The rest is
//! [`OwnedFast`]'s own ordering: a thread that must see a change is ordered
//! behind it by the title, and then sees its number. While a writer is at it
//! the number is odd: nothing is asked of the stretches and nothing kept.
//!
//! **Switched while the run goes.** The stretches are read and kept with the
//! cut on only. What a thread has from before the cut went off is used after
//! it only while the number still stands, so with nothing changed since.
//!
//! The line `c3bv gap:` (every 5 s) says where the asks were answered; a
//! thread hands its counts over every [`TOGETHER`] asks.

use std::cell::Cell;
use std::collections::BTreeMap;
use std::sync::RwLock;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};

use super::fast::{Ask, OwnedFast, OwnedTable};
use super::{Owner, meeting};
use crate::sixty::CUT_GAP;
use crate::threadset::Held;

/// Stretches a thread keeps: the reads of one call go back and forth between
/// a few places (descriptions, headers, vertices).
const KEPT: usize = 4;

/// Holds no ask (an ask ends past 0).
const EMPTY: (usize, usize) = (1, 0);

/// Asks a thread counts before its counts go to the totals.
const TOGETHER: u32 = 256;

/// Where an ask was answered: by a stretch, the bounds, the map.
const BY_GAP: usize = 0;
const BY_BOUNDS: usize = 1;
const BY_MAP: usize = 2;

static TOTALS: [AtomicU64; 3] = [const { AtomicU64::new(0) }; 3];
/// The run has the cut on in some pass: the asks are counted.
static COUNTED: AtomicBool = AtomicBool::new(false);

/// A thread's stretches `[lo, hi)` with no taken buffer in them.
pub(super) struct Gaps {
    /// The number they were found under; an odd one is no publish's.
    seq: Cell<u64>,
    gaps: [Cell<(usize, usize)>; KEPT],
    /// The one the next takes the place of.
    next: Cell<usize>,
    counts: [Cell<u64>; 3],
    asks: Cell<u32>,
}

thread_local! {
    pub(super) static GAPS: Gaps = const { Gaps::new() };
}

impl Gaps {
    pub(super) const fn new() -> Self {
        Self {
            seq: Cell::new(1),
            gaps: [const { Cell::new(EMPTY) }; KEPT],
            next: Cell::new(0),
            counts: [const { Cell::new(0) }; 3],
            asks: Cell::new(0),
        }
    }

    /// Whether all of `[at, end)` lies in a stretch found under `seq`.
    #[inline]
    fn hold(&self, seq: u64, at: usize, end: usize) -> bool {
        self.seq.get() == seq
            && self.gaps.iter().any(|g| {
                let (lo, hi) = g.get();
                lo <= at && end <= hi
            })
    }

    /// Keeps a stretch found under `seq`; those of another number go.
    fn keep(&self, seq: u64, gap: (usize, usize)) {
        if self.seq.replace(seq) != seq {
            self.gaps.iter().for_each(|g| g.set(EMPTY));
            self.next.set(0);
        }
        let n = self.next.get();
        self.gaps[n].set(gap);
        self.next.set((n + 1) % KEPT);
    }

    #[inline]
    fn count(&self, by: usize) {
        if !COUNTED.load(Relaxed) {
            return;
        }
        self.counts[by].set(self.counts[by].get() + 1);
        let n = self.asks.get() + 1;
        if n < TOGETHER {
            self.asks.set(n);
            return;
        }
        self.asks.set(0);
        for (total, mine) in TOTALS.iter().zip(&self.counts) {
            total.fetch_add(mine.replace(0), Relaxed);
        }
    }
}

/// The stretch around `[at, end)` with no taken buffer in it: none if one
/// meets it. (The ranges do not overlap: of those starting below `end` the
/// last ends last. The other owner's few ranges are passed over.)
fn around(map: &BTreeMap<usize, (usize, Owner)>, at: usize, end: usize) -> Option<(usize, usize)> {
    let lo = map.range(..end).rev().find(|(_, v)| v.1 == Owner::Taken).map_or(0, |(_, v)| v.0);
    if lo > at {
        return None;
    }
    let hi = map.range(end..).find(|(_, v)| v.1 == Owner::Taken).map_or(usize::MAX, |(&start, _)| start);
    Some((lo, hi))
}

/// `super::touches_taken` of `[at, end)` once a buffer is taken: with `on`
/// from the calling thread's stretches where they hold it, else as without
/// the cut, by `fast`'s bounds or `table`'s map.
#[inline]
pub(super) fn touches_taken(
    on: bool,
    fast: &OwnedFast,
    table: &RwLock<OwnedTable>,
    gaps: &Gaps,
    at: usize,
    end: usize,
) -> bool {
    let seq = if on { fast.published() } else { None };
    if seq.is_some_and(|seq| gaps.hold(seq, at, end)) {
        gaps.count(BY_GAP);
        return false;
    }
    if let Some(answer) = fast.answer(Ask::TouchesTaken, at, end) {
        gaps.count(BY_BOUNDS);
        return answer;
    }
    gaps.count(BY_MAP);
    let table = table.read().unwrap_or_else(|e| e.into_inner());
    let taken = meeting(&table, at, end).any(|r| r.2 == Owner::Taken);
    if let Some(seq) = seq
        && !taken
        && let Some(gap) = around(&table, at, end)
    {
        gaps.keep(seq, gap);
    }
    taken
}

/// The first buffer is about to be taken: the line is written from now on,
/// if the run has the cut on in any pass.
pub(super) fn begun() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        if crate::sixty::cut_asked(CUT_GAP) {
            COUNTED.store(true, Relaxed);
            FRAME.store(crate::frame::current(), Relaxed);
            crate::threadset::each_step(line);
        }
    });
}

/// The frame of the last line, or when the counting began.
static FRAME: AtomicU64 = AtomicU64::new(0);

fn line() {
    static HELD: Held = Held::new();
    let on = HELD.over(CUT_GAP);
    let now = crate::frame::current();
    let frames = now.saturating_sub(FRAME.swap(now, Relaxed)).max(1) as f64;
    let [gap, bounds, map] = TOTALS.each_ref().map(|n| n.swap(0, Relaxed));
    let all = gap + bounds + map;
    let share = |n: u64| 100.0 * n as f64 / all.max(1) as f64;
    let [taken, _] = super::taken_now();
    tracing::info!(
        target: "larp_gpu::dropit",
        "c3bv gap: cut={on} asks={:.0} by_gap={:.0} by_bounds={:.0} by_map={:.0} (a frame) gap%={:.1} map%={:.1} \
         taken_now={taken}",
        all as f64 / frames,
        gap as f64 / frames,
        bounds as f64 / frames,
        map as f64 / frames,
        share(gap),
        share(map),
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::Ordering::SeqCst;

    struct Rng(u64);
    impl Rng {
        fn below(&mut self, n: u64) -> usize {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            (self.0 % n) as usize
        }
    }

    /// Whatever is taken, given back and reserved between the asks, and
    /// however the cut is switched between them, the answer is the map's.
    #[test]
    fn gap_answers_are_the_maps() {
        let mut rng = Rng(0x5EED_0B0B);
        let (table, fast) = (RwLock::new(OwnedTable::new()), OwnedFast::new());
        // (two threads' worth, each with its own number)
        let gaps = [Gaps::new(), Gaps::new()];
        let (mut kept, mut met, mut on, mut near) = (0, 0, true, 0usize);
        for step in 0..30_000 {
            if rng.below(4) == 0 {
                let mut t = table.write().unwrap();
                match rng.below(6) {
                    // The pool, inside the taken buffers' addresses too, where none is taken.
                    0 => {
                        t.retain(|_, v| v.1 != Owner::Pool);
                        let start = rng.below(4_000);
                        let end = start + 1 + rng.below(300);
                        if meeting(&t, start, end).next().is_none() {
                            t.insert(start, (end, Owner::Pool));
                        }
                        t.recount();
                    }
                    1..=3 => {
                        let start = rng.below(4_000);
                        t.insert_taken(start, start + 1 + rng.below(40));
                    }
                    _ => {
                        if let Some(&start) = t.keys().nth(rng.below(1 + t.len() as u64)) {
                            t.remove_taken(start);
                        }
                    }
                }
                fast.publish(&t);
            }
            if rng.below(16) == 0 {
                on = !on;
            }
            for _ in 0..4 {
                let at = match rng.below(12) {
                    0 => 0,
                    1 => usize::MAX - rng.below(3),
                    2..=6 => near.saturating_add(rng.below(30)),
                    _ => rng.below(4_200),
                };
                near = at;
                let end = at.saturating_add(1 + rng.below(30));
                let want = meeting(&table.read().unwrap(), at, end).any(|r| r.2 == Owner::Taken);
                for g in &gaps[..1 + step % 2] {
                    let by_gap = on && fast.published().is_some_and(|seq| g.hold(seq, at, end));
                    kept += usize::from(by_gap);
                    met += usize::from(want);
                    assert!(!(by_gap && want), "step {step}: {at}..{end} kept as clean");
                    assert_eq!(touches_taken(on, &fast, &table, g, at, end), want, "step {step}: {at}..{end}");
                }
            }
        }
        assert!(kept > 1_000 && met > 1_000, "{kept} kept, {met} met");
    }

    /// The stretch around an ask is as wide as the taken buffers leave it
    /// and none where one meets the ask.
    #[test]
    fn gap_is_all_between_two_taken_buffers() {
        let mut t = OwnedTable::new();
        assert_eq!(around(&t, 5, 6), Some((0, usize::MAX)));
        assert!(t.insert_taken(100, 200) && t.insert_taken(300, 400));
        t.insert(250, (260, Owner::Pool));
        t.recount();
        assert_eq!(around(&t, 0, 100), Some((0, 100)));
        assert_eq!(around(&t, 200, 201), Some((200, 300)));
        assert_eq!(around(&t, 255, 300), Some((200, 300)));
        assert_eq!(around(&t, 400, usize::MAX), Some((400, usize::MAX)));
        for (at, end) in [(99, 101), (100, 101), (199, 200), (199, 300), (299, 301), (0, usize::MAX), (399, 400)] {
            assert_eq!(around(&t, at, end), None, "{at}..{end}");
        }
    }

    /// Readers with their own stretches against a writer that takes and
    /// gives back: a buffer that is taken before an ask and still after it
    /// is met by it, one that is free throughout is not.
    #[test]
    fn gap_is_never_older_than_a_take_or_a_release() {
        const BUFFERS: usize = 8;
        let start = |k: usize| 1_000 + k * 100;
        let (table, fast) = (RwLock::new(OwnedTable::new()), OwnedFast::new());
        // Per buffer the changes begun and ended: 4n free, 4n+2 taken, odd
        // while one is being made.
        let state: [AtomicU64; BUFFERS] = [const { AtomicU64::new(0) }; BUFFERS];
        let stop = AtomicBool::new(false);
        let asked = AtomicU64::new(0);
        std::thread::scope(|s| {
            for r in 0..3u64 {
                let (table, fast, state, stop, asked) = (&table, &fast, &state, &stop, &asked);
                s.spawn(move || {
                    let gaps = Gaps::new();
                    let mut rng = Rng(0x5EED_1000 + r);
                    let mut n = 0;
                    while !stop.load(SeqCst) {
                        let k = rng.below(BUFFERS as u64);
                        let before = state[k].load(SeqCst);
                        let at = start(k) + rng.below(40);
                        let met = touches_taken(true, fast, table, &gaps, at, at + 1);
                        let after = state[k].load(SeqCst);
                        if before == after && before % 2 == 0 {
                            assert_eq!(met, before % 4 == 2, "buffer {k}, state {before}");
                            n += 1;
                        }
                    }
                    asked.fetch_add(n, Relaxed);
                });
            }
            let mut rng = Rng(0x5EED_2000);
            for step in 0..200_000 {
                let k = rng.below(BUFFERS as u64);
                let was = state[k].fetch_add(1, SeqCst);
                {
                    let mut t = table.write().unwrap();
                    if was % 4 == 0 {
                        assert!(t.insert_taken(start(k), start(k) + 40));
                    } else {
                        assert_eq!(t.remove_taken(start(k)), Some(start(k) + 40));
                    }
                    fast.publish(&t);
                }
                state[k].fetch_add(1, SeqCst);
                // (now and then a pause, in which the readers' stretches hold)
                if step % 64 == 0 {
                    std::thread::yield_now();
                }
            }
            stop.store(true, SeqCst);
        });
        assert!(asked.load(Relaxed) > 1_000);
    }
}
