//! A cap as a picture: the shapes [`super::art`] makes for the title's
//! movie, read back and drawn, so a picture is the cap the game shows
//! (for a launcher's key bindings, say). Two forms: pixels (RGBA, edges
//! smoothed) and SVG (the same outlines, any size).
//!
//! Only what [`super::swf`] writes is read: solid fills, no lines, one
//! fill pair per contour.

use super::art::Placement;
use super::swf::BitReader;

/// One piece of an outline, in twips.
#[derive(Clone, Copy, Debug)]
enum Seg {
    Line(f64, f64),
    Quad(f64, f64, f64, f64),
}

/// A closed outline: its fills (1-based, 0 none) on the right and on the
/// left going along, where it starts, its pieces.
#[derive(Clone, Debug)]
struct Contour {
    fill0: u32,
    fill1: u32,
    start: (f64, f64),
    segs: Vec<Seg>,
}

struct Shape {
    id: u16,
    colours: Vec<[u8; 4]>,
    contours: Vec<Contour>,
}

fn read_shape(body: &[u8]) -> Option<Shape> {
    let id = u16::from_le_bytes([*body.first()?, *body.get(1)?]);
    let mut r = BitReader {
        bytes: &body[2..],
        bit: 0,
    };
    let n = r.ub(5)?;
    for _ in 0..4 {
        r.sb(n)?;
    }
    r.bit = r.bit.next_multiple_of(8);
    let byte = |r: &mut BitReader| r.ub(8);
    let fills = byte(&mut r)?;
    let mut colours = Vec::new();
    for _ in 0..fills {
        if byte(&mut r)? != 0 {
            return None;
        }
        let c = [byte(&mut r)?, byte(&mut r)?, byte(&mut r)?, byte(&mut r)?];
        colours.push(c.map(|v| v as u8));
    }
    if byte(&mut r)? != 0 {
        return None;
    }
    let fill_bits = r.ub(4)?;
    let line_bits = r.ub(4)?;
    let mut contours: Vec<Contour> = Vec::new();
    let (mut x, mut y) = (0i32, 0i32);
    let (mut f0, mut f1) = (0, 0);
    loop {
        if r.ub(1)? == 0 {
            let flags = r.ub(5)?;
            if flags == 0 {
                break;
            }
            if flags & 0b10000 != 0 {
                return None;
            }
            if flags & 1 != 0 {
                let n = r.ub(5)?;
                x = r.sb(n)?;
                y = r.sb(n)?;
            }
            if flags & 0b10 != 0 {
                f0 = r.ub(fill_bits)?;
            }
            if flags & 0b100 != 0 {
                f1 = r.ub(fill_bits)?;
            }
            if flags & 0b1000 != 0 {
                r.ub(line_bits)?;
            }
            contours.push(Contour {
                fill0: f0,
                fill1: f1,
                start: (f64::from(x), f64::from(y)),
                segs: Vec::new(),
            });
        } else {
            let straight = r.ub(1)? == 1;
            let n = r.ub(4)? + 2;
            let seg = if straight {
                let (dx, dy) = if r.ub(1)? == 1 {
                    (r.sb(n)?, r.sb(n)?)
                } else if r.ub(1)? == 1 {
                    (0, r.sb(n)?)
                } else {
                    (r.sb(n)?, 0)
                };
                x += dx;
                y += dy;
                Seg::Line(f64::from(x), f64::from(y))
            } else {
                let (cx, cy) = (x + r.sb(n)?, y + r.sb(n)?);
                x = cx + r.sb(n)?;
                y = cy + r.sb(n)?;
                Seg::Quad(f64::from(cx), f64::from(cy), f64::from(x), f64::from(y))
            };
            contours.last_mut()?.segs.push(seg);
        }
    }
    Some(Shape {
        id,
        colours,
        contours,
    })
}

/// A MATRIX record as [`super::swf::matrix`] writes it: scale, tx, ty.
fn read_matrix(bytes: &[u8]) -> Option<(f64, f64, f64)> {
    let mut r = BitReader { bytes, bit: 0 };
    let scale = if r.ub(1)? == 1 {
        let n = r.ub(5)?;
        let s = r.sb(n)?;
        r.sb(n)?;
        f64::from(s) / 65536.0
    } else {
        1.0
    };
    if r.ub(1)? == 1 {
        return None;
    }
    let n = r.ub(5)?;
    Some((scale, f64::from(r.sb(n)?), f64::from(r.sb(n)?)))
}

/// A drawing: shapes placed, each a list of (colour, outlines in twips,
/// already placed). An outline's direction makes its winding (the left
/// fill's outlines are turned round).
pub(super) struct Drawing {
    layers: Vec<Vec<([u8; 4], Vec<Contour>)>>,
}

