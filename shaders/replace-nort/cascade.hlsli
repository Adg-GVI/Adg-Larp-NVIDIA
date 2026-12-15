// CGBJ C3NORT cascade.hlsli (docs/topics/ray-tracing-off.md "Probe sun visibility from the cascades"): whether
// the sun reaches a point, from the title's own sun cascade atlas, as CS_ShadowRenderTiledCascades 191ecaed66eea3b1
// (shaders/replace/191ecaed66eea3b1.compute.hlsl; console addresses below) reads it for a pixel.
//
// - The atlas: 191e's table 0 +0x360, here through the includer's .inputs at t240 space1 (`t240 from
//   191ecaed66eea3b1 compute table 4 byte 0x360`); the null view where there is none.
// - Its constants (191e's table 1 +0xe0), CASC_LOAD(byte) as the includer defines it (a copy: 191e's file in this
//   set writes words 0..115 to u252 0xc00). The light-space position is ls = (dot(p, lx), dot(p, ly), dot(p, lz))
//   with lx = bytes (0, 16, 32), ly = (4, 20, 36), lz = (8, 24, 40) (0x298-0x2b8); cascade c's point is
//   t = scale_c * ls + offset_c (scale at 144 + 16c, offset at 208 + 16c; 0x1450-0x160c).
// - The cascade: c (0..2) holds t where max(|t.x|, |t.y|) (and, where word 452 is set, 5 max(0, |t.z - 0.5| - 0.4))
//   is under 0.5 - word44 * dither - word(96 + 4c) * word344 (0x140c-0x1434, 0x1450-0x160c); the finest that holds
//   it, cascade 3 the default (firstbitlow with bit 3 always set, 0x161c). Cascade 0 also needs a per-pixel mask
//   (table 0 +0x140 word 1324, table 0 +0x220: 0x14b4-0x1504) that a point does not have: `first` names the first
//   cascade taken. A point never held by 0..2 takes cascade 3 only where it lies in it, faded to lit from 0.42 to
//   0.48 as the title's own point lookup does (CS_ScreenProbe_RayMiss b48d48f8304e5bd3, its in-scatter's `_12520`);
//   outside that: -1.
// - The compare: uv = (0.5 + t.x, 0.25 (c + 0.5 + t.y)) (0x16e8, 0x16ec, 0x1740), three taps at the offsets
//   (2s r.x, 0.5k r.y), (-k r.x, 0.25s r.y), (0.5s r.x, -0.125k r.y) with s, k the sine and cosine of the dither
//   in turns (0x12fc, 0x1300) and r = words 344, 348 (0x1cb0-0x1d0c), each a bilinear LESSEQUAL compare (sampler
//   word 0x3092: 1 = lit, the reference at or nearer than the stored depth; 0x1d1c-0x1d34), their mean
//   (0x1d54). Taken here by hand with Loads (no sampler: a kept pipeline's static samplers cannot reach it), each
//   tap clamped to its cascade's quarter of the atlas. The reference is t.z less a bias of `bias_texels` of the
//   cascade's texels in its depth (one texel is 1 / (|scale_c.x| width) metres, a metre |scale_c.z| of depth); the
//   title's own bias (0x179c, 0x17e0) takes the pixel's normal, which a point has not.
#ifndef C3NORT_CASCADE_HLSLI
#define C3NORT_CASCADE_HLSLI

Texture2D<float4> casc_atlas : register(t240, space1);

#define CASC_WORDS 116u   // the words the copy holds: bytes 0..463

struct CascCtx
{
    bool valid;
    float3 lx, ly, lz;      // ls = (dot(p, lx), dot(p, ly), dot(p, lz))
    float3 sc[4];
    float3 of[4];
    float3 band;            // per cascade 0..2: word(96 + 4c) * word344, taken off 0.5
    float dither;           // word 44: times the dither, taken off 0.5
    float2 rad;             // words 344, 348: the taps' radius in uv
    bool zterm;             // word 452 set: the depth's term in the inside measure
    float2 dims;
};

float casc_word(uint off) { return asfloat(CASC_LOAD(off)); }

