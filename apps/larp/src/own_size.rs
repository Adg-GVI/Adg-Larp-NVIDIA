//! The render size of the title's own upscaler, on the grid its passes count with. C3LIGHT; `docs/topics/grain.md`
//! "Without an upscaler of ours".
//!
//! With `upscaler=off` the title's own temporal anti-aliasing answers. It takes two thirds of the output and cuts off what is
//! behind the point: 3840 x 2160 gives 2560 x 1440 on the console, 3440 x 1440 gives 2293 x 960. Its rays for water and glass
//! are traced at half the size, rounded down (1146), and the programs that lay them over the picture take how many pixels
//! share a ray from the two widths, rounded up:
//!
//! ```text
//! 2560 / 1280 = 2        -> 2
//! 2293 / 1146 = 2.0009   -> 3    (441c0b3940ddfa2d for water, 1069ceb574bc92ca for glass)
//! ```
//!
//! With 3 each pixel looks its ray up in another pixel's place, finds that the ray is not its own and leaves it out. DLSS and
//! FSR have their size from `larp_gpu::dlss` `render_size`, on a grid of 16; this gives the title's own the same.
//!
//! Two functions of the title's give a size: what the scene is drawn at, and what its anti-aliasing gives out before it is
//! spread over the screen. Both are rounded alike, so that two equal sizes stay equal.
//!
//! `LARP_OWN_SIZE=0` leaves the title's sizes. While the game runs: the byte the log names (1 ours, 0 the title's), then a
//! frame reset, which is when the title asks for them.

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};

const BUILD: &str = "b99f876b74d4a77f03af5f878223b27bd647b5c35a79d5decd9f716504239e93";
/// The two functions and their first instruction: `vmovss xmm0, [rcx + 90h]` and `vmovss xmm1, [rcx + 94h]`, the part of the
/// output each takes.
const RENDER: (usize, [u8; 8]) = (0x7E_9440, [0xC5, 0xFA, 0x10, 0x81, 0x90, 0x00, 0x00, 0x00]);
const GIVEN_OUT: (usize, [u8; 8]) = (0x7E_9380, [0xC5, 0xFA, 0x10, 0x89, 0x94, 0x00, 0x00, 0x00]);
/// As `larp_gpu::dlss` `GRID`: the title makes targets of a half, a quarter and a sixteenth of the size.
const GRID: i32 = 16;

static RENDER_AS_IT_WAS: AtomicUsize = AtomicUsize::new(0);
static GIVEN_OUT_AS_IT_WAS: AtomicUsize = AtomicUsize::new(0);
/// Ours, or the title's.
static OURS: AtomicBool = AtomicBool::new(true);
/// Sizes asked for, and those that were changed.
static ASKED: AtomicU64 = AtomicU64::new(0);
static CHANGED: AtomicU64 = AtomicU64::new(0);

type Size = (i32, i32);
type SizeOf = extern "system" fn(usize, *mut i32, *mut i32, i32, i32);

fn wanted(value: Option<&str>) -> bool {
    !matches!(value.map(|v| v.trim().to_ascii_lowercase()).as_deref(), Some("0" | "off" | "false" | "no"))
}

/// A side of the title's on the grid: the nearest line that is not past the output. The whole output stays what it is, and so
/// does what is no size.
fn side(title: i32, output: i32) -> i32 {
    if title <= 0 || title >= output || output < GRID {
        return title;
    }
    ((title + GRID / 2) / GRID).clamp(1, output / GRID) * GRID
}

fn size(title: Size, output: Size) -> Size {
    (side(title.0, output.0), side(title.1, output.1))
}

