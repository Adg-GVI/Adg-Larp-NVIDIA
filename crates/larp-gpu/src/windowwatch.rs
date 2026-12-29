//! C3NORT round 3 (`docs/topics/workflow.md` "The window watch"): the window the picture is
//! shown in, named when the swap chain is made, and whether its thread answers.
//!
//! Run c3nort5's window handled no message the whole run: the window mode posted at the swap
//! chain's making was never applied, the caption kept its first text, the bench needed 25 tries to
//! bring it in front, while the game ran. Nothing in the log named the window or its thread.
//!
//! - At the swap chain's making ([`shown`]): the window's handle, its thread, the thread that made
//!   the swap chain, its class, whose it is (the title's first visible top-level window, or ours),
//!   and the process's visible top-level windows then.
//! - A thread of ours (`larp-window-watch`, below normal priority: never raised) sends the window
//!   `WM_NULL` every 2 s with a 1 s timeout (`SMTO_ABORTIFHUNG | SMTO_BLOCK`): the first that is
//!   not answered says how long the window has not answered it, `IsHungAppWindow`, and the thread's
//!   stack (`crate::sixty::stack_text`: stopped only to read its registers and copy its stack,
//!   unwound from the copy); from then it is asked every 0.1 s, and the first answer says how long
//!   it was out, counted from that first ask (C3OPEN). Episodes past [`SAID_MOST`] are counted
//!   only. Every 30 s ([`line`]) the counts since the start.
//! - C3LOOSE: the thread's waits and sleeps answer for it (`crate::windowwait`), so the window
//!   responds; an ask answered there is not one the title came to, and a title away from its messages
//!   for more than 1 s is said as before, with who holds the lock it waits for ([`held`]) and, at its
//!   end, the modules loaded meanwhile.
//! - C3CPU: `Present` calls of 200 ms and more ([`present_took`], `docs/topics/workflow.md` "Pictures held at Present").

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering::Relaxed};
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetClassNameW, GetWindowThreadProcessId, IsHungAppWindow, IsWindowVisible, SEND_MESSAGE_TIMEOUT_FLAGS,
    SendMessageTimeoutW, WM_NULL,
};

/// How often the window is asked, and how long an ask waits.
const EVERY: Duration = Duration::from_secs(2);
const WAIT_MS: u32 = 1000;
/// C3OPEN: how soon it is asked again while it does not answer: an episode ends when it does.
const AGAIN: Duration = Duration::from_millis(100);
/// `SMTO_BLOCK | SMTO_ABORTIFHUNG`.
const FLAGS: SEND_MESSAGE_TIMEOUT_FLAGS = SEND_MESSAGE_TIMEOUT_FLAGS(1 | 2);
/// Episodes said with their lines; later ones are counted only.
const SAID_MOST: u64 = 8;
/// Frames of the window thread's stack in the first line of an episode.
const FRAMES: usize = 16;

/// The thread that made the swap chain.
static CREATOR: AtomicU32 = AtomicU32::new(0);
/// Asks, asks not answered, episodes (runs of asks the title did not come to for [`WAIT_MS`]),
/// milliseconds out in ended episodes, the longest ended episode's milliseconds, asks answered from a
/// wait or a sleep of the window's thread (`crate::windowwait`).
static COUNTS: [AtomicU64; 6] = [const { AtomicU64::new(0) }; 6];
const ASKS: usize = 0;
const UNANSWERED: usize = 1;
const EPISODES: usize = 2;
const OUT_MS: usize = 3;
const LONGEST_MS: usize = 4;
const IN_WAITS: usize = 5;
/// When the first ask the title has not come to since was sent (none: it came to the last one).
static OUT_SINCE: Mutex<Option<Instant>> = Mutex::new(None);

/// C3OPEN: the frame (`crate::frame::current`) the title's last frame reset began in, or [`NO_RESET`].
static RESET_IN: AtomicU64 = AtomicU64::new(NO_RESET);
const NO_RESET: u64 = u64::MAX;
/// What an episode's WARN adds while the title's frame reset is on ([`reset_on`]).
const IN_RESET: &str = "; during the title's frame reset, asked for by a changed setting";

/// The title's frame reset begins (`crate::dlss::resetting`), on the title's Render thread, which owns the window and
/// handles no message until the reset is through. Only a request a changed setting raised starts one (FUN_142473560
/// runs the reset's callbacks where `g_frame_reset_request` is set, and clears it).
pub(crate) fn frame_reset() {
    RESET_IN.store(crate::frame::current(), Relaxed);
}

/// Whether the reset begun in frame `begun` is on in frame `now`: in that frame and the next, which is long as well (the
/// user's play: 1809 ms, then 404 ms). No longer, or a later silence would be put down to it.
fn reset_on(begun: u64, now: u64) -> bool {
    begun != NO_RESET && now < begun + 2
}

/// A top-level window: its handle, its thread, its class, whether it is visible.
struct Window {
    hwnd: usize,
    thread: u32,
    class: String,
}

/// The window's thread and class.
fn describe(hwnd: HWND) -> (u32, String) {
    let mut name = [0u16; 128];
    // SAFETY: plain queries of a window handle (a stale one answers 0); room for the name.
    let (thread, n) = unsafe { (GetWindowThreadProcessId(hwnd, None), GetClassNameW(hwnd, &mut name)) };
    (thread, String::from_utf16_lossy(&name[..n.clamp(0, name.len() as i32) as usize]))
}

/// The process's visible top-level windows.
fn visible_windows() -> Vec<Window> {
    extern "system" fn visit(hwnd: HWND, found: LPARAM) -> windows::core::BOOL {
        let mut process = 0;
        // SAFETY: a window handle from the enumeration; `found` is ours.
        unsafe {
            GetWindowThreadProcessId(hwnd, Some(&mut process));
            if process == windows::Win32::System::Threading::GetCurrentProcessId() && IsWindowVisible(hwnd).as_bool() {
                (*(found.0 as *mut Vec<usize>)).push(hwnd.0 as usize);
            }
        }
        true.into()
    }
    let mut found: Vec<usize> = Vec::new();
    // SAFETY: the callback only pushes to `found`, which outlives the call.
    let _ = unsafe { EnumWindows(Some(visit), LPARAM(&raw mut found as isize)) };
    found
        .into_iter()
        .map(|hwnd| {
            let (thread, class) = describe(HWND(hwnd as *mut _));
            Window { hwnd, thread, class }
        })
        .collect()
}

/// The swap chain was made for `hwnd` on this thread: says which window it is, and starts the
/// watch (once). `ours`: the layer made the window (the title had no visible one).
pub(crate) fn shown(hwnd: HWND, ours: bool) {
    // SAFETY: a plain query.
    let creator = unsafe { windows::Win32::System::Threading::GetCurrentThreadId() };
    CREATOR.store(creator, Relaxed);
    let (thread, class) = describe(hwnd);
    let windows = visible_windows();
    let list: Vec<String> =
        windows.iter().map(|w| format!("{:#x} thread {} class {}", w.hwnd, w.thread, w.class)).collect();
    let same_thread = thread == creator;
    let whose = if ours { "ours (larp-window: the title had no visible window)" } else { "the title's (its first visible top-level window)" };
    let count = windows.len();
    tracing::info!(
        hwnd = format_args!("{:#x}", hwnd.0 as usize),
        thread,
        swap_chain_thread = creator,
        same_thread,
        class = %class,
        whose,
        visible_windows = count,
        windows = %list.join("; "),
        "window: the swap chain presents to this window (the title's main thread is not known to the layer)"
    );
    static STARTED: AtomicBool = AtomicBool::new(false);
    if !STARTED.swap(true, Relaxed)
        && let Err(e) = std::thread::Builder::new().name("larp-window-watch".into()).spawn(watch)
    {
        tracing::warn!(error = %e, "window: the watch thread did not start");
    }
}

