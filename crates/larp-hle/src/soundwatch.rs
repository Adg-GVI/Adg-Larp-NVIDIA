//! C3HUNT, dev builds alone: what stops the title's sound threads (docs/topics/chapter3-play.md "What stops the mixer").
//!
//! The sound runs dry when the title's audio thread does not come round for some 30 ms (`soundloop.rs`), and the counters say
//! where in its way round it stood, not why. This thread, time-critical as those two are, sleeps 4 ms at a time and
//! - notes every waking of its own that comes 20 ms late or more: then no such thread ran, and the process or the PC stood;
//! - asks Windows what the audio thread or the output thread is at for as long as one stands 12 ms past its time: the state and
//!   the wait's reason, by name. Ready is a processor it does not get, a delay a timer that has not come, a suspension one of our
//!   own samplers or stack dumps, a page being read, and for any other wait the stack says whose;
//! - gives with each what the PC's processors did meanwhile, interrupts apart, and the one the thread was on.
//!
//! Lines, every five seconds with the sound's: `c3ch3 watch` (counts by reason) and one `c3ch3 stood` for each stop, eight at
//! the most. `LARP_SOUND_WATCH=0`: no watch.

use std::collections::VecDeque;
use std::ffi::c_void;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::time::Instant;

use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
use windows_sys::Win32::System::Threading::{
    GetCurrentThread, OpenThread, SetThreadPriority, Sleep, THREAD_PRIORITY_TIME_CRITICAL, THREAD_QUERY_INFORMATION,
};

use crate::ch3fix::watched;
use crate::soundloop::{MS, ns_of};

#[link(name = "ntdll", kind = "raw-dylib")]
unsafe extern "system" {
    fn NtQuerySystemInformation(class: u32, out: *mut c_void, len: u32, filled: *mut u32) -> i32;
    fn NtQueryInformationThread(thread: HANDLE, class: u32, out: *mut c_void, len: u32, filled: *mut u32) -> i32;
}

/// The watch's own sleep, and how late its waking counts.
const LOOK_MS: u32 = 4;
const LATE: u64 = 20 * MS;
/// A thread so far past its time stands.
const STANDS: u64 = 12 * MS;
/// The stops told of in a line's window.
const TOLD: usize = 8;
/// The looks whose processor times are kept: some 130 ms.
const SEEN: usize = 32;

/// `SYSTEM_PROCESSOR_PERFORMANCE_INFORMATION`: a logical processor's times so far, 100 ns.
#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Times {
    idle: i64,
    /// With the idle time and the interrupts in it.
    kernel: i64,
    user: i64,
    dpc: i64,
    interrupt: i64,
    _interrupts: u32,
}

const PROCESSORS: usize = 64;

/// The processors at one moment.
#[derive(Clone)]
struct Processors {
    at: u64,
    n: usize,
    of: [Times; PROCESSORS],
}

impl Processors {
    fn now() -> Processors {
        /// `SystemProcessorPerformanceInformation`.
        const TIMES: u32 = 8;
        let mut p = Processors { at: ns_of(Instant::now()), n: 0, of: [Times::default(); PROCESSORS] };
        let mut filled = 0u32;
        // SAFETY: our array and its size; the call fills whole entries of it.
        let status = unsafe { NtQuerySystemInformation(TIMES, p.of.as_mut_ptr().cast(), size_of_val(&p.of) as u32, &mut filled) };
        if status >= 0 {
            p.n = (filled as usize / size_of::<Times>()).min(PROCESSORS);
        }
        p
    }

