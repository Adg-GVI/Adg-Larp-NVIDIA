// C3FPV: from Villain-FPV v1.4.0 (https://github.com/Villain-GH/Villain-FPV,
// GPL-3.0-or-later), changed for larp (docs/topics/fpv.md; credits in Addons/first-person/CREDITS.md).
//! The add-on's own menu: the live settings of the gauges, the gears, the camera and the mirrors.
//!
//! C3MENU3: this file has its state, its keys and what a change does; `rows` says what stands
//! on it, and `screen` draws that on its own layer in larp's look and has the mouse
//! (docs/topics/ui.md "The first-person menu").
//!
//! Opens/closes with its key (`menu_key`, F9 by default) or `Hold D-Pad Down + RB` (gamepad) during gameplay.
//! Supports full mouse cursor interaction (click tabs/toggles/color swatches, drag sliders,
//! scroll wheel), `WASD` + `Q`/`E` (+ arrows/Tab/Space/Enter/Esc), and gamepad D-Pad/LB/RB/A/B.
//! Automatically closes if Pause Menu, Map, Mod Shop, Cutscene, or Photo Studio opens.

use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use crate::config::{self, Config, InputMode, SpeedoLayout};
use crate::dial::Colors as DialColors;
use crate::drivecam::{self, DriveCamConfig, VehicleClass};
use crate::manual_gearbox::{self, pad};

mod rows;
mod screen;
#[cfg(test)]
pub(crate) mod tests;

pub(crate) use rows::pad_key;
pub(crate) use screen::{show, turned};

const VK_BACK: u8 = 0x08;
const VK_TAB: u8 = 0x09;
const VK_RETURN: u8 = 0x0D;
const VK_ESCAPE: u8 = 0x1B;
const VK_SPACE: u8 = 0x20;
const VK_DELETE: u8 = 0x2E;
const VK_LEFT: u8 = 0x25;
const VK_UP: u8 = 0x26;
const VK_RIGHT: u8 = 0x27;
const VK_DOWN: u8 = 0x28;

const PAD_COMBO_CHOICES: [u32; 11] = [
    0,
    pad::RB,
    pad::LB,
    pad::Y,
    pad::X,
    pad::A,
    pad::B,
    pad::LS,
    pad::RS,
    pad::UP,
    pad::VIEW,
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum BindTarget {
    MenuKey,
    RepairKey,
    VisorKey,
    MenuPad,
    RepairPad,
    VisorPad,
}

impl BindTarget {
    fn is_kb(self) -> bool {
        matches!(self, Self::MenuKey | Self::RepairKey | Self::VisorKey)
    }

    fn is_pad(self) -> bool {
        matches!(self, Self::MenuPad | Self::RepairPad | Self::VisorPad)
    }
}

/// Returns true if `vk` is allowed as a keyboard hotkey (rejects LMB/mouse buttons, modifiers,
/// Enter/Space/Esc/Backspace/Del, and unknown keys).
pub(crate) fn is_bindable_vk(vk: u8) -> bool {
    if vk == 0
        || (0x01..=0x06).contains(&vk) // LMB, RMB, Cancel, MMB, X1, X2 — never allowed
        || matches!(
            vk,
            VK_BACK
                | VK_RETURN
                | VK_ESCAPE
                | VK_SPACE
                | VK_DELETE
                | 0x10..=0x12 // Shift, Ctrl, Alt
                | 0x14 // CapsLock
                | 0x5B..=0x5D // Win / Apps
                | 0xA0..=0xA5 // L/R Shift/Ctrl/Alt
        )
    {
        return false;
    }
    let name = config::key::name(vk);
    !name.starts_with("0x") && config::key::parse(&name) == Some(vk)
}

fn cycle_pad_combo(cur: u32, dir: i32) -> u32 {
    let n = PAD_COMBO_CHOICES.len() as isize;
    let idx = PAD_COMBO_CHOICES
        .iter()
        .position(|&b| b == cur)
        .unwrap_or(0) as isize;
    PAD_COMBO_CHOICES[(idx + dir as isize).rem_euclid(n) as usize]
}

const REPEAT_DELAY: Duration = Duration::from_millis(320);
const REPEAT_RATE: Duration = Duration::from_millis(65);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum AimMirror {
    Left,
    Right,
    Rear,
}

impl AimMirror {
    fn bone_kind(self) -> crate::mirrors::BoneKind {
        match self {
            Self::Left => crate::mirrors::BoneKind::MirrorL,
            Self::Right => crate::mirrors::BoneKind::MirrorR,
            Self::Rear => crate::mirrors::BoneKind::MirrorC,
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::Left => "left mirror",
            Self::Right => "right mirror",
            Self::Rear => "rearview mirror",
        }
    }

    fn next(self) -> Self {
        match self {
            Self::Left => Self::Right,
            Self::Right => Self::Rear,
            Self::Rear => Self::Left,
        }
    }

    fn prev(self) -> Self {
        match self {
            Self::Left => Self::Rear,
            Self::Right => Self::Left,
            Self::Rear => Self::Right,
        }
    }

    fn flip_side(self) -> Self {
        match self {
            Self::Left => Self::Right,
            Self::Right => Self::Left,
            Self::Rear => Self::Left,
        }
    }

    fn angles(self, adj: crate::mirrors::MirrorAdjust) -> (f32, f32) {
        match self {
            Self::Left => (adj.left_yaw_deg, adj.left_pitch_deg),
            Self::Right => (adj.right_yaw_deg, adj.right_pitch_deg),
            Self::Rear => (adj.rear_yaw_deg, adj.rear_pitch_deg),
        }
    }
}

fn is_aim_vk(vk: u8) -> bool {
    matches!(
        vk,
        b'W' | b'A'
            | b'S'
            | b'D'
            | b'Q'
            | b'E'
            | b'R'
            | VK_UP
            | VK_DOWN
            | VK_LEFT
            | VK_RIGHT
            | VK_RETURN
            | VK_SPACE
            | VK_TAB
            | VK_BACK
            | VK_DELETE
            | VK_ESCAPE
    )
}

static OPEN: AtomicBool = AtomicBool::new(false);
static AIMING_MIRROR: AtomicBool = AtomicBool::new(false);
static MENU_VK: AtomicU32 = AtomicU32::new(crate::config::key::F9 as u32);
static VISOR_VK: AtomicU32 = AtomicU32::new(0);
static STATE: Mutex<MenuState> = Mutex::new(MenuState::new());

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Tab {
    Hud = 0,
    Colors = 1,
    Shifting = 2,
    CamFov = 3,
    Seats = 4,
    Mirrors = 5,
}

const TABS: [Tab; 6] = [
    Tab::Hud,
    Tab::Colors,
    Tab::Shifting,
    Tab::CamFov,
    Tab::Seats,
    Tab::Mirrors,
];

impl Tab {
    fn label(self) -> &'static str {
        match self {
            Self::Hud => "HUD",
            Self::Colors => "Colors",
            Self::Shifting => "Shifting",
            Self::CamFov => "Cam/FOV",
            Self::Seats => "Vehicle",
            Self::Mirrors => "Mirrors",
        }
    }

    fn next(self) -> Self {
        TABS[(self as usize + 1) % TABS.len()]
    }

    fn prev(self) -> Self {
        TABS[(self as usize + TABS.len() - 1) % TABS.len()]
    }
}

#[derive(Clone, Copy)]
struct Preset {
    name: &'static str,
    rgb: Option<[u8; 3]>,
}

