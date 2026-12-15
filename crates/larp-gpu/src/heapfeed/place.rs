//! CGBJ C3DROPIT, cut `place` (`crate::sixty::CUT_PLACE`): the fed heap's
//! card buffer lies in card memory the CPU maps (a GPU upload heap,
//! `crate::host::mapped`), and an announcement is written into it in place
//! where that is as safe as the queued copy it replaces. After
//! `LARP_HEAP_DIRECT` of DropItLikeItsHot (by Nipeno, its pull request #289;
//! GPL-3.0-or-later). docs/topics/dropit-ports.md "First: the ones to port",
//! 3.
//!
//! Where the buffer lies is chosen once, when it is made: in mapped card
//! memory if the run asks for the cut in any of its passes ([`asked`]). The
//! cut then chooses for each announcement; the marks below are kept either
//! way, so it may change at any moment. Without such heaps on the host, or
//! where the run never asks, every announcement is queued as before.
//!
//! The cut of a submission. Every `Host::submit` takes the queued copies and
//! is *cut* in one section of the feed's lock (`super::send`): its lists see
//! what was announced before, the next one's what is announced after. That
//! is the same moment whether the title's submit call made the submission,
//! a queue released lists it had held at a wait (`crate::queue`), or the
//! layer sends a list of its own: each goes through `Host::submit`, one at a
//! time, and takes the next number. Lists a queue still holds are not cut
//! yet, so a write in place reaches them as the queued copy would. [`CUT`]
//! is the newest number cut, and so `CUT + 1` the submission every copy
//! queued now goes with and every write in place made now is first seen by.
//!
//! Per [`SPAN`]-byte stripe of the heap two marks, each such a number:
//! - *copy*: the submission the newest queued copy into the stripe goes
//!   with. Once it has finished (`crate::host::finished`) the copy has run;
//!   until then it could land over a newer write in place, so the stripe's
//!   announcements are queued behind it.
//! - *direct*: the submission that first sees the newest write in place.
//!   While that one is cut and not finished, a further write in place would
//!   change the bytes it is the first to read, so they are queued, to go
//!   with the next cut as they always did. Other submissions in the air are
//!   no reason: a queued copy does not wait for them either (the copy queue
//!   runs beside the host's queues), and the title orders its rewriting of
//!   bytes the card may still read by its own fences, as on the console.
//!
//! The bytes are written with the feed's lock let go, so two writes in place
//! of the same bytes could land in the wrong order: the first thread reads
//! title memory, the second announces newer bytes and writes them, and the
//! first then writes its older ones. (The reference has this window.) So
//! each write in place holds a [`Slot`] from its decision until its bytes
//! are written, and an announcement that overlaps one is queued. Its copy
//! cannot overtake: a send waits for every write in place decided before its
//! cut ahead of handing its copies to the copy queue.

use std::cell::RefCell;
use std::sync::atomic::{AtomicU64, Ordering::Acquire, Ordering::Relaxed, Ordering::Release, Ordering::SeqCst};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use super::Feed;
use crate::staging::{Made, Want};

/// Bytes of a stripe. The rule holds for any size (it is about bytes); a
/// page keeps small announcements beside each other from holding one
/// another up (the reference: 64 KiB).
const SPAN: usize = 4 << 10;

/// Writes in place under way at once, at most: one per thread and piece.
const SLOTS: usize = 64;

/// Whether the run asks for the cut, or for the buffer objects' (`objplace`),
/// in any of its passes: every submission is then cut under the feed's lock.
pub(crate) fn asked() -> bool {
    static ASKED: OnceLock<bool> = OnceLock::new();
    *ASKED.get_or_init(|| heap_asked() || crate::shadow::objects_asked())
}

/// Whether the run asks for the cut in any of its passes: the fed heap is
/// then made in card memory the CPU maps.
pub(crate) fn heap_asked() -> bool {
    crate::sixty::cut_asked(crate::sixty::CUT_PLACE)
}

/// How an announced range goes up.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(usize)]
pub(crate) enum Verdict {
    InPlace = 0,
    /// Queued: a queued copy into a stripe has not run.
    Copy = 1,
    /// Queued: the submission that first sees a stripe's newest write in
    /// place runs.
    Flight = 2,
    /// Queued: another thread writes some of the bytes in place now.
    Racing = 3,
    /// Queued: [`SLOTS`] writes in place are under way.
    Full = 4,
    /// Queued: the cut is off.
    Off = 5,
}
pub(crate) const VERDICTS: usize = 6;

/// Why bytes may not be written in place whose marks are `copy` and
/// `direct`, with submissions up to `cut` cut and up to `finished` done.
pub(crate) fn refusal(copy: u64, direct: u64, finished: u64, cut: u64) -> Option<Verdict> {
    if copy > finished {
        Some(Verdict::Copy)
    } else if direct > finished && direct <= cut {
        Some(Verdict::Flight)
    } else {
        None
    }
}

