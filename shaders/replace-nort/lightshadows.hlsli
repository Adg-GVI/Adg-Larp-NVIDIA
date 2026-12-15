// lightshadows.hlsli (CGBJ C3NORT, family "lightshadows"): what stands in for the shadow rays of local lights
// (CS_TraceShadowRays_*) and of the sun's distant shadow (CS_RTDistantShadowTrace*) when ray tracing is off: a
// march along the ray through the screen's depth buffer (README.md beside this file).
//
// The march needs no input the programs do not already bind. Every one of them rebuilds the pixel's position
// from the same two views (07c93bfb77fecebb's reading, the same loads in the others):
// - the camera's constants, a raw view: dword 8 (`c8`) and 12 (`d1` - 1) turn a depth d into the distance
//   lin = c8 / (d1 - |d|) (07c9 _958 = b8 / (b12 + 1 - |d|); a1b20 takes its |.|). The depth is reversed (the sky
//   is 0: a1b20's `0.0f == _341`; gi.hlsli), so nearer is larger d and b8 < 0, d1 - |d| < 0 for every surface:
//   only the quotient is positive. Here lin = |c8 / (d1 - |d|)|, the near plane |c8| / max(|d1 - 1|, |d1|) (the
//   march asked for b8 > 0 and d1 - |d| > 0 until shadow71, so it never ran: c3nort70play march_hits 0 of 480 M
//   a1b20 rays). Dwords 16..48 are the 3 x 3 matrix M that
//   gives the position from the screen: P = lin * M (nx, ny, 1), rows X (16, 20, 24), Y (28, 32, 36),
//   Z (40, 44, 48) (07c9 _695, _694, _698), nx = 2 b76 (x + 0.5) - 1, ny = 1 - 2 b80 (y + 0.5) (07c9 _678, _672).
//   The position is relative to the camera (07c9 _967 = _698 _958 + 0), as the rays' origins are (07c9's
//   origin _2878.. is the position plus the normal times a bias; the light's position, record +0, is in that
//   space too: _2713 = _308 - _983);
// - the depth texture the position is read from (07c9 table A +3968; the distant programs table B +224).
// A point P of a ray is taken back to the screen by M^-1: (lin nx, lin ny, lin) = M^-1 P, and the depth there
// says whether something visible lies in front of it.
//
// What a march cannot see, against the traced ray: what is off screen, behind the camera or hidden behind
// something else (the depth buffer holds one layer), and the back of a thin occluder (each depth sample is
// taken as an occluder `thick` deep). See-through casters (the alpha tests of the traced candidates) are
// opaque or absent as the depth buffer has them.
//
// With NORT_SHADOW_RAYS defined (the five CS_TraceShadowRays files) this also holds the helpers and types of the
// first set's trace_shadow_rays.hlsli the programs' code uses (from it unchanged: table_cbv, shifted, the
// heap_* views, ShadowRaysPass, ShadowRaysHit, shadow_rays_miss), and the stand-in for its shadow_rays_trace.
// Without it the file using the march must define heap_srv_raw, heap_tex2d and shifted before including this.

#ifdef NORT_SHADOW_RAYS

struct BindlessCBV_1_1_1
{
    float4 _m0[4096];
};

// A table's constant view, by its dword of the table's list (t252): with the top bit set its constants lie in
// the heap view (the raw view of the title's graphics heap as the card reads it in place, at the view heap
// slot after the null slot that ends the title's slots) at the offset in its low 28 bits times 16; otherwise
// the dword is the slot of a raw view that begins at them. Row `row` of them (16 bytes).
static const uint HEAP_VIEW_SLOT = 606783u;
float4 table_cbv(uint e, uint row)
{
    bool placed = (e >> 31u) != 0u;
    ByteAddressBuffer b = ResourceDescriptorHeap[min(placed ? HEAP_VIEW_SLOT : e, 999999u)];
    return asfloat(b.Load4((placed ? (e << 4u) : 0u) + (row << 4u)));
}
// The bytes (0, 4, 8 or 12) by which the raw view at each host view heap slot begins before the
// console's view (larp_shader::emit::SLOT_SHIFTS, t253 space1): added to every byte offset through a
// view from the heap, except where the sum passes 2^32, as the translation does.
ByteAddressBuffer view_shifts : register(t253, space1);
uint shifted(uint slot, uint off) { uint s = view_shifts.Load<uint>(min(slot, 2097151u) * 4); uint b = off + s; return b < s ? off : b; }
ByteAddressBuffer heap_srv_raw(uint i) { ByteAddressBuffer r = ResourceDescriptorHeap[i]; return r; }
RWByteAddressBuffer heap_uav_raw(uint i) { RWByteAddressBuffer r = ResourceDescriptorHeap[i]; return r; }
Texture2D<float4> heap_tex2d(uint i) { Texture2D<float4> r = ResourceDescriptorHeap[i]; return r; }
Texture2DArray<float4> heap_tex2darray(uint i) { Texture2DArray<float4> r = ResourceDescriptorHeap[i]; return r; }
Buffer<float4> heap_buf(uint i) { Buffer<float4> r = ResourceDescriptorHeap[i]; return r; }
RWTexture2D<float> heap_rwtex2d_float(uint i) { RWTexture2D<float> r = ResourceDescriptorHeap[i]; return r; }
RWTexture2D<float4> heap_rwtex2d(uint i) { RWTexture2D<float4> r = ResourceDescriptorHeap[i]; return r; }
RWBuffer<float> heap_rwbuf_float(uint i) { RWBuffer<float> r = ResourceDescriptorHeap[i]; return r; }

