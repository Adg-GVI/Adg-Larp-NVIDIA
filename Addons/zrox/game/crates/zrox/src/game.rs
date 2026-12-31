//! The game, as actions see it.
//!
//! [`Game`] is a token: actions receive `&Game`, and only the runtime can make one, inside the hook
//! on the game's cheat-input handler, on Z-ROX's home thread (see `runtime`). Every handle ([`Player`], [`Ped`], [`Vehicle`]) borrows from it, so a handle can't
//! be kept past the action that obtained it, and each handle re-checks that its entity still exists
//! before every use.

use alloc::boxed::Box;
use alloc::vec::Vec;
use core::cell::RefCell;
use core::marker::PhantomData;
use core::ops::Deref;

use zrox_rt::engine::{self, Pool, VehicleParams};
use zrox_rt::layout::game::{
    archetype, damage, money, vehicle_params, DAMAGE_PROOF_ALL, ITEM_CURRENCY_CASH as CURRENCY_CASH, SEAT_DRIVER,
    WANTED_MAX_LEVEL as MAX_WANTED_LEVEL,
};
use zrox_rt::math::{self, Vec3};

use crate::entity::{Entity, EntityKind};
use crate::items::MAX_CASH_AMOUNT;
use crate::{Error, Model, Result, Weapon};

/// How long a newly spawned vehicle waits for its physics instance before giving up.
const VEHICLE_PHYSICS_WAIT_MS: u64 = 5000;
/// How long a given weapon may take to appear in the inventory before the draw is abandoned.
const ARM_TIMEOUT_MS: u64 = 6000;
/// The time between the steps of unloading a movie (the game may still draw it for a frame or two).
const MOVIE_RELEASE_STEP_MS: u64 = 1000;
/// How often invincibility is checked and re-applied if the game changed it.
const INVINCIBLE_CHECK_MS: u64 = 1000;
const NO_DAMAGE: [f32; damage::TYPES] = [0.0; damage::TYPES];

/// Damage-proof flag bits Invincible set on the player and has not cleared yet (process-wide, so a
/// lost or replaced `Invincible` state still knows them as Z-ROX's and never keeps them as "the ped's
/// own").
static PROOFS_OURS: core::sync::atomic::AtomicU32 = core::sync::atomic::AtomicU32::new(0);

/// The damage-proof flags a ped had of its own when Invincible starts: `before` without the bits
/// Z-ROX set itself (`ours`), and none at all when every flag was set or the multipliers were
/// already all zero: both only happen when an earlier Invincible (of this copy or of an older one,
/// e.g. remembered on across a reload) left them. Round 8 (F2): a value our own write produced is
/// never kept as the one to restore.
pub(crate) fn own_proofs(before: u32, ours: u32, multipliers_zero: bool) -> u32 {
    let b = before & DAMAGE_PROOF_ALL;
    if multipliers_zero || b == DAMAGE_PROOF_ALL {
        0
    } else {
        b & !ours
    }
}

/// Work that outlives one action: params the world still points at, weapons waiting to be drawn.
#[derive(Default)]
pub(crate) struct State {
    vehicle_params: Vec<(Box<VehicleParams>, u64)>,
    pending_vehicle_physics: Vec<PendingVehiclePhysics>,
    arming: Vec<Arming>,
    invincible: Option<Invincible>,
    abilities: Abilities,
    world: World,
    teleport: Option<Teleport>,
    /// The last teleport was given up: the ground did not load in time, or the ped went (C3FIDELITY).
    teleport_missed: bool,
    vehicle_teleport: Option<VehicleTeleport>,
    pub(crate) scheduler: crate::schedule::Scheduler,
    /// The command handlers found in the running game, `(hash, rva)` by hash; built on first use.
    pub(crate) command_index: Option<Vec<(u64, u32)>>,
    /// This mod's metadata.
    pub(crate) info: crate::registry::ModInfo,
    pub(crate) models: crate::streaming::Models,
    following: Vec<Follow>,
    /// Movies being unloaded, a step about every second (see `zrox_rt::ui::Release`).
    pub(crate) releasing: Vec<(zrox_rt::ui::Release, u64)>,
    /// Labels whose text a mod replaced, with the room the original text had.
    text_room: Vec<(u32, usize)>,
    /// Player model changes: the player's own ped, and the ped Z-ROX made the player.
    pub(crate) player_swap: crate::player_ped::Swap,
    pub(crate) storage: crate::storage::Storage,
    pub(crate) profiler: crate::profile::Profiler,
    pub(crate) events: crate::events::EventState,
    /// Runtime texture requests and the image files the game may still read for them.
    pub(crate) textures: Vec<(i32, Vec<u8>)>,
    /// Images on screen: `(id, img:// path, where)`.
    pub(crate) images: Vec<(u32, alloc::string::String, crate::textures::ImageRect)>,
    /// A text prompt asked for ([`Game::ask_text`]), and whether one is on screen.
    pub(crate) prompt_request: Option<crate::prompt::Request>,
    pub(crate) prompt_open: bool,
    pub(crate) prompt_cancel: bool,
    /// Test steps for the drawn menu ([`Game::test_menu`]): open/close it, then inputs.
    pub(crate) test_toggle: bool,
    pub(crate) test_inputs: alloc::vec::Vec<crate::menu::Input>,
    /// The actions' keys and controller buttons ([`Game::bindings`]).
    pub(crate) binds: crate::binds::Binds,
}

/// A point blip kept on an entity: moved to it on every hook call.
pub(crate) struct Follow {
    pub(crate) blip: u32,
    pub(crate) ent: usize,
    pub(crate) slot: u32,
    pub(crate) pool: Pool,
}

/// World settings a mod holds: missions and other game systems reset them, so they are re-applied.
#[derive(Default)]
struct World {
    clock_frozen: bool,
    weather: Option<u32>,
    /// C3HUNT: the rain held: how many drops, how heavy.
    rain: Option<[f32; 2]>,
    time_scale: Option<f32>,
    checked: u64,
}

/// A teleport waiting for the ground under its destination to load.
struct Teleport {
    ped: usize,
    slot: u32,
    x: f32,
    y: f32,
    /// The height the player waits at.
    high: f32,
    since: u64,
    /// When the point's own ground was first found (the ground around may still be loading).
    ground_at: Option<u64>,
    /// A fixed landing ([`Player::teleport_exact`]): the height and heading to stand at, whatever
    /// the landing rule says (it is still worked out, and logged as a check of the point).
    exact: Option<(f32, f32)>,
}

/// How long a teleport waits for the ground to load before leaving the player where they are (a
/// far teleport into a dense area streams in for several seconds).
pub const TELEPORT_WAIT_MS: u64 = 15_000;

/// Where a teleport looks for open ground around its point: rings this far out (m)...
const OPEN_RINGS_M: [f32; 3] = [8.0, 16.0, 30.0];
/// ... in these directions (unit x, y).
const OPEN_DIRECTIONS: [(f32, f32); 8] = [
    (1.0, 0.0),
    (0.7071, 0.7071),
    (0.0, 1.0),
    (-0.7071, 0.7071),
    (-1.0, 0.0),
    (-0.7071, -0.7071),
    (0.0, -1.0),
    (0.7071, -0.7071),
];
/// The point's ground counts as a roof when, in every direction, the ground 16-30 m off lies more
/// than this below it (a raised road stays level along itself, so it is not one).
const RAISED_M: f32 = 1.5;
/// Each metre from the point counts as this much height when picking the lowest ground, so nearer
/// ground wins ties.
const NEAR_WEIGHT: f32 = 0.02;
/// Ground below the sea's level is taken as under water even if the water query says nothing.
const SEA_LEVEL_M: f32 = 0.0;
/// Once the point's ground is found, the teleport waits up to this long for the collision around it
/// to load ([`AROUND_FOUND`] of the 24 probes) before picking where to land (run tour1d: Key Lento
/// had 10 of 24 and stayed on the roof).
const AROUND_WAIT_MS: u64 = 4_000;
const AROUND_FOUND: usize = 20;
/// No vehicle's centre within this of a landing point (the ground probe sees only the map: in run
/// tour1c a truck parked on a roadside stop held the player in its box).
const VEHICLE_CLEAR_M: f32 = 6.0;

/// A probed ground point around a teleport's point.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Ground {
    pub at: Vec3,
    /// No water over it, above the sea's level.
    pub dry: bool,
    /// No vehicle within [`VEHICLE_CLEAR_M`], nothing standing over it.
    pub clear: bool,
}

impl Ground {
    fn free(&self) -> bool {
        self.dry && self.clear
    }
}

/// Why a teleport landed where it did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Landing {
    /// On the point's own ground.
    Own,
    /// Off a roof: the lowest free ground around.
    OffRoof,
    /// Out of the water: the nearest free ground.
    OutOfWater,
    /// Away from a vehicle: the nearest free ground.
    AwayFromVehicle,
    /// Nothing free around: the point's own ground all the same.
    NothingFree,
}

impl Landing {
    fn says(self) -> &'static str {
        match self {
            Self::Own => "its own ground",
            Self::OffRoof => "off a roof, the lowest free ground",
            Self::OutOfWater => "out of the water, the nearest free ground",
            Self::AwayFromVehicle => "away from a vehicle or object over the point, the nearest free ground",
            Self::NothingFree => "nothing free within 30 m: its own ground",
        }
    }
}

/// Whether ground at `p` is dry: above the sea's level, and no water over it (the title's own
/// water query answers only where water lies over the ground).
fn is_dry(p: Vec3) -> bool {
    p.z > SEA_LEVEL_M && crate::query::water_surface(Vec3::new(p.x, p.y, p.z + 2.0)).is_none()
}

/// Whether no vehicle stands within [`VEHICLE_CLEAR_M`] of `p` (across the ground), and nothing (a
/// vehicle or an object) over it: a probe from [`COVER_M`] above down to it. In runs tour1c and
/// tour1d a truck's box at Suburbs South held the player while no vehicle was within 40 m (an
/// object the map's ground probe passes through).
fn is_clear(p: Vec3, vehicles: &[Vec3]) -> bool {
    vehicles.iter().all(|v| Vec3::new(v.x - p.x, v.y - p.y, 0.0).length() > VEHICLE_CLEAR_M)
        && crate::query::first_hit(
            Vec3::new(p.x, p.y, p.z + COVER_M),
            Vec3::new(p.x, p.y, p.z + 0.3),
            crate::query::Hits::VEHICLES | crate::query::Hits::OBJECTS,
        )
        .is_none()
}

/// How high over a landing point the probe for something standing on it starts, m.
const COVER_M: f32 = 4.0;

