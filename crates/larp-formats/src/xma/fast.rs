//! C3DROPIT (`sixty::CUT_AUDIO`): the XMA decoder's work done with fewer
//! steps, the same samples: a frame's bits gathered a byte at a time, the
//! prefix codes read from two-level tables instead of a search, the inverse
//! transform with every rotation made once and its input put straight in
//! bit-reversed order, the quantisers from a table. Each value comes from the
//! same expression as before, so the same bits (the tests compare them).
//!
//! From the fork DropItLikeItsHot (2409bb1, `xma.rs`; its other changes to
//! the decoder's behaviour are not here). GPL-3.0-or-later. See
//! docs/topics/dropit-ports.md "cpu".

use std::sync::OnceLock;

use super::{Bits, Cursor, FRAME_SAMPLES, HEADER_BITS, PACKET_BITS, log2, packet};

/// The `bits` bits of the frame at bit `start`, MSB first, and the bit after
/// the last, as [`Cursor::bit`] by `Cursor::bit` gives them.
pub(super) fn gather(data: &[u8], start: usize, bits: usize) -> Option<(Vec<u8>, usize)> {
    let mut out = Vec::new();
    let end = gather_into(data, start, bits, &mut out)?;
    Some((out, end))
}

/// [`gather`] into `out`, whatever it held; the bit after the last.
pub(super) fn gather_into(data: &[u8], start: usize, bits: usize, out: &mut Vec<u8>) -> Option<usize> {
    out.clear();
    out.reserve(bits.div_ceil(8));
    let mut cursor = Cursor { data, pos: start };
    let mut left = bits / 8;
    while left > 0 {
        if cursor.pos.is_multiple_of(PACKET_BITS) {
            // Leaving a packet: as `Cursor::bit`.
            let previous = cursor.pos / PACKET_BITS;
            if previous > 0 {
                let skip = packet(data, previous - 1)?.skip as usize;
                cursor.pos = (previous + skip) * PACKET_BITS;
            }
            cursor.pos += HEADER_BITS;
        }
        let here = (PACKET_BITS - cursor.pos % PACKET_BITS) / 8;
        if here == 0 {
            out.push(cursor.bits(8)? as u8);
            left -= 1;
            continue;
        }
        let n = left.min(here);
        let (at, shift) = (cursor.pos / 8, cursor.pos % 8);
        if shift == 0 {
            out.extend_from_slice(data.get(at..at + n)?);
        } else {
            let from = data.get(at..at + n + 1)?;
            out.extend(from.windows(2).map(|pair| (pair[0] << shift) | (pair[1] >> (8 - shift))));
        }
        cursor.pos += n * 8;
        left -= n;
    }
    let tail = (bits % 8) as u32;
    if tail != 0 {
        out.push((cursor.bits(tail)? << (8 - tail)) as u8);
    }
    Some(cursor.pos)
}

/// [`Bits::peek32`] from eight bytes at once.
#[inline(always)]
pub(super) fn peek32(data: &[u8], pos: usize) -> u32 {
    let (byte, shift) = (pos / 8, pos % 8);
    let raw = match data.get(byte..byte + 8) {
        Some(bytes) => u64::from_be_bytes(bytes.try_into().unwrap_or_default()),
        None => tail(data, byte),
    };
    ((raw << shift) >> 32) as u32
}

#[cold]
#[inline(never)]
fn tail(data: &[u8], byte: usize) -> u64 {
    let mut buffer = [0u8; 8];
    if let Some(tail) = data.get(byte..) {
        let n = tail.len().min(8);
        buffer[..n].copy_from_slice(&tail[..n]);
    }
    u64::from_be_bytes(buffer)
}

/// First-level lookup width in bits.
const VLC_PRIMARY_BITS: usize = 11;
const VLC_SUBTABLE_FLAG: u32 = 0x8000_0000;
const VLC_SYM_BIAS: i32 = 128;

