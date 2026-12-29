//! The bindings' format (`bindings/default.txt` describes it at its top) and what a key does.
//!
//! [`Config::layered`] reads the defaults and the player's file over them. A key's lookup: the [aim]
//! section first while the aim key is held on foot, then the state's section and its parents; the
//! first section that names the key decides. A state without a section of its own uses `vehicle` (any
//! vehicle state) or `common`.
//!
//! The sections belong to [`GROUPS`]. A function is what the defaults have on one key in one group; a
//! `[keys]` line of the player's file moves all of it to another key ([`Config::moved`]).

/// Mouse wheel notches, after the virtual keys.
pub const WHEEL_UP: u16 = 0x100;
pub const WHEEL_DOWN: u16 = 0x101;

/// Pad inputs for `pad:` targets.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Pad {
    /// The game's pad-writer button index (2..=15).
    Button(u32),
    LeftTrigger,
    RightTrigger,
    /// Left stick direction, game axes (up = y -1).
    LeftStick(f32, f32),
    /// Right stick direction (up = y -1, as the weapon wheel's pointer).
    RightStick(f32, f32),
}

#[derive(Clone, Debug, PartialEq)]
pub enum What {
    /// Action name (no `INPUT_`), its index in the game's table once resolved, value.
    Action(String, Option<usize>, f32),
    Pad(Pad),
    /// A key pressed in the game's own input queue (an alias for a [native] key).
    Key(u16),
    /// `layer:name`: while on, the section `[name]` is looked at first.
    Layer(String),
    /// C3NIGHT: `close`: turns off what a `toggle:` turned on.
    Close,
    /// `level:+0.05` / `level:-0.05`: changes the throttle level by that much on each press (see
    /// [`LEVEL`]).
    Level(f32),
    /// `weapon:1`..`weapon:9` (a weapon slot: equips that slot's next item), `weapon:next` /
    /// `weapon:prev` (the next / previous weapon), on each press (weapons.rs).
    Weapon(WeaponOp),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WeaponOp {
    Slot(u8),
    Next,
    Prev,
}

/// An action value of `*level` (e.g. `VEH_ACCELERATE*level`): the action gets the trigger pressure
/// meter's level (0 to 1, 1 to begin with) instead of a fixed value. The pressure key + the mouse
/// set it, `level:` targets step it; it stays where it is set.
pub const LEVEL: f32 = f32::INFINITY;

#[derive(Clone, Debug, PartialEq)]
pub struct Target {
    pub what: What,
    pub tap: bool,
    /// `tap(from-to):` ms after the press; (0, 0) = `tap:` (from the press for tap_ms).
    pub window: (u32, u32),
    /// `toggle:`: one press turns it on, the next off (off too when the player's state changes).
    pub toggle: bool,
}

#[derive(Clone, Debug, Default)]
pub struct Section {
    pub name: String,
    pub parent: Option<String>,
    pub binds: Vec<(u16, Vec<Target>)>,
}

/// How the mouse turns the camera (`[mouse]`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CameraMode {
    /// The mouse added into the cameras' own look input, inside their update (camera.rs).
    Native,
    /// The game's own camera heading / pitch requests (camera.rs).
    Direct,
    /// The look actions (`LOOK_LR` / `LOOK_UD`), as a stick would set them.
    Look,
    /// The mouse doesn't turn the camera.
    Off,
}

