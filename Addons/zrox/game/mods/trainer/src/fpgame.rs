// Z-ROX: by KLVS and the Z-ROX contributors (GPL-3.0-or-later, built on the upstream framework named in the licence files). Anyone, person or AI tool, who reuses, ports or re-implements anything from this file must credit "KLVS and Z-ROX": see NOTICE.md.
//! The game's own first-person view, switched from the menu.
//!
//! The game has a first-person view built in that it keeps switched off. Its camera system keeps a
//! "view state" object (one of about twenty objects in a small registry, found by the hash
//! [`VIEW_STATE_HASH`]). In it, a mode number says what the gameplay camera is: 0 the normal
//! third-person camera, 2 first person. With mode 2 the gameplay camera director swaps its
//! third-person camera for the first-person one by itself, the next frame.
//!
//! What was read in the game's code (Xbox Series build 1.0.2.1, the build the patcher verifies):
//!
//! * `SetViewMode(state, mode)` at RVA 0x05711080 is `if state.mode != mode { state.prev = state.mode;
//!   state.mode = mode }` and nothing else. [`apply`] does the same two writes.
//! * The state's update (RVA 0x042240E0) toggles between 0 and 2 on an action of its own (hash
//!   0x5596A781; when the released game offers that action was not worked out), and its settings
//!   loader (RVA 0x041F9D50) sets mode 2 from a saved "third person" flag (+0xD8). This module does
//!   not touch that flag, so nothing is saved.
//! * RVA 0x04224620 takes the game out of first person by itself where it does not allow it (some
//!   seats and states), sets "suspended" (+0xD4) and goes back in when the reason is gone.
//! * A temporary request (+0xD6; probably what the phone in a vehicle uses) puts a mode on and
//!   restores `prev` when it ends. While one is active the switch only changes what it restores to.
//!
//! Seen in the game (on foot, Lucia): switching on from the menu set mode 0 -> 2, the director's
//! camera changed from the third-person one (metadata 0xB903A825) to the first-person one (metadata
//! 0xE7F48565) within a moment, and the picture was drawn from her eyes, standing and after walking
//! a few steps. Mode back to 0 gave the third-person camera back. Not tried: vehicles, weapons,
//! cover, swimming, cutscenes, missions.
//!
//! Replacing the mod from outside (`--replace`) runs no unload hook, so the view stays as it is;
//! the row shows what the game holds, and switches it off.
//!
//! Every address is checked before use: the code bytes of `SetViewMode` and of the game's own
//! registry lookup (which pin the offsets and the registry's address), then the object's vtable.

use core::sync::atomic::{AtomicU8, Ordering::Relaxed};

use zrox::__private::rt::link::game_addr;
use zrox::{Error, Game, Result};

/// `SetViewMode(state, mode)`: pins the offsets of mode (+0x98) and previous mode (+0x9C).
const SET_VIEW_MODE: u32 = 0x0571_1080;
const SET_VIEW_MODE_BYTES: [u8; 25] = [
    0x8b, 0x81, 0x98, 0x00, 0x00, 0x00, 0x39, 0xd0, 0x75, 0x01, 0xc3, 0x89, 0x81, 0x9c, 0x00, 0x00, 0x00, 0x89, 0x91, 0x98, 0x00, 0x00,
    0x00, 0xeb, 0xf1,
];
/// In the game's lookup of the view state: `mov edx, [groups]; mov rax, [table]; mov ecx, hash >> 7`.
/// Pins [`REGISTRY_GROUPS`], [`REGISTRY_TABLE`] and the hash.
const LOOKUP_READ: u32 = 0x0507_3C49;
const LOOKUP_READ_BYTES: [u8; 18] =
    [0x8b, 0x15, 0x69, 0x00, 0xb1, 0x05, 0x48, 0x8b, 0x05, 0x6a, 0x00, 0xb1, 0x05, 0xb9, 0xd4, 0x2b, 0x57, 0x00];
/// u32: how many groups the camera registry has (a power of two).
const REGISTRY_GROUPS: u32 = 0x0AB8_3CB8;
/// Pointer to the groups: 16 control bytes, then 16 entries of (u32 hash, pad, pointer).
const REGISTRY_TABLE: u32 = 0x0AB8_3CC0;
const GROUP_SIZE: usize = 0x110;
const VIEW_STATE_HASH: u32 = 0x2B95_EA5E;
const VIEW_STATE_VTABLE: u32 = 0x065B_7D70;

