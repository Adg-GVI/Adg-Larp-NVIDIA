//! C3HUNT: what the title's mixing thread does, step by step, for the line `c3ch3 sound` (`ch3fix.rs`;
//! docs/topics/chapter3-play.md "The sound").
//!
//! `FUN_141e95040` goes round: it looks whether the ring has room for a block, mixes one if so (`FUN_1443ae230`), and sleeps:
//! 4.33 ms less what the mix took, cut to whole milliseconds, whatever the ring holds; 1 ms where there was no room. The ring
//! runs dry when this thread does not come round for some 30 ms, and that happens inside a mix or outside by chance. So the
//! whole way round is kept, not the mix alone: the moments at which the thread went on to something else, and from them the
//! parts of any span of time, which add up to it.
//!
//! What it costs a turn: two readings of the clock (around the sleep; the mix's two were there before) and some additions to
//! numbers only this thread writes. The thread goes round 200 to 1,000 times a second.

use std::fmt;
use std::sync::OnceLock;
use std::sync::atomic::{
    AtomicU64,
    Ordering::{Acquire, Relaxed, Release},
};
use std::time::Instant;

/// `at` in nanoseconds since the first call.
pub(crate) fn ns_of(at: Instant) -> u64 {
    static START: OnceLock<Instant> = OnceLock::new();
    at.saturating_duration_since(*START.get_or_init(Instant::now)).as_nanos() as u64
}

pub(crate) const MS: u64 = 1_000_000;

/// What the thread went on to.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
#[repr(u8)]
pub(crate) enum Step {
    /// Its sleep is over: it looks at the ring.
    #[default]
    Woke = 0,
    /// A mix begins.
    Mixes = 1,
    /// The mix is over.
    Mixed = 2,
    /// It sleeps.
    Sleeps = 3,
}

impl Step {
    fn from(n: u64) -> Step {
        [Step::Woke, Step::Mixes, Step::Mixed, Step::Sleeps][n as usize & 3]
    }

    /// What the thread is at after it.
    pub(crate) fn is_at(self) -> &'static str {
        match self {
            Step::Woke => "before the mix",
            Step::Mixes => "in the mix",
            Step::Mixed => "after the mix",
            Step::Sleeps => "in its sleep",
        }
    }
}

/// A step kept.
#[derive(Clone, Copy, Debug, Default)]
struct Kept {
    at: u64,
    step: Step,
    /// The sleep asked for (ns).
    asked: u64,
    /// The processor it was on.
    processor: u32,
}

/// The steps kept: some 150 are made in 60 ms at the most.
const KEPT: u64 = 256;
/// Of them, those a reader leaves to the writer that goes on meanwhile.
const WRITTEN: u64 = 32;

#[derive(Clone, Copy)]
#[repr(usize)]
enum Sum {
    Turns,
    All,
    Mix,
    Asked,
    Slept,
    Rest,
    Late,
    Long,
    TurnTop,
    OverTop,
    RestTop,
}
const SUMS: usize = 11;

/// A sleep that ended so long after its time counts as late.
const LATE: u64 = 10 * MS;
/// A turn of this length counts as long: two periods of the device.
pub(crate) const LONG: u64 = 20 * MS;

/// The mixing thread's way round. One thread writes ([`Turns::note`]), any may read.
pub(crate) struct Turns {
    at: [AtomicU64; KEPT as usize],
    /// The step, from bit 2 on the milliseconds of sleep asked for, from bit 32 on the processor.
    what: [AtomicU64; KEPT as usize],
    next: AtomicU64,
    /// When the turn began.
    woke: AtomicU64,
    sums: [AtomicU64; SUMS],
}

/// The sums since they were last taken (ns).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Sums {
    pub(crate) turns: u64,
    /// All of those turns.
    pub(crate) all: u64,
    pub(crate) mix: u64,
    /// The sleep asked for, and the sleep taken.
    pub(crate) asked: u64,
    pub(crate) slept: u64,
    /// Neither: from waking to the mix, or to the sleep where there was no room, and from the mix to the sleep.
    pub(crate) rest: u64,
    /// The sleeps that ended [`LATE`] after their time, and the turns of [`LONG`] or more.
    pub(crate) late: u64,
    pub(crate) long: u64,
    /// The longest turn, the most a sleep went over its time, the longest stretch of `rest`.
    pub(crate) turn_top: u64,
    pub(crate) over_top: u64,
    pub(crate) rest_top: u64,
}

