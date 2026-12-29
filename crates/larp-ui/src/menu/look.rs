//! How the F10 menu looks and moves (docs/topics/ui.md "The menu"): the ground, the tabs, the list, the details, the
//! foot, and what lies over them. The tabs, the list and the keys' hints are `side`'s too.

use super::emblem;
use super::*;
use crate::draw::{Align, Prim};
use crate::parts::{self, Push, letters};
use crate::text;
use crate::theme::*;
use crate::{Face, Fill, Style};

/// The heights of a list's parts, in its menu's unit.
pub(super) struct Heights {
    pub(super) row: f32,
    /// A row with a second line, and the page's main one.
    pub(super) two: f32,
    pub(super) main: f32,
    /// Between two rows.
    pub(super) gap: f32,
    pub(super) heading: f32,
    /// Before a heading, with the gap.
    pub(super) before: f32,
}

impl Heights {
    /// From one row to the next: what a step of the wheel counts in.
    pub(super) const fn pitch(&self) -> f32 {
        self.row + self.gap
    }
}

pub(super) const HEIGHTS: Heights = Heights { row: 50.0, two: 63.0, main: 78.0, gap: 6.0, heading: 31.0, before: 14.0 };
/// The page's name and the line under it.
const HEAD: f32 = 92.0;
/// The list draws this far past its rows, for their glow.
pub(super) const RIM: [f32; 2] = [12.0, 8.0];
/// How far a row that belongs to the one above it is set in.
const UNDER: f32 = 40.0;
/// The rows fade out over this at an end where more follow.
const SOFT_EDGE: f32 = 36.0;

/// The menu's unit in pixels: a fifth larger than the scenes' own, read from a sofa; its smallest letters (12.5 units)
/// stay 12 pixels on a picture of 720 rows, and less only where the whole menu would not fit.
pub(super) fn scale(size: [u32; 2]) -> f32 {
    let (w, h) = (size[0] as f32, size[1] as f32);
    (unit(size) * 1.2).max(0.96).min(w / 1000.0).min(h / 640.0).max(0.3)
}

/// A value on its way to where it belongs.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct Move {
    at: f32,
    to: f32,
}

impl Move {
    /// Goes on towards `to`, `dt` seconds; there once it is nearer than `near`. A goal that is new is set out for only
    /// now: the time before was spent standing still.
    fn go(&mut self, to: f32, dt: f32, speed: f32, near: f32) -> f32 {
        let dt = if self.to == to { dt } else { dt.min(1.0 / 60.0) };
        self.to = to;
        self.at = ease(self.at, to, dt, speed);
        if (self.at - to).abs() < near {
            self.at = to;
        }
        self.at
    }

    fn set(&mut self, to: f32) {
        *self = Move { at: to, to };
    }

    fn still(&self) -> bool {
        self.at == self.to
    }
}

/// What moves in the menu, kept from one draw to the next.
#[derive(Default)]
pub(super) struct Motion {
    /// Drawn before: the next draw goes on from there. Not: the menu opens.
    pub(super) begun: bool,
    size: [u32; 2],
    k: f32,
    page: Page,
    cursor: usize,
    /// From one row to the next, in the menu's unit.
    pub(super) pitch: f32,
    /// The height of the list in view, and of its content beyond it.
    port: f32,
    most: f32,
    /// 0 to 1: the menu as it opens, a page as it comes in (from the right with 1, from the left with -1).
    open: Move,
    turn: Move,
    pub(super) from: f32,
    /// The current tab's line, its left and right end from the strip's left.
    pub(super) tab: [Move; 2],
    /// The list's top, and the marker's top and height within it, in pixels.
    top: Move,
    mark: [Move; 2],
    /// Each row's switch or slider, 0 to 1.
    knobs: Vec<Move>,
    /// The question, the opened values and their list's top, the note.
    asked: bool,
    dialog: Move,
    listed: bool,
    values: Move,
    values_top: Move,
    said: Option<(String, Tone)>,
    note: Move,
    /// The emblem, out of the way of a long text.
    emblem: Move,
    /// Seconds, for what pulses.
    clock: f32,
    /// The texts of the last draw's topmost layer, for the tests.
    #[cfg(test)]
    pub(super) texts: Vec<(Rect, String, f32)>,
    #[cfg(test)]
    pub(super) list: Rect,
}

impl Motion {
    pub(super) fn moving(&self) -> bool {
        let one = [self.open, self.turn, self.tab[0], self.tab[1], self.top, self.mark[0], self.mark[1]];
        let two = [self.dialog, self.values, self.values_top, self.note, self.emblem];
        one.iter().chain(&two).chain(&self.knobs).any(|m| !m.still())
    }

    /// Where the list's top is going, in the menu's units.
    pub(super) fn top(&self) -> f32 {
        if self.k > 0.0 { self.top.to / self.k } else { 0.0 }
    }

    /// The list's top, in the menu's units, with the part of it at `share` of its length in the middle.
    pub(super) fn part(&self, share: f32) -> f32 {
        if self.k > 0.0 { ((self.most + self.port) * share - self.port / 2.0) / self.k } else { 0.0 }
    }
}

/// Where the menu's parts stand.
struct Frame {
    /// The tabs, the page's name, the list, the details, the foot.
    bar: Rect,
    head: Rect,
    list: Rect,
    about: Rect,
    foot: Rect,
}

fn frame(size: [u32; 2], k: f32) -> Frame {
    let px = |v: f32| (v * k).round();
    let (w, h) = (size[0] as f32, size[1] as f32);
    let side = px(40.0).max((w * 0.035).round());
    let wide = (w - 2.0 * side).min(px(1320.0));
    let x0 = ((w - wide) / 2.0).round();
    let x1 = x0 + wide;
    // A low picture gives its rows what the edges and the page's name can spare.
    let tall = h / k;
    let roomy = ((tall - 750.0) / 150.0).clamp(0.0, 1.0);
    let edge = px((tall * (0.024 + 0.010 * roomy)).clamp(10.0, 40.0));
    let bar = Rect::new(x0, edge, x1, edge + px(50.0));
    let head = Rect::new(x0, bar.y1, x1, bar.y1 + px(HEAD - 12.0 * (1.0 - roomy)));
    let foot = Rect::new(x0, h - edge - px(60.0), x1, h - edge);
    let list = Rect::new(x0, head.y1 + px(6.0), x0 + ((wide - px(36.0)) * 0.6).round(), foot.y0 - px(20.0));
    let about = Rect::new(list.x1 + px(36.0), list.y0, x1, list.y1);
    Frame { bar, head, list, about, foot }
}

/// The list being filled, with what every part of the menu needs at hand.
pub(super) struct Paint {
    pub(super) d: Draw,
    pub(super) k: f32,
    device: Device,
    /// `None` too while something lies over what is drawn.
    pointer: Option<[f32; 2]>,
    pub(super) hits: Vec<Hit>,
    /// Hits and the pointer's light only within this.
    within: Rect,
    /// Whether what is drawn gives hits (not a row drawn again under the opened list of its values).
    live: bool,
    #[cfg(test)]
    pub(super) texts: Vec<(Rect, String, f32)>,
}

impl Paint {
    pub(super) fn new(size: [u32; 2], k: f32, device: Device, pointer: Option<[f32; 2]>) -> Paint {
        let d = Draw::new(size);
        Paint {
            k,
            device,
            pointer,
            hits: Vec::with_capacity(96),
            within: d.whole(),
            d,
            live: true,
            #[cfg(test)]
            texts: Vec::new(),
        }
    }

    pub(super) fn px(&self, v: f32) -> f32 {
        (v * self.k).round()
    }

    pub(super) fn over(&self, r: Rect) -> bool {
        self.pointer.is_some_and(|p| r.cut(self.within).has(p))
    }

    fn hit(&mut self, r: Rect, what: Hot) {
        let r = r.cut(self.within);
        if self.live && !r.is_empty() {
            self.hits.push(Hit { rect: r, what });
        }
    }

    /// Something is drawn over all there is: only its own places count from here on.
    fn cover(&mut self, dark: f32) {
        self.hits.clear();
        self.within = self.d.whole();
        self.d.rect(self.d.whole(), 0.0, NIGHT.alpha(dark));
        #[cfg(test)]
        self.texts.clear();
    }

    pub(super) fn noted(&mut self, r: Rect, text: &str, px: f32) {
        let _ = (r, text, px);
        #[cfg(test)]
        if self.live && !text.is_empty() && !r.cut(self.within).is_empty() {
            self.texts.push((r.cut(self.within), text.to_owned(), px));
        }
    }

