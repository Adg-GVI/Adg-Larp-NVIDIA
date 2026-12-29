//! Native window mouse input. No input injection and no additional game thread.
use alloc::vec::Vec;
use crate::menu::Input;

/// The visible row under a point of the window. Geometry matches Menu.hx (1.5 scale rooted at
/// (72,72)), in the game's UI pixels: a movie's stage pixels are UI pixels counted from the top left,
/// and the UI (`ui`, its width and height) is not always 1920x1080 (seen: 3840x2160, where the menu
/// takes half the room). The host stretches the game's picture over the whole window.
fn row_at(x: i32, y: i32, width: i32, height: i32, ui: (f32, f32)) -> Option<usize> {
    if width <= 0 || height <= 0 { return None; }
    let x = x as f32 * ui.0 / width as f32;
    let y = y as f32 * ui.1 / height as f32;
    if !(72.0..762.0).contains(&x) || !(277.5..817.5).contains(&y) { return None; }
    Some(((y - 277.5) / 54.0) as usize)
}

/// Whether a point of the window is on the page bar (the line with the page's name above the rows):
/// with the mouse on the menu it is the "back" button.
fn bar_at(x: i32, y: i32, width: i32, height: i32, ui: (f32, f32)) -> bool {
    if width <= 0 || height <= 0 { return false; }
    let x = x as f32 * ui.0 / width as f32;
    let y = y as f32 * ui.1 / height as f32;
    (72.0..762.0).contains(&x) && (222.0..277.5).contains(&y)
}

/// Whether a point of the window is on the menu's banner (the "Z-ROX" title and its accent line):
/// a click there starts a search.
fn banner_at(x: i32, y: i32, width: i32, height: i32, ui: (f32, f32)) -> bool {
    if width <= 0 || height <= 0 { return false; }
    let x = x as f32 * ui.0 / width as f32;
    let y = y as f32 * ui.1 / height as f32;
    (72.0..762.0).contains(&x) && (72.0..222.0).contains(&y)
}

/// C3MENU3: a part of the menu under the mouse.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Spot { Row(usize), Bar, Banner }

/// What is under a point of the window, `width` by `height`, in the menu's movie.
fn movie_spot(x: i32, y: i32, width: i32, height: i32, ui: (f32, f32)) -> Option<Spot> {
    if let Some(row) = row_at(x, y, width, height, ui) { return Some(Spot::Row(row)); }
    if bar_at(x, y, width, height, ui) { return Some(Spot::Bar); }
    banner_at(x, y, width, height, ui).then_some(Spot::Banner)
}

/// The same in the menu a host drew, by where it says the parts stand (its picture fills the window too).
fn host_spot(x: i32, y: i32, width: i32, height: i32, at: &crate::host_view::Places) -> Option<Spot> {
    if width <= 0 || height <= 0 || x < 0 || y < 0 { return None; }
    let x = (x as u64 * at.picture.0 as u64 / width as u64) as u32;
    let y = (y as u64 * at.picture.1 as u64 / height as u64) as u32;
    let on = |r: &[u32; 4]| (r[0]..r[2]).contains(&x) && (r[1]..r[3]).contains(&y);
    if let Some(row) = at.rows.iter().position(on) { return Some(Spot::Row(row)); }
    if on(&at.bar) { return Some(Spot::Bar); }
    on(&at.banner).then_some(Spot::Banner)
}

/// Whether the layout's `/` is typed now: `scan` is what `VkKeyScanExW('/')` gave (virtual key in the
/// low byte; Shift 1, Ctrl 2, Alt 4 in the high byte; -1: no key types it), `down` whether a virtual
/// key is held. The modifiers must be exactly the ones the layout needs (Shift+`/` is `?` on a US
/// keyboard; AltGr is Ctrl+Alt).
fn slash_typed(scan: i16, down: impl Fn(u8) -> bool, shift: bool, ctrl: bool, alt: bool) -> bool {
    if scan == -1 { return false; }
    let vk = (scan as u16 & 0xFF) as u8;
    let mods = (scan as u16 >> 8) as u8;
    if vk == 0 || mods & !7 != 0 { return false; }
    down(vk) && (mods & 1 != 0) == shift && (mods & 2 != 0) == ctrl && (mods & 4 != 0) == alt
}

/// A key or button's press edge: `poll` is true once when it goes from up to down.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Edge(bool);

impl Edge {
    pub(super) fn poll(&mut self, down: bool) -> bool {
        let pressed = down && !self.0;
        self.0 = down;
        pressed
    }
}

/// The search keys the window's own key messages carried (a key press can be shorter than the time
/// between two menu steps, which only see what is held when they look): virtual key to input.
fn search_key_message(msg: u32, w: usize, l: isize) -> Option<Input> {
    let first = l & (1 << 30) == 0; // not an auto-repeat
    match msg {
        0x0100 | 0x0104 if first => match w {
            0x14 => Some(Input::Search),             // Caps Lock
            0x72 | 0xBF => Some(Input::StartSearch), // F3, VK_OEM_2
            _ => None,
        },
        // The layout's `/`, as the window's thread translated it.
        0x0102 if first && w == '/' as usize => Some(Input::StartSearch),
        _ => None,
    }
}

