//! CGBJ C3DROPIT, the cut `tex`: the pages a free of the write-combined heap would give back stay
//! committed ([`MOST`] bytes of them, the oldest given back past it), and an allocation whose pages
//! are all committed makes no call of the host.
//! Ported from GIMZZY's larp fork v3.0.0 (`LARP_WC_KEEP`), GPL-3.0-or-later:
//! docs/topics/dropit-ports.md "Third: long frames while the city streams in".
//!
//! `crate::wcdemand` commits an allocation's pages and gives a free's back, each a call that takes
//! the process' address space lock, on the title's thread. The heap is the PC's memory, not the
//! card's: what is kept is at most [`MOST`] on top of what the title has allocated
//! (docs/topics/card-memory.md counts neither). A kept page shows what its last allocation left,
//! where one committed anew shows zeros. That is the console's behaviour: there a range handed out
//! again holds its old bytes, and one never used is uninitialised (`crate::wcdemand`).
//!
//! Ours: the cut can go off in a run. The first allocation or free after it gives every kept page
//! back and forgets which pages are committed ([`keeps`]), so that what is known is never older
//! than what `crate::wcdemand` does on its own.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};

use crate::texcut::{N, add};

/// The host's page.
const PAGE: usize = 4096;

/// Bytes kept at most.
const MOST: usize = 64 << 20;

/// Bytes kept now, for the line.
static NOW: AtomicU64 = AtomicU64::new(0);

/// Bytes kept now.
pub(crate) fn kept_bytes() -> u64 {
    NOW.load(Relaxed)
}

static KEPT: Mutex<Kept> = Mutex::new(Kept::new());

/// The kept ranges, and the pages known committed. Every call is made under the live allocations'
/// lock (`crate::wcdemand`), which is taken first.
struct Kept {
    /// The cut was on at the last call: what follows holds.
    on: bool,
    /// The heap's start, and its pages known committed, a bit each.
    base: usize,
    pages: Vec<u64>,
    /// Kept ranges by start: end and age; and the same by age.
    ranges: BTreeMap<usize, (usize, u64)>,
    ages: BTreeSet<(u64, usize)>,
    bytes: usize,
    next: u64,
}

impl Kept {
    const fn new() -> Kept {
        Kept { on: false, base: 0, pages: Vec::new(), ranges: BTreeMap::new(), ages: BTreeSet::new(), bytes: 0, next: 0 }
    }

    /// The cut is on (`on`) for the heap `[base, end)`, or not: whether pages are kept. Off after
    /// it was on, every kept range is given back (`give_back`) and nothing is known any more.
    fn keeps(&mut self, on: bool, (base, end): (usize, usize), mut give_back: impl FnMut(usize, usize)) -> bool {
        if on && !self.on {
            self.base = base;
            self.pages = vec![0; ((end - base) / PAGE).div_ceil(64)];
        } else if !on && self.on {
            for (start, (end, _)) in std::mem::take(&mut self.ranges) {
                give_back(start, end);
            }
            self.ages.clear();
            self.pages = Vec::new();
            self.bytes = 0;
        }
        self.on = on;
        on
    }

    fn numbers(&self, from: usize, to: usize) -> std::ops::Range<usize> {
        let most = self.pages.len() * 64;
        ((from - self.base) / PAGE).min(most)..((to - self.base) / PAGE).min(most)
    }

    /// The pages of `[from, to)` are committed, or are not any more.
    fn mark(&mut self, from: usize, to: usize, committed: bool) {
        for i in self.numbers(from, to) {
            if committed {
                self.pages[i / 64] |= 1 << (i % 64);
            } else {
                self.pages[i / 64] &= !(1 << (i % 64));
            }
        }
    }

    /// Whether every page of `[from, to)` is known committed.
    fn committed(&self, from: usize, to: usize) -> bool {
        let mut pages = self.numbers(from, to);
        pages.len() == (to - from) / PAGE && pages.all(|i| self.pages[i / 64] >> (i % 64) & 1 != 0)
    }

