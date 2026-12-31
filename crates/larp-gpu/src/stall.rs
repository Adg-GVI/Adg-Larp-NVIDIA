//! What our threads are waiting for when the title stops making frames.
//!
//! Each thread that waits at one of our locks or conditions notes what it
//! waits for in a slot of its own ([`doing`]: a word, an address or number,
//! and since when), and puts back what it noted before when the wait ends.
//! The noting is a few atomic stores, made only where a thread is about to
//! block (a lock found held, a condition waited on), so it costs nothing
//! on the paths that do not wait.
//!
//! A thread of ours ([`start`]) looks at the frame count once a second.
//! When no frame has begun for `LARP_STALL_S` seconds (20 by default; 0
//! turns it off) it says, once per stall, every slot that is not idle: the
//! thread (its id and name), what it waits for, where, and for how long;
//! and the state of the locks it can look at without waiting (the guards'
//! and the journal's: held or free, and the thread that last took each).
//! One run stopped for 4 min 30 s with nothing said; this says who waits for
//! whom.
//!
//! C3HUNT (docs/topics/core3-sixty-line.md "Long frames"): world frames over 150 ms are
//! told of too, their length and what was done in them by the presents
//! themselves ([`presented`]); the thread above says who waits in one that has
//! not ended ([`Looks`]).

use std::sync::atomic::{AtomicU32, AtomicU64, Ordering::Relaxed};

/// What a thread is doing, as noted in its slot.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(u32)]
pub(crate) enum Doing {
    /// Nothing noted (running, or never waited).
    Nothing = 0,
    /// A kept thread with nothing to do (`crate::shadow`'s wide refresh).
    Idle,
    /// Waiting for the guards' lock (`crate::watch`).
    GuardsLock,
    /// Waiting for the write-watch journal's lock.
    JournalLock,
    /// Waiting to read title memory in place while the runtime changes its
    /// mapping (argument: the address).
    ReadingWait,
    /// The runtime waiting to change title memory's mapping until reads in
    /// place end (argument: the address).
    ChangeWait,
    /// Our handler of a write to a guarded block (argument: the address).
    Handler,
    /// Waiting for the card (a fence).
    CardWait,
    /// Waiting for the line of submissions sent ahead to move (a flight
    /// landed, joined, or the relay moved).
    LineWait,
    /// Waiting for the other threads' jobs of a wide refresh.
    WideWait,
    /// Waiting for a pipeline another thread makes.
    PipelineWait,
    /// Making a pipeline on this thread (a draw or dispatch waits for it).
    PipelineMake,
    /// C3ERRORS: a blocking wait of the title's (`WaitForSingleObject(Ex)`,
    /// `WaitForMultipleObjects`, served by `larp-hle` `waits.rs` while
    /// `LARP_SIXTY` is on; argument: the handle, or the first of several).
    TitleWait,
}

impl Doing {
    fn from(n: u32) -> Doing {
        const ALL: [Doing; 13] = [
            Doing::Nothing,
            Doing::Idle,
            Doing::GuardsLock,
            Doing::JournalLock,
            Doing::ReadingWait,
            Doing::ChangeWait,
            Doing::Handler,
            Doing::CardWait,
            Doing::LineWait,
            Doing::WideWait,
            Doing::PipelineWait,
            Doing::PipelineMake,
            Doing::TitleWait,
        ];
        ALL.get(n as usize).copied().unwrap_or(Doing::Nothing)
    }
}

/// Threads with a slot at most; later ones note nothing.
const SLOTS: usize = 256;

/// A cache line of its own: only its thread writes it, and a slot shared
/// a line with two others before (each store of one thread took the line
/// from the others).
#[repr(align(64))]
struct Slot {
    /// The thread's id (0: free).
    thread: AtomicU32,
    what: AtomicU32,
    arg: AtomicU64,
    /// Milliseconds since the process's clock began, as [`COARSE`] had it.
    since: AtomicU64,
    /// Notes made ([`doing`]) and locks taken ([`took`]) by the thread
    /// (diagnostics; only the thread itself counts, with a plain store).
    #[cfg(feature = "diagnostics")]
    counts: [AtomicU64; 2],
}

static SLOT: [Slot; SLOTS] = [const {
    Slot {
        thread: AtomicU32::new(0),
        what: AtomicU32::new(0),
        arg: AtomicU64::new(0),
        since: AtomicU64::new(0),
        #[cfg(feature = "diagnostics")]
        counts: [const { AtomicU64::new(0) }; 2],
    }
}; SLOTS];

/// The process's clock in milliseconds ([`now_ms`]) as the thread that
/// watches for stalls last read it (every 100 ms): what a note stores,
/// with no clock read of its own. One run: 8,346 notes and 26,239 locks
/// taken a frame, each with a read of the clock.
static COARSE: AtomicU64 = AtomicU64::new(0);

/// [`COARSE`], or the clock itself while nothing keeps it (the watching
/// thread not started, or `LARP_STALL_S=0`).
fn coarse() -> u64 {
    match COARSE.load(Relaxed) {
        0 => now_ms(),
        at => at,
    }
}
static TAKEN: AtomicU32 = AtomicU32::new(0);

thread_local! {
    /// This thread's slot (`u32::MAX`: none yet; `SLOTS`: none left).
    static MINE: std::cell::Cell<u32> = const { std::cell::Cell::new(u32::MAX) };
}

fn now_ms() -> u64 {
    static START: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
    START.get_or_init(std::time::Instant::now).elapsed().as_millis() as u64
}

fn thread_id() -> u32 {
    // SAFETY: a plain query.
    unsafe { windows_sys::Win32::System::Threading::GetCurrentThreadId() }
}

