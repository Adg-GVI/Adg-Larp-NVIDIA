//! Which window is the game's, and whether it is the one in front: the one answer for everything
//! that takes keys, mouse or cursor only then (docs/topics/controls.md "The game's window").
//!
//! "A window of this process" is not that: Windows counts a console's window as the first process's
//! of that console. Started by a double click, larp is that process, so with the console in front
//! the game got the keys typed there and the cursor could be held in it.
#![allow(clippy::not_unsafe_ptr_arg_deref)] // window handles

use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::UI::WindowsAndMessaging as wm;
use windows_sys::core::{PCWSTR, w};

/// The property on every window the title makes, from its making to its end: `larp-hle`'s window
/// hook puts it there (`lifecycle.rs`; its value is the title's window procedure). `larp-gpu`
/// `host.rs` `title_window` and the trainer (`zrox-rt` `win32.rs`) look for the same name.
pub const MARK: PCWSTR = w!("larp.wndproc");

/// The property on larp's own window, which shows the picture when the title made none (`larp-gpu`
/// `host.rs` `make_window`). Not [`MARK`]: `title_window` takes the first window that has that one,
/// and a window the title makes later must win over larp's.
pub const FALLBACK_MARK: PCWSTR = w!("larp.fallback");

/// The window in front.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Front {
    /// The game's.
    Game(HWND),
    /// One that counts as this process's and is not the game's: the console larp was started in.
    Other(HWND),
    /// Another program's, or none.
    Elsewhere,
}

/// What is in front, from one question to Windows.
pub fn front() -> Front {
    // SAFETY: a plain query.
    let hwnd = unsafe { wm::GetForegroundWindow() };
    if is_game_window(hwnd) {
        Front::Game(hwnd)
    } else if of_this_process(hwnd) {
        Front::Other(hwnd)
    } else {
        Front::Elsewhere
    }
}

/// The game's window, if it is the one in front.
pub fn in_front() -> Option<HWND> {
    match front() {
        Front::Game(hwnd) => Some(hwnd),
        Front::Other(_) | Front::Elsewhere => None,
    }
}

/// Whether `hwnd` is the game's window: the title's, or larp's own in its place. This process's
/// only: another larp's windows have the properties too.
pub fn is_game_window(hwnd: HWND) -> bool {
    // SAFETY: plain queries (a null or stale handle has no property).
    of_this_process(hwnd) && [MARK, FALLBACK_MARK].into_iter().any(|name| !unsafe { wm::GetPropW(hwnd, name) }.is_null())
}

fn of_this_process(hwnd: HWND) -> bool {
    let mut process = 0;
    // SAFETY: a plain query (a null or stale handle leaves process 0).
    unsafe { wm::GetWindowThreadProcessId(hwnd, &mut process) };
    process == std::process::id()
}

/// `hwnd`'s class, for the log.
pub fn class_of(hwnd: HWND) -> String {
    let mut class = [0u16; 64];
    // SAFETY: room for `class.len()` characters.
    let n = unsafe { wm::GetClassNameW(hwnd, class.as_mut_ptr(), class.len() as i32) };
    String::from_utf16_lossy(&class[..n.max(0) as usize])
}
