//! C3MENU3: the F3 stats (docs/topics/ui.md "The stats"): what shows ([`toggle`], [`bench`]), what is measured
//! ([`Watch`]) and the thread that does it; `larp_ui::stats` draws.
//!
//! The title's threads only leave numbers here: a present stores its frame's time in a ring ([`frame`]) and the frame
//! line its figures of each second ([`second`]). Everything else (asking Windows and the driver, adding up, drawing) is
//! done by one thread below normal priority, four times a second while the stats show, the slow part of it once a
//! second; while they are off the thread sleeps. What is not known is not shown.

use std::collections::VecDeque;
use std::sync::atomic::{AtomicU8, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError};
use std::time::{Duration, Instant};

use larp_ui::Rect;
pub use larp_ui::stats::Mode;
use larp_ui::stats::{Bound, Figures, Line, Part, Room};

use super::{pc, sensors, ui};
use crate::hostmem;

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

// --------------------------------------------------------------------------------------------------------------------
// What shows
// --------------------------------------------------------------------------------------------------------------------

/// What the player chose, and what shows while a benchmark flies.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Choice {
    own: Mode,
    bench: Option<Mode>,
}

impl Choice {
    /// `LARP_PERF_OVERLAY`: 0, 1 (standard), or a mode by name.
    fn asked(variable: Option<&str>) -> Choice {
        let own = match variable.map(str::trim).unwrap_or("") {
            "" | "0" | "off" => Mode::Off,
            "minimal" => Mode::Minimal,
            "full" => Mode::Full,
            _ => Mode::Standard,
        };
        Choice { own, bench: None }
    }

    fn shown(self) -> Mode {
        self.bench.unwrap_or(self.own)
    }

    /// F3: the next one. During a benchmark that is for its length only.
    fn press(&mut self) {
        let next = self.shown().next();
        *self.bench.as_mut().unwrap_or(&mut self.own) = next;
    }

    /// A benchmark begins (all of it shows) or ends (what showed before does again).
    fn bench(&mut self, on: bool) {
        self.bench = on.then(|| self.bench.unwrap_or(Mode::Full));
    }
}

/// `None` until the environment was read.
static CHOICE: Mutex<Option<Choice>> = Mutex::new(None);
/// What of it shows, as its place in [`MODES`]: what the thread reads.
static MODE: AtomicU8 = AtomicU8::new(0);
const MODES: [Mode; 4] = [Mode::Off, Mode::Minimal, Mode::Standard, Mode::Full];

/// What shows now.
pub fn mode() -> Mode {
    MODES[usize::from(MODE.load(Ordering::Acquire)) % MODES.len()]
}

fn change(what: impl FnOnce(&mut Choice)) {
    let mut held = lock(&CHOICE);
    let choice = held.get_or_insert_with(|| Choice::asked(std::env::var("LARP_PERF_OVERLAY").ok().as_deref()));
    what(choice);
    let now = choice.shown();
    if MODE.swap(now as u8, Ordering::AcqRel) != now as u8 {
        let during = if choice.bench.is_some() { " (a benchmark)" } else { "" };
        tracing::info!("stats: {}{during}", now.name());
        wake();
    }
}

/// F3: off, minimal, standard, full, and off again.
pub fn toggle() {
    change(Choice::press);
}

/// A benchmark begins or ends (`crate::benchrun`): the stats show all through it by themselves, and go back to what
/// they were.
pub(crate) fn bench(on: bool) {
    change(|c| c.bench(on));
}

// --------------------------------------------------------------------------------------------------------------------
// What the title's threads leave
// --------------------------------------------------------------------------------------------------------------------

/// The frames kept: a minute's at 270 a second.
const KEPT: usize = 1 << 14;
/// The times of the title's last frames, microseconds: frame n at n modulo [`KEPT`].
static TIMES: [AtomicU32; KEPT] = [const { AtomicU32::new(0) }; KEPT];
/// How many were written.
static FRAMES: AtomicU64 = AtomicU64::new(0);

/// One of the title's frames was presented, `us` after the one before (`crate::host` `Meter::frame`, one thread at a
/// time). Two stores, shown or not, so that the stats have their last minute the moment they are opened.
pub(crate) fn frame(us: u32) {
    let n = FRAMES.load(Ordering::Relaxed);
    TIMES[n as usize % KEPT].store(us, Ordering::Relaxed);
    FRAMES.store(n + 1, Ordering::Release);
    if n == 0 {
        // Reads the environment: shown from the start where it says so.
        change(|_| ());
    }
}