fn slot() -> Option<&'static Slot> {
    let i = MINE.try_with(|m| {
        if m.get() == u32::MAX {
            let i = TAKEN.fetch_add(1, Relaxed).min(SLOTS as u32);
            if (i as usize) < SLOTS {
                SLOT[i as usize].thread.store(thread_id(), Relaxed);
            }
            m.set(i);
        }
        m.get()
    });
    i.ok().and_then(|i| SLOT.get(i as usize))
}

/// What [`doing`] returns: puts the slot back as it was when dropped.
pub struct Noted {
    before: Option<(u32, u64, u64)>,
    /// The profiler's zone of it (`larp_tracy`).
    #[allow(dead_code)]
    zone: larp_tracy::Zone,
}

/// The profiler's zone of `what`.
fn zone(what: Doing) -> larp_tracy::Zone {
    use larp_tracy::location as at;
    if !larp_tracy::connected() {
        return larp_tracy::Zone::off();
    }
    larp_tracy::Zone::at(match what {
        Doing::Nothing => return larp_tracy::Zone::off(),
        Doing::Idle => at!("idle"),
        Doing::GuardsLock => at!("wait: the guards' lock"),
        Doing::JournalLock => at!("wait: the write-watch journal's lock"),
        Doing::ReadingWait => at!("wait: reading in place while the mapping changes"),
        Doing::ChangeWait => at!("wait: a mapping change until reads in place end"),
        Doing::Handler => at!("guard fault: a write to a guarded block"),
        Doing::CardWait => at!("wait: the card (a fence)"),
        Doing::LineWait => at!("wait: the line of flights"),
        Doing::WideWait => at!("wait: the other threads' refresh jobs"),
        Doing::PipelineWait => at!("pipeline: wait for another thread's"),
        Doing::PipelineMake => at!("pipeline: make here"),
        Doing::TitleWait => at!("wait: the title's own"),
    })
}

impl Drop for Noted {
    fn drop(&mut self) {
        if let (Some((what, arg, since)), Some(s)) = (self.before, slot()) {
            s.what.store(what, Relaxed);
            s.arg.store(arg, Relaxed);
            s.since.store(since, Relaxed);
        }
    }
}

/// Notes in this thread's slot that it is doing `what` (at `arg`) until
/// what this returns is dropped: plain stores into the thread's own cache
/// line, the time from [`COARSE`].
pub(crate) fn doing(what: Doing, arg: u64) -> Noted {
    let zone = zone(what);
    let Some(s) = slot() else {
        return Noted { before: None, zone };
    };
    #[cfg(feature = "diagnostics")]
    s.counts[0].store(s.counts[0].load(Relaxed) + 1, Relaxed);
    let before = (s.what.load(Relaxed), s.arg.load(Relaxed), s.since.load(Relaxed));
    s.arg.store(arg, Relaxed);
    s.since.store(coarse(), Relaxed);
    s.what.store(what as u32, Relaxed);
    Noted { before: Some(before), zone }
}

/// C3ERRORS (docs/topics/core3-additions.md "Errors"): a title thread
/// is about to block in a wait of its own on `handle` for up to `ms`
/// (`larp-hle` `waits.rs`); noted until what this returns is dropped, so a
/// stall's report names the title's waits with their thread's role. Polls
/// (`ms` 0) are not noted.
pub fn title_waiting(handle: usize, ms: u32) -> Option<Noted> {
    (ms != 0).then(|| doing(Doing::TitleWait, handle as u64))
}

/// Diagnostics: notes made ([`doing`]) and locks taken ([`took`]) since
/// the last call, all threads: summed from the slots.
#[cfg(feature = "diagnostics")]
pub(crate) fn notes() -> [u64; 2] {
    static LAST: [AtomicU64; 2] = [const { AtomicU64::new(0) }; 2];
    let taken = (TAKEN.load(Relaxed) as usize).min(SLOTS);
    std::array::from_fn(|i| {
        let all: u64 = SLOT[..taken].iter().map(|s| s.counts[i].load(Relaxed)).sum();
        all.saturating_sub(LAST[i].swap(all, Relaxed))
    })
}

/// The thread that last took a lock of [`crate::watch`] (0 the guards', 1
/// the journal's), and when ([`COARSE`]).
pub(crate) static TAKER: [[AtomicU64; 2]; 2] = [const { [const { AtomicU64::new(0) }; 2] }; 2];

/// This thread took lock `which` of [`TAKER`]. Stored only where it
/// changes: a thread that takes the lock again and again within the same
/// tenth of a second reads the line and leaves it shared.
pub(crate) fn took(which: usize) {
    #[cfg(feature = "diagnostics")]
    if let Some(s) = slot() {
        s.counts[1].store(s.counts[1].load(Relaxed) + 1, Relaxed);
    }
    let (thread, at) = (u64::from(thread_id()), coarse());
    if TAKER[which][0].load(Relaxed) != thread {
        TAKER[which][0].store(thread, Relaxed);
    }
    if TAKER[which][1].load(Relaxed) != at {
        TAKER[which][1].store(at, Relaxed);
    }
}

/// The seconds without a new frame after which the stall is said
/// (`LARP_STALL_S`, 20 by default; 0: never).
fn after_s() -> u64 {
    static S: std::sync::OnceLock<u64> = std::sync::OnceLock::new();
    *S.get_or_init(|| std::env::var("LARP_STALL_S").ok().and_then(|v| v.parse().ok()).unwrap_or(20))
}

/// C3CH3: this thread's sleep of a tenth of a second from which on the
/// whole process counts as having stood still.
const STOOD: std::time::Duration = std::time::Duration::from_secs(2);

