//! What our input modules asked of the main tree's other crates
//! (`victory_gpu`, `victory_core`, `victory_loader`), answered with larp's
//! parts or left for a later line (docs/topics/core3-additions.md, "Our input on
//! core 3"):
//!
//! * [`menu`]: larp's F10 settings menu takes the place of ours. F10, and
//!   our F1 and F6, open and close it; while it is
//!   open it has every key and button and the mouse. Its Controls page waits for keys in
//!   [`menu::input`]; the Z-ROX add-on's page can open the mod menu ([`ask_mod_menu`]).
//! * F3 goes through larp's stats: off, minimal, standard, full.
//! * While larp makes the title's pipelines the title gets no input
//!   (`larp_gpu::pipeline::holding_input`), as larp's own input has it.
//! * [`benchrun`]: the benchmark's input block (C3BENCH wires it).
//! * [`settings`]: the `VICTORY_` switches from the environment and from
//!   `settings.toml` in the data folder, as `victory run` gave them.

use std::sync::atomic::{AtomicBool, Ordering};

/// Our settings menu, served by larp's F10 menu.
pub(crate) mod menu {
    use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
    use std::time::Instant;

    use crate::settings as larp;

    /// The menu, or larp's pipeline hold, took the last poll's input.
    static TAKEN: AtomicBool = AtomicBool::new(false);

    /// Whether the menu (or larp's hold at the title's menu) has the input.
    pub(crate) fn open() -> bool {
        TAKEN.load(Ordering::Relaxed)
    }

    /// The pad's buttons (GameInput bits).
    const UP: u32 = 0x40;
    const DOWN: u32 = 0x80;
    const LEFT: u32 = 0x100;
    const RIGHT: u32 = 0x200;
    const A: u32 = 0x4;
    const B: u32 = 0x8;
    const MENU: u32 = 0x1;
    const VIEW: u32 = 0x2;
    const X: u32 = 0x10;
    const Y: u32 = 0x20;
    const LB: u32 = 0x400;
    const RB: u32 = 0x800;

    /// The actions `buttons` and the virtual keys `keys` hold in larp's
    /// menu (docs/topics/controls.md "The F10 menu" has the table).
    pub(crate) fn held(buttons: u32, keys: &[u8]) -> u32 {
        // C3MENU2, C3MENU3: Space picks as Enter does; F applies (the user, 2026-12-06), R applies and
        // restarts, Z undoes; Q and E turn the tabs as the shoulders do.
        const KEYS: [(u8, u32); 21] = [
            (0x79, larp::TOGGLE),
            (0x70, larp::TOGGLE),
            (0x75, larp::TOGGLE),
            (0x26, larp::UP),
            (0x28, larp::DOWN),
            (0x25, larp::LEFT),
            (0x27, larp::RIGHT),
            (0x0D, larp::CONFIRM),
            (0x1B, larp::BACK),
            (0x21, larp::PAGE_UP),
            (0x22, larp::PAGE_DOWN),
            (0x23, larp::END),
            (0x24, larp::HOME),
            (0x20, larp::CONFIRM),
            (b'F', larp::APPLY),
            (b'R', larp::RESTART),
            (b'Z', larp::UNDO),
            (b'M', larp::BUTTON),
            (b'Q', larp::PREV_PAGE),
            (b'E', larp::NEXT_PAGE),
            (TAB, larp::NEXT_PAGE),
        ];
        const BUTTONS: [(u32, u32); 12] = [
            (UP, larp::UP),
            (DOWN, larp::DOWN),
            (LEFT, larp::LEFT),
            (RIGHT, larp::RIGHT),
            (A, larp::CONFIRM),
            (B, larp::BACK),
            (LB, larp::PREV_PAGE),
            (RB, larp::NEXT_PAGE),
            (X, larp::APPLY),
            (Y, larp::RESTART),
            (VIEW, larp::UNDO),
            (MENU, larp::BUTTON),
        ];
        const TAB: u8 = 0x09;
        // Shift+Tab: the tab before.
        if keys.contains(&TAB) && keys.iter().any(|k| matches!(k, 0x10 | 0xA0 | 0xA1)) {
            return larp::PREV_PAGE;
        }
        let keys = KEYS.iter().filter(|(vk, _)| keys.contains(vk)).fold(0, |all, (_, a)| all | a);
        BUTTONS.iter().filter(|(bit, _)| buttons & bit != 0).fold(keys, |all, (_, a)| all | a)
    }

