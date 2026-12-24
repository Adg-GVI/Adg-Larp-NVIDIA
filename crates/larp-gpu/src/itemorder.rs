//! CGBJ C3DROPIT: which of the title's recording items go first (the cut
//! `order`, [`crate::sixty::CUT_ORDER`]): the heaviest of those that wait on
//! nothing. From DropItLikeItsHot's `LARP_SUBRENDER_LPT`
//! (github.com/RicerBoy/DropItLikeItsHot, `apps/larp/src/subrender/lpt.rs`),
//! after LarpCeption (github.com/larpalpatin/LarpCeption, commits c884a22 and
//! 5794626), GPL-3.0-or-later; without the raised priority of its lighting
//! phase. `docs/topics/dropit-ports.md`.
//!
//! Where theirs has a table of processor times measured once, the weights
//! here are this run's own: each draw list's processor time on its recording
//! thread ([`Watch`], from `crate::sixty::rec_item`), so a list whose calls a
//! companion translates (the cut `long`) weighs what is left of it, and the
//! scene's own heavy lists come first. The title's side (its ring, the
//! workers' wakes) is `apps/larp` `subrender/order.rs`.
//!
//! The counter an item's first word names is signalled by a job of the
//! title's (`FUN_1425d8000`, through `FUN_1400317f0`), not by another item,
//! and for all that wait at once ([`SIGNALLED`]): the draw lists of one
//! object share it, some 18 of them (`FUN_140137470`).
//!
//! An item's first word does not say all it waits for: [`WAITER`] waits
//! inside its own body for such jobs, and at the front it would hold a
//! recording thread until they are done. Such an item keeps its
//! place: that one by its function, any other for [`STAYS`] of its runs
//! after one in which its body waited [`WAITED_US`] ([`Waits::Inside`]).
//!
//! CGBJ C3READY: the cut `ready` ([`crate::sixty::CUT_READY`]) chooses again
//! each time a thread comes for an item ([`pop`]): one that still waits is
//! passed over for the heaviest that does not. From LarpCeption's
//! `lpt_worker_lock_and_pick` (`LARP_LPT_DYNAMIC_POP`, commit a521335,
//! GPL-3.0-or-later), whose rule that two threads always take the ring's own
//! next item is kept: theirs froze without it, every thread in an item whose
//! body waited for what one nobody had taken would give.

use std::cell::Cell;
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicUsize, Ordering::Relaxed};
use std::sync::{Mutex, OnceLock};
use std::time::Instant;

use crate::sixty::{CUT_ORDER, CUT_READY};
use crate::threadset::Held;

/// How many items go to the front, of [`LEAST_US`] or more: four of the
/// eight threads, as the reference has it (the other four begin the ring's
/// own order, and with it the chains of items that wait on one another).
const FRONT: usize = 4;
/// An item lighter than this keeps its place.
const LEAST_US: u32 = 1_500;
/// The function (its offset in the image) whose items wait in their body:
/// `FUN_140527b80` (slot 90), a loop that takes the counter of each
/// registered object, each signalled by that object's job as the first
/// words' are, while its own first word is null. The only one of the 54 item
/// functions the runs' logs name that calls a semaphore's wait itself; the
/// waits the others reach are the title's locks, its command memory
/// ([`SPARE_LEAST`]), or not traced (slot 30, title+0xfdaad0: once in c3dropit4).
const WAITER: u32 = 0x0052_7B80;
/// An item whose body waited this long (us) in one run keeps its place for
/// its next [`STAYS`] runs: one found waiting is tried at the front again
/// then, and a lock held too long once does not cost a heavy list for good.
const WAITED_US: u64 = 500;
const STAYS: u32 = 512;

/// The title's wakes are ours to hold ([`placed`]); the weights are kept.
static PLACED: AtomicBool = AtomicBool::new(false);

/// The title's calls are replaced (before it runs): the items' times are
/// kept from now on, and the line is written every 5 s.
pub fn placed() {
    PLACED.store(true, Relaxed);
    START.get_or_init(|| (Instant::now(), tsc()));
    crate::threadset::each_step(line);
}

/// When the calls were replaced, and the time stamp counter then.
static START: OnceLock<(Instant, u64)> = OnceLock::new();

/// The time stamp counter.
pub fn tsc() -> u64 {
    // SAFETY: plain read of the time stamp counter.
    unsafe { core::arch::x86_64::_rdtsc() }
}

/// A thread's `cycles` (they count as the time stamp counter does) in us, by
/// that counter's rate since [`START`] (`LARP_SIXTY`'s own rate is there only
/// with its report on). 0 before the rate is known; the first call begins the counting.
pub(crate) fn us_of(cycles: u64) -> u64 {
    let &(at, then) = START.get_or_init(|| (Instant::now(), tsc()));
    let ticks = tsc().saturating_sub(then);
    if ticks == 0 { 0 } else { (cycles as f64 * at.elapsed().as_secs_f64() * 1e6 / ticks as f64) as u64 }
}

thread_local! {
    /// What the body of the item this thread runs has waited so far (us);
    /// none outside an item.
    static INSIDE: Cell<Option<u64>> = const { Cell::new(None) };
    /// [`pop`] gave this thread an item it has not begun yet.
    static GIVEN: Cell<bool> = const { Cell::new(false) };
}

/// Since the last line: what items waited for the command memory they share
/// (us; the waits of [`LOOKED_US`] or more), and the items begun of those
/// [`pop`] gave.
static MEMORY: AtomicU64 = AtomicU64::new(0);
static BEGAN: AtomicU64 = AtomicU64::new(0);
/// A wait this long (us) is worth a look at who made it.
const LOOKED_US: u64 = 100;

/// A blocking wait of the title's (`crate::sixty::title_wait`): in an item
/// being watched its time is the body's own waiting, but for command memory:
/// that is the item's place, not its list ([`SPARE_LEAST`]).
#[inline]
pub(crate) fn inside<R>(wait: impl FnOnce() -> R) -> R {
    if INSIDE.try_with(Cell::get).ok().flatten().is_none() {
        return wait();
    }
    let began = Instant::now();
    let result = wait();
    let us = began.elapsed().as_micros() as u64;
    if us >= LOOKED_US && crate::sixty::waits_for_memory() {
        MEMORY.fetch_add(us, Relaxed);
    } else {
        INSIDE.with(|i| i.set(i.get().map(|before| before + us)));
    }
    result
}

/// An item under way on this thread: its processor time and its body's waits.
/// (The wait for the counter its first word names is over before it begins.)
pub(crate) struct Watch {
    cycles: u64,
    outer: Option<u64>,
}

