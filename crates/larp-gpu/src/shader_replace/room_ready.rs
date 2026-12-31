//! C3HUNT: the room light can have zero eligible cells while b48d is still learning
//! surfaces. Read its existing slot and gate, once a second in a dev build.
//! See docs/topics/ray-tracing-off.md "Indoors", roomcells.hlsli rc_settle and rc_take.
use super::{CAMERA_ROOM_AT, COUNTS_BYTES, ROOM_SLOTS_AT, SLOT_BYTES};

// C3HUNT: copied from RC_EARLY_COUNT in the sums block. Dev-only
// resolve counters now follow it, before the flags and day gate.
const EARLY: usize = COUNTS_BYTES as usize + 0x140;

/// NORT_DAYGATE_AT .. RC_HOLD_AT inclusive (8 words).
pub(super) const START: u64 = 0x1198;
/// RC_SUMS_AT + RC_FRAMES * 8, the dispatches in which b48d stepped the rooms.
pub(super) const FRAMES: usize = 0x788 + 8 * 8;

#[derive(Debug, PartialEq)]
struct Sample {
    camera: u32,
    slot: u32,
    frame: u32,
    gate: u32,
    settle: u32,
    hold: u32,
    used: u32,
    blends: u32,
    frames: u64,
    cold_room: u32,
    cold_until: u32,
    provisional: u64,
    handover: u64,
    rays: u64,
}

fn sample(copy: &[u8]) -> Sample {
    let word = |at: usize| u32::from_le_bytes(std::array::from_fn(|i| copy[at + i]));
    let wide = |at: usize| u64::from(word(at)) | (u64::from(word(at + 4)) << 32);
    let camera = word(CAMERA_ROOM_AT) & 8191;
    let slot = ROOM_SLOTS_AT + 16 * (camera as usize & 31);
    let frame = word(slot + 12);
    let head = SLOT_BYTES as usize - 32;
    Sample {
        camera,
        slot: word(slot),
        frame,
        gate: word(head),
        settle: word(head + 8),
        hold: word(head + 28),
        used: word(head + 12 + 4 * (frame as usize & 3)),
        blends: word(head - 12),
        frames: wide(FRAMES),
        provisional: wide(EARLY),
        handover: wide(EARLY + 8),
        rays: wide(9 * 8), // b48d threads_with_ray
        cold_room: word(head - 8),
        cold_until: word(head - 4),
    }
}

pub(super) fn report(number: u64, early: &[u8], late: &[u8]) {
    let s = sample(late);
    if s.camera == 0 || s.camera >= 8190 {
        return;
    }
    // The slot and gate are in different regions of the copy. A second queue may
    // still be writing them. Reject a transition between the ordered snapshots.
    if s != sample(early) || s.hold > 3 || s.used > 4096 || s.cold_room >= 8190 || u64::from(s.blends) > s.frames
        || s.provisional.saturating_add(s.handover) > s.rays
    {
        tracing::info!(number, "C3HUNT room readiness: inconsistent copies, no sample");
        return;
    }
    let until = s.settle >> 2;
    tracing::info!(
        number, frame = s.frame, camera = s.camera, slot_room = s.slot & 8191,
        seen = s.slot >> 24, weighted = (s.slot >> 13) & 2047, all_used = s.used,
        gate_room = s.gate & 8191, gate_x16 = s.gate >> 13, state = s.settle & 3,
        until, left = until.saturating_sub(s.frame), hold = s.hold & 1, cut = s.hold >> 1,
        cold_room = s.cold_room, cold_until = s.cold_until, blend_frames = s.blends, room_frames = s.frames,
        provisional = s.provisional, handover = s.handover, rays = s.rays,
        "C3HUNT room readiness: check=ok"
    );
}

#[test]
fn room_ready_decodes_seen_but_ineligible() {
    let mut copy = vec![0u8; SLOT_BYTES as usize];
    let mut put = |at: usize, value: u32| copy[at..at + 4].copy_from_slice(&value.to_le_bytes());
    put(CAMERA_ROOM_AT, 0xc000_00c2);
    put(ROOM_SLOTS_AT + 32, 0xc2 | 29 << 24);
    put(ROOM_SLOTS_AT + 44, 913);
    let head = SLOT_BYTES as usize - 32;
    put(head - 12, 73);
    put(COUNTS_BYTES as usize + 0x140, 113);
    put(COUNTS_BYTES as usize + 0x148, 27);
    // The last two wood counters must never feed the room checks.
    put(head - 32, 8000);
    put(head - 24, 9000);
    put(9 * 8, 2056);
    put(FRAMES, 845);
    put(head - 8, 194);
    put(head - 4, 840);
    put(head, 0xc2 | 321 << 13);
    put(head + 8, 3 | 1200 << 2);
    put(head + 16, 239);
    put(head + 28, 2);
    let s = sample(&copy);
    assert_eq!((s.cold_room, s.cold_until, s.blends, s.frames), (194, 840, 73, 845));
    assert_eq!((s.provisional, s.handover, s.rays), (113, 27, 2056));
    assert_eq!((s.camera, s.slot & 8191, s.slot >> 24, (s.slot >> 13) & 2047), (194, 194, 29, 0));
    assert_eq!((s.gate >> 13, s.settle & 3, (s.settle >> 2) - s.frame, s.used, s.hold), (321, 3, 287, 239, 2));
}