    /// The way a left stick at `x`, `y` points, as the d-pad's button: from well out on (0.6), and that way until it
    /// comes back (0.4), so that a stick held askew does not turn about.
    pub(crate) fn stick(was: u32, x: f32, y: f32) -> u32 {
        let along = match was {
            UP => y,
            DOWN => -y,
            RIGHT => x,
            LEFT => -x,
            _ => 0.0,
        };
        if along >= 0.4 {
            was
        } else if x.abs().max(y.abs()) < 0.6 {
            0
        } else if y.abs() >= x.abs() {
            if y > 0.0 { UP } else { DOWN }
        } else if x > 0.0 {
            RIGHT
        } else {
            LEFT
        }
    }

    /// The menu's share of a poll: the host pads' `buttons`, the left stick
    /// pushed furthest and the keys down. True when the title is to get none
    /// of this poll's input.
    pub(crate) fn input(buttons: u32, left: [f32; 2], keys: &[u8], now: Instant) -> bool {
        // The Controls page waits for a key (C3MENU): every key and button is
        // its, F3 and F10 included, until let go.
        if larp::capturing() {
            let mut down = keys.to_vec();
            down.extend(mouse_buttons());
            larp::capture(&down, buttons & B != 0);
            TAKEN.store(true, Ordering::Relaxed);
            return true;
        }
        super::function_keys(keys);
        // C3MENU3: the left stick moves in the menu as the d-pad does. (It counts for nothing outside it: a
        // stick that does not quite rest is no press.)
        static STICK: AtomicU32 = AtomicU32::new(0);
        let way = stick(STICK.load(Ordering::Relaxed), left[0], left[1]);
        STICK.store(way, Ordering::Relaxed);
        let held = held(buttons | way, keys);
        let anything = !keys.is_empty() || buttons != 0;
        let taken = larp::input(held, anything);
        // While larp makes the title's pipelines the title stands at its
        // menu; its world starts with a press made after the last one.
        let hold = larp_gpu::pipeline::holding_input();
        // C3MENU2: the menu opens at the start screen once the hold lets go; Enter game's presses.
        larp::start_tick(hold, anything, now);
        larp::leave_tick(anything, now);
        let taken = taken || hold;
        if TAKEN.swap(taken, Ordering::Relaxed) != taken {
            tracing::debug!(taken, "input: the settings menu (F10) or the pipeline hold has the input");
        }
        taken
    }

    /// The mouse's buttons down, as virtual keys (for binding one), with the
    /// game's window in front only (a click elsewhere binds nothing).
    fn mouse_buttons() -> Vec<u8> {
        use windows_sys::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState;
        if larp_loader::game_window::in_front().is_none() {
            return Vec::new();
        }
        [0x01u8, 0x02, 0x04, 0x05, 0x06]
            .into_iter()
            // SAFETY: plain queries.
            .filter(|&vk| unsafe { GetAsyncKeyState(i32::from(vk)) } < 0)
            .collect()
    }

    /// Enter game of larp's F10 menu at the start screen: A goes to the title, again and again until
    /// it has left the screen (C3MENU3, `crate::settings` `menu/start.rs`).
    pub(crate) fn start_press(now: Instant) -> bool {
        larp::start_press(now)
    }

    /// What was picked in the F10 menu needs the game to go on: the pause button goes to the title until its pause menu is
    /// closed (`menu/pause.rs`).
    pub(crate) fn leave_press() -> bool {
        larp::leave_press()
    }

