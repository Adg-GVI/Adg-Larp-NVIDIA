//! CGBJ C3OPEN (docs/topics/workflow.md "The window watch"): the game apart from its console's window.
//!
//! Windows counts a classic console's window as a window of the first program in it: `larp.exe`, started by a
//! double click where conhost is the default (Windows 10). While that window is in front, NVIDIA's driver takes
//! the game for the program in front whose picture is not, and holds each `Present` for 300 ms and more (run
//! c3open2: 27 frames of 300 to 600 ms in 12 s; another program's window over the game: none). So the game runs
//! in a process of its own there, started with the same arguments, and this one keeps the console.
//! `LARP_CONSOLE_APART=0` lets it run here all the same (to compare).

use std::os::windows::process::CommandExt;
use std::time::Duration;
use windows::Win32::System::Console::{GetConsoleProcessList, GetConsoleWindow};
use windows::Win32::System::Threading::{GetCurrentProcess, GetPriorityClass};
use windows::Win32::UI::WindowsAndMessaging::{GetClassNameW, GetWindowThreadProcessId};

/// Runs this command line in a process of its own if the console's window counts as this process's, and gives
/// its exit code once every other program has left the console (a restart from the menu is a new one). `None`:
/// the game may run here.
pub(crate) fn apart() -> Option<i32> {
    if !window_is_ours() {
        return None;
    }
    if std::env::var("LARP_CONSOLE_APART").is_ok_and(|v| v.trim() == "0") {
        tracing::info!("console: the game stays in the console window's process, as asked (LARP_CONSOLE_APART=0)");
        return None;
    }
    let exe = std::env::current_exe().ok()?;
    // SAFETY: a plain query of this process. (`start /high larp.exe`: a new process has the normal class otherwise. 0,
    // no class known, asks for none.)
    let class = unsafe { GetPriorityClass(GetCurrentProcess()) };
    let mut game = match std::process::Command::new(exe).args(std::env::args_os().skip(1)).creation_flags(class).spawn() {
        Ok(game) => game,
        Err(e) => {
            tracing::warn!(%e, "console: the game does not start apart from the console's window; it runs beside it");
            return None;
        }
    };
    tracing::info!(pid = game.id(), "console: the game runs in a process of its own; this one keeps the console");
    let code = game.wait().ok().and_then(|s| s.code()).unwrap_or(1);
    // SAFETY: plain query; it answers how many there are however short the list is.
    while unsafe { GetConsoleProcessList(&mut [0; 2]) } > 1 {
        std::thread::sleep(Duration::from_millis(500));
    }
    Some(code)
}

/// Whether there is a classic console's window and Windows counts it as this process's. (Windows Terminal's
/// stand-in, `PseudoConsoleWindow`, has no size and never comes in front by the user's hand.)
fn window_is_ours() -> bool {
    let (mut name, mut process) = ([0u16; 32], 0);
    // SAFETY: plain queries of this process's console window (null without one: no name).
    let len = unsafe {
        let window = GetConsoleWindow();
        GetWindowThreadProcessId(window, Some(&mut process));
        GetClassNameW(window, &mut name)
    };
    process == std::process::id() && String::from_utf16_lossy(&name[..len.max(0) as usize]) == "ConsoleWindowClass"
}