/// The last frames' times, milliseconds, newest first, as many as `most` milliseconds hold (at least one).
fn last(most: f64) -> impl Iterator<Item = f32> {
    let n = FRAMES.load(Ordering::Acquire);
    // (The oldest few are left out: the present may be writing over them.)
    let kept = n.min(KEPT as u64 - 64);
    let mut sum = 0.0;
    (1..=kept)
        .map(move |back| TIMES[(n - back) as usize % KEPT].load(Ordering::Relaxed) as f32 / 1e3)
        .take_while(move |&ms| {
            let before = sum;
            sum += f64::from(ms);
            before < most
        })
}

/// Pictures the swap chain was given so far, on either path (the title's frames, and frame generation's with them).
static PRESENTS: AtomicU64 = AtomicU64::new(0);

/// A swap chain present was made.
pub(crate) fn presented() {
    PRESENTS.fetch_add(1, Ordering::Relaxed);
}

/// Pictures shown by a present beyond the one it was given: those a generator adds to it.
pub(crate) fn presented_more(n: u64) {
    PRESENTS.fetch_add(n, Ordering::Relaxed);
}

/// The count so far, for the benchmark's pictures shown a title frame (`crate::benchrun`).
pub(crate) fn presents() -> u64 {
    PRESENTS.load(Ordering::Relaxed)
}

/// The frame line's figures of its last second ([`Second`]), as f32 bits; not a number before the first.
static SECOND: [AtomicU32; 5] = [const { AtomicU32::new(u32::MAX) }; 5];

/// What the frame line of `crate::host` counted over its last second.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Second {
    /// The card's busy share by the layer's own clock, percent.
    pub(crate) card_busy: f32,
    /// Of a frame, how long the submitting thread stood waiting for the card, ms.
    pub(crate) stood_ms: f32,
    /// Title memory copied for a frame, MB.
    pub(crate) copied_mb: f32,
    /// Draws and dispatches of a frame, and those left out in the second (their pipeline not made yet).
    pub(crate) draws: f32,
    pub(crate) skipped: f32,
}

pub(crate) fn second(s: Second) {
    for (to, v) in SECOND.iter().zip([s.card_busy, s.stood_ms, s.copied_mb, s.draws, s.skipped]) {
        to.store(v.to_bits(), Ordering::Relaxed);
    }
}

fn last_second() -> Option<Second> {
    let [card_busy, stood_ms, copied_mb, draws, skipped] = SECOND.each_ref().map(|v| f32::from_bits(v.load(Ordering::Relaxed)));
    (!card_busy.is_nan()).then_some(Second { card_busy, stood_ms, copied_mb, draws, skipped })
}

/// The storage's requests now, running and waiting: `larp-hle`'s, which runs them ([`storage`]).
static STORAGE: OnceLock<fn() -> [usize; 2]> = OnceLock::new();

/// Who answers for the title's storage requests: how many run now, how many wait for a worker.
pub fn storage(depth: fn() -> [usize; 2]) {
    let _ = STORAGE.set(depth);
}

/// Whether a menu stands where the stats do: `larp-hle`'s ([`beside`]).
static AT_THE_LEFT: OnceLock<fn() -> bool> = OnceLock::new();

/// Who says that a menu is open which stands on the left and does not make room itself (the title's pause menu, the
/// first-person add-on's own): the stats go to the right meanwhile.
pub fn beside(at_the_left: fn() -> bool) {
    let _ = AT_THE_LEFT.set(at_the_left);
}

/// What the layer does with its threads' places ([`placement`]).
static PLACEMENT: OnceLock<String> = OnceLock::new();

/// The title's threads are bound to these processors ("0-15"): said where threads are bound, once.
pub fn placement(processors: String) {
    let _ = PLACEMENT.set(processors);
}

// --------------------------------------------------------------------------------------------------------------------
// The thread
// --------------------------------------------------------------------------------------------------------------------

/// How often the stats are made anew, and the slow part of them.
const REFRESH: Duration = Duration::from_millis(250);
const SLOW: Duration = Duration::from_secs(1);
/// The span the rates are of.
const RATE_MS: f64 = 1000.0;
/// The span of the lows, the average and the longest frame.
const MINUTE_MS: f64 = 60_000.0;
/// The graph's frames.
const GRAPH: usize = 144;

static THREAD: OnceLock<Option<std::thread::Thread>> = OnceLock::new();
/// The stats' thread, started with the first thing it is needed for: the stats, or a panel, which it makes again when the
/// picture's size changes.
pub(super) fn ready() -> Option<&'static std::thread::Thread> {
    THREAD
        .get_or_init(|| {
            std::thread::Builder::new()
                .name("stats".into())
                .spawn(run)
                .inspect_err(|e| tracing::error!(error = %e, "stats: no thread, they are not shown"))
                .ok()
                .map(|t| t.thread().clone())
        })
        .as_ref()
}

