//! (ours, C3BENCH) The benchmark's input side on core 3 (docs/topics/benchmark.md, docs/topics/core3.md
//! "Benchmark"): what core 2 spreads over victory-hle (`kernel.rs` bench_line, `lifecycle.rs`
//! to_front) and victory-gpu (`menu.rs` autostart, the input block), in one module of ours so
//! larp's files change by a call each. The host's timing is `larp_gpu::benchrun`.
//!
//! - The flight's marks (`mods/benchmark`): its lines come to [`benchmark_says`], go to `benchrun` and
//!   the log; its end with
//!   `VICTORY_BENCH_EXIT=1` ends the title as when its window closes.
//! - The input ([`input`], from `gameinput`'s poll): while a benchmark is asked for or runs, the
//!   title gets a pad at rest and no keys (the user's input does not steer the flight), and the
//!   mouse is not held ([`holds_input`]: `mnk` lets the cursor go, no clip, no raw look); Esc in
//!   our window stops the benchmark. With `VICTORY_AUTOSTART=1` or `VICTORY_BENCH` at launch, A
//!   is pressed for 0.3 s every 4 s once larp's pipeline load lets the title have input, until
//!   the benchmark says it is in play (150 s at most).
//! - Unattended runs ([`start`]): `VICTORY_NO_CRASH_DIALOG=1` turns off Windows' crash dialog
//!   (a crashed process then ends instead of waiting on the dialog). Every run brings our
//!   window to the front once it shows (a window behind others is presented at 33.3 ms on this
//!   PC; CGBJ C3FRONT, the user 2026-12-06: the game started out of focus); `VICTORY_WINDOW_FRONT=0`
//!   leaves it.
//! - The settings menu's Benchmark page ([`menu_rows`], [`menu_confirm`]) and the result shown
//!   when a run ends ([`tick`]).

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::time::{Duration, Instant};

use larp_gpu::benchend;
use larp_gpu::benchhud::{self, SPOTS};
use larp_gpu::benchrun;
use larp_gpu::overlay::{self, Band, Row, Span, Tone};

/// The benchmark is in the game (`apps/larp` `run.rs`): it knows this build.
static AVAILABLE: AtomicBool = AtomicBool::new(false);

/// `apps/larp`: the benchmark was placed in the title.
pub fn set_available() {
    AVAILABLE.store(true, Relaxed);
}

fn available() -> bool {
    AVAILABLE.load(Relaxed)
}

fn env_is(name: &str, value: &str) -> bool {
    std::env::var(name).is_ok_and(|v| v.trim() == value)
}

/// At the run's start (`apps/larp` run.rs, after larp's crash filter): the crash dialog off when
/// asked for, and the window brought to the front unless `VICTORY_WINDOW_FRONT=0` (C3FRONT).
pub fn start() {
    if env_is("VICTORY_NO_CRASH_DIALOG", "1") {
        no_crash_dialog();
    }
    if !env_is("VICTORY_WINDOW_FRONT", "0") {
        to_front();
    }
}

/// Windows shows no dialog for a crash of this process, so it ends: larp's own filter
/// (`larp_loader::report_crashes`) logs the crash and passes it on, and the dialog would hold the
/// process (and the run's lock) until someone closes it.
fn no_crash_dialog() {
    use windows_sys::Win32::System::Diagnostics::Debug::{SEM_FAILCRITICALERRORS, SEM_NOGPFAULTERRORBOX, SEM_NOOPENFILEERRORBOX, SetErrorMode};
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn WerSetFlags(flags: u32) -> i32;
    }
    /// `WER_FAULT_REPORTING_NO_UI`.
    const NO_UI: u32 = 0x20;
    // SAFETY: process-wide flags, set before the title runs.
    let wer = unsafe {
        SetErrorMode(SEM_FAILCRITICALERRORS | SEM_NOGPFAULTERRORBOX | SEM_NOOPENFILEERRORBOX);
        WerSetFlags(NO_UI)
    };
    tracing::info!(wer_set_flags = wer, "crash dialog: off (VICTORY_NO_CRASH_DIALOG=1)");
}

/// The game's window brought to the front: tried once a second for up to two minutes (the window
/// shows after the pipeline load starts), until it is in front; once per run (core 2's
/// `lifecycle.rs` to_front).
fn to_front() {
    std::thread::Builder::new()
        .name("window front".into())
        .spawn(|| {
            let mut tries = 0u32;
            for seconds in 1..=120 {
                std::thread::sleep(Duration::from_secs(1));
                let Some((hwnd, front)) = front_try() else { continue };
                tries += 1;
                if front {
                    tracing::info!(
                        tries,
                        seconds,
                        hwnd = format_args!("{:#x}", hwnd as usize),
                        "window: in front (VICTORY_WINDOW_FRONT=0 leaves it)"
                    );
                    return;
                }
            }
            // With no try the game showed no window in that time.
            tracing::warn!(tries, windows = %larp_gpu::over_ours(), "window: not in front after two minutes");
        })
        .map_err(|e| tracing::warn!("window: the front thread did not start: {e}"))
        .ok();
}

