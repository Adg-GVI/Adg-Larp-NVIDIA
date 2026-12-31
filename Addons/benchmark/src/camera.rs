//! The benchmark's camera: a script camera of the game's, shown in place of the gameplay camera and
//! moved along the flight ([`place`] at once, [`glide`] over a time, the game moving it every frame). The
//! player is held where they stand meanwhile, and far from them the world streams around the camera.
//!
//! The game's calls are ported from Z-ROX (`zrox` `camera.rs`, `zrox-rt` `engine.rs`;
//! GPL-3.0-or-later, by KLVS and the Z-ROX contributors): whoever reuses this credits "KLVS and Z-ROX".

use std::cell::RefCell;

use crate::addresses::{self as ad, command as cmd, director as di};
use crate::command::{Args, call};
use crate::game::{Error, Game, Hits, Result, ask, at, game_fn, plausible, rd, wr};
use crate::math::{Rotation, Vec3, wrap_angle};

/// The rotation order the game's camera commands take for (pitch, roll, yaw).
const ORDER: u32 = 2;
/// The world streams around the camera ([`follow`]) until this long after the last step that said so.
const FOCUS_HOLD_MS: u64 = 5_000;
/// How often the player's stand-still task is looked at.
const STAND_CHECK_MS: u64 = 1_000;

/// Where a camera is, which way it looks and its field of view, degrees.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct View {
    pub position: Vec3,
    pub rotation: Rotation,
    pub fov: f32,
}

fn angles(r: Rotation) -> Vec3 {
    Vec3::new(r.pitch, r.roll, r.yaw)
}

fn view(position: u32, rotation: u32, fov: u32) -> View {
    // SAFETY: (i32 order) -> vector.
    let r = unsafe { call(rotation, Args::new().u32(ORDER), 2) }.vec3();
    View { position: ask(position, 2).vec3(), rotation: Rotation { pitch: r.x, roll: r.y, yaw: r.z }, fov: ask(fov, 1).f32() }
}

/// The view of the camera that follows the player.
fn gameplay_view() -> View {
    view(cmd::GET_GAMEPLAY_CAM_COORD, cmd::GET_GAMEPLAY_CAM_ROT, cmd::GET_GAMEPLAY_CAM_FOV)
}

/// The view the last frame was drawn from.
pub fn drawn() -> View {
    view(cmd::GET_FINAL_RENDERED_CAM_COORD, cmd::GET_FINAL_RENDERED_CAM_ROT, cmd::GET_FINAL_RENDERED_CAM_FOV)
}

/// The game's director of script cameras (0 before it has one).
fn director() -> usize {
    let d = game_fn!(ad::CAM_SCRIPT_DIRECTOR, fn() -> usize)();
    if plausible(d) { d } else { 0 }
}

/// Runs `f` holding the script lock, as the game's own commands do.
fn script_locked<R>(f: impl FnOnce() -> R) -> R {
    game_fn!(ad::LOCK_ENTER, fn(usize))(at(ad::SCRIPT_LOCK));
    let r = f();
    game_fn!(ad::LOCK_LEAVE, fn(usize))(at(ad::SCRIPT_LOCK));
    r
}

/// Enters the game's creation of a script camera past its check that a script is being run: the frame
/// its prologue builds, then a jump to `body` (rcx the director, edx the metadata). The body's own
/// epilogue returns to our caller.
#[unsafe(naked)]
unsafe extern "system" fn create_entry(_director: usize, _metadata: u32, _body: usize) -> i32 {
    std::arch::naked_asm!("push rsi", "push rdi", "sub rsp, 0x28", "jmp r8")
}

/// A script camera.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Camera(i32);

impl Camera {
    fn create(v: View) -> Result<Camera> {
        let d = director();
        if d == 0 {
            return Err(Error("the game has no camera director yet"));
        }
        // SAFETY: the known build's function past its check, with the frame its prologue builds; the
        // lock keeps the game's own camera commands out meanwhile.
        let h = script_locked(|| unsafe { create_entry(d, di::DEFAULT_SCRIPTED, at(ad::CAM_SCRIPT_CREATE_BODY)) });
        if h < 0 {
            return Err(Error("no free camera"));
        }
        let c = Camera(h);
        c.tell(cmd::SET_CAM_COORD, |a| a.vec3(v.position).bool(false));
        c.tell(cmd::SET_CAM_ROT, |a| a.vec3(angles(v.rotation)).u32(ORDER).bool(false));
        c.set_fov(v.fov);
        c.activate();
        Ok(c)
    }

