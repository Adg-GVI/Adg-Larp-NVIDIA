//! C3LIVE: the monitors of a dev build (docs/topics/live.md "The monitors"): what is measured in every picture of the feed
//! beside its light, change and flicker, and the events: a figure that leaves what it was, with the pictures round it. Each
//! monitor is switched on and off while the game runs. Not in a release or play build.
//!
//! Lengths are of the feed's picture (640 wide unless set otherwise). A tile is 16 pixels a side, a cell 4.

use std::collections::VecDeque;
use std::fmt::Write;
use std::sync::Arc;

use larp_gpu::livefeed::Frame;

use crate::page::{Field, WORDS};
use crate::watch::{Measure, Row};

const TILE: usize = 16;
const CELL: usize = 4;
/// Pictures a figure's usual value is taken from, and how many there have to be.
const BEFORE: usize = 90;
const ENOUGH: usize = 12;
/// Events kept, and the last ones of them that keep their pictures; pictures before and after the one it was seen in.
const EVENTS: usize = 2_000;
const WITH_PICTURES: usize = 48;
const LEAD: usize = 3;
const TRAIL: usize = 2;
/// An event of the same kind within this time is the same one, going on.
const SAME_US: u64 = 1_500_000;

macro_rules! values {
    ($($id:ident $name:literal,)*) => {
        #[repr(usize)]
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub enum V { $($id),* }
        /// The names of what is measured, in the rows' order.
        pub const NAMES: &[&str] = &[$($name),*];
    };
}

values! {
    // The light a 20th, half and 19 of 20 of the picture are below, and the mean of the 8x8 blocks' spread of light.
    L5 "l5",
    L50 "l50",
    L95 "l95",
    Contrast "contrast",
    // The mean of |4 x a pixel - its four neighbours|: how sharp it is.
    Detail "detail",
    // Fine unrest in the smooth darker blocks, percent of their light.
    Grain "grain",
    // Pixels far lighter than what is round them, of 10,000; and those of them that were not there a picture before.
    Specks "specks",
    Sparks "sparks",
    // The share of the picture with a colour nothing round it has.
    Colour "colour",
    // The largest dark and the largest white area that hang together, percent.
    DarkArea "dark_area",
    WhiteArea "white_area",
    // Tiles far darker or lighter than all eight round them.
    Blocks "blocks",
    // Tiles that were something else for one picture; tiles that changed at once and stayed so while nothing moved.
    Flash "flash",
    Pop "pop",
    // Pictures in a row that are the same to the last bit.
    Same "same",
    // Pictures in a row the camera has stood still.
    Still "cam_still",
}

pub const COUNT: usize = NAMES.len();
pub type Values = [f32; COUNT];

/// Which monitor measures a value ([`Monitors::on`]).
const GROUPS: &[(&str, &[V])] = &[
    ("tone", &[V::L5, V::L50, V::L95, V::Contrast]),
    ("detail", &[V::Detail]),
    ("grain", &[V::Grain]),
    ("specks", &[V::Specks, V::Sparks]),
    ("colour", &[V::Colour]),
    ("areas", &[V::DarkArea, V::WhiteArea]),
    ("blocks", &[V::Blocks]),
    ("steps", &[V::Flash, V::Pop]),
    ("frozen", &[V::Same]),
];

/// What makes an event: `value` at `floor` or over, and at `times` its usual value and `plus` or over, `run` pictures long.
#[derive(Clone, Copy, Debug)]
struct Rule {
    kind: &'static str,
    of: Of,
    floor: f32,
    times: f32,
    plus: f32,
    run: u32,
    /// Only while the camera stands still.
    still: bool,
    /// The usual value is not asked for: the figure alone says it.
    alone: bool,
    on: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Of {
    Value(V),
    Broken,
    Flicker,
    /// How far the middle light jumped from the picture before.
    Jump,
    /// How far the sharpness is below the usual one, percent.
    Dull,
    /// Milliseconds of a present, and how far its draws are below the usual ones, percent: told at the present.
    Ms,
    Fewer,
}

const fn rule(kind: &'static str, of: Of, floor: f32, times: f32, plus: f32, run: u32) -> Rule {
    Rule { kind, of, floor, times, plus, run, still: false, alone: false, on: true }
}

const RULES: &[Rule] = &[
    Rule { alone: true, ..rule("broken", Of::Broken, 1.0, 0.0, 0.0, 1) },
    rule("dark", Of::Value(V::DarkArea), 2.0, 1.5, 2.0, 1),
    rule("white", Of::Value(V::WhiteArea), 2.0, 1.5, 2.0, 1),
    // (One alone counts where the camera stands still; past a moving one a trunk or a box fills a tile now and then, c3live12.)
    Rule { still: true, ..rule("blocks", Of::Value(V::Blocks), 1.0, 1.0, 1.0, 1) },
    rule("blocks", Of::Value(V::Blocks), 3.0, 1.0, 2.0, 1),
    rule("colour", Of::Value(V::Colour), 0.12, 1.5, 0.12, 1),
    rule("specks", Of::Value(V::Specks), 3.0, 2.0, 3.0, 2),
    rule("sparks", Of::Value(V::Sparks), 3.0, 3.0, 3.0, 1),
    rule("grain", Of::Value(V::Grain), 3.0, 1.6, 1.5, 4),
    Rule { alone: true, ..rule("flash", Of::Value(V::Flash), 2.0, 0.0, 0.0, 1) },
    Rule { alone: true, still: true, ..rule("pop", Of::Value(V::Pop), 2.0, 0.0, 0.0, 1) },
    Rule { still: true, alone: true, ..rule("flicker", Of::Flicker, 12.0, 0.0, 0.0, 8) },
    rule("light", Of::Jump, 6.0, 5.0, 2.0, 1),
    Rule { alone: true, ..rule("blur", Of::Dull, 40.0, 0.0, 0.0, 3) },
    Rule { alone: true, ..rule("frozen", Of::Value(V::Same), 3.0, 0.0, 0.0, 1) },
    rule("hitch", Of::Ms, 45.0, 2.2, 15.0, 1),
    Rule { alone: true, ..rule("draws", Of::Fewer, 35.0, 0.0, 0.0, 1) },
];

/// Something seen.
#[derive(Clone, Debug)]
pub struct Event {
    pub id: u64,
    pub kind: &'static str,
    /// The present it was seen in, and the last one it went on in; how many pictures; the largest value.
    pub number: u64,
    pub at_us: u64,
    pub until_us: u64,
    pub count: u32,
    pub value: f32,
    pub usual: f32,
    /// Where: left, top, right, bottom, 0 to 1.
    pub part: [f32; 4],
    pub still: bool,
    /// Pipelines being made then: draws may have been missing.
    pub making: u64,
    /// The pictures before, of it (at [`Event::at`]) and after.
    pub pictures: Vec<Arc<Frame>>,
    pub at: usize,
}

/// The last pictures' figures of one rule, for its usual value, and how long it has held.
#[derive(Clone, Default)]
struct Past {
    values: VecDeque<f32>,
    run: u32,
}

impl Past {
    fn usual(&self) -> Option<f32> {
        if self.values.len() < ENOUGH {
            return None;
        }
        let mut v: Vec<f32> = self.values.iter().copied().collect();
        let mid = v.len() / 2;
        Some(*v.select_nth_unstable_by(mid, f32::total_cmp).1)
    }

