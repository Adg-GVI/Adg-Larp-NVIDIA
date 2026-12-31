//! The benchmark's host side (docs/topics/benchmark.md): the built-in benchmark flies the same path
//! through chosen spots every run (`VICTORY_BENCH=<plan>`, `Addons/benchmark/src/bench.rs`) and
//! writes marks to its log; this module reads them as they are written (the title's debug output),
//! times every present between them, and logs one `bench: result` line a segment and a summary at
//! the end. It also tells the input layer to keep the user's input away from the game while a
//! benchmark is asked for or runs.
//!
//! The interface ([`active`], [`blocking`], [`ended`], [`in_play`], [`request_abort`],
//! [`request`], [`note_line`]) is fixed: the input layer, the settings menu and the
//! title-output hook call it.
//!
//! Marks (one line each, `bench: ` then):
//! - `start plan=<text> spots=<a,b> phases=<..> passes=<n> flight_s=<s> clock=HH:MM ...`
//! - `in play` (the player is there: the start screen and the load are over)
//! - `segment <seq> <pass> <slug> <phase> <secs>` (phase `travel` for the teleport between spots)
//! - `end <seq> bumps=<n> off=<n>/<checks> ... as planned|DIFFERS from the plan` (travel's end
//!   line has no verdict: `player=(..) from_landing=..`)
//! - `done <n> segments` / `aborted <why>` / `note <text>`
//!
//! Timing: a present belongs to the segment open when it is made (its mark seen, its end mark not
//! yet); its interval is the time since the present before it, which may lie before the segment's
//! start. Marks and presents take their time under one lock, so the order is exact. The check: the
//! intervals' sum less the segment's length (start mark to end mark) lies between minus the
//! interval that spans the end and plus the first interval; a line that fails says `check=FAILED`.
//!
//! The panel's figures (docs/topics/benchmark.md "Outputs") are sampled at the first present after
//! each segment's start and end mark, on the render thread (where the stats panel reads them too).
//!
//! Core 3 (ours, C3BENCH; docs/topics/core3-additions.md "Benchmark"): this file is core 2's
//! `crates/victory-gpu/src/benchrun.rs` with larp's figures. A "present" here is the title's
//! present (`queue.rs`), one a title frame: with frame generation the swap chain shows more
//! (Streamline's generated frames, presented from its own thread), and each frame's row says how
//! many the swap chain showed since the frame before (`shown`, the frames file; `shown_per_frame`,
//! the result line). Whether our window was in front at each frame: `front_pct` (a window behind
//! others is held to a lower rate). No card timestamps or pacer in larp: `gpu_ms`, `card_*` and
//! `step_*` are `-`.

use std::fmt::Write as _;
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering::Relaxed};
use std::sync::{Mutex, MutexGuard, OnceLock};
use std::time::{Duration, Instant};

/// The log target of every line this module writes (`bench: result ...`, `bench: summary ...`).
const TARGET: &str = "bench";

/// Whether `VICTORY_BENCH` asked for a benchmark: 0 not looked yet, 1 no, 2 yes.
static ASKED: AtomicU8 = AtomicU8::new(0);
static ENDED: AtomicBool = AtomicBool::new(false);
/// Ours (the user, 2026-12-06: "the user should be able to manually benchmark as many times in a row
/// as he wants"): the runs asked for in this session by [`request`]; 0 for one asked at launch. The
/// flight reads it (`VICTORY_BENCH_RUN`) to tell a new request from the run it has finished.
static RUNS: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
static IN_PLAY: AtomicBool = AtomicBool::new(false);
/// Presents are timed: from the flight's `start` (or first segment) until the run is written.
static WATCHING: AtomicBool = AtomicBool::new(false);

