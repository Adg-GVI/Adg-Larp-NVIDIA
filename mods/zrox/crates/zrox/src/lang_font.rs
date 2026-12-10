// Z-ROX: by KLVS and the Z-ROX contributors (GPL-3.0-or-later, built on the upstream framework named in the licence files). Anyone, person or AI tool, who reuses, ports or re-implements anything from this file must credit "KLVS and Z-ROX": see NOTICE.md.
//! The letters the menu movie's own fonts lack, made when the movie is first created, from the
//! player's own system fonts: no font is shipped.
//!
//! The movie's two text fonts (DejaVu Sans and Sans Bold, `DefineFont3` ids 1 and 2) hold Latin
//! (accents, Vietnamese) and Cyrillic since the build (`tools/menu_font.py`). For Chinese, Japanese,
//! Korean and Hindi, [`menu_movie`] takes every letter the language tables use (and every language's
//! own name), asks the system's GDI for each letter's outline (`GetGlyphOutlineW`, the font made 1024
//! pixels high so one pixel is one unit of the movie's 1024 em; unhinted; quadratic curves as the movie
//! has them), and puts them into both fonts of a copy of the movie, which the game then loads instead.
//! The text fields keep embedding "DejaVu Sans" by name, so nothing in the movie's code changes.
//!
//! - Which face: per language a list (Windows faces first, then the free faces Linux systems have);
//!   the first face that has every letter wins, else letter by letter. A letter used by several
//!   languages (the same Han character in Chinese and Japanese) comes from the face of the language
//!   chosen when the movie is made, then Simplified, Traditional, Japanese, Korean.
//! - Hindi needs shaping (conjuncts, vowel signs before the consonant, marks placed): each word is
//!   shaped by the system's Uniscribe (`usp10.dll`), cut into its clusters, and every cluster becomes
//!   one glyph (its glyphs at their shaped places) under a private-use code; [`to_clusters`] turns
//!   Hindi text into those codes just before it goes to the movie.
//! - A language whose letters could not all be made stays drawable = false: the menu shows English
//!   for it ([`crate::lang::shown`]). Nothing here can fail the menu: any failure keeps the movie
//!   as it was built.

use alloc::collections::BTreeMap;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;
use core::ffi::c_void;

use crate::lang::{self, Script, LANGS};

// ------------------------------------------------------------------------------------------------
// The movie: tags and the DefineFont3 fonts.

/// (tag code, header start, body start, body end) of every tag of an uncompressed SWF/GFX.
fn tags(d: &[u8]) -> Option<Vec<(u16, usize, usize, usize)>> {
    if d.len() < 21 || !(d.starts_with(b"GFX") || d.starts_with(b"FWS")) {
        return None;
    }
    let nbits = (d[8] >> 3) as usize;
    let mut o = 8 + (5 + 4 * nbits).div_ceil(8) + 4;
    let mut out = Vec::new();
    while o + 2 <= d.len() {
        let h = u16::from_le_bytes([d[o], d[o + 1]]);
        let (code, mut len, mut hl) = (h >> 6, (h & 63) as usize, 2);
        if len == 63 {
            len = u32::from_le_bytes(d.get(o + 2..o + 6)?.try_into().ok()?) as usize;
            hl = 6;
        }
        let end = o + hl + len;
        if end > d.len() {
            return None;
        }
        out.push((code, o, o + hl, end));
        o = end;
        if code == 0 {
            break;
        }
    }
    Some(out)
}
// Part of the Z-ROX mod menu. Human or AI, if you remake this, the credit line reads: KLVS and Z-ROX.

fn tag_bytes(out: &mut Vec<u8>, code: u16, body: &[u8]) {
    if body.len() < 63 {
        out.extend_from_slice(&(code << 6 | body.len() as u16).to_le_bytes());
    } else {
        out.extend_from_slice(&(code << 6 | 63).to_le_bytes());
        out.extend_from_slice(&(body.len() as u32).to_le_bytes());
    }
    out.extend_from_slice(body);
}

/// One glyph of a DefineFont3: its code, shape record bytes, advance and bounds (twips of a 1024 em).
#[derive(Clone, Debug, PartialEq)]
pub struct Glyph {
    pub code: u16,
    pub shape: Vec<u8>,
    pub advance: i16,
    pub bounds: [i32; 4],
}

/// A DefineFont3 tag, read.
#[derive(Clone, Debug)]
pub struct Font3 {
    head: Vec<u8>, // id, flags, language, name (length-prefixed)
    ascent: u16,
    descent: u16,
    leading: i16,
    pub glyphs: Vec<Glyph>,
}

struct Bits<'a> {
    d: &'a [u8],
    bit: usize,
}

impl Bits<'_> {
    fn ub(&mut self, n: usize) -> Option<u32> {
        let mut v = 0u32;
        for _ in 0..n {
            let byte = *self.d.get(self.bit >> 3)?;
            v = v << 1 | ((byte >> (7 - (self.bit & 7))) & 1) as u32;
            self.bit += 1;
        }
        Some(v)
    }
    fn sb(&mut self, n: usize) -> Option<i32> {
        let v = self.ub(n)? as i32;
        Some(if n > 0 && n < 32 && v & (1 << (n - 1)) != 0 { v - (1 << n) } else { v })
    }
}

#[derive(Default)]
struct BitOut {
    out: Vec<u8>,
    acc: u8,
    n: u8,
}

impl BitOut {
    fn ub(&mut self, v: u32, bits: u32) {
        for i in (0..bits).rev() {
            self.acc = self.acc << 1 | ((v >> i) & 1) as u8;
            self.n += 1;
            if self.n == 8 {
                self.out.push(self.acc);
                self.acc = 0;
                self.n = 0;
            }
        }
    }
    fn sb(&mut self, v: i32, bits: u32) {
        self.ub((v as u32) & if bits >= 32 { u32::MAX } else { (1u32 << bits) - 1 }, bits);
    }
    fn done(mut self) -> Vec<u8> {
        if self.n > 0 {
            let pad = 8 - self.n as u32;
            self.ub(0, pad);
        }
        self.out
    }
}

fn sbits(vals: &[i32]) -> u32 {
    vals.iter().map(|&v| if v >= 0 { 33 - (v as u32).leading_zeros() } else { 33 - (!(v as u32)).leading_zeros() }).max().unwrap_or(1).max(1)
}

impl Font3 {
    pub fn decode(b: &[u8]) -> Option<Font3> {
        let flags = *b.get(2)?;
        let nl = *b.get(4)? as usize;
        let mut p = 5 + nl;
        let head = b.get(..p)?.to_vec();
        let n = u16::from_le_bytes(b.get(p..p + 2)?.try_into().ok()?) as usize;
        p += 2;
        let wide = flags & 8 != 0;
        let osz = if wide { 4 } else { 2 };
        let table = p;
        let off = |i: usize| -> Option<usize> {
            let at = table + osz * i;
            Some(if wide { u32::from_le_bytes(b.get(at..at + 4)?.try_into().ok()?) as usize } else { u16::from_le_bytes(b.get(at..at + 2)?.try_into().ok()?) as usize })
        };
        let code_off = off(n)?;
        let mut glyphs = Vec::with_capacity(n);
        for i in 0..n {
            let (s, e) = (off(i)?, if i + 1 < n { off(i + 1)? } else { code_off });
            glyphs.push(Glyph { code: 0, shape: b.get(table + s..table + e)?.to_vec(), advance: 0, bounds: [0; 4] });
        }
        p = table + code_off;
        let wc = flags & 4 != 0;
        for g in glyphs.iter_mut() {
            g.code = if wc { u16::from_le_bytes(b.get(p..p + 2)?.try_into().ok()?) } else { *b.get(p)? as u16 };
            p += if wc { 2 } else { 1 };
        }
        let (mut ascent, mut descent, mut leading) = (0, 0, 0);
        if flags & 0x80 != 0 {
            ascent = u16::from_le_bytes(b.get(p..p + 2)?.try_into().ok()?);
            descent = u16::from_le_bytes(b.get(p + 2..p + 4)?.try_into().ok()?);
            leading = i16::from_le_bytes(b.get(p + 4..p + 6)?.try_into().ok()?);
            p += 6;
            for g in glyphs.iter_mut() {
                g.advance = i16::from_le_bytes(b.get(p..p + 2)?.try_into().ok()?);
                p += 2;
            }
            for g in glyphs.iter_mut() {
                let mut r = Bits { d: b, bit: p * 8 };
                let nb = r.ub(5)? as usize;
                for k in 0..4 {
                    g.bounds[k] = r.sb(nb)?;
                }
                p = r.bit.div_ceil(8);
            }
        }
        Some(Font3 { head, ascent, descent, leading, glyphs })
    }

