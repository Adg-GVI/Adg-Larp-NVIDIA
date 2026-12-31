//! C3MENU, C3MENU2, C3MENU3: the F10 menu played with keys, pad and mouse. Nothing is drawn: what the drawing
//! thread would be given is looked at.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use larp_addon::{Addon, Icon, Info, Opens, Press, Title};
use larp_controls::bindings;
use larp_game::presets;
use larp_game::settings::{SECTIONS, SETTINGS, Target};
use larp_ui::draw::Rect;
use larp_ui::menu::{About, Cap, Control, Hit, Hot, PadKey, Row, Tone};

use super::menu::seen::*;
use super::{
    APPLY, BACK, BUTTON, CONFIRM, DOWN, END, HOME, LEFT, NEXT_PAGE, RESTART, RIGHT, TOGGLE, UNDO, UP, input, menu_open, open_menu, window_message,
};

/// The generators by their number (0: the default), as these tests have them: DLSS, FSR, XeSS on a card not Intel's.
pub(super) static GENERATORS: [Option<(&str, u32)>; 4] = [Some(("DLSS", 3)), Some(("DLSS", 3)), Some(("FSR", 1)), Some(("XeSS", 1))];
/// Set where the game would start again, or end.
pub(super) static RESTARTED: AtomicBool = AtomicBool::new(false);
pub(super) static EXITED: AtomicBool = AtomicBool::new(false);

static ONE: Mutex<()> = Mutex::new(());

/// A test's settings file and the menu over it, one test at a time.
struct Play {
    dir: PathBuf,
    path: PathBuf,
    /// The variables it set.
    vars: Vec<&'static str>,
    _one: MutexGuard<'static, ()>,
}

fn play(name: &str, file: &str) -> Play {
    play_with(name, file, &[])
}

