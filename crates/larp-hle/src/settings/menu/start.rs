//! C3MENU2, C3MENU3: the title's start screen: the menu opens over it by itself, and Enter game closes the menu
//! and presses A until the title has left the screen (docs/topics/controls.md "The start").
//!
//! **The sign that it is left**: 0.5 to 0.7 s after the A it takes, the title opens the world's packs and asks which
//! add-ons are owned ([`title_left`], from the DirectStorage and XStore modules); neither comes before. One A is not
//! enough: the title misses presses for some seconds after its screen is up.

use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{Mutex, OnceLock, PoisonError};
use std::time::{Duration, Instant};

use super::{GAME, menu_open, open, state};

/// The title's start screen came up (it asked for its button icons, `larp_controls`).
static SEEN: AtomicBool = AtomicBool::new(false);
/// larp's pipeline hold was seen (the title stood at its start screen meanwhile).
static HOLD_SEEN: AtomicBool = AtomicBool::new(false);
/// The title has left it.
static LEFT: AtomicBool = AtomicBool::new(false);
/// The menu was opened (or not, by choice) at the start screen: once a run.
static DONE: AtomicBool = AtomicBool::new(false);
/// Enter game was picked, and its presses.
static GOING: Mutex<Option<Presses>> = Mutex::new(None);
/// A is down for the title at this poll.
static DOWN: AtomicBool = AtomicBool::new(false);

/// A press of A ...
const PRESS: Duration = Duration::from_millis(250);
/// ... and the next: the title answers one it takes within 0.7 s.
const EVERY: Duration = Duration::from_millis(1_500);
/// Given up after this long; 10 s is the most seen.
const GIVE_UP: Duration = Duration::from_secs(60);

/// The title's start screen is up (`glue::menu::open_at_start`, from `larp_controls`).
pub(crate) fn start_screen() {
    SEEN.store(true, Relaxed);
}

/// The title does what it does only when it leaves its start screen: `sign`.
pub(crate) fn title_left(sign: &str) {
    if (SEEN.load(Relaxed) || HOLD_SEEN.load(Relaxed)) && !LEFT.swap(true, Relaxed) {
        tracing::info!("start: the title leaves its start screen: {sign}");
    }
}

/// Whether the title stands at its start screen.
pub(super) fn at_screen() -> bool {
    (SEEN.load(Relaxed) || HOLD_SEEN.load(Relaxed)) && !LEFT.load(Relaxed) && !larp_controls::world()
}

/// Whether the pipelines still hold the title there.
pub(super) fn held() -> bool {
    larp_gpu::pipeline::holding_input()
}

/// Whether the title's own first-time setup is still to come: its screens want the player's own answers, so nothing is
/// pressed for him. Asked once, at the start screen.
pub(super) fn setup_first() -> bool {
    static FIRST: OnceLock<bool> = OnceLock::new();
    *FIRST.get_or_init(|| !crate::bench::setup_done())
}

/// What a poll sees of the start.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Signs {
    /// larp's pipelines hold the title at its start screen.
    pub hold: bool,
    /// The title has left the screen, or is in play.
    pub left: bool,
    /// The player presses something.
    pub player: bool,
    /// The menu is open again, or a benchmark has the input.
    pub taken: bool,
}

/// Why the presses are over.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum End {
    Left,
    Player,
    Taken,
    Time,
}

/// Enter game's presses of A.
#[derive(Debug, Default)]
pub(crate) struct Presses {
    /// When the first began: once nothing holds the title and what picked Enter game is let go.
    first: Option<Instant>,
    pub count: u32,
}

impl Presses {
    /// A poll: whether A is down, or why there are no more.
    pub(crate) fn step(&mut self, signs: Signs, now: Instant) -> Result<bool, End> {
        if signs.left {
            return Err(End::Left);
        }
        if signs.taken {
            return Err(End::Taken);
        }
        if signs.hold {
            return Ok(false);
        }
        let Some(first) = self.first else {
            if signs.player {
                return Ok(false);
            }
            (self.first, self.count) = (Some(now), 1);
            return Ok(true);
        };
        if signs.player {
            return Err(End::Player);
        }
        let since = now.duration_since(first);
        if since >= GIVE_UP {
            return Err(End::Time);
        }
        self.count = (since.as_micros() / EVERY.as_micros()) as u32 + 1;
        Ok(since.as_micros() % EVERY.as_micros() < PRESS.as_micros())
    }

