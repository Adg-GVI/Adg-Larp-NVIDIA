//! CGBJ C3NORT round 3 (`docs/topics/ray-tracing-off.md` "The window watch"): the window the picture is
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
//!   not answered says how long the window has not answered, `IsHungAppWindow`, and the thread's
//!   stack (`crate::sixty::stack_text`: stopped only to read its registers and copy its stack,
//!   unwound from the copy); the first answer after says how long it was out. Episodes past
//!   [`SAID_MOST`] are counted only. Every 30 s ([`line`]) the counts since the start.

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
/// When the current episode's window last answered (none: it answers).
static OUT_SINCE: Mutex<Option<Instant>> = Mutex::new(None);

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

/// The first line of an episode: how long the window has not answered and what its thread is.
fn out_text(seconds: f64, thread: u32, creator: u32, hung: bool, stack: Option<&str>) -> String {
    let whose = if thread == creator { "the thread that made the swap chain" } else { "not the thread that made the swap chain" };
    let stack = stack.map_or_else(|| "not read".to_owned(), str::to_owned);
    format!(
        "window: its thread has not answered for {seconds:.1} s (thread {thread}, {whose} ({creator}); IsHungAppWindow \
         {hung}; its stack: {stack})"
    )
}

/// The line when the window answers again.
fn back_text(seconds: f64, thread: u32) -> String {
    format!("window: its thread answers again after {seconds:.1} s without an answer (thread {thread})")
}

/// The watch: every [`EVERY`], `WM_NULL` to the shown window.
fn watch() {
    use windows::Win32::System::Threading::{GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_BELOW_NORMAL};
    // SAFETY: our own thread, lowered (never raised).
    let _ = unsafe { SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_BELOW_NORMAL) };
    let mut answered_at = Instant::now();
    loop {
        std::thread::sleep(EVERY);
        let Some(hwnd) = crate::host::shown_window() else { continue };
        let mut result = 0usize;
        // SAFETY: a message to a window of this process (a stale handle fails); `result` is ours.
        let answered = unsafe { SendMessageTimeoutW(hwnd, WM_NULL, WPARAM(0), LPARAM(0), FLAGS, WAIT_MS, Some(&mut result)) }.0 != 0;
        let now = Instant::now();
        COUNTS[ASKS].fetch_add(1, Relaxed);
        let mut out = OUT_SINCE.lock().unwrap_or_else(|e| e.into_inner());
        if answered {
            if let Some(since) = out.take() {
                let ms = now.duration_since(since).as_millis() as u64;
                COUNTS[OUT_MS].fetch_add(ms, Relaxed);
                COUNTS[LONGEST_MS].fetch_max(ms, Relaxed);
                if COUNTS[EPISODES].load(Relaxed) <= SAID_MOST {
                    tracing::info!("{}", back_text(ms as f64 / 1000.0, describe(hwnd).0));
                }
            }
            answered_at = now;
            continue;
        }
        COUNTS[UNANSWERED].fetch_add(1, Relaxed);
        if out.is_some() {
            continue;
        }
        *out = Some(answered_at);
        drop(out);
        let episode = COUNTS[EPISODES].fetch_add(1, Relaxed) + 1;
        if episode > SAID_MOST {
            continue;
        }
        let thread = describe(hwnd).0;
        // SAFETY: a plain query of a window of this process.
        let hung = unsafe { IsHungAppWindow(hwnd) }.as_bool();
        let stack = (thread != 0).then(|| crate::sixty::stack_text(thread, FRAMES)).flatten();
        tracing::warn!(
            "{}",
            out_text(now.duration_since(answered_at).as_secs_f64(), thread, CREATOR.load(Relaxed), hung, stack.as_deref())
        );
    }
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
        "window watch since the start (CGBJ C3NORT): WM_NULL to the picture's window every 2 s, 1 s each"
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The episode's lines say the time, the thread and whose it is, and the stack or that it was
    /// not read.
    #[test]
    fn the_watch_says_how_long_and_which_thread() {
        let t = out_text(4.04, 7, 7, true, Some("title+0x1234 <- win32u+0x10"));
        assert_eq!(
            t,
            "window: its thread has not answered for 4.0 s (thread 7, the thread that made the swap chain (7); \
             IsHungAppWindow true; its stack: title+0x1234 <- win32u+0x10)"
        );
        let t = out_text(2.0, 7, 9, false, None);
        assert!(t.contains("not the thread that made the swap chain (9)") && t.ends_with("its stack: not read)"), "{t}");
        assert_eq!(back_text(12.25, 7), "window: its thread answers again after 12.2 s without an answer (thread 7)");
    }

    /// A window of the test's own, pumped by a thread of its own, is named with its thread and
    /// class, among the process's visible windows, and answers `WM_NULL`.
    #[test]
    fn a_pumped_window_is_named_and_answers() {
        use windows::Win32::UI::WindowsAndMessaging::{
            CW_USEDEFAULT, CreateWindowExW, DestroyWindow, DispatchMessageW, GetMessageW, MSG, PostQuitMessage,
            WINDOW_EX_STYLE, WS_OVERLAPPEDWINDOW, WS_VISIBLE,
        };
        let (tx, rx) = std::sync::mpsc::channel();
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
        let mut result = 0usize;
        // SAFETY: a message to the test's own window.
        let answered =
            unsafe { SendMessageTimeoutW(HWND(hwnd as *mut _), WM_NULL, WPARAM(0), LPARAM(0), FLAGS, WAIT_MS, Some(&mut result)) };
        assert_ne!(answered.0, 0, "the pumped window answers");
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
