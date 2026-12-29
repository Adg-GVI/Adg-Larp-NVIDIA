//! What a scene is made of: a list of shapes, each drawn over the ones before it.

use std::sync::Arc;

use crate::icon::Icon;
use crate::text::{self, Page, Style};
use crate::theme::Color;

/// A rectangle in pixels, from its left and top to its right and bottom.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect {
    pub x0: f32,
    pub y0: f32,
    pub x1: f32,
    pub y1: f32,
}

impl Rect {
    pub const fn new(x0: f32, y0: f32, x1: f32, y1: f32) -> Rect {
        Rect { x0, y0, x1, y1 }
    }

    /// The rectangle at `x`, `y` with the width and height given.
    pub fn at(x: f32, y: f32, w: f32, h: f32) -> Rect {
        Rect { x0: x, y0: y, x1: x + w, y1: y + h }
    }

    pub fn w(&self) -> f32 {
        self.x1 - self.x0
    }

    pub fn h(&self) -> f32 {
        self.y1 - self.y0
    }

    pub fn center(&self) -> [f32; 2] {
        [(self.x0 + self.x1) / 2.0, (self.y0 + self.y1) / 2.0]
    }

    /// Smaller by `x` at each side and `y` above and below (larger with negatives).
    pub fn inset(&self, x: f32, y: f32) -> Rect {
        Rect { x0: self.x0 + x, y0: self.y0 + y, x1: self.x1 - x, y1: self.y1 - y }
    }

    pub fn moved(&self, x: f32, y: f32) -> Rect {
        Rect { x0: self.x0 + x, y0: self.y0 + y, x1: self.x1 + x, y1: self.y1 + y }
    }

    pub fn has(&self, p: [f32; 2]) -> bool {
        p[0] >= self.x0 && p[0] < self.x1 && p[1] >= self.y0 && p[1] < self.y1
    }

    pub fn cut(&self, o: Rect) -> Rect {
        Rect { x0: self.x0.max(o.x0), y0: self.y0.max(o.y0), x1: self.x1.min(o.x1), y1: self.y1.min(o.y1) }
    }

    pub fn is_empty(&self) -> bool {
        self.x1 <= self.x0 || self.y1 <= self.y0
    }

    /// Its edges on whole pixels.
    pub fn snapped(&self) -> Rect {
        Rect { x0: self.x0.round(), y0: self.y0.round(), x1: self.x1.round(), y1: self.y1.round() }
    }
}

/// How a shape is coloured: one colour, or from the first to the second across it in a direction (radians: 0 to the
/// right, a quarter turn down).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Fill {
    Flat(Color),
    Across(Color, Color, f32),
}

impl From<Color> for Fill {
    fn from(c: Color) -> Fill {
        Fill::Flat(c)
    }
}

impl Fill {
    fn parts(self) -> (Color, Color, f32) {
        match self {
            Fill::Flat(c) => (c, c, 0.0),
            Fill::Across(a, b, angle) => (a, b, angle),
        }
    }
}

/// A rounded box, filled or (with a border) its rim only.
pub const BOX: u32 = 0;
/// A rounded box whose edge fades over `soft` pixels to each side: shadows and glows.
pub const GLOW: u32 = 1;
/// A letter or an icon: its coverage in the page of letters, a pixel to a pixel, from `uv.xy` on.
pub const GLYPH: u32 = 2;
/// A part of a ring `border` thick within `rect`, from the angle `uv.x` over `uv.y` (radians, clockwise from the top),
/// its ends round.
pub const ARC: u32 = 3;
/// A line `border` thick from `uv.xy` to `uv.zw`, its ends round.
pub const LINE: u32 = 4;
/// A strip of a graph: from `uv.x` at its left and `uv.y` at its right (heights in the picture) down to its foot.
pub const AREA: u32 = 5;

/// One shape as the shader reads it (`larp_gpu::overlay::ui`, `struct Prim`): 80 bytes.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Prim {
    pub rect: [f32; 4],
    pub clip: [f32; 4],
    pub uv: [f32; 4],
    pub radius: f32,
    pub border: f32,
    pub soft: f32,
    /// The gradient's direction.
    pub angle: f32,
    /// Its colours, red in the low byte, sRGB, straight alpha.
    pub from: u32,
    pub to: u32,
    pub kind: u32,
    /// Shows that the bytes are all used (the shader reads 80).
    pub zero: u32,
}

/// A scene's shapes, for a picture of [`Draw::size`].
#[derive(Clone)]
pub struct Draw {
    pub size: [u32; 2],
    pub prims: Vec<Prim>,
    /// The page the letters of `prims` are on.
    pub page: Arc<Page>,
    clips: Vec<Rect>,
    fades: Vec<f32>,
}

/// Where a text stands in the space given to it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Align {
    Left,
    Center,
    Right,
}