/// One try: the window asked to the front and whether it is there after; `None` before the game
/// shows one. A process started from behind may not take the foreground itself, so this thread's
/// input is joined to the foreground thread's for the call.
///
/// CGBJ C3FRONT2: the game's window ([`larp_gpu::title_window`]), never the first visible one of the
/// process. Windows gives a program started from a terminal the terminal's `PseudoConsoleWindow`
/// too; asked to the front, that one hands it to the terminal, so each try took the focus from the
/// game and none ended it (run c3playcheck: 37 frames of ~310 ms, one a try;
/// docs/topics/workflow.md "The window watch").
fn front_try() -> Option<(windows_sys::Win32::Foundation::HWND, bool)> {
    use windows_sys::Win32::System::Threading::{AttachThreadInput, GetCurrentThreadId};
    use windows_sys::Win32::UI::WindowsAndMessaging as wm;
    let hwnd = larp_gpu::title_window()?.0;
    // SAFETY: a window of this process (a stale handle just fails); the threads' input is joined
    // only for the call.
    let front = unsafe {
        let fg = wm::GetForegroundWindow();
        if fg != hwnd {
            let fg_thread = if fg.is_null() { 0 } else { wm::GetWindowThreadProcessId(fg, std::ptr::null_mut()) };
            let me = GetCurrentThreadId();
            let joined = fg_thread != 0 && fg_thread != me && AttachThreadInput(me, fg_thread, 1) != 0;
            wm::BringWindowToTop(hwnd);
            wm::SetForegroundWindow(hwnd);
            if joined {
                AttachThreadInput(me, fg_thread, 0);
            }
        }
        wm::GetForegroundWindow() == hwnd
    };
    Some((hwnd, front))
}

/// The game's own first-time setup (its agreements and settings screens) is over: play began in this
/// session (the benchmark's line), or an earlier session left its saves ([`setup_done`]).
static SET_UP: AtomicBool = AtomicBool::new(false);

/// The benchmark's line as play begins (`mods/benchmark/src/bench.rs` `Runs::step`).
const PLAY_BEGAN: &str = "bench: play has begun";

/// CGBJ C3BENCHSETUP (the user, 2026-12-10: started at the first launch, the benchmark gets stuck in
/// the game's setup menus): whether the menu may start a benchmark. Until the game has been played
/// once, A from its start screen leads into its agreements and settings, with the input held.
fn setup_done() -> bool {
    if SET_UP.load(Relaxed) {
        return true;
    }
    let done = crate::modules::xgamesave::played(&crate::runtime::title().saves());
    if done {
        SET_UP.store(true, Relaxed);
    }
    done
}

/// Whether the menu's "Run benchmark" has to wait for the game's first-time setup.
pub(crate) fn waits_for_setup() -> bool {
    available() && !benchrun::active() && !setup_done()
}

/// What the menu says then.
pub(crate) const SETUP_FIRST: &str = "Not yet: first finish the game's own setup and start playing.";

/// A line of the benchmark's (`mods/benchmark`): to the log, among the title's own, and its marks to
/// `benchrun`.
pub fn benchmark_says(line: &str) {
    tracing::info!(target: "title", "{line}");
    if line == PLAY_BEGAN {
        SET_UP.store(true, Relaxed);
    }
    static QUIT: std::sync::Once = std::sync::Once::new();
    QUIT.call_once(|| benchrun::set_quit(|why| crate::modules::lifecycle::end_title(why, Box::new(|| {}))));
    benchrun::note_line(line);
}

/// Whether the user's input is kept from the game and the mouse let go: while a benchmark is
/// asked for or runs.
pub(crate) fn holds_input() -> bool {
    benchrun::blocking()
}

/// What a poll gives the title.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Input {
    /// The user's pad and keys are kept from the title.
    pub hold: bool,
    /// The auto-start's press of A.
    pub press_a: bool,
}

/// The auto-start's press: 0.3 s ...
const PULSE_DOWN: Duration = Duration::from_millis(300);
/// ... every 4 s ...
const PULSE_EVERY: Duration = Duration::from_secs(4);
/// ... for this long at most after the title first has input.
const PULSE_FOR: Duration = Duration::from_secs(150);

/// Whether the auto-start presses A at `since` into its pulses: `None` once it has pressed for
/// [`PULSE_FOR`].
pub(crate) fn pulse(since: Duration) -> Option<bool> {
    (since < PULSE_FOR).then(|| since.as_nanos() % PULSE_EVERY.as_nanos() < PULSE_DOWN.as_nanos())
}

/// A benchmark asked for from the settings menu presses only after this long: in play already, the
/// benchmark says so before it (it reads `VICTORY_BENCH` at every step), so nothing is pressed in the
/// world.
const MENU_GRACE: Duration = Duration::from_secs(2);

/// Whether the auto-start presses A `since` its clock began: `None` once it has given up. For a
/// benchmark asked for from the settings menu (`from_menu`), nothing during [`MENU_GRACE`], then
/// the pulses.
pub(crate) fn press(since: Duration, from_menu: bool) -> Option<bool> {
    if !from_menu {
        return pulse(since);
    }
    since.checked_sub(MENU_GRACE).map_or(Some(false), pulse)
}

/// The auto-start is wanted: `VICTORY_AUTOSTART=1`, or `VICTORY_BENCH` set at launch.
pub(crate) fn autostart_wanted() -> bool {
    static WANTED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *WANTED.get_or_init(|| {
        env_is("VICTORY_AUTOSTART", "1") || std::env::var_os("VICTORY_BENCH").is_some_and(|v| !v.is_empty())
    })
}

