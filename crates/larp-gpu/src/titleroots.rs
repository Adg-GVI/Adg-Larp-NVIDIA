// C4STEPS. SPDX-License-Identifier: GPL-3.0-or-later
//! The root arguments of the title's draws and dispatches, taken from its recording context at once
//! ([`crate::sixty::CUT_ROOTS`], [`crate::sixty::CUT_COMPUTE`]; docs/topics/core3-cpu.md "Root arguments at once").
//!
//! **What it takes the place of.** `FUN_140032130(context, mask)` is the one place where the title binds the root arguments of
//! its draws: its flush `FUN_140032520` ends with it, and the draws that flush in part call it alone. On the console it writes
//! packets into the list's own memory. Our lists offer none, so it calls the list once for each table, view and block of
//! constants (c4prof4: some 39,000, 16,000 and 16,000 calls a frame of all lists), and each call finds the list, looks for queued
//! calls, takes the draw state's lock and gives it back.
//!
//! A dispatch has one flush, `FUN_14248c2a0(context)`, and one on the context's list of the async queue, `FUN_14248c6b0(context)`:
//! its pipeline, its root signature, the barriers kept back, then the arguments in the same way from fields of their own
//! ([`Of`]). The layout is in the program, as a draw's is.
//!
//! **What stands here.** The same decisions from the same fields ([`Plan`]), the tables allocated and filled by the title's own
//! functions, then all of it put into the draw state under one lock. It says no more of a bind than the calls did: the note of a
//! table's fill is taken right after the fill, and a view's size as the setter left it (`crate::rootsize`).
//!
//! **What goes the title's way**: calls queued for a companion (`crate::defer`), a context without an open list, a list that is
//! not ours or has no host list, more views than the context has room for.
//!
//! With `LARP_NATIVE_CHECK` (as `crate::draw`'s `native`) the title's function runs and what it bound is compared with the plan
//! made before it (`different`, 0).
//!
//! After Darner's draw recorder (GPL-3.0), which takes a draw's arguments from the context too.

use std::cell::Cell;
use std::sync::atomic::{AtomicU32, AtomicU64, AtomicUsize, Ordering::Relaxed};

use crate::object::This;
use crate::sixty::{CUT_COMPUTE, CUT_ROOTS, cut, cut_asked};
use crate::threadset::Held;

/// `FUN_140032130` as it was, for the loader's detour; `FUN_14248c2a0` and `FUN_14248c6b0`.
pub static ORIGINAL: AtomicUsize = AtomicUsize::new(0);
pub static FLUSHES: [AtomicUsize; 2] = [const { AtomicUsize::new(0) }; 2];

/// The title's functions this calls, those of the context's list and those of its async list: `FUN_142484aa0(block, out, slots)`
/// takes a table's room from the frame's memory, `FUN_144d9efc0(context, layout, table)` fills it, `FUN_144e34010(block)` has the
/// list make the barriers kept back.
#[derive(Clone, Copy)]
pub struct Functions {
    pub allocate: usize,
    pub fill: usize,
    pub barriers: usize,
}

const ALLOCATE: usize = 0;
const FILL: usize = 1;
const BARRIERS: usize = 2;
static CALLS: [[AtomicUsize; 3]; 2] = [const { [const { AtomicUsize::new(0) }; 3] }; 2];
/// The title's word that a table's handle is above its address.
static BIAS: AtomicUsize = AtomicUsize::new(0);

/// C4SECOND: the title's variables of the pool its materials' constants lie in: its address, its bytes (Darner's `MATERIALS`).
static MATERIALS: AtomicUsize = AtomicUsize::new(0);

/// Where they are, before the title runs.
pub fn materials_at(variables: usize) {
    MATERIALS.store(variables, Relaxed);
}

/// Whether title address `at` lies in that pool.
pub(crate) fn of_materials(at: u64) -> bool {
    let variables = MATERIALS.load(Relaxed) as *const u64;
    if variables.is_null() {
        return false;
    }
    // SAFETY: two words of the title's mapped image, which it writes once as it starts.
    let (from, bytes) = unsafe { (variables.read_volatile(), variables.add(1).read_volatile()) };
    (from..from.saturating_add(bytes)).contains(&at)
}

/// Where those lie, before the detours are placed.
pub fn placed(functions: [Functions; 2], bias: usize) {
    for (calls, f) in CALLS.iter().zip(functions) {
        for (at, v) in calls.iter().zip([f.allocate, f.fill, f.barriers]) {
            at.store(v, Relaxed);
        }
    }
    BIAS.store(bias, Relaxed);
}

