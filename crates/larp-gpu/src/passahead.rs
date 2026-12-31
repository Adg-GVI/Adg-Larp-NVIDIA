//! C3DROPIT, `CUT_PASS_AHEAD` (docs/topics/dropit-ports.md, the heap pass): the once-a-frame
//! pass over the heap's buffer views that shaders pick by index (`crate::draw::State::heap_pass`)
//! made ahead of the frame, on a thread of its own.
//!
//! After DropItLikeItsHot (github.com/RicerBoy/DropItLikeItsHot, GPL-3.0-or-later; its
//! `viewpass.rs`, `LARP_VIEW_PASS_AHEAD` and `LARP_VIEW_PASS_CATCHUP`), there from dsvk/bandaid
//! (GPL-3.0-or-later; its `heapahead.rs`).
//!
//! Without the cut the pass runs inside the first list of a frame that asks for the heap's strides,
//! on the thread that translates it. With it:
//!
//! - **Begin.** At the title's present, once every list of the ended frame is sent ([`kick`]), the
//!   thread here makes the next frame's pass. A pass only asks things of a list for its submission
//!   (host copies brought up to date or held) and records no command, so it is made into a
//!   closed host list that never runs, the bag.
//! - **Ask.** A list that asks is marked with the place of its ask ([`serves`],
//!   `HostList::await_pass`).
//! - **Send.** Where a submission is about to be sent, on whichever queue and also when a queue
//!   lets go a part it held ([`sending`]), the first marked one takes what is in the bag, at the
//!   place of its ask: what it would hold had it made the pass. A pass not finished is waited for;
//!   one not even begun after [`STAND_MOST`] (the thread has no processor) is made there instead.
//! - **Catch-up.** A slot written after the pass took its look would be read with its old view for a
//!   frame (theirs: one-frame T-poses). Every submission with a marked list first looks at the
//!   slots named since, and asks what they read. An ask that sees such slots wakes the thread
//!   here to do it sooner, so that little is left for the submitting thread.
//! - **A present during a pass** has that one dropped and another made, as its look is a frame old.
//!
//! The cut is read at a present, for the whole next frame. A marked list sent when no pass was
//! made for it (its cut went off, or the thread had no list) has one made there. So each frame
//! whose lists ask has one pass, whenever the cut turns.
//!
//! **Locks**, outermost first: `crate::queue`'s, [`SENDING`], [`STATE`] or the heap's picks, the
//! lists'. The pass takes none of `crate::queue`'s, so a submission may wait for it under them.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::sync::{Condvar, Mutex, MutexGuard, OnceLock};
use std::time::{Duration, Instant};

use crate::askwhy::{Ask, Who};
use crate::descriptor::host::HostHeap;
use crate::host::HostList;
use crate::list::Detached;
use crate::object::This;

/// Frames without an ask after which no pass is made ahead until the next ask.
const QUIET_MOST: u32 = 8;
/// Presents with the cut off after which the heap is let go and the hooks go back to one load.
const OFF_MOST: u32 = 64;
/// How long a submission waits for a pass the thread has not begun, before it makes it itself.
const STAND_MOST: Duration = Duration::from_millis(20);
/// Between two lines.
const LINE_EVERY: Duration = Duration::from_secs(5);

/// A reference to a title descriptor heap: it lives while a pass over it may run.
struct HeapRef(usize);

impl HeapRef {
    /// `heap`: a live heap.
    fn new(heap: usize) -> HeapRef {
        crate::object::add_ref(heap as This);
        HeapRef(heap)
    }

    fn get(&self) -> &crate::descriptor::Heap {
        crate::descriptor::heap(self.0 as This)
    }
}

impl Clone for HeapRef {
    fn clone(&self) -> HeapRef {
        HeapRef::new(self.0)
    }
}

impl Drop for HeapRef {
    fn drop(&mut self) {
        crate::object::release_boxed::<crate::descriptor::Heap>(self.0 as This);
    }
}

/// A pass made and not yet given to a list.
struct Bag {
    list: Detached,
    /// `crate::bufobj::opened` before the pass.
    opened: u64,
}

// SAFETY: D3D12 objects are free-threaded, and what else a host list holds is behind its own locks
// and goes from thread to thread with every submission's lists; one thread at a time has the bag.
unsafe impl Send for Bag {}

