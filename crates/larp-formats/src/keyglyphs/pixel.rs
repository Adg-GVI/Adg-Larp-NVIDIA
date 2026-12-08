//! The built-in fallback font's pixels: a 5x7 font, and a tracer that
//! turns pixels into outlines.

use std::collections::HashMap;

/// A glyph's seven rows, the leftmost of five pixels in bit 4.
pub(super) fn rows(c: char) -> Option<[u16; 7]> {
    Some(match c {
        'A' => [0x0E, 0x11, 0x11, 0x11, 0x1F, 0x11, 0x11],
        'B' => [0x1E, 0x11, 0x11, 0x1E, 0x11, 0x11, 0x1E],
        'C' => [0x0E, 0x11, 0x10, 0x10, 0x10, 0x11, 0x0E],
        'D' => [0x1C, 0x12, 0x11, 0x11, 0x11, 0x12, 0x1C],
        'E' => [0x1F, 0x10, 0x10, 0x1E, 0x10, 0x10, 0x1F],
        'F' => [0x1F, 0x10, 0x10, 0x1E, 0x10, 0x10, 0x10],
        'G' => [0x0E, 0x11, 0x10, 0x17, 0x11, 0x11, 0x0F],
        'H' => [0x11, 0x11, 0x11, 0x1F, 0x11, 0x11, 0x11],
        'I' => [0x0E, 0x04, 0x04, 0x04, 0x04, 0x04, 0x0E],
        'J' => [0x07, 0x02, 0x02, 0x02, 0x02, 0x12, 0x0C],
        'K' => [0x11, 0x12, 0x14, 0x18, 0x14, 0x12, 0x11],
        'L' => [0x10, 0x10, 0x10, 0x10, 0x10, 0x10, 0x1F],
        'M' => [0x11, 0x1B, 0x15, 0x15, 0x11, 0x11, 0x11],
        'N' => [0x11, 0x11, 0x19, 0x15, 0x13, 0x11, 0x11],
        'O' => [0x0E, 0x11, 0x11, 0x11, 0x11, 0x11, 0x0E],
        'P' => [0x1E, 0x11, 0x11, 0x1E, 0x10, 0x10, 0x10],
        'Q' => [0x0E, 0x11, 0x11, 0x11, 0x15, 0x12, 0x0D],
        'R' => [0x1E, 0x11, 0x11, 0x1E, 0x14, 0x12, 0x11],
        'S' => [0x0F, 0x10, 0x10, 0x0E, 0x01, 0x01, 0x1E],
        'T' => [0x1F, 0x04, 0x04, 0x04, 0x04, 0x04, 0x04],
        'U' => [0x11, 0x11, 0x11, 0x11, 0x11, 0x11, 0x0E],
        'V' => [0x11, 0x11, 0x11, 0x11, 0x11, 0x0A, 0x04],
        'W' => [0x11, 0x11, 0x11, 0x15, 0x15, 0x15, 0x0A],
        'X' => [0x11, 0x11, 0x0A, 0x04, 0x0A, 0x11, 0x11],
        'Y' => [0x11, 0x11, 0x11, 0x0A, 0x04, 0x04, 0x04],
        'Z' => [0x1F, 0x01, 0x02, 0x04, 0x08, 0x10, 0x1F],
        '0' => [0x0E, 0x11, 0x13, 0x15, 0x19, 0x11, 0x0E],
        '1' => [0x04, 0x0C, 0x04, 0x04, 0x04, 0x04, 0x0E],
        '2' => [0x0E, 0x11, 0x01, 0x02, 0x04, 0x08, 0x1F],
        '3' => [0x1F, 0x02, 0x04, 0x02, 0x01, 0x11, 0x0E],
        '4' => [0x02, 0x06, 0x0A, 0x12, 0x1F, 0x02, 0x02],
        '5' => [0x1F, 0x10, 0x1E, 0x01, 0x01, 0x11, 0x0E],
        '6' => [0x06, 0x08, 0x10, 0x1E, 0x11, 0x11, 0x0E],
        '7' => [0x1F, 0x01, 0x02, 0x04, 0x08, 0x08, 0x08],
        '8' => [0x0E, 0x11, 0x11, 0x0E, 0x11, 0x11, 0x0E],
        '9' => [0x0E, 0x11, 0x11, 0x0F, 0x01, 0x02, 0x0C],
        '/' => [0x01, 0x01, 0x02, 0x04, 0x08, 0x10, 0x10],
        '-' => [0x00, 0x00, 0x00, 0x1F, 0x00, 0x00, 0x00],
        '+' => [0x00, 0x04, 0x04, 0x1F, 0x04, 0x04, 0x00],
        '?' => [0x0E, 0x11, 0x01, 0x02, 0x04, 0x00, 0x04],
        '`' => [0x08, 0x04, 0x02, 0x00, 0x00, 0x00, 0x00],
        '=' => [0x00, 0x00, 0x1F, 0x00, 0x1F, 0x00, 0x00],
        '[' => [0x0E, 0x08, 0x08, 0x08, 0x08, 0x08, 0x0E],
        ']' => [0x0E, 0x02, 0x02, 0x02, 0x02, 0x02, 0x0E],
        ';' => [0x00, 0x0C, 0x0C, 0x00, 0x0C, 0x04, 0x08],
        '\'' => [0x0C, 0x04, 0x08, 0x00, 0x00, 0x00, 0x00],
        ',' => [0x00, 0x00, 0x00, 0x00, 0x0C, 0x04, 0x08],
        '.' => [0x00, 0x00, 0x00, 0x00, 0x00, 0x0C, 0x0C],
        '\\' => [0x10, 0x10, 0x08, 0x04, 0x02, 0x01, 0x01],
        _ => return None,
    })
}

