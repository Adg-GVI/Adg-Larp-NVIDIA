//! The F3 stats as they are drawn (docs/topics/ui.md "The stats"): `larp_gpu::overlay::stats` measures ([`Figures`]),
//! [`draw`] draws. Every figure that is not known is `None` and its place says "—" or is left out: nothing is made up.

use crate::draw::{Align, Rect};
use crate::parts::{self, letters};
use crate::theme::*;
use crate::{Color, Draw, Face, Fill, Style};

/// What F3 goes through, a press each.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Mode {
    #[default]
    Off,
    /// The rates only.
    Minimal,
    /// The frame, its latency, the processor and the card.
    Standard,
    /// And memory, loading and the runtime, in a second column.
    Full,
}

impl Mode {
    pub fn next(self) -> Mode {
        match self {
            Mode::Off => Mode::Minimal,
            Mode::Minimal => Mode::Standard,
            Mode::Standard => Mode::Full,
            Mode::Full => Mode::Off,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Mode::Off => "off",
            Mode::Minimal => "minimal",
            Mode::Standard => "standard",
            Mode::Full => "full",
        }
    }
}

/// What holds the title's frames back.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Bound {
    Card,
    Processor,
    /// The display's rate, or a limit set.
    Display,
}

/// A line of a list: its name, its value, and (0 to 1) a bar under it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Line {
    pub name: String,
    pub value: String,
    pub share: Option<f32>,
    /// The part of `share` that is the game's own: the bar is brighter as far as that.
    pub own: Option<f32>,
    /// A mark on the bar (a budget), on the same scale.
    pub mark: Option<f32>,
    /// More than it should be: in the warning's colour.
    pub warn: bool,
    /// Nothing goes on: written faintly ("idle").
    pub quiet: bool,
}