#[cfg(feature = "monitors")]
pub(crate) mod link;
/// How the process ends after the benchmark (`VICTORY_BENCH_EXIT=1`): the HLE's clean end.
static QUIT: OnceLock<fn(&'static str)> = OnceLock::new();

/// Whether a benchmark is asked for: `VICTORY_BENCH` is set (at launch, or by its
/// page in F10), and it has not ended.
pub fn active() -> bool {
    asked() && !ended()
}

fn asked() -> bool {
    match ASKED.load(Relaxed) {
        0 => {
            let yes = std::env::var_os("VICTORY_BENCH").is_some_and(|v| !v.is_empty());
            // (A `request` in between wins: it stores 2 after setting the variable.)
            match ASKED.compare_exchange(0, if yes { 2 } else { 1 }, Relaxed, Relaxed) {
                Ok(_) => {
                    if yes {
                        crate::benchhud::start();
                    }
                    yes
                }
                Err(now) => now == 2,
            }
        }
        v => v == 2,
    }
}

/// Whether the user's input must be kept from the game: while a benchmark is asked for or runs
/// (from launch until it ends).
pub fn blocking() -> bool {
    active()
}

/// Whether the benchmark has ended (`bench: done` or `bench: aborted` seen).
pub fn ended() -> bool {
    ENDED.load(Relaxed)
}

/// Whether the flight has said it is in the game (`bench: in play`).
pub fn in_play() -> bool {
    IN_PLAY.load(Relaxed)
}

/// Asks the flight to stop the benchmark (it reads `VICTORY_BENCH_ABORT`). Before the flight is
/// in play nothing flies yet, so the request is withdrawn here instead: `VICTORY_BENCH` goes (the
/// flight reads it every step and finds it gone), the user's input comes back at once, and the
/// menu may ask again.
pub fn request_abort() {
    // C3BENCH (the user, 2026-12-06): asked for from F10 at the main menu, Esc only set the
    // abort, which the flight reads in play, so the input stayed held for the session.
    if withdraw_now(asked(), in_play(), WATCHING.load(Relaxed)) {
        // SAFETY: from the input thread; the flight reads it at its next step.
        // (The abort stays set too: a flight that read the plan a moment before its `in play` line
        // reached us ends it; the next `request` clears it.)
        unsafe {
            std::env::remove_var("VICTORY_BENCH");
            std::env::set_var("VICTORY_BENCH_ABORT", "1");
        }
        ASKED.store(1, Relaxed);
        crate::overlay::stats::bench(false); // C3MENU3
        tracing::info!(target: TARGET, "bench: withdrawn before the flight (the flight not in play yet); the input is the user's again");
        return;
    }
    // SAFETY: set once, from the input thread; the flight reads it at its next step.
    unsafe { std::env::set_var("VICTORY_BENCH_ABORT", "1") };
}

/// A stop withdraws the request (rather than asking the flight to end a flight): asked for, the
/// benchmark not in play, nothing timed yet.
fn withdraw_now(asked: bool, in_play: bool, watching: bool) -> bool {
    asked && !in_play && !watching
}

/// The run this session is on: 0 the one asked for at launch (or none yet), then 1, 2, ... for
/// each [`request`].
pub fn run_number() -> u32 {
    RUNS.load(Relaxed)
}

/// Whether a run that ended is still being written (its last segment, summary and files: [`finish`]).
pub fn writing() -> bool {
    ended() && result().is_none()
}

/// Starts a benchmark from the settings menu: the plan the flight will read. Any number in a row:
/// the run before (ended and written) is put aside, its result and start signal with it.
pub fn request(plan: &str) {
    let n = RUNS.fetch_add(1, Relaxed) + 1;
    *lock() = Run::new();
    *RESULT.lock().unwrap_or_else(|e| e.into_inner()) = None;
    WATCHING.store(false, Relaxed);
    GO.store(false, Relaxed);
    ENDED.store(false, Relaxed);
    // SAFETY: set from the menu's thread; read by the flight at its next step.
    // (A stop withdrawn before the flight left the abort set: a new request clears it, and the run
    // before's start signal goes, so this one waits for its own.)
    unsafe {
        std::env::remove_var("VICTORY_BENCH_ABORT");
        std::env::remove_var("VICTORY_BENCH_GO");
        std::env::set_var("VICTORY_BENCH_RUN", n.to_string());
        std::env::set_var("VICTORY_BENCH", plan);
    }
    ASKED.store(2, Relaxed);
    if n > 1 {
        tracing::info!(target: TARGET, run = n, plan, "bench: another run asked for in this session");
    }
    // C3BENCH, C3MENU3: with the stats (the user, 2026-12-06), which go back to what they were when it ends.
    crate::benchhud::start();
}

/// A line of the benchmark's (`larp-hle` `bench.rs` `benchmark_says`): marks are taken from it.
pub fn note_line(line: &str) {
    let Some(text) = mark_text(line) else { return };
    let Some(mark) = parse_mark(text) else { return };
    if let Some(plan) = text.strip_prefix("start ") {
        crate::benchhud::note_start(plan);
    }
    // C3SIXTY round 5: a pass's cuts go on at its first mark (`LARP_SIXTY_CUTS=passes:..`).
    if let Mark::Segment { pass, phase, .. } = &mark {
        crate::sixty::bench_pass(*pass);
        crate::sixty::bench_flight(*pass, phase != "travel"); // C3CPU
        crate::dlss::bench_pass(*pass); // C3BV
        // C3VRAM: and the kept mips' cap (`LARP_KEPT_MIPS_MB=passes:..`).
        crate::mips::bench_pass(*pass);
        // C3NORT: and the programs skipped (`LARP_SKIP_PIPELINES=passes:..`).
        crate::nort::bench_pass(*pass);
        crate::titletune::bench_pass(*pass); // C3GAMECPU
    }
    let mut run = lock();
    let now = Instant::now();
    match &mark {
        Mark::Start { .. } | Mark::Segment { .. } => WATCHING.store(true, Relaxed),
        Mark::InPlay => IN_PLAY.store(true, Relaxed),
        _ => {}
    }
    let ends = matches!(mark, Mark::Done { .. } | Mark::Aborted { .. });
    run.note(mark, now);
    if ends && !ENDED.swap(true, Relaxed) {
        drop(run);
        crate::overlay::stats::bench(false); // C3MENU3
        crate::sixty::bench_flight(0, false); // C3CPU
        // C3OPEN: the request is flown, so the variable goes, as when it is withdrawn: the mod menu's Freeze
        // time leaves the clock to the benchmark while it is set (docs/topics/trainer.md "Freeze time").
        // SAFETY: as in `request_abort`; the flight starts nothing without it, and a new `request` sets it.
        unsafe { std::env::remove_var("VICTORY_BENCH") };
        std::thread::Builder::new()
            .name("bench end".into())
            .spawn(finish)
            .map_err(|e| tracing::warn!(target: TARGET, "could not start the benchmark's end: {e}"))
            .ok();
    }
}

/// How long after the benchmark the game ends, s (`VICTORY_BENCH_EXIT`: `1` is 3 s, more is that many;
/// `None`: it goes on).
fn exit_after(v: Option<&str>) -> Option<u64> {
    match v?.trim().parse().ok()? {
        0 => None,
        n => Some(n.max(3)),
    }
}

/// How the process ends after a benchmark with `VICTORY_BENCH_EXIT=1` (victory-hle's
/// `lifecycle::end_title`, set from the title-output hook).
pub fn set_quit(quit: fn(&'static str)) {
    let _ = QUIT.set(quit);
}

/// The title presented a frame (`queue.rs`; `shown`: the host showed it). `sample` reads the
/// panel's figures; it is called only at the first present after a segment's start or end mark.
pub(crate) fn presented(shown: bool, sample: impl FnOnce() -> Sample) {
    // The swap chain's presents since the title's frame before (frame generation: more than one).
    static SWAPS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(u64::MAX);
    let swaps = crate::overlay::stats::presents();
    let swaps_before = SWAPS.swap(swaps, Relaxed);
    if !WATCHING.load(Relaxed) && !(IN_PLAY.load(Relaxed) && !GO.load(Relaxed)) {
        return;
    }
    // The frame's draws: the running total's step since the present before; and their mean over
    // the last second's presents (the loading rule's).
    static DRAWS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(u64::MAX);
    static WINDOW: Mutex<DrawWindow> = Mutex::new(DrawWindow::new());
    let total = draws_total();
    let before = DRAWS.swap(total, Relaxed);
    let draws = (before != u64::MAX).then(|| total.saturating_sub(before).min(u64::from(u32::MAX)) as u32);
    let now = Instant::now();
    let draws_1s = WINDOW.lock().unwrap_or_else(|e| e.into_inner()).push(now, draws);
    if !GO.load(Relaxed) && IN_PLAY.load(Relaxed) {
        go_when_quiet(now, crate::pipeline::making(), draws_1s);
    }
    if !WATCHING.load(Relaxed) {
        return;
    }
    let shown_swaps = (swaps_before != u64::MAX).then(|| swaps.saturating_sub(swaps_before).min(u64::from(u32::MAX)) as u32);
    let front = window_in_front();
    let mut run = lock();
    let now = Instant::now();
    let extra = Extra {
        picture: 0, step_ms: None, pace: 0, draws, draws_1s, shown: shown_swaps, front, cuts: crate::sixty::cuts_now(),
        #[cfg(feature = "monitors")]
        link: link::take(now),
    };
    run.present_with(now, shown, extra, sample);
}

/// The title's draws run so far (the panel's DRAWS).
fn draws_total() -> u64 {
    crate::draw::drawn()
}

/// Whether the window the picture is shown in is the foreground window (`None`: no window yet).
fn window_in_front() -> Option<bool> {
    use windows::Win32::UI::WindowsAndMessaging::{GA_ROOT, GetAncestor, GetForegroundWindow};
    let shown = crate::host::shown_window()?;
    // SAFETY: plain queries of window handles.
    unsafe {
        let fg = GetForegroundWindow();
        Some(!fg.0.is_null() && (fg == shown || GetAncestor(shown, GA_ROOT) == GetAncestor(fg, GA_ROOT)))
    }
}

/// A frame whose draws over the last second ([`DrawWindow`]) average fewer than this is a loading
/// or front-end screen (run benchshot1: 14-15 on the loading screen; the world's segments
/// 2,600-11,000 a frame).
pub(crate) const WORLD_DRAWS: u32 = 1000;
/// The span of [`DrawWindow`], s.
const DRAWS_WINDOW_S: f32 = 1.0;

/// The frames' draws over the last [`DRAWS_WINDOW_S`]: one present's own count is not the frame's
/// (run crash1: the panel's total steps per core 2 pass while the title's frames come in pairs, so
/// one present in three to four reads 0 and the next two frames' worth, e.g. 7429, 7505, 7190, 0,
/// 14378; the per-present rule marked 29 of 30 flight segments `loading`). The mean over a second
/// is 1,867-9,270 in every world segment of crash1 and ~14 on a loading screen.
#[derive(Debug)]
pub(crate) struct DrawWindow {
    kept: std::collections::VecDeque<(Instant, u32)>,
    sum: u64,
}

impl DrawWindow {
    pub(crate) const fn new() -> DrawWindow {
        DrawWindow { kept: std::collections::VecDeque::new(), sum: 0 }
    }

    /// The present at `now` drew `draws` (`None`: not known): the mean over the presents of the
    /// last [`DRAWS_WINDOW_S`] (this one included; `None` while none is known).
    pub(crate) fn push(&mut self, now: Instant, draws: Option<u32>) -> Option<u32> {
        if let Some(d) = draws {
            self.kept.push_back((now, d));
            self.sum += u64::from(d);
        }
        while let Some(&(at, d)) = self.kept.front() {
            if now.saturating_duration_since(at).as_secs_f32() <= DRAWS_WINDOW_S {
                break;
            }
            self.kept.pop_front();
            self.sum -= u64::from(d);
        }
        (!self.kept.is_empty()).then(|| (self.sum / self.kept.len() as u64) as u32)
    }
}

/// What each present carries besides its time.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Extra {
    /// Core 2's picture number (0: none).
    pub picture: u64,
    /// The title's game step at the present (its last frame's), ms.
    pub step_ms: Option<f32>,
    /// The even pacer's state ([`pace::frame_state`]): 0 off, 1 on, 2 settling.
    pub pace: u8,
    /// The frame's draws (`None`: not known).
    pub draws: Option<u32>,
    /// The mean draws of the last second's presents ([`DrawWindow`]; `None`: not known).
    pub draws_1s: Option<u32>,
    /// The swap chain's presents since the title's frame before (`None`: not known): 1 without
    /// frame generation, 2 with it at 2x (core 3).
    pub shown: Option<u32>,
    /// Whether our window was the foreground window at the present (`None`: no window yet).
    pub front: Option<bool>,
    /// The recording cuts on at the frame (`crate::sixty`, their bits).
    pub cuts: crate::sixty::Cuts,
    #[cfg(feature = "monitors")]
    link: Option<link::Point>,
}

impl Extra {
    fn loading(&self) -> bool {
        self.draws_1s.is_some_and(|d| d < WORLD_DRAWS)
    }
}

/// The start's signal to the flight (`VICTORY_BENCH_GO`) is given.
static GO: AtomicBool = AtomicBool::new(false);
/// No pipeline may be queued and unmade for this long before the start, s: one quiet present
/// between two bursts of making is not the end of them.
pub(crate) const GO_QUIET_S: f32 = 2.0;

/// When the start's signal is due: `building` pipelines queued and not made at `now`, `draws_1s`
/// the mean draws of the last second's presents ([`DrawWindow`], as the segments' loading rule;
/// `None`: not known), `quiet` the time since when none were building and the world was drawn
/// (`None`: not so now). The signal once that has held for [`GO_QUIET_S`]: run benchshot1's go
/// came while the loading screen was still up (14 draws a frame; its first two segments timed the
/// loading screen).
pub(crate) fn go_due(quiet: &mut Option<Instant>, now: Instant, building: u64, draws_1s: Option<u32>) -> bool {
    if building > 0 || draws_1s.is_none_or(|d| d < WORLD_DRAWS) {
        *quiet = None;
        return false;
    }
    let since = *quiet.get_or_insert(now);
    now.duration_since(since).as_secs_f32() >= GO_QUIET_S
}

/// The start's signal: once the flight is in play (the load and the start screen over) and no
/// pipeline has been building for [`GO_QUIET_S`], `VICTORY_BENCH_GO=1`; the flight holds the
/// world and flies from then on (it waits for nothing else; without the signal, 180 s at most).
/// Pipelines still being built at the start made the first segments' frames depend on what the
/// cache held (docs/topics/benchmark.md "What is held fixed").
fn go_when_quiet(now: Instant, building: u64, draws_1s: Option<u32>) {
    static QUIET: Mutex<(Option<Instant>, Option<Instant>)> = Mutex::new((None, None));
    let mut q = QUIET.lock().unwrap_or_else(|e| e.into_inner());
    let (quiet, play) = &mut *q;
    let play = *play.get_or_insert(now);
    if go_due(quiet, now, building, draws_1s) && !GO.swap(true, Relaxed) {
        // SAFETY: set once, from the render thread; the flight reads it at
        // its next step (as VICTORY_BENCH_ABORT).
        unsafe { std::env::set_var("VICTORY_BENCH_GO", "1") };
        tracing::info!(
            target: TARGET,
            "bench: go {:.1} s after the flight said it is in play: no pipeline building and the world drawn (at least {WORLD_DRAWS} draws a frame over the last {DRAWS_WINDOW_S} s) for {GO_QUIET_S} s",
            now.duration_since(play).as_secs_f32()
        );
    }
}

/// The summary lines (and where the files went) once the run is written (core 3's settings menu
/// shows them).
static RESULT: Mutex<Option<Vec<String>>> = Mutex::new(None);

/// The run's summary lines and where its files went, once it has ended and been written.
pub fn result() -> Option<Vec<String>> {
    RESULT.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

/// (C3BENCHEND) What the end screen shows, once [`result`] is there.
static REPORT: Mutex<Option<crate::benchend::Report>> = Mutex::new(None);

/// The run's end screen's figures, once it has ended and been written.
pub fn report() -> Option<crate::benchend::Report> {
    REPORT.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

/// Where the run stands: the segment being timed (`seq pass spot phase`) and the segments done.
pub fn progress() -> (Option<String>, usize) {
    let run = lock();
    (run.open.as_ref().map(|s| format!("{} {} {} {}", s.seq, s.pass, s.slug, s.phase)), run.rows.len())
}

/// (C3BENCHHUD) The segment being flown, for the progress shown.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Open {
    pub pass: u32,
    pub slug: String,
    pub phase: String,
    /// Its length by the plan (0: travel), and the time since its start, s.
    pub secs: f32,
    pub elapsed: f32,
    pub frames: usize,
}

/// (C3BENCHHUD) A finished segment, for the progress shown.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Tally {
    pub slug: String,
    pub phase: String,
    pub secs: f32,
    pub frames: usize,
    pub ms: f64,
}

/// (C3BENCHHUD) The open segment, and the finished ones from the `from`th on.
pub(crate) fn read(from: usize) -> (Option<Open>, Vec<Tally>) {
    let run = lock();
    let open = run.open.as_ref().map(|s| Open {
        pass: s.pass,
        slug: s.slug.clone(),
        phase: s.phase.clone(),
        secs: s.secs,
        elapsed: s.start.elapsed().as_secs_f32(),
        frames: s.frames.len(),
    });
    let done = run.rows.iter().skip(from);
    let done = done.map(|r| Tally { slug: r.slug.clone(), phase: r.phase.clone(), secs: r.secs, frames: r.frames.len(), ms: r.span_ms });
    (open, done.collect())
}

/// Whether the start's signal (`VICTORY_BENCH_GO`) has been given.
pub fn started() -> bool {
    GO.load(Relaxed)
}

fn lock() -> MutexGuard<'static, Run> {
    static RUN: Mutex<Run> = Mutex::new(Run::new());
    RUN.lock().unwrap_or_else(|e| e.into_inner())
}

