//! C3PORT (ours, not the author's): addresses of the 64 KiB pipe XOR modes on Series X
//! (`SW_64KB_R_X`, `_Z_X`, `_S_X`, `_D_X`), ported from our tree's
//! `crates/victory-formats/src/texture.rs` (`XorPattern`). Read from the console's layout
//! library (XG, Series X) by tiling patterns of element indices; the tests below hold XG's
//! hashes and spot offsets (`mcp__gdk__xg texel`). Docs: `docs/topics/core3-lessons.md`
//! "XOR textures".
//!
//! Off unless [`set_on`] says so (`LARP_XOR_TEXTURES=1`, `larp-gpu` `console.rs`): off, the
//! layouts are larp's own (the XOR modes unaddressed). Series S stays unaddressed.

use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering};

use super::Swizzle;

/// Whether the XOR modes are addressed (the switch).
static ON: AtomicBool = AtomicBool::new(false);
/// The console the XOR modes are addressed for: Series S differs (its pipes), and stays
/// unaddressed.
static SERIES_S: AtomicBool = AtomicBool::new(false);

/// Sets whether the XOR modes are addressed (before the title starts).
pub fn set_on(on: bool) {
    ON.store(on, Ordering::Relaxed);
}

/// Whether the XOR modes are addressed.
pub fn on() -> bool {
    ON.load(Ordering::Relaxed)
}

/// Sets the console the XOR modes are addressed for (before the title starts).
pub fn set_series_s(series_s: bool) {
    SERIES_S.store(series_s, Ordering::Relaxed);
}

/// `SW_64KB_R_X` on Series X: each of the 16 address bits inside a 64 KiB block as the XOR of
/// element coordinate bits, by log2 of the element size. Bits 8-12 and 15 take x and y bits
/// beyond the block too (7 and 8): the pipe and bank XOR. The blocks follow row by row.
const R_X_64KB_SERIES_X: [[&str; 16]; 5] = [
    [
        "x0", "x1", "x2", "x3", "y0", "y1", "y2", "y3", //
        "x7^y4^y7", "x4^y4", "x6^y5", "x5^y6", "x6^x8^y8", "y6", "x7", "x8^y7",
    ],
    [
        "", "x0", "x1", "x2", "y0", "y1", "y2", "x3", //
        "x7^y4^y7", "x4^y4", "x6^y5", "x5^y6", "x6^x8^y8", "y3", "y6", "x7^y7",
    ],
    [
        "", "", "x0", "x1", "y0", "y1", "x2", "y2", //
        "x7^y4^y7", "x4^y4", "x6^y5", "x5^y6", "x6^x8^y8", "x3", "y3", "x7^y6",
    ],
    [
        "", "", "", "x0", "y0", "x1", "x2", "y1", //
        "x7^y4^y7", "x4^y4", "x6^y5", "x5^y6", "x6^x8^y8", "y2", "x3", "x7^y3",
    ],
    [
        "", "", "", "", "x0", "y0", "x1", "y1", //
        "x7^y4^y7", "x4^y4", "x6^y5", "x5^y6", "x3^x8^y8", "x2", "y2", "x6^y3",
    ],
];

/// `SW_64KB_Z_X` (depth), Series X, elements of 1 to 8 bytes.
const Z_X_64KB_SERIES_X: [[&str; 16]; 4] = [
    [
        "x0", "y0", "x1", "y1", "x2", "y2", "x3", "y3", //
        "x7^y4^y7", "x4^y4", "x6^y5", "x5^y6", "x6^y6", "y6", "x7", "x8^y7",
    ],
    [
        "", "x0", "y0", "x1", "y1", "x2", "y2", "x3", //
        "x7^y4^y7", "x4^y4", "x6^y5", "x5^y6", "x6^y6", "y3", "y6", "x7^y7",
    ],
    [
        "", "", "x0", "y0", "x1", "y1", "x2", "y2", //
        "x7^y4^y7", "x4^y4", "x6^y5", "x5^y6", "x6^y6", "x3", "y3", "x7^y6",
    ],
    [
        "", "", "", "x0", "y0", "x1", "y1", "x2", //
        "x7^y4^y7", "x4^y4", "x6^y5", "x5^y6", "x6^y6", "y2", "x3", "x7^y3",
    ],
];