/// A span's parts (ns); together they are the span.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Parts {
    pub(crate) mix: u64,
    pub(crate) asked: u64,
    /// Asleep past what was asked for.
    pub(crate) over: u64,
    /// From waking to the mix, or to the next sleep.
    pub(crate) wake: u64,
    /// From the mix to the sleep.
    pub(crate) after: u64,
    /// Older than what is kept.
    pub(crate) unknown: u64,
    /// The longest stretch that was not sleep asked for: at what, how long, the sleep asked for, on which processor.
    pub(crate) longest: (Step, u64, u64, u32),
}

impl Parts {
    pub(crate) fn sum(&self) -> u64 {
        self.mix + self.asked + self.over + self.wake + self.after + self.unknown
    }
}

fn ms(ns: u64) -> f64 {
    ns as f64 / MS as f64
}

impl fmt::Display for Parts {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (step, longest, asked, processor) = self.longest;
        write!(
            f,
            "mix {:.1} + sleep asked for {:.1} + asleep past that {:.1} + from waking on {:.1} + from the mix to the sleep {:.1}",
            ms(self.mix),
            ms(self.asked),
            ms(self.over),
            ms(self.wake),
            ms(self.after)
        )?;
        if self.unknown > 0 {
            write!(f, " + not kept {:.1}", ms(self.unknown))?;
        }
        write!(f, " = {:.1} ms; the longest: {:.1} ms {}", ms(self.sum()), ms(longest), step.is_at())?;
        if step == Step::Sleeps {
            write!(f, " past the {:.0} ms asked for", ms(asked))?;
        }
        write!(f, ", on processor {processor}")
    }
}

/// What the thread is at.
#[derive(Clone, Copy, Debug)]
#[cfg_attr(not(feature = "monitors"), allow(dead_code))]
pub(crate) struct Now {
    /// The step's number.
    pub(crate) index: u64,
    pub(crate) step: Step,
    /// When it should have gone on: at once, or at its sleep's end.
    pub(crate) due: u64,
    pub(crate) processor: u32,
}

impl Turns {
    pub(crate) const fn new() -> Self {
        Turns {
            at: [const { AtomicU64::new(0) }; KEPT as usize],
            what: [const { AtomicU64::new(0) }; KEPT as usize],
            next: AtomicU64::new(0),
            woke: AtomicU64::new(0),
            sums: [const { AtomicU64::new(0) }; SUMS],
        }
    }

    fn add(&self, sum: Sum, n: u64) {
        self.sums[sum as usize].fetch_add(n, Relaxed);
    }

    fn most(&self, sum: Sum, n: u64) {
        if n > self.sums[sum as usize].load(Relaxed) {
            self.sums[sum as usize].fetch_max(n, Relaxed);
        }
    }

    fn kept(&self, index: u64) -> Kept {
        let i = (index % KEPT) as usize;
        let (at, what) = (self.at[i].load(Relaxed), self.what[i].load(Relaxed));
        Kept { at, step: Step::from(what), asked: (what as u32 as u64 >> 2) * MS, processor: (what >> 32) as u32 }
    }

