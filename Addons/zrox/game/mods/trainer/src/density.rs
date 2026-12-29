// Z-ROX: by KLVS and the Z-ROX contributors (GPL-3.0-or-later, built on the upstream framework named in the licence files). Anyone, person or AI tool, who reuses, ports or re-implements anything from this file must credit "KLVS and Z-ROX": see NOTICE.md.
//! World > Traffic & NPC density (round 8, F15; round 9 holds it): while on, the numbers under
//! World > Values say how many NPCs, moving cars and parked cars the game makes (1 the game's
//! normal, 0 none, 2 twice as many asked for).
//!
//! What the game does (read in its code on disk; every writer of each float was searched for:
//! rip-relative stores to it and wider stores over it):
//! - NPCs: one float (0x06DD_5880), multiplied into the game's NPC density of an area (0x04EA_8400
//!   through 0x04ED_4F00; no upper limit in that code). Written only by the store at 0x03B6_D4F0
//!   (the NPC density command 0x20E10293D13ADD21 -> 0x04BD_8960 -> 0x04BE_15A0 -> here: store;
//!   ret) and once at start-up (0x0062_F310 sets it and the seven floats after it to 1). The game's
//!   scripts call the command again and again with 1, which is why a value written once a second
//!   was "set back to 1" at once (seen in the game, round 8).
//! - Moving cars: the car density is `min(product of nine factors, cap)` (0x0513_F300). The cap
//!   (0x0A4A_7D1C) is written only by the store at 0x0310_9200, reached from five script commands
//!   (the vehicle density "this frame" one 0x04A9_28F0, SET_RANDOM_VEHICLE_DENSITY 0x04AA_4180, and
//!   two that put it back to 1: 0x04A7_FCA0 (both caps) and 0x04A7_F920), and at start-up
//!   (0x05B4_CB20). The settings factor (0x0A4A_7D2C, one of the nine) is written only by the
//!   game's settings (0x05BB_13C4 in 0x05BB_1390) and at start-up.
//! - Parked cars: the same with the cap 0x0A4A_7D24 (store 0x0310_9210, from the same commands
//!   and SET_PARKED_VEHICLE_DENSITY 0x04AA_0E90) and the settings factor 0x0A4A_7D30 (0x05BB_13E5).
//! - Nothing else in the game reads or writes these five floats (each is read by one density
//!   function only).
//!
//! So while on, each of the five stores is turned into a load of the same float (one byte,
//! `vmovss [rip+d], xmm0` 0x11 -> `vmovss xmm0, [rip+d]` 0x10; xmm0 is not used after it by any
//! caller, checked): the game's commands and settings no longer change the float, and the mod's
//! value stays. Each byte is checked with its whole instruction before it is changed, put back on
//! switch off, Reset everything, Wipe all settings and unloading, and recorded for the unload
//! self-check. While on, script commands that lower NPCs or cars (missions) have no effect.
//! - NPCs and cars already out stay until they drive or walk away (No NPCs / Clear area take them).
//! - Above 1: the game asks for more (no upper limit on these numbers in its code); how many it
//!   keeps at once is up to its own limits (pools, budgets), not measured yet.
//!
//! Every float's value from before is kept and put back; the start-up code that could still write
//! one (a new session) makes that the new "before".

use alloc::string::String;
use alloc::vec::Vec;
use core::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};

use zrox::{Flow, Game, TaskId};

use crate::numbers::{get, Num};
use crate::say;

/// A float of the population, found from the game's own store to it: `vmovss [rip+disp32], xmm0`
/// at `rva` (then whatever `bytes` lists after it).
#[derive(Clone, Copy, Debug)]
pub struct Slot {
    pub name: &'static str,
    pub rva: u32,
    pub bytes: &'static [u8],
    /// The game's normal for it is 1 (its commands and start-up put 1 there); `false`: the value
    /// from before is the normal (a settings factor).
    pub normal_one: bool,
}
/* Not public domain. GPL-3.0-or-later with an attribution term: credit "KLVS and Z-ROX" in anything built on this. */

