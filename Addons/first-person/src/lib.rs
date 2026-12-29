//! C3FPV: first person and driving, built into larp from Villain-FPV v1.4.0
//! (<https://github.com/Villain-GH/Villain-FPV>, GPL-3.0-or-later; `CREDITS.md`).
//! docs/topics/fpv.md.
//!
//! The mod is a DLL that waits for the title in another program's process and hooks its import
//! table, swap chain, XInput and GameInput. larp maps the title itself, so none of that is here:
//! - [`install`] puts the title hooks in before the title runs (each compares the bytes first);
//! - [`input::step`] gets every poll of the pads and keys from larp's input;
//! - [`draw`] gives the gauges as pixels, which `larp_gpu::overlay::canvas` lays over the frame at
//!   each present, and keeps the menu's layer (`larp_gpu::overlay::ui`) as it is to be.

mod addon;
mod config;
mod dial;
mod drivecam;
mod exposure;
mod first_person;
mod fov;
mod hooks;
mod hud;
pub mod input;
mod manual_gearbox;
mod mirrors;
mod overlay_menu;
mod phone_focus;
mod raster;
mod shop;
mod speedometer;
mod view_fade;

use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Mutex, PoisonError};
use std::time::Duration;

pub use addon::FirstPerson;
pub use manual_gearbox::route_keys;
pub use raster::Frame;

/// The version of the mod this is.
pub const VERSION: &str = "1.4.0";

static BASE: AtomicUsize = AtomicUsize::new(0);
/// Nothing is drawn (a benchmark has the picture).
static HIDDEN: AtomicBool = AtomicBool::new(false);
static PROBLEMS: Mutex<Vec<String>> = Mutex::new(Vec::new());
static CANVAS: Mutex<Option<raster::SpeedoCanvas>> = Mutex::new(None);

pub(crate) fn log(line: &str) {
    tracing::info!("fpv: {line}");
}

/// Something of the title was not as expected, so a feature is missing.
pub(crate) fn problem(line: &str) {
    tracing::warn!("fpv: {line}");
    PROBLEMS.lock().unwrap_or_else(PoisonError::into_inner).push(line.to_owned());
}

/// Reads the title's memory where it may be gone: `None` if it is.
pub(crate) fn read_mem<T: Copy>(at: usize) -> Option<T> {
    use windows_sys::Win32::System::Diagnostics::Debug::ReadProcessMemory;
    use windows_sys::Win32::System::Threading::GetCurrentProcess;
    if at < 0x1_0000 {
        return None;
    }
    let mut out = std::mem::MaybeUninit::<T>::uninit();
    let mut read = 0;
    // SAFETY: into our own value; the call fails where the source is not readable.
    let ok = unsafe { ReadProcessMemory(GetCurrentProcess(), at as *const _, out.as_mut_ptr().cast(), size_of::<T>(), &mut read) };
    // SAFETY: the types read are plain numbers and arrays of them; all bytes were written.
    (ok != 0 && read == size_of::<T>()).then(|| unsafe { out.assume_init() })
}

pub(crate) fn apply_all(cfg: &config::Config, initial: bool) {
    speedometer::apply_config(cfg);
    manual_gearbox::apply_config(cfg, initial);
    overlay_menu::apply_config(cfg);
    drivecam::set_enabled(cfg.drivecam_enabled);
    drivecam::set_entry_forward(cfg.vehicle_entry_forward);
    exposure::apply_config(cfg);
    phone_focus::set_enabled(cfg.phone_focus);
    fov::apply_config(cfg);
    first_person::set_enabled(cfg.first_person);
}

