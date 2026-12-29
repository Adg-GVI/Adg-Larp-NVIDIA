//! The buttons and keys while the app is open: its own, and hidden from the game until they are
//! let go, so that closing the app does not also leave the phone. On the search page a keyboard
//! types, and the game has none of it. docs/topics/spotify.md "The phone".

use std::sync::atomic::{AtomicU8, Ordering};

use crate::ui::{self, Press};
use crate::{phone, radio};

/// The console's pad buttons (GameInput).
const A: u32 = 0x4;
const B: u32 = 0x8;
const X: u32 = 0x10;
const Y: u32 = 0x20;
const UP: u32 = 0x40;
const DOWN: u32 = 0x80;
const LEFT: u32 = 0x100;
const RIGHT: u32 = 0x200;
const ARROWS: u32 = UP | DOWN | LEFT | RIGHT;
const OURS: u32 = A | B | X | Y | ARROWS;

/// The keys that do the same (the left Ctrl is the game's own way back in its menus).
const KEYS: &[(u8, u32)] = &[
    (0x26, UP),
    (0x28, DOWN),
    (0x25, LEFT),
    (0x27, RIGHT),
    (0x0D, A),
    (0x08, B),
    (0x1B, B),
    (0xA2, B),
    (b'Q', Y),
    // The game's key for X on its phone.
    (b'R', X),
    (0x09, Y),
];
/// While a keyboard types the rest are letters: Backspace takes one back, as X does.
const TYPING: &[(u8, u32)] = &[(0x26, UP), (0x28, DOWN), (0x0D, A), (0x1B, B), (0x08, X), (0x09, Y)];
const LEFT_CTRL: u8 = 0xA2;
const LEFT_ALT: u8 = 0xA4;
/// AltGr, which Windows gives as this and the left Ctrl.
const RIGHT_ALT: u8 = 0xA5;

/// What the player plays with now: which buttons the app names.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Device {
    #[default]
    Keyboard,
    Xbox,
    PlayStation,
}

static DEVICE: AtomicU8 = AtomicU8::new(0);

pub fn device() -> Device {
    [Device::Keyboard, Device::Xbox, Device::PlayStation][usize::from(DEVICE.load(Ordering::Relaxed)).min(2)]
}

/// What the game must not see now: these buttons, and these keys.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Hidden {
    pub buttons: u32,
    pub keys: Vec<u8>,
}

/// One poll: what is down, and where the app is.
#[derive(Clone, Copy)]
struct Now<'a> {
    buttons: u32,
    keys: &'a [u8],
    open: bool,
    /// On the search page: X is held to take letters back.
    search: bool,
    /// And letters are typed there with a keyboard.
    typing: bool,
    ms: u64,
}

#[derive(Debug, Default)]
pub struct Input {
    /// Down at the last poll.
    buttons: u32,
    keys: Vec<u8>,
    /// What either was for us.
    down: u32,
    /// Pressed while the app was open: hidden until let go.
    held: Hidden,
    /// What repeats while it is down, when next, and how often it did.
    repeat: (u32, u64, u32),
    /// The last poll.
    last: u64,
}

/// Polls come every frame. A longer gap is a hitch of the game's: what was let go and pressed again
/// meanwhile looks held, and must not repeat for it.
const GAP: u64 = 60;

impl Input {
    pub const fn new() -> Input {
        Input { buttons: 0, keys: Vec::new(), down: 0, held: Hidden { buttons: 0, keys: Vec::new() }, repeat: (0, 0, 0), last: 0 }
    }

    /// `buttons` of all pads, and the keys down (virtual codes), at each poll.
    pub fn poll(&mut self, buttons: u32, keys: &[u8], device: Device) -> Hidden {
        DEVICE.store(device as u8, Ordering::Relaxed);
        let (open, search) = (phone::has_input(), ui::searching());
        let now = Now { buttons, keys, open, search, typing: search && device == Device::Keyboard, ms: radio::clock() };
        self.step(now, &mut ui::press)
    }

