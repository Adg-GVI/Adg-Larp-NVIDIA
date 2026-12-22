//! CGBJ C3LMB: a streamed texture keeps the sharper levels it has while there
//! is room for them, and gets those it is asked for sooner.
//!
//! The title's streamer gives each texture the level its askers of this frame
//! vote for, and takes levels away the frame the vote falls, with no wait and
//! no look at the room left. In the city the same textures went 1 > 2 > 1 > 2
//! every 0.3 to 0.6 s (run c3lmb12: about 2000 changes a second, of them some
//! 600 back to the level left seconds before, with 4.8 of the pool's 6.5 GB
//! used): seen as surfaces that turn soft and sharp again, and paid for with
//! a read, an unpacking and new views each time.
//!
//! The part `hold` of the cut `lmb` leaves the list of textures to lower
//! alone while the pool has more than [`ROOM`] of its budget free; from there
//! to [`TIGHT`] it is done one frame in [`FEW`], so that they go a few at a
//! time, and past that every frame. A texture asked for sharper meanwhile
//! leaves the list by the title's own code. Those nobody asks for at all go
//! as ever (their module may be on its way out).
//!
//! The part `wide` lifts what the console's disc and memory ask of the
//! raising (the budgets: [`larp_gpu::poolroom`]): a frame's job takes
//! [`MORE`] times the textures (the title's 128, 512 and 1,024 of
//! `FUN_143bdd9b0`), and driving at 28 m/s or more no longer keeps a texture
//! at its second or its lowest level (`FUN_144fcab50`).
//! `docs/topics/lmb-ports.md` "Textures keep their levels".

use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering::Relaxed};

/// `fill(count, job, list, urgent) -> bool`, the entries of one list into the frame's job: FUN_144f9a3d0.
const FILL: usize = 0x4F9_A3D0;
/// push r15, r14, r13, r12, rsi, rdi, rbp, rbx.
const FILL_BEGINS: [u8; 12] = [0x41, 0x57, 0x41, 0x56, 0x41, 0x55, 0x41, 0x54, 0x56, 0x57, 0x55, 0x53];
static OWN: AtomicUsize = AtomicUsize::new(0);
static BASE: AtomicUsize = AtomicUsize::new(0);
/// The list of textures that hold more levels than they are asked for.
const LOWER: u8 = 2;
/// Of the pool's budget: below this much free, the title lowers one frame in [`FEW`]; below the second, each.
const ROOM: f64 = 0.15;
const TIGHT: f64 = 0.05;
const FEW: u64 = 8;

/// The job's three limits as the title sets them in play, and how many times those it gets here.
const LIMITS: usize = 0x9C3_E1C0;
const IN_PLAY: [u32; 3] = [0x80, 0x200, 0x400];
const MORE: u32 = 4;
/// `new job(free bytes)`: FUN_1420cf700. The job keeps the pool's room as 64 KiB pages in 32 bits, and its pages in all
/// are made bytes again in 32 bits (`FUN_1443c50a0`), so that 2 GB in one job would turn over: larp-more-better's clamp.
const JOB: usize = 0x20C_F700;
/// push rsi; push rdi; sub rsp, 28h; mov rdi, rcx.
const JOB_BEGINS: [u8; 9] = [0x56, 0x57, 0x48, 0x83, 0xEC, 0x28, 0x48, 0x89, 0xCF];
static JOB_OWN: AtomicUsize = AtomicUsize::new(0);
/// The lists' first entries (a u16 each, four bytes apart: 1 and up, 0 none) and the entries' table (16 bytes each, the
/// next one's number at +2).
const LISTS: usize = 0x98D_26A8;
const ENTRIES: usize = 0x98C_C2D0;
/// The categories' bytes in use and their budgets, ten i64 each.
const CATEGORY_USED: usize = 0x9C3_E120;
const CATEGORY_BUDGETS: usize = 0x98D_26E0;

