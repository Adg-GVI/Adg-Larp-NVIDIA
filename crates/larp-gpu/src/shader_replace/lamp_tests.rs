//! C3HUNT (`docs/topics/lamp-shadows.md` "What a lamp's shadow remembers"): `shaders/replace/lamp_history.hlsli` on the card, in a small
//! picture of its own. A camera that travels sideways past a lamp's slanted shadow at a ray in eight pixels a frame: the edge's steps by the
//! title's rule and by ours. Floor that comes out from behind something that stands between it and the lamp. And something that comes straight
//! at the camera, with what a dev build counts of it.

use super::{SLOT_RT_COUNTS, STATE_BYTES, inputs, tests::in_a_dev_build};
use crate::ported::testcard::{Card, word};
use std::path::PathBuf;
use std::sync::OnceLock;
use windows::Win32::Graphics::Direct3D12::*;

fn set() -> PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..").join("shaders").join("replace")
}

/// The program compiled as the build compiles the set, or as a dev build does (`dev`), each once for the tests here.
fn code(dev: bool) -> &'static [u8] {
    static CODE: [OnceLock<Vec<u8>>; 2] = [const { OnceLock::new() }; 2];
    let figures = [("EDGE_AT", EDGE), ("LEAN_BY", LEAN), ("SOFT_BY", SOFT)];
    CODE[usize::from(dev)]
        .get_or_init(|| compile(&figures.iter().fold(PROGRAM.to_owned(), |t, (name, figure)| t.replace(name, &format!("{figure:?}f"))), dev))
}

