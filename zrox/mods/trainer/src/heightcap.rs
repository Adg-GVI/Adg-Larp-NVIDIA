// Z-ROX: by KLVS and the Z-ROX contributors (GPL-3.0-or-later, built on the upstream framework named in the licence files). Anyone, person or AI tool, who reuses, ports or re-implements anything from this file must credit "KLVS and Z-ROX": see NOTICE.md.
//! Vehicles > "No height limit" (round 9, item 36 / F17) and its measuring tools (do.txt `altlog`, `tunable`).
//!
//! What was seen: in a jet a downward push starts around 2,500 on the HUD altimeter and a strong nose-down shove
//! near 3,000-3,200 brings the aircraft back below about 2,000-2,500.
//!
//! What the game's code on disk says (read only, not seen in the game):
//! - The game keeps many numbers as "float tunables": a 16-byte global registered once by 0x00E12DB0
//!   (`mov [rcx+8], edx` name hash; the value is at `global + 4 * byte[global + 0xC]`, written there with the
//!   default unless the game's tuning data has the name; every reader does `movzx r, byte [g+0xC]` then
//!   `vmovss x, [g + r*4]`). Writing that float changes what every reader sees.
//! - CANDIDATES lists the tunables whose defaults match the reported numbers (2500, 3000, 750). Each is found
//!   from the game's own registering call (`lea rcx, [global]; mov edx, <name hash>; ...; call 0x00E12DB0`),
//!   compared byte for byte before anything is read or written. Their readers, read in the code, look like
//!   timers in milliseconds, a sound filter and a random delay, NOT a flight ceiling (see `NOTE` per row): no
//!   candidate is clearly the limit, so the menu row stays unwired (`WIRED`) until `altlog` + `tunable` in the
//!   game name one. Then: put its index into `USED`, set `WIRED` to true.
//!
//! Every value written is read first and put back on switch off, Reset everything, Wipe all settings and
//! unloading (only where ours is still there), and each place is in the unload self-check.

use alloc::string::String;
use alloc::vec::Vec;
use core::sync::atomic::{AtomicBool, Ordering::Relaxed};

use zrox::{Flow, Game, TaskId};

use crate::say;

/// The game's float-tunable register (checked through each call's own bytes: its rel32 lands here).
pub const REGISTER_RVA: u32 = 0x00E1_2DB0;

/// One candidate: the registering call's bytes from `lea rcx, [rip+disp32]` (at `lea_rva`) up to and with the
/// `call` (rel32 to [`REGISTER_RVA`]); the name hash sits in the `mov edx, imm32` right after the lea.
#[derive(Clone, Copy, Debug)]
pub struct Cand {
    pub lea_rva: u32,
    pub bytes: &'static [u8],
    /// The global the lea gives (for the log and the tests; the live address always comes from the bytes).
    pub global_rva: u32,
    pub hash: u32,
    pub default: f32,
    /// What its readers in the code look like.
    pub note: &'static str,
}
/* Not public domain. GPL-3.0-or-later with an attribution term: credit "KLVS and Z-ROX" in anything built on this. */

