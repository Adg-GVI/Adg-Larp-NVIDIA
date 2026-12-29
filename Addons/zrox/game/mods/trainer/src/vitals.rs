// Z-ROX: by KLVS and the Z-ROX contributors (GPL-3.0-or-later, built on the upstream framework named in the licence files). Anyone, person or AI tool, who reuses, ports or re-implements anything from this file must credit "KLVS and Z-ROX": see NOTICE.md.
//! The player's vitals (round 8, friend bugs F2 and F16): the health recharge multiplier Health
//! regeneration writes, read before the first write and put back; "the player can be hurt again" for
//! Reset everything (and Wipe all settings, and Unload); the do.txt step `vitals`; the self-check probe.
//!
//! The health recharge values (read in the exe on disk): SET_HEALTH_RECHARGE_MULTIPLIER's handler
//! 0x04BD_71C0 calls 0x05B1_2AF0, which resolves the handle and writes the float through 0x05B1_2B40:
//! `0x01A6_1C00(manager, ped)` -> the ped's component record from 0x0504_9640(`[ped + 0x9C]`) (made
//! first if missing) -> `[record + 0x20] + 0x7C`. The command 0xDAF0_7979_EB8F_CFB3 (handler
//! 0x04BD_7450, not named) writes the float after it, `+ 0x84`. Reading here uses only 0x0504_9640, a
//! lookup with no side effects (its first bytes checked before the call), so nothing is made.

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use zrox::__private::rt::engine;
use zrox::__private::rt::link::game_addr;
use zrox::Game;

use crate::bodyshape::{rd_ok, readable};

/// The component lookup (`u32 entityId -> record`, 0 when the ped has none) and its first bytes.
const RECHARGE_COMPONENT: u32 = 0x0504_9640;
const RECHARGE_COMPONENT_BYTES: [u8; 16] = [0xb8, 0x11, 0x05, 0x00, 0x00, 0x48, 0x8d, 0x15, 0x64, 0x5d, 0xb7, 0x05, 0xc4, 0xe2, 0x78, 0xf7];
/// The record's data pointer; in the data the multiplier and the value after it.
const DATA: usize = 0x20;
const MULT: usize = 0x7C;
const SECOND: usize = 0x84;
/// The game's normal health recharge multiplier (the command table's "normal" and every other trainer's
/// undo value): used when the value read is unusable or was written by the menu itself.
pub const GAME_DEFAULT: f32 = 1.0;

/// Each recharge data block the menu wrote to: (address of the multiplier, the game's value before,
/// the menu's last value).
static TOUCHED: zrox::host::Mutex<Vec<(usize, f32, f32)>> = zrox::host::Mutex::new(Vec::new());

/// The player ped when it is a live ped of the pool.
fn live_player() -> Option<usize> {
    let p = engine::local_ped();
    (p != 0 && engine::Pool::Peds.slot_of(p).is_some()).then_some(p)
}
// Seen this far? The same condition holds here: any use of this code or its method credits Z-ROX and KLVS.

/// The address of `ped`'s health recharge multiplier (`None`: no component yet, or the lookup is not the
/// expected code).
fn multiplier_at(ped: usize) -> Option<usize> {
    let id = rd_ok::<u32>(ped + 0x9C)?;
    let f = game_addr(RECHARGE_COMPONENT);
    // SAFETY: readable for 16 bytes, checked first.
    if !readable(f, 16) || unsafe { core::slice::from_raw_parts(f as *const u8, 16) } != RECHARGE_COMPONENT_BYTES {
        return None;
    }
    // SAFETY: the game's lookup, bytes checked; it only reads the component tables.
    let rec = unsafe { core::mem::transmute::<usize, extern "C" fn(u32) -> usize>(f) }(id);
    let data = rd_ok::<usize>(rec.checked_add(DATA)?).filter(|&d| d != 0 && readable(d + MULT, SECOND - MULT + 4))?;
    Some(data + MULT)
}

/// The health recharge multiplier and the value after it, of `ped`.
fn recharge_of(ped: usize) -> Option<(f32, f32)> {
    let at = multiplier_at(ped)?;
    Some((rd_ok::<f32>(at)?, rd_ok::<f32>(at + SECOND - MULT)?))
}

