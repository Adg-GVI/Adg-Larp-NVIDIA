//! C3BV: which recording items the cut `long` queues, by what they
//! weigh ([`crate::sixty::CUT_WEIGH`]), and the thread of an item the frame
//! waits for raised while it runs it ([`crate::sixty::CUT_BOOST`]).
//! `docs/topics/bv-ports.md`.
//!
//! **`weigh`.** `long` marks an item by its wall and gives the slot marked
//! longest ago to a newcomer (`crate::sixty::rec_item`). More items than
//! slots run over its limit, and lighting begins first of all, so its mark is
//! always the oldest when the others end: in run c3lmb31 23 lists took the
//! eight slots in turn, lighting was marked in 30 % of the lines, and one that
//! only waits (0.1 ms of its own) in 59 %. Here an item is weighed by its own
//! thread's processor time, and a slot goes to a heavier item only. An item
//! queued leaves its binds to a companion, so it then weighs less: its weight
//! while queued is what it took before, scaled by how what is left of it has
//! changed since ([`Mark::weight`]). (bandaid and vodka queue every list and
//! have no such table.)
//!
//! **`boost`.** After bandaid's `LARP_LPT_BOOST`
//! (github.com/dasidk/bandaid, `apps/larp/src/subrender.rs`,
//! GPL-3.0-or-later): the thread that runs lighting or the ray-tracing
//! instances' item stands over every other of the process for that item. The
//! record side is at highest already (`crate::threadset`, `side`), so this is
//! the one level above it, for two threads at most and some 25 ms each.
//!
//! **`heavy`** (C4CARD). Where `side` holds every recording thread at
//! highest all the time, this raises one to it only while it records a list
//! that takes [`HEAVY_US`] or more of its processor ([`crate::itemorder`]'s
//! mean): those set how long the frame records, and the light lists leave
//! the processors to the jobs of the title's update, which run beside them.
//! For runs with `side` off.

use std::collections::BTreeMap;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};

use windows_sys::Win32::System::Threading::{
    GetCurrentThread, GetCurrentThreadId, GetThreadPriority, SetThreadPriority, THREAD_PRIORITY_HIGHEST,
    THREAD_PRIORITY_TIME_CRITICAL,
};

use crate::itemorder::HEAVY_US;
use crate::sixty::{CUT_BOOST, CUT_HEAVY, CUT_WEIGH, cut, cut_asked};
use crate::threadset::Held;

/// The functions (offsets in the title's image) whose items the frame waits
/// for: lighting's, and the ray-tracing instances' (`FUN_14093cd10`, which
/// also makes the structures).
const LIGHTING: u32 = 0x015b_4aa0;
const INSTANCES: u32 = 0x0093_cd10;

/// Which of the two an item of the list `key` is.
pub(crate) fn critical(key: u64) -> Option<usize> {
    match key as u32 {
        _ if key == 0 => None,
        LIGHTING => Some(0),
        INSTANCES => Some(1),
        _ => None,
    }
}

/// Items marked at once: as many as `long` has, so a companion gets no more
/// lists than before.
const SLOTS: usize = 8;
/// The least an item takes of its thread's processor (us) to be marked:
/// `long`'s 8 ms of wall less what such items stand (15 %).
const LEAST_US: u32 = 6_000;
/// Under this it is let go again: well below, for the weight of one queued
/// goes with the noise of what is left of it.
const KEEPS_US: u32 = LEAST_US - LEAST_US / 4;
/// Runs not queued before an item can be marked: its first ones, while the
/// scene loads, say little.
const KNOWN: u32 = 4;
/// Runs queued whose mean is what queuing leaves of an item.
const FIRST: u32 = 8;
/// Added to both sides of the scale, so an item left with next to nothing is
/// not weighed by the noise of that.
const FLOOR_US: u32 = 1_000;
/// Runs queued after which an item is weighed whole again (one run of it on
/// its own thread): minutes.
const AGAIN: u32 = 4_096;
/// Items (of all threads) a mark holds for without its item running, and an
/// item that queuing takes nothing off is left alone for.
const LONG_FOR: u64 = 16_384;
const IDLE_FOR: u64 = 65_536;
/// The lists whose time is kept: more than the title has.
const LISTS: usize = 512;

/// An item marked: its list's key (0: a free slot), the count of items at its
/// last run, what it took (us) whole, and queued: its runs, their first
/// [`FIRST`]' mean and the mean that leans to the last few.
#[derive(Clone, Copy)]
struct Mark {
    key: u64,
    seq: u64,
    us: u32,
    runs: u32,
    first: u32,
    left: u32,
}