/// After `done` or `aborted`: the last segment's line (at the next present, at most 2 s), the
/// summary, the files, and with `VICTORY_BENCH_EXIT=1` the process's clean end 3 s later.
fn finish() {
    let until = Instant::now() + Duration::from_secs(2);
    loop {
        {
            let mut run = lock();
            if run.closing.is_empty() {
                break;
            }
            if Instant::now() >= until {
                // No present came: the segments close without the frame that spans their end.
                let left: Vec<Seg> = run.closing.drain(..).collect();
                for seg in left {
                    run.close(seg, None, None);
                }
                break;
            }
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    WATCHING.store(false, Relaxed);
    let run = lock();
    let mut said = run.summary();
    for line in &said {
        tracing::info!(target: TARGET, "{line}");
    }
    if let Some(prefix) = std::env::var_os("VICTORY_BENCH_OUT").filter(|p| !p.is_empty()) {
        let prefix = std::path::PathBuf::from(prefix);
        match run.write_files(&prefix) {
            Ok((a, b)) => {
                tracing::info!(target: TARGET, "files {} {}", a.display(), b.display());
                said.push(format!("files {} {}", a.display(), b.display()));
            }
            Err(e) => {
                tracing::warn!(target: TARGET, "files not written ({}): {e}", prefix.display());
                said.push(format!("files not written ({}): {e}", prefix.display()));
            }
        }
    }
    let (spots, shown) = run.flown();
    drop(run);
    let mut report = crate::benchend::Report {
        lines: said.clone(),
        plan: crate::benchhud::flown_plan(),
        setup: crate::benchend::setup(),
        spots,
        shown,
        before: None,
    };
    if let Some(prefix) = std::env::var_os("VICTORY_BENCH_OUT").filter(|p| !p.is_empty()).map(std::path::PathBuf::from) {
        let dir = prefix.parent().unwrap_or(std::path::Path::new("")).to_path_buf();
        if let Err(e) = crate::benchend::compare_and_keep(&mut report, &dir) {
            tracing::warn!(target: TARGET, "the runs' history not read or written ({}): {e}", dir.display());
        }
    }
    *REPORT.lock().unwrap_or_else(|e| e.into_inner()) = Some(report);
    // (Core 3: what the settings menu shows at the end, [`result`].)
    *RESULT.lock().unwrap_or_else(|e| e.into_inner()) = Some(said);
    if let Some(wait) = exit_after(std::env::var("VICTORY_BENCH_EXIT").ok().as_deref()) {
        tracing::info!(target: TARGET, "exit: the game ends in {wait} s (VICTORY_BENCH_EXIT)");
        std::thread::sleep(Duration::from_secs(wait));
        match QUIT.get() {
            Some(quit) => quit("benchmark ended"),
            None => {
                tracing::warn!(target: TARGET, "exit: no clean end registered; the process exits");
                std::process::exit(0);
            }
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Marks

/// A mark of the flight's.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Mark {
    Start { plan: String },
    InPlay,
    Segment { seq: u32, pass: u32, slug: String, phase: String, secs: f32 },
    End { seq: u32, verdict: Verdict },
    /// C3BENCH: `inside <seq> start=<0|1|-> checks=<k>/<n> cleared=<c> kept=<r> ...`, before
    /// the segment's end mark: the drawn camera inside a vehicle, and the vehicles removed from the
    /// camera's path (Addons/benchmark/src/stand.rs; docs/topics/benchmark-world.md "Out of vehicles").
    Inside { seq: u32, inside: Inside },
    Done { segments: u32 },
    Aborted { why: String },
    Note,
}

/// What an end mark says of its segment.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Verdict {
    AsPlanned,
    Differs,
    /// No verdict (travel's end line).
    Unstated,
}

/// C3BENCH: a segment's `inside` mark: whether the drawn camera was inside a vehicle at the
/// segment's first check (`None`: travel, or no check), at how many of how many checks, and the
/// vehicles removed from its path and those that could not be.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Inside {
    pub start: Option<bool>,
    pub checks: Option<(u32, u32)>,
    pub cleared: u32,
    pub kept: u32,
}

/// The value after `key=` in a mark's text.
fn mark_field<'a>(text: &'a str, key: &str) -> Option<&'a str> {
    text.split_whitespace().find_map(|w| w.strip_prefix(key)?.strip_prefix('='))
}

/// The mark's text of a line of the benchmark's: `bench: <mark>`.
pub(crate) fn mark_text(line: &str) -> Option<&str> {
    line.trim().strip_prefix("bench: ").map(str::trim)
}

/// Reads a mark (the text after `bench: `).
pub(crate) fn parse_mark(text: &str) -> Option<Mark> {
    let (word, rest) = text.split_once(' ').unwrap_or((text, ""));
    Some(match word {
        "start" => {
            let plan = rest.split_once("plan=").map_or("", |(_, p)| p.split_once(" spots=").map_or(p, |(p, _)| p));
            Mark::Start { plan: plan.trim().to_owned() }
        }
        "in" if rest.trim() == "play" => Mark::InPlay,
        "segment" => {
            let mut w = rest.split_whitespace();
            let seq = w.next()?.parse().ok()?;
            let pass = w.next()?.parse().ok()?;
            let slug = w.next()?.to_owned();
            let phase = w.next()?.to_owned();
            let secs = w.next()?.parse().ok()?;
            Mark::Segment { seq, pass, slug, phase, secs }
        }
        "end" => {
            let seq = rest.split_whitespace().next()?.parse().ok()?;
            let verdict = if rest.contains("DIFFERS from the plan") {
                Verdict::Differs
            } else if rest.trim_end().ends_with("as planned") {
                Verdict::AsPlanned
            } else {
                Verdict::Unstated
            };
            Mark::End { seq, verdict }
        }
        // C3BENCH: the camera in vehicles (`Addons/benchmark` `stand.rs`).
        "inside" => {
            let seq = rest.split_whitespace().next()?.parse().ok()?;
            let start = match mark_field(rest, "start") {
                Some("1") => Some(true),
                Some("0") => Some(false),
                _ => None,
            };
            let checks = mark_field(rest, "checks").and_then(|c| {
                let (k, n) = c.split_once('/')?;
                Some((k.parse().ok()?, n.parse().ok()?))
            });
            let num = |k: &str| mark_field(rest, k).and_then(|v| v.parse().ok()).unwrap_or(0);
            Mark::Inside { seq, inside: Inside { start, checks, cleared: num("cleared"), kept: num("kept") } }
        }
        "done" => Mark::Done { segments: rest.split_whitespace().next().and_then(|n| n.parse().ok()).unwrap_or(0) },
        "aborted" => Mark::Aborted { why: rest.trim().to_owned() },
        "note" => Mark::Note,
        _ => return None,
    })
}

// ---------------------------------------------------------------------------------------------
// Frame statistics

/// A set of frame intervals in figures.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Stats {
    pub frames: usize,
    pub sum_ms: f64,
    pub avg_ms: f64,
    pub p50_ms: f64,
    pub p90_ms: f64,
    pub p99_ms: f64,
    pub max_ms: f64,
    /// 1000 over the mean of the slowest 1 % (0.1 %) of intervals, at least one.
    pub low1_fps: f64,
    pub low01_fps: f64,
    /// Intervals over 50 ms, over 100 ms.
    pub hitch50: usize,
    pub hitch100: usize,
}

/// The figures of `intervals` (ms); `None` without any. Percentiles by nearest rank.
pub(crate) fn stats(intervals: &[f32]) -> Option<Stats> {
    if intervals.is_empty() {
        return None;
    }
    let mut v: Vec<f64> = intervals.iter().map(|&x| f64::from(x)).collect();
    v.sort_by(f64::total_cmp);
    let n = v.len();
    let sum: f64 = v.iter().sum();
    let rank = |p: f64| v[((p / 100.0 * n as f64).ceil() as usize).clamp(1, n) - 1];
    let low = |share: f64| {
        let k = ((n as f64 * share).ceil() as usize).clamp(1, n);
        let mean = v[n - k..].iter().sum::<f64>() / k as f64;
        1000.0 / mean.max(1e-9)
    };
    Some(Stats {
        frames: n,
        sum_ms: sum,
        avg_ms: sum / n as f64,
        p50_ms: rank(50.0),
        p90_ms: rank(90.0),
        p99_ms: rank(99.0),
        max_ms: v[n - 1],
        low1_fps: low(0.01),
        low01_fps: low(0.001),
        hitch50: v.iter().filter(|&&x| x > 50.0).count(),
        hitch100: v.iter().filter(|&&x| x > 100.0).count(),
    })
}

// ---------------------------------------------------------------------------------------------
// The run

/// What the stats panel shows, at one present.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Sample {
    /// The card's memory in use and its budget, bytes (the panel's VRAM).
    pub vram_used: u64,
    pub vram_budget: u64,
    /// The process's committed bytes (the panel's RAM GAME).
    pub ram: u64,
    /// Host pipelines queued and not made (PIPELINES BEING BUILT).
    pub building: u64,
    /// Running totals: the title's calls (DRAWS), the calls dropped (DROPPED, core 2 only), the
    /// card's executing µs (GPU EXECUTING, core 2 with its timestamps).
    pub draws: Option<u64>,
    pub drops: Option<u64>,
    pub gpu_us: Option<u64>,
}

/// The panel's figures now (render thread). Larp keeps no running totals of dropped calls or the
/// card's executing time: `drops` and `gpu_us` are `None`.
pub(crate) fn sample(host: &crate::host::Host) -> Sample {
    let [budget, used, _, _] = host.video_memory().unwrap_or_default();
    Sample {
        vram_used: used,
        vram_budget: budget,
        ram: crate::host::private_resident(),
        building: crate::pipeline::making(),
        draws: Some(crate::draw::drawn()),
        drops: None,
        gpu_us: None,
    }
}

/// How a segment went against the plan.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PlanState {
    AsPlanned,
    Differs,
    Travel,
    /// No end mark (another segment or the run's end came first).
    Cut,
    /// An end mark with no verdict for a flight phase.
    Unknown,
    /// Over a tenth of a flight segment's frames drew under [`WORLD_DRAWS`]: a loading screen
    /// (run benchshot1's downtown settle). Not comparable.
    Loading,
}

impl PlanState {
    fn name(self) -> &'static str {
        match self {
            Self::AsPlanned => "as_planned",
            Self::Differs => "differs",
            Self::Travel => "travel",
            Self::Cut => "cut",
            Self::Unknown => "unknown",
            Self::Loading => "loading",
        }
    }
}

/// A segment being timed.
struct Seg {
    seq: u32,
    pass: u32,
    slug: String,
    phase: String,
    secs: f32,
    start: Instant,
    end: Option<Instant>,
    plan: PlanState,
    /// Each present's (ms since the start mark, ms since the present before).
    frames: Vec<(f32, f32)>,
    /// Each present's [`Extra`] (as `frames`).
    extra: Vec<Extra>,
    unshown: u32,
    first: Option<Sample>,
    /// C3BENCH: the flight's `inside` mark for it.
    inside: Option<Inside>,
}

/// A finished segment.
pub(crate) struct Row {
    pub seq: u32,
    pub pass: u32,
    pub slug: String,
    pub phase: String,
    /// Its length by the plan, s.
    pub secs: f32,
    pub plan: PlanState,
    pub check_ok: bool,
    /// C3BENCH: the flight's `inside` mark for it.
    pub inside: Option<Inside>,
    pub frames: Vec<(f32, f32)>,
    pub extra: Vec<Extra>,
    /// The start mark's time (the card's times are given from it).
    pub start: Instant,
    pub span_ms: f64,
    pub gpu_ms: Option<f64>,
    /// The result line's fields, in order (also the segments file's columns).
    pub fields: Vec<(&'static str, String)>,
}

impl Row {
    /// Whether the summary counts it: as planned, its check good.
    fn used(&self) -> bool {
        self.check_ok && matches!(self.plan, PlanState::AsPlanned | PlanState::Travel)
    }
}

pub(crate) struct Run {
    plan: String,
    ending: String,
    last_present: Option<Instant>,
    open: Option<Seg>,
    /// Ended segments waiting for the present that spans their end.
    closing: Vec<Seg>,
    pub rows: Vec<Row>,
}

/// Phases in the flight's order, for the summary.
const PHASES: [&str; 7] = ["travel", "settle", "look", "route", "climb", "circle", "dash"];

fn ms(d: Duration) -> f64 {
    d.as_secs_f64() * 1e3
}

fn gb(bytes: u64) -> f64 {
    bytes as f64 / (1u64 << 30) as f64
}

impl Run {
    pub(crate) const fn new() -> Run {
        Run { plan: String::new(), ending: String::new(), last_present: None, open: None, closing: Vec::new(), rows: Vec::new() }
    }

