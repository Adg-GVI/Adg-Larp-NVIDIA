//! The deterministic world without people and traffic: the game's two population switches held off and
//! its five densities at 0 for as long as a benchmark runs (docs/topics/benchmark-world.md "Real and
//! clean"). At density 0 alone the game makes people and vehicles all the same (run c3benchhud1: up to
//! 346 people and 178 vehicles in a segment).
//!
//! The game's commands and settings can write them meanwhile (a script says "density 1" again and
//! again): what they write is put back to 0 at the next step and is what the game gets back at the end.
//! Vehicles a script asks for are refused too meanwhile.
//!
//! Two things come past the switches. People of scenes: removed, the game made them again at once (338 in
//! 25 s in run c3benchclear2), so the budget of the list they come from is held at 0 too. And the flat far
//! models of parked vehicles, which the game swaps for a real one only when it makes that: hidden, and
//! shown again at the end ([`stand_ins`]), and what a parked trailer carries with it ([`loads`]: else its
//! container hangs in the air, run c3benchclear5). Never removed: the game then runs out of places for their parts
//! and stops (run c3benchclear3).

use crate::addresses::{
    BATCH_KIND, BATCH_POOL, BUDGET_AT, DENSITIES, HIDE_POOL, HIDE_REASONS, INSTANCE_HIDE, LOADS, LOADS_LOCK, LOCK_ENTER, LOCK_LEAVE, MODEL_EXTRA, OUR_REASON, PEOPLE_BUDGET, PEOPLE_LIST, PEOPLE_ON, RECORD_PARTS, RECORD_POOL, STAND_IN_STRIDE, STAND_INS, STAND_INS_LEN,
    STAND_INS_LOCK, TOWED_LOADS, VEHICLES_ON,
};
use crate::game::{Pool, at, game_fn, rd, wr};
use std::collections::{BTreeMap, HashMap};
use std::sync::{Mutex, PoisonError};

/// What the game had, to give back.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Held {
    switches: [u8; 2],
    densities: [f32; 5],
    /// People made a step at most, as read (for the log: [`PEOPLE_BUDGET`] goes back).
    budget: i32,
}

const SWITCHES: [u32; 2] = [PEOPLE_ON, VEHICLES_ON];

impl Held {
    /// Takes the population from the game.
    pub fn take() -> Held {
        // SAFETY: as in `keep`.
        let mut h = Held { budget: budget().map_or(-1, |a| unsafe { rd(a) }), ..Held::default() };
        h.keep();
        h
    }

    /// Every step: what the game has written since is put back to 0, and remembered.
    pub fn keep(&mut self) {
        for (rva, was) in SWITCHES.iter().zip(&mut self.switches) {
            // SAFETY: the game's own switch, a byte its own routines write.
            unsafe { keep(at(*rva), was, |v| v != 0) };
        }
        for (rva, was) in DENSITIES.iter().zip(&mut self.densities) {
            // SAFETY: the game's own float, which its own commands write.
            unsafe { keep(at(*rva), was, |v| v != 0.0) };
        }
        if let Some(a) = budget() {
            // SAFETY: the list's own number, set once at the game's start and around each step.
            unsafe { wr(a, 0i32) };
        }
    }

    /// Gives the game its own back: the densities first, then the switches.
    pub fn give_back(self) {
        // SAFETY: as in `keep`.
        unsafe {
            for (rva, was) in DENSITIES.iter().zip(self.densities) {
                wr(at(*rva), was);
            }
            for (rva, was) in SWITCHES.iter().zip(self.switches) {
                wr(at(*rva), was);
            }
            if let Some(a) = budget() {
                wr(a, PEOPLE_BUDGET);
            }
        }
    }

    /// What the game had, for the log.
    pub fn words(&self) -> String {
        format!("people {} vehicles {} densities {:?} budget {}", self.switches[0], self.switches[1], self.densities, self.budget)
    }
}

/// What the game has now, read back, for the log.
pub fn now() -> String {
    // SAFETY: as in `Held::keep`.
    let h = unsafe {
        Held {
            switches: SWITCHES.map(|a| rd(at(a))),
            densities: DENSITIES.map(|a| rd(at(a))),
            budget: budget().map_or(-1, |a| rd(a)),
        }
    };
    h.words()
}

