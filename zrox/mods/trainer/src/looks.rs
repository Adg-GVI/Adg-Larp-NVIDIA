// Z-ROX: by KLVS and the Z-ROX contributors (GPL-3.0-or-later, built on the upstream framework named in the licence files). Anyone, person or AI tool, who reuses, ports or re-implements anything from this file must credit "KLVS and Z-ROX": see NOTICE.md.
//! Vehicles > Looks & parts: tyres that can't burst and neon underglow, on the vehicle you sit in.

use alloc::vec::Vec;
use core::sync::atomic::{AtomicU32, AtomicUsize, Ordering::Relaxed};

use zrox::menu::Row;
use zrox::{Game, Result, Vehicle};

use crate::pages::{LooksRow, Rows};
use crate::say;

pub const TYRES_ABOUT: &str = "The tyres of the vehicle you sit in can't be shot or punctured (the game's own setting, kept with the vehicle). Off: they can burst again.";
pub const NEON_ABOUT: &str = "Underglow lights on all four sides of the vehicle you sit in. Shows only on vehicles that have them. The row shows what the trainer set here.";

/// The vehicle "Neon underglow" was last switched on for (its address and pool slot), 0 for none.
static NEON_AT: AtomicUsize = AtomicUsize::new(0);
static NEON_SLOT: AtomicU32 = AtomicU32::new(0);

fn neon_key(v: &Vehicle<'_>) -> (usize, u32) {
    (v.entity().address(), v.entity().slot())
}
// Attribution travels with this code: "KLVS and Z-ROX", in the docs and in the about text of any remake.

/// Whether the trainer switched the neon of this vehicle on.
fn neon_on(v: &Vehicle<'_>) -> bool {
    let (at, slot) = neon_key(v);
    at != 0 && NEON_AT.load(Relaxed) == at && NEON_SLOT.load(Relaxed) == slot
}

/// The page's rows, from the vehicle you sit in (both off on foot).
pub fn rows(g: &Game<'_>) -> Vec<Row> {
    let me = g.player().ok();
    let car = me.as_ref().and_then(|me| me.vehicle().ok().flatten());
    LooksRow::ALL
        .iter()
        .map(|&r| match r {
            LooksRow::Tyres => {
                let on = car.as_ref().and_then(|v| v.tyres_can_burst().ok()).is_some_and(|can| !can);
                Row::toggle(r.label(), on).description(TYRES_ABOUT)
            }
            LooksRow::Neon => Row::toggle(r.label(), car.as_ref().is_some_and(neon_on)).description(NEON_ABOUT),
            LooksRow::Customs => Row::submenu(r.label()).description(crate::customs::ABOUT),
        })
        .collect()
}

/// A switch of the page was flipped.
pub fn toggled(g: &Game<'_>, row: usize, on: bool) -> Result<()> {
    let me = g.player()?;
    let Some(v) = me.vehicle()? else {
        say(g, "Sit in a vehicle first");
        return Ok(());
    };
    match LooksRow::at(row) {
        Some(LooksRow::Tyres) => {
            v.set_tyres_can_burst(!on)?;
            let now = !v.tyres_can_burst()?;
            say(g, match (on, now) {
                (true, true) => "Tyres can't burst: on",
                (false, false) => "Tyres can't burst: off",
                (false, true) => "Tyres can't burst: the game keeps this vehicle's tyres so",
                (true, false) => "Tyres can't burst: the game did not take it for this vehicle",
            });
        }
        Some(LooksRow::Neon) => {
            v.set_neon(on, on, on, on)?;
            let (at, slot) = neon_key(&v);
            NEON_AT.store(if on { at } else { 0 }, Relaxed);
            NEON_SLOT.store(slot, Relaxed);
            say(g, if on { "Neon underglow: on" } else { "Neon underglow: off" });
        }
        Some(LooksRow::Customs) | None => {}
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn texts_keep_the_menu_rules() {
        for t in [TYRES_ABOUT, NEON_ABOUT] {
            let low = t.to_ascii_lowercase();
            assert!(!low.contains("adults") && !low.contains("people"), "{t}");
        }
    }
}
