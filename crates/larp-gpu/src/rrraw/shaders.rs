//! CGBJ C3RAW: the compute programs of the raw reflections (`crate::rrraw`), and the layout of the
//! two things they share: the ledger (a buffer of stamps, the trace's camera and counts) and the
//! planes (a texture array of what was taken of the title's textures).
//!
//! The weighting of the opaque rays ([`ENERGY`]), the search for a ray's distance ([`DISTANCE`])
//! and the water's and glass' surfaces ([`WATER_GUIDE`], [`GLASS_GUIDE`]) are larp-more-better's
//! (`rrraw/energy.rs`, `rrraw/distance.rs`, `rrraw/guides/`, GPL-3.0-or-later). What each output
//! is, a word or a colour, and the layers' scales are read from the title's constants as the
//! title's own programs do.

/// The programs, in the order their pipelines are kept in.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(usize)]
pub(super) enum Kind {
    Words,
    Fade,
    Rays,
    WaterSurface,
    Glass,
    Energy,
    Layer,
    Distance,
    WaterGuide,
    GlassGuide,
    Tick,
    Census,
}
pub(super) const KINDS: [(Kind, &str, &str); 12] = [
    (Kind::Words, "layer: raw reflections, the ray words taken", WORDS),
    (Kind::Fade, "layer: raw reflections, the fade taken", FADE),
    (Kind::Rays, "layer: raw reflections, the rays' distances taken", RAYS),
    (Kind::WaterSurface, "layer: raw reflections, the water's surface taken", WATER_SURFACE),
    (Kind::Glass, "layer: raw reflections, the glass layer taken", GLASS),
    (Kind::Energy, "layer: raw reflections, opaque rays weighted", ENERGY),
    (Kind::Layer, "layer: raw reflections, a layer's rays", LAYER),
    (Kind::Distance, "layer: raw reflections, hit distance guide", DISTANCE),
    (Kind::WaterGuide, "layer: raw reflections, water guides", WATER_GUIDE),
    (Kind::GlassGuide, "layer: raw reflections, glass guides", GLASS_GUIDE),
    (Kind::Tick, "layer: raw reflections, the clock", TICK),
    (Kind::Census, "layer: raw reflections, counted", CENSUS),
];

/// The ledger's stamps, by dword: the clock counts the evaluations of Ray Reconstruction; what
/// was taken since the last one has one more than the clock's value in its stamp (0: never).
/// `PENDING`: the ray words taken last are the opaque ones, and their cull is still to come.
pub(super) const STAMPS: [&str; 14] = [
    "CLOCK",
    "STAMP_RAYS",
    "STAMP_TRACE",
    "STAMP_WATER",
    "STAMP_WATER_RAYS",
    "STAMP_GLASS",
    "WATER_BIAS",
    "SCALE_IN",
    "SCALE_OUT",
    "STRENGTH_NEAR",
    "STRENGTH_LATER",
    "EXPOSURE",
    "PENDING",
    "STAMP_FADE",
];
/// The dword of a stamp.
pub(super) const STAMP_TRACE: u32 = 2;
pub(super) const STAMP_WATER_RAYS: u32 = 4;
pub(super) const SCALES: usize = 7;
/// From [`SCALES`] on: the title's two scales, the strengths of its spatial and its temporal filter against
/// bright rays, and the exposure these go by.
pub(super) const TOLD: usize = 5;

/// The ledger's counts, from dword [`COUNTS_AT`]: only ever added to.
pub(super) const COUNTS: [&str; 43] = [
    "N_EVALUATED",
    // The passes at the title's dispatches: run, with no fresh ray words, with no output.
    "N_ENERGY",
    "N_ENERGY_STALE",
    "N_WATER",
    "N_ALPHA",
    "N_NO_OUTPUT",
    // What was taken: at the culls of the opaque rays, not at other culls; at the traces and the
    // water's programs.
    "N_CULL",
    "N_CULL_OTHER",
    "N_TRACE_TAKEN",
    "N_WATER_TAKEN",
    // The trace at an evaluation: matched, or why not, in `trace_fault`'s order.
    "N_TRACE",
    "N_TRACE_STALE",
    "N_TRACE_NO_CAMERA",
    "N_TRACE_TURNED",
    "N_TRACE_JITTER",
    // The surfaces at an evaluation.
    "N_WATER_GUIDE",
    "N_WATER_STALE",
    "N_WATER_NO_RAYS",
    "N_GLASS_GUIDE",
    "N_GLASS_STALE",
    // The census, in pixels of the evaluations looked at.
    "N_CENSUS",
    "P_ALL",
    "P_GRID",
    "P_RAY",
    "P_FILLED",
    "P_NO_RAY",
    "P_TRACED",
    "P_TRACED_FAR",
    "P_TRACED_NEAR",
    "P_WATER",
    "P_WATER_RAY",
    "P_GLASS",
    "P_GLASS_RAY",
    "P_HIT_NONE",
    "P_HIT_FAR",
    "P_HIT_NEAR",
    // The light of the opaque rays, of a pixel in 64: as they came and as weighted, in [`LIGHT`]ths of white.
    "L_PIXELS",
    "L_IN",
    "L_OUT",
    // What the title's fade leaves of that, and the pixels it dims.
    "L_KEPT",
    "L_FADING",
    // The fades taken, and the weightings with none.
    "N_FADE",
    "N_FADE_NONE",
];
const _: () = assert!(STAMPS.len() <= COUNTS_AT && (COUNTS_AT + COUNTS.len()) * 4 <= TRACE_AT);
pub(super) const LIGHT: u32 = 64;
pub(super) const COUNTS_AT: usize = 16;
/// The trace's view constants, 480 bytes as the title has them, from this byte.
pub(super) const TRACE_AT: usize = 256;
pub(super) const TRACE_BYTES: usize = 480;
pub(super) const LEDGER_BYTES: u64 = 1024;

/// The planes.
pub(super) const PLANES: [&str; 9] = [
    "PLANE_RAYS",
    "PLANE_TRACE",
    "PLANE_WATER",
    "PLANE_WATER_DEPTH",
    "PLANE_WATER_RAYS",
    "PLANE_GLASS",
    "PLANE_GLASS_DEPTH",
    "PLANE_GLASS_RAYS",
    "PLANE_FADE",
];
pub(super) const PLANE_TRACE: u32 = 1;
pub(super) const PLANE_WATER_RAYS: u32 = 4;

