// C3DROPIT. SPDX-License-Identifier: GPL-3.0-or-later
//! What the cuts `bind` and `locks` did (`crate::sixty::CUT_BIND`,
//! `CUT_LOCKS`; docs/topics/dropit-ports.md "What is in"
//! (`bind`, `locks`)): counts per thread, added to
//! the totals together, and the two lines every 5 s.
//!
//! A count costs an add to the thread's own memory. Every [`TOGETHER`]
//! events ([`tick`]) the thread's counts go to the totals under one lock,
//! all of them at once, so the parts of a sum are never seen without it: a
//! figure that does not add up is a path that was not counted. What a thread
//! has not handed over yet is missing from a line (at most that many
//! events). Nothing counts while both cuts are off.

use std::cell::Cell;
use std::sync::Mutex;

/// What is counted.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(usize)]
pub(crate) enum N {
    /// The setters' calls, then per [`Kind`] two counts from `States` on: sent, skipped.
    StatesAsked,
    /// Changes of a list's pipeline; those that told the list its name and
    /// what it keeps, and those that had told it before.
    Pipelines,
    PipelinesTold,
    PipelinesSkipped,
    /// Blocks of root constants: asked, sent whole, sent in part, the same.
    Constants,
    ConstantsWhole,
    ConstantsPart,
    ConstantsSame,
    /// The dwords those asked held, and the dwords sent.
    WordsAsked,
    WordsSent,
    /// Asks of a refresh of a copy not only held: asked, gone to the list,
    /// answered by [`crate::bindfast::Refreshes`].
    Refreshes,
    RefreshesTold,
    RefreshesSkipped,
    /// Holds of a copy that is only held: without the list's lock, with it.
    HeldLately,
    HeldLocked,
    /// Lookups of a buffer view's copy: asked, remembered, found by the table.
    Copies,
    CopiesKept,
    CopiesFound,
    /// `crate::resource::texture_at`: from the thread's own, from the table.
    TexturesKept,
    TexturesLocked,
    /// `crate::regions`: asks answered without a lock, and by the map.
    OwnedFree,
    OwnedLocked,
    /// Asks of a heap's range answered without a lock, and with it.
    RangesFree,
    RangesLocked,
    /// Holds of a slot's making lock; those that waited, nanoseconds.
    Slots,
    SlotsWaited,
    SlotsWaitNs,
    /// Sweeps of the kept views: entries looked at, nanoseconds, and those
    /// that walked every page.
    Sweeps,
    SweptEntries,
    SweepNs,
    SweptWhole,
    /// C4MESH: the title's mesh dispatches: those drawn as vertices (`crate::draw::meshverts`), direct and indirect;
    /// those whose program stays a mesh program; and those left out, 0 in a sound run.
    MeshDirect,
    MeshIndirect,
    MeshLeft,
    MeshLost,
    /// The first of [`KINDS`] times two counts.
    States,
}

/// A state of the host list the title sets before its draws.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(usize)]
pub(crate) enum Kind {
    Topology,
    Viewports,
    Scissors,
    Blend,
    Stencil,
    DepthBounds,
    Vertex,
    Index,
}
const KINDS: [&str; 8] = ["topology", "viewports", "scissors", "blend", "stencil", "bounds", "vertex", "index"];

const COUNT: usize = N::States as usize + 2 * KINDS.len();

/// Events a thread counts before its counts go to the totals.
const TOGETHER: u32 = 256;

static TOTALS: Mutex<[u64; COUNT]> = Mutex::new([0; COUNT]);

struct Local {
    counts: [Cell<u64>; COUNT],
    events: Cell<u32>,
}

thread_local! {
    static LOCAL: Local = const { Local { counts: [const { Cell::new(0) }; COUNT], events: Cell::new(0) } };
}

/// Adds `by` to `n` on this thread.
#[inline]
pub(crate) fn add(n: N, by: u64) {
    LOCAL.with(|l| {
        let c = &l.counts[n as usize];
        c.set(c.get() + by);
    });
}

/// A setter's call of `kind`, and whether the host list was sent it.
#[inline]
pub(crate) fn state(kind: Kind, sent: bool) {
    LOCAL.with(|l| {
        let c = &l.counts[N::States as usize + 2 * kind as usize + usize::from(!sent)];
        c.set(c.get() + 1);
    });
}

/// An event is counted whole: the thread's counts go to the totals if it is
/// the [`TOGETHER`]th. Never called between two counts that belong together.
#[inline]
pub(crate) fn tick() {
    LOCAL.with(|l| {
        let n = l.events.get() + 1;
        if n < TOGETHER {
            l.events.set(n);
            return;
        }
        l.events.set(0);
        hand_over(l, &TOTALS);
    });
}