/// Where the people's budget is (`None`: the game has no list yet).
fn budget() -> Option<usize> {
    // SAFETY: the game's global.
    let list = unsafe { rd::<usize>(at(PEOPLE_LIST)) };
    (list != 0).then_some(list + BUDGET_AT)
}

/// What to do with the stand-ins.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Show {
    /// Hide those that are no real vehicle's.
    No,
    /// Show every one we hid, the places not in use too: the game leaves a place's reasons as they were
    /// when it frees it, and only its own are set anew for the next there (run c3benchclear4: 969 new
    /// ones hidden 10 s after the end).
    Yes,
    /// Only count.
    Count,
}

/// The far models of parked vehicles the game has not made: how many there are, how many are hidden by us
/// after this, and how many were changed.
pub fn stand_ins(show: Show) -> (u32, u32, u32) {
    let lock = at(STAND_INS_LOCK);
    game_fn!(LOCK_ENTER, fn(usize))(lock);
    // SAFETY: the game's table under the game's lock; the batches are the table's.
    let found = unsafe {
        walk(rd(at(STAND_INS)), rd(at(STAND_INS_LEN)), show, |batch, i, hide| set_hidden(batch, i, hide))
    };
    game_fn!(LOCK_LEAVE, fn(usize))(lock);
    found
}

/// Hides instance `i` of `batch` for our reason, or no longer. Whether it did: hiding needs room in the
/// game's pool.
///
/// # Safety
/// `batch` is one of the game's, under the lock of what its instances are.
unsafe fn set_hidden(batch: usize, i: u32, hide: bool) -> bool {
    // SAFETY: by contract.
    if hide && unsafe { rd::<usize>(batch + BITS_AT) == 0 && !pool_has_room(rd(at(HIDE_POOL))) } {
        return false;
    }
    game_fn!(INSTANCE_HIDE, fn(usize, u32, u32, u8, u8, u8))(batch, OUR_REASON, i, u8::from(hide), 0, 1);
    true
}

/// The batches [`loads`] has hidden an instance of, with their generation in the game's pool.
static LOAD_BATCHES: Mutex<BTreeMap<usize, u32>> = Mutex::new(BTreeMap::new());

/// What the parked vehicles the game has not made carry, as [`stand_ins`]: how many there are, how many
/// are hidden by us after this, and how many were changed. The batches are those of ordinary objects, so
/// a place the game has given to one of those since is shown again at each look.
pub fn loads(show: Show) -> (u32, u32, u32) {
    let (Some(records), Some(batches)) = (Pool::at(RECORD_POOL), Pool::at(BATCH_POOL)) else { return (0, 0, 0) };
    let mut ours = LOAD_BATCHES.lock().unwrap_or_else(PoisonError::into_inner);
    let lock = at(LOADS_LOCK);
    game_fn!(LOCK_ENTER, fn(usize))(lock);
    // (Some thousands of loads of some hundred models: each model's batch is asked for once a look.)
    let (mut there, mut list, mut models) = (Vec::new(), Vec::new(), HashMap::new());
    // SAFETY: the game's records and their lists under the lock they change under; `entries` takes none
    // that is being given up.
    let found = unsafe {
        let kind = rd::<u32>(at(BATCH_KIND));
        for r in records.objects() {
            list.clear();
            entries(r + LOADS, &mut list);
            let parts = rd::<usize>(r + RECORD_PARTS);
            if parts != 0 {
                entries(parts + TOWED_LOADS, &mut list);
            }
            for &(model, i) in &list {
                let (real, batch) = *models.entry(model).or_insert_with(|| {
                    let x = game_fn!(MODEL_EXTRA, fn(usize, u32) -> usize)(model + 0x10, kind);
                    if x == 0 {
                        return (0, 0);
                    }
                    let (real, batch) = (rd::<usize>(x + 0x18), rd::<usize>(x + 0x40));
                    (real, if batch == 0 { 0 } else { acted_on(batch) })
                });
                if batch != 0 && real != 0 && rd::<usize>(real + i as usize * 8) == 0 {
                    there.push((batch, i));
                }
            }
        }
        there.sort_unstable();
        there.dedup();
        // (A batch the game has given up since took its bits with it.)
        ours.retain(|b, slot| batches.slot_of(*b) == Some(*slot));
        if show == Show::No {
            let hiding = there.chunk_by(|a, b| a.0 == b.0).map(|c| c[0].0);
            ours.extend(hiding.filter_map(|b| batches.slot_of(b).map(|s| (b, s))));
        }
        settle(ours.keys().copied(), &there, show, |b, i, hide| set_hidden(b, i, hide))
    };
    game_fn!(LOCK_LEAVE, fn(usize))(lock);
    if show == Show::Yes {
        ours.clear();
    }
    (there.len() as u32, found.0, found.1)
}

