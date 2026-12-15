// CGBJ C3DROPIT. SPDX-License-Identifier: GPL-3.0-or-later
//! The host copies a thread's buffer views were made on lately (cut `bind`,
//! `crate::sixty::CUT_BIND`; docs/topics/dropit-ports.md "Binds and draw
//! state (bind)"). After DropItLikeItsHot's `LARP_COPY_MEMO`
//! (`descriptor/host.rs`), which has it from gamingwithhomie #1291 and
//! Bud-Open.
//!
//! A buffer view made asks `crate::shadow::found` for the copy of its
//! memory: the table's read lock and a search by address, for most views the
//! same few buffers again. [`found`] remembers the answers as the draws'
//! own memo does (`crate::draw`'s `Memo`): an answer stands while no change
//! of what an address finds was told (`crate::descriptor::stage::seq`) and
//! in the frame it was given in, whichever list asks, so it is kept per
//! thread and not per list. It holds a copy weakly: a copy is let go when
//! nothing else has it (`crate::shadow::let_go_idle` counts the holders).
//! The fed heap's copy is not kept here: `found` answers it from the
//! thread's own after a first ask, counted on that thread alone, where an
//! answer of this memo would write the one count all threads share.

use std::cell::RefCell;
use std::sync::{Arc, Weak};

use crate::bindcount::{self, N};
use crate::shadow::{Found, Shadow};

/// Slots of a [`Memo`].
const SLOTS: usize = 64;

/// When an answer was given: the count of changes told, the frame.
type At = (u64, u64);

struct Memo<T> {
    at: At,
    slots: Vec<Option<(u64, u64, Weak<T>)>>,
}

fn slot(address: u64, len: u64) -> usize {
    let h = (address ^ address >> 17 ^ len.rotate_left(29)).wrapping_mul(0x9E37_79B9_7F4A_7C15);
    (h >> 58) as usize % SLOTS
}

impl<T> Memo<T> {
    const fn new() -> Self {
        Self { at: (0, 0), slots: Vec::new() }
    }

    /// The copy kept for `len` bytes at `address`, `at` being now; another
    /// time than the answers were given at empties it.
    fn kept(&mut self, at: At, address: u64, len: u64) -> Option<Arc<T>> {
        if self.at != at {
            self.slots.clear();
            self.at = at;
        }
        match self.slots.get(slot(address, len))? {
            Some((a, l, copy)) if (*a, *l) == (address, len) => copy.upgrade(),
            _ => None,
        }
    }

    /// Keeps `copy`, found for an ask made at `at`, `now` being read after
    /// it was found: a change told meanwhile may not be in the answer, and
    /// it is not kept.
    fn keep(&mut self, at: At, now: At, address: u64, len: u64, copy: &Arc<T>) {
        if at != now || self.at != at {
            return;
        }
        if self.slots.is_empty() {
            self.slots.resize_with(SLOTS, || None);
        }
        self.slots[slot(address, len)] = Some((address, len, Arc::downgrade(copy)));
    }
}

thread_local! {
    static MEMO: RefCell<Memo<Shadow>> = const { RefCell::new(Memo::new()) };
}

fn now() -> At {
    (crate::descriptor::stage::seq(), crate::frame::current())
}

/// `crate::shadow::found`, remembered.
#[track_caller]
pub(super) fn found(address: u64, len: u64) -> Option<Found> {
    if !crate::sixty::cut(crate::sixty::CUT_BIND) {
        return crate::shadow::found(address, len);
    }
    let at = now();
    bindcount::add(N::Copies, 1);
    // (The count and the frame again after the copy is in hand: a change
    // told since they were read is one the caller must not miss.)
    if let Some(copy) = MEMO.with_borrow_mut(|m| m.kept(at, address, len)).filter(|_| now() == at) {
        bindcount::add(N::CopiesKept, 1);
        copy.used_again();
        return Some(Found::Shared(copy));
    }
    bindcount::add(N::CopiesFound, 1);
    // (The memo is not held: making a copy may make views.)
    let found = crate::shadow::found(address, len);
    if let Some(Found::Shared(copy)) = &found
        && !copy.fed()
    {
        MEMO.with_borrow_mut(|m| m.keep(at, now(), address, len, copy));
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A table whose addresses change their copy under the memo: an answer
    /// is the table's own at the count it was asked at, and one that a
    /// change overtook is not kept.
    #[test]
    fn copymemo_answers_are_the_tables() {
        let mut seed = 0x00C0_FFEEu64;
        let mut below = |n: u64| {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed % n
        };
        let mut table: Vec<Arc<u64>> = (0..40).map(Arc::new).collect();
        let (mut memo, mut seq, mut frame, mut hits, mut next) = (Memo::new(), 0, 0, 0, 100);
        for _ in 0..50_000 {
            match below(60) {
                // An address finds another copy from now on: told.
                0 => {
                    table[below(40) as usize] = Arc::new(next);
                    (next, seq) = (next + 1, seq + 1);
                }
                1 => frame += 1,
                _ => {}
            }
            let (k, len) = (below(40), 1 + below(2));
            let (address, at) = (0x1000 + k * 16, (seq, frame));
            if let Some(copy) = memo.kept(at, address, len) {
                assert!(Arc::ptr_eq(&copy, &table[k as usize]));
                hits += 1;
                continue;
            }
            let found = table[k as usize].clone();
            // Now and then a change is told between the find and the keeping.
            if below(50) == 0 {
                table[k as usize] = Arc::new(next);
                (next, seq) = (next + 1, seq + 1);
            }
            memo.keep(at, (seq, frame), address, len, &found);
        }
        assert!(hits > 5_000, "{hits} hits");
    }

    /// The memo holds nothing alive.
    #[test]
    fn copymemo_holds_no_copy() {
        let mut memo = Memo::new();
        let copy = Arc::new(1u8);
        assert!(memo.kept((1, 1), 64, 4).is_none());
        memo.keep((1, 1), (1, 1), 64, 4, &copy);
        assert_eq!(Arc::strong_count(&copy), 1);
        assert!(memo.kept((1, 1), 64, 4).is_some_and(|c| Arc::ptr_eq(&c, &copy)));
        assert!(memo.kept((1, 1), 64, 8).is_none(), "another length");
        drop(copy);
        assert!(memo.kept((1, 1), 64, 4).is_none());
        let copy = Arc::new(2u8);
        memo.keep((1, 1), (1, 1), 64, 4, &copy);
        assert!(memo.kept((1, 2), 64, 4).is_none(), "another frame");
        assert!(memo.kept((1, 1), 64, 4).is_none(), "and it was emptied");
    }
}
