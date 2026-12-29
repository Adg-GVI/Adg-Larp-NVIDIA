//! C3DROPIT, cut `place` (`crate::sixty::CUT_PLACE`): the fed heap's
//! card buffer lies in card memory the CPU maps (a GPU upload heap,
//! `crate::host::mapped`), and an announcement writes its bytes there in
//! place, with no copy, no upload memory and none of the feed's lock. After
//! `LARP_HEAP_DIRECT` of DropItLikeItsHot (by Nipeno, its pull request #289)
//! and, for the way without the feed's lock, `LARP_REBAR_FED_HEAP` of bandaid
//! (by dasidk; both GPL-3.0-or-later). docs/topics/bv-ports.md "The fed heap
//! written in place".
//!
//! Where the buffer lies is chosen once, when it is made: in mapped card
//! memory if the run asks for the cut in any of its passes ([`asked`]). The
//! cut then chooses for each announcement, and may change at any moment.
//! Without such heaps on the host, or where the run never asks, every
//! announcement is queued as before.
//!
//! What makes a write in place as good as the queued copy it replaces:
//!
//! - *Its submission.* An announcement returns when its bytes are in the
//!   card's memory, and a submission whose lists need them is made after
//!   that: the title tells the card to go on once the bytes are announced,
//!   by its submit call or by a fence it signals from the CPU, whose waiting
//!   lists `crate::queue` holds until then. So a submission waits for no
//!   writer.
//! - *What still runs.* Bytes the card may still read are rewritten only
//!   behind the title's own fences, as on the console, where processor and
//!   card share the memory; ours are told no earlier than the card's. A
//!   queued copy is no safer: it lands beside the submissions in the air.
//! - *Two threads at once.* Announcements lie side by side and overlap at
//!   their ends (cache lines). The first thread could read title memory, the
//!   second announce newer bytes and write them, and the first then land its
//!   older ones. (bandaid leaves this window.) So each [`SPAN`]-byte stripe
//!   has places for the ranges being written there ([`Stripe`]), entered
//!   before title memory is read and left once the write is out: who meets
//!   a range that overlaps its own waits until that one is gone, and so has
//!   read later.
//! - *Beside queued copies* (the first fill; the cut off for a while). A copy
//!   not yet run could land over a newer write in place. The stripe holds the
//!   number of the submission the newest queued copy goes with, set before
//!   the copy's bytes are taken; until that one has finished the stripe's
//!   announcements are queued behind it.
//!
//! C3CPU (cut `apart`): the stripe was a lock, held until the bus had
//! taken the bytes. 20,500 announcements a frame of 1.9 KB lie beside each
//! other in the stripes, and the title gives their exact bytes, so nearly all
//! that waited had nothing to wait for (c3cpu13: 21 to 29 ms a frame of the
//! title's threads in here, about 12 of it at work). Nor does a writer wait
//! for the bus: a store fence keeps what it tells afterwards (its place left,
//! the title's own word that the bytes are there) behind the bytes, which is
//! all that a reader of that word needs. With the cut off a writer takes the
//! whole stripe, under the lock, and waits for the bus.

use std::cell::{Cell, RefCell};
use std::sync::atomic::{AtomicU32, AtomicU64, AtomicUsize, Ordering::Acquire, Ordering::Relaxed, Ordering::Release, Ordering::SeqCst};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use super::Feed;
use crate::staging::{Made, Want};

/// Bytes of a stripe. The rule holds for any size (it is about bytes); a
/// page keeps threads whose announcements lie beside each other apart.
const SPAN: usize = 4 << 10;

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
    /// Queued (buffer objects alone): the submission that first sees the
    /// newest write in place runs.
    Flight = 2,
    /// Queued: the cut is off.
    Off = 3,
}
pub(crate) const VERDICTS: usize = 4;

/// Why a buffer object may not be written in place whose marks are `copy`
/// and `direct` (`crate::shadow` `objdirect`), with submissions up to `cut`
/// cut and up to `finished` done.
pub(crate) fn refusal(copy: u64, direct: u64, finished: u64, cut: u64) -> Option<Verdict> {
    if copy > finished {
        Some(Verdict::Copy)
    } else if direct > finished && direct <= cut {
        Some(Verdict::Flight)
    } else {
        None
    }
}

/// The heap written in place.
pub(super) struct Place {
    /// Where the CPU maps the card buffer. Write-combined, over the bus:
    /// never read.
    map: usize,
    /// Entered with the feed's lock held or without it; the feed's never
    /// taken by one who has entered.
    stripes: Box<[Stripe]>,
}

/// Ranges written at once in a stripe; one more waits for a place.
const PLACES: usize = 8;

/// A stripe of the heap: who writes there now, and the copies queued into it.
#[repr(align(64))]
struct Stripe {
    /// The ranges being written: 0 none, else the first byte in the stripe
    /// above 13 bits of the one after the last. Set by a compare-exchange
    /// from 0, cleared by a store of who set it.
    now: [AtomicU32; PLACES],
    /// The submission the newest copy queued into the stripe goes with.
    copy: AtomicU64,
    /// The cut `apart` off: held by who writes.
    whole: Mutex<()>,
}