/// The mean after `us`.
fn mean(old: u32, us: u32) -> u32 {
    (i64::from(old) + (i64::from(us) - i64::from(old)) / 8).max(1) as u32
}

impl Mark {
    const NONE: Mark = Mark { key: 0, seq: 0, us: 0, runs: 0, first: 0, left: 0 };

    fn holds(&self, seq: u64) -> bool {
        self.key != 0 && seq.saturating_sub(self.seq) < LONG_FOR
    }

    /// What the item would take on its own thread now.
    fn weight(&self) -> u32 {
        if self.runs < FIRST {
            return self.us;
        }
        let scaled = u64::from(self.us) * u64::from(self.left + FLOOR_US) / u64::from(self.first + FLOOR_US);
        scaled.min(u64::from(u32::MAX)) as u32
    }

    /// A run of it queued took `us`.
    fn queued(&mut self, us: u32, seq: u64) {
        self.seq = seq;
        self.runs += 1;
        if self.runs <= FIRST {
            let n = i64::from(self.runs);
            self.first = (i64::from(self.first) + (i64::from(us) - i64::from(self.first)) / n) as u32;
            self.left = self.first;
        } else {
            self.left = mean(self.left, us);
        }
    }
}

/// The marks, the lists' own times (us, a mean; runs not queued) and those
/// queuing takes nothing off (until which item).
struct Marks {
    marks: [Mark; SLOTS],
    lists: BTreeMap<u64, (u32, u32)>,
    idle: BTreeMap<u64, u64>,
    /// Since the last line: marks given, taken for a heavier item, let go as
    /// too light, as nothing came off, and to be weighed again.
    given: u64,
    taken: u64,
    light: u64,
    nothing: u64,
    again: u64,
}

impl Marks {
    const fn new() -> Marks {
        Marks {
            marks: [Mark::NONE; SLOTS],
            lists: BTreeMap::new(),
            idle: BTreeMap::new(),
            given: 0,
            taken: 0,
            light: 0,
            nothing: 0,
            again: 0,
        }
    }

    fn marked(&self, key: u64, seq: u64) -> bool {
        self.marks.iter().any(|m| m.key == key && m.holds(seq))
    }

    /// The item of the list `key` took `us` of its thread's processor, with
    /// its list calls `queued` or not.
    fn ran(&mut self, key: u64, us: u32, queued: bool, seq: u64) {
        let there = self.marks.iter().position(|m| m.key == key);
        if queued {
            // (Not there: its slot went to a heavier one while it ran.)
            let Some(i) = there else { return };
            let m = &mut self.marks[i];
            m.queued(us, seq);
            if m.runs == FIRST && m.first > m.us - m.us / 8 {
                self.idle.insert(key, seq + IDLE_FOR);
                self.nothing += 1;
            } else if m.weight() < KEEPS_US {
                self.light += 1;
            } else if m.runs >= AGAIN {
                self.again += 1;
            } else {
                return;
            }
            *m = Mark::NONE;
            return;
        }
        // (A mark that no longer held, or came with another item of the list.)
        if let Some(i) = there {
            self.marks[i] = Mark::NONE;
        }
        if self.lists.len() >= LISTS && !self.lists.contains_key(&key) {
            return;
        }
        let own = self.lists.entry(key).or_insert((us, 0));
        *own = (mean(own.0, us), own.1.saturating_add(1));
        let us = us.min(own.0);
        if us < LEAST_US || own.1 < KNOWN {
            return;
        }
        if let Some(&until) = self.idle.get(&key) {
            if seq < until {
                return;
            }
            self.idle.remove(&key);
        }
        let free = self.marks.iter().position(|m| !m.holds(seq));
        let i = match free {
            Some(i) => i,
            None => {
                let Some((i, least)) = self.marks.iter().map(Mark::weight).enumerate().min_by_key(|m| m.1) else { return };
                if us <= least.saturating_add(least / 8) {
                    return;
                }
                self.taken += 1;
                i
            }
        };
        self.given += 1;
        self.marks[i] = Mark { key, seq, us, ..Mark::NONE };
    }
}

static MARKS: Mutex<Marks> = Mutex::new(Marks::new());

fn marks() -> std::sync::MutexGuard<'static, Marks> {
    MARKS.lock().unwrap_or_else(|e| e.into_inner())
}

/// Whether the item of the list `key`, the `seq`-th begun, is queued.
pub(crate) fn marked(key: u64, seq: u64) -> bool {
    marks().marked(key, seq)
}