    fn add(&mut self, value: f32) {
        if self.values.len() >= BEFORE {
            self.values.pop_front();
        }
        self.values.push_back(value);
    }
}

/// A picture of the last few, by its light.
struct Old {
    light: Vec<u8>,
}

#[derive(Clone, Copy, Default)]
struct Place {
    value: f32,
    part: [f32; 4],
}

pub struct Monitors {
    /// By [`GROUPS`]: which are measured.
    groups: Vec<bool>,
    rules: Vec<Rule>,
    past: Vec<Past>,
    size: [usize; 2],
    olds: VecDeque<Old>,
    /// Each tile's usual change from picture to picture.
    unrest: Vec<f32>,
    same: u32,
    still: u32,
    camera: Option<[f32; 6]>,
    drawn: Option<(u64, u64)>,
    /// Presents still left out of the hitch and draw rules after a cut of the camera.
    quiet: u32,
    /// Parts of the picture nothing is measured in, 0 to 1.
    masks: Vec<[f32; 4]>,
    pub events: VecDeque<Event>,
    next: u64,
    /// Microseconds the last picture took to measure.
    pub took_us: u32,
}

impl Default for Monitors {
    fn default() -> Monitors {
        Monitors {
            groups: vec![true; GROUPS.len()],
            rules: RULES.to_vec(),
            past: vec![Past::default(); RULES.len()],
            size: [0; 2],
            olds: VecDeque::new(),
            unrest: Vec::new(),
            same: 0,
            still: 0,
            camera: None,
            drawn: None,
            quiet: 0,
            masks: Vec::new(),
            events: VecDeque::new(),
            next: 1,
            took_us: 0,
        }
    }
}

fn camera_of(state: &[u32; WORDS]) -> [f32; 6] {
    [Field::CamX, Field::CamY, Field::CamZ, Field::CamYaw, Field::CamPitch, Field::CamFov].map(|f| f32::from_bits(state[f as usize]))
}

/// How far a camera went: metres, degrees.
fn moved(a: &[f32; 6], b: &[f32; 6]) -> (f32, f32) {
    let far = (0..3).map(|i| (a[i] - b[i]).powi(2)).sum::<f32>().sqrt();
    let turn = |a: f32, b: f32| {
        let d = (a - b).rem_euclid(360.0);
        d.min(360.0 - d)
    };
    (far, turn(a[3], b[3]).max(turn(a[4], b[4])).max((a[5] - b[5]).abs()))
}

impl Monitors {
    fn on(&self, v: V) -> bool {
        GROUPS.iter().zip(&self.groups).any(|((_, of), on)| *on && of.contains(&v))
    }

