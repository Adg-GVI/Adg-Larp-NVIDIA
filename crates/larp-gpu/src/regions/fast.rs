// CGBJ C3DROPIT. SPDX-License-Identifier: GPL-3.0-or-later
//! The ranges of `crate::regions` read without a lock (cut `locks`,
//! `crate::sixty::CUT_LOCKS`; docs/topics/dropit-ports.md "Lookups without a
//! shared lock (locks)"). After DropItLikeItsHot's `regions.rs`
//! (`LARP_OWNED_LOCKFREE`, `LARP_HEAP_RANGES_LOCKFREE`), which has them from
//! DelusionalWizard/DelusionFix 470320b4d and 72d090b27, after Thanos-Larp
//! 5.5.1.
//!
//! Writers do the same with the cut on and off: they change the map or the
//! slots under its write lock and publish under it. The cut only chooses
//! what a reader reads, so it may change between two reads.

use std::collections::BTreeMap;
use std::sync::RwLock;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering::Acquire, Ordering::Relaxed, Ordering::Release, fence};

use super::{Owner, meeting};
use crate::bindcount::{self, N};

/// The ranges the GPU owns (`super::OWNED`), with the count and the bounds of
/// each owner's. Read as the map. A writer that changes the map other than by
/// [`OwnedTable::insert_taken`] and [`OwnedTable::remove_taken`] calls
/// [`OwnedTable::recount`] before it publishes ([`OwnedFast::publish`]).
pub(super) struct OwnedTable {
    map: BTreeMap<usize, (usize, Owner)>,
    bounds: OwnedBounds,
}

impl std::ops::Deref for OwnedTable {
    type Target = BTreeMap<usize, (usize, Owner)>;
    fn deref(&self) -> &Self::Target {
        &self.map
    }
}

impl std::ops::DerefMut for OwnedTable {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.map
    }
}

impl OwnedTable {
    pub(super) const fn new() -> Self {
        Self { map: BTreeMap::new(), bounds: OwnedBounds::EMPTY }
    }

    /// Adds the taken buffer `[start, end)`; false, and nothing changes, if
    /// any of it is in the map.
    pub(super) fn insert_taken(&mut self, start: usize, end: usize) -> bool {
        if meeting(&self.map, start, end).next().is_some() {
            return false;
        }
        self.map.insert(start, (end, Owner::Taken));
        let b = &mut self.bounds;
        b.taken_count += 1;
        b.taken_min = b.taken_min.min(start);
        b.taken_max = b.taken_max.max(end);
        true
    }

    /// Removes the taken buffer at `start`: its end.
    pub(super) fn remove_taken(&mut self, start: usize) -> Option<usize> {
        let Some(&(end, Owner::Taken)) = self.map.get(&start) else { return None };
        self.map.remove(&start);
        let b = &mut self.bounds;
        b.taken_count -= 1;
        if b.taken_count == 0 {
            b.taken_min = usize::MAX;
            b.taken_max = 0;
            return Some(end);
        }
        // The ranges do not overlap, so starts and ends both rise in key
        // order. (The other owner's few ranges are all that is passed over.)
        if start == b.taken_min {
            b.taken_min = self.map.iter().find(|(_, v)| v.1 == Owner::Taken).map_or(usize::MAX, |(&s, _)| s);
        }
        if end == b.taken_max {
            b.taken_max = self.map.iter().rev().find(|(_, v)| v.1 == Owner::Taken).map_or(0, |(_, v)| v.0);
        }
        Some(end)
    }

    /// The counts and bounds made again from the map.
    pub(super) fn recount(&mut self) {
        let mut b = OwnedBounds::EMPTY;
        for (&start, &(end, owner)) in &self.map {
            let (count, min, max) = match owner {
                Owner::Pool => (&mut b.pool_count, &mut b.pool_min, &mut b.pool_max),
                Owner::Taken => (&mut b.taken_count, &mut b.taken_min, &mut b.taken_max),
            };
            *count += 1;
            *min = (*min).min(start);
            *max = (*max).max(end);
        }
        self.bounds = b;
    }
}