impl Drawing {
    pub(super) fn new(shapes: &[Vec<u8>], placements: &[Placement]) -> Option<Drawing> {
        let shapes: Vec<Shape> = shapes.iter().map(|b| read_shape(b)).collect::<Option<_>>()?;
        let mut layers = Vec::new();
        for (id, m) in placements {
            let shape = shapes.iter().find(|s| s.id == *id)?;
            let (s, tx, ty) = read_matrix(m)?;
            let at = |x: f64, y: f64| (x * s + tx, y * s + ty);
            let mut fills = Vec::new();
            for (i, &colour) in shape.colours.iter().enumerate() {
                let f = i as u32 + 1;
                let mut outlines = Vec::new();
                for c in &shape.contours {
                    if c.fill0 != f && c.fill1 != f || c.fill0 == c.fill1 {
                        continue;
                    }
                    let placed = place(c, &at);
                    outlines.push(if c.fill0 == f { placed } else { reverse(&placed) });
                }
                fills.push((colour, outlines));
            }
            layers.push(fills);
        }
        Some(Drawing { layers })
    }

    /// Bounds of everything drawn, in twips: x0, y0, x1, y1.
    pub(super) fn bounds(&self) -> (f64, f64, f64, f64) {
        let mut b = (f64::MAX, f64::MAX, f64::MIN, f64::MIN);
        let mut see = |(x, y): (f64, f64)| b = (b.0.min(x), b.1.min(y), b.2.max(x), b.3.max(y));
        for (_, outlines) in self.layers.iter().flatten() {
            for c in outlines {
                see(c.start);
                for s in &c.segs {
                    match *s {
                        Seg::Line(x, y) => see((x, y)),
                        Seg::Quad(cx, cy, x, y) => {
                            see((cx, cy));
                            see((x, y));
                        }
                    }
                }
            }
        }
        b
    }

    /// Pixels (RGBA, straight alpha) of the twips box `(x0, y0)` and
    /// `w` by `h` pixels, `scale` pixels a twip.
    pub(super) fn pixels(&self, (x0, y0): (f64, f64), w: u32, h: u32, scale: f64) -> Vec<u8> {
        const SUB: usize = 5;
        let (w, h) = (w as usize, h as usize);
        // Premultiplied, 0..1.
        let mut canvas = vec![[0f32; 4]; w * h];
        for layer in &self.layers {
            let mut shape = vec![[0f32; 4]; w * h];
            for (colour, outlines) in layer {
                let edges = flatten(outlines, |(x, y)| ((x - x0) * scale, (y - y0) * scale));
                let cover = coverage(&edges, w, h, SUB);
                let a = f32::from(colour[3]) / 255.0;
                let c = colour.map(|v| f32::from(v) / 255.0);
                for (px, &k) in shape.iter_mut().zip(&cover) {
                    if k > 0.0 {
                        let k = k * a;
                        px[0] += c[0] * k;
                        px[1] += c[1] * k;
                        px[2] += c[2] * k;
                        px[3] += k;
                    }
                }
            }
            for (dst, src) in canvas.iter_mut().zip(&shape) {
                let a = src[3].min(1.0);
                if a > 0.0 {
                    for i in 0..4 {
                        dst[i] = src[i].min(1.0) + dst[i] * (1.0 - a);
                    }
                }
            }
        }
        let mut out = Vec::with_capacity(w * h * 4);
        for px in canvas {
            let a = px[3].clamp(0.0, 1.0);
            let un = |v: f32| {
                if a > 0.0 {
                    ((v / a).clamp(0.0, 1.0) * 255.0).round() as u8
                } else {
                    0
                }
            };
            out.extend([un(px[0]), un(px[1]), un(px[2]), (a * 255.0).round() as u8]);
        }
        out
    }