/// The same in a run with these variables.
fn play_with(name: &str, file: &str, vars: &[(&'static str, &str)]) -> Play {
    let one = ONE.lock().unwrap_or_else(PoisonError::into_inner);
    for (var, value) in vars {
        // SAFETY: Windows' own environment, which any thread may change; only the settings read these, one test at a time.
        unsafe { std::env::set_var(var, value) };
    }
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../Work/tmp").join(format!("menu-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("settings.ini");
    std::fs::write(&path, file).unwrap();
    reset();
    RESTARTED.store(false, Relaxed);
    EXITED.store(false, Relaxed);
    super::load(path.clone());
    Play { dir, path, vars: vars.iter().map(|v| v.0).collect(), _one: one }
}

impl Play {
    fn file(&self) -> String {
        std::fs::read_to_string(&self.path).unwrap()
    }
}

impl Drop for Play {
    fn drop(&mut self) {
        reset();
        larp_addon::start(&[], "", &self.dir);
        crate::modules::vinput::glue::settings::choose("VICTORY_RUMBLE", "100".to_owned());
        for var in &self.vars {
            // SAFETY: as set.
            unsafe { std::env::remove_var(var) };
        }
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn press(held: u32) {
    input(held, true);
    input(0, false);
}

fn turn_to(tab: usize) {
    while view().tab != tab {
        press(NEXT_PAGE);
    }
}

fn label(key: &str) -> &'static str {
    SETTINGS.iter().find(|s| s.key == key).unwrap().label
}

fn labels() -> Vec<String> {
    view().rows.into_iter().map(|r| r.label).collect()
}

/// The text of the option's row.
fn shown(key: &str) -> String {
    match control(label(key)) {
        Control::Choice { text, .. } | Control::Text(text, _) => text,
        other => panic!("{key}: {other:?}"),
    }
}

/// The pointer at `at` for one poll.
fn mouse(at: [f32; 2], left: bool, right: bool) -> bool {
    {
        let mut m = MOUSE.lock().unwrap();
        (m.at, m.left, m.right) = (Some(at), left, right);
    }
    input(0, false)
}

fn hit(x0: f32, y0: f32, x1: f32, y1: f32, what: Hot) -> Hit {
    Hit { rect: Rect::new(x0, y0, x1, y1), what }
}

/// The wheel's message, `notches` up.
fn wheel(notches: i16) -> Option<isize> {
    window_message(0x020A, usize::from((notches * 120) as u16) << 16)
}

// --- The rows ---

#[test]
fn the_tabs_have_every_option_under_one_heading_each() {
    let _p = play("tabs", "");
    press(TOGGLE);
    let v = view();
    assert_eq!(v.tabs.iter().map(|t| t.name.as_str()).collect::<Vec<_>>(), ["Game", "Picture", "Quality", "Addons", "Controls"]);
    assert_eq!(v.tab, 1, "the first open by hand shows Picture");
    let mut options = 0;
    for tab in [1, 2] {
        turn_to(tab);
        let v = view();
        // C3LIGHT: the presets' row stands over the Quality tab's headings.
        let rows = if tab == 2 { &v.rows[1..] } else { &v.rows[..] };
        assert!(tab != 2 || (v.rows[0].label == "Preset" && v.rows[0].section.is_none()));
        options += rows.len();
        let heads: Vec<String> = rows.iter().filter_map(|r| r.section.clone()).collect();
        assert!(rows[0].section.is_some());
        let mut once = heads.clone();
        once.sort();
        once.dedup();
        assert_eq!(once.len(), heads.len(), "a heading stands twice: {heads:?}");
        assert!(heads.iter().all(|h| SECTIONS.contains(&h.as_str())));
    }
    assert_eq!(options, SETTINGS.iter().filter(|s| !s.at_launch()).count());
    // Round both ways, and to the ends of a list.
    for _ in 0..5 {
        press(NEXT_PAGE);
    }
    assert_eq!(view().tab, 2);
    press(UP);
    assert_eq!(view().cursor, view().rows.len() - 1, "up goes round");
    press(HOME);
    assert_eq!(view().cursor, 0);
    press(END);
    assert_eq!(view().cursor, view().rows.len() - 1);
    press(TOGGLE);
    assert!(!menu_open());
}

// --- C3LIGHT: the presets ---

/// How the presets' row stands.
fn preset() -> (String, usize, usize) {
    match control("Preset") {
        Control::Choice { text, at, count } => (text, at, count),
        other => panic!("{other:?}"),
    }
}

/// A preset picked is its levels, waiting for Apply; the row names what the levels make, and a level changed by itself
/// makes it `Custom` until a preset is picked again. What is in no preset stays as it was.
#[test]
fn a_preset_sets_its_levels_together() {
    let p = play("preset", "upscaler = fsr\nmotion_blur = off\nlod_scale = 1.5\n");
    press(TOGGLE);
    turn_to(2);
    assert_eq!(view().cursor, 0, "the presets' row comes first");
    assert_eq!(preset(), ("Custom".into(), 5, 6));
    press(RIGHT);
    assert_eq!(preset(), ("Default".into(), 0, 5), "on from Custom to the first");
    for name in ["Potato", "Series S", "Series X", "PS5 Pro", "Default"] {
        press(RIGHT);
        assert_eq!(preset().0, name);
    }
    press(LEFT);
    assert_eq!(preset(), ("PS5 Pro".into(), 4, 5));
    assert!(p.file().contains("lod_scale = 1.5"), "nothing is written before Apply");
    press(super::APPLY);
    let file = p.file();
    for line in ["rt_directional_shadows = high", "rt_local_shadows = high", "directional_shadow_quality = low", "bvh_quality = ultra"] {
        assert!(file.contains(line), "{line}: {file}");
    }
    assert!(file.contains("lod_scale = default") && file.contains("global_illumination_quality = high"), "{file}");
    assert!(file.contains("upscaler = fsr") && file.contains("motion_blur = off"), "{file}");
    go_to(label("tree_quality"));
    press(RIGHT);
    assert_eq!(preset(), ("Custom".into(), 5, 6));
    press(UNDO);
    assert_eq!(preset().0, "PS5 Pro");
}

/// As in a run whose hooks are in: changes at once, and the title's own values of the presets' options are `preset`'s.
fn title_has(preset: &str) {
    let preset = presets::named(preset).unwrap();
    let mut guard = super::state();
    let s = guard.as_mut().unwrap();
    s.live = true;
    for o in &mut s.opts {
        if let Some(row) = presets::LEVELS.iter().find(|r| r.0 == o.def.key) {
            o.title = o.def.choices.iter().find(|c| c.text == presets::level(row, preset, true)).map(|c| c.value);
        }
    }
}

/// A level picked is written by its name, also where it is what the run has by default: it stands when that moves.
#[test]
fn a_presets_levels_are_written_by_their_names() {
    let p = play("names", "");
    title_has("Series X");
    press(TOGGLE);
    turn_to(2);
    for _ in 0..3 {
        press(RIGHT);
    }
    press(APPLY);
    let file = p.file();
    for (key, levels) in presets::LEVELS.iter().filter(|r| r.1[2] != presets::DEFAULT) {
        assert!(file.contains(&format!("{key} = {}\n", levels[2])), "{key}: {file}");
    }
    assert!(!file.contains("= default"), "{file}");
    // The next start is on the other console.
    title_has("Series S");
    press(HOME);
    assert_eq!(preset().0, "Series X");
}

/// With a level fixed by the environment to what no preset has, the row says so and still goes through all of them.
#[test]
fn a_fixed_level_does_not_stop_the_row() {
    let _p = play_with("fixed", "", &[("LARP_SET", "lod_scale=1.5")]);
    title_has("Series X");
    press(TOGGLE);
    turn_to(2);
    for grass in ["0.5", "0.8", "1"] {
        press(RIGHT);
        assert_eq!((preset().0.as_str(), shown("grass_lod").as_str()), ("Custom", grass));
    }
}

/// The PS5 Pro's drawn shadows are low where the rays make them, and the Series X's where the menu's switch has them off:
/// also when the switch is changed with the row standing there, before Apply or after it. No other preset is touched by it.
#[test]
fn the_pros_drawn_shadows_follow_the_ray_tracing_switch() {
    let p = play("rays", "");
    let stands = || {
        turn_to(2);
        let drawn = ["directional_shadow_quality", "local_shadow_quality", "rt_directional_shadows"].map(shown);
        let all = [vec![preset().0], drawn.to_vec()].concat().join(" ");
        turn_to(1);
        all
    };
    press(TOGGLE);
    turn_to(2);
    press(LEFT);
    assert_eq!(stands(), "PS5 Pro low low high");
    go_to(label("ray_tracing"));
    press(LEFT);
    assert_eq!(stands(), "PS5 Pro high high low", "off, waiting");
    press(RIGHT);
    assert_eq!(stands(), "PS5 Pro low low high", "on again");
    press(APPLY);
    assert!(p.file().contains("directional_shadow_quality = low"), "{}", p.file());
    press(LEFT);
    press(APPLY);
    assert_eq!(stands(), "PS5 Pro high high low", "off, after an Apply");
    for line in ["ray_tracing = off", "directional_shadow_quality = high", "local_shadow_quality = high"] {
        assert!(p.file().contains(line), "{line}: {}", p.file());
    }
    turn_to(2);
    press(LEFT);
    turn_to(1);
    go_to(label("ray_tracing"));
    press(RIGHT);
    assert_eq!(stands(), "Series X high high low");
}

/// The restart badge, the bar's button and the panel's word go by the value that runs, whether the one shown waits or is
/// applied: a level that runs already needs no restart under any name.
#[test]
fn the_presets_restart_goes_by_what_runs() {
    let p = play("restart", "");
    title_has("Series X");
    press(TOGGLE);
    turn_to(2);
    let restart = || {
        let v = view();
        let when = v.about.facts.iter().find(|f| f.0 == "Takes effect").unwrap().1.clone();
        let all = [v.rows[0].badge.is_some(), v.actions[1].on, when != "at once"];
        assert!(all == [all[0]; 3], "{all:?}");
        all[0]
    };
    let applied = || {
        press(APPLY);
        view().note.unwrap().0
    };
    for name in ["Potato", "Series S", "Series X"] {
        press(RIGHT);
        assert_eq!((preset().0.as_str(), restart()), (name, true), "the lamps' drawn shadows wait");
    }
    assert!(applied().ends_with(" at once, 1 at the next start."), "the lamps' alone");
    assert!(p.file().contains("rt_local_shadows = low"), "{}", p.file());
    assert_eq!((view().actions[0].count, restart()), (0, true), "applied, and not in this run");
    press(RIGHT);
    assert_eq!((preset().0.as_str(), restart()), ("PS5 Pro", false), "the level that runs, by its name");
    assert_eq!((applied().as_str(), restart()), ("Applied.", false));
    press(RIGHT);
    assert_eq!((preset().0.as_str(), restart()), ("Default", false), "back to what runs");
    assert_eq!((applied().as_str(), restart()), ("Applied.", false));
}

/// What the option `key` runs with, and whether the file and the environment have a value for it.
fn runs(key: &str) -> (Option<f64>, bool, bool) {
    let guard = super::state();
    let o = guard.as_ref().unwrap().opts.iter().find(|o| o.def.key == key).unwrap();
    (o.written(), o.wanted.is_some(), o.env.is_some())
}

/// C3HUNT: resolve the size as the launch does, before the one-time patch of the title's modes.
#[test]
fn display_resolution_for_one_run_keeps_the_file_and_launch_precedence() {
    use crate::widescreen::{Output, requested};

    let file = "display_resolution = 2560x1080\n";
    let with = |vars: &[(&'static str, &str)]| {
        let p = play_with("display-resolution", file, vars);
        let choice = requested();
        assert_eq!(p.file(), file);
        choice
    };
    let set = ("LARP_SET", "upscaler=off,dlss5=off,path_tracing=off,display_resolution=3440x1440,ray_tracing=on");
    assert_eq!(with(&[]), Some(Output::Size(2560, 1080)));
    assert_eq!(with(&[set]), Some(Output::Size(3440, 1440)));
    assert_eq!(with(&[("LARP_SET", "display_resolution=default")]), Some(Output::Screen));
    assert_eq!(with(&[("LARP_SET", "display_resolution=3840x2160")]), Some(Output::Size(3840, 2160)));
    assert_eq!(with(&[("LARP_SET", "display_resolution=1")]), Some(Output::Native));
    let resolution = ("LARP_RESOLUTION", "1920x1080");
    assert_eq!(with(&[set, resolution]), None);
    assert_eq!(with(&[set, resolution, ("VICTORY_WIDE", "2560x1440")]), Some(Output::Size(2560, 1440)));
}

/// `LARP_SET` puts an option at its default whatever the file has, by itself or as a level of a preset; the file stays.
#[test]
fn a_preset_for_one_run_takes_its_defaults_too() {
    let file = "lod_scale = 0.75\nglobal_illumination_quality = low\ndecal_quality = low\n";
    let with = |set: &str| {
        let p = play_with("one-run", file, &[("LARP_SET", set)]);
        assert_eq!(p.file(), file);
        ["lod_scale", "global_illumination_quality", "decal_quality", "bvh_quality"].map(runs)
    };
    let (ours, titles) = ((Some(2.0), true, false), (None, true, false));
    assert_eq!(with("preset=PS5 Pro"), [ours, (Some(2.0), true, true), titles, (Some(3.0), false, true)]);
    let low = (Some(0.0), true, false);
    assert_eq!(with("lod_scale=Default"), [ours, low, low, (Some(3.0), false, false)], "the others keep the file's, or our default");
    assert_eq!(with("preset=PS5 Pro,lod_scale=1")[0], (Some(1.0), true, true), "one named beside it wins");
    // C3HUNT: the preset keeps the Series X pool with rays off. Explicit overrides still win.
    assert_eq!(with("preset=PS5 Pro,ray_tracing=off")[3], (Some(2.0), false, true));
    assert_eq!(with("preset=PS5 Pro,ray_tracing=off,bvh_quality=ultra")[3], (Some(3.0), false, true));
}

/// In a run started with a preset the row names it, by what the environment fixes; its drawn shadows go by the run's ray
/// tracing, wherever that is said.
#[test]
fn the_row_names_a_preset_the_environment_fixes() {
    let with = |file: &str, vars: &[(&'static str, &str)]| {
        let _p = play_with("fixed", file, vars);
        title_has("Series X");
        press(TOGGLE);
        turn_to(2);
        (preset().0, runs("directional_shadow_quality").0)
    };
    let row = |name: &str, sun: f64| (name.to_owned(), Some(sun));
    for (name, sun) in [("Potato", 0.0), ("Series S", 1.0), ("Series X", 2.0), ("PS5 Pro", 0.0)] {
        assert_eq!(with("", &[("LARP_SET", format!("preset={name}").as_str())]), row(name, sun));
    }
    let pro = ("LARP_SET", "preset=PS5 Pro");
    assert_eq!(with("ray_tracing = off\n", &[pro]), row("PS5 Pro", 2.0), "off in the file");
    assert_eq!(with("ray_tracing = off\n", &[pro, ("LARP_RAY_TRACING", "1")]), row("PS5 Pro", 0.0), "on by its variable");
    assert_eq!(with("", &[("LARP_SET", "preset=PS5 Pro,ray_tracing=off")]), row("PS5 Pro", 2.0), "off beside it");
}

/// Several sets of `LARP_SET_TURNS`: from one to another each option is given once, and not one that has the value already;
/// what the next does not name goes back to what the run had, as all does with none.
#[test]
fn one_set_of_settings_takes_the_place_of_another() {
    let _p = play("sets", "lod_scale = 1.5\n");
    let first = "lod_scale=1,tree_quality=high,rt_local_shadows=high";
    let sets = super::sets(&format!("{first}|tree_quality=low,grass_lod=0.5|tree_quality=low"));
    let mut own = Vec::new();
    // What the title's settings manager is given at its next update, and what is said.
    let mut take = |want: usize| {
        let mut guard = super::state();
        let s = guard.as_mut().unwrap();
        let said = super::take_set(s, &mut own, &sets, want);
        let mut given = Vec::new();
        for o in &mut s.opts {
            if let Some(pick) = o.queued.take() {
                o.running = pick;
                given.push(format!("{}={}", o.def.key, pick.map_or("default", |i| o.def.choices[i].text)));
            }
        }
        given.sort();
        (given.join(" "), said)
    };
    let gives = |given: &str, said: &str| (given.to_owned(), said.to_owned());
    let first = format!("set 1 of 3: {first}");
    assert_eq!(take(1), gives("lod_scale=1 tree_quality=high", &first), "not what only a start takes");
    assert_eq!(take(2), gives("grass_lod=0.5 lod_scale=1.5 tree_quality=low", "set 2 of 3: tree_quality=low,grass_lod=0.5"));
    assert_eq!(take(3), gives("grass_lod=default", "set 3 of 3: tree_quality=low"));
    assert_eq!(take(0), gives("tree_quality=default", "none of 3"));
    assert_eq!(take(1), gives("lod_scale=1 tree_quality=high", &first));
    assert_eq!(take(4), gives("lod_scale=1.5 tree_quality=default", "none of 3"), "a set there is not");
}

/// (C3NORT) Ray tracing on (or its default, on) is refused with the warning on a card without
/// it; off, other options, and a card with ray tracing are not.
#[test]
fn ray_tracing_on_is_refused_with_a_warning_on_a_card_without_it() {
    let warning = || Some("Warning: no ray tracing".to_owned());
    assert_eq!(card_refuses(Target::RayTracing, Some(1.0), warning()), warning());
    assert_eq!(card_refuses(Target::RayTracing, None, warning()), warning());
    assert_eq!(card_refuses(Target::RayTracing, Some(0.0), warning()), None);
    assert_eq!(card_refuses(Target::Hdr, Some(1.0), warning()), None);
    assert_eq!(card_refuses(Target::RayTracing, Some(1.0), None), None);
}

/// An option of off and on is a switch: Left puts it off, Right on, A over; the file's own value drops the change.
#[test]
fn a_switch_goes_off_and_on_and_waits() {
    let p = play("switch", "[picture]\nframe_generator = dlss\nmotion_blur = on\n");
    press(TOGGLE);
    let blur = label("motion_blur");
    go_to(blur);
    let row = |p: &Play| (control(blur), view().actions[0].count, p.file().contains("motion_blur = on"));
    assert_eq!(row(&p), (Control::Switch(true), 0, true));
    press(LEFT);
    assert_eq!(row(&p), (Control::Switch(false), 1, true), "it waits");
    press(LEFT);
    assert_eq!(row(&p).1, 1);
    press(CONFIRM);
    assert_eq!(row(&p), (Control::Switch(true), 0, true), "the file's again: nothing waits");
    press(CONFIRM);
    press(APPLY);
    assert_eq!(row(&p), (Control::Switch(false), 0, false));
    assert!(p.file().contains("motion_blur = off"), "{}", p.file());
}

/// C3XEFG: with XeSS chosen (picked, or in the file) the frame generation offers its default, off and 2x; a
/// 3x of the file's shows as the 2x that runs and stays in the file, for DLSS, which has all of them.
#[test]
fn with_xess_the_frame_generation_offers_off_and_2x() {
    let p = play("xess", "[picture]\nframe_generation = 3x\nframe_generator = dlss\n");
    let offered = || {
        go_to(label("frame_generation"));
        press(CONFIRM);
        let v = view().values.expect("the list");
        press(BACK);
        assert!(menu_open() && view().values.is_none(), "B closes the list only");
        (v.names, v.set)
    };
    press(TOGGLE);
    assert_eq!(shown("frame_generation"), "3x");
    assert_eq!(offered(), (["default (off)", "off", "2x", "3x", "4x"].map(String::from).to_vec(), 3));
    // XeSS picked from its list, not applied yet.
    go_to(label("frame_generator"));
    press(CONFIRM);
    press(DOWN);
    press(DOWN);
    press(CONFIRM);
    assert_eq!(shown("frame_generator"), "xess");
    assert_eq!(shown("frame_generation"), "2x (XeSS's most)");
    assert_eq!(offered(), (["default (off)", "off", "2x"].map(String::from).to_vec(), 2));
    press(APPLY);
    let text = p.file();
    assert!(text.contains("frame_generation = 3x") && text.contains("frame_generator = xess"), "{text}");
    assert_eq!(shown("frame_generation"), "2x (XeSS's most)");
    // Back to DLSS: the file's 3x again, and a step at once from the row.
    go_to(label("frame_generator"));
    press(LEFT);
    press(LEFT);
    assert_eq!(shown("frame_generation"), "3x");
    go_to(label("frame_generation"));
    press(RIGHT);
    assert_eq!(shown("frame_generation"), "4x");
    press(RIGHT);
    assert_eq!(shown("frame_generation"), "default (off)");
}

// --- Apply, Undo, restart, exit ---

/// Apply, Undo and Apply and restart work from every page, whatever is picked on it.
#[test]
fn the_bars_actions_work_from_every_page() {
    let p = play("actions", "[picture]\nupscaler_sharpening = 0.3\n");
    press(TOGGLE);
    let pick = || {
        turn_to(1);
        go_to(label("upscaler_sharpening"));
        press(RIGHT);
    };
    for tab in PAGES {
        pick();
        turn_to(tab);
        let bar = view().actions;
        assert_eq!((bar.len(), bar[0].count, bar[0].on, bar[2].on), (3, 1, true, true), "tab {tab}");
        press(UNDO);
        assert_eq!(view().actions[0].count, 0, "tab {tab}");
        assert!(p.file().contains("upscaler_sharpening = 0.3"));
    }
    for (tab, to) in PAGES.into_iter().zip(["0.4", "0.5", "0.6", "0.7", "0.8"]) {
        pick();
        turn_to(tab);
        press(APPLY);
        assert_eq!(view().actions[0].count, 0);
        assert!(p.file().contains(&format!("upscaler_sharpening = {to}\n")), "tab {tab}: {}", p.file());
    }
    // Nothing waits for a restart: its button is dim, and pressing it only says so.
    assert!(!view().actions[1].on);
    press(RESTART);
    assert!(view().dialog.is_none() && view().note.is_some());
    // One that the next start takes: it asks, then applies and restarts.
    turn_to(2);
    go_to(label("rt_local_shadows"));
    press(RIGHT);
    turn_to(0);
    assert!(view().actions[1].on);
    press(RESTART);
    assert_eq!(view().dialog.unwrap().buttons, ["Restart", "Stay"]);
    assert!(!RESTARTED.load(Relaxed));
    press(CONFIRM);
    assert!(RESTARTED.load(Relaxed) && !menu_open());
    assert!(p.file().contains("rt_local_shadows = ") && !p.file().contains("rt_local_shadows = default"), "{}", p.file());
}

/// Closing with changes waiting asks: Stay (and B) keeps the menu open, Discard drops them, Apply writes them.
#[test]
fn closing_with_changes_waiting_asks() {
    let p = play("close", "[picture]\nupscaler_sharpening = 0.3\n");
    let pick = || {
        press(TOGGLE);
        go_to(label("upscaler_sharpening"));
        press(RIGHT);
        press(BACK);
        let d = view().dialog.expect("the question");
        assert_eq!((d.buttons.len(), d.at, d.danger), (3, 0, false));
    };
    pick();
    press(BACK);
    assert!(menu_open() && view().dialog.is_none() && view().actions[0].count == 1);
    press(TOGGLE);
    press(LEFT);
    assert_eq!(view().dialog.unwrap().at, 2, "round to Stay");
    press(CONFIRM);
    assert!(menu_open() && view().actions[0].count == 1);
    press(BACK);
    press(RIGHT);
    press(CONFIRM);
    assert!(!menu_open(), "discarded");
    assert!(p.file().contains("upscaler_sharpening = 0.3"));
    pick();
    press(CONFIRM);
    assert!(!menu_open(), "applied");
    assert!(p.file().contains("upscaler_sharpening = 0.4"));
    // Nothing waits: B closes at once.
    press(TOGGLE);
    press(BACK);
    assert!(!menu_open());
}

/// "Back to the game" leaves the game's pause menu too: at once, or once the question about the changes is answered. Closed
/// with B or F10 the pause menu stays.
#[test]
fn back_to_the_game_leaves_the_pause_menu_after_the_question_too() {
    let _p = play("return", "[picture]\nupscaler_sharpening = 0.3\n");
    let asked = || LEFT_PAUSE.load(Relaxed);
    let before = asked();
    let back = || {
        turn_to(0);
        go_to("Back to the game");
        press(CONFIRM);
    };
    let change = || {
        press(TOGGLE);
        turn_to(1);
        go_to(label("upscaler_sharpening"));
        press(RIGHT);
    };
    press(TOGGLE);
    back();
    assert_eq!((menu_open(), asked() - before), (false, 1));
    change();
    back();
    assert!(menu_open() && view().dialog.is_some() && asked() - before == 1, "asks first");
    press(CONFIRM);
    assert_eq!((menu_open(), asked() - before), (false, 2), "applied");
    change();
    back();
    press(RIGHT);
    press(CONFIRM);
    assert_eq!((menu_open(), asked() - before), (false, 3), "discarded");
    change();
    press(BACK);
    press(RIGHT);
    press(CONFIRM);
    press(TOGGLE);
    press(TOGGLE);
    assert_eq!((menu_open(), asked() - before), (false, 3), "closed over the pause menu");
}

/// C3RUMBLE and C3EXIT: the Game page's Controller rumble takes `settings.ini`'s value at the start, steps by ten
/// with Left and Right and is written at once into `[game]`; Exit game asks once more, then ends the game.
#[test]
fn the_game_page_sets_rumble_and_exits() {
    let p = play("rumble", "[picture]\nreflex = on\n\n[game]\nrumble = 70\n");
    press(TOGGLE);
    turn_to(0);
    assert_eq!(labels(), ["Back to the game", "Controller rumble", "Restart the game", "Exit game"]);
    let rumble = || match control("Controller rumble") {
        Control::Slider { text, share } => (text, (share * 100.0).round() as u32),
        other => panic!("{other:?}"),
    };
    assert_eq!(rumble(), ("70 %".into(), 70), "the file's");
    press(DOWN);
    press(RIGHT);
    assert_eq!(rumble().1, 80);
    press(LEFT);
    press(LEFT);
    assert_eq!(rumble().1, 60);
    assert_eq!(view().actions[0].count, 0, "nothing waits for Apply");
    let text = p.file();
    assert!(text.contains("[game]\nrumble = 60\n") && text.matches("rumble").count() == 1, "{text}");
    go_to("Exit game");
    press(CONFIRM);
    let d = view().dialog.unwrap();
    assert_eq!((d.buttons[0].as_str(), d.danger), ("Exit game", true));
    assert!(menu_open() && !EXITED.load(Relaxed));
    press(CONFIRM);
    assert!(!menu_open() && EXITED.load(Relaxed));
}

/// (C3RUMBLE) Steps land on the tens, from 0 to 100.
#[test]
fn rumble_steps_by_ten_percent() {
    assert_eq!(rumble_step(100, 1), 100);
    assert_eq!(rumble_step(100, -1), 90);
    assert_eq!(rumble_step(0, -1), 0);
    assert_eq!(rumble_step(0, 1), 10);
    assert_eq!(rumble_step(75, 1), 90, "a value between tens: to the next ten past the nearest");
    assert_eq!(rumble_step(33, -1), 20);
}

/// Opened from the game (an entry of its pause menu): the button that asked does nothing in the menu until it is let
/// go, and the title gets nothing after the menu closes until all is.
#[test]
fn what_is_held_counts_neither_in_the_menu_nor_after_it() {
    let _p = play("held", "");
    open_menu();
    assert!(menu_open());
    assert!(input(BACK, true) && input(BACK, true), "held since before");
    assert!(menu_open());
    input(0, false);
    assert!(input(BACK, true));
    assert!(!menu_open());
    assert!(input(BACK, true), "still held: the title gets none of it");
    assert!(!input(0, false) && !input(BACK, true), "let go: the title's again");
}

// --- The add-ons ---

static SAW: Mutex<Vec<String>> = Mutex::new(Vec::new());

fn saw(what: String) {
    SAW.lock().unwrap().push(what);
}

/// Switched at once, with a page.
struct Radio;
static RADIO: Info = Info {
    id: "test-radio",
    name: "Radio",
    line: "Plays music.",
    about: "Music in the car.",
    icon: Icon::Music,
    on: false,
    env: None,
    live: true,
    builds: &[],
};

impl Addon for Radio {
    fn info(&self) -> &'static Info {
        &RADIO
    }
    unsafe fn install(&self, _: &Title<'_>) -> Result<(), String> {
        Ok(())
    }
    fn set(&self, on: bool) {
        saw(format!("set {on}"));
    }
    fn status(&self) -> Option<(String, Tone)> {
        Some(("Signed in".into(), Tone::Good))
    }
    fn button(&self) -> (&'static str, Option<usize>) {
        ("Open it", Some(1))
    }
    fn rows(&self) -> Vec<(Row, About)> {
        let volume = Control::Slider { text: "50 %".into(), share: 0.5 };
        [("Volume", volume), ("Open it", Control::Button("Open".into()))]
            .map(|(label, control)| (Row { label: label.into(), control, ..Row::default() }, About::default()))
            .into()
    }
    fn press(&self, row: usize, press: Press) -> Option<String> {
        saw(format!("{row} {press:?}"));
        if row == 1 {
            larp_addon::close_menu();
        }
        Some("Done.".into())
    }
}

/// Switched at the next start, without a page.
struct Mirrors;
static MIRRORS: Info = Info {
    id: "test-mirrors",
    name: "Mirrors",
    line: "Mirrors work.",
    about: "",
    icon: Icon::Eye,
    on: true,
    env: None,
    live: false,
    builds: &[],
};

impl Addon for Mirrors {
    fn info(&self) -> &'static Info {
        &MIRRORS
    }
    fn section(&self) -> &'static str {
        "In the car"
    }
    unsafe fn install(&self, _: &Title<'_>) -> Result<(), String> {
        Ok(())
    }
}

/// One with a menu of its own, which a key opens.
struct Own(&'static Info, Mutex<u8>);

const fn own(id: &'static str, name: &'static str) -> Info {
    Info { id, name, line: "", about: "", icon: Icon::Eye, on: true, env: None, live: false, builds: &[] }
}
static TRAINER: Own = Own(&own("test-trainer", "Trainer"), Mutex::new(0x73));
static SEATS: Own = Own(&own("test-seats", "Seats"), Mutex::new(0x78));

impl Addon for Own {
    fn info(&self) -> &'static Info {
        self.0
    }
    unsafe fn install(&self, _: &Title<'_>) -> Result<(), String> {
        Ok(())
    }
    fn opens(&self) -> Option<Opens> {
        let pad = vec![Cap::Pad(PadKey::Rb), Cap::Pad(PadKey::Left)];
        Some(Opens { key: Some(*self.1.lock().unwrap()), default: 0x73, pad, ..Opens::default() })
    }
    fn set_key(&self, key: u8) -> Result<(), String> {
        if key == b'0' {
            return Err("it is a digit".into());
        }
        *self.1.lock().unwrap() = key;
        Ok(())
    }
    fn button(&self) -> (&'static str, Option<usize>) {
        ("Open menu", Some(0))
    }
    fn rows(&self) -> Vec<(Row, About)> {
        vec![(Row { label: "Open its menu".into(), control: Control::Button("Open".into()), ..Row::default() }, About::default())]
    }
}

fn addons(p: &Play) {
    put_in(p, &[&Radio, &Mirrors]);
}

fn put_in(p: &Play, addons: &[&'static dyn Addon]) {
    larp_addon::start(addons, &p.file(), &p.dir);
    // SAFETY: neither hooks anything.
    unsafe { larp_addon::install(&Title { hash: "", base: 0, len: 0, folder: &p.dir, data: &p.dir, title_data: &p.dir, cache: &p.dir }) };
    SAW.lock().unwrap().clear();
}

/// The key that opens an add-on's menu: the same caps in every row of the list, the row that changes it on its page and in
/// the Controls tab, and no key twice.
#[test]
fn the_key_that_opens_an_addons_menu_is_shown_alike_and_changed() {
    let p = play("openers", "");
    put_in(&p, &[&TRAINER, &Radio, &SEATS]);
    let key = |name: &str| Cap::Key(name.into());
    // Asks for a key, lets the Enter go, presses `vk` and lets that go; what is said then.
    let give = |vk: u8| {
        press(CONFIRM);
        assert!(super::capturing());
        super::capture(&[], false);
        super::capture(&[vk], false);
        super::capture(&[], false);
        // (A poll with nothing held: the menu takes no press before that.)
        input(0, false);
        settle();
        assert!(!super::capturing() && menu_open());
        view().note.unwrap()
    };
    press(TOGGLE);
    turn_to(3);
    settle();
    let v = view();
    assert_eq!((&v.rows[0].keys, &v.rows[2].keys), (&vec![key("F4")], &vec![key("F9")]));
    assert!(v.rows[1].keys.is_empty(), "no menu of its own");
    assert!(v.about.facts.iter().any(|f| f.0 == "Opens with" && f.1 == "F4, or RB + D-pad left"), "{:?}", v.about.facts);
    // Its page: the switch, the key, then its own rows.
    press(CONFIRM);
    settle();
    let v = view();
    assert_eq!(v.rows.iter().map(|r| r.label.as_str()).collect::<Vec<_>>(), ["Switched on", "Opens with", "Open its menu"]);
    press(DOWN);
    assert!(view().about.facts.iter().any(|f| f.0 == "On a controller" && f.1 == "RB + D-pad left"));
    press(CONFIRM);
    assert!(matches!(view().rows[1].control, Control::Keys { waiting: true, .. }));
    super::capture(&[], false);
    super::capture(&[0x1B], false);
    super::capture(&[], false);
    input(0, false);
    assert_eq!(view().note.unwrap().0, "Trainer: not changed.");
    // Not another add-on's, not larp's, not a function's, not a mouse button; then a free one, at once.
    for (vk, why) in [(0x78, "F9 opens Seats"), (0x72, "F3 is larp's own"), (b'E', "E is \"Interact"), (0x01, "Mouse1 cannot open a menu")] {
        let (told, tone) = give(vk);
        assert!(told.starts_with("Trainer: not changed (") && told.contains(why) && tone == Tone::Bad, "{told}");
    }
    assert_eq!(give(b'0').0, "Trainer: not changed (it is a digit).", "the add-on's own no");
    assert_eq!(give(0x77), ("Trainer: F8.".into(), Tone::Good));
    assert!(matches!(&view().rows[1].control, Control::Keys { caps, waiting: false } if *caps == [key("F8")]));
    press(BACK);
    assert_eq!(view().rows[0].keys, [key("F8")]);
    // The Controls tab has the same rows; a function takes none of their keys.
    turn_to(4);
    settle();
    let v = view();
    let at = v.rows.iter().position(|r| r.section.as_deref() == Some("The add-ons' menus")).unwrap();
    assert_eq!((v.rows[at].label.as_str(), v.rows[at + 1].label.as_str()), ("Trainer", "Seats"));
    assert!(matches!(&v.rows[at].control, Control::Keys { caps, .. } if *caps == [key("F8")]));
    press(HOME);
    let (told, tone) = give(0x77);
    assert!(told.ends_with("not changed (F8 opens Trainer).") && tone == Tone::Bad, "{told}");
}

/// Rows that come and go above the cursor do not move it to another row's press.
#[test]
fn the_cursor_stays_on_its_row_when_an_addons_page_changes() {
    let row = |section: Option<&str>, label: &str, control: Control| {
        (Row { section: section.map(Into::into), label: label.into(), control, ..Row::default() }, About::default())
    };
    let told = || Control::Text("Done".into(), Tone::Good);
    let press = || Control::Button("Do".into());
    let steps = [row(Some("Set up"), "Key", told()), row(None, "Page", press()), row(None, "Paste", press()), row(None, "Player", told())];
    let search = [row(Some("Search"), "Search", told()), row(None, "Page", press())];
    let was: Vec<_> = steps.iter().chain(&search).cloned().collect();
    let done: Vec<_> = steps.iter().filter(|r| r.0.control == told()).chain(&search).cloned().collect();
    let at = |i| same_row(&was, i, &done);
    assert_eq!([0, 1, 2, 3, 4, 5].map(at), [Some(0), Some(0), Some(0), Some(1), Some(2), Some(3)]);
    assert_eq!((same_row(&was, 5, &search), same_row(&was, 2, &search)), (Some(1), None));
}

#[test]
fn an_addons_switch_waits_for_apply_and_its_page_takes_its_presses() {
    let p = play("addons", "[picture]\nreflex = on\n");
    addons(&p);
    press(TOGGLE);
    turn_to(3);
    let v = view();
    assert_eq!(v.rows.iter().map(|r| r.label.as_str()).collect::<Vec<_>>(), ["Radio", "Mirrors"]);
    assert_eq!((v.rows[0].sub.as_str(), v.rows[0].sub_tone), ("Signed in · Plays music.", Tone::Good));
    assert_eq!((&v.rows[0].control, &v.rows[1].control), (&Control::Switch(false), &Control::Switch(true)));
    assert_eq!((&v.rows[0].section, v.rows[1].section.as_deref()), (&None, Some("In the car")));
    assert_eq!((&v.rows[0].button, &v.rows[1].button), (&None, &None), "off, and without a page");
    // Right: on, but it waits; a live one needs no restart.
    press(RIGHT);
    let v = view();
    assert_eq!((&v.rows[0].control, v.rows[0].changed, v.tabs[3].changed), (&Control::Switch(true), true, true));
    assert_eq!((v.actions[0].count, v.actions[1].on, v.rows[0].badge.is_some()), (1, false, false));
    assert!(!larp_addon::choice("test-radio").unwrap().on && SAW.lock().unwrap().is_empty());
    // The other has no page: A throws its switch, which waits for a restart.
    press(DOWN);
    press(CONFIRM);
    let v = view();
    assert_eq!((&v.rows[1].control, v.actions[0].count, v.actions[1].on), (&Control::Switch(false), 2, true));
    assert_eq!(v.rows[1].badge.as_ref().unwrap().0, "restart");
    press(BACK);
    assert_eq!(view().dialog.unwrap().title, "Apply the changes?");
    press(BACK);
    press(UNDO);
    assert_eq!((view().actions[0].count, control("Radio"), control("Mirrors")), (0, Control::Switch(false), Control::Switch(true)));
    // Applied: in the file, and the live one set at once.
    press(HOME);
    press(RIGHT);
    press(APPLY);
    settle();
    assert_eq!(*SAW.lock().unwrap(), ["set true"]);
    let c = larp_addon::choice("test-radio").unwrap();
    assert!(c.on && c.running);
    assert!(p.file().contains("[addons]\n") && p.file().contains("addon_test_radio = on\n"), "{}", p.file());
    assert_eq!((control("Radio"), view().actions[0].count), (Control::Switch(true), 0));
    // A opens its page; B and the crumb go back to the list.
    press(CONFIRM);
    let v = view();
    assert_eq!((v.title.as_str(), v.crumb.as_deref()), ("Radio", Some("Addons")));
    assert_eq!(labels(), ["Switched on", "Volume", "Open it"]);
    press(BACK);
    assert_eq!((view().title.as_str(), view().crumb), ("Addons", None));
    press(CONFIRM);
    assert_eq!(view().rows.len(), 3);
    SAW.lock().unwrap().clear();
    press(DOWN);
    press(RIGHT);
    settle();
    assert_eq!(*SAW.lock().unwrap(), ["0 More"]);
    assert_eq!(view().note.unwrap().0, "Done.");
    // Its slider by the mouse: only the last place waits for the thread.
    put_hits(vec![hit(0.0, 20.0, 100.0, 40.0, Hot::Track { row: 1, x0: 0.0, x1: 100.0 })]);
    mouse([10.0, 30.0], false, false);
    mouse([20.0, 30.0], true, false);
    mouse([75.0, 90.0], true, false);
    mouse([75.0, 90.0], false, false);
    settle();
    assert_eq!(*SAW.lock().unwrap(), ["0 More", "0 To(0.75)"]);
    // A row that opens something of its own closes the menu.
    press(DOWN);
    press(CONFIRM);
    settle();
    assert_eq!(SAW.lock().unwrap().last().unwrap(), "1 Do");
    assert!(!menu_open());
}

/// The button beside an add-on's switch, by its key and by a click: here one that opens something of its own.
#[test]
fn an_addons_button_does_what_its_row_says() {
    let p = play("addon-button", "[addons]\naddon_test_radio = on\n");
    addons(&p);
    press(TOGGLE);
    turn_to(3);
    let v = view();
    assert_eq!((v.rows[0].button.as_deref(), &v.rows[1].button), (Some("Open it"), &None));
    let told: Vec<&str> = v.hints.iter().map(|h| h.text.as_str()).collect();
    assert!(told.contains(&"Settings") && told.contains(&"Open it"), "{told:?}");
    press(DOWN);
    press(BUTTON);
    settle();
    assert!(menu_open() && SAW.lock().unwrap().is_empty(), "the other has none");
    press(HOME);
    press(BUTTON);
    settle();
    assert_eq!((SAW.lock().unwrap().last().unwrap().as_str(), menu_open()), ("1 Do", false));
    // By the mouse: the button, not the switch behind it nor the row's page.
    press(TOGGLE);
    view();
    put_hits(vec![hit(0.0, 20.0, 400.0, 60.0, Hot::Row(0)), hit(200.0, 25.0, 280.0, 55.0, Hot::Press(0))]);
    mouse([10.0, 40.0], false, false);
    mouse([240.0, 40.0], true, false);
    settle();
    assert_eq!((SAW.lock().unwrap().len(), menu_open()), (2, false));
}

/// The file's switches of add-ons are none of the unknown keys, nor is the mod menu's of older versions.
#[test]
fn the_addons_keys_are_known() {
    let p = play("keys", "");
    assert!(super::addon_key("addon_zrox") && !super::addon_key("rumble"));
    addons(&p);
    assert!(super::addon_key("addon_test_radio") && !super::addon_key("addon_radio"));
}

// --- The mouse ---

#[test]
fn the_mouse_picks_clicks_and_scrolls() {
    let p = play("mouse", "[picture]\nupscaler_sharpening = 0.3\n");
    press(TOGGLE);
    let limit = view().rows.iter().position(|r| r.label == label("upscaler_sharpening")).unwrap();
    let stand = || {
        view();
        put_hits(vec![
            hit(0.0, 0.0, 100.0, 20.0, Hot::Row(0)),
            hit(0.0, 20.0, 100.0, 40.0, Hot::Row(limit)),
            hit(60.0, 20.0, 80.0, 40.0, Hot::Less(limit)),
            hit(80.0, 20.0, 100.0, 40.0, Hot::More(limit)),
            hit(0.0, 100.0, 20.0, 120.0, Hot::Tab(0)),
            hit(40.0, 100.0, 60.0, 120.0, Hot::Action(2)),
            hit(110.0, 0.0, 120.0, 200.0, Hot::Bar { y0: 0.0, y1: 200.0 }),
        ]);
    };
    stand();
    // Lying there when the menu opened it picks nothing; moved, it does; the keys go on from there and the pointer
    // lying still does not take the cursor back.
    mouse([10.0, 30.0], false, false);
    assert_eq!(view().cursor, 0);
    mouse([11.0, 30.0], false, false);
    assert_eq!(view().cursor, limit);
    press(UP);
    mouse([11.0, 30.0], false, false);
    assert_eq!(view().cursor, limit - 1);
    // The arrows change the value, a click on the row opens its list; a click beside it closes it.
    mouse([90.0, 30.0], true, false);
    mouse([90.0, 30.0], false, false);
    assert_eq!((shown("upscaler_sharpening").as_str(), view().cursor), ("0.4", limit));
    mouse([70.0, 30.0], true, false);
    mouse([70.0, 30.0], false, false);
    assert_eq!(shown("upscaler_sharpening"), "0.3");
    mouse([10.0, 30.0], true, false);
    assert_eq!(view().values.unwrap().set, 4);
    mouse([10.0, 30.0], false, false);
    // What stood there before the list opened is not clicked through it.
    mouse([90.0, 30.0], true, false);
    mouse([90.0, 30.0], false, false);
    assert!(view().values.is_none());
    assert_eq!(shown("upscaler_sharpening"), "0.3");
    // A value of the list.
    mouse([10.0, 30.0], true, false);
    view();
    put_hits(vec![hit(0.0, 0.0, 50.0, 10.0, Hot::Value(6))]);
    mouse([10.0, 5.0], false, false);
    assert_eq!(view().values.unwrap().at, 6, "the pointer picks it");
    mouse([10.0, 5.0], true, false);
    mouse([10.0, 5.0], false, false);
    assert_eq!(shown("upscaler_sharpening"), "0.5");
    // The wheel scrolls the list, two rows a notch; the bar goes where the pointer is, also past its edge.
    stand();
    scrolls();
    assert_eq!(wheel(-3), Some(0));
    mouse([10.0, 5.0], false, false);
    assert_eq!(scrolls(), (6.0, None));
    mouse([115.0, 50.0], true, false);
    assert_eq!(scrolls(), (0.0, Some(0.25)));
    mouse([300.0, 150.0], true, false);
    assert_eq!(scrolls(), (0.0, Some(0.75)));
    mouse([300.0, 150.0], false, false);
    // The bar's Undo.
    mouse([50.0, 110.0], true, false);
    mouse([50.0, 110.0], false, false);
    assert_eq!(shown("upscaler_sharpening"), "0.3");
    // A tab; what stood on the page before is nowhere on the new one.
    mouse([5.0, 110.0], true, false);
    mouse([5.0, 110.0], false, false);
    assert_eq!(view().tab, 0);
    mouse([90.0, 30.0], true, false);
    mouse([90.0, 30.0], false, false);
    assert_eq!((view().tab, view().cursor, view().dialog), (0, 0, None));
    // The right button is back; held on, the title gets none of it.
    assert!(mouse([90.0, 30.0], false, true));
    assert!(!menu_open());
    assert!(mouse([90.0, 30.0], false, true) && !mouse([90.0, 30.0], false, false));
    assert_eq!(wheel(1), None, "closed: the wheel is the game's");
    assert!(p.file().contains("upscaler_sharpening = 0.3"));
}

/// The rumble's track follows the button held on it, and only that.
#[test]
fn a_track_is_dragged() {
    let _p = play("drag", "[game]\nrumble = 100\n");
    press(TOGGLE);
    turn_to(0);
    put_hits(vec![hit(100.0, 20.0, 200.0, 40.0, Hot::Track { row: 1, x0: 100.0, x1: 200.0 })]);
    let rumble = || control("Controller rumble");
    let at = |n: u32| Control::Slider { text: format!("{n} %"), share: n as f32 / 100.0 };
    mouse([130.0, 30.0], false, false);
    mouse([131.0, 30.0], true, false);
    assert_eq!((rumble(), view().cursor), (at(30), 1));
    mouse([500.0, 300.0], true, false);
    assert_eq!(rumble(), at(100));
    mouse([170.0, 0.0], true, false);
    assert_eq!(rumble(), at(70));
    mouse([170.0, 0.0], false, false);
    mouse([120.0, 30.0], false, false);
    assert_eq!(rumble(), at(70), "let go");
}

// --- The start ---

#[test]
fn the_start_menu_opens_once_the_pipeline_hold_lets_go() {
    // Holding: never.
    assert!(!start_due(true, true, true));
    // The hold seen and over: yes; the start screen up with no hold: yes.
    assert!(start_due(false, true, false));
    assert!(start_due(false, false, true));
    // Neither seen yet (the title's intro): no.
    assert!(!start_due(false, false, false));
}

/// Enter game's presses: none while the pipelines hold or the key that picked it is down, then A again and again until
/// the title leaves its screen.
#[test]
fn enter_game_presses_until_the_title_screen_is_left() {
    let t0 = Instant::now();
    let at = |ms: u64| t0 + Duration::from_millis(ms);
    let mut p = Presses::default();
    let hold = Signs { hold: true, player: true, ..Signs::default() };
    assert_eq!((p.step(hold, at(0)), p.step(hold, at(5_000))), (Ok(false), Ok(false)), "a key during the hold ends nothing");
    let held = Signs { player: true, ..Signs::default() };
    assert_eq!(p.step(held, at(6_000)), Ok(false));
    // Down 0.25 s, up until 1.5 s after it, and again.
    let free = Signs::default();
    let mut downs = Vec::new();
    let mut was = false;
    for ms in (6_100..10_700).step_by(4) {
        let down = p.step(free, at(ms)).unwrap();
        if down != was {
            downs.push(ms - 6_100);
        }
        was = down;
    }
    assert_eq!(downs, [0, 252, 1_500, 1_752, 3_000, 3_252, 4_500], "the edges of the presses");
    assert_eq!(p.count, 4);
    assert_eq!(p.step(Signs { left: true, ..free }, at(11_000)), Err(End::Left));
}

#[test]
fn enter_games_presses_stop_for_the_player_a_menu_and_the_time() {
    let t0 = Instant::now();
    let at = |ms: u64| t0 + Duration::from_millis(ms);
    let begun = || {
        let mut p = Presses::default();
        assert_eq!(p.step(Signs::default(), t0), Ok(true));
        p
    };
    assert_eq!(begun().step(Signs { player: true, ..Signs::default() }, at(100)), Err(End::Player));
    assert_eq!(begun().step(Signs { taken: true, ..Signs::default() }, at(100)), Err(End::Taken));
    assert_eq!(begun().step(Signs::default(), at(60_000)), Err(End::Time));
    // In play already: not one press.
    assert_eq!(Presses::default().step(Signs { left: true, ..Signs::default() }, t0), Err(End::Left));
}

// --- The controls ---

#[test]
fn the_controls_tab_lists_every_group_and_the_mouse() {
    let _p = play("controls", "");
    press(TOGGLE);
    turn_to(4);
    let v = view();
    let heads: Vec<&str> = v.rows.iter().filter_map(|r| r.section.as_deref()).collect();
    assert_eq!(heads, [bindings::GROUP_TITLES.as_slice(), &["Mouse", "Defaults"]].concat());
    let functions: usize = (0..bindings::GROUP_TITLES.len()).map(|g| bindings::functions(g).len()).sum();
    assert_eq!(v.rows.len(), functions + bindings::mouse_settings().len() + 1);
    assert!(v.rows.iter().all(|r| !r.label.is_empty()));
    let keys = v.rows.iter().filter(|r| matches!(&r.control, Control::Keys { caps, waiting: false } if caps.len() == 1)).count();
    assert_eq!(keys, functions);
    // The mouse's: numbers along a track, off and on a switch, three a choice.
    assert!(matches!(control("Mouse sensitivity"), Control::Slider { .. }));
    assert!(matches!(control("Invert up and down"), Control::Switch(_)));
    assert!(matches!(control("Vehicle camera swings back"), Control::Choice { count: 3, .. }));
    // Reset asks.
    go_to("Reset keys and mouse");
    press(CONFIRM);
    assert_eq!(view().dialog.unwrap().buttons, ["Reset", "Stay"]);
    press(BACK);
    // A on a function waits for a key; Esc keeps the old one, and nothing reaches the menu until all is let go.
    press(HOME);
    press(CONFIRM);
    assert!(super::capturing());
    assert!(matches!(view().rows[0].control, Control::Keys { waiting: true, .. }));
    super::capture(&[], false);
    super::capture(&[0x1B], false);
    assert!(super::capturing(), "until it is let go");
    assert!(view().note.unwrap().0.ends_with("not changed."));
    super::capture(&[], false);
    assert!(!super::capturing() && menu_open());
}

#[test]
fn a_capture_waits_for_a_fresh_key_and_esc_or_b_keeps_the_old_one() {
    const ENTER: u8 = 0x0D;
    const ESCAPE: u8 = 0x1B;
    const F10: u8 = 0x79;
    let mut c = Capture::new(Of::Function(0, 3));
    assert_eq!(c.look(&[ENTER], false), Got::Waiting, "the Enter that asked binds nothing");
    assert_eq!(c.look(&[ENTER], false), Got::Waiting);
    assert_eq!(c.look(&[], false), Got::Waiting);
    assert_eq!(c.look(&[ENTER], false), Got::Key(ENTER), "Enter again, once let go, is a key");
    let after = |first: &[u8], down: &[u8], cancel| {
        let mut c = Capture::new(Of::Function(0, 3));
        c.look(first, false);
        c.look(down, cancel)
    };
    assert_eq!(after(&[ENTER], &[ENTER, b'K'], false), Got::Key(b'K'));
    assert_eq!(after(&[], &[ESCAPE], false), Got::Cancelled);
    assert_eq!(after(&[], &[], true), Got::Cancelled, "the pad's B");
    assert_eq!(after(&[], &[F10], false), Got::Refused(F10));
    assert_eq!(after(&[], &[0x01], false), Got::Key(0x01), "a mouse button");
}

// --- The trainer's keys ---

/// The trainer's keys as they are linked: `(what it does, key)`, in the file's order.
fn trainer_keys() -> Vec<(String, String)> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let files = ["Addons/zrox/zrox.toml"].map(|f| root.join(f));
    let text = files.iter().find_map(|f| std::fs::read_to_string(f).ok()).expect("the trainer's settings");
    let mut out = Vec::new();
    let mut in_keys = false;
    for line in text.lines().map(str::trim) {
        if line.starts_with('[') {
            in_keys = line == "[keys]";
        } else if let Some((action, key)) = line.split_once('=').filter(|_| in_keys && !line.starts_with('#')) {
            out.push((action.trim().to_owned(), key.trim().trim_matches('"').to_owned()));
        }
    }
    out
}

/// The user's choice (2026-12-06): every hotkey of the trainer but its menu's is off until set in the menu. That key is
/// none of ours by default, nor larp's (F1, F6 and F10 its menu, F3 its panel, F7 its capture): the trainer reads the
/// title's keyboard table, which gets no key while one of our menus has the input.
#[test]
fn the_trainers_hotkeys_are_off_but_the_menus() {
    let keys = trainer_keys();
    assert!(keys.len() >= 10 && keys.contains(&("menu".into(), "F4".into())), "{keys:?}");
    assert!(keys.iter().all(|(action, key)| key == "none" || action == "menu"), "{keys:?}");
    let ours: Vec<String> = bindings::used().into_iter().map(|(k, _)| larp_controls::config::key_name(k)).collect();
    assert!(ours.iter().any(|k| k == "Space") && ours.iter().any(|k| k == "W"), "{ours:?}");
    assert!(!ours.iter().any(|k| k == "F4"), "{ours:?}");
}

#[test]
fn a_long_default_is_said_beside_the_list() {
    let _p = play("brief", "");
    press(TOGGLE);
    turn_to(1);
    go_to(label("upscaler"));
    let v = view();
    assert!(matches!(&v.rows[v.cursor].control, Control::Choice { text, .. } if text == "default"));
    assert!(v.about.facts.iter().any(|f| f.0 == "Default" && f.1.starts_with("DLSS where")), "{:?}", v.about.facts);
    go_to(label("upscaler_mode"));
    let v = view();
    assert!(matches!(&v.rows[v.cursor].control, Control::Choice { text, .. } if text.starts_with("default (")));
}

/// C3DLAA: a file may name the native render `dlaa`; the file keeps what it said, and picking it writes `native`.
#[test]
fn a_native_render_may_be_called_dlaa() {
    let p = play("dlaa", "[picture]\nupscaler_mode = DLAA\n");
    press(TOGGLE);
    turn_to(1);
    go_to(label("upscaler_mode"));
    let v = view();
    // (No upscaler answers in a test: the name without either's.)
    assert!(matches!(&v.rows[v.cursor].control, Control::Choice { text, .. } if text == larp_gpu::dlss::native_name()));
    assert!(v.about.text.contains("DLAA"), "{:?}", v.about.text);
    assert!(p.file().contains("upscaler_mode = DLAA"));
    let native = SETTINGS.iter().find(|s| s.key == "upscaler_mode").unwrap();
    assert_eq!(["dlaa", "Native", "1"].map(|v| super::parse(native, v)), [Some(Some(0)); 3]);
    assert_eq!(super::parse(native, "fxaa"), None);
}
