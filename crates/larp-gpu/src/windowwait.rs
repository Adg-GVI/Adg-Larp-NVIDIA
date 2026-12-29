//! C3LOOSE (`docs/topics/workflow.md` "The window watch"): the title's window answers while the thread that owns it
//! waits.
//!
//! The title's Render thread owns the window and comes to its messages once a frame. Where it waits for longer (for
//! another thread's lock while the game loads, in its own park of that thread), Windows and every other program found a
//! window that did not respond. Its waits and sleeps go through larp (`larp-hle` `waits.rs`): on that thread alone they
//! have the messages *sent* to the window handled every [`LOOK_EVERY`], as `PeekMessage` does on its way. A posted
//! message (a key, a close) stays in the queue for the title's own pump. The title's window procedure is
//! `DefWindowProcA`, so none of its code runs in the middle of the wait.
//!
//! How long the title itself stayed away from its messages is still measured and said: `crate::windowwatch` tells an
//! answer given here ([`looks`]) from one of the title's, and sees the title's own pump between two asks ([`pumps`]).

use std::cell::Cell;
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering::Relaxed};
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{HANDLE, WAIT_OBJECT_0, WAIT_TIMEOUT};
use windows::Win32::System::Threading::{GetCurrentThreadId, INFINITE, WaitForSingleObject};
use windows::Win32::UI::WindowsAndMessaging::{
    MSG, MWMO_INPUTAVAILABLE, MsgWaitForMultipleObjectsEx, PM_NOREMOVE, PeekMessageW, QS_SENDMESSAGE,
};

/// The longest the window's thread waits or sleeps without looking for messages. A shorter wait, nearly every one, is
/// the title's plain one.
const LOOK_EVERY: Duration = Duration::from_millis(250);
/// The longest one wait lasts that a sent message ends.
const SLICE_MS: u32 = 1_000;

/// The thread that made the title's window: messages sent to it are handled on that thread alone (0: no window yet).
static OWNER: AtomicU32 = AtomicU32::new(0);
/// Times it looked, since the start.
static LOOKS: AtomicU64 = AtomicU64::new(0);
/// Times the title came to its messages on that thread, since the start.
static PUMPS: AtomicU64 = AtomicU64::new(0);

thread_local! {
    /// When this thread, the window's, last looked.
    static LOOKED: Cell<Option<Instant>> = const { Cell::new(None) };
}

/// The title made its window on this thread.
pub fn window_made() {
    // SAFETY: a plain query.
    OWNER.store(unsafe { GetCurrentThreadId() }, Relaxed);
}

/// Times the window's thread looked for messages from a wait or a sleep, since the start.
pub(crate) fn looks() -> u64 {
    LOOKS.load(Relaxed)
}

/// The title looked for its messages itself (its one `PeekMessageA`, FUN_1424846d0).
pub fn window_pumped() {
    if owns() {
        PUMPS.fetch_add(1, Relaxed);
    }
}

/// Times the title came to its messages, since the start.
pub(crate) fn pumps() -> u64 {
    PUMPS.load(Relaxed)
}

/// Whether this thread owns the title's window.
fn owns() -> bool {
    let owner = OWNER.load(Relaxed);
    // SAFETY: a plain query.
    owner != 0 && owner == unsafe { GetCurrentThreadId() }
}

/// Has the messages sent to this thread's window handled. All kinds are asked for and none is taken: only such a look
/// leaves posted messages where they are and tells Windows that the thread is alive.
fn look() {
    LOOKS.fetch_add(1, Relaxed);
    let mut message = MSG::default();
    // SAFETY: a look into this thread's own queue; `message` is ours.
    let _ = unsafe { PeekMessageW(&mut message, None, 0, 0, PM_NOREMOVE) };
    LOOKED.set(Some(Instant::now()));
}

/// How long until this thread has to look again (zero: now).
fn due_in() -> Duration {
    LOOKED.get().map_or(Duration::ZERO, |looked| LOOK_EVERY.saturating_sub(looked.elapsed()))
}

