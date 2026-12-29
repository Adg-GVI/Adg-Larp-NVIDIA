//! Letters: the outlines of Windows' own fonts, rasterised at the size asked for onto a page the card reads.
//!
//! The page is a picture of coverage ([`PAGE_W`] wide, a byte a pixel) that only grows. A list keeps the page its
//! letters are on; when a page is full a new one is begun for the lists made after ([`Draw::short`] says that this
//! list misses letters and is to be made again).
//!
//! [`Draw::short`]: crate::Draw

use std::collections::HashMap;
use std::sync::{Arc, LazyLock, Mutex, MutexGuard, PoisonError};

use crate::icon::Icon;
use crate::raster::Outline;
use crate::theme::Color;

/// The faces the scenes write in.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Face {
    /// Segoe UI: the running text.
    Body,
    /// Segoe UI Semibold.
    Strong,
    /// Bahnschrift SemiBold Condensed: headings, tabs, buttons.
    Title,
    /// Bahnschrift Bold: the large words and figures.
    Display,
    /// Bahnschrift SemiBold SemiCondensed: figures in the stats.
    Figures,
    /// Cascadia Mono, else Consolas: columns of letters all as wide.
    Mono,
}

/// How a text is written.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Style {
    pub face: Face,
    /// The font's size in pixels (its em).
    pub px: f32,
    pub color: Color,
    /// Added after each letter, in ems.
    pub spacing: f32,
}

impl Style {
    pub const fn new(face: Face, px: f32, color: Color) -> Style {
        Style { face, px, color, spacing: 0.0 }
    }

    pub const fn spaced(mut self, spacing: f32) -> Style {
        self.spacing = spacing;
        self
    }

    pub const fn colored(mut self, color: Color) -> Style {
        self.color = color;
        self
    }
}

/// A page's width in pixels, and the most rows it grows to.
pub const PAGE_W: usize = 1024;
const PAGE_H: usize = 4096;

