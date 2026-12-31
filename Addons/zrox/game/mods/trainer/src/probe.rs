//! The probe scene (`VICTORY_PROBE_VIEW`): every run shows the same view, so a picture fault can be
//! recorded where it is without counting frames (docs/topics/trainer.md, "Probe views").
//!
//! Once play has begun and the player has stood still for a few seconds, the player is put near the
//! first view (or at `VICTORY_PROBE_PLAYER`), held there and made invincible, the clock is stopped
//! (and the weather held with `VICTORY_PROBE_WEATHER`), and a script camera that never moves shows
//! the views in turn, each for the given seconds; the last stays. Each view's start is logged
//! ("probe view k in place ...") and a marker file `probe-view-<k>` is written into
//! `VICTORY_RUN_DIR` (else the working folder) at once, which the GPU side waits for
//! (`VICTORY_CAPTURE_GO`, `VICTORY_CORE2_SKIP_PROGRAMS_AFTER`). A second on, the view the game drew
//! from is logged too ("probe view k drawn from ..."): the game's own word that the pose is shown.
//!
//! The switch: `VICTORY_PROBE_VIEW=<x,y,z,yaw,pitch>[/<x,y,z,yaw,pitch>...][@<seconds per view>]`
//! (views split by `/` or `;`: the run scripts split their settings at `;`, so use `/` there).
//! Metres and degrees; yaw is the SDK's heading (`zrox::look_direction`): 0 looks north (+y), 90
//! west (-x), 180 south, 270 (or -90) east; pitch is up, negative looks down.
//!
//! `VICTORY_PROBE_WALK=<x1,y1,z1>/<x2,y2,z2>@<seconds>` walks the held point instead: the player is
//! placed exactly at point 1 (not on the ground, and `VICTORY_PROBE_PLAYER` is not used), and while
//! the views are shown the point goes from 1 to 2 and back, linearly, `<seconds>` each way, set
//! each hook call (a move, with the walk's velocity, the player facing along it). Each leg's start
//! is logged ("probe walk leg n ..."). The player stays invincible and the clock stopped.

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use zrox::{weather, Camera, Flow, Game, Mod, Result, Rotation, Vec3};

/// Seconds each view is shown unless the switch says.
pub const DEFAULT_SECS: u32 = 30;
/// The probe camera's field of view, degrees (fixed, so every run frames the same).
pub const FOV: f32 = 60.0;
/// Nothing happens before this long after the trainer's start (the save still placing the player).
const START_AFTER_MS: u64 = 10_000;
/// The player must have stood within [`STILL_M`] this long before the probe begins, and again after
/// the teleport before the camera is shown.
const SETTLE_MS: u64 = 5_000;
const PLACED_MS: u64 = 2_000;
const STILL_M: f32 = 0.3;
/// A landing on the ground counts once he has stayed within this many metres of it for [`LAND_KEPT_MS`]; moved farther, he is
/// put there again, [`LAND_AGAIN_MS`] after the landing at the earliest. (The benchmark's rule and figures:
/// docs/topics/benchmark-flight.md "Landing".)
const LAND_OFF_M: f32 = 2.0;
const LAND_KEPT_MS: u64 = 5_000;
const LAND_AGAIN_MS: u64 = 1_500;
/// The longest all landings at one place take together; then the camera is shown, there or not.
const LAND_MOST_MS: u64 = 120_000;
/// An exact place counts as reached when he stops within this many metres (then he is set on it);
/// else the walk is given again, at most [`PLACE_TRIES`] walks in all.
const PLACED_WITHIN_M: f32 = 1.0;
/// A place on the ground counts as reached within this many metres of it (the landing rule goes up to 30 m from the point:
/// `Player::teleport_to_ground`).
const GROUND_WITHIN_M: f32 = 40.0;
const PLACE_TRIES: u32 = 4;
/// The longest an exact placement's walks take, from the walk's start.
const WALK_MOST_MS: u64 = 45_000;
/// The view the game drew from is logged this long after each view's start.
const CONFIRM_MS: u64 = 1_000;
/// The most views (and so marker files).
pub const MAX_VIEWS: usize = 64;

/// One view: where the camera is and where it looks (radians); or, with `follow` (the switch's
/// word `follow`), the gameplay camera behind the player (`at` and `look` unused).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct View {
    pub at: Vec3,
    pub look: Rotation,
    pub follow: bool,
}

/// The parsed switch.
#[derive(Clone, Debug, PartialEq)]
pub struct Spec {
    pub views: Vec<View>,
    pub secs: u32,
}

/// Where the player is held.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Place {
    /// On the ground at x, y (the SDK's teleport, which waits for the ground to stream in).
    Ground(f32, f32),
    /// Exactly there.
    Exact(Vec3),
}

fn numbers(text: &str) -> Option<Vec<f32>> {
    text.split(',').map(|n| n.trim().parse::<f32>().ok().filter(|v| v.is_finite())).collect()
}

/// Parses `VICTORY_PROBE_VIEW` (see the module's text).
pub fn parse(text: &str) -> core::result::Result<Spec, &'static str> {
    let text = text.trim();
    let (views, secs) = match text.rsplit_once('@') {
        Some((v, s)) => (v, s.trim().parse::<u32>().map_err(|_| "the seconds after @ are not a whole number")?),
        None => (text, DEFAULT_SECS),
    };
    if secs == 0 {
        return Err("a view must be shown for at least a second");
    }
    let mut out = Vec::new();
    for part in views.split(['/', ';']).map(str::trim).filter(|p| !p.is_empty()) {
        if part.eq_ignore_ascii_case("follow") {
            out.push(View { at: Vec3::ZERO, look: Rotation { pitch: 0.0, roll: 0.0, yaw: 0.0 }, follow: true });
            continue;
        }
        let v = numbers(part).ok_or("a view is not five numbers x,y,z,yaw,pitch")?;
        let [x, y, z, yaw, pitch] = v[..] else { return Err("a view is not five numbers x,y,z,yaw,pitch") };
        if !(-89.0..=89.0).contains(&pitch) {
            return Err("pitch is -89 to 89 degrees");
        }
        out.push(View {
            at: Vec3::new(x, y, z),
            look: Rotation { pitch: pitch.to_radians(), roll: 0.0, yaw: crate::benchcam::wrap(yaw.to_radians()) },
            follow: false,
        });
    }
    if out.is_empty() {
        return Err("no view");
    }
    if out.len() > MAX_VIEWS {
        return Err("more than 64 views");
    }
    Ok(Spec { views: out, secs })
}

