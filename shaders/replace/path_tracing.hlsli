// C3PT (docs/topics/path-tracing.md "Full"): what the passes of the level `full` share: their constants and buffers, the
// picture's surface, the rays' directions, the title's irradiance cache, the reservoirs and the radiance cache's entries.
// The passes are c397000000000002 to c397000000000007, in the order they run (crates/larp-gpu/src/pt/full.rs):
//
//   2 points   the first pixel of each 2 x 2 block: where it is and how it stands
//   3 rays     its rays, what they strike: colour, sun, a lamp (runs with the title's own descriptor heap, and says so by
//              LARP_PATH_TRACING_RAYS: four of the buffers are others there)
//   4 time     what the strikes send back, one of them kept; the last frame's kept one weighed against it
//   5 space    two neighbours' weighed against it
//   6 write    the full picture from the blocks, into the light's texture
//   7 cache    the radiance cache's entries of this frame taken into their means
//
// From Tequila (GPL-3.0-or-later): `pt_gi_*.hlsl`, `pt_reservoir.hlsli`, `pt_radiance_cache.hlsli`, `pt_irradiance_cache.hlsli`
// and `pt_common.hlsli`, by thefrizzynero and recompdev, who made them after larp-more-better 0.9.0 (GPL-3.0-or-later).
// Ours: where everything is read from, the lamps from the title's own grid, the base colour's classes, the smaller cache.
//
// SPDX-License-Identifier: GPL-3.0-or-later

#ifndef LARP_PATH_TRACING_INCLUDED
#define LARP_PATH_TRACING_INCLUDED

// crates/larp-gpu/src/pt/full.rs `Frame`, word for word.
cbuffer Frame : register(b0)
{
    uint2 size;          // the light's texture
    uint2 blocks;        // of 2 x 2 pixels
    uint  frame;         // counts the passes: which of the sequence's sets
    uint  flags;
    uint2 past_16;       // the bytes each buffer begins past 16: four bits each, in the order of t0 to t15
    uint4 bytes_a;       // of the hit records, the materials' data, the lamps, their cells
    uint4 bytes_b;       // of the instances' rows, the rows behind them, the palettes' rows, the texture matrices
    float3 to_sun;
    float reach;         // metres a ray goes
    float3 sun;          // its light on a surface that faces it, in the title's scene units
    float firefly;       // the most a kept strike may bring, in parts of the pixel's own light
    float other_albedo;  // of a surface whose material's colour is not known
    float cone;          // the ray's half width a metre, for its texture's level
    uint  cells;         // entries of the irradiance cache's table
    uint  sh_bytes;
    uint4 bytes_c;       // of pass 3's own buffers: the near lamps' masks, their records, their colours, the instances' short rows
    uint  past_c;        // and what each begins past 16: four bits each
    uint3 unused;
    // By material bin (crates/larp-gpu/src/pt/classes.rs `layout`), from where a class keeps its base colour. The first word: bits
    // 0 to 2 the word of the material's data that names the palette, 0: none; 3 to 8 the texture matrix: 0 the base colour is not
    // known, 1 no matrix, else 2 more than the word of the second data that numbers it; 9 to 15 the word of the second data that
    // names the first layer's coordinates; 16 to 22 the one that says whether the upper layers' alpha counts; 23 and 24 how many
    // layers there are above the first; 25 to 27 the word that names the texture; 28 the palette's first row always; 30 the
    // ground's map. The others: a further layer each, four words' places in bytes: its texture and (the third) its mask's texture
    // in the material's data, the coordinates of both (the second and the fourth) in the second data.
    uint4 known[1024];
};

static const uint F_PLAIN   = 1u;    // the light is in `plain`, not in `packed`
static const uint F_SUN     = 2u;
static const uint F_HISTORY = 4u;    // the last frame's reservoirs are there
static const uint F_FAR     = 8u;    // the far structure is there
static const uint F_SCENE   = 16u;   // the hit records and the materials' data
static const uint F_LAMPS   = 32u;   // the lamps and their cells
static const uint F_WORLD   = 64u;   // the view's constants with the camera's place
static const uint F_COLOUR  = 128u;  // the parts, each by a switch of its own
static const uint F_TIME    = 256u;
static const uint F_SPACE   = 512u;
static const uint F_CACHE   = 1024u;
static const uint F_NEAR_LAMPS = 2048u; // the lamps about the camera, their cells and colours

// The resolve's own constants: the picture's size, and one over it.
cbuffer Resolve : register(b1)
{
    float4 resolve_0;
    float4 screen;
};

