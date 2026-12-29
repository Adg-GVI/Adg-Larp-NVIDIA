//! C3LIGHT: the order in which the camera's jitter takes its places while DLSS Ray Reconstruction makes the picture
//! (`docs/topics/lamp-shadows.md` "The checkerboard and the jitter").
//!
//! The title takes the jitter by the number of the upscaler's dispatch, modulo the count of phases (0x1428ef560 takes,
//! 0x1428ef700 counts). As it comes it never asks us: a byte of its upscaler has it work out a series of its own, `n` times
//! 0.7549 and 0.5698, in which every fourth frame lies within 0.02 of a pixel across, so four frames' pattern stands still. With
//! an order of ours [`ours`] says so and `larp_hle::rrtitle` clears that byte; the title then asks FidelityFX, here us. That
//! answers with Halton's numbers in their order. In base 2 every second one lies in the
//! left half of the pixel. The title's checkerboards (the lamps' shadow rays, the bounced light's `_CB` programs) turn with the
//! frame's number: with an even count of phases each pixel is then traced only in frames whose jitter lies in one and the same
//! half of it, and in the other half always filled from its neighbours. Ray Reconstruction averages over the phases, so it
//! never gets to see a thin or bright thing in that half by the pixel's own ray.
//!
//! `pairs`: the two of a pair of phases change places by turns (after Thue and Morse), so that both kinds of frames meet both
//! halves. Every phase still comes once a round, and each pair still has one phase in either half.
//!
//! The title's fading objects need more (`docs/topics/lamp-shadows.md` "The checkerboard and the jitter"). It draws them on 1, 2
//! or 3 pixels of each 2 x 2 (four tables at 0x146500dc0, taken by the frame's number modulo 4, 0x144e58060). In Halton's order
//! every fourth phase lies in the same quarter of the pixel's width: a fading object is then seen through each pixel only there.
//! `fours`, ours: each four of phases begins at another of its own, so every fourth frame meets all four quarters as well.
//!
//! `LARP_RR_JITTER`: `fours` or `ours` (the default), `pairs`, `title`, `alternate:<seconds>` (ours, the title's, ours, ... in one
//! run). A trial's `jitter` (0 the title's, 1 `pairs`, 2 `fours`) wins over it while the game runs.

use std::sync::OnceLock;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::time::Instant;

#[derive(Clone, Copy, PartialEq, Debug)]
enum Order {
    Ours,
    Pairs,
    Title,
    Alternate(f64),
}

impl Order {
    fn of(text: &str) -> Option<Order> {
        match text.trim() {
            "" | "ours" | "fours" | "1" | "on" => Some(Order::Ours),
            "pairs" => Some(Order::Pairs),
            "title" | "0" | "off" => Some(Order::Title),
            t => t.strip_prefix("alternate:")?.parse().ok().filter(|s| *s >= 1.0).map(Order::Alternate),
        }
    }

    /// Which order it is `seconds` after the first jitter: 0 the title's, 1 `pairs`, 2 `fours`.
    fn now(self, seconds: f64) -> usize {
        match self {
            Order::Ours => 2,
            Order::Pairs => 1,
            Order::Title => 0,
            Order::Alternate(each) => 2 * usize::from((seconds / each) as u64 % 2 == 0),
        }
    }
}

const NAMES: [&str; 3] = ["the title's", "pairs, our", "fours, our"];

/// Of `count` phases the one that comes at place `at`, both from 0: the two of a pair change places by turns.
fn pairs(at: i32, count: i32) -> i32 {
    let other = at ^ ((at >> 1).count_ones() & 1) as i32;
    if other < count { other } else { at }
}

/// Where each four of phases begins, by turns. Of all orders of these eight the one whose means lie nearest to the pixel's middle, across
/// and down, in every second and every fourth frame of 32.
const BEGINS: [i32; 8] = [0, 0, 3, 1, 2, 1, 2, 3];

/// As [`pairs`], by fours; a last four that is not whole stays as it is.
fn fours(at: i32, count: i32) -> i32 {
    let four = at >> 2;
    if (at | 3) < count { (four << 2) | ((at + BEGINS[four as usize % BEGINS.len()]) & 3) } else { at }
}

const ORDERS: [fn(i32, i32) -> i32; 3] = [|at, _| at, pairs, fours];

