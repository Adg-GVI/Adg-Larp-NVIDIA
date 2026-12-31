//! A title buffer's host copy made when a view of it is written, not at its
//! first fetch (cut `ahead`, `crate::sixty::CUT_AHEAD`).
//!
//! Ported from the cnf-extras public package's `crates/larp-gpu/src/bufahead.rs`
//! (`LARP_BUFFER_AHEAD`; GPL-3.0-or-later, as this workspace);
//! docs/topics/dropit-ports.md "Third: long frames while the city streams in".
//!
//! The title writes a buffer view's record before it draws with it (the
//! reference measured 5 ms or more ahead for 98.9 % of the slow fetches),
//! and that write leaves the host view for the draw
//! (`crate::descriptor::host` `make_from`). Here the write also hands the
//! buffer's range ([`view_written`]) to one worker below normal priority,
//! which makes the copy the draw's fetch would (`crate::shadow::ahead`) and
//! keeps it here ([`Ready`]). The fetch that would make one takes it
//! ([`hand_out`]).
//!
//! **Never let go once used.** The copy of memory the GPU owns is the only
//! holder of what the card writes there. A copy made ahead is out of this
//! table, for good, the moment an ask gets it, and only what is in it is let
//! go: both under its one lock. The title buffer's table gets the copy from
//! that ask, as one the ask had made. So no list, view or submission ever
//! named a copy let go here ([`Ready::old`] looks even so, and the line's
//! check says where it was not so).
//!
//! **Same bytes.** Only the making moves. The first upload is the first
//! use's, as without the cut, so what the title writes between the view and
//! the draw is in it; a mirrored copy is brought up to date at each use
//! anyway. Windows outside registered buffers, the fed heap, readback
//! objects and buffers of the alias pool are left to their first use.
//!
//! **Bounds** (the reference's): a frame's makings at most [`FRAME_BYTES`]
//! and [`FRAME_COPIES`]; none while [`WAITING_BYTES`] made ahead lie here.
//! One nothing used in [`AGE_FRAMES`] frames is let go (the reference, which
//! has its copies in the title buffers' table at once, keeps them there).
//!
//! **No one waits for the worker**, which a full processor may leave off its
//! cores while it holds a lock. It makes copies with no lock held, takes the
//! title buffers' table for a look only (never to write it), and the locks
//! here for a few entries; a title or recording thread that finds one of
//! these taken goes on without it ([`quick`]): the range is left to its draw,
//! the copy is made by its ask.

use std::collections::{BTreeMap, VecDeque};
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, OnceLock, TryLockError};
use std::time::{Duration, Instant};

use crate::descriptor::View;
use crate::shadow::Shadow;
use crate::shadow::ahead::Wanted;

const FRAME_BYTES: u64 = 32 << 20;
const FRAME_COPIES: u64 = 32;
const WAITING_BYTES: u64 = 128 << 20;
const AGE_FRAMES: u64 = 300;
/// Time between two looks for copies nothing used.
const LOOK: Duration = Duration::from_millis(500);
/// Ranges waiting for the worker at most (more are left to their draw).
const QUEUED: usize = 4096;
/// A range seen again after this long is handed over again: its copy may
/// have gone, or the memory be another buffer's. In tenths of a second, as
/// `crate::host::moment` counts.
const AGAIN: u64 = 20;

/// The ranges handed over lately, by their hash: its upper 40 bits with the
/// tenth of a second. A range another took the place of is handed over
/// again, which costs a look in the table.
static LATELY: [AtomicU64; 1 << 14] = [const { AtomicU64::new(0) }; 1 << 14];
const TIME: u64 = (1 << 24) - 1;

static QUEUE: Mutex<VecDeque<(u64, u64)>> = Mutex::new(VecDeque::new());
static WAKE: Condvar = Condvar::new();

/// Ranges handed over, ranges left to their draw (the queue full or taken, or
/// a bound), and asks that found the table of copies taken.
static NOTED: AtomicU64 = AtomicU64::new(0);
static SKIPPED: AtomicU64 = AtomicU64::new(0);
static BUSY: AtomicU64 = AtomicU64::new(0);

