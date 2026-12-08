//! Keyboard and mouse as a pad, laid out as on the series' PC releases:
//! W/A/S/D move, the mouse turns the camera, the left button shoots, the
//! right one aims, Space jumps, F gets in and out of vehicles and so on.
//! Each of the title's actions (its pad layout: TheGamer's GTA 6 controls
//! guide, 2026-11-22) is on the key the series' last PC release (GTA V)
//! has for the same action: Caps Lock (special ability) is Focus (L3 + R3),
//! Alt (character wheel) the partner menu (hold D-pad right), H the
//! headlights (B), X ducking in a car (hold B), Q the radio (hold D-pad
//! left), 1 (unarmed) holsters (tap LB), the wheel swaps weapons while
//! aiming (Y), P the map (View).
//!
//! The title reads pads only (its keyboard code is the console's: text
//! entry, no game controls; its mouse code is its interface library's), so
//! keys and the mouse are turned into the stand-in pad's state
//! ([`super::gameinput`]): keys into buttons, triggers and stick directions,
//! the mouse's movement into the right stick.
//!
//! A pad does not tell walking from driving; the PC releases do (W walks
//! forward on foot and is the throttle in a car). So there are two maps,
//! `foot` and `drive`. The map follows what the title's player is in, read
//! from the title's memory ([`super::vehicle`], `VICTORY_VEHICLE_DETECT=0`
//! turns it off), and only that: the key that gets in and out of vehicles
//! (F) presses the pad's button and switches nothing while there is a
//! reading (C3MAPFOLLOW). With no reading (detection off, another build, no
//! player yet) F also switches between on foot and the vehicle map used
//! last. `ToggleMode` (End) switches by hand; that map stays until the
//! reading changes.
//!
//! The mouse (raw movement, no pointer acceleration) goes to one of four:
//!
//! * **the camera** ([`super::camlook`]): at the camera's own update, the
//!   counts since its last frame turn it by an angle ([`camera_turn`]);
//!   while a camera takes them, the title's reads of the pad leave them.
//!   Never while the title is paused (its game clock standing still over
//!   two frames: its menus, its map), where a camera that still updates
//!   would take the mouse from them;
//! * **the left stick as a speed** while the title's map is up: a View key
//!   (P, M, V) opened it and the title paused since; Esc, Backspace (Menu,
//!   B) or View again end it, and so does the title running on. The map
//!   moves its cursor with the left stick, as Rockstar's pause maps do on a
//!   pad ([`map_mode`]; `mouse map = 0` keeps the right stick there);
//! * **the right stick held like a knob** that stays where it is pushed,
//!   while a `StickHold` key is down (the keys that hold a selection wheel
//!   open: Tab, Q in a vehicle, Alt on foot) or while a prompt shows a
//!   right-stick icon (hot-wiring's "drag left"; the icon movie signals it,
//!   [`super::keyglyphs::held_stick_reads`]); centred again after;
//! * **the right stick as a speed** otherwise (menus, cameras that take no
//!   mouse): at each of the title's reads of the pad ([`read_look`], from
//!   `GetCurrentReading`), the movement since the read before, over the time
//!   since; `full` counts a second at sensitivity 1 push the stick all the
//!   way, and movement past that is carried to the next reads
//!   ([`MouseSettings::carry`]). The title applies a radial dead zone of 0.25
//!   and scales the rest, so any movement starts at `deadzone` (0.25).
//!
//! While the title's window has the focus the cursor is held inside it and
//! hidden; `FreeMouse` (F8) lets it go and takes it again.
//!
//! `VICTORY_KEYMAP=<file>` changes the map; `keymap.example.txt` at the top
//! of the repository lists every default and the names. `VICTORY_KBM=0`
//! goes back to the old stand-in (I/J/K/L for the right stick, no mouse).

use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU64, AtomicU8, Ordering};
use std::sync::OnceLock;
use std::time::Duration;

/// Gamepad bits, as [`super::gameinput`] has them.
pub(super) mod bits {
    pub const MENU: u32 = 0x1;
    pub const VIEW: u32 = 0x2;
    pub const A: u32 = 0x4;
    pub const B: u32 = 0x8;
    pub const X: u32 = 0x10;
    pub const Y: u32 = 0x20;
    pub const UP: u32 = 0x40;
    pub const DOWN: u32 = 0x80;
    pub const LEFT: u32 = 0x100;
    pub const RIGHT: u32 = 0x200;
    pub const LB: u32 = 0x400;
    pub const RB: u32 = 0x800;
    pub const LS: u32 = 0x1000;
    pub const RS: u32 = 0x2000;
}
use bits::*;

/// An input: a virtual key (mouse buttons are keys 1, 2, 4, 5, 6), or a
/// wheel notch.
pub(super) type Input = u16;
pub(super) const WHEEL_UP: Input = 0x100;
pub(super) const WHEEL_DOWN: Input = 0x101;

/// What an input does on the pad.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Out {
    Button(u32),
    LeftTrigger,
    RightTrigger,
    /// A stick direction: left stick (false) or right, and the direction
    /// (0 up, 1 down, 2 left, 3 right).
    Stick(bool, u8),
    /// The get-in/get-out button (Y), switching between on foot and the
    /// vehicle map used last.
    EnterExit,
    /// The next vehicle map (from on foot: the one used last).
    ToggleMode,
    FreeMouse,
    /// Shows or hides the key hints.
    Hints,
    /// Camera look on or off ([`super::camlook`]).
    DirectMouse,
    /// Opens and closes the settings menu ([`victory_gpu::menu`]).
    Settings,
    /// While held, the mouse moves the right stick like a knob that stays
    /// where it is pushed (for prompts that want the stick held one way,
    /// such as hot-wiring); let go, it is centred again.
    StickHold,
    /// Y, only while a key aims (holds LT): the title's quick swap of the
    /// equipped weapons, where the series' PC releases have the wheel (Y
    /// alone gets into a vehicle).
    SwapWeapon,
    /// C3ATTACK: the left button's attack. The title's pad has none: RT fires
    /// a gun, but unarmed or with a melee weapon RT grapples and the attack is
    /// X (Square; the user's play, C3MELEEX). So RT with a gun in hand (or nothing
    /// read), the melee button ([`melee_button`], X) unarmed or with a melee weapon
    /// ([`super::weapon`]), chosen at the press and kept until let go.
    Attack,
}

const OUT_NAMES: &[(&str, Out)] = &[
    ("A", Out::Button(A)),
    ("B", Out::Button(B)),
    ("X", Out::Button(X)),
    ("Y", Out::Button(Y)),
    ("LB", Out::Button(LB)),
    ("RB", Out::Button(RB)),
    ("LS", Out::Button(LS)),
    ("RS", Out::Button(RS)),
    ("Menu", Out::Button(MENU)),
    ("View", Out::Button(VIEW)),
    ("DpadUp", Out::Button(UP)),
    ("DpadDown", Out::Button(DOWN)),
    ("DpadLeft", Out::Button(LEFT)),
    ("DpadRight", Out::Button(RIGHT)),
    ("LT", Out::LeftTrigger),
    ("RT", Out::RightTrigger),
    ("MoveUp", Out::Stick(false, 0)),
    ("MoveDown", Out::Stick(false, 1)),
    ("MoveLeft", Out::Stick(false, 2)),
    ("MoveRight", Out::Stick(false, 3)),
    ("LookUp", Out::Stick(true, 0)),
    ("LookDown", Out::Stick(true, 1)),
    ("LookLeft", Out::Stick(true, 2)),
    ("LookRight", Out::Stick(true, 3)),
    ("EnterExit", Out::EnterExit),
    ("ToggleMode", Out::ToggleMode),
    ("FreeMouse", Out::FreeMouse),
    ("Hints", Out::Hints),
    ("DirectMouse", Out::DirectMouse),
    ("Settings", Out::Settings),
    ("StickHold", Out::StickHold),
    ("SwapWeapon", Out::SwapWeapon),
    ("Attack", Out::Attack),
];

/// Key names; `Shift`, `Ctrl` and `Alt` are both keys of the pair.
const KEY_NAMES: &[(&str, &[Input])] = &[
    ("Mouse1", &[0x01]),
    ("Mouse2", &[0x02]),
    ("Mouse3", &[0x04]),
    ("Mouse4", &[0x05]),
    ("Mouse5", &[0x06]),
    ("WheelUp", &[WHEEL_UP]),
    ("WheelDown", &[WHEEL_DOWN]),
    ("Back", &[0x08]),
    ("Tab", &[0x09]),
    ("Enter", &[0x0D]),
    ("Pause", &[0x13]),
    ("CapsLock", &[0x14]),
    ("Esc", &[0x1B]),
    ("Space", &[0x20]),
    ("PageUp", &[0x21]),
    ("PageDown", &[0x22]),
    ("End", &[0x23]),
    ("Home", &[0x24]),
    ("Left", &[0x25]),
    ("Up", &[0x26]),
    ("Right", &[0x27]),
    ("Down", &[0x28]),
    ("Insert", &[0x2D]),
    ("Delete", &[0x2E]),
    ("Shift", &[0xA0, 0xA1]),
    ("LShift", &[0xA0]),
    ("RShift", &[0xA1]),
    ("Ctrl", &[0xA2, 0xA3]),
    ("LCtrl", &[0xA2]),
    ("RCtrl", &[0xA3]),
    ("Alt", &[0xA4, 0xA5]),
    ("LAlt", &[0xA4]),
    ("RAlt", &[0xA5]),
    ("Grave", &[0xC0]),
    ("Minus", &[0xBD]),
    ("Equals", &[0xBB]),
    ("LBracket", &[0xDB]),
    ("RBracket", &[0xDD]),
    ("Semicolon", &[0xBA]),
    ("Quote", &[0xDE]),
    ("Comma", &[0xBC]),
    ("Period", &[0xBE]),
    ("Slash", &[0xBF]),
    ("Backslash", &[0xDC]),
];

fn key_codes(name: &str) -> Option<Vec<Input>> {
    if let Some((_, codes)) = KEY_NAMES.iter().find(|(n, _)| n.eq_ignore_ascii_case(name)) {
        return Some(codes.to_vec());
    }
    let b = name.as_bytes();
    if b.len() == 1 && b[0].is_ascii_alphanumeric() {
        return Some(vec![Input::from(b[0].to_ascii_uppercase())]);
    }
    let lower = name.to_ascii_lowercase();
    if let Some(n) = lower.strip_prefix("numpad").and_then(|n| n.parse::<u16>().ok())
        && n <= 9
    {
        return Some(vec![0x60 + n]);
    }
    if let Some(n) = lower.strip_prefix('f').and_then(|n| n.parse::<u16>().ok())
        && (1..=24).contains(&n)
    {
        return Some(vec![0x6F + n]);
    }
    None
}

/// A key's name as the hints show it.
fn key_name(input: Input) -> Option<&'static str> {
    const LETTERS: [&str; 36] = [
        "0", "1", "2", "3", "4", "5", "6", "7", "8", "9", "A", "B", "C", "D", "E", "F", "G", "H", "I",
        "J", "K", "L", "M", "N", "O", "P", "Q", "R", "S", "T", "U", "V", "W", "X", "Y", "Z",
    ];
    const SHOWN: &[(Input, &str)] = &[
        (0x01, "LMB"), (0x02, "RMB"), (0x04, "MMB"), (0x05, "MB4"), (0x06, "MB5"),
        (0x08, "BACKSPACE"), (0x09, "TAB"), (0x0D, "ENTER"), (0x14, "CAPS"), (0x1B, "ESC"),
        (0x20, "SPACE"), (0x25, "LEFT"), (0x26, "UP"), (0x27, "RIGHT"), (0x28, "DOWN"),
        (0xA0, "SHIFT"), (0xA1, "SHIFT"), (0xA2, "CTRL"), (0xA3, "CTRL"), (0xA4, "ALT"), (0xA5, "ALT"),
        (WHEEL_UP, "WHEEL UP"), (WHEEL_DOWN, "WHEEL DOWN"),
        (0x70, "F1"), (0x71, "F2"), (0x72, "F3"), (0x73, "F4"), (0x74, "F5"), (0x75, "F6"),
        (0x76, "F7"), (0x77, "F8"), (0x78, "F9"), (0x79, "F10"), (0x7A, "F11"), (0x7B, "F12"),
        (0x60, "NUM0"), (0x61, "NUM1"), (0x62, "NUM2"), (0x63, "NUM3"), (0x64, "NUM4"),
        (0x65, "NUM5"), (0x66, "NUM6"), (0x67, "NUM7"), (0x68, "NUM8"), (0x69, "NUM9"),
        (0x7C, "F13"), (0x7D, "F14"), (0x7E, "F15"), (0x7F, "F16"), (0x80, "F17"), (0x81, "F18"),
        (0x82, "F19"), (0x83, "F20"), (0x84, "F21"), (0x85, "F22"), (0x86, "F23"), (0x87, "F24"),
        (0x13, "PAUSE"), (0x21, "PG UP"), (0x22, "PG DN"), (0x23, "END"), (0x24, "HOME"),
        (0x2D, "INS"), (0x2E, "DEL"),
        (0xC0, "`"), (0xBD, "-"), (0xBB, "="), (0xDB, "["), (0xDD, "]"), (0xBA, ";"),
        (0xDE, "'"), (0xBC, ","), (0xBE, "."), (0xBF, "/"), (0xDC, "\\"),
    ];
    match input {
        0x30..=0x39 => Some(LETTERS[usize::from(input - 0x30)]),
        0x41..=0x5A => Some(LETTERS[usize::from(input - 0x41) + 10]),
        _ => SHOWN.iter().find(|(i, _)| *i == input).map(|(_, n)| *n),
    }
}

/// Every key a keymap can bind, by the name the keymap file uses, with
/// the name its cap shows (`keyglyphs::export` draws them all).
#[allow(dead_code)] // `keyglyphs::export` (not called on core 3) and the tests
pub(crate) fn bindable_keys() -> Vec<(String, &'static str)> {
    let mut out = Vec::new();
    let mut add = |name: String, code: Input| {
        if let Some(cap) = key_name(code) {
            out.push((name, cap));
        }
    };
    for c in ('A'..='Z').chain('0'..='9') {
        add(c.to_string(), c as Input);
    }
    for (name, codes) in KEY_NAMES {
        add((*name).to_owned(), codes[0]);
    }
    for n in 0..=9 {
        add(format!("Numpad{n}"), 0x60 + n);
    }
    for n in 1..=24 {
        add(format!("F{n}"), 0x6F + n);
    }
    out
}

fn out_named(name: &str) -> Option<Out> {
    OUT_NAMES
        .iter()
        .find(|(n, _)| n.eq_ignore_ascii_case(name))
        .map(|&(_, o)| o)
}

/// Lines of keymaps that bound an old default (C3ATTACK: the left button was
/// RT on foot; the keys page wrote `foot Mouse1 = RT` when ATTACK was bound
/// to it): left out, so the key does what today's default has it do.
const OLD_DEFAULTS: &[&[&str]] = &[&["foot", "Mouse1", "=", "RT"]];

/// The lines of `text` that [`OLD_DEFAULTS`] leaves out.
fn old_default_lines(text: &str) -> Vec<String> {
    text.lines()
        .map(|l| l.split('#').next().unwrap_or("").trim())
        .filter(|l| {
            let words: Vec<&str> = l.split_whitespace().collect();
            OLD_DEFAULTS.iter().any(|old| words.len() == old.len() && words.iter().zip(*old).all(|(w, o)| w.eq_ignore_ascii_case(o)))
        })
        .map(str::to_owned)
        .collect()
}

/// The maps: on foot, then the vehicles (the title does not say which it
/// is in, so F and End pick them; the hints say which is on).
pub(super) const MODES: [&str; 6] = ["ON FOOT", "CAR", "MOTORBIKE", "BOAT", "HELICOPTER", "PLANE"];
const FOOT_MODE: usize = 0;
const CAR_MODE: usize = 1;
const VEHICLES: std::ops::Range<usize> = 1..6;