/// Without a cursor filter (no patch possible): where the cursor goes back to when the runtime
/// pulled it to the window's centre since the last step (`last`: where it was then). Within two
/// pixels counts as the centre.
fn undo_jump(last: Option<(i32, i32)>, now: (i32, i32), centre: (i32, i32)) -> Option<(i32, i32)> {
    let near = |a: (i32, i32)| (a.0 - centre.0).abs() <= 2 && (a.1 - centre.1).abs() <= 2;
    let last = last?;
    (near(now) && !near(last)).then_some(last)
}

fn ui() -> (f32, f32) {
    zrox_rt::ui::ui_size().unwrap_or((1920.0, 1080.0))
}

#[cfg(all(target_os = "windows", target_arch = "x86_64"))]
mod native {
    use super::*;
    use core::ffi::c_void;
    use core::sync::atomic::{AtomicBool, AtomicI32, AtomicIsize, AtomicU32, AtomicU64, AtomicUsize, Ordering};
    use zrox_rt::win32::{self as host, Hwnd};

    macro_rules! api {
        ($name:literal, $signature:ty) => {{
            static ADDRESS: AtomicUsize = AtomicUsize::new(0);
            let mut p = ADDRESS.load(Ordering::Acquire);
            if p == 0 {
                // SAFETY: named user32 exports in this Windows x64 process.
                #[allow(unused_unsafe)]
                let resolved = unsafe { host::resolve_proc("user32.dll", $name) };
                p = resolved.map_or(1, |p| p as usize);
                ADDRESS.store(p, Ordering::Release);
            }
            if p <= 1 { None } else {
                // SAFETY: each call site uses the documented signature.
                #[allow(unused_unsafe)]
                let function = unsafe { core::mem::transmute::<usize, $signature>(p) };
                Some(function)
            }
        }};
    }

    #[repr(C)] #[derive(Default)] struct Point { x: i32, y: i32 }
    #[repr(C)] #[derive(Default)] struct Rect { left: i32, top: i32, right: i32, bottom: i32 }
    static HWND: AtomicIsize = AtomicIsize::new(0);
    static PREVIOUS: AtomicIsize = AtomicIsize::new(0);
    static MESSAGE: AtomicU32 = AtomicU32::new(0);
    static OPEN: AtomicBool = AtomicBool::new(false);
    static ACTIVE: AtomicBool = AtomicBool::new(false);
    /// The cursor comes on by itself when the menu opens (the menu takes the game's input).
    static AUTO: AtomicBool = AtomicBool::new(false);
    /// The cursor was asked for since the menu opened.
    static ASKED: AtomicBool = AtomicBool::new(false);
    /// A right-click with the cursor on: "back".
    static RIGHT: AtomicBool = AtomicBool::new(false);
    static WHEEL: AtomicI32 = AtomicI32::new(0);
    static CLICK: AtomicU64 = AtomicU64::new(u64::MAX);
    static LAST_POINT: AtomicU64 = AtomicU64::new(u64::MAX);
    static CLIP: [AtomicI32; 4] = [const { AtomicI32::new(0) }; 4];
    static CLIP_VALID: AtomicBool = AtomicBool::new(false);
    /// Search keys seen in the window's key messages while the menu is open, for the next poll.
    static SEARCH_TOGGLE: AtomicBool = AtomicBool::new(false);
    static SEARCH_START: AtomicBool = AtomicBool::new(false);
    /// Until when (ms) the mouse buttons stay away from the game after the cursor mode ended, while
    /// one is still held (the click that closed the menu).
    static BUTTONS_GRACE: AtomicU64 = AtomicU64::new(0);
    /// `VkKeyScanExW('/')` for the window's layout (`i32::MIN`: not asked yet) and when it was asked.
    static SLASH_SCAN: AtomicI32 = AtomicI32::new(i32::MIN);
    static SLASH_AT: AtomicU64 = AtomicU64::new(0);
    /// The window thread's cursor counter before the menu showed the cursor, and whether it is known.
    static BASE_COUNT: AtomicI32 = AtomicI32::new(0);
    static COUNT_KNOWN: AtomicBool = AtomicBool::new(false);
    /// The cursor the runtime had set before the menu's arrow, and whether it was taken.
    static SAVED_CURSOR: AtomicIsize = AtomicIsize::new(0);
    static CURSOR_SAVED: AtomicBool = AtomicBool::new(false);
    /// Without a cursor filter: where the cursor was at the last step (`u64::MAX`: not yet).
    static LAST_SEEN: AtomicU64 = AtomicU64::new(u64::MAX);