impl Draw {
    pub fn new(size: [u32; 2]) -> Draw {
        Draw { size, prims: Vec::with_capacity(512), page: text::page(), clips: Vec::new(), fades: Vec::new() }
    }

    /// Whether letters are missing, the page being full: the scene is to be made again (on the new page).
    pub fn short(&self) -> bool {
        self.page.is_full()
    }

    pub fn whole(&self) -> Rect {
        Rect::new(0.0, 0.0, self.size[0] as f32, self.size[1] as f32)
    }

    /// Everything until [`Draw::unclip`] shows within `r` only (and within the clip around it).
    pub fn clip(&mut self, r: Rect) {
        let r = r.cut(self.clipped());
        self.clips.push(r);
    }

    pub fn unclip(&mut self) {
        self.clips.pop();
    }

    fn clipped(&self) -> Rect {
        self.clips.last().copied().unwrap_or_else(|| self.whole())
    }

    /// Everything until [`Draw::unfade`] has its opacity times `by`.
    pub fn fade(&mut self, by: f32) {
        let by = by.clamp(0.0, 1.0) * self.faded();
        self.fades.push(by);
    }

    pub fn unfade(&mut self) {
        self.fades.pop();
    }

    fn faded(&self) -> f32 {
        self.fades.last().copied().unwrap_or(1.0)
    }

    /// A shape, unless nothing of it would show. `reach`: how far past `rect` it draws.
    fn push(&mut self, mut p: Prim, fill: Fill, reach: f32) {
        let clip = self.clipped();
        let r = Rect::new(p.rect[0], p.rect[1], p.rect[2], p.rect[3]).inset(-reach, -reach);
        if clip.is_empty() || r.cut(clip).is_empty() {
            return;
        }
        let (from, to, angle) = fill.parts();
        let by = self.faded();
        let (from, to) = (from.times(by), to.times(by));
        if from.0[3] == 0 && to.0[3] == 0 {
            return;
        }
        p.clip = [clip.x0, clip.y0, clip.x1, clip.y1];
        (p.from, p.to, p.angle) = (from.bits(), to.bits(), angle);
        self.prims.push(p);
    }

    /// A box, its corners rounded by `radius`.
    pub fn rect(&mut self, r: Rect, radius: f32, fill: impl Into<Fill>) {
        let radius = radius.min(r.w() / 2.0).min(r.h() / 2.0).max(0.0);
        self.push(Prim { rect: [r.x0, r.y0, r.x1, r.y1], radius, kind: BOX, ..Default::default() }, fill.into(), 1.0);
    }

    /// A box's rim, `width` thick, inside its edge.
    pub fn stroke(&mut self, r: Rect, radius: f32, width: f32, fill: impl Into<Fill>) {
        let radius = radius.min(r.w() / 2.0).min(r.h() / 2.0).max(0.0);
        let p = Prim { rect: [r.x0, r.y0, r.x1, r.y1], radius, border: width, kind: BOX, ..Default::default() };
        self.push(p, fill.into(), 1.0);
    }

    /// A box whose edge fades over `soft` pixels: a shadow under something, or a glow around it.
    pub fn glow(&mut self, r: Rect, radius: f32, soft: f32, fill: impl Into<Fill>) {
        let radius = radius.min(r.w() / 2.0).min(r.h() / 2.0).max(0.0);
        let p = Prim { rect: [r.x0, r.y0, r.x1, r.y1], radius, soft: soft.max(0.5), kind: GLOW, ..Default::default() };
        self.push(p, fill.into(), soft + 1.0);
    }

    /// A disc.
    pub fn disc(&mut self, center: [f32; 2], radius: f32, fill: impl Into<Fill>) {
        let r = Rect::new(center[0] - radius, center[1] - radius, center[0] + radius, center[1] + radius);
        self.rect(r, radius, fill);
    }

    /// The part `sweep` of a ring (0 to 1, clockwise from `start`, 0 the top), `width` thick, its outer radius `radius`.
    pub fn arc(&mut self, center: [f32; 2], radius: f32, width: f32, start: f32, sweep: f32, fill: impl Into<Fill>) {
        let sweep = sweep.clamp(0.0, 1.0);
        if sweep <= 0.0 {
            return;
        }
        let tau = std::f32::consts::TAU;
        let p = Prim {
            rect: [center[0] - radius, center[1] - radius, center[0] + radius, center[1] + radius],
            uv: [start * tau, sweep * tau, 0.0, 0.0],
            border: width,
            kind: ARC,
            ..Default::default()
        };
        self.push(p, fill.into(), 1.0);
    }

