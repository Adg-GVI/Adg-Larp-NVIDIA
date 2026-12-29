//! The dispatcher behind the hook. Z-ROX hooks the game's cheat-input handler to run trainer
//! actions: on the first call it sets up, then on every call it reads the keyboard, detects hotkey
//! presses and runs the actions they are bound to, before the handler itself runs.
//!
//! **Threads.** The game runs the cheat-input handler as a job on any of its worker threads (about
//! eight; measured in the game), about 30 times a second in all. Engine calls are made on one of
//! them at a time, the *home* thread: presses seen on other threads are queued and run on its next
//! call. When the home thread hasn't called for [`HOME_STALE_MS`], the next thread to call becomes
//! home, so presses don't wait while the game schedules the job elsewhere. A queued press is dropped
//! only if no thread calls for [`QUEUED_PRESS_MAX_AGE_MS`] (e.g. while the game loads).

use alloc::boxed::Box;
use alloc::string::String;
use alloc::vec::Vec;
use core::cell::{RefCell, UnsafeCell};
use core::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};

use zrox_rt::config::{Config, Settings};
use zrox_rt::keys::{self, Chord, Hotkeys, Key, KeyPresses, KeyState};
use zrox_rt::ui;
use zrox_rt::layout::Link;
use zrox_rt::{link, log, sys};

/// Whether the mod's drawn menu was open at the last menu step (`Game::menu_is_open`).
static MENU_OPEN: AtomicBool = AtomicBool::new(false);

pub(crate) fn menu_open_now() -> bool {
    MENU_OPEN.load(Ordering::Relaxed)
}

use crate::events::{Args, ExportError, ExportInfo, Export, GameEvent, ModEvent};
use crate::game::State;
use zrox_rt::bus;
use crate::menu::{Event, Input, Menu, MenuHandler, Row, RowKind, View};
use crate::{Error, Game, Mod};

#[path = "host_pad.rs"]
mod host_pad;
#[path = "mouse_menu.rs"]
mod mouse_menu;

/// The menu movie (see `menu/Menu.hx`).
static MENU_MOVIE: &[u8] = include_bytes!("../menu/menu.gfx");

const CONFIG_FILE: &str = "zrox.toml";
const LOG_FILE: &str = "zrox.log";
const MAX_CONFIG_FILE: usize = 64 * 1024;
/// A press queued on another thread is dropped if the home thread doesn't come by within this.
pub const QUEUED_PRESS_MAX_AGE_MS: u64 = 2000;
/// How many home-thread moves get a log line.
const HOME_MOVES_LOGGED: u32 = 5;
/// If the home thread hasn't called for this long, the next thread to call becomes home.
pub const HOME_STALE_MS: u64 = 500;
/// Interactive input should wait at most one 30 Hz hook interval for a worker.
const INPUT_HOME_STALE_MS: u64 = 33;
/// How many distinct foreign thread ids get a log line.
const FOREIGN_THREADS_LOGGED: usize = 8;

/// Which calls may touch the engine: only those on the home thread.
pub(crate) struct ThreadGate {
    home: u32,
    /// When the home thread last called.
    home_seen: u64,
    /// How many times the home thread moved (for the log).
    pub(crate) moves: u32,
    /// `(action, pressed at ms)` seen on other threads.
    queued: Vec<(usize, u64)>,
    foreign_seen: Vec<u32>,
}

/// What a call should do.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Admit {
    /// On the home thread: run these actions (queued ones first) and service pending work.
    Run(Vec<usize>),
    /// On another thread: don't touch the engine. `new_thread` is set the first time a thread id is
    /// seen (up to a limit), for the log.
    Defer { new_thread: bool },
}

impl ThreadGate {
    pub(crate) fn new(home: u32) -> Self {
        Self {
            home,
            home_seen: 0,
            moves: 0,
            queued: Vec::new(),
            foreign_seen: Vec::new(),
        }
    }

    pub(crate) fn admit(&mut self, thread: u32, now: u64, fired: Vec<usize>) -> (Admit, usize) {
        self.admit_with_timeout(thread, now, fired, HOME_STALE_MS)
    }

    fn admit_with_timeout(&mut self, thread: u32, now: u64, fired: Vec<usize>, timeout: u64) -> (Admit, usize) {
        let mut dropped = 0;
        if thread != self.home && now.saturating_sub(self.home_seen) > timeout {
            // The game stopped running the handler on the home thread (it schedules the job on any
            // worker): this thread takes over, so presses don't wait.
            self.home = thread;
            self.moves += 1;
        }
        if thread == self.home {
            self.home_seen = now;
        }
        if thread != self.home {
            for i in fired {
                if !self.queued.iter().any(|&(q, _)| q == i) {
                    self.queued.push((i, now));
                }
            }
            let new_thread = !self.foreign_seen.contains(&thread) && self.foreign_seen.len() < FOREIGN_THREADS_LOGGED;
            if new_thread {
                self.foreign_seen.push(thread);
            }
            return (Admit::Defer { new_thread }, dropped);
        }
        let mut run = Vec::new();
        for (i, at) in self.queued.drain(..) {
            if now.saturating_sub(at) > QUEUED_PRESS_MAX_AGE_MS {
                dropped += 1;
            } else if !run.contains(&i) {
                run.push(i);
            }
        }
        for i in fired {
            if !run.contains(&i) {
                run.push(i);
            }
        }
        (Admit::Run(run), dropped)
    }
}

struct Runtime {
    m: Mod,
    handlers: crate::events::Handlers,
    watcher: crate::events::Watcher,
    hotkeys: Hotkeys,
    settings: Settings,
    gate: ThreadGate,
    state: RefCell<State>,
    /// Actions waiting for a model: `(action index, first attempt ms)`.
    retries: Vec<(usize, u64)>,
    /// The mod's start hooks, until the player is first in the game.
    on_start: Vec<crate::registry::StartFn>,
    /// The mod's unload hooks (hot reload, see [`unload`]).
    on_unload: Vec<crate::registry::StartFn>,
    menu: Option<MenuRuntime>,
    images: ImageRuntime,
    /// The controller's buttons at the last step, for press edges.
    pad_prev: u16,
}

enum Phase {
    Uninit,
    Running(Box<Runtime>),
    Off,
}

/// Only touched inside the hook, by one thread at a time: `BUSY` keeps out concurrent and
/// re-entrant calls (its acquire/release orders the accesses).
struct MainThread(UnsafeCell<Phase>);
unsafe impl Sync for MainThread {}

static PHASE: MainThread = MainThread(UnsafeCell::new(Phase::Uninit));
static BUSY: AtomicBool = AtomicBool::new(false);

/// What the injector reads in the game's memory to tell whether this copy still runs
/// (`zrox_layout::alive`).
#[used]
static ALIVE: zrox_rt::layout::alive::Marker = zrox_rt::layout::alive::Marker::new();

/// The mod's exports. Reached only with `BUSY` held: from the mod's own calls (inside `dispatch`)
/// or from another mod's call ([`bus_call`] takes `BUSY`). An export runs with its closure taken
/// out, so a call back into it is refused instead of re-entering it.
struct ExportTable(UnsafeCell<Vec<Export>>);
unsafe impl Sync for ExportTable {}
static EXPORTS: ExportTable = ExportTable(UnsafeCell::new(Vec::new()));

/// Runs this mod's export `name` (the caller holds `BUSY`).
pub(crate) fn run_export(g: &Game<'_>, name: &str, args: &Args) -> Result<Args, ExportError> {
    // SAFETY: BUSY is held (see `EXPORTS`); no reference into the table is kept across the call.
    let run = unsafe {
        let t = &mut *EXPORTS.0.get();
        let e = t.iter_mut().find(|e| e.name == name).ok_or(ExportError::Missing)?;
        e.run.take().ok_or(ExportError::Running)?
    };
    let mut run = run;
    let from = g.state.borrow().profiler.actions.then(crate::profile::now_us);
    let r = run(g, args);
    if let Some(t) = from {
        let us = crate::profile::now_us().saturating_sub(t);
        g.state.borrow_mut().profiler.add(&alloc::format!("command:{name}"), us);
    }
    // SAFETY: as above.
    unsafe {
        if let Some(e) = (*EXPORTS.0.get()).iter_mut().find(|e| e.name == name) {
            e.run = Some(run);
        }
    }
    r.map_err(|e| ExportError::Failed(alloc::format!("{e}")))
}

/// This mod's exports, listed as the bus lists them (for a mod without a bus).
pub(crate) fn local_exports(module: &str) -> Vec<ExportInfo> {
    // SAFETY: BUSY is held by the caller (inside an action).
    unsafe { &*EXPORTS.0.get() }
        .iter()
        .map(|e| ExportInfo {
            module: module.into(),
            kind: e.kind,
            name: e.name.clone(),
            help: e.help.clone(),
            running: true,
        })
        .collect()
}

/// This mod's entry on the bus: another mod calls one of our exports (see `zrox_rt::bus::CallFn`).
unsafe extern "C" fn bus_call(_kind: u32, name: *const u8, name_len: usize, args: *const u8, args_len: usize, out: *mut u8, out_cap: usize, out_len: *mut usize) -> i32 {
    *out_len = 0;
    if BUSY.swap(true, Ordering::Acquire) {
        return bus::CALL_BUSY; // running on another thread now, or this is a call back into us
    }
    let code = (|| {
        let Phase::Running(rt) = &*PHASE.0.get() else { return (bus::CALL_NOT_RUNNING, Vec::new()) };
        let Ok(name) = core::str::from_utf8(core::slice::from_raw_parts(name, name_len)) else { return (bus::CALL_NO_EXPORT, Vec::new()) };
        let Some(args) = Args::decode(core::slice::from_raw_parts(args, args_len)) else { return (bus::CALL_BAD_ARGS, Vec::new()) };
        if rt.state.try_borrow_mut().is_err() {
            return (bus::CALL_BUSY, Vec::new());
        }
        let game = Game::new(&rt.state, sys::now_ms());
        match run_export(&game, name, &args) {
            Ok(r) => (bus::CALL_OK, r.encode()),
            Err(ExportError::Missing) => (bus::CALL_NO_EXPORT, Vec::new()),
            Err(ExportError::Running) => (bus::CALL_BUSY, Vec::new()),
            Err(ExportError::Failed(m)) => (bus::CALL_FAILED, m.into_bytes()),
        }
    })();
    BUSY.store(false, Ordering::Release);
    let (code, bytes) = code;
    if bytes.len() > out_cap {
        if code == bus::CALL_FAILED {
            let n = out_cap.min(bytes.len());
            core::ptr::copy_nonoverlapping(bytes.as_ptr(), out, n);
            *out_len = n;
            return code;
        }
        return bus::CALL_TOO_LARGE;
    }
    core::ptr::copy_nonoverlapping(bytes.as_ptr(), out, bytes.len());
    *out_len = bytes.len();
    code
}

/// Actions asked for by name from outside the mod ([`queue_action`]), run on the home thread.
static NAMED: sys::Mutex<Vec<String>> = sys::Mutex::new(Vec::new());
/// A message for the player while the menu is open, and when it goes away: shown under the menu
/// (in its description box), where the game's own hint box would lie across the menu's rows.
static TOAST: sys::Mutex<Option<(String, u64)>> = sys::Mutex::new(None);

/// Shows `text` under the menu for a time that follows its length. `false` when no menu of this mod
/// is on screen (the caller then uses the game's hint box).
pub(crate) fn toast(text: &str) -> bool {
    if !crate::menu::on_screen() {
        return false;
    }
    let ms = (2500 + 50 * text.chars().count() as u64).min(8000);
    *TOAST.lock() = Some((text.into(), sys::now_ms() + ms));
    true
}

/// The message to show under the menu now, if one is up.
fn toast_now(now: u64) -> Option<String> {
    let mut t = TOAST.lock();
    match &*t {
        Some((text, until)) if now < *until => Some(text.clone()),
        Some(_) => {
            *t = None;
            None
        }
        None => None,
    }
}

/// The description box's text with a message above it.
fn with_toast(toast: &str, description: &str) -> String {
    if description.is_empty() {
        alloc::format!("\u{203a} {toast}")
    } else {
        alloc::format!("\u{203a} {toast}\n\n{description}")
    }
}
/// Set when [`NAMED`] may hold something, so the hook doesn't take the lock on every call.
static NAMED_ANY: AtomicBool = AtomicBool::new(false);

/// Queues one of the mod's actions by name; it runs on the next hook call on the home thread, as
/// if its hotkey had been pressed (its errors go to the mod's log). The exported
/// `zrox_queue_action` calls this. Returns 0 when queued, -1 for a name the mod didn't register,
/// -2 when the mod isn't running (not linked, or `zrox.enabled = false`), -3 before the mod's
/// first hook call (nothing set up yet: try again later), -4 for a name that isn't UTF-8.
pub fn queue_action(name: &[u8]) -> i32 {
    let Ok(name) = core::str::from_utf8(name) else { return -4 };
    if !link::is_linked() {
        return -3; // also: no imports yet, so not even the lock below can be taken
    }
    if !BUSY.swap(true, Ordering::Acquire) {
        // SAFETY: BUSY is held.
        let known = match unsafe { &*PHASE.0.get() } {
            Phase::Uninit => Err(-3),
            Phase::Off => Err(-2),
            Phase::Running(rt) => Ok(rt.m.actions.iter().any(|a| a.name == name)),
        };
        BUSY.store(false, Ordering::Release);
        match known {
            Err(code) => return code,
            Ok(false) => return -1,
            Ok(true) => {}
        }
    }
    // Called from inside the hook (BUSY was taken): queue it, the name is checked when it runs.
    NAMED.lock().push(name.into());
    NAMED_ANY.store(true, Ordering::Release);
    0
}

/// Set by [`request_unload`]: [`dispatch`] stops the mod once the current hook call is done.
static UNLOAD_REQUESTED: AtomicBool = AtomicBool::new(false);

/// Until when (ms) a mod asked for frequent steps ([`want_frequent_steps`]).
static FREQUENT_UNTIL: AtomicU64 = AtomicU64::new(0);
/// Hook calls that reached the mod's step, and those that ran its timers (for the log).
static STEP_CALLS: AtomicU64 = AtomicU64::new(0);
static STEP_RUNS: AtomicU64 = AtomicU64::new(0);

