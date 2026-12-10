//! Which skeleton bones the X-ray joins, by bone id (pure).
//!
//! A bone's id is `joaat` of its lower-case name (research13's `skeleton596_fixed.tsv`; a unit test
//! checks every id against its name). The ids are found in each skeleton's bone records at run time:
//! the index in the 596-bone story skeleton is only a first guess (checked against the record's id),
//! NPC skeletons are searched by id. Nothing about a particular character is stored.

use alloc::vec::Vec;

use zrox::Vec3;

/// One bone the X-ray uses.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct XBone {
    pub name: &'static str,
    /// `joaat(lower-case name)`: the 32-bit id in the bone's record.
    pub id: u32,
    /// Its index in the 596-bone story skeleton (a guess, checked by id before use).
    pub index: u16,
}

const fn b(name: &'static str, id: u32, index: u16) -> XBone {
    XBone { name, id, index }
}

/// The bones, in [`CHAINS`] order of first use.
pub const BONES: [XBone; 24] = [
    b("SKEL_Head", 0x34C5_3E77, 220),
    b("SKEL_Neck1", 0x5F05_7D66, 218),
    b("SKEL_Neck0", 0x216B_0232, 217),
    b("SKEL_Spine6", 0xA78F_21EA, 113),
    b("SKEL_Spine4", 0xFA0C_C6E4, 111),
    b("SKEL_Spine2", 0xF242_374F, 109),
    b("SKEL_Spine0", 0x41E5_D6A1, 107),
    b("SKEL_Pelvis", 0x8133_DE19, 1),
    b("SKEL_L_Clavicle", 0xFB61_FBB5, 114),
    b("SKEL_L_UpperArm", 0x3363_E579, 115),
    b("SKEL_L_Forearm", 0x052E_A8FA, 116),
    b("SKEL_L_Hand", 0xA49B_BD43, 117),
    b("SKEL_R_Clavicle", 0xB130_45DC, 339),
    b("SKEL_R_UpperArm", 0x0295_D8F8, 340),
    b("SKEL_R_Forearm", 0xB409_B89D, 341),
    b("SKEL_R_Hand", 0xB35A_BA83, 342),
    b("SKEL_L_Thigh", 0x3314_F242, 2),
    b("SKEL_L_Calf", 0xAF6F_89C0, 3),
    b("SKEL_L_Foot", 0x3EC3_BB37, 4),
    b("SKEL_L_Toe0", 0x7E92_B994, 7),
    b("SKEL_R_Thigh", 0x364E_7F26, 38),
    b("SKEL_R_Calf", 0xD1BD_2D01, 39),
    b("SKEL_R_Foot", 0xAFCE_3373, 40),
    b("SKEL_R_Toe0", 0xC5AE_0503, 43),
];

/// The lines drawn, as positions in [`BONES`]: each chain bone to bone, skipping bones a skeleton
/// doesn't have. Head-neck-spine-pelvis, both arms from the top of the spine, both legs.
pub const CHAINS: [&[usize]; 5] = [
    &[0, 1, 2, 3, 4, 5, 6, 7],
    &[3, 8, 9, 10, 11],
    &[3, 12, 13, 14, 15],
    &[7, 16, 17, 18, 19],
    &[7, 20, 21, 22, 23],
];

/// Fewer segments than this: the skeleton isn't one these ids describe (the caller falls back to
/// parent links).
pub const MIN_SEGMENTS: usize = 4;

/// Skeleton index pairs to join, from where each of [`BONES`] was found (`found[i]` = index in this
/// skeleton). Empty when fewer than [`MIN_SEGMENTS`] could be made.
pub fn chain_segments(found: &[Option<usize>; BONES.len()]) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    for chain in CHAINS {
        let present: Vec<usize> = chain.iter().filter_map(|&k| found[k]).collect();
        for pair in present.windows(2) {
            if pair[0] != pair[1] && !out.contains(&(pair[0], pair[1])) {
                out.push((pair[0], pair[1]));
            }
        }
    }
    if out.len() < MIN_SEGMENTS {
        out.clear();
    }
    out
}

