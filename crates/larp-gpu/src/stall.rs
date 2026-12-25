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
    /// CGBJ C3ERRORS: a blocking wait of the title's (`WaitForSingleObject(Ex)`,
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

/// CGBJ C3ERRORS (docs/topics/core3-additions.md "Errors"): a title thread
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

/// CGBJ C3CH3: this thread's sleep of a tenth of a second from which on the
/// whole process counts as having stood still.
const STOOD: std::time::Duration = std::time::Duration::from_secs(2);

/// CGBJ C3CH3: what is said when this thread's sleep of a tenth of a second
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
            // CGBJ C3ERRORS: the pipelines made by then (all, and on title threads).
            let mut made_at = pipelines_made();
            let mut long = LongFrame::new(frame);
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
                let now = crate::frame::current();
                // CGBJ C3ERRORS (docs/topics/core3-additions.md "Errors"): the
                // title held by us at its render phases until every queued
                // pipeline is made (a first run's batch; `crate::pipeline`,
                // "the title's render phases are built" says how long) makes
                // no frame and is no stall.
                if now != frame || crate::pipeline::stall_counts().1 {
                    // CGBJ C3ERRORS round 9: a long world frame said ends here.
                    long.ended(since.elapsed());
                    (frame, since, said) = (now, std::time::Instant::now(), 0);
                    made_at = pipelines_made();
                    long.begin(frame);
                    continue;
                }
                long.check(frame, since.elapsed());
                let s = since.elapsed().as_secs();
                // CGBJ C3ERRORS: the sixty line on its own 5 s while no present
                // comes (c3bench5's last was 23 s before its stall line).
                if s >= 5 && now_ms().saturating_sub(SIXTY_AT.load(Relaxed)) >= 5000 {
                    sixty_report();
                }
                if (said == 0 && s >= after_s()) || (said == 1 && s >= 3 * after_s()) {
                    said += 1;
                    // CGBJ C3ERRORS: with the pipelines made meanwhile, which tell a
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
                    // CGBJ C3ERRORS: at the first report, before the title's
                    // own watchdog (30 s) ends the process.
                    if said == 1 {
                        stacks("no frame");
                    }
                }
            }
        });
    });
}

// CGBJ C3ERRORS round 9 (docs/topics/core3-additions.md "Errors (C3ERRORS)"):
// world frames over a bound. c3bench12 had a 2026.6 ms frame at ~257 s and
// c3bench9 one of 960 ms; the sixty lines of their windows show host
// pipelines created from their blobs on title threads for about as long
// (c3bench12 260 s: 83.15 ms a frame over 64 frames, 5.3 s; c3bench9 272 s:
// 10.45 over 89, 0.93 s), but a window's sums do not name the frame. This
// names it: what every thread waits on while the frame is long, and what was
// created meanwhile once it ends.

/// Draws run by the host at the last present, and in the frame it ended.
static DRAWN_AT_PRESENT: AtomicU64 = AtomicU64::new(0);
static FRAME_DRAWS: AtomicU64 = AtomicU64::new(0);

/// A present: `drawn`, the host's draws so far (`crate::draw::drawn`),
/// gives the draws of the frame it ends: a world frame draws thousands, a
/// loading screen about ten.
pub(crate) fn presented(drawn: u64) {
    let before = DRAWN_AT_PRESENT.swap(drawn, Relaxed);
    FRAME_DRAWS.store(drawn.saturating_sub(before), Relaxed);
}

/// The milliseconds after which a world frame is long (`LARP_LONG_FRAME_MS`,
/// 150 by default; 0: never said).
///
/// CGBJ C3HITCH 2: 150 from 500. The play of 2026-12-06 14:37 had two world frames over 500 ms
/// (pipelines loaded by title threads: 2 in 534 ms, 59 in 908 ms) and present gaps of 100-456 ms in
/// 19 more of its 5 s windows that nothing named; at 150 each is said with what was created in it,
/// or every thread's stack when nothing was ([`LongFrame::check`]).
fn long_ms() -> u64 {
    static MS: std::sync::OnceLock<u64> = std::sync::OnceLock::new();
    *MS.get_or_init(|| std::env::var("LARP_LONG_FRAME_MS").ok().and_then(|v| v.parse().ok()).unwrap_or(150))
}

