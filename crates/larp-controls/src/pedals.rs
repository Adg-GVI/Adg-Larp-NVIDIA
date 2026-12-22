//! CGBJ C3FPV: the keyboard's gas and brake through a gearbox of ours (docs/topics/fpv.md "Manual
//! gears"). A pad's triggers are changed before the title gets them; a key's press becomes the
//! action's value inside the title (S is the title's own binding, W the engine's), so here the
//! values are changed where the title reads them ([`crate::hooks`] `row`): what it would have read
//! goes to the route, and the title gets the route's answer instead.

use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering};

/// Brake and gas pressed to the brake and gas the title gets; `None`: as pressed.
pub type Route = fn(f32, f32) -> Option<(f32, f32)>;

static ROUTE: OnceLock<Route> = OnceLock::new();

/// The actions: the brakes, then the gases.
pub(crate) const ACTIONS: [&str; 4] = ["VEH_BRAKE", "VEH_CAR_BRAKE", "VEH_ACCELERATE", "VEH_CAR_ACCELERATE"];

struct Pedal {
    /// The action's state in the title (0: none).
    state: AtomicUsize,
    /// What the keys gave it, and whether the title read it since the last tick.
    pressed: AtomicU32,
    read: AtomicBool,
    /// What the title got, this tick and the last; NaN: not routed.
    now: AtomicU32,
    before: AtomicU32,
}

const NOT: u32 = f32::NAN.to_bits();
static PEDALS: [Pedal; 4] = [const {
    Pedal {
        state: AtomicUsize::new(0),
        pressed: AtomicU32::new(0),
        read: AtomicBool::new(false),
        now: AtomicU32::new(NOT),
        before: AtomicU32::new(NOT),
    }
}; 4];

pub fn set_route(route: Route) {
    let _ = ROUTE.set(route);
}

pub(crate) fn routed() -> bool {
    ROUTE.get().is_some()
}

/// The actions' states from now on, [`ACTIONS`]' order (all 0 while a pad is played with).
pub(crate) fn set_states(states: [usize; 4]) {
    for (pedal, state) in PEDALS.iter().zip(states) {
        pedal.state.store(state, Ordering::Relaxed);
    }
}

/// Once a frame of the title's input.
pub(crate) fn tick() {
    for p in &PEDALS {
        if !p.read.swap(false, Ordering::Relaxed) {
            p.pressed.store(0, Ordering::Relaxed);
        }
        p.before.store(p.now.swap(NOT, Ordering::Relaxed), Ordering::Relaxed);
    }
}

fn find(state: usize) -> Option<usize> {
    PEDALS.iter().position(|p| state != 0 && p.state.load(Ordering::Relaxed) == state)
}

/// Whether `state` is a pedal's.
pub(crate) fn is(state: usize) -> bool {
    find(state).is_some()
}

/// What the title reads for the pedal at `state` (now, a frame before) where the keys give
/// `pressed`; `None`: what they give.
pub(crate) fn read(state: usize, pressed: f32) -> Option<(f32, f32)> {
    let i = find(state)?;
    let route = ROUTE.get()?;
    PEDALS[i].pressed.store(pressed.to_bits(), Ordering::Relaxed);
    PEDALS[i].read.store(true, Ordering::Relaxed);
    let of = |i: usize| f32::from_bits(PEDALS[i].pressed.load(Ordering::Relaxed));
    let (brake, gas) = route(of(0).max(of(1)), of(2).max(of(3)))?;
    let now = if i < 2 { brake } else { gas };
    PEDALS[i].now.store(now.to_bits(), Ordering::Relaxed);
    let before = f32::from_bits(PEDALS[i].before.load(Ordering::Relaxed));
    Some((now, if before.is_nan() { now } else { before }))
}

/// Whether the routed pedal at `state` counts as pressed; `None`: not routed.
pub(crate) fn down(state: usize) -> Option<bool> {
    let p = &PEDALS[find(state)?];
    let bits = [&p.now, &p.before].map(|v| f32::from_bits(v.load(Ordering::Relaxed)));
    bits.into_iter().find(|v| !v.is_nan()).map(|v| v > 0.5)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Reverse: the brake drives, the gas brakes.
    fn swapped(brake: f32, gas: f32) -> Option<(f32, f32)> {
        (brake + gas > 0.0).then_some((gas, brake))
    }

    #[test]
    fn a_routed_pedal_reads_the_other_one() {
        set_route(swapped);
        set_states([0x10, 0x20, 0x30, 0x40]);
        assert_eq!(read(0x99, 1.0), None);
        assert_eq!(read(0x20, 0.0), None, "nothing pressed: as it is");
        assert_eq!(read(0x40, 1.0), Some((0.0, 0.0)));
        assert_eq!(read(0x20, 0.0), Some((1.0, 1.0)));
        assert_eq!((down(0x20), down(0x40), down(0x10)), (Some(true), Some(false), None));
        tick();
        assert_eq!(read(0x40, 0.0), None, "let go");
        tick();
        tick();
        assert_eq!(down(0x20), None);
        set_states([0; 4]);
        assert!(!is(0) && !is(0x20));
    }
}