/// Parses `VICTORY_PROBE_PLAYER=x,y` (on the ground) or `x,y,z` (exactly there).
pub fn parse_place(text: &str) -> Option<Place> {
    match numbers(text)?[..] {
        [x, y] => Some(Place::Ground(x, y)),
        [x, y, z] => Some(Place::Exact(Vec3::new(x, y, z))),
        _ => None,
    }
}

/// The walk (`VICTORY_PROBE_WALK`): the held point goes from `from` to `to` and back, `leg_ms` each way.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Walk {
    pub from: Vec3,
    pub to: Vec3,
    pub leg_ms: u64,
    /// `VICTORY_PROBE_GAIT=walk|run|<blend 0.1-3>`: the player walks each leg themself, with the
    /// title's walk task (on the navigation mesh, animated, stopping at the point), given at the
    /// leg's start; the leg's seconds are then the time each way including the wait at the end.
    /// `None`: the held point is moved each hook call (no walk animation).
    pub blend: Option<f32>,
}

/// Parses `VICTORY_PROBE_GAIT`: `walk` (1), `run` (2), or the move blend ratio 0.1 to 3.
pub fn parse_gait(text: &str) -> Option<f32> {
    match text.trim() {
        t if t.eq_ignore_ascii_case("walk") => Some(1.0),
        t if t.eq_ignore_ascii_case("run") => Some(2.0),
        t => t.parse::<f32>().ok().filter(|b| (0.1..=3.0).contains(b)),
    }
}

/// The fastest walk: the SDK refuses a velocity above 300 m/s.
const WALK_MOST_MPS: f32 = 300.0;

/// Parses `VICTORY_PROBE_WALK=<x1,y1,z1>/<x2,y2,z2>@<seconds>` (points split by `/` or `;`).
pub fn parse_walk(text: &str) -> core::result::Result<Walk, &'static str> {
    let (points, secs) = text.trim().rsplit_once('@').ok_or("no @<seconds> after the two points")?;
    let secs = secs.trim().parse::<f32>().ok().filter(|s| s.is_finite()).ok_or("the seconds after @ are not a number")?;
    if secs < 0.1 {
        return Err("a leg must take at least 0.1 s");
    }
    let mut out = Vec::new();
    for part in points.split(['/', ';']).map(str::trim).filter(|p| !p.is_empty()) {
        let v = numbers(part).ok_or("a point is not three numbers x,y,z")?;
        let [x, y, z] = v[..] else { return Err("a point is not three numbers x,y,z") };
        out.push(Vec3::new(x, y, z));
    }
    let [from, to] = out[..] else { return Err("the walk is not two points") };
    let leg_ms = (secs * 1000.0 + 0.5) as u64;
    if (to - from).length() * 1000.0 / leg_ms as f32 > WALK_MOST_MPS {
        return Err("the walk is faster than 300 m/s");
    }
    Ok(Walk { from, to, leg_ms, blend: None })
}

impl Walk {
    /// Where the point is `elapsed_ms` after the walk began, its velocity (m/s), and the leg (even:
    /// from 1 to 2, odd: back).
    pub fn at(&self, elapsed_ms: u64) -> (Vec3, Vec3, u64) {
        let leg = elapsed_ms / self.leg_ms;
        let frac = (elapsed_ms % self.leg_ms) as f32 / self.leg_ms as f32;
        let (a, b) = if leg % 2 == 0 { (self.from, self.to) } else { (self.to, self.from) };
        (a + (b - a) * frac, (b - a) * (1000.0 / self.leg_ms as f32), leg)
    }

    /// Where leg `leg` goes.
    pub fn toward(&self, leg: u64) -> Vec3 {
        if leg % 2 == 0 {
            self.to
        } else {
            self.from
        }
    }
}

/// The heading along a velocity on the ground plane, if it moves there.
pub fn heading_along(v: Vec3) -> Option<f32> {
    let flat = Vec3::new(v.x, v.y, 0.0);
    (flat.length() > 1e-3).then(|| zrox::heading_of(flat))
}

/// `VICTORY_PROBE_WEATHER`: a name of `zrox::weather` (case ignored) or a hash (`0x...`).
pub fn parse_weather(text: &str) -> Option<u32> {
    let t = text.trim();
    if let Some(hex) = t.strip_prefix("0x").or_else(|| t.strip_prefix("0X")) {
        return u32::from_str_radix(hex, 16).ok();
    }
    const NAMES: [(&str, u32); 17] = [
        ("sunny", weather::SUNNY),
        ("clear", weather::CLEAR),
        ("misty", weather::MISTY),
        ("fog", weather::FOG),
        ("clouds", weather::CLOUDS),
        ("overcast", weather::OVERCAST),
        ("dark_overcast", weather::DARK_OVERCAST),
        ("drizzle", weather::DRIZZLE),
        ("shower", weather::SHOWER),
        ("rain", weather::RAIN),
        ("thunder", weather::THUNDER),
        ("thunderstorm", weather::THUNDERSTORM),
        ("hurricane", weather::HURRICANE),
        ("hail", weather::HAIL),
        ("sandstorm", weather::SANDSTORM),
        ("heavy_rain", weather::HEAVY_RAIN),
        ("tropical_storm", weather::TROPICAL_STORM),
    ];
    NAMES.iter().find(|(n, _)| n.eq_ignore_ascii_case(t)).map(|&(_, h)| h)
}

/// What a landing on the ground is worth now.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Landing {
    /// Not told yet: still high above the place (`pending`: its ground loads), or down for too short a time.
    Wait,
    /// Undone (or the ground `missed`: it did not load in time): to be made again.
    Again,
    /// He has stayed where he landed.
    Kept,
    /// Not kept in all the time there is.
    GiveUp,
}