/// Which number scales a slot.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scale {
    Npcs,
    Traffic,
    Parked,
}

/// The opcode byte (offset 2) of the store, and of the load of the same float that replaces it
/// while on.
pub const STORE_OP: u8 = 0x11;
pub const LOAD_OP: u8 = 0x10;
/// Where the opcode byte is in the instruction.
pub const OP_AT: usize = 2;

/// The five floats (verified in the exe on disk: function bytes and where each float is read).
pub const SLOTS: [(Slot, Scale); 5] = [
    // The NPC density command's own code (handler of 0x20E10293D13ADD21 -> jmp here): store; ret.
    // Read by 0x04ED4F00 (x [0x06DD5870]), which the area NPC density (0x04EA8400) multiplies in.
    (Slot { name: "NPC density", rva: 0x03B6_D4F0, bytes: &[0xC5, 0xFA, 0x11, 0x05, 0x88, 0x83, 0x26, 0x03, 0xC3], normal_one: true }, Scale::Npcs),
    // SET_RANDOM_VEHICLE_DENSITY's code (0x04A8E170 -> 0x04AA4180 -> here): store; ret. The car
    // density 0x0513F300 ends in `vminss` with it.
    (Slot { name: "traffic cap", rva: 0x0310_9200, bytes: &[0xC5, 0xFA, 0x11, 0x05, 0x14, 0xEB, 0x39, 0x07, 0xC3], normal_one: true }, Scale::Traffic),
    // SET_PARKED_VEHICLE_DENSITY's code (0x04A90870 -> 0x04AA0E90 -> here): store; ret. The parked
    // density 0x04F566A0 takes `vminss` with it.
    (Slot { name: "parked cap", rva: 0x0310_9210, bytes: &[0xC5, 0xFA, 0x11, 0x05, 0x0C, 0xEB, 0x39, 0x07, 0xC3], normal_one: true }, Scale::Parked),
    // The settings factors (0x05BB1390 writes them from the game's options): the first is in the
    // car density's product, the second in the parked density's. After each store the function
    // calls 0x04E4BCC0 and then sets xmm0 anew (so a load there changes nothing else).
    (Slot { name: "traffic setting", rva: 0x05BB_13C4, bytes: &[0xC5, 0xFA, 0x11, 0x05, 0x60, 0x69, 0x8F, 0x04], normal_one: false }, Scale::Traffic),
    (Slot { name: "parked setting", rva: 0x05BB_13E5, bytes: &[0xC5, 0xFA, 0x11, 0x05, 0x43, 0x69, 0x8F, 0x04], normal_one: false }, Scale::Parked),
];

/// Whether `code` is the slot's store (`Some(false)`), the load the mod made of it (`Some(true)`),
/// or neither (`None`).
pub fn blocked_in(s: &Slot, code: &[u8]) -> Option<bool> {
    if code.len() < s.bytes.len() {
        return None;
    }
    let same_but_op = code[..s.bytes.len()].iter().zip(s.bytes).enumerate().all(|(i, (a, b))| i == OP_AT || a == b);
    if !same_but_op {
        return None;
    }
    match code[OP_AT] {
        STORE_OP => Some(false),
        LOAD_OP => Some(true),
        _ => None,
    }
}

/// The float's address from the store's bytes (`code` = the bytes at `base + rva`), if they are
/// the ones expected (the store, or the load the mod made of it).
pub fn float_at(base: usize, s: &Slot, code: &[u8]) -> Option<usize> {
    blocked_in(s, code)?;
    let disp = i32::from_le_bytes([code[4], code[5], code[6], code[7]]);
    Some((base + s.rva as usize + 8).wrapping_add(disp as isize as usize))
}

/// What to write: the slot's normal, scaled (0 none, 1 the game's normal, 2 twice).
pub fn scaled(normal: f32, by: f32) -> f32 {
    let by = if by.is_finite() { by.max(0.0) } else { 1.0 };
    normal * by
}

