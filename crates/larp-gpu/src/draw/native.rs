// C3CPU. SPDX-License-Identifier: GPL-3.0-or-later
//! The title's tables read where they lie, in one memory of the card's
//! ([`crate::sixty::CUT_NATIVE`]; docs/topics/core3-cpu.md "Tables read in place").
//!
//! **What it takes the place of.** The title fills a table of 32-byte records for nearly every draw and binds its address.
//! The host's shaders cannot take such a record: they read a word per entry, the host slot of its view or the place of
//! its bytes in the title's heap (`larp_shader::emit::SLOT_TABLES`). [`super::State::stand`] made those words at each bind as
//! a list of its own ([`super::Built`]): compared with the list of the fill before, with a note of every view for the host
//! list, a copy of every record and five vectors a table, in the host list's scratch chunks, whose lists it copied from
//! chunk to chunk because a stage reads them all through one view.
//!
//! **What stands here.** One buffer in the card's memory that the processor maps ([`Memory`]) holds the words of every
//! table of every list. One view shows all of it, so a table is named by its place alone and never copied again. The
//! words of a filled table are written there once, at the first bind that reads it, each found from the record and
//! nothing else (`crate::descriptor::stage::word`: one load of the view's entry). Nothing of them is noted for the host
//! list: what the notes were for is said where the words' marks are made (`stage::plainviews`, `Kept::needs`).
//!
//! What a list still has work for goes the way it went ([`super::State::list_entry`], [`super::State::read_entry`]): textures
//! with unordered access, constants outside the fed heap, views not made yet, views of the layer's own making ([`Rest`]).
//! So do the title's persistent tables, whose lists only lie in the memory, without [`crate::sixty::CUT_PERSIST`].
//!
//! **The persistent tables** (C4NATIVE, [`crate::sixty::CUT_PERSIST`]). The title fills some 60 tables once a frame and binds
//! each many times. Their words are found as a filled table's and stand for the list until the title writes the table again:
//! the count of its writes ([`tablefill::writes`]) is read before its records, each record is read whole while another thread
//! may write it ([`crate::descriptor::record_now`]), and a table built again takes a new place, since draws recorded before
//! read the words at the old one. An entry that is owed something at every use (a texture with unordered access) holds up
//! only the stages that name it ([`Table::due`]).
//!
//! **The entries left to the list** (C4NATIVE, [`crate::sixty::CUT_REST`]). Two kinds of them have nothing for
//! a list to do: the null view of constants (one slot for all lists), and constants outside the fed heap, which a list
//! copies again at every bind ([`Outside`]: once while it would copy the same).
//!
//! **How long a table's words stand.** A list takes the memory by blocks ([`Room`]) and gives them back when its
//! submission has run or it is reset, as it does its dynamic slots; nothing is written twice meanwhile. A table's words
//! stand under one number ([`Tables::epoch`]): a new one where the host list, the state's place in the order of lists, the
//! view heap or the count of moved slots is another. A bind of a table whose words stand and owe nothing is one compare.
//!
//! **Beside the other way.** The cut may change between two binds: neither way reads what the other keeps of a table. With
//! the memory full a stage goes the other way (`other`, `none` in the line). Not in diagnostics builds, whose checks count
//! every note, nor once the host's compute queue has run ([`on`]).
//!
//! `LARP_NATIVE_CHECK=1`: each word found from its record is found the other way too, and those that differ are counted
//! (`different`, 0) and the first said. `LARP_NATIVE_CHECK=lead` (C4NATIVE): so until a bench's second pass begins, so that one
//! run proves the words in its first pass, which a comparison leaves out, and is timed without the check after it.
//! The check also finds the words of a persistent table again at each use that finds them standing (`standing_compared`,
//! `standing_different`, 0). It does not cover the null view of constants, one slot both ways, nor the constants [`Outside`] names again:
//! what those stand by is said there.

use std::cell::{Cell, RefCell};
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering::Relaxed};
use std::sync::{Mutex, OnceLock};

use larp_shader::ResourceType;
use larp_shader::emit::{BYTES_IN_HEAP, CONSTANTS_IN_HEAP, LIST_LEAD};
use windows::Win32::Graphics::Direct3D12::{D3D12_GPU_DESCRIPTOR_HANDLE, ID3D12Resource};

use super::steps::{StageStep, Steps};
use super::{
    At, Counts, Lasts, Placed, Reads, Root, Source, State, TABLE_K, TC_BUILDS, TC_CALLS, TC_ENTRIES, TC_STOOD, TC_TABLES,
    TP_BUILD, TP_OWN, TP_PLACE, TP_PRE, TP_STOOD, bytes_word, entries_in, entry_kind, half_twins, tables_add, tables_flush,
    tables_part,
};
use crate::descriptor::host::HostHeap;
use crate::descriptor::stage::{self, Word};
use crate::host::HostList;
use crate::object::This;
use crate::pipeline::host::{Plan, TablePlan};
use crate::pipeline::make::second;
use crate::sixty::{CUT_NATIVE, CUT_PERSIST, CUT_REST, CUT_STEPS, cut, cut_asked};
use crate::tablefill::{self, Described};
use crate::threadset::Held;

/// Whether binds go this way now, asked once a stage's bind. Not while the order of
/// the two host queues goes by the notes this leaves out (`crate::queues::by_name`).
pub(super) fn on() -> bool {
    !cfg!(feature = "diagnostics") && cut(CUT_NATIVE) && !crate::queues::by_name()
}

/// C4NATIVE: whether the entries once left to a list are named without it now ([`CUT_REST`]).
pub(super) fn rest() -> bool {
    cut(CUT_REST) && on()
}

/// Whether the run may go this way at any time.
pub(crate) fn asked() -> bool {
    static ASKED: OnceLock<bool> = OnceLock::new();
    !cfg!(feature = "diagnostics") && *ASKED.get_or_init(|| cut_asked(CUT_NATIVE))
}

/// Whether every word is found both ways now (`LARP_NATIVE_CHECK=1`, or `lead` before a bench's second pass).
pub(crate) fn checked() -> bool {
    static MOST: crate::apart::Apart<OnceLock<Option<u32>>> = crate::apart::Apart(OnceLock::new());
    let most = *MOST.get_or_init(|| match std::env::var("LARP_NATIVE_CHECK").as_deref() {
        Ok("1") => Some(u32::MAX),
        Ok("lead") => Some(1),
        _ => None,
    });
    most.is_some_and(|most| crate::sixty::bench_pass_now() <= most)
}

/// The words of a block a list takes at a time (16 KB), and the blocks there are (32 MB; a frame writes about 1 MB of
/// words, and a list keeps its last block part empty).
const BLOCK: u32 = 1 << 12;
const BLOCKS: u32 = 1 << 11;
/// What a table's user-data dword is a multiple of: a word's byte offset, times 8 (`larp_shader::emit::SLOT_TABLES`).
const USER: u32 = 4 * 8;
/// The memory's number among the chunks lists lie in ([`super::Built::chunk`]): no buffer's address.
pub(super) const CHUNK: usize = 1;

/// The one buffer all tables' words lie in, in the card's memory, mapped for the processor (which only writes it).
struct Memory {
    buffer: ID3D12Resource,
    data: usize,
    free: Mutex<Vec<u32>>,
}

impl Memory {
    const BYTES: u64 = BLOCK as u64 * BLOCKS as u64 * 4;
}

/// The memory, made at the first ask; none where the card's memory cannot be mapped.
fn memory() -> Option<&'static Memory> {
    static MEMORY: crate::apart::Apart<OnceLock<Option<Memory>>> = crate::apart::Apart(OnceLock::new());
    MEMORY
        .get_or_init(|| {
            let made = crate::host::host()?.card_mapped_buffer(crate::hostmem::Pool::Bind, Memory::BYTES);
            let Some((buffer, data)) = made else {
                tracing::warn!("tables read in place: no memory of the card that the processor maps, lists stay as they were");
                return None;
            };
            crate::host::name(&buffer, || "the words of every table".to_owned());
            // (Popped from the end: the first block first.)
            Some(Memory { buffer, data: data as usize, free: Mutex::new((0..BLOCKS).rev().collect()) })
        })
        .as_ref()
}

