//! C3DROPIT: what the cuts `waits` and `rtwaits` leave the card to wait for, and their line
//! (docs/topics/dropit-ports.md "Fourth: card time, the same picture").
//!
//! - `waits` ([`crate::sixty::CUT_WAITS`]): the title's barriers in compute chains, in
//!   [`crate::barriers::chain`], which keeps its own counts.
//! - `rtwaits` ([`crate::sixty::CUT_RTWAITS`]), here: the barriers of the layer's ray-tracing
//!   builds (`crate::rt`). Without it each is a UAV barrier that names no resource: all work on
//!   the card ends before any other begins. With it each is one global barrier between the stages
//!   that wrote and those that read ([`Site`]).
//!
//! From DropItLikeItsHot's `rt.rs` (`LARP_RT_ENHANCED_BARRIERS`, the Atlas package's Loom C44,
//! GPL-3.0-or-later, and `LARP_RT_TOP_BATCH`), with the scopes completed: see [`Site::scoped`].
//!
//! What orders the title's own work against the builds is the title's barriers, which the host
//! has ahead of and behind these: the console builds its structures in compute shaders, so the
//! title's barriers name compute there, and these, which name compute on both sides beside the
//! builds, chain with them. The layer's own copies into a build's inputs wait behind themselves
//! for everything (`crate::barriers::Wait::CopyAfter`).

use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};

use crate::barriers::{
    ACCESS_COPY_SOURCE, ACCESS_RTAS_READ, ACCESS_RTAS_WRITE, ACCESS_SHADER_RESOURCE, ACCESS_UNORDERED_ACCESS, Global,
    SYNC_ALL_SHADING, SYNC_BUILD, SYNC_COMPUTE_SHADING, SYNC_COPY, SYNC_COPY_RTAS, SYNC_EMIT_POSTBUILD, chain,
};
use crate::host::HostList;

/// A place of `crate::rt` that had a UAV barrier on everything.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Site {
    /// Ahead of a structure's copy and its positions' copy.
    BeforeCopy,
    /// Behind them.
    AfterCopy,
    /// Ahead of a top level's instance pass.
    Instances,
    /// Behind the passes that write a call's inputs (decoded indices, positions, instances).
    Inputs,
    /// Ahead of the builds and the copies of the triangles' positions.
    BeforeBuilds,
    /// Behind them; `true`: positions were copied.
    AfterBuilds(bool),
}

/// Whether a graphics pipeline of the run traces host structures or picks them from the heap
/// ([`graphics_traces`]): until one is made, what traces is compute.
static GRAPHICS_TRACES: AtomicBool = AtomicBool::new(false);

/// A graphics pipeline that traces was made (`crate::pipeline`), before any list can bind it.
pub(crate) fn graphics_traces() {
    GRAPHICS_TRACES.store(true, Relaxed);
}

impl Site {
    /// The global barrier between what wrote (and, where a write follows, read) before it and
    /// what follows. `tracers`: the shading stages that trace.
    ///
    /// - The pool of positions and instance arrays is written by compute (our passes) and read by
    ///   tracers; a structure is written by a build (compacted sizes with it) or a structure's
    ///   copy, read by tracers, builds (an update's source, a top level's bottom levels) and
    ///   copies; the builds' scratch is written by builds alone.
    /// - [`Site::Instances`]: the title's compute wrote the instances; a tracer may have read the
    ///   array written again in place. The reads are waited for by naming the stage before.
    /// - [`Site::AfterBuilds`]: the copies of positions stand between [`Site::BeforeBuilds`] and
    ///   the builds and are compute's writes, so compute is named before too where there are any
    ///   (the reference leaves them out); the compacted sizes are read by a copy.
    /// - Unordered access goes with no build stage alone in D3D12's table of syncs and accesses:
    ///   EMIT_RAYTRACING_ACCELERATION_STRUCTURE_POSTBUILD_INFO, which it goes with, stands beside
    ///   it.
    pub(crate) fn scoped(self, tracers: u32) -> Global {
        let shaders = tracers | SYNC_COMPUTE_SHADING;
        let (read, write) = (ACCESS_RTAS_READ, ACCESS_RTAS_WRITE);
        let (views, unordered) = (ACCESS_SHADER_RESOURCE, ACCESS_UNORDERED_ACCESS);
        match self {
            Site::BeforeCopy => Global {
                sync: [shaders | SYNC_BUILD | SYNC_COPY_RTAS, SYNC_COPY_RTAS | SYNC_COMPUTE_SHADING],
                access: [write | unordered, read | write | unordered],
            },
            Site::AfterCopy => Global {
                sync: [SYNC_COPY_RTAS | SYNC_COMPUTE_SHADING, shaders | SYNC_BUILD | SYNC_COPY_RTAS],
                access: [write | unordered, read | write | views | unordered],
            },
            Site::Instances => {
                Global { sync: [shaders, SYNC_COMPUTE_SHADING], access: [unordered, views | unordered] }
            }
            Site::Inputs => Global {
                sync: [SYNC_COMPUTE_SHADING, shaders | SYNC_BUILD],
                access: [unordered, views | unordered],
            },
            Site::BeforeBuilds => Global {
                sync: [shaders | SYNC_BUILD | SYNC_COPY_RTAS, SYNC_COMPUTE_SHADING | SYNC_BUILD],
                access: [write | unordered, read | write | views | unordered],
            },
            Site::AfterBuilds(positions) => Global {
                sync: [
                    SYNC_BUILD | SYNC_EMIT_POSTBUILD | if positions { SYNC_COMPUTE_SHADING } else { 0 },
                    shaders | SYNC_BUILD | SYNC_COPY_RTAS | SYNC_COPY,
                ],
                access: [write | unordered, read | write | views | unordered | ACCESS_COPY_SOURCE],
            },
        }
    }
}

