//! C3NORT: the title's exposure once a second, for a run's log (on unless `VICTORY_EXPOSURE_LOG=0`,
//! docs/topics/workflow.md "The exposure's log"), with ray tracing on and off. Only read, each time
//! as one copy through `ReadProcessMemory`: nothing of the title is written, and an address that
//! does not check out gives one WARN and ends the reading.
//!
//! The title (the retail build's code): two slots of each value, the one to read at the index at
//! image+0x7659808 with its lowest bit turned (FUN_1404e1f50 reads the EV so). FUN_1428f8850, once a
//! frame, stores 2^-EV times the frame's state's word +0x1c8 as the multiplier at image+0x765995c,
//! same index. That is the white level the picture is measured against (run c3nort46off: 6.5e4 outside at noon, 9.7e3
//! in the room, 44 at 19:00), so a HIGHER EV is a brighter picture. The word is the tonemapping's white point:
//! FUN_1428ebe20 goes by the EV from `Tonemapping.dark.filmic.W` to `Tonemapping.bright.filmic.W`
//! (FUN_145786600 reads them), both 11.2 in the title's visualsettings.dat, or takes the two ends of
//! an override (image+0xab49a50, +0xab49a74). So the multiplier times 2^EV is 11.2 but under an
//! override, and every reading is checked against it. The three scene-light words (image+0x7659814,
//! 0x765981c, 0x7659824) are given as read: what each is has not been shown.
//!
//! C3NORT errors76: a slot is written in two steps of different frames. FUN_140b96aa0 puts the
//! read-back EV into the slot at the index; FUN_140428180 (a frame's start) turns the index, so that
//! slot is the one to read; only later in that frame's update FUN_14162ddb0 calls FUN_1428f8850,
//! which makes the slot's multiplier from it. Between the turn and the multiplier the slot to read
//! holds this frame's EV beside the multiplier of two frames before, while the other slot still holds
//! the frame before's complete pair. c3nort74play's 76 "another white point" lines and its one FAILED
//! (689 s, 10.48) all came where the EV moved fast; that the title then had no override is inferred
//! (that run did not read [`OVERRIDE`]; every line now ends with it). So a reading takes the slot to read, else the other one's pair, and another
//! white point counts only under the title's override.

use std::time::Duration;

use larp_controls::peek;

/// The index, and from it to the end of the multiplier: the bytes one copy takes.
const FRONT: usize = 0x765_9808;
const EV: usize = 0x765_980c;
const SCENE: [usize; 3] = [0x765_9814, 0x765_981c, 0x765_9824];
const MULTIPLIER: usize = 0x765_995c;
const BLOCK: usize = MULTIPLIER + 8 - FRONT;
/// The function that makes the multiplier, and its first bytes.
const WRITER: usize = 0x28f_8850;
const HEAD: [u8; 8] = [0x56, 0x57, 0x53, 0x48, 0x83, 0xec, 0x30, 0xc5];

/// What the multiplier times 2^EV is: the tonemapping's white point without an override.
const WHITE: f32 = 11.2;
/// How far it may differ from that, as a share.
const NEAR: f32 = 0.02;

/// C3HUNT: immediately after FUN_14162ddb0, when the current slot should hold a complete pair.
#[cfg(feature = "monitors")]
pub(crate) fn trace_pair(base: usize) {
    if let Some(block) = peek::copy(base + FRONT, BLOCK) {
        let r = Reading::of(&block);
        tracing::info!(
            "exposure pair: frame={} at_us={} index={} ev={} multiplier={} other_ev={} white_ok={}",
            larp_gpu::frame::current(), larp_gpu::livefeed::now_us(), r.index, r.ev, r.multiplier,
            Reading::other(&block).ev, r.whole() && r.factor_is(WHITE)
        );
    }
}
/// C3NORT errors76: the override's two weights; FUN_1428ebe20 takes the override's white points
/// where either is over 0, else the settings' (11.2 both).
const OVERRIDE: [usize; 2] = [0xab4_9a50, 0xab4_9a74];
/// Looks at one reading, 3 ms apart, before a failed check counts: while neither slot holds a complete
/// pair (a slot between the index's turn and its multiplier, the other one's EV already read back
/// anew), for up to about a quarter of a second, a long frame's update included.
const LOOKS: u32 = 84;
/// Seconds after a load by which the title must have made a multiplier.
const LATE: Duration = Duration::from_secs(10);