    pub(super) fn label(&mut self, r: Rect, align: Align, text: &str, style: &Style) -> Rect {
        let at = self.d.label(r, align, text, style);
        self.noted(at, text, style.px);
        at
    }

    /// A text over rows, the first one's baseline at `y`; the last one's baseline.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn rows(&mut self, x: f32, y: f32, width: f32, leading: f32, most: usize, text: &str, style: &Style) -> f32 {
        let end = self.d.paragraph(x, y, width, leading, most, text, style);
        self.noted(Rect::new(x, y - text::cap(style), x + width, end), text, style.px);
        end
    }

    /// The caps one after another from `x`; where they end.
    fn caps(&mut self, mut x: f32, mid: f32, caps: &[Cap]) -> f32 {
        for (i, c) in caps.iter().enumerate() {
            if i > 0 {
                x += self.px(5.0);
            }
            x = parts::cap(&mut self.d, x, mid, c, self.device, self.k);
        }
        x
    }

    fn caps_width(&self, caps: &[Cap]) -> f32 {
        let gaps = self.px(5.0) * caps.len().saturating_sub(1) as f32;
        caps.iter().map(|c| parts::cap_width(&self.d, c, self.k)).sum::<f32>() + gaps
    }
}

/// `style`, smaller where `text` does not fit into `room` with it, but no smaller than the smallest letters.
fn fitted(text: &str, style: Style, room: f32, k: f32) -> Style {
    let wide = text::width(text, &style);
    if wide <= room { style } else { Style { px: (style.px * room / wide * 0.98).max(12.5 * k), ..style } }
}

fn value_letters(k: f32) -> Style {
    Style::new(Face::Strong, 15.5 * k, TEXT)
}

/// A page: its tab, the page above it, its name.
pub(super) type Page = (usize, Option<String>, String);

/// What a draw finds changed since the last one, and how far the menu and its page have come in.
pub(super) struct Begun {
    pub(super) changed: Changed,
    /// The menu opens with this draw, or for a picture of another size.
    pub(super) resized: bool,
    pub(super) open: f32,
    pub(super) turn: f32,
}

/// A draw begins, of `page` with the cursor on row `cursor`, `dt` seconds after the last one.
pub(super) fn begin(scene: &mut Scene, page: Page, cursor: usize, size: [u32; 2], k: f32, dt: f32) -> Begun {
    let m = &mut scene.motion;
    let first = !m.begun;
    if first {
        m.open.set(0.0);
        m.note.set(0.0);
        (m.asked, m.listed, m.said) = (false, false, None);
    }
    let turned = first || page != m.page;
    if turned {
        let deep = |p: &Page| (p.0, usize::from(p.1.is_some()));
        m.from = if deep(&page) >= deep(&m.page) { 1.0 } else { -1.0 };
        m.turn.set(if first { 1.0 } else { 0.0 });
        m.page = page;
    }
    let resized = first || m.size != size;
    let changed = Changed { turned: turned || resized, cursor: turned || cursor != m.cursor };
    if changed.cursor {
        scene.scrolled = None;
    }
    (m.begun, m.size, m.k, m.cursor) = (true, size, k, cursor);
    let open = m.open.go(1.0, dt, 11.0, 0.004);
    let turn = m.turn.go(1.0, dt, 13.0, 0.004);
    m.clock = (m.clock + dt.min(0.1)) % 1000.0;
    Begun { changed, resized, open, turn }
}

/// The menu for one picture; `scene.motion` goes on by `dt` seconds.
pub(super) fn draw(scene: &mut Scene, view: &View, size: [u32; 2], dt: f32, pointer: Option<[f32; 2]>) -> Drawn {
    let dt = dt.max(0.0).min(10.0);
    let k = scale(size);
    let mut p = Paint::new(size, k, view.device, pointer.filter(|_| view.dialog.is_none() && view.values.is_none()));
    let mut f = frame(size, k);
    let places = places(&view.rows, &HEIGHTS, k);

    let now = begin(scene, (view.tab, view.crumb.clone(), view.title.clone()), view.cursor, size, k, dt);
    let Begun { open, turn, resized, .. } = now;
    let m = &mut scene.motion;

    p.d.fade(open);
    ground(&mut p.d, view.at_start);
    // It comes up a little as it opens, and a page in from its side.
    let up = p.px((1.0 - open) * 18.0);
    let side = p.px((1.0 - turn) * 26.0 * m.from);
    f.bar = f.bar.moved(0.0, -up);
    f.foot = f.foot.moved(0.0, up.min(size[1] as f32 - f.foot.y1));
    for r in [&mut f.head, &mut f.list, &mut f.about] {
        *r = r.moved(side, up);
    }
    tabs(&mut p, f.bar, view, m, resized, dt);
    p.d.fade(turn);
    head(&mut p, f.head, view);
    let of = Listed { rows: &view.rows, cursor: view.cursor, opened: view.values.is_some(), pitch: HEIGHTS.pitch() };
    let picked = list(&mut p, f.list, &of, &places, m, &mut scene.scrolled, now.changed, pointer, dt);
    about(&mut p, f.about, view, m, resized, dt);
    p.d.unfade();
    foot(&mut p, f.foot, view);
    note(&mut p, f.about, view, m, dt);
    match &view.values {
        Some(v) => {
            p.pointer = pointer.filter(|_| view.dialog.is_none());
            values(&mut p, f.list, picked, view, v, m, dt);
        }
        None => {
            m.listed = false;
            m.values.set(0.0);
            m.values_top.set(0.0);
        }
    }
    match &view.dialog {
        Some(q) => {
            if !m.asked {
                m.dialog.set(0.0);
                m.asked = true;
            }
            let a = m.dialog.go(1.0, dt, 16.0, 0.004);
            p.pointer = pointer;
            dialog(&mut p, q, a);
        }
        None => {
            m.asked = false;
            m.dialog.set(0.0);
        }
    }
    p.d.unfade();
    let waits = view.rows.iter().any(|r| matches!(r.control, Control::Keys { waiting: true, .. }));
    #[cfg(test)]
    {
        m.texts = p.texts;
        m.list = f.list;
    }
    Drawn { scene: p.d, hits: p.hits, moving: m.moving() || waits }
}

/// The night over the game's picture, with the last light low in it.
fn ground(d: &mut Draw, at_start: bool) {
    let all = d.whole();
    let (w, h) = (all.w(), all.h());
    let night = if at_start {
        Fill::Across(NIGHT.alpha(0.96), DUSK.alpha(0.55), 0.0)
    } else {
        Fill::Across(NIGHT.alpha(0.95), DUSK.alpha(0.9), 1.1)
    };
    d.rect(all, 0.0, night);
    d.rect(Rect::new(0.0, 0.0, w, h * 0.3), 0.0, Fill::Across(NIGHT.alpha(0.55), NIGHT.alpha(0.0), std::f32::consts::FRAC_PI_2));
    let low = Rect::new(-w * 0.2, h * 0.93, w * 1.2, h * 1.4);
    d.glow(low, 0.0, h * 0.42, PURPLE.mix(PINK, 0.7).alpha(0.30));
    d.glow(Rect { y0: h * 1.01, ..low }, 0.0, h * 0.24, ORANGE.mix(PINK, 0.25).alpha(0.55));
}

/// The word mark, and the tabs.
fn tabs(p: &mut Paint, r: Rect, view: &View, m: &mut Motion, resized: bool, dt: f32) {
    let k = p.k;
    let mid = r.center()[1] - p.px(2.0);
    let mark = Rect::at(r.x0, mid - p.px(17.0), p.px(34.0), p.px(34.0));
    p.d.rect(mark, 10.0 * k, Fill::Across(PINK, ORANGE, 0.8));
    p.d.icon(Icon::Palm, mark.center(), 24.0 * k, WHITE);
    let name = Style::new(Face::Display, 23.0 * k, TEXT).spaced(0.08);
    let word = p.label(Rect::new(mark.x1 + p.px(11.0), r.y0, r.x1, mid * 2.0 - r.y0), Align::Left, "LARP", &name);
    let all = Strip {
        tabs: view.tabs.iter().map(|t| (t.name.as_str(), Some(t.icon), t.changed)).collect(),
        tab: view.tab,
        letters: 19.0,
        // Closer together, then the names of the others left out.
        room: &[(20.0, true), (12.0, true), (12.0, false), (6.0, false)],
        from: word.x1 + p.px(30.0),
    };
    strip(p, r, &all, &mut m.tab, resized, dt);
}

