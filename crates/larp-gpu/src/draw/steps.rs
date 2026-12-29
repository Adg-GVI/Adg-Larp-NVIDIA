// C4STEPS. SPDX-License-Identifier: GPL-3.0-or-later
//! What a draw or dispatch of a pipeline has to have set, laid out once in one run of memory
//! ([`crate::sixty::CUT_STEPS`]; docs/topics/core3-cpu.md "A pipeline's steps").
//!
//! **What it takes the place of.** [`super::State::bind_stages`] walks each stage's plan, translation and lists of root
//! parameters where the pipeline's making left them: some ten small allocations a stage, each cold at most of the 20,000
//! binds a frame (a list goes from pipeline to pipeline). c4prof4 shows the time spread over the first touch of each.
//!
//! **What stands here.** [`Steps`] holds the same in lines of 64 bytes, one after the other, asked for before the bind needs
//! them: the tables with the bits a table's words are tested against, the user data as runs of root constants, the root views
//! with what each is. The tables of all stages are looked at under one reading of the counts they stand by
//! ([`super::State::native_begin`]), read again after a stage whose tables had work.
//!
//! **What goes the other way whole**: a pipeline with a stage that has more to do at a bind than its tables, constants and
//! views ([`odd`]: title memory by address, ray tracing's structures, a replacement's inputs and counters), a dispatch while
//! ray tracing is off (`crate::nort`: its programs are replaced), a pipeline of the layer's own, diagnostics builds.
//!
//! After Darner's `StagePlan` (GPL-3.0), which compiles its draws so; the layout and what is in it are ours.
//!
//! With `LARP_NATIVE_CHECK` a bind by steps is followed by the bind it takes the place of, which then finds every root argument
//! sent: one it sends is counted (`steps_different`, 0) and the first are said. A bind in which either way took memory of its
//! own for the draw names another place each time and is not compared (`steps_fresh`), nor is one between whose two ways another
//! thread moved what the tables stand by (`steps_moved`: built again, they lie elsewhere).

use std::cell::Cell;
use std::collections::BTreeMap;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};

use larp_shader::RootType;
use larp_shader::emit::{self, sites};
use windows::Win32::Graphics::Direct3D12::D3D12_GPU_DESCRIPTOR_HANDLE;

use super::native::{self, STEPS_COMPARED, STEPS_DIFFERENT, STEPS_FRESH, STEPS_MOVED, STEPS_RUN, Sums, Table};
use super::{Arg, Asker, Root, STORES, State, bind_part, root_srv_at, root_view, view_bias};
use crate::host::HostList;
use crate::pipeline::host::{HostPipeline, Stage, TablePlan};

/// A line of the processor's caches.
#[derive(Clone, Copy)]
#[repr(C, align(64))]
struct Line([u32; LINE]);
const LINE: usize = 16;

/// Stages a pipeline has at most here (more: the other way).
const STAGES: usize = 4;
/// Dwords of user data a stage has at most: a root signature's.
const DWORDS: usize = 64;

/// What may be laid out in lines and read back.
///
/// # Safety
/// Any bytes are one, it has no padding, its size is a multiple of 4 and its alignment 4 to 64.
unsafe trait Plain: Copy {}

/// `n` items from word `at` of the lines on.
#[derive(Clone, Copy, Default)]
#[repr(C)]
struct Span {
    at: u16,
    n: u16,
}

/// A stage: what it is, its user data's root parameter and size, and where its parts lie.
#[derive(Clone, Copy, Default)]
#[repr(C)]
pub(super) struct StageStep {
    flags: u32,
    param: u32,
    dwords: u32,
    tables: Span,
    words: Span,
    views: Span,
}
// SAFETY: numbers, 24 bytes.
unsafe impl Plain for StageStep {}

/// It reads its tables through lists; its program stores; it has user data; tables of samplers alone.
const LISTS: u32 = 1;
const STORING: u32 = 2;
const DATA: u32 = 4;
const SAMPLERS: u32 = 8;