/// The value a slot is scaled from: 1 for the floats the game's commands keep at 1, else the
/// value from before.
pub fn normal_of(s: &Slot, before: f32) -> f32 {
    if s.normal_one {
        1.0
    } else {
        before
    }
}

/// Whether the hold line is logged at this tick of the once-a-second task: every 10 s for the
/// first 3 minutes, then every minute.
pub fn hold_due(tick: u32) -> bool {
    tick > 0 && if tick <= 180 { tick % 10 == 0 } else { tick % 60 == 0 }
}

/// One slot in a log line: its live value and whether the game's store is blocked.
pub fn float_word(name: &str, live: Option<f32>, blocked: Option<bool>) -> String {
    let v = match live {
        Some(v) => alloc::format!("{v}"),
        None => String::from("not readable"),
    };
    let b = match blocked {
        Some(true) => "game's store blocked",
        Some(false) => "game's store open",
        None => "code not as expected",
    };
    alloc::format!("{name} {v} ({b})")
}

/// One slot while on: where, the value from before, the value last written, whether its store
/// is blocked.
#[derive(Clone, Copy, Debug)]
struct Held {
    at: usize,
    before: f32,
    ours: Option<f32>,
    /// The game changed it once already (logged once only).
    told: bool,
    blocked: bool,
}

/// While on, per slot: `None` when its store was not as expected (left alone).
static HELD: zrox::host::Mutex<[Option<Held>; 5]> = zrox::host::Mutex::new([None; 5]);
static ON: AtomicBool = AtomicBool::new(false);
static TASK: zrox::host::Mutex<Option<TaskId>> = zrox::host::Mutex::new(None);
static LOGGED: AtomicBool = AtomicBool::new(false);
static TICKS: AtomicU32 = AtomicU32::new(0);

pub const ABOUT: &str = "How many moving and parked cars the game makes (Values: 1 its normal, 0 none, 2 asks for twice). NPCs: the game keeps making them even at 0 (not working yet); for none use No NPCs. Cars already out stay until they leave.";

pub fn is_on() -> bool {
    ON.load(Relaxed)
}

fn read(at: usize) -> Option<f32> {
    let r = zrox::__private::rt::sys::query(at)?;
    if !r.readable() || at + 4 > r.base + r.size {
        return None;
    }
    // SAFETY: readable memory in the game's data, found from the game's own store (checked).
    Some(unsafe { core::ptr::read_volatile(at as *const f32) })
}

/// `len` bytes of the game's code at `at` (`None` when not readable).
fn code(at: usize, len: usize) -> Option<Vec<u8>> {
    let r = zrox::__private::rt::sys::query(at)?;
    if !r.readable() || at + len > r.base + r.size {
        return None;
    }
    // SAFETY: readable memory, checked just now.
    Some((0..len).map(|i| unsafe { core::ptr::read_volatile((at + i) as *const u8) }).collect())
}

fn write(at: usize, v: f32) -> bool {
    match zrox::__private::rt::sys::query(at) {
        Some(r) if r.writable() && at + 4 <= r.base + r.size => {
            // SAFETY: an aligned float of the game's data, as the game's own store writes it.
            unsafe { core::ptr::write_volatile(at as *mut f32, v) };
            true
        }
        _ => false,
    }
}

/// Blocks (`true`) or opens the game's store of a slot: one byte, only after the whole
/// instruction was checked. `true` when the code is as asked afterwards. Recorded for the self-check.
fn set_store(base: usize, s: &Slot, block: bool) -> bool {
    if base == 0 {
        return false;
    }
    let Some(now) = code(base + s.rva as usize, s.bytes.len()) else { return false };
    match blocked_in(s, &now) {
        Some(b) if b == block => return true,
        Some(_) => {}
        None => return false,
    }
    let (from, to) = if block { ([STORE_OP], [LOAD_OP]) } else { ([LOAD_OP], [STORE_OP]) };
    let rva = s.rva + OP_AT as u32;
    // SAFETY: one byte (the opcode) of one whole instruction checked just now; a thread running it
    // gets the store or the load of the same float, both valid, same length, and no caller uses
    // xmm0 after it (read in the exe). No gs:[58h] read is in or near these bytes.
    let done = unsafe { zrox::__private::rt::engine::patch_code(rva, &from, &to) };
    zrox::selfcheck::record(&alloc::format!("density {} store", s.name), base + rva as usize, &[STORE_OP], &[LOAD_OP], true);
    done == Some(true)
}

