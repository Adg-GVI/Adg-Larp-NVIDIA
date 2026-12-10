//! The window, the cursor, the keys and safe reads of memory.

use std::ffi::c_void;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicI32, Ordering};

use windows_sys::Win32::Foundation::{POINT, RECT};
use windows_sys::Win32::Graphics::Gdi::{ClientToScreen, ScreenToClient};
use windows_sys::Win32::System::Diagnostics::Debug::ReadProcessMemory;
use windows_sys::Win32::System::Threading::{GetCurrentProcess, GetCurrentProcessId};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CURSOR_SHOWING, CURSORINFO, ClipCursor, GetClientRect, GetClipCursor, GetCursorInfo, GetCursorPos, GetForegroundWindow,
    GetWindowThreadProcessId, IDC_ARROW, LoadCursorW, SetCursor, SetCursorPos, ShowCursor,
};

pub type Hwnd = *mut c_void;

/// One of our menus, the benchmark or a key wait has the input ([`crate::set_held`]).
static HELD: AtomicBool = AtomicBool::new(false);

pub fn set_held(held: bool) {
    HELD.store(held, Ordering::Relaxed);
}

/// The window in front, if it is ours.
pub fn our_window() -> Option<Hwnd> {
    // SAFETY: plain queries; a null window gives process 0.
    unsafe {
        let hwnd = GetForegroundWindow();
        let mut owner = 0u32;
        GetWindowThreadProcessId(hwnd, &mut owner);
        (!hwnd.is_null() && owner == GetCurrentProcessId()).then_some(hwnd)
    }
}

/// [`our_window`], while the title may have the input: nothing else of ours holds it.
pub fn focused_window() -> Option<Hwnd> {
    if HELD.load(Ordering::Relaxed) { None } else { our_window() }
}

/// `GetAsyncKeyState(vk) < 0`.
pub fn async_key_down(vk: i32) -> bool {
    // SAFETY: a plain query.
    unsafe { GetAsyncKeyState(vk) < 0 }
}

/// The mouse cursor in `hwnd`'s client area as a share of its size (0..1 each way, clamped), and
/// whether the cursor is showing (not while the mouse is the camera's); None when Windows can't tell.
pub fn cursor_in_client(hwnd: Hwnd) -> Option<(f32, f32, bool)> {
    let mut p = POINT { x: 0, y: 0 };
    let mut r = RECT { left: 0, top: 0, right: 0, bottom: 0 };
    // SAFETY: plain queries into our own structures.
    unsafe {
        if GetCursorPos(&mut p) == 0 || ScreenToClient(hwnd, &mut p) == 0 || GetClientRect(hwnd, &mut r) == 0 || r.right <= 0 || r.bottom <= 0 {
            return None;
        }
        let mut info: CURSORINFO = std::mem::zeroed();
        info.cbSize = size_of::<CURSORINFO>() as u32;
        let showing = !crate::mouse::held() && GetCursorInfo(&mut info) != 0 && info.flags & CURSOR_SHOWING != 0;
        Some(((p.x as f32 / r.right as f32).clamp(0.0, 1.0), (p.y as f32 / r.bottom as f32).clamp(0.0, 1.0), showing))
    }
}

/// The cursor let out for a menu: how many `ShowCursor(TRUE)` it took, and the clip it had.
static CURSOR_SHOWS: AtomicI32 = AtomicI32::new(0);
static CURSOR_CLIP: Mutex<Option<RECT>> = Mutex::new(None);

fn clip_now() -> Option<RECT> {
    let mut r = RECT { left: 0, top: 0, right: 0, bottom: 0 };
    // SAFETY: into our own structure.
    (unsafe { GetClipCursor(&mut r) } != 0).then_some(r)
}

/// Whether the cursor is pinned (a clip a few pixels wide, as for the mouse look).
pub fn cursor_pinned() -> bool {
    clip_now().is_some_and(|r| r.right - r.left <= 4 || r.bottom - r.top <= 4)
}

/// Shows the cursor and lets it move over the whole screen (a menu). Call on the window's thread
/// (the show count is the thread's). Again while it is out only frees it again.
pub fn cursor_out() {
    let mut clip = CURSOR_CLIP.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    if clip.is_none() {
        *clip = clip_now();
    }
    // SAFETY: no pointers but a null clip (none).
    unsafe {
        ClipCursor(std::ptr::null());
        let mut n = 1;
        while ShowCursor(1) < 0 && n < 64 {
            n += 1;
        }
        CURSOR_SHOWS.fetch_add(n, Ordering::Relaxed);
    }
}

/// Puts the cursor back as it was before [`cursor_out`], in the middle of `hwnd`.
pub fn cursor_back(hwnd: Hwnd) {
    let mut r = RECT { left: 0, top: 0, right: 0, bottom: 0 };
    // SAFETY: plain calls with our own structures.
    unsafe {
        if our_window() == Some(hwnd) && GetClientRect(hwnd, &mut r) != 0 {
            let mut p = POINT { x: r.right / 2, y: r.bottom / 2 };
            ClientToScreen(hwnd, &mut p);
            SetCursorPos(p.x, p.y);
        }
        if let Some(r) = CURSOR_CLIP.lock().unwrap_or_else(std::sync::PoisonError::into_inner).take() {
            ClipCursor(&r);
        }
        for _ in 0..CURSOR_SHOWS.swap(0, Ordering::Relaxed) {
            ShowCursor(0);
        }
    }
}

/// The arrow cursor (for `WM_SETCURSOR` while the cursor is out).
pub fn cursor_arrow() {
    // SAFETY: a system cursor.
    unsafe { SetCursor(LoadCursorW(std::ptr::null_mut(), IDC_ARROW)) };
}

/// No cursor (for `WM_SETCURSOR` while the mouse is the camera's).
pub fn cursor_none() {
    // SAFETY: a null cursor hides it.
    unsafe { SetCursor(std::ptr::null_mut()) };
}

/// Copies `out.len()` bytes at `at` of this process through `ReadProcessMemory`: a page that isn't
/// there makes it return false instead of faulting.
pub fn read_memory(at: usize, out: &mut [u8]) -> bool {
    if at < 0x1_0000 || (at as u64 >> 47) != 0 || out.is_empty() {
        return false;
    }
    let mut done = 0usize;
    // SAFETY: the system copies into our own buffer, or fails.
    unsafe { ReadProcessMemory(GetCurrentProcess(), at as *const c_void, out.as_mut_ptr().cast(), out.len(), &mut done) != 0 && done == out.len() }
}