/// Adds the models and instances in the list at `list` to `to`. The game puts the length to 0 before it gives the
/// memory up: with both unchanged after the reading it was still the list's.
///
/// # Safety
/// `list` is a list of the game's.
unsafe fn entries(list: usize, to: &mut Vec<(usize, u32)>) {
    // SAFETY: by contract; the game's heap stays mapped.
    unsafe {
        let (len, first) = (rd::<u32>(list + 4), rd::<usize>(list + 8));
        if first == 0 || len == 0 || len > MOST_LOADS {
            return;
        }
        let before = to.len();
        let read = (0..len as usize).map(|n| (rd::<usize>(first + n * 16), rd::<u32>(first + n * 16 + 8)));
        to.extend(read.filter(|&(model, i)| model != 0 && i != u32::MAX));
        std::sync::atomic::fence(std::sync::atomic::Ordering::SeqCst);
        if (rd::<u32>(list + 4), rd::<usize>(list + 8)) != (len, first) {
            to.truncate(before);
        }
    }
}

/// No vehicle carries more.
const MOST_LOADS: u32 = 256;

/// Makes our reason in every place of `batches` what it should be: set on those in `there` (sorted;
/// `Show::No`), else not. How many have it after, and how many were changed.
///
/// # Safety
/// The batches are the game's (or a test's like them), their instances under the game's lock.
unsafe fn settle(
    batches: impl Iterator<Item = usize>,
    there: &[(usize, u32)],
    show: Show,
    mut set: impl FnMut(usize, u32, bool) -> bool,
) -> (u32, u32) {
    let (mut have, mut changed) = (0, 0);
    for b in batches {
        // (With no reason set yet there are no bits: the first hidden makes them.)
        // SAFETY: by contract.
        let places = unsafe { places(b) } as u32;
        let from = there.partition_point(|e| e.0 < b);
        let here = &there[from..from + there[from..].partition_point(|e| e.0 == b)];
        let mut wanted = here.iter().map(|e| e.1).peekable();
        for i in 0..places.max(here.last().map_or(0, |e| e.1 + 1)) {
            let load = wanted.next_if_eq(&i).is_some();
            // SAFETY: by contract.
            let was = unsafe { hidden(b, i as usize) };
            let want = match show {
                Show::No => load,
                Show::Yes => false,
                Show::Count => was,
            };
            let did = want != was && set(b, i, want);
            changed += u32::from(did);
            have += u32::from(if did { want } else { was });
        }
    }
    (have, changed)
}

/// A batch's reasons: a pointer to their bits (the bits at +0x00, how many at +0x0c), 0 with none yet.
const BITS_AT: usize = 0x140;

/// Whether the game's pool of reasons has places to spare.
///
/// # Safety
/// `pool` is 0 or the game's pool.
unsafe fn pool_has_room(pool: usize) -> bool {
    // SAFETY: by contract.
    pool != 0 && unsafe { rd::<i32>(pool + 0xC) - rd::<i32>(pool + 0x10) } > 64
}

/// The batch the game's call acts on for `batch`: the one it is part of, if it says so.
///
/// # Safety
/// `batch` is one of the game's.
unsafe fn acted_on(mut batch: usize) -> usize {
    // SAFETY: by contract; a chain of the game's own.
    unsafe {
        while rd::<u8>(batch + 0x97) & 8 != 0 && rd::<usize>(batch + 0x80) != 0 {
            batch = rd(batch + 0x80);
        }
    }
    batch
}

