//! CGBJ C3HANG (ours, not the author's): the title's per-frame entity map
//! looked up so that a key it does not hold cannot hang the game.
//! `docs/topics/core3-additions.md` "Errors (C3ERRORS)", the hang entry.
//!
//! `FUN_1450eb750(u32, entity, out, mask, i16, u8, u8)` (the title's code)
//! writes an entity's instances for a view. Called per entity of a view's
//! CPU instance list by the view's finish job (`FUN_140031890`), it finds
//! the entity's slot in an open-addressed map (16 control bytes and 16
//! slots of `u32 key, u32 value` a group, `0x90` bytes; empty control
//! bytes negative) at title `0x14876fc48` (groups, a power of two),
//! `0x14876fc4c` (entries) and `0x14876fc50` (the groups). Its loop keeps
//! the map's address and size in registers and has no exit but the key:
//! the title's other readers of the map (`FUN_1456c6340`) stop at a group
//! with an empty byte, this one does not.
//!
//! The play session of 2026-12-06 13:06 ended there: its stalls (frame
//! 56423) show a job thread at title `0x1450eb826`, the loop's test, in two
//! stack dumps 19.5 s apart, the title's main thread waiting for that job
//! (`FUN_145098940`), the map's clear (`FUN_1455bfa00`) waiting for its
//! readers, and the title's watchdog's null write at `0x142215c35` 30 s in
//! (`crashes.log`); c3bench5 ended with the same write. Why the key was
//! missing is not known: the line this writes names the key, its pool and
//! the map's state when it happens.
//!
//! In its place: the same lookup with the empty-byte stop and at most
//! every group once; found (or, past an empty byte, anywhere in the map,
//! which the title's loop also reaches), the function as it was; held
//! nowhere, nothing written for that entity and view (its own early return
//! for an entity with no output), counted and said.

use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};

/// The function's offset in the build `larp_game::hooks` knows, and its
/// first bytes: `push r15; push r14; push r13`.
const LOOKUP_RVA: usize = 0x50e_b750;
const LOOKUP_ENTRY: [u8; 6] = [0x41, 0x57, 0x41, 0x56, 0x41, 0x55];

/// The map's globals (offsets in the image): groups (u32), entries (u32),
/// the groups' address.
const MAP_GROUPS: usize = 0x876_fc48;
const MAP_ENTRIES: usize = 0x876_fc4c;
const MAP_TABLE: usize = 0x876_fc50;
/// The clear's count of readers still running (`FUN_1455bfa00` waits for
/// them while it is not 0).
const MAP_READERS: usize = 0x8d7_a9b0;
/// The entity pools by kind (`[entity + 0x30]`): each pool's first
/// entity, its stride (u32 at +8) and its per-entity words (at +0x28).
const POOLS: usize = 0xabb_e7c0;
const KIND_AT: usize = 0x30;

/// A group: 16 control bytes, then 16 slots of 8 bytes.
const GROUP: usize = 0x90;

static LOOKUP: AtomicUsize = AtomicUsize::new(0);
static BASE: AtomicUsize = AtomicUsize::new(0);
/// Lookups of a key the map does not hold.
static MISSED: AtomicU64 = AtomicU64::new(0);
/// Lookups of a key held past an empty byte of its probe (told in [`missed`]'s line).
static PAST_EMPTY: AtomicU64 = AtomicU64::new(0);

/// The title's hash of a key (murmur3's finaliser).
fn mix(key: u32) -> u32 {
    let h = (key >> 16 ^ key).wrapping_mul(0x85eb_ca6b);
    let h = (h >> 13 ^ h).wrapping_mul(0xc2b2_ae35);
    h >> 16 ^ h
}

/// Where a lookup ends: the key's group, or an empty byte, or every group
/// seen without either (the title's loop would never end).
#[derive(Debug, PartialEq, Eq)]
enum Found {
    At(usize),
    Empty,
    Nowhere,
}

/// The title's probe over `groups` groups at `table`, stopping as its
/// other readers do.
///
/// # Safety
/// `table` holds `groups` groups (a power of two, not 0) of [`GROUP`] bytes.
unsafe fn probe(table: usize, groups: u32, key: u32) -> Found {
    let h = mix(key);
    let tag = (h & 0x7f) as u8;
    let mut g = h >> 7;
    for _ in 0..groups {
        g &= groups - 1;
        let at = table + g as usize * GROUP;
        // SAFETY: the group is in the table by the contract.
        let control: [u8; 16] = unsafe { std::ptr::read_unaligned(at as *const [u8; 16]) };
        for (i, &c) in control.iter().enumerate() {
            // SAFETY: as above: slot i of the group.
            if c == tag && unsafe { std::ptr::read_unaligned((at + 16 + i * 8) as *const u32) } == key {
                return Found::At(g as usize);
            }
        }
        if control.iter().any(|&c| c & 0x80 != 0) {
            return Found::Empty;
        }
        g = g.wrapping_add(1);
    }
    Found::Nowhere
}