/// A prefix code as two lookups at most.
pub(super) struct VlcTable {
    /// A symbol `(len << 24) | (symbol + VLC_SYM_BIAS)`, or a second table
    /// `VLC_SUBTABLE_FLAG | (its index bits << 24) | its first entry`.
    primary: Vec<u32>,
    sub: Vec<u32>,
}

impl VlcTable {
    /// From the left-aligned codes in order: code, length, symbol.
    pub(super) fn new(codes: &[(u32, u8, i32)]) -> VlcTable {
        let mut primary = vec![0u32; 1 << VLC_PRIMARY_BITS];
        let mut sub = Vec::new();
        let pack_leaf = |sym: i32, len: u8| -> u32 {
            debug_assert!(len > 0 && len < 64);
            let biased = sym + VLC_SYM_BIAS;
            debug_assert!((0..0x0100_0000).contains(&biased));
            (u32::from(len) << 24) | (biased as u32)
        };
        let n = codes.len();
        let bucket_shift = 32 - VLC_PRIMARY_BITS;
        let mut idx = 0usize;
        for (p, slot) in primary.iter_mut().enumerate() {
            let lo = (p as u64) << bucket_shift;
            let hi = ((p + 1) as u64) << bucket_shift;
            while idx + 1 < n && u64::from(codes[idx + 1].0) <= lo {
                idx += 1;
            }
            let next_start = if idx + 1 < n {
                u64::from(codes[idx + 1].0)
            } else {
                1u64 << 32
            };
            if next_start >= hi {
                *slot = pack_leaf(codes[idx].2, codes[idx].1);
                continue;
            }
            let mut j = idx;
            let mut max_len = 0u8;
            while j < n && u64::from(codes[j].0) < hi {
                max_len = max_len.max(codes[j].1);
                j += 1;
            }
            let sub_bits = usize::from(max_len) - VLC_PRIMARY_BITS;
            let sub_len = 1usize << sub_bits;
            let base = sub.len();
            sub.resize(base + sub_len, 0);
            let sub_shift = 32 - usize::from(max_len);
            let mut k = idx;
            while k < j {
                let start = u64::from(codes[k].0).max(lo);
                let end = if k + 1 < n {
                    u64::from(codes[k + 1].0)
                } else {
                    1u64 << 32
                }
                .min(hi);
                let a = ((start - lo) >> sub_shift) as usize;
                let b = ((end - lo) >> sub_shift) as usize;
                let entry = pack_leaf(codes[k].2, codes[k].1);
                sub[base + a..base + b].fill(entry);
                k += 1;
            }
            *slot = VLC_SUBTABLE_FLAG | ((sub_bits as u32) << 24) | (base as u32);
        }
        VlcTable { primary, sub }
    }

    #[inline(always)]
    pub(super) fn read(&self, bits: &mut Bits) -> i32 {
        let (len, symbol) = self.look(bits.peek32());
        bits.pos += len as usize;
        symbol
    }

    /// The code the word `v` begins with: its length and its symbol.
    #[inline(always)]
    pub(super) fn look(&self, v: u32) -> (u32, i32) {
        let mut e = self.primary[(v >> (32 - VLC_PRIMARY_BITS)) as usize];
        if e & VLC_SUBTABLE_FLAG != 0 {
            let sub_bits = (e >> 24) & 0x7f;
            let base = (e & 0x00ff_ffff) as usize;
            e = self.sub[base + ((v << VLC_PRIMARY_BITS) >> (32 - sub_bits)) as usize];
        }
        (e >> 24, (e & 0x00ff_ffff) as i32 - VLC_SYM_BIAS)
    }
}