/// The first line of an episode: how long the window has not answered the ask, or its thread's waits have `answered`
/// for the title, and what its thread is.
fn out_text(seconds: f64, thread: u32, creator: u32, answered: bool, hung: bool, stack: Option<&str>) -> String {
    let whose = if thread == creator { "the thread that made the swap chain" } else { "not the thread that made the swap chain" };
    let stack = stack.map_or_else(|| "not read".to_owned(), str::to_owned);
    let what = if answered {
        "its thread has not come to its messages for {} (its waits answer them)"
    } else {
        "its thread has not answered an ask for {}"
    };
    let what = what.replace("{}", &format!("{seconds:.1} s"));
    format!("window: {what} (thread {thread}, {whose} ({creator}); IsHungAppWindow {hung}; its stack: {stack})")
}

/// The line when the title comes to its messages again, with the modules `loaded` meanwhile.
fn back_text(seconds: f64, thread: u32, loaded: &[String]) -> String {
    let loaded = if loaded.is_empty() { String::new() } else { format!("; loaded meanwhile: {}", loaded.join(", ")) };
    format!("window: its thread answers again after {seconds:.1} s without an answer (thread {thread}{loaded})")
}

/// C3LOOSE: whether an ask the title did not come to begins an episode: one nobody answered (it waited
/// [`WAIT_MS`] itself, or Windows counts the window hung), or asks answered from the thread's waits for that long. (An
/// answer from a wait alone says little: the title may be back at its messages in the same frame.)
fn is_out(silent: Duration, answered: bool) -> bool {
    !answered || silent >= Duration::from_millis(u64::from(WAIT_MS))
}

/// C3LOOSE: the title's mutex (FUN_140004b40, title offsets [start, end)), a word whose upper half is the thread
/// that holds it (all ones: nobody).
const LOCKING: (usize, usize) = (0x4b40, 0x4c08);
/// Two such words its window thread waited for over a second at while the game loads (runs until 2026-12-27; the first in
/// fidlast2, 19 s): the list FUN_14525f3c0 copies, and the one of FUN_1414eabb0.
const TITLE_LOCKS: [usize; 2] = [0x999_a0f8, 0x999_a908];
/// FUN_14525f3c0, on the window's thread: it copies the list under the first of them.
const COPIES_LIST: (usize, usize) = (0x525_f3c0, 0x525_fb9d);
/// The title's blocking load: FUN_141c82b20 and FUN_141e10090 in it, `Sleep` until nothing asked for is left to load.
/// FUN_14059dd40 takes the same lock, runs it and only then lets go; no other function that takes the lock reaches it.
const LOADS: [(usize, usize); 2] = [(0x1c8_2b20, 0x1c8_2c29), (0x1e1_0090, 0x1e1_029e)];
/// What the episode's line says then ([`title_loads`]), while the thread's waits answer for the window. fidlast2 (19 s)
/// and c3loose3 (20 s) waited at this place; the second named the holder, in FUN_141e10090, and every ask was answered.
const LOADING: &str = "the title's own load (FUN_14059dd40 loads files with the lock held that FUN_14525f3c0 waits for), \
                       not a hang";

/// Whether the window's thread (its stack `waits`) waits for `lock` while the lock's holder (`does`) loads files.
fn title_loads(lock: usize, waits: &str, does: &str) -> bool {
    lock == TITLE_LOCKS[0] && runs(waits, COPIES_LIST) && LOADS.iter().any(|&load| runs(does, load))
}

/// The thread that holds the title mutex with this word.
fn holder(word: u64) -> Option<u32> {
    let thread = (word >> 32) as u32;
    (thread != 0 && thread != u32::MAX).then_some(thread)
}

/// Whether a frame of the title in `stack` ([`crate::sixty::stack_text`]) lies in `range`.
fn runs(stack: &str, range: (usize, usize)) -> bool {
    stack
        .split(" <- ")
        .filter_map(|frame| usize::from_str_radix(frame.strip_prefix("title+0x")?, 16).ok())
        .any(|at| (range.0..range.1).contains(&at))
}

/// C3LOOSE: where thread `waiter`, of this stack, waits for a mutex of the title's: who holds each of
/// [`TITLE_LOCKS`] and what that thread does, by its stack; and whether that is the title's own load ([`title_loads`]).
fn held(waiter: u32, stack: &str) -> (String, bool) {
    if !runs(stack, LOCKING) {
        return (String::new(), false);
    }
    let (mut said, mut loads) = (String::new(), false);
    for lock in TITLE_LOCKS {
        let Some(word) = crate::sixty::title_word(lock) else { continue };
        let Some(thread) = holder(word).filter(|&t| t != waiter) else { continue };
        let does = crate::sixty::stack_text(thread, 2 * FRAMES).unwrap_or_else(|| "not read".to_owned());
        said += &format!("; the lock title+{lock:#x} is held by thread {thread}, whose stack is: {does}");
        loads |= title_loads(lock, stack, &does);
    }
    (if said.is_empty() { "; none of the two locks known here is held".to_owned() } else { said }, loads)
}

/// The process's modules now.
fn modules() -> Vec<usize> {
    use windows_sys::Win32::System::ProcessStatus::K32EnumProcessModules;
    let mut found = vec![std::ptr::null_mut(); 1024];
    let mut bytes = 0u32;
    // SAFETY: this process's own handle; room for as many handles as said.
    let ok = unsafe {
        let process = windows_sys::Win32::System::Threading::GetCurrentProcess();
        K32EnumProcessModules(process, found.as_mut_ptr(), size_of_val(&found[..]) as u32, &mut bytes)
    };
    found.truncate(if ok == 0 { 0 } else { bytes as usize / size_of::<usize>() });
    found.into_iter().map(|module| module as usize).collect()
}

/// The files of the modules that are there now and were not `before`.
fn loaded_since(before: &[usize]) -> Vec<String> {
    use windows_sys::Win32::System::LibraryLoader::GetModuleFileNameW;
    let new = modules().into_iter().filter(|module| !before.contains(module));
    new.map(|module| {
        let mut name = [0u16; 512];
        // SAFETY: a module handle just listed (one unloaded since has no name); room for the name.
        let n = unsafe { GetModuleFileNameW(module as *mut _, name.as_mut_ptr(), name.len() as u32) } as usize;
        String::from_utf16_lossy(&name[..n.min(name.len())])
    })
    .collect()
}

/// `WM_NULL` to `hwnd`: when it was sent, and whether it was answered within [`WAIT_MS`].
fn ask(hwnd: HWND) -> (Instant, bool) {
    let asked_at = Instant::now();
    let mut result = 0usize;
    // SAFETY: a message to a window of this process (a stale handle fails); `result` is ours.
    let answered = unsafe { SendMessageTimeoutW(hwnd, WM_NULL, WPARAM(0), LPARAM(0), FLAGS, WAIT_MS, Some(&mut result)) }.0 != 0;
    (asked_at, answered)
}

/// C3OPEN: takes an ask, sent at `asked_at` and over at `now`, into the episode under way (`out`: when its first
/// unanswered ask was sent; an answer of the title's ends it). How long the window had not answered by `now`; `None`: it was not out. Counted
/// from that ask, not from the last answer, which lies up to [`EVERY`] before it: a thread silent for just over 1 s read
/// "3.0 s", and no episode less than 5.0 s.
fn out_for(out: &mut Option<Instant>, asked_at: Instant, now: Instant, answered: bool) -> Option<Duration> {
    let since = if answered { out.take() } else { Some(*out.get_or_insert(asked_at)) };
    since.map(|since| now.duration_since(since))
}