/// A stripe's marks.
struct Stripe {
    copy: AtomicU64,
    direct: AtomicU64,
}

/// A write in place under way: its ticket (0: none) and its range in the
/// heap.
struct Slot {
    ticket: AtomicU64,
    from: AtomicU64,
    to: AtomicU64,
}

/// The heap written in place. Every call but [`Place::done`] and
/// [`Place::landed`] is made under the feed's lock.
pub(super) struct Place {
    /// Where the CPU maps the card buffer. Write-combined, over the bus:
    /// never read.
    map: usize,
    stripes: Box<[Stripe]>,
    slots: [Slot; SLOTS],
    /// The slots in use, a bit each.
    busy: AtomicU64,
    tickets: AtomicU64,
}

/// The writes in place under way at a cut ([`Place::open`]).
pub(super) type Open = Vec<(usize, u64)>;

fn stripes(from: usize, to: usize) -> std::ops::RangeInclusive<usize> {
    from / SPAN..=(to - 1) / SPAN
}

impl Place {
    /// A heap of `len` bytes mapped at `map` whose first fill is queued,
    /// with submissions up to `cut` cut.
    fn new(map: usize, len: usize, cut: u64) -> Place {
        Place {
            map,
            stripes: (0..len.div_ceil(SPAN))
                .map(|_| Stripe { copy: AtomicU64::new(cut + 1), direct: AtomicU64::new(0) })
                .collect(),
            slots: [const { Slot { ticket: AtomicU64::new(0), from: AtomicU64::new(0), to: AtomicU64::new(0) } }; SLOTS],
            busy: AtomicU64::new(0),
            tickets: AtomicU64::new(0),
        }
    }

    /// Where heap offset `at` is written.
    fn at(&self, at: usize) -> *mut u8 {
        (self.map + at) as *mut u8
    }

    /// Heap offsets `[from, to)` (`from < to`) are to be written in place
    /// now: the slot, marks set, which the writer gives back with
    /// [`Place::done`] once the bytes are written. `Err`: they are to be
    /// queued, and nothing changed.
    fn begin(&self, from: usize, to: usize, finished: u64, cut: u64) -> Result<usize, Verdict> {
        for s in stripes(from, to) {
            let Some(s) = self.stripes.get(s) else { return Err(Verdict::Copy) };
            if let Some(why) = refusal(s.copy.load(Relaxed), s.direct.load(Relaxed), finished, cut) {
                return Err(why);
            }
        }
        // A slot's bit goes after its ticket, and its ticket after its
        // bytes are out ([`Place::done`]): a bit clear here says no byte of
        // the write that held it is still to land.
        let busy = self.busy.load(Acquire);
        let mut left = busy;
        while left != 0 {
            let slot = &self.slots[left.trailing_zeros() as usize];
            left &= left - 1;
            if slot.ticket.load(Acquire) != 0 && (slot.from.load(Relaxed) as usize) < to && (slot.to.load(Relaxed) as usize) > from {
                return Err(Verdict::Racing);
            }
        }
        let free = (!busy).trailing_zeros() as usize;
        if free >= SLOTS {
            return Err(Verdict::Full);
        }
        let slot = &self.slots[free];
        slot.from.store(from as u64, Relaxed);
        slot.to.store(to as u64, Relaxed);
        slot.ticket.store(self.tickets.fetch_add(1, Relaxed) + 1, Release);
        self.busy.fetch_or(1 << free, Release);
        for s in stripes(from, to) {
            self.stripes[s].direct.store(cut + 1, Relaxed);
        }
        Ok(free)
    }

    /// The bytes of the write in place holding `slot` are written. No lock.
    fn done(&self, slot: usize) {
        // The processor's write-combining buffers are emptied first.
        std::sync::atomic::fence(SeqCst);
        self.slots[slot].ticket.store(0, SeqCst);
        self.busy.fetch_and(!(1 << slot), SeqCst);
        super::takewait::wake();
    }

    /// A copy into heap offsets `[from, to)` is queued: it goes with the
    /// next cut.
    fn queued(&self, from: usize, to: usize, cut: u64) {
        for s in stripes(from, to) {
            if let Some(s) = self.stripes.get(s) {
                s.copy.store(cut + 1, Relaxed);
            }
        }
    }

    /// The writes in place under way, at a cut: those decided before it.
    fn open(&self) -> Open {
        let mut open = Vec::new();
        let mut left = self.busy.load(Acquire);
        while left != 0 {
            let i = left.trailing_zeros() as usize;
            left &= left - 1;
            let ticket = self.slots[i].ticket.load(Acquire);
            if ticket != 0 {
                open.push((i, ticket));
            }
        }
        open
    }