/// For the next `ms`, the mod's steps also run on the game thread that calls the hook when the home
/// thread has been quiet for one 30 Hz interval (as while the menu is open), instead of waiting for
/// the home thread (which may come by only about once a second when the game spreads the hook's job
/// over many threads).
pub(crate) fn want_frequent_steps(now: u64, ms: u64) {
    FREQUENT_UNTIL.fetch_max(now.saturating_add(ms.min(10_000)), Ordering::Relaxed);
}

/// The controller's left stick and triggers now (see `host_pad::axes`).
pub(crate) fn pad_axes() -> Option<[f32; 4]> {
    host_pad::axes()
}

/// `(hook calls that reached the step, steps that ran the mod's timers)` so far.
pub(crate) fn step_counts() -> (u64, u64) {
    (STEP_CALLS.load(Ordering::Relaxed), STEP_RUNS.load(Ordering::Relaxed))
}

/// Whether a step is interactive (the home thread may move after [`INPUT_HOME_STALE_MS`]).
pub(crate) fn moves_promptly(input: bool, menu_open: bool, frequent_until: u64, now: u64) -> bool {
    input || menu_open || now < frequent_until
}

/// Stops the mod ([`unload`]) right after the hook call in progress: for a mod that unloads itself
/// from its own menu or an action (it runs inside the hook, so it can't wait for itself).
pub(crate) fn request_unload() {
    UNLOAD_REQUESTED.store(true, Ordering::Release);
}

/// How long [`unload`] waits for a hook call in progress on another thread.
const UNLOAD_WAIT_MS: u32 = 250;

/// Stops the mod for good, because a hot-reload host replaces it with a rebuilt copy (or its DLL
/// was removed): runs its unload hooks ([`Mod::on_unload`]), closes its menu, hides its images,
/// withdraws its exports, and from then on every hook call passes straight through. The exported
/// `zrox_unload` calls this. Returns 0 when the mod was running and is stopped now, 1 when it
/// wasn't running (never started, or `zrox.enabled = false`), -1 when a hook call on another thread
/// didn't finish in time (the host stops calling the mod anyway, so it never runs again).
pub fn unload() -> i32 {
    if !link::is_linked() {
        return 1;
    }
    let mut waited = 0;
    while BUSY.swap(true, Ordering::Acquire) {
        if waited >= UNLOAD_WAIT_MS {
            return -1;
        }
        sys::sleep_ms(1);
        waited += 1;
    }
    // SAFETY: BUSY is held.
    let phase = unsafe { &mut *PHASE.0.get() };
    let code = match core::mem::replace(phase, Phase::Off) {
        Phase::Running(mut rt) => {
            rt.unload(sys::now_ms());
            // Not dropped: the game may still hold what the runtime made (a movie's bytes, a scene),
            // and the image stays mapped anyway.
            core::mem::forget(rt);
            0
        }
        Phase::Uninit | Phase::Off => 1,
    };
    ALIVE.set(zrox_rt::layout::alive::OFF);
    BUSY.store(false, Ordering::Release);
    code
}

/// What a hot-reload host ([`crate::hot`]) runs on every hook call, after the mod's own dispatch:
/// an `fn()` as `usize` (0: none).
static HOST_STEP: AtomicUsize = AtomicUsize::new(0);

/// Makes `f` run on every hook call of this mod, outside its dispatcher lock.
pub(crate) fn set_host_step(f: fn()) {
    HOST_STEP.store(f as usize, Ordering::Release);
}

/// Entry from the hook. `register` is the mod's registration function.
///
/// # Safety
/// `link` must be the mod's exported link block; call only from the hook entry.
pub unsafe fn dispatch(link: *const Link, register: fn(&mut Mod), name: &str, version: &str) {
    if BUSY.swap(true, Ordering::Acquire) {
        return; // another thread is inside, or re-entered from inside an action
    }
    let phase = &mut *PHASE.0.get();
    match phase {
        Phase::Uninit => {
            link::install(link);
            *phase = init(register, name, version);
            ALIVE.set(if matches!(phase, Phase::Running(_)) {
                zrox_rt::layout::alive::RUNNING
            } else {
                zrox_rt::layout::alive::OFF
            });
        }
        Phase::Running(rt) => rt.step(sys::now_ms()),
        Phase::Off => {}
    }
    BUSY.store(false, Ordering::Release);
    if UNLOAD_REQUESTED.swap(false, Ordering::AcqRel) {
        let code = unload();
        crate::log!("unloaded from the menu ({code}); the game no longer runs this copy");
    } else if ALIVE.get() == zrox_rt::layout::alive::UNLOAD_ASKED {
        // Asked from outside by Z-ROX.exe: its window's Unload (nothing is loaded afterwards), or a start with
        // "Replace a loaded menu" (a new copy waits until this one has put everything back). The request is the
        // same for both, so the line says only what this copy knows.
        let code = unload();
        crate::log!("unloaded on request of Z-ROX.exe ({code}): asked by its window's Unload or by a start that replaces a loaded menu; this copy no longer runs");
        if code != 0 {
            ALIVE.set(zrox_rt::layout::alive::OFF);
        }
    }
    let host = HOST_STEP.load(Ordering::Acquire);
    if host != 0 {
        // SAFETY: only `set_host_step` stores here, an `fn()`.
        let f: fn() = core::mem::transmute(host);
        f();
    }
}

fn init(register: fn(&mut Mod), name: &str, version: &str) -> Phase {
    if !link::is_linked() {
        // A mod image that was never patched in: stay out of the way.
        return Phase::Off;
    }
    let mut problems: Vec<String> = Vec::new();
    let (mut cfg, p) = Config::parse(core::str::from_utf8(link::config_text()).unwrap_or(""));
    problems.extend(p.iter().map(|p| alloc::format!("embedded config {p}")));
    let dir = sys::exe_dir();
    let file = sys::read_file(&sys::WidePath::join(&[&dir], CONFIG_FILE), MAX_CONFIG_FILE);
    if let Some(text) = &file {
        let (c, p) = Config::parse(&String::from_utf8_lossy(text));
        problems.extend(p.iter().map(|p| alloc::format!("{CONFIG_FILE} {p}")));
        cfg.merge(c);
    }
    let (settings, bad) = Settings::from_config(&cfg);
    problems.extend(bad);
    // One of several mods: each logs to its own file, `mods\<name>.log`.
    let (index, count) = link::slot();
    // One mod: in its data folder next to the program when there is one (storage::data_dir).
    let data = if count > 1 { None } else { crate::storage::data_dir(name) };
    let log_path = if count > 1 {
        sys::WidePath::join(&[&dir], &alloc::format!("mods\\{name}.log"))
    } else if let Some(d) = &data {
        sys::WidePath::join(&[d], LOG_FILE)
    } else {
        sys::WidePath::join(&[&dir], LOG_FILE)
    };
    log::init(settings.log_file.then_some(&log_path));
    crate::log!(
        "Z-ROX {} running {name} {version} (mod {} of {count}); game timestamp {:#010x}",
        env!("CARGO_PKG_VERSION"),
        index + 1,
        link::game_timestamp()
    );
    // Where the mod's files are (no path).
    crate::log!("{}", crate::storage::data_note(name));
    crate::log!(
        "config: embedded {} bytes, {CONFIG_FILE} {}",
        link::config_text().len(),
        if file.is_some() { "read" } else { "not found" }
    );
    if !settings.enabled {
        crate::log!("zrox.enabled = false: not running any actions");
        return Phase::Off;
    }

    // Settings the mod saved (`mods\<package>\settings.toml`) win over the rest.
    let (saved, bad) = crate::storage::load_saved(name);
    problems.extend(bad);
    if !saved.is_empty() {
        crate::log!("config: {} saved setting(s) read from mods\\{name}\\{}", saved.len(), crate::storage::SETTINGS_FILE);
    }
    cfg.merge(saved.clone());
    let merged = cfg.clone();
    let mut m = Mod::new(cfg);
    m.info.name = name.into();
    m.info.version = version.into();
    register(&mut m);
    {
        let i = &m.info;
        let by = if i.author.is_empty() { String::new() } else { alloc::format!(" by {}", i.author) };
        let url = if i.url.is_empty() { String::new() } else { alloc::format!(" ({})", i.url) };
        crate::log!("mod: {} {}{by}{url}{}{}", i.name, i.version, if i.description.is_empty() { "" } else { ": " }, i.description);
    }
    problems.append(&mut m.problems);
    // zrox.toml is read by every mod: with others linked, `[keys]` lines for their actions are
    // not this mod's mistakes.
    let (hotkeys, bad) = m.bindings(count == 1);
    problems.extend(bad);
    for p in &problems {
        crate::log!("config: {p}");
    }
    for (i, a) in m.actions.iter().enumerate() {
        match hotkeys.binding(i) {
            Some(c) => crate::log!("action `{}` on {c}", a.name),
            None => crate::log!("action `{}` (unbound)", a.name),
        }
    }
    let home = sys::thread_id();
    crate::log!("running actions on thread {home} (the thread of the first cheat-input call)");
    // Pad calls a replaced copy left going through its stubs.
    crate::input_gate::tidy();
    // The runtime's cursor calls a replaced copy left going through its filter.
    crate::cursor_filter::tidy();
    // A menu left on screen by a copy that was replaced while it was open. Only when this is the
    // one mod in the game: another linked mod's movies have no name either.
    if count == 1 {
        let strays = ui::hide_stray_movies();
        if strays > 0 {
            crate::log!("took {strays} menu image(s) of an earlier copy off the screen");
        }
    }
    // The places the library changes, for the self-check (the trainer adds its own at its start).
    crate::selfcheck::register_library(count == 1);
    let mut m = m;
    let menu = m.menu.take();
    let mut state = State::with_model_wait(settings.model_wait_ms);
    state.info = m.info.clone();
    state.storage = crate::storage::Storage::new(name, merged, saved);
    state.profiler.report_ms = settings.profile_ms;
    state.profiler.actions = settings.profile_actions;
    state.binds.list = m
        .actions
        .iter()
        .enumerate()
        .map(|(i, a)| crate::binds::Binding {
            action: a.name.clone(),
            key: hotkeys.binding(i),
            default: a.default,
            pad: state
                .storage
                .merged
                .get(&alloc::format!("mod.pad.{}", a.name))
                .and_then(crate::binds::pad_from_name)
                .unwrap_or(0),
        })
        .collect();
    let on_start = core::mem::take(&mut m.on_start);
    let on_unload = core::mem::take(&mut m.on_unload);
    state.events.zones = core::mem::take(&mut m.zones);
    let handlers = core::mem::take(&mut m.handlers);
    let exports = core::mem::take(&mut m.exports);
    let listed: Vec<(u8, String, String)> = exports.iter().map(|e| (e.kind, e.name.clone(), e.help.clone())).collect();
    // SAFETY: BUSY is held (we are inside `dispatch`).
    unsafe { *EXPORTS.0.get() = exports };
    match bus::Bus::open() {
        Ok(mut b) => {
            match b.register(name, version, bus_call, sys::now_ms()) {
                Some((slot, generation)) => {
                    let list: Vec<(u8, &str, &str)> = listed.iter().map(|(k, n, h)| (*k, n.as_str(), h.as_str())).collect();
                    let n = b.set_exports(&list);
                    if n < list.len() {
                        crate::log!("bus: only {n} of {} exports fit", list.len());
                    }
                    let others = b.mods(sys::now_ms()).iter().filter(|(n, _, run)| *run && n != name).count();
                    crate::log!("bus: at {:#x}, mod slot {slot} (generation {generation}), {n} export(s); {others} other mod(s) running", b.address());
                    state.events.seen = b.next_seq();
                    state.events.bus = Some(b);
                }
                None => crate::log!("bus: every mod slot is taken; events and exports stay inside this mod"),
            }
        }
        Err(e) => crate::log!("bus: not available ({e:?}); events and exports stay inside this mod"),
    }
    Phase::Running(Box::new(Runtime {
        m,
        handlers,
        watcher: Default::default(),
        hotkeys,
        settings,
        gate: ThreadGate::new(home),
        state: RefCell::new(state),
        retries: Vec::new(),
        on_start,
        on_unload,
        menu: menu.map(|(index, handler)| MenuRuntime::new(index, handler)),
        images: ImageRuntime::default(),
        pad_prev: 0,
    }))
}

impl Runtime {
    /// Stops the mod ([`unload`]): its unload hooks, then everything it shows on screen.
    fn unload(&mut self, now: u64) {
        crate::log!("unloading: a hot-reload host stops this copy of the mod");
        let game = Game::new(&self.state, now);
        game.cancel_vehicle_teleport();
        for mut f in core::mem::take(&mut self.on_unload) {
            if let Err(e) = f(&game) {
                crate::log!("unload hook failed: {e}");
            }
        }
        // Ped models held with an outfit (the one the player plays as) are the game's again.
        self.state.borrow_mut().models.release_all_wears();
        // Prop models a mod still holds (a load under way) are the game's again.
        let props = self.state.borrow_mut().models.release_all_props();
        if props > 0 {
            crate::log!("unloading: {props} prop model hold(s) given back");
        }
        if let Some(mr) = &mut self.menu {
            if mr.prompt.take().is_some() {
                self.state.borrow_mut().prompt_open = false;
            }
            mr.menu.close();
            mr.queued.clear();
            mr.render(now);
            // Off the draw list whatever the render did (only the game's unregister: never
            // released, the view and scene stay as they are).
            if let Some(m) = &mut mr.movie {
                m.hide();
            }
        }
        mouse_menu::shutdown();
        crate::input_gate::release();
        if let Some(p) = pad_share::page(now) {
            pad_share::set_open(p, false);
        }
        self.images.render(String::new());
        self.images.hide();
        if let Some(b) = &self.state.borrow().events.bus {
            b.set_exports(&[]);
        }
        crate::log!("unloaded");
        crate::selfcheck::run(crate::selfcheck::When::Unload);
    }

    /// C3MENU3: takes the key a host asked for as the one that opens the menu, as the Key bindings page does, and
    /// says which it is now.
    fn share_menu_key(&self, page: usize, now: u64) {
        let asked = pad_share::asked_key(page);
        if let Some((_, word)) = asked {
            let done = match Chord::from_word(word) {
                Some(chord) => Game::new(&self.state, now).bind_key("menu", Some(chord)).map(|()| chord),
                None => Err(Error::InvalidArgument("not a key the menu can have")),
            };
            match done {
                Ok(chord) => crate::log!("the menu opens with {chord} now: asked for by the host"),
                Err(e) => crate::log!("the menu's key, asked for by the host ({word:#x}): {e}"),
            }
        }
        let key = self.state.borrow().binds.list.iter().find(|b| b.action == "menu").and_then(|b| b.key);
        pad_share::say_key(page, key.map_or(0, Chord::word));
        // Last: a host that sees its ask taken reads the key above.
        if let Some((count, _)) = asked {
            pad_share::took_key(page, count);
        }
    }