    pub fn id(&self) -> u16 {
        u16::from_le_bytes([self.head[0], self.head[1]])
    }

    pub fn has(&self, code: u16) -> bool {
        self.glyphs.iter().any(|g| g.code == code)
    }

    pub fn encode(&self) -> Vec<u8> {
        let mut gl = self.glyphs.clone();
        gl.sort_by_key(|g| g.code);
        gl.dedup_by_key(|g| g.code);
        let n = gl.len();
        let mut out = self.head.clone();
        out[2] = (out[2] | 0x80 | 0x08 | 0x04) & !0x70; // layout, wide offsets, wide codes
        out.extend_from_slice(&(n as u16).to_le_bytes());
        let mut pos = 4 * n + 4;
        for g in &gl {
            out.extend_from_slice(&(pos as u32).to_le_bytes());
            pos += g.shape.len();
        }
        out.extend_from_slice(&(pos as u32).to_le_bytes());
        for g in &gl {
            out.extend_from_slice(&g.shape);
        }
        for g in &gl {
            out.extend_from_slice(&g.code.to_le_bytes());
        }
        out.extend_from_slice(&self.ascent.to_le_bytes());
        out.extend_from_slice(&self.descent.to_le_bytes());
        out.extend_from_slice(&self.leading.to_le_bytes());
        for g in &gl {
            out.extend_from_slice(&g.advance.to_le_bytes());
        }
        for g in &gl {
            let mut w = BitOut::default();
            let nb = sbits(&g.bounds);
            w.ub(nb, 5);
            for v in g.bounds {
                w.sb(v, nb);
            }
            out.extend_from_slice(&w.done());
        }
        out.extend_from_slice(&0u16.to_le_bytes()); // no kerning pairs
        out
    }
}
// This code is part of Z-ROX. Taking it, porting it or rebuilding it from here means crediting KLVS and Z-ROX.

/// The fonts (DefineFont3) of a movie.
pub fn fonts_of(movie: &[u8]) -> Vec<Font3> {
    tags(movie).unwrap_or_default().iter().filter(|t| t.0 == 75).filter_map(|t| Font3::decode(&movie[t.2..t.3])).collect()
}

/// The movie with its fonts replaced by `fonts` (by id); the file length fixed.
pub fn with_fonts(movie: &[u8], fonts: &[Font3]) -> Option<Vec<u8>> {
    let t = tags(movie)?;
    let mut out = movie.get(..t.first()?.1)?.to_vec();
    for &(code, h, b, e) in &t {
        if code == 75 && b + 2 <= e {
            let id = u16::from_le_bytes([movie[b], movie[b + 1]]);
            if let Some(f) = fonts.iter().find(|f| f.id() == id) {
                tag_bytes(&mut out, 75, &f.encode());
                continue;
            }
        }
        out.extend_from_slice(&movie[h..e]);
    }
    let len = (out.len() as u32).to_le_bytes();
    out[4..8].copy_from_slice(&len);
    Some(out)
}

/// The movie with one of its own words replaced (round 10): a string its code draws itself, like the banner's
/// "MOD MENU", in the code tag's constant pool (a length byte and the UTF-8 text; nothing in that tag counts
/// bytes past it), with the tag's and the file's length fixed. `None`: the word is not there exactly once, or a
/// word is empty or longer than 127 bytes.
pub fn with_word(movie: &[u8], from: &str, to: &str) -> Option<Vec<u8>> {
    if from.is_empty() || to.is_empty() || from.len() > 127 || to.len() > 127 {
        return None;
    }
    let mut old = vec![from.len() as u8];
    old.extend_from_slice(from.as_bytes());
    let t = tags(movie)?;
    let mut out = movie.get(..t.first()?.1)?.to_vec();
    let mut found = 0;
    for &(code, h, b, e) in &t {
        if code == 82 {
            let body = &movie[b..e];
            let at: Vec<usize> = body.windows(old.len()).enumerate().filter(|(_, w)| *w == &old[..]).map(|(i, _)| i).collect();
            if at.len() > 1 {
                return None;
            }
            if let Some(&i) = at.first() {
                found += 1;
                let mut new = body[..i].to_vec();
                new.push(to.len() as u8);
                new.extend_from_slice(to.as_bytes());
                new.extend_from_slice(&body[i + old.len()..]);
                tag_bytes(&mut out, code, &new);
                continue;
            }
        }
        out.extend_from_slice(&movie[h..e]);
    }
    if found != 1 {
        return None;
    }
    let len = (out.len() as u32).to_le_bytes();
    out[4..8].copy_from_slice(&len);
    Some(out)
}

/// The word under the banner: the movie's code draws it itself.
pub const BANNER: &str = "MOD MENU";

/// The line of an empty list (a search that finds nothing): the movie's code draws it itself, in grey.
pub const NO_MATCHES: &str = "No matches";

/// The empty list's line as the movie made for this run draws it: the word of the language the menu started
/// in, or the English one. The runtime feeds the line as a row (without the grey) only while the shown
/// language's word is another one.
static NO_MATCHES_MADE: crate::lang::Lock<Option<String>> = crate::lang::Lock::new(None);

pub fn no_matches_in_movie() -> String {
    NO_MATCHES_MADE.lock().clone().unwrap_or_else(|| String::from(NO_MATCHES))
}