    /// An SVG of the twips box (x0, y0, x1, y1), `px_per_twip` setting
    /// its default size.
    pub(super) fn svg(&self, (x0, y0, x1, y1): (f64, f64, f64, f64), px_per_twip: f64) -> String {
        let n = |v: f64| {
            let s = format!("{:.2}", v / 20.0);
            let s = s.trim_end_matches('0').trim_end_matches('.');
            if s == "-0" { "0".to_owned() } else { s.to_owned() }
        };
        let mut out = format!(
            "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{}\" height=\"{}\" viewBox=\"{} {} {} {}\">\n",
            ((x1 - x0) * px_per_twip).round(),
            ((y1 - y0) * px_per_twip).round(),
            n(x0),
            n(y0),
            n(x1 - x0),
            n(y1 - y0)
        );
        for (colour, outlines) in self.layers.iter().flatten() {
            if outlines.is_empty() {
                continue;
            }
            let mut d = String::new();
            for c in outlines {
                d += &format!("M{} {}", n(c.start.0), n(c.start.1));
                for s in &c.segs {
                    match *s {
                        Seg::Line(x, y) => d += &format!("L{} {}", n(x), n(y)),
                        Seg::Quad(cx, cy, x, y) => {
                            d += &format!("Q{} {} {} {}", n(cx), n(cy), n(x), n(y))
                        }
                    }
                }
                d += "Z";
            }
            let [r, g, b, a] = *colour;
            let opacity = if a == 255 {
                String::new()
            } else {
                format!(" fill-opacity=\"{:.3}\"", f64::from(a) / 255.0)
            };
            out += &format!("<path fill=\"#{r:02x}{g:02x}{b:02x}\"{opacity} d=\"{d}\"/>\n");
        }
        out += "</svg>\n";
        out
    }
}

fn place(c: &Contour, at: &dyn Fn(f64, f64) -> (f64, f64)) -> Contour {
    Contour {
        fill0: c.fill0,
        fill1: c.fill1,
        start: at(c.start.0, c.start.1),
        segs: c
            .segs
            .iter()
            .map(|s| match *s {
                Seg::Line(x, y) => {
                    let (x, y) = at(x, y);
                    Seg::Line(x, y)
                }
                Seg::Quad(cx, cy, x, y) => {
                    let (cx, cy) = at(cx, cy);
                    let (x, y) = at(x, y);
                    Seg::Quad(cx, cy, x, y)
                }
            })
            .collect(),
    }
}

/// The same outline the other way round.
fn reverse(c: &Contour) -> Contour {
    let mut points = vec![c.start];
    for s in &c.segs {
        points.push(match *s {
            Seg::Line(x, y) | Seg::Quad(_, _, x, y) => (x, y),
        });
    }
    let end = *points.last().unwrap_or(&c.start);
    let mut segs = Vec::new();
    for (i, s) in c.segs.iter().enumerate().rev() {
        let (x, y) = points[i];
        segs.push(match *s {
            Seg::Line(..) => Seg::Line(x, y),
            Seg::Quad(cx, cy, ..) => Seg::Quad(cx, cy, x, y),
        });
    }
    // An outline that does not end where it began is closed (by the
    // edge from its end to its start), in either direction.
    Contour {
        fill0: c.fill1,
        fill1: c.fill0,
        start: end,
        segs,
    }
}

/// Outlines as straight edges in pixels, closed.
fn flatten(outlines: &[Contour], to: impl Fn((f64, f64)) -> (f64, f64)) -> Vec<[f64; 4]> {
    let mut edges = Vec::new();
    for c in outlines {
        let start = to(c.start);
        let mut at = start;
        for s in &c.segs {
            match *s {
                Seg::Line(x, y) => {
                    let p = to((x, y));
                    edges.push([at.0, at.1, p.0, p.1]);
                    at = p;
                }
                Seg::Quad(cx, cy, x, y) => {
                    let (from, q, p) = (at, to((cx, cy)), to((x, y)));
                    let steps = 16;
                    for i in 1..=steps {
                        let t = f64::from(i) / f64::from(steps);
                        let u = 1.0 - t;
                        let n = (
                            u * u * from.0 + 2.0 * u * t * q.0 + t * t * p.0,
                            u * u * from.1 + 2.0 * u * t * q.1 + t * t * p.1,
                        );
                        edges.push([at.0, at.1, n.0, n.1]);
                        at = n;
                    }
                    at = p;
                }
            }
        }
        if at != start {
            edges.push([at.0, at.1, start.0, start.1]);
        }
    }
    edges
}

/// How much of each pixel the edges' inside (non-zero winding) covers:
/// `sub` lines a pixel row, each crossing's span exact across.
fn coverage(edges: &[[f64; 4]], w: usize, h: usize, sub: usize) -> Vec<f32> {
    let mut out = vec![0f32; w * h];
    let mut row = vec![0f64; w + 1];
    let mut cross: Vec<(f64, i32)> = Vec::new();
    for py in 0..h {
        row.iter_mut().for_each(|v| *v = 0.0);
        for s in 0..sub {
            let y = py as f64 + (s as f64 + 0.5) / sub as f64;
            cross.clear();
            for e in edges {
                let (y0, y1) = (e[1], e[3]);
                if (y0 <= y && y < y1) || (y1 <= y && y < y0) {
                    let t = (y - y0) / (y1 - y0);
                    cross.push((e[0] + t * (e[2] - e[0]), if y1 > y0 { 1 } else { -1 }));
                }
            }
            cross.sort_by(|a, b| a.0.total_cmp(&b.0));
            let mut wind = 0;
            for i in 0..cross.len() {
                wind += cross[i].1;
                if wind != 0
                    && let Some(next) = cross.get(i + 1)
                {
                    span(&mut row, cross[i].0, next.0, w);
                }
            }
        }
        for x in 0..w {
            out[py * w + x] = (row[x] / sub as f64).min(1.0) as f32;
        }
    }
    out
}