ByteAddressBuffer camera      : register(t0);
ByteAddressBuffer ic_consts   : register(t2);
#ifdef LARP_PATH_TRACING_RAYS
ByteAddressBuffer near_cells  : register(t1);
ByteAddressBuffer near_lamps  : register(t3);
ByteAddressBuffer lamp_colours : register(t4);
ByteAddressBuffer rows_32     : register(t5);
#else
ByteAddressBuffer exposure    : register(t1);
ByteAddressBuffer ic_table    : register(t3);
ByteAddressBuffer ic_sh       : register(t4);
ByteAddressBuffer view_before : register(t5);
#endif
ByteAddressBuffer records     : register(t6);
ByteAddressBuffer materials   : register(t7);
ByteAddressBuffer lamps       : register(t8);
ByteAddressBuffer lamp_cells  : register(t9);
ByteAddressBuffer rows_68     : register(t10);
ByteAddressBuffer rows_48     : register(t11);
ByteAddressBuffer palette_rows : register(t12);
ByteAddressBuffer matrices    : register(t13);
ByteAddressBuffer view_now    : register(t14);
ByteAddressBuffer record_set  : register(t15);

Texture2D<float>  depth_tex   : register(t16);
Texture2D<float4> normal_tex  : register(t17);
Texture2D<uint2>  class_tex   : register(t18);
Texture2D<float>  ic_depth    : register(t19);
Texture2D<float2> motion_tex  : register(t20);
RWTexture2D<uint>   packed    : register(u0);
RWTexture2D<float4> plain     : register(u1);
SamplerState      s_linear    : register(s0);
SamplerState      s_wrap      : register(s1);

RaytracingAccelerationStructure near_scene : register(t0, space1);
RaytracingAccelerationStructure far_scene  : register(t1, space1);
ByteAddressBuffer view_shifts      : register(t253, space1);
RWByteAddressBuffer rt_pool        : register(u0, space1);
RWByteAddressBuffer near_instances : register(u1, space1);
RWByteAddressBuffer far_instances  : register(u2, space1);
RWByteAddressBuffer counts         : register(u3, space1);
RWByteAddressBuffer work           : register(u4, space1);
RWByteAddressBuffer kept_now       : register(u5, space1);
RWByteAddressBuffer kept_before    : register(u6, space1);
RWByteAddressBuffer cache          : register(u7, space1);

// The counts (crates/larp-gpu/src/pt/full.rs `COUNTS`): of one block in 256; from `N_PIXELS` to `N_AFTER` of one pixel in 256.
static const uint N_BLOCKS = 0u;
static const uint N_RAYS = 1u;
static const uint N_NEAR = 2u;        // strikes in the near structure (some hundred metres), however far they are
static const uint N_FAR = 3u;
static const uint N_COLOUR = 4u;      // strikes whose base colour was read
static const uint N_CLASS = 5u;       // of a class not known here
static const uint N_STALE = 6u;       // whose record is of another frame's set
static const uint N_BAD = 7u;         // whose record names something out of its buffer
static const uint N_NO_RECORD = 8u;
static const uint N_SUN = 9u;
static const uint N_LAMPS = 10u;      // strikes a lamp was asked for,
static const uint N_LAMP = 11u;       // and those it lights
static const uint N_CACHED = 12u;     // strikes the title's irradiance cache had light for
static const uint N_OUTSIDE = 13u;
static const uint N_UNLIT = 14u;      // the three make up all strikes; of these `N_GONE` and `N_PAST` below
static const uint N_MEANS = 15u;      // strikes whose light the radiance cache's mean replaced
static const uint N_SKY = 16u;
static const uint N_CLAMPED = 17u;
static const uint N_KEPT = 18u;       // blocks the last frame's strike was weighed for
static const uint N_NEW = 19u;        // blocks with no like one in the last frame
static const uint N_AGE = 20u;        // the kept strikes' count, summed
static const uint N_NEIGHBOURS = 21u; // neighbours weighed
static const uint N_BLOCKED = 22u;    // and those of them whose strike the block does not see
static const uint N_PIXELS = 23u;     // pixels written
static const uint N_STOCK = 24u;      // pixels left as the title has them
static const uint N_BEFORE = 25u;     // the light's sum before and after, as the texture holds it, in 1/256
static const uint N_AFTER = 26u;
static const uint N_GONE = 27u;       // unlit: no probe stands at any corner of the strike's cell
static const uint N_PAST = 28u;       // unlit: a probe there is named past the end of the cache's buffers
static const uint N_DARK = 29u;       // cached, but of a light of nothing
static const uint N_CLOSE = 30u;      // strikes less than CLOSE from where the ray began: on its own surface, or in a corner
static const uint N_WITHIN = 31u;     // strikes less than WITHIN from there: `contact`'s rays go as far
static const uint N_LAMPED = 32u;     // strikes in whose cell of the grid a lamp stands
static const uint N_NEAR_CELL = 33u;  // strikes in whose cell about the camera one does
static const uint N_ASKED = 34u;      // lamps asked how much light they give a strike, of both
static const uint N_LAYERED = 35u;    // of N_COLOUR: strikes on a class of layers, and on the ground's map
static const uint N_GROUND = 36u;
static const uint N_WITHHELD = 37u;   // strikes whose lamp's light was not used: their cell has no mean yet
static const uint N_WORDS = 38u;
// Behind them, by material bin: the strikes of `N_CLASS`.
static const uint BINS = 1024u;
static const float CLOSE = 0.1f;      // metres
static const float WITHIN = 8.0f;