/// A range as [`Stripe::now`] has it.
fn range(from: usize, to: usize) -> u32 {
    debug_assert!(from < to && to <= SPAN);
    (from << 13 | to) as u32
}

/// Whether two ranges have a byte in common (0: none has).
fn meet(a: u32, b: u32) -> bool {
    a >> 13 < b & 0x1FFF && b >> 13 < a & 0x1FFF
}

/// Waits a little longer each time: its holder may have no processor.
fn wait(turn: &mut u32) {
    match *turn {
        0..64 => std::hint::spin_loop(),
        64..256 => std::thread::yield_now(),
        _ => std::thread::sleep(Duration::from_micros(100)),
    }
    *turn += 1;
}

impl Stripe {
    fn new(copy: u64) -> Stripe {
        Stripe { now: [const { AtomicU32::new(0) }; PLACES], copy: AtomicU64::new(copy), whole: Mutex::new(()) }
    }

    /// Enters `mine`: the place, once no range that meets it is written.
    ///
    /// Both of two that meet set their place before they look (two locked
    /// operations: at least one sees the other). Who sees one in a place
    /// before its own goes back and tries again; who sees one behind it
    /// stays and waits, as that one either goes back or is at work and ends.
    /// So all wait for places behind their own, and none in a ring.
    fn enter(&self, mine: u32) -> usize {
        let mut turn = 0;
        loop {
            let free = |p: &AtomicU32| p.load(Relaxed) == 0 && p.compare_exchange(0, mine, SeqCst, Relaxed).is_ok();
            let Some(place) = self.now.iter().position(free) else {
                add(&[(FULL, usize::from(turn == 0))]);
                wait(&mut turn);
                continue;
            };
            if self.now[..place].iter().any(|p| meet(p.load(SeqCst), mine)) {
                self.now[place].store(0, Release);
                add(&[(MET, usize::from(turn == 0))]);
                wait(&mut turn);
                continue;
            }
            for p in &self.now[place + 1..] {
                while meet(p.load(SeqCst), mine) {
                    add(&[(MET, usize::from(turn == 0))]);
                    wait(&mut turn);
                }
            }
            return place;
        }
    }

    /// Leaves `place` behind the bytes written, whether the bus has taken
    /// them yet or not.
    fn leave(&self, place: usize) {
        // SAFETY: every x86-64 processor has it.
        unsafe { std::arch::x86_64::_mm_sfence() };
        self.now[place].store(0, Release);
    }
}

impl Place {
    /// A heap of `len` bytes mapped at `map` whose first fill is queued,
    /// with submissions up to `cut` cut.
    fn new(map: usize, len: usize, cut: u64) -> Place {
        Place { map, stripes: (0..len.div_ceil(SPAN)).map(|_| Stripe::new(cut + 1)).collect() }
    }

    /// Where heap offset `at` is written.
    fn at(&self, at: usize) -> *mut u8 {
        (self.map + at) as *mut u8
    }

    /// Heap offsets `[from, to)` written in place: `put` takes the title's
    /// bytes of each part and writes them, with the part's range entered in
    /// its stripe.
    /// Where it stopped: `to`, or the first part whose stripe has a queued
    /// copy to come (or lies past the heap), from which on the caller queues.
    fn write(&self, from: usize, to: usize, finished: impl Fn() -> u64, mut put: impl FnMut(usize, usize)) -> usize {
        let mut at = from;
        let apart = crate::sixty::cut(crate::sixty::CUT_APART);
        while at < to {
            let Some(stripe) = self.stripes.get(at / SPAN) else { return at };
            let first = at / SPAN * SPAN;
            let end = (first + SPAN).min(to);
            let whole = (!apart).then(|| stripe.whole.lock().unwrap_or_else(|e| e.into_inner()));
            let place = stripe.enter(if apart { range(at - first, end - first) } else { range(0, SPAN) });
            let queued = stripe.copy.load(SeqCst) > finished();
            if !queued {
                put(at, end);
            }
            if !apart {
                std::sync::atomic::fence(SeqCst);
            }
            stripe.leave(place);
            drop(whole);
            if queued {
                return at;
            }
            at = end;
        }
        to
    }

    /// A copy into heap offsets `[from, to)` is about to be queued, its bytes
    /// not yet taken: it goes with the submission after `cut`.
    fn queued(&self, from: usize, to: usize, cut: u64) {
        for stripe in self.stripes.iter().take(to.div_ceil(SPAN)).skip(from / SPAN) {
            stripe.copy.store(cut + 1, SeqCst);
            // Who enters from now on sees it; who had entered before has
            // ended before the copy's bytes are taken.
            for p in &stripe.now {
                let mut turn = 0;
                while p.load(SeqCst) != 0 {
                    wait(&mut turn);
                }
            }
        }
    }
}

/// The fed heap's, once its card buffer is made in mapped memory and filled.
static PLACE: crate::apart::Apart<OnceLock<Place>> = crate::apart::Apart(OnceLock::new());

