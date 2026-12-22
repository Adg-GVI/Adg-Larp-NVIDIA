//! CGBJ C3BV (`sixty::CUT_XMA`): the XMA decoder's work done several at a
//! time, the same samples:
//!
//! - [`samples`]: a frame's floats rounded to 16 bits eight at a time, not a
//!   library call each;
//! - [`window_overlap`]: the window eight samples at a time;
//! - [`Reservoir`]: the frame's bits kept in a word that is filled again when
//!   half of it is used, not loaded for each code;
//! - [`read_frame_walking`]: a frame's place in its packet known from the one
//!   before it, not counted from the packet's first frame each time.
//!
//! Every value comes from the same operations in the same order, none fused,
//! so the same bits; the tests compare them with the ways before.
//!
//! After vodka's `crates/larp-formats/src/xma.rs` (its commits fcffdc1,
//! 16e2d10, a093b0d), GPL-3.0-or-later. Without its other rule for packets in
//! which no frame begins, a change of behaviour. See
//! docs/topics/bv-ports.md "xma".

use super::{
    LENGTH_BITS, PACKET_BITS, PACKET_BYTES, Reader, Vlc, fast, frame_after, number_in_packet, to_i16,
};

// Packets.

/// Where the next frame of a packet begins, from the frame read before it
/// ([`read_frame_walking`]); the default knows none.
#[derive(Clone, Copy, Debug, Default)]
pub struct Walk(Option<Place>);

#[derive(Clone, Copy, Debug)]
struct Place {
    /// The buffer it was read from: its address, its length and its packet's
    /// header.
    data: usize,
    len: usize,
    header: Option<[u8; 4]>,
    /// The bit the frame begins at, and how many begin before it in its
    /// packet.
    start: usize,
    number: u32,
}

/// A frame gathered by [`read_frame_walking`]: its length, and as
/// [`Frame`](super::Frame) says where it starts and where the next one does.
#[derive(Clone, Copy, Debug)]
pub struct Placed {
    pub bits: usize,
    pub start: usize,
    pub next: Option<usize>,
    /// Its place in the packet was known.
    pub walked: bool,
}

/// The header of the packet bit `start` is in.
fn header(data: &[u8], start: usize) -> Option<[u8; 4]> {
    data.get(start / PACKET_BITS * PACKET_BYTES..)?.first_chunk().copied()
}

/// [`read_frame`](super::read_frame) with the frame's bits put into `out`
/// (whatever it held; its memory is used again). `walk` is what the call
/// before said, and what this one says: any other start, buffer or header
/// than it names is read as if it said nothing.
pub fn read_frame_walking(data: &[u8], start: usize, out: &mut Vec<u8>, walk: &mut Walk) -> Option<Placed> {
    let known = std::mem::take(walk).0;
    let bits = length_at(data, start)?;
    if bits <= LENGTH_BITS as usize || bits == 0x7fff {
        return None;
    }
    let end = fast::gather_into(data, start, bits, out)?;
    let here = (data.as_ptr() as usize, data.len(), header(data, start));
    let known = known.filter(|k| k.start == start && (k.data, k.len, k.header) == here);
    let walked = known.is_some();
    let number = match known {
        Some(k) => Some((k.number, true)),
        None => number_in_packet(data, start),
    };
    let next = number.and_then(|(n, _)| frame_after(data, start, end, n));
    // (Only a count that led to this frame exactly leads to the next.)
    if let (Some((n, true)), Some(next)) = (number, next)
        && next / PACKET_BITS == start / PACKET_BITS
    {
        let (data, len, header) = here;
        *walk = Walk(Some(Place { data, len, header, start: next, number: n + 1 }));
    }
    Some(Placed { bits, start, next, walked })
}

/// The length field at bit `at`, as [`Cursor::bits`](super::Cursor::bits)
/// reads it.
fn length_at(data: &[u8], at: usize) -> Option<usize> {
    let (offset, field) = (at % PACKET_BITS, LENGTH_BITS as usize);
    if offset != 0 && offset + field <= PACKET_BITS && at + field <= data.len() * 8 {
        return Some((fast::peek32(data, at) >> (32 - LENGTH_BITS)) as usize);
    }
    super::Cursor { data, pos: at }.bits(LENGTH_BITS).map(|n| n as usize)
}