impl Bag {
    fn new() -> Option<Bag> {
        let opened = crate::bufobj::opened();
        crate::list::spare_list().map(|list| Bag { list: Detached::own(list), opened })
    }

    /// What was asked of the bag is `list`'s from here on.
    fn give(self, list: &HostList) {
        list.adopt_pass(self.list.host(), crate::bufobj::opened() != self.opened);
        self.back();
    }

    /// The host list goes back to those kept for reuse, with nothing in it.
    fn back(self) {
        crate::list::recycle(vec![self.list], &[0]);
    }
}

/// Where the frame's pass is.
enum Stage<B> {
    /// None is made ahead for this frame.
    Idle,
    /// The thread is to make it.
    Asked,
    /// The thread makes it.
    Running,
    /// It waits for the first marked list.
    Ready(B),
    /// A list took it.
    Sent,
    /// The thread had no host list for it.
    Failed,
}

/// What becomes of the pass being made, once it ends.
#[derive(Clone, Copy, PartialEq)]
enum After {
    Keep,
    /// A present came meanwhile: dropped, and another made.
    Again,
    /// A present came with the cut off: dropped.
    Drop,
}

/// What a marked list about to be sent has to do.
enum Take<B> {
    /// Wait for the pass, and ask again.
    Wait,
    /// The pass is the list's.
    Give(B),
    /// Nothing: an earlier list had it.
    Had,
    /// Make it itself.
    Make,
}

/// The states of the pass, over references to heaps `H` and bags `B`.
struct Ahead<H, B> {
    stage: Stage<B>,
    after: After,
    /// The heap whose passes are made ahead, and another that was asked of since the present.
    heap: Option<H>,
    other: Option<H>,
    /// Heaps no longer used, to be let go without the lock.
    gone: Vec<H>,
    /// This frame's asks of `heap` are served by a pass ahead.
    covered: bool,
    /// Asks of `heap` since the present; presents since the last frame that had any; presents
    /// since the cut was on.
    asks: u32,
    quiet: u32,
    off: u32,
    /// The thread is to look at the slots written since the pass.
    poked: bool,
    totals: [u64; TOTALS],
}

const TOTALS: usize = 16;
// Presents; those whose frame a pass ahead covers.
const FRAMES: usize = 0;
const COVERED: usize = 1;
/// Passes made ahead = sent + dropped + one waiting; of the dropped, those a present came during.
const MADE: usize = 2;
const SENT: usize = 3;
const DROPPED: usize = 4;
const AGAIN: usize = 5;
/// Passes a marked list had made for it at its submission.
const AT_SEND: usize = 6;
/// Asks served by a pass ahead.
const SERVED: usize = 7;
// Submissions that waited for a pass, and how long (us).
const STOOD: usize = 8;
const STOOD_US: usize = 9;
// Slots caught up by the thread here and by submitting threads, and the time (us).
const CAUGHT: usize = 10;
const CAUGHT_US: usize = 11;
const CAUGHT_SEND: usize = 12;
const CAUGHT_SEND_US: usize = 13;
// Submissions with a marked list.
const MARKED: usize = 14;
/// Of the passes made at a submission, those the thread had not begun in [`STAND_MOST`].
const LATE: usize = 15;

impl<H, B> Ahead<H, B> {
    const fn new() -> Self {
        Ahead {
            stage: Stage::Idle,
            after: After::Keep,
            heap: None,
            other: None,
            gone: Vec::new(),
            covered: false,
            asks: 0,
            quiet: 0,
            off: 0,
            poked: false,
            totals: [0; TOTALS],
        }
    }

    /// A list asks for a heap's strides (`is`: whether a reference is to that heap; `new`: one).
    /// Whether a pass ahead serves it.
    fn serves(&mut self, is: impl Fn(&H) -> bool, new: impl FnOnce() -> H) -> bool {
        if self.heap.as_ref().is_some_and(&is) {
            self.asks += 1;
            self.totals[SERVED] += u64::from(self.covered);
            return self.covered;
        }
        if !self.other.as_ref().is_some_and(&is) {
            self.gone.extend(self.other.replace(new()));
        }
        false
    }