/// The values of the slot to read.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Reading {
    index: i32,
    ev: f32,
    multiplier: f32,
    scene: [f32; 3],
}

impl Reading {
    /// The slot to read: the one the index leaves (FUN_1404e1f50).
    fn of(block: &[u8]) -> Reading {
        Self::slot(block, 1)
    }

    /// C3NORT errors76: the other slot, the one the index names: the frame before's pair until
    /// the read-back EV is put into it anew.
    fn other(block: &[u8]) -> Reading {
        Self::slot(block, 0)
    }

    /// The slot `index ^ turn`.
    fn slot(block: &[u8], turn: i32) -> Reading {
        let word = |at: usize| {
            let k = at - FRONT;
            [block[k], block[k + 1], block[k + 2], block[k + 3]]
        };
        let index = i32::from_le_bytes(word(FRONT));
        let slot = 4 * ((index ^ turn) & 1) as usize;
        let float = |at: usize| f32::from_le_bytes(word(at + slot));
        Reading { index, ev: float(EV), multiplier: float(MULTIPLIER), scene: SCENE.map(float) }
    }

    /// A pair the title made whole: both numbers, a multiplier over 0.
    fn whole(&self) -> bool {
        self.ev.is_finite() && self.multiplier.is_finite() && self.multiplier > 0.0
    }

    /// The white point the multiplier holds.
    fn factor(&self) -> f32 {
        self.multiplier * self.ev.exp2()
    }

    fn factor_is(&self, w: f32) -> bool {
        (self.factor() / w - 1.0).abs() <= NEAR
    }
}

/// phone59: the EV's two slots of one copy as one key, the lower bits first: the same whichever slot a second's
/// reading takes, so a copy that stopped (both slots at their last values) keeps it.
fn ev_pair(block: &[u8]) -> u64 {
    let slot = |k: usize| {
        let at = EV - FRONT + 4 * k;
        u32::from_le_bytes([block[at], block[at + 1], block[at + 2], block[at + 3]])
    };
    let (x, y) = (slot(0), slot(1));
    (u64::from(x.min(y)) << 32) | u64::from(x.max(y))
}

/// What a reading is worth.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Verdict {
    /// The title has made no multiplier yet.
    Early,
    /// The multiplier follows the EV with the settings' white point.
    Passed,
    /// With another white point, the same as before: an override of the tonemapping.
    Other,
    /// Neither, or a scene word is no number.
    Failed,
    /// C3NORT errors77: no frame measured yet ([`unmeasured`]): nothing to check.
    Unmeasured,
    /// These are not the title's exposure: why.
    Wrong(&'static str),
}

/// C3NORT errors76: which slot's pair a verdict is of.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Pair {
    /// The slot to read.
    Read,
    /// The other: the title had turned the index and not yet made the multiplier of the slot to read.
    Before,
}

/// C3NORT errors77: whether neither slot holds a measured frame: the EV and the three scene
/// words 0 in both. Before larp's copy of the title's exposure targets brings its first frame
/// (`larp-gpu` copyback.rs `mapped`), the EV the title reads back is 0 (phone59), and FUN_1428f8850
/// makes the multiplier 2^-0 times the tonemapping state's white point (+0x1c8): until the title has
/// read its visual settings (FUN_145786600, `Tonemapping.*.filmic.W` 11.2) that white point is not
/// 11.2. c3nort76play (measured): from 8 s to 51 s EV 0, scene light 0 0 0, multiplier 1.0 in both
/// slots (one WARN "checks FAILED" at 8 s, 33 lines FAILED); from 52 s the multiplier 11.2 at EV 0
/// (passed); the first measured frame later. c3nort77base: the same, 30 lines 10 s to 48 s, all
/// before the load ("no load's clock").
fn unmeasured(r: &Reading, before: &Reading) -> bool {
    [r, before].iter().all(|p| p.ev == 0.0 && p.scene.iter().all(|v| *v == 0.0))
}

