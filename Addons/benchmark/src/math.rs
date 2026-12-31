//! Vectors, headings and rotations in the game's convention: x east, y north, z up, metres; a heading
//! is in radians, counter-clockwise from north, its forward vector `(-sin h, cos h, 0)`.
//!
//! Ported from Z-ROX's `zrox-rt` `math.rs` (GPL-3.0-or-later, by KLVS and the Z-ROX contributors):
//! whoever reuses this credits "KLVS and Z-ROX".

use std::f32::consts::{PI, TAU};
use std::ops::{Add, Mul, Neg, Sub};

/// A position or direction in the world, m.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Vec3 {
    pub x: f32,
    pub y: f32,
    pub z: f32,
}

impl Vec3 {
    pub const ZERO: Vec3 = Vec3::new(0.0, 0.0, 0.0);
    pub const UP: Vec3 = Vec3::new(0.0, 0.0, 1.0);

    pub const fn new(x: f32, y: f32, z: f32) -> Self {
        Self { x, y, z }
    }

    pub fn dot(self, o: Vec3) -> f32 {
        self.x * o.x + self.y * o.y + self.z * o.z
    }

    pub fn length(self) -> f32 {
        self.dot(self).sqrt()
    }

    pub fn is_finite(self) -> bool {
        self.x.is_finite() && self.y.is_finite() && self.z.is_finite()
    }
}

impl Add for Vec3 {
    type Output = Vec3;
    fn add(self, o: Vec3) -> Vec3 {
        Vec3::new(self.x + o.x, self.y + o.y, self.z + o.z)
    }
}

impl Sub for Vec3 {
    type Output = Vec3;
    fn sub(self, o: Vec3) -> Vec3 {
        Vec3::new(self.x - o.x, self.y - o.y, self.z - o.z)
    }
}

impl Mul<f32> for Vec3 {
    type Output = Vec3;
    fn mul(self, k: f32) -> Vec3 {
        Vec3::new(self.x * k, self.y * k, self.z * k)
    }
}

impl Neg for Vec3 {
    type Output = Vec3;
    fn neg(self) -> Vec3 {
        Vec3::new(-self.x, -self.y, -self.z)
    }
}

/// `a` in `(-pi, pi]` (0 for what is no number).
pub fn wrap_angle(a: f32) -> f32 {
    if !a.is_finite() {
        return 0.0;
    }
    let a = a % TAU;
    if a <= -PI {
        a + TAU
    } else if a > PI {
        a - TAU
    } else {
        a
    }
}

/// The level forward vector of a heading.
pub fn forward(heading: f32) -> Vec3 {
    Vec3::new(-heading.sin(), heading.cos(), 0.0)
}

/// The heading of a direction (its z is ignored).
pub fn heading_of(d: Vec3) -> f32 {
    wrap_angle((-d.x).atan2(d.y))
}

/// An orientation in radians: `pitch` (nose up), `roll` (right side down), `yaw` (the heading).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rotation {
    pub pitch: f32,
    pub roll: f32,
    pub yaw: f32,
}

/// As a quaternion (w, x, y, z): rolled about the way ahead (y), then pitched about the right (x), then
/// turned about up (z), the game's rotation order 2.
fn quaternion(r: Rotation) -> [f32; 4] {
    let ((sp, cp), (sr, cr), (sy, cy)) = ((r.pitch * 0.5).sin_cos(), (r.roll * 0.5).sin_cos(), (r.yaw * 0.5).sin_cos());
    let (w, x, y, z) = (cy * cp, cy * sp, sy * sp, sy * cp);
    [w * cr - y * sr, x * cr - z * sr, y * cr + w * sr, z * cr + x * sr]
}

