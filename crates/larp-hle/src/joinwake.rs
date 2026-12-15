//! CGBJ C3DROPIT: the cut `join`: when the title's main thread enters a
//! task-graph join whose graph is not done, sleeping job workers are woken
//! for the work queued. From DropItLikeItsHot's `LARP_JOIN_WAKE=1`
//! (github.com/RicerBoy/DropItLikeItsHot, `crates/larp-hle/src/joinwake.rs`),
//! after LarpCeption (github.com/larpalpatin/LarpCeption, commit 274567a) and
//! GimzzyLarp V4, GPL-3.0-or-later. `docs/topics/dropit-ports.md`.
//!
//! The join is `FUN_145098940(graph)`: it waits while the graph's count
//! (+0x48) is not 0. The title wakes workers by a job's size
//! (`FUN_144da4200`), so a job queued for a worker already signalled waits
//! until Windows runs that worker. With the cut the main thread wakes, before
//! it waits, as many workers of pools 0 and 1 as have work queued (and of the
//! pool behind pool 0 for what is over its size), by the title's own
//! `FUN_144da4240`. Only the main thread does, known by its world join (the
//! call at title+0x67b774).
//!
//! The two hooks go in only when the run asks for the cut in some pass; in
//! its passes without the cut they count, and wake nothing.

use std::cell::Cell;
use std::sync::atomic::{AtomicU32, AtomicU64, AtomicUsize, Ordering::Relaxed};
use std::time::Instant;

use larp_gpu::sixty::{CUT_JOIN, cut, cut_asked};
use larp_gpu::threadset::{Held, each_step};
use larp_loader::callhook::{self, Regs};

/// The build whose places these are (its BLAKE3).
const BUILD: &str = "b99f876b74d4a77f03af5f878223b27bd647b5c35a79d5decd9f716504239e93";

