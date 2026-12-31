//! C3LIGHT: the host's side of the far cut (`larp_shader` `emit/by_hash/farcut.rs`, docs/topics/grain.md "Far netting"):
//! the word that says how the title's programs decide whether a pixel of a net or a fence is there where the holes are smaller
//! than a pixel, and how many take it. And the word that says how steep the leaves of plants fade by the same lot
//! (`emit/by_hash/leafcut.rs`, "Leaves").
//!
//! Ours while DLSS answers, with Ray Reconstruction or without, waves of [`WAVES`] pixels; the title's lot with its own upscaling,
//! which averages it, and with FSR, where ours was not tried.
//! A trial says `farcut=<pixels>` ([`crate::trial`]), 0 for the title's; `LARP_FAR_CUT=0` leaves the title's programs as they
//! are, and then nothing here is asked. The line every ten seconds:
//! `far cut: 41 programs, binds a frame 230, of them 230 by waves of 48 pixels`.
//!
//! C3GLIDE: only while the camera is as good as still ([`STILL`]). A surface smaller than a wave is all there in one frame and all gone in
//! another. With the camera still DLSS evens that out; with the camera travelling it shows it, and a lit screen on a far tower blinked
//! every third frame. The title's lot, another number for each pixel, thins such a surface out evenly. A trial's
//! `farcutmoves=<pixels a frame>` moves the bound.
//!
//! For leaves the same, but with every upscaler, the title's own as well: a trial's `leafcut=<times steeper>`, `LARP_LEAF_CUT=0`, and
//! `leaf cut: 5 programs, binds a frame 60, of them 60 with a fade 8 times as steep`.

use std::collections::BTreeSet;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering::Relaxed};
use std::time::{Duration, Instant};

use larp_shader::RootType;
use larp_shader::emit::{HostShader, USER_FAR_CUT, USER_LEAF_CUT};

use crate::dlssfg::Camera;
use crate::trial::{self, Name};

/// The pixels of the render from one wave to the next.
const WAVES: f32 = 48.0;
/// How many times steeper than the title's the leaves fade.
const STEEP: f32 = 8.0;
/// C3GLIDE: the pixels of the render that the picture may move by from frame to frame with the waves staying.
const STILL: f32 = 0.5;
/// How far off the points are by which the movement is told, in metres: a net's holes are smaller than a pixel from about there on.
const FAR: f32 = 100.0;
/// As many frames in a row have to be still before the waves are back.
const SETTLED: u32 = 8;

/// The camera of the last picture.
static LAST: Mutex<Option<Camera>> = Mutex::new(None);
/// By how many pixels the picture moved with the last camera, as an f32's bits.
static MOVED: AtomicU32 = AtomicU32::new(0);
/// The camera moves: the title's lot.
static MOVING: AtomicBool = AtomicBool::new(false);
/// Frames with the camera moving, since the last line.
static MOVING_FRAMES: AtomicU64 = AtomicU64::new(0);

/// By how many pixels of a picture `height` pixels high its content went from the camera `before` to `now`: the most among the
/// middle and the corners, [`FAR`] off. Infinite where a point was behind the camera, or the figures are none.
fn moved(before: &Camera, now: &Camera, height: f32) -> f32 {
    let scale = |c: &Camera| height / 2.0 / (c.fov_degrees.to_radians() / 2.0).tan();
    let (was, is) = (scale(before), scale(now));
    let (y, x) = (height / 2.0, height / 2.0 * now.aspect);
    let mut most = 0.0f32;
    for (x, y) in [(0.0, 0.0), (x, y), (-x, y), (x, -y), (-x, -y)] {
        // The camera looks down its negative third axis.
        let view = [x / is * FAR, y / is * FAR, -FAR];
        let m = &now.matrix;
        let from = [0, 1, 2].map(|j| (0..3).map(|i| view[i] * m[i][j]).sum::<f32>() + (m[3][j] - before.matrix[3][j]));
        let [right, up, back] = [0, 1, 2].map(|i| (0..3).map(|j| from[j] * before.matrix[i][j]).sum::<f32>());
        if back >= -0.01 {
            return f32::INFINITY;
        }
        most = most.max((right / -back * was - x).hypot(up / -back * was - y));
        if !most.is_finite() || !(right + up + back).is_finite() {
            return f32::INFINITY;
        }
    }
    most
}