    /// The thread goes on to `step` at `at` ([`ns_of`]); `asked_ms`: the sleep asked for.
    pub(crate) fn note(&self, step: Step, asked_ms: u32, at: u64) {
        let next = self.next.load(Relaxed);
        if next > 0 {
            let before = self.kept(next - 1);
            let took = at.saturating_sub(before.at);
            match before.step {
                Step::Mixes => self.add(Sum::Mix, took),
                Step::Sleeps => {
                    let over = took.saturating_sub(before.asked);
                    self.add(Sum::Slept, took);
                    self.add(Sum::Asked, before.asked);
                    self.most(Sum::OverTop, over);
                    if over >= LATE {
                        self.add(Sum::Late, 1);
                    }
                }
                Step::Woke | Step::Mixed => {
                    self.add(Sum::Rest, took);
                    self.most(Sum::RestTop, took);
                }
            }
        }
        if step == Step::Woke {
            let woke = self.woke.load(Relaxed);
            self.woke.store(at, Relaxed);
            if woke > 0 {
                let turn = at.saturating_sub(woke);
                self.add(Sum::Turns, 1);
                self.add(Sum::All, turn);
                self.most(Sum::TurnTop, turn);
                if turn >= LONG {
                    self.add(Sum::Long, 1);
                }
            }
        }
        // SAFETY: a plain query.
        let processor = unsafe { windows_sys::Win32::System::Threading::GetCurrentProcessorNumber() };
        let i = (next % KEPT) as usize;
        self.at[i].store(at, Relaxed);
        self.what[i].store(step as u64 | u64::from(asked_ms.min(0xFFFF)) << 2 | u64::from(processor) << 32, Relaxed);
        self.next.store(next + 1, Release);
    }

    /// The step the thread is at; `None` before its first.
    pub(crate) fn now(&self) -> Option<Now> {
        let index = self.next.load(Acquire).checked_sub(1)?;
        let Kept { at, step, asked, processor } = self.kept(index);
        Some(Now { index, step, due: at + asked, processor })
    }

    /// When the thread went on from step `index`; `None`: it has not yet, or that is no longer kept.
    #[cfg_attr(not(feature = "monitors"), allow(dead_code))]
    pub(crate) fn went_on(&self, index: u64) -> Option<u64> {
        let next = self.next.load(Acquire);
        (index + 1 < next && next - index < KEPT - WRITTEN).then(|| self.kept(index + 1).at)
    }

    /// The parts of the time from `from` to `to`, the step the thread was at then among them.
    pub(crate) fn between(&self, from: u64, to: u64) -> Parts {
        let next = self.next.load(Acquire);
        let mut parts = Parts::default();
        let mut end = to.max(from);
        for index in (next.saturating_sub(KEPT - WRITTEN)..next).rev() {
            let Kept { at, step, asked, processor } = self.kept(index);
            if at >= end {
                continue;
            }
            let start = at.max(from);
            let took = end - start;
            let counts = match step {
                Step::Mixes => {
                    parts.mix += took;
                    took
                }
                Step::Sleeps => {
                    let over = end.saturating_sub(start.max(at + asked));
                    parts.over += over;
                    parts.asked += took - over;
                    over
                }
                Step::Woke => {
                    parts.wake += took;
                    took
                }
                Step::Mixed => {
                    parts.after += took;
                    took
                }
            };
            if counts > parts.longest.1 {
                parts.longest = (step, counts, asked, processor);
            }
            end = start;
            if start == from {
                break;
            }
        }
        parts.unknown = end - from;
        parts
    }

