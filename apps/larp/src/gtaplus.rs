//! CGBJ C3OWNED: the title's GTA+ membership for a user who has one
//! (`gtaplus` among `owned_addons`, docs/topics/ultimate.md "GTA+").
//!
//! The title keeps a record a user (title `0x149890fa0`, `0x88` bytes each):
//! whether the membership's state is known (`+0x30`, 2: known) and, for the
//! one membership there is (`GTAPLUS`, 0), whether it runs (`+0x10`), since
//! when and until when (`+0x18`, `+0x20`, seconds since 1970), and whether
//! that was ever received (`+0x28`). Rockstar's service fills it, which this
//! layer never reaches, so it stays unknown. Four functions read it for
//! everyone else; they are answered here. The title then writes the end into
//! the save's profile itself (`FUN_1440ec4b0`, profile setting `0x4b1`).
//!
//! The title's GTA+ licence (`0x24fbbfb7`) comes of it: its provider
//! (`FUN_1419cf670`) says "unknown" until the record was received, then
//! "held" if the membership runs. The licence unlocks what the story gives
//! for it, the boosts too. Those have one switch, the title's own ("GTA+
//! Boosts" in its settings, profile setting `0x4b0`), on unless the player
//! turned it off: it is left to the title, and what it comes to is logged.
//!
//! Nothing is placed unless the user named it. Nothing is sent anywhere.

use std::sync::atomic::{AtomicBool, AtomicU8, AtomicUsize, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

/// `FUN_1419cf6b0(user, membership) -> bool`: the membership runs.
/// `push rsi; push rdi; push rbx; sub rsp, 20h`.
const ACTIVE_RVA: usize = 0x19c_f6b0;
const ACTIVE_ENTRY: [u8; 7] = [0x56, 0x57, 0x53, 0x48, 0x83, 0xec, 0x20];
/// `FUN_145903020(user) -> u32`: the state. `push rsi; push rdi; sub rsp, 28h`.
const STATE_RVA: usize = 0x590_3020;
const STATE_ENTRY: [u8; 6] = [0x56, 0x57, 0x48, 0x83, 0xec, 0x28];
/// `FUN_143dd5ab0(user, membership, out)`: a copy of [`Record`].
/// `push r14; push rsi; push rdi; push rbx`.
const RECORD_RVA: usize = 0x3dd_5ab0;
const RECORD_ENTRY: [u8; 5] = [0x41, 0x56, 0x56, 0x57, 0x53];
/// `FUN_1457fa5e0(user) -> bool`: the record was received (`+0x28`).
/// `push rsi; push rdi; push rbx; sub rsp, 20h`.
const RECEIVED_RVA: usize = 0x57f_a5e0;
const RECEIVED_ENTRY: [u8; 7] = [0x56, 0x57, 0x53, 0x48, 0x83, 0xec, 0x20];
/// `0x1415a7d20() -> bool`: the story has the boosts unlocked (item
/// `0x1bad7d5`). `cmp qword ptr [rip+..], 0`.
const UNLOCKED_RVA: usize = 0x15a_7d20;
const UNLOCKED_ENTRY: [u8; 8] = [0x48, 0x83, 0x3d, 0x20, 0x87, 0xd3, 0x07, 0x00];
/// `FUN_1415a7d40(switch) -> bool`: the boosts' switch. `push rbx; sub rsp, 20h`.
const SWITCH_RVA: usize = 0x15a_7d40;
const SWITCH_ENTRY: [u8; 5] = [0x53, 0x48, 0x83, 0xec, 0x20];

/// The one membership the title names (`FUN_145efdc00`).
const GTA_PLUS: u32 = 0;
/// The title's users.
const USERS: u32 = 4;
/// The state of a record that was filled.
const KNOWN: u32 = 2;
/// A period as a monthly subscription has it: the end is given anew at each start.
const MONTH_S: i64 = 30 * 24 * 3600;

static ACTIVE: AtomicUsize = AtomicUsize::new(0);
static STATE: AtomicUsize = AtomicUsize::new(0);
static RECORD: AtomicUsize = AtomicUsize::new(0);
static RECEIVED: AtomicUsize = AtomicUsize::new(0);
static UNLOCKED: AtomicUsize = AtomicUsize::new(0);
static SWITCH: AtomicUsize = AtomicUsize::new(0);

/// A membership as `FUN_143dd5ab0` copies it out.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Record {
    /// The title reads the first byte.
    active: u64,
    since: i64,
    until: i64,
}

/// A membership running at `now` (seconds since 1970).
fn running(now: i64) -> Record {
    Record { active: 1, since: now - MONTH_S, until: now + MONTH_S }
}

fn ours(user: u32, membership: u32) -> bool {
    user < USERS && membership == GTA_PLUS
}

/// Says a question of the title's once.
fn said(flag: &AtomicBool, what: &str) {
    if !flag.swap(true, Ordering::Relaxed) {
        tracing::info!("gta+: the title asked {what}: answered as a running membership");
    }
}

extern "system" fn active(user: u32, membership: u32) -> u64 {
    static SAID: AtomicBool = AtomicBool::new(false);
    if ours(user, membership) {
        said(&SAID, "whether the membership runs");
        return 1;
    }
    // SAFETY: the function as it was, with its arguments as they came.
    let original: extern "system" fn(u32, u32) -> u64 = unsafe { std::mem::transmute(ACTIVE.load(Ordering::Acquire)) };
    original(user, membership)
}