/// C4SECOND: the card address of what stands before the list whose user-data dword is `user` ([`Room::put`]).
pub(super) fn list_at(user: u32) -> Option<u64> {
    static CARD: crate::apart::Apart<OnceLock<Option<u64>>> = crate::apart::Apart(OnceLock::new());
    // SAFETY: a live buffer.
    let card = (*CARD.get_or_init(|| Some(unsafe { memory()?.buffer.GetGPUVirtualAddress() })))?;
    Some(card + u64::from(user / USER - LIST_LEAD) * 4)
}

/// The heap slot in `host` of the memory's one view.
pub(super) fn view(host: &HostHeap) -> Option<u32> {
    host.words_view(&memory()?.buffer, Memory::BYTES)
}

/// The blocks a list has of the memory, and what is left of its last one, in words.
#[derive(Default)]
pub(super) struct Room {
    blocks: Vec<u32>,
    at: u32,
    end: u32,
}

impl Room {
    /// Room for `n` words: their place in the memory and their address. None for more than a block or with no block free.
    pub(super) fn take(&mut self, n: u32) -> Option<(u32, *mut u32)> {
        let memory = memory()?;
        if self.end - self.at < n {
            let block = if n > BLOCK { None } else { memory.free.lock().unwrap_or_else(|e| e.into_inner()).pop() };
            let Some(block) = block else {
                NONE.fetch_add(1, Relaxed);
                return None;
            };
            let taken = TAKEN.fetch_add(1, Relaxed) + 1;
            MOST.fetch_max(taken, Relaxed);
            self.blocks.push(block);
            (self.at, self.end) = (block * BLOCK, (block + 1) * BLOCK);
        }
        let at = self.at;
        self.at += n;
        Some((at, (memory.data as *mut u32).wrapping_add(at as usize)))
    }

    /// C4SECOND: a table's list `words` written into the memory, as [`Room::take`] gives it; where programs may read one as a
    /// root constant buffer ([`second::lists`]) on 256 bytes and behind its views' shifts (`larp_shader::emit::LIST_LEAD`).
    fn put(&mut self, host: &HostHeap, words: &[u32]) -> Option<u32> {
        let len = words.len() as u32;
        let (at, to) = if second::lists() {
            self.at = self.at.next_multiple_of(64).min(self.end);
            let (at, to) = self.take(LIST_LEAD + len)?;
            let lead = host.list_lead(words);
            // SAFETY: room for both, the list's until its submission has run. (Nothing reads past its own entries' shifts.)
            unsafe { std::ptr::copy_nonoverlapping(lead.as_ptr(), to, words.len().div_ceil(16).min(lead.len())) };
            (at + LIST_LEAD, to.wrapping_add(LIST_LEAD as usize))
        } else {
            self.take(len)?
        };
        // SAFETY: as above.
        unsafe { std::ptr::copy_nonoverlapping(words.as_ptr(), to, words.len()) };
        Some(at)
    }

    /// The list's submission has run, or it is reset: nothing reads its words any more.
    pub(super) fn give_back(&mut self) {
        (self.at, self.end) = (0, 0);
        if let Some(memory) = memory().filter(|_| !self.blocks.is_empty()) {
            TAKEN.fetch_sub(self.blocks.len() as u32, Relaxed);
            memory.free.lock().unwrap_or_else(|e| e.into_inner()).append(&mut self.blocks);
        }
    }
}

impl Drop for Room {
    fn drop(&mut self) {
        if !self.blocks.is_empty() {
            self.give_back();
        }
    }
}

/// What a table's words stand under: the part of the title's list, the host list, the state's serial in the order of
/// lists, the view heap, `stage::moved`, which of [`CUT_PERSIST`] and [`CUT_REST`] are on.
type Stands = (u64, u64, u64, usize, u64, (bool, bool));

/// C4NATIVE: what an [`Outside`] copy is the same under: the part of the title's list, the host list and how often its steps
/// may have written title memory ([`HostList::refresh_key`]), the view heap.
type Under = (u64, (u64, u64), usize);

/// C4NATIVE (cut `rest`): the constants outside the fed heap that the list has filled a copy of, by title address and size: the
/// slot that shows it. A fill reads title memory when the list is submitted (or closed), so two of the same bytes with no
/// step between them that writes title memory hold the same.
#[derive(Default)]
struct Outside {
    under: Under,
    slots: crate::host::FastMap<(u64, u32), u32>,
    /// Copies filled, and named again, since the last bind's sums.
    counts: [u32; 2],
}

/// Whether `size` bytes of constants at `address` are read from title memory at a list's submission: neither the card's
/// (`super::table_constants` reads those where they are, or copies them where the list stands) nor a piece's.
fn from_title_memory(address: u64, size: u32) -> bool {
    let (from, len) = (address as usize, size as usize);
    !crate::heapfeed::holds(address, u64::from(size))
        && !crate::regions::owned(from, len)
        && !crate::pieces::holds(address, u64::from(size))
        && !(crate::host::late() && crate::host::flights_write(from, from + len))
}

/// A draw state's part in the memory.
#[derive(Default)]
pub(super) struct Tables {
    stands: Stands,
    /// The number of `stands`; never 0 once asked, never the same for two.
    epoch: u64,
    pub(super) room: Room,
    /// C4NATIVE: the words of the title's persistent tables, by the title's number of each ([`CUT_PERSIST`]).
    persist: Vec<Table>,
    outside: Outside,
    /// A layout's entries while a build or a stage's own list reads them, and their records (kept for their room).
    entries: Vec<u32>,
    records: Vec<[u64; 4]>,
    /// C4SECOND: the stage whose tables were looked at last by [`State::table_lists`] reads them in the one memory.
    pub(super) went: bool,
}

impl Tables {
    fn epoch(&mut self, stands: Stands) -> u64 {
        if self.stands != stands || self.epoch == 0 {
            self.stands = stands;
            self.epoch += 1;
        }
        self.epoch
    }

    /// The list's words are given back: nothing written before stands.
    pub(super) fn clear(&mut self) {
        self.room.give_back();
        // (No list has the number 0.)
        self.stands = Stands::default();
        self.outside.slots.clear();
    }

    /// C4NATIVE: the slot of the list's copy of `size` bytes of constants at `address` outside the fed heap, if it has one that
    /// another would be the same as; none with the cut off.
    pub(super) fn outside_again(&mut self, under: Under, address: u64, size: u32) -> Option<u32> {
        if self.outside.slots.is_empty() || !rest() {
            return None;
        }
        if self.outside.under != under {
            self.outside.slots.clear();
            return None;
        }
        let index = *self.outside.slots.get(&(address, size))?;
        if !from_title_memory(address, size) {
            return None;
        }
        self.outside.counts[1] += 1;
        Some(index)
    }

    /// The list has filled a copy of those bytes under `under`, which the slot `index` shows.
    pub(super) fn outside_filled(&mut self, under: Under, address: u64, size: u32, index: u32) {
        if !on() {
            // (Nor counted: only a bind that goes this way takes the counts.)
            return;
        }
        self.outside.counts[0] += 1;
        if !cut(CUT_REST) || !from_title_memory(address, size) {
            return;
        }
        if self.outside.under != under {
            self.outside.under = under;
            self.outside.slots.clear();
        }
        self.outside.slots.insert((address, size), index);
    }
}

