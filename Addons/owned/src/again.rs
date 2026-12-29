//! C3GTAP: a pack switched on again gives back all that the save had of it (docs/topics/ultimate.md "What a switch gives and
//! takes"). Addresses are 1.0.2.1's.
//!
//! The title has two awards for each pack: one gives its things when its licence comes, one takes them all away when it goes,
//! also those that other awards gave, such as a step of the story. The giving one leaves these out, so they stayed lost: the
//! Vintage pack's garage and its mark, and one thing of the Ultimate's.
//!
//! A save counts the awards it was given. So once a pack is on, each thing its taking award names, that is locked and that
//! another award of this save gives, is given again: by the title's own steps for an award's unlocks (FUN_142ece1f0), so its
//! own conditions and flags hold. A save without such an award gets nothing.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Mutex, PoisonError};

use larp_loader::chain;

use crate::benefits::{self, Room};

/// A pack: the unlock that says its licence is there, and the awards that give its things and take them away.
struct Pack {
    name: &'static str,
    unlock: u32,
    gives: u32,
    takes: u32,
}

const PACKS: [Pack; 2] = [
    Pack { name: "Ultimate Edition", unlock: 0xb8b5_876a, gives: 0x0014_14a1, takes: 0x3706_22cb },
    Pack { name: "Vintage Vice City Pack", unlock: 0x8afa_2756, gives: 0x6120_37f0, takes: 0x90ee_1cd2 },
];

/// `FUN_140312600(awards, id) -> *Award`: an award of the title's list, or null.
const AWARD_RVA: usize = 0x31_2600;
const AWARD_CODE: [u8; 16] = [0x48, 0x85, 0xc9, 0x74, 0x4c, 0x44, 0x0f, 0xb7, 0x41, 0x20, 0x4d, 0x85, 0xc0, 0x74, 0x42, 0x48];
const AWARDS: usize = 0xabb_81f8;
/// `FUN_140609a20(room, unlock, 0, 0)`: puts what one unlock of an award comes to into the room, if that is a change.
const ADDS_RVA: usize = 0x60_9a20;
const ADDS_CODE: [u8; 32] = [
    0x41, 0x57, 0x41, 0x56, 0x41, 0x55, 0x41, 0x54, 0x56, 0x57, 0x55, 0x53, 0x48, 0x83, 0xec, 0x48, 0x48, 0x89, 0xd7, 0x48, 0x89,
    0xce, 0x45, 0x84, 0xc9, 0x74, 0x7e, 0x0f, 0xb7, 0x47, 0x10, 0x48,
];
/// `FUN_14093e830(unlocks, change, reason)`: makes one such change.
const SETS_RVA: usize = 0x93_e830;
const SETS_CODE: [u8; 32] = [
    0x56, 0x57, 0x55, 0x53, 0x48, 0x83, 0xec, 0x28, 0x44, 0x89, 0xc3, 0x48, 0x89, 0xd7, 0x48, 0x89, 0xce, 0xe8, 0xca, 0x00, 0x00,
    0x00, 0x84, 0xc0, 0x0f, 0x85, 0x91, 0x00, 0x00, 0x00, 0x8a, 0x56,
];
/// The reason FUN_142ece1f0 gives: nothing is shown on the screen for it.
const QUIETLY: u32 = 0x611b_9654;
/// Where the room keeps the changes: how many, and the first; 12 bytes each.
const CHANGES_MANY: usize = 0x2c;
const CHANGES: usize = 0x30;
const CHANGE: usize = 12;

/// The inventories: how many at +0x14, the first at +0x20, [`INVENTORY`] bytes each.
const INVENTORIES: usize = 0xa92_2bd8;
const INVENTORIES_MANY: usize = 0x14;
const INVENTORIES_FIRST: usize = 0x20;
const INVENTORY: usize = 0x530;
/// The awards an inventory was given: groups, awards, the first group.
const GIVEN_GROUPS: usize = 0x500;
const GIVEN_MANY: usize = 0x504;
const GIVEN_FIRST: usize = 0x508;

/// Sixteen places of the title's table of given awards: a place is taken while its mark's top bit is clear.
#[repr(C)]
struct Group {
    marks: [u8; 16],
    /// The award, and how often.
    places: [[u32; 2]; 16],
}

/// An award, as [`AWARD_RVA`] answers it.
#[repr(C)]
struct Award {
    _a: [u8; 0x28],
    unlocks: *const Unlock,
    many: u16,
}

#[repr(C)]
struct Unlock {
    id: u32,
    flags: *const Flag,
    many: u16,
}

#[repr(C)]
struct Flag {
    kind: u32,
    on: u8,
    _condition: u32,
}

/// The flag that [`benefits::has`] asks for.
const UNLOCKED: u32 = 0x0258_9ef2;

const _: () = assert!(size_of::<Group>() == 0x90 && size_of::<Unlock>() == 0x18 && size_of::<Flag>() == CHANGE);

