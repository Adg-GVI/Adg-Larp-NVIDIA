//! C3HUNT: the bloom's levels by our text (`shaders/replace/bloom_level.hlsli`; `docs/topics/core3-additions.md` "The glow
//! under an upscaler") on the card: a glint one rendered pixel wide, by how many pixels of the picture it covers and where
//! it lies among the taps. Light is in units of 1 / (k x exposure), the light at which a tap weighs half.

use super::{BLOOM, inputs, load};
use crate::ported::testcard::Card;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use windows::Win32::Graphics::Direct3D12::*;

fn set(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..").join("shaders").join(name)
}

/// `source` compiled as the build compiles the set, given to `with`.
fn compiled<T>(source: &str, name: &str, with: impl Fn(&Path) -> T) -> T {
    static MADE: AtomicU64 = AtomicU64::new(0);
    let exe = std::env::current_exe().expect("the test's path");
    let dir = exe.parent().expect("its folder").join(format!("c3hunt-bloom-test-{}-{}", std::process::id(), MADE.fetch_add(1, Relaxed)));
    std::fs::create_dir_all(&dir).expect("made");
    let (from, to) = (dir.join("bloom.hlsl"), dir.join(name));
    std::fs::write(&from, source).expect("written");
    let run = std::process::Command::new(super::tests::dxc_exe())
        .args(["-nologo", "-T", "cs_6_6", "-E", "main", "-HV", "2021", "-O3", "-Qstrip_reflect", "-D", "LARP_COUNTS", "-I"])
        .arg(set("replace"))
        .arg(&from)
        .arg("-Fo")
        .arg(&to)
        .output()
        .expect("dxc runs");
    assert!(run.status.success(), "{name}: {}", String::from_utf8_lossy(&run.stderr));
    let got = with(&to);
    std::fs::remove_dir_all(&dir).ok();
    got
}

/// 28 x 28 texels of a level over a picture of 56 x 56 pixels: `dark`, and in it a square of `light`, `wide` pixels across
/// round `at`. A read between pixels is their mean by nearness, as the title's sampler gives it.
const PROGRAM: &str = r#"
#define BLOOM_APART
#include "bloom_level.hlsli"
cbuffer c : register(b0, space0) { float2 at; float across; float light; float dark; uint wide; };
RWByteAddressBuffer made : register(u0, space0);
float covered(float x, float c) { return saturate(min(x + 1.0f, c + 0.5f * across) - max(x, c - 0.5f * across)); }
float pixel(float2 p)
{
    const float part = covered(p.x, at.x) * covered(p.y, at.y);
    return part > 0.0f ? dark + light * part : dark;
}
float3 bloom_source(float2 uv)
{
    const float2 p = uv * 56.0f - 0.5f, f = frac(p), a = floor(p);
    // (What has no share is left out: no share of an endless light is none.)
    float v = 0.0f;
    for (uint k = 0u; k < 4u; k++)
    {
        const float2 o = float2(k & 1u, k >> 1u), s = lerp(1.0f - f, f, o);
        if (s.x * s.y > 0.0f) v += s.x * s.y * pixel(a + o);
    }
    return v.xxx;
}
[numthreads(16, 16, 1)]
void main(uint3 group : SV_GroupID, uint3 thread : SV_GroupThreadID, uint i : SV_GroupIndex)
{
    Bloom b;
    b.texel = (1.0f / 28.0f).xx;
    b.exposure = 0.05f;
    b.k = 20.0f;
    b.wide = wide != 0u;
    bloom_take(b, group.xy, thread.xy, i);
    GroupMemoryBarrierWithGroupSync();
    if (all(thread.xy >= 1u) && all(thread.xy <= BLOOM_TEXELS))
    {
        bool held;
        const float3 c = bloom_give(b, thread.xy, held);
        const uint2 to = group.xy * BLOOM_TEXELS + thread.xy - 1u;
        made.Store(4u * (to.x + 28u * to.y), asuint(c.y) | (held ? 0x80000000u : 0u));
    }
}
"#;

