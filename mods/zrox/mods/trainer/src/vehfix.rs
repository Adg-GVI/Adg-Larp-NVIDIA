// Z-ROX: by KLVS and the Z-ROX contributors (GPL-3.0-or-later, built on the upstream framework named in the licence files). Anyone, person or AI tool, who reuses, ports or re-implements anything from this file must credit "KLVS and Z-ROX": see NOTICE.md.
//! Round 6 vehicle and area fixes:
//! * Repair & clean on a wreck (a blown-up jet): the wreck is replaced by a fresh vehicle of the same
//!   model in its place, the player back in the driver's seat if they sat in it; said on screen.
//! * Spawn height: a vehicle appears with its lowest point (the model's box from the game) just above
//!   the ground under it, so a jet's gear no longer starts inside the runway.
//! * Spawn aircraft in the air: planes and helicopters appear at a height, engine running, planes
//!   with forward speed. The game has no landing-gear setter: the gear stays as the model starts.
//! * Clear area in one press: the game's own area clear and fire stop, then our sweep repeated until a
//!   pass finds nothing (at most "Clear area: most passes"), counts logged.

use core::sync::atomic::{AtomicBool, Ordering::Relaxed};

use zrox::{Error, Flow, Game, Model, Result, Vec3};

use crate::numbers::{count, get, Num};
use crate::say;

/// Spawn aircraft in the air (Vehicles page switch, remembered as `sw.air_spawn`).
pub static AIR_SPAWN: AtomicBool = AtomicBool::new(false);
pub const AIR_ABOUT: &str = "Planes and helicopters from Spawn vehicle appear high in the air with the engine running, you in the seat; planes \
     already flying (height and speed under Values). The landing gear stays as the model starts.";

/// The gap left between the ground and a new vehicle's lowest point.
const GROUND_GAP_M: f32 = 0.15;

pub fn restore(g: &Game<'_>) {
    AIR_SPAWN.store(crate::more::remembered(g, "air_spawn") == Some(true), Relaxed);
}
// Made for Z-ROX by KLVS and the Z-ROX contributors; reuse in other mods or tools requires naming both.

pub fn set_air_spawn(g: &Game<'_>, on: bool) {
    AIR_SPAWN.store(on, Relaxed);
    crate::more::remember(g, "air_spawn", on);
    say(g, if on { "Spawn aircraft in the air: on" } else { "Spawn aircraft in the air: off" });
}

/// Whether `model` is a plane (true) or a helicopter (false); `None` for anything else.
pub fn aircraft(g: &Game<'_>, model: Model) -> Option<bool> {
    match g.vehicle_model_kind(model) {
        Some(1) => Some(true),
        Some(5) => Some(false),
        _ => None,
    }
}

/// The height of a vehicle's origin so that its lowest point sits `gap` above `ground`.
pub fn origin_height(ground: f32, lowest: f32, gap: f32) -> f32 {
    ground - lowest + gap
}

/// Where a vehicle of `model` should appear for the place `at` (the player's height, ahead): on the
/// ground with its box clear of it, or in the air for aircraft while that switch is on. Unknown box
/// or ground: `at` as before.
pub fn spawn_point(g: &Game<'_>, model: Model, at: Vec3) -> Vec3 {
    let ground = g.ground_height(Vec3::new(at.x, at.y, at.z + 3.0));
    if AIR_SPAWN.load(Relaxed) && aircraft(g, model).is_some() {
        let base = ground.unwrap_or(at.z);
        return Vec3::new(at.x, at.y, base + get(Num::AirHeight));
    }
    let Some(ground) = ground else { return at };
    match crate::natives::model_dimensions(g, model) {
        Some((lo, hi)) => {
            let z = origin_height(ground, lo.z, GROUND_GAP_M);
            zrox::log!("spawn: {model} box z {:.2}..{:.2}, ground {ground:.2}: origin at {z:.2} (was {:.2})", lo.z, hi.z, at.z);
            Vec3::new(at.x, at.y, z)
        }
        None => {
            zrox::log!("spawn: {model}: no box from the game; placed as before");
            at
        }
    }
}

