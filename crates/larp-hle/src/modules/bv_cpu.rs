//! C3BV: the ports to the audio's and the storage workers' processor
//! work: whether their cuts are on (`larp_gpu::sixty`: `xma`, `reverb`,
//! `scratch`, `opus`), what they counted, and a line each every five seconds
//! (`c3bv xma: cut=...` and so on) in a run that has the cut in any of its
//! states. A run that has none counts nothing.
//!
//! The work is in `audio` and `larp-formats` (`xma/wide.rs`), `dsp/wide.rs`,
//! `dstorage/scratch.rs` and `apu/repeat.rs`. See docs/topics/bv-ports.md.

use std::sync::Once;
use std::sync::atomic::{AtomicBool, AtomicI64, AtomicU64, Ordering::Relaxed};
use std::time::Instant;

use larp_gpu::sixty::{CUT_OPUS, CUT_REVERB, CUT_SCRATCH, CUT_XMA, cut, cut_asked};
use larp_gpu::threadset::{Held, each_step};

#[inline]
pub(crate) fn xma() -> bool {
    cut(CUT_XMA)
}

#[inline]
pub(crate) fn reverb() -> bool {
    cut(CUT_REVERB)
}

#[inline]
pub(crate) fn scratch() -> bool {
    cut(CUT_SCRATCH)
}

static COUNTED: AtomicBool = AtomicBool::new(false);

/// What is counted, summed since the line before: times, nanoseconds, bytes.
#[derive(Clone, Copy)]
#[repr(usize)]
pub(crate) enum Count {
    // XMA frames gathered and decoded, with the cut and without; those with it
    // whose place in the packet was known; blocks of samples copied whole.
    XmaNew,
    XmaNsNew,
    XmaOld,
    XmaNsOld,
    XmaWalked,
    XmaBlocks,
    // The reverb's blocks, and the partitions of those with the cut.
    ReverbNew,
    ReverbNsNew,
    ReverbOld,
    ReverbNsOld,
    ReverbPartitions,
    // The requests' buffers (`dstorage/scratch.rs`): all; served by the
    // worker's, made to be kept, too large for it, made without the cut; the
    // bytes not zeroed.
    Scratch,
    ScratchReused,
    ScratchMade,
    ScratchLarge,
    ScratchOld,
    ScratchSpared,
    // Bytes of plain reads that went straight into a mip buffer.
    PlainDirect,
    // Opus packets by way; with the cut, asked for, answered, their samples
    // kept, asked for after they were let go, let go; decoded after they were
    // answered, never decoded.
    OpusNew,
    OpusNsNew,
    OpusOld,
    OpusNsOld,
    OpusAsked,
    OpusRepeats,
    OpusKept,
    OpusGone,
    OpusEvicted,
    OpusLate,
    OpusSpared,
    Last,
}

static COUNTS: [AtomicU64; Count::Last as usize] = [const { AtomicU64::new(0) }; Count::Last as usize];
/// The bytes the storage workers keep between requests.
static SCRATCH_KEPT: AtomicI64 = AtomicI64::new(0);
/// The Opus packets whose samples are kept, and their bytes.
static OPUS_KEPT: [AtomicU64; 2] = [const { AtomicU64::new(0) }; 2];
/// The longest Opus packet since the last line, with the cut and without.
static OPUS_WORST_NS: [AtomicU64; 2] = [const { AtomicU64::new(0) }; 2];

#[inline]
pub(crate) fn add(what: Count, n: u64) {
    if COUNTED.load(Relaxed) {
        COUNTS[what as usize].fetch_add(n, Relaxed);
    }
}

/// When a piece of work begins, if it is counted.
#[inline]
pub(crate) fn clock() -> Option<Instant> {
    COUNTED.load(Relaxed).then(Instant::now)
}

/// The piece begun at `since` ended: its nanoseconds, and one more.
fn took(since: Option<Instant>, time: Count, times: Count) -> u64 {
    let Some(since) = since else { return 0 };
    let ns = since.elapsed().as_nanos() as u64;
    add(time, ns);
    add(times, 1);
    ns
}