/// The code called, for the check at the start and a test against the title's file.
pub(crate) const PLACES: [(usize, &[u8]); 3] = [(AWARD_RVA, &AWARD_CODE), (ADDS_RVA, &ADDS_CODE), (SETS_RVA, &SETS_CODE)];

/// Where the title is, once its code was compared; 0: other code, nothing is given again.
static BASE: AtomicUsize = AtomicUsize::new(0);
static FOLLOWED: Mutex<[Followed; 2]> = Mutex::new([Followed::NEW; 2]);

/// Compares the code; to be asked before [`benefits::found`], whose places this uses too and which may hook one.
///
/// # Safety
/// The title is mapped at `base` and none of its code runs yet.
pub(crate) unsafe fn found(base: usize) {
    // SAFETY: the caller's promise.
    if let Some((rva, _)) = PLACES.iter().chain(&benefits::PLACES).find(|(rva, code)| !unsafe { chain::fits(base + rva, code) }) {
        tracing::warn!("owned: other code at title+{rva:#x}: what a save had of a pack does not all come back with its switch");
        return;
    }
    BASE.store(base, Ordering::Release);
}

/// Looks this many frames after the last change, so the title's own giving is over.
const CALM: u32 = 60;

/// When a pack is to be looked at: once it came on, and again when the save's number of awards is another, by a step of the
/// story or because another save was loaded.
#[derive(Clone, Copy)]
struct Followed {
    on: bool,
    awards: u32,
    /// Frames to go; 0: looked at.
    calm: u32,
}

impl Followed {
    const NEW: Self = Self { on: false, awards: 0, calm: 0 };

    /// One frame on; whether to look now.
    fn step(&mut self, on: bool, awards: u32) -> bool {
        if (self.on, self.awards) != (on, awards) {
            *self = Self { on, awards, calm: if on { CALM } else { 0 } };
            return false;
        }
        if self.calm == 0 {
            return false;
        }
        self.calm -= 1;
        self.calm == 0
    }
}

/// Follows the packs: once a frame, on the title's thread.
pub(crate) fn look() {
    let base = BASE.load(Ordering::Acquire);
    // SAFETY: the code was compared.
    if base == 0 || !unsafe { benefits::loaded(base) } {
        return;
    }
    // SAFETY: the title's thread.
    let inventories = unsafe { inventories(base) };
    // SAFETY: the title's own inventories.
    let awards = inventories.iter().map(|&i| unsafe { ((i + GIVEN_MANY) as *const u32).read() }).fold(0, u32::wrapping_add);
    // SAFETY: the title's thread, its unlocks loaded.
    let on = PACKS.each_ref().map(|pack| unsafe { benefits::has(base, pack.unlock) });
    let due = {
        let mut followed = FOLLOWED.lock().unwrap_or_else(PoisonError::into_inner);
        [followed[0].step(on[0], awards), followed[1].step(on[1], awards)]
    };
    for (pack, _) in PACKS.iter().zip(due).filter(|(_, due)| *due) {
        // SAFETY: as above.
        unsafe { give(base, pack, &inventories) };
    }
}

/// Gives a pack's things again that this save was given before, and says which.
///
/// # Safety
/// On the title's thread, the title at `base` with [`PLACES`] and the benefits' compared, its unlocks loaded.
unsafe fn give(base: usize, pack: &Pack, inventories: &[usize]) {
    // SAFETY: the caller's promise.
    let award = |id: u32| unsafe { unlocks_of(base, id) };
    let locked: Vec<u32> = award(pack.takes)
        .iter()
        .map(|u| u.id)
        // SAFETY: as above.
        .filter(|&id| !unsafe { benefits::has(base, id) })
        .collect();
    let (mut back, mut not) = (Vec::new(), Vec::new());
    for &inventory in inventories {
        // SAFETY: the title's own table, with its own count.
        let given = unsafe {
            let first = ((inventory + GIVEN_FIRST) as *const *const Group).read();
            let groups = ((inventory + GIVEN_GROUPS) as *const u32).read();
            given(if first.is_null() { &[] } else { std::slice::from_raw_parts(first, groups as usize) })
        };
        // (What the pack's own award leaves out waits for its place in the story.)
        for id in given.into_iter().filter(|&id| id != pack.gives) {
            for unlock in award(id).iter().filter(|u| locked.contains(&u.id) && unlocks(u)) {
                // SAFETY: as above.
                let has = || unsafe { benefits::has(base, unlock.id) };
                if has() {
                    continue;
                }
                // SAFETY: the title's own inventory, and an entry of its own list.
                unsafe { give_one(base, inventory, unlock) };
                let to = if has() { &mut back } else { &mut not };
                to.push(format!("{:#010x} of award {id:#010x}", unlock.id));
            }
        }
    }
    if back.is_empty() && not.is_empty() {
        return;
    }
    tracing::info!(
        locked = locked.len(),
        "owned: {}: {} things that this save was given before are back: {}; {} that the title does not give now",
        pack.name,
        back.len(),
        back.join(", "),
        not.len()
    );
}

