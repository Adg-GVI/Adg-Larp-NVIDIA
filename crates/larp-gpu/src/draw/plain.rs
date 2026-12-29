//! C3BV: the entries of a table's list that the list has nothing to do
//! for but to name them ([`crate::sixty::CUT_PLAIN`]), and the lists that
//! stand and owe a stage nothing. `docs/topics/bv-ports.md`.
//!
//! After bandaid's plain views and `stand_idle` (github.com/dasidk/bandaid,
//! `crates/larp-gpu/src/draw.rs`, GPL-3.0-or-later).
//!
//! **An entry.** A build of a table's list ([`super::State::stand`]) finds
//! each entry the list before has no word for: by a counted read of its
//! record for bytes, by another for a view, whose slot is taken at the
//! list's first sight of it and its memory made readable. Here the record is
//! the one the build read already (a transient table is not written after
//! its fill), and where it names bytes or constants of the fed heap, or a
//! plain view of a table or a texture (`crate::descriptor::stage::plain`),
//! that says the word, the same one. What the other way leaves with the list
//! is one hold of the fed heap's copy, asked here once a build. Such an entry
//! owes nothing while the list stands ([`super::Lasts::List`]), as an entry
//! that names constants.
//!
//! The other way keeps every entry it is right for: of persistent tables,
//! unordered entries, views with work of their own, per-frame views, the
//! null view of constants, constants outside the fed heap.
//!
//! C3CPU (cut `holds`): and a buffer view whose copy the list has only to hold, a buffer object's or memory the
//! card owns, 60 % of what went the other way in c3cpu12. Its first use in a list holds the copy and sets the bits
//! the other way sets (`super::Seen`), so each finds what the other did.
//!
//! **A list that stands.** A bind lends a list out of its place and back,
//! two exchanges, to do the work its stage is owed. Where the list stands
//! under the very counts of the bind and the stage reads no entry that is
//! owed, there is none: the list is read where it lies ([`super::Built::idle`]).
//!
//! **Switched at any time.** A list built one way stands under the other: an
//! entry's word is the same, and one that owes nothing here has nothing the
//! other way would do later. Taken again (a slot that may have moved) an
//! entry goes the other way under both states. Diagnostics builds, whose
//! checks compare and count every use, go the other way always.
//!
//! `LARP_PLAIN_CHECK=1`: while the cut is on every entry is found both ways
//! and every list that stands idle is lent out too; the line counts what
//! differs (`different`, 0) and warns of the first.

use std::cell::Cell;
use std::sync::{Arc, OnceLock};
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering::Relaxed};

use larp_shader::ResourceType;

use super::{EP_BYTES, EP_CONSTANTS, EP_FOUND, EP_REPEAT, Entry, Lasts, Own, Seen, Steady};
use crate::askwhy::{Ask, Who};
use crate::descriptor::host::HostHeap;
use crate::descriptor::stage::{self, Live, Plain};
use crate::host::HostList;
use crate::shadow::Shadow;
use crate::sixty::{CUT_HOLDS, CUT_PLAIN, cut, cut_asked};
use crate::threadset::Held;

/// Whether binds go this way now: asked once a stage's bind. Not once the
/// host's compute queue is in use: a plain texture's read is not noted by
/// name, and the layer's order of a copy into it on one queue and the read on
/// the other goes by that note (`crate::host`'s `meet`).
pub(super) fn on() -> bool {
    !cfg!(feature = "diagnostics") && cut(CUT_PLAIN) && !crate::queues::by_name()
}

/// Whether both ways are taken and compared (`LARP_PLAIN_CHECK=1`).
pub(super) fn checked() -> bool {
    static CHECKED: crate::apart::Apart<OnceLock<bool>> = crate::apart::Apart(OnceLock::new());
    *CHECKED.get_or_init(|| std::env::var_os("LARP_PLAIN_CHECK").is_some_and(|v| v == "1"))
}

/// What a bind counts, for the line.
#[derive(Clone, Copy, Default)]
pub(super) struct Sums {
    /// Entries named here: slots, bytes, constants.
    pub(super) slots: u32,
    pub(super) bytes: u32,
    pub(super) constants: u32,
    /// Entries of the same builds that went the other way.
    pub(super) other: u32,
    /// Lists that stood idle, and stood but were lent out.
    pub(super) idle: u32,
    pub(super) lent: u32,
    /// With the check: compared; not, as a view moved meanwhile; different.
    compared: u32,
    moved: u32,
    different: u32,
    /// The list was asked to hold the fed heap's copy.
    held: bool,
    /// C3CPU: buffers whose copy is only held are named here too (the cut); how many were, and of them those
    /// whose bits said that the list holds them.
    holds: bool,
    kept: u32,
    again: u32,
}

