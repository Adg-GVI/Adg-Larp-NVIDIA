//! Host pipelines are made by workers, from the start on: every pipeline
//! the list of an earlier run names ([`listed`], `super::created`), every
//! other one the title is known to have (`super::seed`) and
//! every one the title creates is queued at once, and the title is kept at
//! its menu until none is left to compile ([`holding_input`]), with the count
//! across the top of the picture ([`progress`]). Translating a shader and
//! the host driver's compile take from milliseconds to seconds each, and
//! the title draws with any of its 84,000 pipelines with no word before:
//! made at the first draw, each held the title's thread for its making
//! (one run: 1,050 first uses in 19 minutes of driving, 809 made by
//! title threads).
//!
//! A draw or dispatch whose pipeline is still not made (one neither the
//! list nor the seed has)
//! asks for it ahead of the queue and waits ([`ready`]).
//!
//! A graphics pipeline made before any draw asked for it is released as
//! soon as it is made ([`Pending::make`]): what its making leaves is its
//! cached blob on disk (`super::blobs`), compiled if the host had none or
//! refused the one it had, and the first draw with it makes it again from
//! that blob, in milliseconds, on the thread that asks ([`claim`]). Kept
//! alive, each of the 95,000 held its own cache of the driver's code and
//! its SPIR-V in the host's memory for the whole run (11.7 GB resident in
//! one run, the size of the blobs on disk), for the few thousand a
//! session draws with.
//!
//! C3OPEN (docs/topics/pipelines.md "One of each other set, ahead"): milliseconds only where
//! the driver has the code of its programs. So once the start's are made, one pipeline of every set
//! of programs nothing kept uses is created and released beside the title ([`others_ahead`]).
//!
//! A compute pipeline is kept from its making on, as the title holds its
//! own: it creates each of its few thousand before its world. They are the
//! slowest to make again from a blob, a thread that dispatches with one not
//! made makes it itself, and a dispatch dropped meanwhile loses what later
//! passes and frames read ([`Pending::lasting`]).

use std::collections::{HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex, OnceLock};
use std::time::{Duration, Instant};

/// C4SECOND: a second form of the title's programs beside the first.
pub(crate) mod second;
// C3LIVE: programs left out or put in place of others while the game runs, in a dev build.
#[cfg(feature = "monitors")]
#[path = "live.rs"]
mod live;

use super::Shader;
use super::host::{GraphicsState, HostPipeline};
use crate::draw::steps::Steps;
use crate::object::This;

/// What a host pipeline is made from, and the host pipeline once made.
pub(crate) struct Pending {
    shaders: Vec<Arc<Shader>>,
    pub(crate) graphics: Option<Box<GraphicsState>>,
    queue_state: AtomicU8,
    made: OnceLock<Option<HostPipeline>>,
    /// C4STEPS: what a bind of the pipeline has to set (`crate::draw`'s `steps`), laid out at its first bind; none for
    /// one that is bound by its stages.
    steps: OnceLock<Option<Steps>>,
    /// What identifies it across runs (shader containers and state).
    key: String,
    /// The frame a draw or dispatch first asked for it in ([`first_ask`]).
    asked: AtomicU64,
    /// It was made with nothing asking for it and released
    /// ([`Pending::make`]): the title's creation of it queues it no more
    /// ([`queue`]), the first draw or dispatch with it does.
    warmed: AtomicBool,
    /// C3ERRORS round 9: a draw of an earlier run asked for it, and
    /// `LARP_PIPELINES_KEEP_DRAWN` is on (the default): kept once made, as if asked
    /// ([`keeps_drawn`]).
    keep: AtomicBool,
    /// C3HITCH 2: queued and kept because a pipeline sharing its group's shader was asked
    /// for and not made ([`siblings_of`]).
    prefetched: AtomicBool,
    /// C3COLD: counted in [`TO_COMPILE`] while it is queued or being made.
    to_compile: AtomicBool,
    /// C3OPEN: its programs were said to be left out as asked ([`HostPipeline::say_left_out`]).
    said_left_out: AtomicBool,
    /// C3OPEN: a worker makes it ahead ([`others_ahead`]) and no draw has asked: counted in
    /// [`AHEAD_NOW`] alone ([`asked_meanwhile`]).
    ahead: AtomicBool,
    /// C3OPEN: a title thread that waited made it ([`make_here`]), for [`FirstWait`]'s line.
    here: AtomicBool,
    /// Draws and dispatches dropped while it was being made: how many, the
    /// first and the last frame ([`note_dropped`]).
    #[cfg(feature = "diagnostics")]
    dropped: Mutex<Option<(u64, u64, u64)>>,
    /// The quad mask variant of this one's pipeline ([`Pending::quad_of`]),
    /// made with its graphics state.
    base: Option<Arc<Pending>>,
    /// C4SECOND: its programs in their second form.
    second: second::Form,
}

// SAFETY: D3D12 objects are free-threaded; the graphics state (whose input
// elements point into its own names) is only read after creation.
unsafe impl Send for Pending {}
// SAFETY: as above.
unsafe impl Sync for Pending {}

impl Pending {
    pub(crate) fn new(shaders: Vec<Arc<Shader>>, graphics: Option<Box<GraphicsState>>) -> Pending {
        let key = key_of(shaders.iter().map(|s| (s.stage, s.hash.as_str())), graphics.as_deref());
        Pending {
            shaders,
            graphics,
            queue_state: AtomicU8::new(NOT_QUEUED),
            made: OnceLock::new(),
            steps: OnceLock::new(),
            key,
            asked: AtomicU64::new(u64::MAX),
            warmed: AtomicBool::new(false),
            keep: AtomicBool::new(false),
            prefetched: AtomicBool::new(false),
            to_compile: AtomicBool::new(false),
            said_left_out: AtomicBool::new(false),
            ahead: AtomicBool::new(false),
            here: AtomicBool::new(false),
            #[cfg(feature = "diagnostics")]
            dropped: Mutex::new(None),
            base: None,
            second: Default::default(),
        }
    }

    /// What the quad mask variant of `base`'s host pipeline is made from
    /// (`super::quad_pipeline`): the same shaders and graphics state, and a key
    /// of its own.
    pub(crate) fn quad_of(base: &Arc<Pending>) -> Pending {
        Pending {
            shaders: base.shaders.clone(),
            graphics: None,
            queue_state: AtomicU8::new(NOT_QUEUED),
            made: OnceLock::new(),
            steps: OnceLock::new(),
            key: quad_key(&base.key),
            asked: AtomicU64::new(u64::MAX),
            warmed: AtomicBool::new(false),
            keep: AtomicBool::new(false),
            prefetched: AtomicBool::new(false),
            to_compile: AtomicBool::new(false),
            said_left_out: AtomicBool::new(false),
            ahead: AtomicBool::new(false),
            here: AtomicBool::new(false),
            #[cfg(feature = "diagnostics")]
            dropped: Mutex::new(None),
            base: Some(base.clone()),
            second: Default::default(),
        }
    }

    /// C3CPU (docs/topics/pipelines.md "The quad sample mask"): whether its pixel program takes
    /// the quad sample mask itself, so that no variant of it is made. Told without a translation.
    pub(crate) fn masks_itself(&self) -> bool {
        self.graphics.as_ref().is_some_and(|g| g.enables_all_samples()) && self.shaders.iter().any(|s| s.masks_itself())
    }

    /// C3RAW: the pipeline, once made; asks for nothing.
    pub(crate) fn made(&self) -> Option<&HostPipeline> {
        self.made.get()?.as_ref()
    }

    /// What identifies it across runs ([`key_of`]).
    pub(crate) fn key(&self) -> &str {
        &self.key
    }

    /// C3COLD: its key on every PC (`super::seed`): this host's may name the format that
    /// stands in for a target's here and not elsewhere (`GraphicsState::describe_anywhere`).
    fn key_anywhere(&self) -> std::borrow::Cow<'_, str> {
        use std::borrow::Cow;
        match &self.base {
            Some(base) => match base.key_anywhere() {
                Cow::Borrowed(_) => Cow::Borrowed(&self.key),
                Cow::Owned(key) => Cow::Owned(quad_key(&key)),
            },
            None => match self.graphics.as_ref().and_then(|g| g.describe_anywhere()) {
                Some(state) => Cow::Owned(key_text(self.shaders.iter().map(|s| (s.stage, s.hash.as_str())), &state)),
                None => Cow::Borrowed(&self.key),
            },
        }
    }

    /// Makes the host pipeline, and keeps it if it is a compute pipeline,
    /// if a draw has asked for it or if it cannot be made (which is kept
    /// as the answer); a graphics pipeline nothing has asked for is
    /// released, its blob on disk, and stands as not queued again. That
    /// choice is made under the queue's lock, where a first ask queues it
    /// ([`start`]): an ask before the choice is seen by it, and one after
    /// finds the pipeline not queued.
    ///
    /// C3OPEN: one made `ahead` ([`others_ahead`]) is created with its blob on disk too, for the
    /// code the driver then keeps, and released as the others are. Whether it had its blob, and
    /// `None` if it could not be made.
    fn make(&self, ahead: bool) -> Option<bool> {
        if self.made.get().is_some() {
            return None;
        }
        let set = set_of(self);
        let host = || {
            if let Some(set) = set {
                set.creating.fetch_add(1, Ordering::Relaxed);
            }
            let made = match &self.base {
                None => HostPipeline::new(&self.shaders, self.graphics.as_deref(), false),
                Some(base) => {
                    let made = HostPipeline::new(&self.shaders, base.graphics.as_deref(), true);
                    if let Some(p) = &made {
                        tracing::debug!(shaders = ?self.shaders, pixel_stage_added = p.quad_stage, "quad mask variant: made");
                        #[cfg(feature = "diagnostics")]
                        crate::draw::quad_variant_made(p.quad_stage);
                    }
                    made
                }
            };
            if let Some(set) = set {
                if made.is_some() {
                    set.created.store(true, Ordering::Relaxed);
                }
                set.creating.fetch_sub(1, Ordering::Relaxed);
            }
            made
        };
        // A graphics pipeline nothing has asked for is made only for its
        // blob (released below), so not at all when its blob is there
        // already (`super::blobs::unless_on_disk`): at a start after the
        // first, the listed ones were all read and created from their blobs
        // and released again, 102,687 in 43 to 47 s of the menu's hold
        // (two runs: 17 GB of blobs read). A draw asking for it
        // since makes it now; one asking later finds it released.
        // C3ERRORS round 9: one an earlier run drew with is kept as if
        // asked, with `LARP_PIPELINES_KEEP_DRAWN` ([`keeps_drawn`]).
        let kept_drawn = self.keep.load(Ordering::Relaxed);
        let warming = !self.computes() && self.asked.load(Ordering::Relaxed) == u64::MAX && !kept_drawn;
        // C3NORT: nor is it made anew for the places of its samplers (`super::blobs::older_serves`).
        // C3OPEN: one made ahead is, so that what the driver keeps of it has the right places.
        let older = !self.computes() && !kept_drawn && !ahead;
        // C3COLD: known to have it by the title's description alone (`super::ready`), or
        // found out, and known from then on. (What is known can be a blob of the older name, so for
        // one made ahead it is found out.)
        let (mut made, passed) = if warming && !ahead && super::ready::has(&self.key) {
            (None, true)
        } else {
            let (made, passed) = super::blobs::older_serves(older, || super::blobs::unless_on_disk(warming, host));
            if passed || made.is_some() {
                super::ready::note(&self.key, &super::blobs::last_name());
            }
            (made, passed)
        };
        if passed {
            if !ahead && !self.stays(kept_drawn) {
                let (lock, done) = &DONE;
                let _held = lock.lock().unwrap_or_else(|e| e.into_inner());
                done.notify_all();
                return Some(true);
            }
            made = super::blobs::older_serves(older, host);
        }
        let had_blob = made.is_some().then_some(passed);
        let compute = made.is_some() && self.computes();
        let keep = made.is_none() || compute || self.stays(kept_drawn);
        if keep {
            let kept = if compute { &KEPT_COMPUTE } else { &KEPT_FOR_DRAWS };
            kept.fetch_add(u64::from(made.is_some()), Ordering::Relaxed);
            if kept_drawn && self.asked.load(Ordering::Relaxed) == u64::MAX {
                KEPT_DRAWN.fetch_add(u64::from(made.is_some()), Ordering::Relaxed);
            }
            let _ = self.made.set(made);
        } else {
            RELEASED.fetch_add(1, Ordering::Relaxed);
            drop(made);
        }
        {
            let (lock, done) = &DONE;
            let _held = lock.lock().unwrap_or_else(|e| e.into_inner());
            done.notify_all();
        }
        #[cfg(feature = "diagnostics")]
        if let Some((count, first, last)) = self.dropped.lock().unwrap_or_else(|e| e.into_inner()).take() {
            tracing::debug!(
                count,
                first,
                last,
                shaders = %self.named(),
                "pipeline: made after draws or dispatches with it were dropped while it was being made"
            );
        }
        had_blob
    }

    /// [`Pending::make`]'s choice, under the queue's lock: whether it is kept once made, because a
    /// draw has asked for it (or one of an earlier run did, `kept_drawn`); else it stands as not
    /// queued again.
    fn stays(&self, kept_drawn: bool) -> bool {
        let _queue = QUEUE.lock().unwrap_or_else(|e| e.into_inner());
        // (Read again: one of its miss's siblings can be marked while it is made ahead, which nothing queues then.)
        let asked = self.asked.load(Ordering::Relaxed) != u64::MAX || kept_drawn || self.keep.load(Ordering::Relaxed);
        if !asked {
            self.warmed.store(true, Ordering::Relaxed);
            self.queue_state.store(NOT_QUEUED, Ordering::Relaxed);
        }
        asked
    }

    /// Its programs, each by the start of its hash: what tells one set of programs from another.
    fn programs(&self) -> Vec<u64> {
        self.shaders.iter().filter_map(|s| super::seed::short(&s.hash)).collect()
    }

    /// Whether it is a compute pipeline.
    fn computes(&self) -> bool {
        matches!(self.shaders.as_slice(), [only] if only.stage == "compute")
    }

    /// Whether what a draw or dispatch with it would have written can be
    /// lost for good when it is dropped ([`wait_lasting`]): a dispatch's
    /// results are read by later passes and frames, and the title's
    /// decoration bake draws its characters' skin once, while it loads.
    fn lasting(&self) -> bool {
        self.computes()
            || self.shaders.iter().any(|s| crate::draw::BAKE_PIXEL_SHADERS.contains(&s.hash.as_str()))
    }

    /// Its shaders with the title's names for them, from their containers
    /// (diagnostics).
    #[cfg(feature = "diagnostics")]
    fn named(&self) -> String {
        let named: Vec<String> = self
            .shaders
            .iter()
            .map(|s| format!("{} {} {}", s.stage, s.hash, entry_name(&s.container).unwrap_or("?")))
            .collect();
        named.join(", ")
    }
}

/// What identifies a title pipeline across runs: its shaders, by stage and
/// container hash, and all its graphics state holds.
pub(crate) fn key_of<'a>(shaders: impl Iterator<Item = (&'a str, &'a str)>, graphics: Option<&GraphicsState>) -> String {
    key_text(shaders, &graphics.map(|g| g.describe()).unwrap_or_default())
}

/// [`key_of`] for a graphics state as its description has it.
pub(super) fn key_text<'a>(shaders: impl Iterator<Item = (&'a str, &'a str)>, state: &str) -> String {
    let mut key = blake3::Hasher::new();
    for (stage, hash) in shaders {
        key.update(stage.as_bytes());
        key.update(hash.as_bytes());
    }
    key.update(state.as_bytes());
    key.finalize().to_hex()[..32].to_owned()
}

