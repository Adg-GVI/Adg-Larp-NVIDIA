// sunshadows.hlsli: what stands in for a shadow ray in the set without ray tracing (CGBJ C3NORT),
// for the sun's and the lights' shadow programs of this folder (RTShadowTrace32*, RaytraceShadows_*,
// TraceShadowRays_Fullres / _Checkerboard). Topic: docs/topics/ray-tracing-off.md "The programs and
// their stand-ins".
//
// A screen-space march of the ray against the depth buffer the program already binds. The title's shadow
// programs all rebuild a pixel's position the same way, from the camera constants of a raw view of their
// table (bytes 8 and 12: the depth's linearisation, z = c8 / (c12 + 1 - depth); bytes 16-48: a 3 x 3
// matrix M whose rows give x, y and z of the position; bytes 76 and 80: one over the target's width and
// height) and a depth texture:
//
//     P = z * M * (2u - 1, 1 - 2v, 1),   u = (x + 0.5) * c76,   v = (y + 0.5) * c80
//
// P is relative to the camera, in the world's axes, and is the space of the programs' ray origins. So a
// point Q of a ray goes back to the screen by the inverse of M: M^-1 Q = z * (2u - 1, 1 - 2v, 1).
//
// The march steps from the ray's t min to its t max (at most SUN_T_LAST metres) in SUN_STEPS steps that
// grow by a constant ratio, so that it is fine near the origin (contact shadows) and reaches far; each
// step's start is offset by a per-pixel fraction (interleaved gradient noise of the origin's pixel), as
// the title's own rays are spread per pixel. A step is a hit where the point lies behind the depth
// buffer's surface by more than a bias and less than a thickness (the surface's own, which grows with its
// distance, or at least the step's depth); the march ends with a miss where the point leaves the screen
// or comes in front of the near plane.
//
// What it cannot see, and the traced ray does: casters off the screen or hidden behind other surfaces,
// the back sides of things (a caster is taken as SUN_THICK_* thick), and anything thinner than a texel.
// The cascade shadow map (table 0 +0x360 of CS_ShadowRenderTiledCascades) would answer those for the sun
// inside the cascades' range; it is not bound in these programs (see each file's header).
//
// Use: the file declares `static SunCtx sun_ctx` filled by sun_ctx_make() at the start of comp_main from
// the views its own table names, then calls sun_march(sun_ctx, origin, direction, t min, t max) in place
// of each query that stands in.

#ifndef C3NORT_SUNSHADOWS_HLSLI
#define C3NORT_SUNSHADOWS_HLSLI

#define SUN_STEPS 28u          // steps per ray
#define SUN_T_FIRST 0.03f      // metres: the first step at least this far from the origin
#define SUN_T_LAST 1500.0f     // metres: the march's reach
#define SUN_NEAR 0.05f         // view z below which a point is in front of the near plane
#define SUN_BIAS_BASE 0.03f    // metres behind the surface before a point counts as occluded,
#define SUN_BIAS_SLOPE 0.003f  //   plus this much per metre of view z (depth precision)
#define SUN_THICK_BASE 0.6f    // a surface's assumed thickness in metres,
#define SUN_THICK_SLOPE 0.05f  //   plus this much per metre of view z,
#define SUN_THICK_MAX 0.25f    //   and a step's own depth counts up to this share of the view z (plus the base)

struct SunCtx
{
    bool valid;
    float3 r0;          // rows of M^-1
    float3 r1;
    float3 r2;
    float c8;           // z = c8 / (c12p1 - depth) for a device depth texture
    float c12p1;
    uint depth_slot;    // the depth texture's heap slot
    uint linear_depth;  // 1: the texture holds z itself
    float2 dims;        // the rendered part of it in texels (the target the program's positions are over)
    uint2 tex;          // the texture's own size
};

struct SunHit
{
    bool hit;
    float t;            // in the ray's own units (its direction's length), as CommittedRayT
};

static SunCtx sun_ctx;

// A dword of a raw view at a byte offset, with the view's shift (README "Descriptors"): the sum's wrap test
// as the translation makes it.
float sun_raw(uint slot, uint shift, uint off)
{
    ByteAddressBuffer b = ResourceDescriptorHeap[slot];
    uint at = off + shift;
    return asfloat(b.Load<uint>(min(((at < shift) ? off : at), 2147483584u) & ~3u));
}