/// The newest submission cut. Set under the feed's lock, in a run that asks
/// for the cut ([`asked`]).
static CUT: AtomicU64 = AtomicU64::new(0);

/// The first fill of the heap's `len` bytes is queued, and the CPU maps its
/// card buffer at `map`. Under the feed's lock.
pub(super) fn start(map: usize, len: usize) {
    let _ = PLACE.set(Place::new(map, len, cut_now()));
}

/// Submission `number` is cut: under the feed's lock, in the section that
/// takes the queued copies.
pub(super) fn cut(number: u64) {
    CUT.store(number, Relaxed);
}

/// The newest submission cut.
pub(crate) fn cut_now() -> u64 {
    CUT.load(Relaxed)
}

/// The ranges the card alone writes ([`super::cards_own`]) for the threads
/// that write in place, and how often they were set.
static OWN: Mutex<Option<Arc<[(usize, usize)]>>> = Mutex::new(None);
static OWN_SET: crate::apart::Apart<AtomicU64> = crate::apart::Apart(AtomicU64::new(0));

/// The card's own ranges are `own` now (sorted and apart).
pub(super) fn cards_own(own: &[(usize, usize)]) {
    *OWN.lock().unwrap_or_else(|e| e.into_inner()) = Some(own.into());
    OWN_SET.fetch_add(1, Release);
}

/// `f` with the card's own ranges: this thread's copy of them, taken again
/// when they were set since.
fn with_own<R>(f: impl FnOnce(&[(usize, usize)]) -> R) -> R {
    thread_local! {
        static HERE: RefCell<(u64, Option<Arc<[(usize, usize)]>>)> = const { RefCell::new((0, None)) };
    }
    let set = OWN_SET.load(Acquire);
    HERE.with_borrow_mut(|here| {
        if here.0 != set {
            *here = (set, OWN.lock().unwrap_or_else(|e| e.into_inner()).clone());
        }
        f(here.1.as_deref().unwrap_or_default())
    })
}

/// Title bytes `[from, to)` of the fed heap that starts at `start` are final
/// (`from < to`): written in place but for what lies in the card's own
/// ranges, with no lock of the feed's. `None`: all of it. Else the title
/// address from which on the feed's queue has to take them (a queued copy to
/// come), or `from` where the cut is off, the heap is not mapped, or the
/// check keeps its model of what went up.
pub(super) fn written(start: usize, from: usize, to: usize) -> Option<usize> {
    let Some(place) = PLACE.get().filter(|_| crate::sixty::cut(crate::sixty::CUT_PLACE)) else { return Some(from) };
    #[cfg(feature = "diagnostics")]
    if super::check_on() {
        return Some(from);
    }
    let began = writing();
    let (mut bytes, mut own_bytes) = (0, 0);
    let mut part = |a: usize, b: usize| {
        let stop = place.write(a - start, b - start, crate::host::finished, |x, y| super::take(start + x, place.at(x), y - x)) + start;
        bytes += stop - a;
        (stop < b).then_some(stop)
    };
    let left = with_own(|own| {
        let mut at = from;
        for &(a, b) in own[own.partition_point(|&(_, b)| b <= from)..].iter().take_while(|&&(a, _)| a < to) {
            if a > at
                && let Some(stop) = part(at, a)
            {
                return Some(stop);
            }
            own_bytes += b.min(to) - a.max(at);
            at = b;
        }
        if at < to { part(at, to) } else { None }
    });
    wrote(began);
    add(&[(ALL, 1), (ALL_BYTES, to - from), (BYTES, bytes), (OWN_BYTES, own_bytes), (LEFT_BYTES, left.map_or(0, |at| to - at))]);
    if own_bytes != 0 {
        add(&[(OWN_MET, 1)]);
    }
    left
}

impl Feed {
    /// Title bytes `[from, to)` of the heap that starts at `start` go up
    /// through the queue ([`Feed::queue`], whose arguments and error these
    /// are). In a heap written in place their stripes are marked first: a
    /// write in place begun before has then ended, so the copy's bytes are
    /// no older than its, and later ones go behind the copy.
    pub(super) fn put(&mut self, start: usize, from: usize, to: usize, made: &mut Option<Made>, defer: bool) -> Result<(), Want> {
        if let Some(place) = PLACE.get() {
            place.queued(from - start, to - start, cut_now());
            let how = if crate::sixty::cut(crate::sixty::CUT_PLACE) { Verdict::Copy } else { Verdict::Off };
            let by = &BY[how as usize];
            by[0].fetch_add(1, Relaxed);
            by[1].fetch_add((to - from) as u64, Relaxed);
        }
        self.queue(start, from, to, made, defer)
    }
}

/// One announcement in this many has the making of its bytes timed, by the
/// thread that makes them.
const WRITE_EACH: u32 = 64;
/// The time of the announcements timed since the last line (ns, weighed by
/// [`WRITE_EACH`]): on the recording threads and their companions, on the
/// others; and how many were timed.
static WROTE: [AtomicU64; 3] = [const { AtomicU64::new(0) }; 3];

