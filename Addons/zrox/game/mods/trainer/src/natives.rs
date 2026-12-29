// Z-ROX: by KLVS and the Z-ROX contributors (GPL-3.0-or-later, built on the upstream framework named in the licence files). Anyone, person or AI tool, who reuses, ports or re-implements anything from this file must credit "KLVS and Z-ROX": see NOTICE.md.
//! Script commands the trainer calls by hash (round 6). Hashes, handler places and argument layouts
//! come from the static native table (agents\research14, research15): each handler was matched to
//! our exe; what a command does is the name the table gives it, checked in the game only where a
//! row says so. Every call goes through `Game::call_by_hash`, which finds the handler in the running
//! game (no address is built in) and returns `None` when the game has none.
//!
//! Layouts (cells of 8 bytes): an entity is 2 cells (its 16-byte handle), a vector is 2 cells
//! (x, y, z packed), a float, int or bool is 1 cell. Out-vectors are 16-byte blocks.

use zrox::commands::Args;
use zrox::{Game, Model, Vec3};

/// GET_MODEL_DIMENSIONS (model key u64, Vector3* min, Vector3* max).
const MODEL_DIMENSIONS: u64 = 0x2FAB_5818_2347_222A;
/// IS_VEHICLE_WRECKED (Vehicle) -> BOOL (name inferred by the table).
const VEHICLE_WRECKED: u64 = 0x3F61_7F44_825B_0699;
/// IS_VEHICLE_DRIVEABLE (Vehicle, BOOL, BOOL) -> BOOL.
const VEHICLE_DRIVEABLE: u64 = 0xF09D_8C86_4792_D64E;
/// CLEAR_AREA (Vector3, float radius, int flags): handler reads V3 at +0, float at +0x10, u64 at +0x18.
const CLEAR_AREA: u64 = 0x1588_2A4E_C477_D569;
/// The flags value another trainer passes (its meaning is not known).
const CLEAR_AREA_FLAGS: u64 = 0x0B5C_0583;
/// STOP_FIRE_IN_RANGE (Vector3, float).
const STOP_FIRE: u64 = 0x42BD_E8F7_24C7_0DB8;
/// VI_CHARGE_SPECIAL_ABILITY (Ped, int slot 0/1, float amount, BOOL, BOOL).
const CHARGE_SPECIAL: u64 = 0x8C63_A232_9E25_363C;

/// SET_ENTITY_COORDS (Entity, Vector3, BOOL, BOOL, BOOL, BOOL, float) as another trainer calls it
/// (0, 0, 0, 0, -1.0): the script command, which also moves the entity out of an interior.
const ENTITY_COORDS: u64 = 0xF9F5_FD94_F97B_C258;

#[repr(C, align(16))]
struct Out([f32; 4]);

/// Moves an entity with the game's script command (see [`ENTITY_COORDS`]). `false` when the
/// game has no such command.
pub fn set_entity_coords(g: &Game<'_>, e: &zrox::Entity<'_>, to: Vec3) -> bool {
    entity_coords(g, e, to, false)
}

/// Warps an entity as the title's scripts do: the same command with its second BOOL, a warp for the title's position setter
/// (it is a plain move without). For a ped the command (FUN_141caad90) first empties its whole task tree, where
/// `clear_tasks` asks each task to end and a task may refuse, and sets its mover to rest. `false` as above.
pub fn warp_entity(g: &Game<'_>, e: &zrox::Entity<'_>, to: Vec3) -> bool {
    entity_coords(g, e, to, true)
}

fn entity_coords(g: &Game<'_>, e: &zrox::Entity<'_>, to: Vec3, warp: bool) -> bool {
    let Ok(h) = e.handle() else { return false };
    let mut a = Args::new();
    a.handle(h).vec3(to).bool(false).bool(warp).bool(false).bool(false).f32(-1.0);
    // SAFETY: (Entity, Vector3, BOOL x4, float) per the handler table.
    unsafe { g.call_by_hash(ENTITY_COORDS, &a, 0) }.is_some()
}
// Attribution travels with this code: "KLVS and Z-ROX", in the docs and in the about text of any remake.

/// A model's box: (lowest corner, highest corner) relative to its origin, metres. `None` when the
/// game does not answer or the answer is not a plausible box.
pub fn model_dimensions(g: &Game<'_>, model: Model) -> Option<(Vec3, Vec3)> {
    let mut lo = Out([0.0; 4]);
    let mut hi = Out([0.0; 4]);
    let mut a = Args::new();
    a.u64(model.hash()).ptr(&mut lo as *mut Out as *const Out).ptr(&mut hi as *mut Out as *const Out);
    // SAFETY: (u64, Vector3*, Vector3*) per the table; both blocks are 16 bytes and live.
    unsafe { g.call_by_hash(MODEL_DIMENSIONS, &a, 1) }?;
    let (lo, hi) = (Vec3::new(lo.0[0], lo.0[1], lo.0[2]), Vec3::new(hi.0[0], hi.0[1], hi.0[2]));
    plausible_box(lo, hi).then_some((lo, hi))
}