    /// What they did since `before`, in numbers of the line; `own`: the processor the thread was last seen on.
    fn since(&self, before: &Processors, own: Option<u32>) -> String {
        let n = self.n.min(before.n);
        if n == 0 {
            return "processors=?".into();
        }
        // (In ms. Windows counts them by its clock's ticks: one of 30 ms can be two ticks of 15.6.)
        let of: Vec<[f64; 4]> = (0..n)
            .map(|i| {
                let (a, b) = (&before.of[i], &self.of[i]);
                let ms = |a: i64, b: i64| (b - a).max(0) as f64 / 1e4;
                let (idle, irq) = (ms(a.idle, b.idle), ms(a.dpc + a.interrupt, b.dpc + b.interrupt));
                [idle, (ms(a.kernel, b.kernel) - idle - irq).max(0.0), ms(a.user, b.user), irq]
            })
            .collect();
        let sum = |i: usize| of.iter().map(|p| p[i]).sum::<f64>();
        let all = (sum(0) + sum(1) + sum(2) + sum(3)).max(1e-6);
        let share = |i: usize| 100.0 * sum(i) / all;
        let full = of.iter().filter(|p| p[0] <= 0.05 * p.iter().sum::<f64>()).count();
        let (top, irq) = of.iter().map(|p| p[3]).enumerate().max_by(|a, b| a.1.total_cmp(&b.1)).unwrap_or_default();
        // (Of it, what drivers put off to after the interrupt itself.)
        let deferred = (self.of[top].dpc - before.of[top].dpc).max(0) as f64 / 1e4;
        let mut text = format!(
            "over_ms={:.1} idle={:.0}% kernel={:.0}% user={:.0}% interrupts={:.1}% full={full}/{n} most_interrupts=cpu{top}:{irq:.1}ms deferred={deferred:.1}ms",
            self.at.saturating_sub(before.at) as f64 / MS as f64,
            share(0),
            share(1),
            share(2),
            share(3),
        );
        if let Some((cpu, [idle, kernel, user, irq])) = own.and_then(|cpu| Some((cpu, *of.get(cpu as usize)?))) {
            text += &format!(" on=cpu{cpu} on_idle={idle:.1} on_kernel={kernel:.1} on_user={user:.1} on_interrupts={irq:.1}");
        }
        text
    }
}

/// `SYSTEM_THREAD_INFORMATION`.
#[repr(C)]
#[derive(Clone, Copy, Default)]
struct ThreadNow {
    _times: [i64; 3],
    _wait_time: u32,
    _start: usize,
    _ids: [usize; 2],
    _priority: i32,
    _base: i32,
    switches: u32,
    state: u32,
    reason: u32,
}

/// What the thread is at by Windows' own word.
fn ask(thread: HANDLE) -> Option<ThreadNow> {
    /// `ThreadSystemThreadInformation`.
    const NOW: u32 = 40;
    let mut now = ThreadNow::default();
    // SAFETY: a thread opened for queries, and a structure of the size said.
    let status =
        unsafe { NtQueryInformationThread(thread, NOW, (&raw mut now).cast(), size_of::<ThreadNow>() as u32, std::ptr::null_mut()) };
    (status >= 0).then_some(now)
}

/// Why a thread does not go on (`KTHREAD_STATE`, `KWAIT_REASON`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(usize)]
enum Why {
    /// It wants to run and gets no processor.
    NoProcessor,
    /// On a processor: it works, or an interrupt's work stands on top of it.
    Runs,
    /// Its sleep's timer has not come.
    Timer,
    Suspended,
    /// A page is being brought.
    Page,
    /// Another wait: a lock, an event.
    Waits,
    /// Windows did not say, or it went on before it was asked.
    Unknown,
    /// This watch stood as well.
    All,
}
const WHYS: [&str; 8] = ["no_processor", "runs", "timer", "suspended", "page", "waits", "unknown", "all"];

fn why(state: u32, reason: u32) -> Why {
    match (state, reason) {
        // Ready, standby, deferred ready; in transition (its kernel stack is paged out).
        (1 | 3 | 7, _) => Why::NoProcessor,
        (2, _) => Why::Runs,
        (6, _) => Why::Page,
        (5, 4 | 11) => Why::Timer,
        (5, 5 | 12) => Why::Suspended,
        (5, 1 | 2 | 8 | 9 | 18 | 19 | 39) => Why::Page,
        (5, _) => Why::Waits,
        _ => Why::Unknown,
    }
}

