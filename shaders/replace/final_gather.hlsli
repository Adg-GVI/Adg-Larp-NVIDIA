// The title's final gather, without a draw of its own for each pixel (C3LIGHT; docs/topics/bounced-light.md "The gather's draws").
// 2dc364df5d3278b8 (CS_FinalGather_0_1_1_0) and 940c2635dc1312f4 (CS_FinalGather_1_1_1_0: with the light that comes through thin
// things) are this one text; GATHER_THIN tells them apart.
//
// GPL-3.0-or-later: after Tequila's readable versions of both programs (Ememas07), with their guards against values that are not
// finite. Their promoted views and paired groups are left out: every view is taken from the title's tables here, and a group is
// the title's own.
//
// What it does: a pixel's light comes from the probes in the four cells round it, up to four a cell. The title shifts the place a
// pixel looks from by a draw from a table of 128 x 128 x 8, keeps four of the probes by dice, and takes one of those, by dice again,
// for the shine. That is eight draws a pixel for ever: a grain that stands still, which no memory can average. Here:
// - GATHER_BLEND 1: the shine is the mean of the four kept probes by their weights, as the matte light always was;
// - GATHER_TENT  1: a probe's weight falls to 0 where its cell leaves the four, so that no probe comes or goes at a step;
// - GATHER_KEEP  1: the four kept are the four of the greatest weight;
// - GATHER_SHIFT 2: the shift is the same for all pixels and another each frame, GATHER_REACH of the title's far (0: no shift).
// The title's own values are 0, 0, 0 and 1: the light is then the translation's.
// One probe is still picked by the title's dice: for the age and nearness beside the light, for the half-size word, and where none
// of the four has a weight.
//
// Interface (the translation's):
// - b0 space0: user data; ud[1].x and ud[1].y the two tables, ud[1].z the first group's number;
// - t252 space1: the tables' words; t253 space1: the byte shifts of raw views; s0, s1 space0: the title's samplers.

#ifndef GATHER_BLEND
#define GATHER_BLEND 1
#endif
#ifndef GATHER_TENT
#define GATHER_TENT 1
#endif
#ifndef GATHER_KEEP
#define GATHER_KEEP 1
#endif
#ifndef GATHER_SHIFT
#define GATHER_SHIFT 2
#endif
#ifndef GATHER_REACH
#define GATHER_REACH 0.25f
#endif

cbuffer UserData : register(b0, space0)
{
    uint4 ud[2];
};

ByteAddressBuffer t_tables : register(t252, space1);
ByteAddressBuffer t_shifts : register(t253, space1);

SamplerState s0 : register(s0, space0);
SamplerState s1 : register(s1, space0);

// The view heap's slots (`crate::descriptor::host::title_end` in larp-gpu, whose test
// `c3light_a_replacement_s_heap_slots_are_the_host_s` reads them here).
static const uint NULL_SLOT = 999999u;
static const uint HEAP_VIEW_SLOT = 606783u;
static const uint SHIFT_MAX_SLOT = 2097151u;
static const uint RAW_MAX_OFFSET = 2147483584u;
static const uint BUF_MAX_INDEX = 134217727u;

static const float INV_PI = 0.318309873f;
static const float THREE_BY_PI = 0.954929531f;

// ---- The views of the title's tables, by the byte of their entry ----

uint table_word(uint table, uint entry)
{
    return t_tables.Load(((table + entry) >> 5u) << 2u);
}

ByteAddressBuffer constants(uint table, uint entry, out uint at)
{
    const uint w = table_word(table, entry);
    const bool placed = (w >> 31u) != 0u;
    at = placed ? (w << 4u) : 0u;
    ByteAddressBuffer view = ResourceDescriptorHeap[min(placed ? HEAP_VIEW_SLOT : w, NULL_SLOT)];
    return view;
}

ByteAddressBuffer raw_view(uint table, uint entry, out uint at)
{
    const uint w = table_word(table, entry);
    const bool placed = (w >> 31u) != 0u;
    const uint shift = t_shifts.Load(min(w, SHIFT_MAX_SLOT) << 2u);
    at = placed ? (w << 4u) : shift;
    ByteAddressBuffer view = ResourceDescriptorHeap[min(placed ? HEAP_VIEW_SLOT : w, NULL_SLOT)];
    return view;
}

Buffer<float4> typed_view(uint table, uint entry)
{
    Buffer<float4> view = ResourceDescriptorHeap[min(table_word(table, entry), NULL_SLOT)];
    return view;
}

Texture2D<float4> texture_view(uint table, uint entry)
{
    Texture2D<float4> view = ResourceDescriptorHeap[min(table_word(table, entry), NULL_SLOT)];
    return view;
}

RWTexture2D<float4> output_view(uint table, uint entry)
{
    RWTexture2D<float4> view = ResourceDescriptorHeap[min(table_word(table, entry), NULL_SLOT)];
    return view;
}

// A record's byte in a raw view that starts at `at`.
uint raw_off(uint at, uint off)
{
    return min(min(off, RAW_MAX_OFFSET) + at, RAW_MAX_OFFSET);
}

// ---- Numbers and packed words ----

float3 decode_oct24(float3 rgb)
{
    const uint3 n8 = uint3(255.0f * rgb);
    const uint n24 = n8.x | (n8.y << 8u) | (n8.z << 16u);
    const float2 e = mad(0.000488400517f, float2(n24 & 4095u, (n24 >> 12u) & 4095u), -1.0f);
    const float nz = 1.0f - abs(e.x) - abs(e.y);
    const float t = saturate(-nz);
    return normalize(float3(e + select(e >= 0.0f, -t, t), nz));
}