/// The value to restore, from the one read before the menu's first write: the game's default when it
/// is unreadable, not a sane number, or equal to what the menu writes (left by an earlier copy of the
/// menu, e.g. Health regeneration remembered on across a reload).
pub fn original_from(read: Option<f32>, ours: f32) -> f32 {
    match read {
        Some(v) if v.is_finite() && (0.0..=100.0).contains(&v) && (v - ours).abs() > 1e-4 => v,
        _ => GAME_DEFAULT,
    }
}

/// Before Health regeneration writes `ours` to the player: the game's value is read and kept (once per
/// data block) and the place recorded for the self-check.
pub fn before_regen_write(ours: f32) {
    let Some(ped) = live_player() else { return };
    let Some(at) = multiplier_at(ped) else { return };
    let mut t = TOUCHED.lock();
    let original = match t.iter_mut().find(|e| e.0 == at) {
        Some(e) => {
            e.2 = ours;
            e.1
        }
        None => {
            let read = rd_ok::<f32>(at);
            let original = original_from(read, ours);
            zrox::log!("vitals: health recharge multiplier of this ped read before the first write: {read:?}, kept to restore: {original}");
            t.push((at, original, ours));
            original
        }
    };
    zrox::selfcheck::record("health recharge multiplier (Health regeneration)", at, &original.to_le_bytes(), &ours.to_le_bytes(), true);
}

/// Health regeneration off (switch, Reset everything, Wipe, Unload): every block the menu wrote gets the
/// game's value back where it still holds the menu's value (a block of a ped that is gone and was reused
/// holds something else and is left alone). Returns how many were put back.
pub fn regen_hand_back() -> usize {
    let mut n = 0;
    for (at, original, ours) in TOUCHED.lock().drain(..) {
        if rd_ok::<f32>(at).is_some_and(|v| v.to_bits() == ours.to_bits()) {
            // SAFETY: readable (checked just now) and holding the value the game's command wrote there for us.
            unsafe { engine::wr::<f32>(at, original) };
            n += 1;
            zrox::log!("vitals: health recharge multiplier put back to {original} (was the menu's {ours})");
        }
    }
    n
}

/// The value Reset everything gives the player's health recharge multiplier: what was read before the
/// menu's first write to this block, else the game's default.
fn regen_default(at: usize) -> f32 {
    TOUCHED.lock().iter().find(|e| e.0 == at).map_or(GAME_DEFAULT, |e| e.1)
}

fn multipliers_text(m: Option<[f32; zrox::__private::rt::layout::game::damage::TYPES]>) -> String {
    match m {
        None => String::from("none set (all 1)"),
        Some(m) if m.iter().all(|v| *v == 1.0) => String::from("all 1"),
        Some(m) if m.iter().all(|v| *v == 0.0) => String::from("ALL 0"),
        Some(m) => m.iter().map(|v| format!("{v}")).collect::<Vec<_>>().join(" "),
    }
}

/// Reset everything: "the player can be hurt again", whatever set the protection (this copy, an older
/// build, a switch whose state was lost): Invincible's state dropped, damage multipliers 1, damage-proof
/// flags 0, the health recharge multiplier the game's. Each value logged before and after.
pub fn make_hurtable(g: &Game<'_>) {
    let Ok(me) = g.player() else {
        zrox::log!("reset: player can be hurt again: no player now");
        return;
    };
    match me.make_hurtable() {
        Ok(((m0, f0), (m1, f1))) => zrox::log!(
            "reset: player can be hurt again: damage multipliers {} -> {}, damage-proof flags {f0:#x} -> {f1:#x}, invincible {}",
            multipliers_text(m0),
            multipliers_text(m1),
            me.is_invincible().unwrap_or(false)
        ),
        Err(e) => zrox::log!("reset: player can be hurt again: damage not reset ({e})"),
    }
    let ped = live_player();
    let at = ped.and_then(multiplier_at);
    let before = ped.and_then(recharge_of);
    let want = at.map(regen_default);
    let back = regen_hand_back();
    // Seen (e13b): after Health regeneration off had already put back the game's own 0.25, this wrote the default 1
    // over it. Only a value that still looks like the menu's own (the Values number) is replaced now.
    let menus = crate::numbers::get(crate::numbers::Num::HealthRegen);
    if let (Some(at), Some(want)) = (at, want) {
        if rd_ok::<f32>(at).is_some_and(|v| (v - want).abs() > 1e-6 && (v - menus).abs() < 1e-6) {
            crate::small::regen_now(g, want);
        }
    }
    let after = ped.and_then(recharge_of);
    zrox::log!("reset: health recharge multiplier {before:?} -> {after:?} (blocks of other peds put back: {back}; the game's default {GAME_DEFAULT})");
}

