// CGBJ C3NORT icmarch.hlsli (docs/topics/ray-tracing-off.md "Irradiance-cache rays from the cascades"): a ray of an
// irradiance-cache probe (IrradianceCache_GatherVBuffer_WithFar b58eb3ca6ee46427) marched through the title's sun
// cascades (cascade.hlsli: the atlas at t240 and the constants 191e copies), for a ray the gather has no structure
// to trace. The atlas holds, per texel, the depth along the light of the nearest surface the sun meets; a point's
// s = (t.z - D) / |scale.z| is how far (metres along the light) it lies behind that surface: s > 0 in shadow, as
// cascade.hlsli's "ref <= D is lit" for either sign of scale.z.
//
// - The march: geometric steps from ICM_T0 (ICM_STEPS of them, ratio ICM_RATIO: about 21 m), jittered by a hash of
//   the ray's own direction (the title's per-frame jitter of the probe's directions moves it; no noise of its own).
// - A sign change of s between two steps is a surface where s goes to 0 continuously: |s| on the far side (entry)
//   or the near side (exit) within `thick` metres (ICM_THICK_MIN + 2 x the step, up to ICM_THICK_MAX). A larger
//   jump is the side of a shadow volume (the caster far above): counted (jin, jout), not a surface.
//   - lit to shadow (entry, kind 1): the sun-facing top of a surface (a facade's lit side, the ground, a roof seen
//     from above); the hit ICM_ENTRY_BACK before the crossing.
//   - shadow to lit (exit, kind 2): the ray leaves the shade up through what casts it (an awning, a roof, a
//     walkway's ceiling): its underside, ICM_EXIT_BACK before the crossing, the normal turned over.
//   Two bisections place the crossing.
// - The normal: from the atlas texel on the shadow side of the crossing and its +x and +y neighbours (or -x, -y
//   where the step in depth is over ICM_DISC_TEXELS texels' width: an edge), each texel centre taken back to a
//   camera-relative point by the light's matrix's inverse (cofactors, as gi.hlsli's gi_ctx_make), turned toward the
//   sun; a kind 2 normal then turned over. Both edges on an axis or a degenerate cross: -d (nfb). Last, a normal
//   that does not face the probe by 0.05 is bent toward it.
// - The ground (kind 3, ICM_GROUND): a ray that ends its march in shadow going down takes the highest sun-facing
//   kind 1 ground hit of the wave's steep rays (at least two) as a plane, where the plane is within the march.
// - Rays that leave cascades 1-3 or never enter them, and every ray at night (word 60 off), keep the miss.
#ifndef C3NORT_ICMARCH_HLSLI
#define C3NORT_ICMARCH_HLSLI

#define ICM_STEPS 16u
#define ICM_T0 0.30f          // first step, metres
#define ICM_RATIO 1.33f       // geometric steps: 0.3 * 1.33^15.x, about 21 m
#define ICM_THICK_MIN 0.5f
#define ICM_THICK_MAX 3.0f
#define ICM_ENTRY_BACK 0.05f  // an entry hit this far before the crossing (the lit side)
#define ICM_EXIT_BACK 0.25f   // an exit hit this far before the crossing (under the surface)
#define ICM_ALBEDO5 6u        // grey 6/31 = 0.194 in the record's three 5-bit channels
#ifndef ICM_GROUND
#define ICM_GROUND 1          // kind 3 on (1) or off (0)
#endif
#define ICM_DISC_TEXELS 4.0f  // a neighbour's depth step (in texels' width) that counts as an edge

struct IcmHit
{
    uint kind;          // 0 none, 1 entry, 2 exit, 3 ground
    float t;
    float3 n;
    uint why;           // 0 marched, 1 null atlas, 2 no copy, 3 start outside cascades 1-3
    uint jin, jout;     // shadow-volume sides crossed in, out
    bool left;          // the march left the cascades
    bool ended_shadow;  // ended in shadow with no hit (not left)
    bool nfb;           // the normal fell back to -d
    float t_last;       // the last t marched in a cascade
};

// The cascades and the inverse of the light's matrix (rows lx, ly, lz).
struct IcmCtx
{
    CascCtx c;
    float3 r0, r1, r2;
    bool inv_ok;
};

