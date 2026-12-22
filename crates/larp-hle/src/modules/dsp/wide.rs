//! CGBJ C3BV (`sixty::CUT_REVERB`): a reverb block's sums and butterflies
//! made with fewer loads and stores, where the processor has AVX2: four of
//! the response's partitions added to the sum while it stays in a register
//! ([`sum`]), and the half-size transform's butterflies four at a time
//! ([`run`]). The same operations on the same values in the same order as
//! `real.rs` has them, none fused, so the same bits: the spectra a convolver
//! keeps are the same either way, and the cut may change between blocks.
//!
//! The groups are vodka's (its commits b46d00b and 65b95b1,
//! `crates/larp-hle/src/modules/dsp.rs` `group`), GPL-3.0-or-later, on our
//! interleaved half-size spectra. Without its fused operations and its
//! skipping of silent spectra, which change bits. See
//! docs/topics/bv-ports.md "reverb".

use std::sync::OnceLock;

use super::conv::N;
use super::real::{C, M, add_product};

// A complex value is its two floats one after the other, as the vectors take
// them (Rust leaves a tuple's order open; this one is as written, or nothing
// is built).
const _: () = assert!(size_of::<C>() == 8 && std::mem::offset_of!(C, 0) == 0 && std::mem::offset_of!(C, 1) == 4);

/// The spectra of `ring` (the newest at `pos`, older ones before it) times
/// the partitions of `ir`, each `N` floats, added to `acc` in the
/// partitions' order: what [`add_product`] for each gives.
pub(super) fn sum(acc: &mut [f32], ring: &[f32], ir: &[f32], pos: usize) {
    let partitions = ir.len() / N;
    let slot = |k: usize| (pos + partitions - k) % partitions;
    let mut done = 0;
    #[cfg(target_arch = "x86_64")]
    if std::arch::is_x86_feature_detected!("avx2") {
        let acc = acc.as_chunks_mut::<8>().0;
        let ring = ring.as_chunks::<8>().0.as_chunks::<{ N / 8 }>().0;
        let ir = ir.as_chunks::<8>().0.as_chunks::<{ N / 8 }>().0;
        while done + 4 <= partitions {
            let pairs = std::array::from_fn(|i| (&ring[slot(done + i)], &ir[done + i]));
            // SAFETY: the processor has AVX2.
            unsafe { avx2::add_four(acc, pairs) };
            done += 4;
        }
    }
    for k in done..partitions {
        add_product(acc, &ring[slot(k) * N..][..N], &ir[k * N..][..N]);
    }
}

/// Every stage's factors one after the other, for each direction: the stage
/// of `half` butterflies a run has them at `half - 1`.
struct Factors {
    forward: Vec<[f32; 2]>,
    inverse: Vec<[f32; 2]>,
}

/// From the transform's `(cos, sin)` of 2πk/M ([`super::real::RealFft`]).
fn factors(twiddles: &[C]) -> &'static Factors {
    static FACTORS: OnceLock<Factors> = OnceLock::new();
    FACTORS.get_or_init(|| {
        let stages = (0..M.trailing_zeros()).map(|stage| 1usize << stage);
        let inverse: Vec<[f32; 2]> =
            stages.flat_map(|half| (0..half).map(move |j| twiddles[j * (M / 2 / half)])).map(|(c, s)| [c, s]).collect();
        Factors { forward: inverse.iter().map(|&[c, s]| [c, -s]).collect(), inverse }
    })
}

/// The butterflies of the `M`-point transform over `buf`, its points in
/// bit-reversed order; false without AVX2, and nothing done.
pub(super) fn run(buf: &mut [C], twiddles: &[C], inverse: bool) -> bool {
    #[cfg(target_arch = "x86_64")]
    if std::arch::is_x86_feature_detected!("avx2") {
        let buf = &mut buf[..M];
        // SAFETY: a value is two floats in order (above), so as many arrays of two.
        let buf = unsafe { std::slice::from_raw_parts_mut(buf.as_mut_ptr().cast::<[f32; 2]>(), buf.len()) };
        let factors = factors(twiddles);
        let factors = if inverse { &factors.inverse } else { &factors.forward };
        // SAFETY: the processor has AVX2.
        unsafe { avx2::butterflies(buf, factors) };
        return true;
    }
    false
}

#[cfg(target_arch = "x86_64")]
mod avx2 {
    use std::arch::x86_64::*;

    use super::N;