/// A part of a bar: its name and its size.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Part {
    pub name: String,
    /// In the bar's own unit (milliseconds, bytes).
    pub size: f64,
    /// The size as it is written.
    pub text: String,
    /// What is left when the known parts are taken away: grey.
    pub rest: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Frame {
    /// Pictures shown a second, frame generation's included.
    pub shown_fps: Option<f32>,
    /// The title's own frames a second.
    pub native_fps: Option<f32>,
    /// Pictures made to each of the title's frames; 0: frame generation is off, and the two rates are one.
    pub generated: u32,
    /// What makes them ("DLSS", "FSR", "XeSS").
    pub generator: String,
    /// The last second's mean frame of the title, and the card's and the processor's work on one, milliseconds.
    pub ms: Option<f32>,
    pub card_ms: Option<f32>,
    pub processor_ms: Option<f32>,
    pub bound: Option<Bound>,
    /// The title's last frames, milliseconds, oldest first.
    pub times: Vec<f32>,
    pub refresh_hz: Option<f32>,
    /// Of the last minute's frames.
    pub avg_ms: Option<f32>,
    pub low1_fps: Option<f32>,
    pub low01_fps: Option<f32>,
    pub min_ms: Option<f32>,
    pub max_ms: Option<f32>,
    pub p99_ms: Option<f32>,
    /// From the game's step to the picture, as the driver measured it, in its stages; empty where it does not.
    pub latency: Vec<Part>,
    pub latency_ms: Option<f32>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Processor {
    pub name: String,
    /// 0 to 100: this process's share of the whole processor, and everything's.
    pub process: Option<f32>,
    pub system: Option<f32>,
    /// Each logical processor's load, 0 to 1, in Windows' order.
    pub threads: Vec<f32>,
    /// "16 cores · 32 threads · L3 96 + 96 MB".
    pub about: String,
    /// What the layer does with its threads, a line each.
    pub lines: Vec<Line>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Card {
    pub name: String,
    /// 0 to 100.
    pub load: Option<f32>,
    /// Clock, temperature, power, fan: a line each, where the driver tells.
    pub lines: Vec<Line>,
    /// "32 GB · driver 621.40".
    pub about: String,
    /// "3840 × 2160", and what it is made from ("DLSS Quality · from 2560 × 1440").
    pub output: String,
    pub upscaler: String,
    /// Small words in boxes: "Reflex on", "HDR", "Ray reconstruction".
    pub chips: Vec<(String, bool)>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Memory {
    /// "21.0 GB · commit 26.2 GB · system 54.7 / 63.7 GB", and the system's share in use.
    pub ram: Line,
    pub vram: Line,
    /// What holds the card's memory, largest first, bytes.
    pub pools: Vec<Part>,
    /// The parts' total and their scale (the budget), bytes.
    pub pools_of: (f64, f64),
    pub pools_text: String,
    /// What else there is to say of it.
    pub lines: Vec<Line>,
}

/// Everything the panel shows, as it is now.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Figures {
    pub frame: Frame,
    pub processor: Processor,
    pub card: Card,
    pub memory: Memory,
    pub loading: Vec<Line>,
    pub runtime: Vec<Line>,
    /// "build 2026-12-27 · 00:12:56 · frame 35,738".
    pub foot: String,
}

/// Where the panel may stand in the picture: its left and top edge, and the room to its right and foot, pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Room {
    pub rect: Rect,
}

/// The measures of the panel, in units: a column's width, the panel's edge around it, the space between two columns.
const WIDE: f32 = 360.0;
const EDGE: f32 = 18.0;
const BETWEEN: f32 = 40.0;

/// Draws the panel for a picture of `size` within `room` (made smaller where it does not fit); the rectangle it takes.
pub fn draw(mode: Mode, figures: &Figures, size: [u32; 2], room: Room) -> (Draw, Rect) {
    let at = room.rect;
    if mode == Mode::Off || at.is_empty() {
        return (Draw::new(size), Rect::new(at.x0, at.y0, at.x0, at.y0));
    }
    let mut u = unit(size);
    // Its height goes with its lines: drawn once, and again smaller where that was too large.
    let (mut scene, mut r) = panel(mode, figures, size, [at.x0, at.y0], u);
    for _ in 0..2 {
        let fits = (at.w() / r.w()).min(at.h() / r.h());
        if fits >= 1.0 {
            break;
        }
        u *= fits * 0.995;
        (scene, r) = panel(mode, figures, size, [at.x0, at.y0], u);
    }
    (scene, r)
}

fn panel(mode: Mode, figures: &Figures, size: [u32; 2], at: [f32; 2], u: f32) -> (Draw, Rect) {
    let [x, y] = at.map(f32::round);
    let mut d = Draw::new(size);
    if mode == Mode::Minimal {
        let r = minimal(&mut d, &figures.frame, x, y, u);
        return (behind(d, r, None, u), r);
    }
    let (edge, top) = (EDGE * u, y + 15.0 * u);
    let mut pen = Pen { d: &mut d, u, x: x + edge, y: top, w: WIDE * u };
    frame(&mut pen, &figures.frame);
    pen.y += 17.0 * u;
    processor(&mut pen, &figures.processor);
    pen.y += 17.0 * u;
    card(&mut pen, &figures.card);
    let (mut foot, mut right) = (pen.y, pen.x + pen.w);
    let mut line = None;
    if mode == Mode::Full {
        let mut pen = Pen { d: &mut d, u, x: right + BETWEEN * u, y: top, w: WIDE * u };
        memory(&mut pen, &figures.memory);
        pen.y += 17.0 * u;
        list(&mut pen, "Loading", TEAL, &figures.loading);
        pen.y += 17.0 * u;
        list(&mut pen, "Runtime", GREEN, &figures.runtime);
        if !figures.foot.is_empty() {
            pen.y += 9.0 * u;
            let r = pen.row(14.0);
            pen.d.label(r, Align::Left, &figures.foot, &letters::small(u));
        }
        line = Some(right + BETWEEN * u / 2.0);
        (foot, right) = (foot.max(pen.y), pen.x + pen.w);
    }
    let r = Rect::new(x, y, right + edge, foot + 15.0 * u).snapped();
    (behind(d, r, line, u), r)
}

/// `d` with the panel's ground behind it, and a hair between its columns.
fn behind(mut d: Draw, r: Rect, line: Option<f32>, u: f32) -> Draw {
    let mut ground = Draw::new(d.size);
    parts::panel(&mut ground, r, u);
    if let Some(x) = line {
        let wide = u.max(1.0).round();
        ground.rect(Rect::at(x.round(), r.y0 + 18.0 * u, wide, r.h() - 36.0 * u), 0.0, WHITE.alpha(0.08));
    }
    d.prims.splice(0..0, ground.prims);
    d
}

/// Where the next row goes: `y` moves down as rows are drawn.
struct Pen<'a> {
    d: &'a mut Draw,
    u: f32,
    x: f32,
    y: f32,
    w: f32,
}