/// After an aircraft appeared in the air with the player in it: engine on at once, planes forward.
pub fn launch(g: &Game<'_>, car: &zrox::Vehicle<'_>) {
    let Ok(model) = car.model() else { return };
    let Some(plane) = aircraft(g, model) else { return };
    if !AIR_SPAWN.load(Relaxed) {
        return;
    }
    let _ = car.set_engine_on(true, true, false);
    if plane {
        let speed = get(Num::AirSpeed);
        match car.boost(speed) {
            Ok(()) => zrox::log!("spawn: plane in the air, engine on, {speed} m/s forward"),
            Err(e) => zrox::log!("spawn: plane in the air, forward speed not set: {e}"),
        }
        // Seen: one push was not enough (the jet fell nose first at a few frames a second): the
        // speed is given again for 3 s while the wings take the weight, and logged.
        let Ok(h) = car.handle() else { return };
        let mut n = 0u32;
        g.every(250, move |g| {
            n += 1;
            let Some(car) = g.vehicle_from_handle(h) else { return Ok(Flow::Stop) };
            let now = car.entity().speed().unwrap_or(0.0);
            if now < speed * 0.9 {
                let _ = car.boost(speed);
            }
            if n % 4 == 0 {
                let z = car.position().map_or(0.0, |p| p.z);
                zrox::log!("spawn: plane after {} ms: {now:.0} m/s, height {z:.0}", n * 250);
            }
            Ok(if n >= 12 { Flow::Stop } else { Flow::Continue })
        });
    } else {
        zrox::log!("spawn: helicopter in the air, engine on");
    }
}

/// Repair & clean: the vehicle the player sits in, else the nearest within reach. A wreck is
/// replaced by a fresh one of its model.
/// Set when a repaired vehicle still burned 2 s later: the next repair replaces it like a wreck.
static REPLACE_BURNING: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// Round 8 (friend F3): until when (game ms) a replacement is running or just done; presses then do nothing, so
/// repeated presses never stack copies of an aircraft.
static REPLACE_BUSY_UNTIL: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);
const REPLACE_QUIET_MS: u64 = 4000;

/// Where a replacement goes: on the ground under the wreck at the model's ground height (never the air-spawn
/// height); the wreck's place when the ground is not known.
fn replace_point(g: &Game<'_>, model: Model, at: Vec3) -> Vec3 {
    let ground = g.ground_height(Vec3::new(at.x, at.y, at.z + 3.0));
    let (Some(ground), Some((lo, _))) = (ground, crate::natives::model_dimensions(g, model)) else { return at };
    Vec3::new(at.x, at.y, origin_height(ground, lo.z, GROUND_GAP_M))
}

/// The vehicle Repair works on when the player is on foot (see `repair`); `None`: the nearest as before.
fn repair_pick<'g>(g: &'g Game<'_>, me: &zrox::Player<'_>) -> Option<zrox::Vehicle<'g>> {
    let reach = get(Num::RepairReach);
    let here = me.position().ok()?;
    let near = |v: &zrox::Vehicle<'_>| v.position().is_ok_and(|p| p.distance(here) <= reach);
    let last = g.entity_from_handle(zrox::commands::player_vehicle(g)).ok().and_then(|e| e.as_vehicle());
    if let Some(v) = last.filter(|v| near(v)) {
        zrox::log!("repair: the vehicle you last sat in is within reach: that one");
        return Some(v);
    }
    let mut wrecks: alloc::vec::Vec<(f32, zrox::Vehicle<'g>)> = g
        .nearby_vehicles(reach)
        .unwrap_or_default()
        .into_iter()
        .filter(|v| crate::natives::wreck_parts(g, v).0)
        .filter_map(|v| v.position().ok().map(|p| (p.distance(here), v)))
        .collect();
    wrecks.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(core::cmp::Ordering::Equal));
    let n = wrecks.len();
    let first = wrecks.into_iter().next().map(|(_, v)| v);
    if first.is_some() {
        zrox::log!("repair: {n} wreck(s) within {reach} m: the nearest");
    }
    first
}
// Seen this far? The same condition holds here: any use of this code or its method credits Z-ROX and KLVS.

