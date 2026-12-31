//! C3DROPIT: the cut `order` in the title: its recording threads take
//! the heaviest items that wait on nothing first. From DropItLikeItsHot's
//! `LARP_SUBRENDER_LPT` (github.com/RicerBoy/DropItLikeItsHot,
//! `apps/larp/src/subrender/lpt.rs`), after LarpCeption
//! (github.com/larpalpatin/LarpCeption), GPL-3.0-or-later; without the
//! raised priority of its lighting phase. The rule and the weights:
//! `larp_gpu::itemorder`. `docs/topics/dropit-ports.md`.
//!
//! `FUN_1443c38a0` puts a batch's items on the threads' ring of 128 in the
//! phase list's order and sets the threads' events at the first (the call at
//! title+0x43c407a), so a thread takes what is there while the rest is still
//! being queued. With the cut the events wait until the batch is queued: the
//! function then takes the ring's lock to add an end for each thread (the
//! call at title+0x43c3b41). There, under that lock, the items are put in
//! order ([`larp_hle::itemorder::order`]); the lock is let go, the events are
//! set, and the lock is taken again for the title. The order on the card
//! stays: the title submits by the phase list.
//!
//! Nothing stays asleep: what is still held when the function returns is
//! handed on by its detour ([`flush`]), and a cut that changes inside a batch
//! holds none or some of its events, which go on at the same two places. The
//! calls are replaced only when the run asks for the cut in some pass; with
//! it off then, each does what the title's did.
//!
//! C3READY, the cut `ready`: each recording thread takes the ring's lock
//! for its next item at title+0x43c42ac (`FUN_1443c4140`), and reads the
//! place last read, the ring and the count again after it. There, under that
//! lock, the item it should take is moved to the front of what is left of the
//! batch ([`take`], `larp_hle::itemorder::pop`), never across the null that
//! ends a thread's batch. From LarpCeption's `lpt_worker_lock_and_pick`
//! (GPL-3.0-or-later). A thread comes back here only once its item is done.
//!
//! C3FREEZE: with either cut, the last thread free takes the earliest
//! item there ([`larp_hle::itemorder::earliest_first`]): the items share
//! command memory that only the earliest one's submission gives back.

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use larp_game::subrender::Subrender;
use larp_hle::itemorder::{self, Item};
use larp_hle::sixty::{CUT_ORDER, CUT_READY, cut, cut_asked};

// The places, as offsets in the image of the build whose function is at
// `RUN_PHASES` (b99f876b).
const RUN_PHASES: usize = 0x43C_38A0;
/// The title's `SetEvent`, and its lock's two halves.
const SET_EVENT: usize = 0x5930;
const LOCK: usize = 0x4E9_B640;
const UNLOCK: usize = 0x4E9_B630;
/// The ring: 128 items, the places last written and last read, the count.
const RING: usize = 0x9C3_BA30;
const RING_WRITE: usize = 0x9C3_BE48;
const RING_READ: usize = 0x9C3_BE4C;
const RING_COUNT: usize = 0x9C3_BE50;
const RING_LEN: usize = 128;
/// The segments of command memory the items share that none has.
const SPARE: usize = 0x9C3_D7EC;
/// How many recording threads the title made.
const RECORDERS: usize = 0x9C3_D660;
/// Past this many items the batch is left as it is.
const MOST: usize = 120;
/// The phase list's count of what it still holds.
const LIST_COUNT: usize = 0x458;
/// Lighting's function: whether it waits is an open question the line answers.
const LIGHTING: u32 = 0x015B_4AA0;

/// The calls replaced (the event's, the lock's before the ends are added)
/// and the unlock that follows the second, as the build has them.
const WAKE_AT: usize = 0x43C_407A;
const WAKE_OLD: [u8; 5] = [0xE8, 0xB1, 0x18, 0xC4, 0xFB];
const LOCK_AT: usize = 0x43C_3B41;
const LOCK_OLD: [u8; 5] = [0xE8, 0xFA, 0x7A, 0xAD, 0x00];
const UNLOCK_AT: usize = 0x43C_3B96;
/// The recording threads' lock before they take an item.
const TAKE_AT: usize = 0x43C_42AC;
const TAKE_OLD: [u8; 5] = [0xE8, 0x8F, 0x73, 0xAD, 0x00];

