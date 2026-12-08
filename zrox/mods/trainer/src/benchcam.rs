//! CGBJ: the benchmark's camera (our free camera of 2026-12-01; the mod menu's free camera is Z-ROX's own,
//! `freecam.rs`). The view leaves the player and flies on its own; the player is held where they
//! stood (on a stand-still task, so the movement controls don't walk them) until the camera is put back (docs/topics/trainer.md, "Free camera and teleports").
//!
//! A script camera is shown in place of the gameplay camera. Every hook call moves it by the
//! movement controls (forward/back/strafe along where it looks, jump up, crouch down, sprint
//! faster). It turns with the gameplay camera, which the look stick and VIctory's mouse look keep
//! turning while the script camera is shown; an axis the gameplay camera does not turn (its pitch
//! limit, or a gameplay camera that stands still) turns by the look stick instead, so the two never
//! add up. Far from the player the world streams around the camera.
//!
//! It never enters geometry: each move is probed first with the title's line probe (the map and
//! objects; [`clear_step`]); a move into a surface slides along it, or stops. Where the collision
//! under the camera has not loaded yet, it stays above the top of the height map.
//!
//! A script can fly it instead of the controls ([`place`], [`drive`]: the benchmark,
//! `bench.rs`); the controls then move nothing.

use alloc::rc::Rc;
use core::cell::RefCell;
use core::f32::consts::{PI, TAU};

use zrox::controls;
use zrox::query::Hits;
use zrox::{look_direction, Camera, Flow, Game, Result, Rotation, Task, TaskId, Vec3};

/// Flying speeds, m/s: normal and while sprint is held.
pub const SPEED: f32 = 12.0;
pub const FAST: f32 = 60.0;
/// The look stick's turn at full tilt, radians a second (only on an axis the gameplay camera
/// leaves still).
pub const TURN: f32 = 2.0;
/// Look stick values below this are rest.
const DEAD_ZONE: f32 = 0.15;
/// A gameplay camera turn below this (radians) in one step counts as standing still.
const STILL: f32 = 1e-4;
/// Pitch limit, radians (about 86 degrees up or down).
pub const PITCH_MAX: f32 = 1.5;
/// Beyond this distance from the player the world streams around the camera.
const FOCUS_FROM_M: f32 = 150.0;
/// The streaming focus is renewed this often, or sooner once the camera moved this far.
const FOCUS_EVERY_MS: u64 = 3_000;
const FOCUS_MOVE_M: f32 = 40.0;
/// How long one renewal holds the focus (the SDK's limit).
const FOCUS_HOLD_MS: u64 = 5_000;
/// How far the camera keeps from a surface it flies at, m.
pub const CLEARANCE_M: f32 = 0.6;
/// Over ground whose collision has not loaded, at least this far above the height map's top, m.
pub const ABOVE_MAP_M: f32 = 2.0;
/// How often the player's stand-still task is checked.
const HOLD_CHECK_MS: u64 = 1_000;

/// The free camera while it is out.
pub struct FreeCam {
    cam: Camera,
    /// Where the camera is and where it looks.
    pub pos: Vec3,
    pub look: Rotation,
    /// The gameplay camera's rotation at the last step.
    last_gameplay: Rotation,
    last_ms: u64,
    /// Where the player (or the vehicle they are in) is held.
    anchor: Vec3,
    /// Whether the player was invincible before (they are while the camera is out).
    was_invincible: bool,
    task: Option<TaskId>,
    /// The stand-still task that keeps a player on foot from walking while the movement controls
    /// fly the camera (they still reach the player's ped), and when it was last checked.
    hold: Option<(Task, u64)>,
    /// The player's highest speed since [`take_walked`] last read it (m/s, before each step puts
    /// them back): how far the controls still moved them.
    walked: f32,
    /// Where the streaming focus was last put, and when.
    focus: Option<(Vec3, u64)>,
    /// Flown by a script ([`drive`]), not the controls.
    driven: bool,
    /// Moves that something was in the way of ([`clear_step`]) since [`take_bumps`] last read it.
    bumps: u32,
    /// The camera each glide starts from ([`glide_from`] with a start), made once and reused: a new
    /// one per glide (`Game::move_camera_from`) ran the game out of script cameras by the end of
    /// run benchs3 ("no free camera", 375 s in).
    start: Option<zrox::Camera>,
}

