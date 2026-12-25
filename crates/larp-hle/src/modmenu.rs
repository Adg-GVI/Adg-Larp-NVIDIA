//! (ours, C3MENU) The mod menu and the keys on core 3 (docs/topics/core3-additions.md "Mod menu
//! (C3MENU)").
//!
//! - **The mod menu** is the Z-ROX trainer's own: linked into the title (`apps/larp` `zrox.rs`),
//!   drawn by the title's Scaleform from the trainer's movie (`mods/zrox/crates/zrox/menu`), driven by the
//!   title's keyboard table and our input's shared page (`vinput::gameinput` `menu_share`). Nothing
//!   of it is drawn here. What is here: whether it is linked ([`wanted`]: `VICTORY_ZROX`, then
//!   `VICTORY_BENCH`, then `mod_menu` in `settings.ini`), and the F10 menu's **Mods** page: that
//!   setting, this run's state, where its keys are set and a row that opens the mod menu.
//! - **The Keys page** of the F10 menu: what the keys do, per group, and the mouse's settings
//!   (`larp_controls::bindings`, docs/topics/controls.md "Keyboard and mouse"); A on a function waits
//!   for the next key or mouse button (`vinput::glue::menu::input` feeds [`capture`]), Esc or B keeps
//!   the old one.
//!
//! One key opens one menu: F10 (and our F1/F6) larp's settings menu; F4 (the Xbox button, RB +
//! D-pad left) the mod menu. The trainer's other keys keep off ours and larp's (`apps/larp/zrox.toml`,
//! checked by [`tests`]).

use std::path::{Path, PathBuf};
use std::sync::Mutex;

use larp_gpu::overlay::{Band, Row, Span, Tone};

/// The setting's key in `settings.ini`, and the section the menu writes it in.
pub const FILE_KEY: &str = "mod_menu";
pub const SECTION: &str = "mods";
/// The keys of `settings.ini` that are ours (larp's `settings::load` leaves them to us).
pub const FILE_KEYS: &[&str] = &[FILE_KEY];
/// Linked when nothing asks either way. Off: linking is not inert (the trainer's hook runs at every
/// call of the title's cheat-input handler, its start logs the player and learns outfits every 5 s
/// with title commands), and no core 3 run has shown it at work yet.
pub const DEFAULT_ON: bool = false;

/// The trainer's settings as core 3 links them (`apps/larp/zrox.toml`): its keys, checked by [`tests`].
#[cfg(test)]
const TRAINER_SETTINGS: &str = include_str!("../../../apps/larp/zrox.toml");

/// Whether to link the trainer this run, and why.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Wanted {
    pub link: bool,
    /// What decided it, for the log and the page.
    pub why: String,
    /// Values that were not understood (said once, at launch).
    pub problems: Vec<String>,
    /// The environment decided it (the menu cannot change it).
    pub fixed: Option<String>,
}

/// The choice from `VICTORY_ZROX` (`1` on, `0` off; it wins) and the file's `mod_menu` (`on`, `off`,
/// `default`), else [`DEFAULT_ON`].
pub fn wanted(zrox: Option<&str>, file: Option<&str>) -> Wanted {
    let mut problems = Vec::new();
    match zrox.map(str::trim) {
        Some("1") => return Wanted { link: true, why: "VICTORY_ZROX=1".into(), problems, fixed: Some("VICTORY_ZROX=1".into()) },
        Some("0") => return Wanted { link: false, why: "VICTORY_ZROX=0".into(), problems, fixed: Some("VICTORY_ZROX=0".into()) },
        Some("") | None => {}
        Some(other) => problems.push(format!("VICTORY_ZROX={other} is not 0 or 1, not used")),
    }
    let from_file = match file.map(str::trim) {
        Some(v) => match parse_switch(v) {
            Ok(choice) => choice.map(|on| (on, format!("settings.ini {FILE_KEY} = {v}"))),
            Err(()) => {
                problems.push(format!("settings.ini {FILE_KEY} = {v} is not on, off or default, not used"));
                None
            }
        },
        None => None,
    };
    let (link, why) = from_file.unwrap_or_else(|| (DEFAULT_ON, format!("{FILE_KEY} default ({})", on_off(DEFAULT_ON))));
    Wanted { link, why, problems, fixed: None }
}

/// `on`/`1` and `off`/`0` (any case); `Ok(None)` for `default`.
fn parse_switch(v: &str) -> Result<Option<bool>, ()> {
    match v.to_ascii_lowercase().as_str() {
        "on" | "1" => Ok(Some(true)),
        "off" | "0" => Ok(Some(false)),
        "default" => Ok(None),
        _ => Err(()),
    }
}

fn on_off(on: bool) -> &'static str {
    if on { "on" } else { "off" }
}

/// The value of [`FILE_KEY`] in a `settings.ini` text: its last `key = value` line, as larp's
/// settings file reads keys (`;` and `#` comments, inline ones too).
pub fn file_value(text: &str) -> Option<String> {
    text.lines()
        .filter_map(|line| {
            let t = line.trim();
            if t.is_empty() || t.starts_with([';', '#', '[']) {
                return None;
            }
            let (key, value) = t.split_once('=')?;
            let value = value.split([';', '#']).next().unwrap_or("");
            (key.trim() == FILE_KEY).then(|| value.trim().to_owned())
        })
        .last()
}

