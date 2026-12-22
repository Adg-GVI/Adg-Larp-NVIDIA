//! C3DROPIT (`sixty::CUT_AUDIO`): a reverb block's two transforms as half-size
//! (1024-point) complex transforms of the real signal packed in pairs, with a
//! pack or unpack of the spectrum: about half the transform work, the same
//! spectra and output up to float rounding. And the spectra's products summed
//! eight floats at a time where the processor has AVX2: the same operations
//! in the same order, so the same bits.
//!
//! The transform is from the fork DropItLikeItsHot (2409bb1, `dsp.rs`
//! `RealFft`), which has it from gamingwithhomie's larp #1824 by way of
//! uwutaube's #272. GPL-3.0-or-later. Without its test for samples that are
//! not finite, which the old way has not either.
//!
//! The block is still computed on the title's mixer thread. The fork hands it
//! to a thread of its own; not here: the mixer is time critical, and a block
//! that thread has begun and does not get to finish (the processors busy,
//! its priority ours) would hold the mixer up, and all sound with it. See
//! docs/topics/dropit-ports.md "cpu".

use std::sync::OnceLock;

use super::conv::{BLOCK, N};
use super::wide; // CGBJ C3BV

pub(super) type C = (f32, f32);

/// The half-size complex transform of the `N`-point real one.
pub(super) const M: usize = BLOCK;

pub(super) struct RealFft {
    /// `(cos, sin)` of 2πk/M for k in 0..M/2 (the M-point complex transform).
    twiddles: Vec<C>,
    /// Bit-reversal permutation for M.
    reversed: Vec<u16>,
    /// `(cos, sin)` of 2πk/N for k in 0..=M/2 (the real pack and unpack).
    real_twiddles: Vec<C>,
}

pub(super) fn real_fft() -> &'static RealFft {
    static FFT: OnceLock<RealFft> = OnceLock::new();
    FFT.get_or_init(|| {
        let bits = M.trailing_zeros();
        let turn = |k: usize, n: usize| {
            let a = 2.0 * std::f64::consts::PI * k as f64 / n as f64;
            (a.cos() as f32, a.sin() as f32)
        };
        RealFft {
            twiddles: (0..M / 2).map(|k| turn(k, M)).collect(),
            reversed: (0..M as u32).map(|i| (i.reverse_bits() >> (32 - bits)) as u16).collect(),
            real_twiddles: (0..=M / 2).map(|k| turn(k, N)).collect(),
        }
    })
}

impl RealFft {
    /// In place, unnormalized, `M` points. `wide` (CGBJ C3BV, `reverb`): its
    /// butterflies in vectors, the same bits.
    fn run(&self, buf: &mut [C], inverse: bool, wide: bool) {
        let buf = &mut buf[..M];
        for i in 0..M {
            let j = self.reversed[i] as usize;
            if i < j {
                buf.swap(i, j);
            }
        }
        if wide && wide::run(buf, &self.twiddles, inverse) {
            return;
        }
        let mut len = 2;
        while len <= M {
            let half = len / 2;
            let step = M / len;
            for run in buf.chunks_exact_mut(len) {
                let (low, high) = run.split_at_mut(half);
                for (j, (a, b)) in low.iter_mut().zip(high).enumerate() {
                    let (c, s) = self.twiddles[j * step];
                    let (wr, wi) = if inverse { (c, s) } else { (c, -s) };
                    let t = (b.0 * wr - b.1 * wi, b.0 * wi + b.1 * wr);
                    let was = *a;
                    *a = (was.0 + t.0, was.1 + t.1);
                    *b = (was.0 - t.0, was.1 - t.1);
                }
            }
            len *= 2;
        }
    }

