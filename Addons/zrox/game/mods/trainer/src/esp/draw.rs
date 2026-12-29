//! ESP drawing, pure logic (no game calls; everything here is unit-tested): projecting world points
//! with the view the last frame was drawn from, boxes from bounds, clipping, picking the nearest
//! targets, labels, and the compact draw list the overlay movie (`esp.gfx`) draws.
//!
//! The draw list is one shape per line, `colour,alpha,thickness,x0,y0,x1,y1[,...]` (colour 0xRRGGBB
//! as a decimal number, alpha 0..100, thickness in stage pixels, 0 = filled polygon), points in the
//! movie's stage pixels: the UI pixels, top left (0, 0).

use alloc::string::String;
use alloc::vec::Vec;
use core::fmt::Write;

use zrox::{look_direction, Rotation, Vec3};

use super::font;

/// Points nearer the camera than this (metres, along its view) are not projected.
pub const NEAR: f32 = 0.1;

/// The stage size used when the game's UI size is not known.
pub const DEFAULT_SIZE: (f32, f32) = (1920.0, 1080.0);

/// `(sin a, cos a)`, from the library's direction maths (the mod has no float library of its own).
pub fn sin_cos(a: f32) -> (f32, f32) {
    let d = look_direction(Rotation { pitch: a, roll: 0.0, yaw: 0.0 });
    (d.z, d.y)
}

pub fn cross(a: Vec3, b: Vec3) -> Vec3 {
    Vec3::new(a.y * b.z - a.z * b.y, a.z * b.x - a.x * b.z, a.x * b.y - a.y * b.x)
}

/// A point on screen, stage pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pt {
    pub x: f32,
    pub y: f32,
}

impl Pt {
    pub const fn new(x: f32, y: f32) -> Self {
        Self { x, y }
    }
}

/// A screen rectangle, `x0 <= x1`, `y0 <= y1`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rect {
    pub x0: f32,
    pub y0: f32,
    pub x1: f32,
    pub y1: f32,
}

impl Rect {
    pub fn around(points: &[Pt]) -> Option<Rect> {
        let first = points.first()?;
        let mut r = Rect { x0: first.x, y0: first.y, x1: first.x, y1: first.y };
        for p in &points[1..] {
            r.x0 = r.x0.min(p.x);
            r.y0 = r.y0.min(p.y);
            r.x1 = r.x1.max(p.x);
            r.y1 = r.y1.max(p.y);
        }
        Some(r)
    }

    pub fn width(&self) -> f32 {
        self.x1 - self.x0
    }

    pub fn height(&self) -> f32 {
        self.y1 - self.y0
    }

    /// The part on a `w` x `h` screen; `None` when it is all off screen.
    pub fn clip(self, w: f32, h: f32) -> Option<Rect> {
        let r = Rect { x0: self.x0.max(0.0), y0: self.y0.max(0.0), x1: self.x1.min(w), y1: self.y1.min(h) };
        (r.x0 < r.x1 && r.y0 < r.y1).then_some(r)
    }

    /// Grown by `m` pixels on every side.
    pub fn grow(self, m: f32) -> Rect {
        Rect { x0: self.x0 - m, y0: self.y0 - m, x1: self.x1 + m, y1: self.y1 + m }
    }
}

/// The camera: where it is, its axes and the screen it draws to.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct View {
    pub pos: Vec3,
    pub forward: Vec3,
    pub right: Vec3,
    pub up: Vec3,
    /// tan of half the horizontal and vertical fields of view.
    pub tan_x: f32,
    pub tan_y: f32,
    pub w: f32,
    pub h: f32,
}