    fn pack(x: i32, y: i32) -> u64 { (x as u32 as u64) | ((y as u32 as u64) << 32) }
    fn unpack(p: u64) -> (i32, i32) { (p as u32 as i32, (p >> 32) as u32 as i32) }

    /// Sets the arrow; returns the cursor that was set before (may be null).
    unsafe fn arrow() -> Hwnd {
        if let (Some(load), Some(set)) = (
            api!("LoadCursorW", unsafe extern "system" fn(Hwnd, *const u16) -> Hwnd),
            api!("SetCursor", unsafe extern "system" fn(Hwnd) -> Hwnd),
        ) { return set(load(core::ptr::null_mut(), 32512usize as *const u16)); }
        core::ptr::null_mut()
    }

    /// The whole (virtual) screen, as `GetClipCursor` reports "no clip".
    unsafe fn screen() -> [i32; 4] {
        match api!("GetSystemMetrics", unsafe extern "system" fn(i32) -> i32) {
            Some(m) => {
                let (x, y) = (m(76), m(77));
                [x, y, x + m(78), y + m(79)]
            }
            None => [0; 4],
        }
    }

    // Called only by the window thread, balancing that thread's cursor counter. `fresh` (a close
    // the runtime should notice): its window procedure gets a WM_SETCURSOR, so its own handler
    // sets its cursor again.
    unsafe fn cursor_mode(on: bool, fresh: bool) {
        if ACTIVE.swap(on, Ordering::AcqRel) == on { return; }
        // The runtime's own re-centring and clip stop now (on) or work again (off); the mouse
        // buttons stay away from the game until the next step looks at them.
        crate::cursor_filter::hold(on, true);
        let clip = api!("ClipCursor", unsafe extern "system" fn(*const Rect) -> i32);
        let show = api!("ShowCursor", unsafe extern "system" fn(i32) -> i32);
        if on {
            let mut saved = Rect::default();
            if let Some(get) = api!("GetClipCursor", unsafe extern "system" fn(*mut Rect) -> i32) {
                if get(&mut saved) != 0 {
                    for (a, v) in CLIP.iter().zip([saved.left, saved.top, saved.right, saved.bottom]) { a.store(v, Ordering::Relaxed); }
                    CLIP_VALID.store(true, Ordering::Relaxed);
                }
            }
            if let Some(release) = api!("ReleaseCapture", unsafe extern "system" fn() -> i32) { release(); }
            if let Some(clip) = clip { clip(core::ptr::null()); }
            if let Some(show) = show {
                // The first show tells the count the runtime had (one less than it returns).
                let mut count = show(1);
                BASE_COUNT.store(count - 1, Ordering::Relaxed);
                COUNT_KNOWN.store(true, Ordering::Relaxed);
                let mut n = 1;
                while count < 0 && n < 32 { count = show(1); n += 1; }
            }
            SAVED_CURSOR.store(arrow() as isize, Ordering::Relaxed);
            CURSOR_SAVED.store(true, Ordering::Relaxed);
        } else {
            // The count exactly as the runtime had it, whatever happened in between.
            if let (true, Some(show)) = (COUNT_KNOWN.swap(false, Ordering::Relaxed), show) {
                let now = show(0);
                let steps = crate::cursor_filter::count_steps(now, BASE_COUNT.load(Ordering::Relaxed));
                for _ in 0..steps.unsigned_abs() { show((steps > 0) as i32); }
            }
            if CURSOR_SAVED.swap(false, Ordering::Relaxed) {
                if let Some(set) = api!("SetCursor", unsafe extern "system" fn(Hwnd) -> Hwnd) {
                    set(SAVED_CURSOR.load(Ordering::Relaxed) as Hwnd);
                }
            }
            if CLIP_VALID.swap(false, Ordering::Relaxed) {
                let saved = [CLIP[0].load(Ordering::Relaxed), CLIP[1].load(Ordering::Relaxed),
                    CLIP[2].load(Ordering::Relaxed), CLIP[3].load(Ordering::Relaxed)];
                // A real clip and the window in front: put back; else the runtime sets its own.
                if crate::cursor_filter::clip_to_restore(saved, screen(), host::focused_window().is_some()) {
                    let r = Rect { left: saved[0], top: saved[1], right: saved[2], bottom: saved[3] };
                    if let Some(clip) = clip { clip(&r); }
                }
            }
            let (hwnd, previous) = (HWND.load(Ordering::Acquire), PREVIOUS.load(Ordering::Acquire));
            if fresh && hwnd != 0 && previous != 0 {
                host::call_window_proc(previous, hwnd as Hwnd, 0x0020, hwnd as usize, (0x0200 << 16) | 1);
            }
        }
        WHEEL.store(0, Ordering::Relaxed);
        CLICK.store(u64::MAX, Ordering::Relaxed);
        RIGHT.store(false, Ordering::Relaxed);
        LAST_POINT.store(u64::MAX, Ordering::Relaxed);
    }