struct Level {
    card: Card,
    root: ID3D12RootSignature,
    pipeline: ID3D12PipelineState,
    made: (ID3D12Resource, *mut u8, u64),
}

impl Level {
    fn new() -> Level {
        let card = Card::new();
        let params = [
            D3D12_ROOT_PARAMETER1 {
                ParameterType: D3D12_ROOT_PARAMETER_TYPE_32BIT_CONSTANTS,
                Anonymous: D3D12_ROOT_PARAMETER1_0 {
                    Constants: D3D12_ROOT_CONSTANTS { ShaderRegister: 0, RegisterSpace: 0, Num32BitValues: 6 },
                },
                ShaderVisibility: D3D12_SHADER_VISIBILITY_ALL,
            },
            D3D12_ROOT_PARAMETER1 {
                ParameterType: D3D12_ROOT_PARAMETER_TYPE_UAV,
                Anonymous: D3D12_ROOT_PARAMETER1_0 {
                    Descriptor: D3D12_ROOT_DESCRIPTOR1 {
                        ShaderRegister: 0,
                        RegisterSpace: 0,
                        Flags: D3D12_ROOT_DESCRIPTOR_FLAG_DATA_VOLATILE,
                    },
                },
                ShaderVisibility: D3D12_SHADER_VISIBILITY_ALL,
            },
        ];
        let (root, _) = crate::pipeline::host::root_signature(&card.device, &params, &[], true).expect("a root signature");
        let code = compiled(PROGRAM, "bloom.dxil", |to| std::fs::read(to).expect("compiled"));
        let desc = D3D12_COMPUTE_PIPELINE_STATE_DESC {
            // SAFETY: a borrowed pointer the description never releases.
            pRootSignature: unsafe { std::mem::transmute_copy(&root) },
            CS: D3D12_SHADER_BYTECODE { pShaderBytecode: code.as_ptr().cast(), BytecodeLength: code.len() },
            ..Default::default()
        };
        // SAFETY: a live description.
        let pipeline = unsafe { card.device.CreateComputePipelineState(&desc) }.expect("a pipeline");
        let made = card.shared(4 * 28 * 28);
        Level { card, root, pipeline, made }
    }

    /// The level's texels, and how many of them held a light down.
    fn of(&mut self, at: [f32; 2], across: f32, light: f32, dark: f32, wide: bool) -> (Vec<f32>, usize) {
        let words = [at[0].to_bits(), at[1].to_bits(), across.to_bits(), light.to_bits(), dark.to_bits(), u32::from(wide)];
        // SAFETY: an open list; the buffer and the pipeline live until it ran.
        unsafe {
            let l = &self.card.list;
            l.SetComputeRootSignature(&self.root);
            l.SetPipelineState(&self.pipeline);
            l.SetComputeRoot32BitConstants(0, 6, words.as_ptr().cast(), 0);
            l.SetComputeRootUnorderedAccessView(1, self.made.2);
            l.Dispatch(2, 2, 1);
        }
        self.card.run();
        let words: Vec<u32> = (0..28 * 28).map(|k| crate::ported::testcard::word(self.made.1, k)).collect();
        (words.iter().map(|w| f32::from_bits(w & 0x7fff_ffff)).collect(), words.iter().filter(|w| **w >> 31 != 0).count())
    }

    /// The brightest texel a glint of `light`, `across` pixels wide, leaves at any of 64 places among the taps, and the fewest
    /// texels that held it.
    fn glint(&mut self, across: f32, light: f32, wide: bool) -> (f32, usize) {
        (0..64).fold((0.0, usize::MAX), |(most, held), k| {
            let at = [26.0 + (k % 8) as f32 * 0.5, 26.0 + (k / 8) as f32 * 0.5];
            let (level, now) = self.of(at, across, light, 0.02, wide);
            (level.iter().copied().fold(most, f32::max), held.min(now))
        })
    }
}

