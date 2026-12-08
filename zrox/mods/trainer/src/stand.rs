//! The benchmark camera kept out of vehicles (docs/topics/benchmark-world.md "Real and clean", "Out of
//! vehicles"): the geometry, with no game in it (tests below). `bench.rs` measures each vehicle near
//! the camera's path with the title's line probe and removes the ones the camera would stand or fly
//! in.
//!
//! Run c3bench7 (real world, 2026-12-06) had the camera inside a parked vehicle in 5 of 30 shots
//! (suburbs-north settle and look in a truck, hamlet look in a van's cab, stone-hills settle and look
//! in an RV; c3bench4 the same at hamlet and stone-hills): the game parks vehicles where the fixed
//! camera stands, and frames drawn from inside one draw little.
//!
//! A vehicle's box: its axes (the entity's right, forward and up), and how far its body reaches
//! along each from its origin, measured by probes from outside towards the origin (each probe's hit
//! on that vehicle gives one reach; [`Reach::from_hits`]). Below the origin a fixed
//! [`BELOW_M`] (the ground). A moving vehicle's box moves at its velocity (the route's look ahead).

use alloc::vec::Vec;

use zrox::Vec3;

/// How far a vehicle's body reaches from its origin along its axes, m.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Reach {
    pub front: f32,
    pub back: f32,
    pub right: f32,
    pub left: f32,
    pub top: f32,
}

/// A reach no probe measured: a car's (an RV or a truck is larger: the run's `measured=` counts say
/// how often this stood in).
pub const DEFAULT_REACH: Reach = Reach { front: 2.6, back: 2.6, right: 1.1, left: 1.1, top: 1.8 };
/// The box reaches this far below the origin, m (the ground; the camera is never lower).
pub const BELOW_M: f32 = 1.5;
/// A vehicle is removed when the camera's point lies within this of its box, m (the camera's near
/// plane and the body's curves) ...
pub const CLEAR_MARGIN_M: f32 = 0.5;
/// ... over its roof at most this (the near plane: the camera at 2 m over the ground passing over an
/// SUV's roof is not in it) ...
pub const TOP_MARGIN_M: f32 = 0.15;
/// ... and the camera counts as inside one within its box itself (the counter: 0 m).
pub const INSIDE_MARGIN_M: f32 = 0.0;
/// The path is looked at this far ahead of the plan's time, s (more than the hook's gaps, 0.2-0.8 s,
/// and a route glide's 2.5 s) ...
pub const AHEAD_S: f32 = 2.5;
/// ... at points this far apart, s (2 m at the route's 20 m/s: a car crossing the path is 1.8 m wide
/// plus the margin on both sides).
pub const STEP_S: f32 = 0.1;
/// A vehicle is looked at (measured) when its origin, where it will be, lies within this of a point
/// of the path, horizontally, m (half a 12 m bus and the margin) ...
pub const NEAR_M: f32 = 8.0;
/// ... and within this up or down, m.
pub const NEAR_UP_M: f32 = 6.0;
/// The measuring probes start this far out from the origin, m.
pub const PROBE_M: f32 = 15.0;
/// ... at these heights over the origin along its up, m (the horizontal ones: the body, the cab).
pub const PROBE_HEIGHTS: [f32; 3] = [-0.3, 0.4, 1.2];
/// ... and the top's from above at these shares of the front and back reach along the forward axis
/// (a pickup's cab is higher than its bed, a dump truck's bed than its cab).
pub const TOP_AT: [f32; 3] = [-0.6, 0.0, 0.6];
/// Probes per vehicle: each horizontal axis at each height, and the tops.
pub const PROBES: u32 = (4 * PROBE_HEIGHTS.len() + TOP_AT.len()) as u32;

impl Reach {
    /// The reach from probe hits (each the distance along its axis from the origin to where the
    /// probe hit this vehicle, `None` where it hit nothing of it): the farthest on each axis, the
    /// default where none hit. Also how many probes hit it.
    pub fn from_hits(front: &[Option<f32>], back: &[Option<f32>], right: &[Option<f32>], left: &[Option<f32>], top: &[Option<f32>]) -> (Reach, u32) {
        let mut n = 0u32;
        let mut far = |hits: &[Option<f32>], default: f32| {
            let got: Vec<f32> = hits.iter().flatten().copied().filter(|d| d.is_finite() && *d > 0.0 && *d < PROBE_M).collect();
            n += got.len() as u32;
            got.into_iter().fold(None, |a: Option<f32>, d| Some(a.map_or(d, |a| a.max(d)))).unwrap_or(default)
        };
        let r = Reach {
            front: far(front, DEFAULT_REACH.front),
            back: far(back, DEFAULT_REACH.back),
            right: far(right, DEFAULT_REACH.right),
            left: far(left, DEFAULT_REACH.left),
            top: far(top, DEFAULT_REACH.top),
        };
        (r, n)
    }
}

