//! C3MENU3: the benchmark's page in the F10 menu's Addons tab: run or stop, which places and parts of the flight, how
//! often, the world, the hour and the weather, and the last run's figures.
//!
//! What is picked here becomes the plan's text ([`crate::bench::parse_in`]) and the variables the flight reads when it
//! takes it, by `larp_hle::bench::ask`.

use std::sync::{Mutex, MutexGuard, PoisonError};

use larp_addon::{About, Control, Icon, Press, Row, Tone};
use larp_hle::bench::{self as host, LastRun, Stands};

use crate::bench::{PHASES, Phase, Plan, World, parse_clock, parse_in, parse_world};
use crate::game::WEATHERS;
use crate::spots::SPOTS;

/// How often the whole plan is flown.
const PASSES: [u32; 5] = [1, 2, 3, 4, 6];
/// The hour goes in steps of this many minutes.
const STEP_MIN: u32 = 30;
const DAY_MIN: u32 = 24 * 60;

/// What the page has set.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Pick {
    /// Every place, and the world's own parts of the flight.
    all: bool,
    spots: [bool; SPOTS.len()],
    phases: [bool; PHASES.len()],
    /// Which of [`PASSES`].
    passes: usize,
    /// The world without people and traffic (`VICTORY_BENCH_WORLD=clean`).
    clean: bool,
    /// Minutes since midnight.
    clock: u32,
    /// A name of [`WEATHERS`], or a hash given at launch.
    weather: String,
}

/// The parts `world` flies when none is named.
fn usual(clean: bool) -> [bool; PHASES.len()] {
    let world = if clean { World::Clean } else { World::Real };
    PHASES.map(|p| world.default_phases().contains(&p))
}

impl Pick {
    /// The page as it opens first: everything, with the world, the hour and the weather given at launch.
    fn new(var: impl Fn(&str) -> Option<String>) -> Pick {
        let clean = parse_world(var("VICTORY_BENCH_WORLD").as_deref()) == World::Clean;
        let (hour, minute) = parse_clock(var("VICTORY_BENCH_CLOCK").as_deref());
        Pick {
            all: true,
            spots: [false; SPOTS.len()],
            phases: usual(clean),
            passes: 0,
            clean,
            clock: hour * 60 + minute,
            weather: var("VICTORY_BENCH_WEATHER").unwrap_or_else(|| "clear".into()),
        }
    }

    fn world(&self) -> World {
        if self.clean { World::Clean } else { World::Real }
    }

    fn clock_text(&self) -> String {
        format!("{:02}:{:02}", self.clock / 60, self.clock % 60)
    }

    /// The plan's text: `all`, or the places, `/` the parts; `*` how often.
    fn plan(&self) -> Result<String, &'static str> {
        let mut plan = if self.all {
            "all".to_owned()
        } else {
            let of = |names: Vec<&'static str>, why| if names.is_empty() { Err(why) } else { Ok(names.join(",")) };
            let spots = SPOTS.iter().zip(self.spots).filter(|s| s.1).map(|s| s.0.slug).collect();
            let phases = PHASES.iter().zip(self.phases).filter(|p| p.1).map(|p| p.0.name()).collect();
            format!("{}/{}", of(spots, "Pick a place first, or all of it.")?, of(phases, "Pick a part of the flight first, or all of it.")?)
        };
        match PASSES[self.passes] {
            1 => {}
            n => plan.push_str(&format!("*{n}")),
        }
        Ok(plan)
    }

    /// The same as the flight reads it.
    fn flight(&self) -> Option<Plan> {
        parse_in(&self.plan().ok()?, self.world()).ok()
    }

    /// `press` on a row of the page but Run.
    fn change(&mut self, line: Line, press: Press) {
        let flip = matches!(press, Press::Do | Press::Less | Press::More);
        let step = |at: usize, count: usize| match press {
            Press::Do | Press::More => Some((at + 1) % count),
            Press::Less => Some((at + count - 1) % count),
            Press::Pick(i) => (i < count).then_some(i),
            Press::To(_) => None,
        };
        match line {
            Line::All if flip => {
                self.all = !self.all;
                if self.all {
                    self.phases = usual(self.clean);
                }
            }
            // (Picked out of all of it: that place alone, or every place with that part changed.)
            Line::Spot(k) if flip => {
                if std::mem::take(&mut self.all) {
                    self.spots = [false; SPOTS.len()];
                }
                self.spots[k] ^= true;
            }
            Line::Phase(k) if flip => {
                if std::mem::take(&mut self.all) {
                    self.spots = [true; SPOTS.len()];
                }
                self.phases[k] ^= true;
            }
            Line::Passes => self.passes = step(self.passes, PASSES.len()).unwrap_or(self.passes),
            Line::World if flip => {
                self.clean = !self.clean;
                if self.all {
                    self.phases = usual(self.clean);
                }
            }
            Line::Clock => {
                let steps = (DAY_MIN / STEP_MIN) as usize;
                let to = match press {
                    Press::To(share) => Some((share.clamp(0.0, 1.0) * (steps - 1) as f32).round() as usize),
                    _ => step((self.clock / STEP_MIN) as usize, steps),
                };
                self.clock = to.map_or(self.clock, |to| to as u32 * STEP_MIN);
            }
            Line::Weather => {
                if let Some(to) = step(weather_at(&self.weather).unwrap_or(1), WEATHERS.len()) {
                    WEATHERS[to].0.clone_into(&mut self.weather);
                }
            }
            _ => {}
        }
    }
}