/// The fields of a kind of bind in the context: its list and the block that has it, the tables bound before the bind's own
/// (`preset`) and those bound last, the views and constants.
struct Of {
    compute: bool,
    /// Which of [`CALLS`].
    side: usize,
    block: usize,
    list: usize,
    preset: usize,
    bound: usize,
    srvs: usize,
    uavs: usize,
    constants: usize,
    /// The mask's bit that has the tables which stand bound again.
    again: u32,
    /// A table of no slots is made and bound like any.
    empty: bool,
}

const DRAWS: Of = Of {
    compute: false,
    side: 0,
    block: 0x12780,
    list: 0x127c8,
    preset: 0x32160,
    bound: 0x32180,
    srvs: 0xda40,
    uavs: 0xda80,
    constants: 0x47a48,
    again: 0x10,
    empty: false,
};
const DISPATCHES: Of = Of {
    compute: true,
    bound: 0x479e0,
    srvs: 0xdac0,
    uavs: 0xdb00,
    constants: 0x475a0,
    again: 0x11,
    empty: true,
    ..DRAWS
};
const ASYNC: Of = Of {
    side: 1,
    block: 0x12300,
    list: 0x12348,
    preset: 0x31ce0,
    bound: 0x31d00,
    constants: 0x47120,
    ..DISPATCHES
};

/// The layout of the draws' root arguments in the context.
const LAYOUT: usize = 0x12328;
/// The compute program in the context; its layout, root signature and pipeline, and a word of its kind.
const PROGRAM: usize = 0x10;
const PROGRAM_LAYOUT: usize = 0xb8;
const PROGRAM_SIGNATURE: usize = 0x118;
const PROGRAM_PIPELINE: usize = 0x120;
const PROGRAM_KIND: usize = 0x50;
/// The layout's: each table's layout and root parameter, then the first parameter and count of constants, SRVs and UAVs.
const TABLE_LAYOUT: usize = 0x30;
const TABLE_SLOT: usize = 0x50;
const OF_CONSTANTS: usize = 0x56;
const OF_SRVS: usize = 0x58;
const OF_UAVS: usize = 0x5a;
/// A table layout's: its slots.
const SLOTS: usize = 8;

const TABLES: usize = 4;
/// Views of a kind the context has room for.
const VIEWS: usize = 8;

/// # Safety
/// `at` is mapped for a `T` of plain numbers.
unsafe fn get<T: Copy>(at: usize) -> T {
    // SAFETY: the contract.
    unsafe { (at as *const T).read_unaligned() }
}

/// # Safety
/// `at` is mapped for a `T` of plain numbers, the calling thread's to write.
unsafe fn put<T: Copy>(at: usize, v: T) {
    // SAFETY: the contract.
    unsafe { (at as *mut T).write_unaligned(v) }
}

/// What a bind does with a table.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
enum Table {
    /// Nothing: it stands, or it has no slots, or no parameter.
    #[default]
    Leave,
    /// The one bound last, said again (a new root signature).
    Again(u64),
    /// The one the title has for it.
    Preset(u64),
    /// Room for so many slots, filled by this layout.
    Fill { layout: usize, slots: u16 },
}

/// What the title's functions bind for `mask`: the tables by their parameter, the first parameter and count of the others
/// (0: none).
#[derive(Clone, Copy, PartialEq, Debug, Default)]
struct Plan {
    tables: [(u8, Table); TABLES],
    srvs: (u8, u8),
    uavs: (u8, u8),
    constants: (u8, u8),
}

