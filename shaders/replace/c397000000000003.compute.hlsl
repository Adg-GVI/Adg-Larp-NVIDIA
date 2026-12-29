// C3PT (docs/topics/path-tracing.md "Full"), pass 3 `rays`: two rays a block over the hemisphere of its pixel's normal, up to
// `reach` metres: through the near structure, and from the end of its sphere on through the far one. For each strike its place,
// its normal, its own base colour, and the light that falls on it straight from the sun and from one lamp.
//
// It runs with the title's own descriptor heap bound, as the title's hit programs do: a strike's hit record names the
// triangles' indices, their vertices and the material's textures by their slots in it.
//
// - What a ray may strike: the title's own rule for its probes' rays (306e8053bb5c7b83.compute.hlsl, sites 1 to 3): back faces
//   culled, instances by the mask 218, every candidate decided by its record: 0x1000, 0x800, any of 0x3C000 or bit 9 let the
//   ray through. Ours: a see-through candidate is asked for its texture's alpha, as the lamps' rays ask (sun_leaf_alpha.hlsli).
// - The base colour, as the title's own hit programs (CS_RaytracingResolve) read it, by each class's own places (`known`, from
//   crates/larp-gpu/src/pt/classes.txt): a texture of the material's data, by the first texture coordinates, through the material's
//   texture matrix, times its palette's colour; for a class of layers two neighbouring layers of them by the vertices' paint and
//   the upper one's mask; for the ground the map its row names, by its place in the world. A class that keeps something else there
//   is not read and counts as `class`, by its bin too, for the line in the log.
// - The lamps are those the title asks at its hits: about the camera the cells of six boxes, each twice as wide as the one in it;
//   and for what stands outside a grid of 30 x 30 x 15 cells of 16 m, up to eight lamps in each. The title sums all of them; here
//   one is drawn by its light at the strike and asked for by one ray. Its light is kept apart from the sun's: pass 4 has it go
//   into the mean of the strike's cell and nowhere else, since a lamp one strike in a hundred finds is a spark, not light.
//
// From Tequila (GPL-3.0-or-later): `pt_gi_initial.hlsl`, `pt_materials.hlsli`, `pt_brdf.hlsli`, by thefrizzynero and recompdev,
// after larp-more-better 0.9.0 (GPL-3.0-or-later). The reading of indices and coordinates is sun_leaf_alpha.hlsli's (LMB-Smoove
// 1.0.0, GPL-3.0-or-later). SPDX-License-Identifier: GPL-3.0-or-later

#define LARP_PATH_TRACING_RAYS
#include "path_tracing.hlsli"

static const uint BOUNCE_MASK = 218u;
static const uint SUN_NEAR = 0xE4u;   // the title's masks for the sun's rays, without the hair
static const uint SUN_FAR = 0xA0u;
static const uint LAMP_MASK = 0xD4u;  // and for the lamps', likewise
static const float SUN_REACH = 2000.0f;
static const uint RECORD = 116u;
static const uint LAST_SLOT = 606782u;

// ---- The title's hit records and what they name ----

ByteAddressBuffer raw_at(uint slot) { ByteAddressBuffer b = ResourceDescriptorHeap[NonUniformResourceIndex(slot)]; return b; }
uint shift_of(uint slot) { return view_shifts.Load(4u * slot); }

uint record_1(uint r, uint at) { return records.Load(past(6u) + RECORD * r + at); }
uint2 record_2(uint r, uint at) { return records.Load2(past(6u) + RECORD * r + at); }
uint record_of(uint contribution, uint geometry) { return (contribution & 0x3FFFu) + (geometry & 0xFFFFFFu); }
bool there(uint r) { return has(F_SCENE) && r < bytes_a.x / RECORD; }

// The triangle's three vertices (sun_leaf_alpha.hlsli `sun_alpha_commits`).
uint vertex_at(ByteAddressBuffer b, uint shift, uint at)
{
    uint w = b.Load(shift + min(at & 0x7ffffffcu, 2147483584u));
    return ((at >> 1u) & 1u) != 0u ? w >> 16u : w & 65535u;
}

uint3 corners_of(uint slot, uint primitive, bool swapped)
{
    ByteAddressBuffer b = raw_at(slot);
    uint shift = shift_of(slot);
    uint2 head = b.Load2(shift);
    uint words = ((head.x << 4u) & 2097136u) | 12u;
    uint p = b.Load(shift + min((primitive << 2u) + words, 2147483584u));
    uint2 pair = b.Load2(shift + 12u + (32752u & (p >> 17u)));
    uint list = (words + (head.y << 2u)) + ((((pair.x << 2u) & 65536u) | (65535u & pair.y)) << 1u);
    uint3 v = uint3(vertex_at(b, shift, list + (254u & (p << 1u))), vertex_at(b, shift, list + (254u & (p >> 6u))),
                    vertex_at(b, shift, list + (254u & (p >> 13u))));
    return swapped ? v.zyx : v;
}

float2 uv_of(ByteAddressBuffer b, uint at, bool floats, float scale)
{
    if (floats) return asfloat(b.Load2(at));
    uint w = b.Load(at);
    int2 v = int2(int(w << 16u) >> 16, int(w) >> 16);
    return scale * max(float2(v) / 32767.0f, -1.0f);
}

static const uint FIRST_UV = 12u;    // where in the vertices' head the words of their streams stand: two sets of coordinates,
static const uint SECOND_UV = 16u;
static const uint COLOURS = 4u;      // the bytes whose third is a texel of the palette,
static const uint PAINT = 48u;       // and those whose first is the paint of the layers, and the fourth a texel of its second row