/// Of [`Set`]'s `flags`.
pub(super) const FLAG_FULL: u32 = 1;
pub(super) const FLAG_PACKED: u32 = 2;
pub(super) const FLAG_PLAIN: u32 = 4;
pub(super) const FLAG_WATER: u32 = 8;
pub(super) const FLAG_OWNERS: u32 = 16;
pub(super) const FLAG_CAMERA: u32 = 32;
pub(super) const FLAG_GUIDE_ALBEDO: u32 = 64;
pub(super) const FLAG_CULL: u32 = 128;
/// [`RAYS`]: the plane from bit 8, the stamp's dword from bit 16.
pub(super) const PLANE_SHIFT: u32 = 8;
pub(super) const STAMP_SHIFT: u32 = 16;
/// Of `gate`: the title's dispatch read its groups from a record, and how many records from a count.
pub(super) const GATE_RECORD: u32 = 1;
pub(super) const GATE_COUNT: u32 = 2;

/// The root constants, as the prelude's `Set` has them.
#[repr(C)]
#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub(super) struct Set {
    pub(super) gate: u32,
    pub(super) render: [u32; 2],
    pub(super) flags: u32,
    pub(super) grid: [u32; 2],
    pub(super) spare: [u32; 2],
    pub(super) right: [f32; 3],
    pub(super) scale_x: f32,
    pub(super) up: [f32; 3],
    pub(super) scale_y: f32,
    pub(super) back: [f32; 3],
    pub(super) spare_too: f32,
    pub(super) jitter: [f32; 2],
    pub(super) last: [u32; 2],
}
pub(super) const SET_WORDS: usize = 24;
const _: () = assert!(size_of::<Set>() == SET_WORDS * 4);

pub(super) const SRVS: usize = 4;
pub(super) const UAVS: usize = 5;
/// The planes' place among the unordered access views.
pub(super) const PLANES_UAV: usize = 4;

/// A program's whole source: the names above, what all share, and its own.
pub(super) fn source(own: &str) -> String {
    use std::fmt::Write;
    let mut s = String::with_capacity(own.len() + 8192);
    let _ = writeln!(
        s,
        "#define RS \"RootConstants(num32BitConstants={SET_WORDS}, b0), CBV(b1), CBV(b2), SRV(t0, space=1), \
         SRV(t1, space=1), UAV(u0, space=1), DescriptorTable(SRV(t0, numDescriptors={SRVS}, \
         flags=DESCRIPTORS_VOLATILE | DATA_VOLATILE), UAV(u0, numDescriptors={UAVS}, flags=DESCRIPTORS_VOLATILE))\""
    );
    for (i, name) in STAMPS.iter().enumerate() {
        let _ = writeln!(s, "#define {name} {}u", 4 * i);
    }
    for (i, name) in COUNTS.iter().enumerate() {
        let _ = writeln!(s, "#define {name} {}u", 4 * (COUNTS_AT + i));
    }
    for (i, name) in PLANES.iter().enumerate() {
        let _ = writeln!(s, "#define {name} {i}u");
    }
    for (name, value) in [
        ("TRACE_AT", TRACE_AT as u32),
        ("TRACE_VECTORS", (TRACE_BYTES / 16) as u32),
        ("FLAG_FULL", FLAG_FULL),
        ("FLAG_PACKED", FLAG_PACKED),
        ("FLAG_PLAIN", FLAG_PLAIN),
        ("FLAG_WATER", FLAG_WATER),
        ("FLAG_OWNERS", FLAG_OWNERS),
        ("FLAG_CAMERA", FLAG_CAMERA),
        ("FLAG_GUIDE_ALBEDO", FLAG_GUIDE_ALBEDO),
        ("FLAG_CULL", FLAG_CULL),
        ("PLANE_SHIFT", PLANE_SHIFT),
        ("STAMP_SHIFT", STAMP_SHIFT),
        ("GATE_RECORD", GATE_RECORD),
        ("GATE_COUNT", GATE_COUNT),
        ("LIGHT", LIGHT),
    ] {
        let _ = writeln!(s, "#define {name} {value}u");
    }
    s.push_str(PRELUDE);
    s.push_str(own);
    s
}

const PRELUDE: &str = r#"
cbuffer Set : register(b0) {
    uint gate;
    uint width;
    uint height;
    uint flags;
    uint2 grid;
    uint2 spare;
    float3 right;
    float scale_x;
    float3 up;
    float scale_y;
    float3 back;
    float spare_too;
    float2 jitter;
    uint2 last;
};
cbuffer TitleA : register(b1) { uint4 title_a[30]; };
cbuffer TitleB : register(b2) { uint4 title_b[43]; };
ByteAddressBuffer title_record : register(t0, space1);
ByteAddressBuffer title_count : register(t1, space1);
RWByteAddressBuffer ledger : register(u0, space1);
RWTexture2DArray<uint> planes : register(u4);

#define finite(x) ((asuint(x) & 0x7f800000u) != 0x7f800000u)

// The title's own dispatch, made from memory, had no groups: this pass is not to run either.
bool shut() {
    bool closed = false;
    if ((gate & GATE_RECORD) != 0u) closed = any(title_record.Load3(0u) == 0u);
    if ((gate & GATE_COUNT) != 0u) closed = closed || title_count.Load(0u) == 0u;
    return closed;
}

void add(uint at, uint n) {
    uint was;
    ledger.InterlockedAdd(at, n, was);
}

void stamp(uint at) {
    ledger.Store(at, ledger.Load(CLOCK) + 1u);
}

bool fresh(uint at) {
    return ledger.Load(at) == ledger.Load(CLOCK) + 1u;
}

// How far a ray went (as the title's half float) with what is asked of its word: there is one
// (1), its top bit (2: the ray's own), bit 29 (4: filled in from others), and which pixel of the
// quad it stands for (8, 16).
uint pack_ray(float distance, uint word) {
    uint kept = word == 0xffffffffu
        ? 0u
        : (1u | ((word >> 30u) & 2u) | ((word >> 27u) & 4u) | ((word >> 21u) & 0x18u));
    return (f32tof16(distance) & 0xffffu) | (kept << 16u);
}

float ray_distance(uint ray) {
    return f16tof32(ray & 0xffffu);
}

bool ray_there(uint ray) { return (ray & 0x10000u) != 0u; }
bool ray_filled(uint ray) { return (ray & 0x40000u) != 0u; }
bool ray_traced(uint ray) { return (ray & 0x70000u) == 0x30000u; }

uint pack_title_rgb9e5(float3 color) {
    color = float3(color.r > 0.0 ? min(color.r, 65408.0) : 0.0,
                   color.g > 0.0 ? min(color.g, 65408.0) : 0.0,
                   color.b > 0.0 ? min(color.b, 65408.0) : 0.0);
    float peak = max(asfloat(0x37800000u), max(color.r, max(color.g, color.b)));
    uint bias_bits = (asuint(peak) + 0x07804000u) & 0x7f800000u;
    precise float3 mantissa = color + asfloat(bias_bits);
    uint3 m = asuint(mantissa) & 511u;
    uint exponent = (bias_bits << 4u) + 0x10000000u;
    return m.r | (m.g << 9u) | (m.b << 18u) | exponent;
}