/// C3CH3: what is said when this thread's sleep of a tenth of a second
/// took `slept`: nothing below [`STOOD`]; else for how long, and what the
/// PC's processors did meanwhile (`crate::sixty::system_times` before and
/// after). Twice a play stood still for 18.5 s (2026-12-13 23:02,
/// 2026-12-24 17:02) with nothing said by us: no thread of ours ran, this one
/// included. Both times Windows' log `Microsoft-Windows-Kernel-CPU-Starvation`
/// had its processors held in the kernel for as long: the PC stood still, not
/// the game alone (docs/topics/chapter3-play.md).
fn stood(slept: std::time::Duration, before: Option<[u64; 3]>, after: Option<[u64; 3]>) -> Option<String> {
    if slept < STOOD {
        return None;
    }
    let s = slept.as_secs_f64();
    let shares = before.zip(after).map(|(b, a)| {
        let [idle, kernel, user] = [0, 1, 2].map(|i| a[i].saturating_sub(b[i]) as f64);
        let all = (kernel + user).max(1.0);
        [idle, (kernel - idle).max(0.0), user].map(|n| 100.0 * n / all)
    });
    let did = shares.map_or("what the PC's processors did meanwhile is not known".into(), |[idle, kernel, user]| {
        format!("the PC's processors meanwhile: {idle:.0} % idle, {kernel:.0} % in the kernel, {user:.0} % in programs")
    });
    Some(format!(
        "stood still: no thread of this process ran for {s:.1} s (the watch's sleep of 0.1 s took that long); {did}. A stop \
         of the whole PC is in Windows' log Microsoft-Windows-Kernel-CPU-Starvation/Operational at this minute"
    ))
}

/// Starts the thread that watches for stalls, once.
pub(crate) fn start() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    if after_s() == 0 {
        return;
    }
    ONCE.call_once(|| {
        COARSE.store(now_ms(), Relaxed);
        let _ = std::thread::Builder::new().name("larp-stall".into()).spawn(|| {
            let mut frame = crate::frame::current();
            let mut since = std::time::Instant::now();
            // Said at the time, and once more at three times it (what
            // moved between the two tells a slow wait from a stuck one).
            let mut said = 0;
            // C3ERRORS: the pipelines made by then (all, and on title threads).
            let mut made_at = pipelines_made();
            let mut looks = Looks::default();
            loop {
                let (asleep, times) = (std::time::Instant::now(), crate::sixty::system_times());
                std::thread::sleep(std::time::Duration::from_millis(100));
                let slept = asleep.elapsed();
                if slept >= STOOD
                    && let Some(text) = stood(slept, times, crate::sixty::system_times())
                {
                    tracing::warn!("{text}");
                }
                COARSE.store(now_ms(), Relaxed);
                crate::host::tick();
                looks.look(); // C3HUNT: by the presents, not by the frames begun.
                let now = crate::frame::current();
                // C3ERRORS (docs/topics/core3-additions.md "Errors"): the
                // title held by us at its render phases until every queued
                // pipeline is made (a first run's batch; `crate::pipeline`,
                // "the title's render phases are built" says how long) makes
                // no frame and is no stall.
                if now != frame || crate::pipeline::stall_counts().1 {
                    (frame, since, said) = (now, std::time::Instant::now(), 0);
                    made_at = pipelines_made();
                    continue;
                }
                let s = since.elapsed().as_secs();
                // C3ERRORS: the sixty line on its own 5 s while no present
                // comes (c3bench5's last was 23 s before its stall line).
                if s >= 5 && now_ms().saturating_sub(SIXTY_AT.load(Relaxed)) >= 5000 {
                    sixty_report();
                }
                if (said == 0 && s >= after_s()) || (said == 1 && s >= 3 * after_s()) {
                    said += 1;
                    // C3ERRORS: with the pipelines made meanwhile, which tell a
                    // title whose threads make pipelines (c3bench2's world start:
                    // five title threads "PipelineMake") from one that has stopped.
                    let (all, here) = pipelines_made();
                    let [_, _, making, queued] = crate::pipeline::host_counts();
                    say(&format!(
                        "no frame begun for {s} s (frame {frame}); meanwhile {} pipelines made ({} on title threads), {making} \
                         being made, {queued} queued",
                        all.saturating_sub(made_at.0),
                        here.saturating_sub(made_at.1)
                    ));
                    // C3ERRORS: at the first report, before the title's
                    // own watchdog (30 s) ends the process.
                    if said == 1 {
                        stacks("no frame");
                    }
                }
            }
        });
    });
}

// C3ERRORS round 9 (docs/topics/core3-additions.md "Errors (C3ERRORS)"):
// world frames over a bound. c3bench12 had a 2026.6 ms frame at ~257 s and
// c3bench9 one of 960 ms; the sixty lines of their windows show host
// pipelines created from their blobs on title threads for about as long
// (c3bench12 260 s: 83.15 ms a frame over 64 frames, 5.3 s; c3bench9 272 s:
// 10.45 over 89, 0.93 s), but a window's sums do not name the frame. This
// names it: what every thread waits on while the frame is long, and what was
// created meanwhile once it ends.
//
// C3HUNT (docs/topics/core3-sixty-line.md "Long frames"): its length and what was done
// in it come from the two presents it lies between. The watch thread measured
// both before, from its look a tenth of a second after the frame's start to its
// first look after the end; and between the two it took every thread's stack
// for the first long frames. So c3hunt12 said 1,136 ms of a frame of 369 and
// c3hunt16 1,064 of one of 287 (by the times between the presents), with the
// counts of the frames after it; and frames of 254 and 250 ms between two looks
// were not said at all.

