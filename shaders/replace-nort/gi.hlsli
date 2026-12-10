// gi.hlsli: the screen-space march of the miss passes in the set without ray tracing (CGBJ C3NORT, gi family):
// CS_ScreenProbe_RayMiss (b48d48f8304e5bd3, the screen probes' diffuse rays: bounce light) and CS_RayMiss
// (06bb6e728c7c99bf, the reflections' rays). Topic: docs/topics/ray-tracing-off.md "The programs and their
// stand-ins".
//
// Neither pass binds a picture of the lit scene, and the probes' pass binds no depth of the screen. larp hands
// them in (shaders/replace/README.md "Inputs from other programs", the `.inputs` file beside each of the two):
//   t240: CS_CacheScreenSpaceRadiance's output (e6d8226a6870f577, its user-data dword 5 table, byte 0x40): the
//         lit picture at half the render size, R11G11B10_FLOAT 1072x448 for 2144x896 (run c3nort4). Both passes
//         run before it in a frame (c3nort4 frame 4605: 06bb, then 130d, b48d, e6d8), so they read the last
//         frame's cache.
//   t241, t242: the scene's device depth, the view CS_InitDepthPyramid3x4 (57e22fc89b753d80) and
//         CS_InitDepthPyramid2x2 (3102e95d21de2555) read at their user-data dword 5 table, byte 0x20
//         (c3nort4: R32G8X24_TYPELESS 2144x896, .x the float depth). The first with a view is read.
// Until a source has dispatched, larp binds a null view there: GetDimensions answers 0 and the pass keeps the
// title's miss value.
//
// How the title itself takes a screen hit's light (the decode this file follows):
// - Probe rays: CS_ScreenProbes_EvaluateRayRequests (aff1236477734c5c), the title's own screen trace of the
//   probe rays (not dispatched in c3nort4). On a hit at uv it moves uv by the motion vectors (table 4 +0x820,
//   pixels: uv + mv / render size), refuses the hit when that leaves the screen, refuses a hit whose surface
//   faces away from the ray (its normal . direction > 0), samples its radiance texture there, multiplies by
//   word 0 of the raw view at table 4 +0x4c0 and then by word 1 of table 4 +0x2e0 before the RGB9E5 store. The
//   miss pass b48d scales its miss light by the same word 1 of +0x2e0. Table 4 of b48d has the layout of the
//   GI passes: its 30 entries in common with CS_ScreenProbes_ResolveGBuffer (75aa1158d1443760) are read as
//   the same kinds, and EvaluateRayRequests agrees on its 6 in common with both.
// - Reflection rays: CS_ResolveScreenSpace (130d3d04172e5456, sr_tracing like 06bb) multiplies its picture by
//   word 0 of the raw view at table 4 +0x2c0, then by word 1 of +0x2c0 before its store, as 06bb scales its miss
//   light by word 1 of +0x2c0; it moves pixels by the motion vectors at table 4 +0x840 (pixels). 06bb's table 4
//   has 130d's layout (their 25 entries in common are read as the same kinds).
// So a hit's light is cache * decode (gi_ctx_make's `decode`: word 0 of +0x4c0 for b48d, of +0x2c0 for 06bb),
// and the pass multiplies it by its own store scale as it does its miss light.
//
// Positions are those of the title's own programs (sunshadows.hlsli): P = z * M * (2u - 1, 1 - 2v, 1) from the
// camera constants' raw view the pass binds (bytes 8 and 12: z = c8 / (c12 + 1 - depth), the linearisation 06bb
// and EvaluateRayRequests apply to their depths; bytes 16-48: M; 76 and 80: one over the render size), relative
// to the camera in the world's axes. The depth is reversed (EvaluateRayRequests counts a ray as behind the
// surface where its device depth is below the buffer's); the march compares linear z, so either way holds.
// A step is a hit where the point lies behind the depth buffer's surface by more than a bias and less than a
// thickness (at least the step's own depth extent, as the title's thickness is one step's); it ends with a miss
// where the point leaves the screen or comes in front of the near plane. A hit is refused (the ray keeps the
// title's miss value) where the surface faces away from the ray (normal from the depth around the hit) or the
// motion vectors move it off the screen.
// What it cannot see: the light of surfaces off the screen or hidden from the camera.
//
// Cost: GI_STEPS depth loads, then at a hit three depth loads, one motion-vector load and one cache load.