struct IcmSample
{
    float s;
    uint ci;
    int2 px;
    float D;
};

IcmHit icm_none(float3 d, uint why)
{
    IcmHit h;
    h.kind = 0u;
    h.t = 0.0f;
    h.n = -d;
    h.why = why;
    h.jin = 0u;
    h.jout = 0u;
    h.left = false;
    h.ended_shadow = false;
    h.nfb = false;
    h.t_last = 0.0f;
    return h;
}

IcmCtx icm_make(CascCtx c)
{
    IcmCtx ic;
    ic.c = c;
    float m00 = c.lx.x, m01 = c.lx.y, m02 = c.lx.z;
    float m10 = c.ly.x, m11 = c.ly.y, m12 = c.ly.z;
    float m20 = c.lz.x, m21 = c.lz.y, m22 = c.lz.z;
    float a00 = m11 * m22 - m12 * m21;
    float a01 = m02 * m21 - m01 * m22;
    float a02 = m01 * m12 - m02 * m11;
    float a10 = m12 * m20 - m10 * m22;
    float a11 = m00 * m22 - m02 * m20;
    float a12 = m02 * m10 - m00 * m12;
    float a20 = m10 * m21 - m11 * m20;
    float a21 = m01 * m20 - m00 * m21;
    float a22 = m00 * m11 - m01 * m10;
    float det = m00 * a00 + m01 * a10 + m02 * a20;
    float inv = (det != 0.0f) ? (1.0f / det) : 0.0f;
    ic.r0 = float3(a00, a01, a02) * inv;
    ic.r1 = float3(a10, a11, a12) * inv;
    ic.r2 = float3(a20, a21, a22) * inv;
    ic.inv_ok = (det != 0.0f) && isfinite(det) && isfinite(inv);
    return ic;
}

// Light space to camera-relative (a point or a direction).
float3 icm_q(IcmCtx ic, float3 ls) { return float3(dot(ic.r0, ls), dot(ic.r1, ls), dot(ic.r2, ls)); }

uint icm_pcg(uint v)
{
    uint state = v * 747796405u + 2891336453u;
    uint word = ((state >> ((state >> 28u) + 4u)) ^ state) * 277803737u;
    return (word >> 22u) ^ word;
}

void icm_quarter(IcmCtx ic, uint ci, out int2 lo, out int2 hi)
{
    uint h = uint(ic.c.dims.y);
    lo = int2(0, int(ci * h / 4u));
    hi = int2(int(ic.c.dims.x) - 1, int((ci + 1u) * h / 4u) - 1);
}

// s at camera-relative point p: the finest of cascades 1-2 that holds it with 191e's margin (no dither), else
// cascade 3 to 0.48; false outside them.
bool icm_s(IcmCtx ic, float3 p, out IcmSample o)
{
    o.s = 0.0f;
    o.ci = 4u;
    o.px = int2(0, 0);
    o.D = 0.0f;
    CascCtx c = ic.c;
    float3 ls = float3(dot(p, c.lx), dot(p, c.ly), dot(p, c.lz));
    float3 t = 0.0f;
    [unroll] for (uint i = 1u; i < 3u; i++)
    {
        float3 tt = c.sc[i] * ls + c.of[i];
        if (o.ci == 4u && casc_measure(c, tt) < 0.5f - c.band[i]) { o.ci = i; t = tt; }
    }
    if (o.ci == 4u)
    {
        float3 tt = c.sc[3] * ls + c.of[3];
        if (!(casc_measure(c, tt) < 0.48f)) return false;
        o.ci = 3u;
        t = tt;
    }
    float2 uv = float2(0.5f + t.x, 0.25f * (float(o.ci) + 0.5f + t.y));
    int2 lo, hi;
    icm_quarter(ic, o.ci, lo, hi);
    o.px = clamp(int2(uv * c.dims), lo, hi);
    o.D = casc_atlas.Load(int3(o.px, 0)).x;
    float sz = abs(c.sc[o.ci].z);
    if (!(sz > 0.0f)) return false;
    o.s = (t.z - o.D) / sz;
    return isfinite(o.s);
}

