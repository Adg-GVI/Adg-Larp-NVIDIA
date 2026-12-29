//! The shader's formulas on the CPU (`larp_gpu::overlay::ui`, `ui.hlsl`): a list drawn into a picture of bytes, for
//! pictures of the scenes without a card or a game, and for the card test that holds the shader to them.

use crate::draw::{ARC, AREA, Align, BOX, Draw, Fill, GLOW, GLYPH, LINE, Prim, Rect};
use crate::text::{Face, PAGE_W, Style};
use crate::theme::*;

/// The distance from `p` to the line from `a` to `b`.
pub(crate) fn segment(p: [f32; 2], a: [f32; 2], b: [f32; 2]) -> f32 {
    let (pa, ba) = ([p[0] - a[0], p[1] - a[1]], [b[0] - a[0], b[1] - a[1]]);
    let long = (ba[0] * ba[0] + ba[1] * ba[1]).max(1e-6);
    let t = ((pa[0] * ba[0] + pa[1] * ba[1]) / long).clamp(0.0, 1.0);
    (pa[0] - ba[0] * t).hypot(pa[1] - ba[1] * t)
}

/// The distance from `p` to a rounded box's edge, negative inside.
fn rounded(p: [f32; 2], r: &[f32; 4], radius: f32) -> f32 {
    let q = [0, 1].map(|i| (p[i] - (r[i] + r[i + 2]) / 2.0).abs() - (r[i + 2] - r[i]) / 2.0 + radius);
    q[0].max(0.0).hypot(q[1].max(0.0)) + q[0].max(q[1]).min(0.0) - radius
}