// Whether the title's resolves write packed words (the frame's constants, byte 0x2a0), or a
// colour into their other output.
bool packed_output() {
    return title_b[42].x != 0u;
}

float3 env_brdf(float3 f0, float alpha, float ndotv) {
    ndotv = abs(ndotv);
    float4 x = float4(1.0, ndotv, ndotv * ndotv, ndotv * ndotv * ndotv);
    float4 y = float4(1.0, alpha, alpha * alpha, alpha * alpha * alpha);
    float2x2 m1 = float2x2(0.99044, -1.28514, 1.29678, -0.755907);
    float3x3 m2 = float3x3(1.0, 2.92338, 59.4188, 20.3225, -27.0302, 222.592, 121.563, 626.13, 316.627);
    float2x2 m3 = float2x2(0.0365463, 3.32707, 9.0632, -9.04756);
    float3x3 m4 = float3x3(1.0, 3.59685, -1.36772, 9.04401, -16.3174, 9.22949, 5.56589, 19.7886, -20.2123);
    float bias = dot(mul(m1, x.xy), y.xy) * rcp(dot(mul(m2, x.xyw), y.xyw));
    float scale = dot(mul(m3, x.xy), y.xy) * rcp(dot(mul(m4, x.xzw), y.xyw));
    bias *= saturate(f0.g * 50.0);
    return mad(f0, max(0.0, scale), max(0.0, bias));
}

float3 unpack_normal(uint word) {
    float2 enc = float2(word & 0xfffu, (word >> 12u) & 0xfffu) / 2047.5 - 1.0;
    float3 n = float3(enc, 1.0 - abs(enc.x) - abs(enc.y));
    float fold = saturate(-n.z);
    n.x -= n.x >= 0.0 ? fold : -fold;
    n.y -= n.y >= 0.0 ? fold : -fold;
    return normalize(n);
}

float guide_distance(float distance) {
    return !finite(distance) ? 0.0 : (distance < 0.0 ? 65504.0 : distance);
}

float3 view_ray(uint2 p) {
    float2 ndc = (float2(p) + 0.5) / float2(width, height) * float2(2.0, -2.0) + float2(-1.0, 1.0);
    return normalize(ndc.x / scale_x * right + ndc.y / scale_y * up - back);
}

static const int2 neighbors[24] = {
    int2(-1, 0), int2(1, 0), int2(0, -1), int2(0, 1),
    int2(-1, -1), int2(1, -1), int2(-1, 1), int2(1, 1),
    int2(-2, 0), int2(2, 0), int2(0, -2), int2(0, 2),
    int2(-2, -1), int2(-2, 1), int2(2, -1), int2(2, 1),
    int2(-1, -2), int2(1, -2), int2(-1, 2), int2(1, 2),
    int2(-2, -2), int2(2, -2), int2(-2, 2), int2(2, 2)
};
"#;

/// The opaque rays' words, at the program that makes them and at the cull that writes them again
/// (`FLAG_CULL`; the same cull runs for the water's, which are not taken).
const WORDS: &str = r#"
RWTexture2D<uint> title_words : register(u0);

[RootSignature(RS)]
[numthreads(8, 8, 1)]
void main(uint3 id : SV_DispatchThreadID) {
    if (shut()) return;
    bool cull = (flags & FLAG_CULL) != 0u;
    bool pending = ledger.Load(PENDING) != 0u;
    if (all(id.xy == 0u)) {
        if (cull) {
            add(pending ? N_CULL : N_CULL_OTHER, 1u);
        } else {
            stamp(STAMP_RAYS);
            ledger.Store(PENDING, 1u);
        }
    }
    if ((pending || !cull) && all(id.xy < grid)) planes[uint3(id.xy, PLANE_RAYS)] = title_words[id.xy];
}
"#;

/// The title's fade of its reflections over a surface's roughness, out of the byte above the class
/// numbers `larp_shader`'s `rr_raw` put it in, and the numbers as the title has them again; with
/// `FLAG_FULL` they are the scene's. (A pixel of nothing has the greatest number of 16 bits.)
const FADE: &str = r#"
RWTexture2D<float> numbers : register(u0);

[RootSignature(RS)]
[numthreads(8, 8, 1)]
void main(uint3 id : SV_DispatchThreadID) {
    if (shut()) return;
    bool scene = (flags & FLAG_FULL) != 0u;
    if (scene && all(id.xy == 0u)) {
        stamp(STAMP_FADE);
        add(N_FADE, 1u);
    }
    if (any(id.xy >= grid)) return;
    uint word = uint(numbers[id.xy] * 65535.0 + 0.5);
    uint fade = word == 0xffffu ? 0u : word >> 8u;
    if (fade != 0u) numbers[id.xy] = float(word & 0xffu) / 65535.0;
    if (scene && all(id.xy < uint2(width, height))) planes[uint3(id.xy, PLANE_FADE)] = fade;
}
"#;

/// How far rays went and their words, at a program that reads them; with `FLAG_CAMERA` the view
/// constants the rays were made with.
const RAYS: &str = r#"
Texture2D<float2> distance_in : register(t0);
Texture2D<uint> owner_in : register(t1);

[RootSignature(RS)]
[numthreads(8, 8, 1)]
void main(uint3 id : SV_DispatchThreadID) {
    if (shut()) return;
    if (all(id.xy == 0u)) {
        if ((flags & FLAG_CAMERA) != 0u) {
            for (uint i = 0u; i < TRACE_VECTORS; ++i) ledger.Store4(TRACE_AT + 16u * i, title_a[i]);
            add(N_TRACE_TAKEN, 1u);
        }
        stamp(4u * ((flags >> STAMP_SHIFT) & 0xffu));
    }
    if (all(id.xy < grid)) {
        planes[uint3(id.xy, (flags >> PLANE_SHIFT) & 0xffu)] = pack_ray(distance_in[id.xy].x, owner_in[id.xy]);
    }
}
"#;

/// The water's surface (its normal in three bytes, smoothness in the fourth) and depth, at the
/// program that makes its rays, with the frame's bias of its roughness.
const WATER_SURFACE: &str = r#"
Texture2D<float4> surface_in : register(t0);
Texture2D<float> depth_in : register(t1);

[RootSignature(RS)]
[numthreads(8, 8, 1)]
void main(uint3 id : SV_DispatchThreadID) {
    if (shut()) return;
    if (all(id.xy == 0u)) {
        ledger.Store(WATER_BIAS, title_b[38].y);
        ledger.Store(PENDING, 0u);
        stamp(STAMP_WATER);
        add(N_WATER_TAKEN, 1u);
    }
    if (any(id.xy >= uint2(width, height))) return;
    uint4 b = uint4(round(saturate(surface_in[id.xy]) * 255.0));
    planes[uint3(id.xy, PLANE_WATER)] = b.x | (b.y << 8u) | (b.z << 16u) | (b.w << 24u);
    planes[uint3(id.xy, PLANE_WATER_DEPTH)] = asuint(depth_in[id.xy]);
}
"#;