/// The words of the table filled last at a root slot.
#[derive(Default)]
pub(super) struct Table {
    /// The number they stand under ([`Tables::epoch`]); 0: none.
    pub(super) epoch: u64,
    /// The user-data dword that names their place.
    user: u32,
    /// How many there are.
    len: u32,
    /// No stage's read of them has work left while they stand.
    settled: bool,
    /// The counts `rest` stands under.
    counts: Counts,
    words: Vec<u32>,
    rest: Vec<Rest>,
    /// C4NATIVE: of a persistent table, the count of its writes the words are of ([`tablefill::writes`]).
    writes: u64,
    /// The entries owed something at their next read, a bit each (as [`TablePlan::named_bits`]); up to the last one.
    due: Vec<u64>,
    /// The entries whose word is the place of their bytes in the heap view, a bit each, and whether any is.
    bytes: Vec<u64>,
    any_bytes: bool,
    /// The entries whose word was found from their record, a bit each.
    found: Vec<u64>,
}

impl Table {
    /// How many words there are.
    pub(super) fn len(&self) -> u32 {
        self.len
    }

    /// Whether the word of an entry the stage takes as a slot alone (`slots`, a bit each, or `every` one) is the place of bytes.
    pub(super) fn viewed(&self, every: bool, slots: &[u64]) -> bool {
        every && self.any_bytes || slots.iter().zip(&self.bytes).any(|(slots, bytes)| slots & bytes != 0)
    }

    /// `due` and `settled` as `rest` has them now.
    fn settle(&mut self) {
        self.due.clear();
        self.settled = true;
        for r in &self.rest {
            if r.owed {
                let word = r.k as usize / 64;
                if self.due.len() <= word {
                    self.due.resize(word + 1, 0);
                }
                self.due[word] |= 1 << (r.k % 64);
            }
            self.settled &= !r.owed && r.lasts == Lasts::List;
        }
    }

    /// Whether a stage that names the entries `bits` finds nothing owed under the counts `now`. `each` (C4NATIVE, cut
    /// `persist`): though another entry is.
    fn ready(&self, bits: &[u64], now: Counts, each: bool) -> bool {
        self.settled || each && self.counts == now && !self.due.iter().zip(bits).any(|(due, named)| due & named != 0)
    }
}

/// An entry the list has work for at a use: owed at the next, or done for as long as `lasts` says (as an entry of
/// [`super::Built::entries`]).
#[derive(Clone, Copy)]
struct Rest {
    k: u32,
    kind: ResourceType,
    owed: bool,
    lasts: Lasts,
}

/// What a stage's bind goes by.
#[derive(Clone, Copy)]
pub(super) struct Bind<'a> {
    list: &'a HostList,
    heap: &'a crate::descriptor::Heap,
    host: &'a HostHeap,
    heap_key: usize,
    staged_here: bool,
    compute: bool,
    now: Counts,
    epoch: u64,
    /// C4NATIVE: [`CUT_PERSIST`] and [`CUT_REST`] are on, and every word is found both ways ([`checked`]).
    persist: bool,
    rest: bool,
    check: bool,
}

impl Bind<'_> {
    /// The word of the record `known` for a stage that reads the entry as `kind`, and what it names ([`NAMES`]), from the
    /// record alone; none: the list is to find it. `used`: as [`stage::word`].
    fn word(&self, known: &[u64; 4], kind: ResourceType, used: u64) -> Option<(u32, usize)> {
        let r = crate::descriptor::record_in(known)?;
        match stage::word(&r, kind == ResourceType::Uav, self.staged_here, used, self.persist)? {
            Word::Slot(slot) => Some((slot, SLOTS)),
            Word::Object(slot, mark) => {
                self.list.reads_object(mark);
                Some((slot, OBJECTS))
            }
            Word::Bytes { at, len } => self.host.heap_view(at, len).map(|units| (BYTES_IN_HEAP | units, BYTES)),
            Word::Constants { at, size } => self.host.heap_view(at, size).map(|units| (CONSTANTS_IN_HEAP | units, CONSTANTS)),
            Word::NoConstants if self.rest => self.host.null_constants().map(|slot| (slot, NULL)),
            Word::NoConstants => None,
        }
    }
}

impl TablePlan {
    /// The words a stage needs of a table to read them as they are; none (`u32::MAX`) for a stage that may need a list of
    /// its own.
    fn as_they_are(&self) -> u32 {
        let own = !self.indexed.is_empty() || !self.halves.is_empty() || !self.slot_bits.is_empty() || self.every_slot;
        if own { u32::MAX } else { self.named.len() as u32 }
    }

    /// Whether the stage reads the words of `t` where they lie. With `rest` (C4NATIVE, [`CUT_REST`]) also one that takes
    /// some entries' words as slots alone, where none of those is the place of bytes: what the end of
    /// [`State::native_table`] finds then.
    fn takes(&self, t: &Table, rest: bool) -> bool {
        if !rest {
            return self.as_they_are() <= t.len;
        }
        self.indexed.is_empty()
            && self.halves.is_empty()
            && self.half_dwords.is_empty()
            && self.named.len() as u32 <= t.len
            && !t.viewed(self.every_slot, &self.slot_bits)
    }
}

impl State {
    /// C4SECOND: the word of entry `k` of the view table that root parameter `slot` has, as the stage whose tables were just
    /// looked at reads it; `native`: it reads them in the one memory. (A list of the stage's own has other words only at entries
    /// that are no constants.)
    pub(super) fn table_word(&self, compute: bool, slot: u8, k: u32, native: bool) -> Option<u32> {
        let Some(&Root::Table(table)) = self.roots_ref(compute).get(usize::from(slot)) else { return None };
        let at = self.table_slots[usize::from(compute)].get(usize::from(slot)).filter(|at| at.table == table)?;
        // (What the tables were looked at under: the cut may have been switched since.)
        let (persist, _) = self.native.stands.5;
        let words = match at.described {
            Described::None => return None,
            Described::Persistent(i) if native && persist => &self.native.persist.get(i as usize)?.words,
            Described::Persistent(i) => &self.built_ref(compute, At::Persistent(i)).words,
            Described::Transient(_) if native => &at.native.words,
            Described::Transient(_) => &self.built_ref(compute, At::Slot(slot)).words,
        };
        words.get(k as usize).copied()
    }

    /// [`State::stage_lists`] with every list in the one memory; none where it is to go the other way, `made` then as it was.
    #[allow(clippy::type_complexity)]
    pub(super) fn native_lists(
        &mut self,
        list: &HostList,
        plan: &Plan,
        compute: bool,
        made: &mut Vec<(u8, u32)>,
        lists: (&mut Vec<u32>, &mut Vec<Placed>, &mut Vec<u32>),
    ) -> Option<D3D12_GPU_DESCRIPTOR_HANDLE> {
        let mut tm = 0;
        let (bind, view) = self.native_begin(list, compute, &mut tm)?;
        let mut sums = Sums::default();
        if self.native_stage(&bind, plan, None, made, lists, &mut sums, &mut tm, &mut false).is_none() {
            add(&sums);
            return None;
        }
        self.native_end(&mut sums);
        Some(view)
    }