/// Long frames with no pipeline creation running whose every thread's stack
/// is said (`LARP_LONG_FRAME_STACKS`, the first 4 by default, then every
/// [`STACKS_EVERY`]th: [`stacks_due`]); and long frames said at all
/// ([`LONG_SAID`]).
fn long_stacks() -> u64 {
    static N: std::sync::OnceLock<u64> = std::sync::OnceLock::new();
    *N.get_or_init(|| std::env::var("LARP_LONG_FRAME_STACKS").ok().and_then(|v| v.parse().ok()).unwrap_or(4))
}
const LONG_SAID: u64 = 64;

/// CGBJ C3STALL: after the first `first` long frames' stacks, every [`STACKS_EVERY`]th one's
/// (`first` 0: none). The play of 2026-12-07 saved its four at 70-76 s, the start of a 10 min
/// session; spaced ones show whether a later hitch has the same cause.
const STACKS_EVERY: u64 = 16;

/// Whether the `n`th long frame without pipeline creation (from 1) has its stacks said.
fn stacks_due(n: u64, first: u64) -> bool {
    first != 0 && (n <= first || n % STACKS_EVERY == 0)
}

/// Whether a frame begun `waited_ms` ago, after one that drew `draws`, is a
/// long world frame to say now: past `bound_ms` (0: never), after a world
/// frame (a loading screen's present comes seconds apart), not said yet,
/// and fewer than [`LONG_SAID`] said before.
fn long_due(waited_ms: u64, bound_ms: u64, draws: u64, said: bool, said_before: u64) -> bool {
    bound_ms != 0
        && !said
        && waited_ms >= bound_ms
        && draws >= u64::from(crate::benchrun::WORLD_DRAWS)
        && said_before < LONG_SAID
}

/// The stall thread's watch of long world frames ([`start`]).
struct LongFrame {
    frame: u64,
    /// Said for this frame: the pipeline counts when it began.
    said: bool,
    at_begin: [u64; 7],
    times: u64,
    /// Long frames said with no pipeline creation running.
    stacks_said: u64,
}

/// [`crate::pipeline::sixty_counts`], then those of them made ahead of any draw, for which no frame
/// waits, and their microseconds (CGBJ C3OPEN).
fn pipeline_counts() -> [u64; 7] {
    let [created, loaded, made, here, us] = crate::pipeline::sixty_counts();
    let [ahead, ahead_us] = crate::pipeline::host::HostPipeline::made_ahead();
    [created, loaded, made, here, us, ahead, ahead_us]
}

impl LongFrame {
    fn new(frame: u64) -> LongFrame {
        LongFrame { frame, said: false, at_begin: pipeline_counts(), times: 0, stacks_said: 0 }
    }

    /// A frame begins.
    fn begin(&mut self, frame: u64) {
        (self.frame, self.said, self.at_begin) = (frame, false, pipeline_counts());
    }

    /// The frame has lasted `waited`: said once it passes the bound.
    fn check(&mut self, frame: u64, waited: std::time::Duration) {
        let ms = waited.as_millis() as u64;
        if !long_due(ms, long_ms(), FRAME_DRAWS.load(Relaxed), self.said, self.times) {
            return;
        }
        self.said = true;
        self.times += 1;
        let draws = FRAME_DRAWS.load(Relaxed);
        let running = crate::pipeline::removal_note();
        // CGBJ C3OPEN: (one made ahead of any draw holds no frame, and is not in this count.)
        let creating = !running.ends_with("no creation running") && crate::pipeline::host_counts()[2] > 0;
        let why = format!(
            "long frame {}: no frame begun for {ms} ms in the world (frame {frame}, the one before drew {draws}); {running}",
            self.times
        );
        say_at(&why, false);
        // Every thread's stack when no pipeline creation is running (which
        // the lines above name, with the threads that make or wait for it),
        // so world-entry frames full of them leave the stacks to the others.
        self.stacks_said += u64::from(!creating);
        if !creating
            && stacks_due(self.stacks_said, long_stacks())
            && let Some(dump) = STACKS.get()
        {
            let lines = dump();
            tracing::info!("long frame {}: the stacks of {} threads follow, innermost frame first", self.times, lines.len());
            write_stalls(&format!("{why}; every thread's stack"), &lines);
            for line in &lines {
                tracing::info!("  long frame {} stack: {line}", self.times);
            }
        }
    }