/// Judges a landing `landed_ms` old whose player is `off_m` from it, `placing_ms` after the first one was begun.
fn landing(pending: bool, missed: bool, off_m: f32, landed_ms: u64, placing_ms: u64) -> Landing {
    let undone = missed || off_m > LAND_OFF_M;
    if !pending && !undone && landed_ms >= LAND_KEPT_MS {
        Landing::Kept
    } else if !pending && placing_ms >= LAND_MOST_MS {
        // (never while he is held above the place: he would be left there)
        Landing::GiveUp
    } else if !pending && undone && (missed || landed_ms >= LAND_AGAIN_MS) {
        Landing::Again
    } else {
        Landing::Wait
    }
}

/// C3LOOSE: the player on his way to a place on the ground, until a landing there has been kept.
///
/// After a landing something of the title's draws him back in a straight line to where the save had put him; what it is is
/// not known. `teleport_to_ground` sets his position alone. With the title's own warp as well, while he is held above the
/// place (`natives::warp_entity`), it soon stops: one landing of two came undone (c3loose2, there 15 s after play began),
/// without it thirteen of fourteen (c3loose3, 40 s; fidlast1: four of four). A landing that comes undone is made again.
struct ToGround {
    at: (f32, f32),
    since: u64,
    tries: u32,
    /// When he was first seen down, and where.
    landed: Option<(u64, Vec3)>,
}

impl ToGround {
    fn begin(g: &Game<'_>, me: &zrox::Player<'_>, at: (f32, f32), now: u64) -> Result<ToGround> {
        Self::send(g, me, at)?;
        Ok(ToGround { at, since: now, tries: 1, landed: None })
    }

    fn send(g: &Game<'_>, me: &zrox::Player<'_>, (x, y): (f32, f32)) -> Result<()> {
        me.teleport_to_ground(x, y)?;
        let above = me.position()?;
        if !crate::natives::warp_entity(g, &me.entity(), above) {
            zrox::log!("probe: the title's warp is not there: his tasks go on");
        }
        Ok(())
    }

    /// Looks at him, and makes an undone landing again. `None`: not through yet; else whether a landing was kept.
    fn look(&mut self, g: &Game<'_>, me: &zrox::Player<'_>, pos: Vec3, now: u64) -> Result<Option<bool>> {
        let (pending, missed, tries) = (me.teleport_pending(), me.teleport_missed(), self.tries);
        let (x, y) = self.at;
        let (landed_at, down) = if pending { (now, pos) } else { *self.landed.get_or_insert((now, pos)) };
        let from_place = Vec3::new(pos.x - x, pos.y - y, 0.0).length();
        // (the landing rule may choose ground up to 30 m from the point; farther he was not put)
        let off = if from_place > GROUND_WITHIN_M { from_place } else { (pos - down).length() };
        let ms = now.saturating_sub(landed_at);
        match landing(pending, missed, off, ms, now.saturating_sub(self.since)) {
            Landing::Wait => Ok(None),
            Landing::Kept => {
                zrox::log!("probe: landing {tries} kept: player {off:.1} m from it after {ms} ms, {from_place:.0} m from the place");
                Ok(Some(true))
            }
            Landing::Again => {
                self.tries += 1;
                zrox::log!(
                    "probe: landing {tries} undone: player at ({:.1}, {:.1}, {:.1}), {off:.0} m from it after {ms} ms{}; put there again ({})",
                    pos.x,
                    pos.y,
                    pos.z,
                    if missed { ", the ground did not load" } else { "" },
                    self.tries
                );
                self.landed = None;
                Self::send(g, me, self.at)?;
                Ok(None)
            }
            Landing::GiveUp => {
                zrox::log!("probe: placement NOT reached after {tries} landings: player {off:.0} m off, at height {:.1}; going on", pos.z);
                Ok(Some(false))
            }
        }
    }
}

/// The view shown `elapsed_ms` after the first came: each for `secs`, the last held.
pub fn view_at(elapsed_ms: u64, views: usize, secs: u32) -> usize {
    let k = elapsed_ms / (u64::from(secs.max(1)) * 1000);
    (k.min(views.saturating_sub(1) as u64)) as usize
}

/// Whether a position has stayed within [`STILL_M`] for a time.
#[derive(Clone, Copy, Debug, Default)]
pub struct Settle {
    at: Option<Vec3>,
    since: u64,
}

impl Settle {
    /// Notes the position at `now`; true once it has stayed put for `ms`.
    pub fn still_for(&mut self, now: u64, pos: Vec3, ms: u64) -> bool {
        match self.at {
            Some(at) if (pos - at).length() <= STILL_M => now.saturating_sub(self.since) >= ms,
            _ => {
                self.at = Some(pos);
                self.since = now;
                false
            }
        }
    }
}

fn degrees(r: Rotation) -> (f32, f32) {
    (r.yaw.to_degrees(), r.pitch.to_degrees())
}

/// The marker file of view `k`.
pub fn marker_name(k: usize) -> String {
    format!("probe-view-{k}")
}

enum Phase {
    /// For play and a player standing still.
    Waiting(Settle),
    /// On his way since `since`: to a place on the ground (`ground`), or walking to an exact one, for him to settle
    /// (`settle`, and `tries` walks given).
    Placing { since: u64, ground: Option<ToGround>, settle: Settle, tries: u32 },
    /// The camera shows view `k` since `since` (the first since `first`); the player is held at
    /// `anchor`, or on the walk (in its leg `leg`, `u64::MAX` before the first) from `first`.
    Showing { cam: Camera, k: usize, first: u64, since: u64, confirmed: bool, anchor: Vec3, leg: u64 },
}

