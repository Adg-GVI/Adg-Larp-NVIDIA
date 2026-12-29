//! C3MENU3: out of the title's own pause menu. Our menu may have been opened over it, and what is picked in ours may
//! need the game to go on: "Back to the game", a benchmark, the mod menu, the first-person menu. Then the pause button is
//! pressed for the player until the pause menu is gone (run c3menu1: a benchmark waited for a world that stood still).

use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{Mutex, PoisonError};
use std::time::Instant;

use super::menu_open;
use super::start::{End, Presses, Signs};

/// Asked for, and its presses.
static GOING: Mutex<Option<Presses>> = Mutex::new(None);
/// The pause button is down for the title at this poll.
static DOWN: AtomicBool = AtomicBool::new(false);

/// For tests: how often it was asked for.
#[cfg(test)]
pub(crate) static ASKED: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

/// Our menu closed for something that needs the game to go on.
pub(super) fn ask() {
    #[cfg(test)]
    ASKED.fetch_add(1, Relaxed);
    if larp_controls::in_pause_menu() {
        *GOING.lock().unwrap_or_else(PoisonError::into_inner) = Some(Presses::default());
    }
}

/// Whether the pause menu is being left: what waits for the game waits on.
pub(crate) fn leaving() -> bool {
    GOING.lock().unwrap_or_else(PoisonError::into_inner).is_some()
}

/// Whether the title gets its pause button now.
pub(crate) fn leave_press() -> bool {
    DOWN.load(Relaxed)
}

/// Every poll, after [`super::input`]: `anything`, whether the player presses something.
pub(crate) fn leave_tick(anything: bool, now: Instant) {
    let mut going = GOING.lock().unwrap_or_else(PoisonError::into_inner);
    let Some(presses) = going.as_mut() else { return };
    let signs = Signs { hold: false, left: !larp_controls::in_pause_menu(), player: anything, taken: menu_open() };
    let step = presses.step(signs, now);
    DOWN.store(step == Ok(true), Relaxed);
    let Err(end) = step else { return };
    let n = presses.count;
    *going = None;
    match end {
        End::Left => tracing::info!("settings menu: the game's pause menu closed after {n} presses"),
        End::Player | End::Taken => tracing::info!("settings menu: the game's pause menu is the player's again after {n} presses"),
        End::Time => tracing::warn!("settings menu: the game's pause menu did not close, {n} presses"),
    }
}