const COLOR_PRESETS: [Preset; 20] = [
    Preset {
        name: "Default",
        rgb: None,
    },
    Preset {
        name: "White",
        rgb: Some([0xF5, 0xF7, 0xFA]),
    },
    Preset {
        name: "Ice",
        rgb: Some([0xB8, 0xEC, 0xFF]),
    },
    Preset {
        name: "Cyan",
        rgb: Some([0x00, 0xE5, 0xFF]),
    },
    Preset {
        name: "Sky",
        rgb: Some([0x38, 0xB6, 0xFF]),
    },
    Preset {
        name: "Electric",
        rgb: Some([0x2B, 0x7A, 0xFF]),
    },
    Preset {
        name: "Cobalt",
        rgb: Some([0x3D, 0x5A, 0xFE]),
    },
    Preset {
        name: "Indigo",
        rgb: Some([0x7C, 0x4D, 0xFF]),
    },
    Preset {
        name: "Purple",
        rgb: Some([0xB3, 0x47, 0xFF]),
    },
    Preset {
        name: "Magenta",
        rgb: Some([0xFF, 0x2E, 0xD1]),
    },
    Preset {
        name: "Hot Pink",
        rgb: Some([0xFF, 0x4D, 0x94]),
    },
    Preset {
        name: "Crimson",
        rgb: Some([0xFF, 0x17, 0x44]),
    },
    Preset {
        name: "Red",
        rgb: Some([0xF4, 0x3F, 0x3A]),
    },
    Preset {
        name: "Orange",
        rgb: Some([0xFF, 0x6D, 0x00]),
    },
    Preset {
        name: "Amber",
        rgb: Some([0xFF, 0x9E, 0x1B]),
    },
    Preset {
        name: "Gold",
        rgb: Some([0xFF, 0xC4, 0x00]),
    },
    Preset {
        name: "Yellow",
        rgb: Some([0xFF, 0xEE, 0x32]),
    },
    Preset {
        name: "Lime",
        rgb: Some([0xA6, 0xF7, 0x24]),
    },
    Preset {
        name: "Neon Green",
        rgb: Some([0x2E, 0xE8, 0x6C]),
    },
    Preset {
        name: "Mint",
        rgb: Some([0x2D, 0xF5, 0xB8]),
    },
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ColorZone {
    Low = 0,
    Mid = 1,
    Redline = 2,
    Needle = 3,
    Gear = 4,
    Nos = 5,
    Fuel = 6,
}

const COLOR_ZONES: [ColorZone; 7] = [
    ColorZone::Low,
    ColorZone::Mid,
    ColorZone::Redline,
    ColorZone::Needle,
    ColorZone::Gear,
    ColorZone::Nos,
    ColorZone::Fuel,
];

impl ColorZone {
    fn label(self) -> &'static str {
        match self {
            Self::Low => "Low RPM",
            Self::Mid => "Mid RPM",
            Self::Redline => "Redline",
            Self::Needle => "Needle",
            Self::Gear => "Gear text",
            Self::Nos => "NOS bar",
            Self::Fuel => "Fuel or charge",
        }
    }

    fn get(self, c: &DialColors) -> Option<[u8; 3]> {
        match self {
            Self::Low => c.low,
            Self::Mid => c.mid,
            Self::Redline => c.redline,
            Self::Needle => c.needle,
            Self::Gear => c.gear,
            Self::Nos => c.nos,
            Self::Fuel => c.fuel,
        }
    }

    fn set(self, c: &mut DialColors, v: Option<[u8; 3]>) {
        match self {
            Self::Low => c.low = v,
            Self::Mid => c.mid = v,
            Self::Redline => c.redline = v,
            Self::Needle => c.needle = v,
            Self::Gear => c.gear = v,
            Self::Nos => c.nos = v,
            Self::Fuel => c.fuel = v,
        }
    }

    fn fallback_rgb(self) -> [u8; 3] {
        match self {
            Self::Low => [0x5C, 0xDF, 0x82],
            Self::Mid => [0xFF, 0xC4, 0x5C],
            Self::Redline => [0xEB, 0x54, 0x47],
            Self::Needle => [0xF5, 0x47, 0x3D],
            Self::Gear => [0xF5, 0xFA, 0xFF],
            Self::Nos => [0x78, 0xBF, 0xFF],
            Self::Fuel => [0xFF, 0xC4, 0x5C],
        }
    }
}

#[derive(Clone, Copy)]
struct RepeatKey {
    held: bool,
    since: Option<Instant>,
    last_fire: Option<Instant>,
}

impl RepeatKey {
    const fn new() -> Self {
        Self {
            held: false,
            since: None,
            last_fire: None,
        }
    }

    fn step(&mut self, down: bool, now: Instant, repeatable: bool) -> bool {
        if !down {
            self.held = false;
            self.since = None;
            self.last_fire = None;
            return false;
        }
        if !self.held {
            self.held = true;
            self.since = Some(now);
            self.last_fire = Some(now);
            return true;
        }
        if !repeatable {
            return false;
        }
        if let (Some(since), Some(last)) = (self.since, self.last_fire)
            && now.duration_since(since) >= REPEAT_DELAY
            && now.duration_since(last) >= REPEAT_RATE
        {
            self.last_fire = Some(now);
            return true;
        }
        false
    }

    fn reset(&mut self) {
        self.held = false;
        self.since = None;
        self.last_fire = None;
    }
}

struct MenuState {
    tab: Tab,
    selected: usize,
    rgb_open: Option<ColorZone>,
    /// The zone the palette is for while no shades are open: the one picked last by a key or a click. (A pointer on its
    /// way down to the palette crosses other zones' rows.)
    palette: ColorZone,
    dirty: bool,
    last_edit: Option<Instant>,
    // Input edge/repeat trackers: [up, down, left, right, confirm, back, prev_tab, next_tab]
    pad_keys: [RepeatKey; 8],
    kb_keys: [RepeatKey; 8],
    kb_toggle_held: bool,
    kb_visor_held: bool,
    kb_esc_swallow: bool,
    binding: Option<BindTarget>,
    bind_wait_release: bool,
    bind_swallow_vk: u8,
    // Interactive live power-mirror aim mode (Left Stick / WASD)
    aim_mirror: Option<AimMirror>,
    aim_wait_release: bool,
    aim_swallow_vk: u8,
    aim_last_pad: Option<Instant>,
    aim_last_kb: Option<Instant>,
    aim_dirty: bool,
    aim_pad_x_held: bool,
    aim_pad_y_held: bool,
    aim_kb_r_held: bool,
    // Mouse tracking (`screen`): the left button, and what is held with it
    mouse_down: bool,
    drag: Option<screen::Drag>,
}

impl MenuState {
    const fn new() -> Self {
        Self {
            tab: Tab::Hud,
            selected: 0,
            rgb_open: None,
            palette: ColorZone::Low,
            dirty: false,
            last_edit: None,
            pad_keys: [RepeatKey::new(); 8],
            kb_keys: [RepeatKey::new(); 8],
            kb_toggle_held: false,
            kb_visor_held: false,
            kb_esc_swallow: false,
            binding: None,
            bind_wait_release: false,
            bind_swallow_vk: 0,
            aim_mirror: None,
            aim_wait_release: false,
            aim_swallow_vk: 0,
            aim_last_pad: None,
            aim_last_kb: None,
            aim_dirty: false,
            aim_pad_x_held: false,
            aim_pad_y_held: false,
            aim_kb_r_held: false,
            mouse_down: false,
            drag: None,
        }
    }

    fn reset_inputs(&mut self) {
        for k in &mut self.pad_keys {
            k.reset();
        }
        for k in &mut self.kb_keys {
            k.reset();
        }
        self.binding = None;
        self.bind_wait_release = false;
        self.bind_swallow_vk = 0;
        self.aim_mirror = None;
        self.aim_wait_release = false;
        self.aim_swallow_vk = 0;
        self.aim_last_pad = None;
        self.aim_last_kb = None;
        self.aim_dirty = false;
        self.aim_pad_x_held = false;
        self.aim_pad_y_held = false;
        self.aim_kb_r_held = false;
        self.mouse_down = false;
        self.drag = None;
    }

    fn row_count(&self) -> usize {
        match self.tab {
            Tab::Hud => 11,
            Tab::Colors => {
                if self.rgb_open.is_some() {
                    8 + 3
                } else {
                    8
                }
            }
            Tab::Shifting => 13,
            Tab::CamFov => 18,
            Tab::Seats => 19,
            Tab::Mirrors => 9,
        }
    }

    fn clamp_cursor(&mut self) {
        self.selected = self.selected.min(self.row_count() - 1);
    }

    /// Another tab, from its top.
    fn turn_to(&mut self, tab: Tab) {
        self.tab = tab;
        self.selected = 0;
        self.rgb_open = None;
        self.palette = ColorZone::Low;
        self.drag = None;
    }

    /// A key or a click picked the row: the palette is for its zone.
    fn picked(&mut self) {
        if self.tab == Tab::Colors
            && let ColorRow::Zone(zone) | ColorRow::Rgb(zone, _) = color_row_kind(self, self.selected)
        {
            self.palette = zone;
        }
    }
}

pub fn apply_config(cfg: &Config) {
    // C3MENU3: the F10 menu and the trainer's clash check show it.
    if MENU_VK.swap(u32::from(cfg.menu_key), Relaxed) != u32::from(cfg.menu_key) {
        larp_addon::keys_changed();
    }
    VISOR_VK.store(u32::from(cfg.visor_key), Relaxed);
}

pub fn is_open() -> bool {
    OPEN.load(Relaxed)
}

pub fn is_aiming_mirror() -> bool {
    OPEN.load(Relaxed) && AIMING_MIRROR.load(Relaxed)
}