/// Reads the switches; with `VICTORY_PROBE_VIEW` set, runs the probe scene once play has begun.
pub fn register(m: &mut Mod) {
    let Some(text) = zrox::host::env_var("VICTORY_PROBE_VIEW") else { return };
    let spec = match parse(&text) {
        Ok(s) => s,
        Err(e) => {
            zrox::log!("probe: VICTORY_PROBE_VIEW '{text}' not used: {e}");
            return;
        }
    };
    let place = zrox::host::env_var("VICTORY_PROBE_PLAYER").and_then(|t| parse_place(&t));
    let blend = zrox::host::env_var("VICTORY_PROBE_GAIT").and_then(|t| {
        let b = parse_gait(&t);
        if b.is_none() {
            zrox::log!("probe: VICTORY_PROBE_GAIT '{t}' not used: not walk, run or a blend ratio 0.1 to 3");
        }
        b
    });
    let walk = zrox::host::env_var("VICTORY_PROBE_WALK").and_then(|t| match parse_walk(&t) {
        Ok(w) => Some(Walk { blend, ..w }),
        Err(e) => {
            zrox::log!("probe: VICTORY_PROBE_WALK '{t}' not used: {e}");
            None
        }
    });
    if let Some(w) = walk {
        zrox::log!(
            "probe: walk from ({:.2}, {:.2}, {:.2}) to ({:.2}, {:.2}, {:.2}) and back, {:.1} s each way ({:.2} m/s), {}, from the first view on; the player placed exactly at its start{}",
            w.from.x,
            w.from.y,
            w.from.z,
            w.to.x,
            w.to.y,
            w.to.z,
            w.leg_ms as f32 / 1000.0,
            (w.to - w.from).length() * 1000.0 / w.leg_ms as f32,
            match w.blend {
                Some(b) => format!("walked by the title's walk task at blend {b:.1} (VICTORY_PROBE_GAIT)"),
                None => String::from("the held point moved each hook call"),
            },
            if place.is_some() { " (VICTORY_PROBE_PLAYER not used)" } else { "" }
        );
    }
    let place = walk.map(|w| Place::Exact(w.from)).or(place);
    let weather = zrox::host::env_var("VICTORY_PROBE_WEATHER").and_then(|t| parse_weather(&t));
    let dir = zrox::host::env_var("VICTORY_RUN_DIR").unwrap_or_default();
    // Markers of an earlier run would start the GPU side's recording at once.
    for k in 0..spec.views.len() {
        marker::delete(&dir, &marker_name(k));
    }
    zrox::log!(
        "probe: {} view(s), {} s each, player {:?}, weather {:?}, markers in '{}'",
        spec.views.len(),
        spec.secs,
        place,
        weather,
        if dir.is_empty() { "the working folder" } else { dir.as_str() }
    );
    m.on_start(move |g| {
        let started = g.now_ms();
        let spec = spec.clone();
        let dir = dir.clone();
        let mut phase = Phase::Waiting(Settle::default());
        g.every(1, move |g| {
            if let Err(e) = step(g, &spec, place, walk, weather, &dir, started, &mut phase) {
                // (Errors are common while the player is being swapped or loaded: said once a view.)
                static SAID: core::sync::atomic::AtomicU32 = core::sync::atomic::AtomicU32::new(0);
                if SAID.fetch_add(1, core::sync::atomic::Ordering::Relaxed) < 8 {
                    zrox::log!("probe: {e}");
                }
            }
            Ok(Flow::Continue)
        });
        Ok(())
    });
}

/// C3FPV: `VICTORY_PROBE_CAR=<x>,<y>`: once play has begun, the player is put on the ground there
/// and, once settled, in a new car as the menu's spawn does it. Nothing else is held or changed: the car
/// is driven by the run's keys (`VICTORY_KEYS`).
pub fn register_car(m: &mut Mod) {
    let Some(text) = zrox::host::env_var("VICTORY_PROBE_CAR") else { return };
    let Some(Place::Ground(x, y)) = parse_place(&text) else {
        zrox::log!("probe car: VICTORY_PROBE_CAR '{text}' not used: not x,y");
        return;
    };
    m.on_start(move |g| {
        let started = g.now_ms();
        let mut settle = Settle::default();
        let mut way: Option<ToGround> = None;
        let mut said = 0;
        let mut there = false;
        g.every(100, move |g| {
            let now = g.now_ms();
            let Ok(me) = g.player() else { return Ok(Flow::Continue) };
            let Ok(pos) = me.position() else { return Ok(Flow::Continue) };
            let Some(way) = way.as_mut() else {
                if now.saturating_sub(started) >= START_AFTER_MS && pos.is_finite() && settle.still_for(now, pos, SETTLE_MS) {
                    zrox::log!("probe car: play seen, player at ({:.1}, {:.1}, {:.1}); to ({x:.1}, {y:.1})", pos.x, pos.y, pos.z);
                    way = Some(ToGround::begin(g, &me, (x, y), now)?);
                }
                return Ok(Flow::Continue);
            };
            there = there || way.look(g, &me, pos, now)?.is_some();
            if !there {
                return Ok(Flow::Continue);
            }
            Ok(car_here(g, pos, &mut said))
        });
        Ok(())
    });
}

/// Puts the player at `pos` in a new car, asked again until its model is there; `tries` so far.
fn car_here(g: &Game<'_>, pos: Vec3, tries: &mut u32) -> Flow {
    let model = match g.find_vehicle_models("Banshee").first() {
        Some(v) => Ok(v.model),
        None => crate::nearest_vehicle_model(g),
    };
    // (A model not in memory is asked for and refused until it is there.)
    match model.and_then(|model| crate::spawn(g, model)) {
        Ok(()) => {
            zrox::log!("probe car: spawned at ({:.1}, {:.1}, {:.1})", pos.x, pos.y, pos.z);
            Flow::Stop
        }
        Err(e) => {
            *tries += 1;
            if *tries % 20 == 1 {
                zrox::log!("probe car: not yet: {e}");
            }
            if *tries < 200 { Flow::Continue } else { Flow::Stop }
        }
    }
}

