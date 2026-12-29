//! C3FIDELITY: the far corners of the area in which the title draws near things at their fullest, worked out
//! again in double precision (`docs/topics/fidelity-ports.md` "Near things that blink out").
//!
//! For the main view, and again for each render phase that asks for it, the title builds that area (image
//! 0x140a1c600) from the points of the view's four corners at depth 0 and at depth 1, which image 0x1455ca220 works
//! out: it multiplies the view's camera, projection and viewport (4 x 4 matrices of f32, row vectors) and inverts
//! the product in f32. The near plane is at 0.05 and the far one some 10,000 away, so the product is hard to
//! invert: at depth 1 a point's `w` is about 1e-4 before it is divided by, and rounding moves the far corners from
//! frame to frame with the camera still. A small thing at the area's edge, flowers beside the player, then drops
//! out for single frames.
//!
//! Here the eight calls of the build go to ours, which calls the title's function and then puts the far point it
//! works out from the same three matrices in f64 over the title's. The point at depth 0 stays the title's.
//!
//! `LARP_NEAR_CORNERS=title` leaves the title's; `alternate:<s>`: ours in even windows of s seconds from the start,
//! the title's in odd ones. The line `near corners:` comes every 5 s: how far the title's far corners and ours
//! moved between two frames of the main view while neither its camera nor its lens had changed by a bit but for the
//! upscaler's jitter (the fault itself, measured in every window whichever was given; a phase's view is a copy at one
//! address for all of them, so it is not followed), and how far apart the two were at any call.
//!
//! Found by PengVIn (`crates/pengvin-game/src/cull_area.rs`, ca1766e, GPL-3.0-or-later); after Fidelity's port of it
//! (808squigg, 9785735, GPL-3.0-or-later), whose arithmetic this is.

use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering::Relaxed};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

/// `view_corner(view, x, y, near, far)`: the points of the viewport's (x, y) at depth 0 and at depth 1.
const CORNER: usize = 0x55C_A220;
/// Its first instructions and its loads of the camera and the projection from the view (`rcx`).
const CORNER_CODE: [u8; 104] = [
    0x48, 0x81, 0xEC, 0x88, 0x00, 0x00, 0x00, 0xC5, 0x78, 0x29, 0x6C, 0x24, 0x70, 0xC5, 0x78, 0x29, 0x64, 0x24, 0x60, 0xC5,
    0x78, 0x29, 0x5C, 0x24, 0x50, 0xC5, 0x78, 0x29, 0x54, 0x24, 0x40, 0xC5, 0x78, 0x29, 0x4C, 0x24, 0x30, 0xC5, 0x78, 0x29,
    0x44, 0x24, 0x20, 0xC5, 0xF8, 0x29, 0x7C, 0x24, 0x10, 0xC5, 0xF8, 0x29, 0x34, 0x24, 0xC5, 0xF8, 0x28, 0xA9, 0x90, 0x00,
    0x00, 0x00, 0xC4, 0xE2, 0x79, 0x18, 0x41, 0x44, 0xC5, 0x78, 0x28, 0x81, 0xB0, 0x00, 0x00, 0x00, 0xC4, 0x62, 0x79, 0x18,
    0x49, 0x4C, 0xC5, 0xF8, 0x28, 0xB1, 0x80, 0x00, 0x00, 0x00, 0xC4, 0xE2, 0x79, 0x18, 0x59, 0x40, 0xC5, 0xF8, 0x28, 0xB9,
    0xA0, 0x00, 0x00, 0x00,
];
/// The build's calls of it: four for an area of five points, four for one of eight.
const CALLS: [(usize, [u8; 5]); 8] = [
    (0xA1_C6C9, [0xE8, 0x52, 0xDB, 0xBA, 0x04]),
    (0xA1_C6E6, [0xE8, 0x35, 0xDB, 0xBA, 0x04]),
    (0xA1_C703, [0xE8, 0x18, 0xDB, 0xBA, 0x04]),
    (0xA1_C720, [0xE8, 0xFB, 0xDA, 0xBA, 0x04]),
    (0xA1_C8AB, [0xE8, 0x70, 0xD9, 0xBA, 0x04]),
    (0xA1_C8CD, [0xE8, 0x4E, 0xD9, 0xBA, 0x04]),
    (0xA1_C8EF, [0xE8, 0x2C, 0xD9, 0xBA, 0x04]),
    (0xA1_C914, [0xE8, 0x07, 0xD9, 0xBA, 0x04]),
];
/// Where a view keeps its three matrices.
const CAMERA: usize = 0x40;
const PROJECTION: usize = 0x80;
const VIEWPORT: usize = 0x200;
/// The title's main views: one behind the other, up to its next global.
const MAIN_VIEWS: std::ops::Range<usize> = 0xA94_BBB0..0xA94_BBB0 + 4 * 0x730;

