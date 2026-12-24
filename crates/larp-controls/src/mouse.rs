//! The mouse: its movement as it reports it (raw input, no pointer acceleration), and the hold on
//! the Windows cursor while that movement turns the camera.
//!
//! A thread of ours has a message-only window that gets every movement (`WM_INPUT`,
//! `RIDEV_INPUTSINK`); what comes while the title's window is in front goes to the camera
//! ([`crate::camera::feed`]).

use std::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering};

use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::ClientToScreen;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Input::{
    GetRawInputData, HRAWINPUT, MOUSE_MOVE_ABSOLUTE, RAWINPUT, RAWINPUTDEVICE, RAWINPUTHEADER, RID_INPUT, RIDEV_INPUTSINK, RIM_TYPEMOUSE,
    RegisterRawInputDevices,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    ClipCursor, CreateWindowExW, DefWindowProcW, DispatchMessageW, GetClientRect, GetMessageW, HWND_MESSAGE, MSG, RegisterClassW, WM_INPUT,
    WNDCLASSW,
};
use windows_sys::core::w;

use crate::host::os;

/// The cursor is held in the title's window (and hidden there, `engine::window_message`).
static HELD: AtomicBool = AtomicBool::new(false);
/// The window it was last held in, told once each (0: none yet).
static HELD_IN: AtomicUsize = AtomicUsize::new(0);
/// The mouse was used since [`take_used`]: counts moved, and a button or the wheel.
static MOVED: AtomicU32 = AtomicU32::new(0);
static PRESSED: AtomicBool = AtomicBool::new(false);

/// Whether the cursor is held in the title's window.
pub fn held() -> bool {
    HELD.load(Ordering::Relaxed)
}

/// What the mouse did since the last call, while the title's window was in front: the counts it
/// moved (both ways added up), and whether a button was pressed or the wheel turned.
pub fn take_used() -> (u32, bool) {
    (MOVED.swap(0, Ordering::Relaxed), PRESSED.swap(false, Ordering::Relaxed))
}

/// Starts the thread that reads the mouse, once.
pub fn start() {
    static STARTED: std::sync::Once = std::sync::Once::new();
    STARTED.call_once(|| {
        if let Err(e) = std::thread::Builder::new().name("larp-mouse".into()).spawn(run) {
            tracing::warn!(error = %e, "controls: no mouse thread");
        }
    });
}

fn run() {
    // SAFETY: a message-only window of this thread and its loop.
    unsafe {
        let instance = GetModuleHandleW(std::ptr::null());
        let name = w!("LarpMouse");
        let class = WNDCLASSW { lpfnWndProc: Some(message), hInstance: instance, lpszClassName: name, ..std::mem::zeroed() };
        RegisterClassW(&class);
        let hwnd = CreateWindowExW(0, name, w!(""), 0, 0, 0, 0, 0, HWND_MESSAGE, std::ptr::null_mut(), instance, std::ptr::null());
        if hwnd.is_null() {
            tracing::warn!("controls: no window for the mouse's raw input");
            return;
        }
        // Generic desktop, mouse. The movement comes whichever window is in front.
        let device = RAWINPUTDEVICE { usUsagePage: 0x01, usUsage: 0x02, dwFlags: RIDEV_INPUTSINK, hwndTarget: hwnd };
        if RegisterRawInputDevices(&device, 1, size_of::<RAWINPUTDEVICE>() as u32) == 0 {
            tracing::warn!("controls: raw mouse input not registered");
            return;
        }
        tracing::info!("controls: reading the mouse (raw input)");
        let mut msg: MSG = std::mem::zeroed();
        while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
            DispatchMessageW(&msg);
        }
    }
}

unsafe extern "system" fn message(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if msg == WM_INPUT {
        // SAFETY: plain data.
        let mut raw: RAWINPUT = unsafe { std::mem::zeroed() };
        let mut size = size_of::<RAWINPUT>() as u32;
        // SAFETY: room for one mouse report.
        let got = unsafe {
            GetRawInputData(lparam as HRAWINPUT, RID_INPUT, (&raw mut raw).cast(), &mut size, size_of::<RAWINPUTHEADER>() as u32)
        };
        if got != u32::MAX && raw.header.dwType == RIM_TYPEMOUSE && os::our_window().is_some() {
            // SAFETY: a mouse report, as its header says, and the button half of its union.
            let (mouse, buttons) = unsafe { (raw.data.mouse, raw.data.mouse.Anonymous.Anonymous.usButtonFlags) };
            let moved = mouse.usFlags & MOUSE_MOVE_ABSOLUTE == 0 && (mouse.lLastX, mouse.lLastY) != (0, 0);
            if moved {
                crate::camera::feed(mouse.lLastX, mouse.lLastY);
            }
            if moved {
                MOVED.fetch_add(mouse.lLastX.unsigned_abs() + mouse.lLastY.unsigned_abs(), Ordering::Relaxed);
            }
            if buttons != 0 {
                PRESSED.store(true, Ordering::Relaxed);
            }
        }
    }
    // SAFETY: the default handling (it frees the raw input).
    unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
}

/// Holds the cursor in the client area of `window`, or lets it go (None, or a window with no client
/// area). Told again at each look: Windows drops the hold when another window comes forward or the
/// window moves.
pub fn hold(window: Option<os::Hwnd>) {
    let Some((hwnd, area)) = window.and_then(|hwnd| Some((hwnd, client_on_screen(hwnd)?))) else {
        if HELD.swap(false, Ordering::Relaxed) {
            // SAFETY: frees the cursor.
            unsafe { ClipCursor(std::ptr::null()) };
        }
        return;
    };
    // SAFETY: a rectangle of ours.
    unsafe { ClipCursor(&area) };
    HELD.store(true, Ordering::Relaxed);
    if HELD_IN.swap(hwnd as usize, Ordering::Relaxed) != hwnd as usize {
        tracing::info!(
            hwnd = format_args!("{:#x}", hwnd as usize),
            class = %larp_loader::game_window::class_of(hwnd),
            client = format_args!("{},{} {}x{}", area.left, area.top, area.right - area.left, area.bottom - area.top),
            "controls: the mouse is held in this window"
        );
    }
}

/// The client area of `hwnd` in screen pixels; None when it has none (minimised).
fn client_on_screen(hwnd: os::Hwnd) -> Option<RECT> {
    // SAFETY: plain queries on a window of this process.
    unsafe {
        let mut client = RECT { left: 0, top: 0, right: 0, bottom: 0 };
        if GetClientRect(hwnd, &mut client) == 0 || client.right <= 0 || client.bottom <= 0 {
            return None;
        }
        let mut from = POINT { x: 0, y: 0 };
        let mut to = POINT { x: client.right, y: client.bottom };
        ClientToScreen(hwnd, &mut from);
        ClientToScreen(hwnd, &mut to);
        Some(RECT { left: from.x, top: from.y, right: to.x, bottom: to.y })
    }
}
