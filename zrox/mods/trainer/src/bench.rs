//! The benchmark (`VICTORY_BENCH=<plan>`): the same flight through chosen spots in every run, with
//! no user input reaching the game, so runs can be compared (docs/topics/trainer.md, "Benchmark").
//!
//! Plan: `all` or spots by slug or 1-based number (`downtown,beach`, `1,3`), then optionally
//! `/phases` (`/look,circle`; all by default) and `*passes` (`*2`): `downtown,beach/circle*2`. No
//! ';' (the run scripts split their extra variables there).
//!
//! The world (`VICTORY_BENCH_WORLD`, [`World`]): `real` (the default since 2026-12-06, the user:
//! "like in the real world, traffic, peds etc as when playing") leaves traffic, parked vehicles and
//! people to the game (its own density, put back to the game's 1.0 at the start), clears nothing,
//! and flies the street-level phases by default (settle, look, route); `clean` is the plan before:
//! no traffic or parked vehicles and the people and vehicles near the spot cleared every 2 s, all
//! phases by default. Real runs vary more from run to run (docs/topics/benchmark.md "Real and
//! clean").
//!
//! What is held the same, run to run:
//! - the world: the clock stopped at `VICTORY_BENCH_CLOCK` (default 13:00) on a fixed date, the
//!   weather held at `VICTORY_BENCH_WEATHER` (default clear), traffic and people as [`World`]
//!   says, nobody wanted, the player invincible; put back at the end (clock, date, weather,
//!   densities);
//! - each spot's landing (`spots::Spot`: fixed x, y, z and heading, `Player::teleport_exact`);
//! - the camera: every pose is a function of the spot and the time into the segment only
//!   ([`pose`]), the field of view fixed; the flight height is the spot's own constant;
//! - the order: spots in the plan's order, then the phases, then the passes.
//!
//! The host reads the marks (`bench: start`, `bench: segment`, `bench: end`, `bench: done`) from
//! the trainer's log as they are written and times the frames between them (victory-gpu `bench`).
//! A camera bump (the camera stopped by the map) or frames drawn from elsewhere make a segment
//! differ from the plan: its end mark says so, and comparisons should leave it out.
//!
//! Out of vehicles ([`OutOfVehicles`], `stand.rs`; docs/topics/benchmark-world.md "Out of vehicles"): in
//! either world the vehicles whose body holds the camera's planned point now or in the next
//! [`stand::AHEAD_S`] are removed (at the landing for each phase's start, at each phase's start, at
//! every check of the flight), each logged (`bench: clear ...`); the pose stays the plan's. Each
//! segment's `bench: inside <seq> start= checks= cleared= kept=` line, before its end mark, counts
//! whether the drawn camera was inside a vehicle at the segment's first check and at how many checks.

use alloc::rc::Rc;
use alloc::string::String;
use alloc::vec::Vec;
use core::cell::RefCell;
use core::f32::consts::TAU;

use zrox::query::Hits;
use zrox::{forward, look_rotation, Flow, Game, Mod, Result, Rotation, Vec3, Vehicle};

use crate::{benchcam as freecam, probe::Settle, routes, spots, stand};

/// The phases of a spot, in order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    /// Behind the player just above head height, still: the place streams in, the frame time
    /// settles.
    Settle,
    /// A full turn on the spot just above the player's head.
    Look,
    /// The spot's low route (`routes.rs`: along a highway, a street between towers, the shoreline),
    /// from just above the player's head, at [`ROUTE_SPEED`], looking ahead along it.
    Route,
    /// Straight up from the route's end to the flight height, then out to the circle.
    Climb,
    /// A circle of [`RADIUS_M`] at the flight height, looking at the spot, from (and back to) the
    /// side the route ended on.
    Circle,
    /// [`DASH_M`] straight out from the spot at the flight height: streaming at speed.
    Dash,
}

pub const PHASES: [Phase; 6] = [Phase::Settle, Phase::Look, Phase::Route, Phase::Climb, Phase::Circle, Phase::Dash];
/// The phases a real-world plan flies when it names none: those at street level.
pub const STREET_PHASES: [Phase; 3] = [Phase::Settle, Phase::Look, Phase::Route];

/// What the benchmark does to the world's traffic and people (`VICTORY_BENCH_WORLD`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum World {
    /// As when playing: the game's own traffic, parked vehicles and people (its densities reset to
    /// the game's 1.0), nothing cleared; street-level phases by default.
    Real,
    /// Traffic and parked vehicles off, the people and vehicles near the spot cleared every
    /// [`CLEAR_EVERY_MS`]; all phases by default.
    Clean,
}

impl World {
    pub fn name(self) -> &'static str {
        match self {
            Self::Real => "real",
            Self::Clean => "clean",
        }
    }

    /// The phases a plan that names none flies.
    pub fn default_phases(self) -> &'static [Phase] {
        match self {
            Self::Real => &STREET_PHASES,
            Self::Clean => &PHASES,
        }
    }

    /// Whether the people and vehicles near the spot are cleared.
    pub fn clears(self) -> bool {
        self == Self::Clean
    }
}

/// `VICTORY_BENCH_WORLD`: `clean`, else (unset, `real`, anything else) real.
pub fn parse_world(text: Option<&str>) -> World {
    match text.map(str::trim) {
        Some(w) if w.eq_ignore_ascii_case("clean") => World::Clean,
        _ => World::Real,
    }
}

impl Phase {
    pub fn name(self) -> &'static str {
        match self {
            Self::Settle => "settle",
            Self::Look => "look",
            Self::Route => "route",
            Self::Climb => "climb",
            Self::Circle => "circle",
            Self::Dash => "dash",
        }
    }

    /// How long it lasts at spot `s`, s (the route's time is the part flown at [`ROUTE_SPEED`]).
    /// A stop lasts 90 s at most (the user, 2026-12-04: a stop 1-1.5 min, to shorten the whole
    /// benchmark; it was 2.5-3 min with settle 8, look 12, route up to 59, climb 16, circle 45 and
    /// dash 15 s).
    pub fn secs(self, s: &spots::Spot) -> f32 {
        match self {
            Self::Settle => 5.0,
            Self::Look => 10.0,
            Self::Route => routes::route_for(s.slug).map_or(0.0, |r| route_flown(r.points) / ROUTE_SPEED),
            Self::Climb => 12.0,
            Self::Circle => 28.0,
            Self::Dash => 10.0,
        }
    }
}

/// How fast the camera flies a route, m/s (a car's speed in town) ...
pub const ROUTE_SPEED: f32 = 20.0;
/// ... for this long at most, s: the routes' first 500 m (they are 374-879 m).
pub const ROUTE_MOST_S: f32 = 25.0;

/// How much of a route is flown, m: its first [`ROUTE_MOST_S`] at [`ROUTE_SPEED`].
pub fn route_flown(points: &[[f32; 3]]) -> f32 {
    route_length(points).min(ROUTE_MOST_S * ROUTE_SPEED)
}
/// The route camera looks at the point this far ahead along the route, m.
const ROUTE_AHEAD_M: f32 = 30.0;
/// ... and this far down, radians.
const ROUTE_PITCH: f32 = -0.08;

/// A polyline's length, m.
pub fn route_length(points: &[[f32; 3]]) -> f32 {
    points.windows(2).map(|w| (v3(w[1]) - v3(w[0])).length()).sum()
}

fn v3(p: [f32; 3]) -> Vec3 {
    Vec3::new(p[0], p[1], p[2])
}

/// The point `d` metres along a polyline (held at its ends).
pub fn along(points: &[[f32; 3]], d: f32) -> Vec3 {
    let mut left = d.max(0.0);
    for w in points.windows(2) {
        let (a, b) = (v3(w[0]), v3(w[1]));
        let len = (b - a).length();
        if left <= len && len > 0.0 {
            return a + (b - a) * (left / len);
        }
        left -= len;
    }
    points.last().map_or(Vec3::ZERO, |&p| v3(p))
}

/// The route camera's pose `d` metres along a route: on it, looking at the point
/// [`ROUTE_AHEAD_M`] further on (along the last stretch at its end), turned by `look_side`.
pub fn route_pose(points: &[[f32; 3]], look_side: f32, d: f32) -> (Vec3, Rotation) {
    let total = route_length(points);
    let at = along(points, d);
    let ahead = if d + ROUTE_AHEAD_M <= total {
        along(points, d + ROUTE_AHEAD_M) - at
    } else {
        // Past the end: the last stretch's direction.
        let n = points.len();
        if n >= 2 { v3(points[n - 1]) - v3(points[n - 2]) } else { Vec3::new(0.0, 1.0, 0.0) }
    };
    let yaw = if Vec3::new(ahead.x, ahead.y, 0.0).length() > 1e-3 { zrox::heading_of(ahead) } else { 0.0 };
    (at, Rotation { pitch: ROUTE_PITCH, roll: 0.0, yaw: zrox::wrap_angle(yaw + look_side) })
}

