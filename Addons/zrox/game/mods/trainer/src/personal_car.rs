// Z-ROX: by KLVS and the Z-ROX contributors (GPL-3.0-or-later, built on the upstream framework named in the licence files). Anyone, person or AI tool, who reuses, ports or re-implements anything from this file must credit "KLVS and Z-ROX": see NOTICE.md.
//! Recall an explicitly selected car, or the game's current/last-driven car.
use super::*;

fn car_handle(selected: Option<zrox::ScriptHandle>, last: zrox::ScriptHandle) -> zrox::ScriptHandle {
    selected.unwrap_or(last)
}
// Made for Z-ROX by KLVS and the Z-ROX contributors; reuse in other mods or tools requires naming both.

impl TrainerMenu {
    fn selected_car<'g>(&self, g: &'g Game<'_>) -> Result<zrox::Vehicle<'g>> {
        let handle = car_handle(self.personal_car, zrox::commands::player_vehicle(g));
        let car = g.entity_from_handle(handle).ok().and_then(|entity| entity.as_vehicle());
        match car {
            Some(car) => Ok(car),
            None => {
                say(g, if self.personal_car.is_some() {
                    "Selected car is no longer loaded. Get into a car and remember it again."
                } else { "No current or last-driven car is loaded. Get into your car once first." });
                Err(Error::Refused("no loaded personal car"))
            }
        }
    }

    pub(super) fn remember_personal_car(&mut self, g: &Game<'_>) -> Result<()> {
        let me = g.player()?;
        let Some(car) = me.vehicle()? else {
            say(g, "Get into the car you want to remember first");
            return Ok(());
        };
        self.personal_car = Some(car.handle()?);
        say(g, "Personal car remembered for this session");
        Ok(())
    }

    pub(super) fn bring_personal_car(&self, g: &Game<'_>) -> Result<()> {
        let car = self.selected_car(g)?;
        let me = g.player()?;
        if me.vehicle()?.is_some_and(|current| current.entity() == car.entity()) {
            say(g, "You are already in this car; use Personal car to waypoint");
            return Ok(());
        }
        g.cancel_vehicle_teleport();
        let mut at = me.ahead(crate::numbers::get(crate::numbers::Num::CarBring))?;
        let ground = g.raycast(at + Vec3::new(0.0, 0.0, 3.0), at - Vec3::new(0.0, 0.0, 8.0), zrox::query::Hits::MAP, Some(&car.entity()))?;
        if let Some(hit) = ground { at.z = hit.position.z + 1.0; }
        car.set_position(at)?;
        let _ = car.set_velocity(Vec3::new(0.0, 0.0, 0.0));
        let _ = car.set_heading(me.heading()?);
        say(g, "Personal car brought to you");
        Ok(())
    }

    pub(super) fn personal_car_to_waypoint(&self, g: &Game<'_>) -> Result<()> {
        if g.waypoint().is_none() {
            say(g, "Mark a waypoint on the map first");
            return Ok(());
        }
        let car = self.selected_car(g)?;
        if let Err(error) = g.teleport_vehicle_to_waypoint(&car) {
            say(g, &alloc::format!("Car teleport: {error}"));
            return Err(error);
        }
        say(g, "Loading destination ground; car will move with its occupants");
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn remembered_car_wins_over_another_current_or_last_driven_car() {
        let selected = zrox::ScriptHandle([1, 2]);
        let current = zrox::ScriptHandle([5, 6]);
        assert_eq!(car_handle(Some(selected), current), selected);
        assert_eq!(car_handle(None, current), current);
        assert_eq!(car_handle(None, zrox::ScriptHandle::NONE), zrox::ScriptHandle::NONE);
    }
}