    /// What a bind's tables are looked at under, and the view their words are read through. None: no view heap, no memory.
    pub(super) fn native_begin<'a>(
        &mut self,
        list: &'a HostList,
        compute: bool,
        tm: &mut u64,
    ) -> Option<(Bind<'a>, D3D12_GPU_DESCRIPTOR_HANDLE)> {
        let heap: &'a crate::descriptor::Heap = match self.heaps[0] {
            0 => return None,
            h => crate::descriptor::heap(h as This),
        };
        let host = heap.host()?;
        let view = view(host)?;
        TABLE_K.set(usize::from(compute));
        *tm = if super::METERED.get() == 0 { 0 } else { crate::host::send_tsc() };
        let live = self.live.begin();
        self.seen.begin(list, live);
        let now = self.counts_now(list);
        let heap_key = std::ptr::from_ref(heap) as usize;
        let (persist, rest, check) = (cut(CUT_PERSIST), cut(CUT_REST), checked());
        let epoch = self.native.epoch((self.part, list.id(), live, heap_key, now.moved, (persist, rest)));
        if check {
            super::steps::stands_by(epoch);
        }
        let bind = Bind {
            list,
            heap,
            host,
            heap_key,
            staged_here: stage::region_in(&host.heap),
            compute,
            now,
            epoch,
            persist,
            rest,
            check,
        };
        tables_part(TP_PRE, tm);
        Some((bind, host.gpu_handle(view)))
    }

    /// The tables of one stage: where it reads each put into `made`. None where it is to go the other way, `made` then as it was.
    /// `by`: its tables as the pipeline's steps have them, so that the plan is read only for a table with work; `worked`: there
    /// was one.
    #[allow(clippy::type_complexity)]
    #[allow(clippy::too_many_arguments)]
    pub(super) fn native_stage(
        &mut self,
        bind: &Bind,
        plan: &Plan,
        by: Option<(&Steps, &StageStep)>,
        made: &mut Vec<(u8, u32)>,
        lists: (&mut Vec<u32>, &mut Vec<Placed>, &mut Vec<u32>),
        sums: &mut Sums,
        tm: &mut u64,
        worked: &mut bool,
    ) -> Option<()> {
        let &Bind { compute, now, epoch, persist, rest, check, .. } = bind;
        let (own, starts, selected) = lists;
        tables_add(TC_CALLS, 1);
        let before = made.len();
        let steps = by.map(|(steps, stage)| (steps, steps.tables(stage)));
        for i in 0..steps.map_or_else(|| plan.tables.len(), |s| s.1.len()) {
            let step = steps.map(|(steps, tables)| (steps, &tables[i]));
            let named = step.map_or_else(|| plan.tables[i].slot, |s| s.1.slot);
            let slot = usize::from(named);
            let Some(&Root::Table(table)) = self.roots_ref(compute).get(slot) else {
                continue;
            };
            sums.of[TABLES] += 1;
            let at = self.table_slots[usize::from(compute)].get(slot).filter(|at| at.table == table);
            let (t, persistent) = match at {
                Some(at) => match at.described {
                    Described::Persistent(i) if persist => {
                        (self.native.persist.get(i as usize).filter(|t| t.writes == tablefill::writes(i)), true)
                    }
                    Described::Persistent(_) => (None, true),
                    _ => (Some(&at.native), false),
                },
                None => (None, false),
            };
            if let Some(t) = t
                && t.epoch == epoch
            {
                let (ready, whole, takes) = match step {
                    Some((steps, s)) => (t.ready(s.named_bits(steps), now, persist), s.as_they_are(), s.takes(steps, t, rest)),
                    None => {
                        let plan = &plan.tables[i];
                        (t.ready(&plan.named_bits, now, persist), plan.as_they_are(), plan.takes(t, rest))
                    }
                };
                // (With the check a persistent table is looked at again, and a stage's own list is looked for.)
                if ready && takes && !(check && (persistent || whole > t.len)) {
                    made.push((named, t.user));
                    sums.of[if persistent { PERSIST_STOOD } else { STOOD }] += 1;
                    sums.of[PERSISTENT] += u32::from(persistent);
                    sums.of[STOOD_SHORT] += u32::from(whole > t.len);
                    continue;
                }
            }
            tables_part(TP_STOOD, tm);
            *worked = true;
            if self.native_table(bind, &plan.tables[i], table, made, (own, starts, selected), sums, tm).is_none() {
                made.truncate(before);
                sums.of[OTHER] += 1;
                return None;
            }
        }
        tables_part(TP_STOOD, tm);
        if !own.is_empty() {
            super::steps::fresh();
            for p in starts.iter() {
                let Source::Own(start) = p.source else { continue };
                let Some(at) = self.native.room.put(bind.host, &own[start..start + p.len]) else {
                    made.truncate(before);
                    sums.of[OTHER] += 1;
                    return None;
                };
                made.push((p.slot, at * USER));
            }
            sums.of[WORDS] += own.len() as u32;
        }
        tables_part(TP_PLACE, tm);
        Some(())
    }

    /// The bind's tables are done: what they came to is counted.
    pub(super) fn native_end(&mut self, sums: &mut Sums) {
        [sums.of[OUTSIDE], sums.of[OUTSIDE_AGAIN]] = std::mem::take(&mut self.native.outside.counts);
        let of = |k: usize| u64::from(sums.of[k]);
        tables_add(TC_TABLES, of(TABLES));
        tables_add(TC_BUILDS, of(BUILT) + of(PERSIST_FIRST));
        // (Of the persistent ones [`State::stand`] counts those it looks at.)
        tables_add(TC_STOOD, (of(STOOD) + of(PERSISTENT)).saturating_sub(of(PERSISTENT_WORKED) + of(PERSIST_FIRST)));
        tables_add(TC_ENTRIES, (SLOTS..=REST).chain([NULL]).map(of).sum());
        add(sums);
        tables_flush();
    }

    /// The table at `table`, which root parameter `plan.slot` has: its words made to stand, the work the stage is owed done,
    /// and where the stage reads them put into `made`, or a list of the stage's own into `own` and `starts` (as
    /// [`State::stage_lists`] makes them). None: the other way.
    #[allow(clippy::type_complexity)]
    #[allow(clippy::too_many_arguments)]
    fn native_table(
        &mut self,
        bind: &Bind,
        plan: &TablePlan,
        table: u64,
        made: &mut Vec<(u8, u32)>,
        (own, starts, selected): (&mut Vec<u32>, &mut Vec<Placed>, &mut Vec<u32>),
        sums: &mut Sums,
        tm: &mut u64,
    ) -> Option<()> {
        let &Bind { list, heap, host, heap_key, staged_here, compute, now, epoch, persist, .. } = bind;
        let slot = plan.slot;
        let Some(first) = heap.index(table) else {
            // A table of the sampler heap.
            for u in &plan.used {
                if !self.past_host(u, compute) {
                    self.table_entry(list, u, compute);
                }
            }
            return Some(());
        };
        let described = self.table_slots[usize::from(compute)]
            .get(usize::from(slot))
            .filter(|s| s.table == table)
            .map_or(Described::None, |s| s.described);
        let picks = self.picks(plan, compute, selected);
        let reads = Reads { named: &plan.named, bits: &plan.named_bits, picks };
        let (user, len, takes) = match described {
            // (The other way says so and drops the draw.)
            Described::None => return None,
            Described::Transient(layout) => {
                // (Lent out for the call and put back.)
                let mut t = std::mem::take(&mut self.table_slots[usize::from(compute)][usize::from(slot)].native);
                let stands = t.epoch == epoch;
                let done = if stands {
                    sums.of[OWED] += self.native_owed(bind, (table, first), reads, &mut t, None);
                    Some(())
                } else {
                    self.native_build(bind, (table, first, Described::Transient(layout), 0), reads, &mut t, sums)
                };
                let named = (t.user, t.len);
                let takes = bind.rest && plan.takes(&t, true);
                self.table_slots[usize::from(compute)][usize::from(slot)].native = t;
                sums.of[if stands { STOOD } else { BUILT }] += 1;
                tables_part(if stands { TP_STOOD } else { TP_BUILD }, tm);
                done?;
                (named.0, named.1, takes)
            }
            // C4NATIVE: as a filled table's, under the count of the title's writes into it.
            Described::Persistent(i) if persist => {
                let at = i as usize;
                sums.of[PERSISTENT] += 1;
                if self.native.persist.len() <= at {
                    self.native.persist.resize_with(at + 1, Table::default);
                }
                let mut t = std::mem::take(&mut self.native.persist[at]);
                // (Before any record is read.)
                let writes = tablefill::writes(i);
                let stands = t.epoch == epoch && t.writes == writes;
                if bind.check && t.epoch == epoch && !stands {
                    super::steps::moved();
                }
                let done = if stands {
                    if bind.check {
                        self.native_standing(bind, (table, first, i), &t, sums);
                    }
                    let owed = self.native_owed(bind, (table, first), reads, &mut t, Some(&OWED_BY));
                    sums.of[PERSIST_OWED_ENTRIES] += owed;
                    sums.of[if owed == 0 { PERSIST_IDLE } else { PERSIST_OWED }] += 1;
                    Some(())
                } else {
                    sums.of[PERSIST_FIRST] += 1;
                    self.native_build(bind, (table, first, described, writes), reads, &mut t, sums)
                };
                let named = (t.user, t.len);
                let takes = bind.rest && plan.takes(&t, true);
                self.native.persist[at] = t;
                tables_part(if stands { TP_STOOD } else { TP_BUILD }, tm);
                done?;
                (named.0, named.1, takes)
            }
            Described::Persistent(i) => {
                let at = At::Persistent(i);
                sums.of[PERSISTENT] += 1;
                sums.of[PERSIST_OFF] += 1;
                if self.idle(list, heap_key, (compute, at, described), now, reads).is_none() {
                    let lent = self.lent.take().unwrap_or_default();
                    let mut built = std::mem::replace(self.built_mut(compute, at), lent);
                    let table = (table, first, described);
                    let stood = self.stand(list, host, heap, heap_key, staged_here, table, now, reads, None, &mut built);
                    self.lent = Some(std::mem::replace(self.built_mut(compute, at), built));
                    sums.of[PERSISTENT_WORKED] += 1;
                    stood?;
                }
                // (Built in a chunk of the host list's while the cut was off.)
                if self.built_ref(compute, at).chunk != CHUNK {
                    let words = std::mem::take(&mut self.built_mut(compute, at).words);
                    let placed = self.put(list, heap_key, host, &words);
                    let built = self.built_mut(compute, at);
                    built.words = words;
                    (built.chunk, built.offset) = placed.filter(|p| p.0 == CHUNK)?;
                }
                let built = self.built_ref(compute, at);
                tables_part(TP_OWN, tm);
                ((built.offset * 8) as u32, built.words.len() as u32, false)
            }
        };
        let reach = (plan.named.len() as u32).max(reads.picks.last().map_or(0, |&k| k + 1));
        let mut entries = std::mem::take(&mut self.native.entries);
        let words: &[u32] = match described {
            Described::Persistent(i) if persist => &self.native.persist[i as usize].words,
            Described::Persistent(i) => &self.built_ref(compute, At::Persistent(i)).words,
            _ => &self.table_slots[usize::from(compute)][usize::from(slot)].native.words,
        };
        // The entries named by their bytes' place whose word the program takes as a slot alone (constants among them: told
        // apart by their record below).
        let in_heap = |k: u32| words.get(k as usize).is_some_and(|w| w & BYTES_IN_HEAP != 0) && reads.has(k);
        let viewed = if plan.every_slot {
            (0..words.len() as u32).any(in_heap)
        } else {
            let bits = |(w, &bits): (usize, &u64)| (0..64).filter(move |b| bits & 1 << b != 0).map(move |b| w as u32 * 64 + b);
            plan.slot_bits.iter().enumerate().flat_map(bits).any(in_heap)
        };
        if plan.half_dwords.is_empty() && !viewed && reach <= len {
            self.native.entries = entries;
            made.push((slot, user));
            return Some(());
        }
        let twins =
            if plan.half_dwords.is_empty() { Vec::new() } else { half_twins(heap, &self.live, table, &plan.half_dwords) };
        entries.clear();
        tablefill::entries(described, &mut entries);
        let bytes = |k: u32| {
            in_heap(k)
                && (plan.every_slot || plan.slot_bits.get(k as usize / 64).is_some_and(|w| w & 1 << (k % 64) != 0))
                && crate::descriptor::staged_record(table + u64::from(k) * 32).is_some_and(|r| stage::carried_bytes(&r).is_some())
        };
        let viewed: Vec<(u32, ResourceType)> = if viewed {
            entries.iter().map(|&e| (e & tablefill::INDEX, entry_kind(e))).filter(|&(k, _)| bytes(k)).collect()
        } else {
            Vec::new()
        };
        if twins.is_empty() && viewed.is_empty() && reach <= len {
            self.native.entries = entries;
            made.push((slot, user));
            return Some(());
        }
        // A list of the stage's own: the table's, with the twins and those entries' views in place, the null slot past its end.
        sums.of[OWN_LISTS] += 1;
        // (A stage said to read the table where it lies needs none.)
        if takes {
            sums.of[DIFFERENT] += 1;
            static SAID: AtomicU32 = AtomicU32::new(0);
            if SAID.fetch_add(1, Relaxed) < 8 {
                tracing::warn!(
                    "tables read in place: a stage said to read the table at heap slot {first} where it lies needs a list of its \
                     own (root slot {slot}, {} half textures, {} entries by their bytes, reaches {reach} of {len}; the first 8 \
                     are said)",
                    twins.len(),
                    viewed.len()
                );
            }
        }
        let start = own.len();
        own.extend_from_slice(words);
        own.resize(start + (len.max(reach)) as usize, host.title_null());
        let kind = |k: u32| entries.iter().find(|&&e| e & tablefill::INDEX == k).map(|&e| entry_kind(e));
        if !twins.is_empty() {
            crate::halves::add(crate::halves::N::Fresh, 1);
        }
        for (k, view, twin) in &twins {
            let Some(kind) = kind(*k) else { continue };
            let word = self.twin_entry(list, host, heap_key, view, twin, kind)?;
            if let Some(w) = own.get_mut(start + *k as usize) {
                *w = word;
            }
        }
        for &(k, kind) in &viewed {
            let word = self.view_entry(list, host, heap_key, table + u64::from(k) * 32, kind)?;
            if let Some(w) = own.get_mut(start + k as usize) {
                *w = word;
            }
        }
        self.native.entries = entries;
        starts.push(Placed { slot, source: Source::Own(start), len: own.len() - start, chunk: CHUNK, offset: 0 });
        tables_part(TP_OWN, tm);
        Some(())
    }

    /// The words of the table filled at `table` as it is `described`, written into the memory, always at a new place (draws
    /// recorded before read the words at the old one); the work of the entries the stage reads done where the list has any.
    /// `writes`: the count of the title's writes into a persistent table, read before this.
    fn native_build(
        &mut self,
        bind: &Bind,
        (table, first, described, writes): (u64, u32, Described, u64),
        reads: Reads<'_>,
        t: &mut Table,
        sums: &mut Sums,
    ) -> Option<()> {
        t.epoch = 0;
        let mut entries = std::mem::take(&mut self.native.entries);
        let mut records = std::mem::take(&mut self.native.records);
        entries.clear();
        let count = tablefill::entries(described, &mut entries);
        let written = matches!(described, Described::Persistent(_));
        let built = count.and_then(|count| {
            let at = (table, first, count, written);
            self.native_words(bind, at, (&entries, &mut records), reads, t, sums)
        });
        self.native.entries = entries;
        self.native.records = records;
        built?;
        let len = t.words.len() as u32;
        let at = self.native.room.put(bind.host, &t.words)?;
        sums.of[WORDS] += len;
        t.settle();
        (t.user, t.len, t.counts, t.writes, t.epoch) = (at * USER, len, bind.now, writes, bind.epoch);
        Some(())
    }

    /// [`State::native_build`]'s words: of the table's `count` slots, the null slot but at `entries`. `written`: the title may
    /// write the table meanwhile. Each record is looked at once, in `records`.
    fn native_words(
        &mut self,
        bind: &Bind,
        (table, first, count, written): (u64, u32, u32, bool),
        (entries, records): (&[u32], &mut Vec<[u64; 4]>),
        reads: Reads<'_>,
        t: &mut Table,
        sums: &mut Sums,
    ) -> Option<()> {
        let &Bind { list, heap, host, heap_key, staged_here, .. } = bind;
        t.words.clear();
        t.words.resize(count.max(1) as usize, host.title_null());
        t.rest.clear();
        t.bytes.clear();
        t.bytes.resize(t.words.len().div_ceil(64), 0);
        t.any_bytes = false;
        t.found.clear();
        t.found.resize(t.words.len().div_ceil(64), 0);
        let in_heap = entries_in(heap, table);
        records.clear();
        // What each is looked up by, all on their way before the first is waited for.
        for k in entries.iter().map(|e| e & tablefill::INDEX) {
            let handle = table + u64::from(k) * 32;
            let known = match k < in_heap {
                false => [0; 4],
                true if written => crate::descriptor::record_now(handle),
                // SAFETY: an entry of the table in the view heap, 32 bytes, which nothing writes after the fill.
                true => unsafe { (handle as *const [u64; 4]).read_unaligned() },
            };
            stage::fetch_ahead(&known);
            records.push(known);
        }
        let used = stage::noted();
        for (&e, known) in entries.iter().zip(&*records) {
            let k = e & tablefill::INDEX;
            if k >= in_heap {
                continue;
            }
            let kind = entry_kind(e);
            let handle = table + u64::from(k) * 32;
            let word = match bind.word(known, kind, used) {
                Some((word, by)) => {
                    sums.of[by] += 1;
                    let (at, bit) = (k as usize / 64, 1 << (k % 64));
                    t.found[at] |= bit;
                    if by == BYTES {
                        t.any_bytes = true;
                        t.bytes[at] |= bit;
                    }
                    if bind.check {
                        self.native_checked(bind, (first + k, handle), (known, kind), (word, by), sums);
                    }
                    word
                }
                None => {
                    sums.of[REST] += 1;
                    missed(known, kind, &WHY);
                    let title = Some(first + k);
                    let entry =
                        self.list_entry(list, title, host, heap_key, staged_here, handle, Some(known), kind, reads.has(k), None)?;
                    if entry.owed || entry.lasts != Lasts::List {
                        t.rest.push(Rest { k, kind, owed: entry.owed, lasts: entry.lasts });
                    }
                    entry.word
                }
            };
            t.words[k as usize] = word;
        }
        Some(())
    }

    /// The work the entries of a table whose words stand are owed, done for those the stage reads (as [`State::stand`] does it
    /// for a list that stands): how many those were, by why in `by`.
    fn native_owed(
        &mut self,
        bind: &Bind,
        (table, first): (u64, u32),
        reads: Reads<'_>,
        t: &mut Table,
        by: Option<&'static Reasons>,
    ) -> u32 {
        if t.settled {
            return 0;
        }
        let mut done = 0;
        let now = bind.now;
        let emptied = (t.counts.buffers, t.counts.textures) != (now.buffers, now.textures);
        let opened = t.counts.objects != now.objects;
        t.counts = now;
        for r in &mut t.rest {
            r.owed |= match r.lasts {
                Lasts::Counts => emptied,
                Lasts::Opening => opened,
                Lasts::List => false,
            };
            if r.owed && reads.has(r.k) {
                done += 1;
                let handle = table + u64::from(r.k) * 32;
                if let Some(by) = by {
                    missed(&crate::descriptor::record_now(handle), r.kind, by);
                }
                if let Some(lasts) = self.read_entry(bind.list, Some(first + r.k), t.words[r.k as usize], handle, r.kind) {
                    (r.owed, r.lasts) = (false, lasts);
                }
            }
        }
        t.settle();
        done
    }

    /// C4NATIVE: with the check: the words of persistent table `i`, which stand, against those its records give now. Only of
    /// entries whose word was found from their record; one that its record does not name any more is counted apart.
    fn native_standing(&mut self, bind: &Bind, (table, first, i): (u64, u32, u32), t: &Table, sums: &mut Sums) {
        let mut entries = std::mem::take(&mut self.native.entries);
        entries.clear();
        tablefill::entries(Described::Persistent(i), &mut entries);
        let in_heap = entries_in(bind.heap, table);
        let used = stage::noted();
        let (mut compared, mut gone) = (0, 0);
        let mut different = Vec::new();
        for &e in &entries {
            let k = e & tablefill::INDEX;
            let found = t.found.get(k as usize / 64).is_some_and(|bits| bits & 1 << (k % 64) != 0);
            let Some(&stood) = t.words.get(k as usize).filter(|_| k < in_heap && found) else {
                continue;
            };
            let known = crate::descriptor::record_now(table + u64::from(k) * 32);
            match bind.word(&known, entry_kind(e), used) {
                Some((word, _)) => {
                    compared += 1;
                    if word != stood {
                        different.push((k, stood, word));
                    }
                }
                None => gone += 1,
            }
        }
        self.native.entries = entries;
        sums.of[STANDING_COMPARED] += compared;
        sums.of[STANDING_GONE] += gone;
        if different.is_empty() {
            return;
        }
        // Written, or a view moved, since the bind began: the next bind finds that. (A write is counted after its records.)
        std::thread::sleep(std::time::Duration::from_millis(1));
        if tablefill::writes(i) != t.writes || stage::moved() != bind.now.moved {
            return;
        }
        sums.of[STANDING_DIFFERENT] += different.len() as u32;
        static SAID: AtomicU32 = AtomicU32::new(0);
        if SAID.fetch_add(1, Relaxed) < 8 {
            tracing::warn!(
                "tables read in place: persistent table {i} (heap slot {first}) stands with other words than its records give, \
                 (entry, stands, now): {:x?} (the first 8 tables are said)",
                &different[..different.len().min(8)]
            );
        }
    }

    /// With the check: `word`, found from the record `known` at `handle` alone as `by`, against the other way's.
    fn native_checked(
        &mut self,
        bind: &Bind,
        (title, handle): (u32, u64),
        (known, kind): (&[u64; 4], ResourceType),
        (word, by): (u32, usize),
        sums: &mut Sums,
    ) {
        let &Bind { list, host, heap_key, staged_here, now, .. } = bind;
        if by == NULL {
            // (The other way names the same slot.)
            return;
        }
        let other = bytes_word(list, host, handle, Some(known)).or_else(|| {
            self.list_entry(list, Some(title), host, heap_key, staged_here, handle, Some(known), kind, false, None).map(|e| e.word)
        });
        let same = other == Some(word);
        if !same && stage::moved() != now.moved {
            return;
        }
        sums.of[COMPARED] += 1;
        if same {
            return;
        }
        sums.of[DIFFERENT] += 1;
        static SAID: AtomicU32 = AtomicU32::new(0);
        if SAID.fetch_add(1, Relaxed) < 8 {
            tracing::warn!(
                record = ?crate::descriptor::record_in(known).map(|r| format!("i {:#x} generation {:#x} carried {:x?}", r.i, r.generation, r.carried)),
                "tables read in place: an entry's word is {word:#x} from its record ({}) and {other:x?} the other way \
                 (the first 8 are said)",
                NAMES[by]
            );
        }
    }
}