impl Watch {
    /// None while the calls are not replaced or both cuts are off.
    pub(crate) fn begin() -> Option<Watch> {
        if GIVEN.replace(false) {
            BEGAN.fetch_add(1, Relaxed);
        }
        (PLACED.load(Relaxed) && crate::sixty::cut(CUT_ORDER | CUT_READY)).then(Watch::start)
    }

    fn start() -> Watch {
        let outer = INSIDE.replace(Some(0));
        Watch { cycles: crate::sixty::thread_cycles(), outer }
    }

    /// The item of the draw list `key` is done.
    pub(crate) fn end(self, key: u64) {
        let cycles = crate::sixty::thread_cycles().saturating_sub(self.cycles);
        let waited = INSIDE.replace(self.outer).unwrap_or(0);
        ran(key, us_of(cycles), waited);
    }
}

/// The draw lists' keys (`crate::sixty::item_word`, 0 free), their processor
/// time (us, a mean that leans to the last few), and the runs each still
/// keeps its place for.
const KEYS: usize = 512;
static KEY: [AtomicU64; KEYS] = [const { AtomicU64::new(0) }; KEYS];
static US: [AtomicU32; KEYS] = [const { AtomicU32::new(0) }; KEYS];
static STAY: [AtomicU32; KEYS] = [const { AtomicU32::new(0) }; KEYS];
/// Places looked at from a key's own.
const PROBES: usize = 16;

fn places(key: u64) -> impl Iterator<Item = usize> {
    let first = (key.wrapping_mul(0x9E37_79B9_7F4A_7C15) >> 55) as usize;
    (0..PROBES).map(move |i| (first + i) % KEYS)
}

/// The mean after `us`.
fn mean(old: u32, us: u32) -> u32 {
    if old == 0 { us.max(1) } else { (i64::from(old) + (i64::from(us) - i64::from(old)) / 8).max(1) as u32 }
}

/// The draw list `key` took `us` of its recording thread's processor, and its
/// body waited `waited`.
fn ran(key: u64, us: u64, waited: u64) {
    if key == 0 {
        return;
    }
    let us = us.min(1_000_000) as u32;
    for i in places(key) {
        let there = match KEY[i].load(Relaxed) {
            0 => KEY[i].compare_exchange(0, key, Relaxed, Relaxed).unwrap_or_else(|k| k),
            k => k,
        };
        if there == key || there == 0 {
            US[i].store(mean(US[i].load(Relaxed), us), Relaxed);
            let stay = if waited >= WAITED_US { STAYS } else { STAY[i].load(Relaxed).saturating_sub(1) };
            STAY[i].store(stay, Relaxed);
            return;
        }
    }
}

/// The processor time (us) the draw list `key` usually takes; 0 not known.
fn weight(key: u64) -> u32 {
    places(key).find(|&i| KEY[i].load(Relaxed) == key).map_or(0, |i| US[i].load(Relaxed))
}

/// Whether the body of the draw list `key` waits for others ([`WAITER`]), or
/// waited within its last [`STAYS`] runs.
fn waits_inside(key: u64) -> bool {
    (key != 0 && key as u32 == WAITER)
        || places(key).find(|&i| KEY[i].load(Relaxed) == key).is_some_and(|i| STAY[i].load(Relaxed) > 0)
}

/// A counter at or under this is signalled: the title's job adds -2^31 to it
/// once (`FUN_1400317f0`, title+0x3183c), and each item that comes to it adds
/// 1 and goes on while it is under 0. So one item's going on takes nothing
/// from another's. `FUN_1425d7e50` puts it back to 0 for the next frame.
const SIGNALLED: i32 = -0x4000_0000;

/// What an item waits on (the first word of its draw list: the counter it
/// takes before it runs, null for none; signalled: [`SIGNALLED`]).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Waits {
    Nothing,
    Signalled,
    Blocked,
    /// Its body waits ([`waits_inside`]), with no counter or a signalled one.
    Inside,
}

/// One item of the ring: its address there, what it waits on, its draw
/// list's key, whether that is lighting's.
#[derive(Clone, Copy)]
pub struct Item {
    pub at: usize,
    waits: Waits,
    /// The address of the counter it takes (0 none).
    counter: usize,
    key: u64,
    lighting: bool,
}

impl Item {
    pub const NONE: Item = Item { at: 0, waits: Waits::Blocked, counter: 0, key: 0, lighting: false };

    /// The ring's item at `at`; `lighting` is the offset of lighting's
    /// function in the title's image.
    ///
    /// # Safety
    /// `at` is 0 or an item of the title's ring that no thread has taken yet.
    pub unsafe fn read(at: usize, lighting: u32) -> Item {
        if at == 0 {
            return Item::NONE;
        }
        let key = crate::sixty::item_word(at);
        // SAFETY: the item's first word is its draw list, whose first word is
        // its counter or null, as the title's workers read them.
        let (waits, counter) = unsafe {
            let list = (at as *const usize).read_unaligned();
            let counter = if list == 0 { 1 } else { (list as *const usize).read_unaligned() };
            let waits = match counter {
                1 => Waits::Blocked,
                _ if counter != 0 && (counter as *const i32).read_volatile() > SIGNALLED => Waits::Blocked,
                _ if waits_inside(key) => Waits::Inside,
                0 => Waits::Nothing,
                _ => Waits::Signalled,
            };
            (waits, if counter == 1 { 0 } else { counter })
        };
        Item { at, waits, counter, key, lighting: key != 0 && key as u32 == lighting }
    }
}

/// Moves the heaviest items that wait on nothing to the front, heaviest
/// first, [`FRONT`] at most and none under [`LEAST_US`]; the rest keep their
/// order, so an item that waits still stands behind every item it stood
/// behind. Returns how many went first.
fn heaviest_first(items: &mut [Item], weight: impl Fn(u64) -> u32) -> usize {
    let most = FRONT.min(items.len());
    for k in 0..most {
        let mut best: Option<(usize, u32)> = None;
        for (j, item) in items.iter().enumerate().skip(k) {
            if item.waits == Waits::Nothing {
                let w = weight(item.key);
                if w >= LEAST_US && best.is_none_or(|b| w > b.1) {
                    best = Some((j, w));
                }
            }
        }
        let Some((j, _)) = best else { return k };
        items[k..=j].rotate_right(1);
    }
    most
}