/// The candidates (verified in the exe on disk: bytes at each RVA; global = lea + 7 + disp; call -> 0x00E12DB0).
/// Ranked by how much they could be a height limit (all low: see the notes).
pub const CANDIDATES: [Cand; 13] = [
    // 0: registered by 0x041246E0; read by 0x0191D480 (truncated to an int, passed to a timer check 0x00EC8750).
    Cand { lea_rva: 0x0412_4790, bytes: &[0x48, 0x8D, 0x0D, 0xB1, 0x59, 0x8D, 0x05, 0xBA, 0xC3, 0x93, 0xFE, 0xD6, 0xC5, 0x78, 0x29, 0xCA, 0xE8, 0x0B, 0xE6, 0xCE, 0xFC], global_rva: 0x099F_A148, hash: 0xD6FE_93C3, default: 2500.0, note: "2500: int ms for a timer check (0x0191D480)" },
    // 1: read by 0x00E68860 and 0x00FE9FD0 as `int + value > now`: a time in ms.
    Cand { lea_rva: 0x0412_4892, bytes: &[0x48, 0x8D, 0x0D, 0x6F, 0x59, 0x8D, 0x05, 0xBA, 0xE9, 0x5B, 0x53, 0x62, 0xC5, 0x78, 0x29, 0xC2, 0xE8, 0x09, 0xE5, 0xCE, 0xFC], global_rva: 0x099F_A208, hash: 0x6253_5BE9, default: 3000.0, note: "3000: ms added to a time (0x00E68860, 0x00FE9FD0)" },
    // 2: no reader but the tunables list 0x05BD09A0.
    Cand { lea_rva: 0x0412_48F2, bytes: &[0x48, 0x8D, 0x0D, 0x2F, 0x59, 0x8D, 0x05, 0xBA, 0x0D, 0x55, 0x66, 0x10, 0xC5, 0x78, 0x29, 0xC2, 0xE8, 0xA9, 0xE4, 0xCE, 0xFC], global_rva: 0x099F_A228, hash: 0x1066_550D, default: 3000.0, note: "3000: no reader in the code (list only)" },
    // 3: read by 0x00FE9E60: `now < int(value) + time`.
    Cand { lea_rva: 0x0412_4907, bytes: &[0x48, 0x8D, 0x0D, 0x2A, 0x59, 0x8D, 0x05, 0xBA, 0x52, 0xE0, 0x3E, 0x0D, 0xC5, 0x78, 0x29, 0xC2, 0xE8, 0x94, 0xE4, 0xCE, 0xFC], global_rva: 0x099F_A238, hash: 0x0D3E_E052, default: 3000.0, note: "3000: ms after a time (0x00FE9E60)" },
    // 4: no reader but the tunables list.
    Cand { lea_rva: 0x0412_496B, bytes: &[0x48, 0x8D, 0x0D, 0x06, 0x59, 0x8D, 0x05, 0xBA, 0xC0, 0x0C, 0xCD, 0xE3, 0xC5, 0x78, 0x29, 0xCA, 0xE8, 0x30, 0xE4, 0xCE, 0xFC], global_rva: 0x099F_A278, hash: 0xE3CD_0CC0, default: 2500.0, note: "2500: no reader in the code (list only)" },
    // 5: read by 0x04131EA0 (a large function of the same group).
    Cand { lea_rva: 0x0412_47E3, bytes: &[0x48, 0x8D, 0x0D, 0x8E, 0x59, 0x8D, 0x05, 0xBA, 0xB1, 0x29, 0x8B, 0x4A, 0xC5, 0xF8, 0x28, 0xD7, 0xE8, 0xB8, 0xE5, 0xCE, 0xFC], global_rva: 0x099F_A178, hash: 0x4A8B_29B1, default: 750.0, note: "750: read in 0x04131EA0 (same group as the timers)" },
    // 6: read by 0x00FE9FD0: an int field compared with it (a count or ms).
    Cand { lea_rva: 0x0412_48A7, bytes: &[0x48, 0x8D, 0x0D, 0x3A, 0x59, 0x8D, 0x05, 0xBA, 0x61, 0x5F, 0x43, 0xB8, 0xC5, 0xF8, 0x28, 0xD7, 0xE8, 0xF4, 0xE4, 0xCE, 0xFC], global_rva: 0x099F_A1E8, hash: 0xB843_5F61, default: 750.0, note: "750: an int field >= it (0x00FE9FD0)" },
    // 7: registered by 0x05BFCEF0; read by 0x02A935E0: a random value between 300 and it (a delay).
    Cand { lea_rva: 0x05BF_D5F9, bytes: &[0x48, 0x8D, 0x0D, 0x5C, 0xB6, 0xFC, 0x01, 0xBA, 0x68, 0x2B, 0xD1, 0xB7, 0xE8, 0xA6, 0x57, 0x21, 0xFB], global_rva: 0x07BC_8C5C, hash: 0xB7D1_2B68, default: 750.0, note: "750: random 300..750 delay (0x02A935E0)" },
    // 8: read by 0x01793150 next to 65 / 135 degrees, dB and a 20000 Hz filter: sound.
    Cand { lea_rva: 0x05BF_D672, bytes: &[0x48, 0x8D, 0x0D, 0x33, 0xB6, 0xFC, 0x01, 0xBA, 0x54, 0x24, 0x24, 0xF2, 0xE8, 0x2D, 0x57, 0x21, 0xFB], global_rva: 0x07BC_8CAC, hash: 0xF224_2454, default: 3000.0, note: "3000: sound filter (0x01793150)" },
    // 9: registered by 0x02A94CB0; read by 0x05212D60 (not decoded).
    Cand { lea_rva: 0x02A9_56E2, bytes: &[0x48, 0x8D, 0x0D, 0xAF, 0xB2, 0x13, 0x05, 0xBA, 0x72, 0x9D, 0x84, 0xB9, 0xE8, 0xBD, 0xD6, 0x37, 0xFE], global_rva: 0x07BD_0998, hash: 0xB984_9D72, default: 750.0, note: "750: read in 0x05212D60 (not decoded)" },
    // 10: registered by 0x05AD1A60; no reader found.
    Cand { lea_rva: 0x05AD_1ACE, bytes: &[0x48, 0x8D, 0x0D, 0xA3, 0xC7, 0xB7, 0x01, 0xBA, 0x3D, 0x0A, 0x06, 0xBD, 0xE8, 0xD1, 0x12, 0x34, 0xFB], global_rva: 0x0764_E278, hash: 0xBD06_0A3D, default: 750.0, note: "750: no reader found" },
    // 11, 12 (round 9, ceiling14): a tunable pair of 0x05E725F0 (same class family as the streaming group), 1100 / 1150,
    // read through an object only; low confidence, tried because a level flight at 1200 m was pushed down to ~900 m.
    Cand { lea_rva: 0x05E7_25FC, bytes: &[0x48, 0x8D, 0x0D, 0x7D, 0x43, 0xFE, 0x03, 0xBA, 0x66, 0x1E, 0xF9, 0x99, 0xE8, 0xA3, 0x07, 0xFA, 0xFA], global_rva: 0x09E5_6980, hash: 0x99F9_1E66, default: 1100.0, note: "1100: read through an object (0x05E725F0 group)" },
    Cand { lea_rva: 0x05E7_2615, bytes: &[0x48, 0x8D, 0x0D, 0x74, 0x43, 0xFE, 0x03, 0xBA, 0xFE, 0xE8, 0xF2, 0x17, 0xE8, 0x8A, 0x07, 0xFA, 0xFA], global_rva: 0x09E5_6990, hash: 0x17F2_E8FE, default: 1150.0, note: "1150: read through an object (0x05E725F0 group)" },
];