fn state_name(state: u32) -> &'static str {
    ["initialized", "ready", "running", "standby", "terminated", "waiting", "transition", "deferred_ready"].get(state as usize).unwrap_or(&"?")
}

fn reason_name(reason: u32) -> String {
    let known = match reason {
        0 | 7 => "Executive",
        2 | 9 => "PageIn",
        4 | 11 => "DelayExecution",
        5 | 12 => "Suspended",
        6 | 13 => "UserRequest",
        15 => "Queue",
        18 => "VirtualMemory",
        27 => "Resource",
        28 => "PushLock",
        30 => "QuantumEnd",
        31 => "DispatchInt",
        32 => "Preempted",
        33 => "YieldExecution",
        34 => "FastMutex",
        37 => "AlertByThreadId",
        38 => "DeferredPreempt",
        39 => "PhysicalFault",
        n => return n.to_string(),
    };
    known.into()
}

/// What a watched thread is at: a number that changes as it goes on, when it should have, and what to call it.
#[derive(Clone, Copy)]
struct At {
    key: u64,
    due: u64,
    what: &'static str,
    processor: Option<u32>,
    /// Its wait ends by a timer at the latest: a trial's sleep on our event (`ch3fix.rs` `mixer_sleeps`).
    timed: bool,
}

impl At {
    fn why(&self, state: u32, reason: u32) -> Why {
        match why(state, reason) {
            Why::Waits if self.timed => Why::Timer,
            why => why,
        }
    }
}

/// A thread that stands.
struct Stand {
    at: At,
    /// Looks by state and reason, and its switches at the first and the last.
    looks: Vec<([u32; 2], u32)>,
    switches: Option<[u32; 2]>,
    stack: Option<String>,
}

impl Stand {
    /// The state and reason of most looks.
    fn most(&self) -> Option<[u32; 2]> {
        self.looks.iter().max_by_key(|l| l.1).map(|l| l.0)
    }

    fn why(&self) -> Why {
        self.most().map_or(Why::Unknown, |[state, reason]| self.at.why(state, reason))
    }

    fn told(&self, who: &str, end: u64, did: &str) -> String {
        let looks: Vec<String> =
            self.looks.iter().map(|([state, reason], n)| format!("{}/{}:{n}", state_name(*state), reason_name(*reason))).collect();
        format!(
            "who={who} why={} ms={:.1} at={} looks={} switched={} {did}{}",
            WHYS[self.why() as usize],
            end.saturating_sub(self.at.due) as f64 / MS as f64,
            self.at.what.replace(' ', "_"),
            if looks.is_empty() { "-".into() } else { looks.join(",") },
            self.switches.map_or(0, |[first, last]| last.wrapping_sub(first)),
            self.stack.as_ref().map_or(String::new(), |s| format!(" stack: {s}")),
        )
    }
}

/// A thread watched.
struct Watched {
    who: &'static str,
    id: u32,
    thread: HANDLE,
    stand: Option<Stand>,
}

impl Watched {
    fn new(who: &'static str) -> Self {
        Watched { who, id: 0, thread: std::ptr::null_mut(), stand: None }
    }

