//! The title's content manager, told that a licence changed (docs/topics/ultimate.md "While the game runs"). Addresses are
//! 1.0.2.1's.
//!
//! The manager (`*(title+0x99aa6b8) + 0x20`) keeps its providers of licences at +8, how many at +4. The store's asks for
//! both durables again when its byte +0x6e0 is 1; the title sets that itself after a sign-in and when the console wakes
//! (`FUN_142929ac0`). Each answer goes to `FUN_14292ad60`, which announces content that went and sets the manager's +0xe4
//! to 1: the next update compares every content pack with what it was allowed before and announces what came
//! (`FUN_1409ddaf0`, `FUN_14292c560`). The first is set here as the title sets it; the second is only read. (GTA+ says its
//! change on the title's own thread: `gtaplus`.)

use std::sync::atomic::{AtomicU8, AtomicUsize, Ordering};

/// `FUN_14292c530`: `manager()` of what stands at [`HOLDER`], handed on: the bytes hold both addresses.
const USER_RVA: usize = 0x292_c530;
const USER_CODE: [u8; 24] = [
    0x48, 0x83, 0xec, 0x28, 0x48, 0x8b, 0x0d, 0x7d, 0xe1, 0x07, 0x07, 0xe8, 0xa0, 0x7f, 0xa4, 0xfd, 0x48, 0x89, 0xc1, 0x48, 0x83,
    0xc4, 0x28, 0xe9,
];
const HOLDER: usize = 0x99a_a6b8;
/// `FUN_142929ac0`: `mov byte ptr [rcx+6e0h], 1; ret`.
const AGAIN_RVA: usize = 0x292_9ac0;
const AGAIN_CODE: [u8; 8] = [0xc6, 0x81, 0xe0, 0x06, 0x00, 0x00, 0x01, 0xc3];
/// The store provider's table of functions, which tells it from the others.
const STORE_TABLE: usize = 0x630_1060;

const MANAGER: usize = 0x20;
const COMPARE: usize = 0xe4;
const ASK_AGAIN: usize = 0x6e0;
/// The store provider's durables: a table of groups of 16 (its size, where it is). A group: a byte each ([`FREE`]: none
/// there), then the 16.
const GROUPS: usize = 0x1b0;
const TABLE: usize = 0x1c0;
const GROUP: usize = 0x510;
const DURABLE: usize = 0x50;
const FREE: u8 = 0x80;
/// In a durable: its id in the store (up to 14 letters in place, and after them how many with the top bit set; a longer
/// one lies elsewhere), and what the store said (1: held, 2: not).
const ID: usize = 0x10;
const ID_LETTERS: usize = 0x1f;
const HELD: usize = 0x4d;

/// The code looked for, for a test against the title's file.
#[cfg(test)]
pub(crate) const PLACES: [(usize, &[u8]); 2] = [(USER_RVA, &USER_CODE), (AGAIN_RVA, &AGAIN_CODE)];

static BASE: AtomicUsize = AtomicUsize::new(0);

/// Looks whether the title is the one the addresses are of.
///
/// # Safety
/// The title is mapped at `base`.
pub(crate) unsafe fn found(base: usize) -> Result<(), String> {
    for (rva, code) in [(USER_RVA, &USER_CODE[..]), (AGAIN_RVA, &AGAIN_CODE[..])] {
        // SAFETY: the caller's promise; both lie in the title's code.
        let there = unsafe { std::slice::from_raw_parts((base + rva) as *const u8, code.len()) };
        if there != code {
            return Err(format!("other code at title+{rva:#x}"));
        }
    }
    BASE.store(base, Ordering::Release);
    Ok(())
}

/// The manager, once the title made it.
fn manager() -> Option<usize> {
    let base = BASE.load(Ordering::Acquire);
    if base == 0 {
        return None;
    }
    // SAFETY: the title's own pointer, in its data; it is set once.
    let holder = unsafe { ((base + HOLDER) as *const usize).read_volatile() };
    (holder != 0).then_some(holder + MANAGER)
}

fn store() -> Option<usize> {
    let manager = manager()?;
    // SAFETY: the manager's own fields; the providers are made with it and stay, each beginning with its table.
    unsafe {
        let n = ((manager + 4) as *const u32).read_volatile().min(8) as usize;
        let table = BASE.load(Ordering::Relaxed) + STORE_TABLE;
        (0..n).map(|i| ((manager + 8 + i * 8) as *const usize).read_volatile()).find(|&p| p != 0 && (p as *const usize).read_volatile() == table)
    }
}

