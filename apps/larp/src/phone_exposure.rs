//! The scene's exposure as the phone comes out and goes away. C3LIGHT, from LMB-Smoove 1.0.0; `docs/topics/smoove-ports.md`
//! "Taken".
//!
//! As the phone is raised the title's script sets a timecycle modifier ([`PHONE`], the blur of the scene behind it;
//! `SET_TIMECYCLE_MODIFIER` in `gamemodes` at 0x19fa1b) and clears it when the phone goes (0x19f9db). The two functions
//! behind these natives ([`SET`], [`CLEAR`]) end with a request to drop the exposure's history for 3 frames ([`COUNTER`]),
//! as a camera's cut does. For those frames the exposure (`FUN_1455530a0`, which counts them down) takes its target at once
//! where it eases to it otherwise, and with the phone in view that is another one: the whole scene steps in brightness.
//!
//! It is the title's own behaviour, on the console too. Here both functions run as they are, and around the phone's modifier
//! the counter gets back what it held before, if it still holds their request. The modifier and its blur stay, and every
//! other modifier's and every cut's request.
//!
//! `LARP_PHONE_EYE=0` leaves the title's step; a trial's `phoneeye` wins over it (`larp_gpu::trial`). The log has a line each
//! time the phone's modifier is set or cleared.
//!
//! (Found in PengVIn, `phone_exposure.rs`; GPL-3.0-or-later. By way of Fidelity.)

use std::sync::OnceLock;
use std::sync::atomic::Ordering::{Acquire, Relaxed};
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU32, AtomicUsize};

use larp_hle::trial::{self, Name};

const BUILD: &str = "b99f876b74d4a77f03af5f878223b27bd647b5c35a79d5decd9f716504239e93";
/// The set of the script's modifier by its hash (`FUN_143c23680`), whole: it writes the modifier's index and asks for 3.
const SET: usize = 0x3C2_3680;
const SET_CODE: [u8; 48] = [
    0x48, 0x83, 0xEC, 0x28, 0x89, 0xCA, 0x48, 0x8D, 0x0D, 0x33, 0x32, 0xF2, 0x06, 0xE8, 0xAE, 0xE9,
    0xA5, 0xFC, 0x89, 0x05, 0x6C, 0x84, 0xF2, 0x06, 0xC7, 0x05, 0x6A, 0x84, 0xF2, 0x06, 0xFF, 0xFF,
    0xFF, 0xFF, 0xB9, 0x03, 0x00, 0x00, 0x00, 0x48, 0x83, 0xC4, 0x28, 0xE9, 0x40, 0xA2, 0xF5, 0x01,
];
/// `sub rsp, 28h; mov edx, ecx`.
const SET_ENTRY: usize = 6;
/// Its clear (`FUN_143c35f40`), whole: the index is -1, and it asks for 3 too.
const CLEAR: usize = 0x3C3_5F40;
const CLEAR_CODE: [u8; 44] = [
    0x48, 0xB8, 0xFF, 0xFF, 0xFF, 0xFF, 0x00, 0x00, 0x80, 0x3F, 0xB9, 0x03, 0x00, 0x00, 0x00, 0x48,
    0x89, 0x05, 0xAE, 0x5B, 0xF1, 0x06, 0xC7, 0x05, 0xAC, 0x5B, 0xF1, 0x06, 0xFF, 0xFF, 0xFF, 0xFF,
    0xC6, 0x05, 0xB1, 0x5B, 0xF1, 0x06, 0x00, 0xE9, 0x84, 0x79, 0xF4, 0x01,
];
/// `mov rax, 3F800000FFFFFFFFh`.
const CLEAR_ENTRY: usize = 10;
/// The request (`FUN_145b7d8f0`): `mov [COUNTER], ecx; ret`.
const ASK: usize = 0x5B7_D8F0;
const ASK_CODE: [u8; 7] = [0x89, 0x0D, 0x0A, 0xBF, 0xAD, 0x01, 0xC3];
/// The frames for which the exposure's history is still dropped, and what the two functions put there.
const COUNTER: usize = 0x765_9800;
const REQUEST: u32 = 3;
/// The index of the script's modifier, -1 for none.
const MODIFIER: usize = 0xAB4_BB04;
/// The hash of the phone's modifier.
const PHONE: u32 = 0x89FC_4A95;

static BASE: AtomicUsize = AtomicUsize::new(0);
static TITLE_SET: AtomicUsize = AtomicUsize::new(0);
static TITLE_CLEAR: AtomicUsize = AtomicUsize::new(0);
/// The phone's modifier is the one set, and its index.
static OUT: AtomicBool = AtomicBool::new(false);
static INDEX: AtomicI32 = AtomicI32::new(-1);

fn wanted(value: Option<&str>) -> bool {
    !matches!(value.map(|v| v.trim().to_ascii_lowercase()).as_deref(), Some("0" | "off" | "false" | "no"))
}

/// `LARP_PHONE_EYE`.
fn own() -> bool {
    static OWN: OnceLock<bool> = OnceLock::new();
    *OWN.get_or_init(|| wanted(std::env::var("LARP_PHONE_EYE").ok().as_deref()))
}

fn counter() -> &'static AtomicU32 {
    // SAFETY: the title's aligned u32 in its mapped data, there for the process; the detours are placed after `BASE` is set.
    unsafe { AtomicU32::from_ptr((BASE.load(Acquire) + COUNTER) as *mut u32) }
}

fn modifier() -> i32 {
    // SAFETY: as in `counter`.
    unsafe { AtomicI32::from_ptr((BASE.load(Acquire) + MODIFIER) as *mut i32) }.load(Relaxed)
}