/// Where larp keeps `settings.ini` for the title of manifest id `title_id`: beside its saves
/// (`apps/larp` `run.rs`: `<data>/<id>/storage`, the file beside it).
pub fn settings_file(data_dir: &Path, title_id: u32) -> PathBuf {
    data_dir.join(format!("{title_id:08X}")).join("settings.ini")
}

// ---------------------------------------------------------------------------------------------
// This run's state

struct State {
    /// Decided at launch.
    wanted: Option<Wanted>,
    /// The file's choice now (`None`: default), changed by the page.
    file: Option<bool>,
    /// CGBJ C3MENU2: the choice as written; `file` differs from it until Apply.
    on_disk: Option<bool>,
    /// Linked (and how) or not (why), from `apps/larp`.
    link: Option<(bool, String)>,
    mods_at: usize,
    keys_at: usize,
    keys_top: usize,
    map: usize,
    capture: Option<Capture>,
    /// After a capture: everything is kept from the menu and the title until let go.
    release: bool,
    reset_armed: bool,
    note: Option<(String, Tone)>,
}

static STATE: Mutex<State> = Mutex::new(State {
    wanted: None,
    file: None,
    on_disk: None,
    link: None,
    mods_at: 0,
    keys_at: 0,
    keys_top: 0,
    map: 0,
    capture: None,
    release: false,
    reset_armed: false,
    note: None,
});

fn state() -> std::sync::MutexGuard<'static, State> {
    STATE.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// `apps/larp`, at launch: what [`wanted`] decided and the file's value.
pub fn set_wanted(w: Wanted, file: Option<&str>) {
    let mut s = state();
    s.file = file.and_then(|v| parse_switch(v.trim()).ok().flatten());
    s.on_disk = s.file;
    s.wanted = Some(w);
}

/// `apps/larp`: the trainer is linked (`true`, with where and its keys) or not (why).
pub fn set_link(linked: bool, line: impl Into<String>) {
    state().link = Some((linked, line.into()));
}

/// Whether the trainer is linked into this run.
pub fn linked() -> bool {
    state().link.as_ref().is_some_and(|l| l.0)
}

// ---------------------------------------------------------------------------------------------
// The F10 menu's pages (larp's `settings/menu.rs` draws the title and hints around these rows)

/// Our pages of the F10 menu.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Page {
    Mods,
    Keys,
}

/// What an action on our page asks of larp's menu.
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct Outcome {
    /// Close the menu.
    pub close: bool,
    /// Write `key = value` into `settings.ini`, section [`SECTION`].
    pub save: Option<(&'static str, &'static str)>,
}

/// The menu's action bits (`crate::settings`).
use crate::settings::{CONFIRM, DOWN, LEFT, RIGHT, UP};

use larp_controls::bindings;

/// Rows shown at once on the Keys page; the list scrolls past them.
const VISIBLE: usize = 12;

fn span(column: u16, text: impl Into<String>, tone: Tone) -> Span {
    Span { column, text: text.into(), tone }
}

fn plain(text: impl Into<String>, tone: Tone) -> Row {
    Row { band: Band::Plain, spans: vec![span(1, text, tone)] }
}

fn rule() -> Row {
    Row { band: Band::Rule, spans: Vec::new() }
}

fn choice_row(selected: bool, label: &str, value: String, value_tone: Tone, when: &str, when_tone: Tone) -> Row {
    Row {
        band: if selected { Band::Selected } else { Band::Plain },
        spans: vec![
            span(2, label, if selected { Tone::Heading } else { Tone::Text }),
            span(34, value, value_tone),
            span(60, when, when_tone),
        ],
    }
}

/// A row of the Keys page: what it is, its key or value, a hint. The names there are longer than the
/// other pages'.
fn key_row(selected: bool, label: &str, value: String, value_tone: Tone, hint: &str) -> Row {
    let mut row = choice_row(selected, label, value, value_tone, hint, Tone::Dim);
    row.spans[1].column = 44;
    row.spans[2].column = 62;
    row
}

/// `act` (the menu's action bits) on our page `page`.
pub(crate) fn act(page: Page, act: u32) -> Outcome {
    let mut s = state();
    s.note = None;
    match page {
        Page::Mods => act_mods(&mut s, act),
        Page::Keys => act_keys(&mut s, act),
    }
}

/// The rows of our page `page` under the menu's title row.
pub(crate) fn rows(page: Page) -> Vec<Row> {
    let s = state();
    let mut rows = match page {
        Page::Mods => mods_rows(&s),
        Page::Keys => keys_rows(&s),
    };
    if let Some((note, tone)) = &s.note {
        rows.push(plain(note.clone(), *tone));
    }
    rows
}