/// A table, as [`TablePlan`]: the entries it names (how many up to the last, and their bits), those it takes as slots.
#[derive(Clone, Copy, Default)]
#[repr(C, align(4))]
pub(super) struct TableStep {
    pub(super) slot: u8,
    flags: u8,
    named: u16,
    named_bits: Span,
    slot_bits: Span,
}
// SAFETY: numbers, 12 bytes.
unsafe impl Plain for TableStep {}
// SAFETY: a number.
unsafe impl Plain for u64 {}

/// The stage picks entries by a constant or moves halves; takes every entry as a slot.
const PICKS: u8 = 1;
const EVERY_SLOT: u8 = 2;

impl TableStep {
    /// [`TablePlan::as_they_are`].
    pub(super) fn as_they_are(&self) -> u32 {
        if self.flags != 0 || self.slot_bits.n != 0 { u32::MAX } else { u32::from(self.named) }
    }

    pub(super) fn named_bits<'a>(&self, steps: &'a Steps) -> &'a [u64] {
        steps.part(self.named_bits)
    }

    /// [`TablePlan::takes`].
    pub(super) fn takes(&self, steps: &Steps, t: &Table, rest: bool) -> bool {
        if !rest {
            return self.as_they_are() <= t.len();
        }
        self.flags & PICKS == 0
            && u32::from(self.named) <= t.len()
            && !t.viewed(self.flags & EVERY_SLOT != 0, steps.part(self.slot_bits))
    }
}

/// Dwords of user data from `to` on: `n` root constants from `dword` on, a table's word, or a value of the host's (`kind`).
#[derive(Clone, Copy, Default)]
#[repr(C)]
struct Word {
    dword: u32,
    kind: u32,
    to: u16,
    n: u16,
    slot: u8,
    what: u8,
    none: u16,
}
// SAFETY: numbers, 16 bytes.
unsafe impl Plain for Word {}
const CONSTANTS: u8 = 0;
const TABLE: u8 = 1;
const HOST: u8 = 2;

/// A root view: our root parameter, the title's, what it is; with [`ROOTED`] the table's entry.
#[derive(Clone, Copy, Default)]
#[repr(C)]
struct View {
    param: u32,
    slot: u8,
    what: u8,
    entry: u16,
}
// SAFETY: numbers, 8 bytes.
unsafe impl Plain for View {}
const CBV: u8 = 0;
const SRV: u8 = 1;
/// (Its shader adds the bytes the view begins early by.)
const SRV_BIASED: u8 = 2;
const TABLES: u8 = 3;
const STRIDES: u8 = 4;
const SHIFTS: u8 = 5;
const UAV: u8 = 6;
/// C4SECOND: constants of a table ([`State::rooted_view`]).
const ROOTED: u8 = 7;

/// A pipeline's steps.
pub(crate) struct Steps {
    lines: Box<[Line]>,
    stages: Span,
}

impl Steps {
    /// The steps of `p`, or why it has none.
    pub(crate) fn of(p: &HostPipeline) -> Result<Steps, &'static str> {
        if p.stages.is_empty() || p.stages.len() > STAGES {
            return Err("its stages");
        }
        let mut out = Laid::default();
        let stages = out.put(&vec![StageStep::default(); p.stages.len()])?;
        for (i, s) in p.stages.iter().enumerate() {
            let step = out.stage(s)?;
            out.again(stages, i, step);
        }
        Ok(Steps { lines: out.lines(), stages })
    }

    fn part<T: Plain>(&self, s: Span) -> &[T] {
        // SAFETY: `Laid::put` laid `n` whole items there, on their alignment from the first line's start.
        unsafe { std::slice::from_raw_parts(self.lines.as_ptr().cast::<u32>().add(usize::from(s.at)).cast(), usize::from(s.n)) }
    }

    pub(super) fn tables(&self, stage: &StageStep) -> &[TableStep] {
        self.part(stage.tables)
    }

    /// Asks the processor for the lines.
    #[inline]
    pub(crate) fn ahead(&self) {
        use core::arch::x86_64::{_MM_HINT_T0, _mm_prefetch};
        for line in self.lines.iter().take(12) {
            // SAFETY: a hint, at a live address.
            unsafe { _mm_prefetch::<_MM_HINT_T0>(std::ptr::from_ref(line).cast()) };
        }
    }
}