/// Where the low part of the flight ends at spot `s`: the route's last point, or the look's point
/// without a route.
fn low_end(s: &spots::Spot) -> Vec3 {
    match routes::route_for(s.slug) {
        Some(r) if !r.points.is_empty() => along(r.points, route_flown(r.points)),
        _ => {
            let g = ground(s);
            Vec3::new(g.x, g.y, g.z + LOOK_UP_M)
        }
    }
}

/// The circle's radius around the spot, m. Run benchs1 flew 120 m at 300 m up: the camera looked
/// nearly straight down (68 degrees) and every frame was roofs. At 400 m it looks down 37 degrees
/// from 300 m (downtown) and 21 from 150 m, with the skyline and the horizon in view. 300 m since
/// the circle lasts 28 s (67 m/s; 400 m would be 90 m/s): 45 degrees down from 300 m, 27 from
/// 150 m.
pub const RADIUS_M: f32 = 300.0;
/// How far the dash flies, m (70 m/s in its 10 s, as the circle).
pub const DASH_M: f32 = 700.0;
/// The camera's field of view, degrees.
pub const FOV: f32 = 50.0;
/// The look phase's height over the ground, m: just above the player's head (the ped's root is
/// about 1 m up, the head about 1.7 m), where the route starts.
const LOOK_UP_M: f32 = 2.0;
/// The settle view: this far behind the player, at the same height, m.
const SETTLE_BACK_M: f32 = 4.0;
const SETTLE_UP_M: f32 = 2.0;
/// The benchmark starts once the host says so (`VICTORY_BENCH_GO`: in play, and no pipeline
/// building for 2 s; victory-gpu `benchrun`) with the player still [`STILL_MS`]; without the
/// host's word, this long after the trainer's start (the user, 2026-12-04: start as soon as we are
/// in the game and no pipelines are being built; it waited a fixed 60 s and held the world 30 s).
/// The game is not done placing the player for a while after the load and after the setup (runs
/// benchs2-5: the first landing undone for 10-20 s, the player drawn back to the save's house):
/// the landing's own check ([`LANDING_KEPT_MS`]) deals with that, not a wait.
const START_MOST_MS: u64 = 180_000;
/// After the world is held (date, clock, weather, traffic), this long before the first teleport.
/// (Was 30 s: runs benchs5-6 held the player at 0.0 m all that time, and the first landing came
/// undone after it all the same.)
const HELD_WAIT_MS: u64 = 2_000;
/// While waiting: a move of the player further than this is logged, m.
const HELD_MOVE_M: f32 = 2.0;
const STILL_MS: u64 = 1_000;
/// The longest wait for a spot's ground before going on anyway.
const ARRIVE_MOST_MS: u64 = 20_000;
/// After the landing the player must stay within [`LANDING_KEPT_M`] this long, looked at every
/// call, before the camera goes out (else it lands again). Run benchab1 looked once, 2 s after the
/// landing: the player was there, and was back at the save's house (3769 m off) when the settle
/// began a few seconds later; run benchab2 caught the same pull at that look and landed again.
const LANDING_KEPT_MS: u64 = 5_000;
/// The ambient people and vehicles within this of the player are cleared every so often.
const CLEAR_M: f32 = 500.0;
const CLEAR_EVERY_MS: u64 = 2_000;
/// The camera's pose against what was drawn is checked this often.
const CHECK_EVERY_MS: u64 = 250;
/// Drawn further than this from the path, plus [`OFF_TRAVEL_S`] of its travel, counts as drawn from
/// elsewhere, m. (Each glide runs straight to a point 2 s ahead: on the 400 m circle it cuts inside
/// the arc by a few metres; run benchs4 with a flat 1 m counted 84 of 101 circle checks off, with
/// the drawn camera 0.04 s behind on average, and the route 14 of 120, cutting street corners.)
const OFF_M: f32 = 2.0;
const OFF_TRAVEL_S: f32 = 0.5;
/// The drawn camera may trail the plan along the path by this much time (the frames between the
/// game's step and the picture), s.
const LAG_MOST_S: f32 = 0.75;
/// Each glide runs to a point on the path this far ahead, s ...
const KNOT_S: f32 = 2.5;
/// ... and is followed by the next once it has less than this left (more than the hook's gaps, so
/// it never runs out between calls), s. Until then the game's glide runs untouched: re-aiming at
/// every call (about every 0.45 s, unevenly) restarted it each time, from the plan's pose instead
/// of where the glide had got to (the camera on a chord, the plan on the curve), and the user saw
/// the camera move choppily at good frame rates (runs benchs4-5).
const RENEW_S: f32 = 0.9;
/// The shortest glide, s (it must outlast [`RENEW_S`], or it would be renewed at once) ...
const MIN_GLIDE_S: f32 = 1.2;
/// ... and how far its straight line may run from the path, m.
const CHORD_M: f32 = 1.5;
/// ... plus this much of its travel, s: where the path speeds up or slows down (the climb) a straight
/// glide is a few hundredths of a second ahead or behind it.
const CHORD_LAG_S: f32 = 0.05;
/// ... but in the circle and the dash, 150-300 m up, this, m: a 2 s line cuts 7 m inside the
/// 300 m circle (67 m/s), nothing anyone sees from there. With 1.5 m run benchs6 needed a glide
/// every 0.55 s in the circle (73 and 84 in 45 s); with 8 m run benchab1 32 in 45 s (400 m).
const HIGH_CHORD_M: f32 = 8.0;
/// ... at most [`CHORD_M`] plus this much of the travel, s ...
const HIGH_CHORD_S: f32 = 0.25;
/// The climb counts as high this far over the route's end, m.
const HIGH_OVER_M: f32 = 40.0;

/// One glide: from a pose to a pose, between two times into the phase (s). The game moves the
/// camera linearly between them (graph 0 for position and rotation, `SET_CAM_ACTIVE_WITH_INTERP`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Glide {
    pub from: (Vec3, Rotation),
    pub to: (Vec3, Rotation),
    pub t0: f32,
    pub t1: f32,
}

impl Glide {
    /// Where the glide has the camera at `t` (held at its ends).
    pub fn at(&self, t: f32) -> (Vec3, Rotation) {
        let u = if self.t1 > self.t0 { ((t - self.t0) / (self.t1 - self.t0)).clamp(0.0, 1.0) } else { 1.0 };
        let (a, b) = (self.from.1, self.to.1);
        (
            self.from.0 + (self.to.0 - self.from.0) * u,
            Rotation { pitch: a.pitch + (b.pitch - a.pitch) * u, roll: a.roll + (b.roll - a.roll) * u, yaw: a.yaw + (b.yaw - a.yaw) * u },
        )
    }
}

/// The glide to start at `t` into `phase` at `s`, after `last` (none: the phase's first): from where
/// `last` has the camera at `t` (so the camera never jumps), to the path [`KNOT_S`] on (the phase's
/// end at most), the yaw the short way round. `None` while `last` has more than [`RENEW_S`] left, or
/// already ends at the phase's end.
pub fn next_glide(s: &spots::Spot, phase: Phase, t: f32, last: Option<Glide>) -> Option<Glide> {
    let secs = phase.secs(s);
    if t >= secs {
        return None;
    }
    let from = match last {
        Some(k) if k.t1 >= secs || k.t1 - t >= RENEW_S => return None,
        Some(k) => k.at(t),
        None => pose(s, phase, t),
    };
    // The longest glide (to KNOT_S, at least MIN_GLIDE_S) whose straight line stays within CHORD_M
    // of the path at each moment: where the path turns sharply (the climb's top, a street corner)
    // the glides are shorter.
    let low = low_end(s).z;
    let fits = |t1: f32| {
        let p1 = pose(s, phase, t1).0;
        (1..10).all(|q| {
            let u = q as f32 / 10.0;
            let on_chord = from.0 + (p1 - from.0) * u;
            let tu = t + (t1 - t) * u;
            let on_path = pose(s, phase, tu).0;
            // High up (the circle, the dash, the climb once HIGH_OVER_M over the route's end) the
            // looser line: the 12 s climb bends from straight up to level, and at 1.5 m it needed a
            // glide every 0.75 s.
            let high = matches!(phase, Phase::Circle | Phase::Dash) || (phase == Phase::Climb && on_path.z - low > HIGH_OVER_M);
            // (Never more than a quarter second of travel: where the climb slows at its top, 8 m
            // would read as off the plan, 2 m plus half a second's travel.)
            let speed = path_speed(s, phase, tu);
            let most = if high { HIGH_CHORD_M.min(CHORD_M + speed * HIGH_CHORD_S) } else { CHORD_M + speed * CHORD_LAG_S };
            (on_chord - on_path).length() <= most
        })
    };
    let mut t1 = (t + KNOT_S).min(secs);
    while t1 - 0.1 >= t + MIN_GLIDE_S && !fits(t1) {
        t1 -= 0.1;
    }
    let (p, r) = pose(s, phase, t1);
    let r = Rotation { yaw: from.1.yaw + zrox::wrap_angle(r.yaw - from.1.yaw), ..r };
    Some(Glide { from, to: (p, r), t0: t, t1 })
}
/// The player counts as where the landing put them within this, m ...
const LANDING_KEPT_M: f32 = 2.0;
/// ... else lands again, at most this many times (1-6 s each). The first landing of a run, from
/// the save's house, comes undone: the player is drawn back to the house, and landings in that
/// time are undone too, the interior 0 throughout. How long depends on how soon after the load the
/// benchmark starts: 10-16 s with a 90 s start (runs benchs5-6), about 48 s with the host's go
/// 3 s after play began (runs benchab3-4: 15 and 13 tries).
/// Later landings hold at once.
const LANDING_TRIES: u32 = 40;
/// The longest wait for the game to draw from the camera once it is out, ms.
const DRAWN_WAIT_MS: u64 = 3_000;

