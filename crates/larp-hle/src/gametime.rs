//! Ours (not larp's): the title's game step at real time below 15 fps, and a meter of
//! game speed (docs/topics/display.md "Game time"). Retail b99f876b only; every site is
//! checked byte for byte first.
//!
//! How the title steps its world (image+0x22264d0, once a frame): it reads
//! QueryPerformanceCounter, takes the seconds since the last frame, and has image+0x2226040
//! make each clock's step of it: clamped to at most 1/15 s (a shared constant,
//! image+0x6159ec0) and at least the floor (1/3000 s, image+0x6847660, or, while
//! image+0x7453cc0 is set, 1/frame rate, image+0x6849844). So a frame slower than 66.7 ms
//! advances the world only 66.7 ms (at 12 fps: 0.8x, slow motion).
//!
//! The floor and the frame interval are larp's: its `frame_rate` setting (`LARP_FRAME_RATE`,
//! 30/40/60) is the title's own `frameRateLimit`, from which the title makes both
//! (larp-game `settings.rs`). What larp leaves is the ceiling: `VICTORY_GAME_TIME` (on unless
//! `0`) points the step function's two loads of image+0x6159ec0 (not the constant, which
//! other code shares) at a float of ours, `VICTORY_GAME_DT_MAX` seconds (0.25 by default).
//!
//! The meter (`VICTORY_GAME_SPEED_LOG`, on unless `0`) logs every 5 s how far the title's
//! game clock (image+0xabbef40, milliseconds) went against real time ("game speed"), and the
//! world's time of day (image+0xab5cdd0: hour, minute as u32), "world clock HH:MM".

use std::sync::atomic::{AtomicUsize, Ordering};

/// The step function.
const STEP_FN: usize = 0x222_6040;
/// `vmovss xmm, [rip+disp]` loads of the ceiling (image+0x6159ec0): where each instruction
/// starts and its ModRM byte.
const CEILING_LOADS: [(usize, u8); 2] = [(0x222_6045, 0x1d), (0x222_6833, 0x05)];
const CEILING: usize = 0x615_9ec0;
/// The floor while the frame rate is held (1/frame rate; the title writes it).
const FLOOR_LOCKED: usize = 0x684_9844;
/// The game clock: milliseconds (u32), then at +0xc its step (seconds).
const GAME_CLOCK: usize = 0xabb_ef40;
/// The clock stepped without clamps (scale 1): real time as the title sees it.
const RAW_CLOCK: usize = 0xa94_3788;
/// The world clock's hour and minute (u32 each).
pub(crate) const WORLD_HOUR: usize = 0xab5_cdd0;
/// The front end's frame budget (microseconds; 1e6 / the frame rate).
const FRAME_BUDGET_US: usize = 0x98f_84ac;

/// Our ceiling (an f32), 0 when nothing was patched.
static SLOT: AtomicUsize = AtomicUsize::new(0);

/// Whether the step's ceiling is ours (`VICTORY_GAME_TIME`, on unless `0`).
pub fn on() -> bool {
    std::env::var_os("VICTORY_GAME_TIME").is_none_or(|v| v != "0")
}

/// The ceiling asked for (`VICTORY_GAME_DT_MAX`, seconds; 0.25 by default).
pub(crate) fn ceiling_wanted() -> f32 {
    parse_ceiling(std::env::var("VICTORY_GAME_DT_MAX").ok().as_deref())
}

pub(crate) fn parse_ceiling(value: Option<&str>) -> f32 {
    value
        .and_then(|v| v.trim().parse::<f32>().ok())
        .filter(|s| (0.01..=2.0).contains(s))
        .unwrap_or(0.25)
}

/// The title's step: a frame's seconds clamped as image+0x2226040 does (time scale 1).
#[cfg(test)]
pub(crate) fn step(seconds: f32, ceiling: f32, floor: f32) -> f32 {
    let s = if seconds < floor { floor } else { seconds };
    s.min(ceiling)
}

/// `vmovss xmm, [rip+disp]` with that ModRM byte.
pub(crate) fn vmovss(modrm: u8) -> [u8; 4] {
    [0xc5, 0xfa, 0x10, modrm]
}

/// Reads a value of the title's image.
fn read<T: Copy>(at: usize) -> T {
    // SAFETY: inside the mapped image (offsets checked against its size in `install`).
    unsafe { (at as *const T).read_volatile() }
}

/// The image's size, from its own headers.
pub(crate) fn image_size(base: usize) -> usize {
    // SAFETY: the mapped image's DOS and PE headers.
    unsafe {
        let pe = base + (base as *const u8).add(0x3c).cast::<u32>().read_unaligned() as usize;
        (pe as *const u8).add(0x50).cast::<u32>().read_unaligned() as usize
    }
}