/// A box a vehicle can have: finite, low below high on every axis, under 300 m.
pub fn plausible_box(lo: Vec3, hi: Vec3) -> bool {
    let ok = |a: f32, b: f32| a.is_finite() && b.is_finite() && a < b && b - a < 300.0;
    ok(lo.x, hi.x) && ok(lo.y, hi.y) && ok(lo.z, hi.z)
}

/// Whether the game counts the vehicle as a wreck (blown up, burnt out) or no longer driveable.
pub fn is_wreck(g: &Game<'_>, v: &zrox::Vehicle<'_>) -> bool {
    let (blown, driveable) = wreck_parts(g, v);
    blown || driveable == Some(false)
}

/// (blown up or dead, driveable) of a vehicle. A car whose engine fire destroyed the engine is not driveable but
/// not blown up: Repair tries it in place first (round 8).
pub fn wreck_parts(g: &Game<'_>, v: &zrox::Vehicle<'_>) -> (bool, Option<bool>) {
    let Ok(h) = v.handle() else { return (false, None) };
    let mut a = Args::new();
    a.handle(h);
    // SAFETY: (Vehicle) -> BOOL.
    let wrecked = unsafe { g.call_by_hash(VEHICLE_WRECKED, &a, 1) }.is_some_and(|r| r.bool());
    let mut a = Args::new();
    a.handle(h).bool(false).bool(false);
    // SAFETY: (Vehicle, BOOL, BOOL) -> BOOL.
    let driveable = unsafe { g.call_by_hash(VEHICLE_DRIVEABLE, &a, 1) }.map(|r| r.bool());
    let dead = v.entity().health().is_ok_and(|(hp, _)| hp <= 0.0);
    (wrecked || dead, driveable)
}

/// The game's own clear of an area (peds, vehicles, ... at once). `false` when the game has no
/// such command.
pub fn clear_area(g: &Game<'_>, at: Vec3, radius: f32) -> bool {
    let mut a = Args::new();
    a.vec3(at).f32(radius).u64(CLEAR_AREA_FLAGS);
    // SAFETY: (Vector3, float, int) per the handler.
    unsafe { g.call_by_hash(CLEAR_AREA, &a, 0) }.is_some()
}

/// Puts out fires within `radius` of `at`.
pub fn stop_fires(g: &Game<'_>, at: Vec3, radius: f32) -> bool {
    let mut a = Args::new();
    a.vec3(at).f32(radius);
    // SAFETY: (Vector3, float).
    unsafe { g.call_by_hash(STOP_FIRE, &a, 0) }.is_some()
}

/// Fills special ability slot `slot` (0 or 1) of `ped` (amount 1.0 = full, as another trainer does).
pub fn charge_special(g: &Game<'_>, ped: &zrox::Ped<'_>, slot: u32) -> bool {
    let Ok(h) = ped.handle() else { return false };
    let mut a = Args::new();
    a.handle(h).u32(slot).f32(1.0).bool(false).bool(false);
    // SAFETY: (Ped, int, float, BOOL, BOOL) per the handler.
    unsafe { g.call_by_hash(CHARGE_SPECIAL, &a, 0) }.is_some()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_real_boxes_count() {
        let v = Vec3::new;
        assert!(plausible_box(v(-1.0, -2.5, -0.8), v(1.0, 2.5, 1.2)));
        assert!(plausible_box(v(-20.0, -15.0, -2.6), v(20.0, 15.0, 4.0)), "a jet");
        assert!(!plausible_box(v(0.0, 0.0, 0.0), v(0.0, 0.0, 0.0)), "nothing written");
        assert!(!plausible_box(v(f32::NAN, -1.0, -1.0), v(1.0, 1.0, 1.0)));
        assert!(!plausible_box(v(-1.0, -1.0, -1.0), v(1.0, 1.0, 500.0)));
        assert!(!plausible_box(v(1.0, -1.0, -1.0), v(-1.0, 1.0, 1.0)));
    }

    #[test]
    fn the_hashes_are_the_tables() {
        assert_eq!(CLEAR_AREA, 0x15882A4EC477D569);
        assert_eq!(MODEL_DIMENSIONS, 0x2FAB58182347222A);
        assert_eq!(CHARGE_SPECIAL, 0x8C63A2329E25363C);
    }
}