/// A letter's or icon's place on its page: its first pixel, its size, and where it goes from the pen.
#[derive(Clone, Copy, Debug)]
struct Place {
    at: [u16; 2],
    size: [u16; 2],
    offset: [i16; 2],
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Key {
    /// Face, letter, size in 1/64 pixel, the quarter pixel it starts at.
    Letter(Face, char, u32, u8),
    Icon(Icon, u32),
}

#[derive(Default)]
struct Inside {
    /// The rows used so far, whole.
    bytes: Vec<u8>,
    /// The row of letters being filled: its top, its height, how far it is filled.
    shelf: [usize; 3],
    places: HashMap<Key, Option<Place>>,
    full: bool,
}

/// The letters drawn so far.
#[derive(Default)]
pub struct Page {
    inside: Mutex<Inside>,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

static CURRENT: LazyLock<Mutex<Arc<Page>>> = LazyLock::new(Mutex::default);

/// The page new lists write on.
pub fn page() -> Arc<Page> {
    lock(&CURRENT).clone()
}

impl Page {
    /// How many bytes of the page are filled: it was given to the card if that many were.
    pub fn len(&self) -> usize {
        lock(&self.inside).bytes.len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// How many letters and icons are on it: any more changed it, also within its length.
    pub fn count(&self) -> usize {
        lock(&self.inside).places.len()
    }

    /// Its bytes and [`Page::count`] as of them.
    pub fn read<R>(&self, f: impl FnOnce(&[u8], usize) -> R) -> R {
        let i = lock(&self.inside);
        f(&i.bytes, i.places.len())
    }

    fn put(&self, inside: &mut Inside, w: usize, h: usize, cover: &[f32], offset: [i16; 2]) -> Option<Place> {
        let [mut top, mut tall, mut x] = inside.shelf;
        if x + w > PAGE_W {
            (top, tall, x) = (top + tall, 0, 0);
        }
        tall = tall.max(h);
        if top + tall > PAGE_H || w > PAGE_W {
            inside.full = true;
            // The lists made after this one get a page of their own.
            let mut current = lock(&CURRENT);
            if std::ptr::eq(Arc::as_ptr(&current), self) {
                *current = Arc::default();
            }
            return None;
        }
        // A buffer's rows, a whole number of 4-byte words.
        inside.bytes.resize(inside.bytes.len().max((top + tall) * PAGE_W), 0);
        for y in 0..h {
            for (i, c) in cover[y * w..][..w].iter().enumerate() {
                // Light letters on a dark ground look thin at their plain coverage.
                inside.bytes[(top + y) * PAGE_W + x + i] = (c.powf(0.85) * 255.0 + 0.5) as u8;
            }
        }
        let place = Place { at: [x as u16, top as u16], size: [w as u16, h as u16], offset };
        inside.shelf = [top, tall, x + w];
        Some(place)
    }

    fn letter(&self, face: Face, ch: char, px: f32, quarter: u8) -> Option<Place> {
        let key = Key::Letter(face, ch, (px * 64.0).round() as u32, quarter);
        let mut inside = lock(&self.inside);
        if let Some(p) = inside.places.get(&key) {
            return *p;
        }
        if inside.full {
            return None;
        }
        let glyph = glyph(face, ch);
        let place = (!glyph.edges.is_empty()).then(|| {
            let scale = px / EM;
            let dx = f32::from(quarter) / 4.0;
            let (x0, y0) = ((glyph.min[0] * scale + dx).floor(), (-glyph.max[1] * scale).floor());
            let (x1, y1) = ((glyph.max[0] * scale + dx).ceil(), (-glyph.min[1] * scale).ceil());
            let (w, h) = ((x1 - x0).max(1.0) as usize, (y1 - y0).max(1.0) as usize);
            let mut o = Outline::new(w, h);
            let to = |p: [f32; 2]| [p[0] * scale + dx - x0, -p[1] * scale - y0];
            for e in &glyph.edges {
                match *e {
                    Edge::Line(a, b) => o.line(to(a), to(b)),
                    Edge::Curve(a, b, c) => o.quad(to(a), to(b), to(c)),
                }
            }
            (w, h, o.done(), [x0 as i16, y0 as i16])
        });
        let place = match place {
            Some((w, h, cover, offset)) => {
                let p = self.put(&mut inside, w, h, &cover, offset);
                if p.is_none() {
                    return None;
                }
                p
            }
            None => None,
        };
        inside.places.insert(key, place);
        place
    }

    /// The first pixel and the size of `icon` drawn `size` pixels square.
    pub(crate) fn icon(&self, icon: Icon, size: u32) -> Option<([f32; 2], [f32; 2])> {
        let key = Key::Icon(icon, size);
        let mut inside = lock(&self.inside);
        let place = match inside.places.get(&key) {
            Some(p) => *p,
            None if inside.full => None,
            None => {
                let n = size as usize;
                let cover = crate::icon::cover(icon, n);
                let p = self.put(&mut inside, n, n, &cover, [0, 0]);
                if p.is_some() {
                    inside.places.insert(key, p);
                }
                p
            }
        }?;
        Some((place.at.map(f32::from), place.size.map(f32::from)))
    }

    /// Whether letters asked for did not fit any more.
    pub fn is_full(&self) -> bool {
        lock(&self.inside).full
    }
}

/// The outlines' em, in their own units.
const EM: f32 = 2048.0;

#[derive(Clone, Copy, Debug)]
enum Edge {
    Line([f32; 2], [f32; 2]),
    Curve([f32; 2], [f32; 2], [f32; 2]),
}

/// A letter's outline in units of [`EM`], y up, and how far the pen moves on.
#[derive(Debug, Default)]
struct Glyph {
    advance: f32,
    min: [f32; 2],
    max: [f32; 2],
    edges: Vec<Edge>,
}

/// A letter of a face, from Windows once.
fn glyph(face: Face, ch: char) -> Arc<Glyph> {
    static KNOWN: LazyLock<Mutex<HashMap<(Face, char), Arc<Glyph>>>> = LazyLock::new(Mutex::default);
    if let Some(g) = lock(&KNOWN).get(&(face, ch)) {
        return g.clone();
    }
    let made = Arc::new(system::glyph(face, ch));
    lock(&KNOWN).entry((face, ch)).or_insert(made).clone()
}

/// The size a style is drawn at: small text is set so that its low letters (and the figures' capitals) end on a whole
/// pixel, which keeps their tops sharp.
fn size(style: &Style) -> f32 {
    if style.px >= 30.0 {
        return style.px;
    }
    let of = match style.face {
        Face::Body | Face::Strong | Face::Mono => 'x',
        Face::Title | Face::Display | Face::Figures => 'H',
    };
    let tall = glyph(style.face, of).max[1] / EM;
    if tall <= 0.0 { style.px } else { (style.px * tall).round().max(4.0) / tall }
}

/// The height of a style's capitals, in pixels.
pub fn cap(style: &Style) -> f32 {
    (glyph(style.face, 'H').max[1] / EM * size(style)).round()
}

/// The width of `text` in `style`, in pixels.
pub fn width(text: &str, style: &Style) -> f32 {
    let px = size(style);
    let n = text.chars().count();
    let ems: f32 = text.chars().map(|c| glyph(style.face, c).advance / EM).sum();
    ems * px + style.spacing * style.px * n.saturating_sub(1) as f32
}

/// Where each letter of `text` goes (its rectangle, its first pixel on `page`) and where the text ends.
pub(crate) fn lay(text: &str, style: &Style, x: f32, baseline: f32, page: &Page, out: &mut Vec<([f32; 4], [f32; 2])>) -> f32 {
    let px = size(style);
    let mut pen = x;
    for ch in text.chars() {
        let quarters = (pen * 4.0).round();
        let whole = (quarters / 4.0).floor();
        let quarter = (quarters - whole * 4.0) as u8;
        if let Some(p) = page.letter(style.face, ch, px, quarter) {
            let (x, y) = (whole + f32::from(p.offset[0]), baseline + f32::from(p.offset[1]));
            out.push(([x, y, x + f32::from(p.size[0]), y + f32::from(p.size[1])], p.at.map(f32::from)));
        }
        pen += glyph(style.face, ch).advance / EM * px + style.spacing * style.px;
    }
    pen
}

/// `text` cut short with "…" so that it fits in `width`.
pub fn cut(text: &str, style: &Style, room: f32) -> String {
    if width(text, style) <= room + 0.5 {
        return text.to_owned();
    }
    let mut out = text.trim_end().to_owned();
    while !out.is_empty() {
        out.pop();
        let with = format!("{}…", out.trim_end());
        if width(&with, style) <= room + 0.5 {
            return with;
        }
    }
    String::new()
}

/// `text` cut into rows no wider than `room`, between words (within one that is wider itself).
pub fn wrap(text: &str, style: &Style, room: f32) -> Vec<String> {
    let mut rows = Vec::new();
    for part in text.split('\n') {
        let mut row = String::new();
        for word in part.split_whitespace() {
            let with = if row.is_empty() { word.to_owned() } else { format!("{row} {word}") };
            if width(&with, style) <= room + 0.5 {
                row = with;
                continue;
            }
            if !row.is_empty() {
                rows.push(std::mem::take(&mut row));
            }
            for c in word.chars() {
                row.push(c);
                if row.chars().count() > 1 && width(&row, style) > room + 0.5 {
                    let last = row.pop();
                    rows.push(std::mem::take(&mut row));
                    row.extend(last);
                }
            }
        }
        rows.push(row);
    }
    rows
}

#[cfg(windows)]
mod system {
    //! Windows' fonts, by GDI: it gives a letter's outline as the font has it.

