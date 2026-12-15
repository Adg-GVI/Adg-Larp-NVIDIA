//! CGBJ C3DROPIT, cut `lean` (`crate::sixty::CUT_LEAN`): less bookkeeping a
//! submission. docs/topics/dropit-ports.md "Second: processor time off a
//! full processor".
//!
//! - The ranges a submission's shaders may write are gathered once, for the
//!   compare (`Host::card_before`) and for the flight, each copy found by a
//!   map of those gathered so far instead of a search of them
//!   ([`declared_by_map`]). After `LARP_SUBMIT_LEAN` (by NoneNameDev,
//!   SomeRandomGame).
//! - What a flight's lists touch ([`Touch`]) is made when the other host
//!   queue first asks for it, if that queue has nothing in the air at the
//!   submission ([`FlightTouch`]). After `LARP_LAZY_TOUCH` (by ExzoTikStyle,
//!   larp pull request #1447).
//!
//! Both GPL-3.0-or-later, through DropItLikeItsHot.

use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex, OnceLock};

use super::{Declared, FastMap, Flight, Host, HostList, PreludeNotes, Step, Touch};

/// Whether the cut is on now.
pub(super) fn on() -> bool {
    crate::sixty::cut(crate::sixty::CUT_LEAN)
}

/// Adds `range` to the ranges of `copy` in `list`, each once, the copies in
/// the order first named; `index` holds each copy's place by its address.
fn add<T>(list: &mut Vec<(Arc<T>, Vec<(usize, usize)>)>, index: &mut FastMap<usize, usize>, copy: &Arc<T>, range: (usize, usize)) {
    let at = *index.entry(Arc::as_ptr(copy).cast::<()>() as usize).or_insert_with(|| {
        list.push((copy.clone(), Vec::new()));
        list.len() - 1
    });
    let ranges = &mut list[at].1;
    if !ranges.contains(&range) {
        ranges.push(range);
    }
}

/// [`super::declared_writes`] with each copy found by a map: the same list
/// in the same order.
pub(super) fn declared_by_map(runs: &[&HostList]) -> Vec<Declared> {
    let mut back: Vec<Declared> = Vec::new();
    let mut index = FastMap::default();
    for list in runs {
        for step in &list.deferred().copies {
            if let Step::GpuWrite(shadow, address, len) = step {
                add(&mut back, &mut index, shadow, (*address, *address + *len));
            }
        }
        for (shadow, address, len) in list.card_declared.lock().unwrap_or_else(|e| e.into_inner()).iter() {
            add(&mut back, &mut index, shadow, (*address, *address + *len));
        }
    }
    back
}

/// What a flight's lists touch: made at its submission, or left for the
/// first time the other host queue asks ([`Host::flights`]). What it is made
/// of stays as it was until the flight lands: the flight holds its host
/// lists (taken from the title's), whose notes are cleared only when they
/// are reset behind the landing, and its card plan. A submission whose lists
/// the flight does not hold (the layer's own, `Host::execute_own`) makes it
/// at once.
pub(super) enum FlightTouch {
    Ready(Box<Touch>),
    Later { noted: PreludeNotes, from: u64, made: OnceLock<Box<Touch>> },
}

impl FlightTouch {
    pub(super) fn later(noted: PreludeNotes, from: u64) -> FlightTouch {
        count(|c| c.later += 1);
        FlightTouch::Later { noted, from, made: OnceLock::new() }
    }

    /// `lean`: whether the submission was prepared with the cut on.
    pub(super) fn now(touch: Box<Touch>, lean: bool) -> FlightTouch {
        if lean {
            count(|c| c.at_once += 1);
        }
        FlightTouch::Ready(touch)
    }

    fn get_or_make(&self, make: impl FnOnce(&PreludeNotes, u64) -> Touch) -> &Touch {
        match self {
            FlightTouch::Ready(t) => t,
            FlightTouch::Later { noted, from, made } => made.get_or_init(|| {
                count(|c| c.asked += 1);
                Box::new(make(noted, *from))
            }),
        }
    }
}

impl Flight {
    /// What the flight's lists touch, made now if it was left for when
    /// asked. Called under the line's lock.
    pub(super) fn touch(&self) -> Option<&Touch> {
        Some(self.touch.as_ref()?.get_or_make(|noted, from| {
            let runs: Vec<&HostList> = self.order.iter().map(|&i| self.lists[i].host()).collect();
            Touch::of(&runs, self.card.as_ref(), noted, from)
        }))
    }
}

impl Host {
    /// Whether host queue `of` may still be running work signalled above
    /// `floor`: false exactly where [`Host::flights`] gives `None` before it
    /// looks at the line.
    pub(super) fn flies_above(&self, of: usize, floor: u64) -> bool {
        let latest = self.signalled[of].load(Ordering::Acquire);
        // SAFETY: a plain query.
        latest > floor && latest > unsafe { self.fences[of].GetCompletedValue() }
    }