/// A default binding: key, outputs, and what it does (for the hints; empty:
/// not listed).
type Bind = (&'static str, &'static [&'static str], &'static str);

/// The defaults, as on the series' PC releases. In every map:
const EVERY: &[Bind] = &[
    ("Esc", &["Menu"], "PAUSE"),
    // The title's View opens its map (GTA V's P: the pause menu's map).
    ("P", &["View"], "MAP"),
    ("M", &["View"], ""),
    ("V", &["View"], ""),
    ("Enter", &["A"], ""),
    ("Back", &["B"], ""),
    ("Up", &["DpadUp"], "PHONE"),
    ("Down", &["DpadDown"], ""),
    ("Left", &["DpadLeft"], ""),
    ("Right", &["DpadRight"], ""),
    ("T", &["DpadUp"], ""),
    // Tap: the HUD and objectives; hold: quick navigation.
    ("Z", &["DpadDown"], "RADAR / HUD"),
    ("F", &["EnterExit"], ""),
    // Hold: look behind; tap: the first-person sight while aiming, road
    // rage in a vehicle.
    ("C", &["RS"], "LOOK BEHIND"),
    ("Mouse3", &["RS"], ""),
    ("End", &["ToggleMode"], "VEHICLE TYPE"),
    ("F1", &["Settings"], "SETTINGS"),
    ("F8", &["FreeMouse"], "FREE CURSOR"),
    ("F9", &["DirectMouse"], ""),
    ("F6", &["Settings"], ""),
];
const FOOT: &[Bind] = &[
    ("W", &["MoveUp"], "MOVE (WASD)"),
    ("S", &["MoveDown"], ""),
    ("A", &["MoveLeft"], ""),
    ("D", &["MoveRight"], ""),
    // As on the series' PC releases, on the buttons this title uses (its
    // pad: jump A, sprint LS, melee and reload X, crouch and cover B).
    ("Space", &["A"], "JUMP"),
    ("Shift", &["LS"], "SPRINT"),
    // C3ATTACK: RT with a gun, X (the title's melee attack) unarmed or with a
    // melee weapon; H is RT always: unarmed, the title's grab (grapple).
    ("Mouse1", &["Attack"], "ATTACK"),
    ("Mouse2", &["LT"], "AIM"),
    ("H", &["RT"], "GRAB"),
    ("R", &["X"], "RELOAD / MELEE"),
    ("Ctrl", &["B"], "CROUCH"),
    ("Q", &["B"], "COVER"),
    ("E", &["DpadRight"], "INTERACT"),
    // Hold: the loadout wheel (the mouse picks); tap: holster.
    ("Tab", &["LB", "StickHold"], "WEAPON WHEEL"),
    // GTA V's unarmed slot: a tap of LB holsters.
    ("1", &["LB"], "HOLSTER"),
    // GTA V's special ability: the title's Focus (L3 + R3).
    ("CapsLock", &["LS", "RS"], "FOCUS"),
    // GTA V's character wheel: the partner menu (hold D-pad right; RB, X
    // here, with it switches character).
    ("Alt", &["DpadRight", "StickHold"], "PARTNER MENU"),
    // GTA V's next and previous weapon: the quick swap, while aiming.
    ("WheelUp", &["SwapWeapon"], "SWAP (AIMING)"),
    ("WheelDown", &["SwapWeapon"], ""),
    ("G", &["DpadLeft"], ""),
    // RB has no on-foot key of the series; X gives it one, so that every
    // button the prompts name has a key.
    ("X", &["RB"], ""),
];
/// Cars, and what boats and motorbikes share with them.
const CAR: &[Bind] = &[
    ("W", &["RT"], "THROTTLE"),
    ("S", &["LT"], "BRAKE / REVERSE"),
    ("A", &["MoveLeft"], "STEER (A D)"),
    ("D", &["MoveRight"], ""),
    ("Space", &["RB"], "HANDBRAKE"),
    ("E", &["LS"], "HORN"),
    // B: a tap the headlights, held ducking behind the wheel.
    ("H", &["B"], "HEADLIGHTS"),
    ("X", &["B"], "DUCK (HOLD)"),
    // Hold D-pad left: the radio menu (the mouse picks); a double tap
    // switches the radio off and on.
    ("Q", &["DpadLeft", "StickHold"], "RADIO"),
    // Hold LB: the item wheel.
    ("Tab", &["LB", "StickHold"], "ITEM WHEEL"),
    // Drive-by: the title shoots from vehicles with RB; aiming is LB, as on
    // GTA V's pad (not in the guide).
    ("Mouse2", &["LB"], "AIM (LMB SHOOTS)"),
    ("Mouse1", &["RB"], ""),
    // X: the car door's attack, a motorbike's side kick (R: melee on foot).
    ("R", &["X"], "KICK / DOOR"),
    // The turn signals: D-pad left and right.
    ("Left", &["DpadLeft"], "SIGNALS (ARROWS)"),
    ("Right", &["DpadRight"], ""),
    // Every button a key.
    ("Shift", &["A"], ""),
    ("Ctrl", &["LS"], ""),
];
const BIKE: &[Bind] = &[
    ("Shift", &["MoveUp"], "LEAN FORWARD"),
    ("Ctrl", &["MoveDown"], "LEAN BACK"),
];
const BOAT: &[Bind] = &[("Space", &["RB"], "")];
/// Helicopters and planes alike: throttle, yaw, and pitch and roll on the
/// number pad or I/J/K/L.
const AIR: &[Bind] = &[
    ("W", &["RT"], "THROTTLE UP"),
    ("S", &["LT"], "THROTTLE DOWN"),
    ("A", &["LB"], "YAW LEFT"),
    ("D", &["RB"], "YAW RIGHT"),
    // The number pad, and I/J/K/L after it: the prompts show I/J/K/L (the
    // described key, and the ones bound last), as one cluster.
    ("Numpad8", &["MoveUp"], ""),
    ("Numpad5", &["MoveDown"], ""),
    ("Numpad4", &["MoveLeft"], ""),
    ("Numpad6", &["MoveRight"], ""),
    ("I", &["MoveUp"], "PITCH / ROLL (IJKL)"),
    ("K", &["MoveDown"], ""),
    ("J", &["MoveLeft"], ""),
    ("L", &["MoveRight"], ""),
    ("Space", &["A"], ""),
    ("E", &["DpadRight"], ""),
    // Every button a key, with the on-foot keys where they are free here.
    ("R", &["X"], ""),
    ("Ctrl", &["B"], ""),
    ("Shift", &["LS"], ""),
    ("Tab", &["LB"], ""),
];
const PLANE: &[Bind] = &[("G", &["LS"], "LANDING GEAR")];

/// The mouse settings.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct MouseSettings {
    pub sensitivity: f32,
    /// Counts a second that push the stick all the way at sensitivity 1.
    pub full: f32,
    pub deadzone: f32,
    /// How much turning past full is carried to the next frames (a flick
    /// faster than the stick turns still turns its whole way, this much
    /// later at most).
    pub carry: Duration,
    /// Degrees a count the camera turns by with direct look
    /// ([`super::camlook`]), at sensitivity 1.
    pub degrees: f32,
    pub invert: bool,
    /// The stick's push for a speed: `speed^curve` (1: in proportion).
    pub curve: f32,
    /// Counts that push the held stick ([`Out::StickHold`]) all the way, at
    /// sensitivity 1.
    pub hold: f32,
    /// The camera's turn while aiming (the right button held) is this
    /// much of the turn otherwise (`mouse aim`; 1: the same).
    pub aim: f32,
    /// While the title's map is up (a View key opened it), the mouse moves
    /// its cursor: the left stick (`mouse map`; 0: the right stick, as in
    /// the other menus).
    pub map: bool,
}

impl Default for MouseSettings {
    fn default() -> Self {
        MouseSettings {
            sensitivity: 1.0,
            full: 2500.0,
            // The title's own radial dead zone on both sticks is 0.25, the
            // rest scaled to 0..1 (`0x1401fede0`, values set at
            // `0x145b15fe0`): 0.25 plus the speed's share is the speed.
            deadzone: 0.25,
            carry: Duration::from_millis(100),
            degrees: 0.025,
            invert: false,
            curve: 1.0,
            hold: 400.0,
            aim: 1.0,
            map: true,
        }
    }
}

/// Both maps and the mouse settings.
#[derive(Clone, Debug)]
pub(super) struct Map {
    /// By [`MODES`].
    binds: [Vec<(Input, Vec<Out>)>; 6],
    pub mouse: MouseSettings,
}

impl Map {
    fn bind(&mut self, mode: usize, input: Input, outs: Vec<Out>) {
        let list = &mut self.binds[mode];
        list.retain(|(i, _)| *i != input);
        if !outs.is_empty() {
            list.push((input, outs));
        }
    }

    /// The default tables of map `mode`, in the order they apply.
    fn tables(mode: usize) -> &'static [&'static [Bind]] {
        match mode {
            0 => &[EVERY, FOOT],
            1 => &[EVERY, CAR],
            2 => &[EVERY, CAR, BIKE],
            3 => &[EVERY, CAR, BOAT],
            4 => &[EVERY, AIR],
            _ => &[EVERY, AIR, PLANE],
        }
    }

    pub(super) fn defaults() -> Map {
        let mut map = Map { binds: Default::default(), mouse: MouseSettings::default() };
        for mode in 0..MODES.len() {
            for table in Map::tables(mode) {
                for (key, outs, _) in *table {
                    let outs: Vec<Out> = outs.iter().map(|o| out_named(o).expect("default output")).collect();
                    for code in key_codes(key).expect("default key") {
                        map.bind(mode, code, outs.clone());
                    }
                }
            }
        }
        map
    }

    /// The hints of map `mode`: what each described default does, with the
    /// keys that do it now (a keymap may have moved it).
    pub(super) fn hints(&self, mode: usize) -> Vec<String> {
        let mut lines = Vec::new();
        let tables = Map::tables(mode);
        // The map's own first, then those of every map.
        for table in tables.iter().rev() {
            for (_, outs, label) in *table {
                if label.is_empty() {
                    continue;
                }
                let want: Vec<Out> = outs.iter().filter_map(|o| out_named(o)).collect();
                let keys: Vec<&str> = self.binds[mode]
                    .iter()
                    .filter(|(_, o)| *o == want)
                    .filter_map(|(i, _)| key_name(*i))
                    .collect();
                let mut keys = keys;
                keys.dedup();
                if keys.is_empty() {
                    continue;
                }
                let keys = keys.iter().take(2).copied().collect::<Vec<_>>().join("/");
                let line = format!("{keys:<9} {label}");
                if !lines.contains(&line) {
                    lines.push(line);
                }
            }
        }
        lines
    }

    /// The defaults changed by `text`, one change a line (see
    /// `keymap.example.txt`); the lines it could not read.
    pub(super) fn parse(text: &str) -> (Map, Vec<String>) {
        let mut map = Map::defaults();
        let mut bad = Vec::new();
        for line in text.lines() {
            let line = line.split('#').next().unwrap_or("").trim();
            if line.is_empty() {
                continue;
            }
            // A line that binds what an old default bound (the keys page
            // wrote it when an action was put back on its key) is read as
            // today's default for that key.
            if !old_default_lines(line).is_empty() {
                continue;
            }
            if !map.line(line) {
                bad.push(line.to_owned());
            }
        }
        (map, bad)
    }

    fn line(&mut self, line: &str) -> bool {
        let Some((left, right)) = line.split_once('=') else {
            return false;
        };
        let mut left = left.split_whitespace();
        let (Some(scope), Some(name), None) = (left.next(), left.next(), left.next()) else {
            return false;
        };
        let value = right.trim();
        if scope.eq_ignore_ascii_case("mouse") {
            let number = value.parse::<f32>().ok().filter(|v| v.is_finite() && *v >= 0.0);
            let Some(v) = number else { return false };
            let m = &mut self.mouse;
            match name.to_ascii_lowercase().as_str() {
                "sensitivity" => m.sensitivity = v,
                "full" if v > 0.0 => m.full = v,
                "deadzone" if v < 1.0 => m.deadzone = v,
                "carry" if v <= 1000.0 => m.carry = Duration::from_millis(v as u64),
                "degrees" if v <= 10.0 => m.degrees = v,
                // Older maps: no averaging is left to set.
                "smoothing" => {}
                "invert" => m.invert = v != 0.0,
                "curve" if (0.2..=3.0).contains(&v) => m.curve = v,
                "hold" if v > 0.0 => m.hold = v,
                "aim" if v > 0.0 && v <= 4.0 => m.aim = v,
                "map" => m.map = v != 0.0,
                _ => return false,
            }
            return true;
        }
        let modes: &[usize] = match scope.to_ascii_lowercase().as_str() {
            "foot" => &[0],
            "car" => &[1],
            "bike" | "motorbike" => &[2],
            "boat" => &[3],
            "heli" | "helicopter" => &[4],
            "plane" => &[5],
            "air" => &[4, 5],
            "drive" | "vehicle" | "vehicles" => &[1, 2, 3, 4, 5],
            "all" | "both" => &[0, 1, 2, 3, 4, 5],
            _ => return false,
        };
        let Some(codes) = key_codes(name) else { return false };
        let outs: Option<Vec<Out>> = value.split_whitespace().map(out_named).collect();
        let Some(outs) = outs else { return false };
        for code in codes {
            for &m in modes {
                self.bind(m, code, outs.clone());
            }
        }
        true
    }

    fn outs(&self, mode: usize, input: Input) -> &[Out] {
        self.binds[mode]
            .iter()
            .find(|(i, _)| *i == input)
            .map_or(&[], |(_, o)| o.as_slice())
    }
}

impl Map {
    /// The name of the key that does `out` in map `mode` (Y: also the
    /// get-in key), for the key caps over the title's button icons
    /// (`super::keyglyphs`): a described default's, as the hints have it,
    /// while it is still bound so; else the one bound last. A described key
    /// that presses more than one button (Focus: L3 and R3) names neither.
    pub(super) fn key_for(&self, mode: usize, out: Out) -> Option<&'static str> {
        let mode = mode.min(MODES.len() - 1);
        let does = |outs: &[Out]| outs.contains(&out) || (out == Out::Button(Y) && outs.contains(&Out::EnterExit));
        for table in Map::tables(mode).iter().rev() {
            for (key, outs, label) in *table {
                let outs: Vec<Out> = outs.iter().filter_map(|o| out_named(o)).collect();
                let pad_outs = outs.iter().filter(|o| **o != Out::StickHold).count();
                if label.is_empty() || pad_outs != 1 || !does(&outs) {
                    continue;
                }
                let bound = key_codes(key).unwrap_or_default().into_iter().find(|&c| does(self.outs(mode, c)));
                if let Some(name) = bound.and_then(key_name) {
                    return Some(name);
                }
            }
        }
        self.binds[mode].iter().rev().filter(|(_, o)| does(o)).find_map(|(i, _)| key_name(*i))
    }
}

/// The pad as keys and the mouse make it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct Pad {
    pub buttons: u32,
    pub left_trigger: f32,
    pub right_trigger: f32,
    pub left: (f32, f32),
    pub right: (f32, f32),
}

/// What the mouse did since the last step (its movement goes to the
/// title's reads, [`read_look`]).
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Motion {
    /// It moved.
    pub moved: bool,
    /// Wheel, in notches of 120 (up positive).
    pub wheel: i32,
}

/// Reads of the pad closer together than this are one read (two places of
/// one frame): the second gets the first's stick and takes no movement.
const SAME_READ: Duration = Duration::from_millis(5);
/// A read this long after the one before is the first after a pause or a
/// load: the movement since is dropped, not turned in one frame. (Frames of
/// 100 to 600 ms are common in play, `docs/history/core1.md` "2026-11-28 The defrag program's card cost and the stutter's causes": they are
/// frames, not pauses.)
const STALE: Duration = Duration::from_secs(1);

/// The mouse as the right stick, made at each of the title's reads of the
/// pad: all the movement since the read before, over the time since, is a
/// speed, so that each frame turns the camera by what the hand did in it.
/// What the stick cannot take (past full) is carried to the next reads, up
/// to [`MouseSettings::carry`] of full turning.
#[derive(Clone, Debug)]
pub(super) struct Look {
    pub settings: MouseSettings,
    /// Counts since the last read, and carried from it.
    acc: (f64, f64),
    carry: (f64, f64),
    last: Option<Duration>,
    stick: (f32, f32),
}

