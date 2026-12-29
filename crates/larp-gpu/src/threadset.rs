//! C3DROPIT: the title's thread set as DropItLikeItsHot runs it
//! (github.com/RicerBoy/DropItLikeItsHot, from GIMZZY's larp fork v3.0.0,
//! GPL-3.0-or-later; there `LARP_RECORD_SIDE`'s priority part,
//! `LARP_PRIORITY_BOOST=keep` and `LARP_DENORMALS=flush`), fitted to the
//! roles `crate::sixty` already has. `docs/topics/dropit-ports.md` "The
//! thread set". Three cuts, each switched while the run goes:
//!
//! - `side` ([`CUT_SIDE`]): the title's render thread, its recording threads
//!   and the companions that translate those threads' long items
//!   (`crate::defer`, `larp-rec-<n>`) run at the job pools' priority
//!   (highest, 2); nothing else is raised. Each gets its own priority back
//!   when the cut goes off.
//! - `wake` ([`CUT_WAKE`]): the title turns Windows' boost for waking threads
//!   off for the process once, at its start; with the cut it stays on.
//! - `denorm` ([`CUT_DENORM`]): title threads read denormal floats as zero
//!   ([`float_mode`]). The title itself sets flush-to-zero on each thread it
//!   makes (`FUN_1443a42e0`, called by its trampoline and at its start: MXCSR
//!   | 0x8900), so its results are flushed already; what it leaves on is
//!   denormal inputs, such as the samples a fading voice decodes to, and the
//!   layer's decoding thread, which has neither bit. A thread can set only
//!   its own mode: each does at its next blocking wait.
//!
//! [`step`] runs every 5 s and writes the lines (`c3dropit side:`, `wake:`,
//! `denorm:`, and those added with [`each_step`]) for the 5 s that end;
//! [`switched`] then makes what the next 5 s ask for.

use std::cell::Cell;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicI64, AtomicU8, AtomicU32, AtomicU64, Ordering::Relaxed};

use windows_sys::Win32::Foundation::{CloseHandle, HANDLE, STILL_ACTIVE};
use windows_sys::Win32::System::Threading::{
    GetCurrentProcess, GetCurrentProcessId, GetExitCodeThread, GetProcessIdOfThread, GetProcessPriorityBoost,
    GetThreadPriority, GetThreadPriorityBoost, OpenThread, SetProcessPriorityBoost, SetThreadPriority,
    THREAD_PRIORITY_HIGHEST, THREAD_QUERY_INFORMATION, THREAD_SET_INFORMATION,
};

use crate::sixty::{self, CUT_DENORM, CUT_SIDE, CUT_WAKE, Role, cut, cut_asked};

/// Lines other modules add to [`step`]'s.
static EACH_STEP: Mutex<Vec<fn()>> = Mutex::new(Vec::new());

/// Has `line` run with every [`step`].
pub fn each_step(line: fn()) {
    EACH_STEP.lock().unwrap_or_else(|e| e.into_inner()).push(line);
}

/// A cut's state over a line's window: on, off, or switched inside it.
pub struct Held(AtomicU8);

impl Held {
    #[allow(clippy::new_without_default)]
    pub const fn new() -> Self {
        Held(AtomicU8::new(2))
    }

    /// The window's state (`1`, `0`, `mixed`); the next window begins.
    pub fn over(&self, bit: sixty::Cuts) -> &'static str {
        let now = cut(bit);
        let before = self.0.swap(u8::from(now), Relaxed);
        // C3READY: the cuts change right after each line, so this window had what is on now.
        if let Some(mixed) = sixty::cuts_by_window() {
            return if mixed { "mixed" } else if now { "1" } else { "0" };
        }
        match (before, now) {
            (0, true) | (1, false) => "mixed",
            (_, true) => "1",
            (_, false) => "0",
        }
    }
}