extern "system" fn state(user: u32) -> u32 {
    static SAID: AtomicBool = AtomicBool::new(false);
    if user < USERS {
        said(&SAID, "whether the state is known");
        return KNOWN;
    }
    // SAFETY: as in [`active`].
    let original: extern "system" fn(u32) -> u32 = unsafe { std::mem::transmute(STATE.load(Ordering::Acquire)) };
    original(user)
}

extern "system" fn record(user: u32, membership: u32, out: *mut Record) {
    static SAID: AtomicBool = AtomicBool::new(false);
    if ours(user, membership) {
        said(&SAID, "for the period");
        let now = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64);
        // SAFETY: the title's own 24 bytes for the copy, as its function writes them.
        unsafe { out.write_unaligned(running(now)) };
        return;
    }
    // SAFETY: as in [`active`].
    let original: extern "system" fn(u32, u32, *mut Record) = unsafe { std::mem::transmute(RECORD.load(Ordering::Acquire)) };
    original(user, membership, out)
}

extern "system" fn received(user: u32) -> u64 {
    static SAID: AtomicBool = AtomicBool::new(false);
    if user < USERS {
        said(&SAID, "whether the membership was received");
        return 1;
    }
    // SAFETY: as in [`active`].
    let original: extern "system" fn(u32) -> u64 = unsafe { std::mem::transmute(RECEIVED.load(Ordering::Acquire)) };
    original(user)
}

/// Whether `now` is not what `last` held (0: nothing yet, 1: no, 2: yes), which it then holds.
fn changed(last: &AtomicU8, now: bool) -> bool {
    let now = 1 + u8::from(now);
    last.swap(now, Ordering::Relaxed) != now
}

/// The title's answer, logged when it changes.
extern "system" fn unlocked() -> u64 {
    static LAST: AtomicU8 = AtomicU8::new(0);
    // SAFETY: as in [`active`].
    let original: extern "system" fn() -> u64 = unsafe { std::mem::transmute(UNLOCKED.load(Ordering::Acquire)) };
    let answer = original();
    if changed(&LAST, answer as u8 != 0) {
        tracing::info!(unlocked = answer as u8 != 0, "gta+: the boosts' unlock in the story");
    }
    answer
}

/// The title's answer, logged when it changes.
extern "system" fn switch(saved: u32) -> u64 {
    static LAST: AtomicU8 = AtomicU8::new(0);
    // SAFETY: as in [`active`].
    let original: extern "system" fn(u32) -> u64 = unsafe { std::mem::transmute(SWITCH.load(Ordering::Acquire)) };
    let answer = original(saved);
    if changed(&LAST, answer as u8 != 0) {
        tracing::info!(on = answer as u8 != 0, "gta+: the title's switch \"GTA+ Boosts\"");
    }
    answer
}

/// For the build the hooks table knows, when the user named their GTA+. Call once the settings
/// are loaded and before the title runs.
pub fn install(blake3_hex: &str, base: usize) {
    if !larp_hle::modules::xstore::owns(larp_hle::modules::xstore::GTA_PLUS) {
        return;
    }
    if larp_game::hooks::hooks(blake3_hex).is_none() {
        tracing::warn!("gta+: this build of the title is not known: the membership is not answered");
        return;
    }
    // (where, its first bytes, the displacements among them, ours, the title's)
    type Site = (usize, &'static [u8], &'static [usize], usize, &'static AtomicUsize);
    let sites: [Site; 6] = [
        (ACTIVE_RVA, &ACTIVE_ENTRY, &[], active as *const () as usize, &ACTIVE),
        (STATE_RVA, &STATE_ENTRY, &[], state as *const () as usize, &STATE),
        (RECORD_RVA, &RECORD_ENTRY, &[], record as *const () as usize, &RECORD),
        (RECEIVED_RVA, &RECEIVED_ENTRY, &[], received as *const () as usize, &RECEIVED),
        (UNLOCKED_RVA, &UNLOCKED_ENTRY, &[3], unlocked as *const () as usize, &UNLOCKED),
        (SWITCH_RVA, &SWITCH_ENTRY, &[], switch as *const () as usize, &SWITCH),
    ];
    for (rva, entry, displacements, hook, original) in sites {
        // SAFETY: the bytes are checked by the detour; no title code runs yet.
        if let Err(e) = unsafe { larp_loader::detour(base + rva, entry, displacements, hook, original) } {
            tracing::warn!("gta+: the title's function at title+{rva:#x} not hooked: {e}");
            return;
        }
    }
    tracing::info!("gta+: the user's membership (owned_addons) answers the title's four readers");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_running_membership_spans_now_and_fits_the_titles_fields() {
        let now = 1_796_900_000;
        let r = running(now);
        assert_eq!(r.active as u8, 1);
        assert!(r.since < now && now < r.until);
        // The title keeps the end's low 32 bits in the profile (FUN_1440ec4b0), as a signed value.
        assert!(i32::try_from(r.until).is_ok());
        assert_eq!(std::mem::size_of::<Record>(), 24);
    }

    #[test]
    fn an_answer_is_logged_first_and_when_it_changes() {
        let last = AtomicU8::new(0);
        let said: Vec<bool> = [false, false, true, true, false].iter().map(|&now| changed(&last, now)).collect();
        assert_eq!(said, [true, false, true, false, true]);
    }

    #[test]
    fn only_gta_plus_of_the_titles_users_is_answered() {
        assert!(ours(0, GTA_PLUS) && ours(3, GTA_PLUS));
        assert!(!ours(4, GTA_PLUS) && !ours(u32::MAX, GTA_PLUS) && !ours(0, 1));
    }
}