/// Where a teleport lands: `around[d][r]` is the ground in direction `d` (of [`OPEN_DIRECTIONS`])
/// on ring `r` (of [`OPEN_RINGS_M`]), `None` where none was found. Returns the chosen ring point
/// (`None`: the point's own ground) and why.
pub(crate) fn pick_landing(centre: Ground, around: &[[Option<Ground>; 3]; 8]) -> (Option<(usize, usize)>, Landing) {
    let c = centre.at;
    let off = |g: &Ground| Vec3::new(g.at.x - c.x, g.at.y - c.y, 0.0).length();
    // A roof: every direction whose outer rings loaded (at least six) has ground well below there.
    let known: Vec<&[Option<Ground>; 3]> = around.iter().filter(|dir| dir[1..].iter().any(Option::is_some)).collect();
    let roof = known.len() >= 6 && known.iter().all(|dir| dir[1..].iter().flatten().any(|g| g.at.z < c.z - RAISED_M));
    let why = if !centre.dry {
        Landing::OutOfWater
    } else if !centre.clear {
        Landing::AwayFromVehicle
    } else if roof {
        Landing::OffRoof
    } else {
        return (None, Landing::Own);
    };
    let free = around.iter().enumerate().flat_map(|(d, dir)| dir.iter().enumerate().filter_map(move |(r, g)| g.filter(Ground::free).map(|g| ((d, r), g))));
    let best = if why == Landing::OffRoof {
        free.min_by(|a, b| (a.1.at.z + NEAR_WEIGHT * off(&a.1)).total_cmp(&(b.1.at.z + NEAR_WEIGHT * off(&b.1))))
    } else {
        free.min_by(|a, b| (off(&a.1) + a.1.at.z.abs() * 0.01).total_cmp(&(off(&b.1) + b.1.at.z.abs() * 0.01)))
    };
    match best {
        Some((i, _)) => (Some(i), why),
        None => (None, Landing::NothingFree),
    }
}

struct VehicleTeleport {
    ptr: usize,
    slot: u32,
    destination: Vec3,
    probe_z: f32,
    since: u64,
}

#[derive(Debug, PartialEq)]
enum VehicleLanding { Gone, Land(f32), Wait, Timeout }

#[cfg(test)]
mod vehicle_teleport_tests {
    use super::*;
    #[test]
    fn car_waits_for_ground_and_cancels_without_moving_on_timeout() {
        assert_eq!(vehicle_landing(true, None, 0), VehicleLanding::Wait);
        assert_eq!(vehicle_landing(true, None, TELEPORT_WAIT_MS - 1), VehicleLanding::Wait);
        assert_eq!(vehicle_landing(true, None, TELEPORT_WAIT_MS), VehicleLanding::Timeout);
        assert_eq!(vehicle_landing(true, Some(30.0), 100), VehicleLanding::Land(31.0));
    }
    #[test]
    fn vanished_vehicle_never_moves_even_if_ground_is_ready() {
        assert_eq!(vehicle_landing(false, Some(10.0), 10), VehicleLanding::Gone);
        assert_eq!(vehicle_landing(true, Some(f32::NAN), 100), VehicleLanding::Wait);
    }
}

#[cfg(test)]
mod invincible_tests {
    use super::*;
    use zrox_rt::layout::game::death_state as ds;

    #[test]
    fn the_guard_heals_revives_and_reports_what_it_cannot_stop() {
        assert_eq!(guard_for(ds::ALIVE, 200.0, 200.0), Guard::Nothing);
        assert_eq!(guard_for(ds::ALIVE, 199.8, 200.0), Guard::Nothing, "rounding is not damage");
        assert_eq!(guard_for(ds::ALIVE, 150.0, 200.0), Guard::Heal);
        assert_eq!(guard_for(ds::ALIVE, 0.0, 200.0), Guard::Heal);
        assert_eq!(guard_for(ds::ALIVE, f32::NAN, 200.0), Guard::Nothing, "an unreadable health is left alone");
        assert_eq!(guard_for(ds::ALIVE, 10.0, 0.0), Guard::Nothing, "no maximum: nothing to heal to");
        assert_eq!(guard_for(ds::DOWNED, 0.0, 0.0), Guard::Revive);
        assert_eq!(guard_for(ds::DYING, 0.0, 0.0), Guard::TooLate);
        assert_eq!(guard_for(6, 0.0, 0.0), Guard::TooLate, "dead");
        assert_eq!(guard_for(2, 50.0, 200.0), Guard::Nothing, "a state the guard does not know");
    }

    #[test]
    fn all_proofs_are_flags_zero_to_six() {
        assert_eq!(DAMAGE_PROOF_ALL, 0b111_1111);
        assert_ne!(DAMAGE_PROOF_ALL & (1 << zrox_rt::layout::game::DAMAGE_PROOF_EXPLOSION), 0);
    }

    /// Round 8 (F2): the "were" flags Invincible restores are never ones Z-ROX set itself.
    #[test]
    fn the_flags_kept_as_the_peds_own_are_never_ours() {
        // A fresh ped: nothing of its own.
        assert_eq!(own_proofs(0, 0, false), 0);
        // The game's own explosion proof (a mission) is kept.
        assert_eq!(own_proofs(0x40, 0, false), 0x40);
        // All seven set: left by an earlier Invincible (switched on twice, or remembered on across a reload).
        assert_eq!(own_proofs(0x7f, 0, false), 0);
        // The game cleared one of ours (0x7b left): the rest are still ours, not the ped's.
        assert_eq!(own_proofs(0x7b, 0x7f, false), 0);
        // Multipliers already all zero: whatever flags there are came with them.
        assert_eq!(own_proofs(0x3b, 0, true), 0);
        // Bits past 6 are not proof flags.
        assert_eq!(own_proofs(0x180, 0, false), 0);
        // Ours and the ped's mixed: only the ped's stay.
        assert_eq!(own_proofs(0x41, 0x01, false), 0x40);
    }
}

fn vehicle_landing(alive: bool, ground: Option<f32>, elapsed: u64) -> VehicleLanding {
    if !alive { VehicleLanding::Gone }
    else if let Some(z) = ground.filter(|z| z.is_finite()) { VehicleLanding::Land(z + 1.0) }
    else if elapsed >= TELEPORT_WAIT_MS { VehicleLanding::Timeout }
    else { VehicleLanding::Wait }
}

/// Player abilities set by a mod, kept on the player's current ped: the game resets some of them
/// (a new ped after a death, ped events), so they are re-applied.
#[derive(Default)]
struct Abilities {
    infinite_ammo: bool,
    infinite_stamina: bool,
    /// Sprint multiplier, when set.
    run: Option<f32>,
    /// Weapon carry limits lifted ([`Player::set_weapon_slot_limit`]`(false)`).
    carry_lifted: bool,
    /// The ped they were last applied to, and when.
    ped: usize,
    slot: u32,
    checked: u64,
}

impl Abilities {
    fn any(&self) -> bool {
        self.infinite_ammo || self.infinite_stamina || self.run.is_some() || self.carry_lifted
    }

    /// Applies what is on to `ped` (live).
    unsafe fn apply(&self, ped: usize) {
        if self.infinite_ammo {
            engine::set_infinite_ammo(ped, true);
        }
        if self.infinite_stamina && !engine::infinite_stamina(ped) {
            engine::set_infinite_stamina(ped, true);
        }
        if let Some(m) = self.run {
            engine::set_run_multiplier(ped, m);
        }
        if self.carry_lifted && engine::carry_limits_lifted(ped) == Some(false) {
            engine::set_carry_limits_lifted(ped, true);
            crate::log!("weapon slot limit lifted on the player ped");
        }
    }
}

/// Invincibility as set by a mod: kept on the player's current ped.
struct Invincible {
    ped: usize,
    slot: u32,
    /// The ped's multipliers before, restored when it is switched off.
    saved: [f32; damage::TYPES],
    /// The damage-proof flags the ped had before (only the others are cleared again).
    proofs_before: u32,
    checked: u64,
    /// The last time the health guard logged (rate limit), and whether the "dying" line was logged
    /// for this death.
    guard_logged: u64,
    dying_logged: bool,
}

/// What the per-step health guard of invincibility does, from the ped's death state and health.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Guard {
    /// Alive at full health.
    Nothing,
    /// Alive, health below the maximum: back to full.
    Heal,
    /// Downed: got up at once, at full health.
    Revive,
    /// Dying or dead: a path that does not go through the damage the game lets us stop.
    TooLate,
}

pub(crate) fn guard_for(state: u8, health: f32, max: f32) -> Guard {
    use zrox_rt::layout::game::death_state as ds;
    match state {
        ds::ALIVE if health.is_finite() && max.is_finite() && max > 0.0 && health < max - 0.5 => Guard::Heal,
        ds::ALIVE => Guard::Nothing,
        ds::DOWNED => Guard::Revive,
        s if s >= ds::DYING => Guard::TooLate,
        _ => Guard::Nothing,
    }
}

impl Invincible {
    /// Starts it on `ped` (live), saving the ped's own multipliers and damage-proof flags.
    unsafe fn apply(ped: usize, slot: u32, now: u64) -> Self {
        let saved = engine::damage_multipliers(ped).unwrap_or([1.0; damage::TYPES]);
        // Already all zero (e.g. switched on twice, or left by an earlier copy): restoring that would
        // keep it on; the game's default (1.0 for every kind) is restored instead.
        let zero = saved == NO_DAMAGE;
        let saved = if zero { [1.0; damage::TYPES] } else { saved };
        engine::set_damage_multipliers(ped, &NO_DAMAGE);
        let before = engine::damage_proof_flags(ped);
        let ours = PROOFS_OURS.load(core::sync::atomic::Ordering::Relaxed);
        let proofs_before = own_proofs(before, ours, zero);
        engine::set_damage_proof_flags(ped, DAMAGE_PROOF_ALL, true);
        PROOFS_OURS.fetch_or(DAMAGE_PROOF_ALL & !proofs_before, core::sync::atomic::Ordering::Relaxed);
        crate::log!(
            "invincible: damage multipliers 0, damage-proof flags {:#x} (were {before:#x}, the ped's own {proofs_before:#x}, multipliers were all 0: {zero})",
            engine::damage_proof_flags(ped)
        );
        Self {
            ped,
            slot,
            saved,
            proofs_before,
            checked: now,
            guard_logged: 0,
            dying_logged: false,
        }
    }

    /// Switches it off on `ped` (the same live ped): multipliers and the proofs it set put back.
    unsafe fn restore(&self, ped: usize) {
        engine::set_damage_multipliers(ped, &self.saved);
        engine::set_damage_proof_flags(ped, DAMAGE_PROOF_ALL & !self.proofs_before, false);
        PROOFS_OURS.store(0, core::sync::atomic::Ordering::Relaxed);
        crate::log!(
            "invincible off: damage multipliers put back, damage-proof flags {:#x} (the ped's own {:#x})",
            engine::damage_proof_flags(ped),
            self.proofs_before
        );
    }

    /// The health guard, on every service call: a downed player gets up, lost health comes back.
    unsafe fn guard(&mut self, ped: usize, now: u64) {
        let state = engine::death_state(ped);
        let (hp, max) = if state == zrox_rt::layout::game::death_state::ALIVE { engine::health_and_max(ped) } else { (0.0, 0.0) };
        let say = now.saturating_sub(self.guard_logged) >= 2000;
        match guard_for(state, hp, max) {
            Guard::Nothing => self.dying_logged = false,
            Guard::Heal => {
                engine::heal(ped);
                if say {
                    self.guard_logged = now;
                    crate::log!("invincible: health {hp:.0} of {max:.0} put back to full");
                }
            }
            Guard::Revive => {
                engine::heal(ped);
                self.guard_logged = now;
                crate::log!("invincible: the game downed the player, revived");
            }
            Guard::TooLate => {
                if !self.dying_logged {
                    self.dying_logged = true;
                    crate::log!("invincible: killed through a path the game does not let us stop (death state {state})");
                }
            }
        }
    }
}

struct Arming {
    ped: usize,
    slot: u32,
    weapon: Weapon,
    since: u64,
}

/// A spawned vehicle waiting for the world entity manager to attach its physics instance so Z-ROX
/// can insert it into the world scene and wake its physics body.
struct PendingVehiclePhysics {
    veh: usize,
    slot: u32,
    since: u64,
}

