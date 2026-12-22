//! CGBJ C3FPV: no black over a change into or out of first person (docs/topics/fpv.md "The black at a switch").
//!
//! The title starts a screen effect (`0xb3bb5c45`, kind 0x11) at both: one frame fully black, then a blurred
//! picture coming back. Its two calls of the effects' player are hooked and handed the name 0, which the player
//! does not hold: it returns at once (`+0x28dfd70`). The same effect elsewhere (`+0x205f020`, `+0x2e360e0`)
//! stays. `VICTORY_FPV_FADE=1` leaves the title's black in.

use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};

use crate::hooks::{Install, RegsEx};

/// `void(name, kind, delay ms, strength, u8)`.
const PLAY: usize = 0xb2_cb00;
/// First person begins (`+0x420f3e0`), and ends (`+0x420f460`).
const CALLS: [usize; 2] = [0x420_f421, 0x420_f4ab];

const LOGGED: usize = 16;
static KEPT_OUT: AtomicUsize = AtomicUsize::new(0);

unsafe extern "win64" fn keep_out(regs: *mut RegsEx) {
    // SAFETY: the thunk's registers.
    let name = std::mem::replace(unsafe { &mut (*regs).rcx }, 0) as u32;
    let n = KEPT_OUT.fetch_add(1, Relaxed) + 1;
    if n <= LOGGED {
        crate::log(&format!("view fade: {n} kept out (effect {name:#010x})"));
    }
}

pub fn install(base: usize, inst: &mut Install) -> bool {
    if std::env::var("VICTORY_FPV_FADE").is_ok_and(|v| v.trim() == "1") {
        crate::log("view fade: the title's black at a change of view stays (VICTORY_FPV_FADE=1)");
        return true;
    }
    // SAFETY: the title's code before it runs; each call is compared before it is changed.
    CALLS.iter().all(|&at| unsafe { inst.call_ex(base + at, base + PLAY, Some(keep_out), None) })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_player_is_handed_no_name() {
        // SAFETY: plain numbers.
        let mut regs: RegsEx = unsafe { std::mem::zeroed() };
        (regs.rcx, regs.rdx) = (0xb3bb_5c45, 0x11);
        // SAFETY: registers of ours.
        unsafe { keep_out(&mut regs) };
        assert_eq!((regs.rcx, regs.rdx, KEPT_OUT.load(Relaxed)), (0, 0x11, 1));
    }
}