/// That item took `us` of its thread's processor.
pub(crate) fn ran(key: u64, us: u64, queued: bool, seq: u64) {
    marks().ran(key, us.min(1_000_000) as u32, queued, seq);
}

/// The marked lists' keys, for the `defer:` line.
pub(crate) fn keys(seq: u64) -> Vec<u64> {
    marks().marks.iter().filter(|m| m.holds(seq)).map(|m| m.key).collect()
}

/// Since the last line, with either way to mark: the items of lighting and of
/// the instances, those of them queued, and what their threads took (us).
static RUNS: [AtomicU64; 2] = [const { AtomicU64::new(0) }; 2];
static QUEUED: [AtomicU64; 2] = [const { AtomicU64::new(0) }; 2];
static WALL: [AtomicU64; 2] = [const { AtomicU64::new(0) }; 2];
static OWN: [AtomicU64; 2] = [const { AtomicU64::new(0) }; 2];
/// Items run raised, and priorities the host refused.
static RAISED: AtomicU64 = AtomicU64::new(0);
static REFUSED: AtomicU64 = AtomicU64::new(0);

/// An item of the list `key` is done (counted for the lines).
pub(crate) fn note(key: u64, queued: bool, wall: u64, own: u64) {
    if let Some(i) = critical(key) {
        RUNS[i].fetch_add(1, Relaxed);
        QUEUED[i].fetch_add(u64::from(queued), Relaxed);
        WALL[i].fetch_add(wall, Relaxed);
        OWN[i].fetch_add(own, Relaxed);
    }
}

/// This thread stands over the others until this goes.
pub(crate) struct Above {
    /// Its priority before, and its own while `side` has it raised.
    before: i32,
    own: Option<i32>,
}

/// C4CARD: items [`CUT_HEAVY`] raised its thread for.
static HEAVY: AtomicU64 = AtomicU64::new(0);

/// The priority an item runs at if one is asked for it: `critical` by [`CUT_BOOST`], one that takes `us` by [`CUT_HEAVY`].
fn asked(critical: bool, us: u32, boost: bool, heavy: bool) -> Option<i32> {
    if critical && boost {
        Some(THREAD_PRIORITY_TIME_CRITICAL)
    } else if heavy && us >= HEAVY_US {
        Some(THREAD_PRIORITY_HIGHEST)
    } else {
        None
    }
}

/// With [`CUT_BOOST`], this thread raised for the item of the list `key`, if
/// the frame waits for that one; with [`CUT_HEAVY`], if it is a heavy one.
pub(crate) fn above(key: u64) -> Option<Above> {
    let (boost, heavy) = (cut(CUT_BOOST), cut(CUT_HEAVY));
    if key == 0 || !(boost || heavy) {
        return None;
    }
    let to = asked(critical(key).is_some(), if heavy { crate::itemorder::weight(key) } else { 0 }, boost, heavy)?;
    // SAFETY: no arguments.
    let this = unsafe { GetCurrentThreadId() };
    crate::threadset::with_own(this, |own| {
        // SAFETY: this thread's pseudo handle.
        let before = unsafe { GetThreadPriority(GetCurrentThread()) };
        // (An error's answer is over it too.)
        if before >= to {
            return None;
        }
        // SAFETY: as above.
        if unsafe { SetThreadPriority(GetCurrentThread(), to) } == 0 {
            REFUSED.fetch_add(1, Relaxed);
            return None;
        }
        let raised = if to == THREAD_PRIORITY_HIGHEST { &HEAVY } else { &RAISED };
        raised.fetch_add(1, Relaxed);
        Some(Above { before, own })
    })
}

/// Where a thread goes back to: highest while `side` holds it raised `now`;
/// if it held it when the item began and no longer does, its own.
fn back_to(now: Option<i32>, own: Option<i32>, before: i32) -> i32 {
    match (now, own) {
        (Some(_), _) => THREAD_PRIORITY_HIGHEST,
        (None, Some(own)) => own,
        (None, None) => before,
    }
}

impl Drop for Above {
    fn drop(&mut self) {
        // SAFETY: no arguments.
        let this = unsafe { GetCurrentThreadId() };
        let held = crate::threadset::with_own(this, |now| {
            // SAFETY: this thread's pseudo handle.
            if unsafe { SetThreadPriority(GetCurrentThread(), back_to(now, self.own, self.before)) } == 0 {
                REFUSED.fetch_add(1, Relaxed);
            }
            now.is_some()
        });
        // (`side` came on meanwhile and passed over a thread that stood higher.)
        if !held && self.before < THREAD_PRIORITY_HIGHEST && cut(crate::sixty::CUT_SIDE) {
            crate::threadset::switched();
        }
    }
}