    /// `all off`, `grain off`, `flicker floor=20 run=4`, `mask 0 0.7 0.2 1`, `mask off`, `forget`; then how all stands.
    pub fn set(&mut self, text: &str) -> Result<String, String> {
        for one in text.split(';').map(str::trim).filter(|t| !t.is_empty()) {
            let mut words = one.split_whitespace();
            let name = words.next().unwrap_or_default();
            if name == "forget" {
                self.events.clear();
                self.cut();
                continue;
            }
            if name == "mask" {
                let rest: Vec<&str> = words.collect();
                if rest == ["off"] {
                    self.masks.clear();
                } else {
                    let part: Vec<f32> = rest.iter().filter_map(|w| w.parse().ok()).collect();
                    let part = <[f32; 4]>::try_from(part).map_err(|_| "mask <left> <top> <right> <bottom> (0 to 1), or mask off")?;
                    self.masks.push(part);
                }
                self.cut();
                continue;
            }
            let of: Vec<usize> = (0..self.rules.len()).filter(|&i| name == "all" || self.rules[i].kind == name).collect();
            let measured: Vec<usize> = (0..GROUPS.len()).filter(|&i| name == "all" || GROUPS[i].0 == name).collect();
            if of.is_empty() && measured.is_empty() {
                let known: Vec<&str> = GROUPS.iter().map(|g| g.0).chain(self.rules.iter().map(|r| r.kind)).collect();
                return Err(format!("no monitor {name}; there are {}", known.join(" ")));
            }
            for word in words {
                match word.split_once('=') {
                    None if word == "on" || word == "off" => {
                        of.iter().for_each(|&i| self.rules[i].on = word == "on");
                        measured.iter().for_each(|&i| self.groups[i] = word == "on");
                    }
                    Some((what, value)) => {
                        let value: f32 = value.parse().map_err(|_| format!("{word}: not a number"))?;
                        for &i in &of {
                            let r = &mut self.rules[i];
                            match what {
                                "floor" => r.floor = value,
                                "times" => r.times = value,
                                "plus" => r.plus = value,
                                "run" => r.run = value.max(1.0) as u32,
                                _ => return Err(format!("{what}: floor, times, plus or run")),
                            }
                        }
                    }
                    None => return Err(format!("{word}: on, off, floor=, times=, plus= or run=")),
                }
            }
        }
        let mut out = String::from("measured:");
        for ((name, _), on) in GROUPS.iter().zip(&self.groups) {
            let _ = write!(out, " {name}={}", if *on { "on" } else { "off" });
        }
        let _ = write!(out, "\ntook_us: {}\nmasks: {:?}", self.took_us, self.masks);
        for r in &self.rules {
            let (on, still) = (if r.on { "on" } else { "off" }, if r.still { " (camera still)" } else { "" });
            let _ = write!(out, "\n{} {on} floor={} times={} plus={} run={}{still}", r.kind, r.floor, r.times, r.plus, r.run);
        }
        Ok(out)
    }

    /// Another place or another view: what was usual is not any more.
    fn cut(&mut self) {
        self.past.iter_mut().for_each(|p| *p = Past::default());
        self.olds.clear();
        self.unrest.clear();
        (self.same, self.still, self.quiet) = (0, 0, 20);
    }

    /// At each present: the camera, and the rules that need no picture.
    pub fn present(&mut self, row: &Row) {
        if let Some(state) = &row.state {
            let now = camera_of(state);
            if let Some(before) = self.camera.replace(now) {
                let (far, turned) = moved(&now, &before);
                if far > 4.0 || turned > 25.0 {
                    self.cut();
                } else if far < 0.003 && turned < 0.02 {
                    self.still += 1;
                } else {
                    self.still = 0;
                }
            }
        }
        let draws = self.drawn.replace((row.shown.number, row.shown.drawn)).filter(|d| d.0 + 1 == row.shown.number).map(|d| row.shown.drawn.saturating_sub(d.1));
        if self.quiet > 0 {
            self.quiet -= 1;
            return;
        }
        let whole = [0.0, 0.0, 1.0, 1.0];
        self.look(Of::Ms, Place { value: row.ms, part: whole }, row, None);
        if let Some(draws) = draws {
            let i = self.rules.iter().position(|r| r.of == Of::Fewer).unwrap_or(0);
            let usual = self.past[i].usual();
            // (Its past is the draws themselves, what it is held to the share that is missing.)
            if let Some(usual) = usual.filter(|u| *u > 200.0) {
                self.raise(i, Place { value: (1.0 - draws as f32 / usual) * 100.0, part: whole }, usual, row, None);
            }
            self.past[i].add(draws as f32);
        }
    }

    /// Holds a figure against its rule, and takes it into what is usual.
    fn look(&mut self, of: Of, place: Place, row: &Row, frame: Option<&Arc<Frame>>) {
        let Some(i) = self.rules.iter().position(|r| r.of == of) else { return };
        let usual = self.past[i].usual();
        if self.rules[i].alone || usual.is_some() {
            self.raise(i, place, usual.unwrap_or(0.0), row, frame);
        }
        self.past[i].add(place.value);
    }

    fn raise(&mut self, i: usize, place: Place, usual: f32, row: &Row, frame: Option<&Arc<Frame>>) {
        let r = self.rules[i];
        let there = r.on && place.value >= r.floor && (r.alone || place.value >= usual * r.times + r.plus) && (!r.still || self.still >= 8);
        self.past[i].run = if there { self.past[i].run + 1 } else { 0 };
        if self.past[i].run < r.run {
            return;
        }
        let now = row.shown.at_us;
        if let Some(e) = self.events.iter_mut().rev().find(|e| e.kind == r.kind).filter(|e| now.saturating_sub(e.until_us) < SAME_US) {
            (e.until_us, e.count) = (now, e.count + 1);
            if place.value > e.value {
                (e.value, e.part) = (place.value, place.part);
            }
            return;
        }
        if self.events.len() >= EVENTS {
            self.events.pop_front();
        }
        self.events.push_back(Event {
            id: self.next,
            kind: r.kind,
            number: row.shown.number,
            at_us: now,
            until_us: now,
            count: 1,
            value: place.value,
            usual,
            part: place.part,
            still: self.still >= 8,
            making: row.shown.making,
            pictures: frame.cloned().into_iter().collect(),
            at: 0,
        });
        self.next += 1;
        if let Some(old) = self.events.len().checked_sub(WITH_PICTURES + 1) {
            self.events[old].pictures = Vec::new();
        }
    }

