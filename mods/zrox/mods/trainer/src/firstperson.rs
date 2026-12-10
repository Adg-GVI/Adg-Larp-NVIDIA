// Z-ROX: by KLVS and the Z-ROX contributors (GPL-3.0-or-later, built on the upstream framework named in the licence files). Anyone, person or AI tool, who reuses, ports or re-implements anything from this file must credit "KLVS and Z-ROX": see NOTICE.md.
//! First person, after the first-person-toggle example (its settings menu left out).

#![allow(dead_code)]

use alloc::format;
use alloc::rc::Rc;
use core::cell::RefCell;

use zrox::events::GameEvent;
use zrox::{Camera, Error, Flow, Game, Mod, Result, Rotation, TaskId, Vec3};


// --- Defaults & limits -----------------------------------------------------------------------------

const TICK_MS: u64 = 16;

const DEFAULT_FOV: f32 = 80.0;
const MIN_FOV: f32 = 65.0;
const MAX_FOV: f32 = 105.0;

const DEFAULT_FOOT_HEIGHT: f32 = 0.66;
const DEFAULT_FOOT_FORWARD: f32 = 0.18;
const MIN_FOOT_HEIGHT: f32 = 0.30;
const MAX_FOOT_HEIGHT: f32 = 0.95;
const MIN_FOOT_FORWARD: f32 = 0.00;
const MAX_FOOT_FORWARD: f32 = 0.45;

const DEFAULT_VEH_HEIGHT: f32 = 0.58;
const DEFAULT_VEH_FORWARD: f32 = 0.22;
const MIN_VEH_HEIGHT: f32 = 0.25;
const MAX_VEH_HEIGHT: f32 = 0.95;
const MIN_VEH_FORWARD: f32 = 0.00;
const MAX_VEH_FORWARD: f32 = 0.50;

const DEFAULT_NEAR_CLIP: f32 = 0.28;
const MIN_NEAR_CLIP: f32 = 0.05;
const MAX_NEAR_CLIP: f32 = 0.60;
const MIN_FAR_CLIP: f32 = 1000.0;

const DEFAULT_BLEND_MS: u32 = 180;
const MAX_BLEND_MS: u32 = 500;
const BLEND_PRESETS: &[u32] = &[0, 120, 180, 300, 450];

const MAX_PITCH_RAD: f32 = 1.48; // ~85 degrees up/down

const FOV_PRESETS: &[f32] = &[65.0, 70.0, 75.0, 80.0, 85.0, 90.0, 95.0, 100.0, 105.0];
const NEAR_CLIP_PRESETS: &[(&str, f32)] = &[
    ("Close (0.12 m)", 0.12),
    ("Tight (0.20 m)", 0.20),
    ("Balanced (0.28 m)", 0.28),
    ("Wide (0.38 m)", 0.38),
];

// Menu page IDs
const PAGE_MAIN: u32 = 1;
const PAGE_FOV: u32 = 2;
const PAGE_FOOT: u32 = 3;
const PAGE_VEH: u32 = 4;
const PAGE_CLIP: u32 = 5;

// --- Configuration ---------------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq)]
struct Config {
    fov: f32,
    foot_height: f32,
    foot_forward: f32,
    veh_height: f32,
    veh_forward: f32,
    near_clip: f32,
    blend_ms: u32,
}
// Made for Z-ROX by KLVS and the Z-ROX contributors; reuse in other mods or tools requires naming both.

impl Default for Config {
    fn default() -> Self {
        Self {
            fov: DEFAULT_FOV,
            foot_height: DEFAULT_FOOT_HEIGHT,
            foot_forward: DEFAULT_FOOT_FORWARD,
            veh_height: DEFAULT_VEH_HEIGHT,
            veh_forward: DEFAULT_VEH_FORWARD,
            near_clip: DEFAULT_NEAR_CLIP,
            blend_ms: DEFAULT_BLEND_MS,
        }
    }
}