/// The title's upscaler is about to answer for a picture taken by `now`.
pub(crate) fn camera(now: &Camera) {
    let mut last = LAST.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(before) = last.replace(*now) {
        let [_, height] = crate::dlss::render_told();
        MOVED.store(moved(&before, now, height.max(1) as f32).to_bits(), Relaxed);
    }
}

/// Whether the camera moves, `steady` being the frames in a row that it did not.
fn moving(pixels: f32, bound: f32, steady: &mut u32) -> bool {
    *steady = if pixels <= bound { steady.saturating_add(1) } else { 0 };
    *steady < SETTLED
}

/// One of the two rules: its programs, by the length and the sum of their code, and the stages bound with the title's rule and with ours.
struct Rule {
    kind: u32,
    programs: Mutex<BTreeSet<(usize, u64)>>,
    binds: [AtomicU64; 2],
}

const fn rule(kind: u32) -> Rule {
    Rule { kind, programs: Mutex::new(BTreeSet::new()), binds: [const { AtomicU64::new(0) }; 2] }
}

static NETS: Rule = rule(USER_FAR_CUT);
static LEAVES: Rule = rule(USER_LEAF_CUT);

impl Rule {
    fn word(&self, word: u32) -> u32 {
        self.binds[usize::from(word != 0)].fetch_add(1, Relaxed);
        word
    }

    /// Since the last time: how many programs there are, and the binds a frame, all of them and ours; `None`: none.
    fn told(&self, frames: u64) -> Option<(usize, u64, u64)> {
        let [title, ours] = [&self.binds[0], &self.binds[1]].map(|n| n.swap(0, Relaxed));
        let programs = self.programs.lock().unwrap_or_else(|e| e.into_inner()).len();
        (title + ours > 0).then(|| (programs, (title + ours) / frames, ours / frames))
    }
}

fn waves() -> f32 {
    trial::value(Name::FarCut).unwrap_or(if crate::dlss::evens() && !MOVING.load(Relaxed) { WAVES } else { 0.0 })
}

fn steep() -> f32 {
    trial::value(Name::LeafCut).unwrap_or(STEEP)
}

/// The word for waves of `pixels`.
fn word_of(pixels: f32) -> u32 {
    if pixels >= 1.0 { (1.0 / pixels).to_bits() } else { 0 }
}

/// The word for a fade `times` as steep.
fn steep_of(times: f32) -> u32 {
    if times >= 1.0 { times.to_bits() } else { 0 }
}

/// The value of this module's words; `None`: another's.
#[inline]
pub(crate) fn word(kind: u32) -> Option<u32> {
    match kind {
        USER_FAR_CUT => Some(NETS.word(word_of(waves()))),
        USER_LEAF_CUT => Some(LEAVES.word(steep_of(steep()))),
        _ => None,
    }
}

/// A pipeline is made with `host`.
pub(crate) fn made(host: &HostShader) {
    for rule in [&NETS, &LEAVES] {
        if host.user_data.iter().any(|u| u.root == RootType::Other(rule.kind)) {
            let sum = host.dxil.iter().fold(0u64, |h, &b| (h ^ u64::from(b)).wrapping_mul(0x0000_0100_0000_01b3));
            rule.programs.lock().unwrap_or_else(|e| e.into_inner()).insert((host.dxil.len(), sum));
        }
    }
}