static const float PI = 3.14159265359f;
static const float TWO_PI = 6.28318530718f;
static const uint  RAYS = 2u;

bool has(uint flag) { return (flags & flag) != 0u; }
bool finite(float v) { return (asuint(v) & 0x7F800000u) != 0x7F800000u; }
bool finite(float3 v) { return all((asuint(v) & 0x7F800000u) != 0x7F800000u); }
uint past(uint buffer) { return (past_16[buffer >> 3u] >> (4u * (buffer & 7u))) & 15u; }
uint past_own(uint i) { return (past_c >> (4u * i)) & 15u; }
float luma(float3 c) { return dot(c, float3(0.2126f, 0.7152f, 0.0722f)); }
float most(float3 c) { return max(c.x, max(c.y, c.z)); }

void counted(uint n[N_WORDS])
{
    for (uint i = 0u; i < N_WORDS; ++i)
    {
        if (n[i] != 0u) counts.InterlockedAdd(4u * i, n[i]);
    }
}
bool counts_here(uint2 at) { return all((at & 15u) == (frame & 15u)); }

// ---- The blocks ----

// What `work` holds, by block: 16 bytes of points, 28 of each strike, 4 of the light that is written.
static const uint STRUCK_BYTES = 28u;
uint block_count() { return blocks.x * blocks.y; }
uint block_index(uint2 block) { return block.y * blocks.x + block.x; }
uint point_at(uint i) { return 16u * i; }
uint strike_at(uint i, uint ray) { return 16u * block_count() + STRUCK_BYTES * (RAYS * i + ray); }
uint light_at(uint i) { return (16u + STRUCK_BYTES * RAYS) * block_count() + 4u * i; }

// The pixel of a block that asks: the same in every frame. (A strike is kept for a point. With another pixel's turn each frame
// the nearest block to a point was by turns its own and the next one, so that the kept strikes wandered over the picture, a
// block in four frames, to points that do not see what they stand for: the light drifted and boiled.)
uint2 pixel_of(uint2 block) { return 2u * block; }

// ---- Packing ----

float2 octahedral(float3 n)
{
    n /= abs(n.x) + abs(n.y) + abs(n.z);
    return n.z >= 0.0f ? n.xy : (1.0f - abs(n.yx)) * select(n.xy >= 0.0f, 1.0f, -1.0f);
}

float3 from_octahedral(float2 oct)
{
    float3 n = float3(oct, 1.0f - abs(oct.x) - abs(oct.y));
    float t = saturate(-n.z);
    n.xy += select(n.xy >= 0.0f, -t, t);
    return normalize(n);
}

// (Never 0xFFFFFFFF, which says that a strike is the sky.)
uint packed_normal(float3 n)
{
    uint2 v = uint2(round(saturate(octahedral(n) * 0.5f + 0.5f) * 65534.0f));
    return v.x | (v.y << 16u);
}
float3 unpacked_normal(uint v) { return from_octahedral(float2(v & 0xFFFFu, v >> 16u) * (2.0f / 65534.0f) - 1.0f); }

uint coarse_normal(float3 n)
{
    uint2 v = uint2(round(saturate(octahedral(n) * 0.5f + 0.5f) * 254.0f));
    return v.x | (v.y << 8u);
}
float3 from_coarse(uint v) { return from_octahedral(float2(v & 0xFFu, (v >> 8u) & 0xFFu) * (2.0f / 254.0f) - 1.0f); }

float3 unpacked(uint v)
{
    return float3(v & 511u, (v >> 9u) & 511u, (v >> 18u) & 511u) * exp2(float(v >> 27u) - 24.0f);
}

uint repacked(float3 rgb)
{
    float3 c = clamp(rgb, 0.0f, 65408.0f);
    uint e = (asuint(max(1.52587891e-05f, most(c))) + 125845504u) & 2139095040u;
    float base = asfloat(e);
    return ((e << 4u) + 268435456u) | (asuint(base + c.z) << 18u) | ((asuint(base + c.y) & 511u) << 9u) | (asuint(base + c.x) & 511u);
}