/// The tabs of a menu.
pub(super) struct Strip<'a> {
    /// Each one's name, its sign, whether a change waits on it.
    pub(super) tabs: Vec<(&'a str, Option<Icon>, bool)>,
    pub(super) tab: usize,
    /// The names' size.
    pub(super) letters: f32,
    /// The room at each side of a tab, and whether all have their names or only the current one: the first that fits.
    pub(super) room: &'a [(f32, bool)],
    /// No tab stands left of this.
    pub(super) from: f32,
}

/// The tabs between the keys that turn them, in the middle of `r`; the line under the current one is `line`,
/// from `r`'s left.
pub(super) fn strip(p: &mut Paint, r: Rect, s: &Strip, line: &mut [Move; 2], resized: bool, dt: f32) {
    let k = p.k;
    let mid = r.center()[1] - p.px(2.0);
    p.d.rect(Rect::new(r.x0, r.y1 - 1.0, r.x1, r.y1), 0.0, WHITE.alpha(0.1));
    let count = s.tabs.len();
    if count == 0 {
        return;
    }
    let tab = s.tab.min(count - 1);
    let style = Style::new(Face::Title, s.letters * k, SOFT).spaced(0.06);
    let names: Vec<String> = s.tabs.iter().map(|t| t.0.to_uppercase()).collect();
    let widths: Vec<f32> = names.iter().map(|n| text::width(n, &style)).collect();
    let turn = if p.device == Device::Keyboard {
        [Cap::Key("Q".to_owned()), Cap::Key("E".to_owned())]
    } else {
        [Cap::Pad(PadKey::Lb), Cap::Pad(PadKey::Rb)]
    };
    let ends = turn.each_ref().map(|c| parts::cap_width(&p.d, c, k) + p.px(12.0));
    let free = r.x1 - s.from;
    let (icon, gap) = (p.px(20.0), p.px(9.0));
    // A sign's width with the gap after it.
    let sign = |i: usize| if s.tabs[i].1.is_some() { [icon, gap] } else { [0.0; 2] };
    let wide = |pad: f32, all: bool| -> Vec<f32> {
        let of = |(i, w): (usize, &f32)| (2.0 * pad + sign(i)[0] + if all || i == tab { sign(i)[1] + w } else { 0.0 }).round();
        widths.iter().enumerate().map(of).collect()
    };
    let (mut pad, mut each) = (0.0, Vec::new());
    for &(by, all) in s.room {
        pad = p.px(by);
        each = wide(pad, all);
        if each.iter().sum::<f32>() + ends[0] + ends[1] <= free {
            break;
        }
    }
    let total = each.iter().sum::<f32>() + ends[0] + ends[1];
    // In the middle, or where that is too near what stands at the left, of what it leaves.
    let middle = (r.x0 + r.x1 - total) / 2.0;
    let mut x = if middle >= s.from { middle } else { s.from + ((free - total) / 2.0).max(0.0) }.round();
    let start = x;
    x += ends[0];
    for (i, (&(_, of, changed), name)) in s.tabs.iter().zip(&names).enumerate() {
        let at = Rect::new(x, r.y0, x + each[i], r.y1);
        x = at.x1;
        let (now, lit) = (i == tab, p.over(at));
        if lit && !now {
            p.d.rect(at.inset(p.px(3.0), p.px(5.0)), 9.0 * k, WHITE.alpha(0.07));
        }
        let color = if now || lit { TEXT } else { SOFT };
        if let Some(of) = of {
            p.d.icon(of, [at.x0 + pad + icon / 2.0, mid], icon, if now { PINK.mix(ORANGE, 0.35) } else { color });
        }
        let [lead, gap] = sign(i);
        let mut end = at.x0 + pad + lead;
        if at.w() > 2.0 * pad + lead + 1.0 {
            let room = Rect::new(end + gap, r.y0, at.x1, mid * 2.0 - r.y0);
            end = p.label(room, Align::Left, name, &style.colored(color)).x1;
        }
        if changed {
            let at = [end + p.px(6.0), mid - p.px(8.0)];
            dot(&mut p.d, at, k);
        }
        p.hit(at, Hot::Tab(i));
        if now {
            let to = [at.x0 + pad * 0.5 - r.x0, at.x1 - pad * 0.5 - r.x0];
            for (m, to) in line.iter_mut().zip(to) {
                if resized { m.set(to) } else { _ = m.go(to, dt, 17.0, 0.3) }
            }
        }
    }
    let line = Rect::new((r.x0 + line[0].at).round(), r.y1 - p.px(3.0), (r.x0 + line[1].at).round(), r.y1);
    p.d.glow(line, 2.0 * k, 9.0 * k, PINK.alpha(0.7));
    p.d.rect(line, 1.5 * k, parts::sunset());
    // Its keys turn the page for the mouse too.
    let (before, after) = ((tab + count - 1) % count, (tab + 1) % count);
    for (cap, x0, x1, to) in [(&turn[0], start, start + ends[0], before), (&turn[1], x, x + ends[1], after)] {
        let r = Rect::new(x0, r.y0, x1, r.y1);
        let at = if x0 == start { x0 } else { x1 - parts::cap_width(&p.d, cap, k) };
        if p.over(r) {
            p.d.glow(Rect::at(at, mid - p.px(10.0), parts::cap_width(&p.d, cap, k), p.px(20.0)), 6.0 * k, 8.0 * k, WHITE.alpha(0.3));
        }
        parts::cap(&mut p.d, at, mid, cap, p.device, k);
        p.hit(r, Hot::Tab(to));
    }
}

/// The mark of a change that waits.
fn dot(d: &mut Draw, at: [f32; 2], k: f32) {
    d.glow(Rect::at(at[0] - 3.0 * k, at[1] - 3.0 * k, 6.0 * k, 6.0 * k), 3.0 * k, 5.0 * k, YELLOW.alpha(0.5));
    d.disc(at, 3.5 * k, YELLOW);
}

/// The page's name, after the page above it, and a line about it.
fn head(p: &mut Paint, r: Rect, view: &View) {
    let k = p.k;
    let style = letters::title(k);
    let top = r.y1 - p.px(HEAD);
    let line = Rect::new(r.x0, top + p.px(22.0), r.x1, top + p.px(58.0));
    let mid = line.center()[1];
    let mut x = line.x0;
    if let Some(above) = &view.crumb {
        let wide = text::width(above, &style);
        let hot = Rect::new(x - p.px(8.0), line.y0 - p.px(2.0), x + wide + p.px(8.0), line.y1 + p.px(2.0));
        let lit = p.over(hot);
        if lit {
            p.d.rect(hot, 9.0 * k, WHITE.alpha(0.08));
        }
        x = p.label(Rect { x0: x, ..line }, Align::Left, above, &style.colored(if lit { TEXT } else { FAINT })).x1;
        p.d.icon(Icon::Right, [x + p.px(19.0), mid], 20.0 * k, FAINT);
        p.hit(hot, Hot::Crumb);
        x += p.px(38.0);
    }
    p.label(Rect { x0: x, ..line }, Align::Left, &view.title, &style);
    let under = Rect::new(r.x0, top + p.px(62.0), r.x1, top + p.px(86.0));
    p.label(under, Align::Left, &view.subtitle, &letters::body(k));
}

/// A row's place in the list's content.
pub(super) struct Place {
    /// The top of its heading, or its own.
    from: f32,
    y0: f32,
    y1: f32,
}

/// Every row's place, and the content's height.
pub(super) fn places(rows: &[Row], of: &Heights, k: f32) -> (Vec<Place>, f32) {
    let px = |v: f32| (v * k).round();
    let mut y = px(RIM[1]);
    let mut all = Vec::with_capacity(rows.len());
    for (i, row) in rows.iter().enumerate() {
        if row.section.is_some() && i > 0 {
            y += px(of.before);
        }
        let from = y;
        if row.section.as_ref().is_some_and(|name| !name.is_empty()) {
            y += px(of.heading);
        }
        let high = match row.control {
            Control::Primary => of.main,
            _ if row.sub.is_empty() => of.row,
            _ => of.two,
        };
        all.push(Place { from, y0: y, y1: y + px(high) });
        y += px(high) + px(of.gap);
    }
    let end = all.last().map_or(0.0, |r| r.y1 + px(RIM[1]));
    (all, end)
}