/// One read's look, for the trace.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct LookRead {
    pub stick: (f32, f32),
    /// Since the read before.
    pub span: Duration,
    /// Counts turned in (with what was carried in), and carried out.
    pub counts: (f64, f64),
    pub carried: (f64, f64),
    /// A second read of one frame, or the first after a pause.
    pub same: bool,
    pub stale: bool,
    /// The stick is the left one: the title's map is up and its cursor
    /// follows the mouse ([`map_mode`]).
    pub left: bool,
}

impl Look {
    pub(super) fn new(settings: MouseSettings) -> Look {
        Look { settings, acc: (0.0, 0.0), carry: (0.0, 0.0), last: None, stick: (0.0, 0.0) }
    }

    /// The mouse moved.
    pub(super) fn moved(&mut self, dx: i32, dy: i32) {
        self.acc.0 += f64::from(dx);
        self.acc.1 += f64::from(dy);
    }

    /// The mouse is let go (focus lost, FreeMouse): nothing waits.
    pub(super) fn drop_motion(&mut self) {
        self.acc = (0.0, 0.0);
        self.carry = (0.0, 0.0);
        self.stick = (0.0, 0.0);
    }

    /// The counts waiting, taken (direct look); the stick's own state starts
    /// again from `now`.
    pub(super) fn take_counts(&mut self, now: Duration) -> (f64, f64) {
        let counts = self.acc;
        self.drop_motion();
        self.last = Some(now);
        counts
    }

    /// The title reads the pad at `now`.
    pub(super) fn read(&mut self, now: Duration) -> LookRead {
        let Some(last) = self.last else {
            self.last = Some(now);
            self.drop_motion();
            return LookRead { stale: true, ..LookRead::default() };
        };
        let span = now.saturating_sub(last);
        if span < SAME_READ {
            return LookRead { stick: self.stick, span, same: true, ..LookRead::default() };
        }
        self.last = Some(now);
        if span > STALE {
            self.drop_motion();
            return LookRead { span, stale: true, ..LookRead::default() };
        }
        let m = self.settings;
        let total = (self.acc.0 + self.carry.0, self.acc.1 + self.carry.1);
        self.acc = (0.0, 0.0);
        self.stick = look(total.0 as f32, total.1 as f32, span, &m);
        // The stick turns at most `full` counts a second: the rest waits.
        let per_full = f64::from(m.full) / f64::from(m.sensitivity.max(1e-6));
        let can = per_full * span.as_secs_f64();
        let len = total.0.hypot(total.1);
        self.carry = if len > can && can > 0.0 {
            let left = (len - can).min(per_full * m.carry.as_secs_f64());
            (total.0 / len * left, total.1 / len * left)
        } else {
            (0.0, 0.0)
        };
        LookRead { stick: self.stick, span, counts: total, carried: self.carry, same: false, stale: false, left: false }
    }
}

/// One read of the pad: the movement `raw` goes to the camera as counts
/// (`direct`), or to the stick. The stick's clock runs on either way, so
/// that the first stick read after direct look measures from the read
/// before, not from now (which made every read "the same frame").
fn read_mode(look: &mut Look, raw: (i32, i32), now: Duration, direct: bool) -> (LookRead, Option<(f64, f64)>) {
    look.moved(raw.0, raw.1);
    if direct {
        let counts = look.take_counts(now);
        return (LookRead { counts, ..LookRead::default() }, Some(counts));
    }
    (look.read(now), None)
}

static LOOK: std::sync::Mutex<Option<Look>> = std::sync::Mutex::new(None);
/// The mouse is the title's (its window has the focus, not FreeMouse).
static CAPTURED: AtomicBool = AtomicBool::new(false);

/// The routing's clock: milliseconds since its first use, from 1 (0 is
/// "never" in the stamps below).
fn clock_ms() -> u64 {
    static START: std::sync::LazyLock<std::time::Instant> = std::sync::LazyLock::new(std::time::Instant::now);
    START.elapsed().as_millis() as u64 + 1
}

/// Where the title's last read of the pad sent the mouse.
static ROUTE: AtomicU8 = AtomicU8::new(ROUTE_STICK);
const ROUTE_STICK: u8 = 0;
const ROUTE_CAMERA: u8 = 1;
const ROUTE_KNOB: u8 = 2;
/// The left stick, while the title's map is up ([`map_mode`]).
const ROUTE_MAP: u8 = 3;

/// When a camera last took the mouse at its own update ([`camera_turn`]).
static CAMERA_AT: AtomicU64 = AtomicU64::new(0);
/// A camera that took the mouse this recently still has it: the title's
/// reads of the pad leave the movement for it (a frame is 5 to 600 ms;
/// longer, and the stick has it, as in menus where no camera turns).
const CAMERA_HOLDS_MS: u64 = 700;

/// Whether a camera takes the mouse now (camera look on, and one took it
/// lately).
fn camera_has_mouse() -> bool {
    let at = CAMERA_AT.load(Ordering::Relaxed);
    super::camlook::enabled() && at != 0 && clock_ms().saturating_sub(at) < CAMERA_HOLDS_MS
}

/// The icon movie's reads of the held-stick sign as last seen, and when
/// they last went up (a prompt drawing a right-stick icon is on screen:
/// [`super::keyglyphs::held_stick_reads`]).
static PROMPT_READS: AtomicU64 = AtomicU64::new(0);
static PROMPT_AT: AtomicU64 = AtomicU64::new(0);
/// A prompt seen this recently still wants the stick (its icons read the
/// sign every frame they are drawn).
const PROMPT_HOLDS_MS: u64 = 400;

/// Whether a prompt that wants the right stick held is on screen.
fn held_stick_prompt() -> bool {
    let reads = super::keyglyphs::held_stick_reads();
    let now = clock_ms();
    if PROMPT_READS.swap(reads, Ordering::Relaxed) != reads {
        let was = PROMPT_AT.swap(now, Ordering::Relaxed);
        if was == 0 || now.saturating_sub(was) >= PROMPT_HOLDS_MS {
            tracing::info!("keyboard and mouse: a prompt wants the right stick held; the mouse holds it");
        }
    }
    let at = PROMPT_AT.load(Ordering::Relaxed);
    at != 0 && now.saturating_sub(at) < PROMPT_HOLDS_MS
}

/// Whether the mouse is the right stick held like a knob now: a stick-hold
/// key (a selection wheel's), or a prompt that wants the stick held.
fn knob_wanted() -> bool {
    STICK_HOLD.load(Ordering::Relaxed) || held_stick_prompt()
}

// --- The title's pause, and its map. ---

/// The title's game clock as last seen, and the frame it was first seen at.
/// The title pauses (its menus, its map, loading) with that clock standing
/// still (`docs/topics/display.md` "Game time"), while every frame of play steps it
/// (by at least 1/3000 s, a whole millisecond at any rate we run at).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Stillness {
    clock: u32,
    frame: u64,
    seen: bool,
}

/// Frames the clock must stand still over to be a pause: one more than a
/// frame of play, whose reads of the pad and camera update see one value.
const PAUSE_FRAMES: u64 = 2;

impl Stillness {
    /// The clock reads `clock` at frame `frame`: whether it has stood still
    /// over [`PAUSE_FRAMES`] frames or more.
    fn observe(&mut self, clock: u32, frame: u64) -> bool {
        if !self.seen || clock != self.clock || frame < self.frame {
            *self = Stillness { clock, frame, seen: true };
            return false;
        }
        frame - self.frame >= PAUSE_FRAMES
    }
}

#[cfg(not(test))]
static STILLNESS: std::sync::Mutex<Stillness> =
    std::sync::Mutex::new(Stillness { clock: 0, frame: 0, seen: false });

/// For tests: whether the title is paused (outer `None`: not overridden).
#[cfg(test)]
static TEST_PAUSED: std::sync::Mutex<Option<bool>> = std::sync::Mutex::new(None);

/// Whether the title is paused now (its game clock stands still).
fn title_paused() -> bool {
    #[cfg(test)]
    return TEST_PAUSED.lock().unwrap_or_else(std::sync::PoisonError::into_inner).unwrap_or(false);
    #[cfg(not(test))]
    {
        let Some(clock) = super::camlook::title_clock() else { return false };
        let frame = crate::modules::vinput::glue::frame::current();
        STILLNESS.lock().unwrap_or_else(std::sync::PoisonError::into_inner).observe(clock, frame)
    }
}

/// When a View press (P, M, V: the title's map) armed map mode
/// ([`clock_ms`]); 0 not armed.
static MAP_ARMED_AT: AtomicU64 = AtomicU64::new(0);
/// The title paused since the View press: the map is up.
static MAP_UP: AtomicBool = AtomicBool::new(false);
/// A View press that has not paused the title this long after opened no
/// map (a cutscene, a phone call), and a running clock after a map was up
/// means play again: map mode ends.
const MAP_OPENS_MS: u64 = 1500;

/// A key pressed View: the map opens, or closes when it is up (map mode
/// armed, or not).
fn map_view_pressed(now_ms: u64) {
    if MAP_ARMED_AT.load(Ordering::Relaxed) != 0 {
        map_closed();
    } else {
        MAP_ARMED_AT.store(now_ms.max(1), Ordering::Relaxed);
        MAP_UP.store(false, Ordering::Relaxed);
    }
}

/// A key pressed Menu or B (Esc, Backspace: back out of the map), or View
/// with the map up: map mode ends.
fn map_closed() {
    MAP_ARMED_AT.store(0, Ordering::Relaxed);
    if MAP_UP.swap(false, Ordering::Relaxed) {
        tracing::info!("keyboard and mouse: the map closed; the mouse is the right stick (or the camera's) again");
    }
}

/// Whether the title's map is up at `now_ms` with the title `paused`: map
/// mode armed by a View press, and the title paused since. Ends map mode
/// once the title runs on (see [`MAP_OPENS_MS`]).
///
/// Why: the title's map moves its cursor with the left stick (as Rockstar's
/// pause maps do on a pad), and the mouse was the right stick, or a
/// camera's (camera look takes it while a camera updates), so the mouse
/// could not move the cursor (the user's report of 2026-12-01).
fn map_mode(now_ms: u64, paused: bool) -> bool {
    let armed = MAP_ARMED_AT.load(Ordering::Relaxed);
    if armed == 0 {
        return false;
    }
    if paused {
        if !MAP_UP.swap(true, Ordering::Relaxed) {
            tracing::info!("keyboard and mouse: the map is up; the mouse moves its cursor (the left stick)");
        }
        return true;
    }
    if now_ms.saturating_sub(armed) > MAP_OPENS_MS {
        map_closed();
    }
    false
}

/// Tests that touch the mouse's globals (here and in [`super::camlook`]):
/// one at a time.
#[cfg(test)]
pub(super) fn test_globals() -> std::sync::MutexGuard<'static, ()> {
    static ONE: std::sync::Mutex<()> = std::sync::Mutex::new(());
    ONE.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// For tests: what [`camera_turn`] hands (outer `None`: not overridden).
#[cfg(test)]
static TEST_TURN: std::sync::Mutex<Option<Option<(f64, f64)>>> = std::sync::Mutex::new(None);

#[cfg(test)]
pub(super) fn test_camera_counts(turn: Option<(f64, f64)>) {
    *TEST_TURN.lock().unwrap_or_else(std::sync::PoisonError::into_inner) = Some(turn);
}

/// For tests: [`camera_turn`] reads the mouse again.
#[cfg(test)]
pub(super) fn test_camera_counts_clear() {
    *TEST_TURN.lock().unwrap_or_else(std::sync::PoisonError::into_inner) = None;
}

/// At a camera's own update ([`super::camlook`]): the mouse's turn since the
/// camera last took it, radians (right, up), or `None` when the mouse is not
/// the camera's (not captured, the right stick held like a knob now, or the
/// title paused: a camera that still updates under its menus or its map
/// would take the mouse from them).
pub(crate) fn camera_turn() -> Option<(f64, f64)> {
    #[cfg(test)]
    if let Some(t) = *TEST_TURN.lock().unwrap_or_else(std::sync::PoisonError::into_inner) {
        return t;
    }
    if !CAPTURED.load(Ordering::Relaxed) || knob_wanted() || title_paused() {
        return None;
    }
    let m = look_state().as_ref()?.settings;
    CAMERA_AT.store(clock_ms(), Ordering::Relaxed);
    let (dx, dy) = (DX.swap(0, Ordering::Relaxed), DY.swap(0, Ordering::Relaxed));
    let aim = if AIMING.load(Ordering::Relaxed) { m.aim } else { 1.0 };
    let k = f64::from(m.degrees * m.sensitivity * aim).to_radians();
    let up = if m.invert { dy } else { -dy };
    if trace_on() && (dx, dy) != (0, 0) {
        tracing::info!("mouse: camera look, raw {dx:+} {dy:+}");
    }
    Some((f64::from(dx) * k, f64::from(up) * k))
}

fn look_state() -> std::sync::MutexGuard<'static, Option<Look>> {
    LOOK.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// The mouse turns the stick from now on, with `settings`.
pub(super) fn start_look(settings: MouseSettings) {
    *look_state() = Some(Look::new(settings));
}

/// From each poll: whether the mouse is the title's. When not, its
/// movement is dropped.
pub(super) fn capture(on: bool) {
    CAPTURED.store(on, Ordering::Relaxed);
    if !on {
        DX.swap(0, Ordering::Relaxed);
        DY.swap(0, Ordering::Relaxed);
        if let Some(look) = look_state().as_mut() {
            look.drop_motion();
        }
    }
}

/// The title reads the pad at `now`: the right stick the mouse makes, or
/// `None` when the mouse is not the title's (keys then have the stick).
pub(super) fn read_look(now: Duration) -> Option<LookRead> {
    let mut state = look_state();
    let look = state.as_mut()?;
    if !CAPTURED.load(Ordering::Relaxed) {
        DX.swap(0, Ordering::Relaxed);
        DY.swap(0, Ordering::Relaxed);
        look.drop_motion();
        return None;
    }
    if knob_wanted() {
        // The held stick: the mouse moves a knob that stays where it is
        // (a wheel's slot, hot-wiring's "drag left", the stick-hold key).
        let (dx, dy) = (DX.swap(0, Ordering::Relaxed), DY.swap(0, Ordering::Relaxed));
        let m = look.settings;
        let mut knob = KNOB.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        *knob = move_knob(*knob, dx as f32, dy as f32, m.hold / m.sensitivity.max(0.01), m.invert);
        look.take_counts(now);
        ROUTE.store(ROUTE_KNOB, Ordering::Relaxed);
        return Some(LookRead { stick: *knob, ..LookRead::default() });
    }
    *KNOB.lock().unwrap_or_else(std::sync::PoisonError::into_inner) = (0.0, 0.0);
    let paused = title_paused();
    if paused && map_cursor_live() {
        // The title's map: the mouse moves its own cursor (the left stick,
        // from the keys, pans the map under it; [`super::mapcursor`]).
        let (dx, dy) = (DX.swap(0, Ordering::Relaxed), DY.swap(0, Ordering::Relaxed));
        super::mapcursor::move_by(dx, dy);
        look.take_counts(now);
        ROUTE.store(ROUTE_MAP, Ordering::Relaxed);
        return Some(LookRead::default());
    }
    // Without the map's hook: the older map mode (the mouse as the left stick).
    let map = !super::mapcursor::installed() && look.settings.map && map_mode(clock_ms(), paused);
    if !paused && camera_has_mouse() {
        // A camera takes the movement at its own update (camera look): the
        // stick gets none, and its clock runs on.
        look.take_counts(now);
        ROUTE.store(ROUTE_CAMERA, Ordering::Relaxed);
        return Some(LookRead::default());
    }
    if ROUTE.swap(if map { ROUTE_MAP } else { ROUTE_STICK }, Ordering::Relaxed) == ROUTE_CAMERA {
        // The camera stopped taking it (a menu, a camera of its own): what
        // moved since its last frame was meant for it, not a stick's jolt.
        DX.swap(0, Ordering::Relaxed);
        DY.swap(0, Ordering::Relaxed);
        look.take_counts(now);
    }
    let (dx, dy) = (DX.swap(0, Ordering::Relaxed), DY.swap(0, Ordering::Relaxed));
    let (read, _) = read_mode(look, (dx, dy), now, false);
    if trace_on() {
        trace_read(&read, (dx, dy));
    }
    // The map's cursor: the same speed, on the left stick.
    Some(LookRead { left: map, ..read })
}