/// From `a` (`u` 0) to `b` (`u` 1) as the game turns a camera that blends into another (C3GLIDE): round
/// the one axis between the two, the short way, evenly. Where both the heading and the pitch change, the
/// view tilts on the way, and lies elsewhere than half of each angle would put it.
pub fn blend(a: Rotation, b: Rotation, u: f32) -> Rotation {
    let (p, mut q) = (quaternion(a), quaternion(b));
    let mut d: f32 = p.iter().zip(&q).map(|(p, q)| p * q).sum();
    if d < 0.0 {
        q = q.map(|v| -v);
        d = -d;
    }
    let angle = d.min(1.0).acos();
    // (Hardly a turn: evenly along the line, the same to the last digits.)
    let (k, l) = if angle < 1e-3 { (1.0 - u, u) } else { (((1.0 - u) * angle).sin() / angle.sin(), (u * angle).sin() / angle.sin()) };
    let m: [f32; 4] = std::array::from_fn(|i| p[i] * k + q[i] * l);
    let n = m.iter().map(|v| v * v).sum::<f32>().sqrt();
    let [w, x, y, z] = m.map(|v| v / n);
    let ahead = Vec3::new(2.0 * (x * y - w * z), 1.0 - 2.0 * (x * x + z * z), 2.0 * (y * z + w * x));
    Rotation {
        pitch: ahead.z.clamp(-1.0, 1.0).asin(),
        roll: (2.0 * (w * y - x * z)).atan2(1.0 - 2.0 * (x * x + y * y)),
        yaw: heading_of(ahead),
    }
}

/// The rotation (no roll) that looks from `from` towards `to`.
pub fn look_rotation(from: Vec3, to: Vec3) -> Rotation {
    let d = to - from;
    let flat = (d.x * d.x + d.y * d.y).sqrt();
    Rotation { pitch: d.z.atan2(flat), roll: 0.0, yaw: if flat > 1e-6 { heading_of(d) } else { 0.0 } }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f32::consts::{FRAC_PI_2, FRAC_PI_4};

    fn close(a: f32, b: f32) -> bool {
        (a - b).abs() < 1e-5
    }

    #[test]
    fn headings_turn_counter_clockwise_from_north() {
        for h in [0.0, 0.5, FRAC_PI_2, -2.0, PI] {
            assert!(close(wrap_angle(heading_of(forward(h)) - h), 0.0), "{h}");
        }
        assert!(close(heading_of(Vec3::new(0.0, 1.0, 0.0)), 0.0));
        assert!(close(heading_of(Vec3::new(-1.0, 0.0, 0.0)), FRAC_PI_2));
        assert!(close(wrap_angle(TAU + 0.5), 0.5));
        assert!(close(wrap_angle(-PI - 0.5), PI - 0.5));
        assert_eq!(wrap_angle(f32::NAN), 0.0);
    }

    #[test]
    fn looking_at_a_point_turns_and_tilts_towards_it() {
        let r = look_rotation(Vec3::new(1.0, 1.0, 1.0), Vec3::new(1.0, 5.0, 5.0));
        assert!(close(r.yaw, 0.0) && close(r.pitch, FRAC_PI_4) && r.roll == 0.0);
        let r = look_rotation(Vec3::new(0.0, 0.0, 10.0), Vec3::ZERO);
        assert!(close(r.pitch, -FRAC_PI_2));
    }

    #[test]
    fn a_blend_turns_as_the_game_turns_it() {
        // (from, to, how far, what the title's own blend gives: its function run on these angles, 2026-12-30.)
        let r = |pitch, roll, yaw| Rotation { pitch, roll, yaw };
        for (a, b, u, title) in [
            (r(-0.1, 0.0, -0.3), r(-0.6, 0.0, 1.1), 0.25, r(-0.2162, -0.0695, 0.0317)),
            (r(0.0, 0.0, -0.35), r(-0.78, 0.0, 1.9), 0.6, r(-0.4735, -0.2664, 0.8862)),
            (r(-0.4, 0.05, 2.9), r(-0.75, 0.0, -2.6), 0.25, r(-0.4826, 0.0093, 3.0833)),
            (r(-0.4, 0.05, 2.9), r(-0.75, 0.0, -2.6), 0.6, r(-0.6065, -0.0194, -2.9336)),
            (r(-0.1, 0.0, -0.3), r(-0.6, 0.0, 1.1), 1.0, r(-0.6, 0.0, 1.1)),
            (r(-0.1, 0.0, 0.3), r(-0.1, 0.0, 0.3), 0.5, r(-0.1, 0.0, 0.3)),
        ] {
            let k = blend(a, b, u);
            let off = (k.pitch - title.pitch).abs().max((k.roll - title.roll).abs()).max(wrap_angle(k.yaw - title.yaw).abs());
            assert!(off < 1e-4, "{a:?} to {b:?} at {u}: {k:?}, the title {title:?}");
        }
    }
}