/// [`super::imdct_half`] with everything but the samples made once.
pub(super) fn imdct_half(input: &[f32], out: &mut [f32], scale: f32) {
    let n = input.len();
    let m = n / 2;
    let rotations = &rotations()[log2(FRAME_SAMPLES / n) as usize];
    let (mut re, mut im) = ([0f64; FRAME_SAMPLES / 2], [0f64; FRAME_SAMPLES / 2]);
    let (re, im) = (&mut re[..m], &mut im[..m]);
    // The pre-rotation, each point stored at its bit-reversed place, where
    // the transform's permutation would move it.
    let pre = rotations.pre_re.iter().zip(&rotations.pre_im).zip(&rotations.reversed);
    for (k, ((&c, &s), &to)) in pre.enumerate() {
        let (a, b) = (input[2 * k] as f64, input[n - 1 - 2 * k] as f64);
        re[to as usize] = a * c - b * s;
        im[to as usize] = a * s + b * c;
    }
    rotations.butterflies(re, im);
    let post = rotations.post_re.iter().zip(&rotations.post_im);
    for (k, ((&re, &im), (&c, &s))) in re.iter().zip(im.iter()).zip(post).enumerate() {
        let (wr, wi) = (re * c - im * s, re * s + im * c);
        out[n - 1 - 2 * k] = (wr as f32) * scale;
        out[2 * k] = -(wi as f32) * scale;
    }
}

/// Everything [`imdct_half`] needs for one size `n` that does not depend on
/// the coefficients: the pre-rotation `exp(-iπk/n)` and post-rotation
/// `exp(-iπ(4k+1)/4n)` of each of the n/2 FFT points, the FFT's bit-reversed
/// order and its butterfly rotations. Each value is computed with the same
/// expression (for the butterflies the same running product) the transform
/// used to work out on every call, so it gives the same bits.
struct Rotations {
    pre_re: Vec<f64>,
    pre_im: Vec<f64>,
    post_re: Vec<f64>,
    post_im: Vec<f64>,
    /// Where the bit-reversal permutation puts each point.
    reversed: Vec<u16>,
    /// The butterfly rotations of every stage, the stage of length `len`
    /// starting at `len / 2 - 1`.
    twiddle_re: Vec<f64>,
    twiddle_im: Vec<f64>,
}

impl Rotations {
    fn new(n: usize) -> Rotations {
        let m = n / 2;
        let (pre_re, pre_im) = (0..m)
            .map(|k| {
                let (s, c) = (-std::f64::consts::PI * k as f64 / n as f64).sin_cos();
                (c, s)
            })
            .unzip();
        let (post_re, post_im) = (0..m)
            .map(|k| {
                let (s, c) =
                    (-std::f64::consts::PI * (4 * k + 1) as f64 / (4 * n) as f64).sin_cos();
                (c, s)
            })
            .unzip();
        // The swaps of the in-place bit-reversal, applied to the identity.
        let mut reversed: Vec<u16> = (0..m as u16).collect();
        let mut j = 0;
        for i in 1..m {
            let mut bit = m >> 1;
            while j & bit != 0 {
                j ^= bit;
                bit >>= 1;
            }
            j |= bit;
            if i < j {
                reversed.swap(i, j);
            }
        }
        let mut twiddle_re = Vec::with_capacity(m.saturating_sub(1));
        let mut twiddle_im = Vec::with_capacity(m.saturating_sub(1));
        let mut len = 2;
        while len <= m {
            let (ws, wc) = (-2.0 * std::f64::consts::PI / len as f64).sin_cos();
            let (mut cr, mut ci) = (1.0, 0.0);
            for _ in 0..len / 2 {
                twiddle_re.push(cr);
                twiddle_im.push(ci);
                (cr, ci) = (cr * wc - ci * ws, cr * ws + ci * wc);
            }
            len <<= 1;
        }
        Rotations {
            pre_re,
            pre_im,
            post_re,
            post_im,
            reversed,
            twiddle_re,
            twiddle_im,
        }
    }

