//! C3MENU3: how a [`Panel`] of text looks (docs/topics/ui.md "The panels of text"): its rows laid out in the interface's
//! own letters, colours and parts, as one scene for all the panels shown.
//!
//! A panel is written on a grid of columns and its letters are not all of one width, so a text's place says how it
//! stands: against the right edge it ends there, in a table whose rows end alike it ends with them, right after the
//! text before it it follows that one, and else it begins at its column.

use larp_ui::draw::Align;
use larp_ui::parts::{self, letters};
use larp_ui::theme::*;
use larp_ui::{Color, Draw, Face, Fill, Rect, Style};

use super::{Band, PLACES, Panel, Place, Row, Slots, Span, Tone, inset};

/// The measures of a panel, in units ([`unit`]): a column's width, the room around its rows, and the rows' heights.
const COLUMN: f32 = 8.6;
const EDGE: [f32; 2] = [20.0, 15.0];
const PLAIN: f32 = 23.0;
const TITLE: f32 = 37.0;
const HEAD: f32 = 40.0;
const RULE: f32 = 9.0;
const BARS: f32 = 74.0;
/// The room under a meter.
const UNDER: f32 = 7.0;

fn high(band: &Band) -> f32 {
    match band {
        Band::Plain | Band::Selected => PLAIN,
        Band::Title => TITLE,
        Band::Rule => RULE,
        Band::Bars(_) => BARS,
        Band::Head => HEAD,
        Band::Meter { thick, .. } => 2.0 + meter(*thick) + UNDER,
    }
}

/// A meter's height.
fn meter(thick: u8) -> f32 {
    f32::from(thick) + 3.0
}

/// A panel's size in units.
fn takes(p: &Panel) -> [f32; 2] {
    let mut rows: f32 = p.rows.iter().map(|r| high(&r.band)).sum();
    if matches!(p.rows.last(), Some(Row { band: Band::Meter { .. }, .. })) {
        rows -= UNDER; // (nothing stands under it but the panel's edge)
    }
    [f32::from(p.columns) * COLUMN + 2.0 * EDGE[0], rows + 2.0 * EDGE[1]]
}

/// How much of its size a panel has in a picture of `size`: 1, or what fits it with a gap from every edge.
pub(super) fn fits(p: &Panel, size: [u32; 2]) -> f32 {
    let (u, gap) = (unit(size), 2.0 * inset(size[1]) as f32);
    let of = takes(p);
    [0, 1].map(|i| (size[i] as f32 - gap) / (of[i] * u)).into_iter().fold(1.0, f32::min)
}

/// All the panels shown, for a picture of `size`.
pub(super) fn scene(slots: &Slots, size: [u32; 2]) -> Draw {
    let mut d = Draw::new(size);
    for place in PLACES {
        if let Some(p) = &slots[place as usize] {
            panel(&mut d, p, place, size);
        }
    }
    d
}

/// Where `p` stands at `place`.
fn stands(p: &Panel, place: Place, size: [u32; 2]) -> (Rect, f32) {
    let u = unit(size) * fits(p, size);
    let [w, h] = takes(p).map(|v| v * u);
    let [width, height] = size.map(|v| v as f32);
    let inset = inset(size[1]) as f32;
    let y = match place {
        Place::Top => inset,
        Place::Low => height - inset - h,
        Place::Card | Place::Middle => (height - h) / 2.0,
    };
    (Rect::at((width - w) / 2.0, y, w, h).snapped(), u)
}

