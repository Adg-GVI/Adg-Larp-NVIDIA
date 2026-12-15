//! CGBJ C3BEAT: even pacing at the title's flip wait (cut `pace`, `crate::sixty::CUT_PACE`;
//! docs/topics/display.md "Even pacing", docs/topics/core3-sixty.md "Translation off the title's
//! threads"). Core 2's flip pacer (`victory-gpu` `pace.rs`, git history), ported.
//!
//! **Why presents come in pairs.** The title keeps one frame in flight: at its present the render
//! thread waits for the frame before's fence (FUN_142474740, core3-sixty.md "The frame throttle"),
//! so only a pair of presents has a fixed length; how a pair splits is free and wanders with each
//! frame's noise. Deferring larp's translation (cuts `defer`, `long`) moves work from the render
//! thread's part into the chain after it, and the presents alternate short/long (c3long2: lag-1
//! -0.1..-0.4, reversals 30-48 %, `runlog.py pacing`).
//!
//! **Where the beat is held.** The title's blocking flip wait (`crate::frame::wait` kind 2, on its
//! submit thread right before `PresentX`, title+0x142482405): held until the last let-go plus the
//! target. With frame generation Streamline places the frames it shows from these presents; the
//! submit thread's next submissions wait behind the hold, as behind a slow present.
//!
//! **The beat** ([`Beat`]): a wait's natural cost is half the time from the let-go two before to
//! when this one came unheld: the pair's mean whatever the hold of the one before did, so the
//! target never follows its own holds. The target is the median of the last [`WINDOW`] costs; a
//! wait is held to the last let-go plus the target, a late one never (a floor, not a clock).
//!
//! **The beat at the picture** (cut `picture`, C3PICTURE): `crate::picpace` holds the card's queue
//! before each picture's copy with a [`Pacer`] of its own (line `pace picture:`): what is shown
//! follows the card, which the flip wait's beat does not reach (c3pm2, PresentMon).
//!
//! **The line** (every [`LINE_S`] s, held or not): `pace: on|off target_ms= waits= held= hold_ms=
//! out_med= out_chg= out_rev= in_med= in_chg= in_rev=`: the target's median; the flip waits, those
//! held and ms held a wait; the let-go intervals (what the bench times) and the intervals as the
//! waits came: median, median change between successive intervals, reversals % (random ~67, pairs
//! ~100).

use std::collections::VecDeque;
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// Natural costs kept for the target.
const WINDOW: usize = 24;
/// Costs known before the target holds anything.
const KNOWN: usize = 6;
/// The longest target (a hold never exceeds it), ms.
const MOST_MS: f32 = 250.0;
/// An interval this long (ms) starts the costs again (a load, a pause).
const GAP_MS: f32 = 1000.0;
/// The line's period, s.
const LINE_S: f32 = 5.0;
/// The even beat of one stream of events: the natural costs and the target from them.
#[derive(Debug, Default)]
pub(crate) struct Beat {
    costs: VecDeque<f32>,
}

impl Beat {
    pub(crate) const fn new() -> Beat {
        Beat { costs: VecDeque::new() }
    }

    /// An event would have come at `natural` unheld; the event two before was let go at
    /// `two_before`, the one before at `before`: half the first span is its natural cost. A gap
    /// over [`GAP_MS`] starts the costs again.
    pub(crate) fn cost(&mut self, natural: Instant, two_before: Instant, before: Instant) {
        if ms(before.saturating_duration_since(two_before)) >= GAP_MS || ms(natural.saturating_duration_since(before)) >= GAP_MS {
            self.costs.clear();
            return;
        }
        self.costs.push_back(ms(natural.saturating_duration_since(two_before)) / 2.0);
        while self.costs.len() > WINDOW {
            self.costs.pop_front();
        }
    }

    /// The target interval, ms: the median of the last costs; none until [`KNOWN`] are known.
    pub(crate) fn target_ms(&self) -> Option<f32> {
        if self.costs.len() < KNOWN {
            return None;
        }
        let mut v: Vec<f32> = self.costs.iter().copied().collect();
        v.sort_by(f32::total_cmp);
        Some(v[v.len() / 2].min(MOST_MS))
    }

    /// When the next event may be let go: the last let go at `last` plus the target.
    pub(crate) fn due(&self, last: Instant) -> Option<Instant> {
        self.target_ms().map(|t| last + Duration::from_secs_f32(t / 1e3))
    }
}