/// Whether instance `i` of `batch` is hidden for our reason.
///
/// # Safety
/// `batch` is one of the game's.
unsafe fn hidden(batch: usize, i: usize) -> bool {
    let n = i * HIDE_REASONS + OUR_REASON as usize;
    // SAFETY: by contract; within the bits there are.
    unsafe {
        let bits = rd::<usize>(batch + BITS_AT);
        bits != 0 && n < rd::<u32>(bits + 0xC) as usize && rd::<u32>(rd::<usize>(bits) + n / 32 * 4) >> (n % 32) & 1 != 0
    }
}

/// How many places the bits of `batch` cover, in use or not.
///
/// # Safety
/// `batch` is one of the game's.
unsafe fn places(batch: usize) -> usize {
    // SAFETY: by contract.
    unsafe {
        let bits = rd::<usize>(batch + BITS_AT);
        if bits == 0 { 0 } else { rd::<u32>(bits + 0xC) as usize / HIDE_REASONS }
    }
}

/// Walks the `len` models at `table` and hides or shows through `set(batch, instance, hide)` (whether it
/// did).
///
/// # Safety
/// `table` is the game's table (or a test's like it) and nobody else changes it meanwhile.
unsafe fn walk(table: usize, len: u32, show: Show, mut set: impl FnMut(usize, u32, bool) -> bool) -> (u32, u32, u32) {
    let (mut there, mut ours, mut changed) = (0, 0, 0);
    if table == 0 {
        return (0, 0, 0);
    }
    for model in 0..len as usize {
        let m = table + model * STAND_IN_STRIDE;
        // SAFETY: by contract.
        unsafe {
            let drawn = rd::<usize>(m);
            if drawn == 0 {
                continue;
            }
            let (batch, vehicles) = (rd::<usize>(drawn + 0x38), rd::<usize>(drawn + 0x10));
            if batch == 0 {
                continue;
            }
            let batch = acted_on(batch);
            let used = if vehicles == 0 { 0 } else { rd::<u32>(m + 0xC) as usize };
            if show == Show::Yes {
                for i in used..places(batch) {
                    if hidden(batch, i) {
                        set(batch, i as u32, false);
                    }
                }
            }
            for i in 0..used {
                let alone = rd::<usize>(vehicles + i * 8) == 0;
                let was = hidden(batch, i);
                there += u32::from(alone);
                let want = match show {
                    Show::No => alone,
                    Show::Yes => false,
                    Show::Count => was,
                };
                let did = want != was && set(batch, i as u32, want);
                changed += u32::from(did);
                ours += u32::from(if did { want } else { was });
            }
        }
    }
    (there, ours, changed)
}