fn weather_at(name: &str) -> Option<usize> {
    WEATHERS.iter().position(|w| w.0.eq_ignore_ascii_case(name.trim()))
}

/// `dark_overcast` as a player reads it.
fn words(name: &str) -> String {
    let mut text = name.trim().replace('_', " ");
    if let Some(first) = text.get_mut(..1) {
        first.make_ascii_uppercase();
    }
    text
}

/// A row of the page; what stands under them is only told.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Line {
    Run,
    All,
    Spot(usize),
    Phase(usize),
    Passes,
    World,
    Clock,
    Weather,
}

fn lines() -> impl Iterator<Item = Line> {
    [Line::Run, Line::All]
        .into_iter()
        .chain((0..SPOTS.len()).map(Line::Spot))
        .chain((0..PHASES.len()).map(Line::Phase))
        .chain([Line::Passes, Line::World, Line::Clock, Line::Weather])
}

fn pick() -> MutexGuard<'static, Option<Pick>> {
    static PICK: Mutex<Option<Pick>> = Mutex::new(None);
    let mut pick = PICK.lock().unwrap_or_else(PoisonError::into_inner);
    pick.get_or_insert_with(|| Pick::new(crate::env));
    pick
}

/// What a part of the flight is, for the player.
fn phase_text(p: Phase) -> (&'static str, &'static str) {
    match p {
        Phase::Settle => ("Settle", "Stands still behind the player for 5 s: the place is still loading in."),
        Phase::Look => ("Look around", "Turns once around at head height, 10 s."),
        Phase::Route => ("Along the street", "Flies the street at a car's speed, 25 s at most: what driving there costs."),
        Phase::Climb => ("Climb", "Rises from the street to over the roofs, 12 s."),
        Phase::Circle => ("Circle", "Circles over the place, looking down at it, 28 s."),
        Phase::Dash => ("Dash", "Flies straight out over the map at 250 km/h for 10 s: how fast the world comes in."),
    }
}

/// Seconds as a player reads them.
fn span(secs: f32) -> String {
    let s = secs.round() as u32;
    if s < 60 { format!("{s} s") } else { format!("{} min {:02} s", s / 60, s % 60) }
}

fn said(section: Option<&str>, label: &str, sub: &str, control: Control, text: impl Into<String>) -> (Row, About) {
    let row = Row { section: section.map(Into::into), label: label.into(), sub: sub.into(), control, ..Row::default() };
    (row, About { title: label.into(), text: text.into(), ..About::default() })
}

pub fn rows() -> Vec<(Row, About)> {
    rows_of(&pick().clone().unwrap_or_else(|| Pick::new(|_| None)), &host::stands(), host::last_run().as_ref())
}

