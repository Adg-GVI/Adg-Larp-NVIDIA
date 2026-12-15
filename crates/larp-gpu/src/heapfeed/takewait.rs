//! CGBJ C3DROPIT, cut `lean` (`crate::sixty::CUT_LEAN`): a send that waits
//! for other threads' bytes (the feed's copies made with its lock let go,
//! the writes in place of `super::place`) spins 64 times and then sleeps
//! until the last is made, instead of yielding in a loop. On Windows a yield
//! gives the processor only to a thread ready on the same one, so the
//! submitting thread could go on yielding while the title thread that holds
//! the bytes waits for a processor elsewhere.
//!
//! After `LARP_HEAPFEED_WAIT=block` of DropItLikeItsHot, which took it from
//! LarpCeption (by larpalpatin, c884a22; both GPL-3.0-or-later).
//! docs/topics/dropit-ports.md "Second: processor time off a full
//! processor".

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Condvar, Mutex};
use std::time::Duration;

/// Threads asleep in [`until`], or about to look again and sleep.
static WAITERS: AtomicU64 = AtomicU64::new(0);
static LOCK: Mutex<()> = Mutex::new(());
static WOKEN: Condvar = Condvar::new();

/// Waits that slept, since the last line.
static SLEPT: AtomicU64 = AtomicU64::new(0);

pub(super) fn take_slept() -> u64 {
    SLEPT.swap(0, Ordering::Relaxed)
}

/// Something a wait may be for was done, its word changed `SeqCst` just
/// before: the sleepers look again (one load where there are none, as always
/// without the cut).
pub(super) fn wake() {
    // With the count in [`asleep`], both SeqCst: the sleeper sees the word
    // or this sees the sleeper.
    if WAITERS.load(Ordering::SeqCst) != 0 {
        let _held = LOCK.lock().unwrap_or_else(|e| e.into_inner());
        WOKEN.notify_all();
    }
}

/// Until `done` (which reads its words `SeqCst`): a short spin, then yields,
/// or with the cut asleep until [`wake`].
pub(super) fn until(done: impl Fn() -> bool) {
    for _ in 0..64 {
        if done() {
            return;
        }
        std::hint::spin_loop();
    }
    if crate::sixty::cut(crate::sixty::CUT_LEAN) {
        asleep(done);
        return;
    }
    while !done() {
        std::thread::yield_now();
    }
}

fn asleep(done: impl Fn() -> bool) {
    SLEPT.fetch_add(1, Ordering::Relaxed);
    WAITERS.fetch_add(1, Ordering::SeqCst);
    let mut held = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    while !done() {
        // (Bounded, so that a wake missed costs no more than this.)
        held = WOKEN.wait_timeout(held, Duration::from_millis(2)).unwrap_or_else(|e| e.into_inner()).0;
    }
    drop(held);
    WAITERS.fetch_sub(1, Ordering::SeqCst);
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    #[test]
    fn a_sleeper_wakes_when_the_last_copy_is_made() {
        let left = Arc::new(AtomicU64::new(0));
        for round in 0..200u64 {
            let n = 1 + round % 7;
            left.fetch_add(n, Ordering::SeqCst);
            let workers: Vec<_> = (0..n)
                .map(|k| {
                    let left = left.clone();
                    std::thread::spawn(move || {
                        if (round + k) % 3 == 0 {
                            std::thread::sleep(Duration::from_micros(200));
                        }
                        left.fetch_sub(1, Ordering::SeqCst);
                        wake();
                    })
                })
                .collect();
            asleep(|| left.load(Ordering::SeqCst) == 0);
            assert_eq!(left.load(Ordering::SeqCst), 0, "round {round}");
            workers.into_iter().for_each(|w| w.join().unwrap());
        }
    }
}