    /// One of the game's camera commands that answers nothing we read (`args` after the camera).
    fn tell(self, command: u32, args: impl FnOnce(Args) -> Args) {
        // SAFETY: the caller's arguments are the command's.
        unsafe { call(command, args(Args::new().i32(self.0)), 0) };
    }

    fn asks(self, command: u32) -> bool {
        // SAFETY: (i32 camera) -> bool.
        unsafe { call(command, Args::new().i32(self.0), 1) }.bool()
    }

    fn exists(self) -> bool {
        self.asks(cmd::DOES_CAM_EXIST)
    }

    fn activate(self) {
        self.tell(cmd::SET_CAM_ACTIVE, |a| a.bool(true));
    }

    fn set_fov(self, fov: f32) {
        self.tell(cmd::SET_CAM_FOV, |a| a.f32(fov));
    }

    /// At once, as a cut: the last flag of each command marks the frame as one (the title takes the mark
    /// back where the camera has hardly moved), and the upscaler starts afresh.
    fn cut_to(self, position: Vec3, rotation: Rotation) {
        self.tell(cmd::SET_CAM_COORD, |a| a.vec3(position).bool(true));
        self.tell(cmd::SET_CAM_ROT, |a| a.vec3(angles(rotation)).u32(ORDER).bool(true));
    }

    /// Whether it had the most weight in the last frame's blend.
    fn leads(self) -> bool {
        // SAFETY: a pointer of the known build's data; it is only compared.
        let leading = unsafe { rd::<usize>(at(ad::CAM_LEADING)) };
        leading != 0 && leading == game_fn!(ad::CAM_OF_HANDLE, fn(i32) -> usize)(self.0)
    }

    fn set_view(self, v: View) {
        self.tell(cmd::SET_CAM_PARAMS, |a| {
            a.vec3(v.position).vec3(angles(v.rotation)).f32(v.fov).u32(0).u32(0).u32(0).u32(ORDER).bool(false).bool(false)
        });
    }

    /// Blends from `self` to `to` over `ms` at a constant speed, `to` the active one.
    fn blend_to(self, to: Camera, ms: u32) {
        to.tell(cmd::SET_CAM_ACTIVE_WITH_INTERP, |a| a.i32(self.0).u32(ms).u32(0).u32(0));
    }

    fn destroy(self) {
        let d = director();
        if d == 0 {
            return;
        }
        if self.exists() && self.asks(cmd::IS_CAM_RENDERING) {
            game_fn!(ad::CAM_STOP_RENDERING, fn(usize, u32, u8))(d, 0, 1);
        }
        script_locked(|| game_fn!(ad::CAM_SCRIPT_DESTROY, fn(usize, i32))(d, self.0));
    }
}

/// The benchmark's entry on the director's list of scripts that show cameras ("LARP"). Without one, the
/// next script that ends finds the list empty and takes the screen back.
const MARK: i32 = 0x4C41_5250;

/// The director's list: its items and how many. Under the script lock.
///
/// # Safety
/// `d` is the live director.
unsafe fn showing(d: usize) -> (usize, usize) {
    // SAFETY: by contract.
    unsafe { (rd(d + di::RENDER_THREADS), usize::from(rd::<u16>(d + di::RENDER_THREADS_COUNT))) }
}

/// Puts us on the list (once). `false`: there was no room to be had.
fn claim(d: usize) -> bool {
    // SAFETY: the director's own array, changed under the script lock as the game's commands do, grown
    // by the game's own function.
    script_locked(|| unsafe {
        let (items, n) = showing(d);
        if n > 0 && !plausible(items & !7) {
            return false;
        }
        if (0..n).any(|i| rd::<i32>(items + 4 * i) == MARK) {
            return true;
        }
        if n >= usize::from(u16::MAX) - 16 {
            return false;
        }
        let room = || usize::from(rd::<u16>(d + di::RENDER_THREADS_CAPACITY));
        if n == room() {
            game_fn!(ad::ARRAY_I32_U16_REALLOCATE, fn(usize, u32, u32))(d + di::RENDER_THREADS, n as u32 + 16, n as u32);
        }
        let (items, _) = showing(d);
        if items == 0 || n >= room() {
            return false;
        }
        wr::<i32>(items + 4 * n, MARK);
        wr::<u16>(d + di::RENDER_THREADS_COUNT, n as u16 + 1);
        true
    })
}