fn hand_over(l: &Local, totals: &Mutex<[u64; COUNT]>) {
    let mut totals = totals.lock().unwrap_or_else(|e| e.into_inner());
    for (total, mine) in totals.iter_mut().zip(&l.counts) {
        *total += mine.replace(0);
    }
}

/// The counts since the last call, per what is asked of them.
struct Taken([u64; COUNT]);

impl Taken {
    fn n(&self, n: N) -> u64 {
        self.0[n as usize]
    }

    /// Sent and skipped, of state `k` of [`KINDS`].
    fn states(&self, k: usize) -> [u64; 2] {
        let at = N::States as usize + 2 * k;
        [self.0[at], self.0[at + 1]]
    }

    /// What does not add up of the cut `bind`'s counts, by name.
    fn bind_odd(&self) -> Option<&'static str> {
        let states: u64 = (0..KINDS.len()).flat_map(|k| self.states(k)).sum();
        match () {
            () if states != self.n(N::StatesAsked) => Some("states"),
            () if self.n(N::PipelinesTold) + self.n(N::PipelinesSkipped) != self.n(N::Pipelines) => Some("pipelines"),
            () if self.n(N::ConstantsWhole) + self.n(N::ConstantsPart) + self.n(N::ConstantsSame) != self.n(N::Constants) => {
                Some("constants")
            }
            () if self.n(N::WordsSent) > self.n(N::WordsAsked) => Some("words"),
            () if self.n(N::RefreshesTold) + self.n(N::RefreshesSkipped) != self.n(N::Refreshes) => Some("refreshes"),
            () if self.n(N::CopiesKept) + self.n(N::CopiesFound) != self.n(N::Copies) => Some("copies"),
            () => None,
        }
    }

    /// The same of the cut `locks`'.
    fn locks_odd(&self) -> Option<&'static str> {
        match () {
            () if self.n(N::SlotsWaited) > self.n(N::Slots) => Some("slots"),
            () if self.n(N::SweptWhole) > self.n(N::Sweeps) => Some("sweeps"),
            () => None,
        }
    }

    /// The line of the cut `bind`, per frame.
    fn bind_line(&self, frames: f64, on: bool) -> String {
        let f = |n: N| self.n(n) as f64 / frames;
        let states: Vec<String> = KINDS
            .iter()
            .enumerate()
            .map(|(k, name)| {
                let [sent, skipped] = self.states(k).map(|v| v as f64 / frames);
                format!("{name}={sent:.0}/{skipped:.0}")
            })
            .collect();
        format!(
            "c3dropit bind: on={} sent/skipped a frame: {} pipelines={:.0} told={:.0} note_skips={:.0} constants={:.0} \
             same={:.0} part={:.0} words_sent={:.0} words_of={:.0} refreshes={:.0} refresh_skips={:.0} held_free={:.0} \
             held_locked={:.0} copy_hits={:.0} copy_misses={:.0} mesh_direct={:.0} mesh_indirect={:.0} mesh_left={:.0} \
             mesh_lost={} check={}",
            u8::from(on),
            states.join(" "),
            f(N::Pipelines),
            f(N::PipelinesTold),
            f(N::PipelinesSkipped),
            f(N::Constants),
            f(N::ConstantsSame),
            f(N::ConstantsPart),
            f(N::WordsSent),
            f(N::WordsAsked),
            f(N::Refreshes),
            f(N::RefreshesSkipped),
            f(N::HeldLately),
            f(N::HeldLocked),
            f(N::CopiesKept),
            f(N::CopiesFound),
            f(N::MeshDirect),
            f(N::MeshIndirect),
            f(N::MeshLeft),
            self.n(N::MeshLost),
            self.bind_odd().unwrap_or("ok"),
        )
    }

    /// The line of the cut `locks`, per frame (the sweeps: each). `first`:
    /// first binds of a global table in a frame, those that waited, how long
    /// (ns), and binds from inside another's.
    fn locks_line(&self, frames: f64, on: bool, first: [u64; 4]) -> String {
        let f = |n: N| self.n(n) as f64 / frames;
        let sweeps = self.n(N::Sweeps).max(1) as f64;
        format!(
            "c3dropit locks: on={} a frame: texture_free={:.0} texture_locked={:.0} owned_free={:.0} owned_locked={:.0} \
             range_free={:.0} range_locked={:.0} slots={:.0} slots_waited={:.1} slots_wait_ms={:.2} sweeps={} \
             sweep_looked={:.0} sweep_us={:.0} sweep_whole={} blocks={} global_first={:.1} global_waited={:.2} \
             global_wait_ms={:.3} global_inside={} check={}",
            u8::from(on),
            f(N::TexturesKept),
            f(N::TexturesLocked),
            f(N::OwnedFree),
            f(N::OwnedLocked),
            f(N::RangesFree),
            f(N::RangesLocked),
            f(N::Slots),
            f(N::SlotsWaited),
            f(N::SlotsWaitNs) / 1e6,
            self.n(N::Sweeps),
            self.n(N::SweptEntries) as f64 / sweeps,
            self.n(N::SweepNs) as f64 / 1e3 / sweeps,
            self.n(N::SweptWhole),
            u8::from(crate::sixty::cut(crate::sixty::CUT_BLOCKS)),
            first[0] as f64 / frames,
            first[1] as f64 / frames,
            first[2] as f64 / 1e6 / frames,
            first[3],
            self.locks_odd().unwrap_or("ok"),
        )
    }
}

