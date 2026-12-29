//! (ours, C3BENCH) The benchmark's input side on core 3 (docs/topics/benchmark.md, docs/topics/core3-additions.md
//! "Benchmark"): what core 2 spreads over victory-hle (`kernel.rs` bench_line, `lifecycle.rs`
//! to_front) and victory-gpu (`menu.rs` autostart, the input block), in one module of ours so
//! larp's files change by a call each. The host's timing is `larp_gpu::benchrun`.
//!
//! - The flight's marks (`Addons/benchmark`): its lines come to [`benchmark_says`], go to `benchrun` and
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
//!   PC; C3FRONT, the user 2026-12-06: the game started out of focus); `VICTORY_WINDOW_FRONT=0`
//!   leaves it.
//! - What the add-on's page (`Addons/benchmark` `page.rs`, the F10 menu's Addons tab) needs: how it
//!   stands ([`stands`]), a run asked for or stopped ([`ask`], [`stop`]), the last one's figures
//!   ([`last_run`]); and the result shown when a run ends ([`tick`]).

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::time::{Duration, Instant};

use larp_gpu::overlay;
use larp_gpu::{benchend, benchhud, benchrun};

/// The benchmark is in the game (`Addons/benchmark` `addon.rs`): it is on and knows this build.
static AVAILABLE: AtomicBool = AtomicBool::new(false);

/// The benchmark's add-on: it was placed in the title.
pub fn set_available() {
    AVAILABLE.store(true, Relaxed);
}

pub(crate) fn available() -> bool {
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
/// C3FRONT2: the game's window ([`larp_gpu::title_window`]), never the first visible one of the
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

/// The benchmark's line as play begins (`Addons/benchmark/src/bench.rs` `Runs::step`).
const PLAY_BEGAN: &str = "bench: play has begun";

/// C3BENCHSETUP (the user, 2026-12-10: started at the first launch, the benchmark gets stuck in
/// the game's setup menus): whether the menu may start a benchmark. Until the game has been played
/// once, A from its start screen leads into its agreements and settings, with the input held.
pub(crate) fn setup_done() -> bool {
    if SET_UP.load(Relaxed) {
        return true;
    }
    let done = crate::modules::xgamesave::played(&crate::runtime::title().saves());
    if done {
        SET_UP.store(true, Relaxed);
    }
    done
}

/// Whether the page's "Run the benchmark" has to wait for the game's first-time setup.
pub(crate) fn waits_for_setup() -> bool {
    available() && !benchrun::active() && !setup_done()
}

/// What the menu says then.
pub(crate) const SETUP_FIRST: &str = "Not yet: first finish the game's own setup and start playing.";

/// A line of the benchmark's (`Addons/benchmark`): to the log, among the title's own, and its marks to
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
    let every = PULSE_EVERY;
    #[cfg(feature = "monitors")] // C3LIVE: more often in a run that is played from outside: its start is waited for.
    let every = {
        static LIVE: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
        if *LIVE.get_or_init(|| std::env::var_os("LARP_LIVE").is_some()) { Duration::from_millis(1_500) } else { every }
    };
    (since < PULSE_FOR).then(|| since.as_nanos() % every.as_nanos() < PULSE_DOWN.as_nanos())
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
    // C3BENCH (the user, 2026-12-06: "Run benchmark" from F10 at the main menu held the input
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
// What the add-on's page asks, and the result

/// C3MENU3: how the benchmark stands, for its page.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Stands {
    /// Not in this run.
    Absent,
    /// The game's own first-time setup comes first ([`setup_done`]).
    SetupFirst,
    /// Asked for, not flying yet: what it waits for.
    Waiting(String),
    /// Flying: where it is.
    Flying(String),
    /// The last run is being written.
    Writing,
    Ready,
}

pub fn stands() -> Stands {
    if !available() {
        Stands::Absent
    } else if benchrun::writing() {
        Stands::Writing
    } else if benchrun::active() {
        let (segment, done) = benchrun::progress();
        match (benchrun::started(), segment) {
            (false, _) => Stands::Waiting("Waits until no pipeline is being built and the world is drawn".into()),
            (true, Some(s)) => Stands::Flying(benchhud::status().unwrap_or_else(|| format!("Segment {s}; {done} segments done"))),
            (true, None) => Stands::Flying(format!("Between segments; {done} done")),
        }
    } else if waits_for_setup() {
        Stands::SetupFirst
    } else {
        Stands::Ready
    }
}

/// C3MENU3: asks for a run as the page has it set: the plan (`VICTORY_BENCH`), the world, the weather and the clock
/// (`VICTORY_BENCH_WORLD`, `_WEATHER`, `_CLOCK`). `Err`: why not, for the player. Each run gets files of its own.
pub fn ask(plan: &str, world: &str, weather: &str, clock: &str) -> Result<(), String> {
    match stands() {
        Stands::Ready => {}
        Stands::Absent => return Err("The benchmark is not in this run.".into()),
        Stands::Writing => return Err("The last run is still being written: a moment.".into()),
        Stands::Waiting(_) | Stands::Flying(_) => return Err("A benchmark is running.".into()),
        Stands::SetupFirst => {
            tracing::info!("bench: not started from the settings menu: the game's first-time setup comes first (no story save, not in play yet)");
            return Err(SETUP_FIRST.into());
        }
    }
    let out = run_file();
    // SAFETY: set from the input thread; read by `benchrun` at the run's end and by the flight as it takes the plan.
    unsafe {
        std::env::set_var("VICTORY_BENCH_OUT", &out);
        std::env::set_var("VICTORY_BENCH_WORLD", world);
        std::env::set_var("VICTORY_BENCH_WEATHER", weather);
        std::env::set_var("VICTORY_BENCH_CLOCK", clock);
    }
    benchrun::request(plan);
    tracing::info!(plan, world, weather, clock, out = %out.display(), "bench: started from the settings menu");
    Ok(())
}