    /// Whether the writes in place `open` names have their bytes written.
    /// No lock.
    fn landed(&self, open: &Open) -> bool {
        open.iter().all(|&(i, ticket)| self.slots[i].ticket.load(SeqCst) != ticket)
    }
}

/// The fed heap's, once its card buffer is made in mapped memory and filled.
static PLACE: OnceLock<Place> = OnceLock::new();

/// The newest submission cut. Set under the feed's lock, in a run that asks
/// for the cut ([`asked`]).
static CUT: AtomicU64 = AtomicU64::new(0);

/// The first fill of the heap's `len` bytes is queued, and the CPU maps its
/// card buffer at `map`. Under the feed's lock.
pub(super) fn start(map: usize, len: usize) {
    let _ = PLACE.set(Place::new(map, len, cut_now()));
}

/// Submission `number` is cut: under the feed's lock, in the section that
/// takes the queued copies. The writes in place it waits for ([`wait`]).
pub(super) fn cut(number: u64) -> Open {
    CUT.store(number, Relaxed);
    PLACE.get().map(Place::open).unwrap_or_default()
}

/// The newest submission cut.
pub(crate) fn cut_now() -> u64 {
    CUT.load(Relaxed)
}

/// With the feed's lock let go, at a cut: until the writes in place `open`
/// names have their bytes in the card buffer.
pub(super) fn wait(open: &Open) {
    let Some(place) = PLACE.get() else { return };
    if open.is_empty() || place.landed(open) {
        return;
    }
    let began = Instant::now();
    super::takewait::until(|| place.landed(open));
    WAITS[0].fetch_add(1, Relaxed);
    WAITS[1].fetch_add(began.elapsed().as_micros() as u64, Relaxed);
}

thread_local! {
    /// This thread's writes in place decided in the section of the feed's
    /// lock just let go: title address, heap offset, length, slot.
    static WRITES: RefCell<Vec<(usize, usize, usize, usize)>> = const { RefCell::new(Vec::new()) };
}

impl Feed {
    /// Title bytes `[from, to)` of the heap that starts at `start` go up:
    /// written in place by the caller once the lock is let go
    /// ([`make_writes`]) where the cut is on and the marks allow it, else
    /// queued ([`Feed::queue`], whose arguments and error these are).
    /// Whether it was queued.
    pub(super) fn put(&mut self, start: usize, from: usize, to: usize, made: &mut Option<Made>, defer: bool) -> Result<bool, Want> {
        let Some(place) = PLACE.get() else { return self.queue(start, from, to, made, defer).map(|()| true) };
        let (a, b, cut) = (from - start, to - start, cut_now());
        let how = if crate::sixty::cut(crate::sixty::CUT_PLACE) {
            place.begin(a, b, crate::host::finished(), cut)
        } else {
            Err(Verdict::Off)
        };
        let how = match how {
            Ok(slot) => {
                // With the check: into the model, and from there in place
                // (write-combined: not read back).
                #[cfg(feature = "diagnostics")]
                if let Some(model) = &mut self.model {
                    let beside = &mut model[a..b];
                    super::take(from, beside.as_mut_ptr(), b - a);
                    // SAFETY: the mapped card buffer holds `[a, b)`, which
                    // this write holds; apart from the model.
                    unsafe { std::ptr::copy_nonoverlapping(beside.as_ptr(), place.at(a), b - a) };
                    place.done(slot);
                    count(Verdict::InPlace, b - a);
                    return Ok(false);
                }
                WRITES.with_borrow_mut(|w| w.push((from, a, b - a, slot)));
                Verdict::InPlace
            }
            Err(why) => {
                self.queue(start, from, to, made, defer)?;
                place.queued(a, b, cut);
                why
            }
        };
        count(how, b - a);
        Ok(how != Verdict::InPlace)
    }
}

/// Makes this thread's writes in place (the feed's lock let go).
pub(super) fn make_writes() {
    let Some(place) = PLACE.get() else { return };
    WRITES.with_borrow_mut(|w| {
        for (from, at, len, slot) in w.drain(..) {
            super::take(from, place.at(at), len);
            place.done(slot);
        }
    });
}

/// One section in this many has the making of its bytes timed (queued
/// copies and writes in place alike), by the thread that makes them.
const WRITE_EACH: u32 = 64;
/// The time of the sections timed since the last line (ns, weighed by
/// [`WRITE_EACH`]): on the recording threads and their companions, on the
/// others; and the sections timed.
static WROTE: [AtomicU64; 3] = [const { AtomicU64::new(0) }; 3];

/// The clock before a section's bytes are made, for one in [`WRITE_EACH`] of
/// this thread's, in a run that asks for the cut. What a write over the bus
/// costs the title's threads shows nowhere else: the lock is let go by then.
pub(super) fn writing() -> Option<Instant> {
    thread_local! {
        static N: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
    }
    if !asked() {
        return None;
    }
    let n = N.get();
    N.set(n.wrapping_add(1));
    n.is_multiple_of(WRITE_EACH).then(Instant::now)
}

