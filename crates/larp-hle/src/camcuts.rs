//! C3GLIDE: the title's camera cuts, said as they happen (a dev build's alone, docs/topics/live.md "The monitors").
//!
//! The title gives each frame's camera two marks at +0xa4: 4, its place has jumped; 8, its direction has. The upscaler, frame
//! generation and some sixty places more start afresh on them. Besides the marks a camera brings itself, the camera manager
//! (image+0xc6c630, once a frame) sets both where another camera leads than in the last frame (image+0xf603f0): the one with
//! the most weight in the blend, which is no cut only if the last one is still in the blend, or the new one blends from it.
//! This stands at that decision's one call and says each marked frame with what it was decided by.
//!
//! C3HUNT: the mod menu puts the player elsewhere by the live line's `tp` and `put`, and the title's own camera goes with him in
//! one frame: the same one leads before and after, so there was no mark, and the picture before leaked into those after
//! (c3hunt25: `tp` over 54 m, no cut). While such a command is being done ([`Expected`]) a frame whose camera has jumped gets
//! the marks here, right after the title's decision. The trial `jumpcut=0` leaves it to the title.

use std::fmt::Write as _;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering::Relaxed};

/// `call image+0xf603f0` in the manager's update.
const CALL: usize = 0xc6_cafb;
const CALL_BYTES: [u8; 5] = [0xe8, 0xf0, 0x38, 0x2f, 0x00];
const DECIDE: usize = 0xf6_03f0;
/// The camera that leads.
const LEADING: usize = 0x98c_1580;
/// The cameras in the blend: how many (u32), then 16 bytes each: the camera, its weight.
const BLEND_LEN: usize = 0x98c_15b4;
const BLEND: usize = 0x98c_15b8;
/// A camera that may be left without a cut, set by who knows of it.
const SPARED: usize = 0x99f_ece0;
/// The last frame's camera, as a frame's: its axes in three rows of 16 bytes, its place at +0x30, that place's cell at +0x3c
/// (two i16 of 32 m, east and north; image+0xf603f0 reckons with both so).
const LAST: usize = 0xa02_cf40;
/// A frame's marks, and a camera's running blend: what it blends from, how far it is.
const MARKS: usize = 0xa4;
const RUNNING: usize = 0x190;
const FROM: usize = 0x1a8;
const LEVEL: usize = 0x1b8;

static BASE: AtomicUsize = AtomicUsize::new(0);
static FRAMES: AtomicU64 = AtomicU64::new(0);
static LEADS: AtomicU64 = AtomicU64::new(0);
static CUTS: AtomicU64 = AtomicU64::new(0);

/// The commands under way that put the player elsewhere, and until when the last one's jump may still come (`now_us`): the
/// title's camera follows him some frames later.
static UNDER_WAY: AtomicU64 = AtomicU64::new(0);
static UNTIL_US: AtomicU64 = AtomicU64::new(0);
const AFTER_US: u64 = 500_000;
/// From one frame to the next no camera moves so far, nor turns so far (the cosine of 30 degrees), as in the mod menu's `cam`:
/// 60 m/s are 2.4 m a frame at 25 a second.
const FAR: f32 = 5.0;
const TURNED: f32 = 0.866;

/// While one of these lives, and half a second after it, a jump of the camera is a cut.
pub struct Expected(());

impl Expected {
    pub fn new() -> Expected {
        UNDER_WAY.fetch_add(1, Relaxed);
        Expected(())
    }
}

