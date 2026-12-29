//! Samplers as the host describes them, from the console's sampler
//! description (`CreateSamplerX`), which names the hardware's sampler
//! fields. (Immediate samplers in shader code come decoded with the
//! translation.)

use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering::Relaxed};

use windows::Win32::Graphics::Direct3D12::*;

/// The fields both forms share.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Fields {
    /// Point 0, bilinear 1, anisotropic point 2, anisotropic bilinear 3.
    mag: u32,
    min: u32,
    /// None 0, point 1, linear 2.
    mip: u32,
    /// Plain 0, minimum 1, maximum 2.
    mode: u32,
    /// Host address modes.
    address: [u32; 3],
    anisotropy: u32,
    /// Host comparison function.
    compare: u32,
    min_lod: f32,
    max_lod: f32,
    bias: f32,
    border: [f32; 4],
}

impl Fields {
    fn host(&self) -> D3D12_SAMPLER_DESC {
        let linear = |f: u32| u32::from(f == 1 || f == 3);
        let aniso = self.mag >= 2 || self.min >= 2;
        // The console compares when the instruction says so, with the
        // sampler's function; the host needs a comparison sampler for that.
        // A sampler given a real test (less ... greater-or-equal) is one;
        // never, always and none are plain samplers.
        const LESS: u32 = 2;
        const GREATER_EQUAL: u32 = 7;
        let compares = (LESS..=GREATER_EQUAL).contains(&self.compare);
        let reduction = match self.mode {
            1 => 2,
            2 => 3,
            _ => u32::from(compares),
        };
        let filter = if aniso {
            0x55
        } else {
            linear(self.min) << 4 | linear(self.mag) << 2 | u32::from(self.mip == 2)
        };
        D3D12_SAMPLER_DESC {
            Filter: D3D12_FILTER((reduction << 7 | filter) as i32),
            AddressU: D3D12_TEXTURE_ADDRESS_MODE(self.address[0] as i32),
            AddressV: D3D12_TEXTURE_ADDRESS_MODE(self.address[1] as i32),
            AddressW: D3D12_TEXTURE_ADDRESS_MODE(self.address[2] as i32),
            MipLODBias: self.bias,
            MaxAnisotropy: if aniso {
                self.anisotropy.clamp(1, 16)
            } else {
                1
            },
            ComparisonFunc: D3D12_COMPARISON_FUNC(self.compare.max(1) as i32),
            BorderColor: self.border,
            MinLOD: self.min_lod,
            // Without a mip filter the console samples mip 0 only.
            MaxLOD: if self.mip == 0 {
                self.min_lod
            } else {
                self.max_lod
            },
        }
    }
}

/// Whether the secondary level bias is taken ([`second_bias`]).
static SECOND: AtomicBool = AtomicBool::new(true);
/// Samplers made with a secondary bias and it taken, and not; the last one's bias as given to the card (bits).
static TAKEN: [AtomicU64; 2] = [AtomicU64::new(0), AtomicU64::new(0)];
static LAST: AtomicU32 = AtomicU32::new(0);

/// C3LMB: takes the samplers' secondary level bias from now on, or leaves it out. Those made before stay.
pub fn second_bias(on: bool) {
    SECOND.store(on, Relaxed);
}

/// C3LIGHT: how many levels finer than the picture's own lines ask for the textures are read (bits): 0, or what
/// `LARP_MIP_FINER` or the run's trial says ([`crate::trial`]).
static FINER: AtomicU32 = AtomicU32::new(0);

/// C3LIGHT: takes [`FINER`] as it is asked for now; whether that is a change. Samplers made before stay.
pub fn finer() -> bool {
    use crate::trial::{Name, value};
    static OWN: std::sync::OnceLock<f32> = std::sync::OnceLock::new();
    let own = *OWN.get_or_init(|| {
        let text = std::env::var("LARP_MIP_FINER").ok();
        text.and_then(|t| t.trim().parse().ok()).filter(|v| (0.0..=2.0).contains(v)).unwrap_or(0.0)
    });
    let now = value(Name::MipFiner).unwrap_or(own).to_bits();
    FINER.swap(now, Relaxed) != now
}