/// What is new with this draw: the whole page (or the picture's size), the row the cursor is on.
#[derive(Clone, Copy)]
pub(super) struct Changed {
    pub(super) turned: bool,
    pub(super) cursor: bool,
}

/// What the list is of.
pub(super) struct Listed<'a> {
    pub(super) rows: &'a [Row],
    pub(super) cursor: usize,
    /// The picked row's values are opened over it.
    pub(super) opened: bool,
    /// From one row to the next, in the menu's unit.
    pub(super) pitch: f32,
}

/// The list; the picked row's place in the picture.
#[allow(clippy::too_many_arguments)]
pub(super) fn list(
    p: &mut Paint,
    r: Rect,
    of: &Listed,
    (places, end): &(Vec<Place>, f32),
    m: &mut Motion,
    scrolled: &mut Option<f32>,
    changed: Changed,
    pointer: Option<[f32; 2]>,
    dt: f32,
) -> Rect {
    let k = p.k;
    let port = r.inset(-p.px(RIM[0]), -p.px(RIM[1]));
    let most = (end - port.h()).max(0.0);
    m.pitch = of.pitch;
    let cursor = of.cursor.min(places.len().saturating_sub(1));
    let Some(now) = places.get(cursor) else {
        (m.port, m.most) = (port.h(), 0.0);
        m.top.set(0.0);
        m.mark.iter_mut().for_each(|m| m.set(0.0));
        m.knobs.clear();
        *scrolled = None;
        return r;
    };

    // The list's top: by hand, or so that the picked row stands in view with a row's room to either side. Under the
    // mouse the rows stand still: they would run away from it.
    let resized = m.port != port.h();
    let mut top = if changed.turned { 0.0 } else { m.top.to };
    let by_mouse = pointer.is_some_and(|q| port.has(q)) && now.y1 > top + p.px(20.0) && now.y0 < top + port.h() - p.px(20.0);
    if of.opened {
        *scrolled = None;
    }
    if let Some(s) = *scrolled {
        top = s * k;
    } else if changed.turned || resized || of.opened || (changed.cursor && !by_mouse) {
        let room = p.px(of.pitch).min(((port.h() - (now.y1 - now.y0)) / 2.0).max(0.0).floor());
        top = top.max(now.y1 + room - port.h()).min((now.y0 - room).min(now.from - p.px(RIM[1])));
    }
    top = top.max(0.0).min(most).round();
    if let Some(s) = scrolled {
        *s = top / k;
    }
    (m.port, m.most) = (port.h(), most);
    let mark = [now.y0, now.y1 - now.y0];
    if m.knobs.len() != of.rows.len() || changed.turned {
        m.knobs = vec![Move::default(); of.rows.len()];
        of.rows.iter().zip(&mut m.knobs).for_each(|(r, m)| m.set(knob(r)));
    } else {
        of.rows.iter().zip(&mut m.knobs).for_each(|(r, m)| _ = m.go(knob(r), dt, 18.0, 0.002));
    }
    if changed.turned {
        m.top.set(top);
        m.mark[0].set(mark[0]);
        m.mark[1].set(mark[1]);
    } else {
        m.top.go(top, dt, 15.0, 0.4);
        m.mark[0].go(mark[0], dt, 24.0, 0.4);
        m.mark[1].go(mark[1], dt, 24.0, 0.4);
    }

    let offset = m.top.at.round();
    let part = Part { at: [r.x0, port.y0 - offset, r.x1], cursor, seen: [offset, offset + port.h()] };
    let from = p.d.prims.len();
    p.within = port;
    p.d.clip(port);
    part.draw(p, of.rows, places, m);
    p.d.unclip();
    p.within = p.d.whole();
    let edge = p.px(SOFT_EDGE);
    soften(&mut p.d.prims, from, port, offset.min(edge), (most - offset).max(0.0).min(edge));

    if most > 0.0 {
        let track = Rect::new(r.x1 + p.px(15.0), r.y0, r.x1 + p.px(19.0), r.y1);
        let long = (track.h() * port.h() / end).max(p.px(36.0)).min(track.h());
        let y = track.y0 + (track.h() - long) * (offset / most).clamp(0.0, 1.0);
        let area = track.inset(-p.px(7.0), 0.0);
        let lit = p.over(area);
        p.d.rect(track, 2.0 * k, WHITE.alpha(0.08));
        p.d.rect(Rect::new(track.x0, y, track.x1, y + long), 2.0 * k, WHITE.alpha(if lit { 0.6 } else { 0.32 }));
        p.hit(area, Hot::Bar { y0: track.y0, y1: track.y1 });
    }
    Rect::new(r.x0, port.y0 + now.y0 - top, r.x1, port.y0 + now.y1 - top)
}

/// Fades the shapes from `from` on out over `above` and `below` pixels at the top and the foot of `port`: each is
/// repeated in thin strips there, fainter from one to the next.
fn soften(prims: &mut Vec<Prim>, from: usize, port: Rect, above: f32, below: f32) {
    const STRIPS: usize = 18;
    let mut bands = vec![(port.y0 + above, port.y1 - below, 1.0)];
    for (high, y, way) in [(above, port.y0, 1.0), (below, port.y1, -1.0)] {
        for i in (0..STRIPS).filter(|_| high >= 1.0) {
            let cut = |i: usize| (y + way * high * i as f32 / STRIPS as f32).round();
            let share = (i as f32 + 0.5) / STRIPS as f32;
            bands.push((cut(i).min(cut(i + 1)), cut(i).max(cut(i + 1)), share.powf(1.4)));
        }
    }
    let fainter = |color: u32, by: f32| (color & 0x00FF_FFFF) | (((color >> 24) as f32 * by + 0.5) as u32) << 24;
    for p in prims.split_off(from) {
        let [_, y0, _, y1] = p.rect;
        for &(lo, hi, by) in &bands {
            let (lo, hi) = (lo.max(p.clip[1]), hi.min(p.clip[3]));
            if lo < hi && y0 - p.soft - 1.0 < hi && y1 + p.soft + 1.0 > lo {
                let clip = [p.clip[0], lo, p.clip[2], hi];
                prims.push(Prim { clip, from: fainter(p.from, by), to: fainter(p.to, by), ..p });
            }
        }
    }
}

/// Where a row's switch or slider stands.
fn knob(row: &Row) -> f32 {
    match row.control {
        Control::Switch(on) => f32::from(u8::from(on)),
        Control::Slider { share, .. } => share.clamp(0.0, 1.0),
        _ => 0.0,
    }
}

/// The list's content as it stands in the picture: its left, its top and its right, the picked row, what of it is seen.
struct Part {
    at: [f32; 3],
    cursor: usize,
    seen: [f32; 2],
}

impl Part {
    fn draw(&self, p: &mut Paint, rows: &[Row], places: &[Place], m: &Motion) {
        let k = p.k;
        let [x0, y, x1] = self.at;
        let [from, to] = self.seen;
        let seen = || places.iter().enumerate().filter(move |(_, r)| r.y1 > from && r.from < to);
        let left = |p: &Paint, i: usize| x0 + if rows[i].under { p.px(UNDER) } else { 0.0 };
        for (i, at) in seen() {
            let r = Rect::new(left(p, i), y + at.y0, x1, y + at.y1);
            if let Some(name) = rows[i].section.as_ref().filter(|name| !name.is_empty()) {
                let accent = [PINK, ORANGE, PURPLE, BLUE, TEAL][rows[..i].iter().filter(|r| r.section.is_some()).count() % 5];
                let base = r.y0 - p.px(11.0);
                let end = parts::heading(&mut p.d, x0, base, name, accent, k);
                let style = letters::section(k);
                p.noted(Rect::new(x0, base - text::cap(&style), end, base), name, style.px);
            }
            if rows[i].control != Control::Primary {
                parts::card(&mut p.d, r, k);
            }
        }
        let from = left(p, self.cursor);
        let mark = Rect::at(from, (y + m.mark[0].at).round(), x1 - from, m.mark[1].at.round());
        parts::card_picked(&mut p.d, mark, k);
        for (i, at) in seen() {
            let r = Rect::new(left(p, i), y + at.y0, x1, y + at.y1);
            let row = &rows[i];
            p.hit(r, Hot::Row(i));
            if row.control == Control::Primary {
                primary(p, r, row, i == self.cursor);
            } else {
                plain(p, r, i, row, i == self.cursor, m);
            }
        }
    }
}

