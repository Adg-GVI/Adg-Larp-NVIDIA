//! What the controls need from Windows and from the title's image: checked redirects of the
//! title's calls ([`hooks`]), the window, cursor and key state ([`os`]), and a few of the title's
//! own values.

pub mod hooks;
pub mod os;

use std::sync::OnceLock;
use std::time::Instant;

fn started() -> Instant {
    static START: OnceLock<Instant> = OnceLock::new();
    *START.get_or_init(Instant::now)
}

/// Microseconds on our own clock. It starts above zero: 0 is "never" to its users.
pub fn now_us() -> u64 {
    started().elapsed().as_micros() as u64 + 10_000_000
}

/// Milliseconds on our own clock ([`now_us`]).
pub fn now_ms() -> u64 {
    now_us() / 1000
}

/// The title's name hash: Bob Jenkins' one-at-a-time hash over the lower-cased bytes.
pub fn joaat(s: &str) -> u32 {
    let mut h: u32 = 0;
    for b in s.bytes() {
        h = h.wrapping_add(u32::from(b.to_ascii_lowercase()));
        h = h.wrapping_add(h << 10);
        h ^= h >> 6;
    }
    h = h.wrapping_add(h << 3);
    h ^= h >> 11;
    h.wrapping_add(h << 15)
}

// --- The title's keyboard table --------------------------------------------------------------
//
// Two 256-byte buffers indexed by virtual key (0x80 = down) and the index of the current one
// (read by the title's keyboard input source at 0x1452399C1). Our GameInput keyboard fills it.

const KEYBOARD_STATE: usize = 0x09AB_17E8;
const KEYBOARD_CURRENT: usize = 0x09AB_1AE8;

/// One copy of the current buffer.
#[derive(Clone)]
pub struct KeyTable(pub [u8; 256]);

/// Copies the current buffer, again if the title flipped buffers during the copy.
pub fn read_game_keyboard() -> KeyTable {
    let base = hooks::game_base();
    let mut t = KeyTable([0; 256]);
    if base == 0 {
        return t;
    }
    // SAFETY: static data of the mapped image (plain bytes).
    unsafe {
        let index = || std::ptr::read_volatile((base + KEYBOARD_CURRENT) as *const u32) & 1;
        let mut cur = index();
        for _ in 0..4 {
            let from = (base + KEYBOARD_STATE + 256 * cur as usize) as *const u8;
            for i in 0..256 {
                t.0[i] = std::ptr::read_volatile(from.add(i));
            }
            let after = index();
            if after == cur {
                break;
            }
            cur = after;
        }
    }
    t
}

// --- The gameplay camera's field of view -----------------------------------------------------
//
// GET_GAMEPLAY_CAM_FOV (0x143CD1EA0) asks 0x145073C10 for the camera frame (a plain load of the
// global 0x1499FECE8) and reads the float at +0x1D0 (0x143CE2089), with no null check: before a
// world camera exists the command crashes. So the global is read here, null-checked, once both
// pieces of code are seen to say that.

const FRAME_GETTER: usize = 0x0507_3C10;
/// `mov rax, [rip+0x498B0D1]` (= 0x1499FECE8); `ret`.
const FRAME_GETTER_CODE: [u8; 8] = [0x48, 0x8B, 0x05, 0xD1, 0xB0, 0x98, 0x04, 0xC3];
const FRAME_GLOBAL: usize = 0x099F_ECE8;
const FOV_LOAD: usize = 0x03CE_2089;
/// `vmovss xmm0, [rax+0x1D0]`.
const FOV_LOAD_CODE: [u8; 8] = [0xC5, 0xFA, 0x10, 0x80, 0xD0, 0x01, 0x00, 0x00];
const FOV_OFFSET: usize = 0x1D0;

/// The gameplay camera's field of view in degrees; 0 when there is no camera (boot, loading) or
/// the code differs.
pub fn gameplay_fov() -> f32 {
    let base = hooks::game_base();
    if base == 0 {
        return 0.0;
    }
    // SAFETY: code bytes of the mapped image are compared first; the global is static data; the
    // frame is the title's live camera frame object when non-null.
    unsafe {
        let code = |at: usize, want: &[u8]| std::slice::from_raw_parts((base + at) as *const u8, want.len()) == want;
        if !code(FRAME_GETTER, &FRAME_GETTER_CODE) || !code(FOV_LOAD, &FOV_LOAD_CODE) {
            return 0.0;
        }
        let frame = std::ptr::read_volatile((base + FRAME_GLOBAL) as *const usize);
        if frame < 0x10000 {
            return 0.0;
        }
        let fov = std::ptr::read_volatile((frame + FOV_OFFSET) as *const f32);
        if fov.is_finite() && (1.0..=170.0).contains(&fov) { fov } else { 0.0 }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_hash_is_the_titles() {
        // The first action the engine checks in the title's table (`engine::start`).
        assert_eq!(joaat("INPUT_ATTACK"), joaat("input_attack"));
        assert_eq!(joaat(""), 0);
        assert_eq!(joaat("a"), 0xCA2E_9442);
    }

    #[test]
    fn the_clock_never_says_never() {
        assert!(now_us() >= 10_000_000 && now_ms() >= 10_000);
    }
}
