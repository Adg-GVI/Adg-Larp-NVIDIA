//! The icons: strokes and shapes of our own on a grid of 24, drawn at the size asked for.

use crate::raster::Outline;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Icon {
    Check,
    Cross,
    Left,
    Right,
    Up,
    Down,
    Play,
    Restart,
    Undo,
    Power,
    Gamepad,
    Keyboard,
    Mouse,
    Screen,
    Flask,
    Puzzle,
    Gauge,
    Music,
    Eye,
    Wrench,
    Info,
    Warning,
    Lock,
    Clock,
    Palm,
    Star,
    Plus,
}

pub const ALL: [Icon; 27] = [
    Icon::Check,
    Icon::Cross,
    Icon::Left,
    Icon::Right,
    Icon::Up,
    Icon::Down,
    Icon::Play,
    Icon::Restart,
    Icon::Undo,
    Icon::Power,
    Icon::Gamepad,
    Icon::Keyboard,
    Icon::Mouse,
    Icon::Screen,
    Icon::Flask,
    Icon::Puzzle,
    Icon::Gauge,
    Icon::Music,
    Icon::Eye,
    Icon::Wrench,
    Icon::Info,
    Icon::Warning,
    Icon::Lock,
    Icon::Clock,
    Icon::Palm,
    Icon::Star,
    Icon::Plus,
];

/// The points of an arc around `c`, from angle `from` to `to` in turns, clockwise from the right.
fn arc(c: [f32; 2], r: [f32; 2], from: f32, to: f32) -> Vec<[f32; 2]> {
    let n = ((to - from).abs() * 32.0).ceil().max(2.0) as usize;
    (0..=n)
        .map(|i| {
            let a = (from + (to - from) * i as f32 / n as f32) * std::f32::consts::TAU;
            [c[0] + r[0] * a.cos(), c[1] + r[1] * a.sin()]
        })
        .collect()
}

/// A rounded box's rim.
fn round(x0: f32, y0: f32, x1: f32, y1: f32, r: f32) -> Vec<[f32; 2]> {
    let mut p = arc([x1 - r, y1 - r], [r, r], 0.0, 0.25);
    p.extend(arc([x0 + r, y1 - r], [r, r], 0.25, 0.5));
    p.extend(arc([x0 + r, y0 + r], [r, r], 0.5, 0.75));
    p.extend(arc([x1 - r, y0 + r], [r, r], 0.75, 1.0));
    p
}

#[derive(Default)]
struct Parts {
    /// Points, whether they close, how thick.
    strokes: Vec<(Vec<[f32; 2]>, bool, f32)>,
    fills: Vec<Vec<[f32; 2]>>,
}

