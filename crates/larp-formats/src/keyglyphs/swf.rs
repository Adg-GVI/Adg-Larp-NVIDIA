//! The bits of the SWF format the key caps need: bit fields, shape
//! records, matrices, tags.

use super::Error;

#[derive(Default)]
pub(super) struct BitWriter {
    pub bytes: Vec<u8>,
    bit: u32,
}

impl BitWriter {
    pub fn ub(&mut self, n: u32, v: u32) {
        for i in (0..n).rev() {
            if self.bit == 0 {
                self.bytes.push(0);
            }
            if v >> i & 1 != 0 {
                *self.bytes.last_mut().expect("byte") |= 0x80 >> self.bit;
            }
            self.bit = (self.bit + 1) % 8;
        }
    }

    pub fn sb(&mut self, n: u32, v: i32) {
        self.ub(
            n,
            (v as u32) & if n >= 32 { u32::MAX } else { (1 << n) - 1 },
        );
    }

    pub fn align(&mut self) {
        self.bit = 0;
    }

    pub fn u8(&mut self, v: u8) {
        self.align();
        self.bytes.push(v);
    }

    pub fn u16(&mut self, v: u16) {
        self.align();
        self.bytes.extend_from_slice(&v.to_le_bytes());
    }
}

/// Bits a signed field needs for `v`.
pub(super) fn sbits(v: i32) -> u32 {
    let magnitude = if v < 0 { !v } else { v } as u32;
    33 - magnitude.leading_zeros()
}

pub(super) fn sbits_all(vs: &[i32]) -> u32 {
    vs.iter().map(|&v| sbits(v)).max().unwrap_or(1).max(1)
}

pub(super) fn rect(w: &mut BitWriter, x0: i32, x1: i32, y0: i32, y1: i32) {
    w.align();
    let n = sbits_all(&[x0, x1, y0, y1]);
    w.ub(5, n);
    for v in [x0, x1, y0, y1] {
        w.sb(n, v);
    }
    w.align();
}

/// A MATRIX record: a scale (16.16, the same both ways; none when 1) and
/// a translation.
pub(super) fn matrix(scale: i32, tx: i32, ty: i32) -> Vec<u8> {
    let mut w = BitWriter::default();
    if scale == 1 << 16 {
        w.ub(1, 0);
    } else {
        w.ub(1, 1);
        let n = sbits_all(&[scale]);
        w.ub(5, n);
        w.sb(n, scale);
        w.sb(n, scale);
    }
    w.ub(1, 0);
    if tx == 0 && ty == 0 {
        w.ub(5, 0);
    } else {
        let n = sbits_all(&[tx, ty]);
        w.ub(5, n);
        w.sb(n, tx);
        w.sb(n, ty);
    }
    w.bytes
}

/// Shape records of one shape, in twips; fills by 1-based index.
pub(super) struct Path {
    w: BitWriter,
    fill_bits: u32,
    x: i32,
    y: i32,
    /// Bounds of every point (anchors and controls).
    pub bounds: (i32, i32, i32, i32),
}

impl Path {
    pub fn new(fills: usize) -> Path {
        let fill_bits = (usize::BITS - fills.leading_zeros()).max(1);
        Path {
            w: BitWriter::default(),
            fill_bits,
            x: 0,
            y: 0,
            bounds: (i32::MAX, i32::MIN, i32::MAX, i32::MIN),
        }
    }

    fn see(&mut self, x: i32, y: i32) {
        let b = &mut self.bounds;
        *b = (b.0.min(x), b.1.max(x), b.2.min(y), b.3.max(y));
    }

    /// A new contour from (x, y): `fill0` on the right going along (y
    /// down: inside a clockwise contour), `fill1` on the left.
    pub fn move_to(&mut self, x: i32, y: i32, fill0: u32, fill1: u32) {
        self.w.ub(6, 0b000111);
        let n = sbits_all(&[x, y]);
        self.w.ub(5, n);
        self.w.sb(n, x);
        self.w.sb(n, y);
        self.w.ub(self.fill_bits, fill0);
        self.w.ub(self.fill_bits, fill1);
        self.x = x;
        self.y = y;
        self.see(x, y);
    }