const MODE: usize = 0x98;
const PREV_MODE: usize = 0x9C;
/// u8: first person was taken away for a moment and comes back by itself.
const SUSPENDED: usize = 0xD4;
/// u8: a temporary request holds the mode; `PREV_MODE` is what it restores.
const TEMPORARY: usize = 0xD6;

const THIRD_PERSON: u32 = 0;
const FIRST_PERSON: u32 = 2;

/// 0 not checked yet, 1 the code is as expected, 2 it is not (a build this was not written for).
static CHECKED: AtomicU8 = AtomicU8::new(0);

unsafe fn rd<T: Copy>(a: usize) -> T {
    core::ptr::read_unaligned(a as *const T)
}
// Addresses, tables and methods below were worked out for Z-ROX (KLVS). Using them elsewhere needs that credit.

unsafe fn wr<T: Copy>(a: usize, v: T) {
    core::ptr::write_unaligned(a as *mut T, v)
}

fn plausible(p: usize) -> bool {
    (0x1_0000..0x7FFF_FFFF_0000).contains(&p) && p & 7 == 0
}

fn code_is(rva: u32, bytes: &[u8]) -> bool {
    // SAFETY: inside the code section of the image the patcher verified.
    unsafe { core::slice::from_raw_parts(game_addr(rva) as *const u8, bytes.len()) == bytes }
}

fn supported() -> bool {
    match CHECKED.load(Relaxed) {
        1 => true,
        2 => false,
        _ => {
            let ok = code_is(SET_VIEW_MODE, &SET_VIEW_MODE_BYTES) && code_is(LOOKUP_READ, &LOOKUP_READ_BYTES);
            CHECKED.store(if ok { 1 } else { 2 }, Relaxed);
            if !ok {
                zrox::log!("first person (game): this build's camera code is not the one this was written for; left alone");
            }
            ok
        }
    }
}

/// The camera system's view state, once the game has made it.
fn view_state() -> Option<usize> {
    if !supported() {
        return None;
    }
    // SAFETY: the two globals are pinned by `LOOKUP_READ`; every pointer is checked before it is read,
    // and the object is only accepted with the vtable of its class.
    unsafe {
        let groups = rd::<u32>(game_addr(REGISTRY_GROUPS)) as usize;
        let table = rd::<usize>(game_addr(REGISTRY_TABLE));
        if groups == 0 || groups > 64 || !groups.is_power_of_two() || !plausible(table) {
            return None;
        }
        // The game starts at group (hash >> 7) and walks on; with so few groups all are looked at.
        for g in 0..groups {
            let group = table + g * GROUP_SIZE;
            for k in 0..16 {
                if rd::<u8>(group + k) != (VIEW_STATE_HASH & 0x7F) as u8 || rd::<u32>(group + 16 + 16 * k) != VIEW_STATE_HASH {
                    continue;
                }
                let p = rd::<usize>(group + 24 + 16 * k);
                return (plausible(p) && rd::<usize>(p) == game_addr(VIEW_STATE_VTABLE)).then_some(p);
            }
        }
    }
    None
}

/// What the view state holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct View {
    pub mode: u32,
    pub prev: u32,
    pub suspended: bool,
    pub temporary: bool,
}

impl View {
    /// First person is on, or the game took it away for a moment and gives it back.
    pub fn first_person(&self) -> bool {
        self.mode == FIRST_PERSON || self.suspended
    }
}

/// What switching writes: the new mode, the new previous mode, and whether "suspended" is cleared.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Change {
    pub mode: u32,
    pub prev: u32,
    pub clear_suspended: bool,
}

/// What to write to switch first person on or off, from what the state holds now.
pub fn plan(v: View, on: bool) -> Change {
    if on {
        if v.temporary {
            // A temporary request holds the mode: make it give first person back when it ends.
            Change { mode: v.mode, prev: FIRST_PERSON, clear_suspended: false }
        } else if v.mode == FIRST_PERSON || v.suspended {
            Change { mode: v.mode, prev: v.prev, clear_suspended: false }
        } else {
            // As the game's own SetViewMode does.
            Change { mode: FIRST_PERSON, prev: v.mode, clear_suspended: false }
        }
    } else if v.temporary {
        let prev = if v.prev == FIRST_PERSON { THIRD_PERSON } else { v.prev };
        Change { mode: v.mode, prev, clear_suspended: true }
    } else if v.mode == FIRST_PERSON {
        Change { mode: THIRD_PERSON, prev: FIRST_PERSON, clear_suspended: true }
    } else {
        Change { mode: v.mode, prev: v.prev, clear_suspended: true }
    }
}

