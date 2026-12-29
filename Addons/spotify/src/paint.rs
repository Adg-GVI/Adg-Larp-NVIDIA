//! A small painter for the phone app and the icons: soft-edged shapes from their distance
//! functions, text through GDI (its fonts have every language Windows shows), Spotify's mark.

use std::cell::RefCell;

use windows_sys::Win32::Foundation::{RECT, SIZE};
use windows_sys::Win32::Graphics::Gdi::{
    ANTIALIASED_QUALITY, BI_RGB, BITMAPINFO, CreateCompatibleDC, CreateDIBSection, CreateFontW, DEFAULT_CHARSET, DIB_RGB_COLORS,
    DT_CENTER, DT_END_ELLIPSIS, DT_LEFT, DT_NOPREFIX, DT_RIGHT, DT_SINGLELINE, DrawTextW, GdiFlush, GetTextExtentPoint32W, GetTextMetricsW, HDC, HFONT,
    SelectObject, SetBkMode, SetTextColor, TEXTMETRICW, TRANSPARENT,
};

pub type Color = [u8; 3];
pub const WHITE: Color = [255; 3];
pub const GREY: Color = [179; 3];
pub const GREEN: Color = [30, 215, 96];
pub const DARK: Color = [18; 3];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Align {
    Left,
    Center,
    Right,
}

/// An RGBA picture, 8 bits each.
#[derive(Clone)]
pub struct Canvas {
    pub w: usize,
    pub h: usize,
    pub px: Vec<u8>,
}

/// The distance to a box with round corners; below 0 inside.
fn round_box(x: f32, y: f32, [x0, y0, x1, y1]: [f32; 4], r: f32) -> f32 {
    let dx = (x - (x0 + x1) / 2.0).abs() - (x1 - x0) / 2.0 + r;
    let dy = (y - (y0 + y1) / 2.0).abs() - (y1 - y0) / 2.0 + r;
    dx.max(0.0).hypot(dy.max(0.0)) + dx.max(dy).min(0.0) - r
}

/// The distance to a line from `a` to `b`.
fn segment(x: f32, y: f32, a: [f32; 2], b: [f32; 2]) -> f32 {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let t = (((x - a[0]) * dx + (y - a[1]) * dy) / (dx * dx + dy * dy).max(1e-6)).clamp(0.0, 1.0);
    (x - a[0] - t * dx).hypot(y - a[1] - t * dy)
}

impl Canvas {
    pub fn new(w: usize, h: usize) -> Canvas {
        Canvas { w, h, px: vec![0; w * h * 4] }
    }

    fn dot(&mut self, x: i32, y: i32, c: Color, a: f32) {
        if x < 0 || y < 0 || x >= self.w as i32 || y >= self.h as i32 || a <= 0.0 {
            return;
        }
        let a = a.min(1.0);
        let p = &mut self.px[(y as usize * self.w + x as usize) * 4..][..4];
        for i in 0..3 {
            p[i] = (f32::from(p[i]) + (f32::from(c[i]) - f32::from(p[i])) * a).round() as u8;
        }
        p[3] = p[3].max((a * 255.0).round() as u8);
    }

    /// Fills where `distance` is below 0, within `area`.
    fn shape(&mut self, area: [f32; 4], c: Color, a: f32, distance: impl Fn(f32, f32) -> f32) {
        for y in area[1] as i32 - 1..=area[3] as i32 + 1 {
            for x in area[0] as i32 - 1..=area[2] as i32 + 1 {
                self.dot(x, y, c, a * (0.5 - distance(x as f32 + 0.5, y as f32 + 0.5)).clamp(0.0, 1.0));
            }
        }
    }

    pub fn rounded(&mut self, area: [f32; 4], r: f32, c: Color, a: f32) {
        if area[2] > area[0] && area[3] > area[1] {
            self.shape(area, c, a, |x, y| round_box(x, y, area, r));
        }
    }

