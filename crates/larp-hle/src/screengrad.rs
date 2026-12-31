//! C3HUNT: the title's screen gradient (dev builds, docs/topics/live.md "Switches while it runs").
//!
//! The title's time cycle has a gradient over the picture's height, three colours with a height for the middle one, and another over its
//! width. FUN_14162ddb0, once a frame, hands them with the other numbers of the post effects on to the composite; no other code reads
//! them. This stands at that function's one call. It reads the live values there, and while a trial says `gradient=` puts others in their
//! place for the length of the call: 1 none, 2 without the scene's statistics, 3 smoothed whole by the title's own number. The line every
//! ten seconds, and at each change of the trial, says what the title asked for, by which hour and which number of the weather, how far it
//! bends at its knee, and in how many frames the composite's block held what was handed on.

use std::fmt::Write as _;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::time::{Duration, Instant};

use larp_gpu::trial::{self, Name};

/// `call image+0x162ddb0`, all that image+0x162dda0 does.
const CALL: usize = 0x162_dda4;
const CALL_BYTES: [u8; 5] = [0xe8, 0x07, 0x00, 0x00, 0x00];
const HAND_ON: usize = 0x162_ddb0;

/// The time cycle's live values, an f32 each; the gradient's are the 688th to the 737th (the order of the title's table of parameters).
const VALUES: usize = 0xab4_8d3c;
const FIRST: usize = 688;
const COUNT: usize = 50;
/// From [`FIRST`]: the three colours, the knee's height, two shifts, the colours' factors, their fades, the smoothing, the factors of the
/// scene's statistics; the same over the width; five numbers of the statistics; the least a colour may be.
const COLOURS: usize = 0;
const KNEE: usize = 9;
const FACTORS: usize = 12;
const FADES: usize = 15;
const SMOOTH: usize = 18;
const STATISTICS: usize = 19;
const ACROSS: usize = 22;
const LEAST: usize = 49;

/// The numbers the time cycle's modifiers go by: where they lie (a pointer), which is the hour, and all their names (a pointer to pairs of
/// a name's joaat and a number, and how many).
const CONTROLS: usize = 0xab4_6958;
const HOUR_AT: usize = 0xab4_7ee0;
const NAMES: usize = 0xab4_7ec8;
const NAMES_LEN: usize = 0xab4_7ed0;
/// joaat("gradient"): the weather's own number for this.
const GRADIENT: u32 = 0xc76c_8678;

/// The post effects' block: which of them this frame's is, how long one is, where they begin, and in it the knee's height, the three
/// factors with the smoothing, and the statistics' three.
const TURN: usize = 0xa21_0d10;
const BLOCK: usize = 0x918_8cd0;
const BLOCK_LEN: usize = 0x1_1e50;
const IN_BLOCK: [(usize, usize, usize); 4] = [(0x32c, KNEE, 1), (0x340, FACTORS, 3), (0x34c, SMOOTH, 1), (0x350, STATISTICS, 3)];

const EVERY: Duration = Duration::from_secs(10);

static BASE: AtomicUsize = AtomicUsize::new(0);

type Values = [f32; COUNT];

/// What the trial hands on in place of `own`.
fn changed(own: &Values, trial: u32) -> Values {
    let mut to = *own;
    let mut set = |from: usize, n: usize, v: f32| to[from..from + n].fill(v);
    for half in [0, ACROSS] {
        if trial == 1 {
            set(half + COLOURS, 9, 1.0);
            set(half + FACTORS, 6, 1.0);
            set(half + SMOOTH, 1, 0.0);
            set(LEAST, 1, 0.0);
        }
        if trial == 1 || trial == 2 {
            set(half + STATISTICS, 3, 0.0);
        }
    }
    if trial == 3 {
        set(SMOOTH, 1, 1.0);
    }
    to
}