// The scene's light goes higher than the format: kept in 64ths.
uint packed_light(float3 rgb) { return repacked(finite(rgb) ? rgb * (1.0f / 64.0f) : 0.0f); }
float3 unpacked_light(uint v) { return unpacked(v) * 64.0f; }

// ---- The picture's surface, as the title's resolve reads it (34fb51b8a0312e82.compute.hlsl) ----

struct Camera
{
    float2 z;          // of a depth: z.x / (z.y + 1 - depth)
    float3x3 rays;     // by ndc.x, ndc.y, 1
};

Camera the_camera()
{
    float4 a = asfloat(camera.Load4(past(0u) + 8u));
    float4 b = asfloat(camera.Load4(past(0u) + 24u));
    float3 c = asfloat(camera.Load3(past(0u) + 40u));
    Camera cam;
    cam.z = a.xy;
    cam.rays = float3x3(a.z, a.w, b.x, b.y, b.z, b.w, c.x, c.y, c.z);
    return cam;
}

float depth_at(int2 at) { return abs(depth_tex.Load(int3(at, 0))); }
float far_of(Camera cam, float depth) { return cam.z.x / ((cam.z.y + 1.0f) - depth); }

// Relative to the camera, as the structures and the cache are.
float3 place(float3x3 rays, int2 at, float z)
{
    float2 uv = (float2(at) + 0.5f) * screen.zw;
    return mul(rays, float3(2.0f * uv.x - 1.0f, 1.0f - 2.0f * uv.y, 1.0f)) * z;
}

float3 step_along(Camera cam, int2 at, int2 axis, float z, float3 here)
{
    int2 before = at - axis;
    int2 after = at + axis;
    float z_before = all(before >= 0) ? far_of(cam, depth_at(before)) : 1e30f;
    float z_after = all(after < int2(screen.xy)) ? far_of(cam, depth_at(after)) : 1e30f;
    return abs(z_after - z) < abs(z_before - z) ? place(cam.rays, after, z_after) - here : here - place(cam.rays, before, z_before);
}

// The surface's own normal, from the depths beside it: where a ray may start and go. In a crease both sides may be nearer to
// each other than to their own: where it is far from the shaded one, that is taken.
float3 flat_normal(Camera cam, int2 at, float z, float3 here, float3 shaded)
{
    float3 dx = step_along(cam, at, int2(1, 0), z, here);
    float3 dy = step_along(cam, at, int2(0, 1), z, here);
    float3 n = cross(dx / max(length(dx), 1e-12f), dy / max(length(dy), 1e-12f));
    float len = length(n);
    n = len > 1e-4f ? n / len : shaded;
    n = dot(n, here) > 0.0f ? -n : n;
    return dot(n, shaded) < 0.8f ? shaded : n;
}

float3 shaded_normal(float3 rgb)
{
    uint3 bytes = uint3(255.0f * rgb + 0.5f);
    uint bits = bytes.x | (bytes.y << 8u) | (bytes.z << 16u);
    return from_octahedral(float2(bits & 0xFFFu, (bits >> 12u) & 0xFFFu) * (2.0f / 4095.0f) - 1.0f);
}

// A leaf (class 3 in the low three bits of the pixel's word, as the resolve 34fb51b8a0312e82 has it; bit 8 is "inside a room") is
// thinner than what these rays can tell apart: its light stays the title's.
bool is_leaf(uint2 at) { return (class_tex.Load(int3(at, 0)).y & 7u) == 3u; }

struct Point
{
    float z;           // 0: nothing is asked for this block
    float3 here;
    float3 ns;
    float3 ng;
};

Point point_of(uint2 block, float3x3 rays)
{
    Point p = (Point)0;
    if (any(block >= blocks)) return p;
    uint4 w = work.Load4(point_at(block_index(block)));
    p.z = asfloat(w.x);
    if (!(p.z > 0.0f)) return (Point)0;
    p.here = place(rays, int2(pixel_of(block)), p.z);
    p.ns = unpacked_normal(w.y);
    p.ng = unpacked_normal(w.z);
    return p;
}

float3 start_of(Point p) { return p.here * 0.9995f + p.ng * max(0.015f, 0.0018f * p.z); }

// ---- The rays' directions ----

uint hashed(uint p)
{
    uint h = p + 374761393u;
    h = 668265263u * ((h << 17u) | (h >> 15u));
    h = 2246822519u * (h ^ (h >> 15u));
    h = 3266489917u * (h ^ (h >> 13u));
    return h ^ (h >> 16u);
}

float unit(uint bits) { return float(bits >> 8u) * (1.0f / 16777216.0f); }

uint owen(uint reversed, uint seed)
{
    reversed += seed;
    reversed ^= reversed * 0x6C50B47Cu;
    reversed ^= reversed * 0xB82F1E52u;
    reversed ^= reversed * 0xC7AFE638u;
    reversed ^= reversed * 0x8D22F6E6u;
    return reversebits(reversed);
}