    pub(crate) fn note(&mut self, mark: Mark, now: Instant) {
        match mark {
            Mark::Start { plan } => self.plan = plan,
            Mark::Segment { seq, pass, slug, phase, secs } => {
                if let Some(seg) = self.open.take() {
                    self.closing.push(Seg { end: Some(now), plan: PlanState::Cut, ..seg });
                }
                self.open = Some(Seg {
                    seq,
                    pass,
                    slug,
                    phase,
                    secs,
                    start: now,
                    end: None,
                    plan: PlanState::Cut,
                    frames: Vec::with_capacity(4096),
                    extra: Vec::with_capacity(4096),
                    unshown: 0,
                    first: None,
                    inside: None,
                });
            }
            // C3BENCH: kept for the segment's result line.
            Mark::Inside { seq, inside } => match self.open.as_mut() {
                Some(seg) if seg.seq == seq => seg.inside = Some(inside),
                other => tracing::warn!(target: TARGET, seq, open = ?other.map(|s| s.seq), "inside mark of a segment not open"),
            },
            Mark::End { seq, verdict } => match self.open.take() {
                Some(seg) if seg.seq == seq => {
                    let plan = match (seg.phase == "travel", verdict) {
                        (true, _) => PlanState::Travel,
                        (false, Verdict::AsPlanned) => PlanState::AsPlanned,
                        (false, Verdict::Differs) => PlanState::Differs,
                        (false, Verdict::Unstated) => PlanState::Unknown,
                    };
                    self.closing.push(Seg { end: Some(now), plan, ..seg });
                }
                other => {
                    tracing::warn!(target: TARGET, seq, open = ?other.as_ref().map(|s| s.seq), "end mark of a segment not open");
                    self.open = other;
                }
            },
            Mark::Done { segments } => {
                self.end_open(now);
                self.ending = format!("done {segments} segments");
            }
            Mark::Aborted { why } => {
                self.end_open(now);
                self.ending = format!("aborted {why}");
            }
            Mark::InPlay | Mark::Note => {}
        }
    }

    fn end_open(&mut self, now: Instant) {
        if let Some(seg) = self.open.take() {
            self.closing.push(Seg { end: Some(now), plan: PlanState::Cut, ..seg });
        }
    }

    #[cfg(test)]
    pub(crate) fn present(&mut self, now: Instant, shown: bool, sample: impl FnOnce() -> Sample) {
        self.present_with(now, shown, Extra::default(), sample);
    }

    pub(crate) fn present_with(&mut self, now: Instant, shown: bool, extra: Extra, sample: impl FnOnce() -> Sample) {
        let prev = self.last_present.replace(now);
        let wanted = !self.closing.is_empty() || self.open.as_ref().is_some_and(|s| s.first.is_none());
        let taken = wanted.then(sample);
        if !self.closing.is_empty() {
            let straddle = prev.map(|p| ms(now - p));
            let ended: Vec<Seg> = self.closing.drain(..).collect();
            for seg in ended {
                self.close(seg, straddle, taken);
            }
        }
        if let Some(seg) = self.open.as_mut() {
            if seg.first.is_none() {
                seg.first = taken;
            }
            if let Some(p) = prev {
                seg.frames.push((ms(now - seg.start) as f32, ms(now - p) as f32));
                seg.extra.push(extra);
            }
            if !shown {
                seg.unshown += 1;
            }
        }
    }

