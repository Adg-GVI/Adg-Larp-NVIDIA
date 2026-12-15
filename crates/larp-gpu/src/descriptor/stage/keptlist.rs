// CGBJ C3DROPIT. SPDX-License-Identifier: GPL-3.0-or-later
//! The table entries that hold a kept view, for the sweep to go over
//! instead of every entry of every page (cut `locks`,
//! `crate::sixty::CUT_LOCKS`; docs/topics/dropit-ports.md "Lookups without a
//! shared lock (locks)"). After DropItLikeItsHot's `LARP_KEPT_LIST_SWEEP`
//! (`descriptor/stage.rs`), from GIMZZY.
//!
//! **Switched while views are made.** With the cut on, every view put in an
//! entry lists the entry ([`KeptList::put`]). One put with the cut off does
//! not, and says that the list is not whole: the next sweep with the cut on
//! walks every page as before and lists what it finds in use, and the ones
//! after it go by the list. A put stores the entry's use before it says so,
//! and the sweep takes the word back before it walks: either the walk finds
//! the entry or the word stands for the next sweep.

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering::AcqRel, Ordering::Relaxed, Ordering::Release};

/// The list of one table. An entry's `listed` says it is in the list, or
/// with the sweep that took the list; it is cleared under the entry's lock,
/// under which views are put.
pub(super) struct KeptList {
    entries: Mutex<Vec<u32>>,
    /// Every entry in use is listed.
    whole: AtomicBool,
}

impl KeptList {
    pub(super) const fn new() -> Self {
        Self { entries: Mutex::new(Vec::new()), whole: AtomicBool::new(false) }
    }

    /// A view was put in entry `i`, its use stored before. Under the entry's
    /// lock. `on`: the cut.
    pub(super) fn put(&self, on: bool, i: u32, listed: &AtomicBool) {
        if on {
            self.list(i, listed);
        } else {
            // (Stored whatever it says: a look at it first could miss a sweep
            // that takes the word back and has not seen the entry's use.)
            self.whole.store(false, Release);
        }
    }

    /// Lists entry `i` unless it is.
    pub(super) fn list(&self, i: u32, listed: &AtomicBool) {
        if !listed.swap(true, Relaxed) {
            self.entries.lock().unwrap_or_else(|e| e.into_inner()).push(i);
        }
    }

    /// The entries a sweep with the cut on is to look at; `None` if it must
    /// walk the pages (and list what stays in use: the list is whole then).
    pub(super) fn take(&self) -> Option<Vec<u32>> {
        self.whole.swap(true, AcqRel).then(|| std::mem::take(&mut *self.entries.lock().unwrap_or_else(|e| e.into_inner())))
    }

    /// The entries of [`KeptList::take`] still to be looked at.
    pub(super) fn give_back(&self, still: Vec<u32>) {
        let mut entries = self.entries.lock().unwrap_or_else(|e| e.into_inner());
        if entries.is_empty() {
            *entries = still;
        } else {
            entries.extend(still);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicU64;

    /// Puts, uses and sweeps with the cut going off and on: every entry a
    /// walk of the pages would let go is let go by the same sweep, and no
    /// entry is listed twice.
    #[test]
    fn keptlist_sweeps_what_a_walk_would() {
        const ENTRIES: usize = 300;
        const IDLE: u64 = 4;
        struct Entry {
            used: AtomicU64,
            listed: AtomicBool,
        }
        let entries: Vec<Entry> = (0..ENTRIES).map(|_| Entry { used: AtomicU64::new(0), listed: AtomicBool::new(false) }).collect();
        let list = KeptList::new();
        let mut walked = vec![0u64; ENTRIES];
        let mut seed = 0x1234_5678_9ABCu64;
        let mut below = |n: u64| {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed % n
        };
        let (mut on, mut by_list, mut looked) = (false, 0, 0);
        for frame in 1..20_000u64 {
            if below(40) == 0 {
                on = !on;
            }
            for _ in 0..below(6) {
                let i = below(ENTRIES as u64) as usize;
                let put = walked[i] == 0;
                walked[i] = frame;
                entries[i].used.store(frame, Relaxed);
                if put {
                    list.put(on, i as u32, &entries[i].listed);
                }
            }
            if frame % 4 != 0 {
                continue;
            }
            // The reference: every entry looked at.
            walked.iter_mut().filter(|u| **u != 0 && **u + IDLE < frame).for_each(|u| *u = 0);
            let let_go = |i: usize, listed: bool| {
                let e = &entries[i];
                let used = e.used.load(Relaxed);
                if used != 0 && used + IDLE >= frame {
                    return true;
                }
                if used == 0 && !listed {
                    return true;
                }
                e.used.store(0, Relaxed);
                if listed {
                    e.listed.store(false, Relaxed);
                }
                false
            };
            match on.then(|| list.take()) {
                Some(Some(ids)) => {
                    by_list += 1;
                    looked += ids.len();
                    let mut twice = ids.clone();
                    twice.sort_unstable();
                    twice.dedup();
                    assert_eq!(twice.len(), ids.len(), "an entry listed twice");
                    list.give_back(ids.into_iter().filter(|&i| let_go(i as usize, true)).collect());
                }
                walk => {
                    for (i, e) in entries.iter().enumerate() {
                        let _ = let_go(i, false);
                        if walk.is_some() && e.used.load(Relaxed) != 0 {
                            list.list(i as u32, &e.listed);
                        }
                    }
                }
            }
            let now: Vec<u64> = entries.iter().map(|e| e.used.load(Relaxed)).collect();
            assert_eq!(now, walked, "frame {frame}");
        }
        assert!(by_list > 1_000 && looked < by_list * ENTRIES / 2, "{looked} looked at in {by_list} sweeps");
    }
}