    unsafe extern "system" fn window_proc(hwnd: Hwnd, msg: u32, w: usize, l: isize) -> isize {
        if msg == MESSAGE.load(Ordering::Acquire) && msg != 0 {
            if w == 2 {
                // The menu opened and takes the mouse at once.
                if OPEN.load(Ordering::Acquire) && !crate::menu::mouse_unused() { cursor_mode(true, false); }
                return 0;
            }
            cursor_mode(false, true);
            if w == 1 && host::get_window_long_ptr(hwnd, host::GWLP_WNDPROC) == window_proc as *const () as isize {
                host::set_window_long_ptr(hwnd, host::GWLP_WNDPROC, PREVIOUS.load(Ordering::Acquire));
                HWND.store(0, Ordering::Release);
            }
            return 0;
        }
        if OPEN.load(Ordering::Acquire) {
            // Search keys are noted from the messages too (the message goes on as before).
            match search_key_message(msg, w, l) {
                Some(Input::Search) => SEARCH_TOGGLE.store(true, Ordering::Release),
                Some(_) => SEARCH_START.store(true, Ordering::Release),
                None => {}
            }
        }
        // Focus lost, the app deactivated, the window destroyed: the cursor goes back.
        if msg == 0x0008 || msg == 0x0082 || (msg == 0x001C && w == 0) { cursor_mode(false, false); }
        // Keyboard and controller only: the menu leaves the mouse and its messages alone.
        let mouse = !crate::menu::mouse_unused();
        if mouse && msg == 0x0007 && OPEN.load(Ordering::Acquire) && AUTO.load(Ordering::Acquire) { cursor_mode(true, false); } // focus back
        if mouse && OPEN.load(Ordering::Acquire) && msg == 0x0204 { // right-click: the cursor first, then "back"
            if ACTIVE.load(Ordering::Acquire) { RIGHT.store(true, Ordering::Release); } else { cursor_mode(true, false); }
            return 0;
        }
        if ACTIVE.load(Ordering::Acquire) {
            match msg {
                0x0020 if l & 0xffff == 1 => { arrow(); return 1; } // client cursor
                0x0201 => {
                    CLICK.store(pack(l as i16 as i32, (l >> 16) as i16 as i32), Ordering::Release);
                    return 0;
                }
                0x020a => { WHEEL.fetch_add(((w >> 16) as u16) as i16 as i32, Ordering::Relaxed); return 0; }
                // Consume raw mouse input, but keep raw keyboard input and OS cleanup.
                0x00ff => {
                    #[repr(C)] struct Header { kind: u32, size: u32, device: usize, param: usize }
                    let mut header = Header { kind: u32::MAX, size: 0, device: 0, param: 0 };
                    let mut size = core::mem::size_of::<Header>() as u32;
                    if let Some(get) = api!("GetRawInputData", unsafe extern "system" fn(*mut c_void, u32, *mut c_void, *mut u32, u32) -> u32) {
                        if get(l as *mut c_void, 0x10000005, (&mut header as *mut Header).cast(), &mut size, core::mem::size_of::<Header>() as u32) != u32::MAX && header.kind == 0 {
                            if let Some(def) = api!("DefWindowProcW", unsafe extern "system" fn(Hwnd, u32, usize, isize) -> isize) { return def(hwnd, msg, w, l); }
                        }
                    }
                }
                0x0200..=0x020e => return 0, // mouse actions belong to the menu
                _ => {}
            }
        }
        host::call_window_proc(PREVIOUS.load(Ordering::Acquire), hwnd, msg, w, l)
    }

    /// Whether a mouse button is held now (read from user32 itself, not through the filter).
    pub(super) fn buttons_down() -> bool {
        [0x01, 0x02, 0x04, 0x05, 0x06].into_iter().any(host::async_key_down)
    }

    pub(super) fn update(open: bool, auto: bool) {
        OPEN.store(open, Ordering::Release);
        AUTO.store(auto, Ordering::Release);
        // The runtime's re-centring, clip and mouse buttons: filtered while the menu has the cursor,
        // and the buttons until the click that ended it is let go (one second at most).
        let now = zrox_rt::sys::now_ms();
        let active = ACTIVE.load(Ordering::Acquire);
        if active {
            BUTTONS_GRACE.store(now + 1000, Ordering::Relaxed);
        }
        let buttons = active || (now < BUTTONS_GRACE.load(Ordering::Relaxed) && buttons_down());
        crate::cursor_filter::hold(active, buttons);
        if !active {
            LAST_SEEN.store(u64::MAX, Ordering::Relaxed);
        }
        if !open {
            SEARCH_TOGGLE.store(false, Ordering::Relaxed);
            SEARCH_START.store(false, Ordering::Relaxed);
            ASKED.store(false, Ordering::Release);
            if ACTIVE.load(Ordering::Acquire) { post(0); }
            return;
        }
        if crate::menu::mouse_unused() {
            // Keyboard and controller only: nothing of the mouse is touched (a cursor the menu
            // still has is given back).
            ASKED.store(false, Ordering::Release);
            if active { post(0); }
            return;
        }
        if HWND.load(Ordering::Acquire) == 0 { hook(); }
        if active && crate::cursor_filter::method() == crate::cursor_filter::Method::Fallback {
            fallback_step();
        }
        if !auto {
            ASKED.store(false, Ordering::Release);
        } else if HWND.load(Ordering::Acquire) != 0 && !ACTIVE.load(Ordering::Acquire)
            && host::focused_window().is_some() && !ASKED.swap(true, Ordering::AcqRel)
        {
            post(2);
        }
    }

