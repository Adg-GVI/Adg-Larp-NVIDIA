//! (ours, C3BENCHHUD, the user, 2026-12-10: "show the progress of benchmark 1/x spots, display
//! something when switching spots") What a benchmark shows on the picture while it runs
//! (docs/topics/benchmark.md "On the picture"):
//!
//! - in flight a strip in the middle of the bottom, one line and a bar: the spot's number of how many,
//!   its name, the phase, the frame rate here, the time left, and the whole run as the bar;
//! - while the benchmark travels to the next spot a card in the middle: its name and number, the frame
//!   rate so far and the time left. It goes within a quarter second of the flight's going on;
//! - before the first spot, what the start waits for;
//! - at the end the result ([`crate::benchend`], shown by `larp-hle` `bench.rs`).
//!
//! All as small as they can be (the user, 2026-12-10: "super compact"): the full table is in the
//! log's summary lines and the CSV.
//!
//! A thread of its own reads the run ([`crate::benchrun`]) four times a second and hands a panel to
//! the overlay when its content changed, the strip at most once a second (each is drawn anew).
//! `VICTORY_BENCH_HUD=0` shows none of the progress, nor the stats by themselves (`Run-Bench.ps1 -NoPanel`).

use std::sync::{Mutex, MutexGuard, Once, OnceLock};
use std::time::{Duration, Instant};

use crate::benchrun::{self, Open, Tally};
use crate::overlay::{self, Band, Panel, Row, Span, Tone};

/// The flight's spots in its order: slug and name (`Addons/benchmark/src/spots.rs`, `SPOTS`; the
/// test `the_picks_name_the_flights_spots_and_phases` in larp-hle holds the two together).
pub const SPOTS: [(&str, &str); 10] = [
    ("downtown", "Downtown (south)"),
    ("industrial", "Industrial"),
    ("airport", "Airport runway"),
    ("suburbs-north", "Suburbs North"),
    ("suburbs-south", "Suburbs South"),
    ("key-lento", "Key Lento"),
    ("hamlet", "Hamlet"),
    ("marsh", "Marsh (highway)"),
    ("stone-hills", "Stone Hills (highway)"),
    ("beach", "North Beach"),
];

/// A spot's name; a slug not known here as it is.
pub fn spot_name(slug: &str) -> &str {
    SPOTS.iter().find(|s| s.0 == slug).map_or(slug, |s| s.1)
}

/// The colour a frame rate is shown in: 60 and over, 30 and over, under.
pub fn rate_colour(fps: f64) -> [u8; 3] {
    match fps {
        f if f >= 60.0 => [132, 204, 148],
        f if f >= 30.0 => [228, 182, 100],
        _ => [224, 112, 100],
    }
}

/// What the flight's `start` mark says it flies.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Plan {
    /// `real` or `clean`.
    pub world: String,
    pub spots: Vec<String>,
    pub phases: Vec<String>,
    pub passes: u32,
    /// The flight's length without the travel, s.
    flight_s: f32,
}

/// `k=v` of a line.
pub(crate) fn word<'a>(line: &'a str, key: &str) -> Option<&'a str> {
    line.split_whitespace().find_map(|w| w.strip_prefix(key)?.strip_prefix('='))
}

/// Reads the text after `start `.
pub(crate) fn plan(text: &str) -> Option<Plan> {
    let field = |key: &str| word(text, key);
    let list = |key: &str| -> Option<Vec<String>> {
        let v: Vec<String> = field(key)?.split(',').filter(|s| !s.is_empty()).map(str::to_owned).collect();
        (!v.is_empty()).then_some(v)
    };
    Some(Plan {
        world: field("world").unwrap_or("real").to_owned(),
        spots: list("spots")?,
        phases: list("phases")?,
        passes: field("passes")?.parse().ok().filter(|&n| n > 0)?,
        flight_s: field("flight_s")?.parse().ok().filter(|s: &f32| s.is_finite() && *s > 0.0)?,
    })
}

/// The run as the panels show it.
#[derive(Clone, Debug, Default, PartialEq)]
struct View {
    plan: Option<Plan>,
    open: Option<Open>,
    done: Vec<Tally>,
}

/// A stop's travel before one has been measured, s.
const TRAVEL_S: f32 = 10.0;

