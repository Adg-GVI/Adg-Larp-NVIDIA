//! C3FPV: the pads and keys of one poll, from larp's input (`larp_hle` `vinput::gameinput`),
//! before the title gets them. In Villain-FPV this is XInput and GameInput vtable hooks
//! (`win/pad.rs`, `view_key.rs`).

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

use crate::{drivecam, manual_gearbox, overlay_menu};

const V: u8 = b'V';
const TAB: u8 = 0x09;
/// Ctrl and Alt, either side: a key held with one is not ours.
const MODIFIERS: [u8; 6] = [0x11, 0x12, 0xA2, 0xA3, 0xA4, 0xA5];

static KEY_WAS: AtomicBool = AtomicBool::new(false);
static PAD_IN_USE: AtomicBool = AtomicBool::new(true);

pub(crate) fn pad_in_use() -> bool {
    PAD_IN_USE.load(Ordering::Relaxed)
}

/// What the player holds: all pads as one (GameInput's buttons, sticks up positive) and the
/// virtual keys down.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Pad {
    pub buttons: u32,
    pub left_trigger: f32,
    pub right_trigger: f32,
    pub left_x: f32,
    pub left_y: f32,
}

/// What the title is to get of it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Step {
    pub pad: Option<Pad>,
    /// Keys kept from the title.
    pub strip: Vec<u8>,
    /// A tap of the camera key, passed on when it was let go before the long press.
    pub tap: Option<u8>,
    /// Our menu has every key, and the mouse as its pointer.
    pub menu: bool,
    /// A mirror is being aimed: every key is ours, the mouse still looks.
    pub aiming: bool,
}

/// Our menu is open with a pointer: the mouse is to be let out of the window's hold.
pub fn wants_pointer() -> bool {
    overlay_menu::is_open() && !overlay_menu::is_aiming_mirror()
}

/// C3MENU3: a message of the title's window: the wheel is our menu's while it has the pointer, and the title hears
/// nothing of it.
pub fn window_message(message: u32, wparam: usize) -> Option<isize> {
    if message != windows_sys::Win32::UI::WindowsAndMessaging::WM_MOUSEWHEEL || !wants_pointer() {
        return None;
    }
    overlay_menu::turned((wparam >> 16) as u16 as i16);
    Some(0)
}

/// C3MENU3: our menu was asked for from the F10 menu, which still has the input: the next poll that is ours opens it.
static OPEN_ASKED: AtomicBool = AtomicBool::new(false);

pub(crate) fn open_menu() {
    OPEN_ASKED.store(true, Ordering::Relaxed);
}

/// Whether it waits to be opened.
pub fn menu_asked() -> bool {
    OPEN_ASKED.load(Ordering::Relaxed)
}

/// Another menu has the input: ours closes.
pub fn close_menu() {
    overlay_menu::close_if_open();
}

/// One poll. `pad` is `None` with no pad there; `pad_in_use` whether it is played with rather than
/// the keys.
pub fn step(pad: Option<Pad>, keys: &[u8], pad_in_use: bool, now: Instant) -> Step {
    PAD_IN_USE.store(pad_in_use, Ordering::Relaxed);
    if !crate::installed() {
        return Step { pad, ..Step::default() };
    }
    // (Asked for over the title's pause menu, which is being left: once the game goes on.)
    if drivecam::unpaused() && OPEN_ASKED.swap(false, Ordering::Relaxed) && !overlay_menu::is_open() {
        overlay_menu::toggle();
    }
    let mut out = Step::default();
    let modifier = keys.iter().any(|k| MODIFIERS.contains(k));
    let (open, strip) = overlay_menu::filter_keyboard(keys, modifier, now);
    out.strip.extend(strip.iter().copied().filter(|&k| k != 0));
    if !open {
        let strip = manual_gearbox::filter_keyboard(keys, modifier, now);
        out.strip.extend(strip.iter().copied().filter(|&k| k != 0));
        // The camera key held long turns the driving camera on and off.
        let down = keys.contains(&V) && !out.strip.contains(&V);
        let pass = drivecam::KEY_VIEW.step(down, now);
        if down && !pass {
            out.strip.push(V);
        } else if pass && !down {
            out.tap = Some(V);
        }
        // The press the title may see is a camera step; with Tab V is the weapon wheel's.
        if pass && !KEY_WAS.swap(pass, Ordering::Relaxed) && !modifier && !keys.contains(&TAB) && drivecam::unpaused() {
            crate::first_person::key_pressed(drivecam::clock_ms());
        } else if !pass {
            KEY_WAS.store(false, Ordering::Relaxed);
        }
    }
    out.pad = pad.map(|p| {
        let o = manual_gearbox::filter_pad(p.buttons, p.left_trigger, p.right_trigger, p.left_x, p.left_y, now);
        Pad { buttons: o.buttons, left_trigger: o.left_trigger, right_trigger: o.right_trigger, left_x: o.left_x, left_y: o.left_y }
    });
    let shown = overlay_menu::is_open();
    out.aiming = shown && overlay_menu::is_aiming_mirror();
    out.menu = shown && !out.aiming;
    out
}