/// The free camera, shared by the menu, the hotkey, the mover and the unload hook.
pub type Shared = Rc<RefCell<Option<FreeCam>>>;

fn abs(x: f32) -> f32 {
    if x < 0.0 {
        -x
    } else {
        x
    }
}

/// `a` in -pi..pi.
pub fn wrap(a: f32) -> f32 {
    if !a.is_finite() {
        return 0.0;
    }
    let mut a = a;
    while a > PI {
        a -= TAU;
    }
    while a < -PI {
        a += TAU;
    }
    a
}

fn dead(v: f32) -> f32 {
    if abs(v) < DEAD_ZONE || !v.is_finite() {
        0.0
    } else {
        v.clamp(-1.0, 1.0)
    }
}

/// The camera's next rotation: each axis follows the gameplay camera's turn since the last step
/// (`before` to `now`), or the look stick (`stick`: right, down) where the gameplay camera stood
/// still. Pitch is held within [`PITCH_MAX`], heading wrapped, no roll.
pub fn turn(look: Rotation, before: Rotation, now: Rotation, stick: (f32, f32), dt: f32) -> Rotation {
    let d_yaw = wrap(now.yaw - before.yaw);
    let d_pitch = now.pitch - before.pitch;
    let yaw = if abs(d_yaw) > STILL { look.yaw + d_yaw } else { look.yaw - dead(stick.0) * TURN * dt };
    let pitch = if abs(d_pitch) > STILL && d_pitch.is_finite() {
        look.pitch + d_pitch
    } else {
        look.pitch - dead(stick.1) * TURN * dt
    };
    Rotation { pitch: pitch.clamp(-PITCH_MAX, PITCH_MAX), roll: 0.0, yaw: wrap(yaw) }
}

/// The direction to fly (not normalised; each input -1..1): `ahead` along where the camera looks,
/// `side` to its right, level, `up` straight up.
pub fn travel(look: Rotation, ahead: f32, side: f32, up: f32) -> Vec3 {
    let fwd = look_direction(look);
    let level = look_direction(Rotation { pitch: 0.0, roll: 0.0, yaw: look.yaw });
    let right = Vec3::new(level.y, -level.x, 0.0);
    fwd * ahead + right * side + Vec3::new(0.0, 0.0, up)
}

/// The player's highest speed while held since the last call (m/s; `None` when the camera is not
/// out): above walking pace, the movement controls reach them despite the stand-still task.
pub fn take_walked(shared: &Shared) -> Option<f32> {
    shared.borrow_mut().as_mut().map(|f| core::mem::take(&mut f.walked))
}

/// Whether the player is on the stand-still task (`None` when the camera is not out or they are in a
/// vehicle).
pub fn holding(g: &Game<'_>, shared: &Shared) -> Option<bool> {
    shared.borrow().as_ref().and_then(|f| f.hold.map(|(t, _)| t.status(g).is_active()))
}

/// Whether the free camera is out.
pub fn is_out(shared: &Shared) -> bool {
    shared.borrow().is_some()
}

/// Where the free camera is, if it is out.
pub fn position(shared: &Shared) -> Option<Vec3> {
    shared.borrow().as_ref().map(|f| f.pos)
}

