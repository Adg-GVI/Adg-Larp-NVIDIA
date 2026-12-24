//! CGBJ C3DLSS5 (from the C3LESSONS audit): frame generation switches on
//! only once the title's frames are steady, at the start and again after
//! each of the layer's own switch-offs (`crate::dlssfg`).
//!
//! Core 2's lesson (`docs/history/core2.md` "C2FG2", `docs/topics/display.md`):
//! frame generation switched on at the world's start, while pipelines were
//! still being made and presents were seconds apart, lost the device 21
//! presents later (Xid 13). larp switched it on 1 s into a run while 39,000
//! pipelines were being made and one present interval was 1,982 ms
//! (play-20261206-033728).
//!
//! The gate ([`presented`], every present of the title's): it opens after
//! [`STEADY`] of presents each under [`GAP`] after the one before, each with
//! the inputs frame generation takes (not a menu or a loading screen), and
//! none while a host pipeline was being made or queued. Once open it stays
//! open (a long frame later is Streamline's to handle, which resets its
//! frame timer above 100 ms) until the layer switches frame generation off
//! itself ([`close`]; none since CGBJ C3NORT errors76); then it waits for
//! steady frames again.
//! `LARP_FG_SETTLE=0` leaves it open from the start. While it is shut and
//! frame generation is asked for, [`say_held`] says every 10 s what the
//! presents did to the stretch, and which upscaler answers (the inputs come
//! from the layer's upscaler dispatch: CGBJ C3NORT fg).

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::time::{Duration, Instant};

/// How long the frames must be steady.
const STEADY: Duration = Duration::from_secs(2);
/// The longest present interval that counts as steady: Streamline resets
/// its frame timer above it.
const GAP: Duration = Duration::from_millis(100);

/// Presents frame generation was held off at (since the last report).
pub(crate) static HELD: AtomicU64 = AtomicU64::new(0);

/// CGBJ C3NORT fg: presents [`presented`] counted while the gate was shut, all of them and by
/// what they did to the steady stretch (no inputs: no upscaler dispatch of the layer's; pipelines
/// being made or queued; over [`GAP`] after the one before; kept it), since the last
/// [`say_held`]. The kinds add up to the presents.
static SEEN: AtomicU64 = AtomicU64::new(0);
static BY: [AtomicU64; 4] = [const { AtomicU64::new(0) }; 4];
const NO_INPUTS: usize = 0;
const MAKING: usize = 1;
const LONG_GAP: usize = 2;
const KEPT: usize = 3;

static OPEN: AtomicBool = AtomicBool::new(false);
/// "On" was said since the gate last opened.
static SAID_ON: AtomicBool = AtomicBool::new(false);

struct Clock {
    /// The last present.
    last: Option<Instant>,
    /// The first present of the steady stretch.
    since: Option<Instant>,
    /// What last broke the stretch.
    broke: &'static str,
}

static CLOCK: Mutex<Clock> = Mutex::new(Clock { last: None, since: None, broke: "no present yet" });

impl Clock {
    /// A present at `now` counted while the gate is shut (`pipelines`: host pipelines being made or
    /// queued): its kind; a kind other than [`KEPT`] breaks the steady stretch.
    fn present(&mut self, now: Instant, inputs: bool, pipelines: u64) -> usize {
        let gap = self.last.replace(now).map(|t| now.duration_since(t));
        let (broke, kind) = if !inputs {
            (
                Some(
                    "a present without frame generation's inputs (a menu, a loading screen, or no upscaler \
                     dispatch of the layer's)",
                ),
                NO_INPUTS,
            )
        } else if pipelines > 0 {
            (Some("pipelines being made"), MAKING)
        } else if gap.is_none_or(|g| g > GAP) {
            (Some("a present over 100 ms after the one before"), LONG_GAP)
        } else {
            (None, KEPT)
        };
        match broke {
            Some(why) => {
                self.since = None;
                self.broke = why;
            }
            None => {
                self.since.get_or_insert(now);
            }
        }
        kind
    }