    /// No cursor filter could be put in: while the menu has the cursor, every step lets go of the
    /// clip and undoes a jump to the window's centre (the runtime's mouse look re-centring it).
    fn fallback_step() {
        let hwnd = HWND.load(Ordering::Acquire) as Hwnd;
        if hwnd.is_null() { return; }
        // SAFETY: plain cursor and window queries on this process's window, local buffers.
        unsafe {
            if let Some(clip) = api!("ClipCursor", unsafe extern "system" fn(*const Rect) -> i32) { clip(core::ptr::null()); }
            let (Some(get_pos), Some(set_pos), Some(get_rect), Some(to_screen)) = (
                api!("GetCursorPos", unsafe extern "system" fn(*mut Point) -> i32),
                api!("SetCursorPos", unsafe extern "system" fn(i32, i32) -> i32),
                api!("GetClientRect", unsafe extern "system" fn(Hwnd, *mut Rect) -> i32),
                api!("ClientToScreen", unsafe extern "system" fn(Hwnd, *mut Point) -> i32),
            ) else { return };
            let mut p = Point::default();
            let mut r = Rect::default();
            if get_pos(&mut p) == 0 || get_rect(hwnd, &mut r) == 0 { return; }
            let mut c = Point { x: r.right / 2, y: r.bottom / 2 };
            if to_screen(hwnd, &mut c) == 0 { return; }
            let last = LAST_SEEN.load(Ordering::Relaxed);
            let last = (last != u64::MAX).then(|| unpack(last));
            if let Some((x, y)) = super::undo_jump(last, (p.x, p.y), (c.x, c.y)) {
                set_pos(x, y);
                return;
            }
            LAST_SEEN.store(pack(p.x, p.y), Ordering::Relaxed);
        }
    }

    fn hook() {
        let Some(hwnd) = host::focused_window() else { return };
        // SAFETY: subclass this process's window, chain to the previous handler.
        unsafe {
            let Some(register) = api!("RegisterWindowMessageW", unsafe extern "system" fn(*const u16) -> u32) else { return };
            let name: Vec<u16> = alloc::format!("ZROX.MenuCursor.{:x}\0", window_proc as *const () as usize).encode_utf16().collect();
            let message = register(name.as_ptr());
            if message == 0 { return; }
            MESSAGE.store(message, Ordering::Release);
            let previous = host::get_window_long_ptr(hwnd, host::GWLP_WNDPROC);
            if previous == 0 { return; }
            PREVIOUS.store(previous, Ordering::Release);
            let replaced = host::set_window_long_ptr(hwnd, host::GWLP_WNDPROC, window_proc as *const () as isize);
            if replaced == 0 { return; }
            HWND.store(hwnd as isize, Ordering::Release);
        }
        crate::cursor_filter::install();
    }

    /// Asks the window's thread: 0 = cursor off, 1 = cursor off and let go of the window, 2 = cursor on.
    fn post(what: usize) {
        let hwnd = HWND.load(Ordering::Acquire) as Hwnd;
        if hwnd.is_null() { return; }
        if let Some(post) = api!("PostMessageW", unsafe extern "system" fn(Hwnd, u32, usize, isize) -> i32) {
            // SAFETY: registered control message to our own window.
            unsafe { post(hwnd, MESSAGE.load(Ordering::Acquire), what, 0); }
        }
    }

    pub(super) fn shutdown() {
        OPEN.store(false, Ordering::Release);
        post(1);
        crate::cursor_filter::restore();
    }
    pub(super) fn active() -> bool { ACTIVE.load(Ordering::Acquire) }

    /// `VkKeyScanExW('/')` in the keyboard layout of the game window's thread (asked again every two
    /// seconds: the player may switch layouts), -1 when no key types it or it can't be asked.
    fn slash_scan(now: u64) -> i16 {
        let cached = SLASH_SCAN.load(Ordering::Relaxed);
        if cached != i32::MIN && now < SLASH_AT.load(Ordering::Relaxed) + 2000 { return cached as i16; }
        SLASH_AT.store(now, Ordering::Relaxed);
        let mut scan = -1i16;
        // SAFETY: plain queries on this process's window and its thread's layout.
        unsafe {
            if let (Some(thread_of), Some(layout_of), Some(key_scan), Some(hwnd)) = (
                api!("GetWindowThreadProcessId", unsafe extern "system" fn(Hwnd, *mut u32) -> u32),
                api!("GetKeyboardLayout", unsafe extern "system" fn(u32) -> isize),
                api!("VkKeyScanExW", unsafe extern "system" fn(u16, isize) -> i16),
                host::focused_window(),
            ) {
                let thread = thread_of(hwnd, core::ptr::null_mut());
                scan = key_scan('/' as u16, layout_of(thread));
            }
        }
        SLASH_SCAN.store(scan as i32, Ordering::Relaxed);
        scan
    }