impl Pen<'_> {
    /// The column's next `high` units.
    fn row(&mut self, high: f32) -> Rect {
        let r = Rect::at(self.x, self.y, self.w, high * self.u);
        self.y += high * self.u;
        r
    }

    /// A section's name, with `about` at the right end.
    fn heading(&mut self, name: &str, accent: Color, about: &str) {
        let (u, r) = (self.u, self.row(17.0));
        let end = parts::heading(self.d, r.x0, r.y1 - 3.0 * u, name, accent, u);
        let room = Rect::new(end + 12.0 * u, r.y0, r.x1, r.y1);
        self.d.label(room, Align::Right, about, &name_letters(u));
        self.y += 7.0 * u;
    }

    /// What a bar under it shows: its name in strong letters, its figures in plain ones.
    fn over(&mut self, name: &str, value: &str) {
        let (u, r) = (self.u, self.row(18.0));
        let name = self.d.label(r, Align::Left, name, &value_letters(u));
        let room = Rect::new(name.x1 + 10.0 * u, r.y0, r.x1, r.y1);
        self.d.label(room, Align::Right, value, &name_letters(u));
        self.y += 3.0 * u;
    }

    /// A name at the left, its value at the right.
    fn line(&mut self, x0: f32, line: &Line, high: f32) {
        let (u, r) = (self.u, self.row(high));
        let r = Rect::new(x0, r.y0, r.x1, r.y1);
        let style = value_letters(u).colored(match line {
            Line { warn: true, .. } => YELLOW,
            Line { quiet: true, .. } => FAINT,
            _ => TEXT,
        });
        let name = self.d.label(r, Align::Left, &line.name, &name_letters(u));
        let room = Rect::new(name.x1 + 10.0 * u, r.y0, r.x1, r.y1);
        self.d.label(room, Align::Right, &line.value, &style);
    }
}

fn name_letters(u: f32) -> Style {
    Style::new(Face::Body, 13.5 * u, SOFT)
}

fn value_letters(u: f32) -> Style {
    Style::new(Face::Strong, 13.5 * u, TEXT)
}

/// A figure, or a dash where it is not known.
fn said(v: Option<f32>, digits: usize) -> String {
    match v {
        Some(v) => format!("{v:.digits$}"),
        None => "—".to_owned(),
    }
}

/// "DLSS ×2": who makes pictures, and how many are shown for each of the title's.
fn factor(f: &Frame) -> String {
    format!("{} ×{}", f.generator, f.generated + 1).trim().to_owned()
}

fn minimal(d: &mut Draw, f: &Frame, x: f32, y: f32, u: f32) -> Rect {
    let (high, edge) = (42.0 * u, 14.0 * u);
    let base = (y + 30.0 * u).round();
    let mut end = big(d, f, x + edge, base, 32.0, u);
    if f.generated > 0 {
        let style = letters::figure(18.0, u);
        let native = said(f.native_fps, 0);
        let start = end + 14.0 * u;
        d.rect(Rect::at((start - 7.0 * u).round(), y + 12.0 * u, u.max(1.0), high - 24.0 * u), 0.0, WHITE.alpha(0.16));
        end = d.text(start + 5.0 * u, base, &native, &style);
        end = end.max(start + 5.0 * u + d.width("88", &style));
        end = d.text(end + 5.0 * u, base, "native", &name_letters(u));
        end = parts::chip(d, end + 11.0 * u, y + high / 2.0, &factor(f), BLUE, 0.9 * u).x1;
    }
    Rect::new(x, y, end + edge, y + high).snapped()
}

/// The rate shown, large, "FPS" after it; where that ends (as if it had two figures at least).
fn big(d: &mut Draw, f: &Frame, x: f32, base: f32, px: f32, u: f32) -> f32 {
    let style = Style::new(Face::Display, px * u, TEXT);
    let end = d.text(x, base, &said(f.shown_fps, 0), &style).max(x + d.width("88", &style));
    let word = Style::new(Face::Title, px * 0.36 * u + 3.0 * u, BLUE).spaced(0.04);
    d.text(end + px * 0.2 * u, base, "FPS", &word)
}