    /// A look at `now`: the thread is `id`, at `at`; `went_on`: when it did from the step of that key. The end of a stop, if
    /// this look saw it.
    fn look(&mut self, id: u32, at: Option<At>, now: u64, went_on: impl Fn(u64) -> Option<u64>) -> Option<(u64, Stand)> {
        if id != self.id {
            // SAFETY: our own handle, or null; a thread of our own process, by its id.
            unsafe {
                if !self.thread.is_null() {
                    CloseHandle(self.thread);
                }
                self.thread = if id == 0 { std::ptr::null_mut() } else { OpenThread(THREAD_QUERY_INFORMATION, 0, id) };
            }
            (self.id, self.stand) = (id, None);
        }
        let over = self
            .stand
            .take_if(|s| at.is_none_or(|at| at.key != s.at.key))
            .map(|s| (went_on(s.at.key).unwrap_or(now), s));
        if let Some(at) = at
            && now >= at.due + STANDS
        {
            let stand = self.stand.get_or_insert_with(|| Stand { at, looks: Vec::new(), switches: None, stack: None });
            if let Some(is) = ask(self.thread) {
                let key = [is.state, is.reason];
                match stand.looks.iter_mut().find(|l| l.0 == key) {
                    Some(l) => l.1 += 1,
                    None => stand.looks.push((key, 1)),
                }
                stand.switches = Some([stand.switches.map_or(is.switches, |s| s[0]), is.switches]);
                // (Whose lock or event it waits for. It is stopped for that some tens of microseconds, while it stands anyway.)
                if stand.stack.is_none() && at.why(is.state, is.reason) == Why::Waits {
                    stand.stack = larp_loader::stack_of(self.id);
                }
            }
        }
        over
    }
}

static LOOKS: AtomicU64 = AtomicU64::new(0);
/// The time all looks took, and the longest.
static COST: [AtomicU64; 2] = [const { AtomicU64::new(0) }; 2];
/// The late wakings of the watch itself, and the latest.
static LATES: [AtomicU64; 2] = [const { AtomicU64::new(0) }; 2];
/// The stops by thread (audio, output), and the longest.
static STOPS: [[AtomicU64; 2]; 2] = [const { [const { AtomicU64::new(0) }; 2] }; 2];
static BY_WHY: [AtomicU64; WHYS.len()] = [const { AtomicU64::new(0) }; WHYS.len()];
static TELL: Mutex<Vec<String>> = Mutex::new(Vec::new());

fn tell(text: String) {
    let mut told = TELL.lock().unwrap_or_else(|e| e.into_inner());
    if told.len() < TOLD {
        told.push(text);
    }
}

/// Starts the watch, once (`ch3fix.rs` `install`).
pub(crate) fn start() {
    if std::env::var("LARP_SOUND_WATCH").is_ok_and(|v| v.trim() == "0") {
        return;
    }
    if std::thread::Builder::new().name("larp sound watch".into()).spawn(watch).is_ok() {
        larp_gpu::threadset::each_step(line);
    }
}

fn watch() {
    // SAFETY: this thread's own priority.
    unsafe { SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_TIME_CRITICAL) };
    let (mut mixer, mut output) = (Watched::new("mixer"), Watched::new("output"));
    let mut seen: VecDeque<Processors> = VecDeque::with_capacity(SEEN);
    seen.push_back(Processors::now());
    loop {
        let slept = ns_of(Instant::now());
        // SAFETY: a plain sleep.
        unsafe { Sleep(LOOK_MS) };
        let after = Processors::now();
        let now = after.at;
        // What they did from the last look before `from` on.
        let did = |from: u64, own: Option<u32>| {
            let before = seen.iter().rev().find(|p| p.at <= from).or(seen.front());
            before.map_or(String::new(), |before| after.since(before, own))
        };

        let late = now.saturating_sub(slept).saturating_sub(u64::from(LOOK_MS) * MS);
        LATES[1].fetch_max(late, Relaxed);
        if late >= LATE {
            LATES[0].fetch_add(1, Relaxed);
            BY_WHY[Why::All as usize].fetch_add(1, Relaxed);
            // What the audio thread was at meanwhile: standing too, or not.
            let (step, longest, ..) = watched::parts(slept, now).longest;
            tell(format!(
                "who=watch why=all ms={:.1} at=in_its_sleep mixer={}:{:.1}ms {}",
                late as f64 / MS as f64,
                step.is_at().replace(' ', "_"),
                longest as f64 / MS as f64,
                did(slept, None)
            ));
        }

        let (id, at) = watched::mixer();
        let by_event = larp_gpu::trial::on(larp_gpu::trial::Name::SoundWake, false);
        let at = at.map(|a| At {
            key: a.index,
            due: a.due,
            what: a.step.is_at(),
            processor: Some(a.processor),
            timed: by_event && a.step == crate::soundloop::Step::Sleeps,
        });
        let first = mixer.look(id, at, now, watched::went_on);
        let (id, at) = watched::output();
        let at = at.map(|(asked, due)| At { key: asked, due, what: "between two periods", processor: None, timed: false });
        // (It has gone on when the device asks again.)
        let second = output.look(id, at, now, |_| at.map(|a| a.key));
        for (i, (who, over)) in [(mixer.who, first), (output.who, second)].into_iter().enumerate() {
            let Some((end, stand)) = over else { continue };
            STOPS[i][0].fetch_add(1, Relaxed);
            STOPS[i][1].fetch_max(end.saturating_sub(stand.at.due), Relaxed);
            BY_WHY[stand.why() as usize].fetch_add(1, Relaxed);
            tell(stand.told(who, end, &did(stand.at.due, stand.at.processor)));
        }

        if seen.len() == SEEN {
            seen.pop_front();
        }
        seen.push_back(after);
        let cost = ns_of(Instant::now()).saturating_sub(now);
        LOOKS.fetch_add(1, Relaxed);
        COST[0].fetch_add(cost, Relaxed);
        COST[1].fetch_max(cost, Relaxed);
    }
}

