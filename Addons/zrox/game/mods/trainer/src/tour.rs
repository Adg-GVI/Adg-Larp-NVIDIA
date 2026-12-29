//! The test tour (`VICTORY_TELEPORT_TOUR=<seconds per spot>`): checks the free camera and every
//! teleport spot in one run, through the menu's own functions (docs/topics/trainer.md, "Free camera
//! and teleports").
//!
//! Once play has begun (10 s after the trainer's start, the player within 0.3 m for 5 s): the free
//! camera goes out (`toggle_free_camera`, the menu's switch), is lifted 40 m and levelled (the
//! flight itself is the scripted keys' movement controls), its position is logged each second,
//! and once it has moved over 20 m and then stood 4 s (the scripted keys let go), or after 120 s, it
//! comes back on the player (the same switch), whose position is logged against where they stood.
//! Then each spot of `spots::SPOTS` in turn (`teleport_to`, the menu's teleport), the player's
//! position logged at the end of each. The player is invincible throughout.

use alloc::rc::Rc;
use core::cell::RefCell;

use zrox::{Flow, Game, Mod, Result, Vec3};

use crate::{benchcam as freecam, probe::Settle, spots};

/// Seconds at each spot unless the switch says (the teleport waits up to 15 s for the ground).
pub const DEFAULT_SECS: u64 = 16;
const START_AFTER_MS: u64 = 10_000;
const SETTLE_MS: u64 = 5_000;
/// The camera counts as flown once this far from where it went out.
const FLOWN_M: f32 = 20.0;
/// ... and as let go once it has stood this long.
const LET_GO_MS: u64 = 4_000;
/// Back on the player after this long whatever happened.
const CAMERA_MOST_MS: u64 = 120_000;
const LOG_EVERY_MS: u64 = 1_000;
/// Once out, the camera is lifted this far and levelled to look a little down, so a flight is seen
/// over the roofs, not through the ground (in run tour1c it dipped to z -3.5 near the start).
const LIFT_M: f32 = 40.0;
const LOOK_DOWN: f32 = -0.2;

/// Seconds per spot from the switch's text (a whole number, at least 5; else the default).
pub fn secs(text: &str) -> u64 {
    text.trim().parse::<u64>().ok().filter(|&s| s >= 5).unwrap_or(DEFAULT_SECS)
}

enum Phase {
    Waiting(Settle),
    Camera { since: u64, from: Vec3, stood: Vec3, flown: bool, still: Settle, logged: u64, far: f32 },
    Spot { k: usize, since: u64 },
    Done,
}

/// With `VICTORY_TELEPORT_TOUR` set, runs the tour once play has begun.
pub fn register(m: &mut Mod, free: freecam::Shared) {
    let Some(text) = zrox::host::env_var("VICTORY_TELEPORT_TOUR") else { return };
    let dwell = secs(&text) * 1000;
    zrox::log!("tour: free camera, then {} spots, {} s each", spots::SPOTS.len(), dwell / 1000);
    let phase = Rc::new(RefCell::new(Phase::Waiting(Settle::default())));
    m.on_start(move |g| {
        let started = g.now_ms();
        let free = free.clone();
        let phase = phase.clone();
        g.every(1, move |g| {
            let mut p = phase.borrow_mut();
            if let Err(e) = step(g, &free, started, dwell, &mut p) {
                static SAID: core::sync::atomic::AtomicU32 = core::sync::atomic::AtomicU32::new(0);
                if SAID.fetch_add(1, core::sync::atomic::Ordering::Relaxed) < 8 {
                    zrox::log!("tour: {e}");
                }
            }
            Ok(if matches!(*p, Phase::Done) { Flow::Stop } else { Flow::Continue })
        });
        Ok(())
    });
}

fn at(v: Vec3) -> alloc::string::String {
    alloc::format!("({:.1}, {:.1}, {:.1})", v.x, v.y, v.z)
}