    /// The title's start screen is up: larp's F10 menu opens over it once the
    /// pipeline hold lets go (C3MENU2).
    pub(crate) fn open_at_start() {
        larp::start_screen();
    }

    /// The auto-start (`VICTORY_AUTOSTART`, or `VICTORY_BENCH` at launch): C3BENCH's pulses of A
    /// until the trainer is in play (`crate::bench::input`, which also keeps the bench's clock).
    /// Our gameinput asks once a poll; Esc is ours (held 2 s), so none is passed here.
    pub(crate) mod autostart {
        pub(crate) fn press(_now: std::time::Instant) -> bool {
            crate::bench::input(false, larp_gpu::pipeline::holding_input()).press_a
        }
    }
}

/// The Z-ROX add-on's page asked for the mod menu (C3MENU): the next poll
/// counts it as a press of the Xbox button, which opens and closes the
/// Z-ROX menu through the shared page (`gameinput` `menu_share`).
static MOD_MENU_ASKED: AtomicBool = AtomicBool::new(false);

pub(crate) fn ask_mod_menu() {
    MOD_MENU_ASKED.store(true, Ordering::Relaxed);
}

/// Whether the Z-ROX menu, `open` now, is to get a press of its button. Asked for, it opens once our menu is closed and
/// the title's pause menu is left (before that it would take the pause button's presses; run c3menu2), and stays if it is
/// open. When the first-person add-on's menu was asked for it closes: one menu at a time.
pub(crate) fn mod_menu_press(open: bool) -> bool {
    if menu::open() || crate::settings::leaving() {
        return false;
    }
    wants_press(MOD_MENU_ASKED.swap(false, Ordering::Relaxed), larp_fpv::input::menu_asked(), open)
}

fn wants_press(mod_menu: bool, first_person: bool, open: bool) -> bool {
    if open { first_person && !mod_menu } else { mod_menu }
}

/// F3 goes through larp's stats (off, minimal, standard, full); in a build with the
/// `capture` feature (capture and diagnostics builds), F7 captures the next
/// frame (`larp_gpu::capture::key`), as larp's input has it.
fn function_keys(keys: &[u8]) {
    static F3: AtomicBool = AtomicBool::new(false);
    let down = keys.contains(&0x72);
    if F3.swap(down, Ordering::Relaxed) != down && down {
        larp_gpu::overlay::stats::toggle(); // C3MENU3
    }
    #[cfg(feature = "capture")]
    {
        static F7: AtomicBool = AtomicBool::new(false);
        let down = keys.contains(&0x76);
        if F7.swap(down, Ordering::Relaxed) != down && down {
            larp_gpu::capture::key();
        }
    }
}

/// The benchmark's hold of the user's input (`victory_gpu::benchrun` in the
/// main tree): C3BENCH's `larp_gpu::benchrun` through `crate::bench`, so the
/// benchmark's page in F10 and `VICTORY_BENCH` keep our input from the title too.
pub(crate) mod benchrun {
    pub(crate) fn blocking() -> bool {
        crate::bench::holds_input()
    }
    pub(crate) fn request_abort() {
        larp_gpu::benchrun::request_abort();
    }
}

/// Where our stats panel covers the picture (C3OVERLAP: larp's F3 panel at its corner, with
/// the gap it keeps): the Z-ROX menu stands right of it.
pub(crate) fn panel_covers() -> Option<((u32, u32), (u32, u32))> {
    larp_gpu::overlay::corner_covers()
}

/// The switches our input reads (`VICTORY_...`): the environment, with the
/// values of `settings.toml` in the data folder over it (as `victory run`
/// put them there in the main tree; only our input's switches are taken).
pub(crate) mod settings {
    use std::collections::BTreeMap;
    use std::path::PathBuf;
    use std::sync::Mutex;