impl CameraMode {
    pub fn name(self) -> &'static str {
        match self {
            CameraMode::Native => "native",
            CameraMode::Direct => "direct",
            CameraMode::Look => "look",
            CameraMode::Off => "off",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mouse {
    pub camera: CameraMode,
    pub sensitivity: f32,
    pub aim_sensitivity: f32,
    pub vehicle_sensitivity: f32,
    pub invert_y: bool,
    /// Zoomed aim (scopes) turns slower, by the field of view.
    pub zoom_scale: bool,
    /// How far the mouse moves the weapon-wheel pointer.
    pub wheel_sensitivity: f32,
    /// Vertical turning relative to horizontal (1 = the same).
    pub vertical_sensitivity: f32,
    /// Zero the look's stick ramp after each look update (camera.rs NO_COAST).
    pub no_coast: bool,
    /// Menus: the item under the pointer gets the focus (menu.rs).
    pub menu_hover: bool,
    /// Menus: a left click only goes through over an item the pointer can focus.
    pub menu_click_on_item: bool,
    /// Menus: the Windows cursor shown and let move (hosts hide it and pin it for the mouse look).
    pub menu_cursor: bool,
    /// Our own menu pointer (while the cursor is hidden): share of the window per
    /// mouse count, x 1920.
    pub menu_pointer_speed: f32,
    /// Relative phone navigation. 0 leaves the phone's input alone.
    pub phone_navigation_sensitivity: f32,
    /// Vehicles: the follow camera's auto-center (camera.rs): 0 on (the game's), 1 off, 2 auto
    /// (held for a moment after the mouse moves).
    pub vehicle_auto_center: u8,
}

impl Default for Mouse {
    fn default() -> Self {
        Mouse {
            camera: CameraMode::Native,
            sensitivity: 1.0,
            aim_sensitivity: 0.7,
            vehicle_sensitivity: 1.0,
            invert_y: false,
            zoom_scale: true,
            wheel_sensitivity: 1.0,
            vertical_sensitivity: 1.0,
            no_coast: false,
            menu_hover: true,
            menu_click_on_item: true,
            menu_cursor: true,
            menu_pointer_speed: 1.0,
            phone_navigation_sensitivity: 0.0,
            vehicle_auto_center: 1,
        }
    }
}

#[derive(Clone, Debug)]
pub struct Config {
    pub sections: Vec<Section>,
    pub aim_key: Option<u16>,
    pub tap_ms: u64,
    pub wheel_ms: u64,
    pub wheel_gap_ms: u64,
    /// The trigger pressure meter's key: while held, the mouse's up / down sets the meter (and
    /// doesn't turn the camera). None: no meter (`*level` stays at full).
    pub pressure_key: Option<u16>,
    /// Mouse counts for the meter to go from empty to full.
    pub pressure_counts: f32,
    /// Show the game's toast about the pressure key on each load into the world (toast.rs).
    pub pressure_note: bool,
    /// Actions whose analog value the meter scales whatever presses them (native keys too).
    /// `*level` targets use the meter as their value already.
    pub pressure_actions: Vec<String>,
    /// The world map: W A S D pan speed (screen pixels per second).
    pub map_pan_speed: f32,
    /// The world map's cursor: screen pixels per mouse count (at 1920 x 1080).
    pub map_cursor_speed: f32,
    /// The world map: mouse counts the left button may move and still be a click (a waypoint), not a drag.
    pub map_click_slop: i32,
    /// The world map: a drag moves the map the other way / the wheel zooms the other way.
    pub map_drag_invert: bool,
    pub map_wheel_invert: bool,
    /// Native keyboard bindings: (action, key code). The game's own keyboard device is attached
    /// to the player's controls and the key is put into the action's live source list.
    pub keybind: Vec<(String, u16)>,
    /// Vehicle kind byte -> section name.
    pub kinds: Vec<(u8, String)>,
    pub mouse: Mouse,
    /// The player's moves: what the defaults have on a key of a group is on another one:
    /// (group, the defaults' key, the key now).
    pub moves: Vec<(usize, u16, u16)>,
    /// What each function is called: (group, the defaults' key, name).
    pub labels: Vec<(usize, u16, String)>,
}

/// The groups of sections a key's function belongs to: (name, sections).
pub const GROUPS: [(&str, &[&str]); 5] = [
    ("every", &["common"]),
    ("foot", &["foot", "aim", "minigame"]),
    ("vehicle", &["vehicle", "radio", "talk", "radio_tabs", "car", "motorbike", "bicycle", "boat", "heli", "plane", "passenger"]),
    ("wheel", &["wheel"]),
    ("menu", &["menu", "map"]),
];

/// The group named `name`.
pub fn group(name: &str) -> Option<usize> {
    GROUPS.iter().position(|(n, _)| *n == name)
}

impl Default for Config {
    fn default() -> Self {
        Config {
            sections: Vec::new(),
            aim_key: None,
            tap_ms: 120,
            wheel_ms: 120,
            wheel_gap_ms: 130,
            pressure_key: Some(0xA4),
            pressure_counts: 500.0,
            pressure_note: true,
            pressure_actions: Vec::new(),
            map_pan_speed: 600.0,
            map_cursor_speed: 1.0,
            map_click_slop: 30,
            map_drag_invert: false,
            map_wheel_invert: false,
            keybind: Vec::new(),
            kinds: Vec::new(),
            mouse: Mouse::default(),
            moves: Vec::new(),
            labels: Vec::new(),
        }
    }
}

const PAD: &[(&str, Pad)] = &[
    ("LB", Pad::Button(0x2)),
    ("RB", Pad::Button(0x3)),
    ("Y", Pad::Button(0x4)),
    ("B", Pad::Button(0x5)),
    ("A", Pad::Button(0x6)),
    ("X", Pad::Button(0x7)),
    ("VIEW", Pad::Button(0x8)),
    ("LS", Pad::Button(0x9)),
    ("RS", Pad::Button(0xA)),
    ("MENU", Pad::Button(0xB)),
    ("UP", Pad::Button(0xC)),
    ("RIGHT", Pad::Button(0xD)),
    ("DOWN", Pad::Button(0xE)),
    ("LEFT", Pad::Button(0xF)),
    ("LT", Pad::LeftTrigger),
    ("RT", Pad::RightTrigger),
    ("LS_UP", Pad::LeftStick(0.0, -1.0)),
    ("LS_DOWN", Pad::LeftStick(0.0, 1.0)),
    ("LS_LEFT", Pad::LeftStick(-1.0, 0.0)),
    ("LS_RIGHT", Pad::LeftStick(1.0, 0.0)),
    ("RS_UP", Pad::RightStick(0.0, -1.0)),
    ("RS_DOWN", Pad::RightStick(0.0, 1.0)),
    ("RS_LEFT", Pad::RightStick(-1.0, 0.0)),
    ("RS_RIGHT", Pad::RightStick(1.0, 0.0)),
];

/// Key names (case does not matter) besides single letters/digits and F1-F24.
const KEYS: &[(&str, u16)] = &[
    ("Mouse1", 0x01),
    ("Mouse2", 0x02),
    ("Mouse3", 0x04),
    ("Mouse4", 0x05),
    ("Mouse5", 0x06),
    ("WheelUp", WHEEL_UP),
    ("WheelDown", WHEEL_DOWN),
    ("Backspace", 0x08),
    ("Tab", 0x09),
    ("Enter", 0x0D),
    ("Pause", 0x13),
    ("CapsLock", 0x14),
    ("Esc", 0x1B),
    ("Escape", 0x1B),
    ("Space", 0x20),
    ("PageUp", 0x21),
    ("PageDown", 0x22),
    ("End", 0x23),
    ("Home", 0x24),
    ("Left", 0x25),
    ("Up", 0x26),
    ("Right", 0x27),
    ("Down", 0x28),
    ("Insert", 0x2D),
    ("Delete", 0x2E),
    ("Num0", 0x60),
    ("Num1", 0x61),
    ("Num2", 0x62),
    ("Num3", 0x63),
    ("Num4", 0x64),
    ("Num5", 0x65),
    ("Num6", 0x66),
    ("Num7", 0x67),
    ("Num8", 0x68),
    ("Num9", 0x69),
    ("NumMul", 0x6A),
    ("NumAdd", 0x6B),
    ("NumSub", 0x6D),
    ("NumDecimal", 0x6E),
    ("NumDiv", 0x6F),
    ("LShift", 0xA0),
    ("RShift", 0xA1),
    ("LCtrl", 0xA2),
    ("RCtrl", 0xA3),
    ("LAlt", 0xA4),
    ("RAlt", 0xA5),
    ("Semicolon", 0xBA),
    ("Equals", 0xBB),
    ("Comma", 0xBC),
    ("Minus", 0xBD),
    ("Period", 0xBE),
    ("Slash", 0xBF),
    ("Grave", 0xC0),
    ("LBracket", 0xDB),
    ("Backslash", 0xDC),
    ("RBracket", 0xDD),
    ("Quote", 0xDE),
];

pub fn key_code(name: &str) -> Option<u16> {
    let name = name.trim();
    let b = name.as_bytes();
    if b.len() == 1 && b[0].is_ascii_alphanumeric() {
        return Some(u16::from(b[0].to_ascii_uppercase()));
    }
    if let Some(n) = name.strip_prefix(['F', 'f']).and_then(|n| n.parse::<u16>().ok()) {
        if (1..=24).contains(&n) {
            return Some(0x6F + n);
        }
    }
    KEYS.iter().find(|(k, _)| k.eq_ignore_ascii_case(name)).map(|&(_, c)| c)
}

pub fn key_name(code: u16) -> String {
    match code {
        0x30..=0x39 | 0x41..=0x5A => String::from(char::from(code as u8)),
        0x70..=0x87 => format!("F{}", code - 0x6F),
        _ => KEYS.iter().find(|&&(_, c)| c == code).map_or_else(|| format!("vk{code:#x}"), |&(n, _)| String::from(n)),
    }
}

/// Mouse buttons (read from the OS, not the game's keyboard table).
pub fn is_mouse_button(code: u16) -> bool {
    matches!(code, 0x01 | 0x02 | 0x04 | 0x05 | 0x06)
}

/// A group's name and its targets.
type Lists = Vec<(String, Vec<Target>)>;
/// (action, key) of the [native] sections.
type Natives = Vec<(String, u16)>;

fn parse_target(word: &str, groups: &Lists, natives: &Natives, out: &mut Vec<Target>) -> Result<(), String> {
    if let Some(w) = word.strip_prefix("toggle:") {
        if w.starts_with("tap") || w.starts_with("toggle:") {
            return Err(format!("toggle: and tap: don't combine ({word})"));
        }
        let start = out.len();
        parse_target(w, groups, natives, out)?;
        for t in &mut out[start..] {
            t.toggle = true;
        }
        return Ok(());
    }
    if let Some(step) = word.strip_prefix("level:") {
        let d = step.trim_start_matches('+').parse::<f32>().ok().filter(|d| d.is_finite() && *d != 0.0 && d.abs() <= 1.0);
        let d = d.ok_or_else(|| format!("bad level step in {word} (level:+0.05 or level:-0.05)"))?;
        out.push(Target { what: What::Level(d), tap: false, window: (0, 0), toggle: false });
        return Ok(());
    }
    if let Some(w) = word.strip_prefix("weapon:") {
        let op = match w.to_ascii_lowercase().as_str() {
            "next" => WeaponOp::Next,
            "prev" => WeaponOp::Prev,
            n => match n.parse::<u8>() {
                Ok(k @ 1..=9) => WeaponOp::Slot(k),
                _ => return Err(format!("bad weapon target {word} (weapon:1 to weapon:9, weapon:next, weapon:prev)")),
            },
        };
        out.push(Target { what: What::Weapon(op), tap: false, window: (0, 0), toggle: false });
        return Ok(());
    }
    if word == "close" {
        out.push(Target { what: What::Close, tap: false, window: (0, 0), toggle: false });
        return Ok(());
    }
    if let Some(name) = word.strip_prefix("layer:") {
        if name.is_empty() || !name.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_' || c == b'-') {
            return Err(format!("bad layer name in {word}"));
        }
        out.push(Target { what: What::Layer(name.to_ascii_lowercase()), tap: false, window: (0, 0), toggle: false });
        return Ok(());
    }
    let (tap, window, word) = if let Some(w) = word.strip_prefix("tap:") {
        (true, (0, 0), w)
    } else if let Some((times, w)) = word.strip_prefix("tap(").and_then(|r| r.split_once("):")) {
        let bad = || format!("bad tap times in {word} (tap(from-to): in ms, from < to)");
        let (from, to) = times.split_once('-').ok_or_else(bad)?;
        let (from, to) = (from.trim().parse::<u32>().map_err(|_| bad())?, to.trim().parse::<u32>().map_err(|_| bad())?);
        if from >= to {
            return Err(bad());
        }
        (true, (from, to), w)
    } else {
        (false, (0, 0), word)
    };
    if let Some(g) = word.strip_prefix('@') {
        let list = groups
            .iter()
            .find(|(n, _)| n.eq_ignore_ascii_case(g))
            .ok_or_else(|| format!("unknown group @{g}"))?;
        for t in &list.1 {
            out.push(Target { what: t.what.clone(), tap: tap || t.tap, window: if tap { window } else { t.window }, toggle: t.toggle });
        }
        return Ok(());
    }
    if let Some(action) = word.strip_prefix("as:") {
        let code = natives.iter().find(|(n, _)| n.eq_ignore_ascii_case(action)).map(|&(_, c)| c);
        let code = code.ok_or_else(|| format!("{action} has no key in [native]"))?;
        out.push(Target { what: What::Key(code), tap, window, toggle: false });
        return Ok(());
    }
    if let Some(kname) = word.strip_prefix("key:") {
        let code = key_code(kname).ok_or_else(|| format!("unknown key {kname}"))?;
        out.push(Target { what: What::Key(code), tap, window, toggle: false });
        return Ok(());
    }
    if let Some(p) = word.strip_prefix("pad:") {
        let pad = PAD
            .iter()
            .find(|(n, _)| n.eq_ignore_ascii_case(p))
            .ok_or_else(|| format!("unknown pad input {p}"))?;
        out.push(Target { what: What::Pad(pad.1), tap, window, toggle: false });
        return Ok(());
    }
    let (name, value) = match word.split_once('*') {
        Some((n, "level")) => (n, LEVEL),
        Some((n, v)) => (n, v.parse::<f32>().map_err(|_| format!("bad value in {word}"))?),
        None => (word, 1.0),
    };
    let name = name.strip_prefix("INPUT_").unwrap_or(name);
    if name.is_empty() || !name.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_') {
        return Err(format!("bad action name {word}"));
    }
    out.push(Target { what: What::Action(name.to_ascii_uppercase(), None, value), tap, window, toggle: false });
    Ok(())
}