fn wake() {
    if let Some(thread) = ready() {
        thread.unpark();
    }
}

/// How often the size changed.
static RESIZES: AtomicU32 = AtomicU32::new(0);

/// The picture presented has another size than the last (`super::ui::record`).
pub(super) fn resized() {
    RESIZES.fetch_add(1, Ordering::Relaxed);
    if let Some(Some(thread)) = THREAD.get() {
        thread.unpark();
    }
}

fn run() {
    use windows::Win32::System::Threading::{GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_BELOW_NORMAL};
    // SAFETY: the thread's own handle.
    let _ = unsafe { SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_BELOW_NORMAL) };
    let mut watch = Watch::default();
    let mut shown = false;
    let mut cost = Cost::new();
    // The size the panels were made for last.
    let mut made_for = None;
    loop {
        let picture = ui::picture();
        if picture != made_for {
            made_for = picture;
            super::remake();
        }
        let mode = mode();
        if mode == Mode::Off {
            if std::mem::take(&mut shown) {
                ui::hide(ui::Layer::Stats);
                super::set_corner_edge(None);
                cost.say();
            }
            std::thread::park();
            continue;
        }
        // Before the first picture there is no size to draw for, and the layer's device may not be there.
        let Some(size) = picture else {
            std::thread::park_timeout(REFRESH);
            continue;
        };
        if !shown {
            // Rates need two looks: the first is taken here, the stats show with the second.
            watch.begin();
            (shown, cost) = (true, Cost::new());
            std::thread::park_timeout(Duration::from_millis(100));
            continue;
        }
        let began = Instant::now();
        watch.look(mode);
        let measured = Instant::now();
        show(mode, &watch.figures, size);
        cost.add(mode, measured - began, measured.elapsed());
        cost.early += rest(began + REFRESH, mode, size);
    }
}

/// Sleeps until `until`, or until the mode or the picture's size is another. Such a sleep may end early
/// (`std::thread::park_timeout`; up to 26 times a second in run c3menu2, by what is not known): it goes on then. How
/// often that was.
fn rest(until: Instant, mode_now: Mode, size: [u32; 2]) -> u32 {
    let mut early = 0;
    while mode() == mode_now && ui::picture() == Some(size) {
        let left = until.saturating_duration_since(Instant::now());
        if left.is_zero() {
            break;
        }
        std::thread::park_timeout(left);
        early += u32::from(until.saturating_duration_since(Instant::now()) > Duration::from_millis(2));
    }
    early
}

/// What the refreshes since the last line cost this thread.
struct Cost {
    mode: Mode,
    since: Instant,
    n: u32,
    measured: Duration,
    drawn: Duration,
    longest: Duration,
    /// Sleeps that ended before their time ([`rest`]).
    early: u32,
    /// This thread's own processor time at `since`, and the processor's clock (its cycles both).
    cycles: [u64; 2],
}

impl Cost {
    fn new() -> Cost {
        let zero = Duration::ZERO;
        let cycles = [crate::sixty::my_cycles(), crate::sixty::tsc()];
        Cost { mode: Mode::Off, since: Instant::now(), n: 0, measured: zero, drawn: zero, longest: zero, early: 0, cycles }
    }

    fn add(&mut self, mode: Mode, measured: Duration, drawn: Duration) {
        if self.mode != mode || self.since.elapsed() >= Duration::from_secs(60) {
            self.say();
        }
        self.mode = mode;
        self.n += 1;
        self.measured += measured;
        self.drawn += drawn;
        self.longest = self.longest.max(measured + drawn);
    }

    /// The line of what they cost, each minute and when what shows changes.
    fn say(&mut self) {
        if self.n > 0 {
            let each = |d: Duration| d.as_secs_f64() * 1e6 / f64::from(self.n);
            // (The times beside it have in them what the thread, below the title's, waited for a processor.)
            let of = |now: u64, then: u64| now.saturating_sub(then) as f64;
            let share = of(crate::sixty::my_cycles(), self.cycles[0]) / of(crate::sixty::tsc(), self.cycles[1]).max(1.0);
            tracing::info!(
                "stats: {}, {} refreshes, {:.0} us each on the stats' thread ({:.0} us measuring, {:.0} us drawing), the longest {} us; {:.2} % of one processor; {} sleeps cut short; the picture's size changed {} times since the start",
                self.mode.name(),
                self.n,
                each(self.measured + self.drawn),
                each(self.measured),
                each(self.drawn),
                self.longest.as_micros(),
                share * 100.0,
                self.early,
                RESIZES.load(Ordering::Relaxed)
            );
        }
        *self = Cost::new();
    }
}