/// The title's `WaitForSingleObject(handle, ms)`, the same wait to its caller. The time of the last look is shared by
/// all of the thread's waits and sleeps: many short ones in a row are looked in as well.
pub fn window_wait(handle: usize, ms: u32) -> u32 {
    let handle = HANDLE(handle as *mut _);
    if ms == 0 || !owns() {
        // SAFETY: the title's own wait, passed on.
        return unsafe { WaitForSingleObject(handle, ms) }.0;
    }
    let begun = Instant::now();
    if due_in().is_zero() {
        look();
    }
    let slice = ms.min(due_in().as_millis() as u32 + 1);
    // SAFETY: the title's own wait, its first part.
    let first = unsafe { WaitForSingleObject(handle, slice) };
    if first != WAIT_TIMEOUT || slice == ms {
        return first.0;
    }
    loop {
        look();
        let left = match ms {
            INFINITE => SLICE_MS,
            _ => u128::from(ms).saturating_sub(begun.elapsed().as_millis()).min(u128::from(SLICE_MS)) as u32,
        };
        // SAFETY: the title's own handle; the wait also ends for a message sent to this thread's window.
        let over = unsafe { MsgWaitForMultipleObjectsEx(Some(&[handle]), left, QS_SENDMESSAGE, MWMO_INPUTAVAILABLE) };
        let sent = over.0 == WAIT_OBJECT_0.0 + 1;
        if !sent && (over != WAIT_TIMEOUT || left == 0) {
            return over.0;
        }
    }
}