impl Default for Expected {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for Expected {
    fn drop(&mut self) {
        UNTIL_US.store(larp_gpu::livefeed::now_us() + AFTER_US, Relaxed);
        UNDER_WAY.fetch_sub(1, Relaxed);
    }
}

/// How far the camera went from `was` to `is` in metres, and the cosine of the angle it turned by.
fn went(was: &[[f32; 4]; 4], is: &[[f32; 4]; 4]) -> (f32, f32) {
    let at = |of: &[[f32; 4]; 4], i: usize| {
        let cell = of[3][3].to_bits();
        let cell = [cell as i16, (cell >> 16) as i16, 0][i];
        f64::from(of[3][i]) + f64::from(cell) * 32.0
    };
    let far = (0..3).map(|i| (at(is, i) - at(was, i)).powi(2)).sum::<f64>().sqrt() as f32;
    let same: f32 = (0..3).flat_map(|row| (0..3).map(move |i| (row, i))).map(|(row, i)| was[row][i] * is[row][i]).sum();
    (far, (same - 1.0) / 2.0)
}

/// The marks of a jump: 4 the place, 8 the direction.
fn jumped((far, turned): (f32, f32)) -> u16 {
    // (What is no number is no jump.)
    u16::from(far > FAR) << 2 | u16::from(turned < TURNED) << 3
}

fn read<T: Copy>(at: usize) -> T {
    // SAFETY: the title's own data at the known build's places, on the thread that has just used them.
    unsafe { (at as *const T).read_unaligned() }
}

/// Stands in for the decision: the title's, then what came of it.
unsafe extern "system" fn decide(before: usize, frame: usize) {
    let base = BASE.load(Relaxed);
    let spared: usize = read(base + SPARED);
    let brought = read::<u16>(frame + MARKS) & 0xc;
    // SAFETY: the function this call names, with its own arguments.
    unsafe { std::mem::transmute::<usize, unsafe extern "system" fn(usize, usize)>(base + DECIDE)(before, frame) };
    let frames = FRAMES.fetch_add(1, Relaxed) + 1;
    let leads: usize = read(base + LEADING);
    let changes = LEADS.fetch_add(u64::from(leads != before), Relaxed) + u64::from(leads != before);
    let mut marks = read::<u16>(frame + MARKS) & 0xc;
    let moved = went(&read(base + LAST), &read(frame));
    let expected = UNDER_WAY.load(Relaxed) > 0 || larp_gpu::livefeed::now_us() < UNTIL_US.load(Relaxed);
    let ours = if expected && larp_gpu::trial::on(larp_gpu::trial::Name::JumpCut, true) { jumped(moved) & !marks } else { 0 };
    if ours != 0 {
        marks |= ours;
        // SAFETY: the frame's marks, which the title's decision has just written on this thread and hands on after this.
        unsafe {
            let at = (frame + MARKS) as *mut u16;
            at.write_unaligned(at.read_unaligned() | ours);
        }
    }
    if marks == 0 {
        return;
    }
    let cuts = CUTS.fetch_add(1, Relaxed) + 1;
    let mut blend = String::new();
    for i in 0..read::<u32>(base + BLEND_LEN).min(8) as usize {
        let _ = write!(blend, " {:x}:{}", read::<usize>(base + BLEND + 16 * i), read::<f32>(base + BLEND + 16 * i + 8));
    }
    let running: usize = if leads == 0 { 0 } else { read(leads + RUNNING) };
    let by = if running == 0 { "none".into() } else { format!("from {:x} at {}", read::<usize>(running + FROM), read::<f32>(running + LEVEL)) };
    tracing::info!(
        "camera cut {cuts} (frame {frames}, lead changes {changes}): marks {marks:#x}, {brought:#x} brought, {ours:#x} by us; led \
         {before:x}, leads {leads:x}, its blend {by}; in the blend{blend}; spared {spared:x}; moved {:.2} m, turned {:.1} degrees",
        moved.0,
        moved.1.clamp(-1.0, 1.0).acos().to_degrees()
    );
}

/// Puts [`decide`] in the title's image at `base`, before it runs.
pub fn install(base: usize) {
    BASE.store(base, Relaxed);
    if CALL + 5 > crate::gametime::image_size(base) {
        return;
    }
    // SAFETY: a direct call of the known build's (its bytes are checked), and nothing of the title runs yet.
    match unsafe { larp_loader::call_site(base + CALL, &CALL_BYTES, decide as *const () as usize) } {
        Ok(()) => tracing::info!("camera cuts: each is said (a dev build)"),
        Err(e) => tracing::warn!(error = %e, "camera cuts: not watched"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A camera at `[x, y, z]` turned by `yaw` degrees, as a frame has it: the place within its cell, the cell behind it.
    fn camera(at: [f64; 3], yaw: f32) -> [[f32; 4]; 4] {
        let (sin, cos) = yaw.to_radians().sin_cos();
        let cell = [0, 1].map(|i| (at[i] / 32.0).floor() as i16);
        let within = |i: usize| (at[i] - f64::from(cell[i]) * 32.0) as f32;
        let cells = f32::from_bits(u32::from(cell[0] as u16) | u32::from(cell[1] as u16) << 16);
        [[cos, sin, 0.0, 0.0], [-sin, cos, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0], [within(0), within(1), at[2] as f32, cells]]
    }

    #[test]
    fn a_jump_is_told_from_a_drive_and_a_turn() {
        // Run c3hunt25's: 54 m north, of which 32 m are a cell's step.
        let was = camera([-1068.0, 86.0, 8.0], 10.0);
        let is = went(&was, &camera([-1068.0, 140.0, 8.0], 10.0));
        assert!((is.0 - 54.0).abs() < 0.01 && is.1 > 0.999, "{is:?}");
        assert_eq!(jumped(is), 4);
        // Over a cell's edge at 60 m/s and 25 a second, turning by 20 degrees.
        let is = went(&camera([31.0, -0.5, 8.0], 0.0), &camera([33.4, -0.5, 8.0], 20.0));
        assert!((is.0 - 2.4).abs() < 0.01 && (is.1.acos().to_degrees() - 20.0).abs() < 0.1, "{is:?}");
        assert_eq!(jumped(is), 0);
        assert_eq!(jumped(went(&was, &camera([-1068.0, 86.0, 8.0], 50.0))), 8);
        assert_eq!(jumped(went(&was, &camera([-1068.0, 86.0, 20.0], 190.0))), 12);
        assert_eq!(jumped((f32::NAN, f32::NAN)), 0);
    }

    #[test]
    fn a_jump_is_expected_while_a_command_lasts_and_a_little_after() {
        let now = || UNDER_WAY.load(Relaxed) > 0 || larp_gpu::livefeed::now_us() < UNTIL_US.load(Relaxed);
        let (one, two) = (Expected::new(), Expected::new());
        assert!(now());
        drop(one);
        assert_eq!(UNDER_WAY.load(Relaxed), 1);
        drop(two);
        assert!(UNDER_WAY.load(Relaxed) == 0 && now());
    }
}