type Corner = unsafe extern "system" fn(*const u8, f32, f32, *mut [f32; 4], *mut [f32; 4]);
type Matrix = [[f64; 4]; 4];

/// The title's function, once the calls are ours.
static TITLE: AtomicUsize = AtomicUsize::new(0);
/// The windows of an A/B in seconds; 0: none.
static EVERY: AtomicU64 = AtomicU64::new(0);
static START: OnceLock<Instant> = OnceLock::new();
static SEEN: Mutex<Seen> = Mutex::new(Seen::new());

fn widened(m: &[f32; 16]) -> Matrix {
    std::array::from_fn(|r| std::array::from_fn(|c| f64::from(m[r * 4 + c])))
}

fn product(a: &Matrix, b: &Matrix) -> Matrix {
    std::array::from_fn(|r| std::array::from_fn(|c| (0..4).map(|k| a[r][k] * b[k][c]).sum()))
}

/// Gauss-Jordan with partial pivoting; `None` for a matrix with no inverse.
fn inverse(m: &Matrix) -> Option<Matrix> {
    let mut a = *m;
    let mut inv: Matrix = std::array::from_fn(|r| std::array::from_fn(|c| if r == c { 1.0 } else { 0.0 }));
    for col in 0..4 {
        let pivot = (col..4).max_by(|&x, &y| a[x][col].abs().total_cmp(&a[y][col].abs()))?;
        a.swap(pivot, col);
        inv.swap(pivot, col);
        let d = a[col][col];
        if d == 0.0 || !d.is_finite() {
            return None;
        }
        for c in 0..4 {
            a[col][c] /= d;
            inv[col][c] /= d;
        }
        for r in (0..4).filter(|&r| r != col) {
            let k = a[r][col];
            for c in 0..4 {
                a[r][c] -= k * a[col][c];
                inv[r][c] -= k * inv[col][c];
            }
        }
    }
    Some(inv)
}

/// The point that the three matrices put at (x, y) of the viewport at depth 1, `w` 1, worked out in f64. `None`
/// when they have no inverse or the point has no finite place: the title's own then stands.
fn far_point(camera: &[f32; 16], projection: &[f32; 16], viewport: &[f32; 16], x: f32, y: f32) -> Option<[f32; 4]> {
    let to_viewport = product(&product(&widened(camera), &widened(projection)), &widened(viewport));
    let from_viewport = inverse(&to_viewport)?;
    let at = [f64::from(x), f64::from(y), 1.0, 1.0];
    let h: [f64; 4] = std::array::from_fn(|c| (0..4).map(|k| at[k] * from_viewport[k][c]).sum());
    if h[3] == 0.0 || !h.iter().all(|v| v.is_finite()) {
        return None;
    }
    Some([(h[0] / h[3]) as f32, (h[1] / h[3]) as f32, (h[2] / h[3]) as f32, 1.0])
}

fn apart(a: &[f32; 4], b: &[f32; 4]) -> f32 {
    (0..3).map(|k| (f64::from(a[k]) - f64::from(b[k])).powi(2)).sum::<f64>().sqrt() as f32
}

/// One corner of one view as it was the frame before.
#[derive(Clone, Copy)]
struct Before {
    view: usize,
    corner: [u32; 2],
    camera: [f32; 16],
    lens: [u32; 32],
    title: [f32; 4],
    ours: [f32; 4],
}

/// What makes a view's lens, by the bit: the projection without the upscaler's jitter (its elements 8 and 9), and the
/// viewport.
fn lens(projection: &[f32; 16], viewport: &[f32; 16]) -> [u32; 32] {
    std::array::from_fn(|k| match k {
        8 | 9 => 0,
        0..16 => projection[k].to_bits(),
        _ => viewport[k - 16].to_bits(),
    })
}

/// The most corners remembered: the oldest goes for a new one.
const REMEMBERED: usize = 64;

/// A line's numbers.
struct Seen {
    before: Vec<Before>,
    calls: u64,
    given: u64,
    no_inverse: u64,
    /// Between two frames of a main view with its camera and its lens as they were: how far the title's corner and ours moved.
    title_moved: Vec<f32>,
    ours_moved: Vec<f32>,
    /// How far the title's corner was from ours.
    off: Vec<f32>,
}

