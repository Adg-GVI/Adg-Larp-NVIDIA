// C3V9. SPDX-License-Identifier: GPL-3.0-or-later
//! What the ports of vodka 0.9's speedups did, counted and told every five seconds (`crate::sixty::CUTS_V9`,
//! docs/topics/v9-ports.md): one line for each cut the run asks for in any pass, `c3v9 <cut>: cut=... check=...`,
//! and `surplus` beside any other.
//!
//! A thread counts in a shard of its own ([`Shard`]), so that the counters put no line of memory under every
//! recording thread, which is what several of these ports take away.

use std::cell::Cell;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering::Relaxed};
use std::time::Duration;

use crate::pager::{WARM_FULL, WARM_MOST};
use crate::sixty::*;
use crate::threadset::{Held, each_step};

/// What is counted.
#[derive(Clone, Copy)]
#[repr(usize)]
pub enum N {
    /// `clwb`: loops left out, their bytes.
    Clwb,
    ClwbBytes,
    /// `pieces`: copies that go up, read where they lie, faulted there, read through the kernel.
    Pieces,
    PiecesInPlace,
    PiecesFaulted,
    PiecesKernel,
    /// `warm`: blocks kept, handed out again (and the bytes of those that needed no commit), given back.
    WarmKept,
    WarmTaken,
    WarmTakenBytes,
    WarmTrimmed,
    /// The system's commits and decommits of the arena, and the nanoseconds in both.
    Commits,
    Decommits,
    ArenaNs,
    /// `once`: lists built, the entries found in them.
    OnceBuilds,
    OnceEntries,
    /// `depth`: reads of depth textures that stand now, that would with the cut, that are asked at every use.
    DepthStays,
    DepthMight,
    DepthAsked,
    /// `sig`: indirect calls that count no hold, that do.
    IndirectLent,
    IndirectCounted,
    /// `readers`: reads started and done, workers sent back to wait, nanoseconds from the submit to the start.
    Reads,
    ReadsDone,
    ReadsHeld,
    ReadsWaitNs,
    /// `surplus`: chunks made, parked, taken again, gone, freed by who gave them; the nanoseconds of making, of that
    /// freeing and of the release thread's.
    ChunksMade,
    ChunksParked,
    ChunksTaken,
    ChunksGone,
    ChunksFreed,
    ChunkMakeNs,
    ChunkFreeNs,
    ChunkGoneNs,
    /// `crate::descriptor`: reads of a record that met a write, their looks that gave up the processor.
    RecordsAgain,
    RecordsYielded,
}
const KINDS: usize = N::RecordsYielded as usize + 1;

const SHARDS: usize = 256;
/// The shards one thread alone counts in, but for the first ([`add`]); the threads after them share the others.
const ALONE: usize = 240;

#[repr(align(128))]
struct Shard([AtomicU64; KINDS]);
static COUNTS: [Shard; SHARDS] = [const { Shard([const { AtomicU64::new(0) }; KINDS]) }; SHARDS];

/// Adds `n` to what is counted under `kind`.
#[inline]
pub fn add(kind: N, n: u64) {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    thread_local! {
        static MINE: Cell<usize> = const { Cell::new(usize::MAX) };
    }
    // (A thread that ends counts in the first shard: its own number is gone.)
    let mine = MINE
        .try_with(|mine| {
            if mine.get() == usize::MAX {
                let n = NEXT.fetch_add(1, Relaxed);
                mine.set(if n < ALONE { n } else { ALONE + n % (SHARDS - ALONE) });
            }
            mine.get()
        })
        .unwrap_or(0);
    let count = &COUNTS[mine].0[kind as usize];
    if (1..ALONE).contains(&mine) {
        // C3CPU: this thread's alone, so no locked addition (c3cpu13: 1.2 ms a frame of the recording threads at the
        // two that each built table makes).
        count.store(count.load(Relaxed) + n, Relaxed);
    } else {
        count.fetch_add(n, Relaxed);
    }
}