/// The title's name of a shader (`PS_<name>_<hash>_Wrapped`), as its
/// container holds it (diagnostics).
#[cfg(feature = "diagnostics")]
fn entry_name(container: &[u8]) -> Option<&str> {
    const END: &[u8] = b"_Wrapped";
    let end = container.windows(END.len()).position(|w| w == END)? + END.len();
    let start = container[..end]
        .iter()
        .rposition(|b| !(b.is_ascii_alphanumeric() || *b == b'_'))
        .map_or(0, |i| i + 1);
    std::str::from_utf8(&container[start..end]).ok()
}

/// A draw or dispatch with `p` was dropped while it was being made
/// (diagnostics): its first such drop is said at once, with the shaders'
/// names; how many there were, and in which frames, when it is made. (The
/// frame lines' counts of drops by reason cover one second in five.)
#[cfg(feature = "diagnostics")]
pub(crate) fn note_dropped(p: &Pending) {
    let frame = crate::frame::current();
    let mut dropped = p.dropped.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((count, _, last)) = dropped.as_mut() {
        *count += 1;
        *last = frame;
        return;
    }
    *dropped = Some((1, frame, frame));
    drop(dropped);
    tracing::debug!(
        frame,
        lasting = p.lasting(),
        shaders = %p.named(),
        "pipeline: a draw or dispatch dropped while it is being made (the first with this pipeline)"
    );
}

/// C3SHAD: here and not in `pipeline.rs`, whose text the index of finished pipelines is keyed to (`ready.rs` `tag`):
/// a line more there throws every player's index away, three minutes at their next start (run c3shad10).
impl HostPipeline {
    /// The programs of the title's pipeline `this`, and why a call of it is dropped before it reaches the host, if it is
    /// (else the caller's own reason holds): the once-said warning of a dropped indirect execution. (One left out as asked
    /// is no drop: [`HostPipeline::skipped_as_asked`].)
    pub(crate) fn left_out(this: super::This) -> (String, Option<String>) {
        if this.is_null() {
            return ("none".into(), Some("no pipeline set".into()));
        }
        let p = super::pipeline(this);
        let names: Vec<&str> = p.shaders.iter().map(|s| s.hash.as_str()).collect();
        let why = if p.builder {
            Some("the structure builder's: the card builds its structures itself".into())
        } else {
            missing(&p.host).map(|why| format!("no host pipeline: {why}"))
        };
        (names.join("+"), why)
    }

    /// C3OPEN: those made ahead so far ([`others_ahead`]), which no frame waited for, and the
    /// microseconds that took: the stall watch counts them apart (`crate::stall`).
    pub(crate) fn made_ahead() -> [u64; 2] {
        let c = |i: usize| AHEAD[i].load(Ordering::Relaxed);
        [c(AHEAD_LOADED) + c(AHEAD_COMPILED), c(AHEAD_US)]
    }

    /// C3OPEN: whether a call of the title's pipeline `this` that did not run was left out because
    /// `LARP_SKIP_PIPELINES` asks for it now ([`asked_out`]). For every other reason, no pipeline set included, it is a drop.
    pub(crate) fn skipped_as_asked(this: super::This) -> bool {
        #[cfg(feature = "monitors")] // C3LIVE
        if Self::out_now(this) {
            return true;
        }
        !this.is_null()
            && asked_out(
                super::skips(),
                crate::nort::bench_pass_now(),
                crate::shader_replace::world_since_ms(),
                &super::pipeline(this).shaders,
            )
    }

    /// C3OPEN: says the programs of `this`, a call of which was left out as asked, so a run's own log names what the
    /// switch took from its picture: once a pipeline, with no lock (the title's threads come here at each such call).
    pub(crate) fn say_left_out(this: super::This) {
        if !this.is_null() && !super::pipeline(this).host.said_left_out.swap(true, Ordering::Relaxed) {
            let (programs, _) = Self::left_out(this);
            tracing::info!(
                programs,
                "LARP_SKIP_PIPELINES: a pipeline's work is left out as asked (said once per pipeline)"
            );
        }
    }
}

/// C3OPEN: whether `skips` names one of `programs` in bench pass `pass` (0: none under way) or `since` ms from the
/// world's first frame: the answer of `super::skipped_shader`, with the switch as an argument and nothing said.
fn asked_out(skips: &super::Skips, pass: u32, since: Option<u64>, programs: &[Arc<Shader>]) -> bool {
    let asked = match skips {
        super::Skips::Cycle(..) => skips.of_window(skips.window(since)),
        _ => skips.of_pass(pass),
    };
    programs.iter().any(|program| asked.contains(&program.hash))
}

/// C3OPEN: says the plain form of `LARP_SKIP_PIPELINES`, at the title's first pipeline (the bench passes and the cycle
/// say theirs as they come): a play had it on with no line to tell, and what it left out read as a fault.
fn say_skipped_for_good() {
    if let super::Skips::Always(programs) = super::skips()
        && !programs.is_empty()
    {
        tracing::info!(
            programs = programs.join(", "),
            "LARP_SKIP_PIPELINES: these programs' pipelines are not made, their draws and dispatches left out, as asked"
        );
    }
}

/// Why a pipeline has no host pipeline: its shaders that do
/// not translate, else "refused" or "being made"; `None` if it has one.
pub(crate) fn missing(p: &Pending) -> Option<String> {
    match p.made.get() {
        Some(Some(_)) => None,
        None => Some("being made".into()),
        Some(None) => {
            let failed: Vec<String> = p
                .shaders
                .iter()
                .filter(|s| matches!(s.translated.get(), Some(None)))
                .map(|s| format!("{} {}", s.stage, s.hash))
                .collect();
            Some(if failed.is_empty() {
                format!("refused {:?}", p.shaders)
            } else {
                failed.join(" + ")
            })
        }
    }
}

/// Graphics pipelines kept for the draws that asked for them, compute
/// pipelines (all kept), and the graphics pipelines released as soon as
/// made because nothing had asked ([`Pending::make`]).
static KEPT_FOR_DRAWS: AtomicU64 = AtomicU64::new(0);
static KEPT_COMPUTE: AtomicU64 = AtomicU64::new(0);
static RELEASED: AtomicU64 = AtomicU64::new(0);
/// C3ERRORS round 9: of [`KEPT_FOR_DRAWS`], those kept before any draw
/// of this run asked because one of an earlier run did ([`keeps_drawn`]).
static KEPT_DRAWN: AtomicU64 = AtomicU64::new(0);

// C3ERRORS round 9 (docs/topics/core3-additions.md "Errors (C3ERRORS)"):
// a graphics pipeline made ahead is released ([`Pending::make`]) and made
// again from its blob at its first draw, on the drawing title thread. That
// was to take milliseconds; the long world frames' windows show hundreds a
// pipeline (c3bench12 260 s: about 10 created from their blobs by title
// threads in 5.3 s, beside a 2026.6 ms frame; c3bench9 272 s: 2 in 0.93 s
// beside a 960 ms one). The fix candidate: the graphics pipelines a draw of
// an earlier run asked for (`super::created::drawn`, written by every run)
// are kept once made at the start, as if asked, so a route driven before
// makes none at its draws.
// C3HITCH: on by default (`LARP_PIPELINES_KEEP_DRAWN=0` off). The play
// session of 2026-12-06 13:06 had 50 world frames of 500 ms or more
// (`stalls.log`), 41 of them with title threads loading pipelines from
// their blobs (450-600 ms a load when said) and 6 more making one; c3bench13 says such loads 868 and 885 ms,
// where most take 5-10 ms (its sixty windows' `pso_ms / pso_loaded`).

/// Whether the drawn pipelines of earlier runs are kept (on unless
/// `LARP_PIPELINES_KEEP_DRAWN=0`), and their keys.
fn keeps_drawn() -> Option<&'static HashSet<String>> {
    static DRAWN: OnceLock<Option<HashSet<String>>> = OnceLock::new();
    DRAWN
        .get_or_init(|| {
            let on = std::env::var("LARP_PIPELINES_KEEP_DRAWN").map_or(true, |v| v != "0");
            on.then(|| {
                let drawn = super::created::drawn();
                tracing::info!(
                    drawn = drawn.len(),
                    "pipelines: those a draw of an earlier run asked for are kept once made (LARP_PIPELINES_KEEP_DRAWN)"
                );
                drawn
            })
        })
        .as_ref()
}

// C3HITCH 2 (docs/topics/core3-additions.md "Errors"): the play of 2026-12-06 14:37,
// with the drawn pipelines kept, still had world frames held by title threads loading pipelines
// from their blobs, one at a time at each draw (59 in 908 ms in one frame). A graphics pipeline
// asked for and not made (a miss) queues the released ones of its group (the same vertex or mesh
// shader) for the workers, kept once made, so the group's other passes and states are made
// before their own draws ask.
// The census of the user's lists (`created::sibling_census`, 86,001 graphics pipelines, 2,732
// drawn): grouped by the vertex or mesh shader, 1,395 drawn ones had a drawn sibling before them
// in the drawn list's order (51 %), 13,645 pipelines in the drawn groups (20 % drawn); by the
// pixel shader 699 of 2,250 (31 %), 7,882 (35 %).

/// What a graphics pipeline's siblings share: its vertex or mesh shader.
fn sibling_group(shaders: &[Arc<Shader>]) -> Option<&str> {
    shaders.iter().find(|s| s.stage != "pixel").map(|s| s.hash.as_str())
}

/// Siblings queued at most in a run, and from one group (`LARP_PIPELINES_SIBLINGS`: the run's
/// most, 0 off).
const SIBLINGS_MAX: usize = 12_000;
const SIBLINGS_GROUP_MAX: usize = 256;

/// [`SIBLING_COUNTS`]: misses, siblings queued, made in time (asked when made), late (asked
/// before), groups queued.
const SIB_MISSES: usize = 0;
const SIB_QUEUED: usize = 1;
const SIB_HIT: usize = 2;
const SIB_LATE: usize = 3;
const SIB_GROUPS: usize = 4;
static SIBLING_COUNTS: [AtomicU64; 5] = [const { AtomicU64::new(0) }; 5];

/// Hands the miss `p` to the siblings' thread, which queues its group's unasked pipelines.
fn siblings_of(p: &Arc<Pending>) {
    static TX: OnceLock<Option<std::sync::mpsc::Sender<Arc<Pending>>>> = OnceLock::new();
    let tx = TX.get_or_init(|| {
        let most = std::env::var("LARP_PIPELINES_SIBLINGS").ok().and_then(|v| v.trim().parse().ok()).unwrap_or(SIBLINGS_MAX);
        tracing::info!(most, per_group = SIBLINGS_GROUP_MAX, "pipelines: a miss queues its siblings, kept once made (C3HITCH 2; LARP_PIPELINES_SIBLINGS=0 off)");
        if most == 0 {
            return None;
        }
        let (tx, rx) = std::sync::mpsc::channel::<Arc<Pending>>();
        let spawned = std::thread::Builder::new().name("larp-pipelines-siblings".into()).spawn(move || {
            // SAFETY: a plain call on our own thread.
            unsafe {
                use windows::Win32::System::Threading::*;
                let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_BELOW_NORMAL);
            }
            let mut groups: Option<HashMap<String, Vec<Arc<Pending>>>> = None;
            let mut done: HashSet<String> = HashSet::new();
            let mut queued = 0usize;
            let mut said = Instant::now();
            loop {
                let got = rx.recv_timeout(Duration::from_secs(30));
                if said.elapsed() >= Duration::from_secs(30) {
                    said = Instant::now();
                    say_siblings();
                    super::blobs::say_counts();
                }
                let p = match got {
                    Ok(p) => p,
                    Err(std::sync::mpsc::RecvTimeoutError::Timeout) => continue,
                    Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => return,
                };
                let Some(group) = sibling_group(&p.shaders) else { continue };
                // Groups only once every listed pipeline is in `SHARED` ([`listed`]).
                if queued >= most || !LISTED_QUEUED.load(Ordering::Relaxed) || !done.insert(group.to_owned()) {
                    continue;
                }
                // The groups from every pipeline there is, at the first miss (the world's
                // pipelines are all created by then).
                let groups = groups.get_or_insert_with(|| {
                    let all: Vec<Arc<Pending>> =
                        SHARED.lock().unwrap_or_else(|e| e.into_inner()).as_ref().map(|m| m.values().cloned().collect()).unwrap_or_default();
                    let mut by: HashMap<String, Vec<Arc<Pending>>> = HashMap::new();
                    for q in all.into_iter().filter(|q| !q.computes() && q.base.is_none()) {
                        if let Some(g) = sibling_group(&q.shaders) {
                            by.entry(g.to_owned()).or_default().push(q);
                        }
                    }
                    by
                });
                let Some(members) = groups.get(group) else { continue };
                let mut here = 0;
                for q in members {
                    if here >= SIBLINGS_GROUP_MAX || queued >= most {
                        break;
                    }
                    if q.made.get().is_some() || q.asked.load(Ordering::Relaxed) != u64::MAX || Arc::ptr_eq(q, &p) {
                        continue;
                    }
                    if super::skipped_for_making(&q.shaders).is_some() || q.shaders.is_empty() {
                        continue;
                    }
                    q.keep.store(true, Ordering::Relaxed);
                    q.prefetched.store(true, Ordering::Relaxed);
                    start(q, QUEUED);
                    here += 1;
                    queued += 1;
                }
                SIBLING_COUNTS[SIB_QUEUED].fetch_add(here as u64, Ordering::Relaxed);
                SIBLING_COUNTS[SIB_GROUPS].fetch_add(1, Ordering::Relaxed);
            }
        });
        match spawned {
            Ok(_) => Some(tx),
            Err(e) => {
                tracing::warn!(error = %e, "pipelines: no thread for the siblings of misses");
                None
            }
        }
    });
    if let Some(tx) = tx {
        let _ = tx.send(p.clone());
    }
}

/// The siblings' line (every 30 s from the first miss): the counter C3HITCH 2 moves is
/// `title_thread_makes` per minute in the world against the run before, with `in_time` near
/// `queued`.
fn say_siblings() {
    let c = |i: usize| SIBLING_COUNTS[i].load(Ordering::Relaxed);
    tracing::info!(
        misses = c(SIB_MISSES),
        groups = c(SIB_GROUPS),
        queued = c(SIB_QUEUED),
        in_time = c(SIB_HIT),
        late = c(SIB_LATE),
        title_thread_makes = MADE_HERE.load(Ordering::Relaxed),
        "pipelines: siblings of misses (C3HITCH 2): asked and not made, their groups' unasked ones queued and kept, \
         of those asked for since when made and before"
    );
}

/// C3COLD: those of them this PC's own list does not have, kept because the program's seed
/// names them (`super::seed`).
static KEPT_SEEDED: AtomicU64 = AtomicU64::new(0);

/// Whether `p` is kept once made, as if a draw had asked: one of an earlier run did on this PC
/// ([`keeps_drawn`]), or on the one the seed is from.
fn keeps(p: &Pending) -> bool {
    static SEED: OnceLock<HashSet<u64>> = OnceLock::new();
    let Some(drawn) = keeps_drawn().filter(|_| !p.computes()) else { return false };
    if drawn.contains(&p.key) {
        return true;
    }
    let seeded = super::seed::short(&p.key_anywhere()).is_some_and(|key| SEED.get_or_init(super::seed::drawn).contains(&key));
    KEPT_SEEDED.fetch_add(u64::from(seeded), Ordering::Relaxed);
    seeded
}

/// Signalled whenever a worker has made a pipeline.
static DONE: (Mutex<()>, Condvar) = (Mutex::new(()), Condvar::new());

/// Waiting allowed per title frame, over all threads.
const WAIT_BUDGET: Duration = Duration::from_millis(500);

/// Pipelines queued and not made yet.
static WAITING: AtomicU64 = AtomicU64::new(0);

