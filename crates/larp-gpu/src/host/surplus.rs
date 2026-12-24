// CGBJ C3V9. SPDX-License-Identifier: GPL-3.0-or-later
//! The scratch chunks the pool has no room for (cut `surplus`, docs/topics/v9-ports.md), after vodka 0.9's `Surplus`
//! and its release thread (`crates/larp-gpu/src/host.rs`), GPL-3.0-or-later, written anew for our pool.
//!
//! A list gives its chunks back when it is reset, and past [`super::SPARE_MOST`] each was freed by the thread that gave
//! it: a buffer's end runs under a lock of the driver's that every making of a buffer on another thread takes too, so
//! a recording thread that made one waited for the one that freed one (vodka's capture: 64.8 ms in one free, six
//! recording threads 36 ms each behind it). Here what the pool turns away is parked, as much as the pool holds
//! again. Who finds the pool empty takes a parked chunk before it makes one, which ends the making and freeing while
//! heavy frames last. What nobody took for [`GRACE`] frames is freed on a thread of its own.
//!
//! The line `c3v9 surplus:` counts the makings and freeings with their times in either state, so a run shows whether
//! they are what our long frames wait for.

use std::collections::VecDeque;
use std::sync::atomic::Ordering::Relaxed;
use std::sync::mpsc::{Sender, channel};
use std::sync::{Mutex, MutexGuard, OnceLock};
use std::time::Instant;

use super::{Chunk, SPARE_MOST};
use crate::v09::{N, Top, add, top};

/// Frames a chunk waits for a taker.
const GRACE: u64 = 90;

/// Parked things with their bytes and the frame they came, oldest first.
struct Parked<T> {
    kept: VecDeque<(T, u64, u64)>,
    bytes: u64,
}

impl<T> Parked<T> {
    const fn new() -> Self {
        Parked { kept: VecDeque::new(), bytes: 0 }
    }

    /// Parks `thing` of `size` bytes, unless that takes the parked bytes past `most`: then it comes back.
    fn park(&mut self, thing: T, size: u64, frame: u64, most: u64) -> Option<T> {
        if self.bytes + size > most {
            return Some(thing);
        }
        self.bytes += size;
        // (Threads read the frame before they have the lock: never older than the one before, so the order holds.)
        let frame = self.kept.back().map_or(frame, |k| k.2.max(frame));
        self.kept.push_back((thing, size, frame));
        None
    }

    /// The thing of `size` bytes parked last.
    fn take(&mut self, size: u64) -> Option<T> {
        let at = self.kept.iter().rposition(|k| k.1 == size)?;
        let (thing, size, _) = self.kept.remove(at)?;
        self.bytes -= size;
        Some(thing)
    }

    /// Those parked `grace` frames before `frame` or earlier.
    fn leave(&mut self, frame: u64, grace: u64) -> Vec<(T, u64)> {
        let n = self.kept.iter().take_while(|k| frame.saturating_sub(k.2) >= grace).count();
        let gone: Vec<_> = self.kept.drain(..n).collect();
        self.bytes -= gone.iter().map(|k| k.1).sum::<u64>();
        gone.into_iter().map(|k| (k.0, k.1)).collect()
    }
}

static PARKED: Mutex<Parked<Chunk>> = Mutex::new(Parked::new());

fn parked() -> MutexGuard<'static, Parked<Chunk>> {
    PARKED.lock().unwrap_or_else(|e| e.into_inner())
}

fn on() -> bool {
    crate::sixty::cut(crate::sixty::CUT_SURPLUS)
}

/// Chunks parked now, and their bytes.
pub(crate) fn now() -> (u64, u64) {
    let p = parked();
    (p.kept.len() as u64, p.bytes)
}

/// A parked chunk of `size` bytes. (Those parked before the cut went off are still used up.)
pub(super) fn take(size: u64) -> Option<Chunk> {
    let chunk = parked().take(size)?;
    super::ALIVE[3].fetch_sub(1, Relaxed);
    super::ALIVE[4].fetch_sub(size, Relaxed);
    add(N::ChunksTaken, 1);
    Some(chunk)
}

