//! CGBJ C3DROPIT (cut `quick`, docs/topics/dropit-ports.md "What is in"): the copies of a layer that
//! ended ([`super::Layer`]) are let go by a thread of their own.
//!
//! A layer is often the last to hold copies the views stopped reading, some thousand at once after a
//! jump, and the last hold frees the copy's buffer in the graphics kernel. Whoever dropped the layer
//! paid for all of them in one piece: the heap pass at the layers' making one, with a submission
//! standing for it (c3dropit2: asks of 191-224 ms, 61-67 ms of them processor time, about a second
//! after each jump; 18-122 ms along the route without the slabs).
//!
//! The thread keeps normal priority (docs/topics/card-memory.md "Thread priorities": what frees
//! memory is not lowered) and rests after every [`BITE`] buffers it freed, so that a thread that
//! makes one gets its turn in the kernel. A copy goes later than it did (6,525 holds waited once
//! at a jump and were gone within 5 s: c3dropit3), which nothing counts on: no list and no view names it then.

use std::collections::VecDeque;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, Condvar, Mutex, OnceLock};
use std::time::{Duration, Instant};

use crate::shadow::Shadow;

/// Copies freed in one go before the thread rests for [`REST`].
const BITE: u64 = 16;
const REST: Duration = Duration::from_millis(1);

/// The holds handed over and not yet let go; `handed` and `done` count holds since the start, for
/// the line's check.
struct State {
    queue: VecDeque<Vec<Arc<Shadow>>>,
    waiting: u64,
    handed: u64,
    done: u64,
}

static STATE: Mutex<State> = Mutex::new(State { queue: VecDeque::new(), waiting: 0, handed: 0, done: 0 });
static CALL: Condvar = Condvar::new();
/// Since the last line: copies freed (the thread's was the last hold), the microseconds of that,
/// the longest one.
static FREED: [AtomicU64; 3] = [const { AtomicU64::new(0) }; 3];

fn state() -> std::sync::MutexGuard<'static, State> {
    STATE.lock().unwrap_or_else(|e| e.into_inner())
}

/// Lets go of `copies` on the thread (here if there is none).
pub(crate) fn let_go(copies: Vec<Arc<Shadow>>) {
    static STARTED: OnceLock<bool> = OnceLock::new();
    if copies.is_empty() {
        return;
    }
    let started = *STARTED.get_or_init(|| match std::thread::Builder::new().name("larp-held-go".into()).spawn(run) {
        Ok(_) => true,
        Err(e) => {
            tracing::warn!(error = %e, "held copies: no thread to let them go, they go where their layer ends");
            false
        }
    });
    if !started {
        return;
    }
    let n = copies.len() as u64;
    let mut s = state();
    s.queue.push_back(copies);
    s.waiting += n;
    s.handed += n;
    drop(s);
    CALL.notify_one();
}

fn run() {
    let mut bite = 0;
    loop {
        let copies = {
            let mut s = state();
            loop {
                if let Some(copies) = s.queue.pop_front() {
                    break copies;
                }
                s = CALL.wait(s).unwrap_or_else(|e| e.into_inner());
            }
        };
        let n = copies.len() as u64;
        for copy in copies {
            // (Most are held elsewhere, by the layer that took this one's place.)
            let Some(last) = Arc::into_inner(copy) else { continue };
            let t0 = Instant::now();
            drop(last);
            let us = t0.elapsed().as_micros() as u64;
            FREED[0].fetch_add(1, Relaxed);
            FREED[1].fetch_add(us, Relaxed);
            FREED[2].fetch_max(us, Relaxed);
            bite += 1;
            if bite == BITE {
                bite = 0;
                std::thread::sleep(REST);
            }
        }
        let mut s = state();
        s.waiting -= n;
        s.done += n;
    }
}

/// The line's part, of `frames` frames: copies freed and the thread's time for them a frame, the
/// longest one, the holds waiting now; and whether the holds add up.
pub(crate) fn line(frames: f64) -> (String, bool) {
    let [freed, us, top] = FREED.each_ref().map(|s| s.swap(0, Relaxed) as f64);
    let (waiting, ok) = {
        let s = state();
        (s.waiting, s.handed == s.done + s.waiting)
    };
    (format!("freed={:.2} free_ms={:.3} free_top_ms={:.2} free_waiting={waiting}", freed / frames, us / 1e3 / frames, top / 1e3), ok)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A layer that ends lets its copies go on the thread: one held elsewhere stays, the others are
    /// freed soon, and the holds add up.
    #[test]
    fn a_layer_that_ends_frees_its_copies_on_the_thread() {
        let card = crate::ported::testcard::Card::new();
        let (buffer, _, _) = card.shared(1 << 16);
        let copies: Vec<_> =
            (0..100u64).map(|i| Arc::new(Shadow::pieces(buffer.clone(), 0x10_0000 * (i + 1), 0x1_0000))).collect();
        let kept = copies[7].clone();
        let weak: Vec<_> = copies.iter().map(Arc::downgrade).collect();
        drop(super::super::Layer::of(copies));
        let until = Instant::now() + Duration::from_secs(10);
        while weak.iter().filter(|w| w.strong_count() > 0).count() > 1 && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(1));
        }
        let left: Vec<usize> = (0..100).filter(|&i| weak[i].strong_count() > 0).collect();
        assert_eq!(left, [7]);
        assert!(Arc::strong_count(&kept) == 1 && line(1.0).1);
    }
}