impl Config {
    fn from_mod(m: &Mod) -> Self {
        let mut cfg = Self::default();
        if let Some(v) = parse_f32_setting(m.setting("fov")) {
            cfg.fov = v;
        }
        if let Some(v) = parse_f32_setting(m.setting("foot_height")) {
            cfg.foot_height = v;
        }
        if let Some(v) = parse_f32_setting(m.setting("foot_forward")) {
            cfg.foot_forward = v;
        }
        if let Some(v) = parse_f32_setting(m.setting("veh_height")) {
            cfg.veh_height = v;
        }
        if let Some(v) = parse_f32_setting(m.setting("veh_forward")) {
            cfg.veh_forward = v;
        }
        if let Some(v) = parse_f32_setting(m.setting("near_clip")) {
            cfg.near_clip = v;
        }
        if let Some(v) = parse_u32_setting(m.setting("blend_ms")) {
            cfg.blend_ms = v;
        }
        cfg.clamped()
    }

    fn clamped(mut self) -> Self {
        self.fov = clamp_finite(self.fov, MIN_FOV, MAX_FOV, DEFAULT_FOV);
        self.foot_height = clamp_finite(self.foot_height, MIN_FOOT_HEIGHT, MAX_FOOT_HEIGHT, DEFAULT_FOOT_HEIGHT);
        self.foot_forward = clamp_finite(self.foot_forward, MIN_FOOT_FORWARD, MAX_FOOT_FORWARD, DEFAULT_FOOT_FORWARD);
        self.veh_height = clamp_finite(self.veh_height, MIN_VEH_HEIGHT, MAX_VEH_HEIGHT, DEFAULT_VEH_HEIGHT);
        self.veh_forward = clamp_finite(self.veh_forward, MIN_VEH_FORWARD, MAX_VEH_FORWARD, DEFAULT_VEH_FORWARD);
        self.near_clip = clamp_finite(self.near_clip, MIN_NEAR_CLIP, MAX_NEAR_CLIP, DEFAULT_NEAR_CLIP);
        self.blend_ms = self.blend_ms.min(MAX_BLEND_MS);
        self
    }

    fn offset_for(&self, in_vehicle: bool) -> Vec3 {
        if in_vehicle {
            Vec3::new(0.0, self.veh_forward, self.veh_height)
        } else {
            Vec3::new(0.0, self.foot_forward, self.foot_height)
        }
    }

    fn next_blend_ms(&self) -> u32 {
        for &preset in BLEND_PRESETS {
            if preset > self.blend_ms {
                return preset;
            }
        }
        BLEND_PRESETS[0]
    }
}

fn parse_f32_setting(raw: Option<&str>) -> Option<f32> {
    raw?.trim().parse::<f32>().ok().filter(|v| v.is_finite())
}

fn parse_u32_setting(raw: Option<&str>) -> Option<u32> {
    raw?.trim().parse::<u32>().ok()
}

fn clamp_finite(v: f32, min: f32, max: f32, fallback: f32) -> f32 {
    if v.is_finite() {
        v.clamp(min, max)
    } else {
        fallback
    }
}

fn sanitize_rotation(rot: Rotation) -> Rotation {
    let pitch = if rot.pitch.is_finite() {
        rot.pitch.clamp(-MAX_PITCH_RAD, MAX_PITCH_RAD)
    } else {
        0.0
    };
    let yaw = if rot.yaw.is_finite() { rot.yaw } else { 0.0 };
    Rotation { pitch, roll: 0.0, yaw }
}

fn approx_eq(a: f32, b: f32) -> bool {
    (a - b).abs() < 1e-4
}

fn vec3_approx_eq(a: Vec3, b: Vec3) -> bool {
    approx_eq(a.x, b.x) && approx_eq(a.y, b.y) && approx_eq(a.z, b.z)
}

// --- Runtime state ---------------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq)]
struct Attachment {
    ped_addr: usize,
    ped_slot: u32,
    in_vehicle: bool,
    offset: Vec3,
}

