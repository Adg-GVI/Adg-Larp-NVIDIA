// C4SECOND. SPDX-License-Identifier: GPL-3.0-or-later
//! A second form of the title's programs beside the first, so that one run can hold the two against each other
//! (docs/topics/core3-card.md "A second form of the programs").
//!
//! `LARP_SECOND_FORM=<passes>[:<programs>]` names the passes of the translator the second form has on top of the first's
//! (`loops`, `zeros`, `roots`, `lists`, or `all` for these; `fast`, `short`, `counts`, `steps`, `meets`, `whole`; `mesh`: mesh
//! programs stay mesh programs, `vertex`: they do not; joined by `+`) and the programs that get one (`vertex`, `mesh`, `pixel`,
//! `compute` or hashes, joined by `+`; every one without it). Unset: none, and nothing here runs.
//!
//! At the first draw or dispatch with a title pipeline its second one is queued for threads of its own ([`make`]): the same
//! state, each program in its second translation where that differs. While the cut `second` ([`crate::sixty::CUT_SECOND`]) is on
//! and it is made, [`of`] gives it in the first one's place. A program that a replacement stands for keeps its first form, and so
//! do the quad mask variants. The second pipelines are made whatever the cut is, so that a run's states differ in what the card
//! runs alone; the first run with a form compiles them (`queued` against `made` in the line), and later ones load them.

use std::cell::RefCell;
use std::collections::{HashMap, VecDeque};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, Condvar, Mutex, Once, OnceLock};

use super::Pending;
use crate::draw::steps::Steps;
use crate::pipeline::host::HostPipeline;
use crate::pipeline::{Shader, Translated};

/// The second form of a title pipeline.
#[derive(Default)]
pub(super) struct Form {
    queued: AtomicBool,
    /// None once made: it has none (its programs' second translations are the first ones, or it was refused).
    made: OnceLock<Option<Box<Made>>>,
}

/// It, and what a bind of it sets.
type Made = (HostPipeline, OnceLock<Option<Steps>>);

impl Form {
    /// The steps of `p`, if it is this one ([`super::steps_of`]).
    pub(super) fn steps(&self, p: &HostPipeline) -> Option<Option<&Steps>> {
        let made = self.made.get()?.as_deref()?;
        std::ptr::eq(&made.0, p).then(|| made.1.get_or_init(|| crate::draw::steps::lay(&made.0)).as_ref())
    }
}

/// What `LARP_SECOND_FORM` asks for.
#[derive(Debug, PartialEq, Eq)]
struct Asked {
    passes: u32,
    /// Stages and hashes; empty: every program.
    programs: Vec<String>,
}

impl Asked {
    fn parse(text: &str) -> Option<Asked> {
        let (passes, programs) = text.trim().split_once(':').unwrap_or((text.trim(), ""));
        let passes = passes.split('+').try_fold(0, |all, word| Some(all | larp_shader::emit::second_pass(word.trim())?))?;
        let programs = programs.split('+').map(|p| p.trim().to_owned()).filter(|p| !p.is_empty()).collect();
        Some(Asked { passes, programs })
    }

    fn takes(&self, stage: &str, hash: &str) -> bool {
        self.programs.is_empty() || self.programs.iter().any(|p| p == stage || p == hash)
    }
}

fn asked() -> Option<&'static Asked> {
    static ASKED: OnceLock<Option<Asked>> = OnceLock::new();
    ASKED
        .get_or_init(|| {
            let text = std::env::var("LARP_SECOND_FORM").ok().filter(|t| !t.trim().is_empty())?;
            let asked = Asked::parse(&text);
            match &asked {
                Some(asked) => {
                    tracing::info!(?asked, "c4second: a second form of the title's programs (LARP_SECOND_FORM), shown while the cut `second` is on");
                    crate::threadset::each_step(line);
                }
                None => tracing::warn!(text, "c4second: LARP_SECOND_FORM is not read: loops, zeros, roots, lists, all, fast, short, counts, steps, meets, whole, mesh or vertex, then :<stages or hashes>"),
            }
            asked
        })
        .as_ref()
}

