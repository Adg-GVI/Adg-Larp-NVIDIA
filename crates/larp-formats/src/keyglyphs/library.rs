//! The button icon movie (`input_icons`) the title gets while our own
//! keyboard and mouse input runs: the title's own icons, untouched, under
//! their numbers, and more classes of the same kind beside them:
//!
//! | Number | Picture |
//! |---|---|
//! | 4-39, 58, 59 | the title's own (the Xbox pad) |
//! | [`KEYCAPS`] + i | the cap of key i of the caller's list |
//! | [`EXTRAS`] + n | several keys or a mouse in use ([`Extra`]) |
//! | [`DS4`] + n | icon n as the DualShock 4 has it |
//! | [`KEYS`] + n | a stick or the cross (icon n) as the keys or the mouse for it |
//!
//! Which number a prompt shows is the caller's business
//! (crates/larp-controls `glyphs.rs`), so the keys, the Xbox pad's icons and
//! the DualShock's can follow the device in use while the title runs.
//!
//! The title makes an icon by its class's name,
//! `platform_xbsx.input_icons.Main_Button_<n>`, a Sprite. The container (the
//! classes, their links) follows truekeys' `build_icon_library.py` (MIT,
//! crates/larp-controls/LICENSE-MIT); the title's shapes and sprites are
//! copied from its own movie as it is read from the player's game.

use super::abc::{Abc, Definition};
use super::art::{Art, Placement};
use super::meter::{exporter_info, movie};
use super::swf::{header_len, put_tag, read_tags, u16_at};
use super::{Error, Font, Icon, PadInput, Stick, icon, icon_symbols, is_icon_movie, sprite};

pub const KEYCAPS: u32 = 1000;
pub const EXTRAS: u32 = 2000;
pub const DS4: u32 = 3000;
pub const KEYS: u32 = 4000;

const PACKAGE: &str = "platform_xbsx.input_icons";
const SPRITE: [&str; 7] = [
    "Object",
    "flash.events.EventDispatcher",
    "flash.display.DisplayObject",
    "flash.display.InteractiveObject",
    "flash.display.DisplayObjectContainer",
    "flash.display.Sprite",
    "mx.core.SpriteAsset",
];

/// Pictures for prompts that stand for more than one key, by number after
/// [`EXTRAS`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u32)]
pub enum Extra {
    /// The scroll wheel.
    Scroll,
    /// The right button held, and the wheel.
    RightScroll,
    /// W held, and the wheel.
    WScroll,
    /// The Left and Right arrow keys.
    ArrowsLeftRight,
    /// Both mouse buttons.
    BothButtons,
    /// A button held while the mouse moves.
    RightUpDown,
    LeftSideways,
    LeftUpDown,
    RightSideways,
}

impl Extra {
    pub const ALL: [Extra; 9] = [
        Extra::Scroll,
        Extra::RightScroll,
        Extra::WScroll,
        Extra::ArrowsLeftRight,
        Extra::BothButtons,
        Extra::RightUpDown,
        Extra::LeftSideways,
        Extra::LeftUpDown,
        Extra::RightSideways,
    ];

    pub const fn number(self) -> u32 {
        EXTRAS + self as u32
    }
}

/// The library, made.
#[derive(Debug, Clone)]
pub struct Library {
    pub bytes: Vec<u8>,
    /// Every icon number it has.
    pub numbers: Vec<u32>,
    /// How wide (pixels of the title's 64-pixel box) the icons that need
    /// more than the box are.
    pub widths: Vec<(u32, f32)>,
}

/// Whether icon `n` is a stick or the cross asked for as a whole or in
/// several directions: the [`KEYS`] picture stands for it, not one key.
pub fn is_group(n: u32) -> bool {
    matches!(
        u16::try_from(n).ok().and_then(icon),
        Some(Icon::DpadAny | Icon::DpadAll | Icon::DpadUpDown | Icon::DpadLeftRight)
            | Some(Icon::LeftStick(Stick::Any | Stick::UpDown | Stick::LeftRight | Stick::Rotate))
            | Some(Icon::RightStick(
                Stick::Up | Stick::Down | Stick::Left | Stick::Right | Stick::Any | Stick::UpDown | Stick::LeftRight | Stick::Rotate
            ))
    )
}

/// The library from the title's own movie: `caps` the names of the keycaps
/// in their order (as [`super::token`] takes them), `key` the key standing
/// for a direction of a stick or the cross (for the [`KEYS`] pictures).
pub fn library(original: &[u8], font: &Font, caps: &[&str], key: &dyn Fn(PadInput) -> Option<String>) -> Result<Library, Error> {
    if !is_icon_movie(original) {
        return Err(Error::Malformed("not the icon movie this knows"));
    }
    build(original, font, caps, key)
}