uint2 spvTextureSize(Texture2D<float4> Tex, uint Level, out uint Param)
{
    uint2 ret;
    Tex.GetDimensions(Level, ret.x, ret.y, Param);
    return ret;
}

// What the pass gives every candidate of one lane's ray (the first set's; the march reads none of it).
struct ShadowRaysPass
{
    uint records;
    uint palette;
    uint key52;
    uint key53;
    float lod_scale;
    float3 zero_term;
};

// What the code after the walk reads (the first set's trace_shadow_rays.hlsli "ShadowRaysHit").
struct ShadowRaysHit
{
    bool hit;
    float t;
    float i;
    float j;
    uint contribution;
    uint geometry;
    uint primitive;
    uint kind;
    uint count;
    uint cap;
};

// No hit: t max, and the rest 0 (the first set's).
ShadowRaysHit shadow_rays_miss(float tmax)
{
    ShadowRaysHit h;
    h.hit = false;
    h.t = tmax;
    h.i = 0.0f;
    h.j = 0.0f;
    h.contribution = 0u;
    h.geometry = 0u;
    h.primitive = 0u;
    h.kind = 0u;
    h.count = 0u;
    h.cap = 0u;
    return h;
}

#endif // NORT_SHADOW_RAYS

#ifndef NORT_NO_MARCH

// ---- the march ----

// The camera as the programs read it (above), and the depth texture's slot.
struct NortCamera
{
    float3x3 inv;     // M^-1
    float c8;         // b8 (below 0 with the title's reversed depth)
    float near_;      // the near plane: |b8| / max(|b12|, |b12 + 1|)
    float d1;         // b12 + 1
    float2 inv_size;  // b76, b80: one over the picture's width and height in pixels
    uint depth;       // the depth texture's heap slot
    bool ok;          // M has an inverse and the constants are numbers
};

NortCamera nort_camera(uint cam, uint depth)
{
    ByteAddressBuffer b = heap_srv_raw(cam);
    float m00 = asfloat(b.Load<uint>(shifted(cam, 16u)));
    float m01 = asfloat(b.Load<uint>(shifted(cam, 20u)));
    float m02 = asfloat(b.Load<uint>(shifted(cam, 24u)));
    float m10 = asfloat(b.Load<uint>(shifted(cam, 28u)));
    float m11 = asfloat(b.Load<uint>(shifted(cam, 32u)));
    float m12 = asfloat(b.Load<uint>(shifted(cam, 36u)));
    float m20 = asfloat(b.Load<uint>(shifted(cam, 40u)));
    float m21 = asfloat(b.Load<uint>(shifted(cam, 44u)));
    float m22 = asfloat(b.Load<uint>(shifted(cam, 48u)));
    // The inverse by cofactors.
    float c00 = m11 * m22 - m12 * m21;
    float c01 = m12 * m20 - m10 * m22;
    float c02 = m10 * m21 - m11 * m20;
    float det = m00 * c00 + m01 * c01 + m02 * c02;
    float r = 1.0f / det;
    NortCamera c;
    c.inv = float3x3(
        c00 * r, (m02 * m21 - m01 * m22) * r, (m01 * m12 - m02 * m11) * r,
        c01 * r, (m00 * m22 - m02 * m20) * r, (m02 * m10 - m00 * m12) * r,
        c02 * r, (m01 * m20 - m00 * m21) * r, (m00 * m11 - m01 * m10) * r);
    c.c8 = asfloat(b.Load<uint>(shifted(cam, 8u)));
    c.d1 = asfloat(b.Load<uint>(shifted(cam, 12u))) + 1.0f;
    c.near_ = abs(c.c8) / max(max(abs(c.d1 - 1.0f), abs(c.d1)), 1.0e-20f);
    c.inv_size = float2(asfloat(b.Load<uint>(shifted(cam, 76u))), asfloat(b.Load<uint>(shifted(cam, 80u))));
    c.depth = depth;
    c.ok = (abs(det) > 1e-30f) && !isnan(det) && !isinf(r) && (c.near_ > 0.0f) && isfinite(c.near_)
        && isfinite(c.d1) && all(c.inv_size > 0.0f) && all(c.inv_size < 1.0f);
    return c;
}

// The distance the depth buffer holds at a pixel (07c9 _958, its size: the signs above); 0 where it holds nothing
// (the sky, d = 0, or a depth whose distance has no finite answer).
float nort_depth_distance(NortCamera c, int2 px)
{
    float d = abs(heap_tex2d(c.depth).Load(int3(px, 0)).x);
    float den = c.d1 - d;
    return ((d == 0.0f) || (den == 0.0f)) ? 0.0f : abs(c.c8 / den);
}

// A hash of a position, for the march's start (0 to 1).
float nort_jitter(float3 p)
{
    uint3 u = asuint(p);
    uint h = u.x * 73856093u ^ u.y * 19349663u ^ u.z * 83492791u;
    h ^= h >> 16u;
    h *= 0x7feb352du;
    h ^= h >> 15u;
    h *= 0x846ca68bu;
    h ^= h >> 16u;
    return float(h >> 8u) * (1.0f / 16777216.0f);
}

