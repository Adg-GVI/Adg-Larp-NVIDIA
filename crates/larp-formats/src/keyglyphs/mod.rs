//! Button icons for the title's prompts: keyboard caps, the mouse, the
//! DualShock 4's buttons.
//!
//! The title draws its button prompts with its interface library
//! (Scaleform): each button icon is a symbol of one small movie, made of
//! vector shapes, not of images; prompts in text (help pop-ups) make
//! instances of the same symbols. [`library`] makes a movie of the same kind
//! that has the title's own icons and ours beside them: every key drawn as a
//! PC game draws key prompts ([`art`]): a white key on a dark rim with a
//! deeper bevel at the bottom, sized to its name, the name in the title's own
//! interface font ([`Font::from_movie`]; a small font of ours if that
//! cannot be read), a mouse with its pressed button dark, arrows.
//! [`meter_movie`] is the movie the trigger pressure meter is drawn with.
//!
//! Everything here is pure: bytes in, bytes out.

mod abc;
mod art;
mod font;
mod library;
mod meter;
mod pixel;
mod render;
mod swf;

use std::collections::HashSet;
use std::fmt;

pub use art::{Button, Dir, Token, token};
pub use font::{Cmd, Font, Glyph};
pub use library::{DS4, EXTRAS, Extra, KEYCAPS, KEYS, Library, is_group, library};
pub use meter::meter_movie;
use swf::{header_len, put_tag, read_tags, u16_at};

/// A key's cap as a picture, as the game shows it: `name` as the key
/// hints give it (`W`, `SHIFT`, `LMB`, `WHEEL UP`, `PG UP`, ...).
pub struct KeyPicture {
    pub width: u32,
    pub height: u32,
    /// Straight-alpha RGBA, rows top down; transparent round the cap.
    pub rgba: Vec<u8>,
    /// The same as SVG, sized `width` by `height`.
    pub svg: String,
}

/// Draws the cap of `name` in `font`, `height` pixels high (the game's
/// 64-pixel icon box scaled to it; the cap fills 92 % of it). As wide as
/// the cap and a margin of a sixteenth of the height each side.
pub fn key_picture(font: &Font, name: &str, height: u32) -> Option<KeyPicture> {
    let mut art = art::Art::new(font, 1);
    let placed = art.key(name);
    let drawing = render::Drawing::new(&art.shapes, &placed)?;
    let (x0, _, x1, _) = drawing.bounds();
    let icon = 1280.0;
    let scale = f64::from(height) / icon;
    let margin = icon / 16.0;
    let (left, right) = (x0 - margin, x1 + margin);
    let width = ((right - left) * scale).ceil().max(1.0) as u32;
    // Centred on the cap, whole pixels.
    let left = (left + right) / 2.0 - f64::from(width) / scale / 2.0;
    let rgba = drawing.pixels((left, 0.0), width, height, scale);
    let svg = drawing.svg((left, 0.0, left + f64::from(width) / scale, icon), scale);
    Some(KeyPicture {
        width,
        height,
        rgba,
        svg,
    })
}

/// The icon movie this knows: length and FNV-1a (64) of the Series X
/// build 1.0.2.1's `input_icons` movie (as the title reads it, inflated).
pub const MOVIE_LEN: usize = 28_148;
pub const MOVIE_FNV: u64 = 0xf578_0c25_1756_3d9d;

/// The font of the caps' names: the interface font's bold weight, in the
/// title's font library movie.
pub const FONT_NAME: &str = "robin_pro_bold";

pub fn fnv1a(bytes: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for &b in bytes {
        h = (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3);
    }
    h
}

/// Whether `bytes` is the icon movie this knows (as read, unchanged).
pub fn is_icon_movie(bytes: &[u8]) -> bool {
    bytes.len() == MOVIE_LEN
        && bytes.starts_with(b"GFX")
        && u32::from_le_bytes([bytes[4], bytes[5], bytes[6], bytes[7]]) as usize == MOVIE_LEN
        && fnv1a(bytes) == MOVIE_FNV
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    Malformed(&'static str),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Malformed(what) => write!(f, "movie not understood: {what}"),
        }
    }
}

impl std::error::Error for Error {}

/// A stick icon's kind.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Stick {
    Up,
    Down,
    Left,
    Right,
    Click,
    Any,
    UpDown,
    LeftRight,
    Rotate,
}

/// What an icon of the movie shows, by the number its symbol is named by
/// (`..Main_Button_<n>`). Read from the shapes (offline renders of each).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Icon {
    A,
    B,
    X,
    Y,
    LB,
    RB,
    LT,
    RT,
    Menu,
    View,
    DpadUp,
    DpadDown,
    DpadLeft,
    DpadRight,
    /// The pad's cross with no arm lit, and with all lit.
    DpadAny,
    DpadAll,
    DpadUpDown,
    DpadLeftRight,
    LeftStick(Stick),
    RightStick(Stick),
}

