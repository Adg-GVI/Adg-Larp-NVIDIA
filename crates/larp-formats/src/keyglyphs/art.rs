//! What a cap looks like: keys (a white face on a dark rim, a grey bevel
//! that is deeper at the bottom), names in the title's own font, a mouse
//! with the pressed button dark, arrows. Every part is a shape made once
//! and placed (moved and scaled) wherever it is needed, so the many icons
//! cost little.
//!
//! An icon's box is 1280 twips (64 pixels) square from the origin; what
//! is drawn is centred in it. A key is as wide as its name needs, so a
//! long name (SHIFT, SPACE) is wider than the box: it starts where a
//! single key starts (its margin from the box's left edge) and reaches
//! past the box on the right only. The title places an icon by its box's
//! left edge with a gap before it: its bars' icon elements (image+0x58c9570,
//! one icon at the element's left edge, the element as wide as the square
//! whatever the icon) and its text (inline icons, image+0x58ab7b0: the gap
//! times the scale in). Centred, a wide key reached into the words before
//! it ("PLAYER[SPACE]" on the start screen, 2026-12-01); this way it keeps
//! the gap the pad's icons and the single keys have, and text that makes
//! room for its width (`larp-controls`' widened boxes) has it all on the
//! right.

use std::collections::HashMap;

use super::font::{Cmd, Font};
use super::swf::{Path, matrix, shape_body};
use super::{Extra, Icon, PadInput, Stick};

const ICON: i32 = 1280;
/// A key's height when it is alone in an icon, and its top.
const FULL: i32 = 1180;
/// The room a single key leaves each side of it in the icon's square
/// (50 twips: 2.5 of the square's 64 pixels). A wider key starts here.
pub const MARGIN: i32 = (ICON - FULL) / 2;
/// The widest a key gets (its name gets smaller past that).
const MAX_WIDTH: i32 = 2400;

/// Colours, as the title's own icons have them: pure white and pure
/// black. The prompts tint the whole icon with colour transforms
/// (`rockstar.input_icons.InputIconV2`): a multiplier by the neutral
/// colour (white parts take it, black stays), and while the button is
/// pressed or held an offset by the pressed colour with multipliers of 1
/// (black parts take it, white stays). Anything but black and white goes
/// lighter under the offset, and a coloured picture washes out to white.
const RIM: [u8; 4] = [0x00, 0x00, 0x00, 0xFF];
/// The key's bevel: grey, lighter with the face when pressed.
const BEVEL: [u8; 4] = [0xA6, 0xA6, 0xA6, 0xFF];
const FACE: [u8; 4] = [0xFF, 0xFF, 0xFF, 0xFF];
const INK: [u8; 4] = [0x00, 0x00, 0x00, 0xFF];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Dir {
    Up,
    Down,
    Left,
    Right,
    UpDown,
    LeftRight,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Button {
    None,
    Left,
    Right,
    Middle,
    /// The left and the right one.
    Both,
    /// The right one and the wheel.
    RightWheel,
}

/// What a key name stands for on a cap.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Token {
    Text(String),
    Arrow(Dir),
    Mouse(Button),
    Wheel(Dir),
}

/// A key's name as the key hints have it (`W`, `SHIFT`, `LMB`, `UP`,
/// `WHEEL UP`, ...) as a cap shows it.
pub fn token(name: &str) -> Token {
    match name {
        "LMB" => Token::Mouse(Button::Left),
        "RMB" => Token::Mouse(Button::Right),
        "MMB" => Token::Mouse(Button::Middle),
        "WHEEL UP" => Token::Wheel(Dir::Up),
        "WHEEL DOWN" => Token::Wheel(Dir::Down),
        "UP" => Token::Arrow(Dir::Up),
        "DOWN" => Token::Arrow(Dir::Down),
        "LEFT" => Token::Arrow(Dir::Left),
        "RIGHT" => Token::Arrow(Dir::Right),
        "BACKSPACE" => Token::Text("BACK".to_owned()),
        other => Token::Text(other.to_owned()),
    }
}

/// Something drawn in an icon.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Unit {
    Key(Token),
    Mouse(Button),
    Arrow(Dir),
}

/// The DualShock 4's face symbols.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Face {
    Cross,
    Circle,
    Square,
    Triangle,
}