fn frame(pen: &mut Pen, f: &Frame) {
    let u = pen.u;
    let r = pen.row(40.0);
    let base = (r.y0 + 35.0 * u).round();
    let end = big(pen.d, f, r.x0, base, 46.0, u);
    // The mean frame at the right, under it what the slower side works on one.
    let top = Rect::new(r.x0 + 210.0 * u, r.y0, r.x1, r.y0 + 20.0 * u);
    let ms = f.ms.map_or("—".to_owned(), |ms| format!("{ms:.1} ms"));
    pen.d.label(top, Align::Right, &ms, &letters::figure(21.0, u));
    let (who, color, work) = match f.bound {
        Some(Bound::Processor) => ("CPU-bound", PURPLE, f.processor_ms.map(|ms| format!("CPU {ms:.1} ms"))),
        Some(Bound::Display) => ("Display-bound", GREEN, f.card_ms.map(|ms| format!("GPU {ms:.1} ms"))),
        Some(Bound::Card) => ("GPU-bound", ORANGE, f.card_ms.map(|ms| format!("GPU {ms:.1} ms"))),
        None => ("", SOFT, f.card_ms.map(|ms| format!("GPU {ms:.1} ms"))),
    };
    let under = Rect::new(end + 8.0 * u, r.y0 + 22.0 * u, r.x1, r.y0 + 40.0 * u);
    let work = pen.d.label(under, Align::Right, work.as_deref().unwrap_or(""), &name_letters(u));
    let small = 0.86 * u;
    if !who.is_empty() {
        let wide = parts::chip_width(pen.d, who, small);
        let gap = if work.w() > 0.0 { 8.0 * u } else { 0.0 };
        parts::chip(pen.d, work.x0 - gap - wide, under.center()[1], who, color, small);
    }
    if f.generated > 0 {
        // The title's own rate and who makes the rest, over the graph.
        pen.y += 5.0 * u;
        let r = pen.row(20.0);
        let mid = r.center()[1];
        let chip = parts::chip(pen.d, r.x0, mid, &format!("Frame generation {}", factor(f)), BLUE, small);
        let at = Rect::new(chip.x1 + 9.0 * u, r.y0, r.x1, r.y1);
        let native = format!("{} fps native", said(f.native_fps, 0));
        pen.d.label(at, Align::Left, &native, &value_letters(u));
    }
    pen.y += 9.0 * u;
    let r = pen.row(76.0);
    graph(pen.d, r, f, u);
    pen.y += 9.0 * u;
    let warn = matches!((f.max_ms, f.avg_ms), (Some(max), Some(avg)) if max > 2.0 * avg);
    let cells = [
        (said(f.avg_ms, 1), "Avg ms", false),
        (said(f.low1_fps, 0), "1% low fps", false),
        (said(f.low01_fps, 0), "0.1% low fps", false),
        (said(f.min_ms, 1), "Min ms", false),
        (said(f.max_ms, 1), "Max ms", warn),
        (said(f.p99_ms, 1), "99th pct ms", false),
    ];
    for row in cells.chunks(3) {
        let r = pen.row(38.5);
        for (i, (value, name, warn)) in row.iter().enumerate() {
            let x = r.x0 + (r.w() / 3.0 * i as f32).round();
            let color = match value.as_str() {
                "—" => FAINT,
                _ if *warn => YELLOW,
                _ => TEXT,
            };
            pen.d.text(x, r.y0 + 14.0 * u, value, &letters::figure(18.0, u).colored(color));
            pen.d.text(x, r.y0 + 28.5 * u, name, &letters::small(u).colored(SOFT));
        }
    }
    latency(pen, f);
}

/// The scale of the graph: the first of these the frames fit under, milliseconds.
const SCALES: [f32; 14] = [5.0, 10.0, 15.0, 20.0, 30.0, 40.0, 50.0, 70.0, 100.0, 150.0, 200.0, 300.0, 500.0, 1000.0];

/// The top of the graph for these frames: over the longest, but not so far over the mean that one hitch lays the rest
/// flat (a longer one stands at the top).
fn scale(times: &[f32]) -> f32 {
    let mean = times.iter().sum::<f32>() / times.len().max(1) as f32;
    let max = times.iter().copied().fold(0.0, f32::max);
    let top = (max * 1.08).clamp(mean * 1.6, (mean * 4.0).max(0.1));
    SCALES.into_iter().find(|&s| s >= top).unwrap_or(1000.0)
}

fn graph(d: &mut Draw, r: Rect, f: &Frame, u: f32) {
    parts::card(d, r, u);
    if f.times.len() < 2 {
        return;
    }
    let top = scale(&f.times);
    let inner = r.inset(0.0, 5.0 * u);
    let height = |ms: f32| inner.y1 - inner.h() * (ms / top).clamp(0.0, 1.0);
    let note = Style::new(Face::Body, 11.5 * u, FAINT);
    let down = std::f32::consts::FRAC_PI_2;
    // The refresh rate's own frame under the line, where the scale holds it.
    let refresh = f.refresh_hz.filter(|&hz| hz > 1.0 && 1000.0 / hz < top * 0.95);
    let values: Vec<f32> = f.times.iter().map(|ms| ms / top).collect();
    d.clip(r);
    d.graph(inner, &values, Fill::Across(BLUE.alpha(0.38), BLUE.alpha(0.03), down), BLUE, (1.6 * u).max(1.0));
    d.unclip();
    d.text(r.x0 + 8.0 * u, r.y0 + 15.0 * u, &format!("{top:.0} ms"), &note);
    let mut taken = None;
    if let Some(hz) = refresh {
        let y = height(1000.0 / hz).round();
        let word = format!("{hz:.0} Hz");
        let wide = d.width(&word, &note);
        d.dashes(r.x0 + 8.0 * u, r.x1 - wide - 13.0 * u, y, u.max(1.0), 5.0 * u, 4.0 * u, GREEN.alpha(0.5));
        d.text(r.x1 - wide - 8.0 * u, (y + 4.0 * u).min(r.y1 - 3.0 * u), &word, &note.colored(GREEN.mix(SOFT, 0.5)));
        taken = Some(y);
    }
    if let Some(avg) = f.avg_ms.filter(|&ms| ms < top) {
        let y = height(avg).round();
        d.rect(Rect::new(r.x0, y, r.x1, y + u.max(1.0)), 0.0, WHITE.alpha(0.16));
        // Its word above the line, unless the refresh rate's stands there.
        if taken.is_none_or(|t| (t - y).abs() > 14.0 * u) && y - 16.0 * u > r.y0 {
            let wide = d.width("avg", &note);
            d.text(r.x1 - wide - 8.0 * u, y - 5.0 * u, "avg", &note.colored(SOFT));
        }
    }
}

