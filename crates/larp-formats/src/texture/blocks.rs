//! C3DROPIT (`sixty::CUT_STREAM`): a mip outside the tail copied one block
//! (macro tile) at a time by the block's precomputed offsets, the rows that
//! share a 64-byte line together, instead of one row of the whole mip at a
//! time: the same bytes, both ways (the tests below; one set of offsets is
//! XG's own). Linear layouts, mip tails and the XOR modes (`xor.rs`) keep the
//! rows' way, as does a mip whose last block ends past the memory given.
//!
//! From the fork DropItLikeItsHot (2409bb1, `texture.rs`), by way of
//! uwutaube's PR #272 from upstream larp #1716. GPL-3.0-or-later. See
//! docs/topics/dropit-ports.md "cpu".
//!
//! This crate knows no cuts: [`set`] is told by `larp-hle` (`dropit_cpu`),
//! which follows the cut four times a second.

use std::sync::LazyLock;
use std::sync::atomic::{AtomicU8, AtomicU64, Ordering::Relaxed};

use super::{Layout, Mip, copy_run, pattern, spread};

const BY_BLOCKS: u8 = 1;
const COUNTED: u8 = 2;
static MODE: AtomicU8 = AtomicU8::new(0);

/// Copies by blocks from now on (or no more), and whether [`Layout::detile`]
/// counts itself ([`totals`]).
pub fn set(by_blocks: bool, counted: bool) {
    let mode = u8::from(by_blocks) * BY_BLOCKS | u8::from(counted) * COUNTED;
    if MODE.load(Relaxed) != mode {
        MODE.store(mode, Relaxed);
    }
}

/// `(by blocks, counted)`.
pub(super) fn mode() -> (bool, bool) {
    let mode = MODE.load(Relaxed);
    (mode & BY_BLOCKS != 0, mode & COUNTED != 0)
}

/// What detiling took while counted, the rows' way then the blocks'.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Totals {
    pub mips: [u64; 2],
    pub bytes: [u64; 2],
    pub ns: [u64; 2],
}

static MIPS: [AtomicU64; 2] = [const { AtomicU64::new(0) }; 2];
static BYTES: [AtomicU64; 2] = [const { AtomicU64::new(0) }; 2];
static NS: [AtomicU64; 2] = [const { AtomicU64::new(0) }; 2];

pub(super) fn count(by_blocks: bool, bytes: usize, ns: u64) {
    let way = usize::from(by_blocks);
    MIPS[way].fetch_add(1, Relaxed);
    BYTES[way].fetch_add(bytes as u64, Relaxed);
    NS[way].fetch_add(ns, Relaxed);
}

/// Everything counted so far.
pub fn totals() -> Totals {
    let of = |a: &[AtomicU64; 2]| [a[0].load(Relaxed), a[1].load(Relaxed)];
    Totals {
        mips: of(&MIPS),
        bytes: of(&BYTES),
        ns: of(&NS),
    }
}

/// Coalesced multi-row strip geometry inside a macro-tile.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum StripKind {
    /// 4 consecutive rows × 16 bytes form one contiguous 64-byte cache line
    /// (all 5 thin Standard `_S` element sizes, plus 2B and 4B Display `_D`).
    Rows4x16,
    /// 2 consecutive rows × 32 bytes form one contiguous 64-byte cache line
    /// (16B Display `_D`).
    Rows2x32,
    /// 2 consecutive rows × 16 bytes form one contiguous 32-byte chunk
    /// (8B Display `_D`).
    Rows2x16,
    /// One row at a time in `run_bytes` chunks.
    SingleRow,
}

/// Precomputed per-axis byte offsets and macro-tile copy plan for one
/// `(kind, element_log2, block_log2)` combination.
pub(super) struct SwizzleTable {
    /// Byte offsets inside a block for coordinates along X, Y, and Z.
    axes: [Box<[u32]>; 3],
    /// Contiguous X run length in bytes (`4`, `8`, `16`, or `32`).
    run_bytes: usize,
    /// Elements per contiguous X run.
    run_elems: usize,
    /// Aligned X run byte offsets inside a macro-tile divided by `run_bytes`.
    col_runs: Box<[u16]>,
    /// Aligned X run byte offsets inside a macro-tile divided by 64 (`Rows4x16`,
    /// `Rows2x32`) or 32 (`Rows2x16`); empty for `SingleRow`.
    col_strips: Box<[u16]>,
    strip: StripKind,
}