    fn insert(&mut self, start: usize, end: usize, age: u64) {
        self.ranges.insert(start, (end, age));
        self.ages.insert((age, start));
        self.bytes += end - start;
    }

    /// Takes `[from, to)` out of the kept ranges (what is kept either side stays, with its age).
    fn take(&mut self, from: usize, to: usize) {
        let before = self.ranges.range(..from).next_back().filter(|(_, r)| r.0 > from);
        let hit: Vec<(usize, (usize, u64))> = before.into_iter().chain(self.ranges.range(from..to)).map(|(&s, &r)| (s, r)).collect();
        for (start, (end, age)) in hit {
            self.ranges.remove(&start);
            self.ages.remove(&(age, start));
            self.bytes -= end - start;
            if start < from {
                self.insert(start, from, age);
            }
            if end > to {
                self.insert(to, end, age);
            }
        }
    }

    /// Keeps `[from, to)`; past `most` bytes the oldest kept are given back, but those a live
    /// allocation reaches (`live`: none is, an allocation takes its pages out), which is counted.
    fn keep(&mut self, from: usize, to: usize, most: usize, live: &BTreeMap<usize, usize>, mut give_back: impl FnMut(usize, usize)) {
        self.take(from, to);
        self.next += 1;
        self.insert(from, to, self.next);
        while self.bytes > most
            && let Some((_, start)) = self.ages.pop_first()
            && let Some((end, _)) = self.ranges.remove(&start)
        {
            self.bytes -= end - start;
            if live.range(..end).next_back().is_some_and(|(&at, &len)| (at + len).next_multiple_of(PAGE) > start) {
                add(N::WcWrong, 1);
                continue;
            }
            give_back(start, end);
            self.mark(start, end, false);
        }
    }
}

/// Before an allocation or a free of the heap `heap` is dealt with: whether its pages are kept now
/// (the cut). `give_back` gives whole pages back to the host.
pub(crate) fn keeps(heap: (usize, usize), give_back: impl FnMut(usize, usize)) -> bool {
    let on = crate::texcut::on();
    // (With the cut off since the start this is all: one load more.)
    static EVER: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if !on && !EVER.load(Relaxed) {
        return false;
    }
    EVER.store(true, Relaxed);
    let mut k = kept();
    let keeps = k.keeps(on, heap, give_back);
    NOW.store(k.bytes as u64, Relaxed);
    keeps
}

/// The pages `[from, to)` are handed out: whether all are committed already.
pub(crate) fn taken(from: usize, to: usize) -> bool {
    let mut k = kept();
    k.take(from, to);
    NOW.store(k.bytes as u64, Relaxed);
    let all = k.committed(from, to);
    add(if all { N::WcServed } else { N::WcCommitted }, 1);
    all
}

/// The pages `[from, to)` were committed for an allocation.
pub(crate) fn committed(from: usize, to: usize) {
    kept().mark(from, to, true);
}

/// A free's pages `[from, to)` stay committed; `live` is the live allocations.
pub(crate) fn freed(live: &BTreeMap<usize, usize>, from: usize, to: usize, mut give_back: impl FnMut(usize, usize)) {
    let mut k = kept();
    k.keep(from, to, MOST, live, |from, to| {
        add(N::WcDecommits, 1);
        give_back(from, to);
    });
    NOW.store(k.bytes as u64, Relaxed);
    add(N::WcKept, 1);
    add(N::WcWrong, u64::from(k.bytes > MOST));
}

fn kept() -> std::sync::MutexGuard<'static, Kept> {
    KEPT.lock().unwrap_or_else(|e| e.into_inner())
}

#[cfg(test)]
mod tests {
    use super::*;

    const HEAP: (usize, usize) = (0x10000, 0x10000 + 256 * PAGE);

    fn never(from: usize, to: usize) {
        panic!("{from:#x}..{to:#x} given back");
    }