/// CGBJ C3LMB (the part `group` of the cut `lmb`): of the items that take one
/// counter the heaviest, of [`HEAVY_US`] or more, takes the place of the first of
/// them, and those between move one of their own places back; the others
/// stay. All of them may run once a job of the title's has signalled the
/// counter ([`SIGNALLED`]), and the main view's 17 (`FUN_140137470`) are begun
/// in the ring's order: the one the frame waits for longest, of 31 ms, was the
/// twelfth of them and began 4 ms after the first. What it overtakes waits on
/// the same counter and has begun by the time it could be waited for, so a wait
/// in its body costs what it did before; [`waits_inside`] is not asked (one wait
/// of [`WAITED_US`] for a lock would keep it back for half a minute, and did in
/// 95 of 100 frames of run c3lmb19), only [`WAITER`] stays.
/// Returns how many went first.
fn heaviest_of_each_group(items: &mut [Item], weight: impl Fn(u64) -> u32) -> usize {
    let of = |item: &Item, counter: usize| {
        item.counter == counter && matches!(item.waits, Waits::Blocked | Waits::Signalled)
    };
    let mut moved = 0;
    for i in 0..items.len() {
        let counter = items[i].counter;
        if counter == 0 || !of(&items[i], counter) || items[..i].iter().any(|x| of(x, counter)) {
            continue;
        }
        let mut best = (i, weight(items[i].key));
        for (j, item) in items.iter().enumerate().skip(i + 1).filter(|(_, x)| of(x, counter)) {
            let w = weight(item.key);
            if w >= HEAVY_US && w > best.1 && item.key as u32 != WAITER {
                best = (j, w);
            }
        }
        let (j, _) = best;
        if j == i {
            continue;
        }
        let first = items[j];
        let mut free = j;
        for k in (i..j).rev() {
            if of(&items[k], counter) {
                items[free] = items[k];
                free = k;
            }
        }
        items[free] = first;
        moved += 1;
    }
    moved
}

/// Groups whose heaviest went first since the last line of `lmb`.
static GROUPED: AtomicU64 = AtomicU64::new(0);
pub fn grouped() -> u64 {
    GROUPED.swap(0, Relaxed)
}

/// The batches since the last line (the wakes since the start).
struct Batches {
    batches: u64,
    items: u64,
    waits: [u64; 4],
    lighting: [u64; 4],
    chosen: u64,
    /// Batches whose ring was too full to sort or not as expected, left as they were.
    left: u64,
    /// The items sent first, by draw list.
    first: BTreeMap<u64, u64>,
    /// Those left in their place because their body waits, by draw list.
    inside: BTreeMap<u64, u64>,
    /// Wakes handed on, and of them after the whole call.
    handed: u64,
    late: u64,
}

impl Batches {
    const fn new() -> Self {
        Batches {
            batches: 0,
            items: 0,
            waits: [0; 4],
            lighting: [0; 4],
            chosen: 0,
            left: 0,
            first: BTreeMap::new(),
            inside: BTreeMap::new(),
            handed: 0,
            late: 0,
        }
    }
}

static BATCHES: Mutex<Batches> = Mutex::new(Batches::new());
/// Wakes held back since the start.
static HELD_WAKES: AtomicU64 = AtomicU64::new(0);

/// A batch of `items`, in the ring's order, put in the order to take them.
pub fn order(items: &mut [Item]) {
    let chosen = heaviest_first(items, weight);
    if crate::lmbparts::on(crate::lmbparts::GROUP) {
        GROUPED.fetch_add(heaviest_of_each_group(&mut items[chosen..], weight) as u64, Relaxed);
    }
    // CGBJ C3READY: these run out of the ring's order too.
    for (i, first) in FIRST.iter().enumerate() {
        first.store(if i < chosen { items[i].at } else { 0 }, Relaxed);
    }
    let mut b = BATCHES.lock().unwrap_or_else(|e| e.into_inner());
    b.batches += 1;
    b.items += items.len() as u64;
    b.chosen += chosen as u64;
    for item in items.iter() {
        b.waits[item.waits as usize] += 1;
        if item.lighting {
            b.lighting[item.waits as usize] += 1;
        }
        if item.waits == Waits::Inside {
            *b.inside.entry(item.key).or_default() += 1;
        }
    }
    for item in &items[..chosen] {
        *b.first.entry(item.key).or_default() += 1;
    }
}

/// A batch left in the title's order, its ring too full or not as expected.
pub fn left() {
    BATCHES.lock().unwrap_or_else(|e| e.into_inner()).left += 1;
}

/// One wake is held back.
pub fn held() {
    HELD_WAKES.fetch_add(1, Relaxed);
}

/// `n` wakes handed on: once the batch is queued, or (`late`) once the
/// title's function has returned.
pub fn handed(n: u64, late: bool) {
    let mut b = BATCHES.lock().unwrap_or_else(|e| e.into_inner());
    b.handed += n;
    if late {
        b.late += n;
    }
}

fn line() {
    static HELD: Held = Held::new();
    /// Wakes held and not handed on at the last line, and all held then.
    static ASLEEP: AtomicU64 = AtomicU64::new(0);
    static ALL: AtomicU64 = AtomicU64::new(0);
    let on = HELD.over(CUT_ORDER);
    let b = {
        let mut b = BATCHES.lock().unwrap_or_else(|e| e.into_inner());
        let handed = b.handed;
        std::mem::replace(&mut *b, Batches { handed, ..Batches::new() })
    };
    // (Read after the wakes handed on: those of a batch under way are held, not lost.)
    let all = HELD_WAKES.load(Relaxed);
    let asleep = all.saturating_sub(b.handed);
    let before = ALL.swap(all, Relaxed);
    // Asleep at two lines with none held in between: those were never handed on.
    let stuck = ASLEEP.swap(asleep, Relaxed) > 0 && asleep > 0 && before == all;
    let ok = !stuck
        && all >= b.handed
        && b.waits.iter().sum::<u64>() == b.items
        && b.first.keys().all(|&key| key as u32 != WAITER);
    let names = |lists: &BTreeMap<u64, u64>| {
        let mut lists: Vec<(u64, u64)> = lists.iter().map(|(&k, &n)| (k, n)).collect();
        lists.sort_by_key(|f| std::cmp::Reverse(f.1));
        let names: Vec<String> = lists
            .iter()
            .take(8)
            .map(|&(k, n)| format!("{}:{n}x{:.1}ms", crate::sixty::word_name(k), f64::from(weight(k)) / 1e3))
            .collect();
        if names.is_empty() { "-".to_owned() } else { names.join(",") }
    };
    tracing::info!(
        target: "larp_gpu::dropit",
        "c3dropit order: on={on} batches={} items={} free={} signalled={} blocked={} inside={} first={} \
         lighting_free={} lighting_signalled={} lighting_blocked={} lighting_inside={} wakes={} late={} asleep={asleep} \
         left={} front={} waits_inside={} check={}",
        b.batches,
        b.items,
        b.waits[0],
        b.waits[1],
        b.waits[2],
        b.waits[3],
        b.chosen,
        b.lighting[0],
        b.lighting[1],
        b.lighting[2],
        b.lighting[3],
        all - before,
        b.late,
        b.left,
        names(&b.first),
        names(&b.inside),
        if ok { "ok" } else { "off" },
    );
}

