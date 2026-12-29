//! Our input (from the main tree's `victory-hle`), the default on
//! core 3 (docs/topics/core3-additions.md, "Our input on core 3"; docs/topics/controls.md):
//!
//! * `gameinput.dll` ([`gameinput`]): the host's pads (XInput, and DualShock
//!   4 and DualSense read over HID, [`gameinput::sony`]) as one pad that never
//!   goes, the keyboard as the title's keyboard, the Z-ROX mod menu's shared
//!   page;
//! * the keyboard and mouse ([`keyboard`]): `larp-controls`, from truekeys.
//!   Keys drive the title's own actions and the mouse its cameras, menus and
//!   map, with no pad between; `controls.txt` in the data folder and the F10
//!   menu's Controls page change them;
//! * the button prompts: keys, the DualShock 4's buttons or the Xbox pad's,
//!   by the device played with.
//!
//! larp's own input (Darner's `gameinput::mnk`, `menumouse`, `mouselook`,
//! and SDL's pads) stays compiled and is used with `VICTORY_INPUT=larp`.
//! What ours asked of the main tree's other crates is answered in [`glue`].

pub(crate) mod gameinput;
pub(crate) mod glue;
mod keyboard;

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
            input = if larps { "larp's (VICTORY_INPUT=larp)" } else { "ours (native keyboard and mouse, key and pad glyphs, PlayStation pads)" },
            "input: chosen"
        );
        !larps
    })
}

/// Puts our hooks into the title's image at `base`, before it runs, with the
/// switches of `settings.toml` read first.
pub fn install(base: usize) {
    glue::settings::load();
    keyboard::install(base);
}

/// C3MENU3: opens (or closes) the Z-ROX menu at the next poll, as a press of the Xbox button does: its row in the
/// Addons tab (`Addons/zrox`).
pub fn open_mod_menu() {
    glue::ask_mod_menu();
}

/// C3MENU3: the key that opens the Z-ROX menu as its trainer said it, a virtual key with [`CTRL`], [`SHIFT`] and
/// [`ALT`] (0: none is set); `None` until the trainer runs.
pub fn mod_menu_key() -> Option<u32> {
    gameinput::menu_share::Share::host().key()
}

/// Has the Z-ROX menu open with virtual key `vk`; false: there is no page to say it on.
pub fn set_mod_menu_key(vk: u8) -> bool {
    gameinput::menu_share::Share::host().ask_key(vk)
}

pub use gameinput::menu_share::{ALT, CTRL, SHIFT};
#[cfg(feature = "monitors")]
pub use gameinput::live; // C3LIVE

/// What our input does with a window message of the title's window
/// (`larp_gpu::on_window_input`): the cursor hidden while the mouse is the
/// camera's and out for the title's menus, the wheel, Alt.
pub(crate) fn window_message(hwnd: *mut std::ffi::c_void, message: u32, wparam: usize, lparam: isize) -> Option<isize> {
    // C3MENU3: the wheel is the F10 menu's while that is open, and the first-person menu's.
    let menus = crate::settings::window_message(message, wparam).or_else(|| larp_fpv::input::window_message(message, wparam));
    menus.or_else(|| larp_controls::window_message(hwnd, message, wparam, lparam))
}