/// Samplers made since the start with a secondary bias, taken and left out, and the bias the last one got.
pub fn second_biases() -> (u64, u64, f32) {
    (TAKEN[0].load(Relaxed), TAKEN[1].load(Relaxed), f32::from_bits(LAST.load(Relaxed)))
}

/// The most the card reads along a surface seen at a slant.
const MOST: u32 = 16;
/// Whether samplers that read along a slant do so [`MOST`] times ([`slants`]).
static SLANTS: AtomicBool = AtomicBool::new(true);
/// Samplers asked for since the start: anisotropic ones by their count (1, 2, 3 to 4, 5 to 8, more), those of them given
/// [`MOST`], and points the title writes as anisotropic with a count of one.
static ASKED: [AtomicU64; 7] = [const { AtomicU64::new(0) }; 7];

/// Whether an anisotropic point with a count of one is a point ([`points`]).
static POINTS: AtomicBool = AtomicBool::new(true);

/// C3LMB: the title writes a point sampler as an anisotropic point with a count of one (`FUN_1412b96b0`: 2 where its
/// own description says no linear filter), and the console reads one texel; D3D's anisotropic filter with a count of one
/// mixes the four around it. From now on such a one is a point, or as before (larp-more-better's `point_1x`). Those made
/// before stay.
pub fn points(on: bool) {
    POINTS.store(on, Relaxed);
}

/// C3LMB: the title's plain anisotropic samplers read [`MOST`] times from now on, or as often as it says. Those made
/// before stay.
pub fn slants(on: bool) {
    SLANTS.store(on, Relaxed);
}

/// [`ASKED`].
pub fn slants_asked() -> [u64; 7] {
    std::array::from_fn(|i| ASKED[i].load(Relaxed))
}

/// The count of an anisotropic sampler (docs/topics/lmb-ports.md "Slants and points"): the console's are small, and a road
/// further off than its count times the camera's height is read from coarser levels all the way, to turn sharp as it
/// comes near. Comparing and least or greatest samplers keep theirs, and a count of one is no slant's
/// (larp-more-better's `aniso_16`).
fn count(words: &[u32; 27], on: bool) -> u32 {
    let (linear, asked) = (words[1] == 3 && words[2] == 3, words[13]);
    let plain = words[5] == 0 && !(2..=7).contains(&words[16]);
    if on && linear && plain && (2..MOST).contains(&asked) { MOST } else { asked }
}

/// The bias of the texture's level: the description's own and its secondary one (`MipLODBiasSecondary`), which the
/// console adds. The title puts what its upscaler wants there, log2(render / output) - 1 (`FUN_1428f19d0`,
/// `FUN_1412b96b0`), and leaves the first 0. C3LIGHT: the 1 is left out: log2(render / output) is what the same picture
/// drawn at the output's own lines reads, as a Series X does (its upscaler asks for no bias). With the 1 a road's
/// grooves stand at two to a line of the picture, and no upscaler can tell them from curved rings (run c3light2;
/// docs/topics/lmb-ports.md "The samplers' second bias"). `finer`: so many levels finer than that.
fn level_bias(first: f32, second: f32, finer: f32) -> f32 {
    added(first, if second < 0.0 { (second.max(-2.0) + 1.0).min(0.0) - finer } else { second })
}

/// The two biases together, as the console adds them.
fn added(first: f32, second: f32) -> f32 {
    let number = |v: f32| if v.is_finite() { v } else { 0.0 };
    // The hardware's range of the second: six bits, four of them fraction.
    (number(first) + number(second).clamp(-2.0, 31.0 / 16.0)).clamp(D3D12_MIP_LOD_BIAS_MIN, D3D12_MIP_LOD_BIAS_MAX)
}