pub fn icon(number: u16) -> Option<Icon> {
    use Icon::*;
    use Stick::*;
    Some(match number {
        4 => DpadUp,
        5 => DpadDown,
        6 => DpadLeft,
        7 => DpadRight,
        8 => DpadAny,
        9 => DpadAll,
        10 => DpadUpDown,
        11 => DpadLeftRight,
        12 => LeftStick(Up),
        13 => LeftStick(Down),
        14 => LeftStick(Left),
        15 => LeftStick(Right),
        16 => LeftStick(Click),
        17 => LeftStick(Any),
        18 => LeftStick(UpDown),
        19 => LeftStick(LeftRight),
        20 | 58 => LeftStick(Rotate),
        21 => RightStick(Up),
        22 => RightStick(Down),
        23 => RightStick(Left),
        24 => RightStick(Right),
        25 => RightStick(Click),
        26 => RightStick(Any),
        27 => RightStick(UpDown),
        28 => RightStick(LeftRight),
        29 | 59 => RightStick(Rotate),
        30 => A,
        31 => B,
        32 => X,
        33 => Y,
        34 => LB,
        35 => LT,
        36 => RB,
        37 => RT,
        38 => Menu,
        39 => View,
        _ => return None,
    })
}

/// A pad input a key can be bound to.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PadInput {
    A,
    B,
    X,
    Y,
    LB,
    RB,
    LS,
    RS,
    Menu,
    View,
    DpadUp,
    DpadDown,
    DpadLeft,
    DpadRight,
    LT,
    RT,
    /// Stick (false: left) and direction (0 up, 1 down, 2 left, 3 right).
    Stick(bool, u8),
}

/// The icon symbols: sprite id and number, from the symbol class table
/// (names ending in `Main_Button_<n>`).
fn icon_symbols(bytes: &[u8], tags: &[swf::Tag]) -> Result<Vec<(u16, u16)>, Error> {
    let mut out = Vec::new();
    for t in tags.iter().filter(|t| t.code == 76) {
        let body = &bytes[t.body..t.end];
        let n = u16_at(body, 0)?;
        let mut pos = 2;
        for _ in 0..n {
            let id = u16_at(body, pos)?;
            pos += 2;
            let len = body[pos..]
                .iter()
                .position(|&b| b == 0)
                .ok_or(Error::Malformed("symbol name"))?;
            let name = &body[pos..pos + len];
            pos += len + 1;
            const MARK: &[u8] = b"Main_Button_";
            if let Some(at) = name.windows(MARK.len()).rposition(|w| w == MARK)
                && let Ok(num) = std::str::from_utf8(&name[at + MARK.len()..])
                    .unwrap_or("")
                    .parse::<u16>()
            {
                out.push((id, num));
            }
        }
    }
    if out.is_empty() {
        return Err(Error::Malformed("no icon symbols"));
    }
    Ok(out)
}

/// The width (pixels, of the title's 64-pixel icon box) that an inline
/// icon reaching from `x0` to `x1` twips needs: from the box's left edge
/// (a wide key starts at the margin a single key has, [`art::MARGIN`]) to
/// past its right edge by that margin; 64 for anything that fits.
pub fn inline_width(x0: i32, x1: i32) -> f32 {
    let margin = art::MARGIN;
    let (left, right) = ((x0 - margin).min(0), (x1 + margin).max(1280));
    (right - left) as f32 / 20.0
}

/// A DefineSprite body: id, frame count 0 (as the exporter wrote the
/// icons), PlaceObject2 tags of `places`, end.
fn sprite(id: u16, places: &[(u16, Vec<u8>)]) -> Vec<u8> {
    let mut body = id.to_le_bytes().to_vec();
    body.extend_from_slice(&0u16.to_le_bytes());
    for (depth, (shape, matrix)) in places.iter().enumerate() {
        let mut b = vec![0x06];
        b.extend_from_slice(&(depth as u16 + 1).to_le_bytes());
        b.extend_from_slice(&shape.to_le_bytes());
        b.extend_from_slice(matrix);
        put_tag(&mut body, 26, &b);
    }
    put_tag(&mut body, 0, &[]);
    body
}

/// What [`verify`] found in a movie.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Summary {
    pub shapes: usize,
    pub sprites: usize,
    pub placements: usize,
}