    /// Bins 0..BLOCK of the `N`-point transform of `input` followed by
    /// `BLOCK` zeros, into `slot` (interleaved re/im, as the `N`-point
    /// transform's first `BLOCK` bins). `work`: at least `M` long. `wide` as
    /// [`RealFft::run`] has it.
    pub(super) fn forward(&self, input: &[f32; BLOCK], work: &mut [C], slot: &mut [f32], wide: bool) {
        for (w, pair) in work.iter_mut().zip(input.as_chunks::<2>().0) {
            *w = (pair[0], pair[1]);
        }
        work[BLOCK / 2..M].fill((0.0, 0.0));
        self.run(work, false, wide);
        slot[0] = work[0].0 + work[0].1;
        slot[1] = 0.0;
        slot[M] = work[M / 2].0;
        slot[M + 1] = -work[M / 2].1;
        for k in 1..M / 2 {
            let (ar, ai) = work[k];
            let (br, bi) = work[M - k];
            let (er, ei) = (0.5 * (ar + br), 0.5 * (ai - bi));
            let (or, oi) = (0.5 * (ai + bi), 0.5 * (br - ar));
            let (c, s) = self.real_twiddles[k];
            let (tr, ti) = (or * c + oi * s, oi * c - or * s);
            slot[2 * k] = er + tr;
            slot[2 * k + 1] = ei + ti;
            slot[2 * (M - k)] = er - tr;
            slot[2 * (M - k) + 1] = ti - ei;
        }
    }

    /// The real `N`-point inverse of the Hermitian spectrum whose bins
    /// 0..BLOCK are `acc` (interleaved; bin `BLOCK` zero; bin 0's imaginary
    /// part left out, as the real part of the full inverse leaves it),
    /// unnormalized: `work[n]` is samples `2n` and `2n + 1`.
    pub(super) fn inverse(&self, acc: &[f32], work: &mut [C], wide: bool) {
        let acc = &acc.as_chunks::<2>().0[..M];
        work[0] = (acc[0][0], acc[0][0]);
        work[M / 2] = (2.0 * acc[M / 2][0], -2.0 * acc[M / 2][1]);
        for k in 1..M / 2 {
            let [yr, yi] = acc[k];
            let [zr, zi] = acc[M - k];
            let (er, ei) = (yr + zr, yi - zi);
            let (dr, di) = (yr - zr, yi + zi);
            let (c, s) = self.real_twiddles[k];
            let (or, oi) = (dr * c - di * s, dr * s + di * c);
            work[k] = (er - oi, ei + or);
            work[M - k] = (er + oi, or - ei);
        }
        self.run(work, true, wide);
    }
}

/// `acc += x * h`, complex, each `N` floats interleaved re/im.
pub(super) fn add_product(acc: &mut [f32], x: &[f32], h: &[f32]) {
    #[cfg(target_arch = "x86_64")]
    if std::arch::is_x86_feature_detected!("avx2") {
        let (acc, x, h) = (acc.as_chunks_mut::<8>(), x.as_chunks::<8>(), h.as_chunks::<8>());
        debug_assert!(acc.1.is_empty() && acc.0.len() == x.0.len() && x.0.len() == h.0.len());
        // SAFETY: the processor has AVX2.
        return unsafe { add_product_avx2(acc.0, x.0, h.0) };
    }
    add_product_scalar(acc, x, h);
}

fn add_product_scalar(acc: &mut [f32], x: &[f32], h: &[f32]) {
    let pairs = x.as_chunks::<2>().0.iter().zip(h.as_chunks::<2>().0);
    for (acc, (&[xr, xi], &[hr, hi])) in acc.as_chunks_mut::<2>().0.iter_mut().zip(pairs) {
        acc[0] += xr * hr - xi * hi;
        acc[1] += xr * hi + xi * hr;
    }
}

