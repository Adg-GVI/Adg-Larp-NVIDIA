// C3HUNT: one level of the title's bloom from the one before it, CS_BloomDownsampleKaris 93cbd0fbe56c13e3 and, with
// BLOOM_MASK, CS_BloomDownsampleKarisWithOpticalMask 84cab312955c0693 (docs/topics/core3-additions.md "The glow under an
// upscaler"). Both make the first level, from the picture the upscaler hands on; the glare (stars, ghosts) and the
// metering read that level too.
//
// The title takes 13 taps, each the mean of 2 x 2 pixels, in five boxes of four, and weighs each tap in its box by
// 1 / (1 + k x its light). So a glint one pixel wide lies in one tap of a box, and the other three hold it down. That
// goes by the picture's pixel. With the title's own upscaler the bloom reads the picture as it was rendered, a pixel a
// rendered pixel. DLSS, Ray Reconstruction and FSR hand on the output's size: at half of it a rendered pixel covers four
// tap wide pixels, fills whole boxes, and nothing holds it. The first level then has it at up to a third of its light.
//
// Where a rendered pixel is wider than BLOOM_WIDE pixels here the taps are 4 x 4 pixels at twice the places, and all 13
// are weighed in one: a glint always leaves some of them dark. Elsewhere (the title's own upscaler, DLAA, Quality, and
// every level but the first) it is the title's own sum.
//
// A test includes this with BLOOM_APART and its own bloom_source.

#ifndef BLOOM_LEVEL_HLSLI
#define BLOOM_LEVEL_HLSLI

static const float3 BLOOM_LUMA = float3(0.2125f, 0.7154f, 0.0721f);
// Pixels a rendered pixel covers, across: Quality is 1.5, Balanced 1.72, Performance 2, Ultra Performance 2.98.
static const float BLOOM_WIDE = 1.6f;
// Texels a group makes, across and down, of its 16 x 16 threads; and the wide taps it needs for them.
static const uint BLOOM_TEXELS = 14u;
static const uint BLOOM_ROW = 18u;

struct Bloom
{
    float2 texel;     // of the level made, in the picture's 0 to 1
    float exposure;
    float k;
    bool wide;
};

// A tap's light times its weight, and its weight. The title's: its texels' (256) and their corners' (256). Wide: 18 x 18.
groupshared float4 bloom_taps[512];

// The console's product: 0 times anything is 0, so what is infinitely bright weighs nothing.
float3 bloom_times(float a, float3 c)
{
    const float3 p = a * c;
    return float3((a == 0.0f || c.x == 0.0f) ? 0.0f : p.x, (a == 0.0f || c.y == 0.0f) ? 0.0f : p.y,
                  (a == 0.0f || c.z == 0.0f) ? 0.0f : p.z);
}

float4 bloom_tap(Bloom b, float3 c)
{
    const float w = 1.0f / (1.0f + b.k * dot(bloom_times(b.exposure, c), BLOOM_LUMA));
    return float4(bloom_times(w, c), w);
}

float3 bloom_mean(float4 sum)
{
    return bloom_times(1.0f / sum.w, sum.rgb);
}

float3 bloom_source(float2 uv);

// Before the group's barrier: its taps.
void bloom_take(Bloom b, uint2 group, uint2 thread, uint i)
{
    const int2 first = int2(group * BLOOM_TEXELS) - 1;
    if (!b.wide)
    {
        const float2 at = float2(first + int2(thread));
        bloom_taps[i] = bloom_tap(b, bloom_source((at + 0.5f) * b.texel));
        bloom_taps[i + 256u] = bloom_tap(b, bloom_source(at * b.texel));
        return;
    }
    for (uint n = i; n < BLOOM_ROW * BLOOM_ROW; n += 256u)
    {
        // Four reads between pixels at the texel's corners: 4 x 4 pixels.
        const float2 at = float2(first - 1 + int2(n % BLOOM_ROW, n / BLOOM_ROW));
        const float3 c = bloom_source(at * b.texel) + bloom_source((at + float2(1.0f, 0.0f)) * b.texel)
            + bloom_source((at + float2(0.0f, 1.0f)) * b.texel) + bloom_source((at + 1.0f) * b.texel);
        bloom_taps[n] = bloom_tap(b, 0.25f * c);
    }
}