    /// Our input's switches a `settings.toml` may hold.
    pub(crate) const INPUT_SWITCHES: &[&str] = &[
        "VICTORY_KEY_GLYPHS",
        "VICTORY_PAD_GLYPHS",
        "VICTORY_SONY_PAD",
        "VICTORY_RUMBLE",
    ];

    static SAVED: Mutex<BTreeMap<String, String>> = Mutex::new(BTreeMap::new());
    /// C3RUMBLE: switches the F10 menu chose (`settings.ini`), over the file's and the
    /// environment's, and how many times one was chosen.
    static CHOSEN: Mutex<BTreeMap<String, String>> = Mutex::new(BTreeMap::new());
    static CHOICES: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

    /// C3RUMBLE: the F10 menu chose `value` for switch `name` (the Game page's Rumble, or
    /// `settings.ini` at the start): read from now on.
    pub(crate) fn choose(name: &str, value: String) {
        CHOSEN.lock().unwrap_or_else(std::sync::PoisonError::into_inner).insert(name.to_owned(), value);
        CHOICES.fetch_add(1, std::sync::atomic::Ordering::Release);
    }

    /// The data folder: where larp keeps its settings file and the saves.
    pub(crate) fn data_dir() -> Option<PathBuf> {
        let file = crate::runtime::title().settings_file();
        file.parent().filter(|d| !d.as_os_str().is_empty()).map(PathBuf::from)
    }

    /// `[switches] NAME = "value"` lines of our menu's file; the other
    /// sections, and switches not of our input, left out.
    pub(crate) fn parse(text: &str) -> BTreeMap<String, String> {
        let mut out = BTreeMap::new();
        let mut section = String::new();
        for line in text.lines().map(str::trim) {
            if line.starts_with('[') {
                section = line.trim_matches(['[', ']']).trim().to_owned();
                continue;
            }
            if section != "switches" || line.starts_with('#') {
                continue;
            }
            let Some((name, value)) = line.split_once('=') else { continue };
            let name = name.trim().trim_matches('"');
            let value = value.trim();
            let value = value.strip_prefix('"').and_then(|v| v.strip_suffix('"')).unwrap_or(value);
            if INPUT_SWITCHES.contains(&name) && !value.contains(['\0', '\n']) {
                out.insert(name.to_owned(), value.to_owned());
            }
        }
        out
    }

    /// Reads `settings.toml` of the data folder (`VICTORY_SETTINGS`: `0`
    /// none, else another file) and puts its input switches into the
    /// environment over the launcher's. Call once, before the title runs.
    pub(crate) fn load() {
        let path = match std::env::var("VICTORY_SETTINGS").ok().as_deref().map(str::trim) {
            Some("0") => None,
            Some(file) if !file.is_empty() => Some(PathBuf::from(file)),
            _ => data_dir().map(|d| d.join("settings.toml")),
        };
        let Some(text) = path.as_ref().and_then(|p| std::fs::read_to_string(p).ok()) else { return };
        let saved = parse(&text);
        for (name, value) in &saved {
            tracing::info!(name, value, "input: a switch from settings.toml");
            // SAFETY: called once before the title or any input thread runs.
            unsafe { std::env::set_var(name, value) };
        }
        *SAVED.lock().unwrap_or_else(std::sync::PoisonError::into_inner) = saved;
    }

    /// Changes to the switches while the game runs: the F10 menu's choices
    /// ([`choose`]).
    pub(crate) fn version() -> u64 {
        CHOICES.load(std::sync::atomic::Ordering::Acquire)
    }