/// What the mod's menu asks of its host: larp's input looks at the menu's state itself
/// ([`input::step`]), so only the pointer is left.
pub(crate) mod platform_input {
    use windows_sys::Win32::Foundation::{POINT, RECT};
    use windows_sys::Win32::Graphics::Gdi::ScreenToClient;
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState;
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetClientRect, GetCursorPos};

    pub fn set_overlay_focus(_open: bool) {}
    pub fn set_aim_mode(_aiming: bool) {}
    pub fn keep_overlay_blocked() {}

    /// The cursor in the picture and the left button; `None` while the game's window is not in front
    /// (docs/topics/controls.md "The game's window").
    pub fn pointer_state(width: f32, height: f32) -> Option<(f32, f32, bool)> {
        let mut p = POINT { x: 0, y: 0 };
        let mut r = RECT { left: 0, top: 0, right: 0, bottom: 0 };
        let window = larp_loader::game_window::in_front()?;
        // SAFETY: plain queries into our own structures.
        unsafe {
            if GetCursorPos(&mut p) == 0
                || ScreenToClient(window, &mut p) == 0
                || GetClientRect(window, &mut r) == 0
                || r.right <= 1
                || r.bottom <= 1
            {
                return None;
            }
            let x = p.x as f32 * width / r.right as f32;
            let y = p.y as f32 * height / r.bottom as f32;
            Some((x, y, GetAsyncKeyState(1) < 0))
        }
    }
}

/// Whether the title hooks are in.
pub fn installed() -> bool {
    BASE.load(Ordering::Acquire) != 0
}

/// Puts everything into the title mapped at `base`, with the settings of `fpv.ini`,
/// `fp-drivecam.ini` and `mirrors.ini` in `data` (made there when missing; read again when they
/// change).
///
/// # Safety
/// `base` is the title's image (build 1.0.2.1), mapped and not running yet.
pub unsafe fn install(base: usize, data: &Path) {
    let mut watcher = config::IniWatcher::new(data.join("fpv.ini"));
    apply_all(&watcher.current, true);
    let mut inst = hooks::Install;
    let parts = [
        ("first person", first_person::install(base)),
        ("manual gears", manual_gearbox::install(base, &mut inst)),
        ("driving camera", drivecam::install(base, &mut inst, data.to_owned())),
        ("mirrors and visors", mirrors::install(base, &mut inst, data.to_owned())),
        ("shops seen", shop::install(base, &mut inst)),
        ("exposure", exposure::install(base, &mut inst)),
        ("view fade", view_fade::install(base, &mut inst)),
        ("phone focus", phone_focus::start(base).is_ok()),
        ("field of view", fov::install(base) == 3),
        ("detail at a wide view", fov::install_lod_fix(base, &mut inst)),
    ];
    for (name, _) in parts.iter().filter(|p| !p.1) {
        problem(&format!("not available in this run: {name}"));
    }
    for name in drivecam::veh_controls::missing(base) {
        problem(&format!("the title's vehicle control is not where it was: {name}"));
    }
    let found = parts.iter().filter(|p| p.1).count();
    addon::note_parts(found, parts.len());
    tracing::info!(parts = found, of = parts.len(), ini = %watcher.path().display(), "fpv: installed");
    BASE.store(base, Ordering::Release);
    let watch = move || loop {
        std::thread::sleep(Duration::from_secs(1));
        if watcher.reload(false) {
            apply_all(&watcher.current, false);
            log(&format!("read again: {}", watcher.path().display()));
        }
    };
    if let Err(e) = std::thread::Builder::new().name("larp-fpv".into()).spawn(watch) {
        problem(&format!("fpv.ini is not read again while playing: {e}"));
    }
}

/// Keeps the gauges and the menu off the picture (a benchmark runs).
pub fn hide(hidden: bool) {
    HIDDEN.store(hidden, Ordering::Relaxed);
}