    fn step(&mut self, now: u64) {
        STEP_CALLS.fetch_add(1, Ordering::Relaxed);
        mouse_menu::update(self.menu.as_ref().is_some_and(|mr| mr.menu.is_open()), true);
        // While the menu takes typed text (a search with text in it, a text prompt), the same keys
        // must not also walk, jump or shoot: the game's actions are held back on every call.
        let typing = self.menu.as_ref().is_some_and(|mr| mr.menu.page().is_some_and(|p| p.typing()));
        crate::menu::publish(self.menu.as_ref().is_some_and(|mr| mr.menu.is_open()), typing);
        if typing {
            for control in TYPING_BLOCKED {
                crate::controls::disable_with_related_raw(control);
            }
        }
        if mouse_menu::active() {
            for control in [crate::controls::LOOK_LR, crate::controls::LOOK_UD,
                crate::controls::ATTACK, crate::controls::AIM,
                Control::named("INPUT_SELECT_NEXT_WEAPON"), Control::named("INPUT_SELECT_PREV_WEAPON")] {
                crate::controls::disable_with_related_raw(control);
            }
            // A click on the menu must not fire or drive: runtimes press the triggers with the
            // mouse buttons (the cursor filter keeps the buttons from them where it is in place).
            if mouse_menu::buttons_down() {
                for control in MOUSE_CLICK_BLOCKED {
                    crate::controls::disable_with_related_raw(control);
                }
            }
        }
        if let Some(b) = &self.state.borrow().events.bus {
            b.beat(now);
        }
        // C3MENU3: the key that opens the menu, a host's to change, and whether its own menu has the keyboard.
        if let Some(page) = pad_share::page(now).filter(|p| pad_share::keys_too(*p)) {
            zrox_rt::win32::set_input_away(pad_share::away(page));
            if self.menu.is_some() {
                self.share_menu_key(page, now);
            }
        }
        // Reading the key table is safe on any thread; edges are tracked here, so it doesn't matter
        // how often the handler runs per keyboard update.
        let table = keys::read_trainer_keyboard();
        // Keys changed from the menu ([`Game::bind_key`]).
        let changed = core::mem::take(&mut self.state.borrow_mut().binds.changed);
        for i in changed {
            let key = self.state.borrow().binds.list.get(i).and_then(|b| b.key);
            self.hotkeys.rebind(i, key);
        }
        let mut fired = self.hotkeys.poll_at(&table, now);
        // The controller, read once: its buttons for the menu and for the actions that have one.
        let xinput = host_pad::raw(now);
        // Round 9: a host that shares its controller through the page (pad_share) also reaches the row and
        // action bindings, not only the menu (its buttons as XInput bits, added to the real controller's).
        let xinput = match pad_share::page(now).map(pad_share::xinput_bits).filter(|b| *b != 0) {
            Some(shared) => Some(xinput.unwrap_or(0) | shared),
            None => xinput,
        };
        let pad_down = xinput.map_or(0, |held| held & !self.pad_prev);
        self.pad_prev = xinput.unwrap_or(0);
        {
            let mut s = self.state.borrow_mut();
            s.binds.pad_held = xinput;
            if pad_down != 0 {
                for (i, b) in s.binds.list.iter().enumerate() {
                    // Every button of the binding held, and one of them just pressed.
                if b.pad != 0 && xinput.unwrap_or(0) & b.pad == b.pad && pad_down & b.pad != 0 && !fired.contains(&i) {
                        fired.push(i);
                    }
                }
            }
        }
        if NAMED_ANY.swap(false, Ordering::Acquire) {
            for name in core::mem::take(&mut *NAMED.lock()) {
                match self.m.actions.iter().position(|a| a.name == name) {
                    Some(i) if !fired.contains(&i) => fired.push(i),
                    Some(_) => {}
                    None => crate::log!("no action `{name}` to run"),
                }
            }
        }
        if let Some(mr) = &mut self.menu {
            // The controller: RB + D-pad left opens and closes the menu, and so does the host's own
            // menu button (VIctory: the Xbox button, which the title never sees); while it is open
            // the D-pad, A, B, LB and RB drive it and are kept from the game (read first, then
            // blocked).
            let open = mr.menu.is_open();
            let page = pad_share::page(now);
            let held = match page {
                Some(p) => pad_share::menu_buttons(p),
                None => xinput.map(host_pad::menu_bits).unwrap_or_else(|| pad_buttons(&table)),
            };
            let catching = mr.menu.page().is_some_and(|p| p.catch_keys);
            if let Some(p) = page {
                pad_share::set_open(p, open);
                // C3OVERLAP: where the menu is drawn, for the host's stats panel to keep clear of.
                pad_share::set_menu_span(p, open.then(menu_span).flatten());
            }
            let (toggle, pad_keys) = mr.pad.poll(held, now, open);
            // While the menu is open and takes the input, the game's pad update stores zeros.
            // The same while text is typed into the menu, whatever the mod lets the game keep:
            // letters must not walk the character.
            crate::input_gate::update(now, open && (!crate::menu::game_keeps_controls() || typing));
            if open {
                if !crate::menu::game_keeps_controls() {
                    // Nothing reaches the game while the menu is open: its keys and buttons only
                    // drive the menu (the Up arrow opened the phone, Tab the map). Looking around
                    // stays with the game. The input gate does the real work (the game reads the
                    // pad before a mod's step runs); the actions are disabled as well for input
                    // that comes another way.
                    for c in MENU_BLOCKED {
                        crate::controls::disable_with_related_raw(c);
                    }
                } else if page.is_none() {
                    for c in PAD_BLOCKED {
                        crate::controls::disable_with_related_raw(c);
                    }
                }
                if !mr.pad.blocking {
                    mr.pad.blocking = true;
                    let how = if page.is_some() { "the host holds them back" } else { "game controls disabled" };
                    crate::log!("pad: the D-pad, A, B, LB and RB drive the menu ({how})");
                }
                if catching {
                    // A "press a key" page: the buttons themselves, not what they mean in the menu.
                    // A combination is everything held together, taken when the last one is let go.
                    // The button that opened the page has to be let go first.
                    let held = xinput.unwrap_or(0);
                    if !mr.catch_armed {
                        mr.catch_armed = held == 0;
                        mr.pad_combo = 0;
                    } else if held != 0 {
                        mr.pad_combo |= held;
                    } else if mr.pad_combo != 0 {
                        mr.pad_caught = Some(mr.pad_combo);
                        mr.pad_combo = 0;
                    }
                } else {
                    mr.catch_armed = false;
                    // One stream for keyboard and controller (navmerge.rs): the controller's copy of a key press
                    // (runtimes that turn the arrow keys into a stand-in pad) is swallowed; "Controller in the
                    // menu" off drops the controller's steps.
                    let window = crate::navmerge::window_ms();
                    let pad_on = crate::navmerge::pad_in_menu();
                    for k in pad_keys {
                        if pad_on && mr.nav.accept(k, crate::navmerge::Source::Pad, now, window) {
                            note_step(&mut mr.nav, k, crate::navmerge::Source::Pad);
                            mr.queued.push((k, false));
                        } else if pad_on {
                            crate::log!("menu: {} from the controller taken as the same press as the keyboard's", k.name());
                        }
                    }
                    // The controller's Y: the bind key (a key for the highlighted row).
                    if pad_down & crate::binds::PAD_Y != 0 {
                        mr.queued.push((crate::menu::BIND_KEY, false));
                    }
                }
            } else {
                mr.pad.blocking = false;
            }
            if toggle {
                crate::log!("pad: RB + left: {} the menu", if open { "closing" } else { "opening" });
            }
            let host = page.is_some_and(|p| mr.pad.host_toggle(pad_share::host_presses(p)));
            if host {
                crate::log!("pad: the host's menu button: {} the menu", if open { "closing" } else { "opening" });
            }
            let toggle = toggle || host;
            if toggle && !fired.contains(&mr.index) {
                fired.push(mr.index);
            }
            if mr.menu.is_open() {
                // The menu takes the keyboard: collect its presses (on any thread), and let only the
                // menu's own key through as a hotkey.
                let shift = table.is_down(Key::Shift);
                mr.mods = (table.is_down(Key::Ctrl), table.is_down(Key::Alt));
                let window = crate::navmerge::window_ms();
                for k in mr.presses.poll(&table, now) {
                    if mr.nav.accept(k, crate::navmerge::Source::Keyboard, now, window) {
                        note_step(&mut mr.nav, k, crate::navmerge::Source::Keyboard);
                        mr.queued.push((k, shift));
                    } else {
                        crate::log!("menu: {} from the keyboard taken as the same press as the controller's", k.name());
                    }
                }
                // The layout's `/` (Shift + 7 on a German keyboard ...) starts a search too.
                let slash = mouse_menu::slash_held(now, shift, mr.mods.0, mr.mods.1);
                if mr.slash.poll(slash) && !catching {
                    mr.queued.push((Key::Slash, false));
                }
                fired.retain(|&i| i == mr.index);
            }
        }
        let thread = sys::thread_id();
        let moves = self.gate.moves;
        // BUSY already serializes hook execution. Keep a home worker, but let
        // interactive work move promptly when that worker is not being scheduled.
        let interactive = moves_promptly(
            !fired.is_empty() || !self.gate.queued.is_empty(),
            self.menu.as_ref().is_some_and(|mr| mr.menu.is_open()),
            FREQUENT_UNTIL.load(Ordering::Relaxed),
            now,
        );
        let (admit, dropped) = if interactive {
            self.gate.admit_with_timeout(thread, now, fired, INPUT_HOME_STALE_MS)
        } else {
            self.gate.admit(thread, now, fired)
        };
        if self.gate.moves != moves && self.gate.moves <= HOME_MOVES_LOGGED {
            crate::log!("actions now run on thread {thread} (the previous one stopped calling)");
        }
        if dropped > 0 {
            crate::log!("dropped {dropped} hotkey press(es) queued on another thread for over {QUEUED_PRESS_MAX_AGE_MS} ms");
        }
        let run = match admit {
            Admit::Defer { new_thread } => {
                if new_thread {
                    crate::log!("the cheat-input handler also ran on thread {thread}; presses seen there are queued for the home thread");
                }
                return;
            }
            Admit::Run(run) => run,
        };
        STEP_RUNS.fetch_add(1, Ordering::Relaxed);

        self.state.borrow_mut().service(now);
        if !self.on_start.is_empty() && zrox_rt::engine::local_ped() != 0 {
            let game = Game::new(&self.state, now);
            for mut f in core::mem::take(&mut self.on_start) {
                if let Err(e) = f(&game) {
                    crate::log!("start hook failed: {e}");
                }
            }
        }
        let timers_from = self.profiling().then(crate::profile::now_us);
        crate::schedule::run_due(&self.state, now);
        if !self.handlers.is_empty() {
            self.deliver(now);
        }
        if let Some(t) = timers_from {
            self.state.borrow_mut().profiler.add("timers", crate::profile::now_us().saturating_sub(t));
        }
        let retries = core::mem::take(&mut self.retries);
        for (i, since) in retries {
            self.run(i, since, now);
        }
        let menu_index = self.menu.as_ref().map(|mr| mr.index);
        if core::mem::take(&mut self.state.borrow_mut().test_toggle) {
            self.toggle_menu(now);
        }
        for i in run {
            if Some(i) == menu_index {
                self.toggle_menu(now);
            } else if self.menu.as_ref().is_some_and(|mr| mr.menu.is_open()) {
                // A press queued before the menu opened.
            } else if !self.retries.iter().any(|&(r, _)| r == i) {
                self.run(i, now, now);
            }
        }
        self.start_prompt(now);
        self.drive_menu(now);
        let spec = crate::textures::image_spec(&self.state.borrow());
        self.images.render(spec);
        let report = self.state.borrow_mut().profiler.due(now);
        if report {
            Game::new(&self.state, now).log_profile();
        }
    }

    /// Runs the event handlers: events from mods, then game events, then entity changes.
    fn deliver(&mut self, now: u64) {
        let profiling = self.profiling();
        let game = Game::new(&self.state, now);
        let Runtime { handlers, watcher, .. } = self;
        if !handlers.on.is_empty() {
            let (mut raw, lost) = {
                let mut s = game.state.borrow_mut();
                let local = core::mem::take(&mut s.events.local);
                let mut seen = s.events.seen;
                let (raw, lost) = match &s.events.bus {
                    Some(b) => b.read(&mut seen),
                    None => (Vec::new(), 0),
                };
                s.events.seen = seen;
                let mut all = local;
                all.extend(raw);
                (all, lost)
            };
            if lost > 0 {
                crate::log!("events: {lost} event(s) from other mods were overwritten before this mod read them");
            }
            for r in raw.drain(..) {
                let Some(args) = Args::decode(&r.payload) else { continue };
                let ev = ModEvent { name: r.name, sender: r.sender, args };
                for (name, f) in handlers.on.iter_mut().filter(|(n, _)| n == "*" || *n == ev.name) {
                    let from = profiling.then(crate::profile::now_us);
                    if let Err(e) = f(&game, &ev) {
                        crate::log!("event `{}` handler failed: {e}", ev.name);
                    }
                    if let Some(t) = from {
                        let label = alloc::format!("event:{name}");
                        game.state.borrow_mut().profiler.add(&label, crate::profile::now_us().saturating_sub(t));
                    }
                }
            }
        } else {
            // Nobody listens: just keep up with the bus.
            let mut s = game.state.borrow_mut();
            s.events.local.clear();
            if let Some(next) = s.events.bus.as_ref().map(|b| b.next_seq()) {
                s.events.seen = next;
            }
        }
        let (game_paused, entities_paused) = {
            let s = game.state.borrow();
            (s.events.game_paused, s.events.entities_paused)
        };
        if game_paused {
            watcher.reset_player();
        }
        if entities_paused {
            watcher.reset_entities();
        }
        if !handlers.game.is_empty() && !game_paused {
            let mut events: Vec<GameEvent<'_>> = Vec::new();
            watcher.poll(&game, now, &mut events);
            for ev in &events {
                for f in handlers.game.iter_mut() {
                    let from = profiling.then(crate::profile::now_us);
                    if let Err(e) = f(&game, ev) {
                        crate::log!("game event `{}` handler failed: {e}", ev.name());
                    }
                    if let Some(t) = from {
                        let label = alloc::format!("event:{}", ev.name());
                        game.state.borrow_mut().profiler.add(&label, crate::profile::now_us().saturating_sub(t));
                    }
                }
            }
        }
        if (!handlers.created.is_empty() || !handlers.removed.is_empty()) && !entities_paused {
            let mut kinds: Vec<crate::EntityKind> = handlers.created.iter().map(|(k, _)| *k).chain(handlers.removed.iter().map(|(k, _)| *k)).collect();
            kinds.dedup();
            kinds.sort_by_key(|k| *k as u8);
            kinds.dedup();
            let (created, removed) = watcher.scan(&game, now, &kinds);
            for e in &created {
                for (_, f) in handlers.created.iter_mut().filter(|(k, _)| *k == e.kind()) {
                    if let Err(err) = f(&game, e) {
                        crate::log!("entity created handler failed: {err}");
                    }
                }
            }
            for r in &removed {
                for (_, f) in handlers.removed.iter_mut().filter(|(k, _)| *k == r.kind) {
                    if let Err(err) = f(&game, r) {
                        crate::log!("entity removed handler failed: {err}");
                    }
                }
            }
        }
    }