/// `SW_64KB_S_X` (standard), Series X.
const S_X_64KB_SERIES_X: [[&str; 16]; 5] = [
    [
        "x0", "x1", "x2", "x3", "y0", "y1", "y2", "y3", //
        "x8^y4", "x4^y8", "x7^y5", "x5^y7", "x6^y6", "x6", "y7", "x7",
    ],
    [
        "", "x0", "x1", "x2", "y0", "y1", "y2", "x3", //
        "x8^y3", "x4^y7", "x7^y4", "x5^y6", "x6^y5", "x6", "y6", "x7",
    ],
    [
        "", "", "x0", "x1", "y0", "y1", "y2", "x2", //
        "x7^y3", "x3^y7", "x6^y4", "x4^y6", "x5^y5", "x5", "y6", "x6",
    ],
    [
        "", "", "", "x0", "y0", "y1", "x1", "x2", //
        "x7^y2", "x3^y6", "x6^y3", "x4^y5", "x5^y4", "x5", "y5", "x6",
    ],
    [
        "", "", "", "", "y0", "y1", "x0", "x1", //
        "x6^y2", "x2^y6", "x5^y3", "x3^y5", "x4^y4", "x4", "y5", "x5",
    ],
];

/// `SW_64KB_D_X` (display), Series X.
const D_X_64KB_SERIES_X: [[&str; 16]; 5] = [
    [
        "x0", "x1", "x2", "y1", "y0", "y2", "x3", "y3", //
        "x8^y4", "x4^y8", "x7^y5", "x5^y7", "x6^y6", "x6", "y7", "x7",
    ],
    [
        "", "x0", "x1", "x2", "y0", "y1", "y2", "x3", //
        "x8^y3", "x4^y7", "x7^y4", "x5^y6", "x6^y5", "x6", "y6", "x7",
    ],
    [
        "", "", "x0", "x1", "y0", "y1", "x2", "y2", //
        "x7^y3", "x3^y7", "x6^y4", "x4^y6", "x5^y5", "x5", "y6", "x6",
    ],
    [
        "", "", "", "x0", "y0", "x1", "x2", "y1", //
        "x7^y2", "x3^y6", "x6^y3", "x4^y5", "x5^y4", "x5", "y5", "x6",
    ],
    [
        "", "", "", "", "x0", "y0", "x1", "y1", //
        "x6^y2", "x2^y6", "x5^y3", "x3^y5", "x4^y4", "x4", "y5", "x5",
    ],
];

/// The coordinate bits the equations read: 0 to 8.
const XOR_COORD_BITS: u32 = 9;

/// An XOR mode's address inside a block: `x[x % 512] ^ y[y % 512] ^ slice(s)`.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct XorPattern {
    x: Vec<u32>,
    y: Vec<u32>,
    /// Elements in x whose bytes follow each other in the block (a copy keeps them whole).
    pub(super) run: u32,
    /// The pipe XOR of array slice bits 0-2.
    slice: [u32; 3],
}

impl XorPattern {
    fn new(equation: &[&str; 16], slice: [u32; 3]) -> XorPattern {
        // Each address bit's coordinate bits, as masks.
        let masks: Vec<(u32, u32)> = equation
            .iter()
            .map(|terms| {
                terms
                    .split('^')
                    .filter(|t| !t.is_empty())
                    .fold((0, 0), |(x, y), t| {
                        let bit = 1u32 << t[1..].parse::<u32>().expect("a coordinate bit");
                        if t.starts_with('x') {
                            (x ^ bit, y)
                        } else {
                            (x, y ^ bit)
                        }
                    })
            })
            .collect();
        let spread = |axis: usize| -> Vec<u32> {
            (0..1u32 << XOR_COORD_BITS)
                .map(|c| {
                    masks.iter().enumerate().fold(0, |at, (a, m)| {
                        let mask = if axis == 0 { m.0 } else { m.1 };
                        at | ((mask & c).count_ones() & 1) << a
                    })
                })
                .collect()
        };
        let (x, y) = (spread(0), spread(1));
        // x bits 0..k on the address bits right above the element's bytes, alone there.
        let first = equation.iter().take_while(|t| t.is_empty()).count();
        let k = (0..)
            .take_while(|&i: &usize| {
                masks
                    .get(first + i)
                    .is_some_and(|&(mx, my)| mx == 1 << i && my == 0)
            })
            .count();
        XorPattern {
            x,
            y,
            run: 1 << k,
            slice,
        }
    }

