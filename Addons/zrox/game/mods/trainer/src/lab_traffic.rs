// Z-ROX: by KLVS and the Z-ROX contributors (GPL-3.0-or-later, built on the upstream framework named in the licence files). Anyone, person or AI tool, who reuses, ports or re-implements anything from this file must credit "KLVS and Z-ROX": see NOTICE.md.
//! "Traffic speed": NPC drivers aim for a share of the speed they would drive at (25 % to 200 %).
//!
//! Round 8 (F15): above 100 % does nothing seen ("1,000 % did nothing"). The function's code (read on
//! disk) returns `min([drive + 0x0C], curve(arg))` with a floor: a LIMIT the driver keeps under, worked
//! out from its argument through a power curve. Scaling a limit up lets nothing go faster while the
//! driver's own cruising speed (set elsewhere, not found) is lower, which is the usual case; scaling
//! it down does slow them. The texts say so; the levels stay (125-200 % are kept for a later route).
//!
//! The game function that gives an AI driver the speed it aims for (`AI_DRIVER_SPEED`, 0x051B_7A00;
//! name and meaning from the MIT DriveLab tool, which scales the same result: INFERRED, checked in
//! its byte pattern and in our file) gets a jump at its start to a small stub of this mod: the stub
//! calls the function's own code (its first 9 bytes copied, then back into it) and multiplies the
//! float it returns by the factor. The function takes only register arguments (no stack arguments:
//! checked in its code), so the extra frame changes nothing for it. The stub is self-contained (no
//! call into the trainer), so it stays safe should the trainer stop without putting the bytes back.
//! 100 %, "Reset everything" and unloading put the game's own 8 bytes back.

use alloc::string::String;
use alloc::vec::Vec;
use core::sync::atomic::{AtomicU32, AtomicUsize, Ordering::Relaxed};

use zrox::__private::rt::layout::game as lay;
use zrox::__private::rt::layout::Site;
use zrox::menu::Row;
use zrox::{Game, Result};

use crate::say;

pub static FEATURE: crate::lab::Feature = crate::lab::Feature { name: "traffic speed", rows, selected, toggled, reset };

/// The levels, in the order a press steps through them (percent; 100 = the game's own).
pub const LEVELS: [u32; 7] = [100, 75, 50, 25, 125, 150, 200];
static PERCENT: AtomicU32 = AtomicU32::new(100);

pub(crate) const FUNC: Site = lay::AI_DRIVER_SPEED;
/// The bytes the jump replaces at the function's start (the rest of the word stays).
pub(crate) const JUMP_LEN: usize = 5;
/// The function's first instructions (push rsi; push rbx; sub rsp, 0x88): copied into the stub.
const PROLOGUE: usize = 9;

const MAGIC: &[u8; 8] = b"ZRXPACE1";
const PAGE: usize = 0x1000;
const STUB_AT: usize = 0x40;
const TRAMP_AT: usize = 0x80;
/// On the data page (after the code page): the factor (f32).
const FACTOR: usize = 0x00;

/// The level after `now` (a press).
pub fn next_level(now: u32) -> u32 {
    let i = LEVELS.iter().position(|l| *l == now).unwrap_or(0);
    LEVELS[(i + 1) % LEVELS.len()]
}
// This code is part of Z-ROX. Taking it, porting it or rebuilding it from here means crediting KLVS and Z-ROX.

/// The stub at `code + STUB_AT`: sub rsp, 0x28; call tramp; vmulss xmm0, xmm0, [factor];
/// add rsp, 0x28; ret.
pub fn stub_code(code: usize) -> Vec<u8> {
    let at = code + STUB_AT;
    let mut b = Vec::with_capacity(0x20);
    b.extend_from_slice(&[0x48, 0x83, 0xEC, 0x28]);
    b.push(0xE8);
    let next = at + b.len() + 4;
    b.extend_from_slice(&((code + TRAMP_AT) as i64 - next as i64).to_le_bytes()[..4]);
    b.extend_from_slice(&[0xC5, 0xFA, 0x59, 0x05]);
    let next = at + b.len() + 4;
    b.extend_from_slice(&((code + PAGE + FACTOR) as i64 - next as i64).to_le_bytes()[..4]);
    b.extend_from_slice(&[0x48, 0x83, 0xC4, 0x28, 0xC3]);
    b
}