/// The clock before an announcement's bytes are made (queued copies and
/// writes in place alike), for one in [`WRITE_EACH`] of this thread's, in a
/// run that asks for the cut. What a write over the bus costs the title's
/// threads shows nowhere else.
pub(super) fn writing() -> Option<Instant> {
    thread_local! {
        static N: Cell<u32> = const { Cell::new(0) };
    }
    if !asked() {
        return None;
    }
    let n = N.get();
    N.set(n.wrapping_add(1));
    n.is_multiple_of(WRITE_EACH).then(Instant::now)
}

/// The announcement's bytes are made.
pub(super) fn wrote(began: Option<Instant>) {
    let Some(began) = began else { return };
    let ns = began.elapsed().as_nanos() as u64 * u64::from(WRITE_EACH);
    // SAFETY: a plain query.
    let id = unsafe { windows_sys::Win32::System::Threading::GetCurrentThreadId() };
    let rec = matches!(crate::sixty::role_label(id), "rec" | "comp");
    WROTE[usize::from(!rec)].fetch_add(ns, Relaxed);
    WROTE[2].fetch_add(1, Relaxed);
}

/// Since the last line, by thread ([`SHARDS`]), so that the threads that
/// write in place share no line of the cache for their counts:
/// announcements, their bytes; of them written in place, in the card's own
/// ranges, left to the queue; announcements that met the card's own ranges;
/// parts that waited for another whose bytes met theirs, and for a place.
#[repr(align(128))]
struct Shard([AtomicU64; KINDS]);
const ALL: usize = 0;
const ALL_BYTES: usize = 1;
const BYTES: usize = 2;
const OWN_BYTES: usize = 3;
const LEFT_BYTES: usize = 4;
const OWN_MET: usize = 5;
const MET: usize = 6;
const FULL: usize = 7;
const KINDS: usize = 8;
const SHARDS: usize = 32;
static COUNTED: [Shard; SHARDS] = [const { Shard([const { AtomicU64::new(0) }; KINDS]) }; SHARDS];

