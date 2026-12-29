//! A menu at the side of the picture, of the F10 menu's parts (docs/topics/ui.md "The first-person menu"): its banner,
//! its tabs, its rows, a palette, the keys. The game stays in view beside it, for what the menu changes is seen there
//! at once ([`Scene::side`]). [`aim`] is the panel that stays while something in the game is aimed at.

use super::look::{self, Begun, Heights, Listed, Paint, Strip};
use super::*;
use crate::draw::Align;
use crate::parts::{self, letters};
use crate::theme::*;
use crate::{Face, Fill, Style, text};

/// Colours to pick one from.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Palette {
    /// What the colour is for.
    pub title: String,
    /// Each one's name and itself; `None`: the thing's own one, whatever that is.
    pub colors: Vec<(String, Option<Color>)>,
    /// The one that is set, if it is one of them.
    pub at: Option<usize>,
}

/// The menu as it stands.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct View {
    /// Its name in the banner, and small under it whose it is.
    pub name: String,
    pub tag: String,
    /// A word beside the name.
    pub chip: Option<(String, Tone)>,
    pub tabs: Vec<String>,
    pub tab: usize,
    pub rows: Vec<Row>,
    pub cursor: usize,
    /// Under the rows.
    pub palette: Option<Palette>,
    /// A line about the page, under them all; empty for none.
    pub note: String,
    pub hints: Vec<Hint>,
    pub device: Device,
}

/// What a click at a place of the picture is on.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Hot {
    /// A part the F10 menu has too: a tab, a row or something on it, the scroll bar.
    Menu(super::Hot),
    /// A colour of the palette.
    Color(usize),
    Close,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hit {
    pub rect: Rect,
    pub what: Hot,
}

/// What the last [`Scene::side`] gave.
pub struct Drawn {
    pub scene: Draw,
    /// The last one that has a point is the one on top.
    pub hits: Vec<Hit>,
    /// The whole menu: the mouse is on it, not beside it.
    pub panel: Rect,
    /// Something still moves: draw again at the next frame, though the view stays.
    pub moving: bool,
}

// The menu's measures in its unit.
const WIDE: f32 = 600.0;
/// From the picture's left edge, and what it keeps from the others.
const SIDE: f32 = 34.0;
const EDGE: f32 = 24.0;
/// The banner within the panel, and the rows, which leave their scroll bar its place.
const PAD: f32 = 12.0;
const INSET: f32 = 28.0;
const BANNER: f32 = 84.0;
const TABS: f32 = 46.0;
/// Above and under the rows.
const SPACE: f32 = 15.0;
const PALETTE: f32 = 114.0;
const NOTE: f32 = 28.0;
const FOOT: f32 = 42.0;
/// Closer than the F10 menu's: many rows in a panel that is to hide little.
const HEIGHTS: Heights = Heights { row: 44.0, two: 56.0, main: 70.0, gap: 5.0, heading: 28.0, before: 10.0 };

/// The menu's unit in pixels: smaller than the F10 menu's, whose ground hides the game, larger than the scenes' own.
fn scale(size: [u32; 2]) -> f32 {
    let (w, h) = (size[0] as f32, size[1] as f32);
    (unit(size) * 1.08).max(0.84).min(w / (WIDE + 2.0 * SIDE)).min(h / 600.0).max(0.3)
}

/// Where the menu's parts stand.
struct Frame {
    panel: Rect,
    banner: Rect,
    tabs: Rect,
    list: Rect,
    palette: Option<Rect>,
    note: Option<Rect>,
    foot: Rect,
}