impl View {
    /// The stop the run is at (1 the first) and how many there are, over all passes.
    fn stop(&self) -> Option<(usize, usize)> {
        let (plan, open) = (self.plan.as_ref()?, self.open.as_ref()?);
        let at = plan.spots.iter().position(|s| *s == open.slug)?;
        Some((open.pass.max(1) as usize * plan.spots.len() - plan.spots.len() + at + 1, plan.spots.len() * plan.passes as usize))
    }

    /// `Spot 3 of 10`, with more than one pass `Pass 1 of 2, spot 3 of 10`.
    fn place(&self) -> Option<String> {
        let (plan, (stop, _)) = (self.plan.as_ref()?, self.stop()?);
        let n = plan.spots.len();
        let spot = (stop - 1) % n + 1;
        Some(if plan.passes > 1 {
            format!("Pass {} of {}, spot {spot} of {n}", (stop - 1) / n + 1, plan.passes)
        } else {
            format!("Spot {spot} of {n}")
        })
    }

    /// `3/10`, with more than one pass `Pass 1/2 3/10`.
    fn short(&self) -> Option<String> {
        let (plan, (stop, _)) = (self.plan.as_ref()?, self.stop()?);
        let n = plan.spots.len();
        let spot = (stop - 1) % n + 1;
        Some(if plan.passes > 1 { format!("Pass {}/{} {spot}/{n}", (stop - 1) / n + 1, plan.passes) } else { format!("{spot}/{n}") })
    }

    /// The flight done, s, and its whole length.
    fn flown(&self) -> Option<(f32, f32)> {
        let all = self.plan.as_ref()?.flight_s;
        let done: f32 = self.done.iter().filter(|t| t.phase != "travel").map(|t| t.secs).sum();
        let now = self.open.as_ref().filter(|o| o.phase != "travel").map_or(0.0, |o| o.elapsed.min(o.secs));
        Some(((done + now).min(all), all))
    }

    /// The time left, s: the flight's rest, and for each stop still to reach the mean travel so far.
    fn left(&self) -> Option<f32> {
        let (flown, all) = self.flown()?;
        let (stop, stops) = self.stop()?;
        let travels: Vec<f32> = self.done.iter().filter(|t| t.phase == "travel").map(|t| t.ms as f32 / 1e3).collect();
        let mean = if travels.is_empty() { TRAVEL_S } else { travels.iter().sum::<f32>() / travels.len() as f32 };
        let here = self.open.as_ref().filter(|o| o.phase == "travel").map_or(0.0, |o| (mean - o.elapsed).max(0.0));
        Some(all - flown + here + mean * (stops - stop.min(stops)) as f32)
    }

    /// The mean frame rate of the flight at `slug` (`None`: the whole run), the open segment too.
    fn fps(&self, slug: Option<&str>) -> Option<f64> {
        let wanted = |s: &str, phase: &str| phase != "travel" && slug.is_none_or(|w| w == s);
        let mut sum = (0usize, 0.0f64);
        for t in self.done.iter().filter(|t| wanted(&t.slug, &t.phase)) {
            sum = (sum.0 + t.frames, sum.1 + t.ms);
        }
        if let Some(o) = self.open.as_ref().filter(|o| wanted(&o.slug, &o.phase)) {
            sum = (sum.0 + o.frames, sum.1 + f64::from(o.elapsed) * 1e3);
        }
        // Under half a second says nothing yet.
        (sum.0 > 0 && sum.1 >= 500.0).then(|| sum.0 as f64 * 1e3 / sum.1)
    }
}

pub(crate) fn span(column: u16, text: impl Into<String>, tone: Tone) -> Span {
    Span { column, text: text.into(), tone }
}

/// `text` against the right edge of a panel `columns` wide, `gap` before it.
pub(crate) fn right(columns: u16, gap: u16, text: impl Into<String>, tone: Tone) -> Span {
    let text = text.into();
    let column = columns.saturating_sub(gap + text.chars().count() as u16);
    Span { column, text, tone }
}

pub(crate) fn row(spans: Vec<Span>) -> Row {
    Row { band: Band::Plain, spans }
}

/// `m:ss`.
fn clock(secs: f32) -> String {
    let s = secs.max(0.0).round() as u32;
    format!("{}:{:02}", s / 60, s % 60)
}

/// The run's bar: the flight done, of 65,535ths.
fn bar(share: f32, thick: u8) -> Row {
    let filled = (share.clamp(0.0, 1.0) * f32::from(u16::MAX)) as u16;
    Row { band: Band::Meter { parts: vec![(filled, [120, 170, 255])], mark: None, thick }, spans: Vec::new() }
}