impl State {
    pub(crate) fn with_model_wait(ms: u64) -> Self {
        let mut s = Self::default();
        s.scheduler.model_wait_ms = ms;
        s
    }

    /// Advances pending work. Called by the runtime on every hook call.
    pub(crate) fn service(&mut self, now: u64) {
        self.keep_invincible(now);
        self.keep_abilities(now);
        self.keep_world(now);
        self.finish_teleport(now);
        self.finish_vehicle_teleport(now);
        self.models.service(now);
        self.move_following();
        self.releasing.retain_mut(|(r, next)| {
            if now < *next {
                return true;
            }
            *next = now + MOVIE_RELEASE_STEP_MS;
            !r.step()
        });
        self.storage.service(now);
        while let Some(i) = self
            .vehicle_params
            .iter()
            .position(|(_, t)| now.saturating_sub(*t) >= vehicle_params::KEEP_MS)
        {
            let (p, _) = self.vehicle_params.swap_remove(i);
            p.cleanup();
        }
        self.pending_vehicle_physics.retain(|p| {
            if Pool::Vehicles.slot_of(p.veh) != Some(p.slot) {
                return false;
            }
            // SAFETY: the slot check above proves the vehicle is still the same live vehicle.
            unsafe {
                if engine::add_entity_to_world_and_wake(p.veh) {
                    return false;
                }
            }
            now.saturating_sub(p.since) < VEHICLE_PHYSICS_WAIT_MS
        });
        self.arming.retain(|a| {
            if Pool::Peds.slot_of(a.ped) != Some(a.slot) {
                return false;
            }
            // SAFETY: the slot check above proves the ped is still the same live ped.
            unsafe {
                let inv = engine::inventory(a.ped);
                if inv == 0 {
                    return false;
                }
                let item = engine::find_item(inv, a.weapon.hash());
                if item == 0 {
                    if now.saturating_sub(a.since) > ARM_TIMEOUT_MS {
                        crate::log!("{} never appeared in the inventory; not drawing it", a.weapon);
                        return false;
                    }
                    return true;
                }
                if engine::weapons_enabled(a.ped) == Some(false) {
                    engine::enable_weapons(a.ped);
                }
                let direct = engine::draw_item(a.ped, item);
                crate::log!("drawing {} ({} request)", a.weapon, if direct { "equip" } else { "script" });
            }
            false
        });
    }
}

impl State {
    /// Re-applies the held world settings about once a second.
    fn keep_world(&mut self, now: u64) {
        let w = &mut self.world;
        if (!w.clock_frozen && w.weather.is_none() && w.rain.is_none() && w.time_scale.is_none()) || now.saturating_sub(w.checked) < INVINCIBLE_CHECK_MS {
            return;
        }
        w.checked = now;
        if w.clock_frozen && !engine::clock_frozen() {
            engine::set_clock_frozen(true);
        }
        if let Some(h) = w.weather {
            // Compare indexes: the game may hold a type that stands in for the one asked for.
            if engine::weather_index(h).is_some_and(|i| engine::persisting_weather_index() != Some(i)) {
                engine::set_weather(h);
            }
        }
        // A new session puts the game's own back.
        if w.rain.is_some() {
            engine::hold_rain(w.rain);
        }
        if let Some(s) = w.time_scale {
            engine::set_time_scale(s);
        }
    }

    /// Moves the blips kept on entities to them; drops those whose blip or entity is gone (a
    /// gone entity's blip stays where it was last seen).
    fn move_following(&mut self) {
        self.following.retain(|f| {
            if f.pool.slot_of(f.ent) != Some(f.slot) {
                return false;
            }
            // SAFETY: the slot check above proves the entity is still the same live entity.
            let at = unsafe { engine::position(f.ent) };
            engine::gameui::move_point_blip(f.blip, at)
        });
    }

    /// Moves the car only after destination collision is ready.
    fn finish_vehicle_teleport(&mut self, now: u64) {
        let Some(t) = self.vehicle_teleport.take() else { return };
        let alive = Pool::Vehicles.slot_of(t.ptr) == Some(t.slot);
        let ground = if alive {
            engine::request_collision_at(t.destination);
            engine::ground_z(Vec3::new(t.destination.x, t.destination.y, t.probe_z))
        } else { None };
        match vehicle_landing(alive, ground, now.saturating_sub(t.since)) {
            VehicleLanding::Wait => { self.vehicle_teleport = Some(t); return; }
            VehicleLanding::Land(z) => {
                // SAFETY: the exact vehicle pool slot/generation was checked above.
                // The vehicle's own position setter carries its occupants with it.
                let moved = unsafe { engine::set_entity_position(t.ptr, Vec3::new(t.destination.x, t.destination.y, z), true) };
                if moved {
                    let _ = unsafe { engine::set_velocity(t.ptr, Vec3::new(0.0, 0.0, 0.0)) };
                    let _ = engine::show_text("Car teleported to waypoint");
                } else {
                    let _ = engine::show_text("Z-ROX cannot move this vehicle type");
                }
            }
            VehicleLanding::Gone => { let _ = engine::show_text("Car is no longer loaded; teleport cancelled"); }
            VehicleLanding::Timeout => {
                let _ = engine::show_text("Destination ground did not load; car was not moved");
                crate::log!("vehicle teleport timed out without moving the car");
            }
        }
        self.models.clear_focus();
    }

    /// Puts a teleported player on the ground once its collision has loaded.
    fn finish_teleport(&mut self, now: u64) {
        let Some(t) = self.teleport.as_mut() else { return };
        if Pool::Peds.slot_of(t.ped) != Some(t.slot) {
            self.teleport = None;
            self.teleport_missed = true;
            return;
        }
        let probe = Vec3::new(t.x, t.y, t.high + 50.0);
        // Ask for the collision under the destination while waiting for it.
        engine::request_collision_at(Vec3::new(t.x, t.y, t.high));
        if let Some(z) = engine::ground_z(probe) {
            // The first ground from above can be a roof, a sea bed or under a parked vehicle (the
            // probe sees only the map): land on free ground around instead.
            let vehicles: Vec<Vec3> = Pool::Vehicles
                .live()
                .into_iter()
                // SAFETY: `live` lists live vehicles.
                .map(|v| unsafe { engine::position(v) })
                .filter(|v| Vec3::new(v.x - t.x, v.y - t.y, 0.0).length() < 40.0)
                .collect();
            let ground = |p: Vec3| Ground { at: p, dry: is_dry(p), clear: is_clear(p, &vehicles) };
            let centre = ground(Vec3::new(t.x, t.y, z));
            let mut around = [[None; 3]; 8];
            for (d, (dx, dy)) in OPEN_DIRECTIONS.into_iter().enumerate() {
                for (r, dist) in OPEN_RINGS_M.into_iter().enumerate() {
                    let (x, y) = (t.x + dx * dist, t.y + dy * dist);
                    let from = engine::terrain_height(x, y).map_or(t.high, |h| h + 10.0).max(t.high) + 50.0;
                    around[d][r] = engine::ground_z(Vec3::new(x, y, from)).map(|gz| ground(Vec3::new(x, y, gz)));
                }
            }
            let found = around.iter().flatten().flatten().count();
            let first = *t.ground_at.get_or_insert(now);
            if found < AROUND_FOUND && now.saturating_sub(first) < AROUND_WAIT_MS {
                // Held at the waiting height while the ground around loads.
                // SAFETY: the slot check above proved the ped is live.
                unsafe { engine::set_ped_position(t.ped, Vec3::new(t.x, t.y, t.high), true) };
                return;
            }
            let (pick, why) = pick_landing(centre, &around);
            let at = pick.and_then(|(d, r)| around[d][r]).unwrap_or(centre).at;
            let found: Vec<&Ground> = around.iter().flatten().flatten().collect();
            if let Some((z0, heading)) = t.exact {
                // A fixed landing: the same place every time; the rule's word only checks the point.
                // SAFETY: the slot check above proved the ped is live.
                unsafe {
                    engine::set_ped_position(t.ped, Vec3::new(t.x, t.y, z0), true);
                    engine::set_ped_heading(t.ped, math::wrap_angle(heading));
                }
                let verdict = if why == Landing::Own {
                    alloc::string::String::from("open ground, as it should be")
                } else {
                    alloc::format!("CHECK THE POINT: {} at ({:.1}, {:.1}, {:.1})", why.says(), at.x, at.y, at.z + 1.0)
                };
                crate::log!(
                    "teleport: fixed landing at ({:.1}, {:.1}, {:.1}) heading {:.2}; the ground found under it {:.1} ({:+.1} m); the landing rule: {} (around: {} probes, {} dry, {} clear; {} vehicles within 40 m)",
                    t.x,
                    t.y,
                    z0,
                    heading,
                    z,
                    z0 - 1.0 - z,
                    verdict,
                    found.len(),
                    found.iter().filter(|g| g.dry).count(),
                    found.iter().filter(|g| g.clear).count(),
                    vehicles.len()
                );
                self.teleport = None;
                return;
            }
            // SAFETY: the slot check above proved the ped is live.
            unsafe { engine::set_ped_position(t.ped, Vec3::new(at.x, at.y, at.z + 1.0), true) };
            crate::log!(
                "teleport: on the ground at ({:.1}, {:.1}, {:.1}), {:.1} m from the point: {} (the point's ground {:.1}{}{}; around: {} probes, {} dry, {} clear; {} vehicles within 40 m)",
                at.x,
                at.y,
                at.z + 1.0,
                Vec3::new(at.x - t.x, at.y - t.y, 0.0).length(),
                why.says(),
                z,
                if centre.dry { "" } else { ", under water" },
                if centre.clear { "" } else { ", a vehicle near or something over it" },
                found.len(),
                found.iter().filter(|g| g.dry).count(),
                found.iter().filter(|g| g.clear).count(),
                vehicles.len()
            );
            self.teleport = None;
        } else if now.saturating_sub(t.since) > TELEPORT_WAIT_MS {
            crate::log!("teleport: the ground didn't load in time; staying at height {:.1}", t.high);
            self.teleport = None;
            self.teleport_missed = true;
        } else {
            // Held at the waiting height: falling, it would drop through ground not loaded yet.
            // SAFETY: the slot check above proved the ped is live.
            unsafe { engine::set_ped_position(t.ped, Vec3::new(t.x, t.y, t.high), true) };
        }
    }

    /// Re-applies the player abilities about once a second, and at once on a new player ped.
    fn keep_abilities(&mut self, now: u64) {
        let a = &mut self.abilities;
        if !a.any() {
            return;
        }
        let ped = engine::local_ped();
        let Some(slot) = Pool::Peds.slot_of(ped) else { return };
        if (ped, slot) != (a.ped, a.slot) || now.saturating_sub(a.checked) >= INVINCIBLE_CHECK_MS {
            // SAFETY: `slot_of` proved `ped` is a live ped.
            unsafe { a.apply(ped) };
            (a.ped, a.slot, a.checked) = (ped, slot, now);
        }
    }