/// Draws the stats in their corner, beside the open Z-ROX menu where it stands there, and says what they cover.
fn show(mode: Mode, figures: &Figures, size: [u32; 2]) {
    let (mut scene, covers) = place(mode, figures, size);
    if scene.short() {
        // The page of letters is full: a new one was begun for this.
        scene = place(mode, figures, size).0;
    }
    ui::show(ui::Layer::Stats, Arc::new(scene));
    super::set_corner_edge(Some(covers));
}

/// The scene for a picture of `size`, and what `super::set_corner_edge` takes: the panel's right edge at its corner with
/// the gap it keeps, its foot, and the picture's size.
fn place(mode: Mode, figures: &Figures, size: [u32; 2]) -> (larp_ui::Draw, (u32, u32, u32, u32)) {
    let [width, height] = size;
    let inset = super::inset(height);
    let (top, foot) = super::corner_rows(height, inset);
    let room = |x: u32, wide: f32| Room { rect: Rect::new(x as f32, top as f32, (x as f32 + wide).min((width - inset) as f32), foot as f32) };
    let (mut scene, mut r) = larp_ui::stats::draw(mode, figures, size, room(inset, width as f32));
    let wide = r.w().ceil() as u32;
    let home = inset + wide + inset;
    let menu = super::mod_menu().map(|m| super::menu_columns(m, width));
    let (x, share) = match AT_THE_LEFT.get() {
        Some(open) if open() => (width.saturating_sub(wide + inset).max(inset), 1.0),
        _ => super::beside_menu(width, wide, inset, menu),
    };
    if (x, share) != (inset, 1.0) {
        (scene, r) = larp_ui::stats::draw(mode, figures, size, room(x, wide as f32 * share));
    }
    (scene, (home, r.y1.ceil() as u32, width, height))
}

// --------------------------------------------------------------------------------------------------------------------
// What is measured
// --------------------------------------------------------------------------------------------------------------------

/// The counts that only grow, at a moment: rates are of the difference between two.
struct Sample {
    at: Instant,
    frames: u64,
    presents: u64,
    process: Option<u64>,
    system: Option<[u64; 3]>,
    threads: Vec<[u64; 2]>,
    reads: Option<[u64; 2]>,
}

impl Sample {
    /// (All of it in every mode, some microseconds: the next mode has its rates at once.)
    fn now() -> Sample {
        Sample {
            at: Instant::now(),
            frames: FRAMES.load(Ordering::Acquire),
            presents: PRESENTS.load(Ordering::Relaxed),
            process: sensors::process_times().map(|[_, busy]| busy),
            system: crate::sixty::system_times(),
            threads: sensors::processor_times(),
            reads: sensors::reads(),
        }
    }
}

/// What does not change while the game runs.
struct Fixed {
    processor: &'static str,
    topology: String,
    /// The device's card: its name, its memory (bytes), its driver's version.
    card: Option<(&'static str, u64, String)>,
    sensors: Option<sensors::Card>,
}

impl Fixed {
    fn new() -> Fixed {
        let adapter = crate::host::host().and_then(|h| h.adapter.as_ref());
        // SAFETY: a plain query of a live adapter.
        let desc = adapter.and_then(|a| unsafe { a.GetDesc1() }.ok());
        let sensors = desc.as_ref().map(|d| {
            const NVIDIA: u32 = 0x10DE;
            sensors::Card::new([d.AdapterLuid.LowPart, d.AdapterLuid.HighPart as u32], d.VendorId == NVIDIA)
        });
        if let Some(s) = &sensors {
            tracing::info!("stats: the card's sensors come from {}", s.source());
        }
        let card = desc.zip(pc::card()).map(|(d, name)| {
            let own = sensors.as_ref().and_then(sensors::Card::driver);
            let driver = own.or_else(|| adapter.and_then(pc::driver)).unwrap_or_default();
            (name, d.DedicatedVideoMemory as u64, driver)
        });
        let topology = sensors::Topology::of_this_pc().map_or(String::new(), |t| t.text());
        Fixed { processor: pc::processor(), topology, card, sensors }
    }
}

/// The stats' thread's own: the last looks, and the figures as they are now.
#[derive(Default)]
struct Watch {
    /// The looks of the last second, oldest first.
    samples: VecDeque<Sample>,
    fixed: Option<Fixed>,
    slow: Option<(Instant, Mode)>,
    minute: Vec<f32>,
    figures: Figures,
}

impl Watch {
    /// The stats are opened: what was looked at before does not count.
    fn begin(&mut self) {
        self.samples.clear();
        self.samples.push_back(Sample::now());
        self.slow = None;
    }

