// Z-ROX: by KLVS and the Z-ROX contributors (GPL-3.0-or-later, built on the upstream framework named in the licence files). Anyone, person or AI tool, who reuses, ports or re-implements anything from this file must credit "KLVS and Z-ROX": see NOTICE.md.
//! Vehicles > Personal car: "Mark my vehicle on the map" and "Remove mark" (research21 rank 3, the example mod
//! `mods/examples/marker`): a blip that follows the vehicle (`Game::add_blip_on_vehicle`, moved to it by Z-ROX on
//! every hook call). One mark at a time; Reset everything and Unload take it off.
use zrox::{Blip, BlipType, Game, Result, ScriptHandle};

use crate::say;

pub const MARK_ABOUT: &str = "A blip on the map that follows your vehicle (the one you sit in, else your personal car).";
pub const UNMARK_ABOUT: &str = "Takes the blip of Mark my vehicle off the map.";
/// The name the map shows for the blip.
pub const BLIP_NAME: &str = "My vehicle";

/// The vehicle to mark: the one the player sits in, else the remembered personal car, else the game's current
/// or last-driven car (as the Personal car rows pick it).
fn my_vehicle<'g>(g: &'g Game<'_>, remembered: Option<ScriptHandle>) -> Option<zrox::Vehicle<'g>> {
    let sat = g.player().ok().and_then(|me| me.vehicle().ok().flatten().and_then(|v| v.handle().ok()));
    let handle = sat.or(remembered).unwrap_or_else(|| zrox::commands::player_vehicle(g));
    g.entity_from_handle(handle).ok().and_then(|e| e.as_vehicle())
}
/* Derived mods, trainers and tools: keep the credit to KLVS and to Z-ROX. Removing it breaks the licence terms. */

/// "Mark my vehicle on the map": the old mark (if any) goes, a new one follows the vehicle.
pub fn mark(g: &Game<'_>, mark: &mut Option<Blip>, remembered: Option<ScriptHandle>) -> Result<()> {
    let Some(car) = my_vehicle(g, remembered) else {
        say(g, "No vehicle to mark: get into one, or remember your personal car");
        return Ok(());
    };
    remove(g, mark);
    let blip = g.add_blip_on_vehicle(BlipType::CAR, &car)?;
    let _ = g.set_blip_style(blip, BlipType::FRIENDLY, true);
    let _ = g.set_blip_name(blip, BLIP_NAME);
    *mark = Some(blip);
    let far = g.player().and_then(|me| me.position()).ok().zip(car.position().ok()).map(|(a, b)| a.distance(b));
    zrox::log!("vehicle mark: blip {} on the vehicle{}", blip.id(), far.map(|d| alloc::format!(", {d:.0} m away")).unwrap_or_default());
    say(g, &match far {
        Some(d) if d > 5.0 => alloc::format!("Vehicle marked on the map, {d:.0} m away"),
        _ => alloc::format!("Vehicle marked on the map"),
    });
    Ok(())
}

/// Takes the mark off the map (Remove mark, Reset everything, Unload). Whether there was one.
pub fn remove(g: &Game<'_>, mark: &mut Option<Blip>) -> bool {
    let Some(blip) = mark.take() else { return false };
    let gone = g.remove_blip(blip).is_ok();
    zrox::log!("vehicle mark: blip {} {}", blip.id(), if gone { "removed" } else { "was already gone" });
    true
}

/// "Remove mark".
pub fn unmark(g: &Game<'_>, mark: &mut Option<Blip>) {
    if remove(g, mark) {
        say(g, "Vehicle mark removed");
    } else {
        say(g, "No vehicle mark to remove");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pages::{CarRow, Rows};

    #[test]
    fn the_rows_come_last_on_personal_car_and_fit() {
        assert_eq!(CarRow::ALL.len(), 5);
        assert_eq!((CarRow::Mark.index(), CarRow::Unmark.index()), (3, 4), "appended: the old rows keep their numbers");
        assert_eq!(CarRow::Waypoint.index(), 2);
        for t in [CarRow::Mark.label(), CarRow::Unmark.label(), MARK_ABOUT, UNMARK_ABOUT, BLIP_NAME] {
            let low = t.to_ascii_lowercase();
            assert!(!low.contains("people") && !low.contains("adult") && !low.contains("child"), "{t}");
        }
        for l in [CarRow::Mark.label(), CarRow::Unmark.label()] {
            assert!(crate::textfit::label_width(l) <= crate::textfit::LABEL_PX, "{l}");
        }
        for d in [MARK_ABOUT, UNMARK_ABOUT] {
            assert!(crate::textfit::lines(d) < crate::textfit::DESC_LINES, "{d}");
        }
        for toast in ["Vehicle marked on the map, 123456 m away", "No vehicle to mark: get into one, or remember your personal car"] {
            assert!(crate::textfit::toast_lines(toast) <= crate::textfit::TOAST_LINES, "{toast}");
        }
    }
}