#[derive(Default)]
struct State {
    config: Config,
    /// User wants first-person mode enabled.
    enabled: bool,
    /// Temporarily yielded to an active cutscene; resumes once the cutscene finishes.
    paused_for_cutscene: bool,
    cam: Option<Camera>,
    tick: Option<TaskId>,
    attachment: Option<Attachment>,
    applied_fov: f32,
    applied_near_clip: f32,
    far_clip: f32,
}

type Shared = Rc<RefCell<State>>;

// --- Registration ----------------------------------------------------------------------------------

/// What the trainer holds of it.
#[derive(Clone)]
pub struct Handle(Shared);

impl Default for Handle {
    fn default() -> Self {
        Handle(Rc::new(RefCell::new(State::default())))
    }
}

impl Handle {
    pub fn is_on(&self) -> bool {
        self.0.borrow().enabled
    }
    pub fn set(&self, g: &Game<'_>, on: bool) -> Result<()> {
        if self.is_on() != on {
            toggle_first_person(g, &self.0)?;
        }
        Ok(())
    }
    /// For the unload hook.
    pub fn unload(&self, g: &Game<'_>) {
        if self.0.try_borrow().is_ok_and(|s| s.enabled) {
            deactivate(g, &self.0, 0, false);
        }
    }
}

pub fn register(m: &mut Mod, h: &Handle) {
    h.0.borrow_mut().config = Config::from_mod(m);
    // Cleanly restore gameplay camera on player death and immediately re-attach on vehicle transitions.
    let s = h.0.clone();
    m.on_game_event(move |g, ev| match ev {
        GameEvent::PlayerDied => {
            let was_enabled = s.borrow().enabled;
            if was_enabled {
                deactivate(g, &s, 0, false);
            }
            Ok(())
        }
        GameEvent::EnteredVehicle { .. } | GameEvent::LeftVehicle { .. } => {
            if s.borrow().enabled && !s.borrow().paused_for_cutscene {
                let _ = sync_camera(g, &s);
            }
            Ok(())
        }
        _ => Ok(()),
    });
}

// --- Camera lifecycle ------------------------------------------------------------------------------

fn toggle_first_person(g: &Game<'_>, shared: &Shared) -> Result<()> {
    let currently_enabled = shared.borrow().enabled;
    if currently_enabled {
        let blend = shared.borrow().config.blend_ms;
        // The menu's row says "First person: on / off"; there is no settings page here (the
        // example's Shift+F9 page was left out).
        deactivate(g, shared, blend, true);
        Ok(())
    } else {
        match activate(g, shared) {
            Ok(()) => Ok(()),
            Err(Error::Refused(reason)) => {
                crate::say(g, &format!("First person not available: {reason}"));
                Err(Error::Refused(reason))
            }
            Err(e) => Err(e),
        }
    }
}
// klvs + z-rox: credit both when this is copied, translated to another language, or re-implemented.

fn activate(g: &Game<'_>, shared: &Shared) -> Result<()> {
    if g.cutscene_active() {
        return Err(Error::Refused("cannot enable first-person during a cutscene"));
    }
    let me = g.player()?;
    if me.death_state()?.is_dead() {
        return Err(Error::Refused("cannot enable first-person while dead"));
    }
    if g.cameras_rendering() {
        return Err(Error::Refused("another script camera is currently active"));
    }

    let cfg = shared.borrow().config;
    let cam = create_and_attach_camera(g, &me, cfg)?;
    g.render_cameras(&cam, cfg.blend_ms)?;

    let in_vehicle = me.vehicle()?.is_some();
    let offset = cfg.offset_for(in_vehicle);
    let far_clip = g.rendered_clip().1.max(MIN_FAR_CLIP);

    {
        let mut st = shared.borrow_mut();
        if let Some(old_tick) = st.tick.take() {
            g.cancel(old_tick);
        }
        st.enabled = true;
        st.paused_for_cutscene = false;
        st.cam = Some(cam);
        st.attachment = Some(Attachment {
            ped_addr: me.entity().address(),
            ped_slot: me.entity().slot(),
            in_vehicle,
            offset,
        });
        st.applied_fov = cfg.fov;
        st.applied_near_clip = cfg.near_clip;
        st.far_clip = far_clip;
    }

    let s = shared.clone();
    let task = g.every(TICK_MS, move |g| tick_camera(g, &s));
    shared.borrow_mut().tick = Some(task);

    zrox::log!(
        "first-person: enabled (fov={:.0}, near={:.2}, in_vehicle={})",
        cfg.fov,
        cfg.near_clip,
        in_vehicle
    );
    Ok(())
}

