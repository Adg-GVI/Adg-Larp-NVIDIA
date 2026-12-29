//! The parts that the F10 menu, the F3 stats, the Z-ROX menu and the first-person add-on's are all built of, so that
//! they are one interface (the user, 2026-12-27; docs/topics/ui.md "One style"): a scene draws a panel, a heading, a
//! chip, a bar, a ring, a key or a switch with these and not by itself. `u` is the scene's unit
//! ([`crate::theme::unit`], smaller where it must be).

use crate::draw::{Align, Rect};
use crate::menu::{Cap, Device, PadKey};
use crate::theme::*;
use crate::{Color, Draw, Face, Fill, Icon, Style};

const DOWN: f32 = std::f32::consts::FRAC_PI_2;
const BLACK: Color = Color::rgb(0, 0, 0);

/// The sunset every main thing is filled with.
pub fn sunset() -> Fill {
    Fill::Across(PINK, ORANGE, 0.0)
}

/// Letters by what they are for. Sizes are at 1080 rows.
pub mod letters {
    use super::*;

    /// A page's name.
    pub fn title(u: f32) -> Style {
        Style::new(Face::Display, 34.0 * u, TEXT)
    }
    /// A section's name, in capitals.
    pub fn section(u: f32) -> Style {
        Style::new(Face::Title, 15.0 * u, SOFT).spaced(0.08)
    }
    /// A row's name, a button's word.
    pub fn label(u: f32) -> Style {
        Style::new(Face::Strong, 17.0 * u, TEXT)
    }
    pub fn body(u: f32) -> Style {
        Style::new(Face::Body, 15.0 * u, SOFT)
    }
    pub fn small(u: f32) -> Style {
        Style::new(Face::Body, 12.5 * u, FAINT)
    }
    /// A figure of `px` rows' height at 1080.
    pub fn figure(px: f32, u: f32) -> Style {
        Style::new(Face::Figures, px * u, TEXT)
    }
}

/// The ground everything stands on: dark, a little see-through, round, with a light edge and a shadow.
pub fn panel(d: &mut Draw, r: Rect, u: f32) {
    let round = 14.0 * u;
    d.glow(r.moved(0.0, 6.0 * u), round, 22.0 * u, BLACK.alpha(0.5));
    d.rect(r, round, Fill::Across(NIGHT.alpha(0.93), DUSK.alpha(0.88), 1.0));
    d.stroke(r, round, u.max(1.0), WHITE.alpha(0.09));
}

/// A card on a panel: a group of rows or figures.
pub fn card(d: &mut Draw, r: Rect, u: f32) {
    d.rect(r, 9.0 * u, WHITE.alpha(0.045));
}

/// The card the cursor is on.
pub fn card_picked(d: &mut Draw, r: Rect, u: f32) {
    d.rect(r, 9.0 * u, Fill::Across(PINK.alpha(0.34), ORANGE.alpha(0.16), 0.0));
    d.stroke(r, 9.0 * u, (1.5 * u).max(1.0), Fill::Across(PINK, ORANGE.alpha(0.6), 0.0));
}

/// A section's name after a bar of `accent`, its text's baseline at `baseline`; where the text ends.
pub fn heading(d: &mut Draw, x: f32, baseline: f32, text: &str, accent: Color, u: f32) -> f32 {
    let style = letters::section(u);
    let high = 15.0 * u;
    let mid = baseline - crate::text::cap(&style) / 2.0;
    d.rect(Rect::at(x, mid - high / 2.0, 3.0 * u, high), 1.5 * u, accent);
    d.text(x + 10.0 * u, baseline, &text.to_uppercase(), &style.colored(accent.mix(TEXT, 0.55)))
}

