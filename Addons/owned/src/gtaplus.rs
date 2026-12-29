//! C3OWNED: the title's GTA+ membership for a user who has one (docs/topics/ultimate.md "GTA+").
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
//! The title asks its readers live, so the answers follow the switch while it runs: the title's own until it was on
//! ([`Says::Titles`]), a running membership while it is, one that ended after that. Nothing is sent anywhere.
//!
//! What came of the licence before (packs mounted, items given) the title changes when it hears that the licence came or
//! went: its provider says so to the content manager when the record changes (`FUN_14292ab90`). The record never changes
//! here, so the switch says it in its place: with the provider's own words, on the title's own thread, at the manager's
//! next update ([`update`]).

use std::sync::atomic::{AtomicU8, AtomicU32, AtomicUsize, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use larp_loader::chain;

use crate::{again, benefits};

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

/// `FUN_1409dd860(manager)`: the content manager's update, each frame. `push rsi; push rdi; push rbx; sub rsp, 20h`.
const UPDATE_RVA: usize = 0x9d_d860;
const UPDATE_ENTRY: [u8; 7] = [0x56, 0x57, 0x53, 0x48, 0x83, 0xec, 0x20];
/// `FUN_14292ad60(manager, licence, how)`: a licence came or went. Only called, not hooked.
const LICENCE_RVA: usize = 0x292_ad60;
const LICENCE_ENTRY: [u8; 19] =
    [0x41, 0x57, 0x41, 0x56, 0x41, 0x55, 0x41, 0x54, 0x56, 0x57, 0x55, 0x53, 0x48, 0x81, 0xec, 0xa8, 0x00, 0x00, 0x00];
/// The title's GTA+ licence, and its provider's words for how it changed (`FUN_14292ab90`).
const LICENCE_ID: u32 = 0x24fb_bfb7;
const WENT: u32 = 2;
const CAME: u32 = 3;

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
static UPDATE: AtomicUsize = AtomicUsize::new(0);
static LICENCE: AtomicUsize = AtomicUsize::new(0);
/// What the manager's next update is told of the licence ([`WENT`], [`CAME`]); 0: nothing.
static TELL: AtomicU32 = AtomicU32::new(0);

/// A membership as `FUN_143dd5ab0` copies it out.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Record {
    /// The title reads the first byte.
    active: u64,
    since: i64,
    until: i64,
}

/// A membership running at `now` (seconds since 1970), or one that ended just before.
fn membership(runs: bool, now: i64) -> Record {
    Record { active: u64::from(runs), since: now - MONTH_S, until: if runs { now + MONTH_S } else { now - 1 } }
}

/// What the readers say of the membership.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
enum Says {
    /// What the title's own functions say.
    Titles,
    Runs,
    /// Known, and over: the title then takes its end out of the save's profile.
    Ended,
}

static SAYS: AtomicU8 = AtomicU8::new(Says::Titles as u8);
/// How often the title was told whether the membership runs, since the switch was used last.
static ANSWERS: AtomicU32 = AtomicU32::new(0);

fn says() -> Says {
    match SAYS.load(Ordering::Acquire) {
        1 => Says::Runs,
        2 => Says::Ended,
        _ => Says::Titles,
    }
}

/// What is said once the switch is at `on`, after `was`.
fn after(was: Says, on: bool) -> Says {
    if on {
        Says::Runs
    } else if was == Says::Titles {
        Says::Titles
    } else {
        Says::Ended
    }
}

/// The switch; whether the title is answered another way now.
pub(crate) fn set(on: bool) -> bool {
    let to = after(says(), on);
    let another = to != says();
    if another {
        SAYS.store(to as u8, Ordering::Release);
        ANSWERS.store(0, Ordering::Relaxed);
    }
    another
}

/// The title hears at its next update that the licence came or went.
pub(crate) fn tell(came: bool) {
    TELL.store(if came { CAME } else { WENT }, Ordering::Release);
}

/// Whether it has heard it.
pub(crate) fn told() -> bool {
    TELL.load(Ordering::Acquire) == 0
}

extern "system" fn update(manager: usize) {
    if !told() {
        let how = TELL.swap(0, Ordering::AcqRel);
        if how != 0 {
            // SAFETY: the title's function, its code compared at the start, called as its own providers call it: with the
            // manager, on the thread and at the place where the store's answers come (FUN_145b6e260).
            let licence: extern "system" fn(usize, u32, u32) = unsafe { std::mem::transmute(LICENCE.load(Ordering::Acquire)) };
            licence(manager, LICENCE_ID, how);
        }
    }
    // SAFETY: as in [`active`].
    let original: extern "system" fn(usize) = unsafe { std::mem::transmute(UPDATE.load(Ordering::Acquire)) };
    original(manager);
    again::look();
    if says() != Says::Titles {
        benefits::look();
    }
}