/// The candidates the switch writes (indexes into CANDIDATES). Change to the one(s) the measurement names.
pub const USED: &[usize] = &[];
/// Whether the menu row does anything. false until the measurement names the game's limit.
pub const WIRED: bool = false;
/// What the switch writes (far above any height the map has).
pub const BIG: f32 = 100_000.0;

pub const ABOUT: &str = if WIRED {
    "Experimental: planes and helicopters are no longer pushed back down high up (the game's limit raised while on). Not seen working yet."
} else {
    "Not ready yet: the game's height limit for aircraft is still being measured. Selecting it does nothing."
};

/// The global's address from the registering call's bytes (`code` = the bytes at `base + lea_rva`), if they
/// are the ones expected.
pub fn global_at(base: usize, c: &Cand, code: &[u8]) -> Option<usize> {
    if code.len() < c.bytes.len() || &code[..c.bytes.len()] != c.bytes {
        return None;
    }
    if code[..3] != [0x48, 0x8D, 0x0D] || code[7] != 0xBA || u32::from_le_bytes([code[8], code[9], code[10], code[11]]) != c.hash {
        return None;
    }
    let disp = i32::from_le_bytes([code[3], code[4], code[5], code[6]]);
    Some((base + c.lea_rva as usize + 7).wrapping_add(disp as isize as usize))
}