/// The line's text where it is not the last one's: a frame reset asks several times over.
fn news(last: &mut Option<(Size, Size, Size)>, title: Size, given: Size, output: Size) -> Option<String> {
    let now = (title, given, output);
    if *last == Some(now) {
        return None;
    }
    *last = Some(now);
    // How many pixels share a ray, as the title's programs count them.
    let share = |w: i32| (f64::from(w) / f64::from((w >> 1).max(1))).ceil();
    Some(format!(
        "{}x{} of {}x{} (the title's {}x{}), pixels to a ray {} (the title's {})",
        given.0,
        given.1,
        output.0,
        output.1,
        title.0,
        title.1,
        share(given.0),
        share(title.0)
    ))
}

/// The title's function, then its two results on the grid.
fn rounded(
    what: &str,
    original: &AtomicUsize,
    last: &Mutex<Option<(Size, Size, Size)>>,
    (own, width, height, out_width, out_height): (usize, *mut i32, *mut i32, i32, i32),
) {
    // SAFETY: what the detour stored before this could be reached: the function as it was.
    let original: SizeOf = unsafe { std::mem::transmute(original.load(Ordering::Acquire)) };
    original(own, width, height, out_width, out_height);
    // SAFETY: the two results the title's function has just written.
    let title = unsafe { (width.read(), height.read()) };
    let output = (out_width, out_height);
    let given = if OURS.load(Ordering::Relaxed) { size(title, output) } else { title };
    let asked = ASKED.fetch_add(1, Ordering::Relaxed) + 1;
    if given != title {
        CHANGED.fetch_add(1, Ordering::Relaxed);
        // SAFETY: as above.
        unsafe {
            width.write(given.0);
            height.write(given.1);
        }
    }
    let line = news(&mut last.lock().unwrap_or_else(|e| e.into_inner()), title, given, output);
    if let Some(line) = line {
        let changed = CHANGED.load(Ordering::Relaxed);
        tracing::info!("c3light own size: {what} {line}; asked={asked} changed={changed}");
    }
}

extern "system" fn render_size(own: usize, width: *mut i32, height: *mut i32, out_width: i32, out_height: i32) {
    static LAST: Mutex<Option<(Size, Size, Size)>> = Mutex::new(None);
    rounded("rendered", &RENDER_AS_IT_WAS, &LAST, (own, width, height, out_width, out_height));
}

extern "system" fn given_out_size(own: usize, width: *mut i32, height: *mut i32, out_width: i32, out_height: i32) {
    static LAST: Mutex<Option<(Size, Size, Size)>> = Mutex::new(None);
    rounded("given out", &GIVEN_OUT_AS_IT_WAS, &LAST, (own, width, height, out_width, out_height));
}

