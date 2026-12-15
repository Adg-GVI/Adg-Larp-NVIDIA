//! CGBJ C3DROPIT: one making at a time of memory many threads find used up
//! at once (docs/topics/dropit-ports.md "Third: long frames while the city
//! streams in").
//!
//! Upload memory is cut from an arena (`crate::texevents`, `crate::pieces`),
//! the arena from a heap (`crate::heaps`). Where one was full, every thread
//! that met it made a new one with no lock held, and all but one let theirs
//! go at once. After a jump 14 heaps of 128 MiB were made in one go, 9.8 s of
//! the threads' time together, in the second in which one frame took 1537 ms
//! (c3dropit3). By the code the askers are the streaming threads and the
//! title's unmap, each with a 32 MiB arena, four of them to a heap; the run's
//! line named neither.
//!
//! Here the first makes it ([`Gate::turn`]); the others wait for that one
//! and look again. Nothing is held while a thread waits but what its callers
//! hold, and a maker needs none of that: it calls the driver and takes the
//! table's own lock.
//!
//! A maker runs at normal priority ([`AtNormal`]) until those that wait are
//! told: a thread the job cut lowered may not get a processor for long on a
//! busy PC. Never above normal.

use std::cell::Cell;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::{Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use windows::Win32::System::Threading::{
    GetCurrentThread, GetCurrentThreadId, GetThreadPriority, SetThreadPriority, THREAD_PRIORITY, THREAD_PRIORITY_NORMAL,
};

/// One thing made by one thread at a time.
pub(crate) struct Gate {
    making: Mutex<bool>,
    ended: Condvar,
    /// Since the last [`Gate::counts`]: makings, waits, the waits'
    /// microseconds, the longest of them.
    counts: [AtomicU64; 4],
}

/// This thread's making, over when dropped (what it made stored, or not
/// made): the others look again.
pub(crate) struct Making<'a> {
    gate: &'a Gate,
    /// (Goes after the others are told.)
    _normal: AtNormal,
}

impl Gate {
    pub(crate) const fn new() -> Gate {
        Gate { making: Mutex::new(false), ended: Condvar::new(), counts: [const { AtomicU64::new(0) }; 4] }
    }

    fn lock(&self) -> MutexGuard<'_, bool> {
        self.making.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// The calling thread's turn to make it. `None`: another thread's making
    /// was under way and has ended. Either way the caller looks again before
    /// it makes anything: one may have ended just before the turn.
    pub(crate) fn turn(&self) -> Option<Making<'_>> {
        let mut making = self.lock();
        if !*making {
            *making = true;
            drop(making);
            return Some(Making { gate: self, _normal: AtNormal::new() });
        }
        let began = Instant::now();
        while *making {
            making = self.ended.wait(making).unwrap_or_else(|e| e.into_inner());
        }
        drop(making);
        let us = began.elapsed().as_micros() as u64;
        self.counts[1].fetch_add(1, Relaxed);
        self.counts[2].fetch_add(us, Relaxed);
        self.counts[3].fetch_max(us, Relaxed);
        None
    }

    /// `look` until it finds what it wants; what it lacks is made by `make`,
    /// one thread at a time, and handed to `put`, which looks with it. `look`
    /// says whether what it lacks is shared (`true`: one making serves the
    /// others too). `None`: it could not be made.
    pub(crate) fn find<R, W, M>(
        &self,
        mut look: impl FnMut() -> Result<R, (W, bool)>,
        make: impl FnOnce(W) -> Option<M>,
        put: impl FnOnce(M) -> Option<R>,
    ) -> Option<R> {
        let mut turn = None;
        let want = loop {
            match look() {
                Ok(found) => return Some(found),
                Err((want, shared)) if !shared || turn.is_some() => break want,
                Err(_) => turn = self.turn(),
            }
        };
        if turn.is_some() {
            self.counts[0].fetch_add(1, Relaxed);
        }
        put(make(want)?)
    }

    /// [`Gate::counts`] since the last call.
    pub(crate) fn counts(&self) -> [u64; 4] {
        self.counts.each_ref().map(|c| c.swap(0, Relaxed))
    }
}

impl Drop for Making<'_> {
    fn drop(&mut self) {
        *self.gate.lock() = false;
        self.gate.ended.notify_all();
    }
}

/// The threads an [`AtNormal`] holds at normal now: the keeper of the job
/// workers' priorities leaves them alone (`crate::sixty`).
static HELD: Mutex<Vec<u32>> = Mutex::new(Vec::new());

fn held() -> MutexGuard<'static, Vec<u32>> {
    HELD.lock().unwrap_or_else(|e| e.into_inner())
}

/// Whether thread `id` is at normal for a making now.
pub(crate) fn at_normal(id: u32) -> bool {
    held().contains(&id)
}

/// The calling thread at normal priority for a while, if it is lower.
pub(crate) struct AtNormal(Option<i32>);