/// The do.txt step `vitals`: every value that decides whether the player can be hurt.
pub fn lines(g: &Game<'_>) -> Vec<String> {
    let mut out = Vec::new();
    let Ok(me) = g.player() else {
        out.push(String::from("vitals: no player now"));
        return out;
    };
    let ent = me.entity();
    let (hp, max) = ent.health().unwrap_or((f32::NAN, f32::NAN));
    out.push(format!(
        "vitals: health {hp:.1} of {max:.1} (script max {:?}), death state {:?}",
        me.max_health().ok(),
        me.death_state().ok()
    ));
    let ped = live_player();
    // SAFETY: a live ped of the pool (checked by `live_player`).
    let mults = ped.and_then(|p| unsafe { engine::damage_multipliers(p) });
    let flags = me.damage_proof_flags().unwrap_or(0);
    out.push(format!(
        "vitals: damage multipliers {}; damage-proof flags {flags:#x}; invincible (multipliers all 0) {}; Invincible held by the menu {:?}",
        multipliers_text(mults),
        me.is_invincible().unwrap_or(false),
        me.invincible_state()
    ));
    out.push(format!(
        "vitals: health recharge (multiplier, next value) {:?}; game default {GAME_DEFAULT}; Health regeneration {}; blocks the menu wrote {}",
        ped.and_then(recharge_of),
        crate::small::is_on(crate::small::Opt::Regen),
        TOUCHED.lock().len()
    ));
    out.push(format!(
        "vitals: can ragdoll {:?} (No ragdoll {}); Never tired {}; noclip {}",
        me.can_ragdoll().ok(),
        crate::more::NO_RAGDOLL.load(core::sync::atomic::Ordering::Relaxed),
        crate::tired::is_on(),
        crate::NOCLIP_ON.load(core::sync::atomic::Ordering::Relaxed)
    ));
    out
}
// Z-ROX / KLVS: this function group may be studied and reused only with visible credit to both names.

/// The self-check probe (start, Reset, Unload): what of the menu's protection is left on the player.
pub fn left() -> Option<String> {
    let ped = live_player()?;
    let mut what = Vec::new();
    // SAFETY: a live ped of the pool.
    if unsafe { engine::damage_multipliers(ped) }.is_some_and(|m| m.iter().all(|v| *v == 0.0)) {
        what.push(String::from("damage multipliers all 0"));
    }
    // SAFETY: a live ped of the pool.
    let flags = unsafe { engine::damage_proof_flags(ped) } & zrox::__private::rt::layout::game::DAMAGE_PROOF_ALL;
    if flags == zrox::__private::rt::layout::game::DAMAGE_PROOF_ALL {
        what.push(format!("damage-proof flags {flags:#x}"));
    }
    if let Some(at) = multiplier_at(ped) {
        if let Some(e) = TOUCHED.lock().iter().find(|e| e.0 == at) {
            if rd_ok::<f32>(at).is_some_and(|v| v.to_bits() == e.2.to_bits() && e.2 != e.1) {
                what.push(format!("health recharge multiplier {} (the game's {})", e.2, e.1));
            }
        }
    }
    (!what.is_empty()).then(|| what.join(", "))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_value_kept_to_restore_is_never_the_menus_own() {
        assert_eq!(original_from(Some(1.0), 5.0), 1.0);
        assert_eq!(original_from(Some(0.5), 5.0), 0.5, "the game's own value is kept");
        assert_eq!(original_from(Some(5.0), 5.0), GAME_DEFAULT, "left by an earlier copy: the default");
        assert_eq!(original_from(None, 5.0), GAME_DEFAULT);
        assert_eq!(original_from(Some(f32::NAN), 5.0), GAME_DEFAULT);
        assert_eq!(original_from(Some(-1.0), 5.0), GAME_DEFAULT);
        assert_eq!(original_from(Some(1.0e9), 5.0), GAME_DEFAULT);
    }

    #[test]
    fn the_offsets_are_the_commands() {
        // 0x05B1_2B40: `mov rax, [rax + 0x20]; add rax, 0x7c`; 0x04BE_2830 writes `[rax + 8]`.
        assert_eq!((DATA, MULT, SECOND - MULT), (0x20, 0x7C, 8));
        assert_eq!(RECHARGE_COMPONENT_BYTES[..5], [0xb8, 0x11, 0x05, 0x00, 0x00]);
    }
}