/// Adds the part of each pixel `[a, b)` covers to `row`.
fn span(row: &mut [f64], a: f64, b: f64, w: usize) {
    let (a, b) = (a.max(0.0), b.min(w as f64));
    if b <= a {
        return;
    }
    let (ia, ib) = (a.floor() as usize, b.floor() as usize);
    if ia == ib {
        row[ia] += b - a;
        return;
    }
    row[ia] += ia as f64 + 1.0 - a;
    for v in &mut row[ia + 1..ib.min(w)] {
        *v += 1.0;
    }
    if ib < w {
        row[ib] += b - ib as f64;
    }
}

#[cfg(test)]
mod tests {
    use super::super::art::Art;
    use super::super::font::Font;
    use super::*;

    /// A W cap read back: the cap's 1180-twip height fits the icon's
    /// 1280, its rim black, its face white, the letter black in the face.
    #[test]
    fn a_cap_reads_back_and_draws() {
        let font = Font::builtin();
        let mut art = Art::new(&font, 1);
        let placed = art.key("W");
        let d = Drawing::new(&art.shapes, &placed).expect("reads");
        let (x0, y0, x1, y1) = d.bounds();
        assert!((y1 - y0 - 1180.0).abs() < 1.0, "{y0} {y1}");
        assert!((x1 - x0 - 1180.0).abs() < 1.0, "{x0} {x1}");
        // 64 pixels the icon.
        let scale = 64.0 / 1280.0;
        let px = d.pixels((0.0, 0.0), 64, 64, scale);
        let at = |x: usize, y: usize| &px[(y * 64 + x) * 4..(y * 64 + x) * 4 + 4];
        assert_eq!(at(0, 0)[3], 0, "outside");
        assert_eq!(at(4, 32), &[0, 0, 0, 255], "rim");
        // The face between the rim and the letter, left of centre.
        assert_eq!(at(12, 20), &[255, 255, 255, 255], "face");
        let ink = (20..44)
            .flat_map(|y| (20..44).map(move |x| (x, y)))
            .filter(|&(x, y)| at(x, y)[0] < 64 && at(x, y)[3] == 255)
            .count();
        assert!(ink > 40, "letter ink {ink}");
        let svg = d.svg((x0, y0, x1, y1), scale);
        assert!(svg.starts_with("<svg") && svg.contains("fill=\"#ffffff\""));
    }

    /// The cap's rounded corners mirror each other (curves flattened
    /// from their own start).
    #[test]
    fn corners_are_symmetric() {
        let font = Font::builtin();
        let mut art = Art::new(&font, 1);
        let placed = art.key("ESC");
        let d = Drawing::new(&art.shapes, &placed).expect("reads");
        let (x0, _, x1, _) = d.bounds();
        let scale = 256.0 / 1280.0;
        let w = ((x1 - x0) * scale).ceil() as usize + 2;
        let left = (x0 + x1) / 2.0 - w as f64 / scale / 2.0;
        let px = d.pixels((left, 0.0), w as u32, 256, scale);
        let alpha = |x: usize, y: usize| i32::from(px[(y * w + x) * 4 + 3]);
        for y in (0..256).step_by(3) {
            for x in 0..w / 2 {
                let (a, b) = (alpha(x, y), alpha(w - 1 - x, y));
                assert!((a - b).abs() <= 8, "row {y} x {x}: {a} against {b}");
            }
        }
    }

    #[test]
    fn reversed_outlines_keep_their_points() {
        let c = Contour {
            fill0: 1,
            fill1: 0,
            start: (0.0, 0.0),
            segs: vec![
                Seg::Line(10.0, 0.0),
                Seg::Quad(10.0, 10.0, 0.0, 10.0),
                Seg::Line(0.0, 0.0),
            ],
        };
        let r = reverse(&c);
        assert_eq!(r.start, (0.0, 0.0));
        assert!(matches!(r.segs[0], Seg::Line(x, y) if x == 0.0 && y == 10.0));
        assert!(matches!(r.segs[1], Seg::Quad(cx, cy, x, y) if (cx, cy, x, y) == (10.0, 10.0, 10.0, 0.0)));
        assert!(matches!(r.segs[2], Seg::Line(x, y) if x == 0.0 && y == 0.0));
    }
}