    /// Keeps invincibility on the player: on a new player ped (after a death or a character change)
    /// at once, and about once a second if something reset the multipliers.
    fn keep_invincible(&mut self, now: u64) {
        let Some(inv) = &mut self.invincible else { return };
        let ped = engine::local_ped();
        let Some(slot) = Pool::Peds.slot_of(ped) else { return };
        // SAFETY: `slot_of` proved `ped` is a live ped.
        unsafe {
            if (ped, slot) != (inv.ped, inv.slot) {
                *inv = Invincible::apply(ped, slot, now);
                crate::log!("invincibility applied to the new player ped");
            } else if now.saturating_sub(inv.checked) >= INVINCIBLE_CHECK_MS {
                inv.checked = now;
                if engine::damage_multipliers(ped) != Some(NO_DAMAGE) {
                    engine::set_damage_multipliers(ped, &NO_DAMAGE);
                    crate::log!("invincibility re-applied (the game had changed it)");
                }
                if engine::damage_proof_flags(ped) & DAMAGE_PROOF_ALL != DAMAGE_PROOF_ALL {
                    engine::set_damage_proof_flags(ped, DAMAGE_PROOF_ALL, true);
                    PROOFS_OURS.fetch_or(DAMAGE_PROOF_ALL & !inv.proofs_before, core::sync::atomic::Ordering::Relaxed);
                    crate::log!("invincible: damage-proof flags set again (the game had changed them)");
                }
            }
            inv.guard(ped, now);
        }
    }
}

/// Proof that code runs inside an action, inside the hook, on Z-ROX's home thread. Not `Send`, not `Sync`, and
/// only the runtime creates one.
pub struct Game<'r> {
    pub(crate) state: &'r RefCell<State>,
    pub(crate) now: u64,
    _main_thread: PhantomData<*const ()>,
}

impl<'r> Game<'r> {
    /// Keeps a point blip on an entity until either is gone.
    pub(crate) fn follow(&self, f: Follow) {
        let mut s = self.state.borrow_mut();
        s.following.retain(|x| x.blip != f.blip);
        s.following.push(f);
    }

    /// The room a replaced label's text had (0 if it wasn't replaced).
    pub(crate) fn text_room(&self, label: u32) -> usize {
        self.state.borrow().text_room.iter().find(|x| x.0 == label).map_or(0, |x| x.1)
    }

    pub(crate) fn set_text_room(&self, label: u32, room: usize) {
        let mut s = self.state.borrow_mut();
        match s.text_room.iter_mut().find(|x| x.0 == label) {
            Some(x) => x.1 = x.1.max(room),
            None => s.text_room.push((label, room)),
        }
    }

    /// Finishes unloading a movie over the next hook calls.
    pub(crate) fn defer_release(&self, r: zrox_rt::ui::Release) {
        self.state.borrow_mut().releasing.push((r, self.now + MOVIE_RELEASE_STEP_MS));
    }

    /// Stops moving a blip.
    pub(crate) fn unfollow(&self, blip: u32) {
        self.state.borrow_mut().following.retain(|x| x.blip != blip);
    }

    pub(crate) fn new(state: &'r RefCell<State>, now: u64) -> Self {
        Self {
            state,
            now,
            _main_thread: PhantomData,
        }
    }

    /// Stops this mod for good once the current hook call is done: its unload hooks run, its menu
    /// closes, its timers stop and the game no longer calls it (a new copy can then be loaded).
    pub fn unload_mod(&self) {
        crate::runtime::request_unload();
    }

    /// The time this call started, in milliseconds (a monotonic clock; the scheduler's clock).
    pub fn now_ms(&self) -> u64 {
        self.now
    }

    /// Asks for steps as often as the game calls the hook, for the next `ms` (at most 10 s; ask
    /// again to keep it): the mod's timers then also run on whichever game thread calls when the
    /// home thread has been quiet for one 30 Hz interval, as they do while the menu is open. For
    /// things that move every frame (flying); without it the timers may run only about once a
    /// second when the game spreads the hook's job over many threads.
    pub fn want_frequent_steps(&self, ms: u64) {
        crate::runtime::want_frequent_steps(self.now, ms);
    }

    /// `(hook calls that reached the mod, of them the steps that ran its timers)` since it started:
    /// two looks a second apart give the rates.
    pub fn step_counts(&self) -> (u64, u64) {
        crate::runtime::step_counts()
    }

    /// This mod's metadata ([`Mod::author`](crate::Mod::author) and the rest).
    pub fn mod_info(&self) -> crate::ModInfo {
        self.state.borrow().info.clone()
    }

    pub(crate) fn state(&self) -> &'r RefCell<State> {
        self.state
    }

    /// Shows a short message on screen for a time that follows its length: under the mod's menu
    /// while that is open (the game's hint box would lie across its rows), otherwise the way the
    /// game shows its own hints.
    pub fn notify(&self, text: &str) -> Result<()> {
        if crate::runtime::toast(text) || engine::show_text(text) {
            Ok(())
        } else {
            Err(Error::NotInGame)
        }
    }

    /// The game clock: (hour, minute).
    pub fn clock(&self) -> (u32, u32) {
        engine::clock()
    }

    /// Sets the time of day.
    pub fn set_clock(&self, hour: u32, minute: u32) -> Result<()> {
        if hour >= 24 || minute >= 60 {
            return Err(Error::InvalidArgument("the time is 0:00 to 23:59"));
        }
        engine::set_clock(hour, minute);
        Ok(())
    }

    /// Stops the clock (`true`) or lets it run again. Held until switched off.
    pub fn freeze_clock(&self, frozen: bool) {
        engine::set_clock_frozen(frozen);
        let mut s = self.state.borrow_mut();
        s.world.clock_frozen = frozen;
        s.world.checked = self.now;
    }

    /// C3OPEN: gives the clock back to the game: our stop is taken off and no longer held. A stop the
    /// game set itself stays ([`Game::freeze_clock`]`(false)` takes any off).
    pub fn let_go_of_clock(&self) {
        engine::clear_our_clock_stop();
        self.state.borrow_mut().world.clock_frozen = false;
    }

    /// Whether the clock is stopped.
    pub fn is_clock_frozen(&self) -> bool {
        engine::clock_frozen()
    }

    /// The weather types the game has: (name hash, name). The name is empty for types Z-ROX doesn't
    /// know a name for.
    pub fn weather_types(&self) -> Vec<(u32, &'static str)> {
        use zrox_rt::layout::game::WEATHER_NAMES;
        engine::weather_types()
            .into_iter()
            .map(|h| (h, WEATHER_NAMES.iter().find(|&&(n, _)| n == h).map_or("", |&(_, name)| name)))
            .collect()
    }

    /// Changes the weather now (`hash` from [`Game::weather_types`]) and holds it until
    /// [`Game::clear_weather`].
    pub fn set_weather(&self, hash: u32) -> Result<()> {
        if !engine::set_weather(hash) {
            return Err(Error::InvalidArgument("the game has no such weather"));
        }
        let mut s = self.state.borrow_mut();
        s.world.weather = Some(hash);
        s.world.checked = self.now;
        Ok(())
    }

    /// The weather held with [`Game::set_weather`], if any.
    pub fn held_weather(&self) -> Option<u32> {
        self.state.borrow().world.weather
    }

    /// Lets the weather change by itself again.
    pub fn clear_weather(&self) {
        engine::clear_weather();
        self.state.borrow_mut().world.weather = None;
    }

    /// C3HUNT: holds the rain that falls, whatever the weather and the clouds above: how many drops and how heavy, 0 to 1
    /// each (0 drops: none falls). `None`: the weather's own again, which falls only under its rain clouds. The ground gets
    /// wet and dries by it as by the game's own rain; under a roof it stays dry.
    pub fn hold_rain(&self, rain: Option<(f32, f32)>) -> Result<()> {
        let rain = rain.map(|(drops, heavy)| [drops, heavy]);
        if rain.is_some_and(|r| r.iter().any(|v| !(0.0..=1.0).contains(v))) {
            return Err(Error::InvalidArgument("the rain is 0 to 1"));
        }
        let mut s = self.state.borrow_mut();
        // Let go only of what we hold: the game may hold rain of its own.
        if rain.is_some() || s.world.rain.is_some() {
            engine::hold_rain(rain);
        }
        s.world.rain = rain;
        Ok(())
    }

    /// The rain held with [`Game::hold_rain`], if any.
    pub fn held_rain(&self) -> Option<(f32, f32)> {
        self.state.borrow().world.rain.map(|[drops, heavy]| (drops, heavy))
    }

    /// Slow motion: `Some(scale)` sets the game's speed (1.0 normal, 0.3 a common slow motion; any
    /// value above 0, above 1 is faster than normal: untested), `None` restores normal speed. Held
    /// until switched off.
    pub fn set_slow_motion(&self, scale: Option<f32>) -> Result<()> {
        if let Some(s) = scale {
            if !(s.is_finite() && s > 0.0) {
                return Err(Error::InvalidArgument("the game's speed must be a number above 0"));
            }
        }
        if !engine::set_time_scale(scale.unwrap_or(1.0)) {
            return Err(Error::Refused("the game is controlling time right now"));
        }
        self.state.borrow_mut().world.time_scale = scale;
        Ok(())
    }

    /// The slow-motion scale set with [`Game::set_slow_motion`], if any.
    pub fn slow_motion(&self) -> Option<f32> {
        self.state.borrow().world.time_scale
    }

    /// The ground height under `at` (searching down from it): the collision if it is loaded there,
    /// else the game's height map. `None` when neither knows the place.
    pub fn ground_height(&self, at: Vec3) -> Option<f32> {
        if !at.is_finite() {
            return None;
        }
        engine::ground_z(at).or_else(|| engine::terrain_height(at.x, at.y))
    }

    /// For a mod's test hook only: opens or closes the mod's real (drawn) menu at the next step
    /// (`toggle`), then feeds it `inputs` as if they were keys. Nothing reads real input for these.
    pub fn test_menu(&self, toggle: bool, inputs: &[crate::menu::Input]) {
        let mut s = self.state.borrow_mut();
        s.test_toggle |= toggle;
        s.test_inputs.extend_from_slice(inputs);
    }

    /// Whether the mod's drawn menu is open now.
    pub fn menu_is_open(&self) -> bool {
        crate::runtime::menu_open_now()
    }

    /// The player's map waypoint (x, y), if one is set.
    pub fn waypoint(&self) -> Option<(f32, f32)> {
        engine::waypoint()
    }

    /// Removes the ambient vehicles and people within `radius` metres of the player (not the
    /// player's vehicle, nothing a mission owns). Returns how many (vehicles, people) were removed;
    /// people are removed a few at a time, so repeat for a crowded area.
    pub fn clear_area(&self, radius: f32) -> Result<(u32, u32)> {
        // Any size: the work is a walk of the pools with a few deletions per call, whatever the radius.
        if !radius.is_finite() {
            return Err(Error::InvalidArgument("the radius must be a number"));
        }
        let me = self.player()?;
        let ped = me.live()?;
        let keep = me.vehicle()?.map_or(0, |v| v.ptr);
        // SAFETY: `live` checked the ped; `keep` is the player's live vehicle or 0.
        Ok(unsafe { engine::clear_area(engine::position(ped), radius, ped, keep) })
    }

    /// The local player. [`Error::NotInGame`] while there is none.
    pub fn player(&self) -> Result<Player<'_>> {
        let ped = Ped::from_ptr(engine::local_ped()).ok_or(Error::NotInGame)?;
        Ok(Player {
            ped,
            state: self.state,
            now: self.now,
        })
    }

    /// Spawns a vehicle of a loaded vehicle model at `at`, facing `heading` (radians), and returns it.
    ///
    /// If the model isn't in memory Z-ROX requests it and returns [`Error::ModelStreaming`];
    /// returned from an action, that makes Z-ROX retry the action until the model is in or
    /// `zrox.model_wait_ms` has passed.
    pub fn spawn_vehicle(&self, model: Model, at: Vec3, heading: f32) -> Result<Vehicle<'_>> {
        if !at.is_finite() || !heading.is_finite() {
            return Err(Error::InvalidArgument("position and heading must be finite"));
        }
        let info = engine::lookup_model(model.hash()).ok_or(Error::UnknownModel)?;
        if info.kind != archetype::TYPE_VEHICLE {
            return Err(Error::WrongModelKind);
        }
        self.ensure_loaded(model, info)?;
        let created = engine::create_vehicle(info.id, at, heading);
        self.spawned(model);
        let (ptr, params) = created.ok_or(Error::Refused("vehicle creation"))?;
        if let Some(p) = params {
            self.state.borrow_mut().vehicle_params.push((p, self.now));
        }
        let v = Vehicle::from_ptr(ptr).ok_or(Error::Refused("vehicle creation"))?;
        self.state.borrow_mut().pending_vehicle_physics.push(PendingVehiclePhysics {
            veh: ptr,
            slot: v.slot(),
            since: self.now,
        });
        crate::log!("spawned {model} at ({:.1}, {:.1}, {:.1})", at.x, at.y, at.z);
        Ok(v)
    }

    /// The closest vehicle to the player within `max_distance` metres, other than the one the player
    /// is in.
    pub fn nearest_vehicle(&self, max_distance: f32) -> Result<Vehicle<'_>> {
        if max_distance.is_nan() || max_distance < 0.0 {
            return Err(Error::InvalidArgument("max_distance must be >= 0"));
        }
        let me = self.player()?;
        let here = me.position()?;
        let mine = me.vehicle()?.map(|v| v.ptr);
        let mut best: Option<(f32, usize)> = None;
        for v in Pool::Vehicles.live() {
            if Some(v) == mine {
                continue;
            }
            // SAFETY: `live` only lists live pool slots.
            let d = unsafe { engine::position(v) }.distance(here);
            if d <= max_distance && best.is_none_or(|(b, _)| d < b) {
                best = Some((d, v));
            }
        }
        best.and_then(|(_, v)| Vehicle::from_ptr(v)).ok_or(Error::NotFound)
    }

    /// Spawns a vehicle through the game's own vehicle cheat: the game loads the model (even one
    /// that isn't streamed in) and places the vehicle next to the player shortly after this returns.
    ///
    /// Differences from [`Game::spawn_vehicle`]: no handle is returned (the vehicle appears a moment
    /// later), the player is not seated, the previous cheat vehicle is removed, and, like the game's
    /// built-in cheats, it **increments the game's "cheats used" stat**, which may affect
    /// achievements.
    pub fn spawn_vehicle_cheat(&self, model: Model) -> Result<()> {
        let info = engine::lookup_model(model.hash()).ok_or(Error::UnknownModel)?;
        if info.kind != archetype::TYPE_VEHICLE {
            return Err(Error::WrongModelKind);
        }
        self.player()?;
        engine::cheat_spawn_vehicle(model.hash());
        crate::log!("asked the game's vehicle cheat for {model}");
        Ok(())
    }

    /// The highest wanted level the game currently allows (6 by default).
    pub fn max_wanted_level(&self) -> u32 {
        engine::max_wanted_level()
    }

    /// Sets the highest wanted level (0..=6). 0 means nobody can become wanted. Missions may set
    /// their own maximum, which replaces this.
    pub fn set_max_wanted_level(&self, max: u32) -> Result<()> {
        if max > MAX_WANTED_LEVEL {
            return Err(Error::InvalidArgument("the highest wanted level is 6"));
        }
        engine::set_max_wanted_level(max);
        Ok(())
    }
}