/// Takes the view off the player: a camera where the gameplay camera is, shown at once; the player
/// is held where they stand (invincible) until [`reattach`].
pub fn detach(g: &Game<'_>, shared: &Shared) -> Result<()> {
    if is_out(shared) {
        return Ok(());
    }
    let me = g.player()?;
    let anchor = match me.vehicle()? {
        Some(v) => v.position()?,
        None => me.position()?,
    };
    let view = g.gameplay_camera();
    let look = Rotation { pitch: view.rotation.pitch.clamp(-PITCH_MAX, PITCH_MAX), roll: 0.0, yaw: wrap(view.rotation.yaw) };
    let cam = g.create_camera(view.position, look, view.fov.clamp(1.0, 130.0))?;
    if let Err(e) = g.render_cameras(&cam, 0) {
        cam.destroy();
        return Err(e);
    }
    let was_invincible = me.is_invincible()?;
    let _ = me.set_invincible(true);
    let hold = if me.vehicle()?.is_none() { me.stand_still(None).ok().map(|t| (t, g.now_ms())) } else { None };
    *shared.borrow_mut() = Some(FreeCam {
        cam,
        pos: view.position,
        look,
        last_gameplay: view.rotation,
        last_ms: g.now_ms(),
        anchor,
        was_invincible,
        task: None,
        hold,
        walked: 0.0,
        focus: None,
        driven: false,
        bumps: 0,
        start: None,
    });
    let mover = shared.clone();
    let task = g.every(1, move |g| {
        let mut slot = mover.borrow_mut();
        let Some(fc) = slot.as_mut() else { return Ok(Flow::Stop) };
        if !fc.cam.exists() || !g.cameras_rendering() {
            // The game took the camera or the screen (a cutscene, a death, a load): give the
            // player back.
            zrox::log!(
                "free camera: the game {}; back on the player",
                if fc.cam.exists() { "stopped showing script cameras" } else { "removed the camera" }
            );
            let fc = slot.take();
            drop(slot);
            if let Some(fc) = fc {
                put_back(g, fc);
            }
            return Ok(Flow::Stop);
        }
        if let Err(e) = step(g, fc) {
            zrox::log!("free camera: {e}");
        }
        Ok(Flow::Continue)
    });
    if let Some(fc) = shared.borrow_mut().as_mut() {
        fc.task = Some(task);
    }
    zrox::log!(
        "free camera: out at ({:.1}, {:.1}, {:.1}), player held at ({:.1}, {:.1}, {:.1})",
        view.position.x,
        view.position.y,
        view.position.z,
        anchor.x,
        anchor.y,
        anchor.z
    );
    Ok(())
}

/// One move: turn, fly, hold the player, keep the world streaming around a far camera.
fn step(g: &Game<'_>, fc: &mut FreeCam) -> Result<()> {
    let now = g.now_ms();
    let dt = (now.saturating_sub(fc.last_ms) as f32 / 1000.0).min(0.25);
    fc.last_ms = now;

    if !fc.driven {
        let gameplay = g.gameplay_camera().rotation;
        let stick = (controls::value(g, controls::LOOK_LR), controls::value(g, controls::LOOK_UD));
        fc.look = turn(fc.look, fc.last_gameplay, gameplay, stick, dt);
        fc.last_gameplay = gameplay;

        let ahead = -controls::value(g, controls::MOVE_UD);
        let side = controls::value(g, controls::MOVE_LR);
        let up = f32::from(u8::from(controls::pressed(g, controls::JUMP))) - f32::from(u8::from(controls::pressed(g, controls::DUCK)));
        let speed = if controls::pressed(g, controls::SPRINT) { FAST } else { SPEED };
        let next = fc.pos + travel(fc.look, dead(ahead), dead(side), up) * (speed * dt);
        if next.is_finite() && next != fc.pos {
            let (to, bumped) = clear_step(g, fc.pos, next, Hits::MAP | Hits::OBJECTS);
            fc.pos = to;
            fc.bumps += u32::from(bumped);
        }
        fc.cam.set_position(fc.pos)?;
        fc.cam.set_rotation(fc.look)?;
    }
    // (Driven by a script: it sets the pose itself, at once or as a glide this must not cut short.)

    // The player stays where they were: the movement controls still reach their ped.
    let me = g.player()?;
    match me.vehicle()? {
        Some(v) => {
            let _ = v.set_position(fc.anchor);
            let _ = v.set_velocity(Vec3::ZERO);
        }
        None => {
            fc.walked = fc.walked.max(me.speed().unwrap_or(0.0));
            // The stand-still task again if something took the player off it.
            if let Some((task, checked)) = fc.hold.as_mut() {
                if now.saturating_sub(*checked) >= HOLD_CHECK_MS {
                    *checked = now;
                    if !task.status(g).is_active() {
                        if let Ok(t) = me.stand_still(None) {
                            *task = t;
                        }
                    }
                }
            }
            let _ = me.set_position(fc.anchor);
            let _ = me.set_velocity(Vec3::ZERO);
        }
    }

    let far = (fc.pos - fc.anchor).length() > FOCUS_FROM_M;
    match fc.focus {
        Some(_) if !far => {
            let _ = g.set_streaming_focus(None, 0);
            fc.focus = None;
        }
        Some((at, since)) if far && ((fc.pos - at).length() < FOCUS_MOVE_M && now.saturating_sub(since) < FOCUS_EVERY_MS) => {}
        _ if far => {
            g.set_streaming_focus(Some(fc.pos), FOCUS_HOLD_MS)?;
            fc.focus = Some((fc.pos, now));
        }
        _ => {}
    }
    Ok(())
}