/// Patches the ceiling's loads and starts the meter, in the title's image at `base` (before
/// it runs).
pub fn install(base: usize) {
    if let Err(why) = known(base) {
        tracing::info!(why, "game time: not this title's build; no step fix, no game-speed meter");
        return;
    }
    #[cfg(feature = "monitors")]
    BASE.store(base, Ordering::Relaxed);
    if on() {
        match patch(base) {
            Ok(slot) => {
                SLOT.store(slot, Ordering::Relaxed);
                tracing::info!(
                    ceiling_s = ceiling_wanted(),
                    "game time: the title's step follows real time up to the ceiling (VICTORY_GAME_TIME, VICTORY_GAME_DT_MAX); \
                     the floor and frame interval are larp's frame_rate"
                );
            }
            Err(why) => tracing::warn!(why, "game time: the title's step is left as it is"),
        }
    }
    if std::env::var_os("VICTORY_GAME_SPEED_LOG").is_none_or(|v| v != "0") {
        let _ = std::thread::Builder::new().name("victory game speed".into()).spawn(move || meter(base));
    }
}

/// The image, once it is known to be the retail build's.
#[cfg(feature = "monitors")]
static BASE: AtomicUsize = AtomicUsize::new(0);
/// While this byte is set the floor is [`FLOOR_LOCKED`].
#[cfg(feature = "monitors")]
const LOCKED: usize = 0x745_3cc0;

/// C3LIVE: the title's clock goes on by at least `step` seconds a frame, for `most` seconds or until asked again with 0: the
/// world's load waits by that clock (25 s of it), so a run that only wants to be in play has it pass quickly
/// (docs/topics/live.md "The start"). A dev build's alone.
#[cfg(feature = "monitors")]
pub fn least_step(step: f32, most: f32) -> Result<String, String> {
    use std::sync::Mutex;
    use std::sync::atomic::AtomicU32;
    /// What the title had there, while ours is; and which asking the last one was.
    static OWN: Mutex<Option<(f32, u8)>> = Mutex::new(None);
    static ASKED: AtomicU32 = AtomicU32::new(0);
    fn put(base: usize, value: f32, locked: u8) {
        // SAFETY: two values of the title's writable data, which it reads once a frame and writes when its frame rate is set.
        unsafe {
            ((base + FLOOR_LOCKED) as *mut f32).write_volatile(value);
            ((base + LOCKED) as *mut u8).write_volatile(locked);
        }
    }
    fn back(base: usize) {
        if let Some((value, locked)) = OWN.lock().unwrap_or_else(|e| e.into_inner()).take() {
            put(base, value, locked);
        }
    }
    let base = BASE.load(Ordering::Relaxed);
    if base == 0 {
        return Err("not the retail build".into());
    }
    let this = ASKED.fetch_add(1, Ordering::Relaxed) + 1;
    if step <= 0.0 {
        back(base);
    } else {
        let mut own = OWN.lock().unwrap_or_else(|e| e.into_inner());
        own.get_or_insert_with(|| (read(base + FLOOR_LOCKED), read(base + LOCKED)));
        put(base, step.min(0.2), 1);
        drop(own);
        let _ = std::thread::Builder::new().name("live clock".into()).spawn(move || {
            std::thread::sleep(std::time::Duration::from_secs_f32(most.clamp(1.0, 120.0)));
            if ASKED.load(Ordering::Relaxed) == this {
                back(base);
            }
        });
    }
    let now = format!("a frame's least step {:.1} ms, locked {}", read::<f32>(base + FLOOR_LOCKED) * 1000.0, read::<u8>(base + LOCKED));
    tracing::info!("live: the title's clock: {now}");
    Ok(now)
}

/// Whether the image at `base` is the retail build's: big enough for the clocks, and the
/// step function's first bytes (`test r9b, r9b; je +0x51`).
fn known(base: usize) -> Result<(), &'static str> {
    let size = image_size(base);
    if GAME_CLOCK + 0x20 > size || RAW_CLOCK + 0x20 > size || FRAME_BUDGET_US + 4 > size {
        return Err("the image is smaller than the retail build's");
    }
    // SAFETY: inside the image.
    let head = unsafe { std::slice::from_raw_parts((base + STEP_FN) as *const u8, 5) };
    if head != [0x45, 0x84, 0xc9, 0x74, 0x51] {
        return Err("the step function is not the retail build's");
    }
    Ok(())
}

/// The new bytes of a load at `at` (instruction start) of `[rip+disp]` aimed at `to`.
pub(crate) fn aimed(at: usize, head: [u8; 4], to: usize) -> Option<[u8; 8]> {
    let disp = i32::try_from(to as i64 - (at + 8) as i64).ok()?;
    let mut bytes = [0; 8];
    bytes[..4].copy_from_slice(&head);
    bytes[4..].copy_from_slice(&disp.to_le_bytes());
    Some(bytes)
}

fn patch(base: usize) -> Result<usize, &'static str> {
    let slot = larp_loader::near_data(base + STEP_FN, 16).map_err(|_| "no memory within 2 GB")?;
    // SAFETY: our own block, zeroed and writable.
    unsafe { (slot as *mut f32).write_volatile(ceiling_wanted()) };
    for (at, modrm) in CEILING_LOADS {
        let old = aimed(base + at, vmovss(modrm), base + CEILING).ok_or("the ceiling is out of reach")?;
        let new = aimed(base + at, vmovss(modrm), slot).ok_or("our slot is beyond 2 GB")?;
        // SAFETY: the title's code, not running yet; its bytes are compared first.
        unsafe { larp_loader::patch(base + at, &old, &new) }.map_err(|_| "a load of the step's ceiling is not the retail build's")?;
    }
    Ok(slot)
}