float3 decode_norm8x3(uint w)
{
    return normalize(mad(0.00784313772f, float3(w & 255u, (w >> 8u) & 255u, (w >> 16u) & 255u), -1.0f));
}

uint pack_rgb9e5(float3 rgb)
{
    const float3 c = min(max(rgb, 0.0f), 65408.0f);
    const uint e = (asuint(max(1.52587891e-05f, max(c.x, max(c.y, c.z)))) + 125845504u) & 2139095040u;
    const float bias = asfloat(e);
    return ((e << 4u) + 268435456u) | (asuint(bias + c.z) << 18u) | (asuint(bias + c.y) << 9u) | (asuint(bias + c.x) & 511u);
}

float3 unpack_rgb9e5(uint w)
{
    return float3(w & 511u, (w >> 9u) & 511u, (w >> 18u) & 511u) * asfloat(((w >> 27u) + 103u) << 23u);
}

float hash24_to_unit(uint seed)
{
    uint h = (seed & 16777215u) * 12616645u + 1013904223u;
    h ^= h >> 12u;
    h = (h & 16777215u) * 12616645u + 1289706101u;
    h ^= h >> 12u;
    h = (h & 16777215u) * 12616645u + 1640531513u;
    return (float)((h & 16777215u) ^ (h >> 12u)) * 5.96046448e-08f;
}

// Where turn `n` of steps of `by` / 2^32 stands, in [0, 1).
float even_turn(uint n, uint by)
{
    return (float)((n * by) >> 8u) * 5.96046448e-08f;
}

// x^e for x in [0, 1]; at 0 its limit, where exp2(e * log2(x)) is not a number.
float pow01(float x, float e)
{
    return (x > 0.0f) ? exp2(e * log2(x)) : ((e == 0.0f) ? 1.0f : 0.0f);
}

float3 safe_normalize(float3 v, float3 fallback)
{
    const float len2 = dot(v, v);
    return (len2 > 1e-12f) ? v * rsqrt(len2) : fallback;
}

// A light that is not finite is written as none: one such texel would spread over the picture by the memory and the bloom.
float3 finite_radiance(float3 c)
{
    const bool ok = all(isfinite(c));
    return ok ? min(max(c, 0.0f), 65504.0f) : float3(0.0f, 0.0f, 0.0f);
}

// ---- A probe's matte light ----

struct SHBasis
{
    float b0, b1, b2, b3, b4, b5, b6, b7, b8;
};

// A probe's record: 27 halves in 56 bytes.
float3 eval_probe_sh(ByteAddressBuffer shBuf, uint shAt, uint probe, SHBasis b)
{
    const uint off = probe * 56u;
    const uint4 u0 = shBuf.Load4(raw_off(shAt, off));
    const uint4 u1 = shBuf.Load4(raw_off(shAt, off + 16u));
    const uint4 u2 = shBuf.Load4(raw_off(shAt, off + 32u));
    const uint2 u3 = shBuf.Load2(raw_off(shAt, off + 48u));
    float3 acc = float3(f16tof32(u0.x), f16tof32(u0.x >> 16u), f16tof32(u0.y)) * b.b0;
    acc = mad(float3(f16tof32(u0.y >> 16u), f16tof32(u0.w >> 16u), f16tof32(u1.y >> 16u)), b.b1, acc);
    acc = mad(float3(f16tof32(u0.z), f16tof32(u0.z >> 16u), f16tof32(u0.w)), b.b2, acc);
    acc = mad(float3(f16tof32(u1.x), f16tof32(u1.x >> 16u), f16tof32(u1.y)), b.b3, acc);
    acc = mad(float3(f16tof32(u1.z), f16tof32(u1.z >> 16u), f16tof32(u1.w)), b.b4, acc);
    acc = mad(float3(f16tof32(u2.x), f16tof32(u2.x >> 16u), f16tof32(u2.y)), b.b5, acc);
    acc = mad(float3(f16tof32(u2.z), f16tof32(u2.z >> 16u), f16tof32(u2.w)), b.b6, acc);
    acc = mad(float3(f16tof32(u1.w >> 16u), f16tof32(u2.y >> 16u), f16tof32(u2.w >> 16u)), b.b7, acc);
    acc = mad(float3(f16tof32(u3.x), f16tof32(u3.x >> 16u), f16tof32(u3.y)), b.b8, acc);
    return max(0.0f, acc);
}

// ---- A probe's shine: 8 x 8 directions of the half-sphere pair round its normal, in an atlas ----

struct Lobe
{
    float3 dir; // the mirrored view
    float mip;
};

Lobe lobe_of(float3 viewDir, float3 n, float rough, float mipScale)
{
    Lobe l;
    l.dir = mad(n, -2.0f * dot(viewDir, n), viewDir);
    const float rSq = max(0.00100000005f, rough * rough);
    l.mip = min(2.0f, log2(mad(8.0f, max(0.0f, mad(mipScale, rSq, -0.125f)), 1.0f)));
    return l;
}

struct ProbeFrame
{
    float3 x, y, n;
    float2 tile; // its first texel in the atlas
};

