// CGBJ C3DROPIT. SPDX-License-Identifier: GPL-3.0-or-later
//! The record each slot of a host heap was last made from, and the lock a
//! making of the slot holds (cut `locks`, `crate::sixty::CUT_LOCKS`;
//! docs/topics/dropit-ports.md "Lookups without a shared lock (locks)").
//! After DropItLikeItsHot's `descriptor/host/stripes.rs`
//! (`LARP_DESCRIPTOR_STRIPES`): adapted from Darner 710852a, based on
//! ReVIctory 74ff043.
//!
//! A making ([`super::HostHeap::make_from`]) holds its slot from the read of
//! the title's record to the end of its judgement, and so do the layer's
//! write of a record (`apart`) and the null at a linger's end
//! (`unmake_shown`). Each of them is about one slot, so a lock over the one
//! slot is enough; before the cut one lock was held over the whole heap.
//! Slots share [`Made::locks`] by a hash of their index, which spreads the
//! regular strides the title's tables lie at.
//!
//! **Ordering.** A slot's key is read and written only by the holder of the
//! slot's lock, so the lock's own acquire and release order it and the key's
//! loads and stores are relaxed ([`Made::peek`], a diagnostic, takes no part
//! in a making). Everything else a making touches of another slot has its
//! own lock (the texture registry, the sets of buffer slots, a slot's kept
//! resource).
//!
//! **Switched while makings run.** Every holder takes the slot's lock, with
//! the cut on and off; with the cut off it takes the heap's one lock first
//! (`whole`), so makings go one at a time as before the cut. A holder that
//! began under the other state still keeps the slot to itself. The order is
//! always `whole`, then the slot's, and a making never holds a second slot.

use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::{Mutex, MutexGuard, TryLockError};

/// A lock on a cache line of its own.
#[repr(align(64))]
#[derive(Default)]
struct Line(Mutex<()>);

pub(super) struct Made {
    keys: Box<[AtomicU64]>,
    whole: Line,
    locks: Box<[Line]>,
    /// `locks` has `1 << bits`.
    bits: u32,
}

/// The most locks of a heap, as a power of two (64 KiB of them).
const MOST: u32 = 10;

/// One slot held: its key, and no other maker of it meanwhile.
pub(super) struct Held<'a> {
    key: Option<&'a AtomicU64>,
    _slot: MutexGuard<'a, ()>,
    _whole: Option<MutexGuard<'a, ()>>,
}

impl Held<'_> {
    /// The key of the record the slot was last made from (0: null, or no
    /// slot of the heap).
    pub(super) fn get(&self) -> u64 {
        self.key.map_or(0, |k| k.load(Relaxed))
    }

    pub(super) fn set(&self, key: u64) {
        if let Some(k) = self.key {
            k.store(key, Relaxed);
        }
    }
}

fn lock(line: &Line) -> MutexGuard<'_, ()> {
    line.0.lock().unwrap_or_else(|e| e.into_inner())
}

fn try_lock(line: &Line) -> Option<MutexGuard<'_, ()>> {
    match line.0.try_lock() {
        Ok(held) => Some(held),
        Err(TryLockError::Poisoned(e)) => Some(e.into_inner()),
        Err(TryLockError::WouldBlock) => None,
    }
}

impl Made {
    pub(super) fn new(slots: usize) -> Self {
        let bits = slots.clamp(1, 1 << MOST).next_power_of_two().trailing_zeros();
        Self {
            keys: (0..slots).map(|_| AtomicU64::new(0)).collect(),
            whole: Line::default(),
            locks: (0..1 << bits).map(|_| Line::default()).collect(),
            bits,
        }
    }

    /// The lock of slot `index`.
    fn at(&self, index: u32) -> &Line {
        let hash = u64::from(index.wrapping_mul(0x9e37_79b1));
        &self.locks[(hash >> (32 - self.bits)) as usize]
    }