/// The glass layer (normal and roughness, depth) and its rays, at their resolve.
const GLASS: &str = r#"
Texture2D<uint2> layer_in : register(t0);
Texture2D<float2> distance_in : register(t1);
Texture2D<uint> owner_in : register(t2);

[RootSignature(RS)]
[numthreads(8, 8, 1)]
void main(uint3 id : SV_DispatchThreadID) {
    if (shut()) return;
    if (all(id.xy == 0u)) stamp(STAMP_GLASS);
    if (all(id.xy < uint2(width, height))) {
        uint2 layer = layer_in[id.xy];
        planes[uint3(id.xy, PLANE_GLASS)] = layer.x;
        planes[uint3(id.xy, PLANE_GLASS_DEPTH)] = layer.y;
    }
    if (all(id.xy < grid)) {
        uint owner = (flags & FLAG_OWNERS) != 0u ? owner_in[id.xy] : 0x80000000u;
        planes[uint3(id.xy, PLANE_GLASS_RAYS)] = pack_ray(distance_in[id.xy].x, owner);
    }
}
"#;

/// The opaque rays, each weighted against those around it (a firefly's part is spread, not
/// dropped) and dimmed by the title's fade ([`FADE`]), over what the title's resolve wrote.
const ENERGY: &str = r#"
Texture2D<float4> samples : register(t0);
Texture2D<float4> material : register(t1);
Texture2D<float4> exposure : register(t2);
RWTexture2D<uint> packed_out : register(u0);
RWTexture2D<float4> plain_out : register(u1);

static const float3 LUMA = float3(0.2125, 0.7154, 0.0721);
static const float MAX_ROUGH_DIFF = 0.1;

groupshared float2 tile_yr[1024];
groupshared uint tile_n[1024];
groupshared float w2_tile[576];
groupshared float w1m_tile[256];
groupshared uint tile_has_traced;
groupshared uint tile_runs;
groupshared uint tile_fades;

uint hash_u32(uint x) {
    x ^= x >> 16;
    x *= 0x7feb352du;
    x ^= x >> 15;
    x *= 0x846ca68bu;
    x ^= x >> 16;
    return x;
}

float3 decode_normal(uint p) {
    float2 o = float2(p & 0xfffu, (p >> 12) & 0xfffu) * (2.0 / 4095.0) - 1.0;
    float z = 1.0 - abs(o.x) - abs(o.y);
    float t = saturate(-z);
    o.x += (o.x >= 0.0) ? -t : t;
    o.y += (o.y >= 0.0) ? -t : t;
    return normalize(float3(o.x, o.y, z));
}

uint pack_n10(float3 n) {
    int3 q = int3(round(clamp(n, -1.0, 1.0) * 511.0));
    return (uint(q.x) & 1023u) | ((uint(q.y) & 1023u) << 10) | ((uint(q.z) & 1023u) << 20);
}

int3 unpack_n10(uint p) {
    return int3(int(p << 22) >> 22, int(p << 12) >> 22, int(p << 2) >> 22);
}

static const int NORMAL_DOT_MIN = 235009;

void store_sample(uint2 p, float3 rgb) {
    if (packed_output()) {
        if ((flags & FLAG_PACKED) != 0u) packed_out[p] = pack_title_rgb9e5(rgb);
    } else if ((flags & FLAG_PLAIN) != 0u) {
        plain_out[p] = float4(rgb > 0.0 ? min(rgb, 65408.0) : 0.0, 0.0);
    }
}