impl Plan {
    /// # Safety
    /// `context` is a recording context of the title's, the calling thread's, and `layout` one of root arguments.
    unsafe fn of(of: &Of, context: usize, layout: usize, mask: u64) -> Plan {
        // SAFETY: the contract: the fields the title's function reads.
        unsafe {
            let mut plan = Plan::default();
            for (i, table) in plan.tables.iter_mut().enumerate() {
                let slot: u8 = get(layout + TABLE_SLOT + i);
                if slot == 0xff {
                    continue;
                }
                let bound: u64 = get(context + of.bound + 8 * i);
                let what = if mask >> i & 0x1011 == 0 && bound != 0 {
                    if mask >> of.again & 1 != 0 { Table::Again(bound) } else { Table::Leave }
                } else {
                    match get::<u64>(context + of.preset + 8 * i) {
                        0 => {
                            let layout: usize = get(layout + TABLE_LAYOUT + 8 * i);
                            match get::<u16>(layout + SLOTS) {
                                0 if !of.empty => Table::Leave,
                                slots => Table::Fill { layout, slots },
                            }
                        }
                        preset => Table::Preset(preset),
                    }
                };
                *table = (slot, what);
            }
            let run = |bit: u32, at: usize| if mask >> bit & 1 != 0 { (get(layout + at), get(layout + at + 1)) } else { (0, 0) };
            plan.srvs = run(0x24, OF_SRVS);
            plan.uavs = run(0x25, OF_UAVS);
            plan.constants = run(0x26, OF_CONSTANTS);
            plan
        }
    }

    /// Whether the context has room for the views of `layout`.
    ///
    /// # Safety
    /// As [`Plan::of`].
    unsafe fn fits(layout: usize) -> bool {
        // SAFETY: the contract.
        [OF_SRVS, OF_UAVS].iter().all(|at| usize::from(unsafe { get::<u8>(layout + at + 1) }) <= VIEWS)
    }
}