// What is counted, by its place in [`Sums::of`] and the name it has in the line.

const NAMES: [&str; KINDS] = [
    "tables", "built", "stood", "persistent", "persistent_worked", "own_lists", "words", "slots", "objects", "bytes", "constants",
    "rest", "owed", "other", "compared", "different", "persist_stood", "persist_idle", "persist_owed", "persist_first",
    "persist_owed_entries", "standing_compared", "standing_different", "standing_gone", "null", "outside", "outside_again",
    "stood_short", "persist_off", "steps", "steps_not", "steps_fresh", "steps_compared", "steps_different",
    "steps_moved",
];
/// Those that are 0 in a sound run: the line has their sum of the 5 s, which a mean a frame would round to 0.
const FAULTS: [usize; 4] = [OTHER, DIFFERENT, STANDING_DIFFERENT, STEPS_DIFFERENT];
/// Tables stages read; of them those whose words were written, that stood, the persistent ones and of these those that went
/// through [`State::stand`].
const TABLES: usize = 0;
const BUILT: usize = 1;
const STOOD: usize = 2;
const PERSISTENT: usize = 3;
const PERSISTENT_WORKED: usize = 4;
/// Lists of a stage's own.
const OWN_LISTS: usize = 5;
/// Words written.
const WORDS: usize = 6;
/// Entries found from their record, by what it names; those the list had work for.
const SLOTS: usize = 7;
const OBJECTS: usize = 8;
const BYTES: usize = 9;
const CONSTANTS: usize = 10;
const REST: usize = 11;
/// Entries of standing tables whose work was done.
const OWED: usize = 12;
/// Stages that went the other way.
const OTHER: usize = 13;
/// With the check: words compared, different.
const COMPARED: usize = 14;
const DIFFERENT: usize = 15;
// C4NATIVE. With `persist`, of the persistent ones: those whose words stood by one compare, stood with nothing owed or with
// something owed that the stage names, and whose words were written; the entries that were owed. (These four and
// [`PERSIST_OFF`] add up to `persistent`.)
const PERSIST_STOOD: usize = 16;
const PERSIST_IDLE: usize = 17;
const PERSIST_OWED: usize = 18;
const PERSIST_FIRST: usize = 19;
const PERSIST_OWED_ENTRIES: usize = 20;
/// With the check, of their words that stood: compared, different, no more named by their record alone.
const STANDING_COMPARED: usize = 21;
const STANDING_DIFFERENT: usize = 22;
const STANDING_GONE: usize = 23;
/// With `rest`, entries found from their record as the null view of constants.
const NULL: usize = 24;
/// Constants outside the fed heap: copies filled, copies named again.
const OUTSIDE: usize = 25;
const OUTSIDE_AGAIN: usize = 26;
/// Of the tables that stood by one compare, those that only `rest` lets stand so.
const STOOD_SHORT: usize = 27;
/// Persistent tables read without `persist`: a few frames' in a window after one without it, whose last binds the line has.
const PERSIST_OFF: usize = 28;
/// C4STEPS: binds by their pipeline's steps, and with the cut on those of a pipeline without them. With the check, of the
/// first: those in which either way took memory for the draw alone, those after which the other way had nothing to send, those
/// after which it had ([`super::steps`]).
pub(super) const STEPS_RUN: usize = 29;
pub(super) const STEPS_NOT: usize = 30;
pub(super) const STEPS_FRESH: usize = 31;
pub(super) const STEPS_COMPARED: usize = 32;
pub(super) const STEPS_DIFFERENT: usize = 33;
/// Those after which it had, but what the tables stand by had moved meanwhile (another thread's change): built again, they lie at
/// another place.
pub(super) const STEPS_MOVED: usize = 34;
const KINDS: usize = 35;