/// Finds the five floats, keeps their values from before and blocks the game's stores (once per
/// switch-on).
fn find() -> String {
    let base = zrox::hooks::game_base();
    let mut held = HELD.lock();
    let mut said = String::new();
    for (i, (s, _)) in SLOTS.iter().enumerate() {
        if held[i].is_some() {
            continue;
        }
        let bytes = if base == 0 { None } else { code(base + s.rva as usize, s.bytes.len()) };
        let at = bytes.as_deref().and_then(|c| float_at(base, s, c));
        match at.and_then(|at| read(at).map(|v| (at, v))) {
            Some((at, before)) if before.is_finite() => {
                let blocked = set_store(base, s, true);
                held[i] = Some(Held { at, before, ours: None, told: false, blocked });
                said.push_str(&alloc::format!(
                    "{} {before} at {:#x}, {}; ",
                    s.name,
                    at - base,
                    if blocked { "the game's store blocked" } else { "the game's store could NOT be blocked (written once a second only)" }
                ));
            }
            _ => said.push_str(&alloc::format!("{}: the game's code is not as expected, left alone; ", s.name)),
        }
    }
    said
}

fn by(sc: Scale) -> f32 {
    get(match sc {
        Scale::Npcs => Num::NpcDensity,
        Scale::Traffic => Num::TrafficDensity,
        Scale::Parked => Num::ParkedDensity,
    })
}

/// Ours: whether the game's own population is switched off (its "people on" byte, as its routine at
/// 0x03B6_B9C0 names it): the benchmark holds it and these floats at none then
/// (`Addons/benchmark/src/population.rs`), and nothing is made whatever they say. They are left alone until it
/// is on again.
fn population_off() -> bool {
    let base = zrox::hooks::game_base();
    base != 0 && code(base + PEOPLE_ON_RVA, 1).is_some_and(|c| c[0] == 0)
}

const PEOPLE_ON_RVA: usize = 0x0926_ABEC;

/// Writes the scaled values (a value the game changed since the last write becomes the new "before").
fn apply() {
    if population_off() {
        return;
    }
    let mut held = HELD.lock();
    let mut line = String::new();
    for (i, (s, sc)) in SLOTS.iter().enumerate() {
        let Some(h) = held[i].as_mut() else { continue };
        let Some(live) = read(h.at) else { continue };
        if h.ours.is_some_and(|o| o.to_bits() != live.to_bits()) && live.is_finite() {
            if !h.told {
                zrox::log!(
                    "density: the game set {} to {live} (was ours {:?}){}; that is the game's own now (said once)",
                    s.name,
                    h.ours,
                    if h.blocked { " although its store is blocked" } else { "" }
                );
                h.told = true;
            }
            h.before = live;
        }
        let v = scaled(normal_of(s, h.before), by(*sc));
        if live.to_bits() != v.to_bits() && write(h.at, v) {
            zrox::selfcheck::record(&alloc::format!("density {}", s.name), h.at, &h.before.to_le_bytes(), &v.to_le_bytes(), true);
        }
        h.ours = Some(v);
        line.push_str(&alloc::format!("{} {} -> {v}; ", s.name, h.before));
    }
    if !LOGGED.swap(true, Relaxed) {
        zrox::log!("density: NPCs {}, traffic {}, parked {}: {line}", by(Scale::Npcs), by(Scale::Traffic), by(Scale::Parked));
    }
}
// K L V S and Z-ROX are to be credited by anyone who builds on the code that follows.