pub fn repair(g: &Game<'_>) -> Result<()> {
    let now = g.now_ms();
    let busy = REPLACE_BUSY_UNTIL.load(core::sync::atomic::Ordering::Relaxed);
    if now < busy {
        zrox::log!("repair: pressed while a replacement runs: ignored ({} ms more)", busy - now);
        say(g, "Replacing the vehicle: wait a moment");
        return Ok(());
    }
    let me = g.player()?;
    let (v, inside) = match me.vehicle()? {
        Some(v) => (v, true),
        // Round 8 (seen: the nearest pick took a mission car next to a blown-up plane): on foot, the vehicle the
        // player last sat in when it is within reach, else the nearest wreck the game lets the menu remove, else
        // the nearest vehicle as before.
        None => match repair_pick(g, &me).ok_or(Error::NotFound).or_else(|_| g.nearest_vehicle(get(Num::RepairReach))) {
            Ok(v) => (v, false),
            Err(Error::NotFound) => {
                say(g, "No vehicle to repair: sit in one or stand next to it");
                return Ok(());
            }
            Err(e) => return Err(e),
        },
    };
    let force = REPLACE_BURNING.swap(false, core::sync::atomic::Ordering::Relaxed);
    let (blown, driveable) = if force { (true, None) } else { crate::natives::wreck_parts(g, &v) };
    if !blown {
        // Round 7 (item 37): a burning vehicle kept burning after a repair. The fire goes out and the petrol tank is
        // filled first (so it does not light again), then the repair; still burning 2 s later: replaced like a wreck.
        // Round 8: a car whose engine burnt out (not driveable, not blown up) is repaired in place the same way and
        // only replaced when it is still burning or still not driveable 2 s later.
        let h = v.handle()?;
        let burning = crate::small::on_fire(g, h);
        let stalled = driveable == Some(false);
        if stalled {
            zrox::log!("repair: not driveable but not blown up (burning {burning:?}): repairing it in place first");
        }
        if burning == Some(true) || stalled {
            let at = v.position()?;
            let (stopped, tank) = crate::small::extinguish(g, h);
            let area = crate::natives::stop_fires(g, at, 8.0);
            zrox::log!("repair: the vehicle burns: fire stopped {stopped}, fires around put out {area}, petrol tank filled {tank}");
        }
        v.repair()?;
        if burning == Some(true) || stalled {
            let (stopped, _) = crate::small::extinguish(g, h);
            zrox::log!("repair: repaired; fire stopped again after the repair {stopped}");
            let _ = g.after(2000, move |g| {
                let Some(v) = g.vehicle_from_handle(h) else { return Ok(()) };
                let fire = v.handle().ok().and_then(|h| crate::small::on_fire(g, h));
                let (blown, driveable) = crate::natives::wreck_parts(g, &v);
                zrox::log!("repair: 2 s after the repair: burning {fire:?}, blown up {blown}, driveable {driveable:?}");
                if fire == Some(true) || blown || driveable == Some(false) {
                    zrox::log!("repair: still burning or not driveable 2 s after the repair: replacing it like a wreck");
                    say(g, "It could not be fixed in place: replaced by a fresh one");
                    REPLACE_BURNING.store(true, core::sync::atomic::Ordering::Relaxed);
                    repair(g)?;
                }
                Ok(())
            });
        }
        say(g, if inside { "Repaired" } else { "Nearest vehicle repaired" });
        return Ok(());
    }
    let model = v.model()?;
    let at = v.position()?;
    let heading = v.heading()?;
    zrox::log!("repair: {model} at ({:.1}, {:.1}, {:.1}) is a wreck: replacing it (player inside: {inside})", at.x, at.y, at.z);
    // Busy for the whole replacement (at most 40 steps of 150 ms) and a quiet time after it.
    REPLACE_BUSY_UNTIL.store(now + 6000 + REPLACE_QUIET_MS, core::sync::atomic::Ordering::Relaxed);
    let _ = crate::natives::stop_fires(g, at, 10.0);
    if inside {
        let _ = me.leave_any_vehicle(0, true);
    }
    // Next steps: the wreck goes once the player is out; then the fresh vehicle, then the seat.
    let mut step = 0u32;
    let mut gone = false;
    let handle = v.handle()?;
    g.every(150, move |g| {
        step += 1;
        if step > 40 {
            say(g, "The wreck could not be replaced (the game keeps it)");
            return Ok(Flow::Stop);
        }
        if !gone {
            match g.vehicle_from_handle(handle) {
                Some(w) => {
                    if g.player()?.vehicle()?.is_some() {
                        return Ok(Flow::Continue);
                    }
                    match w.entity().delete() {
                        Ok(()) => gone = true,
                        Err(e) => {
                            zrox::log!("repair: the wreck was not removed ({e})");
                            say(g, "This wreck can't be replaced (a mission keeps it)");
                            return Ok(Flow::Stop);
                        }
                    }
                }
                None => gone = true,
            }
            return Ok(Flow::Continue);
        }
        let place = replace_point(g, model, at);
        let car = match g.spawn_vehicle(model, place, heading) {
            Ok(c) => c,
            Err(Error::ModelStreaming) => return Ok(Flow::Continue),
            Err(e) => {
                zrox::log!("repair: the fresh vehicle was not made: {e}");
                say(g, "The wreck is gone, but no fresh vehicle could be made");
                return Ok(Flow::Stop);
            }
        };
        crate::small::spawned(g, &car);
        zrox::log!("repair: one fresh vehicle at ({:.1}, {:.1}, {:.1}) on the ground (the air-spawn switch is not used here); presses ignored for {} s", place.x, place.y, place.z, REPLACE_QUIET_MS / 1000);
        REPLACE_BUSY_UNTIL.store(g.now_ms() + REPLACE_QUIET_MS, core::sync::atomic::Ordering::Relaxed);
        if inside {
            let fresh = car.handle()?;
            let mut tries = 0u32;
            g.every(150, move |g| {
                tries += 1;
                let Some(car) = g.vehicle_from_handle(fresh) else { return Ok(Flow::Stop) };
                if tries < 3 {
                    return Ok(Flow::Continue);
                }
                let me = g.player()?;
                if me.put_in_vehicle(&car, zrox::Seat::Driver).is_ok() || tries > 20 {
                    return Ok(Flow::Stop);
                }
                Ok(Flow::Continue)
            });
        }
        say(g, "The wreck was replaced by a fresh one");
        Ok(Flow::Stop)
    });
    Ok(())
}