/// Where the camera can get on its way from `from` to `to` without entering what `solid` names, and
/// whether something was in the way. The move is probed (the title's line probe, [`CLEARANCE_M`]
/// beyond its end); into a surface it slides along it if that way is clear, else it stays. Where no
/// collision has loaded below the end, it is kept [`ABOVE_MAP_M`] over the height map's top (roofs
/// included), which needs no collision.
pub fn clear_step(g: &Game<'_>, from: Vec3, to: Vec3, solid: Hits) -> (Vec3, bool) {
    let blocked = |a: Vec3, b: Vec3| {
        let d = b - a;
        let len = d.length();
        len > 1e-4 && matches!(g.raycast(a, b + d * (CLEARANCE_M / len), solid, None), Ok(Some(_)))
    };
    let mut next = to;
    let mut bumped = false;
    let d = to - from;
    let len = d.length();
    if len > 1e-4 {
        if let Ok(Some(hit)) = g.raycast(from, to + d * (CLEARANCE_M / len), solid, None) {
            bumped = true;
            // Along the surface: the move less its part into it.
            let n = hit.normal;
            let slide = d - n * d.dot(n);
            next = if slide.length() > 1e-3 && slide.is_finite() && !blocked(from, from + slide) { from + slide } else { from };
        }
    }
    if g.ground_below(next).is_none() {
        if let Some(top) = g.map_height(next.x, next.y) {
            if next.z < top + ABOVE_MAP_M {
                next.z = top + ABOVE_MAP_M;
                bumped = true;
            }
        }
    }
    (next, bumped)
}

/// Puts the free camera at `pos` looking `look` at once (no probe: `pos` must be open air), flown
/// by a script from now on ([`glide_from`]). `false` when it is not out.
pub fn place(g: &Game<'_>, shared: &Shared, pos: Vec3, look: Rotation) -> Result<bool> {
    let mut slot = shared.borrow_mut();
    let Some(fc) = slot.as_mut() else { return Ok(false) };
    fc.driven = true;
    fc.pos = pos;
    fc.look = look;
    fc.cam.set_position(pos)?;
    fc.cam.set_rotation(look)?;
    let _ = g;
    Ok(true)
}

