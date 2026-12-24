//! CGBJ C3LMB: the title's streaming budgets follow this PC's memory.
//!
//! The title sets the budget of its pool of streamed memory, and one for each
//! of ten categories in it, to constants of the console it sees: 6,236 MB in
//! all on Series X, 1,855 MB of them for the first category. Past a category's
//! budget it lowers the textures of those who matter least, past the pool's it
//! refuses to load. A card of 32 GB so showed a console's textures.
//!
//! After larp-more-better's 12 GB pool
//! (<https://git.gtahub.st/larp-more-better/larp-more-better>,
//! GPL-3.0-or-later, `resolve_unlocked_stream_budget`), which sets one figure
//! at the start. Here the budget is made again each frame: what the pool holds
//! and what the card, the memory and the commit limit have left over a
//! reserve, never under the title's own and never over [`MOST`]. The levels of
//! streamed textures (the ten categories; the title counts their bytes) lie on
//! the card alone (`crate::pager`, "The GPU side"), so what they hold does not
//! count against the PC's memory: with none of that to spare the pool still
//! grows by them, and what else is in it keeps the room it has on the console.
//! The categories get all that the pool has over the title's own.
//!
//! Where something else takes the memory, it is the categories that come down
//! first: past them the title thins its textures by its own rules, the least
//! important first. The pool's budget stops at what is held and a little more,
//! because past it the title tries each refused load again thousands of times
//! a frame (`crate::cardmem`, "the title's own demand"); only with the card
//! down to its last [`CARD_LAST`] is there no more at all. Budgets the launch
//! asked for (`--stream-budget`) stay. `docs/topics/lmb-ports.md` "The
//! streaming budgets".

use std::sync::OnceLock;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};

const MOST: u64 = 16 << 30;
/// Left free of the card's budget.
const CARD_FREE: u64 = 4 << 30;
/// Of the card's budget: from here on the pool grows no more.
const CARD_LAST: u64 = 2 << 30;
/// What the pool may still take while its textures are thinned.
const SLACK: u64 = 256 << 20;
/// Left free of the PC's memory, and of what Windows still lets programs commit (memory and page file).
const RAM_FREE: u64 = 8 << 30;
const COMMIT_FREE: u64 = 4 << 30;
/// Budgets are whole pages of 64 KiB for the title, and change by steps.
const PAGE: u64 = 64 << 10;
const STEP: u64 = 64 << 20;
/// Frames between two looks at the PC's memory.
const LOOK: u64 = 8;

/// The title's own budgets: the pool's, then the categories'; and the arena's length.
static OWN: OnceLock<([u64; 11], u64)> = OnceLock::new();
static FRAMES: AtomicU64 = AtomicU64::new(0);
static RAM_SPARE: AtomicU64 = AtomicU64::new(0);
static COMMIT: AtomicU64 = AtomicU64::new(0);
/// Since the last line: frames, those over the title's own budget, those in which textures were to be thinned for the
/// card's or the PC's memory; the least the card had free, bytes.
static SEEN: [AtomicU64; 3] = [const { AtomicU64::new(0) }; 3];
static LEAST: AtomicU64 = AtomicU64::new(u64::MAX);

/// The pool's budget and the one the categories are shares of, from the title's `own` to the most: what is `used` and
/// what is spare; `levels` of it the textures' levels. With `on` false the way back to the title's own.
fn budgets(on: bool, own: u64, [used, levels]: [u64; 2], card_free: u64, ram_spare: u64, arena: u64) -> [u64; 2] {
    let most = if on { MOST.min(arena / 4 * 3).max(own) } else { own };
    let least = |spare: u64| own.max((used + spare).next_multiple_of(PAGE));
    // (Within the title's own budget the pool stops at it, as ever.)
    let slack = if used > own { SLACK.min(card_free.saturating_sub(CARD_LAST)) } else { 0 };
    let aim = match card_free.checked_sub(CARD_FREE) {
        Some(spare) => (used + spare).min((used + ram_spare).max(own + levels)),
        // The reserve is broken into: under what the pool holds by as much.
        None => used.saturating_sub(CARD_FREE - card_free),
    };
    let aim = (aim / STEP * STEP).clamp(own, most);
    [if aim < used + slack { least(slack) } else { aim }, aim]
}

/// A category's budget where all of them, `sum` in the title, have `more` together.
fn share(category: u64, sum: u64, more: u64) -> u64 {
    if more == 0 { category } else { (u128::from(category) * u128::from(sum + more) / u128::from(sum.max(1))) as u64 / PAGE * PAGE }
}

/// The pager is open and its budgets are set; `asked`: the launch asked for its own.
pub(crate) fn opened(arena: u64, asked: bool) {
    if !asked && let Some(at) = crate::pager::budgets_at() {
        // SAFETY: the title's budgets, eight aligned bytes each in its image, set just before the pager's init.
        let _ = OWN.set((at.map(|at| unsafe { (at as *const u64).read_volatile() }), arena));
    }
}

/// What the PC has free: memory, and what Windows still lets programs commit (0 where it does not say).
pub(crate) fn pc_free() -> [u64; 2] {
    use windows_sys::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
    // SAFETY: plain data the call fills in; a sized structure.
    unsafe {
        let mut m: MEMORYSTATUSEX = std::mem::zeroed();
        m.dwLength = std::mem::size_of::<MEMORYSTATUSEX>() as u32;
        if GlobalMemoryStatusEx(&mut m) == 0 { [0; 2] } else { [m.ullAvailPhys, m.ullAvailPageFile] }
    }
}