/// The hint line of our page `page`.
pub(crate) fn hints(page: Page) -> &'static str {
    match page {
        Page::Keys if state().capture.is_some() => "Press the new key or mouse button   Esc/B keep the old one",
        Page::Keys if takes_sideways(page) => "Up/Down move   Left/Right change   Tab or LB/RB page   B/Esc close   F10 hide",
        _ => "Up/Down move   A/Enter change   Left/Right page   B/Esc close   F10 hide",
    }
}

/// The page's note after `settings.ini` was written (larp's menu writes it, [`Outcome::save`]).
pub(crate) fn saved(note: String) {
    state().note = Some((note, Tone::Later));
}

/// CGBJ C3MENU2: larp's menu wrote the page's choice (Apply).
pub(crate) fn applied() {
    let mut s = state();
    s.on_disk = s.file;
}

/// CGBJ C3MENU2: the page's choice not applied is dropped (Discard).
pub(crate) fn discard() {
    let mut s = state();
    s.file = s.on_disk;
}

/// CGBJ C3MENU2: whether the page's choice is the one written (nothing to apply).
pub(crate) fn unchanged() -> bool {
    let s = state();
    s.file == s.on_disk
}

/// CGBJ C3MENU2: the Mods page's row the cursor is on (larp's menu moves to its buttons past them).
pub(crate) fn mods_row() -> usize {
    state().mods_at
}

pub(crate) const MODS_ROWS: usize = 2;

fn act_mods(s: &mut State, act: u32) -> Outcome {
    if act & UP != 0 {
        s.mods_at = (s.mods_at + MODS_ROWS - 1) % MODS_ROWS;
    } else if act & DOWN != 0 {
        s.mods_at = (s.mods_at + 1) % MODS_ROWS;
    } else if act & CONFIRM != 0 {
        match s.mods_at {
            0 => {
                if let Some(var) = s.wanted.as_ref().and_then(|w| w.fixed.clone()) {
                    s.note = Some((format!("Fixed by {var} in the environment: not changed here."), Tone::Fixed));
                    return Outcome::default();
                }
                let now = s.file.unwrap_or(DEFAULT_ON);
                s.file = Some(!now);
                tracing::info!(from = on_off(now), to = on_off(!now), "mod menu: {FILE_KEY} picked in the settings menu (written at Apply, used from the next start)");
                return Outcome { close: false, save: Some((FILE_KEY, on_off(!now))) };
            }
            _ => {
                if !s.link.as_ref().is_some_and(|l| l.0) {
                    s.note = Some(("Not linked into this run: turn the mod menu on above and start Adg-Larp-NVIDIA again.".into(), Tone::Fixed));
                } else if !crate::modules::vinput::ours() {
                    s.note = Some(("With larp's input (VICTORY_INPUT=larp): press F4 in the game.".into(), Tone::Fixed));
                } else {
                    crate::modules::vinput::glue::ask_mod_menu();
                    tracing::info!("mod menu: opened from the settings menu (as the Xbox button)");
                    return Outcome { close: true, save: None };
                }
            }
        }
    }
    Outcome::default()
}

/// The trainer's keys as core 3 links them: `(key, what it does)`, in the file's order.
#[cfg(test)]
fn trainer_keys(settings: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut in_keys = false;
    for line in settings.lines().map(str::trim) {
        if line.starts_with('[') {
            in_keys = line == "[keys]";
            continue;
        }
        if !in_keys || line.starts_with('#') {
            continue;
        }
        let Some((action, key)) = line.split_once('=') else { continue };
        let key = key.trim().trim_matches('"').to_owned();
        let action = action.trim();
        let what = match action {
            "menu" => "the mod menu",
            "swap_character" => "swap Jason / Lucia",
            "teleport_waypoint" => "to the waypoint",
            "free_camera" => "free camera",
            "spawn_vehicle" => "spawn a vehicle",
            "give_weapons" => "give weapons",
            "clear_wanted" => "clear wanted level",
            "never_wanted" => "never wanted",
            "invincible" => "invincible",
            "spawn_companion" => "spawn a companion",
            "spawn_prop" => "place a prop",
            "inspect" => "log what is near",
            "look" => "what is ahead",
            other => other,
        };
        out.push((key, what.to_owned()));
    }
    out
}