/// Since the run's start.
pub(crate) fn total(kind: N) -> u64 {
    COUNTS.iter().map(|s| s.0[kind as usize].load(Relaxed)).sum()
}

/// Since the line before: one line alone asks for each kind.
fn since(kind: N) -> u64 {
    static BEFORE: [AtomicU64; KINDS] = [const { AtomicU64::new(0) }; KINDS];
    let now = total(kind);
    now - BEFORE[kind as usize].swap(now, Relaxed).min(now)
}

/// The longest single ones since their line before, in nanoseconds.
#[derive(Clone, Copy)]
#[repr(usize)]
pub enum Top {
    Arena,
    ReadWait,
    ChunkMake,
    ChunkFree,
    ChunkGone,
}
static TOPS: [AtomicU64; 5] = [const { AtomicU64::new(0) }; 5];

pub fn top(kind: Top, ns: u64) {
    TOPS[kind as usize].fetch_max(ns, Relaxed);
}

fn top_ms(kind: Top) -> f64 {
    TOPS[kind as usize].swap(0, Relaxed) as f64 / 1e6
}

/// A commit (else a decommit) of the arena's pages by the system took `took`.
pub(crate) fn arena_call(commit: bool, took: Duration) {
    let ns = took.as_nanos() as u64;
    add(if commit { N::Commits } else { N::Decommits }, 1);
    add(N::ArenaNs, ns);
    top(Top::Arena, ns);
}

/// The most storage reads at once with the cut `readers` (`LARP_STORAGE_READERS`): three quarters of the cores, where
/// a core runs two threads, and never under three. The storage's workers are as many as the processor has threads and
/// inflate and unpack at the title's own priority: a burst of reads took every thread from the frame at once (half of
/// c3bvmain1's longest frames lie in the windows with the most storage time).
pub fn readers() -> usize {
    static MOST: OnceLock<usize> = OnceLock::new();
    *MOST.get_or_init(|| {
        let asked = std::env::var("LARP_STORAGE_READERS").ok().and_then(|v| v.trim().parse().ok());
        let threads = std::thread::available_parallelism().map_or(8, |n| n.get());
        asked.filter(|&n: &usize| n > 0).unwrap_or(threads * 3 / 8).max(if asked.is_some() { 1 } else { 3 })
    })
}

/// How many bytes of freed streamed memory may stay committed with `free` bytes of the PC's memory and `commit` bytes
/// of commit left, `was` until now: more again only 1 GB past the step, as what is given back is free memory itself.
fn warm_room(free: u64, commit: u64, was: u64) -> u64 {
    const GB: u64 = 1 << 30;
    let at = |room: u64| match room {
        room if room < 4 * GB => 0,
        room if room < 8 * GB => WARM_FULL / 4,
        _ => WARM_FULL,
    };
    let room = free.min(commit);
    at(room).min(was.max(at(room.saturating_sub(GB))))
}

/// Has the lines written that the run asks for (once: `crate::sixty::cuts_init`).
pub(crate) fn placed() {
    let lines: [(crate::sixty::Cuts, fn()); 8] = [
        (CUT_CLWB, clwb),
        (CUT_PIECES, pieces),
        (CUT_WARM, warm),
        (CUT_ONCE, once),
        (CUT_DEPTH, depth),
        (CUT_SIG, sig),
        (CUT_READERS, reads),
        (CUT_SURPLUS, surplus),
    ];
    // (`surplus` with any of them: whether real play has chunks to turn away is not known.)
    lines.iter().filter(|(cut, _)| cut_asked(if *cut == CUT_SURPLUS { CUTS_V9 } else { *cut })).for_each(|&(_, line)| each_step(line));
    if cut_asked(CUTS_V9) {
        each_step(records);
    }
}

/// `ok`, or the name of the sum that does not hold, for a line whose parts and whole a thread may be between.
fn check(parts: u64, whole: u64, between: u64) -> &'static str {
    if parts.abs_diff(whole) <= between { "ok" } else { "parts" }
}