/// The page's main row: a button as wide as the list.
fn primary(p: &mut Paint, r: Rect, row: &Row, picked: bool) {
    let k = p.k;
    let lit = p.over(r);
    if row.off {
        p.d.fade(0.42);
    }
    let round = 13.0 * k;
    if picked {
        p.d.glow(r.inset(p.px(4.0), p.px(4.0)), round, 16.0 * k, PINK.alpha(0.75));
    }
    let by = if picked || lit { 1.0 } else { 0.62 };
    p.d.rect(r, round, NIGHT);
    p.d.rect(r, round, Fill::Across(PINK.alpha(by), ORANGE.alpha(by), 0.0));
    p.d.rect(r, round, Fill::Across(WHITE.alpha(if lit { 0.26 } else { 0.14 }), WHITE.alpha(0.0), std::f32::consts::FRAC_PI_2));
    if picked {
        p.d.stroke(r, round, (2.0 * k).max(1.5), WHITE.alpha(0.92));
    }
    let mid = r.center()[1];
    let mut x = r.x0 + p.px(18.0);
    if let Some(icon) = row.icon {
        let sign = Rect::at(x, mid - p.px(23.0), p.px(46.0), p.px(46.0));
        p.d.rect(sign, 12.0 * k, NIGHT.alpha(0.28));
        p.d.icon(icon, sign.center(), 26.0 * k, WHITE);
        x = sign.x1 + p.px(16.0);
    }
    let right = r.x1 - p.px(22.0);
    let key = if p.device == Device::Keyboard { Cap::Key("Enter".to_owned()) } else { Cap::Pad(PadKey::A) };
    let end = if picked {
        let wide = parts::cap_width(&p.d, &key, k);
        let on = Rect::new(right - wide - p.px(4.0), mid - p.px(16.0), right + p.px(4.0), mid + p.px(16.0));
        p.d.rect(on, if p.device == Device::Keyboard { 9.0 } else { 16.0 } * k, NIGHT.alpha(0.55));
        parts::cap(&mut p.d, right - wide, mid, &key, p.device, k);
        on.x0
    } else {
        p.d.icon(Icon::Right, [right - p.px(10.0), mid], 24.0 * k, WHITE);
        right - p.px(24.0)
    };
    let room = Rect::new(x, r.y0, end - p.px(14.0), r.y1);
    let name = Style::new(Face::Display, 25.0 * k, WHITE);
    if row.sub.is_empty() {
        p.label(room, Align::Left, &row.label, &name);
    } else {
        p.label(room.moved(0.0, -p.px(11.0)), Align::Left, &row.label, &name);
        p.label(room.moved(0.0, p.px(16.0)), Align::Left, &row.sub, &letters::body(k).colored(WHITE.alpha(0.92)));
    }
    if row.off {
        p.d.unfade();
    }
}

/// Any other row: its sign, its name, what it says beside it, its control.
fn plain(p: &mut Paint, r: Rect, i: usize, row: &Row, picked: bool, m: &Motion) {
    let k = p.k;
    if !picked && p.over(r) {
        p.d.rect(r, 9.0 * k, WHITE.alpha(0.055));
    }
    if row.off {
        p.d.fade(0.45);
    }
    let mid = r.center()[1];
    let mut right = control(p, r, i, row, picked, m);
    // (What the button does goes on where only the switch cannot be changed.)
    if row.off {
        p.d.unfade();
    }
    if let Some(word) = &row.button {
        let style = letters::small(k).colored(TEXT);
        let x1 = right - p.px(16.0);
        let b = Rect::new((x1 - text::width(word, &style) - p.px(26.0)).round(), mid - p.px(14.0), x1, mid + p.px(14.0));
        let over = p.over(b);
        parts::button(&mut p.d, b, Push::Plain, over, k);
        p.label(b.inset(p.px(6.0), 0.0), Align::Center, word, &style);
        p.hit(b, Hot::Press(i));
        right = b.x0;
    }
    if !row.keys.is_empty() {
        right = (right - p.px(12.0) - p.caps_width(&row.keys)).round();
        p.caps(right, mid, &row.keys);
    }
    if row.off {
        p.d.fade(0.45);
    }
    if let Some((text, t)) = &row.badge {
        let wide = parts::chip_width(&p.d, text, k).round();
        let at = (right - p.px(14.0) - wide).round();
        if at > r.x0 + r.w() * 0.35 {
            let r = parts::chip(&mut p.d, at, mid, text, tone(*t), k);
            p.noted(r, text, 12.5 * k);
            right = at;
        }
    }
    let at = [r.x0 + p.px(28.0), mid];
    let x = match (row.swatch, row.icon) {
        (Some(color), _) => {
            let half = p.px(15.0);
            parts::swatch(&mut p.d, Rect::new(at[0] - half, mid - half, at[0] + half, mid + half), color, k);
            r.x0 + p.px(57.0)
        }
        (None, Some(icon)) => {
            parts::sign(&mut p.d, at, icon, sign_color(icon), k);
            r.x0 + p.px(57.0)
        }
        (None, None) => r.x0 + p.px(17.0),
    };
    let room = Rect::new(x, r.y0, right - p.px(14.0) - if row.changed { p.px(16.0) } else { 0.0 }, r.y1);
    let name = letters::label(k);
    let at = if row.sub.is_empty() {
        p.label(room, Align::Left, &row.label, &name)
    } else {
        let sub = letters::small(k).colored(if row.sub_tone == Tone::Plain { SOFT } else { tone(row.sub_tone).mix(SOFT, 0.15) });
        p.label(room.moved(0.0, p.px(12.0)), Align::Left, &row.sub, &sub);
        p.label(room.moved(0.0, -p.px(10.0)), Align::Left, &row.label, &name)
    };
    if row.changed {
        let at = [at.x1 + p.px(12.0), at.center()[1]];
        dot(&mut p.d, at, k);
    }
    if row.off {
        p.d.unfade();
    }
}

/// The colour of a row's sign: the same thing in the same colour on every page.
fn sign_color(icon: Icon) -> Color {
    match icon {
        Icon::Music | Icon::Play | Icon::Check => GREEN,
        Icon::Eye | Icon::Screen | Icon::Info => BLUE,
        Icon::Gauge | Icon::Restart | Icon::Undo | Icon::Clock => ORANGE,
        Icon::Power | Icon::Cross | Icon::Lock => RED,
        Icon::Warning | Icon::Star => YELLOW,
        Icon::Keyboard | Icon::Mouse | Icon::Gamepad => TEAL,
        Icon::Flask | Icon::Wrench => PURPLE,
        _ => PINK,
    }
}