impl SwizzleTable {
    fn build(kind: usize, element_log2: u32, block_log2: u32) -> Self {
        let axes =
            pattern(kind, element_log2, block_log2).map(|bits| spread(&bits).into_boxed_slice());
        let elem_bytes = 1usize << element_log2;
        let bw = axes[0].len();
        let bh = axes[1].len();
        let mut run_elems = 1usize;
        while run_elems * 2 <= bw && axes[0][run_elems] as usize == run_elems * elem_bytes {
            run_elems *= 2;
        }
        let mut run_bytes = run_elems * elem_bytes;
        let runs_valid = run_bytes.is_power_of_two()
            && matches!(run_bytes, 4 | 8 | 16 | 32)
            && bw.is_multiple_of(run_elems)
            && (0..bw / run_elems).all(|c| {
                let base = axes[0][c * run_elems];
                (base as usize).is_multiple_of(run_bytes)
                    && (0..run_elems)
                        .all(|k| axes[0][c * run_elems + k] == base + (k * elem_bytes) as u32)
            })
            && axes[1]
                .iter()
                .all(|&o| (o as usize).is_multiple_of(run_bytes))
            && axes[2]
                .iter()
                .all(|&o| (o as usize).is_multiple_of(run_bytes));
        if !runs_valid {
            run_elems = 1;
            run_bytes = elem_bytes;
        }
        let col_runs: Box<[u16]> = (0..bw / run_elems)
            .map(|c| (axes[0][c * run_elems] as usize / run_bytes) as u16)
            .collect();

        let matches_strip = |rows: usize, strip_bytes: usize| {
            runs_valid
                && run_bytes * rows == strip_bytes
                && bh >= rows
                && bh.is_multiple_of(rows)
                && axes[0]
                    .iter()
                    .step_by(run_elems)
                    .all(|&o| (o as usize).is_multiple_of(strip_bytes))
                && (0..bh).step_by(rows).all(|y| {
                    let base = axes[1][y];
                    (base as usize).is_multiple_of(strip_bytes)
                        && (1..rows).all(|k| axes[1][y + k] == base + (k * run_bytes) as u32)
                })
        };
        let (strip, strip_div) = if run_bytes == 16 && matches_strip(4, 64) {
            (StripKind::Rows4x16, 64)
        } else if run_bytes == 32 && matches_strip(2, 64) {
            (StripKind::Rows2x32, 64)
        } else if run_bytes == 16 && matches_strip(2, 32) {
            (StripKind::Rows2x16, 32)
        } else {
            (StripKind::SingleRow, 0)
        };
        let col_strips: Box<[u16]> = if strip_div != 0 {
            (0..bw / run_elems)
                .map(|c| (axes[0][c * run_elems] as usize / strip_div) as u16)
                .collect()
        } else {
            Box::from([])
        };
        Self {
            axes,
            run_bytes,
            run_elems,
            col_runs,
            col_strips,
            strip,
        }
    }
}

/// All 3 kinds × 5 element sizes × 3 block sizes (256 B, 4 KiB, 64 KiB).
static SWIZZLE_TABLES: LazyLock<[[[SwizzleTable; 3]; 5]; 3]> = LazyLock::new(|| {
    std::array::from_fn(|kind| {
        std::array::from_fn(|elem_log2| {
            std::array::from_fn(|block_idx| {
                SwizzleTable::build(kind, elem_log2 as u32, 8 + 4 * block_idx as u32)
            })
        })
    })
});

/// The table of `l`'s swizzle mode (not linear, not XOR).
pub(super) fn table(l: &Layout) -> &'static SwizzleTable {
    let kind = if l.thick { 2 } else { usize::from(l.desc.swizzle.display()) };
    let element = l.desc.element_bytes.trailing_zeros() as usize;
    let block = (l.alignment.trailing_zeros() as usize - 8) / 4;
    &SWIZZLE_TABLES[kind][element][block]
}