    /// The stretch has been steady [`STEADY`] at `now`.
    fn steady(&self, now: Instant) -> bool {
        self.since.is_some_and(|since| now.duration_since(since) >= STEADY)
    }

    /// The layer switched frame generation off at the present at `now`.
    ///
    /// CGBJ C3NORT fg73: that present is the last one before the shut gate's next; while the gate
    /// was open [`presented`] kept no time, so the first present after a switch-off measured its gap
    /// from the gate's opening, seconds before. Every held line after a switch-off of c3nort72play
    /// said `over_100_ms=1` (25 of 25, 18 of them `presents=1`), while Streamline's own frame timer
    /// (reset above 100 ms) went off in none of the 37 stretches: the present over 100 ms after each
    /// switch-off was this stale time.
    fn close(&mut self, now: Instant) {
        self.since = None;
        self.broke = "the layer switched frame generation off";
        self.last = Some(now);
    }
}

fn gated() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var("LARP_FG_SETTLE").map_or(true, |v| v.trim() != "0"))
}

/// The title presents; `inputs`: with the inputs frame generation takes.
pub(crate) fn presented(inputs: bool) {
    if !gated() || OPEN.load(Relaxed) {
        return;
    }
    SEEN.fetch_add(1, Relaxed); // CGBJ C3NORT fg
    let now = Instant::now();
    let [_, _, making, queued] = crate::pipeline::host_counts();
    let mut c = CLOCK.lock().unwrap_or_else(|e| e.into_inner());
    let kind = c.present(now, inputs, making + queued);
    BY[kind].fetch_add(1, Relaxed);
    if c.steady(now) {
        OPEN.store(true, Relaxed);
        SAID_ON.store(false, Relaxed);
        // CGBJ C3NORT fg: the held line counts from the gate's next shutting ([`say_held`]).
        SEEN.store(0, Relaxed);
        BY.iter().for_each(|n| n.store(0, Relaxed));
        tracing::info!(
            "frame generation: the frames are steady (2 s of presents under 100 ms apart, with inputs, no pipeline \
             being made); it may switch on from now"
        );
    }
}

/// Whether frame generation may be on.
pub(crate) fn open() -> bool {
    !gated() || OPEN.load(Relaxed)
}

/// The layer switched frame generation off itself (`why`): it waits for
/// steady frames again.
///
/// CGBJ C3NORT errors76: no caller now. Its one, `dlssfg`'s switch-off after 90 presents of one
/// frame each, went: in c3nort74play DLSS-G showed one frame again after 12 of 19 such off/on tries.
#[allow(dead_code)]
pub(crate) fn close(why: &str) {
    if !gated() {
        return;
    }
    if OPEN.swap(false, Relaxed) {
        CLOCK.lock().unwrap_or_else(|e| e.into_inner()).close(Instant::now());
        tracing::info!("frame generation: held off until the frames are steady again ({why})");
    }
}

/// Frame generation is on at this present: said once each time the gate
/// opens, or after it was off.
pub(crate) fn on(generator: &str, each: u32) {
    if !SAID_ON.swap(true, Relaxed) {
        tracing::info!(
            generated_each = each,
            "{generator} frame generation: on, {each} generated to each frame of the title ({}x)",
            each + 1
        );
    }
}

/// Frame generation went off (asked, or given up): "on" is said again when
/// it comes back.
pub(crate) fn off() {
    SAID_ON.store(false, Relaxed);
}

/// For the frame generation menu line: why it is held off, if it is.
pub fn held_because() -> Option<&'static str> {
    (!open()).then(|| CLOCK.lock().unwrap_or_else(|e| e.into_inner()).broke)
}