    /// A picture of the feed: its figures; `before`: the ones kept before it, the newest last.
    pub fn picture(&mut self, frame: &Arc<Frame>, measure: &Measure, row: &Row, before: impl Fn(usize) -> Vec<Arc<Frame>>) -> Values {
        let began = std::time::Instant::now();
        let first = self.next;
        // (The ones after what was seen: as they come.)
        for e in self.events.iter_mut().rev().take(12) {
            if !e.pictures.is_empty() && e.number < frame.number && e.pictures.len() <= e.at + TRAIL {
                e.pictures.push(frame.clone());
            }
        }
        let values = self.figures(frame, measure, row);
        for e in self.events.iter_mut().rev().take_while(|e| e.id >= first) {
            let mut all = before(LEAD);
            e.at = all.len();
            all.append(&mut e.pictures);
            e.pictures = all;
        }
        self.took_us = began.elapsed().as_micros() as u32;
        values
    }

    fn figures(&mut self, frame: &Arc<Frame>, measure: &Measure, row: &Row) -> Values {
        let [w, h] = frame.size.map(|v| v as usize);
        let mut out = [f32::NAN; COUNT];
        out[V::Still as usize] = self.still as f32;
        if w < 64 || h < 32 {
            return out;
        }
        if self.size != [w, h] {
            self.cut();
            self.size = [w, h];
        }
        let mut light = light_of(&frame.pixels);
        for m in &self.masks {
            let [x0, y0, x1, y1] = [m[0] * w as f32, m[1] * h as f32, m[2] * w as f32, m[3] * h as f32].map(|v| v.max(0.0) as usize);
            for row in light.chunks_exact_mut(w).take(y1.min(h)).skip(y0) {
                row[x0.min(w)..x1.min(w)].fill(96);
            }
        }
        let part = |x: usize, y: usize, x1: usize, y1: usize| [x as f32 / w as f32, y as f32 / h as f32, x1.min(w) as f32 / w as f32, y1.min(h) as f32 / h as f32];
        let whole = part(0, 0, w, h);
        self.look(Of::Broken, Place { value: measure.broken as f32, part: whole }, row, Some(frame));
        let [columns, rows] = crate::watch::TILES;
        let (tx, ty) = (measure.flicker_at as usize % columns, measure.flicker_at as usize / columns);
        let tile = [tx as f32 / columns as f32, ty as f32 / rows as f32, (tx + 1) as f32 / columns as f32, (ty + 1) as f32 / rows as f32];
        self.look(Of::Flicker, Place { value: measure.flicker_most, part: tile }, row, Some(frame));
        if self.on(V::L50) {
            let [l5, l50, l95] = percentiles(&light);
            let before = self.olds.back().map(|o| percentiles(&o.light)[1]);
            (out[V::L5 as usize], out[V::L50 as usize], out[V::L95 as usize]) = (l5, l50, l95);
            out[V::Contrast as usize] = spread(&light, w, h);
            if let Some(before) = before {
                self.look(Of::Jump, Place { value: (l50 - before).abs(), part: whole }, row, Some(frame));
            }
        }
        if self.on(V::Detail) {
            let detail = detail(&light, w, h);
            out[V::Detail as usize] = detail;
            let i = self.rules.iter().position(|r| r.of == Of::Dull).unwrap_or(0);
            if let Some(usual) = self.past[i].usual().filter(|u| *u > 2.0) {
                self.raise(i, Place { value: (1.0 - detail / usual) * 100.0, part: whole }, usual, row, Some(frame));
            }
            self.past[i].add(detail);
        }
        let mut say = |me: &mut Monitors, v: V, place: Place| {
            out[v as usize] = place.value;
            me.look(Of::Value(v), place, row, Some(frame));
        };
        if self.on(V::Grain) {
            let value = grain(&light, w, h);
            say(self, V::Grain, Place { value, part: whole });
        }
        if self.on(V::Specks) {
            let (all, fresh) = specks(&light, self.olds.back().map(|o| &o.light[..]), w, h);
            say(self, V::Specks, Place { value: all.value, part: part_px(all.part, w, h) });
            say(self, V::Sparks, Place { value: fresh.value, part: part_px(fresh.part, w, h) });
        }
        if self.on(V::Colour) {
            let of = colour(&frame.pixels, &self.masks, w, h);
            say(self, V::Colour, Place { value: of.value, part: part_px(of.part, w, h) });
        }
        if self.on(V::DarkArea) {
            let cells = means(&light, w, h, CELL);
            let dark = area(&cells, w / CELL, h / CELL, |v| v < 5.0);
            let white = area(&cells, w / CELL, h / CELL, |v| v > 250.0);
            say(self, V::DarkArea, dark);
            say(self, V::WhiteArea, white);
        }
        if self.on(V::Blocks) {
            let of = blocks(&means(&light, w, h, TILE), w / TILE, h / TILE);
            say(self, V::Blocks, of);
        }
        if self.on(V::Flash) {
            let (flash, pop) = self.steps(&light, w, h);
            say(self, V::Flash, flash);
            say(self, V::Pop, pop);
        }
        if self.on(V::Same) {
            // (Exactly the same: the title's film grain and its fine jitter change each new picture.)
            self.same = if self.olds.back().is_some_and(|o| o.light == light) { self.same + 1 } else { 0 };
            // While the camera moves, or he does: a world held still by us gives the same picture by right.
            let going = row.state.as_ref().is_some_and(|s| f32::from_bits(s[Field::Slow as usize]) > 0.05 && s[Field::Menu as usize] == 0);
            out[V::Same as usize] = self.same as f32;
            let value = if going { self.same as f32 } else { 0.0 };
            self.look(Of::Value(V::Same), Place { value, part: whole }, row, Some(frame));
        }
        if self.olds.len() >= 3 {
            self.olds.pop_front();
        }
        self.olds.push_back(Old { light });
        out
    }

