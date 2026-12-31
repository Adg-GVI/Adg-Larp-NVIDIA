//! C3DROPIT, line `cpu`: whether the cuts `stream` and `audio`
//! (`larp_gpu::sixty`) are on, and what the work they change took: two INFO
//! lines every five seconds (`c3dropit cpu: cut=stream ...`, `... cut=audio
//! ...`) in a run that has either in any of its bench passes. A run that has
//! neither starts no thread here and counts nothing.
//!
//! The cuts' code is in `dstorage`, `apu`, `dsp`, `audio` and `larp-formats`.
//! See docs/topics/dropit-ports.md "cpu".

use std::sync::{Mutex, Once};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::time::{Duration, Instant};

use larp_gpu::sixty::{CUT_AUDIO, CUT_STREAM, cut, cut_asked};

/// Whether the storage requests' work goes the new ways now.
#[inline]
pub(crate) fn stream() -> bool {
    cut(CUT_STREAM)
}

/// Whether the audio's work does.
#[inline]
pub(crate) fn audio() -> bool {
    cut(CUT_AUDIO)
}

static COUNTED: AtomicBool = AtomicBool::new(false);

/// Whether the work is counted and timed.
#[inline]
pub(crate) fn counted() -> bool {
    COUNTED.load(Relaxed)
}

/// What is counted; nanoseconds, bytes or times, summed since the last line.
#[derive(Clone, Copy, PartialEq, Eq)]
#[repr(usize)]
pub(crate) enum Count {
    // The storage requests: how each was served, the workers' time in them,
    // and that time by phase (each stretch in one phase only).
    Plain,
    Decoded,
    Stored,
    Failed,
    BusyNs,
    ReadNs,
    InflateNs,
    UnpackNs,
    WriteNs,
    StoreNs,
    LandedNs,
    OutsideNs,
    ReadBytes,
    ReadOwn,
    InflateBytes,
    InflateNew,
    InflateOld,
    InflateAgain,
    UnpackBytes,
    UnpackNew,
    UnpackOld,
    StoreBytes,
    StoreDirect,
    // XMA: the decoder's passes, its frames and their time by way.
    XmaPassNs,
    XmaFramesNew,
    XmaFramesOld,
    XmaNsNew,
    XmaNsOld,
    // Opus packets and the reverb's blocks, all on the title's threads: how
    // many, and by way with their time.
    Opus,
    OpusNew,
    OpusOld,
    OpusNsNew,
    OpusNsOld,
    Reverb,
    ReverbNew,
    ReverbOld,
    ReverbNsNew,
    ReverbNsOld,
    Last,
}

static COUNTS: [AtomicU64; Count::Last as usize] = [const { AtomicU64::new(0) }; Count::Last as usize];
/// Held while a request's counts go in together and while the line takes all:
/// a line has a request's phases and its whole time, or neither.
static TOGETHER: Mutex<()> = Mutex::new(());

#[inline]
pub(crate) fn add(what: Count, n: u64) {
    if counted() {
        COUNTS[what as usize].fetch_add(n, Relaxed);
    }
}

/// When a piece of work begins, if it is counted.
#[inline]
pub(crate) fn clock() -> Option<Instant> {
    counted().then(Instant::now)
}

/// The piece begun at `since` ended: its time, and one more.
pub(crate) fn took(since: Option<Instant>, time: Count, times: Count) {
    if let Some(since) = since {
        add(time, since.elapsed().as_nanos() as u64);
        add(times, 1);
    }
}

/// A storage request's counts, all at its end.
pub(crate) fn request(counts: &[(Count, u64)]) {
    let _all = TOGETHER.lock().unwrap_or_else(|e| e.into_inner());
    for &(what, n) in counts {
        add(what, n);
    }
}