// CGBJ C3READY: the choice made again each time a thread comes for an item.

/// The threads that always take the ring's own next item, so that each item
/// is begun in the end, whatever the others stand in. No item is known to
/// wait for another (the first words' counters are jobs'), but an item's body
/// may, unseen: the title queues a list behind those it needs.
const IN_ORDER: usize = 2;
/// An item that waits on nothing goes before the next one, if that could run
/// too, only when it takes this long and longer (the reference's 3 ms).
const HEAVY_US: u32 = 3_000;
/// Nothing goes out of order with less than this left of the command memory
/// all items share. An item has segments of its own by how many unfinished
/// ones are before it, none from the seventh on (`FUN_1455cc030`,
/// `FUN_1407d1550`: with the title's 216 pages 42, 32, 25, 19, 15, 13, 11, 9 for
/// eight threads); past those it takes from the 46 all share (more of both with
/// `larp_hle::bvpatch`'s ring), waits while there are none (title+0x49b0),
/// and gives them back only once every item before it is submitted. So what
/// runs far ahead must leave some to the items the others wait for.
const SPARE_LEAST: usize = 4;

/// The threads now in an item they took out of the ring's order.
static OUT: AtomicUsize = AtomicUsize::new(0);
/// The items [`order`] sent to the front that no thread has taken yet.
static FIRST: [AtomicUsize; FRONT] = [const { AtomicUsize::new(0) }; FRONT];
/// The most threads out of order there may be, as the last [`pop`] had it.
static MOST: AtomicUsize = AtomicUsize::new(0);
/// More threads than take items: two of their counts may differ by it.
const THREADS: u64 = 16;

thread_local! {
    /// This thread's item was taken out of the ring's order.
    static THIS_OUT: Cell<bool> = const { Cell::new(false) };
}

/// The least command memory left at a look since the last line.
static SPARE: AtomicU64 = AtomicU64::new(u64::MAX);

/// Since the last line: items taken; one that waits passed over; a heavier
/// one taken before the next; the next one taken though it waits, as nothing
/// else can run, and as [`IN_ORDER`] has it; of those out of order the ones
/// never weighed yet; the most threads out of order; the looks' ticks;
/// the looks that found too little command memory left ([`SPARE_LEAST`]).
static POPS: [AtomicU64; 9] = [const { AtomicU64::new(0) }; 9];
const TAKEN: usize = 0;
const PASSED: usize = 1;
const HEAVIER: usize = 2;
const NOTHING: usize = 3;
const KEPT: usize = 4;
const LIGHT: usize = 5;
const MOST_OUT: usize = 6;
const TICKS: usize = 7;
const SHORT: usize = 8;
/// Items taken out of order by draw list, at [`KEY`]'s places.
static PICKED: [AtomicU32; KEYS] = [const { AtomicU32::new(0) }; KEYS];

/// The item to take next: 0 the ring's own. Out of its order only with `room`.
fn choose(items: &[Item], room: bool, weight: impl Fn(u64) -> u32) -> usize {
    let can_run = |item: &Item| matches!(item.waits, Waits::Nothing | Waits::Signalled);
    let Some(next) = items.first().filter(|_| room) else { return 0 };
    let mut best: Option<(usize, u32)> = None;
    for (j, item) in items.iter().enumerate().skip(1).filter(|(_, i)| can_run(i)) {
        let w = weight(item.key);
        if best.is_none_or(|b| w > b.1) {
            best = Some((j, w));
        }
    }
    match best {
        Some((j, _)) if !can_run(next) => j,
        Some((j, w)) if w >= HEAVY_US && w > weight(next.key) => j,
        _ => 0,
    }
}

/// A recording thread comes for its next item: what it took out of the
/// ring's order, if it did, is done. Before anything else, with or without
/// the cut.
pub fn back() {
    if THIS_OUT.replace(false) {
        OUT.fetch_sub(1, Relaxed);
    }
}

/// The calling thread takes one of `items`, what is left of the batch on the
/// ring in its order (not empty); under the ring's lock. The one to take is
/// moved to the front and the rest keep their order; returns how many of the
/// first places changed. `threads`: the recording threads there are; `spare`:
/// the segments of command memory no item has ([`SPARE_LEAST`]); `began`:
/// [`tsc`] before the ring was read.
pub fn pop(items: &mut [Item], threads: usize, spare: usize, began: u64) -> usize {
    let most = threads.saturating_sub(IN_ORDER);
    let first = |at: usize| FIRST.iter().find(|f| f.load(Relaxed) == at);
    // (Those sent to the front count until they are taken: at most `most` with them.)
    let to_come = FIRST.iter().filter(|f| f.load(Relaxed) != 0).count();
    MOST.store(most, Relaxed);
    SPARE.fetch_min(spare as u64, Relaxed);
    let room = OUT.load(Relaxed) + to_come < most && spare >= SPARE_LEAST;
    let j = choose(items, room, weight);
    let waited = !matches!(items[0].waits, Waits::Nothing | Waits::Signalled);
    items[..=j].rotate_right(1);
    let item = items[0];
    let fronted = first(item.at);
    if let Some(f) = fronted {
        f.store(0, Relaxed);
    }
    if j > 0 || fronted.is_some() {
        THIS_OUT.set(true);
        let out = OUT.fetch_add(1, Relaxed) + 1;
        POPS[MOST_OUT].fetch_max(out as u64, Relaxed);
    }
    let add = |i: usize, n: u64| POPS[i].fetch_add(n, Relaxed);
    add(TAKEN, 1);
    GIVEN.set(true);
    match (j > 0, waited) {
        (true, true) => add(PASSED, 1),
        (true, false) => add(HEAVIER, 1),
        (false, true) if room => add(NOTHING, 1),
        (false, true) => add(KEPT, 1),
        (false, false) => 0,
    };
    if j > 0 && weight(item.key) == 0 {
        add(LIGHT, 1);
    }
    if spare < SPARE_LEAST {
        add(SHORT, 1);
    }
    if j > 0
        && let Some(i) = places(item.key).find(|&i| KEY[i].load(Relaxed) == item.key)
    {
        PICKED[i].fetch_add(1, Relaxed);
    }
    add(TICKS, tsc().saturating_sub(began));
    if j > 0 { j + 1 } else { 0 }
}

// CGBJ C3FREEZE: the earliest item is always begun, whatever the order.