/// The image's base once the calls are replaced; 0: nothing is.
static BASE: AtomicUsize = AtomicUsize::new(0);
/// The recording threads there are ([`install`]).
static THREADS: AtomicUsize = AtomicUsize::new(0);
/// The events held (render thread only): how many, and which.
static HELD: AtomicUsize = AtomicUsize::new(0);
static EVENTS: [AtomicUsize; 16] = [const { AtomicUsize::new(0) }; 16];

/// The phase list of the batch being queued (render thread only), and whether
/// it was too long to hold its events.
static LIST: AtomicUsize = AtomicUsize::new(0);
static LONG: AtomicBool = AtomicBool::new(false);

type Title = extern "system" fn(usize) -> usize;

/// The title's function of one argument at `rva`.
fn title(rva: usize) -> Title {
    // SAFETY: one of the functions above, whose calls were compared when
    // `BASE` was set ([`install`]).
    unsafe { std::mem::transmute::<usize, Title>(BASE.load(Ordering::Relaxed) + rva) }
}

/// The title's function is about to queue the phase list at `list`.
pub(super) fn begin(list: usize) {
    LIST.store(list, Ordering::Relaxed);
    LONG.store(false, Ordering::Relaxed);
}

/// Whether the batch begun could fill the ring before a thread takes from it,
/// were the events held: the title skips a push on a full ring, an item's or
/// a thread's end, and waits for that thread for good.
fn fills_the_ring() -> bool {
    let list = LIST.load(Ordering::Relaxed);
    if list == 0 {
        return true;
    }
    // SAFETY: the list the title's function was called with, which this
    // thread is queueing ([`begin`]).
    let more = unsafe { ((list + LIST_COUNT) as *const u32).read_volatile() } as usize;
    more > MOST - EVENTS.len()
}

/// Sets the events held, if any; `late`: the function has returned.
pub(super) fn flush(late: bool) {
    let n = HELD.load(Ordering::Relaxed);
    if n == 0 {
        return;
    }
    HELD.store(0, Ordering::Relaxed);
    for event in &EVENTS[..n] {
        title(SET_EVENT)(event.load(Ordering::Relaxed));
    }
    itemorder::handed(n as u64, late);
}

/// In place of the title's `SetEvent(thread's event)` at a batch's first
/// item: with the cut held back.
extern "system" fn wake(event: usize) -> usize {
    let n = HELD.load(Ordering::Relaxed);
    if !cut(CUT_ORDER) || n == EVENTS.len() {
        return title(SET_EVENT)(event);
    }
    // (Asked at the first of a batch's events: all are held or none.)
    if n == 0 && (LONG.load(Ordering::Relaxed) || fills_the_ring()) {
        if !LONG.swap(true, Ordering::Relaxed) {
            itemorder::left();
        }
        return title(SET_EVENT)(event);
    }
    EVENTS[n].store(event, Ordering::Relaxed);
    HELD.store(n + 1, Ordering::Relaxed);
    itemorder::held();
    1
}

/// In place of the title's `lock(ring)` before it adds the ends: the lock;
/// with events held, the batch put in order under it and the events set.
extern "system" fn queued(lock: usize) -> usize {
    title(LOCK)(lock);
    if HELD.load(Ordering::Relaxed) != 0 {
        // SAFETY: the ring's lock is held.
        unsafe { sort(BASE.load(Ordering::Relaxed)) };
        // (Let go for the threads just woken: they take their first item under it.)
        title(UNLOCK)(lock);
        flush(false);
        title(LOCK)(lock);
    }
    0
}