/// C4NATIVE (cut `tallies`): counts one thread alone adds to, by a load and a store; they only grow. In c4prof1 the
/// five locked adds an announcement of [`COUNTED`] took 3.6 ms a frame of the title's threads.
struct Tally(&'static Shard);
/// Every tally there is, and those whose thread has ended, for the next.
static TALLIES: Mutex<(Vec<&'static Shard>, Vec<&'static Shard>)> = Mutex::new((Vec::new(), Vec::new()));

impl Tally {
    fn new() -> Tally {
        let mut t = TALLIES.lock().unwrap_or_else(|e| e.into_inner());
        let shard = t.1.pop().unwrap_or_else(|| {
            let made: &'static Shard = Box::leak(Box::new(Shard([const { AtomicU64::new(0) }; KINDS])));
            t.0.push(made);
            made
        });
        Tally(shard)
    }

    fn add(&self, counts: &[(usize, usize)]) {
        for &(kind, n) in counts {
            let c = &self.0.0[kind];
            c.store(c.load(Relaxed).wrapping_add(n as u64), Relaxed);
        }
    }
}

impl Drop for Tally {
    fn drop(&mut self) {
        TALLIES.lock().unwrap_or_else(|e| e.into_inner()).1.push(self.0);
    }
}

/// What the tallies have grown by since the last call.
fn take_tallies(taken: &mut [u64; KINDS]) -> [u64; KINDS] {
    let mut now = [0u64; KINDS];
    for shard in &TALLIES.lock().unwrap_or_else(|e| e.into_inner()).0 {
        now.iter_mut().zip(&shard.0).for_each(|(sum, c)| *sum = sum.wrapping_add(c.load(Relaxed)));
    }
    let grown = std::array::from_fn(|kind| now[kind].wrapping_sub(taken[kind]));
    *taken = now;
    grown
}

fn add(counts: &[(usize, usize)]) {
    thread_local! {
        static OWN: Tally = Tally::new();
    }
    // (A thread that is ending counts with the shared ones.)
    if crate::sixty::cut(crate::sixty::CUT_TALLIES) && OWN.try_with(|t| t.add(counts)).is_ok() {
        return;
    }
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    thread_local! {
        static MINE: usize = NEXT.fetch_add(1, Relaxed) % SHARDS;
    }
    let shard = &COUNTED[MINE.with(|&m| m)].0;
    for &(kind, n) in counts {
        shard[kind].fetch_add(n as u64, Relaxed);
    }
}

/// The announcements since the last call written in place and their bytes;
/// those that met the card's own ranges and their bytes there. Kept for
/// [`line`].
pub(super) fn take_counts() -> [u64; 4] {
    let mut sums = [0u64; KINDS];
    for shard in &COUNTED {
        for (sum, c) in sums.iter_mut().zip(&shard.0) {
            *sum += c.swap(0, Relaxed);
        }
    }
    {
        static TAKEN: Mutex<[u64; KINDS]> = Mutex::new([0; KINDS]);
        let grown = take_tallies(&mut TAKEN.lock().unwrap_or_else(|e| e.into_inner()));
        sums.iter_mut().zip(grown).for_each(|(sum, n)| *sum += n);
    }
    let mut since = SINCE.lock().unwrap_or_else(|e| e.into_inner());
    since.iter_mut().zip(sums).for_each(|(s, n)| *s += n);
    [sums[ALL], sums[BYTES], sums[OWN_MET], sums[OWN_BYTES]]
}
static SINCE: Mutex<[u64; KINDS]> = Mutex::new([0; KINDS]);

/// Ranges queued and their bytes by [`Verdict`], since the last line.
static BY: [[AtomicU64; 2]; VERDICTS] = [const { [const { AtomicU64::new(0) }; 2] }; VERDICTS];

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
    static APART: crate::threadset::Held = crate::threadset::Held::new();
    if !asked() {
        return;
    }
    let Some(frames) = EVERY.due(frames) else { return };
    let here = std::mem::take(&mut *SINCE.lock().unwrap_or_else(|e| e.into_inner()));
    let by = BY.each_ref().map(|c| c.each_ref().map(|c| c.swap(0, Relaxed)));
    let wrote = WROTE.each_ref().map(|c| c.swap(0, Relaxed));
    let (obj_all, obj) = crate::shadow::object_counts();
    let n = |v: u64| v as f64 / frames;
    let mb = |v: u64| v as f64 / 1e6 / frames;
    let sum = |v: &[[u64; 2]]| v.iter().fold([0, 0], |t, v| [t[0] + v[0], t[1] + v[1]]);
    let (queued, obj_queued) = (sum(&by[1..]), sum(&obj[1..]));
    let why = |v: Verdict| n(by[v as usize][0]);
    let obj_why = |v: Verdict| n(obj[v as usize][0]);
    // The parts against the bytes announced, counted beside them (an
    // announcement under way as the counts are taken may be in one alone).
    let parts = here[BYTES] + here[OWN_BYTES] + here[LEFT_BYTES];
    let ok = parts.abs_diff(here[ALL_BYTES]) <= here[ALL_BYTES] / 100 && sum(&obj) == obj_all;
    tracing::info!(
        target: "larp_gpu::dropit",
        "c3dropit place: on={} obj_on={} heap={} frames={frames:.0} inplace={:.1} inplace_mb={:.2} own_mb={:.3} left_mb={:.3} \
         queued={:.1} queued_mb={:.2} why_copy={:.1} why_off={:.1} write_rec_ms={:.2} write_other_ms={:.2} writes_timed={} \
         obj={:.1} obj_inplace={:.1} obj_inplace_mb={:.2} obj_queued={:.1} obj_queued_mb={:.2} \
         obj_why_copy={:.1} obj_why_flight={:.1} obj_why_off={:.1} apart={} met={:.2} full={:.2} check={}",
        u8::from(crate::sixty::cut(crate::sixty::CUT_PLACE)),
        u8::from(crate::sixty::cut(crate::sixty::CUT_OBJ_PLACE)),
        if PLACE.get().is_some() { "mapped" } else { "default" },
        n(here[ALL]),
        mb(here[BYTES]),
        mb(here[OWN_BYTES]),
        mb(here[LEFT_BYTES]),
        n(queued[0]),
        mb(queued[1]),
        why(Verdict::Copy),
        why(Verdict::Off),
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
        APART.over(crate::sixty::CUT_APART),
        n(here[MET]),
        n(here[FULL]),
        if ok { "ok" } else { "bad" },
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::VecDeque;

    /// Every thread's counts add up once, also those of threads that have ended, whose tallies the next ones take.
    #[test]
    fn c4native_tallies_add_up_over_threads_that_come_and_go() {
        // (This test's own counts among those of tests beside it: at least these, by a kind few use.)
        let mut taken = [0u64; KINDS];
        take_tallies(&mut taken);
        for _ in 0..3 {
            std::thread::scope(|s| {
                for _ in 0..4 {
                    s.spawn(|| {
                        let tally = Tally::new();
                        for _ in 0..10_000 {
                            tally.add(&[(ALL, 1), (LEFT_BYTES, 1 << 32)]);
                        }
                    });
                }
            });
        }
        let grown = take_tallies(&mut taken);
        assert!(grown[ALL] >= 120_000);
        assert_eq!(grown[LEFT_BYTES] >> 32, 120_000);
        assert_eq!(take_tallies(&mut taken)[LEFT_BYTES] >> 32, 0);
        let t = TALLIES.lock().unwrap_or_else(|e| e.into_inner());
        assert!(!t.1.is_empty() && t.1.len() <= t.0.len(), "{} of {} free", t.1.len(), t.0.len());
    }

    #[test]
    fn c3cpu_ranges_meet_where_they_share_a_byte() {
        for (a, b, both) in [
            ((0, 64), (64, 128), false),
            ((0, 65), (64, 128), true),
            ((10, 20), (0, SPAN), true),
            ((10, 20), (19, 20), true),
            ((SPAN - 1, SPAN), (0, SPAN - 1), false),
            ((SPAN - 1, SPAN), (0, SPAN), true),
        ] {
            let (a, b) = (range(a.0, a.1), range(b.0, b.1));
            assert_eq!((meet(a, b), meet(b, a), meet(a, 0), meet(0, b)), (both, both, false, false));
        }
    }

    /// Threads write ranges of one stripe at once, among them ones that
    /// meet: never two that meet, never more than there are places.
    #[test]
    fn c3cpu_no_two_ranges_that_meet_are_written_at_once() {
        let stripe = Stripe::new(0);
        let at_work: Vec<AtomicU32> = (0..SPAN / 16).map(|_| AtomicU32::new(0)).collect();
        let done = AtomicU64::new(0);
        std::thread::scope(|s| {
            for t in 0..12u64 {
                let (stripe, at_work, done) = (&stripe, &at_work, &done);
                s.spawn(move || {
                    let mut state = 0xC3C9 + t;
                    for _ in 0..20_000 {
                        state = state.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
                        let (a, b) = ((state >> 33) as usize % at_work.len(), (state >> 48) as usize % at_work.len());
                        let (a, b) = (a.min(b), (a.max(b) + 1).min(a.min(b) + 40));
                        let place = stripe.enter(range(a * 16, b * 16));
                        for w in &at_work[a..b] {
                            assert_eq!(w.fetch_add(1, SeqCst), 0, "another writes there");
                        }
                        for w in &at_work[a..b] {
                            w.fetch_sub(1, SeqCst);
                        }
                        stripe.leave(place);
                        done.fetch_add(1, Relaxed);
                    }
                });
            }
        });
        assert_eq!(done.load(Relaxed), 12 * 20_000);
        assert!(stripe.now.iter().all(|p| p.load(Relaxed) == 0));
    }

    /// The bytes of overlapping announcements end as the newest: writers
    /// count a word up, then announce a range that holds it and more.
    #[test]
    fn c3cpu_the_newest_bytes_of_every_announcement_stay() {
        let title: Vec<AtomicU64> = (0..3 * SPAN / 8).map(|_| AtomicU64::new(0)).collect();
        let card: Vec<AtomicU64> = (0..title.len()).map(|_| AtomicU64::new(0)).collect();
        let p = Place::new(0, 3 * SPAN, 0);
        std::thread::scope(|s| {
            for t in 0..8usize {
                let (title, card, p) = (&title, &card, &p);
                s.spawn(move || {
                    let mut state = 0x5EED + t as u64;
                    for _ in 0..30_000 {
                        state = state.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
                        let w = (state >> 40) as usize % title.len();
                        title[w].fetch_add(1, SeqCst);
                        let (from, to) = (w.saturating_sub((state >> 33) as usize % 30), (w + 1 + (state >> 36) as usize % 30).min(title.len()));
                        let left = p.write(from * 8, to * 8, || 1, |a, b| {
                            for i in a / 8..b / 8 {
                                card[i].store(title[i].load(Relaxed), Relaxed);
                            }
                        });
                        assert_eq!(left, to * 8);
                    }
                });
            }
        });
        let sum = |v: &[AtomicU64]| v.iter().map(|w| w.load(Relaxed)).collect::<Vec<_>>();
        assert_eq!(sum(&title), sum(&card));
        assert_eq!(sum(&title).iter().sum::<u64>(), 8 * 30_000);
    }

    #[test]
    fn a_buffer_objects_rule() {
        // An upload goes with 10, not finished: it could land over the write.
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
        assert_eq!(p.write(0, 1, || 50, |_, _| panic!()), 0);
        assert_eq!(p.write(3 * SPAN, 3 * SPAN + 1, || 50, |_, _| panic!()), 3 * SPAN);
        let mut parts = Vec::new();
        assert_eq!(p.write(7, 3 * SPAN + 1, || 51, |a, b| parts.push((a, b))), 3 * SPAN + 1);
        assert_eq!(parts, [(7, SPAN), (SPAN, 2 * SPAN), (2 * SPAN, 3 * SPAN), (3 * SPAN, 3 * SPAN + 1)]);
        // Past the heap: never in place.
        assert_eq!(p.write(4 * SPAN, 4 * SPAN + 1, || 51, |_, _| panic!()), 4 * SPAN);
    }

    /// A copy queued into a stripe stops the writes in place there, and only
    /// there, until its submission has finished.
    #[test]
    fn a_queued_copy_holds_its_stripes() {
        let p = Place::new(0, 4 * SPAN, 0);
        p.queued(SPAN + 5, 2 * SPAN + 1, 7);
        let mut bytes = 0;
        assert_eq!(p.write(10, 4 * SPAN, || 7, |a, b| bytes += b - a), SPAN);
        assert_eq!(bytes, SPAN - 10);
        assert_eq!(p.write(3 * SPAN, 4 * SPAN, || 7, |_, _| {}), 4 * SPAN);
        assert_eq!(p.write(2 * SPAN + 9, 4 * SPAN, || 7, |_, _| {}), 2 * SPAN + 9);
        assert_eq!(p.write(10, 4 * SPAN, || 8, |_, _| {}), 4 * SPAN);
    }

    /// The card's own ranges are as they were last set, on every thread.
    #[test]
    fn the_cards_own_ranges_are_the_last_set() {
        for round in 1..4usize {
            cards_own(&[(round, round + 1), (100 * round, 100 * round + 7)]);
            let here = || with_own(|own| own.to_vec());
            assert_eq!(here(), [(round, round + 1), (100 * round, 100 * round + 7)]);
            assert_eq!(std::thread::spawn(here).join().unwrap(), here());
        }
        cards_own(&[]);
        assert!(with_own(|own| own.is_empty()));
    }

    /// A range queued: its bytes once its thread has taken them.
    struct Copy {
        id: u64,
        from: usize,
        to: usize,
        bytes: Option<Vec<u32>>,
    }

    /// An announcement under way: cells `[at, to)` to go, the bytes taken of
    /// its next part and not yet written (whose stripe it holds), or its
    /// queued copy's id.
    struct Writer {
        at: usize,
        from: usize,
        to: usize,
        version: u32,
        part: Option<Vec<u32>>,
        copy: Option<u64>,
        off: bool,
    }

    struct Submission {
        number: u64,
        copies: Vec<Copy>,
        copied: bool,
        ran: bool,
        /// Per cell the newest version whose announcement had returned when
        /// it was cut.
        need: Vec<u32>,
    }

    /// What of the rule a run of the model leaves out, to show the model
    /// sees it.
    #[derive(Clone, Copy, PartialEq)]
    enum Without {
        Nothing,
        CopyMarks,
        Locks,
        /// The mark set only after the copy's bytes are taken.
        MarkFirst,
    }

    /// The model's heap: cells of [`CELL`] bytes, over enough stripes that a
    /// copy waiting somewhere does not refuse every write in place.
    const CELL: usize = 64;
    const CELLS: usize = 16 * SPAN / CELL;
    const PER: usize = SPAN / CELL;

    /// The title, the feed, the copy queue and the card as steps taken in
    /// any order: title threads write bytes and announce them, read title
    /// memory part by part and write it later; a submission is cut, its
    /// copies run, then its lists, then it finishes, several in the air at
    /// once; the cut `place` goes off and on. Each cell holds its version.
    /// `Err` if a submission ran with a cell older than one whose
    /// announcement had returned before its cut, or if the card does not end
    /// as title memory. Counts parts in place, queued behind a copy, queued
    /// with the cut off, and steps that met another's stripe.
    fn model(seed: u64, without: Without, seen: &mut [u64; 4]) -> Result<(), String> {
        let mut x = seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1;
        let mut next = move |n: usize| {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            (x >> 20) as usize % n
        };
        // (The marks are the real ones; a stripe held is a step's own here,
        // since a step of the model is no thread.)
        let p = Place::new(0, CELLS * CELL, 0);
        let mut holds = vec![false; CELLS / PER];
        let (mut title, mut card) = (vec![1u32; CELLS], vec![0u32; CELLS]);
        let mut need = vec![1u32; CELLS];
        let (mut version, mut id) = (1u32, 1u64);
        let (mut cut, mut finished) = (0u64, 0u64);
        // The first fill.
        let mut queued = vec![Copy { id, from: 0, to: CELLS, bytes: Some(title.clone()) }];
        let mut writers: Vec<Writer> = Vec::new();
        let mut air: VecDeque<Submission> = VecDeque::new();
        let steps = 600;
        for step in 0..steps + 8000 {
            // Past the steps: what is under way ends, with one more cut.
            let ending = step >= steps;
            if ending && writers.is_empty() && air.is_empty() && queued.is_empty() {
                break;
            }
            match if ending { 2 + next(9) } else { next(11) } {
                0 | 1 if writers.len() < 8 => {
                    // A title thread writes and announces.
                    let from = next(CELLS - 1);
                    let to = (from + 1 + next(if step % 3 == 0 { 2 * PER } else { 24 })).min(CELLS);
                    version += 1;
                    title[from..to].fill(version);
                    writers.push(Writer { at: from, from, to, version, part: None, copy: None, off: step / 50 % 4 == 3 });
                }
                2..=6 if !writers.is_empty() => {
                    // One of the threads goes on.
                    let k = next(writers.len());
                    let w = &mut writers[k];
                    let (stripe, end) = (w.at / PER, ((w.at / PER + 1) * PER).min(w.to));
                    let mut done = false;
                    if let Some(copy) = w.copy {
                        let on = queued.iter_mut().chain(air.iter_mut().flat_map(|s| s.copies.iter_mut())).find(|c| c.id == copy);
                        if let Some(c) = on {
                            c.bytes.get_or_insert_with(|| title[c.from..c.to].to_vec());
                        }
                        if without == Without::MarkFirst {
                            p.queued(w.at * CELL, w.to * CELL, cut);
                        }
                        done = true;
                    } else if let Some(bytes) = w.part.take() {
                        card[w.at..end].copy_from_slice(&bytes);
                        holds[stripe] = false;
                        seen[0] += 1;
                        w.at = end;
                        done = w.at == w.to;
                    } else {
                        let stripes = stripe..=(w.to - 1) / PER;
                        let queue = w.off || p.write(w.at * CELL, w.at * CELL + 1, || finished, |_, _| {}) == w.at * CELL;
                        let met = if queue { holds[stripes].iter().any(|&h| h) } else { holds[stripe] };
                        if met && without != Without::Locks {
                            seen[3] += 1;
                        } else if queue {
                            seen[if w.off { 2 } else { 1 }] += 1;
                            id += 1;
                            if !matches!(without, Without::CopyMarks | Without::MarkFirst) {
                                p.queued(w.at * CELL, w.to * CELL, cut);
                            }
                            queued.push(Copy { id, from: w.at, to: w.to, bytes: None });
                            w.copy = Some(id);
                        } else {
                            holds[stripe] = true;
                            w.part = Some(title[w.at..end].to_vec());
                        }
                    }
                    if done {
                        // The announcement returns.
                        let w = writers.swap_remove(k);
                        need[w.from..w.to].iter_mut().for_each(|n| *n = (*n).max(w.version));
                    }
                }
                7 if air.len() < 3 => {
                    // Cut: the copies taken, their bytes waited for.
                    let mut copies = std::mem::take(&mut queued);
                    cut += 1;
                    for c in &mut copies {
                        c.bytes.get_or_insert_with(|| title[c.from..c.to].to_vec());
                    }
                    air.push_back(Submission { number: cut, copies, copied: false, ran: false, need: need.clone() });
                }
                8 => {
                    if let Some(s) = air.iter_mut().find(|s| !s.copied) {
                        for c in &s.copies {
                            card[c.from..c.to].copy_from_slice(c.bytes.as_ref().unwrap());
                        }
                        s.copied = true;
                    }
                }
                9 => {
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

    /// Whatever the order of announcements, bytes written, cuts, copies and
    /// landings, every submission reads what was announced before its cut or
    /// newer, and the card ends as title memory; with any part of the rule
    /// left out the same model fails.
    #[test]
    fn every_order_of_steps_gives_each_submission_its_bytes() {
        const SEEDS: u64 = 600;
        let mut seen = [0u64; 4];
        for seed in 1..=SEEDS {
            if let Err(e) = model(seed, Without::Nothing, &mut seen) {
                panic!("seed {seed}: {e}");
            }
        }
        assert!(seen.iter().all(|&n| n > 100), "in place, behind a copy, off, a stripe held: {seen:?}");
        for (what, without) in
            [("copy marks", Without::CopyMarks), ("locks", Without::Locks), ("marks before the bytes", Without::MarkFirst)]
        {
            let failed = (1..=SEEDS).filter(|&seed| model(seed, without, &mut [0; 4]).is_err()).count();
            assert!(failed > 0, "the model does not see the {what} left out");
        }
    }

    /// Threads that announce overlapping ranges at once, some of them
    /// queued, with a sender that cuts beside them: the card's side ends as
    /// title memory.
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
        let feed: Mutex<Queue> = Mutex::new((1, Vec::new()));
        let (finished, versions, stop) = (AtomicU64::new(1), AtomicU32::new(0), AtomicBool::new(false));
        let words = |from: usize, to: usize| -> Vec<u32> { title[from..to].iter().map(|w| w.load(SeqCst)).collect() };
        let land = |at: usize, words: &[u32]| words.iter().enumerate().for_each(|(i, &w)| card[at + i].store(w, SeqCst));
        let in_place: usize = std::thread::scope(|s| {
            let sender = s.spawn(|| {
                loop {
                    let last = stop.load(SeqCst);
                    let (number, copies) = {
                        let mut f = feed.lock().unwrap();
                        f.0 += 1;
                        (f.0, std::mem::take(&mut f.1))
                    };
                    for (at, words) in copies {
                        land(at, &words);
                    }
                    finished.store(number, SeqCst);
                    if last {
                        return;
                    }
                }
            });
            let writers: Vec<_> = (0..4u64)
                .map(|t| {
                    let (title, p, feed, finished, versions, words, land) = (&title, &p, &feed, &finished, &versions, &words, &land);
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
                            // One in 16 as with the cut off.
                            let at = if x >> 50 & 15 == 0 {
                                from
                            } else {
                                p.write(from, to, || finished.load(SeqCst), |a, b| {
                                    let taken = words(a, b);
                                    if x & 7 == 0 {
                                        std::thread::yield_now();
                                    }
                                    land(a, &taken);
                                })
                            };
                            in_place += at - from;
                            if at < to {
                                let mut f = feed.lock().unwrap();
                                p.queued(at, to, f.0);
                                f.1.push((at, words(at, to)));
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
                let to_card = |a: usize, b: usize| super::super::take(title.as_ptr() as usize + a, p.at(a), b - a);
                assert_eq!(p.write(from, to, || round, to_card), to);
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