/// C3COLD: those of them not known to have their blob on disk (`super::ready`): the host may
/// have to compile them. The title is held at its menu for these ([`holding_input`]); the others
/// are only loaded, behind its loading screen.
static TO_COMPILE: AtomicU64 = AtomicU64::new(0);

/// C4STEPS: the steps of `p`, the host pipeline (or its quad mask variant) of the title's pipeline `this`; none if it
/// is neither (a pipeline of the layer's own in its place) or has none.
pub(crate) fn steps_of<'a>(this: This, p: &HostPipeline) -> Option<&'a Steps> {
    if this.is_null() {
        return None;
    }
    let title: &'a super::Pipeline = super::pipeline(this);
    let of = |q: &'a Arc<Pending>| match q.made() {
        Some(made) if std::ptr::eq(made, p) => Some(q.steps.get_or_init(|| crate::draw::steps::lay(made)).as_ref()),
        _ => None,
    };
    of(&title.host).or_else(|| title.quad.get().and_then(of)).or_else(|| title.host.second.steps(p)).flatten()
}

/// C4STEPS: the title set the pipeline `this`: what [`steps_of`] reads first at the draw is asked for.
pub(crate) fn ahead(this: This) {
    use core::arch::x86_64::{_MM_HINT_T0, _mm_prefetch};
    if this.is_null() {
        return;
    }
    let host = Arc::as_ptr(&super::pipeline(this).host);
    // SAFETY: hints, at addresses in a live object.
    unsafe {
        _mm_prefetch::<_MM_HINT_T0>((&raw const (*host).steps).cast());
        _mm_prefetch::<_MM_HINT_T0>((&raw const (*host).made).cast());
    }
}

/// Pipelines queued and not made yet (for the frame line).
pub(crate) fn waiting() -> u64 {
    WAITING.load(Ordering::Relaxed)
}

/// The host pipeline if it is made (or is made within the frame's budget);
/// queues it on first use.
pub(crate) fn ready(p: &Arc<Pending>) -> Option<&HostPipeline> {
    let frame = crate::frame::current();
    let first = p.asked.load(Ordering::Relaxed) == u64::MAX
        && p.asked.compare_exchange(u64::MAX, frame, Ordering::Relaxed, Ordering::Relaxed).is_ok();
    if first {
        if let Some(base) = &p.base {
            // The next start makes the variant with its pipeline ([`listed`]).
            super::created::note_quad(&base.key);
        }
        // C3ERRORS round 9: the next start can keep it ([`keeps_drawn`]).
        if !p.computes() {
            super::created::note_drawn(&p.key);
            // C3HITCH 2: one a sibling's miss queued, made in time or not; and a miss
            // queues its own siblings.
            if p.prefetched.load(Ordering::Relaxed) {
                SIBLING_COUNTS[if p.made.get().is_some() { SIB_HIT } else { SIB_LATE }].fetch_add(1, Ordering::Relaxed);
            }
            if p.made.get().is_none() && p.base.is_none() {
                SIBLING_COUNTS[SIB_MISSES].fetch_add(1, Ordering::Relaxed);
                siblings_of(p);
            }
        }
    }
    if p.made.get().is_none() {
        let first = first.then(|| FirstWait::of(p));
        start(p, REQUESTED);
        if waits_for_all() {
            wait_for(p, frame);
        } else {
            wait(p, frame);
            if p.made.get().is_none() && p.lasting() && p.asked.load(Ordering::Relaxed) == frame {
                wait_lasting(p, frame);
            }
        }
        if let Some(first) = first {
            first.ended(p, frame);
        }
    }
    Some(second::of(p, p.made.get()?.as_ref()?))
}

/// C3OPEN (docs/topics/pipelines.md "One of each other set, ahead"): what the driver was given
/// of a set of programs in this run ([`set_of`]).
struct Set {
    /// Which set ([`set_of`]'s number); 0 while the place is free.
    of: AtomicU64,
    /// One of its pipelines was created, from its blob or anew: the driver has its code.
    created: AtomicBool,
    /// Those being created now.
    creating: AtomicU64,
}

/// The sets by their number, never locked, as the title's threads ask here. The title has some
/// 15,000 and the quad mask variants no more than that again, so half of the places stay free.
static SETS: [Set; 1 << 16] =
    [const { Set { of: AtomicU64::new(0), created: AtomicBool::new(false), creating: AtomicU64::new(0) } }; 1 << 16];

/// The place of `p`'s set of programs (a quad mask variant has a pixel program of its own); `None`
/// only if all are taken.
fn set_of(p: &Pending) -> Option<&'static Set> {
    let mix = |h: u64, program: u64| (h.rotate_left(5) ^ program).wrapping_mul(0x517c_c1b7_2722_0a95);
    let set = p.programs().into_iter().fold(1 + u64::from(p.base.is_some()), mix) | 1;
    let from = (set >> 48) as usize;
    (0..SETS.len()).map(|i| &SETS[(from + i) % SETS.len()]).find(|place| {
        let there = place.of.load(Ordering::Relaxed);
        there == set
            || (there == 0
                && place.of.compare_exchange(0, set, Ordering::Relaxed, Ordering::Relaxed).map_or_else(|now| now == set, |_| true))
    })
}

/// C3OPEN: a first draw or dispatch that finds its pipeline not made, as it stood before the
/// wait. What it costs is to depend on whether the driver had the code of its programs, not on its
/// blob: each wait is counted by that ([`FIRST_DRAWS`]), and one of [`FirstWait::SAID_MS`] or more
/// is said.
struct FirstWait {
    began: Instant,
    /// The driver was given one of its set in this run.
    set_loaded: bool,
    /// Others of its set being created, and of any set being made ([`making_now`]).
    same_set: u64,
    making: u64,
    /// A worker was making it ahead.
    ahead: bool,
}

/// The first draws that waited, by whether their set was loaded before; then the quad mask
/// variants' and the dispatches', which are not made ahead. How many, those of 100 ms or more, and
/// the longest's ms.
static FIRST_DRAWS: [[AtomicU64; 3]; 3] = [const { [const { AtomicU64::new(0) }; 3] }; 3];

impl FirstWait {
    const SAID_MS: u64 = 50;

    fn of(p: &Pending) -> FirstWait {
        let set = set_of(p);
        let ahead = p.ahead.load(Ordering::Relaxed);
        let itself = p.queue_state.load(Ordering::Relaxed) == MAKING;
        FirstWait {
            began: Instant::now(),
            set_loaded: set.is_some_and(|s| s.created.load(Ordering::Relaxed)),
            same_set: set.map_or(0, |s| s.creating.load(Ordering::Relaxed).saturating_sub(u64::from(itself))),
            making: making_now().saturating_sub(u64::from(itself && !ahead)),
            ahead,
        }
    }

    fn ended(self, p: &Pending, frame: u64) {
        let ms = self.began.elapsed().as_millis() as u64;
        let kind = if p.base.is_some() || p.computes() { 2 } else { usize::from(!self.set_loaded) };
        let [n, over, longest] = &FIRST_DRAWS[kind];
        n.fetch_add(1, Ordering::Relaxed);
        over.fetch_add(u64::from(ms >= 100), Ordering::Relaxed);
        longest.fetch_max(ms, Ordering::Relaxed);
        if ms < Self::SAID_MS {
            return;
        }
        tracing::info!(
            key = %p.key,
            programs = ?p.shaders,
            quad_mask_variant = p.base.is_some(),
            ms,
            made_by = if p.here.load(Ordering::Relaxed) { "title thread" } else { "worker" },
            set_loaded_before = self.set_loaded,
            same_set_running = self.same_set,
            others_being_made = self.making,
            prefetched = p.prefetched.load(Ordering::Relaxed),
            being_made_ahead = self.ahead,
            frame,
            "pipelines: a first draw waited"
        );
    }
}

/// The first draws' figures since the start ([`FIRST_DRAWS`]), if one waited since the last time.
fn say_first_draws() {
    static SAID: AtomicU64 = AtomicU64::new(0);
    let c = |kind: usize, i: usize| FIRST_DRAWS[kind][i].load(Ordering::Relaxed);
    let all: u64 = (0..3).map(|kind| c(kind, 0)).sum();
    if SAID.swap(all, Ordering::Relaxed) == all {
        return;
    }
    let figures = |kind: usize| format!("n={} over_100ms={} longest_ms={}", c(kind, 0), c(kind, 1), c(kind, 2));
    tracing::info!(
        "pipelines: first draws that waited: set_loaded {} | set_not_loaded {} | quad_or_compute {}",
        figures(0),
        figures(1),
        figures(2)
    );
}

/// Whether a draw or dispatch whose pipeline is being made waits for it,
/// however long that takes: nothing is dropped for a pipeline that is
/// being made. On where the title's watchdog can be fed
/// ([`feed_watchdog_at`]: this build of the title); otherwise the frame's
/// budget ([`wait`]) and the waits past it ([`wait_lasting`]).
///
/// Two cold runs dropped the first frames of work the title
/// sets up once and then carries from frame to frame (hair strands, the
/// sky's and the lights' caches), and stayed wrong minutes after every
/// pipeline was made (hair broken, the scene darker); a warm run,
/// same build, dropped almost nothing and was right. A warm run's late
/// pipeline is rare (18 first drops in all of it) and costs one load or
/// compile (a tenth of a second mostly; graphics ones are made on the
/// waiting thread), so it is waited for too.
fn waits_for_all() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        let on = HEARTBEAT.load(Ordering::Relaxed) != 0;
        tracing::info!(
            on,
            "pipelines: draws and dispatches wait for every pipeline being made, however long (where the title's \
             watchdog is fed)"
        );
        on
    })
}

/// The title's watchdog heartbeat (0: not known for this build).
static HEARTBEAT: AtomicUsize = AtomicUsize::new(0);

/// The title's watchdog heartbeat is at `at` (`larp_loader::watchdog_heartbeat`).
pub(crate) fn feed_watchdog_at(at: usize) {
    HEARTBEAT.store(at, Ordering::Relaxed);
    feeder();
}

/// Whether the watchdog is fed for the whole run and not only while a title
/// thread waits for a pipeline: with GPU-based validation on
/// (`LARP_D3D12_GBV` with the debug layer; `crate::host`). Validation
/// patches every shader, a pipeline's first use then takes a third of a
/// second to a second with no title thread in [`wait_for`], and the
/// world's first frame outlasts the watchdog's 30 seconds (one run
/// was ended by the watchdog). A frame's time under validation
/// says nothing the watchdog should judge.
fn feeds_always() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        std::env::var_os("LARP_D3D12_DEBUG").is_some()
            && std::env::var_os("LARP_D3D12_GBV").is_some()
    })
}

/// Title threads waiting in [`wait_for`] now.
static IN_WAIT: AtomicU64 = AtomicU64::new(0);

/// A stretch of time in which title threads waited for pipelines
/// ([`wait_for`]), from the first wait to the last one's end with less
/// than a second between waits.
struct Episode {
    began: Instant,
    frame: u64,
    /// Library loads and compiles so far when it began, and those made by
    /// title threads ([`MADE_HERE`]).
    made: u64,
    here: u64,
    waits: u64,
    longest: Duration,
    /// When the last wait ended (`None` while one is under way).
    ended: Option<Instant>,
    /// When it was last said while under way ([`tell_episode`]).
    told: Option<Instant>,
}

static EPISODE: Mutex<Option<Episode>> = Mutex::new(None);

/// Library loads and compiles so far, without those made ahead ([`others_ahead`]).
fn made_so_far() -> u64 {
    let all = super::blobs::MADE.load(Ordering::Relaxed) + super::blobs::LOADED.load(Ordering::Relaxed);
    all.saturating_sub(HostPipeline::made_ahead()[0])
}

/// Episodes under a second, and their milliseconds (said in the
/// "host pipelines: all made" line).
static SHORT: [AtomicU64; 2] = [const { AtomicU64::new(0) }; 2];

/// Waits for `p` until it is made: on this thread if no worker has taken
/// it, else until the worker is done. The watchdog is fed meanwhile
/// ([`feeder`]).
///
/// A compute pipeline is made here too, not put at the front of the queue
/// for a worker: in one cold run a thread that waited hid the title's next
/// dispatch, so one pipeline was made at a time (240 compute
/// pipelines, one or two in flight, 7 of the 8 workers idle). With every
/// pipeline queued at creation ([`created`]) the workers are all busy, and
/// a pipeline put at the front waited for one of them to come free; made
/// here, the title's next need is a compiler of its own beside the
/// workers. (The budgeted waits leave compute to the workers: a compile
/// can take many seconds, and those waits can end.)
fn wait_for(p: &Arc<Pending>, frame: u64) {
    let _zone = larp_tracy::zone!("pipeline: wait until made");
    feeder();
    if IN_WAIT.fetch_add(1, Ordering::Relaxed) == 0 {
        let mut episode = EPISODE.lock().unwrap_or_else(|e| e.into_inner());
        match episode.as_mut() {
            Some(e) => e.ended = None,
            None => {
                *episode = Some(Episode {
                    began: Instant::now(),
                    frame,
                    made: made_so_far(),
                    here: MADE_HERE.load(Ordering::Relaxed),
                    waits: 0,
                    longest: Duration::ZERO,
                    ended: None,
                    told: None,
                })
            }
        }
    }
    let started = Instant::now();
    if claim(p) {
        let _noted = crate::stall::doing(crate::stall::Doing::PipelineMake, frame);
        make_here(p);
    } else {
        let _noted = crate::stall::doing(crate::stall::Doing::PipelineWait, frame);
        let (lock, done) = &DONE;
        let mut held = lock.lock().unwrap_or_else(|e| e.into_inner());
        let mut said = Duration::from_secs(60);
        while p.made.get().is_none() {
            held = done.wait_timeout(held, Duration::from_secs(1)).unwrap_or_else(|e| e.into_inner()).0;
            if started.elapsed() >= said {
                said *= 2;
                tracing::warn!(
                    s = started.elapsed().as_secs(),
                    being_made = waiting(),
                    shaders = ?p.shaders,
                    "pipeline: a draw or dispatch is still waiting for it"
                );
            }
        }
    }
    let waited = started.elapsed();
    let mut episode = EPISODE.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(e) = episode.as_mut() {
        e.waits += 1;
        e.longest = e.longest.max(waited);
        if IN_WAIT.fetch_sub(1, Ordering::Relaxed) == 1 {
            e.ended = Some(Instant::now());
        }
    } else {
        IN_WAIT.fetch_sub(1, Ordering::Relaxed);
    }
}

/// Ends the episode if no wait is under way and the last ended a second
/// ago or more: said in a line if it took a second or more.
fn end_episode() {
    let mut episode = EPISODE.lock().unwrap_or_else(|e| e.into_inner());
    let Some(e) = episode.as_ref() else { return };
    let Some(ended) = e.ended else { return };
    if IN_WAIT.load(Ordering::Relaxed) != 0 || ended.elapsed() < Duration::from_secs(1) {
        return;
    }
    let took = ended.duration_since(e.began);
    if took >= Duration::from_secs(1) {
        tracing::debug!(
            frames_begun_meanwhile = crate::frame::current().saturating_sub(e.frame),
            first_frame = e.frame,
            s = format_args!("{:.1}", took.as_secs_f64()),
            pipelines_made_meanwhile = made_so_far().saturating_sub(e.made),
            made_by_title_threads = MADE_HERE.load(Ordering::Relaxed).saturating_sub(e.here),
            waits = e.waits,
            longest_s = format_args!("{:.1}", e.longest.as_secs_f64()),
            still_being_made = waiting(),
            "pipelines: title threads waited for pipelines being made"
        );
    } else {
        SHORT[0].fetch_add(1, Ordering::Relaxed);
        SHORT[1].fetch_add(took.as_millis() as u64, Ordering::Relaxed);
    }
    *episode = None;
}