    fn profiling(&self) -> bool {
        self.state.borrow().profiler.actions
    }

    fn toggle_menu(&mut self, now: u64) {
        let Some(mr) = &mut self.menu else { return };
        if mr.menu.is_open() {
            let prompt = mr.prompt.is_some();
            mr.menu.close();
            // Round 10: the handler hears where its menu was (not for a text prompt's page).
            if let (Some(was), false) = (mr.menu.take_left(), prompt) {
                let game = Game::new(&self.state, now);
                if let Err(e) = mr.handler.closed(&game, &was) {
                    crate::log!("menu: closed: {e}");
                }
            }
            return;
        }
        let game = Game::new(&self.state, now);
        if mr.failed {
            // The menu can't be drawn: don't let an invisible menu take the keyboard.
            crate::log!("menu: not opened, it can't be shown (see the earlier `menu:` line)");
            let _ = game.notify("Z-ROX: the menu can't be shown in this game build");
            return;
        }
        match mr.handler.open(&game) {
            Ok(page) => {
                mr.menu.open(page);
                // Round 10: the handler may go back to where the menu was. A handler that left the
                // menu closed gets its first page again.
                let first = mr.menu.page().cloned();
                if let Err(e) = mr.handler.reopened(&game, &mut mr.menu) {
                    crate::log!("menu: reopened: {e}");
                }
                if let (false, Some(first)) = (mr.menu.is_open(), first) {
                    mr.menu.open(first);
                }
                let _ = mr.menu.take_left();
                mr.presses.sync(&keys::read_trainer_keyboard());
                mr.queued.clear();
                mr.nav.reset();
            }
            Err(e) => crate::log!("menu: can't open: {e}"),
        }
        mr.search_at = 0;
    }

    /// Shows a text prompt a mod asked for ([`Game::ask_text`]).
    fn start_prompt(&mut self, now: u64) {
        let Some(req) = self.state.borrow_mut().prompt_request.take() else { return };
        let mr = self.menu.get_or_insert_with(|| MenuRuntime::new(usize::MAX, Box::new(NoMenu)));
        let game = Game::new(&self.state, now);
        if mr.failed || mr.menu.is_open() {
            let why = if mr.failed { "the menu can't be shown" } else { "the mod's menu is open" };
            crate::log!("text prompt `{}`: not shown, {why}", req.title);
            if let Err(e) = (req.done)(&game, None) {
                crate::log!("text prompt: the answer's handler failed: {e}");
            }
            return;
        }
        let (p, page) = crate::prompt::Prompt::open(req);
        mr.menu.open(page);
        mr.presses.sync(&keys::read_trainer_keyboard());
        mr.queued.clear();
        mr.prompt = Some(p);
        self.state.borrow_mut().prompt_open = true;
    }

    /// Applies the menu's queued key presses and shows the result.
    fn drive_menu(&mut self, now: u64) {
        let Some(mr) = &mut self.menu else { return };
        let MenuRuntime { handler, menu, queued, prompt, pad_caught, mods, search_at, .. } = mr;
        let (ctrl, alt) = *mods;
        let mut answer: Option<Option<String>> = None;
        // Round 10: a menu that closes here (Back on the first page, a row that closes it) tells its
        // handler where it was; a text prompt's page does not.
        let prompt_page = prompt.is_some();
        let _ = menu.take_left();
        if core::mem::take(&mut self.state.borrow_mut().prompt_cancel) && prompt.is_some() {
            menu.close();
            answer = Some(None);
        }
        let catching = menu.page().is_some_and(|p| p.catch_keys);
        let mut inputs: Vec<(Input, &'static str)> = core::mem::take(queued).into_iter().filter_map(|(key, shift)| {
            let input = if catching {
                // The key itself goes to the page; Escape leaves it, modifiers alone are no key.
                match key {
                    Key::Escape => Some(Input::Back),
                    k if k.is_modifier() => None,
                    k => Some(Input::Key(keys::Chord { key: k, ctrl, shift, alt })),
                }
            } else { menu_input(key, shift, ctrl, alt) };
            input.map(|input| (input, if key == Key::F3 { "F3 or D-pad right" } else { key.name() }))
        }).collect();
        if let Some(button) = pad_caught.take() {
            if catching {
                inputs.push((Input::PadButton(button), "controller"));
            }
        }
        inputs.extend(mouse_menu::poll());
        inputs.extend(core::mem::take(&mut self.state.borrow_mut().test_inputs).into_iter().map(|i| (i, "test")));
        MENU_OPEN.store(menu.is_open(), Ordering::Relaxed);
        for (input, from) in inputs {
            // Caps Lock comes from the key table and from the window's messages: one press, once.
            if input == Input::Search && !search_press(search_at, now) {
                continue;
            }
            let search_key = matches!(input, Input::Search | Input::StartSearch);
            let shown = |menu: &Menu| menu.view().is_some_and(|v| v.search.is_some());
            let searching = search_key && shown(menu);
            match (menu.input(input), prompt.as_mut()) {
                (Some(event), Some(p)) => {
                    if let Some(a) = p.event(menu, event) {
                        answer = Some(a);
                    }
                }
                (None | Some(Event::Closed), None) => {}
                (Some(event), None) => {
                    let game = Game::new(&self.state, now);
                    if let Err(e) = handler.event(&game, menu, event) {
                        crate::log!("menu: {e}");
                    }
                }
                (None, Some(_)) => {}
            }
            if search_key && !searching && shown(menu) {
                crate::log!("menu: search started ({from})");
            }
            if !menu.is_open() {
                break;
            }
        }
        if let (Some(was), false) = (menu.take_left(), prompt_page) {
            let game = Game::new(&self.state, now);
            if let Err(e) = handler.closed(&game, &was) {
                crate::log!("menu: closed: {e}");
            }
        }
        if let Some(mut p) = prompt.take() {
            if answer.is_none() && menu.is_open() {
                *prompt = Some(p);
            } else {
                // Answered, or closed some other way (the menu key): cancelled.
                self.state.borrow_mut().prompt_open = false;
                let game = Game::new(&self.state, now);
                p.finish(&game, answer.flatten());
            }
        }
        mr.render(now);
        mouse_menu::update(mr.menu.is_open(), true);
    }

    /// Runs action `i`, first attempted at `since`.
    fn run(&mut self, i: usize, since: u64, now: u64) {
        let game = Game::new(&self.state, now);
        let a = &mut self.m.actions[i];
        let from = game.state.borrow().profiler.actions.then(crate::profile::now_us);
        let result = (a.run)(&game);
        if let Some(t) = from {
            let us = crate::profile::now_us().saturating_sub(t);
            game.state.borrow_mut().profiler.add(&alloc::format!("action:{}", a.name), us);
        }
        match result {
            Ok(()) => {
                if since != now {
                    crate::log!("action `{}` done after waiting {} ms", a.name, now - since);
                }
            }
            Err(Error::ModelStreaming) if now.saturating_sub(since) < self.settings.model_wait_ms => {
                if since == now {
                    crate::log!("action `{}`: waiting for a model to stream in", a.name);
                }
                self.retries.push((i, since));
            }
            Err(Error::ModelStreaming) => crate::log!("action `{}` failed: {}", a.name, Error::ModelNotLoaded),
            Err(e) => crate::log!("action `{}` failed: {e}", a.name),
        }
    }
}

/// The images a mod shows ([`Game::show_image`]): their own instance of the menu movie (its image
/// layer), created the first time an image is shown.
#[derive(Default)]
struct ImageRuntime {
    movie: Option<ui::Movie>,
    failed: bool,
    /// The image set the movie shows now.
    shown: String,
}

impl ImageRuntime {
    fn render(&mut self, spec: String) {
        if spec == self.shown || self.failed {
            return;
        }
        if self.movie.is_none() {
            let (slot, _) = link::slot();
            let name = alloc::format!("zrox_images_{slot}");
            // SAFETY: on the home thread, inside the hook. A scene id apart from the menus' ones.
            match unsafe { ui::Movie::create(MENU_MOVIE, &name, slot.wrapping_add(0x100)) } {
                Ok(m) => self.movie = Some(m),
                Err(e) => {
                    crate::log!("images: can't be shown: {e}");
                    self.failed = true;
                    return;
                }
            }
        }
        let Some(movie) = &mut self.movie else { return };
        if !movie.on_screen() {
            if !movie.ready() {
                return;
            }
            if let Err(e) = movie.show() {
                crate::log!("images: can't be shown: {e}");
                self.failed = true;
                return;
            }
        }
        match movie.invoke("root.zrox_images", &[ui::Arg::Str(&spec)]) {
            None => {}
            Some(ok) => {
                if !ok {
                    crate::log!("images: the movie didn't take the update");
                }
                if spec.is_empty() {
                    // No image left: off the game's draw list until the next one.
                    movie.hide();
                }
                self.shown = spec;
            }
        }
    }

    /// Off the game's draw list now (Unload), whatever is shown.
    fn hide(&mut self) {
        if let Some(m) = &mut self.movie {
            m.hide();
        }
    }
}

/// A mod's menu while the game runs.
struct MenuRuntime {
    /// Controller buttons pressed on a page that catches keys, for the next menu step.
    pad_caught: Option<u16>,
    /// The buttons held together so far on such a page, and whether the page is listening yet.
    pad_combo: u16,
    catch_armed: bool,
    /// Ctrl and Alt as they were when the queued keys were pressed.
    mods: (bool, bool),
    /// The index of the action that opens and closes it.
    index: usize,
    handler: Box<dyn MenuHandler>,
    menu: Menu,
    presses: KeyPresses,
    /// Presses seen while open, `(key, shift held)`, applied on the home thread.
    queued: Vec<(Key, bool)>,
    movie: Option<ui::Movie>,
    /// C3MENU3: the host that draws the menu in the movie's place, when there is one that can.
    host: crate::host_view::Host,
    /// A text prompt on screen ([`Game::ask_text`]); it has the menu while it is open.
    prompt: Option<crate::prompt::Prompt>,
    /// The movie couldn't be created; the menu works but isn't shown.
    failed: bool,
    /// What the movie shows now (`None`: hidden).
    shown: Option<View>,
    /// The controller's menu buttons.
    pad: PadMenu,
    /// The keyboard layout's `/` (it need not be a key of [`Key`]).
    slash: mouse_menu::Edge,
    /// When the last Caps Lock press reached the menu (ms, 0: none since it opened).
    search_at: u64,
    /// Keyboard and controller steps merged into one stream (navmerge.rs).
    nav: crate::navmerge::NavMerge,
}

/// The first steps after the menu opened are logged with their source (so a log shows where double steps come from).
fn note_step(nav: &mut crate::navmerge::NavMerge, k: Key, src: crate::navmerge::Source) {
    if crate::navmerge::is_step(k) && nav.logged < 12 {
        nav.logged += 1;
        crate::log!("menu: step {} from the {}", k.name(), src.name());
    }
}

const PAD_UP: u8 = 1;
const PAD_DOWN: u8 = 2;
const PAD_LEFT: u8 = 4;
const PAD_A: u8 = 8;
const PAD_B: u8 = 16;
const PAD_LB: u8 = 32;
const PAD_RB: u8 = 64;
/// D-pad right: starts a search. The menu had no use for it, and both the host (a runtime's shared
/// page) and the menu's own blocking already keep it from the game while the menu is open.
const PAD_RIGHT: u8 = 128;

/// Caps Lock reaches the menu twice for one press (the key table and the window's messages): a
/// second one this soon after the first is the same press.
const SEARCH_PRESS_MS: u64 = 300;

/// Whether a Caps Lock press at `now` is a new one (and notes it).
fn search_press(last: &mut u64, now: u64) -> bool {
    if *last != 0 && now.saturating_sub(*last) < SEARCH_PRESS_MS {
        return false;
    }
    *last = now.max(1);
    true
}

/// Fire, aim and drive, which runtimes press with the mouse buttons: kept from the game while a
/// mouse button is held with the menu's cursor on.
const MOUSE_CLICK_BLOCKED: [Control; 7] = [
    Control::named("INPUT_ATTACK2"),
    Control::named("INPUT_VEH_ACCELERATE"),
    Control::named("INPUT_VEH_BRAKE"),
    Control::named("INPUT_VEH_ATTACK"),
    Control::named("INPUT_VEH_ATTACK2"),
    Control::named("INPUT_VEH_AIM"),
    Control::named("INPUT_VEH_PASSENGER_ATTACK"),
];

use crate::controls::Control;

/// The controller buttons the menu reads, each by any of the controls the game names it with.
const PAD_CONTROLS: [(u8, [Control; 2]); 8] = [
    (PAD_UP, [Control::named("INPUT_FRONTEND_UP"), Control::named("INPUT_SCRIPT_PAD_UP")]),
    (PAD_DOWN, [Control::named("INPUT_FRONTEND_DOWN"), Control::named("INPUT_SCRIPT_PAD_DOWN")]),
    (PAD_LEFT, [Control::named("INPUT_FRONTEND_LEFT"), Control::named("INPUT_SCRIPT_PAD_LEFT")]),
    (PAD_A, [Control::named("INPUT_FRONTEND_ACCEPT"), Control::named("INPUT_SCRIPT_RDOWN")]),
    (PAD_B, [Control::named("INPUT_FRONTEND_CANCEL"), Control::named("INPUT_SCRIPT_RRIGHT")]),
    (PAD_LB, [Control::named("INPUT_FRONTEND_LB"), Control::named("INPUT_SCRIPT_LB")]),
    (PAD_RB, [Control::named("INPUT_FRONTEND_RB"), Control::named("INPUT_SCRIPT_RB")]),
    (PAD_RIGHT, [Control::named("INPUT_FRONTEND_RIGHT"), Control::named("INPUT_SCRIPT_PAD_RIGHT")]),
];