impl Frame {
    /// As high as its rows are together, `end`, or as the picture is, and then they scroll.
    fn new(size: [u32; 2], k: f32, view: &View, end: f32) -> Frame {
        let px = |v: f32| (v * k).round();
        let (h, edge) = (size[1] as f32, px(EDGE));
        let palette = view.palette.as_ref().map_or(0.0, |_| px(PALETTE));
        let note = if view.note.is_empty() { 0.0 } else { px(NOTE) };
        let above = px(PAD) + px(BANNER) + px(TABS) + px(SPACE);
        let under = px(SPACE) + palette + note + px(FOOT);
        let list = (end - 2.0 * px(look::RIM[1])).max(0.0).min(h - 2.0 * edge - above - under);
        let panel = Rect::at(px(SIDE), edge, px(WIDE), above + list + under);
        let (x0, x1) = (panel.x0 + px(PAD), panel.x1 - px(PAD));
        let (left, right) = (panel.x0 + px(INSET), panel.x1 - px(INSET));
        let banner = Rect::new(x0, panel.y0 + px(PAD), x1, panel.y0 + px(PAD) + px(BANNER));
        let list = Rect::new(left, panel.y0 + above, right, panel.y0 + above + list);
        let foot = Rect::new(left, panel.y1 - px(FOOT), right, panel.y1 - px(5.0));
        let line = Rect::new(left, foot.y0 - note, right, foot.y0);
        let colors = Rect::new(left, line.y0 - palette, right, line.y0 - px(4.0));
        Frame {
            panel,
            banner,
            tabs: Rect::new(x0, banner.y1, x1, banner.y1 + px(TABS)),
            list,
            palette: (palette > 0.0).then_some(colors),
            note: (note > 0.0).then_some(line),
            foot,
        }
    }

    fn moved(mut self, by: f32) -> Frame {
        for r in [&mut self.panel, &mut self.banner, &mut self.tabs, &mut self.list, &mut self.foot] {
            *r = r.moved(by, 0.0);
        }
        self.palette = self.palette.map(|r| r.moved(by, 0.0));
        self.note = self.note.map(|r| r.moved(by, 0.0));
        self
    }
}

/// The menu for one picture; what moves in it goes on by `dt` seconds.
pub(super) fn draw(scene: &mut Scene, view: &View, size: [u32; 2], dt: f32, pointer: Option<[f32; 2]>) -> Drawn {
    let dt = dt.max(0.0).min(10.0);
    let k = scale(size);
    let mut p = Paint::new(size, k, view.device, pointer);
    let places = look::places(&view.rows, &HEIGHTS, k);
    let now = look::begin(scene, (view.tab, None, view.name.clone()), view.cursor, size, k, dt);
    let Begun { open, turn, resized, .. } = now;
    let m = &mut scene.motion;
    // It comes in from its side, a page from its tab's.
    let f = Frame::new(size, k, view, places.1).moved(p.px((open - 1.0) * 26.0));
    let aside = p.px((1.0 - turn) * 14.0 * m.from);
    let mut own = Vec::new();

    p.d.fade(open);
    parts::panel(&mut p.d, f.panel, k);
    banner(&mut p, f.banner, view, &mut own);
    let tabs = Strip {
        tabs: view.tabs.iter().map(|name| (name.as_str(), None, false)).collect(),
        tab: view.tab,
        letters: 15.5,
        room: &[(16.0, true), (13.0, true), (10.0, true), (7.0, true), (5.0, true)],
        from: f.tabs.x0,
    };
    look::strip(&mut p, f.tabs, &tabs, &mut m.tab, resized, dt);
    p.d.fade(turn);
    let of = Listed { rows: &view.rows, cursor: view.cursor, opened: false, pitch: HEIGHTS.pitch() };
    look::list(&mut p, f.list.moved(aside, 0.0), &of, &places, m, &mut scene.scrolled, now.changed, pointer, dt);
    if let (Some(of), Some(r)) = (&view.palette, f.palette) {
        palette(&mut p, r.moved(aside, 0.0), of, &mut own);
    }
    if let Some(r) = f.note {
        let sign = p.px(17.0);
        p.d.icon(Icon::Info, [r.x0 + sign / 2.0 + 2.0, r.center()[1]], sign, BLUE.mix(WHITE, 0.2));
        p.label(Rect { x0: r.x0 + sign + p.px(9.0), ..r }, Align::Left, &view.note, &letters::small(k).colored(SOFT));
    }
    p.d.unfade();
    p.k = k * 0.9;
    look::hints(&mut p, f.foot, &view.hints, Align::Left);
    p.d.unfade();
    let waits = view.rows.iter().any(|r| matches!(r.control, Control::Keys { waiting: true, .. }));
    #[cfg(test)]
    {
        m.texts = p.texts;
        m.list = f.list;
    }
    let hits = p.hits.into_iter().map(|h| Hit { rect: h.rect, what: Hot::Menu(h.what) }).chain(own).collect();
    Drawn { scene: p.d, hits, panel: f.panel, moving: m.moving() || waits }
}