/// Logs the game speed every 5 s.
fn meter(base: usize) {
    use std::time::{Duration, Instant};
    let title_ceiling: f32 = read(base + CEILING);
    let mut since = Instant::now();
    let mut game: u32 = read(base + GAME_CLOCK);
    let mut raw: u32 = read(base + RAW_CLOCK);
    let mut frames = larp_gpu::frame::current();
    loop {
        std::thread::sleep(Duration::from_millis(500));
        let real = since.elapsed();
        if real < Duration::from_secs(5) {
            continue;
        }
        let (g, r, n): (u32, u32, u64) = (read(base + GAME_CLOCK), read(base + RAW_CLOCK), larp_gpu::frame::current());
        let game_s = f64::from(g.wrapping_sub(game)) / 1000.0;
        let raw_s = f64::from(r.wrapping_sub(raw)) / 1000.0;
        let real_s = real.as_secs_f64();
        let fps = n.saturating_sub(frames) as f64 / real_s;
        let ceiling = match SLOT.load(Ordering::Relaxed) {
            0 => title_ceiling,
            s => read::<f32>(s),
        };
        tracing::info!(
            "game speed: {real_s:.2} s real, game clock {game_s:.2} s ({:.2}x), title's unclamped clock {raw_s:.2} s ({:.2}x), \
             {fps:.1} fps, step now {:.1} ms, ceiling {:.1} ms, floor while locked {:.1} ms, \
             front-end budget {} us, world clock {:02}:{:02}",
            game_s / real_s,
            raw_s / real_s,
            read::<f32>(base + GAME_CLOCK + 0xc) * 1000.0,
            ceiling * 1000.0,
            read::<f32>(base + FLOOR_LOCKED) * 1000.0,
            read::<u32>(base + FRAME_BUDGET_US),
            read::<u32>(base + WORLD_HOUR),
            read::<u32>(base + WORLD_HOUR + 4),
        );
        (since, game, raw, frames) = (Instant::now(), g, r, n);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Real time over a second of frames of `ms` each, as the title's game clock would see it.
    fn speed(ms: f32, ceiling: f32, floor: f32) -> f32 {
        let frames = (1000.0 / ms).round();
        frames * step(ms / 1000.0, ceiling, floor) / (frames * ms / 1000.0)
    }

    #[test]
    fn the_titles_ceiling_slows_slow_frames() {
        let (ceiling, floor) = (1.0 / 15.0, 1.0 / 60.0);
        // 80 ms frames (12.5 fps): 66.7 / 80, slow motion.
        assert!((speed(80.0, ceiling, floor) - 0.833).abs() < 0.01);
        // larp's 60 fps floor at 60 fps and at larpplay3's 23 fps: real time.
        assert!((speed(1000.0 / 60.0, ceiling, floor) - 1.0).abs() < 0.01);
        assert!((speed(1000.0 / 23.0, ceiling, floor) - 1.0).abs() < 0.01);
    }

    #[test]
    fn with_our_ceiling_slow_frames_are_real_time() {
        let (ceiling, floor) = (parse_ceiling(None), 1.0 / 60.0);
        assert_eq!(ceiling, 0.25);
        for ms in [1000.0 / 60.0, 1000.0 / 30.0, 66.7, 80.0, 120.0, 200.0] {
            assert!((speed(ms, ceiling, floor) - 1.0).abs() < 1e-4, "{ms} ms");
        }
        // Past the ceiling (a load hitch), a quarter second at most.
        assert!((step(1.0, ceiling, floor) - 0.25).abs() < 1e-6);
        assert_eq!(parse_ceiling(Some(" 0.1 ")), 0.1);
        assert_eq!(parse_ceiling(Some("5")), 0.25);
        assert_eq!(parse_ceiling(Some("x")), 0.25);
    }

    /// The loads' bytes as Ghidra shows them in the retail build (title 0x142226045:
    /// `c5 fa 10 1d 73 3e f3 03`, `vmovss xmm3, [0x146159ec0]`), and re-aimed.
    #[test]
    fn the_ceiling_loads_are_reaimed() {
        let base = 0x1_4000_0000;
        let old = aimed(base + 0x222_6045, vmovss(0x1d), base + CEILING).unwrap();
        assert_eq!(old, [0xc5, 0xfa, 0x10, 0x1d, 0x73, 0x3e, 0xf3, 0x03]);
        let new = aimed(base + 0x222_6045, vmovss(0x1d), base + 0x222_6045 + 8 + 0x100).unwrap();
        assert_eq!(new[4..], 0x100i32.to_le_bytes());
        assert!(aimed(0, vmovss(0x05), 0x1_0000_0000).is_none());
    }
}