/// The section's bytes are made.
pub(super) fn wrote(began: Option<Instant>) {
    let Some(began) = began else { return };
    let ns = began.elapsed().as_nanos() as u64 * u64::from(WRITE_EACH);
    // SAFETY: a plain query.
    let id = unsafe { windows_sys::Win32::System::Threading::GetCurrentThreadId() };
    let rec = matches!(crate::sixty::role_label(id), "rec" | "comp");
    WROTE[usize::from(!rec)].fetch_add(ns, Relaxed);
    WROTE[2].fetch_add(1, Relaxed);
}

/// Ranges announced and their bytes, all and by [`Verdict`], since the last
/// line. Changed and taken under the feed's lock alone.
static ALL: [AtomicU64; 2] = [const { AtomicU64::new(0) }; 2];
static BY: [[AtomicU64; 2]; VERDICTS] = [const { [const { AtomicU64::new(0) }; 2] }; VERDICTS];
/// Cuts that stood waiting for writes in place, and for how long (us).
static WAITS: [AtomicU64; 2] = [const { AtomicU64::new(0) }; 2];

fn count(how: Verdict, bytes: usize) {
    for c in [&ALL, &BY[how as usize]] {
        c[0].store(c[0].load(Relaxed) + 1, Relaxed);
        c[1].store(c[1].load(Relaxed) + bytes as u64, Relaxed);
    }
}

/// A line each 5 s of calls that come about once a second: the frames since
/// the last one, when it is due.
pub(crate) struct Every(Mutex<(f64, Option<Instant>)>);

impl Every {
    pub(crate) const fn new() -> Every {
        Every(Mutex::new((0.0, None)))
    }

    pub(crate) fn due(&self, frames: f64) -> Option<f64> {
        let mut s = self.0.lock().unwrap_or_else(|e| e.into_inner());
        s.0 += frames;
        let began = *s.1.get_or_insert_with(Instant::now);
        // (A little under, so that five calls a second apart make one.)
        if began.elapsed() < Duration::from_millis(4500) || s.0 <= 0.0 {
            return None;
        }
        let frames = s.0;
        *s = (0.0, Some(Instant::now()));
        Some(frames)
    }
}

