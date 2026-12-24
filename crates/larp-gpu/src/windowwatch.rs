//! CGBJ C3NORT round 3 (`docs/topics/workflow.md` "The window watch"): the window the picture is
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
//!   it was out, counted from that first ask (CGBJ C3OPEN). Episodes past [`SAID_MOST`] are counted
//!   only. Every 30 s ([`line`]) the counts since the start.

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
/// CGBJ C3OPEN: how soon it is asked again while it does not answer: an episode ends when it does.
const AGAIN: Duration = Duration::from_millis(100);
/// `SMTO_BLOCK | SMTO_ABORTIFHUNG`.
const FLAGS: SEND_MESSAGE_TIMEOUT_FLAGS = SEND_MESSAGE_TIMEOUT_FLAGS(1 | 2);
/// Episodes said with their lines; later ones are counted only.
const SAID_MOST: u64 = 8;
/// Frames of the window thread's stack in the first line of an episode.
const FRAMES: usize = 16;

/// The thread that made the swap chain.
static CREATOR: AtomicU32 = AtomicU32::new(0);
/// Asks, asks not answered, episodes (runs of unanswered asks), milliseconds out in ended episodes,
/// the longest ended episode's milliseconds.
static COUNTS: [AtomicU64; 5] = [const { AtomicU64::new(0) }; 5];
const ASKS: usize = 0;
const UNANSWERED: usize = 1;
const EPISODES: usize = 2;
const OUT_MS: usize = 3;
const LONGEST_MS: usize = 4;
/// When the current episode's first unanswered ask was sent (none: the window answers).
static OUT_SINCE: Mutex<Option<Instant>> = Mutex::new(None);

/// CGBJ C3OPEN: the frame (`crate::frame::current`) the title's last frame reset began in, or [`NO_RESET`].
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

/// The first line of an episode: how long the window has not answered the ask and what its thread is.
fn out_text(seconds: f64, thread: u32, creator: u32, hung: bool, stack: Option<&str>) -> String {
    let whose = if thread == creator { "the thread that made the swap chain" } else { "not the thread that made the swap chain" };
    let stack = stack.map_or_else(|| "not read".to_owned(), str::to_owned);
    format!(
        "window: its thread has not answered an ask for {seconds:.1} s (thread {thread}, {whose} ({creator}); IsHungAppWindow \
         {hung}; its stack: {stack})"
    )
}

/// The line when the window answers again.
fn back_text(seconds: f64, thread: u32) -> String {
    format!("window: its thread answers again after {seconds:.1} s without an answer (thread {thread})")
}

/// `WM_NULL` to `hwnd`: when it was sent, and whether it was answered within [`WAIT_MS`].
fn ask(hwnd: HWND) -> (Instant, bool) {
    let asked_at = Instant::now();
    let mut result = 0usize;
    // SAFETY: a message to a window of this process (a stale handle fails); `result` is ours.
    let answered = unsafe { SendMessageTimeoutW(hwnd, WM_NULL, WPARAM(0), LPARAM(0), FLAGS, WAIT_MS, Some(&mut result)) }.0 != 0;
    (asked_at, answered)
}

/// CGBJ C3OPEN: takes an ask, sent at `asked_at` and over at `now`, into the episode under way (`out`: when its first
/// unanswered ask was sent; an answer ends it). How long the window had not answered by `now`; `None`: it was not out. Counted
/// from that ask, not from the last answer, which lies up to [`EVERY`] before it: a thread silent for just over 1 s read
/// "3.0 s", and no episode less than 5.0 s.
fn out_for(out: &mut Option<Instant>, asked_at: Instant, now: Instant, answered: bool) -> Option<Duration> {
    let since = if answered { out.take() } else { Some(*out.get_or_insert(asked_at)) };
    since.map(|since| now.duration_since(since))
}