/// How fast the planned camera moves `t` s into `phase` at `s`, m/s.
pub fn path_speed(s: &spots::Spot, phase: Phase, t: f32) -> f32 {
    (pose(s, phase, t + 0.1).0 - pose(s, phase, t).0).length() * 10.0
}

/// How far back along the path (s; negative: ahead) the point on the path nearest `drawn` lies
/// from `t`, searched 2 s either side in 20 ms steps, then to 1 ms round the best.
pub fn lag_along(s: &spots::Spot, phase: Phase, t: f32, drawn: Vec3) -> f32 {
    let mut best = (f32::INFINITY, 0.0);
    for k in -100..=100 {
        let back = k as f32 * 0.02;
        let d = (pose(s, phase, t - back).0 - drawn).length();
        if d < best.0 {
            best = (d, back);
        }
    }
    let coarse = best.1;
    for k in -20..=20 {
        let back = coarse + k as f32 * 0.001;
        let d = (pose(s, phase, t - back).0 - drawn).length();
        if d < best.0 {
            best = (d, back);
        }
    }
    best.1
}

/// What to run.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Plan {
    /// Indexes into `spots::SPOTS`, in order.
    pub spots: Vec<usize>,
    pub phases: Vec<Phase>,
    pub passes: u32,
}

impl Plan {
    /// The plan's length in seconds without the travel between spots.
    pub fn flight_secs(&self) -> f32 {
        self.passes as f32 * self.spots.iter().map(|&k| self.phases.iter().map(|p| p.secs(&spots::SPOTS[k])).sum::<f32>()).sum::<f32>()
    }
}

/// Reads a plan (see the module's doc) as the clean world's (all phases when it names none). The
/// error names what was wrong.
pub fn parse(text: &str) -> core::result::Result<Plan, String> {
    parse_in(text, World::Clean)
}

/// Reads a plan for `world`: a plan that names no phases flies [`World::default_phases`]
/// (`/all`: every phase).
pub fn parse_in(text: &str, world: World) -> core::result::Result<Plan, String> {
    let t = text.trim();
    let (rest, passes) = match t.rsplit_once('*') {
        Some((r, n)) => (r, n.trim().parse::<u32>().ok().filter(|n| (1..=20).contains(n)).ok_or_else(|| alloc::format!("passes '{n}': 1 to 20"))?),
        None => (t, 1),
    };
    let (which, phases) = match rest.split_once('/') {
        Some((w, p)) => (w, Some(p)),
        None => (rest, None),
    };
    let which = which.trim();
    let spots: Vec<usize> = if which.is_empty() || which.eq_ignore_ascii_case("all") {
        (0..spots::SPOTS.len()).collect()
    } else {
        let mut out = Vec::new();
        for w in which.split(',').map(str::trim).filter(|w| !w.is_empty()) {
            let k = match w.parse::<usize>() {
                Ok(n) if (1..=spots::SPOTS.len()).contains(&n) => n - 1,
                Ok(n) => return Err(alloc::format!("spot {n}: 1 to {}", spots::SPOTS.len())),
                Err(_) => spots::SPOTS.iter().position(|s| s.slug.eq_ignore_ascii_case(w)).ok_or_else(|| alloc::format!("no spot '{w}'"))?,
            };
            out.push(k);
        }
        out
    };
    let phases: Vec<Phase> = match phases.map(str::trim) {
        None | Some("") => world.default_phases().to_vec(),
        Some(p) if p.eq_ignore_ascii_case("all") => PHASES.to_vec(),
        Some(p) => {
            let mut out = Vec::new();
            for w in p.split(',').map(str::trim).filter(|w| !w.is_empty()) {
                out.push(*PHASES.iter().find(|ph| ph.name().eq_ignore_ascii_case(w)).ok_or_else(|| alloc::format!("no phase '{w}'"))?);
            }
            // Always in the flight's own order: a pose follows on from the one before.
            out.sort_by_key(|ph| PHASES.iter().position(|q| q == ph));
            out.dedup();
            out
        }
    };
    if spots.is_empty() || phases.is_empty() {
        return Err("nothing to run".into());
    }
    Ok(Plan { spots, phases, passes })
}

/// The ground under a spot's landing (the landing is the ped's root, about 1 m up).
pub fn ground(s: &spots::Spot) -> Vec3 {
    Vec3::new(s.x, s.y, s.z - 1.0)
}

/// The heading from the spot towards where the route ended (the spot's own heading without a
/// route, or with one that ends on the spot): the circle starts and ends there, and the dash
/// flies out that way, so the climb flies no long way sideways.
fn circle_angle(s: &spots::Spot) -> f32 {
    let g = ground(s);
    let low = low_end(s);
    let d = Vec3::new(low.x - g.x, low.y - g.y, 0.0);
    if d.length() > 1.0 { zrox::heading_of(d) } else { s.heading }
}

/// Where the circle starts and ends (and the dash starts): towards the route's end at the flight
/// height.
fn circle_start(s: &spots::Spot) -> Vec3 {
    let g = ground(s);
    let f = forward(circle_angle(s));
    Vec3::new(g.x + f.x * RADIUS_M, g.y + f.y * RADIUS_M, s.fly)
}