/// A poll's share (`gameinput`, after larp's settings menu and pipeline hold): `escape`, whether
/// Esc is held in our window; `pipelines_hold`, whether larp's pipeline load holds the title at its
/// menu (`larp_gpu::pipeline::holding_input`).
pub(crate) fn input(escape: bool, pipelines_hold: bool) -> Input {
    tick();
    let hold = holds_input();
    // Once per press (every run of a session can be stopped: the user, 2026-12-06).
    static ESC: AtomicBool = AtomicBool::new(false);
    if hold && escape && !ESC.swap(true, Relaxed) {
        tracing::info!("bench: Esc: the benchmark is stopped");
        benchrun::request_abort();
    }
    if !escape {
        ESC.store(false, Relaxed);
    }
    let mut press_a = false;
    // The pulses' clock starts when the title can take a press: a poll before larp's pipeline
    // hold begins (the first ~5 s) or during it must not start it, or a long pre-launch load (9 min
    // in c3bench1) used up the 150 s before the first press could reach the menu.
    static FIRST: Mutex<Option<Instant>> = Mutex::new(None);
    // CGBJ C3BENCH (the user, 2026-12-06: "Run benchmark" from F10 at the main menu held the input
    // and never entered the game): a benchmark asked for from the settings menu starts the game too.
    let from_menu = !autostart_wanted() && benchrun::active();
    // Nothing to start either: a benchmark asked for, stopped with Esc and asked for again gets its
    // own 150 s of presses, not what was left of the first one's.
    if pipelines_hold || !(autostart_wanted() || from_menu) {
        *FIRST.lock().unwrap_or_else(|e| e.into_inner()) = None;
    }
    if (autostart_wanted() || from_menu) && !benchrun::in_play() && !pipelines_hold {
        static SAID: AtomicBool = AtomicBool::new(false);
        let now = Instant::now();
        let first = *FIRST.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert(now);
        match press(now.duration_since(first), from_menu) {
            Some(down) => {
                if !SAID.swap(true, Relaxed) {
                    tracing::info!("bench: auto-start: A pressed for 0.3 s every 4 s until the benchmark is in play (150 s at most)");
                }
                press_a = down;
            }
            None => {
                static GAVE_UP: AtomicBool = AtomicBool::new(false);
                if !GAVE_UP.swap(true, Relaxed) {
                    tracing::warn!("bench: auto-start: the benchmark did not say it is in play in 150 s of presses; stopped pressing");
                }
            }
        }
    }
    Input { hold, press_a }
}

// ---------------------------------------------------------------------------------------------
// The settings menu's page and the result

/// The plan the menu runs with nothing picked: every spot, the world's default phases (street
/// level in the real world).
const MENU_PLAN: &str = "all";

/// The flight's phases in order (`bench.rs`, `PHASES`), and which the real world flies when
/// a plan names none (`STREET_PHASES`).
const PHASES: [&str; 6] = ["settle", "look", "route", "climb", "circle", "dash"];
const STREET: [bool; 6] = [true, true, true, false, false, false];
/// The passes the Passes row goes through.
const PASSES: [u32; 5] = [1, 2, 3, 4, 6];

/// (C3BENCHPICK, the user, 2026-12-06: "make it able to choose specific part(s) of the benchmark or
/// all") What the Benchmark page runs: every part, or the spots and phases picked, and the passes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Pick {
    cursor: usize,
    all: bool,
    spots: [bool; SPOTS.len()],
    phases: [bool; PHASES.len()],
    passes: usize,
    /// The deterministic world (`VICTORY_BENCH_WORLD=clean`): no people, traffic or parked cars.
    clean: bool,
}

impl Pick {
    const fn new() -> Pick {
        Pick { cursor: 0, all: true, spots: [false; SPOTS.len()], phases: STREET, passes: 0, clean: false }
    }

    /// The page's rows that can be picked: Run, All, each spot, each phase, Passes, World.
    const ROWS: usize = 4 + SPOTS.len() + PHASES.len();
    const RUN: usize = 0;
    const ALL: usize = 1;
    const FIRST_SPOT: usize = 2;
    const FIRST_PHASE: usize = Self::FIRST_SPOT + SPOTS.len();
    const PASSES_ROW: usize = Self::FIRST_PHASE + PHASES.len();
    const WORLD_ROW: usize = Self::PASSES_ROW + 1;