fn words(s: &str) -> impl Iterator<Item = &str> {
    s.split(|c: char| c.is_whitespace() || c == ',').filter(|w| !w.is_empty())
}

/// The lines of `text` that say something: (line number, section header or (section, line)).
fn lines(text: &str) -> impl Iterator<Item = (usize, &str)> {
    text.lines().enumerate().map(|(n, raw)| (n + 1, raw.split('#').next().unwrap_or("").trim())).filter(|(_, l)| !l.is_empty())
}

/// A `[name : parent]` header's two parts.
fn header(line: &str) -> Option<(&str, Option<&str>)> {
    let h = line.strip_prefix('[')?.strip_suffix(']')?;
    Some(match h.split_once(':') {
        Some((a, b)) => (a.trim(), Some(b.trim())),
        None => (h.trim(), None),
    })
}

/// `[native GROUP]` (`[native]`: every): its group, or None for a group there isn't; None for
/// another section.
fn native_group(section: &str) -> Option<Option<usize>> {
    let g = section.strip_prefix("native")?.trim();
    Some(if g.is_empty() { Some(0) } else { group(g) })
}

/// A `[keys]` line, `GROUP Key = Key`: (group, the defaults' key, the key now).
fn parse_move(line: &str) -> Result<(usize, u16, u16), String> {
    let (what, to) = line.split_once('=').ok_or("expected GROUP Key = Key")?;
    let (g, from) = what.trim().split_once(char::is_whitespace).ok_or("expected GROUP Key = Key")?;
    let key = |k: &str| key_code(k).ok_or_else(|| format!("unknown key {}", k.trim()));
    Ok((group(g).ok_or_else(|| format!("no such group {g}"))?, key(from)?, key(to)?))
}