/// Starts the lines, in a run that has either cut; asked where the work
/// begins (the first queue, the decoders' connections).
pub(crate) fn start() {
    static STARTED: Once = Once::new();
    STARTED.call_once(|| {
        if !cut_asked(CUT_STREAM | CUT_AUDIO) {
            return;
        }
        COUNTED.store(true, Relaxed);
        larp_formats::texture::blocks::set(stream(), true);
        let (avx2, bmi2) = larp_formats::bcpack::fast_paths();
        tracing::info!(target: "larp_hle::dropit", "c3dropit cpu: ready avx2={} bmi2={}", u8::from(avx2), u8::from(bmi2));
        let spawned = std::thread::Builder::new().name("larp c3dropit cpu".into()).spawn(lines);
        if let Err(error) = spawned {
            tracing::warn!(%error, "c3dropit cpu: its thread did not start; nothing is counted and detiling stays as it was");
            COUNTED.store(false, Relaxed);
            larp_formats::texture::blocks::set(false, false);
        }
    });
}

/// Follows the cuts (for `larp-formats`, which knows none) and writes the
/// lines.
fn lines() {
    let mut began = Instant::now();
    let mut detiled = larp_formats::texture::blocks::totals();
    let (mut first, mut mixed) = ((stream(), audio()), (false, false));
    loop {
        std::thread::sleep(Duration::from_millis(250));
        let now = (stream(), audio());
        larp_formats::texture::blocks::set(now.0, true);
        mixed = (mixed.0 | (now.0 != first.0), mixed.1 | (now.1 != first.1));
        if began.elapsed() < Duration::from_secs(5) {
            continue;
        }
        let counts: [u64; Count::Last as usize] = {
            let _all = TOGETHER.lock().unwrap_or_else(|e| e.into_inner());
            std::array::from_fn(|i| COUNTS[i].swap(0, Relaxed))
        };
        let total = larp_formats::texture::blocks::totals();
        let since = |now: [u64; 2], was: [u64; 2]| [now[0] - was[0], now[1] - was[1]];
        let detile = larp_formats::texture::blocks::Totals {
            mips: since(total.mips, detiled.mips),
            bytes: since(total.bytes, detiled.bytes),
            ns: since(total.ns, detiled.ns),
        };
        let seconds = began.elapsed().as_secs_f64();
        let state = |on: bool, mixed: bool| if mixed { "mixed" } else if on { "1" } else { "0" };
        let line = stream_line(&counts, &detile, seconds, state(now.0, mixed.0));
        // C3EHOOK: and the requests for prebuilt structures among them.
        tracing::info!(target: "larp_hle::dropit", "{line}{}", super::dstorage::prebuilt_line());
        let line = audio_line(&counts, seconds, state(now.1, mixed.1));
        tracing::info!(target: "larp_hle::dropit", "{line}");
        (began, detiled, first, mixed) = (Instant::now(), total, now, (false, false));
    }
}

fn ms(ns: u64) -> f64 {
    ns as f64 / 1e6
}

fn mb(bytes: u64) -> f64 {
    bytes as f64 / 1e6
}

/// Requests' phases and the time outside them against the workers' whole
/// time in requests: the same clock readings cut up, so equal up to the
/// clock's rounding.
fn stream_line(c: &[u64], detile: &larp_formats::texture::blocks::Totals, seconds: f64, on: &str) -> String {
    use Count::*;
    let at = |what: Count| c[what as usize];
    let phases = [ReadNs, InflateNs, UnpackNs, WriteNs, StoreNs, LandedNs, OutsideNs].map(at).iter().sum::<u64>();
    let requests = [Plain, Decoded, Stored, Failed].map(at).iter().sum::<u64>();
    // (Of the requests that ended: one under way is in the next line whole.)
    let off = at(BusyNs).abs_diff(phases);
    let check = if off <= 1000 * requests { "ok" } else { "parts" };
    format!(
        "c3dropit cpu: cut=stream on={on} secs={seconds:.1} requests={requests} plain={} decoded={} stored={} failed={} \
         busy_ms={:.1} read_ms={:.1} read_mb={:.1} read_own={} inflate_ms={:.1} inflate_mb={:.1} inflate_new={} \
         inflate_old={} inflate_again={} unpack_ms={:.1} unpack_mb={:.1} unpack_new={} unpack_old={} store_ms={:.1} \
         store_mb={:.1} store_direct={} write_ms={:.1} landed_ms={:.1} outside_ms={:.1} detile_rows_ms={:.1} \
         detile_rows_mb={:.1} detile_rows={} detile_blocks_ms={:.1} detile_blocks_mb={:.1} detile_blocks={} check={check}",
        at(Plain),
        at(Decoded),
        at(Stored),
        at(Failed),
        ms(at(BusyNs)),
        ms(at(ReadNs)),
        mb(at(ReadBytes)),
        at(ReadOwn),
        ms(at(InflateNs)),
        mb(at(InflateBytes)),
        at(InflateNew),
        at(InflateOld),
        at(InflateAgain),
        ms(at(UnpackNs)),
        mb(at(UnpackBytes)),
        at(UnpackNew),
        at(UnpackOld),
        ms(at(StoreNs)),
        mb(at(StoreBytes)),
        at(StoreDirect),
        ms(at(WriteNs)),
        ms(at(LandedNs)),
        ms(at(OutsideNs)),
        ms(detile.ns[0]),
        mb(detile.bytes[0]),
        detile.mips[0],
        ms(detile.ns[1]),
        mb(detile.bytes[1]),
        detile.mips[1],
    )
}