/// `lock`, if it is free within a few tries.
pub(crate) fn quick<T>(lock: &Mutex<T>) -> Option<MutexGuard<'_, T>> {
    for _ in 0..100 {
        match lock.try_lock() {
            Ok(guard) => return Some(guard),
            Err(TryLockError::Poisoned(e)) => return Some(e.into_inner()),
            Err(TryLockError::WouldBlock) => std::hint::spin_loop(),
        }
    }
    None
}

/// The figures for the line (`crate::copyline`), since the start; `waiting`
/// now. Every copy made is used (an ask got it), unused (let go here) or
/// waiting.
#[derive(Clone, Copy, Default)]
pub(crate) struct Counts {
    pub(crate) noted: u64,
    pub(crate) skipped: u64,
    /// Asks that found the table of copies taken, and made their own.
    pub(crate) busy: u64,
    pub(crate) made: u64,
    pub(crate) bytes: u64,
    pub(crate) ns: u64,
    pub(crate) used: u64,
    pub(crate) unused: u64,
    pub(crate) waiting: u64,
    /// Copies something held though no ask had got them (a fault).
    pub(crate) named: u64,
}

/// A copy made ahead that no ask has got.
struct Waiting {
    wanted: Wanted,
    copy: Arc<Shadow>,
    frame: u64,
}

/// The copies made ahead that no ask has got, by title buffer (its start and
/// resource, as `crate::shadow`'s table), and what became of the others.
struct Ready {
    copies: BTreeMap<(u64, usize), Waiting>,
    bytes: u64,
    counts: Counts,
}

static READY: Mutex<Ready> = Mutex::new(Ready {
    copies: BTreeMap::new(),
    bytes: 0,
    counts: Counts { noted: 0, skipped: 0, busy: 0, made: 0, bytes: 0, ns: 0, used: 0, unused: 0, waiting: 0, named: 0 },
});

/// C3HUNT: the copies made ahead, for `crate::poolheld`.
#[cfg(feature = "monitors")]
pub(crate) fn pool_holds(finder: &mut crate::poolheld::Finder) {
    let Some(ready) = finder.lock("the copies made ahead", &READY) else { return };
    ready.copies.values().for_each(|w| finder.buffer(crate::poolheld::By::Other, &w.copy, || "made ahead".to_owned()));
}

fn table() -> MutexGuard<'static, Ready> {
    READY.lock().unwrap_or_else(|e| e.into_inner())
}

impl Ready {
    /// The copy of title buffer `key`, out of here.
    fn out(&mut self, key: (u64, usize)) -> Option<Waiting> {
        let gone = self.copies.remove(&key)?;
        self.bytes -= gone.wanted.size();
        Some(gone)
    }

    /// Those made [`AGE_FRAMES`] before `frame` and more (all, where not
    /// `keep`), out of here: for the caller to drop with the lock let go.
    /// Every ask gets its copy from here under that lock, so nothing else has
    /// one; one that something does hold stays, and is counted.
    fn old(&mut self, frame: u64, keep: bool) -> Vec<Waiting> {
        let old: Vec<(u64, usize)> = self
            .copies
            .iter()
            .filter(|(_, w)| !keep || frame.saturating_sub(w.frame) > AGE_FRAMES)
            .map(|(&key, _)| key)
            .collect();
        let mut named = 0;
        let mut gone = Vec::new();
        for key in old {
            if self.copies.get(&key).is_some_and(|w| Arc::strong_count(&w.copy) != 1) {
                named += 1;
            } else {
                gone.extend(self.out(key));
            }
        }
        self.counts.named = named;
        self.counts.unused += gone.len() as u64;
        gone
    }
}

pub(crate) fn counts() -> Counts {
    let t = table();
    Counts {
        noted: NOTED.load(Relaxed),
        skipped: SKIPPED.load(Relaxed),
        busy: BUSY.load(Relaxed),
        waiting: t.copies.len() as u64,
        ..t.counts
    }
}

/// Whether an ask looks here.
pub(crate) fn on() -> bool {
    #[cfg(test)]
    if TEST_ON.get() {
        return true;
    }
    crate::sixty::cut(crate::sixty::CUT_AHEAD)
}