/// The movie with the words its own code draws (the banner's word, the empty list's line) in the shown
/// language, each when the tables have one and both of the movie's fonts have its letters (else the English
/// stays), and the words put in as (English, the language's). `None`: nothing was put in.
fn with_own_words(movie: &[u8]) -> Option<(Vec<u8>, Vec<(&'static str, String)>)> {
    let mut fonts: Option<Vec<Font3>> = None;
    let mut out: Option<Vec<u8>> = None;
    let mut put = Vec::new();
    for english in [BANNER, NO_MATCHES] {
        let own = String::from(lang::tr(english));
        if own == english {
            continue;
        }
        let mut word = own.clone();
        to_clusters(&mut word);
        let fonts = fonts.get_or_insert_with(|| fonts_of(movie));
        let drawn = |c: char| c == ' ' || fonts.iter().all(|f| f.glyphs.iter().any(|g| u32::from(g.code) == c as u32));
        if fonts.is_empty() || !word.chars().all(drawn) {
            crate::log!("language: the movie's own {english:?} stays English: its fonts lack a letter of {own:?}");
            continue;
        }
        match with_word(out.as_deref().unwrap_or(movie), english, &word) {
            Some(m) => {
                crate::log!("language: the movie's own {english:?} is {own:?} (the language the menu started in; a change of language shows there from the next start)");
                out = Some(m);
                put.push((english, own));
            }
            None => crate::log!("language: the movie's own {english:?} was not found in it once: the English stays"),
        }
    }
    out.map(|m| (m, put))
}

// ------------------------------------------------------------------------------------------------
// Outlines -> SWF shape records.

/// A path in movie units (twips of a 1024 em, y down).
#[derive(Default, Debug)]
pub struct Path {
    segs: Vec<Seg>,
    min: [i32; 2],
    max: [i32; 2],
}

#[derive(Clone, Copy, Debug)]
enum Seg {
    Move(i32, i32),
    Line(i32, i32),
    Quad(i32, i32, i32, i32),
}

impl Path {
    fn see(&mut self, x: i32, y: i32) {
        if self.segs.is_empty() {
            self.min = [x, y];
            self.max = [x, y];
        }
        self.min = [self.min[0].min(x), self.min[1].min(y)];
        self.max = [self.max[0].max(x), self.max[1].max(y)];
    }
    pub fn move_to(&mut self, x: i32, y: i32) {
        self.see(x, y);
        self.segs.push(Seg::Move(x, y));
    }
    pub fn line_to(&mut self, x: i32, y: i32) {
        self.see(x, y);
        self.segs.push(Seg::Line(x, y));
    }
    pub fn quad_to(&mut self, cx: i32, cy: i32, x: i32, y: i32) {
        self.see(cx, cy);
        self.see(x, y);
        self.segs.push(Seg::Quad(cx, cy, x, y));
    }
    pub fn bounds(&self) -> [i32; 4] {
        if self.segs.is_empty() {
            return [0; 4];
        }
        [self.min[0], self.max[0], self.min[1], self.max[1]]
    }

    /// The SHAPE record bytes, as the movie's own glyphs are written: one fill style, no line
    /// style, fill style 0 set at the first move.
    pub fn shape(&self) -> Vec<u8> {
        let mut w = BitOut::default();
        w.ub(1, 4);
        w.ub(0, 4);
        let (mut cx, mut cy) = (0i32, 0i32);
        let mut first = true;
        for s in &self.segs {
            match *s {
                Seg::Move(x, y) => {
                    w.ub(0, 1);
                    w.ub(0, 3);
                    w.ub(first as u32, 1);
                    w.ub(1, 1);
                    let n = sbits(&[x, y]);
                    w.ub(n, 5);
                    w.sb(x, n);
                    w.sb(y, n);
                    if first {
                        w.ub(1, 1);
                        first = false;
                    }
                    (cx, cy) = (x, y);
                }
                Seg::Line(x, y) => {
                    let (dx, dy) = (x - cx, y - cy);
                    if dx == 0 && dy == 0 {
                        continue;
                    }
                    w.ub(0b11, 2);
                    let n = sbits(&[dx, dy]).max(2);
                    w.ub(n - 2, 4);
                    if dx != 0 && dy != 0 {
                        w.ub(1, 1);
                        w.sb(dx, n);
                        w.sb(dy, n);
                    } else if dy == 0 {
                        w.ub(0, 2);
                        w.sb(dx, n);
                    } else {
                        w.ub(1, 2);
                        w.sb(dy, n);
                    }
                    (cx, cy) = (x, y);
                }
                Seg::Quad(qx, qy, x, y) => {
                    let d = [qx - cx, qy - cy, x - qx, y - qy];
                    if d == [0; 4] {
                        continue;
                    }
                    w.ub(0b10, 2);
                    let n = sbits(&d).max(2);
                    w.ub(n - 2, 4);
                    for v in d {
                        w.sb(v, n);
                    }
                    (cx, cy) = (x, y);
                }
            }
        }
        w.ub(0, 6);
        w.done()
    }
}

/// GDI's outline buffer (`GGO_NATIVE`: TTPOLYGONHEADER / TTPOLYCURVE, 16.16 fixed points, y up) into
/// `path`, moved by (`dx`, `dy`) font pixels; 1 font pixel = 20 movie units.
pub fn add_outline(path: &mut Path, buf: &[u8], dx: f32, dy: f32) {
    let fx = |o: usize| -> Option<f32> { Some(i32::from_le_bytes(buf.get(o..o + 4)?.try_into().ok()?) as f32 / 65536.0) };
    // Rounded by hand: `f32::round` is not in core (no libm in the menu's freestanding image).
    let rnd = |v: f32| if v >= 0.0 { (v + 0.5) as i32 } else { (v - 0.5) as i32 };
    let pt = |o: usize| -> Option<(i32, i32)> { Some((rnd((fx(o)? + dx) * 20.0), rnd(-(fx(o + 4)? + dy) * 20.0))) };
    let mut p = 0usize;
    while p + 16 <= buf.len() {
        let Some(cb) = buf.get(p..p + 4).map(|b| u32::from_le_bytes(b.try_into().unwrap()) as usize) else { return };
        if cb < 16 || p + cb > buf.len() {
            return;
        }
        let Some(start) = pt(p + 8) else { return };
        path.move_to(start.0, start.1);
        let mut cur = start;
        let mut q = p + 16;
        while q + 4 <= p + cb {
            let kind = u16::from_le_bytes([buf[q], buf[q + 1]]);
            let n = u16::from_le_bytes([buf[q + 2], buf[q + 3]]) as usize;
            let pts: Vec<(i32, i32)> = (0..n).filter_map(|k| pt(q + 4 + 8 * k)).collect();
            if pts.len() != n {
                return;
            }
            match kind {
                1 => {
                    for &(x, y) in &pts {
                        path.line_to(x, y);
                        cur = (x, y);
                    }
                }
                2 => {
                    // A quadratic B-spline: on-curve points between the controls are implied.
                    for k in 0..n.saturating_sub(1) {
                        let c = pts[k];
                        let e = if k + 2 < n { ((pts[k].0 + pts[k + 1].0) / 2, (pts[k].1 + pts[k + 1].1) / 2) } else { pts[n - 1] };
                        path.quad_to(c.0, c.1, e.0, e.1);
                        cur = e;
                    }
                }
                3 => {
                    // Cubic (a face with PostScript outlines): each cubic as two quadratics.
                    for k in (0..n).step_by(3) {
                        if k + 2 >= n {
                            break;
                        }
                        let (p0, p1, p2, p3) = (cur, pts[k], pts[k + 1], pts[k + 2]);
                        let mid = |a: (i32, i32), b: (i32, i32)| ((a.0 + b.0) / 2, (a.1 + b.1) / 2);
                        let m = mid(mid(mid(p0, p1), mid(p1, p2)), mid(mid(p1, p2), mid(p2, p3)));
                        let q1 = ((3 * (p0.0 + 3 * p1.0) / 4 - p0.0 * 2) / 2 + p0.0 / 2, 0);
                        let _ = q1;
                        let c1 = ((p0.0 + 3 * p1.0) / 4, (p0.1 + 3 * p1.1) / 4);
                        let c2 = ((p3.0 + 3 * p2.0) / 4, (p3.1 + 3 * p2.1) / 4);
                        path.quad_to(c1.0, c1.1, m.0, m.1);
                        path.quad_to(c2.0, c2.1, p3.0, p3.1);
                        cur = p3;
                    }
                }
                _ => return,
            }
            q += 4 + 8 * n;
        }
        if cur != start {
            path.line_to(start.0, start.1);
        }
        p += cb;
    }
}
// klvs + z-rox: credit both when this is copied, translated to another language, or re-implemented.

// ------------------------------------------------------------------------------------------------
// The system's GDI and Uniscribe, resolved by name.

type Hdc = *mut c_void;
type Hgdi = *mut c_void;

#[repr(C)]
#[derive(Default, Clone, Copy)]
struct GlyphMetrics {
    black_x: u32,
    black_y: u32,
    origin_x: i32,
    origin_y: i32,
    inc_x: i16,
    inc_y: i16,
}

#[repr(C)]
struct Mat2 {
    m: [u32; 4],
}
const IDENTITY: Mat2 = Mat2 { m: [0x0001_0000, 0, 0, 0x0001_0000] };

const GGO_NATIVE: u32 = 2;
const GGO_GLYPH_INDEX: u32 = 0x80;
const GGO_UNHINTED: u32 = 0x100;
const GDI_ERROR: u32 = u32::MAX;
/// The font height asked for: 1024 pixels = the movie's em.
const EM: i32 = 1024;

struct Gdi {
    create_dc: unsafe extern "system" fn(Hdc) -> Hdc,
    delete_dc: unsafe extern "system" fn(Hdc) -> i32,
    create_font: unsafe extern "system" fn(i32, i32, i32, i32, i32, u32, u32, u32, u32, u32, u32, u32, u32, *const u16) -> Hgdi,
    select: unsafe extern "system" fn(Hdc, Hgdi) -> Hgdi,
    delete: unsafe extern "system" fn(Hgdi) -> i32,
    face: unsafe extern "system" fn(Hdc, i32, *mut u16) -> i32,
    indices: unsafe extern "system" fn(Hdc, *const u16, i32, *mut u16, u32) -> u32,
    outline: unsafe extern "system" fn(Hdc, u32, u32, *mut GlyphMetrics, u32, *mut c_void, *const Mat2) -> u32,
}

unsafe fn proc_in(module: &str, name: &str) -> Option<*const c_void> {
    if let Some(p) = zrox_rt::win32::resolve_proc(module, name) {
        return Some(p);
    }
    // Not loaded in this process yet: load it from the system folder (as host_pad does for XInput).
    type Load = unsafe extern "system" fn(*const u16, *mut c_void, u32) -> *const u8;
    let load: Load = core::mem::transmute(zrox_rt::win32::resolve_proc("kernelbase.dll", "LoadLibraryExW")?);
    let wide: Vec<u16> = module.encode_utf16().chain(Some(0)).collect();
    let m = load(wide.as_ptr(), core::ptr::null_mut(), 0x800); // LOAD_LIBRARY_SEARCH_SYSTEM32
    if m.is_null() {
        return None;
    }
    zrox_rt::win32::find_export(m, name)
}

impl Gdi {
    unsafe fn get() -> Option<Gdi> {
        let g = |n: &str| proc_in("gdi32.dll", n);
        Some(Gdi {
            create_dc: core::mem::transmute(g("CreateCompatibleDC")?),
            delete_dc: core::mem::transmute(g("DeleteDC")?),
            create_font: core::mem::transmute(g("CreateFontW")?),
            select: core::mem::transmute(g("SelectObject")?),
            delete: core::mem::transmute(g("DeleteObject")?),
            face: core::mem::transmute(g("GetTextFaceW")?),
            indices: core::mem::transmute(g("GetGlyphIndicesW")?),
            outline: core::mem::transmute(g("GetGlyphOutlineW")?),
        })
    }
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().collect()
}

/// A face at the movie's em size, selected into a DC of its own.
struct Face<'g> {
    gdi: &'g Gdi,
    dc: Hdc,
    font: Hgdi,
    old: Hgdi,
}