/// Detours the two functions in the image at `base`, if it is the build they are known for. Call before the title runs.
/// Whichever upscaler the run starts with: the menu may turn ours off later, and only the title's own asks these.
pub fn install(blake3_hex: &str, base: usize) {
    if !wanted(std::env::var("LARP_OWN_SIZE").ok().as_deref()) {
        OURS.store(false, Ordering::Relaxed);
    }
    // SAFETY: the image of this build is mapped at `base`; each function's first bytes are read.
    let is = |(at, code): &(usize, [u8; 8])| unsafe { *((base + at) as *const [u8; 8]) } == *code;
    if !blake3_hex.eq_ignore_ascii_case(BUILD) || !is(&RENDER) || !is(&GIVEN_OUT) {
        tracing::warn!("own size: the title's own upscaler is not known in this build; with it, its sizes stay as they are");
        return;
    }
    let places = [
        (&GIVEN_OUT, given_out_size as *const () as usize, &GIVEN_OUT_AS_IT_WAS),
        (&RENDER, render_size as *const () as usize, &RENDER_AS_IT_WAS),
    ];
    for ((at, code), hook, original) in places {
        // SAFETY: one whole instruction at the start of a function of this exact image, compared above, that no branch
        // targets and that is relative to nothing; the hook has the function's signature; no title code runs yet.
        if let Err(e) = unsafe { larp_loader::detour(base + at, code, &[], hook, original) } {
            // (One rounded without the other would make two equal sizes differ.)
            OURS.store(false, Ordering::Relaxed);
            tracing::warn!("own size: title+{at:#x} not placed: {e}; the title's own sizes stay as they are");
            return;
        }
    }
    tracing::info!(
        "own size: with upscaler=off {} (LARP_OWN_SIZE; switch={:#x})",
        if OURS.load(Ordering::Relaxed) { "rendered on a grid of 16" } else { "rendered at the title's size" },
        OURS.as_ptr() as usize
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    /// As the title's two functions reckon it.
    fn title(output: Size) -> Size {
        let two_thirds = f32::from_bits(0x3F2A_AAAB);
        ((output.0 as f32 * two_thirds) as i32, (output.1 as f32 * two_thirds) as i32)
    }

    /// As the title's resolve programs reckon it.
    fn pixels_to_a_ray(width: i32) -> i32 {
        (width as f32 * (1.0 / (width >> 1) as f32)).ceil() as i32
    }

    #[test]
    fn on_unless_told_off() {
        assert!(wanted(None) && wanted(Some("1")) && !wanted(Some(" Off ")) && !wanted(Some("0")));
    }

    #[test]
    fn the_console_s_size_stays_and_an_odd_one_goes_to_the_grid() {
        assert_eq!(title((3440, 1440)), (2293, 960));
        assert_eq!(size((2293, 960), (3440, 1440)), (2288, 960));
        assert_eq!(title((3840, 2160)), (2560, 1440));
        assert_eq!(size((2560, 1440), (3840, 2160)), (2560, 1440));
    }

    #[test]
    fn two_pixels_share_a_ray_at_every_output() {
        assert_eq!(pixels_to_a_ray(2293), 3, "the fault");
        for output in [(1280, 720), (1920, 1080), (2560, 1080), (2560, 1440), (3440, 1440), (3840, 1600), (3840, 2160), (5120, 1440)] {
            let (w, h) = size(title(output), output);
            assert_eq!((w % GRID, h % GRID), (0, 0), "{output:?}");
            assert_eq!((pixels_to_a_ray(w), pixels_to_a_ray(h)), (2, 2), "{output:?}: {w}x{h}");
            assert!(w <= output.0 && h <= output.1);
        }
    }

    #[test]
    fn the_whole_output_and_no_size_stay() {
        assert_eq!(size((1366, 768), (1366, 768)), (1366, 768));
        assert_eq!(size((0, -1), (3440, 1440)), (0, -1));
        assert_eq!(size((8, 8), (12, 12)), (8, 8));
        assert_eq!(side(1365, 1366), 1360, "never past the output");
    }

    #[test]
    fn a_line_once_for_each_size() {
        let mut last = None;
        let line = news(&mut last, (2293, 960), (2288, 960), (3440, 1440)).unwrap();
        assert_eq!(line, "2288x960 of 3440x1440 (the title's 2293x960), pixels to a ray 2 (the title's 3)");
        assert_eq!(news(&mut last, (2293, 960), (2288, 960), (3440, 1440)), None);
        assert!(news(&mut last, (2293, 960), (2293, 960), (3440, 1440)).is_some());
    }

    #[test]
    fn the_hook_rounds_what_the_title_s_function_wrote() {
        extern "system" fn as_it_was(_: usize, w: *mut i32, h: *mut i32, out_w: i32, out_h: i32) {
            let (tw, th) = title((out_w, out_h));
            // SAFETY: the test's own two numbers.
            unsafe {
                w.write(tw);
                h.write(th);
            }
        }
        let original = AtomicUsize::new(as_it_was as *const () as usize);
        let last = Mutex::new(None);
        let (mut w, mut h) = (0, 0);
        rounded("rendered", &original, &last, (0, &raw mut w, &raw mut h, 3440, 1440));
        assert_eq!((w, h), (2288, 960));
        assert!(CHANGED.load(Ordering::Relaxed) >= 1 && ASKED.load(Ordering::Relaxed) >= 1);
    }
}