impl Seen {
    const fn new() -> Self {
        Seen { before: Vec::new(), calls: 0, given: 0, no_inverse: 0, title_moved: Vec::new(), ours_moved: Vec::new(), off: Vec::new() }
    }

    fn note(&mut self, now: Before, main: bool) {
        self.off.push(apart(&now.title, &now.ours));
        if !main {
            return;
        }
        let Some(at) = self.before.iter().position(|b| b.view == now.view && b.corner == now.corner) else {
            if self.before.len() == REMEMBERED {
                self.before.remove(0);
            }
            self.before.push(now);
            return;
        };
        let was = std::mem::replace(&mut self.before[at], now);
        if was.lens == now.lens && was.camera.map(f32::to_bits) == now.camera.map(f32::to_bits) {
            self.title_moved.push(apart(&was.title, &now.title));
            self.ours_moved.push(apart(&was.ours, &now.ours));
        }
    }

    /// The line's text, and the next line's numbers begin; `None` without a call.
    fn said(&mut self) -> Option<String> {
        if self.calls == 0 {
            return None;
        }
        // Median and largest.
        let of = |v: &mut Vec<f32>| {
            v.sort_unstable_by(f32::total_cmp);
            let two = (v.get(v.len() / 2).copied().unwrap_or(0.0), v.last().copied().unwrap_or(0.0));
            v.clear();
            two
        };
        let (still, measured) = (self.title_moved.len(), self.off.len() as u64);
        let (title, ours, off) = (of(&mut self.title_moved), of(&mut self.ours_moved), of(&mut self.off));
        let [calls, given, no_inverse] = [&mut self.calls, &mut self.given, &mut self.no_inverse].map(std::mem::take);
        let adds_up = measured + no_inverse == calls && given <= measured && still as u64 <= measured;
        Some(format!(
            "calls={calls} given_ours={given} no_inverse={no_inverse} still={still} title_moved={:.2} title_moved_max={:.2} \
             ours_moved={:.2} ours_moved_max={:.2} title_off={:.2} title_off_max={:.2}; checks {}",
            title.0,
            title.1,
            ours.0,
            ours.1,
            off.0,
            off.1,
            if adds_up { "passed" } else { "FAILED: the parts are not the whole" }
        ))
    }
}

/// Whether ours are given `elapsed` after the start: always, or in every other window of `every` seconds, the first
/// being ours.
fn ours_now(every: u64, elapsed: Duration) -> bool {
    every == 0 || (elapsed.as_secs() / every).is_multiple_of(2)
}

/// `LARP_NEAR_CORNERS`: `None` leaves the title alone; else the windows of an A/B (0: none).
fn parse(value: Option<&str>) -> Option<u64> {
    let v = value.map(str::trim).unwrap_or("");
    if v.eq_ignore_ascii_case("title") || v.eq_ignore_ascii_case("off") || v == "0" {
        return None;
    }
    Some(v.strip_prefix("alternate:").and_then(|s| s.trim().parse::<u64>().ok()).map_or(0, |s| s.clamp(1, 3600)))
}

/// In place of the title's function at the eight calls.
///
/// # Safety
/// Called from those alone, with the title's arguments.
unsafe extern "system" fn corner(view: *const u8, x: f32, y: f32, near: *mut [f32; 4], far: *mut [f32; 4]) {
    // SAFETY: the function of this image whose code `place` compared, stored before the first call became ours,
    // with the arguments it was called with.
    unsafe {
        let title = std::mem::transmute::<usize, Corner>(TITLE.load(Relaxed));
        title(view, x, y, near, far);
    }
    // SAFETY: the view that function has just read its matrices from.
    let matrix = |at: usize| unsafe { view.add(at).cast::<[f32; 16]>().read_unaligned() };
    let (camera, projection, viewport) = (matrix(CAMERA), matrix(PROJECTION), matrix(VIEWPORT));
    let point = far_point(&camera, &projection, &viewport, x, y);
    let give = ours_now(EVERY.load(Relaxed), START.get().map_or(Duration::ZERO, Instant::elapsed));
    let mut seen = SEEN.lock().unwrap_or_else(|e| e.into_inner());
    seen.calls += 1;
    let Some(ours) = point else {
        seen.no_inverse += 1;
        return;
    };
    // SAFETY: the title's far point, which it has just written.
    let title = unsafe { far.read_unaligned() };
    if give {
        seen.given += 1;
        // SAFETY: as above.
        unsafe { far.write_unaligned(ours) };
    }
    let base = TITLE.load(Relaxed) - CORNER;
    let main = MAIN_VIEWS.contains(&(view as usize).wrapping_sub(base));
    let lens = lens(&projection, &viewport);
    seen.note(Before { view: view as usize, corner: [x.to_bits(), y.to_bits()], camera, lens, title, ours }, main);
}