    fn held<'a>(&'a self, index: u32, whole: Option<MutexGuard<'a, ()>>, slot: MutexGuard<'a, ()>) -> Held<'a> {
        Held { key: self.keys.get(index as usize), _slot: slot, _whole: whole }
    }

    /// Slot `index` held, if no other thread is in the way. `apart`: the
    /// cut, by which only holders of the slot's own lock are.
    fn try_hold_by(&self, index: u32, apart: bool) -> Option<Held<'_>> {
        let whole = if apart { None } else { Some(try_lock(&self.whole)?) };
        let slot = try_lock(self.at(index))?;
        Some(self.held(index, whole, slot))
    }

    fn hold_by(&self, index: u32, apart: bool) -> Held<'_> {
        let whole = (!apart).then(|| lock(&self.whole));
        let slot = lock(self.at(index));
        self.held(index, whole, slot)
    }

    pub(super) fn try_hold(&self, index: u32) -> Option<Held<'_>> {
        self.try_hold_by(index, crate::sixty::cut(crate::sixty::CUT_LOCKS))
    }

    /// Slot `index` held, waited for.
    pub(super) fn hold(&self, index: u32) -> Held<'_> {
        self.hold_by(index, crate::sixty::cut(crate::sixty::CUT_LOCKS))
    }

    /// The key of slot `index` as it is now, for a diagnostic line or a capture's (`describe_slot`).
    #[cfg(feature = "capture")]
    pub(super) fn peek(&self, index: u32) -> Option<u64> {
        ((index as usize) < self.keys.len()).then(|| self.hold(index).get())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicBool;

    #[test]
    fn made_locks_are_bounded_and_spread_strides() {
        for slots in [0, 1, 63, 128, 4096, 1_000_000] {
            let made = Made::new(slots);
            assert!((1..=1 << MOST).contains(&made.locks.len()));
            for i in 0..10_000 {
                let _ = made.at(i);
            }
            let _ = made.at(u32::MAX);
        }
        let made = Made::new(1_000_000);
        for stride in [1, 8, 64, 1024] {
            let used: std::collections::HashSet<usize> =
                (0..256).map(|i| std::ptr::from_ref(made.at(i * stride)) as usize).collect();
            assert!(used.len() > 150, "{} locks for 256 slots {stride} apart", used.len());
        }
        // Past the heap: a lock, and no key.
        let held = Made::new(8);
        let held = held.hold_by(9, true);
        held.set(5);
        assert_eq!(held.get(), 0);
    }

    /// With the cut on, a slot held keeps only its own lock's slots; with it
    /// off, the whole heap; and a holder of either kind keeps the slot from
    /// a holder of the other.
    #[test]
    fn made_slots_are_held_across_the_cut() {
        let made = Made::new(4096);
        let other = (1..4096).find(|&i| !std::ptr::eq(made.at(i), made.at(0))).unwrap();
        for first in [false, true] {
            let _held = made.hold_by(0, first);
            assert!(made.try_hold_by(0, true).is_none());
            assert!(made.try_hold_by(0, false).is_none());
            assert!(made.try_hold_by(other, true).is_some(), "another slot, the cut on");
            assert_eq!(made.try_hold_by(other, false).is_some(), first, "another slot, the cut off");
        }
        assert!(made.try_hold_by(0, false).is_some());
    }

    /// Makers of shared slots while the cut goes off and on: each slot has
    /// one maker at a time, and no making is lost.
    #[test]
    fn made_slots_have_one_maker_while_the_cut_moves() {
        const SLOTS: u32 = 37;
        const EACH: u64 = 40_000;
        let made = Made::new(SLOTS as usize);
        let busy: Vec<AtomicBool> = (0..SLOTS).map(|_| AtomicBool::new(false)).collect();
        let cut = AtomicBool::new(false);
        std::thread::scope(|s| {
            for t in 0..4u64 {
                let (made, busy, cut) = (&made, &busy, &cut);
                s.spawn(move || {
                    for n in 0..EACH {
                        if t == 0 && n % 97 == 0 {
                            cut.store(n % 2 == 0, Relaxed);
                        }
                        let i = ((n * 7 + t * 13) % u64::from(SLOTS)) as u32;
                        let apart = cut.load(Relaxed);
                        let held = made.try_hold_by(i, apart).unwrap_or_else(|| made.hold_by(i, apart));
                        assert!(!busy[i as usize].swap(true, Relaxed), "two makers of slot {i}");
                        held.set(held.get() + 1);
                        busy[i as usize].store(false, Relaxed);
                    }
                });
            }
        });
        assert_eq!((0..SLOTS).map(|i| made.hold_by(i, true).get()).sum::<u64>(), 4 * EACH);
    }
}