/// Whether the run asks for a second form.
pub(crate) fn on() -> bool {
    asked().is_some()
}

/// Whether programs of the run may read a table's list as a root constant buffer.
#[inline]
pub(crate) fn lists() -> bool {
    asked().is_some_and(|a| a.passes & larp_shader::emit::second_pass("lists").unwrap_or(0) != 0)
}

/// What a draw or dispatch with `p` runs, whose first form is `first`.
#[inline]
pub(super) fn of<'a>(p: &'a Arc<Pending>, first: &'a HostPipeline) -> &'a HostPipeline {
    let Some(asked) = asked() else { return first };
    if p.base.is_some() {
        return first;
    }
    let form = &p.second;
    if !form.queued.load(Relaxed) && !form.queued.swap(true, Relaxed) {
        queue(p, asked);
    }
    if !crate::sixty::cut(crate::sixty::CUT_SECOND) {
        return first;
    }
    match form.made.get() {
        Some(Some(second)) => {
            count(N::Second);
            &second.0
        }
        Some(None) => {
            count(N::First);
            first
        }
        None => {
            count(N::NotYet);
            first
        }
    }
}

/// Threads that make second pipelines, below normal: `LARP_SECOND_MAKERS`, for a run that only makes them, or 4.
fn makers() -> usize {
    std::env::var("LARP_SECOND_MAKERS").ok().and_then(|n| n.trim().parse().ok()).filter(|n| (1..=16).contains(n)).unwrap_or(4)
}

/// At the title's flip wait: in a run that only makes them (more than 4 makers) a frame lasts 150 ms while many are left, which
/// leaves the makers the processor. Such a run's times say nothing until then.
pub(crate) fn warm_frame() {
    static LAST: Mutex<Option<std::time::Instant>> = Mutex::new(None);
    static WARMS: OnceLock<bool> = OnceLock::new();
    if !*WARMS.get_or_init(|| on() && makers() > 4) {
        return;
    }
    let left = QUEUE.0.lock().unwrap_or_else(|e| e.into_inner()).len();
    let mut last = LAST.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(before) = last.filter(|_| left > 50) {
        std::thread::sleep(std::time::Duration::from_millis(150).saturating_sub(before.elapsed()));
    }
    *last = Some(std::time::Instant::now());
}
static QUEUE: (Mutex<VecDeque<Arc<Pending>>>, Condvar) = (Mutex::new(VecDeque::new()), Condvar::new());

fn queue(p: &Arc<Pending>, asked: &'static Asked) {
    static BEGUN: Once = Once::new();
    BEGUN.call_once(|| {
        for _ in 0..makers() {
            let spawned = std::thread::Builder::new().name("larp-second-form".into()).spawn(move || {
                // SAFETY: a plain call on our own thread.
                unsafe {
                    use windows::Win32::System::Threading::*;
                    let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_BELOW_NORMAL);
                }
                loop {
                    let p = {
                        let mut all = QUEUE.0.lock().unwrap_or_else(|e| e.into_inner());
                        loop {
                            match all.pop_front() {
                                Some(p) => break p,
                                None => all = QUEUE.1.wait(all).unwrap_or_else(|e| e.into_inner()),
                            }
                        }
                    };
                    let began = std::time::Instant::now();
                    let made = make(&p, asked);
                    MADE[usize::from(made.is_none())].fetch_add(1, Relaxed);
                    MADE[2].fetch_add(began.elapsed().as_micros() as u64, Relaxed);
                    let _ = p.second.made.set(made);
                }
            });
            if let Err(e) = spawned {
                tracing::warn!(error = %e, "c4second: no thread for the second pipelines");
            }
        }
    });
    QUEUED.fetch_add(1, Relaxed);
    let mut all = QUEUE.0.lock().unwrap_or_else(|e| e.into_inner());
    // Compute programs first: few pipelines, near half of the card's time.
    if p.graphics.is_none() {
        all.push_front(p.clone());
    } else {
        all.push_back(p.clone());
    }
    drop(all);
    QUEUE.1.notify_one();
}