    pub fn line_to(&mut self, x: i32, y: i32) {
        let (dx, dy) = (x - self.x, y - self.y);
        if dx == 0 && dy == 0 {
            return;
        }
        let n = sbits_all(&[dx, dy]).max(2);
        self.w.ub(2, 0b11);
        self.w.ub(4, n - 2);
        if dx == 0 || dy == 0 {
            self.w.ub(1, 0);
            self.w.ub(1, u32::from(dx == 0));
            self.w.sb(n, if dx == 0 { dy } else { dx });
        } else {
            self.w.ub(1, 1);
            self.w.sb(n, dx);
            self.w.sb(n, dy);
        }
        self.x = x;
        self.y = y;
        self.see(x, y);
    }

    pub fn curve_to(&mut self, cx: i32, cy: i32, x: i32, y: i32) {
        let d = [cx - self.x, cy - self.y, x - cx, y - cy];
        if d == [0; 4] {
            return;
        }
        let n = sbits_all(&d).max(2);
        self.w.ub(2, 0b10);
        self.w.ub(4, n - 2);
        for v in d {
            self.w.sb(n, v);
        }
        self.x = x;
        self.y = y;
        self.see(cx, cy);
        self.see(x, y);
    }

    /// A closed polygon (clockwise on screen for `fill0` inside).
    pub fn polygon(&mut self, points: &[(i32, i32)], fill0: u32, fill1: u32) {
        let Some(&(x, y)) = points.first() else {
            return;
        };
        self.move_to(x, y, fill0, fill1);
        for &(x, y) in points.iter().skip(1).chain(std::iter::once(&(x, y))) {
            self.line_to(x, y);
        }
    }

    /// A rounded rectangle, clockwise on screen, corner radii `top` and
    /// `bottom` (each at most half the width and height).
    pub fn rounded(
        &mut self,
        (x0, y0, x1, y1): (i32, i32, i32, i32),
        (top, bottom): (i32, i32),
        fill0: u32,
        fill1: u32,
    ) {
        let half = ((x1 - x0) / 2).min((y1 - y0) / 2);
        let (t, b) = (top.clamp(0, half), bottom.clamp(0, half));
        self.move_to(x0 + t, y0, fill0, fill1);
        self.line_to(x1 - t, y0);
        self.curve_to(x1, y0, x1, y0 + t);
        self.line_to(x1, y1 - b);
        self.curve_to(x1, y1, x1 - b, y1);
        self.line_to(x0 + b, y1);
        self.curve_to(x0, y1, x0, y1 - b);
        self.line_to(x0, y0 + t);
        self.curve_to(x0, y0, x0 + t, y0);
    }

    /// A circle of eight quadratic arcs, clockwise on screen.
    pub fn circle(&mut self, (cx, cy): (i32, i32), r: i32, fill0: u32, fill1: u32) {
        let rf = f64::from(r);
        let at = |a: f64, k: f64| {
            (
                cx + (rf * k * a.cos()).round() as i32,
                cy + (rf * k * a.sin()).round() as i32,
            )
        };
        let step = std::f64::consts::FRAC_PI_4;
        let ctrl = 1.0 / (step / 2.0).cos();
        let (x, y) = at(0.0, 1.0);
        self.move_to(x, y, fill0, fill1);
        for i in 0..8 {
            let a = f64::from(i) * step;
            let (qx, qy) = at(a + step / 2.0, ctrl);
            let (x, y) = if i == 7 {
                at(0.0, 1.0)
            } else {
                at(a + step, 1.0)
            };
            self.curve_to(qx, qy, x, y);
        }
    }

    pub fn end(mut self) -> (Vec<u8>, u32, (i32, i32, i32, i32)) {
        self.w.ub(6, 0);
        self.w.align();
        (self.w.bytes, self.fill_bits, self.bounds)
    }
}

/// A DefineShape3 body: id, bounds, solid fills, no lines, the records.
pub(super) fn shape_body(id: u16, colours: &[[u8; 4]], path: Path) -> Vec<u8> {
    let (records, fill_bits, b) = path.end();
    let mut w = BitWriter::default();
    w.u16(id);
    rect(&mut w, b.0, b.1, b.2, b.3);
    w.u8(colours.len() as u8);
    for c in colours {
        w.u8(0);
        w.bytes.extend_from_slice(c);
    }
    w.u8(0);
    w.align();
    w.ub(4, fill_bits);
    w.ub(4, 0);
    w.align();
    w.bytes.extend(records);
    w.bytes
}