/// Every 5 s, in a run that asks for the cut: how the announcements and the
/// buffer objects' closes went up, a frame.
pub(super) fn line(frames: f64) {
    static EVERY: Every = Every::new();
    if !asked() {
        return;
    }
    let Some(frames) = EVERY.due(frames) else { return };
    let (all, by) = {
        let _feed = super::feed();
        let take = |c: &[AtomicU64; 2]| c.each_ref().map(|c| c.swap(0, Relaxed));
        (take(&ALL), BY.each_ref().map(take))
    };
    let waits = WAITS.each_ref().map(|c| c.swap(0, Relaxed) as f64 / frames);
    let wrote = WROTE.each_ref().map(|c| c.swap(0, Relaxed));
    let (obj_all, obj) = crate::shadow::object_counts();
    let n = |v: u64| v as f64 / frames;
    let mb = |v: u64| v as f64 / 1e6 / frames;
    let sum = |v: &[[u64; 2]]| v.iter().fold([0, 0], |t, v| [t[0] + v[0], t[1] + v[1]]);
    let (queued, obj_queued) = (sum(&by[1..]), sum(&obj[1..]));
    let why = |v: Verdict| n(by[v as usize][0]);
    let obj_why = |v: Verdict| n(obj[v as usize][0]);
    // The parts against the totals counted beside them.
    let ok = sum(&by) == all && sum(&obj) == obj_all;
    tracing::info!(
        target: "larp_gpu::dropit",
        "c3dropit place: on={} obj_on={} heap={} frames={frames:.0} all={:.1} all_mb={:.2} inplace={:.1} inplace_mb={:.2} queued={:.1} \
         queued_mb={:.2} why_copy={:.1} why_flight={:.1} why_racing={:.2} why_full={:.2} why_off={:.1} cut_waits={:.2} \
         cut_wait_ms={:.3} write_rec_ms={:.2} write_other_ms={:.2} writes_timed={} obj={:.1} obj_inplace={:.1} obj_inplace_mb={:.2} obj_queued={:.1} obj_queued_mb={:.2} \
         obj_why_copy={:.1} obj_why_flight={:.1} obj_why_off={:.1} check={}",
        u8::from(crate::sixty::cut(crate::sixty::CUT_PLACE)),
        u8::from(crate::sixty::cut(crate::sixty::CUT_OBJ_PLACE)),
        if PLACE.get().is_some() { "mapped" } else { "default" },
        n(all[0]),
        mb(all[1]),
        why(Verdict::InPlace),
        mb(by[0][1]),
        n(queued[0]),
        mb(queued[1]),
        why(Verdict::Copy),
        why(Verdict::Flight),
        why(Verdict::Racing),
        why(Verdict::Full),
        why(Verdict::Off),
        waits[0],
        waits[1] / 1e3,
        n(wrote[0]) / 1e6,
        n(wrote[1]) / 1e6,
        wrote[2],
        n(obj_all[0]),
        obj_why(Verdict::InPlace),
        mb(obj[0][1]),
        n(obj_queued[0]),
        mb(obj_queued[1]),
        obj_why(Verdict::Copy),
        obj_why(Verdict::Flight),
        obj_why(Verdict::Off),
        if ok { "ok" } else { "bad" },
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::VecDeque;

    #[test]
    fn the_rule() {
        // A copy goes with 10, not finished: it could land over the write.
        assert_eq!(refusal(10, 0, 9, 9), Some(Verdict::Copy));
        assert_eq!(refusal(10, 0, 9, 12), Some(Verdict::Copy));
        assert_eq!(refusal(10, 0, 10, 12), None);
        // Written in place for 7: 7 cut and running.
        assert_eq!(refusal(0, 7, 6, 7), Some(Verdict::Flight));
        // 7 not cut (its lists held at a wait, say): more bytes for it.
        assert_eq!(refusal(0, 7, 6, 6), None);
        // 7 finished.
        assert_eq!(refusal(0, 7, 7, 9), None);
        assert_eq!(refusal(0, 0, 0, 0), None);
    }

    #[test]
    fn the_first_fill_holds_every_stripe_until_it_has_run() {
        let p = Place::new(0, 3 * SPAN + 1, 50);
        assert_eq!(p.begin(0, 1, 50, 50), Err(Verdict::Copy));
        assert_eq!(p.begin(3 * SPAN, 3 * SPAN + 1, 50, 51), Err(Verdict::Copy));
        let slot = p.begin(0, 3 * SPAN + 1, 51, 51).unwrap();
        p.done(slot);
        // Past the heap: never in place.
        assert_eq!(p.begin(4 * SPAN, 4 * SPAN + 1, 51, 51), Err(Verdict::Copy));
    }

    /// Two writes in place never overlap while the first's bytes are on
    /// their way; a cut waits for those decided before it and not for a
    /// later one that took the same slot.
    #[test]
    fn a_write_under_way_holds_its_bytes() {
        let p = Place::new(0, 4 * SPAN, 0);
        let a = p.begin(100, 200, 1, 1).unwrap();
        assert_eq!(p.begin(199, 300, 1, 1), Err(Verdict::Racing));
        let b = p.begin(200, 300, 1, 1).unwrap();
        assert_ne!(a, b);
        let open = p.open();
        assert_eq!(open.len(), 2);
        p.done(a);
        assert!(!p.landed(&open));
        // The slot is used again before the cut looks: it waits for `b` only.
        let c = p.begin(100, 200, 1, 1).unwrap();
        assert_eq!(c, a);
        p.done(b);
        assert!(p.landed(&open));
        assert!(!p.landed(&p.open()));
        p.done(c);
        assert!(p.open().is_empty());
        // Every slot taken: queued.
        let all: Vec<usize> = (0..SLOTS).map(|i| p.begin(i, i + 1, 1, 1).unwrap()).collect();
        assert_eq!(p.begin(1000, 1001, 1, 1), Err(Verdict::Full));
        all.into_iter().for_each(|s| p.done(s));
        assert!(p.begin(1000, 1001, 1, 1).is_ok());
    }

    /// A range queued: its bytes once its thread has taken them.
    struct Copy {
        id: u64,
        from: usize,
        to: usize,
        bytes: Option<Vec<u32>>,
    }

    /// An announcement whose bytes are not all made: in place (its slot), or
    /// a queued copy's (its id).
    struct Writer {
        slot: Option<usize>,
        id: u64,
        from: usize,
        to: usize,
        bytes: Option<Vec<u32>>,
    }

    struct Submission {
        number: u64,
        copies: Vec<Copy>,
        copied: bool,
        ran: bool,
        /// Per cell the version announced when it was cut.
        need: Vec<u32>,
    }

    /// What of the rule a run of the model leaves out, to show the model
    /// sees it.
    #[derive(Clone, Copy, PartialEq)]
    enum Without {
        Nothing,
        CopyMarks,
        Slots,
        CutWaits,
    }

    /// The model's heap: cells of [`CELL`] bytes, over enough stripes that a
    /// copy waiting somewhere does not refuse every write in place.
    const CELL: usize = 64;
    const CELLS: usize = 16 * SPAN / CELL;

    /// The title, the feed, the copy queue and the card as steps taken in
    /// any order: title threads write bytes and announce them, take their
    /// bytes later and write them later still; a submission is cut (the
    /// title's, or one released from a wait: the same step), its copies run,
    /// then its lists, then it finishes, several in the air at once; the cut
    /// `place` goes off and on. Each cell holds its version. `Err` if a
    /// submission ran with a cell older than the one announced before its
    /// cut, or if the card does not end as title memory.
    fn model(seed: u64, without: Without, seen: &mut [u64; VERDICTS]) -> Result<(), String> {
        let mut x = seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1;
        let mut next = move |n: usize| {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            (x >> 20) as usize % n
        };
        let p = Place::new(0, CELLS * CELL, 0);
        let (mut title, mut card) = (vec![1u32; CELLS], vec![0u32; CELLS]);
        let (mut version, mut id) = (1u32, 1u64);
        let (mut cut, mut finished) = (0u64, 0u64);
        // The first fill.
        let mut queued = vec![Copy { id, from: 0, to: CELLS, bytes: Some(title.clone()) }];
        let mut writers: Vec<Writer> = Vec::new();
        let mut air: VecDeque<Submission> = VecDeque::new();
        let steps = 400;
        for step in 0..steps + 4000 {
            // Past the steps: what is under way ends, with one more cut.
            let ending = step >= steps;
            if ending && writers.is_empty() && air.is_empty() && queued.is_empty() {
                break;
            }
            match if ending { 3 + next(6) } else { next(9) } {
                0..=2 => {
                    // A title thread writes and announces.
                    let from = next(CELLS - 1);
                    let to = (from + 1 + next(if step % 3 == 0 { SPAN / CELL } else { 24 })).min(CELLS);
                    version += 1;
                    title[from..to].fill(version);
                    id += 1;
                    let how = if step / 50 % 4 == 3 { Err(Verdict::Off) } else { p.begin(from * CELL, to * CELL, finished, cut) };
                    let slot = match how {
                        Ok(slot) => {
                            seen[0] += 1;
                            if without == Without::Slots {
                                p.done(slot);
                            }
                            Some(slot)
                        }
                        Err(why) => {
                            seen[why as usize] += 1;
                            if without != Without::CopyMarks {
                                p.queued(from * CELL, to * CELL, cut);
                            }
                            queued.push(Copy { id, from, to, bytes: None });
                            None
                        }
                    };
                    writers.push(Writer { slot, id, from, to, bytes: None });
                }
                3 | 4 if !writers.is_empty() => {
                    // One of the threads goes on.
                    let k = next(writers.len());
                    let mut copies: Vec<&mut Copy> =
                        queued.iter_mut().chain(air.iter_mut().filter(|s| !s.copied).flat_map(|s| s.copies.iter_mut())).collect();
                    if advance(&mut writers[k], &title, &mut card, &mut copies, &p, without) {
                        writers.swap_remove(k);
                    }
                }
                5 if air.len() < 3 => {
                    // Cut: the copies taken, and what was decided before it
                    // waited for, whichever thread ends first.
                    let mut copies = std::mem::take(&mut queued);
                    let open = p.open();
                    cut += 1;
                    if without != Without::CutWaits {
                        let mut on: Vec<&mut Copy> = copies.iter_mut().collect();
                        while !writers.is_empty() {
                            let k = next(writers.len());
                            if advance(&mut writers[k], &title, &mut card, &mut on, &p, without) {
                                writers.swap_remove(k);
                            }
                        }
                        assert!(p.landed(&open));
                    } else {
                        // Only the queued copies' bytes waited for.
                        for c in &mut copies {
                            c.bytes.get_or_insert_with(|| title[c.from..c.to].to_vec());
                        }
                        writers.retain(|w| w.slot.is_some());
                    }
                    air.push_back(Submission { number: cut, copies, copied: false, ran: false, need: title.clone() });
                }
                6 => {
                    if let Some(s) = air.iter_mut().find(|s| !s.copied) {
                        for c in &s.copies {
                            card[c.from..c.to].copy_from_slice(c.bytes.as_ref().unwrap());
                        }
                        s.copied = true;
                    }
                }
                7 => {
                    if let Some(s) = air.iter_mut().find(|s| !s.ran)
                        && s.copied
                    {
                        if let Some(b) = (0..CELLS).find(|&b| card[b] < s.need[b]) {
                            return Err(format!("submission {} read cell {b} of version {}, {} announced", s.number, card[b], s.need[b]));
                        }
                        s.ran = true;
                    }
                }
                _ => {
                    if air.front().is_some_and(|s| s.ran) {
                        finished = air.pop_front().unwrap().number;
                    }
                }
            }
        }
        (card == title).then_some(()).ok_or_else(|| "the card does not end as title memory".into())
    }

    /// A writer's next half: its bytes taken from title memory, then
    /// written (in place, or into its copy's upload memory). Whether it is
    /// done.
    fn advance(w: &mut Writer, title: &[u32], card: &mut [u32], copies: &mut [&mut Copy], p: &Place, without: Without) -> bool {
        let Some(bytes) = w.bytes.take() else {
            w.bytes = Some(title[w.from..w.to].to_vec());
            return false;
        };
        match w.slot {
            Some(slot) => {
                card[w.from..w.to].copy_from_slice(&bytes);
                if without != Without::Slots {
                    p.done(slot);
                }
            }
            None => {
                if let Some(c) = copies.iter_mut().find(|c| c.id == w.id) {
                    c.bytes = Some(bytes);
                }
            }
        }
        true
    }

    /// Whatever the order of announcements, bytes written, cuts, copies and
    /// landings, every submission reads what was announced before its cut or
    /// newer, and the card ends as title memory; with any part of the rule
    /// left out the same model fails.
    #[test]
    fn every_order_of_steps_gives_each_submission_its_bytes() {
        const SEEDS: u64 = 400;
        let mut seen = [0u64; VERDICTS];
        for seed in 1..=SEEDS {
            if let Err(e) = model(seed, Without::Nothing, &mut seen) {
                panic!("seed {seed}: {e}");
            }
        }
        for how in [Verdict::InPlace, Verdict::Copy, Verdict::Flight, Verdict::Racing, Verdict::Off] {
            assert!(seen[how as usize] > 100, "{how:?} met {} times", seen[how as usize]);
        }
        for (what, without) in [("copy marks", Without::CopyMarks), ("slots", Without::Slots), ("waits", Without::CutWaits)] {
            let failed = (1..=SEEDS).filter(|&seed| model(seed, without, &mut [0; VERDICTS]).is_err()).count();
            assert!(failed > 0, "the model does not see the {what} left out");
        }
    }

    /// Threads that announce overlapping ranges at once, with a sender that
    /// cuts beside them: the card's side ends as title memory.
    #[test]
    fn threads_announcing_the_same_bytes_end_as_title_memory() {
        use std::sync::atomic::{AtomicBool, AtomicU32};
        const WORDS: usize = 2 * SPAN;
        // One byte a word here: the words are atomic, so the race is in the
        // order alone.
        let title: Vec<AtomicU32> = (0..WORDS).map(|_| AtomicU32::new(0)).collect();
        let card: Vec<AtomicU32> = (0..WORDS).map(|_| AtomicU32::new(0)).collect();
        let p = Place::new(0, WORDS, 0);
        type Queue = (u64, Vec<(usize, Vec<u32>)>);
        let feed: Mutex<Queue> = Mutex::new((0, Vec::new()));
        let (finished, versions, stop) = (AtomicU64::new(1), AtomicU32::new(0), AtomicBool::new(false));
        feed.lock().unwrap().0 = 1;
        let in_place: u32 = std::thread::scope(|s| {
            let sender = s.spawn(|| {
                loop {
                    let last = stop.load(SeqCst);
                    let (number, copies, open) = {
                        let mut f = feed.lock().unwrap();
                        f.0 += 1;
                        (f.0, std::mem::take(&mut f.1), p.open())
                    };
                    while !p.landed(&open) {
                        std::thread::yield_now();
                    }
                    for (at, words) in copies {
                        words.iter().enumerate().for_each(|(i, &w)| card[at + i].store(w, SeqCst));
                    }
                    finished.store(number, SeqCst);
                    if last {
                        return;
                    }
                }
            });
            let writers: Vec<_> = (0..4u64)
                .map(|t| {
                    let (title, card, p, feed, finished, versions) = (&title, &card, &p, &feed, &finished, &versions);
                    s.spawn(move || {
                        let mut x = 0x9e37_79b9_7f4a_7c15u64.wrapping_mul(t + 1);
                        let mut in_place = 0;
                        for _ in 0..3000 {
                            x ^= x << 13;
                            x ^= x >> 7;
                            x ^= x << 17;
                            let from = (x >> 9) as usize % (WORDS - 64);
                            let to = from + 1 + (x >> 40) as usize % 64;
                            // (Each word the newest version any thread gave it.)
                            let v = versions.fetch_add(1, SeqCst) + 1;
                            title[from..to].iter().for_each(|w| {
                                w.fetch_max(v, SeqCst);
                            });
                            let slot = {
                                let mut f = feed.lock().unwrap();
                                let cut = f.0;
                                match p.begin(from, to, finished.load(SeqCst), cut) {
                                    Ok(slot) => Some(slot),
                                    Err(_) => {
                                        p.queued(from, to, cut);
                                        f.1.push((from, title[from..to].iter().map(|w| w.load(SeqCst)).collect()));
                                        None
                                    }
                                }
                            };
                            if let Some(slot) = slot {
                                in_place += 1;
                                let words: Vec<u32> = title[from..to].iter().map(|w| w.load(SeqCst)).collect();
                                if x & 7 == 0 {
                                    std::thread::yield_now();
                                }
                                words.iter().enumerate().for_each(|(i, &w)| card[from + i].store(w, SeqCst));
                                p.done(slot);
                            }
                        }
                        in_place
                    })
                })
                .collect();
            let in_place = writers.into_iter().map(|w| w.join().unwrap()).sum();
            stop.store(true, SeqCst);
            sender.join().unwrap();
            in_place
        });
        assert!(in_place > 0);
        let stale = (0..WORDS).filter(|&i| card[i].load(SeqCst) != title[i].load(SeqCst)).count();
        assert_eq!(stale, 0, "{stale} words of the card's side are old ({in_place} written in place)");
    }

    /// On the card: the same announcements written in place into a buffer in
    /// mapped card memory, and through upload memory and copies into one in
    /// the card's own, read back alike; a buffer placed over the same heap
    /// from its front (`Shadow::on_element`) shows the same bytes.
    #[test]
    fn both_ways_give_the_card_the_same_bytes() {
        use crate::host::mapped;
        use crate::ported::testcard::{Card, buffer_desc};
        use windows::Win32::Graphics::Direct3D12::*;
        const FRONT: u64 = 2 << 16;
        const LEN: usize = 16 << 16;
        let mut card = Card::new();
        assert!(mapped::supported(&card.device), "this card has GPU upload heaps");
        let heap = mapped::heap(&card.device, FRONT + LEN as u64).expect("a mapped heap");
        let place = |from: u64, size: u64| {
            let desc = buffer_desc(size, D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS);
            let mut made: Option<ID3D12Resource> = None;
            // SAFETY: plain creation in a live heap.
            unsafe { card.device.CreatePlacedResource(&heap, from, &desc, D3D12_RESOURCE_STATE_COMMON, None, &mut made) }
                .expect("a placed buffer");
            made.expect("a buffer")
        };
        let (over, from_front) = (place(FRONT, LEN as u64), place(0, FRONT + LEN as u64));
        let map = mapped::map(&over).expect("mapped");
        let own = {
            let default = D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_DEFAULT, ..Default::default() };
            let desc = buffer_desc(LEN as u64, D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS);
            let mut made: Option<ID3D12Resource> = None;
            // SAFETY: plain creation.
            unsafe {
                card.device.CreateCommittedResource(&default, D3D12_HEAP_FLAG_NONE, &desc, D3D12_RESOURCE_STATE_COMMON, None, &mut made)
            }
            .expect("a buffer in the card's memory");
            made.expect("a buffer")
        };
        let mut title: Vec<u8> = (0..LEN).map(|i| (i * 31 + i / 257) as u8).collect();
        let p = Place::new(map as usize, LEN, 0);
        let (upload, up, _) = card.shared(LEN as u64);
        let mut x = 0x2545_f491_4f6c_dd1du64;
        for round in 1..=4u64 {
            let ranges: Vec<(usize, usize)> = if round == 1 {
                vec![(0, LEN)]
            } else {
                (0..300)
                    .map(|_| {
                        x ^= x << 13;
                        x ^= x >> 7;
                        x ^= x << 17;
                        let from = (x >> 8) as usize % LEN;
                        (from, (from + 1 + (x >> 40) as usize % 6000).min(LEN))
                    })
                    .collect()
            };
            for &(from, to) in &ranges {
                title[from..to].iter_mut().for_each(|b| *b = b.wrapping_mul(5).wrapping_add(round as u8));
                let slot = p.begin(from, to, round, round).unwrap();
                super::super::take(title.as_ptr() as usize + from, p.at(from), to - from);
                p.done(slot);
            }
            for &(from, to) in &ranges {
                super::super::take(title.as_ptr() as usize + from, up.wrapping_add(from), to - from);
                // SAFETY: live buffers, ranges inside them.
                unsafe { card.list.CopyBufferRegion(&own, from as u64, &upload, from as u64, (to - from) as u64) };
            }
            card.run();
            let (back, data, _) = card.shared(2 * LEN as u64);
            // SAFETY: live buffers, ranges inside them.
            unsafe {
                let (source, at) = if round % 2 == 0 { (&over, 0) } else { (&from_front, FRONT) };
                card.list.CopyBufferRegion(&back, 0, source, at, LEN as u64);
                card.list.CopyBufferRegion(&back, LEN as u64, &own, 0, LEN as u64);
            }
            card.run();
            // SAFETY: the mapped read-back buffer, its copies run.
            let got = unsafe { std::slice::from_raw_parts(data, 2 * LEN) };
            assert!(got[..LEN] == title[..], "round {round}: written in place");
            assert!(got[LEN..] == title[..], "round {round}: queued");
        }
    }
}
