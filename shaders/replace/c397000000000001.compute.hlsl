// C3PT (docs/topics/path-tracing.md): two rays a pixel for the bounced light close to things, a pass of ours between the
// title's final gather and its temporal resolve (crates/larp-gpu/src/pt.rs). It is no program of the title's: the number in
// its name is ours, and it has a root signature of its own (crates/larp-gpu/src/pt/pass.rs), so no translation is replaced.
//
// The title's bounced light comes from probes that stand several pixels apart: what is closer to a surface than that (a kerb,
// a chair's leg, the foot of a wall) neither darkens nor lights it. Here each pixel asks for itself:
//
// - two rays over the hemisphere of its normal, up to `reach` metres through the near structure;
// - a ray that strikes something close takes its part of the probes' light away (the light came through there) and brings the
//   light of what it struck: the title's irradiance cache at that point, and the sun where a second ray sees it;
// - the farther the strike, the smaller the part: at `reach` the probes know it already.
//
// What it changes is one frame's own light, ahead of the title's temporal resolve, which gathers it over time as it does the
// rest. It keeps no history of its own and reads nothing of the resolve's insides.
//
// The rays of a pixel come from one Owen-scrambled Sobol sequence to a square of 8 x 8 pixels and 64 frames, so that each
// 2 x 2 has an even set in every frame: rays drawn pixel by pixel leave clumps, which a filter over time keeps as light that
// boils.
//
// From Tequila (GPL-3.0-or-later): `pt_gi_contact.hlsl`, `pt_common.hlsli`, `pt_irradiance_cache.hlsli` and
// `pt_contact_filter.hlsli`, by thefrizzynero and recompdev, who made them after larp-more-better 0.9.0 (GPL-3.0-or-later).
// Ours: where it stands and what it reads, leaves left alone, the light written back only where it changed.
//
// SPDX-License-Identifier: GPL-3.0-or-later

cbuffer Set : register(b0)
{
    uint2 size;        // the light's texture
    uint  frame;       // counts the passes: which of the sequence's sets
    uint  flags;
    float radius;      // metres within which a strike closes the sky
    float strength;    // how much of that darkening is taken
    float least;       // the least part of the probes' light that stays
    float bounce;      // how much of the light is what the rays brought
    float reach;       // metres a ray goes
    float albedo;      // of what a ray strikes: not known here
    float fade_from;   // metres from the camera from which it fades,
    float fade_to;     // and at which nothing is traced
    float3 to_sun;
    float firefly;     // the most a ray may bring, in parts of the pixel's own light
    float3 sun;        // its light on a surface that faces it, in the title's scene units
    uint  bias;        // the bytes each buffer begins past 16: four bits each, in the order of t0 to t4
    uint  sh_bytes;
    uint  cells;       // entries of the cache's table
};

static const uint FLAG_PLAIN = 1u;     // the light is in `plain`, not in `packed`
static const uint FLAG_CACHE = 2u;     // the irradiance cache is bound
static const uint FLAG_SUN   = 4u;

// The resolve's own constants: the picture's size, and one over it.
cbuffer Resolve : register(b1)
{
    float4 resolve_0;
    float4 screen;
};

ByteAddressBuffer camera      : register(t0);
ByteAddressBuffer exposure    : register(t1);
ByteAddressBuffer ic_consts   : register(t2);
ByteAddressBuffer ic_table    : register(t3);
ByteAddressBuffer ic_sh       : register(t4);
Texture2D<float>  depth_tex   : register(t5);
Texture2D<float4> normal_tex  : register(t6);
Texture2D<uint2>  class_tex   : register(t7);
Texture2D<float>  ic_depth    : register(t8);
RWTexture2D<uint>   packed    : register(u0);
RWTexture2D<float4> plain     : register(u1);
SamplerState      s_linear    : register(s0);

RaytracingAccelerationStructure scene : register(t0, space1);
RWByteAddressBuffer rt_pool      : register(u0, space1);
RWByteAddressBuffer rt_instances : register(u1, space1);
RWByteAddressBuffer counts       : register(u2, space1);