float3 bloom_box(uint at)
{
    return bloom_mean(bloom_taps[at] + bloom_taps[at + 1u] + bloom_taps[at + 16u] + bloom_taps[at + 17u]);
}

// Behind it: the light of the texel of a thread from (1, 1) to (14, 14). `held`: one of the wide taps weighs under a
// quarter of their mean, so its light is held down.
float3 bloom_give(Bloom b, uint2 thread, out bool held)
{
    held = false;
    float3 c;
    if (!b.wide)
    {
        const uint i = thread.x + 16u * thread.y;
        c = 0.5f * bloom_box(i + 256u) + 0.125f * (bloom_box(i - 17u) + bloom_box(i - 16u) + bloom_box(i - 1u) + bloom_box(i));
    }
    else
    {
        const uint i = thread.x + 1u + BLOOM_ROW * (thread.y + 1u);
        float4 sum = 0.125f * bloom_taps[i];
        float least = bloom_taps[i].w;
        // The inner four, the outer edges' middles, the outer corners: the title's shares.
        const uint3 away[2] = { uint3(19u, 36u, 38u), uint3(17u, 2u, 34u) };
        for (uint n = 0u; n < 2u; n++)
        {
            const float4 a0 = bloom_taps[i - away[n].x], a1 = bloom_taps[i + away[n].x];
            const float4 e0 = bloom_taps[i - away[n].y], e1 = bloom_taps[i + away[n].y];
            const float4 o0 = bloom_taps[i - away[n].z], o1 = bloom_taps[i + away[n].z];
            sum += 0.125f * (a0 + a1) + 0.0625f * (e0 + e1) + 0.03125f * (o0 + o1);
            least = min(least, min(min(min(a0.w, a1.w), min(e0.w, e1.w)), min(o0.w, o1.w)));
        }
        c = bloom_mean(sum);
        held = 4.0f * least < sum.w;
    }
    // What is no number becomes 0 (its bits: a compiler may take it that there is none).
    return any((asuint(c) & 0x7f800000u) == 0x7f800000u) ? float3(0.0f, 0.0f, 0.0f) : clamp(c, 0.0f, 65535.0f);
}

#ifndef BLOOM_APART
// The bindings (README.md): user data, and the lists of the tables' views with the raw views' shifts.
cbuffer UserData : register(b0, space0) { uint4 ud[2]; };
ByteAddressBuffer t_tables : register(t252, space1);
ByteAddressBuffer t_shifts : register(t253, space1);
SamplerState linear_clamp : register(s0, space0);
// The scene's depth, for its size alone: the rendered picture's (the .inputs files). No view, no size.
Texture2D<float4> scene_depth : register(t240, space1);
#ifdef LARP_COUNTS
globallycoherent RWByteAddressBuffer larp_counts : register(u252, space1);
#endif

static const uint NULL_SLOT = 999999u;
static const uint HEAP_VIEW_SLOT = 606783u;

uint table_word(uint table, uint entry) { return t_tables.Load(((table + entry) >> 5u) << 2u); }

// Row `row` of the level's constants (table 1 + 0x80).
float4 bloom_row(uint row)
{
    const uint e = table_word(ud[1].y, 0x80u);
    const bool placed = (e >> 31u) != 0u;
    ByteAddressBuffer b = ResourceDescriptorHeap[min(placed ? HEAP_VIEW_SLOT : e, NULL_SLOT)];
    return asfloat(b.Load4((placed ? ((e << 4u) & 0x7ffffff0u) : 0u) + (row << 4u)));
}

// The frame's exposure: the first word of the buffer at table 0 + 0x80.
float bloom_exposure()
{
    const uint e = table_word(ud[1].x, 0x80u);
    const bool placed = (e >> 31u) != 0u;
    ByteAddressBuffer b = ResourceDescriptorHeap[min(placed ? HEAP_VIEW_SLOT : e, NULL_SLOT)];
    return asfloat(b.Load(placed ? ((e << 4u) & 0x7ffffff0u) : t_shifts.Load(min(e, 2097151u) << 2u)));
}

Texture2D<float4> bloom_texture(uint entry)
{
    Texture2D<float4> t = ResourceDescriptorHeap[min(table_word(ud[1].y, entry), NULL_SLOT)];
    return t;
}