// The texture coordinates of the stream `head` at a place in the triangle.
float2 uv_at(uint slot, uint3 corners, float2 bary, uint head)
{
    ByteAddressBuffer b = raw_at(slot);
    uint shift = shift_of(slot);
    uint stream = b.Load(shift + head);
    bool floats = (stream & 15u) == 2u;
    uint stride = (stream >> 3u) & 60u;
    uint first = shift + ((stream >> 7u) & 0x1FFFFFCu);
    float scale = floats ? 0.0f : asfloat(b.Load(shift + 124u));
    return uv_of(b, corners.x * stride + first, floats, scale) * (1.0f - bary.x - bary.y)
         + uv_of(b, corners.y * stride + first, floats, scale) * bary.x
         + uv_of(b, corners.z * stride + first, floats, scale) * bary.y;
}

// The byte at bit `bit` of the stream `head`, at the three corners.
uint3 bytes_at(uint slot, uint3 corners, uint head, uint bit)
{
    ByteAddressBuffer b = raw_at(slot);
    uint shift = shift_of(slot);
    uint stream = b.Load(shift + head);
    uint stride = (stream >> 3u) & 60u;
    uint first = shift + ((stream >> 7u) & 0x1FFFFFCu);
    uint3 words = uint3(b.Load(corners.x * stride + first), b.Load(corners.y * stride + first), b.Load(corners.z * stride + first));
    return (words >> bit) & 255u;
}

// Whether a see-through candidate of record `r` is solid where the ray meets it.
bool solid(uint r, uint kinds, uint primitive, float2 bary, bool otherwise)
{
    float threshold = asfloat(record_1(r, 84u));
    if ((kinds & 0x3C000u) != 0u || !(threshold > 0.0f)) return otherwise;
    uint2 streams = record_2(r, 12u) & 0x07FFFFFFu;
    uint image = record_1(r, 52u) & 0x07FFFFFFu;
    if (any(streams > LAST_SLOT) || image > LAST_SLOT) return otherwise;
    bool swapped = (record_1(r, 4u) & 64u) != 0u;
    float2 uv = uv_at(streams.y, corners_of(streams.x, primitive, swapped), bary, FIRST_UV);
    float4 fit = asfloat(records.Load4(past(6u) + RECORD * r + 68u));
    uv = uv * fit.xy + fit.zw;
    Texture2D<float4> tex = ResourceDescriptorHeap[NonUniformResourceIndex(image)];
    return tex.SampleLevel(s_wrap, uv, 1.0f).w >= threshold;
}

// ---- The rays ----

struct Strike
{
    float t;
    uint instance;       // its place in the structure's instance array
    uint id;             // the instance's own word: its row at bit 10
    uint geometry;
    uint primitive;
    uint contribution;
    float2 bary;
    bool far;
    float3x4 to_object;
};

// The title's rule for its probes' rays.
bool stops_bounce(uint contribution, uint geometry, uint primitive, float2 bary)
{
    uint r = record_of(contribution, geometry);
    if (!there(r)) return true;
    uint kinds = record_1(r, 0u);
    if ((kinds & (0x1000u | 0x800u | 0x3C000u | 0x200u)) != 0u) return false;
    return solid(r, kinds, primitive, bary, true);
}

bool struck_in(RaytracingAccelerationStructure scene, float3 from, float3 dir, float start, float end, inout Strike hit)
{
    RayDesc ray = { from, start, dir, end };
    RayQuery<RAY_FLAG_SKIP_PROCEDURAL_PRIMITIVES | RAY_FLAG_CULL_BACK_FACING_TRIANGLES> q;
    q.TraceRayInline(scene, has(F_SCENE) ? RAY_FLAG_FORCE_NON_OPAQUE : RAY_FLAG_CULL_NON_OPAQUE, BOUNCE_MASK, ray);
    while (q.Proceed())
    {
        if (q.CandidateType() == CANDIDATE_NON_OPAQUE_TRIANGLE
            && stops_bounce(q.CandidateInstanceContributionToHitGroupIndex(), q.CandidateGeometryIndex(),
                            q.CandidatePrimitiveIndex(), q.CandidateTriangleBarycentrics()))
        {
            q.CommitNonOpaqueTriangleHit();
        }
    }
    if (q.CommittedStatus() != COMMITTED_TRIANGLE_HIT) return false;
    hit.t = q.CommittedRayT();
    hit.instance = q.CommittedInstanceIndex();
    hit.id = q.CommittedInstanceID();
    hit.geometry = q.CommittedGeometryIndex();
    hit.primitive = q.CommittedPrimitiveIndex();
    hit.contribution = q.CommittedInstanceContributionToHitGroupIndex();
    hit.bary = q.CommittedTriangleBarycentrics();
    hit.to_object = q.CommittedWorldToObject3x4();
    return true;
}

bool struck(float3 from, float3 dir, out Strike hit)
{
    hit = (Strike)0;
    float radius = near_radius();
    float near_end = min(leaves_sphere(from, dir, radius), reach);
    if (near_end > 0.0f && struck_in(near_scene, from, dir, 0.0f, near_end, hit)) return true;
    if (!has(F_FAR)) return false;
    float far_start = leaves_sphere(from, dir, radius * FAR_FROM);
    hit.far = far_start < reach && struck_in(far_scene, from, dir, far_start, reach, hit);
    return hit.far;
}