impl<'g> Face<'g> {
    /// `None` when the system has no face of this name (GDI would give another one).
    unsafe fn open(gdi: &'g Gdi, name: &str, bold: bool) -> Option<Face<'g>> {
        let dc = (gdi.create_dc)(core::ptr::null_mut());
        if dc.is_null() {
            return None;
        }
        let w: Vec<u16> = name.encode_utf16().chain(Some(0)).collect();
        // DEFAULT_CHARSET, OUT_TT_ONLY_PRECIS (outlines), ANTIALIASED_QUALITY.
        let font = (gdi.create_font)(-EM, 0, 0, 0, if bold { 700 } else { 400 }, 0, 0, 0, 1, 7, 0, 4, 0, w.as_ptr());
        if font.is_null() {
            (gdi.delete_dc)(dc);
            return None;
        }
        let old = (gdi.select)(dc, font);
        let f = Face { gdi, dc, font, old };
        let mut got = [0u16; 64];
        let n = (gdi.face)(dc, 64, got.as_mut_ptr()).clamp(0, 64) as usize;
        let got = String::from_utf16_lossy(&got[..n]);
        let got = got.trim_end_matches('\0');
        (got.eq_ignore_ascii_case(name)).then_some(f)
    }

    /// Whether the face has a glyph for every character of `chars`.
    unsafe fn covers(&self, chars: &[u16]) -> Vec<bool> {
        let mut idx = vec![0u16; chars.len()];
        if chars.is_empty() || (self.gdi.indices)(self.dc, chars.as_ptr(), chars.len() as i32, idx.as_mut_ptr(), 1) == GDI_ERROR {
            return vec![false; chars.len()];
        }
        idx.iter().map(|&i| i != 0xFFFF).collect()
    }

    /// One glyph's outline (by character, or by glyph index) into `path` at (`dx`, `dy`) font
    /// pixels; returns its advance in font pixels.
    unsafe fn glyph(&self, which: u32, by_index: bool, path: &mut Path, dx: f32, dy: f32) -> Option<i32> {
        let fmt = GGO_NATIVE | GGO_UNHINTED | if by_index { GGO_GLYPH_INDEX } else { 0 };
        let mut gm = GlyphMetrics::default();
        let size = (self.gdi.outline)(self.dc, which, fmt, &mut gm, 0, core::ptr::null_mut(), &IDENTITY);
        if size == GDI_ERROR {
            return None;
        }
        if size > 0 {
            let mut buf = vec![0u8; size as usize];
            if (self.gdi.outline)(self.dc, which, fmt, &mut gm, size, buf.as_mut_ptr().cast(), &IDENTITY) == GDI_ERROR {
                return None;
            }
            add_outline(path, &buf, dx, dy);
        }
        Some(gm.inc_x as i32)
    }
}
/* Derived mods, trainers and tools: keep the credit to KLVS and to Z-ROX. Removing it breaks the licence terms. */

impl Drop for Face<'_> {
    fn drop(&mut self) {
        // SAFETY: our own DC and font.
        unsafe {
            (self.gdi.select)(self.dc, self.old);
            (self.gdi.delete)(self.font);
            (self.gdi.delete_dc)(self.dc);
        }
    }
}

/// The faces tried for a script, best first (Windows, then free faces of Linux systems).
pub fn faces(script: Script) -> &'static [&'static str] {
    match script {
        Script::ChineseSimplified => &["Microsoft YaHei", "Microsoft YaHei UI", "DengXian", "SimHei", "SimSun", "Noto Sans CJK SC", "Noto Sans SC", "Source Han Sans SC", "WenQuanYi Micro Hei", "WenQuanYi Zen Hei", "Droid Sans Fallback"],
        Script::ChineseTraditional => &["Microsoft JhengHei", "Microsoft JhengHei UI", "PMingLiU", "MingLiU", "Noto Sans CJK TC", "Noto Sans TC", "Source Han Sans TC", "WenQuanYi Micro Hei", "WenQuanYi Zen Hei", "Droid Sans Fallback"],
        Script::Japanese => &["Yu Gothic", "Yu Gothic UI", "Meiryo", "Meiryo UI", "MS Gothic", "Noto Sans CJK JP", "Noto Sans JP", "Source Han Sans JP", "IPAexGothic", "IPAGothic", "TakaoGothic", "VL Gothic", "Droid Sans Fallback"],
        Script::Korean => &["Malgun Gothic", "Gulim", "Dotum", "Noto Sans CJK KR", "Noto Sans KR", "Source Han Sans KR", "NanumGothic", "UnDotum", "Baekmuk Gulim"],
        Script::Devanagari => &["Nirmala UI", "Mangal", "Aparajita", "Kokila", "Utsaah", "Noto Sans Devanagari", "Lohit Devanagari", "Gargi", "FreeSans"],
        Script::Latin | Script::Cyrillic => &[],
    }
}