/// Every 5 s (the sixty report, or without `LARP_SIXTY` the job workers'
/// keeper): the lines of the cuts the run asks for in any pass, for the 5 s
/// that end. C3CPU: before the cuts change, and [`switched`] after it
/// (until 2026-12-26 it was called here: with states every 5 s the
/// priorities and the boost held those of the 5 s before).
pub(crate) fn step() {
    if cut_asked(CUT_SIDE) {
        side_line();
    }
    if cut_asked(CUT_WAKE) {
        wake_line();
    }
    if cut_asked(CUT_DENORM) {
        denorm_line();
    }
    let lines: Vec<fn()> = EACH_STEP.lock().unwrap_or_else(|e| e.into_inner()).clone();
    lines.iter().for_each(|line| line());
}

/// What one call can switch (the priorities, the boost), as the cuts say now
/// (a bench pass or the next 5 s began), and again for threads made since.
pub(crate) fn switched() {
    if cut_asked(CUT_SIDE) {
        side();
    }
    if cut_asked(CUT_WAKE) {
        boost_as_asked();
    }
    if cut_asked(crate::sixty::CUT_STILL) {
        crate::background::as_asked(); // C3BV
    }
    if cut_asked(sixty::CUT_SIDES | sixty::CUT_HALVES) {
        crate::threadsides::as_asked(); // C4STEPS
    }
}

// The priorities (`side`).

/// A thread raised: our handle to it (while it is open its id is no other
/// thread's), the priority it goes back to, its class.
struct Raised {
    handle: usize,
    own: i32,
    class: &'static str,
}

static RAISED: Mutex<BTreeMap<u32, Raised>> = Mutex::new(BTreeMap::new());
/// Threads raised again after something set them lower; sets the host refused.
static AGAIN: AtomicU64 = AtomicU64::new(0);
static REFUSED: AtomicU64 = AtomicU64::new(0);

/// C3BV: `set` with the priority of its own that thread `tid` goes back to, if [`side`] has it raised, while
/// [`side`] can change neither.
pub(crate) fn with_own<R>(tid: u32, set: impl FnOnce(Option<i32>) -> R) -> R {
    let raised = RAISED.lock().unwrap_or_else(|e| e.into_inner());
    set(raised.get(&tid).map(|r| r.own))
}

/// Whether a thread at `priority` is raised: anything under highest (what
/// `GetThreadPriority` answers on an error is over it).
fn raised_from(priority: i32) -> bool {
    priority < THREAD_PRIORITY_HIGHEST
}

/// The threads [`CUT_SIDE`] raises, with their class.
fn record_side() -> Vec<(u32, &'static str)> {
    side_of(&sixty::role_threads().into_iter().collect(), &crate::defer::companions())
}

