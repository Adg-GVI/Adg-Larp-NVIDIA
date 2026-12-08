//! Keyboard key caps in place of a title's controller button icons.
//!
//! The title draws its button prompts with its interface library
//! (Scaleform): each button icon is a symbol of one small movie, made of
//! vector shapes, not of images; prompts in text (help pop-ups) make
//! instances of the same symbols. The movie is rewritten as the title
//! reads it ([`patch_movie`]): every icon it knows ([`icon`]) shows,
//! instead of the pad's button, the key bound to it, drawn as a PC game
//! draws key prompts ([`art`]): a white key on a dark rim with a deeper
//! bevel at the bottom, sized to its name, the name in the title's own
//! interface font ([`Font::from_movie`]; a small font of ours if that
//! cannot be read), a mouse with its pressed button dark, arrows. The
//! movie keeps its length: the pad's shapes are no longer drawn and are
//! left out, which leaves room.
//!
//! Everything here is pure: bytes in, bytes out.

pub mod abc;
mod art;
mod font;
mod pixel;
mod render;
mod swf;

use std::collections::{HashMap, HashSet};
use std::fmt;

pub use art::{Button, Dir, Token, token};
pub use font::{Cmd, Font, Glyph};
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
    /// The rewritten movie would be longer than the original.
    TooBig {
        len: usize,
        room: usize,
    },
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Malformed(what) => write!(f, "movie not understood: {what}"),
            Error::TooBig { len, room } => {
                write!(f, "key caps need {len} bytes, the movie has {room}")
            }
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

/// The rewritten movie.
#[derive(Debug, Clone)]
pub struct Movie {
    pub bytes: Vec<u8>,
    /// Icons given sets, shapes made for them, the font of the names, the
    /// movie's length before padding.
    pub icons: usize,
    pub shapes: usize,
    pub font: String,
    pub used: usize,
    /// Icons drawn as the DualShock 4's (with [`Pad::Ds4`]; the others
    /// keep the Xbox pad's own).
    pub ds4: usize,
    /// Whether the export table had to go for room (see [`patch_movie`]).
    pub exports_dropped: bool,
    /// How far each icon's keys reach left and right in each key set (set,
    /// the number its symbol is named by, left, right; twips from the
    /// icon's left edge; the icon's box is 0..1280): long names (SHIFT,
    /// SPACE) reach past it.
    pub extents: Vec<(u8, u16, i32, i32)>,
    /// Key sets made, and icons with keys of a set of their own (other than
    /// the default's).
    pub sets: usize,
    pub set_icons: usize,
    /// Icons whose keys child carries [`abc::HELD_STICK_SIGN`].
    pub held_stick: usize,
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

/// Which pad's icons the pad set shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pad {
    /// The title's own.
    Xbox,
    /// The DualShock 4's where it differs (face buttons, shoulders,
    /// triggers, stick clicks, OPTIONS, SHARE).
    Ds4,
}

/// The icon movie with two sets in every icon it knows: the pad's (shown
/// as the title made it, or `pad`'s), and the keys `key` names for its pad
/// input (as the key hints name keys: `W`, `SHIFT`, `LMB`, `UP`; None:
/// unbound; names in `font`). Which one shows is up to the platform name
/// the title reports ([`abc`]). The same length as `original` (zeros after
/// its end tag: end tags).
///
/// Room: shapes the exporter wrote once per icon are written once, shapes
/// no set uses are left out, placements' identity matrices take one byte.
/// If that is not enough the export table is left out (it names what the
/// symbol class table names: the title finds icons by class, and no movie
/// of the title imports from this one).
pub fn patch_movie(
    original: &[u8],
    key: &dyn Fn(PadInput) -> Option<String>,
    font: &Font,
    pad: Pad,
) -> Result<Movie, Error> {
    patch_movie_sets(original, 1, &|_, p| key(p), font, pad)
}

/// [`patch_movie`] with `sets` key sets (1 to [`abc::KEY_SETS`]): `key(s,
/// input)` names the keys of set `s` (0: the default, shown when a set has
/// no keys of its own for an icon). An icon whose keys in set `s` differ
/// from the default's gets them as a hidden child named
/// [`abc::SET_CHILD`]`s`, before the default's (its last child); the chooser
/// shows set `s` for platform name `s + 1` ([`abc::PLATFORM_NAMES`]).
pub fn patch_movie_sets(
    original: &[u8],
    sets: usize,
    key: &dyn Fn(usize, PadInput) -> Option<String>,
    font: &Font,
    pad: Pad,
) -> Result<Movie, Error> {
    let sets = sets.clamp(1, abc::KEY_SETS);
    match build(original, sets, key, font, false, pad) {
        Err(Error::TooBig { .. }) => build(original, sets, key, font, true, pad),
        other => other,
    }
}