    /// What the trainer reads as `VICTORY_BENCH_WORLD`.
    fn world(&self) -> &'static str {
        if self.clean { "clean" } else { "real" }
    }

    /// The plan text the trainer reads (`bench::parse_in`): `all` with nothing picked; else the
    /// spots, `/` the phases (none named: the world's default), `*` the passes.
    fn plan(&self) -> Result<String, &'static str> {
        let passes = PASSES[self.passes % PASSES.len()];
        if self.all {
            return Ok(if passes == 1 { MENU_PLAN.to_owned() } else { format!("{MENU_PLAN}*{passes}") });
        }
        let spots: Vec<&str> = SPOTS.iter().zip(self.spots).filter(|(_, on)| *on).map(|((slug, _), _)| *slug).collect();
        if spots.is_empty() {
            return Err("Pick a spot first (or All).");
        }
        let phases: Vec<&str> = PHASES.iter().zip(self.phases).filter(|(_, on)| *on).map(|(p, _)| *p).collect();
        if phases.is_empty() {
            return Err("Pick a phase first (or All).");
        }
        let mut plan = format!("{}/{}", spots.join(","), phases.join(","));
        if passes != 1 {
            plan.push_str(&format!("*{passes}"));
        }
        Ok(plan)
    }

    /// Up/Down move; A/Enter flips the row (Run runs: the caller's).
    fn act(&mut self, act: u32) {
        use crate::settings::{CONFIRM, DOWN, UP};
        if act & UP != 0 {
            self.cursor = (self.cursor + Self::ROWS - 1) % Self::ROWS;
        } else if act & DOWN != 0 {
            self.cursor = (self.cursor + 1) % Self::ROWS;
        } else if act & CONFIRM != 0 {
            match self.cursor {
                Self::ALL => self.all = !self.all,
                Self::PASSES_ROW => self.passes = (self.passes + 1) % PASSES.len(),
                Self::WORLD_ROW => self.clean = !self.clean,
                k if (Self::FIRST_SPOT..Self::FIRST_PHASE).contains(&k) => {
                    self.spots[k - Self::FIRST_SPOT] ^= true;
                    self.all = false;
                }
                k if (Self::FIRST_PHASE..Self::PASSES_ROW).contains(&k) => {
                    self.phases[k - Self::FIRST_PHASE] ^= true;
                    self.all = false;
                }
                _ => {}
            }
        }
    }
}

static PICK: Mutex<Pick> = Mutex::new(Pick::new());

fn pick() -> std::sync::MutexGuard<'static, Pick> {
    // The world given at launch is what the page starts with.
    static GIVEN: std::sync::Once = std::sync::Once::new();
    GIVEN.call_once(|| {
        let clean = std::env::var("VICTORY_BENCH_WORLD").is_ok_and(|w| matches!(w.trim().to_ascii_lowercase().as_str(), "clean" | "deterministic"));
        PICK.lock().unwrap_or_else(|e| e.into_inner()).clean = clean;
    });
    PICK.lock().unwrap_or_else(|e| e.into_inner())
}

/// The pick's rows on the Benchmark page.
fn pick_rows(p: &Pick) -> Vec<Row> {
    let mark = |on: bool| if on { "[x]" } else { "[ ]" };
    let band = |k: usize| if p.cursor == k { Band::Selected } else { Band::Plain };
    let tone = |on: bool| if on { Tone::Value } else { Tone::Dim };
    let mut rows = Vec::new();
    let plan = p.plan();
    rows.push(Row {
        band: band(Pick::RUN),
        spans: vec![span(2, "Run benchmark", Tone::Heading), span(24, plan.clone().unwrap_or_default(), Tone::Value)],
    });
    rows.push(Row {
        band: band(Pick::ALL),
        spans: vec![span(2, format!("{} All parts", mark(p.all)), tone(p.all)), span(24, "every spot, the world's phases", Tone::Dim)],
    });
    for (k, (_, name)) in SPOTS.iter().enumerate() {
        let on = !p.all && p.spots[k];
        rows.push(Row { band: band(Pick::FIRST_SPOT + k), spans: vec![span(4, format!("{} {name}", mark(on)), tone(on))] });
    }
    for (k, name) in PHASES.iter().enumerate() {
        let on = p.phases[k];
        let about = if STREET[k] { "street level" } else { "from above" };
        rows.push(Row {
            band: band(Pick::FIRST_PHASE + k),
            spans: vec![span(4, format!("{} phase {name}", mark(on)), tone(on && !p.all)), span(24, about, Tone::Dim)],
        });
    }
    rows.push(Row {
        band: band(Pick::PASSES_ROW),
        spans: vec![span(2, "Passes", Tone::Text), span(24, PASSES[p.passes % PASSES.len()].to_string(), Tone::Value)],
    });
    rows.push(Row {
        band: band(Pick::WORLD_ROW),
        spans: vec![
            span(2, "Deterministic world", Tone::Text),
            span(24, if p.clean { "on: no people, traffic or parked cars" } else { "off: the game's own people and traffic" }, Tone::Value),
        ],
    });
    rows
}

/// Whether the page's picks take Up, Down and A: there is a benchmark, and no run flying or being written. A run
/// that has ended with its result leaves them free (the user, 2026-12-06: "after running a benchmark
/// I can not set any other options": they asked for no result and no ended run, so after the first
/// run only Run took a press).
fn picking(available: bool, writing: bool, active: bool) -> bool {
    available && !writing && !active
}

/// (C3BENCHPICK) What is pressed on the Benchmark page: a note for the menu, and whether it closes.
pub(crate) fn menu_act(act: u32) -> (Option<String>, bool) {
    if !picking(available() && !waits_for_setup(), benchrun::writing(), benchrun::active()) || (act & crate::settings::CONFIRM != 0 && pick().cursor == Pick::RUN) {
        return if act & crate::settings::CONFIRM != 0 { menu_confirm() } else { (None, false) };
    }
    pick().act(act);
    (None, false)
}