/// C3LOOSE: the asks, and whether the title came to its messages at each.
#[derive(Default)]
pub(crate) struct Asks {
    /// The title did not come to the last ask.
    away: bool,
    /// Its own pumps (`crate::windowwait::pumps`) when it last had: a pump between two asks ends its silence, though
    /// both asks were answered from its waits (a frame of 550 ms with 500 ms of it in one wait).
    pumps: u64,
    /// When the first ask it has not come to since was sent.
    out: Option<Instant>,
}

impl Asks {
    /// Asks the window once: whether it answered, whether the title came to its messages, and for how long it had not.
    pub(crate) fn ask(&mut self, hwnd: HWND) -> (bool, bool, Option<Duration>) {
        if !self.away {
            self.pumps = crate::windowwait::pumps();
        }
        let looks = crate::windowwait::looks();
        let (asked_at, answered) = ask(hwnd);
        // (no wait of its thread looked meanwhile: the title's own pump answered)
        let by_title = answered && (crate::windowwait::looks() == looks || crate::windowwait::pumps() != self.pumps);
        self.away = !by_title;
        (answered, by_title, out_for(&mut self.out, asked_at, Instant::now(), by_title))
    }
}

/// C3LOOSE: an episode said as the title's own wait ([`PARKED`], [`LOADING`]) is that for as long as the thread is in
/// it: looked at again every [`LOOK_AGAIN`], and at an ask nobody answered.
struct OwnWait {
    looked: Instant,
    /// Since when the thread has been elsewhere, still without coming to its messages.
    left: Option<Instant>,
}

/// How often the stack of a thread in the title's own wait is read again.
const LOOK_AGAIN: Duration = Duration::from_millis(500);

impl OwnWait {
    fn due(&self, now: Instant, answered: bool) -> bool {
        !answered || now.saturating_duration_since(self.looked) >= LOOK_AGAIN
    }

    /// Takes a look that found the thread `still` in the title's own wait or not, at an ask `answered` or not: whether it
    /// has been elsewhere for [`WAIT_MS`], as an episode of its own begins ([`is_out`]).
    fn over(&mut self, now: Instant, still: bool, answered: bool) -> bool {
        self.looked = now;
        if still {
            self.left = None;
            return false;
        }
        is_out(now.saturating_duration_since(*self.left.get_or_insert(now)), answered)
    }
}

/// The watch: every [`EVERY`], `WM_NULL` to the shown window (every [`AGAIN`] while the title does not come to it).
fn watch() {
    use windows::Win32::System::Threading::{GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_BELOW_NORMAL};
    // SAFETY: our own thread, lowered (never raised).
    let _ = unsafe { SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_BELOW_NORMAL) };
    // C3NORT errors77-check: whether the episode under way is the title's park (or its own load), and whether
    // Windows' hung verdict in it was said; our parent read here, not first on the present thread.
    let (mut parked, mut hung_said) = (false, false);
    let _ = parent_process();
    // The asks, and whether an episode is under way.
    let (mut asks, mut was_out) = (Asks::default(), false);
    let mut own = OwnWait { looked: Instant::now(), left: None };
    // The process's modules when the title last came to an ask.
    let mut known = modules();
    loop {
        std::thread::sleep(if asks.away { AGAIN } else { EVERY });
        let Some(hwnd) = crate::host::shown_window() else { continue };
        let (answered, by_title, silent) = asks.ask(hwnd);
        *OUT_SINCE.lock().unwrap_or_else(|e| e.into_inner()) = asks.out;
        COUNTS[ASKS].fetch_add(1, Relaxed);
        COUNTS[IN_WAITS].fetch_add(u64::from(answered && !by_title), Relaxed);
        COUNTS[UNANSWERED].fetch_add(u64::from(!answered), Relaxed);
        if by_title {
            if let Some(silent) = silent.filter(|_| was_out) {
                let ms = silent.as_millis() as u64;
                COUNTS[OUT_MS].fetch_add(ms, Relaxed);
                COUNTS[LONGEST_MS].fetch_max(ms, Relaxed);
                if COUNTS[EPISODES].load(Relaxed) <= SAID_MOST {
                    tracing::info!("{}", back_text(ms as f64 / 1000.0, describe(hwnd).0, &loaded_since(&known)));
                }
            }
            was_out = false;
            known = modules();
            continue;
        }
        let silent = silent.unwrap_or_default();
        if !was_out && !is_out(silent, answered) {
            continue;
        }
        let seconds = silent.as_secs_f64();
        let begins = !was_out;
        was_out = true;
        if !begins {
            // C3NORT errors77-check: a park that lasts until Windows counts the window hung (no
            // message for 5 s: its "Not Responding" ghost) is a fault the user sees: a WARN, once.
            // SAFETY: a plain query of a window of this process.
            if parked && !hung_said && unsafe { IsHungAppWindow(hwnd) }.as_bool() {
                hung_said = true;
                tracing::warn!(
                    "window: Windows counts it hung (IsHungAppWindow) in the title's own wait of its window thread, {seconds:.1} s \
                     without an answer"
                );
            }
            // C3LOOSE: no longer in it, and still not at its messages: said as any other episode, once.
            let now = Instant::now();
            if parked && !hung_said && own.due(now, answered) {
                let thread = describe(hwnd).0;
                let stack = (thread != 0).then(|| crate::sixty::stack_text(thread, FRAMES)).flatten();
                let (who, why) = stack.as_deref().map(|stack| title_wait(thread, stack, answered)).unwrap_or_default();
                if own.over(now, why.is_some(), answered) {
                    parked = false;
                    let text = out_text(seconds, thread, CREATOR.load(Relaxed), answered, false, stack.as_deref());
                    tracing::warn!("{text}{who}; {LEFT}");
                }
            }
            continue;
        }
        (parked, hung_said) = (false, false);
        let episode = COUNTS[EPISODES].fetch_add(1, Relaxed) + 1;
        if episode > SAID_MOST {
            continue;
        }
        let thread = describe(hwnd).0;
        // SAFETY: a plain query of a window of this process.
        let hung = unsafe { IsHungAppWindow(hwnd) }.as_bool();
        let stack = (thread != 0).then(|| crate::sixty::stack_text(thread, FRAMES)).flatten();
        let mut text = out_text(seconds, thread, CREATOR.load(Relaxed), answered, hung, stack.as_deref());
        let (who, why) = stack.as_deref().map(|stack| title_wait(thread, stack, answered)).unwrap_or_default();
        text += &who;
        // C3NORT errors77: the title parks its window thread on purpose (see [`TITLE_PARK`]);
        // errors77-check: not where Windows already counts the window hung ([`told_as_park`]).
        // C3LOOSE: nor its own load, where the window answers all the while.
        own = OwnWait { looked: Instant::now(), left: None };
        (parked, hung_said) = (why.is_some(), hung);
        if let Some(why) = why.filter(|_| told_as_park(parked, hung)) {
            tracing::info!("{text}; {why}");
        } else {
            // C3OPEN: a WARN in the title's frame reset too, said as such: how the reset's 1.5-3.2 s divide, and
            // how much of them is ours, is not known.
            let reset = if reset_on(RESET_IN.load(Relaxed), crate::frame::current()) { IN_RESET } else { "" };
            tracing::warn!("{text}{reset}");
        }
    }
}