// The counts (crates/larp-gpu/src/pt/pass.rs `COUNTS`): of one pixel in 256.
static const uint N_PIXELS = 0u;
static const uint N_RAYS = 1u;
static const uint N_HITS = 2u;
static const uint N_LIT = 3u;       // strikes the cache had light for
static const uint N_OUTSIDE = 4u;   // strikes outside of the cache
static const uint N_UNLIT = 5u;     // strikes no probe sees
static const uint N_SUN = 6u;
static const uint N_CLAMPED = 7u;
static const uint N_NO_NORMAL = 8u; // strikes on a triangle whose corners are not kept
static const uint N_LEAVES = 9u;
static const uint N_BEFORE = 10u;   // the light's sum before and after, as the texture holds it, in 1/256
static const uint N_AFTER = 11u;
static const uint N_WORDS = 12u;

static const float TWO_PI = 6.28318530718f;
static const float NEAREST = 0.05f;
static const float RAY_START = 0.02f;
static const float SUN_START = 0.03f;
static const float SUN_REACH = 40.0f;
static const uint  RAYS = 2u;
// What a ray may strike: Tequila's mask for these rays, part of the title's own for its probes' (0xDA); and the sun's near
// rays' (sun_supersample.hlsli), without the hair (sun_hair.hlsli).
static const uint  STRIKES = 0x58u;
static const uint  SUN_STRIKES = 0xE4u;
#define STRIKE_FLAGS (RAY_FLAG_SKIP_PROCEDURAL_PRIMITIVES | RAY_FLAG_CULL_NON_OPAQUE)

bool has(uint flag) { return (flags & flag) != 0u; }
bool finite(float v) { return (asuint(v) & 0x7F800000u) != 0x7F800000u; }
bool finite(float3 v) { return all((asuint(v) & 0x7F800000u) != 0x7F800000u); }
uint past(uint buffer) { return (bias >> (4u * buffer)) & 15u; }
float luma(float3 c) { return dot(c, float3(0.2126f, 0.7152f, 0.0722f)); }
float most(float3 c) { return max(c.x, max(c.y, c.z)); }

// ---- The pixel's surface, as the title's resolve reads it (34fb51b8a0312e82.compute.hlsl) ----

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
float3 place(Camera cam, int2 at, float z)
{
    float2 uv = (float2(at) + 0.5f) * screen.zw;
    return mul(cam.rays, float3(2.0f * uv.x - 1.0f, 1.0f - 2.0f * uv.y, 1.0f)) * z;
}

float3 step_along(Camera cam, int2 at, int2 axis, float z, float3 here)
{
    int2 before = at - axis;
    int2 after = at + axis;
    float z_before = all(before >= 0) ? far_of(cam, depth_at(before)) : 1e30f;
    float z_after = all(after < int2(screen.xy)) ? far_of(cam, depth_at(after)) : 1e30f;
    return abs(z_after - z) < abs(z_before - z) ? place(cam, after, z_after) - here : here - place(cam, before, z_before);
}

// The surface's own normal, from the depths beside it: where a ray may start and go.
float3 flat_normal(Camera cam, int2 at, float z, float3 here, float3 shaded)
{
    float3 dx = step_along(cam, at, int2(1, 0), z, here);
    float3 dy = step_along(cam, at, int2(0, 1), z, here);
    float3 n = cross(dx / max(length(dx), 1e-12f), dy / max(length(dy), 1e-12f));
    float len = length(n);
    n = len > 1e-4f ? n / len : shaded;
    return dot(n, here) > 0.0f ? -n : n;
}