/// A ped (person) in the world. Derefs to [`Entity`] for what every entity has.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Ped<'g> {
    pub(crate) ptr: usize,
    pub(crate) slot: u32,
    ent: Entity<'g>,
}

impl<'g> Deref for Ped<'g> {
    type Target = Entity<'g>;
    fn deref(&self) -> &Entity<'g> {
        &self.ent
    }
}

impl<'g> Ped<'g> {
    pub(crate) fn from_ptr(ptr: usize) -> Option<Self> {
        if ptr == 0 {
            return None;
        }
        Pool::Peds
            .slot_of(ptr)
            .map(|slot| Self::from_entity(Entity::known(ptr, slot, EntityKind::Ped)))
    }

    /// A ped from an entity known to be one.
    pub(crate) fn from_entity(ent: Entity<'g>) -> Self {
        Self {
            ptr: ent.address(),
            slot: ent.slot(),
            ent,
        }
    }

    /// The ped as a plain entity.
    pub fn entity(&self) -> Entity<'g> {
        self.ent
    }

    /// Whether the ped still exists.
    pub fn is_alive(&self) -> bool {
        Pool::Peds.slot_of(self.ptr) == Some(self.slot)
    }

    pub(crate) fn live(&self) -> Result<usize> {
        if self.is_alive() {
            Ok(self.ptr)
        } else {
            Err(Error::EntityGone)
        }
    }

    pub fn position(&self) -> Result<Vec3> {
        // SAFETY: `live` checked the ped.
        Ok(unsafe { engine::position(self.live()?) })
    }

    /// Heading in radians (0 = north, counter-clockwise).
    pub fn heading(&self) -> Result<f32> {
        Ok(unsafe { engine::heading(self.live()?) })
    }

    /// The point `distance` metres in front of the ped, at its height.
    pub fn ahead(&self, distance: f32) -> Result<Vec3> {
        Ok(self.position()? + math::forward(self.heading()?) * distance)
    }

    /// Moves the ped (instantly).
    pub fn teleport(&self, to: Vec3) -> Result<()> {
        if !to.is_finite() {
            return Err(Error::InvalidArgument("position must be finite"));
        }
        unsafe { engine::set_ped_position(self.live()?, to, true) };
        Ok(())
    }

    /// Turns the ped to face `heading` (radians).
    pub fn set_heading(&self, heading: f32) -> Result<()> {
        if !heading.is_finite() {
            return Err(Error::InvalidArgument("heading must be finite"));
        }
        unsafe { engine::set_ped_heading(self.live()?, math::wrap_angle(heading)) };
        Ok(())
    }

    pub fn model(&self) -> Result<Model> {
        Ok(Model::from_hash(unsafe { engine::model_of(self.live()?) }))
    }

    /// The vehicle the ped is in, if any.
    pub fn vehicle(&self) -> Result<Option<Vehicle<'_>>> {
        Ok(unsafe { engine::ped_vehicle(self.live()?) }.and_then(Vehicle::from_ptr))
    }

    /// Washes blood, mud and wound marks off the ped at once (the last step of the game's own
    /// replenish cheat). Nothing else about the ped changes.
    pub fn clean_blood(&self) -> Result<()> {
        // SAFETY: `live` checked the ped.
        unsafe { engine::clean_damage(self.live()?) };
        Ok(())
    }
}

/// The player's money ([`Player::money`]): the title's currency item, `CURRENCY_CASH`, in the
/// accounts its own balance reads use.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Money {
    /// The cash the player carries.
    pub cash: i64,
    /// The bank (the two accounts the title's telemetry adds up as the account balance).
    pub bank: i64,
    /// The stash.
    pub stash: i64,
    /// Whether the player has a bank account: their inventory holds a container of the bank
    /// account ([`Player::has_bank_account`]).
    pub bank_account: bool,
}

/// Where [`Player::give_money`] puts money.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MoneyTarget {
    /// The cash the player carries.
    Cash,
    /// The player's bank account (refused while they have none).
    Bank,
}

/// The refusal for money to the bank while the player has no bank account.
pub const NO_BANK_ACCOUNT: &str = "you don't have a bank account yet";

/// Whether money may go to `to`: the bank only once the player has a bank account.
pub fn check_money_target(to: MoneyTarget, bank_account: bool) -> Result<()> {
    match to {
        MoneyTarget::Bank if !bank_account => Err(Error::Refused(NO_BANK_ACCOUNT)),
        _ => Ok(()),
    }
}

/// The local player: a [`Ped`] plus what only the player has.
#[derive(Clone, Copy)]
pub struct Player<'g> {
    ped: Ped<'g>,
    state: &'g RefCell<State>,
    now: u64,
}

impl<'g> Deref for Player<'g> {
    type Target = Ped<'g>;
    fn deref(&self) -> &Ped<'g> {
        &self.ped
    }
}

impl core::fmt::Debug for Player<'_> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_tuple("Player").field(&self.ped).finish()
    }
}

impl Game<'_> {
    /// Cancels a queued car teleport before it moves the car.
    pub fn cancel_vehicle_teleport(&self) {
        let mut state = self.state.borrow_mut();
        if state.vehicle_teleport.take().is_some() { state.models.clear_focus(); }
    }
    /// Queues a vehicle teleport without moving the car until destination collision
    /// is ready. Occupants stay in their seats. Times out after five seconds.
    pub fn teleport_vehicle_to_waypoint(&self, vehicle: &Vehicle<'_>) -> Result<()> {
        let ptr = vehicle.live()?;
        let (x, y) = self.waypoint().ok_or(Error::Refused("mark a waypoint on the map first"))?;
        if self.state.borrow().vehicle_teleport.is_some() {
            return Err(Error::Refused("a car teleport is already waiting for the ground"));
        }
        let terrain = engine::terrain_height(x, y);
        let destination = Vec3::new(x, y, terrain.unwrap_or(vehicle.position()?.z));
        self.set_streaming_focus(Some(destination), TELEPORT_WAIT_MS)?;
        engine::request_collision_at(destination);
        self.state.borrow_mut().vehicle_teleport = Some(VehicleTeleport {
            ptr, slot: vehicle.slot, destination,
            probe_z: terrain.map_or(1000.0, |z| z + 100.0), since: self.now,
        });
        self.state.borrow_mut().teleport = None;
        Ok(())
    }

    /// Gives any ped (a companion, a spawned guard) a weapon with `ammo` rounds and has it draw
    /// it, as [`Player::give_weapon`] does for the player.
    pub fn give_weapon(&self, ped: &Ped<'_>, weapon: Weapon, ammo: u32) -> Result<()> {
        if !engine::weapon_exists(weapon.hash()) {
            return Err(Error::UnknownWeapon);
        }
        let p = ped.live()?;
        // SAFETY: `live` checked the ped.
        unsafe {
            let inv = engine::inventory(p);
            if inv == 0 {
                return Err(Error::NoInventory);
            }
            let had = engine::find_item(inv, weapon.hash()) != 0;
            if !engine::add_weapon_item(inv, weapon.hash(), ammo) && !had {
                return Err(Error::Refused("the inventory did not take the weapon"));
            }
        }
        self.state.borrow_mut().arming.push(Arming { ped: p, slot: ped.slot, weapon, since: self.now });
        Ok(())
    }
}