/// Says an episode under way every 30 s (its end is said by
/// [`end_episode`]; in one run it never ended, and no single wait reached
/// the minute that [`wait_for`] warns at): how long so far, the pipelines
/// made meanwhile (by anyone: loaded or compiled), and who is making what.
fn tell_episode() {
    const EVERY: Duration = Duration::from_secs(30);
    let mut episode = EPISODE.lock().unwrap_or_else(|e| e.into_inner());
    let Some(e) = episode.as_mut() else { return };
    if e.told.unwrap_or(e.began).elapsed() < EVERY {
        return;
    }
    e.told = Some(Instant::now());
    let workers = WORKERS.load(Ordering::Relaxed);
    let busy = BUSY.load(Ordering::Relaxed);
    tracing::debug!(
        s = e.began.elapsed().as_secs(),
        first_frame = e.frame,
        frames_begun_meanwhile = crate::frame::current().saturating_sub(e.frame),
        pipelines_made_meanwhile = made_so_far().saturating_sub(e.made),
        made_by_title_threads = MADE_HERE.load(Ordering::Relaxed).saturating_sub(e.here),
        waits_ended = e.waits,
        title_threads_waiting = IN_WAIT.load(Ordering::Relaxed),
        title_threads_making = HERE_NOW.load(Ordering::Relaxed),
        workers_making = busy,
        workers_idle = workers.saturating_sub(busy),
        being_made = waiting(),
        "pipelines: title threads are waiting for pipelines being made (every 30 s while it lasts)"
    );
}

/// Starts, once, the thread that feeds the title's watchdog twice a second
/// while pipelines are queued or being made ([`WAITING`]) or a title thread
/// waits for one, or all the time ([`feeds_always`]) (its heartbeat changes,
/// as when the title advances: the watchdog ends the title after 30 seconds
/// without a change), and ends the wait episodes ([`end_episode`]).
///
/// While the queue is not empty, and not only while a title thread waits
/// in here: at its start the title maps its memory pool for some hundred
/// frames' worth of time without ending a frame, in no call of ours, and
/// that stretch grows with what the workers compile beside it (2.3 s with
/// every pipeline loaded from its blob in one run; with the blobs refused
/// and compiled anew, 88 s in another, and three more were ended by
/// the watchdog 30 s into it with no wait of ours under way).
fn feeder() {
    static STARTED: std::sync::Once = std::sync::Once::new();
    STARTED.call_once(|| {
        let spawned = std::thread::Builder::new().name("larp-watchdog-feed".into()).spawn(|| {
            let mut fed = false;
            loop {
                std::thread::sleep(Duration::from_millis(500));
                let at = HEARTBEAT.load(Ordering::Relaxed);
                if at != 0
                    && (WAITING.load(Ordering::Relaxed) != 0
                        || IN_WAIT.load(Ordering::Relaxed) != 0
                        || AT_PHASES.load(Ordering::Relaxed)
                        || feeds_always())
                {
                    // SAFETY: the heartbeat of this build of the title
                    // (`larp_loader::watchdog_heartbeat`), an aligned
                    // 8-byte value in its mapped data; the title only
                    // stores times there and compares them.
                    unsafe { (*(at as *const AtomicU64)).fetch_add(1, Ordering::Relaxed) };
                    FEEDS.fetch_add(1, Ordering::Relaxed);
                    if !fed {
                        fed = true;
                        if feeds_always() {
                            tracing::info!("title's watchdog: fed for the whole run (GPU-based validation is on)");
                        } else {
                            tracing::info!("title's watchdog: fed while pipelines are being made");
                        }
                    }
                }
                end_episode();
                tell_episode();
            }
        });
        if let Err(e) = spawned {
            tracing::warn!(error = %e, "title's watchdog: no thread to feed it");
        }
    });
}

/// Times the watchdog was fed ([`feeder`]).
static FEEDS: AtomicU64 = AtomicU64::new(0);

/// The waits past the frame's budget ([`wait_lasting`]) go only to work
/// the title asks for once (as first made they did not):
///
/// - Only in the frame a pipeline is first asked for. A program the title
///   runs every frame asks again in the next one and loses one frame's
///   output; one it runs once has no next frame. At world entry in one cold run
///   753 pipelines' lasting work and 562 others
///   were dropped in one frame; "made after drops" showed most of them
///   running every frame (CS_ComputeImposterTransform: 16,294 dispatches
///   dropped over 54 frames), and 15 of the 17 waits were lost, at
///   4 s a frame, until the 60 s the run had were gone.
/// - The pipeline waited for goes to the front of the queue: it waited
///   behind the 1,145 asked for before it, which a 4 s wait cannot outlast.
/// - In place of 60 s per run: waits bank a quarter of the time that
///   passes, up to this, so later once-work (a character baked as it
///   streams in) still finds some, and frames are held for no more than a
///   quarter of any long stretch.
const LASTING_BANK: Duration = Duration::from_secs(8);

/// Puts `p`, asked for and not taken by a worker yet, at the front of the queue.
fn bump(p: &Arc<Pending>) {
    let mut queue = QUEUE.lock().unwrap_or_else(|e| e.into_inner());
    if p.queue_state.load(Ordering::Relaxed) == REQUESTED {
        // The entry further back is passed over once a worker has taken it.
        queue.requested.push_front(p.clone());
    }
}

/// A draw or dispatch keeps what it would write when its pipeline is still
/// being made:
///
/// - A graphics pipeline no worker has taken yet is made by the title's
///   thread that waits for it, within the frame's wait ([`wait`]), not
///   behind the queued ones. In one run the workers were
///   at the compute programs a change had made new (1,757 queued), and the
///   decoration bake's first draw (`PS_BakeDecorations`) waited
///   its 500 ms for one of them to come free and was dropped: its pipeline
///   was made 0.8 s after its first bind, the driver's part in 11 ms.
///   Graphics pipelines took a driver at most 2.1 s in those runs
///   (90% under 0.45 s); compute pipelines up to 14 s (90% under 2.6 s),
///   and are left to the workers.
/// - A draw or dispatch whose loss lasts ([`Pending::lasting`]) waits on
///   past the frame's wait ([`wait_lasting`]).
///
/// Takes `p` from the queue for the calling thread to make, if it is queued
/// and no worker has taken it ([`Queue::pop`] passes it over then); whether
/// it did.
fn claim(p: &Pending) -> bool {
    let _queue = QUEUE.lock().unwrap_or_else(|e| e.into_inner());
    let state = p.queue_state.load(Ordering::Relaxed);
    if state != QUEUED && state != REQUESTED {
        return false;
    }
    p.queue_state.store(MAKING, Ordering::Relaxed);
    true
}

/// Makes `p` on this thread ([`claim`]ed): counted as a worker counts it,
/// and the last one made says the queue ran out as a worker would (in one run
/// title threads made the last ones of world entry, and the "all
/// made" line after it never came).
fn make_here(p: &Pending) {
    HERE_NOW.fetch_add(1, Ordering::Relaxed);
    p.here.store(true, Ordering::Relaxed);
    p.make(false);
    HERE_NOW.fetch_sub(1, Ordering::Relaxed);
    MADE_HERE.fetch_add(1, Ordering::Relaxed);
    finished(p);
}

/// Pipelines made by the title's threads that waited for them ([`claim`]).
static MADE_HERE: AtomicU64 = AtomicU64::new(0);

/// C3ERRORS: [`MADE_HERE`] so far, for the stall watch.
pub(crate) fn made_here() -> u64 {
    MADE_HERE.load(Ordering::Relaxed)
}

/// C3ERRORS: whether the title stands in [`wait_until_all_made`] (held
/// by us, at its loading screen, while the queue is made), for the stall
/// watch.
pub(crate) fn at_phases() -> bool {
    AT_PHASES.load(Ordering::Relaxed)
}
/// Title threads making a pipeline now ([`make_here`]), workers making one
/// now, and workers started ([`workers`]).
static HERE_NOW: AtomicU64 = AtomicU64::new(0);
static BUSY: AtomicU64 = AtomicU64::new(0);
static WORKERS: AtomicU64 = AtomicU64::new(0);

/// Pipelines being made now, by workers and by title threads. Not those made ahead
/// ([`AHEAD_NOW`]): frame generation waits for a stretch without any (`crate::fgsettle`).
pub(crate) fn making_now() -> u64 {
    BUSY.load(Ordering::Relaxed) + HERE_NOW.load(Ordering::Relaxed)
}

/// What all of a frame's waits past its budget may take ([`wait_lasting`]).
const LASTING_FRAME: Duration = Duration::from_secs(4);

/// Waits on for `p` after the frame's budget ([`wait`]) when what its draw
/// or dispatch writes would be lost for good: up to [`LASTING_FRAME`] for
/// all of a frame's such waits together, and what is banked
/// ([`LASTING_BANK`]), so no frame is held anywhere near the title's watchdog (about 30 s
/// without its main thread advancing, `larp-loader` `hooks`). A compute
/// pipeline is waited for, not made here: one can take a driver many
/// seconds, and a wait can end.
fn wait_lasting(p: &Arc<Pending>, frame: u64) {
    let _zone = larp_tracy::zone!("pipeline: wait past the frame's budget");
    /// The frame `frame_spent` is of; what was taken of it; what is
    /// banked ([`LASTING_BANK`]) and when that was last counted.
    struct Spent {
        frame: u64,
        frame_spent: Duration,
        bank: Option<(Duration, Instant)>,
    }
    static SPENT: Mutex<Spent> = Mutex::new(Spent {
        frame: u64::MAX,
        frame_spent: Duration::ZERO,
        bank: None,
    });
    let left = {
        let mut spent = SPENT.lock().unwrap_or_else(|e| e.into_inner());
        if spent.frame != frame {
            (spent.frame, spent.frame_spent) = (frame, Duration::ZERO);
        }
        let now = Instant::now();
        let (banked, at) = spent.bank.unwrap_or((LASTING_BANK, now));
        let room = (banked + now.duration_since(at) / 4).min(LASTING_BANK);
        spent.bank = Some((room, now));
        let left = LASTING_FRAME.saturating_sub(spent.frame_spent).min(room);
        spent.frame_spent += left;
        if let Some((banked, _)) = spent.bank.as_mut() {
            *banked = banked.saturating_sub(left);
        }
        left
    };
    if left.is_zero() {
        return;
    }
    let started = Instant::now();
    if !p.computes() && claim(p) {
        make_here(p);
    } else {
        bump(p);
        until_made(p, left);
    }
    let waited = started.elapsed().min(left);
    {
        let mut spent = SPENT.lock().unwrap_or_else(|e| e.into_inner());
        if spent.frame == frame {
            spent.frame_spent = spent.frame_spent.saturating_sub(left - waited);
        }
        if let Some((banked, _)) = spent.bank.as_mut() {
            *banked = (*banked + (left - waited)).min(LASTING_BANK);
        }
    }
    let kept = p.made.get().is_some();
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        tracing::debug!(
            frame,
            ms = waited.as_millis() as u64,
            kept,
            "pipeline: a draw or dispatch whose loss would last waited for it past the frame's budget (the first)"
        );
    });
    KEPT[usize::from(!kept)].fetch_add(1, Ordering::Relaxed);
    KEPT_MS.fetch_add(waited.as_millis() as u64, Ordering::Relaxed);
}

/// Waits past the frames' budgets ([`wait_lasting`]) that ended with the
/// pipeline made, and those that did not; and their milliseconds.
static KEPT: [AtomicU64; 2] = [const { AtomicU64::new(0) }; 2];
static KEPT_MS: AtomicU64 = AtomicU64::new(0);

/// Waits until `p` is made or `left` has passed.
fn until_made(p: &Pending, left: Duration) {
    let started = Instant::now();
    let (lock, done) = &DONE;
    let mut held = lock.lock().unwrap_or_else(|e| e.into_inner());
    while p.made.get().is_none() {
        let rest = left.saturating_sub(started.elapsed());
        if rest.is_zero() {
            break;
        }
        held = done.wait_timeout(held, rest).unwrap_or_else(|e| e.into_inner()).0;
    }
}

/// The key of the quad mask variant of the pipeline with `key`.
pub(super) fn quad_key(key: &str) -> String {
    blake3::hash(format!("{key} quad mask").as_bytes()).to_hex()[..32].to_owned()
}

/// Title pipelines by key: the title's creation of one the list named
/// gets the one queued or made already, and so does a second creation of
/// the same.
static SHARED: Mutex<Option<HashMap<String, Arc<Pending>>>> = Mutex::new(None);

/// The one pipeline with `p`'s key.
pub(crate) fn shared(p: Pending) -> Arc<Pending> {
    if let Some(there) = SHARED.lock().unwrap_or_else(|e| e.into_inner()).as_ref().and_then(|all| all.get(&p.key)) {
        return there.clone();
    }
    // C3ERRORS round 9: one an earlier run drew with is kept once made.
    if keeps(&p) {
        p.keep.store(true, Ordering::Relaxed);
    }
    let mut shared = SHARED.lock().unwrap_or_else(|e| e.into_inner());
    shared.get_or_insert_with(HashMap::new).entry(p.key.clone()).or_insert_with(|| Arc::new(p)).clone()
}

/// Hands `p` to the workers unless it is queued or made, or one of its
/// shaders is skipped (`LARP_SKIP_PIPELINES`).
fn queue(p: &Arc<Pending>) {
    // One made and released already has its blob: its first draw makes it.
    if p.warmed.load(Ordering::Relaxed) {
        return;
    }
    if super::skipped_for_making(&p.shaders).is_none() && !p.shaders.is_empty() {
        start(p, QUEUED);
    }
}

/// C3RAW: the pipeline of `shader`, a compute program of the title's reflections, in its
/// second translation (`super::raw_shader`), queued for the workers: in no list of the title's
/// creations, its blob beside the others'.
pub(crate) fn raw_of(shader: &Shader) -> Arc<Pending> {
    let mut p = Pending::new(vec![super::raw_shader(shader)], None);
    p.key = blake3::hash(format!("{} raw reflections", p.key).as_bytes()).to_hex()[..32].to_owned();
    let p = shared(p);
    queue(&p);
    p
}

/// At the title's creation of a pipeline: the one with its key, queued for
/// the workers. The first creation starts the listed ones ([`listed`]).
pub(crate) fn created(p: Pending) -> Arc<Pending> {
    static LISTED: std::sync::Once = std::sync::Once::new();
    LISTED.call_once(|| {
        say_skipped_for_good();
        listed();
    });
    CREATED[usize::from(p.computes())].fetch_add(1, Ordering::Relaxed);
    let p = shared(p);
    queue(&p);
    queue_others(&p, false);
    p
}

/// C3CPU: the pipelines of fading draws queued without a variant ([`Pending::masks_itself`]).
static MASK_THEMSELVES: AtomicU64 = AtomicU64::new(0);

/// C3COLD (docs/topics/pipelines.md "The first launch"): queues what the title draws with and
/// never creates at its loading, known from the creation of `p`:
///
/// - the quad mask variant ([`Pending::quad_of`]), if `p` draws to a target set the title's fades
///   use (`GraphicsState::fades`) or one this PC drew a variant to (`fades_here`), and does not take
///   the mask itself ([`Pending::masks_itself`]);
/// - the sun's shadow pipeline it has in `p`'s place from its first renderer reset on
///   (`GraphicsState::shadow_after_reset`), and that one's variant.
///
/// How many variants and shadow pipelines.
fn queue_others(p: &Arc<Pending>, fades_here: bool) -> [u64; 2] {
    let Some(g) = p.graphics.as_deref() else { return [0; 2] };
    let mut counts = [0; 2];
    let mut fades = fades_here || g.fades();
    // C3CPU (docs/topics/pipelines.md "The quad sample mask").
    if fades && p.masks_itself() {
        MASK_THEMSELVES.fetch_add(1, Ordering::Relaxed);
        fades = false;
    }
    if fades {
        queue(&shared(Pending::quad_of(p)));
        counts[0] += 1;
    }
    // C3LIGHT: the one at the run's own size, and from that the one of the setting's turns (`GraphicsState::shadow_after_reset`).
    let mut next = g.shadow_after_reset();
    for _ in 0..2 {
        let Some(after) = next else { break };
        next = after.shadow_after_reset();
        let after = shared(Pending::new(p.shaders.clone(), Some(Box::new(after))));
        queue(&after);
        counts[1] += 1;
        if fades {
            queue(&shared(Pending::quad_of(&after)));
            counts[0] += 1;
        }
    }
    counts
}

