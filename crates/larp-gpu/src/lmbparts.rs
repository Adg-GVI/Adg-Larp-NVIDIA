//! CGBJ C3LMB: the parts of the cut `lmb` that lie in this crate, as
//! `larp_hle::lmb` has them on now: told once a frame, read by one load.
//! `docs/topics/lmb-ports.md` "The cut `lmb`".

use std::sync::atomic::{AtomicU32, Ordering::Relaxed};

/// The fed heap's copy is lent to a draw, not counted: its one count was
/// written twice for each address a draw named, by all recording threads
/// (after larp-more-better's `LARP_DRAW_BORROW_FED`).
pub const FED: u32 = 128;
/// A staged view's use is noted every few frames, not at each (after
/// larp-more-better's `LARP_STAGE_FAST`).
pub const LOOK: u32 = 256;
/// A bind's parts are timed at one bind in [`EVERY`], not at each.
pub const METER: u32 = 512;
/// The heaviest of the recording items that wait for one counter is the
/// first of them (`crate::itemorder`).
pub const GROUP: u32 = 4096;
/// What a call for ray-tracing structures names is read in place
/// (`crate::safecopy`, `named`).
pub const DIRECT: u32 = 8192;
/// The table of the bottom levels alive is made again only where one changed
/// (`crate::rt`, `live`).
pub const TABLE: u32 = 16384;
/// (A prime: a draw's stages come in twos and threes.)
pub(crate) const EVERY: u32 = 17;

static ON: crate::apart::Apart<AtomicU32> = crate::apart::Apart(AtomicU32::new(0));

pub fn set(parts: u32) {
    ON.store(parts, Relaxed);
}

#[inline]
pub(crate) fn on(part: u32) -> bool {
    ON.load(Relaxed) & part != 0
}