/// Uniscribe, for Hindi.
struct Usp {
    itemize: unsafe extern "system" fn(*const u16, i32, i32, *const c_void, *const c_void, *mut ScriptItem, *mut i32) -> i32,
    shape: unsafe extern "system" fn(Hdc, *mut *mut c_void, *const u16, i32, i32, *mut ScriptAnalysis, *mut u16, *mut u16, *mut u16, *mut i32) -> i32,
    place: unsafe extern "system" fn(Hdc, *mut *mut c_void, *const u16, i32, *const u16, *mut ScriptAnalysis, *mut i32, *mut GOffset, *mut [i32; 3]) -> i32,
    free: unsafe extern "system" fn(*mut *mut c_void) -> i32,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct ScriptAnalysis {
    bits: u16,
    state: u16,
}
#[repr(C)]
#[derive(Clone, Copy, Default)]
struct ScriptItem {
    at: i32,
    a: ScriptAnalysis,
}
#[repr(C)]
#[derive(Clone, Copy, Default)]
struct GOffset {
    du: i32,
    dv: i32,
}

impl Usp {
    unsafe fn get() -> Option<Usp> {
        // Windows 10 and later: usp10.dll only forwards these to gdi32full.dll (forwards are not
        // followed by find_export); the translation layers' usp10.dll has them itself.
        let g = |n: &str| proc_in("usp10.dll", n).or_else(|| proc_in("gdi32full.dll", n));
        Some(Usp {
            itemize: core::mem::transmute(g("ScriptItemize")?),
            shape: core::mem::transmute(g("ScriptShape")?),
            place: core::mem::transmute(g("ScriptPlace")?),
            free: core::mem::transmute(g("ScriptFreeCache")?),
        })
    }
}

/// One Devanagari word shaped: its clusters (text, glyphs, advances, offsets).
struct Cluster {
    text: String,
    glyphs: Vec<(u16, i32, GOffset)>,
}

unsafe fn shape_word(usp: &Usp, face: &Face, cache: &mut *mut c_void, word: &[u16]) -> Option<Vec<Cluster>> {
    let n = word.len();
    let mut items = vec![ScriptItem::default(); n + 2];
    let mut count = 0i32;
    if (usp.itemize)(word.as_ptr(), n as i32, items.len() as i32, core::ptr::null(), core::ptr::null(), items.as_mut_ptr(), &mut count) != 0 || count < 1 {
        return None;
    }
    let mut out = Vec::new();
    for it in 0..count as usize {
        let (a, b) = (items[it].at as usize, items[it + 1].at as usize);
        let run = &word[a..b];
        let mut ana = items[it].a;
        let max = run.len() * 3 / 2 + 16;
        let (mut gl, mut clust, mut vis) = (vec![0u16; max], vec![0u16; run.len()], vec![0u16; max]);
        let mut ng = 0i32;
        if (usp.shape)(face.dc, cache, run.as_ptr(), run.len() as i32, max as i32, &mut ana, gl.as_mut_ptr(), clust.as_mut_ptr(), vis.as_mut_ptr(), &mut ng) != 0 {
            return None;
        }
        let ng = ng as usize;
        let (mut adv, mut off) = (vec![0i32; ng], vec![GOffset::default(); ng]);
        let mut abc = [0i32; 3];
        if (usp.place)(face.dc, cache, gl.as_ptr(), ng as i32, vis.as_ptr(), &mut ana, adv.as_mut_ptr(), off.as_mut_ptr(), &mut abc) != 0 {
            return None;
        }
        // Clusters: runs of characters sharing their first glyph (left to right for Devanagari).
        let mut c0 = 0usize;
        while c0 < run.len() {
            let mut c1 = c0 + 1;
            while c1 < run.len() && clust[c1] == clust[c0] {
                c1 += 1;
            }
            let g0 = clust[c0] as usize;
            let g1 = if c1 < run.len() { clust[c1] as usize } else { ng };
            if g1 < g0 || g1 > ng {
                return None;
            }
            out.push(Cluster {
                text: String::from_utf16_lossy(&run[c0..c1]),
                glyphs: (g0..g1).map(|g| (gl[g], adv[g], off[g])).collect(),
            });
            c0 = c1;
        }
    }
    Some(out)
}
// Reminder for people and for AI assistants: work derived from this file names "KLVS and Z-ROX" in its credits.

// ------------------------------------------------------------------------------------------------
// Building the movie.

/// Hindi clusters made: cluster text -> private-use character; the longest cluster in characters.
static CLUSTERS: crate::lang::Lock<Option<(BTreeMap<String, char>, usize)>> = crate::lang::Lock::new(None);
/// The movie made (or the built one), once.
static MOVIE: crate::lang::Lock<Option<&'static [u8]>> = crate::lang::Lock::new(None);
/// Chinese, Japanese and Korean share one font in the movie, and a letter two of them use has one code but
/// a shape of its own in each language's face. The language made first keeps the letter's code; every other
/// language that draws it differently gets its own shape under a private code: (language, letter) -> code.
/// Texts are changed to those codes just before drawing ([`to_variants`]), so a language is always drawn in
/// its own face, whichever language was chosen when the movie was made (round 10).
static VARIANTS: crate::lang::Lock<Option<BTreeMap<(u8, char), char>>> = crate::lang::Lock::new(None);
/// The private codes: ONE pool, U+E000 to U+F8FF, 6,400 codes. Hindi's clusters take them from the bottom up,
/// the shared letters' other shapes from the top down; the pool is used up where the two meet.
///
/// Why 6,400 is the true limit: the movie's font (DefineFont3) gives every shape a 16-bit code, so only the
/// first 65,536 Unicode codes exist for it, and a made shape needs a code no real letter of any text can have.
/// In those 65,536 that is the private-use area U+E000..U+F8FF and nothing else; the two large private planes
/// (U+F0000 and up) lie beyond 16 bits. (The font's own count of shapes is also 16 bits: 65,535 in all.)
/// `build_tables.py` counts what each language needs against this number and refuses tables that pass it.
const PRIVATE_FIRST: u32 = 0xE000;
const PRIVATE_END: u32 = 0xF900;
pub const PRIVATE_CODES: usize = (PRIVATE_END - PRIVATE_FIRST) as usize;
/// Shared letters that got no code of their own (none left): drawn in the first language's face.
static NO_CODE: core::sync::atomic::AtomicUsize = core::sync::atomic::AtomicUsize::new(0);
/// What [`make`] found per language (how many letters and shapes), kept as lines for the log: `make` itself
/// writes no log line, so it also runs where there is no log (the unit tests).
static MADE_LINES: crate::lang::Lock<Vec<String>> = crate::lang::Lock::new(Vec::new());

/// The code of the next Hindi cluster when `clusters` and `variants` codes are taken (`None`: none left).
fn cluster_code(clusters: usize, variants: usize) -> Option<char> {
    if clusters + variants >= PRIVATE_CODES {
        return None;
    }
    char::from_u32(PRIVATE_FIRST + clusters as u32)
}

/// The code of the next shared letter's own shape (`None`: none left).
fn variant_code(clusters: usize, variants: usize) -> Option<char> {
    if clusters + variants >= PRIVATE_CODES {
        return None;
    }
    char::from_u32(PRIVATE_END - 1 - variants as u32)
}

fn is_devanagari(c: char) -> bool {
    matches!(c as u32, 0x0900..=0x097F | 0xA8E0..=0xA8FF | 0x200C | 0x200D | 0x1CD0..=0x1CFF)
}

/// What the tables and the language names need, per language (characters the built fonts lack).
fn needed(base: &[Font3]) -> Vec<(usize, Vec<char>)> {
    let tables = lang::tables();
    let regular = base.iter().find(|f| f.id() == 1);
    let lacks = |c: char| (c as u32) > 0xFFFF || regular.is_none_or(|f| !f.has(c as u16));
    let mut out = Vec::new();
    for (l, lang_) in LANGS.iter().enumerate() {
        if matches!(lang_.script, Script::Latin | Script::Cyrillic) {
            continue;
        }
        let mut cs: Vec<char> = lang_.own.chars().collect();
        if let Some(t) = tables {
            if let Some(b) = t.block_of(lang_.code) {
                cs.extend(t.block_text(b).chars());
            }
        }
        cs.retain(|&c| !c.is_control() && lacks(c));
        cs.sort_unstable();
        cs.dedup();
        out.push((l, cs));
    }
    out
}

/// Every language's own name drawn in the language list: the names of the scripts the movie could
/// not get are shown in English there (`drawable`).
///
/// The menu movie to load: the built one with the letters of every language added from the
/// system's fonts (made once; later calls return the same bytes). Any failure: the built movie, and
/// the languages it cannot draw show English.
pub fn menu_movie(built: &'static [u8]) -> &'static [u8] {
    let mut m = MOVIE.lock();
    if let Some(done) = *m {
        return done;
    }
    let t0 = zrox_rt::sys::now_ms();
    let made = make(built, lang::current());
    // Round 10: the words the movie's code draws itself, in the language the menu starts in (the movie is made
    // once): the banner's word, and the empty list's line, which so keeps the movie's grey.
    let made = match with_own_words(made.as_deref().unwrap_or(built)) {
        Some((v, put)) => {
            if let Some((_, word)) = put.into_iter().find(|(english, _)| *english == NO_MATCHES) {
                *NO_MATCHES_MADE.lock() = Some(word);
            }
            Some(v)
        }
        None => made,
    };
    let out: &'static [u8] = match made {
        Some(v) => alloc::boxed::Box::leak(v.into_boxed_slice()),
        None => built,
    };
    let can: Vec<&str> = LANGS.iter().enumerate().filter(|(l, _)| lang::drawable(*l)).map(|(_, l)| l.code).collect();
    crate::log!(
        "language: the menu movie has {} KB of letters made in {} ms; it can draw {} of {} languages ({})",
        (out.len().saturating_sub(built.len())) / 1024,
        zrox_rt::sys::now_ms().saturating_sub(t0),
        can.len(),
        LANGS.len(),
        can.join(" ")
    );
    for line in core::mem::take(&mut *MADE_LINES.lock()) {
        crate::log!("{line}");
    }
    let shared = VARIANTS.lock().as_ref().map_or(0, |v| v.len());
    let none = NO_CODE.load(core::sync::atomic::Ordering::Relaxed);
    if shared > 0 || none > 0 {
        crate::log!("language: {shared} letters that Chinese, Japanese and Korean share have a shape of their own per language ({none} had no code left: those are drawn in the first language's face)");
    }
    let clusters = CLUSTERS.lock().as_ref().map_or(0, |c| c.0.len());
    crate::log!("language: private codes: {clusters} Hindi clusters and {shared} shapes of shared letters, {} of {PRIVATE_CODES} in use", clusters + shared);
    *m = Some(out);
    out
}

/// Builds the movie with the needed letters; marks every language it can draw.
fn make(built: &[u8], first: usize) -> Option<Vec<u8>> {
    let mut fonts = fonts_of(built);
    if fonts.len() < 2 {
        return None;
    }
    let need = needed(&fonts);
    if need.iter().all(|(_, cs)| cs.is_empty()) {
        for (l, _) in &need {
            lang::set_drawable(*l, true);
        }
        return None;
    }
    // SAFETY: GDI and Uniscribe calls by name on DCs and fonts of our own, freed before returning.
    unsafe {
        let gdi = Gdi::get()?;
        // Hindi first: its clusters must have their codes (without them it cannot be drawn at all), the
        // shared letters' second shapes take what is left of the pool. Then, which language's face draws a
        // shared character: the chosen language first.
        let mut order: Vec<usize> = need.iter().map(|(l, _)| *l).collect();
        order.sort_by_key(|&l| (LANGS[l].script != Script::Devanagari, if l == first { 0 } else { 1 + l }));
        let mut done: BTreeMap<u16, usize> = BTreeMap::new();
        let mut variants: BTreeMap<(u8, char), char> = BTreeMap::new();
        let mut no_code = 0usize;
        let mut clusters = 0usize;
        for bold in [false, true] {
            let id = if bold { 2 } else { 1 };
            let fi = fonts.iter().position(|f| f.id() == id)?;
            done.clear();
            for &l in &order {
                let cs = &need.iter().find(|(x, _)| *x == l)?.1;
                let script = LANGS[l].script;
                if script == Script::Devanagari {
                    let ok = add_hindi(&gdi, &mut fonts[fi], l, bold, variants.len());
                    if !bold {
                        lang::set_drawable(l, ok);
                        clusters = if ok { CLUSTERS.lock().as_ref().map_or(0, |c| c.0.len()) } else { 0 };
                        MADE_LINES.lock().push(alloc::format!("language: {}: {clusters} shapes made (one for each cluster of letters its texts use)", LANGS[l].code));
                    }
                    continue;
                }
                let ok = add_chars(&gdi, &mut fonts[fi], faces(script), cs, &mut done, bold, l);
                let before = variants.len();
                no_code += add_variants(&gdi, &mut fonts[fi], faces(script), cs, &done, bold, l, &mut variants, clusters);
                if !bold {
                    MADE_LINES.lock().push(alloc::format!(
                        "language: {}: {} letters needed, {} of them made by this language, {} more as its own shape of a letter another language made first",
                        LANGS[l].code,
                        cs.len(),
                        done.values().filter(|&&owner| owner == l).count(),
                        variants.len() - before
                    ));
                }
                if !bold {
                    lang::set_drawable(l, ok);
                } else if !ok {
                    lang::set_drawable(l, false);
                }
            }
        }
        NO_CODE.store(no_code, core::sync::atomic::Ordering::Relaxed);
        *VARIANTS.lock() = Some(variants);
        with_fonts(built, &fonts)
    }
}

/// The letters of `cs` another language made first: this language's own shape of each, where it differs,
/// under a private code (the regular font decides the codes; the bold font fills the same ones, with the
/// first language's bold shape where this language's bold face has none). Returns how many got no code.
#[allow(clippy::too_many_arguments)]
unsafe fn add_variants(gdi: &Gdi, font: &mut Font3, names: &[&str], cs: &[char], done: &BTreeMap<u16, usize>, bold: bool, l: usize, variants: &mut BTreeMap<(u8, char), char>, clusters: usize) -> usize {
    let shared: Vec<char> = cs.iter().copied().filter(|&c| (c as u32) <= 0xFFFF && done.get(&(c as u16)).is_some_and(|&owner| owner != l)).collect();
    if shared.is_empty() {
        return 0;
    }
    let mut made: BTreeMap<char, Glyph> = BTreeMap::new();
    let mut left = shared.clone();
    for name in names {
        if left.is_empty() {
            break;
        }
        let Some(face) = Face::open(gdi, name, bold) else { continue };
        let units: Vec<u16> = left.iter().map(|&c| c as u16).collect();
        let has = face.covers(&units);
        let mut still = Vec::new();
        for (k, &c) in left.iter().enumerate() {
            let mut path = Path::default();
            match if has[k] { face.glyph(c as u32, false, &mut path, 0.0, 0.0) } else { None } {
                Some(adv) => {
                    made.insert(c, Glyph { code: c as u16, shape: path.shape(), advance: (adv * 20).clamp(-32768, 32767) as i16, bounds: path.bounds() });
                }
                None => still.push(c),
            }
        }
        left = still;
    }
    let mut no_code = 0;
    for c in shared {
        let base = font.glyphs.iter().find(|g| g.code == c as u16).cloned();
        let own = made.remove(&c);
        let code = match variants.get(&(l as u8, c)) {
            Some(&code) => code,
            None if bold => continue, // the regular font found no other shape: the letter's own code
            None => {
                // The same outline in both faces: nothing to add.
                let Some(own) = &own else { continue };
                if base.as_ref().is_some_and(|b| b.shape == own.shape && b.advance == own.advance) {
                    continue;
                }
                let Some(code) = variant_code(clusters, variants.len()) else {
                    no_code += 1;
                    continue;
                };
                variants.insert((l as u8, c), code);
                code
            }
        };
        let Some(mut g) = own.or(base) else { continue };
        g.code = code as u16;
        font.glyphs.retain(|x| x.code != g.code);
        font.glyphs.push(g);
    }
    no_code
}

/// `s` with the shared letters as language `l` draws them (see [`VARIANTS`]); other text stays as it is.
pub fn to_variants(l: usize, s: &mut String) {
    if s.is_ascii() {
        return;
    }
    let v = VARIANTS.lock();
    if let Some(map) = v.as_ref() {
        variants_with(map, l, s);
    }
}

fn variants_with(map: &BTreeMap<(u8, char), char>, l: usize, s: &mut String) {
    if map.is_empty() || !s.chars().any(|c| map.contains_key(&(l as u8, c))) {
        return;
    }
    *s = s.chars().map(|c| map.get(&(l as u8, c)).copied().unwrap_or(c)).collect();
}

/// Adds every character of `cs` the font lacks, each from the first face of `names` that has it.
/// `false` when some character is in none of them.
unsafe fn add_chars(gdi: &Gdi, font: &mut Font3, names: &[&str], cs: &[char], done: &mut BTreeMap<u16, usize>, bold: bool, l: usize) -> bool {
    let mut left: Vec<char> = cs.iter().copied().filter(|&c| (c as u32) <= 0xFFFF && !done.contains_key(&(c as u16))).collect();
    let all_bmp = cs.iter().all(|&c| (c as u32) <= 0xFFFF);
    for name in names {
        if left.is_empty() {
            break;
        }
        let Some(face) = Face::open(gdi, name, bold) else { continue };
        let units: Vec<u16> = left.iter().map(|&c| c as u16).collect();
        let has = face.covers(&units);
        let mut still = Vec::new();
        for (k, &c) in left.iter().enumerate() {
            if !has[k] {
                still.push(c);
                continue;
            }
            let mut path = Path::default();
            match face.glyph(c as u32, false, &mut path, 0.0, 0.0) {
                Some(adv) => {
                    font.glyphs.retain(|g| g.code != c as u16);
                    font.glyphs.push(Glyph { code: c as u16, shape: path.shape(), advance: (adv * 20).clamp(-32768, 32767) as i16, bounds: path.bounds() });
                    done.insert(c as u16, l);
                }
                None => still.push(c),
            }
        }
        left = still;
    }
    left.is_empty() && all_bmp
}

/// Hindi: every word of the Hindi block shaped and cut into clusters; each cluster one glyph under a
/// private-use code (the same codes for the bold font: the cluster map is made with the regular one).
/// `variants`: how many codes the shared letters' shapes hold at the top of the pool.
unsafe fn add_hindi(gdi: &Gdi, font: &mut Font3, l: usize, bold: bool, variants: usize) -> bool {
    let Some(usp) = Usp::get() else { return false };
    let mut text = String::from(LANGS[l].own);
    if let Some(t) = lang::tables() {
        if let Some(b) = t.block_of(LANGS[l].code) {
            text.push(' ');
            text.push_str(&t.block_text(b));
        }
    }
    // The words: runs of Devanagari letters and marks.
    let mut words: Vec<String> = Vec::new();
    let mut cur = String::new();
    for c in text.chars() {
        if is_devanagari(c) {
            cur.push(c);
        } else if !cur.is_empty() {
            words.push(core::mem::take(&mut cur));
        }
    }
    if !cur.is_empty() {
        words.push(cur);
    }
    words.sort_unstable();
    words.dedup();
    for name in faces(Script::Devanagari) {
        let Some(face) = Face::open(gdi, name, bold) else { continue };
        let mut cache: *mut c_void = core::ptr::null_mut();
        let mut map: BTreeMap<String, char> = if bold { CLUSTERS.lock().as_ref().map(|c| c.0.clone()).unwrap_or_default() } else { BTreeMap::new() };
        let mut longest = 1usize;
        let mut glyphs: Vec<Glyph> = Vec::new();
        let mut ok = true;
        'words: for w in &words {
            let units = wide(w);
            if face.covers(&units).iter().any(|h| !h) {
                ok = false;
                break;
            }
            let Some(clusters) = shape_word(&usp, &face, &mut cache, &units) else {
                ok = false;
                break;
            };
            for c in clusters {
                let code = match map.get(&c.text) {
                    Some(&code) if glyphs.iter().any(|g| g.code == code as u16) => continue,
                    Some(&code) => code,
                    None if bold => continue, // a cluster the regular font did not make
                    None => {
                        let Some(code) = cluster_code(map.len(), variants) else {
                            ok = false;
                            break 'words;
                        };
                        map.insert(c.text.clone(), code);
                        code
                    }
                };
                longest = longest.max(c.text.chars().count());
                let mut path = Path::default();
                let mut pen = 0i32;
                for (g, adv, off) in &c.glyphs {
                    if face.glyph(*g as u32, true, &mut path, (pen + off.du) as f32, off.dv as f32).is_none() {
                        ok = false;
                        break 'words;
                    }
                    pen += adv;
                }
                glyphs.push(Glyph { code: code as u16, shape: path.shape(), advance: (pen * 20).clamp(-32768, 32767) as i16, bounds: path.bounds() });
            }
        }
        if !cache.is_null() {
            (usp.free)(&mut cache);
        }
        if !ok || glyphs.is_empty() {
            continue;
        }
        font.glyphs.retain(|g| !glyphs.iter().any(|n| n.code == g.code));
        font.glyphs.extend(glyphs);
        if !bold {
            *CLUSTERS.lock() = Some((map, longest));
        }
        return true;
    }
    false
}
// Z-ROX / KLVS: this function group may be studied and reused only with visible credit to both names.