/// What stands at the row's right end; its left edge.
fn control(p: &mut Paint, r: Rect, i: usize, row: &Row, picked: bool, m: &Motion) -> f32 {
    let k = p.k;
    let mid = r.center()[1];
    let right = r.x1 - p.px(16.0);
    // Values stand under each other in a column of their own.
    let wide = (r.w() * 0.36).max(p.px(232.0)).min(p.px(270.0)).round();
    let c = Rect::new(right - wide, r.y0, right, r.y1);
    let value = value_letters(k).colored(if row.changed { YELLOW.mix(TEXT, 0.35) } else { TEXT });
    let knob = m.knobs.get(i).map_or(0.0, |m| m.at);
    match &row.control {
        Control::None | Control::Primary => right + p.px(14.0),
        Control::Button(word) => {
            let style = value_letters(k);
            let w = (text::width(word, &style) + p.px(36.0)).max(p.px(92.0)).min(r.w() * 0.5).round();
            let b = Rect::new(right - w, mid - p.px(16.0), right, mid + p.px(16.0));
            let over = p.over(b) && !row.off;
            parts::button(&mut p.d, b, Push::Plain, picked || over, k);
            p.label(b.inset(p.px(8.0), 0.0), Align::Center, word, &style);
            b.x0
        }
        Control::Switch(on) => {
            let s = parts::switch(&mut p.d, right, mid, knob, k);
            let word = if *on { "On" } else { "Off" };
            let at = Rect::new(s.x0 - p.px(44.0), r.y0, s.x0 - p.px(11.0), r.y1);
            p.label(at, Align::Right, word, &value.colored(if row.changed { value.color } else if *on { TEXT } else { FAINT }));
            at.x0
        }
        Control::Choice { text, at, count } => {
            let room = arrows(p, c, i, picked, row.off);
            let up = if *count > 8 { p.px(8.0) } else if *count > 1 { p.px(6.0) } else { 0.0 };
            p.label(room.moved(0.0, -up), Align::Center, text, &fitted(text, value, room.w(), k));
            if *count > 8 {
                let style = letters::small(k).colored(if picked { SOFT } else { FAINT });
                p.label(room.moved(0.0, p.px(11.0)), Align::Center, &format!("{} / {count}", at + 1), &style);
            } else if *count > 1 {
                let center = [room.center()[0], mid + p.px(14.0)];
                dots(&mut p.d, center, *at, *count, picked, k);
            }
            c.x0
        }
        Control::Slider { text, .. } => {
            let said = text::width(text, &value).ceil().max(p.px(52.0)).min(p.px(100.0));
            let told = Rect::new(right - said, r.y0, right, r.y1);
            p.label(told, Align::Right, text, &fitted(text, value, told.w(), k));
            let track = Rect::new(c.x0 + p.px(8.0), mid - p.px(3.0), told.x0 - p.px(18.0), mid + p.px(3.0));
            let area = Rect::new(track.x0 - p.px(10.0), r.y0, track.x1 + p.px(10.0), r.y1);
            let over = p.over(area) && !row.off;
            parts::slider(&mut p.d, track, knob, picked || over, k);
            if !row.off {
                p.hit(area, Hot::Track { row: i, x0: track.x0, x1: track.x1 });
            }
            c.x0
        }
        Control::Keys { waiting: true, .. } => {
            let beat = 0.5 + 0.5 * (m.clock * 5.0).sin();
            let word = if row.steps { "Press a button" } else { "Press a key" };
            let style = value_letters(k);
            let w = (text::width(word, &style) + p.px(36.0)).round();
            let b = Rect::new(right - w, mid - p.px(16.0), right, mid + p.px(16.0));
            p.d.glow(b, 10.0 * k, 10.0 * k, PINK.alpha(0.2 + 0.45 * beat));
            p.d.rect(b, 10.0 * k, Fill::Across(PINK.alpha(0.55 + 0.45 * beat), ORANGE.alpha(0.55 + 0.45 * beat), 0.0));
            p.label(b, Align::Center, word, &style);
            b.x0
        }
        Control::Keys { caps, .. } => {
            // As many as there is room for.
            let mut n = caps.len();
            while n > 1 && p.caps_width(&caps[..n]) > r.w() * 0.5 {
                n -= 1;
            }
            let wide = p.caps_width(&caps[..n]);
            if row.steps {
                let room = arrows(p, c, i, picked, row.off);
                if n == 0 {
                    p.label(room, Align::Center, "Not bound", &value.colored(FAINT));
                } else {
                    p.caps((room.center()[0] - wide / 2.0).round(), mid, &caps[..n]);
                }
                return c.x0;
            }
            if n == 0 {
                return p.label(c, Align::Right, "Not bound", &value.colored(FAINT)).x0;
            }
            let x = (right - wide).round();
            p.caps(x, mid, &caps[..n]);
            x
        }
        Control::Text(text, t) => {
            let style = value_letters(k).colored(if *t == Tone::Plain { SOFT } else { tone(*t) });
            let room = Rect { x0: right - (r.w() * 0.52).round(), ..c };
            p.label(room, Align::Right, text, &fitted(text, style, room.w(), k)).x0
        }
    }
}

/// The arrows at both ends of `c` that go through a row's values; the room between them.
fn arrows(p: &mut Paint, c: Rect, i: usize, picked: bool, off: bool) -> Rect {
    let mid = c.center()[1];
    for (x, icon, what) in [(c.x0, Icon::Left, Hot::Less(i)), (c.x1 - p.px(28.0), Icon::Right, Hot::More(i))] {
        let b = Rect::at(x, mid - p.px(14.0), p.px(28.0), p.px(28.0));
        let area = Rect::new(b.x0 - p.px(3.0), c.y0, b.x1 + p.px(3.0), c.y1);
        let over = p.over(area) && !off;
        if picked || over {
            p.d.rect(b, 8.0 * p.k, WHITE.alpha(if over { 0.28 } else { 0.12 }));
        }
        p.d.icon(icon, b.center(), 17.0 * p.k, if picked || over { TEXT } else { FAINT });
        if !off {
            p.hit(area, what);
        }
    }
    c.inset(p.px(31.0), 0.0)
}

/// Which of a few values it is.
fn dots(d: &mut Draw, center: [f32; 2], at: usize, count: usize, picked: bool, k: f32) {
    let (small, wide, high, gap) = (4.0 * k, 14.0 * k, (4.0 * k).round(), 5.0 * k);
    let total = small * (count - 1) as f32 + wide + gap * (count - 1) as f32;
    let mut x = center[0] - total / 2.0;
    let y = (center[1] - high / 2.0).round();
    for i in 0..count {
        let w = if i == at { wide } else { small };
        let r = Rect::at(x, y, w, high);
        match (i == at, picked) {
            (true, true) => d.rect(r, high / 2.0, WHITE),
            (true, false) => d.rect(r, high / 2.0, PINK.mix(ORANGE, 0.3).alpha(0.8)),
            _ => d.rect(r, high / 2.0, WHITE.alpha(if picked { 0.34 } else { 0.17 })),
        }
        x += w + gap;
    }
}

/// What the picked row is, on a panel of its own.
fn about(p: &mut Paint, r: Rect, view: &View, m: &mut Motion, resized: bool, dt: f32) {
    let k = p.k;
    parts::panel(&mut p.d, r, k);
    let a = &view.about;
    let pad = p.px(26.0);
    let (x, wide) = (r.x0 + pad, r.w() - 2.0 * pad);
    let title = Style::new(Face::Display, 24.0 * k, TEXT);
    let body = letters::body(k);
    let (title_lead, lead) = (p.px(30.0), p.px(23.0));

    // How high each part is, the text getting what the others leave.
    let names = if a.title.is_empty() { 0 } else { text::wrap(&a.title, &title, wide).len().min(2) };
    let fact = letters::label(k);
    let fact = Style { px: 15.0 * k, ..fact };
    let two = |(label, value, _): &(String, String, Tone)| {
        text::width(label, &body) + text::width(value, &fact) + p.px(18.0) > wide
    };
    let fact_rows: Vec<usize> = a.facts.iter().map(|f| if two(f) { 1 + text::wrap(&f.1, &fact, wide).len().min(2) } else { 1 }).collect();
    let facts_high: f32 = fact_rows.iter().map(|&n| p.px(38.0) + p.px(22.0) * (n - 1) as f32).sum();
    let inner = wide - p.px(14.0 + 22.0 + 12.0 + 14.0);
    let warned = a.warning.as_ref().map(|w| text::wrap(w, &body, inner).len().min(5)).unwrap_or(0);
    let warned_high = if warned > 0 { p.px(26.0) + lead * (warned - 1) as f32 + p.px(16.0) } else { 0.0 };
    let top = r.y0 + p.px(22.0);
    let text_top = top + title_lead * names as f32 + p.px(4.0);
    let gap = p.px(16.0);
    let after = [facts_high, warned_high].iter().filter(|&&h| h > 0.0).map(|h| h + gap).sum::<f32>();
    let room = r.y1 - p.px(18.0) - after - text_top;
    let most = (room / lead).floor().max(1.0) as usize;
    let lines = if a.text.is_empty() { 0 } else { text::wrap(&a.text, &body, wide).len().min(most) };
    let end = text_top + lead * lines as f32 + after;

    // The emblem has the room that is left at the foot, or is not there.
    let high = (r.w() * 0.53).min(r.h() * 0.5).round();
    let free = r.y1 - end;
    let show = ((free - high * 0.84) / (high * 0.08)).clamp(0.0, 1.0);
    if resized {
        m.emblem.set(show);
    }
    let show = m.emblem.go(show, dt, 9.0, 0.004);
    if show > 0.0 {
        p.d.fade((show * 3.0).min(1.0));
        emblem::sunset(&mut p.d, r.inset(k.max(1.0), k.max(1.0)), high, NIGHT.mix(DUSK, 0.45), show);
        p.d.unfade();
    }

    p.d.clip(r);
    if names > 0 {
        p.rows(x, top + p.px(20.0), wide, title_lead, 2, &a.title, &title);
    }
    let mut y = text_top;
    if lines > 0 {
        p.rows(x, y + p.px(16.0), wide, lead, lines, &a.text, &body);
        y += lead * lines as f32;
    }
    if !a.facts.is_empty() {
        y += gap;
        for ((label, value, t), n) in a.facts.iter().zip(&fact_rows) {
            p.d.rect(Rect::new(x, y, x + wide, y + 1.0), 0.0, WHITE.alpha(0.09));
            let line = Rect::new(x, y, x + wide, y + p.px(38.0));
            let told = fact.colored(if *t == Tone::Plain { TEXT } else { tone(*t) });
            p.label(line, Align::Left, label, &body.colored(FAINT.mix(SOFT, 0.4)));
            if *n == 1 {
                p.label(line, Align::Right, value, &told);
            } else {
                p.rows(x, y + p.px(47.0), wide, p.px(22.0), 2, value, &told);
            }
            y += p.px(38.0) + p.px(22.0) * (n - 1) as f32;
        }
    }
    if let Some(w) = a.warning.as_ref().filter(|_| warned > 0) {
        y += gap;
        let b = Rect::new(x, y, x + wide, (y + warned_high).min(r.y1 - p.px(10.0)));
        p.d.rect(b, 9.0 * k, YELLOW.alpha(0.11));
        p.d.stroke(b, 9.0 * k, k.max(1.0), YELLOW.alpha(0.36));
        p.d.icon(Icon::Warning, [b.x0 + p.px(25.0), b.y0 + p.px(21.0)], 21.0 * k, YELLOW);
        p.rows(b.x0 + p.px(48.0), b.y0 + p.px(26.0), inner, lead, warned, w, &body.colored(YELLOW.mix(TEXT, 0.6)));
    }
    p.d.unclip();
}