/// The colours at the upper edge, the knee and the lower edge, without the statistics.
fn colours(v: &Values) -> [[f32; 3]; 3] {
    std::array::from_fn(|at| std::array::from_fn(|c| (v[COLOURS + 3 * at + c] * v[FACTORS + at] * v[FADES + at]).max(v[LEAST])))
}

/// By how much its slope turns at the knee, per height of the picture and as a share of the light there (green), without the statistics.
fn turn(v: &Values) -> f32 {
    let [top, middle, bottom] = colours(v).map(|c| c[1]);
    let middle = middle + v[SMOOTH] * (0.5 * (top + bottom) - middle);
    let knee = v[KNEE];
    ((bottom - middle) * knee / (1.0 - knee) + (top - middle) * (1.0 - knee) / knee) / middle
}

fn read<T: Copy>(at: usize) -> T {
    // SAFETY: the title's own data at the known build's places, on the thread that hands it on.
    unsafe { (at as *const T).read_unaligned() }
}

/// The hour the modifiers go by (0 to 1), and the weather's own number for the gradient.
fn by(base: usize) -> [Option<f32>; 2] {
    let (values, names): (usize, usize) = (read(base + CONTROLS), read(base + NAMES));
    if values == 0 || names == 0 {
        return [None; 2];
    }
    let count = usize::from(read::<u16>(base + NAMES_LEN));
    let hour = Some(read::<u32>(base + HOUR_AT) as usize).filter(|i| *i < count);
    let gradient = (0..count).find(|i| read::<u32>(names + 8 * i) == GRADIENT);
    [hour, gradient].map(|i| i.map(|i| read(values + 4 * i)))
}

/// Whether this frame's block holds what was handed on.
fn held(base: usize, v: &Values) -> bool {
    let block = base + BLOCK + (read::<u32>(base + TURN) as usize & 7) * BLOCK_LEN;
    IN_BLOCK.iter().all(|&(at, from, n)| (0..n).all(|i| read::<u32>(block + at + 4 * i) == v[from + i].to_bits()))
}

struct Said {
    at: Instant,
    trial: u32,
    frames: u64,
    held: u64,
}

fn line(own: &Values, [hour, gradient]: [Option<f32>; 2], trial: u32, handed: [u64; 2]) -> String {
    let [top, middle, bottom] = colours(own);
    let n = |v: Option<f32>| v.map_or("?".to_owned(), |v| format!("{v:.4}"));
    let mut text = format!(
        "screen gradient: the title asks for top {top:.3?}, middle {middle:.3?}, bottom {bottom:.3?}, knee at {:.4} of the height, smoothed {}, by \
         the scene's statistics x {:?}, at least {}; hour {}, the weather's number {}; it turns by {:.2} at the knee",
        own[KNEE],
        own[SMOOTH],
        &own[STATISTICS..STATISTICS + 3],
        own[LEAST],
        n(hour),
        n(gradient),
        turn(own),
    );
    let ours = changed(own, trial);
    let _ = write!(
        text,
        "; trial {trial}: by {:.2}, statistics x {:?}; held by the composite's block in {} of {} frames",
        turn(&ours),
        &ours[STATISTICS..STATISTICS + 3],
        handed[1],
        handed[0],
    );
    text
}

/// Stands in for the call: the title's, with the trial's values in place of its own for its length.
unsafe extern "system" fn hand_on() {
    let base = BASE.load(Relaxed);
    let own: Values = read(base + VALUES + 4 * FIRST);
    let trial = trial::value(Name::Gradient).map_or(0, |v| v.clamp(0.0, 3.0) as u32);
    let ours = changed(&own, trial);
    // SAFETY: the title's own floats, which its other threads neither read nor write while it hands them on.
    let put = |v: &Values| unsafe { ((base + VALUES + 4 * FIRST) as *mut Values).write_unaligned(*v) };
    if trial != 0 {
        put(&ours);
    }
    // SAFETY: the function this call names; it has no arguments.
    unsafe { std::mem::transmute::<usize, unsafe extern "system" fn()>(base + HAND_ON)() };
    if trial != 0 {
        put(&own);
    }
    static SAID: Mutex<Option<Said>> = Mutex::new(None);
    if trial::on(Name::ExposureTrace, false) {
        crate::exposure::trace_pair(base);
    }
    let mut said = SAID.lock().unwrap_or_else(|e| e.into_inner());
    let said = said.get_or_insert_with(|| Said { at: Instant::now(), trial, frames: 0, held: 0 });
    // A trial that ends is told with its own frames, not with the next one's.
    if said.at.elapsed() >= EVERY || said.trial != trial {
        tracing::info!("{}", line(&own, by(base), said.trial, [said.frames, said.held]));
        *said = Said { at: Instant::now(), trial, frames: 0, held: 0 };
    }
    said.frames += 1;
    said.held += u64::from(held(base, &ours));
}