    /// A switch's value: the F10 menu's, else the file's, else the environment's.
    pub(crate) fn next(name: &str) -> Option<String> {
        if let Some(v) = CHOSEN.lock().unwrap_or_else(std::sync::PoisonError::into_inner).get(name) {
            return Some(v.clone());
        }
        let saved = SAVED.lock().unwrap_or_else(std::sync::PoisonError::into_inner).get(name).cloned();
        saved.or_else(|| std::env::var(name).ok())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_menu_keys_and_buttons_are_larps() {
        use crate::settings as larp;
        assert_eq!(menu::held(0, &[0x79]), larp::TOGGLE);
        assert_eq!(menu::held(0, &[0x26, 0x0D]), larp::UP | larp::CONFIRM);
        assert_eq!(menu::held(0x4 | 0x400, &[]), larp::CONFIRM | larp::PREV_PAGE);
        // C3MENU2: Space picks, F and the pad's X apply.
        assert_eq!(menu::held(0, &[0x20]), larp::CONFIRM);
        assert_eq!(menu::held(0x10, b"F"), larp::APPLY);
        // C3MENU3: restart, undo, the tabs both ways, the ends of a list.
        assert_eq!((menu::held(0x20, b"R"), menu::held(0x2, b"Z")), (larp::RESTART, larp::UNDO));
        assert_eq!((menu::held(0, b"Q"), menu::held(0, b"E")), (larp::PREV_PAGE, larp::NEXT_PAGE));
        assert_eq!((menu::held(0x1, &[]), menu::held(0, b"M")), (larp::BUTTON, larp::BUTTON));
        assert_eq!((menu::held(0, &[0x09]), menu::held(0, &[0xA0, 0x09])), (larp::NEXT_PAGE, larp::PREV_PAGE));
        assert_eq!(menu::held(0, &[0x21, 0x22, 0x24, 0x23]), larp::PAGE_UP | larp::PAGE_DOWN | larp::HOME | larp::END);
        assert_eq!(menu::held(0, &[0x70]) & menu::held(0, &[0x75]), larp::TOGGLE, "F1 and F6 too");
        assert_eq!(menu::held(0, &[b'W', 0x72]), 0, "the game's keys are none of the menu's");
    }

    /// C3MENU3: "Open the mod menu" never closes it, and the first-person menu is not kept waiting behind it.
    #[test]
    fn one_of_the_add_ons_menus_at_a_time() {
        use super::wants_press;
        let (mod_menu, first_person) = ([true, false], [false, true]);
        assert!(wants_press(mod_menu[0], mod_menu[1], false), "it opens");
        assert!(!wants_press(mod_menu[0], mod_menu[1], true), "open already");
        assert!(wants_press(first_person[0], first_person[1], true), "it makes way");
        assert!(!wants_press(first_person[0], first_person[1], false) && !wants_press(false, false, true));
    }

    /// The left stick as the d-pad: one way at a time, kept until it comes back.
    #[test]
    fn the_left_stick_moves_in_the_menu() {
        use super::menu::stick;
        use crate::settings as larp;
        assert_eq!(stick(0, 0.1, -0.3), 0, "a stick that does not quite rest");
        let (up, down, right) = (stick(0, 0.0, 0.7), stick(0, 0.2, -0.9), stick(0, 0.8, 0.5));
        assert_eq!((menu::held(up, &[]), menu::held(down, &[]), menu::held(right, &[])), (larp::UP, larp::DOWN, larp::RIGHT));
        assert_eq!(stick(up, 0.7, 0.5), up, "askew: still up");
        assert_eq!(stick(up, 0.7, 0.3), right);
        assert_eq!(stick(up, 0.0, 0.3), 0, "back");
    }

    #[test]
    fn only_our_input_switches_are_read_from_the_settings_file() {
        let text = "# Written by VIctory's settings menu (F6).\n[switches]\nVICTORY_PAD_GLYPHS = \"xbox\"\nVICTORY_WIDE = \"native\"\nVICTORY_KEY_GLYPHS = \"0\"\n[other]\nVICTORY_RUMBLE = \"0\"\n";
        let got = settings::parse(text);
        assert_eq!(got.len(), 2);
        assert_eq!(got["VICTORY_PAD_GLYPHS"], "xbox");
        assert_eq!(got["VICTORY_KEY_GLYPHS"], "0");
    }
}