float3 bloom_source(float2 uv) { return bloom_texture(0x20u).SampleLevel(linear_clamp, uv, 0.0f).rgb; }

#ifdef BLOOM_MASK
// Three colours along an axis, from two of a small texture's texels (`a` its red, green and blue as three heights).
struct Along { float3 low, middle, high; };
Along bloom_along(float3 a, float3 by, float3 low, float3 middle, float3 high, float least, float even)
{
    Along r;
    r.low = max(least, by.x * a.x + low);
    r.middle = max(least, by.y * a.y + middle);
    r.high = max(least, by.z * a.z + high);
    r.middle += even * (0.5f * (r.low + r.high) - r.middle);
    return r;
}

// The colour at `x` of them: `near` and `far` say where the middle begins and ends (scale and offset; start, scale, offset).
float3 bloom_across(Along c, float x, float2 near, float3 far)
{
    const float a = saturate(saturate(near.x * x) + near.y);
    const float b = saturate(saturate(far.y * saturate(x - far.x)) - far.z);
    return lerp(c.low + a * (c.middle - c.low), c.middle + b * (c.high - c.middle), x);
}

float3 bloom_mask(float2 uv)
{
    const Texture2D<float4> optics = bloom_texture(0x00u);
    const float3 a = optics.Load(int3(2, 0, 0)).rgb, b = optics.Load(int3(3, 0, 0)).rgb;
    const float4 r2 = bloom_row(2u), r3 = bloom_row(3u), r4 = bloom_row(4u), r5 = bloom_row(5u), r6 = bloom_row(6u);
    const float4 r7 = bloom_row(7u), r8 = bloom_row(8u), r9 = bloom_row(9u), r10 = bloom_row(10u);
    const float least = bloom_row(11u).x;
    const Along down = bloom_along(a, float3(r5.z, r5.w, r6.x), r2.xyz, r3.xyz, r4.xyz, least, r10.z);
    const Along over = bloom_along(b, float3(r9.w, r10.x, r10.y), r6.yzw, r7.yzw, r8.yzw, least, r10.w);
    return bloom_across(down, uv.y, float2(r5.y, r2.w), float3(r3.w, r5.x, r4.w))
        * bloom_across(over, uv.x, float2(r9.z, r7.x), float3(r8.x, r9.y, r9.x));
}
#endif

[numthreads(16, 16, 1)]
void main(uint3 group : SV_GroupID, uint3 thread : SV_GroupThreadID, uint i : SV_GroupIndex)
{
    const float4 tint = bloom_row(0u), step = bloom_row(1u);
    uint2 size, rendered;
    bloom_texture(0x20u).GetDimensions(size.x, size.y);
    scene_depth.GetDimensions(rendered.x, rendered.y);
    Bloom b;
    b.texel = step.xy;
    b.exposure = bloom_exposure();
    b.k = step.w;
    b.wide = rendered.x != 0u && float(size.x) > BLOOM_WIDE * float(rendered.x);
    bloom_take(b, group.xy, thread.xy, i);
    GroupMemoryBarrierWithGroupSync();
    bool held = false;
    if (all(thread.xy >= 1u) && all(thread.xy <= BLOOM_TEXELS))
    {
        const int2 at = int2(group.xy * BLOOM_TEXELS + thread.xy) - 1;
        float3 c = bloom_give(b, thread.xy, held) * tint.rgb;
#ifdef BLOOM_MASK
        c *= bloom_mask((float2(at) + 0.5f) * b.texel);
#endif
        RWTexture2D<float4> made = ResourceDescriptorHeap[min(table_word(ud[1].y, 0x40u), NULL_SLOT)];
        made[at] = float4(c, tint.a);
    }
#ifdef LARP_COUNTS
    // (Each program's own sum: they run in one frame, and one says nothing of the other.)
#ifdef BLOOM_MASK
    const uint sum = 0x9b7d0u;
#else
    const uint sum = 0x630u;
#endif
    const uint many = WaveActiveCountBits(held);
    if (many != 0u && WaveIsFirstLane())
    {
        uint64_t before;
        larp_counts.InterlockedAdd64(sum, uint64_t(many), before);
    }
#endif
}
#endif

#endif