/// How often the title was answered since the switch was used last.
pub(crate) fn answers() -> u32 {
    ANSWERS.load(Ordering::Relaxed)
}

/// Whether the membership runs, for a question about `membership` of `user` that is ours to answer.
fn ours(user: u32, membership: u32) -> Option<bool> {
    let says = says();
    (says != Says::Titles && user < USERS && membership == GTA_PLUS).then_some(says == Says::Runs)
}

/// Says the answer to a question of the title's when it is another than the last (`last`: 0, none yet).
fn said(last: &AtomicU8, what: &str, runs: bool) {
    if changed(last, runs) {
        tracing::info!("gta+: the title asked {what}: answered as a membership that {}", if runs { "runs" } else { "ended" });
    }
}

extern "system" fn active(user: u32, membership: u32) -> u64 {
    static LAST: AtomicU8 = AtomicU8::new(0);
    if let Some(runs) = ours(user, membership) {
        ANSWERS.fetch_add(1, Ordering::Relaxed);
        said(&LAST, "whether the membership runs", runs);
        return u64::from(runs);
    }
    // SAFETY: the function as it was, with its arguments as they came.
    let original: extern "system" fn(u32, u32) -> u64 = unsafe { std::mem::transmute(ACTIVE.load(Ordering::Acquire)) };
    original(user, membership)
}

extern "system" fn state(user: u32) -> u32 {
    static LAST: AtomicU8 = AtomicU8::new(0);
    if let Some(runs) = ours(user, GTA_PLUS) {
        said(&LAST, "whether the state is known", runs);
        return KNOWN;
    }
    // SAFETY: as in [`active`].
    let original: extern "system" fn(u32) -> u32 = unsafe { std::mem::transmute(STATE.load(Ordering::Acquire)) };
    original(user)
}

extern "system" fn record(user: u32, which: u32, out: *mut Record) {
    static LAST: AtomicU8 = AtomicU8::new(0);
    if let Some(runs) = ours(user, which) {
        said(&LAST, "for the period", runs);
        let now = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64);
        // SAFETY: the title's own 24 bytes for the copy, as its function writes them.
        unsafe { out.write_unaligned(membership(runs, now)) };
        return;
    }
    // SAFETY: as in [`active`].
    let original: extern "system" fn(u32, u32, *mut Record) = unsafe { std::mem::transmute(RECORD.load(Ordering::Acquire)) };
    original(user, which, out)
}