/// Puts [`hand_on`] in the title's image at `base`, before it runs.
pub fn install(base: usize) {
    BASE.store(base, Relaxed);
    if CALL + 5 > crate::gametime::image_size(base) {
        return;
    }
    // SAFETY: a direct call of the known build's (its bytes are checked), and nothing of the title runs yet.
    match unsafe { larp_loader::call_site(base + CALL, &CALL_BYTES, hand_on as *const () as usize) } {
        Ok(()) => tracing::info!("screen gradient: said every ten seconds, and a trial's to change (a dev build)"),
        Err(e) => tracing::warn!(error = %e, "screen gradient: not watched"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// All ones, then the three factors, the knee and the statistics' factors.
    fn gradient(factors: [f32; 3], knee: f32, statistics: f32) -> Values {
        let mut v = [1.0; COUNT];
        for half in [0, ACROSS] {
            v[half + KNEE] = 0.5;
            v[half + SMOOTH] = 0.0;
            v[half + STATISTICS..half + STATISTICS + 3].fill(statistics);
        }
        v[LEAST] = 0.1;
        v[FACTORS..FACTORS + 3].copy_from_slice(&factors);
        v[KNEE] = knee;
        v
    }

    #[test]
    fn a_trial_takes_the_knee_away_and_leaves_the_rest() {
        // Heavy rain at 14:05 by the title's data.
        let own = gradient([2.53, 0.8, 0.45], 0.51, 3.0);
        assert!((turn(&own) - 1.62).abs() < 0.01, "{}", turn(&own));
        assert_eq!(changed(&own, 0), own);
        let none = changed(&own, 1);
        assert_eq!((turn(&none), none[KNEE], none[LEAST]), (0.0, 0.51, 0.0));
        assert!(colours(&none).iter().flatten().all(|c| *c == 1.0) && none[STATISTICS] == 0.0 && none[ACROSS + STATISTICS] == 0.0);
        let bare = changed(&own, 2);
        assert_eq!((turn(&bare), bare[STATISTICS + 2], bare[ACROSS + STATISTICS + 2]), (turn(&own), 0.0, 0.0));
        let smooth = changed(&own, 3);
        assert!(turn(&smooth).abs() < 0.1 && smooth[STATISTICS] == 3.0, "{}", turn(&smooth));
        // (The numbers over the width stand between: nothing else moved.)
        assert_eq!(own.iter().zip(&smooth).filter(|(a, b)| a != b).count(), 1);
    }

    #[test]
    fn the_line_says_what_is_asked_and_what_the_trial_gives() {
        let own = gradient([2.53, 0.8, 0.45], 0.51, 3.0);
        let said = line(&own, [Some(0.5868), Some(0.7)], 1, [600, 599]);
        for part in ["top [2.530, 2.530, 2.530]", "knee at 0.5100", "hour 0.5868, the weather's number 0.7000", "turns by 1.62", "trial 1: by 0.00", "599 of 600"] {
            assert!(said.contains(part), "{part}: {said}");
        }
        assert!(line(&own, [None; 2], 0, [1, 1]).contains("hour ?, the weather's number ?"));
    }
}
