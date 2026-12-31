//! C3DROPIT: the cut `tex` (`crate::sixty::CUT_TEX`): what it counts, and its line.
//! The parts are ported from forks of larp, all GPL-3.0-or-later, as docs/topics/dropit-ports.md
//! "Third: long frames while the city streams in" lists them: `crate::texearly` (muffincobra),
//! the sizes kept in `crate::texheap` (LarpCeption, from NoxVI), `crate::pipeline`'s limit of workers
//! in play (larping-clanker), `crate::wckeep` (GIMZZY).
//!
//! With the cut on, or in a run that compares it ([`watched`]), one line every 5 s at INFO:
//! `c3dropit tex: key=value ...`, its counts since the line before, its gauges as they stand. The
//! counts add up ([`check`]): `check=ok`, or the sum that does not.

use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::time::{Duration, Instant};

#[cfg(feature = "monitors")]
pub(crate) mod mip_tail;
#[cfg(feature = "monitors")]
pub(crate) mod event_tail;

/// Whether the cut is on now.
#[inline]
pub(crate) fn on() -> bool {
    #[cfg(test)]
    if let Some(on) = tests::ON.get() {
        return on;
    }
    crate::sixty::cut(crate::sixty::CUT_TEX)
}

/// Whether the run names the cut in a pass of its own (`LARP_SIXTY_CUTS=passes:...`), read once.
fn compared() -> bool {
    static NAMED: OnceLock<bool> = OnceLock::new();
    *NAMED.get_or_init(|| std::env::var("LARP_SIXTY_CUTS").is_ok_and(|t| names_tex(&t)))
}

/// Whether the text of `LARP_SIXTY_CUTS` has the word `tex`.
fn names_tex(text: &str) -> bool {
    text.split([',', '+', ':', ' ']).any(|w| w.trim() == "tex")
}

/// Whether the counts are kept: the cut is on, or the run compares it.
#[inline]
pub(crate) fn watched() -> bool {
    on() || compared()
}

/// The counts, since the start.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(usize)]
pub(crate) enum N {
    /// Textures given to be made early, and what became of each.
    Given,
    Made,
    MadeNs,
    /// C3HUNT: of them, those made while as many waited as did at most before
    /// (`crate::texearly`), which left one that came then to its drain.
    MadePast,
    NotMade,
    Already,
    Unheld,
    HeldCount,
    HeldBytes,
    Panicked,
    /// Not given: the queue full, or no thread.
    Full,
    NoThread,
    /// Of those made early: had their drain, or were let go without one.
    Drained,
    Dropped,
    /// Textures made by the drain on the submit thread, by a slot, by the texture thread.
    AtDrain,
    AtDrainNs,
    AtSlot,
    AtSlotNs,
    AtThread,
    AtThreadNs,
    /// Drains that waited for one being made early.
    Waits,
    WaitNs,
    /// Textures whose sizes were wanted, each counted once: those the memory had from a texture
    /// before, and those the device was asked for.
    SizesWanted,
    SizesKept,
    SizesAsked,
    /// Times the budget was asked because no heap had room.
    BudgetAsked,
    /// The submit thread's texture stage, by part (ns), and submissions.
    Submissions,
    PartMips,
    PartRemakes,
    PartEvents,
    PartFlips,
    PartLingers,
    /// First draws of mesh pipelines, by direct dispatch and by `ExecuteIndirect`: all, those over
    /// 5 ms, and their time; and mesh draws whose bound pipeline was not found (there are none).
    DirectFirst,
    DirectOver5,
    DirectNs,
    IndirectFirst,
    IndirectOver5,
    IndirectNs,
    MeshUnknown,
    /// Pipelines of the queue taken by workers in play, and times a worker left the queue as
    /// enough work already.
    PlayTaken,
    PlayLeft,
    /// The write-combined heap: allocations served from kept pages, and those committed.
    WcServed,
    WcCommitted,
    WcKept,
    WcDecommits,
    WcWrong,
    Count,
}

const COUNT: usize = N::Count as usize;
static COUNTS: [AtomicU64; COUNT] = [const { AtomicU64::new(0) }; COUNT];

// C3HUNT: independent wall time between the first and last texture stage
// clocks, for the benchmark's sum check. Reuse those two clock samples.
#[cfg(feature = "monitors")]
static STAGE_NS: AtomicU64 = AtomicU64::new(0);
#[cfg(feature = "monitors")]
static FINISHED: AtomicU64 = AtomicU64::new(0);