/// Pipelines laid out so far, and those without steps by why.
static LAID: AtomicU32 = AtomicU32::new(0);
static WITHOUT: Mutex<BTreeMap<&str, u32>> = Mutex::new(BTreeMap::new());

/// The steps of `p`, counted.
pub(crate) fn lay(p: &HostPipeline) -> Option<Steps> {
    match Steps::of(p) {
        Ok(steps) => {
            LAID.fetch_add(1, Relaxed);
            Some(steps)
        }
        Err(why) => {
            *WITHOUT.lock().unwrap_or_else(|e| e.into_inner()).entry(why).or_default() += 1;
            None
        }
    }
}

/// How many pipelines have steps and how many not, for the line of the tables.
pub(super) fn pipelines() -> String {
    let without = WITHOUT.lock().unwrap_or_else(|e| e.into_inner());
    let why = without.iter().map(|(why, n)| format!(" {}={n}", why.replace(' ', "_")));
    format!("with_steps={}{}", LAID.load(Relaxed), why.collect::<String>())
}

/// The lines while they are laid out.
#[derive(Default)]
struct Laid {
    words: Vec<u32>,
}

impl Laid {
    fn put<T: Plain>(&mut self, items: &[T]) -> Result<Span, &'static str> {
        const { assert!(size_of::<T>().is_multiple_of(4) && align_of::<T>() >= 4 && align_of::<T>() <= 64) };
        while !(self.words.len() * 4).is_multiple_of(align_of::<T>()) {
            self.words.push(0);
        }
        let (Ok(at), Ok(n)) = (self.words.len().try_into(), items.len().try_into()) else {
            return Err("too long");
        };
        // SAFETY: `Plain`: whole dwords, no padding.
        self.words.extend_from_slice(unsafe { std::slice::from_raw_parts(items.as_ptr().cast(), size_of_val(items) / 4) });
        Ok(Span { at, n })
    }

    /// Item `i` of `span` anew.
    fn again(&mut self, span: Span, i: usize, item: StageStep) {
        const N: usize = size_of::<StageStep>() / 4;
        // SAFETY: `Plain`.
        let words: [u32; N] = unsafe { std::mem::transmute(item) };
        let at = usize::from(span.at) + i * N;
        self.words[at..at + N].copy_from_slice(&words);
    }

    fn lines(&self) -> Box<[Line]> {
        // (One at least, so that an empty part's address is in it.)
        let mut lines = vec![Line([0; LINE]); self.words.len().div_ceil(LINE).max(1)].into_boxed_slice();
        for (line, words) in lines.iter_mut().zip(self.words.chunks(LINE)) {
            line.0[..words.len()].copy_from_slice(words);
        }
        lines
    }

    fn stage(&mut self, s: &Stage) -> Result<StageStep, &'static str> {
        if let Some(why) = odd(s) {
            return Err(why);
        }
        let mut step = StageStep::default();
        for (bit, on) in [
            (LISTS, s.plan.lists),
            (STORING, s.near.stores),
            (DATA, s.user_data.is_some()),
            (SAMPLERS, !s.plan.lists && !s.plan.table_used.is_empty()),
        ] {
            step.flags |= if on { bit } else { 0 };
        }
        let mut tables = Vec::new();
        for t in &s.plan.tables {
            tables.push(self.table(t)?);
        }
        step.tables = self.put(&tables)?;
        if let Some((param, dwords)) = s.user_data {
            (step.param, step.dwords) = (param, dwords);
            step.words = self.put(&words(s, dwords)?)?;
        }
        step.views = self.put(&views(s)?)?;
        Ok(step)
    }

    fn table(&mut self, t: &TablePlan) -> Result<TableStep, &'static str> {
        let picks = !(t.indexed.is_empty() && t.halves.is_empty() && t.half_dwords.is_empty());
        Ok(TableStep {
            slot: t.slot,
            flags: if picks { PICKS } else { 0 } | if t.every_slot { EVERY_SLOT } else { 0 },
            named: t.named.len().try_into().map_err(|_| "too long")?,
            named_bits: self.put(&t.named_bits)?,
            slot_bits: self.put(&t.slot_bits)?,
        })
    }
}