    /// A present, every list of the ended frame sent; `on`: the cut. The ended frame's pass if no
    /// list took it.
    fn kick(&mut self, on: bool) -> Option<B> {
        self.totals[FRAMES] += 1;
        // Another heap takes over once this one is not asked of.
        match (self.asks, self.other.take()) {
            (0, Some(other)) => {
                self.gone.extend(self.heap.replace(other));
                self.quiet = 0;
            }
            (asks, other) => {
                self.gone.extend(other);
                self.quiet = if asks > 0 { 0 } else { self.quiet.saturating_add(1) };
            }
        }
        self.asks = 0;
        self.off = if on { 0 } else { self.off.saturating_add(1) };
        self.covered = on && self.heap.is_some() && self.quiet < QUIET_MOST;
        self.totals[COVERED] += u64::from(self.covered);
        if matches!(self.stage, Stage::Running) {
            self.after = if self.covered { After::Again } else { After::Drop };
            return None;
        }
        let next = if self.covered { Stage::Asked } else { Stage::Idle };
        match std::mem::replace(&mut self.stage, next) {
            Stage::Ready(bag) => {
                self.totals[DROPPED] += 1;
                Some(bag)
            }
            _ => None,
        }
    }

    /// The thread takes the pass to make, if one is asked for: the heap.
    fn begin(&mut self) -> Option<H>
    where
        H: Clone,
    {
        if !matches!(self.stage, Stage::Asked) {
            return None;
        }
        let heap = self.heap.clone()?;
        (self.stage, self.after) = (Stage::Running, After::Keep);
        Some(heap)
    }

    /// The thread made the pass (none: it had no host list). The one to drop, if it is not the
    /// frame's any more.
    fn made(&mut self, bag: Option<B>) -> Option<B> {
        self.totals[MADE] += u64::from(bag.is_some());
        let dropped = match self.after {
            After::Keep => {
                self.stage = bag.map_or(Stage::Failed, Stage::Ready);
                return None;
            }
            After::Again => {
                self.stage = Stage::Asked;
                self.totals[AGAIN] += 1;
                bag
            }
            After::Drop => {
                self.stage = Stage::Idle;
                bag
            }
        };
        self.totals[DROPPED] += u64::from(dropped.is_some());
        dropped
    }

    /// A marked list is about to be sent.
    fn take(&mut self) -> Take<B> {
        match std::mem::replace(&mut self.stage, Stage::Sent) {
            stage @ (Stage::Asked | Stage::Running) => {
                self.stage = stage;
                Take::Wait
            }
            Stage::Ready(bag) => {
                self.totals[SENT] += 1;
                Take::Give(bag)
            }
            Stage::Sent => Take::Had,
            Stage::Idle | Stage::Failed => {
                self.totals[AT_SEND] += 1;
                Take::Make
            }
        }
    }

    /// A submission waited [`STAND_MOST`]: a pass the thread has not begun is its own to make.
    fn overdue(&mut self) -> bool {
        let overdue = matches!(self.stage, Stage::Asked);
        if overdue {
            self.stage = Stage::Sent;
            self.totals[AT_SEND] += 1;
            self.totals[LATE] += 1;
        }
        overdue
    }

    /// Whether the passes made are those sent, those dropped and the one that waits, and the
    /// thread here ran `own` of them (one more while it makes one).
    fn adds_up(&self, own: u64) -> bool {
        let t = &self.totals;
        let waits = u64::from(matches!(self.stage, Stage::Ready(_)));
        let running = u64::from(matches!(self.stage, Stage::Running));
        t[MADE] == t[SENT] + t[DROPPED] + waits && (t[MADE]..=t[MADE] + running).contains(&own) && t[COVERED] <= t[FRAMES]
    }
}

static STATE: Mutex<Ahead<HeapRef, Bag>> = Mutex::new(Ahead::new());
/// Something for the thread here to do.
static WORK: Condvar = Condvar::new();
/// The thread here ended a pass.
static DONE: Condvar = Condvar::new();
/// The cut is on, or was until a moment ago: without it, the hooks do one load.
static LIVE: AtomicBool = AtomicBool::new(false);
/// Held from where a submission takes the pass until it is sent, so that no other with a marked
/// list overtakes it on another queue.
static SENDING: Mutex<()> = Mutex::new(());
/// C3HUNT: the longest catch-up at a submission since the line (us).
static SEND_TOP: AtomicU64 = AtomicU64::new(0);
/// The longest wait of a submission for a pass since the last line (us).
static STOOD_MAX: AtomicU64 = AtomicU64::new(0);