pub(super) struct BitReader<'a> {
    pub bytes: &'a [u8],
    pub bit: usize,
}

impl BitReader<'_> {
    pub fn ub(&mut self, n: u32) -> Option<u32> {
        let mut v = 0;
        for _ in 0..n {
            let byte = *self.bytes.get(self.bit / 8)?;
            v = v << 1 | u32::from(byte >> (7 - self.bit % 8) & 1);
            self.bit += 1;
        }
        Some(v)
    }

    pub fn sb(&mut self, n: u32) -> Option<i32> {
        if n == 0 {
            return Some(0);
        }
        let v = self.ub(n)?;
        Some(if n < 32 && v >> (n - 1) & 1 != 0 {
            (v as i32) - (1 << n)
        } else {
            v as i32
        })
    }
}

pub(super) struct Tag {
    pub code: u16,
    /// The tag's first byte (its header), its body, and its end.
    pub start: usize,
    pub body: usize,
    pub end: usize,
}

pub(super) fn read_tags(bytes: &[u8], mut pos: usize, end: usize) -> Result<Vec<Tag>, Error> {
    let mut tags = Vec::new();
    while pos + 2 <= end {
        let start = pos;
        let head = u16::from_le_bytes([bytes[pos], bytes[pos + 1]]);
        pos += 2;
        let mut len = usize::from(head & 0x3F);
        if len == 0x3F {
            let b = bytes
                .get(pos..pos + 4)
                .ok_or(Error::Malformed("tag length"))?;
            len = u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as usize;
            pos += 4;
        }
        let tag_end = pos
            .checked_add(len)
            .filter(|&e| e <= end)
            .ok_or(Error::Malformed("tag past the end"))?;
        tags.push(Tag {
            code: head >> 6,
            start,
            body: pos,
            end: tag_end,
        });
        pos = tag_end;
        if head >> 6 == 0 {
            return Ok(tags);
        }
    }
    Err(Error::Malformed("no end tag"))
}

pub(super) fn put_tag(out: &mut Vec<u8>, code: u16, body: &[u8]) {
    if body.len() < 0x3F {
        out.extend_from_slice(&(code << 6 | body.len() as u16).to_le_bytes());
    } else {
        out.extend_from_slice(&(code << 6 | 0x3F).to_le_bytes());
        out.extend_from_slice(&(body.len() as u32).to_le_bytes());
    }
    out.extend_from_slice(body);
}

pub(super) fn u16_at(bytes: &[u8], at: usize) -> Result<u16, Error> {
    bytes
        .get(at..at + 2)
        .map(|b| u16::from_le_bytes([b[0], b[1]]))
        .ok_or(Error::Malformed("short field"))
}

/// The header's length: signature, version, length, frame rectangle,
/// frame rate and count.
pub(super) fn header_len(bytes: &[u8]) -> Result<usize, Error> {
    let bits = u32::from(*bytes.get(8).ok_or(Error::Malformed("header"))? >> 3);
    Ok(8 + (5 + 4 * bits as usize).div_ceil(8) + 4)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn signed_bits() {
        assert_eq!(sbits(0), 1);
        assert_eq!(sbits(1), 2);
        assert_eq!(sbits(-1), 1);
        assert_eq!(sbits(-2), 2);
        assert_eq!(sbits(1280), 12);
        assert_eq!(sbits(-1280), 12);
        assert_eq!(sbits(327_680), 20);
    }

    #[test]
    fn matrices_read_back() {
        for (scale, tx, ty) in [(1 << 16, 0, 0), (1 << 16, 640, -20), (40_000, 12, 1300)] {
            let m = matrix(scale, tx, ty);
            let mut r = BitReader { bytes: &m, bit: 0 };
            let s = if r.ub(1).unwrap() == 1 {
                let n = r.ub(5).unwrap();
                let a = r.sb(n).unwrap();
                assert_eq!(r.sb(n).unwrap(), a);
                a
            } else {
                1 << 16
            };
            assert_eq!(r.ub(1).unwrap(), 0);
            let n = r.ub(5).unwrap();
            assert_eq!((s, r.sb(n).unwrap(), r.sb(n).unwrap()), (scale, tx, ty));
        }
    }
}