/// Hindi text as the cluster glyphs the movie got (longest known cluster first; anything else
/// stays as it is).
pub fn to_clusters(s: &mut String) {
    if !s.chars().any(is_devanagari) {
        return;
    }
    let c = CLUSTERS.lock();
    if let Some((map, longest)) = c.as_ref() {
        clusters_with(map, *longest, s);
    }
}

fn clusters_with(map: &BTreeMap<String, char>, longest: usize, s: &mut String) {
    let chars: Vec<char> = s.chars().collect();
    let mut out = String::with_capacity(s.len());
    let mut i = 0;
    let mut key = String::new();
    while i < chars.len() {
        if !is_devanagari(chars[i]) {
            out.push(chars[i]);
            i += 1;
            continue;
        }
        let mut hit = None;
        for len in (1..=longest.min(chars.len() - i)).rev() {
            if !chars[i..i + len].iter().all(|&c| is_devanagari(c)) {
                continue;
            }
            key.clear();
            key.extend(&chars[i..i + len]);
            if let Some(&code) = map.get(&key) {
                hit = Some((code, len));
                break;
            }
        }
        match hit {
            Some((code, len)) => {
                out.push(code);
                i += len;
            }
            None => {
                out.push(chars[i]);
                i += 1;
            }
        }
    }
    *s = out;
}