// The camera-relative point of an atlas texel's centre at depth D.
float3 icm_texel_point(IcmCtx ic, uint ci, int2 px, float D)
{
    float2 uv = (float2(px) + 0.5f) / ic.c.dims;
    float3 t = float3(uv.x - 0.5f, 4.0f * uv.y - float(ci) - 0.5f, D);
    return icm_q(ic, (t - ic.c.of[ci]) / ic.c.sc[ci]);
}

// The surface's normal at sample a (on the shadow side of a crossing), toward the sun; nfb where it cannot be had.
float3 icm_normal(IcmCtx ic, IcmSample a, out bool nfb)
{
    nfb = true;
    CascCtx c = ic.c;
    uint ci = a.ci;
    float3 sc = c.sc[ci];
    if (!(abs(sc.x) > 0.0f) || !(abs(sc.y) > 0.0f) || !(abs(sc.z) > 0.0f) || !ic.inv_ok) return 0.0f;
    int2 lo, hi;
    icm_quarter(ic, ci, lo, hi);
    float lim = ICM_DISC_TEXELS / (abs(sc.x) * c.dims.x);   // metres
    // x: +1, else -1
    int2 px = clamp(a.px + int2(1, 0), lo, hi);
    float Dx = casc_atlas.Load(int3(px, 0)).x;
    bool okx = (px.x != a.px.x) && (abs(Dx - a.D) / abs(sc.z) <= lim);
    if (!okx)
    {
        px = clamp(a.px - int2(1, 0), lo, hi);
        Dx = casc_atlas.Load(int3(px, 0)).x;
        okx = (px.x != a.px.x) && (abs(Dx - a.D) / abs(sc.z) <= lim);
    }
    int2 py = clamp(a.px + int2(0, 1), lo, hi);
    float Dy = casc_atlas.Load(int3(py, 0)).x;
    bool oky = (py.y != a.px.y) && (abs(Dy - a.D) / abs(sc.z) <= lim);
    if (!oky)
    {
        py = clamp(a.px - int2(0, 1), lo, hi);
        Dy = casc_atlas.Load(int3(py, 0)).x;
        oky = (py.y != a.px.y) && (abs(Dy - a.D) / abs(sc.z) <= lim);
    }
    if (!okx || !oky) return 0.0f;
    float3 q0 = icm_texel_point(ic, ci, a.px, a.D);
    float3 n = cross(icm_texel_point(ic, ci, px, Dx) - q0, icm_texel_point(ic, ci, py, Dy) - q0);
    float nn = dot(n, n);
    if (!(nn > 1.0e-20f) || !isfinite(nn)) return 0.0f;
    n *= rsqrt(nn);
    float3 to_sun = icm_q(ic, float3(0.0f, 0.0f, (sc.z > 0.0f) ? -1.0f : 1.0f));
    if (dot(n, to_sun) < 0.0f) n = -n;
    nfb = false;
    return n;
}

// Two bisections of s on [ta, tb] (sa at ta; its sign differs at tb). shadow: the sample on the shadow side so far
// (the one at tb for an entry, at ta for an exit), moved with the bracket. Returns the bracket's midpoint.
float icm_refine(IcmCtx ic, float3 o, float3 d, float ta, float tb, float sa, inout IcmSample shadow)
{
    [unroll] for (uint r = 0u; r < 2u; r++)
    {
        float m = 0.5f * (ta + tb);
        IcmSample ms;
        if (!icm_s(ic, o + d * m, ms)) break;
        if ((ms.s > 0.0f) == (sa > 0.0f)) { ta = m; sa = ms.s; }
        else tb = m;
        if (ms.s > 0.0f) shadow = ms;
    }
    return 0.5f * (ta + tb);
}

// A normal that does not face the probe (ray direction d) by 0.05 bent toward it.
float3 icm_face(float3 n, float3 d)
{
    if (dot(n, -d) >= 0.05f) return n;
    float3 m = n - d;
    float mm = dot(m, m);
    return (mm > 1.0e-8f) ? m * rsqrt(mm) : -d;
}