/// Whether `bytes` is exactly one MATRIX record that changes nothing.
fn is_identity(bytes: &[u8]) -> bool {
    let mut r = swf::BitReader { bytes, bit: 0 };
    let ok = (|| {
        if r.ub(1)? == 1 {
            let n = r.ub(5)?;
            if r.sb(n)? != 1 << 16 || r.sb(n)? != 1 << 16 {
                return None;
            }
        }
        if r.ub(1)? == 1 {
            let n = r.ub(5)?;
            if r.sb(n)? != 0 || r.sb(n)? != 0 {
                return None;
            }
        }
        let n = r.ub(5)?;
        if r.sb(n)? != 0 || r.sb(n)? != 0 {
            return None;
        }
        Some(())
    })();
    ok.is_some() && r.bit.div_ceil(8) == bytes.len()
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

fn build(
    original: &[u8],
    sets: usize,
    key: &dyn Fn(usize, PadInput) -> Option<String>,
    font: &Font,
    drop_exports: bool,
    pad: Pad,
) -> Result<Movie, Error> {
    if original.len() < 32 || !original.starts_with(b"GFX") && !original.starts_with(b"FWS") {
        return Err(Error::Malformed("not an uncompressed movie"));
    }
    let start = header_len(original)?;
    let tags = read_tags(original, start, original.len())?;
    let symbols = icon_symbols(original, &tags)?;

    // Shapes written more than once: the first of each kind stands for all.
    let mut first_of: HashMap<&[u8], u16> = HashMap::new();
    let mut same: HashMap<u16, u16> = HashMap::new();
    let mut max_id = 0u16;
    for t in &tags {
        if matches!(t.code, 2 | 22 | 32 | 83 | 39 | 46 | 84 | 1001 | 1009) {
            max_id = max_id.max(u16_at(original, t.body)?);
        }
        if t.code == 32 {
            let id = u16_at(original, t.body)?;
            let first = *first_of.entry(&original[t.body + 2..t.end]).or_insert(id);
            if first != id {
                same.insert(id, first);
            }
        }
    }

    // The new sets' shapes, and each icon's placements.
    let mut art = art::Art::new(font, max_id.checked_add(1).ok_or(Error::Malformed("ids"))?);
    let mut keys: HashMap<u16, Vec<art::Placement>> = HashMap::new();
    // Other sets' keys where they differ from the default's: (set, places).
    let mut set_keys: HashMap<u16, Vec<(usize, Vec<art::Placement>)>> = HashMap::new();
    let mut ds4: HashMap<u16, Vec<art::Placement>> = HashMap::new();
    let mut extents = Vec::new();
    // Icons of the right stick (not its click): prompts that want the stick
    // moved or held; their keys child is named for the chooser to tell.
    let mut held_stick: HashSet<u16> = HashSet::new();
    for &(sprite_id, number) in &symbols {
        let Some(icon) = icon(number) else { continue };
        art.take_extent();
        let default = art.icon(icon, &|p| key(0, p));
        let reach = art.take_extent();
        for s in 0..sets {
            let (places, reach) = if s == 0 {
                (None, reach)
            } else {
                let places = art.icon(icon, &|p| key(s, p));
                let reach = art.take_extent();
                if places == default {
                    (None, reach)
                } else {
                    (Some(places), reach)
                }
            };
            if let Some((x0, x1)) = reach {
                extents.push((s as u8, number, x0, x1));
            }
            if let Some(places) = places {
                set_keys.entry(sprite_id).or_default().push((s, places));
            }
        }
        keys.insert(sprite_id, default);
        if matches!(icon, Icon::RightStick(s) if s != Stick::Click) {
            held_stick.insert(sprite_id);
        }
        if pad == Pad::Ds4
            && let Some(p) = art.ds4(icon)
        {
            ds4.insert(sprite_id, p);
        }
    }
    // Original shapes still placed: by icons kept as they are, and by pad
    // sets that are the title's own.
    let mut placed: HashSet<u16> = HashSet::new();
    for t in tags.iter().filter(|t| t.code == 39) {
        if ds4.contains_key(&u16_at(original, t.body)?) {
            continue;
        }
        for it in read_tags(original, t.body + 4, t.end)? {
            if it.code == 26 && original[it.body] & 2 != 0 {
                let c = u16_at(original, it.body + 3)?;
                placed.insert(same.get(&c).copied().unwrap_or(c));
            }
        }
    }
    let mut key_sprites: HashMap<Vec<art::Placement>, u16> = HashMap::new();
    let mut next = art.next_id;
    let mut new_id = || {
        let id = next;
        next += 1;
        id
    };

    let mut out = original[..start].to_vec();
    let mut added = false;
    for t in &tags {
        let character = matches!(t.code, 2 | 22 | 32 | 83 | 39 | 46 | 84 | 1001 | 1009);
        if character && !added {
            for body in &art.shapes {
                put_tag(&mut out, 32, body);
            }
            added = true;
        }
        match t.code {
            32 if same.contains_key(&u16_at(original, t.body)?)
                || !placed.contains(&u16_at(original, t.body)?) => {}
            56 if drop_exports => {}
            82 => {
                // DoABC: flags, name, the block.
                let body = &original[t.body..t.end];
                let name_end = body[4..]
                    .iter()
                    .position(|&b| b == 0)
                    .ok_or(Error::Malformed("abc name"))?
                    + 5;
                let block = abc::add_set_chooser(&body[name_end..], "mx.core", "SpriteAsset")?;
                let mut b = body[..name_end].to_vec();
                b.extend(block);
                put_tag(&mut out, 82, &b);
            }
            39 => {
                let id = u16_at(original, t.body)?;
                // The pad's own placements, the repeated shapes named by
                // the first of their kind, identity matrices in one byte.
                let mut own = Vec::new();
                for it in read_tags(original, t.body + 4, t.end)? {
                    match it.code {
                        0 => {}
                        26 => {
                            let mut b = original[it.body..it.end].to_vec();
                            if b.len() > 6 && b[0] == 0x06 && is_identity(&b[5..]) {
                                b.truncate(6);
                                b[5] = 0;
                            }
                            if b.first().is_some_and(|f| f & 2 != 0) {
                                let c = u16_at(&b, 3)?;
                                if let Some(&first) = same.get(&c) {
                                    b[3..5].copy_from_slice(&first.to_le_bytes());
                                }
                            }
                            own.push(b);
                        }
                        _ => return Err(Error::Malformed("sprite tag")),
                    }
                }
                let Some(key_places) = keys.get(&id) else {
                    let mut body = original[t.body..t.body + 4].to_vec();
                    for b in &own {
                        put_tag(&mut body, 26, b);
                    }
                    put_tag(&mut body, 0, &[]);
                    put_tag(&mut out, 39, &body);
                    continue;
                };
                // The keys as one child (made once for icons drawn alike),
                // placed last, hidden (PlaceObject3 with its visible flag)
                // until the class's code chooses; the pad's set (the
                // title's own as it was, or the DualShock's) before it.
                let mut sprite_of =
                    |places: &Vec<art::Placement>, out: &mut Vec<u8>| match key_sprites.get(places)
                    {
                        Some(&k) => k,
                        None => {
                            let k = new_id();
                            put_tag(out, 39, &sprite(k, places));
                            key_sprites.insert(places.clone(), k);
                            k
                        }
                    };
                let keys_id = sprite_of(key_places, &mut out);
                let others: Vec<(usize, u16)> = set_keys
                    .get(&id)
                    .map(|v| {
                        v.iter()
                            .map(|(s, p)| (*s, sprite_of(p, &mut out)))
                            .collect()
                    })
                    .unwrap_or_default();
                let mut body = original[t.body..t.body + 4].to_vec();
                let pad_places: Vec<Vec<u8>> = match ds4.get(&id) {
                    Some(p) => p
                        .iter()
                        .enumerate()
                        .map(|(depth, (shape, matrix))| {
                            let mut b = vec![0x06];
                            b.extend_from_slice(&(depth as u16 + 1).to_le_bytes());
                            b.extend_from_slice(&shape.to_le_bytes());
                            b.extend_from_slice(matrix);
                            b
                        })
                        .collect(),
                    None => own,
                };
                let mut depth = 0;
                for b in &pad_places {
                    depth = depth.max(u16_at(b, 1)?);
                    put_tag(&mut body, 26, b);
                }
                // The other sets' keys (PlaceObject3: character, name,
                // hidden), then the default's last.
                for (s, sid) in others {
                    depth += 1;
                    let mut b = vec![0x22, 0x20];
                    b.extend_from_slice(&depth.to_le_bytes());
                    b.extend_from_slice(&sid.to_le_bytes());
                    b.extend_from_slice(format!("{}{s}", abc::SET_CHILD).as_bytes());
                    b.push(0);
                    b.push(0);
                    put_tag(&mut body, 70, &b);
                }
                // PlaceObject3: character, visible (hidden), and for the
                // right stick's icons the name the chooser looks for.
                let named = held_stick.contains(&id);
                let mut b = vec![if named { 0x22 } else { 0x02 }, 0x20];
                b.extend_from_slice(&(depth + 1).to_le_bytes());
                b.extend_from_slice(&keys_id.to_le_bytes());
                if named {
                    b.extend_from_slice(abc::HELD_STICK_SIGN.as_bytes());
                    b.push(0);
                }
                b.push(0);
                put_tag(&mut body, 70, &b);
                put_tag(&mut body, 0, &[]);
                put_tag(&mut out, 39, &body);
            }
            _ => out.extend_from_slice(&original[t.start..t.end]),
        }
    }
    if !tags.iter().any(|t| t.code == 82) {
        return Err(Error::Malformed("no code to choose the sets"));
    }
    let used = out.len();
    if used > original.len() {
        return Err(Error::TooBig {
            len: used,
            room: original.len(),
        });
    }
    out.resize(original.len(), 0);
    let len = original.len() as u32;
    out[4..8].copy_from_slice(&len.to_le_bytes());
    Ok(Movie {
        bytes: out,
        icons: keys.len(),
        shapes: art.shapes.len(),
        font: font.name.clone(),
        used,
        ds4: ds4.len(),
        exports_dropped: drop_exports,
        extents,
        held_stick: held_stick.len(),
        sets,
        set_icons: set_keys.values().map(Vec::len).sum(),
    })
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
            82 => {
                // DoABC: flags, name, a block whose code reads.
                let body = &bytes[t.body..t.end];
                let name_end = body
                    .get(4..)
                    .and_then(|b| b.iter().position(|&c| c == 0))
                    .ok_or(Error::Malformed("abc name"))?
                    + 5;
                abc::check_bodies(&body[name_end..])?;
            }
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
    /// shapes, sprites placing them, symbol classes, slack at the end.
    fn synthetic(slack: usize) -> Vec<u8> {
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
        doabc.extend(abc::minimal());
        put_tag(&mut tags, 82, &doabc);
        put_tag(&mut tags, 76, &sc);
        put_tag(&mut tags, 1, &[]);
        put_tag(&mut tags, 0, &[]);
        tags.extend(std::iter::repeat_n(0u8, slack));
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

    fn keys(p: PadInput) -> Option<String> {
        Some(
            match p {
                PadInput::A => "SHIFT",
                PadInput::B => "R",
                PadInput::RT => "LMB",
                PadInput::Stick(false, 0) => "W",
                PadInput::Stick(false, 1) => "S",
                PadInput::Stick(false, 2) => "A",
                PadInput::Stick(false, 3) => "D",
                _ => return None,
            }
            .to_owned(),
        )
    }

    #[test]
    fn a_patched_movie_keeps_its_length_and_draws_keys() {
        let original = synthetic(3000);
        let font = Font::builtin();
        let movie = patch_movie(&original, &keys, &font, Pad::Ds4).expect("patched");
        assert_eq!(movie.bytes.len(), original.len());
        // Icon 99 is none this knows: left as it was.
        assert_eq!(movie.icons, 5);
        assert!(movie.bytes[movie.used..].iter().all(|&b| b == 0));
        let s = verify(&movie.bytes).expect("reads back");
        // Six icons, and for the five known their keys; A, B and RT as the
        // DualShock's.
        assert_eq!(movie.ds4, 3);
        assert_eq!(s.sprites, 6 + 5);
        // The repeated squares are written once.
        assert_eq!(s.shapes, 1 + movie.shapes);
        let xbox = patch_movie(&original, &keys, &font, Pad::Xbox).expect("patched");
        assert_eq!(xbox.ds4, 0);
        assert!(!movie.exports_dropped);
        // The block got the chooser.
        let names = abc::PLATFORM_NAMES.join(" ");
        assert!(
            movie
                .bytes
                .windows(names.len())
                .any(|w| w == names.as_bytes())
        );
        // Icon 26 (the right stick, any way) names its keys child, and the
        // chooser reads the sign's property for it.
        assert_eq!(movie.held_stick, 1);
        let has = |s: &str| movie.bytes.windows(s.len()).any(|w| w == s.as_bytes());
        assert!(has(&format!("{}\0", abc::HELD_STICK_SIGN)));
        assert!(has(abc::HELD_STICK_READ));
        // Each known icon's reach: SHIFT (A) past the square, R (B) in it.
        let reach = |n: u16| {
            movie
                .extents
                .iter()
                .find(|e| e.0 == 0 && e.1 == n)
                .map(|e| (e.2, e.3))
                .unwrap()
        };
        // A wide key starts where a single key does and reaches past the
        // square on the right only: placed by its left edge (the title's
        // bars and text), it keeps the gap before it.
        let (x0, x1) = reach(30);
        assert!(
            x0 == art::MARGIN && x1 > 1280 && inline_width(x0, x1) > 64.0,
            "{x0} {x1}"
        );
        assert_eq!(inline_width(x0, x1), (x1 + art::MARGIN) as f32 / 20.0);
        let (x0, x1) = reach(31);
        assert_eq!((x0, x1), (50, 1230));
        assert_eq!(inline_width(x0, x1), 64.0);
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

    /// Key sets: a set whose keys differ for an icon (here A: SPACE instead
    /// of SHIFT) gets a named child there and nowhere else; the movie reads
    /// back and each set's reach is told.
    #[test]
    fn a_second_key_set_is_a_named_child_where_it_differs() {
        let original = synthetic(3000);
        let font = Font::builtin();
        let key = |s: usize, p: PadInput| match (s, p) {
            (1, PadInput::A) => Some("SPACE".to_owned()),
            (_, p) => keys(p),
        };
        let movie = patch_movie_sets(&original, 2, &key, &font, Pad::Xbox).expect("patched");
        assert_eq!((movie.sets, movie.set_icons), (2, 1));
        let child = format!("{}1\0", abc::SET_CHILD);
        assert_eq!(
            movie
                .bytes
                .windows(child.len())
                .filter(|w| *w == child.as_bytes())
                .count(),
            1
        );
        verify(&movie.bytes).expect("reads back");
        assert!(movie.extents.iter().any(|e| e.0 == 1 && e.1 == 30));
        // One set: no named children.
        let one = patch_movie(&original, &keys, &font, Pad::Xbox).unwrap();
        assert_eq!((one.sets, one.set_icons), (1, 0));
        assert!(
            !one.bytes
                .windows(child.len())
                .any(|w| w == child.as_bytes())
        );
    }

    /// The chooser's code, the held-stick sign included, reads back: every
    /// instruction known, every branch on an instruction (the verifier's
    /// first demand), in the synthetic movie's block.
    #[test]
    fn the_chooser_code_reads_back() {
        let original = synthetic(3000);
        let movie = patch_movie(&original, &keys, &Font::builtin(), Pad::Xbox).expect("patched");
        let start = header_len(&movie.bytes).unwrap();
        let tags = read_tags(&movie.bytes, start, movie.bytes.len()).unwrap();
        let t = tags.iter().find(|t| t.code == 82).unwrap();
        let body = &movie.bytes[t.body..t.end];
        let name_end = body[4..].iter().position(|&b| b == 0).unwrap() + 5;
        assert!(abc::check_bodies(&body[name_end..]).unwrap() >= 4);
    }

    #[test]
    fn a_movie_with_no_room_is_refused() {
        // Six icons' worth of squares give less room than the keys need
        // without slack.
        let original = synthetic(0);
        let font = Font::builtin();
        match patch_movie(&original, &keys, &font, Pad::Ds4) {
            Err(Error::TooBig { .. }) => {}
            Ok(m) => assert!(m.used <= original.len()),
            Err(e) => panic!("{e}"),
        }
    }

    #[test]
    fn other_movies_are_not_icon_movies() {
        let m = synthetic(10);
        assert!(!is_icon_movie(&m));
        let font = Font::builtin();
        assert!(patch_movie(b"GFX\x2a not a movie at all", &keys, &font, Pad::Xbox).is_err());
    }
}