/// Queues every pipeline the list of earlier runs names
/// (`super::created`), on a thread of its own, and starts the progress
/// ([`progress`]). The title creates its first pipelines in its first
/// seconds, before its menu; from then the workers have the whole set, the
/// second batch included, which the title itself creates only when its
/// world loads.
///
/// With each listed pipeline the quad mask variant ([`Pending::quad_of`])
/// if it draws to a target set a variant was drawn with, and what else goes with it
/// ([`queue_others`]). The title sets a
/// quad sample mask for the fading draws of its G-buffer draw lists, LOD
/// cross-fades and entity alpha, and one title pipeline serves its masked
/// and unmasked draws:
/// which pipelines fade is said only at the draw, but a creation
/// says what it draws to. In one run 382 of the 451 pipelines with a
/// variant drew to the two six-target sets, which 6,924 of the listed
/// creations do.
fn listed() {
    /// `make` of each, in their order, on a few threads.
    fn in_parts<T: Sync>(all: &[T], make: impl Fn(&T) -> Option<Pending> + Sync) -> Vec<Option<Pending>> {
        let parts = std::thread::available_parallelism().map_or(4, |n| n.get() / 2).clamp(1, 8);
        let make = &make;
        std::thread::scope(|s| {
            let parts: Vec<_> = all
                .chunks(all.len().div_ceil(parts).max(1))
                .map(|part| s.spawn(move || part.iter().map(make).collect::<Vec<_>>()))
                .collect();
            parts.into_iter().flat_map(|t| t.join().unwrap_or_default()).collect()
        })
    }
    HOLD.store(true, Ordering::Relaxed);
    let spawned = std::thread::Builder::new().name("larp-pipelines-listed".into()).spawn(|| {
        let began = Instant::now();
        super::ready::load();
        // (The title queued its first ones meanwhile.)
        QUEUE.lock().unwrap_or_else(|e| e.into_inner()).sort_out_stored(|p| super::ready::knows(&p.key));
        let known = began.elapsed();
        let list = super::created::list();
        let containers = super::created::containers();
        // C3COLD: each container hashed once, not once per pipeline, and each pipeline's key
        // worked out once, on a few threads: 3 of the 4.4 s this took (c3nort14).
        let mut programs: HashMap<String, Arc<Shader>> = HashMap::new();
        for (stage, hash) in list.iter().flat_map(|listed| &listed.shaders) {
            if !programs.contains_key(hash)
                && let Some(container) = containers.get(hash)
            {
                programs.insert(hash.clone(), super::shader(stage, container));
            }
        }
        let mut pending = in_parts(&list, |listed| {
            let shaders: Option<Vec<Arc<Shader>>> = listed.shaders.iter().map(|(_, hash)| programs.get(hash).cloned()).collect();
            Some(Pending::new(shaders?, listed.graphics()))
        });
        let read = began.elapsed();
        // C3COLD (docs/topics/pipelines.md "The first launch"): and all the others the title
        // has, with their programs from the game's own files. On a first launch that is all of them.
        let seed = super::seed::seed();
        let seed_programs = seed.shaders(&containers);
        drop(containers);
        let seeded = in_parts(&seed.pipelines, |(state, of)| {
            let shaders: Option<Vec<Arc<Shader>>> = of.iter().map(|&i| seed_programs[i].clone()).collect();
            Some(Pending::new(shaders?, state.map(|s| seed.state(s))))
        });
        let seed_without_a_program = seeded.iter().filter(|p| p.is_none()).count();
        let mut known_keys: HashSet<String> = pending.iter().flatten().map(|p| p.key.clone()).collect();
        let before = pending.len();
        pending.extend(seeded.into_iter().filter(|p| p.as_ref().is_some_and(|p| known_keys.insert(p.key.clone()))));
        let from_the_seed = pending.len() - before;
        drop(known_keys);
        let with_variant = super::created::quads();
        let target_sets: HashSet<String> = pending
            .iter()
            .flatten()
            .filter(|p| with_variant.contains(&p.key))
            .filter_map(|p| Some(p.graphics.as_ref()?.target_set()))
            .collect();
        let [mut queued, mut variants, mut shadows, mut without_shader] = [0u64; 4];
        LIST_FOUND.store(!pending.is_empty(), Ordering::Relaxed);
        for p in pending {
            let Some(p) = p else {
                without_shader += 1;
                continue;
            };
            let fades_here = p.graphics.as_ref().is_some_and(|g| target_sets.contains(&g.target_set()));
            let p = shared(p);
            queue(&p);
            queued += 1;
            let [quads, after] = queue_others(&p, fades_here);
            variants += quads;
            shadows += after;
        }
        tracing::info!(
            listed = list.len(),
            queued,
            from_the_seed,
            seed_without_a_program,
            kept_by_the_seed = KEPT_SEEDED.load(Ordering::Relaxed),
            known_ms = known.as_millis() as u64,
            read_ms = read.as_millis() as u64,
            quad_mask_variants = variants,
            take_the_quad_mask_themselves = MASK_THEMSELVES.load(Ordering::Relaxed),
            shadow_pipelines_after_a_reset = shadows,
            their_target_sets = target_sets.len(),
            without_a_stored_shader = without_shader,
            ms = began.elapsed().as_millis() as u64,
            "pipelines: those of the title's creations in earlier runs, and the others it is known to make, are queued"
        );
        LISTED_QUEUED.store(true, Ordering::Relaxed);
    });
    if let Err(e) = spawned {
        tracing::warn!(error = %e, "pipelines: no thread to queue the listed ones");
        LISTED_QUEUED.store(true, Ordering::Relaxed);
    }
    progress();
}

/// Whether [`listed`] has queued all it had.
static LISTED_QUEUED: AtomicBool = AtomicBool::new(false);

/// C3COLD: the title's creations are known ahead, from earlier runs or the seed.
static LIST_FOUND: AtomicBool = AtomicBool::new(false);

/// Whether the title is kept at its menu ([`holding_input`]).
static HOLD: AtomicBool = AtomicBool::new(false);

/// Whether the title gets no input yet: from its first creation of a
/// pipeline until none the host may have to compile ([`TO_COMPILE`]) has
/// been in the workers' queue for [`HOLD_EMPTY`]
/// with the listed pipelines queued (the ones stored on disk are loaded
/// behind its loading screen, [`wait_until_all_made`] at the latest). The title's menu shows and its world
/// does not start; the menu's own first batch is created within 4 s of
/// the first creation (58,003 graphics pipelines), far
/// faster than the workers make it, so a queue that long empty has no
/// more coming before a button is pressed. Held once: the pipelines the title creates
/// later (the second batch of a first run, with no list; tens in play)
/// are made beside the title.
pub fn holding_input() -> bool {
    HOLD.load(Ordering::Relaxed)
}

/// C3CPU: how many are left to compile while the title is held with its list queued
/// (`super::held`).
pub(super) fn left_to_compile_while_held() -> Option<u64> {
    (HOLD.load(Ordering::Relaxed) && LISTED_QUEUED.load(Ordering::Relaxed)).then(|| TO_COMPILE.load(Ordering::Relaxed) as u64)
}

const HOLD_EMPTY: Duration = Duration::from_secs(3);
/// C3COLD: the same where a list named the title's creations: none is waited for.
const HOLD_EMPTY_LISTED: Duration = Duration::from_millis(500);

/// C3COLD: reads the translations of the programs whose pipelines were left alone at the menu
/// because their blobs are known to be there (`super::ready`), on two threads below the title's:
/// the first draw with one then only creates it. Once, when the title gets its input.
fn read_translations() {
    let began = Instant::now();
    let mut programs: HashMap<String, Arc<Shader>> = HashMap::new();
    for p in SHARED.lock().unwrap_or_else(|e| e.into_inner()).iter().flat_map(|all| all.values()) {
        for s in p.shaders.iter().filter(|s| s.translated.get().is_none()) {
            programs.entry(s.hash.clone()).or_insert_with(|| s.clone());
        }
    }
    let programs: Arc<Vec<Arc<Shader>>> = Arc::new(programs.into_values().collect());
    let next = Arc::new(AtomicUsize::new(0));
    for i in 0..2 {
        let (programs, next) = (programs.clone(), next.clone());
        let spawned = std::thread::Builder::new().name(format!("larp-translations-{i}")).spawn(move || {
            // SAFETY: a plain call on our own thread.
            unsafe {
                use windows::Win32::System::Threading::*;
                let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_BELOW_NORMAL);
            }
            loop {
                let at = next.fetch_add(1, Ordering::Relaxed);
                if let Some(s) = programs.get(at) {
                    s.translated();
                } else {
                    if at == programs.len() {
                        tracing::info!(
                            programs = programs.len(),
                            ms = began.elapsed().as_millis() as u64,
                            "pipelines: the translations of those left alone at the menu are read"
                        );
                    }
                    return;
                }
            }
        });
        if let Err(e) = spawned {
            tracing::warn!(error = %e, "pipelines: no thread to read translations, the first draws read theirs");
        }
    }
}

/// Whether the title stands in [`wait_until_all_made`] (its watchdog is
/// fed meanwhile, [`feeder`]).
static AT_PHASES: AtomicBool = AtomicBool::new(false);
/// C3HUNT: microseconds it has stood there, each time added as it ends.
static HELD_US: AtomicU64 = AtomicU64::new(0);

pub(super) fn held_us() -> u64 {
    HELD_US.load(Ordering::Relaxed)
}

/// Returns when no pipeline is queued or being made: called on the
/// title's thread where the title itself waits for all its pipeline jobs,
/// at the end of the routine that builds its render phases
/// (`frame_render_phases_create`).
/// That routine's constructors create the
/// title's second batch, some 23,500 pipelines, after the start is
/// pressed, and then wait with no limit for the console's compiles; here
/// a creation returns at once, so that wait is over at once and the world
/// started 23 s later with the batch still being made. In a run whose
/// list named the batch ([`listed`]) the queue is empty by then, and this
/// returns at once; in a first run the title stands on its loading screen
/// until the batch is made, the count at the top ([`progress`]).
pub fn wait_until_all_made() {
    let began = Instant::now();
    let waiting = WAITING.load(Ordering::Relaxed);
    feeder();
    AT_PHASES.store(true, Ordering::Relaxed);
    AVAILABLE.notify_all();
    while WAITING.load(Ordering::Relaxed) > 0 {
        std::thread::sleep(Duration::from_millis(50));
    }
    HELD_US.fetch_add(began.elapsed().as_micros() as u64, Ordering::Relaxed);
    AT_PHASES.store(false, Ordering::Relaxed);
    tracing::info!(
        queued_at_its_start = waiting,
        ms = began.elapsed().as_millis() as u64,
        "pipelines: the title's render phases are built, it was held until every queued pipeline was made"
    );
}

/// Pipelines made of those ever queued (by workers and by title threads).
static FINISHED: AtomicU64 = AtomicU64::new(0);

/// `p` left the queue made.
fn finished(p: &Pending) {
    FINISHED.fetch_add(1, Ordering::Relaxed);
    if p.to_compile.swap(false, Ordering::Relaxed) {
        TO_COMPILE.fetch_sub(1, Ordering::Relaxed);
    }
    if WAITING.fetch_sub(1, Ordering::Relaxed) == 1 {
        say_drained();
    }
}

/// Starts the thread that shows the queue's progress across the top of
/// the picture while pipelines are being made, a bar and "made / of" for
/// the batch since the queue was last empty (while the title is held, and
/// later for a batch of [`SHOWN_FROM`] or more), and that ends the hold.
fn progress() {
    /// A batch smaller than this after the hold is not shown: a handful
    /// made in play would flash the bar.
    const SHOWN_FROM: u64 = 10;
    let spawned = std::thread::Builder::new().name("larp-pipelines-progress".into()).spawn(|| {
        // What was finished when the batch began, and since when the queue is empty.
        let mut batch_from = FINISHED.load(Ordering::Relaxed);
        let mut empty_since: Option<Instant> = None;
        let mut shown: Option<(u64, u64, bool)> = None;
        // The hold's end, until the stored ones are loaded too.
        let mut released: Option<Instant> = None;
        // C3OPEN: the pass of those made ahead after that, and the first draws' figures.
        let mut ahead: Option<AheadPass> = None;
        let mut figures_said = Instant::now();
        loop {
            std::thread::sleep(Duration::from_millis(250));
            // (The driver may load the library only with its first shader.)
            super::driverstore::begin();
            let waiting = WAITING.load(Ordering::Relaxed);
            let made = FINISHED.load(Ordering::Relaxed).saturating_sub(batch_from);
            let of = made + waiting;
            let hold = HOLD.load(Ordering::Relaxed);
            let compiling = TO_COMPILE.load(Ordering::Relaxed);
            // "Compiling" once something is: with a new index ("super::ready") all may turn out to
            // be stored, found by their programs.
            let made_anew = super::blobs::MADE.load(Ordering::Relaxed) > 0 || crate::shader_cache::counts().1 > 0;
            let says_compiling = compiling > 0 && made_anew;
            if compiling == 0 {
                let since = *empty_since.get_or_insert_with(Instant::now);
                let most = if LIST_FOUND.load(Ordering::Relaxed) { HOLD_EMPTY_LISTED } else { HOLD_EMPTY };
                if hold && LISTED_QUEUED.load(Ordering::Relaxed) && since.elapsed() >= most {
                    HOLD.store(false, Ordering::Relaxed);
                    tracing::info!(
                        made,
                        still_to_load = waiting,
                        "pipelines: none is left to compile, the title gets its input"
                    );
                    released = Some(Instant::now());
                    read_translations();
                }
            } else {
                empty_since = None;
            }
            let hold = HOLD.load(Ordering::Relaxed);
            if waiting == 0 && !hold {
                if let Some(since) = released.take() {
                    tracing::info!(
                        made,
                        known_on_disk = super::ready::hits(),
                        ms = since.elapsed().as_millis() as u64,
                        "pipelines: the stored ones are loaded too"
                    );
                    ahead = others_ahead();
                }
                batch_from = FINISHED.load(Ordering::Relaxed);
            }
            if let Some(pass) = &mut ahead {
                pass.turn();
                if pass.over() {
                    ahead = None;
                }
            }
            if figures_said.elapsed() >= Duration::from_secs(30) {
                figures_said = Instant::now();
                say_first_draws();
                crate::draw::say_masked(); // C3CPU
            }
            super::held::turn(hold); // C3CPU
            // Loading beside the title is not shown: nothing waits for it, but at its render phases.
            let show = hold || (of >= SHOWN_FROM && waiting > 0 && (compiling > 0 || AT_PHASES.load(Ordering::Relaxed)));
            let now = (made, of, says_compiling);
            if !show {
                if shown.take().is_some() {
                    crate::overlay::hide_top();
                }
            } else if shown != Some(now) {
                shown = Some(now);
                crate::overlay::show_at_top(progress_panel(made, of, says_compiling));
            }
        }
    });
    if let Err(e) = spawned {
        tracing::warn!(error = %e, "pipelines: no thread for their progress, the title is not held at its menu");
        HOLD.store(false, Ordering::Relaxed);
    }
}