uint sobol_second(uint index)
{
    uint bits = 0u;
    for (uint v = 0x80000000u; index != 0u; index >>= 1u, v ^= v >> 1u)
    {
        if ((index & 1u) != 0u) bits ^= v;
    }
    return reversebits(bits);
}

struct Sequence { uint first; uint2 seeds; };

// One Owen-scrambled Sobol sequence to a square of 8 x 8 blocks and 64 frames: each 2 x 2 has an even set in every frame.
Sequence sequence(uint2 at)
{
    Sequence s;
    uint2 square = at >> 3u;
    uint state = hashed(square.x + hashed(square.y + hashed(0x9E3779B9u)));
    s.seeds.x = hashed(state);
    s.seeds.y = hashed(s.seeds.x);
    uint2 in_it = at & 7u;
    in_it = (in_it & 1u) | ((in_it & 2u) << 1u) | ((in_it & 4u) << 2u);
    uint morton = in_it.x | (in_it.y << 1u);
    uint turn = ((frame << 2u) | ((frame & 63u) >> 4u)) & 63u;
    s.first = ((morton ^ turn) | (frame & ~63u)) * RAYS;
    return s;
}

float2 drawn(Sequence s, uint i)
{
    return float2(unit(owen(s.first + i, s.seeds.x)), unit(owen(sobol_second(s.first + i), s.seeds.y)));
}

// Numbers for a choice, one stream to a block, a frame and a use.
uint stream(uint2 block, uint use) { return hashed(block.x + hashed(block.y + hashed(frame + hashed(use)))); }
// The same ones in every frame.
uint still_stream(uint2 block, uint use) { return hashed(block.x + hashed(block.y + hashed(hashed(use)))); }
float next(inout uint state) { state = hashed(state); return unit(state); }

float3 over_hemisphere(float3 n, float2 u)
{
    float s = n.z >= 0.0f ? 1.0f : -1.0f;
    float k = -1.0f / (s + n.z);
    float m = n.x * n.y * k;
    float3 t = float3(1.0f + s * n.x * n.x * k, s * m, -s * n.x);
    float3 b = float3(m, s + n.y * n.y * k, -n.y);
    float r = sqrt(u.x);
    float phi = TWO_PI * u.y;
    return normalize(t * (r * cos(phi)) + b * (r * sin(phi)) + n * sqrt(max(1.0f - u.x, 0.0f)));
}

// ---- The near structure's sphere ----

float near_radius()
{
    float r = asfloat(ic_consts.Load(past(2u) + 1992u));
    return finite(r) && r > 1.0f ? r : 1e30f;
}

// The metres from `from` along `dir` to where the sphere of `radius` about the camera ends; 0 from outside of it.
float leaves_sphere(float3 from, float3 dir, float radius)
{
    if (radius >= 1e29f) return 1e30f;
    float along = dot(from, dir);
    float inside = radius * radius - dot(from, from);
    return inside > 0.0f ? sqrt(along * along + inside) - along : 0.0f;
}
// The far structure is taken from this part of the radius on, so that nothing is lost where the two meet.
static const float FAR_FROM = 0.92195445f;

// ---- The title's irradiance cache: up to five boxes of probes about the camera ----

static const uint IC_LIT = 0u;
static const uint IC_OUTSIDE = 1u;
static const uint IC_UNLIT = 2u;      // probes stand there, and none of them sees the place
static const uint IC_GONE = 3u;       // no probe stands there
static const uint IC_PAST = 4u;       // none, but one is named past the end of the buffers: they are not each other's
static const float IC_SEEN_LEAST = 0.001f;

float  ic_1(uint at) { return asfloat(ic_consts.Load(past(2u) + at)); }
float2 ic_2(uint at) { return asfloat(ic_consts.Load2(past(2u) + at)); }
float4 ic_4(uint at) { return asfloat(ic_consts.Load4(past(2u) + at)); }

float3 ic_clip(uint box, float3 p)
{
    float4 a = ic_4(1588u + 16u * box);
    return float3(a.w * p.xy + a.xy, ic_1(1680u + 16u * box) * p.z + a.z);
}

float3 ic_place(uint box, float3 clip)
{
    float4 a = ic_4(1428u + 16u * box);
    return float3(a.w * clip.xy + a.xy, ic_1(1520u + 16u * box) * clip.z + a.z);
}

// (Pass 3 looks nothing up in it: its buffers of these names are others.)
#ifndef LARP_PATH_TRACING_RAYS
float4 ic_half4(uint at)
{
    uint2 w = ic_sh.Load2(past(4u) + at);
    return float4(f16tof32(w.x), f16tof32(w.x >> 16u), f16tof32(w.y), f16tof32(w.y >> 16u));
}

