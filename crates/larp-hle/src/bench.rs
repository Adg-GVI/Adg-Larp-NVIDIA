//! (ours, C3BENCH) The benchmark's input side on core 3 (docs/topics/benchmark.md, docs/topics/core3.md
//! "Benchmark"): what core 2 spreads over victory-hle (`kernel.rs` bench_line, `lifecycle.rs`
//! to_front) and victory-gpu (`menu.rs` autostart, the input block), in one module of ours so
//! larp's files change by a call each. The host's timing is `larp_gpu::benchrun`.
//!
//! - The trainer's marks: every title debug line goes to `benchrun` ([`title_line`]); its end with
//!   `VICTORY_BENCH_EXIT=1` ends the title as when its window closes.
//! - The input ([`input`], from `gameinput`'s poll): while a benchmark is asked for or runs, the
//!   title gets a pad at rest and no keys (the user's input does not steer the flight), and the
//!   mouse is not held ([`holds_input`]: `mnk` lets the cursor go, no clip, no raw look); Esc in
//!   our window stops the benchmark. With `VICTORY_AUTOSTART=1` or `VICTORY_BENCH` at launch, A
//!   is pressed for 0.3 s every 4 s once larp's pipeline load lets the title have input, until
//!   the trainer says it is in play (150 s at most).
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

use larp_gpu::benchrun;
use larp_gpu::overlay::{self, Band, Panel, Row, Span, Tone};

/// The trainer is linked into this run (`apps/larp` `zrox.rs`).
static TRAINER: AtomicBool = AtomicBool::new(false);

/// `apps/larp`: the trainer was linked into the title.
pub fn set_trainer_linked() {
    TRAINER.store(true, Relaxed);
}