[RootSignature(RS)]
[numthreads(16, 16, 1)]
void main(uint3 gid : SV_GroupID, uint3 gtid : SV_GroupThreadID, uint3 dtid : SV_DispatchThreadID) {
    uint tid = gtid.y * 16u + gtid.x;
    if (tid == 0u) {
        bool runs = !shut();
        bool there = fresh(STAMP_RAYS);
        bool fades = fresh(STAMP_FADE);
        tile_runs = uint(runs && there);
        tile_fades = uint(fades);
        tile_has_traced = 0u;
        if (runs && all(gid.xy == 0u)) {
            add(there ? N_ENERGY : N_ENERGY_STALE, 1u);
            if (there && !fades) add(N_FADE_NONE, 1u);
            if ((flags & (packed_output() ? FLAG_PACKED : FLAG_PLAIN)) == 0u) add(N_NO_OUTPUT, 1u);
            ledger.Store(SCALE_IN, title_a[0].x);
            ledger.Store(SCALE_OUT, title_a[0].y);
            ledger.Store(STRENGTH_NEAR, title_b[25].x);
            ledger.Store(STRENGTH_LATER, title_b[9].x);
            ledger.Store(EXPOSURE, asuint(exposure[uint2(0, 0)].r));
            ledger.Store(PENDING, 0u);
        }
    }
    GroupMemoryBarrierWithGroupSync();
    if (tile_runs == 0u) return;

    int2 dims = int2(width, height);
    int2 base = int2(gid.xy) * 16 - 8;

    float in_scale = asfloat(title_a[0].x);
    float out_scale = asfloat(title_a[0].y);
    float s1_const = asfloat(title_b[25].x);
    float s2_const = asfloat(title_b[9].x);
    float spatial_taps = asfloat(title_b[7].y);

    float exp_v = exposure[uint2(0, 0)].r;
    bool valid_params = finite(exp_v) && exp_v > 0.0
        && finite(in_scale) && in_scale > 0.0
        && finite(out_scale) && out_scale > 0.0
        && finite(s1_const) && s1_const >= 0.0
        && finite(s2_const) && s2_const > 0.0;
    float mul_all = in_scale * out_scale;
    float s1_all = s1_const * in_scale * exp_v;
    float s2_all = s2_const * in_scale * exp_v;
    valid_params = valid_params && finite(mul_all) && finite(s1_all) && finite(s2_all);
    float s1 = valid_params ? max(s1_all, 0.0) : 0.0;
    float s2 = valid_params ? max(s2_all, 0.0) : 0.0;
    float out_mul = valid_params ? mul_all : 1.0;
    uint group_size = (finite(spatial_taps) && spatial_taps >= 1.0)
        ? (1u + min(uint(round(min(spatial_taps, 24.0))), 24u))
        : 3u;

    uint own_word = 0xffffffffu;
    bool own_inside = all(dtid.xy < uint2(width, height));
    float3 own_rgb = own_inside ? samples[dtid.xy].rgb : 0.0;
    float shown = own_inside && tile_fades != 0u ? 1.0 - planes[uint3(dtid.xy, PLANE_FADE)] / 255.0 : 1.0;
    out_mul *= shown;
    bool full = (flags & FLAG_FULL) != 0u;
    [unroll]
    for (uint oy = 0; oy < 32; oy += 16) {
        [unroll]
        for (uint ox = 0; ox < 32; ox += 16) {
            uint lx = (gtid.x + 8u + ox) & 31u;
            uint ly = (gtid.y + 8u + oy) & 31u;
            int2 coord = base + int2(lx, ly);
            bool inside = coord.x >= 0 && coord.y >= 0 && coord.x < dims.x && coord.y < dims.y;
            float2 yr = float2(0.0, -1.0);
            uint npack = 0u;
            if (inside) {
                uint word = planes[uint3(full ? uint2(coord) : (uint2(coord) >> 1), PLANE_RAYS)];
                if (ox == 0u && oy == 0u) {
                    own_word = word;
                }
                if (word != 0xffffffffu && (word & 0x20000000u) == 0u) {
                    float4 mat = material[uint2(coord)];
                    if (finite(mat.a) && mat.a >= 0.0 && mat.a <= 1.0) {
                        bool own = ox == 0u && oy == 0u;
                        float3 c = own ? own_rgb : samples[uint2(coord)].rgb;
                        c = finite(c) ? max(c, 0.0) : 0.0;
                        if (own) {
                            InterlockedOr(tile_has_traced, 1u);
                        }
                        uint3 b = uint3(saturate(mat.rgb) * 255.0 + 0.5);
                        yr = float2(dot(c, LUMA), mat.a);
                        npack = pack_n10(decode_normal(b.r | (b.g << 8) | (b.b << 16)));
                    }
                }
            }
            tile_yr[ly * 32u + lx] = yr;
            tile_n[ly * 32u + lx] = npack;
        }
    }
    GroupMemoryBarrierWithGroupSync();

    bool filled = own_word != 0xffffffffu && (own_word & 0x20000000u) != 0u;
    bool valid_roughness = tile_yr[(gtid.y + 8u) * 32u + gtid.x + 8u].y >= 0.0;
    if (tile_has_traced == 0u || !valid_params) {
        if (own_inside) {
            store_sample(dtid.xy, filled ? 0.0 : own_rgb * out_mul);
        }
        return;
    }

    for (uint idx = tid; idx < 576u; idx += 256u) {
        uint wy = idx / 24u;
        uint wx = idx - wy * 24u;
        uint lx = wx + 4u;
        uint ly = wy + 4u;
        float2 yr0 = tile_yr[ly * 32u + lx];
        if (yr0.y < 0.0) {
            w2_tile[wy * 24u + wx] = -1.0;
            continue;
        }
        float y0 = yr0.x;
        float r0 = yr0.y;
        int3 n0 = unpack_n10(tile_n[ly * 32u + lx]);
        float w1_0 = 1.0 / (1.0 + s1 * y0);
        float sum_wy = w1_0 * y0;
        float sum_w1 = w1_0;
        uint cnt = 1u;

        int2 gpos = base + int2(lx, ly);
        uint h0 = hash_u32(uint(gpos.x) * 1973u ^ uint(gpos.y) * 9277u ^ 17u);
        uint start = h0 % 81u;
        uint stride = 11u + 3u * ((h0 >> 8) & 15u);

        for (uint step = 0u; step < 81u && cnt < group_size; ++step) {
            uint k = (start + step * stride) % 81u;
            if (k == 40u)
                continue;
            int dy = int(k / 9u) - 4;
            int dx = int(k % 9u) - 4;
            uint nx = uint(int(lx) + dx);
            uint ny = uint(int(ly) + dy);
            float2 yrn = tile_yr[ny * 32u + nx];
            if (yrn.y < 0.0 || abs(yrn.y - r0) > MAX_ROUGH_DIFF)
                continue;
            if (dot(unpack_n10(tile_n[ny * 32u + nx]), n0) < NORMAL_DOT_MIN)
                continue;
            float w1n = 1.0 / (1.0 + s1 * yrn.x);
            sum_wy += w1n * yrn.x;
            sum_w1 += w1n;
            cnt += 1u;
        }
        float a = sum_wy / sum_w1;
        w2_tile[wy * 24u + wx] = 1.0 / (1.0 + s2 * a);
        if (wx >= 4u && wx < 20u && wy >= 4u && wy < 20u) {
            w1m_tile[(wy - 4u) * 16u + (wx - 4u)] = sum_w1 / float(cnt);
        }
    }
    GroupMemoryBarrierWithGroupSync();

    if (!own_inside)
        return;
    uint lx = gtid.x + 8u;
    uint ly = gtid.y + 8u;
    uint wx = gtid.x + 4u;
    uint wy = gtid.y + 4u;
    float2 yr0 = tile_yr[ly * 32u + lx];
    if (!valid_roughness) {
        store_sample(dtid.xy, filled ? 0.0 : own_rgb * out_mul);
        return;
    }

    float y0 = yr0.x;
    float r0 = yr0.y;
    int3 n0 = unpack_n10(tile_n[ly * 32u + lx]);
    float sum_w2 = 0.0;
    float cnt_w2 = 0.0;
    for (int dy = -4; dy <= 4; ++dy) {
        for (int dx = -4; dx <= 4; ++dx) {
            float w2n = w2_tile[(uint(int(wy) + dy)) * 24u + (uint(int(wx) + dx))];
            if (w2n <= 0.0)
                continue;
            uint nx = uint(int(lx) + dx);
            uint ny = uint(int(ly) + dy);
            if (abs(tile_yr[ny * 32u + nx].y - r0) > MAX_ROUGH_DIFF)
                continue;
            if (dot(unpack_n10(tile_n[ny * 32u + nx]), n0) < NORMAL_DOT_MIN)
                continue;
            sum_w2 += w2n;
            cnt_w2 += 1.0;
        }
    }
    float w1_0 = 1.0 / (1.0 + s1 * y0);
    float w1_m = w1m_tile[gtid.y * 16u + gtid.x];
    float w2_0 = w2_tile[wy * 24u + wx];
    float w2_m = cnt_w2 > 0.0 ? (sum_w2 / cnt_w2) : w2_0;
    float weight = (w1_0 / w1_m) * (w2_0 / w2_m);
    float3 own = finite(own_rgb) ? max(own_rgb, 0.0) : 0.0;
    if (all((dtid.xy & 7u) == 0u)) {
        float light = dot(own, LUMA) * in_scale * exp_v;
        add(L_PIXELS, 1u);
        add(L_FADING, uint(shown < 1.0));
        add(L_IN, uint(min(light, 1024.0) * LIGHT + 0.5));
        add(L_OUT, uint(min(light * weight, 1024.0) * LIGHT + 0.5));
        add(L_KEPT, uint(min(light * weight * shown, 1024.0) * LIGHT + 0.5));
    }
    store_sample(dtid.xy, own * weight * out_mul);
}
"#;