    /// The butterfly stages of an in-place radix-2 forward DFT
    /// (`exp(-2πi nk/N)`) on points already in bit-reversed order. The first
    /// three stages have blocks too small for a loop of their own each: they
    /// are done in eight points at a time, all of it unrolled.
    fn butterflies(&self, re: &mut [f64], im: &mut [f64]) {
        let mut w = [(0f64, 0f64); 7];
        for (w, (&re, &im)) in w.iter_mut().zip(self.twiddle_re.iter().zip(&self.twiddle_im)) {
            *w = (re, im);
        }
        for (re, im) in re.as_chunks_mut::<8>().0.iter_mut().zip(im.as_chunks_mut::<8>().0) {
            small::<1>(re, im, &w);
            small::<2>(re, im, &w);
            small::<4>(re, im, &w);
        }
        let mut half = 8;
        while 2 * half <= re.len() {
            let wr = self.twiddle_re[half - 1..][..half].as_chunks::<4>().0;
            let wi = self.twiddle_im[half - 1..][..half].as_chunks::<4>().0;
            #[cfg(target_arch = "x86_64")]
            if std::arch::is_x86_feature_detected!("avx2") {
                // SAFETY: the processor has AVX2.
                unsafe { stage_avx2(re, im, wr, wi) };
                half *= 2;
                continue;
            }
            stage(re, im, wr, wi);
            half *= 2;
        }
    }
}

/// The stage with blocks of `2 * HALF` within eight points; `w` holds the
/// rotations of the first three stages.
#[inline(always)]
fn small<const HALF: usize>(re: &mut [f64; 8], im: &mut [f64; 8], w: &[(f64, f64); 7]) {
    for block in 0..4 / HALF {
        for k in 0..HALF {
            let (a, b) = (2 * HALF * block + k, 2 * HALF * block + k + HALF);
            let (cr, ci) = w[HALF - 1 + k];
            let (tr, ti) = (re[b] * cr - im[b] * ci, re[b] * ci + im[b] * cr);
            (re[b], im[b]) = (re[a] - tr, im[a] - ti);
            (re[a], im[a]) = (re[a] + tr, im[a] + ti);
        }
    }
}

/// One stage whose blocks are twice as long as `wr` (and `wi`): `a + w·b`
/// into each block's first half, `a − w·b` into its second.
fn stage(re: &mut [f64], im: &mut [f64], wr: &[[f64; 4]], wi: &[[f64; 4]]) {
    let half = 4 * wr.len();
    let (wr, wi) = (wr.as_flattened(), wi.as_flattened());
    for (re, im) in re.chunks_exact_mut(2 * half).zip(im.chunks_exact_mut(2 * half)) {
        for k in 0..half {
            let (b, cr, ci) = (k + half, wr[k], wi[k]);
            let (tr, ti) = (re[b] * cr - im[b] * ci, re[b] * ci + im[b] * cr);
            (re[b], im[b]) = (re[k] - tr, im[k] - ti);
            (re[k], im[k]) = (re[k] + tr, im[k] + ti);
        }
    }
}

/// [`stage`], four at a time: the same operations, none fused.
#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2")]
fn stage_avx2(re: &mut [f64], im: &mut [f64], wr: &[[f64; 4]], wi: &[[f64; 4]]) {
    use std::arch::x86_64::*;
    let half = 4 * wr.len();
    for (re, im) in re.chunks_exact_mut(2 * half).zip(im.chunks_exact_mut(2 * half)) {
        let ((are, bre), (aim, bim)) = (re.split_at_mut(half), im.split_at_mut(half));
        let a = are.as_chunks_mut::<4>().0.iter_mut().zip(aim.as_chunks_mut::<4>().0);
        let b = bre.as_chunks_mut::<4>().0.iter_mut().zip(bim.as_chunks_mut::<4>().0);
        for (((ar, ai), (br, bi)), (cr, ci)) in a.zip(b).zip(wr.iter().zip(wi)) {
            // SAFETY: arrays of four doubles, read and written unaligned.
            unsafe {
                let (cr, ci) = (_mm256_loadu_pd(cr.as_ptr()), _mm256_loadu_pd(ci.as_ptr()));
                let (xr, xi) = (_mm256_loadu_pd(br.as_ptr()), _mm256_loadu_pd(bi.as_ptr()));
                let tr = _mm256_sub_pd(_mm256_mul_pd(xr, cr), _mm256_mul_pd(xi, ci));
                let ti = _mm256_add_pd(_mm256_mul_pd(xr, ci), _mm256_mul_pd(xi, cr));
                let (yr, yi) = (_mm256_loadu_pd(ar.as_ptr()), _mm256_loadu_pd(ai.as_ptr()));
                _mm256_storeu_pd(br.as_mut_ptr(), _mm256_sub_pd(yr, tr));
                _mm256_storeu_pd(bi.as_mut_ptr(), _mm256_sub_pd(yi, ti));
                _mm256_storeu_pd(ar.as_mut_ptr(), _mm256_add_pd(yr, tr));
                _mm256_storeu_pd(ai.as_mut_ptr(), _mm256_add_pd(yi, ti));
            }
        }
    }
}