    /// Ends a segment: its figures, its line. `straddle`: the interval that spans its end mark;
    /// `last`: the sample at the present after its end.
    fn close(&mut self, seg: Seg, straddle: Option<f64>, last: Option<Sample>) {
        let span = ms(seg.end.unwrap_or(seg.start) - seg.start);
        let intervals: Vec<f32> = seg.frames.iter().map(|f| f.1).collect();
        let st = stats(&intervals);
        let first_interval = seg.frames.first().map_or(0.0, |f| f64::from(f.1));
        let check = match &st {
            None => "no_frames",
            Some(s) => {
                // sum - span = (start - present before it) - (end - last present in it)
                let diff = s.sum_ms - span;
                let tol = 0.05;
                if diff <= first_interval + tol && straddle.is_none_or(|x| diff >= -x - tol) { "ok" } else { "FAILED" }
            }
        };
        let f2 = |v: f64| format!("{v:.2}");
        let f1 = |v: f64| format!("{v:.1}");
        let none = || "-".to_owned();
        let mut fields: Vec<(&'static str, String)> = vec![
            ("seq", seg.seq.to_string()),
            ("pass", seg.pass.to_string()),
            ("spot", seg.slug.clone()),
            ("phase", seg.phase.clone()),
            ("secs", format!("{:.1}", seg.secs)),
            ("frames", st.map_or(0, |s| s.frames).to_string()),
            ("span_ms", f1(span)),
            ("sum_ms", st.map_or_else(none, |s| f1(s.sum_ms))),
            ("check", check.to_owned()),
        ];
        let figures: [(&'static str, Option<String>); 10] = [
            ("avg_ms", st.map(|s| f2(s.avg_ms))),
            ("p50_ms", st.map(|s| f2(s.p50_ms))),
            ("p90_ms", st.map(|s| f2(s.p90_ms))),
            ("p99_ms", st.map(|s| f2(s.p99_ms))),
            ("max_ms", st.map(|s| f2(s.max_ms))),
            ("low1_fps", st.map(|s| f1(s.low1_fps))),
            ("low01_fps", st.map(|s| f1(s.low01_fps))),
            ("hitch50", st.map(|s| s.hitch50.to_string())),
            ("hitch100", st.map(|s| s.hitch100.to_string())),
            ("unshown", Some(seg.unshown.to_string())),
        ];
        fields.extend(figures.into_iter().map(|(k, v)| (k, v.unwrap_or_else(none))));
        // C2PACE: how even the frames come (docs/topics/benchmark.md "Pacing"): the presents, the
        // card's finish of each picture, the title's game step.
        let p = pacing(&seg.frames, &seg.extra, |_| true, &card_done);
        let ev = |e: Option<pace::Evenness>| (e.map_or_else(none, |e| format!("{:.0}", e.flips_pct)), e.map_or_else(none, |e| f2(e.change_ms)));
        let (flips, change) = ev(p.presents);
        let (card_flips, card_change) = ev(p.card);
        let (step_flips, step_change) = ev(p.step);
        let loading = seg.extra.iter().filter(|e| e.loading()).count();
        let paced = seg.extra.iter().filter(|e| e.pace == 1).count();
        fields.extend([
            ("flips_pct", flips),
            ("change_ms", change),
            ("card_p50_ms", p.card_p50.map_or_else(none, f2)),
            ("card_flips_pct", card_flips),
            ("card_change_ms", card_change),
            ("card_unknown", p.card_unknown.to_string()),
            ("step_flips_pct", step_flips),
            ("step_change_ms", step_change),
            ("step_card_ms", p.step_card.map_or_else(none, |(v, _)| f2(v))),
            ("step_lag", p.step_card.map_or_else(none, |(_, l)| l.to_string())),
            ("loading_frames", loading.to_string()),
            ("paced_pct", format!("{:.0}", 100.0 * paced as f64 / seg.extra.len().max(1) as f64)),
        ]);
        // Core 3: the swap chain's presents a title frame (frame generation), our window in front.
        let shown: Vec<u32> = seg.extra.iter().filter_map(|e| e.shown).collect();
        let fronts: Vec<bool> = seg.extra.iter().filter_map(|e| e.front).collect();
        fields.extend([
            (
                "shown_per_frame",
                (!shown.is_empty()).then(|| f2(shown.iter().map(|&s| f64::from(s)).sum::<f64>() / shown.len() as f64)).unwrap_or_else(none),
            ),
            (
                "front_pct",
                (!fronts.is_empty())
                    .then(|| format!("{:.0}", 100.0 * fronts.iter().filter(|&&f| f).count() as f64 / fronts.len() as f64))
                    .unwrap_or_else(none),
            ),
        ]);
        let plan = if seg.plan != PlanState::Travel && loading * 10 > seg.extra.len() { PlanState::Loading } else { seg.plan };
        // Per frame over the segment: from the first present after the start mark to the first
        // after the end mark, which `frames` presents apart.
        let n = st.map_or(0, |s| s.frames) as f64;
        let pair = seg.first.zip(last);
        let per_frame = |get: fn(&Sample) -> Option<u64>| {
            pair.and_then(|(a, b)| Some((get(&b)?.saturating_sub(get(&a)?)) as f64 / n)).filter(|_| n > 0.0)
        };
        let gpu_ms = per_frame(|s| s.gpu_us).map(|us| us / 1e3);
        let draws = per_frame(|s| s.draws);
        let drops = per_frame(|s| s.drops);
        fields.push(("gpu_ms", gpu_ms.map_or_else(none, f2)));
        fields.push(("draws", draws.map_or_else(none, |v| format!("{v:.0}"))));
        fields.push(("drops", drops.map_or_else(none, f1)));
        fields.push(("vram_gb", last.map_or_else(none, |b| f2(gb(b.vram_used)))));
        fields.push(("vram_delta_gb", pair.map_or_else(none, |(a, b)| f2(gb(b.vram_used) - gb(a.vram_used)))));
        fields.push(("vram_budget_gb", last.map_or_else(none, |b| f2(gb(b.vram_budget)))));
        fields.push(("ram_gb", last.map_or_else(none, |b| f2(gb(b.ram)))));
        fields.push(("ram_delta_gb", pair.map_or_else(none, |(a, b)| f2(gb(b.ram) - gb(a.ram)))));
        fields.push((
            "pipelines_building",
            format!(
                "{}/{}",
                seg.first.map_or_else(none, |a| a.building.to_string()),
                last.map_or_else(none, |b| b.building.to_string())
            ),
        ));
        fields.push(("plan", plan.name().to_owned()));
        // C3BENCH: the camera in vehicles (the flight's `inside` mark; after `plan`, so the
        // earlier columns keep their places): inside one at the first check (0/1), at how many
        // checks (k/n), vehicles removed from its path and those that could not be ('-': no mark).
        let ins = seg.inside;
        fields.extend([
            ("in_vehicle_start", ins.and_then(|i| i.start).map_or_else(none, |s| u8::from(s).to_string())),
            ("in_vehicle_checks", ins.and_then(|i| i.checks).map_or_else(none, |(k, n)| format!("{k}/{n}"))),
            ("vehicles_cleared", ins.map_or_else(none, |i| i.cleared.to_string())),
            ("vehicles_kept", ins.map_or_else(none, |i| i.kept.to_string())),
        ]);
        let row = Row {
            seq: seg.seq,
            pass: seg.pass,
            slug: seg.slug,
            phase: seg.phase,
            secs: seg.secs,
            plan,
            check_ok: check == "ok",
            inside: ins,
            frames: seg.frames,
            extra: seg.extra,
            start: seg.start,
            span_ms: span,
            gpu_ms,
            fields,
        };
        tracing::info!(target: TARGET, "result {}", line(&row.fields));
        self.rows.push(row);
    }

    /// (C3BENCHEND) Each spot's frame intervals in the flight's order, ms (the segments the summary
    /// counts, all passes), and the pictures shown for each frame of the game.
    fn flown(&self) -> (Vec<(String, Vec<f32>)>, Option<f64>) {
        let mut spots: Vec<(String, Vec<f32>)> = Vec::new();
        let mut shown = (0u64, 0u64);
        for r in self.rows.iter().filter(|r| r.phase != "travel" && r.used()) {
            let at = spots.iter().position(|s| s.0 == r.slug).unwrap_or_else(|| {
                spots.push((r.slug.clone(), Vec::new()));
                spots.len() - 1
            });
            spots[at].1.extend(r.frames.iter().map(|f| f.1));
            for n in r.extra.iter().filter_map(|e| e.shown) {
                shown = (shown.0 + u64::from(n), shown.1 + 1);
            }
        }
        (spots, (shown.1 > 0).then(|| shown.0 as f64 / shown.1 as f64))
    }

    /// The run's summary lines: the run, then each phase over the spots (its segments as planned
    /// with a good check), then `all` (every phase but travel, the same segments), then each spot
    /// (as `all`, its segments; C3BENCHHUD).
    pub(crate) fn summary(&self) -> Vec<String> {
        let count = |p: PlanState| self.rows.iter().filter(|r| r.plan == p).count();
        // C3BENCH: segments whose camera began inside a vehicle, checks inside one, vehicles
        // removed from the path and kept.
        let ins = |f: fn(&Inside) -> u32| self.rows.iter().filter_map(|r| r.inside.as_ref()).map(f).sum::<u32>();
        let mut out = vec![format!(
            "summary run plan={} segments={} as_planned={} differs={} cut={} unknown={} loading={} travel={} checks_failed={} in_vehicle_starts={} in_vehicle_checks={} vehicles_cleared={} vehicles_kept={} ended={}",
            if self.plan.is_empty() { "-" } else { self.plan.as_str() },
            self.rows.len(),
            count(PlanState::AsPlanned),
            count(PlanState::Differs),
            count(PlanState::Cut),
            count(PlanState::Unknown),
            count(PlanState::Loading),
            count(PlanState::Travel),
            self.rows.iter().filter(|r| !r.check_ok && !r.frames.is_empty()).count(),
            ins(|i| u32::from(i.start == Some(true))),
            ins(|i| i.checks.map_or(0, |c| c.0)),
            ins(|i| i.cleared),
            ins(|i| i.kept),
            if self.ending.is_empty() { "-" } else { self.ending.as_str() },
        )];
        let used = Row::used;
        let mut phases: Vec<&str> = PHASES.iter().copied().filter(|p| self.rows.iter().any(|r| r.phase == *p)).collect();
        for r in &self.rows {
            if !phases.contains(&r.phase.as_str()) {
                phases.push(&r.phase);
            }
        }
        let group = |name: &str, rows: Vec<&Row>| -> String {
            let all = rows.len();
            let rows: Vec<&Row> = rows.into_iter().filter(|r| used(r)).collect();
            let intervals: Vec<f32> = rows.iter().flat_map(|r| r.frames.iter().map(|f| f.1)).collect();
            let secs: f64 = rows.iter().map(|r| r.span_ms).sum::<f64>() / 1e3;
            let (gpu, gpu_frames) = rows
                .iter()
                .filter_map(|r| r.gpu_ms.map(|g| (g * r.frames.len() as f64, r.frames.len() as f64)))
                .fold((0.0, 0.0), |a, b| (a.0 + b.0, a.1 + b.1));
            let mut s = format!("summary phase={name} segments={all} used={} secs={secs:.1}", rows.len());
            match stats(&intervals) {
                Some(st) => {
                    let _ = write!(
                        s,
                        " frames={} avg_ms={:.2} p50_ms={:.2} p90_ms={:.2} p99_ms={:.2} max_ms={:.2} low1_fps={:.1} low01_fps={:.1} hitch50={} hitch100={}",
                        st.frames, st.avg_ms, st.p50_ms, st.p90_ms, st.p99_ms, st.max_ms, st.low1_fps, st.low01_fps, st.hitch50, st.hitch100
                    );
                }
                None => s.push_str(" frames=0"),
            }
            if gpu_frames > 0.0 {
                let _ = write!(s, " gpu_ms={:.2}", gpu / gpu_frames);
            }
            s
        };
        for p in &phases {
            out.push(group(p, self.rows.iter().filter(|r| r.phase == *p).collect()));
        }
        out.push(group("all", self.rows.iter().filter(|r| r.phase != "travel").collect()));
        let mut spots: Vec<&str> = Vec::new();
        for r in self.rows.iter().filter(|r| r.phase != "travel") {
            if !spots.contains(&r.slug.as_str()) {
                spots.push(&r.slug);
            }
        }
        for s in spots {
            let said = group(s, self.rows.iter().filter(|r| r.phase != "travel" && r.slug == s).collect());
            out.push(said.replacen("summary phase=", "summary spot=", 1));
        }
        // C2PACE: with the pacer by turns (frames of both states), each phase and all by state,
        // the judged frames of the same segments (changes within runs of one state).
        let states = |v: u8| self.rows.iter().any(|r| r.extra.iter().any(|e| e.pace == v));
        if states(0) && states(1) {
            for p in phases.iter().copied().filter(|p| *p != "travel").chain(["all"]) {
                let rows: Vec<&Row> = self.rows.iter().filter(|r| used(r) && r.phase != "travel" && (p == "all" || r.phase == p)).collect();
                for (state, name) in [(0u8, "off"), (1, "on")] {
                    out.push(pace_group(p, name, &rows, |e| e.pace == state, &card_done));
                }
            }
        }
        out
    }

    /// `<prefix>-segments.csv` (the result lines' fields) and `<prefix>-frames.csv` (seq, pass,
    /// spot, phase, frame, ms since the segment's start, interval ms).
    pub(crate) fn write_files(&self, prefix: &std::path::Path) -> std::io::Result<(std::path::PathBuf, std::path::PathBuf)> {
        let path = |suffix: &str| {
            let mut p = prefix.as_os_str().to_owned();
            p.push(suffix);
            std::path::PathBuf::from(p)
        };
        let (segments, frames) = (path("-segments.csv"), path("-frames.csv"));
        if let Some(dir) = segments.parent().filter(|d| !d.as_os_str().is_empty()) {
            std::fs::create_dir_all(dir)?;
        }
        let mut s = String::new();
        if let Some(first) = self.rows.first() {
            s.push_str(&first.fields.iter().map(|f| f.0).collect::<Vec<_>>().join(","));
            s.push('\n');
        }
        for r in &self.rows {
            s.push_str(&r.fields.iter().map(|f| f.1.as_str()).collect::<Vec<_>>().join(","));
            s.push('\n');
        }
        std::fs::write(&segments, s)?;
        // C2PACE: when the card finished the picture (ms since the start mark; empty: not known),
        // the title's game step at the present, the pacer's state, the frame's draws and their mean
        // over the last second (the loading rule's).
        // Core 3: the swap chain's presents since the frame before (frame generation) and whether
        // our window was in front (1/0; empty: not known).
        let mut f = String::from("seq,pass,spot,phase,frame,ms,interval_ms,card_ms,step_ms,pace,draws,draws_1s,shown,front,cuts\n");
        for r in &self.rows {
            for (i, (at, dt)) in r.frames.iter().enumerate() {
                let e = r.extra.get(i).copied().unwrap_or_default();
                let card = card_done(e.picture).map_or_else(String::new, |t| format!("{:.3}", ms_signed(t, r.start)));
                let step = e.step_ms.map_or_else(String::new, |s| format!("{s:.3}"));
                let draws = e.draws.map_or_else(String::new, |d| d.to_string());
                let draws_1s = e.draws_1s.map_or_else(String::new, |d| d.to_string());
                let shown = e.shown.map_or_else(String::new, |d| d.to_string());
                let front = e.front.map_or_else(String::new, |b| u8::from(b).to_string());
                let _ = writeln!(
                    f,
                    "{},{},{},{},{},{:.3},{:.3},{card},{step},{},{draws},{draws_1s},{shown},{front},{}",
                    r.seq, r.pass, r.slug, r.phase, i, at, dt, e.pace, e.cuts
                );
            }
        }
        std::fs::write(&frames, f)?;
        #[cfg(feature = "monitors")]
        if link::enabled() {
            std::fs::write(path("-tail.csv"), link::csv(&self.rows))?;
        }
        Ok((segments, frames))
    }
}

// ---------------------------------------------------------------------------------------------
// Pacing (C2PACE, docs/topics/benchmark.md "Pacing")

/// When the card finished picture `n`: never known in core 3 (no picture numbers; kept so the
/// pacing figures and files keep core 2's form).
fn card_done(_n: u64) -> Option<Instant> {
    None
}

/// How even a sequence of intervals is (core 2's `victory-gpu` `pace::Evenness`, copied: larp has
/// no pacer module).
mod pace {
    /// How even a sequence of intervals is.
    #[derive(Clone, Copy, Debug, PartialEq)]
    pub(crate) struct Evenness {
        /// The share (%) of changes between successive intervals whose sign reverses the change
        /// before (random ~67 %, strict short/long pairs 100 %).
        pub flips_pct: f64,
        /// The median size of a change between successive intervals, ms.
        pub change_ms: f64,
        /// Changes counted.
        pub changes: usize,
    }