float3 shaded_normal(float3 rgb)
{
    uint3 bytes = uint3(255.0f * rgb + 0.5f);
    uint bits = bytes.x | (bytes.y << 8u) | (bytes.z << 16u);
    float2 oct = float2(bits & 0xFFFu, (bits >> 12u) & 0xFFFu) * (2.0f / 4095.0f) - 1.0f;
    float3 n = float3(oct, 1.0f - abs(oct.x) - abs(oct.y));
    float t = saturate(-n.z);
    n.xy += select(n.xy >= 0.0f, -t, t);
    return normalize(n);
}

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
    // (Turned by two bits, so that a 2 x 2 has four other sets in each of 16 frames.)
    uint turn = ((frame << 2u) | ((frame & 63u) >> 4u)) & 63u;
    s.first = ((morton ^ turn) | (frame & ~63u)) * RAYS;
    return s;
}

float2 drawn(Sequence s, uint i)
{
    return float2(unit(owen(s.first + i, s.seeds.x)), unit(owen(sobol_second(s.first + i), s.seeds.y)));
}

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

// ---- What a ray strikes ----

struct Strike
{
    float t;
    uint instance;
    uint geometry;
    uint primitive;
    float3x4 to_object;
};

bool struck(float3 from, float3 dir, float end, out Strike hit)
{
    RayDesc ray = { from, RAY_START, dir, end };
    RayQuery<STRIKE_FLAGS> q;
    q.TraceRayInline(scene, RAY_FLAG_NONE, STRIKES, ray);
    q.Proceed();
    hit = (Strike)0;
    if (q.CommittedStatus() != COMMITTED_TRIANGLE_HIT) return false;
    hit.t = q.CommittedRayT();
    hit.instance = q.CommittedInstanceIndex();
    hit.geometry = q.CommittedGeometryIndex();
    hit.primitive = q.CommittedPrimitiveIndex();
    hit.to_object = q.CommittedWorldToObject3x4();
    return true;
}

// The struck triangle's normal, towards the ray's start (shaders/replace/README.md "The hit triangle's positions").
bool strike_normal(Strike hit, float3 dir, out float3 n)
{
    n = -dir;
    uint at = rt_instances.Load(4u * hit.instance);
    if (at >= 0x7FFF0000u) return false;
    uint geometries = rt_pool.Load(at);
    if (hit.geometry >= geometries) return false;
    uint2 first = rt_pool.Load2(at + 4u * (hit.geometry + 1u));
    if (first.x + hit.primitive >= first.y) return false;
    uint corner = at + 4u * (geometries + 2u) + 36u * (first.x + hit.primitive);
    float3 a = asfloat(rt_pool.Load3(corner));
    float3 b = asfloat(rt_pool.Load3(corner + 12u));
    float3 c = asfloat(rt_pool.Load3(corner + 24u));
    float3 crossed = mul(cross(b - a, c - a), (float3x3)hit.to_object);
    float len = length(crossed);
    if (!(len > 1e-20f)) return false;
    n = crossed / len;
    n = dot(n, dir) > 0.0f ? -n : n;
    return true;
}

// ---- The title's irradiance cache: up to five boxes of probes about the camera ----

static const uint IC_LIT = 0u;
static const uint IC_OUTSIDE = 1u;
static const uint IC_UNLIT = 2u;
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
    float phi = atan2(a.y, max(a.x, 1e-20f)) / (0.5f * 3.14159265359f);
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
    for (uint k = 0u; k < 8u; ++k)
    {
        int3 corner = int3(k >> 2u, (k >> 1u) & 1u, k & 1u);
        int3 cell = base + corner;
        if (any(cell < 0) || any(cell >= int3(extent))) continue;
        uint index = uint(cell.z) + res.y * (uint(cell.y) + res.x * (uint(cell.x) + res.x * box));
        if (index >= cells) continue;
        uint probe = ic_table.Load(past(3u) + 4u * index);
        // (None there; or bit 29, one the title's own look-up passes over.)
        if (probe == 0xFFFFFFFFu || (probe & (1u << 29u)) != 0u) continue;
        uint at = (probe & 0x1FFFFu) * 56u;
        if (at + 56u > sh_bytes) continue;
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
    if (!(total >= 0.01f)) return IC_UNLIT;
    float3 root = sum / total;
    light = root * root;
    return IC_LIT;
}