    /// Array slice `slice`'s pipe XOR.
    pub(super) fn slice_xor(&self, slice: u32) -> u32 {
        (0..3)
            .filter(|&b| slice >> b & 1 != 0)
            .fold(0, |at, b| at ^ self.slice[b])
    }

    /// The address inside the block of element (`x`, `y`) (any position: only bits 0-8 count).
    pub(super) fn inside(&self, x: u32, y: u32, slice: u32) -> u32 {
        let mask = (1 << XOR_COORD_BITS) - 1;
        self.x[(x & mask) as usize] ^ self.y[(y & mask) as usize] ^ self.slice_xor(slice)
    }
}

/// The XOR mode's pattern on Series X with the switch on, if its addresses are known.
///
/// The slices' pipe XOR (XG, Series X: texel (0, 0) of slices 0-15 of every element size):
/// slice bits 0-2, reversed, on address bits 11-9 (`R_X`; `Z_X` of 8-byte elements), 12-10
/// (`S_X`, `D_X`), or bits 10-9 for slice bits 0-1 alone (`Z_X` of 1-4 bytes).
pub(super) fn pattern(swizzle: Swizzle, element_log2: u32) -> Option<&'static XorPattern> {
    if !on() {
        return None;
    }
    pattern_known(swizzle, element_log2)
}

/// [`pattern`] whatever the switch says (tests, and the counts of what would be addressed).
pub(super) fn pattern_known(swizzle: Swizzle, element_log2: u32) -> Option<&'static XorPattern> {
    static PATTERNS: [[OnceLock<XorPattern>; 5]; 4] = [const { [const { OnceLock::new() }; 5] }; 4];
    if SERIES_S.load(Ordering::Relaxed) {
        return None;
    }
    let e = element_log2 as usize;
    const PIPES_9: [u32; 3] = [0x800, 0x400, 0x200];
    const PIPES_10: [u32; 3] = [0x1000, 0x800, 0x400];
    let (mode, equation, slice): (usize, &[&str; 16], [u32; 3]) = match swizzle {
        Swizzle::SW_64KB_R_X => (0, R_X_64KB_SERIES_X.get(e)?, PIPES_9),
        Swizzle::SW_64KB_Z_X => (
            1,
            Z_X_64KB_SERIES_X.get(e)?,
            if e == 3 { PIPES_9 } else { [0x400, 0x200, 0] },
        ),
        Swizzle::SW_64KB_S_X => (2, S_X_64KB_SERIES_X.get(e)?, PIPES_10),
        Swizzle::SW_64KB_D_X => (3, D_X_64KB_SERIES_X.get(e)?, PIPES_10),
        _ => return None,
    };
    Some(PATTERNS[mode][e].get_or_init(|| XorPattern::new(equation, slice)))
}

#[cfg(test)]
mod tests {
    use super::super::{Desc, Dimension, Layout};
    use super::*;

    /// The tests turn the switch on (process-wide) and never off: every test here wants it on.
    fn on_for_tests() {
        set_on(true);
    }

    fn desc(w: u32, h: u32, mips: u32, bpe: u32, swizzle: Swizzle) -> Desc {
        Desc {
            dimension: Dimension::Tex2d,
            width: w,
            height: h,
            depth: 1,
            mips,
            element_bytes: bpe,
            block: 1,
            samples: 1,
            swizzle,
        }
    }