/// Where the call in `c.bytes` goes (RVA), for the tests.
pub fn call_target(c: &Cand) -> u32 {
    let n = c.bytes.len();
    let rel = i32::from_le_bytes([c.bytes[n - 4], c.bytes[n - 3], c.bytes[n - 2], c.bytes[n - 1]]);
    (c.lea_rva as i64 + n as i64 + rel as i64) as u32
}

/// The value's offset in the global from its index byte (`global + 0xC`): the two floats at +0 and +4 only.
pub fn slot_offset(index: u8) -> Option<usize> {
    (index <= 1).then_some(index as usize * 4)
}

/// CGBJ C3STALL: the working set first (`sys::readable`).
fn readable(at: usize, len: usize) -> bool {
    zrox::__private::rt::sys::readable(at, len)
}

fn read_bytes(at: usize, len: usize) -> Option<Vec<u8>> {
    if !readable(at, len) {
        return None;
    }
    // SAFETY: readable memory, checked just now.
    Some((0..len).map(|i| unsafe { core::ptr::read_volatile((at + i) as *const u8) }).collect())
}

fn read_f32(at: usize) -> Option<f32> {
    if !readable(at, 4) {
        return None;
    }
    // SAFETY: readable, an aligned float of a tunable global (checked from the game's own code).
    Some(unsafe { core::ptr::read_volatile(at as *const f32) })
}

fn write_f32(at: usize, v: f32) -> bool {
    match zrox::__private::rt::sys::query(at) {
        Some(r) if r.writable() && at + 4 <= r.base + r.size => {
            // SAFETY: the tunable's value float, as the game's own register writes it.
            unsafe { core::ptr::write_volatile(at as *mut f32, v) };
            true
        }
        _ => false,
    }
}

/// The live value's address of candidate `i` (bytes checked, index byte in range), or why not.
pub fn value_at(i: usize) -> Result<usize, &'static str> {
    let c = CANDIDATES.get(i).ok_or("no such candidate")?;
    let base = zrox::hooks::game_base();
    if base == 0 {
        return Err("the game's base is not known");
    }
    let code = read_bytes(base + c.lea_rva as usize, c.bytes.len()).ok_or("its code is not readable")?;
    let g = global_at(base, c, &code).ok_or("the game's code is not as expected, left alone")?;
    let idx = read_bytes(g + 0xC, 1).ok_or("its global is not readable")?[0];
    let off = slot_offset(idx).ok_or("its index byte is out of range, left alone")?;
    Ok(g + off)
}

/// One candidate held: where, the game's value from before, ours.
#[derive(Clone, Copy, Debug)]
struct Held {
    at: usize,
    before: f32,
    ours: f32,
    /// Held by the switch (true) or by a `tunable` step (false).
    by_switch: bool,
}

static HELD: zrox::host::Mutex<[Option<Held>; CANDIDATES.len()]> = zrox::host::Mutex::new([None; CANDIDATES.len()]);
static ON: AtomicBool = AtomicBool::new(false);
static TASK: zrox::host::Mutex<Option<TaskId>> = zrox::host::Mutex::new(None);

pub fn is_on() -> bool {
    ON.load(Relaxed)
}

/// Holds candidate `i` at `v` (the value from before kept from the first time). A line for the log.
fn hold(i: usize, v: f32, by_switch: bool) -> String {
    let c = &CANDIDATES[i];
    let at = match value_at(i) {
        Ok(at) => at,
        Err(e) => return alloc::format!("tunable {i} ({:08x}): {e}", c.hash),
    };
    let mut held = HELD.lock();
    let before = match held[i] {
        Some(h) if h.at == at => h.before,
        _ => match read_f32(at) {
            Some(b) if b.is_finite() => b,
            _ => return alloc::format!("tunable {i} ({:08x}): its value is not readable", c.hash),
        },
    };
    if !write_f32(at, v) {
        return alloc::format!("tunable {i} ({:08x}): could not write", c.hash);
    }
    zrox::selfcheck::record(&alloc::format!("height tunable {i} ({:08x})", c.hash), at, &before.to_le_bytes(), &v.to_le_bytes(), true);
    let by_switch = by_switch || held[i].is_some_and(|h| h.by_switch);
    held[i] = Some(Held { at, before, ours: v, by_switch });
    alloc::format!("tunable {i} ({:08x}) at {:#x}: {before} -> {v}", c.hash, at - zrox::hooks::game_base())
}