/// The milliseconds after which a world frame is long (`LARP_LONG_FRAME_MS`,
/// 150 by default; 0: never said).
///
/// C3HITCH 2: 150 from 500. The play of 2026-12-06 14:37 had two world frames over 500 ms
/// (pipelines loaded by title threads: 2 in 534 ms, 59 in 908 ms) and present gaps of 100-456 ms in
/// 19 more of its 5 s windows that nothing named; at 150 each is said with what was created in it,
/// or every thread's stack when nothing was ([`Looks::look`]).
fn long_ms() -> u64 {
    static MS: std::sync::OnceLock<u64> = std::sync::OnceLock::new();
    *MS.get_or_init(|| std::env::var("LARP_LONG_FRAME_MS").ok().and_then(|v| v.parse().ok()).unwrap_or(150))
}

/// Whether a time between two presents is over that bound.
pub(crate) fn over(us: u32) -> bool {
    is_over(u64::from(us), long_ms())
}

fn is_over(us: u64, bound_ms: u64) -> bool {
    bound_ms != 0 && us >= bound_ms * 1000
}

/// Long frames with no pipeline creation running whose every thread's stack
/// is said (`LARP_LONG_FRAME_STACKS`, the first 4 by default, then every
/// [`STACKS_EVERY`]th: [`stacks_due`]); and long frames whose waits are said at
/// all ([`LONG_SAID`]). C3HUNT: the frames themselves are all said and counted.
fn long_stacks() -> u64 {
    static N: std::sync::OnceLock<u64> = std::sync::OnceLock::new();
    *N.get_or_init(|| std::env::var("LARP_LONG_FRAME_STACKS").ok().and_then(|v| v.parse().ok()).unwrap_or(4))
}
const LONG_SAID: u64 = 64;

/// C3STALL: after the first `first` long frames' stacks, every [`STACKS_EVERY`]th one's
/// (`first` 0: none). The play of 2026-12-07 saved its four at 70-76 s, the start of a 10 min
/// session; spaced ones show whether a later hitch has the same cause.
const STACKS_EVERY: u64 = 16;

/// Whether the `n`th long frame without pipeline creation (from 1) has its stacks said.
fn stacks_due(n: u64, first: u64) -> bool {
    first != 0 && (n <= first || n % STACKS_EVERY == 0)
}

/// The draws from which a frame is the world's: one draws thousands, a loading
/// screen's about ten.
fn world(draws: u64) -> bool {
    draws >= u64::from(crate::benchrun::WORLD_DRAWS)
}

/// Whether a frame that has lasted `waited_ms`, after one that drew `draws`, is a
/// long world frame whose waits to say now: past `bound_ms` (0: never), after a
/// world frame (a loading screen's present comes seconds apart), not said yet,
/// and fewer than [`LONG_SAID`] said before.
fn long_due(waited_ms: u64, bound_ms: u64, draws: u64, said: bool, said_before: u64) -> bool {
    !said && is_over(waited_ms * 1000, bound_ms) && world(draws) && said_before < LONG_SAID
}

/// What a long frame's line says was done in it: [`pipeline_counts`], then
/// [`mapping_counts`].
const COUNTS: usize = 12;
type Counts = [u64; COUNTS];

/// Those counted since the start.
fn counts() -> Counts {
    let (pipelines, mapping) = (pipeline_counts(), mapping_counts());
    std::array::from_fn(|i| if i < pipelines.len() { pipelines[i] } else { mapping[i - pipelines.len()] })
}

/// [`crate::pipeline::sixty_counts`], then those of them made ahead of any draw, for which no frame
/// waits, and their microseconds (C3OPEN).
fn pipeline_counts() -> [u64; 7] {
    let [created, loaded, made, here, us] = crate::pipeline::sixty_counts();
    let [ahead, ahead_us] = crate::pipeline::host::HostPipeline::made_ahead();
    [created, loaded, made, here, us, ahead, ahead_us]
}

/// C3HUNT: changes of title memory's mapping since the start, their
/// microseconds, the other addresses gone over in them, the reservations the
/// title gave back and the microseconds of that: what a frame reset of the
/// title does with its pool (docs/topics/hle.md "What a frame reset costs").
fn mapping_counts() -> [u64; 5] {
    let [changes, waited, under_way] = crate::watch::REMAPS.each_ref().map(|c| c.load(Relaxed));
    let [back, back_us] = crate::regions::given_back_so_far();
    [changes, waited + under_way, crate::watch::OTHERS.load(Relaxed), back, back_us]
}

/// One present of the title's, as it stood when it returned.
#[derive(Clone, Copy)]
struct Present {
    at: std::time::Instant,
    /// The title's frame number, and the host's draws so far.
    frame: u64,
    drawn: u64,
    counts: Counts,
    /// How long we have held the title at its render phases so far, and whether
    /// we do now (`crate::pipeline::held_at_phases`).
    held_us: u64,
    held: bool,
}

/// A long world frame with a line of its own.
#[derive(Debug, PartialEq)]
struct Long {
    /// Its number among all long world frames of the run, from 1.
    times: u64,
    frame: u64,
    us: u32,
    /// The watch took every thread's stack in it, which held it up.
    stacks: bool,
    counts: Counts,
}

/// The times between presents over the bound since the last [`window`].
#[derive(Default, Debug, PartialEq)]
struct Window {
    /// World frames, and those of them with a line of their own.
    world: u32,
    own: u32,
    /// No world frames: after a loading screen's, and with the title held by us.
    loading: u32,
    held: u32,
    /// The world frames without a line of their own: their length together, the
    /// longest, and what was done in them.
    us: u64,
    longest_us: u32,
    counts: Counts,
}

/// A world frame from this length on has a line of its own, but for a stretch
/// with more than so many in a window: those, and the shorter ones, share the
/// window's.
const OWN_LINE_MS: u64 = 300;
const OWN_LINES: u32 = 4;

/// The title's presents: what stood at the last, and what the times between
/// them were. The end of one frame is the start of the next, by one reading of
/// everything counted, so nothing is counted in two frames or in none.
struct Presents {
    last: Present,
    /// Of `last`: how many came before it, and the draws of the frame it ended.
    number: u64,
    draws: u64,
    /// The watch took every thread's stack since it.
    stacks: bool,
    /// Long world frames so far.
    times: u64,
    window: Window,
}

