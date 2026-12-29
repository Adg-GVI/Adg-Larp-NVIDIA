//! The bindings in force: the defaults (`bindings/default.txt`) and the player's changes over them,
//! `controls.txt` in the data folder, read again whenever it changes. The F10 menu's Controls page
//! lists the functions ([`functions`]), moves them to other keys ([`bind`]) and sets the mouse
//! ([`change_mouse`]); it writes the same file.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::SystemTime;

use crate::config::{Config, GROUPS, key_code, key_name};

/// The default bindings.
pub const DEFAULT: &str = include_str!("../bindings/default.txt");
/// The player's file, in the data folder.
pub const FILE: &str = "controls.txt";

/// The first lines of a file we make.
const HEAD: &str = "# Keyboard and mouse: the changes to the defaults. The F10 menu's Controls page writes [keys] and [mouse];\n\
# every other section of the defaults can be added to as well (docs/topics/controls.md, \"Keyboard and mouse\").\n";

/// Keys of ours (F1 and F6 the settings, F3 the stats, F7 the capture, F10 the menu), the go-between keys of the
/// defaults (F13-F15) and the Windows keys. (Those that open an add-on's menu are the player's to choose: the F10 menu
/// keeps the two apart.)
const RESERVED: [u16; 10] = [0x70, 0x72, 0x75, 0x76, 0x79, 0x7C, 0x7D, 0x7E, 0x5B, 0x5C];

/// Whether `key` is one of those: nothing else can have it.
pub fn reserved(key: u16) -> bool {
    RESERVED.contains(&key)
}

struct Store {
    path: Option<PathBuf>,
    stamp: Option<(SystemTime, u64)>,
    /// The player's file as last read.
    text: String,
    config: Option<Arc<Config>>,
}

static STORE: Mutex<Store> = Mutex::new(Store { path: None, stamp: None, text: String::new(), config: None });
static VERSION: AtomicU64 = AtomicU64::new(1);

fn store() -> MutexGuard<'static, Store> {
    STORE.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Goes up whenever [`current`] changes (1 to begin with).
pub fn version() -> u64 {
    VERSION.load(Ordering::Acquire)
}

impl Store {
    fn config(&mut self) -> Arc<Config> {
        self.config.get_or_insert_with(|| Arc::new(Config::layered(&[DEFAULT, &self.text]).0)).clone()
    }

    /// Takes `text` as the player's file. The lines not understood are logged and left out.
    fn take(&mut self, text: String) {
        let (cfg, notes) = Config::layered(&[DEFAULT, &text]);
        for n in &notes {
            tracing::info!("controls: not understood, left out: {n}");
        }
        self.text = text;
        self.config = Some(Arc::new(cfg));
        VERSION.fetch_add(1, Ordering::AcqRel);
    }

    /// Writes `text` as the player's file and takes it.
    fn write(&mut self, text: String) -> Result<(), String> {
        let path = self.path.clone().ok_or("no data folder")?;
        let partial = path.with_extension("txt.new");
        std::fs::write(&partial, &text).and_then(|()| std::fs::rename(&partial, &path)).map_err(|e| e.to_string())?;
        self.stamp = stamp(&path);
        self.take(text);
        Ok(())
    }
}

fn stamp(path: &Path) -> Option<(SystemTime, u64)> {
    let m = std::fs::metadata(path).ok()?;
    Some((m.modified().ok()?, m.len()))
}

/// Sets the data folder and reads the player's file there.
pub fn set_folder(folder: &Path) {
    store().path = Some(folder.join(FILE));
    check();
}

/// The player's file.
pub fn file() -> Option<PathBuf> {
    store().path.clone()
}

/// Reads the player's file again if it changed.
pub fn check() {
    let mut s = store();
    let Some(path) = s.path.clone() else { return };
    let now = stamp(&path);
    if now == s.stamp {
        return;
    }
    let text = match now {
        None => String::new(),
        // Being written: at the next look.
        Some(_) => match std::fs::read(&path) {
            Ok(bytes) => String::from_utf8_lossy(&bytes).into_owned(),
            Err(_) => return,
        },
    };
    s.stamp = now;
    s.take(text);
    let moved = s.config().moves.len();
    tracing::info!(file = %path.display(), moved, "controls: bindings read");
}