fn parts(icon: Icon) -> Parts {
    let mut p = Parts::default();
    let mut open = |points: Vec<[f32; 2]>| p.strokes.push((points, false, 2.0));
    match icon {
        Icon::Check => open(vec![[5.0, 12.5], [10.0, 17.5], [19.5, 7.0]]),
        Icon::Cross => {
            open(vec![[6.0, 6.0], [18.0, 18.0]]);
            open(vec![[18.0, 6.0], [6.0, 18.0]]);
        }
        Icon::Left => open(vec![[14.5, 5.5], [8.0, 12.0], [14.5, 18.5]]),
        Icon::Right => open(vec![[9.5, 5.5], [16.0, 12.0], [9.5, 18.5]]),
        Icon::Up => open(vec![[5.5, 14.5], [12.0, 8.0], [18.5, 14.5]]),
        Icon::Down => open(vec![[5.5, 9.5], [12.0, 16.0], [18.5, 9.5]]),
        Icon::Play => p.fills.push(vec![[7.0, 4.5], [20.0, 12.0], [7.0, 19.5]]),
        Icon::Restart => {
            open(arc([12.0, 12.5], [7.5, 7.5], -0.12, 0.68));
            p.fills.push(vec![[14.2, 9.4], [21.0, 9.4], [19.6, 2.9]]);
        }
        Icon::Undo => {
            open(vec![[4.5, 9.0], [14.5, 9.0]]);
            open(arc([14.5, 14.0], [5.0, 5.0], -0.25, 0.25));
            open(vec![[14.5, 19.0], [8.0, 19.0]]);
            open(vec![[8.5, 4.8], [4.3, 9.0], [8.5, 13.2]]);
        }
        Icon::Power => {
            open(vec![[12.0, 3.5], [12.0, 11.5]]);
            open(arc([12.0, 13.0], [7.8, 7.8], -0.14, 0.64));
        }
        Icon::Gamepad => {
            let mut body = arc([6.8, 13.0], [4.6, 5.6], 0.25, 0.72);
            body.extend(arc([17.2, 13.0], [4.6, 5.6], 0.78, 1.25));
            body.push([14.6, 15.6]);
            body.push([9.4, 15.6]);
            p.strokes.push((body, true, 1.8));
            p.strokes.push((vec![[7.0, 10.0], [7.0, 13.6]], false, 1.6));
            p.strokes.push((vec![[5.2, 11.8], [8.8, 11.8]], false, 1.6));
            p.strokes.push((vec![[16.2, 13.0], [16.2, 13.01]], false, 2.2));
            p.strokes.push((vec![[18.4, 10.6], [18.4, 10.61]], false, 2.2));
        }
        Icon::Keyboard => {
            p.strokes.push((round(2.5, 6.0, 21.5, 18.0, 2.4), true, 1.8));
            for x in [6.2, 9.1, 12.0, 14.9, 17.8] {
                p.strokes.push((vec![[x, 10.2], [x, 10.21]], false, 1.9));
            }
            p.strokes.push((vec![[8.0, 14.3], [16.0, 14.3]], false, 1.9));
        }
        Icon::Mouse => {
            p.strokes.push((round(6.5, 3.0, 17.5, 21.0, 5.5), true, 1.8));
            p.strokes.push((vec![[12.0, 6.8], [12.0, 9.8]], false, 2.0));
        }
        Icon::Screen => {
            p.strokes.push((round(2.8, 4.0, 21.2, 16.6, 2.0), true, 1.8));
            p.strokes.push((vec![[8.2, 20.4], [15.8, 20.4]], false, 1.8));
            p.strokes.push((vec![[12.0, 16.8], [12.0, 20.2]], false, 1.8));
        }
        Icon::Flask => {
            p.strokes.push((vec![[9.6, 3.2], [9.6, 9.0], [4.4, 18.4], [5.6, 20.6], [18.4, 20.6], [19.6, 18.4], [14.4, 9.0], [14.4, 3.2]], false, 1.8));
            p.strokes.push((vec![[8.0, 3.2], [16.0, 3.2]], false, 1.8));
            p.fills.push(vec![[7.7, 14.6], [16.3, 14.6], [18.6, 18.8], [17.9, 19.8], [6.1, 19.8], [5.4, 18.8]]);
        }
        Icon::Puzzle => {
            let mut body = vec![[3.6, 8.0], [8.4, 8.0]];
            body.extend(arc([11.0, 5.8], [2.6, 2.6], 0.36, 1.14));
            body.extend([[13.6, 8.0], [17.6, 8.0], [17.6, 12.0]]);
            body.extend(arc([19.0, 14.6], [2.6, 2.6], 0.62, 1.38));
            body.extend([[17.6, 17.2], [17.6, 21.0], [3.6, 21.0]]);
            p.strokes.push((body, true, 1.8));
        }
        Icon::Gauge => {
            p.strokes.push((arc([12.0, 14.0], [9.0, 9.0], 0.44, 1.06), false, 1.9));
            p.strokes.push((vec![[12.0, 14.0], [16.4, 9.2]], false, 2.0));
            p.strokes.push((vec![[12.0, 14.0], [12.0, 14.01]], false, 3.6));
        }
        Icon::Music => {
            p.strokes.push((vec![[9.0, 17.0], [9.0, 5.6], [19.0, 3.6], [19.0, 15.0]], false, 1.9));
            p.fills.push(arc([6.6, 17.4], [3.2, 2.6], 0.0, 1.0));
            p.fills.push(arc([16.6, 15.4], [3.2, 2.6], 0.0, 1.0));
        }
        Icon::Eye => {
            let mut lid = arc([12.0, 18.4], [12.0, 12.0], 0.595, 0.905);
            lid.extend(arc([12.0, 5.6], [12.0, 12.0], 0.095, 0.405));
            p.strokes.push((lid, true, 1.8));
            p.strokes.push((arc([12.0, 12.0], [2.7, 2.7], 0.0, 1.0), true, 1.9));
        }
        Icon::Wrench => {
            p.strokes.push((vec![[5.4, 18.6], [13.2, 10.8]], false, 3.2));
            p.strokes.push((arc([16.2, 7.8], [4.2, 4.2], -0.02, 0.77), false, 2.4));
        }
        Icon::Info => {
            p.strokes.push((arc([12.0, 12.0], [9.0, 9.0], 0.0, 1.0), true, 1.8));
            p.strokes.push((vec![[12.0, 11.2], [12.0, 16.4]], false, 2.0));
            p.strokes.push((vec![[12.0, 7.7], [12.0, 7.71]], false, 2.4));
        }
        Icon::Warning => {
            p.strokes.push((vec![[12.0, 3.6], [21.4, 19.8], [2.6, 19.8]], true, 1.9));
            p.strokes.push((vec![[12.0, 9.8], [12.0, 14.0]], false, 2.0));
            p.strokes.push((vec![[12.0, 16.9], [12.0, 16.91]], false, 2.3));
        }
        Icon::Lock => {
            p.strokes.push((round(5.0, 10.6, 19.0, 20.6, 2.2), true, 1.9));
            let mut bow = vec![[8.0, 10.4]];
            bow.extend(arc([12.0, 7.6], [4.0, 4.2], 0.5, 1.0));
            bow.push([16.0, 10.4]);
            p.strokes.push((bow, false, 1.9));
        }
        Icon::Clock => {
            p.strokes.push((arc([12.0, 12.0], [9.0, 9.0], 0.0, 1.0), true, 1.8));
            p.strokes.push((vec![[12.0, 6.8], [12.0, 12.2], [15.8, 14.2]], false, 1.9));
        }
        Icon::Star => {
            let point = |i: usize| {
                let (r, a) = (if i % 2 == 0 { 9.6 } else { 4.3 }, (i as f32 / 10.0 - 0.25) * std::f32::consts::TAU);
                [12.0 + r * a.cos(), 12.8 + r * a.sin()]
            };
            p.strokes.push(((0..10).map(point).collect(), true, 1.8));
        }
        Icon::Plus => {
            p.strokes.push((arc([12.0, 12.0], [9.0, 9.0], 0.0, 1.0), true, 1.8));
            p.strokes.push((vec![[12.0, 7.6], [12.0, 16.4]], false, 2.0));
            p.strokes.push((vec![[7.6, 12.0], [16.4, 12.0]], false, 2.0));
        }
        Icon::Palm => {
            p.strokes.push((vec![[13.0, 21.4], [12.2, 16.0], [12.6, 9.4]], false, 1.9));
            for (to, over) in [([3.4, 10.4], [6.6, 5.2]), ([21.6, 10.8], [18.4, 5.2]), ([6.4, 3.6], [10.4, 4.0]), ([18.8, 3.4], [14.8, 4.0]), ([5.8, 14.6], [7.6, 9.6])] {
                let from = [12.6, 8.8];
                let curve = (0..=8).map(|i| {
                    let t = i as f32 / 8.0;
                    let u = 1.0 - t;
                    [0, 1].map(|k| u * u * from[k] + 2.0 * u * t * over[k] + t * t * to[k])
                });
                p.strokes.push((curve.collect(), false, 1.9));
            }
        }
    }
    p
}