/// Packets and blocks by way against all of them, and the frames' time within
/// the decoder's passes (one of which may go over the line's end).
fn audio_line(c: &[u64], seconds: f64, on: &str) -> String {
    use Count::*;
    let at = |what: Count| c[what as usize];
    let each = |ns: Count, n: Count| at(ns) as f64 / 1e3 / at(n).max(1) as f64;
    // (One of each may be on its way.)
    let check = if at(Opus).abs_diff(at(OpusNew) + at(OpusOld)) > 2 {
        "opus"
    } else if at(Reverb).abs_diff(at(ReverbNew) + at(ReverbOld)) > 2 {
        "reverb"
    } else if at(XmaNsNew) + at(XmaNsOld) > at(XmaPassNs) + 50_000_000 {
        "xma"
    } else {
        "ok"
    };
    format!(
        "c3dropit cpu: cut=audio on={on} secs={seconds:.1} xma_ms={:.1} xma_new={} xma_us_new={:.1} xma_old={} \
         xma_us_old={:.1} opus={} opus_new={} opus_us_new={:.1} opus_old={} opus_us_old={:.1} reverb={} reverb_new={} \
         reverb_us_new={:.1} reverb_old={} reverb_us_old={:.1} check={check}",
        ms(at(XmaPassNs)),
        at(XmaFramesNew),
        each(XmaNsNew, XmaFramesNew),
        at(XmaFramesOld),
        each(XmaNsOld, XmaFramesOld),
        at(Opus),
        at(OpusNew),
        each(OpusNsNew, OpusNew),
        at(OpusOld),
        each(OpusNsOld, OpusOld),
        at(Reverb),
        at(ReverbNew),
        each(ReverbNsNew, ReverbNew),
        at(ReverbOld),
        each(ReverbNsOld, ReverbOld),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_lines_check_their_parts() {
        let mut c = [0u64; Count::Last as usize];
        c[Count::Decoded as usize] = 3;
        c[Count::BusyNs as usize] = 90_000_000;
        c[Count::ReadNs as usize] = 50_000_000;
        c[Count::OutsideNs as usize] = 40_000_000;
        let line = stream_line(&c, &Default::default(), 5.0, "1");
        assert!(line.starts_with("c3dropit cpu: cut=stream on=1 ") && line.ends_with("check=ok"), "{line}");
        assert!(line.contains(" requests=3 ") && line.contains(" read_ms=50.0 "), "{line}");
        c[Count::BusyNs as usize] = 190_000_000;
        assert!(stream_line(&c, &Default::default(), 5.0, "1").ends_with("check=parts"));

        c[Count::Opus as usize] = 100;
        c[Count::OpusNew as usize] = 60;
        c[Count::OpusOld as usize] = 40;
        c[Count::OpusNsNew as usize] = 600_000;
        let line = audio_line(&c, 5.0, "0");
        assert!(line.contains(" opus_us_new=10.0 ") && line.ends_with(" check=ok"), "{line}");
        c[Count::Reverb as usize] = 20;
        assert!(audio_line(&c, 5.0, "0").ends_with("check=reverb"));
    }
}