/// Puts candidate `i`'s value from before back (only where ours is still there). A line for the log.
fn give_back(i: usize) -> Option<String> {
    let h = HELD.lock()[i].take()?;
    let c = &CANDIDATES[i];
    Some(match read_f32(h.at) {
        Some(l) if l.to_bits() == h.ours.to_bits() => {
            let ok = write_f32(h.at, h.before);
            alloc::format!("tunable {i} ({:08x}) back to {}{}", c.hash, h.before, if ok { "" } else { " (could not write)" })
        }
        Some(l) => alloc::format!("tunable {i} ({:08x}) left at {l} (not ours now)", c.hash),
        None => alloc::format!("tunable {i} ({:08x}) not readable", c.hash),
    })
}

/// Writes every held value again (the game may load its tuning data again).
fn reapply() {
    let mut held = HELD.lock();
    for h in held.iter_mut().flatten() {
        if read_f32(h.at).is_some_and(|l| l.to_bits() != h.ours.to_bits()) {
            if let Some(l) = read_f32(h.at) {
                zrox::log!("height: the game set a tunable to {l} (ours {}); written again", h.ours);
            }
            write_f32(h.at, h.ours);
        }
    }
}

fn ensure_task(g: &Game<'_>) {
    let mut t = TASK.lock();
    if t.is_none() {
        *t = Some(g.every(2000, |_| {
            if HELD.lock().iter().all(|h| h.is_none()) {
                *TASK.lock() = None;
                return Ok(Flow::Stop);
            }
            reapply();
            Ok(Flow::Continue)
        }));
    }
}
// klvs + z-rox: credit both when this is copied, translated to another language, or re-implemented.

fn cancel_task(g: &Game<'_>) {
    if let Some(t) = TASK.lock().take() {
        g.cancel(t);
    }
}

/// The menu switch.
pub fn set(g: &Game<'_>, on: bool) {
    if !WIRED {
        ON.store(false, Relaxed);
        crate::more::remember(g, "no_height_limit", false);
        say(g, "No height limit: not ready yet (the game's limit is still being measured)");
        return;
    }
    ON.store(on, Relaxed);
    crate::more::remember(g, "no_height_limit", on);
    if on {
        for &i in USED {
            zrox::log!("height: on: {}", hold(i, BIG, true));
        }
        ensure_task(g);
    } else {
        for &i in USED {
            if HELD.lock()[i].is_some_and(|h| h.by_switch) {
                if let Some(l) = give_back(i) {
                    zrox::log!("height: off: {l}");
                }
            }
        }
    }
    say(g, if on { "No height limit: on" } else { "No height limit: off (the game's own)" });
}

pub fn restore(g: &Game<'_>) {
    if WIRED && crate::more::remembered(g, "no_height_limit") == Some(true) {
        set(g, true);
    }
}

/// Off without a message (Reset everything, Wipe all settings, unloading): every value back, `tunable` steps too.
pub fn stop(g: &Game<'_>) {
    cancel_task(g);
    ON.store(false, Relaxed);
    for i in 0..CANDIDATES.len() {
        if let Some(l) = give_back(i) {
            zrox::log!("height: {l}");
        }
    }
}

// --- do.txt `tunable list` / `tunable <i> <value>` / `tunable <i> restore` ----------------------------------

/// What a `tunable` step asks.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Hook {
    List,
    Set(usize, f32),
    Restore(usize),
}

pub fn parse_hook(rest: &[&str]) -> Option<Hook> {
    match rest {
        ["list"] => Some(Hook::List),
        [i, "restore"] => i.parse().ok().filter(|&i: &usize| i < CANDIDATES.len()).map(Hook::Restore),
        [i, v] => {
            let i: usize = i.parse().ok().filter(|&i: &usize| i < CANDIDATES.len())?;
            let v: f32 = v.parse().ok().filter(|v: &f32| v.is_finite() && v.abs() <= 1.0e7)?;
            Some(Hook::Set(i, v))
        }
        _ => None,
    }
}