    /// The soft shadow of a box with round corners, `wide` around it and `a` dark at its edge. Not
    /// painted within `hidden`, which something covers.
    pub fn shadow(&mut self, area: [f32; 4], r: f32, wide: f32, a: f32, hidden: [f32; 4]) {
        for y in (area[1] - wide) as i32..=(area[3] + wide) as i32 {
            let covered = (hidden[1]..hidden[3]).contains(&(y as f32));
            let mut x = (area[0] - wide) as i32;
            while x <= (area[2] + wide) as i32 {
                if covered && x == hidden[0] as i32 {
                    x = hidden[2] as i32;
                }
                let k = (1.0 - round_box(x as f32 + 0.5, y as f32 + 0.5, area, r).max(0.0) / wide).max(0.0);
                self.dot(x, y, [0; 3], a * k * k);
                x += 1;
            }
        }
    }

    pub fn circle(&mut self, x: f32, y: f32, r: f32, c: Color, a: f32) {
        self.shape([x - r, y - r, x + r, y + r], c, a, |px, py| (px - x).hypot(py - y) - r);
    }

    pub fn ring(&mut self, x: f32, y: f32, r: f32, width: f32, c: Color) {
        let o = r + width;
        self.shape([x - o, y - o, x + o, y + o], c, 1.0, |px, py| ((px - x).hypot(py - y) - r).abs() - width / 2.0);
    }

    /// Joined lines through `points`.
    pub fn path(&mut self, points: &[[f32; 2]], width: f32, c: Color) {
        let edge = |i: usize, low: bool| {
            points.iter().map(|p| p[i]).fold(if low { f32::MAX } else { f32::MIN }, if low { f32::min } else { f32::max })
        };
        let area = [edge(0, true) - width, edge(1, true) - width, edge(0, false) + width, edge(1, false) + width];
        self.shape(area, c, 1.0, |x, y| {
            points.windows(2).map(|s| segment(x, y, s[0], s[1])).fold(f32::MAX, f32::min) - width / 2.0
        });
    }

    /// A triangle pointing right (`d` 1) or left (-1), its middle at `x`.
    pub fn arrow(&mut self, x: f32, y: f32, w: f32, h: f32, d: f32, c: Color) {
        // Its two slanted sides, and its flat one.
        let (tip, back) = (w / 2.0, -w / 2.0);
        let len = w.hypot(h / 2.0);
        self.shape([x - w, y - h, x + w, y + h], c, 1.0, |px, py| {
            let (px, py) = ((px - x) * d, (py - y).abs());
            (back - px).max(((px - tip) * (h / 2.0) + py * w) / len)
        });
    }

    /// From `top` to `low` at `until`, and on. A little noise keeps the dark steps from showing.
    pub fn gradient(&mut self, top: Color, low: Color, until: f32) {
        for y in 0..self.h {
            let k = (y as f32 / until).clamp(0.0, 1.0);
            let k = k * k * (3.0 - 2.0 * k);
            for x in 0..self.w {
                let noise = ((x as u32).wrapping_mul(0x9E37_79B1) ^ (y as u32).wrapping_mul(0x85EB_CA77)).wrapping_mul(0xC2B2_AE3D) >> 24;
                let p = &mut self.px[(y * self.w + x) * 4..][..4];
                for i in 0..3 {
                    p[i] = (f32::from(top[i]) + (f32::from(low[i]) - f32::from(top[i])) * k + noise as f32 / 256.0) as u8;
                }
                p[3] = 255;
            }
        }
    }

    /// A square picture (`side` of RGBA) at `size` pixels, its corners rounded.
    pub fn picture(&mut self, px: &[u8], side: usize, at: [usize; 2], size: usize, r: f32) {
        let whole = [0.0, 0.0, size as f32, size as f32];
        for y in 0..size {
            for x in 0..size {
                // The mean of what falls on this pixel, or the nearest when it is made larger.
                let span = |v: usize| {
                    let a = v * side / size;
                    a..((v + 1) * side / size).max(a + 1).min(side)
                };
                let (mut sum, mut n) = ([0u32; 3], 0);
                for sy in span(y) {
                    for sx in span(x) {
                        let p = &px[(sy * side + sx) * 4..][..3];
                        (0..3).for_each(|i| sum[i] += u32::from(p[i]));
                        n += 1;
                    }
                }
                let a = (0.5 - round_box(x as f32 + 0.5, y as f32 + 0.5, whole, r)).clamp(0.0, 1.0);
                self.dot((at[0] + x) as i32, (at[1] + y) as i32, sum.map(|s| (s / n.max(1)) as u8), a);
            }
        }
    }

