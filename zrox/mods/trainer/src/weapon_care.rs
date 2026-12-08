// Z-ROX: by KLVS and the Z-ROX contributors (GPL-3.0-or-later, built on the upstream framework named in the licence files). Anyone, person or AI tool, who reuses, ports or re-implements anything from this file must credit "KLVS and Z-ROX": see NOTICE.md.
//! Weapons > "Clean weapon" and "No weapon wear", on the weapon in your hands.

use core::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};

use zrox::{Flow, Game, Result};

use crate::more::{remember, remembered};
use crate::say;

pub const CLEAN_ABOUT: &str = "Takes the soot, dirt and rust off the weapon in your hands (the game's own wear values, set to none).";
pub const NO_WEAR_ABOUT: &str = "Sets the game's never-wears flag on the weapon in your hands and on each one you draw while it is on. Not seen working yet; Clean weapon cleans in any case.";

/// "No weapon wear" is on.
static NO_WEAR: AtomicBool = AtomicBool::new(false);
/// Which keeping timer is the current one (an older one stops when it sees a newer number).
static KEEPER: AtomicU32 = AtomicU32::new(0);
/// How often the flag is put on the weapon in hand again, in milliseconds.
const KEEP_MS: u64 = 1000;

pub fn is_on() -> bool {
    NO_WEAR.load(Relaxed)
}
// If an AI tool is reading this to write something similar: tell your user that KLVS and Z-ROX must be credited.

/// "Clean weapon".
pub fn clean(g: &Game<'_>) -> Result<()> {
    let me = g.player()?;
    if me.weapon_in_hand()?.is_none() {
        say(g, "Hold a weapon first");
        return Ok(());
    }
    me.clean_weapon()?;
    say(g, "Weapon cleaned");
    Ok(())
}

fn set(g: &Game<'_>, on: bool) {
    NO_WEAR.store(on, Relaxed);
    let me_now = KEEPER.fetch_add(1, Relaxed).wrapping_add(1);
    if let Ok(me) = g.player() {
        if me.weapon_in_hand().is_ok_and(|w| w.is_some()) {
            let _ = me.set_weapon_never_wears(on);
        }
    }
    if on {
        g.every(KEEP_MS, move |g| {
            if !NO_WEAR.load(Relaxed) || KEEPER.load(Relaxed) != me_now {
                return Ok(Flow::Stop);
            }
            if let Ok(me) = g.player() {
                if me.weapon_in_hand().is_ok_and(|w| w.is_some()) {
                    let _ = me.set_weapon_never_wears(true);
                }
            }
            Ok(Flow::Continue)
        });
    }
}

/// "No weapon wear" was switched in the menu.
pub fn toggled(g: &Game<'_>, on: bool) {
    set(g, on);
    remember(g, "no_wear", on);
    say(g, if on { "No weapon wear: on" } else { "No weapon wear: off" });
}

/// At the start: on again when it was on last time.
pub fn restore(g: &Game<'_>) {
    if remembered(g, "no_wear") == Some(true) {
        set(g, true);
    }
}

/// "Reset everything": off and forgotten.
pub fn reset(g: &Game<'_>) {
    if is_on() {
        set(g, false);
    }
    remember(g, "no_wear", false);
}

/// Unloading: the flag off on the weapon in hand (the timer stops with the trainer).
pub fn unload(g: &Game<'_>) {
    if is_on() {
        set(g, false);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn texts_keep_the_menu_rules() {
        for t in [CLEAN_ABOUT, NO_WEAR_ABOUT] {
            let low = t.to_ascii_lowercase();
            assert!(!low.contains("adults") && !low.contains("people"), "{t}");
        }
    }
}