/// The join's entry (`push rsi; sub rsp, 20h`), and its end once it has
/// waited (`mov dword [rcx+48h], 0`, then `jmp` back to its start).
const JOIN: usize = 0x0509_8940;
const JOIN_BYTES: [u8; 5] = [0x56, 0x48, 0x83, 0xEC, 0x20];
const END: usize = 0x0509_8990;
const END_BYTES: [u8; 9] = [0xC7, 0x41, 0x48, 0x00, 0x00, 0x00, 0x00, 0xEB, 0xB3];
/// Of `END_BYTES`, the instruction the hook moves.
const END_MOVED: usize = 7;
/// What the fields read below are read from: `Job_CreatePoolN` (a pool's
/// place by its number), `Job_PoolPop` and the two of its queues, the wake by
/// a job's size, and the wake this calls, each by its first bytes.
const CREATE_POOL: usize = 0x0582_CAB0;
const CREATE_POOL_BYTES: [u8; 21] = [
    0x89, 0xC8, 0x49, 0x89, 0xD0, 0x89, 0xCA, 0x48, 0x8D, 0x0D, 0x42, 0x32, 0x99, 0x01, 0x48, 0xC1, 0xE0, 0x06, 0x48,
    0x01, 0xC1,
];
const POOL_POP: usize = 0x04D9_D9F0;
const POOL_POP_BYTES: [u8; 33] = [
    0x56, 0x57, 0x53, 0x48, 0x83, 0xEC, 0x20, 0x48, 0x63, 0x79, 0x18, 0x48, 0x85, 0xFF, 0x78, 0x44, 0x48, 0x69, 0xDF,
    0x08, 0x60, 0x00, 0x00, 0x48, 0x89, 0xCE, 0x48, 0xFF, 0xC7, 0x48, 0x8B, 0x4E, 0x08,
];
const QUEUE_EMPTY: usize = 0x04D9_DA50;
const QUEUE_EMPTY_BYTES: [u8; 11] = [0x8B, 0x01, 0x8B, 0x49, 0x04, 0x39, 0xC8, 0x0F, 0x94, 0xC0, 0xC3];
const QUEUE_POP: usize = 0x04D9_DA60;
const QUEUE_POP_BYTES: [u8; 15] = [0x8B, 0x41, 0x04, 0x41, 0x89, 0xC0, 0x89, 0xC2, 0x41, 0x81, 0xE0, 0xFF, 0x07, 0x00, 0x00];
const SIGNAL: usize = 0x04DA_4200;
const SIGNAL_BYTES: [u8; 60] = [
    0x56, 0x57, 0x48, 0x83, 0xEC, 0x28, 0x89, 0xD6, 0x48, 0x89, 0xCF, 0x83, 0xC6, 0x0F, 0xC1, 0xEE, 0x04, 0x89, 0xF2,
    0xE8, 0x28, 0x00, 0x00, 0x00, 0x2B, 0x77, 0x14, 0x85, 0xF6, 0x7E, 0x09, 0x48, 0x8B, 0x4F, 0x28, 0x48, 0x85, 0xC9,
    0x75, 0x07, 0x48, 0x83, 0xC4, 0x28, 0x5F, 0x5E, 0xC3, 0x89, 0xF2, 0x48, 0x83, 0xC4, 0x28, 0x5F, 0x5E, 0xE9, 0x04,
    0x00, 0x00, 0x00,
];
const WAKE: usize = 0x04DA_4240;
const WAKE_BYTES: [u8; 64] = [
    0x41, 0x56, 0x56, 0x57, 0x55, 0x53, 0x48, 0x83, 0xEC, 0x20, 0x8B, 0x71, 0x14, 0x48, 0x85, 0xF6, 0x74, 0x79, 0x48,
    0x8B, 0x01, 0x39, 0xF2, 0x49, 0x89, 0xF0, 0x0F, 0x4D, 0xD6, 0x49, 0xC1, 0xE0, 0x06, 0x45, 0x31, 0xC9, 0x66, 0x66,
    0x66, 0x2E, 0x0F, 0x1F, 0x84, 0x00, 0x00, 0x00, 0x00, 0x00, 0x46, 0x8B, 0x54, 0x08, 0x10, 0x49, 0x83, 0xC1, 0x40,
    0x44, 0x29, 0xD2, 0x4D, 0x39, 0xC8, 0x75,
];
/// The four pools' objects, 0x40 bytes each.
const POOLS: usize = 0x071B_FD00;
const POOL: usize = 0x40;
/// Where the world join returns to: only the main thread makes it.
const WORLD_JOIN: usize = 0x0067_B779;

/// The image's base; 0: the hooks are not placed.
static BASE: AtomicUsize = AtomicUsize::new(0);
/// The main thread's id, once it has made its world join.
static MAIN: AtomicU32 = AtomicU32::new(0);
/// A join of this long is counted as long (us).
const LONG_US: u64 = 12_000;

/// Since the last line (all but the joins and their ends, since the start).
struct Counts {
    joins: AtomicU64,
    ended: AtomicU64,
    /// Entered while the last one had no end seen (its graph was done
    /// between our look and the title's).
    without_end: AtomicU64,
    /// Joins with work queued in pool 0 or 1; of them with a worker asleep.
    queued: AtomicU64,
    could_help: AtomicU64,
    /// Workers to wake (counted with the cut off too), by pool 0, 1, behind.
    asleep: [AtomicU64; 3],
    /// Wakes made.
    wakes: AtomicU64,
    us: AtomicU64,
    longest: AtomicU64,
    /// Long joins, without and with a wake.
    long: [AtomicU64; 2],
    /// Pools whose fields were not as they should be.
    bad: AtomicU64,
}

static C: Counts = Counts {
    joins: AtomicU64::new(0),
    ended: AtomicU64::new(0),
    without_end: AtomicU64::new(0),
    queued: AtomicU64::new(0),
    could_help: AtomicU64::new(0),
    asleep: [const { AtomicU64::new(0) }; 3],
    wakes: AtomicU64::new(0),
    us: AtomicU64::new(0),
    longest: AtomicU64::new(0),
    long: [const { AtomicU64::new(0) }; 2],
    bad: AtomicU64::new(0),
};