ProbeFrame probe_frame(uint probe, uint packedNormal)
{
    ProbeFrame f;
    f.n = decode_norm8x3(packedNormal);
    const float s = (f.n.z >= 0.0f) ? 1.0f : -1.0f;
    const float inv = 1.0f / (f.n.z + s);
    const float a = f.n.y * inv;
    const float b = f.n.x * inv;
    const float ab = a * f.n.x;
    f.x = float3(mad(b, s * f.n.x, -1.0f), s * ab, s * f.n.x);
    f.y = float3(ab, mad(a, f.n.y, -s), f.n.y);
    f.tile = float2((float)((probe << 3u) & 2040u), (float)((probe >> 5u) & 134217720u));
    return f;
}

float3 probe_shine(Texture2D<float4> atlas, float2 atlasTexel, ProbeFrame f, Lobe l)
{
    const float lx = dot(l.dir, f.x);
    const float ly = dot(l.dir, f.y);
    const float lz = dot(l.dir, f.n);
    const float ax = abs(lx);
    const float ay = abs(ly);
    const float t = min(ax, ay) * (1.0f / (max(ax, ay) + 5.42101086e-20f));
    float p = mad(t, -0.0251390971f, 0.0419038832f);
    p = mad(p, t, 0.08817707f);
    p = mad(p, t, -0.247333735f);
    p = mad(p, t, 0.00615720171f);
    p = mad(p, t, 0.636226535f);
    const float phi = (ax < ay) ? mad(-p, t, 0.999995947f) : mad(p, t, 4.06758545e-06f);
    const float r = sqrt(saturate(1.0f - abs(lz)));
    const float v = r * phi;
    const float u = mad(r, -phi, r);
    const float eu = asfloat(asuint((lz < 0.0f) ? 1.0f - v : u) ^ (asuint(lx) & 0x80000000u));
    const float ev = asfloat(asuint((lz < 0.0f) ? 1.0f - u : v) ^ (asuint(ly) & 0x80000000u));

    // Half a texel of its level stays between a sample and the tile's edge. (The level is 2 at most, the next 3.)
    const float2 at = mad(float2(eu + ev, eu - ev), 0.5f, 0.5f) * 8.0f;
    const float mip = floor(l.mip);
    const float in0 = asfloat(0x3f000000u + ((uint)mip << 23u));
    const float in1 = in0 * 2.0f;
    const float3 c0 = atlas.SampleLevel(s0, (clamp(at, in0, 8.0f - in0) + f.tile) * atlasTexel, mip).xyz;
    const float3 c1 = atlas.SampleLevel(s0, (clamp(at, in1, 8.0f - in1) + f.tile) * atlasTexel, mip + 1.0f).xyz;
    return lerp(c0, c1, frac(l.mip));
}