/// The title slept on this thread: a row of short sleeps (its park, `Sleep(1)` until another thread is through) is
/// looked in too.
pub fn window_slept() {
    if owns() && due_in().is_zero() {
        look();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
    use windows::Win32::System::Threading::{CreateSemaphoreW, ReleaseSemaphore};
    use windows::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DestroyWindow, IsHungAppWindow, PM_REMOVE, PostMessageW, SMTO_BLOCK, SendMessageTimeoutW, WINDOW_EX_STYLE,
        WM_APP, WM_NULL, WS_OVERLAPPEDWINDOW, WS_VISIBLE,
    };

    /// One window's thread at a time: there is one [`OWNER`].
    static ONE: std::sync::Mutex<()> = std::sync::Mutex::new(());

    /// Frames of 550 ms, all but 10 ms of each in one wait: asked as the watch asks, the title is never away for a
    /// second, though most of the answers come from the wait. Once it pumps no more, it is.
    #[test]
    fn a_title_that_pumps_in_long_frames_is_not_away() {
        use crate::windowwatch::Asks;
        let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
        let (tx, rx) = std::sync::mpsc::channel();
        // SAFETY: a semaphore of the test's own, never closed before its last use.
        let semaphore = unsafe { CreateSemaphoreW(None, 0, 8, None) }.expect("a semaphore").0 as usize;
        let title = std::thread::spawn(move || {
            // SAFETY: a window of the system's static class on this thread, destroyed here.
            let hwnd = unsafe {
                CreateWindowExW(
                    WINDOW_EX_STYLE(0),
                    windows::core::w!("STATIC"),
                    windows::core::w!("c3loose frames test"),
                    WS_OVERLAPPEDWINDOW,
                    0,
                    0,
                    64,
                    64,
                    None,
                    None,
                    None,
                    None,
                )
            }
            .expect("a window");
            window_made();
            tx.send(hwnd.0 as usize).unwrap();
            for frame in 0..20 {
                if frame < 12 {
                    let mut message = MSG::default();
                    // SAFETY: this thread's own queue, as the title's pump goes through it.
                    while unsafe { PeekMessageW(&mut message, None, 0, 0, PM_REMOVE) }.as_bool() {}
                    window_pumped();
                } else if frame == 12 {
                    tx.send(0).unwrap();
                }
                std::thread::sleep(Duration::from_millis(10));
                assert_eq!(window_wait(semaphore, 540), WAIT_TIMEOUT.0);
            }
            tx.send(0).unwrap();
            // SAFETY: this thread's own window.
            let _ = unsafe { DestroyWindow(hwnd) };
        });
        let hwnd = HWND(rx.recv().unwrap() as *mut _);
        let (mut asks, mut in_waits, mut longest) = (Asks::default(), 0, Duration::ZERO);
        let mut pumping = None;
        loop {
            match rx.try_recv() {
                Ok(_) if pumping.is_none() => pumping = Some((longest, in_waits)),
                Ok(_) => break,
                Err(_) => {}
            }
            let (answered, by_title, silent) = asks.ask(hwnd);
            assert!(answered);
            in_waits += u32::from(!by_title);
            if !by_title {
                longest = longest.max(silent.unwrap_or_default());
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        title.join().unwrap();
        let (while_pumping, waits) = pumping.expect("frames without a pump");
        println!("away for {while_pumping:?} at most with a pump a frame ({waits} answers from waits), {longest:?} without");
        assert!(waits > 10 && while_pumping < Duration::from_millis(1_000), "{waits} answers from waits, {while_pumping:?}");
        assert!(longest > Duration::from_millis(3_000), "{longest:?}");
    }

    /// The window's thread waits for a semaphore nobody releases, sleeps in a row of 1 ms, waits in a row of 240 ms and
    /// waits without end until it is released: more than 5 s without a pump of its own. Every ask is answered, Windows
    /// never counts the window hung, the wait takes the semaphore once and ends when its time is up, and a posted
    /// message is still in the queue at the end.
    #[test]
    fn a_window_answers_while_its_thread_waits() {
        let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
        let (tx, rx) = std::sync::mpsc::channel();
        // SAFETY: a semaphore of the test's own, never closed before its last use.
        let semaphore = unsafe { CreateSemaphoreW(None, 0, 8, None) }.expect("a semaphore").0 as usize;
        let title = std::thread::spawn(move || {
            // SAFETY: a window of the system's static class on this thread, destroyed here.
            let hwnd = unsafe {
                CreateWindowExW(
                    WINDOW_EX_STYLE(0),
                    windows::core::w!("STATIC"),
                    windows::core::w!("c3loose wait test"),
                    WS_OVERLAPPEDWINDOW | WS_VISIBLE,
                    0,
                    0,
                    64,
                    64,
                    None,
                    None,
                    None,
                    None,
                )
            }
            .expect("a window");
            window_made();
            // SAFETY: a message posted to the window made above.
            unsafe { PostMessageW(Some(hwnd), WM_APP + 5, WPARAM(0), LPARAM(0)) }.expect("posted");
            tx.send(hwnd.0 as usize).unwrap();
            let begun = Instant::now();
            assert_eq!(window_wait(semaphore, 1_500), WAIT_TIMEOUT.0);
            assert!((1_450..1_900).contains(&(begun.elapsed().as_millis() as u64)), "{:?}", begun.elapsed());
            let begun = Instant::now();
            while begun.elapsed() < Duration::from_millis(1_500) {
                std::thread::sleep(Duration::from_millis(1));
                window_slept();
            }
            for _ in 0..8 {
                assert_eq!(window_wait(semaphore, 240), WAIT_TIMEOUT.0);
            }
            tx.send(0).unwrap();
            assert_eq!(window_wait(semaphore, INFINITE), WAIT_OBJECT_0.0);
            assert_eq!(window_wait(semaphore, 0), WAIT_OBJECT_0.0, "two were released, one was taken");
            assert_eq!(window_wait(semaphore, 0), WAIT_TIMEOUT.0);
            let mut message = MSG::default();
            // SAFETY: this thread's own queue and window.
            unsafe {
                assert!(PeekMessageW(&mut message, Some(hwnd), WM_APP + 5, WM_APP + 5, PM_REMOVE).as_bool(), "the posted message");
                let _ = DestroyWindow(hwnd);
            }
        });
        let hwnd = HWND(rx.recv().unwrap() as *mut _);
        let (mut asks, mut slowest, mut releases) = (0, Duration::ZERO, None);
        loop {
            let asked = Instant::now();
            // SAFETY: a message to the test's own window; no result asked for.
            let answered = unsafe { SendMessageTimeoutW(hwnd, WM_NULL, WPARAM(0), LPARAM(0), SMTO_BLOCK, 1_000, None) }.0 != 0;
            assert!(answered, "ask {asks}");
            // SAFETY: a plain query.
            assert!(!unsafe { IsHungAppWindow(hwnd) }.as_bool(), "ask {asks}");
            asks += 1;
            slowest = slowest.max(asked.elapsed());
            if releases.is_none() && rx.try_recv().is_ok() {
                releases = Some(Instant::now());
            }
            if releases.is_some_and(|at: Instant| at.elapsed() > Duration::from_millis(900)) {
                break;
            }
            std::thread::sleep(Duration::from_millis(40));
        }
        // SAFETY: the test's own semaphore.
        unsafe { ReleaseSemaphore(HANDLE(semaphore as *mut _), 2, None) }.expect("released");
        title.join().unwrap();
        println!("{asks} asks, all answered, the slowest after {} ms", slowest.as_millis());
        assert!(asks > 20 && slowest < Duration::from_millis(600), "{asks} asks, {slowest:?}");
    }
}