    /// Tiles that were something else for the one picture before this, and tiles that changed two pictures ago and stayed so.
    fn steps(&mut self, light: &[u8], w: usize, h: usize) -> (Place, Place) {
        let (tw, th) = (w / TILE, h / TILE);
        if self.unrest.len() != tw * th {
            self.unrest = vec![0.0; tw * th];
        }
        let n = self.olds.len();
        let (mut flash, mut pop) = (Boxed::default(), Boxed::default());
        if n >= 3 {
            let [a, b, c] = [&self.olds[n - 3].light, &self.olds[n - 2].light, &self.olds[n - 1].light];
            let between = |p: &[u8], q: &[u8]| differences(p, q, w, h);
            let (ab, bc, cd) = (between(a, b), between(b, c), between(c, light));
            let (bd, ad) = (between(b, light), between(a, light));
            for t in 0..tw * th {
                let least = bc[t].min(cd[t]);
                if least > 8.0 + 4.0 * self.unrest[t] && bd[t] < 0.35 * least {
                    flash.add(t % tw, t / tw, least);
                }
                if bc[t] > 6.0 + 4.0 * self.unrest[t] && ab[t] < 0.3 * bc[t] && cd[t] < 0.3 * bc[t] && ad[t] > 0.7 * bc[t] && bd[t] > 0.7 * bc[t] {
                    pop.add(t % tw, t / tw, bc[t]);
                }
                // (What it is seen against is what was before the change.)
                self.unrest[t] += (ab[t] - self.unrest[t]) * 0.1;
            }
        }
        (flash.place(tw, th), pop.place(tw, th))
    }
}

/// Tiles found and the box round them.
#[derive(Default)]
struct Boxed {
    count: u32,
    at: Option<[usize; 4]>,
}

impl Boxed {
    fn add(&mut self, x: usize, y: usize, _strong: f32) {
        self.count += 1;
        let b = self.at.get_or_insert([x, y, x + 1, y + 1]);
        *b = [b[0].min(x), b[1].min(y), b[2].max(x + 1), b[3].max(y + 1)];
    }