/// Why a stage has no steps: what a bind does for it beside its tables, constants and views.
fn odd(s: &Stage) -> Option<&'static str> {
    match () {
        () if s.walks_listed || s.heap_structures || s.plan.structures => Some("structures"),
        () if s.plan.memory => Some("title memory by address"),
        () if !s.inputs.is_empty() || !s.input_sources.is_empty() => Some("a replacement's inputs"),
        () if s.counts => Some("a replacement's counters"),
        () => None,
    }
}

/// The stage's user data, runs of root constants as one.
fn words(s: &Stage, dwords: u32) -> Result<Vec<Word>, &'static str> {
    if dwords as usize > DWORDS {
        return Err("its user data");
    }
    let mut out: Vec<Word> = Vec::new();
    for u in &s.near.user_data {
        if u.index >= dwords {
            return Err("its user data");
        }
        let word = Word { dword: u.dword, kind: 0, to: u.index as u16, n: 1, slot: u.slot, what: CONSTANTS, none: 0 };
        match u.root {
            RootType::Constants => match out.last_mut() {
                Some(w)
                    if w.what == CONSTANTS
                        && w.slot == u.slot
                        && u32::from(w.to) + u32::from(w.n) == u.index
                        && w.dword + u32::from(w.n) == u.dword =>
                {
                    w.n += 1;
                }
                _ => out.push(word),
            },
            RootType::Table => out.push(Word { what: TABLE, ..word }),
            RootType::Other(kind) if kind != emit::USER_MEMORY_BASE => out.push(Word { what: HOST, kind, ..word }),
            _ => return Err("its user data"),
        }
    }
    Ok(out)
}

/// The stage's root views in the order a bind sets them: constants, shader resources, unordered access.
fn views(s: &Stage) -> Result<Vec<View>, &'static str> {
    let of = |&(slot, param): &(u8, u32), what: u8| View { param, slot, what, entry: 0 };
    let mut out = Vec::new();
    for v in &s.root_cbvs {
        out.push(match v.0.checked_sub(emit::ROOTED_CBV) {
            Some(k) => {
                let (slot, entry) = s.translated().host.rooted[usize::from(k)];
                View { param: v.1, slot, what: ROOTED, entry: entry.try_into().map_err(|_| "too long")? }
            }
            None => of(v, CBV),
        });
    }
    for v in &s.root_srvs {
        let slot = v.0;
        let layers = crate::shader_replace::is_input_slot(slot)
            || slot == crate::shader_replace::SLOT_OPENINGS
            || slot == emit::SLOT_MEMORY
            || sites::is_rtas_slot(slot);
        let what = match slot {
            _ if layers => return Err("a view of the layer's"),
            emit::SLOT_TABLES => TABLES,
            emit::SLOT_STRIDES => STRIDES,
            emit::SLOT_SHIFTS => SHIFTS,
            _ if s.plan.biased(slot) => SRV_BIASED,
            _ => SRV,
        };
        out.push(of(v, what));
    }
    for v in &s.root_uavs {
        if crate::rt::is_positions_slot(v.0) || v.0 == sites::SLOT_RT_COUNTS || v.0 == emit::SLOT_FAULTS {
            return Err("a view of the layer's");
        }
        out.push(of(v, UAV));
    }
    Ok(out)
}

thread_local! {
    /// Times a bind of this thread took memory for its draw alone, with the check ([`fresh`]).
    static FRESH: Cell<u32> = const { Cell::new(0) };
    /// The same, of what the tables stand by: the number it had at the last look, and the times it was another at the next
    /// ([`stands_by`], [`moved`]).
    static MOVES: Cell<(u64, u32)> = const { Cell::new((0, 0)) };
}

/// With the check: the tables looked at next stand by `epoch`.
pub(super) fn stands_by(epoch: u64) {
    let (last, n) = MOVES.get();
    MOVES.set((epoch, n.wrapping_add(u32::from(last != epoch))));
}

/// With the check: the title wrote a persistent table since its words were made.
pub(super) fn moved() {
    let (last, n) = MOVES.get();
    MOVES.set((last, n.wrapping_add(1)));
}

/// A bind took memory for its draw alone: a second bind would name another place.
pub(super) fn fresh() {
    if native::checked() {
        FRESH.set(FRESH.get().wrapping_add(1));
    }
}