impl Layout {
    /// Where depth slice (or array slice) `z` of mip `m` starts in the tiled
    /// memory, and the depth inside its block.
    fn slice_base(&self, m: &Mip, z: u32) -> (usize, u32) {
        let (s, inner) = self.split(z);
        ((u64::from(s) * self.slice_size + m.offset) as usize, inner)
    }

    /// Whether every whole block [`Layout::walk_blocks`] reads or writes of
    /// mip `m` lies within the tiled memory's `tiled_len` bytes.
    pub(super) fn blocks_fit(&self, m: &Mip, first: u32, depth: u32, tiled_len: usize) -> bool {
        let [bw, bh, _] = self.block;
        let blocks_per_row = (m.pitch / bw) as usize;
        let last = (m.height.div_ceil(bh) as usize - 1) * blocks_per_row + m.width.div_ceil(bw) as usize;
        (0..depth).all(|z| {
            let (base, _) = self.slice_base(m, first + z);
            last.checked_shl(self.alignment.trailing_zeros())
                .and_then(|end| base.checked_add(end))
                .is_some_and(|end| end <= tiled_len)
        })
    }

    /// Mip `m` (outside the tail) one macro tile at a time, so each block
    /// stays hot in cache and the rows that share a 64-byte line are copied
    /// together.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn walk_blocks<const DETILE: bool>(
        &self,
        src: &[u8],
        dst: &mut [u8],
        m: &Mip,
        first: u32,
        depth: u32,
        row_pitch: usize,
        depth_pitch: usize,
        table: &SwizzleTable,
    ) {
        let n = self.desc.element_bytes as usize;
        let block_log2 = self.alignment.trailing_zeros();
        let block_bytes = self.alignment as usize;
        let bw = self.block[0] as usize;
        let bh = self.block[1] as usize;
        let blocks_per_row = (m.pitch / self.block[0]) as usize;
        let tile_rows = (m.height as usize).div_ceil(bh);
        let tile_cols = (m.width as usize).div_ceil(bw);
        for z in 0..depth {
            let (base, inner) = self.slice_base(m, first + z);
            let z_off = table.axes[2][inner as usize] as usize;
            let linear_z = z as usize * depth_pitch;
            for by in 0..tile_rows {
                let y0 = by * bh;
                let tile_h = (m.height as usize - y0).min(bh);
                let tile_row_base = base + ((by * blocks_per_row) << block_log2);
                for bx in 0..tile_cols {
                    let x0 = bx * bw;
                    let tile_w = (m.width as usize - x0).min(bw);
                    let block = BlockCopy {
                        block_start: tile_row_base + (bx << block_log2),
                        block_bytes,
                        lin_base: linear_z + y0 * row_pitch + x0 * n,
                        row_pitch,
                        elem_bytes: n,
                        z_off,
                        table,
                    };
                    copy_block::<DETILE>(src, dst, &block, tile_w, tile_h, block_log2);
                }
            }
        }
    }
}

struct BlockCopy<'a> {
    block_start: usize,
    block_bytes: usize,
    lin_base: usize,
    row_pitch: usize,
    elem_bytes: usize,
    z_off: usize,
    table: &'a SwizzleTable,
}