fn trainer_linked() -> bool {
    TRAINER.load(Relaxed)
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

/// Our first visible top-level window brought to the front: a process started from behind may not
/// take the foreground itself, so this thread's input is joined to the foreground thread's for the
/// call. Tried once a second for up to two minutes (the window shows after the pipeline load
/// starts), until it is in front; once per run (core 2's `lifecycle.rs` to_front).
fn to_front() {
    std::thread::Builder::new()
        .name("window front".into())
        .spawn(|| {
            use windows_sys::Win32::System::Threading::{AttachThreadInput, GetCurrentThreadId};
            use windows_sys::Win32::UI::WindowsAndMessaging as wm;
            for tries in 1..=120 {
                std::thread::sleep(Duration::from_secs(1));
                let Some(hwnd) = our_window() else { continue };
                // SAFETY: a window of this process (a stale handle just fails); the threads'
                // input is joined only for the call.
                let front = unsafe {
                    let fg = wm::GetForegroundWindow();
                    if fg == hwnd {
                        true
                    } else {
                        let fg_thread = if fg.is_null() { 0 } else { wm::GetWindowThreadProcessId(fg, std::ptr::null_mut()) };
                        let me = GetCurrentThreadId();
                        let joined = fg_thread != 0 && fg_thread != me && AttachThreadInput(me, fg_thread, 1) != 0;
                        wm::BringWindowToTop(hwnd);
                        wm::SetForegroundWindow(hwnd);
                        if joined {
                            AttachThreadInput(me, fg_thread, 0);
                        }
                        wm::GetForegroundWindow() == hwnd
                    }
                };
                if front {
                    tracing::info!(tries, "window: in front (VICTORY_WINDOW_FRONT=0 leaves it)");
                    return;
                }
            }
            tracing::warn!("window: not in front after 120 tries");
        })
        .map_err(|e| tracing::warn!("window: the front thread did not start: {e}"))
        .ok();
}

/// A visible top-level window of this process.
fn our_window() -> Option<windows_sys::Win32::Foundation::HWND> {
    use windows_sys::Win32::Foundation::{HWND, LPARAM};
    use windows_sys::Win32::UI::WindowsAndMessaging as wm;
    unsafe extern "system" fn visit(hwnd: HWND, found: LPARAM) -> i32 {
        let mut process = 0;
        // SAFETY: a window handle from the enumeration; `found` is ours.
        unsafe {
            wm::GetWindowThreadProcessId(hwnd, &mut process);
            if process == std::process::id() && wm::IsWindowVisible(hwnd) != 0 {
                *(found as *mut usize) = hwnd as usize;
                return 0;
            }
        }
        1
    }
    let mut found = 0usize;
    // SAFETY: the callback only writes `found`, which outlives the call.
    unsafe { wm::EnumWindows(Some(visit), &raw mut found as LPARAM) };
    (found != 0).then_some(found as HWND)
}

/// A line the title wrote (OutputDebugString): the trainer's marks are read from it.
pub(crate) fn title_line(line: &str) {
    static QUIT: std::sync::Once = std::sync::Once::new();
    QUIT.call_once(|| benchrun::set_quit(|why| crate::modules::lifecycle::end_title(why, Box::new(|| {}))));
    benchrun::note_title_line(line);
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
/// trainer says so before it (it reads `VICTORY_BENCH` every tick), so nothing is pressed in the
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
    if pipelines_hold {
        *FIRST.lock().unwrap_or_else(|e| e.into_inner()) = None;
    }
    // CGBJ C3BENCH (the user, 2026-12-06: "Run benchmark" from F10 at the main menu held the input
    // and never entered the game): a benchmark asked for from the settings menu starts the game too.
    let from_menu = !autostart_wanted() && benchrun::active();
    if (autostart_wanted() || from_menu) && !benchrun::in_play() && !pipelines_hold {
        static SAID: AtomicBool = AtomicBool::new(false);
        let now = Instant::now();
        let first = *FIRST.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert(now);
        match press(now.duration_since(first), from_menu) {
            Some(down) => {
                if !SAID.swap(true, Relaxed) {
                    tracing::info!("bench: auto-start: A pressed for 0.3 s every 4 s until the trainer is in play (150 s at most)");
                }
                press_a = down;
            }
            None => {
                static GAVE_UP: AtomicBool = AtomicBool::new(false);
                if !GAVE_UP.swap(true, Relaxed) {
                    tracing::warn!("bench: auto-start: the trainer did not say it is in play in 150 s of presses; stopped pressing");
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

/// (C3BENCHPICK) The trainer's spots in its order (`zrox/mods/trainer/src/spots.rs`, `SPOTS`; the
/// test `the_picks_name_the_trainers_spots_and_phases` holds the two together): slug and name.
const SPOTS: [(&str, &str); 10] = [
    ("downtown", "Downtown (south)"),
    ("industrial", "Industrial"),
    ("airport", "Airport runway"),
    ("suburbs-north", "Suburbs North"),
    ("suburbs-south", "Suburbs South"),
    ("key-lento", "Key Lento"),
    ("hamlet", "Hamlet"),
    ("marsh", "Marsh (highway)"),
    ("stone-hills", "Stone Hills (highway)"),
    ("beach", "North Beach"),
];
/// The trainer's phases in flight order (`bench.rs`, `PHASES`), and which the real world flies when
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
}

impl Pick {
    const fn new() -> Pick {
        Pick { cursor: 0, all: true, spots: [false; SPOTS.len()], phases: STREET, passes: 0 }
    }

    /// The page's rows that can be picked: Run, All, each spot, each phase, Passes.
    const ROWS: usize = 3 + SPOTS.len() + PHASES.len();
    const RUN: usize = 0;
    const ALL: usize = 1;
    const FIRST_SPOT: usize = 2;
    const FIRST_PHASE: usize = Self::FIRST_SPOT + SPOTS.len();
    const PASSES_ROW: usize = Self::FIRST_PHASE + PHASES.len();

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
    rows
}

/// Whether the page's picks take Up, Down and A: linked, and no run flying or being written. A run
/// that has ended with its result leaves them free (the user, 2026-12-06: "after running a benchmark
/// I can not set any other options": they asked for no result and no ended run, so after the first
/// run only Run took a press).
fn picking(linked: bool, writing: bool, active: bool) -> bool {
    linked && !writing && !active
}

/// (C3BENCHPICK) What is pressed on the Benchmark page: a note for the menu, and whether it closes.
pub(crate) fn menu_act(act: u32) -> (Option<String>, bool) {
    if !picking(trainer_linked(), benchrun::writing(), benchrun::active()) || (act & crate::settings::CONFIRM != 0 && pick().cursor == Pick::RUN) {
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
    if let Some(lines) = benchrun::result().filter(|_| !crate::settings::menu_open()) {
        let mut rows = vec![Row { band: Band::Title, spans: vec![span(1, "Benchmark: done", Tone::Heading)] }];
        rows.extend(result_rows(&lines));
        rows.push(Row { band: Band::Plain, spans: vec![span(1, "F10: the settings menu's Benchmark page runs another.", Tone::Dim)] });
        overlay::show(Panel { columns: COLUMNS, rows });
        *shown = (Some(run), Some(Instant::now()));
    }
}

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

/// The result's rows: per phase and all, the frames' percentiles; where the files went.
pub(crate) fn result_rows(lines: &[String]) -> Vec<Row> {
    let mut rows = vec![Row {
        band: Band::Plain,
        spans: vec![
            span(1, "phase", Tone::Dim),
            span(10, "frames", Tone::Dim),
            span(18, "avg ms", Tone::Dim),
            span(26, "fps", Tone::Dim),
            span(33, "p50", Tone::Dim),
            span(40, "p90", Tone::Dim),
            span(47, "p99", Tone::Dim),
            span(54, "1% low fps", Tone::Dim),
            span(66, "hitches", Tone::Dim),
        ],
    }];
    for l in lines {
        if let Some(phase) = l.strip_prefix("summary phase=").and_then(|r| r.split_whitespace().next()) {
            let f = |k: &str| field(l, k).unwrap_or("-").to_owned();
            let fps = field(l, "avg_ms").and_then(|v| v.parse::<f64>().ok()).filter(|v| *v > 0.0).map_or("-".to_owned(), |v| format!("{:.1}", 1000.0 / v));
            let tone = if phase == "all" { Tone::Heading } else { Tone::Text };
            rows.push(Row {
                band: Band::Plain,
                spans: vec![
                    span(1, phase, tone),
                    span(10, f("frames"), Tone::Value),
                    span(18, f("avg_ms"), Tone::Value),
                    span(26, fps, Tone::Value),
                    span(33, f("p50_ms"), Tone::Value),
                    span(40, f("p90_ms"), Tone::Value),
                    span(47, f("p99_ms"), Tone::Value),
                    span(54, f("low1_fps"), Tone::Value),
                    span(66, f("hitch50"), Tone::Value),
                ],
            });
        } else if let Some(run) = l.strip_prefix("summary run ") {
            let f = |k: &str| field(run, k).unwrap_or("-").to_owned();
            rows.insert(
                0,
                plain(format!("{} segments: {} as planned, {} differ, {} cut; checks failed {}", f("segments"), f("as_planned"), f("differs"), f("cut"), f("checks_failed")), Tone::Text),
            );
        } else if let Some(files) = l.strip_prefix("files ") {
            for (i, path) in files.split_whitespace().enumerate() {
                rows.push(plain(format!("{} {path}", if i == 0 { "CSV:" } else { "    " }), Tone::Later));
            }
        }
    }
    if !lines.iter().any(|l| l.starts_with("files ")) {
        rows.push(plain("CSV: not written (no VICTORY_BENCH_OUT)", Tone::Fixed));
    }
    rows.push(plain("Shots: Run-Bench.ps1 -Shots takes them from outside; none from the menu.", Tone::Dim));
    rows
}

/// The rows of the settings menu's Benchmark page under its title.
pub(crate) fn menu_rows() -> Vec<Row> {
    let mut rows = Vec::new();
    if !trainer_linked() {
        rows.push(plain("The benchmark's flight is the Z-ROX trainer's, not linked into this run.", Tone::Fixed));
        rows.push(plain("Turn the mod menu on (page Mods) and start Adg-Larp-NVIDIA again, or VICTORY_ZROX=1.", Tone::Fixed));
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
                (true, Some(s)) => format!("Running: segment {s}; {done} segments done."),
                (true, None) => format!("Running: between segments; {done} done."),
            },
            Tone::Now,
        ));
        rows.push(plain("Your mouse and keys are free meanwhile; the game ignores them.", Tone::Text));
        rows.push(plain("A/Enter: stop the benchmark.", Tone::Dim));
        return rows;
    }
    let world = std::env::var("VICTORY_BENCH_WORLD").unwrap_or_default();
    let clean = world.trim().eq_ignore_ascii_case("clean");
    // The run before, in short (the user, 2026-12-06: any number of runs in a row): its segments, the
    // whole run's line and its files.
    if let Some(lines) = benchrun::result() {
        rows.extend(last_run_rows(&lines, benchrun::run_number()));
        rows.push(rule_row());
    }
    rows.extend(pick_rows(&pick()));
    rows.push(plain(
        if clean {
            "Clean world (VICTORY_BENCH_WORLD=clean): no traffic, the spots cleared, all phases."
        } else {
            "Real world: traffic and people as in play; street level (settle, look, route)."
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
    if !trainer_linked() {
        return (Some("Not linked: the mod menu on (page Mods), then start Adg-Larp-NVIDIA again.".to_owned()), false);
    }
    if benchrun::writing() {
        return (Some("The last run is still being written: a moment.".to_owned()), false);
    }
    if benchrun::active() {
        benchrun::request_abort();
        tracing::info!("bench: stopped from the settings menu");
        return (Some("Stopping: the trainer ends the flight.".to_owned()), false);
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
    let plan = match pick().plan() {
        Ok(plan) => plan,
        Err(why) => return (Some(why.to_owned()), false),
    };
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

    /// (C3BENCHPICK) The page's spots and phases are the trainer's, in its order.
    #[test]
    fn the_picks_name_the_trainers_spots_and_phases() {
        let spots = include_str!("../../../zrox/mods/trainer/src/spots.rs");
        let slugs: Vec<&str> = spots.match_indices("spot(\"").map(|(i, m)| &spots[i + m.len()..]).map(|r| &r[..r.find('"').unwrap()]).collect();
        assert_eq!(slugs, SPOTS.iter().map(|(s, _)| *s).collect::<Vec<_>>());
        let bench = include_str!("../../../zrox/mods/trainer/src/bench.rs");
        assert!(bench.contains("pub const PHASES: [Phase; 6] = [Phase::Settle, Phase::Look, Phase::Route, Phase::Climb, Phase::Circle, Phase::Dash];"));
        assert!(bench.contains("pub const STREET_PHASES: [Phase; 3] = [Phase::Settle, Phase::Look, Phase::Route];"));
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
        // Up from Run wraps to Passes.
        p.cursor = Pick::RUN;
        p.act(UP);
        assert_eq!(p.cursor, Pick::PASSES_ROW);
        // All again: every part, with the passes.
        p.cursor = Pick::ALL;
        p.act(CONFIRM);
        assert_eq!(p.plan(), Ok("all*2".to_owned()));
        let mut none = Pick::new();
        none.all = false;
        assert!(none.plan().is_err(), "nothing picked");
        assert_eq!(pick_rows(&Pick::new()).len(), Pick::ROWS);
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

    #[test]
    fn the_result_shows_each_phase_and_the_files() {
        let lines: Vec<String> = [
            "summary run plan=all segments=31 as_planned=28 differs=1 cut=0 unknown=0 loading=0 travel=10 checks_failed=0 ended=done 31 segments",
            "summary phase=route segments=10 used=9 secs=210.0 frames=5040 avg_ms=41.67 p50_ms=40.10 p90_ms=48.00 p99_ms=90.00 max_ms=150.00 low1_fps=9.1 low01_fps=6.0 hitch50=40 hitch100=2",
            "summary phase=all segments=21 used=20 secs=400.0 frames=9600 avg_ms=40.00 p50_ms=39.00 p90_ms=46.00 p99_ms=80.00 max_ms=150.00 low1_fps=10.0 low01_fps=6.0 hitch50=60 hitch100=2",
            "files E:\\x\\bench-1-segments.csv E:\\x\\bench-1-frames.csv",
        ]
        .map(String::from)
        .to_vec();
        let rows = result_rows(&lines);
        let text: Vec<String> = rows.iter().map(|r| r.spans.iter().map(|s| s.text.as_str()).collect::<Vec<_>>().join("|")).collect();
        assert!(text[0].starts_with("31 segments: 28 as planned, 1 differ"), "{}", text[0]);
        assert!(text.iter().any(|t| t == "route|5040|41.67|24.0|40.10|48.00|90.00|9.1|40"), "{text:?}");
        assert!(text.iter().any(|t| t.starts_with("all|9600|40.00|25.0|")), "{text:?}");
        assert!(text.iter().any(|t| t == "CSV: E:\\x\\bench-1-segments.csv"), "{text:?}");
        assert!(text.iter().any(|t| t.trim_start() == "E:\\x\\bench-1-frames.csv"), "{text:?}");
        // No files line: said so.
        let rows = result_rows(&lines[..3]);
        assert!(rows.iter().any(|r| r.spans[0].text.starts_with("CSV: not written")));
    }
}