// Whether nothing solid stands between: the sun's and the lamps' rays.
bool open_in(RaytracingAccelerationStructure scene, uint mask, float3 from, float3 dir, float start, float end)
{
    RayDesc ray = { from, start, dir, end };
    RayQuery<RAY_FLAG_SKIP_PROCEDURAL_PRIMITIVES | RAY_FLAG_ACCEPT_FIRST_HIT_AND_END_SEARCH> q;
    q.TraceRayInline(scene, has(F_SCENE) ? RAY_FLAG_NONE : RAY_FLAG_CULL_NON_OPAQUE, mask, ray);
    while (q.Proceed())
    {
        if (q.CandidateType() != CANDIDATE_NON_OPAQUE_TRIANGLE) continue;
        uint r = record_of(q.CandidateInstanceContributionToHitGroupIndex(), q.CandidateGeometryIndex());
        if (!there(r)) continue;
        uint kinds = record_1(r, 0u);
        bool whole = (kinds & 7u) == 3u;
        if (!whole && ((kinds & 512u) != 0u || (!q.CandidateTriangleFrontFace() && (kinds & 256u) == 0u))) continue;
        if (solid(r, kinds, q.CandidatePrimitiveIndex(), q.CandidateTriangleBarycentrics(), whole)) q.CommitNonOpaqueTriangleHit();
    }
    return q.CommittedStatus() != COMMITTED_TRIANGLE_HIT;
}

bool sees_sun(float3 from)
{
    float radius = near_radius();
    float near_end = min(leaves_sphere(from, to_sun, radius), SUN_REACH);
    if (near_end > 0.03f && !open_in(near_scene, SUN_NEAR, from, to_sun, 0.03f, near_end)) return false;
    float far_start = max(leaves_sphere(from, to_sun, radius), 0.03f);
    return !has(F_FAR) || far_start >= SUN_REACH || open_in(far_scene, SUN_FAR, from, to_sun, far_start, SUN_REACH);
}