// The march: from `origin` along the unit `dir`, the points at s in [s0, s1] (camera-relative), `steps` of
// them spaced closer near the start (contact shadows need the near ones most). A point counts as hidden when
// the depth buffer at its pixel holds a surface in front of it by more than `bias` and less than `thick`
// (each grown with the distance: a surface's depth spreads more per pixel far away), `thick` plus the depth the
// ray swept away from the camera since the point before (shadow73: the surface lies in the depth the step
// crossed, so the step passed through it; capped at 10 m until then, a far step of 50-100 m stepped over every hill and block it entered,
// c3nort72play past cascade 3: 1-8 % shadowed against 18-62 % in it at 08:00). The march ends with no
// hit at a point behind the camera's near plane or off the picture. Returns the first hidden point's s, or
// -1 for none. casc74: the first `near_steps` points lie evenly (jittered) over [s0, s_near], the rest closer near
// s_near over [s_near, s1]: a short caster's noon shadow (a car's, a prop's: the casters cascade 3 is drawn without)
// lies within a few metres of the ray's start, where 32 points over 1500 m put 3 in the first 12 m.
// shadow77: where `s_mid` lies past s_near, the next `mid_steps` points lie evenly over [s_near, s_mid] and only the
// rest over [s_mid, s1]: a far receiver's casters (a house, a tree: tens of metres along a low sun's ray) lie where 20
// points over 16-1500 m put 3 points 11-18 m apart (55-130 pixels at 400 m); s_mid at s_near: as before.
float nort_march(NortCamera c, float3 origin, float3 dir, float s0, float s1, uint steps, float thick0, float thick_k,
                 float s_near, uint near_steps, float s_mid, uint mid_steps)
{
    if (!c.ok || !(s0 < s1) || any(isnan(origin)) || any(isnan(dir)) || isnan(s0) || isnan(s1))
    {
        return -1.0f;
    }
    float2 size = 1.0f / c.inv_size;
    float j = nort_jitter(origin);
    float lprev = mul(c.inv, origin + dir * s0).z;
    float sn = clamp(s_near, s0, s1);
    uint nn = (sn > s0) ? min(near_steps, steps) : 0u;
    float sm = clamp(s_mid, sn, s1);
    uint nm = (sm > sn) ? min(mid_steps, steps - nn) : 0u;
    uint nt = nn + nm;
    [loop]
    for (uint i = 0u; i < steps; i++)
    {
        float s;
        if (i < nn)
        {
            s = s0 + (sn - s0) * ((float(i) + j) / float(nn));
        }
        else if (i < nt)
        {
            s = sn + (sm - sn) * ((float(i - nn) + j) / float(nm));
        }
        else
        {
            float f = (float(i - nt) + j) / float(steps - nt);
            s = sm + (s1 - sm) * f * f;
        }
        float3 p = origin + dir * s;
        float3 w = mul(c.inv, p);
        float lin = w.z;
        if (!(lin > c.near_ * 1.01f))
        {
            break;
        }
        float2 ndc = w.xy / lin;
        float2 pix = float2((ndc.x + 1.0f) * 0.5f, (1.0f - ndc.y) * 0.5f) * size;
        if (any(pix < 0.0f) || any(pix >= size))
        {
            break;
        }
        float scene = nort_depth_distance(c, int2(pix));
        // The depth the ray swept away from the camera since the last point: a surface in it was passed through, not
        // stepped over. A step towards the camera crossed no surface in front of its point (both points lie behind
        // it): its sweep is none (shadow-check73; with |.| a far step shadowed a ray 50-90 m behind what hid it).
        float swept = max(lin - lprev, 0.0f);
        lprev = lin;
        float bias = 0.02f + 0.004f * lin;
        float thick = thick0 + thick_k * lin + swept;
        float behind = lin - scene;
        if ((scene > 0.0f) && (behind > bias) && (behind < thick))
        {
            return s;
        }
    }
    return -1.0f;
}

#ifdef NORT_SHADOW_RAYS

// ---- the local lights' march (lamps72; docs/topics/ray-tracing-off.md "The programs and their stand-ins") ----
// The title's own ray (07c9 at its two walks): origin the shaded point plus its normal times the title's bias
// (_2219: 0.01-0.05, more past 75 m), or for a translucent surface lit from behind its point moved back through it
// (_2864); direction the unit vector to the light's sample point (_2767.., from the light's position, record +0, or
// an area light's point); t min 0.001 (1 + the light's word) (+ 3 x the pixel's size, _2744); t max that point's
// distance less the light's radius words and the normal's share of the bias (_2934): the ray ends at the light.
// Counters at NORT_LIGHT_COUNTS_AT (the five files' .inputs, one block alike): rays, marched, camera_off, hits, left
// (the march left the picture or passed the near plane before its end), self_kept (rays where a point hidden by the
// receiver's own plane was not taken as a hit), hits_at_origin (hits within a pixel of the origin's: what self-
// shadowing would leave), far_rays (t max over 100 m).
#ifndef NORT_LIGHT_COUNTS_AT
#error "NORT_LIGHT_COUNTS_AT: the counters' byte of the five CS_TraceShadowRays files (their .inputs)"
#endif
#ifdef LARP_COUNTS
#ifndef NORT_LARP_COUNTS_DECLARED
#define NORT_LARP_COUNTS_DECLARED
globallycoherent RWByteAddressBuffer larp_counts : register(u252, space1);
#endif
#endif
static uint4 nlm_n0 = uint4(0u, 0u, 0u, 0u); // per lane: rays, marched, camera_off, hits
static uint4 nlm_n1 = uint4(0u, 0u, 0u, 0u); //           left, self_kept, hits_at_origin, far_rays

