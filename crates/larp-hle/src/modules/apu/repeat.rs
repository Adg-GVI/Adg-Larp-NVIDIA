//! CGBJ C3BV (`sixty::CUT_OPUS`): the samples of Opus packets, kept for when
//! the same sound plays again. A decoder's samples are a function of the
//! packets it was given since it was made or reset (which are the same start:
//! `opus-pure`'s test `a_reset_decoder_decodes_like_a_new_one`) and of the
//! thread's denormal bits. So each stream keeps the [`Chain`] of those, and a
//! packet given after the same chain as one before is answered with what that
//! one gave, compared by its whole bytes.
//!
//! The decoder has not seen such a packet, and has to before it decodes
//! another: it is given the packets it is behind by, in order, their samples
//! thrown away. It is never more than [`BEHIND`] behind (each answer past
//! that decodes the oldest first, one for one as without the cut), so what
//! that costs has a bound. What is saved is the packets still behind when the
//! stream is reset or deactivated ([`Count::OpusSpared`]): short sounds
//! whole, long ones their last part.
//!
//! In a run with the cut in any of its states the chains are followed in all
//! of them ([`Way`]), so they are right when it comes on. When it goes off,
//! every stream may be behind at once: each is brought up to date over its
//! next packets, two decoded for each while they are still known, and nothing
//! new is kept. What is kept depends on nothing else and cannot go stale.
//!
//! After bandaid's `opus_cache` (`crates/larp-hle/src/modules/apu.rs`),
//! GPL-3.0-or-later, which names a chain by 64 bits, lets go the oldest first
//! and lets a decoder be 16,384 packets behind. See docs/topics/bv-ports.md
//! "opus".

use std::collections::hash_map::Entry;
use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, LazyLock, Mutex};

use larp_gpu::sixty::{CUT_OPUS, cut, cut_asked};
use opus_pure::OpusDecoder;

use super::MAX_FRAMES;
use crate::modules::bv_cpu::{self, Count};

/// The memory of what is kept, at most (some 10 s of c3lmb31's packets).
const CAP: usize = 256 << 20;
/// The packets a decoder may be behind: about 1.3 ms of decoding (c3lmb31:
/// 40 us a packet).
const BEHIND: usize = 32;
/// Those asked for since they were last looked at stay another turn, this
/// many of them at most each time room is made.
const CHANCES: usize = 64;

/// How a stream decodes its next packet.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Way {
    /// The run does not have the cut.
    Plain,
    /// It is off now: decoded once the decoder is up to date, the chain
    /// followed.
    Followed,
    /// On.
    Kept,
}

impl Way {
    pub(super) fn now() -> Way {
        if cut(CUT_OPUS) {
            Way::Kept
        } else if cut_asked(CUT_OPUS) {
            Way::Followed
        } else {
            Way::Plain
        }
    }
}

/// Names everything a decoder was given since its start, in order (0:
/// nothing yet): 128 bits of BLAKE3 over the chain before and the packet.
type Chain = u128;

/// A packet and what a decoder had been given before it.
#[derive(Clone, Copy)]
struct Given<'a> {
    before: Chain,
    channels: usize,
    /// The thread's [`mode`].
    mode: u32,
    packet: &'a [u8],
}

impl Given<'_> {
    /// The chain with this packet.
    fn chain(&self) -> Chain {
        let mut hash = blake3::Hasher::new();
        hash.update(&self.before.to_le_bytes());
        hash.update(&(self.channels as u32).to_le_bytes());
        hash.update(&self.mode.to_le_bytes());
        hash.update(&(self.packet.len() as u64).to_le_bytes());
        hash.update(self.packet);
        let mut chain = [0; 16];
        hash.finalize_xof().fill(&mut chain);
        Chain::from_le_bytes(chain)
    }
}

/// A packet's samples, and the packet they are of.
struct Sound {
    before: Chain,
    channels: usize,
    mode: u32,
    packet: Box<[u8]>,
    pcm: Arc<[f32]>,
    /// Asked for since it was kept or last given another turn.
    asked: bool,
}

impl Sound {
    /// Its memory, with its places in the lists.
    fn size(&self) -> usize {
        self.packet.len() + size_of_val(&*self.pcm) + 256
    }