extern "system" fn received(user: u32) -> u64 {
    static LAST: AtomicU8 = AtomicU8::new(0);
    if let Some(runs) = ours(user, GTA_PLUS) {
        said(&LAST, "whether the membership was received", runs);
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
    if says() != Says::Titles && changed(&LAST, answer as u8 != 0) {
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
    if says() != Says::Titles && changed(&LAST, answer as u8 != 0) {
        tracing::info!(on = answer as u8 != 0, "gta+: the title's switch \"GTA+ Boosts\"");
    }
    answer
}

/// The code hooked, for a test against the title's file.
#[cfg(test)]
pub(crate) const PLACES: [(usize, &[u8]); 8] = [
    (ACTIVE_RVA, &ACTIVE_ENTRY),
    (STATE_RVA, &STATE_ENTRY),
    (RECORD_RVA, &RECORD_ENTRY),
    (RECEIVED_RVA, &RECEIVED_ENTRY),
    (UNLOCKED_RVA, &UNLOCKED_ENTRY),
    (SWITCH_RVA, &SWITCH_ENTRY),
    (UPDATE_RVA, &UPDATE_ENTRY),
    (LICENCE_RVA, &LICENCE_ENTRY),
];

/// Hooks the readers, all or none, in the name of the add-on `who`.
///
/// # Safety
/// The title is mapped at `base` and none of its code runs yet.
pub(crate) unsafe fn install(base: usize, who: &'static str) -> Result<(), String> {
    // (where, its first bytes, the displacements among them, ours, the title's)
    type Site = (usize, &'static [u8], &'static [usize], usize, &'static AtomicUsize);
    let sites: [Site; 7] = [
        (ACTIVE_RVA, &ACTIVE_ENTRY, &[], active as *const () as usize, &ACTIVE),
        (STATE_RVA, &STATE_ENTRY, &[], state as *const () as usize, &STATE),
        (RECORD_RVA, &RECORD_ENTRY, &[], record as *const () as usize, &RECORD),
        (RECEIVED_RVA, &RECEIVED_ENTRY, &[], received as *const () as usize, &RECEIVED),
        (UNLOCKED_RVA, &UNLOCKED_ENTRY, &[3], unlocked as *const () as usize, &UNLOCKED),
        (SWITCH_RVA, &SWITCH_ENTRY, &[], switch as *const () as usize, &SWITCH),
        (UPDATE_RVA, &UPDATE_ENTRY, &[], update as *const () as usize, &UPDATE),
    ];
    let code = sites.iter().map(|&(rva, entry, ..)| (rva, entry)).chain([(LICENCE_RVA, &LICENCE_ENTRY[..])]);
    // SAFETY: the caller's promise.
    if let Some((rva, _)) = code.into_iter().find(|(rva, entry)| !unsafe { chain::fits(base + rva, entry) }) {
        return Err(format!("other code at title+{rva:#x}"));
    }
    // SAFETY: the caller's promise. The first compares places that the second may hook.
    unsafe {
        again::found(base);
        benefits::found(base, who);
    }
    LICENCE.store(base + LICENCE_RVA, Ordering::Release);
    for (rva, entry, displacements, hook, original) in sites {
        // SAFETY: the caller's promise; each of ours has its function's signature.
        unsafe { chain::attach(base + rva, entry, displacements, hook, original, who) }.map_err(|e| format!("title+{rva:#x}: {e}"))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_membership_spans_now_while_it_runs_and_fits_the_titles_fields() {
        let now = 1_796_900_000;
        let r = membership(true, now);
        assert_eq!(r.active as u8, 1);
        assert!(r.since < now && now < r.until);
        // The title keeps the end's low 32 bits in the profile (FUN_1440ec4b0), as a signed value.
        assert!(i32::try_from(r.until).is_ok());
        let over = membership(false, now);
        assert!(over.active == 0 && over.since < over.until && over.until < now);
        assert_eq!(std::mem::size_of::<Record>(), 24);
    }

    #[test]
    fn an_answer_is_logged_first_and_when_it_changes() {
        let last = AtomicU8::new(0);
        let said: Vec<bool> = [false, false, true, true, false].iter().map(|&now| changed(&last, now)).collect();
        assert_eq!(said, [true, false, true, false, true]);
    }

    /// The title's own answers until the switch was on once; then only for GTA+ and the title's users.
    #[test]
    fn the_answers_follow_the_switch() {
        assert_eq!(ours(0, GTA_PLUS), None);
        set(false);
        assert_eq!((says(), ours(0, GTA_PLUS)), (Says::Titles, None), "never on: untouched");
        set(true);
        assert_eq!((ours(0, GTA_PLUS), ours(3, GTA_PLUS)), (Some(true), Some(true)));
        assert_eq!((ours(4, GTA_PLUS), ours(u32::MAX, GTA_PLUS), ours(0, 1)), (None, None, None));
        assert_eq!((active(0, GTA_PLUS), state(0), received(0), answers()), (1, KNOWN, 1, 1));
        set(false);
        assert_eq!((active(0, GTA_PLUS), state(0), received(0), answers()), (0, KNOWN, 1, 1), "known, and over");
        set(true);
        assert_eq!((says(), answers()), (Says::Runs, 0));
        assert!(!set(true), "as it was");
    }

    /// The content manager hears once, before its update, that the licence came or went.
    #[test]
    fn the_title_hears_of_the_licence_at_its_next_update() {
        static SEEN: std::sync::Mutex<Vec<(usize, u32, u32)>> = std::sync::Mutex::new(Vec::new());
        extern "system" fn licence(manager: usize, id: u32, how: u32) {
            SEEN.lock().unwrap().push((manager, id, how));
        }
        extern "system" fn original(manager: usize) {
            SEEN.lock().unwrap().push((manager, 0, 0));
        }
        LICENCE.store(licence as *const () as usize, Ordering::Release);
        UPDATE.store(original as *const () as usize, Ordering::Release);
        update(7);
        tell(true);
        assert!(!told());
        update(7);
        tell(true);
        tell(false);
        update(7);
        assert!(told());
        update(7);
        let update_ = (7, 0, 0);
        assert_eq!(*SEEN.lock().unwrap(), [update_, (7, LICENCE_ID, CAME), update_, (7, LICENCE_ID, WENT), update_, update_]);
    }
}
