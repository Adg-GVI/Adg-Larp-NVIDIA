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

/// CGBJ C3LMB: takes the samplers' secondary level bias from now on, or leaves it out. Those made before stay.
pub fn second_bias(on: bool) {
    SECOND.store(on, Relaxed);
}

/// Whether the title's number is taken whole at the output's own size too ([`level_bias`]).
static WHOLE: AtomicBool = AtomicBool::new(true);

/// CGBJ C3LMB: takes the secondary level bias whole at the output's own size from now on, or not. Those made before stay.
pub fn whole_bias(on: bool) {
    WHOLE.store(on, Relaxed);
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

/// CGBJ C3LMB: the title writes a point sampler as an anisotropic point with a count of one (`FUN_1412b96b0`: 2 where its
/// own description says no linear filter), and the console reads one texel; D3D's anisotropic filter with a count of one
/// mixes the four around it. From now on such a one is a point, or as before (larp-more-better's `point_1x`). Those made
/// before stay.
pub fn points(on: bool) {
    POINTS.store(on, Relaxed);
}

/// CGBJ C3LMB: the title's plain anisotropic samplers read [`MOST`] times from now on, or as often as it says. Those made
/// before stay.
pub fn slants(on: bool) {
    SLANTS.store(on, Relaxed);
}

/// [`ASKED`].
pub fn slants_asked() -> [u64; 7] {
    std::array::from_fn(|i| ASKED[i].load(Relaxed))
}

/// The count of an anisotropic sampler (docs/topics/lmb-ports.md "The road ahead"): the console's are small, and a road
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
/// `FUN_1412b96b0`), and leaves the first 0; it was left out here, so every texture of an upscaled picture was read one
/// to two levels too coarse. NVIDIA asks for the same number with a small amount taken off, at the output's own size
/// too: DLAA has many frames to find the finer level in. Not `whole`, the 1 goes near that size (larp-more-better's
/// `sampler.rs`), and what is near the camera is softer than at half the lines (run c3lmb34).
fn level_bias(first: f32, second: f32, whole: bool) -> f32 {
    let number = |v: f32| if v.is_finite() { v } else { 0.0 };
    // The hardware's range: six bits, four of them fraction.
    let second = number(second).clamp(-2.0, 31.0 / 16.0);
    let second = if second < 0.0 {
        /// Taken off the title's number where the picture is upscaled.
        const LESS: f32 = 0.05;
        // Render lines by output lines: all of the 1 from 0.85 down, none of it at 0.99.
        let scale = 2f32.powf((second + 1.0).min(0.0));
        let all = if whole { 1.0 } else { ((0.99 - scale) / (0.99 - 0.85)).clamp(0.0, 1.0) };
        (second + 1.0 - all * (1.0 - LESS)).min(0.0)
    } else {
        second
    };
    (number(first) + second).clamp(D3D12_MIP_LOD_BIAS_MIN, D3D12_MIP_LOD_BIAS_MAX)
}

/// A sampler's description with its secondary level bias in the first and its [`count`], for the record of its slot: one
/// made again after [`second_bias`], [`points`] or [`slants`] is another description, so its slot is written again.
pub(crate) fn biased(mut words: [u32; 27]) -> [u32; 27] {
    let second = f32::from_bits(words[12]);
    if second != 0.0 {
        let taken = SECOND.load(Relaxed);
        if taken {
            words[11] = level_bias(f32::from_bits(words[11]), second, WHOLE.load(Relaxed)).to_bits();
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
        for whole in [true, false] {
            assert!(near(level_bias(0.0, title(0.5), whole), -1.95));
            assert!(near(level_bias(0.0, title(2.0 / 3.0), whole), -1.535));
            // None asked: the first one alone.
            assert!(near(level_bias(0.25, 0.0, whole), 0.25));
            assert!(near(level_bias(0.0, 0.5, whole), 0.5));
            assert_eq!(level_bias(0.0, f32::NAN, whole), 0.0);
        }
        // Nothing upscaled.
        assert!(near(level_bias(0.0, title(1.0), true), -0.95));
        assert!(near(level_bias(0.0, title(1.0), false), 0.0));
        let mut words = [0; 27];
        words[12] = title(0.5).to_bits();
        assert!(near(console(&biased(words)).MipLODBias, -1.95));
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
        use crate::ported::testcard::{Card, compute_program, word};
        use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_R32_FLOAT, DXGI_SAMPLE_DESC};

        let mut asked = [0; 27];
        (asked[1], asked[2], asked[3], asked[13], asked[16]) = (2, 2, 2, 1, 1);
        (asked[6], asked[7], asked[8], asked[10]) = (3, 3, 3, 15f32.to_bits());
        let (before, given) = (console(&asked), console(&biased(asked)));
        assert_eq!((before.Filter.0, before.MaxAnisotropy), (0x55, 1));
        assert_eq!((given.Filter.0, given.MaxAnisotropy), (1, 1));

        let mut card = Card::new();
        let device = card.device.clone();
        let range = |kind, count| D3D12_DESCRIPTOR_RANGE1 {
            RangeType: kind,
            NumDescriptors: count,
            Flags: D3D12_DESCRIPTOR_RANGE_FLAG_NONE,
            OffsetInDescriptorsFromTableStart: D3D12_DESCRIPTOR_RANGE_OFFSET_APPEND,
            ..Default::default()
        };
        let views = [range(D3D12_DESCRIPTOR_RANGE_TYPE_UAV, 1), range(D3D12_DESCRIPTOR_RANGE_TYPE_SRV, 1)];
        let samplers = [range(D3D12_DESCRIPTOR_RANGE_TYPE_SAMPLER, 2)];
        let table = |ranges: &[D3D12_DESCRIPTOR_RANGE1]| D3D12_ROOT_PARAMETER1 {
            ParameterType: D3D12_ROOT_PARAMETER_TYPE_DESCRIPTOR_TABLE,
            Anonymous: D3D12_ROOT_PARAMETER1_0 {
                DescriptorTable: D3D12_ROOT_DESCRIPTOR_TABLE1 {
                    NumDescriptorRanges: ranges.len() as u32,
                    pDescriptorRanges: ranges.as_ptr(),
                },
            },
            ShaderVisibility: D3D12_SHADER_VISIBILITY_ALL,
        };
        let out = D3D12_ROOT_PARAMETER1 {
            ParameterType: D3D12_ROOT_PARAMETER_TYPE_UAV,
            Anonymous: D3D12_ROOT_PARAMETER1_0 {
                Descriptor: D3D12_ROOT_DESCRIPTOR1 { ShaderRegister: 1, ..Default::default() },
            },
            ShaderVisibility: D3D12_SHADER_VISIBILITY_ALL,
        };
        let params = [table(&views), table(&samplers), out];
        let (root, _) = crate::pipeline::host::root_signature(&device, &params, &[], true).expect("a root signature");
        let program = |source: &str| -> ID3D12PipelineState {
            let code = compute_program(source);
            let desc = D3D12_COMPUTE_PIPELINE_STATE_DESC {
                // SAFETY: borrowed for the call; the signature outlives it.
                pRootSignature: unsafe { std::mem::transmute_copy(&root) },
                CS: D3D12_SHADER_BYTECODE { pShaderBytecode: code.as_ptr().cast(), BytecodeLength: code.len() },
                ..Default::default()
            };
            // SAFETY: a plain creation; the code lives through it.
            unsafe { device.CreateComputePipelineState(&desc) }.expect("a pipeline")
        };
        let fill = program("RWTexture2D<float> made : register(u0); [numthreads(2, 1, 1)] void main(uint3 i : SV_DispatchThreadID) { made[i.xy] = i.x; }");
        let read = program(
            "Texture2D<float> t : register(t0); SamplerState s[2] : register(s0); RWByteAddressBuffer o : register(u1);
            [numthreads(1, 1, 1)] void main() {
                float2 at = float2(0.55, 0.5), n = 0.0001;
                o.Store(0, asuint(t.SampleGrad(s[0], at, n, n)));
                o.Store(4, asuint(t.SampleGrad(s[1], at, n, n)));
            }",
        );
        // SAFETY: plain creations of a texture, two heaps and their descriptors on a live device, and a list of ours that
        // is run to its end before any of them goes.
        unsafe {
            let mut made: Option<ID3D12Resource> = None;
            device
                .CreateCommittedResource(
                    &D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_DEFAULT, ..Default::default() },
                    D3D12_HEAP_FLAG_NONE,
                    &D3D12_RESOURCE_DESC {
                        Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D,
                        Width: 2,
                        Height: 1,
                        DepthOrArraySize: 1,
                        MipLevels: 1,
                        Format: DXGI_FORMAT_R32_FLOAT,
                        SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                        // (Any state in each list without a barrier.)
                        Flags: D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS | D3D12_RESOURCE_FLAG_ALLOW_SIMULTANEOUS_ACCESS,
                        ..Default::default()
                    },
                    D3D12_RESOURCE_STATE_COMMON,
                    None,
                    &mut made,
                )
                .expect("a texture");
            let texture = made.expect("a texture");
            let heap = |kind| -> ID3D12DescriptorHeap {
                device
                    .CreateDescriptorHeap(&D3D12_DESCRIPTOR_HEAP_DESC {
                        Type: kind,
                        NumDescriptors: 2,
                        Flags: D3D12_DESCRIPTOR_HEAP_FLAG_SHADER_VISIBLE,
                        NodeMask: 0,
                    })
                    .expect("a heap")
            };
            let (views, samplers) = (heap(D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV), heap(D3D12_DESCRIPTOR_HEAP_TYPE_SAMPLER));
            let at = |heap: &ID3D12DescriptorHeap, kind, n: usize| D3D12_CPU_DESCRIPTOR_HANDLE {
                ptr: heap.GetCPUDescriptorHandleForHeapStart().ptr + n * device.GetDescriptorHandleIncrementSize(kind) as usize,
            };
            device.CreateUnorderedAccessView(&texture, None::<&ID3D12Resource>, None, at(&views, D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV, 0));
            device.CreateShaderResourceView(&texture, None, at(&views, D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV, 1));
            device.CreateSampler(&before, at(&samplers, D3D12_DESCRIPTOR_HEAP_TYPE_SAMPLER, 0));
            device.CreateSampler(&given, at(&samplers, D3D12_DESCRIPTOR_HEAP_TYPE_SAMPLER, 1));
            let (_buffer, data, address) = card.shared(256);
            for program in [&fill, &read] {
                let list = &card.list;
                list.SetDescriptorHeaps(&[Some(views.clone()), Some(samplers.clone())]);
                list.SetComputeRootSignature(&root);
                list.SetComputeRootDescriptorTable(0, views.GetGPUDescriptorHandleForHeapStart());
                list.SetComputeRootDescriptorTable(1, samplers.GetGPUDescriptorHandleForHeapStart());
                list.SetComputeRootUnorderedAccessView(2, address);
                list.SetPipelineState(program);
                list.Dispatch(1, 1, 1);
                card.run();
            }
            let [mixed, point] = [0, 1].map(|k| f32::from_bits(word(data, k)));
            println!("bytes: a point asked for as anisotropic with a count of one: {mixed} before, {point} now");
            assert_eq!(point, 1.0);
            assert!((0.55..0.65).contains(&mixed), "{mixed}");
        }
    }
}