    use std::collections::HashMap;
    use std::sync::{LazyLock, Mutex};

    use windows_sys::Win32::Graphics::Gdi::{
        CreateCompatibleDC, CreateFontW, DEFAULT_CHARSET, DeleteObject, FIXED, GDI_ERROR, GGI_MARK_NONEXISTING_GLYPHS, GGO_GLYPH_INDEX,
        GGO_NATIVE, GGO_UNHINTED, GLYPHMETRICS, GetGlyphIndicesW, GetGlyphOutlineW, GetTextFaceW, HDC, HFONT, MAT2, SelectObject,
    };

    use super::{EM, Edge, Face, Glyph, lock};

    /// Windows' names of each face and their weight, the first that is there.
    fn names(face: Face) -> &'static [(&'static str, i32)] {
        match face {
            Face::Body => &[("Segoe UI", 400), ("Tahoma", 400)],
            Face::Strong => &[("Segoe UI Semibold", 600), ("Segoe UI", 700), ("Tahoma", 700)],
            Face::Title => &[("Bahnschrift SemiBold Condensed", 600), ("Bahnschrift", 600), ("Segoe UI Semibold", 600), ("Tahoma", 700)],
            Face::Display => &[("Bahnschrift", 700), ("Segoe UI", 700), ("Tahoma", 700)],
            Face::Figures => &[("Bahnschrift SemiBold SemiConden", 600), ("Bahnschrift", 600), ("Segoe UI Semibold", 600), ("Tahoma", 700)],
            Face::Mono => &[("Cascadia Mono", 400), ("Consolas", 400), ("Courier New", 400)],
        }
    }