/// C3NORT errors77 (`docs/topics/workflow.md` "The window watch"): the title's own park of its
/// window thread, as title offsets [start, end). FUN_143239250 (an init step) moves the title's
/// state word DAT_14745563c from 0 to 1 and waits for 3 (FUN_14597f150); the window thread's
/// FUN_144fd1b20 calls FUN_14011fa50, which lets three objects go (1 to 2, 2 to 3) and tail-calls
/// FUN_140126820(0): `Sleep(1)` until the state is 0 again, which FUN_143239250 sets
/// (FUN_1458cfad0) only after its work (FUN_142473850). Meanwhile the window handles no message.
/// c3nort76play's one unanswered episode (15 s, 5.0 s long, before the world): its thread's stack
/// ran `title+0x12683b` (in FUN_140126820) <- `title+0x4fd1b5f` (FUN_144fd1b20).
const TITLE_PARK: (usize, usize) = (0x12_6820, 0x12_6850);

/// What the episode's line says when its thread is in [`TITLE_PARK`].
const PARKED: &str = "the title's own park of its window thread (FUN_140126820: Sleep(1) until FUN_143239250's \
                      init step lets it go; the title comes to no message meanwhile), not a hang";

/// The end of the line when the thread has left such a wait and does not come to its messages.
const LEFT: &str = "it was in the title's own wait before, and is not any more";

/// C3LOOSE: who holds the lock that thread `thread` waits for ([`held`]), and whether its stack is a wait of the title's
/// own: the park, or the load while the thread's waits answer for the window.
fn title_wait(thread: u32, stack: &str, answered: bool) -> (String, Option<&'static str>) {
    let (who, loads) = held(thread, stack);
    (who, if title_parked(stack) { Some(PARKED) } else { (loads && answered).then_some(LOADING) })
}

/// C3NORT errors77-check: whether an episode's first line is the park's INFO: in the park and
/// not yet counted hung by Windows (`IsHungAppWindow`: 5 s without a message; c3nort76play's park
/// was not, at 3.0 s, 5.0 s in all). A park Windows counts hung shows the user a "Not Responding"
/// window: a WARN.
fn told_as_park(parked: bool, hung: bool) -> bool {
    parked && !hung
}

/// Whether the innermost frame of the title in `stack` ([`crate::sixty::stack_text`]: innermost first,
/// "module+0x..." joined by " <- ") lies in [`TITLE_PARK`].
fn title_parked(stack: &str) -> bool {
    stack
        .split(" <- ")
        .find_map(|frame| frame.strip_prefix("title+0x"))
        .and_then(|at| usize::from_str_radix(at, 16).ok())
        .is_some_and(|at| (TITLE_PARK.0..TITLE_PARK.1).contains(&at))
}

/// C3NORT errors77 (`docs/topics/core3-additions.md` "Frame generation waits for steady frames"):
/// whether the picture's window has the focus as DLSS-G judges it. sl.dlss_g 2.14.16's
/// `shouldInterpolate` (FUN_18004bca0, read with rea) shows no generated frame while Streamline's
/// `hasFocus` says no (`sl.extra` extra.cpp: the foreground window's process is ours, or our parent
/// process owns it) and logs "DLSS-G disabled: window not focused"; its retail build has no switch
/// to run without the focus (`runWhenNoFocus` is read only by the development build's JSON).
pub(crate) fn focused() -> bool {
    use windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow;
    let mut pid = 0u32;
    // SAFETY: plain queries of the foreground window's handle (null: none).
    unsafe {
        let foreground = GetForegroundWindow();
        if !foreground.0.is_null() {
            GetWindowThreadProcessId(foreground, Some(&mut pid));
        }
    }
    focus_of(pid, std::process::id(), parent_process())
}

/// [`focused`] from the foreground window's process id (0: none), ours and our parent's.
fn focus_of(foreground: u32, ours: u32, parent: Option<u32>) -> bool {
    foreground != 0 && (foreground == ours || parent == Some(foreground))
}

/// Our parent process's id, read once (none where the snapshot does not name ours).
fn parent_process() -> Option<u32> {
    static PARENT: std::sync::OnceLock<Option<u32>> = std::sync::OnceLock::new();
    *PARENT.get_or_init(|| {
        use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
        use windows_sys::Win32::System::Diagnostics::ToolHelp::{
            CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS,
        };
        let ours = std::process::id();
        // SAFETY: plain snapshot calls with a sized entry; the snapshot is closed here.
        unsafe {
            let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
            if snap == INVALID_HANDLE_VALUE {
                return None;
            }
            let mut entry: PROCESSENTRY32W = std::mem::zeroed();
            entry.dwSize = size_of::<PROCESSENTRY32W>() as u32;
            let mut more = Process32FirstW(snap, &mut entry) != 0;
            let mut parent = None;
            while more {
                if entry.th32ProcessID == ours {
                    parent = Some(entry.th32ParentProcessID);
                    break;
                }
                more = Process32NextW(snap, &mut entry) != 0;
            }
            CloseHandle(snap);
            parent
        }
    })
}

/// C3NORT errors77: the window over ours [`over_ours`] names, where one of another process is
/// (errors77-check: ours, the title's or larp's, never counts): what the desktop composes over the
/// picture, so that its presents cannot be independent flips.
pub(crate) fn foreign_over_ours() -> Option<String> {
    let ours = crate::host::shown_window()?;
    let (text, foreign) = look(ours);
    (foreign > 0).then_some(text)
}

/// Every 30 s in every build (`crate::hostmem`'s cadence), once the watch runs: its asks since the
/// start, those not answered, the episodes, the time out in ended episodes and the longest, and
/// whether the window answers now.
pub(crate) fn line() {
    let c: [u64; 6] = std::array::from_fn(|i| COUNTS[i].load(Relaxed));
    if c[ASKS] == 0 {
        return;
    }
    let out_now = OUT_SINCE.lock().unwrap_or_else(|e| e.into_inner()).map(|since| since.elapsed().as_secs_f64());
    tracing::info!(
        asks = c[ASKS],
        unanswered = c[UNANSWERED],
        answered_in_waits = c[IN_WAITS],
        episodes = c[EPISODES],
        out_s = format_args!("{:.1}", c[OUT_MS] as f64 / 1000.0),
        longest_s = format_args!("{:.1}", c[LONGEST_MS] as f64 / 1000.0),
        out_now_s = format_args!("{:.1}", out_now.unwrap_or(0.0)),
        answers_now = out_now.is_none(),
        "window watch since the start (C3NORT): WM_NULL to the picture's window every 2 s, 1 s each (every 0.1 s \
         while the title does not come to it; `answered_in_waits`: answered from a wait of its thread; `episodes`: 1 s or more)"
    );
}

/// C3NORT fg73 (`docs/topics/core3-additions.md` "Frame generation waits for steady frames"):
/// what may take the picture's window out of independent flip, said when the driver's flip
/// feedback changes (`crate::streamline`'s "FC feedback: 1" is `NVAPI_FLIP_CONFIG_FEEDBACK_NO_IFLIP`:
/// the presents are composed by the desktop). The window's rect against its monitor's, the
/// foreground window, and the visible, uncloaked windows above ours in z-order that overlap it
/// (each: its process's file, class, topmost, rect), at most [`OVER_MOST`].
pub fn over_ours() -> String {
    match crate::host::shown_window() {
        Some(ours) => over(ours),
        None => "no picture window yet".to_owned(),
    }
}

/// C3CPU: a `Present` as long as this is held: ours waits for nothing there (the pacing's waits are on the card's
/// queue, the title's frame limit elsewhere).
const HELD: Duration = Duration::from_millis(200);
/// The span they are counted over, and how many of them in it make the picture a held one: at two pictures of which one
/// is held (c3rr1, c3cpu1: 5 and 302 ms by turns, 3.6 pictures a second) a span has nine.
const HELD_SPAN: Duration = Duration::from_secs(5);
const HELD_N: u32 = 5;
/// Spans in a row after which the run is no use: `probes/Run.ps1` ends it at that line.
const HELD_LONG: u32 = 4;