// After comp_main, at the top level (every lane of the wave there): one sum of each vector, added in the sums' order
// (each check's right side before its left).
void nort_light_flush()
{
#ifdef LARP_COUNTS
    uint4 a = WaveActiveSum(nlm_n0);
    uint4 b = WaveActiveSum(nlm_n1);
    if (WaveIsFirstLane())
    {
        [unroll] for (uint k = 0u; k < 8u; k++)
        {
            uint v = (k < 4u) ? a[k] : b[k - 4u];
            if (v != 0u) { uint64_t p; larp_counts.InterlockedAdd64(NORT_LIGHT_COUNTS_AT + 8u * k, uint64_t(v), p); }
        }
    }
#endif
}

// The receiver's plane as the depth buffer has it around the origin's pixel `o`: a depth (the raw value, which a
// plane has affine across the picture) and its slope per pixel, each axis from the side nearer the centre's own
// (a silhouette on the other side is not the receiver's). `ok` false off the picture's inner pixels or on the sky.
struct NortPlane
{
    bool ok;
    float2 c;   // the centre pixel
    float d;    // its raw depth (|d|)
    float2 g;   // the slope per pixel
};

NortPlane nort_receiver(NortCamera c, int2 o)
{
    NortPlane r;
    r.ok = false;
    r.c = float2(o);
    r.d = 0.0f;
    r.g = float2(0.0f, 0.0f);
    float2 size = 1.0f / c.inv_size;
    if (any(o < int2(1, 1)) || any(float2(o) >= size - 1.0f))
    {
        return r;
    }
    Texture2D<float4> t = heap_tex2d(c.depth);
    float d0 = abs(t.Load(int3(o, 0)).x);
    float xp = abs(t.Load(int3(o + int2(1, 0), 0)).x) - d0;
    float xm = d0 - abs(t.Load(int3(o - int2(1, 0), 0)).x);
    float yp = abs(t.Load(int3(o + int2(0, 1), 0)).x) - d0;
    float ym = d0 - abs(t.Load(int3(o - int2(0, 1), 0)).x);
    r.g = float2((abs(xp) < abs(xm)) ? xp : xm, (abs(yp) < abs(ym)) ? yp : ym);
    r.d = d0;
    r.ok = d0 > 0.0f;
    return r;
}

// Whether the surface the depth buffer has at pixel q (at distance `scene`) lies on the receiver's plane: then it is
// the receiver itself (or a surface flush with it), which a ray leaving the plane towards the light cannot meet.
bool nort_on_plane(NortCamera c, NortPlane r, int2 q, float scene)
{
    float d = r.d + dot(r.g, float2(q) - r.c);
    float den = c.d1 - d;
    float lin = ((d <= 0.0f) || (den == 0.0f)) ? 0.0f : abs(c.c8 / den);
    return r.ok && (lin > 0.0f) && (abs(scene - lin) < 0.02f + 0.005f * scene);
}

// The march for a light's ray (as nort_march: 16 points from s0 to s1 closer near the start, a point hidden when the
// depth buffer has a surface in front of it by more than the bias and less than the thickness), with the receiver's
// plane left out: a hidden point whose surface is the receiver's plane is no hit (at a grazing view a pixel's depth
// spreads over more than the bias, and the first points lie just over the receiver). The plane is read once, at the
// first hidden point. Returns the first hidden point's s, or -1.
float nort_light_march(NortCamera c, float3 origin, float3 dir, float s0, float s1)
{
    float2 size = 1.0f / c.inv_size;
    float3 wo = mul(c.inv, origin);
    int2 opix = int2(-4, -4);
    if (wo.z > c.near_ * 1.01f)
    {
        opix = int2(floor(float2((wo.x / wo.z + 1.0f) * 0.5f, (1.0f - wo.y / wo.z) * 0.5f) * size));
    }
    NortPlane pl;
    pl.ok = false;
    pl.c = float2(0.0f, 0.0f);
    pl.d = 0.0f;
    pl.g = float2(0.0f, 0.0f);
    bool read = false;
    bool kept = false;
    float j = nort_jitter(origin);
    float last = s0;
    float hit = -1.0f;
    [loop]
    for (uint i = 0u; i < 16u; i++)
    {
        float f = (float(i) + j) / 16.0f;
        float s = s0 + (s1 - s0) * f * f;
        float3 w = mul(c.inv, origin + dir * s);
        float lin = w.z;
        float2 pix = float2((w.x / lin + 1.0f) * 0.5f, (1.0f - w.y / lin) * 0.5f) * size;
        if (!(lin > c.near_ * 1.01f) || any(pix < 0.0f) || any(pix >= size))
        {
            nlm_n1.x += 1u;
            break;
        }
        int2 q = int2(pix);
        float scene = nort_depth_distance(c, q);
        float stride = min(abs(s - last) * 1.5f, 2.0f);
        last = s;
        float behind = lin - scene;
        if ((scene > 0.0f) && (behind > 0.02f + 0.004f * lin) && (behind < max(0.3f + 0.02f * lin, stride)))
        {
            if (!read)
            {
                pl = nort_receiver(c, opix);
                read = true;
            }
            if (nort_on_plane(c, pl, q, scene))
            {
                kept = true;
                continue;
            }
            nlm_n0.w += 1u;
            nlm_n1.z += all(abs(q - opix) <= int2(1, 1)) ? 1u : 0u;
            hit = s;
            break;
        }
    }
    nlm_n1.y += kept ? 1u : 0u;
    return hit;
}