/// C3LIGHT: whether the title's upscaler is its FidelityFX path, whose secondary bias has the 1 in it ([`level_bias`]): on a
/// Series S always, else while DLSS or FSR answers in its place. Its own (TAA2) asks for none and hands on the player's
/// `manual_mip_bias` as it is (`FUN_1413f3f60`, `FUN_1413f44a0`).
fn upscaled() -> bool {
    crate::dlss::on() || crate::console::current() == crate::console::Console::SeriesS
}

/// A sampler's description with its secondary level bias in the first and its [`count`], for the record of its slot: one
/// made again after [`second_bias`], [`points`] or [`slants`] is another description, so its slot is written again.
pub(crate) fn biased(words: [u32; 27]) -> [u32; 27] {
    biased_for(words, f32::from_bits(words[12]) != 0.0 && upscaled())
}

/// [`biased`]; `upscaled`: the secondary bias is an upscaler's ([`upscaled`]), else the player's own.
fn biased_for(mut words: [u32; 27], upscaled: bool) -> [u32; 27] {
    let second = f32::from_bits(words[12]);
    if second != 0.0 {
        let taken = SECOND.load(Relaxed);
        if taken {
            let first = f32::from_bits(words[11]);
            let given = if upscaled { level_bias(first, second, f32::from_bits(FINER.load(Relaxed))) } else { added(first, second) };
            words[11] = given.to_bits();
        }
        words[12] = 0;
        TAKEN[usize::from(!taken)].fetch_add(1, Relaxed);
        LAST.store(words[11], Relaxed);
    }
    if words[1] >= 2 || words[2] >= 2 {
        let asked = words[13];
        words[13] = count(&words, SLANTS.load(Relaxed));
        let kind = [1, 2, 4, 8].iter().position(|most| asked <= *most).unwrap_or(4);
        ASKED[kind].fetch_add(1, Relaxed);
        ASKED[5].fetch_add(u64::from(words[13] != asked), Relaxed);
        if asked <= 1 && words[1] == 2 && words[2] == 2 {
            ASKED[6].fetch_add(1, Relaxed);
            if POINTS.load(Relaxed) {
                (words[1], words[2]) = (0, 0);
            }
        }
    }
    words
}