/// Every game action but looking around: kept from the game while the menu is open, unless the mod
/// lets the game keep its controls ([`crate::menu::set_game_keeps_controls`]). The names are the
/// game's own action names.
const MENU_BLOCKED: [Control; 134] = [
    Control::named("INPUT_MOVE_LR"),
    Control::named("INPUT_MOVE_UD"),
    Control::named("INPUT_MOVE_UP_ONLY"),
    Control::named("INPUT_MOVE_DOWN_ONLY"),
    Control::named("INPUT_MOVE_LEFT_ONLY"),
    Control::named("INPUT_MOVE_RIGHT_ONLY"),
    Control::named("INPUT_JUMP"),
    Control::named("INPUT_CLIMB"),
    Control::named("INPUT_SPRINT"),
    Control::named("INPUT_DUCK"),
    Control::named("INPUT_DIVE"),
    Control::named("INPUT_COVER"),
    Control::named("INPUT_ENTER"),
    Control::named("INPUT_PICKUP"),
    Control::named("INPUT_CONTEXT"),
    Control::named("INPUT_CONTEXT_SECONDARY"),
    Control::named("INPUT_TALK"),
    Control::named("INPUT_DETONATE"),
    Control::named("INPUT_RELOAD"),
    Control::named("INPUT_ATTACK"),
    Control::named("INPUT_ATTACK2"),
    Control::named("INPUT_AIM"),
    Control::named("INPUT_ACCURATE_AIM"),
    Control::named("INPUT_AIM_SWITCH_SHOULDER"),
    Control::named("INPUT_SWITCH_SHOULDER"),
    Control::named("INPUT_INTERACT_LOCKON"),
    Control::named("INPUT_MELEE_ATTACK"),
    Control::named("INPUT_MELEE_ATTACK1"),
    Control::named("INPUT_MELEE_ATTACK2"),
    Control::named("INPUT_MELEE_ATTACK_ALTERNATE"),
    Control::named("INPUT_MELEE_ATTACK_HEAVY"),
    Control::named("INPUT_MELEE_ATTACK_LIGHT"),
    Control::named("INPUT_MELEE_BLOCK"),
    Control::named("INPUT_MELEE_GRAPPLE"),
    Control::named("INPUT_SELECT_WEAPON"),
    Control::named("INPUT_SELECT_NEXT_WEAPON"),
    Control::named("INPUT_SELECT_PREV_WEAPON"),
    Control::named("INPUT_NEXT_WEAPON"),
    Control::named("INPUT_PREV_WEAPON"),
    Control::named("INPUT_QUICK_SWAP_WEAPON"),
    Control::named("INPUT_WEAPON_WHEEL_NEXT"),
    Control::named("INPUT_OPEN_WHEEL_MENU"),
    Control::named("INPUT_SNIPER_ZOOM"),
    Control::named("INPUT_SNIPER_ZOOM_IN"),
    Control::named("INPUT_SNIPER_ZOOM_OUT"),
    Control::named("INPUT_SNIPER_ZOOM_IN_ONLY"),
    Control::named("INPUT_SNIPER_ZOOM_OUT_ONLY"),
    Control::named("INPUT_SNIPER_ZOOM_IN_SECONDARY"),
    Control::named("INPUT_SNIPER_ZOOM_OUT_SECONDARY"),
    Control::named("INPUT_LOOK_BEHIND"),
    Control::named("INPUT_NEXT_CAMERA"),
    Control::named("INPUT_CHARACTER_WHEEL"),
    Control::named("INPUT_SELECT_CHARACTER_MICHAEL"),
    Control::named("INPUT_HUD_SPECIAL"),
    Control::named("INPUT_MULTIPLAYER_INFO"),
    Control::named("INPUT_MAP"),
    Control::named("INPUT_SKIP_CUTSCENE"),
    Control::named("INPUT_PHONE"),
    Control::named("INPUT_PHONE_UP"),
    Control::named("INPUT_PHONE_DOWN"),
    Control::named("INPUT_PHONE_LEFT"),
    Control::named("INPUT_PHONE_RIGHT"),
    Control::named("INPUT_PHONE_SELECT"),
    Control::named("INPUT_PHONE_CANCEL"),
    Control::named("INPUT_CELLPHONE_UP"),
    Control::named("INPUT_CELLPHONE_DOWN"),
    Control::named("INPUT_CELLPHONE_LEFT"),
    Control::named("INPUT_CELLPHONE_RIGHT"),
    Control::named("INPUT_CELLPHONE_SELECT"),
    Control::named("INPUT_CELLPHONE_CANCEL"),
    Control::named("INPUT_PARACHUTE_DEPLOY"),
    Control::named("INPUT_PARACHUTE_DETACH"),
    Control::named("INPUT_PARACHUTE_BRAKE_LEFT"),
    Control::named("INPUT_PARACHUTE_BRAKE_RIGHT"),
    Control::named("INPUT_VEH_ACCELERATE"),
    Control::named("INPUT_VEH_BRAKE"),
    Control::named("INPUT_VEH_HANDBRAKE"),
    Control::named("INPUT_VEH_EXIT"),
    Control::named("INPUT_VEH_AIM"),
    Control::named("INPUT_VEH_ATTACK"),
    Control::named("INPUT_VEH_ATTACK2"),
    Control::named("INPUT_VEH_PASSENGER_AIM"),
    Control::named("INPUT_VEH_PASSENGER_ATTACK"),
    Control::named("INPUT_VEH_GUN_TRIGGER"),
    Control::named("INPUT_VEH_HORN"),
    Control::named("INPUT_VEH_HEADLIGHT"),
    Control::named("INPUT_VEH_DUCK"),
    Control::named("INPUT_VEH_LOOK_BEHIND"),
    Control::named("INPUT_VEH_INDICATOR_LEFT"),
    Control::named("INPUT_VEH_INDICATOR_RIGHT"),
    Control::named("INPUT_VEH_MOVE_LR"),
    Control::named("INPUT_VEH_MOVE_UD"),
    Control::named("INPUT_VEH_MOVE_UP_ONLY"),
    Control::named("INPUT_VEH_MOVE_DOWN_ONLY"),
    Control::named("INPUT_VEH_MOVE_LEFT_ONLY"),
    Control::named("INPUT_VEH_MOVE_RIGHT_ONLY"),
    Control::named("INPUT_VEH_SELECT_NEXT_WEAPON"),
    Control::named("INPUT_VEH_SELECT_PREV_WEAPON"),
    Control::named("INPUT_VEH_NEXT_RADIO"),
    Control::named("INPUT_VEH_PREV_RADIO"),
    Control::named("INPUT_VEH_RADIO_WHEEL"),
    Control::named("INPUT_VEH_PUSHBIKE_PEDAL"),
    Control::named("INPUT_VEH_PUSHBIKE_SPRINT"),
    Control::named("INPUT_VEH_PUSHBIKE_FRONT_BRAKE"),
    Control::named("INPUT_FRONTEND_UP"),
    Control::named("INPUT_FRONTEND_DOWN"),
    Control::named("INPUT_FRONTEND_LEFT"),
    Control::named("INPUT_FRONTEND_RIGHT"),
    Control::named("INPUT_FRONTEND_ACCEPT"),
    Control::named("INPUT_FRONTEND_CANCEL"),
    Control::named("INPUT_FRONTEND_X"),
    Control::named("INPUT_FRONTEND_Y"),
    Control::named("INPUT_FRONTEND_LB"),
    Control::named("INPUT_FRONTEND_RB"),
    Control::named("INPUT_FRONTEND_PAUSE"),
    Control::named("INPUT_FRONTEND_PAUSE_ALTERNATE"),
    Control::named("INPUT_GAME_MENU_UP"),
    Control::named("INPUT_GAME_MENU_DOWN"),
    Control::named("INPUT_GAME_MENU_LEFT"),
    Control::named("INPUT_GAME_MENU_RIGHT"),
    Control::named("INPUT_SCRIPT_PAD_UP"),
    Control::named("INPUT_SCRIPT_PAD_DOWN"),
    Control::named("INPUT_SCRIPT_PAD_LEFT"),
    Control::named("INPUT_SCRIPT_PAD_RIGHT"),
    Control::named("INPUT_SCRIPT_RDOWN"),
    Control::named("INPUT_SCRIPT_RRIGHT"),
    Control::named("INPUT_SCRIPT_RLEFT"),
    Control::named("INPUT_SCRIPT_RUP"),
    Control::named("INPUT_SCRIPT_LB"),
    Control::named("INPUT_SCRIPT_RB"),
    Control::named("INPUT_SCRIPT_LT"),
    Control::named("INPUT_SCRIPT_RT"),
    Control::named("INPUT_SCRIPT_LS"),
    Control::named("INPUT_SCRIPT_RS"),
];

/// Kept from the game while the menu takes typed text (with every action on the same inputs):
/// moving, looking, and the buttons the keyboard's letters stand for.
const TYPING_BLOCKED: [Control; 20] = [
    Control::named("INPUT_MOVE_LR"),
    Control::named("INPUT_MOVE_UD"),
    Control::named("INPUT_JUMP"),
    Control::named("INPUT_SPRINT"),
    Control::named("INPUT_ATTACK"),
    Control::named("INPUT_AIM"),
    Control::named("INPUT_RELOAD"),
    Control::named("INPUT_DUCK"),
    Control::named("INPUT_COVER"),
    Control::named("INPUT_ENTER"),
    Control::named("INPUT_CONTEXT"),
    Control::named("INPUT_PHONE"),
    Control::named("INPUT_VEH_ACCELERATE"),
    Control::named("INPUT_VEH_BRAKE"),
    Control::named("INPUT_VEH_EXIT"),
    Control::named("INPUT_VEH_HANDBRAKE"),
    Control::named("INPUT_VEH_HORN"),
    Control::named("INPUT_SELECT_NEXT_WEAPON"),
    Control::named("INPUT_SELECT_PREV_WEAPON"),
    Control::named("INPUT_FRONTEND_PAUSE"),
];

/// Kept from the game while the menu is open (with every action on the same inputs): the D-pad,
/// A, B and the shoulder buttons. Sticks and triggers stay with the game.
const PAD_BLOCKED: [Control; 16] = [
    Control::named("INPUT_FRONTEND_UP"),
    Control::named("INPUT_FRONTEND_DOWN"),
    Control::named("INPUT_FRONTEND_LEFT"),
    Control::named("INPUT_FRONTEND_RIGHT"),
    Control::named("INPUT_FRONTEND_ACCEPT"),
    Control::named("INPUT_FRONTEND_CANCEL"),
    Control::named("INPUT_FRONTEND_LB"),
    Control::named("INPUT_FRONTEND_RB"),
    Control::named("INPUT_SCRIPT_PAD_UP"),
    Control::named("INPUT_SCRIPT_PAD_DOWN"),
    Control::named("INPUT_SCRIPT_PAD_LEFT"),
    Control::named("INPUT_SCRIPT_PAD_RIGHT"),
    Control::named("INPUT_SCRIPT_RDOWN"),
    Control::named("INPUT_SCRIPT_RRIGHT"),
    Control::named("INPUT_PHONE"),
    Control::named("INPUT_JUMP"),
];

/// The page bar's text while the mouse is on the menu: clicking the bar goes back (on the first
/// page: closes the menu).
fn back_title(title: &str, first: bool) -> String {
    let page = if title.is_empty() || title == "Z-ROX" { crate::lang::tr("Main menu") } else { title };
    alloc::format!("< {} \u{b7} {page}", crate::lang::tr(if first { "Close" } else { "Back" }))
}

/// What a key means in the menu. With Ctrl held, W S A D, Q and E are the arrows' stand-ins, for
/// keyboards without arrow keys: up, down, back, select, ten rows up, ten rows down. (Plain letters
/// can't be: they are the search.)
fn menu_input(key: Key, shift: bool, ctrl: bool, alt: bool) -> Option<Input> {
    if ctrl && !alt {
        match key.vk() {
            b'W' => return Some(Input::Up),
            b'S' => return Some(Input::Down),
            b'A' => return Some(Input::Back),
            b'D' => return Some(Input::Select),
            b'Q' => return Some(Input::PageUp),
            b'E' => return Some(Input::PageDown),
            _ => {}
        }
    }
    Input::from_key(key, shift)
}

/// The menu buttons held now. A button whose keyboard stand-in key is down is left out: with no
/// controller connected the keyboard is a pad too, and the menu already reads those keys.
fn pad_buttons(table: &impl KeyState) -> u8 {
    let mut held = 0;
    for (bit, controls) in PAD_CONTROLS {
        if controls.iter().any(|&c| crate::controls::held_raw(c)) {
            held |= bit;
        }
    }
    // While the input gate keeps the controller from the game, the controls above read nothing:
    // the gate kept what the game's pad update saw.
    if let Some(raw) = crate::input_gate::buttons() {
        held |= host_pad::menu_bits(raw);
    }
    let typed = [
        (PAD_UP, table.is_down(Key::Up)),
        (PAD_DOWN, table.is_down(Key::Down)),
        (PAD_LEFT, table.is_down(Key::Left)),
        (PAD_RIGHT, table.is_down(Key::Right)),
        (PAD_A, table.is_down(Key::Enter)),
        (PAD_B, table.is_down(Key::Backspace) || table.is_down(Key::Escape)),
    ];
    for (bit, down) in typed {
        if down {
            held &= !bit;
        }
    }
    held
}

/// The page a runtime shares for the menu (our Z-ROX builds): the host pads' buttons, read
/// before the game gets them, and a flag that makes the host hold the menu's buttons back from
/// the game while the menu is open. From version 2 the host also counts presses of a button of
/// its own that opens and closes the menu (ours: the Xbox button).
mod pad_share {
    use core::sync::atomic::{AtomicU32, AtomicUsize, Ordering};