impl Config {
    /// The configuration in `text` alone.
    pub fn parse(text: &str) -> (Config, Vec<String>) {
        Self::layered(&[text])
    }

    /// The configuration in `texts`, each over the ones before (the defaults, then the player's
    /// file), and one note per line not understood ("line N: why"). Such a line is left out;
    /// everything else still applies.
    pub fn layered(texts: &[&str]) -> (Config, Vec<String>) {
        let mut cfg = Config::default();
        let mut notes = Vec::new();
        let mut note = |layer: usize, n: usize, e: String| {
            notes.push(format!("{}line {n}: {e}", if layer == 0 { "" } else { "controls.txt " }));
        };
        // The moves first: they say which keys the defaults' lines are on.
        for (layer, text) in texts.iter().enumerate().skip(1) {
            let mut section = "";
            for (n, line) in lines(text) {
                if let Some((name, _)) = header(line) {
                    section = name;
                } else if section == "keys" {
                    match parse_move(line) {
                        Ok(m) => {
                            cfg.moves.retain(|o| (o.0, o.1) != (m.0, m.1));
                            cfg.moves.push(m);
                        }
                        Err(e) => note(layer, n, e),
                    }
                }
            }
        }
        // Then what other lines name: the groups of targets and the keys of [native].
        let mut groups = Lists::new();
        let mut natives = Natives::new();
        let mut grouped: Vec<(usize, usize, &str, &str)> = Vec::new();
        for (layer, text) in texts.iter().enumerate() {
            let mut section = "";
            let mut own = Natives::new();
            for (n, line) in lines(text) {
                if let Some((name, _)) = header(line) {
                    section = name;
                    continue;
                }
                let Some((lhs, rhs)) = line.split_once('=').map(|(a, b)| (a.trim(), b.trim())) else { continue };
                if section == "groups" {
                    grouped.push((layer, n, lhs, rhs));
                } else if let Some(g) = native_group(section) {
                    match (g, key_code(lhs)) {
                        (None, _) => note(layer, n, format!("[{section}]: no such group")),
                        (_, None) => note(layer, n, format!("unknown key {lhs}")),
                        (Some(g), Some(code)) => {
                            let code = if layer == 0 { cfg.moved_in(g, code) } else { code };
                            own.extend(words(rhs).map(|w| (w.trim_start_matches("INPUT_").to_uppercase(), code)));
                        }
                    }
                }
            }
            natives.retain(|(a, _)| !own.iter().any(|(b, _)| a == b));
            natives.extend(own);
        }
        for (layer, n, lhs, rhs) in grouped {
            let mut list = Vec::new();
            for w in words(rhs) {
                if let Err(e) = parse_target(w, &groups, &natives, &mut list) {
                    note(layer, n, e);
                }
            }
            let name = String::from(lhs.trim_start_matches('@'));
            groups.retain(|(g, _)| *g != name);
            groups.push((name, list));
        }
        // Then the sections.
        let mut explicit: Vec<String> = Vec::new();
        for (layer, text) in texts.iter().enumerate() {
            let mut section = "";
            let mut current: Option<usize> = None;
            for (n, line) in lines(text) {
                if let Some((name, parent)) = header(line) {
                    section = name;
                    current = None;
                    if matches!(name, "options" | "groups" | "mouse" | "keys") || native_group(name).is_some() || name.starts_with("labels") {
                        continue;
                    }
                    if parent.is_some() {
                        explicit.push(String::from(name));
                    }
                    let known = cfg.sections.iter().position(|s| s.name == name);
                    let to = match parent {
                        Some("-" | "") => None,
                        Some(p) => Some(String::from(p)),
                        None if name == "common" => None,
                        None => Some(String::from("common")),
                    };
                    current = Some(match known {
                        // A later file names a section to add to it: its parent stays.
                        Some(i) => {
                            if parent.is_some() || layer == 0 {
                                cfg.sections[i].parent = to;
                            }
                            i
                        }
                        None => {
                            cfg.sections.push(Section { name: String::from(name), parent: to, binds: Vec::new() });
                            cfg.sections.len() - 1
                        }
                    });
                    continue;
                }
                let Some((lhs, rhs)) = line.split_once('=').map(|(a, b)| (a.trim(), b.trim())) else {
                    note(layer, n, String::from("expected key = targets"));
                    continue;
                };
                if matches!(section, "groups" | "keys") || native_group(section).is_some() {
                    continue;
                }
                if let Some(g) = section.strip_prefix("labels") {
                    match (group(g.trim()), key_code(lhs)) {
                        (Some(g), Some(code)) => cfg.labels.push((g, code, String::from(rhs))),
                        _ => note(layer, n, format!("no such function: {lhs} in [{section}]")),
                    }
                    continue;
                }
                if section == "options" || section == "mouse" {
                    let r = if section == "options" { cfg.option(lhs, rhs) } else { cfg.mouse_option(lhs, rhs) };
                    if let Err(e) = r {
                        note(layer, n, e);
                    } else if layer == 0 {
                        match lhs {
                            "aim_key" => cfg.aim_key = cfg.aim_key.map(|c| cfg.moved("foot", c)),
                            "pressure_key" => cfg.pressure_key = cfg.pressure_key.map(|c| cfg.moved("every", c)),
                            _ => {}
                        }
                    }
                    continue;
                }
                let Some(sec) = current else {
                    note(layer, n, String::from("binding outside a section"));
                    continue;
                };
                let Some(code) = key_code(lhs) else {
                    note(layer, n, format!("unknown key {lhs}"));
                    continue;
                };
                let own = GROUPS.iter().position(|(_, s)| s.contains(&section));
                let code = own.filter(|_| layer == 0).map_or(code, |g| cfg.moved_in(g, code));
                let mut targets = Vec::new();
                for w in words(rhs) {
                    if let Err(e) = parse_target(w, &groups, &natives, &mut targets) {
                        note(layer, n, e);
                    }
                }
                let binds = &mut cfg.sections[sec].binds;
                match binds.iter_mut().find(|(c, _)| *c == code) {
                    Some(b) => b.1 = targets,
                    None => binds.push((code, targets)),
                }
            }
        }
        cfg.keybind = natives;
        for s in &cfg.sections {
            if let Some(p) = &s.parent {
                if explicit.contains(&s.name) && !cfg.sections.iter().any(|o| &o.name == p) {
                    notes.push(format!("[{}]: parent [{}] does not exist", s.name, p));
                }
            }
        }
        (cfg, notes)
    }