/// C3HUNT: cumulative process counters, in benchrun::link CSV order.
/// The last counter checks that the interval holds complete stages.
#[cfg(feature = "monitors")]
pub(crate) fn tail() -> Option<[u64; 10]> {
    let c = |n: N| COUNTS[n as usize].load(Relaxed);
    watched().then(|| [
        c(N::Submissions), STAGE_NS.load(Relaxed),
        c(N::PartMips), c(N::PartRemakes), c(N::PartEvents), c(N::PartFlips), c(N::PartLingers),
        c(N::AtDrainNs), c(N::WaitNs), FINISHED.load(Relaxed),
    ])
}

/// The longest of a kind since the line before, ns.
#[derive(Clone, Copy)]
#[repr(usize)]
pub(crate) enum Longest {
    Early,
    Drain,
    Wait,
    DirectFirst,
    IndirectFirst,
    Count,
}
static LONGEST: [AtomicU64; Longest::Count as usize] = [const { AtomicU64::new(0) }; Longest::Count as usize];

pub(crate) fn add(n: N, by: u64) {
    COUNTS[n as usize].fetch_add(by, Relaxed);
}

/// One of `n`, which took `ns` (counted in `sum`).
pub(crate) fn took(n: N, sum: N, longest: Option<Longest>, ns: u64) {
    add(n, 1);
    add(sum, ns);
    if let Some(l) = longest {
        LONGEST[l as usize].fetch_max(ns, Relaxed);
    }
}

pub(crate) fn nanos(d: Duration) -> u64 {
    u64::try_from(d.as_nanos()).unwrap_or(u64::MAX)
}

/// The parts of the submit thread's texture stage: each [`Stage::end`] counts the time since the
/// one before under `part`. No clock is read unless [`watched`].
pub(crate) struct Stage(Option<Instant>, #[cfg(feature = "monitors")] Option<Instant>);

impl Stage {
    /// The stage of one submission begins.
    pub(crate) fn begin() -> Stage {
        Stage::part(Some(N::Submissions))
    }

    /// A part of the stage begins (`counted`: one more of it).
    pub(crate) fn part(counted: Option<N>) -> Stage {
        let since = watched().then(|| {
            if let Some(n) = counted {
                add(n, 1);
            }
            Instant::now()
        });
        Stage(
            since,
            #[cfg(feature = "monitors")]
            since.filter(|_| crate::benchrun::link::wanted()),
        )
    }

    pub(crate) fn end(&mut self, part: N) {
        if let Some(since) = &mut self.0 {
            let now = Instant::now();
            add(part, nanos(now - *since));
            *since = now;
            #[cfg(feature = "monitors")]
            if matches!(part, N::PartLingers) && let Some(start) = self.1 {
                STAGE_NS.fetch_add(nanos(now - start), Relaxed);
                FINISHED.fetch_add(1, Relaxed);
            }
        }
    }
}

/// How a mesh draw is recorded: `DispatchMesh`, or `ExecuteIndirect`, as most of the title's are.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Mesh {
    Direct,
    Indirect,
}

/// A mesh pipeline's first draw, timed by its thread ([`first_mesh`]).
pub(crate) struct First(Instant, Mesh);

/// Before a mesh draw with a pipeline that was `drawn` with or not, in a run that is [`watched`]: its
/// first one, of either kind, is timed until [`First::done`]. One load for every other.
#[inline]
pub(crate) fn first_mesh(drawn: &AtomicBool, kind: Mesh) -> Option<First> {
    if drawn.load(Relaxed) || drawn.swap(true, Relaxed) {
        return None;
    }
    Some(First(Instant::now(), kind))
}

impl First {
    pub(crate) fn done(self) {
        let ns = nanos(self.0.elapsed());
        let (first, sum, longest, over) = match self.1 {
            Mesh::Direct => (N::DirectFirst, N::DirectNs, Longest::DirectFirst, N::DirectOver5),
            Mesh::Indirect => (N::IndirectFirst, N::IndirectNs, Longest::IndirectFirst, N::IndirectOver5),
        };
        took(first, sum, Some(longest), ns);
        add(over, u64::from(ns > 5_000_000));
    }
}

/// A frame of this many draws or more, on average over a second, is the world's (logos, menus and
/// loading screens draw far fewer): where the fork draws its line too.
const WORLD_DRAWS: u64 = 500;
static IN_WORLD: AtomicBool = AtomicBool::new(false);

/// Whether the last second's frames were the world's.
pub(crate) fn in_world() -> bool {
    IN_WORLD.load(Relaxed)
}