/// Glides the free camera to `pos` looking `look` (field of view `fov`) over `ms`, the game moving
/// it every frame ([`Game::move_camera`], linear), all the way: a script's path is fixed, and the
/// camera flies it whatever is in the way (runs benchab1-4: stopping at the map, Key Lento's route
/// bumped 2, 1 and 1 times, as the collision around it had loaded or not, and the camera was up to
/// 11 m off its path after). The line is still tried against the map ([`Hits::MAP`]): the result
/// says it passed through something. For a script that can call only now and then: the
/// trainer's hook ran about every 0.7 s in run benchs1 (the title calls it on many threads, actions
/// run on one), so a pose set at each call jumped 7-30 m. Aimed at where the path will be `ms`
/// from now, the drawn camera is on the path between calls. The yaw is taken the short way round
/// from the start's. Returns whether the line passed through the map; `None` when it is not out.
///
/// It starts at `from` when given (the benchmark passes where its previous glide has the camera
/// now, or the path's pose for a phase's first), else at the last drawn frame. Run benchs2 started
/// every glide at the drawn frame, which lies a frame or more behind, and the camera trailed its
/// path by about a third of a second (off the plan in 32 of 122 route checks); run benchs3, started
/// at the path's pose: 0 of 126, a mean lag of 0.02-0.08 s.
pub fn glide_from(
    g: &Game<'_>,
    shared: &Shared,
    from: Option<(Vec3, Rotation)>,
    pos: Vec3,
    look: Rotation,
    fov: f32,
    ms: u32,
) -> Result<Option<bool>> {
    let (cam, start, view, bumped) = {
        let mut slot = shared.borrow_mut();
        let Some(fc) = slot.as_mut() else { return Ok(None) };
        fc.driven = true;
        let a = from.map_or(fc.pos, |(p, _)| p);
        let (to, bumped) = if pos.is_finite() { (pos, (pos - a).length() > 1e-3 && matches!(g.raycast(a, pos, Hits::MAP, None), Ok(Some(_)))) } else { (fc.pos, true) };
        fc.pos = to;
        fc.bumps += u32::from(bumped);
        // The end's yaw the short way round from the start's, so the blend never turns the long way.
        let start = from.filter(|(p, r)| p.is_finite() && r.yaw.is_finite()).map(|(p, r)| zrox::CameraView { position: p, rotation: r, fov });
        let base = start.map_or_else(|| g.rendered_camera().rotation.yaw, |s| s.rotation.yaw);
        let yaw = if base.is_finite() { base + wrap(look.yaw - base) } else { look.yaw };
        fc.look = Rotation { yaw, ..look };
        // The start camera: made once, moved to each glide's start.
        let start = match start {
            Some(s) => {
                let made = match fc.start.filter(|c| c.exists()) {
                    Some(c) => c.set_view(s).map(|_| c),
                    None => g.create_camera(s.position, s.rotation, s.fov.clamp(1.0, 130.0)),
                };
                let c = made?;
                fc.start = Some(c);
                Some(c)
            }
            None => None,
        };
        (fc.cam, start, zrox::CameraView { position: to, rotation: fc.look, fov }, bumped)
    };
    match start {
        Some(s) => {
            cam.set_view(view)?;
            g.blend_cameras(&s, &cam, ms.max(1), zrox::Ease::Linear)?;
        }
        None => g.move_camera(&cam, view, ms.max(1), zrox::Ease::Linear)?,
    }
    Ok(Some(bumped))
}

/// Sets the free camera's field of view (degrees); `false` when it is not out.
pub fn set_fov(shared: &Shared, fov: f32) -> Result<bool> {
    let slot = shared.borrow();
    let Some(fc) = slot.as_ref() else { return Ok(false) };
    fc.cam.set_fov(fov)?;
    Ok(true)
}

/// Moves something was in the way of since the last call (`None` when the camera is not out).
pub fn take_bumps(shared: &Shared) -> Option<u32> {
    shared.borrow_mut().as_mut().map(|f| core::mem::take(&mut f.bumps))
}

/// Gives the view back to the player and lets them go. Returns where the camera was, or `None` when
/// it wasn't out.
pub fn reattach(g: &Game<'_>, shared: &Shared) -> Option<Vec3> {
    let fc = shared.borrow_mut().take()?;
    if let Some(id) = fc.task {
        g.cancel(id);
    }
    let at = fc.pos;
    put_back(g, fc);
    zrox::log!("free camera: back on the player (camera was at ({:.1}, {:.1}, {:.1}))", at.x, at.y, at.z);
    Some(at)
}