/// The colours of the latency's stages, from the game's step to the card.
fn stage(i: usize) -> Color {
    [BLUE, BLUE.mix(WHITE, 0.45), TEAL, BLUE.mix(WHITE, 0.7), BLUE.mix(NIGHT, 0.55), PURPLE][i % 6]
}

fn latency(pen: &mut Pen, f: &Frame) {
    let (u, total) = (pen.u, f.latency.iter().map(|p| p.size).sum::<f64>());
    if f.latency.is_empty() || total <= 0.0 {
        return;
    }
    pen.y += 1.0 * u;
    let value = f.latency_ms.map_or(format!("{total:.1} ms"), |ms| format!("{ms:.1} ms"));
    pen.line(pen.x, &Line { name: "Latency".into(), value, ..Default::default() }, 18.0);
    pen.y += 3.0 * u;
    let r = pen.row(9.0);
    let of: Vec<(f32, Color)> = f.latency.iter().enumerate().map(|(i, p)| ((p.size / total) as f32, stage(i))).collect();
    parts::parts(pen.d, r, &of, u);
    pen.y += 5.0 * u;
    let r = pen.row(14.0);
    let style = letters::small(u).colored(SOFT);
    // Spread over the column.
    let wide: f32 = f.latency.iter().map(|p| pen.d.width(&p.name, &style) + 11.0 * u).sum();
    let gap = ((r.w() - wide) / (f.latency.len().max(2) - 1) as f32).clamp(4.0 * u, 16.0 * u);
    let (mut x, mid) = (r.x0, r.center()[1]);
    for (i, p) in f.latency.iter().enumerate() {
        pen.d.disc([x + 3.5 * u, mid], 3.5 * u, stage(i));
        x = pen.d.label(Rect::new(x + 11.0 * u, r.y0, r.x1, r.y1), Align::Left, &p.name, &style).x1 + gap;
    }
}

fn processor(pen: &mut Pen, p: &Processor) {
    let u = pen.u;
    pen.heading("CPU", PURPLE, &p.name);
    let r = pen.row(70.0);
    let round = 26.0 * u;
    let y = r.y0 + round;
    for (i, (share, name)) in [(p.process, "Process"), (p.system, "System")].into_iter().enumerate() {
        let c = [r.x0 + round + 2.0 * u + 66.0 * u * i as f32, y];
        parts::ring(pen.d, c, round, share.map(|s| s / 100.0), name, [PURPLE, BLUE][i], u);
    }
    threads(pen.d, Rect::new(r.x0 + 140.0 * u, r.y0, r.x1, r.y0 + 66.0 * u), &p.threads, u);
    pen.y += 4.0 * u;
    if !p.about.is_empty() {
        let r = pen.row(18.0);
        pen.d.label(r, Align::Left, &p.about, &name_letters(u));
    }
    for line in &p.lines {
        pen.line(pen.x, line, 18.0);
    }
}

/// A bar each, sixteen or so in a row.
fn threads(d: &mut Draw, r: Rect, threads: &[f32], u: f32) {
    if threads.is_empty() {
        return;
    }
    let rows = threads.len().div_ceil(16).min(4);
    let each = threads.len().div_ceil(rows);
    let (gap, high) = (4.0 * u, r.h() / rows as f32);
    let wide = r.w() / each as f32;
    for (i, &load) in threads.iter().enumerate() {
        let (x, y) = (r.x0 + wide * (i % each) as f32, r.y0 + high * (i / each) as f32);
        let slot = Rect::new(x, y, x + wide - (0.17 * wide).max(1.0), y + high - gap).snapped();
        d.rect(slot, 2.0 * u, WHITE.alpha(0.07));
        let up = slot.h() * load.clamp(0.0, 1.0);
        if up >= 1.0 {
            let color = if load > 0.85 { ORANGE } else { PURPLE.mix(BLUE, 0.25) };
            d.rect(Rect::new(slot.x0, slot.y1 - up, slot.x1, slot.y1), 2.0 * u, color);
        }
    }
}

