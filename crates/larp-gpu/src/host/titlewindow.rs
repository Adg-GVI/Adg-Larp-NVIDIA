// SPDX-License-Identifier: GPL-3.0-or-later
//! The window the picture is presented to, where the title has none: made and pumped on a thread of its own; its messages for
//! the input side, Alt+Enter, and the change between a window and the whole screen. A part of `host.rs`.

use super::*;

/// What the input side (`larp-hle` gameinput's mouse and keyboard) does
/// with a window message: `Some(result)` when it handled it (the procedure
/// returns that), `None` to go on.
pub type WindowInput = fn(hwnd: *mut std::ffi::c_void, message: u32, wparam: usize, lparam: isize) -> Option<isize>;

static WINDOW_INPUT: std::sync::OnceLock<WindowInput> = std::sync::OnceLock::new();

/// Sets the input side's handler of window messages, once.
pub fn on_window_input(f: WindowInput) {
    let _ = WINDOW_INPUT.set(f);
}

/// For the procedure of a window (the title's, through `larp-hle`, or
/// ours), after [`alt_enter`]: what the input side made of `message`.
pub fn window_input(hwnd: *mut std::ffi::c_void, message: u32, wparam: usize, lparam: isize) -> Option<isize> {
    WINDOW_INPUT.get().and_then(|f| f(hwnd, message, wparam, lparam))
}

/// A window of the given client size, owned by its own message thread.
pub(super) fn window(width: u32, height: u32) -> windows::core::Result<HWND> {
    let (sender, receiver) = std::sync::mpsc::channel();
    std::thread::Builder::new()
        .name("larp-window".into())
        .spawn(move || {
            let made = make_window(width, height);
            let ok = made.is_ok();
            let _ = sender.send(made.map(|h| h.0 as usize));
            if ok {
                pump();
            }
        })
        .map_err(|_| windows::core::Error::empty())?;
    let hwnd = receiver
        .recv()
        .map_err(|_| windows::core::Error::empty())??;
    Ok(HWND(hwnd as *mut _))
}

extern "system" fn window_proc(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if alt_enter(hwnd.0, message, wparam.0, lparam.0) {
        return LRESULT(0);
    }
    if let Some(handled) = window_input(hwnd.0, message, wparam.0, lparam.0) {
        return LRESULT(handled);
    }
    // SAFETY: the default handling for our window.
    unsafe { DefWindowProcW(hwnd, message, wparam, lparam) }
}

/// For the procedure of a window (the title's, through `larp-hle`, or
/// ours), before anything else sees `message`: true if it is Alt+Enter in
/// the window the picture is shown in, which then goes no further. The key
/// switches that window between how it was and a borderless window over
/// its monitor ([`switch_borderless`]). The swap chain is not touched: its
/// buffers keep the title's size and stretch to the window, as they do to
/// a window of any size, so neither the copy into them nor frame
/// generation (made for the picture's size) is told anything.
pub fn alt_enter(hwnd: *mut std::ffi::c_void, message: u32, wparam: usize, lparam: isize) -> bool {
    // C3DISPLAY: the settings' window mode, on the window's thread.
    if message == WM_WINDOW_MODE && hwnd as usize == SHOWN_IN.load(Ordering::Acquire) {
        apply_window_mode(HWND(hwnd));
        return true;
    }
    // Alt held: bit 29 of the key's flags.
    const ALT: isize = 1 << 29;
    // The key was already down: a repeat.
    const REPEAT: isize = 1 << 30;
    const VK_RETURN: usize = 0x0D;
    let enter = match message {
        WM_SYSKEYDOWN => wparam == VK_RETURN,
        // The character the key makes, which the default procedure would
        // turn into the window menu's key.
        WM_SYSCHAR => wparam == usize::from(b'\r'),
        _ => false,
    };
    if !enter || lparam & ALT == 0 || hwnd as usize != SHOWN_IN.load(Ordering::Acquire) {
        return false;
    }
    if message == WM_SYSKEYDOWN && lparam & REPEAT == 0 {
        switch_borderless(HWND(hwnd));
    }
    true
}

/// C3DISPLAY (the user, 2026-12-06: "borderless full screen"): the settings' window mode,
/// 0 not asked, 1 a window, 2 borderless over its monitor.
static WINDOW_MODE: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);
/// Our message to the picture's window: be what [`WINDOW_MODE`] says.
const WM_WINDOW_MODE: u32 = WM_APP + 0x4C3;

/// The settings' window mode (`larp_game::settings` `Target::WindowMode`): borderless over its
/// monitor, or a window. Given to the picture's window now, or when it shows.
pub fn ask_window_mode(borderless: bool) {
    WINDOW_MODE.store(if borderless { 2 } else { 1 }, Ordering::Release);
    post_window_mode();
}

/// Asks the picture's window, on its own thread, to be what [`WINDOW_MODE`] says.
pub(super) fn post_window_mode() {
    let hwnd = SHOWN_IN.load(Ordering::Acquire);
    if hwnd == 0 || WINDOW_MODE.load(Ordering::Acquire) == 0 {
        return;
    }
    // SAFETY: a message to a window of this process; a stale handle just fails.
    if let Err(e) = unsafe { PostMessageW(Some(HWND(hwnd as *mut _)), WM_WINDOW_MODE, WPARAM(0), LPARAM(0)) } {
        tracing::warn!(error = %e, "window: the window mode was not sent to the window");
    }
}

