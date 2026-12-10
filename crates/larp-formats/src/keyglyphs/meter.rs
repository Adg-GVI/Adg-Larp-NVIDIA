//! The movie the trigger pressure meter is drawn with on the title's own
//! interface (crates/larp-controls `ui.rs`): its root class
//! `truekeys.Meter` has one method, `tk_draw(spec)`, which clears the root's
//! graphics and fills the polygons of `spec`, one a line:
//! `colour,alpha,M,x,y,x,y,...,M,x,y,...` (the colour 0xRRGGBB as a decimal
//! number, alpha 0-1, `M` starts a new contour; a line's contours are filled
//! together, even-odd, so letters keep their holes), in pixels of a 1920 x
//! 1080 stage. The layout is the caller's; the movie only draws.
//!
//! Ported from truekeys' `build_meter_movie.py` (MIT,
//! crates/larp-controls/LICENSE-MIT).

use super::abc::{Abc, Code, Definition};
use super::swf::{BitWriter, put_tag, rect};

const CLASS: &str = "truekeys.Meter";
const CHAIN: [&str; 7] = [
    "Object",
    "flash.events.EventDispatcher",
    "flash.display.DisplayObject",
    "flash.display.InteractiveObject",
    "flash.display.DisplayObjectContainer",
    "flash.display.Sprite",
    "flash.display.MovieClip",
];

/// The meter's movie, whole.
pub fn meter_movie() -> Vec<u8> {
    let mut tags = Vec::new();
    put_tag(&mut tags, 1000, &exporter_info("truekeys_meter"));
    put_tag(&mut tags, 69, &[0x08, 0, 0, 0]); // ActionScript 3
    put_tag(&mut tags, 86, b"\x01\0Scene1\0\0"); // one scene, no labels
    let mut code = b"\x01\0\0\0truekeys_meter\0".to_vec();
    code.extend(script());
    put_tag(&mut tags, 82, &code);
    let mut root = vec![1, 0, 0, 0];
    root.extend(CLASS.as_bytes());
    root.push(0);
    put_tag(&mut tags, 76, &root);
    put_tag(&mut tags, 1, &[]);
    put_tag(&mut tags, 0, &[]);
    movie(10, &tags)
}

/// Scaleform's exporter tag: version 4.1, no flags, its usual bitmaps.
pub(super) fn exporter_info(name: &str) -> Vec<u8> {
    let mut b = vec![0x01, 0x04, 0, 0, 0, 0, 0x0E, 0, 0, name.len() as u8];
    b.extend(name.as_bytes());
    b.push(0);
    b
}

/// A movie of one frame on a 1920 x 1080 stage, 30 a second.
pub(super) fn movie(version: u8, tags: &[u8]) -> Vec<u8> {
    let mut w = BitWriter::default();
    w.bytes.extend([b'G', b'F', b'X', version, 0, 0, 0, 0]);
    rect(&mut w, 0, 1920 * 20, 0, 1080 * 20);
    let mut out = w.bytes;
    out.extend([0, 30, 1, 0]);
    out.extend(tags);
    let len = (out.len() as u32).to_le_bytes();
    out[4..8].copy_from_slice(&len);
    out
}

fn script() -> Vec<u8> {
    let mut a = Abc::default();
    let depth = CHAIN.len() as u32;
    let (graphics, clear, split, length) = (a.name("graphics"), a.name("clear"), a.name("split"), a.name("length"));
    let (begin, go, line, end) = (a.name("beginFill"), a.name("moveTo"), a.name("lineTo"), a.name("endFill"));
    let item = a.index_name();
    let (newline, comma, contour) = (a.string("\n"), a.string(","), a.string("M"));

    // Locals: 1 spec, 2 graphics, 3 lines, 4 i, 5 parts, 6 j.
    let mut c = Code::default();
    // parts[j + n] as a number (n 0: no add).
    let number = |c: &mut Code, n: u8| {
        c.with(0x62, 5).with(0x62, 6);
        if n > 0 {
            c.op(&[0x24, n, 0xC5]);
        }
        c.with(0x66, item).op(&[0x75]);
    };
    c.op(&[0xD0, 0x30]);
    c.op(&[0xD0]).with(0x66, graphics).op(&[0xD6]);
    c.op(&[0xD2]).call(0x4F, clear, 0);
    c.op(&[0xD1]).with(0x2C, newline).call(0x46, split, 1).op(&[0xD7]);
    c.op(&[0x24, 0]).with(0x63, 4);
    c.branch(0x10, "lines");
    c.label("a line", true);
    c.op(&[0xD3]).with(0x62, 4).with(0x66, item);
    c.with(0x2C, comma).call(0x46, split, 1).with(0x63, 5);
    // Fewer than four parts: nothing to fill.
    c.with(0x62, 5).with(0x66, length).op(&[0x24, 4]).branch(0x15, "next line");
    c.op(&[0xD2]);
    c.with(0x62, 5).op(&[0x24, 0]).with(0x66, item).op(&[0x75]);
    c.with(0x62, 5).op(&[0x24, 1]).with(0x66, item).op(&[0x75]);
    c.call(0x4F, begin, 2);
    c.op(&[0x24, 2]).with(0x63, 6);
    c.branch(0x10, "points");
    c.label("a point", true);
    c.with(0x62, 5).with(0x62, 6).with(0x66, item);
    c.with(0x2C, contour).branch(0x14, "line to");
    c.op(&[0xD2]);
    number(&mut c, 1);
    number(&mut c, 2);
    c.call(0x4F, go, 2);
    c.with(0x62, 6).op(&[0x24, 3, 0xC5]).with(0x63, 6);
    c.branch(0x10, "points");
    c.label("line to", false);
    c.op(&[0xD2]);
    number(&mut c, 0);
    number(&mut c, 1);
    c.call(0x4F, line, 2);
    c.with(0x62, 6).op(&[0x24, 2, 0xC5]).with(0x63, 6);
    c.label("points", false);
    c.with(0x62, 6).op(&[0x24, 1, 0xC5]);
    c.with(0x62, 5).with(0x66, length).branch(0x15, "a point");
    c.op(&[0xD2]).call(0x4F, end, 0);
    c.label("next line", false);
    c.with(0x62, 4).op(&[0xC0]).with(0x63, 4);
    c.label("lines", false);
    c.with(0x62, 4).op(&[0xD3]).with(0x66, length).branch(0x15, "a line");
    c.op(&[0x47]);
    let draw = a.method(c.done(), 1, 8, 7, (depth + 3, depth + 4));
    let method = a.name("tk_draw");
    a.define(CLASS, &CHAIN, Definition { dynamic: true, methods: vec![(method, draw)], ..Definition::default() });
    a.bytes()
}

#[cfg(test)]
mod tests {
    use super::super::swf::{header_len, read_tags};
    use super::*;

    #[test]
    fn the_movie_reads_back() {
        let m = meter_movie();
        assert_eq!(&m[..4], b"GFX\x0A");
        assert_eq!(u32::from_le_bytes([m[4], m[5], m[6], m[7]]) as usize, m.len());
        let codes: Vec<u16> =
            read_tags(&m, header_len(&m).unwrap(), m.len()).unwrap().iter().map(|t| t.code).collect();
        assert_eq!(codes, [1000, 69, 86, 82, 76, 1, 0]);
    }
}