fn mods_rows(s: &State) -> Vec<Row> {
    let mut rows = vec![
        plain("The Z-ROX trainer's menu, drawn by the game (F4): player, character, vehicles,", Tone::Dim),
        plain("weapons, money and police, teleport, world, camera. docs/topics/trainer.md", Tone::Dim),
        rule(),
    ];
    let fixed = s.wanted.as_ref().and_then(|w| w.fixed.clone());
    let (value, value_tone, when, when_tone) = match (&fixed, s.file) {
        (Some(var), _) => (var.clone(), Tone::Fixed, "environment", Tone::Fixed),
        (None, Some(on)) => (on_off(on).to_owned(), Tone::Value, "next start", Tone::Later),
        (None, None) => (format!("default ({})", on_off(DEFAULT_ON)), Tone::Value, "next start", Tone::Later),
    };
    // CGBJ C3MENU2: a choice waiting for Apply is marked *.
    let (value, value_tone) = if fixed.is_none() && s.file != s.on_disk { (format!("* {value}"), Tone::Later) } else { (value, value_tone) };
    rows.push(choice_row(s.mods_at == 0, "Mod menu (Z-ROX trainer)", value, value_tone, when, when_tone));
    let linked = s.link.as_ref().is_some_and(|l| l.0);
    rows.push(choice_row(
        s.mods_at == 1,
        "Open the mod menu now",
        if linked { "A/Enter".into() } else { "not linked".into() },
        if linked { Tone::Value } else { Tone::Dim },
        "",
        Tone::Dim,
    ));
    rows.push(rule());
    rows.push(match &s.link {
        Some((true, line)) => plain(format!("This run: linked ({line})."), Tone::Now),
        Some((false, why)) => plain(format!("This run: not linked ({why})."), Tone::Later),
        None => plain("This run: not decided (Adg-Larp-NVIDIA started without its run step).", Tone::Dim),
    });
    // The user's choice (2026-12-06): the trainer's hotkeys are off until set in its own page, which
    // warns when a key is one of our key map's (the shared page's key lines, `vinput::gameinput`).
    rows.push(plain("F4, the Xbox button or RB + D-pad left opens it. Its hotkeys are off until you set", Tone::Text));
    rows.push(plain("them in its Settings > Key bindings; it warns when a key is one of the Keys page's.", Tone::Text));
    rows
}

// --- The Keys page ---

/// Whether the page's keys are in use (larp's own input has none of them).
fn have_keys() -> bool {
    crate::modules::vinput::ours()
}

/// The page's groups: the keys' (`bindings::GROUP_TITLES`) and, last, the mouse's settings.
const MOUSE: usize = bindings::GROUP_TITLES.len();

fn group_title(map: usize) -> &'static str {
    bindings::GROUP_TITLES.get(map).copied().unwrap_or("Mouse")
}

/// The Keys page's rows between the group row and the reset row: what it is and its key or value.
fn key_rows(map: usize) -> Vec<(String, String)> {
    if map == MOUSE {
        return bindings::mouse_settings().into_iter().map(|(name, value)| (name.to_owned(), value)).collect();
    }
    bindings::functions(map).into_iter().map(|f| (f.name, larp_controls::config::key_name(f.key))).collect()
}

/// Whether Left and Right are the page's now, not the menu's: on a setting of the mouse.
pub(crate) fn takes_sideways(page: Page) -> bool {
    let s = state();
    page == Page::Keys && have_keys() && s.map == MOUSE && (1..=key_rows(MOUSE).len()).contains(&s.keys_at)
}

fn act_keys(s: &mut State, act: u32) -> Outcome {
    if !have_keys() {
        return Outcome::default();
    }
    let actions = key_rows(s.map);
    // The group row, the functions or settings, the reset row.
    let n = actions.len() + 2;
    s.keys_at = s.keys_at.min(n - 1);
    let at = s.keys_at;
    if act & (UP | DOWN) != 0 {
        s.reset_armed = false;
        s.keys_at = if act & UP != 0 { (at + n - 1) % n } else { (at + 1) % n };
    } else if act & (CONFIRM | LEFT | RIGHT) != 0 {
        let label = at.checked_sub(1).and_then(|i| actions.get(i)).map_or("", |a| a.0.as_str());
        let armed = std::mem::take(&mut s.reset_armed);
        if at == 0 {
            s.map = (s.map + 1) % (MOUSE + 1);
        } else if at == n - 1 {
            if armed {
                s.note = Some(match bindings::reset() {
                    Ok(()) => ("Keys and mouse are back to their defaults (the old controls.txt kept as controls.bak).".into(), Tone::Now),
                    Err(e) => (format!("Not reset: {e}"), Tone::Fixed),
                });
            } else {
                s.reset_armed = true;
                s.note = Some(("A/Enter again: every key and the mouse back to the defaults.".into(), Tone::Later));
            }
        } else if s.map == MOUSE {
            s.note = Some(match bindings::change_mouse(at - 1, act & LEFT != 0) {
                Ok(value) => (format!("{label}: {value} (saved)."), Tone::Now),
                Err(e) => (format!("{label}: not changed ({e})."), Tone::Fixed),
            });
        } else {
            s.capture = Some(Capture::new(s.map, at - 1));
            s.note = Some((format!("{label}: press the new key or mouse button (Esc or B: keep the old one)."), Tone::Now));
        }
    }
    // The cursor's row stays in view.
    if s.keys_at < s.keys_top {
        s.keys_top = s.keys_at;
    } else if s.keys_at >= s.keys_top + VISIBLE {
        s.keys_top = s.keys_at + 1 - VISIBLE;
    }
    Outcome::default()
}