/// The bindings in force.
pub fn current() -> Arc<Config> {
    store().config()
}

/// A function of the Controls page: everything the defaults have on one key in one group.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Function {
    pub name: String,
    /// The key the defaults have it on.
    pub default: u16,
    pub key: u16,
}

/// What the Controls page calls the groups ([`GROUPS`]).
pub const GROUP_TITLES: [&str; GROUPS.len()] = ["Everywhere", "On foot", "Vehicles", "Weapon wheel", "Menus and map"];

fn functions_of(cfg: &Config, group: usize) -> Vec<Function> {
    let named = cfg.labels.iter().filter(|(g, _, _)| *g == group);
    named.map(|(_, k, name)| Function { name: name.clone(), default: *k, key: cfg.moved(GROUPS[group].0, *k) }).collect()
}

/// The functions of `group` and the keys they are on.
pub fn functions(group: usize) -> Vec<Function> {
    if group < GROUPS.len() { functions_of(&current(), group) } else { Vec::new() }
}

/// Every key in use with the names of its functions and their groups.
pub fn used() -> Vec<(u16, Vec<(String, usize)>)> {
    let cfg = current();
    let mut out: Vec<(u16, Vec<(String, usize)>)> = Vec::new();
    for group in 0..GROUPS.len() {
        for f in functions_of(&cfg, group) {
            match out.iter_mut().find(|(k, _)| *k == f.key) {
                Some((_, names)) => names.push((f.name, group)),
                None => out.push((f.key, vec![(f.name, group)])),
            }
        }
    }
    out
}

/// The key of the title's own "accept": what starts the game at its start screen.
pub fn accept_key() -> u16 {
    current().native_key("FRONTEND_ACCEPT").unwrap_or(0x0D)
}

/// `text` with the lines `entries` (left side, right side; None: no such line) in `[section]`, in
/// place of the lines there with the same left sides. Everything else stays as it is.
fn put(text: &str, section: &str, entries: &[(String, Option<String>)]) -> String {
    let same = |a: &str, b: &str| {
        let words = |s: &str| s.split_whitespace().map(str::to_ascii_lowercase).collect::<Vec<_>>();
        words(a) == words(b)
    };
    let mut out: Vec<String> = Vec::new();
    let mut inside = false;
    // Where new lines go: after the section's last line that says something.
    let mut end = None;
    for line in text.lines() {
        let bare = line.trim();
        if bare.starts_with('[') {
            inside = bare.trim_start_matches('[').split([']', ':']).next().is_some_and(|n| n.trim() == section);
        } else if inside && !bare.starts_with('#') {
            if let Some((lhs, _)) = bare.split_once('=') {
                if entries.iter().any(|(e, _)| same(e, lhs)) {
                    continue;
                }
            }
        }
        out.push(String::from(line));
        if inside && !bare.is_empty() {
            end = Some(out.len());
        }
    }
    let new: Vec<String> = entries.iter().filter_map(|(l, r)| r.as_ref().map(|r| format!("{l} = {r}"))).collect();
    if !new.is_empty() {
        let at = end.unwrap_or_else(|| {
            if out.last().is_some_and(|l| !l.trim().is_empty()) {
                out.push(String::new());
            }
            out.push(format!("[{section}]"));
            out.len()
        });
        out.splice(at..at, new);
    }
    let mut s = out.join("\n");
    s.push('\n');
    s
}

