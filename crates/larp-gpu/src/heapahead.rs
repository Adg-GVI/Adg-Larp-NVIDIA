//! The next heap of placed buffers made before a take finds none (cut
//! `ahead`, `crate::sixty::CUT_AHEAD`; `crate::heaps`).
//!
//! The idea is the cnf-extras public package's (`LARP_HEAP_AHEAD` in its
//! `crates/larp-gpu/src/heaps.rs`; GPL-3.0-or-later, as this workspace);
//! docs/topics/dropit-ports.md "Third: long frames while the city streams in".
//! The rules are ours: theirs kept spares and every upload heap, and held
//! 100 to 120 MB more each minute at one time.
//!
//! A heap is 128 MiB of one call into the graphics kernel, made by whichever
//! thread's buffer finds no room. With the cut, a take that leaves its kind
//! with no free piece as long as the longest a buffer may ask for ([`low`]) has
//! a worker below normal priority make the next one ([`ask`]). (The free bytes
//! say little: in the test's model most heaps were made for long pieces while
//! a third of a heap and more was free in short ones.)
//!
//! **What it can hold more than without**: one empty heap a kind, which is
//! what the kind may keep as its spare anyway.
//! - A take uses the fullest heap with room (`Pool::cut`), and an empty one
//!   is the least full: it is cut only where no other has room, which is
//!   where a heap would be made without the cut. So the heaps in use are
//!   those there would be without it.
//! - At most one is empty at any time: one is asked for, and put in the
//!   table, only while none is, and a heap that empties while another is
//!   empty is released (`Pool::back`), as without the cut.
//!
//! On the card one is made only while the card's use stays under the layer's
//! target with it (`crate::cardmem::may_grow`). A take that finds no room
//! while the worker is at it waits for that heap, which is made at normal
//! priority (`crate::heaps` "One making a kind at a time").

use std::sync::OnceLock;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::mpsc::{Sender, channel};

use crate::heaps::{Kind, Pool};

/// A kind's heaps are asked for at most once in this long (ms): where the
/// card may not grow, and where heaps come and go.
const EVERY: u64 = 200;

/// Whether the kind's next heap is to be made now: the longest piece a
/// buffer is cut from would find no room (so no heap of it is empty).
pub(crate) fn low<H>(pool: &Pool<H>) -> bool {
    !pool.fits(crate::heaps::MOST)
}

/// Asks the worker for the next heap of `kind` (under the table's lock;
/// returns at once). Whether it was asked: the worker then answers with
/// `crate::heaps::make_ahead`.
pub(crate) fn ask(kind: Kind) -> bool {
    static ASKED: [AtomicU64; 4] = [const { AtomicU64::new(0) }; 4];
    static WORKER: OnceLock<Option<Sender<Kind>>> = OnceLock::new();
    let now = crate::host::now_ms() + EVERY;
    if now < ASKED[kind as usize].load(Relaxed) + EVERY {
        return false;
    }
    ASKED[kind as usize].store(now, Relaxed);
    let worker = WORKER.get_or_init(|| {
        let (to, asked) = channel::<Kind>();
        let worker = move || {
            crate::copyline::below_normal();
            for kind in asked {
                if let Some(host) = crate::host::host() {
                    crate::heaps::make_ahead(&host.device, kind);
                }
            }
        };
        match std::thread::Builder::new().name("larp-heap-ahead".into()).spawn(worker) {
            Ok(_) => Some(to),
            Err(e) => {
                tracing::warn!(error = %e, "heaps of placed buffers: no thread to make them ahead, they are made as needed");
                None
            }
        }
    });
    worker.as_ref().is_some_and(|to| to.send(kind).is_ok())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::heaps::{HEAP, MOST, STEP};

    /// One kind's heaps as `crate::heaps` `take` and `put_back` run them,
    /// with heaps made ahead or not; a heap asked for comes some takes later.
    struct Run {
        pool: Pool<u32>,
        ahead: bool,
        comes: Option<u32>,
        /// Heaps made by a take, and ahead.
        made: [u32; 2],
    }

    impl Run {
        fn new(ahead: bool) -> Run {
            Run { pool: Pool::new(), ahead, comes: None, made: [0; 2] }
        }

        fn take(&mut self, len: u64) -> (usize, u64) {
            if let Some(after) = self.comes.as_mut() {
                *after -= 1;
                if *after == 0 {
                    self.comes = None;
                    if !self.pool.room().1 {
                        self.pool.install(1, 0);
                        self.made[1] += 1;
                    }
                }
            }
            if let Some((_, heap, at)) = self.pool.cut(len) {
                if self.ahead && self.comes.is_none() && low(&self.pool) {
                    self.comes = Some(3);
                }
                return (heap, at);
            }
            self.made[0] += 1;
            (self.pool.install(0, len), 0)
        }
    }

    /// 40,000 takes and returns of random sizes, the load rising and falling
    /// four times: with heaps made ahead the kind never holds more than one
    /// empty, stays within two heaps of what it holds without, does not grow
    /// from one swing to the next, and goes back to one heap at the end;
    /// most heaps are then made ahead.
    #[test]
    fn heaps_made_ahead_hold_one_spare_and_never_grow() {
        let mut seed: u64 = 0x2545_f491_4f6c_dd1d;
        let mut next = |m: u64| {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (seed >> 33) % m
        };
        let mut runs = [Run::new(false), Run::new(true)];
        let mut held: Vec<(u64, [(usize, u64); 2])> = Vec::new();
        let mut peaks = [[0usize; 2]; 4];
        for step in 0..40_000u64 {
            let swing = (step / 10_000) as usize;
            // Up for the first half of a swing, down for the second.
            let up = step % 10_000 < 5_000;
            if held.is_empty() || next(100) < if up { 55 } else { 45 } {
                let most = if next(10) == 0 { MOST / STEP } else { 32 };
                let len = STEP * (1 + next(most));
                let at = [runs[0].take(len), runs[1].take(len)];
                held.push((len, at));
            } else {
                let (len, at) = held.swap_remove(next(held.len() as u64) as usize);
                for (run, (heap, at)) in runs.iter_mut().zip(at) {
                    run.pool.back(heap, at, len);
                }
            }
            let used: u64 = held.iter().map(|h| h.0).sum();
            for (i, run) in runs.iter().enumerate() {
                let (free, _) = run.pool.room();
                assert_eq!(free + used, run.pool.held() as u64 * HEAP, "every byte is free or held");
                assert!(run.pool.empties() <= 1, "step {step}: one spare");
                peaks[swing][i] = peaks[swing][i].max(run.pool.held());
            }
            assert!(runs[1].pool.held() <= runs[0].pool.held() + 2, "step {step}");
        }
        for swing in peaks {
            assert!(swing[1] <= swing[0] + 1, "{peaks:?}");
        }
        for (len, at) in held {
            for (run, (heap, at)) in runs.iter_mut().zip(at) {
                run.pool.back(heap, at, len);
            }
        }
        assert_eq!(runs[1].pool.held(), 1);
        let [asked, ahead] = runs[1].made;
        assert!(runs[0].made[0] > 4, "the load made heaps: {:?}", runs[0].made);
        assert!(ahead > asked, "made ahead {ahead}, by a take {asked}");
    }
}