/// True when PengVIn's `on_captures` should consume `vk` so it never reaches the game.
#[cfg_attr(not(unix), allow(dead_code))]
pub fn captures_key(vk: u8) -> bool {
    if vk == 0 {
        return false;
    }
    if vk == MENU_VK.load(Relaxed) as u8 || vk == VISOR_VK.load(Relaxed) as u8 {
        return true;
    }
    if is_aiming_mirror() {
        return is_aim_vk(vk);
    }
    if is_open() {
        return true;
    }
    let swallow = STATE
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .kb_esc_swallow;
    swallow && vk == VK_ESCAPE
}

pub fn toggle() {
    if OPEN.load(Relaxed) {
        close_if_open();
    } else if !crate::shop::open() && crate::drivecam::unpaused() {
        {
            let mut st = STATE.lock().unwrap_or_else(PoisonError::into_inner);
            st.reset_inputs();
            st.clamp_cursor();
        }
        OPEN.store(true, Relaxed);
        crate::platform_input::set_overlay_focus(true);
        crate::log("overlay: opened Villain-FPV settings menu");
    }
}

pub fn close_if_open() {
    if OPEN.swap(false, Relaxed) {
        AIMING_MIRROR.store(false, Relaxed);
        crate::platform_input::set_overlay_focus(false);
        let (should_save, should_save_mirrors) = {
            let mut st = STATE.lock().unwrap_or_else(PoisonError::into_inner);
            let m = st.aim_dirty;
            st.reset_inputs();
            let d = st.dirty;
            st.dirty = false;
            st.last_edit = None;
            (d, m)
        };
        if should_save {
            config::save_now();
        }
        if should_save_mirrors {
            crate::mirrors::save_now();
        }
        crate::log("overlay: closed Villain-FPV settings menu");
    }
}

#[allow(clippy::too_many_arguments)]
fn step_nav(
    st: &mut MenuState,
    up: bool,
    down: bool,
    left: bool,
    right: bool,
    confirm: bool,
    back: bool,
    prev_tab: bool,
    next_tab: bool,
    now: Instant,
) -> bool {
    if back {
        // (C3MENU3: back on the colour whose shades close, not on the row that moves up there.)
        if let Some(zone) = st.rgb_open.take() {
            st.selected = zone as usize;
            st.picked();
            return false;
        }
        return true;
    }
    if prev_tab {
        st.turn_to(st.tab.prev());
        return false;
    }
    if next_tab {
        st.turn_to(st.tab.next());
        return false;
    }
    let count = st.row_count();
    if up {
        st.selected = if st.selected == 0 {
            count - 1
        } else {
            st.selected - 1
        };
    }
    if down {
        st.selected = (st.selected + 1) % count;
    }
    if up || down {
        st.picked();
    }
    if left {
        adjust_selected(st, -1, false, now);
    }
    if right {
        adjust_selected(st, 1, false, now);
    }
    if confirm {
        adjust_selected(st, 0, true, now);
    }
    false
}

fn pick_active_mirror(start: AimMirror, dir: i32) -> Option<AimMirror> {
    let live = crate::mirrors::live_status()?;
    let mut cur = start;
    for _ in 0..3 {
        if live.bones[cur.bone_kind() as usize] == crate::mirrors::BoneStatus::Active {
            return Some(cur);
        }
        cur = if dir >= 0 { cur.next() } else { cur.prev() };
    }
    None
}

/// Filters gamepad buttons & left stick while the settings overlay is open. Navigation buttons
/// are consumed; `MENU` (Start) passes through so pausing immediately opens the game Pause Menu.
/// In Mirror Aim Mode, Left Stick smoothly aims the selected mirror (zeroed to the game) while
/// Right Stick passes straight through so you can look at the mirror.
pub fn filter_pad(buttons: u32, left_x: f32, left_y: f32, now: Instant) -> (u32, f32, f32) {
    if !is_open() {
        return (buttons, left_x, left_y);
    }
    const CAPTURED: u32 = pad::UP
        | pad::DOWN
        | pad::LEFT
        | pad::RIGHT
        | pad::A
        | pad::B
        | pad::X
        | pad::Y
        | pad::LB
        | pad::RB
        | pad::LS
        | pad::RS
        | pad::VIEW;

    let mut aim_mode_change: Option<bool> = None;
    let mut save_mirrors = false;

    let close = {
        let mut st = STATE.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(target) = st.aim_mirror {
            if st.aim_wait_release {
                if buttons & (pad::A | pad::B | pad::X) == 0 {
                    st.aim_wait_release = false;
                }
                st.aim_last_pad = Some(now);
                return (buttons & !CAPTURED, 0.0, 0.0);
            }
            let dt = st
                .aim_last_pad
                .map(|p| {
                    now.saturating_duration_since(p)
                        .as_secs_f32()
                        .clamp(0.0, 0.05)
                })
                .unwrap_or(0.016);
            st.aim_last_pad = Some(now);

            // Exit Aim Mode on A or B.
            let exit_a = st.pad_keys[4].step(buttons & pad::A != 0, now, false);
            let exit_b = st.pad_keys[5].step(buttons & pad::B != 0, now, false);
            if exit_a || exit_b {
                st.aim_mirror = None;
                st.aim_last_pad = None;
                st.aim_last_kb = None;
                save_mirrors = st.aim_dirty;
                st.aim_dirty = false;
                AIMING_MIRROR.store(false, Relaxed);
                aim_mode_change = Some(false);
                false
            } else {
                // Switch active mirror on LB / RB (cycle all 3) or Y (quick Left <-> Right swap).
                let prev_m = st.pad_keys[6].step(buttons & pad::LB != 0, now, false);
                let next_m = st.pad_keys[7].step(buttons & pad::RB != 0, now, false);
                let y_down = buttons & pad::Y != 0;
                let flip_side = y_down && !st.aim_pad_y_held;
                st.aim_pad_y_held = y_down;
                let mut cur = target;
                if flip_side && let Some(m) = pick_active_mirror(cur.flip_side(), 1) {
                    cur = m;
                    st.aim_mirror = Some(cur);
                } else if prev_m && let Some(m) = pick_active_mirror(cur.prev(), -1) {
                    cur = m;
                    st.aim_mirror = Some(cur);
                } else if next_m && let Some(m) = pick_active_mirror(cur.next(), 1) {
                    cur = m;
                    st.aim_mirror = Some(cur);
                }

                // Reset single mirror on X.
                let x_down = buttons & pad::X != 0;
                if x_down && !st.aim_pad_x_held {
                    crate::mirrors::reset_single_mirror(cur.bone_kind());
                    st.aim_dirty = false;
                }
                st.aim_pad_x_held = x_down;

                // Left Stick analog aiming (radial deadzone 0.14 + cubic fine-control curve,
                // vertical inverted so stick UP tilts reflection UP).
                let mag = (left_x * left_x + left_y * left_y).sqrt();
                if mag > 0.14 {
                    let norm = ((mag - 0.14) / 0.86).clamp(0.0, 1.0);
                    let speed = 18.0 * (0.12 * norm + 0.88 * norm * norm * norm);
                    let dyaw = (left_x / mag) * speed * dt;
                    let dpitch = -(left_y / mag) * speed * dt;
                    crate::mirrors::nudge_mirror(cur.bone_kind(), dyaw, dpitch);
                    st.aim_dirty = true;
                }

                // D-Pad 0.5-degree precision nudges (vertical inverted to match stick).
                let up = st.pad_keys[0].step(buttons & pad::UP != 0, now, true);
                let down = st.pad_keys[1].step(buttons & pad::DOWN != 0, now, true);
                let left = st.pad_keys[2].step(buttons & pad::LEFT != 0, now, true);
                let right = st.pad_keys[3].step(buttons & pad::RIGHT != 0, now, true);
                let dyaw = 0.5 * f32::from(i8::from(right) - i8::from(left));
                let dpitch = 0.5 * f32::from(i8::from(down) - i8::from(up));
                if dyaw != 0.0 || dpitch != 0.0 {
                    crate::mirrors::nudge_mirror(cur.bone_kind(), dyaw, dpitch);
                    st.aim_dirty = true;
                }
                false
            }
        } else if let Some(target) = st.binding {
            if target.is_pad() {
                if st.bind_wait_release {
                    if buttons & CAPTURED == 0 {
                        st.bind_wait_release = false;
                    }
                    return (buttons & !CAPTURED, left_x, left_y);
                }
                if buttons & pad::B != 0 {
                    st.binding = None;
                    st.pad_keys[5].held = true;
                    return (buttons & !CAPTURED, left_x, left_y);
                }
                let hands_off = config::snapshot().manual_hands_off;
                for &cand in &PAD_COMBO_CHOICES[1..] {
                    if cand != 0 && cand != hands_off && cand != pad::B && (buttons & cand != 0) {
                        match target {
                            BindTarget::MenuPad => {
                                config::update_live(|c| c.menu_button = cand, true);
                            }
                            BindTarget::RepairPad => {
                                config::update_live(|c| c.repair_button = cand, true);
                            }
                            BindTarget::VisorPad => {
                                config::update_live(|c| c.visor_button = cand, true);
                            }
                            _ => {}
                        }
                        st.binding = None;
                        st.bind_wait_release = false;
                        for k in &mut st.pad_keys {
                            k.reset();
                        }
                        return (buttons & !CAPTURED, left_x, left_y);
                    }
                }
                return (buttons & !CAPTURED, left_x, left_y);
            }
            // Keyboard bind in progress: B on gamepad cancels cleanly.
            if st.pad_keys[5].step(buttons & pad::B != 0, now, false) {
                st.binding = None;
                st.bind_wait_release = false;
            }
            return (buttons & !CAPTURED, left_x, left_y);
        } else {
            let was_aiming = st.aim_mirror.is_some();
            let up = st.pad_keys[0].step(buttons & pad::UP != 0, now, true);
            let down = st.pad_keys[1].step(buttons & pad::DOWN != 0, now, true);
            let left = st.pad_keys[2].step(buttons & pad::LEFT != 0, now, true);
            let right = st.pad_keys[3].step(buttons & pad::RIGHT != 0, now, true);
            let confirm = st.pad_keys[4].step(buttons & pad::A != 0, now, false);
            let back = st.pad_keys[5].step(buttons & pad::B != 0, now, false);
            let prev_tab = st.pad_keys[6].step(buttons & pad::LB != 0, now, false);
            let next_tab = st.pad_keys[7].step(buttons & pad::RB != 0, now, false);
            let should_close = step_nav(
                &mut st, up, down, left, right, confirm, back, prev_tab, next_tab, now,
            );
            if !was_aiming && st.aim_mirror.is_some() {
                aim_mode_change = Some(true);
            }
            should_close
        }
    };
    if save_mirrors {
        crate::mirrors::save_now();
    }
    if let Some(aiming) = aim_mode_change {
        crate::platform_input::set_aim_mode(aiming);
    }
    if close {
        close_if_open();
    }
    if is_aiming_mirror() {
        (buttons & !CAPTURED, 0.0, 0.0)
    } else {
        (buttons & !CAPTURED, left_x, left_y)
    }
}

