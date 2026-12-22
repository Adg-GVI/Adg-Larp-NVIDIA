//! CGBJ C3BV: the lock over the passes that run what waiting queues hold
//! ([`super::release_held`]), and no thread standing at another's pass that
//! need not (cut `held`, `crate::sixty::CUT_HELD`). After bandaid's
//! `LARP_OPT_RELEASE_HELD` (github.com/dasidk/bandaid,
//! `crates/larp-gpu/src/queue.rs`, GPL-3.0-or-later).
//! docs/topics/bv-ports.md.
//!
//! One pass runs at a time, and it is held through the waits for the card
//! inside it. The title's submissions and waits, the thread that looks after
//! a landing and the one that watches a memory value came to that lock only
//! to have the queues looked at. With the cut they leave a word if it is
//! taken ([`Passes::or_leave_word`]) and go on; who has the lock looks again
//! once it has let it go ([`Passes::word_left`]). A signal on a fence and a
//! present still wait, as before.
//!
//! **No word is lost.** A caller stores the word, then tries the lock; a
//! holder lets the lock go, then reads the word; a sequentially consistent
//! fence stands between the two steps on both sides. If the caller found the
//! lock taken, the let-go it missed comes after its look at the lock, so the
//! holder's read of the word comes after its store. A pass takes the word
//! back first of all ([`Passes::begins`]) and looks at the queues after, so it
//! sees what the word's owner had added before it left it. A holder that
//! finds the lock taken again when it looks leaves the word to that next
//! holder, which reads it the same way. Every holder reads it, those that
//! make no pass too, whatever the cut says: a word left as the cut goes off
//! is served.
//!
//! A pass for a word left is never a forced one, whoever makes it: a present
//! forces what the queues held at that present, not what comes after.

use std::sync::atomic::Ordering::{Relaxed, SeqCst};
use std::sync::atomic::{AtomicBool, AtomicU64, fence};
use std::sync::{Mutex, MutexGuard, Once, TryLockError};

use crate::sixty::{CUT_HELD, cut_asked};
use crate::threadset::Held;

/// The lock, and the word that the queues are to be looked at again.
pub(super) struct Passes {
    one: Mutex<()>,
    again: AtomicBool,
}

impl Passes {
    pub(super) const fn new() -> Passes {
        Passes { one: Mutex::new(()), again: AtomicBool::new(false) }
    }

    /// The lock, waited for.
    pub(super) fn wait(&self) -> MutexGuard<'_, ()> {
        self.one.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn free(&self) -> Option<MutexGuard<'_, ()>> {
        match self.one.try_lock() {
            Ok(one) => Some(one),
            Err(TryLockError::Poisoned(e)) => Some(e.into_inner()),
            Err(TryLockError::WouldBlock) => None,
        }
    }

    /// The lock if it is free. If not, its holder looks at the queues again
    /// for this caller, who goes on.
    pub(super) fn or_leave_word(&self) -> Option<MutexGuard<'_, ()>> {
        self.again.store(true, SeqCst);
        fence(SeqCst);
        self.free()
    }

    /// A pass begins, under the lock: it sees all that was there when the
    /// words so far were left.
    pub(super) fn begins(&self, _one: &MutexGuard<'_, ()>) {
        self.again.swap(false, SeqCst);
    }

    /// For who has just let the lock go: the lock again if a word was left
    /// and no one has it since.
    pub(super) fn word_left(&self) -> Option<MutexGuard<'_, ()>> {
        fence(SeqCst);
        if self.again.load(SeqCst) { self.free() } else { None }
    }
}

/// Since the last line: passes made; those of them for a word left; callers
/// that went on, and the microseconds callers waited for the lock, by
/// `super::Releaser`.
static PASSES: AtomicU64 = AtomicU64::new(0);
static AGAIN: AtomicU64 = AtomicU64::new(0);
static WENT_ON: [AtomicU64; 5] = [const { AtomicU64::new(0) }; 5];
static WAITED_US: [AtomicU64; 5] = [const { AtomicU64::new(0) }; 5];

/// A pass was made.
pub(super) fn passed() {
    PASSES.fetch_add(1, Relaxed);
}

/// A pass is made for a word left.
pub(super) fn again() {
    AGAIN.fetch_add(1, Relaxed);
}

/// A caller of kind `by` left its word and went on.
pub(super) fn went_on(by: usize) {
    WENT_ON[by].fetch_add(1, Relaxed);
}

/// A caller of kind `by` waited this long for the lock.
pub(super) fn waited(by: usize, us: u64) {
    WAITED_US[by].fetch_add(us, Relaxed);
}

/// A queue is made: from the first on, the line is written every 5 s where
/// the run asks for the cut.
pub(super) fn queue_made() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        if cut_asked(CUT_HELD) {
            crate::threadset::each_step(line);
        }
    });
}