#[cfg(test)]
thread_local! {
    static TEST_ON: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Tests: the cut on for the calling thread's asks, whatever the others'
/// tests set.
#[cfg(test)]
pub(crate) fn test_on(on: bool) {
    TEST_ON.set(on);
}

/// `copy`, made for `wanted` in frame `frame`, waits here for its ask.
pub(crate) fn put(wanted: Wanted, copy: Arc<Shadow>, frame: u64) {
    let (key, bytes) = (wanted.key(), wanted.size());
    let was = {
        let mut t = table();
        let was = t.out(key);
        t.counts.unused += u64::from(was.is_some());
        t.counts.made += 1;
        t.counts.bytes += bytes;
        t.bytes += bytes;
        t.copies.insert(key, Waiting { wanted, copy, frame });
        was
    };
    drop(was);
}

/// The copy made ahead for title buffer `key`, if `is` says it is the one the
/// ask would make: the ask's from now on, and no more known here. One that is
/// not (the buffer is another by now) goes.
pub(crate) fn hand_out(key: (u64, usize), is: impl FnOnce(&Wanted, &Shadow) -> bool) -> Option<Arc<Shadow>> {
    let Some(mut t) = quick(&READY) else {
        BUSY.fetch_add(1, Relaxed);
        return None;
    };
    let found = t.out(key)?;
    let fits = is(&found.wanted, &found.copy);
    *if fits { &mut t.counts.used } else { &mut t.counts.unused } += 1;
    drop(t);
    fits.then_some(found.copy)
}

/// Lets go what nothing used for long (`keep`: the cut is on; else all).
pub(crate) fn look(frame: u64, keep: bool) {
    let gone = table().old(frame, keep);
    // (No submission named them: dropped, not retired.)
    drop(gone);
}

/// Whether the range of hash `hash` is to be handed over at tenth `now`:
/// not if it was within [`AGAIN`].
fn first_lately(table: &[AtomicU64], hash: u64, now: u64) -> bool {
    let place = &table[hash as usize % table.len()];
    let now = now & TIME;
    let was = place.load(Relaxed);
    if was != 0 && was & !TIME == hash & !TIME && now.wrapping_sub(was) & TIME < AGAIN {
        return false;
    }
    place.store(hash & !TIME | now, Relaxed);
    true
}

/// A mix of a range's address and length, never 0 in its upper bits.
fn hash(address: u64, len: u64) -> u64 {
    let mut h = address ^ len.rotate_left(40);
    h = (h ^ (h >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    h = (h ^ (h >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    (h ^ (h >> 31)) | 1 << 63
}

/// The title wrote the record of buffer view `view`, whose host view is left
/// for its first draw (asked only with the cut on).
pub(crate) fn view_written(view: &View) {
    // The range the draw's making finds the copy by (`descriptor::host`
    // `make`).
    let range = match view {
        &View::Constant(address, size) => Some((address, u64::from(size))),
        _ => crate::descriptor::host::buffer_extent(view),
    };
    let Some((address, len)) = range.filter(|r| r.0 != 0 && r.1 != 0) else { return };
    if !first_lately(&LATELY, hash(address, len), crate::host::moment() & 0xffff_ffff) {
        return;
    }
    start();
    let Some(mut queue) = quick(&QUEUE).filter(|q| q.len() < QUEUED) else {
        SKIPPED.fetch_add(1, Relaxed);
        return;
    };
    NOTED.fetch_add(1, Relaxed);
    queue.push_back((address, len));
    let first = queue.len() == 1;
    drop(queue);
    if first {
        WAKE.notify_one();
    }
}

fn start() {
    static STARTED: OnceLock<()> = OnceLock::new();
    STARTED.get_or_init(|| {
        if let Err(e) = std::thread::Builder::new().name("larp-bufahead".into()).spawn(worker) {
            tracing::warn!(error = %e, "host copies: no thread to make them ahead, they are made at their first use");
        }
    });
}

/// What a frame may still make.
#[derive(Default)]
struct Bounds {
    frame: u64,
    bytes: u64,
    copies: u64,
}

impl Bounds {
    /// Whether a copy of `bytes` may be made in frame `frame`, with `waiting`
    /// bytes made ahead that no ask has got.
    fn may(&mut self, frame: u64, bytes: u64, waiting: u64) -> bool {
        if frame != self.frame {
            *self = Bounds { frame, bytes: 0, copies: 0 };
        }
        self.copies < FRAME_COPIES && self.bytes + bytes <= FRAME_BYTES && waiting + bytes <= WAITING_BYTES
    }

    fn made(&mut self, bytes: u64) {
        self.bytes += bytes;
        self.copies += 1;
    }
}

fn worker() {
    crate::copyline::below_normal();
    let mut bounds = Bounds::default();
    let mut looked = Instant::now();
    loop {
        let next = {
            let mut queue = QUEUE.lock().unwrap_or_else(|e| e.into_inner());
            if queue.is_empty() {
                queue = WAKE.wait_timeout(queue, LOOK).unwrap_or_else(|e| e.into_inner()).0;
            }
            queue.pop_front()
        };
        let frame = crate::frame::current();
        // (The cut may have gone off since: the draw makes its copy.)
        let on = on();
        if looked.elapsed() >= LOOK {
            looked = Instant::now();
            look(frame, on);
        }
        if let Some((address, len)) = next
            && on
        {
            make(address, len, frame, &mut bounds);
        }
    }
}

/// Makes the copy an ask for `[address, address + len)` would, if it would
/// make one and the bounds let it be made now.
fn make(address: u64, len: u64, frame: u64, bounds: &mut Bounds) {
    let Some(wanted) = crate::shadow::ahead::wanted(address, len) else { return };
    let waiting = {
        let mut t = table();
        // Made already, and looked at again: not old.
        if let Some(w) = t.copies.get_mut(&wanted.key())
            && w.wanted.same(&wanted)
        {
            w.frame = frame;
            return;
        }
        t.bytes
    };
    let bytes = wanted.size();
    if !bounds.may(frame, bytes, waiting) {
        SKIPPED.fetch_add(1, Relaxed);
        return;
    }
    let began = Instant::now();
    let Some(copy) = wanted.make() else { return };
    let ns = began.elapsed().as_nanos() as u64;
    bounds.made(bytes);
    // An ask may have made one meanwhile: this one goes (one made between
    // this look and the next line leaves it to its age).
    let still = wanted.still();
    if still {
        put(wanted, copy, frame);
    } else {
        drop(copy);
    }
    let mut t = table();
    t.counts.ns += ns;
    if !still {
        t.counts.made += 1;
        t.counts.bytes += bytes;
        t.counts.unused += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A range is handed over once in two seconds, whatever others are.
    #[test]
    fn a_written_range_is_handed_over_once_lately() {
        let table: Vec<AtomicU64> = (0..64).map(|_| AtomicU64::new(0)).collect();
        let (a, b) = (hash(0x15_0000_0000, 4096), hash(0x15_0000_0000, 8192));
        assert_ne!(a & !TIME, b & !TIME, "another length is another range");
        assert!(first_lately(&table, a, 0));
        assert!(!first_lately(&table, a, 0));
        assert!(!first_lately(&table, a, AGAIN - 1));
        assert!(first_lately(&table, a, AGAIN));
        assert!(!first_lately(&table, a, AGAIN + 5));
        // Over the end of the tenths kept.
        assert!(first_lately(&table, a, TIME));
        assert!(!first_lately(&table, a, TIME + 3));
        assert!(first_lately(&table, a, TIME + 3 + AGAIN));
    }

    /// A frame's bounds, and the one of what no ask has got.
    #[test]
    fn copies_made_ahead_stay_in_their_bounds() {
        let mut b = Bounds::default();
        for _ in 0..FRAME_COPIES {
            assert!(b.may(7, 1 << 16, 0));
            b.made(1 << 16);
        }
        assert!(!b.may(7, 1 << 16, 0), "the frame's copies");
        assert!(b.may(8, FRAME_BYTES, 0));
        b.made(FRAME_BYTES);
        assert!(!b.may(8, 1, 0), "the frame's bytes");
        assert!(!b.may(9, FRAME_BYTES + 1, 0));
        let (mut frame, mut waiting) = (9, 0);
        while b.may(frame, FRAME_BYTES, waiting) {
            b.made(FRAME_BYTES);
            waiting += FRAME_BYTES;
            frame += 1;
        }
        assert!(waiting <= WAITING_BYTES && waiting + FRAME_BYTES > WAITING_BYTES);
        assert!(b.may(frame, FRAME_BYTES, 0), "handed out: room again");
    }
}