/// What the PC has over its reserve: its memory's and its commit limit's, the less.
fn ram_spare() -> u64 {
    let [memory, commit] = pc_free();
    COMMIT.store(commit, Relaxed);
    memory.saturating_sub(RAM_FREE).min(commit.saturating_sub(COMMIT_FREE))
}

/// Every frame: the budgets by this PC's memory, or the title's own. `levels`: the bytes of streamed textures' levels,
/// as the title counts them.
pub fn frame(on: bool, levels: u64) {
    let (Some((own, arena)), Some(at)) = (OWN.get(), crate::pager::budgets_at()) else { return };
    if FRAMES.fetch_add(1, Relaxed) % LOOK == 0 {
        RAM_SPARE.store(ram_spare(), Relaxed);
    }
    let used = crate::pager::pool().map_or(0, |[used, _]| used);
    let now = match crate::cardmem::figures() {
        Some(f) => {
            let free = f.budget.saturating_sub(f.used);
            LEAST.fetch_min(free, Relaxed);
            budgets(on, own[0], [used, levels.min(used)], free, RAM_SPARE.load(Relaxed), *arena)
        }
        _ => [own[0]; 2],
    };
    let [now, aim] = now;
    SEEN[0].fetch_add(1, Relaxed);
    SEEN[1].fetch_add(u64::from(now > own[0]), Relaxed);
    SEEN[2].fetch_add(u64::from(on && aim < used + SLACK), Relaxed);
    let sum = own[1..].iter().sum();
    for (i, at) in at.into_iter().enumerate() {
        let to = if i == 0 { now } else { share(own[i], sum, aim - own[0]) };
        // SAFETY: as in [`opened`]; the title only reads them once its pager is open, whole eight bytes each.
        unsafe {
            if (at as *const u64).read_volatile() != to {
                (at as *mut u64).write_volatile(to);
            }
        }
    }
}

/// Since the last line.
pub fn said() -> String {
    let [frames, over, held] = std::array::from_fn(|i| SEEN[i].swap(0, Relaxed));
    let least = LEAST.swap(u64::MAX, Relaxed);
    let least = if least == u64::MAX { 0 } else { least };
    format!(
        " room_frames={frames} room_over_own={over} room_held={held} card_free_least_mb={} ram_spare_mb={} commit_free_mb={}",
        least >> 20,
        RAM_SPARE.load(Relaxed) >> 20,
        COMMIT.load(Relaxed) >> 20
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    const GB: u64 = 1 << 30;
    const OWN: u64 = 0x1_85C0_0000;

    #[test]
    fn lmb_the_pool_grows_with_room_and_shrinks_before_the_card_is_full() {
        let at = |used, free, ram| budgets(true, OWN, [used, 0], free, ram, 64 * GB);
        assert_eq!(at(5 * GB, 18 * GB, 40 * GB), [MOST; 2]);
        // 8 GB held, 6 free: 2 over the reserve.
        assert_eq!(at(8 * GB, 6 * GB, 40 * GB), [10 * GB; 2]);
        assert_eq!(at(8 * GB, 18 * GB, GB), [9 * GB; 2]);
        // Into the reserve: thinned to under what is held, with a little left to take, then none.
        assert_eq!(at(12 * GB, 3 * GB, 40 * GB), [12 * GB + SLACK, 11 * GB]);
        assert_eq!(at(12 * GB, 2 * GB, 40 * GB), [12 * GB, 10 * GB]);
        assert_eq!(at(7 * GB, 0, 40 * GB), [7 * GB, OWN]);
        assert_eq!(at(GB, 5 * GB, 0), [OWN; 2]);
        assert_eq!(at(OWN, 3 * GB, 40 * GB), [OWN; 2]);
        assert_eq!(budgets(true, OWN, [8 * GB, 0], 20 * GB, 40 * GB, 12 * GB), [9 * GB; 2]);
        // No memory of the PC to spare: by the levels held, and still not past the card's reserve.
        assert_eq!(budgets(true, OWN, [5 * GB, 2 * GB], 18 * GB, 0, 64 * GB), [(OWN + 2 * GB) / STEP * STEP; 2]);
        assert_eq!(budgets(true, OWN, [7 * GB, 6 * GB], 5 * GB, 0, 64 * GB), [8 * GB; 2]);
        // Taken back: the title's own, by thinning.
        assert_eq!(budgets(false, OWN, [9 * GB, 5 * GB], 18 * GB, 40 * GB, 64 * GB), [9 * GB + SLACK, OWN]);
        assert_eq!(budgets(false, OWN, [5 * GB, GB], 18 * GB, 40 * GB, 64 * GB), [OWN; 2]);
    }

    #[test]
    fn lmb_the_categories_get_what_the_pool_has_more() {
        let own = [0x73F0_0000u64, 0xF60_0000, 0xC80_0000, 0x500_0000, 0x640_0000, 0x400_0000, 0x80_0000, 0x400_0000, 0x10_0000, 0];
        let sum = own.iter().sum::<u64>();
        assert_eq!(own.map(|c| share(c, sum, 0)), own);
        let got = own.map(|c| share(c, sum, 4 * GB));
        assert!(got.iter().all(|c| c % PAGE == 0) && got.iter().zip(own).all(|(g, o)| *g >= o));
        assert!((sum + 4 * GB) - got.iter().sum::<u64>() < 10 * PAGE);
    }
}