    fn step(&mut self, now: Now, out: &mut dyn FnMut(Press)) -> Hidden {
        let buttons = now.buttons & OURS;
        let map = if now.typing { TYPING } else { KEYS };
        let fresh: Vec<u8> = now.keys.iter().copied().filter(|k| !self.keys.contains(k)).collect();
        // Alt and Tab are Windows', and AltGr is no Ctrl.
        let not = |vk: u8| match vk {
            0x09 => now.keys.contains(&LEFT_ALT),
            LEFT_CTRL => now.keys.contains(&RIGHT_ALT),
            _ => false,
        };
        let of = |keys: &[u8]| {
            let ours = map.iter().filter(|m| keys.contains(&m.0) && !not(m.0));
            ours.fold(0, |all, m| all | m.1)
        };
        let down = buttons | of(now.keys);
        let before = std::mem::replace(&mut self.down, down);
        // A press may come by two ways, a pad and a key, and by one of them a poll later.
        let pressed = ((buttons & !self.buttons) | of(&fresh)) & !before;
        let let_go = before & !down & A != 0;
        (self.buttons, self.keys) = (buttons, now.keys.to_vec());
        self.held.buttons &= buttons;
        self.held.keys.retain(|k| now.keys.contains(k));
        if now.open {
            // One that was down before the app opened (the A that opened it) is not a press of it.
            self.held.buttons |= buttons;
            for &k in now.keys {
                if (now.typing || map.iter().any(|m| m.0 == k)) && !self.held.keys.contains(&k) {
                    self.held.keys.push(k);
                }
            }
            self.repeat.1 += now.ms.saturating_sub(self.last + GAP);
            let mut send = pressed;
            let again = down & if now.search { ARROWS | X } else { ARROWS };
            if again == 0 || again != self.repeat.0 {
                self.repeat = (again, now.ms + 380, 0);
            } else if now.ms >= self.repeat.1 {
                send |= again;
                // A long list goes by faster.
                self.repeat.2 += 1;
                self.repeat.1 = now.ms + if self.repeat.2 > 9 { 50 } else { 110 };
            }
            for (bit, p) in [
                (B, Press::Back),
                (UP, Press::Up),
                (DOWN, Press::Down),
                (LEFT, Press::Left),
                (RIGHT, Press::Right),
                (Y, Press::Page),
                (X, Press::Search),
                (A, Press::Pick),
            ] {
                if send & bit != 0 {
                    out(p);
                }
            }
            if let_go {
                out(Press::Release);
            }
            if now.typing {
                for &k in fresh.iter().filter(|k| !map.iter().any(|m| m.0 == **k)) {
                    if let Some(c) = letter(k, now.keys) {
                        out(Press::Letter(c));
                    }
                }
            }
        }
        self.last = now.ms;
        self.held.clone()
    }
}

