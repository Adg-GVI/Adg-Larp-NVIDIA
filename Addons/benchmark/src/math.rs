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
}