/// The most each of `widths` may take so that all have a place in `room`: the longest give way first.
fn longest(widths: &[f32], room: f32) -> f32 {
    let mut sorted = widths.to_vec();
    sorted.sort_by(f32::total_cmp);
    let mut left = room.max(0.0);
    for (i, w) in sorted.iter().enumerate() {
        let each = (left / (sorted.len() - i) as f32).floor();
        if *w > each {
            return each;
        }
        left -= w;
    }
    f32::MAX
}

/// The bar that is always there: what a press does from anywhere on the page, and what the keys do.
fn foot(p: &mut Paint, r: Rect, view: &View) {
    let k = p.k;
    parts::panel(&mut p.d, r, k);
    let mid = r.center()[1];
    let word = value_letters(k);
    let bubble_letters = Style::new(Face::Strong, 13.0 * k, YELLOW.mix(WHITE, 0.2));
    let (pad, gap) = (p.px(12.0), p.px(8.0));
    let inside = r.inset(p.px(10.0), 0.0);
    let bubble = |n: usize| if n > 0 { (text::width(&n.to_string(), &bubble_letters) + 14.0 * k).max(22.0 * k).round() + gap } else { 0.0 };
    // Where they do not fit, the longest words are cut.
    let around = |a: &Action| 2.0 * pad + parts::cap_width(&p.d, &a.cap, k).ceil() + p.px(9.0) + bubble(a.count);
    let fixed: f32 = view.actions.iter().map(|a| around(a) + gap).sum();
    let words: Vec<f32> = view.actions.iter().map(|a| text::width(&a.label, &word).ceil()).collect();
    let most = longest(&words, inside.w() - fixed);
    let mut x = inside.x0;
    for (i, a) in view.actions.iter().enumerate() {
        let cap = parts::cap_width(&p.d, &a.cap, k).ceil();
        let said = words[i].min(most);
        let b = Rect::at(x, mid - p.px(20.0), 2.0 * pad + cap + p.px(9.0) + said + bubble(a.count), p.px(40.0));
        x = b.x1 + gap;
        let lit = a.on && p.over(b);
        if !a.on {
            p.d.fade(0.4);
        }
        parts::button(&mut p.d, b, if a.primary && a.on { Push::Main } else { Push::Plain }, lit, k);
        let on_cap = if a.primary && a.on { 0.5 } else { 0.0 };
        if on_cap > 0.0 {
            // The key stays readable on the sunset.
            let round = if matches!(a.cap, Cap::Key(_)) { 6.0 } else { 13.0 };
            p.d.rect(Rect::at(b.x0 + pad - k, mid - 13.0 * k, cap + 2.0 * k, 26.0 * k), round * k, NIGHT.alpha(on_cap));
        }
        let end = p.caps(b.x0 + pad, mid, std::slice::from_ref(&a.cap));
        let at = Rect::new(end + p.px(9.0), b.y0, end + p.px(9.0) + said + 1.0, b.y1);
        p.label(at, Align::Left, &a.label, &word.colored(if a.primary && a.on { WHITE } else { TEXT }));
        if a.count > 0 {
            let w = bubble(a.count) - gap;
            let c = Rect::at(b.x1 - pad - w + p.px(2.0), mid - p.px(11.0), w, p.px(22.0));
            p.d.rect(c, 11.0 * k, NIGHT.alpha(if a.primary && a.on { 0.62 } else { 0.8 }));
            p.label(c, Align::Center, &a.count.to_string(), &bubble_letters);
        }
        if a.on {
            p.hit(b, Hot::Action(i));
        } else {
            p.d.unfade();
        }
    }
    hints(p, Rect::new(x + p.px(12.0), r.y0, inside.x1 - p.px(6.0), r.y1), &view.hints, Align::Right);
}

/// Between a hint's caps and its words, and from one hint to the next.
const HINTS: [f32; 2] = [8.0, 22.0];

/// How wide each hint is.
fn hint_widths(p: &Paint, all: &[Hint]) -> Vec<f32> {
    let style = letters::body(p.k);
    all.iter().map(|h| (p.caps_width(&h.caps) + p.px(HINTS[0]) + text::width(&h.text, &style)).ceil()).collect()
}

/// How wide [`hints`] are together.
pub(super) fn hints_width(p: &Paint, all: &[Hint]) -> f32 {
    hint_widths(p, all).iter().sum::<f32>() + p.px(HINTS[1]) * all.len().saturating_sub(1) as f32
}

/// What the keys do, one beside the other in `r`, as many as there is room for.
pub(super) fn hints(p: &mut Paint, r: Rect, all: &[Hint], align: Align) {
    let style = letters::body(p.k);
    let [near, far] = HINTS.map(|v| p.px(v));
    let widths = hint_widths(p, all);
    let mut n = widths.len();
    while n > 0 && widths[..n].iter().sum::<f32>() + far * (n - 1) as f32 > r.w() {
        n -= 1;
    }
    let free = r.w() - widths[..n].iter().sum::<f32>() - far * n.saturating_sub(1) as f32;
    let mut x = match align {
        Align::Left => r.x0,
        Align::Center => r.x0 + free / 2.0,
        Align::Right => r.x0 + free,
    };
    for (h, w) in all.iter().zip(&widths).take(n) {
        let end = p.caps(x.round(), r.center()[1], &h.caps);
        p.label(Rect::new(end + near, r.y0, x + w + 2.0, r.y1), Align::Left, &h.text, &style);
        x += w + far;
    }
}

/// What just happened, over the foot of the details, where it hides nothing to be read for long.
fn note(p: &mut Paint, r: Rect, view: &View, m: &mut Motion, dt: f32) {
    if view.note.is_some() {
        m.said.clone_from(&view.note);
    }
    let a = m.note.go(if view.note.is_some() { 1.0 } else { 0.0 }, dt, 14.0, 0.004);
    let Some((said, t)) = &m.said else { return };
    if a == 0.0 {
        m.said = None;
        return;
    }
    let k = p.k;
    let style = Style { px: 15.0 * k, ..letters::label(k) };
    let (edge, left, right, lead) = (p.px(14.0), p.px(46.0), p.px(20.0), p.px(22.0));
    let room = r.w() - 2.0 * edge - left - right;
    let rows = text::wrap(said, &style, room);
    let wide = rows.iter().take(3).map(|t| text::width(t, &style)).fold(0.0, f32::max).ceil();
    let n = rows.len().clamp(1, 3);
    let high = p.px(44.0) + lead * (n - 1) as f32;
    let y1 = r.y1 - edge + p.px((1.0 - a) * 12.0);
    let b = Rect::new(r.x1 - edge - left - wide - right, y1 - high, r.x1 - edge, y1);
    let (icon, color) = match t {
        Tone::Good => (Icon::Check, GREEN),
        Tone::Wait => (Icon::Clock, YELLOW),
        Tone::Bad => (Icon::Warning, RED),
        Tone::Accent => (Icon::Info, PINK),
        Tone::Plain | Tone::Dim => (Icon::Info, SOFT),
    };
    p.d.fade(a);
    parts::raised(&mut p.d, b, k);
    p.d.stroke(b, 14.0 * k, k.max(1.0), color.alpha(0.45));
    p.d.icon(icon, [b.x0 + p.px(25.0), b.y0 + p.px(22.0)], 20.0 * k, color);
    p.d.paragraph(b.x0 + left, b.y0 + p.px(27.0), room, lead, 3, said, &style);
    p.d.unfade();
}