/// What a stage's tables came to: the view its lists are read through, and its part of `made`.
/// (and whether that is in the one memory).
type Read = (Option<D3D12_GPU_DESCRIPTOR_HANDLE>, usize, usize, bool);

impl State {
    /// [`State::bind_stages`] by `steps`, `p`'s.
    pub(super) fn bind_by_steps(
        &mut self,
        list: &HostList,
        p: &HostPipeline,
        steps: &Steps,
        compute: bool,
        k: usize,
        mark: &mut u64,
    ) -> bool {
        // (Lent out for the call and put back.)
        let mut made = std::mem::take(&mut self.scratch.made);
        made.clear();
        let mut read: [Read; STAGES] = [(None, 0, 0, false); STAGES];
        let mut done = self.steps_tables(list, p, steps, compute, &mut made, &mut read);
        STORES.set(true);
        bind_part(k, 2, mark); // the tables' lists
        for (st, &(view, from, to, native)) in steps.part::<StageStep>(steps.stages).iter().zip(&read) {
            done = done && self.steps_stage(list, steps, st, compute, (view, native), &made[from..to], k, mark);
        }
        self.scratch.made = made;
        done
    }

    /// The tables of every stage: the views and words put into `read` and `made`. False if a stage cannot run.
    fn steps_tables(
        &mut self,
        list: &HostList,
        p: &HostPipeline,
        steps: &Steps,
        compute: bool,
        made: &mut Vec<(u8, u32)>,
        read: &mut [Read; STAGES],
    ) -> bool {
        let mut words = std::mem::take(&mut self.scratch.words);
        let mut starts = std::mem::take(&mut self.scratch.starts);
        let mut selected = std::mem::take(&mut self.scratch.selected);
        let mut sums = Sums::default();
        sums.of[STEPS_RUN] = 1;
        let mut tm = 0;
        let way = native::on();
        let mut begun = None;
        let mut whole = true;
        for (i, st) in steps.part::<StageStep>(steps.stages).iter().enumerate() {
            let from = made.len();
            if st.flags & LISTS == 0 {
                if st.flags & SAMPLERS != 0 {
                    STORES.set(st.flags & STORING != 0);
                    self.sampler_tables(list, &p.stages[i].plan.table_used, compute);
                }
                read[i] = (None, from, from, false);
                continue;
            }
            STORES.set(st.flags & STORING != 0);
            if way && begun.is_none() {
                begun = self.native_begin(list, compute, &mut tm);
            }
            let mut view = None;
            let mut worked = false;
            if let Some((bind, whole)) = &begun {
                words.clear();
                starts.clear();
                let lists = (&mut words, &mut starts, &mut selected);
                let plan = &p.stages[i].plan;
                let done = self.native_stage(bind, plan, Some((steps, st)), made, lists, &mut sums, &mut tm, &mut worked);
                view = done.map(|()| *whole);
            }
            if worked {
                // (What a table's work may have moved is read again for the next stage's.)
                begun = None;
            }
            let native = view.is_some();
            if view.is_none() {
                fresh();
                let mut other = Vec::new();
                // (The native way has just failed, or the bind has none.)
                view = self.table_lists(list, &p.stages[i], &p.stages[i].plan, compute, &mut other, true);
                made.append(&mut other);
            }
            if view.is_none() || made[from..].iter().any(|m| m.1 == u32::MAX) {
                once!(
                    "draw: dropped, its tables' lists could not be made (a table nothing described, no scratch memory or \
                     no free slot)"
                );
                whole = false;
                break;
            }
            read[i] = (view, from, made.len(), native);
        }
        self.native_end(&mut sums);
        self.scratch.words = words;
        self.scratch.starts = starts;
        self.scratch.selected = selected;
        whole
    }

