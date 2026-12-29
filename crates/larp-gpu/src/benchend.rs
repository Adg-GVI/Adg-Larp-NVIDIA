//! (ours, C3BENCHEND, the user, 2026-12-10: "make the benchmark end screen better and more
//! informative") What a benchmark shows when it has ended (docs/topics/benchmark.md "On the picture"):
//!
//! - the world it flew and the picture settings, the run's frame rate in large with its 1 % low and
//!   its longest frame, and the difference to the last run of the same plan;
//! - the share of the flight under 30, from 30 to 60 and over 60 fps, and the frame rate over the
//!   whole flight as a graph in the same three colours, the spots numbered under it;
//! - a row a spot: frame rate, 1 % low, longest frame, frames over 100 ms, the difference to the last run;
//! - the rate of each part of the flight, what did not go as planned, where the files are.
//!
//! The last run comes from `bench-history.txt` beside the run's files: a line for each run that went
//! as planned to its end. Only runs of the same world, spots, parts and passes are compared.

use crate::benchhud::{Plan, rate_colour, right, row, span, spot_name, word};
use crate::overlay::{Band, Panel, Row, Span, Tone};

/// A run kept in the history.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Past {
    /// World, spots, parts and passes ([`key`]).
    key: String,
    /// The picture settings ([`setup`]).
    setup: String,
    fps: f64,
    spots: Vec<(String, f64)>,
}

/// An ended run, for its end screen.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Report {
    /// Its summary lines and where its files went ([`crate::benchrun::result`]).
    pub(crate) lines: Vec<String>,
    pub(crate) plan: Option<Plan>,
    pub(crate) setup: String,
    /// Each spot's frame intervals in the flight's order, ms (the segments the summary uses).
    pub(crate) spots: Vec<(String, Vec<f32>)>,
    /// Pictures the display got for each frame of the game (2 with frame generation at 2x).
    pub(crate) shown: Option<f64>,
    /// The last run of the same plan.
    pub(crate) before: Option<Past>,
}

/// What a run flew, to find the last one like it.
fn key(p: &Plan) -> String {
    format!("{} {} {} {}", p.world, p.spots.join(","), p.phases.join(","), p.passes)
}

/// The picture settings now: the upscaler with its render size, and ray tracing.
pub(crate) fn setup() -> String {
    format!("{}, RT {}", crate::dlss::in_use(), if crate::nort::off() { "off" } else { "on" })
}

fn fps_of(line: &str) -> Option<f64> {
    word(line, "avg_ms")?.parse::<f64>().ok().filter(|v| *v > 0.0).map(|v| 1000.0 / v)
}

fn find<'a>(lines: &'a [String], prefix: &str) -> Option<&'a str> {
    lines.iter().find_map(|l| l.strip_prefix(prefix))
}

/// How many segments did not go as planned, and how many failed their check.
fn faults(lines: &[String]) -> (u32, u32) {
    let run = find(lines, "summary run ").unwrap_or_default();
    let count = |k: &str| word(run, k).and_then(|v| v.parse::<u32>().ok()).unwrap_or(0);
    (count("differs") + count("cut") + count("unknown") + count("loading"), count("checks_failed"))
}

fn stopped(lines: &[String]) -> bool {
    find(lines, "summary run ").and_then(|r| word(r, "ended")).is_some_and(|e| e == "aborted")
}

impl Past {
    /// This run, to be kept: only one that went as planned to its end.
    pub(crate) fn of(r: &Report) -> Option<Past> {
        if stopped(&r.lines) || faults(&r.lines) != (0, 0) {
            return None;
        }
        let spots = r.lines.iter().filter_map(|l| l.strip_prefix("summary "));
        Some(Past {
            key: key(r.plan.as_ref()?),
            setup: r.setup.clone(),
            fps: find(&r.lines, "summary phase=all ").and_then(fps_of)?,
            spots: spots.filter_map(|l| Some((word(l, "spot")?.to_owned(), fps_of(l)?))).collect(),
        })
    }

    /// Its line: `<key>|<setup>|<fps>|<spot>=<fps>,...`.
    fn line(&self) -> String {
        let spots: Vec<String> = self.spots.iter().map(|(s, f)| format!("{s}={f:.2}")).collect();
        format!("{}|{}|{:.2}|{}", self.key, self.setup, self.fps, spots.join(","))
    }