    fn place(&self, w: usize, h: usize) -> Place {
        let part = self.at.map_or([0.0, 0.0, 1.0, 1.0], |b| part_px(b, w, h));
        Place { value: self.count as f32, part }
    }
}

fn part_px(b: [usize; 4], w: usize, h: usize) -> [f32; 4] {
    [b[0] as f32 / w as f32, b[1] as f32 / h as f32, b[2].min(w) as f32 / w as f32, b[3].min(h) as f32 / h as f32]
}

fn light_of(pixels: &[u8]) -> Vec<u8> {
    pixels.chunks_exact(4).map(|p| ((54 * u32::from(p[0]) + 183 * u32::from(p[1]) + 19 * u32::from(p[2])) >> 8) as u8).collect()
}

fn percentiles(light: &[u8]) -> [f32; 3] {
    let mut counts = [0u32; 256];
    light.iter().for_each(|v| counts[usize::from(*v)] += 1);
    [5, 50, 95].map(|p| {
        let (want, mut have) = (light.len() as u64 * p / 100, 0u64);
        counts.iter().position(|c| { have += u64::from(*c); have > want }).unwrap_or(255) as f32
    })
}

/// The means of blocks of `side`, those that are whole.
fn means(light: &[u8], w: usize, h: usize, side: usize) -> Vec<f32> {
    let (bw, bh) = (w / side, h / side);
    let mut sums = vec![0u32; bw * bh];
    for y in 0..bh * side {
        let row = &light[y * w..y * w + bw * side];
        for (sum, block) in sums[y / side * bw..].iter_mut().zip(row.chunks_exact(side)) {
            *sum += block.iter().map(|v| u32::from(*v)).sum::<u32>();
        }
    }
    sums.iter().map(|s| *s as f32 / (side * side) as f32).collect()
}

/// The mean difference of two pictures in each tile.
fn differences(a: &[u8], b: &[u8], w: usize, h: usize) -> Vec<f32> {
    let (tw, th) = (w / TILE, h / TILE);
    let mut sums = vec![0u32; tw * th];
    for y in 0..th * TILE {
        let at = y * w..y * w + tw * TILE;
        for ((sum, a), b) in sums[y / TILE * tw..].iter_mut().zip(a[at.clone()].chunks_exact(TILE)).zip(b[at].chunks_exact(TILE)) {
            *sum += a.iter().zip(b).map(|(a, b)| u32::from(a.abs_diff(*b))).sum::<u32>();
        }
    }
    sums.iter().map(|s| *s as f32 / (TILE * TILE) as f32).collect()
}

/// The mean spread (standard deviation) of the light in 8x8 blocks.
fn spread(light: &[u8], w: usize, h: usize) -> f32 {
    let (bw, bh) = (w / 8, h / 8);
    let mut sums = vec![(0u32, 0u32); bw * bh];
    for y in 0..bh * 8 {
        for (sum, block) in sums[y / 8 * bw..].iter_mut().zip(light[y * w..y * w + bw * 8].chunks_exact(8)) {
            for v in block.iter().map(|v| u32::from(*v)) {
                (sum.0, sum.1) = (sum.0 + v, sum.1 + v * v);
            }
        }
    }
    let of = |s: &(u32, u32)| (s.1 as f32 / 64.0 - (s.0 as f32 / 64.0).powi(2)).max(0.0).sqrt();
    sums.iter().map(of).sum::<f32>() / sums.len().max(1) as f32
}

fn detail(light: &[u8], w: usize, h: usize) -> f32 {
    let mut sum = 0u64;
    for y in 1..h - 1 {
        let (up, row, down) = (&light[(y - 1) * w..y * w], &light[y * w..(y + 1) * w], &light[(y + 1) * w..(y + 2) * w]);
        sum += (1..w - 1)
            .map(|x| u64::from((4 * i32::from(row[x]) - i32::from(row[x - 1]) - i32::from(row[x + 1]) - i32::from(up[x]) - i32::from(down[x])).unsigned_abs()))
            .sum::<u64>();
    }
    sum as f32 / ((w - 2) * (h - 2)) as f32
}

/// Of the blocks of 8 with a middle to low light, by their unrest (a pixel against the four round it, percent of the block's
/// light): the lowest quarter's value. The smooth blocks say it; edges and texture are in the others.
fn grain(light: &[u8], w: usize, h: usize) -> f32 {
    let mut of = Vec::new();
    for by in 0..(h - 2) / 8 {
        for bx in 0..(w - 2) / 8 {
            let (mut sum, mut unrest) = (0i32, 0i32);
            for y in by * 8 + 1..by * 8 + 9 {
                let at = y * w + bx * 8 + 1;
                for i in at..at + 8 {
                    let v = i32::from(light[i]);
                    sum += v;
                    unrest += (4 * v - i32::from(light[i - 1]) - i32::from(light[i + 1]) - i32::from(light[i - w]) - i32::from(light[i + w])).abs();
                }
            }
            let mean = sum as f32 / 64.0;
            if (8.0..=130.0).contains(&mean) {
                of.push(unrest as f32 / 4.0 / 64.0 / mean * 100.0);
            }
        }
    }
    if of.len() < 40 {
        return 0.0;
    }
    let at = of.len() / 4;
    *of.select_nth_unstable_by(at, f32::total_cmp).1
}

struct Px {
    value: f32,
    part: [usize; 4],
}

/// Pixels lighter by 40 than all but one of eight three pixels away, of 10,000; and those of them whose place was darker by
/// 40 a picture before.
fn specks(light: &[u8], before: Option<&[u8]>, w: usize, h: usize) -> (Px, Px) {
    let (mut all, mut fresh) = (Boxed::default(), Boxed::default());
    const FAR: usize = 3;
    for y in FAR..h - FAR {
        for x in FAR..w - FAR {
            let i = y * w + x;
            let v = light[i];
            // (Most are done with here.)
            if v < 48 || light[i - FAR] > v - 40 && light[i + FAR] > v - 40 {
                continue;
            }
            let mut ring = [
                light[i - FAR], light[i + FAR], light[i - FAR * w], light[i + FAR * w],
                light[i - 2 * w - 2], light[i - 2 * w + 2], light[i + 2 * w - 2], light[i + 2 * w + 2],
            ];
            ring.sort_unstable();
            if ring[6] > v - 40 || ring[4] > 170 {
                continue;
            }
            all.add(x, y, 0.0);
            if let Some(b) = before.filter(|b| b.len() == light.len()) {
                let near = [b[i], b[i - 1], b[i + 1], b[i - w], b[i + w]];
                if near.iter().all(|n| *n < v - 40) {
                    fresh.add(x, y, 0.0);
                }
            }
        }
    }
    let share = 10_000.0 / (w * h) as f32;
    let px = |b: Boxed| Px { value: b.count as f32 * share, part: b.at.unwrap_or([0, 0, w, h]) };
    (px(all), px(fresh))
}

/// The share of 2x2 blocks (percent) with a colour that stands alone in a place of one colour (docs/topics/picture-meters.md
/// "Colour outliers"): 0.05 from the middle of eight blocks 6 away, which lie within 0.02 of each other.
fn colour(pixels: &[u8], masks: &[[f32; 4]], w: usize, h: usize) -> Px {
    let (cw, ch) = (w / 2, h / 2);
    let mut chroma = vec![[0.0f32; 2]; cw * ch];
    for y in 0..ch {
        for x in 0..cw {
            let mut sum = [0u32; 3];
            for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                let at = ((y * 2 + dy) * w + x * 2 + dx) * 4;
                (0..3).for_each(|c| sum[c] += u32::from(pixels[at + c]));
            }
            let [r, g, b] = sum.map(|v| v as f32 / 1020.0);
            chroma[y * cw + x] = [r - g, b - g];
        }
    }
    const FAR: usize = 6;
    let mut found = Boxed::default();
    for y in FAR..ch - FAR {
        for x in FAR..cw - FAR {
            let own = chroma[y * cw + x];
            if own[0].abs().max(own[1].abs()) < 0.04 {
                continue;
            }
            let at = y * cw + x;
            let ring = [at - FAR, at + FAR, at - FAR * cw, at + FAR * cw, at - 4 * cw - 4, at - 4 * cw + 4, at + 4 * cw - 4, at + 4 * cw + 4];
            let alone = (0..2).map(|c| {
                let mut v = ring.map(|i| chroma[i][c]);
                v.sort_unstable_by(f32::total_cmp);
                (own[c] - (v[3] + v[4]) / 2.0, v[7] - v[0])
            });
            let (mut far, mut wide) = (0.0f32, 0.0f32);
            alone.for_each(|(d, s)| (far, wide) = (far.max(d.abs()), wide.max(s)));
            let (u, v) = ((x as f32 + 0.5) / cw as f32, (y as f32 + 0.5) / ch as f32);
            if far > 0.05 && wide < 0.02 && !masks.iter().any(|m| (m[0]..m[2]).contains(&u) && (m[1]..m[3]).contains(&v)) {
                found.add(x * 2, y * 2, far);
            }
        }
    }
    Px { value: found.count as f32 * 100.0 / (cw * ch) as f32, part: found.at.unwrap_or([0, 0, w, h]) }
}