/// C3NORT errors77-check: whether an [`unmeasured`] pair is judged as any other: once a
/// measured frame was read, once the settings' white point was seen (`settled`: then a white point
/// other than 11.2 is no longer the one before the visual settings; c3nort76play from 52 s), or
/// [`LATE`] after the load. The load's clock needs `VICTORY_CLOCK`: without it `settled` is what
/// ends the spell where the copy never brings a frame.
fn unmeasured_judged(measured: bool, settled: bool, since_load: Option<Duration>) -> bool {
    measured || settled || since_load.is_some_and(|t| t > LATE)
}

/// Judges `r` (the slot to read) and `before` (the other slot); `overridden`: the title's override of
/// the tonemapping is on ([`OVERRIDE`]); `last`: an earlier reading, which another white point must
/// agree with (only under the override); `measured`: an earlier reading held a measured frame, or the
/// load is [`LATE`] past (after which an unmeasured pair is judged as any other: the copy stopped or
/// never began).
fn judge(r: &Reading, before: &Reading, overridden: bool, last: Option<&Reading>, measured: bool) -> (Verdict, Pair) {
    if !(0..=1).contains(&r.index) {
        return (Verdict::Wrong("the index is neither 0 nor 1"), Pair::Read);
    }
    if !r.ev.is_finite() || !r.multiplier.is_finite() || r.multiplier < 0.0 {
        return (Verdict::Wrong("the EV or the multiplier is no such value"), Pair::Read);
    }
    if r.multiplier == 0.0 {
        return (if last.is_some() { Verdict::Wrong("the multiplier went to 0") } else { Verdict::Early }, Pair::Read);
    }
    if !measured && unmeasured(r, before) && !r.factor_is(WHITE) {
        return (Verdict::Unmeasured, Pair::Read);
    }
    if !r.scene.iter().all(|v| v.is_finite()) {
        return (Verdict::Failed, Pair::Read);
    }
    let other = |p: &Reading| overridden && last.is_some_and(|l| p.factor_is(l.factor()));
    if r.factor_is(WHITE) {
        (Verdict::Passed, Pair::Read)
    } else if before.whole() && before.factor_is(WHITE) {
        (Verdict::Passed, Pair::Before)
    } else if other(r) {
        (Verdict::Other, Pair::Read)
    } else if before.whole() && other(before) {
        (Verdict::Other, Pair::Before)
    } else {
        (Verdict::Failed, Pair::Read)
    }
}

/// The line of a reading.
fn line(r: &Reading, since: Option<Duration>, clock: (u32, u32), verdict: Verdict, held: Duration) -> String {
    let when = since.map_or_else(|| "no load's clock".to_owned(), |t| format!("{:.1} s after the load", t.as_secs_f32()));
    format!(
        "exposure: {when}, world clock {:02}:{:02}, EV {:.3} (higher is brighter), multiplier {:.4e} (times 2^EV {:.4}), \
         scene light {:.4e} {:.4e} {:.4e}, EV the same bits for {} s, checks {}",
        clock.0,
        clock.1,
        r.ev,
        r.multiplier,
        r.factor(),
        r.scene[0],
        r.scene[1],
        r.scene[2],
        held.as_secs(),
        match verdict {
            Verdict::Passed => "passed",
            Verdict::Other => "passed, with another white point than the settings' 11.2 (a tonemapping override)",
            Verdict::Unmeasured => {
                "not made: no frame measured yet (EV and scene light 0 in both slots), the multiplier is the title's \
                 white point before its visual settings"
            }
            _ => "FAILED",
        }
    )
}

/// C3NORT errors76: what the line adds: whose pair, the override's weights, and where the check
/// failed the other slot's figure.
fn tail(pair: Pair, weights: [f32; 2], verdict: Verdict, before: &Reading) -> String {
    let whose = match pair {
        Pair::Read => "",
        Pair::Before => " (the frame before's pair: the title had turned the slot, not yet made its multiplier)",
    };
    let other =
        if verdict == Verdict::Failed { format!("; the other slot: EV {:.3}, times 2^EV {:.4}", before.ev, before.factor()) } else { String::new() };
    format!("{whose}; the override's weights {} {}{other}", weights[0], weights[1])
}