    fn parse(line: &str) -> Option<Past> {
        let mut f = line.trim_end().split('|');
        let (key, setup, fps, spots) = (f.next()?, f.next()?, f.next()?, f.next()?);
        Some(Past {
            key: key.to_owned(),
            setup: setup.to_owned(),
            fps: fps.parse().ok().filter(|v: &f64| v.is_finite() && *v > 0.0)?,
            spots: spots.split(',').filter_map(|s| s.split_once('=')).filter_map(|(s, f)| Some((s.to_owned(), f.parse().ok()?))).collect(),
        })
    }
}

/// The last run like this one in the history beside the run's files, then this one added to it.
pub(crate) fn compare_and_keep(r: &mut Report, dir: &std::path::Path) -> std::io::Result<()> {
    use std::io::Write;
    let path = dir.join("bench-history.txt");
    let Some(plan) = r.plan.as_ref() else { return Ok(()) };
    let key = key(plan);
    match std::fs::read_to_string(&path) {
        Ok(text) => r.before = text.lines().rev().filter_map(Past::parse).find(|p| p.key == key),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => return Err(e),
    }
    let Some(now) = Past::of(r) else { return Ok(()) };
    let mut f = std::fs::OpenOptions::new().create(true).append(true).open(&path)?;
    writeln!(f, "{}", now.line())
}

const COLUMNS: u16 = 66;
/// The graph's bars ([`Band::Bars`]: three pixels each, a column is twelve).
const BARS: usize = COLUMNS as usize * 4;

/// The frame rate in each of `n` equal slices of the time `ms` covers: the frames in a slice, the part
/// of one that reaches into it counted as that part, over its length.
fn slices(ms: &[f32], n: usize) -> Vec<f64> {
    let all: f64 = ms.iter().map(|&v| f64::from(v)).sum();
    if n == 0 || all <= 0.0 {
        return Vec::new();
    }
    let wide = all / n as f64;
    let mut frames = vec![0.0f64; n];
    let mut at = 0.0f64;
    for &v in ms.iter().filter(|v| **v > 0.0) {
        let (from, to) = (at, at + f64::from(v));
        let mut k = ((from / wide) as usize).min(n - 1);
        loop {
            let (a, b) = (k as f64 * wide, if k + 1 == n { all } else { (k + 1) as f64 * wide });
            frames[k] += (to.min(b) - from.max(a)).max(0.0) / f64::from(v);
            if to <= b || k + 1 == n {
                break;
            }
            k += 1;
        }
        at = to;
    }
    frames.into_iter().map(|f| f * 1e3 / wide).collect()
}

/// The graph: each spot's slices with the bar it starts at, a bar's gap between two spots.
fn graph(spots: &[(String, Vec<f32>)]) -> Vec<(usize, Vec<f64>)> {
    let ms: Vec<f64> = spots.iter().map(|s| s.1.iter().map(|&v| f64::from(v)).sum()).collect();
    let all: f64 = ms.iter().sum();
    if all <= 0.0 {
        return Vec::new();
    }
    let room = BARS.saturating_sub(spots.len() - 1) as f64;
    let (mut upto, mut out) = (0.0f64, Vec::new());
    for (k, s) in spots.iter().enumerate() {
        let from = (upto / all * room).round() as usize;
        upto += ms[k];
        let to = (upto / all * room).round() as usize;
        out.push((from + k, slices(&s.1, to - from)));
    }
    out
}

/// `text` ending at column `end`.
fn ends(end: u16, text: impl Into<String>, tone: Tone) -> Span {
    right(end, 0, text, tone)
}

/// A difference in frame rate: green or red from 3 % on, else dim (runs differ by that much).
fn change(now: f64, before: f64) -> (String, Tone) {
    let by = now - before;
    let tone = match by / before {
        r if r >= 0.03 => Tone::Now,
        r if r <= -0.03 => Tone::Rgb(rate_colour(0.0)),
        _ => Tone::Dim,
    };
    (format!("{by:+.1}"), tone)
}

