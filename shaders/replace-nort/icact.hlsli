// CGBJ C3NORT icact.hlsli (docs/topics/ray-tracing-off.md "Primary rays from the cascades"): the irradiance-cache cell
// the title asks for where a probe's ray hits, as both gathers (Primary_GatherVBuffer_WithFar 3592426e3e9142d8 and
// IrradianceCache_GatherVBuffer_WithFar b58eb3ca6ee46427, the block after each file's distance tile) choose it for a
// traced hit, written once so that a hit of the cascades' march asks for the same one. CS_Primary_Shade
// 2fe078146e7045ff lights a hit inside the cache's levels only from the cells around it that exist, without one it is
// black; past the last level (from 0.95 of it on) it takes the sky.
// The caller stores asfloat(64u).xxxx at min(index, 134217727u) of its table 5 +0x100, as the title does.
#ifndef C3NORT_ICACT_HLSLI
#define C3NORT_ICACT_HLSLI

#define ICACT_LEVELS_MOST 16u   // bounds the walk over the levels (the title's is bounded at 4096 passes)

float icact_f(ByteAddressBuffer gi, uint shift, uint at) { return asfloat(gi.Load((at + shift) & 0xfffffffcu)); }

// gi, shift: the view of the GI constants (table 4 +0x280) and its shift (raw_4_640, shift_4_640). hit: o + t d,
// camera-relative. d: the ray's direction. False: outside every level, or no corner lies back along the ray.
bool ic_cell(ByteAddressBuffer gi, uint shift, float3 hit, float3 d, out uint index)
{
    index = 0u;
    float3 p = mad(-0.25f, d, hit);   // a quarter of a metre back along the ray
    // The finest level whose box holds p (world to -1..1: x and y share a scale). The last level takes p on its
    // border too, as the title's test after its loop does.
    uint levels = gi.Load((1840u + shift) & 0xfffffffcu);
    float3 f = 2.0f;
    uint L = 0u;
    [loop] for (uint i = 0u; i < ICACT_LEVELS_MOST; i++)
    {
        L = i;
        float k = icact_f(gi, shift, 1600u + 16u * i);
        f = float3(mad(k, p.x, icact_f(gi, shift, 1588u + 16u * i)),
                   mad(k, p.y, icact_f(gi, shift, 1592u + 16u * i)),
                   mad(icact_f(gi, shift, 1680u + 16u * i), p.z, icact_f(gi, shift, 1596u + 16u * i)));
        if (all(abs(f) < 1.0f) || !((levels - 1u) > i)) break;
    }
    if (!all(abs(f) <= 1.0f)) return false;
    // Of the 8 cells around p, the one whose centre lies most along -d (strictly more than 0).
    uint XY = gi.Load((1420u + shift) & 0xfffffffcu);
    uint Z = gi.Load((1424u + shift) & 0xfffffffcu);
    float3 dim = float3(float(XY), float(XY), float(Z));
    float3 u = mad(f, 0.5f, 0.5f);
    float3 g = dim * u;
    int3 b = int3(mad(dim, u, -0.5f));
    float best = 0.0f;
    int3 at = int3(-1, -1, -1);
    [unroll] for (uint c = 0u; c < 8u; c++)
    {
        int3 cell = b + int3(int(c >> 2u), int((c >> 1u) & 1u), int(c & 1u));
        if (any(cell < 0) || any(uint3(cell) >= uint3(XY, XY, Z))) continue;
        float3 v = (0.5f - g) + float3(cell);
        float vv = dot(v, v);
        float w = (vv > 0.0f) ? saturate(dot(v * rsqrt(vv), -d)) : 0.0f;
        if (w > best)
        {
            best = w;
            at = cell;
        }
    }
    if (at.x < 0) return false;
    index = uint(at.z) + Z * (uint(at.y) + XY * (uint(at.x) + XY * L));
    return true;
}

// What CS_Primary_Shade 2fe078146e7045ff finds of cell `index` (its ISA: the entry at table 4 +0x2c0, skipped where
// it is -1 or has bit 29; the sun's visibility at +0x420, known under 1, lit over 0). For counters only: one corner of
// the 8 it takes, and 2fe0 also wants the cell's region to be the hit's (ic_region), its depths to reach the hit and
// the hit's normal to face it. entry: the cell's entry, -1 where there is none to read.
#define IC_NULL 0u       // one of the two views has no elements: nothing can be said
#define IC_NONE 1u       // no cell (entry -1)
#define IC_INSIDE 2u     // a cell the title gives no weight (bit 29)
#define IC_UNTRACED 3u   // a cell whose sun visibility is not known yet (1)
#define IC_LIT 4u
#define IC_SHADED 5u
uint ic_state(Buffer<float4> entries, Buffer<float4> visibility, uint index, out uint entry)
{
    entry = 0xffffffffu;
    uint ne, nv;
    entries.GetDimensions(ne);
    visibility.GetDimensions(nv);
    if (ne == 0u || nv == 0u) return IC_NULL;
    uint e = asuint(entries.Load(min(index, 134217727u)).x);
    entry = e;
    if (e == 0xffffffffu) return IC_NONE;
    if ((e & 0x20000000u) != 0u) return IC_INSIDE;
    float v = visibility.Load(min(index, 134217727u)).x;
    return (v >= 1.0f) ? IC_UNTRACED : ((v > 0.0f) ? IC_LIT : IC_SHADED);
}

// The region 2fe078146e7045ff takes a cell to be in (its 0x2328 and 0x26b0): 0x1ffd where the entry has bit 31, else
// bits 17-28. A cell lights only a hit whose record names the same.
uint ic_region(uint entry) { return ((entry & 0x80000000u) != 0u) ? 0x1ffdu : ((entry >> 17u) & 4095u); }
#endif