fn build(original: &[u8], font: &Font, caps: &[&str], key: &dyn Fn(PadInput) -> Option<String>) -> Result<Library, Error> {
    let tags = read_tags(original, header_len(original)?, original.len())?;
    let mut own = icon_symbols(original, &tags)?;
    own.sort_by_key(|&(_, n)| n);

    let mut out = Vec::new();
    put_tag(&mut out, 1000, &exporter_info("input_icons"));
    put_tag(&mut out, 69, &[0x09, 0, 0, 0]); // ActionScript 3, network
    put_tag(&mut out, 9, &[0, 0, 0]); // a black background
    put_tag(&mut out, 43, b"platform_xbsx_input_icons_Main\0");
    let mut top = 0;
    for t in tags.iter().filter(|t| matches!(t.code, 32 | 39)) {
        top = top.max(u16_at(original, t.body)?);
        out.extend_from_slice(&original[t.start..t.end]);
    }

    let mut art = Art::new(font, top + 1);
    let mut drawn: Vec<(u32, Vec<Placement>)> = Vec::new();
    let mut widths = Vec::new();
    let mut add = |n: u32, places: Vec<Placement>, art: &mut Art| {
        if let Some((x0, x1)) = art.take_extent() {
            let w = super::inline_width(x0, x1);
            if w > 64.5 {
                widths.push((n, w.ceil()));
            }
        }
        drawn.push((n, places));
    };
    for (i, name) in caps.iter().enumerate() {
        let places = art.key(name);
        add(KEYCAPS + i as u32, places, &mut art);
    }
    for e in Extra::ALL {
        let places = art.extra(e);
        add(e.number(), places, &mut art);
    }
    for &(_, n) in &own {
        let Some(icon) = icon(n) else { continue };
        if let Some(places) = art.ds4(icon) {
            add(DS4 + u32::from(n), places, &mut art);
        }
    }
    for &(_, n) in own.iter().filter(|s| is_group(u32::from(s.1))) {
        let Some(icon) = icon(n) else { continue };
        let places = art.icon(icon, key);
        add(KEYS + u32::from(n), places, &mut art);
    }

    for body in &art.shapes {
        put_tag(&mut out, 32, body);
    }
    let mut links: Vec<(u16, String)> = own.iter().map(|&(id, n)| (id, format!("{PACKAGE}.Main_Button_{n}"))).collect();
    let statics: Vec<(String, String)> =
        own.iter().map(|&(_, n)| (format!("Button_{n}"), format!("{PACKAGE}.Main_Button_{n}"))).collect();
    let mut id = art.next_id;
    for (n, places) in &drawn {
        put_tag(&mut out, 39, &sprite(id, places));
        links.push((id, format!("{PACKAGE}.Main_Button_{n}")));
        id = id.checked_add(1).ok_or(Error::Malformed("ids"))?;
    }

    let mut a = Abc::default();
    a.define(SPRITE[6], &SPRITE[..6], Definition::default());
    for (_, class) in &links {
        a.define(class, &SPRITE, Definition::default());
    }
    let main = format!("{PACKAGE}.Main");
    let statics = statics.iter().map(|(n, c)| (n.clone(), c.as_str())).collect();
    a.define(&main, &SPRITE[..6], Definition { statics, ..Definition::default() });

    let table = |links: &[(u16, String)]| {
        let mut b = (links.len() as u16).to_le_bytes().to_vec();
        for (id, class) in links {
            b.extend(id.to_le_bytes());
            b.extend(class.as_bytes());
            b.push(0);
        }
        b
    };
    put_tag(&mut out, 56, &table(&links));
    let mut code = b"\x01\0\0\0frame1\0".to_vec();
    code.extend(a.bytes());
    put_tag(&mut out, 82, &code);
    links.push((0, main));
    put_tag(&mut out, 76, &table(&links));
    put_tag(&mut out, 1, &[]);
    put_tag(&mut out, 0, &[]);

    let numbers = own.iter().map(|&(_, n)| u32::from(n)).chain(drawn.iter().map(|d| d.0)).collect();
    Ok(Library { bytes: movie(42, &out), numbers, widths })
}

#[cfg(test)]
mod tests {
    use super::super::{tests::synthetic, verify};
    use super::*;

    fn keys(p: PadInput) -> Option<String> {
        let name = match p {
            PadInput::Stick(false, d) => ["W", "S", "A", "D"][usize::from(d)],
            PadInput::DpadUp => "UP",
            _ => return None,
        };
        Some(name.to_owned())
    }

    #[test]
    fn the_library_has_the_titles_icons_and_ours() {
        let original = synthetic();
        let font = Font::builtin();
        let lib = build(&original, &font, &["W", "SPACE", "LMB"], &keys).expect("made");
        let s = verify(&lib.bytes).expect("reads back");
        assert_eq!(u32::from_le_bytes([lib.bytes[4], lib.bytes[5], lib.bytes[6], lib.bytes[7]]) as usize, lib.bytes.len());
        // Six of the title's; three caps, nine extras, A B and RT as the
        // DualShock's, the left and right stick as keys.
        assert_eq!(s.sprites, 6 + 3 + 9 + 3 + 2);
        for n in [30, 99, 1000, 1002, 2000, 2008, 3030, 3031, 3037, 4017, 4026] {
            assert!(lib.numbers.contains(&n), "{n}");
            let class = format!("{PACKAGE}.Main_Button_{n}\0");
            let found = lib.bytes.windows(class.len()).filter(|w| *w == class.as_bytes()).count();
            assert_eq!(found, 2, "{class}: exported and linked");
        }
        // The title's shapes come over as they are.
        let shape = {
            let tags = read_tags(&original, header_len(&original).unwrap(), original.len()).unwrap();
            let t = tags.iter().find(|t| t.code == 32).unwrap();
            original[t.start..t.end].to_vec()
        };
        assert!(lib.bytes.windows(shape.len()).any(|w| w == shape));
        // SPACE needs more than the square, W does not.
        assert!(lib.widths.iter().any(|&(n, w)| n == 1001 && w > 100.0));
        assert!(!lib.widths.iter().any(|&(n, _)| n == 1000));
    }

    #[test]
    fn other_movies_are_refused() {
        assert!(library(&synthetic(), &Font::builtin(), &[], &keys).is_err());
        assert!(library(b"GFX", &Font::builtin(), &[], &keys).is_err());
    }

    #[test]
    fn groups_are_not_single_keys() {
        assert!(is_group(17) && is_group(26) && is_group(8) && is_group(59) && is_group(21));
        assert!(!is_group(12) && !is_group(16) && !is_group(25) && !is_group(30) && !is_group(4) && !is_group(1000));
    }
}