fn smooth(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// The camera's pose `t` seconds into `phase` at spot `s`: a function of these alone, so every run
/// flies the same path.
pub fn pose(s: &spots::Spot, phase: Phase, t: f32) -> (Vec3, Rotation) {
    let g = ground(s);
    let secs = phase.secs(s);
    let u = if secs > 0.0 { (t / secs).clamp(0.0, 1.0) } else { 1.0 };
    let look_spot = |from: Vec3| look_rotation(from, Vec3::new(g.x, g.y, g.z + 1.0));
    match phase {
        Phase::Settle => {
            let f = forward(s.heading);
            let at = Vec3::new(g.x - f.x * SETTLE_BACK_M, g.y - f.y * SETTLE_BACK_M, g.z + SETTLE_UP_M);
            (at, look_spot(at))
        }
        Phase::Look => (
            Vec3::new(g.x, g.y, g.z + LOOK_UP_M),
            Rotation { pitch: -0.1, roll: 0.0, yaw: zrox::wrap_angle(s.heading + TAU * u) },
        ),
        Phase::Route => match routes::route_for(s.slug) {
            Some(r) => route_pose(r.points, r.look_side, ROUTE_SPEED * t),
            None => (Vec3::new(g.x, g.y, g.z + LOOK_UP_M), Rotation { pitch: ROUTE_PITCH, roll: 0.0, yaw: s.heading }),
        },
        Phase::Climb => {
            // One curve, no corner (a quadratic Bézier with its control point straight over the
            // route's end): it leaves straight up and arrives level, rising far faster than it
            // moves out (a third of the way: half the height, a tenth of the way out). The two
            // straight halves it replaces met at a right angle, which no straight glide follows.
            let low = low_end(s);
            let top = Vec3::new(low.x, low.y, s.fly);
            let c = circle_start(s);
            let b = smooth(u);
            let at = low * ((1.0 - b) * (1.0 - b)) + top * (2.0 * b * (1.0 - b)) + c * (b * b);
            // Looking as the route ended while rising, then turning down towards the spot.
            let ahead = match routes::route_for(s.slug) {
                Some(r) => {
                    let end = route_pose(r.points, r.look_side, route_flown(r.points)).1;
                    Rotation { pitch: 0.0, roll: 0.0, yaw: end.yaw }
                }
                None => Rotation { pitch: 0.0, roll: 0.0, yaw: s.heading },
            };
            let down = look_spot(c);
            let w = smooth(u * 2.0 - 1.0);
            let r = Rotation { pitch: ahead.pitch + (down.pitch - ahead.pitch) * w, roll: 0.0, yaw: zrox::wrap_angle(ahead.yaw + zrox::wrap_angle(down.yaw - ahead.yaw) * w) };
            (at, r)
        }
        Phase::Circle => {
            let f = forward(circle_angle(s) + TAU * u);
            let at = Vec3::new(g.x + f.x * RADIUS_M, g.y + f.y * RADIUS_M, s.fly);
            (at, look_spot(at))
        }
        Phase::Dash => {
            let c = circle_start(s);
            let h = circle_angle(s);
            let f = forward(h);
            (Vec3::new(c.x + f.x * DASH_M * u, c.y + f.y * DASH_M * u, s.fly), Rotation { pitch: -0.15, roll: 0.0, yaw: h })
        }
    }
}

/// Points along a spot's high flight (the circle and the dash), to check against the height map.
pub fn high_path(s: &spots::Spot) -> Vec<Vec3> {
    let mut out = Vec::new();
    for k in 0..48 {
        out.push(pose(s, Phase::Circle, Phase::Circle.secs(s) * k as f32 / 48.0).0);
    }
    for k in 0..=30 {
        out.push(pose(s, Phase::Dash, Phase::Dash.secs(s) * k as f32 / 30.0).0);
    }
    out
}

/// The clock the benchmark holds: `VICTORY_BENCH_CLOCK=HH:MM`, default 13:00.
pub fn parse_clock(text: Option<&str>) -> (u32, u32) {
    text.and_then(|t| {
        let (h, m) = t.trim().split_once(':')?;
        let (h, m) = (h.trim().parse::<u32>().ok()?, m.trim().parse::<u32>().ok()?);
        (h < 24 && m < 60).then_some((h, m))
    })
    .unwrap_or((13, 0))
}

/// The date the benchmark holds (the sun's path depends on it).
const DATE: zrox::world::Date = zrox::world::Date { day: 15, month: 6, year: 2026 };

/// What the benchmark changed, to put back.
struct Before {
    clock: (u32, u32),
    date: zrox::world::Date,
    frozen: bool,
}

enum Stage {
    Waiting(Settle),
    /// The world held; waiting [`HELD_WAIT_MS`] before the first teleport, watching the player.
    Held { since: u64, home: Vec3, last: u64, far: f32 },
    /// Going to the `n`th stop of the run (pass and spot from it).
    Arrive { n: usize, since: u64, landed: u64, seq: u32, tries: u32, out: u64 },
    /// A phase of the `n`th stop.
    Flight { n: usize, i: usize, game0: u32, seq: u32, checked: u64, cleared: u64, off: u32, checks: u32, far: f32, lag_sum: f32, lag_max: f32, gl: Option<Glide>, glides: u32, rested: u32, bumped: bool },
    Done,
}

struct Bench {
    plan: Plan,
    text: String,
    free: freecam::Shared,
    started: u64,
    stage: Stage,
    before: Option<Before>,
    seq: u32,
    world: World,
    keep: OutOfVehicles,
}

/// A vehicle measured at this stop: its pool place (address, slot), its reach and how many of the
/// [`stand::PROBES`] hit it.
struct Measured {
    addr: usize,
    slot: u32,
    reach: stand::Reach,
    hits: u32,
}

/// Keeps the camera out of vehicles (`stand.rs`): the vehicles measured at this stop, those
/// removed, and this segment's counts.
#[derive(Default)]
struct OutOfVehicles {
    measured: Vec<Measured>,
    /// Removed at this stop: (address, slot, when, ms). The game removes a vehicle a little after it
    /// is asked; one still in the pool [`REMOVE_TAKES_MS`] later counts again for [`Self::holds`].
    removed: Vec<(usize, u32, u64)>,
    /// This segment: vehicles that would hold the camera and could not be removed (each once).
    refused: Vec<(usize, u32)>,
    /// This segment: vehicles removed, and how far each one's origin was from the camera's point
    /// it would have held, m.
    cleared: Vec<f32>,
    /// This segment: the drawn camera inside a vehicle at the first check (`None` before it), and at
    /// how many checks.
    start: Option<bool>,
    inside: u32,
    /// This segment's `bench: clear` lines (at most [`CLEAR_LINES`]).
    said: u32,
}

/// `bench: clear` lines a segment at most (the counts are complete).
const CLEAR_LINES: u32 = 12;
/// A removed vehicle should be gone from the pool this long after, ms.
const REMOVE_TAKES_MS: u64 = 1_000;

impl OutOfVehicles {
    /// A new stop: the vehicles there are measured afresh.
    fn new_stop(&mut self) {
        self.measured.clear();
        self.removed.clear();
    }

    /// A new segment: its counts from zero.
    fn new_segment(&mut self) {
        self.refused.clear();
        self.cleared.clear();
        self.start = None;
        self.inside = 0;
        self.said = 0;
    }

    /// How far vehicle `v`'s body reaches from `o` along `axis` (unit), from the title's line probe:
    /// from [`stand::PROBE_M`] out towards `o`, the first hit on `v` (another vehicle in the way:
    /// again from just past it, a few times). `None`: no hit on `v`.
    fn reach_along(g: &Game<'_>, v: &Vehicle<'_>, o: Vec3, axis: Vec3) -> Option<f32> {
        let mut from = o + axis * stand::PROBE_M;
        for _ in 0..3 {
            let hit = g.raycast(from, o, Hits::VEHICLES, None).ok()??;
            let d = (hit.position - o).dot(axis);
            if hit.entity.is_some_and(|e| e.address() == v.address() && e.slot() == v.slot()) {
                return Some(d);
            }
            if d <= 0.4 {
                return None;
            }
            from = o + axis * (d - 0.3);
        }
        None
    }

    /// Measures vehicle `v` (axes `[right, forward, up]`, origin `c`) with [`stand::PROBES`] probes.
    fn measure(g: &Game<'_>, v: &Vehicle<'_>, c: Vec3, [right, fwd, up]: [Vec3; 3]) -> (stand::Reach, u32) {
        let along = |axis: Vec3| -> Vec<Option<f32>> { stand::PROBE_HEIGHTS.iter().map(|&h| Self::reach_along(g, v, c + up * h, axis)).collect() };
        let (front, back, r, l) = (along(fwd), along(-fwd), along(right), along(-right));
        // The tops over points along its length (shares of the measured front and back, 1 m at least).
        let far = |hits: &[Option<f32>], default: f32| hits.iter().flatten().fold(default, |a, &d| if d > 0.0 && d < stand::PROBE_M { a.max(d) } else { a });
        let (f, b) = (far(&front, 0.0).max(1.0), far(&back, 0.0).max(1.0));
        let top: Vec<Option<f32>> = stand::TOP_AT.iter().map(|&s| Self::reach_along(g, v, c + fwd * (if s >= 0.0 { s * f } else { s * b }), up)).collect();
        stand::Reach::from_hits(&front, &back, &r, &l, &top)
    }

    /// The vehicles that come near `points` (`(s from now, point)`), with their boxes and how many
    /// probes measured them (not the player's own, nor one removed: with `stale`, one removed over
    /// [`REMOVE_TAKES_MS`] ago and still there is listed).
    fn boxes_near<'g>(&mut self, g: &'g Game<'_>, points: &[(f32, Vec3)], stale: bool) -> Vec<(Vehicle<'g>, stand::VehBox, u32)> {
        let mine = g.player().ok().and_then(|p| p.vehicle().ok().flatten().map(|v| (v.address(), v.slot())));
        let now = g.now_ms();
        let mut out = Vec::new();
        for v in g.vehicles() {
            let key = (v.address(), v.slot());
            if Some(key) == mine {
                continue;
            }
            if let Some(&(_, _, when)) = self.removed.iter().find(|r| (r.0, r.1) == key) {
                if !stale || now.saturating_sub(when) < REMOVE_TAKES_MS {
                    continue;
                }
            }
            let (Ok(origin), Ok(axes)) = (v.position(), v.basis()) else { continue };
            if !origin.is_finite() || !axes.iter().all(|a| a.is_finite()) {
                continue;
            }
            // Parked (or no physics): still.
            let velocity = v.velocity().ok().filter(|u| u.is_finite() && u.length() > 0.3).unwrap_or(Vec3::ZERO);
            if !stand::near(origin, velocity, points) {
                continue;
            }
            let (reach, hits) = match self.measured.iter().find(|m| (m.addr, m.slot) == key) {
                Some(m) => (m.reach, m.hits),
                None => {
                    let (reach, hits) = Self::measure(g, &v, origin, axes);
                    self.measured.push(Measured { addr: key.0, slot: key.1, reach, hits });
                    (reach, hits)
                }
            };
            out.push((v, stand::VehBox { origin, right: axes[0], forward: axes[1], up: axes[2], reach, velocity }, hits));
        }
        out
    }

    /// Removes the vehicles whose body holds one of `points` within [`stand::CLEAR_MARGIN_M`], each
    /// logged (segment `seq`, `phase`, `t` s into it).
    fn sweep(&mut self, g: &Game<'_>, seq: u32, phase: &str, t: f32, points: &[(f32, Vec3)]) {
        for (v, b, hits) in self.boxes_near(g, points, false) {
            let Some(i) = stand::first_inside(&b, points, stand::CLEAR_MARGIN_M) else { continue };
            let key = (v.address(), v.slot());
            if self.refused.contains(&key) {
                continue;
            }
            let (dt, p) = points[i];
            let dist = (b.origin_at(dt) - p).length();
            let model = v.model().map_or_else(|_| String::from("?"), |m| alloc::format!("{m}"));
            let speed = b.velocity.length();
            let removed = v.entity().delete().is_ok();
            if removed {
                self.removed.push((key.0, key.1, g.now_ms()));
                self.cleared.push(dist);
            } else {
                self.refused.push(key);
            }
            if self.said < CLEAR_LINES {
                self.said += 1;
                let (l, w, h) = b.size();
                zrox::log!(
                    "bench: clear {seq} {phase} t={t:.2} vehicle {model} {} at {}: its origin {dist:.1} m from the camera's point {} {dt:.1} s on, box {l:.1}x{w:.1}x{h:.1} m (probes hit {hits}/{}): {}",
                    if speed > 0.0 { alloc::format!("moving {speed:.1} m/s") } else { String::from("parked") },
                    at(b.origin),
                    at(p),
                    stand::PROBES,
                    if removed { "removed" } else { "kept (a mission or the player needs it)" }
                );
            }
        }
    }

    /// Whether `p` (the drawn camera) is inside a vehicle's box (not one just removed; one removed
    /// that is still there a second later counts).
    fn holds(&mut self, g: &Game<'_>, p: Vec3) -> bool {
        let pts = [(0.0, p)];
        self.boxes_near(g, &pts, true).iter().any(|(_, b, _)| b.contains(p, 0.0, stand::INSIDE_MARGIN_M))
    }

    /// A check of the flight: the drawn camera counted (inside a vehicle or not; the segment's first
    /// check also as its start), then the path ahead swept.
    fn check(&mut self, g: &Game<'_>, seq: u32, phase: &str, t: f32, drawn: Vec3, ahead: &[(f32, Vec3)]) {
        let inside = drawn.is_finite() && self.holds(g, drawn);
        if self.start.is_none() {
            self.start = Some(inside);
        }
        self.inside += u32::from(inside);
        self.sweep(g, seq, phase, t, ahead);
    }

    /// The segment's line, before its end mark: `bench: inside <seq> start=<0|1|-> checks=<k>/<n>
    /// cleared=<c> kept=<r> cleared_at_m=<d,..|->` (travel: no start or checks).
    fn line(&self, seq: u32, checks: Option<u32>) {
        let dists = if self.cleared.is_empty() { String::from("-") } else { self.cleared.iter().map(|d| alloc::format!("{d:.1}")).collect::<Vec<_>>().join(",") };
        zrox::log!(
            "bench: inside {seq} start={} checks={} cleared={} kept={} cleared_at_m={dists}",
            match (checks, self.start) {
                (None, _) | (_, None) => "-",
                (_, Some(true)) => "1",
                (_, Some(false)) => "0",
            },
            checks.map_or_else(|| String::from("-"), |n| alloc::format!("{}/{n}", self.inside)),
            self.cleared.len(),
            self.refused.len()
        );
    }
}