/// What a stage's bind counts.
#[derive(Clone, Copy)]
pub(super) struct Sums {
    pub(super) of: [u32; KINDS],
}

impl Default for Sums {
    fn default() -> Sums {
        Sums { of: [0; KINDS] }
    }
}

static TOTAL: [AtomicU64; KINDS] = [const { AtomicU64::new(0) }; KINDS];
/// Blocks lists have now, the most since the line before, asks with none left.
static TAKEN: AtomicU32 = AtomicU32::new(0);
static MOST: AtomicU32 = AtomicU32::new(0);
static NONE: AtomicU64 = AtomicU64::new(0);
/// Uses of a buffer object under an open write lock that a submission found by its mark.
static OPEN: AtomicU64 = AtomicU64::new(0);
/// Why entries were left to the list, of one in [`ASKED`]: the unordered ones apart, by `stage::other` else.
type Reasons = [AtomicU64; stage::Other::NAMES.len()];
static WHY: Reasons = [const { AtomicU64::new(0) }; stage::Other::NAMES.len()];
/// C4NATIVE: the same of the entries of standing persistent tables that were owed something.
static OWED_BY: Reasons = [const { AtomicU64::new(0) }; stage::Other::NAMES.len()];
const ASKED: u32 = 16;

fn missed(record: &[u64; 4], kind: ResourceType, by: &Reasons) {
    thread_local!(static NEXT: Cell<u32> = const { Cell::new(0) });
    let n = NEXT.get().wrapping_add(1);
    NEXT.set(n);
    if n.is_multiple_of(ASKED) {
        let why = stage::other(crate::descriptor::record_in(record).as_ref(), kind != ResourceType::Uav);
        by[why as usize].fetch_add(u64::from(ASKED), Relaxed);
    }
}