/// Filters keyboard state for overlay toggle (`menu_key`), interactive hotkey binding, and
/// navigation (`WASD`, `Q`/`E`, arrows, `Tab`, `Space`/`Enter`, `Backspace`/`Esc`).
/// Returns `(overlay_open, vks_to_strip)`.
pub fn filter_keyboard(held_vks: &[u8], modifier_held: bool, now: Instant) -> (bool, [u8; 16]) {
    let mut strip = [0u8; 16];
    let mut sn = 0usize;
    let mut push = |vk: u8| {
        if vk != 0 && sn < strip.len() {
            strip[sn] = vk;
            sn += 1;
        }
    };

    let has = |vk: u8| !modifier_held && vk != 0 && held_vks.contains(&vk);
    let esc_down = has(VK_ESCAPE);

    // Interactive press-to-bind mode takes priority over toggle & navigation.
    if is_open() {
        let mut st = STATE.lock().unwrap_or_else(PoisonError::into_inner);
        if st.bind_swallow_vk != 0 {
            if held_vks.contains(&st.bind_swallow_vk) {
                push(st.bind_swallow_vk);
                st.kb_toggle_held = held_vks.contains(&(MENU_VK.load(Relaxed) as u8));
                return (true, strip);
            }
            st.bind_swallow_vk = 0;
        }
        if let Some(target) = st.binding {
            for &vk in held_vks {
                push(vk);
            }
            if st.bind_wait_release {
                let trigger_still_down = held_vks
                    .iter()
                    .any(|&vk| matches!(vk, VK_RETURN | VK_SPACE));
                if !trigger_still_down {
                    st.bind_wait_release = false;
                }
                return (true, strip);
            }
            if esc_down || held_vks.contains(&VK_BACK) || held_vks.contains(&VK_DELETE) {
                let clear_vk = if esc_down {
                    VK_ESCAPE
                } else if held_vks.contains(&VK_BACK) {
                    VK_BACK
                } else {
                    VK_DELETE
                };
                match target {
                    BindTarget::MenuKey => {
                        config::update_live(|c| c.menu_key = 0, true);
                    }
                    BindTarget::RepairKey => {
                        config::update_live(|c| c.repair_key = 0, true);
                    }
                    BindTarget::VisorKey => {
                        config::update_live(|c| c.visor_key = 0, true);
                    }
                    BindTarget::MenuPad => {
                        config::update_live(|c| c.menu_button = 0, true);
                    }
                    BindTarget::RepairPad => {
                        config::update_live(|c| c.repair_button = 0, true);
                    }
                    BindTarget::VisorPad => {
                        config::update_live(|c| c.visor_button = 0, true);
                    }
                }
                st.binding = None;
                st.bind_swallow_vk = clear_vk;
                if esc_down {
                    st.kb_keys[5].held = true;
                }
                return (true, strip);
            }
            if target.is_kb()
                && let Some(&vk) = held_vks.iter().find(|&&vk| is_bindable_vk(vk))
            {
                match target {
                    BindTarget::MenuKey => {
                        config::update_live(|c| c.menu_key = vk, true);
                        st.kb_toggle_held = true;
                    }
                    BindTarget::RepairKey => {
                        config::update_live(|c| c.repair_key = vk, true);
                    }
                    BindTarget::VisorKey => {
                        config::update_live(|c| c.visor_key = vk, true);
                    }
                    _ => {}
                }
                st.binding = None;
                st.bind_swallow_vk = vk;
            }
            return (true, strip);
        }
    }

    let toggle_vk = MENU_VK.load(Relaxed) as u8;
    let toggle_down = has(toggle_vk);

    let toggle_edge = {
        let mut st = STATE.lock().unwrap_or_else(PoisonError::into_inner);
        let edge = toggle_down && !st.kb_toggle_held;
        st.kb_toggle_held = toggle_down;
        if !esc_down {
            st.kb_esc_swallow = false;
        }
        edge
    };
    if toggle_down {
        push(toggle_vk);
    }
    if toggle_edge {
        toggle();
    }

    let visor_vk = VISOR_VK.load(Relaxed) as u8;
    let visor_down = has(visor_vk);
    let visor_edge = {
        let mut st = STATE.lock().unwrap_or_else(PoisonError::into_inner);
        let edge = visor_down && !st.kb_visor_held;
        st.kb_visor_held = visor_down;
        edge
    };
    if visor_down {
        push(visor_vk);
    }
    if visor_edge && !is_open() && crate::drivecam::unpaused() && !crate::shop::open() {
        crate::mirrors::toggle_seat_visor();
    }

    if !is_open() {
        let swallow_esc = STATE
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .kb_esc_swallow;
        if swallow_esc && esc_down {
            push(VK_ESCAPE);
        }
        return (false, strip);
    }

    for &vk in &[
        b'W', b'A', b'S', b'D', b'Q', b'E', b'R', VK_UP, VK_DOWN, VK_LEFT, VK_RIGHT, VK_RETURN,
        VK_SPACE, VK_TAB, VK_BACK, VK_DELETE, VK_ESCAPE,
    ] {
        if held_vks.contains(&vk) {
            push(vk);
        }
    }

    let mut aim_mode_change: Option<bool> = None;
    let mut save_mirrors = false;

    let close = {
        let mut st = STATE.lock().unwrap_or_else(PoisonError::into_inner);
        if st.aim_swallow_vk != 0 {
            if held_vks.contains(&st.aim_swallow_vk) {
                return (true, strip);
            }
            st.aim_swallow_vk = 0;
        }
        if let Some(target) = st.aim_mirror {
            if st.aim_wait_release {
                if !held_vks
                    .iter()
                    .any(|&vk| matches!(vk, VK_RETURN | VK_SPACE | VK_ESCAPE))
                {
                    st.aim_wait_release = false;
                }
                st.aim_last_kb = Some(now);
                false
            } else {
                let dt = st
                    .aim_last_kb
                    .map(|p| {
                        now.saturating_duration_since(p)
                            .as_secs_f32()
                            .clamp(0.0, 0.05)
                    })
                    .unwrap_or(0.016);
                st.aim_last_kb = Some(now);

                let exit_key = if has(VK_RETURN) {
                    Some(VK_RETURN)
                } else if has(VK_SPACE) {
                    Some(VK_SPACE)
                } else if esc_down {
                    Some(VK_ESCAPE)
                } else {
                    None
                };
                if let Some(ek) = exit_key {
                    st.aim_mirror = None;
                    st.aim_last_kb = None;
                    st.aim_last_pad = None;
                    st.aim_swallow_vk = ek;
                    st.kb_keys[4].held = true;
                    st.kb_keys[5].held = true;
                    save_mirrors = st.aim_dirty;
                    st.aim_dirty = false;
                    AIMING_MIRROR.store(false, Relaxed);
                    aim_mode_change = Some(false);
                } else {
                    let mut cur = target;
                    let r_down = has(b'R');
                    let flip_side = r_down && !st.aim_kb_r_held;
                    st.aim_kb_r_held = r_down;
                    let prev_m = st.kb_keys[6].step(has(b'Q'), now, false);
                    let next_m = st.kb_keys[7].step(has(b'E') || has(VK_TAB), now, false);
                    if flip_side && let Some(m) = pick_active_mirror(cur.flip_side(), 1) {
                        cur = m;
                        st.aim_mirror = Some(cur);
                    } else if prev_m && let Some(m) = pick_active_mirror(cur.prev(), -1) {
                        cur = m;
                        st.aim_mirror = Some(cur);
                    } else if next_m && let Some(m) = pick_active_mirror(cur.next(), 1) {
                        cur = m;
                        st.aim_mirror = Some(cur);
                    }

                    if st.kb_keys[5].step(has(VK_BACK) || has(VK_DELETE), now, false) {
                        crate::mirrors::reset_single_mirror(cur.bone_kind());
                        st.aim_dirty = false;
                    }

                    let vx = f32::from(
                        i8::from(has(b'D') || has(VK_RIGHT)) - i8::from(has(b'A') || has(VK_LEFT)),
                    );
                    let vy = f32::from(
                        i8::from(has(b'S') || has(VK_DOWN)) - i8::from(has(b'W') || has(VK_UP)),
                    );
                    if vx != 0.0 || vy != 0.0 {
                        const KB_AIM_DEG_PER_SEC: f32 = 16.0;
                        crate::mirrors::nudge_mirror(
                            cur.bone_kind(),
                            vx * KB_AIM_DEG_PER_SEC * dt,
                            vy * KB_AIM_DEG_PER_SEC * dt,
                        );
                        st.aim_dirty = true;
                    }
                }
                false
            }
        } else {
            let was_aiming = st.aim_mirror.is_some();
            let up = st.kb_keys[0].step(has(b'W') || has(VK_UP), now, true);
            let down = st.kb_keys[1].step(has(b'S') || has(VK_DOWN), now, true);
            let left = st.kb_keys[2].step(has(b'A') || has(VK_LEFT), now, true);
            let right = st.kb_keys[3].step(has(b'D') || has(VK_RIGHT), now, true);
            let confirm = st.kb_keys[4].step(has(VK_RETURN) || has(VK_SPACE), now, false);
            let back = st.kb_keys[5].step(has(VK_BACK) || esc_down, now, false);
            let prev_tab = st.kb_keys[6].step(has(b'Q'), now, false);
            let next_tab = st.kb_keys[7].step(has(b'E') || has(VK_TAB), now, false);
            let should_close = step_nav(
                &mut st, up, down, left, right, confirm, back, prev_tab, next_tab, now,
            );
            if !was_aiming && st.aim_mirror.is_some() {
                aim_mode_change = Some(true);
            }
            if should_close && esc_down {
                st.kb_esc_swallow = true;
            }
            should_close
        }
    };
    if save_mirrors {
        crate::mirrors::save_now();
    }
    if let Some(aiming) = aim_mode_change {
        crate::platform_input::set_aim_mode(aiming);
    }
    if close {
        close_if_open();
    }
    (true, strip)
}