// Bitstream reading inside a frame.

/// The frame's bits, up to 64 of them in `kept`. Past the data's end they are
/// zeros, counted like the others, so [`Reader::consumed`] is right there too.
pub(super) struct Reservoir<'a> {
    data: &'a [u8],
    /// The byte after the kept bits.
    byte: usize,
    /// The next bits, from the top; zeros below them.
    kept: u64,
    /// How many.
    left: u32,
    end: usize,
}

impl<'a> Reservoir<'a> {
    pub(super) fn new(data: &'a [u8], end: usize) -> Self {
        Reservoir { data, byte: 0, kept: 0, left: 0, end }
    }

    /// Four bytes more; at most half of the word is in use.
    #[inline(always)]
    fn fill(&mut self) {
        debug_assert!(self.left <= 32);
        let word = match self.data.get(self.byte..).and_then(|d| d.first_chunk()) {
            Some(bytes) => u32::from_be_bytes(*bytes),
            None => self.tail(),
        };
        self.kept |= u64::from(word) << (32 - self.left);
        self.byte += 4;
        self.left += 32;
    }

    #[cold]
    #[inline(never)]
    fn tail(&self) -> u32 {
        let rest = self.data.get(self.byte..).unwrap_or_default();
        let mut word = [0; 4];
        word[..rest.len()].copy_from_slice(rest);
        u32::from_be_bytes(word)
    }

    #[inline(always)]
    fn peek32(&mut self) -> u32 {
        if self.left < 32 {
            self.fill();
        }
        (self.kept >> 32) as u32
    }

    /// Goes on by `n` of the kept bits, at most 32.
    #[inline(always)]
    fn take(&mut self, n: u32) {
        debug_assert!(n <= 32 && n <= self.left);
        self.kept <<= n;
        self.left -= n;
    }
}

impl Reader for Reservoir<'_> {
    #[inline(always)]
    fn read(&mut self, n: u32) -> u32 {
        if n == 0 {
            return 0;
        }
        if self.left < n {
            self.fill();
        }
        let v = (self.kept >> (64 - n)) as u32;
        self.take(n);
        v
    }

    #[inline(always)]
    fn symbol(&mut self, code: &Vlc) -> i32 {
        let (len, symbol) = code.table.look(self.peek32());
        self.take(len);
        symbol
    }

    /// (The run-level codes are far shorter than 32 bits: the sign is in the
    /// word with them, and both go at once.)
    #[inline(always)]
    fn run(&mut self, code: &Vlc) -> (i32, bool) {
        let word = self.peek32();
        let (len, symbol) = code.table.look(word);
        debug_assert!(len < 32);
        let signed = symbol > 1;
        self.take(len + u32::from(signed));
        (symbol, signed && (word << len) >> 31 == 0)
    }

    fn skip(&mut self, n: usize) {
        let at = self.consumed() + n;
        (self.byte, self.kept, self.left) = (at / 8, 0, 0);
        if !at.is_multiple_of(8) {
            self.fill();
            self.take((at % 8) as u32);
        }
    }

    #[inline(always)]
    fn consumed(&self) -> usize {
        self.byte * 8 - self.left as usize
    }

    #[inline(always)]
    fn end(&self) -> usize {
        self.end
    }
}

// Samples.

/// Appends `left`, or `left` and `right` in turn, each as [`to_i16`] gives it.
pub(super) fn samples(left: &[f32], right: Option<&[f32]>, out: &mut Vec<i16>) {
    let channels = 1 + usize::from(right.is_some());
    let from = out.len();
    out.resize(from + left.len() * channels, 0);
    let out = &mut out[from..];
    let mut done = 0;
    #[cfg(target_arch = "x86_64")]
    if std::arch::is_x86_feature_detected!("avx2") {
        // SAFETY: the processor has AVX2.
        done = unsafe { avx2::samples(left, right, out) };
    }
    while done < left.len() {
        out[done * channels] = to_i16(left[done]);
        if let Some(right) = right {
            out[done * channels + 1] = to_i16(right[done]);
        }
        done += 1;
    }
}