/// The items on the ring put in the order to take them.
///
/// # Safety
/// `base` is the title's image; its ring's lock is held.
unsafe fn sort(base: usize) {
    let ring = (base + RING) as *mut usize;
    // SAFETY: the ring's places and its count, under its lock.
    let (write, read, count) = unsafe {
        let at = |rva: usize| ((base + rva) as *const u32).read_volatile() as usize;
        (at(RING_WRITE), at(RING_READ), at(RING_COUNT))
    };
    // (The place last read: the first item is the one after it.)
    if count > MOST || write >= RING_LEN || read >= RING_LEN || (read + count) % RING_LEN != write {
        itemorder::left();
        return;
    }
    let mut items = [Item::NONE; MOST];
    let items = &mut items[..count];
    for (j, item) in items.iter_mut().enumerate() {
        // SAFETY: an item on the ring that no thread has taken.
        *item = unsafe { Item::read(ring.add((read + 1 + j) % RING_LEN).read(), LIGHTING) };
    }
    itemorder::order(items);
    for (j, item) in items.iter().enumerate() {
        // SAFETY: as above.
        unsafe { ring.add((read + 1 + j) % RING_LEN).write(item.at) };
    }
}

/// In place of a recording thread's `lock(ring)` before it takes the next
/// item (its count of them is taken already): the lock; the item it should
/// take moved to the front: the earliest where no other thread is left for
/// it, else with the cut the one that can run.
extern "system" fn take(lock: usize) -> usize {
    itemorder::back();
    let result = title(LOCK)(lock);
    let (base, threads) = (BASE.load(Ordering::Relaxed), THREADS.load(Ordering::Relaxed));
    // SAFETY: the ring's lock is held.
    unsafe { take_locked(base, threads) };
    result
}

/// What [`take`] does under the lock.
///
/// # Safety
/// `base` is the title's image; its ring's lock is held.
unsafe fn take_locked(base: usize, threads: usize) {
    // SAFETY: the title's count, written before its first thread runs.
    let made = unsafe { ((base + RECORDERS) as *const u32).read_volatile() } as usize;
    let threads = threads.min(made);
    let mut places = [0; RING_LEN];
    // SAFETY: the ring's lock is held.
    let n = unsafe { left_of_batch(base, &mut places) };
    let (must, changed) = itemorder::earliest_first(&mut places[..n], threads);
    if must {
        // SAFETY: as above; places of items on the ring.
        unsafe { put_back(base, &places[..changed]) };
    } else if cut(CUT_READY) {
        // SAFETY: as above.
        unsafe { pick(base, threads) };
        // SAFETY: as above.
        unsafe { left_of_batch(base, &mut places) };
    }
    // SAFETY: a number of the title's that its threads change whole.
    let spare = unsafe { ((base + SPARE) as *const u32).read_volatile() } as usize;
    itemorder::takes(&places[..n], threads, spare);
}

/// The items on the ring up to the null that ends a thread's batch, in its
/// order; returns how many.
///
/// # Safety
/// `base` is the title's image; its ring's lock is held.
unsafe fn left_of_batch(base: usize, places: &mut [usize; RING_LEN]) -> usize {
    let ring = (base + RING) as *const usize;
    // SAFETY: the ring's place last read and its count, under its lock.
    let (read, count) = unsafe {
        let at = |rva: usize| ((base + rva) as *const u32).read_volatile() as usize;
        (at(RING_READ), at(RING_COUNT))
    };
    if read >= RING_LEN || count > RING_LEN {
        return 0;
    }
    for (n, place) in places[..count].iter_mut().enumerate() {
        // SAFETY: a place of the ring's.
        *place = unsafe { ring.add((read + 1 + n) % RING_LEN).read() };
        if *place == 0 {
            return n;
        }
    }
    count
}

/// Writes the ring's first places anew.
///
/// # Safety
/// As [`left_of_batch`], which gave these items.
unsafe fn put_back(base: usize, places: &[usize]) {
    let ring = (base + RING) as *mut usize;
    // SAFETY: as there.
    let read = unsafe { ((base + RING_READ) as *const u32).read_volatile() } as usize;
    for (n, &item) in places.iter().enumerate() {
        // SAFETY: a place of the ring's, under its lock.
        unsafe { ring.add((read + 1 + n) % RING_LEN).write(item) };
    }
}