/// An XMA frame; `walked`: its place in the packet was known.
pub(crate) fn xma_took(since: Option<Instant>, on: bool, walked: bool) {
    if on {
        took(since, Count::XmaNsNew, Count::XmaNew);
        add(Count::XmaWalked, u64::from(walked));
    } else {
        took(since, Count::XmaNsOld, Count::XmaOld);
    }
}

/// A block of a reverb with `partitions`.
pub(crate) fn reverb_took(since: Option<Instant>, on: bool, partitions: usize) {
    if on {
        took(since, Count::ReverbNsNew, Count::ReverbNew);
        add(Count::ReverbPartitions, partitions as u64);
    } else {
        took(since, Count::ReverbNsOld, Count::ReverbOld);
    }
}

/// An Opus packet.
pub(crate) fn opus_took(since: Option<Instant>, on: bool) {
    let ns = if on {
        took(since, Count::OpusNsNew, Count::OpusNew)
    } else {
        took(since, Count::OpusNsOld, Count::OpusOld)
    };
    OPUS_WORST_NS[usize::from(!on)].fetch_max(ns, Relaxed);
}

/// The bytes a storage worker keeps grew by `by`.
pub(crate) fn scratch_kept(by: i64) {
    SCRATCH_KEPT.fetch_add(by, Relaxed);
}

/// What the Opus packets' samples kept are now.
pub(crate) fn opus_kept(packets: usize, bytes: usize) {
    OPUS_KEPT[0].store(packets as u64, Relaxed);
    OPUS_KEPT[1].store(bytes as u64, Relaxed);
}

/// Starts the lines of the cuts the run has; asked where the work begins (the
/// first storage queue, the decoders' connections).
pub(crate) fn start() {
    static STARTED: Once = Once::new();
    STARTED.call_once(|| {
        let lines: [(larp_gpu::sixty::Cuts, fn()); 4] =
            [(CUT_XMA, xma_line), (CUT_REVERB, reverb_line), (CUT_SCRATCH, scratch_line), (CUT_OPUS, opus_line)];
        // C3CH3: the Opus line in every run: its longest packet tells of a mixer held up, with the cut or without.
        for (_, line) in lines.into_iter().filter(|&(bit, _)| bit == CUT_OPUS || cut_asked(bit)) {
            COUNTED.store(true, Relaxed);
            each_step(line);
        }
    });
}

/// The counts since the line before; the next ones begin.
fn since_last<const N: usize>(of: [Count; N]) -> [u64; N] {
    of.map(|what| COUNTS[what as usize].swap(0, Relaxed))
}

fn each_us(ns: u64, times: u64) -> f64 {
    ns as f64 / 1e3 / times.max(1) as f64
}

fn mb(bytes: u64) -> f64 {
    bytes as f64 / 1e6
}

/// Whether two counts of the same things agree; as many as `threads` may be
/// between the two.
fn check(all: u64, parts: u64, threads: u64) -> &'static str {
    if all.abs_diff(parts) <= threads { "ok" } else { "parts" }
}

fn xma_line() {
    static HELD: Held = Held::new();
    use Count::*;
    let [new, ns_new, old, ns_old, walked, blocks] = since_last([XmaNew, XmaNsNew, XmaOld, XmaNsOld, XmaWalked, XmaBlocks]);
    tracing::info!(
        target: "larp_hle::dropit",
        "c3bv xma: cut={} new={new} us_new={:.2} old={old} us_old={:.2} walked={walked} blocks_copied={blocks} check={}",
        HELD.over(CUT_XMA),
        each_us(ns_new, new),
        each_us(ns_old, old),
        if walked <= new + 1 { "ok" } else { "walked" },
    );
}