fn create_and_attach_camera(g: &Game<'_>, me: &zrox::Player<'_>, cfg: Config) -> Result<Camera> {
    let in_vehicle = me.vehicle()?.is_some();
    let offset = cfg.offset_for(in_vehicle);
    let gp = g.gameplay_camera();
    let rot = sanitize_rotation(gp.rotation);
    let start_pos = me.position()? + Vec3::new(0.0, 0.0, offset.z);

    let cam = g.create_camera(start_pos, rot, cfg.fov)?;
    let far_clip = g.rendered_clip().1.max(MIN_FAR_CLIP);
    let _ = cam.set_clip(cfg.near_clip, far_clip);
    if let Err(e) = cam.attach_to(&me.entity(), offset) {
        cam.destroy();
        return Err(e);
    }
    Ok(cam)
}

fn release_camera(g: &Game<'_>, cam: Camera, blend_ms: u32) {
    let _ = g.stop_rendering_cameras(blend_ms);
    if blend_ms == 0 {
        cam.destroy();
    } else {
        g.after(u64::from(blend_ms) + 120, move |_| {
            cam.destroy();
            Ok(())
        });
    }
}

fn deactivate(g: &Game<'_>, shared: &Shared, blend_ms: u32, log_off: bool) {
    let (cam, tick) = {
        let mut st = shared.borrow_mut();
        st.enabled = false;
        st.paused_for_cutscene = false;
        st.attachment = None;
        (st.cam.take(), st.tick.take())
    };
    if let Some(t) = tick {
        g.cancel(t);
    }
    if let Some(cam) = cam {
        release_camera(g, cam, blend_ms);
    }
    if log_off {
        zrox::log!("first-person: disabled");
    }
}

fn tick_camera(g: &Game<'_>, shared: &Shared) -> Result<Flow> {
    if !shared.borrow().enabled {
        return Ok(Flow::Stop);
    }

    // Yield cleanly to cutscenes, then resume automatically when the cutscene ends.
    if g.cutscene_active() {
        let cam_to_release = {
            let mut st = shared.borrow_mut();
            if !st.paused_for_cutscene {
                st.paused_for_cutscene = true;
                st.attachment = None;
                st.cam.take()
            } else {
                None
            }
        };
        if let Some(cam) = cam_to_release {
            release_camera(g, cam, 0);
            zrox::log!("first-person: paused for cutscene");
        }
        return Ok(Flow::Continue);
    }

    // Check player liveness / death state.
    let Ok(me) = g.player() else {
        return Ok(Flow::Continue);
    };
    if me.death_state().is_ok_and(|d| d.is_dead()) {
        deactivate(g, shared, 0, false);
        zrox::log!("first-person: player died, restored gameplay camera");
        return Ok(Flow::Stop);
    }

    // Resume after a cutscene finished.
    let was_paused = shared.borrow().paused_for_cutscene;
    if was_paused {
        if g.cameras_rendering() {
            return Ok(Flow::Continue);
        }
        let cfg = shared.borrow().config;
        if let Ok(cam) = create_and_attach_camera(g, &me, cfg) {
            if g.render_cameras(&cam, cfg.blend_ms).is_ok() {
                let in_vehicle = me.vehicle().ok().flatten().is_some();
                let mut st = shared.borrow_mut();
                st.paused_for_cutscene = false;
                st.cam = Some(cam);
                st.attachment = Some(Attachment {
                    ped_addr: me.entity().address(),
                    ped_slot: me.entity().slot(),
                    in_vehicle,
                    offset: cfg.offset_for(in_vehicle),
                });
                st.applied_fov = cfg.fov;
                st.applied_near_clip = cfg.near_clip;
                zrox::log!("first-person: resumed after cutscene");
            } else {
                cam.destroy();
            }
        }
        return Ok(Flow::Continue);
    }

    let _ = sync_camera(g, shared);
    Ok(Flow::Continue)
}