    /// Whether the layout's `/` is held now (with exactly the modifiers it needs).
    pub(super) fn slash_held(now: u64, shift: bool, ctrl: bool, alt: bool) -> bool {
        if host::focused_window().is_none() { return false; }
        slash_typed(slash_scan(now), |vk| host::async_key_down(vk as i32), shift, ctrl, alt)
    }

    pub(super) fn poll() -> Vec<(Input, &'static str)> {
        let mut inputs = Vec::new();
        if !OPEN.load(Ordering::Acquire) { return inputs; }
        if SEARCH_TOGGLE.swap(false, Ordering::AcqRel) { inputs.push((Input::Search, "Caps Lock (window message)")); }
        if SEARCH_START.swap(false, Ordering::AcqRel) { inputs.push((Input::StartSearch, "/ or F3 (window message)")); }
        if !active() { return inputs; }
        let Some(hwnd) = host::focused_window() else { return inputs };
        let mut rect = Rect::default(); let mut point = Point::default();
        // SAFETY: local writable buffers and this process's focused window.
        unsafe {
            let Some(get_rect) = api!("GetClientRect", unsafe extern "system" fn(Hwnd, *mut Rect) -> i32) else { return inputs };
            let Some(get_point) = api!("GetCursorPos", unsafe extern "system" fn(*mut Point) -> i32) else { return inputs };
            let Some(to_client) = api!("ScreenToClient", unsafe extern "system" fn(Hwnd, *mut Point) -> i32) else { return inputs };
            if get_rect(hwnd, &mut rect) == 0 || get_point(&mut point) == 0 || to_client(hwnd, &mut point) == 0 { return inputs; }
        }
        let ui = ui();
        // C3OVERLAP: the menu's root moved (right of the host's stats panel, or a centred page):
        // the point is taken back by the same shift, in the window's pixels.
        let (sx, sy) = crate::runtime::root_shift();
        // Rounded by hand: `f32::round` is not in core (no libm in the menu's freestanding image).
        let near = |v: f32| if v >= 0.0 { (v + 0.5) as i32 } else { (v - 0.5) as i32 };
        let back = |x: i32, y: i32| (x - near(sx * rect.right as f32 / ui.0), y - near(sy * rect.bottom as f32 / ui.1));
        // C3MENU3: a menu the host drew is where the host says.
        let host = crate::host_view::drawn();
        let spot = |x: i32, y: i32| match &host {
            Some(places) => places.as_ref().and_then(|p| host_spot(x, y, rect.right, rect.bottom, p)),
            None => {
                let (x, y) = back(x, y);
                movie_spot(x, y, rect.right, rect.bottom, ui)
            }
        };
        let packed = pack(point.x, point.y);
        if LAST_POINT.swap(packed, Ordering::Relaxed) != packed {
            if let Some(Spot::Row(row)) = spot(point.x, point.y) { inputs.push((Input::Hover(row), "mouse")); }
        }
        let wheel = WHEEL.swap(0, Ordering::Relaxed);
        WHEEL.fetch_add(wheel % 120, Ordering::Relaxed);
        for _ in 0..(wheel.unsigned_abs() / 120).min(10) { inputs.push((if wheel > 0 { Input::Up } else { Input::Down }, "wheel")); }
        let clicked = CLICK.swap(u64::MAX, Ordering::Acquire);
        if clicked != u64::MAX {
            let (x, y) = unpack(clicked);
            match spot(x, y) {
                Some(Spot::Row(row)) => inputs.push((Input::Click(row), "click")),
                Some(Spot::Bar) => inputs.push((Input::BarClick, "click on the bar")),
                Some(Spot::Banner) => inputs.push((Input::StartSearch, "click on the banner")),
                None => {}
            }
        }
        if RIGHT.swap(false, Ordering::AcqRel) { inputs.push((Input::Back, "right-click")); }
        inputs
    }
}