impl View {
    /// A view from a position, a rotation (radians: pitch, roll, yaw = heading) and a vertical field
    /// of view in degrees, on a `w` x `h` screen. `None` for values no camera has.
    pub fn new(pos: Vec3, rot: Rotation, fov_deg: f32, w: f32, h: f32) -> Option<View> {
        let ok = pos.is_finite() && [rot.pitch, rot.roll, rot.yaw, fov_deg, w, h].iter().all(|v| v.is_finite());
        if !ok || !(1.0..=170.0).contains(&fov_deg) || w < 1.0 || h < 1.0 {
            return None;
        }
        let forward = look_direction(rot);
        let flat = look_direction(Rotation { pitch: 0.0, roll: 0.0, yaw: rot.yaw });
        let right0 = Vec3::new(flat.y, -flat.x, 0.0);
        let up0 = cross(right0, forward);
        let (s, c) = sin_cos(rot.roll);
        let right = right0 * c - up0 * s;
        let up = up0 * c + right0 * s;
        let (s, c) = sin_cos(fov_deg.to_radians() * 0.5);
        let tan_y = s / c;
        Some(View { pos, forward, right, up, tan_x: tan_y * w / h, tan_y, w, h })
    }

    /// `p` in camera space: x right, y up, z along the view (depth).
    pub fn camera(&self, p: Vec3) -> Vec3 {
        let d = p - self.pos;
        Vec3::new(d.dot(self.right), d.dot(self.up), d.dot(self.forward))
    }

    /// A camera-space point (depth at least [`NEAR`]) on screen.
    pub fn screen(&self, c: Vec3) -> Pt {
        Pt::new(self.w * 0.5 * (1.0 + c.x / (c.z * self.tan_x)), self.h * 0.5 * (1.0 - c.y / (c.z * self.tan_y)))
    }

    /// Where `p` is on screen (possibly off its edges); `None` behind the camera or too near.
    pub fn project(&self, p: Vec3) -> Option<Pt> {
        let c = self.camera(p);
        (c.z >= NEAR).then(|| self.screen(c))
    }

    /// The world segment `a`-`b` on screen: cut at the near plane, then to the screen's edges.
    pub fn segment(&self, a: Vec3, b: Vec3) -> Option<(Pt, Pt)> {
        let (ca, cb) = near_cut(self.camera(a), self.camera(b))?;
        clip_segment(self.screen(ca), self.screen(cb), self.w, self.h)
    }

    /// Pixels per metre at depth `z` (vertical).
    pub fn scale_at(&self, z: f32) -> f32 {
        self.h * 0.5 / (z.max(NEAR) * self.tan_y)
    }
}

/// A camera-space segment's part in front of the near plane.
fn near_cut(a: Vec3, b: Vec3) -> Option<(Vec3, Vec3)> {
    match (a.z >= NEAR, b.z >= NEAR) {
        (true, true) => Some((a, b)),
        (false, false) => None,
        (front_a, _) => {
            let t = (NEAR - a.z) / (b.z - a.z);
            let cut = a + (b - a) * t;
            Some(if front_a { (a, cut) } else { (cut, b) })
        }
    }
}

/// Liang-Barsky: the part of segment `a`-`b` inside `[0, w] x [0, h]`.
pub fn clip_segment(a: Pt, b: Pt, w: f32, h: f32) -> Option<(Pt, Pt)> {
    let (dx, dy) = (b.x - a.x, b.y - a.y);
    let (mut t0, mut t1) = (0.0f32, 1.0f32);
    for (p, q) in [(-dx, a.x), (dx, w - a.x), (-dy, a.y), (dy, h - a.y)] {
        if p == 0.0 {
            if q < 0.0 {
                return None;
            }
            continue;
        }
        let r = q / p;
        if p < 0.0 {
            if r > t1 {
                return None;
            }
            t0 = t0.max(r);
        } else {
            if r < t0 {
                return None;
            }
            t1 = t1.min(r);
        }
    }
    if !(t0.is_finite() && t1.is_finite()) {
        return None;
    }
    Some((Pt::new(a.x + dx * t0, a.y + dy * t0), Pt::new(a.x + dx * t1, a.y + dy * t1)))
}