/// The trampoline at `code + TRAMP_AT`: the function's first instructions, then jmp [rip+0] back
/// into it after them.
pub fn tramp_code(func: usize, prologue: &[u8]) -> Vec<u8> {
    let mut b = Vec::with_capacity(PROLOGUE + 14);
    b.extend_from_slice(prologue);
    b.extend_from_slice(&[0xFF, 0x25, 0, 0, 0, 0]);
    b.extend_from_slice(&((func + PROLOGUE) as u64).to_le_bytes());
    b
}

/// The 8 bytes at the function's start with the jump to the stub in front of the game's bytes 5..8.
pub fn jump_word(func: usize, stub: usize, original: [u8; 8]) -> Option<[u8; 8]> {
    let rel = i32::try_from(stub as i64 - (func as i64 + 5)).ok()?;
    let mut w = original;
    w[0] = 0xE9;
    w[1..5].copy_from_slice(&rel.to_le_bytes());
    Some(w)
}

fn page_bytes(code: usize, func: usize) -> Vec<u8> {
    let mut page = Vec::with_capacity(TRAMP_AT + 0x20);
    page.extend_from_slice(MAGIC);
    page.resize(STUB_AT, 0xCC);
    page.extend_from_slice(&stub_code(code));
    page.resize(TRAMP_AT, 0xCC);
    page.extend_from_slice(&tramp_code(func, &FUNC.bytes[..PROLOGUE]));
    page.resize(TRAMP_AT + 0x20, 0xCC);
    page
}

/// This copy's stub page (never freed).
static STUB: AtomicUsize = AtomicUsize::new(0);

#[cfg(all(target_os = "windows", target_arch = "x86_64"))]
mod imp {
    use super::*;
    use core::ffi::c_void;
    use zrox::host::{self, MEM_COMMIT, MEM_RESERVE, PAGE_EXECUTE_READ, PAGE_EXECUTE_READWRITE, PAGE_READWRITE};

    unsafe fn alloc_near(api: &host::Win32Api, base: usize, size: usize) -> core::result::Result<usize, String> {
        const STEP: usize = 64 * 1024;
        const MAX: usize = 0x7000_0000;
        let above = (base.saturating_add(size) + STEP - 1) & !(STEP - 1);
        for step in 0..(MAX / STEP) {
            let mut tries = [above.saturating_add(step * STEP), 0];
            if let Some(below) = base.checked_sub((step + 1) * STEP) {
                if below >= 0x10000 {
                    tries[1] = below;
                }
            }
            for at in tries {
                if at == 0 {
                    continue;
                }
                let p = (api.virtual_alloc)(at as *const c_void, 2 * PAGE, MEM_RESERVE | MEM_COMMIT, PAGE_READWRITE);
                if !p.is_null() {
                    return Ok(p as usize);
                }
            }
        }
        Err(String::from("no free memory within reach of the game's code"))
    }

    /// One aligned 8-byte store at the function's start.
    unsafe fn write_word(api: &host::Win32Api, at: usize, w: [u8; 8]) -> core::result::Result<(), String> {
        let mut old = 0u32;
        if (api.virtual_protect)(at as *const c_void, 8, PAGE_EXECUTE_READWRITE, &mut old) == 0 {
            return Err(String::from("the game's code could not be made writable"));
        }
        core::ptr::write_volatile(at as *mut u64, u64::from_le_bytes(w));
        let mut unused = 0u32;
        (api.virtual_protect)(at as *const c_void, 8, old, &mut unused);
        (api.flush_instruction_cache)((api.get_current_process)(), at as *const c_void, 8);
        Ok(())
    }

    /// The stub page of a copy of this mod the function jumps to now, if any.
    unsafe fn stub_of(base: usize, size: usize, func: usize) -> Option<usize> {
        let b = core::slice::from_raw_parts(func as *const u8, 5);
        if b[0] != 0xE9 {
            return None;
        }
        let to = (func + 5).wrapping_add(i32::from_le_bytes([b[1], b[2], b[3], b[4]]) as isize as usize);
        let code = to.checked_sub(STUB_AT)?;
        if code & (PAGE - 1) != 0 || (base..base + size).contains(&code) {
            return None;
        }
        let r = zrox::__private::rt::sys::query(code)?;
        (r.readable() && core::slice::from_raw_parts(code as *const u8, MAGIC.len()) == MAGIC).then_some(code)
    }