    /// `s` on the base line `y`, within `width`; what does not fit ends in dots.
    #[allow(clippy::too_many_arguments)]
    pub fn text(&mut self, x: f32, y: f32, width: f32, s: &str, size: i32, bold: bool, c: Color, align: Align) {
        TEXT.with_borrow_mut(|t| {
            let t = t.get_or_insert_with(Writer::new);
            t.write(s, width as i32, size, bold, align, |tx, ty, a| {
                self.dot(x as i32 + tx, y as i32 + ty, c, a);
            });
        });
    }

    /// How wide `s` is as [`Canvas::text`] writes it.
    pub fn width(s: &str, size: i32, bold: bool) -> f32 {
        TEXT.with_borrow_mut(|t| t.get_or_insert_with(Writer::new).width(s, size, bold)) as f32
    }

    /// A square filled from `a` in its upper left corner to `b` in its lower right.
    pub fn slanted(&mut self, [x, y]: [f32; 2], size: f32, r: f32, a: Color, b: Color) {
        let area = [x, y, x + size, y + size];
        for py in 0..size as i32 {
            for px in 0..size as i32 {
                let k = (px + py) as f32 / (2.0 * size);
                let c = std::array::from_fn(|i| (f32::from(a[i]) + (f32::from(b[i]) - f32::from(a[i])) * k) as u8);
                let (cx, cy) = (x + px as f32, y + py as f32);
                self.dot(cx as i32, cy as i32, c, (0.5 - round_box(cx + 0.5, cy + 0.5, area, r)).clamp(0.0, 1.0));
            }
        }
    }

    /// A heart, its middle at `x`, `y`: a square on its tip, and a half disc on each upper side.
    pub fn heart(&mut self, x: f32, y: f32, size: f32, c: Color) {
        let d = size / 2.2;
        let y = y + d * 0.2;
        let r = d / std::f32::consts::SQRT_2;
        self.shape([x - size, y - size, x + size, y + size], c, 1.0, |px, py| {
            let (dx, dy) = ((px - x).abs(), py - y);
            ((dx + dy.abs() - d) / std::f32::consts::SQRT_2).min((dx - d / 2.0).hypot(dy + d / 2.0) - r)
        });
    }

    /// Spotify's mark: the green circle with its three waves.
    pub fn logo(&mut self, x: f32, y: f32, size: f32) {
        self.circle(x + size / 2.0, y + size / 2.0, size / 2.0, GREEN, 1.0);
        let k = size / 24.0;
        for (a, mid, b, width) in [
            ([5.0, 8.1], [12.5, 5.9], [19.3, 9.6], 1.9),
            ([5.6, 11.9], [12.0, 10.1], [17.7, 13.1], 1.6),
            ([6.1, 15.3], [11.6, 13.9], [16.2, 16.4], 1.3),
        ] {
            let points: Vec<[f32; 2]> = (0..=16)
                .map(|i| {
                    let t = i as f32 / 16.0;
                    let at = |j: usize| (1.0 - t) * (1.0 - t) * a[j] + 2.0 * t * (1.0 - t) * mid[j] + t * t * b[j];
                    [x + at(0) * k, y + at(1) * k]
                })
                .collect();
            self.path(&points, width * k, DARK);
        }
    }
}