/// The end screen.
pub fn panel(r: &Report) -> Panel {
    let lines = &r.lines;
    let mut title = vec![span(1, if stopped(lines) { "Benchmark stopped" } else { "Benchmark" }, Tone::Heading)];
    if let Some(p) = &r.plan {
        title.push(span(20, if p.world == "clean" { "Empty world" } else { "Living world" }, Tone::Value));
    }
    title.push(right(COLUMNS, 1, r.setup.clone(), Tone::Dim));
    let mut rows = vec![Row { band: Band::Title, spans: title }];

    if let Some((all, f)) = find(lines, "summary phase=all ").and_then(|l| Some((l, fps_of(l)?))) {
        let of = |k: &str| word(all, k).and_then(|v| v.parse::<f64>().ok()).unwrap_or(0.0);
        let mut head = vec![
            span(1, format!("{f:.1} fps"), Tone::Rgb(rate_colour(f))),
            span(20, format!("1% low {:.1}", of("low1_fps")), Tone::Text),
            span(34, format!("longest {:.0} ms", of("max_ms")), Tone::Text),
        ];
        if let Some(b) = &r.before {
            let (by, tone) = change(f, b.fps);
            head.push(right(COLUMNS, 1, format!("{by} fps"), tone));
        }
        rows.push(Row { band: Band::Head, spans: head });
    }

    let graph = graph(&r.spots);
    let rates: Vec<f64> = graph.iter().flat_map(|g| g.1.iter().copied()).collect();
    if !rates.is_empty() {
        let share = |from: f64, to: f64| 100.0 * rates.iter().filter(|&&f| f >= from && f < to).count() as f64 / rates.len() as f64;
        let mut key = vec![
            span(1, format!("under 30: {:.0}%", share(0.0, 30.0)), Tone::Rgb(rate_colour(0.0))),
            span(17, format!("30 to 60: {:.0}%", share(30.0, 60.0)), Tone::Rgb(rate_colour(30.0))),
            span(33, format!("60 and over: {:.0}%", share(60.0, f64::INFINITY)), Tone::Rgb(rate_colour(60.0))),
        ];
        let f = find(lines, "summary phase=all ").and_then(fps_of);
        if let Some((f, n)) = f.zip(r.shown.filter(|n| *n > 1.05)) {
            key.push(right(COLUMNS, 1, format!("{:.0} with FG", f * n), Tone::Text));
        }
        rows.push(row(key));
        let top = rates.iter().copied().fold(60.0, f64::max);
        let mut bars = vec![(0u8, Tone::Dim); BARS];
        for (from, spot) in &graph {
            for (k, &f) in spot.iter().enumerate().take(BARS - from) {
                bars[from + k] = ((f / top * 255.0) as u8, Tone::Rgb(rate_colour(f)));
            }
        }
        rows.push(Row { band: Band::Bars(bars), spans: Vec::new() });
    }

    let numbered = r.spots.len() > 1;
    if numbered && !graph.is_empty() {
        let mut line: Vec<Span> = Vec::new();
        for (k, (from, spot)) in graph.iter().enumerate() {
            let n = (k + 1).to_string();
            let column = ((from + spot.len() / 2) / 4) as u16;
            // (A spot cut short may have no room of its own.)
            if line.last().is_none_or(|s| s.column + (s.text.len() as u16) < column) && column + n.len() as u16 <= COLUMNS {
                line.push(span(column, n, Tone::Value));
            }
        }
        rows.push(row(line));
    }
    if numbered {
        let mut head = vec![ends(34, "fps", Tone::Dim), ends(42, "1% low", Tone::Dim), ends(51, "longest", Tone::Dim), ends(58, ">100ms", Tone::Dim)];
        if r.before.is_some() {
            head.push(ends(65, "change", Tone::Dim));
        }
        rows.push(row(head));
        for (k, (slug, _)) in r.spots.iter().enumerate() {
            let mut line = vec![span(1, (k + 1).to_string(), Tone::Value), span(4, spot_name(slug), Tone::Text)];
            let own = format!("summary spot={slug} ");
            if let Some((l, f)) = find(lines, &own).and_then(|l| Some((l, fps_of(l)?))) {
                let of = |k: &str| word(l, k).unwrap_or("-");
                line.push(ends(34, format!("{f:.1}"), Tone::Rgb(rate_colour(f))));
                line.push(ends(42, of("low1_fps"), Tone::Text));
                line.push(ends(51, format!("{} ms", of("max_ms").split('.').next().unwrap_or("-")), Tone::Text));
                line.push(ends(58, of("hitch100"), Tone::Text));
                if let Some((_, b)) = r.before.as_ref().and_then(|b| b.spots.iter().find(|s| s.0 == *slug)) {
                    let (by, tone) = change(f, *b);
                    line.push(ends(65, by, tone));
                }
            }
            rows.push(row(line));
        }
    }

    let mut phases = Vec::new();
    let mut at = 1u16;
    for l in lines.iter().filter_map(|l| l.strip_prefix("summary ")) {
        let Some((phase, f)) =
            word(l, "phase").filter(|p| !l.starts_with("pace=") && !matches!(*p, "all" | "travel")).and_then(|p| Some((p, fps_of(l)?)))
        else {
            continue;
        };
        let wide = phase.chars().count() as u16 + 1;
        phases.push(span(at, phase, Tone::Dim));
        let rate = format!("{f:.0}");
        let next = at + wide + rate.chars().count() as u16 + 2;
        phases.push(span(at + wide, rate, Tone::Text));
        at = next;
    }
    if !phases.is_empty() {
        rows.push(row(phases));
    }

    let (off, failed) = faults(lines);
    if off + failed > 0 {
        rows.push(row(vec![span(1, format!("{off} segments not as planned, {failed} checks failed: not comparable"), Tone::Fixed)]));
    } else if let Some(b) = &r.before {
        let with = if b.setup == r.setup { "the same settings".to_owned() } else { b.setup.clone() };
        rows.push(row(vec![span(1, format!("change: against the last run like this ({with})"), Tone::Dim)]));
    }
    rows.push(row(vec![match find(lines, "files ").and_then(|f| f.split_whitespace().next()) {
        Some(csv) => span(1, csv, Tone::Dim),
        None => span(1, "CSV not written", Tone::Fixed),
    }]));
    Panel { columns: COLUMNS, rows }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::benchhud::{self, SPOTS};

    const START: &str = "plan=x spots=downtown,suburbs-south phases=settle,look passes=1 flight_s=30 world=clean";

    fn report(slugs: &[&str]) -> Report {
        let mut lines = vec![format!("summary run plan=x segments={} as_planned=2 differs=0 cut=0 unknown=0 loading=0 checks_failed=0 ended=done 4 segments", slugs.len())];
        for (k, phase) in ["travel", "settle", "look", "route", "climb", "circle", "dash"].iter().enumerate() {
            lines.push(format!("summary phase={phase} segments=2 used=2 secs=10.0 frames=500 avg_ms={}.00 p99_ms=90.00 low1_fps=9.1", 8 + 6 * k));
        }
        lines.push("summary phase=all segments=4 used=4 secs=30.0 frames=900 avg_ms=25.00 p99_ms=62.31 max_ms=1253.58 low1_fps=13.7 hitch100=12".to_owned());
        for (k, s) in slugs.iter().enumerate() {
            lines.push(format!("summary spot={s} segments=2 used=2 secs=15.0 frames=400 avg_ms={}.00 p99_ms=50.00 max_ms=1120.40 low1_fps=118.2 hitch100=123", 8 + 12 * k));
        }
        lines.push("files E:\\larp\\Logs\\bench-12-segments.csv E:\\larp\\Logs\\bench-12-frames.csv".to_owned());
        Report {
            lines,
            plan: benchhud::plan(START),
            setup: "DLSS 50%, RT on".to_owned(),
            spots: slugs.iter().enumerate().map(|(k, s)| ((*s).to_owned(), vec![8.0 + 12.0 * k as f32; 600])).collect(),
            shown: Some(2.0),
            before: None,
        }
    }

    fn text(p: &Panel) -> Vec<String> {
        p.rows.iter().map(|r| r.spans.iter().map(|s| s.text.as_str()).collect::<Vec<_>>().join("|")).collect()
    }

    #[test]
    fn a_slice_counts_the_part_of_a_frame_in_it() {
        // 10 frames of 10 ms and one of 100 ms, in four slices of 50 ms.
        let mut ms = vec![10.0f32; 10];
        ms.push(100.0);
        let s = slices(&ms, 4);
        for (got, want) in s.iter().zip([100.0, 100.0, 10.0, 10.0]) {
            assert!((got - want).abs() < 1e-6, "{s:?}");
        }
        assert!(slices(&[], 4).is_empty() && slices(&ms, 0).is_empty());
        // The slices hold every frame, whatever their number.
        for n in [1, 3, 7, 264] {
            let frames: f64 = slices(&ms, n).iter().map(|f| f * 200.0 / n as f64 / 1e3).sum();
            assert!((frames - 11.0).abs() < 1e-6, "{n} slices hold {frames} frames");
        }
    }

    #[test]
    fn the_graph_has_a_gap_between_spots_and_stays_in_its_bars() {
        for n in 1..=10 {
            let slugs: Vec<&str> = SPOTS[..n].iter().map(|s| s.0).collect();
            let g = graph(&report(&slugs).spots);
            assert_eq!(g.len(), n);
            for w in g.windows(2) {
                assert_eq!(w[0].0 + w[0].1.len() + 1, w[1].0);
            }
            let last = g.last().unwrap();
            assert_eq!(last.0 + last.1.len(), BARS);
        }
        assert!(graph(&[]).is_empty());
    }

    #[test]
    fn the_end_screen_says_how_it_went() {
        let mut r = report(&["downtown", "suburbs-south"]);
        let t = text(&panel(&r));
        assert_eq!(t[0], "Benchmark|Empty world|DLSS 50%, RT on");
        assert_eq!(t[1], "40.0 fps|1% low 13.7|longest 1254 ms");
        // 600 frames at 8 ms (125 fps) and 600 at 20 ms (50 fps): 4.8 s of 16.8 over 60.
        assert_eq!(t[2], "under 30: 0%|30 to 60: 71%|60 and over: 29%|80 with FG");
        assert_eq!(t[4], "1|2");
        assert_eq!(t[5], "fps|1% low|longest|>100ms");
        assert_eq!(t[6], "1|Downtown (south)|125.0|118.2|1120 ms|123");
        assert_eq!(t[8], "settle|71|look|50|route|38|climb|31|circle|26|dash|23");
        assert_eq!(t[9], "E:\\larp\\Logs\\bench-12-segments.csv");
        assert_eq!(t.len(), 10);
        // With a run before it: the change, and what it ran with where that differs.
        r.before = Some(Past { key: String::new(), setup: "DLSS 67%, RT on".into(), fps: 36.0, spots: vec![("downtown".into(), 126.0), ("suburbs-south".into(), 60.0)] });
        let p = panel(&r);
        let t = text(&p);
        assert_eq!(t[1], "40.0 fps|1% low 13.7|longest 1254 ms|+4.0 fps");
        assert_eq!((t[6].as_str(), t[7].as_str()), ("1|Downtown (south)|125.0|118.2|1120 ms|123|-1.0", "2|Suburbs South|50.0|118.2|1120 ms|123|-10.0"));
        assert_eq!(p.rows[6].spans[6].tone, Tone::Dim, "under 3 %");
        assert_eq!(t[9], "change: against the last run like this (DLSS 67%, RT on)");
        // Not as planned: said, not kept.
        r.lines[0] = r.lines[0].replace("differs=0", "differs=1");
        assert!(text(&panel(&r)).contains(&"1 segments not as planned, 0 checks failed: not comparable".to_owned()));
        assert_eq!(Past::of(&r), None);
    }

    #[test]
    fn one_spot_and_a_stopped_run_show_what_there_is() {
        let t = text(&panel(&report(&["beach"])));
        assert!(!t.iter().any(|l| l.contains(">100ms")), "no table for one spot: {t:?}");
        let r = Report { lines: vec!["summary run plan=x segments=0 as_planned=0 differs=0 cut=0 checks_failed=0 ended=aborted by the user".to_owned()], ..Report::default() };
        assert_eq!(text(&panel(&r)), ["Benchmark stopped|", "CSV not written"]);
        assert_eq!(Past::of(&r), None);
    }

    /// Ten spots with the widest figures: nothing runs past an edge or into the next, and the panel
    /// fits a 720-row output at its full size.
    #[test]
    fn ten_spots_fit() {
        let slugs = SPOTS.map(|s| s.0);
        let mut r = report(&slugs);
        r.before = Some(Past { key: String::new(), setup: "the title's own, RT off".into(), fps: 160.0, spots: slugs.iter().map(|s| ((*s).to_owned(), 300.0)).collect() });
        r.setup = "the title's own, RT off".into();
        let p = panel(&r);
        benchhud::fits(&p);
        assert!(crate::overlay::fits_whole(&p, 1280, 720));
        crate::overlay::keep_picture("bench-end", &p);
        assert_eq!(text(&p)[4], "1|2|3|4|5|6|7|8|9|10");
    }

    #[test]
    fn the_last_run_like_it_is_found() {
        let dir = std::env::current_exe().unwrap().with_file_name(format!("benchend-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut first = report(&["downtown", "suburbs-south"]);
        compare_and_keep(&mut first, &dir).unwrap();
        assert_eq!(first.before, None);
        // Another world is not compared.
        let mut other = report(&["downtown", "suburbs-south"]);
        other.plan = benchhud::plan(&START.replace("world=clean", "world=real"));
        compare_and_keep(&mut other, &dir).unwrap();
        assert_eq!(other.before, None);
        let mut second = report(&["downtown", "suburbs-south"]);
        compare_and_keep(&mut second, &dir).unwrap();
        assert_eq!(second.before, Past::of(&first));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