static PRESENTS: std::sync::Mutex<Option<Presents>> = std::sync::Mutex::new(None);

fn presents() -> std::sync::MutexGuard<'static, Option<Presents>> {
    PRESENTS.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

impl Presents {
    fn new(first: Present) -> Presents {
        Presents { last: first, number: 0, draws: 0, stacks: false, times: 0, window: Window::default() }
    }

    /// The present `now`, `us` after the last (`None`: not known, the first). The
    /// frame it ends, if that is a long world frame with a line of its own.
    fn present(&mut self, now: Present, us: Option<u32>, bound_ms: u64) -> Option<Long> {
        let before = std::mem::replace(&mut self.last, now);
        let draws = std::mem::replace(&mut self.draws, now.drawn.saturating_sub(before.drawn));
        let stacks = std::mem::take(&mut self.stacks);
        self.number += 1;
        let us = us.filter(|&us| is_over(u64::from(us), bound_ms))?;
        let w = &mut self.window;
        let free_us = u64::from(us).saturating_sub(now.held_us.saturating_sub(before.held_us));
        if before.held || now.held || !is_over(free_us, bound_ms) {
            w.held += 1;
            return None;
        }
        if !world(draws) {
            w.loading += 1;
            return None;
        }
        self.times += 1;
        w.world += 1;
        let counts: Counts = std::array::from_fn(|i| now.counts[i].saturating_sub(before.counts[i]));
        if u64::from(us) >= OWN_LINE_MS * 1000 && w.own < OWN_LINES {
            w.own += 1;
            return Some(Long { times: self.times, frame: before.frame, us, stacks, counts });
        }
        w.us += u64::from(us);
        w.longest_us = w.longest_us.max(us);
        for (all, n) in w.counts.iter_mut().zip(counts) {
            *all += n;
        }
        None
    }
}

/// A present of the title's returned at `at`, `us` after the one before it (the
/// host's meter of the presents, `crate::host`, whose own line has the same
/// times).
pub(crate) fn presented(at: std::time::Instant, us: Option<u32>) {
    let (held_us, held) = crate::pipeline::held_at_phases();
    let now = Present { at, frame: crate::frame::current(), drawn: crate::draw::drawn(), counts: counts(), held_us, held };
    let long = {
        let mut presents = presents();
        match presents.as_mut() {
            Some(p) => p.present(now, us, long_ms()),
            None => {
                *presents = Some(Presents::new(now));
                None
            }
        }
    };
    let Some(Long { times, frame, us, stacks, counts: c }) = long else { return };
    tracing::warn!(
        times,
        frame,
        ms = us / 1000,
        // (1: the stop of every thread for its stack is in `ms`.)
        stacks = u8::from(stacks),
        pipelines_loaded = c[1],
        pipelines_made = c[2],
        by_title_threads = c[3],
        pipelines_ms = c[4] / 1000,
        of_them_ahead = c[5],
        ahead_ms = c[6] / 1000,
        // (All threads' together; the giving back is part of the changes' time.)
        mapping_changes = c[7],
        mapping_ms = c[8] / 1000,
        other_addresses = c[9],
        given_back = c[10],
        given_back_ms = c[11] / 1000,
        "long frame: a world frame took over {} ms from one present to the next; the host pipelines created in it, and \
         the title's changes of its memory's mapping",
        long_ms()
    );
}

/// The host's meter says the times between the presents since its last line
/// (every 5 s), of which `gaps` were over the bound ([`over`]): one line for the
/// long world frames that had none of their own, if there were any.
pub(crate) fn window(gaps: u32) {
    let (times, w) = {
        let mut presents = presents();
        let Some(p) = presents.as_mut() else { return };
        (p.times, std::mem::take(&mut p.window))
    };
    let whole = w.world + w.loading + w.held == gaps;
    if w.world == w.own && whole {
        return;
    }
    let c = w.counts;
    tracing::warn!(
        times,
        ms = w.us / 1000,
        longest_ms = w.longest_us / 1000,
        gaps,
        own_line = w.own,
        loading = w.loading,
        held = w.held,
        check = if whole { "ok" } else { "failed" },
        pipelines_loaded = c[1],
        pipelines_made = c[2],
        by_title_threads = c[3],
        pipelines_ms = c[4] / 1000,
        of_them_ahead = c[5],
        ahead_ms = c[6] / 1000,
        mapping_changes = c[7],
        mapping_ms = c[8] / 1000,
        other_addresses = c[9],
        given_back = c[10],
        given_back_ms = c[11] / 1000,
        "long frames: {} world frames over {} ms had no line of their own since the last line of the times between presents \
         (under {OWN_LINE_MS} ms, or more than {OWN_LINES} in it); their length together, the longest, and what was done in them",
        w.world - w.own,
        long_ms()
    );
}

/// The stall thread's looks at the frame that has not ended ([`start`]): what
/// every thread waits on in it, and every thread's stack. Its length and what was
/// done in it are said by the present that ends it ([`presented`]).
#[derive(Default)]
struct Looks {
    /// The present before the frame said last ([`Presents::number`]), if one was.
    said_after: Option<u64>,
    said: u64,
    /// Long frames said with no pipeline creation running.
    stacks_said: u64,
}