impl Sums {
    /// For one stage's bind.
    pub(super) fn new() -> Self {
        Self { holds: cut(CUT_HOLDS), ..Self::default() }
    }
}

/// An entry named here, and the path it is timed by (`super::ENTRY_PATH`).
pub(super) struct Named {
    pub(super) entry: Entry,
    pub(super) path: u8,
}

/// The entry of a table's list for `record`, the 32 bytes of its slot in a
/// table nothing writes any more, read by a stage as `kind`; `None`: the
/// other way finds it. `staged_here`: the staging region is in the bound
/// view heap; `live`: the list's place in the order of lists, live before
/// this look.
pub(super) fn named(
    list: &HostList,
    host: &HostHeap,
    record: &[u64; 4],
    (kind, staged_here, live): (ResourceType, bool, &Live),
    (seen, read): (&mut Seen, bool),
    sums: &mut Sums,
) -> Option<Named> {
    let found = name(list, host, record, (kind, staged_here, live), (seen, read), sums);
    if found.is_none() {
        missed(record, staged_here && kind != ResourceType::Uav);
    }
    found
}

/// One in so many of the entries that go the other way is asked why.
const ASKED: u32 = 16;
static WHY: [AtomicU64; stage::Other::NAMES.len()] = [const { AtomicU64::new(0) }; stage::Other::NAMES.len()];

/// C3CPU: counts why the entry of `record` goes the other way ([`stage::other`]), each [`ASKED`]th of a thread.
fn missed(record: &[u64; 4], slots: bool) {
    thread_local!(static NEXT: Cell<u32> = const { Cell::new(0) });
    let n = NEXT.get().wrapping_add(1);
    NEXT.set(n);
    if n.is_multiple_of(ASKED) {
        let why = stage::other(crate::descriptor::record_in(record).as_ref(), slots);
        WHY[why as usize].fetch_add(u64::from(ASKED), Relaxed);
    }
}

/// [`named`], with nothing counted of what it does not find.
fn name(
    list: &HostList,
    host: &HostHeap,
    record: &[u64; 4],
    (kind, staged_here, live): (ResourceType, bool, &Live),
    (seen, read): (&mut Seen, bool),
    sums: &mut Sums,
) -> Option<Named> {
    let r = crate::descriptor::record_in(record)?;
    // The hold the other way asks of the list at each such entry: its first
    // stands until the list's reset.
    let mut hold = |copy: &Arc<Shadow>, at: u64, len: u64, who: Who| {
        if !std::mem::replace(&mut sums.held, true) {
            copy.refresh(list, at, len, Ask::sized(who, len));
        }
    };
    let entry = |word, own| Entry { word, owed: false, lasts: Lasts::List, own };
    match stage::plain(&r, (staged_here && kind != ResourceType::Uav, sums.holds), live)? {
        // As `super::bytes_word`.
        Plain::Bytes { at, len } => {
            let units = host.heap_view(at, len)?;
            hold(crate::heapfeed::copy_holding(at, u64::from(len))?, at, u64::from(len), Who::TableSrv);
            Some(Named { entry: entry(larp_shader::emit::BYTES_IN_HEAP | units, Own::Place), path: EP_BYTES })
        }
        // As `super::table_constants`, whose first look is for these.
        Plain::Constants { at, size } => {
            let copy = crate::heapfeed::copy_holding(at, u64::from(size))?;
            let units = host.heap_view(at, size)?;
            hold(copy, at, u64::from(size), Who::TableCbv);
            Some(Named { entry: entry(larp_shader::emit::CONSTANTS_IN_HEAP | units, Own::Place), path: EP_CONSTANTS })
        }
        Plain::Slot { index, copy } => {
            if let Some((copy, at, len)) = copy {
                hold(copy, at, len, Who::TableSrv);
            }
            Some(Named { entry: entry(index, Own::None), path: EP_REPEAT })
        }
        // As `super::State::list_entry` with `super::readable`, of a copy that is `only_held`.
        Plain::Buffer(b) => {
            let n = stage::numbered(b.index)?;
            if seen.named.test(n) {
                let ready = seen.ready(list, n, kind, false);
                if ready.is_some() || !read {
                    (sums.kept, sums.again) = (sums.kept + 1, sums.again + 1);
                    let entry = Entry { word: b.index, owed: ready.is_none(), lasts: ready.unwrap_or(Lasts::Counts), own: Own::None };
                    return Some(Named { entry, path: EP_REPEAT });
                }
            }
            let (copy, at, len) = b.held()?;
            seen.named.set(n);
            if read {
                copy.owned_use(list, at, len, Ask::sized(if kind == ResourceType::Cbv { Who::TableCbv } else { Who::TableSrv }, len));
                seen.made_ready(list, n, if copy.uploaded() { Steady::Object } else { Steady::Held { writes: false } });
            }
            let ready = seen.ready(list, n, kind, false);
            sums.kept += 1;
            let entry = Entry { word: b.index, owed: ready.is_none(), lasts: ready.unwrap_or(Lasts::Counts), own: Own::None };
            Some(Named { entry, path: EP_FOUND })
        }
    }
}