/// Every frame ([`crate::trial::frame`]'s caller): the lines.
pub fn frame() {
    static STEADY: AtomicU32 = AtomicU32::new(0);
    let mut steady = STEADY.load(Relaxed);
    let bound = trial::value(Name::FarCutMoves).unwrap_or(STILL);
    let now = moving(f32::from_bits(MOVED.load(Relaxed)), bound, &mut steady);
    STEADY.store(steady, Relaxed);
    MOVING.store(now, Relaxed);
    MOVING_FRAMES.fetch_add(u64::from(now), Relaxed);
    static SINCE: Mutex<Option<(Instant, u64)>> = Mutex::new(None);
    let mut since = SINCE.lock().unwrap_or_else(|e| e.into_inner());
    let (began, frames) = since.get_or_insert_with(|| (Instant::now(), 0));
    *frames += 1;
    if began.elapsed() < Duration::from_secs(10) {
        return;
    }
    if let Some((programs, all, ours)) = NETS.told(*frames) {
        tracing::info!(
            "far cut: {programs} programs, binds a frame {all}, of them {ours} by waves of {} pixels; the camera moving in {} of {frames} frames, \
             by {:.2} pixels in the last",
            trial::value(Name::FarCut).unwrap_or(WAVES),
            MOVING_FRAMES.swap(0, Relaxed),
            f32::from_bits(MOVED.load(Relaxed)),
        );
    }
    if let Some((programs, all, ours)) = LEAVES.told(*frames) {
        tracing::info!("leaf cut: {programs} programs, binds a frame {all}, of them {ours} with a fade {} times as steep", steep());
    }
    *since = None;
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A camera at `at`, turned by `yaw` radians about the third axis of the world, which its up is.
    fn at(at: [f32; 3], yaw: f32) -> Camera {
        let (s, c) = yaw.sin_cos();
        // Right, up, back.
        let matrix = [[c, s, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0], [s, -c, 0.0, 0.0], [at[0], at[1], at[2], 1.0]];
        Camera { matrix, near: 0.1, far: 10_000.0, fov_degrees: 50.0, aspect: 2288.0 / 960.0 }
    }

    #[test]
    fn c3glide_how_far_the_picture_moves() {
        let (still, height) = (at([-1157.7, -1456.9, 137.2], 0.4), 960.0);
        assert!(moved(&still, &still, height) < 0.01);
        // Up by a metre and a half: 1029 pixels to a slope of one, at 100 m.
        let up = moved(&still, &at([-1157.7, -1456.9, 138.7], 0.4), height);
        assert!((up - 1029.3 * 0.015).abs() < 0.2, "{up}");
        // A turn by a thousandth: a pixel in the middle, more at the edge.
        let turn = moved(&still, &at([-1157.7, -1456.9, 137.2], 0.401), height);
        assert!((1.0..2.5).contains(&turn), "{turn}");
        assert_eq!(moved(&still, &at([-1157.7, -1456.9, 137.2], 0.4 + std::f32::consts::PI), height), f32::INFINITY);
        assert_eq!(moved(&still, &at([f32::NAN, 0.0, 0.0], 0.4), height), f32::INFINITY);
    }

    #[test]
    fn c3glide_still_again_after_a_few_frames() {
        let mut steady = SETTLED;
        assert!(!moving(0.4, 0.5, &mut steady));
        assert!(moving(0.6, 0.5, &mut steady));
        for _ in 1..SETTLED {
            assert!(moving(0.0, 0.5, &mut steady));
        }
        assert!(!moving(0.0, 0.5, &mut steady));
        assert!(moving(f32::INFINITY, 0.5, &mut steady));
    }

    #[test]
    fn c3light_the_word_of_the_far_cut() {
        assert_eq!(word_of(0.0), 0);
        assert_eq!(word_of(f32::NAN), 0);
        assert_eq!(f32::from_bits(word_of(96.0)), 1.0 / 96.0);
        assert!(word(USER_FAR_CUT).is_some());
        assert_eq!([0.0, f32::NAN, 0.5].map(steep_of), [0; 3]);
        assert_eq!(f32::from_bits(steep_of(8.0)), 8.0);
        assert!(word(USER_LEAF_CUT).is_some());
        assert_eq!(word(larp_shader::emit::USER_LEAF_SWAY), None);
    }
}