fn put_back(g: &Game<'_>, fc: FreeCam) {
    let _ = g.stop_rendering_cameras(0);
    fc.cam.destroy();
    if let Some(s) = fc.start {
        s.destroy();
    }
    if fc.focus.is_some() {
        let _ = g.set_streaming_focus(None, 0);
    }
    if let Ok(me) = g.player() {
        if fc.hold.is_some() {
            let _ = me.clear_tasks();
        }
        let _ = me.set_invincible(fc.was_invincible);
        let _ = me.set_velocity(Vec3::ZERO);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rot(pitch: f32, yaw: f32) -> Rotation {
        Rotation { pitch, roll: 0.0, yaw }
    }

    #[test]
    fn the_camera_follows_the_gameplay_cameras_turn_and_ignores_the_stick_then() {
        let r = turn(rot(0.1, 1.0), rot(0.0, 0.0), rot(0.05, 0.2), (1.0, 1.0), 0.1);
        assert!((r.yaw - 1.2).abs() < 1e-5);
        assert!((r.pitch - 0.15).abs() < 1e-5);
    }

    #[test]
    fn a_still_gameplay_camera_leaves_the_turn_to_the_stick() {
        let r = turn(rot(0.0, 0.0), rot(0.3, 0.3), rot(0.3, 0.3), (1.0, -0.5), 0.5);
        // Right turns clockwise (heading goes down); stick up (negative) pitches up.
        assert!((r.yaw + TURN * 0.5).abs() < 1e-5);
        assert!((r.pitch - 0.5 * TURN * 0.5).abs() < 1e-5);
        // A resting stick does nothing.
        let r = turn(rot(0.2, 0.4), rot(0.0, 0.0), rot(0.0, 0.0), (0.1, -0.1), 0.5);
        assert_eq!((r.pitch, r.yaw), (0.2, 0.4));
    }

    #[test]
    fn pitch_held_at_the_limit_and_heading_wrapped_across_south() {
        let r = turn(rot(1.45, 3.1), rot(0.0, 3.1), rot(0.3, -3.1), (0.0, 0.0), 0.1);
        assert_eq!(r.pitch, PITCH_MAX);
        // 3.1 -> -3.1 is a turn of 2pi - 6.2 (about 0.083), not -6.2.
        assert!((r.yaw - wrap(3.1 + (TAU - 6.2))).abs() < 1e-4);
        assert!(r.yaw >= -PI && r.yaw <= PI);
        // At the gameplay camera's own pitch limit the stick takes the pitch further.
        let r = turn(rot(0.6, 0.0), rot(0.6, 0.0), rot(0.6, 0.0), (0.0, -1.0), 0.25);
        assert!(r.pitch > 0.6);
    }

    #[test]
    fn flying_goes_where_the_camera_looks() {
        // Heading 0 looks north (+y); right is east (+x).
        let v = travel(rot(0.0, 0.0), 1.0, 0.0, 0.0);
        assert!((v.y - 1.0).abs() < 1e-5 && v.x.abs() < 1e-5 && v.z.abs() < 1e-5);
        let v = travel(rot(0.0, 0.0), 0.0, 1.0, 0.0);
        assert!((v.x - 1.0).abs() < 1e-5 && v.y.abs() < 1e-5);
        // Heading +pi/2 looks west (counter-clockwise); right is then north.
        let v = travel(rot(0.0, core::f32::consts::FRAC_PI_2), 1.0, 1.0, 0.0);
        assert!((v.x + 1.0).abs() < 1e-5 && (v.y - 1.0).abs() < 1e-5);
        // Looking down, ahead goes down; strafing stays level; up is straight up.
        let v = travel(rot(-1.0, 0.0), 1.0, 0.0, 0.0);
        assert!(v.z < -0.8 && v.y > 0.5);
        let v = travel(rot(0.0, 0.0), 0.0, 0.0, 1.0);
        assert_eq!((v.x, v.y, v.z), (0.0, 0.0, 1.0));
        let v = travel(rot(-1.0, 0.0), 0.0, 1.0, 0.0);
        assert!(v.z.abs() < 1e-6);
    }

    #[test]
    fn wrap_keeps_angles_in_range() {
        assert!((wrap(TAU + 0.5) - 0.5).abs() < 1e-5);
        assert!((wrap(-PI - 0.5) - (PI - 0.5)).abs() < 1e-5);
        assert_eq!(wrap(f32::NAN), 0.0);
    }
}

/// The tour's camera switch (`tour.rs`): out if it is in, back if it is out.
pub fn toggle(g: &Game<'_>, shared: &Shared) -> Result<()> {
    if reattach(g, shared).is_some() {
        crate::say(g, "Free camera: off");
    } else {
        detach(g, shared)?;
        crate::say(g, "Free camera: on");
    }
    Ok(())
}

/// A teleport to a built-in spot for the benchmark and the tour: the camera goes back to the player
/// first, then the spot's fixed landing, the same place and heading every time.
pub fn teleport_to_spot(g: &Game<'_>, shared: &Shared, spot: &crate::spots::Spot) -> Result<()> {
    let _ = reattach(g, shared);
    g.player()?.teleport_exact(Vec3::new(spot.x, spot.y, spot.z), spot.heading)
}