    /// `x` times `h`, four complex values each: (xr hr - xi hi, xr hi + xi hr).
    #[target_feature(enable = "avx2")]
    #[inline]
    fn product(x: __m256, h: __m256) -> __m256 {
        let by_real = _mm256_mul_ps(_mm256_moveldup_ps(x), h);
        let by_imaginary = _mm256_mul_ps(_mm256_movehdup_ps(x), _mm256_permute_ps::<0b10_11_00_01>(h));
        _mm256_addsub_ps(by_real, by_imaginary)
    }

    /// `acc` and the four products, first to last.
    #[target_feature(enable = "avx2")]
    pub(super) fn add_four(acc: &mut [[f32; 8]], pairs: [(&[[f32; 8]; N / 8], &[[f32; 8]; N / 8]); 4]) {
        for (i, acc) in acc.iter_mut().take(N / 8).enumerate() {
            // SAFETY: arrays of eight floats, read and written unaligned.
            unsafe {
                let mut sum = _mm256_loadu_ps(acc.as_ptr());
                for (x, h) in pairs {
                    sum = _mm256_add_ps(sum, product(_mm256_loadu_ps(x[i].as_ptr()), _mm256_loadu_ps(h[i].as_ptr())));
                }
                _mm256_storeu_ps(acc.as_mut_ptr(), sum);
            }
        }
    }

    /// Four butterflies: `a` and `b` turned by `w`, their sum and difference.
    #[target_feature(enable = "avx2")]
    #[inline]
    fn four(a: __m256, b: __m256, w: __m256) -> (__m256, __m256) {
        let t = product(b, w);
        (_mm256_add_ps(a, t), _mm256_sub_ps(a, t))
    }