/// `cap(level, level now, asker) -> level`: FUN_144fcab50, and what it reads: the speed, the threshold, whether it is
/// driving, a byte that leaves one level, the importance that keeps two.
const FAST: usize = 0x4FC_AB50;
/// cmp cl, dl; ja +3; mov eax, ecx; ret.
const FAST_BEGINS: [u8; 7] = [0x38, 0xD1, 0x77, 0x03, 0x89, 0xC8, 0xC3];
const SPEED: usize = 0x98D_7810;
const DRIVING: usize = 0x98D_781D;
const ONE_LEVEL: usize = 0x98D_7820;
const THRESHOLD: usize = 0x98D_7830;
const IMPORTANT: usize = 0x615_9CA0;

/// Entries done by list (0 new, 1 raised, 2 lowered, 3 let go), frames that left the list alone, frames it was done.
static DONE: [AtomicU64; 6] = [const { AtomicU64::new(0) }; 6];
/// Of the new and of the raised: entries that waited as a frame came to them, summed over frames, and those it left;
/// frames; frames in which the first category, any category was over its budget; asks the driving rule would have cut.
static WAIT: [AtomicU64; 8] = [const { AtomicU64::new(0) }; 8];

/// Whether the textures to lower are left alone this frame, with `used` of `budget` bytes.
fn left_alone(used: u64, budget: u64, frame: u64) -> bool {
    let free = 1.0 - used as f64 / budget.max(1) as f64;
    budget != 0 && (free > ROOM || free > TIGHT && frame % FEW != 0)
}

/// The length of a chain of entries, each the number of the next, ended by 0.
fn chain(first: u16, next: impl Fn(u16) -> u16) -> u64 {
    let (mut at, mut n) = (first, 0);
    while at != 0 && n < u64::from(u16::MAX) {
        n += 1;
        at = next(at);
    }
    n
}

/// How many entries wait in `list`.
///
/// # Safety
/// On the title's streaming thread, inside its call that works on the lists.
unsafe fn waiting(base: usize, list: u8) -> u64 {
    // SAFETY: the caller's; the title's own walk of the same list does the same reads.
    unsafe {
        let table = ((base + ENTRIES) as *const usize).read_volatile();
        if table == 0 {
            return 0;
        }
        let first = ((base + LISTS + usize::from(list) * 4) as *const u16).read_volatile();
        chain(first, |n| ((table + (usize::from(n) - 1) * 16 + 2) as *const u16).read_volatile())
    }
}

/// The job's limits for the time of one call.
struct Wider(*mut [u32; 3]);
impl Wider {
    /// # Safety
    /// As [`waiting`]: the limits' one reader runs inside the same call.
    unsafe fn new(base: usize) -> Option<Self> {
        let at = (base + LIMITS) as *mut [u32; 3];
        // SAFETY: the caller's. (While it loads the title has set them out of the way itself.)
        unsafe {
            (at.read_volatile() == IN_PLAY).then(|| {
                at.write_volatile(IN_PLAY.map(|n| n * MORE));
                Self(at)
            })
        }
    }
}
impl Drop for Wider {
    fn drop(&mut self) {
        // SAFETY: as in [`Wider::new`].
        unsafe { self.0.write_volatile(IN_PLAY) };
    }
}

