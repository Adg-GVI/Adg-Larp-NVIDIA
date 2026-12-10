// lightshadows.hlsli (CGBJ C3NORT, family "lightshadows"): what stands in for the shadow rays of local lights
// (CS_TraceShadowRays_*) and of the sun's distant shadow (CS_RTDistantShadowTrace*) when ray tracing is off: a
// march along the ray through the screen's depth buffer (README.md beside this file).
//
// The march needs no input the programs do not already bind. Every one of them rebuilds the pixel's position
// from the same two views (07c93bfb77fecebb's reading, the same loads in the others):
// - the camera's constants, a raw view: dword 8 (`near`) and 12 (`d1` - 1) turn a depth d into the distance
//   lin = near / (d1 - |d|) (07c9 _958 = b8 / (b12 + 1 - |d|)); dwords 16..48 are the 3 x 3 matrix M that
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
    float near_;      // b8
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
    c.near_ = asfloat(b.Load<uint>(shifted(cam, 8u)));
    c.d1 = asfloat(b.Load<uint>(shifted(cam, 12u))) + 1.0f;
    c.inv_size = float2(asfloat(b.Load<uint>(shifted(cam, 76u))), asfloat(b.Load<uint>(shifted(cam, 80u))));
    c.depth = depth;
    c.ok = (abs(det) > 1e-30f) && !isnan(det) && !isinf(r) && (c.near_ > 0.0f)
        && all(c.inv_size > 0.0f) && all(c.inv_size < 1.0f);
    return c;
}

// The distance the depth buffer holds at a pixel (07c9 _958); 0 where it holds nothing (the sky, d = 0).
float nort_depth_distance(NortCamera c, int2 px)
{
    float d = abs(heap_tex2d(c.depth).Load(int3(px, 0)).x);
    float den = c.d1 - d;
    return ((d == 0.0f) || !(den > 0.0f)) ? 0.0f : (c.near_ / den);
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
// (each grown with the distance: a surface's depth spreads more per pixel far away). The march ends with no
// hit at a point behind the camera's near plane or off the picture. Returns the first hidden point's s, or
// -1 for none.
float nort_march(NortCamera c, float3 origin, float3 dir, float s0, float s1, uint steps, float thick0, float thick_k,
                 float stride_cap)
{
    if (!c.ok || !(s0 < s1) || any(isnan(origin)) || any(isnan(dir)) || isnan(s0) || isnan(s1))
    {
        return -1.0f;
    }
    float2 size = 1.0f / c.inv_size;
    float j = nort_jitter(origin);
    float last = s0;
    [loop]
    for (uint i = 0u; i < steps; i++)
    {
        float f = (float(i) + j) / float(steps);
        float s = s0 + (s1 - s0) * f * f;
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
        // How far in depth the ray moved since the last point: the occluder must be at least that deep, or the
        // march steps over it.
        float stride = min(abs(s - last) * 1.5f, stride_cap);
        last = s;
        float bias = 0.02f + 0.004f * lin;
        float thick = max(thick0 + thick_k * lin, stride);
        float behind = lin - scene;
        if ((scene > 0.0f) && (behind > bias) && (behind < thick))
        {
            return s;
        }
    }
    return -1.0f;
}

#ifdef NORT_SHADOW_RAYS

// The stand-in for the first set's shadow_rays_trace (and _at): the shadow ray of a local light, from the
// shaded point towards the light over [t min, t max], as a march (above). It stops short of the light by a
// tenth of the ray (at least 0.1, at most 1): the depth buffer has the lamp's own body there (its housing, a
// car's lamp glass), which the traced ray leaves out by the owner match of its candidate body.
// A hit is given as an opaque occluder the code after the walk takes as such: the hit kind 0xFE (a front face,
// what a back-face-culled shadow ray finds), I and J 0, and a record index r = contribution & 0x3FFF + geometry
// far past the records (0x3FFF + 0xFFFFFF; r * 116 = 1,948,057,368 bytes): the code after X reads record r's
// words +8, +4, +20, +88 there, which read 0 past a view's end, and with all of them 0 every path of it (the
// owner's word at heap +1808 equal to +8 or not) gives the light no transmission: shadowed (07c9 _16039 = 0 or
// _16037 = sqrt(0)). The walk's cap is never reached (count and cap 0).
ShadowRaysHit nort_shadow_rays_trace(NortCamera c, float3 origin, float tmin, float3 direction, float tmax)
{
    ShadowRaysHit h = shadow_rays_miss(tmax);
    float t0 = max(tmin, 0.0f);
    float t1 = tmax - clamp(0.1f * tmax, 0.1f, 1.0f);
    float s = nort_march(c, origin, direction, t0, t1, 16u, 0.3f, 0.02f, 2.0f);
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

// ---- a ray query that traces no structure ----

// NortQuery stands where a first-set file declares a RayQuery, so the code around the query is kept as it is:
// its TraceRayInline is one of the two below, its Proceed() gives no candidate (the candidate loop's body is
// never run), and the committed getters give the stand-in's result.
// - NortMiss: a miss (nothing committed).
// - NortSunMarch: the distant sun shadow's ray. Those rays run from 4096 back along the light's direction
//   towards the shaded point and end t min short of it (a1b20 site 1: origin = the point - 4096 L, t max =
//   4096 - t min), so the march starts at the ray's end, E = origin + t max L, and goes towards the sun (-L)
//   over the ray's length (at most 1500: the march leaves the picture long before), 24 points; a hidden point
//   at s from E is committed at t = t max - s, as the traced ray's hit at that point. The committed record
//   index is 0 (contribution and geometry 0): every site after which it is read (a1b20, e8c9, 17829, afeea:
//   the size test of the record, R +8 against heap +1808 and R +88's extent) counts any hit as shadow and
//   uses the record only for the flag that asks for the neighbour's trace, which then marches too.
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
        float s = nort_march(c, e, -r.Direction, 0.0f, min(r.TMax - r.TMin, 1500.0f), 24u, 1.0f, 0.03f, 10.0f);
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