// ---- Editing logic -----------------------------------------------------------

fn color_row_kind(st: &MenuState, row: usize) -> ColorRow {
    if let Some(open_zone) = st.rgb_open {
        let zi = open_zone as usize;
        if row <= zi {
            ColorRow::Zone(COLOR_ZONES[row])
        } else if row <= zi + 3 {
            ColorRow::Rgb(open_zone, (row - zi - 1) as u8)
        } else {
            let rem = row - 3;
            if rem < COLOR_ZONES.len() {
                ColorRow::Zone(COLOR_ZONES[rem])
            } else {
                ColorRow::ResetAll
            }
        }
    } else if row < COLOR_ZONES.len() {
        ColorRow::Zone(COLOR_ZONES[row])
    } else {
        ColorRow::ResetAll
    }
}

#[derive(Clone, Copy)]
enum ColorRow {
    Zone(ColorZone),
    Rgb(ColorZone, u8),
    ResetAll,
}

/// The zone a colour of the palette is for: the one whose shades are open, or the one picked last.
fn palette_zone(st: &MenuState) -> ColorZone {
    st.rgb_open.unwrap_or(st.palette)
}

fn find_preset_index(rgb: Option<[u8; 3]>) -> Option<usize> {
    COLOR_PRESETS.iter().position(|p| p.rgb == rgb)
}

fn cycle_preset(cur: Option<[u8; 3]>, dir: i32) -> Option<[u8; 3]> {
    let n = COLOR_PRESETS.len() as isize;
    let idx = match find_preset_index(cur) {
        Some(i) => (i as isize + dir as isize).rem_euclid(n) as usize,
        None => {
            if dir >= 0 {
                1
            } else {
                COLOR_PRESETS.len() - 1
            }
        }
    };
    COLOR_PRESETS[idx].rgb
}

fn adjust_fov(cur: f32, dir: i32) -> f32 {
    if cur <= 0.0 {
        if dir > 0 {
            80.0
        } else if dir < 0 {
            130.0
        } else {
            0.0
        }
    } else {
        let next = cur + dir as f32;
        if next < 60.0 || next > 130.0 {
            0.0
        } else {
            next
        }
    }
}

