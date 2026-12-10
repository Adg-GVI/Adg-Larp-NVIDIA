//! One menu step per physical press (round 7). A friend on another runtime saw the arrow keys step twice: that
//! runtime turns the keyboard's arrows into a stand-in controller too, so one press came as a key AND as a D-pad
//! press. The keyboard and the controller now feed one stream: a navigation step from one source swallows the
//! same step from the other source within a short window ([`window_ms`], Settings > Values). "Controller in the
//! menu" off makes the menu ignore the controller's navigation (its open/close combination still works).

use core::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};

use alloc::vec::Vec;
use zrox_rt::keys::Key;

/// Where a menu key came from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    Keyboard,
    Pad,
}

impl Source {
    pub fn name(self) -> &'static str {
        match self {
            Source::Keyboard => "keyboard",
            Source::Pad => "controller",
        }
    }
}

static WINDOW_MS: AtomicU64 = AtomicU64::new(DEFAULT_WINDOW_MS);
static REPEAT_DELAY_MS: AtomicU64 = AtomicU64::new(DEFAULT_REPEAT_DELAY_MS);
static PAD_IN_MENU: AtomicBool = AtomicBool::new(true);

/// The default window in which the other source's same step is swallowed.
pub const DEFAULT_WINDOW_MS: u64 = 120;
/// The default time a controller button is held before it repeats.
pub const DEFAULT_REPEAT_DELAY_MS: u64 = 300;

/// Sets the window (ms) in which a step from the other source is taken as the same press.
pub fn set_window_ms(ms: u64) {
    WINDOW_MS.store(ms, Relaxed);
}

pub fn window_ms() -> u64 {
    WINDOW_MS.load(Relaxed)
}

/// Sets how long a held controller button waits before it repeats (ms).
pub fn set_repeat_delay_ms(ms: u64) {
    REPEAT_DELAY_MS.store(ms, Relaxed);
}

pub fn repeat_delay_ms() -> u64 {
    REPEAT_DELAY_MS.load(Relaxed)
}

/// Whether the controller drives the menu (D-pad, A, B, LB, RB).
pub fn set_pad_in_menu(on: bool) {
    PAD_IN_MENU.store(on, Relaxed);
}

pub fn pad_in_menu() -> bool {
    PAD_IN_MENU.load(Relaxed)
}

/// Keys that are a navigation step both sources can make.
pub fn is_step(k: Key) -> bool {
    matches!(k, Key::Up | Key::Down | Key::Enter | Key::Escape | Key::PageUp | Key::PageDown | Key::F3)
}

/// The merge: remembers the recent steps and their sources.
#[derive(Default)]
pub struct NavMerge {
    recent: Vec<(Key, Source, u64)>,
    /// Steps logged since the menu opened (the first ones are logged with their source).
    pub logged: u32,
    /// Steps swallowed as the other source's copy, in all.
    pub swallowed: u32,
}

impl NavMerge {
    pub fn new() -> Self {
        Self::default()
    }

    /// Whether the key from `src` at `now` is a step of its own (`false`: the same step came from the other
    /// source within `window` ms and this one is its copy).
    pub fn accept(&mut self, key: Key, src: Source, now: u64, window: u64) -> bool {
        if !is_step(key) {
            return true;
        }
        self.recent.retain(|&(_, _, at)| now.saturating_sub(at) <= window);
        if self.recent.iter().any(|&(k, s, _)| k == key && s != src) {
            // The copy also counts as seen, so a third copy is swallowed too; the original stays the anchor.
            self.swallowed += 1;
            return false;
        }
        self.recent.push((key, src, now));
        true
    }

    /// The menu opened: nothing recent, the first steps are logged again.
    pub fn reset(&mut self) {
        self.recent.clear();
        self.logged = 0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_press_from_both_sources_is_one_step() {
        let mut m = NavMerge::new();
        assert!(m.accept(Key::Down, Source::Keyboard, 1000, 120));
        assert!(!m.accept(Key::Down, Source::Pad, 1030, 120), "the controller copy of the same press");
        assert_eq!(m.swallowed, 1);
        // the other way round
        assert!(m.accept(Key::Up, Source::Pad, 2000, 120));
        assert!(!m.accept(Key::Up, Source::Keyboard, 2010, 120));
    }

    #[test]
    fn separate_presses_and_other_keys_stay() {
        let mut m = NavMerge::new();
        assert!(m.accept(Key::Down, Source::Keyboard, 1000, 120));
        assert!(m.accept(Key::Down, Source::Keyboard, 1050, 120), "two key presses of one source are two steps");
        assert!(m.accept(Key::Down, Source::Pad, 1300, 120), "outside the window: a press of its own");
        assert!(m.accept(Key::Up, Source::Keyboard, 1310, 120), "another step is not swallowed");
        assert!(m.accept(Key::A, Source::Keyboard, 1311, 120));
        assert!(m.accept(Key::A, Source::Pad, 1312, 120), "letters are no navigation step");
    }

    #[test]
    fn window_zero_swallows_only_the_same_moment() {
        let mut m = NavMerge::new();
        assert!(m.accept(Key::Enter, Source::Pad, 500, 0));
        assert!(!m.accept(Key::Enter, Source::Keyboard, 500, 0));
        assert!(m.accept(Key::Enter, Source::Keyboard, 501, 0));
    }

    #[test]
    fn defaults() {
        // The globals are not changed here: other tests (runtime.rs) read them in parallel.
        assert!(DEFAULT_WINDOW_MS >= 50 && DEFAULT_WINDOW_MS <= 250);
        assert!(DEFAULT_REPEAT_DELAY_MS >= 150);
    }
}