/// Shows the run's result in the middle of the picture once it has ended (60 s, unless the
/// settings menu is open), from the poll.
/// Each run of a session gets its own (the user, 2026-12-06: any number of runs in a row).
fn tick() {
    // The run whose result was shown, and since when while it still shows.
    static SHOWN: Mutex<(Option<u32>, Option<Instant>)> = Mutex::new((None, None));
    let run = benchrun::run_number();
    let mut shown = SHOWN.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(at) = shown.1 {
        // 60 s over, or another run asked for: the result goes.
        if (at.elapsed() >= Duration::from_secs(60) || shown.0 != Some(run)) && !crate::settings::menu_open() {
            overlay::hide();
            shown.1 = None;
        }
    }
    if shown.0 == Some(run) {
        return;
    }
    if benchrun::result().is_some()
        && !crate::settings::menu_open()
        && let Some(report) = benchrun::report()
    {
        overlay::show(benchend::panel(&report));
        *shown = (Some(run), Some(Instant::now()));
    }
}

#[cfg(test)]
const COLUMNS: u16 = 76;

fn span(column: u16, text: impl Into<String>, tone: Tone) -> Span {
    Span { column, text: text.into(), tone }
}

fn rule_row() -> Row {
    Row { band: Band::Rule, spans: Vec::new() }
}

fn plain(text: impl Into<String>, tone: Tone) -> Row {
    Row { band: Band::Plain, spans: vec![span(1, text, tone)] }
}

/// `k=v` of a summary line.
fn field<'a>(line: &'a str, key: &str) -> Option<&'a str> {
    line.split_whitespace().find_map(|w| w.strip_prefix(key).and_then(|r| r.strip_prefix('=')))
}

/// The run before in two lines, above the picks (the page stays short enough for any display):
/// its segments and the whole run's figures, then its CSV.
fn last_run_rows(lines: &[String], run: u32) -> Vec<Row> {
    let find = |prefix: &str| lines.iter().find_map(|l| l.strip_prefix(prefix));
    let mut said = format!("The last run (run {} of this session)", run.max(1));
    if let Some(r) = find("summary run ") {
        said.push_str(&format!(": {} segments", field(r, "segments").unwrap_or("-")));
    }
    if let Some(all) = find("summary phase=all ") {
        let avg = field(all, "avg_ms").and_then(|v| v.parse::<f64>().ok()).filter(|v| *v > 0.0);
        said.push_str(&format!(
            "; {} ms avg ({} fps), p99 {} ms, 1% low {} fps",
            avg.map_or("-".to_owned(), |v| format!("{v:.1}")),
            avg.map_or("-".to_owned(), |v| format!("{:.1}", 1000.0 / v)),
            field(all, "p99_ms").unwrap_or("-"),
            field(all, "low1_fps").unwrap_or("-")
        ));
    }
    let mut rows = vec![plain(said, Tone::Heading)];
    match find("files ").and_then(|f| f.split_whitespace().next()) {
        Some(csv) => rows.push(plain(format!("CSV: {csv}"), Tone::Later)),
        None => rows.push(plain("CSV: not written", Tone::Dim)),
    }
    rows
}

/// The rows of the settings menu's Benchmark page under its title.
pub(crate) fn menu_rows() -> Vec<Row> {
    let mut rows = Vec::new();
    if !available() {
        rows.push(plain("Not available: the benchmark does not know this build of the game.", Tone::Fixed));
        return rows;
    }
    if benchrun::writing() {
        rows.push(plain("The run has ended: writing its result and files ...", Tone::Now));
        return rows;
    }
    if benchrun::active() {
        let (segment, done) = benchrun::progress();
        rows.push(plain(
            match (benchrun::started(), segment) {
                (false, _) => "Waiting for the start: no pipeline building, the world drawn, 2 s.".to_owned(),
                (true, Some(s)) => benchhud::status().unwrap_or_else(|| format!("Running: segment {s}; {done} segments done.")),
                (true, None) => format!("Running: between segments; {done} done."),
            },
            Tone::Now,
        ));
        rows.push(plain("Your mouse and keys are free meanwhile; the game ignores them.", Tone::Text));
        rows.push(plain("A/Enter: stop the benchmark.", Tone::Dim));
        return rows;
    }
    if waits_for_setup() {
        rows.push(plain(SETUP_FIRST, Tone::Fixed));
        rows.push(plain("At its first start the game shows its agreements and settings. A benchmark", Tone::Text));
        rows.push(plain("started now would hold your input and stop there. Close this menu, go through", Tone::Text));
        rows.push(plain("them and play until you control your character; then this page is ready.", Tone::Text));
        return rows;
    }
    // The run before, in short (the user, 2026-12-06: any number of runs in a row): its segments, the
    // whole run's line and its files.
    if let Some(lines) = benchrun::result() {
        rows.extend(last_run_rows(&lines, benchrun::run_number()));
        rows.push(rule_row());
    }
    let clean = {
        let p = pick();
        rows.extend(pick_rows(&p));
        p.clean
    };
    rows.push(plain(
        if clean {
            "The same empty world every run, to compare runs. All parts: every phase."
        } else {
            "Differs a little every run, as play does. All parts: settle, look, route."
        },
        Tone::Text,
    ));
    rows.push(plain("The clock at 13:00 and clear weather held; every spot once: about 8-10 minutes.", Tone::Text));
    rows.push(plain("From the main menu the game is started for you (A pressed every 4 s).", Tone::Text));
    rows.push(plain("The game ignores your mouse and keys meanwhile and lets the mouse go;", Tone::Text));
    rows.push(plain("Esc in the game window stops it. Keep the window in front: behind others", Tone::Text));
    rows.push(plain("it is shown at a lower rate and the result is not comparable (front_pct).", Tone::Text));
    rows
}