fn reverb_line() {
    static HELD: Held = Held::new();
    use Count::*;
    let [new, ns_new, old, ns_old, partitions] =
        since_last([ReverbNew, ReverbNsNew, ReverbOld, ReverbNsOld, ReverbPartitions]);
    tracing::info!(
        target: "larp_hle::dropit",
        "c3bv reverb: cut={} new={new} us_new={:.1} old={old} us_old={:.1} partitions={:.1} check={}",
        HELD.over(CUT_REVERB),
        each_us(ns_new, new),
        each_us(ns_old, old),
        partitions as f64 / new.max(1) as f64,
        // (A response has at least one.)
        if partitions + 1 >= new { "ok" } else { "partitions" },
    );
}

fn scratch_line() {
    static HELD: Held = Held::new();
    use Count::*;
    let [all, reused, made, large, old, spared, direct] =
        since_last([Scratch, ScratchReused, ScratchMade, ScratchLarge, ScratchOld, ScratchSpared, PlainDirect]);
    let [mips, mips_reused, mips_made, mips_own, mips_spared, mips_kept] = larp_gpu::mips::read_buffers();
    tracing::info!(
        target: "larp_hle::dropit",
        "c3bv scratch: cut={} buffers={all} reused={reused} made={made} large={large} old={old} not_zeroed_mb={:.1} \
         kept_mb={:.2} direct_mb={:.1} mips={mips} mips_reused={mips_reused} mips_made={mips_made} mips_own={mips_own} \
         mips_not_zeroed_mb={:.1} mips_kept_mb={:.1} check={}",
        HELD.over(CUT_SCRATCH),
        mb(spared),
        SCRATCH_KEPT.load(Relaxed) as f64 / 1e6,
        mb(direct),
        mb(mips_spared),
        mb(mips_kept),
        check(all + mips, reused + made + large + old + mips_reused + mips_made + mips_own, 64),
    );
}

fn opus_line() {
    static HELD: Held = Held::new();
    use Count::*;
    let [new, ns_new, old, ns_old, asked, repeats, kept, gone, evicted, late, spared] = since_last([
        OpusNew, OpusNsNew, OpusOld, OpusNsOld, OpusAsked, OpusRepeats, OpusKept, OpusGone, OpusEvicted, OpusLate,
        OpusSpared,
    ]);
    let worst = OPUS_WORST_NS.each_ref().map(|ns| ns.swap(0, Relaxed) as f64 / 1e3);
    let [packets, bytes] = OPUS_KEPT.each_ref().map(|n| n.load(Relaxed));
    tracing::info!(
        target: "larp_hle::dropit",
        "c3bv opus: cut={} new={new} us_new={:.1} old={old} us_old={:.1} worst_us_new={:.0} worst_us_old={:.0} \
         asked={asked} repeats={repeats} repeats_pct={:.1} late={late} spared={spared} kept={kept} gone={gone} \
         evicted={evicted} sounds={packets} sounds_mb={:.1} check={}",
        HELD.over(CUT_OPUS),
        each_us(ns_new, new),
        each_us(ns_old, old),
        worst[0],
        worst[1],
        100.0 * repeats as f64 / asked.max(1) as f64,
        mb(bytes),
        // (What is asked for is answered or decoded, and most of the rest kept.)
        if repeats + kept <= asked + 16 { "ok" } else { "parts" },
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_counts_are_each_others_only() {
        assert_eq!((each_us(5000, 2), each_us(0, 0)), (2.5, 0.0));
        assert_eq!((check(10, 9, 1), check(10, 8, 1)), ("ok", "parts"));
        // (No other test starts the lines: nothing is counted before this one.)
        COUNTED.store(true, Relaxed);
        add(Count::ReverbPartitions, 94);
        let began = clock();
        assert!(began.is_some());
        reverb_took(began, true, 6);
        COUNTED.store(false, Relaxed);
        add(Count::ReverbPartitions, 1000);
        assert!(clock().is_none());
        assert_eq!(since_last([Count::ReverbPartitions, Count::ReverbOld]), [100, 0]);
        assert_eq!(since_last([Count::ReverbPartitions]), [0]);
    }
}