    /// A stage's user data and root views, its tables read through `view` at the places `made`.
    #[allow(clippy::too_many_arguments)]
    fn steps_stage(
        &mut self,
        list: &HostList,
        steps: &Steps,
        st: &StageStep,
        compute: bool,
        (view, native): (Option<D3D12_GPU_DESCRIPTOR_HANDLE>, bool),
        made: &[(u8, u32)],
        k: usize,
        mark: &mut u64,
    ) -> bool {
        if st.flags & DATA != 0 {
            let mut values = [0u32; DWORDS];
            for w in steps.part::<Word>(st.words) {
                let (to, n) = (usize::from(w.to), usize::from(w.n));
                match w.what {
                    CONSTANTS => {
                        let from = w.dword as usize;
                        match self.roots_ref(compute).get(usize::from(w.slot)) {
                            Some(Root::Constants(c)) if from + n <= c.len() => {
                                values[to..to + n].copy_from_slice(&c[from..from + n]);
                            }
                            _ => {
                                for i in 0..n {
                                    values[to + i] = self.user_value(compute, w.slot, RootType::Constants, w.dword + i as u32);
                                }
                            }
                        }
                    }
                    TABLE => {
                        values[to] = match made.iter().find(|m| m.0 == w.slot) {
                            Some(&(_, place)) => place,
                            None => self.user_value(compute, w.slot, RootType::Table, w.dword),
                        }
                    }
                    _ if w.kind == emit::USER_VIEW_BIAS => {
                        let roots = if compute { &self.compute } else { &self.graphics };
                        values[to] = view_bias(roots, &self.upload_blocks, w.slot, |a| self.memo.find(a, 1, Asker::ViewBias));
                    }
                    _ => values[to] = self.host_word(compute, w.kind, w.slot, w.dword, None),
                }
            }
            // SAFETY: an open list; the values cover the parameter.
            unsafe { self.sent.constants(list, compute, st.param, &values[..st.dwords as usize]) };
        }
        bind_part(k, 4, mark); // user data
        let mut unordered = false;
        for v in steps.part::<View>(st.views) {
            let (slot, param) = (usize::from(v.slot), v.param);
            let bound = match self.roots_ref(compute).get(slot) {
                Some(&Root::View(address, size)) => Some((address, size)),
                _ => None,
            };
            match v.what {
                TABLES => {
                    if let Some(handle) = view {
                        // SAFETY: an open list; the slot is in the bound view heap and the list holds the words.
                        unsafe { self.sent.set(list, compute, param, Arg::Table, handle.ptr) };
                    }
                }
                STRIDES => match self.heap_buffers(list) {
                    // SAFETY: an open list; the table lives as long as the heap the list holds.
                    Some(gpu) => unsafe { self.sent.set(list, compute, param, Arg::Srv, gpu) },
                    None => once!("view heap: a shader picks buffers from one that is not set"),
                },
                SHIFTS => match self.view_shifts(list) {
                    // SAFETY: an open list; the list holds the table.
                    Some(gpu) => unsafe { self.sent.set(list, compute, param, Arg::Srv, gpu) },
                    None => once!("view heap: a shader reads buffers through one that is not set"),
                },
                SRV | SRV_BIASED => {
                    // (A root view left unset is undefined: zeros.)
                    let gpu = match bound {
                        Some((address, size)) => self.root_srv(list, address, size, v.what == SRV_BIASED),
                        None => {
                            once!(slot, "root view: a shader reads one the title did not set");
                            None
                        }
                    };
                    if !root_srv_at(&mut self.sent, list, gpu, param, compute) {
                        return false;
                    }
                }
                CBV => {
                    let Some((address, size)) = bound else {
                        once!(slot, "root view: a shader reads one the title did not set");
                        // (Left unset it is undefined: zeros.)
                        if let Some(gpu) = crate::shadow::zeros() {
                            // SAFETY: an open list; the buffer lives as long as the process.
                            unsafe { self.sent.set(list, compute, param, Arg::Cbv, gpu) };
                        }
                        continue;
                    };
                    // (Inside a block the list handed out: the block's bytes, on 256 bytes of it only.)
                    let block = self.upload_view(list, address).map(|(_, _, gpu, _)| gpu).filter(|gpu| gpu % 256 == 0);
                    let Some(gpu) = block.or_else(|| root_view(list, &mut self.memo, address, size)) else {
                        continue;
                    };
                    // SAFETY: an open list; the address is in live memory.
                    unsafe { self.sent.set(list, compute, param, Arg::Cbv, gpu) };
                }
                ROOTED => {
                    if let Some(gpu) = self.rooted_view(list, compute, (v.slot, u32::from(v.entry)), native) {
                        // SAFETY: an open list; the address is in live memory.
                        unsafe { self.sent.set(list, compute, param, Arg::Cbv, gpu) };
                    }
                }
                _ => {
                    if !std::mem::replace(&mut unordered, true) {
                        bind_part(k, 5, mark); // root CBVs and SRVs
                    }
                    if bound.is_none() {
                        once!(slot, "root view: a shader writes through one the title did not set");
                    }
                    if !self.root_uav(list, bound.map(|b| b.0), param, compute, st.flags & STORING != 0) {
                        return false;
                    }
                }
            }
        }
        bind_part(k, if unordered { 6 } else { 5 }, mark);
        true
    }