impl Looks {
    fn look(&mut self) {
        let (number, frame, draws, ms, times, held) = {
            let presents = presents();
            let Some(p) = presents.as_ref() else { return };
            (p.number, p.last.frame, p.draws, p.last.at.elapsed().as_millis() as u64, p.times + 1, p.last.held)
        };
        if held
            || crate::pipeline::held_at_phases().1
            || !long_due(ms, long_ms(), draws, self.said_after == Some(number), self.said)
        {
            return;
        }
        self.said_after = Some(number);
        self.said += 1;
        let running = crate::pipeline::removal_note();
        // C3OPEN: (one made ahead of any draw holds no frame, and is not in this count.)
        let creating = !running.ends_with("no creation running") && crate::pipeline::host_counts()[2] > 0;
        let why = format!(
            "long frame {times}: no present for {ms} ms in the world (frame {frame}, the one before drew {draws}); {running}"
        );
        say_at(&why, false);
        // Every thread's stack when no pipeline creation is running (which
        // the lines above name, with the threads that make or wait for it),
        // so world-entry frames full of them leave the stacks to the others.
        self.stacks_said += u64::from(!creating);
        if creating || !stacks_due(self.stacks_said, long_stacks()) {
            return;
        }
        if let Some(p) = presents().as_mut().filter(|p| p.number == number) {
            p.stacks = true;
        }
        let Some((lines, how)) = take_stacks() else { return };
        tracing::info!("long frame {times}: the stacks of {} threads follow, innermost frame first; {how}", lines.len());
        write_stalls(&format!("{why}; every thread's stack"), &lines);
        for line in &lines {
            tracing::info!("  long frame {times} stack: {line}");
        }
    }
}

/// C3ERRORS: host pipelines made so far (compiled and loaded), and of
/// them on title threads. Without those made ahead of any draw (C3OPEN).
fn pipelines_made() -> (u64, u64) {
    let [made, loaded, _, _] = crate::pipeline::host_counts();
    let [ahead, _] = crate::pipeline::host::HostPipeline::made_ahead();
    ((made + loaded).saturating_sub(ahead), crate::pipeline::stall_counts().0)
}

/// Every thread's stack, a line each, and the longest any one of them stood for
/// it; asked whether they and the asker may be raised over all others meanwhile
/// (`larp_loader::stack_lines`).
pub type StackDump = fn(bool) -> (Vec<String>, std::time::Duration);
static STACKS: std::sync::OnceLock<StackDump> = std::sync::OnceLock::new();

/// Keeps `dump` for [`take_stacks`].
pub(crate) fn stacks_with(dump: StackDump) {
    let _ = STACKS.set(dump);
}

/// Every thread's stack, and how long that took. C3HUNT: raised (a trial's
/// `dumpraised=0`: as they are), or a thread stopped on a busy PC stands until
/// this one has a processor again: the sound's, or one it waits for
/// (docs/topics/core3-sixty-line.md "Long frames").
fn take_stacks() -> Option<(Vec<String>, String)> {
    let dump = STACKS.get()?;
    let raised = crate::trial::on(crate::trial::Name::DumpRaised, true);
    let began = std::time::Instant::now();
    let (lines, longest) = dump(raised);
    let how = format!(
        "taken in {:.0} ms, the longest any one stood for it {:.2} ms ({})",
        began.elapsed().as_secs_f64() * 1e3,
        longest.as_secs_f64() * 1e3,
        if raised { "raised over all others meanwhile" } else { "not raised" }
    );
    Some((lines, how))
}

/// Every thread's stack, once per run: where each thread waits during a
/// stall (at a lock of ours, the title's, or in the system), as
/// `module+rva` frames innermost first. C3ERRORS: at the first report
/// of a stall (`LARP_STALL_S`, 20 s), into the log and `stalls.log`: at the
/// second (60 s) the title's watchdog (30 s) had ended c3bench5 first, and
/// its minidump could not walk the render, submit and Streamline threads.
fn stacks(why: &str) {
    static DONE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if STACKS.get().is_none() || DONE.swap(true, Relaxed) {
        return;
    }
    let Some((lines, how)) = take_stacks() else { return };
    tracing::warn!("stall: {why}; the stacks of {} threads follow, innermost frame first (said once); {how}", lines.len());
    write_stalls(&format!("stall: {why}; every thread's stack"), &lines);
    for line in &lines {
        tracing::info!("  stall stack: {line}");
    }
}

/// C3ERRORS: when the sixty report last began ([`now_ms`]), and whether
/// one runs now.
static SIXTY_AT: AtomicU64 = AtomicU64::new(0);
static SIXTY_RUNNING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// C3ERRORS (docs/topics/core3-additions.md "Errors"): the sixty report
/// (`crate::sixty::report`) on a thread of its own, one at a time: every
/// 5 s from the frames (`crate::host`), and from [`start`]'s loop while no
/// frame comes. Off the present thread: its census took 90 ms there in
/// c3bench3.
pub(crate) fn sixty_report() {
    SIXTY_AT.store(now_ms(), Relaxed);
    if crate::sixty::on() == 0 || SIXTY_RUNNING.swap(true, Relaxed) {
        return;
    }
    let run = || {
        crate::sixty::report();
        SIXTY_RUNNING.store(false, Relaxed);
    };
    if std::thread::Builder::new().name("larp-sixty-report".into()).spawn(run).is_err() {
        run();
    }
}

/// Appends `head` and `lines` to `stalls.log` in `LARP_DATA_DIR`: if what
/// stopped the title is the log itself (a writer that no longer reads the
/// output), the log's lines never come out.
fn write_stalls(head: &str, lines: &[String]) {
    if let Some(dir) = std::env::var_os("LARP_DATA_DIR") {
        use std::io::Write;
        if let Ok(mut file) =
            std::fs::OpenOptions::new().create(true).append(true).open(std::path::Path::new(&dir).join("stalls.log"))
        {
            let _ = writeln!(file, "{head}");
            for line in lines {
                let _ = writeln!(file, "  {line}");
            }
        }
    }
}