// The stand-in for the first set's shadow_rays_trace (and _at): the shadow ray of a local light, from the
// shaded point towards the light over [t min, t max], as a march (above). It stops short of the light by a
// tenth of the ray (at least 0.1, at most 1): the depth buffer has the lamp's own body there (its housing, a
// car's lamp glass), which the traced ray leaves out by the owner match of its candidate body. Past 1500 m the
// march sees nothing (as the distant one's).
// A hit is given as an opaque occluder the code after the walk takes as such: the hit kind 0xFE (a front face,
// what a back-face-culled shadow ray finds), I and J 0, and a record index r = contribution & 0x3FFF + geometry
// far past the records (0x3FFF + 0xFFFFFF; r * 116 = 1,948,057,368 bytes): the code after X reads record r's
// words +8, +4, +20, +88 there, which read 0 past a view's end, and with all of them 0 every path of it (the
// owner's word at heap +1808 equal to +8 or not) gives the light no transmission: shadowed (07c9 _16039 = 0 or
// _16037 = sqrt(0)). The walk's cap is never reached (count and cap 0).
ShadowRaysHit nort_shadow_rays_trace(NortCamera c, float3 origin, float tmin, float3 direction, float tmax)
{
    ShadowRaysHit h = shadow_rays_miss(tmax);
    nlm_n0.x += 1u;
    nlm_n1.w += (tmax > 100.0f) ? 1u : 0u;
    if (!c.ok)
    {
        nlm_n0.z += 1u;
        return h;
    }
    float t0 = max(tmin, 0.0f);
    float t1 = min(tmax - clamp(0.1f * tmax, 0.1f, 1.0f), 1500.0f);
    if (!(t0 < t1) || any(isnan(origin)) || any(isnan(direction)))
    {
        return h;
    }
    nlm_n0.y += 1u;
    float s = nort_light_march(c, origin, direction, t0, t1);
    if (s >= 0.0f)
    {
        h.hit = true;
        h.t = s;
        h.contribution = 0x3FFFu;
        h.geometry = 0xFFFFFFu;
        h.kind = 254u;
    }
    return h;
}

// The first set's two calls, with the camera in place of the structure: the pass's values (the candidate
// body's) and the hit kind and bound the walk is entered with are not needed by the march.
ShadowRaysHit shadow_rays_trace_at(NortCamera c, float3 origin, float tmin, float3 direction, float tmax,
                                   ShadowRaysPass p, SamplerState s0, uint kind, float bound)
{
    return nort_shadow_rays_trace(c, origin, tmin, direction, tmax);
}
ShadowRaysHit shadow_rays_trace(NortCamera c, float3 origin, float tmin, float3 direction, float tmax,
                                ShadowRaysPass p, SamplerState s0)
{
    return nort_shadow_rays_trace(c, origin, tmin, direction, tmax);
}

// The camera and depth of the CS_TraceShadowRays programs: user data 4 and 5 (`ud`, the program's
// asuint(cb[1]).xy) are the byte offsets of tables A and B in the table lists (t252, `lists`); the depth
// texture is table A's view at +3968 (07c9 _390), the camera's constants table B's at +192 (07c9 _503).
// The local lights' march never ran before lamps72 (the signs above until shadow71, then held off by a define).
NortCamera nort_shadow_rays_camera(ByteAddressBuffer lists, uint2 ud)
{
    uint depth = min(lists.Load<uint>(min(((ud.x + 3968u) >> 5u) << 2u, 2147483584u)), 999999u);
    uint cam = min(lists.Load<uint>(min(((ud.y + 192u) >> 5u) << 2u, 2147483584u)), 999999u);
    return nort_camera(cam, depth);
}

#endif // NORT_SHADOW_RAYS

// The camera and depth of the distant sun-shadow programs (CS_RTDistantShadowTrace*): user data 5 (`ud_b`,
// the program's asuint(cb[1]).y, a1b20 _89) is the byte offset of table B in the table lists (t252,
// `lists`); the camera's constants are table B's view at +128 (a1b20 _97: the same words 8..48, 76, 80 as
// above, a1b20 _704, _663, _667, _719, _475, _474), the depth table B's at +224 (a1b20 _319).
NortCamera nort_distant_camera(ByteAddressBuffer lists, uint ud_b)
{
    uint depth = min(lists.Load<uint>(min(((ud_b + 224u) >> 5u) << 2u, 2147483584u)), 999999u);
    uint cam = min(lists.Load<uint>(min(((ud_b + 128u) >> 5u) << 2u, 2147483584u)), 999999u);
    return nort_camera(cam, depth);
}

#endif // NORT_NO_MARCH