    /// With the check: the bind by steps, then the one it takes the place of, which is to find every root argument sent.
    pub(super) fn steps_checked(
        &mut self,
        list: &HostList,
        p: &HostPipeline,
        steps: &Steps,
        compute: bool,
        k: usize,
        mark: &mut u64,
    ) -> bool {
        let before = FRESH.get();
        // (From the first look of this bind's on.)
        let first = self.native_begin(list, compute, &mut 0).is_some().then(|| MOVES.get().1);
        let done = self.bind_by_steps(list, p, steps, compute, k, mark);
        let sends = self.sent.sends;
        let other = self.bind_stages(list, p, compute, k, mark);
        let again = self.sent.sends.wrapping_sub(sends);
        let how = match () {
            () if FRESH.get() != before => STEPS_FRESH,
            () if done == other && again == 0 => STEPS_COMPARED,
            () if done == other && first.is_some_and(|first| first != MOVES.get().1) => STEPS_MOVED,
            () => STEPS_DIFFERENT,
        };
        let mut sums = Sums::default();
        sums.of[how] = 1;
        native::add(&sums);
        if how == STEPS_DIFFERENT {
            static SAID: AtomicU32 = AtomicU32::new(0);
            if SAID.fetch_add(1, Relaxed) < 8 {
                let (param, kind) = self.sent.last;
                tracing::warn!(
                    pipeline = %p.name,
                    compute,
                    by_steps = done,
                    other_way = other,
                    again,
                    param,
                    kind,
                    "a pipeline's steps: the other way sent a root argument that the steps had not (the first 8 are said)"
                );
            }
        }
        other
    }
}

#[cfg(test)]
mod c4steps_tests {
    use super::*;

    #[test]
    fn c4steps_parts_read_back_as_they_were_laid() {
        let mut out = Laid::default();
        let view = out.put(&[View { param: 7, slot: 3, what: UAV, entry: 0 }]).unwrap();
        let table = out.put(&[TableStep { slot: 9, named: 70, ..TableStep::default() }]).unwrap();
        // (On 8 bytes, after a part that ends on 4.)
        let bits = out.put(&[1u64 << 63 | 5, 2]).unwrap();
        assert_eq!((view.at, table.at, bits.at), (0, 2, 6));
        let none = out.put::<Word>(&[]).unwrap();
        let steps = Steps { lines: out.lines(), stages: none };
        let v = steps.part::<View>(view)[0];
        assert_eq!((v.param, v.slot, v.what), (7, 3, UAV));
        let t = steps.part::<TableStep>(table)[0];
        assert_eq!((t.slot, t.named), (9, 70));
        assert_eq!(steps.part::<u64>(bits), [1 << 63 | 5, 2]);
        assert!(steps.part::<Word>(none).is_empty());
    }

    #[test]
    fn c4steps_a_table_is_read_as_it_is_by_the_rule_of_its_plan() {
        let whole = TableStep { named: 4, ..TableStep::default() };
        assert_eq!(whole.as_they_are(), 4);
        for flags in [PICKS, EVERY_SLOT, PICKS | EVERY_SLOT] {
            assert_eq!(TableStep { flags, ..whole }.as_they_are(), u32::MAX);
        }
        assert_eq!(TableStep { slot_bits: Span { at: 0, n: 1 }, ..whole }.as_they_are(), u32::MAX);
    }
}
