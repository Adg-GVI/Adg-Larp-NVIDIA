//! C3DROPIT (`cpu`): where a worker's time in a request goes, for the line of
//! [`dropit_cpu`](super::super::dropit_cpu), in release builds too ([`stats`]
//! counts in diagnostics builds only). Each stretch is charged to the phase
//! it is in when it ends, as [`stats`] does, and goes into the line's counts
//! when the request has ended, all of them together. Nothing is asked, not the clock
//! either, in a run without the cuts.
//!
//! [`stats`]: super::stats

use std::cell::Cell;
use std::time::Instant;

use super::super::dropit_cpu::{self, Count, counted};
use super::stats::{Phase, Served};

#[derive(Clone, Copy)]
enum In {
    Phase(Phase),
    Landed,
    Outside,
}

thread_local! {
    /// The phase this worker is in and since when; `None` outside a counted
    /// request.
    static NOW: Cell<Option<(In, Instant)>> = const { Cell::new(None) };
    /// When the request under way began.
    static BEGAN: Cell<Option<Instant>> = const { Cell::new(None) };
    /// Its time in each of [`PHASES`] so far.
    static SPENT: Cell<[u64; PHASES.len()]> = const { Cell::new([0; PHASES.len()]) };
}

const PHASES: [Count; 7] = [
    Count::ReadNs,
    Count::InflateNs,
    Count::UnpackNs,
    Count::WriteNs,
    Count::StoreNs,
    Count::LandedNs,
    Count::OutsideNs,
];

/// Charges the stretch that ends now and goes into `next`; what it was in.
fn boundary(next: In) -> Option<In> {
    let (was, since) = NOW.get()?;
    let now = Instant::now();
    charge(was, now.duration_since(since).as_nanos() as u64);
    NOW.set(Some((next, now)));
    Some(was)
}

fn charge(what: In, ns: u64) {
    let phase = match what {
        In::Phase(Phase::Read) => 0,
        In::Phase(Phase::Inflate) => 1,
        In::Phase(Phase::Unpack) => 2,
        In::Phase(Phase::Write) => 3,
        In::Phase(Phase::Store) => 4,
        In::Landed => 5,
        In::Outside => 6,
    };
    let mut spent = SPENT.get();
    spent[phase] += ns;
    SPENT.set(spent);
}

/// A worker begins a request.
pub(super) fn begins() {
    if counted() {
        let now = Instant::now();
        BEGAN.set(Some(now));
        SPENT.set([0; PHASES.len()]);
        NOW.set(Some((In::Outside, now)));
    }
}

/// Runs `f` in `phase`; a phase inside it takes its own stretch.
pub(super) fn timed<T>(phase: Phase, f: impl FnOnce() -> T) -> T {
    let outer = boundary(In::Phase(phase));
    let result = f();
    if let Some(outer) = outer {
        boundary(outer);
    }
    result
}

/// Runs `f`, what completes a texture's buffer (detiling, its copies).
pub(super) fn landed(f: impl FnOnce()) {
    boundary(In::Landed);
    f();
    boundary(In::Outside);
}

/// The worker has run its request.
pub(super) fn ended(served: Served) {
    let (Some((was, since)), Some(began)) = (NOW.take(), BEGAN.take()) else { return };
    let now = Instant::now();
    charge(was, now.duration_since(since).as_nanos() as u64);
    let how = match served {
        Served::Plain => Count::Plain,
        Served::Decoded => Count::Decoded,
        Served::Stored => Count::Stored,
        Served::Failed => Count::Failed,
    };
    let spent = SPENT.get();
    let mut counts = [(how, 1); PHASES.len() + 2];
    counts[1] = (Count::BusyNs, now.duration_since(began).as_nanos() as u64);
    for ((count, phase), ns) in counts[2..].iter_mut().zip(PHASES).zip(spent) {
        *count = (phase, ns);
    }
    dropit_cpu::request(&counts);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A request's phases, one inside another, make up its whole time.
    #[test]
    fn the_phases_make_up_the_request() {
        let began = Instant::now();
        NOW.set(Some((In::Outside, began)));
        SPENT.set([0; PHASES.len()]);
        timed(Phase::Write, || timed(Phase::Read, || std::thread::sleep(std::time::Duration::from_millis(2))));
        landed(|| ());
        let (was, since) = NOW.take().unwrap();
        let now = Instant::now();
        charge(was, now.duration_since(since).as_nanos() as u64);
        let (spent, whole) = (SPENT.get(), now.duration_since(began).as_nanos() as u64);
        assert!(spent[0] >= 2_000_000 && spent.iter().sum::<u64>().abs_diff(whole) < 1000, "{spent:?} of {whole}");
    }
}