/// A submission noted `n` uses more under an open write lock by the marks of a list.
pub(crate) fn open(n: u64) {
    if n > 0 {
        OPEN.fetch_add(n, Relaxed);
    }
}

/// Binds a thread's sums go to the totals after.
const TOGETHER: u32 = 64;

pub(super) fn add(sums: &Sums) {
    thread_local! {
        static HERE: RefCell<([u32; KINDS], u32)> = const { RefCell::new(([0; KINDS], 0)) };
    }
    HERE.with_borrow_mut(|(counts, binds)| {
        counts.iter_mut().zip(sums.of).for_each(|(count, by)| *count += by);
        *binds += 1;
        if *binds < TOGETHER {
            return;
        }
        TOTAL.iter().zip(&*counts).filter(|(_, by)| **by != 0).for_each(|(total, by)| {
            total.fetch_add(u64::from(*by), Relaxed);
        });
        (*counts, *binds) = ([0; KINDS], 0);
    });
}

/// The line every 5 s: what the binds made with the cut on did, a frame.
fn line() {
    static HELD: [Held; 4] = [const { Held::new() }; 4];
    static FRAMES: AtomicU64 = AtomicU64::new(0);
    let [on, persist, rest, steps] =
        [(0, CUT_NATIVE), (1, CUT_PERSIST), (2, CUT_REST), (3, CUT_STEPS)].map(|(k, bit)| HELD[k].over(bit));
    let now = crate::frame::current();
    let frames = now.saturating_sub(FRAMES.swap(now, Relaxed)).max(1);
    let each = |k: usize| format!("{}={:.0}", NAMES[k], TOTAL[k].swap(0, Relaxed) as f64 / frames as f64);
    let counts: Vec<String> = (0..KINDS).filter(|k| !FAULTS.contains(k)).map(each).collect();
    let faults: Vec<String> = FAULTS.iter().map(|&k| format!("{}={}", NAMES[k], TOTAL[k].swap(0, Relaxed))).collect();
    let reasons = |of: &Reasons| {
        let mut by: Vec<_> = stage::Other::NAMES.iter().zip(of).map(|(name, n)| (n.swap(0, Relaxed), name)).collect();
        by.sort_unstable_by(|a, b| b.cmp(a));
        let by = by.iter().filter(|b| b.0 != 0).map(|(n, name)| format!("{name}:{:.0}", *n as f64 / frames as f64));
        by.collect::<Vec<String>>().join(",")
    };
    tracing::info!(
        target: "larp_gpu::dropit",
        "c3cpu native: cut={on} persist={persist} left={rest} steps={steps} frames={frames} in_all [{}] a_frame [{}] rest_by=[{}] \
         persist_owed_by=[{}] blocks={} blocks_most={} none={} open_objects={} check={} pipelines=[{}]",
        faults.join(" "),
        counts.join(" "),
        reasons(&WHY),
        reasons(&OWED_BY),
        TAKEN.load(Relaxed),
        MOST.swap(TAKEN.load(Relaxed), Relaxed),
        NONE.swap(0, Relaxed),
        OPEN.swap(0, Relaxed),
        u8::from(checked()),
        super::steps::pipelines(),
    );
}