fn rows_of(p: &Pick, stands: &Stands, last: Option<&LastRun>) -> Vec<(Row, About)> {
    let idle = *stands == Stands::Ready;
    let mut rows: Vec<_> = lines()
        .map(|line| {
            let mut row = row_of(p, line, stands);
            row.0.off |= !idle && line != Line::Run;
            row
        })
        .collect();
    let Some(r) = last else { return rows };
    let of = |v: &Option<String>, unit: &str| v.as_ref().map(|v| format!("{v} {unit}"));
    if let Some(ms) = r.avg_ms {
        let text = format!("{ms:.1} ms, {:.1} fps", 1000.0 / ms);
        let mut row = said(
            Some("The last run"),
            "A frame on average",
            &format!("Run {} of this session", r.number),
            Control::Text(text, Tone::Plain),
            "Over every frame of the flight, without the travel between places.",
        );
        for (what, value) in [("99 % of frames within", of(&r.p99_ms, "ms")), ("Slowest 1 %", of(&r.low1_fps, "fps")), ("Parts flown", r.segments.clone())] {
            row.1.facts.extend(value.map(|v| (what.to_owned(), v, Tone::Plain)));
        }
        rows.push(row);
    }
    let name = r.csv.as_ref().map(|c| c.rsplit(['\\', '/']).next().unwrap_or(c).to_owned());
    let control = name.map_or_else(|| Control::Text("Not written".into(), Tone::Bad), |n| Control::Text(n, Tone::Dim));
    rows.push(said(
        r.avg_ms.is_none().then_some("The last run"),
        "Its table",
        "",
        control,
        match &r.csv {
            Some(csv) => format!("One line for each part of the flight, and beside it a table of every frame: {csv}"),
            None => "The run's files could not be written; the log says why.".into(),
        },
    ));
    rows
}

fn row_of(p: &Pick, line: Line, stands: &Stands) -> (Row, About) {
    match line {
        Line::Run => run_row(p, stands),
        Line::All => said(
            Some("What it flies"),
            "All of it",
            "Every place, each with the world's usual parts",
            Control::Switch(p.all),
            "Every place. In the game's own world the parts at street level; in the empty one the parts from above too. Pick single \
             places or parts below for a shorter run.",
        ),
        Line::Spot(k) => {
            let s = &SPOTS[k];
            let secs: f32 = PHASES.iter().zip(p.phases).filter(|x| x.1).map(|x| x.0.secs(s)).sum();
            let mut row = said(
                (k == 0).then_some("Places"),
                s.name,
                "",
                Control::Switch(p.all || p.spots[k]),
                "A fixed spot of the map with its own street to fly along: the same in every run.",
            );
            row.1.facts = vec![("Kind of place".into(), s.kind.into(), Tone::Plain), ("In flight there".into(), span(secs), Tone::Plain)];
            row
        }
        Line::Phase(k) => {
            let (name, text) = phase_text(PHASES[k]);
            said((k == 0).then_some("At each place"), name, "", Control::Switch(p.phases[k]), text)
        }
        Line::Passes => said(
            Some("The run"),
            "How often",
            "",
            Control::Choice {
                text: if p.passes == 0 { "Once".into() } else { format!("{} times", PASSES[p.passes]) },
                at: p.passes,
                count: PASSES.len(),
            },
            "Flies the whole plan this often in one run. More than one shows how far two like runs differ.",
        ),
        Line::World => said(
            None,
            "Empty world",
            "No people, traffic or parked cars",
            Control::Switch(p.clean),
            "On: the world is empty and so the same in every run, for comparing two runs. Off: the game's own people and traffic, as in \
             play, a little different every time.",
        ),
        Line::Clock => said(
            None,
            "Time of day",
            "",
            Control::Slider { text: p.clock_text(), share: p.clock as f32 / (DAY_MIN - STEP_MIN) as f32 },
            "The hour the world is held at for the whole run. Runs are compared at the same one; 13:00 is the usual.",
        ),
        Line::Weather => said(
            None,
            "Weather",
            "",
            Control::Choice { text: words(&p.weather), at: weather_at(&p.weather).unwrap_or(0), count: WEATHERS.len() },
            "The weather held for the whole run. Clear is the usual.",
        ),
    }
}