fn card(pen: &mut Pen, c: &Card) {
    let u = pen.u;
    pen.heading("GPU", ORANGE, &c.name);
    let (top, round) = (pen.y, 26.0 * u);
    parts::ring(pen.d, [pen.x + round + 2.0 * u, top + round], round, c.load.map(|s| s / 100.0), "Load", ORANGE, u);
    // The lines beside the ring, in the middle of its height where they are fewer.
    let beside = 72.0 * u;
    let high = 18.0;
    pen.y += ((beside - c.lines.len() as f32 * high * u) / 2.0).max(0.0).min(20.0 * u);
    for line in &c.lines {
        pen.line(pen.x + 86.0 * u, line, high);
    }
    pen.y = pen.y.max(top + beside) + 6.0 * u;
    if !c.output.is_empty() {
        let r = pen.row(18.0);
        let left = pen.d.label(r, Align::Left, &c.output, &value_letters(u));
        let room = Rect::new(left.x1 + 10.0 * u, r.y0, r.x1, r.y1);
        pen.d.label(room, Align::Right, &c.upscaler, &value_letters(u).colored(ORANGE.mix(TEXT, 0.35)));
    }
    if !c.about.is_empty() {
        let r = pen.row(18.0);
        pen.d.label(r, Align::Left, &c.about, &name_letters(u));
    }
    if !c.chips.is_empty() {
        let small = 0.86 * u;
        pen.y += 4.0 * u;
        let mut r = pen.row(20.0);
        let mut x = r.x0;
        for (word, on) in &c.chips {
            if x > r.x0 && x + parts::chip_width(pen.d, word, small) > r.x1 {
                pen.y += 4.0 * u;
                (r, x) = (pen.row(20.0), pen.x);
            }
            let color = if *on { TEAL } else { FAINT };
            x = parts::chip(pen.d, x, r.center()[1], word, color, small).x1 + 6.0 * u;
        }
    }
}

/// The colours of what holds the card's memory: from pink over orange and green to purple, in the bar's order.
fn pool(i: usize, of: usize) -> Color {
    const STEPS: [Color; 7] = [PINK, CORAL, ORANGE, YELLOW, GREEN, TEAL, BLUE];
    let at = i as f32 / of.max(2).saturating_sub(1) as f32 * (STEPS.len() - 1) as f32;
    let k = (at as usize).min(STEPS.len() - 2);
    STEPS[k].mix(STEPS[k + 1], at - k as f32)
}

fn memory(pen: &mut Pen, m: &Memory) {
    held(pen, m);
    for line in &m.lines {
        pen.line(pen.x, line, 18.0);
    }
}

/// The two bars, and what holds the card's memory.
fn held(pen: &mut Pen, m: &Memory) {
    let u = pen.u;
    pen.heading("Memory", PINK, "");
    for (line, color) in [(&m.ram, PINK), (&m.vram, ORANGE)] {
        if line.name.is_empty() {
            continue;
        }
        pen.over(&line.name, &line.value);
        let r = pen.row(7.0);
        let share = line.share.unwrap_or(0.0);
        let dim = if line.own.is_some() { color.mix(NIGHT, 0.55) } else { color };
        parts::bar(pen.d, r, share, line.mark, dim, u);
        if let Some(own) = line.own.filter(|&o| r.w() * o >= 1.0) {
            let to = Rect::new(r.x0, r.y0, r.x0 + (r.w() * own.min(1.0)).max(r.h()), r.y1);
            pen.d.rect(to, r.h() / 2.0, color);
        }
        pen.y += 7.0 * u;
    }
    let (total, scale) = m.pools_of;
    if m.pools.is_empty() || total <= 0.0 {
        return;
    }
    pen.over("VRAM held by", &m.pools_text);
    let r = pen.row(10.0);
    let known = m.pools.iter().filter(|p| !p.rest).count();
    let color = |i: usize, p: &Part| if p.rest { FAINT } else { pool(i, known) };
    let of: Vec<(f32, Color)> =
        m.pools.iter().enumerate().map(|(i, p)| ((p.size / scale.max(total)) as f32, color(i, p))).collect();
    parts::parts(pen.d, r, &of, u);
    pen.y += 6.0 * u;
    // The names in two columns, down the first and then the second.
    let rows = m.pools.len().div_ceil(2);
    let (high, gap) = (16.5 * u, 22.0 * u);
    let wide = (pen.w - gap) / 2.0;
    let name = Style::new(Face::Body, 12.5 * u, SOFT);
    let value = Style::new(Face::Strong, 12.5 * u, TEXT);
    for (i, p) in m.pools.iter().enumerate() {
        let r = Rect::at(pen.x + (wide + gap) * (i / rows) as f32, pen.y + high * (i % rows) as f32, wide, high);
        pen.d.disc([r.x0 + 3.5 * u, r.center()[1]], 3.5 * u, color(i, p));
        let size = pen.d.label(r, Align::Right, &p.text, &value);
        pen.d.label(Rect::new(r.x0 + 12.0 * u, r.y0, size.x0 - 6.0 * u, r.y1), Align::Left, &p.name, &name);
    }
    pen.y += high * rows as f32;
}