/// From the registry's roles and the companions (thread, the title thread it
/// works for, calls given to it): the title's render and recording threads,
/// and the companions of those threads that have been given a call.
fn side_of(roles: &HashMap<u32, Role>, companions: &[(u32, u32, u64)]) -> Vec<(u32, &'static str)> {
    let title = |tid: &u32| match roles.get(tid) {
        Some(Role::Render) => Some("render"),
        Some(Role::Recording) => Some("rec"),
        _ => None,
    };
    let mut out: Vec<(u32, &'static str)> = roles.keys().filter_map(|tid| Some((*tid, title(tid)?))).collect();
    out.extend(companions.iter().filter(|c| c.0 != 0 && c.2 > 0 && title(&c.1).is_some()).map(|c| (c.0, "comp")));
    out
}

/// With the cut the record side ([`record_side`]) at highest, each thread's
/// own priority kept (a newer one something has set since, if any); without,
/// every raised thread back at its own.
fn side() {
    let mut raised = RAISED.lock().unwrap_or_else(|e| e.into_inner());
    // (Read under the lock: a pass stores its cuts before it comes here, so
    // whoever is last in here acts on the newest.)
    if !cut(CUT_SIDE) {
        for r in std::mem::take(&mut *raised).into_values() {
            // SAFETY: our own handle with set rights.
            unsafe {
                if SetThreadPriority(r.handle as HANDLE, r.own) == 0 {
                    REFUSED.fetch_add(1, Relaxed);
                }
                CloseHandle(r.handle as HANDLE);
            }
        }
        return;
    }
    for (tid, class) in record_side() {
        if let Some(r) = raised.get_mut(&tid) {
            // SAFETY: our own handle with query and set rights.
            unsafe {
                let now = GetThreadPriority(r.handle as HANDLE);
                if raised_from(now) {
                    r.own = now;
                    AGAIN.fetch_add(1, Relaxed);
                    if SetThreadPriority(r.handle as HANDLE, THREAD_PRIORITY_HIGHEST) == 0 {
                        REFUSED.fetch_add(1, Relaxed);
                    }
                }
            }
            continue;
        }
        let Some(handle) = open_ours(tid, THREAD_SET_INFORMATION) else { continue };
        // (An id the registry kept may be a thread of ours once the title's is gone.)
        let larps = sixty::description(handle).starts_with("larp");
        // SAFETY: our own handle with query and set rights.
        unsafe {
            let own = GetThreadPriority(handle);
            if larps == (class == "comp") && raised_from(own) {
                if SetThreadPriority(handle, THREAD_PRIORITY_HIGHEST) != 0 {
                    raised.insert(tid, Raised { handle: handle as usize, own, class });
                    continue;
                }
                REFUSED.fetch_add(1, Relaxed);
            }
            CloseHandle(handle);
        }
    }
}

/// `count@priority` of each priority in `found`, most threads first.
fn spread(found: &BTreeMap<i32, u32>) -> String {
    let mut v: Vec<(i32, u32)> = found.iter().map(|(&p, &n)| (p, n)).collect();
    v.sort_by_key(|&(p, n)| (std::cmp::Reverse(n), p));
    v.iter().map(|(p, n)| format!("{n}@{p}")).collect::<Vec<_>>().join("+")
}

/// Thread `tid` with query rights and `rights`, to be closed; `None` unless it
/// runs and is this process's (the registry keeps the ids of threads that have
/// ended, and Windows gives an id out again, to any process).
pub(crate) fn open_ours(tid: u32, rights: u32) -> Option<HANDLE> {
    // SAFETY: plain open and queries; the handle is closed or handed on.
    unsafe {
        let handle = OpenThread(THREAD_QUERY_INFORMATION | rights, 0, tid);
        if handle.is_null() {
            return None;
        }
        let mut code = 0;
        let runs = GetExitCodeThread(handle, &mut code) != 0 && code == STILL_ACTIVE as u32;
        if runs && GetProcessIdOfThread(handle) == GetCurrentProcessId() {
            return Some(handle);
        }
        CloseHandle(handle);
    }
    None
}

/// What `ask` says of each of `threads` that still runs.
fn asked_of<T>(threads: impl Iterator<Item = u32>, ask: impl Fn(HANDLE) -> T) -> Vec<(u32, T)> {
    threads
        .filter_map(|tid| {
            let handle = open_ours(tid, 0)?;
            let answer = ask(handle);
            // SAFETY: our own handle.
            unsafe { CloseHandle(handle) };
            Some((tid, answer))
        })
        .collect()
}

/// How many of `low` (the side's threads under highest though the cut was on)
/// came to the side in the 5 s that end: those the line before did not see.
/// [`switched`] raises them right after the line, so one that `last` holds
/// already was missed.
fn joined(low: HashSet<u32>, last: &mut HashSet<u32>) -> u32 {
    let new = low.difference(last).count() as u32;
    *last = low;
    new
}

fn side_line() {
    static HELD: Held = Held::new();
    static LOW: Mutex<Option<HashSet<u32>>> = Mutex::new(None);
    let on = HELD.over(CUT_SIDE);
    let side: HashMap<u32, &'static str> = record_side().into_iter().collect();
    let mut class_of: BTreeMap<u32, &'static str> =
        sixty::role_threads().into_iter().map(|(tid, role)| (tid, sixty::role_name(role as usize))).collect();
    class_of.extend(side.iter().map(|(&tid, &class)| (tid, class)));
    let mut classes: BTreeMap<&'static str, BTreeMap<i32, u32>> = BTreeMap::new();
    let (mut there, mut high) = (0, 0);
    let mut low = HashSet::new();
    // SAFETY: a plain query through a handle with the right for it.
    for (tid, priority) in asked_of(class_of.keys().copied(), |h| unsafe { GetThreadPriority(h) }) {
        *classes.entry(class_of[&tid]).or_default().entry(priority).or_default() += 1;
        if side.contains_key(&tid) {
            there += 1;
            if priority >= THREAD_PRIORITY_HIGHEST {
                high += 1;
            } else if cut(CUT_SIDE) {
                low.insert(tid);
            }
        }
    }
    let new = joined(low, LOW.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_default());
    let mut own: BTreeMap<(&'static str, i32), u32> = BTreeMap::new();
    let raised = {
        let raised = RAISED.lock().unwrap_or_else(|e| e.into_inner());
        raised.values().for_each(|r| *own.entry((r.class, r.own)).or_default() += 1);
        raised.len()
    };
    let refused = REFUSED.swap(0, Relaxed);
    // With the cut every thread of the side but those just come is at highest; without it none is held raised.
    let ok = refused == 0 && if cut(CUT_SIDE) { high + new == there } else { raised == 0 };
    tracing::info!(
        target: "larp_gpu::dropit",
        "c3dropit side: on={on} {} | side={there} at_highest={high} new={new} raised={raised} own={} companions={} again={} \
         refused={refused} check={}",
        classes.iter().map(|(class, found)| format!("{class}={}", spread(found))).collect::<Vec<_>>().join(" "),
        if own.is_empty() {
            "-".to_owned()
        } else {
            own.iter().map(|((class, p), n)| format!("{class}:{n}@{p}")).collect::<Vec<_>>().join(",")
        },
        side.values().filter(|class| **class == "comp").count(),
        AGAIN.swap(0, Relaxed),
        if ok { "ok" } else { "off" },
    );
}

// The wake boost (`wake`).

/// What the title last asked `SetProcessPriorityBoost` for: 0 nothing yet, 1
/// the boost on, 2 off; its calls; those held.
static ASKED: AtomicU8 = AtomicU8::new(0);
static CALLS: AtomicU32 = AtomicU32::new(0);
static KEPT: AtomicU32 = AtomicU32::new(0);

/// The title asks this process's wake boost off (`disable`) or on
/// (`larp-hle` `placement.rs`). True: [`CUT_WAKE`] keeps it on, and the call
/// is answered done and not passed on.
pub fn title_boost(disable: bool) -> bool {
    ASKED.store(if disable { 2 } else { 1 }, Relaxed);
    CALLS.fetch_add(1, Relaxed);
    let keep = disable && cut(CUT_WAKE);
    if keep {
        KEPT.fetch_add(1, Relaxed);
    }
    keep
}

/// Whether this process's wake boost is on now.
fn boost_now() -> Option<bool> {
    let mut disabled = 0;
    // SAFETY: plain query of this process.
    (unsafe { GetProcessPriorityBoost(GetCurrentProcess(), &mut disabled) } != 0).then_some(disabled == 0)
}

/// Whether the boost should be on: as the title last asked, or on with the cut.
fn boost_wanted(asked: u8, keep: bool) -> bool {
    asked != 2 || keep
}

/// Makes the process's boost as the title asked, or on with [`CUT_WAKE`]
/// (Windows sets it for every thread the process has, and for those to come).
fn boost_as_asked() {
    // (The cut is read and the boost set by one thread at a time, as in [`side`].)
    static ONE: Mutex<()> = Mutex::new(());
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let asked = ASKED.load(Relaxed);
    if asked == 0 {
        return;
    }
    let want = boost_wanted(asked, cut(CUT_WAKE));
    if boost_now() != Some(want) {
        // SAFETY: plain set on this process.
        unsafe { SetProcessPriorityBoost(GetCurrentProcess(), i32::from(!want)) };
    }
}

fn wake_line() {
    static HELD: Held = Held::new();
    let on = HELD.over(CUT_WAKE);
    let asked = ASKED.load(Relaxed);
    let now = boost_now();
    let threads = asked_of(sixty::role_threads().into_iter().map(|t| t.0), |h| {
        let mut disabled = 0;
        // SAFETY: a plain query through a handle with the right for it.
        (unsafe { GetThreadPriorityBoost(h, &mut disabled) }) != 0 && disabled == 0
    });
    let boosted = threads.iter().filter(|t| t.1).count();
    let want = boost_wanted(asked, cut(CUT_WAKE));
    let ok = now == Some(want) && boosted == if want { threads.len() } else { 0 };
    tracing::info!(
        target: "larp_gpu::dropit",
        "c3dropit wake: on={on} title_asked={} title_calls={} held={} boost_now={} title_threads={} boosted={boosted} check={}",
        ["nothing", "on", "off"][usize::from(asked.min(2))],
        CALLS.load(Relaxed),
        KEPT.load(Relaxed),
        match now {
            Some(true) => "on",
            Some(false) => "off",
            None => "unknown",
        },
        threads.len(),
        if ok { "ok" } else { "off" },
    );
}

// Denormal floats (`denorm`).

/// MXCSR's denormals-are-zero bit (inputs): what the title's own setting
/// leaves out.
pub const DAZ: u32 = 0x0040;
/// With flush-to-zero (results): for a thread of the layer's, which has neither.
pub const FTZ_DAZ: u32 = 0x8000 | DAZ;

/// The run asks for [`CUT_DENORM`] in some pass ([`cuts_known`]).
static DENORM_ASKED: AtomicBool = AtomicBool::new(false);
/// Threads with the mode now: the title's, the layer's.
static WITH_MODE: [AtomicI64; 2] = [const { AtomicI64::new(0) }; 2];
/// Of the title's given the mode since the last line, those that had
/// flush-to-zero already; switches; threads found without what they were given.
static TITLE_FTZ: AtomicU64 = AtomicU64::new(0);
static SWITCHES: AtomicU64 = AtomicU64::new(0);
static LOST: AtomicU64 = AtomicU64::new(0);

/// The MXCSR bits this thread was given (0: none), and whose it is (of
/// [`WITH_MODE`]).
struct Given {
    bits: Cell<u32>,
    whose: Cell<usize>,
}

impl Drop for Given {
    fn drop(&mut self) {
        if self.bits.get() != 0 {
            WITH_MODE[self.whose.get()].fetch_sub(1, Relaxed);
        }
    }
}

thread_local! {
    static GIVEN: Given = const { Given { bits: Cell::new(0), whose: Cell::new(0) } };
}

/// The cuts asked for are read (`crate::sixty::cuts_init`).
pub(crate) fn cuts_known() {
    DENORM_ASKED.store(cut_asked(CUT_DENORM), Relaxed);
}

fn mxcsr() -> u32 {
    let mut csr = 0u32;
    // SAFETY: stores this thread's SSE control word.
    unsafe { std::arch::asm!("stmxcsr [{}]", in(reg) &raw mut csr, options(nostack)) };
    csr
}

fn set_mxcsr(csr: u32) {
    // SAFETY: loads this thread's SSE control word: the word read from it
    // with only its denormal bits changed (no exception is unmasked).
    unsafe { std::arch::asm!("ldmxcsr [{}]", in(reg) &raw const csr, options(nostack)) };
}

/// The calling thread's denormal bits as [`CUT_DENORM`] says: with the cut
/// `bits` on ([`DAZ`] for a title thread, [`FTZ_DAZ`] for one of ours), those
/// it did not have taken back once the cut is off. Called where a title
/// thread has waited (`larp-hle` `waits.rs`) and at each round of the
/// layer's audio decoder. One load when the run does not ask for the cut.
#[inline]
pub fn float_mode(bits: u32) {
    if DENORM_ASKED.load(Relaxed) {
        float_mode_now(bits, cut(CUT_DENORM));
    }
}

fn float_mode_now(bits: u32, on: bool) {
    // (A thread at its end keeps what it has.)
    let _ = GIVEN.try_with(|given| {
        let had = given.bits.get();
        if !on {
            if had != 0 {
                set_mxcsr(mxcsr() & !had);
                given.bits.set(0);
                WITH_MODE[given.whose.get()].fetch_sub(1, Relaxed);
                SWITCHES.fetch_add(1, Relaxed);
            }
            return;
        }
        let csr = mxcsr();
        if had != 0 {
            if csr & had != had {
                LOST.fetch_add(1, Relaxed);
                set_mxcsr(csr | had);
            }
            return;
        }
        let adds = bits & !csr;
        if adds == 0 {
            return;
        }
        set_mxcsr(csr | adds);
        let whose = usize::from(bits == FTZ_DAZ);
        given.bits.set(adds);
        given.whose.set(whose);
        WITH_MODE[whose].fetch_add(1, Relaxed);
        SWITCHES.fetch_add(1, Relaxed);
        if whose == 0 && csr & (FTZ_DAZ & !DAZ) != 0 {
            TITLE_FTZ.fetch_add(1, Relaxed);
        }
    });
}

fn denorm_line() {
    static HELD: Held = Held::new();
    let on = HELD.over(CUT_DENORM);
    let lost = LOST.swap(0, Relaxed);
    let (title, larps) = (WITH_MODE[0].load(Relaxed), WITH_MODE[1].load(Relaxed));
    tracing::info!(
        target: "larp_gpu::dropit",
        "c3dropit denorm: on={on} title_threads={title} larp_threads={larps} new_with_ftz={} switches={} lost={lost} check={}",
        TITLE_FTZ.swap(0, Relaxed),
        SWITCHES.swap(0, Relaxed),
        if lost == 0 && title >= 0 && larps >= 0 { "ok" } else { "off" },
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_record_side_and_its_companions_are_raised() {
        let roles: HashMap<u32, Role> = [
            (1, Role::Render),
            (2, Role::Recording),
            (3, Role::Recording),
            (4, Role::Submit),
            (5, Role::Jobs),
            (6, Role::TitleOther),
            (7, Role::Update),
            (8, Role::Relay),
        ]
        .into();
        // For a recording thread, for one that gave it nothing, for the submit thread, one not started.
        let companions = [(20, 2, 5), (21, 3, 0), (22, 4, 9), (0, 2, 9)];
        let mut side = side_of(&roles, &companions);
        side.sort_unstable();
        assert_eq!(side, [(1, "render"), (2, "rec"), (3, "rec"), (20, "comp")]);
        assert!(raised_from(0) && raised_from(1) && raised_from(-1));
        assert!(!raised_from(2) && !raised_from(15) && !raised_from(0x7fff_ffff));
    }

    /// C3CPU: a thread that came to the side since the last line is new
    /// once; one still low a line later was missed.
    #[test]
    fn a_thread_is_new_to_the_side_for_one_line() {
        let mut last = HashSet::new();
        assert_eq!(joined([2, 3].into(), &mut last), 2);
        assert_eq!(joined([3, 20].into(), &mut last), 1, "3 was missed");
        assert_eq!(joined([20].into(), &mut last), 0);
        assert_eq!(joined(HashSet::new(), &mut last), 0);
        assert_eq!(joined([20].into(), &mut last), 1, "raised in between, then low again");
    }

    #[test]
    fn priorities_are_spelled_by_count() {
        assert_eq!(spread(&[(-1, 13), (15, 1), (2, 1)].into()), "13@-1+1@2+1@15");
    }

    /// A thread that has ended and another process's thread are not ours to
    /// ask, whatever the registry kept of their ids.
    #[test]
    fn only_running_threads_of_this_process_are_asked() {
        use windows_sys::Win32::Foundation::INVALID_HANDLE_VALUE;
        use windows_sys::Win32::System::Diagnostics::ToolHelp::{
            CreateToolhelp32Snapshot, TH32CS_SNAPTHREAD, THREADENTRY32, Thread32First, Thread32Next,
        };
        use windows_sys::Win32::System::Threading::{GetCurrentThreadId, GetThreadId};
        // SAFETY: no arguments.
        let me = unsafe { GetCurrentThreadId() };
        let mut ids = vec![me];
        // An ended one, its handle kept so that its id stays its own.
        let ended = std::thread::spawn(|| {});
        let handle = std::os::windows::io::AsRawHandle::as_raw_handle(&ended) as HANDLE;
        while !ended.is_finished() {
            std::thread::yield_now();
        }
        // SAFETY: the handle `ended` still holds.
        unsafe { windows_sys::Win32::System::Threading::WaitForSingleObject(handle, 5_000) };
        // SAFETY: as above.
        ids.push(unsafe { GetThreadId(handle) });
        // SAFETY: a snapshot of the threads, walked and closed; those of other
        // processes that this user may open.
        let others = unsafe {
            let snap = CreateToolhelp32Snapshot(TH32CS_SNAPTHREAD, 0);
            assert_ne!(snap, INVALID_HANDLE_VALUE);
            let mut entry: THREADENTRY32 = std::mem::zeroed();
            entry.dwSize = size_of::<THREADENTRY32>() as u32;
            let mut others = Vec::new();
            let mut more = Thread32First(snap, &mut entry) != 0;
            while more && others.len() < 8 {
                if entry.th32OwnerProcessID != GetCurrentProcessId() {
                    let other = OpenThread(THREAD_QUERY_INFORMATION, 0, entry.th32ThreadID);
                    if !other.is_null() {
                        others.push(entry.th32ThreadID);
                        CloseHandle(other);
                    }
                }
                more = Thread32Next(snap, &mut entry) != 0;
            }
            CloseHandle(snap);
            others
        };
        assert!(!others.is_empty(), "no other process's thread can be opened");
        ids.extend(others);
        let asked: Vec<u32> = asked_of(ids.into_iter(), |_| ()).iter().map(|t| t.0).collect();
        assert_eq!(asked, [me]);
        drop(ended);
    }

    #[test]
    fn the_boost_follows_the_title_unless_the_cut_keeps_it() {
        assert!(boost_wanted(0, false) && boost_wanted(1, false));
        assert!(!boost_wanted(2, false));
        assert!(boost_wanted(2, true));
    }

    /// A denormal times one on this thread: kept, or zero.
    fn tiny() -> u32 {
        (std::hint::black_box(f32::from_bits(1)) * std::hint::black_box(1.0f32)).to_bits()
    }

    /// The mode goes on and off on the thread that asks, and leaves the bits
    /// a thread had before (the title's own flush-to-zero).
    #[test]
    fn the_float_mode_switches_and_leaves_the_threads_own_bits() {
        std::thread::spawn(|| {
            assert_eq!(mxcsr() & FTZ_DAZ, 0);
            assert_eq!(tiny(), 1);
            float_mode_now(FTZ_DAZ, true);
            assert_eq!(mxcsr() & FTZ_DAZ, FTZ_DAZ);
            assert_eq!(tiny(), 0);
            float_mode_now(FTZ_DAZ, true);
            float_mode_now(FTZ_DAZ, false);
            assert_eq!(mxcsr() & FTZ_DAZ, 0);
            assert_eq!(tiny(), 1);
        })
        .join()
        .unwrap();
        std::thread::spawn(|| {
            // As the title leaves its threads (`FUN_1443a42e0`).
            set_mxcsr(mxcsr() | 0x8900);
            float_mode_now(DAZ, true);
            assert_eq!(mxcsr() & FTZ_DAZ, FTZ_DAZ);
            assert_eq!(tiny(), 0);
            float_mode_now(DAZ, false);
            assert_eq!(mxcsr() & FTZ_DAZ, 0x8000);
        })
        .join()
        .unwrap();
    }
}