fn keys_rows(s: &State) -> Vec<Row> {
    if !have_keys() {
        return vec![
            plain("These keys are not in use (VICTORY_INPUT=larp); larp's own are in its", Tone::Fixed),
            plain("bindings.ini.", Tone::Fixed),
        ];
    }
    let mut rows = vec![plain("Your changes are in controls.txt in the data folder; they count at once.", Tone::Dim), rule()];
    let actions = key_rows(s.map);
    let mut all: Vec<Row> = Vec::new();
    all.push(key_row(s.keys_at == 0, "Keys for", group_title(s.map).to_owned(), Tone::Value, "A/Enter: next"));
    for (i, (label, keys)) in actions.iter().enumerate() {
        let waiting = s.capture.as_ref().is_some_and(|c| c.action == i && c.map == s.map);
        let value = match (waiting, s.map == MOUSE) {
            (true, _) => "press a key ...".to_owned(),
            (_, true) => format!("< {keys} >"),
            _ => keys.clone(),
        };
        all.push(key_row(s.keys_at == i + 1, label, value, if waiting { Tone::Now } else { Tone::Value }, ""));
    }
    let reset = actions.len() + 1;
    all.push(key_row(
        s.keys_at == reset,
        "Reset keys and mouse",
        if s.reset_armed { "A/Enter again".into() } else { "A/Enter".into() },
        if s.reset_armed { Tone::Later } else { Tone::Value },
        "",
    ));
    let top = s.keys_top.min(all.len().saturating_sub(1));
    rows.extend(all.into_iter().skip(top).take(VISIBLE));
    rows.push(plain(format!("{}/{}", s.keys_at + 1, actions.len() + 2), Tone::Dim));
    rows
}

/// Waiting for a key for one action of the Keys page.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Capture {
    map: usize,
    action: usize,
    /// What was down at the first look (the Enter that asked): it binds nothing until let go.
    held: Option<Vec<u8>>,
}

/// What a capture's poll gives.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Got {
    Waiting,
    Cancelled,
    /// F10: larp's menu key.
    Refused(u8),
    Key(u8),
}

const VK_ESCAPE: u8 = 0x1B;
const VK_F10: u8 = 0x79;

impl Capture {
    fn new(map: usize, action: usize) -> Capture {
        Capture { map, action, held: None }
    }

    /// The keys down now (virtual keys, mouse buttons among them) and the pad's B.
    fn step(&mut self, down: &[u8], cancel: bool) -> Got {
        let Some(held) = self.held.as_mut() else {
            self.held = Some(down.to_vec());
            return if cancel { Got::Cancelled } else { Got::Waiting };
        };
        held.retain(|k| down.contains(k));
        match down.iter().copied().find(|k| !held.contains(k)) {
            Some(VK_ESCAPE) => Got::Cancelled,
            Some(VK_F10) => Got::Refused(VK_F10),
            Some(k) => Got::Key(k),
            None if cancel => Got::Cancelled,
            None => Got::Waiting,
        }
    }
}

/// Whether the Keys page has the input: waiting for a key, or for everything to be let go after.
pub(crate) fn capturing() -> bool {
    let s = state();
    s.capture.is_some() || s.release
}