// cam_slot, cam_shift: the camera constants' raw view (its heap slot and the shift of t253 for it);
// depth_slot: the depth texture's heap slot; linear_depth 1 where the texture holds z itself.
SunCtx sun_ctx_make(uint cam_slot, uint cam_shift, uint depth_slot, uint linear_depth)
{
    SunCtx c;
    float m00 = sun_raw(cam_slot, cam_shift, 16u);
    float m01 = sun_raw(cam_slot, cam_shift, 20u);
    float m02 = sun_raw(cam_slot, cam_shift, 24u);
    float m10 = sun_raw(cam_slot, cam_shift, 28u);
    float m11 = sun_raw(cam_slot, cam_shift, 32u);
    float m12 = sun_raw(cam_slot, cam_shift, 36u);
    float m20 = sun_raw(cam_slot, cam_shift, 40u);
    float m21 = sun_raw(cam_slot, cam_shift, 44u);
    float m22 = sun_raw(cam_slot, cam_shift, 48u);
    // The inverse by cofactors.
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
    c.c8 = sun_raw(cam_slot, cam_shift, 8u);
    c.c12p1 = sun_raw(cam_slot, cam_shift, 12u) + 1.0f;
    c.depth_slot = depth_slot;
    c.linear_depth = linear_depth;
    // The rendered part of the depth texture, in texels: the target size the program itself rebuilds
    // positions with (bytes 76 and 80: one over its width and height), not the texture's size. The title
    // renders at a size below its targets' (dynamic resolution: run c3nort1 `upscaler: ... max_render=
    // 2144x896 max_upscale=4296x1800`, screen 3440x1440), so the texture is larger than the picture in it
    // and uv times the texture's size lands on the wrong texels (C3NORT round 2: the shadows of casters on
    // screen were missing). The texture's size bounds the texels read.
    Texture2D<float4> dt = ResourceDescriptorHeap[depth_slot];
    uint w;
    uint h;
    dt.GetDimensions(w, h);
    c.tex = uint2(w, h);
    float iw = sun_raw(cam_slot, cam_shift, 76u);
    float ih = sun_raw(cam_slot, cam_shift, 80u);
    bool inv_ok = (iw > 0.0f) && (ih > 0.0f) && !isinf(iw) && !isinf(ih);
    c.dims = inv_ok ? float2(1.0f / iw, 1.0f / ih) : float2(float(w), float(h));
    c.valid = (det != 0.0f) && !isnan(det) && !isinf(det) && (w != 0u) && (h != 0u) && all(c.dims >= 1.0f);
    return c;
}

// The view z of the depth buffer's surface at uv (0..1 over the target).
float sun_surface_z(SunCtx c, float2 uv)
{
    Texture2D<float4> dt = ResourceDescriptorHeap[c.depth_slot];
    uint2 px = min(uint2(uv * c.dims), min(uint2(c.dims), c.tex) - 1u);
    float d = dt.Load(int3(px, 0)).x;
    if (c.linear_depth != 0u)
    {
        return abs(d);
    }
    float den = c.c12p1 - d;
    // Where the linearisation has no finite answer (the sky of an infinite far plane), nothing occludes.
    return (den != 0.0f) ? abs(c.c8 / den) : 3.0e38f;
}

SunHit sun_march(SunCtx c, float3 origin, float3 direction, float tmin, float tmax)
{
    SunHit r;
    r.hit = false;
    r.t = 0.0f;
    float len = length(direction);
    if (!c.valid || !(len > 0.0f) || any(isnan(origin)) || any(isinf(origin)))
    {
        return r;
    }
    float3 dn = direction / len;
    float t0 = max(max(tmin, 0.0f) * len, SUN_T_FIRST);
    float t1 = min(tmax * len, SUN_T_LAST);
    if (!(t0 < t1))
    {
        return r;
    }
    // The per-pixel fraction: interleaved gradient noise of the origin's pixel.
    float3 qo = float3(dot(c.r0, origin), dot(c.r1, origin), dot(c.r2, origin));
    float jitter = 0.5f;
    if (qo.z > SUN_NEAR)
    {
        float2 po = float2(qo.x / qo.z * 0.5f + 0.5f, 0.5f - 0.5f * (qo.y / qo.z)) * c.dims;
        jitter = frac(52.9829189f * frac(0.06711056f * floor(po.x) + 0.00583715f * floor(po.y)));
    }
    float ratio = pow(t1 / t0, 1.0f / float(SUN_STEPS - 1u));
    float t = t0 * pow(ratio, jitter);
    float zprev = qo.z;
    [loop]
    for (uint i = 0u; i < SUN_STEPS; i++)
    {
        if (t > t1)
        {
            break;
        }
        float3 p = origin + dn * t;
        float3 q = float3(dot(c.r0, p), dot(c.r1, p), dot(c.r2, p));
        if (!(q.z > SUN_NEAR))
        {
            break;
        }
        float2 uv = float2(q.x / q.z * 0.5f + 0.5f, 0.5f - 0.5f * (q.y / q.z));
        if (!(all(uv >= 0.0f) && all(uv < 1.0f)))
        {
            break;
        }
        float zs = sun_surface_z(c, uv);
        float dz = q.z - zs;
        float bias = SUN_BIAS_BASE + SUN_BIAS_SLOPE * q.z;
        float thick = max(SUN_THICK_BASE + SUN_THICK_SLOPE * zs, min(abs(q.z - zprev), SUN_THICK_BASE + SUN_THICK_MAX * zs));
        if ((dz > bias) && (dz < thick))
        {
            r.hit = true;
            r.t = t / len;
            return r;
        }
        zprev = q.z;
        t = t * ratio;
    }
    return r;
}

#endif