fn make(p: &Pending, asked: &Asked) -> Option<Box<Made>> {
    let mut differs = false;
    let shaders: Vec<Arc<Shader>> = p
        .shaders
        .iter()
        .map(|s| match shader(s, asked) {
            Some(second) => {
                differs = true;
                second
            }
            None => s.clone(),
        })
        .collect();
    if !differs {
        return None;
    }
    let made = HostPipeline::new(&shaders, p.graphics.as_deref(), false);
    if made.is_none() {
        REFUSED.fetch_add(1, Relaxed);
        tracing::warn!(?shaders, "c4second: a second pipeline is refused, the first stays");
    }
    Some(Box::new((made?, OnceLock::new())))
}

/// The second form of `of`, once for all pipelines with it; none where the first one stays.
fn shader(of: &Arc<Shader>, asked: &Asked) -> Option<Arc<Shader>> {
    type Cell = Arc<OnceLock<Option<Arc<Shader>>>>;
    // (By the shared object, which is never let go.)
    static ALL: Mutex<Option<HashMap<usize, Cell>>> = Mutex::new(None);
    let cell = {
        let mut all = ALL.lock().unwrap_or_else(|e| e.into_inner());
        all.get_or_insert_with(HashMap::new).entry(Arc::as_ptr(of) as usize).or_default().clone()
    };
    cell.get_or_init(|| {
        if of.raw || !asked.takes(of.stage, &of.hash) {
            return None;
        }
        let first = of.translated().filter(|t| !t.replaced)?;
        let host = match crate::shader_cache::host_shader_second(&of.container, asked.passes) {
            Ok(host) => host,
            Err(error) => {
                tracing::warn!(stage = of.stage, hash = %of.hash, %error, "c4second: a program does not translate in its second form");
                return None;
            }
        };
        let same = host.dxil == first.host.dxil;
        PROGRAMS[usize::from(same)].fetch_add(1, Relaxed);
        if same {
            return None;
        }
        PROGRAMS[2].fetch_add(u64::from(!host.rooted.is_empty()), Relaxed);
        PROGRAMS[3].fetch_add(host.rooted.len() as u64, Relaxed);
        let translated = OnceLock::new();
        let _ = translated.set(Some(Translated {
            host,
            used: first.used.clone(),
            stores: first.stores,
            stores_by_address: first.stores_by_address,
            stores_images: first.stores_images,
            threads: first.threads,
            replaced: false,
        }));
        Some(Arc::new(Shader {
            stage: of.stage,
            hash: of.hash.clone(),
            container: of.container.clone(),
            translated,
            quad: OnceLock::new(),
            masks: OnceLock::new(),
            raw: false,
        }))
    })
    .clone()
}

static QUEUED: AtomicU64 = AtomicU64::new(0);
/// Pipelines made and those that have no second form, and the microseconds both took.
static MADE: [AtomicU64; 3] = [const { AtomicU64::new(0) }; 3];
static REFUSED: AtomicU64 = AtomicU64::new(0);
/// Programs whose second translation is another, those where it is the same, those of the first with root constant buffers for
/// constants of tables, and how many of these buffers.
static PROGRAMS: [AtomicU64; 4] = [const { AtomicU64::new(0) }; 4];