/// The name before the sunset, a word about how it stands, the way out.
fn banner(p: &mut Paint, b: Rect, view: &View, hits: &mut Vec<Hit>) {
    let k = p.k;
    let end = parts::banner(&mut p.d, b, &view.name, 34.0, &view.tag, 46.0, k);
    p.noted(Rect::new(b.x0, b.y1 - 58.0 * k, end, b.y1 - 32.0 * k), &view.name, 34.0 * k);
    if let Some((word, t)) = &view.chip {
        let (x, mid) = ((end + p.px(16.0)).round(), (b.y1 - 45.0 * k).round());
        let r = Rect::at(x, mid - 11.0 * k, parts::chip_width(&p.d, word, k), 22.0 * k);
        // Dark under it: its colours are made for a panel, not for the sky.
        p.d.rect(r, 6.0 * k, NIGHT.alpha(0.72));
        let r = parts::chip(&mut p.d, x, mid, word, tone(*t), k);
        p.noted(r, word, 12.5 * k);
    }
    let r = Rect::at(b.x1 - p.px(38.0), b.y0 + p.px(8.0), p.px(30.0), p.px(30.0));
    let lit = p.over(r);
    p.d.rect(r, 9.0 * k, if lit { RED } else { NIGHT.alpha(0.5) });
    p.d.icon(Icon::Cross, r.center(), 17.0 * k, WHITE);
    hits.push(Hit { rect: r, what: Hot::Close });
}

/// The colours in two rows, the one that is set in a ring.
fn palette(p: &mut Paint, r: Rect, of: &Palette, hits: &mut Vec<Hit>) {
    let k = p.k;
    parts::card(&mut p.d, r, k);
    let inside = r.inset(p.px(14.0), 0.0);
    let base = r.y0 + p.px(25.0);
    let end = parts::heading(&mut p.d, inside.x0, base, &of.title, PINK, k);
    p.noted(Rect::new(inside.x0, base - p.px(11.0), end, base), &of.title, 15.0 * k);

    let each = of.colors.len().div_ceil(2).max(1);
    let (gap, high) = (p.px(7.0), p.px(26.0));
    let wide = (inside.w() - gap * (each - 1) as f32) / each as f32;
    let top = r.y0 + p.px(41.0);
    let mut under = None;
    for (i, (_, color)) in of.colors.iter().enumerate() {
        let (x, y) = (inside.x0 + (wide + gap) * (i % each) as f32, top + (high + gap) * (i / each) as f32);
        let at = Rect::at(x, y, wide, high).snapped();
        let (lit, set) = (p.over(at), of.at == Some(i));
        if lit {
            under = Some(i);
        }
        let round = 7.0 * k;
        if set {
            p.d.glow(at, round, 9.0 * k, color.unwrap_or(PINK).alpha(0.7));
        }
        match color {
            Some(color) => parts::swatch(&mut p.d, at, *color, k),
            None => {
                p.d.rect(at, round, WHITE.alpha(0.1));
                p.d.stroke(at, round, k.max(1.0), WHITE.alpha(0.35));
                if !set {
                    p.d.icon(Icon::Undo, at.center(), 17.0 * k, SOFT);
                }
            }
        }
        if set {
            // Dark on a light colour.
            let light = color
                .is_some_and(|c| 0.299 * f32::from(c.0[0]) + 0.587 * f32::from(c.0[1]) + 0.114 * f32::from(c.0[2]) > 140.0);
            p.d.icon(Icon::Check, at.center(), 19.0 * k, if light { NIGHT } else { WHITE });
        }
        if set || lit {
            let out = -p.px(2.0);
            p.d.stroke(at.inset(out, out), round - out, (1.8 * k).max(1.5), WHITE.alpha(if set { 1.0 } else { 0.6 }));
        }
        hits.push(Hit { rect: at, what: Hot::Color(i) });
    }
    // Which one the pointer is on, or else which one is set.
    if let Some((name, _)) = under.or(of.at).and_then(|i| of.colors.get(i)) {
        let line = Rect::new(end + p.px(12.0), base - p.px(16.0), inside.x1, base + p.px(6.0));
        p.label(line, Align::Right, name, &letters::body(k).colored(TEXT));
    }
}