/// The plan's phases' first [`stand::AHEAD_S`] at spot `s`: where the camera stands or starts.
fn stand_points(s: &spots::Spot, phases: &[Phase]) -> Vec<(f32, Vec3)> {
    let mut out = Vec::new();
    for &ph in phases {
        out.extend(stand::path_ahead(0.0, ph.secs(s), stand::AHEAD_S, |t| pose(s, ph, t).0).into_iter().map(|(_, p)| (0.0, p)));
    }
    out
}

/// With `VICTORY_BENCH` set (now or later: the host's start screen sets it), runs the benchmark
/// once play has begun. `VICTORY_BENCH_ABORT` (the host sets it on Esc) stops it. CGBJ (the user,
/// 2026-12-06: any number of runs in a row): after a run it waits for the host's next request, a new
/// `VICTORY_BENCH_RUN` (core 3 numbers each run it asks for; one asked for at launch has none).
pub fn register(m: &mut Mod, free: freecam::Shared) {
    m.on_start(move |g| {
        let started = g.now_ms();
        let free = free.clone();
        // The host's auto-start presses A until it reads this (the start screen and load are over).
        // (Also for the host's plain auto-start, VICTORY_AUTOSTART=1: it presses A until it reads
        // this, and without it pressed on into play for 150 s.)
        let mut said_in_play = zrox::host::env_var("VICTORY_BENCH").is_some_and(|t| !t.trim().is_empty())
            || zrox::host::env_var("VICTORY_AUTOSTART").is_some_and(|t| t.trim() == "1");
        if said_in_play {
            zrox::log!("bench: in play");
        }
        let bench: Rc<RefCell<Option<Bench>>> = Rc::new(RefCell::new(None));
        let mut said_bad = false;
        // The run flying now, and the one that ended (by the host's run number).
        let mut flying: Option<String> = None;
        let mut ended: Option<Option<String>> = None;
        g.every(1, move |g| {
            let mut b = bench.borrow_mut();
            if b.is_none() {
                // Not asked for yet: look again (cheaply, a few times a second).
                let Some(text) = zrox::host::env_var("VICTORY_BENCH").filter(|t| !t.trim().is_empty()) else { return Ok(Flow::Continue) };
                let run = zrox::host::env_var("VICTORY_BENCH_RUN").map(|r| String::from(r.trim()));
                if ended.as_ref() == Some(&run) {
                    // The run that ended: the host has not asked for another yet.
                    return Ok(Flow::Continue);
                }
                // Asked for in play (the host's menu, core 3's F10 "Run benchmark"): the host
                // gives its go once it reads that the trainer is in play.
                if !said_in_play {
                    said_in_play = true;
                    zrox::log!("bench: in play");
                }
                let world = parse_world(zrox::host::env_var("VICTORY_BENCH_WORLD").as_deref());
                match parse_in(&text, world) {
                    Ok(plan) => {
                        // (The start's wait counts from here: asked for later than the trainer's start.)
                        let started = started.max(g.now_ms());
                        if ended.is_some() {
                            zrox::log!("bench: another run ({})", run.as_deref().unwrap_or("-"));
                        }
                        flying = run;
                        said_bad = false;
                        *b = Some(Bench { plan, text, free: free.clone(), started, stage: Stage::Waiting(Settle::default()), before: None, seq: 0, world, keep: OutOfVehicles::default() });
                    }
                    Err(e) => {
                        if !said_bad {
                            said_bad = true;
                            zrox::log!("bench: aborted the plan '{text}' is not one: {e}");
                        }
                        return Ok(Flow::Continue);
                    }
                }
            }
            let bench = b.as_mut().expect("set above");
            if let Err(e) = bench.step(g) {
                static SAID: core::sync::atomic::AtomicU32 = core::sync::atomic::AtomicU32::new(0);
                if SAID.fetch_add(1, core::sync::atomic::Ordering::Relaxed) < 8 {
                    zrox::log!("bench: note {e}");
                }
            }
            if matches!(bench.stage, Stage::Done) {
                ended = Some(flying.take());
                *b = None;
            }
            Ok(Flow::Continue)
        });
        Ok(())
    });
}

fn at(v: Vec3) -> String {
    alloc::format!("({:.1}, {:.1}, {:.1})", v.x, v.y, v.z)
}

/// The plan's `n`th stop: (pass, spot index); `None` past the end.
pub fn stop_of(plan: &Plan, n: usize) -> Option<(u32, usize)> {
    let per = plan.spots.len();
    let pass = n / per;
    (pass < plan.passes as usize).then(|| (pass as u32 + 1, plan.spots[n % per]))
}