/// Finds every bone of [`BONES`] with `id_at(index)` (the id in a skeleton's bone record, `None` when
/// that record can't be read) over `count` records: the expected index first, then a search.
pub fn resolve(count: usize, id_at: impl Fn(usize) -> Option<u32>) -> [Option<usize>; BONES.len()] {
    let mut found = [None; BONES.len()];
    let mut missing = false;
    for (k, bone) in BONES.iter().enumerate() {
        let i = bone.index as usize;
        if i < count && id_at(i) == Some(bone.id) {
            found[k] = Some(i);
        } else {
            missing = true;
        }
    }
    if missing {
        for i in 0..count {
            let Some(id) = id_at(i) else { continue };
            if let Some(k) = BONES.iter().position(|b| b.id == id) {
                if found[k].is_none() {
                    found[k] = Some(i);
                }
            }
        }
    }
    found
}

/// The index of bone `id` in a skeleton data's id map, as the game's lookup finds it (0x00047DC0):
/// `cap` slots (a power of two) of (id, index), start at `id & (cap - 1)`, step to the next slot
/// while the slot is used by another id; an empty slot (id 0xFFFFFFFF) ends the search. `entry(i)` is
/// slot `i` (`None`: not readable).
pub fn map_lookup(cap: usize, entry: impl Fn(usize) -> Option<(u32, u32)>, id: u32) -> Option<usize> {
    if cap == 0 || !cap.is_power_of_two() || id == u32::MAX {
        return None;
    }
    let mask = cap - 1;
    let mut slot = id as usize & mask;
    for _ in 0..cap {
        let (have, index) = entry(slot)?;
        if have == id {
            return Some(index as usize);
        }
        if have == u32::MAX {
            return None;
        }
        slot = (slot + 1) & mask;
    }
    None
}

// --- How often skeletons are read ----------------------------------------------------------------

/// A skeleton is read every this many frames per NPC (staggered over the NPCs, so each frame reads
/// about half of them); between reads its last bones move with the NPC's position and facing.
pub const BONE_FRAMES: u32 = 2;
/// Skeletons read at most (the nearest NPCs); the others get a plain box.
pub const MAX_SKELETONS: usize = 64;

/// Whether the NPC in list slot `slot` reads its skeleton this frame (`have`: it has bones from
/// an earlier frame).
pub fn bones_due(frame: u32, slot: usize, have: bool) -> bool {
    slot < MAX_SKELETONS && (!have || (frame as usize).wrapping_add(slot) % BONE_FRAMES as usize == 0)
}