thread_local! {
    /// The join this thread is in: its graph, when it began, whether it woke.
    static OPEN: Cell<Option<(u64, Instant, bool)>> = const { Cell::new(None) };
}

/// A pool: its workers, those running or signalled, the jobs queued.
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
struct Pool {
    workers: u32,
    busy: u32,
    queued: u32,
}

/// The jobs in queues whose push and pop counts are `cursors` (one read while
/// it changes may look as if it held more than its 2048 places: not counted).
fn jobs(cursors: impl Iterator<Item = (u32, u32)>) -> u32 {
    cursors.map(|(push, pop)| push.wrapping_sub(pop)).filter(|&n| n <= 2048).sum()
}

fn pool_at(i: usize) -> usize {
    BASE.load(Relaxed) + POOLS + i * POOL
}

/// Pool `i` as it is; `None` before it is made or where it is not as it
/// should be.
fn pool(i: usize) -> Option<Pool> {
    let at = pool_at(i);
    // SAFETY: the pool's object in the image's data (`install` compared the
    // title's code that reads it so), and its arrays, made once and kept:
    // the workers at +0 (0x40 bytes each, busy at +0x10), the queues at +8
    // (0x6008 bytes each, the push and pop counts first), its number at
    // +0x10, its workers' count at +0x14, its last queue at +0x18.
    unsafe {
        let workers = (at as *const usize).read_volatile();
        let queues = ((at + 8) as *const usize).read_volatile();
        if workers == 0 || queues == 0 {
            return None;
        }
        let number = ((at + 0x10) as *const u32).read_volatile();
        let count = ((at + 0x14) as *const u32).read_volatile();
        let last = ((at + 0x18) as *const i32).read_volatile();
        if number as usize != i || !(1..=64).contains(&count) || !(0..16).contains(&last) {
            C.bad.fetch_add(1, Relaxed);
            return None;
        }
        let busy = (0..count as usize).map(|k| ((workers + k * 0x40 + 0x10) as *const u32).read_volatile().min(1)).sum();
        let queued = jobs((0..=last as usize).map(|l| {
            let queue = (queues + l * 0x6008) as *const u32;
            (queue.read_volatile(), queue.add(1).read_volatile())
        }));
        Some(Pool { workers: count, busy, queued })
    }
}

/// How many of `p`'s workers to have awake for `jobs` (what the title's wake
/// is given), and how many of them sleep now.
fn ask(p: Pool, jobs: u32) -> (u32, u32) {
    let awake = (p.busy + jobs).min(p.workers);
    (awake, awake.saturating_sub(p.busy))
}

/// The wakes a join makes, by pool: (its number, workers to have awake,
/// those asleep of them): pools 0 and 1 for their own jobs, and the pool
/// behind pool 0 (`behind`, its number and state) for the jobs over pool 0's
/// size.
fn plan(pools: [Option<Pool>; 2], behind: Option<(usize, Pool)>) -> [Option<(usize, u32, u32)>; 3] {
    let mut out = [None; 3];
    for (i, p) in pools.iter().enumerate() {
        if let Some(p) = p {
            let (awake, asleep) = ask(*p, p.queued);
            out[i] = (asleep > 0).then_some((i, awake, asleep));
        }
    }
    if let (Some(p), Some((k, q))) = (pools[0], behind) {
        let over = (p.busy + p.queued).saturating_sub(p.workers);
        let (awake, asleep) = ask(q, over);
        if asleep > 0 && k != 0 {
            // (Pool 1 behind pool 0, asked for its own jobs too: the more of the two.)
            if let Some(own) = out[1].as_mut().filter(|own| own.0 == k) {
                if awake > own.1 {
                    (own.1, own.2) = (awake, asleep);
                }
            } else {
                out[2] = Some((k, awake, asleep));
            }
        }
    }
    out
}