/// What the marked list about to be sent has to do (never [`Take::Wait`]: the pass is waited for,
/// one not begun no longer than `most`), and how long it waited, if it did.
fn take_waiting<'a, H, B>(
    state: &'a Mutex<Ahead<H, B>>,
    done: &Condvar,
    most: Duration,
) -> (MutexGuard<'a, Ahead<H, B>>, Take<B>, Option<Duration>) {
    let mut s = state.lock().unwrap_or_else(|e| e.into_inner());
    let mut since = None;
    loop {
        let taken = match s.take() {
            Take::Wait => {
                let since = *since.get_or_insert_with(Instant::now);
                let left = most.saturating_sub(since.elapsed());
                if !left.is_zero() {
                    s = done.wait_timeout(s, left).unwrap_or_else(|e| e.into_inner()).0;
                    continue;
                }
                if !s.overdue() {
                    // The thread makes it: it ends, and is told.
                    s = done.wait(s).unwrap_or_else(|e| e.into_inner());
                    continue;
                }
                Take::Make
            }
            taken => taken,
        };
        return (s, taken, since.map(|at| at.elapsed()));
    }
}

/// A present ([`Ahead::kick`]), and who is to know of it is told: the thread of a pass asked for,
/// and a submission that waits for one no longer to come.
fn present<H, B>(s: &mut Ahead<H, B>, on: bool, work: &Condvar, done: &Condvar) -> Option<B> {
    let unsent = s.kick(on);
    match s.stage {
        Stage::Asked => work.notify_one(),
        Stage::Running => {}
        _ => done.notify_all(),
    }
    unsent
}

fn state() -> MutexGuard<'static, Ahead<HeapRef, Bag>> {
    STATE.lock().unwrap_or_else(|e| e.into_inner())
}

/// A list about to be given the strides of title heap `heap` (`host` its host side) asks for the
/// frame's pass: whether one made ahead serves it. The list is then marked
/// (`HostList::await_pass`); else the pass runs inside a list, as without the cut.
pub(crate) fn serves(heap: usize, host: &HostHeap) -> bool {
    if !LIVE.load(Relaxed) {
        if !crate::sixty::cut(crate::sixty::CUT_PASS_AHEAD) {
            return false;
        }
        LIVE.store(true, Relaxed);
    }
    let mut s = state();
    if !s.serves(|h| h.0 == heap, || HeapRef::new(heap)) {
        return false;
    }
    // Slots written since the pass looked: the thread here catches them up before the list is
    // sent. (A pass not begun sees them itself. C3OPEN: the entries of the title's persistent
    // tables, which the look leaves out, do not wake it.)
    let tables = crate::tablefill::persistent_slots(crate::descriptor::heap(heap as This)).unwrap_or_default();
    if !s.poked && !matches!(s.stage, Stage::Asked) && host.buffer_changes_beside(&tables) {
        s.poked = true;
        WORK.notify_one();
    }
    true
}

/// The host lists `runs` are about to be sent together, in this order: the first that awaits a pass
/// is given it, and what slots written since it read. What comes back is held until they are sent.
pub(crate) fn sending<'a>(mut runs: impl Iterator<Item = &'a HostList>) -> Option<MutexGuard<'static, ()>> {
    if !LIVE.load(Relaxed) {
        return None;
    }
    let list = runs.find(|l| l.awaits_pass())?;
    let _place = crate::submitzones::enter(crate::submitzones::Place::Passes); // C3HUNT
    let turn = SENDING.lock().unwrap_or_else(|e| e.into_inner());
    let (mut s, taken, stood) = take_waiting(&STATE, &DONE, STAND_MOST);
    s.totals[MARKED] += 1;
    if let Some(stood) = stood {
        let us = stood.as_micros() as u64;
        s.totals[STOOD] += 1;
        s.totals[STOOD_US] += us;
        STOOD_MAX.fetch_max(us, Relaxed);
    }
    let heap = s.heap.clone();
    drop(s);
    let Some(heap) = heap else { return Some(turn) };
    let Some(host) = heap.get().host() else { return Some(turn) };
    let mut bag = match taken {
        Take::Give(bag) => Some(bag),
        Take::Make => {
            let bag = Bag::new();
            let into = bag.as_ref().map_or(list, |b| b.list.host());
            crate::draw::State::heap_pass(heap.get(), host, Some(into), number());
            bag
        }
        Take::Had | Take::Wait => None,
    };
    let started = Instant::now();
    let slots = crate::draw::State::heap_pass(heap.get(), host, None, 0);
    let caught = crate::draw::State::heap_caught(host);
    if !caught.is_empty() {
        bag = bag.or_else(Bag::new);
        let into = bag.as_ref().map_or(list, |b| b.list.host());
        for (shadow, from, to) in &caught {
            shadow.refresh(into, *from, to - from, Ask::sized(Who::HeapViews, to - from));
        }
    }
    if let Some(bag) = bag {
        bag.give(list);
    }
    let us = started.elapsed().as_micros() as u64;
    let mut s = state();
    SEND_TOP.fetch_max(us, Relaxed);
    s.totals[CAUGHT_SEND] += slots as u64;
    s.totals[CAUGHT_SEND_US] += us;
    drop(s);
    Some(turn)
}