/// C3LIGHT: where the picture is taken from, in the words of `VICTORY_PROBE_VIEW` (metres; yaw 0 north, 90 west; pitch up),
/// so that a picture or a film of a play names its place by its time (`runlog.py where`). The matrix's rows are right,
/// up, back and position.
fn place(m: &[[f32; 4]; 4], fov: f32) -> String {
    let ahead = [-m[2][0], -m[2][1], -m[2][2]];
    let (yaw, pitch) = ((-ahead[0]).atan2(ahead[1]).to_degrees(), ahead[2].clamp(-1.0, 1.0).asin().to_degrees());
    format!("; camera {:.2},{:.2},{:.2},{yaw:.1},{pitch:.1} fov {fov:.1}", m[3][0], m[3][1], m[3][2])
}

/// Unless switched off: starts the reader, before the title runs.
pub fn install(base: usize) {
    // phone59: on unless asked off, so every play's log has the CPU's EV beside its pictures (the phone's screen).
    if std::env::var_os("VICTORY_EXPOSURE_LOG").is_some_and(|v| v == "0") {
        return;
    }
    let size = crate::gametime::image_size(base);
    // SAFETY: WRITER lies inside the image (its size is checked first).
    let known = size >= MULTIPLIER + 8 && size >= OVERRIDE[1] + 4 && unsafe { std::slice::from_raw_parts((base + WRITER) as *const u8, HEAD.len()) } == HEAD;
    if !known {
        tracing::warn!("exposure: not the retail build: the exposure is not read (VICTORY_EXPOSURE_LOG)");
        return;
    }
    match std::thread::Builder::new().name("larp exposure".into()).spawn(move || watch(base)) {
        Ok(_) => tracing::info!("exposure: read once a second from the title's first one on (VICTORY_EXPOSURE_LOG=0: off)"),
        Err(e) => tracing::warn!(error = %e, "exposure: no thread to read it (VICTORY_EXPOSURE_LOG)"),
    }
}

/// A line a second. Ends, with one WARN, where the addresses do not hold an exposure. A check that
/// fails among plausible values is one WARN as well, and the lines go on with `checks FAILED`: an
/// override's two white points may differ, and the EV is still what the log is for.
fn watch(base: usize) {
    let mut last: Option<Reading> = None;
    let mut warned = false;
    // phone59: since when the EV's two slots have held the same bits. The CPU has the EV only through larp's copy of
    // the title's exposure targets (`larp-gpu` copyback.rs `mapped`): a copy that stopped leaves both at their last
    // values (0 before the first), whichever slot a second's reading takes. Both come from the reading's own copy
    // (`ev_pair`): no read more a second.
    let mut same: Option<(u64, std::time::Instant)> = None;
    // errors77: a measured frame has been read ([`unmeasured`] was false once); errors77-check: the
    // settings' white point has been seen ([`unmeasured_judged`]).
    let (mut measured, mut settled) = (false, false);
    loop {
        std::thread::sleep(Duration::from_secs(1));
        let mut now = None;
        let mut first: Option<Reading> = None;
        // errors76: the title's own switch for its override, read with the pair.
        let weights = OVERRIDE.map(|at| peek::rf32(base + at));
        let overridden = weights.iter().any(|w| *w > 0.0);
        // errors77: an unmeasured pair is judged after a measured frame, and LATE after the load (the
        // copy never began): both runs' unmeasured lines came before the load (no load's clock).
        let judged = unmeasured_judged(measured, settled, crate::gameclock::since_load());
        for look in 1..=LOOKS {
            let Some(block) = peek::copy(base + FRONT, BLOCK) else { break };
            let (r, before) = (Reading::of(&block), Reading::other(&block));
            // Under the override, the last look goes against the first: an override that began since
            // the last second holds still between them.
            let earlier = if look == LOOKS { first.as_ref() } else { last.as_ref() };
            let (verdict, whose) = judge(&r, &before, overridden, earlier, judged);
            measured |= !unmeasured(&r, &before);
            settled |= r.factor_is(WHITE);
            let shown = if whose == Pair::Before { before } else { r };
            now = Some((shown, verdict, ev_pair(&block), whose, before));
            if verdict != Verdict::Failed {
                break;
            }
            first.get_or_insert(r);
            std::thread::sleep(Duration::from_millis(3));
        }
        let since = crate::gameclock::since_load();
        let (r, verdict, pair, whose, before) = match now {
            Some((_, Verdict::Early, ..)) if since.is_some_and(|t| t > LATE) => {
                return stop("the title has made no multiplier there well after the load");
            }
            Some((_, Verdict::Early, ..)) => continue,
            Some((_, Verdict::Wrong(why), ..)) => return stop(why),
            Some(read) => read,
            None => return stop("its memory cannot be read"),
        };
        let mut more = tail(whose, weights, verdict, &before);
        if let Some(c) = larp_gpu::dlssfg::camera_seen() {
            more.push_str(&place(&c.matrix, c.fov_degrees));
        }
        let clock = (peek::r32(base + crate::gametime::WORLD_HOUR), peek::r32(base + crate::gametime::WORLD_HOUR + 4));
        let held_since = match same {
            Some((p, t)) if p == pair => t,
            _ => std::time::Instant::now(),
        };
        same = Some((pair, held_since));
        let text = line(&r, since, clock, verdict, held_since.elapsed());
        if verdict == Verdict::Failed && !warned {
            warned = true;
            tracing::warn!(
                "{text} (the multiplier times 2^EV is 11.2 in neither slot, nor under the title's override what it was, \
                 or a scene word is no number; later ones only say so){more}"
            );
        } else {
            tracing::info!("{text}{more}");
        }
        last = Some(r);
    }
}