/// `apps/larp`'s count of a global table's first binds in a frame and of
/// those that found another thread in one (`crate::bindcount::global_tables`).
static GLOBAL_TABLES: std::sync::OnceLock<fn() -> [u64; 4]> = std::sync::OnceLock::new();

/// Gives the count the line of the cut `locks` says ([`GLOBAL_TABLES`]).
pub fn global_tables(counts: fn() -> [u64; 4]) {
    let _ = GLOBAL_TABLES.set(counts);
}

/// The report's lines, every 5 s (asked about once a second): of each cut
/// that is on in some part of the run.
pub(crate) fn line(frames: f64) {
    use crate::sixty::{CUT_BIND, CUT_LOCKS, cut, cut_asked};
    static EVERY: crate::heapfeed::place::Every = crate::heapfeed::place::Every::new();
    let [bind, locks] = [CUT_BIND, CUT_LOCKS].map(cut_asked);
    if !bind && !locks {
        return;
    }
    let Some(frames) = EVERY.due(frames) else { return };
    let taken = Taken(std::mem::replace(&mut *TOTALS.lock().unwrap_or_else(|e| e.into_inner()), [0; COUNT]));
    if bind {
        tracing::info!(target: "larp_gpu::dropit", "{}", taken.bind_line(frames, cut(CUT_BIND)));
    }
    if locks {
        static SEEN: Mutex<[u64; 4]> = Mutex::new([0; 4]);
        let first = GLOBAL_TABLES.get().map_or([0; 4], |counts| counts());
        let mut seen = SEEN.lock().unwrap_or_else(|e| e.into_inner());
        let since = std::array::from_fn(|i| first[i].wrapping_sub(seen[i]));
        *seen = first;
        tracing::info!(target: "larp_gpu::dropit", "{}", taken.locks_line(frames, cut(CUT_LOCKS), since));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn local() -> Local {
        Local { counts: [const { Cell::new(0) }; COUNT], events: Cell::new(0) }
    }

    /// Counts handed over by many threads while a report takes them: no
    /// report sees a part of a sum without the rest, and nothing is lost.
    #[test]
    fn bindcount_sums_stay_whole() {
        let totals = Mutex::new([0; COUNT]);
        let done = std::sync::atomic::AtomicUsize::new(0);
        let mut asked = 0;
        std::thread::scope(|s| {
            for _ in 0..3 {
                s.spawn(|| {
                    let l = local();
                    let bump = |i: usize| l.counts[i].set(l.counts[i].get() + 1);
                    for i in 0..20_000 {
                        bump(N::StatesAsked as usize);
                        bump(N::States as usize + i % (2 * KINDS.len()));
                        bump(N::Pipelines as usize);
                        bump(if i % 3 == 0 { N::PipelinesTold } else { N::PipelinesSkipped } as usize);
                        if i % 64 == 0 {
                            hand_over(&l, &totals);
                        }
                    }
                    hand_over(&l, &totals);
                    done.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                });
            }
            loop {
                let last = done.load(std::sync::atomic::Ordering::SeqCst) == 3;
                let taken = Taken(std::mem::replace(&mut *totals.lock().unwrap(), [0; COUNT]));
                assert_eq!(taken.bind_odd(), None);
                asked += taken.n(N::StatesAsked);
                if last {
                    break;
                }
            }
        });
        assert_eq!(asked, 60_000);
    }

    /// A path not counted is named by the line's check.
    #[test]
    fn bindcount_names_what_does_not_add_up() {
        let mut c = Taken([0; COUNT]);
        c.0[N::StatesAsked as usize] = 2;
        c.0[N::States as usize] = 2;
        assert!(c.bind_line(1.0, true).ends_with("check=ok"), "{}", c.bind_line(1.0, true));
        assert!(c.bind_line(1.0, true).contains("topology=2/0"));
        c.0[N::States as usize + 3] = 1;
        assert!(c.bind_line(1.0, true).ends_with("check=states"));
        c.0[N::SlotsWaited as usize] = 1;
        assert!(c.locks_line(1.0, false, [0; 4]).ends_with("check=slots"));
        assert!(c.locks_line(1.0, false, [0; 4]).starts_with("c3dropit locks: on=0 "));
    }
}