/// The flip pacer and its line's window.
#[derive(Debug)]
pub(crate) struct Pacer {
    /// The line's name (`pace`, `pace present`).
    name: &'static str,
    beat: Beat,
    /// The last two let-go times, oldest first.
    out: [Option<Instant>; 2],
    entered: Option<Instant>,
    since: Option<Instant>,
    on: bool,
    waits: u32,
    held_n: u32,
    hold_ms: f64,
    targets: Vec<f32>,
    outs: Vec<f32>,
    ins: Vec<f32>,
}

impl Pacer {
    pub(crate) const fn new(name: &'static str) -> Pacer {
        Pacer {
            name,
            beat: Beat::new(),
            out: [None; 2],
            entered: None,
            since: None,
            on: false,
            waits: 0,
            held_n: 0,
            hold_ms: 0.0,
            targets: Vec::new(),
            outs: Vec::new(),
            ins: Vec::new(),
        }
    }

    /// A flip wait comes at `now`: how long to hold it (`hold`: pacing now; else nothing, the
    /// costs still kept).
    pub(crate) fn begin(&mut self, now: Instant, hold: bool) -> Duration {
        let due = match self.out {
            [Some(two), Some(one)] => {
                self.beat.cost(now, two, one);
                self.beat.due(one)
            }
            _ => None,
        };
        self.came(now, hold, self.beat.target_ms());
        match (hold, due) {
            (true, Some(d)) => d.saturating_duration_since(now),
            _ => Duration::ZERO,
        }
    }

    /// An event came at `now` (`on`: held when due), the target then `target`: the line's part.
    pub(crate) fn came(&mut self, now: Instant, on: bool, target: Option<f32>) {
        self.on = on;
        if let Some(e) = self.entered.replace(now) {
            let ms = ms(now.saturating_duration_since(e));
            if ms < GAP_MS {
                self.ins.push(ms);
            }
        }
        if let Some(t) = target {
            self.targets.push(t);
        }
    }

    /// The flip wait is let go at `now`, having been held for `held`.
    pub(crate) fn end(&mut self, now: Instant, held: Duration) {
        self.waits += 1;
        if held > Duration::from_micros(100) {
            self.held_n += 1;
            self.hold_ms += f64::from(ms(held));
        }
        if let Some(last) = self.out[1] {
            let iv = ms(now.saturating_duration_since(last));
            if iv < GAP_MS {
                self.outs.push(iv);
            }
        }
        self.out = [self.out[1], Some(now)];
    }

    /// The line's text once [`LINE_S`] have passed since the last (the window taken).
    pub(crate) fn line_due(&mut self, now: Instant) -> Option<String> {
        let since = *self.since.get_or_insert(now);
        if now.saturating_duration_since(since).as_secs_f32() < LINE_S {
            return None;
        }
        self.since = Some(now);
        let waits = std::mem::take(&mut self.waits);
        let held = std::mem::take(&mut self.held_n);
        let hold = std::mem::take(&mut self.hold_ms);
        let targets = std::mem::take(&mut self.targets);
        let outs = std::mem::take(&mut self.outs);
        let ins = std::mem::take(&mut self.ins);
        let ev = |v: &[f32]| {
            evenness(v).map_or_else(
                || "-".to_owned(),
                |e| format!("{:.1} {:.1} {:.0}", median(v), e.change_ms, e.flips_pct),
            )
        };
        let (o, i) = (ev(&outs), ev(&ins));
        let mut o = o.split(' ');
        let mut i = i.split(' ');
        Some(format!(
            "{}: {} target_ms={:.1} waits={waits} held={held} hold_ms={:.2} out_med={} out_chg={} out_rev={} \
             in_med={} in_chg={} in_rev={}",
            self.name,
            if self.on { "on" } else { "off" },
            median(&targets),
            hold / f64::from(waits.max(1)),
            o.next().unwrap_or("-"),
            o.next().unwrap_or("-"),
            o.next().unwrap_or("-"),
            i.next().unwrap_or("-"),
            i.next().unwrap_or("-"),
            i.next().unwrap_or("-"),
        ))
    }
}

fn median(v: &[f32]) -> f32 {
    let mut v = v.to_vec();
    v.sort_by(f32::total_cmp);
    v.get(v.len() / 2).copied().unwrap_or(0.0)
}

fn ms(d: Duration) -> f32 {
    d.as_secs_f32() * 1e3
}

/// How even a run of successive intervals is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Evenness {
    /// The share (%) of changes between successive intervals whose sign reverses the change
    /// before (random ~67 %, strict short/long pairs 100 %).
    pub flips_pct: f64,
    /// The median size of a change between successive intervals, ms.
    pub change_ms: f64,
}