/// The largest area of cells that are `so` and touch, percent of all, and the box round it.
fn area(cells: &[f32], w: usize, h: usize, so: impl Fn(f32) -> bool) -> Place {
    let mut left: Vec<bool> = cells.iter().map(|v| so(*v)).collect();
    let (mut best, mut stack) = (Boxed::default(), Vec::new());
    for start in 0..left.len() {
        if !left[start] {
            continue;
        }
        let mut one = Boxed::default();
        stack.push(start);
        left[start] = false;
        while let Some(i) = stack.pop() {
            let (x, y) = (i % w, i / w);
            one.add(x, y, 0.0);
            let near = [(x > 0).then(|| i - 1), (x + 1 < w).then(|| i + 1), (y > 0).then(|| i - w), (y + 1 < h).then(|| i + w)];
            for n in near.into_iter().flatten() {
                if std::mem::take(&mut left[n]) {
                    stack.push(n);
                }
            }
        }
        if one.count > best.count {
            best = one;
        }
    }
    let share = 100.0 / cells.len().max(1) as f32;
    let place = best.place(w, h);
    Place { value: place.value * share, ..place }
}

/// Tiles under 0.35 of the middle one of the eight round them, or over 2.2 times it and 40 more, where all eight are much the
/// same.
fn blocks(tiles: &[f32], w: usize, h: usize) -> Place {
    let mut found = Boxed::default();
    for y in 1..h.saturating_sub(1) {
        for x in 1..w - 1 {
            let i = y * w + x;
            let mut ring = [i - w - 1, i - w, i - w + 1, i - 1, i + 1, i + w - 1, i + w, i + w + 1].map(|n| tiles[n]);
            ring.sort_unstable_by(f32::total_cmp);
            let mid = (ring[3] + ring[4]) / 2.0;
            let dark = mid > 40.0 && tiles[i] < 0.35 * mid && ring[0] > 0.6 * mid;
            let light = tiles[i] > 2.2 * mid + 40.0 && ring[7] < 1.6 * mid + 10.0;
            if dark || light {
                found.add(x, y, 0.0);
            }
        }
    }
    found.place(w, h)
}