// ---- The light a strike sends back ----

// The factors between the title's units: from the scene's light to what the light's texture holds (4), from the cache's to the
// scene's (8). 0: not one to go by.
float unit_of(uint at)
{
    float v = asfloat(exposure.Load(past(1u) + at));
    return finite(v) && v > 0.0f && v < 65504.0f ? v : 0.0f;
}

bool sees_sun(float3 from)
{
    RayDesc ray = { from, SUN_START, to_sun, SUN_REACH };
    RayQuery<STRIKE_FLAGS | RAY_FLAG_ACCEPT_FIRST_HIT_AND_END_SEARCH> q;
    q.TraceRayInline(scene, RAY_FLAG_NONE, SUN_STRIKES, ray);
    q.Proceed();
    return q.CommittedStatus() != COMMITTED_TRIANGLE_HIT;
}

bool sent_back(float3 from, float3 dir, Strike hit, float2 units, inout uint n[N_WORDS], out float3 light)
{
    light = 0.0f;
    float3 at = from + dir * hit.t;
    float3 normal;
    if (!strike_normal(hit, dir, normal)) n[N_NO_NORMAL] += 1u;
    float3 off = at + normal * max(0.05f, 0.0018f * length(at));
    float3 cached;
    uint found = ic_at(off, normal, cached);
    n[found == IC_LIT ? N_LIT : found == IC_OUTSIDE ? N_OUTSIDE : N_UNLIT] += 1u;
    if (found != IC_LIT) return false;
    float3 on_it = units.y * cached;
    float facing = dot(normal, to_sun);
    if (has(FLAG_SUN) && facing > 0.0f && sees_sun(off))
    {
        n[N_SUN] += 1u;
        on_it += sun * facing;
    }
    light = units.x * on_it * albedo * (2.0f / TWO_PI);
    return finite(light);
}

// Light that goes to and fro in a corner: the darker the closer, by how light the surface is (Jimenez and others 2016).
float many_bounces(float open)
{
    float a = 2.0404f * albedo - 0.3324f;
    float b = -4.7951f * albedo + 0.6417f;
    float c = 2.7552f * albedo + 0.6903f;
    return max(open, ((open * a + b) * open + c) * open);
}

// What the pixel's light becomes: xyz added, in parts of `scale`; w what is left of the probes'. `surface`: its normal and
// distance, w 0 where nothing was asked.
float4 asked(uint2 at, float3 stock, out float4 surface, out float scale, inout uint n[N_WORDS])
{
    const float4 same = float4(0.0f, 0.0f, 0.0f, 1.0f);
    surface = 0.0f;
    scale = 1.0f;
    float depth = depth_at(at);
    if (!(depth > 0.0f)) return same;
    // A leaf (class 3 in the low three bits of the pixel's word; bit 8 is "inside a room") is thinner than what these rays can
    // tell apart: left as it is.
    if ((class_tex.Load(int3(at, 0)).y & 7u) == 3u)
    {
        n[N_LEAVES] += 1u;
        return same;
    }
    Camera cam = the_camera();
    float z = far_of(cam, depth);
    float3 here = place(cam, at, z);
    float near = 1.0f - smoothstep(fade_from, fade_to, length(here));
    if (!(near > 0.0f)) return same;
    float2 units = has(FLAG_CACHE) ? float2(unit_of(4u), unit_of(8u)) : 0.0f;
    float darker = strength * near;
    float brings = units.x * units.y > 0.0f ? bounce * near : 0.0f;

    float3 ns = shaded_normal(normal_tex.Load(int3(at, 0)).xyz);
    float3 ng = flat_normal(cam, at, z, here, ns);
    surface = float4(ns, z);
    float3 from = here * 0.9995f + ng * max(0.015f, 0.0018f * z);
    float end = brings > 0.0f ? max(reach, radius) : radius;
    // (A bright lamp beside a dark pixel is not spread into it: all is told in parts of the pixel's own light.)
    scale = max(most(stock), saturate(units.x * units.y) / 32.0f);
    scale = max(scale, 1e-8f);
    Sequence s = sequence(at);
    float open = 0.0f;
    float taken = 0.0f;
    float3 light = 0.0f;
    n[N_PIXELS] += 1u;
    n[N_RAYS] += RAYS;
    for (uint i = 0u; i < RAYS; ++i)
    {
        float3 dir = over_hemisphere(ns, drawn(s, i));
        Strike hit;
        if (!(dot(dir, ng) > 0.0f) || !struck(from, dir, end, hit))
        {
            open += 1.0f;
            continue;
        }
        n[N_HITS] += 1u;
        open += smoothstep(NEAREST, radius, hit.t);
        float share = saturate(brings * (1.0f - smoothstep(NEAREST, reach, hit.t)));
        float3 back;
        if (!(share > 0.0f) || !sent_back(from, dir, hit, units, n, back)) continue;
        float top = most(back);
        if (top > firefly * scale)
        {
            back *= firefly * scale / top;
            n[N_CLAMPED] += 1u;
        }
        taken += share;
        light += share * back;
    }
    const float each = 1.0f / float(RAYS);
    float contact = max(lerp(1.0f, many_bounces(open * each), darker), least);
    return float4(light * (each / scale), contact * (1.0f - taken * each));
}