/// A/Enter on the Benchmark page: a note for the menu, and whether the menu closes.
pub(crate) fn menu_confirm() -> (Option<String>, bool) {
    if !available() {
        return (Some("Not available: the benchmark does not know this build of the game.".to_owned()), false);
    }
    if benchrun::writing() {
        return (Some("The last run is still being written: a moment.".to_owned()), false);
    }
    if benchrun::active() {
        benchrun::request_abort();
        tracing::info!("bench: stopped from the settings menu");
        return (Some("Stopping the flight.".to_owned()), false);
    }
    if waits_for_setup() {
        tracing::info!("bench: not started from the settings menu: the game's first-time setup comes first (no story save, not in play yet)");
        return (Some(SETUP_FIRST.to_owned()), false);
    }
    // Every run its own files: the menu's are stamped with the time; a prefix given at launch gets
    // `-run<n>` from the second run of the session on (the first keeps it as given).
    static USERS_OUT: std::sync::OnceLock<Option<std::ffi::OsString>> = std::sync::OnceLock::new();
    let users = USERS_OUT.get_or_init(|| std::env::var_os("VICTORY_BENCH_OUT").filter(|v| !v.is_empty()));
    let out = match users {
        Some(p) if benchrun::ended() => {
            let mut p = p.clone();
            p.push(format!("-run{}", benchrun::run_number() + 1));
            std::path::PathBuf::from(p)
        }
        Some(p) => std::path::PathBuf::from(p),
        None => crate::runtime::title().settings_file().with_file_name("bench").join(format!("bench-{}", stamp())),
    };
    // SAFETY: set from the input thread; read by `benchrun` at the run's end.
    unsafe { std::env::set_var("VICTORY_BENCH_OUT", &out) };
    let (plan, world) = {
        let p = pick();
        match p.plan() {
            Ok(plan) => (plan, p.world()),
            Err(why) => return (Some(why.to_owned()), false),
        }
    };
    // SAFETY: as above; the benchmark reads it when it takes the plan.
    unsafe { std::env::set_var("VICTORY_BENCH_WORLD", world) };
    benchrun::request(&plan);
    tracing::info!(
        plan = %plan,
        out = %std::env::var("VICTORY_BENCH_OUT").unwrap_or_default(),
        "bench: started from the settings menu"
    );
    (None, true)
}

/// The local time as `YYYYMMDD-HHMMSS`.
fn stamp() -> String {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        /// SYSTEMTIME: year, month, day of the week, day, hour, minute, second, ms.
        fn GetLocalTime(time: *mut [u16; 8]);
    }
    let mut t = [0u16; 8];
    // SAFETY: fills the eight words of a SYSTEMTIME.
    unsafe { GetLocalTime(&mut t) };
    format!("{:04}{:02}{:02}-{:02}{:02}{:02}", t[0], t[1], t[3], t[4], t[5], t[6])
}

#[cfg(test)]
mod tests {
    use super::*;

    /// (C3BENCHPICK) The page's spots and phases are the flight's, in its order.
    #[test]
    fn the_picks_name_the_flights_spots_and_phases() {
        let spots = include_str!("../../../mods/benchmark/src/spots.rs");
        let slugs: Vec<&str> = spots.match_indices("spot(\"").map(|(i, m)| &spots[i + m.len()..]).map(|r| &r[..r.find('"').unwrap()]).collect();
        assert_eq!(slugs, SPOTS.iter().map(|(s, _)| *s).collect::<Vec<_>>());
        let bench = include_str!("../../../mods/benchmark/src/bench.rs");
        assert!(bench.contains("pub const PHASES: [Phase; 6] = [Phase::Settle, Phase::Look, Phase::Route, Phase::Climb, Phase::Circle, Phase::Dash];"));
        assert!(bench.contains("pub const STREET_PHASES: [Phase; 3] = [Phase::Settle, Phase::Look, Phase::Route];"));
    }

    /// The benchmark says that play began in the words the host looks for, and its line opens the
    /// menu's benchmark.
    #[test]
    fn play_beginning_ends_the_wait_for_the_setup() {
        assert!(include_str!("../../../mods/benchmark/src/bench.rs").contains(&format!("say!(\"{PLAY_BEGAN}\")")));
        assert!(SETUP_FIRST.len() < COLUMNS as usize);
        benchmark_says("bench: in");
        assert!(!SET_UP.load(Relaxed));
        benchmark_says("bench: play has begun");
        assert!(SET_UP.load(Relaxed) && setup_done());
    }