fn line() {
    static HELD: Held = Held::new();
    static FRAMES: AtomicU64 = AtomicU64::new(0);
    /// The word stood at the last line, and no pass was made since.
    static STOOD: AtomicBool = AtomicBool::new(false);
    let on = HELD.over(CUT_HELD);
    let now = super::presented();
    let frames = now.saturating_sub(FRAMES.swap(now, Relaxed));
    let passes = PASSES.swap(0, Relaxed);
    let again = AGAIN.swap(0, Relaxed);
    let took = |counts: &[AtomicU64; 5]| -> [u64; 5] { std::array::from_fn(|i| counts[i].swap(0, Relaxed)) };
    let (went_on, waited) = (took(&WENT_ON), took(&WAITED_US));
    let stands = super::RELEASING.again.load(SeqCst);
    // A word that stands over two lines with no pass between them was lost.
    let lost = STOOD.swap(stands, Relaxed) && stands && passes == 0;
    tracing::info!(
        target: "larp_gpu::dropit",
        "c3bv held: cut={on} frames={frames} passes={passes} went_on={} (queue={} helper={} watcher={}) \
         looked_again={again} waited_us={} (queue={} present={} fence={} helper={} watcher={}) check={}",
        went_on.iter().sum::<u64>(),
        went_on[0],
        went_on[3],
        went_on[4],
        waited.iter().sum::<u64>(),
        waited[0],
        waited[1],
        waited[2],
        waited[3],
        waited[4],
        if lost { "off" } else { "ok" },
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Runs passes over `work` as [`super::super::release_held`] does: the
    /// word taken back, then what is there; again while a word is left.
    fn look(passes: &Passes, one: MutexGuard<'_, ()>, pass: &impl Fn()) {
        passes.begins(&one);
        pass();
        drop(one);
        while let Some(one) = passes.word_left() {
            passes.begins(&one);
            pass();
        }
    }

    #[test]
    fn a_caller_that_finds_a_pass_running_goes_on_and_its_work_is_run() {
        let passes = Passes::new();
        let work = Mutex::new(vec![1]);
        let ran = Mutex::new(Vec::new());
        let pass = || ran.lock().unwrap().append(&mut work.lock().unwrap());
        // A pass runs, and has looked at the queues already.
        let one = passes.wait();
        passes.begins(&one);
        pass();
        // Another thread gives a queue work meanwhile.
        std::thread::scope(|s| {
            s.spawn(|| {
                work.lock().unwrap().push(2);
                assert!(passes.or_leave_word().is_none(), "it does not wait");
            });
        });
        assert_eq!(*ran.lock().unwrap(), [1]);
        // The pass ends, and looks again.
        drop(one);
        let one = passes.word_left().expect("the word was left");
        look(&passes, one, &pass);
        assert_eq!(*ran.lock().unwrap(), [1, 2]);
        assert!(passes.word_left().is_none(), "and once only");
    }

    #[test]
    fn a_word_left_under_a_holder_that_makes_no_pass_is_served_by_it() {
        let passes = Passes::new();
        // The release of a queue, or a present reading what queues stand at.
        let one = passes.wait();
        std::thread::scope(|s| {
            s.spawn(|| assert!(passes.or_leave_word().is_none()));
        });
        drop(one);
        assert!(passes.word_left().is_some());
    }

    #[test]
    fn a_free_lock_is_taken_and_leaves_no_word_behind() {
        let passes = Passes::new();
        let one = passes.or_leave_word().expect("free");
        look(&passes, one, &|| ());
        assert!(passes.word_left().is_none());
    }

    /// Callers that wait and callers that go on, over each other: whatever
    /// was given is run by the time the last of them has returned.
    #[test]
    fn nothing_given_is_left_once_every_caller_has_returned() {
        for round in 0..200u64 {
            let passes = Passes::new();
            let given = AtomicU64::new(0);
            let ran = AtomicU64::new(0);
            let inside = AtomicU64::new(0);
            let pass = || {
                assert_eq!(inside.fetch_add(1, SeqCst), 0, "one pass at a time");
                ran.fetch_add(given.swap(0, SeqCst), SeqCst);
                inside.fetch_sub(1, SeqCst);
            };
            const THREADS: u64 = 4;
            const EACH: u64 = 50;
            std::thread::scope(|s| {
                for t in 0..THREADS {
                    let (passes, given, pass) = (&passes, &given, &pass);
                    s.spawn(move || {
                        for i in 0..EACH {
                            given.fetch_add(1, SeqCst);
                            // (The cut goes on and off meanwhile.)
                            let waits = (t + i + round).is_multiple_of(4);
                            let one = if waits { Some(passes.wait()) } else { passes.or_leave_word() };
                            if let Some(one) = one {
                                look(passes, one, pass);
                            }
                        }
                    });
                }
            });
            assert_eq!(given.load(SeqCst), 0, "round {round}: work was forgotten");
            assert_eq!(ran.load(SeqCst), THREADS * EACH);
        }
    }
}