/// The cuts are known, before the title runs: the lines are written every 5 s
/// from now on, and the clock of the items' times begins.
pub(crate) fn placed() {
    crate::itemorder::us_of(0);
    if cut_asked(CUT_WEIGH) {
        crate::threadset::each_step(weigh_line);
    }
    if cut_asked(CUT_WEIGH | CUT_BOOST) {
        crate::threadset::each_step(critical_line);
    }
    if cut_asked(CUT_HEAVY) {
        crate::threadset::each_step(heavy_line);
    }
}

fn weigh_line() {
    static HELD: Held = Held::new();
    let on = HELD.over(CUT_WEIGH);
    let seq = crate::sixty::items_begun();
    let mut m = marks();
    let mut held: Vec<Mark> = m.marks.iter().filter(|m| m.holds(seq)).copied().collect();
    held.sort_by_key(|m| std::cmp::Reverse(m.weight()));
    let names: Vec<String> = held
        .iter()
        .map(|m| {
            format!(
                "{}:{:.1}ms>{:.1}",
                crate::sixty::word_name(m.key),
                f64::from(m.weight()) / 1e3,
                f64::from(m.left) / 1e3
            )
        })
        .collect();
    let [given, taken, light, nothing, again] = {
        let m = &mut *m;
        [&mut m.given, &mut m.taken, &mut m.light, &mut m.nothing, &mut m.again].map(std::mem::take)
    };
    let lists = m.lists.len();
    drop(m); // (Every item asks for it: not while the line is written.)
    tracing::info!(
        target: "larp_gpu::dropit",
        "c3bv weigh: cut={on} marks={} given={given} taken={taken} light={light} nothing_off={nothing} again={again} \
         lists={lists} marked={}",
        held.len(),
        if names.is_empty() { "-".to_owned() } else { names.join(",") },
    );
}

fn heavy_line() {
    static HELD: Held = Held::new();
    let on = HELD.over(CUT_HEAVY);
    tracing::info!(
        target: "larp_gpu::dropit",
        "c4card heavy: cut={on} raised={} refused={}",
        HEAVY.swap(0, Relaxed),
        REFUSED.swap(0, Relaxed),
    );
}