/// The group holding `key` anywhere in the map, read slot by slot (for the
/// line: a key in another group than its probe reaches is a map changed
/// under the reader).
///
/// # Safety
/// As [`probe`].
unsafe fn anywhere(table: usize, groups: u32, key: u32) -> Option<usize> {
    (0..groups as usize).find(|g| {
        let at = table + g * GROUP;
        (0..16).any(|i| {
            // SAFETY: by the contract.
            let c = unsafe { *((at + i) as *const u8) };
            c & 0x80 == 0 && unsafe { std::ptr::read_unaligned((at + 16 + i * 8) as *const u32) } == key
        })
    })
}

/// The entity's key as the title makes it, and its pool kind.
///
/// # Safety
/// `entity` is 0 or an entity of the title's pools, in the image at `base`.
unsafe fn key_of(base: usize, entity: usize) -> (u32, u8) {
    if entity == 0 {
        return (0x1ffff, 0);
    }
    // SAFETY: by the contract: the entity's kind, its pool and the pool's
    // words, as `FUN_1450eb750` reads them.
    unsafe {
        let kind = *((entity + KIND_AT) as *const u8);
        let pool = *((base + POOLS + kind as usize * 8) as *const usize);
        let first = *(pool as *const usize);
        let stride = *((pool + 8) as *const u32) as usize;
        let index = ((entity.wrapping_sub(first)) / stride.max(1)) as u32 & 0x1ffff;
        let words = *((pool + 0x28) as *const usize);
        let word = *((words + index as usize * 4) as *const u32);
        ((kind as u32 & 0x1f) << 17 | index | (word << 5 & 0xffc0_0000), kind)
    }
}

/// In place of `FUN_1450eb750`: the function if the map holds the entity's
/// key; otherwise nothing, said.
extern "system" fn instances_written(a: u64, entity: usize, out: usize, mask: u64, e: u64, f: u64, g: u64) {
    // SAFETY: the function as it was, with every argument as it came.
    let original: extern "system" fn(u64, usize, usize, u64, u64, u64, u64) =
        unsafe { std::mem::transmute(LOOKUP.load(Ordering::Acquire)) };
    let base = BASE.load(Ordering::Relaxed);
    // SAFETY: the map's globals in the image; the title's own loop reads
    // them so at this call.
    let (groups, table) = unsafe { (*((base + MAP_GROUPS) as *const u32), *((base + MAP_TABLE) as *const usize)) };
    if groups == 0 || table == 0 || !groups.is_power_of_two() {
        return missed(base, entity, 0, groups, table, "no map");
    }
    // SAFETY: the entity the job passes; the map as the title holds it.
    let (key, _) = unsafe { key_of(base, entity) };
    // SAFETY: the map's groups, `groups` of them.
    match unsafe { probe(table, groups, key) } {
        Found::At(_) => original(a, entity, out, mask, e, f, g),
        // The title's loop goes on past an empty byte: a key held further
        // on (a map changed under its readers) it still finds.
        // SAFETY: as above.
        _ if unsafe { anywhere(table, groups, key) }.is_some() => {
            PAST_EMPTY.fetch_add(1, Ordering::Relaxed);
            original(a, entity, out, mask, e, f, g)
        }
        Found::Empty => missed(base, entity, key, groups, table, "not in the map (an empty byte at its place)"),
        Found::Nowhere => missed(base, entity, key, groups, table, "not in the map (no empty byte anywhere)"),
    }
}

#[cold]
fn missed(base: usize, entity: usize, key: u32, groups: u32, table: usize, how: &str) {
    let n = MISSED.fetch_add(1, Ordering::Relaxed) + 1;
    if n > 8 && !n.is_power_of_two() {
        return;
    }
    // SAFETY: the map's globals and, when there is a map, its groups.
    let (entries, readers, elsewhere) = unsafe {
        (
            *((base + MAP_ENTRIES) as *const u32),
            *((base + MAP_READERS) as *const u32),
            (table != 0 && groups.is_power_of_two()).then(|| anywhere(table, groups, key)).flatten(),
        )
    };
    // SAFETY: as in the hook.
    let kind = if entity == 0 { 0 } else { unsafe { *((entity + KIND_AT) as *const u8) } };
    tracing::warn!(
        times = n,
        how,
        key = format_args!("{key:#x}"),
        kind,
        index = key & 0x1ffff,
        entity = format_args!("{entity:#x}"),
        groups,
        entries,
        readers_flag = format_args!("{readers:#x}"),
        elsewhere = ?elsewhere,
        past_empty = PAST_EMPTY.load(Ordering::Relaxed),
        home = mix(key) >> 7 & groups.wrapping_sub(1),
        frame = larp_hle::frame::current(),
        "title entity map: a view's instances asked for an entity the map does not hold; skipped (the title's \
         loop would never end: c3 hang of 2026-12-06)"
    );
}