    /// [`Host::compute_lists`] with no graphics flight in the air
    /// ([`Host::flies_above`]): the same wait, with no [`Touch`].
    pub(super) fn compute_lists_no_flights(&self, title: u64, setup: bool) {
        use crate::queues::{COMPUTE, GRAPHICS};
        let mut need = (title, crate::queues::WHY_TITLE);
        let mut raise = |value: u64, why: usize| {
            if value > need.0 {
                need = (value, why);
            }
        };
        if setup {
            raise(self.signalled[GRAPHICS].load(Ordering::Acquire), crate::queues::WHY_SETUP);
        }
        raise(self.sends_at.load(Ordering::Acquire), crate::queues::WHY_SEND);
        self.order(COMPUTE, need.0, need.1);
    }
}

/// Submissions sent ahead with the cut on, since the last line.
#[derive(Default)]
struct Counts {
    flights: u64,
    /// Their [`Touch`] made at once, left for later, and of those left (then
    /// or before the last line) made when asked.
    at_once: u64,
    later: u64,
    asked: u64,
    /// Copies with declared ranges, and the ranges.
    copies: u64,
    ranges: u64,
}

static COUNTS: Mutex<Counts> = Mutex::new(Counts { flights: 0, at_once: 0, later: 0, asked: 0, copies: 0, ranges: 0 });

fn count(f: impl FnOnce(&mut Counts)) {
    f(&mut COUNTS.lock().unwrap_or_else(|e| e.into_inner()));
}

/// A submission sent ahead with the cut on gathered `declared`.
pub(super) fn flight(declared: &[Declared]) {
    count(|c| {
        c.flights += 1;
        c.copies += declared.len() as u64;
        c.ranges += declared.iter().map(|(_, r)| r.len() as u64).sum::<u64>();
    });
}

/// Every 5 s, in a run that asks for the cut.
pub(super) fn line(frames: f64) {
    static EVERY: crate::heapfeed::place::Every = crate::heapfeed::place::Every::new();
    static ASKED: OnceLock<bool> = OnceLock::new();
    if !*ASKED.get_or_init(|| crate::sixty::cut_asked(crate::sixty::CUT_LEAN)) {
        return;
    }
    let Some(frames) = EVERY.due(frames) else { return };
    let c = std::mem::take(&mut *COUNTS.lock().unwrap_or_else(|e| e.into_inner()));
    let (trimmed, slept) = crate::heapfeed::take_lean();
    let n = |v: u64| v as f64 / frames;
    tracing::info!(
        target: "larp_gpu::dropit",
        "c3dropit lean: on={} frames={frames:.0} flights={:.2} touch_at_once={:.2} touch_later={:.2} touch_asked={:.2} \
         declared_copies={:.1} declared_ranges={:.1} announced_trimmed={:.1} waits_slept={:.2} check={}",
        u8::from(on()),
        n(c.flights),
        n(c.at_once),
        n(c.later),
        n(c.asked),
        n(c.copies),
        n(c.ranges),
        n(trimmed),
        n(slept),
        // (One submission may stand between its two counts.)
        if c.flights.abs_diff(c.at_once + c.later) <= 1 { "ok" } else { "bad" },
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_map_gathers_what_the_search_does() {
        let copies: Vec<Arc<u32>> = (0..5).map(Arc::new).collect();
        let mut seed = 7u64;
        let mut plain: Vec<(Arc<u32>, Vec<(usize, usize)>)> = Vec::new();
        let (mut lean, mut index) = (Vec::new(), FastMap::default());
        for _ in 0..500 {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            let c = &copies[(seed >> 33) as usize % copies.len()];
            let a = (seed >> 40) as usize % 8;
            let range = (a, a + 4);
            match plain.iter_mut().find(|(s, _)| Arc::ptr_eq(s, c)) {
                Some((_, ranges)) if ranges.contains(&range) => {}
                Some((_, ranges)) => ranges.push(range),
                None => plain.push((c.clone(), vec![range])),
            }
            add(&mut lean, &mut index, c, range);
        }
        assert_eq!(plain, lean);
        assert_eq!(plain.len(), copies.len());
    }

    /// One left for later is made once, at the first ask, from what the
    /// submission noted, and the same one is given at every ask after.
    #[test]
    fn a_later_touch_is_made_once_when_asked() {
        let touch = FlightTouch::later(PreludeNotes { moves: vec![11, 22], read: vec![33] }, 42);
        let mut calls = 0;
        let first: *const Touch = touch.get_or_make(|noted, from| {
            calls += 1;
            Touch::of(&[], None, noted, from)
        });
        let t = touch.get_or_make(|_, _| panic!("made twice"));
        assert_eq!(calls, 1);
        assert!(std::ptr::eq(first, t));
        assert_eq!(t.from, 42);
        assert!(t.textures.get(&11).is_some_and(|u| u.bracket && !u.write));
        assert!(t.names(33));
    }

    /// One made at the submission is given as it is.
    #[test]
    fn a_ready_touch_is_not_made_again() {
        let touch = FlightTouch::Ready(Box::new(Touch { from: 99, ..Touch::default() }));
        assert_eq!(touch.get_or_make(|_, _| panic!("made again")).from, 99);
    }
}