/// Which of [`ORDERS`] is in force now.
fn now() -> usize {
    static ORDER: OnceLock<(Order, Instant)> = OnceLock::new();
    let (order, began) = ORDER.get_or_init(|| {
        let text = std::env::var("LARP_RR_JITTER").unwrap_or_default();
        let order = Order::of(&text).unwrap_or_else(|| {
            tracing::warn!("LARP_RR_JITTER={text} is not fours, pairs, title or alternate:<seconds, 1 or more>; it is fours");
            Order::Ours
        });
        (order, Instant::now())
    });
    match crate::trial::value(crate::trial::Name::Jitter) {
        Some(v) => (v.max(0.0) as usize).min(ORDERS.len() - 1),
        None => order.now(began.elapsed().as_secs_f64()),
    }
}

/// Whether the title is to ask us for its jitter: with an order of ours, under Ray Reconstruction.
pub fn ours() -> bool {
    crate::dlss::reconstructs() && now() != 0
}

/// The phase, from 0, of the upscaler's dispatch `index`, whose rounds have `count` (above 0).
pub(crate) fn taken(index: i32, count: i32) -> i32 {
    // The turn under way (0: none yet), and how many jitters had another phase than Halton's order gives.
    static TURN: AtomicU64 = AtomicU64::new(0);
    static MOVED: AtomicU64 = AtomicU64::new(0);
    let at = index.rem_euclid(count);
    if !crate::dlss::reconstructs() {
        return at;
    }
    let now = now();
    let taken = ORDERS[now](at, count);
    let moved = MOVED.fetch_add(u64::from(taken != at), Relaxed);
    let turn = 1 + now as u64;
    if TURN.swap(turn, Relaxed) != turn {
        tracing::info!(count, moved, "the jitter's phases under Ray Reconstruction: {} order", NAMES[now]);
    }
    taken
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_order_is_ours_unless_asked() {
        assert_eq!(["", "ours", "fours"].map(Order::of), [Some(Order::Ours); 3]);
        assert_eq!(Order::of("pairs"), Some(Order::Pairs));
        assert_eq!([" title ", "alternate:8"].map(Order::of), [Some(Order::Title), Some(Order::Alternate(8.0))]);
        assert_eq!(["alternate:", "alternate:0.2", "both"].map(Order::of), [None; 3]);
        assert_eq!([0.0, 7.9, 8.1, 16.1].map(|s| Order::Alternate(8.0).now(s)), [2, 2, 0, 2]);
        assert_eq!([Order::Title, Order::Pairs, Order::Ours].map(|o| o.now(0.0)), [0, 1, 2]);
    }

    /// Halton's number in base 2: where in the pixel's width phase `phase` lies.
    fn across(phase: i32) -> f64 {
        let (mut rest, mut part, mut sum) = (phase + 1, 0.5, 0.0);
        while rest > 0 {
            sum += part * f64::from(rest % 2);
            rest /= 2;
            part /= 2.0;
        }
        sum
    }

    #[test]
    fn every_phase_comes_once_and_both_kinds_of_frames_meet_both_halves() {
        for (count, order) in [18, 23, 32, 33, 72].into_iter().flat_map(|count| ORDERS.map(|order| (count, order))) {
            let mut all: Vec<i32> = (0..count).map(|i| order(i, count)).collect();
            all.sort_unstable();
            assert_eq!(all, (0..count).collect::<Vec<_>>(), "{count}");
        }
        for count in [18, 32, 72] {
            for kind in 0..2 {
                let left = |order: fn(i32, i32) -> i32| {
                    (0..count).filter(|i| i % 2 == kind && across(order(*i, count)) < 0.5).count() as f64 / f64::from(count / 2)
                };
                assert_eq!(left(|at, _| at), f64::from(kind), "{count}: the title's order has one half for each kind");
                for order in [pairs, fours] {
                    assert!((0.4..=0.6).contains(&left(order)), "{count}, {kind}: {}", left(order));
                }
            }
            for order in [pairs, fours] {
                for i in (0..count).step_by(2) {
                    assert_ne!(across(order(i, count)) < 0.5, across(order(i + 1, count)) < 0.5, "{count}: {i} and the next");
                }
            }
        }
    }

    /// How many quarters of the pixel's width the phases of every fourth frame from `first` on reach.
    fn quarters(order: fn(i32, i32) -> i32, first: usize, count: i32) -> usize {
        let mut met = [false; 4];
        for i in (first as i32..count).step_by(4) {
            met[(across(order(i, count)) * 4.0) as usize] = true;
        }
        met.iter().filter(|m| **m).count()
    }

    #[test]
    fn a_fading_object_is_seen_through_the_whole_pixel() {
        for (count, first) in [32, 72].into_iter().flat_map(|count| [0, 1, 2, 3].map(|first| (count, first))) {
            assert_eq!(ORDERS.map(|order| quarters(order, first, count)), [1, 2, 4], "{count}, from {first}");
        }
    }
}