impl Bench {
    fn step(&mut self, g: &Game<'_>) -> Result<()> {
        let now = g.now_ms();
        // (Also while waiting for the start, since core 3's settings menu can stop a run there; the
        // world is given back only if the setup took it.)
        if !matches!(self.stage, Stage::Done) && zrox::host::env_var("VICTORY_BENCH_ABORT").is_some_and(|v| !v.trim().is_empty() && v.trim() != "0") {
            self.finish(g, "aborted by the host (Esc)");
            return Ok(());
        }
        match &mut self.stage {
            Stage::Waiting(settle) => {
                let pos = g.player()?.position()?;
                let go = zrox::host::env_var("VICTORY_BENCH_GO").is_some_and(|v| !v.trim().is_empty() && v.trim() != "0");
                let waited = now.saturating_sub(self.started);
                if !(go || waited >= START_MOST_MS) || !pos.is_finite() || !settle.still_for(now, pos, STILL_MS) {
                    return Ok(());
                }
                zrox::log!(
                    "bench: starting {:.1} s after the trainer's start: {}",
                    waited as f32 / 1000.0,
                    if go { "the host's go (in play, no pipeline building)" } else { "no go from the host in time" }
                );
                self.setup(g)?;
                self.stage = Stage::Held { since: now, home: pos, last: now, far: 0.0 };
            }
            Stage::Held { since, home, last, far } => {
                // The measurement: does the player move while the world settles after the setup?
                let pos = g.player()?.position()?;
                let d = if pos.is_finite() { (pos - *home).length() } else { 0.0 };
                if d > *far + HELD_MOVE_M || (now.saturating_sub(*last) >= 5_000 && d > HELD_MOVE_M) {
                    zrox::log!("bench: held {:.1} s: the player is {d:.1} m from where the setup found them, at {}", now.saturating_sub(*since) as f32 / 1000.0, at(pos));
                    *last = now;
                }
                *far = far.max(d);
                if now.saturating_sub(*since) < HELD_WAIT_MS {
                    return Ok(());
                }
                zrox::log!("bench: held {} s; the player went at most {:.1} m from where the setup found them, now at {}", HELD_WAIT_MS / 1000, *far, at(pos));
                self.stage = Stage::Arrive { n: 0, since: 0, landed: 0, seq: 0, tries: 0, out: 0 };
            }
            Stage::Arrive { n, since, landed, seq, tries, out } => {
                let n = *n;
                let Some((pass, k)) = stop_of(&self.plan, n) else {
                    self.finish(g, "done");
                    return Ok(());
                };
                let spot = spots::SPOTS[k];
                if *since == 0 {
                    self.seq += 1;
                    *seq = self.seq;
                    *since = now.max(1);
                    self.keep.new_stop();
                    self.keep.new_segment();
                    zrox::log!("bench: segment {} {} {} travel 0", self.seq, pass, spot.slug);
                    crate::benchcam::teleport_to_spot(g, &self.free, &spot)?;
                    return Ok(());
                }
                let pending = g.player()?.teleport_pending();
                if pending && now.saturating_sub(*since) < ARRIVE_MOST_MS {
                    return Ok(());
                }
                if *landed == 0 {
                    *landed = now;
                    if self.world.clears() {
                        let _ = g.clear_area(CLEAR_M);
                    }
                    if pending {
                        zrox::log!("bench: note {} the ground did not load in {} s", spot.slug, ARRIVE_MOST_MS / 1000);
                    }
                    return Ok(());
                }
                let first = self.plan.phases[0];
                let (p, r) = pose(&spot, first, 0.0);
                if *out == 0 {
                    // The player where the landing put them, looked at every call for
                    // LANDING_KEPT_MS: in run benchs1 something moved them 207 m a second after the
                    // landing (the first teleport, 12.7 s of loading), in run benchab1 more than
                    // 2 s after it. Put back the same way, a number of times at most.
                    let player = g.player()?;
                    let me = player.position()?;
                    let interior = player.interior().unwrap_or(-1);
                    let moved = (me - Vec3::new(spot.x, spot.y, spot.z)).length();
                    if moved > LANDING_KEPT_M && *tries < LANDING_TRIES {
                        *tries += 1;
                        // The player's tasks cleared first (runs benchs1-4: only each run's first
                        // landing came undone; run tour1d, whose free camera had been out and
                        // back, clearing them, before its first teleport, held every landing;
                        // in benchs5, cleared from the second try, the fifth landing held: a help
                        // at most, not the cure, which is waiting out the 10-16 s).
                        let cleared = player.clear_tasks().is_ok();
                        zrox::log!(
                            "bench: note {} the player is {moved:.1} m from the landing at {} (interior {interior}); landing again ({} of {}){}",
                            spot.slug,
                            at(me),
                            *tries,
                            LANDING_TRIES,
                            if cleared { ", the player's tasks cleared first" } else { "" }
                        );
                        crate::benchcam::teleport_to_spot(g, &self.free, &spot)?;
                        *since = now.max(1);
                        *landed = 0;
                        return Ok(());
                    }
                    if now.saturating_sub(*landed) < LANDING_KEPT_MS {
                        return Ok(());
                    }
                    // No vehicle where the camera will stand or start (runs c3bench4 and 7: the
                    // camera inside a parked truck, van or RV at three spots).
                    let stands = stand_points(&spot, &self.plan.phases);
                    self.keep.sweep(g, *seq, "travel", 0.0, &stands);
                    // The camera out, on the first pose, at the fixed field of view.
                    freecam::detach(g, &self.free)?;
                    let _ = freecam::set_fov(&self.free, FOV);
                    freecam::place(g, &self.free, p, r)?;
                    *out = now.max(1);
                    return Ok(());
                }
                // Until the game draws from it (run benchs1: the first checks of the first segment
                // saw a view 3.7 km away), at most a few seconds.
                let drawn = (g.rendered_camera().position - p).length();
                if drawn > OFF_M && now.saturating_sub(*out) < DRAWN_WAIT_MS {
                    return Ok(());
                }
                let shown_ms = now.saturating_sub(*out);
                let me = g.player()?.position()?;
                let off = (me - Vec3::new(spot.x, spot.y, spot.z)).length();
                let seq = *seq;
                let tries = *tries;
                let _ = freecam::take_bumps(&self.free);
                // The high flight against the game's height map (a check: the path never changes).
                let clear = high_path(&spot).iter().filter_map(|q| g.map_height(q.x, q.y).map(|h| q.z - h)).fold(f32::INFINITY, f32::min);
                // The low route against it too, every 10 m, with where it comes closest (the height
                // map's top includes roofs and canopies: below zero is under a tree or a bridge).
                let (route_clear, route_at) = match routes::route_for(spot.slug) {
                    Some(r) => {
                        let len = route_flown(r.points);
                        (0..=(len / 10.0) as usize)
                            .map(|k| along(r.points, k as f32 * 10.0))
                            .filter_map(|q| g.map_height(q.x, q.y).map(|h| (q.z - h, q)))
                            .fold((f32::INFINITY, Vec3::ZERO), |a, b| if b.0 < a.0 { b } else { a })
                    }
                    None => (f32::INFINITY, Vec3::ZERO),
                };
                self.keep.line(seq, None);
                zrox::log!(
                    "bench: end {} bumps=0 off=0 player={} from_landing={off:.2} landings={} camera_drawn_after_ms={shown_ms} drawn_off={drawn:.2} high_path_clearance={clear:.0} route_clearance={route_clear:.1} at {}",
                    seq,
                    at(me),
                    tries + 1,
                    at(route_at)
                );
                self.begin(g, n, 0, now);
            }
            Stage::Flight { n, i, game0, seq, checked, cleared, off, checks, far, lag_sum, lag_max, gl, glides, rested, bumped } => {
                let (n, i) = (*n, *i);
                let Some((_, k)) = stop_of(&self.plan, n) else { return Ok(()) };
                let spot = spots::SPOTS[k];
                let phase = self.plan.phases[i];
                // Game time, the clock the game's glide moves the camera by (a frame over the
                // game's step ceiling, 250 ms, advances it less than real time; in run benchs2 the
                // two ran within 1 % of each other, so this is not what put the camera off there).
                let t = zrox::commands::game_timer(g).wrapping_sub(*game0) as f32 / 1000.0;
                if t >= phase.secs(&spot) {
                    let bumps = freecam::take_bumps(&self.free).unwrap_or(0);
                    let cam = freecam::position(&self.free).unwrap_or(Vec3::ZERO);
                    let want = pose(&spot, phase, phase.secs(&spot)).0;
                    self.keep.line(*seq, Some(*checks));
                    zrox::log!(
                        "bench: end {} bumps={} off={}/{} far={:.2} lag_s={:.2}/{:.2} glides={} rested={} camera={} planned={} {}",
                        *seq,
                        bumps,
                        *off,
                        *checks,
                        *far,
                        if *checks > 0 { *lag_sum / *checks as f32 } else { 0.0 },
                        *lag_max,
                        *glides,
                        *rested,
                        at(cam),
                        at(want),
                        if bumps == 0 && *off == 0 && *rested == 0 { "as planned" } else { "DIFFERS from the plan" }
                    );
                    if i + 1 < self.plan.phases.len() {
                        self.begin(g, n, i + 1, now);
                    } else {
                        let _ = freecam::reattach(g, &self.free);
                        self.stage = Stage::Arrive { n: n + 1, since: 0, landed: 0, seq: 0, tries: 0, out: 0 };
                    }
                    return Ok(());
                }
                // The game moves the camera every frame along a glide; a new one only when the
                // last is nearly done ([`next_glide`]), starting where the last has the camera (a
                // start at the last drawn frame set it back a frame each time: run benchs2 trailed
                // the plan by a third of a second).
                // The measurement: the hook came later than the glide lasted (the camera stood
                // still meanwhile).
                if gl.is_some_and(|k| t > k.t1) {
                    *rested += 1;
                }
                if let Some(k) = next_glide(&spot, phase, t, *gl) {
                    let hit = freecam::glide_from(g, &self.free, Some(k.from), k.to.0, k.to.1, FOV, ((k.t1 - k.t0) * 1000.0).max(1.0) as u32)?;
                    // Where a glide's line passes through the map (the camera flies on: the path is
                    // fixed), the segment's first time: the route needs mending there (runs
                    // benchab1-4: Key Lento's route, 0.5 s from the dock towards the driveway).
                    if hit == Some(true) && !*bumped {
                        *bumped = true;
                        zrox::log!("bench: bump {} {} at {t:.2} s: the line from {} to {} passes through the map", *seq, phase.name(), at(k.from.0), at(k.to.0));
                    }
                    *gl = Some(k);
                    *glides += 1;
                }
                if self.world.clears() && now.saturating_sub(*cleared) >= CLEAR_EVERY_MS {
                    *cleared = now;
                    let _ = g.clear_area(CLEAR_M);
                }
                if now.saturating_sub(*checked) >= CHECK_EVERY_MS {
                    *checked = now;
                    *checks += 1;
                    // What the game drew (the last frame), against where the plan is now; a frame
                    // behind at the path's speed is allowed.
                    let drawn = g.rendered_camera().position;
                    // Was the drawn camera inside a vehicle? Then nothing in the next stretch of the
                    // path (stand.rs).
                    let ahead = stand::path_ahead(t, phase.secs(&spot), stand::AHEAD_S, |tt| pose(&spot, phase, tt).0);
                    self.keep.check(g, *seq, phase.name(), t, drawn, &ahead);
                    let d = (drawn - pose(&spot, phase, t).0).length();
                    if d.is_finite() {
                        *far = far.max(d);
                    }
                    // How far back along the path (s) the drawn camera is (none while the path
                    // stands still), and how far it is from the path there.
                    let lag = if path_speed(&spot, phase, t) > 0.5 { lag_along(&spot, phase, t, drawn) } else { 0.0 };
                    let aside = (drawn - pose(&spot, phase, t - lag).0).length();
                    // Off: away from the path, or drawn from a pose too old to be the last frames'.
                    // (Run benchs3: the climb's drawn camera trailed by up to 0.24-0.38 s at
                    // 80-100 m/s while on the path, the plan flown as planned.)
                    if !(aside <= OFF_M + path_speed(&spot, phase, t) * OFF_TRAVEL_S) || lag.abs() > LAG_MOST_S {
                        *off += 1;
                    }
                    *lag_sum += lag;
                    *lag_max = lag_max.max(lag);
                }
            }
            Stage::Done => {}
        }
        Ok(())
    }