/// The title asks the store for its durables again at its next update; false: it has asked for none yet.
pub(crate) fn ask_store() -> bool {
    let Some(store) = store() else { return false };
    // SAFETY: the provider's byte, set as `FUN_142929ac0` sets it, from any thread.
    unsafe { AtomicU8::from_ptr((store + ASK_AGAIN) as *mut u8) }.store(1, Ordering::Release);
    true
}

/// Whether that is still to come.
pub(crate) fn asking() -> bool {
    // SAFETY: as in [`ask_store`].
    store().is_some_and(|store| unsafe { ((store + ASK_AGAIN) as *const u8).read_volatile() } != 0)
}

/// Whether the title has its manager yet.
pub(crate) fn begun() -> bool {
    manager().is_some()
}

/// Whether no comparison of the content packs with their licences is on its way.
pub(crate) fn compared() -> bool {
    // SAFETY: the manager's own field.
    manager().is_some_and(|manager| unsafe { ((manager + COMPARE) as *const u32).read_volatile() } == 0)
}

/// What the store told the title of the durable `id`; `None`: nothing yet.
pub(crate) fn held(id: &str) -> Option<bool> {
    let store = store()?;
    // SAFETY: the provider's own table, made with it; a byte read while the title writes it is the old or the new one.
    unsafe {
        let groups = ((store + GROUPS) as *const u32).read_volatile();
        let table = ((store + TABLE) as *const usize).read_volatile();
        if table == 0 || groups > 64 { None } else { held_in(table, groups as usize, id) }
    }
}

/// # Safety
/// `table` is a table of `groups` groups as the title has it.
unsafe fn held_in(table: usize, groups: usize, id: &str) -> Option<bool> {
    let byte = |at: usize| {
        // SAFETY: the caller's promise.
        unsafe { (at as *const u8).read_volatile() }
    };
    for group in (0..groups).map(|g| table + g * GROUP) {
        for durable in (0..16).filter(|&i| byte(group + i) != FREE).map(|i| group + 16 + i * DURABLE) {
            let long = usize::from(byte(durable + ID_LETTERS)) == 0x80 | id.len();
            if long && (0..id.len()).all(|i| byte(durable + ID + i).eq_ignore_ascii_case(&id.as_bytes()[i])) {
                return match byte(durable + HELD) {
                    1 => Some(true),
                    2 => Some(false),
                    _ => None,
                };
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A table as the title keeps it: two groups, a durable in each.
    #[test]
    fn a_durables_answer_is_found_by_its_id() {
        let mut table = vec![FREE; GROUP * 2];
        for (group, slot, id, held) in [(0, 3, b"9PN4LLBR8RCH", 1u8), (1, 0, b"9PLVSSH8849X", 2)] {
            let at = group * GROUP;
            table[at + slot] = 0x26;
            let durable = at + 16 + slot * DURABLE;
            table[durable + ID..durable + ID + 12].copy_from_slice(id);
            table[durable + ID_LETTERS] = 0x8c;
            table[durable + HELD] = held;
        }
        let at = table.as_ptr() as usize;
        // SAFETY: the table above.
        let held = |id| unsafe { held_in(at, 2, id) };
        assert_eq!((held("9PN4LLBR8RCH"), held("9PLVSSH8849X"), held("9ABCDEFGHIJK")), (Some(true), Some(false), None));
    }

    /// The addresses in the code are the ones used here.
    #[test]
    fn the_code_looked_for_names_the_places() {
        let to = |at: usize| i64::from(i32::from_le_bytes(USER_CODE[at..at + 4].try_into().unwrap())) + (USER_RVA + at + 4) as i64;
        assert_eq!(to(7), HOLDER as i64);
        assert_eq!(to(12), 0x37_44e0, "FUN_1403744e0: lea rax, [rcx+20h]");
        assert_eq!(u32::from_le_bytes(AGAIN_CODE[2..6].try_into().unwrap()) as usize, ASK_AGAIN);
    }

    #[test]
    fn nothing_is_asked_before_the_title_is_there() {
        assert!(!ask_store() && !asking() && !begun() && !compared() && held("9PN4LLBR8RCH").is_none());
    }
}