/// `open`: the menu is on screen. `auto`: the cursor comes on with the menu (otherwise a right-click
/// brings it).
pub(super) fn update(open: bool, auto: bool) {
    #[cfg(all(target_os = "windows", target_arch = "x86_64"))] native::update(open, auto);
    #[cfg(not(all(target_os = "windows", target_arch = "x86_64")))] let _ = (open, auto);
}
pub(super) fn active() -> bool {
    #[cfg(all(target_os = "windows", target_arch = "x86_64"))] { native::active() }
    #[cfg(not(all(target_os = "windows", target_arch = "x86_64")))] { false }
}
pub(super) fn shutdown() {
    #[cfg(all(target_os = "windows", target_arch = "x86_64"))] native::shutdown();
}
/// What the mouse (and the search keys in the window's messages) did, each with where it came from.
pub(super) fn poll() -> Vec<(Input, &'static str)> {
    #[cfg(all(target_os = "windows", target_arch = "x86_64"))] { native::poll() }
    #[cfg(not(all(target_os = "windows", target_arch = "x86_64")))] { Vec::new() }
}
/// Whether a mouse button is held now.
pub(super) fn buttons_down() -> bool {
    #[cfg(all(target_os = "windows", target_arch = "x86_64"))] { native::buttons_down() }
    #[cfg(not(all(target_os = "windows", target_arch = "x86_64")))] { false }
}
/// Whether the keyboard layout's `/` is held now, with exactly the modifiers it needs.
pub(super) fn slash_held(now: u64, shift: bool, ctrl: bool, alt: bool) -> bool {
    #[cfg(all(target_os = "windows", target_arch = "x86_64"))] { native::slash_held(now, shift, ctrl, alt) }
    #[cfg(not(all(target_os = "windows", target_arch = "x86_64")))] { let _ = (now, shift, ctrl, alt); false }
}