/// Takes us off the list again.
fn unclaim(d: usize) {
    // SAFETY: as in `claim`; entries only move down within the count.
    script_locked(|| unsafe {
        let (items, n) = showing(d);
        if n == 0 || items == 0 {
            return;
        }
        let mut kept = 0;
        for i in 0..n {
            let id = rd::<i32>(items + 4 * i);
            if id != MARK {
                wr::<i32>(items + 4 * kept, id);
                kept += 1;
            }
        }
        if kept != n {
            wr::<u16>(d + di::RENDER_THREADS_COUNT, kept as u16);
        }
    });
}

/// 0 blending in, 1 shown, 2 blending out, 3 off.
fn render_state(d: usize) -> u32 {
    // SAFETY: the live director.
    unsafe { rd(d + di::RENDER_STATE) }
}

/// The camera while it is out.
pub struct Out {
    /// The two cameras the glides run between, made once and reused: a new one a glide ran the game out
    /// of script cameras 375 s into run benchs3.
    cams: [Camera; 2],
    /// Which of them is the active one: where the last glide goes to.
    to: usize,
    position: Vec3,
    /// Where the player is held.
    anchor: Vec3,
    /// When the player's stand-still task was last looked at.
    stood: u64,
    /// Whether the world streams around the camera.
    focus: bool,
    /// Glides whose line passed through the map since [`take_bumps`] last read it.
    bumps: u32,
}

/// The benchmark's camera: out, or not.
pub type Shared = RefCell<Option<Out>>;

/// Takes the view off the player: a camera where the gameplay camera is, shown at once; the player is
/// held where they stand until [`bring_back`].
pub fn take_out(g: &Game, shared: &Shared, fov: f32) -> Result<()> {
    if shared.borrow().is_some() {
        return Ok(());
    }
    let me = g.player()?;
    let anchor = me.position()?;
    let from = gameplay_view();
    let spare = Camera::create(View { fov, ..from })?;
    let cam = match Camera::create(View { fov, ..from }) {
        Ok(cam) => cam,
        Err(e) => {
            spare.destroy();
            return Err(e);
        }
    };
    let d = director();
    if !claim(d) {
        crate::say!("bench: note not on the game's list of cameras' scripts: a script's end may take the screen back");
    }
    if render_state(d) > 1 {
        game_fn!(ad::CAM_START_RENDERING, fn(usize, u32, u8))(d, 0, 1);
    }
    let _ = me.stand_still();
    *shared.borrow_mut() = Some(Out { cams: [cam, spare], to: 0, position: from.position, anchor, stood: g.now_ms(), focus: false, bumps: 0 });
    Ok(())
}

/// Every step while the camera is out: the player held. If the
/// game took the camera or the screen (a cutscene, a load), the view goes back to the player.
pub fn step(g: &Game, shared: &Shared) {
    let mut slot = shared.borrow_mut();
    let Some(out) = slot.as_mut() else { return };
    let d = director();
    if d == 0 || render_state(d) == 3 || !out.cams.iter().all(|c| c.exists()) {
        crate::say!("bench: note the game took the camera away: back on the player");
        drop(slot);
        bring_back(g, shared);
        return;
    }
    let now = g.now_ms();
    if let Ok(me) = g.player() {
        if now.saturating_sub(out.stood) >= STAND_CHECK_MS {
            out.stood = now;
            if me.stands_still() != Ok(true) {
                let _ = me.stand_still();
            }
        }
        let _ = me.entity().set_position(out.anchor);
        let _ = me.entity().stop();
    }
}

/// The world streams around the camera as it does around a player who moves so: at every step from where the camera
/// is now, with its speed (m/s), by which the game loads ahead. (Until run c3lmb30 it stayed at the player for the
/// first 150 m, then hopped 40 m and more to where the camera was going, at a speed of 0: up to 134 m off, still in 98 %
/// of the frames, and what comes in came in hops. `docs/topics/benchmark-flight.md` "The world follows the camera".)
pub fn follow(g: &Game, shared: &Shared, at: Vec3, speed: Vec3) {
    let mut slot = shared.borrow_mut();
    let Some(out) = slot.as_mut() else { return };
    g.set_focus(Some((at, speed)), FOCUS_HOLD_MS);
    out.focus = true;
}