/// The eight corners of a box in an entity's frame: `basis` = right, forward, up; `min` / `max` in
/// metres along those axes from `origin`. Corner `i`: bit 0 x, bit 1 y, bit 2 z (set = max).
pub fn box_corners(origin: Vec3, basis: [Vec3; 3], min: Vec3, max: Vec3) -> [Vec3; 8] {
    let mut out = [origin; 8];
    for (i, c) in out.iter_mut().enumerate() {
        let x = if i & 1 != 0 { max.x } else { min.x };
        let y = if i & 2 != 0 { max.y } else { min.y };
        let z = if i & 4 != 0 { max.z } else { min.z };
        *c = origin + basis[0] * x + basis[1] * y + basis[2] * z;
    }
    out
}

/// The box's 12 edges (corner pairs differing in one bit).
const EDGES: [(usize, usize); 12] = [(0, 1), (2, 3), (4, 5), (6, 7), (0, 2), (1, 3), (4, 6), (5, 7), (0, 4), (1, 5), (2, 6), (3, 7)];

/// The screen rectangle around a box (corners from [`box_corners`]): corners in front of the camera,
/// plus where edges cross the near plane. `None` when the whole box is behind the camera. Not
/// clipped to the screen ([`Rect::clip`]).
pub fn box_rect(view: &View, corners: &[Vec3; 8]) -> Option<Rect> {
    let cam: Vec<Vec3> = corners.iter().map(|&p| view.camera(p)).collect();
    let mut pts: Vec<Pt> = cam.iter().filter(|c| c.z >= NEAR).map(|&c| view.screen(c)).collect();
    if pts.len() == 8 {
        return Rect::around(&pts);
    }
    for (a, b) in EDGES {
        if (cam[a].z >= NEAR) != (cam[b].z >= NEAR) {
            if let Some((p, q)) = near_cut(cam[a], cam[b]) {
                let cut = if cam[a].z >= NEAR { q } else { p };
                pts.push(view.screen(cut));
            }
        }
    }
    Rect::around(&pts)
}

/// A square marker around `p`: `size_m` metres wide at its distance, at least `min_px` and at most
/// `max_px` pixels (the fallback for things whose size isn't known).
pub fn marker_rect(view: &View, p: Vec3, size_m: f32, min_px: f32, max_px: f32) -> Option<Rect> {
    let c = view.camera(p);
    if c.z < NEAR {
        return None;
    }
    let s = view.screen(c);
    let half = (size_m * view.scale_at(c.z) * 0.5).clamp(min_px * 0.5, max_px * 0.5);
    Some(Rect { x0: s.x - half, y0: s.y - half, x1: s.x + half, y1: s.y + half })
}

/// The `cap` nearest items within `range` metres, nearest first (items: distance, value).
pub fn nearest_first<T>(mut items: Vec<(f32, T)>, range: f32, cap: usize) -> Vec<(f32, T)> {
    items.retain(|(d, _)| d.is_finite() && *d <= range);
    items.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(core::cmp::Ordering::Equal));
    items.truncate(cap);
    items
}

/// A marker's text: the name, then the distance (`"Banshee  42 m"`).
pub fn label(name: &str, distance: Option<f32>) -> String {
    let mut s = String::from(name.trim());
    if let Some(d) = distance.filter(|d| d.is_finite() && *d >= 0.0) {
        if !s.is_empty() {
            s.push_str("  ");
        }
        let _ = write!(s, "{} m", (d + 0.5) as u32);
    }
    s
}

/// Health as a fraction 0..1 (`None` without a usable maximum).
pub fn health_fraction(health: f32, max: f32) -> Option<f32> {
    (health.is_finite() && max.is_finite() && max > 0.0).then(|| (health / max).clamp(0.0, 1.0))
}

/// The colour of a health bar: green, then yellow, then red.
pub fn health_colour(f: f32) -> u32 {
    if f > 0.6 {
        0x2FD46B
    } else if f > 0.3 {
        0xFFD23C
    } else {
        0xFF4040
    }
}

/// The frame's drawing, as the overlay movie takes it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DrawList {
    spec: String,
    shapes: usize,
}

/// Most characters sent to the movie in one frame (what is beyond is dropped, nearest targets are
/// drawn first).
pub const MAX_SPEC: usize = 96 * 1024;

impl DrawList {
    pub fn new() -> Self {
        Self::default()
    }