    /// Every stage, `factors` as [`super::Factors`] has them. The first two
    /// have their turns by 1 and by a quarter multiplied out like the others:
    /// left out, zeros would change their signs.
    #[target_feature(enable = "avx2")]
    pub(super) fn butterflies(buf: &mut [[f32; 2]], factors: &[[f32; 2]]) {
        let len = buf.len();
        let [w0, w1] = [factors[1], factors[2]];
        let first = _mm256_setr_ps(
            factors[0][0], factors[0][1], factors[0][0], factors[0][1], factors[0][0], factors[0][1], factors[0][0], factors[0][1],
        );
        let second = _mm256_setr_ps(w0[0], w0[1], w1[0], w1[1], w0[0], w0[1], w1[0], w1[1]);
        for run in buf.as_chunks_mut::<8>().0 {
            let at = run.as_mut_ptr().cast::<f32>();
            // SAFETY: eight values of two floats, read and written unaligned.
            unsafe {
                let (x, y) = (_mm256_castps_pd(_mm256_loadu_ps(at)), _mm256_castps_pd(_mm256_loadu_ps(at.add(8))));
                // Neighbours: each register's values are a, b, a, b.
                let a = _mm256_castpd_ps(_mm256_unpacklo_pd(x, y));
                let b = _mm256_castpd_ps(_mm256_unpackhi_pd(x, y));
                let (a, b) = four(a, b, first);
                let (a, b) = (_mm256_castps_pd(a), _mm256_castps_pd(b));
                let x = _mm256_castpd_ps(_mm256_unpacklo_pd(a, b));
                let y = _mm256_castpd_ps(_mm256_unpackhi_pd(a, b));
                // Two apart: a, a, b, b.
                let a = _mm256_permute2f128_ps::<0x20>(x, y);
                let b = _mm256_permute2f128_ps::<0x31>(x, y);
                let (a, b) = four(a, b, second);
                _mm256_storeu_ps(at, _mm256_permute2f128_ps::<0x20>(a, b));
                _mm256_storeu_ps(at.add(8), _mm256_permute2f128_ps::<0x31>(a, b));
            }
        }
        let mut half = 4;
        while half < len {
            let w = factors[half - 1..][..half].as_chunks::<4>().0;
            for run in buf.chunks_exact_mut(2 * half) {
                let (low, high) = run.split_at_mut(half);
                let pairs = low.as_chunks_mut::<4>().0.iter_mut().zip(high.as_chunks_mut::<4>().0);
                for ((a, b), w) in pairs.zip(w) {
                    let (a, b) = (a.as_mut_ptr().cast::<f32>(), b.as_mut_ptr().cast::<f32>());
                    // SAFETY: four values of two floats each, read and written unaligned.
                    unsafe {
                        let w = _mm256_loadu_ps(w.as_ptr().cast());
                        let (sum, difference) = four(_mm256_loadu_ps(a), _mm256_loadu_ps(b), w);
                        _mm256_storeu_ps(a, sum);
                        _mm256_storeu_ps(b, difference);
                    }
                }
            }
            half *= 2;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::conv::{BLOCK, Convolver};
    use super::super::real::real_fft;
    use super::*;

    /// Floats of every size down to denormal ones, both signs, a sixth of
    /// them zeros of either sign.
    fn noise(seed: u64) -> impl FnMut() -> f32 {
        let mut s = seed;
        move || {
            s ^= s << 13;
            s ^= s >> 7;
            s ^= s << 17;
            let sign = if s & 1 == 0 { 1.0 } else { -1.0 };
            match s >> 8 & 0xff {
                0..43 => sign * 0.0,
                43..90 => sign * (s >> 40) as f32 * 2f32.powi(-24 - (s >> 16 & 127) as i32),
                _ => sign * (s >> 40) as f32 / (1u64 << 24) as f32,
            }
        }
    }

    fn same(a: &[f32], b: &[f32]) -> bool {
        a.len() == b.len() && a.iter().zip(b).all(|(a, b)| a.to_bits() == b.to_bits())
    }

    /// For every number of partitions, whole groups and rests, and wherever
    /// the newest spectrum is.
    #[test]
    fn the_sum_in_groups_is_the_same_bits() {
        let mut next = noise(0x5EED);
        for partitions in 1..=13usize {
            let ring: Vec<f32> = (0..partitions * N).map(|_| next()).collect();
            let ir: Vec<f32> = (0..partitions * N).map(|_| next()).collect();
            for pos in 0..partitions {
                let mut each = vec![0.0; N];
                for k in 0..partitions {
                    let t = (pos + partitions - k) % partitions;
                    add_product(&mut each, &ring[t * N..][..N], &ir[k * N..][..N]);
                }
                let mut grouped = vec![0.0; N];
                sum(&mut grouped, &ring, &ir, pos);
                assert!(same(&each, &grouped), "{partitions} partitions, the newest at {pos}");
            }
        }
    }

    /// Both directions of the transform, on noise, on zeros of either sign
    /// and on one value alone: the spectra and the samples of either way.
    #[test]
    fn the_butterflies_give_the_same_bits() {
        let mut next = noise(77);
        let fft = real_fft();
        for round in 0..60 {
            let input: [f32; BLOCK] = match round {
                0 => [0.0; BLOCK],
                1 => [-0.0; BLOCK],
                2 => std::array::from_fn(|i| if i == 311 { 1.0 } else { 0.0 }),
                3 => std::array::from_fn(|i| if i % 2 == 0 { -0.0 } else { 0.0 }),
                _ => std::array::from_fn(|_| next()),
            };
            let both = [false, true].map(|wide| {
                let (mut work, mut slot) = (vec![(0.0, 0.0); N], vec![0.0; N]);
                fft.forward(&input, &mut work, &mut slot, wide);
                fft.inverse(&slot, &mut work, wide);
                (slot, work[..M].iter().flat_map(|&(a, b)| [a, b]).collect::<Vec<f32>>())
            });
            assert!(same(&both[0].0, &both[1].0), "spectra of round {round}");
            assert!(same(&both[0].1, &both[1].1), "samples of round {round}");
        }
    }

    /// Whole blocks of one stream with the cut off, on, and changed from
    /// block to block, on the half-size way and in turns with the full one:
    /// the same bits.
    #[test]
    fn blocks_are_the_same_whenever_the_cut_changes() {
        let mut next = noise(4242);
        for partitions in [1, 3, 4, 11] {
            let ir: Vec<f32> = (0..partitions * N).map(|_| next() * 0.1).collect();
            let [mut off, mut on, mut turns] = [0; 3].map(|_| Convolver::new(&ir).unwrap());
            on.wide = true;
            for block in 0..40 {
                let input: [f32; BLOCK] = if block % 9 == 5 { [0.0; BLOCK] } else { std::array::from_fn(|_| next()) };
                let gains = if block % 5 == 0 { [0.25, 1.0] } else { [1.0, 1.0] };
                let fast = block % 7 != 3;
                turns.wide = next() > 0.0;
                let mut out = [[0f32; BLOCK]; 3];
                for (convolver, out) in [&mut off, &mut on, &mut turns].into_iter().zip(&mut out) {
                    convolver.process(&input, gains, out, fast);
                }
                assert!(same(&out[0], &out[1]) && same(&out[0], &out[2]), "{partitions} partitions, block {block}");
            }
        }
    }
}