    #[test]
    fn kept_ranges_split_and_age() {
        let mut k = Kept::new();
        let none = BTreeMap::new();
        assert!(k.keeps(true, HEAP, never));
        k.keep(0x11000, 0x15000, MOST, &none, never);
        k.keep(0x18000, 0x19000, MOST, &none, never);
        assert_eq!(k.bytes, 0x5000);
        // Taking the middle leaves both sides with the first one's age; keeping over a kept range
        // replaces it.
        k.take(0x12000, 0x13000);
        assert_eq!(k.bytes, 0x4000);
        k.keep(0x18000, 0x1a000, MOST, &none, never);
        assert_eq!(k.bytes, 0x5000);
        // One page more than fits: the oldest go, whole, in their order.
        let mut gone = Vec::new();
        k.keep(0x20000, 0x21000, 0x3000, &none, |a, b| gone.push((a, b)));
        assert_eq!(gone, [(0x11000, 0x12000), (0x13000, 0x15000)]);
        assert_eq!((k.bytes, k.ranges.len(), k.ages.len()), (0x3000, 2, 2));
    }

    /// Allocations and frees at random, with the cut going on and off: an allocation is served from
    /// memory only when every page of it is committed, no page of a live allocation is given back,
    /// and no more than the bound is kept.
    #[test]
    fn an_allocation_is_never_served_a_page_that_was_given_back() {
        const FEW: usize = 24 * PAGE;
        let mut k = Kept::new();
        let mut committed = vec![false; 256];
        let mut live: BTreeMap<usize, usize> = BTreeMap::new();
        let mut seed = 7u64;
        let mut random = |n: usize| {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (seed >> 33) as usize % n
        };
        let pages = |from: usize, to: usize| (from - HEAP.0) / PAGE..(to - HEAP.0) / PAGE;
        let (mut served, mut given) = (0, 0);
        let mut on = true;
        for step in 0..20_000 {
            if random(400) == 0 {
                on = !on;
            }
            let mut back: Vec<(usize, usize)> = Vec::new();
            let keeps = k.keeps(on, HEAP, |a, b| back.push((a, b)));
            let (at, len) = (HEAP.0 + random(250) * PAGE + random(4) * 512, 256 + random(5 * PAGE));
            let overlaps = live.range(..at + len).next_back().is_some_and(|(&a, &n)| a + n > at);
            if random(2) == 0 && !overlaps && at + len <= HEAP.1 {
                // As `wcdemand::allocated`.
                for (a, b) in back.drain(..) {
                    committed[pages(a, b)].fill(false);
                }
                let (from, to) = (at & !(PAGE - 1), (at + len).next_multiple_of(PAGE));
                live.insert(at, len);
                k.take(from, to);
                if keeps && k.committed(from, to) {
                    served += 1;
                } else {
                    committed[pages(from, to)].fill(true);
                    if keeps {
                        k.mark(from, to, true);
                    }
                }
                assert!(committed[pages(from, to)].iter().all(|&c| c), "step {step}: handed out committed");
            } else if let Some((&at, &len)) = live.iter().nth(random(live.len().max(1))) {
                // As `wcdemand::freeing`.
                live.remove(&at);
                let below = live.range(..at).next_back().map_or(0, |(&a, &n)| a + n);
                let above = live.range(at..).next().map_or(usize::MAX, |(&a, _)| a);
                let from = (at & !(PAGE - 1)).max(below.next_multiple_of(PAGE));
                let to = (at + len).next_multiple_of(PAGE).min(above & !(PAGE - 1));
                if from < to {
                    if keeps {
                        k.keep(from, to, FEW, &live, |a, b| back.push((a, b)));
                        assert!(k.bytes <= FEW);
                    } else {
                        back.push((from, to));
                    }
                }
            }
            given += back.len();
            for (a, b) in back {
                committed[pages(a, b)].fill(false);
            }
            for (&at, &len) in &live {
                let held = pages(at & !(PAGE - 1), (at + len).next_multiple_of(PAGE));
                assert!(committed[held].iter().all(|&c| c), "step {step}: a live allocation's page is committed");
            }
            assert_eq!(k.ranges.values().count(), k.ages.len());
            assert_eq!(k.ranges.iter().map(|(s, r)| r.0 - s).sum::<usize>(), k.bytes);
        }
        assert!(served > 100 && given > 100, "{served} served, {given} given back");
    }
}