/// The title's present, with every list of the ended frame sent: the next frame's pass begins, if
/// the cut is on and the title asks for passes; and the lines.
pub(crate) fn kick() {
    let live = LIVE.load(Relaxed);
    if !live && !said() {
        return;
    }
    let on = live && crate::sixty::cut(crate::sixty::CUT_PASS_AHEAD) && thread_up();
    let mut s = state();
    let lines = if said() { lines(&s) } else { None };
    let unsent = present(&mut *s, on, &WORK, &DONE);
    if live && s.off > OFF_MOST && matches!(s.stage, Stage::Idle) {
        LIVE.store(false, Relaxed);
        let heaps = [s.heap.take(), s.other.take()];
        s.gone.extend(heaps.into_iter().flatten());
    }
    let gone = std::mem::take(&mut s.gone);
    drop(s);
    drop(gone);
    if let Some(bag) = unsent {
        bag.back();
    }
    for line in lines.into_iter().flatten() {
        tracing::info!(target: "larp_gpu::dropit", "{line}");
    }
}

/// The number of a pass made ahead (its "frame" in `State::heap_pass`): none is a frame's, all are
/// [`NUMBERS`] and up.
fn number() -> u64 {
    static NEXT: AtomicU64 = AtomicU64::new(NUMBERS);
    NEXT.fetch_add(1, Relaxed)
}
pub(crate) const NUMBERS: u64 = 1 << 63;

/// Whether the thread here runs, started at the first call.
fn thread_up() -> bool {
    static UP: OnceLock<bool> = OnceLock::new();
    *UP.get_or_init(|| {
        let started = std::thread::Builder::new().name(THREAD.into()).spawn(run);
        if let Err(e) = &started {
            tracing::warn!("heap pass ahead: its thread could not be started ({e}); the pass stays inside the lists");
        }
        started.is_ok()
    })
}

pub(crate) const THREAD: &str = "larp-heap-pass";

/// The thread: passes, and between them the slots written since. It never ends; the process ends it.
fn run() {
    crate::host::frame_thread();
    loop {
        let (heap, pass) = {
            let mut s = state();
            loop {
                if let Some(heap) = s.begin() {
                    s.poked = false;
                    break (heap, true);
                }
                if std::mem::take(&mut s.poked)
                    && let Some(heap) = s.heap.clone()
                {
                    break (heap, false);
                }
                let _noted = crate::stall::doing(crate::stall::Doing::Idle, 0);
                s = WORK.wait(s).unwrap_or_else(|e| e.into_inner());
            }
        };
        let worked = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| if pass { make(&heap) } else { catch_up(&heap) }));
        if worked.is_err() {
            crate::host::fail(format_args!("the thread of the heap pass made ahead panicked"));
        }
    }
}

/// One pass over `heap` into a bag, for the frame that began.
fn make(heap: &HeapRef) {
    let _zone = larp_tracy::zone!("the heap pass made ahead");
    let bag = heap.get().host().and_then(|host| {
        let bag = Bag::new()?;
        crate::draw::State::heap_pass(heap.get(), host, Some(bag.list.host()), number());
        Some(bag)
    });
    let unused = state().made(bag);
    DONE.notify_all();
    if let Some(bag) = unused {
        bag.back();
    }
}