impl Player<'_> {
    /// Gives the player a weapon with `ammo` rounds and draws it.
    ///
    /// The weapon goes into the inventory the way a pickup does; the draw follows once the item
    /// appears (usually within a moment). Giving a weapon the player has adds the ammo.
    pub fn give_weapon(&self, weapon: Weapon, ammo: u32) -> Result<()> {
        if !engine::weapon_exists(weapon.hash()) {
            return Err(Error::UnknownWeapon);
        }
        let ped = self.live()?;
        // SAFETY: `live` checked the ped.
        unsafe {
            let inv = engine::inventory(ped);
            if inv == 0 {
                return Err(Error::NoInventory);
            }
            let had = engine::find_item(inv, weapon.hash()) != 0;
            if !engine::add_weapon_item(inv, weapon.hash(), ammo) && !had {
                return Err(Error::Refused("the inventory did not take the weapon"));
            }
        }
        self.state.borrow_mut().arming.push(Arming {
            ped,
            slot: self.slot,
            weapon,
            since: self.now,
        });
        crate::log!("gave {weapon} with {ammo} rounds");
        Ok(())
    }

    /// Puts the player in the driver's seat of `vehicle`, at once.
    pub fn enter(&self, vehicle: &Vehicle<'_>) -> Result<()> {
        let (ped, veh) = (self.live()?, vehicle.live()?);
        if unsafe { engine::seat_ped(ped, veh, SEAT_DRIVER) } {
            Ok(())
        } else {
            Err(Error::Refused("the player can't be seated"))
        }
    }

    /// Makes the player take no damage at all (`true`) or normal damage again (`false`).
    ///
    /// Every hit the game routes through its damage events (gunfire, melee, explosions, fire,
    /// impacts, falls) is dropped: no health lost, no hit reaction, no death. It stays on across
    /// deaths, character changes and missions that reset it (Z-ROX re-applies it within a second)
    /// until switched off, which restores the player's own damage settings. Besides the damage
    /// multipliers it sets the game's damage-proof flags 0 to 6 (paths outside the damage events,
    /// such as a blast at the player's feet, test those), and on every step a health guard gets a
    /// downed player up and puts lost health back. A few scripted kills set the player dead
    /// directly and still work.
    pub fn set_invincible(&self, on: bool) -> Result<()> {
        let ped = self.live()?;
        let mut state = self.state.borrow_mut();
        // SAFETY: `live` checked the ped.
        unsafe {
            match (on, state.invincible.take()) {
                (true, Some(inv)) if (inv.ped, inv.slot) == (ped, self.slot) => state.invincible = Some(inv),
                (true, _) => state.invincible = Some(Invincible::apply(ped, self.slot, self.now)),
                (false, Some(inv)) if (inv.ped, inv.slot) == (ped, self.slot) => inv.restore(ped),
                (false, _) => {
                    let flags = engine::damage_proof_flags(ped) & DAMAGE_PROOF_ALL;
                    let ours = PROOFS_OURS.swap(0, core::sync::atomic::Ordering::Relaxed) & flags;
                    if engine::damage_multipliers(ped) == Some(NO_DAMAGE) {
                        engine::set_damage_multipliers(ped, &[1.0; damage::TYPES]);
                        // Left by an earlier copy or a lost state: every proof flag was Invincible's.
                        engine::set_damage_proof_flags(ped, flags, false);
                        crate::log!("invincible off: left-over all-zero multipliers set to 1, damage-proof flags {flags:#x} cleared");
                    } else if ours != 0 {
                        // The flags this copy's Invincible set (its state lost, e.g. on another ped).
                        engine::set_damage_proof_flags(ped, ours, false);
                        crate::log!("invincible off: damage-proof flags {ours:#x} set by Invincible cleared");
                    }
                }
            }
        }
        Ok(())
    }

    /// Whether the player can take `weapon` now: it can be carried, fits the player's slots, and
    /// the player doesn't have it already.
    pub fn can_take_weapon(&self, weapon: Weapon) -> Result<bool> {
        let ped = self.live()?;
        // SAFETY: `live` checked the ped.
        Ok(unsafe { engine::can_take_weapon(ped, weapon.hash()) })
    }

    /// Teleports the player to the map waypoint. In a vehicle, moves the vehicle with its occupants.
    /// On foot: high above it at once, then onto the
    /// ground as soon as the game has loaded it (within a few seconds). [`Error::NotFound`] without a
    /// waypoint.
    pub fn teleport_to_waypoint(&self) -> Result<()> {
        let (x, y) = engine::waypoint().ok_or(Error::NotFound)?;
        if let Some(vehicle) = self.vehicle()? {
            return Game::new(self.state, self.now).teleport_vehicle_to_waypoint(&vehicle);
        }
        self.drop_onto(x, y, "the waypoint", None)
    }

    /// Teleports the player (on foot) to a point of the map (`x` east, `y` north, metres): high
    /// above it at once, held there while the game loads the ground, then onto it (the waypoint
    /// teleport's way). The player stays at that height if the ground has not loaded within
    /// [`TELEPORT_WAIT_MS`](crate::TELEPORT_WAIT_MS).
    ///
    /// The first ground from above may be a roof, the bed of the sea, or under a parked vehicle
    /// (the probe sees only the map). Both teleports then land within 30 m instead: off a roof (the
    /// ground 16-30 m off over 1.5 m lower in every direction; a raised road is level along itself)
    /// on the lowest free ground, out of water or away from a vehicle on the nearest. The log says
    /// where, how far from the point, and why.
    pub fn teleport_to_ground(&self, x: f32, y: f32) -> Result<()> {
        if !(x.is_finite() && y.is_finite()) {
            return Err(Error::InvalidArgument("position must be finite"));
        }
        self.drop_onto(x, y, "a point", None)
    }

    /// Teleports the player (on foot) to exactly `at` (the ped's root: about 1 m over the ground),
    /// facing `heading`, the same place every time: for benchmarks and tests that must be
    /// repeatable. Like [`Player::teleport_to_ground`] the player is held high above the point
    /// until its ground has loaded (so they never fall through); the landing rule is then worked
    /// out only as a check, and the log says whether the point is open ground.
    pub fn teleport_exact(&self, at: Vec3, heading: f32) -> Result<()> {
        if !at.is_finite() || !heading.is_finite() {
            return Err(Error::InvalidArgument("position and heading must be finite"));
        }
        self.drop_onto(at.x, at.y, "a fixed point", Some((at.z, heading)))
    }

    /// Whether a teleport ([`Player::teleport_to_ground`], the waypoint's) is still waiting for the
    /// ground to load (the player held high above the point).
    pub fn teleport_pending(&self) -> bool {
        self.state.borrow().teleport.is_some()
    }

    /// Whether the last such teleport was given up: its ground had not loaded within
    /// [`TELEPORT_WAIT_MS`](crate::TELEPORT_WAIT_MS) and the player was left at the waiting height, or the
    /// ped was gone. `false` again from the next one on.
    pub fn teleport_missed(&self) -> bool {
        self.state.borrow().teleport_missed
    }

    fn drop_onto(&self, x: f32, y: f32, what: &str, exact: Option<(f32, f32)>) -> Result<()> {
        let ped = self.live()?;
        if self.vehicle()?.is_some() {
            return Err(Error::Refused("get out of the vehicle first"));
        }
        let high = engine::terrain_height(x, y).map_or(1000.0, |h| h + 10.0);
        // SAFETY: `live` checked the ped.
        unsafe { engine::set_ped_position(ped, Vec3::new(x, y, high), true) };
        self.state.borrow_mut().teleport_missed = false;
        self.state.borrow_mut().teleport = Some(Teleport {
            ped,
            slot: self.slot,
            x,
            y,
            high,
            since: self.now,
            ground_at: None,
            exact,
        });
        crate::log!("teleport: to {what} at ({x:.1}, {y:.1}), waiting at height {high:.1}");
        Ok(())
    }

    /// Heals the player to full health, getting them up first if they are down.
    /// [`Error::Refused`] if they are already dying.
    pub fn heal(&self) -> Result<()> {
        let ped = self.live()?;
        // SAFETY: `live` checked the ped.
        if unsafe { engine::heal(ped) } {
            Ok(())
        } else {
            Err(Error::Refused("the player is dying"))
        }
    }

    /// [`Player::heal`], then everything else back to full the way the game's own replenish cheat
    /// does it (without its "cheat used" mark, its vehicle repair and its feed message): armour, the
    /// metabolism values the cheat resets, stamina, the cores, the focus bar; blood and dirt washed
    /// off. [`Error::Refused`] while the player is dying.
    pub fn refill(&self) -> Result<()> {
        self.heal()?;
        // SAFETY: `live` checked the ped.
        unsafe { engine::replenish_all(self.live()?) };
        Ok(())
    }

    /// The rest part of [`Player::refill`] only: the metabolism timers (named the fatigue reset by
    /// another trainer) and the cores. `false` when the player has neither component now.
    pub fn rest_up(&self) -> Result<bool> {
        // SAFETY: `live` checked the ped.
        Ok(unsafe { engine::rest_up(self.live()?) })
    }

    /// Infinite ammo (`true`): shots use no ammo, so weapons never need reloading, and reserve
    /// ammo never runs out. Kept on across deaths and character changes until switched off.
    pub fn set_infinite_ammo(&self, on: bool) -> Result<()> {
        let ped = self.live()?;
        // SAFETY: `live` checked the ped.
        if !unsafe { engine::set_infinite_ammo(ped, on) } {
            return Err(Error::NoInventory);
        }
        self.keep(|a| a.infinite_ammo = on);
        Ok(())
    }

    /// Turns the weapon slot limit on (`true`, the game's rule) or off (`false`).
    ///
    /// The game lets the player carry only so many weapons of each carry kind (in the supported
    /// build: one of the first kind and two each of the second and third; pistols are the second
    /// kind); a weapon of a full kind is refused ([`Player::give_weapon`] returns
    /// [`Error::Refused`]). With the limit off the inventory takes every weapon, and any of them
    /// can be drawn with [`Ped::select_weapon`]. Kept on the player's ped across deaths and character changes
    /// until turned back on.
    ///
    /// Turning the limit back on puts the game's limits back but takes no weapon away at once: the
    /// player keeps what they carry and new weapons of a full kind are refused again. The game's
    /// own limit setter (used by scripts and by an inventory reset) drops the weapons beyond the
    /// limit, so the extras can go the next time the game applies a limit itself. While the limit
    /// is off Z-ROX also raises the defaults and maxima that setter uses, so such a reset keeps
    /// every weapon.
    ///
    /// The setting lives in the ped's inventory, not in the mod: a mod that is unloaded or reloaded
    /// leaves the limit off until something turns it back on, and any mod (or a new copy of this
    /// one) can do that. Mods that disagree undo each other.
    ///
    /// ```ignore
    /// g.player()?.set_weapon_slot_limit(false)?; // carry everything
    /// ```
    pub fn set_weapon_slot_limit(&self, enabled: bool) -> Result<()> {
        let ped = self.live()?;
        // SAFETY: `live` checked the ped.
        if !unsafe { engine::set_carry_limits_lifted(ped, !enabled) } {
            return Err(Error::NoInventory);
        }
        if enabled {
            // The ped the limit was kept on before, if it isn't this one (a ped set aside by a
            // character change) and still lives.
            let (old, old_slot) = {
                let s = self.state.borrow();
                (s.abilities.ped, s.abilities.slot)
            };
            if old != ped && old != 0 && Pool::Peds.slot_of(old) == Some(old_slot) {
                // SAFETY: the slot check proved `old` is still the same live ped.
                unsafe { engine::set_carry_limits_lifted(old, false) };
            }
        }
        self.keep(|a| a.carry_lifted = !enabled);
        crate::log!("weapon slot limit {}", if enabled { "on" } else { "off" });
        Ok(())
    }

    /// Whether the weapon slot limit applies to the player (`false` when it was turned off with
    /// [`Player::set_weapon_slot_limit`], by this mod or another).
    pub fn weapon_slot_limit(&self) -> Result<bool> {
        let ped = self.live()?;
        // SAFETY: `live` checked the ped.
        unsafe { engine::carry_limits_lifted(ped) }.map(|lifted| !lifted).ok_or(Error::NoInventory)
    }

    /// Whether infinite ammo is on (as set with [`Player::set_infinite_ammo`]).
    pub fn has_infinite_ammo(&self) -> bool {
        self.state.borrow().abilities.infinite_ammo
    }

    /// Infinite stamina (`true`): sprinting, swimming and climbing never tire the player. Kept on
    /// until switched off.
    pub fn set_infinite_stamina(&self, on: bool) -> Result<()> {
        let ped = self.live()?;
        // SAFETY: `live` checked the ped.
        unsafe { engine::set_infinite_stamina(ped, on) };
        self.keep(|a| a.infinite_stamina = on);
        Ok(())
    }

    /// Whether the player's stamina never drains.
    pub fn has_infinite_stamina(&self) -> Result<bool> {
        let ped = self.live()?;
        // SAFETY: `live` checked the ped.
        Ok(unsafe { engine::infinite_stamina(ped) })
    }

    /// Sets how fast the player sprints: 1.0 is normal (2.0 tested; more is allowed, below 0 is
    /// written as 0). Kept until set back to 1.0.
    pub fn set_run_speed(&self, multiplier: f32) -> Result<()> {
        if !multiplier.is_finite() {
            return Err(Error::InvalidArgument("the run speed must be a number"));
        }
        let ped = self.live()?;
        // SAFETY: `live` checked the ped.
        if !unsafe { engine::set_run_multiplier(ped, multiplier) } {
            return Err(Error::Refused("the player has no player state"));
        }
        self.keep(|a| a.run = (multiplier != 1.0).then_some(multiplier));
        Ok(())
    }

    /// The run speed set with [`Player::set_run_speed`] (1.0 when not set).
    pub fn run_speed(&self) -> f32 {
        self.state.borrow().abilities.run.unwrap_or(1.0)
    }

    fn keep(&self, f: impl FnOnce(&mut Abilities)) {
        let mut state = self.state.borrow_mut();
        let a = &mut state.abilities;
        f(a);
        (a.ped, a.slot, a.checked) = (self.ptr, self.slot, self.now);
    }

    /// Whether the player takes no damage (set with [`Player::set_invincible`], or by the game).
    pub fn is_invincible(&self) -> Result<bool> {
        let ped = self.live()?;
        // SAFETY: `live` checked the ped.
        Ok(unsafe { engine::damage_multipliers(ped) } == Some(NO_DAMAGE))
    }

    /// The player's damage-proof flags (bit n = flag n: 0 bullets, 1 fire, 2 collisions, 3 melee,
    /// 4 nothing, 6 explosions). These are separate from [`Player::set_proof`] (the multipliers).
    pub fn damage_proof_flags(&self) -> Result<u32> {
        let ped = self.live()?;
        // SAFETY: `live` checked the ped.
        Ok(unsafe { engine::damage_proof_flags(ped) })
    }

    /// Sets (`on`) or clears the damage-proof flags in `flags` (bits 0..=6).
    pub fn set_damage_proof_flags(&self, flags: u32, on: bool) -> Result<()> {
        let ped = self.live()?;
        // SAFETY: `live` checked the ped.
        unsafe { engine::set_damage_proof_flags(ped, flags, on) };
        if !on {
            // Cleared on purpose while Invincible runs: no longer "the ped's own" for its switch off.
            if let Some(inv) = self.state.borrow_mut().invincible.as_mut() {
                inv.proofs_before &= !flags;
            }
        }
        Ok(())
    }

    /// "The player can be hurt again" (Reset everything, round 8 F2): Invincible's state dropped,
    /// every damage multiplier 1.0 and every damage-proof flag 0 (the values a new player ped has),
    /// whatever set them (this copy, an older one, or a switch whose state was lost). Returns the
    /// (multipliers, flags) before and after, for the log.
    #[allow(clippy::type_complexity)]
    pub fn make_hurtable(&self) -> Result<((Option<[f32; damage::TYPES]>, u32), (Option<[f32; damage::TYPES]>, u32))> {
        let ped = self.live()?;
        self.state.borrow_mut().invincible = None;
        PROOFS_OURS.store(0, core::sync::atomic::Ordering::Relaxed);
        // SAFETY: `live` checked the ped.
        unsafe {
            let before = (engine::damage_multipliers(ped), engine::damage_proof_flags(ped));
            if before.0.is_some_and(|m| m != [1.0; damage::TYPES]) {
                engine::set_damage_multipliers(ped, &[1.0; damage::TYPES]);
            }
            if before.1 & DAMAGE_PROOF_ALL != 0 {
                engine::set_damage_proof_flags(ped, DAMAGE_PROOF_ALL, false);
            }
            Ok((before, (engine::damage_multipliers(ped), engine::damage_proof_flags(ped))))
        }
    }

    /// Whether this copy's Invincible state is held now (kept on a ped), apart from the multipliers.
    pub fn invincible_state(&self) -> Option<u32> {
        self.state.borrow().invincible.as_ref().map(|i| i.proofs_before)
    }

    /// The game's own "explosive ammo" for this frame (the game clears it every frame: call it
    /// every frame for as long as it should last). Untested in the game.
    pub fn explosive_ammo_this_frame(&self) -> Result<()> {
        let ped = self.live()?;
        // SAFETY: `live` checked the ped.
        unsafe { engine::explosive_ammo_this_frame(ped) };
        Ok(())
    }

    /// The current wanted level (0 = none, up to 6).
    pub fn wanted_level(&self) -> Result<u32> {
        let ped = self.live()?;
        Ok(unsafe { engine::wanted_level(ped) })
    }

    /// Sets the wanted level (0..=6), at once. Raising it above the current maximum raises the
    /// maximum. 0 clears it thoroughly, including the police's tasks on the player. Raising has no
    /// effect while the player is ignored by the police.
    ///
    /// Six stars go the game's own way ([`engine::set_six_stars`]): the game's points cap is opened
    /// and the points set to the six-star threshold (the plain set-level path stops at the cap,
    /// which is below six stars until the game itself opens it). Going below six afterwards puts
    /// the game's cap back first.
    pub fn set_wanted_level(&self, level: u32) -> Result<()> {
        if level > MAX_WANTED_LEVEL {
            return Err(Error::InvalidArgument("the highest wanted level is 6"));
        }
        let ped = self.live()?;
        if level == MAX_WANTED_LEVEL {
            // SAFETY: `live` checked the ped; the function checks the game's code itself.
            return match unsafe { engine::set_six_stars(ped) } {
                Ok(()) => Ok(()),
                Err(engine::SixStars::NotThisBuild) => {
                    // The old way (it may stop at five stars).
                    unsafe { engine::set_wanted_level(ped, level) };
                    Ok(())
                }
                Err(engine::SixStars::NoWantedState) => Err(Error::Refused("the player has no wanted state")),
                Err(engine::SixStars::NoThreshold) => Err(Error::Refused("the game has no six-star threshold")),
                Err(engine::SixStars::Kept(_)) => Err(Error::Refused("the game kept the level below six stars")),
            };
        }
        engine::close_six_star_cap();
        unsafe { engine::set_wanted_level(ped, level) };
        // The game's command raises through a crime event, which gave one star a call (1 to 3 or
        // 0 to 2 did not take): the points are then set to the level's threshold at once.
        if level > 0 && unsafe { engine::wanted_level(ped) } < level {
            // SAFETY: `live` checked the ped; the function checks the game's code itself.
            let _ = unsafe { engine::raise_wanted_by_points(ped, level) };
        }
        Ok(())
    }

    /// The wanted points behind the stars (0 without a wanted state).
    pub fn wanted_points(&self) -> Result<i32> {
        let ped = self.live()?;
        // SAFETY: `live` checked the ped.
        Ok(unsafe { engine::wanted_points(ped) })
    }

    /// The figures behind the stars (points, the cap, the thresholds), for logs and checks.
    pub fn wanted_readout(&self) -> Result<engine::WantedReadout> {
        let ped = self.live()?;
        // SAFETY: `live` checked the ped.
        unsafe { engine::wanted_readout(ped) }.ok_or(Error::Refused("no wanted state, or not this game build's code"))
    }

    /// Clears the wanted level, the way the game's clear-wanted script command does.
    pub fn clear_wanted_level(&self) -> Result<()> {
        let ped = self.live()?;
        unsafe { engine::clear_wanted_level(ped) };
        Ok(())
    }

    /// Clears the player's heat: every faction forgets the incidents it holds against the player
    /// (and so the vehicle they were seen in), the way the title's own clear does. The wanted
    /// level is apart: [`Player::clear_wanted_level`].
    pub fn clear_heat(&self) -> Result<()> {
        let ped = self.live()?;
        unsafe { engine::clear_heat(ped) };
        Ok(())
    }

    /// The player's money: cash, bank and stash, read through the title's own inventory commands
    /// with the accounts its balance reads use ([`Money`]). Additions and removals land a moment
    /// after they are made: read again from a timer.
    pub fn money(&self) -> Result<Money> {
        let ped = self.live()?;
        // SAFETY: `live` checked the ped; the commands are verified.
        unsafe {
            let id = engine::inventory_id(ped).ok_or(Error::NoInventory)?;
            let at = |account| engine::item_count_in_account(id, CURRENCY_CASH, account);
            Ok(Money {
                cash: at(money::CASH),
                bank: money::BANK.iter().map(|&a| at(a)).sum(),
                stash: at(money::STASH),
                bank_account: engine::has_account(id, money::BANK[0]),
            })
        }
    }

    /// Whether the player has a bank account: their inventory holds a container of the bank
    /// account (`money::BANK[0]`, where the title's own payments take bank money from), asked
    /// through the title's command.
    pub fn has_bank_account(&self) -> Result<bool> {
        let ped = self.live()?;
        // SAFETY: `live` checked the ped; the commands are verified.
        unsafe {
            let id = engine::inventory_id(ped).ok_or(Error::NoInventory)?;
            Ok(engine::has_account(id, money::BANK[0]))
        }
    }

    /// Gives `amount` (1 to [`MAX_CASH_AMOUNT`]) to the cash or the bank, a moment later. Cash goes
    /// in as a cash pickup does ([`Ped::give_cash`]); the bank through the title's own add with
    /// the bank account as the place, refused with [`NO_BANK_ACCOUNT`] while the player has no bank
    /// account.
    pub fn give_money(&self, to: MoneyTarget, amount: u32) -> Result<()> {
        if amount == 0 || amount > MAX_CASH_AMOUNT {
            return Err(Error::InvalidArgument("an amount from 1 to 10000000"));
        }
        if to == MoneyTarget::Cash {
            return self.give_cash(amount);
        }
        check_money_target(to, self.has_bank_account()?)?;
        let ped = self.live()?;
        // SAFETY: a live ped's inventory and the currency item the title defines.
        let inv = unsafe { engine::inventory(ped) };
        if inv == 0 {
            return Err(Error::NoInventory);
        }
        match unsafe { engine::give_items_to_account(inv, CURRENCY_CASH, amount, money::BANK[0]) } {
            Some(_) => Ok(()),
            None => Err(Error::Refused("the bank took none of it")),
        }
    }

    /// Gives or takes cash so the player carries `amount` (a moment later): the difference is
    /// added the way a cash pickup adds it ([`Ped::give_cash`]) or taken back through the
    /// inventory's own removal. Both act on the account the title keeps the cash item in by
    /// default; when that isn't the cash account (the two balances differ) nothing is taken, so
    /// the bank is never touched. `amount` is at most [`MAX_CASH_AMOUNT`].
    pub fn set_cash(&self, amount: u32) -> Result<()> {
        if amount > MAX_CASH_AMOUNT {
            return Err(Error::InvalidArgument("a cash amount from 0 to 10000000"));
        }
        let ped = self.live()?;
        // SAFETY: `live` checked the ped; the commands are verified.
        let (cash, own) = unsafe {
            let id = engine::inventory_id(ped).ok_or(Error::NoInventory)?;
            (
                engine::item_count_in_account(id, CURRENCY_CASH, money::CASH),
                engine::item_count_in_account(id, CURRENCY_CASH, 0),
            )
        };
        let want = i64::from(amount);
        if want > cash {
            let more = u32::try_from(want - cash).map_err(|_| Error::InvalidArgument("too much at once"))?;
            return self.give_cash(more);
        }
        if want == cash {
            return Ok(());
        }
        if own != cash {
            return Err(Error::Refused("the game keeps cash in another account here; none taken"));
        }
        let less = u32::try_from(cash - want).map_err(|_| Error::Refused("more cash than the game can take at once"))?;
        // SAFETY: a live ped's inventory.
        let inv = unsafe { engine::inventory(ped) };
        if inv == 0 {
            return Err(Error::NoInventory);
        }
        if unsafe { engine::take_items(inv, CURRENCY_CASH, less) } {
            Ok(())
        } else {
            Err(Error::Refused("the inventory refused to give the cash up"))
        }
    }

    /// Takes all the cash the player carries (a moment later); the bank and the stash stay. See
    /// [`Player::set_cash`].
    pub fn clear_cash(&self) -> Result<()> {
        self.set_cash(0)
    }

    /// Whether the police ignore the player's crimes.
    pub fn ignored_by_police(&self) -> Result<bool> {
        let ped = self.live()?;
        unsafe { engine::ignored_by_police(ped) }.ok_or(Error::Refused("the player has no wanted state"))
    }

    /// Makes the police ignore (or stop ignoring) the player's crimes: crimes add no wanted level.
    /// A wanted level the player already has stays.
    pub fn set_ignored_by_police(&self, ignored: bool) -> Result<()> {
        let ped = self.live()?;
        if unsafe { engine::set_ignored_by_police(ped, ignored) } {
            Ok(())
        } else {
            Err(Error::Refused("the player has no wanted state"))
        }
    }

    /// "Never wanted": on, it clears the wanted level thoroughly (the clear command, then the level
    /// set to none as "Clear wanted level" does: the clear command alone left red stars, the
    /// police's search and their tasks), sets the highest wanted level to 0 and makes the police
    /// ignore the player's crimes; off, it restores the maximum (6) and the police's attention. A
    /// mission that sets its own wanted level or maximum overrides it; switch it on again afterwards.
    pub fn never_wanted(&self, on: bool) -> Result<()> {
        let ped = self.live()?;
        unsafe {
            if on {
                engine::clear_wanted_level(ped);
                engine::set_wanted_level(ped, 0);
            }
            engine::set_max_wanted_level(if on { 0 } else { MAX_WANTED_LEVEL });
        }
        self.set_ignored_by_police(on)
    }

    /// Every NPC ignores the player (`true`) or reacts normally again: the game's own setting on the
    /// player's info, nothing done to the NPCs. Sent for player 0 (single player; not confirmed). The
    /// game does nothing when that player is not in play.
    pub fn set_ignored_by_everyone(&self, ignored: bool) -> Result<()> {
        use zrox_rt::command::{self as raw, Args};
        self.live()?;
        let mut a = Args::new();
        a.i32(0).bool(ignored);
        // SAFETY: (i32 player, bool).
        unsafe { raw::call(&zrox_rt::layout::game::SET_EVERYONE_IGNORE_PLAYER, &a, 0) };
        Ok(())
    }
}

