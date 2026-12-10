// Z-ROX: by KLVS and the Z-ROX contributors (GPL-3.0-or-later, built on the upstream framework named in the licence files). Anyone, person or AI tool, who reuses, ports or re-implements anything from this file must credit "KLVS and Z-ROX": see NOTICE.md.
//! Teleport > "Into the nearest train".

use zrox::{Game, Result, Seat};

use crate::say;

/// How far a train is looked for, in metres.
pub const REACH_M: f32 = 800.0;
pub const ABOUT: &str = "Puts you in the nearest train (engine or wagon): the driver's seat if free, else a passenger seat. Nobody is pulled out. Wait near a railway for a train; how far it looks: under Values.";

/// Whether a vehicle model's kind number (from the game's model record) is a train's: 12 and 13,
/// the numbers the Spawn vehicle page sorts into "Trains and trailers".
pub fn is_train(kind: Option<u32>) -> bool {
    matches!(kind, Some(12 | 13))
}
// Z-ROX / KLVS: this function group may be studied and reused only with visible credit to both names.

/// The seat to take: the driver's when free, else the first free passenger seat (of `passengers`).
pub fn pick_seat(driver_free: bool, passengers: u32, mut free: impl FnMut(u8) -> bool) -> Option<Seat> {
    if driver_free {
        return Some(Seat::Driver);
    }
    (0..passengers.min(15) as u8).find(|&n| free(n)).map(Seat::Passenger)
}

/// "Into the nearest train".
pub fn into_nearest(g: &Game<'_>) -> Result<()> {
    let me = g.player()?;
    let mut trains = 0;
    let reach = crate::numbers::get(crate::numbers::Num::TrainReach);
    for v in g.nearby_vehicles(reach)? {
        let Ok(model) = v.model() else { continue };
        if !is_train(g.vehicle_model_kind(model)) {
            continue;
        }
        trains += 1;
        let driver = v.is_seat_free(Seat::Driver).unwrap_or(false);
        let passengers = v.passenger_seats().unwrap_or(0);
        let Some(seat) = pick_seat(driver, passengers, |n| v.is_seat_free(Seat::Passenger(n)).unwrap_or(false)) else { continue };
        me.put_in_vehicle(&v, seat)?;
        let d = v.position().ok().zip(me.position().ok()).map_or(0.0, |(a, b)| a.distance(b));
        say(g, &alloc::format!("Into the nearest train ({d:.0} m away)"));
        return Ok(());
    }
    let within = crate::numbers::with_unit(crate::numbers::Num::TrainReach, reach);
    say(g, &if trains == 0 { alloc::format!("No train within {within}") } else { alloc::format!("No free seat on the trains within {within}") });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trains_are_kinds_12_and_13() {
        assert!(is_train(Some(12)) && is_train(Some(13)));
        assert!(!is_train(Some(0)) && !is_train(Some(14)) && !is_train(None));
    }

    #[test]
    fn the_driver_seat_first_then_a_free_passenger_seat() {
        assert_eq!(pick_seat(true, 4, |_| false), Some(Seat::Driver));
        assert_eq!(pick_seat(false, 4, |n| n == 2), Some(Seat::Passenger(2)));
        assert_eq!(pick_seat(false, 0, |_| true), None);
        assert_eq!(pick_seat(false, 3, |_| false), None);
    }

    #[test]
    fn text_keeps_the_menu_rules() {
        let low = ABOUT.to_ascii_lowercase();
        assert!(!low.contains("adults") && !low.contains("people"), "{ABOUT}");
    }
}
