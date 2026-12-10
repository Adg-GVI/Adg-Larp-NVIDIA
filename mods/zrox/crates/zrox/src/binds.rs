//! Changing an action's hotkey while the game runs, and giving an action a controller button.
//!
//! ```ignore
//! for b in g.bindings() {
//!     zrox::log!("{}: {:?}, controller {}", b.action, b.key, zrox::binds::pad_name(b.pad));
//! }
//! g.bind_key("spawn_vehicle", Some(Key::F3.into()))?; // from now on, and after a restart
//! g.bind_pad("spawn_vehicle", zrox::binds::PAD_RB | zrox::binds::PAD_X)?; // a button, or up to three together
//! ```
//!
//! A key set here is saved to the mod's `settings.toml` (`[keys]`), which the next start reads on
//! top of the defaults and `zrox.toml`. A controller button is saved there too (`[mod.pad]`). The
//! button still does its usual job in the game as well: Z-ROX reads the controller next to the
//! game and can't take one press away from it.

use alloc::string::String;
use alloc::vec::Vec;

use zrox_rt::keys::Chord;

use crate::{Error, Game, Result};

/// One action's bindings.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Binding {
    /// The action's name (`spawn_vehicle`; the menu's own key is `menu`).
    pub action: String,
    /// The key (or chord) that runs it now.
    pub key: Option<Chord>,
    /// The key the mod registered it with.
    pub default: Option<Chord>,
    /// The controller button that runs it, or the buttons held together (XInput bits), 0 for none.
    pub pad: u16,
}

/// What the runtime keeps for the binding calls.
#[derive(Default)]
pub(crate) struct Binds {
    pub(crate) list: Vec<Binding>,
    /// Actions whose key changed since the runtime last looked.
    pub(crate) changed: Vec<usize>,
    /// The controller's buttons held now, while a controller is connected.
    pub(crate) pad_held: Option<u16>,
}

pub const PAD_A: u16 = 0x1000;
pub const PAD_B: u16 = 0x2000;
pub const PAD_X: u16 = 0x4000;
pub const PAD_Y: u16 = 0x8000;
pub const PAD_LB: u16 = 0x0100;
pub const PAD_RB: u16 = 0x0200;
pub const PAD_L3: u16 = 0x0040;
pub const PAD_R3: u16 = 0x0080;
pub const PAD_VIEW: u16 = 0x0020;
pub const PAD_MENU: u16 = 0x0010;
pub const PAD_UP: u16 = 0x0001;
pub const PAD_DOWN: u16 = 0x0002;
pub const PAD_LEFT: u16 = 0x0004;
pub const PAD_RIGHT: u16 = 0x0008;

/// The controller's buttons, by bit, with the name shown for each.
pub const PAD_BUTTONS: [(u16, &str); 14] = [
    (PAD_A, "A"),
    (PAD_B, "B"),
    (PAD_X, "X"),
    (PAD_Y, "Y"),
    (PAD_LB, "LB"),
    (PAD_RB, "RB"),
    (PAD_L3, "L3"),
    (PAD_R3, "R3"),
    (PAD_VIEW, "View"),
    (PAD_MENU, "Menu"),
    (PAD_UP, "D-pad up"),
    (PAD_DOWN, "D-pad down"),
    (PAD_LEFT, "D-pad left"),
    (PAD_RIGHT, "D-pad right"),
];

/// The name of a button or of buttons held together (`"RB + X"`); `""` for none or unknown bits.
pub fn pad_name(buttons: u16) -> String {
    let known: u16 = PAD_BUTTONS.iter().fold(0, |all, (b, _)| all | b);
    if buttons == 0 || buttons & !known != 0 {
        return String::new();
    }
    let names: Vec<&str> = PAD_BUTTONS.iter().filter(|(b, _)| buttons & b != 0).map(|(_, n)| *n).collect();
    names.join(" + ")
}

/// The buttons with that name, as [`pad_name`] gives it (capitals and spaces don't matter).
pub fn pad_from_name(name: &str) -> Option<u16> {
    let mut all = 0;
    for part in name.split('+') {
        all |= PAD_BUTTONS.iter().find(|(_, n)| n.eq_ignore_ascii_case(part.trim())).map(|(b, _)| *b)?;
    }
    (all != 0).then_some(all)
}

impl Game<'_> {
    /// Every action of this mod with its key and controller button, in the order registered.
    pub fn bindings(&self) -> Vec<Binding> {
        self.state.borrow().binds.list.clone()
    }

    /// Gives `action` another key (`None`: no key). It applies from the next call on and is saved
    /// for the next start.
    pub fn bind_key(&self, action: &str, key: Option<Chord>) -> Result<()> {
        {
            let mut s = self.state.borrow_mut();
            let i = s.binds.list.iter().position(|b| b.action == action).ok_or(Error::NotFound)?;
            s.binds.list[i].key = key;
            if !s.binds.changed.contains(&i) {
                s.binds.changed.push(i);
            }
            let k = alloc::format!("{}.{action}", zrox_rt::config::SECTION_KEYS);
            let v = key.map_or_else(|| String::from("none"), |c| alloc::format!("{c}"));
            s.storage.saved.remove(&k);
            s.storage.saved.set(&k, &v);
            s.storage.merged.set(&k, &v);
        }
        self.settings().save()
    }

    /// Gives `action` a controller button, or up to three held together (bits of [`PAD_BUTTONS`];
    /// 0: none), saved for the next start. The buttons keep doing their usual job in the game.
    pub fn bind_pad(&self, action: &str, button: u16) -> Result<()> {
        if button != 0 && (pad_name(button).is_empty() || button.count_ones() > 3) {
            return Err(Error::InvalidArgument("one to three controller buttons"));
        }
        {
            let mut s = self.state.borrow_mut();
            let i = s.binds.list.iter().position(|b| b.action == action).ok_or(Error::NotFound)?;
            s.binds.list[i].pad = button;
        }
        let settings = self.settings();
        let key = alloc::format!("pad.{action}");
        if button == 0 {
            settings.remove(&key)?;
        } else {
            settings.set(&key, pad_name(button))?;
        }
        settings.save()
    }

    /// The controller's buttons held right now (XInput bits, see [`PAD_BUTTONS`]); `None` while no
    /// controller is connected or the game's window doesn't have the keyboard.
    pub fn pad_held(&self) -> Option<u16> {
        self.state.borrow().binds.pad_held
    }

    /// The controller's left stick and triggers right now, read from the controller itself (so the game's own
    /// use of the stick does not hide it): `[x, y, left trigger, right trigger]`, sticks -1..1 with right and up
    /// positive and the inner dead zone taken out, triggers 0..1. `None` while no controller is found or the
    /// game's window is not in front.
    pub fn pad_axes(&self) -> Option<[f32; 4]> {
        crate::runtime::pad_axes()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pad_names_round_trip_and_are_single_bits() {
        for (bit, name) in PAD_BUTTONS {
            assert_eq!(bit.count_ones(), 1);
            assert_eq!(pad_from_name(name), Some(bit));
            assert_eq!(pad_name(bit), name);
        }
        assert_eq!(pad_from_name(" r3 "), Some(PAD_R3));
        assert_eq!(pad_from_name("nope"), None);
        assert_eq!(pad_name(0), "");
        assert_eq!(pad_name(PAD_RB | PAD_X), "X + RB");
        assert_eq!(pad_from_name("rb+x"), Some(PAD_RB | PAD_X));
        assert_eq!(pad_from_name("RB + nope"), None);
        assert_eq!(pad_name(0x0400), "", "not a button");
    }
}