fn critical_line() {
    static HELD: Held = Held::new();
    let on = HELD.over(CUT_BOOST);
    let of = |i: usize, name: &str| {
        let runs = RUNS[i].swap(0, Relaxed);
        let ms = |a: &AtomicU64| a.swap(0, Relaxed) as f64 / 1e3 / runs.max(1) as f64;
        let queued = QUEUED[i].swap(0, Relaxed);
        format!("{name}={runs} {name}_queued={queued} {name}_wall={:.2} {name}_own={:.2}", ms(&WALL[i]), ms(&OWN[i]))
    };
    let (lighting, instances) = (of(0, "lighting"), of(1, "instances"));
    tracing::info!(
        target: "larp_gpu::dropit",
        "c3bv boost: cut={on} raised={} refused={} | {lighting} | {instances} (ms an item)",
        RAISED.swap(0, Relaxed),
        REFUSED.swap(0, Relaxed),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A key like `crate::sixty::item_word`'s.
    fn key(function: u32) -> u64 {
        u64::from(function) | 1 << 63
    }

    /// `frames` frames of the items `(key, whole us, us left when queued)`;
    /// how often each was queued.
    fn play(marks: &mut Marks, seq: &mut u64, items: &[(u64, u32, u32)], frames: usize) -> Vec<usize> {
        let mut queued = vec![0; items.len()];
        for _ in 0..frames {
            let begun: Vec<(u64, bool)> = items
                .iter()
                .map(|i| {
                    *seq += 1;
                    (*seq, marks.marked(i.0, *seq))
                })
                .collect();
            for (n, (item, (_, q))) in items.iter().zip(begun).enumerate() {
                queued[n] += usize::from(q);
                marks.ran(item.0, if q { item.2 } else { item.1 }, q, *seq);
            }
        }
        queued
    }

    #[test]
    fn c4card_heavy_raises_what_weighs_and_boost_goes_over_it() {
        let highest = Some(THREAD_PRIORITY_HIGHEST);
        assert_eq!(asked(false, HEAVY_US, false, true), highest);
        assert_eq!(asked(false, HEAVY_US - 1, false, true), None);
        assert_eq!(asked(true, HEAVY_US, false, true), highest);
        assert_eq!(asked(true, 0, true, true), Some(THREAD_PRIORITY_TIME_CRITICAL));
        assert_eq!(asked(false, HEAVY_US, true, false), None);
    }

    #[test]
    fn the_heaviest_items_keep_their_marks_however_many_are_long() {
        let mut m = Marks::new();
        let mut seq = 0;
        // Lighting first, then 22 lists over the limit, each heavier than the one before, and light ones.
        let mut items = vec![(key(LIGHTING), 24_000, 9_000)];
        items.extend((0..22).map(|i| (key(0x1000 + i), 6_500 + 500 * i, 3_000)));
        items.extend((0..30).map(|i| (key(0x2000 + i), 1_000, 1_000)));
        play(&mut m, &mut seq, &items, 40);
        let queued = play(&mut m, &mut seq, &items, 1_000);
        assert_eq!(queued[0], 1_000, "lighting");
        // The seven heaviest of the others, and none else (once settled).
        assert!(queued[16..23].iter().all(|&q| q == 1_000), "{queued:?}");
        assert!(queued[1..16].iter().chain(&queued[23..]).all(|&q| q == 0), "{queued:?}");
    }

    #[test]
    fn an_item_that_only_waits_or_ran_long_once_takes_no_mark() {
        let mut m = Marks::new();
        let mut seq = 0;
        // Its processor time is what is told: 0.1 ms.
        assert_eq!(play(&mut m, &mut seq, &[(key(1), 100, 100)], 100), [0]);
        // Long in its first runs only: known after four, by then under the limit by its last.
        for us in [300_000, 80_000, 9_000, 2_000, 2_000] {
            seq += 1;
            assert!(!m.marked(key(2), seq));
            m.ran(key(2), us, false, seq);
        }
        assert!(m.marks.iter().all(|m| m.key == 0));
    }

    #[test]
    fn a_mark_whose_queuing_takes_nothing_off_is_given_up_for_a_while() {
        let mut m = Marks::new();
        let mut seq = 0;
        let items = [(key(INSTANCES), 25_000, 24_500), (key(LIGHTING), 24_000, 10_000)];
        let queued = play(&mut m, &mut seq, &items, 200);
        assert_eq!(queued[0], FIRST as usize);
        assert!(queued[1] >= 195, "{queued:?}");
        assert_eq!((m.nothing, m.idle.len()), (1, 1));
        // And tried again once that time is over.
        seq += IDLE_FOR;
        assert!(play(&mut m, &mut seq, &items, 20)[0] > 0);
    }

    #[test]
    fn a_queued_item_is_weighed_by_what_is_left_of_it() {
        let mut m = Marks::new();
        let mut seq = 0;
        play(&mut m, &mut seq, &[(key(7), 20_000, 8_000)], 40);
        let weight = |m: &Marks| m.marks.iter().find(|x| x.key == key(7)).map_or(0, Mark::weight);
        assert_eq!(weight(&m), 20_000);
        // Half of it left: about half as heavy; next to nothing: let go, then weighed whole.
        play(&mut m, &mut seq, &[(key(7), 10_000, 3_500)], 80);
        assert!((9_500..10_600).contains(&weight(&m)), "{}", weight(&m));
        play(&mut m, &mut seq, &[(key(7), 2_000, 500)], 80);
        assert_eq!(weight(&m), 0);
        assert!(!m.marked(key(7), seq + 1));
    }

    #[test]
    fn a_mark_lapses_without_its_item_and_is_weighed_again_in_time() {
        let mut m = Marks::new();
        let mut seq = 0;
        play(&mut m, &mut seq, &[(key(7), 20_000, 8_000)], 10);
        assert!(m.marked(key(7), seq + 1) && !m.marked(key(7), seq + LONG_FOR));
        let runs = AGAIN as usize + 100;
        let queued = play(&mut m, &mut seq, &[(key(7), 20_000, 8_000)], runs);
        assert_eq!((queued[0], m.again), (runs - 1, 1));
    }

    #[test]
    fn a_raised_thread_goes_back_to_where_the_record_side_has_it() {
        assert_eq!(back_to(Some(0), Some(0), THREAD_PRIORITY_HIGHEST), THREAD_PRIORITY_HIGHEST);
        assert_eq!(back_to(Some(-1), None, -1), THREAD_PRIORITY_HIGHEST);
        // `side` went off while the item ran.
        assert_eq!(back_to(None, Some(-1), THREAD_PRIORITY_HIGHEST), -1);
        assert_eq!(back_to(None, None, 1), 1);
        assert_eq!((critical(0), critical(key(LIGHTING)), critical(key(INSTANCES)), critical(key(5))), (None, Some(0), Some(1), None));
    }
}
