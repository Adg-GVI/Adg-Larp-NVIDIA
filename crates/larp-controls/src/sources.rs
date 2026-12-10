//! Has the title file its prompts again after the source lists of its actions changed.
//!
//! The prompt manager (image+0x9e25800) keeps every prompt it holds in a group per source (the key
//! or button) of the prompt's action. It finds the groups through the action's source list, both to
//! file a prompt and to take it out. With a list swapped in between, a prompt that goes stays in its
//! old group after it is freed, and the manager's next walk reads it (a crash at image+0x613b56).
//!
//! Each frame the manager takes its lock, files every prompt again if the title's own controls
//! changed (image+0x97c340), and walks the groups after that. A change of ours ([`changed`]) has
//! every prompt filed again at the same place, by the title's own function for it.

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, Ordering};

use crate::host::hooks;
use crate::peek;

const FILE_IF_CHANGED: u32 = 0x0097_C340;
const FILE_IF_CHANGED_CALL: u32 = 0x0097_C034;
/// Empties the groups and files every prompt the manager holds.
const FILE_ALL: usize = 0x056E_1B90;

// The manager's: the prompts it holds, and its groups (a hash table of linked nodes).
const HELD: usize = 0x118;
const BUCKETS: usize = 0x140;
// A group's: its source at +0, its prompts, the next one in the bucket.
const GROUP_PROMPTS: usize = 0x80;
const GROUP_NEXT: usize = 0xA0;

static CHANGED: AtomicBool = AtomicBool::new(false);

/// A source list of an action was swapped.
pub fn changed() {
    CHANGED.store(true, Ordering::Release);
}

/// A list of the title's: the pointer, then the number of entries (16 bits).
fn list(at: usize) -> Vec<usize> {
    let (entries, count) = (peek::r64(at), usize::from(peek::r16(at + 8)));
    (0..count).map(|i| peek::r64(entries + 8 * i)).collect()
}

/// The prompts in each source's group, and how many of them the manager doesn't hold (any more).
fn groups(manager: usize) -> (BTreeMap<u32, usize>, usize) {
    let held = list(manager + HELD);
    let (buckets, count) = (peek::r64(manager + BUCKETS), peek::r32(manager + BUCKETS + 8) as usize);
    let (mut found, mut dead) = (BTreeMap::new(), 0);
    for b in 0..count.min(4096) {
        let mut node = peek::r64(buckets + 8 * b);
        for _ in 0..256 {
            if node == 0 {
                break;
            }
            let prompts = list(node + GROUP_PROMPTS);
            if !prompts.is_empty() {
                found.insert(peek::r32(node), prompts.len());
            }
            dead += prompts.iter().filter(|p| !held.contains(p)).count();
            node = peek::r64(node + GROUP_NEXT);
        }
    }
    (found, dead)
}

/// In place of the manager's call, on its thread and under its lock.
unsafe extern "system" fn file_if_changed(manager: usize) {
    let base = hooks::game_base();
    if CHANGED.swap(false, Ordering::AcqRel) {
        let (before, dead) = groups(manager);
        let file_all: unsafe extern "system" fn(usize) = std::mem::transmute(base + FILE_ALL);
        file_all(manager);
        if !before.is_empty() {
            let (after, dead_after) = groups(manager);
            tracing::info!(
                dead,
                dead_after,
                before = format_args!("{before:x?}"),
                after = format_args!("{after:x?}"),
                "prompts: filed again by their new sources"
            );
        }
    }
    let orig: unsafe extern "system" fn(usize) = std::mem::transmute(base + FILE_IF_CHANGED as usize);
    orig(manager);
}

/// # Safety
/// `base` is the mapped supported image.
pub unsafe fn install(base: usize) -> bool {
    hooks::redirect(base, FILE_IF_CHANGED_CALL, FILE_IF_CHANGED, file_if_changed as *const () as usize, "the prompts' filing by source")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_dead_prompt_in_a_group_is_counted() {
        // Two held prompts; the group of M (0x4d) has one of them and one the manager let go, the
        // next group in the same bucket has the other.
        let held = [0x1000u64, 0x2000];
        let (m, other) = ([0x1000u64, 0x3000], [0x2000u64]);
        let mut second = [0u64; 0x15];
        second[0] = 0x3008;
        second[GROUP_PROMPTS / 8] = other.as_ptr() as u64;
        second[GROUP_PROMPTS / 8 + 1] = 1;
        let mut first = [0u64; 0x15];
        first[0] = 0x4d;
        first[GROUP_PROMPTS / 8] = m.as_ptr() as u64;
        first[GROUP_PROMPTS / 8 + 1] = 2;
        first[GROUP_NEXT / 8] = second.as_ptr() as u64;
        let buckets = [0u64, first.as_ptr() as u64];
        let mut manager = [0u64; 0x2b];
        manager[HELD / 8] = held.as_ptr() as u64;
        manager[HELD / 8 + 1] = 2;
        manager[BUCKETS / 8] = buckets.as_ptr() as u64;
        manager[BUCKETS / 8 + 1] = 2;
        let (found, dead) = groups(manager.as_ptr() as usize);
        assert_eq!(found, BTreeMap::from([(0x4d, 2), (0x3008, 1)]));
        assert_eq!(dead, 1);
    }
}