/// The first row: what a run would be, or how the one that flies stands.
fn run_row(p: &Pick, stands: &Stands) -> (Row, About) {
    let flight = p.flight();
    let (label, sub, word) = match stands {
        Stands::Waiting(what) => ("The benchmark starts", what.clone(), "Stop"),
        Stands::Flying(at) => ("The benchmark flies", at.clone(), "Stop"),
        Stands::Writing => ("The benchmark", "The run has ended; its files are being written".into(), "Run"),
        Stands::SetupFirst => ("Run the benchmark", "First finish the game's own setup and start playing".into(), "Run"),
        Stands::Absent => ("Run the benchmark", "Not in this run".into(), "Run"),
        Stands::Ready => {
            let what = match (&flight, p.plan()) {
                (Some(f), _) => {
                    let n = f.spots.len();
                    format!("{n} {}, {} in flight", if n == 1 { "place" } else { "places" }, span(f.flight_secs()))
                }
                (None, Err(why)) => why.into(),
                (None, Ok(_)) => String::new(),
            };
            ("Run the benchmark", what, "Run")
        }
    };
    let mut row = said(
        None,
        label,
        &sub,
        Control::Button(word.into()),
        "Starts the game if you are at its menu, waits until nothing is being prepared, and flies. The game ignores your mouse and keys \
         meanwhile and lets the mouse go; Esc in its window stops it. Keep the window in front: behind others it is shown at a lower \
         rate, and the figures do not count.",
    );
    row.0.icon = Some(if word == "Stop" { Icon::Cross } else { Icon::Play });
    row.0.off = matches!(stands, Stands::Writing | Stands::SetupFirst | Stands::Absent) || (word == "Run" && flight.is_none());
    if let Some(f) = flight {
        row.1.facts = vec![
            ("Places".into(), f.spots.len().to_string(), Tone::Plain),
            ("Parts at each".into(), f.phases.len().to_string(), Tone::Plain),
            ("Passes".into(), f.passes.to_string(), Tone::Plain),
            ("In flight".into(), span(f.flight_secs()), Tone::Plain),
            ("Held".into(), format!("{}, {}", p.clock_text(), words(&p.weather).to_lowercase()), Tone::Plain),
        ];
    }
    if *stands == Stands::SetupFirst {
        row.1.warning = Some(
            "At its first start the game shows its agreements and settings. A benchmark started now would hold your input and stop \
             there: go through them and play until you control your character."
                .into(),
        );
    }
    row
}