/// [`super::window_overlap`].
pub(super) fn window_overlap(block: &mut [f32], window: &[f32]) {
    #[cfg(target_arch = "x86_64")]
    if block.len().is_multiple_of(16) && window.len() == block.len() && std::arch::is_x86_feature_detected!("avx2") {
        // SAFETY: the processor has AVX2.
        return unsafe { avx2::window_overlap(block, window) };
    }
    super::window_overlap(block, window);
}

#[cfg(target_arch = "x86_64")]
mod avx2 {
    use std::arch::x86_64::*;

    /// Eight samples as [`to_i16`](super::to_i16) gives them: rounded half
    /// away from zero, held to 16 bits, no number as 0. Done on their size,
    /// the sign put back last. The part past the whole number is compared
    /// with a half: a half added would take the float just under one to 1.
    #[target_feature(enable = "avx2")]
    #[inline]
    fn sixteen_bits(from: &[f32; 8]) -> __m128i {
        // SAFETY: eight floats, read unaligned.
        let x = unsafe { _mm256_loadu_ps(from.as_ptr()) };
        let size = _mm256_andnot_ps(_mm256_set1_ps(-0.0), x);
        let size = _mm256_mul_ps(size, _mm256_set1_ps(32768.0));
        // (The largest of what is no number and 0 is the second, 0. A size of
        // 32768 is held to 32767 by the packing if it is not negative.)
        let size = _mm256_min_ps(_mm256_max_ps(size, _mm256_setzero_ps()), _mm256_set1_ps(32768.0));
        let whole = _mm256_cvttps_epi32(size);
        let rest = _mm256_sub_ps(size, _mm256_cvtepi32_ps(whole));
        let up = _mm256_castps_si256(_mm256_cmp_ps::<_CMP_GE_OQ>(rest, _mm256_set1_ps(0.5)));
        let whole = _mm256_sub_epi32(whole, up);
        let sign = _mm256_srai_epi32::<31>(_mm256_castps_si256(x));
        let whole = _mm256_sub_epi32(_mm256_xor_si256(whole, sign), sign);
        _mm_packs_epi32(_mm256_castsi256_si128(whole), _mm256_extracti128_si256::<1>(whole))
    }

    /// The samples in eights ([`super::samples`]); how many of each channel.
    #[target_feature(enable = "avx2")]
    pub(super) fn samples(left: &[f32], right: Option<&[f32]>, out: &mut [i16]) -> usize {
        let left = left.as_chunks::<8>().0;
        if let Some(right) = right {
            let pairs = left.iter().zip(right.as_chunks::<8>().0);
            for ((l, r), out) in pairs.zip(out.as_chunks_mut::<16>().0) {
                let (l, r) = (sixteen_bits(l), sixteen_bits(r));
                let (first, second) = (_mm_unpacklo_epi16(l, r), _mm_unpackhi_epi16(l, r));
                // SAFETY: eight samples each into sixteen, written unaligned.
                unsafe {
                    _mm_storeu_si128(out.as_mut_ptr().cast(), first);
                    _mm_storeu_si128(out.as_mut_ptr().add(8).cast(), second);
                }
            }
        } else {
            for (l, out) in left.iter().zip(out.as_chunks_mut::<8>().0) {
                let l = sixteen_bits(l);
                // SAFETY: eight samples, written unaligned.
                unsafe { _mm_storeu_si128(out.as_mut_ptr().cast(), l) };
            }
        }
        8 * left.len()
    }