/// How many ranges each owner has, and from the first's start to the last's
/// end.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) struct OwnedBounds {
    pool_count: usize,
    pool_min: usize,
    pool_max: usize,
    taken_count: usize,
    taken_min: usize,
    taken_max: usize,
}

impl OwnedBounds {
    const EMPTY: Self =
        Self { pool_count: 0, pool_min: usize::MAX, pool_max: 0, taken_count: 0, taken_min: usize::MAX, taken_max: 0 };

    /// Whether all of `[at, end)` is owned: `None` where the map must be
    /// asked.
    fn owned(&self, at: usize, end: usize) -> Option<bool> {
        let pool = self.pool_count > 0 && self.pool_min <= at && end <= self.pool_max;
        let taken = self.taken_count > 0 && self.taken_min <= at && end <= self.taken_max;
        if (pool && self.pool_count == 1) || (taken && self.taken_count == 1) {
            return Some(true);
        }
        (!pool && !taken).then_some(false)
    }

    /// Whether any of `[at, end)` is owned, likewise.
    fn touches(&self, at: usize, end: usize) -> Option<bool> {
        let pool = self.pool_count > 0 && self.pool_min < end && at < self.pool_max;
        let taken = self.taken_count > 0 && self.taken_min < end && at < self.taken_max;
        if (pool && self.pool_count == 1) || (taken && self.taken_count == 1) {
            return Some(true);
        }
        (!pool && !taken).then_some(false)
    }

    /// Whether any of `[at, end)` lies in a taken buffer, likewise.
    fn touches_taken(&self, at: usize, end: usize) -> Option<bool> {
        if self.taken_count == 0 || !(self.taken_min < end && at < self.taken_max) {
            return Some(false);
        }
        (self.taken_count == 1).then_some(true)
    }
}

/// What a reader asks of [`OwnedFast`].
#[derive(Clone, Copy)]
pub(super) enum Ask {
    Owned,
    Touches,
    TouchesTaken,
}

/// [`OwnedBounds`] behind a sequence number, on a cache line of its own.
///
/// **Ordering.** Writers publish under `super::OWNED`'s write lock, so one
/// at a time writes. A writer makes the number odd, then stores the fields,
/// then makes it even again; the release fence between the odd number and
/// the fields pairs with the reader's acquire fence between the fields and
/// its second look at the number: a reader that read any field of this write
/// sees the odd number (or a later one) there and throws what it read away.
/// The release store of the even number pairs with the reader's first,
/// acquiring look: a reader that sees it sees every field of that write. So
/// a snapshot given out is one that was published whole. It may be as old as
/// the last write the reader's thread was ordered behind, which is what the
/// lock gave too: a reader that must see a write (the title's use of a
/// buffer it created on another thread) is ordered behind it by the title,
/// and then sees its number.
#[repr(align(64))]
pub(super) struct OwnedFast {
    seq: AtomicU64,
    fields: [AtomicUsize; 6],
}

impl OwnedFast {
    pub(super) const fn new() -> Self {
        Self {
            seq: AtomicU64::new(0),
            fields: [
                AtomicUsize::new(0),
                AtomicUsize::new(usize::MAX),
                AtomicUsize::new(0),
                AtomicUsize::new(0),
                AtomicUsize::new(usize::MAX),
                AtomicUsize::new(0),
            ],
        }
    }

    /// Publishes `table`'s bounds; called under the table's write lock.
    pub(super) fn publish(&self, table: &OwnedTable) {
        let b = table.bounds;
        let s = self.seq.load(Relaxed);
        self.seq.store(s.wrapping_add(1), Relaxed);
        fence(Release);
        let values = [b.pool_count, b.pool_min, b.pool_max, b.taken_count, b.taken_min, b.taken_max];
        for (field, value) in self.fields.iter().zip(values) {
            field.store(value, Relaxed);
        }
        self.seq.store(s.wrapping_add(2), Release);
    }

    /// CGBJ C3BV: the number of the last publish, even; none while a writer
    /// is at it. What a thread found in the map after it read a number holds
    /// while that number stands (`super::gap`).
    #[inline]
    pub(super) fn published(&self) -> Option<u64> {
        let s = self.seq.load(Acquire);
        (s & 1 == 0).then_some(s)
    }