/// With the check: the entry a build keeps of `here`, found here while
/// `stage::moved` was `moved`, and `other`, found the other way since. One
/// that differs is counted and the other way's is kept, unless a view moved
/// meanwhile (`again`: this way asked once more).
pub(super) fn compare(
    here: Option<Named>,
    other: Entry,
    moved: u64,
    sums: &mut Sums,
    again: impl FnOnce(&mut Sums) -> Option<Named>,
) -> Entry {
    let Some(here) = here else { return other };
    let same = |here: &Entry| here.word == other.word && here.own == other.own;
    if same(&here.entry) {
        sums.compared += 1;
        return here.entry;
    }
    let again = again(sums);
    if stage::moved() != moved || again.is_some_and(|again| same(&again.entry)) {
        sums.moved += 1;
        return other;
    }
    sums.differs("a table's entry", here.entry.word, other.word);
    other
}

impl Sums {
    /// With the check: a list judged idle was lent out all the same, and
    /// stood with nothing written anew (`same`) or not.
    pub(super) fn idle_checked(&mut self, same: bool) {
        if same {
            self.compared += 1;
        } else {
            self.differs("a list that stands idle", 0, 0);
        }
    }

    fn differs(&mut self, what: &str, here: u32, other: u32) {
        self.compared += 1;
        self.different += 1;
        static SAID: AtomicU32 = AtomicU32::new(0);
        if SAID.fetch_add(1, Relaxed) < 8 {
            tracing::warn!("plain views' check: {what} is {here:#x} here and {other:#x} the other way (the first 8 are said)");
        }
    }

    /// What the line has, in its order.
    fn all(&self) -> [u32; KINDS] {
        [
            self.slots,
            self.bytes,
            self.constants,
            self.other,
            self.idle,
            self.lent,
            self.compared,
            self.moved,
            self.different,
            self.kept,
            self.again,
        ]
    }
}

const KINDS: usize = 11;
static TOTAL: [AtomicU64; KINDS] = [const { AtomicU64::new(0) }; KINDS];

/// Binds a thread's sums go to the totals after.
const TOGETHER: u32 = 64;

thread_local! {
    static HERE: Cell<([u32; KINDS], u32)> = const { Cell::new(([0; KINDS], 0)) };
}

/// Adds what a stage's bind counted.
pub(super) fn add(sums: &Sums) {
    HERE.with(|here| {
        let (mut counts, binds) = here.get();
        for (count, by) in counts.iter_mut().zip(sums.all()) {
            *count += by;
        }
        if binds + 1 < TOGETHER {
            here.set((counts, binds + 1));
            return;
        }
        for (total, by) in TOTAL.iter().zip(counts) {
            if by != 0 {
                total.fetch_add(u64::from(by), Relaxed);
            }
        }
        here.set(([0; KINDS], 0));
    });
}

/// The line every 5 s where the run asks for the cut: over its window, what
/// the binds made with the cut on did (each thread's last binds not told
/// yet).
fn line() {
    static HELD: Held = Held::new();
    static FRAMES: AtomicU64 = AtomicU64::new(0);
    let on = HELD.over(CUT_PLAIN);
    let now = crate::frame::current();
    let frames = now.saturating_sub(FRAMES.swap(now, Relaxed));
    let [slots, bytes, constants, other, idle, lent, compared, moved, different, kept, again]: [u64; KINDS] =
        std::array::from_fn(|i| TOTAL[i].swap(0, Relaxed));
    tracing::info!(
        target: "larp_gpu::dropit",
        "c3bv plain: cut={on} frames={frames} slots={slots} bytes={bytes} constants={constants} other_way={other} \
         holds={kept} holds_again={again} idle={idle} lent={lent} check={} compared={compared} moved={moved} different={different} other_by=[{}]",
        u8::from(checked()),
        // C3CPU: why, a frame, of one in ASKED of them; the most first.
        why(frames),
    );
}