/// The progress panel: the count, and a bar under it. Whether any is left to compile: a start
/// after the first only loads them.
fn progress_panel(made: u64, of: u64, compiling: bool) -> crate::overlay::Panel {
    use crate::overlay::{Band, Panel, Row, Span, Tone};
    const COLUMNS: u16 = 40;
    let count = format!("{made} / {of}");
    let filled = if of == 0 { u16::MAX } else { (made * u64::from(u16::MAX) / of) as u16 };
    Panel {
        columns: COLUMNS,
        rows: vec![
            Row {
                band: Band::Plain,
                spans: vec![
                    Span {
                        column: 0,
                        text: if compiling { "Compiling pipelines" } else { "Loading pipelines" }.into(),
                        tone: Tone::Text,
                    },
                    Span { column: COLUMNS - count.len() as u16, text: count, tone: Tone::Value },
                ],
            },
            Row { band: Band::Meter { parts: vec![(filled, [120, 170, 255])], mark: None, thick: 4 }, spans: Vec::new() },
        ],
    }
}

/// Title pipelines created (with shaders): graphics and mesh, compute.
static CREATED: [AtomicU64; 2] = [const { AtomicU64::new(0) }; 2];

// C3SIXTY: counts for the sixty line (`super::sixty_counts`).
/// The title's pipeline creations since the start, of every kind.
pub(super) fn created_count() -> u64 {
    CREATED.iter().map(|c| c.load(Ordering::Relaxed)).sum()
}

/// Pipelines made by title threads that waited for them, since the start.
pub(super) fn made_here_count() -> u64 {
    MADE_HERE.load(Ordering::Relaxed)
}

/// Waits for `p` while frame `frame` has budget left ([`WAIT_BUDGET`]).
///
/// The frame's budget is one for all threads together: a thread that
/// waits takes what is left of it and gives back what it did not use.
/// Counted only when a wait had ended, the budget was one per thread: each
/// of the title's five recording threads began its first wait of a frame
/// with nothing counted yet and waited the whole half second, 2.5 s of
/// waiting in every frame in which pipelines were being made (several runs:
/// "2504 ms waiting for pipelines" in each such frame).
fn wait(p: &Pending, frame: u64) {
    let _zone = larp_tracy::zone!("pipeline: wait in the frame's budget");
    // The frame the budget belongs to, and what was waited of it (or is
    // taken by a thread waiting now).
    static SPENT: Mutex<(u64, Duration)> = Mutex::new((u64::MAX, Duration::ZERO));
    let left = {
        let mut spent = SPENT.lock().unwrap_or_else(|e| e.into_inner());
        if spent.0 != frame {
            *spent = (frame, Duration::ZERO);
        }
        let left = WAIT_BUDGET.saturating_sub(spent.1);
        spent.1 += left;
        left
    };
    if left.is_zero() {
        return;
    }
    let started = Instant::now();
    // (A graphics pipeline takes a driver well under the budget mostly;
    // one made here can take longer, and the frame's budget is spent then.)
    if !p.computes() && claim(p) {
        make_here(p);
    } else {
        until_made(p, left);
    }
    let waited = started.elapsed().min(left);
    {
        let mut spent = SPENT.lock().unwrap_or_else(|e| e.into_inner());
        // A frame that began meanwhile has its own budget.
        if spent.0 == frame {
            spent.1 = spent.1.saturating_sub(left - waited);
        }
    }
    #[cfg(feature = "diagnostics")]
    crate::copystat::add(
        crate::copystat::C::PipelineWaitUs,
        started.elapsed().as_micros() as u64,
    );
}

/// Where a pipeline stands with the makers.
const NOT_QUEUED: u8 = 0;
/// Listed, or created by the title, and asked for by nothing yet.
const QUEUED: u8 = 1;
/// A draw or dispatch asks for it now ([`ready`]): ahead of the queued.
const REQUESTED: u8 = 2;
const MAKING: u8 = 3;

struct Queue {
    /// C3COLD: those known to be on disk, only to be loaded: after all others.
    stored: VecDeque<Arc<Pending>>,
    /// C3COLD: the first of each set of programs, ahead of [`Queue::queued`]. The driver
    /// keeps the code it makes for a set: another pipeline of the same programs took 36 ms after
    /// the first's 958 (`super::coldbench`), if it did not run beside the first.
    first: VecDeque<Arc<Pending>>,
    queued: VecDeque<Arc<Pending>>,
    requested: VecDeque<Arc<Pending>>,
    /// The sets of programs queued so far, and whether as a quad mask variant.
    sets: Option<HashSet<(Vec<u64>, bool)>>,
    /// C3OPEN: those to make ahead ([`others_ahead`]), not queued: nothing waits for them.
    ahead: VecDeque<Arc<Pending>>,
}

impl Queue {
    const fn new() -> Self {
        Self {
            first: VecDeque::new(),
            queued: VecDeque::new(),
            requested: VecDeque::new(),
            stored: VecDeque::new(),
            sets: None,
            ahead: VecDeque::new(),
        }
    }

    /// Whether `p` is the first of its programs (a quad mask variant has a pixel program of its
    /// own).
    fn first_of_its_set(&mut self, p: &Pending) -> bool {
        self.sets.get_or_insert_with(HashSet::new).insert((p.programs(), p.base.is_some()))
    }

    /// Queues a pipeline, or puts a queued one among those asked for.
    /// Returns whether it is new to the queue, or `None` if nothing changed.
    /// One `stored` on disk comes after all that must be compiled.
    fn push(&mut self, p: &Arc<Pending>, priority: u8, stored: bool) -> Option<bool> {
        let prev = p.queue_state.load(Ordering::Relaxed);
        if prev >= priority {
            return None;
        }
        p.queue_state.store(priority, Ordering::Relaxed);
        if priority == REQUESTED {
            self.requested.push_back(p.clone());
        } else if stored {
            self.stored.push_back(p.clone());
        } else if self.first_of_its_set(p) {
            self.first.push_back(p.clone());
        } else {
            self.queued.push_back(p.clone());
        }
        Some(prev == NOT_QUEUED)
    }

    /// Puts those queued that are `stored` on disk behind the ones to compile, and takes them out
    /// of [`TO_COMPILE`].
    fn sort_out_stored(&mut self, stored: impl Fn(&Pending) -> bool) {
        for queued in [&mut self.first, &mut self.queued] {
            let (on_disk, others): (VecDeque<_>, VecDeque<_>) = queued.drain(..).partition(|p| stored(p));
            *queued = others;
            for p in on_disk {
                // (One asked for since stands among those too, and is passed over here.)
                if p.to_compile.swap(false, Ordering::Relaxed) {
                    TO_COMPILE.fetch_sub(1, Ordering::Relaxed);
                }
                self.stored.push_back(p);
            }
        }
    }

    fn pop(&mut self) -> Option<Arc<Pending>> {
        if let Some(p) = self.pop_requested() {
            return Some(p);
        }
        // A queued entry can have been asked for since, and claimed.
        let p = std::iter::from_fn(|| {
            self.first.pop_front().or_else(|| self.queued.pop_front()).or_else(|| self.stored.pop_front())
        })
        .find(|p| p.queue_state.load(Ordering::Relaxed) == QUEUED)?;
        p.queue_state.store(MAKING, Ordering::Relaxed);
        Some(p)
    }

    /// The next one a draw or dispatch waits for.
    fn pop_requested(&mut self) -> Option<Arc<Pending>> {
        // A requested entry can have been claimed by a title thread ([`claim`]).
        let p = std::iter::from_fn(|| self.requested.pop_front())
            .find(|p| p.queue_state.load(Ordering::Relaxed) == REQUESTED)?;
        p.queue_state.store(MAKING, Ordering::Relaxed);
        Some(p)
    }

    /// C3DROPIT: the next one for a worker with `busy` workers at work already: with `most`, the
    /// limit in play ([`most_in_play`]), only one a draw waits for while as many are. Whether it was
    /// the limit that left the queue as it is.
    fn pop_within(&mut self, busy: u64, most: Option<u64>) -> (Option<Arc<Pending>>, bool) {
        if most.is_some_and(|most| busy >= most) {
            let requested = self.pop_requested();
            let left = requested.is_none() && !(self.first.is_empty() && self.queued.is_empty() && self.stored.is_empty());
            return (requested, left);
        }
        (self.pop(), false)
    }

    /// C3OPEN: the next one to make ahead ([`others_ahead`]), if nothing else is left to make.
    /// One queued, asked for or made since is passed over, and one whose set the driver was given
    /// since. A draw that asks for it from here on waits for the worker that has it.
    fn pop_ahead(&mut self) -> Option<Arc<Pending>> {
        if !(self.requested.is_empty() && self.first.is_empty() && self.queued.is_empty() && self.stored.is_empty()) {
            return None;
        }
        while let Some(p) = self.ahead.pop_front() {
            if p.queue_state.load(Ordering::Relaxed) == NOT_QUEUED && wanted_ahead(&p) {
                p.queue_state.store(MAKING, Ordering::Relaxed);
                p.ahead.store(true, Ordering::Relaxed);
                AHEAD_NOW.fetch_add(1, Ordering::Relaxed);
                return Some(p);
            }
            AHEAD[AHEAD_PASSED].fetch_add(1, Ordering::Relaxed);
        }
        None
    }
}

static QUEUE: Mutex<Queue> = Mutex::new(Queue::new());
static AVAILABLE: Condvar = Condvar::new();

/// Queues `p`, or puts it ahead of the queued for a draw that asks. Queue
/// changes and worker claims happen under the same lock.
fn start(p: &Arc<Pending>, priority: u8) {
    // An ask looks under the lock ([`Queue::push`]): a worker may be about
    // to release the pipeline it is making ([`Pending::make`]).
    if priority != REQUESTED && p.queue_state.load(Ordering::Relaxed) >= priority {
        return;
    }
    if !workers() {
        if p.queue_state.swap(MAKING, Ordering::Relaxed) == NOT_QUEUED {
            p.make(false);
        }
        return;
    }
    let stored = super::ready::knows(&p.key);
    let mut queue = QUEUE.lock().unwrap_or_else(|e| e.into_inner());
    if priority == REQUESTED {
        asked_meanwhile(p);
    }
    if let Some(new) = queue.push(p, priority, stored) {
        if new {
            if !stored {
                p.to_compile.store(true, Ordering::Relaxed);
                TO_COMPILE.fetch_add(1, Ordering::Relaxed);
            }
            PEAK.fetch_max(WAITING.fetch_add(1, Ordering::Relaxed) + 1, Ordering::Relaxed);
        }
        AVAILABLE.notify_one();
    }
}

/// C3DROPIT, the cut `tex` (docs/topics/dropit-ports.md "Third: long frames while the city
/// streams in"; after larping-clanker, larpcity #3740, `LARP_PLAY_COMPILERS`, GPL-3.0-or-later):
/// how many workers make pipelines at once while the title plays. A dozen compiles or loads side
/// by side take the processor and the memory's bandwidth the title's own threads want, for
/// pipelines nothing waits for yet (siblings of a miss, the title's new ones). One a draw or
/// dispatch waits for is taken by any worker, past the limit too ([`Queue::pop_within`]); the
/// menu's hold and the loading screens have no limit.
const MOST_IN_PLAY: u64 = 4;

/// Workers making a pipeline now, from the moment it leaves the queue.
static TAKEN: AtomicU64 = AtomicU64::new(0);

/// The limit now: none with the cut off, outside the title's world, or while it is held.
fn most_in_play() -> Option<u64> {
    let playing = crate::texcut::on()
        && crate::texcut::in_world()
        && !HOLD.load(Ordering::Relaxed)
        && !AT_PHASES.load(Ordering::Relaxed);
    playing.then_some(MOST_IN_PLAY)
}

/// The next pipeline for a worker. C3COLD: one of those `beyond` the usual number works only
/// while the title is held ([`worker_count`]). C3OPEN: and whether it is made ahead
/// ([`others_ahead`]): never while the title is held or a benchmark is asked for or runs (its
/// figures would tell how far the pass had got), within the limit in play as the others, but as many
/// as `LARP_PIPELINES_AHEAD` names if that is more.
fn next(beyond: bool) -> (Arc<Pending>, bool) {
    let mut queue = QUEUE.lock().unwrap_or_else(|e| e.into_inner());
    let mut woken = false;
    loop {
        if beyond && !HOLD.load(Ordering::Relaxed) && !AT_PHASES.load(Ordering::Relaxed) {
            drop(queue);
            // What woke it was meant for a worker that works now.
            if std::mem::take(&mut woken) {
                AVAILABLE.notify_one();
            }
            std::thread::sleep(Duration::from_millis(500));
            queue = QUEUE.lock().unwrap_or_else(|e| e.into_inner());
            continue;
        }
        let most = most_in_play();
        let (popped, limited) = queue.pop_within(TAKEN.load(Ordering::Relaxed), most);
        if let Some(p) = popped {
            TAKEN.fetch_add(1, Ordering::Relaxed);
            if most.is_some() {
                crate::texcut::add(crate::texcut::N::PlayTaken, 1);
            }
            return (p, false);
        }
        if limited {
            // (C3DROPIT: those at work take the rest as they finish; looked at again in case
            // the limit goes with nothing new queued.)
            crate::texcut::add(crate::texcut::N::PlayLeft, 1);
            queue = AVAILABLE.wait_timeout(queue, Duration::from_millis(500)).unwrap_or_else(|e| e.into_inner()).0;
            woken = true;
            continue;
        }
        // (With as many at work as may be, the one that is done first looks again.)
        let ahead = !queue.ahead.is_empty() && AHEAD_NOW.load(Ordering::Relaxed) < ahead_at_once();
        if ahead
            && !HOLD.load(Ordering::Relaxed)
            && !AT_PHASES.load(Ordering::Relaxed)
            && !crate::benchrun::active()
            && !AHEAD_RESTS.load(Ordering::Relaxed)
            && most.is_none_or(|most| TAKEN.load(Ordering::Relaxed) < most.max(ahead_at_once()))
            && let Some(p) = queue.pop_ahead()
        {
            TAKEN.fetch_add(1, Ordering::Relaxed);
            return (p, true);
        }
        queue = if ahead && !queue.ahead.is_empty() {
            // Held back, and nothing wakes a worker when the title goes on: looked at again.
            AVAILABLE.wait_timeout(queue, Duration::from_millis(500)).unwrap_or_else(|e| e.into_inner()).0
        } else {
            AVAILABLE.wait(queue).unwrap_or_else(|e| e.into_inner())
        };
        woken = true;
    }
}

// C3OPEN (docs/topics/pipelines.md "One of each other set, ahead"). The driver keeps the code it
// makes for a set of programs, for each folder larp runs from, and a blob of ours does not stand in
// for it: the first pipeline of a set it has no code for took 0.4 to 1.5 s at its first draw, with
// its blob on disk or without (c3xell3: world frames of 511, 913 and 1,535 ms at Jason's death), and
// one of a set it has took some 30 ms, compiled from nothing (c3xell2). At a start only what an
// earlier run drew with is created, which leaves 9,625 of the title's 15,000 sets without any.

/// [`AHEAD`]: the sets of a pass, and what became of the one of each: created from its blob,
/// compiled, not to be made, asked for by a draw while a worker made it (an ordinary one from then
/// on), passed over ([`Queue::pop_ahead`]), left out for want of room on a disk. Then the
/// microseconds the created ones took, and the longest's.
const AHEAD_SETS: usize = 0;
const AHEAD_LOADED: usize = 1;
const AHEAD_COMPILED: usize = 2;
const AHEAD_NOT_MADE: usize = 3;
const AHEAD_ASKED: usize = 4;
const AHEAD_PASSED: usize = 5;
const AHEAD_NO_ROOM: usize = 6;
const AHEAD_US: usize = 7;
const AHEAD_LONGEST_US: usize = 8;
static AHEAD: [AtomicU64; 9] = [const { AtomicU64::new(0) }; 9];