    /// [`super::window_overlap`] on a block whose halves are whole eights: its
    /// first half from the start and its second from the end.
    #[target_feature(enable = "avx2")]
    pub(super) fn window_overlap(block: &mut [f32], window: &[f32]) {
        let half = block.len() / 2;
        let (left, right) = block.split_at_mut(half);
        let (rising, falling) = window.split_at(half);
        let left = left.as_chunks_mut::<8>().0.iter_mut().zip(rising.as_chunks::<8>().0);
        let right = right.as_chunks_mut::<8>().0.iter_mut().zip(falling.as_chunks::<8>().0).rev();
        let back = _mm256_setr_epi32(7, 6, 5, 4, 3, 2, 1, 0);
        for ((l, wi), (r, wj)) in left.zip(right) {
            // SAFETY: arrays of eight floats, read and written unaligned.
            unsafe {
                let s0 = _mm256_loadu_ps(l.as_ptr());
                let s1 = _mm256_permutevar8x32_ps(_mm256_loadu_ps(r.as_ptr()), back);
                let wi = _mm256_loadu_ps(wi.as_ptr());
                let wj = _mm256_permutevar8x32_ps(_mm256_loadu_ps(wj.as_ptr()), back);
                let first = _mm256_sub_ps(_mm256_mul_ps(s0, wj), _mm256_mul_ps(s1, wi));
                let last = _mm256_add_ps(_mm256_mul_ps(s0, wi), _mm256_mul_ps(s1, wj));
                _mm256_storeu_ps(l.as_mut_ptr(), first);
                _mm256_storeu_ps(r.as_mut_ptr(), _mm256_permutevar8x32_ps(last, back));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::{Bits, HEADER_BITS, codes, read_frame_with, windows};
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

    /// Every whole and half step of the 16-bit range with the floats beside
    /// it, what is no number or past the range, and noise: rounded eight at a
    /// time as one by one, for one and two channels and every length.
    #[test]
    fn samples_are_rounded_as_one_by_one() {
        let mut rng = Rng(0xd7a2_b501);
        let mut values = Vec::new();
        for v in [0.0, f32::from_bits(1), f32::MIN_POSITIVE, f32::MAX, f32::NAN, f32::from_bits(0x7f80_0001), f32::INFINITY] {
            values.extend([v, -v]);
        }
        for i in 0..=2 * 32769 {
            let step = (i as f32 / 2.0 / 32768.0).to_bits();
            for bits in step.saturating_sub(1)..=step + 1 {
                values.extend([f32::from_bits(bits), -f32::from_bits(bits)]);
            }
        }
        for _ in 0..100_000 {
            values.push(rng.next() as i32 as f32 / (1u32 << 30) as f32);
            values.push(f32::from_bits(rng.next() as u32));
        }
        let other: Vec<f32> = values.iter().rev().copied().collect();
        for n in (0..=40).chain([values.len()]) {
            let (left, right) = (&values[values.len() - n..], &other[..n]);
            let mut out = vec![7i16; 3];
            samples(left, None, &mut out);
            let each: Vec<i16> = [7; 3].into_iter().chain(left.iter().map(|&v| to_i16(v))).collect();
            assert!(out == each, "{n} samples, one channel");
            let mut out = vec![7i16; 3];
            samples(left, Some(right), &mut out);
            let each: Vec<i16> =
                [7; 3].into_iter().chain(left.iter().zip(right).flat_map(|(&l, &r)| [to_i16(l), to_i16(r)])).collect();
            assert!(out == each, "{n} samples, two channels");
        }
    }

    /// The three windows the decoder has, and noise of other lengths, whole
    /// eights and not.
    #[test]
    fn the_window_gives_the_same_bits() {
        let mut rng = Rng(0x51ab);
        let noise = |rng: &mut Rng, n: usize| -> Vec<f32> {
            (0..n).map(|_| (rng.next() as i32 as f32) * 2f32.powi(rng.below(40) as i32 - 60)).collect()
        };
        let mut cases: Vec<Vec<f32>> = windows().to_vec();
        for n in [0, 2, 14, 16, 30, 32, 48, 128] {
            cases.push(noise(&mut rng, n));
        }
        for window in &cases {
            for _ in 0..50 {
                let mut block = noise(&mut rng, window.len());
                let mut before = block.clone();
                window_overlap(&mut block, window);
                super::super::window_overlap(&mut before, window);
                assert!(block.iter().zip(&before).all(|(a, b)| a.to_bits() == b.to_bits()), "{} samples", window.len());
            }
        }
    }

    /// From every bit, for every width, near the data's end and past it: the
    /// value, the place after it and what follows are those of the reader
    /// that loads the bits each time.
    #[test]
    fn the_reservoir_reads_the_same_bits_everywhere() {
        let mut rng = Rng(0xb02e_fe43);
        for len in 0..=20usize {
            let data: Vec<u8> = (0..len).map(|_| rng.next() as u8).collect();
            for pos in 0..=len * 8 + 33 {
                for n in 0..=32u32 {
                    let end = (len * 8).saturating_sub(n as usize % 8);
                    let mut before = Bits { data: &data, pos, end, fast: false };
                    let mut now = Reservoir::new(&data, end);
                    now.skip(pos);
                    assert_eq!((now.consumed(), now.peek32()), (pos, before.peek32()), "{len} bytes, bit {pos}");
                    assert_eq!(now.read(n), before.read(n), "{len} bytes, bit {pos}, {n} bits");
                    assert_eq!((now.consumed(), now.overread()), (before.consumed(), before.overread()));
                    assert_eq!(now.peek32(), before.peek32());
                }
            }
        }
    }

    /// Reads, signs, skips and codes in any order, past the end of the data:
    /// both readers say the same and stand at the same bit after each.
    #[test]
    fn the_reservoir_goes_as_the_other_reader() {
        let c = codes();
        // The sign has to be in the word with its code.
        assert!(c.coef.iter().all(|code| code.codes.iter().all(|c| c.1 < 32)));
        let every = [&c.scale, &c.scale_rl, &c.coef[0], &c.coef[1], &c.vec4, &c.vec2, &c.vec1];
        let mut rng = Rng(0x10fc_374b);
        for round in 0..1000 {
            let len = rng.below(300);
            let data: Vec<u8> = (0..len).map(|_| rng.next() as u8).collect();
            let end = rng.below(len * 8 + 9);
            let mut before = Bits { data: &data, pos: 0, end, fast: round % 2 == 0 };
            let mut now = Reservoir::new(&data, end);
            while before.pos < len * 8 + 96 {
                match rng.below(6) {
                    0 => assert_eq!(now.bit(), before.bit()),
                    1 => {
                        let n = rng.below(100);
                        now.skip(n);
                        before.skip(n);
                    }
                    2 => {
                        let n = 1 + rng.below(32) as u32;
                        assert_eq!(now.signed(n), before.signed(n));
                    }
                    3 => {
                        let n = rng.below(33) as u32;
                        assert_eq!(now.read(n), before.read(n));
                    }
                    4 => {
                        let code = &c.coef[rng.below(2)];
                        assert_eq!(now.run(code), before.run(code));
                    }
                    _ => {
                        let code = every[rng.below(every.len())];
                        assert_eq!(now.symbol(code), before.symbol(code));
                    }
                }
                assert_eq!((now.consumed(), now.overread()), (before.consumed(), before.overread()), "round {round}");
            }
        }
    }

    /// Writes `value` as `n` bits, MSB first, at bit `pos`.
    fn put(data: &mut [u8], pos: usize, n: usize, value: u32) {
        for i in 0..n {
            let (byte, bit) = ((pos + i) / 8, 0x80u8 >> ((pos + i) % 8));
            data[byte] = if value >> (n - 1 - i) & 1 == 1 { data[byte] | bit } else { data[byte] & !bit };
        }
    }

    /// A buffer of packets as titles have them: frames of noise one after the
    /// other, some over a packet's end, the packets' headers right.
    fn stream(rng: &mut Rng, packets: usize) -> Vec<u8> {
        let mut data: Vec<u8> = (0..packets * PACKET_BYTES).map(|_| rng.next() as u8).collect();
        let last = packets * PACKET_BITS;
        // The bits of the frame under way that the packet begins with.
        let mut over = 0;
        for p in 0..packets {
            let (from, to) = (p * PACKET_BITS + HEADER_BITS, (p + 1) * PACKET_BITS);
            let (mut at, mut frames) = (from + over, 0u32);
            let first = over as u32;
            over = 0;
            loop {
                let bits = 40 + rng.below(1500);
                // (The length field whole in the packet, the last frame whole in the buffer.)
                if at + 16 > to || (p + 1 == packets && at + bits > last) || frames == 62 {
                    break;
                }
                put(&mut data, at, LENGTH_BITS as usize, bits as u32);
                frames += 1;
                at += bits;
                if at > to {
                    over = at - to;
                    break;
                }
            }
            data[p * PACKET_BYTES..][..4].copy_from_slice(&(frames << 26 | first << 11).to_be_bytes());
        }
        data
    }

    /// A stream read frame by frame, with jumps as the title makes them (its
    /// read offset moved, a loop, another buffer), gives the frames and the
    /// places the reader that counts from the packet's first frame gives.
    #[test]
    fn frames_walked_are_the_frames_counted() {
        let mut rng = Rng(0xace1);
        let (mut walked, mut counted, mut crossed) = (0, 0, 0);
        let mut out = vec![1, 2, 3];
        for _ in 0..60 {
            let packets = 2 + rng.below(5);
            let buffers = [stream(&mut rng, packets), stream(&mut rng, 2)];
            let mut walk = Walk::default();
            let mut data = &buffers[0];
            let mut starts = Vec::new();
            let mut at = HEADER_BITS;
            for _ in 0..400 {
                match rng.below(30) {
                    // Back to a frame read before, right or not in the other buffer.
                    0 if !starts.is_empty() => at = starts[rng.below(starts.len())],
                    // Anywhere.
                    1 => at = HEADER_BITS + rng.below(data.len() * 8 - HEADER_BITS),
                    2 => data = &buffers[rng.below(2)],
                    _ => {}
                }
                let before = read_frame_with(data, at, rng.below(2) == 0);
                let now = read_frame_walking(data, at, &mut out, &mut walk);
                match (before, now) {
                    (Some(f), Some(p)) => {
                        assert_eq!((p.bits, p.start, p.next), (f.bits, f.start, f.next), "bit {at}");
                        assert!(out == f.data, "bit {at}");
                        walked += usize::from(p.walked);
                        counted += usize::from(!p.walked);
                        crossed += usize::from(at % PACKET_BITS + p.bits > PACKET_BITS);
                        starts.push(at);
                        at = f.next.unwrap_or(HEADER_BITS);
                    }
                    (None, None) => at = HEADER_BITS,
                    (before, now) => panic!("bit {at}: {:?} before, {now:?} now", before.map(|f| f.bits)),
                }
            }
        }
        assert!(walked > 5000 && counted > 1000 && crossed > 300, "{walked} walked, {counted} counted, {crossed} crossed");
    }

    /// Without a place, with one of another buffer, and where no frame can
    /// be: as the reader that counts, and nothing is kept from a refusal.
    #[test]
    fn a_refused_frame_leaves_no_place() {
        let mut rng = Rng(9);
        let data = stream(&mut rng, 2);
        let (mut out, mut walk) = (Vec::new(), Walk::default());
        assert!(read_frame_walking(&data, HEADER_BITS, &mut out, &mut walk).is_some_and(|p| !p.walked));
        assert!(walk.0.is_some());
        // Past the data.
        assert!(read_frame_walking(&data, data.len() * 8, &mut out, &mut walk).is_none());
        assert!(walk.0.is_none());
        assert!(read_frame_walking(&[], 0, &mut out, &mut walk).is_none() && walk.0.is_none());
        // Another header at the same place: counted again.
        let first = read_frame_walking(&data, HEADER_BITS, &mut out, &mut walk).unwrap();
        let mut data = data;
        data[3] ^= 1;
        let again = read_frame_walking(&data, first.next.unwrap(), &mut out, &mut walk).unwrap();
        assert!(!again.walked);
    }
}