    const ADDRESS: usize = 0x5A52_4F58_0000;
    const MAGIC: u32 = 0x5A52_4F58;
    const VERSION: usize = 4;
    const BUTTONS: usize = 8;
    const MENU_OPEN: usize = 12;
    const HEARTBEAT: usize = 16;
    const TOGGLES: usize = 20;
    /// C3OVERLAP (version 5): the menu's left and right edge in the UI's pixels (0, 0 while it
    /// is not open) and the UI's size, written by the menu.
    const MENU_LEFT_AT: usize = 40;
    const MENU_RIGHT_AT: usize = 44;
    const UI_WIDTH_AT: usize = 48;
    const UI_HEIGHT_AT: usize = 52;
    /// Ours (version 6): the keys and mouse buttons the host's own key map takes, for the Key
    /// bindings page's clash check: a sequence number (odd while the host writes), the text's
    /// length, and the text from `KEYS_AT` to the page's end: one `<vk, 2 hex digits> <what it
    /// does>` line per key.
    const KEYS_SEQ_AT: usize = 56;
    const KEYS_LEN_AT: usize = 60;
    const KEYS_AT: usize = 64;
    const PAGE_BYTES: usize = 4096;
    /// C3MENU3 (version 8), after the text's end: the key that opens the menu (ours to write), the key the host asks
    /// for and how often it asked, the last ask taken (ours), and whether the host's own menu has the keyboard. A key's
    /// word has its top bit set once it is written.
    const MENU_KEY_AT: usize = 4076;
    const ASKED_KEY_AT: usize = 4080;
    const ASKED_AT: usize = 4084;
    const TAKEN_AT: usize = 4088;
    const AWAY_AT: usize = 4092;
    const WRITTEN: u32 = 0x8000_0000;
    /// Version 3: where the host's stats panel covers the picture from its upper left corner: its
    /// right edge (core 3: with the gap it keeps) and bottom edge in 1/10000ths of the
    /// picture's width and height; 0 while it covers none; the bottom edge written last.
    const PANEL_RIGHT_AT: usize = 24;
    const PANEL_BOTTOM_AT: usize = 28;
    /// 0: not looked for yet, 1: present, else the time (ms, +2) of the last look that missed.
    static STATE: AtomicUsize = AtomicUsize::new(0);

    fn word(page: usize, offset: usize) -> &'static AtomicU32 {
        // SAFETY: `page` is the committed, read-write page checked in `page`, which the host
        // keeps for the life of the process.
        unsafe { &*((page + offset) as *const AtomicU32) }
    }

    /// The page, when the host made one (looked for again every 5 s while it isn't there).
    pub fn page(now: u64) -> Option<usize> {
        match STATE.load(Ordering::Relaxed) {
            1 => return Some(ADDRESS),
            0 => {}
            missed if (now as usize) < missed - 2 + 5000 => return None,
            _ => {}
        }
        let found = zrox_rt::sys::query(ADDRESS).is_some_and(|r| r.writable() && r.base == ADDRESS)
            && word(ADDRESS, 0).load(Ordering::Acquire) == MAGIC;
        if found {
            crate::log!("pad: the host shares the controller with the menu");
        }
        STATE.store(if found { 1 } else { now as usize + 2 }, Ordering::Relaxed);
        found.then_some(ADDRESS)
    }

    /// The menu buttons held on the host's pads (GameInput bits to the menu's).
    pub fn menu_buttons(page: usize) -> u8 {
        let b = word(page, BUTTONS).load(Ordering::Acquire);
        let map = [
            (0x40, super::PAD_UP),
            (0x80, super::PAD_DOWN),
            (0x100, super::PAD_LEFT),
            (0x200, super::PAD_RIGHT),
            (0x4, super::PAD_A),
            (0x8, super::PAD_B),
            (0x400, super::PAD_LB),
            (0x800, super::PAD_RB),
        ];
        map.iter().filter(|(bit, _)| b & bit != 0).fold(0, |all, (_, m)| all | m)
    }

    /// Every button held on the host's pads, as XInput bits (GameInput gamepad bits to XInput's).
    pub fn xinput_bits(page: usize) -> u16 {
        let b = word(page, BUTTONS).load(Ordering::Acquire);
        xinput_of(b)
    }

    /// GameInput gamepad bits to XInput bits.
    pub fn xinput_of(b: u32) -> u16 {
        const MAP: [(u32, u16); 14] = [
            (0x1, 0x0010), (0x2, 0x0020), (0x4, 0x1000), (0x8, 0x2000), (0x10, 0x4000), (0x20, 0x8000),
            (0x40, 0x0001), (0x80, 0x0002), (0x100, 0x0004), (0x200, 0x0008), (0x400, 0x0100), (0x800, 0x0200),
            (0x1000, 0x0040), (0x2000, 0x0080),
        ];
        MAP.iter().filter(|(g, _)| b & g != 0).fold(0, |all, (_, x)| all | x)
    }

    /// Tells the host whether the menu is open, with a heartbeat so a gone menu ends the hold.
    pub fn set_open(page: usize, open: bool) {
        word(page, MENU_OPEN).store(open as u32, Ordering::Release);
        word(page, HEARTBEAT).fetch_add(1, Ordering::AcqRel);
    }

    /// C3OVERLAP: where the menu is drawn (left and right edge and the UI's size, in the UI's
    /// pixels; `None` while it is not open), for a host whose page has room for it (version 5).
    pub fn set_menu_span(page: usize, span: Option<((u32, u32), (u32, u32))>) {
        if word(page, VERSION).load(Ordering::Acquire) < 5 {
            return;
        }
        let ((left, right), (w, h)) = span.unwrap_or_default();
        word(page, UI_WIDTH_AT).store(w, Ordering::Relaxed);
        word(page, UI_HEIGHT_AT).store(h, Ordering::Relaxed);
        word(page, MENU_LEFT_AT).store(left, Ordering::Relaxed);
        // Last: a host that reads the right edge reads the rest with it.
        word(page, MENU_RIGHT_AT).store(right, Ordering::Release);
    }

    /// C3MENU3 (version 7): the block after the page in which a host that draws the menu itself takes what
    /// stands on it (`None` from an older host). Whether all of it is mapped is asked once: a query is slow.
    pub fn view_block(page: usize) -> Option<crate::host_view::Block> {
        static THERE: AtomicUsize = AtomicUsize::new(0);
        let there = match THERE.load(Ordering::Relaxed) {
            0 => {
                let size = zrox_rt::sys::query(page).filter(|r| r.writable()).map_or(0, |r| r.size);
                let there = crate::host_view::there(word(page, VERSION).load(Ordering::Acquire), size);
                THERE.store(1 + usize::from(there), Ordering::Relaxed);
                there
            }
            known => known == 2,
        };
        // SAFETY: just asked: committed, writable, and the host keeps it for the life of the process.
        there.then(|| unsafe { crate::host_view::Block::new(page + crate::host_view::AT) })
    }

    /// C3MENU3 (version 8): the page also has the key that opens the menu, which the host may change, and says
    /// whether the host's own menu has the keyboard.
    pub fn keys_too(page: usize) -> bool {
        word(page, VERSION).load(Ordering::Acquire) >= 8
    }

    /// The key the host asks for and the number of that ask, until it is [`took_key`].
    pub fn asked_key(page: usize) -> Option<(u32, u32)> {
        let count = word(page, ASKED_AT).load(Ordering::Acquire);
        (count != word(page, TAKEN_AT).load(Ordering::Acquire))
            .then(|| (count, word(page, ASKED_KEY_AT).load(Ordering::Acquire) & !WRITTEN))
    }

    pub fn took_key(page: usize, count: u32) {
        word(page, TAKEN_AT).store(count, Ordering::Release);
    }

    /// The key that opens the menu now ([`zrox_rt::keys::Chord::word`]; 0: none).
    pub fn say_key(page: usize, key: u32) {
        word(page, MENU_KEY_AT).store(key | WRITTEN, Ordering::Release);
    }

    /// Whether the keyboard and the mouse are a menu's of the host's.
    pub fn away(page: usize) -> bool {
        word(page, AWAY_AT).load(Ordering::Acquire) != 0
    }

    /// How many times the host's own menu button was pressed so far, from a host that has one
    /// (page version 2 and later).
    pub fn host_presses(page: usize) -> Option<u32> {
        (word(page, VERSION).load(Ordering::Acquire) >= 2).then(|| word(page, TOGGLES).load(Ordering::Acquire))
    }

    /// Ours: the keys the host's key map takes and what each does there (page version 6; empty
    /// from an older host, or while the host is writing them).
    pub fn host_keys(page: usize) -> alloc::vec::Vec<(u32, alloc::string::String)> {
        if word(page, VERSION).load(Ordering::Acquire) < 6 {
            return alloc::vec::Vec::new();
        }
        let seq = word(page, KEYS_SEQ_AT).load(Ordering::Acquire);
        let len = (word(page, KEYS_LEN_AT).load(Ordering::Acquire) as usize).min(PAGE_BYTES - KEYS_AT);
        if seq & 1 == 1 {
            return alloc::vec::Vec::new();
        }
        let mut text = alloc::vec![0u8; len];
        for (i, b) in text.iter_mut().enumerate() {
            // SAFETY: inside the page `page` checks (KEYS_AT + len <= 4096); bytes the host writes
            // as atomics.
            *b = unsafe { &*((page + KEYS_AT + i) as *const core::sync::atomic::AtomicU8) }.load(Ordering::Relaxed);
        }
        if word(page, KEYS_SEQ_AT).load(Ordering::Acquire) != seq {
            return alloc::vec::Vec::new();
        }
        parse_host_keys(&text)
    }

    /// C3OVERLAP: the host's stats panel's right edge in 1/10000ths of the picture's width
    /// (page version 3; `None` from an older host or while no panel covers the picture).
    pub fn host_panel(page: usize) -> Option<u32> {
        if word(page, VERSION).load(Ordering::Acquire) < 3 {
            return None;
        }
        let bottom = word(page, PANEL_BOTTOM_AT).load(Ordering::Acquire);
        let right = word(page, PANEL_RIGHT_AT).load(Ordering::Relaxed);
        (right > 0 && bottom > 0).then_some(right)
    }

    /// The host's key lines (`<vk hex> <what>`), lines that don't read left out.
    pub fn parse_host_keys(text: &[u8]) -> alloc::vec::Vec<(u32, alloc::string::String)> {
        alloc::string::String::from_utf8_lossy(text)
            .lines()
            .filter_map(|l| {
                let (vk, what) = l.split_once(' ')?;
                let vk = u32::from_str_radix(vk, 16).ok().filter(|v| *v > 0 && *v < 256)?;
                let what = what.trim();
                (!what.is_empty()).then(|| (vk, alloc::string::String::from(what)))
            })
            .collect()
    }
}

/// Ours: what the host's own key map does with virtual key `vk` (a key or mouse button), when the
/// host shares it (core 3's F10 key map: page version 6); `None` when it takes none or says nothing.
pub fn host_key_use(vk: u32) -> Option<String> {
    let page = pad_share::page(sys::now_ms())?;
    pad_share::host_keys(page).into_iter().find(|(k, _)| *k == vk).map(|(_, what)| what)
}

/// Edges and repeats of the controller's menu buttons.
#[derive(Default)]
struct PadMenu {
    prev: u8,
    repeat_at: u64,
    /// Whether the blocking was logged since the menu opened.
    blocking: bool,
    /// The host's count of its menu button's presses at the last look.
    host_seen: Option<u32>,
}

impl PadMenu {
    /// Whether the host's menu button was pressed an odd number of times since the last look
    /// (an even number opens and closes again). The first look only takes the count: presses
    /// from before the mod ran don't open the menu.
    fn host_toggle(&mut self, presses: Option<u32>) -> bool {
        let Some(now) = presses else { return false };
        self.host_seen.replace(now).is_some_and(|before| now.wrapping_sub(before) % 2 == 1)
    }

    /// Whether RB + D-pad left was just pressed (open or close), and the menu keys the buttons
    /// mean while the menu is open (holding up or down repeats).
    fn poll(&mut self, held: u8, now: u64, open: bool) -> (bool, Vec<Key>) {
        let down = held & !self.prev;
        self.prev = held;
        let toggle = held & PAD_RB != 0 && down & PAD_LEFT != 0;
        let mut keys = Vec::new();
        if !open || toggle {
            return (toggle, keys);
        }
        let vertical = PAD_UP | PAD_DOWN;
        if down & vertical != 0 {
            keys.push(if down & PAD_UP != 0 { Key::Up } else { Key::Down });
            self.repeat_at = now + crate::navmerge::repeat_delay_ms();
        } else if held & vertical != 0 && now >= self.repeat_at {
            keys.push(if held & PAD_UP != 0 { Key::Up } else { Key::Down });
            self.repeat_at = now + 65;
        }
        if down & PAD_A != 0 {
            keys.push(Key::Enter);
        }
        if down & PAD_B != 0 {
            keys.push(Key::Escape);
        }
        if down & PAD_LB != 0 {
            keys.push(Key::PageUp);
        }
        if down & PAD_RB != 0 && held & PAD_LEFT == 0 {
            keys.push(Key::PageDown);
        }
        // D-pad right starts a search (F3 means the same in the menu).
        if down & PAD_RIGHT != 0 {
            keys.push(Key::F3);
        }
        (toggle, keys)
    }
}

/// The menu of a mod that registered none, made when it first asks for text.
struct NoMenu;

impl MenuHandler for NoMenu {
    fn open(&mut self, _: &Game<'_>) -> crate::Result<crate::menu::Page> {
        Err(Error::NotFound)
    }
    fn event(&mut self, _: &Game<'_>, _: &mut Menu, _: Event) -> crate::Result<()> {
        Ok(())
    }
}

impl MenuRuntime {
    fn new(index: usize, handler: Box<dyn MenuHandler>) -> Self {
        Self {
            index,
            handler,
            menu: Menu::new(),
            pad_caught: None,
            pad_combo: 0,
            catch_armed: false,
            mods: (false, false),
            presses: KeyPresses::new(),
            nav: crate::navmerge::NavMerge::new(),
            queued: Vec::new(),
            movie: None,
            host: Default::default(),
            prompt: None,
            failed: false,
            shown: None,
            pad: PadMenu::default(),
            slash: mouse_menu::Edge::default(),
            search_at: 0,
        }
    }

    /// Brings what is on screen up to date with the menu: the host draws it if it can, else the movie.
    fn render(&mut self, now: u64) {
        if self.render_by_host(now) {
            return;
        }
        crate::menu::set_visible_rows(crate::menu::VISIBLE_ROWS);
        self.render_by_movie(self.menu.view());
    }