/// A vehicle in the world. Derefs to [`Entity`] for what every entity has.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Vehicle<'g> {
    ptr: usize,
    pub(crate) slot: u32,
    ent: Entity<'g>,
}

impl<'g> Deref for Vehicle<'g> {
    type Target = Entity<'g>;
    fn deref(&self) -> &Entity<'g> {
        &self.ent
    }
}

impl<'g> Vehicle<'g> {
    pub(crate) fn from_ptr(ptr: usize) -> Option<Self> {
        if ptr == 0 {
            return None;
        }
        Pool::Vehicles
            .slot_of(ptr)
            .map(|slot| Self::from_entity(Entity::known(ptr, slot, EntityKind::Vehicle)))
    }

    /// A vehicle from an entity known to be one.
    pub(crate) fn from_entity(ent: Entity<'g>) -> Self {
        Self {
            ptr: ent.address(),
            slot: ent.slot(),
            ent,
        }
    }

    /// The vehicle as a plain entity.
    pub fn entity(&self) -> Entity<'g> {
        self.ent
    }

    /// Whether the vehicle still exists.
    pub fn is_alive(&self) -> bool {
        Pool::Vehicles.slot_of(self.ptr) == Some(self.slot)
    }

    pub(crate) fn live(&self) -> Result<usize> {
        if self.is_alive() {
            Ok(self.ptr)
        } else {
            Err(Error::EntityGone)
        }
    }

    pub fn position(&self) -> Result<Vec3> {
        Ok(unsafe { engine::position(self.live()?) })
    }

    pub fn heading(&self) -> Result<f32> {
        Ok(unsafe { engine::heading(self.live()?) })
    }

    pub fn model(&self) -> Result<Model> {
        Ok(Model::from_hash(unsafe { engine::model_of(self.live()?) }))
    }

    /// Repairs the vehicle fully and cleans it, the way the game's own repair does. The repair
    /// shows on the next frame.
    pub fn repair(&self) -> Result<()> {
        // SAFETY: `live` checked the vehicle.
        unsafe { engine::repair_vehicle(self.live()?) };
        Ok(())
    }

    /// Puts the vehicle back on its wheels on the ground, keeping its heading.
    pub fn flip_upright(&self) -> Result<()> {
        // SAFETY: `live` checked the vehicle.
        if unsafe { engine::flip_upright(self.live()?) } {
            Ok(())
        } else {
            Err(Error::Refused("this kind of vehicle can't be flipped"))
        }
    }

    /// Sends the vehicle forward at `speed` metres per second (e.g. 40.0 for about 145 km/h).
    pub fn boost(&self, speed: f32) -> Result<()> {
        // Any speed (150 m/s tested; negative sends it backwards).
        if !speed.is_finite() {
            return Err(Error::InvalidArgument("the speed must be a number"));
        }
        // SAFETY: `live` checked the vehicle.
        if unsafe { engine::set_forward_speed(self.live()?, speed) } {
            Ok(())
        } else {
            Err(Error::Refused("the vehicle has no physics"))
        }
    }

    /// Makes the vehicle take no damage (`true`) or normal damage again (`false`). The game keeps
    /// the setting for as long as the vehicle exists.
    pub fn set_invincible(&self, on: bool) -> Result<()> {
        let bits = if on { zrox_rt::layout::game::VEH_DAMAGE_PROOF_ALL } else { 0 };
        // SAFETY: `live` checked the vehicle.
        if unsafe { engine::set_vehicle_damage_proof(self.live()?, bits) } {
            Ok(())
        } else {
            Err(Error::Refused("the vehicle has no damage state"))
        }
    }

    /// Whether the vehicle takes no damage.
    pub fn is_invincible(&self) -> Result<bool> {
        // SAFETY: `live` checked the vehicle.
        Ok(unsafe { engine::vehicle_damage_proof(self.live()?) } == Some(zrox_rt::layout::game::VEH_DAMAGE_PROOF_ALL))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn money_to_the_bank_is_refused_without_a_bank_account() {
        assert_eq!(check_money_target(MoneyTarget::Bank, false), Err(Error::Refused(NO_BANK_ACCOUNT)));
        assert_eq!(check_money_target(MoneyTarget::Bank, true), Ok(()));
        // Cash needs no account.
        assert_eq!(check_money_target(MoneyTarget::Cash, false), Ok(()));
        assert_eq!(check_money_target(MoneyTarget::Cash, true), Ok(()));
    }

    #[test]
    fn money_is_plain_numbers_and_no_account_by_default() {
        let m = Money::default();
        assert_eq!((m.cash, m.bank, m.stash, m.bank_account), (0, 0, 0, false));
    }

    #[test]
    fn a_teleport_steps_off_roofs_out_of_water_and_away_from_vehicles_but_stays_on_raised_roads() {
        let g = |x: f32, y: f32, z: f32| Ground { at: Vec3::new(x, y, z), dry: z > 0.0, clear: true };
        // The rings of a direction (8, 16, 30 m) at the given heights, along the x axis's angle.
        let dir = |d: usize, z: [f32; 3]| {
            let (dx, dy) = OPEN_DIRECTIONS[d];
            let mut out = [None; 3];
            for (r, dist) in OPEN_RINGS_M.into_iter().enumerate() {
                out[r] = Some(g(dx * dist, dy * dist, z[r]));
            }
            out
        };
        let ring = |z: [[f32; 3]; 8]| core::array::from_fn::<_, 8, _>(|d| dir(d, z[d]));

        // A house roof (tour1b: Key Lento at 10.5 on Jason's house): street all round, lowest wins.
        let mut house = [[9.5, 2.5, 2.5]; 8];
        house[3] = [9.5, 2.0, 2.2];
        let (pick, why) = pick_landing(g(0.0, 0.0, 9.5), &ring(house));
        assert_eq!((pick, why), (Some((3, 1)), Landing::OffRoof));

        // A highway on a causeway (tour1c: Marsh at 15.4, Stone Hills at 4.8, both moved 30 m down
        // to the water's edge): level along the road (directions 0 and 4), low to the sides: stays.
        let mut road = [[1.0, 0.5, 0.4]; 8];
        road[0] = [4.8, 4.8, 4.9];
        road[4] = [4.8, 4.7, 4.8];
        assert_eq!(pick_landing(g(0.0, 0.0, 4.8), &ring(road)), (None, Landing::Own));

        // Level ground: stays.
        assert_eq!(pick_landing(g(0.0, 0.0, 2.5), &ring([[2.4, 2.0, 1.0]; 8])), (None, Landing::Own));

        // In the sea (tour1b: North Beach at -4.0): the nearest dry ground, not the lowest.
        let mut sea = [[-5.0, -5.0, -5.0]; 8];
        sea[2] = [-4.0, 1.5, 3.0];
        assert_eq!(pick_landing(g(0.0, 0.0, -5.0), &ring(sea)), (Some((2, 1)), Landing::OutOfWater));

        // A parked truck on the point (tour1c: Suburbs South): the nearest clear ground.
        let mut truck = g(0.0, 0.0, 2.0);
        truck.clear = false;
        let mut lot = ring([[2.0, 2.0, 2.0]; 8]);
        lot[0][0].as_mut().unwrap().clear = false;
        let (pick, why) = pick_landing(truck, &lot);
        assert_eq!(why, Landing::AwayFromVehicle);
        assert_eq!(pick.map(|(_, r)| r), Some(0));
        assert_ne!(pick, Some((0, 0)));

        // Nothing free: its own ground; no probes at all: a roof can't be told, so its own ground.
        assert_eq!(pick_landing(g(0.0, 0.0, -5.0), &ring([[-5.0; 3]; 8])), (None, Landing::NothingFree));
        assert_eq!(pick_landing(g(0.0, 0.0, 9.0), &[[None; 3]; 8]), (None, Landing::Own));
    }
}