/// `Present` calls over a span: all, the held ones, their time together and the longest's; and the held spans in a row.
#[derive(Default)]
struct Held {
    since: Option<Instant>,
    calls: u32,
    held: u32,
    all: Duration,
    longest: Duration,
    spans: u32,
}

/// What a span says: held (which span in a row it is, held calls, all calls, together, longest), or free again after so
/// many held spans.
#[derive(Debug, PartialEq)]
enum Span {
    Held { spans: u32, held: u32, calls: u32, all: Duration, longest: Duration },
    Free { after: u32 },
}

impl Held {
    /// A `Present` that returned at `now` after `took`.
    fn call(&mut self, now: Instant, took: Duration) -> Option<Span> {
        let since = *self.since.get_or_insert(now);
        self.calls += 1;
        if took >= HELD {
            self.held += 1;
            self.all += took;
            self.longest = self.longest.max(took);
        }
        if now.duration_since(since) < HELD_SPAN {
            return None;
        }
        let of = std::mem::take(self);
        self.since = Some(now);
        if of.held >= HELD_N {
            self.spans = of.spans + 1;
            return Some(Span::Held { spans: self.spans, held: of.held, calls: of.calls, all: of.all, longest: of.longest });
        }
        (of.spans > 0).then_some(Span::Free { after: of.spans })
    }
}

/// The desktop compositor's refreshes so far and their period in ms: whether the screen itself still beats.
fn refreshes() -> Option<(u64, f64)> {
    use windows::Win32::Graphics::Dwm::{DWM_TIMING_INFO, DwmGetCompositionTimingInfo};
    use windows_sys::Win32::System::Performance::QueryPerformanceFrequency;
    let mut info = DWM_TIMING_INFO { cbSize: size_of::<DWM_TIMING_INFO>() as u32, ..Default::default() };
    let mut hz = 0i64;
    // SAFETY: plain queries into structures of ours, sized as asked; no window: the whole desktop's.
    unsafe {
        DwmGetCompositionTimingInfo(HWND::default(), &mut info).ok()?;
        if QueryPerformanceFrequency(&mut hz) == 0 {
            return None;
        }
    }
    // (The structure is packed: copied out.)
    let (count, period) = (info.cRefresh, info.qpcRefreshPeriod);
    Some((count, period as f64 * 1e3 / hz as f64))
}

/// C3CPU: a `Present` of the picture's swap chain took so long (called at every one). In c3rr1 and c3cpu1 the driver
/// held every other one for 300 to 540 ms from the start on, and nothing in the log said what else was on the screen; in
/// c3cpu1 the card then stood and Windows reset it. Said for each span of [`HELD_SPAN`] while it lasts, with the windows
/// over ours and the screen's own beat.
pub(crate) fn present_took(took: Duration) {
    static HELD_NOW: Mutex<Option<(Held, Option<u64>)>> = Mutex::new(None);
    let mut at = HELD_NOW.lock().unwrap_or_else(|e| e.into_inner());
    let (held, beats) = at.get_or_insert_with(Default::default);
    match held.call(Instant::now(), took) {
        Some(Span::Held { spans, held, calls, all, longest }) => {
            let now = refreshes();
            let beat = match (now, beats.replace(now.map_or(0, |n| n.0))) {
                (Some((n, period)), Some(before)) if before > 0 => format!("{} refreshes since the last such line, {period:.2} ms each", n.saturating_sub(before)),
                (Some((_, period)), _) => format!("a refresh every {period:.2} ms"),
                (None, _) => "its refreshes not read".to_owned(),
            };
            tracing::warn!(
                held,
                calls,
                held_ms = all.as_millis() as u64,
                longest_ms = longest.as_millis() as u64,
                in_a_row = spans,
                focused = focused(),
                window = %over_ours(),
                screen = beat,
                "window: the picture is held at Present"
            );
            if spans == HELD_LONG {
                tracing::warn!("window: the picture has been held at Present for {} s", HELD_LONG * HELD_SPAN.as_secs() as u32);
            }
        }
        Some(Span::Free { after }) => {
            *beats = None;
            tracing::info!("window: the picture is free again at Present, after {after} held spans of {} s", HELD_SPAN.as_secs());
        }
        None => {}
    }
}

/// Windows above ours named in [`over_ours`] (all are counted); z-order steps looked at.
const OVER_MOST: usize = 8;
const STEPS_MOST: usize = 4096;

/// Whether two window rects overlap.
fn overlaps(a: &windows::Win32::Foundation::RECT, b: &windows::Win32::Foundation::RECT) -> bool {
    a.left < b.right && b.left < a.right && a.top < b.bottom && b.top < a.bottom
}

/// A rect as "left,top widthxheight".
fn rect_text(r: &windows::Win32::Foundation::RECT) -> String {
    format!("{},{} {}x{}", r.left, r.top, r.right - r.left, r.bottom - r.top)
}

/// The file name of the process that owns `hwnd` (its id where it cannot be read).
fn process_name(hwnd: HWND) -> String {
    use windows::Win32::System::Threading::{
        OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
    };
    let mut pid = 0u32;
    // SAFETY: plain queries of a window handle and of a process opened here, closed here; room for
    // the path.
    unsafe {
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        let Ok(process) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else {
            return format!("pid {pid}");
        };
        let mut path = [0u16; 520];
        let mut n = path.len() as u32;
        let named =
            QueryFullProcessImageNameW(process, PROCESS_NAME_WIN32, windows::core::PWSTR(path.as_mut_ptr()), &mut n).is_ok();
        let _ = windows::Win32::Foundation::CloseHandle(process);
        if !named {
            return format!("pid {pid}");
        }
        let full = String::from_utf16_lossy(&path[..(n as usize).min(path.len())]);
        full.rsplit('\\').next().unwrap_or(&full).to_owned()
    }
}

/// A window: its process's file, class, whether topmost, its rect.
fn window_text(hwnd: HWND, rect: &windows::Win32::Foundation::RECT) -> String {
    use windows::Win32::UI::WindowsAndMessaging::{GWL_EXSTYLE, GetWindowLongW, WS_EX_TOPMOST};
    // SAFETY: a plain query of a window handle (a stale one answers 0).
    let topmost = unsafe { GetWindowLongW(hwnd, GWL_EXSTYLE) } as u32 & WS_EX_TOPMOST.0 != 0;
    format!(
        "{} {}{} {}",
        process_name(hwnd),
        describe(hwnd).1,
        if topmost { " topmost" } else { "" },
        rect_text(rect)
    )
}

/// [`over_ours`] for the window `ours`.
fn over(ours: HWND) -> String {
    look(ours).0
}

/// C3NORT errors77: whether the window in front, not ours, counts as over ours though the
/// z-order walk did not meet it above ours. c3nort76play: 11 of the 45 "FC feedback: 1" had
/// SearchHost.exe's CoreWindow (the Start menu, topmost at 0,502 858x890, on our monitor) in front,
/// shown and uncloaked, and counted no window over ours: the shell's windows lie in z-order bands of
/// their own, which `GetWindow(GW_HWNDNEXT)` from the top does not order above ours.
fn front_counts(front_is_ours: bool, shown: bool, overlapping: bool, walked: bool) -> bool {
    !front_is_ours && shown && overlapping && !walked
}

/// C3NORT errors77-check: the process that owns `hwnd` (0: a stale handle).
fn pid_of(hwnd: HWND) -> u32 {
    let mut pid = 0u32;
    // SAFETY: a plain query of a window handle; `pid` is ours.
    unsafe { GetWindowThreadProcessId(hwnd, Some(&mut pid)) };
    pid
}