#ifdef NORT_DISTANT_CASCADE
// ---- the distant sun shadow from the title's cascades (docs/topics/ray-tracing-off.md "Distant sun shadow from the
// cascades") ----
// With its distant trace the title's screen shadow takes cascades 0-2 only: CS_ShadowRenderTiledCascades and its
// family take cascade 3 into their fade only where word 140 of the cascades' constants is not 3 (191e 0x25d0-0x25e8,
// again at 0x5c58-0x5c70), fade the cascades out over 0.42-0.48 of the outermost's measure, and from 0.36 on multiply
// by the distant trace's result (0x6e0; 0x26d8-0x2aa8). The distant programs trace exactly the pixels past 0.36 of
// cascades 0-2 (a1b20 _873, rows 9-11 and 13-15 of the constants). Without rays the march finds little there, so the
// sun's shadows ended at cascade 2's edge. Here a distant ray takes the title's cascades first: cascade 2 where it
// still holds the point, else cascade 3 (cascade.hlsli, the atlas CS_ShadowRenderTiledCascades draws, t240 by the
// .inputs; the cascades' constants are the program's own, table B +0x180: the view 191e reads at its table 1 +0xe0),
// shadowed with the cascades' lit fraction's complement as its chance (the title's history and upsampling average the
// rays); a ray the cascades leave lit, or past cascade 3, is marched (shadow73: every band). Cascade 2 and more so 3
// are coarse (their texels and 2 of them as bias drop a car's, a pole's or a tree's shadow), and what neither holds
// the march sees on the screen: as the traced ray, either finds the caster. Until shadow73 the march came in only
// from 0.36 of cascade 3 (shadow71): c3nort72play (08:00, 747-808 s) a1b20 shadowed cascade 2 >= 46-58 %, 3 32-46 %,
// past it 4-8 %; at noon (345-436 s) 1782 cascade 2 >= 49-53 %, 3 0.4-0.7 %: where the sun's shadows end.
// Counters at NORT_DISTANT_COUNTS_AT (the file's .inputs), added in this order (each check's right side first):
// c2_rays, c3_rays, out_rays (the band that answered; out: past cascade 3, or no constants, gate word 60 off or no
// atlas), c2_shaded, c3_shaded, out_shaded (shadowed, by the cascade or the march), out_far (shadow77: out_rays whose
// end lies past 600 m from the camera, where the console's near-scene trace ends; until then c3_empty, cascade 3's rays
// over an empty texel: 0-0.009 of c3_rays in c3nort76play's 08:00 windows), march_hits (shadowed by the march where the cascades said
// lit). The shares c2_shaded / c2_rays, c3_shaded / c3_rays and out_shaded / out_rays name the line.
#ifndef NORT_DISTANT_COUNTS_AT
#error "NORT_DISTANT_COUNTS_AT: the file's counters' byte (its .inputs)"
#endif
#define NDC_BIAS_TEXELS 2.0f    // as f607's probes; the ray's end is already off the surface (a1b20 _1077: half _916)
#define NDC_FIRST 2u            // the finest cascade taken: 0-1 hold no pixel the distant programs trace
#define NDC_FAR_M 600.0f        // shadow77: out_far, past the console's near-scene trace (screenshadow.FarDist 600)
static uint ndc_cb;             // table B's dword for +0x180: the cascades' constants
#define CASC_LOAD(off) asuint(table_cbv(ndc_cb, (off) >> 4u)[((off) >> 2u) & 3u])
#include "cascade.hlsli"
static CascCtx ndc_casc;
static bool ndc_ok;
static uint ndc_ci;             // the band of the last ray's end: 2, 3, or 4 (past cascade 3, or no cascades)
static uint4 ndc_n0;            // per lane: c2_rays, c3_rays, out_rays, c2_shaded
static uint4 ndc_n1;            //           c3_shaded, out_shaded, out_far, march_hits

#if defined(LARP_COUNTS) && !defined(NORT_LARP_COUNTS_DECLARED)
#define NORT_LARP_COUNTS_DECLARED
globallycoherent RWByteAddressBuffer larp_counts : register(u252, space1);
#endif

// Before comp_main, at the top level: the constants and the atlas, once a thread.
void nort_distant_begin(ByteAddressBuffer lists, uint ud_b)
{
    ndc_cb = lists.Load<uint>(min(((ud_b + 384u) >> 5u) << 2u, 2147483584u));
    ndc_casc = casc_make();
    ndc_ok = ndc_casc.valid;
    ndc_ci = 4u;
    ndc_n0 = uint4(0u, 0u, 0u, 0u);
    ndc_n1 = uint4(0u, 0u, 0u, 0u);
}

// After comp_main, at the top level (every lane of the wave there): one sum of each vector, added in the sums' order,
// which puts each check's right side before its left (a copy back may land between two adds).
void nort_distant_flush()
{
#ifdef LARP_COUNTS
    uint4 a = WaveActiveSum(ndc_n0);
    uint4 b = WaveActiveSum(ndc_n1);
    if (WaveIsFirstLane())
    {
        [unroll] for (uint k = 0u; k < 8u; k++)
        {
            uint v = (k < 4u) ? a[k] : b[k - 4u];
            if (v != 0u) { uint64_t p; larp_counts.InterlockedAdd64(NORT_DISTANT_COUNTS_AT + 8u * k, uint64_t(v), p); }
        }
    }
#endif
}

// A distant ray's answer, counted in its band (ndc_ci); by_march: the march's hit where the cascades said lit.
void ndc_shaded(bool by_march)
{
    if (ndc_ci == 2u) ndc_n0.w += 1u; else if (ndc_ci == 3u) ndc_n1.x += 1u; else ndc_n1.y += 1u;
    ndc_n1.w += by_march ? 1u : 0u;
}