    /// The frame said long has ended after `took`: what was made meanwhile
    /// (host pipelines created by anyone, from a blob or anew, their
    /// milliseconds, and those made by title threads that waited), against
    /// its length.
    fn ended(&mut self, took: std::time::Duration) {
        if !self.said {
            return;
        }
        self.said = false;
        let now = pipeline_counts();
        let d: Vec<u64> = now.iter().zip(self.at_begin).map(|(a, b)| a.saturating_sub(b)).collect();
        tracing::warn!(
            times = self.times,
            frame = self.frame,
            ms = took.as_millis() as u64,
            pipelines_loaded = d[1],
            pipelines_made = d[2],
            by_title_threads = d[3],
            pipelines_ms = d[4] / 1000,
            of_them_ahead = d[5],
            ahead_ms = d[6] / 1000,
            "long frame: a world frame took over {} ms (to the stall watch's tenth of a second); the host pipelines \
             created meanwhile",
            long_ms()
        );
    }
}

/// CGBJ C3ERRORS: host pipelines made so far (compiled and loaded), and of
/// them on title threads. Without those made ahead of any draw (CGBJ C3OPEN).
fn pipelines_made() -> (u64, u64) {
    let [made, loaded, _, _] = crate::pipeline::host_counts();
    let [ahead, _] = crate::pipeline::host::HostPipeline::made_ahead();
    ((made + loaded).saturating_sub(ahead), crate::pipeline::stall_counts().0)
}

/// What gives every thread's stack, a line each (`larp_loader::stack_lines`,
/// [`stacks_with`]).
static STACKS: std::sync::OnceLock<fn() -> Vec<String>> = std::sync::OnceLock::new();

/// Keeps `dump` for [`stacks`].
pub(crate) fn stacks_with(dump: fn() -> Vec<String>) {
    let _ = STACKS.set(dump);
}

/// Every thread's stack, once per run: where each thread waits during a
/// stall (at a lock of ours, the title's, or in the system), as
/// `module+rva` frames innermost first. CGBJ C3ERRORS: at the first report
/// of a stall (`LARP_STALL_S`, 20 s), into the log and `stalls.log`: at the
/// second (60 s) the title's watchdog (30 s) had ended c3bench5 first, and
/// its minidump could not walk the render, submit and Streamline threads.
fn stacks(why: &str) {
    static DONE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    let Some(dump) = STACKS.get() else { return };
    if DONE.swap(true, Relaxed) {
        return;
    }
    let lines = dump();
    tracing::warn!("stall: {why}; the stacks of {} threads follow, innermost frame first (said once)", lines.len());
    write_stalls(&format!("stall: {why}; every thread's stack"), &lines);
    for line in &lines {
        tracing::info!("  stall stack: {line}");
    }
}

/// CGBJ C3ERRORS: when the sixty report last began ([`now_ms`]), and whether
/// one runs now.
static SIXTY_AT: AtomicU64 = AtomicU64::new(0);
static SIXTY_RUNNING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// CGBJ C3ERRORS (docs/topics/core3-additions.md "Errors"): the sixty report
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

/// [`say`], as warnings or (`warn` false: CGBJ C3ERRORS round 9, a long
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
        // CGBJ C3ERRORS: a title wait's handle, and its thread's role and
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

/// CGBJ C3ERRORS round 9: when a long world frame is said.
#[cfg(test)]
mod long_frame_tests {
    use super::{LONG_SAID, long_due, stacks_due, stood};

    /// CGBJ C3CH3: a sleep of 18.5 s is said with the processors' shares, a slow one of a loaded PC is not.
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
}