/// Before the join.
unsafe extern "C" fn entered(regs: *mut Regs) {
    // SAFETY: the thunk's saved registers: the graph, and where it returns to.
    let (graph, back) = unsafe { ((*regs).rcx, (*regs).ret as usize) };
    if graph == 0 {
        return;
    }
    // SAFETY: the graph: its count at +0x48, its nodes' number at +0xb0.
    let (count, nodes) =
        unsafe { (((graph + 0x48) as *const u32).read_volatile(), ((graph + 0xB0) as *const u32).read_volatile()) };
    let main = MAIN.load(Relaxed);
    // SAFETY: no arguments.
    let me = unsafe { windows_sys::Win32::System::Threading::GetCurrentThreadId() };
    if main == 0 && back == BASE.load(Relaxed) + WORLD_JOIN {
        MAIN.store(me, Relaxed);
    } else if main != me {
        return;
    }
    if count == 0 || nodes == 0 {
        return;
    }
    // (Before the wakes: what they cost the main thread is the join's time too.)
    let began = Instant::now();
    C.joins.fetch_add(1, Relaxed);
    let pools = [pool(0), pool(1)];
    if pools.iter().flatten().any(|p| p.queued > 0) {
        C.queued.fetch_add(1, Relaxed);
    }
    // SAFETY: pool 0's link to the pool behind it, +0x28 of its object.
    let link = unsafe { ((pool_at(0) + 0x28) as *const usize).read_volatile() };
    let behind = (1..4).find(|&k| pool_at(k) == link).and_then(|k| Some((k, pool(k)?)));
    let plan = plan(pools, behind);
    let wake = cut(CUT_JOIN);
    let mut woke = false;
    for (i, &(k, awake, asleep)) in plan.iter().enumerate().filter_map(|(i, p)| Some((i, p.as_ref()?))) {
        C.asleep[i].fetch_add(u64::from(asleep), Relaxed);
        if wake {
            // SAFETY: the title's own wake (its bytes were compared) on a
            // pool just found whole.
            unsafe {
                let title_wake: extern "system" fn(usize, u32) = std::mem::transmute(BASE.load(Relaxed) + WAKE);
                title_wake(pool_at(k), awake);
            }
            C.wakes.fetch_add(1, Relaxed);
            woke = true;
        }
    }
    if plan.iter().any(Option::is_some) {
        C.could_help.fetch_add(1, Relaxed);
    }
    if OPEN.try_with(|o| o.replace(Some((graph, began, woke)))).is_ok_and(|o| o.is_some()) {
        C.without_end.fetch_add(1, Relaxed);
    }
}

/// The join has waited: [`ended`] on an aligned stack. `callhook`'s thunk
/// aligns its call for a hook at a function's entry, where the return address
/// is on the stack (8 over 16); [`END`] is inside the join after its `push`
/// and `sub rsp, 20h` (a multiple of 16), so this is entered 8 bytes off.
#[unsafe(naked)]
unsafe extern "C" fn waited(_regs: *mut Regs) {
    core::arch::naked_asm!(
        "push rbp",
        "mov rbp, rsp",
        "sub rsp, 32",
        "and rsp, -16",
        "call {ended}",
        "mov rsp, rbp",
        "pop rbp",
        "ret",
        ended = sym ended,
    )
}

/// Whether this thread's stack is where compiled code takes it to be: a
/// multiple of 16 in a function's body.
#[inline(always)]
fn stack_aligned() -> bool {
    let rsp: usize;
    // SAFETY: reads the stack pointer.
    unsafe { std::arch::asm!("mov {}, rsp", out(reg) rsp, options(nomem, preserves_flags)) };
    rsp.is_multiple_of(16)
}

