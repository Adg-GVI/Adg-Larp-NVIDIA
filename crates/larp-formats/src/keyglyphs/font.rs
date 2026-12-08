//! Glyph outlines for the caps' names: the title's own interface font,
//! read from its font library movie when the title's files are there
//! ([`Font::from_movie`]), else a small font of ours ([`Font::builtin`]).

use std::collections::HashMap;

use super::swf::{BitReader, header_len, read_tags};

/// A glyph's outline, in font units (an em is [`Font::em`]), y down, the
/// baseline at 0.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cmd {
    /// A new contour; whether the glyph is on its right (fill 0) or left.
    Move {
        x: i32,
        y: i32,
        right: bool,
    },
    Line {
        x: i32,
        y: i32,
    },
    Curve {
        cx: i32,
        cy: i32,
        x: i32,
        y: i32,
    },
}

#[derive(Clone, Debug)]
pub struct Glyph {
    pub advance: i32,
    pub cmds: Vec<Cmd>,
}

#[derive(Clone, Debug)]
pub struct Font {
    pub name: String,
    /// Units an em.
    pub em: i32,
    glyphs: HashMap<char, Glyph>,
}

impl Font {
    pub fn glyph(&self, c: char) -> Option<&Glyph> {
        self.glyphs.get(&c)
    }

    pub fn has(&self, text: &str) -> bool {
        text.chars()
            .all(|c| c == ' ' || self.glyphs.contains_key(&c))
    }

    /// The advance of `text`, in font units (a space: a third of an em).
    pub fn width(&self, text: &str) -> i32 {
        text.chars()
            .map(|c| self.glyph(c).map_or(self.em / 3, |g| g.advance))
            .sum()
    }

    /// How far capitals reach above the baseline (`H`'s top), in font
    /// units.
    pub fn cap_height(&self) -> i32 {
        self.glyph('H')
            .and_then(|g| {
                g.cmds
                    .iter()
                    .map(|c| match *c {
                        Cmd::Move { y, .. } | Cmd::Line { y, .. } | Cmd::Curve { y, .. } => y,
                    })
                    .min()
            })
            .map_or(self.em * 7 / 10, |y| -y)
    }

    /// Font `name` of a movie holding DefineFont3 tags (the title's font
    /// library): the glyphs of capitals, digits and a few signs.
    pub fn from_movie(movie: &[u8], name: &str) -> Option<Font> {
        if !movie.starts_with(b"GFX") && !movie.starts_with(b"FWS") {
            return None;
        }
        let start = header_len(movie).ok()?;
        let tags = read_tags(movie, start, movie.len()).ok()?;
        for t in tags.iter().filter(|t| t.code == 75) {
            if let Some(font) = define_font3(&movie[t.body..t.end], name) {
                return Some(font);
            }
        }
        None
    }

    /// Our own: the 5x7 pixel font traced to outlines (corners only).
    pub fn builtin() -> Font {
        let em = 20 * 1024;
        let unit = em / 10;
        let mut glyphs = HashMap::new();
        for c in WANTED.chars() {
            let Some(rows) = super::pixel::rows(c) else {
                continue;
            };
            let (w, px) = super::pixel::bitmap(&rows);
            let mut cmds = Vec::new();
            for contour in super::pixel::trace(w, 7, &px) {
                let at = |(x, y): (i32, i32)| (unit / 2 + x * unit, (y - 7) * unit);
                let (x, y) = at(contour[0]);
                cmds.push(Cmd::Move { x, y, right: true });
                for &p in contour.iter().skip(1).chain(std::iter::once(&contour[0])) {
                    let (x, y) = at(p);
                    cmds.push(Cmd::Line { x, y });
                }
            }
            glyphs.insert(
                c,
                Glyph {
                    advance: (w as i32 + 1) * unit,
                    cmds,
                },
            );
        }
        Font {
            name: "builtin".to_owned(),
            em,
            glyphs,
        }
    }
}

/// The characters caps use.
const WANTED: &str = "ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789-+/?`=[];',.\\";

