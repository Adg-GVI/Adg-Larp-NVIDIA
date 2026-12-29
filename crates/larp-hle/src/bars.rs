//! C3FIDELITY: the black bars of cutscenes and of the idle camera, left out on request (the setting
//! `black_bars`, `docs/topics/fidelity-ports.md` "Black bars").
//!
//! The title works out in one place how high and how wide its bars are, as parts of the picture (image
//! 0x141914670, a job of every update frame, called by image 0x141914660 alone), and what is drawn goes by the two
//! numbers: the quads and the two passes that paint black, the scissor of some fifteen passes, the HUD's place. 0 is
//! one of the title's own values (a shot as wide as the picture has it, and so does the title's start), so with 0
//! there are no bars, the scene fills the screen, and nothing is stretched. The scene is drawn behind them anyway
//! but for the rows the scissor leaves out. How far the bars are out ([`PROGRESS`]) stays the title's: its scripts
//! read it (image 0x143214090, 0x143214260, 0x143214300, 0x143214380), and so does one state of the interface (image
//! 0x140cab720), which goes on as with bars; what that changes on the screen is not known.
//!
//! Here the call at image 0x141914664 returns into ours first (`larp_loader::call_after`), which writes 0 over both
//! while the setting is off. The mod menu's "No black bars" (`Addons/zrox/game` `lab_bars.rs`, `hud.rs`) changes an
//! instruction inside the function instead and checks the code on both sides of it: this stays clear of all three,
//! so either switch works alone and each takes back only its own.
//!
//! While the title is paused the function leaves early and keeps its numbers: bars asked back in the pause menu
//! come back when the game goes on. Films (the intro's title cards) have their bars in the picture and keep them.
//!
//! `LARP_BLACK_BARS=on|off` wins over the file. `LARP_BLACK_BARS_EVERY=<s>` with the bars off: the title's own
//! bars in even windows of s seconds from the start, none in odd ones, for an A/B in one run. The line `black
//! bars:` comes every 5 s in which the title wanted some.
//!
//! The place was found by DriveLab (MIT) and checked for the mod menu by KLVS and Z-ROX; the setting is after
//! Fidelity-Hustler's `no_letterbox` (808squigg, 6068919, GPL-3.0-or-later), whose code patches one of the
//! instructions the mod menu checks and so was not taken.

use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering::Relaxed};
use std::time::{Duration, Instant};

/// `call 0x141914670` in 0x141914660, its only caller.
const CALL: usize = 0x191_4664;
const CALL_OLD: [u8; 5] = [0xE8, 7, 0, 0, 0];
/// The instructions that read how far the bars are out and that store the two numbers: what says that the function
/// is the one read. (Not the multiply between them, which the mod menu may have changed.)
const READS: (usize, [u8; 8]) = (0x191_4932, [0xC5, 0xFB, 0x10, 0x15, 0x92, 0xCD, 0xFA, 0x07]);
const STORES: (usize, [u8; 8]) = (0x191_4946, [0xC5, 0xF8, 0x13, 0x05, 0x8A, 0xCD, 0xFA, 0x07]);
/// How far the bars are out: f32, 0 to 1.
const PROGRESS: usize = 0x98C_16CC;
/// u8: there are bars this frame.
const ACTIVE: usize = 0x98C_16D5;
/// The height of the upper and the lower bar and the width of the left and the right one, parts of the picture:
/// two f32 on 8 bytes.
const SIZE: usize = 0x98C_16D8;

/// The bars stay as the title has them.
static SHOWN: AtomicBool = AtomicBool::new(true);
/// The windows of an A/B in seconds; 0: none.
static EVERY: AtomicU64 = AtomicU64::new(0);
static START: OnceLock<Instant> = OnceLock::new();
/// The hook is in; or why not.
static PLACED: OnceLock<Result<(), String>> = OnceLock::new();

/// One line's numbers: the updates with bars, by what became of them, and the largest sizes (f32 bits; none is
/// below 0, so their order is the numbers').
struct Tally {
    asked: AtomicU64,
    left_out: AtomicU64,
    kept: AtomicU64,
    zero: AtomicU64,
    height: AtomicU32,
    width: AtomicU32,
    given: AtomicU32,
}

static TALLY: Tally = Tally {
    asked: AtomicU64::new(0),
    left_out: AtomicU64::new(0),
    kept: AtomicU64::new(0),
    zero: AtomicU64::new(0),
    height: AtomicU32::new(0),
    width: AtomicU32::new(0),
    given: AtomicU32::new(0),
};