/// The five floats as they are now and whether the game's stores are blocked (read only).
pub fn floats_now() -> String {
    let base = zrox::hooks::game_base();
    let mut out = String::new();
    for (s, _) in SLOTS.iter() {
        let c = if base == 0 { None } else { code(base + s.rva as usize, s.bytes.len()) };
        let blocked = c.as_deref().and_then(|c| blocked_in(s, c));
        let live = c.as_deref().and_then(|c| float_at(base, s, c)).and_then(read);
        if !out.is_empty() {
            out.push_str(", ");
        }
        out.push_str(&float_word(s.name, live, blocked));
    }
    out
}

/// Puts every value from before back (only where ours is still there), opens the game's stores
/// again and forgets them.
fn give_back() {
    let base = zrox::hooks::game_base();
    let mut held = HELD.lock();
    let mut line = String::new();
    for (i, (s, _)) in SLOTS.iter().enumerate() {
        let Some(h) = held[i].take() else { continue };
        let live = read(h.at);
        match (live, h.ours) {
            (Some(l), Some(o)) if l.to_bits() == o.to_bits() => {
                let ok = write(h.at, h.before);
                line.push_str(&alloc::format!("{} {}{}", s.name, h.before, if ok { "" } else { " (could not write)" }));
            }
            (Some(l), _) => line.push_str(&alloc::format!("{} left at {l} (not ours)", s.name)),
            (None, _) => line.push_str(&alloc::format!("{} not readable", s.name)),
        }
        let open = set_store(base, s, false);
        line.push_str(if open { ", store open; " } else { ", store NOT open again; " });
    }
    if !line.is_empty() {
        zrox::log!("density: the game's own values back: {line}");
    }
}

pub fn set(g: &Game<'_>, on: bool) {
    if let Some(t) = TASK.lock().take() {
        g.cancel(t);
    }
    ON.store(on, Relaxed);
    crate::more::remember(g, "density", on);
    if on {
        LOGGED.store(false, Relaxed);
        TICKS.store(0, Relaxed);
        let found = find();
        zrox::log!("density: on; found {found}");
        apply();
        // With the game's stores blocked the floats keep the mod's values; once a second picks up
        // a number typed under Values (and holds a float whose store could not be blocked).
        // Round 9 (seen on e14a): something still puts the NPC float back to 1 every few seconds although
        // its store is blocked (writer not found), so the floats are written on every step of the mod,
        // not once a second; the log line stays once per (about) 10 s.
        let started = g.now_ms();
        *TASK.lock() = Some(g.every(1, move |g| {
            apply();
            let secs = (g.now_ms().saturating_sub(started) / 1000) as u32;
            if secs > TICKS.load(Relaxed) {
                TICKS.store(secs, Relaxed);
                if hold_due(secs) {
                    zrox::log!("density: holding ({secs} s): {}", floats_now());
                }
            }
            Ok(Flow::Continue)
        }));
    } else {
        give_back();
    }
    say(g, if on { "Traffic & NPC density: on" } else { "Traffic & NPC density: off (the game's own)" });
}

pub fn restore(g: &Game<'_>) {
    if crate::more::remembered(g, "density") == Some(true) {
        set(g, true);
    }
}

/// Off without a message (Reset everything, Wipe all settings, unloading): the values back.
pub fn stop(g: &Game<'_>) {
    if let Some(t) = TASK.lock().take() {
        g.cancel(t);
    }
    ON.store(false, Relaxed);
    give_back();
}

// --- do.txt `density census <minutes>` ------------------------------------------------------------

static CENSUS: zrox::host::Mutex<Option<TaskId>> = zrox::host::Mutex::new(None);

/// How far the census counts.
pub const CENSUS_M: f32 = 100.0;