    /// FNV-1a of every element's offset, slices, mips, rows, columns in turn: the form the XG
    /// hashes below were taken in (an index pattern tiled by XG, each index's offset read back).
    fn offsets_hash(l: &Layout) -> u64 {
        let mut h = 0xcbf2_9ce4_8422_2325u64;
        for slice in 0..l.slices {
            for (mip, m) in l.mips.iter().enumerate() {
                for y in 0..m.height {
                    for x in 0..m.width {
                        for b in l.offset(mip as u32, x, y, slice).unwrap().to_le_bytes() {
                            h = (h ^ u64::from(b)).wrapping_mul(0x100_0000_01b3);
                        }
                    }
                }
            }
        }
        h
    }

    /// The render XOR mode (the title's ocean height map, 256x256 `R32_FLOAT`) lands where XG
    /// puts it, every element size, mips in the tail and the slices' pipe XOR; copies follow.
    #[test]
    fn render_xor_64kb_textures_land_where_the_consoles_library_puts_them() {
        on_for_tests();
        let cases: [(u32, u32, u32, u32, u32, u64); 6] = [
            // (width, height, mips, slices, bytes per element, XG hash)
            (256, 256, 1, 1, 4, 0x61b2_238a_d202_a125),
            (1000, 600, 1, 1, 4, 0x3c26_1740_09fd_1325),
            (600, 300, 1, 1, 1, 0x52a6_4ead_309b_8d45),
            (520, 260, 1, 1, 2, 0xbf51_a7eb_38a9_4ba5),
            (200, 130, 1, 1, 16, 0xb700_9090_8353_81e5),
            (100, 60, 3, 2, 8, 0xa041_03fb_35ae_0f37),
        ];
        for (w, h, mips, slices, bpe, expected) in cases {
            let d = Desc {
                depth: slices,
                ..desc(w, h, mips, bpe, Swizzle::SW_64KB_R_X)
            };
            let l = Layout::new(&d).unwrap();
            assert!(l.addressable(), "{w}x{h} {bpe}");
            assert_eq!(
                offsets_hash(&l),
                expected,
                "{w}x{h} mips {mips} slices {slices} bpe {bpe}"
            );
        }
        let ocean = Layout::new(&desc(256, 256, 1, 4, Swizzle::SW_64KB_R_X)).unwrap();
        assert_eq!(ocean.offset(0, 1, 0, 0), Ok(4));
        assert_eq!(ocean.size, 262_144);
        let arrays = Layout::new(&Desc {
            depth: 4,
            ..desc(256, 256, 3, 4, Swizzle::SW_64KB_R_X)
        })
        .unwrap();
        assert_eq!(arrays.slice_size, 0x60000);
        assert_eq!(arrays.offset(0, 0, 0, 1), Ok(0x80800));
        assert_eq!(arrays.offset(0, 0, 0, 2), Ok(0xe0400));
        assert_eq!(arrays.offset(2, 5, 3, 0), Ok(0x1474));
        // XG this session (`mcp__gdk__xg texel`, 2026-12-06): R16G16B16A16_FLOAT and
        // R32_FLOAT 512x512, 10 mips, 2 slices, texel (300, 400) of slice 1.
        let wide = Layout::new(&Desc {
            depth: 2,
            ..desc(512, 512, 10, 8, Swizzle::SW_64KB_R_X)
        })
        .unwrap();
        assert_eq!(wide.offset(0, 300, 400, 1), Ok(0x50_4240));
        let r32 = Layout::new(&Desc {
            depth: 2,
            ..desc(512, 512, 10, 4, Swizzle::SW_64KB_R_X)
        })
        .unwrap();
        assert_eq!(r32.offset(0, 300, 400, 1), Ok(0x2a_2240));

        // Copies follow the addresses, both ways.
        let n = 256 * 256;
        let linear: Vec<u8> = (0..n as u32).flat_map(|i| i.to_le_bytes()).collect();
        let mut tiled = vec![0u8; ocean.size as usize];
        ocean
            .tile(&mut tiled, 0, 0, &linear, 1024, 1024 * 256)
            .unwrap();
        for (x, y) in [
            (0, 0),
            (1, 0),
            (5, 3),
            (128, 0),
            (0, 128),
            (200, 77),
            (255, 255),
        ] {
            let at = ocean.offset(0, x, y, 0).unwrap() as usize;
            assert_eq!(
                u32::from_le_bytes(tiled[at..at + 4].try_into().unwrap()),
                y * 256 + x
            );
        }
        let mut back = vec![0u8; linear.len()];
        ocean
            .detile(&tiled, 0, 0, &mut back, 1024, 1024 * 256)
            .unwrap();
        assert_eq!(back, linear);
    }