/// The water's or the glass' rays as they are, over what the title's resolve wrote.
const LAYER: &str = r#"
Texture2D<float4> samples : register(t0);
Texture2D<uint> owners : register(t1);
RWTexture2D<uint> packed_out : register(u0);
RWTexture2D<float4> plain_out : register(u1);

[RootSignature(RS)]
[numthreads(8, 8, 1)]
void main(uint3 id : SV_DispatchThreadID) {
    if (shut()) return;
    bool words = packed_output();
    if (all(id.xy == 0u)) {
        add((flags & FLAG_WATER) != 0u ? N_WATER : N_ALPHA, 1u);
        if ((flags & (words ? FLAG_PACKED : FLAG_PLAIN)) == 0u) add(N_NO_OUTPUT, 1u);
    }
    if (any(id.xy >= uint2(width, height))) return;
    if (owners[id.xy] == 0xffffffffu) return;

    float3 color = samples[id.xy].rgb;
    if (!all(color > -65000.0 && color < 48.0)) color = 0.0;
    float scale = asfloat(title_a[0].x) * asfloat(title_a[0].y);
    color *= finite(scale) && scale > 0.0 ? scale : 1.0;
    if (words) {
        if ((flags & FLAG_PACKED) != 0u) packed_out[id.xy] = pack_title_rgb9e5(color);
    } else if ((flags & FLAG_PLAIN) != 0u) {
        plain_out[id.xy] = float4(max(color, 0.0), 0.0);
    }
}
"#;

/// The opaque rays' distances as a guide: a pixel's own ray, or that of the nearest pixel of its
/// surface (at the edge of what the title's fade leaves without rays). Nothing (0) where the trace
/// taken is not this evaluation's: another frame's, camera's or jitter's.
const DISTANCE: &str = r#"
Texture2D<float4> normals_in : register(t0);
Texture2D<float> depth_in : register(t1);
RWTexture2D<float> hit_out : register(u0);

groupshared uint tile_need_halo;
groupshared uint tile_valid;
groupshared float sm_hit[144];
groupshared float sm_z[144];
groupshared float4 sm_n[144];

static const float MAX_ROUGH_DIFF = 0.1;

bool unwritten_normal(float length_squared) {
    return !(finite(length_squared) && length_squared > 0.25);
}

// The trace's view constants: world to view, projection from dword 16, view to world from 32.
float4 trace_vector(uint dword) {
    return asfloat(ledger.Load4(TRACE_AT + 4u * dword));
}

uint trace_fault() {
    float4 projection_z = trace_vector(24u);
    float2 traced = projection_z.xy * float2(width, height) * float2(-0.5, 0.5);
    bool same = all(abs(trace_vector(32u).xyz - right) < 0.015)
        && all(abs(trace_vector(36u).xyz - up) < 0.015)
        && all(abs(trace_vector(40u).xyz - back) < 0.015);
    uint fault = all(abs(traced - jitter) < 0.015) ? N_TRACE : N_TRACE_JITTER;
    fault = same ? fault : N_TRACE_TURNED;
    fault = projection_z.w == -1.0 ? fault : N_TRACE_NO_CAMERA;
    return fresh(STAMP_TRACE) ? fault : N_TRACE_STALE;
}