[WaveSize(32)]
[numthreads(8, 4, 1)]
void main(uint3 gid : SV_GroupID, uint3 gtid : SV_GroupThreadID)
{
    const uint tab0 = ud[1].x;
    const uint tab1 = ud[1].y;
    const uint group = gid.x + ud[1].z;

    uint mainAt, camAt;
    ByteAddressBuffer cbMain = constants(tab1, 576u, mainAt);
    ByteAddressBuffer camBuf = raw_view(tab1, 96u, camAt);
    const float4 cam68 = asfloat(camBuf.Load4(camAt + 68u)); // the full size and 1 / it

    // ---- The pixel: a tile of the list, a group's 8 x 4 of it ----
    const float4 main496 = asfloat(cbMain.Load4(mainAt + 496u));
    const int maxLayers = asint(main496.y);
    const bool checkerboard = asuint(main496.z) != 0u;
    uint tileIdx = group >> (checkerboard ? 2u : 3u);
#if GATHER_THIN
    // (Its tiles are the list's second half.)
    tileIdx += (((uint)cam68.y + 15u) >> 4u) * (((uint)cam68.x + 15u) >> 4u);
#endif
    const uint tileWord = WaveReadLaneFirst(asuint(typed_view(tab1, 32u)[min(tileIdx, BUF_MAX_INDEX)].x));
    const uint localX = ((group << 3u) & 8u) + gtid.x;
    const uint localY = ((group & (checkerboard ? 2u : 6u)) << 1u) + gtid.y;
    const uint2 pix = uint2((tileWord & 65535u) + localX,
                            (tileWord >> 16u) + (checkerboard ? ((tileWord + localX) & 1u) + (localY << 1u) : localY));
    const float4 screen = asfloat(cbMain.Load4(mainAt + 16u));
    if (((float)pix.x > screen.x - 1.0f) || ((float)pix.y > screen.y - 1.0f))
    {
        return;
    }
    const uint2 main40 = cbMain.Load2(mainAt + 40u);
    const uint frame = main40.x;
    const bool packDiffuse = main40.y != 0u;

    // ---- Nothing there: no light ----
    Texture2D<float4> depthTex = texture_view(tab0, 2752u);
    const float depth = depthTex.Load(int3(pix, 0)).x;
    uint tileAt;
    ByteAddressBuffer cbTile = constants(tab0, 3936u, tileAt);
    uint skip = 0u;
    const uint2 masked = cbTile.Load2(tileAt + 2520u);
    [branch]
    if ((masked.x != 0u) && (masked.y != 0u))
    {
        skip = asuint(texture_view(tab0, 1792u).Load(int3(pix >> 4u, 0)).x);
    }
    if ((depth == 0.0f) || (skip != 0u))
    {
        RWTexture2D<float4> none = output_view(tab1, packDiffuse ? 480u : 448u);
        none[pix] = 0.0f;
        return;
    }

    // ---- The surface ----
    const float4 cam8 = asfloat(camBuf.Load4(camAt + 8u));
    const float4 cam24 = asfloat(camBuf.Load4(camAt + 24u));
    const float3 cam40 = asfloat(camBuf.Load3(camAt + 40u));
    const float3 rayX = float3(cam8.z, cam24.y, cam40.x); // a ray is mad(rayX, ndc.x, mad(rayY, ndc.y, ray0))
    const float3 rayY = float3(cam8.w, cam24.z, cam40.y);
    const float3 ray0 = float3(cam24.x, cam24.w, cam40.z);
    const float2 ndcStep = float2(cam68.z + cam68.z, -(cam68.w + cam68.w));
    const float2 ndcBase = float2(-1.0f, 1.0f);

    const float2 fullPixF = cam68.xy * saturate((float2(pix) + 0.5f) * screen.zw);
    const uint2 fullPix = uint2(fullPixF);
    const float2 ndc = mad(ndcStep, float2(fullPix) + 0.5f, ndcBase);
    const float3 rayDir = mad(rayX, ndc.x, mad(rayY, ndc.y, ray0));

    const bool altDepth = (cbMain.Load(mainAt + 324u) & 1u) != 0u;
    Texture2D<float4> farTex = texture_view(tab0, altDepth ? 3008u : 2752u); // (the other one holds a sign, too)
    const float farDepth = farTex.Load(int3(fullPix, 0)).x;
    const float fullDepth = altDepth ? abs(farDepth) : farDepth;
    const float linearZ = cam8.x * (1.0f / ((cam8.y + 1.0f) - fullDepth));
    const float invLinearZ = 1.0f / linearZ;
    const float3 posRel = rayDir * linearZ;

    Texture2D<float4> normRoughTex = texture_view(tab1, 160u);
    const float4 normRough = normRoughTex.Load(int3(pix, 0));
    const float3 N = decode_oct24(normRough.xyz);
    const float negPlaneD = -dot(posRel, N);
    const uint matWord = asuint(texture_view(tab0, 1856u).Load(int3(fullPix, 0)).y);
    const bool isFoliage = ((matWord >> 3u) & 1u) != 0u;

#if GATHER_THIN
    // ---- Whether light comes through, and how thick it is ----
    bool isThin = false;
    bool ofProfile = false;      // material 19: a profile's three colours
    bool firstProfile = false;   // the profile named at +1504, or the one at +1508
    float thick = 0.0f;
    [branch]
    if (((matWord & 3u) != 1u) && ((matWord & 7u) != 4u))
    {
        const uint matId = ((uint)(255.0f * texture_view(tab0, 2240u).Load(int3(fullPix, 0)).w)) & 31u;
        const float given = texture_view(tab0, 2496u).Load(int3(fullPix, 0)).w;
        const uint matBit = 1u << matId;
        // 5, 7, 18, 19, 20, 27 and 28 always; 2, 3, 4, 11 and 12 with a thickness.
        isThin = ((matBit & 0x181C00A0u) != 0u) || (((matBit & 0x0000181Cu) != 0u) && (given > 0.0f));
        ofProfile = matId == 19u;
        [branch]
        if (ofProfile)
        {
            thick = given;
            const float2 e = texture_view(tab0, 3616u).Load(int3(fullPix, 0)).zw;
            firstProfile = ((uint)(255.0f * e.y) << 8u) + (uint)(255.0f * e.x) > 32767u;
        }
        else if (isThin && ((matId == 5u) || (matId == 27u) || (given > 0.0f)))
        {
            const float of = (matId == 27u) ? (float)(((uint)(255.0f * given) >> 4u) & 15u) * 0.0666666701f : given;
            thick = saturate((1.0f - texture_view(tab0, 3040u).Load(int3(fullPix, 0)).y) * of);
        }
    }
#endif

    // ---- The probes round it ----
    uint giAt, probeAt;
    ByteAddressBuffer giBuf = raw_view(tab0, 896u, giAt);
    ByteAddressBuffer probeBuf = raw_view(tab0, 1120u, probeAt); // 12 bytes a probe: its pixel, its depth, its normal
    int4 topIdx = int4(-1, -1, -1, -1);
    float4 topWeight = 0.0f;
    int nearest = -1;
    float nearestScore = 0.0f;
    int picked = -1;
    float weightSum = 0.0f;

    if (maxLayers > 0)
    {
        const uint3 grid = giBuf.Load3(giAt + 1796u); // its width, its height, a cell's pixels
        const float2 gridSize = float2(grid.xy);
        const float cellSize = (float)grid.z;
        const uint noiseIdx = (pix.x & 127u) | ((pix.y << 7u) & 16256u) | ((frame << 14u) & 114688u);
        const uint drawn = asuint(typed_view(tab0, 1536u)[noiseIdx].x);
        const uint dice = asuint(((float)((drawn >> 16u) & 255u) + 0.5f) * 0.00390625f);

        // The place it looks from, in cells. The shift is a quarter as far where it would leave the surface's plane.
#if GATHER_SHIFT == 1
        const float2 draw = ((float2(drawn & 255u, (drawn >> 8u) & 255u) + 0.5f) * 0.00390625f) * 2.0f - 1.0f;
#elif GATHER_SHIFT == 2
        const float2 draw = (float2(even_turn(frame, 3242174889u), even_turn(frame, 2447445414u)) * 2.0f - 1.0f) * GATHER_REACH;
#else
        const float2 draw = 0.0f;
#endif
        const float2 shift = draw * asfloat(cbMain.Load(mainAt + 104u));
        const uint2 shiftPix = uint2(mad(cellSize, shift, fullPixF));
        const float2 shiftNdc = mad(ndcStep, float2(shiftPix) + 0.5f, ndcBase);
        const float thereDepth = farTex.Load(int3(shiftPix, 0)).x;
        const float shiftZ = cam8.x * (1.0f / ((cam8.y + 1.0f) - (altDepth ? abs(thereDepth) : thereDepth)));
        const float3 shiftPos = mad(rayX, shiftNdc.x, mad(rayY, shiftNdc.y, ray0)) * shiftZ;
        const float offPlane = abs(dot(shiftPos, N) + negPlaneD) * invLinearZ;
        const float2 gridPos = mad(mad(exp2(-10000.0f * (offPlane * offPlane)), 0.75f, 0.25f), shift, fullPixF * (1.0f / cellSize));
        const float invSafeZ = 1.0f / max(9.99999975e-06f, linearZ);

        // The four cells round it; then, while no probe of them has a weight, the next cell along x, and along y.
        [loop]
        for (uint pass = 0u; pass < ((weightSum != 0.0f) ? 4u : 6u); ++pass)
        {
            int2 cell;
            [branch]
            if (pass < 4u)
            {
                cell = int2(gridPos - 0.5f) + int2(pass >> 1u, pass & 1u);
            }
            else
            {
                const float along = (pass == 4u) ? gridPos.x : gridPos.y;
                const float off = (0.5f - along) + floor(along);
                const int way = (off < 0.0f) ? -1 : ((off > 0.0f) ? 1 : 0);
                cell = int2(gridPos) + ((pass == 4u) ? int2(way, 0) : int2(0, way));
            }
#if GATHER_TENT
            // By the cell's middle, not the probe's place: a probe comes and goes with its cell.
            const float2 near = saturate(1.0f - abs(gridPos - (float2(cell) + 0.5f)));
            const float tent = (pass < 4u) ? near.x * near.y : 1.0f;
#endif
            const uint2 inGrid = uint2(clamp(cell, 0, int2(grid.xy) - 1));
            uint probe = inGrid.y * grid.x + inGrid.x;
            [loop]
            for (uint left = (uint)min(maxLayers, 4096); left != 0u; --left, probe += grid.x * grid.y)
            {
                const uint3 rec = probeBuf.Load3(raw_off(probeAt, probe * 12u));
                const float probeZ = asfloat(rec.y);
                if (probeZ < 0.0f)
                {
                    break;
                }
                const float facing = max(0.0f, dot(decode_norm8x3(rec.z), N));
                const float dz = abs(probeZ - linearZ);
                const float score = max(0.5f, facing) * (1.0f / (dz + 1.0f));
                if (score > nearestScore)
                {
                    nearestScore = score;
                    nearest = (int)probe;
                }
                // (No weight is left at 3/4 of the depth away.)
                [branch]
                if ((facing > 0.0f) && (dz * invSafeZ < 0.75f))
                {
                    const float2 uv = (float2(rec.x & 8191u, (rec.x >> 13u) & 8191u) + 0.5f) * cam68.zw;
                    const float2 d = mad(gridSize, uv, -gridPos);
                    const float2 probeNdc = mad(uv, float2(2.0f, -2.0f), ndcBase);
                    const float3 probePos = mad(rayX, probeNdc.x, mad(rayY, probeNdc.y, ray0)) * probeZ;
                    const float plane = abs(dot(probePos, N) + negPlaneD) * invLinearZ;
                    float w = (facing * facing) * exp2(-2.88539004f * dot(d, d));
                    w = w * exp2(-500000.0f * (plane * plane));
                    w = w * saturate(1.33333337f * -(dz * invSafeZ) + 1.0f);
#if GATHER_TENT
                    w = w * tent;
#endif
                    if (w > 0.0f)
                    {
                        weightSum += w;
                        const float u = hash24_to_unit(probe + dice);
                        if (u < w * (1.0f / weightSum))
                        {
                            picked = (int)probe;
                        }
#if GATHER_KEEP
                        const float key = w;
#else
                        const float key = exp2(log2(u) * (1.0f / w)); // (held against weights: the title's own)
#endif
                        const float least = min(min(topWeight.x, topWeight.y), min(topWeight.z, topWeight.w));
                        if (key > least)
                        {
                            const uint at = (topWeight.x == least) ? 0u
                                          : ((topWeight.y == least) ? 1u : ((topWeight.z == least) ? 2u : 3u));
                            topIdx = select(uint4(0u, 1u, 2u, 3u) == at, (int)probe, topIdx);
                            topWeight = select(uint4(0u, 1u, 2u, 3u) == at, w, topWeight);
                        }
                    }
                }
                if ((rec.x & 0x80000000u) == 0u)
                {
                    break; // the cell's last
                }
            }
        }
    }
    const uint thePick = asuint((picked != -1) ? picked : nearest);

    // ---- The open cone ----
    Texture2D<float4> bentTex = texture_view(tab0, 3200u);
    const float3 bR = mad(bentTex.Load(int3(pix, 0), int2(1, 0)).xyz, 2.0f, -1.0f);
    const float3 bL = mad(bentTex.Load(int3(pix, 0), int2(-1, 0)).xyz, 2.0f, -1.0f);
    const float3 bD = mad(bentTex.Load(int3(pix, 0), int2(0, 1)).xyz, 2.0f, -1.0f);
    const float3 bU = mad(bentTex.Load(int3(pix, 0), int2(0, -1)).xyz, 2.0f, -1.0f);
    const float3 bC = mad(bentTex.Load(int3(pix, 0)).xyz, 2.0f, -1.0f);
    const float wR = (dot(bR, N) > 0.0f) ? 0.800000012f : 0.0f;
    const float wL = (dot(bL, N) > 0.0f) ? 0.800000012f : 0.0f;
    const float wD = (dot(bD, N) > 0.0f) ? 0.800000012f : 0.0f;
    const float wU = (dot(bU, N) > 0.0f) ? 0.800000012f : 0.0f;
    const float invBent = 1.0f / (1.0f + wR + wL + wD + wU);
    const float3 bentMean = (bC + wR * bR + wL * bL + wD * bD + wU * bU) * invBent;
    const float bentLenMean = (length(bC) + wR * length(bR) + wL * length(bL) + wD * length(bD) + wU * length(bU)) * invBent;
    const float3 bent = safe_normalize(bentMean, 0.0f) * bentLenMean;
    const float bentLen = length(bent);

    const float4 main224 = asfloat(cbMain.Load4(mainAt + 224u));
    uint cam2At;
    ByteAddressBuffer cbCam = constants(tab1, 544u, cam2At);
    float3 shDir = N;
    float open = bentLen;
    float coneCos = -1.0f;
    if (bentLen < 1.0f)
    {
        const float away = saturate(0.0500000007f * asfloat(cbCam.Load(cam2At + 84u)) * cam68.y * invLinearZ);
        open = pow01(bentLen, lerp(main224.x, isFoliage ? main224.y : main496.w, away));
        float much = asfloat(cbMain.Load(mainAt + 220u));
#if GATHER_THIN
        if (isThin)
        {
            much = lerp(much, asfloat(cbMain.Load(mainAt + 248u)), saturate(thick + thick));
        }
#endif
        const float blend = mad(much, open - 1.0f, 1.0f);
        coneCos = saturate(1.0f - blend);
        if (blend > 0.0f)
        {
            shDir = safe_normalize(lerp(bent * (1.0f / max(open, 1e-6f)), N, blend), N);
        }
    }

    // ---- Beside the light: how old the probe is, how open the pixel ----
    const uint age = asuint(typed_view(tab0, 1472u)[min(thePick, BUF_MAX_INDEX)].y);
    const float trust = pow01(mad(-0.00392156886f, (float)age, 1.0f), asfloat(cbMain.Load(mainAt + 128u)));
    const float bentDotN = saturate(1.17647052f * dot(shDir * bentLen, N));
    const uint beside = ((weightSum == 0.0f) ? 128u : 0u) | ((uint)(7.0f * bentDotN) << 4u) | (uint)(15.0f * trust);
    RWTexture2D<float4> outBeside = output_view(tab1, 352u);
    outBeside[pix] = float4(asfloat(beside), 0.0f, 0.0f, 0.0f);

    // ---- The matte light: the mean of the four in compressed values ----
    const float c2 = coneCos * coneCos;
    const float z1 = 0.488602519f * mad(-c2, coneCos, 1.0f);
    const float z2 = mad(3.0f, mad(-c2, c2, 1.0f), -2.0f * (1.0f - c2));
    SHBasis b;
    b.b0 = 0.886227012f * (1.0f - c2);
    b.b1 = (2.09439516f * shDir.x) * z1;
    b.b2 = (2.09439516f * shDir.y) * z1;
    b.b3 = (2.09439516f * shDir.z) * z1;
    b.b4 = (0.858085513f * shDir.x * shDir.z) * z2;
    b.b5 = (0.858085513f * shDir.y * shDir.z) * z2;
    b.b6 = (0.858085513f * shDir.x * shDir.y) * z2;
    b.b7 = (0.429042757f * (shDir.x * shDir.x - shDir.y * shDir.y)) * z2;
    b.b8 = mad(shDir.z * shDir.z, 0.743123889f, -0.247707963f) * z2;

    uint shAt;
    ByteAddressBuffer shBuf = raw_view(tab0, 1056u, shAt);
    // (Weights fill the four from the first on: an empty one is the end.)
    float3 matte = 0.0f;
    [branch]
    if (topWeight.x > 0.0f)
    {
        int4 ids = topIdx;
        float4 weights = topWeight;
        float sum = 0.0f;
        [loop]
        do
        {
            const float3 rgb = eval_probe_sh(shBuf, shAt, asuint(ids.x), b);
            matte = mad(select(rgb > 1.0f, sqrt(rgb), rgb), weights.x, matte);
            sum += weights.x;
            ids = int4(ids.yzw, -1);
            weights = float4(weights.yzw, 0.0f);
        } while (weights.x > 0.0f);
        matte *= 1.0f / sum;
        matte = select(matte > 1.0f, matte * matte, matte);
    }
    else
    {
        matte = eval_probe_sh(shBuf, shAt, thePick, b);
    }
    uint expAt;
    ByteAddressBuffer expBuf = raw_view(tab0, 736u, expAt);
    const float2 exposure = asfloat(expBuf.Load2(expAt));
    float3 light = (matte * INV_PI) * exposure.x;

    uint envAt;
    ByteAddressBuffer envBuf = raw_view(tab0, 992u, envAt);
#if GATHER_THIN
    // ---- The light that comes through ----
    float3 through = 0.0f;
    [branch]
    if (isThin && ofProfile)
    {
        uint sssAt;
        ByteAddressBuffer sssBuf = raw_view(tab0, 1632u, sssAt); // 48 bytes a profile
        const uint profile = envBuf.Load(envAt + (firstProfile ? 1504u : 1508u)) * 48u;
        const float3 colour = asfloat(sssBuf.Load3(raw_off(sssAt, profile + 16u))) * 0.00100000005f;
        if (any(colour > 0.0f))
        {
            const float3 p = asfloat(sssBuf.Load3(raw_off(sssAt, profile + 36u)));
            const float deep = lerp(p.y, p.z, pow01(1.0f - thick, p.x));
            const float3 e = exp2((-0.48089835f * deep) * (1.0f / max(9.99999975e-05f, colour)));
            through = ((0.25f * e) * mad(e, e, 3.0f)) * THREE_BY_PI;
        }
    }
    else if (isThin && (thick > 0.0f))
    {
        const float a = saturate(thick + thick);
        const float e = exp2(mad(a * a, 0.0913706869f, -0.0961796716f) * (1.0f / max(9.99999975e-05f, 0.200000003f * thick)));
        through = (((0.25f * e) * mad(e, e, 3.0f)) * THREE_BY_PI).xxx;
    }
    [branch]
    if (any(through > 0.0f))
    {
        Buffer<float4> behindBuf = typed_view(tab1, 128u);
        float3 behind = 0.0f;
        [branch]
        if (topWeight.x > 0.0f)
        {
            int4 ids = topIdx;
            float4 weights = topWeight;
            float sum = 0.0f;
            [loop]
            do
            {
                behind = mad(unpack_rgb9e5(asuint(behindBuf[min(asuint(ids.x), BUF_MAX_INDEX)].x)), weights.x, behind);
                sum += weights.x;
                ids = int4(ids.yzw, -1);
                weights = float4(weights.yzw, 0.0f);
            } while (weights.x > 0.0f);
            behind *= 1.0f / sum;
        }
        else
        {
            behind = unpack_rgb9e5(asuint(behindBuf[min(thePick, BUF_MAX_INDEX)].x));
        }
        light = mad(behind * through, exposure.x, light);
    }
#endif

    // ---- Far away: the ambient and the sky's map ----
    const float3 worldPos = posRel - asfloat(cbCam.Load3(cam2At + 192u));
    const float4 main416 = asfloat(cbMain.Load4(mainAt + 416u));
    const float farFade = lerp(saturate(mad(linearZ, main416.x, main416.y)), saturate(mad(linearZ, main416.z, main416.w)),
                               asfloat(cbMain.Load(mainAt + 472u)));
    light = mad(asfloat(giBuf.Load3(giAt + 2016u)), farFade * (isFoliage ? 1.0f : 0.0f), light);
    const float2 skyParams = asfloat(giBuf.Load3(giAt + 1860u).xz);
    [branch]
    if (skyParams.x > 0.0f)
    {
        const float2 main432 = asfloat(cbMain.Load2(mainAt + 432u));
        const float height = pow01(saturate(mad(worldPos.z, main432.x, main432.y)), skyParams.y);
        const float4 skyUv = asfloat(cbTile.Load4(tileAt + 2224u));
        const float skyMip = asfloat(cbTile.Load(tileAt + 2220u)) * saturate(1.0f - height);
        const float3 sky = texture_view(tab0, 2944u).SampleLevel(s1, mad(skyUv.zw, worldPos.xy, skyUv.xy), skyMip).xyz;
        const float up = 0.100000001f - N.z;
        const float3 tinted = mad(sky, skyParams.x * (farFade * open), asfloat(cbTile.Load3(tileAt + 2884u)))
                            * asfloat(envBuf.Load3(envAt + 1276u));
        const float4 disc = asfloat(cbTile.Load4(tileAt + 2256u));
        float ring = 1.0f;
        if (disc.z != -1.0f)
        {
            const float t = saturate(mad(disc.z, length(worldPos.xy - disc.xy), -disc.w) * (1.0f / (1.0f - disc.w)));
            ring = mad(t * t, mad(-2.0f, t, 3.0f), 9.99999975e-05f);
        }
        light = mad(tinted * mad(saturate(1.0f - up), height, saturate(up)), ring, light);
    }

    // ---- The ground's colour, by the height over it ----
    const float landLow = asfloat(envBuf.Load(envAt + 1744u));
    const float3 land = asfloat(envBuf.Load3(envAt + 1756u)); // its top, its scale
    const float2 landUv = mad(land.yz, worldPos.xy, asfloat(envBuf.Load2(envAt + 1772u)));
    const float landHeight = texture_view(tab0, 1664u).SampleLevel(s0, landUv, 0.0f).x;
    const float landMask = texture_view(tab0, 3424u).SampleLevel(s0, landUv, 0.0f).x;
    const float4 gi1944 = asfloat(giBuf.Load4(giAt + 1944u));
    const float4 gi1960 = asfloat(giBuf.Load4(giAt + 1960u));
    const float4 gi1976 = asfloat(giBuf.Load4(giAt + 1976u));
    float invRange = 1.0f / gi1944.z;
    invRange = isinf(invRange) ? abs(invRange) : invRange;
    const float over = mad(-(land.x - landLow), landHeight, worldPos.z - landLow) - gi1976.w;
    const float high = saturate(mad(-gi1944.z, landMask, over) * invRange);
    const float farGround = max(0.0f, (1.0f - (isFoliage ? 1.0f : 0.0f)) - saturate(mad(linearZ, gi1944.x, gi1944.y)));
    const float3 ground = lerp(gi1960.xyz, float3(gi1960.w, gi1976.xy), farGround);
    const float3 groundTint = mad(mad(1.0f - ground, high, ground - 1.0f), saturate(landMask * gi1944.w), 1.0f);

    const float3 matteOut = finite_radiance((light * groundTint) * exposure.y);
    RWTexture2D<float4> outMatte = output_view(tab1, packDiffuse ? 480u : 448u);
    outMatte[pix] = packDiffuse ? asfloat(pack_rgb9e5(matteOut)).xxxx : float4(matteOut, 0.0f);

    // ---- The shine ----
    const uint lobes = asuint(texture_view(tab1, 256u).Load(int3(pix, 0)).y);
    const bool clear = (lobes & 4u) != 0u; // the surface's own normal and roughness
    const bool base = (lobes & 8u) != 0u;  // the gather's
    const bool isEven = ((pix.x | pix.y) & 1u) == 0u;
    RWTexture2D<float4> outClear = output_view(tab1, 384u);
    if (!clear)
    {
        outClear[pix] = 0.0f;
    }
    [branch]
    if (clear || base)
    {
        const float3 viewDir = normalize(rayDir);
        const float mipScale = asfloat(cbMain.Load(mainAt + 260u));
        const float2 atlasTexel = asfloat(giBuf.Load2(giAt + 1812u));
        Texture2D<float4> atlas = texture_view(tab0, 2528u);
        const float baseRough = (float)((uint)(255.0f * normRough.w) & 127u) * 0.00787401572f;
        const Lobe baseLobe = lobe_of(viewDir, N, baseRough, mipScale);
        Lobe clearLobe = baseLobe;
        [branch]
        if (clear)
        {
            const float4 own = texture_view(tab1, 320u).Load(int3(pix, 0));
            clearLobe = lobe_of(viewDir, decode_oct24(own.xyz), own.w, mipScale);
        }

        float3 clearShine = 0.0f;
        float3 baseShine = 0.0f;
#if GATHER_BLEND
        int4 ids = topIdx;
        float4 weights = topWeight * (1.0f / max(max(topWeight.x, topWeight.y), max(topWeight.z, topWeight.w)));
        if (!(topWeight.x > 0.0f))
        {
            ids = int4(asint(thePick), -1, -1, -1);
            weights = float4(1.0f, 0.0f, 0.0f, 0.0f);
        }
        const float invSum = 1.0f / dot(weights, 1.0f);
        [loop]
        for (uint k = 0u; k < 4u; ++k)
        {
            [branch]
            if (weights.x > 0.0f)
            {
                const uint probe = asuint(ids.x);
                const float share = weights.x * invSum;
                const ProbeFrame f = probe_frame(probe, probeBuf.Load(raw_off(probeAt, probe * 12u + 8u)));
                [branch]
                if (clear)
                {
                    clearShine += finite_radiance(probe_shine(atlas, atlasTexel, f, clearLobe)) * share;
                }
                [branch]
                if (base)
                {
                    baseShine += finite_radiance(probe_shine(atlas, atlasTexel, f, baseLobe)) * share;
                }
            }
            ids = int4(ids.yzw, -1);
            weights = float4(weights.yzw, 0.0f);
        }
#else
        const ProbeFrame f = probe_frame(thePick, probeBuf.Load(raw_off(probeAt, thePick * 12u + 8u)));
        [branch]
        if (clear)
        {
            clearShine = probe_shine(atlas, atlasTexel, f, clearLobe);
        }
        [branch]
        if (base)
        {
            baseShine = probe_shine(atlas, atlasTexel, f, baseLobe);
        }
#endif

        if (clear)
        {
            const float x = min(10.0f, 0.0199999996f * linearZ);
            const float eP = exp2(1.44269502f * x);
            const float eN = exp2(-1.44269502f * x);
            const float th = saturate((eP - eN) * (1.0f / (eP + eN)));
            float2 shade = main224.zw;
#if GATHER_THIN
            if (isThin && ((matWord & 7u) == 3u))
            {
                shade = asfloat(cbMain.Load2(mainAt + 240u));
            }
#endif
            outClear[pix] = float4(finite_radiance(clearShine * pow01(bentDotN, max(shade.x, shade.y * (th * th)))), 0.0f);
        }
        if (base)
        {
            RWTexture2D<float4> outBase = output_view(tab1, 416u);
            outBase[pix] = float4(finite_radiance(baseShine), 0.0f);
        }
    }

    // ---- Of every fourth pixel: how far the picked probe is behind it, beside the probe's word ----
    [branch]
    if (isEven)
    {
        const uint2 rec = probeBuf.Load2(raw_off(probeAt, thePick * 12u));
        const uint word = asuint(typed_view(tab1, 0u)[min(thePick, BUF_MAX_INDEX)].x);
        const float2 probeNdc = mad(ndcStep, float2(rec.x & 8191u, (rec.x >> 13u) & 8191u) + 0.5f, ndcBase);
        const float behindBy = mad(-mad(rayX.z, probeNdc.x, mad(rayY.z, probeNdc.y, ray0.z)), asfloat(rec.y), posRel.z);
        const float range = asfloat(cbTile.Load(tileAt + 2764u));
        const float six = saturate(mad(range, saturate(0.0158730168f * (float)(word & 63u)), behindBy) * (1.0f / range));
        const uint five0 = (uint)(31.0f * saturate(0.0322580636f * (float)((word >> 6u) & 31u)));
        const uint five1 = (uint)(31.0f * saturate(0.0322580636f * (float)((word >> 11u) & 31u)));
        RWTexture2D<float4> outHalf = output_view(tab1, 512u);
        outHalf[pix >> 1u] = asfloat((uint)(63.0f * six) | (five0 << 6u) | (five1 << 11u)).xxxx;
    }
}