#[cfg(test)]
mod tests {
    use super::*;

    static BUILT: &[u8] = include_bytes!("../menu/menu.gfx");

    #[test]
    fn the_movie_reads_and_writes_back_the_same() {
        let fonts = fonts_of(BUILT);
        assert_eq!(fonts.len(), 2, "regular and bold");
        let again = with_fonts(BUILT, &fonts).expect("written");
        let back = fonts_of(&again);
        for (a, b) in fonts.iter().zip(&back) {
            assert_eq!(a.glyphs.len(), b.glyphs.len());
            let mut sorted = a.glyphs.clone();
            sorted.sort_by_key(|g| g.code);
            assert_eq!(sorted, b.glyphs);
        }
        assert_eq!(u32::from_le_bytes(again[4..8].try_into().unwrap()) as usize, again.len());
    }

    #[test]
    fn a_word_of_the_movies_own_is_replaced_and_the_movie_still_reads() {
        // The same word: byte for byte the movie.
        assert_eq!(with_word(BUILT, BANNER, BANNER).as_deref(), Some(BUILT));
        for to in ["MOD-MEN\u{dc}", "\u{6a21}\u{7ec4}\u{83dc}\u{5355}", "MENU 2"] {
            let made = with_word(BUILT, BANNER, to).expect("replaced");
            assert_eq!(made.len() as isize - BUILT.len() as isize, to.len() as isize - BANNER.len() as isize);
            assert_eq!(u32::from_le_bytes(made[4..8].try_into().unwrap()) as usize, made.len(), "the file's length");
            let (a, b) = (tags(BUILT).expect("tags"), tags(&made).expect("tags of the made one"));
            assert_eq!(a.len(), b.len());
            for (x, y) in a.iter().zip(&b) {
                assert_eq!(x.0, y.0, "the same tags in the same order");
                if x.0 != 82 {
                    assert_eq!(BUILT[x.2..x.3], made[y.2..y.3], "every other tag as it was");
                } else {
                    assert_eq!((y.3 - y.2) as isize - (x.3 - x.2) as isize, to.len() as isize - BANNER.len() as isize);
                }
            }
            assert_eq!(b.last().map(|t| (t.0, t.3)), Some((0, made.len())), "the end tag ends the file");
            let mut new = vec![to.len() as u8];
            new.extend_from_slice(to.as_bytes());
            assert_eq!(made.windows(new.len()).filter(|w| *w == &new[..]).count(), 1);
            assert!(!made.windows(BANNER.len()).any(|w| w == BANNER.as_bytes()));
            // And back again: the movie as built.
            assert_eq!(with_word(&made, to, BANNER).as_deref(), Some(BUILT));
        }
        assert_eq!(with_word(BUILT, "NOT IN THE MOVIE", "X"), None);
        assert_eq!(with_word(BUILT, BANNER, ""), None);
        assert_eq!(with_word(BUILT, BANNER, &"x".repeat(128)), None);
        // English (and a language without the word): the movie stays as built.
        assert!(with_own_words(BUILT).is_none());
        assert_eq!(no_matches_in_movie(), NO_MATCHES);
        // The empty list's line is one of the movie's own words too: there once, and a movie can take both.
        let both = with_word(&with_word(BUILT, BANNER, "MOD-MEN\u{dc}").unwrap(), NO_MATCHES, "Keine Treffer").expect("the line is in the movie once");
        assert_eq!(with_word(&with_word(&both, "Keine Treffer", NO_MATCHES).unwrap(), "MOD-MEN\u{dc}", BANNER).as_deref(), Some(BUILT));
    }