/// The player's file `text` with function `at` of `group` on `key`, and what to tell about it. The
/// group's other function on that key, if there is one, goes to the key this one leaves.
fn rebound(text: &str, group: usize, at: usize, key: u16) -> Result<(String, String), String> {
    let name = key_name(key);
    if key_code(&name) != Some(key) {
        return Err(String::from("that key has no name here"));
    }
    if RESERVED.contains(&key) {
        return Err(format!("{name} is taken by this program"));
    }
    let (cfg, _) = Config::layered(&[DEFAULT, text]);
    let all = functions_of(&cfg, group);
    let f = all.get(at).ok_or("no such function")?;
    if f.key == key {
        return Ok((String::from(text), name));
    }
    let line = |f: &Function, to: u16| {
        (format!("{} {}", GROUPS[group].0, key_name(f.default)), (to != f.default).then(|| key_name(to)))
    };
    let mut lines = vec![line(f, key)];
    let mut note = name.clone();
    if let Some(other) = all.iter().find(|o| o.key == key) {
        lines.push(line(other, f.key));
        note = format!("{name}; \"{}\" is on {} now", other.name, key_name(f.key));
    } else {
        // Both count at once: a group's keys and those of "every".
        let beside = |g: usize| functions_of(&cfg, g).into_iter().find(|o| o.key == key).map(|o| (g, o.name));
        let clash = if group == 0 { (1..GROUPS.len()).find_map(beside) } else { beside(0) };
        if let Some((g, what)) = clash {
            note = format!("{name}; also \"{what}\" ({})", GROUP_TITLES[g].to_lowercase());
        }
    }
    let text = put(if text.trim().is_empty() { HEAD } else { text }, "keys", &lines);
    // The title reads some functions' keys itself, off its own keyboard: no wheel there.
    let (new, _) = Config::layered(&[DEFAULT, &text]);
    if new.keybind.iter().any(|(_, k)| *k > 0xFF) {
        return Err(String::from("one of the two functions can't be on the wheel"));
    }
    Ok((text, note))
}

/// Puts function `at` of `group` ([`functions`]) on `key` and writes the player's file. Returns the
/// key's name and what else changed or is on that key.
pub fn bind(group: usize, at: usize, key: u16) -> Result<String, String> {
    if group >= GROUPS.len() {
        return Err(String::from("no such group"));
    }
    check();
    let mut s = store();
    let (text, note) = rebound(&s.text, group, at, key)?;
    if text != s.text {
        s.write(text)?;
    }
    tracing::info!(group = GROUPS[group].0, at, %note, "controls: key bound");
    Ok(note)
}

/// The defaults again: the player's file is kept as `controls.bak`.
pub fn reset() -> Result<(), String> {
    let mut s = store();
    let path = s.path.clone().ok_or("no data folder")?;
    if path.exists() {
        std::fs::rename(&path, path.with_extension("bak")).map_err(|e| e.to_string())?;
    }
    s.stamp = None;
    s.take(String::new());
    tracing::info!(file = %path.display(), "controls: every key back to its default (the old file kept as .bak)");
    Ok(())
}

/// A `[mouse]` setting the Controls page offers: (its name in the file, what the page calls it, its
/// values).
type MouseSetting = (&'static str, &'static str, &'static [&'static str]);

const SPEEDS: &[&str] = &["0.2", "0.3", "0.4", "0.5", "0.6", "0.7", "0.8", "0.9", "1", "1.2", "1.4", "1.6", "1.8", "2", "2.5", "3", "4", "5"];

const MOUSE: [MouseSetting; 7] = [
    ("sensitivity", "Mouse sensitivity", SPEEDS),
    ("aim_sensitivity", "Sensitivity while aiming (times)", SPEEDS),
    ("vehicle_sensitivity", "Sensitivity in vehicles (times)", SPEEDS),
    ("vertical_sensitivity", "Up and down against sideways (times)", SPEEDS),
    ("wheel_sensitivity", "Pointer in the weapon wheel", SPEEDS),
    ("invert_y", "Invert up and down", &["off", "on"]),
    ("vehicle_auto_center", "Vehicle camera swings back", &["off", "auto", "on"]),
];