/// A menu's banner: its name in letters of `px` units before a sun going down behind palms, those `right` units from
/// its right end, and `tag` in the sea under the name; where the name ends.
pub fn banner(d: &mut Draw, b: Rect, name: &str, px: f32, tag: &str, right: f32, u: f32) -> f32 {
    let round = 9.0 * u;
    let (sky, low) = (Color::rgb(66, 20, 104), Color::rgb(255, 96, 128));
    d.rect(b, round, Fill::Across(sky, low, DOWN));
    let sea = (b.y1 - 20.0 * u).round();
    let sun = [b.x1 - (92.0 + right) * u, sea];
    let radius = 40.0 * u;
    d.clip(Rect::new(b.x0, b.y0, b.x1, sea));
    let shine = Rect::new(sun[0] - radius, sun[1] - radius, sun[0] + radius, sun[1] + radius);
    d.glow(shine, radius, 26.0 * u, ORANGE.alpha(0.5));
    d.disc(sun, radius, Fill::Across(Color::rgb(255, 226, 120), PINK, DOWN));
    // The sky shows through it in bands, closer and thinner the higher.
    for (up, thick) in [(5.0, 3.4), (12.0, 2.6), (18.5, 1.8), (24.5, 1.1)] {
        let y = sea - up * u;
        let t = (y - b.y0) / b.h();
        d.rect(Rect::new(sun[0] - radius, y - thick * u / 2.0, sun[0] + radius, y + thick * u / 2.0), 0.0, sky.mix(low, t));
    }
    d.unclip();
    // The sea: the banner's own round foot, darker, and the sun's path on it.
    d.clip(Rect::new(b.x0, sea, b.x1, b.y1));
    d.rect(b, round, Color::rgb(52, 14, 70).alpha(0.82));
    d.unclip();
    for (down, half, a) in [(3.0, 34.0, 0.9), (8.0, 23.0, 0.65), (13.0, 13.0, 0.4)] {
        let y = sea + down * u;
        d.line([sun[0] - half * u, y], [sun[0] + half * u, y], (1.6 * u).max(1.0), ORANGE.alpha(a));
    }
    // Palms: their icon's foot stands 10/24 of its size under its middle.
    for (x, size) in [(38.0, 66.0), (142.0, 44.0)] {
        d.icon(Icon::Palm, [b.x1 - (x + right) * u, sea - (size * 0.40 - 1.5) * u], size * u, NIGHT);
    }
    let style = Style::new(Face::Display, px * u, WHITE).spaced(0.03);
    let at = b.x0 + 16.0 * u;
    d.text(at, sea - 13.0 * u + (2.0 * u).round(), name, &style.colored(NIGHT.alpha(0.45)));
    let end = d.text(at, sea - 13.0 * u, name, &style);
    let small = Style::new(Face::Strong, 11.5 * u, WHITE.alpha(0.82)).spaced(0.16);
    let line = Rect::new(at + u, sea, sun[0] - 50.0 * u, b.y1);
    d.label(line, Align::Left, tag, &small);
    end
}

fn chip_letters(u: f32) -> Style {
    Style::new(Face::Strong, 12.5 * u, TEXT)
}

/// How wide [`chip`] is.
pub fn chip_width(d: &Draw, text: &str, u: f32) -> f32 {
    d.width(text, &chip_letters(u)) + 16.0 * u
}

/// Small words in a box of `color`, its left edge at `x`, its middle at `mid`; the box.
pub fn chip(d: &mut Draw, x: f32, mid: f32, text: &str, color: Color, u: f32) -> Rect {
    let r = Rect::at(x, mid - 11.0 * u, chip_width(d, text, u), 22.0 * u);
    d.rect(r, 6.0 * u, color.alpha(0.2));
    d.stroke(r, 6.0 * u, u.max(1.0), color.alpha(0.45));
    d.label(r, Align::Center, text, &chip_letters(u).colored(color.mix(WHITE, 0.45)));
    r
}

/// A bar filled to `share` (0 to 1), with a mark across it at `mark`.
pub fn bar(d: &mut Draw, r: Rect, share: f32, mark: Option<f32>, fill: impl Into<Fill>, u: f32) {
    let round = r.h() / 2.0;
    d.rect(r, round, WHITE.alpha(0.1));
    let wide = r.w() * share.clamp(0.0, 1.0);
    if wide >= 1.0 {
        d.rect(Rect::at(r.x0, r.y0, wide.max(r.h()), r.h()), round, fill);
    }
    if let Some(mark) = mark {
        let x = r.x0 + r.w() * mark.clamp(0.0, 1.0);
        d.rect(Rect::at(x - u, r.y0 - 2.0 * u, 2.0 * u, r.h() + 4.0 * u), u, WHITE.alpha(0.75));
    }
}