/// `VICTORY_MOUSE_TRACE=1`: a line for every read of the pad (time since
/// the read before, counts in, carried, the stick handed), and from the
/// mouse thread once a second its events and the longest wait between two.
pub(super) fn trace_on() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("VICTORY_MOUSE_TRACE").is_some_and(|v| v == "1"))
}

fn trace_read(r: &LookRead, raw: (i32, i32)) {
    let what = if r.stale {
        " stale (dropped)"
    } else if r.same {
        " same frame"
    } else if r.carried != (0.0, 0.0) {
        " past full"
    } else {
        ""
    };
    tracing::info!(
        "mouse read: dt {:.1} ms, raw {:+} {:+}, turned {:+.0} {:+.0}, carried {:+.0} {:+.0}, stick {:+.3} {:+.3}{what}",
        r.span.as_secs_f64() * 1000.0,
        raw.0,
        raw.1,
        r.counts.0,
        r.counts.1,
        r.carried.0,
        r.carried.1,
        r.stick.0,
        r.stick.1,
    );
}

/// A wheel notch is a press this long, then a gap, so that the title (at
/// 5 to 30 frames a second) sees each.
const NOTCH_ON: Duration = Duration::from_millis(120);
const NOTCH_OFF: Duration = Duration::from_millis(60);

/// The mapping's state between steps.
pub(super) struct Kbm {
    pub map: Map,
    /// The map on now ([`MODES`]) and the vehicle map used last.
    mode: usize,
    vehicle: usize,
    /// The hints are wanted (F1), and when the map last changed.
    pub hints_on: bool,
    pub changed_at: Option<Duration>,
    held_before: Vec<Input>,
    /// Wheel notches waiting, up (positive) or down, and the one pressed:
    /// the input and when its press, then its gap, ends.
    notches: i32,
    notch: Option<(Input, Duration, Duration)>,
    pub free_mouse: bool,
    /// The map the title's memory said last ([`super::vehicle`]); none
    /// while there has been no reading (then F switches the map itself).
    detected: Option<usize>,
    /// C3ATTACK: what an `Attack` key held now sends, chosen at its press
    /// (true: the melee button; false: RT).
    attack_melee: Option<bool>,
}

impl Kbm {
    pub(super) fn new(map: Map) -> Kbm {
        Kbm {
            map,
            mode: FOOT_MODE,
            vehicle: CAR_MODE,
            hints_on: true,
            changed_at: Some(Duration::ZERO),
            held_before: Vec::new(),
            notches: 0,
            notch: None,
            free_mouse: false,
            detected: None,
            attack_melee: None,
        }
    }

    /// What the title's memory says the player is in now (by [`MODES`]):
    /// the map follows when that changes. A map picked with End stays until
    /// the reading changes. C3MAPFOLLOW: the in-vehicle bit the reading
    /// tests changes seconds after the F that starts a get-in or get-out
    /// (docs/topics/controls.md "Maps and vehicle detection"); until then
    /// the keys stay the ones the title still treats the player by.
    pub(super) fn detected(&mut self, mode: usize, now: Duration) {
        if mode >= MODES.len() {
            return;
        }
        let changed = self.detected != Some(mode);
        self.detected = Some(mode);
        if changed && mode != self.mode {
            tracing::info!(map = MODES[mode], "keyboard and mouse: the title's player says");
            self.switch(mode, now);
        }
    }

    #[cfg(test)]
    pub(super) fn driving(&self) -> bool {
        self.mode != FOOT_MODE
    }

    /// The map on now, by [`MODES`] (the tests; the rest reads [`Kbm::mode_shown`]).
    #[cfg(test)]
    pub(super) fn mode(&self) -> usize {
        self.mode
    }

    /// The map the keys use now and their glyphs show: the on-foot one while the title's map is
    /// up, else [`Kbm::mode`]. C3MAPKEYS (the user, 2026-12-06: "WASD doesnt move the map, W and
    /// S like zooms"): in a car W and S are the triggers, which zoom the map; on foot they are the
    /// left stick, which pans it.
    pub(super) fn mode_shown(&self) -> usize {
        if map_cursor_live() && title_paused() { FOOT_MODE } else { self.mode }
    }

    fn switch(&mut self, to: usize, now: Duration) {
        self.mode = to;
        if VEHICLES.contains(&to) {
            self.vehicle = to;
        }
        self.changed_at = Some(now);
        tracing::info!(map = MODES[to], "keyboard and mouse");
    }

    /// What `input` does now: on the title's map ([`super::mapcursor`]) the
    /// left button picks (A: the waypoint), the right one backs out (B), the
    /// middle one is X and the wheel zooms (the triggers; unverified that
    /// they zoom the map); else the map `mode`'s binding.
    fn outs_now(&self, mode: usize, input: Input, on_map: bool) -> &[Out] {
        const PICK: [Out; 1] = [Out::Button(A)];
        const BACK: [Out; 1] = [Out::Button(B)];
        const THIRD: [Out; 1] = [Out::Button(X)];
        const ZOOM_IN: [Out; 1] = [Out::RightTrigger];
        const ZOOM_OUT: [Out; 1] = [Out::LeftTrigger];
        if on_map {
            match input {
                0x01 => return &PICK,
                0x02 => return &BACK,
                0x04 => return &THIRD,
                WHEEL_UP => return &ZOOM_IN,
                WHEEL_DOWN => return &ZOOM_OUT,
                _ => {}
            }
        }
        self.map.outs(mode, input)
    }

    /// One step at time `now` (monotonic): `held` are the keys and mouse
    /// buttons down, `motion` what the mouse did since the last step
    /// (nothing while the mouse is free). The mouse's movement is not in
    /// the pad: the title's reads put it in ([`read_look`]).
    pub(super) fn step(&mut self, held: &[Input], motion: Motion, now: Duration) -> Pad {
        let mut held: Vec<Input> = held.to_vec();
        // The wheel, one notch at a time.
        let wheel = motion.wheel.clamp(-20, 20);
        if wheel != 0 && wheel.signum() != self.notches.signum() {
            self.notches = 0;
        }
        self.notches += wheel;
        if let Some((_, _, gap_end)) = self.notch
            && now >= gap_end
        {
            self.notch = None;
        }
        if self.notch.is_none() && self.notches != 0 {
            let input = if self.notches > 0 { WHEEL_UP } else { WHEEL_DOWN };
            self.notches -= self.notches.signum();
            self.notch = Some((input, now + NOTCH_ON, now + NOTCH_ON + NOTCH_OFF));
        }
        if let Some((input, press_end, _)) = self.notch
            && now < press_end
        {
            held.push(input);
        }

        // Switches, on the press.
        let pressed: Vec<Input> = held.iter().copied().filter(|i| !self.held_before.contains(i)).collect();
        // On the title's map the mouse's buttons and wheel are the map's, and the keys are the
        // on-foot map's ([`Kbm::mode_shown`]).
        let on_map = map_cursor_live() && title_paused();
        let mode = if on_map { FOOT_MODE } else { self.mode };
        for &input in &pressed {
            for out in self.outs_now(mode, input, on_map).to_vec() {
                match out {
                    // C3MAPFOLLOW: with a reading, F only presses Y (below); the map
                    // changes when the title's player does ([`Kbm::detected`]). F on foot
                    // away from a car (a store) showed the car's keys for 5 s.
                    Out::EnterExit if self.detected.is_none() => {
                        let to = if self.mode == FOOT_MODE { self.vehicle } else { FOOT_MODE };
                        self.switch(to, now);
                    }
                    Out::ToggleMode => {
                        let to = if self.mode == FOOT_MODE {
                            self.vehicle
                        } else {
                            // The next vehicle, round to the first.
                            VEHICLES.start + (self.mode - VEHICLES.start + 1) % VEHICLES.len()
                        };
                        self.switch(to, now);
                    }
                    Out::Hints => {
                        self.hints_on = !self.hints_on;
                        self.changed_at = Some(now);
                    }
                    Out::DirectMouse => super::camlook::toggle(),
                    #[cfg(windows)]
                    Out::Settings => crate::modules::vinput::glue::menu::toggle(),
                    Out::FreeMouse => {
                        self.free_mouse = !self.free_mouse;
                        tracing::info!(free = self.free_mouse, "keyboard and mouse: the cursor");
                    }
                    // The title's map: View opens it (and closes it), Menu
                    // and B back out of it ([`map_mode`]).
                    Out::Attack => {
                        let melee = hand_melee();
                        if self.attack_melee.is_none() {
                            let counter = if melee { &ATTACKS_MELEE } else { &ATTACKS_RT };
                            counter.fetch_add(1, Ordering::Relaxed);
                        }
                        self.attack_melee.get_or_insert(melee);
                    }
                    Out::Button(b) if b & bits::VIEW != 0 => map_view_pressed(clock_ms()),
                    Out::Button(b) if b & (bits::MENU | bits::B) != 0 => map_closed(),
                    _ => {}
                }
            }
        }
        self.held_before = held.clone();

        // Keys, by the map they were pressed in (a key held across a switch
        // keeps doing what it did until let go would be nicer; the switch
        // key is rarely held with others).
        let mut pad = Pad::default();
        let mut dirs = [[0.0f32; 4]; 2];
        let mut hold = false;
        let mut swap = false;
        let mut attack = false;
        for &input in &held {
            for out in self.outs_now(mode, input, on_map) {
                match *out {
                    Out::Button(b) => pad.buttons |= b,
                    Out::EnterExit => pad.buttons |= Y,
                    Out::LeftTrigger => pad.left_trigger = 1.0,
                    Out::RightTrigger => pad.right_trigger = 1.0,
                    Out::Stick(right, dir) => dirs[usize::from(right)][usize::from(dir)] = 1.0,
                    Out::StickHold => hold = true,
                    Out::SwapWeapon => swap = true,
                    Out::Attack => attack = true,
                    Out::ToggleMode | Out::FreeMouse | Out::Hints | Out::DirectMouse | Out::Settings => {}
                }
            }
        }
        if swap && pad.left_trigger > 0.0 {
            pad.buttons |= Y;
        }
        if attack {
            // Chosen at the press (a key held into this step without one:
            // what the hands hold now).
            if *self.attack_melee.get_or_insert_with(hand_melee) {
                pad.buttons |= melee_button();
            } else {
                pad.right_trigger = 1.0;
            }
        } else {
            self.attack_melee = None;
        }
        let stick = |d: [f32; 4]| {
            let (x, y) = (d[3] - d[2], d[0] - d[1]);
            // Diagonals as far as one direction, as a stick's are.
            let len = (x * x + y * y).sqrt();
            if len > 1.0 { (x / len, y / len) } else { (x, y) }
        };
        pad.left = stick(dirs[0]);
        pad.right = stick(dirs[1]);
        AIMING.store(pad.left_trigger > 0.0, Ordering::Relaxed);
        STICK_HOLD.store(hold, Ordering::Relaxed);
        pad
    }
}

/// A stick-hold key is down ([`Out::StickHold`]: one alone, or a key that
/// holds a selection wheel open, where the right stick picks a slot).
static STICK_HOLD: AtomicBool = AtomicBool::new(false);
/// A key holds the left trigger (aim): the camera turns by `mouse aim`.
static AIMING: AtomicBool = AtomicBool::new(false);
/// The held stick's knob (right, up), -1..1, while the key is down.
static KNOB: std::sync::Mutex<(f32, f32)> = std::sync::Mutex::new((0.0, 0.0));

/// The knob moved by `dx`, `dy` counts (screen y down), `per` counts for
/// full deflection; kept within the unit circle.
fn move_knob(knob: (f32, f32), dx: f32, dy: f32, per: f32, invert: bool) -> (f32, f32) {
    let per = per.max(1.0);
    let up = if invert { dy } else { -dy };
    let (x, y) = (knob.0 + dx / per, knob.1 + up / per);
    let len = (x * x + y * y).sqrt();
    if len > 1.0 { (x / len, y / len) } else { (x, y) }
}

/// The right stick for `dx`, `dy` counts in `window` (screen y down).
fn look(dx: f32, dy: f32, window: Duration, m: &MouseSettings) -> (f32, f32) {
    let seconds = window.as_secs_f32().max(0.001);
    let scale = m.sensitivity / (m.full * seconds);
    let (x, y) = (dx * scale, -dy * scale);
    let y = if m.invert { -y } else { y };
    let len = (x * x + y * y).sqrt();
    if len < 0.004 {
        return (0.0, 0.0);
    }
    let out = m.deadzone + (1.0 - m.deadzone) * len.min(1.0).powf(m.curve);
    (x / len * out, y / len * out)
}

// --- The host's side: raw mouse movement, the cursor held in the window. ---

static DX: AtomicI32 = AtomicI32::new(0);
static DY: AtomicI32 = AtomicI32::new(0);
static WHEEL: AtomicI32 = AtomicI32::new(0);
/// The mouse moved since the last poll.
static MOVED: AtomicBool = AtomicBool::new(false);
/// The cursor is held in the title's window and hidden.
static HELD: AtomicBool = AtomicBool::new(false);

/// Whether keys and the mouse are a pad (`VICTORY_KBM`, on by default).
pub(super) fn on() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("VICTORY_KBM").is_none_or(|v| v != "0"))
}

// --- What other modules ask: the player's vehicle, the input in use, the map. ---

/// What the title's player is in by [`MODES`] (from its memory,
/// [`super::vehicle`]); 255: not read.
static PLAYER_IN: AtomicU8 = AtomicU8::new(255);
/// The keyboard and mouse were used last (not a pad).
static KEYBOARD: AtomicBool = AtomicBool::new(true);
/// C3ATTACK: the player's hands hold nothing or a melee weapon (the title's
/// memory, [`super::weapon`]); false also when not read: the left button RT.
static HAND_MELEE: AtomicBool = AtomicBool::new(false);
/// C3ATTACK: the melee attack's button (`VICTORY_MELEE_BUTTON`: X, or B). X since
/// C3MELEEX: the user's play sent B 59 times unarmed and it never attacked; the
/// user attacks with Square, X (docs/topics/controls.md "Key map").
static MELEE_BUTTON: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(X);
/// C3ATTACK: `Attack` presses sent as RT and as the melee button.
static ATTACKS_RT: AtomicU64 = AtomicU64::new(0);
static ATTACKS_MELEE: AtomicU64 = AtomicU64::new(0);

/// What the player's hands hold ([`super::weapon`]); `None`: not known
/// (the left button RT).
pub(super) fn set_hand(hand: Option<super::weapon::Hand>) {
    HAND_MELEE.store(hand.is_some_and(super::weapon::Hand::melee), Ordering::Relaxed);
}

fn hand_melee() -> bool {
    HAND_MELEE.load(Ordering::Relaxed)
}

fn melee_button() -> u32 {
    MELEE_BUTTON.load(Ordering::Relaxed)
}

/// `Attack` presses since the last call: (as RT, as the melee button).
pub(super) fn take_attack_counts() -> (u64, u64) {
    (ATTACKS_RT.swap(0, Ordering::Relaxed), ATTACKS_MELEE.swap(0, Ordering::Relaxed))
}

pub(super) fn set_player_in(mode: usize) {
    PLAYER_IN.store(mode.min(254) as u8, Ordering::Relaxed);
}

pub(super) fn set_keyboard_in_use(on: bool) {
    KEYBOARD.store(on, Ordering::Relaxed);
}

/// Whether the title's player is in a vehicle (its memory says so).
pub(crate) fn player_in_vehicle() -> bool {
    VEHICLES.contains(&usize::from(PLAYER_IN.load(Ordering::Relaxed)))
}

/// Whether the keyboard and mouse are what is played with now.
pub(crate) fn keyboard_in_use() -> bool {
    KEYBOARD.load(Ordering::Relaxed)
}