    /// Shapes so far.
    #[allow(dead_code)]
    pub fn len(&self) -> usize {
        self.shapes
    }

    #[allow(dead_code)]
    pub fn is_empty(&self) -> bool {
        self.shapes == 0
    }

    /// What `root.zrox_draw` takes.
    pub fn spec(&self) -> &str {
        &self.spec
    }

    fn shape(&mut self, colour: u32, alpha: u32, thickness: u32, pts: &[Pt]) {
        if pts.len() < 2 || self.spec.len() > MAX_SPEC || pts.iter().any(|p| !(p.x.is_finite() && p.y.is_finite())) {
            return;
        }
        if !self.spec.is_empty() {
            self.spec.push('\n');
        }
        let _ = write!(self.spec, "{},{},{}", colour & 0xFF_FFFF, alpha.min(100), thickness);
        for p in pts {
            let _ = write!(self.spec, ",{},{}", round(p.x), round(p.y));
        }
        self.shapes += 1;
    }

    /// A line through `pts`.
    pub fn line(&mut self, colour: u32, alpha: u32, thickness: u32, pts: &[Pt]) {
        self.shape(colour, alpha, thickness.max(1), pts);
    }

    /// A filled polygon.
    pub fn fill(&mut self, colour: u32, alpha: u32, pts: &[Pt]) {
        self.shape(colour, alpha, 0, pts);
    }

    pub fn fill_rect(&mut self, colour: u32, alpha: u32, r: Rect) {
        self.fill(colour, alpha, &[Pt::new(r.x0, r.y0), Pt::new(r.x1, r.y0), Pt::new(r.x1, r.y1), Pt::new(r.x0, r.y1)]);
    }

    /// The whole outline of `r`.
    pub fn full_box(&mut self, colour: u32, alpha: u32, thickness: u32, r: Rect) {
        let p = [Pt::new(r.x0, r.y0), Pt::new(r.x1, r.y0), Pt::new(r.x1, r.y1), Pt::new(r.x0, r.y1), Pt::new(r.x0, r.y0)];
        self.line(colour, alpha, thickness, &p);
    }

    /// Only the corners of `r` (a quarter of the shorter side each way).
    pub fn corner_box(&mut self, colour: u32, alpha: u32, thickness: u32, r: Rect) {
        let k = (r.width().min(r.height()) * 0.25).max(2.0);
        for (x, y, sx, sy) in [(r.x0, r.y0, 1.0, 1.0), (r.x1, r.y0, -1.0, 1.0), (r.x1, r.y1, -1.0, -1.0), (r.x0, r.y1, 1.0, -1.0)] {
            self.line(colour, alpha, thickness, &[Pt::new(x, y + sy * k), Pt::new(x, y), Pt::new(x + sx * k, y)]);
        }
    }

    /// A vertical health bar left of `r`: a dark back, the health from the bottom up.
    pub fn health_bar(&mut self, r: Rect, fraction: f32) {
        let f = fraction.clamp(0.0, 1.0);
        let back = Rect { x0: r.x0 - 6.0, y0: r.y0, x1: r.x0 - 2.0, y1: r.y1 };
        self.fill_rect(0x000000, 60, back);
        if f > 0.0 {
            let top = back.y1 - (back.y1 - back.y0) * f;
            self.fill_rect(health_colour(f), 90, Rect { y0: top, ..back });
        }
    }

    /// `text` in the stroke font, centred on `cx`, its top at `y`, on a dark band.
    pub fn text_centred(&mut self, colour: u32, text: &str, cx: f32, y: f32, unit: f32) {
        let w = font::width(text, unit);
        if w <= 0.0 {
            return;
        }
        let x = cx - w * 0.5;
        self.fill_rect(0x000000, 55, Rect { x0: x - 3.0, y0: y - 2.0, x1: x + w + 3.0, y1: y + font::height(unit) + 2.0 });
        for stroke in font::strokes(text, x, y, unit) {
            self.line(colour, 100, 1, &stroke);
        }
    }
}