/// Why entries went the other way since it was last asked, a frame, the most first.
fn why(frames: u64) -> String {
    let mut by: Vec<_> = stage::Other::NAMES.iter().zip(&WHY).map(|(name, n)| (n.swap(0, Relaxed), name)).collect();
    by.sort_unstable_by(|a, b| b.cmp(a));
    let each = |(n, name): &(u64, &&str)| format!("{name}:{:.0}", *n as f64 / frames.max(1) as f64);
    by.iter().filter(|b| b.0 != 0).map(each).collect::<Vec<_>>().join(",")
}

/// Has the line written where the run asks for the cut (once).
pub(super) fn begin() {
    static BEGUN: std::sync::Once = std::sync::Once::new();
    BEGUN.call_once(|| {
        if cut_asked(CUT_PLAIN) {
            crate::threadset::each_step(line);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::super::{Built, LASTS_SHIFT, OWED, OWN_SHIFT, Reads, walked};
    use super::*;

    fn next(state: &mut u64) -> u32 {
        *state = state.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        (*state >> 33) as u32
    }

    #[test]
    fn c3bv_plain_a_list_is_idle_only_where_no_entry_the_stage_reads_is_owed() {
        let mut state = 0xC3B8;
        let (mut idles, mut busy) = (0, 0);
        for _ in 0..20_000 {
            let count = next(&mut state) % 200 + 1;
            let mut built = Built { words: vec![0; count as usize], ..Built::default() };
            // (Few owed, so that both answers come often.)
            let rare = next(&mut state) % 60 + 1;
            built.entries = (0..count)
                .filter(|k| k % 5 != 3)
                .map(|k| k | if next(&mut state).is_multiple_of(rare) { OWED } else { 0 })
                .collect();
            built.owe();
            // The stage's names may reach past the table, as its picks may.
            let reach = next(&mut state) % 260;
            let named: Vec<Option<ResourceType>> =
                (0..reach).map(|_| next(&mut state).is_multiple_of(9).then_some(ResourceType::Srv)).collect();
            let mut bits = vec![0u64; named.len().div_ceil(64)];
            named.iter().enumerate().filter(|(_, n)| n.is_some()).for_each(|(k, _)| bits[k / 64] |= 1 << (k % 64));
            let mut picks: Vec<u32> = (0..next(&mut state) % 4).map(|_| next(&mut state) % 300).collect();
            picks.sort_unstable();
            picks.dedup();
            let reads = Reads { named: &named, bits: &bits, picks: &picks };
            let owed = built.entries.iter().any(|&e| e & OWED != 0 && reads.has(e & crate::tablefill::INDEX));
            assert_eq!(built.idle(reads), !owed);
            if owed { busy += 1 } else { idles += 1 }
        }
        assert!(idles > 1_000 && busy > 1_000, "{idles} idle, {busy} not");
    }

    #[test]
    fn c3bv_plain_an_entry_named_here_owes_nothing_for_as_long_as_the_list_stands() {
        for own in [Own::None, Own::Place] {
            let old = 0x12 | OWED | 1 << LASTS_SHIFT | 1 << OWN_SHIFT;
            let kept = walked(old, &Entry { word: 7, owed: false, lasts: Lasts::List, own });
            assert_eq!(kept & crate::tablefill::INDEX, 0x12);
            assert_eq!(kept & OWED, 0);
            assert!(Lasts::of(kept) == Lasts::List && Own::of(kept) == own);
        }
    }

    #[test]
    fn c3bv_plain_the_check_keeps_the_other_ways_entry_where_the_two_differ() {
        let entry = |word, own| Entry { word, owed: false, lasts: Lasts::List, own };
        let here = |word, own| Some(Named { entry: entry(word, own), path: EP_REPEAT });
        let mut sums = Sums::default();
        let moved = stage::moved();
        let owed = Entry { owed: true, lasts: Lasts::Counts, ..entry(5, Own::None) };
        let same = compare(here(5, Own::None), owed, moved, &mut sums, |_| None);
        assert!(same.word == 5 && !same.owed, "the entry named here");
        assert_eq!((sums.compared, sums.moved, sums.different), (1, 0, 0));
        // Moved since: this way asked again gives the other's word.
        let other = compare(here(5, Own::None), entry(6, Own::None), moved, &mut sums, |_| here(6, Own::None));
        assert_eq!((other.word, sums.moved, sums.different), (6, 1, 0));
        // (Another test may move a view meanwhile: counted so then.)
        let other = compare(here(5, Own::None), entry(5, Own::View), moved, &mut sums, |_| here(5, Own::None));
        assert!(other.own == Own::View);
        assert_eq!(sums.moved + sums.different, 2);
        assert_eq!(compare(None, entry(9, Own::None), moved, &mut sums, |_| None).word, 9);
        assert_eq!(sums.moved + sums.different, 2, "nothing named here, nothing compared");
    }
}