    /// Starts phase `i` of stop `n`: its mark, then its first pose at once.
    fn begin(&mut self, g: &Game<'_>, n: usize, i: usize, now: u64) {
        let Some((pass, k)) = stop_of(&self.plan, n) else { return };
        let spot = spots::SPOTS[k];
        let phase = self.plan.phases[i];
        self.seq += 1;
        // No vehicle where the phase starts (its `bench: clear` lines come before its mark).
        self.keep.new_segment();
        let start = stand::path_ahead(0.0, phase.secs(&spot), stand::AHEAD_S, |t| pose(&spot, phase, t).0);
        self.keep.sweep(g, self.seq, phase.name(), 0.0, &start);
        let (p, r) = pose(&spot, phase, 0.0);
        let _ = freecam::place(g, &self.free, p, r);
        let _ = freecam::take_bumps(&self.free);
        zrox::log!("bench: segment {} {} {} {} {:.1}", self.seq, pass, spot.slug, phase.name(), phase.secs(&spot));
        self.stage = Stage::Flight { n, i, game0: zrox::commands::game_timer(g), seq: self.seq, checked: now, cleared: now, off: 0, checks: 0, far: 0.0, lag_sum: 0.0, lag_max: 0.0, gl: None, glides: 0, rested: 0, bumped: false };
    }

    /// Holds the world still for the run.
    fn setup(&mut self, g: &Game<'_>) -> Result<()> {
        let clock = parse_clock(zrox::host::env_var("VICTORY_BENCH_CLOCK").as_deref());
        let weather_name = zrox::host::env_var("VICTORY_BENCH_WEATHER").filter(|w| !w.trim().is_empty()).unwrap_or_else(|| "clear".into());
        let weather = crate::probe::parse_weather(&weather_name);
        let before = Before { clock: g.clock(), date: g.date(), frozen: g.is_clock_frozen() };
        zrox::log!(
            "bench: the world before: date {:04}-{:02}-{:02}, clock {:02}:{:02}{}",
            before.date.year,
            before.date.month,
            before.date.day,
            before.clock.0,
            before.clock.1,
            if before.frozen { " (stopped)" } else { "" }
        );
        self.before = Some(before);
        let me = g.player()?;
        zrox::log!("bench: the player at the setup: at {}, interior {}", at(me.position().unwrap_or(Vec3::ZERO)), me.interior().unwrap_or(-1));
        let _ = me.set_invincible(true);
        let _ = me.never_wanted(true);
        let _ = g.set_slow_motion(None);
        g.set_date(DATE)?;
        g.set_clock(clock.0, clock.1)?;
        g.freeze_clock(true);
        if let Some(h) = weather {
            g.set_weather(h)?;
        }
        // Real: the game's own densities (the reset puts its cap back to 1.0, what the game starts
        // with: RESET_RANDOM_VEHICLE_DENSITY_MULTIPLIER, the title at 0x144a7f920, writes the cap
        // 0x145fc6ed8 = 1.0, which only the min with the other multipliers at 0x14513f300 reads;
        // docs/topics/trainer.md "Benchmark"). Clean: none, and the spot cleared.
        match self.world {
            World::Real => {
                let _ = g.set_traffic_density(None);
                let _ = g.set_parked_vehicle_density(None);
            }
            World::Clean => {
                let _ = g.set_traffic_density(Some(0.0));
                let _ = g.set_parked_vehicle_density(Some(0.0));
                let _ = g.clear_area(CLEAR_M);
            }
        }
        let names: Vec<&str> = self.plan.spots.iter().map(|&k| spots::SPOTS[k].slug).collect();
        let phases: Vec<&str> = self.plan.phases.iter().map(|p| p.name()).collect();
        zrox::log!(
            "bench: start plan={} spots={} phases={} passes={} flight_s={:.0} clock={:02}:{:02} date=2026-06-15 weather={}{} world={} {} fov={FOV:.0}",
            self.text.trim(),
            names.join(","),
            phases.join(","),
            self.plan.passes,
            self.plan.flight_secs(),
            clock.0,
            clock.1,
            weather_name.trim(),
            if weather.is_some() { "" } else { " (unknown: left alone)" },
            self.world.name(),
            if self.world.clears() { "traffic=0 parked=0" } else { "traffic=game parked=game" }
        );
        Ok(())
    }