    /// Measures what `mode` shows.
    fn look(&mut self, mode: Mode) {
        let sample = Sample::now();
        // As many looks as a second holds, and one before it.
        while self.samples.len() > 1 && sample.at - self.samples[1].at >= Duration::from_secs_f64(RATE_MS / 1e3) {
            self.samples.pop_front();
        }
        self.samples.push_back(sample);
        self.rates();
        if self.slow.is_none_or(|(at, of)| of != mode || at.elapsed() >= SLOW - REFRESH / 2) {
            self.slow = Some((Instant::now(), mode));
            self.slowly(mode);
        }
        if mode != Mode::Minimal {
            self.work();
        }
    }

    /// The frame rates, and the graph's frames.
    fn rates(&mut self) {
        let f = &mut self.figures.frame;
        let (Some(a), Some(b)) = (self.samples.front(), self.samples.back()) else { return };
        let over = (b.at - a.at).as_secs_f32().max(1e-3);
        let (mut n, mut sum) = (0, 0.0);
        for ms in last(RATE_MS) {
            (n, sum) = (n + 1, sum + ms);
        }
        // None presented for most of a second: the rate is 0, whatever the last frames took.
        let stands = b.frames == a.frames && over > 0.7;
        f.native_fps = if stands { Some(0.0) } else { (sum > 0.0).then(|| n as f32 * 1e3 / sum) };
        f.ms = (!stands && n > 0).then(|| sum / n as f32);
        f.generated = crate::dlssfg::generated_each();
        f.generator = crate::dlssfg::running().map_or("", |g| g.name()).to_owned();
        // Without frame generation the pictures shown are the title's frames.
        f.shown_fps = if f.generated > 0 { Some((b.presents - a.presents) as f32 / over) } else { f.native_fps };
        f.times.clear();
        f.times.extend(last(f64::INFINITY).take(GRAPH));
        f.times.reverse();
    }

    /// What of a frame's time the card and the processor work, and the processor's loads.
    fn work(&mut self) {
        let (Some(a), Some(b)) = (self.samples.front(), self.samples.back()) else { return };
        let f = &mut self.figures.frame;
        let known = f.ms.zip(last_second());
        f.card_ms = known.map(|(ms, s)| ms * s.card_busy / 100.0);
        // The submitting thread's time less what it stood waiting for the card.
        f.processor_ms = known.map(|(ms, s)| (ms - s.stood_ms).max(0.0));
        let limits = [f.refresh_hz.map(|hz| 1e3 / hz), Some(crate::frame::interval_ms())];
        f.bound = known.and_then(|(ms, s)| bound(ms, s.card_busy, f.generated, limits));
        let p = &mut self.figures.processor;
        let threads = b.threads.len().max(1) as f64;
        let ticks = (b.at - a.at).as_nanos() as f64 / 100.0;
        p.process = a.process.zip(b.process).map(|(a, b)| (b.saturating_sub(a) as f64 / ticks / threads * 100.0).min(100.0) as f32);
        p.system = a.system.zip(b.system).and_then(|(a, b)| busy(a, b)).map(|s| s as f32);
        p.threads.clear();
        if a.threads.len() == b.threads.len() {
            p.threads.extend(a.threads.iter().zip(&b.threads).map(|(a, b)| {
                let (idle, all) = (b[0].saturating_sub(a[0]) as f32, b[1].saturating_sub(a[1]) as f32);
                if all > 0.0 { (1.0 - idle / all).clamp(0.0, 1.0) } else { 0.0 }
            }));
        }
    }