/// A vehicle's box now, and its velocity.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct VehBox {
    pub origin: Vec3,
    /// The entity's axes in world space (unit length).
    pub right: Vec3,
    pub forward: Vec3,
    pub up: Vec3,
    pub reach: Reach,
    /// m/s (zero when parked or unknown).
    pub velocity: Vec3,
}

impl VehBox {
    /// Where the origin is `dt` s from now.
    pub fn origin_at(&self, dt: f32) -> Vec3 {
        self.origin + self.velocity * dt
    }

    /// Whether `p` lies within `margin` m of the box `dt` s from now (over its roof within
    /// [`TOP_MARGIN_M`] at most).
    pub fn contains(&self, p: Vec3, dt: f32, margin: f32) -> bool {
        let d = p - self.origin_at(dt);
        let (x, y, z) = (d.dot(self.right), d.dot(self.forward), d.dot(self.up));
        let r = self.reach;
        x <= r.right + margin
            && -x <= r.left + margin
            && y <= r.front + margin
            && -y <= r.back + margin
            && z <= r.top + margin.min(TOP_MARGIN_M)
            && -z <= BELOW_M + margin
    }

    /// The box's length, width and height, m.
    pub fn size(&self) -> (f32, f32, f32) {
        let r = self.reach;
        (r.front + r.back, r.right + r.left, r.top + BELOW_M)
    }
}

/// Whether a vehicle at `origin` moving at `velocity` comes near enough to one of `points`
/// (`(dt, point)`) to be measured.
pub fn near(origin: Vec3, velocity: Vec3, points: &[(f32, Vec3)]) -> bool {
    points.iter().any(|&(dt, p)| {
        let o = origin + velocity * dt;
        let (dx, dy) = (p.x - o.x, p.y - o.y);
        dx * dx + dy * dy <= NEAR_M * NEAR_M && (p.z - o.z).abs() <= NEAR_UP_M
    })
}

/// The first of `points` (`(dt, point)`) inside `b` within `margin`.
pub fn first_inside(b: &VehBox, points: &[(f32, Vec3)], margin: f32) -> Option<usize> {
    points.iter().position(|&(dt, p)| b.contains(p, dt, margin))
}