// A hash of a point's bits and a salt, 0 to 1 (the title's camera jitter moves a pixel's point every frame).
float ndc_hash(float3 p, uint salt)
{
    uint3 u = asuint(p);
    uint h = (u.x * 73856093u) ^ (u.y * 19349663u) ^ (u.z * 83492791u) ^ (salt * 0x9e3779b9u);
    h ^= h >> 16u;
    h *= 0x7feb352du;
    h ^= h >> 15u;
    h *= 0x846ca68bu;
    h ^= h >> 16u;
    return float(h >> 8u) * (1.0f / 16777216.0f);
}

// The ray's end e (the shaded point off its surface): 1 shadowed by the cascades, 0 lit by them, -1 not theirs (no
// constants or atlas, or past cascade 3). s: metres from e to the caster. Counts the ray in its band.
int ndc_cascades(float3 e, out float s)
{
    s = 0.0f;
    ndc_ci = 4u;
    uint ci = 4u;
    float texel = 0.0f;
    float lit = ndc_ok ? casc_lit(ndc_casc, e, NDC_FIRST, NDC_BIAS_TEXELS, ndc_hash(e, 1u), ci, texel) : -1.0f;
    if (lit < 0.0f)
    {
        ndc_n0.z += 1u;
        ndc_n1.z += (dot(e, e) > NDC_FAR_M * NDC_FAR_M) ? 1u : 0u;
        return -1;
    }
    ndc_ci = ci;
    if (ci == 3u) ndc_n0.y += 1u; else ndc_n0.x += 1u;
    if (ndc_hash(e, 2u) >= lit)
    {
        float3 ls = float3(dot(e, ndc_casc.lx), dot(e, ndc_casc.ly), dot(e, ndc_casc.lz));
        float3 tc = ndc_casc.sc[ci] * ls + ndc_casc.of[ci];
        s = max((tc.z - texel) / max(abs(ndc_casc.sc[ci].z), 1.0e-20f), 0.05f);
        return 1;
    }
    return 0;
}

#ifdef NORT_DISTANT_LISTS_AT
// ---- who draws the screen's sun shadow (siblings75; docs/topics/ray-tracing-off.md "Distant sun shadow from the
// cascades") ----
// The title sorts the screen's 16 x 16 tiles into 25 lists a frame: CS_ShadowUnifiedClearRaster 0c028454b58543f0
// clears the tiles' words and sets the 25 indirect args (32 bytes each, cap62off 0x1926af700) to (0, 1, 1);
// 9991e29feaa26e3e writes each tile's word; eae3498e6553afa8 counts each list's tiles (by word: bit 0 work; bit 1 a
// cascade still holds part of the tile, else Misc; bit 10 alpha, bit 11 PPPC, CB where bit 9 is clear and bit 4 or bit 8
// of its constant word 0 is set; a second list 18 + bit 6 + 2 bit 13 where bit 2 or bit 13 is set);
// 1b665832ef2a0ca6 makes each list's first place and the args; b8f3f7979d6bbc50 fills the lists. List 0 is
// CS_ShadowRenderTiledCascades 191ecaed66eea3b1, 1 CS_ShadowRenderTiledMisc 65de113e23fa4fdd, 2 ...CascadesCB
// be6ce5d849d51127, 3 ...MiscCB 804b342cb4b9d1e9, 4-7 ...CascadesAlpha, ...CascadesAlphaCB, ...MiscAlpha, ...MiscHair,
// 18-21 the distant traces (17829ac71aab4e8d, a1b20bc47e3c9597, afeea48bbb9913ad, e8c962358d862e3f). Every one of
// lists 0-7, and the PPPC four, reads the distant answer (table 0 +0x6e0) where the tile's word has bit 2 or 13, as
// 191e does.
// The distant programs bind the lists' buffer at table B +0x40 (a1b20 _175): 25 entries of 8 bytes, word 0 the list's
// first place (the sum of the counts before it, 1b66 0x1d0-0x2b8), word 1 its tiles. Thread 0 of group 0 of the
// counting distant program (lists 18, 19, 21: afeea counts nothing) of the lowest non-empty of them adds, once a
// frame (a frame with no tile on 18, 19 or 21, or on list 20 alone, adds nothing), in the sums' order (each check's
// right side first): frames, tiles (list 16's first place: lists 0-15 by the
// title's sum), the tiles of lists 0, 1, 2, 3, 4-15 and 18-21. No wave operation: one thread decides alone.
// group: the dispatch's group (gl_WorkGroupID.x plus user data 7, the part's first group); thread: the group's index.
void nort_distant_lists(ByteAddressBuffer lists, uint ud_b, uint group, uint thread)
{
#ifdef LARP_COUNTS
    if (group != 0u || thread != 0u)
    {
        return;
    }
    uint slot = min(lists.Load<uint>(min(((ud_b + 64u) >> 5u) << 2u, 2147483584u)), 999999u);
    uint own = asuint(table_cbv(lists.Load<uint>(min(((ud_b + 352u) >> 5u) << 2u, 2147483584u)), 0u).x) & 31u;
    ByteAddressBuffer b = heap_srv_raw(slot);
    uint c18 = b.Load<uint>(shifted(slot, 8u * 18u + 4u));
    uint c19 = b.Load<uint>(shifted(slot, 8u * 19u + 4u));
    bool first = (own == 18u) || ((own == 19u) && (c18 == 0u)) || ((own == 21u) && (c18 == 0u) && (c19 == 0u));
    if (!first)
    {
        return;
    }
    uint other = 0u;
    [loop] for (uint k = 4u; k < 16u; k++)
    {
        other += b.Load<uint>(shifted(slot, 8u * k + 4u));
    }
    uint distant = 0u;
    [loop] for (uint d = 18u; d < 22u; d++)
    {
        distant += b.Load<uint>(shifted(slot, 8u * d + 4u));
    }
    uint v[8] = { 1u, b.Load<uint>(shifted(slot, 8u * 16u)), b.Load<uint>(shifted(slot, 4u)),
                  b.Load<uint>(shifted(slot, 8u + 4u)), b.Load<uint>(shifted(slot, 16u + 4u)),
                  b.Load<uint>(shifted(slot, 24u + 4u)), other, distant };
    [unroll] for (uint i = 0u; i < 8u; i++)
    {
        if (v[i] != 0u) { uint64_t p; larp_counts.InterlockedAdd64(NORT_DISTANT_LISTS_AT + 8u * i, uint64_t(v[i]), p); }
    }
#endif
}
#endif // NORT_DISTANT_LISTS_AT
#endif // NORT_DISTANT_CASCADE