/// The run's own fault (c3hunt11: the brightest light of the first level 122-178 with the title's own upscaler, 3000-7000 with
/// DLSS Performance, 6500-10300 with Ultra Performance), and what the wide taps make of the same glints.
#[test]
fn a_glint_is_held_down_whatever_the_render_size() {
    let mut level = Level::new();
    // As it is rendered, a pixel a pixel, on the grid: the title's taps hold it.
    let (own, _) = level.of([28.5, 28.5], 1.0, 2400.0, 0.02, false);
    let own = own.iter().copied().fold(0.0, f32::max);
    assert!(own < 1.0, "{own}");
    // Two and three pixels wide: the title's taps let a seventh and a third of it through.
    let (performance, ultra) = (level.glint(2.0, 2400.0, false).0, level.glint(2.98, 2400.0, false).0);
    assert!(performance > 200.0 && ultra > 600.0, "{performance} {ultra}");
    for across in [1.72, 2.0, 2.98] {
        let (most, held) = level.glint(across, 2400.0, true);
        assert!(most < 8.0 && held > 0, "{across} pixels: {most}, held in {held} texels");
    }
}

#[test]
fn what_is_wide_keeps_its_light() {
    let mut level = Level::new();
    for wide in [false, true] {
        let (even, held) = level.of([28.0, 28.0], 0.0, 0.0, 0.7, wide);
        assert!(even.iter().all(|v| (v - 0.7).abs() < 1e-4) && held == 0, "a plain field, wide {wide}: {held} held");
        // A lamp's face 24 pixels across: its middle has its light, what lies past the taps' reach has none of it.
        let (lamp, _) = level.of([28.0, 28.0], 24.0, 8.0, 0.02, wide);
        assert!((lamp[14 + 28 * 14] - 8.02).abs() < 1e-3, "wide {wide}: {}", lamp[14 + 28 * 14]);
        assert!((lamp[2 + 28 * 14] - 0.02).abs() < 1e-4, "wide {wide}: {}", lamp[2 + 28 * 14]);
        // Infinitely bright weighs nothing: all stays dark (a box of nothing else is 0, as the title has it).
        let (endless, _) = level.of([28.0, 28.0], 2.0, f32::INFINITY, 0.02, wide);
        assert!(endless.iter().all(|v| (0.0..0.0201).contains(v)), "wide {wide}: {}", endless.iter().copied().fold(0.0, f32::max));
        assert!((endless[2 + 28 * 2] - 0.02).abs() < 1e-4, "wide {wide}: {}", endless[2 + 28 * 2]);
    }
}

/// Both programs bind what their translations bind, the scene's depth and the counters, and look the depth up at every one of
/// the title's nine depth pyramids, as the set without ray tracing does.
#[test]
fn the_levels_compile_and_know_the_rendered_size() {
    let line = |file: &Path, register: &str| {
        let text = std::fs::read_to_string(file).expect("an .inputs file");
        text.lines().find(|l| l.starts_with(register)).expect("its depth").split_once(' ').expect("a line").1.to_owned()
    };
    let nine = line(&set("replace-nort").join("b48d48f8304e5bd3.compute.inputs"), "t241");
    for hash in BLOOM {
        let text = std::fs::read_to_string(set("replace").join(format!("{hash}.compute.hlsl"))).expect("the file");
        let file = compiled(&text, &format!("{hash}.compute.dxil"), |to| load(to).unwrap_or_else(|e| panic!("{hash}: {e}")).1);
        let bound: BTreeSet<_> = file.bindings.iter().flat_map(|b| (b.lower..=b.upper).map(|r| (b.kind, b.space, r))).collect();
        // Kind (1 sampler, 2 constants, 3 texture, 4 raw view, 7 raw unordered view), space, register.
        assert_eq!(bound, BTreeSet::from([(1, 0, 0), (2, 0, 0), (3, 1, 240), (4, 1, 252), (4, 1, 253), (7, 1, 252)]), "{hash}");
        let given = set("replace").join(format!("{hash}.compute.inputs"));
        assert_eq!(line(&given, "t240"), nine, "{hash}");
        let declared = inputs(&std::fs::read_to_string(&given).expect("the file")).expect("it reads");
        // Each adds where its own file says (`the_two_sets_count_apart`).
        let counts = declared.counts.expect("counts");
        let level = std::fs::read_to_string(set("replace").join("bloom_level.hlsli")).expect("the text");
        let sums: Vec<&str> = level.split("const uint sum = ").skip(1).filter_map(|t| t.split(';').next()).collect();
        let its = sums[usize::from(!text.contains("#define BLOOM_MASK"))];
        assert!(declared.as_translation && sums.len() == 2 && its == format!("{:#x}u", counts.byte), "{hash}: {sums:?}");
    }
}