    /// The bounds published last; none while a writer is at it.
    #[inline]
    fn snapshot(&self) -> Option<OwnedBounds> {
        let s = self.seq.load(Acquire);
        if s & 1 != 0 {
            return None;
        }
        let f: [usize; 6] = std::array::from_fn(|i| self.fields[i].load(Relaxed));
        fence(Acquire);
        let [pool_count, pool_min, pool_max, taken_count, taken_min, taken_max] = f;
        (self.seq.load(Relaxed) == s)
            .then_some(OwnedBounds { pool_count, pool_min, pool_max, taken_count, taken_min, taken_max })
    }

    /// The answer for `[at, end)` with the cut on where the bounds give it;
    /// `None`: the map is asked.
    #[inline]
    pub(super) fn answer(&self, ask: Ask, at: usize, end: usize) -> Option<bool> {
        if !crate::sixty::cut(crate::sixty::CUT_LOCKS) {
            return None;
        }
        let answer = self.answer_now(ask, at, end);
        bindcount::add(if answer.is_some() { N::OwnedFree } else { N::OwnedLocked }, 1);
        bindcount::tick();
        answer
    }

    fn answer_now(&self, ask: Ask, at: usize, end: usize) -> Option<bool> {
        let bounds = self.snapshot()?;
        match ask {
            Ask::Owned => bounds.owned(at, end),
            Ask::Touches => bounds.touches(at, end),
            Ask::TouchesTaken => bounds.touches_taken(at, end),
        }
    }
}

/// Ranges `[base, end)` that are only ever added: the title makes a few such
/// heaps and keeps them for the run.
///
/// **Ordering.** The first [`INLINE`] sit in slots, each written once, under
/// `more`'s write lock, before the count that takes it in is stored
/// (release). A reader loads the count (acquire) and reads only slots below
/// it, which nothing writes again: no lock, and never half a range. What does
/// not fit goes to `more`, read under its lock.
pub(super) struct Ranges {
    count: AtomicUsize,
    slots: [(AtomicUsize, AtomicUsize); INLINE],
    more: RwLock<Vec<(usize, usize)>>,
}

/// Slots of [`Ranges`] read without a lock.
const INLINE: usize = 8;

impl Ranges {
    pub(super) const fn new() -> Self {
        Self {
            count: AtomicUsize::new(0),
            slots: [const { (AtomicUsize::new(0), AtomicUsize::new(0)) }; INLINE],
            more: RwLock::new(Vec::new()),
        }
    }

