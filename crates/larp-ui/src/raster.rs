//! The coverage of a closed outline, pixel by pixel: every edge adds the area it leaves to its right, and a running sum
//! over each row gives the share of the pixel inside. Exact for straight edges; curves are cut into them.

/// A picture of coverage being filled.
pub struct Outline {
    pub w: usize,
    pub h: usize,
    area: Vec<f32>,
}

impl Outline {
    pub fn new(w: usize, h: usize) -> Outline {
        Outline { w, h, area: vec![0.0; w * h + 2] }
    }

    /// An edge from `a` to `b`, in pixels, y down.
    pub fn line(&mut self, a: [f32; 2], b: [f32; 2]) {
        if a[1] == b[1] {
            return;
        }
        let (dir, top, bottom) = if a[1] < b[1] { (1.0, a, b) } else { (-1.0, b, a) };
        let slope = (bottom[0] - top[0]) / (bottom[1] - top[1]);
        let mut x = top[0];
        if top[1] < 0.0 {
            x -= top[1] * slope;
        }
        for y in top[1].max(0.0) as usize..self.h.min(bottom[1].max(0.0).ceil() as usize) {
            let row = y * self.w;
            let dy = ((y + 1) as f32).min(bottom[1]) - (y as f32).max(top[1]);
            let next = x + slope * dy;
            let d = dy * dir;
            let (x0, x1) = if x < next { (x, next) } else { (next, x) };
            let last = self.w as f32;
            let (x0, x1) = (x0.clamp(0.0, last), x1.clamp(0.0, last));
            let (first, end) = (x0.floor(), x1.ceil());
            let i = first as usize;
            if end as usize <= i + 1 {
                // Within one pixel's column.
                let mid = (x0 + x1) / 2.0 - first;
                self.add(row, i, d * (1.0 - mid));
                self.add(row, i + 1, d * mid);
            } else {
                let s = 1.0 / (x1 - x0);
                let f0 = x0 - first;
                let a0 = 0.5 * s * (1.0 - f0) * (1.0 - f0);
                let f1 = x1 - end + 1.0;
                let am = 0.5 * s * f1 * f1;
                self.add(row, i, d * a0);
                let n = end as usize;
                if n == i + 2 {
                    self.add(row, i + 1, d * (1.0 - a0 - am));
                } else {
                    let a1 = s * (1.5 - f0);
                    self.add(row, i + 1, d * (a1 - a0));
                    for k in i + 2..n - 1 {
                        self.add(row, k, d * s);
                    }
                    let a2 = a1 + (n as f32 - i as f32 - 3.0) * s;
                    self.add(row, n - 1, d * (1.0 - a2 - am));
                }
                self.add(row, n, d * am);
            }
            x = next;
        }
    }

    /// Adds to a pixel of a row; what falls past the row's end is of no pixel.
    fn add(&mut self, row: usize, x: usize, v: f32) {
        if x < self.w {
            self.area[row + x] += v;
        }
    }

    /// A curve from `a` to `c` drawn towards `b`.
    pub fn quad(&mut self, a: [f32; 2], b: [f32; 2], c: [f32; 2]) {
        let bend = (a[0] - 2.0 * b[0] + c[0]).hypot(a[1] - 2.0 * b[1] + c[1]);
        let n = (1.0 + (bend * 3.0).sqrt()).min(24.0) as usize;
        let mut from = a;
        for i in 1..=n {
            let t = i as f32 / n as f32;
            let u = 1.0 - t;
            let to = [0, 1].map(|k| u * u * a[k] + 2.0 * u * t * b[k] + t * t * c[k]);
            self.line(from, to);
            from = to;
        }
    }

    /// The closed shape through `points`.
    pub fn shape(&mut self, points: &[[f32; 2]]) {
        for i in 0..points.len() {
            self.line(points[i], points[(i + 1) % points.len()]);
        }
    }

    /// A stroke `width` thick along `points`, its ends and joints round, as shapes of their own: the coverage of what
    /// overlaps is cut at 1.
    pub fn stroke(&mut self, points: &[[f32; 2]], width: f32, closed: bool) {
        let n = points.len();
        let pairs = if closed { n } else { n.saturating_sub(1) };
        let mut one = vec![0.0f32; self.w * self.h];
        for i in 0..pairs {
            let (a, b) = (points[i], points[(i + 1) % n]);
            for y in 0..self.h {
                for x in 0..self.w {
                    let p = [x as f32 + 0.5, y as f32 + 0.5];
                    let d = crate::soft::segment(p, a, b) - width / 2.0;
                    let v = (0.5 - d).clamp(0.0, 1.0);
                    let o = &mut one[y * self.w + x];
                    *o = o.max(v);
                }
            }
        }
        // As differences, so that the running sum gives them back.
        for y in 0..self.h {
            let mut before = 0.0;
            for x in 0..self.w {
                let v = one[y * self.w + x];
                self.area[y * self.w + x] += v - before;
                before = v;
            }
        }
    }

    /// The share of each pixel inside, 0 to 1.
    pub fn done(self) -> Vec<f32> {
        let mut out = vec![0.0; self.w * self.h];
        for y in 0..self.h {
            let mut sum = 0.0;
            for x in 0..self.w {
                sum += self.area[y * self.w + x];
                out[y * self.w + x] = sum.abs().min(1.0);
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_square_off_the_grid_covers_its_area() {
        let mut o = Outline::new(8, 6);
        o.shape(&[[1.25, 1.5], [5.5, 1.5], [5.5, 4.0], [1.25, 4.0]]);
        let c = o.done();
        let sum: f32 = c.iter().sum();
        assert!((sum - 4.25 * 2.5).abs() < 1e-3, "{sum}");
        assert!((c[2 * 8 + 3] - 1.0).abs() < 1e-5);
        assert!((c[8 + 3] - 0.5).abs() < 1e-5);
        assert!((c[2 * 8 + 1] - 0.75).abs() < 1e-5);
        assert_eq!(c[2 * 8 + 6], 0.0);
    }

    #[test]
    fn a_slanted_shape_and_a_disc_cover_their_areas() {
        let mut o = Outline::new(40, 40);
        o.shape(&[[3.3, 2.1], [36.2, 9.7], [17.9, 35.4]]);
        let want = ((36.2f32 - 3.3) * (35.4 - 2.1) - (17.9 - 3.3) * (9.7 - 2.1)).abs() / 2.0;
        let sum: f32 = o.done().iter().sum();
        assert!((sum - want).abs() < 0.05, "{sum} for {want}");
        let mut o = Outline::new(40, 40);
        let k = std::f32::consts::FRAC_PI_4;
        let at = |i: f32, r: f32| [20.0 + r * (i * k).cos(), 20.0 + r * (i * k).sin()];
        let r = 15.0f32;
        for i in 0..8 {
            let i = i as f32;
            o.quad(at(i, r), at(i + 0.5, r / (k / 2.0).cos()), at(i + 1.0, r));
        }
        let sum: f32 = o.done().iter().sum();
        let want = std::f32::consts::PI * r * r;
        assert!((sum - want).abs() < want * 0.005, "{sum} for {want}");
    }

    #[test]
    fn what_leaves_the_picture_is_cut() {
        let mut o = Outline::new(4, 4);
        o.shape(&[[-3.0, -3.0], [9.0, -3.0], [9.0, 9.0], [-3.0, 9.0]]);
        assert!(o.done().iter().all(|v| (v - 1.0).abs() < 1e-5));
    }
}