/// [`over`]'s text, and how many windows of other processes overlap ours over it (the one in front
/// counted by [`front_counts`]). errors77-check: a window of our own process (the title's, larp's)
/// over the picture is named in the text but not counted here: it is ours to fix, never "another
/// program's window" ([`foreign_over_ours`]).
fn look(ours: HWND) -> (String, usize) {
    use windows::Win32::Foundation::RECT;
    use windows::Win32::Graphics::Dwm::{DWMWA_CLOAKED, DwmGetWindowAttribute};
    use windows::Win32::Graphics::Gdi::{GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow};
    use windows::Win32::UI::WindowsAndMessaging::{
        GW_HWNDNEXT, GetForegroundWindow, GetTopWindow, GetWindow, GetWindowRect, IsIconic,
    };
    use windows::Win32::Graphics::Gdi::{DEVMODEW, ENUM_CURRENT_SETTINGS, EnumDisplaySettingsW, MONITORINFOEXW};
    let mut rect = RECT::default();
    let mut info = MONITORINFOEXW {
        monitorInfo: MONITORINFO { cbSize: size_of::<MONITORINFOEXW>() as u32, ..Default::default() },
        ..Default::default()
    };
    let mut mode = DEVMODEW { dmSize: size_of::<DEVMODEW>() as u16, ..Default::default() };
    // SAFETY: plain queries of window and monitor handles (a stale one answers an error or 0); the
    // structures are ours, sized as asked (MONITORINFOEXW's size tells GetMonitorInfoW to fill the
    // device's name too); the device name is the terminated one it filled.
    let (monitor, foreground, hz) = unsafe {
        let _ = GetWindowRect(ours, &mut rect);
        let monitor =
            GetMonitorInfoW(MonitorFromWindow(ours, MONITOR_DEFAULTTONEAREST), (&raw mut info).cast::<MONITORINFO>()).as_bool();
        let hz = monitor
            && EnumDisplaySettingsW(windows::core::PCWSTR(info.szDevice.as_ptr()), ENUM_CURRENT_SETTINGS, &mut mode).as_bool();
        (monitor.then_some(info.monitorInfo.rcMonitor), GetForegroundWindow(), hz.then_some(mode.dmDisplayFrequency))
    };
    // C3NORT errors76: the monitor's refresh, beside the title's rate in a stretch of one frame a
    // present (DLSS-G's generated frame is dropped where it would come too close to the real one).
    let monitor_text = match monitor {
        Some(m) => format!(
            "monitor {} at {}, covered whole: {}",
            rect_text(&m),
            hz.map_or_else(|| "? Hz".to_owned(), |f| format!("{f} Hz")),
            m == rect
        ),
        None => "monitor not read".to_owned(),
    };
    // errors77: the one in front, not ours: its rect, whether shown, whether over ours ([`front_counts`]).
    let mut front: Option<(HWND, RECT, bool, bool)> = None;
    let foreground_text = if foreground == ours {
        "ours".to_owned()
    } else if foreground.0.is_null() {
        "none".to_owned()
    } else {
        let mut r = RECT::default();
        let mut cloaked = 0u32;
        // SAFETY: plain queries of a window handle; `cloaked` is ours, 4 bytes as asked.
        let (visible, cloaked) = unsafe {
            let _ = GetWindowRect(foreground, &mut r);
            let visible = IsWindowVisible(foreground).as_bool();
            let cloaked = DwmGetWindowAttribute(foreground, DWMWA_CLOAKED, (&raw mut cloaked).cast(), 4).is_ok() && cloaked != 0;
            (visible, cloaked)
        };
        front = Some((foreground, r, visible && !cloaked, overlaps(&r, &rect)));
        // C3NORT errors76: c3nort74play's 9 spells with SearchHost.exe in front counted no window
        // over ours: whether the one in front is shown at all.
        format!(
            "{}{}{}",
            window_text(foreground, &r),
            if visible { "" } else { " hidden" },
            if cloaked { " cloaked" } else { "" }
        )
    };
    let mut above = Vec::new();
    let mut overlapping = 0usize;
    let mut foreign = 0usize;
    let ours_pid = std::process::id();
    let mut front_walked = false;
    // SAFETY: plain queries of window handles walked down the desktop's z-order from its top to ours.
    let mut next = unsafe { GetTopWindow(None) }.ok();
    let mut steps = 0;
    while let Some(w) = next {
        steps += 1;
        if w == ours || steps > STEPS_MOST {
            break;
        }
        front_walked |= front.is_some_and(|(f, ..)| f == w);
        let mut r = RECT::default();
        let mut cloaked = 0u32;
        // SAFETY: plain queries of a window handle; `cloaked` is ours, 4 bytes as asked.
        let shown = unsafe {
            IsWindowVisible(w).as_bool()
                && !IsIconic(w).as_bool()
                && GetWindowRect(w, &mut r).is_ok()
                && !(DwmGetWindowAttribute(w, DWMWA_CLOAKED, (&raw mut cloaked).cast(), 4).is_ok() && cloaked != 0)
        };
        if shown && overlaps(&r, &rect) {
            overlapping += 1;
            foreign += usize::from(pid_of(w) != ours_pid);
            if above.len() < OVER_MOST {
                above.push(window_text(w, &r));
            }
        }
        // SAFETY: as above.
        next = unsafe { GetWindow(w, GW_HWNDNEXT) }.ok();
    }
    if let Some((f, r, shown, over)) = front
        && front_counts(f == ours, shown, over, front_walked)
    {
        overlapping += 1;
        foreign += usize::from(pid_of(f) != ours_pid);
        if above.len() < OVER_MOST {
            above.push(format!("{} (in front; the z-order walk did not meet it above ours)", window_text(f, &r)));
        }
    }
    let text = format!(
        "ours {} ({monitor_text}); foreground: {foreground_text}; over ours, top first: {overlapping}{}{}",
        rect_text(&rect),
        if above.is_empty() { String::new() } else { format!(": {}", above.join(" | ")) },
        if steps > STEPS_MOST { " (z-order not walked to ours)" } else { "" }
    );
    (text, foreign)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// C3CPU: c3cpu1's presents (5 and 302 ms by turns) are a held picture from the first span on, said once a
    /// span; a long one among many (a start's, a menu's) is none, and the first span without says it is over.
    #[test]
    fn presents_held_by_turns_are_a_held_picture() {
        let mut held = Held::default();
        let start = Instant::now();
        let mut now = start;
        let mut said = Vec::new();
        let ms = Duration::from_millis;
        while now - start < Duration::from_secs(21) {
            for took in [ms(5), ms(302)] {
                now += took + ms(120);
                said.extend(held.call(now, took));
            }
        }
        assert_eq!(said.len(), HELD_LONG as usize, "{said:?}");
        assert!(said.iter().enumerate().all(|(i, s)| matches!(s, Span::Held { spans, held: 8..=10, longest, .. }
            if *spans == i as u32 + 1 && *longest == ms(302))), "{said:?}");
        said.clear();
        for n in 0..1000 {
            let took = if n == 600 { ms(700) } else { ms(1) };
            now += took + ms(15);
            said.extend(held.call(now, took));
        }
        assert_eq!(said, [Span::Free { after: HELD_LONG }]);
        assert!(refreshes().is_some_and(|(n, period)| n > 0 && (1.0..60.0).contains(&period)));
    }

    /// C3NORT fg73: a topmost window over ours is named with its process, class, topmost and
    /// rect; one beside it is not.
    #[test]
    fn a_window_over_ours_is_named() {
        use windows::Win32::Foundation::RECT;
        use windows::Win32::UI::WindowsAndMessaging::{
            CreateWindowExW, DestroyWindow, WINDOW_EX_STYLE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP, WS_VISIBLE,
        };
        let r = |l, t, w, h| RECT { left: l, top: t, right: l + w, bottom: t + h };
        assert!(overlaps(&r(0, 0, 10, 10), &r(5, 5, 10, 10)));
        assert!(!overlaps(&r(0, 0, 10, 10), &r(10, 0, 10, 10)));
        assert_eq!(rect_text(&r(-8, 4, 100, 50)), "-8,4 100x50");
        // SAFETY: windows of the system's static class on this thread, destroyed here.
        unsafe {
            let make = |ex: WINDOW_EX_STYLE, x: i32| {
                CreateWindowExW(
                    ex | WS_EX_TOOLWINDOW,
                    windows::core::w!("STATIC"),
                    windows::core::w!("c3nort fg73 test"),
                    WS_POPUP | WS_VISIBLE,
                    x,
                    200,
                    64,
                    64,
                    None,
                    None,
                    None,
                    None,
                )
                .expect("a window")
            };
            let ours = make(WINDOW_EX_STYLE(0), 200);
            let over_it = make(WS_EX_TOPMOST, 232);
            let beside = make(WS_EX_TOPMOST, 400);
            let (text, foreign) = look(ours);
            let _ = DestroyWindow(beside);
            let _ = DestroyWindow(over_it);
            let _ = DestroyWindow(ours);
            assert!(text.starts_with("ours 200,200 64x64 (monitor "), "{text}");
            // C3NORT errors76: the monitor's refresh, read.
            let hz = text.split(" at ").nth(1).and_then(|s| s.split(" Hz").next()).and_then(|s| s.parse::<u32>().ok());
            assert!(hz.is_some_and(|f| f >= 24), "{text}");
            let exe = std::env::current_exe().unwrap().file_name().unwrap().to_string_lossy().into_owned();
            let named = format!("{exe} Static topmost 232,200 64x64");
            assert!(text.to_ascii_lowercase().contains(&named.to_ascii_lowercase()), "{text}");
            // The window beside ours is not over it (it may be named as the foreground, which is
            // the last window made).
            let over_part = text.split("over ours, top first: ").nth(1).unwrap_or("");
            assert!(!over_part.contains("400,200"), "{text}");
            // C3NORT errors77-check: our own process's window over ours is named and counted in
            // the text, never as another program's ([`foreign_over_ours`]).
            let counted = text
                .split("over ours, top first: ")
                .nth(1)
                .and_then(|s| s.split(|c: char| !c.is_ascii_digit()).next())
                .and_then(|n| n.parse::<usize>().ok());
            assert!(counted.is_some_and(|n| foreign < n), "{foreign} of {counted:?}: {text}");
        }
    }

    /// C3NORT errors77: c3nort76play's one unanswered episode ran the title's park (FUN_140126820);
    /// a stack with another title frame innermost, or none of the title's, is no park.
    #[test]
    fn the_title_s_own_park_of_its_window_thread_is_known_by_its_stack() {
        let seen = "ntdll+0x1623d4 <- ntdll+0xd0fd4 <- kernelbase+0x8b9c1 <- larp+0x85cd5b <- title+0x12683b <- \
                    title+0x4fd1b5f <- title+0x4fd1ae5 <- kernel32+0x2dda7 <- ntdll+0x7ee4c";
        assert!(title_parked(seen));
        assert!(!title_parked("ntdll+0x1623d4 <- kernelbase+0x8b9c1 <- title+0x4fd1b5f <- title+0x12683b"));
        assert!(!title_parked("ntdll+0x1623d4 <- larp+0x85cd5b <- kernel32+0x2dda7"));
        assert!(!title_parked("title+0x126850 <- title+0x4fd1b5f"), "past FUN_140126820's end");
        assert!(title_parked("title+0x126820"));
        // errors77-check: a park Windows already counts hung ("Not Responding") stays a WARN.
        assert!(told_as_park(true, false));
        assert!(!told_as_park(true, true));
        assert!(!told_as_park(false, false));
    }

    /// C3NORT errors77: DLSS-G's focus as Streamline's `hasFocus` judges it: the foreground
    /// window's process is ours or our parent; no foreground window is no focus.
    #[test]
    fn the_focus_is_judged_as_streamline_judges_it() {
        assert!(focus_of(5, 5, Some(9)));
        assert!(focus_of(9, 5, Some(9)), "our parent's window in front");
        assert!(!focus_of(7, 5, Some(9)));
        assert!(!focus_of(0, 5, Some(0)), "no window in front");
        assert!(!focus_of(7, 5, None));
        // The test's own parent process (cargo's test runner) is found.
        let parent = parent_process();
        assert!(parent.is_some_and(|p| p != 0 && p != std::process::id()), "{parent:?}");
    }

    /// C3NORT errors77: the window in front counts as over ours where shown over it and not met
    /// by the z-order walk above ours (c3nort76play: SearchHost.exe's Start menu); never ours, never
    /// twice.
    #[test]
    fn the_window_in_front_over_ours_counts_once() {
        assert!(front_counts(false, true, true, false));
        assert!(!front_counts(true, true, true, false));
        assert!(!front_counts(false, false, true, false));
        assert!(!front_counts(false, true, false, false));
        assert!(!front_counts(false, true, true, true), "already counted by the walk");
    }

    /// The episode's lines say the time, the thread and whose it is, and the stack or that it was
    /// not read.
    #[test]
    fn the_watch_says_how_long_and_which_thread() {
        let t = out_text(4.04, 7, 7, false, true, Some("title+0x1234 <- win32u+0x10"));
        assert_eq!(
            t,
            "window: its thread has not answered an ask for 4.0 s (thread 7, the thread that made the swap chain (7); \
             IsHungAppWindow true; its stack: title+0x1234 <- win32u+0x10)"
        );
        let t = out_text(2.0, 7, 9, false, false, None);
        assert!(t.contains("not the thread that made the swap chain (9)") && t.ends_with("its stack: not read)"), "{t}");
        let t = out_text(1.2, 7, 9, true, false, None);
        assert!(t.starts_with("window: its thread has not come to its messages for 1.2 s (its waits answer them) (thread 7, "), "{t}");
        assert_eq!(back_text(12.25, 7, &[]), "window: its thread answers again after 12.2 s without an answer (thread 7)");
        let t = back_text(1.0, 7, &["a.dll".to_owned(), "b.dll".to_owned()]);
        assert!(t.ends_with("(thread 7; loaded meanwhile: a.dll, b.dll)"), "{t}");
    }

    /// C3LOOSE: an ask nobody answered begins an episode at once; asks answered from the thread's waits do when the
    /// title has not come to its messages for a second.
    #[test]
    fn an_answer_from_a_wait_is_not_the_title_s() {
        let ms = Duration::from_millis;
        assert!(is_out(ms(1_001), false) && is_out(ms(3), false));
        assert!(!is_out(ms(0), true) && !is_out(ms(900), true));
        assert!(is_out(ms(1_000), true));
    }

    /// C3LOOSE: a load that is the title's own for 1.4 s, then a wait of another kind before the title comes to its
    /// messages: a fault of its own once it has lasted a second, or at the first ask nobody answers.
    #[test]
    fn the_title_s_own_wait_does_not_cover_the_next_one() {
        let began = Instant::now();
        let at = |ms: u64| began + Duration::from_millis(ms);
        let new = || OwnWait { looked: began, left: None };
        let mut own = new();
        assert!(!own.due(at(400), true) && own.due(at(500), true) && own.due(at(100), false));
        assert!(!own.over(at(500), true, true) && !own.over(at(1_000), true, true));
        assert!(!own.over(at(1_500), false, true) && !own.over(at(2_000), false, true));
        assert!(own.over(at(2_500), false, true));
        // back in it between two looks: the other wait's time starts again
        let mut own = new();
        assert!(!own.over(at(500), false, true) && !own.over(at(1_000), true, true) && !own.over(at(1_600), false, true));
        assert!(own.over(at(2_600), false, true));
        assert!(new().over(at(300), false, false));
        assert_eq!(title_wait(7, "ntdll+0x1623d4 <- title+0x12683b", true), (String::new(), Some(PARKED)));
        assert_eq!(title_wait(7, "ntdll+0x1623d4 <- title+0x22159f8", true), (String::new(), None));
    }

    /// C3LOOSE: fidlast2's WARN at 19 s waits for a mutex of the title's; the word's upper half is its holder.
    #[test]
    fn a_title_lock_names_its_holder() {
        let waits = "ntdll+0x161dd4 <- kernelbase+0x1be9f <- larp+0x9d8771 <- title+0x56a0d <- title+0x4e7f358 <- title+0x6259 <- \
                     title+0xa7c3f3 <- title+0x4bd6 <- title+0x525f413 <- title+0x41e972";
        assert!(runs(waits, LOCKING));
        assert!(!runs("ntdll+0x4bd6 <- title+0x12683b <- title+0x4fd1b5f", LOCKING));
        assert_eq!(holder(0xffff_ffff_0000_0000), None, "free");
        assert_eq!(holder(0), None, "not made yet");
        assert_eq!(holder(0x0000_a098_0000_0002), Some(0xa098));
        assert_eq!(held(7, "title+0x12683b"), (String::new(), false));
        // c3loose3's holder; the other lock, another waiter and another holder are none of the title's own load.
        let loads = "ntdll+0x1623d4 <- ntdll+0xd0fd4 <- kernelbase+0x8b9c1 <- larp+0xe1f885 <- larp+0xd37bab <- title+0x1e10287";
        assert!(title_loads(TITLE_LOCKS[0], waits, loads));
        assert!(title_loads(TITLE_LOCKS[0], waits, "ntdll+0x1623d4 <- title+0x22159f8 <- title+0x1c82bc5 <- title+0x59de80"));
        assert!(!title_loads(TITLE_LOCKS[1], waits, loads));
        assert!(!title_loads(TITLE_LOCKS[0], "ntdll+0x161dd4 <- title+0x4bd6 <- title+0x12683b", loads));
        assert!(!title_loads(TITLE_LOCKS[0], waits, "ntdll+0x1623d4 <- title+0x59de80 <- title+0x1e1029e"));
    }

    /// C3LOOSE: a module loaded between two looks is named by its file.
    #[test]
    fn a_module_loaded_meanwhile_is_named() {
        let before = modules();
        assert!(before.len() > 3);
        // SAFETY: a system library, unused by the tests otherwise.
        let module = unsafe { windows_sys::Win32::System::LibraryLoader::LoadLibraryW(windows_sys::w!("msimg32.dll")) };
        assert!(!module.is_null());
        let loaded = loaded_since(&before);
        assert!(
            before.contains(&(module as usize)) || loaded.iter().any(|name| name.to_ascii_lowercase().ends_with("msimg32.dll")),
            "{loaded:?}"
        );
    }

    /// C3OPEN: an episode's seconds count from its first unanswered ask, not from the last answer before it.
    #[test]
    fn an_episode_counts_from_its_unanswered_ask() {
        let start = Instant::now();
        let at = |ms: u64| start + Duration::from_millis(ms);
        let ms = |d: Option<Duration>| d.map(|d| d.as_millis());
        let mut out = None;
        // Answered at 0 s; silent when asked at 2 s, for 1.8 s: 1.0 s at the first line, 1.8 s at its end.
        assert_eq!(ms(out_for(&mut out, at(0), at(1), true)), None);
        assert_eq!(ms(out_for(&mut out, at(2_000), at(3_000), false)), Some(1_000));
        assert_eq!(ms(out_for(&mut out, at(3_100), at(3_800), true)), Some(1_800));
        assert_eq!(ms(out_for(&mut out, at(5_800), at(5_801), true)), None, "the episode is over");
    }

    /// C3OPEN: the title's frame reset is on in its frame and the next, not before one and not after.
    #[test]
    fn a_frame_reset_is_on_for_two_frames() {
        assert!(!reset_on(NO_RESET, 0) && !reset_on(NO_RESET, 21_270));
        assert_eq!([21_270, 21_271, 21_272].map(|now| reset_on(21_270, now)), [true, true, false]);
    }

    /// A window of the test's own, pumped by a thread of its own, is named with its thread and
    /// class, among the process's visible windows, and answers `WM_NULL`; C3OPEN: silent for
    /// 1.8 s, it is out for that long.
    #[test]
    fn a_pumped_window_is_named_and_answers() {
        use windows::Win32::UI::WindowsAndMessaging::{
            CW_USEDEFAULT, CreateWindowExW, DestroyWindow, DispatchMessageW, GetMessageW, MSG, PostQuitMessage,
            WINDOW_EX_STYLE, WS_OVERLAPPEDWINDOW, WS_VISIBLE,
        };
        const SILENT: u32 = windows::Win32::UI::WindowsAndMessaging::WM_APP + 1;
        let (tx, rx) = std::sync::mpsc::channel();
        let (silent_tx, silent_rx) = std::sync::mpsc::channel();
        let pump = std::thread::spawn(move || {
            // SAFETY: a window of the system's static class on this thread, pumped here until it quits.
            unsafe {
                let hwnd = CreateWindowExW(
                    WINDOW_EX_STYLE(0),
                    windows::core::w!("STATIC"),
                    windows::core::w!("c3nort watch test"),
                    WS_OVERLAPPEDWINDOW | WS_VISIBLE,
                    CW_USEDEFAULT,
                    CW_USEDEFAULT,
                    64,
                    64,
                    None,
                    None,
                    None,
                    None,
                )
                .expect("a window");
                tx.send((hwnd.0 as usize, windows::Win32::System::Threading::GetCurrentThreadId())).unwrap();
                let mut msg = MSG::default();
                while GetMessageW(&mut msg, None, 0, 0).as_bool() {
                    if msg.message == SILENT {
                        silent_tx.send(()).unwrap();
                        std::thread::sleep(Duration::from_millis(1_800));
                    }
                    if msg.message == windows::Win32::UI::WindowsAndMessaging::WM_APP {
                        let _ = DestroyWindow(hwnd);
                        PostQuitMessage(0);
                    }
                    DispatchMessageW(&msg);
                }
            }
        });
        let (hwnd, thread) = rx.recv().unwrap();
        let (found, class) = describe(HWND(hwnd as *mut _));
        assert_eq!(found, thread);
        assert_eq!(class.to_ascii_lowercase(), "static");
        assert!(visible_windows().iter().any(|w| w.hwnd == hwnd && w.thread == thread));
        assert!(ask(HWND(hwnd as *mut _)).1, "the pumped window answers");
        // SAFETY: a message to the test's own thread.
        unsafe { windows::Win32::UI::WindowsAndMessaging::PostThreadMessageW(thread, SILENT, WPARAM(0), LPARAM(0)) }
            .expect("posted");
        silent_rx.recv().unwrap();
        let mut out = None;
        let silent = loop {
            let (asked_at, answered) = ask(HWND(hwnd as *mut _));
            let silent = out_for(&mut out, asked_at, Instant::now(), answered);
            if answered {
                break silent;
            }
            std::thread::sleep(AGAIN);
        };
        assert!(silent.is_some_and(|d| (1.6..2.4).contains(&d.as_secs_f64())), "{silent:?}");
        // SAFETY: a message to the test's own thread's window.
        unsafe {
            windows::Win32::UI::WindowsAndMessaging::PostThreadMessageW(
                thread,
                windows::Win32::UI::WindowsAndMessaging::WM_APP,
                WPARAM(0),
                LPARAM(0),
            )
        }
        .expect("posted");
        pump.join().unwrap();
    }
}