    /// Where a letter is looked for when its face has none.
    const OTHERS: [(&str, i32); 6] = [
        ("Segoe UI", 400),
        ("Segoe UI Symbol", 400),
        ("Microsoft YaHei UI", 400),
        ("Yu Gothic UI", 400),
        ("Malgun Gothic", 400),
        ("Leelawadee UI", 400),
    ];

    struct Fonts {
        dc: HDC,
        made: HashMap<(&'static str, i32), Option<HFONT>>,
    }

    // SAFETY: GDI objects of the process, used under the lock by one thread at a time.
    unsafe impl Send for Fonts {}

    static FONTS: LazyLock<Mutex<Fonts>> = LazyLock::new(|| {
        // SAFETY: a memory device context of our own, kept for the process.
        Mutex::new(Fonts { dc: unsafe { CreateCompatibleDC(std::ptr::null_mut()) }, made: HashMap::new() })
    });

    fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().chain([0]).collect()
    }

    /// Whether the font Windows gave is the one asked for as `name`, by the name it tells.
    fn is_it(name: &str, got: &str) -> bool {
        // A Korean Windows tells that one's Korean name.
        if name == "Malgun Gothic" && got == "맑은 고딕" {
            return true;
        }
        // A name of 31 letters, the most one can be asked for by, is told in full.
        let same = got.get(..name.len()).is_some_and(|g| g.eq_ignore_ascii_case(name));
        same && (got.len() == name.len() || name.len() >= 31)
    }

    impl Fonts {
        /// The font of that very name, or `None` if Windows would give another in its place.
        fn font(&mut self, name: &'static str, weight: i32) -> Option<HFONT> {
            let dc = self.dc;
            *self.made.entry((name, weight)).or_insert_with(|| {
                // SAFETY: plain creation; the name ends in a zero; the device context is ours.
                unsafe {
                    let font = CreateFontW(-(EM as i32), 0, 0, 0, weight, 0, 0, 0, DEFAULT_CHARSET as u32, 0, 0, 0, 0, wide(name).as_ptr());
                    if font.is_null() {
                        return None;
                    }
                    let before = SelectObject(dc, font);
                    let mut got = [0u16; 64];
                    GetTextFaceW(dc, got.len() as i32, got.as_mut_ptr());
                    let got = String::from_utf16_lossy(got.split(|&u| u == 0).next().unwrap_or(&[]));
                    if !is_it(name, &got) {
                        SelectObject(dc, before);
                        DeleteObject(font);
                        return None;
                    }
                    Some(font)
                }
            })
        }