thread_local! {
    /// This thread is at normal already (a making inside another's).
    static INSIDE: Cell<bool> = const { Cell::new(false) };
}

impl AtNormal {
    pub(crate) fn new() -> AtNormal {
        if INSIDE.get() {
            return AtNormal(None);
        }
        // (Named before it is read: the keeper then changes nothing between.)
        // SAFETY: our own thread.
        let id = unsafe { GetCurrentThreadId() };
        held().push(id);
        // SAFETY: our own thread.
        let had = unsafe { GetThreadPriority(GetCurrentThread()) };
        // SAFETY: our own thread, at most to normal.
        if had < THREAD_PRIORITY_NORMAL.0 && unsafe { SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_NORMAL) }.is_ok() {
            INSIDE.set(true);
            return AtNormal(Some(had));
        }
        held().retain(|&t| t != id);
        AtNormal(None)
    }
}

impl Drop for AtNormal {
    fn drop(&mut self) {
        let Some(had) = self.0 else { return };
        INSIDE.set(false);
        // SAFETY: our own thread, back to what it had.
        let id = unsafe {
            let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY(had));
            GetCurrentThreadId()
        };
        held().retain(|&t| t != id);
    }
}

/// A wait's figures for a line: how many, their milliseconds, the longest.
pub(crate) fn waits_text(waits: u64, us: u64, top: u64) -> String {
    let ms = |us: u64| Duration::from_micros(us).as_secs_f64() * 1e3;
    format!("{waits}/{:.1}ms/top{:.1}", ms(us), ms(top))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Barrier;
    use std::sync::atomic::AtomicUsize;

    /// 14 threads that cut from a full arena at once, four cuts to an arena:
    /// four arenas are made, one after another, none of them for nothing,
    /// and each thread has a cut of its own.
    #[test]
    fn threads_that_find_it_used_up_share_the_makings() {
        let (gate, start, makings) = (Gate::new(), Barrier::new(14), AtomicUsize::new(0));
        // The arena: its number and the cuts left in it.
        let arena = Mutex::new((0usize, 0usize));
        let cut = |left: &mut (usize, usize)| {
            left.1 = left.1.checked_sub(1)?;
            Some((left.0, left.1))
        };
        let mut got: Vec<_> = std::thread::scope(|s| {
            let threads: Vec<_> = (0..14)
                .map(|_| {
                    s.spawn(|| {
                        start.wait();
                        gate.find(
                            || cut(&mut arena.lock().expect("arena")).ok_or(((), true)),
                            |()| {
                                std::thread::sleep(Duration::from_millis(10));
                                Some(makings.fetch_add(1, Relaxed) + 1)
                            },
                            |made| {
                                let mut a = arena.lock().expect("arena");
                                assert_eq!(a.1, 0, "a making for nothing");
                                *a = (made, 4);
                                cut(&mut a)
                            },
                        )
                    })
                })
                .collect();
            threads.into_iter().map(|t| t.join().expect("a cut").expect("made")).collect()
        });
        assert_eq!(makings.load(Relaxed), 4);
        got.sort_unstable();
        got.dedup();
        assert_eq!(got.len(), 14);
        assert_eq!(gate.counts()[0], 4);
    }

    /// What cannot be made leaves nobody waiting, what is not shared waits
    /// for nobody, and a maker that panics ends its making.
    #[test]
    fn every_making_ends() {
        let gate = Gate::new();
        let fails = || gate.find(|| Err::<(), _>(((), true)), |()| None::<()>, |()| Some(()));
        std::thread::scope(|s| {
            for t in (0..4).map(|_| s.spawn(fails)).collect::<Vec<_>>() {
                assert_eq!(t.join().expect("joined"), None);
            }
        });
        let held = gate.turn().expect("free");
        assert_eq!(gate.find(|| Err::<u32, _>(((), false)), |()| Some(5), Some), Some(5));
        drop(held);
        let panics = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            gate.find(|| Err::<(), _>(((), true)), |()| -> Option<()> { panic!("a test's maker") }, Some)
        }));
        assert!(panics.is_err() && gate.turn().is_some());
    }

    /// A lowered thread makes at normal priority, is named while it does,
    /// and has its own back after; a making inside a making changes nothing.
    #[test]
    fn a_lowered_maker_is_at_normal_while_it_makes() {
        std::thread::spawn(|| {
            // SAFETY: our own thread.
            let now = || unsafe { GetThreadPriority(GetCurrentThread()) };
            // SAFETY: a plain query.
            let id = unsafe { GetCurrentThreadId() };
            crate::copyline::below_normal();
            let low = now();
            assert!(low < 0 && !at_normal(id));
            let outer = AtNormal::new();
            drop(AtNormal::new());
            assert!(now() == 0 && at_normal(id));
            drop(outer);
            assert!(now() == low && !at_normal(id));
        })
        .join()
        .expect("the thread");
    }
}