/// The name a thread was given (`SetThreadDescription`), if any.
fn name_of(thread: u32) -> String {
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::Threading::{GetThreadDescription, OpenThread, THREAD_QUERY_LIMITED_INFORMATION};
    // SAFETY: a handle opened and closed here; the description is the
    // system's string, freed with `LocalFree`.
    unsafe {
        let handle = OpenThread(THREAD_QUERY_LIMITED_INFORMATION, 0, thread);
        if handle.is_null() {
            return String::new();
        }
        let mut text: *mut u16 = std::ptr::null_mut();
        let ok = GetThreadDescription(handle, &mut text) >= 0 && !text.is_null();
        let mut name = String::new();
        if ok {
            let mut n = 0;
            while *text.add(n) != 0 && n < 256 {
                n += 1;
            }
            name = String::from_utf16_lossy(std::slice::from_raw_parts(text, n));
            windows_sys::Win32::Foundation::LocalFree(text.cast());
        }
        CloseHandle(handle);
        name
    }
}

/// Says what every thread with a slot is waiting for, and the locks'
/// state, under `why`.
pub(crate) fn say(why: &str) {
    say_at(why, true);
}

/// [`say`], as warnings or (`warn` false: C3ERRORS round 9, a long
/// frame's details, whose one warning is said when it ends) as information.
fn say_at(why: &str, warn: bool) {
    let now = now_ms();
    let taken = (TAKEN.load(Relaxed) as usize).min(SLOTS);
    let mut lines = Vec::new();
    let mut idle = 0;
    for s in &SLOT[..taken] {
        let what = Doing::from(s.what.load(Relaxed));
        match what {
            Doing::Nothing => continue,
            Doing::Idle => {
                idle += 1;
                continue;
            }
            _ => {}
        }
        let thread = s.thread.load(Relaxed);
        let arg = s.arg.load(Relaxed);
        // C3ERRORS: a title wait's handle, and its thread's role and
        // title function as `crate::sixty` was told (its place is in the
        // thread's stack, [`stacks`]).
        let at = match what {
            Doing::TitleWait => match crate::sixty::role_of(thread) {
                Some((role, entry)) => format!("on handle {arg:#x}, a {role:?} thread (title function {entry:#x})"),
                None => format!("on handle {arg:#x}"),
            },
            _ => format!("at {arg:#x}"),
        };
        lines.push(format!(
            "thread {thread} \"{}\": {what:?} {at} for {} ms",
            name_of(thread),
            now.saturating_sub(s.since.load(Relaxed))
        ));
    }
    // What waiting queues hold: a title thread may wait for a fence whose
    // signal a queue holds behind a wait (`crate::queue::held_report`).
    let queues = crate::queue::held_report();
    let locks = crate::watch::locks_state();
    let taker = |w: usize| {
        let (t, at) = (TAKER[w][0].load(Relaxed), TAKER[w][1].load(Relaxed));
        format!("last taken by thread {t} \"{}\" {} ms ago", name_of(t as u32), now.saturating_sub(at))
    };
    let head = format!(
        "stall: {why}; {}; {} threads of ours noted a wait ({idle} more idle); guards' lock {} ({}), journal's {} ({}); {}",
        crate::host::submitting_now(),
        lines.len(),
        if locks.0 { "held" } else { "free" },
        taker(0),
        if locks.1 { "held" } else { "free" },
        taker(1),
        locks.2
    );
    // Into a file of its own first (`stalls.log` in `LARP_DATA_DIR`).
    write_stalls(&head, &lines.iter().chain(&queues).cloned().collect::<Vec<_>>());
    if warn {
        tracing::warn!("{head}");
        for line in lines.iter().chain(&queues) {
            tracing::warn!("  stall: {line}");
        }
    } else {
        tracing::info!("{head}");
        for line in lines.iter().chain(&queues) {
            tracing::info!("  stall: {line}");
        }
    }
}

/// C3ERRORS round 9: when a long world frame is said.
#[cfg(test)]
mod long_frame_tests {
    use super::{COUNTS, LONG_SAID, OWN_LINES, Present, Presents, Window, long_due, stacks_due, stood};

    /// C3CH3: a sleep of 18.5 s is said with the processors' shares, a slow one of a loaded PC is not.
    #[test]
    fn a_process_that_stood_still_is_said_with_what_the_pc_did() {
        use std::time::Duration;
        let before = Some([1_000, 5_000, 2_000]);
        assert_eq!(stood(Duration::from_millis(1900), before, before), None);
        // 100 ns over the processors: 10 idle, 80 in the kernel besides, 10 in programs.
        let said = stood(Duration::from_millis(18_500), before, Some([1_010, 5_090, 2_010])).unwrap();
        assert!(said.contains("18.5 s") && said.contains("10 % idle, 80 % in the kernel, 10 % in programs"), "{said}");
        assert!(stood(Duration::from_secs(3), None, before).unwrap().contains("not known"));
        // (No time passed by the PC's own count.)
        assert!(stood(Duration::from_secs(3), before, before).unwrap().contains("0 % idle, 0 % in the kernel"));
    }

    #[test]
    fn stacks_are_said_for_the_first_frames_then_spaced_over_the_run() {
        let said: Vec<u64> = (1..=LONG_SAID).filter(|&n| stacks_due(n, 4)).collect();
        assert_eq!(said, [1, 2, 3, 4, 16, 32, 48, 64]);
        assert!((1..=LONG_SAID).all(|n| !stacks_due(n, 0)), "LARP_LONG_FRAME_STACKS=0: none");
    }

    /// A world frame's draws (c3bench12: 7,800-11,000 a frame) and a
    /// loading screen's (10).
    const WORLD: u64 = 9271;
    const LOADING: u64 = 10;

    #[test]
    fn a_world_frame_past_the_bound_is_said_once() {
        assert!(!long_due(400, 500, WORLD, false, 0), "under the bound");
        assert!(long_due(500, 500, WORLD, false, 0), "at the bound");
        assert!(!long_due(2026, 500, WORLD, true, 1), "said already for this frame");
    }