/// A bar of parts one after another, each its share of the whole bar.
pub fn parts(d: &mut Draw, r: Rect, parts: &[(f32, Color)], u: f32) {
    d.rect(r, 3.0 * u, WHITE.alpha(0.08));
    let mut x = r.x0;
    for &(share, color) in parts {
        let to = (x + r.w() * share.max(0.0)).min(r.x1);
        if to - x > 0.4 {
            // A hair between two parts, where they are wide enough for one.
            let gap = if to - x > 4.0 * u { u } else { 0.0 };
            d.rect(Rect::new(x, r.y0, to - gap, r.y1), 2.0 * u, color);
        }
        x = to;
    }
}

/// A ring filled to `share` with the figure in it and `name` below: "31%" over "Process".
pub fn ring(d: &mut Draw, center: [f32; 2], radius: f32, share: Option<f32>, name: &str, color: Color, u: f32) {
    let wide = radius * 0.2;
    d.arc(center, radius, wide, 0.0, 1.0, WHITE.alpha(0.1));
    if let Some(share) = share.filter(|&s| s > 0.004) {
        d.arc(center, radius, wide, 0.0, share.min(1.0), color);
    }
    let text = share.map_or("—".to_owned(), |s| format!("{:.0}%", s * 100.0));
    let [x, y] = center;
    let at = Rect::new(x - radius, y - radius * 0.5, x + radius, y + radius * 0.5);
    d.label(at, Align::Center, &text, &Style::new(Face::Figures, radius * 0.56, TEXT));
    let under = Rect::new(x - radius * 1.6, y + radius + 3.0 * u, x + radius * 1.6, y + radius + 19.0 * u);
    d.label(under, Align::Center, name, &letters::small(u).colored(SOFT));
}

/// A switch, `on` from 0 to 1 (what is between, while it moves), its right edge at `right`; its box.
pub fn switch(d: &mut Draw, right: f32, mid: f32, on: f32, u: f32) -> Rect {
    let r = Rect::at(right - 44.0 * u, mid - 12.0 * u, 44.0 * u, 24.0 * u);
    d.rect(r, 12.0 * u, WHITE.alpha(0.14));
    if on > 0.01 {
        d.fade(on.min(1.0));
        d.rect(r, 12.0 * u, sunset());
        d.unfade();
    }
    let x = r.x0 + 12.0 * u + (r.w() - 24.0 * u) * on.clamp(0.0, 1.0);
    d.disc([x, mid + u], 9.0 * u, BLACK.alpha(0.25));
    d.disc([x, mid], 9.0 * u, WHITE);
    r
}

fn key_letters(u: f32) -> Style {
    Style::new(Face::Strong, 13.0 * u, TEXT)
}

/// How wide [`cap`] is.
pub fn cap_width(d: &Draw, cap: &Cap, u: f32) -> f32 {
    use PadKey::*;
    match cap {
        Cap::Key(name) => (d.width(name, &key_letters(u)) + 14.0 * u).max(24.0 * u),
        Cap::Pad(A | B | X | Y | LeftRight | UpDown | Up | Down | Left | Right | Ls | Rs) => 24.0 * u,
        Cap::Pad(_) => 32.0 * u,
    }
}

/// A key or a pad's button as the player sees it on what they hold; where it ends.
pub fn cap(d: &mut Draw, x: f32, mid: f32, cap: &Cap, device: Device, u: f32) -> f32 {
    let r = Rect::at(x, mid - 12.0 * u, cap_width(d, cap, u), 24.0 * u);
    match cap {
        Cap::Key(name) => {
            d.rect(r.moved(0.0, 1.5 * u), 5.0 * u, BLACK.alpha(0.45));
            d.rect(r, 5.0 * u, Fill::Across(WHITE.alpha(0.24), WHITE.alpha(0.12), DOWN));
            d.stroke(r, 5.0 * u, u.max(1.0), WHITE.alpha(0.22));
            d.label(r, Align::Center, name, &key_letters(u));
        }
        Cap::Pad(key) => pad(d, r, *key, device, u),
    }
    r.x1
}