unsafe extern "C" fn fill(count: *mut i32, job: *mut u8, list: u8, urgent: u8) -> u64 {
    static FRAME: AtomicU64 = AtomicU64::new(0);
    let base = BASE.load(Relaxed);
    if list == LOWER {
        let frame = FRAME.fetch_add(1, Relaxed);
        let hold = crate::lmb::on(crate::lmb::Part::Hold)
            && larp_gpu::pager_pool().is_some_and(|[used, budget]| left_alone(used, budget, frame));
        DONE[if hold { 4 } else { 5 }].fetch_add(1, Relaxed);
        if hold {
            // SAFETY: the caller's count, which the title's function sets first.
            unsafe { *count = 0 };
            return 1;
        }
    }
    let counted = list < LOWER && larp_gpu::sixty::cut_asked(larp_gpu::sixty::CUT_LMB);
    // SAFETY: inside the title's call on its lists.
    let before = if counted { unsafe { waiting(base, list) } } else { 0 };
    // SAFETY: the title's function with its own arguments; the count it wrote.
    unsafe {
        let _wider = if list < LOWER && crate::lmb::on(crate::lmb::Part::Wide) { Wider::new(base) } else { None };
        let own = std::mem::transmute::<usize, unsafe extern "C" fn(*mut i32, *mut u8, u8, u8) -> u64>(OWN.load(Relaxed));
        let all = own(count, job, list, urgent);
        let done = (*count).max(0) as u64;
        if let Some(d) = DONE.get(usize::from(list)).filter(|_| list < 4) {
            d.fetch_add(done, Relaxed);
            if let Some(which) = [Some(crate::steps::NEW), Some(crate::steps::RAISED), None, Some(crate::steps::GONE)][usize::from(list)] {
                crate::steps::add(which, done);
            }
        }
        if counted {
            let list = usize::from(list);
            WAIT[list * 2].fetch_add(before, Relaxed);
            WAIT[list * 2 + 1].fetch_add(before.saturating_sub(done), Relaxed);
            if list == 0 {
                WAIT[4].fetch_add(1, Relaxed);
                let read = |at: usize, i: usize| ((base + at + i * 8) as *const i64).read_volatile();
                let over = |i: usize| read(CATEGORY_USED, i) > read(CATEGORY_BUDGETS, i);
                WAIT[5].fetch_add(u64::from(over(0)), Relaxed);
                WAIT[6].fetch_add(u64::from((0..10).any(over)), Relaxed);
            }
        }
        all
    }
}

/// The room one job may count on.
fn job_room(free: i64) -> i64 {
    free.clamp(0, 0x7FFF << 16)
}

unsafe extern "C" fn job(free: i64) -> usize {
    // SAFETY: the title's function with its one argument, less room at most.
    unsafe { std::mem::transmute::<usize, unsafe extern "C" fn(i64) -> usize>(JOB_OWN.load(Relaxed))(job_room(free)) }
}

/// The level the title's rule leaves of `level` while driving fast: none for the unimportant, else one or two.
fn fast_cap(level: u8, important: bool, one: bool) -> u8 {
    match (important, one) {
        (false, _) => 0,
        (true, true) => 1,
        (true, false) => level.min(2),
    }
}

/// In place of FUN_144fcab50.
unsafe extern "C" fn cap(level: u32, now: u8, asker: *const u8) -> u32 {
    let base = BASE.load(Relaxed);
    let wanted = level as u8;
    // SAFETY: the title's data as its own function reads it.
    unsafe {
        let float = |at: usize| ((base + at) as *const f32).read_volatile();
        let byte = |at: usize| ((base + at) as *const u8).read_volatile();
        if wanted <= now || byte(DRIVING) != 1 || float(SPEED) < float(THRESHOLD) {
            return level;
        }
        let important = !asker.is_null() && (asker.add(200) as *const f32).read_unaligned() >= float(IMPORTANT);
        let own = fast_cap(wanted, important, byte(ONE_LEVEL) != 0);
        WAIT[7].fetch_add(u64::from(own < wanted), Relaxed);
        if crate::lmb::on(crate::lmb::Part::Wide) { level } else { level & !0xFF | u32::from(own) }
    }
}

/// The bytes of streamed textures' levels, all categories, as the title counts them.
pub(crate) fn levels() -> u64 {
    let base = BASE.load(Relaxed);
    // SAFETY: the title's ten counters, aligned, in its image.
    let read = |i: usize| unsafe { ((base + CATEGORY_USED + i * 8) as *const i64).read_volatile() };
    if base == 0 { 0 } else { (0..10).map(|i| read(i).max(0) as u64).sum() }
}