/// What is left of the batch on the ring, the one to take next at its front.
///
/// # Safety
/// `base` is the title's image; its ring's lock is held.
unsafe fn pick(base: usize, threads: usize) {
    let began = itemorder::tsc();
    let ring = (base + RING) as *mut usize;
    // SAFETY: the ring's place last read and its count, under its lock; a
    // number of the title's that its threads change whole.
    let (read, count, spare) = unsafe {
        let at = |rva: usize| ((base + rva) as *const u32).read_volatile() as usize;
        (at(RING_READ), at(RING_COUNT), at(SPARE))
    };
    // (A full ring too is taken as it is: no more than `MOST` are looked at.)
    if read >= RING_LEN || count > RING_LEN {
        return;
    }
    let place = |j: usize| (read + 1 + j) % RING_LEN;
    let mut items = [Item::NONE; MOST];
    let mut n = 0;
    while n < count.min(MOST) {
        // SAFETY: an item on the ring that no thread has taken, or a null.
        let item = unsafe { Item::read(ring.add(place(n)).read(), LIGHTING) };
        if item.at == 0 {
            break;
        }
        items[n] = item;
        n += 1;
    }
    if n == 0 {
        return;
    }
    let items = &mut items[..n];
    let changed = itemorder::pop(items, threads, spare, began);
    for (j, item) in items[..changed].iter().enumerate() {
        // SAFETY: as above.
        unsafe { ring.add(place(j)).write(item.at) };
    }
}

/// Replaces the calls of the cuts the run asks for in some pass: `threads`
/// recording threads are to be made. After the detour of the function around
/// them is placed, before the title runs.
pub(super) fn install(s: &Subrender, base: usize, threads: usize) {
    if !cut_asked(CUT_ORDER | CUT_READY) {
        return;
    }
    // SAFETY: the mapped image, none of whose code runs yet.
    let code = |rva: usize| unsafe { std::slice::from_raw_parts((base + rva) as *const u8, 5) };
    if s.run_phases != RUN_PHASES
        || code(WAKE_AT) != WAKE_OLD
        || code(LOCK_AT) != LOCK_OLD
        || code(TAKE_AT) != TAKE_OLD
        || !larp_loader::callhook::is_call_to(code(UNLOCK_AT), base + UNLOCK_AT, base + UNLOCK)
    {
        tracing::warn!("recording items in order (the cuts `order`, `ready`): not the build whose calls are known; the title's order stays");
        return;
    }
    BASE.store(base, Ordering::Relaxed);
    THREADS.store(threads, Ordering::Relaxed);
    // SAFETY: a call compared above, replaced by a function of its own
    // signature, before the title runs.
    if let Err(e) = unsafe { larp_loader::call_site(base + TAKE_AT, &TAKE_OLD, take as *const () as usize) } {
        // (Without it no other order is safe: the earliest item could be left with no thread.)
        tracing::warn!("recording items in order (the cuts `order`, `ready`): {e}; the title's order stays");
        return;
    }
    itemorder::earliest_placed();
    itemorder::pop_placed();
    tracing::info!("recording items in order: the lock its {threads} threads take an item under, at title+{TAKE_AT:#x}, is ours");
    // (The weights are kept for either cut.)
    itemorder::placed();
    if !cut_asked(CUT_ORDER) {
        return;
    }
    // SAFETY: each a call compared above, replaced by a function of its own
    // signature, before the title runs.
    unsafe {
        if let Err(e) = larp_loader::call_site(base + LOCK_AT, &LOCK_OLD, queued as *const () as usize) {
            tracing::warn!("recording items in order (the cut `order`): {e}; the title's order stays");
            return;
        }
        // (With this one left as it was nothing is ever held, and the other only locks.)
        if let Err(e) = larp_loader::call_site(base + WAKE_AT, &WAKE_OLD, wake as *const () as usize) {
            tracing::warn!("recording items in order (the cut `order`): {e}; the title's order stays");
            return;
        }
    }
    tracing::info!("recording items in order (the cut `order`): the batch's wakes at title+{WAKE_AT:#x} and its queue at title+{LOCK_AT:#x} are ours");
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The replaced calls name the functions this calls in their place.
    #[test]
    fn the_calls_name_the_functions_called_for_them() {
        assert!(larp_loader::callhook::is_call_to(&WAKE_OLD, WAKE_AT, SET_EVENT));
        assert!(larp_loader::callhook::is_call_to(&LOCK_OLD, LOCK_AT, LOCK));
        assert!(larp_loader::callhook::is_call_to(&TAKE_OLD, TAKE_AT, LOCK));
    }
}