/// For tests: whether the map's cursor is live (`None`: not overridden).
#[cfg(test)]
static TEST_MAP_LIVE: std::sync::Mutex<Option<bool>> = std::sync::Mutex::new(None);

/// Whether the title's map is up with its cursor hooked.
fn map_cursor_live() -> bool {
    #[cfg(test)]
    if let Some(v) = *TEST_MAP_LIVE.lock().unwrap_or_else(std::sync::PoisonError::into_inner) {
        return v;
    }
    super::mapcursor::installed() && super::mapcursor::live()
}

// --- Switches the settings menu changes while the game runs. ---

/// The settings' version last applied ([`apply_switches`]).
static SWITCHES_SEEN: AtomicU64 = AtomicU64::new(u64::MAX);

/// Whether the menu changed a switch since the last call.
pub(super) fn switches_changed() -> bool {
    let now = crate::modules::vinput::glue::settings::version();
    SWITCHES_SEEN.swap(now, Ordering::Relaxed) != now
}

/// A switch as the menu or the launcher has it now.
fn switch(name: &str) -> Option<String> {
    crate::modules::vinput::glue::settings::next(name).map(|v| v.trim().to_owned()).filter(|v| !v.is_empty())
}

/// The mouse switches over the keymap's values: `VICTORY_MOUSE_SENS`,
/// `VICTORY_MOUSE_INVERT`, `VICTORY_MOUSE_AIM`; and the others the menu
/// changes live: `VICTORY_MAP_CURSOR_SPEED`, `VICTORY_VEHICLE_AUTO_CENTER`.
/// Returns `VICTORY_KEY_HINTS` (on unless `0`).
pub(super) fn apply_switches(mouse: &mut MouseSettings) -> bool {
    let number = |n: &str| switch(n).and_then(|v| v.parse::<f32>().ok()).filter(|v| v.is_finite() && *v > 0.0);
    if let Some(v) = number("VICTORY_MOUSE_SENS") {
        mouse.sensitivity = v.min(20.0);
    }
    if let Some(v) = switch("VICTORY_MOUSE_INVERT") {
        mouse.invert = v == "1" || v.eq_ignore_ascii_case("on");
    }
    if let Some(v) = number("VICTORY_MOUSE_AIM") {
        mouse.aim = v.min(4.0);
    }
    if let Some(v) = number("VICTORY_MAP_CURSOR_SPEED") {
        super::mapcursor::set_speed(v);
    }
    let melee = match switch("VICTORY_MELEE_BUTTON").as_deref() {
        Some(v) if v.eq_ignore_ascii_case("b") => B,
        _ => X,
    };
    if MELEE_BUTTON.swap(melee, Ordering::Relaxed) != melee {
        tracing::info!(button = if melee == X { "X" } else { "B" }, "keyboard and mouse: the melee attack's button (VICTORY_MELEE_BUTTON)");
    }
    super::camlook::set_auto_center(super::camlook::AutoCenter::parse(switch("VICTORY_VEHICLE_AUTO_CENTER").as_deref()));
    // Camera look: only when the menu changed it (F9 switches it too).
    static LOOK_SEEN: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);
    let look = switch("VICTORY_CAMERA_LOOK");
    let mut seen = LOOK_SEEN.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    if *seen != look {
        if seen.is_some() || look.is_some() {
            super::camlook::set_enabled(look.as_deref().is_none_or(|v| v != "0"));
        }
        *seen = look;
    }
    drop(seen);
    if let Some(look) = look_state().as_mut() {
        look.settings = *mouse;
    }
    switch("VICTORY_KEY_HINTS").is_none_or(|v| v != "0")
}

// --- The keymap file, and its keys page in the settings menu. ---

/// The keymap's file: `VICTORY_KEYMAP`, else `keymap.txt` in the data
/// folder (the settings menu writes there).
pub(crate) fn keymap_path() -> Option<std::path::PathBuf> {
    std::env::var_os("VICTORY_KEYMAP")
        .map(std::path::PathBuf::from)
        .or_else(|| crate::modules::vinput::glue::settings::data_dir().map(|d| d.join("keymap.txt")))
}

/// Bumped when the menu writes the keymap: the host reads it again.
static KEYMAP_VERSION: AtomicU64 = AtomicU64::new(0);

/// CGBJ (the mod menu's clash check): what the keys page shows, as a
/// version for the shared page: the key map's version, whether the page is
/// ours and whether its file can be found yet.
pub(super) fn keys_version() -> u64 {
    let ours = crate::modules::vinput::glue::menu::key_bindings().is_some();
    KEYMAP_VERSION.load(Ordering::Relaxed) * 4 + u64::from(ours) * 2 + u64::from(keymap_path().is_some())
}

/// larp's own keys, taken whatever the key map says.
const LARPS_KEYS: [(u8, &str); 3] = [(0x72, "larp's performance panel"), (0x76, "larp's frame capture"), (0x79, "the settings menu (F10)")];

/// CGBJ (the mod menu's clash check, `gameinput` `publish_keys`): every key
/// and mouse button our key map takes now, with what it does in the game
/// ("jump; handbrake (car, motorbike)"), then larp's own; with larp's input
/// (no key map of ours), larp's alone. The trainer's Key bindings page warns
/// with this before it takes one.
pub(super) fn taken_keys() -> Vec<(u8, String)> {
    let mut by_key: Vec<(u8, Vec<(String, usize)>)> = Vec::new();
    if crate::modules::vinput::glue::menu::key_bindings().is_some() {
        by_key = key_uses(&load_quiet());
    }
    let mut out: Vec<(u8, String)> = by_key.into_iter().map(|(vk, uses)| (vk, uses_text(&uses))).collect();
    for (vk, what) in LARPS_KEYS {
        match out.iter_mut().find(|(k, _)| *k == vk) {
            Some((_, text)) => *text = format!("{what}; {text}"),
            None => out.push((vk, what.to_owned())),
        }
    }
    out
}

/// Each key's uses in `map`: what it does, and the maps it does it in (bits by [`MODES`]).
fn key_uses(map: &Map) -> Vec<(u8, Vec<(String, usize)>)> {
    let mut by_key: Vec<(u8, Vec<(String, usize)>)> = Vec::new();
    for mode in 0..MODES.len() {
        let labelled: Vec<(Vec<Input>, &str)> =
            page_actions(mode).into_iter().map(|(_, outs, label)| (action_keys(map, mode, outs, label), label)).collect();
        for (input, outs) in &map.binds[mode] {
            let Ok(vk) = u8::try_from(*input) else { continue };
            let what = labelled.iter().find(|(keys, _)| keys.contains(input)).map_or_else(
                || {
                    let names: Vec<&str> =
                        outs.iter().filter_map(|o| OUT_NAMES.iter().find(|(_, x)| x == o).map(|(n, _)| *n)).collect();
                    format!("the pad's {}", names.join(" + "))
                },
                |(_, label)| label.to_lowercase(),
            );
            let at = match by_key.iter().position(|(k, _)| *k == vk) {
                Some(at) => at,
                None => {
                    by_key.push((vk, Vec::new()));
                    by_key.len() - 1
                }
            };
            let uses = &mut by_key[at].1;
            match uses.iter_mut().find(|(w, _)| *w == what) {
                Some((_, modes)) => *modes |= 1 << mode,
                None => uses.push((what, 1 << mode)),
            }
        }
    }
    by_key
}

/// "jump; handbrake (car, motorbike)": a use in every map without its maps.
fn uses_text(uses: &[(String, usize)]) -> String {
    const NAMES: [&str; 6] = ["on foot", "car", "motorbike", "boat", "helicopter", "plane"];
    let all = (1 << MODES.len()) - 1;
    uses.iter()
        .map(|(what, modes)| {
            if *modes == all {
                what.clone()
            } else {
                let maps: Vec<&str> = (0..MODES.len()).filter(|m| modes & (1 << m) != 0).map(|m| NAMES[m]).collect();
                format!("{what} ({})", maps.join(", "))
            }
        })
        .collect::<Vec<_>>()
        .join("; ")
}

/// The default map's keys as [`taken_keys`] says them (tests).
#[cfg(test)]
pub(super) fn key_uses_text_for_tests() -> Vec<(u8, String)> {
    key_uses(&Map::defaults()).into_iter().map(|(vk, uses)| (vk, uses_text(&uses))).collect()
}

/// Whether the menu wrote the keymap since the last call.
pub(super) fn keymap_changed() -> bool {
    static SEEN: AtomicU64 = AtomicU64::new(0);
    let now = KEYMAP_VERSION.load(Ordering::Relaxed);
    SEEN.swap(now, Ordering::Relaxed) != now
}

/// A key's name as the keymap file writes it (Shift, Ctrl, Alt for either
/// of the pair).
fn file_name(vk: Input) -> Option<String> {
    if let Some((name, _)) = KEY_NAMES.iter().find(|(_, codes)| codes.contains(&vk)) {
        return Some((*name).to_owned());
    }
    match vk {
        0x30..=0x39 | 0x41..=0x5A => Some(char::from(vk as u8).to_string()),
        0x60..=0x69 => Some(format!("Numpad{}", vk - 0x60)),
        0x70..=0x87 => Some(format!("F{}", vk - 0x6F)),
        _ => None,
    }
}

/// The maps a default table is in, by [`MODES`], and the keymap's scope
/// names for them.
fn table_scopes(table: &'static [Bind]) -> Vec<(usize, &'static str)> {
    const NAMES: [&str; 6] = ["foot", "car", "bike", "boat", "heli", "plane"];
    (0..MODES.len())
        .filter(|&m| Map::tables(m).iter().any(|t| *t == table))
        .map(|m| (m, NAMES[m]))
        .collect()
}

/// The actions the keys page lists for map `mode`: each described default
/// (its table and outputs), the map's own first, then those of every map.
fn page_actions(mode: usize) -> Vec<(&'static [Bind], &'static [&'static str], &'static str)> {
    let mut out: Vec<(&'static [Bind], &'static [&'static str], &'static str)> = Vec::new();
    for table in Map::tables(mode).iter().rev() {
        for (_, outs, label) in *table {
            if !label.is_empty() && !out.iter().any(|(_, _, l)| l == label) {
                out.push((table, outs, label));
            }
        }
    }
    out
}

/// The keys that do action `label` (its `outs`) in map `mode` now: those
/// bound to its outputs, less the default keys of the map's other rows
/// with the same outputs while they keep them (the left button shoots
/// from a car with RB, as Space's handbrake: moving the handbrake leaves
/// it).
fn action_keys(map: &Map, mode: usize, outs: &[&str], label: &str) -> Vec<Input> {
    let want: Vec<Out> = outs.iter().filter_map(|o| out_named(o)).collect();
    let others: Vec<Input> = Map::tables(mode)
        .iter()
        .flat_map(|t| t.iter())
        .filter(|(_, o, l)| *l != label && *o == outs)
        .flat_map(|(k, _, _)| key_codes(k).unwrap_or_default())
        .collect();
    let mut keys: Vec<Input> = map.binds[mode]
        .iter()
        .filter(|(i, o)| *o == want && !others.contains(i))
        .map(|(i, _)| *i)
        .collect();
    keys.sort_unstable();
    keys
}

/// The keymap's lines that put `outs` of `table` on `key` (and take them
/// off `old`, the keys that did them in map `mode`).
fn rebind_lines(table: &'static [Bind], outs: &[&str], old: &[Input], key: Input) -> Option<Vec<String>> {
    let new = file_name(key)?;
    let mut lines = Vec::new();
    for (_, scope) in table_scopes(table) {
        for &o in old {
            if o != key && let Some(name) = file_name(o) {
                lines.push(format!("{scope} {name} ="));
            }
        }
        lines.push(format!("{scope} {new} = {}", outs.join(" ")));
    }
    Some(lines)
}

/// The keys page of the settings menu ([`victory_gpu::menu::KeyBindings`]).
pub(super) struct KeysPage;

impl KeysPage {
    fn current() -> Map {
        load_quiet()
    }
}

impl crate::modules::vinput::glue::menu::KeyBindings for KeysPage {
    fn maps(&self) -> &'static [&'static str] {
        &MODES
    }

    fn actions(&self, mode: usize) -> Vec<(String, String)> {
        let map = KeysPage::current();
        page_actions(mode)
            .into_iter()
            .map(|(_, outs, label)| {
                let mut keys: Vec<&str> = action_keys(&map, mode, outs, label).into_iter().filter_map(key_name).collect();
                keys.dedup();
                (label.to_owned(), if keys.is_empty() { "-".to_owned() } else { keys.join(" / ") })
            })
            .collect()
    }

    fn bind(&self, mode: usize, action: usize, vk: u8) -> Result<String, String> {
        let actions = page_actions(mode);
        let (table, outs, label) = *actions.get(action).ok_or("no such action")?;
        let map = KeysPage::current();
        let old = action_keys(&map, mode, outs, label);
        let key = Input::from(vk);
        let lines = rebind_lines(table, outs, &old, key).ok_or("that key cannot be bound")?;
        let path = keymap_path().ok_or("no keymap file (no data folder)")?;
        let mut text = std::fs::read_to_string(&path).unwrap_or_else(|_| {
            "# Written by VIctory's settings menu (F1, KEYS): later lines win. See keymap.example.txt.\n".to_owned()
        });
        if !text.ends_with('\n') {
            text.push('\n');
        }
        text.push_str(&format!("# {} {label}\n", MODES[mode]));
        for line in &lines {
            text.push_str(line);
            text.push('\n');
        }
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        }
        let partial = path.with_extension("txt.new");
        std::fs::write(&partial, text).map_err(|e| e.to_string())?;
        std::fs::rename(&partial, &path).map_err(|e| e.to_string())?;
        KEYMAP_VERSION.fetch_add(1, Ordering::Relaxed);
        let name = key_name(key).unwrap_or("?").to_owned();
        tracing::info!(map = MODES[mode], action = label, key = %name, file = %path.display(), "settings menu: key bound");
        Ok(name)
    }

    fn reset(&self) -> Result<(), String> {
        let path = keymap_path().ok_or("no keymap file")?;
        if path.exists() {
            std::fs::rename(&path, path.with_extension("txt.bak")).map_err(|e| e.to_string())?;
        }
        KEYMAP_VERSION.fetch_add(1, Ordering::Relaxed);
        tracing::info!(file = %path.display(), "settings menu: keys back to the defaults (the old file kept as .bak)");
        Ok(())
    }
}

/// The keymap without logging (the menu reads it each time it draws).
fn load_quiet() -> Map {
    keymap_path()
        .and_then(|p| std::fs::read_to_string(p).ok())
        .map_or_else(Map::defaults, |t| Map::parse(&t).0)
}

/// The map: the keymap file ([`keymap_path`]) over the defaults.
pub(super) fn load() -> Map {
    let Some(path) = keymap_path().filter(|p| std::env::var_os("VICTORY_KEYMAP").is_some() || p.exists()) else {
        return Map::defaults();
    };
    match std::fs::read_to_string(&path) {
        Ok(text) => {
            let (map, bad) = Map::parse(&text);
            for line in bad {
                tracing::warn!(%line, "keymap: line not understood, left out");
            }
            for line in old_default_lines(&text) {
                tracing::info!(%line, "keymap: a line binding an old default, read as today's default for its key (C3ATTACK: the left button attacks by what is in hand)");
            }
            tracing::info!(path = %std::path::Path::new(&path).display(), "keymap read");
            map
        }
        Err(e) => {
            tracing::warn!(path = %std::path::Path::new(&path).display(), error = %e, "keymap not read; the defaults hold");
            Map::defaults()
        }
    }
}

/// Movement since the last call (wheel in notches).
pub(super) fn take_motion() -> Motion {
    Motion {
        moved: MOVED.swap(false, Ordering::Relaxed),
        wheel: WHEEL.swap(0, Ordering::Relaxed) / 120,
    }
}

/// Whether the cursor is hidden over the title's window now (its window
/// procedure asks, [`super::lifecycle`]).
pub(crate) fn cursor_hidden() -> bool {
    HELD.load(Ordering::Relaxed)
}

#[cfg(windows)]
pub(super) mod host {
    use std::sync::atomic::Ordering;