const STRIP: u16 = 64;
const CARD: u16 = 50;

/// The strip before the first spot: what the start waits for.
fn waiting(what: &str) -> Panel {
    let line = vec![span(0, "Benchmark", Tone::Heading), span(11, what, Tone::Now), right(STRIP, 0, "Esc: stop", Tone::Dim)];
    Panel { columns: STRIP, rows: vec![row(line)] }
}

/// The strip in flight.
fn strip(v: &View) -> Option<Panel> {
    let (plan, open) = (v.plan.as_ref()?, v.open.as_ref()?);
    let (flown, all) = v.flown()?;
    let phase = match plan.phases.iter().position(|p| *p == open.phase) {
        Some(k) => format!("{} {}/{}", open.phase, k + 1, plan.phases.len()),
        None => open.phase.clone(),
    };
    let place = v.short()?;
    let name = place.chars().count() as u16 + 1;
    let mut line = vec![span(0, place, Tone::Value), span(name, spot_name(&open.slug), Tone::Heading), span(38, phase, Tone::Dim)];
    if let Some(here) = v.fps(Some(&open.slug)) {
        line.push(span(50, format!("{here:.0} fps"), Tone::Rgb(rate_colour(here))));
    }
    line.push(right(STRIP, 0, clock(v.left()?), Tone::Text));
    Some(Panel { columns: STRIP, rows: vec![row(line), bar(flown / all, 4)] })
}

/// The card while the benchmark travels to the next spot.
fn card(v: &View) -> Option<Panel> {
    let (plan, open) = (v.plan.as_ref()?, v.open.as_ref()?);
    let (flown, all) = v.flown()?;
    let (stop, _) = v.stop()?;
    let n = plan.spots.len();
    let mut line = Vec::new();
    match v.fps(None) {
        Some(run) => line.push(span(0, format!("{run:.0} fps so far"), Tone::Rgb(rate_colour(run)))),
        None => line.push(span(0, "Loading", Tone::Now)),
    }
    if plan.passes > 1 {
        line.push(span(18, format!("Pass {}/{}", (stop - 1) / n + 1, plan.passes), Tone::Dim));
    }
    line.push(right(CARD, 0, format!("{} left", clock(v.left()?)), Tone::Text));
    let head = vec![span(0, spot_name(&open.slug), Tone::Heading), right(CARD, 0, format!("{}/{n}", (stop - 1) % n + 1), Tone::Value)];
    Some(Panel { columns: CARD, rows: vec![Row { band: Band::Head, spans: head }, bar(flown / all, 4), row(line)] })
}

/// The last `start` mark's plan, and the finished segments read so far with the run they are of.
struct Seen {
    run: u32,
    plan: Option<Plan>,
    done: Vec<Tally>,
}

fn seen() -> MutexGuard<'static, Seen> {
    static SEEN: Mutex<Seen> = Mutex::new(Seen { run: 0, plan: None, done: Vec::new() });
    SEEN.lock().unwrap_or_else(|e| e.into_inner())
}

/// The flight's `start` mark (the text after it).
pub(crate) fn note_start(text: &str) {
    let mut s = seen();
    s.run = benchrun::run_number();
    s.plan = plan(text);
    s.done.clear();
    if s.plan.is_none() {
        tracing::warn!(target: "bench", text, "the start mark is not read: no progress shown");
    }
}

/// The plan of the run flown last (its `start` mark's).
pub(crate) fn flown_plan() -> Option<Plan> {
    let s = seen();
    (s.run == benchrun::run_number()).then(|| s.plan.clone()).flatten()
}

/// The run now.
fn view() -> View {
    let mut s = seen();
    if s.run != benchrun::run_number() {
        // Another run asked for: its start mark has not come yet.
        return View::default();
    }
    let (open, new) = benchrun::read(s.done.len());
    s.done.extend(new);
    View { plan: s.plan.clone(), open, done: s.done.clone() }
}

/// Where the run stands, for the settings menu: `Spot 3 of 10, Suburbs South: look; 4:12 left`.
pub fn status() -> Option<String> {
    let v = view();
    let open = v.open.as_ref()?;
    Some(format!("{}, {}: {}; {} left.", v.place()?, spot_name(&open.slug), open.phase, clock(v.left()?)))
}