/// Reads a movie back: every tag and every sprite's tags parse, sprites
/// place only characters defined before them, at rising depths.
pub fn verify(bytes: &[u8]) -> Result<Summary, Error> {
    let start = header_len(bytes)?;
    let tags = read_tags(bytes, start, bytes.len())?;
    let mut defined = HashSet::new();
    let mut s = Summary {
        shapes: 0,
        sprites: 0,
        placements: 0,
    };
    for t in &tags {
        match t.code {
            2 | 22 | 32 | 83 => {
                s.shapes += 1;
                defined.insert(u16_at(bytes, t.body)?);
            }
            39 => {
                s.sprites += 1;
                let mut depth = 0;
                for it in read_tags(bytes, t.body + 4, t.end)? {
                    // PlaceObject2, and PlaceObject3 without a class name.
                    let at = match it.code {
                        26 => it.body,
                        70 if bytes[it.body + 1] & 0x08 == 0 => it.body + 1,
                        70 => return Err(Error::Malformed("a placement by class name")),
                        _ => continue,
                    };
                    s.placements += 1;
                    let d = u16_at(bytes, at + 1)?;
                    if d <= depth {
                        return Err(Error::Malformed("depths not rising"));
                    }
                    depth = d;
                    if bytes[it.body] & 2 != 0 && !defined.contains(&u16_at(bytes, at + 3)?) {
                        return Err(Error::Malformed("a character placed before it is defined"));
                    }
                }
                defined.insert(u16_at(bytes, t.body)?);
            }
            _ => {}
        }
    }
    Ok(s)
}

#[cfg(test)]
mod tests {
    use super::swf::{BitWriter, Path, rect};
    use super::*;

    /// A movie made here, shaped as the title's: header, file attributes,
    /// shapes, sprites placing them, symbol classes.
    pub(super) fn synthetic() -> Vec<u8> {
        let mut tags = Vec::new();
        put_tag(&mut tags, 69, &[8, 0, 0, 0]);
        let square = |id: u16| {
            let mut p = Path::new(1);
            p.polygon(&[(0, 0), (1280, 0), (1280, 1280), (0, 1280)], 1, 0);
            swf::shape_body(id, &[[255; 4]], p)
        };
        let mut classes = Vec::new();
        let mut id = 1;
        for &n in &[30u16, 31, 17, 26, 37, 99] {
            for _ in 0..3 {
                put_tag(&mut tags, 32, &square(id));
                id += 1;
            }
            let mut body = Vec::new();
            body.extend_from_slice(&id.to_le_bytes());
            body.extend_from_slice(&0u16.to_le_bytes());
            for d in 1..=3u16 {
                let mut b = vec![0x06];
                b.extend_from_slice(&d.to_le_bytes());
                b.extend_from_slice(&(id - 4 + d).to_le_bytes());
                b.push(0);
                put_tag(&mut body, 26, &b);
            }
            put_tag(&mut body, 0, &[]);
            put_tag(&mut tags, 39, &body);
            classes.push((id, format!("platform_test.icons.Main_Button_{n}")));
            id += 1;
        }
        let mut sc = (classes.len() as u16).to_le_bytes().to_vec();
        for (id, name) in &classes {
            sc.extend_from_slice(&id.to_le_bytes());
            sc.extend_from_slice(name.as_bytes());
            sc.push(0);
        }
        let mut doabc = vec![1, 0, 0, 0];
        doabc.extend_from_slice(b"frame1\0");
        put_tag(&mut tags, 82, &doabc);
        put_tag(&mut tags, 76, &sc);
        put_tag(&mut tags, 1, &[]);
        put_tag(&mut tags, 0, &[]);
        let mut w = BitWriter::default();
        w.bytes.extend_from_slice(b"GFX\x2a\0\0\0\0");
        rect(&mut w, 0, 1280, 0, 1280);
        w.bytes.extend_from_slice(&[0, 30, 1, 0]);
        let mut movie = w.bytes;
        movie.extend(tags);
        let len = movie.len() as u32;
        movie[4..8].copy_from_slice(&len.to_le_bytes());
        movie
    }

    /// The user's start screen of 2026-12-01: "ACCOUNT PICKER [F]
    /// PLAYER[SPACE]". The title's bar gives each icon element the square
    /// and places the icon by its left edge (image+0x58c9570); F, centred in
    /// it, had its gap, the SPACE key reached 30 pixels of 64 left of the
    /// square, into the word. Every key now has the single key's room on
    /// its left, whatever its width, and narrow keys stay centred.
    #[test]
    fn wide_keys_keep_the_gap_before_them() {
        let font = Font::builtin();
        let mut art = art::Art::new(&font, 100);
        let mut reach = |name: &str| {
            art.take_extent();
            art.icon(Icon::A, &|_| Some(name.to_owned()));
            art.take_extent().unwrap()
        };
        let (f0, f1) = reach("F");
        assert_eq!((f0, f1), (art::MARGIN, 1280 - art::MARGIN), "a single key fills the square, centred");
        for wide in ["SPACE", "SHIFT", "CTRL", "ENTER", "TAB", "BACK"] {
            let (x0, x1) = reach(wide);
            assert_eq!(x0, f0, "{wide}: the same room on the left as F");
            assert!(x1 >= f1, "{wide}: {x1}");
        }
        let (s0, s1) = reach("SPACE");
        assert!(s1 > 1280 + 600, "SPACE is much wider than the square: {s0} {s1}");
    }

    #[test]
    fn other_movies_are_not_icon_movies() {
        assert!(!is_icon_movie(&synthetic()));
    }
}