fn mouse_value(cfg: &Config, name: &str) -> String {
    let m = &cfg.mouse;
    let number = |v: f32| format!("{v}");
    match name {
        "sensitivity" => number(m.sensitivity),
        "aim_sensitivity" => number(m.aim_sensitivity),
        "vehicle_sensitivity" => number(m.vehicle_sensitivity),
        "vertical_sensitivity" => number(m.vertical_sensitivity),
        "wheel_sensitivity" => number(m.wheel_sensitivity),
        "invert_y" => String::from(if m.invert_y { "on" } else { "off" }),
        _ => String::from(["on", "off", "auto"][usize::from(m.vehicle_auto_center.min(2))]),
    }
}

/// The mouse settings of the Controls page and their values.
pub fn mouse_settings() -> Vec<(&'static str, String)> {
    let cfg = current();
    MOUSE.iter().map(|(name, label, _)| (*label, mouse_value(&cfg, name))).collect()
}

/// The value after (or before) `now` in `values`; a number not in the list goes to the next one.
fn step(values: &[&'static str], now: &str, back: bool) -> &'static str {
    let n = values.len();
    let at = match values.iter().position(|v| *v == now) {
        Some(i) => (i + if back { n - 1 } else { 1 }) % n,
        None => {
            let v = now.parse::<f32>().unwrap_or(0.0);
            let above = values.iter().position(|x| x.parse::<f32>().is_ok_and(|x| x > v)).unwrap_or(n - 1);
            if back { above.saturating_sub(1) } else { above }
        }
    };
    values[at]
}

/// The next (or previous) value for mouse setting `at` ([`mouse_settings`]), written to the player's
/// file. Returns it.
pub fn change_mouse(at: usize, back: bool) -> Result<String, String> {
    put_mouse(at, |values, now| step(values, now, back))
}

/// C3MENU3: the values mouse setting `at` is offered in; none for no such setting.
pub fn mouse_values(at: usize) -> &'static [&'static str] {
    MOUSE.get(at).map_or(&[], |m| m.2)
}

/// C3MENU3: mouse setting `at` on value `to` of [`mouse_values`], written to the player's file. Returns it.
pub fn set_mouse(at: usize, to: usize) -> Result<String, String> {
    put_mouse(at, |values, _| values[to.min(values.len() - 1)])
}

fn put_mouse(at: usize, to: impl FnOnce(&[&'static str], &str) -> &'static str) -> Result<String, String> {
    let (name, _, values) = MOUSE.get(at).ok_or("no such setting")?;
    check();
    let mut s = store();
    let to = to(values, &mouse_value(&s.config(), name));
    let text = put(if s.text.trim().is_empty() { HEAD } else { &s.text }, "mouse", &[(String::from(*name), Some(String::from(to)))]);
    s.write(text)?;
    tracing::info!(setting = name, value = to, "controls: mouse set");
    Ok(String::from(to))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(group: usize, name: &str) -> usize {
        let cfg = Config::layered(&[DEFAULT, ""]).0;
        functions_of(&cfg, group).iter().position(|f| f.name.starts_with(name)).unwrap_or_else(|| panic!("{name}"))
    }

    fn key(text: &str, group: usize, name: &str) -> String {
        let cfg = Config::layered(&[DEFAULT, text]).0;
        key_name(functions_of(&cfg, group)[at(group, name)].key)
    }

    #[test]
    fn a_free_key_takes_the_whole_function() {
        let (text, note) = rebound("", 1, at(1, "Jump"), 0x4A).unwrap();
        assert_eq!(note, "J");
        assert!(text.starts_with(HEAD) && text.contains("[keys]\nfoot Space = J\n"), "{text}");
        let cfg = Config::layered(&[DEFAULT, &text]).0;
        assert_eq!(cfg.native_key("JUMP"), Some(0x4A));
        // Back on its default: no line left.
        let (text, _) = rebound(&text, 1, at(1, "Jump"), 0x20).unwrap();
        assert!(!text.contains("foot Space"), "{text}");
    }

    #[test]
    fn a_taken_key_changes_places() {
        let (text, note) = rebound("", 1, at(1, "Reload"), 0x45).unwrap();
        assert_eq!((key(&text, 1, "Reload").as_str(), key(&text, 1, "Interact").as_str()), ("E", "R"));
        assert!(note.starts_with("E; \"Interact") && note.ends_with("on R now"), "{note}");
        // Vehicles keep theirs.
        assert_eq!(key(&text, 2, "Reload"), "R");
    }

    #[test]
    fn a_key_of_every_state_is_told() {
        let (_, note) = rebound("", 1, at(1, "Jump"), 0x4D).unwrap();
        assert_eq!(note, "M; also \"Map\" (everywhere)");
    }

    #[test]
    fn our_own_keys_and_the_wheel_for_the_titles_are_refused() {
        for k in RESERVED {
            assert!(rebound("", 1, 0, k).is_err(), "{k:#x}");
        }
        // Reload's key is one the title reads; the wheel's function would leave it the wheel.
        assert!(rebound("", 1, at(1, "Next weapon"), 0x52).is_err());
        // A free key is fine for it.
        assert!(rebound("", 1, at(1, "Next weapon"), 0x4B).is_ok());
    }

    /// The file a moved key is written to is the one read at the next start.
    #[test]
    fn a_moved_key_is_there_at_the_next_start() {
        let folder = std::env::temp_dir().join(format!("larp-bindings-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let (text, _) = rebound("", 0, at(0, "Map"), 0x4A).unwrap();
        let mut last = Store { path: Some(folder.join(FILE)), stamp: None, text: String::new(), config: None };
        last.write(text).unwrap();
        set_folder(&folder);
        let cfg = current();
        std::fs::remove_dir_all(&folder).unwrap();
        assert_eq!(key_name(functions_of(&cfg, 0)[at(0, "Map")].key), "J");
    }

    #[test]
    fn the_players_own_lines_stay() {
        let own = "# mine\n[mouse]\nsensitivity = 2\n\n[foot]\nK = JUMP\n";
        let (text, _) = rebound(own, 1, at(1, "Jump"), 0x4A).unwrap();
        assert!(text.starts_with("# mine\n[mouse]\nsensitivity = 2\n\n[foot]\nK = JUMP\n"), "{text}");
        let text = put(&text, "mouse", &[("sensitivity".into(), Some("3".into()))]);
        assert!(text.contains("[mouse]\nsensitivity = 3\n") && !text.contains("= 2"), "{text}");
        assert!(text.contains("[keys]\nfoot Space = J\n"), "{text}");
    }

    #[test]
    fn mouse_values_step_through_their_list() {
        assert_eq!(step(SPEEDS, "1", false), "1.2");
        assert_eq!(step(SPEEDS, "0.2", true), "5");
        assert_eq!(step(SPEEDS, "1.25", false), "1.4");
        assert_eq!(step(SPEEDS, "1.25", true), "1.2");
        let cfg = Config::layered(&[DEFAULT, ""]).0;
        for (name, _, values) in MOUSE {
            assert!(values.contains(&mouse_value(&cfg, name).as_str()), "{name}");
            for v in values {
                let cfg = Config::layered(&[DEFAULT, &format!("[mouse]\n{name} = {v}\n")]);
                assert!(cfg.1.is_empty(), "{:?}", cfg.1);
                assert_eq!(mouse_value(&cfg.0, name), *v, "{name}");
            }
        }
    }

    #[test]
    fn every_function_has_one_key_and_no_group_two_on_one() {
        let cfg = Config::layered(&[DEFAULT, ""]).0;
        for g in 0..GROUPS.len() {
            let f = functions_of(&cfg, g);
            assert!(!f.is_empty());
            for (i, a) in f.iter().enumerate() {
                assert!(!f[..i].iter().any(|b| b.key == a.key), "{a:?}");
                assert!(!RESERVED.contains(&a.key), "{a:?}");
            }
        }
    }
}