/// The watch: every [`EVERY`], `WM_NULL` to the shown window (every [`AGAIN`] while it does not answer).
fn watch() {
    use windows::Win32::System::Threading::{GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_BELOW_NORMAL};
    // SAFETY: our own thread, lowered (never raised).
    let _ = unsafe { SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_BELOW_NORMAL) };
    // CGBJ C3NORT errors77-check: whether the episode under way is the title's park, and whether
    // Windows' hung verdict in it was said; our parent read here, not first on the present thread.
    let (mut parked, mut hung_said) = (false, false);
    let _ = parent_process();
    // Whether an episode is under way.
    let mut was_out = false;
    loop {
        std::thread::sleep(if was_out { AGAIN } else { EVERY });
        let Some(hwnd) = crate::host::shown_window() else { continue };
        let (asked_at, answered) = ask(hwnd);
        COUNTS[ASKS].fetch_add(1, Relaxed);
        let silent = out_for(&mut OUT_SINCE.lock().unwrap_or_else(|e| e.into_inner()), asked_at, Instant::now(), answered);
        let begins = !was_out;
        was_out = !answered;
        if answered {
            if let Some(silent) = silent {
                let ms = silent.as_millis() as u64;
                COUNTS[OUT_MS].fetch_add(ms, Relaxed);
                COUNTS[LONGEST_MS].fetch_max(ms, Relaxed);
                if COUNTS[EPISODES].load(Relaxed) <= SAID_MOST {
                    tracing::info!("{}", back_text(ms as f64 / 1000.0, describe(hwnd).0));
                }
            }
            continue;
        }
        COUNTS[UNANSWERED].fetch_add(1, Relaxed);
        let seconds = silent.unwrap_or_default().as_secs_f64();
        if !begins {
            // CGBJ C3NORT errors77-check: a park that lasts until Windows counts the window hung (no
            // message for 5 s: its "Not Responding" ghost) is a fault the user sees: a WARN, once.
            // SAFETY: a plain query of a window of this process.
            if parked && !hung_said && unsafe { IsHungAppWindow(hwnd) }.as_bool() {
                hung_said = true;
                tracing::warn!(
                    "window: Windows counts it hung (IsHungAppWindow) in the title's park of its window thread, {seconds:.1} s \
                     without an answer"
                );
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
        let text = out_text(seconds, thread, CREATOR.load(Relaxed), hung, stack.as_deref());
        // CGBJ C3NORT errors77: the title parks its window thread on purpose (see [`TITLE_PARK`]);
        // errors77-check: not where Windows already counts the window hung ([`told_as_park`]).
        (parked, hung_said) = (stack.as_deref().is_some_and(title_parked), hung);
        if told_as_park(parked, hung) {
            tracing::info!("{text}; {PARKED}");
        } else {
            // CGBJ C3OPEN: a WARN in the title's frame reset too, said as such: how the reset's 1.5-3.2 s divide, and
            // how much of them is ours, is not known.
            let reset = if reset_on(RESET_IN.load(Relaxed), crate::frame::current()) { IN_RESET } else { "" };
            tracing::warn!("{text}{reset}");
        }
    }
}

/// CGBJ C3NORT errors77 (`docs/topics/workflow.md` "The window watch"): the title's own park of its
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
                      init step lets it go; it handles no message meanwhile), not a hang";

/// CGBJ C3NORT errors77-check: whether an episode's first line is the park's INFO: in the park and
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

/// CGBJ C3NORT errors77 (`docs/topics/core3-additions.md` "Frame generation waits for steady frames"):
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

/// CGBJ C3NORT errors77: the window over ours [`over_ours`] names, where one of another process is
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
    let c: [u64; 5] = std::array::from_fn(|i| COUNTS[i].load(Relaxed));
    if c[ASKS] == 0 {
        return;
    }
    let out_now = OUT_SINCE.lock().unwrap_or_else(|e| e.into_inner()).map(|since| since.elapsed().as_secs_f64());
    tracing::info!(
        asks = c[ASKS],
        unanswered = c[UNANSWERED],
        episodes = c[EPISODES],
        out_s = format_args!("{:.1}", c[OUT_MS] as f64 / 1000.0),
        longest_s = format_args!("{:.1}", c[LONGEST_MS] as f64 / 1000.0),
        out_now_s = format_args!("{:.1}", out_now.unwrap_or(0.0)),
        answers_now = out_now.is_none(),
        "window watch since the start (CGBJ C3NORT): WM_NULL to the picture's window every 2 s, 1 s each (every 0.1 s \
         while it does not answer)"
    );
}