/// Those being made ahead now: counted here and not in [`BUSY`], [`WAITING`] or [`TO_COMPILE`],
/// so neither the title, its menu, frame generation nor the stall watch waits for them.
static AHEAD_NOW: AtomicU64 = AtomicU64::new(0);

/// The driver's cache may not fill a disk: with less than this free where it or the blobs lie, no
/// more are made ahead.
const AHEAD_ROOM: u64 = 25 << 30;

/// `LARP_PIPELINES_AHEAD=<n>[:<s>]`: how many are made ahead at once (0 off), and for what that costs in frame time
/// the seconds of its turns: that long at it, that long at rest ([`AHEAD_RESTS`]).
fn ahead_set() -> (u64, Option<u64>) {
    static SET: OnceLock<(u64, Option<u64>)> = OnceLock::new();
    *SET.get_or_init(|| parse_ahead(&std::env::var("LARP_PIPELINES_AHEAD").unwrap_or_default()))
}

fn parse_ahead(v: &str) -> (u64, Option<u64>) {
    let (most, turn) = v.split_once(':').unwrap_or((v, ""));
    (most.trim().parse().unwrap_or(2), turn.trim().parse().ok().filter(|&s| s > 0))
}

fn ahead_at_once() -> u64 {
    ahead_set().0
}

/// The pass is in a turn at rest ([`AheadPass::turn`]).
static AHEAD_RESTS: AtomicBool = AtomicBool::new(false);

/// Whether `p` is one to make ahead: no draw has asked for it, it is neither made nor to be kept,
/// and the driver was given none of its set in this run.
fn wanted_ahead(p: &Pending) -> bool {
    p.asked.load(Ordering::Relaxed) == u64::MAX
        && p.made.get().is_none()
        && !p.keep.load(Ordering::Relaxed)
        && !set_of(p).is_some_and(|set| set.created.load(Ordering::Relaxed))
}

/// One pipeline of every set of programs whose pipelines in `all` are all [`wanted_ahead`]. Compute
/// pipelines are made and kept at the start; the quad mask variants are left as they are.
///
/// Of a set always the same one, by its key: what one start gave the driver the next one loads.
/// The sets that share a program with one that is there come first, as the likelier to be drawn.
fn others_of(all: Vec<Arc<Pending>>) -> Vec<Arc<Pending>> {
    let graphics = all.into_iter().filter(|p| !p.computes() && p.base.is_none() && !p.shaders.is_empty());
    let (mut others, there): (Vec<_>, Vec<_>) = graphics.partition(|p| wanted_ahead(p));
    let mut sets: HashSet<Vec<u64>> = there.iter().map(|p| p.programs()).collect();
    let programs: HashSet<u64> = sets.iter().flatten().copied().collect();
    others.retain(|p| super::skipped_for_making(&p.shaders).is_none());
    others.sort_by(|a, b| a.key.cmp(&b.key));
    others.retain(|p| sets.insert(p.programs()));
    others.sort_by_cached_key(|p| !p.programs().iter().any(|program| programs.contains(program)));
    others
}

/// Gives the workers one pipeline of every other set of programs ([`others_of`]), once the start's
/// own are made: created for the driver's code alone and released ([`Pending::make`]), below the
/// title's threads and after everything else there is to make ([`next`]).
fn others_ahead() -> Option<AheadPass> {
    let off = if ahead_at_once() == 0 {
        Some("LARP_PIPELINES_AHEAD=0")
    } else if crate::host::on_wine() {
        Some("not measured under Wine")
    } else if crate::pix::capturing() {
        Some("PIX captures")
    } else if std::env::var("LARP_DRIVER_CACHE").is_ok_and(|v| v.trim().eq_ignore_ascii_case("off")) {
        Some("the driver keeps nothing (LARP_DRIVER_CACHE=off)")
    } else {
        None
    };
    if let Some(why) = off {
        tracing::info!(why, "pipelines: none of the other sets of programs is made ahead");
        return None;
    }
    let all: Vec<Arc<Pending>> =
        SHARED.lock().unwrap_or_else(|e| e.into_inner()).as_ref().map(|all| all.values().cloned().collect()).unwrap_or_default();
    let others = others_of(all);
    AHEAD[AHEAD_SETS].store(others.len() as u64, Ordering::Relaxed);
    tracing::info!(
        sets = others.len(),
        at_once = ahead_at_once(),
        "pipelines: one of each other set of programs is to be made ahead and released, for the driver's code \
         (LARP_PIPELINES_AHEAD=<at once>, 0 off)"
    );
    if others.is_empty() {
        return None;
    }
    QUEUE.lock().unwrap_or_else(|e| e.into_inner()).ahead.extend(others);
    let pass = AheadPass { began: Instant::now(), looked: Instant::now() };
    pass.look_at_the_disks();
    AVAILABLE.notify_all();
    Some(pass)
}

/// A pass of [`others_ahead`], for the progress loop: when it began, and was last looked at.
struct AheadPass {
    began: Instant,
    looked: Instant,
}

impl AheadPass {
    /// The turns of `LARP_PIPELINES_AHEAD=<n>:<s>`, each said at its start with how many were done until then.
    fn turn(&self) {
        let Some(s) = ahead_set().1 else { return };
        let turn = self.began.elapsed().as_secs() / s;
        let rests = turn % 2 == 1;
        if AHEAD_RESTS.swap(rests, Ordering::Relaxed) != rests {
            let done = HostPipeline::made_ahead()[0];
            tracing::info!(turn, rests, done, "pipelines: a turn of those made ahead (LARP_PIPELINES_AHEAD=<n>:<s>)");
        }
    }

    /// Whether it is over; every 30 s, and at its end, how far it is and whether the disks have room.
    fn over(&mut self) -> bool {
        let c = |i: usize| AHEAD[i].load(Ordering::Relaxed);
        let done = c(AHEAD_LOADED) + c(AHEAD_COMPILED);
        let gone = done + c(AHEAD_NOT_MADE) + c(AHEAD_ASKED) + c(AHEAD_PASSED) + c(AHEAD_NO_ROOM);
        // (Those being made now are among them.)
        let left = c(AHEAD_SETS).saturating_sub(gone);
        if left > 0 && self.looked.elapsed() < Duration::from_secs(30) {
            return false;
        }
        self.looked = Instant::now();
        tracing::info!(
            sets = c(AHEAD_SETS),
            done,
            loaded = c(AHEAD_LOADED),
            compiled = c(AHEAD_COMPILED),
            not_made = c(AHEAD_NOT_MADE),
            asked_meanwhile = c(AHEAD_ASKED),
            passed_over = c(AHEAD_PASSED),
            no_room = c(AHEAD_NO_ROOM),
            left,
            ms = self.began.elapsed().as_millis() as u64,
            making_ms = c(AHEAD_US) / 1000,
            longest_ms = c(AHEAD_LONGEST_US) / 1000,
            "pipelines: one of each other set of programs is made ahead"
        );
        if left > 0 {
            self.look_at_the_disks();
        }
        left == 0
    }

    /// Ends the pass if a disk its files go to is nearly full: the driver's cache's, which grows
    /// with it, or the blobs'.
    fn look_at_the_disks(&self) {
        let local = std::env::var_os("LOCALAPPDATA").map(PathBuf::from);
        // (Where the driver has no folder yet, the disk it will be on.)
        let driver = local.map(|local| Some(local.join("D3DSCache")).filter(|dir| dir.exists()).unwrap_or(local));
        for dir in driver.iter().chain(super::blobs::dir()) {
            // (A disk that does not say is written to.)
            let Some(free) = free_bytes(dir).filter(|&free| free < AHEAD_ROOM) else { continue };
            let left_out = std::mem::take(&mut QUEUE.lock().unwrap_or_else(|e| e.into_inner()).ahead);
            AHEAD[AHEAD_NO_ROOM].fetch_add(left_out.len() as u64, Ordering::Relaxed);
            tracing::info!(
                left_out = left_out.len(),
                free_gb = free >> 30,
                needed_gb = AHEAD_ROOM >> 30,
                dir = %dir.display(),
                "pipelines: no more are made ahead, the disk has too little room for what the driver keeps of them"
            );
            return;
        }
    }
}

/// Bytes free to us on the disk `dir` lies on; a folder that is a junction to another disk gives
/// that one's (measured with the driver's cache, which is one on the user's PC).
fn free_bytes(dir: &Path) -> Option<u64> {
    use std::os::windows::ffi::OsStrExt;
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetDiskFreeSpaceExW(dir: *const u16, free: *mut u64, total: *mut u64, all_free: *mut u64) -> i32;
    }
    let wide: Vec<u16> = dir.as_os_str().encode_wide().chain([0]).collect();
    let mut free = 0u64;
    // SAFETY: a path that ends in 0, and one of the three figures asked for.
    let ok = unsafe { GetDiskFreeSpaceExW(wide.as_ptr(), &mut free, std::ptr::null_mut(), std::ptr::null_mut()) };
    (ok != 0).then_some(free)
}

/// A draw asks for `p`: if a worker is making it ahead, it is an ordinary one from now on, and
/// counts as one a worker took from the queue. Under the queue's lock.
fn asked_meanwhile(p: &Pending) {
    if p.ahead.swap(false, Ordering::Relaxed) {
        AHEAD[AHEAD_ASKED].fetch_add(1, Ordering::Relaxed);
        AHEAD_NOW.fetch_sub(1, Ordering::Relaxed);
        BUSY.fetch_add(1, Ordering::Relaxed);
        WAITING.fetch_add(1, Ordering::Relaxed);
    }
}

/// A worker that made `p` ahead is done with it: whether it had its blob ([`Pending::make`]), and
/// how long that took.
fn finished_ahead(p: &Pending, had_blob: Option<bool>, took: Duration) {
    if !p.ahead.swap(false, Ordering::Relaxed) {
        // Asked for meanwhile.
        BUSY.fetch_sub(1, Ordering::Relaxed);
        finished(p);
        return;
    }
    let us = u64::try_from(took.as_micros()).unwrap_or(u64::MAX);
    AHEAD[AHEAD_US].fetch_add(us, Ordering::Relaxed);
    AHEAD[AHEAD_LONGEST_US].fetch_max(us, Ordering::Relaxed);
    let outcome = match had_blob {
        Some(true) => AHEAD_LOADED,
        Some(false) => AHEAD_COMPILED,
        None => AHEAD_NOT_MADE,
    };
    AHEAD[outcome].fetch_add(1, Ordering::Relaxed);
    AHEAD_NOW.fetch_sub(1, Ordering::Relaxed);
}

/// How many workers make pipelines: three quarters of the logical
/// processors, 2 to 24. A worker is busy for the whole of a compile (the
/// driver's compiler runs on the calling thread), and the whole set is
/// made while the title stands at its menu ([`holding_input`]), where it
/// has little to do itself. On a 32-thread PC (16 cores) the
/// driver's compiles run side by side, at a cost each: the 176 compute
/// pipelines over 0.2 s that one run made one or two at a time took 344 s
/// there, 427 s with eight in flight (1.24 times as long each)
/// and 710 s with 24 (an offline warm of that time on an empty cache, our
/// translation on the same threads, 2.06 times): 8 / 1.24 = 6.5 and
/// 24 / 2.06 = 11.7 compiles' worth at once. Offline, 32 threads made the
/// 83,579 listed pipelines anew in 253 s.
///
/// C3COLD: and one per logical processor while the title is held at its menu or its loading
/// screen, all below normal priority: on the 5800X3D (16) 16 made mesh pipelines 1.29 and vertex
/// ones 1.28 times as fast as 12 (`super::coldbench`; docs/topics/pipelines.md "Measuring").
/// How many work always, and how many while it is held.
fn worker_count() -> (usize, usize) {
    let logical = std::thread::available_parallelism().map_or(4, |n| n.get());
    let workers = (logical * 3 / 4).clamp(2, 24);
    let held = logical.clamp(workers, 32);
    tracing::info!(workers, while_the_title_is_held = held, "host pipeline workers: started");
    (workers, held)
}

/// Starts the workers ([`worker_count`]) on first use.
fn workers() -> bool {
    static RUNNING: OnceLock<bool> = OnceLock::new();
    *RUNNING.get_or_init(|| {
        let mut running = false;
        let (workers, held) = worker_count();
        for i in 0..held {
            let spawned = std::thread::Builder::new()
                .name(format!("larp-pipelines-{i}"))
                .spawn(move || {
                    // Below the title's own threads (loading, recording).
                    // SAFETY: a plain call on our own thread.
                    unsafe {
                        use windows::Win32::System::Threading::*;
                        let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_BELOW_NORMAL);
                    }
                    loop {
                        let asked = Instant::now();
                        let (p, ahead) = next(i >= workers);
                        let began = Instant::now();
                        if ahead {
                            let had_blob = p.make(true);
                            finished_ahead(&p, had_blob, began.elapsed());
                            TAKEN.fetch_sub(1, Ordering::Relaxed);
                            continue;
                        }
                        BUSY.fetch_add(1, Ordering::Relaxed);
                        p.make(false);
                        BUSY.fetch_sub(1, Ordering::Relaxed);
                        super::held::worked(); // C3CPU
                        let ns = |d: Duration| u64::try_from(d.as_nanos()).unwrap_or(u64::MAX);
                        WORKER_NS[0].fetch_add(ns(began - asked), Ordering::Relaxed);
                        WORKER_NS[1].fetch_add(ns(began.elapsed()), Ordering::Relaxed);
                        finished(&p);
                        TAKEN.fetch_sub(1, Ordering::Relaxed);
                    }
                });
            if let Err(e) = spawned {
                tracing::warn!(error = %e, "host pipeline workers: one not started");
            } else {
                WORKERS.fetch_add(1, Ordering::Relaxed);
                running = true;
            }
        }
        running
    })
}

/// The workers' time since the start, in ns: waiting for a pipeline to
/// make, and making them (of which the translations' and the host's are
/// `TRANSLATION_NS` and the blobs' counts). Read by [`say_drained`].
static WORKER_NS: [AtomicU64; 2] = [const { AtomicU64::new(0) }; 2];

/// The most pipelines waiting at once since the workers last ran out.
static PEAK: AtomicU64 = AtomicU64::new(0);

/// The workers ran out of work: the "host pipelines: all made" line, after
/// a batch of 10 or more.
fn say_drained() {
    use super::blobs::{LOADED, MADE};
    if PEAK.swap(0, Ordering::Relaxed) >= 10 {
        tracing::debug!(
            made = MADE.load(Ordering::Relaxed),
            loaded = LOADED.load(Ordering::Relaxed),
            made_by_title_threads = MADE_HERE.load(Ordering::Relaxed),
            kept_for_draws = KEPT_FOR_DRAWS.load(Ordering::Relaxed),
            kept_by_the_seed = KEPT_SEEDED.load(Ordering::Relaxed),
            known_on_disk = super::ready::hits(),
            kept_compute = KEPT_COMPUTE.load(Ordering::Relaxed),
            released_unasked = RELEASED.load(Ordering::Relaxed),
            not_made_blob_on_disk = super::blobs::PASSED_OVER.load(Ordering::Relaxed),
            lasting_waits_kept = KEPT[0].load(Ordering::Relaxed),
            lasting_waits_lost = KEPT[1].load(Ordering::Relaxed),
            lasting_wait_ms = KEPT_MS.load(Ordering::Relaxed),
            created_graphics = CREATED[0].load(Ordering::Relaxed),
            created_compute = CREATED[1].load(Ordering::Relaxed),
            short_wait_episodes = SHORT[0].load(Ordering::Relaxed),
            short_wait_episode_ms = SHORT[1].load(Ordering::Relaxed),
            watchdog_feeds = FEEDS.load(Ordering::Relaxed),
            resident_gb = format_args!("{:.1}", crate::host::private_resident() as f64 / 1e9),
            workers_waiting_s = WORKER_NS[0].load(Ordering::Relaxed) / 1_000_000_000,
            workers_making_s = WORKER_NS[1].load(Ordering::Relaxed) / 1_000_000_000,
            translating_s = super::TRANSLATION_NS[0].load(Ordering::Relaxed) / 1_000_000_000,
            waiting_for_translations_s =
                super::TRANSLATION_NS[1].load(Ordering::Relaxed) / 1_000_000_000,
            "host pipelines: all made"
        );
    }
}