fn pad(d: &mut Draw, r: Rect, key: PadKey, device: Device, u: f32) {
    let sony = device == Device::PlayStation;
    let word = |d: &mut Draw, text: &str| {
        d.rect(r, 7.0 * u, WHITE.alpha(0.16));
        d.stroke(r, 7.0 * u, u.max(1.0), WHITE.alpha(0.25));
        d.label(r, Align::Center, text, &Style::new(Face::Strong, 12.5 * u, TEXT));
    };
    let [x, y] = r.center();
    match key {
        PadKey::A | PadKey::B | PadKey::X | PadKey::Y => face(d, r, key, sony, u),
        PadKey::Lb => word(d, if sony { "L1" } else { "LB" }),
        PadKey::Rb => word(d, if sony { "R1" } else { "RB" }),
        PadKey::Lt => word(d, if sony { "L2" } else { "LT" }),
        PadKey::Rt => word(d, if sony { "R2" } else { "RT" }),
        PadKey::View => {
            word(d, "");
            let w = (1.3 * u).max(1.0);
            d.stroke(Rect::at(x - 6.0 * u, y - 5.0 * u, 7.0 * u, 7.0 * u), u, w, TEXT);
            d.stroke(Rect::at(x - 1.5 * u, y - 1.5 * u, 7.0 * u, 7.0 * u), u, w, TEXT);
        }
        PadKey::Menu => {
            word(d, "");
            for i in -1..=1 {
                let y = y + 4.0 * u * i as f32;
                d.line([x - 6.0 * u, y], [x + 6.0 * u, y], (1.5 * u).max(1.0), TEXT);
            }
        }
        PadKey::LeftRight | PadKey::UpDown => {
            let (long, short) = (11.0 * u, 3.6 * u);
            let across = Rect::new(x - long, y - short, x + long, y + short);
            let down = Rect::new(x - short, y - long, x + short, y + long);
            let (lit, dim) = if key == PadKey::LeftRight { (across, down) } else { (down, across) };
            d.rect(dim, 2.0 * u, WHITE.alpha(0.25));
            d.rect(lit, 2.0 * u, TEXT);
        }
        PadKey::Up | PadKey::Down | PadKey::Left | PadKey::Right => {
            let (long, short) = (11.0 * u, 3.6 * u);
            let arms = [
                (PadKey::Up, Rect::new(x - short, y - long, x + short, y - short)),
                (PadKey::Down, Rect::new(x - short, y + short, x + short, y + long)),
                (PadKey::Left, Rect::new(x - long, y - short, x - short, y + short)),
                (PadKey::Right, Rect::new(x + short, y - short, x + long, y + short)),
            ];
            d.rect(Rect::new(x - short, y - short, x + short, y + short), 0.0, WHITE.alpha(0.25));
            for (of, arm) in arms {
                d.rect(arm, u, if of == key { TEXT } else { WHITE.alpha(0.25) });
            }
        }
        PadKey::Ls | PadKey::Rs => {
            d.arc([x, y], 12.0 * u, 1.5 * u, 0.0, 1.0, WHITE.alpha(0.4));
            d.disc([x, y], 8.5 * u, WHITE.alpha(0.22));
            let letter = if key == PadKey::Ls { "L" } else { "R" };
            d.label(r, Align::Center, letter, &Style::new(Face::Strong, 12.5 * u, TEXT));
        }
    }
}

