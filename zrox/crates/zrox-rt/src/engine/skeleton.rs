//! Skeleton instances (`crSkeleton`) and their bone buffers: plain reads, no game calls except the
//! bone-id lookup. Layout in [`zrox_layout::game::skeleton`].
//!
//! The readers here work on any thread (they only read memory the caller has checked), so draw-time
//! hooks can use them too; [`bone_index`] calls the game and belongs on the runtime's thread.

use zrox_layout::game::{self as g, skeleton as sk};

use crate::engine::{plausible, rd};
use crate::link::game_addr;

/// The counts of a skeleton instance and its buffer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Counts {
    pub buffer: usize,
    pub primary: usize,
    pub total: usize,
    pub active: usize,
}

/// The buffer and counts of `skel`, if they look like a skeleton's.
///
/// # Safety
/// `skel` must be readable for 0x1E0 bytes (a live skeleton instance).
pub unsafe fn counts(skel: usize) -> Option<Counts> {
    let c = Counts {
        buffer: rd::<usize>(skel + sk::BUFFER),
        primary: rd::<u32>(skel + sk::PRIMARY_BONES) as usize,
        total: rd::<u32>(skel + sk::TOTAL_BONES) as usize,
        active: rd::<u32>(skel + sk::ACTIVE_BONES) as usize,
    };
    let sane = plausible(c.buffer & !0xF) && c.buffer & 0xF == 0 && (1..=4096).contains(&c.total) && (1..=4096).contains(&c.active) && c.primary <= c.total;
    sane.then_some(c)
}

/// The entity matrix a skeleton is drawn relative to (a ped's own skeleton: `ped + 0x40`).
///
/// # Safety
/// `skel` must be a live skeleton instance.
pub unsafe fn parent_matrix(skel: usize) -> usize {
    rd::<usize>(skel + sk::PARENT_MATRIX)
}

/// Address of the object-space transform of skeleton bone `bone` (see the layout module): `None`
/// when the bone has no slot of its own or is drawn with another bone's matrix.
///
/// # Safety
/// `c` must be the live counts of a skeleton (from [`counts`]).
pub unsafe fn object_slot(c: &Counts, bone: usize) -> Option<usize> {
    if bone >= c.total {
        return None;
    }
    let map = c.buffer + sk::LOCALS + 2 * c.active * sk::TRANSFORM;
    let slot = rd::<i16>(map + bone * 2);
    if slot < 0 || slot as usize >= c.active {
        return None;
    }
    let bits = map + c.total * 4;
    if (rd::<u32>(bits + (bone >> 5) * 4) >> (bone & 31)) & 1 != 0 {
        return None;
    }
    Some(c.buffer + sk::LOCALS + (c.active + slot as usize) * sk::TRANSFORM)
}

/// Whether bone record `index` of the skeleton's data has the 32-bit bone id `id` (a cheap check that
/// a fixed index still names the expected bone).
///
/// # Safety
/// `skel` must be a live skeleton instance whose data is loaded.
pub unsafe fn bone_record_is(skel: usize, index: usize, id: u32) -> bool {
    let data = rd::<usize>(skel + sk::DATA);
    if !plausible(data) {
        return false;
    }
    let bones = rd::<usize>(data + sk::DATA_BONES);
    if !plausible(bones) {
        return false;
    }
    let rec = bones + index * sk::BONE_RECORD;
    rd::<u16>(rec + sk::BONE_RECORD_INDEX) as usize == index && rd::<u32>(rec + sk::BONE_RECORD_ID) == id
}

/// The skeleton index of bone id `id`, through the game's own lookup.
///
/// # Safety
/// `skel` must be a live skeleton instance; runtime thread.
pub unsafe fn bone_index(skel: usize, id: u32) -> Option<usize> {
    let f: extern "C" fn(usize, u32, *mut i32) -> u8 = core::mem::transmute(game_addr(g::SKEL_CONVERT_BONE_ID_TO_IDX.rva));
    let mut out = -1i32;
    (f(skel, id, &mut out) & 1 != 0 && out >= 0).then_some(out as usize)
}

/// The skeleton `CPed::GetSkeleton` returns for an entity (a fragment/ragdoll one when it has one).
///
/// # Safety
/// `ent` must be a live ped or vehicle; runtime thread.
pub unsafe fn of_entity(ent: usize) -> usize {
    let f: extern "C" fn(usize) -> usize = core::mem::transmute(game_addr(g::CPED_GET_SKELETON.rva));
    f(ent)
}