/// Every 5 s.
fn line() {
    let said = SEEN.lock().unwrap_or_else(|e| e.into_inner()).said();
    if let Some(said) = said {
        let every = EVERY.load(Relaxed);
        let elapsed = START.get().map_or(Duration::ZERO, Instant::elapsed);
        tracing::info!(
            "near corners: {said}; {}",
            if every == 0 {
                "ours".to_owned()
            } else {
                format!("window {} of {every} s ({})", elapsed.as_secs() / every, if ours_now(every, elapsed) { "ours" } else { "the title's" })
            }
        );
    }
}

/// Before the title runs.
pub fn install(base: usize) {
    let Some(every) = parse(std::env::var("LARP_NEAR_CORNERS").ok().as_deref()) else {
        tracing::info!("near corners: the title's (LARP_NEAR_CORNERS)");
        return;
    };
    EVERY.store(every, Relaxed);
    START.get_or_init(Instant::now);
    match place(base) {
        Ok(()) => {
            larp_gpu::threadset::each_step(line);
            tracing::debug!("near corners: worked out in double precision (title+{CORNER:#x})");
            if every != 0 {
                tracing::info!("near corners: windows of {every} s from now, ours in the first");
            }
        }
        Err(why) => tracing::warn!("near corners: {why}: the title's stay"),
    }
}