fn line() {
    let take = |n: &AtomicU64| n.swap(0, Relaxed);
    let looks = take(&LOOKS);
    let [cost, cost_top] = COST.each_ref().map(take);
    let [late, late_top] = LATES.each_ref().map(take);
    let [mixer, output] = STOPS.each_ref().map(|s| s.each_ref().map(take));
    let by: Vec<u64> = BY_WHY.iter().map(take).collect();
    let told = std::mem::take(&mut *TELL.lock().unwrap_or_else(|e| e.into_inner()));
    let stops = late + mixer[0] + output[0];
    tracing::info!(
        target: "larp_hle::dropit",
        "c3ch3 watch: looks={looks} look_us={:.1} look_top_us={} late={late} late_top_us={} mixer_stood={} mixer_top_us={} \
         output_stood={} output_top_us={} {} check={}",
        cost as f64 / 1e3 / looks.max(1) as f64,
        cost_top / 1000,
        late_top / 1000,
        mixer[0],
        mixer[1] / 1000,
        output[0],
        output[1] / 1000,
        WHYS.iter().zip(&by).map(|(name, n)| format!("by_{name}={n}")).collect::<Vec<_>>().join(" "),
        // (The watch writes on meanwhile: a stop may stand in one sum and not yet in the other.)
        if by.iter().sum::<u64>().abs_diff(stops) <= 1 { "ok" } else { "stops" },
    );
    for text in &told {
        tracing::info!(target: "larp_hle::dropit", "c3ch3 stood: {text}");
    }
    if stops as usize > told.len() {
        tracing::info!(target: "larp_hle::dropit", "c3ch3 stood: more={}", stops as usize - told.len());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    use std::sync::atomic::AtomicU32;
    use windows_sys::Win32::System::Threading::{CreateEventW, GetCurrentThreadId, SetEvent, WaitForSingleObject};

    /// A thread that runs `body`, and what a watch that has seen it at the same step for `ms` ends with.
    fn watched_while(ms: u64, body: impl FnOnce() + Send + 'static) -> (u64, Stand) {
        let id = Arc::new(AtomicU32::new(0));
        let own = id.clone();
        let thread = std::thread::spawn(move || {
            // SAFETY: a plain query.
            own.store(unsafe { GetCurrentThreadId() }, Relaxed);
            body();
        });
        while id.load(Relaxed) == 0 {
            std::thread::yield_now();
        }
        let id = id.load(Relaxed);
        let mut w = Watched::new("one");
        let at = At { key: 7, due: MS, what: "in its sleep", processor: Some(0), timed: false };
        // (A sleep on our event that nobody set: its timer, not a lock.)
        assert!(at.why(5, 6) == Why::Waits && At { timed: true, ..at }.why(5, 6) == Why::Timer);
        // Within its time nothing is looked at.
        assert!(w.look(id, Some(at), MS + STANDS - 1, |_| None).is_none() && w.stand.is_none());
        for i in 0..5 {
            std::thread::sleep(std::time::Duration::from_millis(ms / 10));
            assert!(w.look(id, Some(at), MS + STANDS + i * 4 * MS, |_| None).is_none());
        }
        let next = At { key: 8, due: 36 * MS, ..at };
        let over = w.look(id, Some(next), 40 * MS, |key| (key == 7).then_some(36 * MS)).expect("it went on");
        assert!(w.stand.is_none());
        thread.join().unwrap();
        over
    }

    /// Windows' own word for a thread that sleeps, waits for an event and works: the numbers of the states and the reasons are
    /// not in the SDK, so they are held against threads whose state is known.
    #[test]
    fn a_stop_is_named_by_what_windows_says_of_the_thread() {
        // (The title's own `Sleep`: the standard library's waits for a timer's handle.)
        // SAFETY: a plain sleep.
        let (end, sleeps) = watched_while(200, || unsafe { Sleep(400) });
        assert_eq!((sleeps.why(), end), (Why::Timer, 36 * MS), "{:?}", sleeps.looks);
        assert_eq!((sleeps.looks.iter().map(|l| l.1).sum::<u32>(), sleeps.stack.as_deref()), (5, None));
        let told = sleeps.told("mixer", end, "");
        assert!(told.starts_with("who=mixer why=timer ms=35.0 at=in_its_sleep looks=waiting/DelayExecution:5 switched=0"), "{told}");

        // SAFETY: an event of the test's own, set and closed below.
        let event = unsafe { CreateEventW(std::ptr::null(), 1, 0, std::ptr::null()) } as usize;
        let (_, waits) = watched_while(200, move || {
            // SAFETY: as above.
            unsafe { WaitForSingleObject(event as _, 400) };
        });
        // SAFETY: as above.
        unsafe { (SetEvent(event as _), CloseHandle(event as _)) };
        assert_eq!(waits.why(), Why::Waits, "{:?}", waits.looks);
        assert!(waits.stack.as_ref().is_some_and(|s| s.contains("ntdll.dll+")), "{:?}", waits.stack);

        let (_, works) = watched_while(200, || {
            let began = Instant::now();
            while began.elapsed().as_millis() < 400 {
                std::hint::spin_loop();
            }
        });
        // (On a full PC it may stand ready now and then.)
        assert_eq!(works.why(), Why::Runs, "{:?}", works.looks);
    }

    #[test]
    fn the_processors_times_since_a_look_add_up() {
        let before = Processors::now();
        assert!(before.n >= std::thread::available_parallelism().unwrap().get().min(PROCESSORS));
        std::thread::sleep(std::time::Duration::from_millis(100));
        let after = Processors::now();
        let text = after.since(&before, Some(0));
        assert!(text.contains(&format!("/{} ", before.n)) && text.contains("on=cpu0 "), "{text}");
        // Made-up ones: two processors of 40 ms, one of them all interrupts.
        let mut of = [Times::default(); PROCESSORS];
        let zero = Processors { at: 0, n: 2, of };
        of[0] = Times { idle: 300_000, kernel: 350_000, user: 50_000, ..Times::default() };
        of[1] = Times { kernel: 400_000, dpc: 300_000, interrupt: 50_000, ..Times::default() };
        let text = Processors { at: 40 * MS, n: 2, of }.since(&zero, Some(1));
        assert_eq!(
            text,
            "over_ms=40.0 idle=38% kernel=12% user=6% interrupts=43.8% full=1/2 most_interrupts=cpu1:35.0ms deferred=30.0ms on=cpu1 on_idle=0.0 \
             on_kernel=5.0 on_user=0.0 on_interrupts=35.0"
        );
    }
}
