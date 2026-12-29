//! Keyboard and mouse for the title, natively: keys drive the title's own control actions and the
//! mouse's movement goes into its cameras' own look input. No pad is emulated. From truekeys
//! (<https://github.com/FiveNine/truekeys>, MIT: `LICENSE-MIT`), without its loader and installer:
//! larp maps the title itself, so this is called before the title runs ([`install`]).
//!
//! - [`bindings`] and [`config`]: which key does what (`bindings/default.txt`, the player's
//!   `controls.txt` over it), and the Controls page's side of it.
//! - `engine`: each frame, from the title's pad update, turns the keys and the mouse into the
//!   title's actions; `hooks`, `camera`, `srclookup`, `menu`, `worldmap`, `weapons` and the rest are
//!   the places it does that. `mapview` (ours): the map's cursor right at any picture size.
//! - `glyphs`, `icons`, `library`, `boxes`: the button prompts.
//! - [`host`]: the hook writer and what is needed from Windows.
//!
//! **One device at a time.** A key bound natively takes the place of the pad's button in the
//! title's own input table, so while a pad is played with ([`set_pad_in_use`]) the title's table is
//! put back and the prompts show the pad's buttons ([`set_ds4`]).
//!
//! Everything in the title is at fixed places of build 1.0.2.1; each is compared with what that
//! build has there before it is changed ([`problems`] lists what differed).
//! See docs/topics/controls.md, "Keyboard and mouse".

mod actions;
pub mod bindings;
mod boxes;
mod cable;
mod camera;
mod caps;
pub mod config;
mod engine;
mod closing; // C3NIGHT
mod fishing;
mod glyphs;
mod hooks;
pub mod host;
mod icons;
mod library;
mod mapview;
mod menu;
mod menu_confirm;
mod meter;
mod meter_font;
pub mod mouse;
pub mod peek; // (read by `larp-hle`, C3NORT)
pub mod pedals; // C3FPV
mod phone_hud;
mod phone_navigation;
mod picker;
mod sources;
mod srclookup;
mod toast;
mod ui;
mod weapons;
mod worldmap;

use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Mutex, PoisonError};

pub use closing::hide as hide_closing; // C3NIGHT
pub use engine::{cursor_wanted, in_pause_menu, window_message, world};
pub use glyphs::{ds4, on_icons_asked, set_ds4};
pub use host::os::set_held;
pub use menu::pause_menu_open; // C3MENU3

static PAD_IN_USE: AtomicBool = AtomicBool::new(false);
static KEYS_AWAY: AtomicBool = AtomicBool::new(false);
static ARROWS_AWAY: AtomicBool = AtomicBool::new(false);
static PROBLEMS: Mutex<Vec<String>> = Mutex::new(Vec::new());

/// Puts the controls in the title mapped at `base`, before it runs. `data` is the folder of the
/// player's `controls.txt`; `game` the game's, whose button icons the library is made from (None:
/// the title keeps its own icons, a pad's). The engine itself starts with the title's first lookup
/// of an interface file.
///
/// # Safety
/// `base` is the title's image (build 1.0.2.1), mapped and not running yet.
pub unsafe fn install(base: usize, data: &Path, game: Option<&Path>) {
    if !host::hooks::set_game_base(base) {
        return;
    }
    bindings::set_folder(data);
    let started = std::time::Instant::now();
    let library = game.and_then(|game| match library::make(game, &bindings::current()) {
        Ok(l) => {
            tracing::info!(icons = l.numbers.len(), bytes = l.bytes.len(), ms = started.elapsed().as_millis() as u64, "prompts: button icons made");
            Some(l)
        }
        Err(why) => {
            problem(&format!("no button icons of ours, the title shows its own: {why}"));
            None
        }
    });
    // SAFETY: by contract.
    unsafe {
        glyphs::install(base, library);
        mapview::install(base);
    }
    mouse::start();
}

/// Starts the engine now, rather than at the title's first lookup of an interface file (tests).
#[doc(hidden)]
pub fn start_engine() -> bool {
    engine::runtime::start()
}

/// Looks, at most once a second, whether the player's file changed. From any thread.
pub fn poll() {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let now = host::now_ms();
    if now >= NEXT.load(Ordering::Relaxed) {
        NEXT.store(now + 1000, Ordering::Relaxed);
        bindings::check();
    }
}

/// Says whether a pad is played with rather than the keyboard and mouse. The engine acts on it at
/// the title's next pad update.
pub fn set_pad_in_use(pad: bool) {
    if PAD_IN_USE.swap(pad, Ordering::AcqRel) != pad {
        glyphs::make_prompts_again();
    }
}

/// Whether a pad is played with ([`set_pad_in_use`]).
pub fn pad_in_use() -> bool {
    PAD_IN_USE.load(Ordering::Acquire)
}

/// Says whether the keys and the mouse buttons are another menu's (the Z-ROX trainer reads them from
/// the title's own table, so they can't be kept from it): they do nothing in the game meanwhile. The
/// mouse still looks around.
pub fn set_keys_away(away: bool) {
    KEYS_AWAY.store(away, Ordering::Release);
}

/// C3FPV: a menu of ours has the mouse as its pointer: the Windows cursor is out.
pub fn set_pointer(out: bool) {
    engine::POINTER.store(out, Ordering::Relaxed);
}

/// C3SPOTIFY: the arrow keys are another's (the phone's Spotify app), who keeps them out of the
/// title's own table: the engine does not ask Windows for them either.
pub fn set_arrows_away(away: bool) {
    ARROWS_AWAY.store(away, Ordering::Release);
}

pub(crate) fn arrows_away() -> bool {
    ARROWS_AWAY.load(Ordering::Acquire)
}

pub(crate) fn keys_away() -> bool {
    KEYS_AWAY.load(Ordering::Acquire)
}

/// What could not be put in the title (empty on build 1.0.2.1).
pub fn problems() -> Vec<String> {
    PROBLEMS.lock().unwrap_or_else(PoisonError::into_inner).clone()
}

/// Logs and keeps something that could not be put in the title.
pub(crate) fn problem(what: &str) {
    tracing::warn!("controls: {what}");
    PROBLEMS.lock().unwrap_or_else(PoisonError::into_inner).push(what.to_owned());
}