/// For the build the hooks table knows (its hash): the lookup's detour.
/// Call before the title runs.
pub fn install(blake3_hex: &str, base: usize) {
    if larp_game::hooks::hooks(blake3_hex).is_none() {
        return;
    }
    BASE.store(base, Ordering::Relaxed);
    // SAFETY: the bytes are checked by the detour; no title code runs yet.
    match unsafe { larp_loader::detour(base + LOOKUP_RVA, &LOOKUP_ENTRY, &[], instances_written as *const () as usize, &LOOKUP) } {
        Ok(()) => tracing::info!("title entity map: the view instances' lookup at title+{LOOKUP_RVA:#x} stops at a missing key"),
        Err(e) => tracing::warn!("title entity map: the lookup at title+{LOOKUP_RVA:#x} not hooked: {e}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A map of `groups` groups, all empty.
    fn map(groups: usize) -> Vec<u8> {
        let mut m = vec![0u8; groups * GROUP];
        for g in 0..groups {
            m[g * GROUP..g * GROUP + 16].fill(0x80);
        }
        m
    }

    fn put(m: &mut [u8], groups: u32, key: u32, at_group: Option<u32>) {
        let h = mix(key);
        let g = at_group.unwrap_or(h >> 7 & (groups - 1)) as usize;
        let slot = (0..16).find(|&i| m[g * GROUP + i] & 0x80 != 0).unwrap();
        m[g * GROUP + slot] = (h & 0x7f) as u8;
        m[g * GROUP + 16 + slot * 8..g * GROUP + 20 + slot * 8].copy_from_slice(&key.to_le_bytes());
    }

    #[test]
    fn the_hash_is_the_titles() {
        // FUN_1450eb750: imul -0x7a143595, imul -0x3d4d51cb.
        assert_eq!(0x85eb_ca6bu32, (-0x7a14_3595i32) as u32);
        assert_eq!(0xc2b2_ae35u32, (-0x3d4d_51cbi32) as u32);
        assert_eq!(mix(0), 0);
    }

    #[test]
    fn a_held_key_is_found_and_a_missing_one_stops() {
        let groups = 8;
        let mut m = map(groups as usize);
        put(&mut m, groups, 0x2_1234, None);
        let t = m.as_ptr() as usize;
        // SAFETY: `m` holds `groups` groups.
        unsafe {
            assert_eq!(probe(t, groups, 0x2_1234), Found::At((mix(0x2_1234) >> 7 & 7) as usize));
            assert_eq!(probe(t, groups, 0x2_1235), Found::Empty);
            assert_eq!(anywhere(t, groups, 0x2_1234), Some((mix(0x2_1234) >> 7 & 7) as usize));
        }
    }

    #[test]
    fn a_full_map_without_the_key_ends() {
        // No empty byte anywhere: the title's loop spins; ours sees each group once.
        let groups = 4;
        let mut m = map(groups as usize);
        for g in 0..groups as usize {
            m[g * GROUP..g * GROUP + 16].fill(0x11);
        }
        let t = m.as_ptr() as usize;
        // SAFETY: as above.
        unsafe {
            assert_eq!(probe(t, groups, 7), Found::Nowhere);
            assert_eq!(anywhere(t, groups, 7), None);
        }
    }

    #[test]
    fn a_key_moved_past_an_empty_byte_is_seen_elsewhere() {
        // A key placed in a later group than its home while the home has
        // an empty byte: the probe stops, the scan names the group.
        let groups = 8;
        let mut m = map(groups as usize);
        let key = 0x4_0042;
        let home = mix(key) >> 7 & 7;
        let other = (home + 3) & 7;
        put(&mut m, groups, key, Some(other));
        let t = m.as_ptr() as usize;
        // SAFETY: as above.
        unsafe {
            assert_eq!(probe(t, groups, key), Found::Empty);
            assert_eq!(anywhere(t, groups, key), Some(other as usize));
        }
    }
}