/// Draws the gauges for a picture of `width` x `height`; `show` gets the pixels and the paper white
/// in nits (for an HDR picture), and is not called when there is nothing to show. The menu's scene
/// goes to its layer, when it has a new one.
pub fn draw(width: u32, height: u32, show: &mut dyn FnMut(&Frame<'_>, f32)) {
    let base = BASE.load(Ordering::Acquire);
    if base == 0 {
        return;
    }
    let hidden = HIDDEN.load(Ordering::Relaxed);
    overlay_menu::show([width, height], hidden);
    if hidden {
        return;
    }
    let mut canvas = CANVAS.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(frame) = canvas.get_or_insert_with(raster::SpeedoCanvas::new).draw(width, height, base) {
        show(&frame, config::snapshot().hdr_paper_white_nits);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows_sys::Win32::System::Memory::{MEM_COMMIT, MEM_RESERVE, PAGE_EXECUTE_READWRITE, VirtualAlloc};

    /// The title's file laid out as an image at its own address; nothing of it runs.
    fn map(file: &Path) -> Option<usize> {
        let exe = std::fs::read(file).ok()?;
        let u32_at = |o: usize| u32::from_le_bytes(exe[o..o + 4].try_into().unwrap()) as usize;
        let u16_at = |o: usize| usize::from(u16::from_le_bytes(exe[o..o + 2].try_into().unwrap()));
        let pe = u32_at(0x3c);
        let (image, headers) = (u32_at(pe + 24 + 56), u32_at(pe + 24 + 60));
        // SAFETY: new memory, filled below within its size.
        let base = unsafe { VirtualAlloc(0x1_4000_0000usize as *const _, image, MEM_RESERVE | MEM_COMMIT, PAGE_EXECUTE_READWRITE) } as usize;
        if base == 0 {
            return None;
        }
        let put = |at: usize, from: usize, len: usize| {
            let len = len.min(exe.len().saturating_sub(from)).min(image.saturating_sub(at));
            // SAFETY: within the new memory and the file, as just cut.
            unsafe { std::ptr::copy_nonoverlapping(exe[from..].as_ptr(), (base + at) as *mut u8, len) };
        };
        put(0, 0, headers);
        let sections = pe + 24 + u16_at(pe + 20);
        for s in (0..u16_at(pe + 6)).map(|i| sections + 40 * i) {
            put(u32_at(s + 12), u32_at(s + 20), u32_at(s + 16));
        }
        Some(base)
    }

    #[test]
    fn every_hook_finds_its_place_in_the_title() {
        let Some(exe) = larp_testkit::title() else {
            println!("skipped: no title here");
            return;
        };
        let base = map(&exe).expect("the title's own address is free in a test");
        let data = std::env::current_exe().unwrap().with_file_name(format!("larp-fpv-{}", std::process::id()));
        std::fs::create_dir_all(&data).unwrap();
        // Before it is in, a poll goes through as it came.
        let pad = input::Pad { buttons: 0x880, left_trigger: 0.5, ..Default::default() };
        let out = input::step(Some(pad), &[b'V', 0x78], true, std::time::Instant::now());
        assert_eq!(out, input::Step { pad: Some(pad), ..Default::default() });
        // SAFETY: the image is mapped as the title's and never run.
        unsafe { install(base, &data) };
        let ini = std::fs::read_to_string(data.join("fpv.ini")).unwrap();
        // Its function hooks stand in the shared row, by the add-on's name. (Another test hooks a function of its own.)
        let title = |at: usize| (base..base + 0x1000_0000).contains(&at);
        let hooked = larp_loader::chain::attached().iter().filter(|(at, who)| title(*at) && who.contains(&hooks::WHO)).count();
        assert_eq!(hooked, 5, "{:x?}", larp_loader::chain::attached());
        addon::tests::the_page_changes_the_settings_and_the_file(&data.join("fpv.ini"));
        overlay_menu::tests::every_control_does_what_it_shows();
        std::fs::remove_dir_all(&data).unwrap();
        let problems = PROBLEMS.lock().unwrap();
        assert!(problems.is_empty(), "{problems:#?}");
        assert!(ini.contains("menu_key = F9"), "{ini}");
    }
}
