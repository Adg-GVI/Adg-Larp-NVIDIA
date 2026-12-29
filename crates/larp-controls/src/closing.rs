//! C3NIGHT: the key that closes what a `toggle:` key opened (`[radio] Esc = close`). While the vehicle and radio menu is
//! open the title does not see that key, from the press to the release: it would pause with it as the menu closes. The host's
//! keyboard takes it out of what the title gets ([`hide`]) and the engine closes the menu at its next step.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, PoisonError};

/// The keys that close what is open now.
static CLOSERS: Mutex<Vec<u16>> = Mutex::new(Vec::new());
static KEYS: Mutex<Keys> = Mutex::new(Keys { held: Vec::new(), down: Vec::new() });
static ASKED: AtomicBool = AtomicBool::new(false);

struct Keys {
    /// Taken from the title until they are let go.
    held: Vec<u8>,
    /// Down at the last look: a key that was down before the menu opened does not close it.
    down: Vec<u8>,
}

impl Keys {
    /// With the keys `down` now: whether one of `closers` was pressed.
    fn step(&mut self, down: &[u8], closers: &[u16]) -> bool {
        self.held.retain(|vk| down.contains(vk));
        let new = |vk: &u8| closers.contains(&u16::from(*vk)) && !self.down.contains(vk);
        let pressed: Vec<u8> = down.iter().copied().filter(new).collect();
        self.held.extend(&pressed);
        self.down = down.to_vec();
        !pressed.is_empty()
    }
}

/// The keys the engine's open sections close with, at each of its steps.
pub(crate) fn set(closers: &[u16]) {
    let mut now = CLOSERS.lock().unwrap_or_else(PoisonError::into_inner);
    if *now != closers {
        *now = closers.to_vec();
    }
}

/// Whether one was pressed since the last look.
pub(crate) fn take_asked() -> bool {
    ASKED.swap(false, Ordering::AcqRel)
}

/// The keys of `down` (all that are down, at every look at the keyboard) the title must not see.
pub fn hide(down: &[u8]) -> Vec<u8> {
    let closers = CLOSERS.lock().unwrap_or_else(PoisonError::into_inner).clone();
    let mut keys = KEYS.lock().unwrap_or_else(PoisonError::into_inner);
    if keys.step(down, &closers) {
        ASKED.store(true, Ordering::Release);
    }
    keys.held.clone()
}

#[cfg(test)]
mod tests {
    use super::*;

    const ESC: u8 = 0x1B;

    #[test]
    fn c3night_the_title_never_sees_the_press_that_closes() {
        let mut k = Keys { held: Vec::new(), down: Vec::new() };
        // Closed: Esc is the title's.
        assert!(!k.step(&[ESC], &[]) && k.held.is_empty());
        // Held on as the menu opens: still the title's, and it closes nothing.
        assert!(!k.step(&[ESC, b'W'], &[0x1B]) && k.held.is_empty());
        assert!(!k.step(&[b'W'], &[0x1B]));
        // Pressed in the open menu: asks once; hidden until let go, though the menu is closed by then.
        assert!(k.step(&[b'W', ESC], &[0x1B]) && k.held == [ESC]);
        assert!(!k.step(&[b'W', ESC], &[0x1B]) && k.held == [ESC]);
        assert!(!k.step(&[ESC], &[]) && k.held == [ESC]);
        assert!(!k.step(&[], &[]) && k.held.is_empty());
        // The next press pauses again.
        assert!(!k.step(&[ESC], &[]) && k.held.is_empty());
    }
}