/// The camera's planned points from `t` to `t + ahead` s into a phase of `secs` s, every [`STEP_S`]
/// (and its end), as `(s from now, point)`; `pose` gives the planned point at a time.
pub fn path_ahead(t: f32, secs: f32, ahead: f32, pose: impl Fn(f32) -> Vec3) -> Vec<(f32, Vec3)> {
    let until = (t + ahead).min(secs).max(t);
    let mut out = Vec::new();
    let mut k = 0u32;
    loop {
        let tk = t + k as f32 * STEP_S;
        if tk >= until {
            out.push((until - t, pose(until)));
            break;
        }
        out.push((tk - t, pose(tk)));
        k += 1;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloc::vec;

    /// An upright entity's rows right, forward, up (as zrox-rt's `math::basis`).
    fn turned(heading: f32) -> (Vec3, Vec3, Vec3) {
        let f = zrox::forward(heading);
        (Vec3::new(f.y, -f.x, 0.0), f, Vec3::UP)
    }

    fn rv(origin: Vec3, heading: f32) -> VehBox {
        let (right, forward, up) = turned(heading);
        VehBox { origin, right, forward, up, reach: Reach { front: 4.5, back: 3.5, right: 1.3, left: 1.3, top: 2.4 }, velocity: Vec3::ZERO }
    }

    #[test]
    fn a_point_in_the_body_is_inside_and_one_beside_it_is_not() {
        let b = rv(Vec3::new(100.0, 200.0, 10.0), 0.0);
        // The camera 2 m over the ground (the origin about 0.5 m up): in the RV.
        assert!(b.contains(Vec3::new(100.0, 201.0, 11.5), 0.0, 0.0));
        assert!(b.contains(Vec3::new(100.0, 196.6, 11.5), 0.0, 0.0), "the back end");
        // 2 m to the side of a 1.3 m half width: outside, also with the clearing margin.
        assert!(!b.contains(Vec3::new(103.3, 200.0, 11.5), 0.0, CLEAR_MARGIN_M));
        // Within the margin of its side: cleared, not counted as inside.
        assert!(b.contains(Vec3::new(101.6, 200.0, 11.5), 0.0, CLEAR_MARGIN_M));
        assert!(!b.contains(Vec3::new(101.6, 200.0, 11.5), 0.0, INSIDE_MARGIN_M));
        // Over its roof the margin is the near plane's: 0.1 m over it cleared, 0.3 m not.
        assert!(b.contains(Vec3::new(100.0, 200.0, 12.5), 0.0, CLEAR_MARGIN_M));
        assert!(!b.contains(Vec3::new(100.0, 200.0, 12.7), 0.0, CLEAR_MARGIN_M));
        // Above its roof, and under the ground.
        assert!(!b.contains(Vec3::new(100.0, 200.0, 13.5), 0.0, CLEAR_MARGIN_M));
        assert!(!b.contains(Vec3::new(100.0, 200.0, 7.5), 0.0, CLEAR_MARGIN_M));
    }

    #[test]
    fn the_box_turns_with_the_vehicle() {
        // Heading a quarter turn: its length lies along x, not y.
        let b = rv(Vec3::ZERO, core::f32::consts::FRAC_PI_2);
        let along = b.forward * 4.0;
        assert!(b.contains(along, 0.0, 0.0));
        assert!(!b.contains(b.right * 4.0, 0.0, CLEAR_MARGIN_M));
        // Its length is along x or -x (heading pi/2 is west or east, whichever the game's is).
        assert!(along.x.abs() > 3.9 && along.y.abs() < 1e-3);
        let (l, w, h) = b.size();
        assert!((l - 8.0).abs() < 1e-4 && (w - 2.6).abs() < 1e-4 && (h - (2.4 + BELOW_M)).abs() < 1e-4);
    }

    #[test]
    fn a_moving_vehicle_is_met_where_it_will_be() {
        // A truck 30 m behind a point on the path, at 15 m/s along it: there in 2 s.
        let mut b = rv(Vec3::new(0.0, -30.0, 0.0), 0.0);
        b.velocity = b.forward * 15.0;
        let p = Vec3::new(0.0, 0.0, 1.5);
        assert!(!b.contains(p, 0.0, CLEAR_MARGIN_M));
        assert!(b.contains(p, 2.0, CLEAR_MARGIN_M));
        assert!(near(b.origin, b.velocity, &[(2.0, p)]));
        assert!(!near(b.origin, b.velocity, &[(0.0, p)]));
        assert_eq!(first_inside(&b, &[(0.0, p), (1.0, p), (2.0, p)], CLEAR_MARGIN_M), Some(2));
    }

    #[test]
    fn the_reach_is_the_farthest_hit_and_the_default_where_none_hit() {
        let (r, n) = Reach::from_hits(
            &[Some(4.1), None, Some(4.4)],
            &[Some(3.0), Some(3.2), None],
            &[None, None, None],
            &[Some(1.2), None, None],
            &[Some(2.0), Some(2.9), None],
        );
        assert_eq!(r, Reach { front: 4.4, back: 3.2, right: DEFAULT_REACH.right, left: 1.2, top: 2.9 });
        assert_eq!(n, 7);
        // A probe's hit past its own start, or none, counts as no hit.
        let (r, n) = Reach::from_hits(&[Some(PROBE_M + 1.0)], &[Some(-0.5)], &[], &[], &[]);
        assert_eq!((r, n), (DEFAULT_REACH, 0));
        assert_eq!(PROBES, 15);
    }

    #[test]
    fn the_path_ahead_is_sampled_to_its_end() {
        // A straight path at 20 m/s: points every 2 m from now to 2.5 s on.
        let pts = path_ahead(1.0, 25.0, AHEAD_S, |t| Vec3::new(0.0, 20.0 * t, 0.0));
        assert_eq!(pts.first().unwrap().0, 0.0);
        assert!((pts.last().unwrap().0 - AHEAD_S).abs() < 1e-4);
        assert!(pts.windows(2).all(|w| (w[1].1 - w[0].1).length() <= 20.0 * STEP_S + 1e-3));
        // Near the phase's end: held at the end.
        let pts = path_ahead(24.0, 25.0, AHEAD_S, |t| Vec3::new(0.0, 20.0 * t, 0.0));
        assert!((pts.last().unwrap().1.y - 500.0).abs() < 1e-3);
        // A still phase (settle, look): one point, also at its last moment.
        let pts = path_ahead(5.0, 5.0, AHEAD_S, |_| Vec3::new(1.0, 2.0, 3.0));
        assert_eq!(pts, vec![(0.0, Vec3::new(1.0, 2.0, 3.0))]);
        // A car parked across the path 30 m on is met by the samples (none of its 2.8 m skipped).
        let car = VehBox { origin: Vec3::new(0.0, 50.0, 0.0), right: Vec3::new(0.0, 1.0, 0.0), forward: Vec3::new(-1.0, 0.0, 0.0), up: Vec3::UP, reach: DEFAULT_REACH, velocity: Vec3::ZERO };
        let pts = path_ahead(1.0, 25.0, AHEAD_S, |t| Vec3::new(0.0, 20.0 * t, 1.0));
        assert!(first_inside(&car, &pts, INSIDE_MARGIN_M).is_some());
    }
}