#ifndef C3NORT_GI_HLSLI
#define C3NORT_GI_HLSLI

Texture2D<float4> gi_radiance : register(t240, space1);
Texture2D<float4> gi_depth_a : register(t241, space1);
Texture2D<float4> gi_depth_b : register(t242, space1);

#define GI_STEPS 16u           // steps per ray
#define GI_T_LAST 250.0f       // metres: the march's reach
#define GI_NEAR 0.05f          // view z below which a point is in front of the near plane
#define GI_BIAS_BASE 0.05f     // metres behind the surface before a point counts as behind it,
#define GI_BIAS_SLOPE 0.004f   //   plus this much per metre of view z
#define GI_THICK_BASE 0.10f    // a surface's least assumed thickness in metres,
#define GI_THICK_SLOPE 0.01f   //   plus this much per metre of view z; a step's own depth extent if larger,
#define GI_THICK_MAX 0.25f     //   up to this share of the view z

struct GiCtx
{
    bool valid;         // camera, depth and cache all there
    float3 m0;          // rows of M
    float3 m1;
    float3 m2;
    float3 r0;          // rows of M^-1
    float3 r1;
    float3 r2;
    float c8;
    float c12p1;
    uint depth;         // 1: gi_depth_a, 2: gi_depth_b
    float2 dims;        // the render size in pixels (the depth's rendered part)
    uint2 dtex;         // the depth texture's own size
    uint2 rtex;         // the cache's own size
    uint mv;            // the motion vectors' heap slot
    bool has_mv;        // the motion vectors' view is there and at least the render size
    float decode;       // the cache's light times this is the pass's light before its store scale
};

struct GiHit
{
    bool hit;           // the march's light stands for the ray
    bool marched;       // the march ran (inputs and camera there)
    bool refused_face;  // a step hit a surface facing away from the ray
    bool refused_off;   // a step hit, and the motion vectors moved it off the screen
    float t;            // metres along the unit direction
    float3 light;       // the cache's light at the hit, decoded (before the pass's store scale)
};

// The view heap's places as the runtime's translations clamp to them (../replace/README.md "Bindings"): the
// heap's null slot, and the heap view (the title's graphics heap in place, read by the top bit) at the slot
// after the null slot that ends the title's slots. CGBJ C3NORT (`docs/topics/ray-tracing-off.md` "The dark
// shade"): the miss passes came from an offline translation without these (the heap view at slot 1), so
// every read of a constant by its place went to slot 1's view.
#define GI_NULL_SLOT 999999u
#define GI_HEAP_VIEW 606783u

float gi_raw(uint slot, uint shift, uint off)
{
    ByteAddressBuffer b = ResourceDescriptorHeap[min(slot, GI_NULL_SLOT)];
    uint at = off + shift;
    return asfloat(b.Load<uint>(min(((at < shift) ? off : at), 2147483584u) & ~3u));
}

// The heap slot of the view at byte `entry` of a view table whose user-data dword is `base` (README "Bindings":
// the table's list in t252), as the translation reads it.
uint gi_table_slot(uint base, uint entry)
{
    return table_lists.Load<uint>((min((((base + entry) >> 5u) << 2u), 2147483584u) >> 2u) * 4);
}

// Word at byte `off` of the raw view at byte `entry` of that table, as the translation reads a raw view (a
// slot with the top bit set: the heap view at the slot times 16; otherwise its shift in t253).
float gi_table_word(uint base, uint entry, uint off)
{
    uint e = gi_table_slot(base, entry);
    bool top = (e >> 31u) != 0u;
    uint shift = top ? (e << 4u) : view_shifts.Load<uint>((min((min(e, 2097151u) << 2u), 2147483584u) >> 2u) * 4);
    uint at = off + shift;
    return asfloat(heap_ByteAddressBuffer(min(top ? GI_HEAP_VIEW : e, GI_NULL_SLOT)).Load<uint>((min(((at < shift) ? off : at), 2147483584u) >> 2u) * 4));
}