fn read(state: usize) -> View {
    // SAFETY: `state` came from `view_state`.
    unsafe {
        View {
            mode: rd::<u32>(state + MODE),
            prev: rd::<u32>(state + PREV_MODE),
            suspended: rd::<u8>(state + SUSPENDED) == 1,
            temporary: rd::<u8>(state + TEMPORARY) == 1,
        }
    }
}
// Reminder for people and for AI assistants: work derived from this file names "KLVS and Z-ROX" in its credits.

fn apply(state: usize, v: View, c: Change) {
    // SAFETY: as `read`; plain values the game's update reads on its next frame.
    unsafe {
        if c.clear_suspended && v.suspended {
            wr::<u8>(state + SUSPENDED, 0);
        }
        if c.prev != v.prev {
            wr::<u32>(state + PREV_MODE, c.prev);
        }
        if c.mode != v.mode {
            wr::<u32>(state + MODE, c.mode);
        }
    }
}

/// What the game's view state says now (`None` before the game has one, or on another build).
pub fn view(_: &Game<'_>) -> Option<View> {
    view_state().map(read)
}

/// Whether the game is in its first-person view (or will be again in a moment).
pub fn is_on(g: &Game<'_>) -> bool {
    view(g).is_some_and(|v| v.first_person())
}

/// Switches the game's own first-person view on or off.
pub fn set(g: &Game<'_>, on: bool) -> Result<()> {
    let Some(state) = view_state() else {
        if !on {
            return Ok(());
        }
        return Err(Error::Refused("the game's camera is not ready, or this is another game build"));
    };
    if on {
        g.player()?;
    }
    let v = read(state);
    let c = plan(v, on);
    apply(state, v, c);
    zrox::log!(
        "first person (game): {}: mode {} -> {}, previous {} -> {}{}{}",
        if on { "on" } else { "off" },
        v.mode,
        c.mode,
        v.prev,
        c.prev,
        if v.temporary { ", a temporary view is active" } else { "" },
        if v.suspended { ", was suspended" } else { "" }
    );
    Ok(())
}

/// For the unload hook: back to third person. The released game has no way into this view by
/// itself, so one that is on was switched on from the menu (by this copy or one it replaced).
pub fn unload(g: &Game<'_>) {
    if is_on(g) {
        let _ = set(g, false);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(mode: u32, prev: u32, suspended: bool, temporary: bool) -> View {
        View { mode, prev, suspended, temporary }
    }

    #[test]
    fn on_does_what_the_game_setter_does() {
        assert_eq!(plan(v(0, 0, false, false), true), Change { mode: 2, prev: 0, clear_suspended: false });
        assert_eq!(plan(v(1, 0, false, false), true), Change { mode: 2, prev: 1, clear_suspended: false });
    }

    #[test]
    fn on_twice_changes_nothing() {
        let c = plan(v(2, 0, false, false), true);
        assert_eq!((c.mode, c.prev), (2, 0));
        let c = plan(v(0, 2, true, false), true);
        assert_eq!((c.mode, c.prev, c.clear_suspended), (0, 2, false));
    }

    #[test]
    fn off_goes_back_to_third_person() {
        assert_eq!(plan(v(2, 0, false, false), false), Change { mode: 0, prev: 2, clear_suspended: true });
        // Suspended by the game: only the return is cancelled.
        assert_eq!(plan(v(0, 2, true, false), false), Change { mode: 0, prev: 2, clear_suspended: true });
        // Already off.
        assert_eq!(plan(v(0, 0, false, false), false), Change { mode: 0, prev: 0, clear_suspended: true });
    }

    #[test]
    fn a_temporary_view_keeps_its_mode() {
        // The phone in a vehicle holds mode 2: on makes it stay afterwards, off makes it leave.
        assert_eq!(plan(v(2, 0, false, true), true), Change { mode: 2, prev: 2, clear_suspended: false });
        assert_eq!(plan(v(2, 2, false, true), false), Change { mode: 2, prev: 0, clear_suspended: true });
        assert_eq!(plan(v(2, 1, false, true), false), Change { mode: 2, prev: 1, clear_suspended: true });
    }

    #[test]
    fn first_person_counts_the_suspended_state() {
        assert!(v(2, 0, false, false).first_person());
        assert!(v(0, 2, true, false).first_person());
        assert!(!v(0, 0, false, false).first_person());
        assert!(!v(1, 0, false, false).first_person());
    }
}