/// The item each recording thread is in (its address in the title's array,
/// which is in the phase list's order), 0 none; by [`SEAT`].
static IN: [AtomicUsize; THREADS as usize] = [const { AtomicUsize::new(0) }; THREADS as usize];
static SEATS: AtomicUsize = AtomicUsize::new(0);

thread_local! {
    /// This thread's place in [`IN`].
    static SEAT: usize = SEATS.fetch_add(1, Relaxed);
}

/// Since the last line: items taken; the earliest taken in place of the
/// ring's next; the most threads in items later than one not begun.
static EARLIEST: [AtomicU64; 3] = [const { AtomicU64::new(0) }; 3];
/// The recording threads there were at the last look.
static RECORDERS: AtomicUsize = AtomicUsize::new(0);

/// Where on `ring` (what is left of the batch, not empty) the earliest item
/// is, if the calling thread must take it: every other of the `threads` is in
/// a later one (`within`: the items the others are in).
///
/// The title submits its items in the phase list's order, and what an item
/// took of the command memory all share comes back only once it is submitted
/// ([`SPARE_LEAST`]). In the title's own order the earliest item not
/// submitted is always begun. Out of it all threads can stand in later items,
/// each waiting for memory, while the one whose end would free some is on the
/// ring: nightwin1 froze so (eight threads at title+0x4a19, the wait of an item
/// whose turn it is not, the render thread at title+0x43c3d5d for the one
/// whose turn it is). One thread left for the earliest is enough: were all in
/// items later than one not begun, the last of them to come would have been
/// given that one here, as what was not begun then was no later.
fn must_begin(ring: &[usize], within: impl Iterator<Item = usize>, threads: usize) -> Option<usize> {
    let (j, &earliest) = ring.iter().enumerate().min_by_key(|r| r.1)?;
    let later = within.filter(|&at| at > earliest).count();
    (later + 1 >= threads).then_some(j)
}

/// The calling thread comes for its next item; under the ring's lock. `ring`:
/// the addresses of what is left of the batch, in the ring's order (empty: it
/// takes the null that ends its batch). When it must take the earliest
/// ([`must_begin`]) that is moved to the front; returns whether it must, so
/// that nothing else is chosen, and how many of the first places changed.
pub fn earliest_first(ring: &mut [usize], threads: usize) -> (bool, usize) {
    let seat = SEAT.with(|&s| s);
    let within = IN.iter().enumerate().filter(|(i, _)| *i != seat).map(|(_, at)| at.load(Relaxed));
    // (A thread without a seat is not seen by the others: always the earliest.)
    let threads = if seat < IN.len() { threads } else { 0 };
    let Some(j) = must_begin(ring, within, threads) else { return (false, 0) };
    ring[..=j].rotate_right(1);
    if let Some(f) = FIRST.iter().find(|f| f.load(Relaxed) == ring[0]) {
        f.store(0, Relaxed);
    }
    if j > 0 {
        EARLIEST[1].fetch_add(1, Relaxed);
    }
    (true, if j > 0 { j + 1 } else { 0 })
}

/// The calling thread takes the first of `ring` (as [`earliest_first`] and
/// [`pop`] left it), or nothing; under the ring's lock.
pub fn takes(ring: &[usize], threads: usize) {
    if let Some(at) = IN.get(SEAT.with(|&s| s)) {
        at.store(ring.first().copied().unwrap_or(0), Relaxed);
    }
    RECORDERS.store(threads, Relaxed);
    if ring.is_empty() {
        return;
    }
    EARLIEST[0].fetch_add(1, Relaxed);
    if let Some(&earliest) = ring[1..].iter().min() {
        let later = IN.iter().filter(|at| at.load(Relaxed) > earliest).count();
        EARLIEST[2].fetch_max(later as u64, Relaxed);
    }
}

/// The recording threads' call is replaced (before the title runs): the
/// line is written every 5 s. With [`placed`].
pub fn earliest_placed() {
    crate::threadset::each_step(earliest_line);
}

fn earliest_line() {
    static HELD: Held = Held::new();
    let on = HELD.over(CUT_ORDER);
    let [taken, kept, most] = std::array::from_fn(|i| EARLIEST[i].swap(0, Relaxed));
    let threads = RECORDERS.load(Relaxed);
    // All of them in items later than one not begun is what must never be.
    let ok = kept <= taken && (taken == 0 || (most as usize) < threads);
    tracing::info!(
        target: "larp_gpu::dropit",
        "c3dropit earliest: on={on} taken={taken} earliest_kept={kept} most_later={most} threads={threads} check={}",
        if ok { "ok" } else { "off" },
    );
}

/// The recording threads' call is replaced (before the title runs): the
/// line is written every 5 s. With [`placed`].
pub fn pop_placed() {
    crate::threadset::each_step(pop_line);
}