CascCtx casc_make()
{
    CascCtx c;
    c.lx = float3(casc_word(0u), casc_word(16u), casc_word(32u));
    c.ly = float3(casc_word(4u), casc_word(20u), casc_word(36u));
    c.lz = float3(casc_word(8u), casc_word(24u), casc_word(40u));
    [unroll] for (uint i = 0u; i < 4u; i++)
    {
        c.sc[i] = float3(casc_word(144u + 16u * i), casc_word(148u + 16u * i), casc_word(152u + 16u * i));
        c.of[i] = float3(casc_word(208u + 16u * i), casc_word(212u + 16u * i), casc_word(216u + 16u * i));
    }
    c.rad = float2(casc_word(344u), casc_word(348u));
    c.band = float3(casc_word(96u), casc_word(100u), casc_word(104u)) * c.rad.x;
    c.dither = casc_word(44u);
    c.zterm = CASC_LOAD(452u) != 0u;
    uint w, h;
    casc_atlas.GetDimensions(w, h);
    c.dims = float2(w, h);
    // Word 60: the title's gate (0 skips the cascades, 0x1380).
    c.valid = (CASC_LOAD(60u) != 0u) && (w > 0u) && (h >= 4u) && all(isfinite(c.lx)) && all(isfinite(c.ly))
        && all(isfinite(c.lz)) && (c.sc[3].x != 0.0f) && isfinite(c.sc[3].x)
        && all(isfinite(c.sc[0])) && all(isfinite(c.sc[1])) && all(isfinite(c.sc[2])) && all(isfinite(c.sc[3]))
        && all(isfinite(c.of[0])) && all(isfinite(c.of[1])) && all(isfinite(c.of[2])) && all(isfinite(c.of[3]))
        && all(isfinite(c.rad));
    return c;
}

// The inside measure of cascade point t (0x1468-0x1490).
float casc_measure(CascCtx c, float3 t)
{
    float m = max(abs(t.x), abs(t.y));
    return c.zterm ? max(m, 5.00000048f * max(0.0f, abs(t.z - 0.5f) - 0.4f)) : m;
}

// A bilinear LESSEQUAL compare of ref at uv in cascade ci's quarter (1 = lit).
float casc_pcf(CascCtx c, float2 uv, float ref, uint ci)
{
    float2 t = uv * c.dims - 0.5f;
    float2 f = frac(t);
    int2 b = int2(floor(t));
    uint h = uint(c.dims.y);
    int2 lo = int2(0, int(ci * h / 4u));
    int2 hi = int2(int(c.dims.x) - 1, int((ci + 1u) * h / 4u) - 1);
    float l00 = ref <= casc_atlas.Load(int3(clamp(b, lo, hi), 0)).x ? 1.0f : 0.0f;
    float l10 = ref <= casc_atlas.Load(int3(clamp(b + int2(1, 0), lo, hi), 0)).x ? 1.0f : 0.0f;
    float l01 = ref <= casc_atlas.Load(int3(clamp(b + int2(0, 1), lo, hi), 0)).x ? 1.0f : 0.0f;
    float l11 = ref <= casc_atlas.Load(int3(clamp(b + int2(1, 1), lo, hi), 0)).x ? 1.0f : 0.0f;
    return lerp(lerp(l00, l10, f.x), lerp(l01, l11, f.x), f.y);
}

// The lit fraction 0..1 of camera-relative point p (the space of 191e's positions and of the probes), or -1 outside
// every cascade. ci: the cascade taken (4: none); texel: the atlas's depth at the point's own texel (0 outside).
// dither in [0, 1): per point, as the title's per pixel (0x12e8-0x12f8).
float casc_lit(CascCtx c, float3 p, uint first, float bias_texels, float dither, out uint ci, out float texel)
{
    float3 ls = float3(dot(p, c.lx), dot(p, c.ly), dot(p, c.lz));
    ci = 4u;
    texel = 0.0f;
    float3 u = 0.0f;
    float edge = 0.5f - c.dither * dither;
    [unroll] for (uint i = 0u; i < 3u; i++)
    {
        float3 t = c.sc[i] * ls + c.of[i];
        if (ci == 4u && i >= first && casc_measure(c, t) < edge - c.band[i]) { ci = i; u = t; }
    }
    float fade = 0.0f;
    if (ci == 4u)
    {
        float3 t = c.sc[3] * ls + c.of[3];
        float m = casc_measure(c, t);
        if (!(m < 0.48f)) return -1.0f;
        ci = 3u;
        u = t;
        fade = saturate(mad(m, 16.666667938232421875f, -7.0f));
    }
    float2 uv = float2(0.5f + u.x, 0.25f * (float(ci) + 0.5f + u.y));
    int2 at = clamp(int2(uv * c.dims), int2(0, 0), int2(c.dims) - 1);
    texel = casc_atlas.Load(int3(at, 0)).x;
    float ref = u.z - bias_texels * abs(c.sc[ci].z) / max(abs(c.sc[ci].x) * c.dims.x, 1.0e-20f);
    float s, k;
    sincos(6.28318548f * dither, s, k);
    float lit = (casc_pcf(c, uv + float2(2.0f * s * c.rad.x, 0.5f * k * c.rad.y), ref, ci)
        + casc_pcf(c, uv + float2(-k * c.rad.x, 0.25f * s * c.rad.y), ref, ci)
        + casc_pcf(c, uv + float2(0.5f * s * c.rad.x, -0.125f * k * c.rad.y), ref, ci)) / 3.0f;
    return saturate(fade * fade + lit);
}
#endif