[RootSignature(RS)]
[numthreads(8, 8, 1)]
void main(uint3 gid : SV_GroupID, uint3 gtid : SV_GroupThreadID, uint3 id : SV_DispatchThreadID) {
    uint flat = gtid.y * 8u + gtid.x;
    if (flat == 0u) {
        tile_need_halo = 0u;
        uint fault = trace_fault();
        tile_valid = uint(fault == N_TRACE);
        if (all(gid.xy == 0u)) add(fault, 1u);
    }
    GroupMemoryBarrierWithGroupSync();

    bool in_bounds = id.x < width && id.y < height;
    if (tile_valid == 0u) {
        if (in_bounds) {
            float3 normal = normals_in[id.xy].xyz;
            hit_out[id.xy] = unwritten_normal(dot(normal, normal)) ? 65504.0 : 0.0;
        }
        return;
    }
    bool is_unwritten = false;
    float3 n = float3(0.0, 0.0, 1.0);
    float rough = 0.0;
    float depth_tol = 0.1;
    float z = 0.0;
    float hit_distance = 0.0;
    float3 trace_right = trace_vector(32u).xyz;
    float3 trace_up = trace_vector(36u).xyz;
    float3 trace_back = trace_vector(40u).xyz;
    float2 trace_scale = float2(trace_vector(16u).x, trace_vector(20u).y);
    float trace_bias = trace_vector(24u).z;
    float depth_scale = trace_vector(28u).z;
    bool full = (flags & FLAG_FULL) != 0u;
    bool need_halo = false;

    if (in_bounds) {
        float4 surface = normals_in[id.xy];
        float3 normal = surface.xyz;
        rough = surface.w;
        float length_squared = dot(normal, normal);
        is_unwritten = unwritten_normal(length_squared);
        if (!is_unwritten) {
            n = normal * rsqrt(length_squared);
            float2 ndc = float2(((float)id.x + 0.5) / width * 2.0 - 1.0, 1.0 - ((float)id.y + 0.5) / height * 2.0);
            float3 ray = normalize(ndc.x / trace_scale.x * trace_right + ndc.y / trace_scale.y * trace_up - trace_back);
            float n_dot_v = saturate(dot(n, -ray));
            depth_tol = 0.01 / max(n_dot_v, 0.1);
            z = depth_scale / (depth_in[id.xy] + trace_bias);
            if (full && finite(z) && z > 0.0) {
                uint traced = planes[uint3(id.xy, PLANE_TRACE)];
                if (ray_traced(traced)) {
                    float distance = ray_distance(traced);
                    if (finite(distance) && distance < 0.0) {
                        hit_distance = 65504.0;
                    } else if (finite(distance) && distance > 0.0 && distance < 65504.0) {
                        hit_distance = distance;
                    } else {
                        need_halo = true;
                    }
                } else {
                    need_halo = true;
                }
            }
        }
    }

    if (need_halo) {
        InterlockedOr(tile_need_halo, 1u);
    }
    GroupMemoryBarrierWithGroupSync();

    if (tile_need_halo != 0u) {
        int2 tile_base = int2(gid.xy) * 8 - 2;
        for (uint idx = flat; idx < 144u; idx += 64u) {
            uint ty = idx / 12u;
            uint tx = idx - ty * 12u;
            int2 at = tile_base + int2(tx, ty);
            float sh = 0.0;
            float sz = 0.0;
            float4 sn = 0.0;
            if (at.x >= 0 && at.y >= 0 && at.x < int(width) && at.y < int(height)) {
                uint po = planes[uint3(at, PLANE_TRACE)];
                if (ray_traced(po)) {
                    float d = ray_distance(po);
                    bool fh = finite(d) && d < 0.0;
                    if (fh || (finite(d) && d > 0.0 && d < 65504.0)) {
                        float oz = depth_scale / (depth_in[at] + trace_bias);
                        float4 on = normals_in[at];
                        float ol = dot(on.xyz, on.xyz);
                        if (finite(oz) && oz > 0.0 && finite(ol) && ol > 0.25) {
                            sh = fh ? 65504.0 : d;
                            sz = oz;
                            sn = float4(on.xyz * rsqrt(ol), on.w);
                        }
                    }
                }
            }
            sm_hit[ty * 12u + tx] = sh;
            sm_z[ty * 12u + tx] = sz;
            sm_n[ty * 12u + tx] = sn;
        }
        GroupMemoryBarrierWithGroupSync();
    }

    if (!in_bounds) {
        return;
    }
    if (is_unwritten) {
        hit_out[id.xy] = 65504.0;
        return;
    }

    if (need_halo) {
        float best = 32.0;
        int2 local = int2(gtid.xy) + int2(2, 2);
        [loop]
        for (uint i = 0u; i < 24u; ++i) {
            if (i == 8u && hit_distance > 0.0) {
                break;
            }
            int2 at = local + neighbors[i];
            float sh = sm_hit[at.y * 12u + at.x];
            if (!(sh > 0.0)) {
                continue;
            }
            float2 delta = float2(neighbors[i]);
            float separation = dot(delta, delta);
            float oz = sm_z[at.y * 12u + at.x];
            if (separation >= best || abs(z - oz) > depth_tol * min(z, oz)) {
                continue;
            }
            float4 on = sm_n[at.y * 12u + at.x];
            if (dot(n, on.xyz) > 0.95 && abs(on.w - rough) <= MAX_ROUGH_DIFF) {
                hit_distance = sh;
                best = separation;
            }
        }
    } else if (!full && finite(z) && z > 0.0) {
        const int2 offsets[9] = {
            int2(0, 0),
            int2(-1, 0), int2(1, 0), int2(0, -1), int2(0, 1),
            int2(-1, -1), int2(-1, 1), int2(1, -1), int2(1, 1)
        };
        float best = 32.0;
        [loop]
        for (uint i = 0u; i < 9u; ++i) {
            int2 sample_pos = int2(id.xy / 2) + offsets[i];
            if (any(sample_pos < 0) || any(sample_pos >= int2(grid))) {
                continue;
            }
            uint traced = planes[uint3(sample_pos, PLANE_TRACE)];
            float distance = ray_distance(traced);
            uint2 owner = uint2(sample_pos * 2) + ((traced >> uint2(19, 20)) & 1u);
            if (!ray_traced(traced) || any(owner >= uint2(width, height))
                    || !finite(distance) || distance == 0.0 || distance >= 65504.0) {
                continue;
            }
            float2 delta = float2(owner) - float2(id.xy);
            float separation = dot(delta, delta);
            float owner_z = depth_scale / (depth_in[owner] + trace_bias);
            if (separation >= best || !finite(owner_z) || owner_z <= 0.0
                    || abs(z - owner_z) > depth_tol * min(z, owner_z)) {
                continue;
            }
            float3 owner_n = normals_in[owner].xyz;
            float owner_length = dot(owner_n, owner_n);
            if (finite(owner_length) && owner_length > 0.25 && dot(n, owner_n) > 0.95 * sqrt(owner_length)) {
                hit_distance = distance < 0.0 ? 65504.0 : distance;
                best = separation;
                if (i == 0u) {
                    break;
                }
            }
        }
    }
    hit_out[id.xy] = hit_distance;
}
"#;

/// Where water stands before the scene the guides describe it: its normal and roughness, how much
/// it reflects, and how far its rays went.
const WATER_GUIDE: &str = r#"
Texture2D<float> depth_in : register(t0);
RWTexture2D<float4> specular_out : register(u0);
RWTexture2D<float4> normals_out : register(u1);
RWTexture2D<float> hit_out : register(u2);

bool water_surface(uint water) {
    return (water & 0xffffffu) != 0u && ((water >> 24u) & 63u) != 0u;
}

bool water_ray(uint ray) {
    return ray_there(ray) && !ray_filled(ray);
}

[RootSignature(RS)]
[numthreads(8, 8, 1)]
void main(uint3 id : SV_DispatchThreadID) {
    bool there = fresh(STAMP_WATER);
    bool rays = fresh(STAMP_WATER_RAYS);
    if (all(id.xy == 0u)) {
        add(there ? N_WATER_GUIDE : N_WATER_STALE, 1u);
        if (there && !rays) add(N_WATER_NO_RAYS, 1u);
    }
    uint2 size = uint2(width, height);
    if (!there || any(id.xy >= size)) return;
    uint water = planes[uint3(id.xy, PLANE_WATER)];
    float water_depth = asfloat(planes[uint3(id.xy, PLANE_WATER_DEPTH)]);
    if (!water_surface(water) || !(water_depth > 0.0) || water_depth < depth_in[id.xy] * 0.999) return;

    float3 n = unpack_normal(water);
    float bias = asfloat(ledger.Load(WATER_BIAS));
    bias = finite(bias) ? bias : 0.0;
    float roughness = saturate(float((water >> 24u) & 63u) / 63.0 + bias);
    float ndotv = saturate(dot(n, -view_ray(id.xy)));

    float distance = 0.0;
    if (rays) {
        int stride = (flags & FLAG_FULL) != 0u ? 1 : 2;
        int2 center = int2(id.xy / stride);
        uint own = planes[uint3(center, PLANE_WATER_RAYS)];
        distance = ray_distance(own);
        if (!water_ray(own) || !finite(distance) || distance == 0.0) {
            distance = 0.0;
            float best = 16.0;
            [loop]
            for (uint i = 0u; i < 24u; ++i) {
                if (i == 8u && distance != 0.0) break;
                int2 tap = center + neighbors[i];
                if (any(tap < 0) || any(tap >= int2(grid))) continue;
                uint ray = planes[uint3(tap, PLANE_WATER_RAYS)];
                if (!water_ray(ray)) continue;
                float d = ray_distance(ray);
                if (!finite(d) || d == 0.0) continue;
                int2 at = int2(id.xy) + neighbors[i] * stride;
                if (any(at < 0) || any(at >= int2(size)) || !water_surface(planes[uint3(at, PLANE_WATER)])) continue;
                float separation = dot(float2(neighbors[i]), float2(neighbors[i]));
                if (separation < best) {
                    distance = d;
                    best = separation;
                }
            }
        }
    }
    specular_out[id.xy] = float4(env_brdf(0.02, roughness * roughness, ndotv), 1.0);
    normals_out[id.xy] = float4(n, roughness);
    hit_out[id.xy] = guide_distance(distance);
}
"#;

