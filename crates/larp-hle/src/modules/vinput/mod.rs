//! Our input (CGBJ's, from the main tree's `victory-hle`), the default on
//! core 3 (docs/topics/core3-additions.md, "Our input on core 3"; docs/topics/controls.md):
//!
//! * `gameinput.dll` ([`gameinput`]): the host's pads (XInput, and DualShock
//!   4 and DualSense read over HID, [`gameinput::sony`]) and the keyboard
//!   and mouse as one pad that never goes ([`kbm`], our key map and
//!   `keymap.txt`), the Z-ROX mod menu's shared page;
//! * the mouse turning the title's cameras ([`camlook`]), moving its map's
//!   cursor ([`mapcursor`]), holding a vehicle camera where it left it;
//! * what the player is in, for the key map ([`vehicle`]), and what is in
//!   its hands, for the left button ([`weapon`]);
//! * keys on the title's button prompts ([`keyglyphs`]).
//!
//! larp's own input (Darner's `gameinput::mnk`, `menumouse`, `mouselook`,
//! and SDL's pads) stays compiled and is used with `VICTORY_INPUT=larp`.
//! What ours asked of the main tree's other crates is answered in [`glue`].

pub(crate) mod camlook;
pub(crate) mod detour;
pub(crate) mod gameinput;
pub(crate) mod glue;
pub(crate) mod kbm;
pub(crate) mod keyglyphs;
pub(crate) mod mapcursor;
pub(crate) mod vehicle;
pub(crate) mod weapon;

// Ours reach these as their siblings, as in the main tree.
use super::{xasync, xgameruntime};

/// Whether our input is used (`VICTORY_INPUT`: `larp` picks larp's own; ours
/// otherwise). Read once: the title's `gameinput.dll` and the hooks are
/// chosen before it runs.
pub fn ours() -> bool {
    static OURS: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *OURS.get_or_init(|| {
        let larps = std::env::var("VICTORY_INPUT").is_ok_and(|v| v.trim().eq_ignore_ascii_case("larp"));
        tracing::info!(
            input = if larps { "larp's (VICTORY_INPUT=larp)" } else { "ours (keymap, camera look, map cursor, key glyphs, PlayStation pads)" },
            "input: chosen"
        );
        !larps
    })
}

/// Puts our hooks into the title's image at `base`, before it runs: the
/// switches from `settings.toml` first, then camera look and the vehicle
/// camera's re-centring, the map's cursor, the prompts' keys.
pub fn install(base: usize) {
    glue::settings::load();
    camlook::install(base);
    mapcursor::install(base);
    keyglyphs::install(base);
}

/// What our input does with a window message of the title's window
/// (`larp_gpu::on_window_input`): the cursor hidden over the picture while
/// the mouse is the camera's.
pub(crate) fn window_message(_hwnd: *mut std::ffi::c_void, message: u32, _wparam: usize, lparam: isize) -> Option<isize> {
    use windows_sys::Win32::UI::WindowsAndMessaging as wm;
    if message == wm::WM_SETCURSOR && (lparam & 0xFFFF) as u32 == wm::HTCLIENT && kbm::cursor_hidden() {
        // SAFETY: no cursor.
        unsafe { wm::SetCursor(std::ptr::null_mut()) };
        return Some(1);
    }
    None
}