    /// After a run has ended and its result is written, the picks take presses again; only a run
    /// flying or being written holds them.
    #[test]
    fn the_picks_take_presses_after_a_run() {
        assert!(picking(true, false, false), "after a run, its result shown");
        assert!(!picking(true, true, false), "while the result is written");
        assert!(!picking(true, false, true), "while a run flies");
        assert!(!picking(false, false, false), "no trainer");
        let mut p = Pick::new();
        p.act(crate::settings::DOWN);
        p.act(crate::settings::CONFIRM);
        assert!(!p.all, "All turned off from its row");
    }

    /// The run before, in two lines above the picks.
    #[test]
    fn the_last_run_is_two_lines() {
        let text = |rows: &[Row]| rows.iter().map(|r| r.spans.iter().map(|s| s.text.as_str()).collect::<String>()).collect::<Vec<_>>();
        let lines = vec![
            "summary run plan=all segments=48 as_planned=36".to_owned(),
            "summary phase=route segments=12 avg_ms=50.46 p99_ms=95.95 low1_fps=7.9".to_owned(),
            "summary phase=all segments=48 avg_ms=40.00 p99_ms=88.10 low1_fps=9.1".to_owned(),
            "files E:\\d\\bench-1-segments.csv E:\\d\\bench-1-frames.csv".to_owned(),
        ];
        assert_eq!(
            text(&last_run_rows(&lines, 2)),
            vec![
                "The last run (run 2 of this session): 48 segments; 40.0 ms avg (25.0 fps), p99 88.10 ms, 1% low 9.1 fps".to_owned(),
                "CSV: E:\\d\\bench-1-segments.csv".to_owned(),
            ]
        );
        assert_eq!(text(&last_run_rows(&[], 0)), vec!["The last run (run 1 of this session)".to_owned(), "CSV: not written".to_owned()]);
    }

    /// (C3BENCHPICK) All, or the spots and phases picked, as the trainer's plan text.
    #[test]
    fn the_pick_makes_the_plan() {
        use crate::settings::{CONFIRM, DOWN, UP};
        let mut p = Pick::new();
        assert_eq!(p.plan(), Ok("all".to_owned()));
        // Down to Downtown and Suburbs South, pick them.
        p.act(DOWN);
        p.act(DOWN);
        p.act(CONFIRM);
        assert!(!p.all, "a spot picked leaves All");
        for _ in 0..4 {
            p.act(DOWN);
        }
        p.act(CONFIRM);
        assert_eq!(p.plan(), Ok("downtown,suburbs-south/settle,look,route".to_owned()));
        // Phase look off, passes 2.
        p.cursor = Pick::FIRST_PHASE + 1;
        p.act(CONFIRM);
        p.cursor = Pick::PASSES_ROW;
        p.act(CONFIRM);
        assert_eq!(p.plan(), Ok("downtown,suburbs-south/settle,route*2".to_owned()));
        // Up from Run wraps to the world, which leaves the plan as it is.
        p.cursor = Pick::RUN;
        p.act(UP);
        assert_eq!((p.cursor, p.world()), (Pick::WORLD_ROW, "real"));
        p.act(CONFIRM);
        assert_eq!((p.plan(), p.world()), (Ok("downtown,suburbs-south/settle,route*2".to_owned()), "clean"));
        let rows = pick_rows(&p);
        assert_eq!(rows.len(), Pick::ROWS);
        for s in rows.iter().flat_map(|r| &r.spans) {
            assert!(s.column as usize + s.text.chars().count() <= COLUMNS as usize, "{:?}", s.text);
        }
        // All again: every part, with the passes.
        p.cursor = Pick::ALL;
        p.act(CONFIRM);
        assert_eq!(p.plan(), Ok("all*2".to_owned()));
        let mut none = Pick::new();
        none.all = false;
        assert!(none.plan().is_err(), "nothing picked");
        assert_eq!(pick_rows(&Pick::new()).len(), Pick::ROWS);
    }

    /// A window class of a console's name in this program; both tests below make windows of one.
    fn console_class(name: windows_sys::core::PCWSTR) {
        use windows_sys::Win32::Foundation::{ERROR_CLASS_ALREADY_EXISTS, GetLastError};
        use windows_sys::Win32::UI::WindowsAndMessaging as wm;
        // SAFETY: the class lives as long as the process.
        unsafe {
            let class = wm::WNDCLASSW { lpfnWndProc: Some(wm::DefWindowProcW), lpszClassName: name, ..std::mem::zeroed() };
            assert!(wm::RegisterClassW(&class) != 0 || GetLastError() == ERROR_CLASS_ALREADY_EXISTS);
        }
    }