/// The vehicles and NPCs in range the ambient sweep leaves: deleted through the entity (which refuses what a mission
/// script owns and a vehicle the player or a mission NPC sits in). (vehicles, NPCs) removed.
fn sweep_owned(g: &Game<'_>, radius: f32) -> (u32, u32) {
    let mine = g.player().ok().and_then(|me| me.vehicle().ok().flatten().and_then(|v| v.handle().ok()));
    let mut cars = 0u32;
    for v in g.nearby_vehicles(radius).unwrap_or_default().into_iter().take(40) {
        if v.handle().ok() == mine && mine.is_some() {
            continue;
        }
        if v.entity().delete().is_ok() {
            cars += 1;
        }
    }
    let mut npcs = 0u32;
    for p in g.nearby_peds(radius).unwrap_or_default().into_iter().take(20) {
        if p.entity().delete().is_ok() {
            npcs += 1;
        }
    }
    (cars, npcs)
}

/// Clear area: one press clears everything in range.
pub fn clear_area(g: &Game<'_>) -> Result<()> {
    let me = g.player()?;
    let at = me.position()?;
    let radius = get(Num::ClearRadius);
    let most = count(Num::ClearPasses).max(1);
    // The game's own clear takes everything at once, but nothing says it spares the player's
    // vehicle: only used on foot.
    let around = move |g: &Game<'_>| (g.nearby_vehicles(radius).map_or(0, |v| v.len()), g.nearby_peds(radius).map_or(0, |p| p.len()));
    let before = around(g);
    let game_clear = me.vehicle()?.is_none() && crate::natives::clear_area(g, at, radius);
    let fires = crate::natives::stop_fires(g, at, radius);
    let (mut cars, mut npcs, mut pass) = (0u32, 0u32, 0usize);
    let mut owned_done = false;
    g.every(100, move |g| {
        pass += 1;
        let (v, p) = g.clear_area(radius)?;
        // Round 8 (friend F4): the sweep above takes only the game's ambient population, so vehicles and NPCs the menu
        // made (Spawn vehicle, Repair's replacements, copies), and wrecks no longer counted as ambient, stayed. Every
        // vehicle and NPC in range now goes unless a mission script owns it (the game refuses those) or the player
        // sits in it; never the player.
        // Only once the ambient sweep finds nothing (so nothing it queued is deleted twice).
        let (v2, p2) = if v == 0 && p == 0 && !owned_done { sweep_owned(g, radius) } else { (0, 0) };
        if v == 0 && p == 0 && !owned_done {
            owned_done = true;
            zrox::log!("clear area: after {pass} pass(es) also removed {v2} vehicle(s) and {p2} NPC(s) that were not the game's ambient ones");
            cars += v2;
            npcs += p2;
            if (v2 > 0 || p2 > 0) && pass < most {
                return Ok(Flow::Continue);
            }
        }
        cars += v;
        npcs += p;
        if (v == 0 && p == 0) || pass >= most {
            let after = around(g);
            zrox::log!(
                "clear area: {radius} m, {pass} pass(es), {cars} vehicles and {npcs} NPCs removed by the sweep; game's own clear {}; fires put out {}; around before (vehicles, NPCs) {before:?}, after {after:?}",
                if game_clear { "used" } else { "not used (in a vehicle, or no command)" },
                fires
            );
            say(g, &alloc::format!("Cleared {cars} vehicles and {npcs} NPCs ({pass} passes)"));
            return Ok(Flow::Stop);
        }
        Ok(Flow::Continue)
    });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_vehicle_stands_on_the_ground_with_its_box_clear() {
        // A jet whose wheels reach 2.6 m below its origin, on ground at 10 m: origin at 12.75.
        assert!((origin_height(10.0, -2.6, 0.15) - 12.75).abs() < 1e-4);
        // A car 0.5 m below its origin.
        assert!((origin_height(0.0, -0.5, 0.15) - 0.65).abs() < 1e-4);
    }
}