    /// The slow part, once a second: the last minute's frames, the sensors, the memory, the counts.
    fn slowly(&mut self, mode: Mode) {
        if mode == Mode::Minimal {
            return;
        }
        let f = &mut self.figures.frame;
        self.minute.clear();
        self.minute.extend(last(MINUTE_MS));
        let m = Minute::of(&mut self.minute);
        (f.avg_ms, f.min_ms, f.max_ms) = (m.map(|m| m.avg), m.map(|m| m.min), m.map(|m| m.max));
        (f.p99_ms, f.low1_fps, f.low01_fps) = (m.and_then(|m| m.p99), m.and_then(|m| m.low1), m.and_then(|m| m.low01));
        f.refresh_hz = crate::host::shown_window().and_then(sensors::refresh_hz);
        let latency = crate::reflex::latency();
        f.latency_ms = latency.map(|of| of.iter().sum::<f64>() as f32);
        f.latency = latency.map_or(Vec::new(), |of| {
            crate::reflex::STAGES.iter().zip(of).map(|(name, ms)| Part { name: (*name).into(), size: ms, ..Default::default() }).collect()
        });

        let fixed = self.fixed.get_or_insert_with(Fixed::new);
        let p = &mut self.figures.processor;
        if p.name.is_empty() {
            (p.name, p.about) = (fixed.processor.to_owned(), fixed.topology.clone());
            p.lines = PLACEMENT.get().map(|on| line("The game's threads on", on.clone())).into_iter().collect();
        }

        let reading = fixed.sensors.as_ref().map(sensors::Card::read).unwrap_or_default();
        let c = &mut self.figures.card;
        c.load = reading.load.or_else(|| last_second().map(|s| s.card_busy));
        c.lines = card_lines(&reading);
        if let Some((name, bytes, driver)) = &fixed.card {
            c.name = (*name).to_owned();
            // (The maker's own count has what the driver keeps for itself in it.)
            c.about = format!("{:.0} GB", gb(reading.memory.map_or(*bytes, |m| m[0])));
            if !driver.is_empty() {
                c.about += &format!(" · driver {driver}");
            }
        }
        if let Some([w, h]) = ui::picture() {
            c.output = format!("{w} × {h}");
        }
        c.upscaler = crate::dlss::for_stats();
        c.chips = chips();
        if mode == Mode::Full {
            let card = fixed.card.as_ref().map(|c| c.1);
            self.memory(card, reading.memory);
            self.counts();
        }
    }

    /// The process's memory and the card's, and what holds the card's.
    fn memory(&mut self, card: Option<u64>, everyones: Option<[u64; 2]>) {
        let m = &mut self.figures.memory;
        let own = crate::host::private_resident();
        m.ram = line("RAM", format!("{:.1} GB", gb(own)));
        if let Some(bytes) = sensors::committed() {
            m.ram.value += &format!(" · commit {:.1} GB", gb(bytes));
        }
        if let Some((all, free)) = crate::host::physical_ram().filter(|r| r.0 > 0) {
            let used = all.saturating_sub(free);
            m.ram.value += &format!(" · system {:.1} / {:.1} GB", gb(used), gb(all));
            (m.ram.share, m.ram.own) = (Some(share(used, all)), Some(share(own, all)));
        }
        let Some([[budget, used, ..], [shared_budget, shared, ..]]) = crate::host::host().and_then(|h| h.video_memory_groups()) else {
            return;
        };
        let all = card.unwrap_or(0).max(budget).max(1);
        m.vram = line("VRAM", format!("{:.1} GB · budget {:.1} GB · {:.1} GB", gb(used), gb(budget), gb(all)));
        m.vram.warn = used > budget;
        m.vram.mark = Some(share(budget, all));
        match everyones {
            // What the other programs hold stands behind the game's own.
            Some([_, everyone]) => (m.vram.share, m.vram.own) = (Some(share(everyone.max(used), all)), Some(share(used, all))),
            None => (m.vram.share, m.vram.own) = (Some(share(used, all)), None),
        }
        let account = hostmem::now();
        let card = hostmem::Place::Card;
        let mut named: Vec<(&str, u64)> = account.largest(card).into_iter().map(|(p, bytes)| (p.name(), bytes)).collect();
        named.push(("heaps' free space", account.free[card as usize]));
        m.pools = pools(&named, used);
        m.pools_of = (m.pools.iter().map(|p| p.size).sum(), budget as f64);
        m.pools_text = format!("{:.1} / {:.1} GB", gb(used), gb(budget));
        m.lines.clear();
        if shared >= 1 << 29 {
            // Card memory in the PC's own: slow, and a sign of a full card where it grows.
            m.lines.push(line("Of the PC's memory", format!("{:.1} / {:.1} GB", gb(shared), gb(shared_budget))));
        }
    }