unsafe extern "C" fn ended(regs: *mut Regs) {
    debug_assert!(stack_aligned());
    // SAFETY: the thunk's saved registers: the graph.
    let graph = unsafe { (*regs).rcx };
    let Ok(Some((open, began, woke))) = OPEN.try_with(Cell::get) else { return };
    if open != graph {
        return;
    }
    let _ = OPEN.try_with(|o| o.set(None));
    let us = began.elapsed().as_micros() as u64;
    C.ended.fetch_add(1, Relaxed);
    C.us.fetch_add(us, Relaxed);
    C.longest.fetch_max(us, Relaxed);
    if us >= LONG_US {
        C.long[usize::from(woke)].fetch_add(1, Relaxed);
    }
}

fn line() {
    static HELD: Held = Held::new();
    static BEFORE: [AtomicU64; 2] = [const { AtomicU64::new(0) }; 2];
    let on = HELD.over(CUT_JOIN);
    let take = |a: &AtomicU64| a.swap(0, Relaxed);
    // (The ends first: a join under way has none yet.)
    let done = C.ended.load(Relaxed) + C.without_end.load(Relaxed);
    let joins = C.joins.load(Relaxed);
    let ended = C.ended.load(Relaxed);
    let new = [joins - BEFORE[0].swap(joins, Relaxed), ended - BEFORE[1].swap(ended, Relaxed)];
    let bad = take(&C.bad);
    tracing::info!(
        target: "larp_hle::dropit",
        "c3dropit join: on={on} joins={} queued={} could_help={} asleep0={} asleep1={} asleep_behind={} wakes={} \
         mean_us={} longest_us={} over12ms_woke={} over12ms_not={} main={} bad={bad} check={}",
        new[0],
        take(&C.queued),
        take(&C.could_help),
        take(&C.asleep[0]),
        take(&C.asleep[1]),
        take(&C.asleep[2]),
        take(&C.wakes),
        take(&C.us) / new[1].max(1),
        take(&C.longest),
        take(&C.long[1]),
        take(&C.long[0]),
        MAIN.load(Relaxed),
        // Every join has ended or is the one under way.
        if bad == 0 && joins >= done && joins - done <= 2 { "ok" } else { "off" },
    );
}