/// The icon's coverage, `n` pixels square.
pub(crate) fn cover(icon: Icon, n: usize) -> Vec<f32> {
    let k = n as f32 / 24.0;
    let to = |points: &[[f32; 2]]| points.iter().map(|p| [p[0] * k, p[1] * k]).collect::<Vec<_>>();
    let parts = parts(icon);
    let mut all = vec![0.0f32; n * n];
    let mut over = |one: Vec<f32>| all.iter_mut().zip(one).for_each(|(a, b)| *a = a.max(b));
    for (points, closed, width) in &parts.strokes {
        let mut o = Outline::new(n, n);
        o.stroke(&to(points), (width * k).max(1.0), *closed);
        over(o.done());
    }
    for points in &parts.fills {
        let mut o = Outline::new(n, n);
        o.shape(&to(points));
        over(o.done());
    }
    all
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_icon_draws_something_within_its_box() {
        for icon in ALL {
            for p in parts(icon).strokes.iter().flat_map(|s| &s.0).chain(parts(icon).fills.iter().flatten()) {
                assert!(p.iter().all(|v| (0.8..=23.2).contains(v)), "{icon:?}: {p:?}");
            }
            let c = cover(icon, 24);
            let sum: f32 = c.iter().sum();
            assert!(sum > 12.0 && c.iter().all(|v| (0.0..=1.0).contains(v)), "{icon:?}: {sum}");
        }
    }
}