fn copy_block<const DETILE: bool>(
    src: &[u8],
    dst: &mut [u8],
    block: &BlockCopy<'_>,
    tile_w: usize,
    tile_h: usize,
    block_log2: u32,
) {
    let table = block.table;
    let full_cols = tile_w / table.run_elems;
    let rem_start = full_cols * table.run_elems;
    let mut ly = 0usize;

    if full_cols > 0 {
        let col_strips = &table.col_strips[..full_cols.min(table.col_strips.len())];
        let strip_ok = !col_strips.is_empty()
            && match table.strip {
                StripKind::Rows4x16 | StripKind::Rows2x32 => block.z_off.is_multiple_of(64),
                StripKind::Rows2x16 => block.z_off.is_multiple_of(32),
                StripKind::SingleRow => false,
            };
        if strip_ok {
            ly = match block_log2 {
                16 => copy_strips::<1024, 2048, DETILE>(src, dst, block, tile_h, col_strips),
                12 => copy_strips::<64, 128, DETILE>(src, dst, block, tile_h, col_strips),
                8 => copy_strips::<4, 8, DETILE>(src, dst, block, tile_h, col_strips),
                _ => 0,
            };
        }

        // Remaining rows (bottom edge or SingleRow patterns) in `run_bytes` chunks.
        let col_runs = &table.col_runs[..full_cols];
        let row_bytes = full_cols * table.run_bytes;
        while ly < tile_h {
            let yz = (table.axes[1][ly] as usize) | block.z_off;
            let lin_row = block.lin_base + ly * block.row_pitch;
            match table.run_bytes {
                32 => copy_row_runs::<32, DETILE>(
                    src,
                    dst,
                    block,
                    col_runs,
                    yz >> 5,
                    lin_row,
                    row_bytes,
                ),
                16 => copy_row_runs::<16, DETILE>(
                    src,
                    dst,
                    block,
                    col_runs,
                    yz >> 4,
                    lin_row,
                    row_bytes,
                ),
                8 => copy_row_runs::<8, DETILE>(
                    src,
                    dst,
                    block,
                    col_runs,
                    yz >> 3,
                    lin_row,
                    row_bytes,
                ),
                4 => copy_row_runs::<4, DETILE>(
                    src,
                    dst,
                    block,
                    col_runs,
                    yz >> 2,
                    lin_row,
                    row_bytes,
                ),
                // `tables_have_runs_and_strips` checks every table a layout
                // can select.
                other => unreachable!("run_bytes {other} is not 4, 8, 16 or 32"),
            }
            ly += 1;
        }
    }

    // Trailing partial-run elements on the rightmost column of an unaligned width.
    if rem_start < tile_w {
        for y in 0..tile_h {
            let yz = (table.axes[1][y] as usize) | block.z_off;
            let lin_row = block.lin_base + y * block.row_pitch;
            for x in rem_start..tile_w {
                let off = block.block_start + ((table.axes[0][x] as usize) | yz);
                copy_run::<DETILE>(
                    src,
                    dst,
                    off,
                    lin_row + x * block.elem_bytes,
                    block.elem_bytes,
                );
            }
        }
    }
}

fn copy_strips<const LINES64: usize, const CHUNKS32: usize, const DETILE: bool>(
    src: &[u8],
    dst: &mut [u8],
    block: &BlockCopy<'_>,
    tile_h: usize,
    col_strips: &[u16],
) -> usize {
    let table = block.table;
    let block_end = block.block_start + block.block_bytes;
    let mut ly = 0;
    match table.strip {
        StripKind::Rows4x16 => {
            let end = tile_h & !3;
            if DETILE {
                let tile64 = src[block.block_start..block_end].as_chunks::<64>().0;
                while ly < end {
                    let y_line = ((table.axes[1][ly] as usize) | block.z_off) >> 6;
                    detile_strip_4x16::<LINES64>(
                        tile64,
                        col_strips,
                        y_line,
                        &mut dst[block.lin_base + ly * block.row_pitch..],
                        block.row_pitch,
                    );
                    ly += 4;
                }
            } else {
                let tile64 = dst[block.block_start..block_end].as_chunks_mut::<64>().0;
                while ly < end {
                    let y_line = ((table.axes[1][ly] as usize) | block.z_off) >> 6;
                    tile_strip_4x16::<LINES64>(
                        tile64,
                        col_strips,
                        y_line,
                        &src[block.lin_base + ly * block.row_pitch..],
                        block.row_pitch,
                    );
                    ly += 4;
                }
            }
        }
        StripKind::Rows2x32 => {
            let end = tile_h & !1;
            if DETILE {
                let tile64 = src[block.block_start..block_end].as_chunks::<64>().0;
                while ly < end {
                    let y_line = ((table.axes[1][ly] as usize) | block.z_off) >> 6;
                    detile_strip_2::<64, 32, LINES64>(
                        tile64,
                        col_strips,
                        y_line,
                        &mut dst[block.lin_base + ly * block.row_pitch..],
                        block.row_pitch,
                    );
                    ly += 2;
                }
            } else {
                let tile64 = dst[block.block_start..block_end].as_chunks_mut::<64>().0;
                while ly < end {
                    let y_line = ((table.axes[1][ly] as usize) | block.z_off) >> 6;
                    tile_strip_2::<64, 32, LINES64>(
                        tile64,
                        col_strips,
                        y_line,
                        &src[block.lin_base + ly * block.row_pitch..],
                        block.row_pitch,
                    );
                    ly += 2;
                }
            }
        }
        StripKind::Rows2x16 => {
            let end = tile_h & !1;
            if DETILE {
                let tile32 = src[block.block_start..block_end].as_chunks::<32>().0;
                while ly < end {
                    let y_chunk = ((table.axes[1][ly] as usize) | block.z_off) >> 5;
                    detile_strip_2::<32, 16, CHUNKS32>(
                        tile32,
                        col_strips,
                        y_chunk,
                        &mut dst[block.lin_base + ly * block.row_pitch..],
                        block.row_pitch,
                    );
                    ly += 2;
                }
            } else {
                let tile32 = dst[block.block_start..block_end].as_chunks_mut::<32>().0;
                while ly < end {
                    let y_chunk = ((table.axes[1][ly] as usize) | block.z_off) >> 5;
                    tile_strip_2::<32, 16, CHUNKS32>(
                        tile32,
                        col_strips,
                        y_chunk,
                        &src[block.lin_base + ly * block.row_pitch..],
                        block.row_pitch,
                    );
                    ly += 2;
                }
            }
        }
        StripKind::SingleRow => {}
    }
    ly
}