/// The mark on nothing, `size` pixels: the pixels around it are clear, and green, so that no dark
/// edge shows where the game filters it.
pub fn mark(size: usize) -> Canvas {
    let mut c = Canvas::new(size, size);
    for p in c.px.chunks_exact_mut(4) {
        p[..3].copy_from_slice(&GREEN);
    }
    c.logo(1.0, 1.0, size as f32 - 2.0);
    c
}

thread_local! {
    static TEXT: RefCell<Option<Writer>> = const { RefCell::new(None) };
}

/// GDI drawing white on black into memory: how white a pixel is, is how much of it is text.
struct Writer {
    dc: HDC,
    bits: *mut u32,
    fonts: Vec<((i32, bool), HFONT)>,
}

impl Writer {
    const W: i32 = 1024;
    const H: i32 = 128;

    fn new() -> Writer {
        // SAFETY: a drawing context and a bitmap of this thread's, kept until the process ends.
        unsafe {
            let dc = CreateCompatibleDC(std::ptr::null_mut());
            let mut info: BITMAPINFO = std::mem::zeroed();
            info.bmiHeader.biSize = size_of_val(&info.bmiHeader) as u32;
            info.bmiHeader.biWidth = Self::W;
            info.bmiHeader.biHeight = -Self::H; // the first row is the top one
            info.bmiHeader.biPlanes = 1;
            info.bmiHeader.biBitCount = 32;
            info.bmiHeader.biCompression = BI_RGB;
            let mut bits = std::ptr::null_mut();
            let map = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, std::ptr::null_mut(), 0);
            if !map.is_null() {
                SelectObject(dc, map);
            }
            SetTextColor(dc, 0x00FF_FFFF);
            SetBkMode(dc, TRANSPARENT as i32);
            Writer { dc, bits: bits.cast(), fonts: Vec::new() }
        }
    }

    fn font(&mut self, size: i32, bold: bool) -> HFONT {
        if let Some(f) = self.fonts.iter().find(|f| f.0 == (size, bold)) {
            return f.1;
        }
        let name: Vec<u16> = "Segoe UI".encode_utf16().chain([0]).collect();
        // SAFETY: plain values and a zero-ended name.
        let font = unsafe {
            CreateFontW(
                -size,
                0,
                0,
                0,
                if bold { 700 } else { 400 },
                0,
                0,
                0,
                DEFAULT_CHARSET as u32,
                0,
                0,
                ANTIALIASED_QUALITY as u32,
                0,
                name.as_ptr(),
            )
        };
        self.fonts.push(((size, bold), font));
        font
    }

    fn width(&mut self, s: &str, size: i32, bold: bool) -> i32 {
        let text: Vec<u16> = s.encode_utf16().filter(|&c| c >= 0x20).collect();
        let font = self.font(size, bold);
        let mut is = SIZE { cx: 0, cy: 0 };
        // SAFETY: measuring in this thread's drawing context, with its font.
        unsafe {
            SelectObject(self.dc, font);
            GetTextExtentPoint32W(self.dc, text.as_ptr(), text.len() as i32, &mut is);
        }
        is.cx
    }

    /// Calls `put(x, y from the base line, how much)` for the pixels of `s`.
    fn write(&mut self, s: &str, width: i32, size: i32, bold: bool, align: Align, mut put: impl FnMut(i32, i32, f32)) {
        let mut text: Vec<u16> = s.encode_utf16().filter(|&c| c >= 0x20).collect();
        let width = width.clamp(0, Self::W);
        if self.bits.is_null() || text.is_empty() || width == 0 {
            return;
        }
        let count = text.len() as i32;
        // Room for the dots DrawText may write.
        text.extend([0; 5]);
        let font = self.font(size, bold);
        // SAFETY: drawing into the bitmap made in `new`, then reading it once GDI is done.
        unsafe {
            std::ptr::write_bytes(self.bits, 0, (Self::W * Self::H) as usize);
            SelectObject(self.dc, font);
            let mut about: TEXTMETRICW = std::mem::zeroed();
            GetTextMetricsW(self.dc, &mut about);
            let mut area = RECT { left: 0, top: 0, right: width, bottom: Self::H };
            let align = match align {
                Align::Left => DT_LEFT,
                Align::Center => DT_CENTER,
                Align::Right => DT_RIGHT,
            };
            DrawTextW(self.dc, text.as_ptr(), count, &mut area, align | DT_SINGLELINE | DT_NOPREFIX | DT_END_ELLIPSIS);
            GdiFlush();
            for y in 0..about.tmHeight.min(Self::H) {
                for x in 0..width {
                    let v = self.bits.add((y * Self::W + x) as usize).read() & 0xFF;
                    if v != 0 {
                        put(x, y - about.tmAscent, v as f32 / 255.0);
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(c: &Canvas, x: usize, y: usize) -> [u8; 4] {
        c.px[(y * c.w + x) * 4..][..4].try_into().unwrap()
    }

    #[test]
    fn shapes_fill_their_inside_only() {
        let mut c = Canvas::new(40, 40);
        c.rounded([10.0, 10.0, 30.0, 30.0], 4.0, WHITE, 1.0);
        assert_eq!((at(&c, 20, 20), at(&c, 10, 10), at(&c, 8, 20)), ([255; 4], [0; 4], [0; 4]));
        let mut c = Canvas::new(40, 40);
        c.arrow(20.0, 20.0, 20.0, 20.0, 1.0, WHITE);
        assert_eq!((at(&c, 12, 20)[3], at(&c, 12, 13)[3] > 0, at(&c, 28, 13)[3], at(&c, 5, 20)[3]), (255, true, 0, 0));
        let mut c = Canvas::new(40, 40);
        c.arrow(20.0, 20.0, 20.0, 20.0, -1.0, WHITE);
        assert_eq!((at(&c, 28, 20)[3], at(&c, 12, 13)[3]), (255, 0));
    }

    #[test]
    fn text_is_drawn_in_its_place() {
        for (align, from, to) in [(Align::Left, 0, 60), (Align::Right, 140, 200), (Align::Center, 60, 140)] {
            let mut c = Canvas::new(200, 60);
            c.text(0.0, 40.0, 200.0, "Hi", 30, true, WHITE, align);
            let drawn = |a: usize, b: usize| (0..60).any(|y| (a..b).any(|x| at(&c, x, y)[3] > 128));
            assert!(drawn(from, to), "{align:?}");
            let wide = Canvas::width("Hi", 30, true);
            assert!((20.0..60.0).contains(&wide), "{wide}");
            assert!((0..60).all(|y| (0..200).all(|x| (from..to).contains(&x) || at(&c, x, y)[3] == 0)), "{align:?}");
        }
        // Too long: it stays inside, and so does another script's.
        let mut c = Canvas::new(200, 60);
        c.text(0.0, 40.0, 100.0, "日本語の曲名はとても長いのでここには入りません", 30, false, WHITE, Align::Left);
        assert!((0..60).all(|y| (100..200).all(|x| at(&c, x, y)[3] == 0)));
        assert!((0..60).any(|y| (0..100).any(|x| at(&c, x, y)[3] > 128)));
    }

    #[test]
    fn the_mark_is_a_green_disc_with_dark_waves() {
        let c = mark(128);
        assert_eq!(at(&c, 0, 0), [30, 215, 96, 0], "clear, and green underneath");
        assert_eq!(at(&c, 64, 115), [30, 215, 96, 255]);
        assert_eq!(at(&c, 64, 38)[..3], DARK, "the top wave");
    }

    #[test]
    fn a_picture_is_scaled_whole() {
        let px: Vec<u8> = (0..16).flat_map(|i| if i % 4 < 2 { [200, 0, 0, 255] } else { [0, 0, 200, 255] }).collect();
        for size in [2, 4, 8] {
            let mut c = Canvas::new(8, 8);
            c.picture(&px, 4, [0, 0], size, 0.0);
            assert_eq!((at(&c, 0, 0)[..3].to_vec(), at(&c, size - 1, size - 1)[..3].to_vec()), (vec![200, 0, 0], vec![0, 0, 200]));
        }
    }
}