fn stop(why: &str) {
    tracing::warn!(why, "exposure: what is read is not the title's exposure; no more lines of it in this run");
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reading(ev: f32, multiplier: f32) -> Reading {
        Reading { index: 0, ev, multiplier, scene: [1.0, 2.0, 3.0] }
    }

    /// The words of the probe's views: north is 0, west 90, south 180, east -90; up is positive.
    #[test]
    fn a_picture_s_place_is_said_in_the_probe_view_s_words() {
        let at = [-473.0, 1208.0, 4.5, 1.0];
        let up = [0.0, 0.0, 1.0, 0.0];
        for (ahead, yaw) in [([0.0f32, 1.0], "0.0"), ([-1.0, 0.0], "90.0"), ([1.0, 0.0], "-90.0")] {
            let right = [ahead[1], -ahead[0], 0.0, 0.0];
            let m = [right, up, [-ahead[0], -ahead[1], 0.0, 0.0], at];
            assert_eq!(place(&m, 50.0).replace("-0.0", "0.0"), format!("; camera -473.00,1208.00,4.50,{yaw},0.0 fov 50.0"));
        }
        let down = [[1.0, 0.0, 0.0, 0.0], [0.0, 0.5, 0.866_025_4, 0.0], [0.0, -0.866_025_4, 0.5, 0.0], at];
        assert!(place(&down, 60.0).ends_with(",-30.0 fov 60.0"), "{}", place(&down, 60.0));
    }

    #[test]
    fn exposure_reads_the_slot_the_index_leaves() {
        let mut block = vec![0u8; BLOCK];
        let mut put = |at: usize, v: [u8; 4]| block[at - FRONT..at - FRONT + 4].copy_from_slice(&v);
        for (k, v) in [(0usize, 1.0f32), (1, 10.0)] {
            put(EV + 4 * k, v.to_le_bytes());
            put(MULTIPLIER + 4 * k, (v + 1.0).to_le_bytes());
            for (i, at) in SCENE.into_iter().enumerate() {
                put(at + 4 * k, (v + 2.0 + i as f32).to_le_bytes());
            }
        }
        // Index 0: the second of each pair.
        assert_eq!(Reading::of(&block), Reading { index: 0, ev: 10.0, multiplier: 11.0, scene: [12.0, 13.0, 14.0] });
        block[0] = 1;
        assert_eq!(Reading::of(&block), Reading { index: 1, ev: 1.0, multiplier: 2.0, scene: [3.0, 4.0, 5.0] });
        // phone59: the EV's key is both slots', whichever the index leaves.
        let both = (u64::from(1.0f32.to_bits()) << 32) | u64::from(10.0f32.to_bits());
        assert_eq!(ev_pair(&block), both);
        block[0] = 0;
        assert_eq!(ev_pair(&block), both);
        // Whatever the index holds, the reading stays inside the copy.
        block[..4].copy_from_slice(&(-77i32).to_le_bytes());
        assert!(matches!(judge(&Reading::of(&block), &Reading::other(&block), false, None, true).0, Verdict::Wrong(_)));
        // errors76: the other slot is the one the index names.
        block[..4].copy_from_slice(&0i32.to_le_bytes());
        assert_eq!(Reading::other(&block), Reading { index: 0, ev: 1.0, multiplier: 2.0, scene: [3.0, 4.0, 5.0] });
    }

    /// The verdict of `r` alone (the other slot empty), the override as given.
    fn alone(r: &Reading, overridden: bool, last: Option<&Reading>) -> Verdict {
        judge(r, &reading(0.0, 0.0), overridden, last, true).0
    }

    #[test]
    fn exposure_checks_the_multiplier_against_the_ev() {
        // 2^-EV times 11.2.
        let a = reading(3.0, 1.4);
        assert!((a.factor() - 11.2).abs() < 1e-4);
        assert_eq!(alone(&a, false, None), Verdict::Passed, "the first one is checked too");
        assert_eq!(alone(&reading(4.0, 0.7), false, Some(&a)), Verdict::Passed, "the EV moved, the multiplier with it");
        assert_eq!(alone(&reading(4.0, 1.4), false, Some(&a)), Verdict::Failed, "the multiplier did not follow");
        assert_eq!(alone(&reading(3.0, 1.5), false, Some(&a)), Verdict::Failed, "nor at rest");
        // An override's white point of 8: known by a reading before, not alone, and only while the title's
        // override is on (errors76).
        let b = reading(3.0, 1.0);
        assert_eq!(alone(&b, true, None), Verdict::Failed);
        assert_eq!(alone(&b, true, Some(&a)), Verdict::Failed);
        assert_eq!(alone(&reading(4.0, 0.5), true, Some(&b)), Verdict::Other);
        assert_eq!(alone(&reading(4.0, 0.5), false, Some(&b)), Verdict::Failed, "no override, no other white point");
        assert_eq!(alone(&a, true, Some(&b)), Verdict::Passed, "and back");
        assert_eq!(alone(&Reading { scene: [1.0, f32::NAN, 1.0], ..a }, false, Some(&a)), Verdict::Failed);
    }

    /// C3NORT errors76: between the index's turn (FUN_140428180) and the multiplier the update makes
    /// (FUN_1428f8850) the slot to read holds this frame's EV beside the multiplier of two frames before;
    /// the other slot still holds the frame before's pair, which is what is judged and shown.
    /// c3nort74play 689 s: EV -9.138, multiplier 5906.8 (times 2^EV 10.48), no override: FAILED until now.
    #[test]
    fn a_slot_between_its_ev_and_its_multiplier_is_judged_by_the_frame_before_s_pair() {
        let mut block = vec![0u8; BLOCK];
        let mut put = |at: usize, v: f32| block[at - FRONT..at - FRONT + 4].copy_from_slice(&v.to_le_bytes());
        // Index 0: slot 1 is read. Two frames ago its EV was -9.043; now -9.138, the multiplier not yet made.
        let stale = (9.043f32).exp2() * WHITE;
        put(EV + 4, -9.138);
        put(MULTIPLIER + 4, stale);
        // Slot 0: the frame before's pair, whole.
        put(EV, -9.09);
        put(MULTIPLIER, 9.09f32.exp2() * WHITE);
        for (k, at) in SCENE.into_iter().enumerate() {
            put(at, 1.0 + k as f32);
            put(at + 4, 1.0 + k as f32);
        }
        let (r, before) = (Reading::of(&block), Reading::other(&block));
        assert!((r.factor() - 10.4855).abs() < 0.01, "{}", r.factor());
        assert_eq!(judge(&r, &before, false, None, true), (Verdict::Passed, Pair::Before));
        assert!(tail(Pair::Before, [0.0, 0.0], Verdict::Passed, &before).starts_with(" (the frame before's pair"));
        // Once the update made the multiplier, the slot to read passes itself.
        let made = Reading { multiplier: 9.138f32.exp2() * WHITE, ..r };
        assert_eq!(judge(&made, &before, false, None, true), (Verdict::Passed, Pair::Read));
        // Neither slot whole and no override: failed, the other slot's figure said.
        let torn = Reading { multiplier: stale * 1.5, ..before };
        assert_eq!(judge(&r, &torn, false, Some(&before), true).0, Verdict::Failed);
        let said = tail(Pair::Read, [0.0, 0.0], Verdict::Failed, &torn);
        assert!(said.contains("the override's weights 0 0; the other slot: EV -9.090"), "{said}");
    }

    /// C3NORT errors77: c3nort76play 8 s: EV 0, scene light 0 0 0, multiplier 1.0 in both slots
    /// (no frame measured, the title's white point before its visual settings) was "checks FAILED"
    /// and a WARN; it is not judged until a measured frame was read, and judged as any other after.
    #[test]
    fn an_unmeasured_pair_before_the_first_frame_is_not_judged() {
        let zero = Reading { index: 0, ev: 0.0, multiplier: 1.0, scene: [0.0; 3] };
        assert!(unmeasured(&zero, &zero));
        assert_eq!(judge(&zero, &zero, false, None, false), (Verdict::Unmeasured, Pair::Read));
        assert_eq!(judge(&zero, &zero, false, Some(&zero), false).0, Verdict::Unmeasured);
        // The settings' white point at EV 0 (c3nort76play from 52 s) passes.
        let set = Reading { multiplier: WHITE, ..zero };
        assert_eq!(judge(&set, &set, false, None, false).0, Verdict::Passed);
        // After a measured frame, zeros again are judged: the copy stopped.
        assert_eq!(judge(&zero, &zero, false, Some(&set), true).0, Verdict::Failed);
        // A measured frame in either slot is no unmeasured pair.
        let lit = Reading { ev: -12.426, multiplier: 6.1319e4, scene: [4563.5, 239.89, 19316.0], ..zero };
        assert!(!unmeasured(&zero, &lit) && !unmeasured(&lit, &zero));
        assert_eq!(judge(&Reading { multiplier: 2.0, ..lit }, &zero, false, None, false).0, Verdict::Failed);
        let said = line(&zero, None, (0, 0), Verdict::Unmeasured, Duration::ZERO);
        assert!(said.ends_with("checks not made: no frame measured yet (EV and scene light 0 in both slots), the multiplier \
                                is the title's white point before its visual settings"), "{said}");
        assert!(!said.contains("FAILED"));
        // errors77-check: judged again after a measured frame, after the settings' white point, or
        // LATE after the load; not before any of them (no load's clock: VICTORY_CLOCK unset).
        assert!(!unmeasured_judged(false, false, None));
        assert!(!unmeasured_judged(false, false, Some(LATE)));
        assert!(unmeasured_judged(false, false, Some(LATE + Duration::from_millis(1))));
        assert!(unmeasured_judged(true, false, None) && unmeasured_judged(false, true, None));
        // The white point 1.0 again after the settings' 11.2 was seen: FAILED, as before errors77.
        assert_eq!(judge(&zero, &zero, false, Some(&set), unmeasured_judged(false, set.factor_is(WHITE), None)).0, Verdict::Failed);
    }

    #[test]
    fn exposure_stops_where_it_is_none() {
        assert_eq!(alone(&reading(0.0, 0.0), false, None), Verdict::Early);
        let good = reading(3.0, 0.1);
        for bad in [reading(0.0, 0.0), reading(f32::NAN, 0.1), reading(3.0, f32::INFINITY), reading(3.0, -0.1), Reading { index: 2, ..good }] {
            assert!(matches!(alone(&bad, false, Some(&good)), Verdict::Wrong(_)), "{bad:?}");
        }
    }

    #[test]
    fn exposure_s_line() {
        let r = reading(3.0, 1.4);
        assert_eq!(
            line(&r, Some(Duration::from_millis(40_250)), (12, 4), Verdict::Passed, Duration::ZERO),
            "exposure: 40.2 s after the load, world clock 12:04, EV 3.000 (higher is brighter), multiplier 1.4000e0 (times \
             2^EV 11.2000), scene light 1.0000e0 2.0000e0 3.0000e0, EV the same bits for 0 s, checks passed"
        );
        let held = Duration::from_secs(75);
        assert!(line(&r, None, (0, 0), Verdict::Failed, held).starts_with("exposure: no load's clock, world clock 00:00, "));
        assert!(line(&r, None, (0, 0), Verdict::Failed, held).ends_with("checks FAILED"));
        assert!(line(&r, None, (0, 0), Verdict::Other, held).contains("checks passed, with another white point"));
        assert!(line(&r, None, (0, 0), Verdict::Passed, held).contains(", EV the same bits for 75 s, checks passed"));
    }
}