#[inline(always)]
fn detile_strip_4x16<const BLOCK_LINES: usize>(
    tile64: &[[u8; 64]],
    col_strips: &[u16],
    y_line: usize,
    dst: &mut [u8],
    row_pitch: usize,
) {
    let mask = BLOCK_LINES - 1;
    let n = col_strips.len();
    let strip_bytes = n * 16;
    let (row0, rest) = dst.split_at_mut(row_pitch);
    let (row1, rest) = rest.split_at_mut(row_pitch);
    let (row2, row3) = rest.split_at_mut(row_pitch);
    let d0 = row0[..strip_bytes].as_chunks_mut::<16>().0;
    let d1 = row1[..strip_bytes].as_chunks_mut::<16>().0;
    let d2 = row2[..strip_bytes].as_chunks_mut::<16>().0;
    let d3 = row3[..strip_bytes].as_chunks_mut::<16>().0;
    assert!(tile64.len() == BLOCK_LINES);
    assert!(d0.len() == n && d1.len() == n && d2.len() == n && d3.len() == n);
    for i in 0..n {
        let idx = y_line | usize::from(col_strips[i]);
        debug_assert!(idx < BLOCK_LINES);
        let chunks = tile64[idx & mask].as_chunks::<16>().0;
        d0[i] = chunks[0];
        d1[i] = chunks[1];
        d2[i] = chunks[2];
        d3[i] = chunks[3];
    }
}

#[inline(always)]
fn tile_strip_4x16<const BLOCK_LINES: usize>(
    tile64: &mut [[u8; 64]],
    col_strips: &[u16],
    y_line: usize,
    src: &[u8],
    row_pitch: usize,
) {
    let mask = BLOCK_LINES - 1;
    let n = col_strips.len();
    let strip_bytes = n * 16;
    let s0 = src[..strip_bytes].as_chunks::<16>().0;
    let s1 = src[row_pitch..][..strip_bytes].as_chunks::<16>().0;
    let s2 = src[2 * row_pitch..][..strip_bytes].as_chunks::<16>().0;
    let s3 = src[3 * row_pitch..][..strip_bytes].as_chunks::<16>().0;
    assert!(tile64.len() == BLOCK_LINES);
    assert!(s0.len() == n && s1.len() == n && s2.len() == n && s3.len() == n);
    for i in 0..n {
        let idx = y_line | usize::from(col_strips[i]);
        debug_assert!(idx < BLOCK_LINES);
        let chunks = tile64[idx & mask].as_chunks_mut::<16>().0;
        chunks[0] = s0[i];
        chunks[1] = s1[i];
        chunks[2] = s2[i];
        chunks[3] = s3[i];
    }
}