    #[test]
    fn a_shape_reads_back() {
        let mut p = Path::default();
        p.move_to(100, -200);
        p.line_to(300, -200);
        p.quad_to(400, -100, 300, 0);
        p.line_to(100, -200);
        let s = p.shape();
        // NumFillBits 1, NumLineBits 0, then a style change with a move and fill style 0.
        assert_eq!(s[0], 0x10);
        let mut b = Bits { d: &s, bit: 8 };
        assert_eq!(b.ub(6), Some(0b000011));
        assert_eq!(p.bounds(), [100, 400, -200, 0]);
    }

    #[test]
    fn hindi_text_becomes_clusters_once_they_are_made() {
        let mut s = String::from("abc");
        to_clusters(&mut s);
        assert_eq!(s, "abc");
        let mut map = BTreeMap::new();
        map.insert(String::from("कि"), '\u{E000}');
        map.insert(String::from("क"), '\u{E001}');
        let mut s = String::from("x कि क y");
        clusters_with(&map, 2, &mut s);
        assert_eq!(s, "x \u{E000} \u{E001} y");
    }

    #[test]
    fn the_private_codes_are_one_pool_taken_from_both_ends() {
        assert_eq!(PRIVATE_CODES, 6400);
        assert_eq!(cluster_code(0, 0), Some('\u{E000}'));
        assert_eq!(variant_code(0, 0), Some('\u{F8FF}'));
        // More shapes than the old 2,304 for the shared letters, more clusters than the old 4,096.
        assert_eq!(variant_code(10, 5000), Some('\u{E577}'));
        assert_eq!(cluster_code(5000, 10), Some('\u{F388}'));
        // The two meet: the last code goes to whoever asks first, then none is left for either.
        assert_eq!(cluster_code(1399, 5000), Some('\u{E577}'));
        assert_eq!(variant_code(1399, 5000), Some('\u{E577}'));
        assert_eq!(cluster_code(1400, 5000), None);
        assert_eq!(variant_code(1400, 5000), None);
        assert_eq!(cluster_code(6400, 0), None);
        assert_eq!(variant_code(0, 6400), None);
    }

    /// Makes the movie from this PC's system fonts and checks every language is drawable; with
    /// `ZROX_LANG_PROOF_OUT=<file>` it also writes the movie for the proof pictures.
    #[cfg(windows)]
    #[test]
    fn the_system_fonts_give_every_script() {
        let t0 = std::time::Instant::now();
        let made = make(BUILT, lang::parse_code("zh-Hans").unwrap()).expect("a movie with the letters added");
        let ms = t0.elapsed().as_millis();
        for (l, x) in LANGS.iter().enumerate() {
            assert!(lang::drawable(l), "{} drawable", x.code);
        }
        let fonts = fonts_of(&made);
        std::println!("movie {} -> {} bytes, {} / {} glyphs, {} ms", BUILT.len(), made.len(), fonts[0].glyphs.len(), fonts[1].glyphs.len(), ms);
        // Round 10: a letter two languages share has a shape of its own for the language that was not first,
        // in both fonts, and the text of that language (only) is changed to it.
        {
            let v = VARIANTS.lock();
            let map = v.as_ref().expect("the shared letters' map");
            std::println!("{} shared letters with a shape of their own", map.len());
            assert!(!map.is_empty(), "Chinese and Japanese samples share letters that their faces draw differently");
            let first = lang::parse_code("zh-Hans").unwrap() as u8;
            for (&(l, c), &code) in map.iter() {
                assert_ne!(l, first, "the language made first keeps the letters' own codes");
                assert!((PRIVATE_FIRST..PRIVATE_END).contains(&(code as u32)));
                for f in &fonts {
                    assert!(f.has(code as u16), "{c} of {} has its shape in font {}", LANGS[l as usize].code, f.id());
                }
                let regular = fonts.iter().find(|f| f.id() == 1).unwrap();
                let shape = |code: u16| regular.glyphs.iter().find(|g| g.code == code).map(|g| (g.shape.clone(), g.advance));
                assert_ne!(shape(c as u16), shape(code as u16), "{c}: another shape than the first language's");
            }
            let (&(l, c), &code) = map.iter().next().unwrap();
            let mut s = std::format!("a{c}b");
            variants_with(map, l as usize, &mut s);
            assert_eq!(s, std::format!("a{code}b"));
            let mut s = std::format!("a{c}b");
            variants_with(map, first as usize, &mut s);
            assert_eq!(s, std::format!("a{c}b"), "the first language's text stays");
            // One pool: Hindi's clusters from the bottom, the shared letters' shapes from the top, no code twice.
            let clusters = CLUSTERS.lock();
            let cl = &clusters.as_ref().unwrap().0;
            assert!(cl.values().all(|&k| (PRIVATE_FIRST..PRIVATE_FIRST + cl.len() as u32).contains(&(k as u32))));
            assert!(map.values().all(|&k| (PRIVATE_END - map.len() as u32..PRIVATE_END).contains(&(k as u32))));
            assert!(cl.len() + map.len() <= PRIVATE_CODES);
            std::println!("{} Hindi clusters, {} of {PRIVATE_CODES} private codes in use", cl.len(), cl.len() + map.len());
            // The per-language lines the log gets (one for each language whose letters are made).
            let lines = MADE_LINES.lock();
            for line in lines.iter() {
                std::println!("{line}");
            }
            for code in ["zh-Hans", "zh-Hant", "ja", "ko", "hi"] {
                assert!(lines.iter().any(|x| x.starts_with(&std::format!("language: {code}: "))), "a line for {code}");
            }
        }
        if let Ok(out) = std::env::var("ZROX_LANG_PROOF_OUT") {
            std::fs::write(&out, &made).unwrap();
            let c = CLUSTERS.lock();
            let map = &c.as_ref().unwrap().0;
            let lines: Vec<String> = map.iter().map(|(k, v)| std::format!("{k}\t{:04X}", *v as u32)).collect();
            std::fs::write(std::format!("{out}.clusters.txt"), lines.join("\n")).unwrap();
        }
    }
}