float3 ic_light(uint at, float3 n)
{
    float4 s0 = ic_half4(at);
    float4 s1 = ic_half4(at + 8u);
    float4 s2 = ic_half4(at + 16u);
    float4 s3 = ic_half4(at + 24u);
    float4 s4 = ic_half4(at + 32u);
    float4 s5 = ic_half4(at + 40u);
    float3 s6 = ic_half4(at + 48u).xyz;
    return max(0.886227548f * s0.xyz
             + 1.023327708f * (n.x * float3(s0.w, s1.w, s2.w) + n.y * s1.xyz + n.z * s2.xyz)
             + 0.858085215f * (n.x * n.z * s3.xyz + n.y * n.z * s4.xyz + n.x * n.y * s5.xyz)
             + 0.429042608f * (n.x * n.x - n.y * n.y) * float3(s3.w, s4.w, s5.w)
             + (0.743124902f * n.z * n.z - 0.247708291f) * s6, 0.0f);
}

float2 ic_octahedral(float3 dir)
{
    float3 q = float3(dir.xy, -dir.z);
    float2 a = abs(q.xy);
    float phi = atan2(a.y, max(a.x, 1e-20f)) / (0.5f * PI);
    float r = sqrt(max(1.0f - abs(q.z), 0.0f));
    float2 oct = float2(r - phi * r, phi * r);
    oct = select(q.z > 0.0f, 1.0f - oct.yx, oct);
    return select(q.xy < 0.0f, -oct, oct);
}

float ic_seen(uint probe, float3 from_probe)
{
    float apart = length(from_probe);
    float2 oct = apart > 0.0f ? ic_octahedral(from_probe / apart) : 0.0f;
    float2 tile = float2(probe & 127u, (probe >> 7u) & 1023u);
    float2 uv = (4.0f * oct + 5.0f + 10.0f * tile) * ic_2(1748u);
    float2 f = min(frac(4.0f * oct + 3.5f), 0.99999994f);
    float4 seen = select(abs(ic_depth.GatherRed(s_linear, uv)) >= apart, 1.0f, 0.0f);
    return max(lerp(lerp(seen.w, seen.z, f.x), lerp(seen.x, seen.y, f.x), f.y), IC_SEEN_LEAST);
}

// The light that falls on a surface at `p` of normal `n`, in the cache's units.
uint ic_at(float3 p, float3 n, out float3 light)
{
    light = 0.0f;
    uint boxes = min(ic_consts.Load(past(2u) + 1840u), 5u);
    uint2 res = ic_consts.Load2(past(2u) + 1420u);
    if (boxes == 0u || any(res == 0u) || any(res > 1024u)) return IC_OUTSIDE;
    uint box = 0u;
    float3 clip = ic_clip(0u, p);
    while (any(abs(clip) >= 1.0f) && box + 1u < boxes)
    {
        ++box;
        clip = ic_clip(box, p);
    }
    if (!all(abs(clip) < 1.0f)) return IC_OUTSIDE;
    float3 extent = float3(res.x, res.x, res.y);
    float3 grid = extent * (clip * 0.5f + 0.5f) - 0.5f;
    int3 base = int3(floor(grid));
    float3 f = min(frac(grid), 0.99999994f);
    float3 sum = 0.0f;
    float total = 0.0f;
    uint none = IC_GONE;
    for (uint k = 0u; k < 8u; ++k)
    {
        int3 corner = int3(k >> 2u, (k >> 1u) & 1u, k & 1u);
        int3 cell = base + corner;
        if (any(cell < 0) || any(cell >= int3(extent))) continue;
        uint index = uint(cell.z) + res.y * (uint(cell.y) + res.x * (uint(cell.x) + res.x * box));
        if (index >= cells)
        {
            none = none == IC_GONE ? IC_PAST : none;
            continue;
        }
        uint probe = ic_table.Load(past(3u) + 4u * index);
        // (None there; or bit 29, one the title's own look-up passes over.)
        if (probe == 0xFFFFFFFFu || (probe & (1u << 29u)) != 0u) continue;
        uint at = (probe & 0x1FFFFu) * 56u;
        if (at + 56u > sh_bytes)
        {
            none = none == IC_GONE ? IC_PAST : none;
            continue;
        }
        none = IC_UNLIT;
        float3 from_probe = p - ic_place(box, (float3(cell) + 0.5f) / extent * 2.0f - 1.0f);
        float facing = max(0.0f, 0.5f - 0.5f * dot(from_probe * rsqrt(max(dot(from_probe, from_probe), 1e-12f)), n));
        facing = facing < 0.2f ? 25.0f * facing * facing * facing : facing;
        float3 share = lerp(1.0f - f, f, float3(corner));
        float weight = facing * share.x * share.y * share.z;
        if (!(weight > 0.0f)) continue;
        weight *= ic_seen(probe, from_probe);
        sum += weight * sqrt(ic_light(at, n));
        total += weight;
    }
    if (!(total >= 0.01f)) return none;
    float3 root = sum / total;
    light = root * root;
    return IC_LIT;
}

