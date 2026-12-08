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
//! itself ([`close`]); then it waits for steady frames again.
//! `LARP_FG_SETTLE=0` leaves it open from the start.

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

fn gated() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var("LARP_FG_SETTLE").map_or(true, |v| v.trim() != "0"))
}

/// The title presents; `inputs`: with the inputs frame generation takes.
pub(crate) fn presented(inputs: bool) {
    if !gated() || OPEN.load(Relaxed) {
        return;
    }
    let now = Instant::now();
    let [_, _, making, queued] = crate::pipeline::host_counts();
    let mut c = CLOCK.lock().unwrap_or_else(|e| e.into_inner());
    let gap = c.last.replace(now).map(|t| now.duration_since(t));
    let broke = if !inputs {
        Some("a present without frame generation's inputs (a menu or a loading screen)")
    } else if making + queued > 0 {
        Some("pipelines being made")
    } else if gap.is_none_or(|g| g > GAP) {
        Some("a present over 100 ms after the one before")
    } else {
        None
    };
    if let Some(why) = broke {
        c.since = None;
        c.broke = why;
        return;
    }
    let since = *c.since.get_or_insert(now);
    if now.duration_since(since) >= STEADY {
        OPEN.store(true, Relaxed);
        SAID_ON.store(false, Relaxed);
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
pub(crate) fn close(why: &str) {
    if !gated() {
        return;
    }
    if OPEN.swap(false, Relaxed) {
        let mut c = CLOCK.lock().unwrap_or_else(|e| e.into_inner());
        c.since = None;
        c.broke = "the layer switched frame generation off";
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