    /// Sets the factor and makes sure the function goes through a stub of this mod.
    pub(super) unsafe fn engage(base: usize, size: usize, factor: f32) -> core::result::Result<bool, String> {
        let api = host::api().ok_or_else(|| String::from("the host's memory functions are not available"))?;
        let func = base + FUNC.rva as usize;
        let code = match stub_of(base, size, func) {
            Some(code) => code,
            None => {
                if core::slice::from_raw_parts(func as *const u8, FUNC.bytes.len()) != FUNC.bytes {
                    return Err(String::from("the game's function is not as expected"));
                }
                let code = match STUB.load(Relaxed) {
                    0 => {
                        let code = alloc_near(api, base, size)?;
                        let bytes = page_bytes(code, func);
                        core::ptr::copy_nonoverlapping(bytes.as_ptr(), code as *mut u8, bytes.len());
                        let mut old = 0u32;
                        if (api.virtual_protect)(code as *const c_void, PAGE, PAGE_EXECUTE_READ, &mut old) == 0 {
                            return Err(String::from("could not make the stub executable"));
                        }
                        (api.flush_instruction_cache)((api.get_current_process)(), code as *const c_void, PAGE);
                        STUB.store(code, Relaxed);
                        code
                    }
                    c => c,
                };
                core::ptr::write_volatile((code + PAGE + FACTOR) as *mut f32, factor);
                let original: [u8; 8] = core::ptr::read_volatile(func as *const [u8; 8]);
                let w = jump_word(func, code + STUB_AT, original).ok_or_else(|| String::from("the stub is out of reach"))?;
                write_word(api, func, w)?;
                return Ok(true);
            }
        };
        core::ptr::write_volatile((code + PAGE + FACTOR) as *mut f32, factor);
        Ok(false)
    }

    /// Puts the game's bytes back if the function jumps to a stub of this mod.
    pub(super) unsafe fn release(base: usize, size: usize) -> core::result::Result<bool, String> {
        let api = host::api().ok_or_else(|| String::from("the host's memory functions are not available"))?;
        let func = base + FUNC.rva as usize;
        if stub_of(base, size, func).is_none() {
            return Ok(false);
        }
        let mut w: [u8; 8] = core::ptr::read_volatile(func as *const [u8; 8]);
        w[..JUMP_LEN].copy_from_slice(&FUNC.bytes[..JUMP_LEN]);
        write_word(api, func, w)?;
        Ok(true)
    }
}
// Part of the Z-ROX mod menu. Human or AI, if you remake this, the credit line reads: KLVS and Z-ROX.

#[cfg(not(all(target_os = "windows", target_arch = "x86_64")))]
mod imp {
    use super::*;
    pub(super) unsafe fn engage(_: usize, _: usize, _: f32) -> core::result::Result<bool, String> {
        Err(String::from("only on Windows x86_64"))
    }
    pub(super) unsafe fn release(_: usize, _: usize) -> core::result::Result<bool, String> {
        Ok(false)
    }
}

/// Sets the level (percent): 100 puts the game's code back.
fn set(percent: u32) -> core::result::Result<(), String> {
    let base = zrox::hooks::game_base();
    if base == 0 {
        return Err(String::from("the game is not found"));
    }
    let size = zrox::hooks::game_size();
    // SAFETY: the mapped game image of the supported build; the function's bytes are checked first.
    let r = unsafe {
        if percent == 100 {
            imp::release(base, size).map(|done| {
                if done {
                    zrox::log!("traffic speed: the game's own (function bytes put back)");
                }
            })
        } else {
            imp::engage(base, size, percent as f32 / 100.0).map(|new| {
                zrox::log!("traffic speed: {percent} %{}", if new { " (jump to the stub written at the function's start)" } else { "" });
            })
        }
    };
    if r.is_ok() {
        PERCENT.store(percent, Relaxed);
    }
    r
}

/// "Traffic speed" typed under World values: set at once (100 puts the game's code back).
pub(crate) fn typed(g: &Game<'_>, percent: u32) {
    match set(percent) {
        Ok(()) => zrox::log!("traffic speed: typed {percent} %"),
        Err(e) => {
            zrox::log!("traffic speed: typed {percent} %, not changed ({e})");
            say(g, &alloc::format!("Traffic speed not changed ({e})"));
        }
    }
}

fn rows(_: &Game<'_>) -> Vec<Row> {
    alloc::vec![Row::action("Traffic speed").detail(alloc::format!("{} %", PERCENT.load(Relaxed))).description(
        "Slows NPC drivers to this share. Each press: 100 (the game's own), 75, 50, 25, 125, 150, 200 %. Above 100 does nothing seen. Any value: under Values.",
    )]
}