/// The console's sampler description (27 words): flags, magnification,
/// minification, mip and depth filters, filter mode, three address modes,
/// minimum and maximum LOD, LOD bias, secondary bias, anisotropy, its bias
/// and threshold, comparison, border color, then tuning words.
pub(crate) fn console(words: &[u32; 27]) -> D3D12_SAMPLER_DESC {
    let f = |i: usize| f32::from_bits(words[i]);
    Fields {
        mag: words[1],
        min: words[2],
        mip: words[3],
        mode: words[5],
        address: [words[6], words[7], words[8]],
        min_lod: f(9),
        max_lod: f(10),
        bias: f(11),
        anisotropy: words[13],
        compare: words[16],
        border: [f(17), f(18), f(19), f(20)],
    }
    .host()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_upscalers_level_bias_is_taken() {
        let near = |a: f32, b: f32| (a - b).abs() < 1e-3;
        // As the title makes it: log2(render / output) - 1.
        let title = |scale: f32| scale.log2() - 1.0;
        // C3LIGHT: the 1 left out, so what the output's own lines read; nothing upscaled, none.
        assert!(near(level_bias(0.0, title(0.5), 0.0), -1.0));
        assert!(near(level_bias(0.0, title(2.0 / 3.0), 0.0), -0.585));
        assert!(near(level_bias(0.0, title(1.0), 0.0), 0.0));
        assert!(near(level_bias(0.0, title(2.0 / 3.0), 0.95), -1.535));
        // None asked: the first one alone.
        for finer in [0.0, 0.95] {
            assert!(near(level_bias(0.25, 0.0, finer), 0.25));
            assert!(near(level_bias(0.0, 0.5, finer), 0.5));
            assert_eq!(level_bias(0.0, f32::NAN, finer), 0.0);
        }
        let mut words = [0; 27];
        words[12] = title(0.5).to_bits();
        assert!(near(console(&biased_for(words, true)).MipLODBias, -1.0));
        // With the title's own upscaler it is the player's number, whole.
        for by_hand in [-0.5f32, -1.0, -2.0, 0.5] {
            words[12] = by_hand.to_bits();
            assert!(near(console(&biased_for(words, false)).MipLODBias, by_hand));
        }
    }

    #[test]
    fn slants_are_read_sixteen_times() {
        let made = |mag, min, mode, asked, compare| {
            let mut w = [0; 27];
            (w[1], w[2], w[3], w[5], w[13], w[16]) = (mag, min, 2, mode, asked, compare);
            w
        };
        for asked in [2, 4, 8] {
            assert_eq!(count(&made(3, 3, 0, asked, 1), true), 16);
            assert_eq!(count(&made(3, 3, 0, asked, 1), false), asked);
        }
        // One read, a comparison, the least or greatest of them, and points stay the title's.
        assert_eq!(count(&made(3, 3, 0, 1, 1), true), 1);
        assert_eq!(count(&made(3, 3, 0, 4, 4), true), 4);
        assert_eq!(count(&made(3, 3, 1, 4, 1), true), 4);
        assert_eq!(count(&made(2, 2, 0, 1, 1), true), 1);
        let given = console(&biased(made(3, 3, 0, 4, 1)));
        assert_eq!((given.Filter.0, given.MaxAnisotropy), (0x55, 16));
    }

    /// On the card: between two texels, 0 and 1, at a tenth of the way from the edge, the title's point as D3D's
    /// anisotropic filter with a count of one gives a mix, and as we give it the texel it is in.
    #[test]
    fn a_point_with_a_count_of_one_reads_one_texel() {
        let mut asked = [0; 27];
        (asked[1], asked[2], asked[3], asked[13], asked[16]) = (2, 2, 2, 1, 1);
        (asked[6], asked[7], asked[8], asked[10]) = (3, 3, 3, 15f32.to_bits());
        let (before, given) = (console(&asked), console(&biased(asked)));
        assert_eq!((before.Filter.0, before.MaxAnisotropy), (0x55, 1));
        assert_eq!((given.Filter.0, given.MaxAnisotropy), (1, 1));

        let mut card = crate::ported::testcard::Card::new();
        const SAMPLERS: D3D12_DESCRIPTOR_HEAP_TYPE = D3D12_DESCRIPTOR_HEAP_TYPE_SAMPLER;
        // SAFETY: a plain creation of a heap and two descriptors in it on a live device.
        let samplers: ID3D12DescriptorHeap = unsafe {
            let heap: ID3D12DescriptorHeap = card
                .device
                .CreateDescriptorHeap(&D3D12_DESCRIPTOR_HEAP_DESC {
                    Type: SAMPLERS,
                    NumDescriptors: 256,
                    Flags: D3D12_DESCRIPTOR_HEAP_FLAG_SHADER_VISIBLE,
                    NodeMask: 0,
                })
                .expect("a heap");
            let (start, step) = (heap.GetCPUDescriptorHandleForHeapStart().ptr, card.device.GetDescriptorHandleIncrementSize(SAMPLERS));
            card.device.CreateSampler(&before, D3D12_CPU_DESCRIPTOR_HANDLE { ptr: start });
            card.device.CreateSampler(&given, D3D12_CPU_DESCRIPTOR_HANDLE { ptr: start + step as usize });
            heap
        };
        let [mixed, point] = card.sampled(&samplers, [0, 1], 0.55);
        println!("bytes: a point asked for as anisotropic with a count of one: {mixed} before, {point} now");
        assert_eq!(point, 1.0);
        assert!((0.55..0.65).contains(&mixed), "{mixed}");
    }
}