/// One of the four round buttons: the Xbox pad's letter, or the PlayStation pad's sign.
fn face(d: &mut Draw, r: Rect, key: PadKey, sony: bool, u: f32) {
    let c @ [x, y] = r.center();
    let (color, letter) = match key {
        PadKey::A => (if sony { BLUE } else { GREEN }, "A"),
        PadKey::B => (RED, "B"),
        PadKey::X => (if sony { Color::rgb(236, 130, 200) } else { BLUE }, "X"),
        _ => (if sony { TEAL } else { YELLOW }, "Y"),
    };
    d.disc(c, 12.0 * u, Color::rgb(16, 12, 26));
    d.arc(c, 12.0 * u, 1.5 * u, 0.0, 1.0, color.alpha(0.8));
    if !sony {
        d.label(r, Align::Center, letter, &Style::new(Face::Strong, 14.0 * u, color));
        return;
    }
    let (s, w) = (5.0 * u, 1.8 * u);
    match key {
        PadKey::A => {
            d.line([x - s, y - s], [x + s, y + s], w, color);
            d.line([x - s, y + s], [x + s, y - s], w, color);
        }
        PadKey::B => d.arc(c, 6.0 * u, w, 0.0, 1.0, color),
        PadKey::X => d.stroke(Rect::at(x - s, y - s, 2.0 * s, 2.0 * s), 0.5 * u, w, color),
        _ => {
            let (top, foot) = ([x, y - 6.0 * u], y + 3.8 * u);
            let (left, right) = ([x - 5.6 * u, foot], [x + 5.6 * u, foot]);
            d.line(top, left, w, color);
            d.line(left, right, w, color);
            d.line(right, top, w, color);
        }
    }
}

/// A small sign with an icon, before a row's name.
pub fn sign(d: &mut Draw, center: [f32; 2], icon: Icon, color: Color, u: f32) {
    d.rect(Rect::at(center[0] - 17.0 * u, center[1] - 17.0 * u, 34.0 * u, 34.0 * u), 9.0 * u, color.alpha(0.18));
    d.icon(icon, center, 20.0 * u, color.mix(WHITE, 0.25));
}

/// A colour, to be told from the others and picked.
pub fn swatch(d: &mut Draw, r: Rect, color: Color, u: f32) {
    d.rect(r, 7.0 * u, color);
    d.stroke(r, 7.0 * u, u.max(1.0), WHITE.alpha(0.35));
}

/// How much a [`button`] calls for its press.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Push {
    Plain,
    /// The one to press now.
    Main,
    /// Destroys something.
    Danger,
}

/// A button's box, its word drawn by the caller; `lit`: the pointer is over it, or the cursor on it.
pub fn button(d: &mut Draw, r: Rect, push: Push, lit: bool, u: f32) {
    let round = 10.0 * u;
    match push {
        Push::Plain => {
            d.rect(r, round, WHITE.alpha(if lit { 0.19 } else { 0.08 }));
            d.stroke(r, round, u.max(1.0), WHITE.alpha(if lit { 0.34 } else { 0.12 }));
        }
        Push::Main => {
            d.glow(r.moved(0.0, 2.0 * u), round, 12.0 * u, PINK.alpha(if lit { 0.6 } else { 0.3 }));
            d.rect(r, round, sunset());
            d.rect(r, round, Fill::Across(WHITE.alpha(if lit { 0.26 } else { 0.12 }), WHITE.alpha(0.0), DOWN));
        }
        Push::Danger => {
            d.glow(r.moved(0.0, 2.0 * u), round, 12.0 * u, RED.alpha(if lit { 0.55 } else { 0.25 }));
            d.rect(r, round, Fill::Across(RED, RED.mix(BLACK, 0.22), DOWN));
        }
    }
}

/// A panel that lies over others (a question, an opened list, a word of what happened): nothing shows through it.
pub fn raised(d: &mut Draw, r: Rect, u: f32) {
    let round = 14.0 * u;
    d.glow(r.moved(0.0, 10.0 * u), round, 34.0 * u, BLACK.alpha(0.75));
    d.rect(r, round, Fill::Across(NIGHT.mix(CARD, 0.7), DUSK, 1.0));
    d.stroke(r, round, u.max(1.0), Fill::Across(WHITE.alpha(0.22), WHITE.alpha(0.08), DOWN));
}