/// The root arguments of a draw or dispatch, for [`crate::draw::State::set_roots`].
pub(crate) struct Roots<'a> {
    /// Parameter, handle, and the layout of the fill just before, if the table was filled for this bind.
    pub(crate) tables: &'a [(u32, u64, Option<u64>)],
    /// The first parameter, and address and size of each.
    pub(crate) srvs: (u32, &'a [(u64, u64)]),
    pub(crate) uavs: (u32, &'a [u64]),
    pub(crate) constants: (u32, &'a [u32]),
}

/// In place of `FUN_140032130(context, mask)`.
///
/// The title calls it with a recording context of the calling thread's.
pub extern "system" fn draw_roots(context: usize, mask: u64) {
    let original = |context, mask| {
        // SAFETY: the function as it was, two integer arguments, nothing returned.
        let original: extern "system" fn(usize, u64) = unsafe { std::mem::transmute(ORIGINAL.load(Relaxed)) };
        original(context, mask);
    };
    if !cut(CUT_ROOTS) || cfg!(feature = "diagnostics") {
        return original(context, mask);
    }
    // SAFETY: the title's context, by the contract of the function this stands for; the calls are the ones it makes.
    unsafe {
        let (list, layout): (usize, usize) = (get(context + DRAWS.list), get(context + LAYOUT));
        if !ours(list) || !Plan::fits(layout) {
            count(&[(TITLE, 1)]);
            return original(context, mask);
        }
        let plan = Plan::of(&DRAWS, context, layout, mask);
        if crate::draw::roots_checked() {
            original(context, mask);
            return compare(&DRAWS, context, list, &plan);
        }
        count(&[(AT_ONCE, 1)]);
        bind(&DRAWS, context, list, &plan);
    }
}

/// Whether the arguments for the title's open list `list` (0: none) go to its draw state at once.
///
/// # Safety
/// `list` is 0 or a command list of the title's, ours or not.
unsafe fn ours(list: usize) -> bool {
    list != 0 && !crate::defer::on() && crate::list::records(list as This)
}

/// In place of `FUN_14248c2a0(context)`: what a dispatch on the context's list needs.
pub extern "system" fn dispatch_flush(context: usize) {
    // (Where the pipeline and root signature set last are, and what is to be bound.)
    flush(&DISPATCHES, [0x32148, 0x32150, 0x12528], context);
}

/// In place of `FUN_14248c6b0(context)`: the same on its list of the async queue.
pub extern "system" fn async_flush(context: usize) {
    flush(&ASYNC, [0x31cc8, 0x31cd0, 0x20], context);
}

/// The bits of a new root signature: SRVs, UAVs, constants.
const NEW_SIGNATURE: u64 = 0x70 << 32;

fn flush(of: &Of, [pipeline_at, signature_at, mask_at]: [usize; 3], context: usize) {
    let original = || {
        // SAFETY: the function as it was, one integer argument, nothing returned.
        let original: extern "system" fn(usize) = unsafe { std::mem::transmute(FLUSHES[of.side].load(Relaxed)) };
        original(context);
    };
    if !cut(CUT_COMPUTE) || cfg!(feature = "diagnostics") {
        return original();
    }
    // SAFETY: the title's context with a compute program, by the contract of the functions this stands for; what is called and
    // written is what they call and write, in their order.
    unsafe {
        let (list, program): (usize, usize) = (get(context + of.list), get(context + PROGRAM));
        let layout = program + PROGRAM_LAYOUT;
        if !ours(list) || !Plan::fits(layout) {
            count(&[(COMPUTE_TITLE, 1)]);
            return original();
        }
        let signature: usize = get(program + PROGRAM_SIGNATURE);
        let signed = get::<usize>(context + signature_at) != signature;
        if crate::draw::roots_checked() {
            let mask = get::<u64>(context + mask_at) | if signed { NEW_SIGNATURE } else { 0 };
            let plan = Plan::of(of, context, layout, mask);
            original();
            return compare(of, context, list, &plan);
        }
        // (By the list's function table, as the title does.)
        let call = |slot: usize, what: usize| {
            let f: extern "system" fn(usize, usize) = std::mem::transmute(get::<usize>(get::<usize>(list) + slot));
            f(list, what);
        };
        let pipeline: usize = get(program + PROGRAM_PIPELINE);
        // (A program of this kind has its pipeline set elsewhere; asked on the context's own list alone.)
        let elsewhere = of.side == 0 && get::<u64>(program + PROGRAM_KIND) >> 56 & 3 == 2;
        if get::<usize>(context + pipeline_at) != pipeline && !elsewhere {
            put(context + pipeline_at, pipeline);
            put(list + 0x544, get::<[u64; 4]>(pipeline + 0x10));
            call(0xc8, pipeline);
            if of.side == 0 {
                // (The draws' pipeline is to be set again, and all that hangs on it.)
                put(context + 0x123b0, 0u64);
                put(context + 0x12520, 0x3ff_fffd_ffffu64);
            }
        }
        if signed {
            call(0x108, signature);
            put(context + signature_at, signature);
            put(context + mask_at, get::<u64>(context + mask_at) | NEW_SIGNATURE);
        }
        let barriers: extern "system" fn(usize) = std::mem::transmute(CALLS[of.side][BARRIERS].load(Relaxed));
        barriers(context + of.block);
        let plan = Plan::of(of, context, layout, get(context + mask_at));
        count(&[(COMPUTE, 1)]);
        bind(of, context, list, &plan);
        put(context + mask_at, 0u64);
    }
}

/// Makes the tables `plan` has filled and puts all of it into the draw state of `list` under one lock.
///
/// # Safety
/// As [`Plan::of`]; `list` is one of ours.
unsafe fn bind(of: &Of, context: usize, list: usize, plan: &Plan) {
    // SAFETY: the contract; the calls are the ones the title makes.
    unsafe {
        let mut tables = [(0u32, 0u64, None); TABLES];
        let (mut n, mut fills) = (0, 0);
        for (i, &(slot, what)) in plan.tables.iter().enumerate() {
            let mut filled = None;
            let handle = match what {
                Table::Leave => continue,
                Table::Again(handle) => handle,
                Table::Preset(handle) => handle,
                Table::Fill { layout, slots } => {
                    let allocate: extern "system" fn(usize, *mut u64, u32) = std::mem::transmute(CALLS[of.side][ALLOCATE].load(Relaxed));
                    let fill: extern "system" fn(usize, usize, u64) = std::mem::transmute(CALLS[of.side][FILL].load(Relaxed));
                    let mut room = 0u64;
                    allocate(context + of.block, &mut room, u32::from(slots));
                    fill(context, layout, room);
                    fills += 1;
                    // (Told from here: the note goes to a companion if the calls began to be queued meanwhile.)
                    filled = Some(layout as u64);
                    room.wrapping_add(get(BIAS.load(Relaxed)))
                }
            };
            if !matches!(what, Table::Again(_)) {
                put(context + of.bound + 8 * i, handle);
            }
            // (The thread's note is taken in any case: it is of this bind.)
            let noted = crate::tablefill::noted(handle);
            tables[n] = (u32::from(slot), handle, filled.or(noted));
            n += 1;
        }
        let mut srvs = [(0u64, 0u64); VIEWS];
        let srvs = &mut srvs[..usize::from(plan.srvs.1)];
        for (i, srv) in srvs.iter_mut().enumerate() {
            let address = get(context + of.srvs + 8 * i);
            let size = crate::rootsize::bound(of.compute, false, u32::from(plan.srvs.0) + i as u32, address);
            *srv = (address, size.unwrap_or(0));
        }
        let mut uavs = [0u64; VIEWS];
        let uavs = &mut uavs[..usize::from(plan.uavs.1)];
        for (i, uav) in uavs.iter_mut().enumerate() {
            *uav = get(context + of.uavs + 8 * i);
        }
        let constants = std::slice::from_raw_parts((context + of.constants) as *const u32, usize::from(plan.constants.1));
        let roots = Roots {
            tables: &tables[..n],
            srvs: (u32::from(plan.srvs.0), srvs),
            uavs: (u32::from(plan.uavs.0), uavs),
            constants: (u32::from(plan.constants.0), constants),
        };
        count(&[
            (TABLES_SET, n as u32),
            (TABLES_FILLED, fills),
            (VIEWS_SET, u32::from(plan.srvs.1) + u32::from(plan.uavs.1)),
            (CONSTANTS_SET, u32::from(plan.constants.1 != 0)),
        ]);
        crate::list::with_state(list as This, |_, state| state.set_roots(of.compute, &roots));
    }
}

/// The title's function has run: whether the draw state has what `plan`, made before it, says it bound.
///
/// # Safety
/// As [`Plan::of`]; `list` is one of ours.
unsafe fn compare(of: &Of, context: usize, list: usize, plan: &Plan) {
    let mut wrong = None;
    crate::list::with_state(list as This, |_, state| {
        // SAFETY: the contract.
        wrong = unsafe { differs(of, context, plan, |slot| state.root(of.compute, slot)) };
    });
    count(&[(COMPARED, 1), (DIFFERENT, u32::from(wrong.is_some()))]);
    if let Some((slot, wanted)) = wrong {
        static SAID: AtomicU32 = AtomicU32::new(0);
        if SAID.fetch_add(1, Relaxed) < 8 {
            tracing::warn!(
                slot,
                compute = of.compute,
                "root arguments at once: the title's function bound another than was found for it: {wanted} (the first 8 are said)"
            );
        }
    }
}

/// A root argument as the draw state has it.
pub(crate) enum Has<'a> {
    Table(u64),
    View(u64),
    Constants(&'a [u32]),
    Nothing,
}

/// The first parameter whose argument `has` is another than `plan` says, and what it says.
///
/// # Safety
/// As [`Plan::of`].
unsafe fn differs<'a>(of: &Of, context: usize, plan: &Plan, has: impl Fn(u32) -> Has<'a>) -> Option<(u32, String)> {
    for (i, &(slot, what)) in plan.tables.iter().enumerate() {
        let handle = match what {
            Table::Leave => continue,
            Table::Again(handle) | Table::Preset(handle) => handle,
            // SAFETY: the contract. (The room is the title's own this time.)
            Table::Fill { .. } => unsafe { get(context + of.bound + 8 * i) },
        };
        if !matches!(has(u32::from(slot)), Has::Table(h) if h == handle) {
            return Some((u32::from(slot), format!("{what:?}, table {handle:#x}")));
        }
    }
    for ((first, n), at) in [(plan.srvs, of.srvs), (plan.uavs, of.uavs)] {
        for i in 0..usize::from(n) {
            // SAFETY: the contract.
            let address: u64 = unsafe { get(context + at + 8 * i) };
            let slot = u32::from(first) + i as u32;
            if !matches!(has(slot), Has::View(a) if a == address) {
                return Some((slot, format!("view {address:#x}")));
            }
        }
    }
    let (slot, n) = (u32::from(plan.constants.0), usize::from(plan.constants.1));
    if n != 0 {
        // SAFETY: the contract.
        let same = |(i, v): (usize, &u32)| unsafe { get::<u32>(context + of.constants + 4 * i) } == *v;
        if !matches!(has(slot), Has::Constants(c) if c.len() >= n && c[..n].iter().enumerate().all(same)) {
            return Some((slot, format!("{n} constants")));
        }
    }
    None
}

const NAMES: [&str; KINDS] =
    ["at_once", "title", "compute", "compute_title", "tables", "filled", "views", "constants", "compared", "different"];
const AT_ONCE: usize = 0;
/// Calls that went the title's way with the cut on.
const TITLE: usize = 1;
/// The same of the dispatches' flushes.
const COMPUTE: usize = 2;
const COMPUTE_TITLE: usize = 3;
const TABLES_SET: usize = 4;
const TABLES_FILLED: usize = 5;
const VIEWS_SET: usize = 6;
const CONSTANTS_SET: usize = 7;
const COMPARED: usize = 8;
const DIFFERENT: usize = 9;
const KINDS: usize = 10;

static TOTAL: [AtomicU64; KINDS] = [const { AtomicU64::new(0) }; KINDS];
/// Calls a thread's counts go to the totals after.
const TOGETHER: u32 = 64;

fn count(by: &[(usize, u32)]) {
    thread_local!(static HERE: Cell<([u32; KINDS], u32)> = const { Cell::new(([0; KINDS], 0)) });
    let (mut counts, mut calls) = HERE.get();
    for &(kind, by) in by {
        counts[kind] += by;
    }
    calls += 1;
    if calls == TOGETHER {
        for (total, by) in TOTAL.iter().zip(counts).filter(|c| c.1 != 0) {
            total.fetch_add(u64::from(by), Relaxed);
        }
        (counts, calls) = ([0; KINDS], 0);
    }
    HERE.set((counts, calls));
}

/// The line every 5 s.
fn line() {
    static HELD: [Held; 2] = [const { Held::new() }; 2];
    static FRAMES: AtomicU64 = AtomicU64::new(0);
    let (on, compute) = (HELD[0].over(CUT_ROOTS), HELD[1].over(CUT_COMPUTE));
    let now = crate::frame::current();
    let frames = now.saturating_sub(FRAMES.swap(now, Relaxed)).max(1);
    let all: Vec<u64> = TOTAL.iter().map(|t| t.swap(0, Relaxed)).collect();
    let each: Vec<String> =
        (0..DIFFERENT).map(|k| format!("{}={:.0}", NAMES[k], all[k] as f64 / frames as f64)).collect();
    tracing::info!(
        target: "larp_gpu::dropit",
        "c4steps roots: cut={on} compute={compute} frames={frames} in_all [different={}] a_frame [{}]",
        all[DIFFERENT],
        each.join(" ")
    );
}

/// Has the line written where the run asks for one of the cuts (once).
pub(crate) fn begin() {
    static BEGUN: std::sync::Once = std::sync::Once::new();
    BEGUN.call_once(|| {
        if cut_asked(CUT_ROOTS | CUT_COMPUTE) {
            crate::threadset::each_step(line);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A context, its layout and one table layout of three slots and one of none, in memory of our own.
    struct Title {
        context: Vec<u64>,
        layout: Vec<u64>,
        three: Vec<u64>,
        none: Vec<u64>,
    }

    impl Title {
        fn new() -> Title {
            let mut t = Title { context: vec![0; 0x9200], layout: vec![0; 16], three: vec![0; 2], none: vec![0; 2] };
            t.three[1] = 3;
            let layouts = [&t.three, &t.none, &t.three, &t.three].map(|l| l.as_ptr() as u64);
            t.layout[TABLE_LAYOUT / 8..][..4].copy_from_slice(&layouts);
            // Parameters: tables 1, 2, none, 4; constants 5 (2 of them), SRVs from 6 (2), UAVs from 9 (1).
            t.layout[TABLE_SLOT / 8] = u64::from_le_bytes([1, 2, 0xff, 4, 0, 0, 5, 2]);
            t.layout[OF_SRVS / 8] = u64::from_le_bytes([6, 2, 9, 1, 0, 0, 0, 0]);
            t
        }

        fn put(&mut self, at: usize, v: u64) {
            self.context[at / 8] = v;
        }

        fn plan(&self, mask: u64) -> Plan {
            self.plan_of(&DRAWS, mask)
        }

        fn plan_of(&self, of: &Of, mask: u64) -> Plan {
            // SAFETY: our own memory, laid out as the title's.
            unsafe { Plan::of(of, self.context.as_ptr() as usize, self.layout.as_ptr() as usize, mask) }
        }
    }

    #[test]
    fn c4steps_roots_a_table_is_filled_when_it_is_asked_for_or_none_is_bound() {
        let mut t = Title::new();
        let fill = Table::Fill { layout: t.three.as_ptr() as usize, slots: 3 };
        // None bound yet: filled without being asked for; one of no slots is left, and so is one without a parameter.
        assert_eq!(t.plan(0).tables, [(1, fill), (2, Table::Leave), (0, Table::Leave), (4, fill)]);
        // Bound: left, unless a bit of its own asks for it (bits i, 4 + i and 12 + i).
        for i in [0, 1, 3] {
            t.put(DRAWS.bound + 8 * i, 0x1000 + i as u64);
        }
        assert_eq!(t.plan(0).tables, [(1, Table::Leave), (2, Table::Leave), (0, Table::Leave), (4, Table::Leave)]);
        for bit in [3, 7, 15] {
            assert_eq!(t.plan(1 << bit).tables, [(1, Table::Leave), (2, Table::Leave), (0, Table::Leave), (4, fill)]);
        }
        // A new root signature says what is bound again.
        assert_eq!(t.plan(1 << 16 | 1).tables, [
            (1, fill),
            (2, Table::Again(0x1001)),
            (0, Table::Leave),
            (4, Table::Again(0x1003))
        ]);
        // A table the title has goes before a fill.
        t.put(DRAWS.preset, 0x77);
        assert_eq!(t.plan(1).tables[0], (1, Table::Preset(0x77)));
    }

    #[test]
    fn c4steps_roots_views_and_constants_go_by_their_bits() {
        let mut t = Title::new();
        let p = t.plan(0);
        assert_eq!((p.srvs, p.uavs, p.constants), ((0, 0), (0, 0), (0, 0)));
        let p = t.plan(1 << 0x24 | 1 << 0x25 | 1 << 0x26);
        assert_eq!((p.srvs, p.uavs, p.constants), ((6, 2), (9, 1), (5, 2)));
        // SAFETY: our own memory, laid out as the title's.
        let fits = |t: &Title| unsafe { Plan::fits(t.layout.as_ptr() as usize) };
        assert!(fits(&t));
        t.layout[OF_SRVS / 8] = u64::from_le_bytes([6, 9, 9, 1, 0, 0, 0, 0]);
        assert!(!fits(&t));
    }

    #[test]
    fn c4steps_roots_a_dispatch_goes_by_its_own_fields() {
        let mut t = Title::new();
        let fill = |l: &[u64], slots| Table::Fill { layout: l.as_ptr() as usize, slots };
        // A table of no slots is made as well.
        let none = fill(&t.none, 0);
        let three = fill(&t.three, 3);
        for of in [&DISPATCHES, &ASYNC] {
            assert_eq!(t.plan_of(of, 0).tables, [(1, three), (2, none), (0, Table::Leave), (4, three)]);
            t.put(of.bound, 0x1000 + of.side as u64);
            // (The draws' bit for binding again is not theirs.)
            assert_eq!(t.plan_of(of, 1 << 16).tables[0], (1, Table::Leave));
            assert_eq!(t.plan_of(of, 1 << 17).tables[0], (1, Table::Again(0x1000 + of.side as u64)));
        }
        // The dispatches on the context's list and its draws have the same tables set beforehand, those on the async list others.
        t.put(DRAWS.preset + 24, 0x77);
        assert_eq!([&DRAWS, &DISPATCHES, &ASYNC].map(|of| t.plan_of(of, 8).tables[3].1), [
            Table::Preset(0x77),
            Table::Preset(0x77),
            three
        ]);
    }

    #[test]
    fn c4steps_roots_the_check_finds_another_argument() {
        let mut t = Title::new();
        t.put(DRAWS.bound, 0x1000);
        t.put(DRAWS.bound + 24, 0x3000);
        t.put(DRAWS.srvs, 0xa);
        t.put(DRAWS.srvs + 8, 0xb);
        t.put(DRAWS.uavs, 0xc);
        t.put(DRAWS.constants, 7 << 32 | 6);
        let plan = t.plan(1 | 1 << 0x24 | 1 << 0x25 | 1 << 0x26);
        let at = t.context.as_ptr() as usize;
        let found = |wrong: u32| {
            let has = move |slot: u32| match slot {
                s if s == wrong => Has::Nothing,
                1 => Has::Table(0x1000),
                5 => Has::Constants(&[6, 7, 8]),
                6 => Has::View(0xa),
                7 => Has::View(0xb),
                9 => Has::View(0xc),
                _ => Has::Nothing,
            };
            // SAFETY: our own memory, laid out as the title's.
            unsafe { differs(&DRAWS, at, &plan, has) }.map(|d| d.0)
        };
        // (Table 4 stands: nothing is bound for it.)
        assert_eq!([0, 1, 5, 6, 7, 9].map(found), [None, Some(1), Some(5), Some(6), Some(7), Some(9)]);
    }
}