fn compile(source: &str, dev: bool) -> Vec<u8> {
    let exe = std::env::current_exe().expect("the test's path");
    let dir = exe.parent().expect("its folder").join(format!("c3hunt-lamp-test-{}-{dev}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("made");
    let (from, to) = (dir.join("lamp.hlsl"), dir.join("lamp.dxil"));
    std::fs::write(&from, source).expect("written");
    let run = std::process::Command::new(super::tests::dxc_exe())
        .args(["-nologo", "-T", "cs_6_6", "-E", "main", "-HV", "2021", "-O3", "-Qstrip_reflect"])
        .args(if dev { &["-D", "LARP_COUNTS", "-D", "LARP_DEV_COUNTS"][..] } else { &[] })
        .arg("-I")
        .arg(set())
        .arg(&from)
        .arg("-Fo")
        .arg(&to)
        .output()
        .expect("dxc runs");
    let code = std::fs::read(&to);
    std::fs::remove_dir_all(&dir).ok();
    assert!(run.status.success(), "dxc: {}", String::from_utf8_lossy(&run.stderr));
    code.expect("compiled")
}

/// The picture, whole tiles.
const WIDE: usize = 256;
const HIGH: usize = 72;
/// The frames the camera travels, and where the shadow's edge is in the last: at `EDGE - LEAN * y`, `SOFT` pixels wide.
const FRAMES: u32 = 56;
const EDGE: f32 = 95.0;
const LEAN: f32 = 0.9;
const SOFT: f32 = 4.0;

const PROGRAM: &str = r#"
#define WIDE 256
#define HIGH 72
RWByteAddressBuffer state : register(u0, space0); // the atlas of the even frames, of the odd, what the floor's pixels got
cbuffer c : register(b0, space0) { uint op; uint told; uint frame; uint seed; float speed; float own; float before; uint frames; };
static const uint rule = told & 0xffu;

// The last frame as the traces find it. The camera looks at the ground 8 m off, 10 degrees down (op 1), or straight at a wall (0),
// or at something that has come `own` metres nearer since (2).
static const uint A = 0x100000u, B = 0x200000u;
static const float TAN = 0.045f;
static const float2 PITCH = float2(0.9848078f, 0.1736482f);
float3x3 rows()
{
    const float2 p = (op == 1u) ? PITCH : float2(1.0f, 0.0f);
    return float3x3(TAN * WIDE / HIGH, 0.0f, 0.0f, 0.0f, TAN * p.x, -p.y, 0.0f, TAN * p.y, p.x);
}
float pixel_width() { return 2.0f * TAN * 8.0f / HIGH; }
float depth_at(float2 uv)
{
    const float y = dot(rows()[1], float3(2.0f * uv.x - 1.0f, 1.0f - 2.0f * uv.y, 1.0f));
    return (op == 1u) ? (8.0f * -PITCH.y / y) : 8.0f;
}
float4 texel(uint at, int2 p)
{
    if (at == B + 320u) { return asfloat(256u + uint(p.y) * (WIDE / 8u) + uint(p.x)).xxxx; }
    if (at == B + 224u) { return asfloat(state.Load(4u * (((frame & 1u) * HIGH + uint(p.y)) * WIDE + uint(p.x)))).xxxx; }
    if (at == A + 4672u) { return (op == 1u) ? float4(0.0f, float3(0xffu, 0xf7u, 0xffu) / 255.0f) : 1.0f.xxxx; }
    return 0.0f.xxxx;
}
uint view_word(uint at, uint byte)
{
    if (at == B + 128u) { return ((byte & 4u) != 0u) ? WIDE - 1u : 0u; }
    if (at == B + 160u) { return 0u; }
    if (byte == 4u) { return asuint(TAN); }
    if (byte >= 16u && byte < 52u) { return asuint(rows()[(byte - 16u) / 12u][((byte - 16u) / 4u) % 3u]); }
    const float4 size = float4(WIDE, HIGH, 1.0f / WIDE, 1.0f / HIGH);
    return asuint(size[(byte - 68u) / 4u]);
}
float4 row_of(uint at, uint row)
{
    if (at == A + 5696u) { return asfloat(WIDE / 8u).xxxx; }
    return (row == 3u) ? float4((op == 2u) ? 0.0f : speed * pixel_width(), 0.0f.xxx) : float4(rows()[min(row, 2u)], 0.0f);
}
#define LAMP_HISTORY_TEXEL(at, place) texel(at, int2(place))
#define LAMP_HISTORY_SAMPLE(at, uv) (depth_at(uv) - before)
#define LAMP_HISTORY_WORD(at, byte) view_word(at, byte)
#define LAMP_HISTORY_ROW(at, row) row_of(at, row)
#include "lamp_atlas.hlsli"
#include "lamp_history.hlsli"

float lot(uint x, uint y, uint z)
{
    uint3 v = uint3(x, y, z + 977u * seed) * 1664525u + 1013904223u;
    v.x += v.y * v.z; v.y += v.z * v.x; v.z += v.x * v.y;
    v ^= v >> 16u;
    v.x += v.y * v.z; v.y += v.z * v.x; v.z += v.x * v.y;
    return float(v.x >> 8u) / 16777216.0f;
}
// By our rules, or by the title's: one of the four by a lot, kept if the way from there to here passes near the line to the lamp.
LampHistory take(float2 back, float depth, float2 centre, float3 to_lamp, float ray, bool traced, float drawn)
{
    if (rule != 0u) { return lamp_history_take(back, depth, centre, to_lamp, ray, traced); }
    const float2 part = frac(back);
    const float a = (1.0f - part.x) * (1.0f - part.y), b = a + part.x * (1.0f - part.y), d = b + (1.0f - part.x) * part.y;
    const uint k = (drawn < a) ? 0u : ((drawn < b) ? 1u : ((drawn < d) ? 2u : 3u));
    // (The whole pixel it takes, held to the title's test alone.)
    return lamp_history_take(floor(back) + float2(k & 1u, k >> 1u), depth, centre, to_lamp, ray, traced);
}
[numthreads(8, 8, 1)]
void main(uint2 p : SV_DispatchThreadID)
{
    lamp_history_begin((told & ~0xffu) | max(rule, 1u), uint2(A, B), 0u);
    const float2 centre = float2(p) + 0.5f;
    const float2 uv = centre * float2(1.0f / WIDE, 1.0f / HIGH);
    const float depth = depth_at(uv);
    const uint at = 4u * (p.y * WIDE + p.x);
    if (op == 1u)
    {
        // The ground, dark in this frame, without a ray; the last frame's picture lit all over. The lamp is over the camera's
        // shoulder: what hides a point of the ground from the camera stands between it and the lamp.
        const float3 to_lamp = -normalize(mul(rows(), float3(2.0f * uv.x - 1.0f, 1.0f - 2.0f * uv.y, 1.0f)));
        const float2 back = centre + float2(speed * 8.0f / depth + own, 0.0f) - 0.5f;
        const LampHistory got = take(back, depth, centre, to_lamp, 0.0f, false, lot(p.x, p.y, 5u));
        state.Store(8u * WIDE * HIGH + at, (got.missing & 0x80000000u) | uint(255.0f * got.visibility + 0.5f));
        return;
    }
    if (op == 2u)
    {
        // It faces the camera, was lit all over and gets no ray in this frame. Its vector says where each point of it was in the
        // picture; `speed` is the sign the title's mark gives the depth. The lamp is up to the left, behind the camera.
        const float2 middle = 0.5f * float2(WIDE, HIGH);
        const float2 back = middle + (centre - middle) * depth / (depth + own) - 0.5f;
        const LampHistory got = take(back, speed * depth, centre, normalize(float3(-0.5f, 0.5f, -0.7f)), 0.0f, false, lot(p.x, p.y, 7u));
        state.Store(8u * WIDE * HIGH + at, (got.missing & 0x80000000u) | uint(255.0f * got.visibility + 0.5f));
        return;
    }
    // One ray in a block of 4 by 2, at another pixel each frame.
    const uint2 block = p / uint2(4u, 2u);
    const uint here = (p.x & 3u) + 4u * (p.y & 1u);
    const uint there = uint(8.0f * frac(lot(block.x, block.y, 1u) + 0.618034f * frame)) & 7u;
    const float2 struck = float2(block * uint2(4u, 2u) + uint2(there & 3u, there >> 2u));
    const float edge = EDGE_AT - LEAN_BY * struck.y + speed * float(frames - 1u - frame);
    const float lit = saturate(0.5f - (struck.x - edge) / SOFT_BY);
    const float ray = (lot(block.x, block.y, 100u + frame) < lit) ? 1.0f : 0.0f;
    const float2 back = centre + float2(speed, 0.0f) - 0.5f;
    const float3 to_lamp = normalize(float3(0.4f, 0.6f, -0.7f));
    const LampHistory got = take(back, depth, centre, to_lamp, ray, here == there, frac(lot(p.x, p.y, 3u) + 0.618034f * frame));
    state.Store(4u * (((frame + 1u) & 1u) * HIGH * WIDE) + at, lamp_atlas_byte(got.visibility, uint(got.frames)));
}
"#;

struct Picture {
    card: Card,
    root: ID3D12RootSignature,
    pso: ID3D12PipelineState,
    state: (ID3D12Resource, *mut u8, u64),
    /// The counters' buffer, all of it, of a dev build's program.
    counts: Option<(ID3D12Resource, *mut u8, u64)>,
}

impl Picture {
    fn new() -> Picture {
        Picture::of(false)
    }

    /// With the program as a dev build has it (`dev`): told by bit 8 of the rule it counts.
    fn of(dev: bool) -> Picture {
        let card = Card::new();
        let device = card.device.clone();
        let written = |register: u32, space: u32| D3D12_ROOT_PARAMETER1 {
            ParameterType: D3D12_ROOT_PARAMETER_TYPE_UAV,
            Anonymous: D3D12_ROOT_PARAMETER1_0 {
                Descriptor: D3D12_ROOT_DESCRIPTOR1 { ShaderRegister: register, RegisterSpace: space, Flags: D3D12_ROOT_DESCRIPTOR_FLAG_DATA_VOLATILE },
            },
            ShaderVisibility: D3D12_SHADER_VISIBILITY_ALL,
        };
        let params = [
            D3D12_ROOT_PARAMETER1 {
                ParameterType: D3D12_ROOT_PARAMETER_TYPE_32BIT_CONSTANTS,
                Anonymous: D3D12_ROOT_PARAMETER1_0 { Constants: D3D12_ROOT_CONSTANTS { ShaderRegister: 0, RegisterSpace: 0, Num32BitValues: 8 } },
                ShaderVisibility: D3D12_SHADER_VISIBILITY_ALL,
            },
            written(0, 0),
            written(u32::from(SLOT_RT_COUNTS), 1),
        ];
        let (root, _) = crate::pipeline::host::root_signature(&device, &params[..if dev { 3 } else { 2 }], &[], true).expect("a root signature");
        let code = code(dev);
        let desc = D3D12_COMPUTE_PIPELINE_STATE_DESC {
            // SAFETY: a borrowed pointer the description never releases.
            pRootSignature: unsafe { std::mem::transmute_copy(&root) },
            CS: D3D12_SHADER_BYTECODE { pShaderBytecode: code.as_ptr().cast(), BytecodeLength: code.len() },
            ..Default::default()
        };
        // SAFETY: a live description.
        let pso: ID3D12PipelineState = unsafe { device.CreateComputePipelineState(&desc) }.expect("a pipeline");
        let state = card.shared(12 * (WIDE * HIGH) as u64);
        let counts = dev.then(|| card.shared(u64::from(STATE_BYTES)));
        Picture { card, root, pso, state, counts }
    }

    fn run(&mut self, words: [u32; 8]) {
        // SAFETY: an open list; the buffer and the pipeline live until it ran.
        unsafe {
            let l = &self.card.list;
            l.SetComputeRootSignature(&self.root);
            l.SetPipelineState(&self.pso);
            l.SetComputeRoot32BitConstants(0, 8, words.as_ptr().cast(), 0);
            l.SetComputeRootUnorderedAccessView(1, self.state.2);
            if let Some(counts) = &self.counts {
                l.SetComputeRootUnorderedAccessView(2, counts.2);
            }
            l.Dispatch(WIDE as u32 / 8, HIGH as u32 / 8, 1);
        }
        self.card.run();
    }

    /// How far the shadow's edge steps from row to row after [`FRAMES`] at `speed` pixels a frame, in pixels.
    fn steps(&mut self, rule: u32, speed: f32) -> f32 {
        let seeds = 3;
        (0..seeds)
            .map(|seed| {
                for k in 0..2 * WIDE * HIGH {
                    // SAFETY: inside the buffer. (3: nothing seen yet.)
                    unsafe { self.state.1.cast::<u32>().add(k).write_volatile(3) };
                }
                for frame in 0..FRAMES {
                    self.run([0, rule, frame, seed, speed.to_bits(), 0, 0, FRAMES]);
                }
                let last = (FRAMES as usize & 1) * WIDE * HIGH;
                // By how many pixels each row is more lit than the lamp has it, where every pixel has been in the picture all along.
                let off: Vec<f32> = (0..HIGH)
                    .map(|y| {
                        (0..WIDE - (speed * FRAMES as f32).ceil() as usize)
                            .map(|x| {
                                let lit = (0.5 - (x as f32 - (EDGE - LEAN * y as f32)) / SOFT).clamp(0.0, 1.0);
                                (word(self.state.1, last + y * WIDE + x) >> 2) as f32 / 63.0 - lit
                            })
                            .sum()
                    })
                    .collect();
                let rows = 6..HIGH - 6;
                let around = |y: usize| {
                    let mut near = off[y.saturating_sub(10).max(6)..(y + 11).min(HIGH - 6)].to_vec();
                    near.sort_by(f32::total_cmp);
                    near[near.len() / 2]
                };
                rows.clone().map(|y| (off[y] - around(y)).abs()).sum::<f32>() / rows.len() as f32
            })
            .sum::<f32>()
            / seeds as f32
    }

    /// The ground's pixels that kept the last frame's light and those that found nothing, of all that were in the picture.
    fn ground(&mut self, rule: u32, own: f32, before: f32) -> (usize, usize, usize) {
        self.got([1, rule, 0, 0, 2.4f32.to_bits(), own.to_bits(), before.to_bits(), FRAMES])
    }

    /// The same of something that has come `by` metres nearer since the last frame; `marked`: the title says it can move by itself.
    fn nearer(&mut self, rule: u32, by: f32, marked: bool) -> (usize, usize, usize) {
        let sign = if marked { -1.0f32 } else { 1.0 };
        self.got([2, rule, 0, 0, sign.to_bits(), by.to_bits(), (-by).to_bits(), FRAMES])
    }

    /// Those pixels of a run after a frame that was lit all over.
    fn got(&mut self, words: [u32; 8]) -> (usize, usize, usize) {
        for k in 0..2 * WIDE * HIGH {
            // SAFETY: inside the buffer. (252: lit, three frames.)
            unsafe { self.state.1.cast::<u32>().add(k).write_volatile(252) };
        }
        self.run(words);
        let (mut kept, mut nothing, mut all) = (0, 0, 0);
        for y in 0..HIGH {
            for x in 0..WIDE - 16 {
                let w = word(self.state.1, 2 * WIDE * HIGH + y * WIDE + x);
                all += 1;
                kept += usize::from(w == 255);
                nothing += usize::from(w == 0x8000_0000);
            }
        }
        (kept, nothing, all)
    }
}

/// A slanted edge of a lamp's shadow, 4 pixels soft, at a ray in eight pixels a frame. By the title's rule its rows step apart as soon as the
/// camera travels: each keeps what a lot of its own took. By ours it is as even as with the camera still.
#[test]
fn a_lamps_slanted_shadow_stays_even_while_the_camera_travels() {
    let mut p = Picture::new();
    let still = [0, 2].map(|rule| p.steps(rule, 0.0));
    let slow = [0, 1, 2].map(|rule| p.steps(rule, 0.4));
    let fast = [0, 1, 2].map(|rule| p.steps(rule, 2.4));
    println!("steps in pixels: still {still:?}; at 0.4 pixels a frame {slow:?}; at 2.4 {fast:?}");
    assert!((still[0] - still[1]).abs() < 0.02, "with the camera still the rules are one: {still:?}");
    for by in [slow, fast] {
        assert!(by[0] > 2.0 * still[0], "the fault, by the title's rule: {by:?}, still {still:?}");
        assert!(by[1] < 0.5 * by[0] && by[2] < 0.5 * by[0], "{by:?}");
        assert!((by[1] - by[2]).abs() < 0.03, "a wall's own points are all on it: {by:?}");
    }
}

/// Ground that comes out from behind something half a metre before it, towards the lamp, which was lit: the title's rule takes that light,
/// and so do the four neighbours; held to the ground's own surface nothing is found, and the pixel is filled from its neighbours' rays.
/// The ground's own light stays, and what moves by itself, whose place in the last frame says nothing of its surface, keeps the title's test.
#[test]
fn ground_from_behind_a_lit_leg_does_not_keep_the_legs_light() {
    let mut p = Picture::new();
    for rule in [0, 1] {
        let (kept, nothing, all) = p.ground(rule, 0.0, 0.5);
        assert_eq!((kept, nothing), (all, 0), "the fault, by rule {rule}");
    }
    let (kept, nothing, all) = p.ground(2, 0.0, 0.5);
    assert_eq!((kept, nothing), (0, all), "the leg's light");
    let (kept, nothing, all) = p.ground(2, 0.0, 0.0);
    assert_eq!((kept, nothing), (all, 0), "the ground's own light");
    let (kept, nothing, all) = p.ground(2, 4.0, 0.5);
    assert_eq!((kept, nothing), (all, 0), "a thing that moves by itself");
    // The ground is no thing the title marks: by the third rule as by the second.
    for (own, before) in [(0.0, 0.5), (0.0, 0.0), (4.0, 0.5)] {
        assert_eq!(p.ground(3, own, before), p.ground(2, own, before), "{own} {before}");
    }
}

/// A person at 8 m who walks up to the camera at 1.4 m/s, 45 frames a second: 3 cm a frame, three pixels' width. Where he is in the picture
/// moves by less than half a pixel, so by the second rule he stands still, his last place lies off his surface, and he forgets what the title
/// has him keep. The third asks for the title's mark. Without the mark (a leaf) nothing changes, and at a hair's breadth a frame nobody forgets.
#[test]
fn a_walker_towards_the_camera_forgets_by_the_second_rule_alone() {
    let mut p = Picture::new();
    for by in [0.031, -0.031] {
        // (Away from the camera the title's one pixel is off the picture along its edges.)
        for rule in if by > 0.0 { &[0, 1, 3][..] } else { &[1, 3] } {
            let (kept, nothing, all) = p.nearer(*rule, by, true);
            assert_eq!((kept, nothing), (all, 0), "{by} m by rule {rule}");
        }
        let (kept, nothing, all) = p.nearer(2, by, true);
        assert_eq!((kept, nothing), (0, all), "the fault: {by} m");
        assert_eq!(p.nearer(3, by, false), p.nearer(2, by, false), "a leaf, {by} m");
        assert_eq!(p.nearer(3, by, false).0, 0, "a leaf, {by} m");
    }
    let (kept, nothing, all) = p.nearer(2, 0.01, true);
    assert_eq!((kept, nothing), (all, 0), "a pixel's width a frame");
}

/// What a dev build counts is what the pixels got, by rule and by the title's mark, where the traces' declarations say; without the word's bit
/// nothing is.
#[test]
fn a_dev_build_s_sums_are_the_pixels() {
    let mut p = Picture::of(true);
    let read = |p: &Picture| -> Vec<u64> {
        let text = std::fs::read_to_string(set().join("002e93a6cc2aa355.compute.inputs")).expect("the file");
        let c = inputs(&in_a_dev_build(&text)).expect("it reads").counts.expect("counts");
        let names = "asked mover_kept mover_refused mover_nothing world_kept world_refused world_nothing far_kept far_refused";
        let data = p.counts.as_ref().expect("a dev build's").1;
        let every = c.blocks().zip(1..).flat_map(|(b, rule)| {
            assert_eq!(b.names, names.split(' ').map(|n| format!("r{rule}_{n}")).collect::<Vec<_>>());
            // SAFETY: inside the buffer, which nothing writes now.
            (0..b.names.len()).map(move |i| unsafe { data.add(b.byte as usize + 8 * i).cast::<u64>().read_volatile() })
        });
        every.collect()
    };
    let all = (WIDE * HIGH) as u64;
    p.nearer(2, 0.031, true);
    assert_eq!(read(&p), [0; 27], "not asked for");
    const COUNTED: u32 = 0x100;
    p.nearer(COUNTED | 1, 0.031, true);
    p.nearer(COUNTED | 2, 0.031, true);
    p.nearer(COUNTED | 2, 0.031, false);
    p.nearer(COUNTED | 3, 0.031, true);
    p.nearer(COUNTED | 3, 0.031, false);
    let mut right = vec![0; 27];
    (right[0], right[1]) = (all, all);
    (right[9], right[11], right[14]) = (2 * all, all, all);
    (right[18], right[19], right[23]) = (2 * all, all, all);
    assert_eq!(read(&p), right);
    p.ground(COUNTED | 4, 0.0, 0.5);
    assert_eq!(read(&p), right, "the switch to look with is not counted");
    // The ground: what stood in the picture in the last frame is refused, what came in from the side finds nothing.
    p.ground(COUNTED | 2, 0.0, 0.5);
    let now = read(&p);
    assert_eq!((now[9], now[13], now[14] + now[15]), (3 * all, 0, 2 * all), "{now:?}");
    assert!(now[14] > all + (WIDE as u64 - 16) * HIGH as u64 - 1 && now[15] > 0, "{now:?}");
    assert_eq!(now[16..18], [0, 0], "nothing of it is 30 m away");
}