/// Places passed; UAV barriers on everything; scoped ones; places left without any, as nothing
/// was written since the last; the table uploads a call's top levels shared.
const SITES: usize = 0;
const FULL: usize = 1;
const SCOPED: usize = 2;
const LEFT: usize = 3;
const SHARED: usize = 4;
static C: [AtomicU64; 5] = [const { AtomicU64::new(0) }; 5];

fn count(which: usize) {
    C[SITES].fetch_add(1, Relaxed);
    C[which].fetch_add(1, Relaxed);
}

/// The barrier of `site`, with the cut on, about to be recorded.
pub(crate) fn barrier(site: Site) -> Global {
    count(SCOPED);
    let tracers = if GRAPHICS_TRACES.load(Relaxed) { SYNC_ALL_SHADING } else { SYNC_COMPUTE_SHADING };
    site.scoped(tracers)
}

/// Records the barrier of `site`, with the cut on.
pub(crate) fn scoped(l: &HostList, site: Site) {
    crate::barriers::global(l, barrier(site));
}

/// Behind the compacted sizes' copies into the title's memory, with the cut on: what follows any
/// of the layer's copies waits for it.
pub(crate) fn copied(l: &HostList) {
    count(SCOPED);
    crate::barriers::wait(l, crate::barriers::Wait::CopyAfter);
}

/// A UAV barrier on everything is recorded, with the cut off.
pub(crate) fn full() {
    if asked() {
        count(FULL);
    }
}

/// A place left without a barrier, with the cut on.
pub(crate) fn left() {
    count(LEFT);
}

/// A top level's pass reads the table uploaded for another of its call.
pub(crate) fn shared() {
    C[SHARED].fetch_add(1, Relaxed);
}

/// Whether the run names one of the two cuts, so that the line says the passes without it too.
fn asked() -> bool {
    static ASKED: OnceLock<bool> = OnceLock::new();
    *ASKED.get_or_init(|| {
        std::env::var("LARP_SIXTY_CUTS")
            .is_ok_and(|t| t.split(|c: char| !c.is_ascii_alphanumeric()).any(|w| w == "waits" || w == "rtwaits"))
            || crate::sixty::cut(crate::sixty::CUT_WAITS)
    })
}

/// Every count so far, the line's order.
type All = ([u64; chain::COUNTS], [u64; 5]);

/// Whether the counts since the start add up: calls held were recorded, waits owed recorded or
/// said by another entry, but for what lists open now hold; none was lost; each place of the
/// builds was one of the three.
fn adds_up((chain, rt): &All) -> bool {
    const OPEN_LISTS: u64 = 256;
    let open = |begun: u64, ended: u64| begun.checked_sub(ended).is_some_and(|n| n <= OPEN_LISTS);
    open(chain[chain::CALLS], chain[chain::SENT])
        && open(chain[chain::OWED], chain[chain::WAITS] + chain[chain::COVERED])
        && chain[chain::LOST] == 0
        && rt[SITES].abs_diff(rt[FULL] + rt[SCOPED] + rt[LEFT]) <= OPEN_LISTS
}

/// The line (`crate::ported::report`, every 5 s), while the run names one of the cuts.
pub(crate) fn line() {
    static LAST: std::sync::Mutex<Option<(u64, All)>> = std::sync::Mutex::new(None);
    if !asked() {
        return;
    }
    // (SITES first: it is counted first.)
    let now: All = (chain::counts(), std::array::from_fn(|k| C[k].load(Relaxed)));
    let frame = crate::frame::current();
    let Some((from, was)) = LAST.lock().unwrap_or_else(|e| e.into_inner()).replace((frame, now)) else { return };
    tracing::info!(target: "larp_gpu::dropit", "{}", text(frame.saturating_sub(from), &was, &now));
}

/// The line's text: what the last `frames` frames added.
fn text(frames: u64, was: &All, now: &All) -> String {
    let c = |which: usize| now.0[which] - was.0[which];
    let r = |which: usize| now.1[which] - was.1[which];
    format!(
        "c3dropit card: waits={} rtwaits={} frames={frames} title_calls={} entries={} before_globals={} \
         before_textures={} before_reads={} after_globals={} after_textures={} graphics_waits_owed={} recorded={} \
         said={} chains={} ended_by_work={} ended_by_texture={} back_to_back={} rt_places={} rt_full={} rt_scoped={} \
         rt_left={} rt_tables_shared={} graphics_tracers={} check={}",
        u8::from(crate::sixty::cut(crate::sixty::CUT_WAITS)),
        u8::from(crate::sixty::cut(crate::sixty::CUT_RTWAITS)),
        c(chain::CALLS),
        c(chain::ENTRIES),
        c(chain::GLOBALS_BEFORE),
        c(chain::TEXTURES_BEFORE),
        c(chain::READS_BEFORE),
        c(chain::GLOBALS_AFTER),
        c(chain::TEXTURES_AFTER),
        c(chain::OWED),
        c(chain::WAITS),
        c(chain::COVERED),
        c(chain::STARTS),
        c(chain::ENDS),
        c(chain::TEXTURE_ENDS),
        c(chain::AGAIN),
        r(SITES),
        r(FULL),
        r(SCOPED),
        r(LEFT),
        r(SHARED),
        u8::from(GRAPHICS_TRACES.load(Relaxed)),
        if adds_up(now) { "ok" } else { "FAILED" },
    )
}

#[cfg(test)]
#[path = "cardwaits_tests.rs"]
mod tests;