    /// Ends the run: the camera back on the player, the world given back.
    fn finish(&mut self, g: &Game<'_>, how: &str) {
        let _ = freecam::reattach(g, &self.free);
        if let Some(b) = self.before.take() {
            let _ = g.set_date(b.date);
            let _ = g.set_clock(b.clock.0, b.clock.1);
            g.freeze_clock(b.frozen);
            g.clear_weather();
            let _ = g.set_traffic_density(None);
            let _ = g.set_parked_vehicle_density(None);
        }
        if how == "done" {
            zrox::log!("bench: done {} segments", self.seq);
        } else {
            zrox::log!("bench: aborted {how}");
        }
        self.stage = Stage::Done;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloc::vec;

    #[test]
    fn plans_name_spots_by_slug_or_number_phases_and_passes() {
        let all = parse("all").unwrap();
        assert_eq!(all.spots.len(), spots::SPOTS.len());
        assert_eq!(all.phases, PHASES.to_vec());
        assert_eq!(all.passes, 1);
        let p = parse(" downtown, 10 /circle,look *2").unwrap();
        assert_eq!(p.spots, vec![0, 9]);
        // In the flight's own order whatever order they were named in.
        assert_eq!(p.phases, vec![Phase::Look, Phase::Circle]);
        assert_eq!(p.passes, 2);
        assert_eq!(parse("BEACH").unwrap().spots, vec![9]);
        assert_eq!(parse("/dash").unwrap().spots.len(), spots::SPOTS.len());
        assert!(parse("nowhere").is_err());
        assert!(parse("11").is_err());
        assert!(parse("all/nap").is_err());
        assert!(parse("all*0").is_err());
        let kl = &spots::SPOTS[5];
        assert_eq!(parse("key-lento").unwrap().flight_secs(), PHASES.iter().map(|p| p.secs(kl)).sum::<f32>());
        assert!(Phase::Route.secs(kl) > 10.0);
    }

    #[test]
    fn poses_are_the_same_every_time_and_follow_on_from_each_other() {
        for s in &spots::SPOTS {
            for ph in PHASES {
                for k in 0..=20 {
                    let t = ph.secs(s) * k as f32 / 20.0;
                    let (a, ra) = pose(s, ph, t);
                    let (b, rb) = pose(s, ph, t);
                    assert_eq!((a, ra), (b, rb));
                    assert!(a.is_finite() && ra.pitch.is_finite() && ra.yaw.is_finite());
                }
            }
            // Each phase starts near where the one before it ended (no jump the camera can't fly).
            for w in PHASES.windows(2) {
                let end = pose(s, w[0], w[0].secs(s)).0;
                let start = pose(s, w[1], 0.0).0;
                assert!((end - start).length() < 6.0, "{} {:?} -> {:?}: {}", s.slug, w[0], w[1], (end - start).length());
            }
            // The high flight stays at the spot's flight height.
            assert!(high_path(s).iter().all(|p| (p.z - s.fly).abs() < 1e-3));
            // The circle goes all the way round and comes back to its start.
            let (c0, _) = pose(s, Phase::Circle, 0.0);
            let (c1, _) = pose(s, Phase::Circle, Phase::Circle.secs(s));
            assert!((c0 - c1).length() < 0.05);
            let (half, _) = pose(s, Phase::Circle, Phase::Circle.secs(s) / 2.0);
            assert!(((half - c0).length() - 2.0 * RADIUS_M).abs() < 0.5);
            // The lag measurement finds a pose a third of a second back.
            let c = Phase::Circle.secs(s) / 2.0;
            let back = lag_along(s, Phase::Circle, c, pose(s, Phase::Circle, c - 0.34).0);
            assert!((back - 0.34).abs() < 0.0015, "{}: {back}", s.slug);
            // No stretch the game's glide can't keep up with (the climb is the fastest).
            for ph in PHASES {
                for k in 0..200 {
                    let t = ph.secs(s) * k as f32 / 200.0;
                    let v = path_speed(s, ph, t);
                    assert!(v < 100.0, "{} {:?} at {t:.1} s: {v:.0} m/s", s.slug, ph);
                }
            }
        }
    }

    #[test]
    fn glides_follow_on_without_a_jump_and_stay_near_the_path() {
        // Hook calls 0.2-0.8 s apart, unevenly (runs: about every 0.45 s).
        let gaps = [0.45, 0.2, 0.8, 0.33, 0.6, 0.41, 0.75, 0.25];
        for s in &spots::SPOTS {
            for ph in PHASES {
                let secs = ph.secs(s);
                let (mut t, mut k, mut last, mut made) = (0.0f32, 0usize, None::<Glide>, 0u32);
                while t < secs {
                    if let Some(g) = next_glide(s, ph, t, last) {
                        if let Some(old) = last {
                            // Where the old glide has the camera is where the new one starts.
                            assert!((old.at(t).0 - g.from.0).length() < 1e-3, "{} {:?} at {t}", s.slug, ph);
                            assert!(old.t1 - t < RENEW_S + 1e-3);
                        }
                        assert!(g.t1 - g.t0 > RENEW_S || g.t1 >= secs - 1e-3);
                        last = Some(g);
                        made += 1;
                    }
                    let g = last.expect("a glide from the first call");
                    // Never out of glide between calls (gaps under RENEW_S), and near the path:
                    // a chord of the circle cuts inside the arc by its sagitta.
                    let next = (t + gaps[k % gaps.len()]).min(secs);
                    for q in 0..=10 {
                        let tq = t + (next - t) * q as f32 / 10.0;
                        assert!(tq <= g.t1 + 1e-3, "{} {:?}: the glide ran out at {tq}", s.slug, ph);
                        let d = (g.at(tq).0 - pose(s, ph, tq).0).length();
                        assert!(
                            d < 2.0 + path_speed(s, ph, tq) * 0.5,
                            "{} {:?} at {tq}: {d} m off (glide {:.1}-{:.1} s)",
                            s.slug,
                            ph,
                            g.t0,
                            g.t1
                        );
                    }
                    t = next;
                    k += 1;
                    if t >= secs {
                        break;
                    }
                }
                // Fewer glides than calls (one per 0.45 s before): long ones on straight stretches,
                // shorter only where the path turns.
                assert!(made as f32 <= secs / 0.9 + 2.0, "{} {:?}: {made} glides in {secs} s", s.slug, ph);
            }
        }
    }

    #[test]
    fn the_real_world_is_the_default_and_flies_at_street_level() {
        assert_eq!(parse_world(None), World::Real);
        assert_eq!(parse_world(Some("real")), World::Real);
        assert_eq!(parse_world(Some(" Clean ")), World::Clean);
        assert_eq!(parse_world(Some("whatever")), World::Real);
        assert!(!World::Real.clears() && World::Clean.clears());
        // No phases named: the street-level ones in the real world, all in the clean one.
        assert_eq!(parse_in("all", World::Real).unwrap().phases, STREET_PHASES.to_vec());
        assert_eq!(parse_in("downtown*2", World::Real).unwrap().phases, STREET_PHASES.to_vec());
        assert_eq!(parse_in("all", World::Clean).unwrap().phases, PHASES.to_vec());
        // Named: as named, in either world; `/all` is every phase.
        assert_eq!(parse_in("all/all", World::Real).unwrap().phases, PHASES.to_vec());
        assert_eq!(parse_in("all/circle,look", World::Real).unwrap().phases, vec![Phase::Look, Phase::Circle]);
        assert_eq!(parse_in("beach/", World::Real).unwrap().phases, STREET_PHASES.to_vec());
        // The street-level phases stay low: under 10 m over the ground at every spot.
        for s in &spots::SPOTS {
            for ph in STREET_PHASES {
                for k in 0..=10 {
                    let p = pose(s, ph, ph.secs(s) * k as f32 / 10.0).0;
                    let over = p.z - ground(s).z;
                    if routes::route_for(s.slug).is_none() || ph != Phase::Route {
                        assert!(over < 10.0, "{} {:?}: {over} m up", s.slug, ph);
                    }
                }
            }
        }
    }

    #[test]
    fn a_vehicle_parked_where_the_camera_stands_is_found_at_the_landing() {
        for s in &spots::SPOTS {
            let still = stand_points(s, &[Phase::Settle, Phase::Look]);
            // The settle's point and the look's are among them.
            for ph in [Phase::Settle, Phase::Look] {
                let p = pose(s, ph, 0.0).0;
                assert!(still.iter().any(|q| (q.1 - p).length() < 1e-3), "{} {:?}", s.slug, ph);
            }
            let f = forward(s.heading);
            let right = Vec3::new(f.y, -f.x, 0.0);
            // An RV along the spot's heading over the landing (c3bench7's stone-hills: settle and look
            // inside it), its origin half a metre over the ground: found.
            let rv = stand::VehBox {
                origin: Vec3::new(s.x, s.y, s.z - 0.5) - f * 2.0,
                right,
                forward: f,
                up: Vec3::UP,
                reach: stand::Reach { front: 4.5, back: 3.5, right: 1.3, left: 1.3, top: 2.6 },
                velocity: Vec3::ZERO,
            };
            assert!(stand::first_inside(&rv, &still, stand::CLEAR_MARGIN_M).is_some(), "{}", s.slug);
            // A car parked 4 m to the side of both: left alone.
            let car = stand::VehBox { origin: Vec3::new(s.x, s.y, s.z - 0.5) + right * 4.0, reach: stand::DEFAULT_REACH, ..rv };
            assert!(stand::first_inside(&car, &still, stand::CLEAR_MARGIN_M).is_none(), "{}", s.slug);
            // The street plan's points: the route's first 2.5 s too (20 m/s: 50 m), every 2 m.
            let street = stand_points(s, &STREET_PHASES);
            if routes::route_for(s.slug).is_some() {
                let (a, b) = (pose(s, Phase::Route, 0.0).0, pose(s, Phase::Route, stand::AHEAD_S).0);
                assert!(street.iter().any(|q| (q.1 - a).length() < 1e-3) && street.iter().any(|q| (q.1 - b).length() < 1e-3), "{}", s.slug);
            }
        }
    }

    #[test]
    fn the_clock_defaults_to_one_in_the_afternoon() {
        assert_eq!(parse_clock(None), (13, 0));
        assert_eq!(parse_clock(Some("17:30")), (17, 30));
        assert_eq!(parse_clock(Some("25:00")), (13, 0));
        assert_eq!(parse_clock(Some("x")), (13, 0));
    }
}