/// Whether the bars stay as the title has them (the setting).
pub fn ask(shown: bool) {
    SHOWN.store(shown, Relaxed);
}

/// What the menu says of the setting.
pub fn option_status() -> String {
    match PLACED.get() {
        Some(Err(why)) => format!("Not in this run: {why}."),
        _ => String::new(),
    }
}

/// Whether the bars are left out `elapsed` after the start: never while the setting has them, else always, or in
/// every second window of `every` seconds.
fn left_out(shown: bool, every: u64, elapsed: Duration) -> bool {
    !shown && (every == 0 || (elapsed.as_secs() / every) % 2 == 1)
}

/// The two sizes as they are to stand: `[height, width]`, the title's or none.
fn sizes(title: [f32; 2], out: bool) -> [f32; 2] {
    if out { [0.0; 2] } else { title }
}

impl Tally {
    /// One update with bars: the title's sizes, and those given.
    fn note(&self, title: [f32; 2], out: bool) {
        let size = |v: f32| if v > 0.0 { v.to_bits() } else { 0 };
        self.asked.fetch_add(1, Relaxed);
        if title == [0.0; 2] {
            self.zero.fetch_add(1, Relaxed);
        } else if out {
            self.left_out.fetch_add(1, Relaxed);
        } else {
            self.kept.fetch_add(1, Relaxed);
        }
        self.height.fetch_max(size(title[0]), Relaxed);
        self.width.fetch_max(size(title[1]), Relaxed);
        self.given.fetch_max(size(sizes(title, out)[0]), Relaxed);
    }

    /// The line's text, and the next line's numbers begin; `None` without bars.
    fn said(&self) -> Option<String> {
        let asked = self.asked.swap(0, Relaxed);
        let [left_out, kept, zero] = [&self.left_out, &self.kept, &self.zero].map(|n| n.swap(0, Relaxed));
        let [height, width, given] = [&self.height, &self.width, &self.given].map(|n| f32::from_bits(n.swap(0, Relaxed)));
        (asked != 0).then(|| {
            // (An update between two of the reads above is in one line's sum and the next one's parts.)
            let parts = left_out + kept + zero;
            format!(
                "asked={asked} left_out={left_out} kept={kept} zero_already={zero} title_height_max={height:.4} \
                 title_width_max={width:.4} given_height_max={given:.4}; checks {}",
                if parts.abs_diff(asked) <= 1 { "passed" } else { "FAILED: the parts are not the whole" }
            )
        })
    }
}

/// When 0x141914670 has returned (the title's update, once a frame).
fn after(_rcx: usize, base: usize) {
    write(base, left_out(SHOWN.load(Relaxed), EVERY.load(Relaxed), START.get().map_or(Duration::ZERO, Instant::elapsed)));
}

/// `after`, with the bars left out if `out`.
fn write(base: usize, out: bool) {
    // SAFETY: the image's own data (its places compared with the code in `install`); the title writes them in the
    // function that just returned, on this thread.
    unsafe {
        if ((base + ACTIVE) as *const u8).read_volatile() != 1 || ((base + PROGRESS) as *const f32).read_volatile() <= 0.0 {
            return;
        }
        let at = (base + SIZE) as *mut u64;
        let now = at.read_volatile();
        let title = [f32::from_bits(now as u32), f32::from_bits((now >> 32) as u32)];
        if out && now != 0 {
            // (Both at once, as the title stores them.)
            at.write_volatile(0);
        }
        TALLY.note(title, out);
    }
}

/// Every 5 s.
fn line() {
    if let Some(said) = TALLY.said() {
        let every = EVERY.load(Relaxed);
        tracing::info!(
            "black bars: {said}; setting {}{}",
            if SHOWN.load(Relaxed) { "on" } else { "off" },
            if every == 0 {
                String::new()
            } else {
                let window = START.get().map_or(0, |s| s.elapsed().as_secs() / every);
                format!(", window {window} of {every} s ({})", if window % 2 == 1 { "none" } else { "the title's" })
            }
        );
    }
}

/// Before the title runs.
pub fn install(base: usize) {
    let placed = place(base);
    match &placed {
        Ok(()) => {
            START.get_or_init(Instant::now);
            if let Some(every) = std::env::var("LARP_BLACK_BARS_EVERY").ok().and_then(|v| v.trim().parse::<u64>().ok()) {
                EVERY.store(every.min(3600), Relaxed);
            }
            larp_gpu::threadset::each_step(line);
            tracing::debug!("black bars: the setting `black_bars` switches them (title+{CALL:#x})");
        }
        Err(why) => tracing::warn!("black bars: {why}: cutscenes keep the title's"),
    }
    let _ = PLACED.set(placed);
}