/// [`Rotations`] for subframes of 512, 256 and 128 samples (`FRAME_SAMPLES >> i`).
fn rotations() -> &'static [Rotations; 3] {
    static ROTATIONS: OnceLock<[Rotations; 3]> = OnceLock::new();
    ROTATIONS.get_or_init(|| {
        [
            Rotations::new(FRAME_SAMPLES),
            Rotations::new(FRAME_SAMPLES / 2),
            Rotations::new(FRAME_SAMPLES / 4),
        ]
    })
}

const QUANT_MIN: i32 = -64;
const QUANT_LEN: usize = 320;

pub(super) fn quant_table() -> &'static [f32; QUANT_LEN] {
    static QUANT: OnceLock<[f32; QUANT_LEN]> = OnceLock::new();
    QUANT.get_or_init(|| {
        std::array::from_fn(|i| 10f32.powf((i as i32 + QUANT_MIN) as f32 / 20.0))
    })
}

/// `10^(exp / 20)`.
#[inline]
pub(super) fn quantiser(table: &[f32; QUANT_LEN], exp: i32) -> f32 {
    usize::try_from(exp - QUANT_MIN)
        .ok()
        .and_then(|i| table.get(i).copied())
        .unwrap_or_else(|| 10f32.powf(exp as f32 / 20.0))
}

#[cfg(test)]
mod tests {
    use super::super::{
        Decoder, LENGTH_BITS, PACKET_BYTES, Walk, codes, imdct_half as imdct_half_before, read_frame_walking, read_frame_with,
    };
    use super::*;

    struct Rng(u64);