    /// The sums since the last call.
    pub(crate) fn take(&self) -> Sums {
        let [turns, all, mix, asked, slept, rest, late, long, turn_top, over_top, rest_top] =
            self.sums.each_ref().map(|n| n.swap(0, Relaxed));
        Sums { turns, all, mix, asked, slept, rest, late, long, turn_top, over_top, rest_top }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Turns of 6 ms from `from` on: 1 ms to the mix, 2 of mix, 0.5 to the sleep, 2 ms asked for and 2.5 taken.
    fn turns(t: &Turns, from: u64, n: u64) -> u64 {
        for i in 0..n {
            let at = from + i * 6 * MS;
            t.note(Step::Woke, 0, at);
            t.note(Step::Mixes, 0, at + MS);
            t.note(Step::Mixed, 0, at + 3 * MS);
            t.note(Step::Sleeps, 2, at + 3 * MS + MS / 2);
        }
        from + n * 6 * MS
    }

    #[test]
    fn the_parts_of_any_span_add_up_to_it() {
        let t = Turns::new();
        assert!(t.now().is_none() && t.between(MS, 61 * MS).unknown == 60 * MS);
        let end = turns(&t, MS, 40);
        // Ten whole turns.
        let parts = t.between(end - 60 * MS, end);
        assert_eq!((parts.mix, parts.asked, parts.over), (20 * MS, 20 * MS, 5 * MS), "{parts}");
        assert_eq!((parts.wake, parts.after, parts.unknown), (10 * MS, 5 * MS, 0), "{parts}");
        // Any other span, begun and ended anywhere, the thread gone on meanwhile.
        for (from, to) in [(11 * MS + 7, 71 * MS + 7), (end - 61 * MS - 3, end - MS - 3), (end - MS / 3, end), (end - 9, end - 9)] {
            let parts = t.between(from, to);
            assert_eq!((parts.sum(), parts.unknown), (to - from, 0), "{parts}");
        }
        // Older than what is kept: said, and still the whole span.
        turns(&t, end, 80);
        let parts = t.between(MS, 61 * MS);
        assert_eq!((parts.sum(), parts.unknown), (60 * MS, 60 * MS));
    }

    #[test]
    fn a_stop_is_named_by_where_it_fell() {
        // (`at`: which of a turn's steps the thread stood 35 ms longer in.)
        for (stopped, step) in [Step::Woke, Step::Mixes, Step::Mixed, Step::Sleeps].into_iter().enumerate() {
            let t = Turns::new();
            let mut at = turns(&t, MS, 20);
            for (i, (s, takes)) in [(Step::Woke, MS), (Step::Mixes, 2 * MS), (Step::Mixed, MS / 2), (Step::Sleeps, 2 * MS)].into_iter().enumerate() {
                t.note(s, if s == Step::Sleeps { 2 } else { 0 }, at);
                at += takes + if i == stopped { 35 * MS } else { 0 };
            }
            let parts = t.between(at - 60 * MS, at);
            assert_eq!((parts.sum(), parts.longest.0), (60 * MS, step), "{parts}");
            assert!(parts.longest.1 >= 35 * MS, "{parts}");
            // The step it is at is said to be over its time while it stands: the sleep past what was asked for.
            let now = t.now().unwrap();
            assert_eq!((now.step, at - now.due), (Step::Sleeps, if stopped == 3 { 35 * MS } else { 0 }));
            assert_eq!(t.went_on(now.index), None);
            t.note(Step::Woke, 0, at);
            assert_eq!(t.went_on(now.index), Some(at));
            let sums = t.take();
            assert_eq!((sums.long, sums.late), (1, u64::from(stopped == 3)), "{sums:?}");
            assert_eq!(sums.turn_top, 35 * MS + 5 * MS + MS / 2, "{sums:?}");
        }
    }

    #[test]
    fn a_window_s_sums_are_its_turns() {
        let t = Turns::new();
        let end = turns(&t, MS, 100);
        t.note(Step::Woke, 0, end);
        let sums = t.take();
        assert_eq!((sums.turns, sums.all), (100, 600 * MS));
        assert_eq!((sums.mix, sums.slept, sums.rest), (200 * MS, 250 * MS, 150 * MS));
        assert_eq!((sums.asked, sums.over_top, sums.rest_top, sums.long), (200 * MS, MS / 2, MS, 0));
        assert_eq!(t.take(), Sums::default());
    }

    /// The thread goes round at most some 1,000 times a second: at 1 us a turn that is 0.1 % of its time.
    #[test]
    fn a_turn_costs_next_to_nothing() {
        const N: u32 = 100_000;
        let t = Turns::new();
        let began = Instant::now();
        for _ in 0..N {
            // (The two readings are those around the sleep.)
            let slept = ns_of(Instant::now());
            t.note(Step::Sleeps, 1, slept);
            t.note(Step::Woke, 0, ns_of(Instant::now()));
            t.note(Step::Mixes, 0, slept);
            t.note(Step::Mixed, 0, slept);
        }
        let ns = began.elapsed().as_nanos() / u128::from(N);
        println!("a turn: {ns} ns");
        assert!(ns < 1_000, "{ns} ns a turn");
    }
}