    /// The key the defaults' `key` of group `group` is on now.
    pub fn moved(&self, group_name: &str, key: u16) -> u16 {
        group(group_name).map_or(key, |g| self.moved_in(g, key))
    }

    fn moved_in(&self, group: usize, key: u16) -> u16 {
        self.moves.iter().find(|m| (m.0, m.1) == (group, key)).map_or(key, |m| m.2)
    }

    /// The key `action` (no `INPUT_`) has in [native].
    pub fn native_key(&self, action: &str) -> Option<u16> {
        self.keybind.iter().find(|(n, _)| n == action).map(|&(_, c)| c)
    }

    fn option(&mut self, key: &str, value: &str) -> Result<(), String> {
        let ms = || value.parse::<u64>().map_err(|_| format!("{key}: expected milliseconds"));
        match key {
            "aim_key" if value.is_empty() => self.aim_key = None,
            "aim_key" => self.aim_key = Some(key_code(value).ok_or_else(|| format!("unknown key {value}"))?),
            "tap_ms" => self.tap_ms = ms()?,
            "wheel_ms" => self.wheel_ms = ms()?,
            "wheel_gap_ms" => self.wheel_gap_ms = ms()?,
            "pressure_key" if value.is_empty() => self.pressure_key = None,
            "pressure_key" => self.pressure_key = Some(key_code(value).ok_or_else(|| format!("unknown key {value}"))?),
            "pressure_counts" => {
                self.pressure_counts = value.parse::<f32>().ok().filter(|v| v.is_finite() && (20.0..=20_000.0).contains(v)).ok_or_else(|| format!("{key}: expected 20-20000 mouse counts"))?
            }
            "pressure_note" => {
                self.pressure_note = match value.to_ascii_lowercase().as_str() {
                    "on" => true,
                    "off" => false,
                    _ => return Err(format!("pressure_note: expected on or off, not {value}")),
                }
            }
            "pressure_actions" => {
                self.pressure_actions = value
                    .split(|c: char| c.is_whitespace() || c == ',')
                    .filter(|w| !w.is_empty())
                    .map(|w| w.trim_start_matches("INPUT_").to_uppercase())
                    .collect()
            }
            "map_pan_speed" | "map_cursor_speed" => {
                let v = value.parse::<f32>().ok().filter(|v| v.is_finite() && *v > 0.0).ok_or_else(|| format!("{key}: expected a number above 0"))?;
                match key {
                    "map_pan_speed" => self.map_pan_speed = v,
                    _ => self.map_cursor_speed = v,
                }
            }
            "map_click_slop" => self.map_click_slop = value.parse::<i32>().ok().filter(|v| (0..=200).contains(v)).ok_or_else(|| format!("{key}: expected 0-200"))?,
            "map_drag_invert" | "map_wheel_invert" => {
                let on = match value.to_ascii_lowercase().as_str() {
                    "on" | "true" | "1" | "yes" => true,
                    "off" | "false" | "0" | "no" => false,
                    _ => return Err(format!("{key}: expected on or off")),
                };
                if key == "map_drag_invert" { self.map_drag_invert = on } else { self.map_wheel_invert = on }
            }
            k if k.starts_with("kind.") => {
                let kind = k[5..].parse::<u8>().map_err(|_| format!("{k}: expected kind.<0-255>"))?;
                self.kinds.retain(|(n, _)| *n != kind);
                self.kinds.push((kind, String::from(value)));
            }
            _ => return Err(format!("unknown option {key}")),
        }
        Ok(())
    }

    fn mouse_option(&mut self, key: &str, value: &str) -> Result<(), String> {
        let num = |lo: f32, hi: f32| {
            value
                .parse::<f32>()
                .ok()
                .filter(|v| v.is_finite() && (lo..=hi).contains(v))
                .ok_or_else(|| format!("{key}: expected a number {lo}-{hi}"))
        };
        let flag = || match value.to_ascii_lowercase().as_str() {
            "true" | "on" | "yes" | "1" => Ok(true),
            "false" | "off" | "no" | "0" => Ok(false),
            _ => Err(format!("{key}: expected true or false")),
        };
        let m = &mut self.mouse;
        match key {
            "camera" => {
                m.camera = match value {
                    "native" => CameraMode::Native,
                    "direct" => CameraMode::Direct,
                    "look" => CameraMode::Look,
                    "off" => CameraMode::Off,
                    _ => return Err(String::from("camera: expected native, direct, look or off")),
                }
            }
            "sensitivity" => m.sensitivity = num(0.05, 10.0)?,
            "aim_sensitivity" => m.aim_sensitivity = num(0.05, 10.0)?,
            "vehicle_sensitivity" => m.vehicle_sensitivity = num(0.05, 10.0)?,
            "wheel_sensitivity" => m.wheel_sensitivity = num(0.05, 10.0)?,
            "invert_y" => m.invert_y = flag()?,
            "vertical_sensitivity" => m.vertical_sensitivity = num(0.05, 10.0)?,
            "no_coast" => m.no_coast = flag()?,
            "menu_hover" => m.menu_hover = flag()?,
            "menu_click_on_item" => m.menu_click_on_item = flag()?,
            "menu_cursor" => m.menu_cursor = flag()?,
            "menu_pointer_speed" => m.menu_pointer_speed = num(0.05, 10.0)?,
            "phone_navigation_sensitivity" => m.phone_navigation_sensitivity = num(0.0, 4.0)?,
            "zoom_scale" => m.zoom_scale = flag()?,
            "vehicle_auto_center" => {
                m.vehicle_auto_center = match value.to_ascii_lowercase().as_str() {
                    "on" | "true" | "1" | "yes" => 0,
                    "off" | "false" | "0" | "no" => 1,
                    "auto" => 2,
                    _ => return Err(format!("{key}: expected on, off or auto")),
                }
            }
            _ => return Err(format!("unknown mouse setting {key}")),
        }
        Ok(())
    }

    fn index(&self, name: &str) -> Option<usize> {
        self.sections.iter().position(|s| s.name == name)
    }