    impl Rng {
        fn next(&mut self) -> u64 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            self.0
        }
        fn below(&mut self, n: usize) -> usize {
            ((self.next() >> 16) % n as u64) as usize
        }
    }

    /// Writes `value` as `n` bits, MSB first, at bit `pos`.
    fn put(data: &mut [u8], pos: &mut usize, n: u32, value: u32) {
        for i in (0..n).rev() {
            let bit = 0x80u8 >> (*pos % 8);
            if value >> i & 1 == 1 {
                data[*pos / 8] |= bit;
            } else {
                data[*pos / 8] &= !bit;
            }
            *pos += 1;
        }
    }

    /// The tables give the search's symbol and length on every code's first
    /// and last words and on noise, near the data's end too.
    #[test]
    fn the_tables_read_the_searchs_symbols() {
        let c = codes();
        let mut rng = Rng(0x9e37_79b9_7f4a_7c15);
        for (which, vlc) in [&c.scale, &c.scale_rl, &c.coef[0], &c.coef[1], &c.vec4, &c.vec2, &c.vec1].into_iter().enumerate() {
            let mut words: Vec<u32> = vlc.codes.iter().flat_map(|c| [c.0.wrapping_sub(1), c.0, c.0 + 1]).collect();
            words.extend((0..8192).map(|_| rng.next() as u32));
            for v in words {
                for after in [0, 8] {
                    let mut data = v.to_be_bytes().to_vec();
                    data.extend(std::iter::repeat_n(0xa5, after));
                    let read = |fast| {
                        let mut bits = Bits { data: &data, pos: 0, end: 32, fast };
                        (vlc.read(&mut bits), bits.pos)
                    };
                    assert_eq!(read(true), read(false), "code {which}, {v:#010x}");
                }
            }
        }
    }

    #[test]
    fn peeks_are_the_same_at_every_place() {
        let mut rng = Rng(77);
        let data: Vec<u8> = (0..24).map(|_| rng.next() as u8).collect();
        for pos in 0..24 * 8 + 70 {
            let at = |fast| Bits { data: &data, pos, end: 0, fast }.peek32();
            assert_eq!(at(true), at(false), "bit {pos}");
        }
    }

    /// Frames gathered by bytes are those gathered by bits, with the next
    /// one's place: noise packets with headers that skip others' packets,
    /// from every kind of start, whole and cut short.
    #[test]
    fn frames_gather_the_same() {
        let mut rng = Rng(0x1234_5678);
        let (mut some, mut none, mut crossing) = (0, 0, 0);
        for _ in 0..400 {
            let packets = 2 + rng.below(6);
            let mut data: Vec<u8> = (0..packets * PACKET_BYTES).map(|_| rng.next() as u8).collect();
            for p in 0..packets {
                let header = (rng.below(5) as u32) << 26 | (rng.below(900) as u32) << 11 | rng.below(3) as u32;
                data[p * PACKET_BYTES..][..4].copy_from_slice(&header.to_be_bytes());
            }
            for _ in 0..40 {
                let packet_at = rng.below(packets);
                let in_packet = if rng.below(2) == 0 { HEADER_BITS + rng.below(PACKET_BITS - HEADER_BITS) } else { PACKET_BITS - 1 - rng.below(40) };
                let start = packet_at * PACKET_BITS + in_packet;
                if start % PACKET_BITS + (LENGTH_BITS as usize) < PACKET_BITS {
                    let mut pos = start;
                    let length = [rng.below(20), 200 + rng.below(4000), rng.below(0x7fff)][rng.below(3)];
                    put(&mut data, &mut pos, LENGTH_BITS, length as u32);
                }
                let cut = if rng.below(4) == 0 { rng.below(data.len()) } else { data.len() };
                let read = |fast| read_frame_with(&data[..cut], start, fast).map(|f| (f.data, f.bits, f.start, f.next));
                let (by_bits, by_bytes) = (read(false), read(true));
                assert_eq!(by_bits, by_bytes, "start {start}, {cut} bytes");
                match by_bits {
                    Some((_, bits, ..)) => {
                        some += 1;
                        crossing += usize::from(start % PACKET_BITS + bits > PACKET_BITS);
                    }
                    None => none += 1,
                }
            }
        }
        assert!(some > 1000 && none > 1000 && crossing > 300, "{some} {none} {crossing}");
    }

    #[test]
    fn the_transform_gives_the_same_bits() {
        let mut rng = Rng(0x9e37_79b9);
        for n in [512, 256, 128] {
            for _ in 0..64 {
                let input: Vec<f32> = (0..n).map(|_| (rng.next() as u32 as f32 / u32::MAX as f32 - 0.5) * 2f32.powi(rng.below(24) as i32 - 4)).collect();
                let scale = 2.0 / n as f32 / 32768.0;
                let (mut before, mut now) = (vec![0f32; n], vec![0f32; n]);
                imdct_half_before(&input, &mut before, scale);
                imdct_half(&input, &mut now, scale);
                assert!(before.iter().zip(&now).all(|(a, b)| a.to_bits() == b.to_bits()), "n {n}");
            }
        }
    }

    #[test]
    fn a_stage_is_the_same_with_and_without_avx2() {
        if !std::arch::is_x86_feature_detected!("avx2") {
            return;
        }
        let mut rng = Rng(3);
        let mut data = |n: usize| (0..n).map(|_| rng.next() as i32 as f64 / 1e7).collect::<Vec<f64>>();
        let (wr, wi) = (data(32), data(32));
        let (wr, wi) = (wr.as_chunks::<4>().0, wi.as_chunks::<4>().0);
        let (mut a, mut b) = (data(256), data(256));
        let (mut c, mut d) = (a.clone(), b.clone());
        stage(&mut a, &mut b, wr, wi);
        // SAFETY: the processor has AVX2.
        unsafe { stage_avx2(&mut c, &mut d, wr, wi) };
        assert!(a.iter().chain(&b).zip(c.iter().chain(&d)).all(|(x, y)| x.to_bits() == y.to_bits()));
    }

    #[test]
    fn quantisers_are_the_powers() {
        for exp in -400..600 {
            assert_eq!(quantiser(quant_table(), exp).to_bits(), 10f32.powf(exp as f32 / 20.0).to_bits(), "{exp}");
        }
    }

    /// A stereo frame that decodes: one 512-sample subframe, the stereo
    /// transform, scale factors, 64 vector-coded coefficients a channel and
    /// run-coded ones after, drawn from `rng`.
    fn stereo_frame(rng: &mut Rng, decoder: &Decoder) -> (Vec<u8>, usize) {
        let c = codes();
        let (mut frame, mut at) = (vec![0u8; 2048], 0);
        let w = &mut frame;
        put(w, &mut at, LENGTH_BITS, 0);
        // Fixed tiling, 512 samples, no post transform, gain, no trim, no
        // fill, reserved, transform with every band, both channels coded,
        // counts given.
        for (bits, value) in [(1, 1), (1, 0), (1, 0), (8, 0), (1, 0), (1, 0), (1, 0), (1, 0), (1, 0), (1, 1), (1, 1), (1, 1), (1, 1), (8, 16), (8, 16)] {
            put(w, &mut at, bits, value);
        }
        put(w, &mut at, 6, rng.below(31) as u32); // quantiser step
        put(w, &mut at, 3 + 2, 0); // no modifiers
        let code = |w: &mut [u8], at: &mut usize, (code, len, _): (u32, u8, i32)| put(w, at, len.into(), code >> (32 - u32::from(len)));
        for _ in 0..2 {
            put(w, &mut at, 2, 0);
            for _ in 0..decoder.num_sfb[0] {
                let near: Vec<_> = c.scale.codes.iter().filter(|c| (-2..=2).contains(&c.2)).copied().collect();
                let k = rng.below(near.len());
                code(w, &mut at, near[k]);
            }
        }
        for _ in 0..2 {
            put(w, &mut at, 1, 0);
            for _ in 0..16 {
                let k = c.vec4.codes.iter().copied().filter(|c| c.2 > 0).nth(rng.below(40)).unwrap();
                code(w, &mut at, k);
                let signs = [0, 4, 8, 12].iter().filter(|&&s| k.2 >> s & 15 != 0).count() as u32;
                put(w, &mut at, signs, rng.next() as u32 & ((1 << signs) - 1));
            }
            for _ in 0..rng.below(30) {
                let k = c.coef[0].codes.iter().copied().filter(|c| c.2 > 1).nth(rng.below(30)).unwrap();
                code(w, &mut at, k);
                put(w, &mut at, 1, rng.next() as u32 & 1);
            }
            let end = *c.coef[0].codes.iter().find(|c| c.2 == 1).unwrap();
            code(w, &mut at, end);
        }
        let bits = at + 8;
        put(&mut frame, &mut 0, LENGTH_BITS, bits as u32);
        (frame, bits)
    }

    /// Whole frames decode to the same samples and the same errors: ones that
    /// are right, the same damaged, and noise, and a stream's end; one decoder
    /// changes its ways (`fast`, and `wide.rs`'s) from frame to frame, as the
    /// cuts may.
    #[test]
    fn frames_decode_to_the_same_samples() {
        let mut rng = Rng(0xfeed_f00d);
        let (mut good, mut bad, mut loud) = (0, 0, 0);
        for channels in [2usize, 1] {
            let mut before = Decoder::new(channels, 48_000);
            let mut now = before.clone();
            let mut turns = before.clone();
            now.fast = true;
            let mut wide = now.clone();
            wide.wide = true;
            for i in 0..600 {
                let (mut frame, bits) = if i % 5 == 4 {
                    let frame: Vec<u8> = (0..700).map(|_| rng.next() as u8).collect();
                    (frame, 700 * 8)
                } else {
                    stereo_frame(&mut rng, &before)
                };
                if i % 5 == 3 {
                    let k = 2 + rng.below(bits / 8 - 2);
                    frame[k] ^= 1 << rng.below(8);
                }
                let mut out = [vec![], vec![], vec![], vec![]];
                turns.fast = rng.below(2) == 0;
                turns.wide = rng.below(2) == 0;
                let said = before.decode(&frame, bits, &mut out[0]);
                assert_eq!(now.decode(&frame, bits, &mut out[1]), said, "frame {i}");
                assert_eq!(turns.decode(&frame, bits, &mut out[2]), said, "frame {i}");
                assert_eq!(wide.decode(&frame, bits, &mut out[3]), said, "frame {i}");
                if i % 50 == 49 {
                    for (decoder, out) in [&mut before, &mut now, &mut turns, &mut wide].into_iter().zip(&mut out) {
                        decoder.flush(out);
                    }
                }
                assert!(out[1..].iter().all(|o| *o == out[0]), "{channels} channels, frame {i}: samples differ");
                *if said.is_ok() { &mut good } else { &mut bad } += 1;
                loud += usize::from(out[0].iter().any(|&s| s.unsigned_abs() > 50));
            }
        }
        assert!(good > 300 && bad > 100 && loud > 200, "{good} good, {bad} bad, {loud} loud");
    }

    /// Both ways over frames that decode; run on the release build:
    /// `cargo test --release -p larp-formats --lib timing_ -- --ignored --nocapture`.
    #[test]
    #[ignore = "timing"]
    fn timing_xma() {
        let mut rng = Rng(5);
        let mut decoder = Decoder::new(2, 48_000);
        let frames: Vec<_> = (0..64).map(|_| stereo_frame(&mut rng, &decoder)).collect();
        for n in [512, 128] {
            let input: Vec<f32> = (0..n).map(|_| rng.next() as i32 as f32 / 1e5).collect();
            let mut time = |f: fn(&[f32], &mut [f32], f32)| {
                let mut out = vec![0f32; n];
                let mut best = f64::MAX;
                for _ in 0..200 {
                    let started = std::time::Instant::now();
                    for _ in 0..16 {
                        f(std::hint::black_box(&input), std::hint::black_box(&mut out), 1e-6);
                    }
                    best = best.min(started.elapsed().as_secs_f64() * 1e6 / 16.0);
                }
                best
            };
            let (old, new) = (time(imdct_half_before), time(imdct_half));
            println!("timing XMA transform {n}: {old:.2} us before, {new:.2} after, {:.2}x", old / new);
        }
        // A packet stream of the same frames, to gather them from.
        let mut data = vec![0u8; PACKET_BYTES];
        let at = HEADER_BITS + 3;
        put(&mut data, &mut { at }, LENGTH_BITS, 3000);
        let mut out = Vec::new();
        let mut time = |fast: bool, wide: bool| {
            (decoder.fast, decoder.wide) = (fast, wide);
            let (mut bits, mut walk) = (Vec::new(), Walk::default());
            let mut best = [f64::MAX; 2];
            for _ in 0..40 {
                let started = std::time::Instant::now();
                for _ in &frames {
                    let data = std::hint::black_box(&data);
                    if wide {
                        std::hint::black_box(read_frame_walking(data, at, &mut bits, &mut walk));
                    } else {
                        std::hint::black_box(read_frame_with(data, at, fast));
                    }
                }
                best[0] = best[0].min(started.elapsed().as_secs_f64());
                let started = std::time::Instant::now();
                for (frame, bits) in &frames {
                    out.clear();
                    let _ = decoder.decode(std::hint::black_box(frame), *bits, &mut out);
                }
                best[1] = best[1].min(started.elapsed().as_secs_f64());
            }
            best.map(|s| s * 1e6 / frames.len() as f64)
        };
        let ways = [time(false, false), time(true, false), time(true, true)];
        for (way, [gather, decode]) in ["before", "fast", "fast and wide"].into_iter().zip(ways) {
            println!("timing XMA, {way}: gather {gather:.2} us a frame, decode {decode:.2} us a frame");
        }
    }
}