fn round(v: f32) -> i32 {
    if v >= 0.0 {
        (v + 0.5) as i32
    } else {
        (v - 0.5) as i32
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: f32, b: f32) -> bool {
        (a - b).abs() < 0.05
    }

    /// Camera at the origin looking north (+y), 90° vertical field of view, 1920 x 1080.
    fn north() -> View {
        View::new(Vec3::ZERO, Rotation::default(), 90.0, 1920.0, 1080.0).unwrap()
    }

    #[test]
    fn sin_cos_is_right() {
        let (s, c) = sin_cos(core::f32::consts::FRAC_PI_6);
        assert!(close(s, 0.5) && close(c, 0.866));
    }

    #[test]
    fn projection_with_a_known_camera() {
        let v = north();
        // Straight ahead: the centre.
        let p = v.project(Vec3::new(0.0, 10.0, 0.0)).unwrap();
        assert!(close(p.x, 960.0) && close(p.y, 540.0));
        // 45° up with a 90° vertical field: the top edge.
        let p = v.project(Vec3::new(0.0, 10.0, 10.0)).unwrap();
        assert!(close(p.x, 960.0) && close(p.y, 0.0), "{p:?}");
        // To the right by the horizontal half-width (tan_x = 16/9): the right edge; east is right.
        let p = v.project(Vec3::new(10.0 * 16.0 / 9.0, 10.0, 0.0)).unwrap();
        assert!(close(p.x, 1920.0) && close(p.y, 540.0), "{p:?}");
        // Turned to face west (yaw +90°, counter-clockwise): a point to the west is ahead.
        let w = View::new(Vec3::ZERO, Rotation { pitch: 0.0, roll: 0.0, yaw: core::f32::consts::FRAC_PI_2 }, 90.0, 1920.0, 1080.0).unwrap();
        let p = w.project(Vec3::new(-10.0, 0.0, 0.0)).unwrap();
        assert!(close(p.x, 960.0) && close(p.y, 540.0), "{p:?}");
        // ... and north is on its right.
        assert!(w.project(Vec3::new(-10.0, 5.0, 0.0)).unwrap().x > 960.0);
        // Pitched down 30°: a point on the axis is in the centre, the horizon above it.
        let d = View::new(Vec3::new(0.0, 0.0, 10.0), Rotation { pitch: -0.5236, roll: 0.0, yaw: 0.0 }, 60.0, 1920.0, 1080.0).unwrap();
        let ahead = d.pos + d.forward * 20.0;
        let p = d.project(ahead).unwrap();
        assert!(close(p.x, 960.0) && close(p.y, 540.0));
        assert!(d.project(Vec3::new(0.0, 1000.0, 10.0)).unwrap().y < 540.0);
    }

    #[test]
    fn behind_the_camera_is_rejected() {
        let v = north();
        assert_eq!(v.project(Vec3::new(0.0, -5.0, 0.0)), None);
        assert_eq!(v.project(Vec3::new(3.0, 0.05, 0.0)), None);
        assert!(v.project(Vec3::new(0.0, 0.2, 0.0)).is_some());
    }

    #[test]
    fn bad_cameras_are_refused() {
        assert!(View::new(Vec3::ZERO, Rotation::default(), 0.0, 1920.0, 1080.0).is_none());
        assert!(View::new(Vec3::new(f32::NAN, 0.0, 0.0), Rotation::default(), 50.0, 1920.0, 1080.0).is_none());
        assert!(View::new(Vec3::ZERO, Rotation::default(), 50.0, 0.0, 1080.0).is_none());
    }

    #[test]
    fn box_from_bounds() {
        let v = north();
        let basis = [Vec3::new(1.0, 0.0, 0.0), Vec3::new(0.0, 1.0, 0.0), Vec3::UP];
        let c = box_corners(Vec3::new(0.0, 10.0, 0.0), basis, Vec3::new(-1.0, -1.0, -1.0), Vec3::new(1.0, 1.0, 1.0));
        assert_eq!(c[0], Vec3::new(-1.0, 9.0, -1.0));
        assert_eq!(c[7], Vec3::new(1.0, 11.0, 1.0));
        let r = box_rect(&v, &c).unwrap();
        // The near face (y = 9) is the biggest: half-height 1 m at 9 m with tan_y 1 -> 60 px.
        assert!(close(r.y0, 540.0 - 60.0) && close(r.y1, 540.0 + 60.0), "{r:?}");
        assert!(close(r.x0, 960.0 - 60.0) && close(r.x1, 960.0 + 60.0), "{r:?}");
        // A box turned 90°: same corners, same rectangle.
        let turned = [Vec3::new(0.0, 1.0, 0.0), Vec3::new(-1.0, 0.0, 0.0), Vec3::UP];
        let r2 = box_rect(&v, &box_corners(Vec3::new(0.0, 10.0, 0.0), turned, Vec3::new(-1.0, -1.0, -1.0), Vec3::new(1.0, 1.0, 1.0))).unwrap();
        assert!(close(r.x0, r2.x0) && close(r.y1, r2.y1));
        // All behind: none.
        let behind = box_corners(Vec3::new(0.0, -10.0, 0.0), basis, Vec3::new(-1.0, -1.0, -1.0), Vec3::new(1.0, 1.0, 1.0));
        assert_eq!(box_rect(&v, &behind), None);
        // Straddling the camera: still a rectangle, from the near-plane cuts.
        let around = box_corners(Vec3::new(0.0, 0.5, 0.0), basis, Vec3::new(-1.0, -1.0, -1.0), Vec3::new(1.0, 1.0, 1.0));
        let r3 = box_rect(&v, &around).unwrap();
        assert!(r3.width() > 1920.0 && r3.clip(1920.0, 1080.0).is_some());
    }

    #[test]
    fn clipping_to_the_screen() {
        let r = Rect { x0: -50.0, y0: 100.0, x1: 50.0, y1: 200.0 };
        assert_eq!(r.clip(1920.0, 1080.0), Some(Rect { x0: 0.0, y0: 100.0, x1: 50.0, y1: 200.0 }));
        assert_eq!(Rect { x0: 2000.0, y0: 0.0, x1: 2100.0, y1: 10.0 }.clip(1920.0, 1080.0), None);
        // Segments.
        let (a, b) = clip_segment(Pt::new(-100.0, 540.0), Pt::new(2020.0, 540.0), 1920.0, 1080.0).unwrap();
        assert!(close(a.x, 0.0) && close(b.x, 1920.0));
        assert_eq!(clip_segment(Pt::new(-10.0, -10.0), Pt::new(-5.0, 2000.0), 1920.0, 1080.0), None);
        let (a, b) = clip_segment(Pt::new(10.0, 10.0), Pt::new(20.0, 30.0), 1920.0, 1080.0).unwrap();
        assert_eq!((a, b), (Pt::new(10.0, 10.0), Pt::new(20.0, 30.0)));
        // A world segment going behind the camera is cut at the near plane.
        let v = north();
        let (a, b) = v.segment(Vec3::new(0.0, 10.0, 0.0), Vec3::new(0.0, -10.0, -1.0)).unwrap();
        assert!(close(a.x, 960.0) && close(a.y, 540.0) && b.y >= 540.0);
        assert_eq!(v.segment(Vec3::new(0.0, -1.0, 0.0), Vec3::new(1.0, -10.0, 0.0)), None);
    }

    #[test]
    fn marker_fallback_scales_with_distance() {
        let v = north();
        let near = marker_rect(&v, Vec3::new(0.0, 5.0, 0.0), 1.0, 4.0, 400.0).unwrap();
        let far = marker_rect(&v, Vec3::new(0.0, 50.0, 0.0), 1.0, 4.0, 400.0).unwrap();
        assert!(close(near.width(), 108.0) && close(far.width(), 10.8));
        let tiny = marker_rect(&v, Vec3::new(0.0, 900.0, 0.0), 1.0, 8.0, 400.0).unwrap();
        assert!(close(tiny.width(), 8.0));
        assert_eq!(marker_rect(&v, Vec3::new(0.0, -5.0, 0.0), 1.0, 4.0, 40.0), None);
    }

    #[test]
    fn cap_and_nearest_first() {
        let items = alloc::vec![(30.0, 'c'), (5.0, 'a'), (f32::NAN, 'x'), (250.0, 'f'), (10.0, 'b'), (12.0, 'd')];
        let got: Vec<char> = nearest_first(items.clone(), 100.0, 3).into_iter().map(|(_, c)| c).collect();
        assert_eq!(got, ['a', 'b', 'd']);
        let all: Vec<char> = nearest_first(items, 100.0, 64).into_iter().map(|(_, c)| c).collect();
        assert_eq!(all, ['a', 'b', 'd', 'c']);
    }

    #[test]
    fn label_formatting() {
        assert_eq!(label("Banshee", Some(41.6)), "Banshee  42 m");
        assert_eq!(label(" NPC ", Some(0.2)), "NPC  0 m");
        assert_eq!(label("Prop", None), "Prop");
        assert_eq!(label("", Some(7.0)), "7 m");
        assert_eq!(label("NPC", Some(f32::NAN)), "NPC");
    }

    #[test]
    fn health_values() {
        assert_eq!(health_fraction(50.0, 200.0), Some(0.25));
        assert_eq!(health_fraction(300.0, 200.0), Some(1.0));
        assert_eq!(health_fraction(5.0, 0.0), None);
        assert_eq!(health_colour(0.9), 0x2FD46B);
        assert_eq!(health_colour(0.1), 0xFF4040);
    }

    #[test]
    fn the_draw_list_is_what_the_movie_parses() {
        let mut d = DrawList::new();
        d.full_box(0xFF0000, 90, 2, Rect { x0: 10.2, y0: 20.0, x1: 30.0, y1: 40.6 });
        d.fill_rect(0x00FF00, 50, Rect { x0: 0.0, y0: 0.0, x1: 4.0, y1: 4.0 });
        d.line(1, 100, 0, &[Pt::new(1.0, 1.0)]); // one point: dropped
        d.line(1, 100, 1, &[Pt::new(f32::NAN, 1.0), Pt::new(2.0, 2.0)]); // not finite: dropped
        assert_eq!(d.len(), 2);
        assert_eq!(d.spec(), "16711680,90,2,10,20,30,20,30,41,10,41,10,20\n65280,50,0,0,0,4,0,4,4,0,4");
        // Every line: at least colour, alpha, thickness and two points (7 fields, as the movie wants).
        for l in d.spec().lines() {
            assert!(l.split(',').count() >= 7 && l.split(',').count() % 2 == 1);
        }
        let mut c = DrawList::new();
        c.corner_box(0xFFFFFF, 100, 2, Rect { x0: 0.0, y0: 0.0, x1: 100.0, y1: 200.0 });
        assert_eq!(c.len(), 4);
        assert!(c.spec().starts_with("16777215,100,2,0,25,0,0,25,0\n"));
        c.health_bar(Rect { x0: 100.0, y0: 0.0, x1: 120.0, y1: 100.0 }, 0.5);
        assert_eq!(c.len(), 6);
        assert!(c.spec().ends_with("16765500,90,0,94,50,98,50,98,100,94,100"));
    }

    #[test]
    fn the_spec_stays_bounded() {
        let mut d = DrawList::new();
        for _ in 0..20_000 {
            d.full_box(0xFFFFFF, 100, 1, Rect { x0: 1000.0, y0: 1000.0, x1: 1100.0, y1: 1100.0 });
        }
        assert!(d.spec().len() < MAX_SPEC + 200);
    }

    #[test]
    fn text_is_centred_on_a_band() {
        let mut d = DrawList::new();
        d.text_centred(0xFFFFFF, "NPC  7 m", 500.0, 100.0, 2.0);
        let first = d.spec().lines().next().unwrap();
        assert!(first.starts_with("0,55,0,"), "{first}");
        assert_eq!(d.len(), 1 + 5); // the band, then N P C 7 M (one stroke each)
        let w = font::width("NPC  7 m", 2.0);
        assert!(first.contains(&alloc::format!(",{},", round(500.0 - w * 0.5 - 3.0))));
    }
}
