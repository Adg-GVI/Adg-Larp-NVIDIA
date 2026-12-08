//! What our input modules asked of the main tree's other crates
//! (`victory_gpu`, `victory_core`, `victory_loader`), answered with larp's
//! parts or left for a later line (docs/topics/core3.md, "Our input on
//! core 3"):
//!
//! * [`menu`]: larp's F10 settings menu takes the place of ours. F10, and
//!   our F1 and F6 (`Settings` in the keymap), open and close it; while it is
//!   open it has every key and button. Our menu's KEYS page is its Keys page
//!   (C3MENU, `crate::modmenu`: [`menu::key_bindings`], and the key wait in
//!   [`menu::input`]); its Mods page can open the Z-ROX menu
//!   ([`ask_mod_menu`]). The start-screen rows are not brought: F10 and its
//!   Benchmark page are there at the start screen.
//! * F3 shows and hides larp's performance panel (our stats panel's key;
//!   larp's own F9 is our camera look).
//! * While larp makes the title's pipelines the title gets no input
//!   (`larp_gpu::pipeline::holding_input`), as larp's own input has it.
//! * [`benchrun`]: the benchmark's input block (C3BENCH wires it).
//! * [`settings`]: the `VICTORY_` switches from the environment and from
//!   `settings.toml` in the data folder, as `victory run` gave them.

use std::sync::atomic::{AtomicBool, Ordering};

/// Our settings menu, served by larp's F10 menu.
pub(crate) mod menu {
    use std::sync::OnceLock;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::Instant;

    use crate::settings as larp;

    /// The keys page of a settings menu: the keymap's actions and their
    /// keys, and rebinding them (`kbm::KeysPage`); the F10 menu's Keys page
    /// shows it (`crate::modmenu`).
    pub(crate) trait KeyBindings: Send + Sync {
        /// The maps' names (on foot, car, ...).
        fn maps(&self) -> &'static [&'static str];
        /// Map `map`'s actions: what each does, and the keys that do it now.
        fn actions(&self, map: usize) -> Vec<(String, String)>;
        /// Puts action `action` of map `map` on virtual key `vk`.
        fn bind(&self, map: usize, action: usize, vk: u8) -> Result<String, String>;
        /// Every key back to the defaults.
        fn reset(&self) -> Result<(), String>;
    }

    static KEYS: OnceLock<Box<dyn KeyBindings>> = OnceLock::new();

    /// Keeps the keys page's bindings for the menu that shows them.
    pub(crate) fn set_key_bindings(keys: Box<dyn KeyBindings>) {
        let _ = KEYS.set(keys);
    }

    /// The keys page's bindings: none with larp's input (C3MENU).
    pub(crate) fn key_bindings() -> Option<&'static dyn KeyBindings> {
        KEYS.get().map(|k| &**k)
    }

    /// The keymap's `Settings` key (F1, F6) was pressed: the next poll
    /// toggles the menu.
    static TOGGLE_ASKED: AtomicBool = AtomicBool::new(false);
    /// The menu, or larp's pipeline hold, took the last poll's input.
    static TAKEN: AtomicBool = AtomicBool::new(false);

    pub(crate) fn toggle() {
        TOGGLE_ASKED.store(true, Ordering::Relaxed);
    }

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
    const X: u32 = 0x10;
    const LB: u32 = 0x400;
    const RB: u32 = 0x800;

    /// The actions `buttons` and the virtual keys `keys` hold in larp's
    /// menu (its own table: F10, the arrows, Enter, Escape, Tab, Page Up and
    /// Down; the pad's d-pad, A, B and the shoulders).
    pub(crate) fn held(buttons: u32, keys: &[u8]) -> u32 {
        // CGBJ C3MENU2: Space picks as Enter does; F applies (the user, 2026-12-06).
        const KEYS: [(u8, u32); 12] = [
            (0x79, larp::TOGGLE),
            (0x26, larp::UP),
            (0x28, larp::DOWN),
            (0x25, larp::LEFT),
            (0x27, larp::RIGHT),
            (0x0D, larp::CONFIRM),
            (0x1B, larp::BACK),
            (0x09, larp::NEXT_PAGE),
            (0x21, larp::PREV_PAGE),
            (0x22, larp::NEXT_PAGE),
            (0x20, larp::CONFIRM),
            (0x46, larp::APPLY),
        ];
        const BUTTONS: [(u32, u32); 9] = [
            (UP, larp::UP),
            (DOWN, larp::DOWN),
            (LEFT, larp::LEFT),
            (RIGHT, larp::RIGHT),
            (A, larp::CONFIRM),
            (B, larp::BACK),
            (LB, larp::PREV_PAGE),
            (RB, larp::NEXT_PAGE),
            (X, larp::APPLY),
        ];
        let keys = KEYS.iter().filter(|(vk, _)| keys.contains(vk)).fold(0, |all, (_, a)| all | a);
        BUTTONS.iter().filter(|(bit, _)| buttons & bit != 0).fold(keys, |all, (_, a)| all | a)
    }

    /// The menu's share of a poll: the host pads' `buttons` and the keys
    /// down. True when the title is to get none of this poll's input.
    pub(crate) fn input(buttons: u32, keys: &[u8], now: Instant) -> bool {
        // The Keys page waits for a key (C3MENU, `crate::modmenu::capture`):
        // every key and button is its, F3 and F10 included, until let go.
        if crate::modmenu::capturing() {
            TOGGLE_ASKED.store(false, Ordering::Relaxed);
            let mut down = keys.to_vec();
            down.extend(mouse_buttons());
            if crate::modmenu::capture(&down, buttons & B != 0) {
                larp::redraw();
            }
            TAKEN.store(true, Ordering::Relaxed);
            return true;
        }
        super::function_keys(keys);
        let mut held = held(buttons, keys);
        if TOGGLE_ASKED.swap(false, Ordering::Relaxed) {
            held |= larp::TOGGLE;
        }
        let anything = !keys.is_empty() || buttons != 0;
        let taken = larp::input(held, anything);
        // While larp makes the title's pipelines the title stands at its
        // menu; its world starts with a press made after the last one.
        let hold = larp_gpu::pipeline::holding_input();
        // CGBJ C3MENU2: the menu opens at the start screen once the hold lets go.
        larp::start_tick(hold, anything, now);
        let taken = taken || hold;
        if TAKEN.swap(taken, Ordering::Relaxed) != taken {
            tracing::debug!(taken, "input: the settings menu (F10) or the pipeline hold has the input");
        }
        taken
    }

    /// The mouse's buttons down, as virtual keys (for binding one), with a
    /// window of ours in front only (a click elsewhere binds nothing).
    fn mouse_buttons() -> Vec<u8> {
        use windows_sys::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState;
        use windows_sys::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};
        let mut process = 0;
        // SAFETY: plain queries; a null window gives process 0.
        unsafe { GetWindowThreadProcessId(GetForegroundWindow(), &mut process) };
        if process != std::process::id() {
            return Vec::new();
        }
        [0x01u8, 0x02, 0x04, 0x05, 0x06]
            .into_iter()
            // SAFETY: plain queries.
            .filter(|&vk| unsafe { GetAsyncKeyState(i32::from(vk)) } < 0)
            .collect()
    }

    /// Enter game of larp's F10 menu at the start screen: A goes to the title
    /// (CGBJ C3MENU2, `crate::settings` menu).
    pub(crate) fn start_press(now: Instant) -> bool {
        larp::start_press(now)
    }

    /// The title's start screen is up: larp's F10 menu opens over it once the
    /// pipeline hold lets go (CGBJ C3MENU2).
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