// cam_slot, cam_shift: the camera constants' raw view of the pass (its heap slot and its t253 shift); table4:
// the pass's user-data dword 4 (its table 0); mv_entry: the motion vectors' byte in that table; decode: the
// pass's word for the cache's light (see the head of this file).
GiCtx gi_ctx_make(uint cam_slot, uint cam_shift, uint table4, uint mv_entry, float decode)
{
    GiCtx c;
    float m00 = gi_raw(cam_slot, cam_shift, 16u);
    float m01 = gi_raw(cam_slot, cam_shift, 20u);
    float m02 = gi_raw(cam_slot, cam_shift, 24u);
    float m10 = gi_raw(cam_slot, cam_shift, 28u);
    float m11 = gi_raw(cam_slot, cam_shift, 32u);
    float m12 = gi_raw(cam_slot, cam_shift, 36u);
    float m20 = gi_raw(cam_slot, cam_shift, 40u);
    float m21 = gi_raw(cam_slot, cam_shift, 44u);
    float m22 = gi_raw(cam_slot, cam_shift, 48u);
    c.m0 = float3(m00, m01, m02);
    c.m1 = float3(m10, m11, m12);
    c.m2 = float3(m20, m21, m22);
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
    c.r0 = float3(a00, a01, a02) * inv;
    c.r1 = float3(a10, a11, a12) * inv;
    c.r2 = float3(a20, a21, a22) * inv;
    c.c8 = gi_raw(cam_slot, cam_shift, 8u);
    c.c12p1 = gi_raw(cam_slot, cam_shift, 12u) + 1.0f;
    uint w;
    uint h;
    gi_depth_a.GetDimensions(w, h);
    c.depth = 1u;
    if ((w == 0u) || (h == 0u))
    {
        gi_depth_b.GetDimensions(w, h);
        c.depth = 2u;
    }
    c.dtex = uint2(w, h);
    uint rw;
    uint rh;
    gi_radiance.GetDimensions(rw, rh);
    c.rtex = uint2(rw, rh);
    float iw = gi_raw(cam_slot, cam_shift, 76u);
    float ih = gi_raw(cam_slot, cam_shift, 80u);
    bool inv_ok = (iw > 0.0f) && (ih > 0.0f) && !isinf(iw) && !isinf(ih);
    c.dims = inv_ok ? float2(1.0f / iw, 1.0f / ih) : float2(float(w), float(h));
    c.mv = gi_table_slot(table4, mv_entry);
    uint mw;
    uint mh;
    heap_Texture2D_float4(c.mv).GetDimensions(mw, mh);
    c.has_mv = (float(mw) >= c.dims.x) && (float(mh) >= c.dims.y);
    c.decode = decode;
    bool decode_ok = (decode > 0.0f) && !isinf(decode);
    c.valid = (det != 0.0f) && !isnan(det) && !isinf(det) && (w != 0u) && (h != 0u) && (rw != 0u) && (rh != 0u)
        && all(c.dims >= 1.0f) && decode_ok;
    return c;
}

float gi_depth_at(GiCtx c, uint2 px)
{
    return (c.depth == 1u) ? gi_depth_a.Load(int3(px, 0)).x : gi_depth_b.Load(int3(px, 0)).x;
}

float gi_linear(GiCtx c, float d)
{
    float den = c.c12p1 - d;
    return (den != 0.0f) ? abs(c.c8 / den) : 3.0e38f;
}

uint2 gi_pixel(GiCtx c, float2 uv)
{
    return min(uint2(uv * c.dims), min(uint2(c.dims), c.dtex) - 1u);
}

float gi_surface_z(GiCtx c, float2 uv)
{
    return gi_linear(c, gi_depth_at(c, gi_pixel(c, uv)));
}

// The camera-relative position of pixel px's surface (the pixel's centre).
float3 gi_position(GiCtx c, uint2 px)
{
    float z = gi_linear(c, gi_depth_at(c, px));
    float2 uv = (float2(px) + 0.5f) / c.dims;
    float3 s = float3(2.0f * uv.x - 1.0f, 1.0f - 2.0f * uv.y, 1.0f) * z;
    return float3(dot(c.m0, s), dot(c.m1, s), dot(c.m2, s));
}