    /// A line with round ends.
    pub fn line(&mut self, a: [f32; 2], b: [f32; 2], width: f32, fill: impl Into<Fill>) {
        let half = width / 2.0;
        let p = Prim {
            rect: [a[0].min(b[0]) - half, a[1].min(b[1]) - half, a[0].max(b[0]) + half, a[1].max(b[1]) + half],
            uv: [a[0], a[1], b[0], b[1]],
            border: width,
            kind: LINE,
            ..Default::default()
        };
        self.push(p, fill.into(), 1.0);
    }

    /// A dashed line from left to right.
    pub fn dashes(&mut self, x0: f32, x1: f32, y: f32, width: f32, dash: f32, gap: f32, fill: impl Into<Fill>) {
        let fill = fill.into();
        let mut x = x0;
        while x < x1 {
            self.rect(Rect::new(x, y - width / 2.0, (x + dash).min(x1), y + width / 2.0), 0.0, fill);
            x += dash + gap;
        }
    }

    /// A graph over `r`, filled down to its foot, with a line `width` thick along it: `values` from 0 (the foot) to 1,
    /// evenly spaced from the left edge to the right.
    pub fn graph(&mut self, r: Rect, values: &[f32], fill: impl Into<Fill>, line: Color, width: f32) {
        if values.len() < 2 || r.is_empty() {
            return;
        }
        let fill = fill.into();
        let step = r.w() / (values.len() - 1) as f32;
        let at = |i: usize| [r.x0 + step * i as f32, r.y1 - r.h() * values[i].clamp(0.0, 1.0)];
        for i in 1..values.len() {
            let (a, b) = (at(i - 1), at(i));
            let p = Prim {
                rect: [a[0], r.y0, b[0], r.y1],
                uv: [a[1], b[1], 0.0, 0.0],
                kind: AREA,
                ..Default::default()
            };
            self.push(p, fill, 0.0);
        }
        if width > 0.0 {
            for i in 1..values.len() {
                self.line(at(i - 1), at(i), width, line);
            }
        }
    }

    /// The width of `text` in `style`.
    pub fn width(&self, text: &str, style: &Style) -> f32 {
        text::width(text, style)
    }

    /// `text` with its left end at `x` and its letters standing on `baseline`; returns where it ends.
    pub fn text(&mut self, x: f32, baseline: f32, text: &str, style: &Style) -> f32 {
        let baseline = baseline.round();
        let mut found = Vec::new();
        let end = text::lay(text, style, x, baseline, &self.page, &mut found);
        for (rect, uv) in found {
            let p = Prim { rect, uv: [uv[0], uv[1], 0.0, 0.0], kind: GLYPH, ..Default::default() };
            self.push(p, Fill::Flat(style.color), 0.0);
        }
        end
    }

    /// `text` in `r`, its capitals in the middle of its height; cut short with "…" where it does not fit.
    /// Returns the rectangle it takes.
    pub fn label(&mut self, r: Rect, align: Align, text: &str, style: &Style) -> Rect {
        let cut;
        let mut text = text;
        let mut w = text::width(text, style);
        if w > r.w() + 0.5 {
            cut = text::cut(text, style, r.w());
            text = &cut;
            w = text::width(text, style);
        }
        let x = match align {
            Align::Left => r.x0,
            Align::Center => r.x0 + (r.w() - w) / 2.0,
            Align::Right => r.x1 - w,
        };
        let cap = text::cap(style);
        let baseline = (r.y0 + r.h() / 2.0 + cap / 2.0).round();
        self.text(x, baseline, text, style);
        Rect::new(x, baseline - cap, x + w, baseline)
    }

    /// `text` over as many rows as it needs within `width` (at most `rows`, the last cut short), the first row's
    /// letters on `baseline`, `leading` from row to row. Returns the last row's baseline.
    pub fn paragraph(&mut self, x: f32, baseline: f32, width: f32, leading: f32, rows: usize, text: &str, style: &Style) -> f32 {
        let all = text::wrap(text, style, width);
        let mut y = baseline;
        for (i, row) in all.iter().enumerate().take(rows) {
            y = baseline + leading * i as f32;
            if i + 1 == rows && all.len() > rows {
                let rest = all[i..].join(" ");
                self.text(x, y, &text::cut(&rest, style, width), style);
            } else {
                self.text(x, y, row, style);
            }
        }
        y
    }

    /// An icon `size` pixels square around `center`.
    pub fn icon(&mut self, icon: Icon, center: [f32; 2], size: f32, color: Color) {
        let size = size.round().max(4.0);
        let Some((uv, [w, h])) = self.page.icon(icon, size as u32) else { return };
        let (x, y) = ((center[0] - size / 2.0).round(), (center[1] - size / 2.0).round());
        let p = Prim { rect: [x, y, x + w, y + h], uv: [uv[0], uv[1], 0.0, 0.0], kind: GLYPH, ..Default::default() };
        self.push(p, Fill::Flat(color), 0.0);
    }
}