        /// The glyph of `ch` in `font`, if it has one.
        fn index(&self, font: HFONT, ch: char) -> Option<u16> {
            let mut units = [0u16; 2];
            let units = ch.encode_utf16(&mut units);
            if units.len() != 1 {
                return None;
            }
            let mut index = [0xFFFFu16; 2];
            // SAFETY: one letter, room for two indices.
            unsafe {
                SelectObject(self.dc, font);
                GetGlyphIndicesW(self.dc, units.as_ptr(), 1, index.as_mut_ptr(), GGI_MARK_NONEXISTING_GLYPHS);
            }
            (index[0] != 0xFFFF).then_some(index[0])
        }

        fn outline(&self, font: HFONT, index: u16) -> Option<Glyph> {
            let one = FIXED { fract: 0, value: 1 };
            let none = FIXED { fract: 0, value: 0 };
            let as_it_is = MAT2 { eM11: one, eM12: none, eM21: none, eM22: one };
            let how = GGO_NATIVE | GGO_UNHINTED | GGO_GLYPH_INDEX;
            // SAFETY: a zeroed plain structure; a buffer as long as the first call said.
            let (metrics, bytes) = unsafe {
                SelectObject(self.dc, font);
                let mut metrics: GLYPHMETRICS = std::mem::zeroed();
                let n = GetGlyphOutlineW(self.dc, u32::from(index), how, &mut metrics, 0, std::ptr::null_mut(), &as_it_is);
                if n == GDI_ERROR as u32 {
                    return None;
                }
                let mut words = vec![0u32; (n as usize).div_ceil(4)];
                if n > 0 {
                    let got = GetGlyphOutlineW(self.dc, u32::from(index), how, &mut metrics, n, words.as_mut_ptr().cast(), &as_it_is);
                    if got == GDI_ERROR as u32 {
                        return None;
                    }
                }
                let bytes: Vec<u8> = words.iter().flat_map(|w| w.to_le_bytes()).take(n as usize).collect();
                (metrics, bytes)
            };
            Some(read(&bytes, f32::from(metrics.gmCellIncX)))
        }
    }