#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2")]
fn add_product_avx2(acc: &mut [[f32; 8]], x: &[[f32; 8]], h: &[[f32; 8]]) {
    use std::arch::x86_64::*;
    for ((acc, x), h) in acc.iter_mut().zip(x).zip(h) {
        // SAFETY: arrays of eight floats, read and written unaligned.
        unsafe {
            let (x, h) = (_mm256_loadu_ps(x.as_ptr()), _mm256_loadu_ps(h.as_ptr()));
            let by_real = _mm256_mul_ps(_mm256_moveldup_ps(x), h);
            let by_imaginary = _mm256_mul_ps(_mm256_movehdup_ps(x), _mm256_permute_ps::<0b10_11_00_01>(h));
            let product = _mm256_addsub_ps(by_real, by_imaginary);
            _mm256_storeu_ps(acc.as_mut_ptr(), _mm256_add_ps(_mm256_loadu_ps(acc.as_ptr()), product));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::conv::Convolver;
    use super::*;

    fn noise(seed: u64) -> impl FnMut() -> f32 {
        let mut s = seed;
        move || {
            s ^= s << 13;
            s ^= s >> 7;
            s ^= s << 17;
            (s >> 40) as f32 / (1u64 << 23) as f32 - 1.0
        }
    }

    /// A response of `partitions`, each the spectrum of decaying noise in its
    /// first half, in the title's layout.
    fn response(partitions: usize) -> Vec<f32> {
        let mut next = noise(0x1234_5678_9ABC);
        let mut ir = Vec::new();
        let mut work = vec![(0.0, 0.0); N];
        for p in 0..partitions {
            let block: [f32; BLOCK] = std::array::from_fn(|i| next() * (-((p * BLOCK + i) as f32) / 9000.0).exp() * 0.05);
            let mut slot = vec![0.0; N];
            real_fft().forward(&block, &mut work, &mut slot, false);
            ir.extend(slot);
        }
        ir
    }

    #[test]
    fn products_are_the_same_bits() {
        let mut next = noise(99);
        let mut data = || (0..N).map(|_| next()).collect::<Vec<f32>>();
        let (x, h, start) = (data(), data(), data());
        let (mut a, mut b) = (start.clone(), start);
        add_product(&mut a, &x, &h);
        add_product_scalar(&mut b, &x, &h);
        assert!(a.iter().zip(&b).all(|(a, b)| a.to_bits() == b.to_bits()));
    }

    /// The half-size way gives the full one's output within a few parts in a
    /// million of the loudest sample (what the full transform itself is off
    /// by), for every block, also while the ways take turns over one stream.
    #[test]
    fn the_half_size_way_is_the_full_one_up_to_rounding() {
        let ir = response(12);
        let [mut old, mut new, mut turns] = [0; 3].map(|_| Convolver::new(&ir).unwrap());
        let mut next = noise(7);
        let (mut peak, mut worst, mut worst_turns) = (0f32, 0f32, 0f32);
        for block in 0..40 {
            let input: [f32; BLOCK] = match block {
                // Silence, a single sample, a constant, then noise.
                0 => [0.0; BLOCK],
                1 => std::array::from_fn(|i| f32::from(u8::from(i == 700))),
                2 => [0.5; BLOCK],
                _ => std::array::from_fn(|_| next()),
            };
            let gains = if block % 5 == 0 { [0.25, 1.0] } else { [1.0, 1.0] };
            let [mut a, mut b, mut c] = [[0f32; BLOCK]; 3];
            old.process(&input, gains, &mut a, false);
            new.process(&input, gains, &mut b, true);
            turns.process(&input, gains, &mut c, block % 3 == 0);
            for i in 0..BLOCK {
                peak = peak.max(a[i].abs());
                worst = worst.max((a[i] - b[i]).abs());
                worst_turns = worst_turns.max((a[i] - c[i]).abs());
            }
        }
        println!("reverb: loudest {peak}, off by at most {worst} ({:.2e} of it), in turns {worst_turns}", worst / peak);
        assert!(peak > 0.1);
        assert!(worst < 4e-6 * peak && worst_turns < 4e-6 * peak, "{worst} {worst_turns} of {peak}");
    }

    /// Run on the release build:
    /// `cargo test --release -p larp-hle --lib timing_ -- --ignored --nocapture`.
    #[test]
    #[ignore = "timing"]
    fn timing_reverb() {
        // Two seconds of response, as long as the title's reverbs go.
        let ir = response(94);
        let mut convolver = Convolver::new(&ir).unwrap();
        let mut next = noise(7);
        let input: [f32; BLOCK] = std::array::from_fn(|_| next());
        let mut out = [0f32; BLOCK];
        let mut time = |fast: bool, wide: bool| {
            convolver.wide = wide;
            let mut best = f64::MAX;
            for _ in 0..1000 {
                let at = std::time::Instant::now();
                convolver.process(&input, [1.0, 1.0], &mut out, fast);
                best = best.min(at.elapsed().as_secs_f64() * 1e6);
            }
            best
        };
        let (old, new, wide) = (time(false, false), time(true, false), time(true, true));
        println!(
            "timing reverb block, 94 partitions: {old:.1} us before, {new:.1} after, {:.2}x; {wide:.1} with `reverb`, {:.2}x",
            old / new,
            new / wide
        );
    }
}