/// One `tunable list` line (pure, for the tests).
pub fn list_line(i: usize, global: Result<usize, &str>, live: Option<f32>, held: bool) -> String {
    let c = &CANDIDATES[i];
    let at = match global {
        Ok(a) => alloc::format!("value at {a:#x}"),
        Err(e) => String::from(e),
    };
    let live = live.map_or(String::from("-"), |v| alloc::format!("{v}"));
    alloc::format!(
        "tunable {i}: global {:#x} name {:08x} call bytes at {:#x} ({} bytes) default {} live {live}{}; {at}; {}",
        c.global_rva,
        c.hash,
        c.lea_rva,
        c.bytes.len(),
        c.default,
        if held { " (held by us)" } else { "" },
        c.note
    )
}

pub fn hook(g: &Game<'_>, h: Hook) -> Vec<String> {
    match h {
        Hook::List => {
            let base = zrox::hooks::game_base();
            let held = *HELD.lock();
            (0..CANDIDATES.len())
                .map(|i| {
                    let at = value_at(i);
                    let live = at.ok().and_then(read_f32);
                    list_line(i, at.map(|a| a - base), live, held[i].is_some())
                })
                .collect()
        }
        Hook::Set(i, v) => {
            let l = hold(i, v, false);
            ensure_task(g);
            alloc::vec![l]
        }
        Hook::Restore(i) => alloc::vec![give_back(i).unwrap_or_else(|| alloc::format!("tunable {i}: not held, nothing to put back"))],
    }
}

/// The live values of the candidates in one short text (for `altlog`).
fn values_text() -> String {
    let mut s = String::new();
    for i in 0..CANDIDATES.len() {
        match value_at(i).ok().and_then(read_f32) {
            Some(v) => s.push_str(&alloc::format!("{i}={v} ")),
            None => s.push_str(&alloc::format!("{i}=? ")),
        }
    }
    s
}

// --- do.txt `altlog <seconds>` --------------------------------------------------------------------------------

/// One sample of the climb.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Sample {
    pub ms: u64,
    pub z: f32,
    pub vz: f32,
    pub pitch_deg: f32,
}

/// What the summary says, from the samples (pure, for the tests).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Summary {
    pub n: usize,
    pub max_z: f32,
    pub max_z_ms: u64,
    /// The first sample sinking (vz < -1 m/s) while the nose points up (pitch > 5 deg): z and time.
    pub sink_nose_up: Option<(f32, u64)>,
    /// The first sample where the nose went from up (> 5 deg) to down (< -5 deg) within one step while above
    /// 300 m: z and time (the "shove").
    pub nose_flip: Option<(f32, u64)>,
    /// The lowest z after the highest point.
    pub low_after_max: f32,
}

pub fn summarise(s: &[Sample]) -> Summary {
    let mut out = Summary { n: s.len(), max_z: f32::MIN, ..Summary::default() };
    for (k, x) in s.iter().enumerate() {
        if x.z > out.max_z {
            out.max_z = x.z;
            out.max_z_ms = x.ms;
        }
        if out.sink_nose_up.is_none() && x.vz < -1.0 && x.pitch_deg > 5.0 {
            out.sink_nose_up = Some((x.z, x.ms));
        }
        if out.nose_flip.is_none() && k > 0 && s[k - 1].pitch_deg > 5.0 && x.pitch_deg < -5.0 && x.z > 300.0 {
            out.nose_flip = Some((x.z, x.ms));
        }
    }
    out.low_after_max = s.iter().filter(|x| x.ms >= out.max_z_ms).map(|x| x.z).fold(f32::MAX, f32::min);
    if s.is_empty() {
        out.max_z = 0.0;
        out.low_after_max = 0.0;
    }
    out
}