/// Every value of the picked row, `row`, as a list beside its control within `r`.
fn values(p: &mut Paint, r: Rect, row: Rect, view: &View, v: &Values, m: &mut Motion, dt: f32) {
    let k = p.k;
    let (line, pad) = (p.px(40.0), p.px(8.0));
    let style = letters::label(k);
    let widest = v.names.iter().map(|n| text::width(n, &style)).fold(0.0, f32::max);
    let wide = (widest + p.px(76.0)).max(p.px(260.0)).min(r.w() - p.px(40.0)).round();
    let count = v.names.len().max(1);
    let fit = (((r.h() - 2.0 * pad) / line).floor().max(1.0) as usize).min(count).min(11);
    let high = line * fit as f32 + 2.0 * pad;
    let y0 = (row.center()[1] - high / 2.0).min(r.y1 - high).max(r.y0).round();
    let most = line * (count - fit) as f32;
    let at = v.at.min(count - 1) as f32;
    if !m.listed {
        m.listed = true;
        m.values.set(0.0);
        m.values_top.set((line * (at + 0.5 - fit as f32 / 2.0)).max(0.0).min(most).round());
    }
    let room = if fit > 2 { line } else { 0.0 };
    let to = m.values_top.to.max(line * (at + 1.0) + room - line * fit as f32).min(line * at - room).max(0.0).min(most);
    let top = m.values_top.go(to, dt, 17.0, 0.4).round();
    let a = m.values.go(1.0, dt, 18.0, 0.004);

    p.d.fade(a);
    p.cover(0.62);
    if let Some(of) = view.rows.get(view.cursor) {
        // The row they are of stays lit, where the list has it by now.
        let at = row.moved(0.0, m.top.to - m.top.at.round());
        let pointer = p.pointer.take();
        p.live = false;
        p.d.rect(at, 9.0 * k, NIGHT.mix(DUSK, 0.45));
        parts::card_picked(&mut p.d, at, k);
        plain(p, at, view.cursor, of, true, m);
        p.live = true;
        p.pointer = pointer;
    }
    let b = Rect::at(row.x1 - p.px(6.0) - wide, y0 + p.px((1.0 - a) * 8.0), wide, high);
    parts::raised(&mut p.d, b, k);
    let inside = b.inset(pad, pad);
    p.within = inside;
    p.d.clip(inside);
    let more = most > 0.0;
    for (i, name) in v.names.iter().enumerate() {
        let y = inside.y0 + line * i as f32 - top;
        let at = Rect::new(inside.x0, y, inside.x1 - if more { p.px(10.0) } else { 0.0 }, y + line);
        if at.y1 <= inside.y0 || at.y0 >= inside.y1 {
            continue;
        }
        let card = at.inset(0.0, p.px(1.0));
        if i == v.at {
            parts::card_picked(&mut p.d, card, k);
        } else if p.over(at) {
            p.d.rect(card, 9.0 * k, WHITE.alpha(0.07));
        }
        if i == v.set {
            p.d.icon(Icon::Check, [at.x0 + p.px(22.0), at.center()[1]], 19.0 * k, if i == v.at { WHITE } else { PINK });
        }
        let color = if i == v.at || i == v.set { TEXT } else { SOFT };
        p.label(Rect::new(at.x0 + p.px(42.0), at.y0, at.x1 - p.px(12.0), at.y1), Align::Left, name, &style.colored(color));
        p.hit(at, Hot::Value(i));
    }
    p.d.unclip();
    if more {
        let track = Rect::new(inside.x1 - p.px(3.0), inside.y0 + p.px(4.0), inside.x1, inside.y1 - p.px(4.0));
        let long = track.h() * fit as f32 / count as f32;
        let y = track.y0 + (track.h() - long) * (top / most).clamp(0.0, 1.0);
        p.d.rect(track, 1.5 * k, WHITE.alpha(0.1));
        p.d.rect(Rect::new(track.x0, y, track.x1, y + long), 1.5 * k, WHITE.alpha(0.42));
    }
    p.d.unfade();
    p.within = p.d.whole();
}

/// A question over everything, `a` of the way in.
fn dialog(p: &mut Paint, q: &Dialog, a: f32) {
    let k = p.k;
    p.d.fade(a);
    p.cover(0.7);
    let whole = p.d.whole();
    let (pad, gap) = (p.px(34.0), p.px(12.0));
    let word = value_letters(k);
    let count = q.buttons.len().max(1) as f32;
    let each = q.buttons.iter().map(|b| text::width(b, &word) + p.px(44.0)).fold(p.px(150.0), f32::max).ceil();
    let most = whole.w() - p.px(60.0);
    let side = each * count + gap * (count - 1.0);
    // Side by side, or one under the other where they are too many for that.
    let stacked = side + 2.0 * pad > most.min(p.px(880.0));
    let wide = if stacked { p.px(560.0) } else { (side + 2.0 * pad).max(p.px(620.0)) }.min(most).round();
    let (body, lead) = (letters::body(k), p.px(24.0));
    let body = Style { px: 16.0 * k, ..body };
    let room = wide - 2.0 * pad;
    let title = Style::new(Face::Display, 26.0 * k, TEXT);
    let sign = if q.danger { p.px(38.0) } else { 0.0 };
    let title = fitted(&q.title, title, room - sign, k);
    let buttons = if stacked { p.px(44.0) * count + gap * (count - 1.0) } else { p.px(46.0) };
    let above = pad + p.px(30.0) + p.px(8.0);
    let under = p.px(26.0) + buttons + pad;
    let fit = (((whole.h() - p.px(40.0) - above - under) / lead).floor().max(1.0)) as usize;
    let lines = if q.text.is_empty() { 0 } else { text::wrap(&q.text, &body, room).len().min(fit) };
    let high = above + lead * lines as f32 + under;
    let r = Rect::at((whole.w() - wide) / 2.0, (whole.h() - high) / 2.0 + p.px((1.0 - a) * 16.0), wide, high).snapped();
    let accent = if q.danger { RED } else { PINK };
    p.d.glow(r, 14.0 * k, 70.0 * k, accent.alpha(0.16));
    parts::raised(&mut p.d, r, k);
    let x = r.x0 + pad;
    let line = Rect::new(x, r.y0 + pad, r.x1 - pad, r.y0 + pad + p.px(30.0));
    if q.danger {
        p.d.icon(Icon::Warning, [x + p.px(13.0), line.center()[1]], 27.0 * k, RED);
    }
    p.label(Rect { x0: x + sign, ..line }, Align::Left, &q.title, &title);
    if lines > 0 {
        p.rows(x, r.y0 + above + p.px(17.0), room, lead, lines, &q.text, &body);
    }
    let y = r.y1 - pad - buttons;
    let each = if stacked { room } else { (room - gap * (count - 1.0)) / count };
    for (i, name) in q.buttons.iter().enumerate() {
        let nth = i as f32;
        let b = if stacked {
            Rect::at(x, y + (p.px(44.0) + gap) * nth, each, p.px(44.0))
        } else {
            Rect::at((x + (each + gap) * nth).round(), y, each.floor(), p.px(46.0))
        };
        let (on, danger) = (i == q.at, i == 0 && q.danger);
        let push = match (on, danger) {
            (true, true) => Push::Danger,
            (true, false) => Push::Main,
            _ => Push::Plain,
        };
        let lit = p.over(b);
        parts::button(&mut p.d, b, push, lit, k);
        if on {
            p.d.stroke(b.inset(-3.0 * k, -3.0 * k), 13.0 * k, (1.5 * k).max(1.0), WHITE.alpha(0.7));
        } else if danger {
            p.d.stroke(b, 10.0 * k, (1.5 * k).max(1.0), RED.alpha(0.6));
        }
        let color = if on { WHITE } else if danger { RED.mix(WHITE, 0.4) } else { TEXT };
        p.label(b.inset(p.px(10.0), 0.0), Align::Center, name, &word.colored(color));
        p.hit(b, Hot::Button(i));
    }
    p.d.unfade();
}