// The factors between the title's units: from the scene's light to what the light's texture holds (4), from the cache's to the
// scene's (8). 0: not one to go by.
float unit_of(uint at)
{
    float v = asfloat(exposure.Load(past(1u) + at));
    return finite(v) && v > 0.0f && v < 65504.0f ? v : 0.0f;
}
#endif

// ---- The camera's place in the world, from the title's own view constants ----

// What a place relative to the camera less this is, is the place in the world.
float3 world_origin() { return asfloat(view_now.Load3(past(14u) + 192u)); }

// ---- The strikes ----

static const uint SKY = 0xFFFFFFFFu;
static const uint STRUCK_NONE = 0u;    // no ray went (its direction is into the surface)
static const uint STRUCK_SKY = 1u;
static const uint STRUCK = 2u;

struct Struck
{
    uint kind;
    float3 at;       // relative to the camera; the direction for the sky
    float3 normal;
    float3 albedo;
    float3 direct;   // the sun's light on it
    float3 lamp;     // a lamp's, drawn from those that could light it, over the odds it was drawn at
};

void put_struck(uint at, Struck s)
{
    uint3 rgb = uint3(round(saturate(s.albedo) * 255.0f));
    work.Store3(at, asuint(s.at));
    work.Store4(at + 12u, uint4(packed_normal(s.normal), packed_light(s.direct), rgb.x | (rgb.y << 8u) | (rgb.z << 16u) | (s.kind << 24u),
                                packed_light(s.lamp)));
}

Struck get_struck(uint at)
{
    uint3 a = work.Load3(at);
    uint4 b = work.Load4(at + 12u);
    Struck s;
    s.at = asfloat(a);
    s.normal = unpacked_normal(b.x);
    s.direct = unpacked_light(b.y);
    s.lamp = unpacked_light(b.w);
    s.albedo = float3(b.z & 255u, (b.z >> 8u) & 255u, (b.z >> 16u) & 255u) * (1.0f / 255.0f);
    s.kind = b.z >> 24u;
    return s;
}

// ---- The reservoirs: one strike a block, with the weight it stands for ----

struct Kept
{
    float3 at;        // the strike, relative to the camera of its frame; a direction for the sky
    uint normal;      // of what was struck; SKY
    float3 light;     // what it sends back, in the scene's units
    float weight;
    uint count;       // strikes it was chosen from, up to 31
    uint age;         // frames since it was struck, up to 31
    float z;          // of the pixel it was kept for
    float3 ng;
};

static const uint KEPT_BYTES = 32u;

Kept no_strike() { Kept k = (Kept)0; k.normal = SKY; return k; }

void put_kept(RWByteAddressBuffer to, uint i, Kept k)
{
    uint bits = min(k.count, 31u) | (min(k.age, 31u) << 5u) | (coarse_normal(k.ng) << 16u);
    to.Store4(KEPT_BYTES * i, uint4(asuint(k.at), k.normal));
    to.Store4(KEPT_BYTES * i + 16u, uint4(packed_light(k.light), asuint(k.weight), bits, asuint(k.z)));
}

Kept get_kept(RWByteAddressBuffer from, uint i)
{
    uint4 a = from.Load4(KEPT_BYTES * i);
    uint4 b = from.Load4(KEPT_BYTES * i + 16u);
    Kept k;
    k.at = asfloat(a.xyz);
    k.normal = a.w;
    k.light = unpacked_light(b.x);
    k.weight = asfloat(b.y);
    k.count = b.z & 31u;
    k.age = (b.z >> 5u) & 31u;
    k.ng = from_coarse(b.z >> 16u);
    k.z = asfloat(b.w);
    if (!finite(k.weight) || !(k.weight >= 0.0f)) k.weight = 0.0f;
    return k;
}

// The way from a point to a strike, and how long.
float3 way_to(Kept k, float3 from, out float apart)
{
    if (k.normal == SKY)
    {
        apart = 1e30f;
        return k.at;
    }
    float3 d = k.at - from;
    apart = length(d);
    return d / max(apart, 1e-6f);
}

// The light a strike brings to a point, by its cosine: what is summed over the hemisphere's directions, over pi.
float3 brought(Kept k, Point p)
{
    float apart;
    float3 dir = way_to(k, p.here, apart);
    return dot(dir, p.ng) > 0.0f ? k.light * (max(dot(dir, p.ns), 0.0f) / PI) : 0.0f;
}
float target_of(Kept k, Point p) { return luma(brought(k, p)); }