/// Stops the run that is asked for or flying.
pub fn stop() {
    benchrun::request_abort();
    tracing::info!("bench: stopped from the settings menu");
}

/// Where the next run asked for in the menu is written. The menu's are stamped with the time; a prefix given at launch
/// (`VICTORY_BENCH_OUT`) gets `-run<n>` from the second run of the session on (the first keeps it as given).
pub(crate) fn run_file() -> std::path::PathBuf {
    static USERS_OUT: std::sync::OnceLock<Option<std::ffi::OsString>> = std::sync::OnceLock::new();
    match USERS_OUT.get_or_init(|| std::env::var_os("VICTORY_BENCH_OUT").filter(|v| !v.is_empty())) {
        Some(p) if benchrun::ended() => {
            let mut p = p.clone();
            p.push(format!("-run{}", benchrun::run_number() + 1));
            p.into()
        }
        Some(p) => p.into(),
        None => crate::runtime::title().settings_file().with_file_name("bench").join(format!("bench-{}", stamp())),
    }
}

/// C3MENU3: a run that has ended, in short.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LastRun {
    /// Its number in this session, from 1.
    pub number: u32,
    pub segments: Option<String>,
    pub avg_ms: Option<f64>,
    pub p99_ms: Option<String>,
    pub low1_fps: Option<String>,
    /// Its table of segments; `None`: not written.
    pub csv: Option<String>,
}

pub fn last_run() -> Option<LastRun> {
    Some(short(&benchrun::result()?, benchrun::run_number()))
}

/// A run's summary lines in short; what they do not say is left out.
pub(crate) fn short(lines: &[String], run: u32) -> LastRun {
    let find = |prefix: &str| lines.iter().find_map(|l| l.strip_prefix(prefix));
    let all = find("summary phase=all ").unwrap_or_default();
    let of = |line: &str, key: &str| field(line, key).map(str::to_owned);
    LastRun {
        number: run.max(1),
        segments: find("summary run ").and_then(|r| of(r, "segments")),
        avg_ms: field(all, "avg_ms").and_then(|v| v.parse().ok()).filter(|v: &f64| *v > 0.0),
        p99_ms: of(all, "p99_ms"),
        low1_fps: of(all, "low1_fps"),
        csv: find("files ").and_then(|f| f.split_whitespace().next()).map(str::to_owned),
    }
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

/// `k=v` of a summary line.
fn field<'a>(line: &'a str, key: &str) -> Option<&'a str> {
    line.split_whitespace().find_map(|w| w.strip_prefix(key).and_then(|r| r.strip_prefix('=')))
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

    /// The last run's figures are the summary's; what it does not say is not shown.
    #[test]
    fn the_last_run_says_what_its_summary_says() {
        let lines = [
            "summary run plan=all segments=48 as_planned=36",
            "summary phase=route segments=12 avg_ms=50.46 p99_ms=95.95 low1_fps=7.9",
            "summary phase=all segments=48 avg_ms=40.00 p99_ms=88.10 low1_fps=9.1",
            "files E:\\d\\bench-1-segments.csv E:\\d\\bench-1-frames.csv",
        ]
        .map(str::to_owned);
        let whole = LastRun {
            number: 2,
            segments: Some("48".into()),
            avg_ms: Some(40.0),
            p99_ms: Some("88.10".into()),
            low1_fps: Some("9.1".into()),
            csv: Some("E:\\d\\bench-1-segments.csv".into()),
        };
        assert_eq!(short(&lines, 2), whole);
        assert_eq!(short(&[], 0), LastRun { number: 1, ..LastRun::default() });
    }

    /// Without the benchmark in the run nothing is asked for.
    #[test]
    fn nothing_is_asked_for_where_it_is_not() {
        assert_eq!(stands(), Stands::Absent);
        assert!(ask("beach", "real", "clear", "13:00").is_err_and(|e| e.contains("not in this run")));
        assert!(!benchrun::active());
    }

    /// (C3BENCHPICK) The page's spots and phases are the flight's, in its order.
    #[test]
    fn the_picks_name_the_flights_spots_and_phases() {
        let spots = include_str!("../../../Addons/benchmark/src/spots.rs");
        let slugs: Vec<&str> = spots.match_indices("spot(\"").map(|(i, m)| &spots[i + m.len()..]).map(|r| &r[..r.find('"').unwrap()]).collect();
        assert_eq!(slugs, benchhud::SPOTS.iter().map(|(s, _)| *s).collect::<Vec<_>>());
        let bench = include_str!("../../../Addons/benchmark/src/bench.rs");
        assert!(bench.contains("pub const PHASES: [Phase; 6] = [Phase::Settle, Phase::Look, Phase::Route, Phase::Climb, Phase::Circle, Phase::Dash];"));
        assert!(bench.contains("pub const STREET_PHASES: [Phase; 3] = [Phase::Settle, Phase::Look, Phase::Route];"));
    }

    /// The benchmark says that play began in the words the host looks for, and its line opens the
    /// menu's benchmark.
    #[test]
    fn play_beginning_ends_the_wait_for_the_setup() {
        assert!(include_str!("../../../Addons/benchmark/src/bench.rs").contains(&format!("say!(\"{PLAY_BEGAN}\")")));
        benchmark_says("bench: in");
        assert!(!SET_UP.load(Relaxed));
        benchmark_says("bench: play has begun");
        assert!(SET_UP.load(Relaxed) && setup_done());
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

    /// C3OPEN: the game's window is one the title made, or larp's own in its place; the console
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

    /// C3FRONT2: with the terminal's console window of the process above the game's (run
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