/// Something in the game being aimed: what, by how much, and the keys.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Aim {
    pub title: String,
    /// Degrees to the right and down.
    pub yaw: f32,
    pub pitch: f32,
    /// How far each goes, to either side.
    pub most: [f32; 2],
    pub hints: Vec<Hint>,
    pub device: Device,
}

/// Its panel in the middle of the picture's foot: all else is to stay in view.
pub fn aim(view: &Aim, size: [u32; 2]) -> Draw {
    let made = aimed(view, size);
    // The page of letters ran full on the way: once more, on the new one.
    if made.short() { aimed(view, size) } else { made }
}

fn aimed(view: &Aim, size: [u32; 2]) -> Draw {
    /// The panel's edges, the field at the left, the gap after it.
    const PAD: f32 = 14.0;
    const FIELD: [f32; 2] = [92.0, 66.0];
    const GAP: f32 = 20.0;
    let title = |k: f32| Style::new(Face::Display, 21.0 * k, TEXT);
    let figure = |k: f32| Style::new(Face::Strong, 15.5 * k, TEXT);
    let told = [("Yaw", view.yaw), ("Pitch", view.pitch)];
    // A figure's name, itself and the gap before the next: as wide whatever it says.
    let column =
        |k: f32| (text::width("Pitch", &letters::small(k)) + 6.0 * k + text::width("−00.0°", &figure(k)) + 16.0 * k).ceil();
    let wide = |k: f32| {
        let mut p = Paint::new(size, k, view.device, None);
        let first = text::width(&view.title, &title(k)) + 30.0 * k + 2.0 * column(k);
        p.k = k * 0.9;
        (2.0 * PAD + FIELD[0] + GAP + 8.0) * k + first.max(look::hints_width(&p, &view.hints) + 4.0)
    };
    let mut k = scale(size);
    let room = size[0] as f32 - 24.0;
    if wide(k) > room {
        k *= room / wide(k) * 0.99;
    }
    let mut p = Paint::new(size, k, view.device, None);
    let all = p.d.whole();
    let (w, h) = (wide(k).ceil(), (FIELD[1] + 2.0 * PAD) * k);
    let r = Rect::at((all.w() - w) / 2.0, all.h() - h - 26.0 * k, w, h).snapped();
    parts::panel(&mut p.d, r, k);
    p.d.stroke(r, 14.0 * k, (1.5 * k).max(1.0), Fill::Across(PINK.alpha(0.9), ORANGE.alpha(0.5), 0.0));

    // Where it points, of all it can.
    let f = Rect::at(r.x0 + PAD * k, r.y0 + PAD * k, FIELD[0] * k, FIELD[1] * k).snapped();
    parts::card(&mut p.d, f, k);
    p.d.stroke(f, 9.0 * k, k.max(1.0), WHITE.alpha(0.14));
    let [x, y] = f.center();
    let hair = k.max(1.0);
    p.d.line([f.x0 + 6.0 * k, y], [f.x1 - 6.0 * k, y], hair, WHITE.alpha(0.16));
    p.d.line([x, f.y0 + 6.0 * k], [x, f.y1 - 6.0 * k], hair, WHITE.alpha(0.16));
    let share = |v: f32, most: f32| if most > 0.0 { (v / most).clamp(-1.0, 1.0) } else { 0.0 };
    let reach = f.inset(9.0 * k, 9.0 * k);
    let at = [x + share(view.yaw, view.most[0]) * reach.w() / 2.0, y + share(view.pitch, view.most[1]) * reach.h() / 2.0];
    p.d.line([x, y], at, 2.0 * k, PINK.alpha(0.45));
    p.d.glow(
        Rect::new(at[0] - 5.0 * k, at[1] - 5.0 * k, at[0] + 5.0 * k, at[1] + 5.0 * k),
        5.0 * k,
        8.0 * k,
        PINK.alpha(0.7),
    );
    p.d.disc(at, 5.5 * k, Fill::Across(PINK, ORANGE, 0.8));

    let line = Rect::new(f.x1 + GAP * k, f.y0 + 1.0 * k, r.x1 - (PAD + 6.0) * k, f.y0 + 29.0 * k);
    p.label(line, Align::Left, &view.title, &title(k));
    for (i, (name, v)) in told.iter().enumerate() {
        let x1 = line.x1 - column(k) * (1 - i) as f32;
        let figure = figure(k).colored(if v.abs() < 0.05 { FAINT } else { ORANGE.mix(WHITE, 0.25) });
        let sign = if *v <= -0.05 {
            "−"
        } else if *v >= 0.05 {
            "+"
        } else {
            ""
        };
        let value = Rect { x0: x1 - text::width("−00.0°", &figure) - 1.0, x1, ..line };
        p.label(value, Align::Right, &format!("{sign}{:.1}°", v.abs()), &figure);
        p.label(
            Rect::new(value.x0 - 60.0 * k, line.y0, value.x0 - 6.0 * k, line.y1),
            Align::Right,
            name,
            &letters::small(k).colored(SOFT),
        );
    }
    p.k = k * 0.9;
    look::hints(&mut p, Rect::new(line.x0, f.y1 - 28.0 * k, line.x1 + 2.0, f.y1), &view.hints, Align::Left);
    p.d
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    const SIZES: [[u32; 2]; 9] = [
        [1280, 720],
        [1366, 768],
        [1920, 1080],
        [1920, 1200],
        [2560, 1080],
        [3440, 1440],
        [3840, 2160],
        [5120, 1440],
        [1024, 768],
    ];
    const DEVICES: [Device; 3] = [Device::Keyboard, Device::Xbox, Device::PlayStation];

    fn row(section: Option<&str>, label: &str, control: Control) -> Row {
        Row { section: section.map(Into::into), label: label.into(), control, ..Row::default() }
    }

    fn cap(device: Device, pad: PadKey, name: &str) -> Cap {
        if device == Device::Keyboard { Cap::Key(name.into()) } else { Cap::Pad(pad) }
    }

    /// Every control, more rows than a low picture has room for, a palette.
    fn view(device: Device) -> View {
        let slider = |text: &str, share| Control::Slider { text: text.into(), share };
        let mut rows = vec![
            row(Some("Gauge"), "Layout", Control::Choice { text: "Dial".into(), at: 0, count: 6 }),
            row(None, "Scale", slider("1.00x", 0.25)),
            row(None, "Shown on foot", Control::Switch(true)),
            Row {
                swatch: Some(TEAL),
                ..row(Some("Colours"), "Redline", Control::Choice { text: "Neon green #2EE86C".into(), at: 0, count: 0 })
            },
            Row { under: true, swatch: Some(RED), ..row(None, "Red", slider("46", 0.18)) },
            Row { under: true, swatch: Some(GREEN), ..row(None, "Green", slider("232", 0.91)) },
            row(Some("Keys"), "Key", Control::Keys { caps: vec![Cap::Key("F9".into())], waiting: false }),
            Row {
                steps: true,
                ..row(
                    None,
                    "On the pad",
                    Control::Keys { caps: vec![Cap::Pad(PadKey::Down), Cap::Pad(PadKey::Rb)], waiting: false },
                )
            },
            row(None, "Another key", Control::Keys { caps: Vec::new(), waiting: false }),
            Row {
                badge: Some(("your seat".into(), Tone::Accent)),
                ..row(None, "Sun visor", Control::Choice { text: "Up".into(), at: 0, count: 2 })
            },
            Row { sub: "Yaw +12°, pitch −3°".into(), ..row(None, "Left mirror", Control::Button("Aim".into())) },
            Row { off: true, ..row(None, "Right mirror", Control::Text("Enter a vehicle".into(), Tone::Dim)) },
        ];
        rows.extend((0..6).map(|i| row(None, &format!("Seat height {i}"), slider("+0.075 m", 0.65))));
        rows.push(row(Some(""), "Reset all", Control::Button("Reset".into())));
        let colors = (0..20).map(|i| (format!("Colour {i}"), (i > 0).then(|| PINK.mix(TEAL, i as f32 / 19.0)))).collect();
        let hint = |caps: Vec<Cap>, text: &str| Hint { caps, text: text.into() };
        View {
            name: "First person".into(),
            tag: "AND DRIVING · VILLAIN-FPV 1.4.0".into(),
            chip: Some(("Live preview".into(), Tone::Good)),
            tabs: ["HUD", "Colors", "Shifting", "Cam/FOV", "Vehicle", "Mirrors"].map(Into::into).to_vec(),
            tab: 1,
            rows,
            cursor: 3,
            palette: Some(Palette { title: "Redline".into(), colors, at: Some(18) }),
            note: "The mirrors show the reflections as the game renders them.".into(),
            hints: vec![
                hint(vec![cap(device, PadKey::UpDown, "↑")], "Move"),
                hint(vec![cap(device, PadKey::LeftRight, "←")], "Change"),
                hint(vec![cap(device, PadKey::A, "Enter")], "Select"),
                hint(vec![cap(device, PadKey::B, "Esc")], "Close"),
            ],
            device,
        }
    }

    fn settled(scene: &mut Scene, view: &View, size: [u32; 2]) -> Drawn {
        scene.side(view, size, 0.016, None);
        // (Other tests write on the letters' page too: once more where it ran full.)
        (0..4).map(|_| scene.side(view, size, 10.0, None)).find(|d| !d.scene.short()).expect("room for the letters")
    }

    fn hit(drawn: &Drawn, what: Hot) -> Option<Rect> {
        drawn.hits.iter().find(|h| h.what == what).map(|h| h.rect)
    }

    #[test]
    fn nothing_overlaps_and_all_can_be_reached_at_every_size() {
        use super::super::Hot::{Less, More, Row as On, Tab, Track};
        for size in SIZES {
            for device in DEVICES {
                let (view, mut scene) = (view(device), Scene::default());
                assert!(scene.side(&view, size, 0.016, None).moving, "it opens");
                let drawn = settled(&mut scene, &view, size);
                assert!(!drawn.moving, "still");
                let whole = drawn.scene.whole();
                assert!(
                    drawn.panel.cut(whole) == drawn.panel && drawn.panel.w() < whole.w() * 0.6,
                    "{size:?} {:?}",
                    drawn.panel
                );
                for (i, h) in drawn.hits.iter().enumerate() {
                    assert!(!h.rect.is_empty() && h.rect.cut(drawn.panel) == h.rect, "{size:?} {h:?} leaves the menu");
                    // Rows hold what is on them; nothing else lies over another.
                    for o in &drawn.hits[i + 1..] {
                        assert!(
                            matches!(h.what, Hot::Menu(On(_))) || h.rect.cut(o.rect).is_empty(),
                            "{size:?}: {h:?} under {o:?}"
                        );
                    }
                }
                let texts = &scene.motion.texts;
                for (i, (a, said, _)) in texts.iter().enumerate() {
                    assert!(a.cut(drawn.panel) == *a, "{size:?}: {said} leaves the menu");
                    for (b, other, _) in &texts[i + 1..] {
                        assert!(a.cut(*b).is_empty(), "{size:?} {device:?}: {said:?} {a:?} over {other:?} {b:?}");
                    }
                }
                let on = |what| hit(&drawn, what).is_some();
                assert!(
                    on(Hot::Close) && (0..6).all(|i| on(Hot::Menu(Tab(i)))) && (0..20).all(|i| on(Hot::Color(i))),
                    "{size:?}"
                );
                assert!(texts.iter().any(|t| t.1 == "MIRRORS"), "{size:?} {device:?}: every tab has its name");
                assert_eq!(
                    drawn.hits.iter().filter(|h| matches!(h.what, Hot::Menu(super::super::Hot::Bar { .. }))).count(),
                    1,
                    "{size:?}"
                );
                for (i, row) in view.rows.iter().enumerate() {
                    // The rows cut by the list's end aside.
                    let Some(_) = hit(&drawn, Hot::Menu(On(i))).filter(|r| r.h() > 30.0) else { continue };
                    let arrows = (matches!(row.control, Control::Choice { .. }) || row.steps) && !row.off;
                    assert_eq!((on(Hot::Menu(Less(i))), on(Hot::Menu(More(i)))), (arrows, arrows), "{}", row.label);
                    let track = drawn.hits.iter().any(|h| matches!(h.what, Hot::Menu(Track { row, .. }) if row == i));
                    assert_eq!(track, matches!(row.control, Control::Slider { .. }), "{}", row.label);
                }
                assert!(scene.motion.list.h() > 100.0, "{size:?}: rows in view");
                if device == Device::Keyboard {
                    crate::soft::keep(&format!("side-{}", size[0]), &drawn.scene);
                }
            }
        }
    }

    #[test]
    fn it_is_as_high_as_its_rows_and_scrolls_where_they_are_more() {
        let size = [1920, 1080];
        let mut view = view(Device::Keyboard);
        let mut scene = Scene::default();
        let full = settled(&mut scene, &view, size);
        assert!(full.panel.h() > 1000.0, "{:?}", full.panel);
        // The wheel, and the cursor going below the last row in view.
        let last = view.rows.len() - 1;
        assert_eq!(hit(&full, Hot::Menu(super::super::Hot::Row(last))), None);
        scene.scroll(100.0);
        assert!(hit(&settled(&mut scene, &view, size), Hot::Menu(super::super::Hot::Row(last))).is_some());
        view.cursor = 0;
        assert!(hit(&settled(&mut scene, &view, size), Hot::Menu(super::super::Hot::Row(last))).is_none());
        view.cursor = last;
        assert!(hit(&settled(&mut scene, &view, size), Hot::Menu(super::super::Hot::Row(last))).is_some());
        view.rows.truncate(4);
        (view.palette, view.note, view.cursor) = (None, String::new(), 0);
        let few = settled(&mut scene, &view, size);
        assert!(few.panel.h() < 560.0 && few.panel.y0 == full.panel.y0, "{:?}", few.panel);
        assert!(!few.hits.iter().any(|h| matches!(h.what, Hot::Menu(super::super::Hot::Bar { .. }) | Hot::Color(_))));
    }

    #[test]
    fn a_row_set_in_and_a_colour_are_drawn_where_they_are_clicked() {
        let size = [1920, 1080];
        let (view, mut scene) = (view(Device::Keyboard), Scene::default());
        let drawn = settled(&mut scene, &view, size);
        let at = |i| hit(&drawn, Hot::Menu(super::super::Hot::Row(i))).unwrap();
        assert_eq!(at(3).x1, at(4).x1);
        assert!(at(4).x0 > at(3).x0 + 30.0, "{:?} {:?}", at(3), at(4));
        // A swatch is a box of its colour where its hit is.
        let r = hit(&drawn, Hot::Color(18)).unwrap();
        let color = PINK.mix(TEAL, 18.0 / 19.0).bits();
        assert!(drawn.scene.prims.iter().any(|p| p.rect == [r.x0, r.y0, r.x1, r.y1] && p.from == color));
        // Under the pointer it is lit, and its name told.
        let r = hit(&drawn, Hot::Color(5)).unwrap();
        scene.side(&view, size, 0.0, Some(r.center()));
        assert!(scene.motion.texts.iter().any(|t| t.1 == "Colour 5"));
    }

    #[test]
    fn the_aim_shows_all_its_keys_at_every_size() {
        let hint = |caps: &[Cap], text: &str| Hint { caps: caps.to_vec(), text: text.into() };
        let key = |name: &str| Cap::Key(name.into());
        for device in DEVICES {
            let hints = if device == Device::Keyboard {
                vec![
                    hint(&[key("W"), key("A"), key("S"), key("D")], "Aim"),
                    hint(&[key("Mouse")], "Look around"),
                    hint(&[key("Q"), key("E")], "Next mirror"),
                    hint(&[key("R")], "Left or right"),
                    hint(&[key("Backspace")], "Reset"),
                    hint(&[key("Enter")], "Save"),
                ]
            } else {
                vec![
                    hint(&[Cap::Pad(PadKey::Ls)], "Aim"),
                    hint(&[Cap::Pad(PadKey::Rs)], "Look around"),
                    hint(&[Cap::Pad(PadKey::Lb), Cap::Pad(PadKey::Rb)], "Next mirror"),
                    hint(&[Cap::Pad(PadKey::Y)], "Left or right"),
                    hint(&[Cap::Pad(PadKey::X)], "Reset"),
                    hint(&[Cap::Pad(PadKey::A)], "Save"),
                ]
            };
            let view = Aim {
                title: "Aiming the rearview mirror".into(),
                yaw: 12.5,
                pitch: -3.25,
                most: [35.0, 25.0],
                hints,
                device,
            };
            for size in SIZES {
                let d = crate::soft::whole(|| aim(&view, size), Draw::short);
                let whole = d.whole();
                let glyphs = d.prims.iter().filter(|p| p.kind == crate::draw::GLYPH).count();
                let none = crate::soft::whole(|| aim(&Aim { hints: Vec::new(), ..view.clone() }, size), Draw::short);
                let letters: usize = view.hints.iter().map(|h| h.text.chars().filter(|c| *c != ' ').count()).sum();
                let without = none.prims.iter().filter(|p| p.kind == crate::draw::GLYPH).count();
                assert!(glyphs >= without + letters, "{size:?} {device:?}: every hint is there");
                let [x0, y0, x1, y1] = d.prims[1].rect;
                assert!(
                    x0 > 0.0 && x1 < whole.x1 && y0 > whole.h() * 0.7 && y1 < whole.y1,
                    "{size:?}: {:?}",
                    d.prims[1].rect
                );
                assert!(((x0 + x1) / 2.0 - whole.center()[0]).abs() <= 1.0, "{size:?}");
                for p in &d.prims {
                    assert!(
                        p.kind == crate::draw::GLOW || (p.rect[0] >= x0 - 2.0 && p.rect[2] <= x1 + 2.0),
                        "{size:?}: {:?} leaves {:?}",
                        p.rect,
                        d.prims[1].rect
                    );
                }
                if size[1] == 1080 && size[0] == 1920 {
                    crate::soft::keep(&format!("aim-{device:?}"), &d);
                }
            }
        }
    }
}