/// What the pool turned away: parked, or freed here as without the cut; and what waited too long goes.
pub(super) fn turned_away(chunks: Vec<(Chunk, u64)>) -> Vec<(Chunk, u64)> {
    let frame = crate::frame::current();
    let mut over = Vec::new();
    let gone = {
        let mut p = parked();
        for (chunk, size) in chunks {
            match if on() { p.park(chunk, size, frame, SPARE_MOST) } else { Some(chunk) } {
                Some(chunk) => over.push((chunk, size)),
                None => {
                    super::ALIVE[3].fetch_add(1, Relaxed);
                    super::ALIVE[4].fetch_add(size, Relaxed);
                    add(N::ChunksParked, 1);
                }
            }
        }
        p.leave(frame, if on() { GRACE } else { 0 })
    };
    if !gone.is_empty() {
        super::ALIVE[3].fetch_sub(gone.len() as u64, Relaxed);
        super::ALIVE[4].fetch_sub(gone.iter().map(|c| c.1).sum(), Relaxed);
        add(N::ChunksGone, gone.len() as u64);
        release(gone);
    }
    over
}

/// Frees `chunks` on the release thread (here if there is none).
fn release(chunks: Vec<(Chunk, u64)>) {
    static TO: OnceLock<Option<Sender<Vec<(Chunk, u64)>>>> = OnceLock::new();
    let to = TO.get_or_init(|| {
        let (to, from) = channel::<Vec<(Chunk, u64)>>();
        let run = move || from.into_iter().flatten().for_each(|(chunk, size)| free_as(chunk, size, true));
        std::thread::Builder::new().name("larp-chunks-go".into()).spawn(run).ok().map(|_| to)
    });
    let here = match to {
        Some(to) => to.send(chunks).err().map(|e| e.0),
        None => Some(chunks),
    };
    here.into_iter().flatten().for_each(|(chunk, size)| free(chunk, size));
}

/// Frees one chunk of `size` bytes on the thread that gave it, timed.
pub(super) fn free(chunk: Chunk, size: u64) {
    free_as(chunk, size, false);
}

/// As [`free`]; on the release thread (`away`) its time counts apart, as no list waits for it.
fn free_as(chunk: Chunk, size: u64, away: bool) {
    let began = Instant::now();
    drop(chunk);
    super::ALIVE[1].fetch_sub(1, Relaxed);
    super::ALIVE[2].fetch_sub(size, Relaxed);
    let ns = began.elapsed().as_nanos() as u64;
    if away {
        add(N::ChunkGoneNs, ns);
        top(Top::ChunkGone, ns);
    } else {
        add(N::ChunksFreed, 1);
        add(N::ChunkFreeNs, ns);
        top(Top::ChunkFree, ns);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn c3v9_parked_things_are_taken_by_size_and_leave_by_age() {
        let mut p = Parked::new();
        assert_eq!(p.park("a", 4, 10, 10), None);
        assert_eq!(p.park("b", 2, 9, 10), None);
        assert_eq!(p.park("c", 4, 12, 10), None);
        // No room: it comes back, and nothing is counted.
        assert_eq!(p.park("d", 1, 12, 10), Some("d"));
        assert_eq!(p.bytes, 10);
        // The newest of the size; none of another.
        assert_eq!(p.take(4), Some("c"));
        assert_eq!(p.take(3), None);
        assert_eq!(p.bytes, 6);
        // `b` came with an older frame than `a`: it leaves no sooner than `a`.
        assert_eq!(p.leave(99, 90), []);
        assert_eq!(p.leave(100, 90), [("a", 4), ("b", 2)]);
        assert_eq!((p.bytes, p.kept.len()), (0, 0));
        assert_eq!(p.leave(1000, 0), []);
    }

    /// Whatever comes, is taken and leaves, the bytes are those of what is parked, and never past the bound.
    #[test]
    fn c3v9_parked_bytes_are_what_is_parked() {
        let mut rng = 0x9E37_79B9_u64;
        let mut next = |n: u64| {
            rng ^= rng << 13;
            rng ^= rng >> 7;
            rng ^= rng << 17;
            rng % n
        };
        let mut p = Parked::new();
        let (mut came, mut went, mut frame) = (0u64, 0u64, 0u64);
        for i in 0..50_000u64 {
            match next(4) {
                0 | 1 => came += u64::from(p.park(i, 1 << next(5), frame + next(3), 200).is_none()),
                2 => went += u64::from(p.take(1 << next(5)).is_some()),
                _ => went += p.leave(frame, 20).len() as u64,
            }
            frame += next(2);
            assert_eq!(p.bytes, p.kept.iter().map(|k| k.1).sum::<u64>());
            assert!(p.bytes <= 200);
            assert_eq!(came, went + p.kept.len() as u64);
        }
        assert!(went > 1000);
    }
}