    fn is(&self, given: &Given) -> bool {
        (self.before, self.channels, self.mode) == (given.before, given.channels, given.mode) && *self.packet == *given.packet
    }
}

struct Sounds {
    by_chain: HashMap<Chain, Sound>,
    /// Every one of them, the next to go first.
    order: VecDeque<Chain>,
    bytes: usize,
    /// The chains last let go, by their low bits: what more room would have
    /// answered ([`Count::OpusGone`]).
    gone: Vec<u64>,
}

struct Cache {
    sounds: Mutex<Sounds>,
    cap: usize,
}

static CACHE: LazyLock<Cache> = LazyLock::new(|| Cache::new(CAP));

impl Cache {
    fn new(cap: usize) -> Cache {
        let sounds = Sounds { by_chain: HashMap::new(), order: VecDeque::new(), bytes: 0, gone: vec![0; 1 << 16] };
        Cache { sounds: Mutex::new(sounds), cap }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Sounds> {
        self.sounds.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn get(&self, chain: Chain, given: &Given) -> Option<Arc<[f32]>> {
        let mut guard = self.lock();
        let sounds = &mut *guard;
        let Some(sound) = sounds.by_chain.get_mut(&chain) else {
            if sounds.gone[chain as usize % sounds.gone.len()] == (chain >> 64) as u64 {
                bv_cpu::add(Count::OpusGone, 1);
            }
            return None;
        };
        if !sound.is(given) {
            return None;
        }
        sound.asked = true;
        Some(sound.pcm.clone())
    }

    fn put(&self, chain: Chain, given: &Given, pcm: &[f32]) {
        let Given { before, channels, mode, packet } = *given;
        let sound = Sound { before, channels, mode, packet: packet.into(), pcm: pcm.into(), asked: false };
        // (Let go once the lock is.)
        let mut out = Vec::new();
        let mut guard = self.lock();
        let sounds = &mut *guard;
        // (Another stream may have kept it meanwhile.)
        let Entry::Vacant(place) = sounds.by_chain.entry(chain) else { return };
        sounds.bytes += sound.size();
        place.insert(sound);
        sounds.order.push_back(chain);
        let mut chances = CHANCES;
        while sounds.bytes > self.cap
            && let Some(oldest) = sounds.order.pop_front()
        {
            if chances > 0
                && let Some(sound) = sounds.by_chain.get_mut(&oldest)
                && sound.asked
            {
                sound.asked = false;
                sounds.order.push_back(oldest);
                chances -= 1;
            } else if let Some(sound) = sounds.by_chain.remove(&oldest) {
                sounds.bytes -= sound.size();
                let at = oldest as usize % sounds.gone.len();
                sounds.gone[at] = (oldest >> 64) as u64;
                out.push(sound);
            }
        }
        bv_cpu::opus_kept(sounds.order.len(), sounds.bytes);
        drop(guard);
        bv_cpu::add(Count::OpusKept, 1);
        bv_cpu::add(Count::OpusEvicted, out.len() as u64);
    }
}

/// An answered packet its stream's decoder has not been given yet.
struct Late {
    packet: Box<[u8]>,
    mode: u32,
}

/// A stream's decoder.
pub(super) struct Stream {
    decoder: OpusDecoder,
    /// What it was given, answered packets among them; none: not followed
    /// since its start.
    chain: Option<Chain>,
    /// The last of those that the decoder has yet to see, oldest first.
    late: VecDeque<Late>,
}

impl Stream {
    pub(super) fn new(channels: usize) -> opus_pure::Result<Stream> {
        let decoder = OpusDecoder::new(48_000, channels)?;
        Ok(Stream { decoder, chain: Some(0), late: VecDeque::new() })
    }

    pub(super) fn channels(&self) -> usize {
        self.decoder.channels()
    }

    pub(super) fn reset(&mut self) {
        if self.decoder.reset_state().is_ok() {
            self.spared();
            self.chain = Some(0);
        } else {
            self.chain = None;
        }
    }

    /// Whether it is behind: its next packets pay for answers given before.
    pub(super) fn owes(&self) -> bool {
        !self.late.is_empty()
    }

    /// The packets it is behind by are never decoded.
    fn spared(&mut self) {
        if !self.late.is_empty() {
            bv_cpu::add(Count::OpusSpared, self.late.len() as u64);
            self.late.clear();
        }
    }

    /// The packet's samples at the start of `pcm`, whatever it held, and how
    /// many a channel. A packet the decoder refuses is refused again.
    pub(super) fn decode(&mut self, packet: &[u8], pcm: &mut Vec<f32>, way: Way) -> opus_pure::Result<usize> {
        self.decode_with(&CACHE, packet, pcm, way)
    }

    fn decode_with(&mut self, cache: &Cache, packet: &[u8], pcm: &mut Vec<f32>, way: Way) -> opus_pure::Result<usize> {
        let channels = self.decoder.channels();
        let given = match self.chain {
            Some(before) if way != Way::Plain => Some(Given { before, channels, mode: mode(), packet }),
            _ => None,
        };
        self.chain = given.as_ref().map(Given::chain);
        let on = way == Way::Kept;
        let behind = self.late.len();
        let sound = given.zip(self.chain).filter(|_| on || behind >= 2);
        if let Some((given, chain)) = &sound {
            bv_cpu::add(Count::OpusAsked, 1);
            if let Some(kept) = cache.get(*chain, given) {
                // Room for this one; with the cut off, one less than before.
                self.catch_up(if on { usize::from(behind >= BEHIND) } else { 2 }, pcm);
                self.late.push_back(Late { packet: packet.into(), mode: given.mode });
                pcm.clear();
                pcm.extend_from_slice(&kept);
                bv_cpu::add(Count::OpusRepeats, 1);
                return Ok(kept.len() / channels);
            }
        }
        self.catch_up(behind, pcm);
        let frames = decode(&mut self.decoder, packet, pcm)?;
        if on && let Some((given, chain)) = &sound {
            cache.put(*chain, given, &pcm[..frames * channels]);
        }
        Ok(frames)
    }

    /// Gives the decoder the oldest `n` of the packets it is behind by, each
    /// as its own time would have.
    fn catch_up(&mut self, n: usize, pcm: &mut Vec<f32>) {
        if n == 0 {
            return;
        }
        for late in self.late.drain(..n) {
            in_mode(late.mode, || {
                // (It was taken when its samples were kept, and is again.)
                let _ = decode(&mut self.decoder, &late.packet, pcm);
            });
        }
        bv_cpu::add(Count::OpusLate, n as u64);
    }
}

impl Drop for Stream {
    fn drop(&mut self) {
        self.spared();
    }
}

/// Decodes `packet` into `pcm`, whatever it held; the samples a channel.
fn decode(decoder: &mut OpusDecoder, packet: &[u8], pcm: &mut Vec<f32>) -> opus_pure::Result<usize> {
    pcm.clear();
    pcm.resize(MAX_FRAMES * decoder.channels(), 0.0);
    decoder.decode(packet, MAX_FRAMES, pcm)
}

/// MXCSR's bits that change results: flush to zero, the rounding, denormals
/// are zero. The title's threads have the last with the cut `denorm` only
/// (`larp_gpu::threadset`).
const MODE: u32 = 0xE040;

fn mxcsr() -> u32 {
    let mut csr = 0u32;
    // SAFETY: stores this thread's SSE control word.
    unsafe { std::arch::asm!("stmxcsr [{}]", in(reg) &raw mut csr, options(nostack)) };
    csr
}

fn mode() -> u32 {
    mxcsr() & MODE
}

/// Runs `f` with the thread in `wanted`, then puts its own mode back.
fn in_mode(wanted: u32, f: impl FnOnce()) {
    let set = |mode: u32| {
        let csr = mxcsr() & !MODE | mode;
        // SAFETY: loads this thread's SSE control word: the word read from it
        // with only the bits of `MODE` changed (no exception is unmasked).
        unsafe { std::arch::asm!("ldmxcsr [{}]", in(reg) &raw const csr, options(nostack)) };
    };
    let own = mode();
    if own == wanted {
        return f();
    }
    set(wanted);
    f();
    set(own);
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Rng(u64);

    impl Rng {
        fn below(&mut self, n: usize) -> usize {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            ((self.0 >> 16) % n as u64) as usize
        }
    }

    /// `n` packets of 20 ms of a sound of its own `pitch`.
    fn sound(channels: usize, pitch: f32, n: usize) -> Vec<Vec<u8>> {
        let mut encoder = opus_pure::OpusEncoder::new(48_000, channels, opus_pure::Application::Audio).unwrap();
        let packets = (0..n).map(|p| {
            let pcm: Vec<f32> = (0..960 * channels)
                .map(|i| {
                    let at = (p * 960 + i / channels) as f32;
                    // (It fades: denormal results in the end.)
                    (at * pitch * (1 + i % channels) as f32).sin() * 0.4 * (-at / 9000.0).exp()
                })
                .collect();
            let mut packet = vec![0u8; 4000];
            let n = encoder.encode(&pcm, 960, &mut packet).unwrap();
            packet.truncate(n);
            packet
        });
        packets.collect()
    }

    /// A decode without any of this: the samples' bits, or a refusal.
    fn plain(decoder: &mut OpusDecoder, packet: &[u8]) -> Option<Vec<u32>> {
        let mut pcm = Vec::new();
        let frames = decode(decoder, packet, &mut pcm).ok()?;
        Some(pcm[..frames * decoder.channels()].iter().map(|x| x.to_bits()).collect())
    }

    /// The same by a stream.
    fn asked(stream: &mut Stream, cache: &Cache, packet: &[u8], pcm: &mut Vec<f32>, way: Way) -> Option<Vec<u32>> {
        let frames = stream.decode_with(cache, packet, pcm, way).ok()?;
        assert!(stream.late.len() <= BEHIND);
        Some(pcm[..frames * stream.channels()].iter().map(|x| x.to_bits()).collect())
    }

    /// The lists agree with each other and hold no more than they may.
    fn sound_lists(cache: &Cache) -> usize {
        let sounds = cache.lock();
        assert_eq!(sounds.order.len(), sounds.by_chain.len());
        assert_eq!(sounds.bytes, sounds.by_chain.values().map(Sound::size).sum::<usize>());
        assert!(sounds.bytes <= cache.cap);
        sounds.order.len()
    }

    /// A short sound that plays again is not decoded at all, on a stream made
    /// new or reset; mono and stereo keep to themselves.
    #[test]
    fn a_sound_again_is_answered_with_the_same_samples() {
        let cache = Cache::new(CAP);
        let mut pcm = Vec::new();
        for channels in [1, 2] {
            let packets = sound(channels, 0.05, 20);
            let mut stream = Stream::new(channels).unwrap();
            for play in 0..4 {
                let mut decoder = OpusDecoder::new(48_000, channels).unwrap();
                for (i, packet) in packets.iter().enumerate() {
                    let got = asked(&mut stream, &cache, packet, &mut pcm, Way::Kept);
                    assert!(got == plain(&mut decoder, packet), "{channels} channels, play {play}, packet {i}");
                    assert_eq!(stream.late.len(), if play == 0 { 0 } else { i + 1 });
                }
                match play {
                    0 | 2 => stream.reset(),
                    _ => stream = Stream::new(channels).unwrap(),
                }
                assert!(stream.late.is_empty());
            }
        }
        assert_eq!(sound_lists(&cache), 40);
    }

    /// A stream that has played a known sound for a while and then goes
    /// another way: its decoder is given what it missed first.
    #[test]
    fn a_sound_that_departs_goes_on_with_the_same_samples() {
        let cache = Cache::new(CAP);
        let (known, other) = (sound(1, 0.05, 60), sound(1, 0.08, 10));
        let mut pcm = Vec::new();
        let mut first = Stream::new(1).unwrap();
        for packet in &known {
            assert!(asked(&mut first, &cache, packet, &mut pcm, Way::Kept).is_some());
        }
        for shared in [1, 2, 31, 32, 33, 50, 60] {
            let mut stream = Stream::new(1).unwrap();
            let mut decoder = OpusDecoder::new(48_000, 1).unwrap();
            for (i, packet) in known[..shared].iter().chain(&other).chain(&known[shared..]).enumerate() {
                let got = asked(&mut stream, &cache, packet, &mut pcm, Way::Kept);
                assert!(got == plain(&mut decoder, packet), "{shared} shared, packet {i}");
                assert_eq!(stream.late.len(), if i < shared { (i + 1).min(BEHIND) } else { 0 });
            }
        }
    }

    /// A stream and a decoder of its own given the same.
    struct Playing {
        stream: Stream,
        decoder: OpusDecoder,
        sound: usize,
        at: usize,
        mode: u32,
    }

    /// The cut goes off while a stream is as far behind as it may be: it is
    /// up to date 32 packets later, none of which costs more than two.
    #[test]
    fn a_stream_catches_up_once_the_cut_is_off() {
        let cache = Cache::new(CAP);
        let packets = sound(1, 0.05, 80);
        let mut pcm = Vec::new();
        for play in 0..2 {
            let mut stream = Stream::new(1).unwrap();
            let mut decoder = OpusDecoder::new(48_000, 1).unwrap();
            for (i, packet) in packets.iter().enumerate() {
                let way = if play == 0 || i < 40 { Way::Kept } else { Way::Followed };
                let got = asked(&mut stream, &cache, packet, &mut pcm, way);
                assert!(got == plain(&mut decoder, packet), "play {play}, packet {i}");
                let behind = if i < 40 { (i + 1).min(BEHIND) } else { BEHIND.saturating_sub(i - 39) };
                assert_eq!(stream.late.len(), play * behind, "play {play}, packet {i}");
            }
        }
    }

    /// Streams that start, stop, reset, go from one sound to another, get
    /// damaged packets, on threads of either denormal mode, while the cut
    /// changes: every packet gives what a decoder of its own gives, with
    /// room for everything and with room for little.
    #[test]
    fn whatever_the_streams_do_the_samples_are_a_decoders() {
        let mut sounds = vec![sound(1, 0.05, 50), sound(1, 0.021, 9), sound(2, 0.05, 50), sound(2, 0.033, 40)];
        for of in [0, 2] {
            // The same with a packet damaged on its way.
            let mut damaged = sounds[of].clone();
            damaged[7].iter_mut().skip(1).for_each(|b| *b ^= 0x5A);
            damaged[12][0] ^= 0xFF;
            // No frames in a packet that says how many it has: refused.
            damaged[15] = vec![0xFB, 0];
            damaged[18].truncate(1);
            sounds.push(damaged);
        }
        let mono = [0, 1, 4];
        let stereo = [2, 3, 5];
        let mut rng = Rng(0x5EED_0B05);
        for cap in [CAP, 300 << 10] {
            let cache = Cache::new(cap);
            let mut pcm = Vec::new();
            let (mut answered, mut refused) = (0, 0);
            let start = |rng: &mut Rng| {
                let of = if rng.below(2) == 0 { mono } else { stereo };
                let sound = of[rng.below(3)];
                let channels = if of == mono { 1 } else { 2 };
                Playing {
                    stream: Stream::new(channels).unwrap(),
                    decoder: OpusDecoder::new(48_000, channels).unwrap(),
                    sound,
                    at: 0,
                    mode: [0, larp_gpu::threadset::FTZ_DAZ][usize::from(rng.below(4) == 0)],
                }
            };
            let mut playing: Vec<Playing> = (0..6).map(|_| start(&mut rng)).collect();
            let mut way = Way::Kept;
            for step in 0..3000 {
                if rng.below(40) == 0 {
                    way = [Way::Kept, Way::Followed, Way::Kept, Way::Plain][rng.below(4)];
                }
                let i = rng.below(playing.len());
                let p = &mut playing[i];
                match rng.below(60) {
                    0 => *p = start(&mut rng),
                    1 => {
                        p.stream.reset();
                        p.decoder.reset_state().unwrap();
                        p.at = 0;
                    }
                    // Another sound of as many channels goes on where this one was.
                    2 => {
                        let of = if p.stream.channels() == 1 { mono } else { stereo };
                        p.sound = of[rng.below(3)];
                    }
                    3 => p.mode ^= larp_gpu::threadset::FTZ_DAZ,
                    _ => {}
                }
                let Some(packet) = sounds[p.sound].get(p.at) else {
                    *p = start(&mut rng);
                    continue;
                };
                p.at += 1;
                let late = p.stream.late.len();
                let mut both = (None, None);
                in_mode(p.mode, || {
                    both = (asked(&mut p.stream, &cache, packet, &mut pcm, way), plain(&mut p.decoder, packet));
                });
                assert!(both.0 == both.1, "step {step}, sound {}, packet {}, {way:?}", p.sound, p.at - 1);
                answered += usize::from(p.stream.late.len() > late);
                refused += usize::from(both.1.is_none());
                assert!(way == Way::Kept || p.stream.late.len() < late.max(1));
                sound_lists(&cache);
            }
            assert!(answered > 200 || cap < CAP, "{answered} answered");
            assert!(refused > 0, "no packet was refused");
        }
    }

    /// Under a chain that names it, a packet, a chain before, a mode or a
    /// count of channels that differ get nothing.
    #[test]
    fn only_the_same_packet_after_the_same_ones_is_answered() {
        let cache = Cache::new(CAP);
        let given = Given { before: 5, channels: 1, mode: 0, packet: &[1, 2, 3] };
        cache.put(77, &given, &[0.5; 4]);
        assert_eq!(cache.get(77, &given).as_deref(), Some(&[0.5; 4][..]));
        assert!(cache.get(78, &given).is_none());
        for other in [
            Given { before: 6, ..given },
            Given { channels: 2, ..given },
            Given { mode: 0x40, ..given },
            Given { packet: &[1, 2], ..given },
            Given { packet: &[1, 2, 4], ..given },
        ] {
            assert!(cache.get(77, &other).is_none());
            assert!(other.chain() != given.chain());
        }
        assert_eq!(given.chain(), Given { packet: &[1, 2, 3], ..given }.chain());
    }

    /// Room is made by letting go what nobody asked for first.
    #[test]
    fn what_was_asked_for_stays_another_turn() {
        let packet = [9u8; 100];
        let given = |n: u128| Given { before: n, channels: 1, mode: 0, packet: &packet };
        let pcm = [0.25f32; 960];
        let one = 100 + 960 * 4 + 256;
        let cache = Cache::new(4 * one);
        for n in 0..4 {
            cache.put(n, &given(n), &pcm);
        }
        assert!(cache.get(0, &given(0)).is_some());
        for n in 4..7 {
            cache.put(n, &given(n), &pcm);
            sound_lists(&cache);
        }
        // 1, 2 and 3 went. 0 stands behind 4 now; not asked again it goes in its turn.
        let there = || (0..10u128).filter(|n| cache.lock().by_chain.contains_key(n)).collect::<Vec<u128>>();
        assert_eq!(there(), [0, 4, 5, 6]);
        cache.put(7, &given(7), &pcm);
        assert_eq!(there(), [0, 5, 6, 7]);
        cache.put(8, &given(8), &pcm);
        assert_eq!(there(), [5, 6, 7, 8]);
        // Larger than all the room: nothing stays, and nothing breaks.
        cache.put(9, &given(9), &[0.0; 8000]);
        assert_eq!((there().len(), sound_lists(&cache)), (0, 0));
    }

    /// Run on the release build:
    /// `cargo test --release -p larp-hle --lib timing_ -- --ignored --nocapture`.
    #[test]
    #[ignore = "timing"]
    fn timing_opus() {
        let packets = sound(2, 0.05, 40);
        let mut pcm = Vec::new();
        let mut best = [f64::MAX; 4];
        let mut time = |which: usize, stream: &mut Stream, cache: &Cache, packets: &[Vec<u8>], way: Way| {
            let at = std::time::Instant::now();
            for packet in packets {
                let _ = std::hint::black_box(stream.decode_with(cache, packet, &mut pcm, way));
            }
            best[which] = best[which].min(at.elapsed().as_secs_f64() * 1e6 / packets.len() as f64);
        };
        for _ in 0..200 {
            let cache = Cache::new(CAP);
            time(0, &mut Stream::new(2).unwrap(), &cache, &packets[..32], Way::Plain);
            time(1, &mut Stream::new(2).unwrap(), &cache, &packets[..32], Way::Kept);
            let mut stream = Stream::new(2).unwrap();
            time(2, &mut stream, &cache, &packets[..32], Way::Kept);
            time(3, &mut stream, &cache, &packets[39..], Way::Kept);
        }
        let [plain, kept, again, departs] = best;
        println!(
            "timing Opus: {plain:.1} us a packet decoded, {kept:.1} decoded and kept, {again:.1} answered; the one after 32 answered {departs:.0}"
        );
    }
}