/// C3OPEN: work left out as asked is told from dropped work (docs/topics/pipelines.md "Programs left out").
#[cfg(test)]
mod left_out_tests {
    use super::super::{Skips, fresh_shader};
    use super::*;

    #[test]
    fn only_work_the_switch_names_is_left_out_as_asked() {
        let blur = [fresh_shader("compute", b"blur")];
        let blend = [fresh_shader("vertex", b"screen"), fresh_shader("pixel", b"blend")];
        let other = [fresh_shader("vertex", b"screen"), fresh_shader("pixel", b"other")];
        let (a, b) = (blur[0].hash.as_str(), blend[1].hash.as_str());

        let always = Skips::parse(&format!("{a},{b}"));
        assert!(asked_out(&always, 0, None, &blur) && asked_out(&always, 0, None, &blend));
        assert!(!asked_out(&always, 0, None, &other), "neither of its programs is named");
        assert!(!asked_out(&Skips::parse(""), 0, None, &blur), "no switch");

        let passes = Skips::parse(&format!("passes:none,{a}+{b}"));
        assert!(asked_out(&passes, 2, None, &blur) && asked_out(&passes, 2, None, &blend));
        assert!(!asked_out(&passes, 2, None, &other));
        assert!([0, 1, 3].iter().all(|&pass| !asked_out(&passes, pass, None, &blur)), "in its pass only");

        let cycle = Skips::parse(&format!("cycle:15:none,{a}+{b}"));
        assert!(asked_out(&cycle, 0, Some(15_000), &blur) && asked_out(&cycle, 0, Some(29_999), &blend));
        assert!(!asked_out(&cycle, 0, Some(15_000), &other));
        assert!(
            [None, Some(14_999), Some(30_000)].iter().all(|&since| !asked_out(&cycle, 0, since, &blur)),
            "in its windows only, and not before the world"
        );
    }

    #[test]
    fn a_call_without_a_pipeline_or_a_host_pipeline_is_a_drop() {
        assert!(!HostPipeline::skipped_as_asked(std::ptr::null()));
        let (programs, why) = HostPipeline::left_out(std::ptr::null());
        assert_eq!((programs.as_str(), why.as_deref()), ("none", Some("no pipeline set")));

        let always = Skips::parse(&fresh_shader("compute", b"blur").hash);
        let unmade = Pending::new(vec![fresh_shader("compute", b"other")], None);
        assert_eq!(missing(&unmade).as_deref(), Some("being made"));
        assert!(!asked_out(&always, 0, None, &unmade.shaders));
    }
}

/// C3COLD: what a first launch queues (docs/topics/pipelines.md "The first launch").
#[cfg(test)]
mod cold_tests {
    use super::*;

    fn pending(shaders: &[(&'static str, &[u8])]) -> Arc<Pending> {
        Arc::new(Pending::new(shaders.iter().map(|(stage, code)| super::super::fresh_shader(stage, code)).collect(), None))
    }

    #[test]
    fn the_first_pipeline_of_each_set_of_programs_is_made_before_the_others() {
        let first = pending(&[("vertex", b"a"), ("pixel", b"b")]);
        let same = pending(&[("vertex", b"a"), ("pixel", b"b")]);
        let other = pending(&[("vertex", b"d"), ("pixel", b"c")]);
        // Both programs known, not together.
        let crossed = pending(&[("vertex", b"a"), ("pixel", b"c")]);
        let quad = Arc::new(Pending::quad_of(&first));
        let asked = pending(&[("vertex", b"a"), ("pixel", b"b")]);
        let on_disk = pending(&[("vertex", b"e"), ("pixel", b"f")]);
        let mut queue = Queue::new();
        assert_eq!(queue.push(&on_disk, QUEUED, true), Some(true));
        for p in [&first, &same, &other, &crossed, &quad] {
            assert_eq!(queue.push(p, QUEUED, false), Some(true));
        }
        assert_eq!(queue.push(&asked, REQUESTED, true), Some(true));
        for (i, p) in [&asked, &first, &other, &crossed, &quad, &same, &on_disk].into_iter().enumerate() {
            assert!(Arc::ptr_eq(&queue.pop().unwrap(), p), "the one popped at {i}");
        }
        assert!(queue.pop().is_none());
    }

    /// C3DROPIT: in play, with as many workers busy as may be, a worker takes one a draw waits
    /// for and leaves the others; below the limit, and without one, it takes any.
    #[test]
    fn the_limit_in_play_never_holds_back_one_a_draw_waits_for() {
        let [a, b, c] = [b"a", b"b", b"c"].map(|code| pending(&[("compute", code)]));
        let mut queue = Queue::new();
        for p in [&a, &b] {
            queue.push(p, QUEUED, false);
        }
        queue.push(&c, REQUESTED, false);
        let same = |got: Option<Arc<Pending>>, p: &Arc<Pending>| got.is_some_and(|got| Arc::ptr_eq(&got, p));
        let (got, limited) = queue.pop_within(9, Some(4));
        assert!(same(got, &c) && !limited, "the one asked for, past the limit");
        let (got, limited) = queue.pop_within(4, Some(4));
        assert!(got.is_none() && limited, "the others stay queued");
        let (got, limited) = queue.pop_within(3, Some(4));
        assert!(same(got, &a) && !limited);
        let (got, limited) = queue.pop_within(9, None);
        assert!(same(got, &b) && !limited);
        let (got, limited) = queue.pop_within(9, Some(4));
        assert!(got.is_none() && !limited, "an empty queue is waited on as ever");
    }

    #[test]
    fn those_found_to_be_on_disk_come_after_the_ones_to_compile() {
        let [a, b, c] = [b"a", b"b", b"c"].map(|code| pending(&[("compute", code)]));
        let mut queue = Queue::new();
        for p in [&a, &b, &c] {
            queue.push(p, QUEUED, false);
        }
        queue.sort_out_stored(|p| p.key == a.key);
        for p in [&b, &c, &a] {
            assert!(Arc::ptr_eq(&queue.pop().unwrap(), p));
        }
        assert!(queue.pop().is_none());
    }

    /// `p` as a worker takes it to make it ahead.
    fn taken_ahead(p: &Arc<Pending>) -> Arc<Pending> {
        let mut queue = Queue::new();
        queue.ahead.push_back(p.clone());
        queue.pop_ahead().expect("nothing else is left to make")
    }

    /// C3OPEN (docs/topics/pipelines.md "One of each other set, ahead").
    #[test]
    fn one_is_made_ahead_only_with_nothing_else_left_to_make() {
        let [other, asked, kept, made, wanted] =
            [b"1", b"2", b"3", b"4", b"5"].map(|code| pending(&[("vertex", b"ahead"), ("pixel", code)]));
        for priority in [QUEUED, REQUESTED] {
            for stored in [false, true] {
                let mut queue = Queue::new();
                queue.ahead.push_back(wanted.clone());
                other.queue_state.store(NOT_QUEUED, Ordering::Relaxed);
                queue.push(&other, priority, stored);
                assert!(queue.pop_ahead().is_none(), "priority {priority}, stored {stored}");
                assert!(Arc::ptr_eq(&queue.pop().unwrap(), &other));
                assert_eq!(queue.ahead.len(), 1, "it is still there");
            }
        }
        // Since the pass began: asked for, to be kept, made (it cannot be, here).
        asked.asked.store(7, Ordering::Relaxed);
        kept.keep.store(true, Ordering::Relaxed);
        assert!(made.made.set(None).is_ok());
        let mut queue = Queue::new();
        queue.ahead.extend([&other, &asked, &kept, &made, &wanted].map(Arc::clone));
        let got = queue.pop_ahead().expect("the one still wanted (the first is being made)");
        assert!(Arc::ptr_eq(&got, &wanted) && got.ahead.load(Ordering::Relaxed));
        assert_eq!(got.queue_state.load(Ordering::Relaxed), MAKING);
        assert!(queue.pop_ahead().is_none() && queue.ahead.is_empty());
        finished_ahead(&got, None, Duration::ZERO);
    }

    #[test]
    fn one_pipeline_of_each_set_that_nothing_kept_uses_is_made_ahead() {
        let of = |vertex: &[u8], pixel: &[u8], targets: &[u32]| {
            let shaders = [("vertex", vertex), ("pixel", pixel)].map(|(stage, code)| super::super::fresh_shader(stage, code));
            Arc::new(Pending::new(shaders.into(), Some(state(0.0, 0.0, targets, 20))))
        };
        let kept = of(b"set a", b"set b", &[29]);
        kept.keep.store(true, Ordering::Relaxed);
        let same_set = of(b"set a", b"set b", &[28]);
        let [one, two] = [[29u32], [28]].map(|targets| of(b"set a", b"set c", &targets));
        let apart = of(b"set d", b"set e", &[29]);
        let quad = Arc::new(Pending::quad_of(&apart));
        let compute = pending(&[("compute", b"set f")]);
        let all = [&apart, &one, &kept, &quad, &same_set, &two, &compute].map(Arc::clone);
        let got = others_of(all.into());
        let first = if one.key < two.key { &one } else { &two };
        assert_eq!(got.len(), 2, "one of (a, c), and (d, e)");
        assert!(Arc::ptr_eq(&got[0], first), "the one of the smaller key; it shares a program with one kept");
        assert!(Arc::ptr_eq(&got[1], &apart));
    }

    #[test]
    fn one_asked_for_while_it_is_made_ahead_is_kept_and_another_released() {
        let [asked, left] = [b"1", b"2"].map(|code| taken_ahead(&pending(&[("vertex", b"stays"), ("pixel", code)])));
        // As `ready` and `start` have it.
        asked.asked.store(7, Ordering::Relaxed);
        asked_meanwhile(&asked);
        assert!(asked.stays(false) && !asked.ahead.load(Ordering::Relaxed));
        assert_eq!(asked.queue_state.load(Ordering::Relaxed), MAKING, "a second ask does not queue it");
        assert!(!left.stays(false) && left.warmed.load(Ordering::Relaxed));
        let sibling = taken_ahead(&pending(&[("vertex", b"stays"), ("pixel", b"3")]));
        sibling.keep.store(true, Ordering::Relaxed);
        assert!(sibling.stays(false), "marked to be kept while it was made");
        finished_ahead(&sibling, Some(true), Duration::ZERO);
        assert_eq!(left.queue_state.load(Ordering::Relaxed), NOT_QUEUED, "its first draw queues it");
        for p in [&asked, &left] {
            finished_ahead(p, Some(true), Duration::ZERO);
        }
    }

    #[test]
    fn the_switch_of_those_made_ahead_names_how_many_and_their_turns() {
        let of = [("", (2, None)), ("0", (0, None)), (" 12 ", (12, None)), ("2:20", (2, Some(20))), ("3:0", (3, None)), ("x", (2, None))];
        for (v, want) in of {
            assert_eq!(parse_ahead(v), want, "{v:?}");
        }
    }

    /// The counts the menu's hold, frame generation, the stall watch and the panel go by do not see
    /// one made ahead, until a draw asks for it. (Other tests of this process make pipelines too:
    /// tried until none does meanwhile.)
    #[test]
    fn one_made_ahead_is_counted_apart_until_a_draw_asks() {
        let counts = || {
            let [_, _, making, waiting] = super::super::host_counts();
            [making, waiting, TO_COMPILE.load(Ordering::Relaxed)]
        };
        let steps = |asks: bool| {
            let before = counts();
            let p = taken_ahead(&pending(&[("vertex", b"apart"), ("pixel", b"1")]));
            if asks {
                asked_meanwhile(&p);
            }
            let during = counts();
            finished_ahead(&p, Some(false), Duration::ZERO);
            (before, during, counts())
        };
        let seen = |asks: bool, more: u64| {
            (0..200).any(|_| {
                std::thread::sleep(Duration::from_millis(1));
                let (before, during, after) = steps(asks);
                during == [before[0] + more, before[1] + more, before[2]] && after == before
            })
        };
        assert!(seen(false, 0), "made ahead: none is being made, waited for or to compile");
        assert!(seen(true, 1), "asked for meanwhile: one is being made and waited for");
    }

    #[test]
    fn a_set_of_programs_has_one_place_whatever_the_state() {
        let place = |p: &Pending| std::ptr::from_ref(set_of(p).expect("a free place"));
        let first = pending(&[("vertex", b"place a"), ("pixel", b"place b")]);
        let same = pending(&[("vertex", b"place a"), ("pixel", b"place b")]);
        let other = pending(&[("vertex", b"place a"), ("pixel", b"place c")]);
        assert_eq!(place(&first), place(&same));
        assert_ne!(place(&first), place(&other));
        assert_ne!(place(&first), place(&Pending::quad_of(&first)), "a pixel program of its own");
    }

    #[test]
    fn a_disk_says_what_is_free_on_it() {
        assert!(free_bytes(&std::env::temp_dir()).is_some_and(|free| free > 0));
        assert_eq!(free_bytes(Path::new("no such folder of ours")), None);
    }

    /// A graphics state of a rasterizer's bias, target formats and a depth format.
    fn state(clamp: f32, slope: f32, targets: &[u32], depth: u32) -> Box<GraphicsState> {
        let words = |w: &[u32]| w.iter().flat_map(|w| w.to_le_bytes()).collect::<Vec<u8>>();
        let mut formats = targets.to_vec();
        formats.resize(8, 0);
        formats.push(targets.len() as u32);
        let raster = [3, 1, 0, 0, clamp.to_bits(), slope.to_bits(), 1, 0, 0, 0, 0];
        super::super::created::graphics_of(&[(10, words(&raster)), (15, words(&formats)), (16, words(&[depth]))])
    }

    #[test]
    fn the_shadow_pipeline_after_a_reset_has_half_the_bias() {
        let before = state(0.003, 1.8125, &[], 40);
        let after = before.shadow_after_reset().expect("a cascade's");
        assert_eq!(after.describe(), state(0.0015, 0.90625, &[], 40).describe());
        assert_ne!(after.describe(), before.describe());
        assert!(after.shadow_after_reset().is_none(), "it has none of its own");
        // The fourth cascade's, with the clamp's bits as the title's records have them.
        let fourth = state(f32::from_bits(0x3b75_c290), 2.265625, &[], 40).shadow_after_reset().expect("a cascade's");
        assert_eq!(fourth.describe(), state(f32::from_bits(0x3af5_c290), 1.1328125, &[], 40).describe());
        assert!(state(0.0, 0.0, &[], 40).shadow_after_reset().is_none());
    }

    #[test]
    fn the_target_sets_of_the_fades() {
        assert!(state(0.0, 0.0, &[29, 28, 28, 28, 34, 28], 20).fades());
        assert!(state(0.0, 0.0, &[], 20).fades());
        assert!(!state(0.0, 0.0, &[], 40).fades(), "another depth format");
        assert!(!state(0.0, 0.0, &[29, 28, 28, 28, 34], 20).fades(), "a target fewer");
        assert!(!state(0.0, 0.0, &[29, 28, 28, 28, 34, 10], 20).fades(), "another format");
    }
}