/// The test hook's `car`: a new car, its engine running, on the ground where the player stands, or
/// below (C3SPOTIFY: on a floor above the ground it fell and lay on its roof, run c3spot3; a
/// car's radio is silent while its engine is off, run c3spot5).
pub(crate) fn hook_car(g: &Game<'_>) -> Result<()> {
    let me = g.player()?;
    let pos = me.position()?;
    me.teleport_to_ground(pos.x, pos.y)?;
    let (placed, mut tries, mut there) = (g.now_ms(), 0, false);
    g.every(100, move |g| {
        let Ok(pos) = g.player().and_then(|me| me.position()) else { return Ok(Flow::Continue) };
        if g.now_ms().saturating_sub(placed) < 2_000 {
            return Ok(Flow::Continue);
        }
        if !there {
            there = matches!(car_here(g, pos, &mut tries), Flow::Stop);
            return Ok(Flow::Continue);
        }
        let runs = crate::with_vehicle(g, |v| v.set_engine_on(true, true, false).and_then(|()| v.is_engine_on()));
        tries += 1;
        if matches!(runs, Ok(true)) || tries > 300 {
            zrox::log!("probe car: the engine {}", if matches!(runs, Ok(true)) { "runs" } else { "does not run" });
            return Ok(Flow::Stop);
        }
        Ok(Flow::Continue)
    });
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn step(g: &Game<'_>, spec: &Spec, place: Option<Place>, walk: Option<Walk>, weather: Option<u32>, dir: &str, started: u64, phase: &mut Phase) -> Result<()> {
    let now = g.now_ms();
    match phase {
        Phase::Waiting(settle) => {
            let me = g.player()?;
            let pos = me.position()?;
            if now.saturating_sub(started) < START_AFTER_MS || !pos.is_finite() || !settle.still_for(now, pos, SETTLE_MS) {
                return Ok(());
            }
            let first = spec.views[0].at;
            let to = place.unwrap_or(Place::Ground(first.x, first.y));
            zrox::log!("probe: play seen, player at ({:.1}, {:.1}, {:.1}); placing them at {to:?}", pos.x, pos.y, pos.z);
            let ground = match to {
                Place::Ground(x, y) => Some(ToGround::begin(g, &me, (x, y), now)?),
                // Indoors he walks there by the title's own navigation, through the doors: a teleport
                // out of another room left him drawn in none of the fixed views (c3nort79trail2, from
                // the bathroom), though his position read the place (docs/topics/trainer.md "Probe").
                Place::Exact(at) => {
                    let _ = me.clear_tasks();
                    let given = me.go_to(at, zrox::Gait::Run).is_ok();
                    zrox::log!("probe: placement 1: tasks cleared, walk to the place {}", if given { "given" } else { "REFUSED" });
                    None
                }
            };
            *phase = Phase::Placing { since: now, ground, settle: Settle::default(), tries: 1 };
        }
        Phase::Placing { since, ground, settle, tries } => {
            let me = g.player()?;
            let pos = me.position()?;
            let walking = now.saturating_sub(*since);
            let settled = match ground {
                Some(way) => match way.look(g, &me, pos, now)? {
                    Some(kept) => kept,
                    None => return Ok(()),
                },
                None => walking >= PLACED_MS && settle.still_for(now, pos, PLACED_MS),
            };
            if ground.is_none() && !settled && walking < WALK_MOST_MS {
                return Ok(());
            }
            // An exact place must be where he stands once he has stopped: within PLACED_WITHIN_M he is
            // set on it (a step inside the room he walked into); else the walk is given again, up to
            // PLACE_TRIES walks.
            if let Some(Place::Exact(at)) = place {
                let off = (pos - at).length();
                if off > PLACED_WITHIN_M {
                    if *tries < PLACE_TRIES && walking < WALK_MOST_MS {
                        *tries += 1;
                        zrox::log!(
                            "probe: placement {tries}: player stopped at ({:.2}, {:.2}, {:.2}), {off:.2} m from the place; walk given again",
                            pos.x,
                            pos.y,
                            pos.z
                        );
                        let _ = me.clear_tasks();
                        let _ = me.go_to(at, zrox::Gait::Walk);
                        *settle = Settle::default();
                        return Ok(());
                    }
                    zrox::log!("probe: placement NOT reached after {tries} walks: player {off:.2} m from the place; going on");
                } else {
                    me.teleport(at)?;
                    zrox::log!("probe: placement reached after {tries} walks: stopped {off:.2} m from the place, set on it");
                }
            }
            let _ = me.set_invincible(true);
            let _ = me.set_velocity(Vec3::ZERO);
            // Facing the walk's first leg, so its first steps are the same in every run.
            if let Some(h) = walk.and_then(|w| heading_along(w.to - w.from)) {
                let _ = me.set_heading(h);
            }
            g.freeze_clock(true);
            if let Some(w) = weather {
                let _ = g.set_weather(w);
            }
            let (h, mi) = g.clock();
            zrox::log!(
                "probe: player held at ({:.1}, {:.1}, {:.1}) ({}), invincible; clock stopped at {h:02}:{mi:02}",
                pos.x,
                pos.y,
                pos.z,
                if settled { "settled" } else { "not settled in time" }
            );
            let cam = show(g, &spec.views[0], None)?;
            in_place(spec, dir, 0);
            *phase = Phase::Showing { cam, k: 0, first: now, since: now, confirmed: false, anchor: pos, leg: u64::MAX };
        }
        Phase::Showing { cam, k, first, since, confirmed, anchor, leg } => {
            if let Ok(me) = g.player() {
                match walk {
                    // The player walks each leg themself (the title's walk task, given once at the
                    // leg's start); the log says how far from the leg's start point they began it.
                    Some(w @ Walk { blend: Some(b), .. }) => {
                        let (_, _, now_leg) = w.at(now.saturating_sub(*first));
                        if now_leg != *leg {
                            *leg = now_leg;
                            let to = w.toward(now_leg);
                            let from = w.toward(now_leg + 1);
                            let at = me.position().unwrap_or(Vec3::ZERO);
                            let given = me.go_to(to, zrox::Gait::Blend(b)).is_ok();
                            zrox::log!(
                                "probe walk leg {now_leg} from ({:.2}, {:.2}, {:.2}), {:.2} m from its start point, toward ({:.2}, {:.2}, {:.2}): walk task {}",
                                at.x,
                                at.y,
                                at.z,
                                (at - from).length(),
                                to.x,
                                to.y,
                                to.z,
                                if given { "given" } else { "REFUSED" }
                            );
                        }
                    }
                    // The player walks the line: a move each hook call (not a warp, so the game keeps
                    // their motion), the walk's velocity between calls, facing along it.
                    Some(w) => {
                        let (at, vel, now_leg) = w.at(now.saturating_sub(*first));
                        let _ = me.move_to(at);
                        let _ = me.set_velocity(vel);
                        if let Some(h) = heading_along(vel) {
                            let _ = me.set_heading(h);
                        }
                        if now_leg != *leg {
                            *leg = now_leg;
                            let to = w.toward(now_leg);
                            zrox::log!(
                                "probe walk leg {now_leg} from ({:.2}, {:.2}, {:.2}) toward ({:.2}, {:.2}, {:.2})",
                                at.x,
                                at.y,
                                at.z,
                                to.x,
                                to.y,
                                to.z
                            );
                        }
                    }
                    // The player stays where they were put.
                    None => {
                        let _ = me.set_position(*anchor);
                        let _ = me.set_velocity(Vec3::ZERO);
                    }
                }
            }
            if !cam.exists() {
                zrox::log!("probe: the game removed the camera; shown again at view {k}");
                *cam = show(g, &spec.views[*k], None)?;
            }
            let next = view_at(now.saturating_sub(*first), spec.views.len(), spec.secs);
            if next != *k {
                *cam = show(g, &spec.views[next], Some(*cam))?;
                in_place(spec, dir, next);
                (*k, *since, *confirmed) = (next, now, false);
            } else if !*confirmed && now.saturating_sub(*since) >= CONFIRM_MS {
                *confirmed = true;
                let drawn = g.rendered_camera();
                let (yaw, pitch) = degrees(drawn.rotation);
                zrox::log!(
                    "probe view {k} drawn from ({:.1}, {:.1}, {:.1}) yaw {yaw:.1} pitch {pitch:.1} fov {:.1}",
                    drawn.position.x,
                    drawn.position.y,
                    drawn.position.z,
                    drawn.fov
                );
                if *k + 1 == spec.views.len() {
                    zrox::log!("probe: the last view stays");
                }
            }
        }
    }
    Ok(())
}

/// Shows `view`: on `cam` if given (moved at once), else on a new camera. A `follow` view keeps
/// the camera but hands the screen to the gameplay camera; the next fixed view takes it back.
fn show(g: &Game<'_>, view: &View, cam: Option<Camera>) -> Result<Camera> {
    let cam = match cam {
        Some(c) => c,
        None => g.create_camera(if view.follow { g.rendered_camera().position } else { view.at }, view.look, FOV)?,
    };
    if view.follow {
        g.stop_rendering_cameras(0)?;
        return Ok(cam);
    }
    cam.set_position(view.at)?;
    cam.set_rotation(view.look)?;
    if !g.cameras_rendering() {
        if let Err(e) = g.render_cameras(&cam, 0) {
            cam.destroy();
            return Err(e);
        }
    }
    Ok(cam)
}

/// Logs view `k`'s start and writes its marker.
fn in_place(spec: &Spec, dir: &str, k: usize) {
    let v = spec.views[k];
    let (yaw, pitch) = degrees(v.look);
    let line = if v.follow {
        format!("probe view {k} in place at the gameplay camera (follow)")
    } else {
        format!("probe view {k} in place at ({:.1}, {:.1}, {:.1}) yaw {yaw:.1} pitch {pitch:.1}", v.at.x, v.at.y, v.at.z)
    };
    let written = marker::write(dir, &marker_name(k), line.as_bytes());
    zrox::log!("{line}; marker {}", if written { "written" } else { "NOT written" });
}

/// Marker files, through kernel32 itself (resolved from the process, not the title's imports).
pub(crate) mod marker {
    use alloc::vec::Vec;

    fn path(dir: &str, name: &str) -> Vec<u16> {
        let mut p: Vec<u16> = dir.encode_utf16().collect();
        if !p.is_empty() && !matches!(p.last(), Some(&c) if c == u16::from(b'\\') || c == u16::from(b'/')) {
            p.push(u16::from(b'\\'));
        }
        p.extend(name.encode_utf16());
        p.push(0);
        p
    }

    #[cfg(all(not(test), target_os = "windows", target_arch = "x86_64"))]
    mod imp {
        use core::ffi::c_void;

        type Handle = *mut c_void;
        const GENERIC_WRITE: u32 = 0x4000_0000;
        const FILE_SHARE_ALL: u32 = 7;
        const CREATE_ALWAYS: u32 = 2;
        const FILE_ATTRIBUTE_NORMAL: u32 = 0x80;

        fn proc(name: &str) -> Option<*const c_void> {
            // SAFETY: a Windows x64 process (the game's).
            unsafe { zrox::host::resolve_proc("kernel32.dll", name) }
        }

        pub fn write(dir: &[u16], path: &[u16], data: &[u8]) -> bool {
            type CreateDir = unsafe extern "system" fn(*const u16, *mut c_void) -> i32;
            type CreateFile = unsafe extern "system" fn(*const u16, u32, u32, *mut c_void, u32, u32, Handle) -> Handle;
            type WriteFile = unsafe extern "system" fn(Handle, *const u8, u32, *mut u32, *mut c_void) -> i32;
            type CloseHandle = unsafe extern "system" fn(Handle) -> i32;
            let (Some(cd), Some(cf), Some(wf), Some(ch)) = (proc("CreateDirectoryW"), proc("CreateFileW"), proc("WriteFile"), proc("CloseHandle")) else {
                return false;
            };
            // SAFETY: kernel32's own functions with their signatures; NUL-terminated paths.
            unsafe {
                let cd = core::mem::transmute::<*const c_void, CreateDir>(cd);
                let cf = core::mem::transmute::<*const c_void, CreateFile>(cf);
                let wf = core::mem::transmute::<*const c_void, WriteFile>(wf);
                let ch = core::mem::transmute::<*const c_void, CloseHandle>(ch);
                if dir.len() > 1 {
                    cd(dir.as_ptr(), core::ptr::null_mut());
                }
                let h = cf(path.as_ptr(), GENERIC_WRITE, FILE_SHARE_ALL, core::ptr::null_mut(), CREATE_ALWAYS, FILE_ATTRIBUTE_NORMAL, core::ptr::null_mut());
                if h.is_null() || h as isize == -1 {
                    return false;
                }
                let mut n = 0u32;
                let ok = wf(h, data.as_ptr(), data.len() as u32, &mut n, core::ptr::null_mut()) != 0;
                ch(h);
                ok
            }
        }

        pub fn delete(path: &[u16]) {
            type DeleteFile = unsafe extern "system" fn(*const u16) -> i32;
            if let Some(df) = proc("DeleteFileW") {
                // SAFETY: kernel32's DeleteFileW; a NUL-terminated path.
                unsafe { (core::mem::transmute::<*const c_void, DeleteFile>(df))(path.as_ptr()) };
            }
        }
    }

    #[cfg(not(all(not(test), target_os = "windows", target_arch = "x86_64")))]
    mod imp {
        pub fn write(_dir: &[u16], _path: &[u16], _data: &[u8]) -> bool {
            false
        }
        pub fn delete(_path: &[u16]) {}
    }

    /// Writes `dir\name` (made if missing, one level), or `name` in the working folder.
    pub fn write(dir: &str, name: &str, data: &[u8]) -> bool {
        let mut d: Vec<u16> = dir.encode_utf16().collect();
        d.push(0);
        imp::write(&d, &path(dir, name), data)
    }

    pub fn delete(dir: &str, name: &str) {
        imp::delete(&path(dir, name));
    }

    #[cfg(test)]
    mod tests {
        #[test]
        fn markers_go_into_the_run_folder_or_the_working_one() {
            let s = |v: alloc::vec::Vec<u16>| alloc::string::String::from_utf16(&v[..v.len() - 1]).unwrap();
            assert_eq!(s(super::path("E:\\run", "probe-view-0")), "E:\\run\\probe-view-0");
            assert_eq!(s(super::path("E:\\run\\", "probe-view-1")), "E:\\run\\probe-view-1");
            assert_eq!(s(super::path("", "probe-view-2")), "probe-view-2");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::f32::consts::{FRAC_PI_2, PI};

    #[test]
    fn views_parse_in_degrees_split_by_slash_or_semicolon_with_seconds() {
        let s = parse("-2355.6,-5522.5,8.7,90,-10/-2355.6,-5522.5,8.7,180,-10@10").unwrap();
        assert_eq!(s.secs, 10);
        assert_eq!(s.views.len(), 2);
        assert_eq!(s.views[0].at, Vec3::new(-2355.6, -5522.5, 8.7));
        assert!((s.views[0].look.yaw - FRAC_PI_2).abs() < 1e-5);
        assert!((s.views[0].look.pitch + 10f32.to_radians()).abs() < 1e-5);
        // 180 degrees wraps to pi (or -pi): looking south either way.
        assert!((s.views[1].look.yaw.abs() - PI).abs() < 1e-4);
        let s = parse(" 1,2,3,0,0 ; 4,5,6,270,5 ").unwrap();
        assert_eq!(s.secs, DEFAULT_SECS);
        assert!((s.views[1].look.yaw + FRAC_PI_2).abs() < 1e-4, "270 is -90: east");
    }

    #[test]
    fn bad_views_are_refused() {
        assert!(parse("").is_err());
        assert!(parse("1,2,3,4").is_err());
        assert!(parse("1,2,3,4,5,6").is_err());
        assert!(parse("1,2,x,4,5").is_err());
        assert!(parse("1,2,3,4,95").is_err());
        assert!(parse("1,2,3,4,5@0").is_err());
        assert!(parse("1,2,3,4,5@ten").is_err());
        assert!(parse("1,2,3,4,5,nan").is_err());
    }

    #[test]
    fn yaw_follows_the_sdks_heading() {
        // 0 looks north, 90 west.
        let s = parse("0,0,0,0,0/0,0,0,90,0").unwrap();
        let n = zrox::look_direction(s.views[0].look);
        let w = zrox::look_direction(s.views[1].look);
        assert!(n.y > 0.99 && n.x.abs() < 1e-4);
        assert!(w.x < -0.99 && w.y.abs() < 1e-4);
    }

    #[test]
    fn eight_headings_sweep_in_turn_and_the_last_stays() {
        let s = parse("0,0,8.7,0,-10/0,0,8.7,45,-10/0,0,8.7,90,-10/0,0,8.7,135,-10/0,0,8.7,180,-10/0,0,8.7,225,-10/0,0,8.7,270,-10/0,0,8.7,315,-10@10").unwrap();
        assert_eq!(s.views.len(), 8);
        assert_eq!(view_at(0, 8, 10), 0);
        assert_eq!(view_at(9_999, 8, 10), 0);
        assert_eq!(view_at(10_000, 8, 10), 1);
        assert_eq!(view_at(75_000, 8, 10), 7);
        assert_eq!(view_at(500_000, 8, 10), 7);
        assert_eq!(view_at(5_000, 1, 10), 0);
    }

    #[test]
    fn the_player_is_placed_on_the_ground_or_exactly() {
        assert_eq!(parse_place("-2347.3,-5534.0"), Some(Place::Ground(-2347.3, -5534.0)));
        assert_eq!(parse_place("-2347.3,-5534.0,7"), Some(Place::Exact(Vec3::new(-2347.3, -5534.0, 7.0))));
        assert_eq!(parse_place("1"), None);
        assert_eq!(parse_place("a,b"), None);
    }

    #[test]
    fn a_pulled_landing_is_given_again_until_it_is_kept() {
        // Still above the place while the ground loads (fidstill1 held him 62 m up for a landing).
        assert_eq!(landing(true, false, 0.0, 0, 4_000), Landing::Wait);
        // As the benchmark's run c3cpu12 saw it: drawn off at once, back at the save's place, and a landing that holds.
        assert_eq!(landing(false, false, 228.0, 600, 5_000), Landing::Wait);
        assert_eq!(landing(false, false, 228.0, 1_520, 6_000), Landing::Again);
        assert_eq!(landing(false, false, 5806.0, 1_500, 9_000), Landing::Again);
        assert_eq!(landing(false, false, 152.0, 4_900, 20_000), Landing::Again, "late, but before it counts");
        assert_eq!(landing(false, false, 0.0, 4_900, 25_000), Landing::Wait);
        assert_eq!(landing(false, false, 0.4, 5_000, 25_100), Landing::Kept);
        // The ground did not load: again at once; and an end to it all, but never of a landing that is kept.
        assert_eq!(landing(false, true, 0.0, 0, 16_000), Landing::Again);
        assert_eq!(landing(false, true, 0.0, 0, 120_000), Landing::GiveUp);
        assert_eq!(landing(true, false, 0.0, 0, 120_000), Landing::Wait, "not left in the air");
        assert_eq!(landing(false, false, 0.0, 0, 120_100), Landing::GiveUp, "but where he came down");
        assert_eq!(landing(false, false, 0.0, 5_000, 121_000), Landing::Kept);
    }

    #[test]
    fn a_walk_is_two_exact_points_and_the_seconds_each_way() {
        let w = parse_walk("-2347.3,-5534.0,7.0/-2352.3,-5534.0,7.0@5").unwrap();
        assert_eq!(w.from, Vec3::new(-2347.3, -5534.0, 7.0));
        assert_eq!(w.to, Vec3::new(-2352.3, -5534.0, 7.0));
        assert_eq!(w.leg_ms, 5_000);
        let w = parse_walk(" 1,2,3 ; 4,5,6 @ 2.5 ").unwrap();
        assert_eq!((w.from, w.to, w.leg_ms), (Vec3::new(1.0, 2.0, 3.0), Vec3::new(4.0, 5.0, 6.0), 2_500));
    }

    #[test]
    fn bad_walks_are_refused() {
        assert!(parse_walk("").is_err());
        assert!(parse_walk("1,2,3/4,5,6").is_err(), "no seconds");
        assert!(parse_walk("1,2/4,5@5").is_err(), "z is needed");
        assert!(parse_walk("1,2,3@5").is_err(), "one point");
        assert!(parse_walk("1,2,3/4,5,6/7,8,9@5").is_err(), "three points");
        assert!(parse_walk("1,2,3/4,5,6@0").is_err());
        assert!(parse_walk("1,2,3/4,5,6@-1").is_err());
        assert!(parse_walk("1,2,3/4,5,6@nan").is_err());
        assert!(parse_walk("1,2,x/4,5,6@5").is_err());
        assert!(parse_walk("0,0,0/1000,0,0@1").is_err(), "faster than the SDK takes");
    }

    #[test]
    fn the_walk_goes_to_the_second_point_and_back_linearly() {
        let w = parse_walk("0,0,7/-4,0,7@2").unwrap();
        let near = |a: Vec3, b: Vec3| (a - b).length() < 1e-4;
        let (p, v, leg) = w.at(0);
        assert!(near(p, w.from) && leg == 0);
        assert!(near(v, Vec3::new(-2.0, 0.0, 0.0)), "4 m in 2 s toward -x");
        let (p, _, _) = w.at(1_000);
        assert!(near(p, Vec3::new(-2.0, 0.0, 7.0)), "half way");
        let (p, v, leg) = w.at(2_000);
        assert!(near(p, w.to) && leg == 1 && near(v, Vec3::new(2.0, 0.0, 0.0)), "at 2, turned back");
        let (p, _, _) = w.at(3_000);
        assert!(near(p, Vec3::new(-2.0, 0.0, 7.0)));
        let (p, _, leg) = w.at(4_000);
        assert!(near(p, w.from) && leg == 2, "at 1 again, out again");
        assert_eq!(w.toward(0), w.to);
        assert_eq!(w.toward(1), w.from);
        // z is held exactly throughout.
        assert!((0..8_000).step_by(37).all(|t| w.at(t).0.z == 7.0));
    }

    #[test]
    fn the_player_faces_along_the_walk() {
        let w = parse_walk("0,0,7/-4,0,7@2").unwrap();
        // Out toward -x is west (90 degrees), back is east (-90).
        let out = heading_along(w.at(500).1).unwrap();
        let back = heading_along(w.at(2_500).1).unwrap();
        assert!((out - FRAC_PI_2).abs() < 1e-4);
        assert!((back + FRAC_PI_2).abs() < 1e-4);
        // A walk straight up or a still point turns nobody.
        assert_eq!(heading_along(Vec3::new(0.0, 0.0, 1.0)), None);
        assert_eq!(heading_along(Vec3::ZERO), None);
    }

    #[test]
    fn follow_is_the_gameplay_camera_between_fixed_views() {
        let s = parse("1,2,3,0,0/follow/ FOLLOW /4,5,6,90,-10@60").unwrap();
        assert_eq!(s.views.iter().map(|v| v.follow).collect::<Vec<_>>(), [false, true, true, false]);
        assert_eq!(s.views[3].at, Vec3::new(4.0, 5.0, 6.0));
        assert!(parse("follower").is_err());
    }

    #[test]
    fn the_gait_is_walk_run_or_a_blend_ratio() {
        assert_eq!(parse_gait("walk"), Some(1.0));
        assert_eq!(parse_gait(" Run "), Some(2.0));
        assert_eq!(parse_gait("1.5"), Some(1.5));
        assert_eq!(parse_gait("0"), None);
        assert_eq!(parse_gait("4"), None);
        assert_eq!(parse_gait("stroll"), None);
        assert_eq!(parse_walk("0,0,7/0,-3,7@7.5").unwrap().blend, None, "the held point unless VICTORY_PROBE_GAIT says");
    }

    #[test]
    fn weather_by_name_or_hash() {
        assert_eq!(parse_weather("Clear"), Some(weather::CLEAR));
        assert_eq!(parse_weather("extrasunny"), None);
        assert_eq!(parse_weather("0x614A1F91"), Some(weather::SUNNY));
    }

    #[test]
    fn settling_needs_the_player_still_for_the_whole_time() {
        let mut s = Settle::default();
        let p = Vec3::new(1.0, 2.0, 3.0);
        assert!(!s.still_for(0, p, 5_000));
        assert!(!s.still_for(4_000, p + Vec3::new(0.1, 0.0, 0.0), 5_000));
        assert!(s.still_for(5_000, p, 5_000));
        // A move starts the wait again.
        assert!(!s.still_for(5_100, p + Vec3::new(2.0, 0.0, 0.0), 5_000));
        assert!(!s.still_for(9_000, p + Vec3::new(2.0, 0.0, 0.0), 5_000));
        assert!(s.still_for(10_100, p + Vec3::new(2.0, 0.0, 0.0), 5_000));
    }
}