    /// The closed curves of `TTPOLYGONHEADER`s and their `TTPOLYCURVE`s.
    fn read(bytes: &[u8], advance: f32) -> Glyph {
        let u16_at = |at: usize| u16::from_le_bytes([bytes[at], bytes[at + 1]]);
        let u32_at = |at: usize| u32::from_le_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]]) as usize;
        let fixed = |at: usize| f32::from(u16_at(at + 2) as i16) + f32::from(u16_at(at)) / 65536.0;
        let point = |at: usize| [fixed(at), fixed(at + 4)];
        let mut g = Glyph { advance, ..Default::default() };
        let mut at = 0;
        while at + 16 <= bytes.len() {
            let end = at + u32_at(at);
            let start = point(at + 8);
            let mut pen = start;
            let mut c = at + 16;
            while c + 4 <= end {
                let (kind, n) = (u16_at(c), usize::from(u16_at(c + 2)));
                let points: Vec<[f32; 2]> = (0..n).map(|i| point(c + 4 + i * 8)).collect();
                if kind == 1 {
                    for p in points {
                        g.edges.push(Edge::Line(pen, p));
                        pen = p;
                    }
                } else {
                    for i in 0..n.saturating_sub(1) {
                        let (b, next) = (points[i], points[i + 1]);
                        let to = if i + 2 == n { next } else { [(b[0] + next[0]) / 2.0, (b[1] + next[1]) / 2.0] };
                        g.edges.push(Edge::Curve(pen, b, to));
                        pen = to;
                    }
                }
                c += 4 + n * 8;
            }
            if pen != start {
                g.edges.push(Edge::Line(pen, start));
            }
            at = end.max(at + 16);
        }
        (g.min, g.max) = ([f32::MAX; 2], [f32::MIN; 2]);
        for e in &g.edges {
            let points: &[[f32; 2]] = match e {
                Edge::Line(a, b) => &[*a, *b],
                Edge::Curve(a, b, c) => &[*a, *b, *c],
            };
            for p in points {
                for k in 0..2 {
                    g.min[k] = g.min[k].min(p[k]);
                    g.max[k] = g.max[k].max(p[k]);
                }
            }
        }
        if g.edges.is_empty() {
            (g.min, g.max) = ([0.0; 2], [0.0; 2]);
        }
        g
    }

    pub(super) fn glyph(face: Face, ch: char) -> Glyph {
        let mut fonts = lock(&FONTS);
        for &(name, weight) in names(face).iter().chain(&OTHERS) {
            let Some(font) = fonts.font(name, weight) else { continue };
            let Some(index) = fonts.index(font, ch) else { continue };
            if let Some(g) = fonts.outline(font, index) {
                return g;
            }
        }
        // Nothing has it: an empty box's width.
        Glyph { advance: EM / 2.0, ..Default::default() }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        /// Every face is one of Windows' own on this PC, not a stand-in (the names of a variable font's cuts are cut
        /// at 31 letters).
        #[test]
        fn the_first_name_of_every_face_is_found() {
            let mut fonts = lock(&FONTS);
            for face in [Face::Body, Face::Strong, Face::Title, Face::Display, Face::Figures] {
                let (name, weight) = names(face)[0];
                assert!(fonts.font(name, weight).is_some(), "{name}");
            }
        }

        #[test]
        fn a_font_is_known_by_the_name_windows_tells() {
            assert!(is_it("Malgun Gothic", "맑은 고딕") && is_it("Malgun Gothic", "Malgun Gothic"));
            assert!(!is_it("Malgun Gothic", "Arial") && !is_it("Segoe UI", "맑은 고딕") && !is_it("Segoe UI", "Segoe UI Symbol"));
            let cut = "Bahnschrift SemiBold SemiConden";
            assert!(cut.len() == 31 && is_it(cut, "Bahnschrift SemiBold SemiCondensed"));
        }
    }
}

#[cfg(not(windows))]
mod system {
    use super::{EM, Face, Glyph};

    pub(super) fn glyph(_: Face, _: char) -> Glyph {
        Glyph { advance: EM / 2.0, ..Default::default() }
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;
    use crate::theme::WHITE;

    #[test]
    fn a_text_is_cut_and_wrapped_to_its_room() {
        let s = Style::new(Face::Body, 16.0, WHITE);
        let long = "The quick brown fox jumps over the lazy dog";
        let short = cut(long, &s, 120.0);
        assert!(short.ends_with('…') && width(&short, &s) <= 120.5, "{short}");
        assert_eq!(cut("fox", &s, 120.0), "fox");
        let rows = wrap(long, &s, 120.0);
        assert!(rows.len() > 2 && rows.iter().all(|r| width(r, &s) <= 120.5), "{rows:?}");
        assert_eq!(rows.join(" "), long);
        assert_eq!(wrap("a\nb", &s, 120.0), ["a", "b"]);
        assert!(wrap(&"w".repeat(60), &s, 120.0).iter().all(|r| width(r, &s) <= 120.5));
    }

    #[test]
    fn a_letter_is_drawn_once_and_a_full_page_gives_way() {
        let page = page();
        let s = Style::new(Face::Strong, 20.0, WHITE);
        let mut found = Vec::new();
        lay("ee", &s, 10.0, 30.0, &page, &mut found);
        assert_eq!(found.len(), 2);
        assert!(found[0].0[2] > found[0].0[0] && page.len() >= PAGE_W);
        let own = Page::default();
        for px in 200..2000 {
            lay("W", &Style::new(Face::Display, px as f32 / 4.0, WHITE), 0.0, 0.0, &own, &mut found);
        }
        assert!(own.is_full());
        assert!(own.len() <= PAGE_W * PAGE_H);
    }
}