/// What the key `vk` writes in the user's own layout, with the other keys down.
fn letter(vk: u8, down: &[u8]) -> Option<char> {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetKeyboardLayout, ToUnicodeEx};
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};
    let mut state = [0u8; 256];
    for &k in down {
        state[usize::from(k)] = 0x80;
        // Shift, Ctrl and Alt also by their names without a side.
        if let 0xA0..=0xA5 = k {
            state[usize::from(0x10 + (k - 0xA0) / 2)] = 0x80;
        }
    }
    let mut text = [0u16; 8];
    // SAFETY: plain queries, a table of 256 keys, and a buffer of the length named. The 4 leaves the
    // keyboard's own state (its dead keys) as it is.
    let n = unsafe {
        let layout = GetKeyboardLayout(GetWindowThreadProcessId(GetForegroundWindow(), std::ptr::null_mut()));
        ToUnicodeEx(u32::from(vk), 0, state.as_ptr(), text.as_mut_ptr(), text.len() as i32, 4, layout)
    };
    let text = text.get(..usize::try_from(n).ok()?)?;
    char::decode_utf16(text.iter().copied()).next()?.ok().filter(|c| !c.is_control())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(buttons: u32, keys: &[u8], open: bool, ms: u64) -> Now<'_> {
        Now { buttons, keys, open, search: false, typing: false, ms }
    }

    fn step(i: &mut Input, now: Now) -> (Hidden, Vec<Press>) {
        let mut got = Vec::new();
        let hidden = i.step(now, &mut |p| got.push(p));
        (hidden, got)
    }

    fn hidden(buttons: u32, keys: &[u8]) -> Hidden {
        Hidden { buttons, keys: keys.to_vec() }
    }

    #[test]
    fn the_game_has_every_button_while_the_app_is_closed() {
        let mut i = Input::new();
        assert_eq!(step(&mut i, at(A | B | 0x400, &[0x0D], false, 0)), (Hidden::default(), vec![]));
    }

    #[test]
    fn an_open_app_has_its_buttons_until_they_are_let_go() {
        let mut i = Input::new();
        step(&mut i, at(A, &[], false, 0));
        assert_eq!(step(&mut i, at(A, &[], true, 10)).1, [], "the press that opened it is not its own");
        assert_eq!(step(&mut i, at(0, &[], true, 20)).1, [Press::Release]);
        assert_eq!(step(&mut i, at(A | 0x400, &[], true, 30)), (hidden(A, &[]), vec![Press::Pick]));
        // B closes it, and stays hidden when the app is gone.
        assert_eq!(step(&mut i, at(B, &[], true, 40)).1, [Press::Back, Press::Release]);
        assert_eq!(step(&mut i, at(B, &[], false, 50)), (hidden(B, &[]), vec![]));
        assert_eq!(step(&mut i, at(0, &[], false, 60)).0, Hidden::default());
        assert_eq!(step(&mut i, at(B, &[], false, 70)).0, Hidden::default(), "the next one is the game's");
    }

    #[test]
    fn keys_do_the_same_and_arrows_repeat() {
        let mut i = Input::new();
        assert_eq!(step(&mut i, at(0, &[0x26, b'W'], true, 0)), (hidden(0, &[0x26]), vec![Press::Up]));
        let mut held = |from: u64, to: u64| (from..to).step_by(10).flat_map(|ms| step(&mut i, at(0, &[0x26], true, ms)).1).count();
        assert_eq!((held(10, 380), held(380, 390), held(390, 490), held(490, 500)), (0, 1, 0, 1));
        // The game stands still for 300 ms: not one more for it.
        assert_eq!((held(790, 800), held(840, 860)), (0, 1));
        assert_eq!(step(&mut i, at(0, &[0x1B], true, 900)).1, [Press::Back]);
        assert_eq!(step(&mut i, at(0, &[0x09, LEFT_ALT], true, 910)).1, [], "another window");
        assert_eq!(step(&mut i, at(0, &[LEFT_CTRL, RIGHT_ALT], true, 912)).1, [], "AltGr");
        step(&mut i, at(0, &[], true, 914));
        assert_eq!(step(&mut i, at(0, &[LEFT_CTRL], true, 916)).1, [Press::Back]);
        assert_eq!(step(&mut i, at(0, b"R", true, 920)), (hidden(0, b"R"), vec![Press::Search]));
        assert_eq!(step(&mut i, at(LEFT, &[], true, 930)).1, [Press::Left]);
        assert_eq!(step(&mut i, at(LEFT, &[0x25], true, 940)).1, [], "the same press by another way");
        assert_eq!(step(&mut i, at(0, &[0x25], true, 950)).1, []);
    }

    #[test]
    fn the_search_page_has_the_whole_keyboard() {
        let mut i = Input::new();
        let typed = |keys: &'static [u8], ms| Now { search: true, typing: true, ..at(0, keys, true, ms) };
        // The Q that turned the page is no letter, and stays hidden.
        assert_eq!(step(&mut i, at(0, b"Q", true, 0)).1, [Press::Page]);
        assert_eq!(step(&mut i, typed(b"Q", 10)), (hidden(0, b"Q"), vec![]));
        let (hides, got) = step(&mut i, typed(b"W7", 20));
        assert_eq!((hides, got), (hidden(0, b"W7"), vec![Press::Letter('w'), Press::Letter('7')]));
        assert_eq!(step(&mut i, typed(&[0xA0, b'E'], 30)).1, [Press::Letter('E')]);
        assert_eq!(step(&mut i, typed(b" ", 40)).1, [Press::Letter(' ')]);
        assert_eq!(step(&mut i, typed(&[0x08], 50)).1, [Press::Search]);
        let more: Vec<Press> = (60..=430).step_by(10).flat_map(|ms| step(&mut i, typed(&[0x08], ms)).1).collect();
        assert_eq!(more, [Press::Search], "held, it takes more back");
        assert_eq!(step(&mut i, typed(&[0xA2, b'V'], 500)).1, [], "Ctrl types nothing, and does not go back");
        assert_eq!(step(&mut i, typed(&[0x0D], 510)).1, [Press::Pick]);
        // Back at the song, Backspace still down goes nowhere.
        step(&mut i, typed(&[0x08], 520));
        assert_eq!(step(&mut i, at(0, &[0x08], true, 530)), (hidden(0, &[0x08]), vec![]));
    }
}