/// The level by its formula: 28 x 28 texels over the same picture. (The title's own was held against its code, a group of it.)
fn by_formula(at: [f64; 2], across: f64, light: f64, dark: f64, wide: bool) -> Vec<f64> {
    let covered = |x: f64, c: f64| ((x + 1.0).min(c + 0.5 * across) - x.max(c - 0.5 * across)).clamp(0.0, 1.0);
    let pixel = |x: f64, y: f64| dark + light * covered(x, at[0]) * covered(y, at[1]);
    // A read at a place counted in texels, between pixels.
    let read = |x: f64, y: f64| {
        let (x, y) = (2.0 * x - 0.5, 2.0 * y - 0.5);
        let (a, b, f, g) = (x.floor(), y.floor(), x - x.floor(), y - y.floor());
        (1.0 - g) * ((1.0 - f) * pixel(a, b) + f * pixel(a + 1.0, b)) + g * ((1.0 - f) * pixel(a, b + 1.0) + f * pixel(a + 1.0, b + 1.0))
    };
    // The mean of taps by their shares and weights.
    let weighed = |taps: &[(f64, f64)]| {
        let sum = taps.iter().fold((0.0, 0.0), |s, (share, c)| (s.0 + share * c / (1.0 + c), s.1 + share / (1.0 + c)));
        sum.0 / sum.1
    };
    let square = |x: f64, y: f64| [(1.0, read(x, y)), (1.0, read(x + 1.0, y)), (1.0, read(x, y + 1.0)), (1.0, read(x + 1.0, y + 1.0))];
    (0..28 * 28)
        .map(|n| {
            let (x, y) = (f64::from(n % 28), f64::from(n / 28));
            if !wide {
                let outer: f64 = [(-0.5, -0.5), (0.5, -0.5), (-0.5, 0.5), (0.5, 0.5)].iter().map(|o| weighed(&square(x + o.0, y + o.1))).sum();
                return 0.5 * weighed(&square(x, y)) + 0.125 * outer;
            }
            let tap = |i: f64, j: f64| square(x + i, y + j).iter().map(|s| 0.25 * s.1).sum::<f64>();
            let mut taps = vec![(0.125, tap(0.0, 0.0))];
            for (i, j) in [(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
                taps.push((0.125, tap(i, j)));
                taps.push((0.03125, tap(2.0 * i, 2.0 * j)));
                // A quarter turn of the corner: an edge's middle.
                taps.push((0.0625, tap(i + j, j - i)));
            }
            weighed(&taps)
        })
        .collect()
}

/// Every texel as the formula has it, over the seams of the four groups too.
#[test]
fn every_texel_is_the_formula_s() {
    let mut level = Level::new();
    for (at, across) in [([28.0, 28.0], 2.0), ([27.3, 29.1], 2.98), ([13.5, 41.2], 1.0), ([1.0, 55.0], 5.0)] {
        for wide in [false, true] {
            let (made, _) = level.of(at, across, 100.0, 0.5, wide);
            let right = by_formula(at.map(f64::from), f64::from(across), 100.0, 0.5, wide);
            for (n, (made, right)) in made.iter().zip(&right).enumerate() {
                let (made, texel) = (f64::from(*made), (n % 28, n / 28));
                assert!((made - right).abs() < 2e-3 + 1e-3 * right, "{at:?} {across} wide {wide}, {texel:?}: {made} for {right}");
            }
        }
    }
}