/// Directly sets a slider row from a normalized `0.0..=1.0` mouse drag position.
/// Returns `true` if `(st.tab, row)` is a slider row and was updated.
fn set_slider_frac(st: &mut MenuState, row: usize, frac: f32, now: Instant) -> bool {
    let f = frac.clamp(0.0, 1.0);
    let mut cfg_dirty = false;
    let mut handled = true;

    match st.tab {
        Tab::Hud => match row {
            2 => {
                let v = ((0.5 + f * 2.0) * 20.0).round() / 20.0;
                config::update_live(|c| c.speedometer_scale = v.clamp(0.5, 2.5), false);
                cfg_dirty = true;
            }
            3 => {
                let v = ((0.1 + f * 0.9) * 20.0).round() / 20.0;
                config::update_live(|c| c.speedometer_opacity = v.clamp(0.1, 1.0), false);
                cfg_dirty = true;
            }
            4 => {
                let v = (f * 100.0).round().clamp(0.0, 100.0);
                config::update_live(|c| c.speedometer_x = v, false);
                cfg_dirty = true;
            }
            5 => {
                let v = (f * 100.0).round().clamp(0.0, 100.0);
                config::update_live(|c| c.speedometer_y = v, false);
                cfg_dirty = true;
            }
            7 => {
                let v = ((80.0 + f * 920.0) / 10.0).round() * 10.0;
                config::update_live(|c| c.hdr_paper_white_nits = v.clamp(80.0, 1000.0), false);
                cfg_dirty = true;
            }
            _ => handled = false,
        },

        Tab::Colors => match color_row_kind(st, row) {
            ColorRow::Rgb(zone, ch) => {
                let v = (f * 255.0).round().clamp(0.0, 255.0) as u8;
                config::update_live(
                    |c| {
                        let mut rgb = zone
                            .get(&c.dial_colors)
                            .unwrap_or_else(|| zone.fallback_rgb());
                        rgb[ch as usize] = v;
                        zone.set(&mut c.dial_colors, Some(rgb));
                    },
                    false,
                );
                cfg_dirty = true;
            }
            _ => handled = false,
        },

        Tab::Shifting => match row {
            5 => {
                let v = ((0.2 + f * 1.8) * 20.0).round() / 20.0;
                config::update_live(|c| c.manual_creep_strength = v.clamp(0.2, 2.0), false);
                cfg_dirty = true;
            }
            7 => {
                let v = (((20.0 + f * 480.0) / 10.0).round() * 10.0).clamp(20.0, 500.0) as u32;
                config::update_live(|c| c.manual_shift_throttle_cut_ms = v, false);
                cfg_dirty = true;
            }
            9 => {
                let v = if f < 0.03 {
                    0.0
                } else {
                    (((1.0 + f) * 20.0).round() / 20.0).clamp(1.0, 2.0)
                };
                config::update_live(|c| c.manual_over_rev_limit = v, false);
                cfg_dirty = true;
            }
            11 => {
                let v = (((0.1 + f * 4.9) * 10.0).round() / 10.0).clamp(0.1, 5.0);
                config::update_live(|c| c.manual_engine_damage_scale = v, false);
                cfg_dirty = true;
            }
            _ => handled = false,
        },

        Tab::CamFov => match row {
            4 => {
                let v = (((-4.0 + f * 6.0) * 10.0).round() / 10.0).clamp(-4.0, 2.0);
                config::update_live(|c| c.fp_vehicle_exposure_ev = v, false);
                cfg_dirty = true;
            }
            5 => {
                let v = (((-4.0 + f * 6.0) * 10.0).round() / 10.0).clamp(-4.0, 2.0);
                config::update_live(|c| c.fp_vehicle_speed_exposure_ev = v, false);
                cfg_dirty = true;
            }
            9 => {
                let v = (((f * 3.0) * 10.0).round() / 10.0).clamp(0.0, 3.0);
                drivecam::update_config(
                    |d| d.shift_jolt_scale = v,
                    &[("shift_jolt_scale", format!("{v:.2}"))],
                );
            }
            11 => {
                let v = (((f * 15.0) * 2.0).round() / 2.0).clamp(0.0, 15.0);
                drivecam::update_config(
                    |d| d.speed_fov_deg = v,
                    &[("speed_fov_deg", format!("{v:.1}"))],
                );
            }
            12 => {
                let v = (((f * 2.0) * 10.0).round() / 10.0).clamp(0.0, 2.0);
                drivecam::update_config(
                    |d| d.brake_fov_scale = v,
                    &[("brake_fov_scale", format!("{v:.2}"))],
                );
            }
            14..=17 => {
                let v = if f < 0.03 {
                    0.0
                } else {
                    (60.0 + f * 70.0).round().clamp(60.0, 130.0)
                };
                config::update_live(
                    |c| match row {
                        14 => c.third_person_foot = v,
                        15 => c.third_person_vehicle = v,
                        16 => c.first_person_foot = v,
                        _ => c.first_person_vehicle = v,
                    },
                    false,
                );
                cfg_dirty = true;
            }
            _ => handled = false,
        },

        Tab::Seats => {
            if row == 3 {
                let v = (((f * 3.0) * 10.0).round() / 10.0).clamp(0.0, 3.0);
                config::update_live(|c| c.traffic_density = v, false);
                cfg_dirty = true;
            } else if row == 4 {
                let v = (((f * 3.0) * 10.0).round() / 10.0).clamp(0.0, 3.0);
                config::update_live(|c| c.parked_density = v, false);
                cfg_dirty = true;
            } else if row == 5 || row == 6 {
                if let Some((cls, hash)) = drivecam::current_vehicle_seat()
                    && hash != 0
                {
                    let dc = drivecam::config_snapshot();
                    let (mut fwd, mut up) =
                        drivecam::vehicle_eye_override(hash).unwrap_or_else(|| dc.eye_offset(cls));
                    let v = (((-0.25 + f * 0.50) * 200.0).round() / 200.0).clamp(-0.25, 0.25);
                    if row == 5 {
                        up = v;
                    } else {
                        fwd = v;
                    }
                    drivecam::set_vehicle_eye_override(hash, Some((fwd, up)));
                } else {
                    handled = false;
                }
            } else if (8..18).contains(&row) {
                let ci = row - 8;
                let v = (((-0.25 + f * 0.50) * 200.0).round() / 200.0).clamp(-0.25, 0.25);
                let key = match ci {
                    0 => "car_eye_up_m",
                    1 => "car_eye_fwd_m",
                    2 => "bike_eye_up_m",
                    3 => "bike_eye_fwd_m",
                    4 => "quad_eye_up_m",
                    5 => "quad_eye_fwd_m",
                    6 => "boat_eye_up_m",
                    7 => "boat_eye_fwd_m",
                    8 => "aircraft_eye_up_m",
                    _ => "aircraft_eye_fwd_m",
                };
                drivecam::update_config(
                    |d| match ci {
                        0 => d.car_eye_up_m = v,
                        1 => d.car_eye_fwd_m = v,
                        2 => d.bike_eye_up_m = v,
                        3 => d.bike_eye_fwd_m = v,
                        4 => d.quad_eye_up_m = v,
                        5 => d.quad_eye_fwd_m = v,
                        6 => d.boat_eye_up_m = v,
                        7 => d.boat_eye_fwd_m = v,
                        8 => d.aircraft_eye_up_m = v,
                        _ => d.aircraft_eye_fwd_m = v,
                    },
                    &[(key, format!("{v:.3}"))],
                );
            } else {
                handled = false;
            }
        }

        Tab::Mirrors => {
            if crate::mirrors::live_status().is_some() && row == 2 {
                let v = (((-135.0 + f * 270.0) / 5.0).round() * 5.0).clamp(-135.0, 135.0);
                crate::mirrors::update_current(|m| m.visor_angle_deg = v);
            } else {
                handled = false;
            }
        }
    }

    if cfg_dirty {
        st.dirty = true;
        st.last_edit = Some(now);
    }
    handled
}