/// On the window's thread: borderless or not as [`WINDOW_MODE`] says.
fn apply_window_mode(hwnd: HWND) {
    let want = WINDOW_MODE.load(Ordering::Acquire);
    if want == 0 {
        return;
    }
    let borderless = WINDOWED.lock().unwrap_or_else(|e| e.into_inner()).as_ref().is_some_and(|w| w.hwnd == hwnd.0 as usize);
    if (want == 2) != borderless {
        switch_borderless(hwnd);
        tracing::info!(borderless = want == 2, "window: the settings' window mode");
    }
}

/// How a window was before [`switch_borderless`] made it cover its monitor.
struct Windowed {
    hwnd: usize,
    style: isize,
    ex_style: isize,
    placement: WINDOWPLACEMENT,
}

// SAFETY: a window's handle as a number and plain values.
unsafe impl Send for Windowed {}

static WINDOWED: Mutex<Option<Windowed>> = Mutex::new(None);

/// Makes `hwnd` a borderless window over the monitor it is on, or, if it
/// is one, puts back its frame, place and size. On the window's thread.
fn switch_borderless(hwnd: HWND) {
    use windows::Win32::Graphics::Gdi::{GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow};
    // Not held while the window is moved: that sends it messages.
    let was = WINDOWED.lock().unwrap_or_else(|e| e.into_inner()).take();
    // SAFETY: our caller's window, on its own thread; plain calls on it.
    unsafe {
        if let Some(was) = was.filter(|w| w.hwnd == hwnd.0 as usize) {
            SetWindowLongPtrW(hwnd, GWL_STYLE, was.style);
            SetWindowLongPtrW(hwnd, GWL_EXSTYLE, was.ex_style);
            let _ = SetWindowPlacement(hwnd, &was.placement);
            // The frame put back is drawn.
            let _ = SetWindowPos(
                hwnd,
                None,
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOOWNERZORDER | SWP_FRAMECHANGED,
            );
            tracing::debug!("Alt+Enter: the window is back as it was");
            return;
        }
        let mut placement = WINDOWPLACEMENT { length: size_of::<WINDOWPLACEMENT>() as u32, ..Default::default() };
        let mut monitor = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        if GetWindowPlacement(hwnd, &mut placement).is_err()
            || !GetMonitorInfoW(MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST), &mut monitor).as_bool()
        {
            tracing::warn!("Alt+Enter: the window's place or its monitor is not known; the window stays as it is");
            return;
        }
        let style = GetWindowLongPtrW(hwnd, GWL_STYLE);
        let ex_style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
        let frame = WS_OVERLAPPEDWINDOW.0 as isize;
        let edges = (WS_EX_DLGMODALFRAME | WS_EX_WINDOWEDGE | WS_EX_CLIENTEDGE | WS_EX_STATICEDGE).0 as isize;
        SetWindowLongPtrW(hwnd, GWL_STYLE, style & !frame);
        SetWindowLongPtrW(hwnd, GWL_EXSTYLE, ex_style & !edges);
        let m = monitor.rcMonitor;
        let _ = SetWindowPos(
            hwnd,
            Some(HWND_TOP),
            m.left,
            m.top,
            m.right - m.left,
            m.bottom - m.top,
            SWP_NOOWNERZORDER | SWP_FRAMECHANGED,
        );
        *WINDOWED.lock().unwrap_or_else(|e| e.into_inner()) =
            Some(Windowed { hwnd: hwnd.0 as usize, style, ex_style, placement });
        tracing::debug!(
            left = m.left,
            top = m.top,
            width = m.right - m.left,
            height = m.bottom - m.top,
            "Alt+Enter: the window covers its monitor, without a frame"
        );
    }
}

fn make_window(width: u32, height: u32) -> windows::core::Result<HWND> {
    const CLASS: PCWSTR = w!("larp");
    // SAFETY: registers our class once and creates a window of it.
    unsafe {
        let instance = GetModuleHandleW(None)?;
        let class = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(window_proc),
            hInstance: instance.into(),
            lpszClassName: CLASS,
            hCursor: LoadCursorW(None, IDC_ARROW)?,
            ..Default::default()
        };
        RegisterClassExW(&class);
        let mut rect = RECT {
            left: 0,
            top: 0,
            right: width as i32,
            bottom: height as i32,
        };
        AdjustWindowRect(&mut rect, WS_OVERLAPPEDWINDOW, false)?;
        let hwnd = CreateWindowExW(
            WINDOW_EX_STYLE(0),
            CLASS,
            w!("Adg-Larp-NVIDIA"),
            WS_OVERLAPPEDWINDOW | WS_VISIBLE,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            rect.right - rect.left,
            rect.bottom - rect.top,
            None,
            None,
            Some(instance.into()),
            None,
        )?;
        // The input's mark of the game's window (`larp_loader::game_window::FALLBACK_MARK`), whatever
        // its value. Not the title's: [`title_window`] would take this one over a window the title
        // makes later.
        if let Err(e) = SetPropW(hwnd, w!("larp.fallback"), Some(HANDLE(hwnd.0))) {
            tracing::warn!(error = %e, "window: larp's own is not marked as the game's: it gets no keys and no mouse");
        }
        Ok(hwnd)
    }
}

fn pump() {
    let mut message = MSG::default();
    // SAFETY: the standard message loop of this thread's window.
    unsafe {
        while GetMessageW(&mut message, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&message);
            DispatchMessageW(&message);
        }
    }
}
