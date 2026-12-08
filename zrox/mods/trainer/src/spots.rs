//! Teleport spots for debugging: places of different load, from the densest city to open country
//! (docs/topics/trainer.md, "Free camera and teleports").
//!
//! Every spot is a fixed landing: x (east), y (north) and the player's height z in metres, and a
//! heading, so a teleport there puts the player in the same place, facing the same way, every time
//! (benchmarks compare runs: `bench.rs`). The heights are where the landing rule put the player on
//! open ground in runs tour1c and tour1d (the ground probe's z plus 1 m); the teleport still works
//! the rule out as a check and logs a point it would move (`Player::teleport_exact`). `fly` is the
//! fixed height the benchmark's camera circles and flies at there, over the area's tallest roofs.
//!
//! The x, y come from the game's own data, read with vicerpf from `levels.rpf`:
//! - most are roadside stops, where the game parks scenario vehicles by a road, so open street
//!   level: `scenario/vehicle_scenario_layouts_{trucks,highways_roadstop}_streamed_<area>.zmt`, one
//!   per area, the one nearest the area's streaming focus box (the spots of run tour1b, which put
//!   the player on roofs and in the sea);
//! - Key Lento is the street 30 m from Jason's house (where the game put him in run freecam1,
//!   (-2347.3, -5534.0), 25 m from Key Lento's streaming focus box, `gameshapes/americascommon.rpf`
//!   > `default/stream_focus_*.zmt`): the house's own point is its roof seen from above (run tour1d),
//!   and run tour1c's landing rule stepped off it to (-2368.5, -5512.8), ground 1.3;
//! - the runway's middle lies between two small zones of `airport_pedresponse_layer/all.zmt` 1265 m
//!   apart on one east-west line, taken as its ends;
//! - the beach point is on North Beach's scenario outline (`scenario/.../north_beach`), a strip
//!   between the buildings (x 2087 at y 1600) and the sea (x 2329), a third of the way across.
//!
//! Each teleport logs where the player landed; "Save this spot" keeps a place found with the free
//! camera.

use alloc::string::String;
use alloc::vec::Vec;

use zrox::{Game, Vec3};

/// Where a spot's position comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    /// Where the game put the player in a run.
    Measured,
    /// A roadside stop of the area's vehicle scenarios.
    Roadside,
    /// A node of the game's road network (`road_nodes.rpf`), on the road.
    RoadNode,
    /// Read from the game's shapes, not from one named for the place.
    Inferred,
}

/// A place to teleport to.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spot {
    /// The short id the benchmark is told (`VICTORY_BENCH=downtown,beach`; `bench.rs`).
    pub slug: &'static str,
    pub name: &'static str,
    /// What kind of load it is.
    pub kind: &'static str,
    pub x: f32,
    pub y: f32,
    /// The player's height there (the ped's root, about 1 m over the ground).
    pub z: f32,
    /// The way the player faces there, radians (0 north, as `zrox::forward`).
    pub heading: f32,
    /// The benchmark camera's circling and flying height there, m (absolute).
    pub fly: f32,
    pub from: Source,
}

/// The benchmark camera's height over the city's towers, and elsewhere (over roofs, trees and the
/// hills of the dash's 900 m north; the run checks it against the game's height map and logs it).
const FLY_CITY: f32 = 300.0;
const FLY: f32 = 150.0;

#[allow(clippy::too_many_arguments)]
const fn spot(slug: &'static str, name: &'static str, kind: &'static str, x: f32, y: f32, z: f32, fly: f32, from: Source) -> Spot {
    Spot { slug, name, kind, x, y, z, heading: 0.0, fly, from }
}

/// The built-in spots, heaviest first. The heights are the landings of run tour1d (tour1c for Key
/// Lento).
pub const SPOTS: [Spot; 10] = [
    spot("downtown", "Downtown (south)", "City", -1351.9, -1888.5, 3.8, FLY_CITY, Source::Roadside),
    spot("industrial", "Industrial", "City", -2455.2, 740.6, 3.6, FLY, Source::Roadside),
    // The runway's middle: between its end zones (-2400, -124) and (-3634, -121).
    spot("airport", "Airport runway (middle)", "Airport", -3017.0, -122.0, 4.8, FLY, Source::Inferred),
    spot("suburbs-north", "Suburbs North", "Suburbs", -869.0, 1427.2, 3.7, FLY, Source::Roadside),
    // On street fe174c5d, its node 4 m under the route's point there (the road at 1.9, the player
    // 1 m over it). The roadside stop 32 m east, used before, lies in a lot walled off from the
    // street: runs benchab1-2 landed there, and the route's camera stuck at the wall 5 m north of
    // it for the whole route (bumps 32 of 32 glides).
    spot("suburbs-south", "Suburbs South", "Suburbs", -1067.6, 139.8, 2.9, FLY, Source::RoadNode),
    spot("key-lento", "Key Lento (Jason's street)", "Suburbs", -2368.5, -5512.8, 2.3, FLY, Source::Measured),
    spot("hamlet", "Hamlet", "Town", -2808.5, -3540.7, 5.9, FLY, Source::Roadside),
    spot("marsh", "Marsh (highway)", "Wilderness", -2384.8, -2935.5, 16.4, FLY, Source::Roadside),
    spot("stone-hills", "Stone Hills (highway)", "Wilderness", -2344.0, 8023.2, 5.8, FLY, Source::Roadside),
    // A third of the way from the buildings to the sea across North Beach's scenario outline.
    spot("beach", "North Beach (sand)", "Beach", 2165.0, 1600.0, 4.8, FLY, Source::Inferred),
];