pub fn press(row: usize, press: Press) -> Option<String> {
    let line = lines().nth(row)?;
    let stands = host::stands();
    let mut slot = pick();
    let p = slot.as_mut()?;
    if line != Line::Run {
        if stands != Stands::Ready {
            return Some(match stands {
                Stands::Absent => "The benchmark is not in this run.".into(),
                Stands::SetupFirst => "First finish the game's own setup and start playing.".into(),
                _ => "Once this run is over.".into(),
            });
        }
        p.change(line, press);
        return None;
    }
    if press != Press::Do {
        return None;
    }
    if matches!(stands, Stands::Waiting(_) | Stands::Flying(_)) {
        host::stop();
        return Some("Stopping the flight.".into());
    }
    let asked = p.plan().map_err(str::to_owned).and_then(|plan| host::ask(&plan, p.world().name(), &p.weather, &p.clock_text()));
    match asked {
        Ok(()) => {
            larp_addon::close_menu();
            None
        }
        Err(why) => Some(why),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(line: Line) -> usize {
        lines().position(|l| l == line).unwrap()
    }

    /// Whatever is picked, the plan's text is one the flight reads, and it reads the same.
    #[test]
    fn what_is_picked_is_what_flies() {
        let mut p = Pick::new(|_| None);
        assert_eq!(p.plan(), Ok("all".into()));
        assert_eq!(p.flight().unwrap(), parse_in("all", World::Real).unwrap());
        // A place picked out of all: that one alone.
        p.change(Line::Spot(0), Press::Do);
        p.change(Line::Spot(4), Press::Do);
        assert_eq!(p.plan(), Ok("downtown,suburbs-south/settle,look,route".into()));
        p.change(Line::Phase(1), Press::Do);
        p.change(Line::Passes, Press::More);
        assert_eq!(p.plan(), Ok("downtown,suburbs-south/settle,route*2".into()));
        let f = p.flight().unwrap();
        assert_eq!((f.spots, f.phases, f.passes), (vec![0, 4], vec![Phase::Settle, Phase::Route], 2));
        p.change(Line::World, Press::Do);
        assert_eq!((p.world(), p.plan()), (World::Clean, Ok("downtown,suburbs-south/settle,route*2".into())));
        // All again, in the empty world: every part.
        p.change(Line::All, Press::Do);
        assert_eq!((p.plan(), p.flight().unwrap().phases), (Ok("all*2".into()), PHASES.to_vec()));
        // A part taken out of all: every place without it.
        p.change(Line::Phase(5), Press::Do);
        let f = p.flight().unwrap();
        assert_eq!((f.spots.len(), f.phases.len()), (SPOTS.len(), PHASES.len() - 1));
        for k in 0..PHASES.len() - 1 {
            p.change(Line::Phase(k), Press::Do);
        }
        assert!(p.plan().is_err_and(|e| e.contains("part")) && p.flight().is_none());
        p.change(Line::Passes, Press::Less);
        assert_eq!(p.passes, 0);
    }

    #[test]
    fn the_hour_and_the_weather_go_round_and_are_the_flights() {
        let given = |name: &str| match name {
            "VICTORY_BENCH_CLOCK" => Some("17:45".to_owned()),
            "VICTORY_BENCH_WEATHER" => Some("Rain".to_owned()),
            "VICTORY_BENCH_WORLD" => Some("clean".to_owned()),
            _ => None,
        };
        let mut p = Pick::new(given);
        assert_eq!((p.clock_text(), p.clean, p.phases), ("17:45".into(), true, [true; PHASES.len()]));
        p.change(Line::Clock, Press::More);
        assert_eq!(p.clock_text(), "18:00");
        p.change(Line::Clock, Press::To(1.0));
        assert_eq!(p.clock_text(), "23:30");
        p.change(Line::Clock, Press::Do);
        assert_eq!(p.clock_text(), "00:00");
        assert_eq!(parse_clock(Some(&p.clock_text())), (0, 0));
        p.change(Line::Weather, Press::More);
        assert_eq!(p.weather, "thunder");
        p.change(Line::Weather, Press::Pick(6));
        assert_eq!((p.weather.as_str(), words(&p.weather)), ("dark_overcast", "Dark overcast".into()));
        assert!(WEATHERS.iter().all(|w| crate::game::parse_weather(w.0) == Some(w.1)));
    }

    #[test]
    fn the_page_says_how_it_stands() {
        let p = Pick::new(|_| None);
        let ready = rows_of(&p, &Stands::Ready, None);
        assert_eq!(ready.len(), lines().count());
        assert!(ready.iter().all(|(r, a)| !r.label.is_empty() && !a.text.is_empty() && !r.off));
        assert_eq!(ready[0].0.control, Control::Button("Run".into()));
        assert!(ready[0].0.sub.starts_with("10 places, "), "{}", ready[0].0.sub);
        assert_eq!(ready[at(Line::Spot(0))].0.section.as_deref(), Some("Places"));
        // Flying: Stop alone can be pressed.
        let flies = rows_of(&p, &Stands::Flying("Downtown, 2 of 30".into()), None);
        assert_eq!((flies[0].0.control.clone(), flies[0].0.sub.as_str()), (Control::Button("Stop".into()), "Downtown, 2 of 30"));
        assert!(!flies[0].0.off && flies[1..].iter().all(|(r, _)| r.off));
        let first = rows_of(&p, &Stands::SetupFirst, None);
        assert!(first[0].0.off && first[0].1.warning.is_some());
        // The last run's figures stand under the page, and only those that are known.
        let last = LastRun { number: 2, avg_ms: Some(40.0), csv: Some("E:\\d\\bench-1-segments.csv".into()), ..LastRun::default() };
        let after = rows_of(&p, &Stands::Ready, Some(&last));
        assert_eq!(after.len(), ready.len() + 2);
        let (row, about) = &after[ready.len()];
        assert_eq!((&row.control, about.facts.len()), (&Control::Text("40.0 ms, 25.0 fps".into(), Tone::Plain), 0));
        assert_eq!(after[ready.len() + 1].0.control, Control::Text("bench-1-segments.csv".into(), Tone::Dim));
    }

    #[test]
    fn nothing_is_run_where_it_is_not() {
        assert_eq!(host::stands(), Stands::Absent);
        assert!(press(0, Press::Do).is_some_and(|t| t.contains("not in this run")));
        assert!(press(at(Line::World), Press::Do).is_some_and(|t| t.contains("not in this run")));
        assert_eq!(press(999, Press::Do), None);
        assert!(!larp_addon::take_close());
    }
}