/// What draws and dispatches count. The asks for a pipeline (a draw asks more than once) with the cut on: answered with the
/// second one, with the first because there is no second, because it is not made yet. The root constant buffers bound for constants
/// of tables: where they lie in the heap's card buffer, in memory of the list's, copied for being off 256 bytes, such a copy
/// named again by its list; the copies by what the title keeps there (its frames' memory, its materials' pool, the rest); the zeros of no
/// constants. The tables' lists bound so: where they lie, copied. And what is 0 in a sound run: no word for the entry, the word of
/// another view, a place off 256 bytes, no list for the table.
#[derive(Clone, Copy)]
pub(crate) enum N {
    Second,
    First,
    NotYet,
    InPlace,
    Own,
    Copied,
    CopiedAgain,
    OfFrame,
    OfMaterials,
    OfRest,
    Null,
    Listed,
    ListCopied,
    NoWord,
    Other,
    Off256,
    NoList,
}
const KINDS: usize = N::NoList as usize + 1;
const NAMES: [&str; KINDS] =
    ["second", "first", "not_yet", "in_place", "own", "copied", "copied_again", "of_frame", "of_materials", "of_rest",
     "null", "lists", "lists_copied", "no_word", "other", "off_256", "no_list"];
const FAULTS: usize = N::NoWord as usize;
static TOTAL: [AtomicU64; KINDS] = [const { AtomicU64::new(0) }; KINDS];

pub(crate) fn count(n: N) {
    thread_local!(static HERE: RefCell<([u32; KINDS], u32)> = const { RefCell::new(([0; KINDS], 0)) });
    HERE.with_borrow_mut(|(counts, asks)| {
        counts[n as usize] += 1;
        *asks += 1;
        if *asks < 256 {
            return;
        }
        for (total, by) in TOTAL.iter().zip(&*counts).filter(|(_, by)| **by != 0) {
            total.fetch_add(u64::from(*by), Relaxed);
        }
        (*counts, *asks) = ([0; KINDS], 0);
    });
}

/// The line every 5 s.
fn line() {
    static HELD: crate::threadset::Held = crate::threadset::Held::new();
    static FRAMES: AtomicU64 = AtomicU64::new(0);
    let now = crate::frame::current();
    let frames = now.saturating_sub(FRAMES.swap(now, Relaxed)).max(1);
    let each = |k: usize| match TOTAL[k].swap(0, Relaxed) {
        n if k >= FAULTS => format!("{}={n}", NAMES[k]),
        n => format!("{}={:.0}", NAMES[k], n as f64 / frames as f64),
    };
    let counts: Vec<String> = (0..KINDS).map(each).collect();
    let n = |of: &AtomicU64| of.load(Relaxed);
    tracing::info!(
        target: "larp_gpu::dropit",
        "c4second: cut={} frames={frames} pipelines [queued={} made={} without={} refused={} ms={}] programs [other={} same={} \
         rooted={} buffers={}] a_frame [{}] in_all [{}]",
        HELD.over(crate::sixty::CUT_SECOND),
        n(&QUEUED),
        n(&MADE[0]),
        n(&MADE[1]),
        n(&REFUSED),
        n(&MADE[2]) / 1000,
        n(&PROGRAMS[0]),
        n(&PROGRAMS[1]),
        n(&PROGRAMS[2]),
        n(&PROGRAMS[3]),
        counts[..FAULTS].join(" "),
        counts[FAULTS..].join(" "),
    );
}

#[cfg(test)]
mod c4second_tests {
    use super::Asked;

    #[test]
    fn c4second_the_switch_names_passes_and_programs() {
        let bits = |word| larp_shader::emit::second_pass(word).unwrap();
        let all = Asked::parse("all").unwrap();
        assert_eq!(all.passes, bits("loops") | bits("zeros") | bits("roots") | bits("lists"));
        assert!(all.takes("pixel", "a") && all.takes("compute", "b"));
        assert_eq!(Asked::parse("all+fast+short").unwrap().passes, all.passes | bits("fast") | bits("short"));
        let some = Asked::parse(" loops+roots : compute+0123456789abcdef ").unwrap();
        assert_eq!(some.passes, bits("loops") | bits("roots"));
        assert!(some.takes("compute", "b") && some.takes("pixel", "0123456789abcdef") && !some.takes("pixel", "b"));
        assert_eq!(Asked::parse("loops+nothing"), None);
        assert_eq!(Asked::parse(""), None);
    }
}