fn smooth(lo: f32, hi: f32, v: f32) -> f32 {
    let t = ((v - lo) / (hi - lo)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// How much of the pixel around `p` the shape covers.
fn cover(prim: &Prim, p: [f32; 2], page: &[u8]) -> f32 {
    let r = &prim.rect;
    match prim.kind {
        BOX => {
            let d = rounded(p, r, prim.radius);
            let inside = (0.5 - d).clamp(0.0, 1.0);
            if prim.border > 0.0 { inside * (0.5 + d + prim.border).clamp(0.0, 1.0) } else { inside }
        }
        GLOW => {
            let v = 1.0 - smooth(-prim.soft, prim.soft, rounded(p, r, prim.radius));
            v * v
        }
        GLYPH => {
            if p[0] < r[0] || p[0] >= r[2] || p[1] < r[1] || p[1] >= r[3] {
                return 0.0;
            }
            let x = (prim.uv[0] + p[0] - r[0]) as usize;
            let y = (prim.uv[1] + p[1] - r[1]) as usize;
            f32::from(page.get(y * PAGE_W + x).copied().unwrap_or(0)) / 255.0
        }
        ARC => {
            let tau = std::f32::consts::TAU;
            let c = [(r[0] + r[2]) / 2.0, (r[1] + r[3]) / 2.0];
            let q = [p[0] - c[0], p[1] - c[1]];
            let half = prim.border / 2.0;
            let mid = (r[2] - r[0]) / 2.0 - half;
            let mut d = (q[0].hypot(q[1]) - mid).abs() - half;
            if prim.uv[1] < tau - 1e-3 {
                // The angle from the arc's middle, clockwise from the top.
                let a = q[0].atan2(-q[1]) - (prim.uv[0] + prim.uv[1] / 2.0);
                let a = a - tau * (a / tau).round();
                if a.abs() > prim.uv[1] / 2.0 {
                    let end = prim.uv[0] + if a > 0.0 { prim.uv[1] } else { 0.0 };
                    let e = [end.sin() * mid, -end.cos() * mid];
                    d = (q[0] - e[0]).hypot(q[1] - e[1]) - half;
                }
            }
            (0.5 - d).clamp(0.0, 1.0)
        }
        LINE => (0.5 - (segment(p, [prim.uv[0], prim.uv[1]], [prim.uv[2], prim.uv[3]]) - prim.border / 2.0)).clamp(0.0, 1.0),
        AREA => {
            if p[0] < r[0] || p[0] >= r[2] || p[1] >= r[3] {
                return 0.0;
            }
            let t = (p[0] - r[0]) / (r[2] - r[0]).max(1e-6);
            (p[1] + 0.5 - (prim.uv[0] + (prim.uv[1] - prim.uv[0]) * t)).clamp(0.0, 1.0)
        }
        _ => 0.0,
    }
}

/// The shape's colour at `p`, 0 to 1.
fn colour(prim: &Prim, p: [f32; 2]) -> [f32; 4] {
    let r = &prim.rect;
    let (s, c) = prim.angle.sin_cos();
    let long = ((r[2] - r[0]) * c).abs() + ((r[3] - r[1]) * s).abs();
    let off = (p[0] - (r[0] + r[2]) / 2.0) * c + (p[1] - (r[1] + r[3]) / 2.0) * s;
    let t = (off / long.max(1e-6) + 0.5).clamp(0.0, 1.0);
    let (a, b) = (prim.from.to_le_bytes(), prim.to.to_le_bytes());
    std::array::from_fn(|i| (f32::from(a[i]) + (f32::from(b[i]) - f32::from(a[i])) * t) / 255.0)
}

/// Draws `draw` over `picture` (red, green, blue, and a byte left alone, a row after another).
pub fn draw(draw: &Draw, picture: &mut [u8]) {
    let [w, h] = draw.size.map(|v| v as usize);
    assert_eq!(picture.len(), w * h * 4);
    draw.page.read(|page, _| {
        for prim in &draw.prims {
            let reach = 1.0 + if prim.kind == GLOW { prim.soft } else { 0.0 };
            let x0 = (prim.rect[0] - reach).max(prim.clip[0]).max(0.0).floor() as usize;
            let y0 = (prim.rect[1] - reach).max(prim.clip[1]).max(0.0).floor() as usize;
            let x1 = ((prim.rect[2] + reach).min(prim.clip[2]).max(0.0).ceil() as usize).min(w);
            let y1 = ((prim.rect[3] + reach).min(prim.clip[3]).max(0.0).ceil() as usize).min(h);
            for y in y0..y1 {
                for x in x0..x1 {
                    let p = [x as f32 + 0.5, y as f32 + 0.5];
                    if p[0] < prim.clip[0] || p[0] >= prim.clip[2] || p[1] < prim.clip[1] || p[1] >= prim.clip[3] {
                        continue;
                    }
                    let c = colour(prim, p);
                    let a = c[3] * cover(prim, p, page);
                    if a <= 0.0 {
                        continue;
                    }
                    for (i, under) in picture[(y * w + x) * 4..][..3].iter_mut().enumerate() {
                        *under = ((f32::from(*under) / 255.0 * (1.0 - a) + c[i] * a) * 255.0 + 0.5) as u8;
                    }
                }
            }
        }
    });
}

/// A PNG of a picture as [`draw`] leaves it (stored, not packed).
pub fn png(size: [u32; 2], rgba: &[u8]) -> Vec<u8> {
    fn crc(bytes: &[u8]) -> u32 {
        !bytes.iter().fold(!0u32, |mut c, &b| {
            c ^= u32::from(b);
            for _ in 0..8 {
                c = if c & 1 != 0 { 0xEDB8_8320 ^ (c >> 1) } else { c >> 1 };
            }
            c
        })
    }
    let mut out = vec![0x89, b'P', b'N', b'G', 13, 10, 26, 10];
    let mut chunk = |name: &[u8; 4], data: &[u8]| {
        out.extend((data.len() as u32).to_be_bytes());
        let body: Vec<u8> = name.iter().chain(data).copied().collect();
        out.extend(&body);
        out.extend(crc(&body).to_be_bytes());
    };
    let mut head = Vec::new();
    head.extend(size[0].to_be_bytes());
    head.extend(size[1].to_be_bytes());
    head.extend([8, 2, 0, 0, 0]);
    chunk(b"IHDR", &head);
    let mut raw = Vec::with_capacity(rgba.len());
    for row in rgba.chunks_exact(size[0] as usize * 4) {
        raw.push(0);
        raw.extend(row.chunks_exact(4).flat_map(|p| &p[..3]));
    }
    let mut z = vec![0x78, 1];
    let mut parts = raw.chunks(65535).peekable();
    while let Some(p) = parts.next() {
        z.push(u8::from(parts.peek().is_none()));
        z.extend((p.len() as u16).to_le_bytes());
        z.extend((!(p.len() as u16)).to_le_bytes());
        z.extend(p);
    }
    let (mut a, mut b) = (1u32, 0u32);
    for &v in &raw {
        a = (a + u32::from(v)) % 65521;
        b = (b + a) % 65521;
    }
    z.extend((b << 16 | a).to_be_bytes());
    chunk(b"IDAT", &z);
    chunk(b"IEND", &[]);
    out
}

/// Something like the game's picture, for a scene to lie over in the tests' pictures: a sky, a sun, a ground.
pub fn ground(size: [u32; 2]) -> Vec<u8> {
    let (w, h) = (size[0] as f32, size[1] as f32);
    let mut out = Vec::with_capacity((size[0] * size[1] * 4) as usize);
    for y in 0..size[1] {
        for x in 0..size[0] {
            let (u, v) = (x as f32 / w, y as f32 / h);
            let sun = (1.0 - ((u - 0.68) * w / h).hypot(v - 0.52) * 4.0).clamp(0.0, 1.0);
            let c = if v < 0.62 {
                [70.0 + 170.0 * v + 120.0 * sun, 110.0 + 50.0 * v + 110.0 * sun, 190.0 - 60.0 * v + 40.0 * sun]
            } else {
                let stripe = if ((u - 0.5) / (v - 0.55) * 8.0).rem_euclid(2.0) < 1.0 { 12.0 } else { 0.0 };
                [60.0 + stripe, 66.0 + stripe, 58.0 + stripe]
            };
            out.extend(c.map(|c| c.clamp(0.0, 255.0) as u8));
            out.push(255);
        }
    }
    out
}

/// Writes a scene's picture where `LARP_UI_PICTURES` says, for a person to look at; without it, nothing.
pub fn keep(name: &str, scene: &Draw) {
    let Ok(folder) = std::env::var("LARP_UI_PICTURES") else { return };
    let mut picture = ground(scene.size);
    draw(scene, &mut picture);
    let file = std::path::Path::new(&folder).join(format!("{name}.png"));
    std::fs::write(&file, png(scene.size, &picture)).expect("the picture's file");
    println!("{}", file.display());
}

/// Every kind of shape on one sheet: for the eye, and for the card's test.
#[doc(hidden)]
pub fn sheet(size: [u32; 2]) -> Draw {
    let mut d = Draw::new(size);
    let night = Fill::Across(NIGHT.alpha(0.94), DUSK.alpha(0.86), 1.0);
    let card = Rect::at(20.0, 20.0, 920.0, 560.0);
    d.glow(card.moved(0.0, 8.0), 18.0, 24.0, Color::rgb(0, 0, 0).alpha(0.6));
    d.rect(card, 18.0, night);
    d.stroke(card, 18.0, 1.5, WHITE.alpha(0.1));
    let mut y = 70.0;
    for (face, name) in [
        (Face::Display, "Display VICE 0123456789"),
        (Face::Title, "TITLE ADDONS 0123456789"),
        (Face::Figures, "Figures 23.6 ms 1,234"),
        (Face::Strong, "Strong Segoe UI 0123"),
        (Face::Body, "Body The quick brown fox"),
        (Face::Mono, "Mono 0O 1lI"),
    ] {
        let mut x = 44.0;
        for px in [34.0, 20.0, 16.0, 13.0, 11.0] {
            x = d.text(x, y, name, &Style::new(face, px, TEXT)) + 18.0;
        }
        y += 38.0;
    }
    for (i, icon) in crate::icon::ALL.into_iter().enumerate() {
        let x = 56.0 + 36.0 * i as f32;
        d.icon(icon, [x, 300.0], 28.0, SOFT);
        d.icon(icon, [x, 332.0], 18.0, PINK);
    }
    let sunset = Fill::Across(PINK, ORANGE, 0.0);
    let b = Rect::at(44.0, 360.0, 180.0, 44.0);
    d.glow(b, 22.0, 18.0, PINK.alpha(0.5));
    d.rect(b, 22.0, sunset);
    d.label(b, Align::Center, "Enter game", &Style::new(Face::Title, 22.0, WHITE));
    for (i, share) in [0.31, 0.56, 0.99, 1.0].into_iter().enumerate() {
        let c = [290.0 + 90.0 * i as f32, 390.0];
        d.arc(c, 34.0, 8.0, 0.0, 1.0, WHITE.alpha(0.1));
        d.arc(c, 34.0, 8.0, 0.0, share, [PURPLE, BLUE, ORANGE, GREEN][i]);
    }
    let g = Rect::at(44.0, 440.0, 560.0, 110.0);
    let values: Vec<f32> = (0..141).map(|i| 0.4 + 0.2 * (i as f32 * 0.21).sin() + if i % 37 == 5 { 0.35 } else { 0.0 }).collect();
    d.rect(g, 8.0, WHITE.alpha(0.04));
    d.graph(g, &values, Fill::Across(BLUE.alpha(0.6), BLUE.alpha(0.05), std::f32::consts::FRAC_PI_2), BLUE, 1.5);
    d.dashes(g.x0, g.x1, 500.0, 1.0, 6.0, 5.0, WHITE.alpha(0.4));
    d.clip(Rect::at(640.0, 440.0, 120.0, 60.0));
    d.disc([700.0, 500.0], 50.0, TEAL);
    d.unclip();
    d.paragraph(780.0, 455.0, 140.0, 18.0, 4, "A text over several rows, cut short where there is no more room for it at all, here.", &Style::new(Face::Body, 13.0, SOFT));
    d
}

/// For tests, many of which draw at once: `make`'s drawing with all its letters. (The page they share fills up now and
/// then, and the next drawing begins a new one: [`Draw::short`].)
#[cfg(test)]
pub(crate) fn whole<T>(make: impl Fn() -> T, short: impl Fn(&T) -> bool) -> T {
    for _ in 0..20 {
        let made = make();
        if !short(&made) {
            return made;
        }
    }
    panic!("letters are missing twenty times running");
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    #[test]
    fn a_sheet_of_everything() {
        let d = whole(|| sheet([960, 600]), Draw::short);
        assert!(d.prims.len() > 300);
        for kind in [BOX, GLOW, GLYPH, ARC, LINE, AREA] {
            assert!(d.prims.iter().any(|p| p.kind == kind), "{kind}");
        }
        keep("sheet", &d);
    }
}