// ---- a ray query that traces no structure ----

// NortQuery stands where a first-set file declares a RayQuery, so the code around the query is kept as it is:
// its TraceRayInline is one of the two below, its Proceed() gives no candidate (the candidate loop's body is
// never run), and the committed getters give the stand-in's result.
// - NortMiss: a miss (nothing committed).
// - NortSunMarch: the distant sun shadow's ray. Those rays run from 4096 back along the light's direction
//   towards the shaded point and end t min short of it (a1b20 site 1: origin = the point - 4096 L, t max =
//   4096 - t min), so the march starts at the ray's end, E = origin + t max L, and goes towards the sun (-L)
//   over the ray's length (at most 1500: the march leaves the picture long before), 32 points; a hidden point
//   at s from E is committed at t = t max - s, as the traced ray's hit at that point. The committed record
//   index is 0 (contribution and geometry 0): every site after which it is read (a1b20, e8c9, 17829, afeea:
//   the size test of the record, R +8 against heap +1808 and R +88's extent) counts any hit as shadow and
//   uses the record only for the flag that asks for the neighbour's trace, which then marches too.
//   With NORT_DISTANT_CASCADE the title's cascades answer first (above); every ray they leave lit is marched.
//   casc74: 12 of the 32 points over the first 16 m (a car's or a prop's noon shadow: cascade 3 is drawn without
//   them, cap62off: 8 kinds of program draw into it against 47 into cascade 2), the other 20 over the rest.
//   shadow77: from a receiver past 64 m along the view, the next 12 evenly up to a quarter of its distance (at most
//   128 m: a 30 m caster under a 15-degree sun), the last 8 over the rest (c3nort76play at 08:00: past cascade 3 the
//   march shadowed 0.01-0.20 of the rays, cascade 3 0.21-0.71).
#define NORT_SUN_MARCH_NEAR_M 16.0f
#define NORT_SUN_MARCH_NEAR_STEPS 12u
#define NORT_SUN_MARCH_MID_SHARE 0.25f
#define NORT_SUN_MARCH_MID_MAX_M 128.0f
#define NORT_SUN_MARCH_MID_STEPS 12u
struct NortQuery
{
    bool hit;
    float t;

    void NortMiss()
    {
        hit = false;
        t = 0.0f;
    }

#ifndef NORT_NO_MARCH
    void NortSunMarch(NortCamera c, RayDesc r)
    {
        hit = false;
        t = r.TMax;
        if (!(r.TMin < r.TMax) || any(isnan(r.Origin)) || any(isnan(r.Direction)))
        {
            return;
        }
        float3 e = r.Origin + r.Direction * r.TMax;
#ifdef NORT_DISTANT_CASCADE
        float sc;
        if (ndc_cascades(e, sc) == 1)
        {
            ndc_shaded(false);
            hit = true;
            t = r.TMax - min(sc, r.TMax - r.TMin);
            return;
        }
#endif
        float s_mid = min(NORT_SUN_MARCH_MID_SHARE * mul(c.inv, e).z, NORT_SUN_MARCH_MID_MAX_M);
        float s = nort_march(c, e, -r.Direction, 0.0f, min(r.TMax - r.TMin, 1500.0f), 32u, 1.0f, 0.05f,
                             NORT_SUN_MARCH_NEAR_M, NORT_SUN_MARCH_NEAR_STEPS, s_mid, NORT_SUN_MARCH_MID_STEPS);
#ifdef NORT_DISTANT_CASCADE
        if (s >= 0.0f)
        {
            ndc_shaded(true);
        }
#endif
        if (s >= 0.0f)
        {
            hit = true;
            t = r.TMax - s;
        }
    }
#endif

    bool Proceed() { return false; }
    void Abort() {}
    void CommitNonOpaqueTriangleHit() {}
    uint CandidateType() { return 1u; } // never read: Proceed() gives no candidate
    float CandidateTriangleRayT() { return 0.0f; }
    uint CandidateInstanceContributionToHitGroupIndex() { return 0u; }
    uint CandidateGeometryIndex() { return 0u; }
    uint CandidateInstanceID() { return 0u; }
    uint CommittedStatus() { return hit ? 1u : 0u; } // COMMITTED_TRIANGLE_HIT, COMMITTED_NOTHING
    float CommittedRayT() { return t; }
    uint CommittedInstanceContributionToHitGroupIndex() { return 0u; }
    uint CommittedGeometryIndex() { return 0u; }
};