/// The slots of `heap` written since the last look, looked at now; the next submission with a
/// marked list asks what they read.
fn catch_up(heap: &HeapRef) {
    let _zone = larp_tracy::zone!("the heap pass made ahead: slots written since");
    let Some(host) = heap.get().host() else { return };
    let started = Instant::now();
    let slots = crate::draw::State::heap_pass(heap.get(), host, None, 0);
    let us = started.elapsed().as_micros() as u64;
    let mut s = state();
    s.totals[CAUGHT] += slots as u64;
    s.totals[CAUGHT_US] += us;
}

/// Whole passes and their microseconds, by thread: the one here, larp's companions, the title's
/// (its submissions' own passes among them).
static RAN: [AtomicU64; 6] = [const { AtomicU64::new(0) }; 6];

/// A whole pass ran `us` on this thread (`State::heap_pass`).
pub(crate) fn ran(us: u64) {
    let thread = std::thread::current();
    let by = match thread.name() {
        Some(THREAD) => 0,
        Some(name) if name.starts_with("larp-rec-") => 1,
        _ => 2,
    };
    RAN[2 * by].fetch_add(1, Relaxed);
    RAN[2 * by + 1].fetch_add(us, Relaxed);
}

/// Whether the run says the lines: one of the two cuts is on in some part of it.
fn said() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        [crate::sixty::CUT_PASS_AHEAD, crate::sixty::CUT_QUICK].into_iter().any(crate::sixty::cut_asked)
    })
}