    /// C3MENU3: gives a host that draws the menu what stands on it; whether one did (host_view.rs).
    fn render_by_host(&mut self, now: u64) -> bool {
        let open = self.menu.is_open();
        // A closed menu looks for nothing. The page is one, so a second mod's menu keeps its movie.
        let block = if (open || self.host.shows()) && link::slot().0 == 0 {
            pad_share::page(now).and_then(pad_share::view_block)
        } else {
            None
        };
        let script = crate::lang::LANGS[crate::lang::current()].script;
        let silent = self.host.silent();
        let Some(block) = block.filter(|b| open && self.host.takes(*b, script, now)) else {
            if self.host.shows() {
                crate::log!("menu: {}", if open { "the movie draws it from here on" } else { "closed, the host takes it away" });
            }
            if self.host.silent() && !silent {
                crate::log!("menu: the host that draws it gave no answer");
            }
            self.host.end(block, open, sys::now_us);
            return false;
        };
        // The movie had it (the language was one the host lacks): off the screen, back at its home.
        if self.shown.is_some() {
            self.render_by_movie(None);
        }
        // What the host has letters for needs none of the movie's.
        for (l, lang) in crate::lang::LANGS.iter().enumerate() {
            if block.has(lang.script) {
                crate::lang::set_drawable(l, true);
            }
        }
        crate::menu::set_visible_rows(block.rows());
        let Some(mut view) = self.menu.view() else { return true };
        crate::lang::translate_view(&mut view);
        let mut note = toast_now(now);
        if let Some(t) = &mut note {
            crate::lang::tr_string(t);
        }
        let around = crate::host_view::Around { prompt: self.prompt.is_some(), mouse: mouse_menu::active(), first: self.menu.depth() <= 1, note };
        if !self.host.shows() {
            crate::log!("menu: drawn by the host, {} rows at once", block.rows());
        }
        self.host.show(block, crate::host_view::Said::of(&view, &around, block), now, sys::now_us);
        true
    }

    /// Brings the movie up to date with `view` (`None`: the menu is closed).
    fn render_by_movie(&mut self, mut view: Option<View>) {
        // The player's language: the English texts as they are drawn (lang.rs); cached while the view stays.
        if let Some(v) = &mut view {
            crate::lang::translate_view(v);
        }
        // With the mouse on the menu, the page bar is a button: it says so.
        if let Some(v) = &mut view {
            // A text prompt is not a search: its title with the typed text, and no search field.
            if self.prompt.is_some() {
                if let Some(text) = v.search.take() {
                    v.title = alloc::format!("{}: {text}_", v.title);
                }
            }
            if mouse_menu::active() {
                v.title = back_title(&v.title, self.menu.depth() <= 1);
            }
            // A message of the mod goes under the menu, above the row's description.
            if let Some(mut t) = toast_now(sys::now_ms()) {
                crate::lang::tr_string(&mut t);
                v.description = with_toast(&t, &v.description);
            }
        }
        // Round 10: the words the movie would write itself, in the player's language.
        if let Some(v) = &mut view {
            movie_words(v);
        }
        // Hindi as the cluster glyphs lang_font made (any language: the Language page names Hindi).
        if let Some(v) = &mut view {
            crate::lang::for_movie(v);
        }
        if view == self.shown || self.failed {
            // C3OVERLAP: the host's panel can come, go or change while the view stays.
            if let (false, Some(movie)) = (self.failed, &self.movie) {
                clear_panel(movie, &view);
            }
            return;
        }
        if view.is_some() && self.movie.is_none() {
            // SAFETY: on the home thread, inside the hook.
            // Each linked mod has its own scene and movie name.
            let (slot, count) = link::slot();
            let name = if count > 1 { alloc::format!("zrox_menu_{slot}") } else { "zrox_menu".into() };
            // The built movie with the letters of every language added from the system's fonts (made once).
            match unsafe { ui::Movie::create(crate::lang_font::menu_movie(MENU_MOVIE), &name, slot) } {
                Ok(m) => {
                    crate::log!("menu: movie loaded");
                    self.movie = Some(m);
                }
                Err(e) => {
                    crate::log!("menu: can't be shown: {e}");
                    self.failed = true;
                    // An invisible menu would still take the keyboard: close it.
                    self.menu.close();
                    return;
                }
            }
        }
        let Some(movie) = &mut self.movie else { return };
        if view.is_some() && !movie.on_screen() {
            if !movie.ready() {
                return; // the game runs the movie's first frame first: try again next call
            }
            match movie.show() {
                Ok(()) => crate::log!("menu: on screen"),
                Err(e) => {
                    crate::log!("menu: can't be shown: {e}");
                    self.failed = true;
                    self.menu.close();
                    return;
                }
            }
        }
        let done = match &view {
            Some(v) => {
                let counter = alloc::format!("{}/{}", v.position, v.count);
                let rows = encode_rows(&v.rows);
                let highlighted = v.highlighted.map_or(-1, |h| h as i32);
                movie.invoke(
                    "root.zrox_set",
                    &[
                        ui::Arg::Str(&v.title),
                        v.search.as_deref().map_or(ui::Arg::Null, ui::Arg::Str),
                        ui::Arg::Str(&counter),
                        ui::Arg::Str(&rows),
                        ui::Arg::Int(highlighted),
                        ui::Arg::Str(&v.description),
                    ],
                )
            }
            None => movie.invoke("root.zrox_hide", &[]),
        };
        match done {
            // Not ready yet (the game runs the movie's first frame first): try again next call.
            None => {}
            Some(ok) => {
                if view.is_none() {
                    // Closed: the movie leaves the game's draw list (it stays loaded; opening
                    // registers it again). A full-screen component of ours left on top while the
                    // menu is closed is the first suspect for the wide scope crosshair.
                    movie.hide();
                    crate::log!("menu: closed, the movie is off the game's draw list");
                }
                // Round 7 (item 41): a centred page (the in-game Settings) moves the movie's root so the panel is in
                // the middle of the screen; it goes back to exactly where it was when the page leaves or the menu
                // closes.
                let want = view.as_ref().is_some_and(|v| v.centred);
                let was = self.shown.as_ref().is_some_and(|v| v.centred);
                if ok && want != was {
                    centre_panel(movie, want);
                }
                if !ok {
                    crate::log!("menu: the movie didn't take the update");
                } else if self.shown.is_none() && view.is_some() {
                    match ui::ui_size() {
                        Some((w, h)) => crate::log!("menu: shown (the game's UI is {w} x {h})"),
                        None => crate::log!("menu: shown"),
                    }
                }
                self.shown = view;
                if ok {
                    clear_panel(movie, &self.shown);
                }
            }
        }
    }
}

/// Where the movie's root was before a centred page moved it (`None`: not moved).
static ROOT_HOME: crate::host::Mutex<Option<(f64, f64)>> = crate::host::Mutex::new(None);
/// The menu panel's middle as a share of the UI's width and height when it is at the left (seen in pictures at a
/// 3840 x 2160 UI: the panel spans about 2 % to 20 % of the width and 3 % to 47 % of the height). The movie's root is
/// moved in the UI's own pixels (round 7: an offset in 1920-wide stage pixels moved it only half way).
const PANEL_MIDDLE: (f64, f64) = (0.109, 0.25);

fn num_of(o: ui::Out) -> Option<f64> {
    match o {
        ui::Out::Num(v) => Some(v),
        ui::Out::Int(v) => Some(v as f64),
        ui::Out::UInt(v) => Some(v as f64),
        _ => None,
    }
}

/// Moves the menu movie's root by the offset that puts the panel in the middle (`centred`), or back to where it was.
fn centre_panel(movie: &ui::Movie, centred: bool) {
    let mut home = ROOT_HOME.lock();
    if centred {
        if home.is_none() {
            let (Some(x), Some(y)) = (movie.get("root.x").ok().and_then(num_of), movie.get("root.y").ok().and_then(num_of)) else {
                crate::log!("menu: the panel can't be centred (the movie's position was not read): it stays at the left");
                return;
            };
            *home = Some((x, y));
        }
        let (x, y) = home.unwrap_or((0.0, 0.0));
        let (w, h) = ui::ui_size().map_or((1920.0, 1080.0), |(w, h)| (w as f64, h as f64));
        let to = (x + (0.5 - PANEL_MIDDLE.0) * w, y + (0.5 - PANEL_MIDDLE.1) * h);
        let done = movie.set("root.x", ui::Arg::Num(to.0)).is_ok() && movie.set("root.y", ui::Arg::Num(to.1)).is_ok();
        *ROOT_SHIFT.lock() = done.then_some((to.0 - x, to.1 - y));
        crate::log!("menu: panel centred ({done}): root from ({x}, {y}) to ({}, {})", to.0, to.1);
    } else if let Some((x, y)) = home.take() {
        let done = movie.set("root.x", ui::Arg::Num(x)).is_ok() && movie.set("root.y", ui::Arg::Num(y)).is_ok();
        *ROOT_SHIFT.lock() = None;
        crate::log!("menu: panel back at the left ({done}): root at ({x}, {y})");
    }
}

/// C3OVERLAP: the menu's left and right edge in the UI's pixels, where it is drawn now (Menu.hx:
/// the panel from x 72, 460 wide at scale 1.5; a movie's stage pixel is a UI pixel, `mouse_menu`), moved
/// with the root while a page is centred ([`centre_panel`]); and the UI's size. `None` before the
/// game says its UI's size.
fn menu_span() -> Option<((u32, u32), (u32, u32))> {
    // C3MENU3: the host drew it and says where, in pixels of its picture.
    if let Some(places) = crate::host_view::drawn() {
        return places.map(|p| ((p.panel[0], p.panel[2]), p.picture));
    }
    let (w, h) = ui::ui_size()?;
    // The clearance the menu takes from the host's panel counts before the root is moved, so the
    // host never sees the menu over its panel and moves the panel for a frame.
    let shift = (*ROOT_SHIFT.lock()).map_or(0.0, |(dx, _)| dx).max(panel_clearance());
    let left = (MENU_X + shift).max(0.0);
    let right = (MENU_X + MENU_W + shift).max(left);
    Some(((left as u32, (right + 0.5) as u32), (w as u32, h as u32)))
}

/// The menu panel's left edge and width on the movie's stage (Menu.hx: `X` 72, `W` 460 at `SCALE` 1.5).
const MENU_X: f64 = 72.0;
const MENU_W: f64 = 460.0 * 1.5;
/// How far [`centre_panel`] moved the root from its home (`None`: not moved).
static ROOT_SHIFT: crate::host::Mutex<Option<(f64, f64)>> = crate::host::Mutex::new(None);

/// How far the menu movie's root is moved from its home now, in the UI's pixels (the mouse's hit
/// tests take a point back by it).
pub(crate) fn root_shift() -> (f32, f32) {
    (*ROOT_SHIFT.lock()).map_or((0.0, 0.0), |(dx, dy)| (dx as f32, dy as f32))
}

/// C3OVERLAP (the user, 2026-12-06: "the trainer should be to the right of the f3 menu"): how
/// far right of its home the menu goes to clear the host's stats panel, in the UI's pixels: the
/// panel's right edge (page version 3, with the gap the host keeps) on the UI, past the menu's left
/// edge. 0 with no panel shown, no such host, or no UI size yet.
fn panel_clearance() -> f64 {
    let Some(page) = pad_share::page(sys::now_ms()) else { return 0.0 };
    let Some(right) = pad_share::host_panel(page) else { return 0.0 };
    let Some((w, _)) = ui::ui_size() else { return 0.0 };
    clearance(right, w as f64)
}

/// [`panel_clearance`] for the host's panel's right edge (`right`, 1/10000ths of the picture's
/// width) and a UI `ui_w` wide; a pixel more, for the host's rounding.
fn clearance(right: u32, ui_w: f64) -> f64 {
    if right == 0 {
        return 0.0;
    }
    let v = (f64::from(right.min(10_000)) * ui_w / 10_000.0 + 1.0 - MENU_X).max(0.0);
    // Up to the next whole pixel by hand: `f64::ceil` is not in core (no libm in the freestanding image).
    let whole = v as u64 as f64;
    if v > whole { whole + 1.0 } else { whole }
}

/// C3OVERLAP: moves the menu's root right of the host's panel while a page at the left is open
/// (a centred page has [`centre_panel`]'s own move), and back home when it closes or the panel goes.
fn clear_panel(movie: &ui::Movie, view: &Option<View>) {
    if view.as_ref().is_some_and(|v| v.centred) {
        return;
    }
    let dx = if view.is_some() && movie.on_screen() { panel_clearance() } else { 0.0 };
    let now = (*ROOT_SHIFT.lock()).map_or(0.0, |(dx, _)| dx);
    if (dx - now).abs() < 0.5 {
        return;
    }
    let mut home = ROOT_HOME.lock();
    if dx > 0.0 {
        if home.is_none() {
            let (Some(x), Some(y)) = (movie.get("root.x").ok().and_then(num_of), movie.get("root.y").ok().and_then(num_of)) else {
                return;
            };
            *home = Some((x, y));
        }
        let (x, y) = home.unwrap_or((0.0, 0.0));
        let done = movie.set("root.x", ui::Arg::Num(x + dx)).is_ok() && movie.set("root.y", ui::Arg::Num(y)).is_ok();
        *ROOT_SHIFT.lock() = done.then_some((dx, 0.0));
        crate::log!("menu: right of the host's panel ({done}): root x {x} + {dx}");
    } else if let Some((x, y)) = home.take() {
        let done = movie.set("root.x", ui::Arg::Num(x)).is_ok() && movie.set("root.y", ui::Arg::Num(y)).is_ok();
        *ROOT_SHIFT.lock() = None;
        crate::log!("menu: back at its home ({done}): root at ({x}, {y})");
    }
}

/// Whether the menu movie's root is moved now (for the unload self-check: it must not be).
pub(crate) fn panel_moved() -> bool {
    ROOT_HOME.lock().is_some()
}

/// The words the menu movie writes itself ("SEARCH:", "ON" / "OFF", "No matches"), through the language
/// (round 10; the movie's code cannot be rebuilt here, so they are fed to it). The search bar goes into the page
/// bar's text, which the movie writes in capitals exactly as it wrote "SEARCH: ..._" itself. The switch words
/// are fed as rows only when the language has words of its own for them (the glossary keeps ON / OFF English):
/// fed, they are drawn without the movie's green; in English nothing changes. The empty list's line is in the
/// movie itself in the language the menu started in (`lang_font`), grey as ever; only after a change of
/// language in the game is it fed as a row (without the grey) until the next start.
fn movie_words(v: &mut View) {
    let none = crate::lang_font::no_matches_in_movie();
    movie_words_with(v, crate::lang::tr("Search"), crate::lang::tr("ON"), crate::lang::tr("OFF"), crate::lang::tr(crate::lang_font::NO_MATCHES), &none);
}