fn place(base: usize) -> Result<(), String> {
    if crate::gametime::image_size(base) < CORNER + CORNER_CODE.len() {
        return Err("another build of the title".to_owned());
    }
    // SAFETY: inside the mapped image (its size, above).
    let is = |at: usize, code: &[u8]| unsafe { std::slice::from_raw_parts((base + at) as *const u8, code.len()) } == code;
    if !is(CORNER, &CORNER_CODE) {
        return Err(format!("other code at title+{CORNER:#x}"));
    }
    if let Some((at, _)) = CALLS.iter().find(|(at, call)| !is(*at, call)) {
        return Err(format!("other code at title+{at:#x}"));
    }
    TITLE.store(base + CORNER, Relaxed);
    for (at, call) in CALLS {
        // SAFETY: a direct call of that function in this image, compared above; ours has its signature; no title
        // code runs yet.
        unsafe { larp_loader::call_site(base + at, &call, corner as *const () as usize) }
            .map_err(|e| format!("the call at title+{at:#x} (those before it are ours): {e}"))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A camera at `c` turned a quarter about z, the title's projection without jitter, a viewport of 416 x 240.
    fn view(c: [f32; 3]) -> ([f32; 16], [f32; 16], [f32; 16]) {
        (
            [0.0, 1.0, 0.0, 0.0, -1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, c[1], -c[0], -c[2], 1.0],
            [1.218_750_1, 0.0, 0.0, 0.0, 0.0, 2.166_667, 0.0, 0.0, 0.0, 0.0, -1.000_005, -1.0, 0.0, 0.0, -0.050_000_25, 0.0],
            [208.0, 0.0, 0.0, 0.0, 0.0, -120.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 208.0, 120.0, 0.0, 1.0],
        )
    }

    /// Against the far plane worked out by hand.
    #[test]
    fn the_far_corners_lie_on_the_far_plane() {
        let c = [-3805.496_f32, -6096.4756, 2592.5566];
        let (camera, projection, viewport) = view(c);
        let p = |i: usize| f64::from(projection[i]);
        // Depth 1: (z p10 + p14) / (z p11) = 1.
        let z = p(14) / (p(11) - p(10));
        for (x, y, right, up) in [(0.0, 0.0, -1.0, 1.0), (416.0, 0.0, 1.0, 1.0), (416.0, 240.0, 1.0, -1.0), (0.0, 240.0, -1.0, -1.0)] {
            let seen = [right * -z / p(0), up * -z / p(5), z];
            let want = [f64::from(c[0]) + seen[1], f64::from(c[1]) - seen[0], f64::from(c[2]) + seen[2]];
            let got = far_point(&camera, &projection, &viewport, x, y).unwrap();
            for k in 0..3 {
                assert!((f64::from(got[k]) - want[k]).abs() < 0.01, "({x}, {y}): {got:?} for {want:?}");
            }
            assert_eq!(got[3], 1.0);
        }
        let mut flat = projection;
        flat[0] = 0.0;
        assert_eq!(far_point(&camera, &flat, &viewport, 0.0, 0.0), None);
    }

    /// Under the upscaler's jitter alone ours move by what it moves the far plane, a few units.
    #[test]
    fn a_still_camera_s_far_corners_hardly_move() {
        let (camera, projection, viewport) = view([-3805.496, -6096.4756, 2592.5566]);
        for (x, y) in [(0.0, 0.0), (416.0, 0.0), (416.0, 240.0), (0.0, 240.0)] {
            let points = [(0.5, 0.5), (-0.5, 0.5), (0.5, -0.5), (-0.5, -0.5)].map(|(jx, jy): (f32, f32)| {
                let mut p = projection;
                p[8] = 2.0 * jx / 3440.0;
                p[9] = 2.0 * jy / 1440.0;
                far_point(&camera, &p, &viewport, x, y).unwrap()
            });
            for (a, b) in points.iter().flat_map(|a| points.iter().map(move |b| (a, b))) {
                assert!(apart(a, b) < 40.0, "({x}, {y}): {} units", apart(a, b));
            }
        }
    }

    /// A zoom is another lens, the jitter is not.
    #[test]
    fn a_zoom_changes_the_lens_and_the_jitter_does_not() {
        let (_, projection, viewport) = view([0.0; 3]);
        let was = lens(&projection, &viewport);
        let (mut jittered, mut zoomed, mut smaller) = (projection, projection, viewport);
        (jittered[8], jittered[9]) = (0.000_3, -0.000_7);
        (zoomed[0], zoomed[5]) = (1.3, 2.311_111);
        smaller[0] = 207.0;
        assert_eq!(lens(&jittered, &viewport), was);
        assert_ne!(lens(&zoomed, &viewport), was);
        assert_ne!(lens(&projection, &smaller), was);
    }

    /// The eight calls are calls of the function, and the matrices lie apart.
    #[test]
    fn the_calls_are_of_the_function() {
        for (at, call) in CALLS {
            assert_eq!(call[0], 0xE8);
            assert_eq!((at + 5).wrapping_add_signed(i32::from_le_bytes(call[1..].try_into().unwrap()) as isize), CORNER, "{at:#x}");
        }
        assert!(PROJECTION - CAMERA >= 64 && VIEWPORT - PROJECTION >= 64);
    }

    #[test]
    fn the_switch_reads() {
        assert_eq!(parse(None), Some(0));
        assert_eq!(parse(Some("title")), None);
        assert_eq!(parse(Some("off")), None);
        assert_eq!(parse(Some("alternate:20")), Some(20));
        assert_eq!([0, 19, 20, 39, 40].map(|s| ours_now(20, Duration::from_secs(s))), [true, true, false, false, true]);
        assert!(ours_now(0, Duration::from_secs(25)));
    }

    /// Movement counts only between two frames of one main view with the camera as it was, for each corner by itself.
    #[test]
    fn the_line_measures_a_still_camera_alone() {
        let at = |view: usize, x: u32, cam: f32, title: f32, ours: f32| Before {
            view,
            corner: [x, 0],
            camera: [cam; 16],
            lens: [0; 32],
            title: [title, 0.0, 0.0, 1.0],
            ours: [ours, 0.0, 0.0, 1.0],
        };
        let mut s = Seen::new();
        assert_eq!(s.said(), None);
        for b in [at(1, 0, 1.0, 10.0, 0.0), at(1, 1, 1.0, 500.0, 0.0), at(2, 0, 1.0, 900.0, 0.0), at(1, 0, 1.0, 210.0, 1.0), at(1, 0, 2.0, 999.0, 50.0)] {
            s.calls += 1;
            s.given += 1;
            s.note(b, true);
        }
        // Two phases' copies at one address.
        for b in [at(3, 0, 1.0, 10.0, 0.0), at(3, 0, 1.0, 700.0, 0.0)] {
            s.calls += 1;
            s.note(b, false);
        }
        let said = s.said().unwrap();
        assert!(said.starts_with("calls=7 given_ours=5 no_inverse=0 still=1 title_moved=200.00 title_moved_max=200.00 ours_moved=1.00 "), "{said}");
        assert!(said.ends_with("checks passed"), "{said}");
        assert_eq!(s.said(), None);
        for i in 0..2 * REMEMBERED {
            s.note(at(i, 0, 0.0, 0.0, 0.0), true);
        }
        // Another lens at a camera that stands.
        s.note(Before { lens: [1; 32], ..at(2 * REMEMBERED - 1, 0, 0.0, 80.0, 80.0) }, true);
        assert!(s.title_moved.is_empty() && s.ours_moved.is_empty());
        assert_eq!(s.before.len(), REMEMBERED);
    }
}