fn list(pen: &mut Pen, name: &str, accent: Color, lines: &[Line]) {
    if lines.is_empty() {
        return;
    }
    pen.heading(name, accent, "");
    for line in lines {
        pen.line(pen.x, line, 18.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn f3_goes_round_the_four() {
        let mut m = Mode::Off;
        let round: Vec<Mode> = (0..4)
            .map(|_| {
                m = m.next();
                m
            })
            .collect();
        assert_eq!(round, [Mode::Minimal, Mode::Standard, Mode::Full, Mode::Off]);
    }

    fn line(name: &str, value: &str) -> Line {
        Line { name: name.into(), value: value.into(), ..Default::default() }
    }

    fn part(name: &str, size: f64, text: &str) -> Part {
        Part { name: name.into(), size, text: text.into(), rest: name == "Other" }
    }

    /// Figures like a play's, for the eye.
    fn sample(generated: u32) -> Figures {
        let times = (0..150).map(|i| {
            let wave = ((i * 7919 % 101) as f32 / 101.0 - 0.5) * 2.4;
            23.6 + wave + if (38..42).contains(&i) { 9.0 * (i % 2) as f32 - 4.0 } else { 0.0 }
        });
        let gb = 1e9;
        let pools = [
            ("Streamed textures", 3.2, "3.2 GB"),
            ("Buffer objects", 1.9, "1.9 GB"),
            ("Title textures", 1.3, "1.3 GB"),
            ("Render targets", 1.1, "1.1 GB"),
            ("Heap copies", 0.97, "970 MB"),
            ("Ray tracing", 0.585, "585 MB"),
            ("Heaps' free space", 0.466, "466 MB"),
            ("Upscaler", 0.323, "323 MB"),
            ("Upload", 0.21, "210 MB"),
            ("Mip buffers", 0.12, "120 MB"),
            ("Ray masks", 0.09, "90 MB"),
            ("Retired textures", 0.039, "39 MB"),
            ("Other", 1.4, "1.4 GB"),
        ];
        let total: f64 = pools.iter().map(|p| p.1 * gb).sum();
        Figures {
            frame: Frame {
                shown_fps: Some(42.0 * (generated + 1) as f32),
                native_fps: Some(42.0),
                generated,
                generator: "DLSS".into(),
                ms: Some(23.6),
                card_ms: Some(22.5),
                processor_ms: Some(17.1),
                bound: Some(Bound::Card),
                times: times.collect(),
                refresh_hz: Some(240.0),
                avg_ms: Some(25.1),
                low1_fps: Some(16.0),
                low01_fps: None,
                min_ms: Some(16.2),
                max_ms: Some(69.3),
                p99_ms: Some(40.4),
                latency: [("Sim", 14.0), ("Submit", 21.2), ("Present", 0.4), ("Driver", 15.5), ("Queue", 43.4), ("GPU", 25.2)]
                    .map(|(n, ms)| part(n, ms, ""))
                    .to_vec(),
                latency_ms: Some(119.7),
            },
            processor: Processor {
                name: "Ryzen 9 9950X3D2".into(),
                process: Some(31.0),
                system: Some(56.0),
                threads: (0..32).map(|i| if i == 26 { 0.93 } else { 0.2 + (i * 37 % 61) as f32 / 100.0 }).collect(),
                about: "16 cores · 32 threads · L3 96 + 96 MB".into(),
                lines: Vec::new(),
            },
            card: Card {
                name: "GeForce RTX 5090".into(),
                load: Some(99.0),
                lines: vec![
                    line("Clock", "2,565 MHz"),
                    line("Temperature", "60 °C"),
                    line("Power", "298 / 600 W"),
                    line("Fan", "33 %"),
                ],
                about: "32 GB · driver 621.40".into(),
                output: "3840 × 2160".into(),
                upscaler: "DLSS Quality · from 2560 × 1440".into(),
                chips: vec![("Reflex on".into(), true), ("Ray tracing".into(), true), ("Ray reconstruction".into(), true), ("HDR off".into(), false)],
            },
            memory: Memory {
                ram: Line {
                    share: Some(54.7 / 63.7),
                    own: Some(21.0 / 63.7),
                    ..line("RAM", "21.0 GB · commit 26.2 GB · system 54.7 / 63.7 GB")
                },
                vram: Line {
                    share: Some(13.5 / 31.4),
                    own: Some(11.7 / 31.4),
                    mark: Some(30.7 / 31.4),
                    ..line("VRAM", "11.7 GB · budget 30.7 GB · 31.4 GB")
                },
                pools: pools.iter().map(|&(n, s, t)| part(n, s * gb, t)).collect(),
                pools_of: (total, 30.7 * gb),
                pools_text: "11.7 / 30.7 GB".into(),
                lines: Vec::new(),
            },
            loading: vec![
                line("Read from disk", "72.4 MB/s · 257 reads/s"),
                line("Storage requests", "3 running · 0 waiting"),
                line("Textures", "14,302 · 4.4 GB"),
                Line { quiet: true, ..line("Textures to make", "idle") },
                line("Texture heaps", "3.6 / 6.1 GB used"),
                line("Copied to the card", "1.6 MB a frame"),
            ],
            runtime: vec![
                line("Pipelines", "7,757 · all made"),
                line("Compiled by the driver", "55 · 0 now"),
                line("Shader programs", "4,118 · 62 MB"),
                line("Translated", "9,204 · 156 MB · 12 new"),
                line("Draws", "6,120 a frame"),
                Line { warn: true, ..line("Draws left out", "12 a second") },
            ],
            foot: "Adg-Larp-NVIDIA 2026-12-27 · 00:12:56 · frame 35,738".into(),
        }
    }

    /// The room between the title's top row and its minimap.
    fn room([w, h]: [u32; 2]) -> Room {
        let (w, h) = (w as f32, h as f32);
        Room { rect: Rect::new(0.0125 * h, 0.16 * h, w - 0.0125 * h, 0.725 * h) }
    }

    /// The panel stands in its room at every size, whatever is known; one that is not shown draws nothing.
    #[test]
    fn the_panel_stands_in_its_room() {
        let long = Figures {
            processor: Processor { lines: (0..9).map(|_| line("a line", "of threads")).collect(), ..sample(1).processor },
            ..sample(1)
        };
        let sizes = [[1280, 720], [1280, 1024], [1920, 1080], [2560, 1440], [3440, 1440], [5120, 1440], [3840, 2160], [640, 480]];
        for size in sizes {
            let room = room(size);
            for (k, figures) in [Figures::default(), sample(0), sample(1), long.clone()].iter().enumerate() {
                for mode in [Mode::Minimal, Mode::Standard, Mode::Full] {
                    let (d, r) = crate::soft::whole(|| draw(mode, figures, size, room), |(d, _)| d.short());
                    let at = room.rect;
                    assert!(!d.prims.is_empty() && !r.is_empty());
                    assert!(r.x0 >= at.x0 - 1.0 && r.y0 >= at.y0 - 1.0, "{size:?} {mode:?} {k}: {r:?} of {at:?}");
                    assert!(r.x1 <= at.x1 + 1.0 && r.y1 <= at.y1 + 1.0, "{size:?} {mode:?} {k}: {r:?} of {at:?}");
                }
            }
            let (d, r) = draw(Mode::Off, &sample(1), size, room);
            assert!(d.prims.is_empty() && r.is_empty());
        }
    }

    /// Every letter stands within the panel, and nothing of one column in the other.
    #[test]
    fn nothing_stands_outside_the_panel() {
        for size in [[1280, 720], [1920, 1080], [3840, 2160]] {
            for (mode, generated) in [(Mode::Minimal, 0), (Mode::Minimal, 3), (Mode::Standard, 1), (Mode::Full, 1)] {
                let (d, r) = draw(mode, &sample(generated), size, room(size));
                for p in d.prims.iter().filter(|p| p.kind == crate::draw::GLYPH) {
                    let [x0, y0, x1, y1] = p.rect;
                    assert!(x0 >= r.x0 && x1 <= r.x1 && y0 >= r.y0 && y1 <= r.y1, "{size:?} {mode:?}: {:?} of {r:?}", p.rect);
                }
            }
        }
    }

    /// The longest frame stays in the graph, one hitch does not lay the rest flat.
    #[test]
    fn the_graphs_scale_holds_the_frames() {
        assert_eq!(scale(&[16.6; 100]), 30.0);
        assert_eq!(scale(&[23.6, 25.0, 41.0]), 50.0);
        let mut hitch = vec![10.0; 200];
        hitch[7] = 400.0;
        assert_eq!(scale(&hitch), 50.0);
        assert!(scale(&[0.0, 0.0]) > 0.0);
    }

    #[test]
    fn colours_keep_to_the_theme() {
        assert_eq!(pool(0, 12), PINK);
        assert_eq!(pool(11, 12), BLUE);
        assert_eq!(factor(&Frame { generated: 1, generator: "DLSS".into(), ..Default::default() }), "DLSS ×2");
        assert_eq!(said(None, 1), "—");
    }

    /// For the eye: every mode at every size.
    #[cfg(windows)]
    #[test]
    fn the_stats_for_the_eye() {
        if std::env::var_os("LARP_UI_PICTURES").is_none() {
            return;
        }
        for size in [[1280, 720], [1920, 1080], [2560, 1440], [3440, 1440], [3840, 2160], [5120, 1440]] {
            let [w, h] = size;
            for (mode, generated) in [(Mode::Minimal, 0), (Mode::Minimal, 1), (Mode::Standard, 0), (Mode::Full, 1)] {
                let (d, _) = draw(mode, &sample(generated), size, room(size));
                let fg = if generated > 0 { "-fg" } else { "" };
                crate::soft::keep(&format!("stats-{}{fg}-{w}x{h}", mode.name()), &d);
            }
        }
    }
}
