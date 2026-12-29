//! C3PT: where the title's materials keep their base colour (`classes.txt`, docs/topics/path-tracing.md "The base colour"), by
//! the hit program a class has, and which material bin each class has in this run: the title dispatches its hit programs bin by
//! bin, and a hit record names its bin.

use std::collections::HashMap;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU16, AtomicU32, Ordering::Relaxed};

/// The material bins a hit record can name (its first word's top ten bits).
pub(super) const BINS: usize = 1024;

/// Where a class keeps its base colour, as `cbuffer Frame`'s `known` in `path_tracing.hlsli` has it; the first word 0: not known.
pub(super) type Layout = [u32; 4];

// Of a layout's first word: the palette's word of the material's data in its low three bits, 0: none; then
const MATRIX: u32 = 3;
const FIRST_UV: u32 = 9;
const FLAG: u32 = 16;
const LAYERS: u32 = 23;
const TEXTURE: u32 = 25;
const FIRST_ROW: u32 = 1 << 28;
const GROUND: u32 = 1 << 30;

/// What a hit program tells of its material's class.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Class {
    pub(super) layout: Layout,
    /// Its tables have the lamps.
    pub(super) lamps: bool,
    /// Its line in the table, the first of those that share the program: for its name.
    pub(super) line: u16,
}

const TABLE: &str = include_str!("classes.txt");

fn lines(text: &str) -> impl Iterator<Item = &str> {
    text.lines().filter(|l| !l.starts_with('#'))
}

/// The word a byte of the table stands for, where it is one below `most`.
fn word(at: &str, most: u32) -> Option<u32> {
    at.parse::<u32>().ok().filter(|at| at.is_multiple_of(4)).map(|at| at / 4).filter(|w| *w < most)
}

/// The layout of a class's line, from its words `colour` and `place`.
pub(super) fn layout(colour: &str, place: &str) -> Option<Layout> {
    if colour == "?" {
        return (place == "?").then_some([0; 4]);
    }
    if colour == "ground" {
        return (place == "-").then_some([GROUND | 1 << MATRIX, 0, 0, 0]);
    }
    let (texture, palette) = colour.split_once('@').unwrap_or(("0", colour));
    let (palette, row) = palette.strip_suffix(":0").map_or((palette, 0), |p| (p, FIRST_ROW));
    let palette = match palette {
        "-" if row == 0 => 0,
        at => word(at, 8).filter(|w| *w > 0)?,
    };
    let mut all = [palette | row | word(texture, 8)? << TEXTURE, 0, 0, 0];
    let Some((first, layers)) = place.split_once(':') else {
        let matrix = if place == "-" { 1 } else { 2 + word(place, 62)? };
        all[0] |= matrix << MATRIX;
        return Some(all);
    };
    let (uv, flag) = first.split_once(',')?;
    let layers: Vec<&str> = layers.split(':').collect();
    if layers.len() > 3 {
        return None;
    }
    all[0] |= 1 << MATRIX | word(uv, 128)? << FIRST_UV | word(flag, 128)? << FLAG | (layers.len() as u32) << LAYERS;
    for (to, layer) in all[1..].iter_mut().zip(&layers) {
        let bytes = layer.split(',').map(|at| word(at, 256)).collect::<Option<Vec<u32>>>()?;
        let [texture, uv, mask, mask_uv] = bytes[..] else { return None };
        *to = texture | uv << 8 | mask << 16 | mask_uv << 24;
    }
    Some(all)
}

/// Every hit program in `text`, with its class.
pub(super) fn read(text: &str) -> Result<HashMap<&str, Class>, String> {
    let mut all: HashMap<&str, Class> = HashMap::new();
    for (at, line) in lines(text).enumerate() {
        let mut words = line.split(' ');
        let (Some(_), Some(colour), Some(place), Some(small)) = (words.next(), words.next(), words.next(), words.next()) else {
            return Err(format!("too short: {line}"));
        };
        let layout = layout(colour, place).ok_or_else(|| format!("no layout: {line}"))?;
        let small = Some(small).filter(|s| *s != "-");
        for (hash, lamps) in small.into_iter().map(|s| (s, false)).chain(words.map(|w| (w, true))) {
            let had = all.entry(hash).or_insert(Class { layout, lamps, line: at as u16 });
            if (had.layout, had.lamps) != (layout, lamps) {
                return Err(format!("two classes for {hash}"));
            }
        }
    }
    Ok(all)
}

/// The class whose hit program has this hash.
pub(super) fn of(hash: &str) -> Option<Class> {
    static ALL: OnceLock<HashMap<&'static str, Class>> = OnceLock::new();
    let all = ALL.get_or_init(|| {
        read(TABLE).unwrap_or_else(|why| {
            tracing::error!("path tracing: the materials' classes are not read: {why}");
            HashMap::new()
        })
    });
    all.get(hash).copied()
}

/// The layouts by bin.
static KNOWN: [[AtomicU32; 4]; BINS] = [const { [const { AtomicU32::new(0) }; 4] }; BINS];
/// The classes' lines by bin, each one more; 0: no program was dispatched for the bin.
static LINES: [AtomicU16; BINS] = [const { AtomicU16::new(0) }; BINS];

/// A hit program of `class` is dispatched for the material bin `bin`.
pub(super) fn learn(bin: u32, class: Class) {
    let Some(words) = KNOWN.get(bin as usize) else { return };
    LINES[bin as usize].store(class.line + 1, Relaxed);
    // (The first word last: it says how the others are read. A bin keeps its class while the title runs.)
    for (word, now) in words.iter().zip(class.layout).rev() {
        if word.load(Relaxed) != now {
            word.store(now, Relaxed);
        }
    }
}

/// What the class of a bin is called, once a program was dispatched for it.
pub(super) fn name(bin: usize) -> Option<&'static str> {
    let line = LINES.get(bin)?.load(Relaxed).checked_sub(1)?;
    lines(TABLE).nth(usize::from(line))?.split(' ').next()
}

pub(super) fn known() -> [Layout; BINS] {
    std::array::from_fn(|i| KNOWN[i].each_ref().map(|w| w.load(Relaxed)))
}

/// Of how many bins the base colour is known.
pub(super) fn count(known: &[Layout; BINS]) -> usize {
    known.iter().filter(|l| l[0] != 0).count()
}