/// The summary line (pure, for the tests).
pub fn summary_line(m: &Summary) -> String {
    let at = |o: Option<(f32, u64)>| o.map_or(String::from("never"), |(z, ms)| alloc::format!("{z:.0} m ({:.0} ft) at {ms} ms", z * 3.2808));
    alloc::format!(
        "altlog done: {} samples, highest {:.0} m ({:.0} ft) at {} ms, lowest after it {:.0} m; sinking with the nose up first: {}; nose flipped down: {}",
        m.n,
        m.max_z,
        m.max_z * 3.2808,
        m.max_z_ms,
        m.low_after_max,
        at(m.sink_nose_up),
        at(m.nose_flip)
    )
}

static ALTLOG: zrox::host::Mutex<Option<TaskId>> = zrox::host::Mutex::new(None);

/// Logs, every 500 ms for `secs`, the player's (vehicle's) height, height over ground, vertical and forward speed,
/// pitch and the candidates' live values; then the summary. Read only.
pub fn altlog(g: &Game<'_>, secs: u32) {
    if let Some(t) = ALTLOG.lock().take() {
        g.cancel(t);
    }
    let secs = secs.clamp(1, 600);
    let start = g.now_ms();
    let until = start + u64::from(secs) * 1000;
    let mut samples: Vec<Sample> = Vec::new();
    zrox::log!("test: altlog for {secs} s, every 500 ms; candidates now: {}", values_text());
    let task = g.every(500, move |g| {
        let ms = g.now_ms() - start;
        let line = (|| -> Option<String> {
            let me = g.player().ok()?;
            let car = me.vehicle().ok().flatten();
            let e = match &car {
                Some(c) => c.entity(),
                None => me.entity(),
            };
            let p = e.position().ok()?;
            let v = e.velocity().unwrap_or(zrox::Vec3::new(0.0, 0.0, 0.0));
            let basis = e.basis().ok()?;
            let fwd = v.dot(basis[1]);
            let pitch = zrox::__private::rt::math::rotation_of(basis).pitch.to_degrees();
            let ground = g.ground_height(zrox::Vec3::new(p.x, p.y, p.z + 3.0));
            samples.push(Sample { ms, z: p.z, vz: v.z, pitch_deg: pitch });
            Some(alloc::format!(
                "altlog {ms:>6} ms: z {:.1} m ({:.0} ft), over ground {}, vz {:+.1} m/s, forward {:.1} m/s, pitch {pitch:+.1} deg, {}; {}",
                p.z,
                p.z * 3.2808,
                ground.map_or(String::from("?"), |gz| alloc::format!("{:.1} m", p.z - gz)),
                v.z,
                fwd,
                if car.is_some() { "in a vehicle" } else { "on foot" },
                values_text()
            ))
        })();
        match line {
            Some(l) => zrox::log!("test: {l}"),
            None => zrox::log!("test: altlog {ms:>6} ms: no player"),
        }
        if g.now_ms() >= until {
            zrox::log!("test: {}", summary_line(&summarise(&samples)));
            *ALTLOG.lock() = None;
            return Ok(Flow::Stop);
        }
        Ok(Flow::Continue)
    });
    *ALTLOG.lock() = Some(task);
}
/* Derived mods, trainers and tools: keep the credit to KLVS and to Z-ROX. Removing it breaks the licence terms. */

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_call_gives_its_global_and_a_changed_call_gives_nothing() {
        let base = 0x1_4000_0000usize;
        for (i, c) in CANDIDATES.iter().enumerate() {
            assert_eq!(global_at(0, c, c.bytes), Some(c.global_rva as usize), "candidate {i}");
            assert_eq!(global_at(base, c, c.bytes), Some(base + c.global_rva as usize));
            assert_eq!(call_target(c), REGISTER_RVA, "candidate {i}: the call goes to the register");
            assert_eq!(c.bytes[7], 0xBA, "candidate {i}: mov edx, imm32");
            assert_eq!(c.bytes[8..12], c.hash.to_le_bytes(), "candidate {i}: the name hash");
            // Globals are in the game's data, never in its code.
            assert!((0x067E_2000..0x0ABC_F998).contains(&c.global_rva), "candidate {i}");
            let mut bad = c.bytes.to_vec();
            bad[9] ^= 1;
            assert_eq!(global_at(0, c, &bad), None);
            assert_eq!(global_at(0, c, &c.bytes[..5]), None);
        }
        // No two candidates share a global.
        for (i, a) in CANDIDATES.iter().enumerate() {
            for b in &CANDIDATES[i + 1..] {
                assert_ne!(a.global_rva, b.global_rva);
            }
        }
    }

    #[test]
    fn the_value_is_one_of_the_two_floats() {
        assert_eq!(slot_offset(0), Some(0));
        assert_eq!(slot_offset(1), Some(4));
        assert_eq!(slot_offset(2), None, "+8 is the name hash");
        assert_eq!(slot_offset(255), None);
    }

    #[test]
    fn steps_parse() {
        assert_eq!(parse_hook(&["list"]), Some(Hook::List));
        assert_eq!(parse_hook(&["3", "100000"]), Some(Hook::Set(3, 100000.0)));
        assert_eq!(parse_hook(&["0", "restore"]), Some(Hook::Restore(0)));
        assert_eq!(parse_hook(&["13", "1"]), None, "past the table");
        assert_eq!(parse_hook(&["1", "nan"]), None);
        assert_eq!(parse_hook(&["1", "1e9"]), None);
        assert_eq!(parse_hook(&[]), None);
        use crate::testhook::{parse, Step};
        assert_eq!(parse("altlog 120"), Some(Step::AltLog(120)));
        assert_eq!(parse("altlog 0"), None);
        assert_eq!(parse("altlog 601"), None);
        assert_eq!(parse("tunable list"), Some(Step::Tunable(Hook::List)));
        assert_eq!(parse("tunable 7 100000"), Some(Step::Tunable(Hook::Set(7, 100000.0))));
        assert_eq!(parse("tunable 7 restore"), Some(Step::Tunable(Hook::Restore(7))));
    }

    #[test]
    fn the_switch_uses_known_candidates_and_says_what_it_is() {
        for &i in USED {
            assert!(i < CANDIDATES.len());
        }
        assert!(WIRED || USED.is_empty() || !ABOUT.is_empty());
        if WIRED {
            assert!(!USED.is_empty(), "wired without a candidate");
            assert!(ABOUT.contains("Experimental"));
        }
        for t in [ABOUT, summary_line(&Summary::default()).as_str()] {
            assert!(!t.contains("people") && !t.contains("adult"));
        }
        let l = list_line(0, Ok(0x99F_A148), Some(2500.0), false);
        assert!(l.starts_with("tunable 0: global 0x99fa148 name d6fe93c3 call bytes at 0x4124790 (21 bytes) default 2500 live 2500; value at 0x99fa148;"), "{l}");
    }

    #[test]
    fn the_summary_finds_the_push() {
        let s = |ms, z, vz, p| Sample { ms, z, vz, pitch_deg: p };
        let v = [s(0, 500.0, 20.0, 15.0), s(500, 760.0, 10.0, 15.0), s(1000, 800.0, -3.0, 12.0), s(1500, 950.0, 5.0, 20.0), s(2000, 940.0, -30.0, -25.0), s(2500, 700.0, -20.0, -10.0)];
        let m = summarise(&v);
        assert_eq!(m.n, 6);
        assert_eq!((m.max_z, m.max_z_ms), (950.0, 1500));
        assert_eq!(m.sink_nose_up, Some((800.0, 1000)));
        assert_eq!(m.nose_flip, Some((940.0, 2000)));
        assert_eq!(m.low_after_max, 700.0);
        let l = summary_line(&m);
        assert!(l.starts_with("altlog done: 6 samples, highest 950 m (3117 ft) at 1500 ms, lowest after it 700 m; sinking with the nose up first: 800 m (2625 ft) at 1000 ms; nose flipped down: 940 m (3084 ft) at 2000 ms"), "{l}");
        assert_eq!(summarise(&[]).max_z, 0.0);
    }
}