/// What the start waits for.
fn start_waits(in_play: bool, go: bool, making: u64) -> String {
    match (in_play, go, making) {
        (false, ..) => "Starting the game".to_owned(),
        (true, false, 0) => "Waiting for the world to load".to_owned(),
        (true, false, n) => format!("Waiting for {n} pipelines to be built"),
        (true, true, _) => "Setting the clock and the weather".to_owned(),
    }
}

/// What shows now.
#[derive(Clone, Debug, PartialEq)]
enum Shown {
    Nothing,
    Strip(Panel),
    Card(Panel),
}

/// What to show; `None`: what shows already stays (between two segments).
fn wanted() -> Option<Shown> {
    if !benchrun::active() {
        return Some(if benchrun::writing() { Shown::Strip(waiting("Done: writing the results")) } else { Shown::Nothing });
    }
    let v = view();
    let Some(open) = &v.open else {
        return v
            .done
            .is_empty()
            .then(|| Shown::Strip(waiting(&start_waits(benchrun::in_play(), benchrun::started(), crate::pipeline::making()))));
    };
    // The settings menu's place is the card's: while a panel shows there, the strip.
    if open.phase == "travel" && !overlay::middle_shown() {
        return card(&v).map(Shown::Card);
    }
    strip(&v).map(Shown::Strip)
}

/// A benchmark is asked for: the F3 stats show in full until it ends (C3MENU3), and the thread that shows its
/// progress starts (once).
pub(crate) fn start() {
    static STARTED: Once = Once::new();
    static OFF: OnceLock<bool> = OnceLock::new();
    if *OFF.get_or_init(|| std::env::var("VICTORY_BENCH_HUD").is_ok_and(|v| v.trim() == "0")) {
        return;
    }
    overlay::stats::bench(true);
    STARTED.call_once(|| {
        let spawned = std::thread::Builder::new().name("bench progress".into()).spawn(|| {
            let mut shown = Shown::Nothing;
            let mut drawn = Instant::now();
            loop {
                let soon = |w: &Shown| matches!((w, &shown), (Shown::Strip(_), Shown::Strip(_))) && drawn.elapsed() < Duration::from_secs(1);
                if let Some(want) = wanted().filter(|w| *w != shown && !soon(w)) {
                    match &want {
                        Shown::Nothing => {
                            overlay::hide_low();
                            overlay::hide_card();
                        }
                        Shown::Strip(p) => {
                            overlay::show_low(p.clone());
                            overlay::hide_card();
                        }
                        Shown::Card(p) => {
                            overlay::show_card(p.clone());
                            overlay::hide_low();
                        }
                    }
                    shown = want;
                    drawn = Instant::now();
                }
                std::thread::sleep(Duration::from_millis(250));
            }
        });
        if let Err(e) = spawned {
            tracing::warn!(target: "bench", "no thread for the progress shown: {e}");
        }
    });
}