/// Has the line written where the run asks for the cut (once).
pub(super) fn begin() {
    static BEGUN: std::sync::Once = std::sync::Once::new();
    BEGUN.call_once(|| {
        if asked() {
            crate::threadset::each_step(line);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn c3cpu_native_words_stand_under_one_number_while_nothing_they_stand_by_is_another() {
        let mut tables = Tables::default();
        let stands: Stands = (1, 2, 3, 4, 5, (false, false));
        let first = tables.epoch(stands);
        assert!(first != 0 && tables.epoch(stands) == first);
        let mut seen = vec![first];
        let off = (false, false);
        for other in [
            (9, 2, 3, 4, 5, off),
            (1, 9, 3, 4, 5, off),
            (1, 2, 9, 4, 5, off),
            (1, 2, 3, 9, 5, off),
            (1, 2, 3, 4, 9, off),
            (1, 2, 3, 4, 5, (true, false)),
            (1, 2, 3, 4, 5, (false, true)),
            stands,
        ] {
            let epoch = tables.epoch(other);
            assert!(!seen.contains(&epoch), "a number of its own, also for what stood before");
            assert_eq!(tables.epoch(other), epoch);
            seen.push(epoch);
        }
        // Words given back stand under no number any more, whatever comes next.
        tables.clear();
        assert!(!seen.contains(&tables.epoch(stands)));
        assert_eq!(Table::default().epoch, 0);
        assert!(!Table::default().settled);
    }

    #[test]
    fn c3cpu_native_a_dword_names_any_word_of_the_memory() {
        let last = BLOCK * BLOCKS - 1;
        assert_eq!(u64::from(last) * u64::from(USER) >> 32, 0, "the last word's place fits the dword");
        assert_eq!(Memory::BYTES, u64::from(last + 1) * 4);
        assert_eq!(NAMES[DIFFERENT], "different");
        assert_eq!((NAMES[SLOTS], NAMES[REST], NAMES[OTHER]), ("slots", "rest", "other"));
        let named = [(PERSIST_STOOD, "persist_stood"), (PERSIST_FIRST, "persist_first"), (STANDING_DIFFERENT, "standing_different")];
        let more = [(NULL, "null"), (OUTSIDE_AGAIN, "outside_again"), (STOOD_SHORT, "stood_short")];
        assert!(named.iter().chain(&more).all(|&(k, name)| NAMES[k] == name));
    }

    fn rest_at(k: u32, owed: bool, lasts: Lasts) -> Rest {
        Rest { k, kind: ResourceType::Srv, owed, lasts }
    }

    #[test]
    fn c4native_a_stage_waits_only_for_the_owed_entries_it_names() {
        let now = Counts::default();
        let mut t = Table { rest: vec![rest_at(3, false, Lasts::List), rest_at(70, true, Lasts::Counts)], ..Table::default() };
        t.settle();
        assert!(!t.settled && t.due == [0, 1 << 6]);
        assert!(t.ready(&[u64::MAX], now, true), "the stage names no entry past 63");
        assert!(t.ready(&[u64::MAX, !(1 << 6)], now, true));
        assert!(!t.ready(&[0, 1 << 6], now, true));
        assert!(!t.ready(&[0], now, false), "without the cut a table is ready as a whole");
        assert!(!t.ready(&[0], Counts { buffers: 9, ..now }, true), "under other counts it is looked at again");
        // Done for good: ready whatever the counts are. Done until something is emptied: under these counts alone.
        t.rest[1] = rest_at(70, false, Lasts::List);
        t.settle();
        assert!(t.settled && t.due.is_empty() && t.ready(&[0, 1 << 6], Counts { buffers: 9, ..now }, false));
        t.rest[1] = rest_at(70, false, Lasts::Counts);
        t.settle();
        assert!(!t.settled && t.ready(&[0, 1 << 6], now, true) && !t.ready(&[0, 1 << 6], now, false));
    }

    #[test]
    fn c4native_a_stage_that_takes_slots_alone_reads_the_table_where_no_bytes_are_among_them() {
        let plan = |named: usize, slot_bits: Vec<u64>, every_slot: bool| TablePlan {
            slot: 0,
            used: Vec::new(),
            named: vec![Some(ResourceType::Srv); named],
            named_bits: Vec::new(),
            indexed: Vec::new(),
            halves: Vec::new(),
            half_dwords: Vec::new(),
            slot_bits,
            every_slot,
            #[cfg(feature = "diagnostics")]
            constant_reads: Vec::new(),
        };
        // (Entry 65's word is the place of bytes.)
        let t = Table { len: 80, bytes: vec![0, 1 << 1], any_bytes: true, ..Table::default() };
        assert!(plan(80, vec![], false).takes(&t, false) && plan(80, vec![], false).takes(&t, true));
        assert!(!plan(81, vec![], false).takes(&t, false) && !plan(81, vec![], false).takes(&t, true), "past the table's end");
        let slots = plan(80, vec![u64::MAX, !(1 << 1)], false);
        assert!(!slots.takes(&t, false) && slots.takes(&t, true));
        assert!(!plan(80, vec![0, 1 << 1], false).takes(&t, true), "it takes bytes for a slot");
        assert!(!plan(2, vec![], true).takes(&t, true), "it may take any entry's");
        let none = Table { len: 80, bytes: vec![0, 0], ..Table::default() };
        assert!(plan(2, vec![], true).takes(&none, true) && !plan(2, vec![], true).takes(&none, false));
        for own in [
            TablePlan { half_dwords: vec![9], ..plan(2, vec![], false) },
            TablePlan { halves: vec![1], ..plan(2, vec![], false) },
        ] {
            assert!(!own.takes(&none, true), "a list of its own may be needed");
        }
    }

    #[test]
    fn c4native_constants_outside_the_heap_are_named_again_under_one_key_alone() {
        crate::sixty::test_cuts(CUT_NATIVE | CUT_REST);
        if !rest() {
            // (Another test's queue has run: the cut is off for good.)
            return;
        }
        let mut tables = Tables::default();
        // (No memory of the title's: neither fed, nor the card's, nor in the air.)
        let (at, under): (u64, Under) = (0x7000_1234_5000, (1, (2, 3), 4));
        assert_eq!(tables.outside_again(under, at, 256), None);
        tables.outside_filled(under, at, 256, 77);
        assert_eq!(tables.outside_again(under, at, 256), Some(77));
        assert_eq!((tables.outside_again(under, at, 512), tables.outside_again(under, at + 256, 256)), (None, None));
        for other in [(9, (2, 3), 4), (1, (9, 3), 4), (1, (2, 9), 4), (1, (2, 3), 9)] {
            tables.outside_filled(under, at, 256, 78);
            assert_eq!(tables.outside_again(other, at, 256), None, "{other:?}");
            assert_eq!(tables.outside_again(under, at, 256), None, "nothing is kept of the key before");
        }
        tables.outside_filled(under, at, 256, 79);
        tables.clear();
        assert_eq!(tables.outside_again(under, at, 256), None, "its slot is given back");
        assert_eq!(tables.outside.counts, [6, 1]);
    }

    #[test]
    fn c3cpu_native_a_list_takes_the_memory_by_blocks_and_gives_all_back() {
        if memory().is_none() {
            // (A card whose memory cannot be mapped: nothing goes this way.)
            return;
        }
        let mut room = Room::default();
        let mut ends: Vec<(u32, u32)> = Vec::new();
        for n in [1, 7, 4_000, 90, BLOCK, 1, BLOCK - 1, 2] {
            let (at, to) = room.take(n).expect("room");
            assert_eq!(at / BLOCK, (at + n - 1) / BLOCK, "in one block");
            assert!(ends.iter().all(|&(from, end)| at >= end || at + n <= from), "no word given twice");
            // SAFETY: the room just given.
            unsafe { to.write_volatile(at) };
            ends.push((at, at + n));
        }
        assert!(room.take(BLOCK + 1).is_none(), "more than a block");
        let held = room.blocks.clone();
        assert!(held.len() >= 4);
        room.give_back();
        assert!(room.blocks.is_empty());
        let free = memory().expect("made").free.lock().unwrap_or_else(|e| e.into_inner()).clone();
        assert!(held.iter().all(|b| free.iter().filter(|f| *f == b).count() == 1), "each back once");
    }
}