    #[test]
    fn a_loading_screen_present_is_no_long_world_frame() {
        // The loading screen presents about every 2 s (c3bench12 at 18 s and 70 s).
        assert!(!long_due(1969, 500, LOADING, false, 0));
    }

    #[test]
    fn the_watch_is_off_at_0_and_ends_at_its_cap() {
        assert!(!long_due(2026, 0, WORLD, false, 0));
        assert!(!long_due(2026, 500, WORLD, false, LONG_SAID));
        assert!(long_due(2026, 500, WORLD, false, LONG_SAID - 1));
    }

    /// C3HUNT: presents made by hand: each `ms` after the one before, its frame having drawn `draws` and
    /// done `did` of everything counted.
    struct Title {
        presents: Presents,
        now: Present,
        started: std::time::Instant,
        ms: u64,
        /// All times over the bound, as the host's meter counts them.
        gaps: u32,
    }

    impl Title {
        const BOUND: u64 = 150;

        fn new() -> Title {
            let started = std::time::Instant::now();
            // (Counted before the first present: no frame's.)
            let now = Present { at: started, frame: 0, drawn: 0, counts: [1_000; COUNTS], held_us: 0, held: false };
            Title { presents: Presents::new(now), now, started, ms: 0, gaps: 0 }
        }

        fn frame(&mut self, ms: u64, draws: u64, did: u64) -> Option<super::Long> {
            self.ms += ms;
            self.now.at = self.started + std::time::Duration::from_millis(self.ms);
            self.now.frame += 1;
            self.now.drawn += draws;
            self.now.counts = self.now.counts.map(|n| n + did);
            self.gaps += u32::from(super::is_over(ms * 1000, Self::BOUND));
            self.presents.present(self.now, Some(ms as u32 * 1000), Self::BOUND)
        }

        fn window(&mut self) -> Window {
            self.gaps = 0;
            std::mem::take(&mut self.presents.window)
        }
    }

    /// C3HUNT: a long frame's length and counts are those between its two presents: what was done in the
    /// frames beside it is not in it, and each frame's is in one frame alone.
    #[test]
    fn a_long_frame_has_what_was_done_between_its_two_presents() {
        let mut t = Title::new();
        assert_eq!(t.frame(16, WORLD, 5), None);
        assert_eq!(t.frame(16, WORLD, 7), None);
        let long = t.frame(369, WORLD, 100).expect("a line of its own");
        assert_eq!((long.times, long.frame, long.us, long.counts), (1, 2, 369_000, [100; COUNTS]));
        // (The first frame after it too, which the watch counted to it.)
        assert_eq!(t.frame(16, WORLD, 11), None);
        let next = t.frame(400, WORLD, 13).expect("a line of its own");
        assert_eq!((next.times, next.frame, next.counts), (2, 4, [13; COUNTS]));
        let w = t.window();
        assert_eq!((w.world, w.own, w.counts), (2, 2, [0; COUNTS]));
    }

    /// C3HUNT: every time over the bound is in one place: a line of its own, the window's line, a loading
    /// screen's or a hold of ours; and what was done in the frames without a line adds up in the window's.
    #[test]
    fn every_time_over_the_bound_is_counted_once() {
        let mut t = Title::new();
        t.frame(16, WORLD, 0);
        let mut said = 0;
        // A slow stretch: 7 frames past the length of a line, 3 of 151 to 299 ms, 2 under the bound.
        for ms in [900, 160, 850, 149, 700, 299, 650, 640, 630, 100, 620, 151] {
            said += u64::from(t.frame(ms, WORLD, ms).is_some());
        }
        assert_eq!(said, u64::from(OWN_LINES), "a slow stretch does not fill the log");
        assert_eq!(t.gaps, 10);
        let gaps = t.gaps;
        let w = t.window();
        assert_eq!(w.world + w.loading + w.held, gaps);
        assert_eq!((w.world, w.own, w.longest_us), (10, OWN_LINES, 640_000));
        // (Said themselves: 900, 850, 700, 650.)
        let left = 160 + 299 + 640 + 630 + 620 + 151;
        assert_eq!((w.us, w.counts), (left * 1000, [left; COUNTS]));
        // The next window has lines again, and the count goes on.
        assert_eq!(t.frame(500, WORLD, 1).map(|l| l.times), Some(11));
    }

    /// C3HUNT: the frame after a loading screen's is no world frame, whatever it drew itself, nor is one in
    /// which we held the title at its render phases; both are counted as what they are.
    #[test]
    fn loading_screens_and_our_own_holds_are_no_long_world_frames() {
        let mut t = Title::new();
        assert_eq!(t.frame(1_969, LOADING, 0), None);
        assert_eq!(t.frame(2_000, WORLD, 0), None);
        // Held 1.9 of its 2 s; and under a hold at its end, or at its start.
        t.now.held_us += 1_900_000;
        assert_eq!(t.frame(2_000, WORLD, 0), None);
        t.now.held = true;
        assert_eq!(t.frame(2_000, WORLD, 0), None);
        t.now.held = false;
        assert_eq!(t.frame(2_000, WORLD, 0), None);
        // Held for 100 ms of a second: the rest is still long.
        t.now.held_us += 100_000;
        assert!(t.frame(1_000, WORLD, 0).is_some());
        let gaps = t.gaps;
        let w = t.window();
        assert_eq!((w.world, w.loading, w.held), (1, 2, 3));
        assert_eq!(w.world + w.loading + w.held, gaps);
        assert_eq!(t.presents.present(t.now, Some(9_000_000), 0), None, "0: off");
        assert_eq!(t.window(), Window::default());
    }
}