    /// The section name for a vehicle kind byte, if the file names one.
    pub fn kind_section(&self, kind: u8) -> Option<&str> {
        self.kinds.iter().find(|(k, _)| *k == kind).map(|(_, s)| s.as_str())
    }

    /// Sections asked for a key in `state`, in order.
    pub fn chain(&self, state: &str, aim: bool) -> Vec<usize> {
        let mut out = Vec::new();
        if aim && state == "foot" {
            if let Some(i) = self.index("aim") {
                out.push(i);
            }
        }
        let vehicle_state = !matches!(state, "foot" | "menu" | "common");
        let start = self
            .index(state)
            .or_else(|| if vehicle_state { self.index("vehicle") } else { None })
            .or_else(|| if state == "menu" { None } else { self.index("common") });
        let mut at = start;
        while let Some(i) = at {
            if out.contains(&i) || out.len() > 12 {
                break;
            }
            out.push(i);
            at = self.sections[i].parent.as_deref().and_then(|p| self.index(p));
        }
        out
    }

    /// `chain` with the [wheel] section in front (used while a key holds the pad's LB, the weapon
    /// wheel button), if the file has one.
    pub fn with_wheel(&self, mut chain: Vec<usize>) -> Vec<usize> {
        if let Some(i) = self.index("wheel") {
            chain.retain(|&c| c != i);
            chain.insert(0, i);
        }
        chain
    }

    /// Whether the file has a section `name`.
    pub fn has_section(&self, name: &str) -> bool {
        self.index(name).is_some()
    }

    /// Whether the section `name` binds `key` itself.
    pub fn binds_in(&self, name: &str, key: u16) -> bool {
        self.index(name).is_some_and(|i| self.sections[i].binds.iter().any(|(c, _)| *c == key))
    }

    /// C3NIGHT: the keys that close what a `toggle:` opened (`close` in one of the sections `names`).
    pub fn closers(&self, names: &[String]) -> Vec<u16> {
        let sections = names.iter().filter_map(|n| self.index(n)).map(|i| &self.sections[i]);
        let binds = sections.flat_map(|s| &s.binds).filter(|(_, ts)| ts.iter().any(|t| t.what == What::Close));
        binds.map(|(key, _)| *key).collect()
    }

    /// `chain` with the section `name` in front (a `layer:` that is on), if the file has one.
    pub fn with_layer(&self, mut chain: Vec<usize>, name: &str) -> Vec<usize> {
        if let Some(i) = self.index(name) {
            chain.retain(|&c| c != i);
            chain.insert(0, i);
        }
        chain
    }

    /// Whether `targets` hold the pad's LB (the weapon wheel button) while the key is down.
    pub fn holds_wheel(targets: &[Target]) -> bool {
        targets.iter().any(|t| {
            !t.tap
                && match &t.what {
                    What::Pad(p) => *p == Pad::Button(0x2),
                    What::Key(_) | What::Layer(_) | What::Close | What::Level(_) | What::Weapon(_) => false,
                    What::Action(n, _, _) => n == "OPEN_WHEEL_MENU",
                }
        })
    }

    /// What `key` does with the sections in `chain` (None: no section names it).
    pub fn lookup<'a>(&'a self, chain: &[usize], key: u16) -> Option<&'a [Target]> {
        for &i in chain {
            if let Some((_, t)) = self.sections[i].binds.iter().find(|(c, _)| *c == key) {
                return Some(t);
            }
        }
        None
    }

    /// Every key named anywhere (the keys worth polling).
    pub fn keys(&self) -> Vec<u16> {
        let mut v: Vec<u16> = self.sections.iter().flat_map(|s| s.binds.iter().map(|(c, _)| *c)).collect();
        if let Some(a) = self.aim_key {
            v.push(a);
        }
        if let Some(p) = self.pressure_key {
            v.push(p);
        }
        v.extend(self.keybind.iter().map(|(_, c)| *c));
        v.sort_unstable();
        v.dedup();
        v
    }

    /// Fills in action indexes with `find` (name -> index); returns the names it could not find.
    pub fn resolve(&mut self, find: impl Fn(&str) -> Option<usize>) -> Vec<String> {
        let mut missing = Vec::new();
        for s in &mut self.sections {
            for (_, targets) in &mut s.binds {
                for t in targets {
                    if let What::Action(name, id, _) = &mut t.what {
                        *id = find(name);
                        if id.is_none() && !missing.contains(name) {
                            missing.push(name.clone());
                        }
                    }
                }
            }
        }
        missing
    }

}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = r#"
[options]
aim_key = Mouse2
tap_ms = 90
kind.9 = boat

[foot]
W = @LS_UP
Space = JUMP, DIVE_ASCEND
H = tap:OPEN_WHEEL_MENU
LShift =
Q = pad:RB

[groups]
@LS_UP = MOVE_UD*-1 MOVE_UP_ONLY

[common]
Esc = FRONTEND_PAUSE
LShift = SPRINT

[vehicle]
W = VEH_ACCELERATE

[car : vehicle]
Space = VEH_HANDBRAKE