/// Once a second, at a present: whether the title is in its world, and the line every 5 s.
pub(crate) fn second() {
    static BEFORE: [AtomicU64; 2] = [const { AtomicU64::new(0) }; 2];
    let (frame, drawn) = (crate::frame::current(), crate::draw::drawn());
    let frames = frame.saturating_sub(BEFORE[0].swap(frame, Relaxed));
    let draws = drawn.saturating_sub(BEFORE[1].swap(drawn, Relaxed));
    IN_WORLD.store(frames != 0 && draws / frames.max(1) >= WORLD_DRAWS, Relaxed);
    if !watched() {
        return;
    }
    static AT: std::sync::Mutex<Option<Instant>> = std::sync::Mutex::new(None);
    let mut at = AT.lock().unwrap_or_else(|e| e.into_inner());
    let now = Instant::now();
    if at.is_some_and(|t| now - t < Duration::from_millis(4500)) {
        return;
    }
    *at = Some(now);
    drop(at);
    tracing::info!(target: "larp_gpu::dropit", "{}", line());
}

/// The gauges the counts are checked with: textures queued to be made early, made and waiting for
/// their drain.
#[derive(Clone, Copy, Default)]
struct Waiting {
    queued: u64,
    undrained: u64,
}

/// The first sum that does not add up, if any: every texture given is made, left to the drain for
/// a reason, or queued; every one made early is drained, let go, or waits; every size came from
/// memory or the device; every mesh draw's pipeline was found; the kept pages' own checks found
/// nothing.
fn check(n: &[u64; COUNT], w: Waiting) -> Option<&'static str> {
    let c = |i: N| n[i as usize];
    let dealt = c(N::Made) + c(N::NotMade) + c(N::Already) + c(N::Unheld) + c(N::HeldCount) + c(N::HeldBytes) + c(N::Panicked);
    if c(N::Given) != dealt + w.queued {
        return Some("given");
    }
    if c(N::Made) != c(N::Drained) + c(N::Dropped) + w.undrained {
        return Some("made");
    }
    if c(N::SizesWanted) != c(N::SizesKept) + c(N::SizesAsked) {
        return Some("sizes");
    }
    if c(N::MeshUnknown) != 0 {
        return Some("mesh");
    }
    (c(N::WcWrong) != 0).then_some("wc")
}