fn define_font3(body: &[u8], want: &str) -> Option<Font> {
    let flags = *body.get(2)?;
    let name_len = usize::from(*body.get(4)?);
    let name = std::str::from_utf8(body.get(5..5 + name_len)?)
        .ok()?
        .trim_end_matches('\0');
    if name != want {
        return None;
    }
    let wide_offsets = flags & 0x08 != 0;
    let wide_codes = flags & 0x04 != 0;
    let has_layout = flags & 0x80 != 0;
    let mut p = 5 + name_len;
    let n = usize::from(u16::from_le_bytes([*body.get(p)?, *body.get(p + 1)?]));
    p += 2;
    let table = p;
    let size = if wide_offsets { 4 } else { 2 };
    let offset = |i: usize| -> Option<usize> {
        let at = table + i * size;
        Some(if wide_offsets {
            u32::from_le_bytes(body.get(at..at + 4)?.try_into().ok()?) as usize
        } else {
            usize::from(u16::from_le_bytes(body.get(at..at + 2)?.try_into().ok()?))
        })
    };
    let codes_at = table + offset(n)?;
    if !wide_codes || !has_layout {
        return None;
    }
    let code = |i: usize| -> Option<u16> {
        let at = codes_at + 2 * i;
        Some(u16::from_le_bytes(body.get(at..at + 2)?.try_into().ok()?))
    };
    // Layout: ascent, descent, leading, then the advances.
    let advances_at = codes_at + 2 * n + 6;
    let advance = |i: usize| -> Option<i32> {
        let at = advances_at + 2 * i;
        Some(i32::from(i16::from_le_bytes(
            body.get(at..at + 2)?.try_into().ok()?,
        )))
    };
    let mut glyphs = HashMap::new();
    for i in 0..n {
        let Some(c) = char::from_u32(u32::from(code(i)?)) else {
            continue;
        };
        if !WANTED.contains(c) {
            continue;
        }
        let shape = body.get(table + offset(i)?..table + offset(i + 1)?)?;
        glyphs.insert(
            c,
            Glyph {
                advance: advance(i)?,
                cmds: glyph_cmds(shape)?,
            },
        );
    }
    // Capitals at least, or it is not a font for this.
    if !"ACDEHLRSTW".chars().all(|c| glyphs.contains_key(&c)) {
        return None;
    }
    Some(Font {
        name: name.to_owned(),
        em: 20 * 1024,
        glyphs,
    })
}

/// A glyph's SHAPE: fill and line bits, then records (fill style 1).
fn glyph_cmds(shape: &[u8]) -> Option<Vec<Cmd>> {
    let mut r = BitReader {
        bytes: shape,
        bit: 0,
    };
    let nf = r.ub(4)?;
    let nl = r.ub(4)?;
    let (mut x, mut y) = (0, 0);
    let (mut f0, mut f1) = (0, 0);
    let mut cmds = Vec::new();
    loop {
        if r.ub(1)? == 0 {
            let flags = r.ub(5)?;
            if flags == 0 {
                return Some(cmds);
            }
            if flags & 16 != 0 {
                return None;
            }
            if flags & 1 != 0 {
                let n = r.ub(5)?;
                x = r.sb(n)?;
                y = r.sb(n)?;
            }
            if flags & 2 != 0 {
                f0 = r.ub(nf)?;
            }
            if flags & 4 != 0 {
                f1 = r.ub(nf)?;
            }
            if flags & 8 != 0 {
                r.ub(nl)?;
            }
            cmds.push(Cmd::Move {
                x,
                y,
                right: f0 != 0 || f1 == 0,
            });
        } else if r.ub(1)? == 1 {
            let n = r.ub(4)? + 2;
            if r.ub(1)? == 1 {
                x += r.sb(n)?;
                y += r.sb(n)?;
            } else if r.ub(1)? == 1 {
                y += r.sb(n)?;
            } else {
                x += r.sb(n)?;
            }
            cmds.push(Cmd::Line { x, y });
        } else {
            let n = r.ub(4)? + 2;
            let cx = x + r.sb(n)?;
            let cy = y + r.sb(n)?;
            x = cx + r.sb(n)?;
            y = cy + r.sb(n)?;
            cmds.push(Cmd::Curve { cx, cy, x, y });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_builtin_font_has_what_caps_need() {
        let f = Font::builtin();
        assert!(f.has("SHIFT SPACE CTRL ALT TAB ENTER ESC CAPS BACK F12 NUM8 W/S -"));
        assert!(f.has("`=[];',.\\"), "the punctuation keys' caps");
        let h = f.cap_height();
        assert!(h > f.em / 2 && h < f.em, "{h}");
        assert!(f.width("W") < f.width("WW"));
    }
}