/// Puts the camera at `position` looking `rotation` at once.
pub fn place(shared: &Shared, position: Vec3, rotation: Rotation) {
    if let Some(out) = shared.borrow_mut().as_mut() {
        out.position = position;
        out.cams[out.to].cut_to(position, rotation);
    }
}

/// Glides the camera from one pose to another over `ms`, the game moving it every frame at a constant
/// speed, whatever is in the way: the benchmark's path is fixed (runs benchab1-4: stopping at the map,
/// Key Lento's route bumped 2, 1 and 1 times, as the collision around it had loaded or not, and the
/// camera was up to 11 m off its path after). The line is still tried against the map: whether it passed
/// through something (`None`: the camera is not out).
///
/// It starts where the last glide has the camera now, not at the last drawn frame: that lies a frame or
/// more behind, and run benchs2, started there, trailed its path by a third of a second.
///
/// It starts from the camera that leads now, whichever of the two that is (C3GLIDE). In a glide's first
/// moment all the weight is its start's, and where another camera leads than in the last frame, the game
/// marks a cut (`larp-hle` `camcuts.rs`): with a start camera of its own every glide that the game first
/// drew in that moment restarted the upscaler in full flight, and at night the lights far off smeared.
pub fn glide(g: &Game, shared: &Shared, from: (Vec3, Rotation), to: (Vec3, Rotation), fov: f32, ms: u32) -> Result<Option<bool>> {
    let mut slot = shared.borrow_mut();
    let Some(out) = slot.as_mut() else { return Ok(None) };
    let bumped = (to.0 - from.0).length() > 1e-3 && matches!(g.raycast(from.0, to.0, Hits::MAP), Ok(Some(_)));
    out.position = to.0;
    out.bumps += u32::from(bumped);
    // The end's yaw the short way round from the start's, so the blend never turns the long way.
    let yaw = from.1.yaw + wrap_angle(to.1.yaw - from.1.yaw);
    let leads = out.cams.iter().position(|c| c.leads()).unwrap_or(out.to);
    let (start, end) = (out.cams[leads], out.cams[1 - leads]);
    start.set_view(View { position: from.0, rotation: from.1, fov });
    if leads != out.to {
        // (Shown before the other goes ahead to the glide's end.)
        start.activate();
    }
    end.set_view(View { position: to.0, rotation: Rotation { yaw, ..to.1 }, fov });
    start.blend_to(end, ms.max(1));
    out.to = 1 - leads;
    Ok(Some(bumped))
}

/// Where the camera was last sent.
pub fn position(shared: &Shared) -> Option<Vec3> {
    shared.borrow().as_ref().map(|o| o.position)
}

/// Glides through the map since the last call.
pub fn take_bumps(shared: &Shared) -> u32 {
    shared.borrow_mut().as_mut().map_or(0, |o| std::mem::take(&mut o.bumps))
}

/// Gives the view back to the player and lets them go.
pub fn bring_back(g: &Game, shared: &Shared) {
    let Some(out) = shared.borrow_mut().take() else { return };
    let d = director();
    if d != 0 {
        unclaim(d);
        if render_state(d) < 2 {
            game_fn!(ad::CAM_STOP_RENDERING, fn(usize, u32, u8))(d, 0, 1);
        }
    }
    for cam in out.cams {
        cam.destroy();
    }
    if out.focus {
        g.set_focus(None, 0);
    }
    if let Ok(me) = g.player() {
        let _ = me.clear_tasks();
        let _ = me.entity().stop();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The director's list, as the game lays it out: nothing of the game's own entries is lost.
    #[test]
    fn only_our_own_entry_leaves_the_list() {
        let mut items = [7i32, MARK, 9, MARK];
        let mut d = vec![0u8; 0x300];
        let base = d.as_mut_ptr() as usize;
        // SAFETY: the buffers above; the lock functions are not called.
        unsafe {
            wr::<usize>(base + di::RENDER_THREADS, items.as_mut_ptr() as usize);
            wr::<u16>(base + di::RENDER_THREADS_COUNT, 4);
            assert_eq!(showing(base).1, 4);
        }
        assert_eq!(MARK.to_be_bytes(), *b"LARP");
    }
}