    fn seconds(&self, now: Instant) -> f32 {
        self.first.map_or(0.0, |at| now.duration_since(at).as_secs_f32())
    }
}

/// Enter game was picked and the menu is closed.
pub(super) fn ask() {
    if setup_first() {
        tracing::info!("start: nothing pressed: the game's own setup comes first, its screens are the player's");
        return;
    }
    let after = if held() { ", once the pipelines are made" } else { "" };
    tracing::info!("start: Enter game: A until the title screen is left{after}");
    *GOING.lock().unwrap_or_else(PoisonError::into_inner) = Some(Presses::default());
}

/// Whether the title gets A now.
pub(crate) fn start_press(_now: Instant) -> bool {
    DOWN.load(Relaxed)
}

/// Whether the menu opens by itself at the start screen now: once, after larp's pipeline hold has
/// let go (or with the start screen up and no hold).
pub(crate) fn start_due(hold: bool, hold_seen: bool, start_seen: bool) -> bool {
    !hold && (hold_seen || start_seen)
}

/// The presses' share of a poll; whether Enter game was picked and goes on.
fn press(hold: bool, anything: bool, now: Instant) -> bool {
    let mut going = GOING.lock().unwrap_or_else(PoisonError::into_inner);
    let Some(presses) = going.as_mut() else { return false };
    let signs = Signs {
        hold,
        left: LEFT.load(Relaxed) || larp_controls::world(),
        player: anything,
        taken: menu_open() || larp_gpu::benchrun::blocking(),
    };
    let end = match presses.step(signs, now) {
        Ok(down) => {
            DOWN.store(down, Relaxed);
            return true;
        }
        Err(end) => end,
    };
    DOWN.store(false, Relaxed);
    let (n, t) = (presses.count, presses.seconds(now));
    *going = None;
    match end {
        End::Left => tracing::info!("start: title screen left after {n} presses, {t:.1} s"),
        End::Player => tracing::info!("start: the player presses himself: no more after {n} presses, {t:.1} s"),
        End::Taken => tracing::info!("start: a menu or a benchmark has the input: no more after {n} presses, {t:.1} s"),
        End::Time => tracing::warn!("start: gave up: the title screen is still there after {n} presses, {t:.1} s"),
    }
    false
}

/// Every poll, after [`super::input`] (`glue::menu::input`): `hold`, larp's pipeline hold; `anything`,
/// whether anything is pressed. Opens the menu at the start screen when due, and gives Enter game's presses.
pub(crate) fn start_tick(hold: bool, anything: bool, now: Instant) {
    if hold {
        HOLD_SEEN.store(true, Relaxed);
    }
    let going = press(hold, anything, now);
    if DONE.load(Relaxed) || !start_due(hold, HOLD_SEEN.load(Relaxed), SEEN.load(Relaxed)) {
        return;
    }
    DONE.store(true, Relaxed);
    let why_not = if std::env::var("VICTORY_START_MENU").is_ok_and(|v| v.trim() == "0") {
        Some("VICTORY_START_MENU=0")
    } else if crate::bench::autostart_wanted() {
        Some("the auto-start presses A")
    } else if larp_gpu::benchrun::blocking() {
        Some("a benchmark holds the input")
    } else if going {
        Some("Enter game was picked before")
    } else {
        None
    };
    if let Some(why) = why_not {
        println!("settings       menu: not opened at the start screen ({why})");
        return;
    }
    let mut guard = state();
    let Some(s) = guard.as_mut().filter(|s| !s.menu.open) else { return };
    s.menu.opened = true;
    s.menu.tab = GAME;
    s.menu.cursor[GAME] = 0;
    open(s);
    println!("settings       menu: open at the start screen (Enter game picked: A, Space or Enter starts the game)");
}