/// Nothing runs past a panel's edge or into the span after it.
#[cfg(test)]
pub(crate) fn fits(p: &Panel) {
    for r in p.rows.iter().filter(|r| !matches!(r.band, Band::Meter { .. } | Band::Rule)) {
        let mut end = 0u16;
        for (n, s) in r.spans.iter().enumerate() {
            let wide = if r.band == Band::Head && n == 0 { 2 } else { 1 };
            assert!(n == 0 || s.column > end, "{:?} runs into the span before it", s.text);
            end = s.column + wide * s.text.chars().count() as u16;
            assert!(end <= p.columns, "{:?} ends at {end} of {}", s.text, p.columns);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const START: &str = "plan=downtown,suburbs-south,beach/settle,look spots=downtown,suburbs-south,beach phases=settle,look passes=2 flight_s=90 clock=13:00 date=2026-06-15 weather=clear world=real traffic=game parked=game fov=50";

    fn tally(slug: &str, phase: &str, secs: f32, frames: usize, ms: f64) -> Tally {
        Tally { slug: slug.into(), phase: phase.into(), secs, frames, ms }
    }

    fn open(pass: u32, slug: &str, phase: &str, secs: f32, elapsed: f32, frames: usize) -> Option<Open> {
        Some(Open { pass, slug: slug.into(), phase: phase.into(), secs, elapsed, frames })
    }

    fn text(p: &Panel) -> Vec<String> {
        p.rows.iter().map(|r| r.spans.iter().map(|s| s.text.as_str()).collect::<Vec<_>>().join("|")).collect()
    }

    #[test]
    fn the_start_mark_is_read() {
        let p = plan(START).unwrap();
        assert_eq!((p.spots.len(), p.phases.len(), p.passes, p.flight_s), (3, 2, 2, 90.0));
        assert_eq!(p.world, "real");
        assert_eq!(plan("plan=all"), None);
        assert_eq!(plan("spots= phases=look passes=1 flight_s=10"), None);
    }

    #[test]
    fn the_strip_says_where_the_run_is() {
        // Pass 1: downtown flown (5 + 10 s), suburbs-south's look 4 s in.
        let v = View {
            plan: plan(START),
            open: open(1, "suburbs-south", "look", 10.0, 4.0, 160),
            done: vec![
                tally("downtown", "travel", 0.0, 100, 8000.0),
                tally("downtown", "settle", 5.0, 300, 5000.0),
                tally("downtown", "look", 10.0, 600, 10_000.0),
                tally("suburbs-south", "travel", 0.0, 90, 6000.0),
                tally("suburbs-south", "settle", 5.0, 200, 5000.0),
            ],
        };
        assert_eq!(v.stop(), Some((2, 6)));
        assert_eq!(v.flown(), Some((24.0, 90.0)));
        // 66 s of flight, and four stops to reach at 7 s each.
        assert_eq!(v.left(), Some(66.0 + 28.0));
        assert_eq!(v.fps(Some("downtown")), Some(60.0));
        assert_eq!(v.fps(Some("suburbs-south")), Some(40.0), "360 frames in 9 s; travel left out");
        assert_eq!(v.fps(Some("beach")), None);
        let p = strip(&v).unwrap();
        let t = text(&p);
        assert_eq!(t[0], "Pass 1/2 2/3|Suburbs South|look 2/2|40 fps|1:34");
        assert_eq!(p.rows.len(), 2);
        assert_eq!(v.place().unwrap(), "Pass 1 of 2, spot 2 of 3");
        fits(&p);
    }

    #[test]
    fn the_card_names_the_next_spot() {
        let v = View {
            plan: plan(&START.replace("passes=2", "passes=1").replace("flight_s=90", "flight_s=45")),
            open: open(1, "suburbs-south", "travel", 0.0, 2.0, 60),
            done: vec![
                tally("downtown", "travel", 0.0, 100, 8000.0),
                tally("downtown", "settle", 5.0, 100, 5000.0),
                tally("downtown", "look", 10.0, 200, 10_000.0),
            ],
        };
        // 30 s of flight, the rest of this travel (8 - 2 s), one more travel.
        assert_eq!(v.left(), Some(30.0 + 6.0 + 8.0));
        let p = card(&v).unwrap();
        let t = text(&p);
        assert_eq!((t[0].as_str(), t[2].as_str()), ("Suburbs South|2/3", "20 fps so far|0:44 left"));
        fits(&p);
    }

    /// Every spot's name fits the strip (two passes, the widest rates) and the card's large line.
    #[test]
    fn every_spot_fits() {
        let all = SPOTS.map(|s| s.0).join(",");
        let p = plan(&format!("plan=all spots={all} phases=settle,look,route,climb,circle,dash passes=6 flight_s=5400"));
        for (slug, _) in SPOTS {
            for phase in ["travel", "settle", "circle"] {
                let v = View {
                    plan: p.clone(),
                    open: open(6, slug, phase, 28.0, 10.0, 1650),
                    done: vec![tally(slug, "look", 12.0, 1980, 12_000.0)],
                };
                fits(&strip(&v).unwrap());
                fits(&card(&v).unwrap());
            }
        }
        for what in [start_waits(false, false, 0), start_waits(true, false, 0), start_waits(true, false, 12_345), start_waits(true, true, 0)] {
            fits(&waiting(&what));
        }
    }

    #[test]
    fn a_plan_the_marks_do_not_fit_shows_nothing_wrong() {
        let v = View { plan: plan(START), open: open(1, "elsewhere", "look", 10.0, 1.0, 10), done: Vec::new() };
        assert!(strip(&v).is_none() && card(&v).is_none());
        let v = View { plan: None, open: open(1, "beach", "look", 10.0, 1.0, 10), done: Vec::new() };
        assert!(strip(&v).is_none() && card(&v).is_none());
    }

    #[test]
    fn times_and_colours() {
        assert_eq!((clock(0.0), clock(59.6), clock(605.0), clock(-3.0)), ("0:00".into(), "1:00".into(), "10:05".into(), "0:00".into()));
        assert!(rate_colour(60.0) != rate_colour(59.9) && rate_colour(30.0) != rate_colour(29.9));
    }
}