#[inline(always)]
fn detile_strip_2<const STRIP: usize, const RUN: usize, const BLOCK_CHUNKS: usize>(
    tile: &[[u8; STRIP]],
    col_strips: &[u16],
    y_chunk: usize,
    dst: &mut [u8],
    row_pitch: usize,
) {
    let mask = BLOCK_CHUNKS - 1;
    let n = col_strips.len();
    let strip_bytes = n * RUN;
    let (row0, row1) = dst.split_at_mut(row_pitch);
    let d0 = row0[..strip_bytes].as_chunks_mut::<RUN>().0;
    let d1 = row1[..strip_bytes].as_chunks_mut::<RUN>().0;
    assert!(tile.len() == BLOCK_CHUNKS && d0.len() == n && d1.len() == n);
    for i in 0..n {
        let idx = y_chunk | usize::from(col_strips[i]);
        debug_assert!(idx < BLOCK_CHUNKS);
        let chunks = tile[idx & mask].as_chunks::<RUN>().0;
        d0[i] = chunks[0];
        d1[i] = chunks[1];
    }
}

#[inline(always)]
fn tile_strip_2<const STRIP: usize, const RUN: usize, const BLOCK_CHUNKS: usize>(
    tile: &mut [[u8; STRIP]],
    col_strips: &[u16],
    y_chunk: usize,
    src: &[u8],
    row_pitch: usize,
) {
    let mask = BLOCK_CHUNKS - 1;
    let n = col_strips.len();
    let strip_bytes = n * RUN;
    let s0 = src[..strip_bytes].as_chunks::<RUN>().0;
    let s1 = src[row_pitch..][..strip_bytes].as_chunks::<RUN>().0;
    assert!(tile.len() == BLOCK_CHUNKS && s0.len() == n && s1.len() == n);
    for i in 0..n {
        let idx = y_chunk | usize::from(col_strips[i]);
        debug_assert!(idx < BLOCK_CHUNKS);
        let chunks = tile[idx & mask].as_chunks_mut::<RUN>().0;
        chunks[0] = s0[i];
        chunks[1] = s1[i];
    }
}