/// Puts the value at `a` to 0 where it is not, and remembers it in `was`.
///
/// # Safety
/// `a` is readable and writable for a `T`.
unsafe fn keep<T: Copy + Default>(a: usize, was: &mut T, set: impl Fn(T) -> bool) {
    // SAFETY: by contract.
    unsafe {
        let v = rd::<T>(a);
        if set(v) {
            *was = v;
            wr(a, T::default());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_load_is_hidden_and_the_object_in_its_place_after_it_is_not() {
        let mut bits = [0u32; 1];
        let p = &raw mut bits as usize;
        let mut reasons = [0usize; 2];
        let mut batch = [0usize; 0x150 / 8];
        let b = &raw mut batch as usize;
        let r = &raw mut reasons as usize;
        // What the game's call does: makes the bits of three instances at the first, sets or clears.
        let set = |batch: usize, i: u32, hide: bool| {
            // SAFETY: the batch and bits above.
            unsafe {
                wr(r, p);
                wr(r + 8, 27usize << 32 | 1);
                wr(batch + BITS_AT, r);
                let (v, n) = (rd::<u32>(p), i * HIDE_REASONS as u32 + OUR_REASON);
                wr(p, if hide { v | 1 << n } else { v & !(1 << n) });
            }
            true
        };
        // A list of a record's: two loads, one of them gone.
        let list = [0x1000usize, 2, 0, u32::MAX as usize];
        let head = [2usize << 32 | 2, &raw const list as usize];
        // SAFETY: the list and the batch above, in each.
        unsafe {
            let mut read = vec![(1, 1)];
            entries(&raw const head as usize, &mut read);
            assert_eq!(read, [(1, 1), (0x1000, 2)]);
            let there = [(b - 1, 7), (b, 2), (b + 1, 0)];
            assert_eq!(settle([b].into_iter(), &there, Show::No, set), (1, 1));
            assert_eq!(settle([b].into_iter(), &there, Show::No, set), (1, 0));
            // The load is instance 0 now, and an ordinary object stands in place 2.
            let there = [(b, 0)];
            assert_eq!(settle([b].into_iter(), &there, Show::No, set), (1, 2));
            assert_eq!((hidden(b, 0), hidden(b, 2)), (true, false));
            assert_eq!(settle([b].into_iter(), &there, Show::Count, set), (1, 0));
            assert_eq!(settle([b].into_iter(), &there, Show::Yes, set), (0, 1));
            assert_eq!(rd::<u32>(p), 0);
        }
    }

    #[test]
    fn stand_ins_are_hidden_but_not_a_real_vehicles_and_all_are_shown_again() {
        // Model 1 (model 0 is empty) with four instances: 1 is a real vehicle's.
        let vehicles = [0usize, 0x1000, 0, 0];
        let mut bits = [0u32; 2];
        let reasons = [&raw mut bits as usize, (36usize) << 32 | 2];
        let mut batch = [0usize; 0x150 / 8];
        batch[BITS_AT / 8] = &raw const reasons as usize;
        let b = &raw const batch as usize;
        let mut drawn = [0usize; 8];
        drawn[2] = &raw const vehicles as usize;
        drawn[7] = b;
        let mut table = [0usize; 2 * STAND_IN_STRIDE / 8];
        table[8] = &raw const drawn as usize;
        table[9] = 4 << 32 | 8;
        let t = &raw mut table as usize;
        // What the game's call does to the bits.
        let p = &raw mut bits as usize;
        let set = |batch: usize, i: u32, hide: bool| {
            assert_eq!(batch, b);
            let n = i as usize * HIDE_REASONS + OUR_REASON as usize;
            // SAFETY: the bits above.
            unsafe {
                let w = p + n / 32 * 4;
                let v = rd::<u32>(w);
                wr(w, if hide { v | 1 << (n % 32) } else { v & !(1 << (n % 32)) });
            }
            true
        };
        // SAFETY: the table above, in each.
        unsafe {
            assert_eq!(walk(t, 2, Show::Count, set), (3, 0, 0));
            assert_eq!(walk(t, 2, Show::No, set), (3, 3, 3));
            // Again: nothing to do.
            assert_eq!(walk(t, 2, Show::No, set), (3, 3, 0));
            assert_eq!(walk(t, 2, Show::Count, set), (3, 3, 0));
            assert_eq!(walk(t, 2, Show::Yes, set), (3, 0, 3));
            assert_eq!([rd::<u32>(p), rd::<u32>(p + 4)], [0, 0]);
            // The game frees the last place: its reason stays, and the end clears it all the same.
            walk(t, 2, Show::No, set);
            wr(t + STAND_IN_STRIDE + 0xC, 3u32);
            assert_eq!(walk(t, 2, Show::Yes, set), (2, 0, 2));
            assert_eq!([rd::<u32>(p), rd::<u32>(p + 4)], [0, 0]);
            wr(t + STAND_IN_STRIDE + 0xC, 4u32);
            // The game's pool is empty: counted, not hidden.
            assert_eq!(walk(t, 2, Show::No, |_, _, _| false), (3, 0, 0));
            assert_eq!(walk(0, 2, Show::No, set), (0, 0, 0));
        }
    }

    #[test]
    fn what_the_game_writes_meanwhile_is_what_it_gets_back() {
        let mut value = 0.6f32;
        let a = &raw mut value as usize;
        let mut was = 0.0f32;
        // SAFETY: the float above.
        unsafe {
            keep(a, &mut was, |v| v != 0.0);
            assert_eq!((rd::<f32>(a), was), (0.0, 0.6));
            // Nothing new: what it had stays remembered.
            keep(a, &mut was, |v| v != 0.0);
            assert_eq!((rd::<f32>(a), was), (0.0, 0.6));
            // A script's command.
            wr(a, 1.0f32);
            keep(a, &mut was, |v| v != 0.0);
            assert_eq!((rd::<f32>(a), was), (0.0, 1.0));
        }
    }
}