fn panel(d: &mut Draw, p: &Panel, place: Place, size: [u32; 2]) {
    let (r, u) = stands(p, place, size);
    parts::panel(d, r, u);
    let mut y = r.y0 + EDGE[1] * u;
    for row in &p.rows {
        let high = high(&row.band) * u;
        let at = Rect::new(r.x0 + EDGE[0] * u, y, r.x1 - EDGE[0] * u, y + high);
        y += high;
        match &row.band {
            Band::Meter { parts: of, mark, thick } => {
                let bar = Rect::at(at.x0, at.y0 + 2.0 * u, at.w(), meter(*thick) * u);
                let share = |v: u16| f32::from(v) / f32::from(u16::MAX);
                match of[..] {
                    [(filled, _)] => parts::bar(d, bar, share(filled), mark.map(share), parts::sunset(), u),
                    _ => {
                        let of: Vec<(f32, Color)> = of.iter().map(|&(v, [r, g, b])| (share(v), Color::rgb(r, g, b))).collect();
                        parts::parts(d, bar, &of, u);
                    }
                }
            }
            Band::Rule => hair(d, at.x0, at.x1, at.center()[1], u),
            Band::Bars(bars) => graph(d, Rect::new(at.x0, at.y0 + 6.0 * u, at.x1, at.y1 - 4.0 * u), bars),
            Band::Title => {
                hair(d, at.x0, at.x1, at.y1 - 6.0 * u, u);
                spans(d, p, row, Rect::new(at.x0, at.y0, at.x1, at.y1 - 11.0 * u), u);
            }
            Band::Selected => {
                parts::card_picked(d, at.inset(-6.0 * u, 0.0), u);
                spans(d, p, row, at, u);
            }
            Band::Plain | Band::Head => spans(d, p, row, at, u),
        }
    }
}

fn hair(d: &mut Draw, x0: f32, x1: f32, y: f32, u: f32) {
    d.rect(Rect::at(x0, y.round(), x1 - x0, u.max(1.0).round()), 0.0, WHITE.alpha(0.1));
}

/// A graph of upright bars, each on whole pixels so that all are sharp.
fn graph(d: &mut Draw, r: Rect, bars: &[(u8, Tone)]) {
    let foot = r.y1.round();
    d.rect(Rect::new(r.x0, foot, r.x1, foot + 1.0), 0.0, WHITE.alpha(0.12));
    let at = |i: usize| (r.x0 + r.w() * i as f32 / bars.len() as f32).round();
    for (i, &(of, tone)) in bars.iter().enumerate().filter(|(_, b)| b.0 > 0) {
        let color = color(tone);
        let top = foot - (r.h() * f32::from(of) / 255.0).max(1.0);
        d.rect(Rect::new(at(i), top, at(i + 1), foot), 0.0, Fill::Across(color, color.alpha(0.45), std::f32::consts::FRAC_PI_2));
    }
}

fn color(tone: Tone) -> Color {
    match tone {
        Tone::Heading => TEXT,
        Tone::Text => TEXT.mix(SOFT, 0.45),
        Tone::Dim => SOFT.mix(FAINT, 0.6),
        Tone::Value => BLUE.mix(TEXT, 0.45),
        Tone::Fixed => YELLOW,
        Tone::Now => GREEN,
        Tone::Later => ORANGE,
        Tone::Rgb([r, g, b]) => Color::rgb(r, g, b),
    }
}

/// The letters of the span `n` of a row.
fn style(band: &Band, n: usize, tone: Tone, u: f32) -> Style {
    match (band, n, tone) {
        (Band::Head, 0, _) => letters::figure(29.0, u),
        (Band::Title, 0, _) => Style::new(Face::Title, 21.0 * u, TEXT),
        (_, _, Tone::Dim | Tone::Text) => letters::body(u),
        _ => Style::new(Face::Strong, 15.0 * u, TEXT),
    }
    .colored(color(tone))
}

/// How a span stands: at its column's left, against its last column's right, or after the one before it (columns).
#[derive(Clone, Copy, Debug, PartialEq)]
enum Stand {
    Begins(u16),
    Ends(u16),
    Follows(u16),
}

/// The column after a span's last letter.
fn end(s: &Span) -> u16 {
    s.column + s.text.chars().count() as u16
}

fn stand(p: &Panel, row: &Row, n: usize) -> Stand {
    let s = &row.spans[n];
    let end_of = end(s);
    let gap = n.checked_sub(1).map(|b| s.column.saturating_sub(end(&row.spans[b])));
    // A row that is one text in several tones: its places meet the table's columns by chance only.
    let flows = row.spans.len() > 2 && row.spans[0].column <= 1 && row.spans.windows(2).all(|w| w[1].column.saturating_sub(end(&w[0])) <= 2);
    if let (true, Some(gap)) = (flows, gap) {
        return Stand::Follows(gap);
    }
    let others = |same: &dyn Fn(&Span) -> bool| p.rows.iter().filter(|r| !std::ptr::eq(*r, row)).filter(|r| r.spans.iter().any(same)).count();
    let (starts, ends) = (others(&|o| o.column == s.column), others(&|o| end(o) == end_of));
    if (n > 0 && end_of + 1 >= p.columns) || (ends > 1 && ends > starts) {
        return Stand::Ends(end_of);
    }
    match gap {
        Some(gap @ 0..=2) if starts == 0 => Stand::Follows(gap),
        _ => Stand::Begins(s.column),
    }
}