    use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows_sys::Win32::UI::Input::{
        GetRawInputData, HRAWINPUT, MOUSE_MOVE_ABSOLUTE, RAWINPUT, RAWINPUTDEVICE, RAWINPUTHEADER,
        RID_INPUT, RIDEV_INPUTSINK, RIM_TYPEMOUSE, RegisterRawInputDevices,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        self as wm, ClipCursor, CreateWindowExW, DefWindowProcW, DispatchMessageW, GetClientRect,
        GetMessageW, HWND_MESSAGE, MSG, RI_MOUSE_WHEEL, RegisterClassW, WNDCLASSW,
    };
    use windows_sys::core::w;

    use super::{DX, DY, HELD, MOVED, WHEEL};

    /// Starts the thread that reads raw mouse movement (once).
    pub(in super::super) fn start() {
        static STARTED: std::sync::Once = std::sync::Once::new();
        STARTED.call_once(|| {
            let spawned = std::thread::Builder::new()
                .name("victory-mouse".into())
                .spawn(run);
            if let Err(e) = spawned {
                tracing::warn!(error = %e, "keyboard and mouse: no mouse thread");
            }
        });
    }

    fn run() {
        // SAFETY: a message-only window of this thread and its loop.
        unsafe {
            let instance = GetModuleHandleW(std::ptr::null());
            let class = WNDCLASSW {
                lpfnWndProc: Some(proc_),
                hInstance: instance,
                lpszClassName: w!("VIctoryMouse"),
                ..std::mem::zeroed()
            };
            RegisterClassW(&class);
            let hwnd = CreateWindowExW(
                0,
                w!("VIctoryMouse"),
                w!(""),
                0,
                0,
                0,
                0,
                0,
                HWND_MESSAGE,
                std::ptr::null_mut(),
                instance,
                std::ptr::null(),
            );
            if hwnd.is_null() {
                tracing::warn!("keyboard and mouse: no window for raw input");
                return;
            }
            let device = RAWINPUTDEVICE {
                usUsagePage: 0x01,
                usUsage: 0x02,
                // Movement arrives whichever window has the focus; it is used
                // only while ours has it.
                dwFlags: RIDEV_INPUTSINK,
                hwndTarget: hwnd,
            };
            if RegisterRawInputDevices(&device, 1, size_of::<RAWINPUTDEVICE>() as u32) == 0 {
                tracing::warn!("keyboard and mouse: raw mouse input not registered");
                return;
            }
            tracing::info!("keyboard and mouse: reading the mouse");
            let mut msg: MSG = std::mem::zeroed();
            while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
                DispatchMessageW(&msg);
            }
        }
    }

    unsafe extern "system" fn proc_(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
        if msg == wm::WM_INPUT {
            let mut raw: RAWINPUT = unsafe { std::mem::zeroed() };
            let mut size = size_of::<RAWINPUT>() as u32;
            // SAFETY: room for one mouse report.
            let got = unsafe {
                GetRawInputData(
                    lparam as HRAWINPUT,
                    RID_INPUT,
                    (&raw mut raw).cast(),
                    &mut size,
                    size_of::<RAWINPUTHEADER>() as u32,
                )
            };
            if got != u32::MAX && raw.header.dwType == RIM_TYPEMOUSE {
                // SAFETY: a mouse report, as its header says.
                let mouse = unsafe { raw.data.mouse };
                if mouse.usFlags & MOUSE_MOVE_ABSOLUTE == 0 && (mouse.lLastX != 0 || mouse.lLastY != 0) {
                    DX.fetch_add(mouse.lLastX, Ordering::Relaxed);
                    DY.fetch_add(mouse.lLastY, Ordering::Relaxed);
                    MOVED.store(true, Ordering::Relaxed);
                    if super::trace_on() {
                        trace_event();
                    }
                }
                // SAFETY: the button half of the union.
                let buttons = unsafe { mouse.Anonymous.Anonymous };
                if u32::from(buttons.usButtonFlags) & RI_MOUSE_WHEEL != 0 {
                    WHEEL.fetch_add(i32::from(buttons.usButtonData as i16), Ordering::Relaxed);
                }
            }
        }
        // SAFETY: the default handling (it frees the raw input).
        unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
    }

    /// `VICTORY_MOUSE_TRACE`: movement events a second and the longest wait
    /// between two (a mouse reports every 1 to 8 ms while it moves; longer
    /// waits while moving are this thread held up).
    fn trace_event() {
        use std::cell::Cell;
        use std::time::{Duration, Instant};
        thread_local! {
            static SINCE: Cell<Option<Instant>> = const { Cell::new(None) };
            static LAST: Cell<Option<Instant>> = const { Cell::new(None) };
            static EVENTS: Cell<u32> = const { Cell::new(0) };
            static LONGEST: Cell<Duration> = const { Cell::new(Duration::ZERO) };
        }
        let now = Instant::now();
        // A wait over 100 ms is the hand at rest, not the thread.
        if let Some(gap) = LAST.get().map(|t| now - t).filter(|g| *g < Duration::from_millis(100)) {
            LONGEST.set(LONGEST.get().max(gap));
        }
        LAST.set(Some(now));
        EVENTS.set(EVENTS.get() + 1);
        let since = *SINCE.get().get_or_insert(now);
        SINCE.set(Some(since));
        if now - since >= Duration::from_secs(1) {
            tracing::info!(
                "mouse events: {} in {:.2} s, longest wait between two while moving {:.1} ms",
                EVENTS.get(),
                (now - since).as_secs_f64(),
                LONGEST.get().as_secs_f64() * 1000.0
            );
            SINCE.set(Some(now));
            EVENTS.set(0);
            LONGEST.set(Duration::ZERO);
        }
    }

    /// Holds the cursor in `window`'s client area (hidden there by the
    /// window's procedure), or lets it go (`None`). Never held while a
    /// benchmark keeps the user's input from the game: the cursor stays free
    /// for other windows (docs/topics/controls.md, "Hotkeys, benchmark input block, auto-start, focus").
    pub(in super::super) fn hold(window: Option<HWND>) {
        let window = window.filter(|_| !super::super::gameinput::blocking());
        let Some(hwnd) = window else {
            if HELD.swap(false, Ordering::Relaxed) {
                crate::modules::vinput::glue::cursor_held(false);
                // SAFETY: frees the cursor.
                unsafe { ClipCursor(std::ptr::null()) };
            }
            return;
        };
        // Told before the clip: a crash between the two still frees it. Never
        // again once the process is ending (`victory_loader::release_cursor`).
        if !crate::modules::vinput::glue::cursor_held(true) {
            return;
        }
        // SAFETY: plain queries on a window of this process.
        unsafe {
            let mut client = RECT::default();
            if GetClientRect(hwnd, &mut client) == 0 || client.right <= 0 || client.bottom <= 0 {
                return;
            }
            let mut top_left = POINT { x: 0, y: 0 };
            let mut bottom_right = POINT { x: client.right, y: client.bottom };
            windows_sys::Win32::Graphics::Gdi::ClientToScreen(hwnd, &mut top_left);
            windows_sys::Win32::Graphics::Gdi::ClientToScreen(hwnd, &mut bottom_right);
            let rect = RECT {
                left: top_left.x,
                top: top_left.y,
                right: bottom_right.x,
                bottom: bottom_right.y,
            };
            // Again each poll: the system lets go of the clip when another
            // window comes forward or the window moves.
            ClipCursor(&rect);
        }
        if !HELD.swap(true, Ordering::Relaxed) {
            // A first hide: the cursor changes at its next move.
            tracing::debug!("keyboard and mouse: the cursor is held");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The held stick: the knob follows the mouse and stays; full at `per`
    /// counts, within the unit circle; up is screen up unless inverted.
    #[test]
    fn the_held_stick_stays_where_it_is_pushed() {
        let k = move_knob((0.0, 0.0), -200.0, 0.0, 400.0, false);
        assert_eq!(k, (-0.5, 0.0));
        // No movement: it stays.
        assert_eq!(move_knob(k, 0.0, 0.0, 400.0, false), (-0.5, 0.0));
        // Past full: held at the rim.
        let k = move_knob(k, -1000.0, 0.0, 400.0, false);
        assert!((k.0 + 1.0).abs() < 1e-6 && k.1 == 0.0, "{k:?}");
        // Mouse up (counts negative) pushes the stick up.
        let k = move_knob((0.0, 0.0), 0.0, -100.0, 400.0, false);
        assert_eq!(k, (0.0, 0.25));
        assert_eq!(move_knob((0.0, 0.0), 0.0, -100.0, 400.0, true), (0.0, -0.25));
        // Alone not bound by default (a keymap can: `all <key> = StickHold`);
        // the keys that hold a wheel open hold it too.
        let map = Map::defaults();
        assert!(map.binds.iter().flatten().all(|(_, o)| o.as_slice() != [Out::StickHold]));
        assert!(map.outs(0, 0x09).contains(&Out::StickHold), "Tab");
        assert!(map.outs(1, u16::from(b'Q')).contains(&Out::StickHold), "Q in a car");
    }

    /// While a wheel's key is held (Tab, the weapon wheel) the mouse is the
    /// stick for the wheel; let go, the camera's again. A tap of LB by its
    /// own key (1, holster) and aiming from a car (the right button, LB)
    /// leave the mouse to the camera.
    #[test]
    fn the_weapon_wheel_takes_the_mouse() {
        let _one = test_globals();
        let mut k = Kbm::new(Map::defaults());
        let pad = k.step(&[0x09], Motion::default(), ms(0));
        assert_eq!(pad.buttons, LB);
        assert!(STICK_HOLD.load(Ordering::Relaxed));
        let pad = k.step(&[u16::from(b'1')], Motion::default(), ms(8));
        assert_eq!(pad.buttons, LB);
        assert!(!STICK_HOLD.load(Ordering::Relaxed));
        k.switch(CAR_MODE, ms(16));
        let pad = k.step(&[0x02], Motion::default(), ms(24));
        assert_eq!(pad.buttons, LB);
        assert!(!STICK_HOLD.load(Ordering::Relaxed));
        let pad = k.step(&[u16::from(b'Q')], Motion::default(), ms(32));
        assert_eq!(pad.buttons, LEFT);
        assert!(STICK_HOLD.load(Ordering::Relaxed), "the radio menu");
        k.step(&[], Motion::default(), ms(40));
        assert!(!STICK_HOLD.load(Ordering::Relaxed));
    }

    /// The title's actions (its pad, from TheGamer's GTA 6 controls guide)
    /// on GTA V's PC keys for the same actions.
    #[test]
    fn the_titles_actions_are_on_gta_v_keys() {
        let _one = test_globals();
        let mut k = Kbm::new(Map::defaults());
        let press = |k: &mut Kbm, keys: &[Input], t: u64| {
            let pad = k.step(keys, Motion::default(), ms(t));
            k.step(&[], Motion::default(), ms(t + 4));
            pad
        };
        // On foot: special ability → Focus (L3 + R3), character wheel → the
        // partner menu, map, holster.
        assert_eq!(press(&mut k, &[0x14], 0).buttons, LS | RS);
        assert_eq!(press(&mut k, &[0xA4], 10).buttons, RIGHT);
        assert_eq!(press(&mut k, &[u16::from(b'P')], 20).buttons, VIEW);
        assert_eq!(press(&mut k, &[0x1B], 30).buttons, MENU);
        assert_eq!(press(&mut k, &[u16::from(b'R')], 40).buttons, X, "melee and reload");
        // C3ATTACK: the left button fires (RT) with a gun or nothing read, and
        // attacks with B unarmed or with a melee weapon; H grabs (RT).
        set_hand(None);
        let pad = press(&mut k, &[0x01], 42);
        assert_eq!((pad.buttons, pad.right_trigger), (0, 1.0));
        set_hand(Some(super::super::weapon::Hand::Unarmed));
        let pad = press(&mut k, &[0x01], 44);
        assert_eq!((pad.buttons, pad.right_trigger), (X, 0.0));
        let pad = press(&mut k, &[u16::from(b'H')], 46);
        assert_eq!((pad.buttons, pad.right_trigger), (0, 1.0), "grab");
        // Chosen at the press: a weapon drawn while held changes nothing.
        k.step(&[0x01], Motion::default(), ms(60));
        set_hand(Some(super::super::weapon::Hand::Gun(1)));
        assert_eq!(k.step(&[0x01], Motion::default(), ms(64)).buttons, X, "a held heavy attack stays X");
        k.step(&[], Motion::default(), ms(68));
        assert_eq!(k.step(&[0x01], Motion::default(), ms(72)).right_trigger, 1.0);
        k.step(&[], Motion::default(), ms(76));
        set_hand(Some(super::super::weapon::Hand::Melee(2)));
        MELEE_BUTTON.store(B, Ordering::Relaxed);
        assert_eq!(press(&mut k, &[0x01], 80).buttons, B, "VICTORY_MELEE_BUTTON=B");
        MELEE_BUTTON.store(X, Ordering::Relaxed);
        set_hand(None);
        assert!(take_attack_counts().0 >= 2);
        // The keys page's old line for ATTACK (the old default) is read as
        // today's default.
        let (map, bad) = Map::parse("foot Mouse1 = RT
");
        assert!(bad.is_empty());
        assert_eq!(map.outs(FOOT_MODE, 0x01), &[Out::Attack]);
        assert_eq!(old_default_lines("# x
foot  mouse1 = rt # old
car Mouse1 = RB
"), vec!["foot  mouse1 = rt".to_owned()]);
        // The wheel swaps weapons only while aiming (Y alone gets in a car).
        assert_eq!(k.step(&[], Motion { wheel: 1, ..Default::default() }, ms(50)).buttons, 0);
        k.step(&[], Motion::default(), ms(400));
        let pad = k.step(&[0x02], Motion { wheel: -1, ..Default::default() }, ms(410));
        assert_eq!((pad.buttons, pad.left_trigger), (Y, 1.0));
        assert!(!k.driving(), "no get-in");
        k.step(&[], Motion::default(), ms(800));
        // In a car: lights and ducking B, the radio menu D-pad left,
        // drive-by aim LB and shoot RB, the door's attack X, signals.
        k.switch(CAR_MODE, ms(900));
        assert_eq!(press(&mut k, &[u16::from(b'H')], 910).buttons, B);
        assert_eq!(press(&mut k, &[u16::from(b'X')], 920).buttons, B);
        assert_eq!(press(&mut k, &[u16::from(b'Q')], 930).buttons, LEFT);
        let pad = press(&mut k, &[0x01, 0x02], 940);
        assert_eq!((pad.buttons, pad.right_trigger, pad.left_trigger), (LB | RB, 0.0, 0.0));
        assert_eq!(press(&mut k, &[u16::from(b'R')], 950).buttons, X);
        assert_eq!(press(&mut k, &[0x27], 960).buttons, RIGHT);
        // The key caps: one key a button, the described one.
        let map = Map::defaults();
        let cap = |mode, b| map.key_for(mode, Out::Button(b));
        assert_eq!((cap(0, RS), cap(0, LS), cap(0, VIEW)), (Some("C"), Some("SHIFT"), Some("P")));
        assert_eq!((cap(0, LB), cap(0, RIGHT)), (Some("TAB"), Some("E")));
        assert_eq!((cap(1, LB), cap(1, LEFT), cap(1, B), cap(1, RB)), (Some("TAB"), Some("Q"), Some("H"), Some("SPACE")));
    }

    /// The routing at the title's reads of the pad: a held wheel takes the
    /// mouse as a knob that stays where it is pushed (the camera gets none
    /// of it), and let go the knob is centred and the stick has the mouse
    /// again (no camera takes it here). At a camera's update the counts
    /// since its last are its, unless the knob has the mouse.
    #[test]
    fn the_mouse_goes_to_the_knob_the_camera_or_the_stick() {
        let _one = test_globals();
        *KNOB.lock().unwrap() = (0.0, 0.0);
        STICK_HOLD.store(false, Ordering::Relaxed);
        start_look(MouseSettings::default());
        capture(true);
        STICK_HOLD.store(true, Ordering::Relaxed);
        DX.store(-200, Ordering::Relaxed);
        let r = read_look(ms(1000)).unwrap();
        assert_eq!(r.stick, (-0.5, 0.0));
        // No movement: the knob stays; the camera gets nothing.
        assert_eq!(read_look(ms(1040)).unwrap().stick, (-0.5, 0.0));
        DX.store(30, Ordering::Relaxed);
        assert_eq!(camera_turn(), None);
        // Let go: centred, the stick has the movement.
        STICK_HOLD.store(false, Ordering::Relaxed);
        let r = read_look(ms(1080)).unwrap();
        assert!(r.stick.0 > 0.25, "{r:?}");
        assert_eq!(*KNOB.lock().unwrap(), (0.0, 0.0));
        // A camera's update: the counts since are its, radians.
        DX.store(40, Ordering::Relaxed);
        DY.store(-20, Ordering::Relaxed);
        let (right, up) = camera_turn().unwrap();
        let k = f64::from(0.025f32).to_radians();
        assert!((right - 40.0 * k).abs() < 1e-9 && (up - 20.0 * k).abs() < 1e-9, "{right} {up}");
        assert_eq!(camera_turn(), Some((0.0, 0.0)), "taken");
        // Aiming: `mouse aim` of it.
        let mut m = MouseSettings::default();
        m.aim = 0.5;
        start_look(m);
        AIMING.store(true, Ordering::Relaxed);
        DX.store(40, Ordering::Relaxed);
        let (right, _) = camera_turn().unwrap();
        assert!((right - 20.0 * k).abs() < 1e-9, "{right}");
        AIMING.store(false, Ordering::Relaxed);
        // Not captured: nothing for anyone.
        capture(false);
        DX.store(40, Ordering::Relaxed);
        assert_eq!(camera_turn(), None);
        CAMERA_AT.store(0, Ordering::Relaxed);
        *look_state() = None;
    }

    fn ms(n: u64) -> Duration {
        Duration::from_millis(n)
    }

    #[test]
    fn walking_and_driving_maps() {
        let _one = test_globals();
        let mut k = Kbm::new(Map::defaults());
        let pad = k.step(&[u16::from(b'W'), 0x20, 0x01], Motion::default(), ms(0));
        assert_eq!(pad.left, (0.0, 1.0));
        assert_eq!(pad.buttons, A, "Space jumps (A)");
        assert_eq!(pad.right_trigger, 1.0);
        // F with no reading of the title's player: Y and the vehicle map.
        let pad = k.step(&[u16::from(b'F')], Motion::default(), ms(8));
        assert_eq!(pad.buttons, Y);
        assert!(k.driving());
        let pad = k.step(&[u16::from(b'W'), 0x20], Motion::default(), ms(16));
        assert_eq!((pad.right_trigger, pad.left), (1.0, (0.0, 0.0)));
        assert_eq!(pad.buttons, RB);
        // Held F does not switch again; F gets out.
        k.step(&[u16::from(b'F')], Motion::default(), ms(24));
        k.step(&[u16::from(b'F')], Motion::default(), ms(32));
        assert!(!k.driving());
        // End: back into the car's map, then on through the vehicles.
        k.step(&[0x23], Motion::default(), ms(40));
        assert_eq!(MODES[k.mode()], "CAR");
        k.step(&[], Motion::default(), ms(48));
        for want in ["MOTORBIKE", "BOAT", "HELICOPTER", "PLANE", "CAR"] {
            k.step(&[0x23], Motion::default(), ms(50));
            k.step(&[], Motion::default(), ms(52));
            assert_eq!(MODES[k.mode()], want);
        }
        // F out and in again: the vehicle used last.
        for _ in 0..3 {
            k.step(&[0x23], Motion::default(), ms(60));
            k.step(&[], Motion::default(), ms(62));
        }
        assert_eq!(MODES[k.mode()], "HELICOPTER");
        k.step(&[u16::from(b'F')], Motion::default(), ms(70));
        k.step(&[], Motion::default(), ms(72));
        k.step(&[u16::from(b'F')], Motion::default(), ms(74));
        assert_eq!(MODES[k.mode()], "HELICOPTER");
        // In the air: W is the throttle, A yaws, the number pad pitches.
        let pad = k.step(&[u16::from(b'W'), u16::from(b'A'), 0x68], Motion::default(), ms(80));
        assert_eq!((pad.right_trigger, pad.buttons, pad.left), (1.0, LB, (0.0, 1.0)));
    }

    #[test]
    fn the_map_follows_the_titles_player() {
        let _one = test_globals();
        let mode = |name: &str| MODES.iter().position(|&m| m == name).unwrap();
        let mut k = Kbm::new(Map::defaults());
        // The save starts in a boat.
        k.detected(mode("BOAT"), ms(0));
        assert_eq!(MODES[k.mode()], "BOAT");
        // End picks another map; the same reading leaves it.
        k.step(&[0x23], Motion::default(), ms(10));
        k.step(&[], Motion::default(), ms(12));
        assert_eq!(MODES[k.mode()], "HELICOPTER");
        k.detected(mode("BOAT"), ms(20));
        k.detected(mode("BOAT"), ms(20_000));
        assert_eq!(MODES[k.mode()], "HELICOPTER");
        // Out of the boat: on foot as soon as the reading says so.
        k.detected(mode("ON FOOT"), ms(21_000));
        assert_eq!(MODES[k.mode()], "ON FOOT");
        // C3MAPFOLLOW: F into a car presses Y and leaves the map; the reading
        // names the vehicle when the title puts the player in it.
        let pad = k.step(&[u16::from(b'F')], Motion::default(), ms(22_000));
        assert_eq!(pad.buttons, Y);
        k.step(&[], Motion::default(), ms(22_010));
        assert_eq!(MODES[k.mode()], "ON FOOT");
        k.detected(mode("ON FOOT"), ms(23_000));
        assert_eq!(MODES[k.mode()], "ON FOOT");
        k.detected(mode("CAR"), ms(24_000));
        assert_eq!(MODES[k.mode()], "CAR");
        // F out: the car's map until the reading says on foot.
        k.step(&[u16::from(b'F')], Motion::default(), ms(30_000));
        k.step(&[], Motion::default(), ms(30_010));
        assert_eq!(MODES[k.mode()], "CAR");
        k.detected(mode("CAR"), ms(31_000));
        k.detected(mode("CAR"), ms(35_000));
        assert_eq!(MODES[k.mode()], "CAR");
        k.detected(mode("ON FOOT"), ms(36_000));
        assert_eq!(MODES[k.mode()], "ON FOOT");
        k.detected(mode("CAR"), ms(37_000));
        assert_eq!(MODES[k.mode()], "CAR");
        // Nothing out of range.
        k.detected(MODES.len(), ms(38_000));
        assert_eq!(MODES[k.mode()], "CAR");
    }

    /// C3MAPFOLLOW (the user, 2026-12-07: "in store exiting is sometimes ctrl and sometimes H"):
    /// F pressed on foot where there is no car to get in, the reading staying on foot, never
    /// shows the car's keys; F still presses Y each time.
    #[test]
    fn f_on_foot_with_the_reading_on_foot_never_shows_the_car_map() {
        let _one = test_globals();
        let mut k = Kbm::new(Map::defaults());
        k.detected(FOOT_MODE, ms(0));
        let mut t = 0;
        for _ in 0..4 {
            t += 100;
            let pad = k.step(&[u16::from(b'F')], Motion::default(), ms(t));
            assert_eq!(pad.buttons & Y, Y, "F presses Y");
            assert_eq!((k.mode(), k.mode_shown()), (FOOT_MODE, FOOT_MODE), "at {t} ms");
            for _ in 0..30 {
                t += 250;
                k.step(&[], Motion::default(), ms(t));
                k.detected(FOOT_MODE, ms(t));
                assert_eq!((k.mode(), k.mode_shown()), (FOOT_MODE, FOOT_MODE), "at {t} ms");
            }
        }
        // W still walks: the on-foot map's stick, not the car's throttle.
        let pad = k.step(&[u16::from(b'W')], Motion::default(), ms(t + 10));
        assert_eq!((pad.left, pad.right_trigger), ((0.0, 1.0), 0.0));
    }

    #[test]
    fn hints_name_the_keys_of_each_map() {
        let map = Map::defaults();
        let car = map.hints(1);
        assert!(car.iter().any(|l| l.starts_with("W") && l.ends_with("THROTTLE")), "{car:?}");
        assert!(car.iter().any(|l| l.starts_with("SPACE") && l.ends_with("HANDBRAKE")), "{car:?}");
        let foot = map.hints(0);
        assert!(foot.iter().any(|l| l.starts_with("LMB") && l.ends_with("ATTACK")), "{foot:?}");
        let plane = map.hints(5);
        assert!(plane.iter().any(|l| l.ends_with("LANDING GEAR")), "{plane:?}");
        // A key moved by a keymap is the one shown (the left button shoots
        // with RB too).
        let (moved, _) = Map::parse("car X = RB\ncar Space =\ncar Mouse1 =\n");
        assert!(moved.hints(1).iter().any(|l| l.starts_with("X ") && l.ends_with("HANDBRAKE")));
        // Every line fits the hint box.
        for mode in 0..MODES.len() {
            for line in map.hints(mode) {
                assert!(line.len() <= 34, "{line}");
            }
        }
    }

    #[test]
    fn diagonals_are_no_longer_than_one() {
        let _one = test_globals();
        let mut k = Kbm::new(Map::defaults());
        let pad = k.step(&[u16::from(b'W'), u16::from(b'D')], Motion::default(), ms(0));
        let len = (pad.left.0 * pad.left.0 + pad.left.1 * pad.left.1).sqrt();
        assert!((len - 1.0).abs() < 1e-5);
    }

    /// What the title makes of a stick (`0x1401fede0`, with the values the
    /// pad's constructor `0x145b15fe0` sets): a radial dead zone of 0.25, the
    /// rest scaled to 0..1.
    fn title_stick(s: (f32, f32)) -> (f32, f32) {
        let len = s.0.hypot(s.1);
        if len < 0.25 {
            return (0.0, 0.0);
        }
        let out = ((len - 0.25) / 0.75).min(1.0);
        (s.0 / len * out, s.1 / len * out)
    }

    /// The hand moving right at `speed(t)` counts a second, the mouse
    /// reporting every `every` (from `every / 2` on, whole counts), the
    /// title reading at `reads` and turning at its stick times `full` counts
    /// a second: each read's time since the one before, the title's stick
    /// and the counts it turned by; and all the counts moved.
    fn play(
        m: MouseSettings,
        every: Duration,
        speed: impl Fn(Duration) -> f64,
        reads: &[Duration],
    ) -> (Vec<(Duration, f32, f64)>, f64) {
        let mut look = Look::new(m);
        look.read(Duration::ZERO);
        let (mut t, mut pos, mut sent) = (every / 2, 0.0f64, 0i64);
        let mut out = Vec::new();
        for &read in reads {
            while t < read {
                pos += speed(t) * every.as_secs_f64();
                let now = pos.floor() as i64;
                look.moved((now - sent) as i32, 0);
                sent = now;
                t += every;
            }
            let r = look.read(read);
            let s = title_stick(r.stick);
            out.push((r.span, s.0, f64::from(s.0) * f64::from(m.full) * r.span.as_secs_f64()));
        }
        (out, sent as f64)
    }

    /// Reads 35 to 70 ms apart (whole milliseconds), as the title's frames.
    fn jittered(n: usize) -> Vec<Duration> {
        let mut seed = 12345u32;
        let mut t = 0;
        (0..n)
            .map(|_| {
                seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12345);
                t += 35 + u64::from(seed >> 16) % 36;
                ms(t)
            })
            .collect()
    }

    #[test]
    fn the_title_reads_our_stick_as_the_speed() {
        let m = MouseSettings::default();
        for speed in [0.01f32, 0.1, 0.4, 0.9] {
            // `speed` of full in 50 ms.
            let counts = speed * m.full * 0.05;
            let s = title_stick(look(counts, 0.0, ms(50), &m));
            assert!((s.0 - speed).abs() < 1e-4, "{speed}: {s:?}");
        }
        // Up on the desk is up; past full is full.
        let s = look(0.0, -1000.0, ms(50), &m);
        assert!(s.1 > 0.999 && s.0 == 0.0, "{s:?}");
    }

    #[test]
    fn a_steady_hand_is_a_steady_stick() {
        // 1000 counts a second (0.4 of full) from a 1000 Hz mouse, read at
        // uneven frames: every frame the same push.
        let reads = jittered(60);
        let (frames, _) = play(MouseSettings::default(), ms(1), |_| 1000.0, &reads);
        for &(dt, s, _) in &frames[1..] {
            assert!((s - 0.4).abs() < 1e-3, "{dt:?}: {s}");
        }
    }

    #[test]
    fn no_movement_is_lost() {
        // A hand speeding up and slowing down (up to 0.9 of full), a 125 Hz
        // mouse, uneven frames and long ones as in play (300 to 600 ms):
        // the title turns by every count, whatever the frames.
        let mut reads = jittered(40);
        let mut t = *reads.last().unwrap();
        for long in [300, 450, 600, 40, 55, 380] {
            t += ms(long);
            reads.push(t);
        }
        reads.extend(jittered(40).into_iter().map(|r| r + t));
        let speed = |t: Duration| 1125.0 * (1.0 - (t.as_secs_f64() * 3.0).cos());
        let (frames, moved) = play(MouseSettings::default(), ms(8), speed, &reads);
        let turned: f64 = frames.iter().map(|f| f.2).sum();
        assert!(moved > 5000.0);
        assert!((turned - moved).abs() < 1.0, "turned {turned} of {moved}");
    }

    #[test]
    fn a_long_frame_turns_its_whole_movement() {
        // The hand moves 250 ms of a 400 ms frame and stops: the frame turns
        // by all of it (the last 40 ms alone had nothing).
        let speed = |t: Duration| if (ms(50)..ms(300)).contains(&t) { 1000.0 } else { 0.0 };
        let (frames, _) = play(MouseSettings::default(), ms(1), speed, &[ms(0), ms(50), ms(450)]);
        assert!((frames[2].2 - 250.0).abs() < 0.5, "{frames:?}");
    }

    #[test]
    fn two_reads_in_one_frame_are_one() {
        let mut look = Look::new(MouseSettings::default());
        look.read(ms(0));
        look.moved(50, 0);
        let a = look.read(ms(50));
        look.moved(10, 0);
        let b = look.read(ms(52));
        assert!(b.same && b.stick == a.stick, "{a:?} {b:?}");
        // The 2 ms between went to the next frame, not lost.
        look.moved(40, 0);
        let c = look.read(ms(100));
        assert_eq!(c.counts.0, 50.0);
        assert_eq!(c.span, ms(50));
    }

    #[test]
    fn a_flick_past_full_turns_its_whole_way_a_little_later() {
        // 500 counts in 100 ms: twice what the stick turns. Each frame turns
        // full; the rest comes in the 100 ms after.
        let speed = |t: Duration| if t < ms(100) { 5000.0 } else { 0.0 };
        let reads: Vec<Duration> = (0..8).map(|i| ms(50 * i)).collect();
        let (frames, moved) = play(MouseSettings::default(), ms(1), speed, &reads);
        let full: Vec<f32> = frames[1..5].iter().map(|f| f.1).collect();
        assert!(full.iter().all(|&s| (s - 1.0).abs() < 1e-4), "{frames:?}");
        assert_eq!(frames[5].1, 0.0);
        let turned: f64 = frames.iter().map(|f| f.2).sum();
        assert!((turned - moved).abs() < 1.0, "turned {turned} of {moved}");
        // Far past full: at most `carry` (100 ms) of full turning after.
        let speed = |t: Duration| if t < ms(50) { 100_000.0 } else { 0.0 };
        let (frames, _) = play(MouseSettings::default(), ms(1), speed, &reads);
        let after: Vec<f32> = frames[2..].iter().map(|f| (f.1 * 1000.0).round() / 1000.0).collect();
        assert_eq!(after, [1.0, 1.0, 0.0, 0.0, 0.0, 0.0], "{frames:?}");
    }

    #[test]
    fn the_stick_has_the_mouse_when_no_camera_takes_it() {
        // As in the first direct-look run: reads 35 to 40 ms apart, direct
        // look wanted but no camera taking it. Every read turns the stick by
        // its movement; none is "the same frame".
        let mut look = Look::new(MouseSettings::default());
        let mut t = ms(1000);
        read_mode(&mut look, (0, 0), t, false);
        for i in 0..20u64 {
            t += ms(35 + i % 6);
            let (r, counts) = read_mode(&mut look, (40, 0), t, false);
            assert!(counts.is_none() && !r.same && !r.stale, "{r:?}");
            assert!(r.stick.0 > 0.25, "{r:?}");
        }
        // A camera takes it for a while, then no more: the stick goes on
        // from the last read.
        t += ms(38);
        let (_, counts) = read_mode(&mut look, (25, -5), t, true);
        assert_eq!(counts, Some((25.0, -5.0)));
        t += ms(38);
        let (r, _) = read_mode(&mut look, (40, 0), t, false);
        assert!(!r.same && r.span == ms(38) && r.stick.0 > 0.25, "{r:?}");
    }

    #[test]
    fn movement_in_a_pause_is_dropped() {
        let mut look = Look::new(MouseSettings::default());
        assert!(look.read(ms(0)).stale);
        look.moved(500, 0);
        let r = look.read(ms(2000));
        assert!(r.stale && r.stick == (0.0, 0.0), "{r:?}");
        look.moved(10, 0);
        assert!(look.read(ms(2050)).stick.0 > 0.25);
    }

    #[test]
    fn wheel_notches_are_presses_one_after_another() {
        let _one = test_globals();
        let mut map = Map::defaults();
        assert!(map.line("all WheelUp = DpadUp"));
        let mut k = Kbm::new(map);
        let up = |p: Pad| p.buttons & UP != 0;
        assert!(up(k.step(&[], Motion { wheel: 2, ..Default::default() }, ms(0))));
        assert!(up(k.step(&[], Motion::default(), ms(100))));
        assert!(!up(k.step(&[], Motion::default(), ms(130))));
        assert!(up(k.step(&[], Motion::default(), ms(190))));
        assert!(!up(k.step(&[], Motion::default(), ms(320))));
        assert!(!up(k.step(&[], Motion::default(), ms(500))));
    }

    #[test]
    fn a_keymap_changes_the_defaults() {
        let (map, bad) = Map::parse(
            "# comment\nfoot Space = A   # jump on A\ncar W =\nall F9 = Menu View\nmouse sensitivity = 2\nmouse invert = 1\nnonsense\nfoot Nokey = A\nfoot W = Nothing\n",
        );
        assert_eq!(bad, ["nonsense", "foot Nokey = A", "foot W = Nothing"]);
        assert_eq!(map.outs(0, 0x20), [Out::Button(A)]);
        assert!(map.outs(1, u16::from(b'W')).is_empty());
        assert_eq!(map.outs(1, 0x78), [Out::Button(MENU), Out::Button(VIEW)]);
        assert_eq!(map.mouse.sensitivity, 2.0);
        assert!(map.mouse.invert);
        // Shift is both shift keys (sprint: LS).
        assert_eq!(map.outs(0, 0xA0), [Out::Button(LS)]);
        assert_eq!(map.outs(0, 0xA1), [Out::Button(LS)]);
    }

    #[test]
    fn the_example_keymap_is_the_defaults() {
        let (map, bad) = Map::parse(include_str!("../../../../../keymap.example.txt"));
        assert!(bad.is_empty(), "{bad:?}");
        let defaults = Map::defaults();
        for mode in 0..MODES.len() {
            let mut a = map.binds[mode].clone();
            let mut b = defaults.binds[mode].clone();
            a.sort_by_key(|(i, _)| *i);
            b.sort_by_key(|(i, _)| *i);
            assert_eq!(a, b, "map {mode}");
        }
        assert_eq!(map.mouse, defaults.mouse);
    }

    #[test]
    fn every_default_is_a_known_name() {
        for table in [EVERY, FOOT, CAR, BIKE, BOAT, AIR, PLANE] {
            for (key, outs, _) in table {
                assert!(key_codes(key).is_some(), "{key}");
                for o in *outs {
                    assert!(out_named(o).is_some(), "{o}");
                }
            }
        }
        assert_eq!(key_codes("F12"), Some(vec![0x7B]));
        assert_eq!(key_codes("numpad3"), Some(vec![0x63]));
        assert_eq!(key_codes("q"), Some(vec![u16::from(b'Q')]));
    }

    /// The title pauses with its game clock standing still: one value over
    /// two frames or more is a pause; a frame of play steps it, and reads
    /// within one frame (the pad's, the camera's) see one value.
    #[test]
    fn a_clock_standing_still_over_two_frames_is_a_pause() {
        let mut s = Stillness::default();
        assert!(!s.observe(1000, 10), "first look");
        assert!(!s.observe(1000, 10), "the same frame");
        assert!(!s.observe(1000, 11), "the next frame: a frame of play might not have stepped yet");
        assert!(s.observe(1000, 12), "two frames: paused");
        assert!(s.observe(1000, 40));
        assert!(!s.observe(1007, 41), "running again");
        // Play at 3 frames a second: every frame steps it.
        for f in 0..10u64 {
            assert!(!s.observe(2000 + 333 * f as u32, 50 + f));
        }
        // A counter that went back (another run's): starts again.
        assert!(!s.observe(5000, 3));
    }

    /// The user's report of 2026-12-01: in the title's map the mouse did not
    /// move the cursor (the mouse was the right stick, or the camera's while
    /// a camera updated; the map's cursor follows the left stick). Now a View
    /// key (P) opening the map, with the title paused, gives the mouse to the
    /// left stick as a speed; Esc backs out (the right stick again), P toggles,
    /// and while paused no camera takes the mouse.
    #[test]
    fn the_map_takes_the_mouse_as_the_left_stick() {
        let _one = test_globals();
        let paused = |p: bool| *TEST_PAUSED.lock().unwrap() = Some(p);
        *KNOB.lock().unwrap() = (0.0, 0.0);
        STICK_HOLD.store(false, Ordering::Relaxed);
        map_closed();
        start_look(MouseSettings::default());
        capture(true);
        let mut k = Kbm::new(Map::defaults());
        let press = |k: &mut Kbm, key: u8, t: u64| {
            k.step(&[Input::from(key)], Motion::default(), ms(t));
            k.step(&[], Motion::default(), ms(t + 4));
        };
        let mut t = 1000;
        let mut read = |dx: i32| {
            DX.store(dx, Ordering::Relaxed);
            t += 40;
            read_look(ms(t)).unwrap()
        };
        read(0);

        // Paused without the map (the pause menu): the right stick.
        paused(true);
        let r = read(100);
        assert!(!r.left && r.stick.0 > 0.25, "{r:?}");
        // While paused no camera takes the mouse, whatever updates.
        DX.store(30, Ordering::Relaxed);
        assert_eq!(camera_turn(), None);
        DX.store(0, Ordering::Relaxed);

        // P opens the map: the left stick has the mouse, up is up.
        paused(false);
        press(&mut k, b'P', 0);
        let r = read(100);
        assert!(!r.left, "not paused yet: the map is not up");
        paused(true);
        DY.store(-60, Ordering::Relaxed);
        let r = read(100);
        assert!(r.left && r.stick.0 > 0.25 && r.stick.1 > 0.0, "{r:?}");
        // Enter (A: a waypoint) leaves it up.
        press(&mut k, 0x0D, 10);
        assert!(read(100).left);
        // Esc backs out: the right stick again (the pause menu).
        press(&mut k, 0x1B, 20);
        let r = read(100);
        assert!(!r.left && r.stick.0 > 0.25, "{r:?}");
        // P again opens it, P once more closes it.
        press(&mut k, b'P', 30);
        assert!(read(100).left);
        press(&mut k, b'P', 40);
        assert!(!read(100).left);
        // Backspace (B) backs out too.
        press(&mut k, b'P', 50);
        assert!(read(100).left);
        press(&mut k, 0x08, 60);
        assert!(!read(100).left);

        // `mouse map = 0`: the right stick there too.
        let (map, bad) = Map::parse("mouse map = 0\n");
        assert!(bad.is_empty() && !map.mouse.map);
        start_look(map.mouse);
        read(0);
        press(&mut k, b'P', 70);
        assert!(!read(100).left);
        map_closed();

        // Play again: the camera has the mouse.
        paused(false);
        DX.store(30, Ordering::Relaxed);
        assert!(camera_turn().is_some());
        *TEST_PAUSED.lock().unwrap() = None;
        CAMERA_AT.store(0, Ordering::Relaxed);
        capture(false);
        *look_state() = None;
    }

    /// Map mode ends by itself: a View press that never paused the title
    /// (no map opened), and a map that closed some other way (the title
    /// running on).
    #[test]
    fn map_mode_ends_when_the_title_runs_on() {
        let _one = test_globals();
        map_closed();
        map_view_pressed(10_000);
        assert!(!map_mode(10_200, false), "opening");
        assert!(map_mode(10_400, true), "up");
        assert!(map_mode(60_000, true), "still up a minute later");
        assert!(!map_mode(60_100, false), "the title runs on");
        assert_eq!(MAP_ARMED_AT.load(Ordering::Relaxed), 0);
        assert!(!map_mode(60_200, true), "a pause later is not the map");
        map_view_pressed(70_000);
        assert!(!map_mode(71_000, false));
        assert!(!map_mode(71_600, false), "never paused: no map");
        assert_eq!(MAP_ARMED_AT.load(Ordering::Relaxed), 0);
    }

    /// Enter confirms as the pad's A everywhere: at the start prompts (the
    /// account picker after sign-in, "PLAYER"), in menus and in every map,
    /// before and after a map switch, and a keymap that moves Space or A
    /// leaves it.
    #[test]
    fn enter_is_a_in_every_map() {
        let _one = test_globals();
        assert_eq!(key_codes("Enter"), Some(vec![0x0D]));
        let mut k = Kbm::new(Map::defaults());
        for mode in 0..MODES.len() {
            assert_eq!(k.map.outs(mode, 0x0D), [Out::Button(A)], "map {}", MODES[mode]);
            k.switch(mode, ms(100 * mode as u64));
            let pad = k.step(&[0x0D], Motion::default(), ms(100 * mode as u64 + 10));
            assert_eq!(pad.buttons, A, "map {}", MODES[mode]);
            k.step(&[], Motion::default(), ms(100 * mode as u64 + 20));
        }
        let (map, bad) = Map::parse("foot Space = X\nall X = A\n");
        assert!(bad.is_empty());
        assert_eq!(map.outs(0, 0x0D), [Out::Button(A)]);
        map_closed();
    }

    /// The user's report of 2026-12-04: on the title's map the mouse must
    /// move the white cursor and WASD the map under it. With the map's
    /// cursor hooked ([`super::super::mapcursor`]) the mouse moves the
    /// cursor (no stick), the keys stay the left stick, the left button
    /// picks (A) and the wheel is the triggers.
    #[test]
    fn on_the_map_the_mouse_moves_its_cursor_and_the_keys_the_map() {
        let _one = test_globals();
        *TEST_MAP_LIVE.lock().unwrap() = Some(true);
        *TEST_PAUSED.lock().unwrap() = Some(true);
        *KNOB.lock().unwrap() = (0.0, 0.0);
        STICK_HOLD.store(false, Ordering::Relaxed);
        start_look(MouseSettings::default());
        capture(true);
        let before = super::super::mapcursor::cursor();
        DX.store(192, Ordering::Relaxed);
        DY.store(-108, Ordering::Relaxed);
        let r = read_look(ms(5000)).unwrap();
        assert_eq!((r.left, r.stick), (false, (0.0, 0.0)), "no stick from the mouse");
        let after = super::super::mapcursor::cursor();
        assert!((after.0 - (before.0 + 0.1).min(1.0)).abs() < 1e-4, "{before:?} {after:?}");
        assert!((after.1 - (before.1 - 0.1).max(0.0)).abs() < 1e-4, "{before:?} {after:?}");
        let mut k = Kbm::new(Map::defaults());
        let pad = k.step(&[u16::from(b'W'), 0x01], Motion::default(), ms(5010));
        assert_eq!((pad.left, pad.buttons), ((0.0, 1.0), A), "W pans, the left button picks");
        k.step(&[], Motion::default(), ms(5020));
        let pad = k.step(&[], Motion { wheel: 1, ..Default::default() }, ms(5030));
        assert_eq!(pad.right_trigger, 1.0, "the wheel zooms");
        // C3MAPKEYS: in a car W and S are the triggers (they zoomed the map); on the map they pan.
        let car = MODES.iter().position(|&m| m == "CAR").unwrap();
        k.detected(car, ms(5040));
        assert_eq!(k.mode(), car);
        assert_eq!(k.mode_shown(), FOOT_MODE, "the map's keys and glyphs are the on-foot ones");
        k.step(&[], Motion::default(), ms(5200));
        let pad = k.step(&[u16::from(b'S')], Motion::default(), ms(5210));
        assert_eq!((pad.left, pad.left_trigger, pad.right_trigger), ((0.0, -1.0), 0.0, 0.0), "S pans in a car too");
        *TEST_MAP_LIVE.lock().unwrap() = Some(false);
        assert_eq!(k.mode_shown(), car, "off the map, the car's");
        *TEST_MAP_LIVE.lock().unwrap() = None;
        *TEST_PAUSED.lock().unwrap() = None;
        capture(false);
        *look_state() = None;
    }

    /// The keys page writes lines the keymap reads back: the old keys off,
    /// the new on, in every map the default's table is in.
    #[test]
    fn the_keys_page_writes_lines_the_keymap_reads() {
        // Handbrake (car: Space = RB) onto K: car, bike and boat.
        let actions = page_actions(CAR_MODE);
        let (table, outs, _) = actions.iter().copied().find(|(_, _, l)| *l == "HANDBRAKE").expect("described");
        // Space only: the left button shoots with RB too, and keeps it.
        let old = action_keys(&Map::defaults(), CAR_MODE, outs, "HANDBRAKE");
        assert_eq!(old, [0x20]);
        let lines = rebind_lines(table, outs, &old, u16::from(b'K')).unwrap();
        assert!(!lines.iter().any(|l| l.contains("Mouse1")), "{lines:?}");
        assert!(lines.contains(&"car Space =".to_owned()), "{lines:?}");
        assert!(lines.contains(&"car K = RB".to_owned()), "{lines:?}");
        assert!(lines.contains(&"boat K = RB".to_owned()), "{lines:?}");
        let (map, bad) = Map::parse(&lines.join("\n"));
        assert!(bad.is_empty(), "{bad:?}");
        assert_eq!(map.outs(CAR_MODE, u16::from(b'K')), [Out::Button(RB)]);
        assert!(map.outs(CAR_MODE, 0x20).is_empty());
        // Names as the file writes them; a pair's key is the pair.
        assert_eq!(file_name(0xA0).as_deref(), Some("Shift"));
        assert_eq!(file_name(0x01).as_deref(), Some("Mouse1"));
        assert_eq!(file_name(0x63).as_deref(), Some("Numpad3"));
        assert_eq!(file_name(0x7B).as_deref(), Some("F12"));
        assert_eq!(file_name(0xFF), None);
        // Every map lists its own actions first, then those of every map.
        for mode in 0..MODES.len() {
            let a = page_actions(mode);
            assert!(!a.is_empty(), "{}", MODES[mode]);
            assert!(a.iter().any(|(t, _, _)| *t == EVERY));
        }
    }

    /// What the camera's auto-centre asks: in a vehicle, and which input.
    #[test]
    fn the_players_vehicle_and_input_are_shared() {
        let _one = test_globals();
        set_player_in(FOOT_MODE);
        assert!(!player_in_vehicle());
        set_player_in(CAR_MODE);
        assert!(player_in_vehicle());
        set_keyboard_in_use(false);
        assert!(!keyboard_in_use());
        set_keyboard_in_use(true);
        assert!(keyboard_in_use());
        PLAYER_IN.store(255, Ordering::Relaxed);
        assert!(!player_in_vehicle(), "not read yet");
    }
}