/// Places the two hooks, if the run asks for the cut in some pass.
///
/// # Safety
/// `base` is the mapped title image, and no title code runs yet.
pub unsafe fn install(blake3_hex: &str, base: usize) {
    if !cut_asked(CUT_JOIN) {
        return;
    }
    let places: [(usize, &[u8]); 8] = [
        (JOIN, &JOIN_BYTES),
        (END, &END_BYTES),
        (CREATE_POOL, &CREATE_POOL_BYTES),
        (POOL_POP, &POOL_POP_BYTES),
        (QUEUE_EMPTY, &QUEUE_EMPTY_BYTES),
        (QUEUE_POP, &QUEUE_POP_BYTES),
        (SIGNAL, &SIGNAL_BYTES),
        (WAKE, &WAKE_BYTES),
    ];
    let other = if blake3_hex.eq_ignore_ascii_case(BUILD) {
        // SAFETY: code of this very image, by its hash.
        places.iter().find(|(at, want)| (unsafe { std::slice::from_raw_parts((base + at) as *const u8, want.len()) }) != *want)
    } else {
        Some(&places[0])
    };
    if let Some((at, _)) = other {
        tracing::warn!("joins wake the job workers (the cut `join`): title+{at:#x} is not the build's that is known; nothing placed");
        return;
    }
    BASE.store(base, Relaxed);
    // SAFETY: whole instructions compared above, which no branch enters but
    // at their first; no title code runs yet. The end first: alone it finds
    // no join open and does nothing.
    let placed = unsafe {
        callhook::hook_entry(base + END, &END_BYTES[..END_MOVED], waited)
            .and_then(|()| callhook::hook_entry(base + JOIN, &JOIN_BYTES, entered))
    };
    match placed {
        Ok(()) => {
            each_step(line);
            tracing::info!("joins wake the job workers (the cut `join`): the join at title+{JOIN:#x} is hooked");
        }
        Err(e) => tracing::warn!("joins wake the job workers (the cut `join`): {e}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(workers: u32, busy: u32, queued: u32) -> Pool {
        Pool { workers, busy, queued }
    }

    /// Calls `f(regs)` with the stack `off` bytes from where a call has it:
    /// 0 as at a function's entry, 8 as the thunk does at [`END`].
    #[unsafe(naked)]
    unsafe extern "C" fn call_off(_f: unsafe extern "C" fn(*mut Regs), _regs: *mut Regs, _off: usize) {
        core::arch::naked_asm!(
            "push rbp",
            "mov rbp, rsp",
            "sub rsp, 48",
            "sub rsp, r8",
            "mov rax, rcx",
            "mov rcx, rdx",
            "call rax",
            "mov rsp, rbp",
            "pop rbp",
            "ret",
        )
    }

    /// The join's end runs aligned from either stack (`ended` asserts it in
    /// this build), and closes the join.
    #[test]
    fn the_end_runs_on_an_aligned_stack() {
        thread_local!(static SEEN: Cell<Option<bool>> = const { Cell::new(None) });
        unsafe extern "C" fn look(_regs: *mut Regs) {
            SEEN.set(Some(stack_aligned()));
        }
        let mut regs = Regs { r11: 0, r10: 0, r9: 0, r8: 0, rdx: 0, rcx: 0x1234, rax: 0, flags: 0, ret: 0 };
        for (off, aligned) in [(0, true), (8, false)] {
            // SAFETY: both take the registers only; 48 and 0 or 8 bytes leave the shadow space.
            unsafe { call_off(look, &mut regs, off) };
            assert_eq!(SEEN.take(), Some(aligned), "{off} bytes off");
            OPEN.set(Some((0x1234, Instant::now(), false)));
            // SAFETY: as above.
            unsafe { call_off(waited, &mut regs, off) };
            assert!(OPEN.get().is_none(), "{off} bytes off");
        }
    }

    #[test]
    fn jobs_are_pushes_less_pops() {
        assert_eq!(jobs([(5, 2), (7, 7)].into_iter()), 3);
        // The counts wrap; one torn in reading is left out.
        assert_eq!(jobs([(1, u32::MAX), (2, 3)].into_iter()), 2);
    }

    #[test]
    fn as_many_workers_are_woken_as_have_jobs() {
        // Two jobs, one worker busy of seven: three awake, two of them asleep now.
        assert_eq!(plan([Some(p(7, 1, 2)), None], None), [Some((0, 3, 2)), None, None]);
        // Nothing queued, or nobody asleep: no wake.
        assert_eq!(plan([Some(p(7, 1, 0)), Some(p(4, 4, 9))], None), [None; 3]);
        // Never more than the pool has.
        assert_eq!(plan([None, Some(p(4, 0, 90))], None), [None, Some((1, 4, 4)), None]);
    }

    #[test]
    fn jobs_over_pool_0_wake_the_pool_behind_it() {
        // Pool 3 behind, for the two jobs too many.
        assert_eq!(plan([Some(p(4, 3, 3)), None], Some((3, p(6, 1, 0)))), [Some((0, 4, 1)), None, Some((3, 3, 2))]);
        // Pool 1 behind with jobs of its own: one wake, for the more.
        let one = p(6, 0, 1);
        assert_eq!(plan([Some(p(4, 4, 3)), Some(one)], Some((1, one))), [None, Some((1, 3, 3)), None]);
        let many = p(6, 0, 5);
        assert_eq!(plan([Some(p(4, 4, 3)), Some(many)], Some((1, many))), [None, Some((1, 5, 5)), None]);
        // Pool 0 not full: nothing for the pool behind.
        assert_eq!(plan([Some(p(8, 2, 3)), None], Some((3, p(6, 0, 0)))), [Some((0, 5, 3)), None, None]);
    }
}