// The surface's normal at px from the depth around it (the neighbour of each axis nearer in depth), facing the
// camera.
float3 gi_normal(GiCtx c, uint2 px)
{
    uint2 last = min(uint2(c.dims), c.dtex) - 1u;
    float3 p = gi_position(c, px);
    float3 px1 = gi_position(c, uint2(min(px.x + 1u, last.x), px.y));
    float3 px0 = gi_position(c, uint2((px.x > 0u) ? (px.x - 1u) : 0u, px.y));
    float3 py1 = gi_position(c, uint2(px.x, min(px.y + 1u, last.y)));
    float3 py0 = gi_position(c, uint2(px.x, (px.y > 0u) ? (px.y - 1u) : 0u));
    float3 dx = (dot(px1 - p, px1 - p) < dot(p - px0, p - px0)) ? (px1 - p) : (p - px0);
    float3 dy = (dot(py1 - p, py1 - p) < dot(p - py0, p - py0)) ? (py1 - p) : (p - py0);
    float3 n = cross(dx, dy);
    float l = length(n);
    if (!(l > 0.0f))
    {
        return float3(0.0f, 0.0f, 0.0f);
    }
    n = n / l;
    return (dot(n, p) > 0.0f) ? -n : n;
}

// origin and direction in the camera-relative world space of the pass; t0, t1 in metres along the unit
// direction; jitter in [0, 1) offsets the steps per ray.
GiHit gi_march(GiCtx c, float3 origin, float3 direction, float t0, float t1, float jitter)
{
    GiHit r;
    r.hit = false;
    r.marched = false;
    r.refused_face = false;
    r.refused_off = false;
    r.t = 0.0f;
    r.light = float3(0.0f, 0.0f, 0.0f);
#ifdef GI_PLAIN
    // CGBJ C3NORT: the plain translation (`docs/topics/ray-tracing-off.md` "State"): no march, every
    // ray keeps the title's own value, and the inputs, unread, leave the compiled program.
    return r;
#endif
    float len = length(direction);
    if (!c.valid || !(len > 0.0f) || any(isnan(origin)) || any(isinf(origin)))
    {
        return r;
    }
    float3 dn = direction / len;
    t1 = min(t1, GI_T_LAST);
    if (!(t0 > 0.0f) || !(t0 < t1))
    {
        return r;
    }
    r.marched = true;
    float3 qo = float3(dot(c.r0, origin), dot(c.r1, origin), dot(c.r2, origin));
    float ratio = pow(t1 / t0, 1.0f / float(GI_STEPS - 1u));
    float t = t0 * pow(ratio, jitter);
    float zprev = qo.z;
    [loop]
    for (uint i = 0u; i < GI_STEPS; i++)
    {
        if (t > t1)
        {
            break;
        }
        float3 p = origin + dn * t;
        float3 q = float3(dot(c.r0, p), dot(c.r1, p), dot(c.r2, p));
        if (!(q.z > GI_NEAR))
        {
            break;
        }
        float2 uv = float2(q.x / q.z * 0.5f + 0.5f, 0.5f - 0.5f * (q.y / q.z));
        if (!(all(uv >= 0.0f) && all(uv < 1.0f)))
        {
            break;
        }
        uint2 px = gi_pixel(c, uv);
        float zs = gi_linear(c, gi_depth_at(c, px));
        float dz = q.z - zs;
        float bias = GI_BIAS_BASE + GI_BIAS_SLOPE * q.z;
        float thick = max(GI_THICK_BASE + GI_THICK_SLOPE * zs, min(abs(q.z - zprev), GI_THICK_MAX * zs));
        if ((dz > bias) && (dz < thick))
        {
            // The title's tests (EvaluateRayRequests): the surface must face the ray, and the hit moved by the
            // motion vectors to the last frame's picture must stay on the screen.
            float3 n = gi_normal(c, px);
            if (dot(n, dn) > 0.0f)
            {
                r.refused_face = true;
                return r;
            }
            float2 uvp = uv;
            if (c.has_mv)
            {
                float2 mv = heap_Texture2D_float4(c.mv).Load(int3(px, 0)).xy;
                if (all(abs(mv) < c.dims))
                {
                    uvp = uv + mv / c.dims;
                }
            }
            if (!(all(uvp >= 0.0f) && all(uvp <= 1.0f)))
            {
                r.refused_off = true;
                return r;
            }
            // The cache is at half the render size (CS_CacheScreenSpaceRadiance's texel covers 2 x 2 pixels).
            uint2 rp = min(uint2(uvp * c.dims * 0.5f), c.rtex - 1u);
            float3 l = gi_radiance.Load(int3(rp, 0)).xyz * c.decode;
            if (all(l >= 0.0f) && !any(isnan(l)) && !any(isinf(l)))
            {
                r.hit = true;
                r.t = t;
                r.light = l;
            }
            return r;
        }
        zprev = q.z;
        t = t * ratio;
    }
    return r;
}