float alike(float4 a, float4 b)
{
    return saturate((dot(a.xyz, b.xyz) - 0.9f) * 10.0f) * saturate(1.0f - abs(a.w - b.w) / max(0.01f, 0.02f * min(a.w, b.w)));
}

[numthreads(8, 8, 1)]
void main(uint3 id : SV_DispatchThreadID)
{
    uint2 at = id.xy;
    uint n[N_WORDS] = (uint[N_WORDS])0;
    bool in_it = all(float2(at) < screen.xy) && all(at < size);
    float3 stock = 0.0f;
    float4 own = 0.0f;
    if (in_it)
    {
        [branch] if (has(FLAG_PLAIN))
        {
            own = plain[at];
            stock = own.xyz;
        }
        else
        {
            stock = unpacked(packed[at]);
        }
    }
    float4 surface = 0.0f;
    float scale = 1.0f;
    float4 got = float4(0.0f, 0.0f, 0.0f, 1.0f);
    if (in_it) got = asked(at, stock, surface, scale, n);
    // The estimate is shared within a 2 x 2 where the surfaces are alike; never the picture itself.
    float x = 0.5f * alike(surface, QuadReadAcrossX(surface));
    float y = 0.5f * alike(surface, QuadReadAcrossY(surface));
    float d = 0.25f * alike(surface, QuadReadAcrossDiagonal(surface));
    float4 shared_ = (got + x * QuadReadAcrossX(got) + y * QuadReadAcrossY(got) + d * QuadReadAcrossDiagonal(got)) / (1.0f + x + y + d);

    [branch] if (surface.w > 0.0f)
    {
        float3 lit = max(stock * shared_.w + shared_.xyz * scale, 0.0f);
        float was = luma(max(stock, 0.0f));
        float missing = least * was - luma(lit);
        if (missing > 0.0f && was > 1e-6f) lit += max(stock, 0.0f) * (missing / was);
        lit = finite(lit) ? min(lit, 65408.0f) : stock;
        [branch] if (any(got != float4(0.0f, 0.0f, 0.0f, 1.0f)) || any(shared_ != got))
        {
            [branch] if (has(FLAG_PLAIN)) plain[at] = float4(lit, own.w);
            else packed[at] = repacked(lit);
        }
        n[N_BEFORE] = uint(clamp(was, 0.0f, 64.0f) * 256.0f);
        n[N_AFTER] = uint(clamp(luma(lit), 0.0f, 64.0f) * 256.0f);
    }
    [branch] if (in_it && all((at & 15u) == (frame & 15u)))
    {
        for (uint i = 0u; i < N_WORDS; ++i)
        {
            if (n[i] != 0u) counts.InterlockedAdd(4u * i, n[i]);
        }
    }
}