fn step(g: &Game<'_>, free: &freecam::Shared, started: u64, dwell: u64, phase: &mut Phase) -> Result<()> {
    let now = g.now_ms();
    match phase {
        Phase::Waiting(settle) => {
            let me = g.player()?;
            let pos = me.position()?;
            if now.saturating_sub(started) < START_AFTER_MS || !pos.is_finite() || !settle.still_for(now, pos, SETTLE_MS) {
                return Ok(());
            }
            let _ = me.set_invincible(true);
            crate::benchcam::toggle(g, free)?;
            if let Some(fc) = free.borrow_mut().as_mut() {
                fc.pos.z += LIFT_M;
                fc.look.pitch = LOOK_DOWN;
            }
            let from = freecam::position(free).unwrap_or(pos);
            zrox::log!("tour: play seen, player at {}; free camera out at {}", at(pos), at(from));
            *phase = Phase::Camera { since: now, from, stood: pos, flown: false, still: Settle::default(), logged: now, far: 0.0 };
        }
        Phase::Camera { since, from, stood, flown, still, logged, far } => {
            let Some(cam) = freecam::position(free) else {
                zrox::log!("tour: the free camera went back by itself after {} ms", now.saturating_sub(*since));
                *phase = Phase::Spot { k: 0, since: 0 };
                return Ok(());
            };
            let d = (cam - *from).length();
            *far = far.max(d);
            if now.saturating_sub(*logged) >= LOG_EVERY_MS {
                *logged = now;
                // The game's word on what it drew: the free camera's pose when it is shown.
                let drawn = g.rendered_camera().position;
                let off = (drawn - cam).length();
                // Drawn from elsewhere: say whether that is the gameplay camera.
                let other = if off > 1.0 {
                    let gp = g.gameplay_camera().position;
                    alloc::format!(" (the gameplay camera at {}, {:.2} m from what was drawn)", at(gp), (gp - drawn).length())
                } else {
                    alloc::string::String::new()
                };
                // And on the player's: held on the stand-still task, at what top speed.
                let walked = freecam::take_walked(free).unwrap_or(0.0);
                zrox::log!(
                    "tour: camera at {}, {d:.1} m from where it went out; drawn from {} ({:.2} m off{}), rendering {}, on the render list {}; player standing still {:?}, top speed {walked:.2} m/s",
                    at(cam),
                    at(drawn),
                    off,
                    other,
                    g.cameras_rendering(),
                    g.cameras_claimed(),
                    freecam::holding(g, free)
                );
            }
            *flown |= d > FLOWN_M;
            let let_go = *flown && still.still_for(now, cam, LET_GO_MS);
            let late = now.saturating_sub(*since) > CAMERA_MOST_MS;
            if let_go || late {
                crate::benchcam::toggle(g, free)?;
                let back = freecam::is_out(free);
                let me = g.player()?.position()?;
                zrox::log!(
                    "tour: free camera {} after {} s ({}), farthest {far:.1} m; player at {}, {:.2} m from where they stood",
                    if back { "STILL OUT" } else { "back on the player" },
                    now.saturating_sub(*since) / 1000,
                    if let_go { "flown, then let go" } else { "never flown 20 m in time" },
                    at(me),
                    (me - *stood).length()
                );
                *phase = Phase::Spot { k: 0, since: 0 };
            }
        }
        Phase::Spot { k, since } => {
            let spot = spots::SPOTS[*k];
            if *since == 0 {
                zrox::log!("tour: spot {} {} ({:.0}, {:.0}), {}", *k, spot.name, spot.x, spot.y, spot.kind);
                crate::benchcam::teleport_to_spot(g, free, &spot)?;
                *since = now.max(1);
                return Ok(());
            }
            if now.saturating_sub(*since) < dwell {
                return Ok(());
            }
            let me = g.player()?.position()?;
            // (No `powi`/`sqrt` in the title's no_std build: `Vec3::length`.)
            let off = Vec3::new(me.x - spot.x, me.y - spot.y, 0.0).length();
            // Water over the ground at the player's feet (the title's own query): none on dry land.
            let water = g.water_height(Vec3::new(me.x, me.y, me.z + 1.0))?;
            zrox::log!("tour: spot {} {}: player at {}, {off:.1} m from the spot, water over the ground {:?}", *k, spot.name, at(me), water);
            *phase = if *k + 1 < spots::SPOTS.len() { Phase::Spot { k: *k + 1, since: 0 } } else { Phase::Done };
            if matches!(phase, Phase::Done) {
                zrox::log!("tour: done");
            }
        }
        Phase::Done => {}
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn seconds_per_spot_default_and_floor() {
        assert_eq!(secs("20"), 20);
        assert_eq!(secs(" 30 "), 30);
        assert_eq!(secs(""), DEFAULT_SECS);
        assert_eq!(secs("1"), DEFAULT_SECS);
        assert_eq!(secs("x"), DEFAULT_SECS);
    }
}