/// One unlock of an award given, as the title's FUN_142ece1f0 gives them.
///
/// # Safety
/// As [`give`]'s; `inventory` is one of the title's.
unsafe fn give_one(base: usize, inventory: usize, unlock: &Unlock) {
    // SAFETY: the caller's promise; the signatures are those the title's own callers use.
    unsafe {
        let adds: extern "system" fn(*mut Room, *const Unlock, u8, u8) = std::mem::transmute(base + ADDS_RVA);
        let sets: extern "system" fn(usize, *const u8, u32) = std::mem::transmute(base + SETS_RVA);
        let table = benefits::unlocks(base);
        benefits::asked_by(base, inventory, |room| {
            adds(room, unlock, 0, 0);
            let at = std::ptr::from_mut(room).cast::<u8>();
            let many = at.add(CHANGES_MANY).cast::<u32>().read();
            let first = at.add(CHANGES).cast::<*const u8>().read();
            if !first.is_null() {
                (0..many as usize).for_each(|i| sets(table, first.add(i * CHANGE), QUIETLY));
            }
        });
    }
}

/// What an award unlocks; nothing for one the title does not know.
///
/// # Safety
/// As [`give`]'s.
unsafe fn unlocks_of<'a>(base: usize, id: u32) -> &'a [Unlock] {
    // SAFETY: the caller's promise; the list stays as long as the title runs.
    unsafe {
        let award: extern "system" fn(usize, u32) -> *const Award = std::mem::transmute(base + AWARD_RVA);
        match award(((base + AWARDS) as *const usize).read(), id).as_ref() {
            Some(award) => benefits::listed(award.unlocks, award.many),
            None => &[],
        }
    }
}

/// The title's inventories, one for each character and more.
///
/// # Safety
/// On the title's thread, the title at `base`.
unsafe fn inventories(base: usize) -> Vec<usize> {
    // SAFETY: the caller's promise; looked at before it is followed.
    unsafe {
        let all = ((base + INVENTORIES) as *const usize).read();
        let many = if all == 0 { 0 } else { ((all + INVENTORIES_MANY) as *const u32).read() as usize };
        (0..many).map(|i| all + INVENTORIES_FIRST + i * INVENTORY).collect()
    }
}

/// The awards in a table of given ones.
fn given(groups: &[Group]) -> Vec<u32> {
    let taken = |g: &Group| std::array::from_fn::<_, 16, _>(|i| (g.marks[i] & 0x80 == 0).then_some(g.places[i][0]));
    groups.iter().flat_map(taken).flatten().collect()
}

/// Whether an award's entry unlocks its thing: the same list also takes, and marks as new.
fn unlocks(unlock: &Unlock) -> bool {
    // SAFETY: the entry's own list, with its own count.
    unsafe { benefits::listed(unlock.flags, unlock.many) }.iter().any(|f| f.kind == UNLOCKED && f.on == 1)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A place without an award holds whatever was there: its mark says so.
    #[test]
    fn only_awards_that_were_given_are_read() {
        let mut group = Group { marks: [0x80; 16], places: [[7, 1]; 16] };
        assert!(given(&[]).is_empty());
        assert!(given(std::slice::from_ref(&group)).is_empty());
        group.marks[3] = 0x31;
        group.places[3] = [0x0ac2_3631, 2];
        group.marks[15] = 0;
        group.places[15] = [0xfec8_fc8c, 1];
        assert_eq!(given(&[group]), [0x0ac2_3631, 0xfec8_fc8c]);
    }

    /// The award that takes a pack away names the same things, switched off.
    #[test]
    fn an_entry_that_takes_gives_nothing_back() {
        let told = |flags: &[Flag]| unlocks(&Unlock { id: 1, flags: flags.as_ptr(), many: flags.len() as u16 });
        let flag = |kind, on| Flag { kind, on, _condition: 0 };
        assert!(told(&[flag(0xd869_24b3, 1), flag(UNLOCKED, 1)]));
        assert!(!told(&[flag(UNLOCKED, 0), flag(0x74e8_2225, 0)]));
        assert!(!told(&[flag(0xd869_24b3, 1)]));
        assert!(!told(&[]));
    }

    /// Once when it came on, once more for another number of awards, never while it is off.
    #[test]
    fn a_pack_is_looked_at_once_it_is_calm() {
        let mut pack = Followed::NEW;
        let mut looks = |on, awards, frames: u32| (0..frames).filter(|_| pack.step(on, awards)).count();
        assert_eq!(looks(false, 40, 500), 0);
        assert_eq!(looks(true, 40, CALM), 0);
        assert_eq!(looks(true, 40, 500), 1);
        assert_eq!(looks(true, 41, 500), 1);
        assert_eq!(looks(false, 41, 500), 0);
        assert_eq!(looks(true, 41, 500), 1);
    }

    /// Without the title nothing is touched.
    #[test]
    fn nothing_is_given_before_the_code_was_compared() {
        assert_eq!(BASE.load(Ordering::Relaxed), 0);
        look();
        assert!(!FOLLOWED.lock().unwrap().iter().any(|f| f.on));
    }
}