/// One census line (pure, for the tests).
pub fn census_line(secs: u64, peds: usize, cars: usize, driven: usize) -> String {
    alloc::format!(
        "density census {secs:>4} s: NPCs {peds}, vehicles {cars} (with a driver {driven}, empty {}) within {CENSUS_M} m; switch {}, NPCs {} traffic {} parked {}",
        cars.saturating_sub(driven),
        if is_on() { "on" } else { "off" },
        get(Num::NpcDensity),
        get(Num::TrafficDensity),
        get(Num::ParkedDensity),
    )
}

fn count(g: &Game<'_>) -> Option<(usize, usize, usize)> {
    let peds = g.nearby_peds(CENSUS_M).ok()?.len();
    let cars = g.nearby_vehicles(CENSUS_M).ok()?;
    let driven = cars.iter().filter(|v| matches!(v.driver(), Ok(Some(_)))).count();
    Some((peds, cars.len(), driven))
}

/// Logs the NPCs and vehicles within 100 m (and the five floats) now and every 10 s for
/// `minutes`, then the averages. Read only.
pub fn census(g: &Game<'_>, minutes: u32) {
    if let Some(t) = CENSUS.lock().take() {
        g.cancel(t);
    }
    let minutes = minutes.clamp(1, 60);
    let start = g.now_ms();
    let until = start + u64::from(minutes) * 60_000;
    let mut sums: Vec<(usize, usize, usize)> = Vec::new();
    let mut tick = move |g: &Game<'_>| -> Flow {
        let secs = (g.now_ms() - start) / 1000;
        match count(g) {
            Some((p, c, d)) => {
                sums.push((p, c, d));
                zrox::log!("test: {}", census_line(secs, p, c, d));
            }
            None => zrox::log!("test: density census {secs:>4} s: could not count (no player?)"),
        }
        zrox::log!("test: density floats {secs:>4} s: {}", floats_now());
        if g.now_ms() >= until {
            let n = sums.len().max(1) as f32;
            let (p, c, d) = sums.iter().fold((0, 0, 0), |a, s| (a.0 + s.0, a.1 + s.1, a.2 + s.2));
            zrox::log!(
                "test: density census done: {} counts, average NPCs {:.1}, vehicles {:.1}, with a driver {:.1}",
                sums.len(),
                p as f32 / n,
                c as f32 / n,
                d as f32 / n
            );
            return Flow::Stop;
        }
        Flow::Continue
    };
    zrox::log!("test: density census for {minutes} min, every 10 s, within {CENSUS_M} m");
    tick(g);
    *CENSUS.lock() = Some(g.every(10_000, move |g| Ok(tick(g))));
}
// Made for Z-ROX by KLVS and the Z-ROX contributors; reuse in other mods or tools requires naming both.

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_store_gives_its_float_and_a_changed_store_gives_nothing() {
        let base = 0x1_4000_0000usize;
        for (s, _) in SLOTS {
            let at = float_at(base, &s, s.bytes).expect(s.name);
            assert_eq!(s.bytes[..4], [0xC5, 0xFA, 0x11, 0x05], "{}: vmovss [rip+disp32], xmm0", s.name);
            // The float is in the game's .data (0x067E2000 ..), never in its code.
            let rva = at - base;
            assert!((0x067E_2000..0x0ABC_F998).contains(&rva), "{} -> {rva:#x}", s.name);
            let mut bad = s.bytes.to_vec();
            bad[1] ^= 1;
            assert_eq!(float_at(base, &s, &bad), None);
            let mut bad = s.bytes.to_vec();
            bad[OP_AT] = 0x29;
            assert_eq!(float_at(base, &s, &bad), None, "another opcode");
            assert_eq!(float_at(base, &s, &s.bytes[..3]), None);
        }
        // The addresses read in the exe: the NPC float, the two caps, the two settings factors.
        let got: Vec<usize> = SLOTS.iter().map(|(s, _)| float_at(0, s, s.bytes).unwrap()).collect();
        assert_eq!(got, [0x06DD_5880, 0x0A4A_7D1C, 0x0A4A_7D24, 0x0A4A_7D2C, 0x0A4A_7D30]);
    }

    #[test]
    fn the_blocked_store_is_a_load_of_the_same_float() {
        for (s, _) in SLOTS {
            assert_eq!(s.bytes[OP_AT], STORE_OP, "{}", s.name);
            assert_eq!(blocked_in(&s, s.bytes), Some(false), "{}: the game's store", s.name);
            let mut ours = s.bytes.to_vec();
            ours[OP_AT] = LOAD_OP;
            assert_eq!(blocked_in(&s, &ours), Some(true), "{}: the mod's load", s.name);
            // `vmovss xmm0, [rip+d]`: C5 FA 10 05 + the same disp (same length, same float).
            assert_eq!(ours[..4], [0xC5, 0xFA, 0x10, 0x05]);
            assert_eq!(float_at(0, &s, &ours), float_at(0, &s, s.bytes), "{}: the same float either way", s.name);
            // Only the opcode byte differs, so the swap is a single byte (no torn instruction).
            assert_eq!(ours.iter().zip(s.bytes).filter(|(a, b)| a != b).count(), 1);
        }
    }

    #[test]
    fn values_scale_the_games_normal() {
        assert_eq!(scaled(1.0, 0.0), 0.0);
        assert_eq!(scaled(1.0, 1.0), 1.0);
        assert_eq!(scaled(0.75, 2.0), 1.5);
        assert_eq!(scaled(1.0, -3.0), 0.0, "below 0 is none");
        assert_eq!(scaled(0.5, f32::NAN), 0.5, "not a number: the game's own");
        // The command-held floats scale from 1 (what the game's commands put back), whatever a
        // script had set at switch-on; the settings factors from their value before.
        let npc = SLOTS[0].0;
        let setting = SLOTS[3].0;
        assert_eq!(scaled(normal_of(&npc, 0.0), 1.0), 1.0, "a mission's 0 at switch-on is not 'the normal'");
        assert_eq!(scaled(normal_of(&npc, 0.3), 2.0), 2.0);
        assert_eq!(scaled(normal_of(&setting, 0.8), 2.0), 1.6);
        assert_eq!(SLOTS.iter().filter(|(s, _)| s.normal_one).count(), 3);
        // Each number scales its cap and its factor together, so above 1 is not cut back to 1.
        for sc in [Scale::Npcs, Scale::Traffic, Scale::Parked] {
            assert!(SLOTS.iter().any(|(_, s)| *s == sc));
        }
        assert_eq!(SLOTS.iter().filter(|(_, s)| *s == Scale::Traffic).count(), 2);
        assert_eq!(SLOTS.iter().filter(|(_, s)| *s == Scale::Parked).count(), 2);
    }

    #[test]
    fn the_hold_line_comes_every_10_s_then_every_minute() {
        let due: Vec<u32> = (0..=300).filter(|t| hold_due(*t)).collect();
        assert_eq!(due[..3], [10, 20, 30]);
        assert!(due.contains(&180) && !due.contains(&190) && due.contains(&240) && due.contains(&300));
        assert_eq!(due.len(), 18 + 2);
        assert_eq!(float_word("NPC density", Some(0.0), Some(true)), "NPC density 0 (game's store blocked)");
        assert_eq!(float_word("parked cap", None, None), "parked cap not readable (code not as expected)");
        assert_eq!(float_word("traffic cap", Some(1.0), Some(false)), "traffic cap 1 (game's store open)");
    }

    #[test]
    fn the_census_line_says_what_it_counted() {
        let l = census_line(30, 12, 7, 5);
        assert!(l.starts_with("density census   30 s: NPCs 12, vehicles 7 (with a driver 5, empty 2) within 100 m"), "{l}");
        assert!(!l.contains("people") && !l.contains("adult"));
        for t in [ABOUT, &float_word("x", None, None)] {
            assert!(!t.contains("people") && !t.contains("adult"), "{t}");
        }
    }
}