fn pop_line() {
    static HELD: Held = Held::new();
    static BEGUN: AtomicU64 = AtomicU64::new(0);
    let on = HELD.over(CUT_READY);
    let n: [u64; 9] = std::array::from_fn(|i| POPS[i].swap(0, Relaxed));
    let begun = crate::sixty::items_begun();
    let items = begun - BEGUN.swap(begun, Relaxed);
    let mut lists: Vec<(u32, u64)> = (0..KEYS)
        .map(|i| (PICKED[i].swap(0, Relaxed), KEY[i].load(Relaxed)))
        .filter(|p| p.0 > 0)
        .collect();
    lists.sort_by_key(|p| std::cmp::Reverse(p.0));
    let named: u64 = lists.iter().map(|p| u64::from(p.0)).sum();
    let out = n[PASSED] + n[HEAVIER];
    let began = BEGAN.swap(0, Relaxed);
    // Every item given here is begun (each thread may stand between the two), never more threads
    // out of order than leaves IN_ORDER, each choice has its list but for lists not weighed yet;
    // while it is on it gives the items and changes some, while it is off none. (The counts are
    // read up to 0.3 s before the cuts change at a line: a few per cent are the other state's.)
    let ok = n[MOST_OUT] <= MOST.load(Relaxed) as u64
        && n[TAKEN].abs_diff(began) <= THREADS
        && named <= out + THREADS
        && out <= named + n[LIGHT] + THREADS
        && (on != "1" || n[TAKEN] * 4 + 500 >= items * 3 && (out > 0 || n[TAKEN] < 500))
        && (on != "0" || n[TAKEN] * 4 <= items + 500);
    let memory = MEMORY.swap(0, Relaxed) as f64 / 1e3;
    let spare = SPARE.swap(u64::MAX, Relaxed);
    let names: Vec<String> = lists
        .iter()
        .take(10)
        .map(|&(n, key)| format!("{}:{n}x{:.1}ms", crate::sixty::word_name(key), f64::from(weight(key)) / 1e3))
        .collect();
    tracing::info!(
        target: "larp_gpu::dropit",
        "c3dropit ready: on={on} taken={} items={items} passed_over={} heavier={} nothing_ready={} in_order_waits={} \
         unweighed={} most_out={} least_spare={} short={} memory_ms={memory:.1} began={began} look_us={:.2} picked={} check={}",
        n[TAKEN],
        n[PASSED],
        n[HEAVIER],
        n[NOTHING],
        n[KEPT],
        n[LIGHT],
        n[MOST_OUT],
        if spare == u64::MAX { -1 } else { spare as i64 },
        n[SHORT],
        us_of(n[TICKS]) as f64 / n[TAKEN].max(1) as f64,
        if names.is_empty() { "-".to_owned() } else { names.join(",") },
        if ok { "ok" } else { "off" },
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(key: u64, waits: Waits) -> Item {
        Item { at: key as usize, waits, counter: 0, key, lighting: false }
    }

    #[test]
    fn lmb_the_heaviest_of_a_group_goes_first_and_the_rest_stay() {
        use Waits::*;
        let one = |key, waits, counter| Item { counter, ..item(key, waits) };
        let of = |items: &mut [Item]| (heaviest_of_each_group(items, |k| (k % 100) as u32 * 1000), keys(items));
        // The group of 0x40: 2, 5, 31, 7. The others keep their places, the group its order.
        let mut items = [
            one(1, Nothing, 0),
            one(2, Blocked, 0x40),
            one(90, Blocked, 0x80),
            one(5, Blocked, 0x40),
            one(6, Nothing, 0),
            one(31, Blocked, 0x40),
            one(7, Blocked, 0x40),
        ];
        assert_eq!(of(&mut items), (1, vec![1, 31, 90, 2, 6, 5, 7]));
        assert_eq!(of(&mut items), (0, vec![1, 31, 90, 2, 6, 5, 7]));
        // Two groups at once, one signalled already; light ones stay.
        let mut items = [one(3, Signalled, 8), one(1, Blocked, 16), one(9, Signalled, 8), one(2, Blocked, 16)];
        assert_eq!(of(&mut items), (1, vec![9, 1, 3, 2]));
        // The one that waits for the others' jobs keeps its place, one that once waited for a lock does not.
        let waiter = 1u64 << 63 | 90 << 47 | u64::from(WAITER);
        let once = 0x8000_0004_0044_4499;
        ran(once, 9_000, WAITED_US);
        for (key, first) in [(waiter, 0), (once, 1)] {
            let mut items = [one(3, Blocked, 8), one(key, Blocked, 8)];
            assert_eq!(heaviest_of_each_group(&mut items, |k| if k == key { 99_000 } else { 3_000 }), first);
        }
        assert_eq!(of(&mut []), (0, vec![]));
    }

    /// The one to take of `items` whose weight is their key in ms.
    fn next(items: &[Item], room: bool) -> u64 {
        items[choose(items, room, |k| k as u32 * 1000)].key
    }

    #[test]
    fn a_thread_passes_over_what_waits_for_the_heaviest_that_does_not() {
        use Waits::*;
        let items = [item(9, Blocked), item(1, Nothing), item(8, Blocked), item(2, Signalled), item(7, Inside)];
        // However light: the thread would only stand.
        assert_eq!(next(&items, true), 2);
        assert_eq!(next(&items, false), 9);
        assert_eq!(next(&[item(9, Inside), item(1, Nothing)], true), 1);
        // Never run yet (no weight): the first that can run.
        assert_eq!(choose(&items, true, |_| 0), 1);
        // Nothing that can run: the ring's own next.
        assert_eq!(next(&[item(5, Blocked), item(6, Inside), item(7, Blocked)], true), 5);
    }

    #[test]
    fn before_one_that_can_run_goes_only_a_heavy_one() {
        use Waits::*;
        assert_eq!(next(&[item(1, Nothing), item(2, Nothing)], true), 1);
        assert_eq!(next(&[item(1, Nothing), item(3, Nothing), item(6, Signalled)], true), 6);
        assert_eq!(next(&[item(6, Nothing), item(6, Nothing), item(5, Nothing)], true), 6);
        assert_eq!(choose(&[item(6, Nothing), item(6, Nothing)], true, |_| 6_000), 0);
        assert_eq!(choose(&[], true, |_| 0), 0);
    }

    /// Worse than the title is known to be: random batches where an item
    /// waits for earlier ones by its counter, and some in their body unseen.
    /// With [`IN_ORDER`] threads on the ring's own order every item runs,
    /// whatever is chosen.
    #[test]
    fn no_batch_stands_still() {
        let mut seed = 11u64;
        let mut rnd = |n: usize| {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (seed >> 33) as usize % n
        };
        let (mut out_of_order, mut stood_inside) = (0, 0);
        for threads in [5usize, 8] {
            for _ in 0..2_000 {
                let n = 1 + rnd(60);
                // What each waits for by its counter, and what its body waits for unseen.
                let pick = |rnd: &mut dyn FnMut(usize) -> usize, i: usize, one_in: usize| {
                    (i > 0 && rnd(one_in) == 0).then(|| rnd(i))
                };
                let counter: Vec<Option<usize>> = (0..n).map(|i| pick(&mut rnd, i, 2)).collect();
                let body: Vec<Option<usize>> = (0..n).map(|i| pick(&mut rnd, i, 2)).collect();
                let weights: Vec<u32> = (0..n).map(|_| rnd(12_000) as u32).collect();
                let mut ring: Vec<usize> = (0..n).collect();
                let mut done = vec![false; n];
                // The item each thread is in, and whether it took it out of order.
                let mut at: Vec<Option<(usize, bool)>> = vec![None; threads];
                let mut left = n;
                while left > 0 {
                    let mut moved = false;
                    for t in 0..threads {
                        if let Some((i, _)) = at[t] {
                            if counter[i].is_some_and(|w| !done[w]) || body[i].is_some_and(|w| !done[w]) {
                                stood_inside += usize::from(body[i].is_some_and(|w| !done[w]));
                                continue;
                            }
                            done[i] = true;
                            left -= 1;
                            at[t] = None;
                            moved = true;
                        }
                        if ring.is_empty() {
                            continue;
                        }
                        let items: Vec<Item> = ring
                            .iter()
                            .map(|&i| {
                                let waits = match counter[i] {
                                    None => Waits::Nothing,
                                    Some(w) if done[w] => Waits::Signalled,
                                    Some(_) => Waits::Blocked,
                                };
                                item(i as u64, waits)
                            })
                            .collect();
                        let room = at.iter().flatten().filter(|a| a.1).count() < threads - IN_ORDER;
                        let j = choose(&items, room, |k| weights[k as usize]);
                        out_of_order += usize::from(j > 0);
                        at[t] = Some((ring.remove(j), j > 0));
                        moved = true;
                    }
                    assert!(moved, "{threads} threads stand still with {left} of {n} items left");
                }
            }
        }
        assert!(out_of_order > 10_000 && stood_inside > 10_000, "{out_of_order} {stood_inside}");
    }

    /// The one taken comes to the front, the rest keep their order, and a
    /// thread counts as out of order until it is back. (The only test that
    /// takes items: the counts are the process's.)
    #[test]
    fn what_a_thread_takes_out_of_order_counts_until_it_is_back() {
        use Waits::*;
        let heavy = |i: u64| 1 << 63 | 0x7700 + i;
        (0..8).for_each(|i| ran(heavy(i), 9_000 + i, 0));
        let batch = || -> Vec<Item> {
            std::iter::once(item(3, Blocked)).chain((0..8).map(|i| item(heavy(i), Nothing))).collect()
        };
        let mut items = batch();
        // With too little command memory left nothing goes ahead.
        assert_eq!(pop(&mut batch(), 8, SPARE_LEAST - 1, tsc()), 0);
        assert_eq!(OUT.load(Relaxed), 0);
        assert_eq!(pop(&mut items, 8, SPARE_LEAST, tsc()), 9);
        assert_eq!(items[0].key, heavy(7));
        assert_eq!(keys(&items[1..]), keys(&batch()[..8]));
        assert_eq!(OUT.load(Relaxed), 1);
        // Six threads out of order at most: the other two take the ring's own next.
        let taken: Vec<u64> = std::thread::scope(|s| {
            (0..7).map(|_| s.spawn(|| {
                let mut items = batch();
                pop(&mut items, 8, 11, tsc());
                items[0].key
            }).join().unwrap()).collect()
        });
        assert_eq!(taken, [heavy(7), heavy(7), heavy(7), heavy(7), heavy(7), 3, 3]);
        assert_eq!(OUT.load(Relaxed), 6);
        back();
        back();
        assert_eq!(OUT.load(Relaxed), 5);
        // Those `order` sends to the front count too, before and after they are taken.
        OUT.store(0, Relaxed);
        let mut items = batch();
        order(&mut items);
        assert_eq!(FIRST.iter().filter(|f| f.load(Relaxed) != 0).count(), FRONT);
        assert_eq!(pop(&mut items, 8, 11, tsc()), 0);
        assert_eq!((OUT.load(Relaxed), items[0].key), (1, heavy(7)));
        assert_eq!(FIRST.iter().filter(|f| f.load(Relaxed) != 0).count(), FRONT - 1);
        back();
        FIRST.iter().for_each(|f| f.store(0, Relaxed));
    }

    /// Batches in any order whose items share the command memory as the
    /// title's do: an item takes segments one by one, waits where none is left
    /// unless its turn is there (all before it submitted), and gives them back
    /// when it is submitted. In the order as sorted some stand still for good;
    /// with [`must_begin`] none does. `threads` 1 to 8.
    #[test]
    fn no_order_keeps_the_earliest_item_from_its_memory() {
        /// Whether the batch ends; and how often the earliest went before the ring's next.
        fn run(sorted: &[usize], needs: &[usize], threads: usize, shared: usize, keep: bool) -> (bool, usize) {
            let n = needs.len();
            let mut ring = sorted.to_vec();
            let mut within: Vec<usize> = vec![0; threads];
            // How far each is, and how many of its segments are of the shared ones.
            let (mut has, mut took, mut done) = (vec![0; n + 1], vec![0; n + 1], vec![false; n + 1]);
            let (mut spare, mut turn, mut kept) = (shared, 1, 0);
            while turn <= n {
                let mut moved = false;
                for t in 0..threads {
                    let i = within[t];
                    if i == 0 {
                        if ring.is_empty() {
                            continue;
                        }
                        let others = within.iter().copied();
                        let j = if keep { must_begin(&ring, others, threads).unwrap_or(0) } else { 0 };
                        kept += usize::from(j > 0);
                        within[t] = ring.remove(j);
                    } else if has[i] == needs[i - 1] {
                        (done[i], within[t]) = (true, 0);
                    } else if spare > 0 {
                        spare -= 1;
                        took[i] += 1;
                        has[i] += 1;
                    } else if i == turn {
                        // (Those of the items before it, all submitted by now.)
                        has[i] += 1;
                    } else {
                        continue;
                    }
                    moved = true;
                }
                while turn <= n && done[turn] {
                    spare += took[turn];
                    turn += 1;
                }
                if !moved {
                    return (false, kept);
                }
            }
            (true, kept)
        }
        let mut seed = 5u64;
        let mut rnd = |n: usize| {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (seed >> 33) as usize % n
        };
        let (mut froze, mut kept) = (0, 0);
        for round in 0..4_000 {
            let (threads, n) = (1 + round % 8, 1 + rnd(78));
            // Addresses in the phase list's order, from 1; a third of them moved.
            let mut sorted: Vec<usize> = (1..=n).collect();
            let needs: Vec<usize> = (0..n).map(|_| rnd(6)).collect();
            assert!(run(&sorted, &needs, threads, 11, false).0, "the title's own order stands still");
            for _ in 0..n / 3 {
                let (from, to) = (rnd(n), rnd(n));
                let item = sorted.remove(from);
                sorted.insert(to, item);
            }
            froze += usize::from(!run(&sorted, &needs, threads, 11, false).0);
            let (ends, k) = run(&sorted, &needs, threads, 11, true);
            assert!(ends, "{threads} threads stand still over {n} items");
            kept += k;
        }
        assert!(froze > 100 && kept > 1_000, "{froze} {kept}");
    }

    #[test]
    fn the_last_thread_free_takes_the_earliest() {
        let must = |ring: &[usize], within: &[usize], threads| must_begin(ring, within.iter().copied(), threads);
        // Three of four are in later items than 2: the fourth takes it.
        assert_eq!(must(&[9, 5, 2], &[7, 8, 6, 0], 4), Some(2));
        // One of them is in an earlier one, or between items: the ring's next is as good.
        assert_eq!(must(&[9, 5, 2], &[7, 8, 1, 0], 4), None);
        assert_eq!(must(&[9, 5, 2], &[7, 8, 0, 0], 4), None);
        // It is next anyway; a thread alone; nothing left.
        assert_eq!(must(&[2, 5, 9], &[7, 8, 6, 0], 4), Some(0));
        assert_eq!(must(&[9, 5, 2], &[], 1), Some(2));
        assert_eq!(must(&[], &[7, 8, 6], 4), None);
    }

    fn keys(items: &[Item]) -> Vec<u64> {
        items.iter().map(|i| i.key).collect()
    }

    #[test]
    fn the_heaviest_free_items_go_first_and_the_rest_keep_their_order() {
        use Waits::*;
        let mut items = [
            item(3, Nothing),
            item(9, Blocked),
            item(1, Nothing),
            item(7, Nothing),
            item(8, Signalled),
            item(5, Nothing),
            item(4, Nothing),
            item(2, Nothing),
        ];
        // The weight of key k is k ms.
        assert_eq!(heaviest_first(&mut items, |k| k as u32 * 1000), 4);
        assert_eq!(keys(&items), [7, 5, 4, 3, 9, 1, 8, 2]);
    }

    #[test]
    fn light_unknown_and_waiting_items_stay() {
        use Waits::*;
        let mut items = [item(1, Nothing), item(20, Blocked), item(0, Nothing)];
        assert_eq!(heaviest_first(&mut items, |k| k as u32 * 1000), 0);
        assert_eq!(keys(&items), [1, 20, 0]);
        assert_eq!(heaviest_first(&mut [], |_| 9_000), 0);
        // Equal weights keep their order.
        let mut items = [item(1, Nothing), item(2, Nothing), item(3, Nothing)];
        assert_eq!(heaviest_first(&mut items, |_| 9_000), 3);
        assert_eq!(keys(&items), [1, 2, 3]);
    }

    /// An item that waits stands behind every item it stood behind: the
    /// ones it waits for cannot be left behind it, whatever the weights.
    #[test]
    fn nothing_a_waiting_item_stood_behind_comes_after_it() {
        let mut seed = 7u64;
        let mut next = || {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (seed >> 33) as usize
        };
        for _ in 0..500 {
            let n = next() % 40;
            let before: Vec<Item> =
                (0..n).map(|i| item(i as u64 + 1, [Waits::Nothing, Waits::Signalled, Waits::Blocked, Waits::Inside][next() % 4]))
                    .collect();
            let weights: Vec<u32> = (0..=n).map(|_| (next() % 12_000) as u32).collect();
            let mut after = before.clone();
            heaviest_first(&mut after, |k| weights[k as usize]);
            let mut sorted = keys(&after);
            sorted.sort_unstable();
            assert_eq!(sorted, keys(&before));
            let place = |key: u64| after.iter().position(|i| i.key == key).unwrap();
            for (i, waiting) in before.iter().enumerate().filter(|(_, x)| x.waits != Waits::Nothing) {
                assert!(before[..i].iter().all(|earlier| place(earlier.key) < place(waiting.key)));
            }
        }
    }

    #[test]
    fn weights_follow_the_last_runs() {
        let key = 0x8000_0001_0093_cd10;
        assert_eq!(weight(key), 0);
        ran(key, 8_000, 0);
        assert_eq!(weight(key), 8_000);
        (0..60).for_each(|_| ran(key, 2_000, 0));
        assert!((2_000..2_100).contains(&weight(key)), "{}", weight(key));
        // Another list of the same function keeps its own.
        ran(key + (1 << 47), 500, 0);
        assert_eq!(weight(key + (1 << 47)), 500);
        assert_eq!(mean(0, 0), 1);
    }

    /// An item that only waits weighs next to nothing, and its body's wait is
    /// seen; a wait outside every item is nobody's.
    #[test]
    fn an_item_weighs_its_processor_time_and_its_waits_are_seen() {
        START.get_or_init(|| (Instant::now(), tsc()));
        let sleep = |ms| std::thread::sleep(std::time::Duration::from_millis(ms));
        inside(|| sleep(1));
        assert_eq!(INSIDE.get(), None);

        let waiting = 0x8000_0002_0011_1111;
        let watch = Watch::start();
        inside(|| sleep(20));
        watch.end(waiting);
        assert_eq!(INSIDE.get(), None);
        assert!(weight(waiting) < 5_000, "a 20 ms wait weighs {} us", weight(waiting));
        assert!(waits_inside(waiting));

        let working = 0x8000_0002_0022_2222;
        let watch = Watch::start();
        let began = Instant::now();
        while began.elapsed().as_millis() < 30 {
            std::hint::spin_loop();
        }
        watch.end(working);
        // (Less than its wall where other threads took the processor.)
        assert!((5_000..60_000).contains(&weight(working)), "a 30 ms spin weighs {} us", weight(working));
        assert!(!waits_inside(working));
    }

    /// The title's item that waits in its body for other items never moves,
    /// whatever it weighs, nor does one whose body was found waiting lately.
    #[test]
    fn an_item_whose_body_waits_keeps_its_place() {
        // (The key as `crate::sixty::item_word` makes it: function, 0, slot 90.)
        let slot_90 = 1u64 << 63 | 90 << 47 | 0x0052_7B80;
        assert!(waits_inside(slot_90) && !waits_inside(0));
        let other = 0x8000_0003_0033_3333;
        ran(other, 9_000, WAITED_US - 1);
        assert!(!waits_inside(other));
        ran(other, 9_000, WAITED_US);
        assert!(waits_inside(other));
        (1..STAYS).for_each(|_| ran(other, 9_000, 0));
        assert!(waits_inside(other));
        ran(other, 9_000, 0);
        assert!(!waits_inside(other));

        let mut items =
            [item(1, Waits::Nothing), item(slot_90, Waits::Inside), item(5, Waits::Nothing), item(other, Waits::Inside), item(7, Waits::Nothing)];
        assert_eq!(heaviest_first(&mut items, |k| if k < 10 { k as u32 * 1000 } else { 90_000 }), 2);
        assert_eq!(keys(&items), [7, 5, 1, slot_90, other]);
    }

    /// What an item waits on, read as the title's workers take it.
    #[test]
    fn a_counter_is_signalled_for_all_that_wait_at_once() {
        // As queued, as the title's job leaves it once three items came to it, as three wait.
        let counters = [0i32, i32::MIN + 3, 3];
        let read = |counter: usize| {
            let list = [counter, 0, 0, 0];
            let ring_item = [list.as_ptr() as usize];
            // SAFETY: an item and a list of ours, laid out as the title's.
            unsafe { Item::read(ring_item.as_ptr() as usize, 0x015b_4aa0) }.waits
        };
        assert_eq!(read(0), Waits::Nothing);
        assert_eq!(read(&raw const counters[0] as usize), Waits::Blocked);
        assert_eq!(read(&raw const counters[1] as usize), Waits::Signalled);
        assert_eq!(read(&raw const counters[2] as usize), Waits::Blocked);
        // SAFETY: no item.
        assert_eq!(unsafe { Item::read(0, 0) }.at, 0);
    }
}