/// The lines of the two cuts, every [`LINE_EVERY`] (`s` before this present's kick).
fn lines(s: &Ahead<HeapRef, Bag>) -> Option<[String; 2]> {
    static LAST: Mutex<Option<(Instant, [u64; TOTALS], [u64; 6])>> = Mutex::new(None);
    let mut last = LAST.lock().unwrap_or_else(|e| e.into_inner());
    let ran = RAN.each_ref().map(|n| n.load(Relaxed));
    let now = Instant::now();
    let Some((at, before, ran_before)) = *last else {
        *last = Some((now, s.totals, ran));
        return None;
    };
    if now - at < LINE_EVERY {
        return None;
    }
    *last = Some((now, s.totals, ran));
    let n: [u64; TOTALS] = std::array::from_fn(|i| s.totals[i] - before[i]);
    let r: [u64; 6] = std::array::from_fn(|i| ran[i] - ran_before[i]);
    let frames = n[FRAMES].max(1) as f64;
    let each = |n: u64| n as f64 / frames;
    let ms = |us: u64| us as f64 / 1e3 / frames;
    // C3HUNT: in a dev build, why passes looked at every slot.
    #[cfg(feature = "monitors")]
    let (why, adds_up) = crate::draw::passwhy::line();
    #[cfg(not(feature = "monitors"))]
    let (why, adds_up) = ("", true);
    let pass = format!(
        "c3dropit pass: frames={} on={:.2} own_ms={:.2} rec_ms={:.2} title_ms={:.2} made={} sent={} dropped={} again={} at_send={} late={} \
         inside={} served={:.1} marked={:.1} stood={} stood_ms={:.3} stood_max={:.1} caught={:.1} caught_ms={:.2} \
         caught_send={:.1} send_ms={:.2} send_top_ms={:.2}{why} check={}",
        n[FRAMES],
        each(n[COVERED]),
        ms(r[1]),
        ms(r[3]),
        ms(r[5]),
        n[MADE],
        n[SENT],
        n[DROPPED],
        n[AGAIN],
        n[AT_SEND],
        n[LATE],
        (r[2] + r[4]).saturating_sub(n[AT_SEND]),
        each(n[SERVED]),
        each(n[MARKED]),
        n[STOOD],
        ms(n[STOOD_US]),
        STOOD_MAX.swap(0, Relaxed) as f64 / 1e3,
        each(n[CAUGHT]),
        ms(n[CAUGHT_US]),
        each(n[CAUGHT_SEND]),
        ms(n[CAUGHT_SEND_US]),
        SEND_TOP.swap(0, Relaxed) as f64 / 1e3,
        if s.adds_up(ran[0]) && adds_up { "ok" } else { "off" },
    );
    Some([pass, crate::draw::heapquick::line(frames)])
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A heap by number; a bag by the present it was begun after and its heap.
    type Model = Ahead<u32, (u64, u32)>;

    fn ask(m: &mut Model, heap: u32) -> bool {
        m.serves(|h| *h == heap, || heap)
    }

    fn pass(m: &mut Model) -> bool {
        let Some(heap) = m.begin() else { return false };
        let frame = m.totals[FRAMES];
        m.made(Some((frame, heap)));
        true
    }

    #[test]
    fn a_frame_after_the_first_ask_is_served_ahead_and_sent_once() {
        let mut m = Model::new();
        assert!(!ask(&mut m, 7), "the first frame has its pass inside its list");
        assert!(m.kick(true).is_none());
        assert!(ask(&mut m, 7) && ask(&mut m, 7));
        assert!(matches!(m.take(), Take::Wait));
        assert!(pass(&mut m));
        assert!(matches!(m.take(), Take::Give((1, 7))));
        assert!(matches!(m.take(), Take::Had));
        // Nothing asks: the next frame's pass is dropped unsent, and after some frames none is made.
        m.kick(true);
        assert!(pass(&mut m));
        assert_eq!(m.kick(true), Some((2, 7)));
        for _ in 0..QUIET_MOST {
            m.kick(true);
        }
        assert!(!pass(&mut m) && !ask(&mut m, 7));
        m.kick(true);
        assert!(ask(&mut m, 7) && pass(&mut m));
        assert!(m.adds_up(m.totals[MADE]));
    }

    #[test]
    fn a_present_during_a_pass_has_it_made_again() {
        let mut m = Model::new();
        ask(&mut m, 7);
        m.kick(true);
        assert!(ask(&mut m, 7));
        assert_eq!(m.begin(), Some(7));
        m.kick(true);
        assert!(matches!(m.take(), Take::Wait));
        assert_eq!(m.made(Some((1, 7))), Some((1, 7)), "the old look is dropped");
        assert!(matches!(m.take(), Take::Wait));
        assert!(pass(&mut m));
        assert!(matches!(m.take(), Take::Give((2, 7))));
        // With the cut off at that present, a list marked before has its pass made at its submission.
        m.kick(true);
        assert!(ask(&mut m, 7));
        assert_eq!(m.begin(), Some(7));
        m.kick(false);
        assert!(!ask(&mut m, 7));
        assert!(matches!(m.take(), Take::Wait));
        assert!(m.made(Some((3, 7))).is_some());
        assert!(matches!(m.take(), Take::Make) && matches!(m.take(), Take::Had));
        assert!(m.adds_up(m.totals[MADE]));
    }

    /// A submission waits for a pass asked for and not begun, and a present with the cut off takes
    /// the pass back: the submission is told, and makes it.
    #[test]
    fn a_submission_is_told_of_a_pass_taken_back() {
        let mut m = Model::new();
        ask(&mut m, 7);
        m.kick(true);
        assert!(ask(&mut m, 7));
        let (state, work, done) = (Mutex::new(m), Condvar::new(), Condvar::new());
        std::thread::scope(|scope| {
            let (told, tell) = std::sync::mpsc::channel();
            let (state, done) = (&state, &done);
            scope.spawn(move || {
                let (s, taken, _) = take_waiting(state, done, Duration::from_secs(3600));
                told.send((matches!(taken, Take::Make), s.totals[LATE])).unwrap();
            });
            // (It waits by then.)
            std::thread::sleep(Duration::from_millis(300));
            assert!(present(&mut *state.lock().unwrap(), false, &work, done).is_none());
            let told = tell.recv_timeout(Duration::from_secs(10));
            if told.is_err() {
                // So that the test ends with its failure and not in the wait.
                done.notify_all();
            }
            assert_eq!(told, Ok((true, 0)), "the submission still waits");
        });
        assert!(matches!(state.lock().unwrap().take(), Take::Had));
    }

    /// The thread does not come to a pass asked for: the submission makes it after the bound, and
    /// the thread then finds nothing to make. One it has begun is waited for past the bound.
    #[test]
    fn a_pass_not_begun_is_made_by_the_submission() {
        let mut m = Model::new();
        ask(&mut m, 7);
        m.kick(true);
        assert!(ask(&mut m, 7));
        let (state, done) = (Mutex::new(m), Condvar::new());
        let most = Duration::from_millis(5);
        let (mut s, taken, stood) = take_waiting(&state, &done, most);
        assert!(matches!(taken, Take::Make) && stood.is_some_and(|t| t >= most));
        assert_eq!((s.totals[LATE], s.totals[AT_SEND], s.begin()), (1, 1, None));
        s.kick(true);
        assert!(ask(&mut s, 7) && s.begin() == Some(7));
        drop(s);
        std::thread::scope(|scope| {
            scope.spawn(|| {
                std::thread::sleep(Duration::from_millis(60));
                assert!(state.lock().unwrap().made(Some((2, 7))).is_none());
                done.notify_all();
            });
            let (s, taken, stood) = take_waiting(&state, &done, most);
            assert!(matches!(taken, Take::Give((2, 7))) && stood.is_some());
            assert_eq!(s.totals[LATE], 1);
        });
    }

    #[test]
    fn another_heap_takes_over_once_the_first_is_not_asked_of() {
        let mut m = Model::new();
        ask(&mut m, 7);
        m.kick(true);
        assert!(ask(&mut m, 7) && !ask(&mut m, 8));
        m.kick(true);
        assert_eq!(m.heap, Some(7));
        assert!(!ask(&mut m, 8));
        m.kick(true);
        assert_eq!((m.heap, std::mem::take(&mut m.gone)), (Some(8), vec![8, 7]));
        assert!(ask(&mut m, 8));
    }

    /// Any order of presents, asks, submissions, passes and turns of the cut: the marked lists sent
    /// after a present have one pass between them, the first has it, and its look is no older than
    /// that present; nothing is lost or given twice.
    #[test]
    fn one_pass_a_frame_whatever_comes_when() {
        let mut seed = 0x9e37_79b9_7f4a_7c15u64;
        let mut next = move |n: u64| {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed % n
        };
        let mut m = Model::new();
        let mut on = true;
        // The marked lists not sent yet; the pass under way; passes the frame's lists had.
        let (mut marked, mut running, mut had) = (0u32, None::<(u64, u32)>, 0u32);
        let (mut gave, mut made_at_send, mut inside, mut late) = (0u32, 0u32, 0u32, 0u64);
        for _ in 0..200_000 {
            match next(8) {
                0 => {
                    if next(40) == 0 {
                        on = !on;
                    }
                    m.kick(on);
                    had = 0;
                }
                1 | 2 => {
                    if ask(&mut m, 1 + u32::from(next(400) == 0)) {
                        marked += 1;
                    } else {
                        inside += 1;
                    }
                }
                3 | 4 => {
                    if running.is_none()
                        && let Some(heap) = m.begin()
                    {
                        running = Some((m.totals[FRAMES], heap));
                    }
                }
                5 => {
                    if let Some(bag) = running.take() {
                        // (Sometimes the thread has no host list.)
                        m.made((next(30) != 0).then_some(bag));
                    }
                }
                _ => {
                    if marked == 0 {
                        continue;
                    }
                    match m.take() {
                        Take::Wait => {
                            assert!(running.is_some() || matches!(m.stage, Stage::Asked), "a wait nothing ends");
                            // (Sometimes the bound is reached.)
                            if next(6) == 0 && m.overdue() {
                                had += 1;
                                late += 1;
                                marked -= 1;
                            }
                        }
                        Take::Give((frame, heap)) => {
                            assert_eq!((frame, Some(heap)), (m.totals[FRAMES], m.heap), "a look from before the present");
                            had += 1;
                            gave += 1;
                            marked -= 1;
                        }
                        Take::Make => {
                            had += 1;
                            made_at_send += 1;
                            marked -= 1;
                        }
                        Take::Had => marked -= 1,
                    }
                    assert!(had <= 1, "two passes in a frame");
                    if !matches!(m.stage, Stage::Asked | Stage::Running) {
                        assert_eq!(had, 1, "a marked list went without");
                    }
                }
            }
            assert!(m.adds_up(m.totals[MADE]));
        }
        assert!(gave > 1000 && made_at_send > 10 && inside > 100 && late > 100, "{gave} {made_at_send} {inside} {late}");
        assert_eq!(m.totals[LATE], late);
    }
}