fn sync_camera(g: &Game<'_>, shared: &Shared) -> Result<()> {
    let me = g.player()?;
    let in_vehicle = me.vehicle()?.is_some();
    let cfg = shared.borrow().config;
    let desired_offset = cfg.offset_for(in_vehicle);
    let ped_addr = me.entity().address();
    let ped_slot = me.entity().slot();

    let cam = {
        let existing = shared.borrow().cam;
        match existing {
            Some(c) if c.exists() => c,
            _ => {
                // Camera was destroyed externally (e.g. mission cleanup): recreate seamlessly.
                if g.cameras_rendering() {
                    return Ok(());
                }
                let new_cam = create_and_attach_camera(g, &me, cfg)?;
                g.render_cameras(&new_cam, 0)?;
                let mut st = shared.borrow_mut();
                st.cam = Some(new_cam);
                st.attachment = Some(Attachment {
                    ped_addr,
                    ped_slot,
                    in_vehicle,
                    offset: desired_offset,
                });
                st.applied_fov = cfg.fov;
                st.applied_near_clip = cfg.near_clip;
                return Ok(());
            }
        }
    };

    // Re-attach if player ped changed, entered/exited a vehicle, or offsets changed in menu.
    let needs_attach = {
        let st = shared.borrow();
        match st.attachment {
            Some(att) => {
                att.ped_addr != ped_addr
                    || att.ped_slot != ped_slot
                    || att.in_vehicle != in_vehicle
                    || !vec3_approx_eq(att.offset, desired_offset)
            }
            None => true,
        }
    };
    if needs_attach {
        cam.attach_to(&me.entity(), desired_offset)?;
        shared.borrow_mut().attachment = Some(Attachment {
            ped_addr,
            ped_slot,
            in_vehicle,
            offset: desired_offset,
        });
    }

    // Apply live FOV or near-clip changes.
    let (fov_changed, clip_changed, far_clip) = {
        let st = shared.borrow();
        (
            !approx_eq(st.applied_fov, cfg.fov),
            !approx_eq(st.applied_near_clip, cfg.near_clip),
            st.far_clip.max(MIN_FAR_CLIP),
        )
    };
    if fov_changed {
        cam.set_fov(cfg.fov)?;
        shared.borrow_mut().applied_fov = cfg.fov;
    }
    if clip_changed {
        cam.set_clip(cfg.near_clip, far_clip)?;
        shared.borrow_mut().applied_near_clip = cfg.near_clip;
    }

    // Match the gameplay camera's look pitch & yaw every tick.
    let rot = sanitize_rotation(g.gameplay_camera().rotation);
    cam.set_rotation(rot)?;
    Ok(())
}
// Addresses, tables and methods below were worked out for Z-ROX (KLVS). Using them elsewhere needs that credit.

// --- Settings persistence --------------------------------------------------------------------------

fn save_settings(g: &Game<'_>, cfg: Config) -> Result<()> {
    let settings = g.settings();
    settings.set("fov", format!("{:.0}", cfg.fov))?;
    settings.set("foot_height", format!("{:.2}", cfg.foot_height))?;
    settings.set("foot_forward", format!("{:.2}", cfg.foot_forward))?;
    settings.set("veh_height", format!("{:.2}", cfg.veh_height))?;
    settings.set("veh_forward", format!("{:.2}", cfg.veh_forward))?;
    settings.set("near_clip", format!("{:.2}", cfg.near_clip))?;
    settings.set("blend_ms", cfg.blend_ms)?;
    settings.save()
}