/// Bone segments in the entity's own frame (right, forward, up from its position) placed in the
/// world with its present position and basis.
pub fn place(local: &[(Vec3, Vec3)], pos: Vec3, basis: [Vec3; 3]) -> Vec<(Vec3, Vec3)> {
    let [r, f, u] = basis;
    let world = |v: Vec3| pos + r * v.x + f * v.y + u * v.z;
    local.iter().map(|&(a, b)| (world(a), world(b))).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use zrox::hash::joaat;

    #[test]
    fn ids_are_joaat_of_the_lower_case_names() {
        for bone in BONES {
            assert_eq!(bone.id, joaat(&bone.name.to_ascii_lowercase()), "{}", bone.name);
            assert_eq!(bone.id, joaat(bone.name), "{}", bone.name);
        }
        // No bone twice, no two at one index.
        for (i, a) in BONES.iter().enumerate() {
            for c in &BONES[i + 1..] {
                assert_ne!(a.id, c.id);
                assert_ne!(a.index, c.index);
            }
        }
        // Every bone is used by a chain, every chain position is a bone.
        for k in 0..BONES.len() {
            assert!(CHAINS.iter().any(|c| c.contains(&k)), "{}", BONES[k].name);
        }
        assert!(CHAINS.iter().all(|c| c.iter().all(|&k| k < BONES.len())));
    }

    /// A skeleton laid out as the story one: every bone at its index.
    fn story_ids(i: usize) -> Option<u32> {
        BONES.iter().find(|b| b.index as usize == i).map(|b| b.id).or(Some(0x1234_0000 + i as u32))
    }

    #[test]
    fn the_story_skeleton_resolves_at_the_expected_indices() {
        let found = resolve(596, story_ids);
        for (k, b) in BONES.iter().enumerate() {
            assert_eq!(found[k], Some(b.index as usize), "{}", b.name);
        }
        let s = chain_segments(&found);
        assert_eq!(s.len(), 7 + 4 + 4 + 4 + 4);
        assert!(s.contains(&(220, 218)) && s.contains(&(107, 1)) && s.contains(&(113, 114)) && s.contains(&(4, 7)), "{s:?}");
    }

    #[test]
    fn another_skeleton_is_searched_by_id() {
        // An NPC skeleton: other indices, no toes, no Neck1.
        let ids: Vec<u32> = BONES.iter().filter(|b| !b.name.contains("Toe") && b.name != "SKEL_Neck1").map(|b| b.id).rev().collect();
        let found = resolve(ids.len() + 3, |i| ids.get(i).copied());
        assert_eq!(found.iter().filter(|f| f.is_some()).count(), 21);
        let head = found[0].unwrap();
        let neck0 = found[2].unwrap();
        let s = chain_segments(&found);
        // The chain closes over the missing Neck1.
        assert!(s.contains(&(head, neck0)), "{s:?}");
        assert_eq!(s.len(), 6 + 4 + 4 + 3 + 3);
        // An unreadable record is skipped, not matched.
        let found = resolve(10, |_| None);
        assert!(found.iter().all(|f| f.is_none()));
        assert!(chain_segments(&found).is_empty());
    }

    #[test]
    fn too_few_bones_give_nothing() {
        let mut found = [None; BONES.len()];
        found[0] = Some(5);
        found[1] = Some(6);
        found[2] = Some(7);
        assert!(chain_segments(&found).is_empty());
    }

    #[test]
    fn skeleton_reads_are_staggered_and_capped() {
        // With bones already read: every second frame per NPC, half the NPCs each frame.
        for frame in 0..6 {
            let n = (0..40).filter(|&s| bones_due(frame, s, true)).count();
            assert_eq!(n, 20);
        }
        assert!(bones_due(0, 0, true) && !bones_due(1, 0, true) && bones_due(2, 0, true));
        // A new NPC reads at once; past the cap never.
        assert!(bones_due(1, 2, false) && !bones_due(1, 2, true));
        assert!(bones_due(1, 0, false));
        assert!(!bones_due(0, MAX_SKELETONS, false));
        assert_eq!(MAX_SKELETONS, 64);
    }

    #[test]
    fn the_id_map_is_probed_as_the_game_does() {
        // 8 slots; ids placed with the game's rule (start at id & 7, next free slot).
        let mut map = [(u32::MAX, 0u32); 8];
        for (index, id) in [(5u32, 0x34C5_3E77u32), (9, 0x8133_DE1F), (2, 0x0000_0017), (7, 0x1111_1117)] {
            let mut s = id as usize & 7;
            while map[s].0 != u32::MAX {
                s = (s + 1) & 7;
            }
            map[s] = (id, index);
        }
        let at = |i: usize| map.get(i).copied();
        assert_eq!(map_lookup(8, at, 0x34C5_3E77), Some(5));
        // All four start at slot 7: the search wraps past the end.
        assert_eq!(map_lookup(8, at, 0x0000_0017), Some(2));
        assert_eq!(map_lookup(8, at, 0x1111_1117), Some(7));
        assert_eq!(map_lookup(8, at, 0x8133_DE1F), Some(9));
        assert_eq!(map_lookup(8, at, 0x0BAD_0001), None);
        // A full map without the id ends; bad capacities and unreadable slots give nothing.
        let full = |i: usize| Some((0x100 + i as u32, i as u32));
        assert_eq!(map_lookup(8, full, 0x0BAD_0001), None);
        assert_eq!(map_lookup(6, at, 0x34C5_3E77), None);
        assert_eq!(map_lookup(0, at, 0x34C5_3E77), None);
        assert_eq!(map_lookup(8, |_| None, 0x34C5_3E77), None);
    }

    #[test]
    fn placed_bones_follow_the_npc() {
        let local = [(Vec3::new(0.0, 0.0, 0.7), Vec3::new(0.1, 0.0, 0.0))];
        // Facing west: right = south, forward = west.
        let basis = [Vec3::new(0.0, -1.0, 0.0), Vec3::new(-1.0, 0.0, 0.0), Vec3::UP];
        let w = place(&local, Vec3::new(10.0, 20.0, 1.0), basis);
        assert!(w[0].0.distance(Vec3::new(10.0, 20.0, 1.7)) < 1e-5);
        assert!(w[0].1.distance(Vec3::new(10.0, 19.9, 1.0)) < 1e-5);
    }
}