/// The same where glass stands before the scene, whose diffuse colour then counts for less.
const GLASS_GUIDE: &str = r#"
Texture2D<float> depth_in : register(t0);
RWTexture2D<float4> specular_out : register(u0);
RWTexture2D<float4> normals_out : register(u1);
RWTexture2D<float> hit_out : register(u2);
RWTexture2D<float4> albedo_out : register(u3);

bool glass_surface(uint2 p) {
    return (planes[uint3(p, PLANE_GLASS)] & 0xffffffu) != 0u
        && asfloat(planes[uint3(p, PLANE_GLASS_DEPTH)]) > 0.0;
}

[RootSignature(RS)]
[numthreads(8, 8, 1)]
void main(uint3 id : SV_DispatchThreadID) {
    bool there = fresh(STAMP_GLASS);
    if (all(id.xy == 0u)) add(there ? N_GLASS_GUIDE : N_GLASS_STALE, 1u);
    uint2 size = uint2(width, height);
    if (!there || any(id.xy >= size)) return;
    uint layer = planes[uint3(id.xy, PLANE_GLASS)];
    float glass_depth = asfloat(planes[uint3(id.xy, PLANE_GLASS_DEPTH)]);
    if (!glass_surface(id.xy) || glass_depth < depth_in[id.xy] * 0.999) return;

    float3 n = unpack_normal(layer);
    float roughness = float((layer >> 24u) & 31u) / 31.0;
    float ndotv = saturate(dot(n, -view_ray(id.xy)));
    int2 center = int2(min(id.xy * grid / size, grid - 1u));
    uint own = planes[uint3(center, PLANE_GLASS_RAYS)];
    float distance = ray_distance(own);
    if (!ray_traced(own) || !finite(distance) || distance == 0.0) {
        distance = 0.0;
        float best = 16.0;
        [loop]
        for (uint i = 0u; i < 24u; ++i) {
            if (i == 8u && distance != 0.0) break;
            int2 tap = center + neighbors[i];
            if (any(tap < 0) || any(tap >= int2(grid))) continue;
            uint ray = planes[uint3(tap, PLANE_GLASS_RAYS)];
            if (!ray_traced(ray)) continue;
            float d = ray_distance(ray);
            if (!finite(d) || d == 0.0) continue;
            int2 at = int2(id.xy) + neighbors[i];
            if (any(at < 0) || any(at >= int2(size)) || !glass_surface(at)) continue;
            float separation = dot(float2(neighbors[i]), float2(neighbors[i]));
            if (separation < best && dot(n, unpack_normal(planes[uint3(at, PLANE_GLASS)])) > 0.95) {
                distance = d;
                best = separation;
            }
        }
    }
    float3 spec = env_brdf(0.04, roughness * roughness, ndotv);
    specular_out[id.xy] = float4(spec, 1.0);
    normals_out[id.xy] = float4(n, roughness);
    hit_out[id.xy] = guide_distance(distance);
    if ((flags & FLAG_GUIDE_ALBEDO) != 0u) {
        float fresnel = saturate(max(spec.r, max(spec.g, spec.b)));
        float keep = saturate(1.0 - saturate(fresnel * 2.5 + 0.35 * (1.0 - roughness)));
        float4 a = albedo_out[id.xy];
        albedo_out[id.xy] = float4(a.rgb * keep, a.a);
    }
}
"#;

/// One evaluation is over: what is taken from here on is the next one's.
const TICK: &str = r#"
[RootSignature(RS)]
[numthreads(1, 1, 1)]
void main() {
    ledger.Store(CLOCK, ledger.Load(CLOCK) + 1u);
    add(N_EVALUATED, 1u);
}
"#;

/// What was taken and what became of it, counted by pixels: a thread a square of 8.
const CENSUS: &str = r#"
Texture2D<float> hit_in : register(t0);

[RootSignature(RS)]
[numthreads(1, 1, 1)]
void main(uint3 id : SV_DispatchThreadID) {
    if (all(id.xy == 0u)) add(N_CENSUS, 1u);
    bool water = fresh(STAMP_WATER);
    bool water_rays = fresh(STAMP_WATER_RAYS);
    bool glass = fresh(STAMP_GLASS);
    bool trace = fresh(STAMP_TRACE);
    bool rays = fresh(STAMP_RAYS);
    uint n[16];
    [unroll]
    for (uint k = 0u; k < 16u; ++k) n[k] = 0u;
    [loop]
    for (uint i = 0u; i < 64u; ++i) {
        uint2 p = id.xy * 8u + uint2(i & 7u, i >> 3u);
        if (all(p < uint2(width, height))) {
            n[0]++;
            if (water) {
                uint w = planes[uint3(p, PLANE_WATER)];
                bool is = (w & 0xffffffu) != 0u && ((w >> 24u) & 63u) != 0u
                    && asfloat(planes[uint3(p, PLANE_WATER_DEPTH)]) > 0.0;
                n[8] += uint(is);
            }
            if (glass) {
                n[10] += uint((planes[uint3(p, PLANE_GLASS)] & 0xffffffu) != 0u
                    && asfloat(planes[uint3(p, PLANE_GLASS_DEPTH)]) > 0.0);
            }
            float hit = hit_in[p];
            n[12] += uint(hit == 0.0);
            n[13] += uint(hit >= 65504.0);
            n[14] += uint(hit > 0.0 && hit < 65504.0);
        }
        if (all(p < grid)) {
            n[1]++;
            if (rays) {
                uint word = planes[uint3(p, PLANE_RAYS)];
                n[2] += uint(word != 0xffffffffu && (word & 0x20000000u) == 0u);
                n[3] += uint(word != 0xffffffffu && (word & 0x20000000u) != 0u);
                n[4] += uint(word == 0xffffffffu);
            }
            if (trace) {
                uint ray = planes[uint3(p, PLANE_TRACE)];
                float d = ray_distance(ray);
                bool own = ray_traced(ray);
                n[5] += uint(own);
                n[6] += uint(own && d < 0.0);
                n[7] += uint(own && d > 0.0 && d < 65504.0);
            }
            if (water_rays) {
                uint ray = planes[uint3(p, PLANE_WATER_RAYS)];
                n[9] += uint(ray_there(ray) && !ray_filled(ray) && ray_distance(ray) != 0.0);
            }
            if (glass) {
                uint ray = planes[uint3(p, PLANE_GLASS_RAYS)];
                n[11] += uint(ray_traced(ray) && ray_distance(ray) != 0.0);
            }
        }
    }
    [unroll]
    for (uint j = 0u; j < 15u; ++j) add(P_ALL + 4u * j, n[j]);
}
"#;