#[cfg(test)] mod tests {
    use super::*;

    #[test] fn the_banner_starts_a_search_and_is_neither_bar_nor_row() {
        let hd = (1920.0, 1080.0);
        assert!(banner_at(100, 100, 1920, 1080, hd));
        assert!(banner_at(700, 215, 1920, 1080, hd), "the accent line under it");
        assert!(!banner_at(100, 250, 1920, 1080, hd), "the bar");
        assert!(!banner_at(100, 60, 1920, 1080, hd), "above the menu");
        assert!(!banner_at(800, 100, 1920, 1080, hd), "right of it");
        assert!(!banner_at(100, 100, 0, 0, hd));
        for y in [72, 150, 221] { assert!(!bar_at(100, y, 1920, 1080, hd) && row_at(100, y, 1920, 1080, hd).is_none()); }
        // 3840x2160 UI in a 1022x681 window: the banner is drawn from about y 23 to 70.
        assert!(banner_at(100, 40, 1022, 681, (3840.0, 2160.0)));
        assert!(!banner_at(100, 79, 1022, 681, (3840.0, 2160.0)));
    }

    #[test] fn a_menu_the_host_drew_is_hit_where_it_stands() {
        // A 3840x2160 picture in a 1920x1080 window: rows with a gap between them, in the picture's pixels.
        let at = crate::host_view::Places {
            picture: (3840, 2160),
            panel: [790, 88, 1730, 1500],
            banner: [814, 112, 1706, 284],
            bar: [814, 300, 1706, 372],
            rows: alloc::vec![[814, 388, 1706, 468], [814, 474, 1706, 554]],
        };
        let spot = |x, y| host_spot(x, y, 1920, 1080, &at);
        assert_eq!((spot(500, 100), spot(500, 170), spot(500, 200), spot(500, 240)), (Some(Spot::Banner), Some(Spot::Bar), Some(Spot::Row(0)), Some(Spot::Row(1))));
        assert_eq!(spot(500, 235), None, "between two rows");
        assert_eq!((spot(300, 200), spot(860, 200), spot(500, 290), spot(-5, -5)), (None, None, None, None), "beside it, and under it");
        assert_eq!(host_spot(500, 200, 0, 0, &at), None);
        // The movie's own places are as before.
        let hd = (1920.0, 1080.0);
        assert_eq!((movie_spot(100, 100, 1920, 1080, hd), movie_spot(100, 250, 1920, 1080, hd)), (Some(Spot::Banner), Some(Spot::Bar)));
        assert_eq!((movie_spot(100, 340, 1920, 1080, hd), movie_spot(900, 340, 1920, 1080, hd)), (Some(Spot::Row(1)), None));
    }

    #[test] fn the_layouts_slash_needs_its_key_and_exactly_its_modifiers() {
        let held = |keys: &'static [u8]| move |vk: u8| keys.contains(&vk);
        // US / UK: VK_OEM_2 alone.
        assert!(slash_typed(0x00BF, held(&[0xBF]), false, false, false));
        assert!(!slash_typed(0x00BF, held(&[0xBF]), true, false, false), "Shift + / is ?");
        assert!(!slash_typed(0x00BF, held(&[]), false, false, false));
        // German, Spanish, Nordic: Shift + 7.
        assert!(slash_typed(0x0137, held(&[0x37]), true, false, false));
        assert!(!slash_typed(0x0137, held(&[0x37]), false, false, false), "7 alone is a digit");
        // AltGr (Ctrl + Alt) layouts.
        assert!(slash_typed(0x06BF, held(&[0xBF]), false, true, true));
        assert!(!slash_typed(0x06BF, held(&[0xBF]), false, true, false));
        // No key types it, or nonsense.
        assert!(!slash_typed(-1, held(&[0xBF]), false, false, false));
        assert!(!slash_typed(0x0800 | 0xBF, held(&[0xBF]), false, false, false), "unknown modifier bits");
        assert!(!slash_typed(0x0100, held(&[0]), true, false, false), "no key");
    }

    #[test] fn without_a_filter_a_jump_to_the_centre_is_undone() {
        let centre = (500, 400);
        assert_eq!(undo_jump(Some((120, 80)), (500, 400), centre), Some((120, 80)), "pulled to the centre: back");
        assert_eq!(undo_jump(Some((120, 80)), (501, 399), centre), Some((120, 80)), "within two pixels");
        assert_eq!(undo_jump(Some((120, 80)), (130, 90), centre), None, "the player moved it");
        assert_eq!(undo_jump(Some((500, 401)), (500, 400), centre), None, "it was at the centre already");
        assert_eq!(undo_jump(None, (500, 400), centre), None, "nothing seen before");
    }

    #[test] fn edges_fire_once_per_press() {
        let mut e = Edge::default();
        assert!(!e.poll(false));
        assert!(e.poll(true));
        assert!(!e.poll(true), "held: once");
        assert!(!e.poll(false));
        assert!(e.poll(true), "pressed again");
    }

    #[test] fn search_keys_in_the_window_messages() {
        let (down, sys_down, ch, up) = (0x0100, 0x0104, 0x0102, 0x0101);
        assert_eq!(search_key_message(down, 0x14, 0x003A_0001), Some(Input::Search), "Caps Lock");
        assert_eq!(search_key_message(down, 0x14, 0x403A_0001), None, "an auto-repeat is no press");
        assert_eq!(search_key_message(up, 0x14, 0xC03A_0001u32 as i32 as isize), None, "the release");
        assert_eq!(search_key_message(down, 0x72, 1), Some(Input::StartSearch), "F3");
        assert_eq!(search_key_message(sys_down, 0x72, 1), Some(Input::StartSearch), "F3 with Alt");
        assert_eq!(search_key_message(down, 0xBF, 1), Some(Input::StartSearch), "VK_OEM_2");
        assert_eq!(search_key_message(ch, '/' as usize, 1), Some(Input::StartSearch), "the layout's slash");
        assert_eq!(search_key_message(ch, '7' as usize, 1), None);
        assert_eq!(search_key_message(down, 0x41, 1), None, "letters are typed, not a search key");
        assert_eq!(search_key_message(0x0201, 0x14, 0), None);
    }
    #[test] fn hit_testing_scales_with_resolution_and_excludes_banner_and_footer() {
        let hd = (1920.0, 1080.0);
        assert_eq!(row_at(100, 300, 1920, 1080, hd), Some(0));
        assert_eq!(row_at(200, 600, 3840, 2160, hd), Some(0));
        assert_eq!(row_at(100, 800, 1920, 1080, hd), Some(9));
        assert_eq!(row_at(100, 200, 1920, 1080, hd), None);
        assert_eq!(row_at(800, 300, 1920, 1080, hd), None);
        assert_eq!(row_at(100, 820, 1920, 1080, hd), None);
        assert_eq!(row_at(100, 300, 0, 0, hd), None);
    }

    #[test] fn the_page_bar_is_above_the_rows() {
        let hd = (1920.0, 1080.0);
        assert!(bar_at(100, 250, 1920, 1080, hd));
        assert!(!bar_at(100, 300, 1920, 1080, hd), "a row");
        assert!(!bar_at(100, 150, 1920, 1080, hd), "the banner");
        assert!(!bar_at(800, 250, 1920, 1080, hd));
        // 3840x2160 UI in a 1022x681 window: the bar is drawn from about y 70 to 87.
        assert!(bar_at(100, 79, 1022, 681, (3840.0, 2160.0)));
        assert_eq!(row_at(100, 79, 1022, 681, (3840.0, 2160.0)), None);
    }

    /// Measured in a game with a 3840x2160 UI in a 1022x681 window: the first row was drawn from
    /// y 88 to 103, the menu from x 21 to 202.
    #[test] fn hit_testing_follows_the_games_ui_size() {
        let uhd = (3840.0, 2160.0);
        assert_eq!(row_at(100, 96, 1022, 681, uhd), Some(0));
        assert_eq!(row_at(100, 96 + 17, 1022, 681, uhd), Some(1));
        assert_eq!(row_at(100, 96 + 17 * 9, 1022, 681, uhd), Some(9));
        assert_eq!(row_at(100, 80, 1022, 681, uhd), None);
        assert_eq!(row_at(210, 96, 1022, 681, uhd), None);
        assert_eq!(row_at(100, 262, 1022, 681, uhd), None);
    }
}