/// The line: the counts since the one before.
fn line() -> String {
    static BEFORE: std::sync::Mutex<[u64; COUNT]> = std::sync::Mutex::new([0; COUNT]);
    let read = || {
        let w = Waiting { queued: crate::texearly::queued(), undrained: crate::texearly::waiting().0 };
        (std::array::from_fn::<u64, COUNT, _>(|i| COUNTS[i].load(Relaxed)), w)
    };
    // (The counts are read while threads add to them: a sum that does not add up is read again,
    // and is wrong only if it stays so.)
    let mut now = read();
    let mut wrong = check(&now.0, now.1);
    for _ in 0..20 {
        if wrong.is_none() {
            break;
        }
        std::thread::yield_now();
        now = read();
        wrong = check(&now.0, now.1);
    }
    let n = now.0;
    let before = std::mem::replace(&mut *BEFORE.lock().unwrap_or_else(|e| e.into_inner()), n);
    let d = |i: N| n[i as usize].saturating_sub(before[i as usize]);
    let ms = |i: N| d(i) as f64 / 1e6;
    let top = |l: Longest| LONGEST[l as usize].swap(0, Relaxed) as f64 / 1e6;
    let (waiting, waiting_bytes) = crate::texearly::waiting();
    let subs = d(N::Submissions).max(1) as f64;
    format!(
        "c3dropit tex: on={} world={} given={} early={} early_past={} early_ms={:.1} early_top_ms={:.2} left_no_memory={} \
         left_already={} left_unheld={} left_count={} left_mb={} left_full={} left_no_thread={} panics={} queued={} \
         waiting={waiting} waiting_mb={:.1} dropped={} at_drain={} at_drain_ms={:.1} at_drain_top_ms={:.2} at_slot={} \
         at_slot_ms={:.1} at_thread={} at_thread_ms={:.1} drain_waits={} drain_wait_ms={:.2} drain_wait_top_ms={:.2} \
         sizes={} sizes_kept={} sizes_asked={} budget_asked={} submissions={} stage_ms={:.1} mips_ms={:.1} remake_ms={:.1} \
         events_ms={:.1} flips_ms={:.1} lingers_ms={:.1} stage_us_each={:.0} \
         mesh_direct_first={} mesh_direct_over5={} mesh_direct_ms={:.1} mesh_direct_top_ms={:.2} mesh_indirect_first={} \
         mesh_indirect_over5={} mesh_indirect_ms={:.1} mesh_indirect_top_ms={:.2} play_made={} play_left={} wc_served={} wc_committed={} wc_freed_kept={} wc_decommits={} \
         wc_kept_mb={:.1} check={}",
        u8::from(on()),
        u8::from(in_world()),
        d(N::Given),
        d(N::Made),
        d(N::MadePast),
        ms(N::MadeNs),
        top(Longest::Early),
        d(N::NotMade),
        d(N::Already),
        d(N::Unheld),
        d(N::HeldCount),
        d(N::HeldBytes),
        d(N::Full),
        d(N::NoThread),
        d(N::Panicked),
        now.1.queued,
        waiting_bytes as f64 / 1048576.0,
        d(N::Dropped),
        d(N::AtDrain),
        ms(N::AtDrainNs),
        top(Longest::Drain),
        d(N::AtSlot),
        ms(N::AtSlotNs),
        d(N::AtThread),
        ms(N::AtThreadNs),
        d(N::Waits),
        ms(N::WaitNs),
        top(Longest::Wait),
        d(N::SizesWanted),
        d(N::SizesKept),
        d(N::SizesAsked),
        d(N::BudgetAsked),
        d(N::Submissions),
        ms(N::PartMips) + ms(N::PartRemakes) + ms(N::PartEvents) + ms(N::PartFlips) + ms(N::PartLingers),
        ms(N::PartMips),
        ms(N::PartRemakes),
        ms(N::PartEvents),
        ms(N::PartFlips),
        ms(N::PartLingers),
        (ms(N::PartMips) + ms(N::PartRemakes) + ms(N::PartEvents) + ms(N::PartFlips) + ms(N::PartLingers)) * 1e3 / subs,
        d(N::DirectFirst),
        d(N::DirectOver5),
        ms(N::DirectNs),
        top(Longest::DirectFirst),
        d(N::IndirectFirst),
        d(N::IndirectOver5),
        ms(N::IndirectNs),
        top(Longest::IndirectFirst),
        d(N::PlayTaken),
        d(N::PlayLeft),
        d(N::WcServed),
        d(N::WcCommitted),
        d(N::WcKept),
        d(N::WcDecommits),
        crate::wckeep::kept_bytes() as f64 / 1048576.0,
        wrong.unwrap_or("ok"),
    )
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    thread_local! {
        /// Tests: whether the cut is on for this thread (the run's own cuts are every test's).
        pub(crate) static ON: std::cell::Cell<Option<bool>> = const { std::cell::Cell::new(None) };
    }

    #[test]
    fn a_run_that_names_the_cut_is_watched() {
        for yes in ["tex", "marks+tex", "passes:marks,marks+tex,marks", "passes: tex , none", "marks, tex"] {
            assert!(names_tex(yes), "{yes}");
        }
        for no in ["", "none", "passes:marks,feed", "texture", "passes:long+pace"] {
            assert!(!names_tex(no), "{no}");
        }
    }

    /// A pipeline has one first draw, direct or indirect, counted under its kind.
    #[test]
    fn a_mesh_pipelines_first_draw_is_counted_once_under_its_kind() {
        let count = |n: N| COUNTS[n as usize].load(Relaxed);
        let before = [N::DirectFirst, N::IndirectFirst].map(count);
        let (a, b) = (AtomicBool::new(false), AtomicBool::new(false));
        first_mesh(&a, Mesh::Indirect).expect("its first").done();
        assert!(first_mesh(&a, Mesh::Direct).is_none() && first_mesh(&a, Mesh::Indirect).is_none());
        first_mesh(&b, Mesh::Direct).expect("its first").done();
        assert!(first_mesh(&b, Mesh::Indirect).is_none());
        assert_eq!([N::DirectFirst, N::IndirectFirst].map(count), before.map(|n| n + 1));
    }

    #[test]
    fn the_counts_have_to_add_up() {
        let mut n = [0; COUNT];
        assert_eq!(check(&n, Waiting::default()), None);
        n[N::Given as usize] = 5;
        assert_eq!(check(&n, Waiting::default()), Some("given"));
        n[N::Made as usize] = 3;
        n[N::HeldBytes as usize] = 1;
        assert_eq!(check(&n, Waiting { queued: 1, undrained: 0 }), Some("made"));
        n[N::Drained as usize] = 1;
        n[N::Dropped as usize] = 1;
        assert_eq!(check(&n, Waiting { queued: 1, undrained: 1 }), None);
        n[N::SizesWanted as usize] = 2;
        n[N::SizesKept as usize] = 1;
        assert_eq!(check(&n, Waiting { queued: 1, undrained: 1 }), Some("sizes"));
        n[N::SizesAsked as usize] = 1;
        assert_eq!(check(&n, Waiting { queued: 1, undrained: 1 }), None);
        n[N::MeshUnknown as usize] = 1;
        assert_eq!(check(&n, Waiting { queued: 1, undrained: 1 }), Some("mesh"));
        n[N::MeshUnknown as usize] = 0;
        n[N::WcWrong as usize] = 1;
        assert_eq!(check(&n, Waiting { queued: 1, undrained: 1 }), Some("wc"));
    }
}
