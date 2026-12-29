//! The menu's own picture (docs/topics/ui.md "The menu"): the sun going down behind a shore with palms, all of shapes.

use std::f32::consts::FRAC_PI_2;

use crate::draw::Rect;
use crate::theme::*;
use crate::{Color, Draw, Fill};

/// Towers on the horizon: the middle, the width and the height, in the sun's radii from its middle.
const TOWERS: [[f32; 3]; 15] = [
    [-1.98, 0.17, 0.16],
    [-1.74, 0.12, 0.30],
    [-1.55, 0.20, 0.21],
    [-1.32, 0.13, 0.42],
    [-1.13, 0.22, 0.27],
    [-0.90, 0.14, 0.36],
    [-0.70, 0.20, 0.17],
    [0.58, 0.18, 0.15],
    [0.78, 0.13, 0.33],
    [0.95, 0.19, 0.23],
    [1.15, 0.12, 0.50],
    [1.33, 0.21, 0.31],
    [1.55, 0.14, 0.40],
    [1.76, 0.21, 0.20],
    [1.98, 0.15, 0.13],
];

/// The fronds of a palm: over where each bends and where it ends, in the palm's height from its crown.
const FRONDS: [[f32; 4]; 9] = [
    [-0.14, -0.03, -0.20, 0.25],
    [-0.27, -0.10, -0.38, 0.14],
    [-0.27, -0.23, -0.47, -0.05],
    [-0.13, -0.28, -0.30, -0.27],
    [0.05, -0.25, 0.10, -0.36],
    [0.20, -0.29, 0.36, -0.22],
    [0.29, -0.19, 0.47, 0.01],
    [0.25, -0.06, 0.35, 0.19],
    [0.10, -0.01, 0.13, 0.27],
];

fn curve(a: [f32; 2], b: [f32; 2], c: [f32; 2], t: f32) -> [f32; 2] {
    let u = 1.0 - t;
    [0, 1].map(|i| u * u * a[i] + 2.0 * u * t * b[i] + t * t * c[i])
}

/// A palm from `foot`, `tall` pixels high, its crown `lean` to the side, a frond of so many leaves to each side.
fn palm(d: &mut Draw, foot: [f32; 2], tall: f32, lean: f32, leaves: usize, color: Color) {
    let crown = [foot[0] + lean, foot[1] - tall];
    let bend = [foot[0] + lean * 0.1, foot[1] - tall * 0.6];
    let mut last = foot;
    for i in 1..=9 {
        let t = i as f32 / 9.0;
        let p = curve(foot, bend, crown, t);
        d.line(last, p, tall * (0.044 - 0.018 * t), color);
        last = p;
    }
    d.disc(crown, tall * 0.026, color);
    for f in FRONDS {
        let (over, end) = ([crown[0] + f[0] * tall, crown[1] + f[1] * tall], [crown[0] + f[2] * tall, crown[1] + f[3] * tall]);
        let mut last = crown;
        for i in 1..=leaves {
            let t = i as f32 / leaves as f32;
            let p = curve(crown, over, end, t);
            d.line(last, p, tall * (0.018 - 0.008 * t), color);
            // Its leaves hang from it, longest in the middle.
            let along = [p[0] - last[0], p[1] - last[1]];
            let long = along[0].hypot(along[1]).max(1e-3);
            let leaf = tall * 0.125 * (1.0 - (1.75 * t - 0.8).powi(2) * 0.85);
            for (hang, share) in [(0.62, 1.0), (-0.34, 0.5)] {
                let to = [along[0] / long * 0.8, along[1] / long * 0.8 + hang];
                let n = to[0].hypot(to[1]).max(1e-3);
                let to = [p[0] + to[0] / n * leaf * share, p[1] + to[1] / n * leaf * share];
                d.line(p, to, tall * 0.012, color);
            }
            last = p;
        }
    }
}

/// Fades out to both sides from the middle of `r`.
fn streak(d: &mut Draw, r: Rect, color: Color) {
    let mid = ((r.x0 + r.x1) / 2.0).round();
    d.rect(Rect::new(r.x0, r.y0, mid, r.y1), 0.0, Fill::Across(color.alpha(0.0), color, 0.0));
    d.rect(Rect::new(mid, r.y0, r.x1, r.y1), 0.0, Fill::Across(color, color.alpha(0.0), 0.0));
}

/// The sunset in the lower part of `r`, `high` pixels of it, on a ground of the colour `ground`; its light `lit` of the
/// whole, the shapes before it as dark as that asks for.
pub(super) fn sunset(d: &mut Draw, r: Rect, high: f32, ground: Color, lit: f32) {
    d.clip(r);
    let top = r.y1 - high;
    let mid = r.x0 + r.w() * 0.52;
    let horizon = (top + high * 0.77).round();
    let radius = high * 0.43;
    let sun = [mid, horizon - high * 0.24];
    let dark = ground.mix(NIGHT, 0.55 * lit);
    d.fade(lit);
    d.glow(Rect::new(mid - radius, sun[1] - radius, mid + radius, horizon), radius, high * 0.55, PINK.alpha(0.26));
    // The sun: whole above, cut below, the cuts wider towards the water.
    let light = Fill::Across(ORANGE.mix(YELLOW, 0.2).alpha(0.64), PINK.alpha(0.56), FRAC_PI_2);
    let mut y = sun[1] - radius - 1.0;
    let mut until = sun[1] + radius * 0.02;
    let mut gap = radius * 0.035;
    while y < horizon - radius * 0.05 {
        d.clip(Rect::new(mid - radius - 1.0, y.round(), mid + radius + 1.0, until.min(horizon).round()));
        d.disc(sun, radius, light);
        d.unclip();
        y = until + gap;
        until = y + (radius * 0.17 - gap * 0.9).max(radius * 0.04);
        gap *= 1.35;
    }
    d.unfade();
    for [x, w, h] in TOWERS {
        let (x, half) = (mid + x * radius, w * radius / 2.0);
        d.rect(Rect::new((x - half).round(), (horizon - h * radius).round(), (x + half).round(), horizon), 1.0, dark);
        if h > 0.3 {
            let mast = (radius * 0.016).max(1.0);
            d.rect(Rect::at((x - mast / 2.0).round(), (horizon - h * radius * 1.22).round(), mast, h * radius * 0.25), 0.0, dark);
        }
    }
    d.fade(lit);
    let wide = (r.w() * 0.48).min(radius * 2.9);
    streak(d, Rect::new(mid - wide, horizon, mid + wide, horizon + (high * 0.006).max(1.0).round()), CORAL.alpha(0.55));
    for i in 0..6 {
        let i = i as f32;
        let y = (horizon + high * (0.022 + 0.031 * i)).round();
        let half = radius * (0.92 - 0.13 * i);
        let color = ORANGE.mix(PINK, 0.3 + 0.12 * i).alpha(0.42 - 0.055 * i);
        streak(d, Rect::new(mid - half, y, mid + half, y + (high * 0.009).max(1.0).round()), color);
    }
    d.unfade();
    palm(d, [mid - radius * 1.62, r.y1 + high * 0.04], high * 0.80, high * 0.13, 15, dark);
    palm(d, [mid - radius * 1.98, r.y1 + high * 0.04], high * 0.58, -high * 0.08, 12, dark);
    palm(d, [mid + radius * 1.72, r.y1 + high * 0.04], high * 0.68, -high * 0.10, 14, dark);
    d.unclip();
}