/// The frames since the line that owns `last` was written.
fn frames(last: &AtomicU64) -> f64 {
    let now = crate::frame::current();
    now.saturating_sub(last.swap(now, Relaxed)).max(1) as f64
}

const MB: f64 = (1 << 20) as f64;

macro_rules! line {
    ($cut:expr, $name:literal, $frames:ident, $form:literal $(, $value:expr)* $(,)?) => {{
        static HELD: Held = Held::new();
        static LAST: AtomicU64 = AtomicU64::new(0);
        let on = HELD.over($cut);
        let $frames = frames(&LAST);
        tracing::info!(target: "larp_gpu::dropit", concat!("c3v9 ", $name, ": cut={} frames={} ", $form), on, $frames $(, $value)*);
    }};
}

fn clwb() {
    line!(CUT_CLWB, "clwb", f, "loops={:.1} mb={:.2} (a frame)", since(N::Clwb) as f64 / f, since(N::ClwbBytes) as f64 / MB / f);
}

fn pieces() {
    let [all, here, faulted, kernel] = [N::Pieces, N::PiecesInPlace, N::PiecesFaulted, N::PiecesKernel].map(since);
    line!(
        CUT_PIECES, "pieces", _f, "copies={} in_place={} faulted={} kernel={} check={}",
        all, here, faulted, kernel, check(here + kernel, all, 64),
    );
}

fn warm() {
    let [free, commit] = crate::poolroom::pc_free();
    let most = warm_room(free, commit, WARM_MOST.load(Relaxed));
    WARM_MOST.store(most, Relaxed);
    let now = crate::pager::warm_now();
    line!(
        CUT_WARM, "warm", f,
        "taken={:.2} taken_mb={:.2} trimmed={:.2} commits={:.2} decommits={:.2} ms={:.3} (a frame) top_ms={:.2} \
         kept_now={} kept_mb={:.0} over_mb={:.1} most_mb={} check={}",
        since(N::WarmTaken) as f64 / f, since(N::WarmTakenBytes) as f64 / MB / f, since(N::WarmTrimmed) as f64 / f,
        since(N::Commits) as f64 / f, since(N::Decommits) as f64 / f, since(N::ArenaNs) as f64 / 1e6 / f,
        top_ms(Top::Arena), now.blocks, now.bytes as f64 / MB, now.over as f64 / MB, most >> 20,
        if now.bytes != now.counted { "bytes" } else { check(now.taken + now.trimmed + now.blocks, now.kept, 0) },
    );
}

fn once() {
    line!(
        CUT_ONCE, "once", f, "builds={:.0} entries={:.0} (a frame)",
        since(N::OnceBuilds) as f64 / f, since(N::OnceEntries) as f64 / f,
    );
}

fn depth() {
    line!(
        CUT_DEPTH, "depth", f, "stays={:.1} would={:.1} asked={:.1} (looks a frame)",
        since(N::DepthStays) as f64 / f, since(N::DepthMight) as f64 / f, since(N::DepthAsked) as f64 / f,
    );
}

fn sig() {
    line!(
        CUT_SIG, "sig", f, "lent={:.0} counted={:.0} (calls a frame)",
        since(N::IndirectLent) as f64 / f, since(N::IndirectCounted) as f64 / f,
    );
}

/// Storage reads that run now, and the most at once since the line before when one started (`larp_hle` `dstorage`):
/// without the cut and with it, as a window begins with the reads of the one before.
static READING: [AtomicU64; 3] = [const { AtomicU64::new(0) }; 3];

/// A storage read starts that was submitted `waited` ago; `running` with it.
pub fn read_starts(waited: Duration, running: usize) {
    let ns = waited.as_nanos() as u64;
    add(N::Reads, 1);
    add(N::ReadsWaitNs, ns);
    top(Top::ReadWait, ns);
    READING[0].store(running as u64, Relaxed);
    READING[1 + usize::from(cut(CUT_READERS))].fetch_max(running as u64, Relaxed);
}