fn place(base: usize) -> Result<(), String> {
    if crate::gametime::image_size(base) < SIZE + 8 {
        return Err("another build of the title".to_owned());
    }
    for (at, code) in [READS, STORES] {
        // SAFETY: inside the mapped image (its size, above).
        if unsafe { ((base + at) as *const [u8; 8]).read_unaligned() } != code {
            return Err(format!("other code at title+{at:#x}"));
        }
    }
    // SAFETY: a call of this build (its bytes are compared), of a function that returns to it; no title code runs yet.
    unsafe { larp_loader::call_after(base + CALL, &CALL_OLD, after, base) }.map_err(|e| format!("the call at title+{CALL:#x}: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The call names the function, and the two instructions around the multiply name the two places.
    #[test]
    fn the_places_belong_together() {
        let rel = |b: &[u8]| i32::from_le_bytes(b.try_into().unwrap()) as usize;
        assert_eq!(CALL + 5 + rel(&CALL_OLD[1..]), 0x191_4670);
        assert_eq!(READS.0 + 8 + rel(&READS.1[4..]), PROGRESS);
        assert_eq!(STORES.0 + 8 + rel(&STORES.1[4..]), SIZE);
        assert_eq!(SIZE % 8, 0);
    }

    #[test]
    fn they_go_with_the_setting_and_its_windows() {
        let at = Duration::from_secs;
        assert!(!left_out(true, 0, at(15)));
        assert!(!left_out(true, 10, at(15)), "the windows are of a run without bars");
        assert!(left_out(false, 0, at(0)));
        let by_ten = [0, 9, 10, 19, 20].map(|s| left_out(false, 10, at(s)));
        assert_eq!(by_ten, [false, false, true, true, false]);
        assert_eq!(sizes([0.0556, 0.1], true), [0.0, 0.0]);
        assert_eq!(sizes([0.0556, 0.1], false), [0.0556, 0.1]);
    }

    /// Every update is counted once, and the sizes are the largest of the line's.
    #[test]
    fn the_line_adds_up() {
        let t = Tally {
            asked: AtomicU64::new(0),
            left_out: AtomicU64::new(0),
            kept: AtomicU64::new(0),
            zero: AtomicU64::new(0),
            height: AtomicU32::new(0),
            width: AtomicU32::new(0),
            given: AtomicU32::new(0),
        };
        assert_eq!(t.said(), None);
        t.note([0.03, 0.0], false);
        t.note([0.0556, 0.0], true);
        t.note([0.0556, 0.0], true);
        t.note([0.0, 0.0], true);
        let said = t.said().unwrap();
        assert!(said.starts_with("asked=4 left_out=2 kept=1 zero_already=1 title_height_max=0.0556 "), "{said}");
        assert!(said.contains("given_height_max=0.0300; checks passed"), "{said}");
        assert_eq!(t.said(), None, "the next line begins anew");
    }

    /// The function hooked, on an image of the test's own: with bars the two numbers go to 0 and nothing else.
    #[test]
    fn only_the_two_sizes_are_written() {
        // (The stretch of the image that holds the three alone.)
        const FROM: usize = PROGRESS & !7;
        let mut image = [0u64; 8];
        let base = (image.as_mut_ptr() as usize).wrapping_sub(FROM);
        let put = |active: u8, out: f32, sizes: [f32; 2]| unsafe {
            ((base + ACTIVE) as *mut u8).write(active);
            ((base + PROGRESS) as *mut f32).write(out);
            ((base + SIZE) as *mut [f32; 2]).write(sizes);
        };
        let get = || unsafe { ((base + SIZE) as *const [f32; 2]).read() };
        put(1, 1.0, [0.0556, 0.02]);
        write(base, false);
        assert_eq!(get(), [0.0556, 0.02]);
        put(0, 1.0, [0.0556, 0.02]);
        write(base, true);
        assert_eq!(get(), [0.0556, 0.02], "no bars this frame");
        put(1, 0.5, [0.0278, 0.01]);
        write(base, true);
        assert_eq!(get(), [0.0, 0.0]);
        assert_eq!(unsafe { ((base + PROGRESS) as *const f32).read() }, 0.5);
        let kept = image.iter().filter(|&&w| w != 0).count();
        assert_eq!(kept, 2, "the byte and the progress alone");
    }
}
