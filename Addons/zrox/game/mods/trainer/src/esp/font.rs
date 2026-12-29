//! A small stroke font for the ESP labels: the overlay movie only draws lines, so text is sent as the
//! lines of its letters. Capitals, digits and a few signs on a 4 x 6 grid (lower case is drawn in
//! capitals, anything else as `?`).

use alloc::vec::Vec;

use super::draw::Pt;

/// Grid units a character takes across (4 for the letter, 1 gap).
const ADVANCE: f32 = 5.0;
const HEIGHT: f32 = 6.0;

/// The strokes of a character: polylines of `x,y` grid points (y down), `|` between polylines.
fn glyph(c: char) -> Option<&'static str> {
    Some(match c.to_ascii_uppercase() {
        'A' => "0,6 0,2 2,0 4,2 4,6|0,4 4,4",
        'B' => "0,0 0,6 3,6 4,5 4,4 3,3 0,3|0,0 3,0 4,1 4,2 3,3",
        'C' => "4,0 1,0 0,1 0,5 1,6 4,6",
        'D' => "0,0 0,6 3,6 4,5 4,1 3,0 0,0",
        'E' => "4,0 0,0 0,6 4,6|0,3 3,3",
        'F' => "4,0 0,0 0,6|0,3 3,3",
        'G' => "4,1 3,0 1,0 0,1 0,5 1,6 3,6 4,5 4,3 2,3",
        'H' => "0,0 0,6|4,0 4,6|0,3 4,3",
        'I' => "1,0 3,0|2,0 2,6|1,6 3,6",
        'J' => "4,0 4,5 3,6 1,6 0,5",
        'K' => "0,0 0,6|4,0 0,4|1,3 4,6",
        'L' => "0,0 0,6 4,6",
        'M' => "0,6 0,0 2,3 4,0 4,6",
        'N' => "0,6 0,0 4,6 4,0",
        'O' => "1,0 3,0 4,1 4,5 3,6 1,6 0,5 0,1 1,0",
        'P' => "0,6 0,0 3,0 4,1 4,2 3,3 0,3",
        'Q' => "1,0 3,0 4,1 4,5 3,6 1,6 0,5 0,1 1,0|2,4 4,6",
        'R' => "0,6 0,0 3,0 4,1 4,2 3,3 0,3|2,3 4,6",
        'S' => "4,1 3,0 1,0 0,1 0,2 1,3 3,3 4,4 4,5 3,6 1,6 0,5",
        'T' => "0,0 4,0|2,0 2,6",
        'U' => "0,0 0,5 1,6 3,6 4,5 4,0",
        'V' => "0,0 2,6 4,0",
        'W' => "0,0 1,6 2,3 3,6 4,0",
        'X' => "0,0 4,6|4,0 0,6",
        'Y' => "0,0 2,3 4,0|2,3 2,6",
        'Z' => "0,0 4,0 0,6 4,6",
        '0' => "1,0 3,0 4,1 4,5 3,6 1,6 0,5 0,1 1,0|0,5 4,1",
        '1' => "1,1 2,0 2,6|1,6 3,6",
        '2' => "0,1 1,0 3,0 4,1 4,2 0,6 4,6",
        '3' => "0,1 1,0 3,0 4,1 4,2 3,3 4,4 4,5 3,6 1,6 0,5|1,3 3,3",
        '4' => "3,6 3,0 0,4 4,4",
        '5' => "4,0 0,0 0,3 3,3 4,4 4,5 3,6 0,6",
        '6' => "3,0 1,0 0,1 0,5 1,6 3,6 4,5 4,4 3,3 0,3",
        '7' => "0,0 4,0 1,6",
        '8' => "1,0 3,0 4,1 4,2 3,3 1,3 0,2 0,1 1,0|1,3 0,4 0,5 1,6 3,6 4,5 4,4 3,3",
        '9' => "4,3 1,3 0,2 0,1 1,0 3,0 4,1 4,5 3,6 1,6",
        '.' => "2,5 2,6",
        ',' => "2,5 1,7",
        '-' => "1,3 3,3",
        '+' => "2,1 2,5|0,3 4,3",
        '%' => "0,6 4,0|0,0 0,1|4,5 4,6",
        '/' => "0,6 4,0",
        ':' => "2,1 2,2|2,4 2,5",
        '(' => "2,0 1,1 1,5 2,6",
        ')' => "2,0 3,1 3,5 2,6",
        '\'' => "2,0 2,2",
        '&' => "4,6 1,2 1,1 2,0 3,1 3,2 0,4 0,5 1,6 2,6 4,4",
        '#' => "1,0 1,6|3,0 3,6|0,2 4,2|0,4 4,4",
        '?' => "0,1 1,0 3,0 4,1 4,2 2,3 2,4|2,5 2,6",
        ' ' => "",
        _ => return None,
    })
}

/// Width of `text` in pixels at `unit` pixels per grid unit (no trailing gap).
pub fn width(text: &str, unit: f32) -> f32 {
    let n = text.chars().count();
    if n == 0 {
        0.0
    } else {
        (n as f32 * ADVANCE - 1.0) * unit
    }
}

pub fn height(unit: f32) -> f32 {
    HEIGHT * unit
}

/// The polylines of `text` with its top left at `x`, `y`.
pub fn strokes(text: &str, x: f32, y: f32, unit: f32) -> Vec<Vec<Pt>> {
    let mut out = Vec::new();
    for (i, c) in text.chars().enumerate() {
        let g = glyph(c).or_else(|| glyph('?')).unwrap_or("");
        let ox = x + i as f32 * ADVANCE * unit;
        for stroke in g.split('|').filter(|s| !s.is_empty()) {
            let pts: Vec<Pt> = stroke
                .split(' ')
                .filter_map(|p| {
                    let (a, b) = p.split_once(',')?;
                    Some(Pt::new(ox + a.parse::<f32>().ok()? * unit, y + b.parse::<f32>().ok()? * unit))
                })
                .collect();
            if pts.len() >= 2 {
                out.push(pts);
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_glyph_parses_inside_its_cell() {
        for c in ('A'..='Z').chain('0'..='9').chain(".,-+%/:()'&#?".chars()) {
            let g = glyph(c).unwrap();
            for stroke in g.split('|') {
                let pts: Vec<&str> = stroke.split(' ').collect();
                assert!(pts.len() >= 2, "{c}: {stroke}");
                for p in pts {
                    let (a, b) = p.split_once(',').unwrap();
                    let (a, b): (f32, f32) = (a.parse().unwrap(), b.parse().unwrap());
                    assert!((0.0..=4.0).contains(&a) && (0.0..=7.0).contains(&b), "{c}: {p}");
                }
            }
        }
    }

    #[test]
    fn text_lays_out_left_to_right() {
        assert_eq!(width("", 2.0), 0.0);
        assert_eq!(width("AB", 2.0), 18.0);
        let s = strokes("H1", 10.0, 20.0, 2.0);
        assert_eq!(s.len(), 5);
        assert_eq!(s[0], [Pt::new(10.0, 20.0), Pt::new(10.0, 32.0)]);
        assert_eq!(s[3][0], Pt::new(22.0, 22.0)); // the 1 starts one advance (10 px) on
        // Lower case as capitals, unknown characters as '?', spaces only move on.
        assert_eq!(strokes("a", 0.0, 0.0, 1.0), strokes("A", 0.0, 0.0, 1.0));
        assert_eq!(strokes("é", 0.0, 0.0, 1.0), strokes("?", 0.0, 0.0, 1.0));
        assert!(strokes("  ", 0.0, 0.0, 1.0).is_empty());
    }
}