/// CGBJ C3NORT fg (docs/topics/core3-additions.md "Frame generation waits for steady frames"):
/// while frame generation is asked for and the gate is shut, every 10 s, the presents since the
/// last line by what they did to the steady stretch (they add up to `presents`; the first line
/// counts those since the start, or since the gate last shut) and the upscaler that answers the
/// title's. c3nort65play asked for it at 394 s and said nothing more to its end
/// (1088 s): the user's settings had the title's own upscaler, which gives no inputs.
pub(crate) fn say_held(generator: &str) {
    static LAST: Mutex<Option<Instant>> = Mutex::new(None);
    let mut last = LAST.lock().unwrap_or_else(|e| e.into_inner());
    if last.is_some_and(|t| t.elapsed() < Duration::from_secs(10)) {
        return;
    }
    *last = Some(Instant::now());
    // On the present thread, as [`presented`] is: no present falls between the two swaps.
    let [no_inputs, making, long_gap, kept] = BY.each_ref().map(|n| n.swap(0, Relaxed));
    let presents = SEEN.swap(0, Relaxed);
    tracing::info!(
        presents,
        no_inputs,
        pipelines_being_made = making,
        over_100_ms = long_gap,
        kept,
        upscaler = %crate::dlss::in_use_said(),
        "{generator} frame generation: held off until the frames are steady; the presents since the last \
         line by what they did to the stretch (no inputs: no upscaler dispatch of the layer's)"
    );
}

/// Tests that count presents or open the gate, one at a time: it is the process's.
#[cfg(test)]
pub(crate) static GATE: Mutex<()> = Mutex::new(());

#[cfg(test)]
mod tests {
    /// CGBJ C3NORT fg: every present counted while the gate is shut has one kind; they add up.
    #[test]
    fn held_presents_add_up_by_kind() {
        let _one = super::GATE.lock().unwrap_or_else(|e| e.into_inner());
        assert!(super::gated(), "LARP_FG_SETTLE=0 leaves the gate open: unset it for this test");
        for _ in 0..3 {
            super::presented(false);
        }
        super::presented(true);
        let by: Vec<u64> = super::BY.iter().map(|n| n.load(super::Relaxed)).collect();
        assert_eq!(by[super::NO_INPUTS], 3, "{by:?}");
        assert_eq!(by.iter().sum::<u64>(), super::SEEN.load(super::Relaxed), "{by:?}");
        assert_eq!(super::SEEN.load(super::Relaxed), 4);
    }

    /// CGBJ C3NORT fg73: the first present after a switch-off is judged by its gap from the
    /// switch-off's present, not from the gate's opening seconds before (c3nort72play: every held
    /// line after a switch-off said `over_100_ms=1`; Streamline's frame timer saw no such present).
    #[test]
    fn the_present_after_a_switch_off_is_timed_from_it() {
        use super::{Clock, Duration, KEPT, LONG_GAP};
        let start = std::time::Instant::now();
        let at = |ms: u64| start + Duration::from_millis(ms);
        let mut c = Clock { last: None, since: None, broke: "no present yet" };
        // Steady 16 ms presents for 2 s open the gate (the first has no gap to judge); while open
        // nothing is timed.
        assert_eq!(c.present(at(0), true, 0), LONG_GAP);
        let mut t = 0;
        while !c.steady(at(t)) {
            t += 16;
            assert_ne!(c.present(at(t), true, 0), LONG_GAP, "at {t} ms");
        }
        // 10 s on, then the layer switches off at a present; the next comes 16 ms later.
        let off = t + 10_000;
        c.close(at(off));
        assert!(!c.steady(at(off)));
        assert_eq!(c.present(at(off + 16), true, 0), KEPT, "timed from the gate's opening, 10 s before");
        // A real long present after a switch-off still breaks the stretch.
        c.close(at(off + 1_000));
        assert_eq!(c.present(at(off + 1_150), true, 0), LONG_GAP);
        // And 2 s of steady presents open it again.
        let mut t = off + 1_150;
        while !c.steady(at(t)) {
            t += 16;
            assert_eq!(c.present(at(t), true, 0), KEPT);
        }
        assert!(t - (off + 1_150) >= 2_000 && t - (off + 1_150) < 2_100, "{t}");
    }
}