// The struck triangle's normal, towards the ray's start (README.md "The hit triangle's positions").
bool strike_normal(Strike hit, float3 dir, out float3 n)
{
    n = -dir;
    uint at = hit.far ? far_instances.Load(4u * hit.instance) : near_instances.Load(4u * hit.instance);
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

// ---- The base colour ----

uint material_1(uint at) { return materials.Load(past(7u) + at); }

float  material_f(uint at) { return asfloat(material_1(at)); }
float2 material_f2(uint at) { return asfloat(materials.Load2(past(7u) + at)); }
float3 material_f3(uint at) { return asfloat(materials.Load3(past(7u) + at)); }
float4 material_f4(uint at) { return asfloat(materials.Load4(past(7u) + at)); }

// What the material of a strike is read with.
struct Material
{
    uint data;           // its two data, in `materials`
    uint more;
    uint vertices;
    uint3 corners;
    float2 bary;
    float level;         // the title's level for a ray's texture
    uint palette;        // past LAST_SLOT: none
    uint row;
};
static const uint DATA_BYTES = 128u;  // as far as any class here reads
static const uint MORE_BYTES = 480u;

// The palette's colour at a place in the triangle: a row of a texture of one row of texels, the instance's own or the
// material's, and in it the texel the vertices name.
float3 tint_of(Material m, bool second)
{
    Texture1D<float4> tex = ResourceDescriptorHeap[NonUniformResourceIndex(m.palette)];
    uint width;
    tex.GetDimensions(width);
    if (width == 0u) return 1.0f;
    // (The width's low three bits, less one, say how many rows share 256 texels.)
    uint w = (((width - 1u) & 3u) | ((((width - 1u) >> 2u) & 16383u) << 2u)) + 1u;
    uint rows = w >> ((8u - (w & 7u)) & 31u);
    uint first = min(m.row + (second ? 1u : 0u), max(rows, 1u) - 1u) * (256u >> (w & 7u));
    uint3 texel = first + bytes_at(m.vertices, m.corners, second ? PAINT : COLOURS, second ? 24u : 16u);
    return tex.Load(int2(texel.x, 0)).xyz * (1.0f - m.bary.x - m.bary.y) + tex.Load(int2(texel.y, 0)).xyz * m.bary.x
         + tex.Load(int2(texel.z, 0)).xyz * m.bary.y;
}

// The texel of the texture that the byte `at` of the material's data names. `bad`: it names none.
float4 texel_of(Material m, uint at, float2 uv, float level, inout bool bad)
{
    uint image = material_1(m.data + at) & 0x07FFFFFFu;
    if (image > LAST_SLOT)
    {
        bad = true;
        return 0.0f;
    }
    Texture2D<float4> tex = ResourceDescriptorHeap[NonUniformResourceIndex(image)];
    return tex.SampleLevel(s_wrap, finite(float3(uv, 0.0f)) ? uv : 0.0f, level);
}

// The coordinates that the byte `at` of the second data chooses.
float2 uv_by(Material m, uint at) { return uv_at(m.vertices, m.corners, m.bary, material_f(m.more + at) == 1.0f ? FIRST_UV : SECOND_UV); }

// The four places a further layer has, in bytes: its texture, its coordinates' word, its mask's texture, that one's coordinates'.
uint4 layer_of(uint word) { return 4u * ((word >> uint4(0u, 8u, 16u, 24u)) & 255u); }

// A layer's colour, with its alpha: `at.x` its texture, `at.y` its coordinates' word; how much of the palette it takes stands
// before that, and which of two rows at `which`.
float4 layer_colour(Material m, uint2 at, uint which, bool scaled, inout bool bad)
{
    float2 uv = uv_by(m, at.y);
    float level = m.level;
    if (scaled)
    {
        // (Its two scales are one vector, which does not go over an edge of 16 bytes.)
        float2 scale = material_f2(m.more + at.y + (((at.y + 4u) & 15u) == 12u ? 8u : 4u));
        uv = float2(scale.x * uv.x, 1.0f - scale.y * (1.0f - uv.y));
        level += log2(clamp(max(abs(scale.x), abs(scale.y)), 1.0f, 1024.0f));
    }
    float4 colour = texel_of(m, at.x, uv, level, bad);
    if (m.palette <= LAST_SLOT)
    {
        float share = saturate(material_f(m.more + at.y - 4u));
        if (share > 0.0f) colour.xyz *= lerp(1.0f, tint_of(m, material_f(m.more + which) >= 1.1f), share);
    }
    return colour;
}

// A class of layers: the two neighbours of them that the vertices' paint lies between, the upper one by the paint and its mask,
// as the title's hit programs mix them. `own`: the instance's own share of the paint.
float3 layered_colour(Material m, uint4 known_, float own, inout bool bad)
{
    uint above = (known_.x >> 23u) & 3u;
    uint4 last = layer_of(known_[above]);
    float3 spread = material_f3(m.more + ((last.w + 23u) & ~15u) + 20u);
    float scale = own + spread.x < 1.0f ? own : min(spread.y, 3.0f * own);
    float painted = dot(float3(bytes_at(m.vertices, m.corners, PAINT, 0u)), float3(1.0f - m.bary.x - m.bary.y, m.bary)) * (1.0f / 255.0f);
    float way = (above == 1u ? saturate(painted) : saturate(painted * scale + spread.z)) * float(above);
    uint below = min(uint(way), above - 1u);

    uint4 upper = layer_of(known_[below + 1u]);
    uint at = m.more + ((upper.w + 23u) & ~15u);
    float4 weights = material_f4(at);
    float2 shape = material_f2(at + 16u);
    if (shape.y == 1.0f && own < 1.0f) weights.z = own;
    float high = dot(texel_of(m, upper.z, uv_by(m, upper.w), m.level, bad), weights);
    high = material_f(m.more + upper.w + 4u) != 0.0f ? 1.0f - high : high;
    float share = saturate(saturate(way - float(below)) * (1.0f + high));
    share = saturate(share / max(0.01f, lerp(1.0f / max(0.001f, shape.x * shape.x), 1.0f, share)));
    if (above == 1u) share = saturate(share * scale + spread.z);

    float4 over = layer_colour(m, upper.xy, upper.w - 8u, true, bad);
    if (material_1(m.more + 4u * ((known_.x >> 16u) & 127u)) == 0u) share *= over.w;
    float3 under;
    if (below == 0u)
    {
        uint first = 4u * ((known_.x >> 9u) & 127u);
        under = layer_colour(m, uint2(0u, first), layer_of(known_.y).y - 20u, false, bad).xyz;
    }
    else
    {
        uint4 lower = layer_of(known_[below]);
        under = layer_colour(m, lower.xy, lower.w - 8u, true, bad).xyz;
    }
    return lerp(under, over.xyz, share);
}

// The ground's own map of its colours, which the instance's row names: one texture over 512 m, or 4 x 4 of 128 m each.
float3 ground_colour(uint row, float3 at, float wide, inout bool bad)
{
    bad = true;
    if (!has(F_WORLD) || row + 68u > bytes_b.x) return 0.0f;
    uint map = rows_68.Load(past(10u) + row + 56u);
    if (bytes_a.y < 364u || map > bytes_a.y - 364u || (map & 3u) != 0u) return 0.0f;
    float2 place_ = (at - world_origin()).xy - material_f2(map + 48u);
    uint count = material_1(map + 360u);
    uint2 square = uint2(max(place_, 0.0f) * (1.0f / 64.0f));
    uint i = min(min(count, ((square.y << 1u) & ~3u) + (square.x >> 1u)), 15u);
    uint image = material_1(map + 64u + 4u * i) & 0x07FFFFFFu;
    if (image > LAST_SLOT) return 0.0f;
    float side = count == 0u ? 512.0f : 128.0f;
    float2 uv = count == 0u ? float2(place_.x, 512.0f - place_.y) / 512.0f : frac(float2(place_.x, 512.0f - place_.y) / 128.0f);
    Texture2D<float4> tex = ResourceDescriptorHeap[NonUniformResourceIndex(image)];
    uint2 size_;
    tex.GetDimensions(size_.x, size_.y);
    float3 colour = tex.SampleLevel(s_linear, uv, log2(max(wide * float(size_.x) / side, 1.0f))).xyz;
    // (Nothing at all: the texture is not in memory.)
    bad = !finite(colour) || !(most(colour) > 0.0f);
    return colour;
}

float3 base_colour(Strike hit, float3 at, float facing, bool counts_it, inout uint n[N_WORDS])
{
    uint r = record_of(hit.contribution, hit.geometry);
    if (!has(F_COLOUR) || !there(r))
    {
        n[N_NO_RECORD] += 1u;
        return other_albedo;
    }
    uint3 head = records.Load3(past(6u) + RECORD * r);
    uint bin = head.x >> 22u;
    uint4 known_ = known[bin];
    uint matrix_at = (known_.x >> 3u) & 63u;
    if (matrix_at == 0u)
    {
        n[N_CLASS] += 1u;
        if (counts_it) counts.InterlockedAdd(4u * (N_WORDS + bin), 1u);
        return other_albedo;
    }
    // (The title's hit programs go by a record only where it is of the set that the frame's constants name: 32738648a576fea0.)
    if (head.z != record_set.Load(past(15u) + 1808u))
    {
        n[N_STALE] += 1u;
        return other_albedo;
    }
    uint row = ((hit.id >> 10u) & 8191u) * 68u;
    float wide = 2.0f * hit.t * cone;
    bool ground = (known_.x & (1u << 30u)) != 0u;
    bool layers = (known_.x & (3u << 23u)) != 0u;
    bool bad = false;
    float3 colour = 0.0f;
    [branch] if (ground)
    {
        colour = ground_colour(row, at, wide / max(facing, 0.05f), bad);
    }
    else
    {
        Material m;
        uint2 streams = record_2(r, 12u) & 0x07FFFFFFu;
        m.data = record_1(r, 64u);
        m.more = record_1(r, 96u);
        uint more_bytes = layers ? MORE_BYTES : max(4u * matrix_at, 16u);
        if (any(streams > LAST_SLOT) || ((m.data | m.more) & 3u) != 0u || bytes_a.y < MORE_BYTES
            || m.data > bytes_a.y - DATA_BYTES || m.more > bytes_a.y - more_bytes)
        {
            n[N_BAD] += 1u;
            return other_albedo;
        }
        m.vertices = streams.y;
        m.corners = corners_of(streams.x, hit.primitive, (head.y & 64u) != 0u);
        m.bary = hit.bary;
        uint4 behind = 0u;
        bool row_there = row + 68u <= bytes_b.x;
        if (row_there)
        {
            uint second = rows_68.Load(past(10u) + row + 20u) * 48u;
            row_there = second + 48u <= bytes_b.y;
            if (row_there) behind = rows_48.Load4(past(11u) + second);
        }
        // The title's level for a ray's texture, with our ray's width: it is as wide as what it stands for.
        m.level = max(0.0f, 7.0f + log2(max(wide, 1e-6f))) - log2(max(facing, 0.05f));
        m.level = min(m.level, max(0.0f, float(head.y >> 28u) - 5.0f));
        uint palette_at = known_.x & 7u;
        m.palette = palette_at != 0u ? material_1(m.data + 4u * palette_at) & 0x07FFFFFFu : 0xFFFFFFFFu;
        // (A batch's own row is not read here: its first.)
        float named = 0.0f;
        if (palette_at != 0u && (known_.x & (1u << 28u)) == 0u)
        {
            named = material_f(m.more);
            uint own = (behind.x & 0xFFFFu) * 8u;
            if (row_there && own + 8u <= bytes_b.z)
            {
                float its = asfloat(palette_rows.Load(past(12u) + own));
                named = its >= 0.0f ? its : named;
            }
        }
        m.row = uint(clamp(named, 0.0f, 65535.0f));
        [branch] if (layers)
        {
            uint short_row = (behind.w >> 16u) * 32u;
            float own = 1.0f;
            if (row_there && short_row + 32u <= bytes_c.w) own = float(rows_32.Load(past_own(3u) + short_row) >> 24u) * (1.0f / 255.0f);
            colour = layered_colour(m, known_, own, bad);
        }
        else
        {
            float2 uv = uv_at(m.vertices, m.corners, m.bary, FIRST_UV);
            float matrix_ = matrix_at >= 2u ? material_f(m.more + 4u * (matrix_at - 2u)) : -1.0f;
            if (matrix_ >= 0.0f && matrix_ < 4.0f && row_there)
            {
                uint first = (behind.y >> 16u) * 96u + uint(matrix_) * 12u;
                if (first + 60u <= bytes_b.w)
                {
                    float3 u = asfloat(matrices.Load3(past(13u) + first));
                    float3 v = asfloat(matrices.Load3(past(13u) + first + 48u));
                    uv = float2(dot(u, float3(uv, 1.0f)), dot(v, float3(uv, 1.0f)));
                }
            }
            colour = texel_of(m, 4u * ((known_.x >> 25u) & 7u), uv, m.level, bad).xyz;
            if (m.palette <= LAST_SLOT) colour *= tint_of(m, false);
        }
    }
    if (bad || !finite(colour))
    {
        n[N_BAD] += 1u;
        return other_albedo;
    }
    n[N_COLOUR] += 1u;
    if (ground) n[N_GROUND] += 1u;
    if (layers) n[N_LAYERED] += 1u;
    return clamp(colour, 0.02f, 0.9f);
}

// ---- The lamps ----

static const uint LAMP_BYTES = 92u;
static const uint CELL_BYTES = 20u;

float half_low(uint w) { return f16tof32(w & 0xFFFFu); }
float half_high(uint w) { return f16tof32(w >> 16u); }
float squared(float v) { return v * v; }
// The title's edge of a cone, from the share of its width.
float cone_edge(float s) { return s * (squared(s * s) * (3.0f - 2.0f * s * s) + s * (1.0f - s)); }

// The room a strike is in, as its instance's row tells: the title lets a lamp of another room in only through its shadows.
static const uint ROOM_ANY = 8189u;
struct Room
{
    uint number;
    float inside;      // 0: outside
    float fade;
};

Room room_of(Strike hit)
{
    Room room = { ROOM_ANY, 0.0f, 0.0f };
    uint row = ((hit.id >> 10u) & 8191u) * 68u;
    if (row + 68u > bytes_b.x) return room;
    float3 first = asfloat(rows_68.Load3(past(10u) + row));
    uint named = rows_68.Load(past(10u) + row + 52u);
    uint r = record_of(hit.contribution, hit.geometry);
    room.inside = saturate(first.x);
    room.fade = saturate(first.z);
    if (there(r) && (record_1(r, 4u) & 1024u) != 0u && first.z > 0.0f) return room;
    // (What stands in a doorway is of both its sides, which a plane of the doorway's parts: that is not read here.)
    if ((named & 0x80000000u) == 0u) room.number = named & 8191u;
    return room;
}

// What a strike asks its lamps with.
struct Asks
{
    float3 at;
    float3 n;
    float wide;        // the square of the ray's half width there: a lamp nearer than that is not told from one that far
    Room room;
    bool rooms_fade;
};

// The light of a lamp of the title's list about the camera (records of 512 bytes; d43289c11944a7a1), nothing between them; the
// way to it and how far. Its kinds: 0 a sphere, 1 a cone, 2 a tube, 3 a panel. Left out: the picture before a lamp.
float3 near_light(uint lamp, Asks q, out float3 dir, out float apart, out float size_)
{
    uint base = past_own(1u) + (lamp << 9u);
    dir = q.n;
    apart = 0.0f;
    size_ = 0.0f;
    uint4 a = near_lamps.Load4(base);
    float3 d = asfloat(a.xyz) - q.at;
    float to_centre = dot(d, d);
    uint4 b = near_lamps.Load4(base + 16u);
    uint4 c = near_lamps.Load4(base + 32u);
    uint kind = b.z >> 30u;
    float2 extent = float2(half_low(c.w), half_high(c.w));
    float3 axis = float3(half_low(b.y), half_high(b.y), half_low(b.z));
    axis *= rsqrt(max(dot(axis, axis), 1e-12f));
    if (kind == 2u) d += axis * (extent.y * clamp(-dot(d, axis) / max(extent.y, 1e-4f), -0.5f, 0.5f));
    float dd = dot(d, d);
    float edge = saturate(1.0f - squared(half_low(a.w) * (kind == 2u ? dd : to_centre)));
    if (!(edge > 0.0f) || (b.z & (1u << 17u)) != 0u) return 0.0f;
    apart = sqrt(dd);
    dir = d / max(apart, 1e-6f);
    size_ = kind == 3u ? 0.0f : extent.x;
    float facing = dot(q.n, dir);
    if (!(facing > 0.0f)) return 0.0f;

    // Which rooms it lights.
    uint2 last = near_lamps.Load2(base + 104u);
    uint its = last.x >> 16u;
    bool of_any = its == 8191u || its == ROOM_ANY || its == 0u;
    if (its != q.room.number && !(q.room.number == ROOM_ANY && of_any))
    {
        bool shadows = ((b.x >> 9u) & 511u) != 511u && (last.y & (1u << 25u)) == 0u && (near_lamps.Load(base + 96u) >> 24u) >= 253u;
        if (!shadows) return 0.0f;
    }
    float share = 1.0f;
    if (q.rooms_fade) share = (b.z & (1u << 23u)) != 0u ? 1.0f - q.room.fade : (b.z & (1u << 22u)) != 0u ? q.room.fade : 1.0f;
    if ((b.z & (1u << 20u)) != 0u) share *= q.room.inside;
    if ((b.z & (1u << 21u)) != 0u) share *= 1.0f - q.room.inside;

    uint4 e = near_lamps.Load4(base + 48u);
    if ((b.z & (1u << 24u)) != 0u)
    {
        uint planes = min(e.w >> 24u, 8u);
        float before = 1.0f;
        float3 from_it = q.at - asfloat(a.xyz);
        for (uint i = 0u; i < planes; ++i)
        {
            float4 plane = asfloat(near_lamps.Load4(base + 160u + 32u * i));
            before *= squared(saturate(dot(plane.xyz, from_it) + plane.w));
        }
        share *= (b.z & (1u << 27u)) != 0u ? 1.0f - before : before;
    }
    share *= saturate(half_low(e.w) * dd + asfloat(e.z)) * f16tof32((b.x >> 17u) & 0x7FE0u) * edge * edge;
    if (!(share > 0.0f)) return 0.0f;

    float over = extent.x * extent.x;
    [branch] if (kind == 1u)
    {
        // A beam begins a little before its lamp, and as wide as its glass.
        uint4 f = near_lamps.Load4(base + 64u);
        uint glass = near_lamps.Load(base + 92u);
        float along = -dot(axis, d);
        float across = length(d + axis * along);
        float s = saturate(max(along - half_high(glass), 0.0f) * half_low(glass));
        float grown = lerp(half_high(f.y), half_low(f.y), s * s * (3.0f - 2.0f * s));
        float outside = saturate(across * grown);
        share *= 1.0f - outside * outside * (3.0f - 2.0f * outside);
        share *= cone_edge(saturate(-dot(axis, dir) * half_low(b.w) + half_high(b.w)));
        float3 shifted = d + axis * (float(f.x >> 24u) * (1.0f / 255.0f));
        dd = dot(shifted, shifted);
    }
    else if (kind == 3u)
    {
        // The solid angle of the panel, and what its sides hold back.
        float before = -dot(axis, d);
        if (!(before > 0.0f)) return 0.0f;
        float3 along = float3(half_low(c.x), half_high(c.x), half_low(c.y));
        along *= rsqrt(max(dot(along, along), 1e-12f));
        float3 up = cross(axis, along);
        float2 on_it = float2(-dot(d, along), -dot(d, up));
        float2 side = select(on_it >= 0.0f, 1.0f, -1.0f);
        float3 x = -d - along * (side.x * extent.x) - up * on_it.y;
        float3 y = -d - up * (side.y * extent.y) - along * on_it.x;
        float2 held = -side * float2(dot(x, along), dot(y, up)) * rsqrt(max(float2(dot(x, x), dot(y, y)), 1e-12f));
        held = saturate(held * float2(half_low(b.w), half_low(c.z)) + float2(half_high(b.w), half_high(c.z)));
        share *= held.x * held.x * (3.0f - 2.0f * held.x) * held.y * held.y * (3.0f - 2.0f * held.y);
        float area = 4.0f * extent.x * extent.y;
        over = area * (before / max(apart, 1e-6f)) / PI;
        dd += area / TWO_PI - extent.x * extent.x;
    }
    uint named = 16u * (b.x & 511u);
    if (named + 16u > bytes_c.z) return 0.0f;
    float4 colour = asfloat(lamp_colours.Load4(past_own(2u) + named));
    float3 light = colour.xyz * (colour.w * asfloat(near_lamps.Load(base + 88u)) * share * facing * over
                                 / max(dd + extent.x * extent.x + q.wide, 1e-4f));
    return finite(light) ? max(light, 0.0f) : 0.0f;
}

// A lamp of the grid's likewise.
float3 lamp_light(uint lamp, Asks q, out float3 dir, out float apart)
{
    uint base = past(8u) + LAMP_BYTES * lamp;
    float4 a = asfloat(lamps.Load4(base));
    float3 along = asfloat(lamps.Load3(base + 16u));
    float4 c = asfloat(lamps.Load4(base + 44u));       // the cone's cosine, _, one over its width, the strength
    float4 plane = asfloat(lamps.Load4(base + 64u));
    uint rgb = lamps.Load(base + 80u);
    float3 d = a.xyz - q.at;
    float dd = dot(d, d);
    apart = sqrt(dd);
    dir = d / max(apart, 1e-6f);
    float edge = saturate(1.0f - squared(dd / max(a.w * a.w, 1e-6f)));
    float spot = cone_edge(saturate((saturate(-dot(along, dir)) - c.x) * c.z));
    float behind = any(plane.xyz != 0.0f) ? saturate(plane.w - dot(plane.xyz, d)) : 1.0f;
    float3 colour = float3(rgb & 255u, (rgb >> 8u) & 255u, (rgb >> 16u) & 255u) * (1.0f / 255.0f);
    float3 light = colour * (c.w * edge * edge * spot * behind * behind * max(dot(q.n, dir), 0.0f) / (dd + 0.01f + q.wide));
    return finite(light) ? max(light, 0.0f) : 0.0f;
}

// One lamp of those asked, drawn by the light it would give.
struct Drawn
{
    float total;
    float of_it;
    float3 light;
    float3 way;
    float end;
};

void draws(inout Drawn one, float3 light, float3 way, float end, inout uint state)
{
    float weight = luma(light);
    if (!(weight > 0.0f)) return;
    one.total += weight;
    if (next(state) * one.total < weight)
    {
        one.of_it = weight;
        one.light = light;
        one.way = way;
        one.end = end;
    }
}

// The lamps about the camera: the first cell in six boxes about it that the place lies in has eight words, a bit for each lamp.
void near_ones(Asks q, inout Drawn one, inout uint state, inout uint counted_[N_WORDS])
{
    float3 d = q.at - asfloat(ic_consts.Load3(past(2u) + 1756u));
    float away = max(abs(d.x), max(abs(d.y), abs(d.z)));
    float2 sizes = float2(ic_1(1784u), ic_1(1792u));
    uint side = ic_consts.Load(past(2u) + 1772u);
    float level = floor(max(log2(max(away * sizes.y, 1e-6f)), 0.0f));
    if (!(level < 6.0f) || !(sizes.x > 0.0f) || side == 0u || side > 256u) return;
    float3 in_it = d / (0.03125f * sizes.x * exp2(level)) * 0.5f + 0.5f;
    if (any(in_it < 0.0f) || any(in_it >= 1.0f)) return;
    uint3 cell = min(uint3(in_it * float(side)), side - 1u);
    uint at = (((side * uint(level) + cell.x) * side + cell.y) * side + cell.z) * 32u;
    if (at + 32u > bytes_c.x) return;
    uint first = near_cells.Load(past_own(0u) + at);
    if ((first & ~0x80u) == 0u) return;
    counted_[N_NEAR_CELL] += 1u;
    for (uint i = 0u; i < 8u; ++i)
    {
        // (The first word: which of the others have a bit set, and the first 24 lamps.)
        uint bits = i == 0u ? first & ~255u : (first & (1u << (i - 1u))) != 0u ? near_cells.Load(past_own(0u) + at + 4u * i) : 0u;
        while (bits != 0u)
        {
            uint lamp = 32u * i + firstbitlow(bits) - 8u;
            bits &= bits - 1u;
            if (((lamp + 1u) << 9u) > bytes_c.y) break;
            counted_[N_ASKED] += 1u;
            float3 way;
            float apart, size_;
            float3 light = near_light(lamp, q, way, apart, size_);
            draws(one, light, way, apart - max(size_, 0.1f), state);
        }
    }
}

// The grid's: 16 m wide cells about the camera, which stand still in the world.
void grid_ones(Asks q, inout Drawn one, inout uint state, inout uint counted_[N_WORDS])
{
    float3 origin = world_origin();
    float2 side = (q.at.xy - 8.0f - origin.xy) + 16.0f * trunc(origin.xy * 0.0625f);
    int3 cell = int3(15 + int2(ceil(side * 0.0625f)), 1 + int(ceil((q.at.z - origin.z) * 0.0625f)));
    if (any(cell < 0) || any(cell >= int3(30, 30, 15))) return;
    uint base = uint(cell.x + 30 * cell.y + 900 * cell.z) * CELL_BYTES;
    if (base + CELL_BYTES > bytes_a.w) return;
    uint there_ = min(lamp_cells.Load(past(9u) + base + 16u), 8u);
    if (there_ == 0u) return;
    counted_[N_LAMPED] += 1u;
    uint4 names = lamp_cells.Load4(past(9u) + base);
    for (uint i = 0u; i < there_; ++i)
    {
        uint lamp = (names[i >> 1u] >> (16u * (i & 1u))) & 2047u;
        if (LAMP_BYTES * (lamp + 1u) > bytes_a.z) continue;
        counted_[N_ASKED] += 1u;
        float3 way;
        float apart;
        float3 light = lamp_light(lamp, q, way, apart);
        draws(one, light, way, apart - 0.1f, state);
    }
}

// One lamp drawn by its light, over the odds it was drawn at. (Its own housing does not shade it: the last 10 cm are left out,
// as the title leaves out some.)
float3 lamps_at(Strike hit, float3 at, float3 n, inout uint state, inout uint counted_[N_WORDS])
{
    // (What the title has for all lamps at its hits: 0 leaves them out.)
    float of_all = ic_1(1788u);
    if (!finite(of_all) || !(of_all > 0.0f)) return 0.0f;
    uint frame_bits = record_set.Load(past(15u) + 1804u);
    Asks q;
    q.at = at;
    q.n = n;
    q.wide = squared(cone * hit.t);
    q.room = room_of(hit);
    q.rooms_fade = (frame_bits & (1u << 21u)) != 0u;
    Drawn one = (Drawn)0;
    if (has(F_NEAR_LAMPS)) near_ones(q, one, state, counted_);
    if (has(F_LAMPS) && has(F_WORLD) && (frame_bits & 16u) != 0u && !(q.room.inside > 0.0f)) grid_ones(q, one, state, counted_);
    if (!(one.total > 0.0f)) return 0.0f;
    counted_[N_LAMPS] += 1u;
    float edge = leaves_sphere(at, one.way, near_radius());
    bool open = edge <= 0.03f || open_in(near_scene, LAMP_MASK, at, one.way, 0.03f, min(max(one.end, 0.031f), edge));
    if (!open) return 0.0f;
    counted_[N_LAMP] += 1u;
    return one.light * (of_all * one.total / max(one.of_it, 1e-20f));
}

[numthreads(8, 8, 1)]
void main(uint3 id : SV_DispatchThreadID)
{
    uint2 block = id.xy;
    if (any(block >= blocks)) return;
    uint n[N_WORDS] = (uint[N_WORDS])0;
    uint index = block_index(block);
    Camera cam = the_camera();
    Point p = point_of(block, cam.rays);
    Sequence s = sequence(block);
    uint state = stream(block, 3u);
    if (p.z > 0.0f) n[N_BLOCKS] += 1u;
    for (uint i = 0u; i < RAYS; ++i)
    {
        Struck out_ = (Struck)0;
        out_.normal = float3(0.0f, 0.0f, 1.0f);
        float3 dir = p.z > 0.0f ? over_hemisphere(p.ns, drawn(s, i)) : 0.0f;
        [branch] if (p.z > 0.0f && dot(dir, p.ng) > 0.0f)
        {
            n[N_RAYS] += 1u;
            float3 from = start_of(p);
            Strike hit;
            [branch] if (struck(from, dir, hit))
            {
                n[hit.far ? N_FAR : N_NEAR] += 1u;
                if (hit.t < CLOSE) n[N_CLOSE] += 1u;
                if (hit.t < WITHIN) n[N_WITHIN] += 1u;
                out_.kind = STRUCK;
                out_.at = from + dir * hit.t;
                strike_normal(hit, dir, out_.normal);
                out_.albedo = base_colour(hit, out_.at, abs(dot(out_.normal, dir)), counts_here(block), n);
                float3 off = out_.at + out_.normal * max(0.05f, 0.0018f * length(out_.at));
                float facing = dot(out_.normal, to_sun);
                if (has(F_SUN) && facing > 0.0f && sees_sun(off))
                {
                    n[N_SUN] += 1u;
                    out_.direct += sun * facing;
                }
                if (has(F_LAMPS) || has(F_NEAR_LAMPS)) out_.lamp = lamps_at(hit, off, out_.normal, state, n);
            }
            else
            {
                n[N_SKY] += 1u;
                out_.kind = STRUCK_SKY;
                out_.at = dir;
                out_.normal = dir;
            }
        }
        put_struck(strike_at(index, i), out_);
    }
    [branch] if (counts_here(block)) counted(n);
}