#[inline]
fn copy_row_runs<const N: usize, const DETILE: bool>(
    src: &[u8],
    dst: &mut [u8],
    block: &BlockCopy<'_>,
    col_runs: &[u16],
    yz_run: usize,
    lin_row: usize,
    row_bytes: usize,
) {
    let block_end = block.block_start + block.block_bytes;
    if DETILE {
        let tiled = src[block.block_start..block_end].as_chunks::<N>().0;
        let mask = tiled.len() - 1;
        let linear = dst[lin_row..][..row_bytes].as_chunks_mut::<N>().0;
        for (out, &col) in linear.iter_mut().zip(col_runs) {
            let idx = yz_run | usize::from(col);
            debug_assert!(idx < tiled.len());
            *out = tiled[idx & mask];
        }
    } else {
        let tiled = dst[block.block_start..block_end].as_chunks_mut::<N>().0;
        let mask = tiled.len() - 1;
        let linear = src[lin_row..][..row_bytes].as_chunks::<N>().0;
        for (input, &col) in linear.iter().zip(col_runs) {
            let idx = yz_run | usize::from(col);
            debug_assert!(idx < tiled.len());
            tiled[idx & mask] = *input;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::{Desc, Dimension, Swizzle};
    use super::*;

    fn desc(dimension: Dimension, size: [u32; 3], mips: u32, element_bytes: u32, swizzle: Swizzle) -> Desc {
        Desc {
            dimension,
            width: size[0],
            height: size[1],
            depth: size[2],
            mips,
            element_bytes,
            block: 1,
            samples: 1,
            swizzle,
        }
    }

    /// Every table a layout can select copies whole runs of 4 to 32 bytes
    /// ([`copy_block`] has no way for single elements); the thin ones but one
    /// take rows together.
    #[test]
    fn tables_have_runs_and_strips() {
        for (kind, by_element) in SWIZZLE_TABLES.iter().enumerate() {
            for (element, by_block) in by_element.iter().enumerate() {
                for (block, table) in by_block.iter().enumerate() {
                    if kind == 2 && block == 0 {
                        // (no thick 256-byte blocks)
                        continue;
                    }
                    assert!(matches!(table.run_bytes, 4 | 8 | 16 | 32), "{kind} {element} {block}: {}", table.run_bytes);
                    let want = match (kind, element) {
                        (0, _) | (1, 1 | 2) => StripKind::Rows4x16,
                        (1, 3) => StripKind::Rows2x16,
                        (1, 4) => StripKind::Rows2x32,
                        _ => StripKind::SingleRow,
                    };
                    assert_eq!(table.strip, want, "{kind} {element} {block}");
                }
            }
        }
    }

    struct Rng(u64);

    impl Rng {
        fn next(&mut self, n: u64) -> u64 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            (self.0 >> 8) % n
        }
        fn fill(&mut self, out: &mut [u8]) {
            for b in out {
                *b = self.next(256) as u8;
            }
        }
    }

    /// By blocks and by rows give the same bytes, both ways, and leave the
    /// same bytes alone: every swizzle mode, element size, odd sizes, 2D
    /// arrays and 3D, every mip (tails too), padded pitches, memory cut to
    /// the mip's own [`Layout::bytes_from`].
    #[test]
    fn blocks_give_the_rows_bytes() {
        let mut rng = Rng(0x9e37_79b9_7f4a_7c15);
        let swizzles = [
            Swizzle::SW_256B_S,
            Swizzle::SW_256B_D,
            Swizzle::SW_4KB_S,
            Swizzle::SW_4KB_D,
            Swizzle::SW_64KB_S,
            Swizzle::SW_64KB_D,
        ];
        let (mut by_blocks, mut by_rows) = (0, 0);
        for case in 0..240usize {
            let swizzle = swizzles[case % swizzles.len()];
            let element_bytes = 1 << ((case / swizzles.len()) % 5);
            let three_d = case % 4 == 3 && matches!(swizzle, Swizzle::SW_4KB_S | Swizzle::SW_64KB_S);
            let side = if case % 3 == 0 { 300 } else { 90 };
            let d = desc(
                if three_d { Dimension::Tex3d } else { Dimension::Tex2d },
                [1 + rng.next(side) as u32, 1 + rng.next(side) as u32, 1 + rng.next(if three_d { 40 } else { 3 }) as u32],
                1 + rng.next(6) as u32,
                element_bytes,
                swizzle,
            );
            let l = Layout::new(&d).unwrap();
            let mut tiled = vec![0u8; l.size as usize];
            rng.fill(&mut tiled);
            for (mip, m) in l.mips.iter().enumerate() {
                let slices = if three_d { 1 } else { l.slices };
                for slice in 0..slices {
                    let row_pitch = (m.width * element_bytes) as usize + [0, 13, 256][rng.next(3) as usize];
                    let depth_pitch = row_pitch * (m.height as usize + rng.next(3) as usize);
                    let len = depth_pitch * (m.depth as usize - 1) + row_pitch * (m.height as usize - 1) + (m.width * element_bytes) as usize;
                    let held = l.bytes_from(mip as u32) as usize;
                    let what = format!("{d:?} mip {mip} slice {slice}");
                    let (mut rows, mut blocks) = (vec![0x77u8; len], vec![0x77u8; len]);
                    l.walk::<true>(&tiled[..held], &mut rows, mip as u32, slice, row_pitch, depth_pitch, false).unwrap();
                    let used = l.walk::<true>(&tiled[..held], &mut blocks, mip as u32, slice, row_pitch, depth_pitch, true).unwrap();
                    assert!(rows == blocks, "detile {what}");
                    *if used { &mut by_blocks } else { &mut by_rows } += 1;
                    let mut linear = vec![0u8; len];
                    rng.fill(&mut linear);
                    let (mut rows, mut blocks) = (vec![0x55u8; held], vec![0x55u8; held]);
                    l.walk::<false>(&linear, &mut rows, mip as u32, slice, row_pitch, depth_pitch, false).unwrap();
                    l.walk::<false>(&linear, &mut blocks, mip as u32, slice, row_pitch, depth_pitch, true).unwrap();
                    assert!(rows == blocks, "tile {what}");
                }
            }
        }
        assert!(by_blocks > 100 && by_rows > 20, "{by_blocks} by blocks, {by_rows} by rows");
    }

    /// Elements land where XG puts them (`mcp__gdk__xg texel`, Series X: the
    /// offset of one element of each layout).
    #[test]
    fn blocks_put_elements_where_xg_does() {
        use Dimension::{Tex2d, Tex3d};
        // Description, mip, element x, y, slice, XG's offset. BC formats in
        // texels with 4 to a block's side.
        let compressed = |mut d: Desc| {
            d.block = 4;
            d
        };
        let cases = [
            (compressed(desc(Tex2d, [1000, 600, 2], 4, 16, Swizzle::SW_64KB_S)), 0, [137, 93, 1], 0x1e1d50),
            (desc(Tex2d, [300, 200, 1], 3, 4, Swizzle::SW_64KB_D), 0, [211, 157, 0], 0x78d9c),
            (desc(Tex3d, [100, 60, 40], 1, 1, Swizzle::SW_64KB_S), 0, [77, 45, 33], 0x70b4d),
            (desc(Tex2d, [130, 90, 1], 2, 8, Swizzle::SW_4KB_D), 0, [101, 66, 0], 0x200c8),
            (desc(Tex2d, [333, 222, 1], 1, 16, Swizzle::SW_64KB_D), 0, [299, 201, 0], 0x168c70),
            (compressed(desc(Tex2d, [2048, 2048, 1], 12, 8, Swizzle::SW_64KB_S)), 1, [201, 154, 0], 0x89628),
            (desc(Tex2d, [700, 500, 1], 1, 1, Swizzle::SW_4KB_D), 0, [615, 477, 0], 0x569b7),
        ];
        for (d, mip, [x, y, z], at) in cases {
            let l = Layout::new(&d).unwrap();
            let m = l.mips[mip as usize];
            let n = d.element_bytes as usize;
            let mut tiled = vec![0u8; l.size as usize];
            tiled[at..at + n].fill(0xff);
            let (row, slice_bytes) = (m.width as usize * n, m.width as usize * n * m.height as usize);
            let mut linear = vec![0u8; slice_bytes * m.depth as usize];
            let three_d = d.dimension == Tex3d;
            let used = l.walk::<true>(&tiled, &mut linear, mip, if three_d { 0 } else { z }, row, slice_bytes, true).unwrap();
            assert!(used, "{d:?}");
            let want = if three_d { z as usize * slice_bytes } else { 0 } + y as usize * row + x as usize * n;
            let lit: Vec<usize> = (0..linear.len()).filter(|&i| linear[i] != 0).collect();
            assert_eq!(lit, (want..want + n).collect::<Vec<_>>(), "{d:?}");
        }
    }

    /// Both ways over a streamed texture's shapes; run on the release build:
    /// `cargo test --release -p larp-formats --lib timing_ -- --ignored --nocapture`.
    #[test]
    #[ignore = "timing"]
    fn timing_detile() {
        for (name, side, element_bytes) in [("BC7 2048", 512, 16), ("BC1 2048", 512, 8), ("BC7 256", 64, 16), ("RGBA8 1024", 1024, 4), ("R8 1024", 1024, 1)] {
            let d = desc(Dimension::Tex2d, [side, side, 1], 1, element_bytes, Swizzle::SW_64KB_S);
            let l = Layout::new(&d).unwrap();
            let mut tiled = vec![0u8; l.size as usize];
            Rng(7).fill(&mut tiled);
            let pitch = ((side * element_bytes) as usize).next_multiple_of(256);
            let mut linear = vec![0u8; pitch * side as usize];
            let runs = (64 << 20) / linear.len();
            let mut time = |by_blocks: bool| {
                let mut best = f64::MAX;
                for _ in 0..runs {
                    let started = std::time::Instant::now();
                    let (from, to) = (std::hint::black_box(&tiled), std::hint::black_box(&mut linear));
                    l.walk::<true>(from, to, 0, 0, pitch, pitch * side as usize, by_blocks).unwrap();
                    best = best.min(started.elapsed().as_secs_f64());
                }
                best
            };
            let (old, new) = (time(false), time(true));
            let gb = linear.len() as f64 / 1e9;
            println!("timing detile {name}: {:.1} GB/s by rows, {:.1} by blocks, {:.2}x", gb / old, gb / new, old / new);
        }
    }
}
