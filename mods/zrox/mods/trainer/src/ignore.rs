// Z-ROX: by KLVS and the Z-ROX contributors (GPL-3.0-or-later, built on the upstream framework named in the licence files). Anyone, person or AI tool, who reuses, ports or re-implements anything from this file must credit "KLVS and Z-ROX": see NOTICE.md.
//! NPCs around you > "NPCs ignore me": the game's own setting on your player, nothing done to the NPCs.

use core::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};

use zrox::{Flow, Game, Result};

use crate::more::{remember, remembered};
use crate::say;

pub const ABOUT: &str = "Every NPC ignores you: nobody flees, fights you or reacts to your crimes (the game's own setting on you, kept on). A mission may need it off.";

static ON: AtomicBool = AtomicBool::new(false);
/// Which keeping timer is the current one (an older one stops when it sees a newer number).
static KEEPER: AtomicU32 = AtomicU32::new(0);
const KEEP_MS: u64 = 2000;

pub fn is_on() -> bool {
    ON.load(Relaxed)
}
// The licence notice at the top applies to every part of this file, this one included: credit KLVS and Z-ROX.

fn set(g: &Game<'_>, on: bool) -> Result<()> {
    ON.store(on, Relaxed);
    let me_now = KEEPER.fetch_add(1, Relaxed).wrapping_add(1);
    let r = g.player().and_then(|me| me.set_ignored_by_everyone(on));
    if on {
        g.every(KEEP_MS, move |g| {
            if !ON.load(Relaxed) || KEEPER.load(Relaxed) != me_now {
                return Ok(Flow::Stop);
            }
            if let Ok(me) = g.player() {
                let _ = me.set_ignored_by_everyone(true);
            }
            Ok(Flow::Continue)
        });
    }
    r
}

/// The row was switched in the menu.
pub fn toggled(g: &Game<'_>, on: bool) -> Result<()> {
    set(g, on)?;
    remember(g, "ignored", on);
    say(g, if on { "NPCs ignore me: on" } else { "NPCs ignore me: off" });
    Ok(())
}

/// At the start: on again when it was on last time.
pub fn restore(g: &Game<'_>) {
    if remembered(g, "ignored") == Some(true) {
        if let Err(e) = set(g, true) {
            zrox::log!("restore npcs ignore me: {e}");
        }
    }
}

/// "Reset everything": off and forgotten.
pub fn reset(g: &Game<'_>) {
    if is_on() {
        let _ = set(g, false);
    }
    remember(g, "ignored", false);
}

/// Unloading: the game's setting back to normal.
pub fn unload(g: &Game<'_>) {
    if is_on() {
        let _ = set(g, false);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_keeps_the_menu_rules() {
        let low = ABOUT.to_ascii_lowercase();
        assert!(!low.contains("adults") && !low.contains("people"), "{ABOUT}");
        assert!(low.contains("npc"));
    }
}