/// The F10 menu's Mods page asked for the mod menu (C3MENU): the next poll
/// counts it as a press of the Xbox button, which opens and closes the
/// Z-ROX menu through the shared page (`gameinput` `menu_share`).
static MOD_MENU_ASKED: AtomicBool = AtomicBool::new(false);

pub(crate) fn ask_mod_menu() {
    MOD_MENU_ASKED.store(true, Ordering::Relaxed);
}

/// Whether the mod menu was asked for since the last poll (once).
pub(crate) fn mod_menu_press() -> bool {
    MOD_MENU_ASKED.swap(false, Ordering::Relaxed)
}

/// F3 shows and hides larp's performance panel; with diagnostics, F7
/// captures the next frame (`larp_gpu::capture::key`), as larp's input has
/// it.
fn function_keys(keys: &[u8]) {
    static F3: AtomicBool = AtomicBool::new(false);
    let down = keys.contains(&0x72);
    if F3.swap(down, Ordering::Relaxed) != down && down {
        larp_gpu::overlay::perf::toggle();
    }
    #[cfg(feature = "diagnostics")]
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
/// F10 Benchmark page and `VICTORY_BENCH` keep our input from the title too.
pub(crate) mod benchrun {
    pub(crate) fn blocking() -> bool {
        crate::bench::holds_input()
    }
    pub(crate) fn request_abort() {
        larp_gpu::benchrun::request_abort();
    }
}

/// Where our stats panel covers the picture (CGBJ C3OVERLAP: larp's F3 panel at its corner, with
/// the gap it keeps): the Z-ROX menu stands right of it.
pub(crate) fn panel_covers() -> Option<((u32, u32), (u32, u32))> {
    larp_gpu::overlay::corner_covers()
}

/// The stats panel's lines: the input line goes to the log when it
/// changes (larp's panel has no line for it).
pub(crate) mod status {
    pub(crate) fn set(name: &'static str, text: impl Into<String>) {
        let text = text.into();
        if name == "input" {
            tracing::info!(input = %text, "input: in use");
        }
    }
}

/// The camera recorder's input clock: not on core 3.
pub(crate) mod camera {
    pub(crate) fn input_started() {}
}

/// The title's frames begun so far, larp's count (the main tree's
/// `victory_gpu::frame::current`). `larp_gpu::queue::on_present` is left
/// free: it takes one handler only.
pub(crate) mod frame {
    #[cfg_attr(test, allow(dead_code))] // kbm's stillness check, not built in tests
    pub(crate) fn current() -> u64 {
        larp_gpu::frame::current()
    }
}

/// Reads title memory without faulting: false where it is not there.
pub(crate) fn read_title_memory(at: usize, buf: &mut [u8]) -> bool {
    use windows_sys::Win32::System::Diagnostics::Debug::ReadProcessMemory;
    use windows_sys::Win32::System::Threading::GetCurrentProcess;
    let mut got = 0;
    // SAFETY: the system copies from our own address space or fails.
    let ok = unsafe { ReadProcessMemory(GetCurrentProcess(), at as *const _, buf.as_mut_ptr().cast(), buf.len(), &mut got) };
    ok != 0 && got == buf.len()
}

/// The cursor is held in the title's window (the main tree's loader frees
/// it when the process ends; larp's loader has no such hook, and the system
/// lets go of a clip when another window comes forward).
static CURSOR_HELD: AtomicBool = AtomicBool::new(false);

pub(crate) fn cursor_held(held: bool) -> bool {
    CURSOR_HELD.store(held, Ordering::Relaxed);
    true
}

/// Our launcher's focus handling for unattended runs: not on core 3.
pub(crate) fn allow_activation_when_due() {}

/// The switches our input reads (`VICTORY_...`): the environment, with the
/// values of `settings.toml` in the data folder over it (as `victory run`
/// put them there in the main tree; only our input's switches are taken).
pub(crate) mod settings {
    use std::collections::BTreeMap;
    use std::path::PathBuf;
    use std::sync::Mutex;

    /// Our input's switches a `settings.toml` may hold.
    pub(crate) const INPUT_SWITCHES: &[&str] = &[
        "VICTORY_KBM",
        "VICTORY_CAMERA_LOOK",
        "VICTORY_MOUSE_SENS",
        "VICTORY_MOUSE_INVERT",
        "VICTORY_MOUSE_AIM",
        "VICTORY_VEHICLE_AUTO_CENTER",
        "VICTORY_MAP_CURSOR",
        "VICTORY_MAP_CURSOR_SPEED",
        "VICTORY_KEY_HINTS",
        "VICTORY_KEY_GLYPHS",
        "VICTORY_PAD_GLYPHS",
        "VICTORY_SONY_PAD",
        "VICTORY_RUMBLE",
        "VICTORY_VEHICLE_DETECT",
        "VICTORY_MELEE_BUTTON",
    ];

    static SAVED: Mutex<BTreeMap<String, String>> = Mutex::new(BTreeMap::new());
    /// CGBJ C3RUMBLE: switches the F10 menu chose (`settings.ini`), over the file's and the
    /// environment's, and how many times one was chosen.
    static CHOSEN: Mutex<BTreeMap<String, String>> = Mutex::new(BTreeMap::new());
    static CHOICES: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

    /// CGBJ C3RUMBLE: the F10 menu chose `value` for switch `name` (the Game page's Rumble, or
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
        // CGBJ C3MENU2: Space picks, F and the pad's X apply.
        assert_eq!(menu::held(0, &[0x20]), larp::CONFIRM);
        assert_eq!(menu::held(0x10, &[b'F']), larp::APPLY);
        assert_eq!(menu::held(0, &[b'W', 0x70]), 0, "the game's keys are none of the menu's");
    }

    #[test]
    fn only_our_input_switches_are_read_from_the_settings_file() {
        let text = "# Written by VIctory's settings menu (F6).\n[switches]\nVICTORY_MOUSE_SENS = \"1.5\"\nVICTORY_WIDE = \"native\"\nVICTORY_KEY_GLYPHS = \"0\"\n[other]\nVICTORY_KBM = \"0\"\n";
        let got = settings::parse(text);
        assert_eq!(got.len(), 2);
        assert_eq!(got["VICTORY_MOUSE_SENS"], "1.5");
        assert_eq!(got["VICTORY_KEY_GLYPHS"], "0");
    }
}