[aim : -]
WheelUp = SNIPER_ZOOM_IN_SECONDARY
"#;

    #[test]
    fn pressure_options() {
        let (c, notes) = Config::parse("[options]\ntap_ms = 100\n");
        assert!(notes.is_empty(), "{notes:?}");
        assert_eq!(c.pressure_key, Some(0xA4), "LAlt unless the file says otherwise");
        assert!(c.keys().contains(&0xA4));
        let (c, notes) = Config::parse("[options]\npressure_key = RAlt\npressure_counts = 800\npressure_actions = INPUT_SCRIPT_RT, script_lt\n");
        assert!(notes.is_empty(), "{notes:?}");
        assert_eq!(c.pressure_key, Some(0xA5));
        assert_eq!(c.pressure_counts, 800.0);
        assert_eq!(c.pressure_actions, ["SCRIPT_RT", "SCRIPT_LT"]);
        assert!(c.pressure_note, "on unless the file says otherwise");
        assert!(!Config::parse("[options]\npressure_note = off\n").0.pressure_note);
        let (c, _) = Config::parse("[options]\npressure_key =\n");
        assert_eq!(c.pressure_key, None);
        let (_, notes) = Config::parse("[options]\npressure_counts = 0\n");
        assert_eq!(notes.len(), 1);
    }

    #[test]
    fn parses_sections_groups_and_options() {
        let (c, notes) = Config::parse(SAMPLE);
        assert!(notes.is_empty(), "{notes:?}");
        assert_eq!(c.aim_key, Some(0x02));
        assert_eq!(c.tap_ms, 90);
        assert_eq!(c.kind_section(9), Some("boat"));
        let foot = c.chain("foot", false);
        let w = c.lookup(&foot, key_code("W").unwrap()).unwrap();
        assert_eq!(w.len(), 2);
        assert_eq!(w[0].what, What::Action("MOVE_UD".into(), None, -1.0));
        assert!(c.lookup(&foot, key_code("H").unwrap()).unwrap()[0].tap);
        // Empty binding stops the lookup: LShift does nothing on foot although [common] binds it.
        assert_eq!(c.lookup(&foot, 0xA0), Some(&[][..]));
        assert_eq!(c.lookup(&foot, 0x1B).unwrap()[0].what, What::Action("FRONTEND_PAUSE".into(), None, 1.0));
        assert_eq!(c.lookup(&foot, key_code("Q").unwrap()).unwrap()[0].what, What::Pad(Pad::Button(3)));
    }

    #[test]
    fn chain_falls_back_and_overlays_aim() {
        let (c, _) = Config::parse(SAMPLE);
        let names = |v: Vec<usize>| v.into_iter().map(|i| c.sections[i].name.clone()).collect::<Vec<_>>();
        assert_eq!(names(c.chain("car", false)), ["car", "vehicle", "common"]);
        assert_eq!(names(c.chain("heli", false)), ["vehicle", "common"]);
        assert_eq!(names(c.chain("foot", true)), ["aim", "foot", "common"]);
        assert_eq!(names(c.chain("car", true)), ["car", "vehicle", "common"]);
        assert_eq!(names(c.chain("menu", false)), Vec::<String>::new());
        let car = c.chain("car", false);
        assert_eq!(c.lookup(&car, 0x1B).unwrap()[0].what, What::Action("FRONTEND_PAUSE".into(), None, 1.0));
    }

    #[test]
    fn notes_bad_lines_and_keeps_the_rest() {
        let (c, notes) = Config::parse("[foot]\nW = MOVE_UD*x\nNotAKey = JUMP\nSpace = JUMP @nope\n");
        assert_eq!(notes.len(), 3, "{notes:?}");
        let foot = c.chain("foot", false);
        assert_eq!(c.lookup(&foot, 0x20).unwrap().len(), 1);
    }

    #[test]
    fn timed_taps_parse() {
        let (c, notes) = Config::parse("[car]\nPeriod = tap(0-700):JUMP tap(450-570):DIVE tap:JUMP\n");
        assert!(notes.is_empty(), "{notes:?}");
        let t = c.lookup(&c.chain("car", false), key_code("Period").unwrap()).unwrap();
        assert_eq!((t[0].tap, t[0].window, &t[0].what), (true, (0, 700), &What::Action("JUMP".into(), None, 1.0)));
        assert_eq!((t[1].tap, t[1].window), (true, (450, 570)));
        assert_eq!((t[2].tap, t[2].window), (true, (0, 0)));
        let (_, notes) = Config::parse("[car]\nPeriod = tap(500-400):JUMP tap(x-1):JUMP tap(1-2:JUMP\n");
        assert_eq!(notes.len(), 3, "{notes:?}"); // one note per bad word
    }

    #[test]
    fn level_parses() {
        let (c, notes) = Config::parse("[car]\nW = VEH_ACCELERATE*level layer:throttle\n[throttle : -]\nWheelUp = level:+0.05\nWheelDown = level:-0.05\n");
        assert!(notes.is_empty(), "{notes:?}");
        let w = c.lookup(&c.chain("car", false), key_code("W").unwrap()).unwrap();
        assert_eq!(w[0].what, What::Action("VEH_ACCELERATE".into(), None, LEVEL));
        let chain = c.with_layer(c.chain("car", false), "throttle");
        let down = c.lookup(&chain, WHEEL_DOWN).unwrap();
        assert_eq!(down[0].what, What::Level(-0.05));
        let (_, notes) = Config::parse("[car]\nW = level:0 level:x level:+2\n");
        assert_eq!(notes.len(), 3, "{notes:?}");
    }

    #[test]
    fn toggle_and_layer_parse() {
        let (c, notes) = Config::parse("[car]\nQ = toggle:key:F15 toggle:layer:radio\n[radio : -]\nMouse1 = JUMP\n");
        assert!(notes.is_empty(), "{notes:?}");
        let t = c.lookup(&c.chain("car", false), key_code("Q").unwrap()).unwrap();
        assert_eq!((&t[0].what, t[0].toggle, t[0].tap), (&What::Key(0x7E), true, false));
        assert_eq!((&t[1].what, t[1].toggle), (&What::Layer("radio".into()), true));
        let chain = c.with_layer(c.chain("car", false), "radio");
        assert!(c.lookup(&chain, 0x01).is_some());
        assert!(c.lookup(&c.chain("car", false), 0x01).is_none());
        let (_, notes) = Config::parse("[car]\nQ = toggle:tap:JUMP layer:\n");
        assert_eq!(notes.len(), 2, "{notes:?}");
    }

    #[test]
    fn c3night_esc_closes_the_radio_menu_and_nothing_else() {
        let (c, notes) = Config::parse(crate::bindings::DEFAULT);
        assert!(notes.is_empty(), "{notes:?}");
        let esc = key_code("Esc").unwrap();
        assert_eq!(c.closers(&["radio".into()]), [esc]);
        assert_eq!(c.closers(&["radio".into(), "radio_tabs".into()]), [esc]);
        assert!(c.closers(&[]).is_empty() && c.closers(&["talk".into(), "map".into()]).is_empty());
        // Closed, Esc is the title's own again: the pause.
        assert!(c.lookup(&c.chain("car", false), esc).is_none());
        assert_eq!(c.native_key("FRONTEND_PAUSE"), Some(esc));
    }

    #[test]
    fn default_file_parses_cleanly() {
        let (c, notes) = Config::parse(crate::bindings::DEFAULT);
        assert!(notes.is_empty(), "{notes:?}");
        for state in ["foot", "car", "motorbike", "bicycle", "boat", "heli", "plane", "passenger", "menu"] {
            assert!(!c.chain(state, false).is_empty(), "{state}");
        }
    }

    #[test]
    fn dpad_holds_have_both_halves() {
        // The phone and the radar: tap and hold on one key each, natively (the holds' hidden
        // mappings follow these actions' keys in the engine); neither key presses an arrow, and
        // the arrows don't press them.
        let (c, _) = Config::parse(crate::bindings::DEFAULT);
        let (n, z) = (key_code("N").unwrap(), key_code("Z").unwrap());
        let on = |a: &str, k: u16| c.keybind.iter().any(|(n, kk)| n == a && *kk == k);
        assert!(on("PHONE", n), "PHONE on N");
        assert!(["SELECT_RADAR_MODE", "MAINTAIN_RADAR_MODE", "REVEAL_HUD"].iter().all(|a| on(a, z)), "radar on Z");
        for state in ["foot", "car"] {
            let chain = c.chain(state, false);
            for k in ["N", "Z", "Up", "Down"] {
                let presses = c.lookup(&chain, key_code(k).unwrap()).is_some_and(|t| t.iter().any(|t| matches!(t.what, What::Key(_))));
                assert!(!presses, "{state}: {k} presses no other key");
            }
        }
        // Flying: pitch / roll on the numpad only; the arrows keep their D-pad jobs.
        for state in ["heli", "plane"] {
            let chain = c.chain(state, false);
            for k in ["Up", "Down", "Left", "Right"] {
                assert!(c.lookup(&chain, key_code(k).unwrap()).is_none(), "{state}: {k} doesn't fly");
            }
            assert!(c.lookup(&chain, key_code("Num8").unwrap()).is_some(), "{state}: Num8 pitches");
        }
    }

    #[test]
    fn g_and_h_answer_with_or_without_aiming() {
        // The safe's "retry?" prompt asks for the lock-on replies while nobody is aiming.
        let (c, _) = Config::parse(crate::bindings::DEFAULT);
        for (key, action) in [("G", "INTERACT_LOCKON_POS"), ("H", "INTERACT_LOCKON_NEG")] {
            for aiming in [false, true] {
                let t = c.lookup(&c.chain("foot", aiming), key_code(key).unwrap()).expect("bound on foot");
                assert!(t.iter().any(|t| matches!(&t.what, What::Action(n, ..) if n == action)), "{key}, aiming: {aiming}");
            }
        }
    }

    #[test]
    fn vehicle_e_talks_and_g_honks() {
        // In vehicles E locks on to a person (natively) and, held, makes the mouse buttons the
        // replies; the horn is on G. One key each: the lock-on is off the Up arrow.
        let (c, _) = Config::parse(crate::bindings::DEFAULT);
        let on = |a: &str, k: &str| c.keybind.iter().any(|(n, kk)| n == a && *kk == key_code(k).unwrap());
        assert!(on("INTERACT_LOCKON_VEH", "E") && !on("INTERACT_LOCKON_VEH", "Up"));
        assert!(on("VEH_HORN", "G") && !on("VEH_HORN", "E"));
        let e = key_code("E").unwrap();
        for state in ["car", "boat", "passenger"] {
            let t = c.lookup(&c.chain(state, false), e).expect("E in a vehicle");
            assert!(t.iter().any(|t| matches!(&t.what, What::Layer(n) if n == "talk")), "{state}");
        }
        for state in ["heli", "plane"] {
            assert!(c.lookup(&c.chain(state, false), e).is_none_or(|t| t.is_empty()), "{state}: no talk layer");
        }
        let talk = c.with_layer(c.chain("car", false), "talk");
        for k in ["Mouse1", "Mouse2"] {
            assert!(c.binds_in("talk", key_code(k).unwrap()), "{k} replies");
            assert!(c.lookup(&talk, key_code(k).unwrap()).is_some());
        }
    }

    #[test]
    fn r_also_melees_on_foot() {
        // Doors: left click's ATTACK stops the kick, so R sends the melee actions too (on foot and
        // aiming, which falls through to [foot]); vehicles keep R as it was.
        let (c, _) = Config::parse(crate::bindings::DEFAULT);
        let r = key_code("R").unwrap();
        for aim in [false, true] {
            let t = c.lookup(&c.chain("foot", aim), r).expect("R on foot");
            assert!(t.iter().any(|t| matches!(&t.what, What::Action(n, _, _) if n == "MELEE_ATTACK_HOLD_ON")));
        }
        assert!(c.lookup(&c.chain("car", false), r).is_none());
    }

    #[test]
    fn mouse_settings_parse() {
        let text = "# top\n[mouse]\n# how fast\nsensitivity = 1.0\ncamera = look\n\n[foot]\nW = JUMP\n";
        let (c, notes) = Config::parse(text);
        assert!(notes.is_empty(), "{notes:?}");
        assert_eq!(c.mouse.camera, CameraMode::Look);
        assert!(c.lookup(&c.chain("foot", false), 0x57).is_some());
        assert_eq!(Config::parse("[mouse]\ncamera = off\n").0.mouse.camera, CameraMode::Off);
        assert_eq!(Config::parse("[mouse]\ncamera = native\n").0.mouse.camera, CameraMode::Native);
    }

    #[test]
    fn weapon_targets_parse() {
        let (c, notes) = Config::parse("[foot]\n1 = weapon:1\nWheelDown = weapon:next\nWheelUp = weapon:prev\n2 = weapon:0 weapon:x\n");
        assert_eq!(notes.len(), 2, "{notes:?}");
        let foot = c.chain("foot", false);
        assert_eq!(c.lookup(&foot, key_code("1").unwrap()).unwrap()[0].what, What::Weapon(WeaponOp::Slot(1)));
        assert_eq!(c.lookup(&foot, WHEEL_DOWN).unwrap()[0].what, What::Weapon(WeaponOp::Next));
        assert_eq!(c.lookup(&foot, WHEEL_UP).unwrap()[0].what, What::Weapon(WeaponOp::Prev));
    }

    #[test]
    fn new_mouse_settings_parse() {
        let (c, notes) = Config::parse("[mouse]\nvertical_sensitivity = 0.8\nno_coast = on\nmenu_hover = off\nmenu_click_on_item = false\nmenu_pointer_speed = 2\nphone_navigation_sensitivity = 0.33\n");
        assert!(notes.is_empty(), "{notes:?}");
        assert_eq!(c.mouse.vertical_sensitivity, 0.8);
        assert!(c.mouse.no_coast && !c.mouse.menu_hover && !c.mouse.menu_click_on_item);
        assert_eq!(c.mouse.menu_pointer_speed, 2.0);
        assert_eq!(c.mouse.phone_navigation_sensitivity, 0.33);
    }

    #[test]
    fn key_names_round_trip() {
        for n in ["W", "7", "F10", "Mouse2", "WheelUp", "LShift", "Num8", "Period"] {
            assert_eq!(key_name(key_code(n).unwrap()), n);
        }
    }
}