    /// The evenness of `runs` (each a run of successive intervals; changes are taken within a run
    /// only). `None` with fewer than three intervals in every run.
    pub(crate) fn evenness(runs: &[&[f32]]) -> Option<Evenness> {
        let mut changes: Vec<f32> = Vec::new();
        let (mut flips, mut pairs) = (0usize, 0usize);
        for run in runs {
            let d: Vec<f32> = run.windows(2).map(|w| w[1] - w[0]).collect();
            for w in d.windows(2) {
                // (A zero change has no sign: not counted either way.)
                if w[0] != 0.0 && w[1] != 0.0 {
                    pairs += 1;
                    if (w[0] > 0.0) != (w[1] > 0.0) {
                        flips += 1;
                    }
                }
            }
            if d.len() >= 2 {
                changes.extend(d.iter().map(|x| x.abs()));
            }
        }
        if changes.is_empty() {
            return None;
        }
        changes.sort_by(f32::total_cmp);
        Some(Evenness {
            flips_pct: 100.0 * flips as f64 / pairs.max(1) as f64,
            change_ms: f64::from(changes[changes.len() / 2]),
            changes: changes.len(),
        })
    }
}

/// `t` less `from`, ms (negative when before).
fn ms_signed(t: Instant, from: Instant) -> f64 {
    if t >= from { ms(t - from) } else { -ms(from - t) }
}

/// A segment's (or a group's) pacing figures.
#[derive(Debug, Default)]
pub(crate) struct Pacing {
    /// The presents' intervals.
    pub presents: Option<pace::Evenness>,
    /// The intervals between the card's finishes of successive pictures.
    pub card: Option<pace::Evenness>,
    pub card_p50: Option<f64>,
    /// Kept frames with no card time.
    pub card_unknown: usize,
    /// The title's game steps, frame by frame.
    pub step: Option<pace::Evenness>,
    /// The median of |card interval - game step| at the lag (0-3 frames, the step read that many
    /// presents before) that makes it least, and that lag: how far the world's step and the shown
    /// interval differ.
    pub step_card: Option<(f64, usize)>,
}

/// The pacing of `frames` / `extra` (one segment's), over the frames `keep` takes; changes and
/// intervals only between successive kept frames. `card`: a picture's finish.
pub(crate) fn pacing(frames: &[(f32, f32)], extra: &[Extra], keep: impl Fn(&Extra) -> bool, card: &dyn Fn(u64) -> Option<Instant>) -> Pacing {
    let n = frames.len().min(extra.len());
    let kept: Vec<bool> = (0..n).map(|i| keep(&extra[i])).collect();
    let times: Vec<Option<Instant>> = (0..n).map(|i| if kept[i] { card(extra[i].picture) } else { None }).collect();
    // Runs of successive kept frames.
    let runs = |value: &dyn Fn(usize) -> Option<f32>| -> Vec<Vec<f32>> {
        let mut out: Vec<Vec<f32>> = vec![Vec::new()];
        for i in 0..n {
            match value(i).filter(|_| kept[i]) {
                Some(v) => out.last_mut().unwrap().push(v),
                None if !out.last().unwrap().is_empty() => out.push(Vec::new()),
                None => {}
            }
        }
        out.retain(|r| !r.is_empty());
        out
    };
    let ev = |r: &Vec<Vec<f32>>| pace::evenness(&r.iter().map(Vec::as_slice).collect::<Vec<_>>());
    let presents = runs(&|i| Some(frames[i].1));
    // The card's interval of frame i: its picture's finish less the frame before's (both kept).
    let card_iv = |i: usize| -> Option<f32> {
        let (a, b) = (times.get(i.checked_sub(1)?)?.as_ref()?, times[i].as_ref()?);
        (*b >= *a && kept[i - 1]).then(|| ms(*b - *a) as f32)
    };
    let cards = runs(&card_iv);
    let steps = runs(&|i| extra[i].step_ms);
    let mut all_cards: Vec<f32> = cards.iter().flatten().copied().collect();
    all_cards.sort_by(f32::total_cmp);
    let step_card = (0..=3usize)
        .filter_map(|lag| {
            let mut d: Vec<f32> = (lag..n)
                .filter_map(|i| Some((card_iv(i)? - extra[i - lag].step_ms.filter(|_| kept[i - lag])?).abs()))
                .collect();
            if d.len() < 8 {
                return None;
            }
            d.sort_by(f32::total_cmp);
            Some((f64::from(d[d.len() / 2]), lag))
        })
        .min_by(|a, b| a.0.total_cmp(&b.0));
    Pacing {
        presents: ev(&presents),
        card: ev(&cards),
        card_p50: (!all_cards.is_empty()).then(|| f64::from(all_cards[all_cards.len() / 2])),
        card_unknown: (0..n).filter(|&i| kept[i] && times[i].is_none()).count(),
        step: ev(&steps),
        step_card,
    }
}

/// A summary line of phase `phase`'s `rows` (those used), their frames that `keep` takes (pacer
/// state `state`): `summary pace=<state> phase=<p> frames= avg_ms= p50_ms= p99_ms= flips_pct=
/// change_ms= card_p50_ms= card_flips_pct= card_change_ms= step_change_ms= step_card_ms=`.
fn pace_group(phase: &str, state: &str, rows: &[&Row], keep: impl Fn(&Extra) -> bool + Copy, card: &dyn Fn(u64) -> Option<Instant>) -> String {
    let intervals: Vec<f32> = rows.iter().flat_map(|r| r.frames.iter().zip(&r.extra).filter(|(_, e)| keep(e)).map(|(f, _)| f.1)).collect();
    let mut s = format!("summary pace={state} phase={phase} segments={}", rows.len());
    let Some(st) = stats(&intervals) else {
        s.push_str(" frames=0");
        return s;
    };
    let _ = write!(s, " frames={} avg_ms={:.2} p50_ms={:.2} p99_ms={:.2} hitch50={}", st.frames, st.avg_ms, st.p50_ms, st.p99_ms, st.hitch50);
    // Pooled: each segment's figures weighted by its changes (medians of medians would do too;
    // the pooled changes are what is wanted).
    let changes: Vec<Pacing> = rows.iter().map(|r| pacing(&r.frames, &r.extra, keep, card)).collect();
    let pool = |get: fn(&Pacing) -> Option<pace::Evenness>| {
        let v: Vec<pace::Evenness> = changes.iter().filter_map(get).collect();
        let n: usize = v.iter().map(|e| e.changes).sum();
        (n > 0).then(|| {
            let w = |f: fn(&pace::Evenness) -> f64| v.iter().map(|e| f(e) * e.changes as f64).sum::<f64>() / n as f64;
            (w(|e| e.flips_pct), w(|e| e.change_ms))
        })
    };
    let put = |s: &mut String, name: &str, v: Option<(f64, f64)>| match v {
        Some((f, c)) => {
            let _ = write!(s, " {name}flips_pct={f:.0} {name}change_ms={c:.2}");
        }
        None => {
            let _ = write!(s, " {name}flips_pct=- {name}change_ms=-");
        }
    };
    put(&mut s, "", pool(|c| c.presents));
    put(&mut s, "card_", pool(|c| c.card));
    put(&mut s, "step_", pool(|c| c.step));
    let mut cp: Vec<f64> = changes.iter().filter_map(|c| c.card_p50).collect();
    cp.sort_by(f64::total_cmp);
    let mut sc: Vec<f64> = changes.iter().filter_map(|c| c.step_card.map(|x| x.0)).collect();
    sc.sort_by(f64::total_cmp);
    let mid = |v: &[f64]| v.get(v.len() / 2).map_or_else(|| "-".to_owned(), |x| format!("{x:.2}"));
    let _ = write!(s, " card_p50_ms={} step_card_ms={} (segment medians)", mid(&cp), mid(&sc));
    s
}

/// `k=v k=v ...`.
fn line(fields: &[(&'static str, String)]) -> String {
    fields.iter().map(|(k, v)| format!("{k}={v}")).collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_game_ends_three_seconds_after_the_benchmark_or_as_long_as_asked() {
        assert_eq!(["1", "45", "0", "x"].map(|v| exit_after(Some(v))), [Some(3), Some(45), None, None]);
        assert_eq!(exit_after(None), None);
    }

    #[test]
    fn a_stop_before_the_flight_withdraws_the_request() {
        // C3BENCH: asked for at the main menu, the flight not in play yet: Esc gives the input back.
        assert!(withdraw_now(true, false, false));
        // In play or timing: the flight is asked to end the flight instead.
        assert!(!withdraw_now(true, true, false));
        assert!(!withdraw_now(true, false, true));
        // Nothing asked for: nothing to withdraw.
        assert!(!withdraw_now(false, false, false));
    }

    #[test]
    fn marks_are_read_from_the_flights_lines() {
        let seg = "bench: segment 3 1 downtown look 12.0";
        assert_eq!(
            mark_text(seg).and_then(parse_mark),
            Some(Mark::Segment { seq: 3, pass: 1, slug: "downtown".into(), phase: "look".into(), secs: 12.0 })
        );
        assert_eq!(
            mark_text("bench: segment 4 1 downtown route 47.3").and_then(parse_mark),
            Some(Mark::Segment { seq: 4, pass: 1, slug: "downtown".into(), phase: "route".into(), secs: 47.3 })
        );
        assert_eq!(
            mark_text("bench: segment 1 2 key-lento travel 0").and_then(parse_mark),
            Some(Mark::Segment { seq: 1, pass: 2, slug: "key-lento".into(), phase: "travel".into(), secs: 0.0 })
        );
        let start = "bench: start plan= downtown, 10 /circle,look *2 spots=downtown,beach phases=look,circle passes=2 flight_s=84 clock=13:00 date=2026-06-15 weather=clear traffic=0 parked=0 fov=50";
        assert_eq!(mark_text(start).and_then(parse_mark), Some(Mark::Start { plan: "downtown, 10 /circle,look *2".into() }));
        assert_eq!(mark_text("bench: in play").and_then(parse_mark), Some(Mark::InPlay));
        let end = "bench: end 5 bumps=0 off=0/48 far=0.20 camera=(1.0, 2.0, 3.0) planned=(1.0, 2.0, 3.0) as planned";
        assert_eq!(mark_text(end).and_then(parse_mark), Some(Mark::End { seq: 5, verdict: Verdict::AsPlanned }));
        let differs = "bench: end 6 bumps=2 off=3/48 far=4.20 camera=(1.0, 2.0, 3.0) planned=(1.0, 2.0, 3.0) DIFFERS from the plan";
        assert_eq!(mark_text(differs).and_then(parse_mark), Some(Mark::End { seq: 6, verdict: Verdict::Differs }));
        let travel = "bench: end 1 bumps=0 off=0 player=(1.0, 2.0, 3.0) from_landing=0.12 high_path_clearance=40 route_clearance=12.5 at (1.0, 2.0, 3.0)";
        assert_eq!(mark_text(travel).and_then(parse_mark), Some(Mark::End { seq: 1, verdict: Verdict::Unstated }));
        assert_eq!(mark_text("bench: done 31 segments").and_then(parse_mark), Some(Mark::Done { segments: 31 }));
        assert_eq!(
            mark_text("bench: aborted by the host (Esc)").and_then(parse_mark),
            Some(Mark::Aborted { why: "by the host (Esc)".into() })
        );
        assert_eq!(mark_text("bench: note beach the ground did not load in 20 s").and_then(parse_mark), Some(Mark::Note));
        // Not marks.
        assert_eq!(mark_text("tour: done"), None);
        assert_eq!(mark_text("some title line"), None);
        assert_eq!(mark_text("bench: segment x").and_then(parse_mark), None);
        assert_eq!(mark_text("bench: whatever").and_then(parse_mark), None);
    }

    /// C3BENCH: the flight's `inside` line (`Addons/benchmark` `stand.rs`) reaches its segment's result line
    /// after `plan` (the earlier columns keep their places) and the run's summary; a segment without
    /// one says `-`; the flight's `clear` lines are not marks.
    #[test]
    fn the_camera_in_a_vehicle_is_counted_per_segment() {
        let flight = "bench: inside 2 start=1 checks=3/40 cleared=2 kept=0 cleared_at_m=3.1,0.8";
        assert_eq!(
            mark_text(flight).and_then(parse_mark),
            Some(Mark::Inside { seq: 2, inside: Inside { start: Some(true), checks: Some((3, 40)), cleared: 2, kept: 0 } })
        );
        let travel = "bench: inside 1 start=- checks=- cleared=1 kept=1 cleared_at_m=2.0";
        assert_eq!(
            mark_text(travel).and_then(parse_mark),
            Some(Mark::Inside { seq: 1, inside: Inside { start: None, checks: None, cleared: 1, kept: 1 } })
        );
        let clear = "bench: clear 2 look t=0.00 vehicle 0x1234 parked at (1.0, 2.0, 3.0): its origin 0.8 m from the camera's point (1.0, 2.0, 4.0) 0.0 s on, box 8.0x2.6x3.9 m (probes hit 12/15): removed";
        assert_eq!(mark_text(clear).and_then(parse_mark), None);

        let t0 = Instant::now();
        let at = |ms: u64| t0 + Duration::from_millis(ms);
        let mut run = Run::new();
        run.note(Mark::Start { plan: "hamlet".into() }, at(0));
        run.present(at(1), true, || sample(1));
        let mut t = 1;
        for (seq, phase, inside) in [
            (1, "travel", Some(Inside { start: None, checks: None, cleared: 1, kept: 0 })),
            (2, "settle", Some(Inside { start: Some(false), checks: Some((0, 20)), cleared: 0, kept: 0 })),
            (3, "look", Some(Inside { start: Some(true), checks: Some((3, 40)), cleared: 2, kept: 1 })),
            (4, "route", None),
        ] {
            run.note(Mark::Segment { seq, pass: 1, slug: "hamlet".into(), phase: phase.into(), secs: 5.0 }, at(t + 1));
            for _ in 0..10 {
                t += 16;
                run.present(at(t), true, || sample(1));
            }
            if let Some(inside) = inside {
                run.note(Mark::Inside { seq, inside }, at(t + 1));
            }
            let verdict = if phase == "travel" { Verdict::Unstated } else { Verdict::AsPlanned };
            run.note(Mark::End { seq, verdict }, at(t + 1));
        }
        run.note(Mark::Done { segments: 4 }, at(t + 2));
        run.present(at(t + 16), true, || sample(1));
        assert_eq!(run.rows.len(), 4);
        let field = |r: &Row, k: &str| r.fields.iter().find(|f| f.0 == k).map(|f| f.1.clone()).unwrap();
        let names: Vec<&str> = run.rows[0].fields.iter().map(|f| f.0).collect();
        let plan_at = names.iter().position(|n| *n == "plan").unwrap();
        assert_eq!(&names[plan_at + 1..], ["in_vehicle_start", "in_vehicle_checks", "vehicles_cleared", "vehicles_kept"]);
        let (travel, settle, look, route) = (&run.rows[0], &run.rows[1], &run.rows[2], &run.rows[3]);
        assert_eq!((field(travel, "in_vehicle_start"), field(travel, "in_vehicle_checks"), field(travel, "vehicles_cleared")), ("-".into(), "-".into(), "1".into()));
        assert_eq!((field(settle, "in_vehicle_start"), field(settle, "in_vehicle_checks")), ("0".into(), "0/20".into()));
        assert_eq!((field(look, "in_vehicle_start"), field(look, "in_vehicle_checks"), field(look, "vehicles_cleared"), field(look, "vehicles_kept")), ("1".into(), "3/40".into(), "2".into(), "1".into()));
        assert_eq!(field(route, "in_vehicle_start"), "-");
        // The verdicts are the end marks' (the inside line changes none).
        assert_eq!(look.plan, PlanState::AsPlanned);
        let summary = run.summary();
        assert!(summary[0].contains(" in_vehicle_starts=1 in_vehicle_checks=3 vehicles_cleared=3 vehicles_kept=1 ended=done 4 segments"), "{}", summary[0]);
    }

    #[test]
    fn statistics_of_known_intervals() {
        // 98 frames of 10 ms, one of 60, one of 120.
        let mut v = vec![10.0f32; 98];
        v.push(60.0);
        v.push(120.0);
        let s = stats(&v).unwrap();
        assert_eq!(s.frames, 100);
        assert!((s.sum_ms - 1160.0).abs() < 1e-9);
        assert!((s.avg_ms - 11.6).abs() < 1e-9);
        assert_eq!((s.p50_ms, s.p90_ms), (10.0, 10.0));
        assert_eq!(s.p99_ms, 60.0);
        assert_eq!(s.max_ms, 120.0);
        // Slowest 1 % = 1 frame (120 ms); slowest 0.1 % = at least one frame.
        assert!((s.low1_fps - 1000.0 / 120.0).abs() < 1e-9);
        assert!((s.low01_fps - 1000.0 / 120.0).abs() < 1e-9);
        assert_eq!((s.hitch50, s.hitch100), (2, 1));
        // 1000 frames: the slowest 1 % is ten of them.
        let mut w = vec![20.0f32; 990];
        w.extend([40.0f32; 10]);
        let s = stats(&w).unwrap();
        assert!((s.low1_fps - 25.0).abs() < 1e-9);
        assert_eq!(s.p99_ms, 20.0);
        assert!(stats(&[]).is_none());
    }

    fn sample(n: u64) -> Sample {
        Sample {
            vram_used: (8 + n) << 30,
            vram_budget: 30 << 30,
            ram: 12 << 30,
            building: n,
            draws: Some(1000 * n),
            drops: Some(n),
            gpu_us: Some(10_000 * n),
        }
    }

    /// A run with presents every 16 ms, a hitch, and marks between them: each segment gets the
    /// presents made while it was open, the intervals check against the marks, the summary leaves
    /// out travel and the segment that differs.
    #[test]
    fn segments_take_their_presents_and_check_their_length() {
        let t0 = Instant::now();
        let at = |ms: u64| t0 + Duration::from_millis(ms);
        let mut run = Run::new();
        let mut samples = 0u64;
        let mut present = |run: &mut Run, t: u64| {
            run.present(at(t), true, || {
                samples += 1;
                sample(samples)
            })
        };
        run.note(Mark::Start { plan: "downtown".into() }, at(0));
        present(&mut run, 5);
        run.note(Mark::Segment { seq: 1, pass: 1, slug: "downtown".into(), phase: "travel".into(), secs: 0.0 }, at(10));
        for k in 1..=20 {
            present(&mut run, 5 + 16 * k);
        }
        // Travel ends and the look begins at 330 ms, between presents at 325 and 341.
        run.note(Mark::End { seq: 1, verdict: Verdict::Unstated }, at(330));
        run.note(Mark::Segment { seq: 2, pass: 1, slug: "downtown".into(), phase: "look".into(), secs: 12.0 }, at(330));
        let mut t = 325;
        for k in 0..100 {
            t += if k == 50 { 120 } else { 16 };
            present(&mut run, t);
        }
        run.note(Mark::End { seq: 2, verdict: Verdict::AsPlanned }, at(t + 3));
        run.note(Mark::Segment { seq: 3, pass: 1, slug: "downtown".into(), phase: "circle".into(), secs: 30.0 }, at(t + 3));
        for _ in 0..10 {
            t += 16;
            present(&mut run, t);
        }
        run.note(Mark::End { seq: 3, verdict: Verdict::Differs }, at(t + 1));
        run.note(Mark::Done { segments: 3 }, at(t + 2));
        present(&mut run, t + 16);
        assert!(run.closing.is_empty() && run.open.is_none());
        assert_eq!(run.rows.len(), 3);
        let field = |r: &Row, k: &str| r.fields.iter().find(|f| f.0 == k).map(|f| f.1.clone()).unwrap();
        let (travel, look, circle) = (&run.rows[0], &run.rows[1], &run.rows[2]);
        assert_eq!(travel.frames.len(), 20);
        assert_eq!(travel.plan, PlanState::Travel);
        assert_eq!(look.frames.len(), 100);
        assert_eq!(look.plan, PlanState::AsPlanned);
        assert_eq!(circle.plan, PlanState::Differs);
        for r in &run.rows {
            assert!(r.check_ok, "segment {} check {}", r.seq, field(r, "check"));
        }
        // The look's first interval began before it (at 325), its sum (99 x 16 + 120) against its
        // length (330 to 325 + 1704 + 3).
        assert_eq!(field(look, "sum_ms"), "1704.0");
        assert_eq!(field(look, "span_ms"), "1702.0");
        assert_eq!(field(look, "hitch50"), "1");
        assert_eq!(field(look, "hitch100"), "1");
        assert_eq!(field(look, "max_ms"), "120.00");
        // Samples: 1 at the travel's first present, 2 at the look's first (also travel's end),
        // 3 at the circle's first: per frame over 100 presents.
        assert_eq!(field(look, "draws"), "10");
        assert_eq!(field(look, "gpu_ms"), "0.10");
        assert_eq!(field(look, "vram_gb"), "11.00");
        assert_eq!(field(look, "vram_delta_gb"), "1.00");
        assert_eq!(field(look, "pipelines_building"), "2/3");
        assert_eq!(field(look, "plan"), "as_planned");
        let line = line(&look.fields);
        assert!(line.starts_with("seq=2 pass=1 spot=downtown phase=look secs=12.0 frames=100 "), "{line}");
        let summary = run.summary();
        assert!(summary[0].contains("segments=3 as_planned=1 differs=1") && summary[0].ends_with("ended=done 3 segments"), "{}", summary[0]);
        let all = summary.iter().find(|l| l.starts_with("summary phase=all ")).unwrap();
        assert!(all.contains(" segments=2 used=1 ") && all.contains(" frames=100 "), "{all}");
        let circle_line = summary.iter().find(|l| l.starts_with("summary phase=circle ")).unwrap();
        // The end screen's figures are of the same frames.
        let (spots, shown) = run.flown();
        assert_eq!((spots.len(), spots[0].0.as_str(), spots[0].1.len(), shown), (1, "downtown", 100, None));
        assert!(circle_line.contains(" used=0 ") && circle_line.contains(" frames=0"), "{circle_line}");
    }

    /// The start waits for the pipelines: due only after none were building for the whole quiet
    /// time, and a burst in between starts the wait again.
    #[test]
    fn the_start_waits_until_no_pipeline_is_building() {
        let t0 = Instant::now();
        let at = |s: f32| t0 + Duration::from_secs_f32(s);
        let mut quiet = None;
        let world = Some(5000);
        assert!(!go_due(&mut quiet, at(0.0), 12, world));
        assert!(!go_due(&mut quiet, at(1.0), 0, world));
        assert!(!go_due(&mut quiet, at(2.5), 3, world), "a burst after a quiet second");
        assert!(!go_due(&mut quiet, at(3.0), 0, world));
        assert!(!go_due(&mut quiet, at(4.9), 0, world));
        assert!(go_due(&mut quiet, at(5.0), 0, world), "{GO_QUIET_S} s with none building");
        // The loading screen (run benchshot1: 14 draws a frame) holds the start, quiet or not.
        let mut quiet = None;
        assert!(!go_due(&mut quiet, at(0.0), 0, Some(14)));
        assert!(!go_due(&mut quiet, at(5.0), 0, Some(14)));
        assert!(!go_due(&mut quiet, at(6.0), 0, world));
        assert!(!go_due(&mut quiet, at(7.0), 0, Some(15)), "a loading frame starts the wait again");
        assert!(!go_due(&mut quiet, at(8.0), 0, world));
        assert!(go_due(&mut quiet, at(10.0), 0, world));
    }

    /// Run crash1's downtown look (frames 0-39 of bench-crash1-frames.csv: interval ms, draws read
    /// at the present): the panel's total steps per core 2 pass, so presents read 0 and the next two
    /// frames' worth. The per-present rule called 16 of these 40 frames loading (crash1: 29 of 30
    /// flight segments `loading`); over a second they are the world, the segment as planned, and
    /// the start is not held by them. A loading screen's second (14 draws a frame) still is one.
    #[test]
    fn draws_that_alternate_with_zeros_are_the_world_not_a_loading_screen() {
        const LOOK: [(f32, u32); 40] = [
            (33.763, 7429), (33.104, 7505), (51.270, 7190), (33.181, 0), (85.297, 14378), (112.268, 14399), (33.408, 0), (33.540, 0),
            (64.877, 14386), (33.511, 2156), (41.430, 11920), (33.428, 0), (102.038, 13488), (33.492, 5), (44.766, 12801), (33.442, 0),
            (61.821, 12082), (33.542, 0), (46.371, 11876), (33.479, 0), (46.854, 11282), (33.454, 75), (45.501, 11524), (42.161, 5529),
            (34.563, 5311), (32.088, 6595), (33.673, 0), (44.222, 11773), (33.296, 0), (60.526, 12053), (33.506, 0), (52.855, 12300),
            (33.623, 0), (53.064, 12305), (33.637, 0), (55.542, 12490), (33.638, 0), (56.741, 12917), (33.883, 0), (54.489, 12569),
        ];
        assert_eq!(LOOK.iter().filter(|f| f.1 < WORLD_DRAWS).count(), 16, "the per-present rule's count");
        let t0 = Instant::now();
        let at = |ms: f32| t0 + Duration::from_secs_f32(ms / 1e3);
        let mut window = DrawWindow::new();
        let mut run = Run::new();
        let mut t = 0.0f32;
        run.present_with(at(t), true, Extra::default(), Sample::default);
        run.note(Mark::Segment { seq: 3, pass: 1, slug: "downtown".into(), phase: "look".into(), secs: 2.0 }, at(1.0));
        for &(dt, draws) in &LOOK {
            t += dt;
            let draws_1s = window.push(at(t), Some(draws));
            assert!(draws_1s.is_some_and(|d| d >= WORLD_DRAWS), "{t} ms: {draws_1s:?}");
            run.present_with(at(t), true, Extra { draws: Some(draws), draws_1s, ..Extra::default() }, Sample::default);
        }
        run.note(Mark::End { seq: 3, verdict: Verdict::AsPlanned }, at(t + 1.0));
        run.present_with(at(t + 34.0), true, Extra::default(), Sample::default);
        let row = &run.rows[0];
        assert_eq!(row.plan, PlanState::AsPlanned);
        assert_eq!(row.fields.iter().find(|f| f.0 == "loading_frames").unwrap().1, "0");
        // The start (the same frames twice over): GO_QUIET_S after the first present, never set
        // back by a 0.
        let (mut window, mut quiet, mut t, mut go_at) = (DrawWindow::new(), None, 0.0f32, None);
        for &(dt, draws) in LOOK.iter().cycle().take(2 * LOOK.len()) {
            t += dt;
            if go_due(&mut quiet, at(t), 0, window.push(at(t), Some(draws))) && go_at.is_none() {
                go_at = Some(t);
            }
        }
        let go_at = go_at.expect("the start was held");
        assert!((33.763 + GO_QUIET_S * 1e3..33.763 + GO_QUIET_S * 1e3 + 120.0).contains(&go_at), "{go_at}");
        // A loading screen's second, then the world: loading until the second holds the world.
        let mut window = DrawWindow::new();
        let mut t = 0.0f32;
        for _ in 0..60 {
            t += 16.0;
            assert!(window.push(at(t), Some(14)).is_some_and(|d| d < WORLD_DRAWS));
        }
        let first = window.push(at(t + 33.0), Some(0)).unwrap();
        assert!(first < WORLD_DRAWS, "{first}");
        let mut t = t + 33.0;
        let mut world_at = None;
        for &(dt, draws) in LOOK.iter().cycle().take(80) {
            t += dt;
            if window.push(at(t), Some(draws)).is_some_and(|d| d >= WORLD_DRAWS) && world_at.is_none() {
                world_at = Some(t);
            }
        }
        // (Within the window's span after the loading screen's last frame at 960 ms.)
        assert!(world_at.is_some_and(|w| w < 960.0 + DRAWS_WINDOW_S * 1e3 + 100.0), "{world_at:?}");
        assert!(window.push(at(t + 2000.0), None).is_none(), "nothing known in the last second");
    }

    /// A flight segment that times a loading screen is marked `loading` (not comparable); the
    /// pacing figures read short/long pairs, the card's finishes and the game step.
    #[test]
    fn a_loading_screen_is_not_a_flight_and_pairs_are_named() {
        let t0 = Instant::now();
        let at = |ms: f32| t0 + Duration::from_secs_f32(ms / 1e3);
        let mut run = Run::new();
        let mut t = 0.0f32;
        run.present_with(at(t), true, Extra::default(), Sample::default);
        run.note(Mark::Segment { seq: 2, pass: 1, slug: "downtown".into(), phase: "settle".into(), secs: 8.0 }, at(1.0));
        for _ in 0..40 {
            t += 16.0;
            run.present_with(at(t), true, Extra { draws: Some(14), draws_1s: Some(14), ..Extra::default() }, Sample::default);
        }
        run.note(Mark::End { seq: 2, verdict: Verdict::AsPlanned }, at(t + 1.0));
        run.note(Mark::Segment { seq: 3, pass: 1, slug: "downtown".into(), phase: "look".into(), secs: 8.0 }, at(t + 1.0));
        for k in 0..60 {
            t += if k % 2 == 0 { 50.0 } else { 14.0 };
            let e = Extra { picture: k + 1, step_ms: Some(if k % 2 == 0 { 50.0 } else { 14.0 }), pace: 0, draws: Some(6000), draws_1s: Some(6000), shown: Some(2), front: Some(k % 4 != 0), cuts: 5, ..Extra::default() };
            run.present_with(at(t), true, e, Sample::default);
        }
        run.note(Mark::End { seq: 3, verdict: Verdict::AsPlanned }, at(t + 1.0));
        run.present_with(at(t + 16.0), true, Extra::default(), Sample::default);
        let field = |r: &Row, k: &str| r.fields.iter().find(|f| f.0 == k).map(|f| f.1.clone()).unwrap();
        assert_eq!(run.rows[0].plan, PlanState::Loading);
        assert_eq!(field(&run.rows[0], "loading_frames"), "40");
        assert_eq!(field(&run.rows[0], "plan"), "loading");
        let look = &run.rows[1];
        assert_eq!(look.plan, PlanState::AsPlanned);
        assert_eq!(field(look, "flips_pct"), "100");
        assert_eq!(field(look, "change_ms"), "36.00");
        // Core 3: two swap chain presents a title frame (frame generation 2x), in front 3 of 4.
        assert_eq!(field(look, "shown_per_frame"), "2.00");
        assert_eq!(field(look, "front_pct"), "75");
        assert_eq!(field(&run.rows[0], "shown_per_frame"), "-");
        let dir = std::env::temp_dir().join(format!("benchrun-test-fg-{}", std::process::id()));
        let (_, b) = run.write_files(&dir.join("bench-fg")).unwrap();
        let frames = std::fs::read_to_string(&b).unwrap();
        std::fs::remove_dir_all(&dir).unwrap();
        let first_look = frames.lines().find(|l| l.starts_with("3,1,downtown,look,0,")).unwrap();
        assert!(first_look.ends_with(",0,6000,6000,2,0,5"), "{first_look}");
        // The card finished each picture 30 ms after its present: its intervals are the presents'.
        let card = |n: u64| (1..=60).contains(&n).then(|| {
            let i = n as usize - 1;
            look.start + Duration::from_secs_f32((look.frames[i].0 + 30.0) / 1e3)
        });
        let p = pacing(&look.frames, &look.extra, |_| true, &card);
        let c = p.card.unwrap();
        assert!(c.flips_pct == 100.0 && (c.change_ms - 36.0).abs() < 0.01, "{c:?}");
        assert_eq!(p.card_unknown, 0);
        // The step read at each present is that frame's interval: no difference (at lag 0, or 2
        // with pairs this strict).
        let (d, lag) = p.step_card.unwrap();
        assert!(d < 0.01 && lag % 2 == 0, "{d} {lag}");
        // Only frames kept: none.
        assert!(pacing(&look.frames, &look.extra, |e| e.pace == 1, &card).presents.is_none());
    }

    /// A segment whose frames do not add up to its length (a present lost) says so.
    #[test]
    fn a_lost_present_fails_the_check() {
        let t0 = Instant::now();
        let at = |ms: u64| t0 + Duration::from_millis(ms);
        let mut run = Run::new();
        run.present(at(0), true, Sample::default);
        run.note(Mark::Segment { seq: 1, pass: 1, slug: "beach".into(), phase: "dash".into(), secs: 15.0 }, at(1));
        for k in 1..=10 {
            run.present(at(16 * k), true, Sample::default);
        }
        // Frames taken away by hand: the sum no longer covers the length.
        run.open.as_mut().unwrap().frames.truncate(5);
        run.note(Mark::End { seq: 1, verdict: Verdict::AsPlanned }, at(165));
        run.present(at(176), false, Sample::default);
        assert!(!run.rows[0].check_ok);
        assert!(line(&run.rows[0].fields).contains("check=FAILED"));
    }

    #[test]
    fn files_hold_the_segments_and_the_frames() {
        let t0 = Instant::now();
        let at = |ms: u64| t0 + Duration::from_millis(ms);
        let mut run = Run::new();
        run.present(at(0), true, Sample::default);
        run.note(Mark::Segment { seq: 1, pass: 1, slug: "marsh".into(), phase: "settle".into(), secs: 8.0 }, at(1));
        run.present(at(17), false, Sample::default);
        run.present(at(33), true, Sample::default);
        run.note(Mark::Aborted { why: "by the host (Esc)".into() }, at(40));
        run.present(at(50), true, Sample::default);
        assert_eq!(run.rows[0].plan, PlanState::Cut);
        assert_eq!(run.rows[0].fields.iter().find(|f| f.0 == "unshown").unwrap().1, "1");
        let dir = std::env::temp_dir().join(format!("benchrun-test-{}", std::process::id()));
        let (a, b) = run.write_files(&dir.join("bench-x")).unwrap();
        let seg = std::fs::read_to_string(&a).unwrap();
        let frames = std::fs::read_to_string(&b).unwrap();
        std::fs::remove_dir_all(&dir).unwrap();
        let mut lines = seg.lines();
        assert!(lines.next().unwrap().starts_with("seq,pass,spot,phase,secs,frames,span_ms,sum_ms,check,avg_ms"));
        assert!(lines.next().unwrap().starts_with("1,1,marsh,settle,8.0,2,39.0,33.0,ok,16.50"));
        assert_eq!(frames.lines().count(), 3);
        assert!(frames.lines().next().unwrap().ends_with(",interval_ms,card_ms,step_ms,pace,draws,draws_1s,shown,front,cuts"));
        assert_eq!(frames.lines().nth(1).unwrap(), "1,1,marsh,settle,0,16.000,17.000,,,0,,,,,0");
    }
}