    /// The counts the layer keeps of what it loads and makes.
    fn counts(&mut self) {
        let (a, b) = (self.samples.front(), self.samples.back());
        let mut loading = Vec::new();
        if let (Some(a), Some(b)) = (a, b)
            && let (Some(x), Some(y)) = (a.reads, b.reads)
        {
            let over = (b.at - a.at).as_secs_f64().max(1e-3);
            let [reads, bytes] = [0, 1].map(|i| y[i].saturating_sub(x[i]) as f64 / over);
            loading.push(line("Read from disk", format!("{:.1} MB/s · {reads:.0} reads/s", bytes / 1e6)));
        }
        if let Some(depth) = STORAGE.get() {
            let [running, waiting] = depth();
            loading.push(or_idle("Storage requests", running + waiting, format!("{running} running · {waiting} waiting")));
        }
        let [textures, bytes] = crate::texevents::alive();
        loading.push(line("Textures", format!("{} · {}", grouped(textures), size(bytes))));
        let queued = crate::texearly::queued();
        loading.push(or_idle("Textures to make", queued as usize, format!("{} waiting", grouped(queued))));
        if let Some([heaps, taken]) = crate::texheap::bytes() {
            loading.push(line("Texture heaps", format!("{:.1} / {:.1} GB used", gb(taken), gb(heaps))));
        }
        let second = last_second();
        if let Some(s) = second {
            loading.push(line("Copied to the card", format!("{:.1} MB a frame", s.copied_mb)));
        }
        self.figures.loading = loading;

        let [made, loaded, making, waiting] = crate::pipeline::host_counts();
        let mut runtime = vec![
            line("Pipelines", format!("{} · {}", grouped(made + loaded), if waiting > 0 { format!("{} left to make", grouped(waiting)) } else { "all made".into() })),
            line("Compiled by the driver", format!("{} · {making} now", grouped(made))),
        ];
        let [programs, bytes, translations, host_bytes] = crate::pipeline::kept();
        // (All but these came from the cache.)
        let (_, new) = crate::shader_cache::counts();
        let new = if new > 0 { format!(" · {} new", grouped(new)) } else { String::new() };
        runtime.push(line("Shader programs", format!("{} · {}", grouped(programs), size(bytes))));
        runtime.push(line("Translated", format!("{} · {}{new}", grouped(translations), size(host_bytes))));
        if let Some(s) = second {
            runtime.push(line("Draws", format!("{} a frame", grouped(s.draws as u64))));
            // (Their pipelines are still being made.)
            let skipped = s.skipped.round() as u64;
            let value = if skipped > 0 { format!("{} a second", grouped(skipped)) } else { "none".to_owned() };
            runtime.push(Line { warn: skipped > 0, quiet: skipped == 0, ..line("Draws left out", value) });
        }
        self.figures.runtime = runtime;

        let mut foot = format!("{} {}", pc::BUILD, pc::built());
        if let Some(s) = sensors::running_for() {
            foot += &format!(" · {:02}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60);
        }
        self.figures.foot = format!("{foot} · frame {}", grouped(crate::frame::current()));
    }
}

fn line(name: &str, value: String) -> Line {
    Line { name: name.into(), value, ..Default::default() }
}

/// A line of something that goes on now and then: "idle" while nothing does.
fn or_idle(name: &str, n: usize, value: String) -> Line {
    if n > 0 { line(name, value) } else { Line { quiet: true, ..line(name, "idle".into()) } }
}

fn gb(bytes: u64) -> f64 {
    bytes as f64 / f64::from(1u32 << 30)
}

fn share(of: u64, all: u64) -> f32 {
    (of as f64 / all.max(1) as f64) as f32
}

/// "3.2 GB", under one "970 MB".
fn size(bytes: u64) -> String {
    if bytes >= 1 << 30 { format!("{:.1} GB", gb(bytes)) } else { format!("{} MB", bytes >> 20) }
}

/// "35,738".
fn grouped(n: u64) -> String {
    let digits = n.to_string();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3);
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

/// The whole processor's busy share between two of `crate::sixty::system_times`, percent.
fn busy(before: [u64; 3], now: [u64; 3]) -> Option<f64> {
    let [idle, kernel, user] = [0, 1, 2].map(|i| now[i].saturating_sub(before[i]));
    let all = kernel + user;
    (all > 0).then(|| all.saturating_sub(idle) as f64 / all as f64 * 100.0)
}

/// What holds the title's frames of `ms` back. First a limit: the frame takes as long as one of `limits` (the title's own
/// frame interval, the display's refresh; with `generated` pictures to a frame, that many refreshes more), within 3 %,
/// and the card has time left. Else the card, if it was busy for 95 % of the second. Else the processor: the card stood
/// and waited for the next work.
fn bound(ms: f32, card_busy: f32, generated: u32, limits: [Option<f32>; 2]) -> Option<Bound> {
    if ms <= 0.0 {
        return None;
    }
    let full = card_busy >= 95.0;
    let at = |limit: f32| (ms - limit).abs() < 0.03 * ms;
    let [refresh, interval] = limits;
    let limited = interval.is_some_and(at) || refresh.is_some_and(|r| at(r) || at(r * (generated + 1) as f32));
    Some(match (full, limited) {
        (false, true) => Bound::Display,
        (true, _) => Bound::Card,
        _ => Bound::Processor,
    })
}

/// The last minute's frames, milliseconds. A low is the mean of the slowest hundredth (thousandth) as a rate, once there
/// are enough frames for one to be in it.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Minute {
    avg: f32,
    min: f32,
    max: f32,
    p99: Option<f32>,
    low1: Option<f32>,
    low01: Option<f32>,
}

impl Minute {
    fn of(ms: &mut [f32]) -> Option<Minute> {
        let n = ms.len();
        if n == 0 {
            return None;
        }
        let sum: f64 = ms.iter().map(|&v| f64::from(v)).sum();
        let (min, max) = ms.iter().fold((f32::MAX, 0.0f32), |(a, b), &v| (a.min(v), b.max(v)));
        // The slowest hundredth to the front, in order.
        let k = n.div_ceil(100);
        ms.select_nth_unstable_by(k - 1, |a, b| b.total_cmp(a));
        let slowest = &mut ms[..k];
        slowest.sort_unstable_by(|a, b| b.total_cmp(a));
        let low = |k: usize| 1e3 * k as f32 / slowest[..k].iter().sum::<f32>().max(1e-3);
        Some(Minute {
            avg: (sum / n as f64) as f32,
            min,
            max,
            p99: (n >= 100).then(|| slowest[k - 1]),
            low1: (n >= 100).then(|| low(k)),
            low01: (n >= 1000).then(|| low(n.div_ceil(1000))),
        })
    }
}

/// The sensors' lines; one that is not told is left out.
fn card_lines(r: &sensors::Reading) -> Vec<Line> {
    let mut out = Vec::new();
    if let Some(mhz) = r.clock_mhz {
        out.push(line("Clock", format!("{} MHz", grouped(mhz.round() as u64))));
    }
    if let Some(c) = r.celsius {
        out.push(line("Temperature", format!("{c:.0} °C")));
    }
    match (r.watts, r.watts_most, r.power_percent) {
        (Some(w), Some(most), _) => out.push(line("Power", format!("{w:.0} / {most:.0} W"))),
        (Some(w), None, _) => out.push(line("Power", format!("{w:.0} W"))),
        (None, _, Some(p)) => out.push(line("Power", format!("{p:.0} %"))),
        _ => {}
    }
    match (r.fan_percent, r.fan_rpm) {
        (Some(p), _) => out.push(line("Fan", format!("{p:.0} %"))),
        (None, Some(rpm)) => out.push(line("Fan", format!("{} rpm", grouped(rpm as u64)))),
        _ => {}
    }
    out
}

/// What of the picture's making is on, from the layer's own state.
fn chips() -> Vec<(String, bool)> {
    let mut out: Vec<(String, bool)> = crate::reflex::in_force().map(|(word, on)| (word.to_owned(), on)).into_iter().collect();
    let traces = !crate::nort::off();
    out.push((if traces { "Ray tracing" } else { "Ray tracing off" }.into(), traces));
    if crate::dlss::reconstructs() {
        out.push(("Ray reconstruction".into(), true));
    }
    let hdr = crate::hdr::presenting_pq();
    out.push((if hdr { "HDR" } else { "HDR off" }.into(), hdr));
    out
}

/// A pool under this has no part of its own, and no more parts than this stand beside the rest.
const PART_LEAST: u64 = 48 << 20;
const PARTS_MOST: usize = 13;

/// What holds the card's memory in use, largest first: `named` by the layer's own account, and "Other", what no pool names
/// (the driver's own, the libraries') with the small ones, so that the parts make up `used`.
fn pools(named: &[(&str, u64)], used: u64) -> Vec<Part> {
    let mut named: Vec<(&str, u64)> = named.iter().copied().filter(|p| p.1 >= PART_LEAST).collect();
    named.sort_by_key(|p| std::cmp::Reverse(p.1));
    named.truncate(PARTS_MOST);
    let known: u64 = named.iter().map(|p| p.1).sum();
    let part = |name: &str, bytes: u64, rest: bool| {
        let mut name = name.to_owned();
        if let Some(first) = name.get_mut(..1) {
            first.make_ascii_uppercase();
        }
        Part { name, size: bytes as f64, text: size(bytes), rest }
    };
    let rest = used.saturating_sub(known);
    let mut out: Vec<Part> = named.iter().map(|&(name, bytes)| part(name, bytes, false)).collect();
    if rest >= 1 << 20 {
        out.push(part("Other", rest, true));
    }
    out
}

#[cfg(test)]
mod tests;