    fn slots(&self, count: usize) -> impl Iterator<Item = (usize, usize)> + '_ {
        self.slots[..count.min(INLINE)].iter().map(|(b, e)| (b.load(Relaxed), e.load(Relaxed)))
    }

    /// Every range, in the order added.
    #[cfg_attr(not(feature = "diagnostics"), allow(dead_code))]
    pub(super) fn all(&self) -> Vec<(usize, usize)> {
        let more = self.more.read().unwrap_or_else(|e| e.into_inner());
        self.slots(self.count.load(Acquire)).chain(more.iter().copied()).collect()
    }

    /// Adds `[base, base + len)` unless one range holds it already; true if
    /// added.
    pub(super) fn add(&self, base: usize, len: usize) -> bool {
        let end = base.saturating_add(len);
        let mut more = self.more.write().unwrap_or_else(|e| e.into_inner());
        let count = self.count.load(Relaxed);
        if self.slots(count).chain(more.iter().copied()).any(|(b, e)| b <= base && end <= e) {
            return false;
        }
        if count < INLINE {
            self.slots[count].0.store(base, Relaxed);
            self.slots[count].1.store(end, Relaxed);
        } else {
            more.push((base, end));
        }
        self.count.store(count + 1, Release);
        true
    }

    /// Whether all of `[at, at + len)` lies in one range (a `len` of 0 asks
    /// about the byte at `at`).
    #[inline]
    pub(super) fn holds(&self, at: usize, len: usize) -> bool {
        let end = at.saturating_add(len.max(1));
        self.any(|b, e| b <= at && end <= e)
    }

    /// Whether any of `[at, at + len)` lies in a range.
    #[inline]
    pub(super) fn meets(&self, at: usize, len: usize) -> bool {
        let end = at.saturating_add(len.max(1));
        self.any(|b, e| b < end && at < e)
    }

    #[inline]
    fn any(&self, hit: impl Fn(usize, usize) -> bool) -> bool {
        if self.count.load(Relaxed) == 0 {
            return false;
        }
        let free = crate::sixty::cut(crate::sixty::CUT_LOCKS);
        let (found, locked) = self.any_by(free, hit);
        if free {
            bindcount::add(if locked { N::RangesLocked } else { N::RangesFree }, 1);
            bindcount::tick();
        }
        found
    }

    /// Whether `hit` holds of a range, and whether the lock was taken to say
    /// so. Not `free`: everything under the lock, as before the cut.
    fn any_by(&self, free: bool, hit: impl Fn(usize, usize) -> bool) -> (bool, bool) {
        let locked = || {
            let more = self.more.read().unwrap_or_else(|e| e.into_inner());
            (self.slots(self.count.load(Relaxed)).chain(more.iter().copied()).any(|(b, e)| hit(b, e)), true)
        };
        if !free {
            return locked();
        }
        let count = self.count.load(Acquire);
        if self.slots(count).any(|(b, e)| hit(b, e)) {
            return (true, false);
        }
        if count > INLINE { locked() } else { (false, false) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicBool;

    struct Rng(u64);
    impl Rng {
        fn below(&mut self, n: u64) -> usize {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            (self.0 % n) as usize
        }
    }

    /// As `crate::regions` asks the map.
    fn by_map(map: &BTreeMap<usize, (usize, Owner)>, ask: Ask, at: usize, end: usize) -> bool {
        match ask {
            Ask::Owned => map.range(..=at).next_back().is_some_and(|(_, v)| end <= v.0),
            Ask::Touches => meeting(map, at, end).next().is_some(),
            Ask::TouchesTaken => meeting(map, at, end).any(|r| r.2 == Owner::Taken),
        }
    }

    /// Whatever is taken, given back and reserved, the bounds answer as the
    /// map does or not at all, and the running counts are those of the map.
    #[test]
    fn regions_fast_answers_are_the_maps() {
        let mut rng = Rng(0x5EED_0001);
        let (mut table, fast) = (OwnedTable::new(), OwnedFast::new());
        let (mut answered, mut asked) = (0, 0);
        for _ in 0..20_000 {
            match rng.below(6) {
                // The pool: one range, at times two (its reservation cut by another).
                0 => {
                    table.retain(|_, v| v.1 != Owner::Pool);
                    let n = rng.below(3);
                    for k in 0..n {
                        let start = 10_000 + k * 500 + rng.below(50);
                        table.insert(start, (start + 1 + rng.below(400), Owner::Pool));
                    }
                    table.recount();
                }
                1 | 2 => {
                    let start = rng.below(2_000);
                    let (end, map) = (start + 1 + rng.below(60), table.map.clone());
                    assert_eq!(table.insert_taken(start, end), !by_map(&map, Ask::Touches, start, end));
                }
                _ => {
                    if let Some(&start) = table.keys().nth(rng.below(1 + table.len() as u64)) {
                        let was = table.get(&start).copied().unwrap();
                        assert_eq!(table.remove_taken(start), (was.1 == Owner::Taken).then_some(was.0));
                    }
                }
            }
            fast.publish(&table);
            let (kept, map) = (table.bounds, table.map.clone());
            table.recount();
            assert_eq!(kept, table.bounds);
            for _ in 0..8 {
                let at = if rng.below(2) == 0 { rng.below(2_100) } else { 9_900 + rng.below(1_400) };
                let end = at + 1 + rng.below(80);
                for ask in [Ask::Owned, Ask::Touches, Ask::TouchesTaken] {
                    asked += 1;
                    if let Some(answer) = fast.answer_now(ask, at, end) {
                        answered += 1;
                        assert_eq!(answer, by_map(&map, ask, at, end), "{:?} {at}..{end}", map);
                    }
                }
            }
        }
        assert!(answered > asked / 4, "{answered} of {asked}");
    }

    /// Readers against a writer that moves the pool and takes and gives back
    /// buffers: every snapshot is one that was published, whole.
    #[test]
    fn regions_fast_snapshots_are_whole_under_a_writer() {
        let fast = OwnedFast::new();
        let stop = AtomicBool::new(false);
        // In every state published, each field follows from the pool's start.
        let state = |k: usize| {
            let mut t = OwnedTable::new();
            let start = 1_000 + k * 64;
            t.insert(start, (start + k + 1, Owner::Pool));
            t.recount();
            for i in 0..k % 3 {
                assert!(t.insert_taken(100_000 + k * 64 + i * 8, 100_004 + k * 64 + i * 8));
            }
            t
        };
        let tables: Vec<OwnedTable> = (0..97).map(state).collect();
        fast.publish(&tables[0]);
        std::thread::scope(|s| {
            let readers: Vec<_> = (0..3)
                .map(|_| {
                    s.spawn(|| {
                        let mut seen = 0u64;
                        while !stop.load(Relaxed) {
                            let Some(b) = fast.snapshot() else { continue };
                            let k = (b.pool_min - 1_000) / 64;
                            assert_eq!(b, tables[k].bounds);
                            seen += 1;
                        }
                        seen
                    })
                })
                .collect();
            for i in 0..400_000 {
                fast.publish(&tables[i % tables.len()]);
            }
            stop.store(true, Relaxed);
            let seen: u64 = readers.into_iter().map(|r| r.join().unwrap()).sum();
            assert!(seen > 0);
        });
    }

    /// Past the inline slots too, the set answers the same without and with
    /// its lock, and a range held already is not added.
    #[test]
    fn regions_ranges_answer_the_same_without_the_lock() {
        let set = Ranges::new();
        let mut all: Vec<(usize, usize)> = Vec::new();
        assert_eq!(set.any_by(true, |_, _| true), (false, false));
        for k in 0..INLINE + 4 {
            let (base, len) = (1_000 * (k + 1), 100 + k);
            assert!(set.add(base, len));
            assert!(!set.add(base + 1, len - 1), "held already");
            all.push((base, base + len));
            assert_eq!(set.all(), all);
            for at in (900..14_000).step_by(37) {
                for len in [0, 1, 90, 1_200] {
                    let end = at + len.max(1);
                    let holds = |b: usize, e: usize| b <= at && end <= e;
                    let meets = |b: usize, e: usize| b < end && at < e;
                    let free = [set.any_by(true, holds).0, set.any_by(true, meets).0];
                    assert_eq!(free, [set.any_by(false, holds).0, set.any_by(false, meets).0]);
                    assert_eq!(free, [all.iter().any(|&(b, e)| holds(b, e)), all.iter().any(|&(b, e)| meets(b, e))]);
                }
            }
        }
    }

    /// Readers while ranges are added: a range seen is one that was added,
    /// and one seen stays.
    #[test]
    fn regions_ranges_are_whole_under_a_writer() {
        for _ in 0..200 {
            let set = Ranges::new();
            std::thread::scope(|s| {
                for _ in 0..2 {
                    s.spawn(|| {
                        let mut last = 0;
                        while last < INLINE + 2 {
                            let mut seen = 0;
                            let counted = std::cell::Cell::new(0);
                            set.any_by(true, |b, e| {
                                assert!(b % 1_000 == 0 && e == b + b / 1_000, "{b}..{e}");
                                counted.set(counted.get() + 1);
                                false
                            });
                            // (Past the slots the ask goes over them again, under the lock.)
                            seen += if counted.get() > INLINE { counted.get() - INLINE } else { counted.get() };
                            assert!(seen >= last);
                            last = seen;
                        }
                    });
                }
                for k in 1..=INLINE + 2 {
                    assert!(set.add(1_000 * k, k));
                }
            });
        }
    }
}