/// A glyph's pixels: width 5, seven rows.
pub(super) fn bitmap(rows: &[u16; 7]) -> (u32, Vec<bool>) {
    let mut px = vec![false; 5 * 7];
    for (y, row) in rows.iter().enumerate() {
        for x in 0..5 {
            px[y * 5 + x] = row >> (4 - x) & 1 != 0;
        }
    }
    (5, px)
}

/// The outlines of a pixel grid's ink, in pixel corners: closed loops,
/// ink on the right going along (y down), so outer loops run clockwise on
/// screen and holes the other way. Straight runs are one edge; where two
/// pixels touch at a corner only, the loops touch there and do not cross.
pub(super) fn trace(width: u32, height: u32, px: &[bool]) -> Vec<Vec<(i32, i32)>> {
    let ink = |x: i32, y: i32| {
        x >= 0
            && y >= 0
            && (x as u32) < width
            && (y as u32) < height
            && px[(y as u32 * width + x as u32) as usize]
    };
    // Unit edges, from a corner, as directions 0 east, 1 south, 2 west, 3 north.
    let mut out: HashMap<(i32, i32), Vec<u8>> = HashMap::new();
    for y in 0..height as i32 {
        for x in 0..width as i32 {
            if !ink(x, y) {
                continue;
            }
            if !ink(x, y - 1) {
                out.entry((x, y)).or_default().push(0);
            }
            if !ink(x + 1, y) {
                out.entry((x + 1, y)).or_default().push(1);
            }
            if !ink(x, y + 1) {
                out.entry((x + 1, y + 1)).or_default().push(2);
            }
            if !ink(x - 1, y) {
                out.entry((x, y + 1)).or_default().push(3);
            }
        }
    }
    let step = |(x, y): (i32, i32), d: u8| match d {
        0 => (x + 1, y),
        1 => (x, y + 1),
        2 => (x - 1, y),
        _ => (x, y - 1),
    };
    let mut starts: Vec<(i32, i32)> = out.keys().copied().collect();
    starts.sort_by_key(|&(x, y)| (y, x));
    let mut loops = Vec::new();
    for start in starts {
        while let Some(&first) = out.get(&start).and_then(|v| v.first()) {
            take(&mut out, start, first);
            let mut points = vec![start];
            let mut at = step(start, first);
            let mut dir = first;
            while at != start {
                // Of the ways on from here, the sharpest right turn: keeps
                // a loop to its own pixels where two touch at a corner.
                let ways = out.get(&at).cloned().unwrap_or_default();
                let Some(&next) = [(dir + 1) % 4, dir, (dir + 3) % 4]
                    .iter()
                    .find(|d| ways.contains(d))
                else {
                    break;
                };
                take(&mut out, at, next);
                if next != dir {
                    points.push(at);
                }
                dir = next;
                at = step(at, next);
            }
            if points.len() >= 4 {
                loops.push(points);
            }
        }
    }
    loops
}

fn take(out: &mut HashMap<(i32, i32), Vec<u8>>, at: (i32, i32), d: u8) {
    if let Some(v) = out.get_mut(&at) {
        if let Some(i) = v.iter().position(|&x| x == d) {
            v.remove(i);
        }
        if v.is_empty() {
            out.remove(&at);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Ink area from the loops (shoelace, y down: clockwise positive) is
    /// the number of ink pixels; every loop is closed and axis-aligned.
    #[test]
    fn traced_loops_cover_the_ink() {
        for c in "WSXZ8B?".chars() {
            let r = rows(c).expect("glyph");
            let (w, px) = bitmap(&r);
            let loops = trace(w, 7, &px);
            let mut area = 0i64;
            for l in &loops {
                for (i, a) in l.iter().enumerate() {
                    let b = l[(i + 1) % l.len()];
                    assert!(a.0 == b.0 || a.1 == b.1, "{c}: diagonal edge");
                    area += i64::from(a.0) * i64::from(b.1) - i64::from(b.0) * i64::from(a.1);
                }
            }
            let ink = px.iter().filter(|&&p| p).count() as i64;
            assert_eq!(area / 2, ink, "{c}");
        }
    }
}