    /// CGBJ C3OPEN: the game's window is one the title made, or larp's own in its place; the console
    /// larp was started in counts as this process's window too and is not (docs/topics/controls.md
    /// "The game's window").
    #[test]
    fn only_a_window_the_title_made_is_the_game_s() {
        use larp_loader::game_window::{FALLBACK_MARK, is_game_window};
        use windows_sys::Win32::UI::WindowsAndMessaging as wm;
        use windows_sys::w;
        let null = std::ptr::null_mut();
        // Never shown: the test below looks at this process's visible windows.
        let (ex, style) = (wm::WS_EX_TOOLWINDOW, wm::WS_POPUP);
        // SAFETY: windows of this thread, destroyed here.
        unsafe {
            for class in [w!("ConsoleWindowClass"), w!("PseudoConsoleWindow")] {
                console_class(class);
                let console = wm::CreateWindowExW(ex, class, w!("console"), style, 40, 40, 64, 64, null, null, null, std::ptr::null());
                assert!(!console.is_null());
                let mut process = 0;
                wm::GetWindowThreadProcessId(console, &mut process);
                assert_eq!(process, std::process::id(), "it counts as ours");
                assert!(!is_game_window(console));
                wm::DestroyWindow(console);
            }
            // As the game makes it, through larp's own call.
            let game = crate::modules::lifecycle::CreateWindowExW(
                ex, w!("STATIC"), w!("game"), style, 40, 40, 64, 64, null, null, null, std::ptr::null(),
            );
            assert!(!game.is_null());
            assert!(is_game_window(game));
            wm::DestroyWindow(game);
            assert!(!is_game_window(game), "gone");
            // larp's own, by the mark `larp-gpu` gives it.
            let own = wm::CreateWindowExW(ex, w!("STATIC"), w!("larp"), style, 40, 40, 64, 64, null, null, null, std::ptr::null());
            assert!(!own.is_null());
            assert!(!is_game_window(own));
            assert_ne!(wm::SetPropW(own, FALLBACK_MARK, own), 0);
            assert!(is_game_window(own));
            wm::RemovePropW(own, FALLBACK_MARK);
            wm::DestroyWindow(own);
            assert!(!is_game_window(null));
            assert!(!is_game_window(wm::GetShellWindow()), "another program's");
        }
    }

    /// CGBJ C3FRONT2: with the terminal's console window of the process above the game's (run
    /// c3playcheck), a try asks for the game's.
    #[test]
    fn the_front_is_asked_for_the_game_s_window_not_the_console_s() {
        use windows_sys::Win32::Foundation::{HWND, LPARAM};
        use windows_sys::Win32::UI::WindowsAndMessaging as wm;
        use windows_sys::w;
        unsafe extern "system" fn first(hwnd: HWND, found: LPARAM) -> i32 {
            let mut process = 0;
            // SAFETY: a window handle from the enumeration; `found` is the test's.
            unsafe {
                wm::GetWindowThreadProcessId(hwnd, &mut process);
                if process == std::process::id() && wm::IsWindowVisible(hwnd) != 0 {
                    *(found as *mut usize) = hwnd as usize;
                    return 0;
                }
            }
            1
        }
        let null = std::ptr::null_mut();
        let (ex, style) = (wm::WS_EX_TOOLWINDOW, wm::WS_POPUP | wm::WS_VISIBLE);
        let console = w!("PseudoConsoleWindow");
        console_class(console);
        // SAFETY: windows of this thread, destroyed here.
        unsafe {
            // The game's as the game makes it, through larp's own call.
            let game = crate::modules::lifecycle::CreateWindowExW(
                ex, w!("STATIC"), w!("game"), style, 40, 40, 64, 64, null, null, null, std::ptr::null(),
            );
            assert!(!game.is_null());
            assert!(front_try().is_some_and(|(asked, _)| asked == game));
            let above = wm::CreateWindowExW(ex, console, w!("console"), style, 40, 40, 64, 64, null, null, null, std::ptr::null());
            assert!(!above.is_null());
            wm::BringWindowToTop(above);
            let mut found = 0usize;
            wm::EnumWindows(Some(first), &raw mut found as LPARAM);
            let asked = front_try();
            let in_front = wm::GetForegroundWindow();
            wm::DestroyWindow(above);
            wm::DestroyWindow(game);
            assert_eq!(found, above as usize, "the console's window is the first of the process");
            let (asked, front) = asked.expect("a try");
            assert_eq!(asked, game, "the game's window is asked");
            assert_ne!(in_front, above);
            assert_eq!(front, in_front == game);
        }
    }

    #[test]
    fn the_auto_start_presses_briefly_and_gives_up() {
        assert_eq!(pulse(Duration::ZERO), Some(true));
        assert_eq!(pulse(Duration::from_millis(299)), Some(true));
        assert_eq!(pulse(Duration::from_millis(300)), Some(false));
        assert_eq!(pulse(Duration::from_millis(3999)), Some(false));
        assert_eq!(pulse(Duration::from_millis(4100)), Some(true));
        assert_eq!(pulse(Duration::from_secs(150)), None);
        let downs = (0..1500).filter(|k| pulse(Duration::from_millis(k * 100)) == Some(true)).count();
        // 3 polls of 100 ms down in each 4 s, over 150 s.
        assert_eq!(downs, 3 * 38);
    }

    #[test]
    fn a_benchmark_from_the_menu_presses_after_its_grace() {
        // Launched with the benchmark: pressed at once, as before.
        assert_eq!(press(Duration::ZERO, false), Some(true));
        // From the menu: nothing for 2 s (in play, the trainer says so first), then the pulses.
        assert_eq!(press(Duration::ZERO, true), Some(false));
        assert_eq!(press(Duration::from_millis(1999), true), Some(false));
        assert_eq!(press(Duration::from_millis(2000), true), Some(true));
        assert_eq!(press(Duration::from_millis(2300), true), Some(false));
        assert_eq!(press(Duration::from_millis(6100), true), Some(true));
        // And it gives up 150 s after its grace.
        assert_eq!(press(MENU_GRACE + PULSE_FOR, true), None);
    }
}