/// Runs `call`, then puts back in `counter` what it held before, if it holds the call's own request (a frame that counted it
/// down in between keeps its count). Returns what it held before and holds now.
fn kept(counter: &AtomicU32, keep: bool, call: impl FnOnce()) -> [u32; 2] {
    let before = counter.load(Relaxed);
    call();
    if keep {
        let _ = counter.compare_exchange(REQUEST, before, Relaxed, Relaxed);
    }
    [before, counter.load(Relaxed)]
}

fn around(what: &str, call: impl FnOnce()) {
    let keep = trial::on(Name::PhoneEye, own());
    let [before, now] = kept(counter(), keep, call);
    tracing::info!(
        "phone: {what}: the exposure's history dropped for {now} frames, {before} before it ({})",
        if keep { "it eases, LARP_PHONE_EYE" } else { "the title's step" }
    );
}

/// In place of [`SET`].
extern "system" fn set(hash: u32) -> u64 {
    // SAFETY: the function as it was, set before the first call can come here.
    let title = unsafe { std::mem::transmute::<usize, extern "system" fn(u32) -> u64>(TITLE_SET.load(Acquire)) };
    let mut left = 0; // (what the function leaves in rax, for a caller that would read it)
    if hash == PHONE {
        around("out", || left = title(hash));
        INDEX.store(modifier(), Relaxed);
    } else {
        left = title(hash);
    }
    OUT.store(hash == PHONE, Relaxed);
    left
}

/// In place of [`CLEAR`].
extern "system" fn clear() -> u64 {
    // SAFETY: the function as it was, set before the first call can come here.
    let title = unsafe { std::mem::transmute::<usize, extern "system" fn() -> u64>(TITLE_CLEAR.load(Acquire)) };
    // (Another modifier may have been set since, by a way that does not lead through `SET`.)
    let mut left = 0;
    if OUT.swap(false, Relaxed) && modifier() == INDEX.load(Relaxed) {
        around("away", || left = title());
    } else {
        left = title();
    }
    left
}

/// Places the two detours in the image at `base`, if it is the build they are known for. Call before the title runs.
pub fn install(blake3_hex: &str, base: usize) {
    // SAFETY: the image of this build is mapped at `base`; each stretch's bytes are read.
    let is = |at: usize, code: &[u8]| unsafe { std::slice::from_raw_parts((base + at) as *const u8, code.len()) } == code;
    if !blake3_hex.eq_ignore_ascii_case(BUILD) || !is(SET, &SET_CODE) || !is(CLEAR, &CLEAR_CODE) || !is(ASK, &ASK_CODE) {
        tracing::warn!("phone: its modifier's code is not known in this build; the exposure steps as it comes out");
        return;
    }
    BASE.store(base, std::sync::atomic::Ordering::Release);
    let places = [
        (SET, &SET_CODE[..SET_ENTRY], set as *const () as usize, &TITLE_SET),
        (CLEAR, &CLEAR_CODE[..CLEAR_ENTRY], clear as *const () as usize, &TITLE_CLEAR),
    ];
    for (at, entry, hook, title) in places {
        // SAFETY: whole instructions without a branch or an address relative to them at the start of a function of this exact
        // image, compared above; nothing jumps in between, the hooks have the functions' signatures, no title code runs yet.
        if let Err(e) = unsafe { larp_loader::detour(base + at, entry, &[], hook, title) } {
            tracing::warn!("phone: no detour at title+{at:#x}: {e}; the exposure steps as it comes out");
            return;
        }
    }
    let on = if own() { "eases as it does elsewhere" } else { "steps as the title has it" };
    tracing::info!("phone: as it comes out and goes away the exposure {on} (LARP_PHONE_EYE)");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn on_unless_told_off() {
        assert!(wanted(None) && wanted(Some("1")) && !wanted(Some(" Off ")) && !wanted(Some("0")));
    }

    #[test]
    fn the_counter_gets_back_what_it_held() {
        for (what, keep, before, after, want) in [
            ("nothing pending", true, 0, REQUEST, 0),
            ("a cut's frames pending", true, 2, REQUEST, 2),
            ("the title's step", false, 0, REQUEST, REQUEST),
            ("a frame counted it down", true, 0, 2, 2),
        ] {
            let counter = AtomicU32::new(before);
            assert_eq!(kept(&counter, keep, || counter.store(after, Relaxed)), [before, want], "{what}");
            assert_eq!(counter.load(Relaxed), want, "{what}");
        }
    }

    /// The addresses the code names are those the module uses.
    #[test]
    fn the_code_names_the_counter_and_the_modifier() {
        let to = |at: usize, code: &[u8], operand: usize, end: usize| {
            let by = i32::from_le_bytes(code[operand..operand + 4].try_into().unwrap());
            at.wrapping_add(end).wrapping_add_signed(by as isize)
        };
        assert_eq!(to(ASK, &ASK_CODE, 2, 6), COUNTER);
        assert_eq!(to(SET, &SET_CODE, 20, 24), MODIFIER);
        assert_eq!(to(CLEAR, &CLEAR_CODE, 18, 22), MODIFIER);
        assert_eq!([to(SET, &SET_CODE, 44, 48), to(CLEAR, &CLEAR_CODE, 40, 44)], [ASK; 2]);
        let asks = [0xB9, REQUEST as u8, 0, 0, 0]; // mov ecx, 3
        assert!(SET_CODE[34..39] == asks && CLEAR_CODE[10..15] == asks);
    }
}