/// A storage read is done; `running` without it.
pub fn read_ends(running: usize) {
    add(N::ReadsDone, 1);
    READING[0].store(running as u64, Relaxed);
}

fn reads() {
    let (started, waited) = (since(N::Reads), since(N::ReadsWaitNs));
    let [all, done] = [N::Reads, N::ReadsDone].map(total);
    let running = READING[0].load(Relaxed);
    let most = [1, 2].map(|state: usize| READING[state].swap(0, Relaxed));
    line!(
        CUT_READERS, "readers", _f,
        "most={} reads={} at_once={} held_back={} wait_ms={:.2} wait_top_ms={:.1} check={}",
        readers(), started, most[usize::from(cut(CUT_READERS))], since(N::ReadsHeld), waited as f64 / 1e6 / started.max(1) as f64,
        top_ms(Top::ReadWait), check(done + running, all, 32),
    );
}

/// (No cut: `LARP_RECORD_GROUPS`, one answer for the run.)
fn records() {
    static LAST: AtomicU64 = AtomicU64::new(0);
    let f = frames(&LAST);
    tracing::info!(
        target: "larp_gpu::dropit",
        "c3v9 records: groups={} frames={f} again={:.1} yielded={:.2} (a frame)",
        u8::from(crate::descriptor::grouped()),
        since(N::RecordsAgain) as f64 / f,
        since(N::RecordsYielded) as f64 / f,
    );
}

fn surplus() {
    let [made, freed] = [N::ChunksMade, N::ChunksFreed].map(since);
    let (parked_now, parked_bytes) = crate::host::surplus::now();
    let [parked, taken, gone] = [N::ChunksParked, N::ChunksTaken, N::ChunksGone].map(total);
    line!(
        CUT_SURPLUS, "surplus", f,
        "made={:.2} make_ms={:.3} freed={:.2} free_ms={:.3} taken={:.2} (a frame) make_top_ms={:.2} free_top_ms={:.2} \
         gone_ms={:.3} gone_top_ms={:.2} parked_now={} parked_mb={:.0} check={}",
        made as f64 / f, since(N::ChunkMakeNs) as f64 / 1e6 / f, freed as f64 / f, since(N::ChunkFreeNs) as f64 / 1e6 / f,
        since(N::ChunksTaken) as f64 / f, top_ms(Top::ChunkMake), top_ms(Top::ChunkFree),
        since(N::ChunkGoneNs) as f64 / 1e6 / f, top_ms(Top::ChunkGone), parked_now, parked_bytes as f64 / MB, check(taken + gone + parked_now, parked, 32),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn c3v9_counts_of_many_threads_add_up() {
        let before = total(N::ChunksGone);
        std::thread::scope(|s| {
            for _ in 0..80 {
                s.spawn(|| (0..1000).for_each(|_| add(N::ChunksGone, 3)));
            }
        });
        assert_eq!(total(N::ChunksGone) - before, 80 * 1000 * 3);
    }

    #[test]
    fn c3v9_little_free_memory_keeps_no_pages() {
        const GB: u64 = 1 << 30;
        for (free, commit, room) in [
            (3 * GB, 40 * GB, 0),
            (40 * GB, 3 * GB, 0),
            (5 * GB, 40 * GB, WARM_FULL / 4),
            (40 * GB, 7 * GB, WARM_FULL / 4),
            (8 * GB, 8 * GB, WARM_FULL),
        ] {
            assert_eq!(warm_room(free, commit, WARM_FULL), room, "{free} {commit}");
        }
        // Less at once; more only a gigabyte past the step.
        for (room, was, most) in [
            (4 * GB, 0, 0),
            (5 * GB, 0, WARM_FULL / 4),
            (8 * GB, 0, WARM_FULL / 4),
            (8 * GB, WARM_FULL / 4, WARM_FULL / 4),
            (9 * GB, 0, WARM_FULL),
            (3 * GB, WARM_FULL, 0),
        ] {
            assert_eq!(warm_room(room, 40 * GB, was), most, "{room} {was}");
        }
    }
}