/// A row's texts in `r`, each cut short where the next one begins.
fn spans(d: &mut Draw, p: &Panel, row: &Row, r: Rect, u: f32) {
    let column = r.w() / f32::from(p.columns.max(1));
    // Where each begins and what it may take: from the last one back, as one that ends at a column takes what it needs.
    let styles: Vec<Style> = row.spans.iter().enumerate().map(|(n, s)| style(&row.band, n, s.tone, u)).collect();
    let mut from: Vec<Option<f32>> = vec![None; row.spans.len()];
    for (n, s) in row.spans.iter().enumerate() {
        from[n] = match stand(p, row, n) {
            // (A column of its own at the panel's edges is the edge: the panel has its room around it.)
            Stand::Begins(0 | 1) => Some(r.x0),
            Stand::Begins(c) => Some(r.x0 + column * f32::from(c)),
            Stand::Ends(c) if c + 1 >= p.columns => Some(r.x1 - d.width(&s.text, &styles[n])),
            Stand::Ends(c) => Some(r.x0 + column * f32::from(c) - d.width(&s.text, &styles[n])),
            Stand::Follows(_) => None, // (known once the one before it is drawn)
        };
    }
    let mut after = r.x0;
    for (n, s) in row.spans.iter().enumerate() {
        let x = from[n].unwrap_or(after + 9.0 * u).max(r.x0);
        let next = from[n + 1..].iter().flatten().next().map_or(r.x1, |x| x - 8.0 * u);
        if next > x {
            after = d.label(Rect::new(x, r.y0, next, r.y1), Align::Left, &s.text, &styles[n]).x1;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::fits_whole;
    use super::*;
    use crate::benchhud::{right, row, span};

    /// Pictures of every shape the menu offers.
    const SIZES: [[u32; 2]; 7] = [[1280, 720], [1920, 1080], [2560, 1440], [3840, 2160], [3440, 1440], [5120, 1440], [1680, 1050]];

    fn table() -> Panel {
        let line = |n: &str, name: &str, fps: &str, low: &str| {
            row(vec![span(1, n, Tone::Value), span(4, name, Tone::Text), right(34, 0, fps, Tone::Now), right(42, 0, low, Tone::Text)])
        };
        Panel {
            columns: 66,
            rows: vec![
                Row { band: Band::Title, spans: vec![span(1, "Benchmark", Tone::Heading), span(20, "Living world", Tone::Value), right(66, 1, "DLSS Quality, RT on", Tone::Dim)] },
                Row { band: Band::Head, spans: vec![span(1, "63.4 fps", Tone::Now), span(20, "1% low 48.0", Tone::Text), right(66, 1, "+2.1 fps", Tone::Now)] },
                Row { band: Band::Bars((0..264).map(|i| ((120 + i / 3) as u8, Tone::Now)).collect()), spans: Vec::new() },
                row(vec![right(34, 0, "fps", Tone::Dim), right(42, 0, "1% low", Tone::Dim)]),
                line("1", "Downtown", "58.9", "44.0"),
                line("10", "Suburbs South", "163.4", "101.0"),
                row(vec![span(1, "look", Tone::Dim), span(6, "61", Tone::Text), span(10, "route", Tone::Dim), span(16, "66", Tone::Text)]),
                row(vec![span(6, "1", Tone::Value), span(20, "2", Tone::Value), span(38, "3", Tone::Value)]),
                row(vec![span(1, "probe-bench-2026-12-27.csv", Tone::Dim)]),
            ],
        }
    }

    /// A text stands as its place on the grid means it.
    #[test]
    fn a_texts_place_says_how_it_stands() {
        let p = table();
        let of = |r: usize| (0..p.rows[r].spans.len()).map(|n| stand(&p, &p.rows[r], n)).collect::<Vec<_>>();
        use Stand::*;
        assert_eq!(of(0), [Begins(1), Begins(20), Ends(65)]);
        assert_eq!(of(1), [Begins(1), Begins(20), Ends(65)]);
        assert_eq!(of(3), [Ends(34), Ends(42)]);
        assert_eq!(of(4), [Begins(1), Begins(4), Ends(34), Ends(42)]);
        assert_eq!(of(5), [Begins(1), Begins(4), Ends(34), Ends(42)]);
        // (One of its places is that of a number in the row under it.)
        assert_eq!(of(6), [Begins(1), Follows(1), Follows(2), Follows(1)]);
        assert_eq!(of(7), [Begins(6), Begins(20), Begins(38)]);
    }

    fn all() -> Slots {
        let strip = Panel {
            columns: 64,
            rows: vec![
                row(vec![
                    span(0, "Pass 1/2 2/3", Tone::Value),
                    span(13, "Suburbs South", Tone::Heading),
                    span(38, "look 2/2", Tone::Dim),
                    span(50, "40 fps", Tone::Later),
                    right(64, 0, "1:34", Tone::Text),
                ]),
                Row { band: Band::Meter { parts: vec![(20_000, [120, 170, 255])], mark: None, thick: 4 }, spans: Vec::new() },
            ],
        };
        let progress = Panel {
            columns: 40,
            rows: vec![
                row(vec![span(0, "Compiling pipelines", Tone::Text), right(40, 0, "12345 / 35738", Tone::Value)]),
                Row { band: Band::Meter { parts: vec![(23_000, [120, 170, 255])], mark: None, thick: 4 }, spans: Vec::new() },
            ],
        };
        [None, Some(strip), Some(table()), Some(progress)]
    }

    fn card() -> Panel {
        Panel {
            columns: 50,
            rows: vec![
                Row { band: Band::Head, spans: vec![span(0, "Suburbs South", Tone::Heading), right(50, 0, "2/3", Tone::Value)] },
                Row { band: Band::Meter { parts: vec![(30_000, [120, 170, 255])], mark: None, thick: 4 }, spans: Vec::new() },
                row(vec![span(0, "62 fps so far", Tone::Now), right(50, 0, "0:44 left", Tone::Text)]),
            ],
        }
    }

    /// Nothing of a panel stands outside it, and no panel outside the picture, at any size.
    #[test]
    fn the_panels_stand_whole_in_the_picture() {
        for size in SIZES {
            for place in PLACES {
                let mut slots: Slots = Default::default();
                let p = all()[place as usize].clone().unwrap_or_else(card);
                slots[place as usize] = Some(p.clone());
                let d = scene(&slots, size);
                assert!(!d.short());
                let (r, _) = stands(&p, place, size);
                let whole = d.whole();
                assert!(r.x0 >= 0.0 && r.y0 > 0.0 && r.x1 <= whole.x1 && r.y1 < whole.y1, "{size:?} {place:?}: {r:?}");
                // (The panel itself is a shadow and two shapes; its shadow reaches out.)
                for q in &d.prims[3..] {
                    let [x0, y0, x1, y1] = q.rect;
                    assert!(x0 >= r.x0 - 1.0 && x1 <= r.x1 + 1.0 && y0 >= r.y0 - 1.0 && y1 <= r.y1 + 1.0, "{size:?} {place:?}: {:?} of {r:?}", q.rect);
                }
            }
        }
    }

    /// A panel too tall for the picture is made smaller, one with room is not.
    #[test]
    fn a_tall_panel_is_drawn_smaller() {
        let p = table();
        assert!(fits_whole(&p, 1280, 720) && fits_whole(&p, 3440, 1440));
        let tall = Panel { rows: vec![row(vec![span(1, "a row", Tone::Text)]); 60], ..p };
        assert!(!fits_whole(&tall, 1920, 1080));
        let (r, _) = stands(&tall, Place::Middle, [1920, 1080]);
        assert!(r.y0 >= 12.0 && r.y1 <= 1068.0, "{r:?}");
    }

    /// The panels as a person sees them (`LARP_UI_PICTURES`: the folder they are written to).
    #[test]
    fn the_panels_for_the_eye() {
        if std::env::var("LARP_UI_PICTURES").is_err() {
            return;
        }
        for size in [[1280, 720], [2560, 1440]] {
            larp_ui::soft::keep(&format!("panels-{}x{}", size[0], size[1]), &scene(&all(), size));
            let mut slots: Slots = Default::default();
            slots[Place::Card as usize] = Some(card());
            larp_ui::soft::keep(&format!("card-{}x{}", size[0], size[1]), &scene(&slots, size));
        }
    }
}
