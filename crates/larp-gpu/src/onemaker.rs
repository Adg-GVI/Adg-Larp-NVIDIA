//! One maker per new host copy of a title buffer (cut `slabs`,
//! `crate::sixty::CUT_SLABS`).
//!
//! Ported from the cnf-extras public package's `crates/larp-gpu/src/copyslab.rs`
//! (`LARP_ONE_MAKER`; GPL-3.0-or-later, as this workspace);
//! docs/topics/dropit-ports.md "Third: long frames while the city streams in".
//!
//! `crate::shadow` `lookup` makes a copy with no lock held, so several
//! recording threads that meet a new buffer at once each make one and all
//! but the first let theirs go. Here the first says what it makes, and the
//! others wait for it and ask the table again. Waiting is bounded
//! ([`MOST`]): past it a thread makes its own, as without the cut.
//!
//! A thread that makes copies ahead (`crate::bufahead`, below normal
//! priority) never counts as a maker: nobody waits for it, and it leaves a
//! copy another thread is making alone.

use std::cell::RefCell;
use std::collections::HashSet;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::{Condvar, Mutex};
use std::time::{Duration, Instant};

/// What a making is named by: the title buffer's start and end, its buffer
/// object (0: none) and whether that is in its class.
pub(crate) type Key = (u64, u64, usize, bool);

/// The longest a thread waits for another's making.
const MOST: Duration = Duration::from_millis(200);

static MAKING: Mutex<Vec<Key>> = Mutex::new(Vec::new());
static DONE: Condvar = Condvar::new();
/// Waits, their nanoseconds, waits given up, since the start.
static WAITS: [AtomicU64; 3] = [const { AtomicU64::new(0) }; 3];

thread_local! {
    /// What this thread is making: an ask of its own inside never waits.
    static MINE: RefCell<HashSet<Key>> = RefCell::new(HashSet::new());
}

fn making() -> std::sync::MutexGuard<'static, Vec<Key>> {
    MAKING.lock().unwrap_or_else(|e| e.into_inner())
}

/// This thread's making, over when dropped (its copy stored or let go).
pub(crate) struct Maker(Key);

impl Drop for Maker {
    fn drop(&mut self) {
        making().retain(|k| *k != self.0);
        MINE.with(|m| m.borrow_mut().remove(&self.0));
        DONE.notify_all();
    }
}

/// What a thread about to make a copy does.
pub(crate) enum Turn {
    /// Make it, the guard held until it is stored or let go.
    Make(#[allow(dead_code)] Option<Maker>),
    /// Another thread's making ended meanwhile: ask the table again.
    Again,
    /// (A thread making ahead only.) Another thread is making it.
    Leave,
}

/// The turn of the calling thread for the copy `key`; `ahead`: the thread
/// makes it before anything asked for it.
pub(crate) fn turn(key: Key, ahead: bool) -> Turn {
    if !crate::sixty::cut(crate::sixty::CUT_SLABS) {
        return Turn::Make(None);
    }
    take_turn(key, ahead)
}

fn take_turn(key: Key, ahead: bool) -> Turn {
    if MINE.with(|m| m.borrow().contains(&key)) {
        return Turn::Make(None);
    }
    let mut keys = making();
    if ahead {
        return if keys.contains(&key) { Turn::Leave } else { Turn::Make(None) };
    }
    if keys.contains(&key) {
        let began = Instant::now();
        while keys.contains(&key) {
            let left = MOST.saturating_sub(began.elapsed());
            if left.is_zero() {
                break;
            }
            keys = DONE.wait_timeout(keys, left).unwrap_or_else(|e| e.into_inner()).0;
        }
        WAITS[0].fetch_add(1, Relaxed);
        WAITS[1].fetch_add(began.elapsed().as_nanos() as u64, Relaxed);
        if !keys.contains(&key) {
            return Turn::Again;
        }
        WAITS[2].fetch_add(1, Relaxed);
        return Turn::Make(None);
    }
    keys.push(key);
    drop(keys);
    MINE.with(|m| m.borrow_mut().insert(key));
    Turn::Make(Some(Maker(key)))
}

/// [`WAITS`], for the line (`crate::copyline`).
#[derive(Clone, Copy, Default)]
pub(crate) struct Totals {
    pub(crate) waits: u64,
    pub(crate) wait_ns: u64,
    pub(crate) gave_up: u64,
}

pub(crate) fn totals() -> Totals {
    let [waits, wait_ns, gave_up] = std::array::from_fn(|i| WAITS[i].load(Relaxed));
    Totals { waits, wait_ns, gave_up }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicUsize;
    use std::sync::{Arc, Barrier, RwLock};

    /// Eight threads meeting a new copy at once, as `lookup` does it: one
    /// making, and every thread answers with that copy.
    #[test]
    fn one_thread_makes_a_copy_and_the_others_get_it() {
        let table: Arc<RwLock<Option<usize>>> = Arc::default();
        let makings = Arc::new(AtomicUsize::new(0));
        let gate = Arc::new(Barrier::new(8));
        let threads: Vec<_> = (0..8)
            .map(|_| {
                let (table, makings, gate) = (table.clone(), makings.clone(), gate.clone());
                std::thread::spawn(move || {
                    gate.wait();
                    loop {
                        if let Some(copy) = *table.read().expect("read") {
                            return copy;
                        }
                        match take_turn((0x7001_0000, 0x7002_0000, 0, false), false) {
                            Turn::Again | Turn::Leave => continue,
                            Turn::Make(_maker) => {
                                // (Stored by the maker before this thread's turn.)
                                if let Some(copy) = *table.read().expect("read") {
                                    return copy;
                                }
                                std::thread::sleep(Duration::from_millis(20));
                                let n = makings.fetch_add(1, Relaxed) + 1;
                                *table.write().expect("write") = Some(n);
                                return n;
                            }
                        }
                    }
                })
            })
            .collect();
        let got: Vec<usize> = threads.into_iter().map(|t| t.join().expect("joined")).collect();
        assert_eq!(makings.load(Relaxed), 1);
        assert_eq!(got, vec![1; 8]);
    }

    /// A thread's ask inside its own making never waits, a thread making
    /// ahead leaves it alone, and the end of the making lets both go on.
    #[test]
    fn own_asks_and_makers_ahead_never_wait() {
        let key = (0x7101_0000, 0x7102_0000, 5, true);
        let Turn::Make(Some(maker)) = take_turn(key, false) else { panic!("the first makes it") };
        assert!(matches!(take_turn(key, false), Turn::Make(None)));
        let ahead = std::thread::spawn(move || matches!(take_turn(key, true), Turn::Leave));
        assert!(ahead.join().expect("joined"));
        drop(maker);
        let ahead = std::thread::spawn(move || matches!(take_turn(key, true), Turn::Make(None)));
        assert!(ahead.join().expect("joined"));
        // Another class of the same buffer is another copy.
        let Turn::Make(Some(_a)) = take_turn(key, false) else { panic!("free again") };
        assert!(matches!(take_turn((key.0, key.1, 5, false), false), Turn::Make(Some(_))));
    }
}