/// CGBJ C3NORT fg73 (`docs/topics/core3-additions.md` "Frame generation waits for steady frames"):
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

/// CGBJ C3NORT errors77: whether the window in front, not ours, counts as over ours though the
/// z-order walk did not meet it above ours. c3nort76play: 11 of the 45 "FC feedback: 1" had
/// SearchHost.exe's CoreWindow (the Start menu, topmost at 0,502 858x890, on our monitor) in front,
/// shown and uncloaked, and counted no window over ours: the shell's windows lie in z-order bands of
/// their own, which `GetWindow(GW_HWNDNEXT)` from the top does not order above ours.
fn front_counts(front_is_ours: bool, shown: bool, overlapping: bool, walked: bool) -> bool {
    !front_is_ours && shown && overlapping && !walked
}

/// CGBJ C3NORT errors77-check: the process that owns `hwnd` (0: a stale handle).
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
    // CGBJ C3NORT errors76: the monitor's refresh, beside the title's rate in a stretch of one frame a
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
        // CGBJ C3NORT errors76: c3nort74play's 9 spells with SearchHost.exe in front counted no window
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

    /// CGBJ C3NORT fg73: a topmost window over ours is named with its process, class, topmost and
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
            // CGBJ C3NORT errors76: the monitor's refresh, read.
            let hz = text.split(" at ").nth(1).and_then(|s| s.split(" Hz").next()).and_then(|s| s.parse::<u32>().ok());
            assert!(hz.is_some_and(|f| f >= 24), "{text}");
            let exe = std::env::current_exe().unwrap().file_name().unwrap().to_string_lossy().into_owned();
            let named = format!("{exe} Static topmost 232,200 64x64");
            assert!(text.to_ascii_lowercase().contains(&named.to_ascii_lowercase()), "{text}");
            // The window beside ours is not over it (it may be named as the foreground, which is
            // the last window made).
            let over_part = text.split("over ours, top first: ").nth(1).unwrap_or("");
            assert!(!over_part.contains("400,200"), "{text}");
            // CGBJ C3NORT errors77-check: our own process's window over ours is named and counted in
            // the text, never as another program's ([`foreign_over_ours`]).
            let counted = text
                .split("over ours, top first: ")
                .nth(1)
                .and_then(|s| s.split(|c: char| !c.is_ascii_digit()).next())
                .and_then(|n| n.parse::<usize>().ok());
            assert!(counted.is_some_and(|n| foreign < n), "{foreign} of {counted:?}: {text}");
        }
    }

    /// CGBJ C3NORT errors77: c3nort76play's one unanswered episode ran the title's park (FUN_140126820);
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

    /// CGBJ C3NORT errors77: DLSS-G's focus as Streamline's `hasFocus` judges it: the foreground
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

    /// CGBJ C3NORT errors77: the window in front counts as over ours where shown over it and not met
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
        let t = out_text(4.04, 7, 7, true, Some("title+0x1234 <- win32u+0x10"));
        assert_eq!(
            t,
            "window: its thread has not answered an ask for 4.0 s (thread 7, the thread that made the swap chain (7); \
             IsHungAppWindow true; its stack: title+0x1234 <- win32u+0x10)"
        );
        let t = out_text(2.0, 7, 9, false, None);
        assert!(t.contains("not the thread that made the swap chain (9)") && t.ends_with("its stack: not read)"), "{t}");
        assert_eq!(back_text(12.25, 7), "window: its thread answers again after 12.2 s without an answer (thread 7)");
    }

    /// CGBJ C3OPEN: an episode's seconds count from its first unanswered ask, not from the last answer before it.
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

    /// CGBJ C3OPEN: the title's frame reset is on in its frame and the next, not before one and not after.
    #[test]
    fn a_frame_reset_is_on_for_two_frames() {
        assert!(!reset_on(NO_RESET, 0) && !reset_on(NO_RESET, 21_270));
        assert_eq!([21_270, 21_271, 21_272].map(|now| reset_on(21_270, now)), [true, true, false]);
    }

    /// A window of the test's own, pumped by a thread of its own, is named with its thread and
    /// class, among the process's visible windows, and answers `WM_NULL`; CGBJ C3OPEN: silent for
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