/// The evenness of `run`; `None` with fewer than three intervals.
pub(crate) fn evenness(run: &[f32]) -> Option<Evenness> {
    let d: Vec<f32> = run.windows(2).map(|w| w[1] - w[0]).collect();
    if d.len() < 2 {
        return None;
    }
    let (mut flips, mut pairs) = (0usize, 0usize);
    for w in d.windows(2) {
        // (A zero change has no sign: not counted either way.)
        if w[0] != 0.0 && w[1] != 0.0 {
            pairs += 1;
            if (w[0] > 0.0) != (w[1] > 0.0) {
                flips += 1;
            }
        }
    }
    let mut changes: Vec<f32> = d.iter().map(|x| x.abs()).collect();
    changes.sort_by(f32::total_cmp);
    Some(Evenness {
        flips_pct: 100.0 * flips as f64 / pairs.max(1) as f64,
        change_ms: f64::from(changes[changes.len() / 2]),
    })
}

static PACER: Mutex<Pacer> = Mutex::new(Pacer::new("pace"));

/// The title's flip wait, after larp's clock: how long to hold it (nothing with the cut off; the
/// costs and the line are kept either way).
pub(crate) fn flip_begin(now: Instant) -> Duration {
    let hold = crate::sixty::cut(crate::sixty::CUT_PACE);
    PACER.lock().unwrap_or_else(|e| e.into_inner()).begin(now, hold)
}

/// The title's flip wait is let go, held for `held` (the line every [`LINE_S`] s).
pub(crate) fn flip_end(now: Instant, held: Duration) {
    let line = {
        let mut p = PACER.lock().unwrap_or_else(|e| e.into_inner());
        p.end(now, held);
        p.line_due(now)
    };
    if let Some(l) = line {
        tracing::info!("{l}");
    }
}