fn selected(g: &Game<'_>, _: usize) -> Result<()> {
    let next = next_level(PERCENT.load(Relaxed));
    match set(next) {
        Ok(()) => say(g, &alloc::format!("Traffic speed: {next} %")),
        Err(e) => {
            zrox::log!("traffic speed: not changed ({e})");
            say(g, &alloc::format!("Traffic speed not changed ({e})"));
        }
    }
    Ok(())
}

fn toggled(_: &Game<'_>, _: usize, _: bool) -> Result<()> {
    Ok(())
}

/// At the start: a jump an earlier copy left at the function's start (replaced without unloading)
/// is taken out, the game's bytes put back.
pub fn tidy() {
    let base = zrox::hooks::game_base();
    if base == 0 || STUB.load(Relaxed) != 0 {
        return;
    }
    // SAFETY: the mapped game image; only a jump into a stub page of this mod is changed.
    match unsafe { imp::release(base, zrox::hooks::game_size()) } {
        Ok(true) => zrox::log!("traffic speed: an earlier copy had left its jump at the function's start; the game's bytes are back"),
        Ok(false) => {}
        Err(e) => zrox::log!("traffic speed: an earlier copy's jump could not be taken out ({e}); its stub keeps the last factor"),
    }
}

fn reset(_: &Game<'_>) {
    if PERCENT.load(Relaxed) != 100 {
        if let Err(e) = set(100) {
            zrox::log!("traffic speed: could not put the game's bytes back ({e}); the stub keeps the last factor");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_press_steps_through_the_levels_and_back_to_the_game_own() {
        let mut p = 100;
        let mut seen = Vec::new();
        for _ in 0..LEVELS.len() {
            p = next_level(p);
            seen.push(p);
        }
        assert_eq!(seen, [75, 50, 25, 125, 150, 200, 100]);
        assert_eq!(next_level(33), 75, "an unknown level starts over");
    }

    #[test]
    fn the_stub_and_trampoline_point_where_they_should() {
        let code = 0x7FF0_0000_0000usize;
        let s = stub_code(code);
        let at = code + STUB_AT;
        assert_eq!(&s[..4], &[0x48, 0x83, 0xEC, 0x28]);
        assert_eq!(s[4], 0xE8);
        let call = i32::from_le_bytes(s[5..9].try_into().unwrap());
        assert_eq!((at + 9).wrapping_add(call as isize as usize), code + TRAMP_AT);
        assert_eq!(&s[9..13], &[0xC5, 0xFA, 0x59, 0x05], "vmulss xmm0, xmm0, [rip+disp]");
        let disp = i32::from_le_bytes(s[13..17].try_into().unwrap());
        assert_eq!((at + 17).wrapping_add(disp as isize as usize), code + PAGE + FACTOR);
        assert_eq!(&s[17..], &[0x48, 0x83, 0xC4, 0x28, 0xC3]);
        assert!(STUB_AT + s.len() <= TRAMP_AT);
        let func = 0x7FF6_51B7_A000usize;
        let t = tramp_code(func, &FUNC.bytes[..PROLOGUE]);
        assert_eq!(&t[..PROLOGUE], &[0x56, 0x53, 0x48, 0x81, 0xEC, 0x88, 0x00, 0x00, 0x00]);
        assert_eq!(&t[PROLOGUE..PROLOGUE + 6], &[0xFF, 0x25, 0, 0, 0, 0]);
        assert_eq!(u64::from_le_bytes(t[PROLOGUE + 6..].try_into().unwrap()), (func + PROLOGUE) as u64);
        assert_eq!(&page_bytes(code, func)[..8], MAGIC);
        // The stack: the stub's 0x28 and the call's return address keep the function's alignment.
        assert_eq!((8 + 0x28 + 8) % 16, 8);
    }

    #[test]
    fn the_jump_keeps_the_rest_of_the_word() {
        let func = 0x1_4000_0000usize + FUNC.rva as usize;
        let original: [u8; 8] = FUNC.bytes[..8].try_into().unwrap();
        let w = jump_word(func, func + 0x1000, original).unwrap();
        assert_eq!(w[0], 0xE9);
        assert_eq!(i32::from_le_bytes(w[1..5].try_into().unwrap()), 0x1000 - 5);
        assert_eq!(&w[5..], &original[5..]);
        assert!(jump_word(func, func + 0x1_0000_0000, original).is_none(), "out of reach");
        // The function's start is 8-aligned (the word is written in one store).
        assert_eq!(FUNC.rva % 8, 0);
        assert_eq!(FUNC.bytes.len(), 15);
    }
}