// How much denser a strike's directions lie seen from `to` than from `from`, which it was kept for. 0: too far apart to use.
float seen_from(Kept k, float3 from, float3 to)
{
    if (k.normal == SKY) return 1.0f;
    float3 n = unpacked_normal(k.normal);
    float3 a = from - k.at;
    float3 b = to - k.at;
    float aa = dot(a, a);
    float bb = dot(b, b);
    float cos_a = abs(dot(n, a)) * rsqrt(max(aa, 1e-12f));
    float cos_b = abs(dot(n, b)) * rsqrt(max(bb, 1e-12f));
    if (!(cos_a > 1e-3f) || !(aa > 1e-8f) || !(bb > 1e-8f)) return 0.0f;
    float j = (cos_b * aa) / (cos_a * bb);
    return j > 0.1f && j < 10.0f ? j : 0.0f;
}

// Whether two points are of one surface: `apart` from one to the other.
bool alike(float3 ng, float z, float3 other_ng, float3 apart)
{
    return abs(dot(ng, apart)) <= 0.02f + 0.01f * z && length(apart) <= 0.05f + 0.1f * z && dot(ng, other_ng) >= 0.9f;
}

// ---- The radiance cache: the light that falls on what the rays strike, by cells of the world ----

// An entry: its tag, this frame's sum (three words, in 1/1024) and count, its mean (rgb9e5 of 64ths), its count and age. Light
// in it is as the picture is exposed (`unit_of(4)`), so that its steps are as fine by night as by day.
static const uint CACHE_ENTRIES = 1u << 20u;
static const uint CACHE_BYTES = 32u;
static const uint CACHE_TRIES = 8u;
static const float CACHE_UNIT = 1024.0f;
static const float CACHE_MOST = 512.0f;
static const uint CACHE_ENOUGH = 16u;

struct CacheKey { uint first; uint tag; float width; };

CacheKey cache_key(float3 at, float3 n)
{
    float apart = length(at);
    // A cell is a 32nd of the distance wide, in steps of two, from 12.5 cm to 4 m.
    int level = clamp(int(floor(log2(max(apart, 1e-3f) / 32.0f))), -3, 2);
    float width = exp2(float(level));
    int3 cell = int3(floor((at + n * (0.25f * width) - world_origin()) / width));
    float3 a = abs(n);
    uint side = a.x >= a.y && a.x >= a.z ? (n.x > 0.0f ? 0u : 1u) : a.y >= a.z ? (n.y > 0.0f ? 2u : 3u) : (n.z > 0.0f ? 4u : 5u);
    uint rest = side | (uint(level + 3) << 3u);
    CacheKey key;
    key.first = hashed(asuint(cell.x) + hashed(asuint(cell.y) + hashed(asuint(cell.z) + hashed(rest))));
    key.tag = max(hashed(asuint(cell.z) + hashed(asuint(cell.x) + hashed(rest + hashed(asuint(cell.y) + 0x51ED270Bu)))), 1u);
    key.width = width;
    return key;
}

uint cache_at(CacheKey key, uint i) { return ((key.first + i) & (CACHE_ENTRIES - 1u)) * CACHE_BYTES; }

// The mean of a cell, where it is made of enough.
bool cache_mean(CacheKey key, out float3 light)
{
    light = 0.0f;
    for (uint i = 0u; i < CACHE_TRIES; ++i)
    {
        uint at = cache_at(key, i);
        uint tag = cache.Load(at);
        if (tag == key.tag)
        {
            uint2 mean = cache.Load2(at + 20u);
            light = unpacked_light(mean.x);
            return (mean.y & 0xFFFFu) >= CACHE_ENOUGH;
        }
        if (tag == 0u) return false;
    }
    return false;
}

void cache_add(CacheKey key, float3 light)
{
    if (!finite(light)) return;
    uint3 add = uint3(clamp(light, 0.0f, CACHE_MOST) * CACHE_UNIT + 0.5f);
    for (uint i = 0u; i < CACHE_TRIES; ++i)
    {
        uint at = cache_at(key, i);
        uint tag;
        cache.InterlockedCompareExchange(at, 0u, key.tag, tag);
        if (tag == 0u || tag == key.tag)
        {
            // (No more than 4,096 a frame: 512 x 1024 x 4096 is 2^31.)
            uint before;
            cache.InterlockedAdd(at + 16u, 1u, before);
            if (before < 4096u)
            {
                cache.InterlockedAdd(at + 4u, add.x);
                cache.InterlockedAdd(at + 8u, add.y);
                cache.InterlockedAdd(at + 12u, add.z);
            }
            return;
        }
    }
}

#endif