fn adjust_selected(st: &mut MenuState, dir: i32, confirm: bool, now: Instant) {
    let step_dir = if confirm && dir == 0 { 1 } else { dir };
    let mut cfg_dirty = false;

    match st.tab {
        Tab::Hud => match st.selected {
            0 => {
                config::update_live(
                    |c| {
                        c.speedometer_layout = if step_dir >= 0 {
                            c.speedometer_layout.next_cycle()
                        } else {
                            c.speedometer_layout.prev_cycle()
                        };
                    },
                    false,
                );
                cfg_dirty = true;
            }
            1 => {
                config::update_live(
                    |c| {
                        c.speedometer = if step_dir >= 0 {
                            c.speedometer.next_cycle()
                        } else {
                            c.speedometer.prev_cycle()
                        };
                    },
                    false,
                );
                cfg_dirty = true;
            }
            2 if dir != 0 => {
                config::update_live(
                    |c| {
                        c.speedometer_scale =
                            ((c.speedometer_scale + dir as f32 * 0.05) * 20.0).round() / 20.0;
                        c.speedometer_scale = c.speedometer_scale.clamp(0.5, 2.5);
                    },
                    false,
                );
                cfg_dirty = true;
            }
            3 if dir != 0 => {
                config::update_live(
                    |c| {
                        c.speedometer_opacity =
                            ((c.speedometer_opacity + dir as f32 * 0.05) * 20.0).round() / 20.0;
                        c.speedometer_opacity = c.speedometer_opacity.clamp(0.1, 1.0);
                    },
                    false,
                );
                cfg_dirty = true;
            }
            4 if dir != 0 => {
                config::update_live(
                    |c| {
                        c.speedometer_x = (c.speedometer_x + dir as f32).round().clamp(0.0, 100.0);
                    },
                    false,
                );
                cfg_dirty = true;
            }
            5 if dir != 0 => {
                config::update_live(
                    |c| {
                        c.speedometer_y = (c.speedometer_y + dir as f32).round().clamp(0.0, 100.0);
                    },
                    false,
                );
                cfg_dirty = true;
            }
            6 => {
                config::update_live(|c| c.speedometer_demo = !c.speedometer_demo, false);
                cfg_dirty = true;
            }
            7 if dir != 0 => {
                config::update_live(
                    |c| {
                        c.hdr_paper_white_nits =
                            (c.hdr_paper_white_nits + dir as f32 * 10.0).clamp(80.0, 1000.0);
                    },
                    false,
                );
                cfg_dirty = true;
            }
            8 if confirm => {
                st.binding = Some(BindTarget::MenuKey);
                st.bind_wait_release = true;
            }
            9 => {
                if confirm && dir == 0 {
                    st.binding = Some(BindTarget::MenuPad);
                    st.bind_wait_release = true;
                } else if dir != 0 || confirm {
                    config::update_live(
                        |c| c.menu_button = cycle_pad_combo(c.menu_button, step_dir),
                        false,
                    );
                    cfg_dirty = true;
                }
            }
            10 if confirm => {
                let def = Config::default();
                config::update_live(
                    |c| {
                        c.speedometer = def.speedometer;
                        c.speedometer_layout = def.speedometer_layout;
                        c.speedometer_scale = def.speedometer_scale;
                        c.speedometer_opacity = def.speedometer_opacity;
                        c.speedometer_x = def.speedometer_x;
                        c.speedometer_y = def.speedometer_y;
                        c.speedometer_demo = def.speedometer_demo;
                        c.hdr_paper_white_nits = def.hdr_paper_white_nits;
                    },
                    true,
                );
            }
            _ => {}
        },

        Tab::Colors => match color_row_kind(st, st.selected) {
            ColorRow::Zone(zone) => {
                if confirm {
                    st.rgb_open = if st.rgb_open == Some(zone) {
                        None
                    } else {
                        Some(zone)
                    };
                    // (C3MENU3: still on it, where it stands once other shades above it closed.)
                    st.selected = zone as usize;
                } else if dir != 0 {
                    config::update_live(
                        |c| {
                            let cur = zone.get(&c.dial_colors);
                            let next = cycle_preset(cur, dir);
                            zone.set(&mut c.dial_colors, next);
                        },
                        false,
                    );
                    cfg_dirty = true;
                }
            }
            ColorRow::Rgb(zone, ch) if dir != 0 => {
                config::update_live(
                    |c| {
                        let mut rgb = zone
                            .get(&c.dial_colors)
                            .unwrap_or_else(|| zone.fallback_rgb());
                        let v = (i32::from(rgb[ch as usize]) + dir * 5).clamp(0, 255) as u8;
                        rgb[ch as usize] = v;
                        zone.set(&mut c.dial_colors, Some(rgb));
                    },
                    false,
                );
                cfg_dirty = true;
            }
            ColorRow::ResetAll if confirm => {
                st.rgb_open = None;
                config::update_live(|c| c.dial_colors = DialColors::default(), true);
                st.clamp_cursor();
            }
            _ => {}
        },

        Tab::Shifting => match st.selected {
            0 => {
                config::update_live(|c| c.manual_enabled = !c.manual_enabled, false);
                cfg_dirty = true;
            }
            1 => {
                manual_gearbox::set_manual(!manual_gearbox::is_manual());
            }
            2 => {
                config::update_live(|c| c.manual_start_on = !c.manual_start_on, false);
                cfg_dirty = true;
            }
            3 => {
                config::update_live(
                    |c| {
                        c.manual_input = match (c.manual_input, step_dir >= 0) {
                            (InputMode::Auto, true) | (InputMode::Keyboard, false) => {
                                InputMode::Gamepad
                            }
                            (InputMode::Gamepad, true) | (InputMode::Auto, false) => {
                                InputMode::Keyboard
                            }
                            (InputMode::Keyboard, true) | (InputMode::Gamepad, false) => {
                                InputMode::Auto
                            }
                        };
                    },
                    false,
                );
                cfg_dirty = true;
            }
            4 => {
                config::update_live(|c| c.manual_idle_creep = !c.manual_idle_creep, false);
                cfg_dirty = true;
            }
            5 if dir != 0 => {
                config::update_live(
                    |c| {
                        c.manual_creep_strength =
                            ((c.manual_creep_strength + dir as f32 * 0.05) * 20.0).round() / 20.0;
                        c.manual_creep_strength = c.manual_creep_strength.clamp(0.2, 2.0);
                    },
                    false,
                );
                cfg_dirty = true;
            }
            6 => {
                config::update_live(
                    |c| c.manual_shift_throttle_cut = !c.manual_shift_throttle_cut,
                    false,
                );
                cfg_dirty = true;
            }
            7 if dir != 0 => {
                config::update_live(
                    |c| {
                        let next =
                            (c.manual_shift_throttle_cut_ms as i32 + dir * 10).clamp(20, 500);
                        c.manual_shift_throttle_cut_ms = next as u32;
                    },
                    false,
                );
                cfg_dirty = true;
            }
            8 => {
                config::update_live(
                    |c| c.manual_auto_clutch_when_armed = !c.manual_auto_clutch_when_armed,
                    false,
                );
                cfg_dirty = true;
            }
            9 if dir != 0 || confirm => {
                config::update_live(
                    |c| {
                        if c.manual_over_rev_limit <= 0.0 {
                            c.manual_over_rev_limit = if step_dir > 0 { 1.0 } else { 2.0 };
                        } else {
                            let next = ((c.manual_over_rev_limit + step_dir as f32 * 0.05) * 20.0)
                                .round()
                                / 20.0;
                            if !(1.0..=2.0).contains(&next) {
                                c.manual_over_rev_limit = 0.0;
                            } else {
                                c.manual_over_rev_limit = next;
                            }
                        }
                    },
                    false,
                );
                cfg_dirty = true;
            }
            10 => {
                config::update_live(|c| c.manual_engine_damage = !c.manual_engine_damage, false);
                cfg_dirty = true;
            }
            11 if dir != 0 => {
                config::update_live(
                    |c| {
                        c.manual_engine_damage_scale =
                            ((c.manual_engine_damage_scale + dir as f32 * 0.1) * 10.0).round()
                                / 10.0;
                        c.manual_engine_damage_scale = c.manual_engine_damage_scale.clamp(0.1, 5.0);
                    },
                    false,
                );
                cfg_dirty = true;
            }
            12 => {
                config::update_live(|c| c.manual_stall_engine = !c.manual_stall_engine, false);
                cfg_dirty = true;
            }
            _ => {}
        },

        Tab::CamFov => match st.selected {
            0 => {
                config::update_live(|c| c.first_person = !c.first_person, false);
                cfg_dirty = true;
            }
            1 => {
                config::update_live(|c| c.phone_focus = !c.phone_focus, false);
                cfg_dirty = true;
            }
            2 => {
                config::update_live(|c| c.fov_lod_fix = !c.fov_lod_fix, false);
                cfg_dirty = true;
            }
            3 => {
                config::update_live(
                    |c| c.vehicle_entry_forward = !c.vehicle_entry_forward,
                    false,
                );
                cfg_dirty = true;
            }
            4 if dir != 0 => {
                config::update_live(
                    |c| {
                        c.fp_vehicle_exposure_ev =
                            ((c.fp_vehicle_exposure_ev + dir as f32 * 0.1) * 10.0).round() / 10.0;
                        c.fp_vehicle_exposure_ev = c.fp_vehicle_exposure_ev.clamp(-4.0, 2.0);
                    },
                    false,
                );
                cfg_dirty = true;
            }
            5 if dir != 0 => {
                config::update_live(
                    |c| {
                        c.fp_vehicle_speed_exposure_ev =
                            ((c.fp_vehicle_speed_exposure_ev + dir as f32 * 0.1) * 10.0).round()
                                / 10.0;
                        c.fp_vehicle_speed_exposure_ev =
                            c.fp_vehicle_speed_exposure_ev.clamp(-4.0, 2.0);
                    },
                    false,
                );
                cfg_dirty = true;
            }
            6 => {
                config::update_live(|c| c.drivecam_enabled = !c.drivecam_enabled, false);
                cfg_dirty = true;
            }
            7 => {
                let cur = drivecam::config_snapshot();
                let next = !cur.drivecam_active;
                drivecam::update_config(
                    |d| d.drivecam_active = next,
                    &[("drivecam_active", next.to_string())],
                );
            }
            8 => {
                let cur = drivecam::config_snapshot();
                let next = !cur.shift_jolt_enabled;
                drivecam::update_config(
                    |d| d.shift_jolt_enabled = next,
                    &[("shift_jolt_enabled", next.to_string())],
                );
            }
            9 if dir != 0 => {
                let cur = drivecam::config_snapshot();
                let next = (((cur.shift_jolt_scale + dir as f32 * 0.1) * 10.0).round() / 10.0)
                    .clamp(0.0, 3.0);
                drivecam::update_config(
                    |d| d.shift_jolt_scale = next,
                    &[("shift_jolt_scale", format!("{next:.2}"))],
                );
            }
            10 => {
                let cur = drivecam::config_snapshot();
                let next = !cur.speed_fov_enabled;
                drivecam::update_config(
                    |d| d.speed_fov_enabled = next,
                    &[("speed_fov_enabled", next.to_string())],
                );
            }
            11 if dir != 0 => {
                let cur = drivecam::config_snapshot();
                let next =
                    (((cur.speed_fov_deg + dir as f32 * 0.5) * 2.0).round() / 2.0).clamp(0.0, 15.0);
                drivecam::update_config(
                    |d| d.speed_fov_deg = next,
                    &[("speed_fov_deg", format!("{next:.1}"))],
                );
            }
            12 if dir != 0 => {
                let cur = drivecam::config_snapshot();
                let next = (((cur.brake_fov_scale + dir as f32 * 0.1) * 10.0).round() / 10.0)
                    .clamp(0.0, 2.0);
                drivecam::update_config(
                    |d| d.brake_fov_scale = next,
                    &[("brake_fov_scale", format!("{next:.2}"))],
                );
            }
            13 => {
                config::update_live(|c| c.fov_enabled = !c.fov_enabled, false);
                cfg_dirty = true;
            }
            14 if dir != 0 || confirm => {
                config::update_live(
                    |c| c.third_person_foot = adjust_fov(c.third_person_foot, step_dir),
                    false,
                );
                cfg_dirty = true;
            }
            15 if dir != 0 || confirm => {
                config::update_live(
                    |c| c.third_person_vehicle = adjust_fov(c.third_person_vehicle, step_dir),
                    false,
                );
                cfg_dirty = true;
            }
            16 if dir != 0 || confirm => {
                config::update_live(
                    |c| c.first_person_foot = adjust_fov(c.first_person_foot, step_dir),
                    false,
                );
                cfg_dirty = true;
            }
            17 if dir != 0 || confirm => {
                config::update_live(
                    |c| c.first_person_vehicle = adjust_fov(c.first_person_vehicle, step_dir),
                    false,
                );
                cfg_dirty = true;
            }
            _ => {}
        },

        Tab::Seats => {
            if st.selected == 0 {
                if confirm {
                    crate::fov::queue_repair_vehicle();
                }
            } else if st.selected == 1 {
                if confirm {
                    st.binding = Some(BindTarget::RepairKey);
                    st.bind_wait_release = true;
                }
            } else if st.selected == 2 {
                if confirm && dir == 0 {
                    st.binding = Some(BindTarget::RepairPad);
                    st.bind_wait_release = true;
                } else if dir != 0 || confirm {
                    config::update_live(
                        |c| c.repair_button = cycle_pad_combo(c.repair_button, step_dir),
                        false,
                    );
                    cfg_dirty = true;
                }
            } else if st.selected == 3 && dir != 0 {
                config::update_live(
                    |c| {
                        c.traffic_density =
                            (((c.traffic_density + dir as f32 * 0.1) * 10.0).round() / 10.0)
                                .clamp(0.0, 3.0);
                    },
                    false,
                );
                cfg_dirty = true;
            } else if st.selected == 4 && dir != 0 {
                config::update_live(
                    |c| {
                        c.parked_density = (((c.parked_density + dir as f32 * 0.1) * 10.0).round()
                            / 10.0)
                            .clamp(0.0, 3.0);
                    },
                    false,
                );
                cfg_dirty = true;
            } else if st.selected == 5 || st.selected == 6 {
                if dir != 0
                    && let Some((cls, hash)) = drivecam::current_vehicle_seat()
                    && hash != 0
                {
                    let dc = drivecam::config_snapshot();
                    let (mut fwd, mut up) =
                        drivecam::vehicle_eye_override(hash).unwrap_or_else(|| dc.eye_offset(cls));
                    let delta = dir as f32 * 0.005;
                    let step = |v: f32| (((v + delta) * 200.0).round() / 200.0).clamp(-0.25, 0.25);
                    if st.selected == 5 {
                        up = step(up);
                    } else {
                        fwd = step(fwd);
                    }
                    drivecam::set_vehicle_eye_override(hash, Some((fwd, up)));
                }
            } else if st.selected == 7 {
                if confirm
                    && let Some((_, hash)) = drivecam::current_vehicle_seat()
                    && hash != 0
                {
                    drivecam::set_vehicle_eye_override(hash, None);
                }
            } else if st.selected == 18 {
                if confirm {
                    let def = DriveCamConfig::default();
                    let pairs = [
                        ("car_eye_up_m", format!("{:.3}", def.car_eye_up_m)),
                        ("car_eye_fwd_m", format!("{:.3}", def.car_eye_fwd_m)),
                        ("bike_eye_up_m", format!("{:.3}", def.bike_eye_up_m)),
                        ("bike_eye_fwd_m", format!("{:.3}", def.bike_eye_fwd_m)),
                        ("quad_eye_up_m", format!("{:.3}", def.quad_eye_up_m)),
                        ("quad_eye_fwd_m", format!("{:.3}", def.quad_eye_fwd_m)),
                        ("boat_eye_up_m", format!("{:.3}", def.boat_eye_up_m)),
                        ("boat_eye_fwd_m", format!("{:.3}", def.boat_eye_fwd_m)),
                        ("aircraft_eye_up_m", format!("{:.3}", def.aircraft_eye_up_m)),
                        (
                            "aircraft_eye_fwd_m",
                            format!("{:.3}", def.aircraft_eye_fwd_m),
                        ),
                    ];
                    drivecam::update_config(
                        |d| {
                            d.car_eye_up_m = def.car_eye_up_m;
                            d.car_eye_fwd_m = def.car_eye_fwd_m;
                            d.bike_eye_up_m = def.bike_eye_up_m;
                            d.bike_eye_fwd_m = def.bike_eye_fwd_m;
                            d.quad_eye_up_m = def.quad_eye_up_m;
                            d.quad_eye_fwd_m = def.quad_eye_fwd_m;
                            d.boat_eye_up_m = def.boat_eye_up_m;
                            d.boat_eye_fwd_m = def.boat_eye_fwd_m;
                            d.aircraft_eye_up_m = def.aircraft_eye_up_m;
                            d.aircraft_eye_fwd_m = def.aircraft_eye_fwd_m;
                        },
                        &pairs,
                    );
                }
            } else if (8..18).contains(&st.selected) && dir != 0 {
                let ci = st.selected - 8;
                let delta = dir as f32 * 0.005;
                let step = |v: f32| (((v + delta) * 200.0).round() / 200.0).clamp(-0.25, 0.25);
                let cur = drivecam::config_snapshot();
                let (key, next) = match ci {
                    0 => ("car_eye_up_m", step(cur.car_eye_up_m)),
                    1 => ("car_eye_fwd_m", step(cur.car_eye_fwd_m)),
                    2 => ("bike_eye_up_m", step(cur.bike_eye_up_m)),
                    3 => ("bike_eye_fwd_m", step(cur.bike_eye_fwd_m)),
                    4 => ("quad_eye_up_m", step(cur.quad_eye_up_m)),
                    5 => ("quad_eye_fwd_m", step(cur.quad_eye_fwd_m)),
                    6 => ("boat_eye_up_m", step(cur.boat_eye_up_m)),
                    7 => ("boat_eye_fwd_m", step(cur.boat_eye_fwd_m)),
                    8 => ("aircraft_eye_up_m", step(cur.aircraft_eye_up_m)),
                    _ => ("aircraft_eye_fwd_m", step(cur.aircraft_eye_fwd_m)),
                };
                drivecam::update_config(
                    |d| match ci {
                        0 => d.car_eye_up_m = next,
                        1 => d.car_eye_fwd_m = next,
                        2 => d.bike_eye_up_m = next,
                        3 => d.bike_eye_fwd_m = next,
                        4 => d.quad_eye_up_m = next,
                        5 => d.quad_eye_fwd_m = next,
                        6 => d.boat_eye_up_m = next,
                        7 => d.boat_eye_fwd_m = next,
                        8 => d.aircraft_eye_up_m = next,
                        _ => d.aircraft_eye_fwd_m = next,
                    },
                    &[(key, format!("{next:.3}"))],
                );
            }
        }

        Tab::Mirrors => match st.selected {
            0 => {
                if confirm || dir != 0 {
                    crate::mirrors::toggle_driver_visor();
                }
            }
            1 => {
                if confirm || dir != 0 {
                    crate::mirrors::toggle_passenger_visor();
                }
            }
            2 if dir != 0 => {
                crate::mirrors::update_current(|m| {
                    m.visor_angle_deg = (m.visor_angle_deg + dir as f32 * 5.0).clamp(-135.0, 135.0);
                });
            }
            3 => {
                if confirm {
                    st.binding = Some(BindTarget::VisorKey);
                    st.bind_wait_release = true;
                }
            }
            4 => {
                if confirm && dir == 0 {
                    st.binding = Some(BindTarget::VisorPad);
                    st.bind_wait_release = true;
                } else if dir != 0 || confirm {
                    config::update_live(
                        |c| c.visor_button = cycle_pad_combo(c.visor_button, step_dir),
                        false,
                    );
                    cfg_dirty = true;
                }
            }
            5..=7 if confirm => {
                let target = match st.selected {
                    5 => AimMirror::Left,
                    6 => AimMirror::Right,
                    _ => AimMirror::Rear,
                };
                if let Some(live) = crate::mirrors::live_status()
                    && live.bones[target.bone_kind() as usize] == crate::mirrors::BoneStatus::Active
                {
                    st.aim_mirror = Some(target);
                    st.aim_wait_release = true;
                    st.aim_last_pad = Some(now);
                    st.aim_last_kb = Some(now);
                    st.aim_dirty = false;
                    st.aim_pad_x_held = false;
                    st.aim_pad_y_held = false;
                    st.aim_kb_r_held = false;
                    AIMING_MIRROR.store(true, Relaxed);
                }
            }
            8 if confirm => {
                crate::mirrors::reset_current();
            }
            _ => {}
        },
    }

    if cfg_dirty {
        st.dirty = true;
        st.last_edit = Some(now);
    }
}