/// A track filled to `share` with a knob at its end, to be drawn along; `lit` where the cursor is on it.
pub fn slider(d: &mut Draw, r: Rect, share: f32, lit: bool, u: f32) {
    bar(d, r, share, None, if lit { sunset() } else { Fill::Across(PINK.alpha(0.7), ORANGE.alpha(0.7), 0.0) }, u);
    let c = [r.x0 + r.w() * share.clamp(0.0, 1.0), r.center()[1]];
    let radius = if lit { 9.0 } else { 7.5 } * u;
    d.disc([c[0], c[1] + u], radius + u, BLACK.alpha(0.3));
    d.disc(c, radius, WHITE);
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    /// Every part once: for the eye.
    fn sheet(size: [u32; 2], device: Device) -> Draw {
        let u = unit(size);
        let mut d = Draw::new(size);
        let at = Rect::at(30.0 * u, 30.0 * u, 940.0 * u, 440.0 * u);
        panel(&mut d, at, u);
        let (x, top) = (at.x0 + 24.0 * u, at.y0);
        d.text(x, top + 50.0 * u, "Parts", &letters::title(u));
        for (i, (name, color)) in [("Frame", BLUE), ("Processor", PURPLE), ("Card", ORANGE), ("Memory", PINK)].into_iter().enumerate() {
            heading(&mut d, x + 200.0 * u * i as f32, top + 90.0 * u, name, color, u);
        }
        let mut cx = x;
        for (text, color) in [("GPU-bound", PURPLE), ("Reflex on", GREEN), ("restart", YELLOW), ("fixed", RED), ("HDR", TEAL)] {
            cx = chip(&mut d, cx, top + 122.0 * u, text, color, u).x1 + 8.0 * u;
        }
        let row = Rect::at(x, top + 150.0 * u, 420.0 * u, 52.0 * u);
        for (i, (name, icon, color, on)) in [("Spotify", Icon::Music, GREEN, 1.0), ("First person", Icon::Eye, BLUE, 0.0)].into_iter().enumerate() {
            let row = row.moved(0.0, 60.0 * u * i as f32);
            let mid = row.center()[1];
            if i == 0 { card_picked(&mut d, row, u) } else { card(&mut d, row, u) }
            sign(&mut d, [row.x0 + 28.0 * u, mid], icon, color, u);
            d.text(row.x0 + 56.0 * u, mid + 6.0 * u, name, &letters::label(u));
            switch(&mut d, row.x1 - 14.0 * u, mid, on, u);
        }
        bar(&mut d, Rect::at(x, top + 290.0 * u, 420.0 * u, 8.0 * u), 0.62, Some(0.85), sunset(), u);
        let of = [(0.3, BLUE), (0.2, PURPLE), (0.02, PINK), (0.25, ORANGE)];
        parts(&mut d, Rect::at(x, top + 316.0 * u, 420.0 * u, 14.0 * u), &of, u);
        for (i, (share, name)) in [(Some(0.31), "Process"), (Some(0.56), "System"), (Some(0.99), "Load"), (None, "Fan")].into_iter().enumerate() {
            let c = [x + 520.0 * u + 95.0 * u * i as f32, top + 220.0 * u];
            ring(&mut d, c, 34.0 * u, share, name, [PURPLE, BLUE, ORANGE, TEAL][i], u);
        }
        let (mut cx, mid) = (x, top + 380.0 * u);
        use PadKey::*;
        for key in [A, B, X, Y, Lb, Rb, Lt, Rt, View, Menu, Ls, Rs, LeftRight, UpDown, Up, Down, Left, Right] {
            cx = cap(&mut d, cx, mid, &Cap::Pad(key), device, u) + 8.0 * u;
        }
        swatch(&mut d, Rect::at(x + 470.0 * u, top + 290.0 * u, 60.0 * u, 30.0 * u), TEAL, u);
        for key in ["F", "Esc", "Tab", "Space", "←", "→"] {
            cx = cap(&mut d, cx, mid, &Cap::Key(key.into()), device, u) + 8.0 * u;
        }
        d
    }

    #[test]
    fn the_parts_draw_for_both_pads() {
        for (size, device, name) in [([1920, 1080], Device::Xbox, "parts-xbox"), ([1280, 720], Device::PlayStation, "parts-ps")] {
            let d = crate::soft::whole(|| sheet(size, device), Draw::short);
            assert!(d.prims.len() > 200);
            crate::soft::keep(name, &d);
        }
    }
}