/// What the streamer did since the last line.
pub(crate) fn said() -> String {
    let [new, raised, lowered, gone, held, open] = std::array::from_fn(|i| DONE[i].swap(0, Relaxed));
    let [new_wait, new_left, up_wait, up_left, frames, first, any, fast] =
        std::array::from_fn(|i| WAIT[i].swap(0, Relaxed));
    let each = |n: u64| n as f64 / frames.max(1) as f64;
    let base = BASE.load(Relaxed);
    // SAFETY: the title's counters, aligned, in its image.
    let mb = |at: usize, i: usize| if base == 0 { 0 } else { unsafe { ((base + at + i * 8) as *const i64).read_volatile() >> 20 } };
    let categories =
        (0..10).map(|i| format!("{}/{}", mb(CATEGORY_USED, i), mb(CATEGORY_BUDGETS, i))).collect::<Vec<_>>().join(",");
    format!(
        " tex_new={new} tex_raised={raised} tex_lowered={lowered} tex_gone={gone} tex_held_frames={held} \
         tex_open_frames={open} new_wait={:.1} new_left={:.1} raise_wait={:.1} raise_left={:.1} \
         categories_mb={categories} first_over={first} any_over={any} fast_cut={fast}",
        each(new_wait),
        each(new_left),
        each(up_wait),
        each(up_left),
    )
}

/// # Safety
/// `base` is the mapped image of the build whose places these are, and no
/// title code runs yet.
pub(crate) unsafe fn install(base: usize) {
    BASE.store(base, Relaxed);
    // SAFETY: the caller's; whole instructions without a relative operand, compared by `detour`; the function's signature.
    if let Err(e) = unsafe { larp_loader::detour(base + FILL, &FILL_BEGINS, &[], fill as *const () as usize, &OWN) } {
        tracing::warn!("the streamed textures' levels stay as the title has them: {e}");
    }
    // SAFETY: as above.
    if let Err(e) = unsafe { larp_loader::detour(base + JOB, &JOB_BEGINS, &[], job as *const () as usize, &JOB_OWN) } {
        tracing::warn!("the streamed textures' jobs count on all of the pool's room: {e}");
    }
    // SAFETY: the caller's; `cap` does all the function did.
    if let Err(e) = unsafe { larp_loader::replace(base + FAST, &FAST_BEGINS, cap as *const () as usize) } {
        tracing::warn!("streamed textures stay coarser while driving fast: {e}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lmb_textures_keep_their_levels_only_with_room() {
        assert!((0..8).all(|f| left_alone(4_791, 6_539, f)));
        // Short of room: one frame in eight; out of it: each.
        assert_eq!((0..8).filter(|&f| !left_alone(5_800, 6_539, f)).count(), 1);
        assert!((0..8).all(|f| !left_alone(6_400, 6_539, f)));
        assert!(!left_alone(0, 0, 1));
    }

    #[test]
    fn lmb_one_job_stays_under_two_gigabytes() {
        assert_eq!(job_room(3 << 20), 3 << 20);
        assert!(((job_room(16 << 30) >> 16) << 16) < 1 << 31);
        assert_eq!(job_room(-1), 0);
    }

    #[test]
    fn lmb_a_list_is_walked_to_its_end() {
        assert_eq!(chain(0, |_| unreachable!()), 0);
        assert_eq!(chain(3, |n| [0, 0, 1, 2][usize::from(n)]), 3);
        // A ring ends too.
        assert_eq!(chain(1, |_| 1), u64::from(u16::MAX));
    }

    #[test]
    fn lmb_the_titles_rule_at_speed_is_kept_where_the_part_is_off() {
        assert_eq!([fast_cap(3, false, false), fast_cap(3, true, false), fast_cap(1, true, false), fast_cap(3, true, true)], [0, 2, 1, 1]);
    }
}