impl Spot {
    /// Where the position comes from, for the menu.
    pub fn source(&self) -> &'static str {
        match self.from {
            Source::Measured => "measured in the game (runs freecam1 and tour1c)",
            Source::Roadside => "a roadside stop in the area's vehicle scenarios (game data)",
            Source::RoadNode => "a node of the game's road network, on the street (game data)",
            Source::Inferred => "inferred from the place's shapes in the game's data; may be off",
        }
    }
}

/// How many places "Save this spot" keeps; the oldest is replaced after that.
pub const SAVED_MAX: usize = 10;

fn key(n: usize) -> String {
    alloc::format!("spot.{n}")
}

/// The saved places, by slot number.
pub fn saved(g: &Game<'_>) -> Vec<(usize, Vec3)> {
    let store = g.store();
    (0..SAVED_MAX).filter_map(|n| store.get_vec3(&key(n)).map(|v| (n, v))).collect()
}

/// Saves `at` in the next slot (round the slots); returns the slot.
pub fn save(g: &Game<'_>, at: Vec3) -> zrox::Result<usize> {
    let store = g.store();
    let n = next_slot(store.get_i64("spot.next"));
    store.set_vec3(&key(n), at)?;
    store.set("spot.next", (n + 1) % SAVED_MAX)?;
    Ok(n)
}

/// The slot the next save goes to, from the stored counter.
pub fn next_slot(stored: Option<i64>) -> usize {
    stored.and_then(|n| usize::try_from(n).ok()).filter(|&n| n < SAVED_MAX).unwrap_or(0)
}

/// `x, y, z` rounded to metres, for rows and messages.
pub fn place(v: Vec3) -> String {
    alloc::format!("{:.0}, {:.0}, {:.0}", v.x, v.y, v.z)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_spots_go_from_city_to_beach_and_are_distinct() {
        let kinds: Vec<&str> = SPOTS.iter().map(|s| s.kind).collect();
        assert_eq!(kinds.first(), Some(&"City"));
        assert_eq!(kinds.last(), Some(&"Beach"));
        for k in ["City", "Airport", "Suburbs", "Wilderness", "Beach"] {
            assert!(kinds.contains(&k), "{k}");
        }
        for (i, a) in SPOTS.iter().enumerate() {
            assert!(a.x.is_finite() && a.y.is_finite());
            for b in &SPOTS[i + 1..] {
                assert!(a.name != b.name && a.slug != b.slug);
                let d = ((a.x - b.x).powi(2) + (a.y - b.y).powi(2)).sqrt();
                assert!(d > 400.0, "{} and {} are {d} m apart", a.name, b.name);
            }
        }
    }

    #[test]
    fn jasons_street_is_near_his_house_and_key_lentos_area_shape() {
        let home = SPOTS.iter().find(|s| s.from == Source::Measured).unwrap();
        assert_eq!((home.x, home.y), (-2368.5, -5512.8));
        assert_eq!(SPOTS.iter().filter(|s| s.from == Source::Measured).count(), 1);
        // Within 35 m of where the game put Jason (run freecam1) ...
        let d = ((home.x + 2347.3).powi(2) + (home.y + 5534.0).powi(2)).sqrt();
        assert!(d < 35.0, "{d}");
        // ... and 50 m of stream_focus_tr_kyl_key_lento.zmt: x -2329.8..-2310.1, y -5543.8..-5511.8.
        let (cx, cy) = ((-2329.8 + -2310.1) / 2.0, (-5543.8 + -5511.8) / 2.0);
        let d: f32 = ((home.x - cx) * (home.x - cx) + (home.y - cy) * (home.y - cy)).sqrt();
        assert!(d < 60.0, "{d}");
        assert!(SPOTS.iter().all(|s| !s.source().is_empty()));
    }

    #[test]
    fn every_spot_is_a_fixed_landing_with_a_flight_height_over_it() {
        for s in &SPOTS {
            assert!(s.z.is_finite() && s.z > 0.0 && s.z < 50.0, "{}", s.name);
            assert!(s.heading.is_finite(), "{}", s.name);
            assert!(s.fly >= s.z + 100.0, "{}", s.name);
            // Slugs are what agents and the host's menu name: lower case, digits and '-'.
            assert!(s.slug.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-'), "{}", s.slug);
        }
    }

    #[test]
    fn saves_go_round_the_slots() {
        assert_eq!(next_slot(None), 0);
        assert_eq!(next_slot(Some(3)), 3);
        assert_eq!(next_slot(Some(SAVED_MAX as i64)), 0);
        assert_eq!(next_slot(Some(-1)), 0);
        assert_eq!(place(Vec3::new(1.4, -2.6, 30.0)), "1, -3, 30");
    }
}