/// A poll while [`capturing`]: `down`, the keys and mouse buttons down; `cancel`, the pad's B.
/// True when the page changed (larp's menu draws it again).
pub(crate) fn capture(down: &[u8], cancel: bool) -> bool {
    let mut s = state();
    if s.release {
        if down.is_empty() && !cancel {
            s.release = false;
        }
        return false;
    }
    let Some(c) = s.capture.as_mut() else { return false };
    let got = c.step(down, cancel);
    let (map, action) = (c.map, c.action);
    if got == Got::Waiting {
        return false;
    }
    s.capture = None;
    s.release = true;
    let label = key_rows(map).get(action).map_or_else(String::new, |a| a.0.clone());
    s.note = Some(match got {
        Got::Cancelled | Got::Waiting => (format!("{label}: not changed."), Tone::Dim),
        Got::Refused(_) => (format!("{label}: not changed (F10 opens this menu)."), Tone::Fixed),
        Got::Key(vk) => match bindings::bind(map, action, vk.into()) {
            Ok(note) => (format!("{label}: {note} (saved)."), Tone::Now),
            Err(e) => (format!("{label}: not bound ({e})."), Tone::Fixed),
        },
    });
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_environment_then_the_file_decide_the_link() {
        let w = wanted(None, None);
        assert_eq!((w.link, w.fixed.as_deref()), (DEFAULT_ON, None), "{w:?}");
        assert!(wanted(None, Some("on")).link);
        assert!(wanted(None, Some(" ON ")).link);
        assert!(!wanted(None, Some("off")).link);
        assert_eq!(wanted(None, Some("default")).link, DEFAULT_ON);
        let bad = wanted(None, Some("yes"));
        assert_eq!((bad.link, bad.problems.len()), (DEFAULT_ON, 1), "{bad:?}");
        let env = wanted(Some("0"), Some("on"));
        assert!(!env.link && env.fixed.as_deref() == Some("VICTORY_ZROX=0"), "{env:?}");
        assert!(wanted(Some("1"), Some("off")).link);
        let odd = wanted(Some("2"), Some("on"));
        assert!(odd.link && odd.problems.len() == 1 && odd.fixed.is_none(), "{odd:?}");
    }

    #[test]
    fn the_files_last_line_counts_and_comments_go() {
        let text = "; mod_menu = on\n[picture]\nreflex = on\n\n[mods]\nmod_menu = off ; was on\nmod_menu = on # last\n";
        assert_eq!(file_value(text).as_deref(), Some("on"));
        assert_eq!(file_value("[picture]\nreflex = on\n"), None);
        assert_eq!(file_value("mod_menu=default"), Some("default".into()));
        assert_eq!(
            settings_file(Path::new("E:\\data"), 0x5d3f_6f74),
            Path::new("E:\\data").join("5D3F6F74").join("settings.ini")
        );
    }

    #[test]
    fn the_trainers_hotkeys_are_off_but_the_menus() {
        let keys = trainer_keys(TRAINER_SETTINGS);
        assert!(keys.iter().any(|(k, w)| k == "F4" && w == "the mod menu"), "{keys:?}");
        assert!(keys.iter().any(|(k, w)| k == "none" && w == "free camera"), "{keys:?}");
        assert!(keys.len() >= 10, "{keys:?}");
        // The user's choice (2026-12-06): every hotkey but the menu's is off until set in the menu.
        assert!(keys.iter().all(|(k, w)| k == "none" || w == "the mod menu"), "{keys:?}");
    }

    /// The trainer reads the title's keyboard table, which gets no key while one of our menus or
    /// larp's has the input: a trainer key on one of those would open that instead. So no trainer
    /// key's own key is bound by default, nor larp's (F1, F6 and F10 its menu, F3 its panel, F7 its
    /// capture).
    #[test]
    fn the_trainers_keys_keep_off_the_bindings_and_larps() {
        const LARPS: [&str; 5] = ["F1", "F3", "F6", "F7", "F10"];
        let ours: Vec<String> = bindings::used().into_iter().map(|(k, _)| larp_controls::config::key_name(k)).collect();
        assert!(ours.iter().any(|k| k == "Space") && ours.iter().any(|k| k == "W"), "{ours:?}");
        for (key, what) in trainer_keys(TRAINER_SETTINGS) {
            if key == "none" {
                continue;
            }
            let base = key.rsplit('+').next().unwrap().trim().to_ascii_lowercase();
            assert!(!LARPS.iter().any(|l| l.eq_ignore_ascii_case(&base)), "{what} on {key}: larp's key");
            assert!(!ours.iter().any(|k| k.eq_ignore_ascii_case(&base)), "{what} on {key}: bound by default");
        }
    }

    /// The Keys page lists every group and the mouse, and changes a mouse setting sideways there only.
    #[test]
    fn the_keys_page_goes_round_the_groups_and_the_mouse() {
        let _one = TEST_LOCK.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let text = || -> Vec<String> { rows(Page::Keys).iter().flat_map(|r| r.spans.iter().map(|s| s.text.clone())).collect() };
        {
            let mut s = state();
            (s.map, s.keys_at, s.keys_top) = (0, 0, 0);
        }
        for group in 0..MOUSE {
            assert!(text().iter().any(|t| t == group_title(group)), "{:?}", text());
            assert!(!key_rows(group).is_empty(), "{}", group_title(group));
            assert!(key_rows(group).iter().all(|(name, key)| !name.is_empty() && !key.is_empty()), "{:?}", key_rows(group));
            assert!(!takes_sideways(Page::Keys));
            act(Page::Keys, CONFIRM);
        }
        assert!(text().iter().any(|t| t == "Mouse") && text().iter().any(|t| t == "Mouse sensitivity"), "{:?}", text());
        assert!(!takes_sideways(Page::Keys), "on the group row the menu turns its pages");
        act(Page::Keys, DOWN);
        assert!(takes_sideways(Page::Keys));
        act(Page::Keys, UP);
        act(Page::Keys, CONFIRM);
        assert_eq!(state().map, 0, "round again");
    }

    /// No name on the Keys page runs into its key, and no key out of the menu (76 columns).
    #[test]
    fn the_keys_pages_names_and_keys_fit() {
        let fits = |row: Row| {
            let mut ends = row.spans.iter().skip(1).map(|s| usize::from(s.column)).chain([76]);
            for s in &row.spans {
                let end = usize::from(s.column) + s.text.chars().count();
                assert!(s.text.is_empty() || end < ends.next().unwrap() + 1, "{:?}", row.spans.iter().map(|s| &s.text).collect::<Vec<_>>());
            }
        };
        for map in 0..=MOUSE {
            fits(key_row(false, "Keys for", group_title(map).to_owned(), Tone::Value, "A/Enter: next"));
            for (name, key) in key_rows(map) {
                fits(key_row(false, &format!("{name} "), key, Tone::Value, ""));
                fits(key_row(false, &name, "press a key ...".into(), Tone::Value, ""));
            }
        }
    }

    #[test]
    fn a_capture_waits_for_a_fresh_key_and_esc_or_b_keeps_the_old_one() {
        const ENTER: u8 = 0x0D;
        let mut c = Capture::new(0, 3);
        assert_eq!(c.step(&[ENTER], false), Got::Waiting, "the Enter that asked binds nothing");
        assert_eq!(c.step(&[ENTER], false), Got::Waiting);
        assert_eq!(c.step(&[], false), Got::Waiting);
        assert_eq!(c.step(&[ENTER], false), Got::Key(ENTER), "Enter again, once let go, is a key");
        let mut c = Capture::new(0, 3);
        c.step(&[ENTER], false);
        assert_eq!(c.step(&[ENTER, b'K'], false), Got::Key(b'K'));
        let mut c = Capture::new(0, 3);
        c.step(&[], false);
        assert_eq!(c.step(&[VK_ESCAPE], false), Got::Cancelled);
        let mut c = Capture::new(0, 3);
        c.step(&[], false);
        assert_eq!(c.step(&[], true), Got::Cancelled, "the pad's B");
        let mut c = Capture::new(0, 3);
        c.step(&[], false);
        assert_eq!(c.step(&[VK_F10], false), Got::Refused(VK_F10));
        let mut c = Capture::new(0, 3);
        c.step(&[], false);
        assert_eq!(c.step(&[0x01], false), Got::Key(0x01), "a mouse button");
    }

    #[test]
    fn the_mods_page_flips_the_file_and_the_environment_wins() {
        let _one = TEST_LOCK.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        set_wanted(wanted(None, None), None);
        set_link(false, "mod_menu default (off)");
        {
            let mut s = state();
            s.mods_at = 0;
        }
        let out = act(Page::Mods, CONFIRM);
        assert_eq!(out.save, Some((FILE_KEY, on_off(!DEFAULT_ON))));
        let out = act(Page::Mods, CONFIRM);
        assert_eq!(out.save, Some((FILE_KEY, on_off(DEFAULT_ON))));
        let text: Vec<String> = rows(Page::Mods).iter().flat_map(|r| r.spans.iter().map(|s| s.text.clone())).collect();
        assert!(text.iter().any(|t| t.starts_with("This run: not linked")), "{text:?}");
        assert!(text.iter().any(|t| t == "next start"), "{text:?}");
        // The open row while not linked: a note, nothing closes.
        act(Page::Mods, DOWN);
        let out = act(Page::Mods, CONFIRM);
        assert_eq!(out, Outcome::default());
        assert!(state().note.as_ref().is_some_and(|n| n.0.starts_with("Not linked")));
        // Fixed by the environment.
        set_wanted(wanted(Some("1"), Some("off")), Some("off"));
        act(Page::Mods, UP);
        assert_eq!(act(Page::Mods, CONFIRM).save, None);
        assert!(state().note.as_ref().is_some_and(|n| n.0.contains("VICTORY_ZROX=1")));
        let text: Vec<String> = rows(Page::Mods).iter().flat_map(|r| r.spans.iter().map(|s| s.text.clone())).collect();
        assert!(text.iter().any(|t| t == "environment"), "{text:?}");
    }

    /// larp's F10 menu with our pages: Left and Right go round every page from every page (C3BENCH's
    /// third page was indexed past larp's two cursors), and A on the Mods page's first row writes
    /// `mod_menu` into the file's own `[mods]` section, keeping the rest; loading such a file says
    /// nothing of an unknown key.
    #[test]
    fn the_f10_menu_goes_round_our_pages_and_writes_the_mod_menu() {
        use crate::settings::{LEFT, RIGHT, TOGGLE};
        let _one = TEST_LOCK.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let dir = std::env::temp_dir().join(format!("c3menu-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("settings.ini");
        std::fs::write(&path, "; kept\n[picture]\nreflex = on\n\n[mods]\nmod_menu = off\n").unwrap();
        crate::settings::load(path.clone());
        set_wanted(wanted(None, Some("off")), Some("off"));
        state().mods_at = 0;
        let press = |held: u32| {
            crate::settings::input(held, true);
            crate::settings::input(0, false);
        };
        press(TOGGLE);
        assert!(crate::settings::menu_open());
        // Game, Picture, Untested, Mods, Keys, Benchmark, and round twice each way.
        for _ in 0..12 {
            press(RIGHT);
        }
        for _ in 0..12 {
            press(LEFT);
        }
        assert!(crate::settings::menu_open());
        // From Picture to Mods, then A on "Mod menu".
        press(RIGHT);
        press(RIGHT);
        press(CONFIRM);
        // CGBJ C3MENU2: picked, not written until Apply (F, the pad's X).
        let text = std::fs::read_to_string(&path).unwrap();
        assert_eq!(file_value(&text).as_deref(), Some("off"), "{text}");
        let shown: Vec<String> = rows(Page::Mods).iter().flat_map(|r| r.spans.iter().map(|s| s.text.clone())).collect();
        assert!(shown.iter().any(|t| t == "* on"), "{shown:?}");
        // Closing asks once; the second B drops it.
        press(crate::settings::BACK);
        assert!(crate::settings::menu_open());
        press(crate::settings::BACK);
        assert!(!crate::settings::menu_open());
        assert_eq!(state().file, Some(false));
        // Picked again and applied: written.
        press(TOGGLE);
        press(CONFIRM);
        press(crate::settings::APPLY);
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.starts_with("; kept\n[picture]\nreflex = on\n"), "{text}");
        assert_eq!(file_value(&text).as_deref(), Some("on"), "{text}");
        assert_eq!(text.matches("mod_menu").count(), 1, "{text}");
        assert!(unchanged());
        // Down past the page's rows: the buttons; Apply and restart restarts.
        press(DOWN);
        press(DOWN);
        press(RIGHT);
        press(CONFIRM);
        assert!(!crate::settings::menu_open());
        assert!(crate::settings::menu_tests::restarted());
        press(TOGGLE);
        assert!(crate::settings::menu_open());
        press(TOGGLE);
        assert!(!crate::settings::menu_open());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// CGBJ C3XEFG: with XeSS chosen (picked, or in the file) the frame generation goes round its default, off and 2x; a
    /// 3x of the file's shows as the 2x that runs and stays in the file, for DLSS, which has all of them.
    #[test]
    fn with_xess_the_frame_generation_offers_off_and_2x() {
        use crate::settings::menu_tests::{go_to, row_of};
        use crate::settings::{APPLY, BACK, RIGHT, TOGGLE};
        let _one = TEST_LOCK.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let dir = std::env::temp_dir().join(format!("c3xe2x-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("settings.ini");
        std::fs::write(&path, "[picture]\nframe_generation = 3x\nframe_generator = dlss\n").unwrap();
        crate::settings::load(path.clone());
        let press = |held: u32| {
            crate::settings::input(held, true);
            crate::settings::input(0, false);
        };
        // Every value the option goes round, from the one it opens at.
        let round = || {
            go_to("frame_generation");
            press(CONFIRM);
            let mut seen = Vec::new();
            while !seen.contains(&row_of("frame_generation")) {
                seen.push(row_of("frame_generation"));
                press(RIGHT);
            }
            press(BACK);
            seen
        };
        press(TOGGLE); // The Picture page.
        assert_eq!(row_of("frame_generation"), "3x");
        assert_eq!(round(), ["< 3x >", "< 4x >", "< default (off) >", "< off >", "< 2x >"]);
        // XeSS picked, not applied yet.
        go_to("frame_generator");
        press(CONFIRM);
        press(RIGHT);
        press(RIGHT);
        press(CONFIRM);
        assert_eq!(row_of("frame_generator"), "* xess");
        assert_eq!(row_of("frame_generation"), "2x (XeSS's most)");
        assert_eq!(round(), ["< 2x >", "< default (off) >", "< off >"]);
        press(APPLY);
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains("frame_generation = 3x") && text.contains("frame_generator = xess"), "{text}");
        assert_eq!(row_of("frame_generation"), "2x (XeSS's most)");
        // Back to DLSS: the file's 3x again.
        go_to("frame_generator");
        press(CONFIRM);
        press(crate::settings::LEFT);
        press(crate::settings::LEFT);
        press(CONFIRM);
        assert_eq!(row_of("frame_generation"), "3x");
        assert_eq!(round().len(), 5);
        press(APPLY);
        press(TOGGLE);
        assert!(!crate::settings::menu_open());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// CGBJ C3RUMBLE and C3EXIT: the Game page's Controller rumble takes `settings.ini`'s value at
    /// the start, steps by ten with Left/Right (A up) and is written at once into `[game]`; Exit game
    /// asks once more, then ends the game.
    #[test]
    fn the_game_page_sets_rumble_and_exits() {
        use crate::settings::{LEFT, RIGHT, TOGGLE};
        let _one = TEST_LOCK.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let dir = std::env::temp_dir().join(format!("c3rumble-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("settings.ini");
        std::fs::write(&path, "[picture]
reflex = on

[game]
rumble = 70
").unwrap();
        crate::settings::load(path.clone());
        let rumble = || crate::modules::vinput::gameinput::rumble_percent(crate::modules::vinput::glue::settings::next("VICTORY_RUMBLE").as_deref());
        assert_eq!(rumble(), 70, "the file's");
        let press = |held: u32| {
            crate::settings::input(held, true);
            crate::settings::input(0, false);
        };
        press(TOGGLE);
        // The first open shows Picture; Left: the Game page, on Run benchmark; Down: Controller rumble.
        press(LEFT);
        press(DOWN);
        press(RIGHT);
        assert_eq!(rumble(), 80);
        press(LEFT);
        press(LEFT);
        assert_eq!(rumble(), 60);
        press(CONFIRM);
        assert_eq!(rumble(), 70, "A steps up");
        assert!(crate::settings::menu_open(), "Left/Right on the row did not change the page");
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains("[game]
rumble = 70
") && text.matches("rumble").count() == 1, "{text}");
        // Down twice: Exit game. Once asks, twice ends.
        press(DOWN);
        press(DOWN);
        press(CONFIRM);
        assert!(crate::settings::menu_open());
        assert!(!crate::settings::menu_tests::exited());
        press(CONFIRM);
        assert!(!crate::settings::menu_open());
        assert!(crate::settings::menu_tests::exited());
        crate::modules::vinput::glue::settings::choose("VICTORY_RUMBLE", "100".to_owned());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Tests that use the page's state, one at a time.
    static TEST_LOCK: Mutex<()> = Mutex::new(());
}