    /// The depth, standard and display XOR modes land where XG puts them: every element of
    /// every mip and slice (hashes), and spot values.
    #[test]
    fn depth_standard_and_display_xor_textures_land_where_the_consoles_library_puts_them() {
        on_for_tests();
        #[rustfmt::skip]
        let cases: [(Swizzle, [u32; 5], u64); 20] = [
            // mode, [width, height, mips, slices, bytes per element], XG hash
            (Swizzle::SW_64KB_Z_X, [256, 256, 1, 1, 4], 0x6d34_74e2_97d3_7725),
            (Swizzle::SW_64KB_Z_X, [1000, 600, 1, 1, 2], 0xa6e5_8888_52cd_1525),
            (Swizzle::SW_64KB_Z_X, [600, 300, 1, 1, 1], 0x2461_c180_8fab_9d45),
            (Swizzle::SW_64KB_Z_X, [100, 60, 3, 2, 8], 0x4fc7_b1bc_2415_a3b7),
            (Swizzle::SW_64KB_Z_X, [768, 768, 1, 1, 2], 0xc88c_5ded_50a8_ef25),
            (Swizzle::SW_64KB_Z_X, [64, 64, 7, 3, 4], 0xd74e_edef_76b2_5d79),
            (Swizzle::SW_64KB_S_X, [256, 256, 1, 1, 4], 0xf807_243a_f7db_fb25),
            (Swizzle::SW_64KB_S_X, [1000, 600, 1, 1, 2], 0x12e3_23d6_e791_3a25),
            (Swizzle::SW_64KB_S_X, [600, 300, 1, 1, 1], 0xb6a8_0731_ed16_6b25),
            (Swizzle::SW_64KB_S_X, [200, 130, 1, 1, 16], 0x758a_0cde_2f41_4075),
            (Swizzle::SW_64KB_S_X, [100, 60, 3, 2, 8], 0x596d_7115_e496_7deb),
            (Swizzle::SW_64KB_S_X, [768, 768, 1, 1, 2], 0xaedd_ce6c_c34c_f925),
            (Swizzle::SW_64KB_S_X, [64, 64, 7, 3, 4], 0x2c98_e0b3_2585_1721),
            (Swizzle::SW_64KB_D_X, [256, 256, 1, 1, 4], 0x2959_0ca6_266f_b725),
            (Swizzle::SW_64KB_D_X, [1000, 600, 1, 1, 2], 0x12e3_23d6_e791_3a25),
            (Swizzle::SW_64KB_D_X, [600, 300, 1, 1, 1], 0xb38b_c85d_221a_ee25),
            (Swizzle::SW_64KB_D_X, [200, 130, 1, 1, 16], 0xa92a_b6a8_4f34_c355),
            (Swizzle::SW_64KB_D_X, [100, 60, 3, 2, 8], 0xb192_df1f_f095_232b),
            (Swizzle::SW_64KB_D_X, [768, 768, 1, 1, 2], 0xaedd_ce6c_c34c_f925),
            (Swizzle::SW_64KB_D_X, [64, 64, 7, 3, 4], 0x5eb8_ffea_8051_7721),
        ];
        for (swizzle, [w, h, mips, slices, bpe], expected) in cases {
            let l = Layout::new(&Desc {
                depth: slices,
                ..desc(w, h, mips, bpe, swizzle)
            })
            .unwrap();
            assert!(l.addressable(), "{swizzle:?} {w}x{h} {bpe}");
            assert_eq!(
                offsets_hash(&l),
                expected,
                "{swizzle:?} {w}x{h} mips {mips} slices {slices} bpe {bpe}"
            );
        }
        #[rustfmt::skip]
        let spots: [(Swizzle, [u32; 5], [u32; 4], u64); 7] = [
            (Swizzle::SW_64KB_Z_X, [100, 60, 3, 2, 8], [0, 0, 0, 1], 0x30800),
            (Swizzle::SW_64KB_Z_X, [64, 64, 7, 3, 4], [6, 0, 0, 0], 0x4300),
            (Swizzle::SW_64KB_S_X, [100, 60, 3, 2, 8], [0, 0, 0, 1], 0x31000),
            // XG this session: R16G16B16A16_FLOAT 100x60, 3 mips, 2 slices, mip 2 (24, 14).
            (Swizzle::SW_64KB_S_X, [100, 60, 3, 2, 8], [2, 24, 14, 0], 0x4720),
            // XG this session: R8G8B8A8_UNORM 64x64, 7 mips, 3 slices, slice 1's first texel.
            (Swizzle::SW_64KB_D_X, [64, 64, 7, 3, 4], [0, 0, 0, 1], 0x19400),
            (Swizzle::SW_64KB_D_X, [100, 60, 3, 2, 8], [2, 24, 14, 0], 0x4780),
            // XG this session: R16_TYPELESS 768x768, texel (517, 301); bound as depth, XG puts a 64 KiB
            // HTILE plane first and the same offset in plane 1 (its plane 0 answer, 0x6408, is HTILE).
            (Swizzle::SW_64KB_Z_X, [768, 768, 1, 1, 2], [0, 517, 301, 0], 0x8_2466),
        ];
        for (swizzle, [w, h, mips, slices, bpe], [mip, x, y, s], want) in spots {
            let l = Layout::new(&Desc {
                depth: slices,
                ..desc(w, h, mips, bpe, swizzle)
            })
            .unwrap();
            assert_eq!(
                l.offset(mip, x, y, s),
                Ok(want),
                "{swizzle:?} {w}x{h} mip {mip} ({x},{y}) slice {s}"
            );
        }
        // A copy of a depth level through its runs, both ways, as `offset` says.
        let depth = Layout::new(&desc(768, 768, 1, 2, Swizzle::SW_64KB_Z_X)).unwrap();
        let linear: Vec<u8> = (0..768 * 768u32)
            .flat_map(|i| (i as u16).to_le_bytes())
            .collect();
        let mut tiled = vec![0u8; depth.size as usize];
        depth
            .tile(&mut tiled, 0, 0, &linear, 1536, 1536 * 768)
            .unwrap();
        for (x, y) in [(0, 0), (1, 0), (517, 301), (767, 767)] {
            let at = depth.offset(0, x, y, 0).unwrap() as usize;
            assert_eq!(
                u16::from_le_bytes([tiled[at], tiled[at + 1]]),
                (y * 768 + x) as u16
            );
        }
        let mut back = vec![0u8; linear.len()];
        depth
            .detile(&tiled, 0, 0, &mut back, 1536, 1536 * 768)
            .unwrap();
        assert_eq!(back, linear);
    }

    /// Only what XG was read for is addressed: other XOR modes, multisampled and 3D textures
    /// stay unaddressed rather than placed by a wrong equation.
    #[test]
    fn other_xor_modes_msaa_and_volumes_stay_unaddressed() {
        on_for_tests();
        assert!(pattern(Swizzle::SW_64KB_R_X, 2).is_some());
        assert!(pattern(Swizzle::SW_64KB_D_X, 2).is_some());
        assert!(pattern(Swizzle::SW_64KB_Z_X, 4).is_none());
        assert!(pattern(Swizzle::SW_64KB_S_T, 2).is_none());
        assert!(pattern(Swizzle::SW_4KB_R_X, 2).is_none());
        let msaa = Desc {
            samples: 4,
            ..desc(256, 256, 1, 4, Swizzle::SW_64KB_R_X)
        };
        assert!(!Layout::new(&msaa).unwrap().addressable());
        let volume = Desc {
            dimension: Dimension::Tex3d,
            depth: 4,
            ..desc(64, 64, 1, 4, Swizzle::SW_64KB_R_X)
        };
        assert!(!Layout::new(&volume).unwrap().addressable());
    }
}