/// The symbols are black on the white button, as the title's own letters
/// are (their classic colours would wash out under the pressed tint: see
/// [`INK`]).

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
enum Part {
    Disc,
    Pill(i32, i32),
    Symbol(Face),
    Key(i32, i32),
    Glyph(char),
    InkArrow(Dir),
    LightArrow(Dir),
    DarkArrow(Dir),
    MouseBody,
    MouseLines,
    MousePressed(Button),
    Wheel(bool),
}

/// A shape placed: its id and matrix.
pub type Placement = (u16, Vec<u8>);

pub struct Art<'f> {
    font: &'f Font,
    pub next_id: u16,
    /// DefineShape3 bodies made so far.
    pub shapes: Vec<Vec<u8>>,
    made: HashMap<Part, u16>,
    /// How far left and right (twips) what was drawn since the last
    /// [`Art::take_extent`] reaches.
    extent: Option<(i32, i32)>,
}

impl<'f> Art<'f> {
    pub fn new(font: &'f Font, first_id: u16) -> Art<'f> {
        Art {
            font,
            next_id: first_id,
            shapes: Vec::new(),
            made: HashMap::new(),
            extent: None,
        }
    }

    /// The placements drawing `icon`, `key` naming the key of each pad
    /// input (None: unbound).
    pub fn icon(&mut self, icon: Icon, key: &dyn Fn(PadInput) -> Option<String>) -> Vec<Placement> {
        let t = |p: PadInput| key(p).map_or(Token::Text("-".to_owned()), |n| token(&n));
        let stick = |right: bool, d: u8| PadInput::Stick(right, d);
        let mut out = Vec::new();
        match icon {
            Icon::A => self.single(t(PadInput::A), &mut out),
            Icon::B => self.single(t(PadInput::B), &mut out),
            Icon::X => self.single(t(PadInput::X), &mut out),
            Icon::Y => self.single(t(PadInput::Y), &mut out),
            Icon::LB => self.single(t(PadInput::LB), &mut out),
            Icon::RB => self.single(t(PadInput::RB), &mut out),
            Icon::LT => self.single(t(PadInput::LT), &mut out),
            Icon::RT => self.single(t(PadInput::RT), &mut out),
            Icon::Menu => self.single(t(PadInput::Menu), &mut out),
            Icon::View => self.single(t(PadInput::View), &mut out),
            Icon::DpadUp => self.single(t(PadInput::DpadUp), &mut out),
            Icon::DpadDown => self.single(t(PadInput::DpadDown), &mut out),
            Icon::DpadLeft => self.single(t(PadInput::DpadLeft), &mut out),
            Icon::DpadRight => self.single(t(PadInput::DpadRight), &mut out),
            Icon::DpadAny | Icon::DpadAll => self.cluster(
                [
                    t(PadInput::DpadUp),
                    t(PadInput::DpadLeft),
                    t(PadInput::DpadDown),
                    t(PadInput::DpadRight),
                ],
                &mut out,
            ),
            Icon::DpadUpDown => self.pair(t(PadInput::DpadUp), t(PadInput::DpadDown), &mut out),
            Icon::DpadLeftRight => {
                self.pair(t(PadInput::DpadLeft), t(PadInput::DpadRight), &mut out)
            }
            Icon::LeftStick(s) => match s {
                Stick::Up => self.single(t(stick(false, 0)), &mut out),
                Stick::Down => self.single(t(stick(false, 1)), &mut out),
                Stick::Left => self.single(t(stick(false, 2)), &mut out),
                Stick::Right => self.single(t(stick(false, 3)), &mut out),
                Stick::Click => self.single(t(PadInput::LS), &mut out),
                Stick::UpDown => self.pair(t(stick(false, 0)), t(stick(false, 1)), &mut out),
                Stick::LeftRight => self.pair(t(stick(false, 2)), t(stick(false, 3)), &mut out),
                Stick::Any | Stick::Rotate => self.cluster(
                    [
                        t(stick(false, 0)),
                        t(stick(false, 2)),
                        t(stick(false, 1)),
                        t(stick(false, 3)),
                    ],
                    &mut out,
                ),
            },
            Icon::RightStick(s) => {
                let mouse = Unit::Mouse(Button::None);
                let units = match s {
                    Stick::Click => return self.single_vec(t(PadInput::RS)),
                    Stick::Up => vec![mouse, Unit::Arrow(Dir::Up)],
                    Stick::Down => vec![mouse, Unit::Arrow(Dir::Down)],
                    Stick::Left => vec![Unit::Arrow(Dir::Left), mouse],
                    Stick::Right => vec![mouse, Unit::Arrow(Dir::Right)],
                    Stick::UpDown => vec![mouse, Unit::Arrow(Dir::UpDown)],
                    Stick::LeftRight => {
                        vec![Unit::Arrow(Dir::Left), mouse, Unit::Arrow(Dir::Right)]
                    }
                    Stick::Any | Stick::Rotate => vec![mouse],
                };
                self.row(&units, FULL, &mut out);
            }
        }
        out
    }

    /// The placements drawing one key, mouse button or wheel by the name
    /// the key hints give it (`W`, `SHIFT`, `LMB`, `WHEEL UP`), as an
    /// icon shows it alone.
    pub fn key(&mut self, name: &str) -> Vec<Placement> {
        self.single_vec(token(name))
    }

    /// The placements drawing a picture that stands for more than one key.
    pub fn extra(&mut self, e: Extra) -> Vec<Placement> {
        let mouse = Unit::Mouse;
        let arrow = Unit::Arrow;
        let sideways = |b| vec![arrow(Dir::Left), mouse(b), arrow(Dir::Right)];
        let units = match e {
            Extra::Scroll => vec![mouse(Button::Middle), arrow(Dir::UpDown)],
            Extra::RightScroll => vec![mouse(Button::RightWheel), arrow(Dir::UpDown)],
            Extra::WScroll => vec![Unit::Key(token("W")), mouse(Button::Middle), arrow(Dir::UpDown)],
            Extra::BothButtons => vec![mouse(Button::Both)],
            Extra::RightUpDown => vec![mouse(Button::Right), arrow(Dir::UpDown)],
            Extra::LeftUpDown => vec![mouse(Button::Left), arrow(Dir::UpDown)],
            Extra::LeftSideways => sideways(Button::Left),
            Extra::RightSideways => sideways(Button::Right),
            Extra::ArrowsLeftRight => {
                let mut out = Vec::new();
                self.pair(token("LEFT"), token("RIGHT"), &mut out);
                return out;
            }
        };
        let mut out = Vec::new();
        self.row(&units, FULL, &mut out);
        out
    }

    /// How far left and right (twips from the icon's left edge) everything
    /// drawn since the last call reaches; forgotten.
    pub fn take_extent(&mut self) -> Option<(i32, i32)> {
        self.extent.take()
    }

    /// The placements drawing `icon` as the DualShock 4 shows it; None
    /// where it looks as the Xbox pad's (the cross, the sticks).
    pub fn ds4(&mut self, icon: Icon) -> Option<Vec<Placement>> {
        let mut out = Vec::new();
        match icon {
            Icon::A => self.face(Face::Cross, &mut out),
            Icon::B => self.face(Face::Circle, &mut out),
            Icon::X => self.face(Face::Square, &mut out),
            Icon::Y => self.face(Face::Triangle, &mut out),
            Icon::LB => self.labelled_pill("L1", 960, &mut out),
            Icon::RB => self.labelled_pill("R1", 960, &mut out),
            Icon::LT => self.labelled_pill("L2", 960, &mut out),
            Icon::RT => self.labelled_pill("R2", 960, &mut out),
            Icon::Menu => self.labelled_pill("OPTIONS", 760, &mut out),
            Icon::View => self.labelled_pill("SHARE", 760, &mut out),
            Icon::LeftStick(Stick::Click) => self.labelled_disc("L3", &mut out),
            Icon::RightStick(Stick::Click) => self.labelled_disc("R3", &mut out),
            _ => return None,
        }
        Some(out)
    }

    fn face(&mut self, f: Face, out: &mut Vec<Placement>) {
        let disc = self.part(Part::Disc);
        out.push((disc, matrix(1 << 16, 0, 0)));
        let sym = self.part(Part::Symbol(f));
        out.push((sym, matrix(1 << 16, 0, 0)));
    }

    fn labelled_disc(&mut self, s: &str, out: &mut Vec<Placement>) {
        let disc = self.part(Part::Disc);
        out.push((disc, matrix(1 << 16, 0, 0)));
        self.text(s, ICON / 2, ICON / 2, ICON * 40 / 100, out);
    }

    /// A rounded white pill of height `h`, as wide as its name needs.
    fn labelled_pill(&mut self, s: &str, h: i32, out: &mut Vec<Placement>) {
        let em = if s.chars().count() > 2 {
            h * 46 / 100
        } else {
            h * 62 / 100
        };
        let text = (i64::from(self.font.width(s)) * i64::from(em) / i64::from(self.font.em)) as i32;
        let w = (text + h * 6 / 10).max(h * 13 / 10).min(MAX_WIDTH);
        let w = (w + 19) / 20 * 20;
        let (x, y) = ((ICON - w) / 2, (ICON - h) / 2);
        let id = self.part(Part::Pill(w, h));
        out.push((id, matrix(1 << 16, x, y)));
        self.text(s, ICON / 2, ICON / 2, em, out);
    }

    /// `s` at `em`, centred on (cx, cy) by its capitals.
    fn text(&mut self, s: &str, cx: i32, cy: i32, em: i32, out: &mut Vec<Placement>) {
        let width =
            (i64::from(self.font.width(s)) * i64::from(em) / i64::from(self.font.em)) as i32;
        let cap =
            (i64::from(self.font.cap_height()) * i64::from(em) / i64::from(self.font.em)) as i32;
        let mut pen = cx - width / 2;
        let baseline = cy + cap / 2;
        let scale = (i64::from(em) * 65536 / i64::from(GLYPH_EM)) as i32;
        for c in s.chars() {
            let advance = self.font.glyph(c).map_or(self.font.em / 3, |g| g.advance);
            if self.font.glyph(c).is_some_and(|g| !g.cmds.is_empty()) {
                let id = self.part(Part::Glyph(c));
                out.push((id, matrix(scale, pen, baseline)));
            }
            pen += (i64::from(advance) * i64::from(em) / i64::from(self.font.em)) as i32;
        }
    }

    fn single_vec(&mut self, t: Token) -> Vec<Placement> {
        let mut out = Vec::new();
        self.single(t, &mut out);
        out
    }

    fn units(t: Token) -> Vec<Unit> {
        match t {
            Token::Mouse(b) => vec![Unit::Mouse(b)],
            Token::Wheel(d) => vec![Unit::Mouse(Button::Middle), Unit::Arrow(d)],
            other => vec![Unit::Key(other)],
        }
    }

    fn single(&mut self, t: Token, out: &mut Vec<Placement>) {
        self.row(&Self::units(t), FULL, out);
    }

    fn keylike(t: &Token) -> bool {
        matches!(t, Token::Text(_) | Token::Arrow(_))
    }

    /// Two keys side by side; the first alone if either is not a key.
    fn pair(&mut self, a: Token, b: Token, out: &mut Vec<Placement>) {
        if Self::keylike(&a) && Self::keylike(&b) && a != b {
            self.row(&[Unit::Key(a), Unit::Key(b)], FULL * 3 / 4, out);
        } else {
            self.single(a, out);
        }
    }

    /// Four keys as the arrow keys lie (up above left, down, right) when
    /// each is one character or an arrow; else the left and right pair.
    fn cluster(&mut self, [up, left, down, right]: [Token; 4], out: &mut Vec<Placement>) {
        let small = |t: &Token| match t {
            Token::Text(s) => s.chars().count() == 1,
            Token::Arrow(_) => true,
            _ => false,
        };
        if ![&up, &left, &down, &right].iter().all(|t| small(t)) {
            return self.pair(left, right, out);
        }
        let s = 600;
        let g = 40;
        let top = (ICON - (2 * s + g)) / 2;
        // The bottom row is wider than the square: it starts where a single
        // key does, as a wide row does ([`Art::row`]); up above its middle.
        let wide = 3 * s + 2 * g;
        let x0 = if wide > ICON - 2 * MARGIN { MARGIN } else { (ICON - wide) / 2 };
        self.draw(&Unit::Key(up), x0 + s + g, top, s, out);
        for (i, t) in [left, down, right].into_iter().enumerate() {
            self.draw(&Unit::Key(t), x0 + i as i32 * (s + g), top + s + g, s, out);
        }
    }

    /// Units side by side, height `h`, centred in the icon; a row wider than
    /// the icon's square starts where a single key does ([`MARGIN`]) and
    /// reaches past the square on the right only.
    fn row(&mut self, units: &[Unit], h: i32, out: &mut Vec<Placement>) {
        let gap = h * 6 / 100;
        let widths: Vec<i32> = units.iter().map(|u| self.width(u, h)).collect();
        let total: i32 = widths.iter().sum::<i32>() + gap * (units.len() as i32 - 1);
        let mut x = if total > ICON - 2 * MARGIN { MARGIN } else { (ICON - total) / 2 };
        let y = (ICON - h) / 2;
        for (u, w) in units.iter().zip(widths) {
            self.draw(u, x, y, h, out);
            x += w + gap;
        }
    }

    /// A name's em (twips) on a key of height `h`, and the key's width.
    fn label(&self, s: &str, h: i32) -> (i32, i32) {
        let one = s.chars().count() == 1;
        let mut em = if one { h * 60 / 100 } else { h * 46 / 100 };
        let pad = h * 24 / 100;
        let text = |em: i32| {
            (i64::from(self.font.width(s)) * i64::from(em) / i64::from(self.font.em)) as i32
        };
        while !one && text(em) + 2 * pad > MAX_WIDTH && em > h / 5 {
            em -= h / 50;
        }
        let w = if one {
            h.max(text(em) + 2 * pad)
        } else {
            (text(em) + 2 * pad).max(h)
        };
        (em, w)
    }

    fn width(&self, u: &Unit, h: i32) -> i32 {
        match u {
            Unit::Key(Token::Text(s)) => self.label(s, h).1,
            Unit::Key(_) => h,
            Unit::Mouse(_) => h * 3 / 5,
            Unit::Arrow(Dir::LeftRight) | Unit::Arrow(Dir::UpDown) => h * 55 / 100,
            Unit::Arrow(_) => h / 2,
        }
    }

    fn draw(&mut self, u: &Unit, x: i32, y: i32, h: i32, out: &mut Vec<Placement>) {
        let right = x + self.width(u, h);
        self.extent = Some(
            self.extent
                .map_or((x, right), |(l, r)| (l.min(x), r.max(right))),
        );
        match u {
            Unit::Key(t) => {
                let w = self.width(u, h);
                let id = self.part(Part::Key(w, h));
                out.push((id, matrix(1 << 16, x, y)));
                let (top, bottom) = face(h);
                let cy = y + (top + h - bottom) / 2;
                match t {
                    Token::Text(s) => {
                        let (em, _) = self.label(s, h);
                        self.text(s, x + w / 2, cy, em, out);
                    }
                    Token::Arrow(d) => {
                        let size = h * 46 / 100;
                        let id = self.part(Part::InkArrow(*d));
                        out.push((
                            id,
                            matrix(size * 65536 / ARROW, x + (w - size) / 2, cy - size / 2),
                        ));
                    }
                    _ => {}
                }
            }
            Unit::Mouse(b) => {
                let scale = h * 65536 / MOUSE_H;
                let m = matrix(scale, x, y);
                let body = self.part(Part::MouseBody);
                out.push((body, m.clone()));
                for half in [Button::Left, Button::Right] {
                    let dark = *b == half || *b == Button::Both || (*b == Button::RightWheel && half == Button::Right);
                    if dark {
                        let id = self.part(Part::MousePressed(half));
                        out.push((id, m.clone()));
                    }
                }
                let lines = self.part(Part::MouseLines);
                out.push((lines, m.clone()));
                let wheel = self.part(Part::Wheel(matches!(*b, Button::Middle | Button::RightWheel)));
                out.push((wheel, m));
            }
            Unit::Arrow(d) => {
                let size = self.width(u, h);
                let (ax, ay) = (x, y + (h - size) / 2);
                let m = matrix(size * 65536 / ARROW, ax, ay);
                let dark = self.part(Part::DarkArrow(*d));
                out.push((dark, m.clone()));
                let light = self.part(Part::LightArrow(*d));
                out.push((light, m));
            }
        }
    }

    fn part(&mut self, p: Part) -> u16 {
        if let Some(&id) = self.made.get(&p) {
            return id;
        }
        let id = self.next_id;
        self.next_id += 1;
        let body = match &p {
            Part::Key(w, h) => key_shape(id, *w, *h),
            Part::Glyph(c) => glyph_shape(id, self.font, *c),
            Part::InkArrow(d) => arrow_shape(id, *d, 0, INK),
            Part::LightArrow(d) => arrow_shape(id, *d, 0, FACE),
            Part::DarkArrow(d) => arrow_shape(id, *d, 70, RIM),
            Part::MouseBody => mouse_body(id),
            Part::MouseLines => mouse_lines(id),
            Part::MousePressed(b) => mouse_pressed(id, *b),
            Part::Wheel(pressed) => wheel(id, *pressed),
            Part::Disc => disc(id),
            Part::Pill(w, h) => pill(id, *w, *h),
            Part::Symbol(f) => symbol(id, *f),
        };
        self.shapes.push(body);
        self.made.insert(p, id);
        id
    }
}

/// A key's face insets: top and sides, and bottom (the deeper bevel).
fn face(h: i32) -> (i32, i32) {
    let rim = h * 5 / 100;
    (rim + h * 4 / 100, rim + h * 12 / 100)
}

/// A key `w` by `h` from the origin: rim, bevel, face, nested.
fn key_shape(id: u16, w: i32, h: i32) -> Vec<u8> {
    let rim = h * 5 / 100;
    let r = h * 20 / 100;
    let (side, bottom) = face(h);
    let mut p = Path::new(3);
    p.rounded((0, 0, w, h), (r, r), 1, 0);
    p.rounded((rim, rim, w - rim, h - rim), (r - rim, r - rim), 2, 1);
    let fr = (r - side).max(h / 20);
    p.rounded((side, side, w - side, h - bottom), (fr, fr), 3, 2);
    shape_body(id, &[RIM, BEVEL, FACE], p)
}

/// Glyphs are made at this em (twips) and scaled to their size.
const GLYPH_EM: i32 = 320;

fn glyph_shape(id: u16, font: &Font, c: char) -> Vec<u8> {
    let mut p = Path::new(1);
    let s = |v: i32| (i64::from(v) * i64::from(GLYPH_EM) / i64::from(font.em)) as i32;
    if let Some(g) = font.glyph(c) {
        for cmd in &g.cmds {
            match *cmd {
                Cmd::Move { x, y, right } => {
                    let (f0, f1) = if right { (1, 0) } else { (0, 1) };
                    p.move_to(s(x), s(y), f0, f1);
                }
                Cmd::Line { x, y } => p.line_to(s(x), s(y)),
                Cmd::Curve { cx, cy, x, y } => p.curve_to(s(cx), s(cy), s(x), s(y)),
            }
        }
    }
    shape_body(id, &[INK], p)
}

/// Arrows are made in a box this big and scaled.
const ARROW: i32 = 1000;

/// An arrow pointing `d`, grown by `grow` all round (an outline to put
/// under another), clockwise.
fn arrow_shape(id: u16, d: Dir, grow: i32, colour: [u8; 4]) -> Vec<u8> {
    let g = grow;
    let (tip, head_w, head_end, shaft_w) = (60 - g * 3 / 2, 380 + g * 3 / 2, 470 + g, 120 + g);
    let c = ARROW / 2;
    let up: Vec<(i32, i32)> = match d {
        Dir::UpDown | Dir::LeftRight => {
            let (head_end, far) = (tip + 260 + g * 5 / 2, ARROW - tip);
            let (head_w, shaft_w) = (280 + g * 3 / 2, 95 + g);
            vec![
                (c, tip),
                (c + head_w, head_end),
                (c + shaft_w, head_end),
                (c + shaft_w, ARROW - head_end),
                (c + head_w, ARROW - head_end),
                (c, far),
                (c - head_w, ARROW - head_end),
                (c - shaft_w, ARROW - head_end),
                (c - shaft_w, head_end),
                (c - head_w, head_end),
            ]
        }
        _ => vec![
            (c, tip),
            (c + head_w, head_end),
            (c + shaft_w, head_end),
            (c + shaft_w, 960 + g),
            (c - shaft_w, 960 + g),
            (c - shaft_w, head_end),
            (c - head_w, head_end),
        ],
    };
    // Turned (clockwise stays clockwise).
    let turn = |(x, y): (i32, i32)| match d {
        Dir::Up | Dir::UpDown => (x, y),
        Dir::Right | Dir::LeftRight => (ARROW - y, x),
        Dir::Down => (ARROW - x, ARROW - y),
        Dir::Left => (y, ARROW - x),
    };
    let points: Vec<(i32, i32)> = up.into_iter().map(turn).collect();
    let mut p = Path::new(1);
    p.polygon(&points, 1, 0);
    shape_body(id, &[colour], p)
}

/// The mouse, made this big: 720 by 1200 twips.
const MOUSE_W: i32 = 720;
const MOUSE_H: i32 = 1200;
/// Its outline, and where the buttons end.
const MOUSE_LINE: i32 = 56;
const BUTTONS: i32 = 500;

fn mouse_body(id: u16) -> Vec<u8> {
    let t = MOUSE_LINE;
    let (top, bottom) = (MOUSE_W / 2, MOUSE_W * 2 / 5);
    let mut p = Path::new(2);
    p.rounded((0, 0, MOUSE_W, MOUSE_H), (top, bottom), 1, 0);
    p.rounded(
        (t, t, MOUSE_W - t, MOUSE_H - t),
        (top - t, bottom - t),
        2,
        1,
    );
    shape_body(id, &[RIM, FACE], p)
}

/// The line between the buttons and the one under them, as one outline.
fn mouse_lines(id: u16) -> Vec<u8> {
    let t = MOUSE_LINE;
    let (c, h) = (MOUSE_W / 2, t / 2);
    let b = BUTTONS;
    let mut p = Path::new(1);
    p.polygon(
        &[
            (c - h, t),
            (c + h, t),
            (c + h, b - h),
            (MOUSE_W - t, b - h),
            (MOUSE_W - t, b + h),
            (t, b + h),
            (t, b - h),
            (c - h, b - h),
        ],
        1,
        0,
    );
    shape_body(id, &[RIM], p)
}

/// A pressed button: its half of the top, dark.
fn mouse_pressed(id: u16, b: Button) -> Vec<u8> {
    let t = MOUSE_LINE;
    let c = MOUSE_W / 2;
    let start = MOUSE_W / 2;
    let mut p = Path::new(1);
    if b == Button::Right {
        p.move_to(c, t, 1, 0);
        p.curve_to(MOUSE_W - t, t, MOUSE_W - t, start);
        p.line_to(MOUSE_W - t, BUTTONS);
        p.line_to(c, BUTTONS);
        p.line_to(c, t);
    } else {
        p.move_to(t, BUTTONS, 1, 0);
        p.line_to(t, start);
        p.curve_to(t, t, c, t);
        p.line_to(c, BUTTONS);
        p.line_to(t, BUTTONS);
    }
    shape_body(id, &[INK], p)
}

/// The wheel: a dark ring round white, or dark all over when pressed.
fn wheel(id: u16, pressed: bool) -> Vec<u8> {
    let c = MOUSE_W / 2;
    let (w, y0, y1) = if pressed {
        (84, 120, 420)
    } else {
        (60, 150, 390)
    };
    let mut p = Path::new(2);
    p.rounded((c - w, y0, c + w, y1), (w, w), 1, 0);
    if pressed {
        return shape_body(id, &[INK], p);
    }
    let i = MOUSE_LINE * 2 / 3;
    p.rounded((c - w + i, y0 + i, c + w - i, y1 - i), (w - i, w - i), 2, 1);
    shape_body(id, &[RIM, FACE], p)
}

/// The DualShock's face button: a white disc in a dark rim, the icon's
/// size.
fn disc(id: u16) -> Vec<u8> {
    let c = (ICON / 2, ICON / 2);
    let r = ICON * 46 / 100;
    let mut p = Path::new(2);
    p.circle(c, r, 1, 0);
    p.circle(c, r - ICON * 4 / 100, 2, 1);
    shape_body(id, &[RIM, FACE], p)
}

/// A pill: dark rim, white face, `w` by `h` from the origin.
fn pill(id: u16, w: i32, h: i32) -> Vec<u8> {
    let rim = h * 7 / 100;
    let mut p = Path::new(2);
    p.rounded((0, 0, w, h), (h / 2, h / 2), 1, 0);
    p.rounded(
        (rim, rim, w - rim, h - rim),
        (h / 2 - rim, h / 2 - rim),
        2,
        1,
    );
    shape_body(id, &[RIM, FACE], p)
}

/// A face symbol drawn as a black line, centred in the icon.
fn symbol(id: u16, f: Face) -> Vec<u8> {
    let c = ICON / 2;
    let t = ICON * 8 / 100;
    let mut p = Path::new(1);
    let colour = match f {
        Face::Cross => {
            // Two bars at 45 degrees as one outline.
            let (a, b) = (ICON * 25 / 100, t * 7 / 10);
            p.polygon(
                &[
                    (c - a, c - a + b),
                    (c - a + b, c - a),
                    (c, c - b),
                    (c + a - b, c - a),
                    (c + a, c - a + b),
                    (c + b, c),
                    (c + a, c + a - b),
                    (c + a - b, c + a),
                    (c, c + b),
                    (c - a + b, c + a),
                    (c - a, c + a - b),
                    (c - b, c),
                ],
                1,
                0,
            );
            INK
        }
        Face::Circle => {
            let r = ICON * 25 / 100;
            p.circle((c, c), r, 1, 0);
            p.circle((c, c), r - t, 0, 1);
            INK
        }
        Face::Square => {
            let a = ICON * 22 / 100;
            p.polygon(
                &[
                    (c - a, c - a),
                    (c + a, c - a),
                    (c + a, c + a),
                    (c - a, c + a),
                ],
                1,
                0,
            );
            let i = a - t;
            p.polygon(
                &[
                    (c - i, c - i),
                    (c - i, c + i),
                    (c + i, c + i),
                    (c + i, c - i),
                ],
                1,
                0,
            );
            INK
        }
        Face::Triangle => {
            let (top, bottom, half) = (c - ICON * 25 / 100, c + ICON * 19 / 100, ICON * 27 / 100);
            p.polygon(&[(c, top), (c + half, bottom), (c - half, bottom)], 1, 0);
            // The hole: the same triangle moved in by the line's width.
            let (it, ib, ih) = (top + t * 2, bottom - t, half - t * 17 / 10);
            p.polygon(&[(c, it), (c - ih, ib), (c + ih, ib)], 1, 0);
            INK
        }
    };
    shape_body(id, &[colour], p)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_become_tokens() {
        assert_eq!(token("LMB"), Token::Mouse(Button::Left));
        assert_eq!(token("UP"), Token::Arrow(Dir::Up));
        assert_eq!(token("WHEEL DOWN"), Token::Wheel(Dir::Down));
        assert_eq!(token("SHIFT"), Token::Text("SHIFT".into()));
        assert_eq!(token("BACKSPACE"), Token::Text("BACK".into()));
    }

    #[test]
    fn keys_fit_their_names() {
        let font = Font::builtin();
        let art = Art::new(&font, 1);
        let (_, w) = art.label("W", FULL);
        assert_eq!(w, FULL);
        let (_, shift) = art.label("SHIFT", FULL);
        assert!(shift > FULL && shift <= MAX_WIDTH, "{shift}");
        let (_, long) = art.label("BACKSPACEBACKSPACE", FULL);
        assert!(long <= MAX_WIDTH + FULL / 2, "{long}");
    }

    #[test]
    fn parts_are_made_once() {
        let font = Font::builtin();
        let mut art = Art::new(&font, 100);
        let key = |p: PadInput| -> Option<String> {
            Some(
                match p {
                    PadInput::A => "SHIFT",
                    PadInput::B => "S",
                    PadInput::RT => "LMB",
                    _ => "W",
                }
                .to_owned(),
            )
        };
        let a = art.icon(Icon::A, &key);
        let n = art.shapes.len();
        let again = art.icon(Icon::A, &key);
        assert_eq!(a, again);
        assert_eq!(art.shapes.len(), n);
        // SHIFT: a key and five letters.
        assert_eq!(a.len(), 6);
        let rt = art.icon(Icon::RT, &key);
        // Body, pressed button, lines, wheel.
        assert_eq!(rt.len(), 4);
        let wasd = art.icon(Icon::LeftStick(Stick::Any), &key);
        assert_eq!(wasd.len(), 8);
    }
}