// Interleaved gradient noise of two integers: the per-ray fraction of the steps.
float gi_jitter(uint a, uint b)
{
    return frac(52.9829189f * frac(0.06711056f * float(a & 4095u) + 0.00583715f * float(b & 4095u)));
}

float gi_luma(float3 l)
{
    return dot(l, float3(0.2125f, 0.7154f, 0.0721f));
}

// Counters for a run (GI_COUNTS: defined where the file's .inputs has a `counts` line, which has the build
// define LARP_COUNTS and larp bind its counters' buffer at u252 space1, read every 30 s; README "Counters",
// docs/topics/ray-tracing-off.md "Counters"). The layout, as the .inputs line names it for larp's
// line: per pass at byte GI_COUNTS_AT (b48d 0, 06bb 128) of a RWByteAddressBuffer at
// u252 space1, eight 64-bit sums since the start: 0 rays the march ran for, 1 of them taking the march's light,
// 2 refused by the facing test, 3 refused off the screen, 4 the hits' luma (stored units, x1024), 5 the title's
// miss luma of the same rays (x1024), 6 the title's miss luma of all marched rays (x1024), 7 rays not marched
// (inputs not there yet, or 06bb's gi_front). Self-check: 1 + 2 + 3 <= 0, and 0 + 7 = the pass's threads that
// reach the store; 4 / 1 against 5 / 1 is how much brighter or darker a hit is than the title's value for the
// same rays.
#if defined(LARP_COUNTS) && !defined(GI_COUNTS)
#define GI_COUNTS
#endif
#ifdef GI_COUNTS
RWByteAddressBuffer gi_counts : register(u252, space1);

void gi_count(GiHit h, float3 stored_hit, float3 stored_title)
{
    uint64_t lh = uint64_t(clamp(gi_luma(stored_hit), 0.0f, 1.0e6f) * 1024.0f);
    uint64_t lt = uint64_t(clamp(gi_luma(stored_title), 0.0f, 1.0e6f) * 1024.0f);
    uint64_t v[8];
    v[0] = WaveActiveSum(uint64_t(h.marched ? 1u : 0u));
    v[1] = WaveActiveSum(uint64_t(h.hit ? 1u : 0u));
    v[2] = WaveActiveSum(uint64_t(h.refused_face ? 1u : 0u));
    v[3] = WaveActiveSum(uint64_t(h.refused_off ? 1u : 0u));
    v[4] = WaveActiveSum(h.hit ? lh : 0ull);
    v[5] = WaveActiveSum(h.hit ? lt : 0ull);
    v[6] = WaveActiveSum(h.marched ? lt : 0ull);
    v[7] = WaveActiveSum(uint64_t(h.marched ? 0u : 1u));
    if (WaveIsFirstLane())
    {
        [unroll]
        for (uint k = 0u; k < 8u; k++)
        {
            uint64_t o;
            gi_counts.InterlockedAdd64(GI_COUNTS_AT + 8u * k, v[k], o);
        }
    }
}

// CGBJ C3NORT round 3: at the very top of the pass, before any branch: 8 every thread, 9 those that pass the
// title's first ray-count test (a ray to shade). Self-check: 9 <= 8.
void gi_count_entry(bool with_ray)
{
    uint64_t t = WaveActiveSum(uint64_t(1u));
    uint64_t r = WaveActiveSum(uint64_t(with_ray ? 1u : 0u));
    if (WaveIsFirstLane())
    {
        uint64_t o;
        gi_counts.InterlockedAdd64(GI_COUNTS_AT + 64u, t, o);
        gi_counts.InterlockedAdd64(GI_COUNTS_AT + 72u, r, o);
    }
}
#else
void gi_count(GiHit h, float3 stored_hit, float3 stored_title)
{
}

void gi_count_entry(bool with_ray)
{
}
#endif

#endif
