//! C3MENU3: the mouse as the menu's pointer: where it is in the picture, its buttons, the wheel.

use std::sync::atomic::{AtomicI32, Ordering::Relaxed};

/// The pointer at a poll.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Mouse {
    /// In the picture's pixels; `None` while the game's window is not in front.
    pub at: Option<[f32; 2]>,
    pub left: bool,
    pub right: bool,
}

/// A pointer written into a run's script of keys (`VICTORY_KEYS=@<file>`), in parts of the picture, in place of the
/// mouse's.
static SCRIPT: std::sync::Mutex<Option<Mouse>> = std::sync::Mutex::new(None);

/// A line of that script: `mouse` and where, with the button held, or `off`; `wheel` and its notches.
pub(crate) fn script_pointer<'a>(what: &str, words: impl Iterator<Item = &'a str>) {
    let words: Vec<&str> = words.collect();
    let number = |n: usize| words.get(n).and_then(|w| w.parse::<f32>().ok());
    if what == "wheel" {
        WHEEL.fetch_add((-number(0).unwrap_or(0.0) * NOTCH) as i32, Relaxed);
        return;
    }
    let mouse = number(0).zip(number(1)).map(|(x, y)| Mouse {
        at: Some([x, y]),
        left: words.contains(&"left"),
        right: words.contains(&"right"),
    });
    *SCRIPT.lock().unwrap_or_else(|e| e.into_inner()) = mouse;
}

/// The script's pointer in the picture's pixels.
#[cfg(not(test))]
fn scripted() -> Option<Mouse> {
    let mouse = (*SCRIPT.lock().unwrap_or_else(|e| e.into_inner()))?;
    let ([x, y], [w, h]) = (mouse.at?, larp_gpu::overlay::ui::picture()?);
    Some(Mouse { at: Some([x * w as f32, y * h as f32]), ..mouse })
}

/// The pointer in the tests.
#[cfg(test)]
pub(crate) static MOUSE: std::sync::Mutex<Mouse> = std::sync::Mutex::new(Mouse { at: None, left: false, right: false });

#[cfg(test)]
pub(super) fn read() -> Mouse {
    *MOUSE.lock().unwrap_or_else(|e| e.into_inner())
}

/// The pointer now, from the window's client area to the picture; none with larp's own input, whose cursor stays in.
#[cfg(all(windows, not(test)))]
pub(super) fn read() -> Mouse {
    use windows_sys::Win32::Foundation::{POINT, RECT};
    use windows_sys::Win32::Graphics::Gdi::ScreenToClient;
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState;
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetClientRect, GetCursorPos};

    if let Some(mouse) = scripted() {
        return mouse;
    }
    if !crate::modules::vinput::ours() {
        return Mouse::default();
    }
    let (Some(window), Some([w, h])) = (larp_loader::game_window::in_front(), larp_gpu::overlay::ui::picture()) else {
        return Mouse::default();
    };
    let mut p = POINT { x: 0, y: 0 };
    let mut r = RECT { left: 0, top: 0, right: 0, bottom: 0 };
    // SAFETY: plain queries into our own structures.
    let (read, left, right) = unsafe {
        (
            GetCursorPos(&mut p) != 0 && ScreenToClient(window, &mut p) != 0 && GetClientRect(window, &mut r) != 0,
            GetAsyncKeyState(1) < 0,
            GetAsyncKeyState(2) < 0,
        )
    };
    if !read || r.right <= 1 || r.bottom <= 1 {
        return Mouse::default();
    }
    let at = [p.x as f32 * w as f32 / r.right as f32, p.y as f32 * h as f32 / r.bottom as f32];
    Mouse { at: Some(at), left, right }
}

#[cfg(not(any(windows, test)))]
pub(super) fn read() -> Mouse {
    Mouse::default()
}

const WM_MOUSEWHEEL: u32 = 0x020A;
/// A notch of the wheel, in the message's units.
const NOTCH: f32 = 120.0;

/// Turned since the last [`wheel`], in the message's units.
static WHEEL: AtomicI32 = AtomicI32::new(0);

/// A message of the title's window: the wheel is the menu's while it is open, and the title hears nothing of it.
pub(crate) fn window_message(message: u32, wparam: usize) -> Option<isize> {
    if message != WM_MOUSEWHEEL || !super::menu_open() {
        return None;
    }
    WHEEL.fetch_add(i32::from((wparam >> 16) as u16 as i16), Relaxed);
    Some(0)
}

/// Notches turned since the last call, down the list positive.
pub(super) fn wheel() -> f32 {
    -(WHEEL.swap(0, Relaxed) as f32) / NOTCH
}