/// Sleeps until `due` (a millisecond short of it, then yields: `sleep` alone overshoots by up to
/// a scheduler tick).
pub(crate) fn sleep_until(due: Instant) {
    loop {
        let left = due.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return;
        }
        if left > Duration::from_micros(1500) {
            std::thread::sleep(left - Duration::from_millis(1));
        } else {
            std::thread::yield_now();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// CGBJ C3DROPIT: how late a sleep comes back on this PC: what a wait's tail of yields has to
    /// cover ([`sleep_until`]). By hand, it measures:
    /// `cargo test -p larp-gpu --lib -- --ignored a_sleeps_overshoot --nocapture`.
    #[test]
    #[ignore = "a measurement, about 10 s; run by hand"]
    fn a_sleeps_overshoot() {
        for asked in [500, 1000, 3000, 8000u64] {
            let mut late: Vec<f64> = (0..600)
                .map(|_| {
                    let asked = Duration::from_micros(asked);
                    let began = Instant::now();
                    std::thread::sleep(asked);
                    (began.elapsed() - asked).as_secs_f64() * 1e6
                })
                .collect();
            late.sort_by(f64::total_cmp);
            let at = |q: f64| late[((late.len() - 1) as f64 * q) as usize];
            let past = late.iter().filter(|&&us| us > 250.0).count();
            println!("sleep of {asked} us: late by median {:.0} us, p95 {:.0}, p99 {:.0}, most {:.0}; {past} of 600 by over 250 us", at(0.5), at(0.95), at(0.99), at(1.0));
        }
    }

    #[test]
    fn evenness_tells_pairs_from_even_frames() {
        let pairs = [50.0, 15.0, 48.0, 14.0, 52.0, 13.0, 50.0, 16.0];
        let e = evenness(&pairs).unwrap();
        assert_eq!(e.flips_pct, 100.0);
        assert!(e.change_ms > 30.0, "{e:?}");
        let even = [33.0, 33.5, 33.0, 34.0, 33.2, 33.1, 33.9, 33.3];
        assert!(evenness(&even).unwrap().change_ms < 1.0);
        assert!(evenness(&[10.0, 50.0]).is_none());
        assert_eq!(evenness(&[30.0, 31.0, 32.0, 33.0]).unwrap().flips_pct, 0.0);
    }

    /// A fixed pseudo-random normal noise (no clock: the pacer is fed times).
    struct Noise(u64);

    impl Noise {
        fn uniform(&mut self) -> f32 {
            self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            ((self.0 >> 40) as f32 + 0.5) / (1u64 << 24) as f32
        }

        /// Normal, standard deviation `s` (Box-Muller).
        fn normal(&mut self, s: f32) -> f32 {
            let (a, b) = (self.uniform(), self.uniform());
            s * (-2.0 * a.ln()).sqrt() * (std::f32::consts::TAU * b).cos()
        }

        /// A late chain now and then: 3 % of frames, 20-60 ms.
        fn spike(&mut self) -> f32 {
            if self.uniform() < 0.03 { 20.0 + 40.0 * self.uniform() } else { 0.0 }
        }
    }

    /// The title's pair through the flip pacer: presents `P(N+1) = max(P(N), set(N-1)) + R`, let
    /// go at the flip wait's end, each fence set `C` after. `R` and `C` as c3long2's `long` passes
    /// split their pairs (~71 ms: the render thread's part 25, the chain 46), with c3long2-like
    /// noise. Unpaced the let-go intervals come in short/long pairs; paced their median change is
    /// under 4 ms at no more than 6 % of the frame rate.
    #[test]
    fn the_flip_pacer_evens_the_titles_pairs() {
        fn run(on: bool) -> (f64, Evenness) {
            let (r, c) = (25.0f32, 46.0f32);
            let mut noise = Noise(12345);
            let t0 = Instant::now();
            let at = |ms: f32| t0 + Duration::from_secs_f32(ms.max(0.0) / 1e3);
            let mut p = Pacer::new("pace");
            let (mut pres, mut put, mut sets) = (vec![0.0f32, r], vec![0.0f32, r], vec![c, r + c]);
            for k in 2..4000 {
                let pk = pres[k - 1].max(sets[k - 2]) + (r + noise.normal(3.6)).max(3.0);
                let hold = p.begin(at(pk), on);
                let out = pk + ms(hold);
                p.end(at(out), hold);
                pres.push(pk);
                put.push(out);
                sets.push(out + (c + noise.normal(6.0) + noise.spike()).max(5.0));
            }
            let iv: Vec<f32> = put[300..].windows(2).map(|w| w[1] - w[0]).collect();
            let mean = iv.iter().map(|&x| f64::from(x)).sum::<f64>() / iv.len() as f64;
            (mean, evenness(&iv).unwrap())
        }
        let (off_ms, off) = run(false);
        let (on_ms, on) = run(true);
        assert!(off.flips_pct > 80.0 && off.change_ms > 10.0, "unpaced {off:?}");
        assert!(on.change_ms < 4.0, "paced {on:?}, unpaced {off:?}");
        assert!(on_ms <= off_ms * 1.06, "paced {on_ms:.2} ms against {off_ms:.2}");
    }

    /// The target is the pair's mean whatever the holds did: a hold of the event before does not
    /// enter the next cost, so the target does not climb on its own holds.
    #[test]
    fn the_beat_does_not_follow_its_own_holds() {
        let t0 = Instant::now();
        let at = |ms: f32| t0 + Duration::from_secs_f32(ms / 1e3);
        let mut b = Beat::new();
        // Pairs 20/60 ms: costs 40 whatever the split.
        let mut out = vec![0.0f32, 20.0];
        for k in 2..40 {
            let natural = out[k - 2] + 80.0;
            b.cost(at(natural), at(out[k - 2]), at(out[k - 1]));
            let due = b.due(at(out[k - 1])).map_or(natural, |d| ms(d.duration_since(t0)));
            out.push(natural.max(due));
        }
        assert!((b.target_ms().unwrap() - 40.0).abs() < 0.5, "{:?}", b.target_ms());
        let iv: Vec<f32> = out[20..].windows(2).map(|w| w[1] - w[0]).collect();
        assert!(iv.iter().all(|&x| (x - 40.0).abs() < 0.5), "{iv:?}");
        // A gap starts the costs again.
        b.cost(at(5000.0), at(out[38]), at(out[39]));
        assert!(b.target_ms().is_none());
    }

    /// The line names the state and the let-go intervals' evenness, and takes its window.
    #[test]
    fn the_line_reads_its_window() {
        let t0 = Instant::now();
        let at = |ms: f32| t0 + Duration::from_secs_f32(ms / 1e3);
        let mut p = Pacer::new("pace");
        let mut t = 0.0f32;
        let mut line = None;
        for k in 0..200 {
            t += if k % 2 == 0 { 20.0 } else { 60.0 };
            let hold = p.begin(at(t), false);
            p.end(at(t), hold);
            if let Some(l) = p.line_due(at(t)) {
                line = Some(l);
                break;
            }
        }
        let line = line.expect("a line within 5 s");
        assert!(line.starts_with("pace: off "), "{line}");
        assert!(line.contains("held=0 ") && line.contains("out_chg=40.0 ") && line.contains("out_rev=100 "), "{line}");
        assert_eq!(p.waits, 0);
    }
}