// The march of ray o + t d (d of unit length, o camera-relative). ic.c must be valid.
IcmHit icm_march(IcmCtx ic, float3 o, float3 d)
{
    IcmHit h = icm_none(d, 0u);
    uint hs = icm_pcg(asuint(d.x) ^ (asuint(d.y) * 0x9E3779B9u) ^ (asuint(d.z) * 0x85EBCA6Bu));
    float jit = float(hs >> 8u) * (1.0f / 16777216.0f);
    float tp = 0.5f * ICM_T0;
    IcmSample ps;
    if (!icm_s(ic, o + d * tp, ps))
    {
        h.why = 3u;
        return h;
    }
    h.t_last = tp;
    float lr = log2(ICM_RATIO);
    [loop] for (uint k = 0u; k < ICM_STEPS; k++)
    {
        float t = ICM_T0 * exp2((float(k) + jit) * lr);
        IcmSample cs;
        if (!icm_s(ic, o + d * t, cs))
        {
            h.left = true;
            break;
        }
        h.t_last = t;
        float thick = clamp(ICM_THICK_MIN + 2.0f * (t - tp), ICM_THICK_MIN, ICM_THICK_MAX);
        if (ps.s <= 0.0f && cs.s > 0.0f)
        {
            if (cs.s <= thick)
            {
                IcmSample shadow = cs;
                float tc = icm_refine(ic, o, d, tp, t, ps.s, shadow);
                h.kind = 1u;
                h.t = max(tc - ICM_ENTRY_BACK, 0.05f);
                bool nfb;
                float3 n = icm_normal(ic, shadow, nfb);
                h.nfb = nfb;
                h.n = icm_face(nfb ? -d : n, d);
                break;
            }
            h.jin++;
        }
        else if (ps.s > 0.0f && cs.s <= 0.0f)
        {
            if (ps.s <= thick)
            {
                IcmSample shadow = ps;
                float tc = icm_refine(ic, o, d, tp, t, ps.s, shadow);
                h.kind = 2u;
                h.t = max(tc - ICM_EXIT_BACK, 0.05f);
                bool nfb;
                float3 n = icm_normal(ic, shadow, nfb);
                h.nfb = nfb;
                h.n = icm_face(nfb ? -d : -n, d);
                break;
            }
            h.jout++;
        }
        tp = t;
        ps = cs;
    }
    if (h.kind == 0u) h.ended_shadow = (ps.s > 0.0f) && !h.left;
    return h;
}

// Kind 3: every lane of the wave that reaches the record stage calls this (wave operations). A wave is half a probe
// (one origin). found: the wave had a ground height (at least two steep downward sun-facing entry hits).
void icm_ground(inout IcmHit h, bool missed, float3 o, float3 d, out bool found)
{
    bool cand = missed && h.kind == 1u && d.z < -0.7f && h.n.z > 0.7f;
    float g = WaveActiveMax(cand ? (o.z + d.z * h.t) : -3.0e38f);
    found = (WaveActiveCountBits(cand) >= 2u) && (g > -1.0e38f) && isfinite(g);
#if ICM_GROUND
    if (found && missed && h.kind == 0u && h.ended_shadow && d.z < -0.1f && g < o.z)
    {
        float tg = (o.z - g) / (-d.z);
        if (tg <= h.t_last)
        {
            h.kind = 3u;
            h.t = max(tg, 0.05f);
            h.n = float3(0.0f, 0.0f, 1.0f);
            h.ended_shadow = false;
        }
    }
#endif
}

// The record's 32 bits for a surface hit with normal n: the octahedral normal in bits 6-10 (y) and 11-15 (x), the
// grey albedo in 16-20, 21-25, 26-30, valid at 31; bits 0-5 0 (a surface record, no flags, no bits 3-5 term).
uint icm_word(float3 n)
{
    float2 p = n.xy / max(abs(n.x) + abs(n.y) + abs(n.z), 1.0e-20f);
    if (n.z < 0.0f)
    {
        float2 sg = float2(p.x >= 0.0f ? 1.0f : -1.0f, p.y >= 0.0f ? 1.0f : -1.0f);
        p = (1.0f - abs(p.yx)) * sg;
    }
    uint2 e = uint2(clamp(round((p * 0.5f + 0.5f) * 31.0f), 0.0f, 31.0f));
    uint a = ICM_ALBEDO5;
    return (e.y << 6u) | (e.x << 11u) | (a << 16u) | (a << 21u) | (a << 26u) | 0x80000000u;
}
#endif