/// `none`: the empty list's line in the shown language; `in_movie`: the one the movie writes itself.
fn movie_words_with(v: &mut View, search: &str, on: &str, off: &str, none: &str, in_movie: &str) {
    if let Some(text) = v.search.take() {
        v.title = alloc::format!("{search}: {text}_");
    }
    if on != "ON" || off != "OFF" {
        for r in &mut v.rows {
            if let RowKind::Toggle(now) = r.kind {
                r.kind = RowKind::Action;
                r.detail = String::from(if now { on } else { off });
            }
        }
    }
    if v.rows.is_empty() && none != in_movie {
        v.rows.push(Row::action(none));
        v.highlighted = None;
    }
}

/// The rows as the movie takes them: one per line, `kind \t label \t detail`.
fn encode_rows(rows: &[Row]) -> String {
    let clean = |s: &str| s.replace(['\t', '\n', '\r'], " ");
    let mut out = String::new();
    for (i, r) in rows.iter().enumerate() {
        if i > 0 {
            out.push('\n');
        }
        out.push_str(match r.kind {
            RowKind::Action => "a",
            RowKind::Submenu => "s",
            RowKind::Toggle(false) => "0",
            RowKind::Toggle(true) => "1",
        });
        out.push('\t');
        out.push_str(&clean(&r.label));
        out.push('\t');
        out.push_str(&clean(&r.detail));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// C3OVERLAP: the menu goes right of the host's panel by as much as the panel reaches past
    /// its home (x 72 of the UI), on any UI over any output; not at all with no panel.
    #[test]
    fn the_menu_clears_the_hosts_panel() {
        // 3440 wide, the panel's edge with its gap at 312: 907/10000.
        assert_eq!(clearance(907, 3440.0), 242.0, "21:9, the UI the output's size");
        assert_eq!(clearance(1625, 3840.0), 553.0, "a 3840 UI: 1625/10000 of it");
        assert_eq!(clearance(300, 1920.0), 0.0, "a panel short of the menu");
        assert_eq!(clearance(0, 3440.0), 0.0, "no panel");
    }

    #[test]
    fn the_movies_own_words_go_through_the_language() {
        let view = |rows: Vec<Row>| View { title: "Weapons".into(), search: None, highlighted: Some(0), position: 1, count: rows.len(), rows, description: String::new(), centred: false };
        // English: the movie keeps writing ON / OFF and "No matches" itself (with its colours).
        let mut v = view(alloc::vec![Row::toggle("Infinite ammo", true), Row::action("Heal")]);
        let before = v.clone();
        movie_words_with(&mut v, "Search", "ON", "OFF", "No matches", "No matches");
        assert_eq!(v, before);
        assert_eq!(encode_rows(&v.rows), "1\tInfinite ammo\t\na\tHeal\t");
        // A language with its own words: fed as the row's right-hand text.
        movie_words_with(&mut v, "Suche", "AN", "AUS", "Keine Treffer", "No matches");
        assert_eq!(encode_rows(&v.rows), "a\tInfinite ammo\tAN\na\tHeal\t");
        // The empty list's line. The movie made in the shown language writes it itself, in its grey: no row.
        let mut empty = view(alloc::vec![]);
        empty.highlighted = None;
        movie_words_with(&mut empty, "Suche", "ON", "OFF", "Keine Treffer", "Keine Treffer");
        assert!(empty.rows.is_empty());
        // The language was changed in the game since the movie was made (either way): fed as a row.
        movie_words_with(&mut empty, "Suche", "AN", "AUS", "Keine Treffer", "No matches");
        assert_eq!(encode_rows(&empty.rows), "a\tKeine Treffer\t");
        assert_eq!(empty.highlighted, None);
        let mut back = view(alloc::vec![]);
        movie_words_with(&mut back, "Search", "ON", "OFF", "No matches", "Keine Treffer");
        assert_eq!(encode_rows(&back.rows), "a\tNo matches\t");
        // The search bar: the page bar's text, as the movie wrote it (it writes the bar in capitals).
        let mut s = view(alloc::vec![]);
        s.search = Some("ban".into());
        movie_words_with(&mut s, "Search", "ON", "OFF", "No matches", "No matches");
        assert_eq!((s.title.as_str(), s.search.as_deref()), ("Search: ban_", None));
        assert_eq!(s.title.to_uppercase(), "SEARCH: BAN_");
    }

    #[test]
    fn shared_pad_buttons_become_xinput_bits() {
        assert_eq!(pad_share::xinput_of(0), 0);
        assert_eq!(pad_share::xinput_of(0x10 | 0x800), 0x4000 | 0x0200, "X + RB");
        assert_eq!(pad_share::xinput_of(0x4 | 0x40 | 0x100), 0x1000 | 0x0001 | 0x0004);
        assert_eq!(pad_share::xinput_of(0xFFFF_C000), 0, "unknown bits are dropped");
    }

    #[test]
    fn frequent_steps_move_like_an_open_menu_until_their_time() {
        assert!(!moves_promptly(false, false, 0, 1000), "nothing asked: the home thread waits half a second");
        assert!(moves_promptly(true, false, 0, 1000));
        assert!(moves_promptly(false, true, 0, 1000));
        assert!(moves_promptly(false, false, 1500, 1000), "asked until 1500");
        assert!(!moves_promptly(false, false, 1500, 1500), "over");
        // A worker that is not home runs the step once the home thread was quiet for one interval.
        let mut gate = ThreadGate::new(1);
        assert_eq!(gate.admit_with_timeout(1, 100, Vec::new(), INPUT_HOME_STALE_MS).0, Admit::Run(Vec::new()));
        assert!(matches!(gate.admit_with_timeout(2, 120, Vec::new(), INPUT_HOME_STALE_MS).0, Admit::Defer { .. }));
        assert_eq!(gate.admit_with_timeout(2, 100 + INPUT_HOME_STALE_MS + 1, Vec::new(), INPUT_HOME_STALE_MS).0, Admit::Run(Vec::new()));
    }

    #[test]
    fn home_thread_runs_presses_at_once() {
        let mut g = ThreadGate::new(7);
        assert_eq!(g.admit(7, 0, vec![1, 0]), (Admit::Run(vec![1, 0]), 0));
        assert_eq!(g.admit(7, 1, vec![]), (Admit::Run(vec![]), 0));
    }

    #[test]
    fn interactive_input_moves_to_the_next_worker_without_half_second_wait() {
        let mut gate = ThreadGate::new(1);
        gate.admit(1, 100, vec![]);
        assert!(matches!(gate.admit_with_timeout(2, 110, vec![3], INPUT_HOME_STALE_MS).0, Admit::Defer { .. }));
        assert_eq!(gate.admit_with_timeout(3, 134, vec![4], INPUT_HOME_STALE_MS).0, Admit::Run(vec![3, 4]));
    }

    #[test]
    fn a_message_goes_above_the_description() {
        assert_eq!(with_toast("Saved", ""), "\u{203a} Saved");
        assert_eq!(with_toast("Saved", "What the row does."), "\u{203a} Saved\n\nWhat the row does.");
    }

    #[test]
    fn the_page_bar_names_what_a_click_on_it_does() {
        assert_eq!(back_title("Z-ROX", true), "< Close \u{b7} Main menu");
        assert_eq!(back_title("Vehicle", false), "< Back \u{b7} Vehicle");
    }

    #[test]
    fn ctrl_with_letters_moves_through_the_menu() {
        let key = |c: u8| *Key::ALL.iter().find(|k| k.vk() == c).unwrap();
        assert_eq!(menu_input(key(b'W'), false, true, false), Some(Input::Up));
        assert_eq!(menu_input(key(b'S'), false, true, false), Some(Input::Down));
        assert_eq!(menu_input(key(b'A'), false, true, false), Some(Input::Back));
        assert_eq!(menu_input(key(b'D'), false, true, false), Some(Input::Select));
        assert_eq!(menu_input(key(b'Q'), false, true, false), Some(Input::PageUp));
        assert_eq!(menu_input(key(b'E'), false, true, false), Some(Input::PageDown));
        // Without Ctrl the letters are typed; other keys keep their meaning with it.
        assert_eq!(menu_input(key(b'W'), false, false, false), Some(Input::Char('w')));
        assert_eq!(menu_input(key(b'R'), false, true, false), Some(Input::Char('r')));
        assert_eq!(menu_input(Key::Up, false, true, false), Some(Input::Up));
        assert_eq!(menu_input(Key::Backspace, false, false, false), Some(Input::Erase));
    }

    #[test]
    fn controller_navigation_is_immediate_then_repeats_without_reselecting() {
        let mut pad = PadMenu::default();
        assert_eq!(pad.poll(PAD_DOWN, 100, true).1, vec![Key::Down]);
        let first = 100 + crate::navmerge::DEFAULT_REPEAT_DELAY_MS;
        assert!(pad.poll(PAD_DOWN, first - 1, true).1.is_empty());
        assert_eq!(pad.poll(PAD_DOWN, first, true).1, vec![Key::Down]);
        assert_eq!(pad.poll(PAD_DOWN, first + 65, true).1, vec![Key::Down]);
        pad.poll(0, first + 70, true);
        assert_eq!(pad.poll(PAD_A, first + 80, true).1, vec![Key::Enter]);
        assert!(pad.poll(PAD_A, first + 480, true).1.is_empty());
    }

    #[test]
    fn dpad_right_starts_a_search_once_per_press() {
        let mut pad = PadMenu::default();
        assert_eq!(pad.poll(PAD_RIGHT, 100, true).1, vec![Key::F3]);
        assert!(pad.poll(PAD_RIGHT, 900, true).1.is_empty(), "held: no repeat");
        pad.poll(0, 950, true);
        assert_eq!(pad.poll(PAD_RIGHT, 1000, true).1, vec![Key::F3]);
        assert!(pad.poll(0, 1100, false).1.is_empty());
        assert!(pad.poll(PAD_RIGHT, 1200, false).1.is_empty(), "menu closed: nothing");
        assert_eq!(menu_input(Key::F3, false, false, false), Some(Input::StartSearch));
        assert_eq!(menu_input(Key::Slash, false, false, false), Some(Input::StartSearch));
        // D-pad right is a menu bit of its own, from the host's page and from XInput.
        assert_eq!(PAD_CONTROLS.iter().filter(|(b, _)| *b == PAD_RIGHT).count(), 1);
        assert_eq!([PAD_UP, PAD_DOWN, PAD_LEFT, PAD_A, PAD_B, PAD_LB, PAD_RB, PAD_RIGHT].iter().fold(0u8, |a, b| a | b), 0xFF);
    }

    #[test]
    fn one_caps_lock_press_from_two_sources_counts_once() {
        let mut last = 0;
        assert!(search_press(&mut last, 5000), "the key table");
        assert!(!search_press(&mut last, 5000 + 40), "the same press from the window's messages");
        assert!(!search_press(&mut last, 5000 + SEARCH_PRESS_MS - 1));
        assert!(search_press(&mut last, 5000 + SEARCH_PRESS_MS), "a second press");
        let mut fresh = 0;
        assert!(search_press(&mut fresh, 0), "at time 0 too");
        assert!(!search_press(&mut fresh, 10));
    }

    #[test]
    fn other_threads_queue_for_the_home_thread() {
        let mut g = ThreadGate::new(7);
        assert_eq!(g.admit(9, 100, vec![2]), (Admit::Defer { new_thread: true }, 0));
        assert_eq!(
            g.admit(9, 110, vec![2, 3]),
            (Admit::Defer { new_thread: false }, 0),
            "a repeat isn't queued twice"
        );
        assert_eq!(
            g.admit(7, 120, vec![3, 4]),
            (Admit::Run(vec![2, 3, 4]), 0),
            "queued first, no duplicates"
        );
        assert_eq!(g.admit(7, 130, vec![]), (Admit::Run(vec![]), 0), "the queue is emptied");
    }

    #[test]
    fn a_quiet_home_thread_hands_over() {
        let mut g = ThreadGate::new(1);
        assert_eq!(g.admit(1, 100, vec![]).0, Admit::Run(vec![]));
        assert_eq!(g.admit(2, 300, vec![5]).0, Admit::Defer { new_thread: true }, "home seen recently");
        assert_eq!(g.admit(3, 100 + HOME_STALE_MS + 1, vec![]).0, Admit::Run(vec![5]), "takes over, runs the queue");
        assert_eq!(g.moves, 1);
        assert!(matches!(g.admit(1, 700, vec![]).0, Admit::Defer { .. }), "the old home is foreign now");
    }

    #[test]
    fn stale_queued_presses_are_dropped() {
        // Only when no thread at all calls for that long (e.g. while the game loads).
        let mut g = ThreadGate::new(1);
        g.admit(1, 0, vec![]);
        g.admit(2, 0, vec![0]);
        assert_eq!(g.admit(1, QUEUED_PRESS_MAX_AGE_MS + 1, vec![1]), (Admit::Run(vec![1]), 1));
    }

    #[test]
    fn foreign_thread_logging_is_bounded() {
        let mut g = ThreadGate::new(0);
        let new: usize = (1..=20)
            .filter(|&t| g.admit(t, 0, vec![]).0 == Admit::Defer { new_thread: true })
            .count();
        assert_eq!(new, FOREIGN_THREADS_LOGGED);
    }

    #[test]
    fn the_host_button_toggles_on_odd_counts() {
        let mut pad = PadMenu::default();
        assert!(!pad.host_toggle(None), "a host without the button");
        assert!(!pad.host_toggle(Some(5)), "presses from before the mod ran");
        assert!(!pad.host_toggle(Some(5)));
        assert!(pad.host_toggle(Some(6)), "one press");
        assert!(!pad.host_toggle(Some(8)), "two presses since the last look: open and closed again");
        assert!(pad.host_toggle(Some(1)), "the count wraps");
    }

    #[test]
    fn rb_and_left_still_toggle() {
        let mut pad = PadMenu::default();
        assert_eq!(pad.poll(PAD_RB, 0, false).0, false);
        assert_eq!(pad.poll(PAD_RB | PAD_LEFT, 10, false).0, true);
    }
}