/// An event in one line: `id kind number at_us until_us count value usual u0 v0 u1 v1 still making pictures at`.
pub fn line(e: &Event) -> String {
    let [a, b, c, d] = e.part;
    format!(
        "{} {} {} {} {} {} {:.3} {:.3} {a:.3} {b:.3} {c:.3} {d:.3} {} {} {} {}",
        e.id, e.kind, e.number, e.at_us, e.until_us, e.count, e.value, e.usual, u8::from(e.still), e.making, e.pictures.len(), e.at
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use larp_gpu::livefeed::Shown;

    const SIZE: [u32; 2] = [320, 160];

    struct Play {
        monitors: Monitors,
        light: crate::watch::Light,
        number: u64,
        camera: f32,
        frames: Vec<Arc<Frame>>,
        ms: f32,
        drawn: u64,
    }

    impl Play {
        fn new() -> Play {
            Play { monitors: Monitors::default(), light: Default::default(), number: 0, camera: 0.0, frames: Vec::new(), ms: 16.0, drawn: 0 }
        }

        fn show(&mut self, of: impl Fn(usize, usize) -> [u8; 3]) -> Values {
            self.number += 1;
            self.drawn += 5_000;
            let w = SIZE[0] as usize;
            let pixels = (0..w * SIZE[1] as usize).flat_map(|i| { let [r, g, b] = of(i % w, i / w); [r, g, b, 255] }).collect();
            let (number, at_us) = (self.number, self.number * 16_000);
            let frame = Arc::new(Frame { number, at_us, read_us: 0, still: 0, size: SIZE, picture: SIZE, part: [0, 0, SIZE[0], SIZE[1]], pixels });
            let mut state = [0u32; WORDS];
            state[Field::CamX as usize] = self.camera.to_bits();
            state[Field::Slow as usize] = 1.0f32.to_bits();
            let measure = self.light.measure(&frame);
            let shown = Shown { number, at_us, picture: SIZE, making: 0, drawn: self.drawn };
            let row = Row { shown, ms: self.ms, state: Some(state), measure: Some(measure), values: None };
            self.monitors.present(&row);
            let kept = &self.frames;
            let values = self.monitors.picture(&frame, &measure, &row, |n| kept[kept.len().saturating_sub(n)..].to_vec());
            self.frames.push(frame);
            values
        }

        fn kinds(&self) -> Vec<&'static str> {
            self.monitors.events.iter().map(|e| e.kind).collect()
        }
    }

    /// A place with something in it: ramps and stripes, not a flat sheet; never the same twice (`n`).
    fn scene(n: u64) -> impl Fn(usize, usize) -> [u8; 3] {
        move |x, y| {
            let v = 90 + (x / 8 % 2 * 6) as u8 + (y / 4) as u8 + ((x * 7 + y * 13 + n as usize) % 3) as u8;
            [v, v, v]
        }
    }

    fn quiet() -> Play {
        let mut p = Play::new();
        for n in 0..60 {
            p.show(scene(n));
        }
        assert_eq!(p.kinds(), [""; 0], "a quiet place says nothing");
        p
    }

    #[test]
    fn a_dark_area_that_appears_is_told_with_its_box_and_the_pictures_round_it() {
        let mut p = quiet();
        let hole = |n: u64| move |x: usize, y: usize| if (160..240).contains(&x) && (40..80).contains(&y) { [1; 3] } else { scene(n)(x, y) };
        for n in 60..70 {
            p.show(hole(n));
        }
        let e = p.monitors.events.iter().find(|e| e.kind == "dark").expect("the hole");
        assert_eq!((e.number, e.count > 5), (61, true));
        assert!((e.value - 6.25).abs() < 0.3 && e.usual < 0.1, "{e:?}");
        assert_eq!(e.part, [0.5, 0.25, 0.75, 0.5]);
        assert_eq!((e.at, e.pictures.len()), (LEAD, LEAD + 1 + TRAIL));
        assert_eq!(e.pictures.iter().map(|f| f.number).collect::<Vec<_>>(), [58, 59, 60, 61, 62, 63]);
        assert_eq!(line(e).split(' ').count(), 16);
    }

    #[test]
    fn one_wrong_picture_is_a_flash_and_a_change_that_stays_is_a_pop() {
        let mut p = quiet();
        let lit = |x: usize, y: usize| (32..96).contains(&x) && (32..64).contains(&y);
        p.show(|x, y| if lit(x, y) { [210; 3] } else { scene(60)(x, y) });
        p.show(scene(61));
        let flash = p.monitors.events.iter().find(|e| e.kind == "flash").expect("the flash").clone();
        assert_eq!((flash.value, flash.part), (8.0, [0.1, 0.2, 0.3, 0.4]));
        assert!(!p.kinds().contains(&"pop"));
        let mut p = quiet();
        for n in 60..66 {
            p.show(|x, y| if lit(x, y) { let v = scene(n)(x, y)[0] - 30; [v; 3] } else { scene(n)(x, y) });
        }
        let pop = p.monitors.events.iter().find(|e| e.kind == "pop").expect("the pop");
        assert_eq!((pop.value, pop.part, pop.count), (8.0, [0.1, 0.2, 0.3, 0.4], 1));
        assert!(!p.kinds().contains(&"flash"), "{:?}", p.kinds());
    }

    #[test]
    fn specks_grain_colour_blocks_and_blur_are_told_apart() {
        let speck = |x: usize, y: usize| x % 37 == 5 && y % 23 == 11;
        let mut p = quiet();
        let v = p.show(|x, y| if speck(x, y) { [250; 3] } else { scene(60)(x, y) });
        assert!((v[V::Specks as usize] - v[V::Sparks as usize]).abs() < 0.01 && v[V::Specks as usize] > 8.0, "{v:?}");
        let v = p.show(|x, y| if speck(x, y) { [250; 3] } else { scene(61)(x, y) });
        assert!(v[V::Sparks as usize] == 0.0 && v[V::Specks as usize] > 8.0, "standing specks are no new ones");
        assert!(p.kinds().contains(&"specks") && p.kinds().contains(&"sparks"));

        let mut p = quiet();
        let noise = |x: usize, y: usize, n: usize| (x.wrapping_mul(7919) ^ y.wrapping_mul(104_729) ^ n.wrapping_mul(31)) % 40;
        for n in 60..70usize {
            p.show(|x, y| { let v = scene(n as u64)(x, y)[0] - 20 + noise(x, y, n) as u8; [v; 3] });
        }
        assert!(p.kinds().contains(&"grain"), "{:?}", p.kinds());

        let mut p = quiet();
        let v = p.show(|x, y| if (100..112).contains(&x) && (90..100).contains(&y) { [150, 90, 120] } else { scene(60)(x, y) });
        assert!((v[V::Colour as usize] - 0.23).abs() < 0.08, "{v:?}");
        assert!(p.kinds().contains(&"colour"));

        let mut p = quiet();
        p.show(|x, y| if x / 16 == 9 && y / 16 == 4 { [12; 3] } else { scene(60)(x, y) });
        assert!(p.kinds().contains(&"blocks"), "{:?}", p.kinds());

        let mut p = quiet();
        for _ in 0..5 {
            p.show(|_, y| [90 + (y / 4) as u8; 3]);
        }
        assert!(p.kinds().contains(&"blur"), "{:?}", p.kinds());
    }

    #[test]
    fn a_hitch_missing_draws_and_a_frozen_picture_are_told_and_a_cut_is_not() {
        let mut p = quiet();
        p.ms = 90.0;
        p.show(scene(60));
        p.ms = 16.0;
        p.drawn -= 4_000;
        p.show(scene(61));
        assert_eq!(p.kinds(), ["hitch", "draws"]);
        assert!((p.monitors.events[1].value - 80.0).abs() < 1.0);
        for _ in 0..6 {
            p.show(scene(62));
        }
        assert_eq!(p.kinds(), ["hitch", "draws", "frozen"]);
        // Another place at once: nothing of it is a fault.
        let mut p = quiet();
        p.camera = 500.0;
        for n in 0..40 {
            p.show(move |x, y| { let v = scene(n)(x, y)[0] / 4; [v; 3] });
        }
        assert_eq!(p.kinds(), [""; 0]);
    }

    #[test]
    fn each_monitor_is_switched_alone_and_a_masked_part_is_not_looked_at() {
        let mut p = Play::new();
        assert!(p.monitors.set("nothing off").is_err() && p.monitors.set("grain loud").is_err());
        let told = p.monitors.set("all off; dark on; areas on; dark floor=1; mask 0.5 0 1 1").unwrap();
        assert!(told.contains("areas=on") && told.contains("grain=off") && told.contains("\ndark on floor=1 "), "{told}");
        for n in 0..30 {
            p.show(scene(n));
        }
        let v = p.show(|x, y| if x >= 160 && y < 80 { [0; 3] } else { scene(30)(x, y) });
        assert_eq!(v[V::DarkArea as usize], 0.0);
        assert!(v[V::Grain as usize].is_nan());
        p.monitors.set("mask off").unwrap();
        for n in 0..30 {
            p.show(scene(n));
        }
        p.show(|x, y| if x >= 160 && y < 80 { [0; 3] } else { scene(30)(x, y) });
        assert_eq!(p.kinds(), ["dark"]);
    }
}
