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
//   t243: the pixels' bounce light of an earlier frame, the history CS_ScreenProbes_TemporalResolve reads
//         (34fb51b8a0312e82, user-data dword 5 table, byte 0x120): the light CS_FinalGather gathers from the
//         probes, divided by pi there, so a mean radiance; the resolve scales it by word 0 of table 4 +0x4c0
//         as EvaluateRayRequests scales its picture, so it takes the same decode.
//         06bb's t243 (GI_INSTANCES) is instead the title's picture of its instances (gi_in_room_px).
//   t245: the last frame's view depth in metres (its sign a mark), the texture the title's own screen trace of the
//         probe rays (cb6adcc6da2613ff, user-data dword 5 table, byte 0xa0) tests its hits against.
//   t246: t243's history as it stood after the last frame (`pair`: the title keeps two and swaps them; the one its
//         resolve last read, t243, is two frames old when these passes run).
//   t247: the frames that light was gathered over, bits 0-3 (the same resolve, byte 0x80, `pair`): 1 where the resolve
//         took no history, up to 15. It keeps a stand-in from a young place; gi_guide's `young` is no longer counted
//         (ghost57: 34fb counts its young and seeded pixels there).
// A light of the last frame is taken only where the surface there was the one asked about (gi_same;
// docs/topics/ray-tracing-off.md "The last frame's light").
// Until a source has dispatched, larp binds a null view there: GetDimensions answers 0 and the pass keeps the
// title's miss value.
//
// Indoors (docs/topics/ray-tracing-off.md "Indoors"): the title's miss light is the world light grid's (b48d)
// or the open sky's (06bb). A grid cell gets its room from rays that hit (the hit programs vote, the cell takes
// the room at 32 votes), so without rays every cell stays outside: b48d refuses them all for a pixel in a room
// and its missed rays are black, and 06bb's are open sky whatever is around. A ray that missed the screen
// in a room would have met the room's own walls: the part of the room off the screen is taken to be as bright
// as the part on it. It takes the mean light of the rays from room pixels that did hit (or saw the sky through
// a window), a running mean, a step every GI_ROOM_RAYS of them, kept in the counters' buffer (GI_ROOM_AT), and for
// GI_LOCAL of it the bounce light an earlier frame gathered at the ray's own pixel (gi_guide), so that corners
// and window sides differ. The mean grows only by what the walls reflect, so it settles. The pixel's own bounce
// light alone does not do: with 0.7 of it the room stayed near black (run c3nort16, one ray in ten hits), and
// with 0.95 it ran away (c3nort17: 0.4, then 1.5, then 176, outdoors 14).
// A reflected ray meets one wall, whose light is its colour times what it receives: GI_WALL.
// The light of see-through things (particles, glass: CS_GatherAlphaVBuffer 36f04a4ed0ad1d9b, then CS_ShadeAlpha)
// is open sky in a room for the same reason. Its trace writes the shading record itself: a cell of a closed-in
// pixel (06bb's own test) keeps the miss with its tint at the room's light over the sky's; the sky's luma comes
// from 06bb through the counters' buffer (GI_SKY_AT).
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

#include "roommap.hlsli"

Texture2D<float4> gi_radiance : register(t240, space1);
Texture2D<float4> gi_depth_a : register(t241, space1);
Texture2D<float4> gi_depth_b : register(t242, space1);
#ifdef GI_INSTANCES
// 06bb (refl72): t243 is the title's picture of its instances (gi_in_room_px), not the bounce light two frames old.
Texture2D<float4> gi_instances : register(t243, space1);
#else
Texture2D<float4> gi_bounce : register(t243, space1);
#endif
Texture2D<float4> gi_z_last : register(t245, space1);
Texture2D<float4> gi_bounce_last : register(t246, space1);
Texture2D<uint> gi_frames_last : register(t247, space1);

#define GI_STEPS 16u           // steps per ray
#define GI_T_LAST 250.0f       // metres: the march's reach
#define GI_NEAR 0.05f          // view z below which a point is in front of the near plane
#define GI_BIAS_BASE 0.05f     // metres behind the surface before a point counts as behind it,
#define GI_BIAS_SLOPE 0.004f   //   plus this much per metre of view z
#define GI_THICK_BASE 0.10f    // a surface's least assumed thickness in metres,
#define GI_THICK_SLOPE 0.01f   //   plus this much per metre of view z; a step's own depth extent if larger,
#define GI_THICK_MAX 0.25f     //   up to this share of the view z
#define GI_SAME 0.0625f        // the last frame's surface is the one asked about within this share of its depth (the
                               //   title's: cb6adcc6da2613ff refuses a hit from 1/16 on),
#define GI_SAME_LEAST 0.2f     //   or within this many metres: the depth is not corrected for the camera's own way
                               //   in a frame (the title corrects it and takes 0.5 m): 6 m/s at 30 frames a second
#define GI_BESIDE 0.1f         // a place beside lies on the pixel's plane within this many metres and 2 % of its depth
#define GI_LOCAL 0.4f          // the share of the pixel's own bounce light in what a ray missing the screen in a
                               //   room takes (the rest: the room's mean),
#define GI_LOCAL_MOST 1.0f     //   that bounce light taken as at most this many times the room's mean: own
                               //   light may darken a corner, never lift it above the room (it is mostly the
                               //   fill of an earlier frame; 4.0 let it reach 2.2 times the mean)
#define GI_ROOM_RAYS 16000u    // the rays of one step of the room's mean (c3nort44in: some 240,000 a second put),
#define GI_ROOM_FIRST 2000u    //   of the first one (a street sees few room pixels: c3nort20 had no mean all run),
#define GI_ROOM_STEP 0.25f     //   and the step's share in the mean
#define GI_WALL 0.6f           // 06bb: that share for a reflected ray in a closed-in pixel
#define GI_OPEN_LOW 0.10f      // 06bb: the pixel's bounce light over the sky's miss light: at or below this the
#define GI_OPEN_HIGH 0.35f     //   pixel counts as closed in, at or above this as open to the sky
#define GI_OVER_LEAST 0.25f    // 06bb: a surface lies over the depth buffer's (gi_over_depth) by more than this many metres
#define GI_OVER_SHARE 0.02f    //   and this share of its view depth
#define GI_PANE_HELD 0.05f     // 06bb (round 78, bit 1): a pixel holds a surface's own depth within this many metres
#define GI_PANE_HELD_SHARE 0.005f //   or this share of its view depth, the larger (gi_pane_own_depth)
// GI_REFINE (06bb defines it, 3u): halvings of a far step's hit (gi_march); not defined, a step's hit is taken whole.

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
    bool refused_old;   // a step hit, and the last frame showed another surface there (light: that one's; gi_old)
    float t;            // metres along the unit direction, of a refused hit too
    float3 light;       // the cache's light at the hit, decoded (before the pass's store scale)
    bool sky;           // the march came to its end over open sky with nothing in front of it on the way: the
                        //   ray leaves through a window the camera sees (light: the picture's there)
    bool in_room;       // a step lay between the camera and the surface of a room (asked for: gi_rooms_ask)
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

// Whether the last frame's depth is there to test with: t245 is the null view until its source has run, and while
// the switch has it off (LARP_REPLACE_INPUTS_REGISTERS): then every read below is as it was before the test.
bool gi_tests()
{
    uint w;
    uint h;
    gi_z_last.GetDimensions(w, h);
    return (w != 0u) && (h != 0u);
}

// Whether all the last frame's pixels under `texel` of a picture of `side` x `side` pixels a texel showed a surface at
// view depth z: one of them of something in front (him, a moment ago) is in the texel's light.
bool gi_same(GiCtx c, uint2 texel, uint side, float z)
{
    uint w;
    uint h;
    gi_z_last.GetDimensions(w, h);
    if ((w == 0u) || (h == 0u))
    {
        return true;
    }
    bool same = true;
    [unroll]
    for (uint k = 0u; k < side * side; k++)
    {
        float2 px = float2(texel * side + uint2(k & 1u, k >> 1u)) + 0.5f;
        float was = abs(gi_z_last.Load(int3(min(uint2(px / c.dims * float2(w, h)), uint2(w, h) - 1u), 0)).x);
        same = same && (abs(was - z) < max(GI_SAME * was, GI_SAME_LEAST));
    }
    return same;
}

// A hit on what the last frame did not show there. For a pixel of a room it is no hit: what the room's cells or its
// mean say of that wall stands in, not the light of who stood before it. Elsewhere nothing better is known, and the
// light stays. Whether it was taken off.
bool gi_old(inout GiHit h, bool room)
{
    bool off = h.refused_old && room;
    if (h.refused_old && !room)
    {
        h.hit = true;
    }
    if (off)
    {
        h.light = float3(0.0f, 0.0f, 0.0f);
    }
    return off;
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

float gi_luma(float3 l);

// A place of the last frame beside `at` (its pixels) that showed the plane of `origin`, with a history of `least`
// frames and more where t247 is there: 16, 32, then 64 pixels to the sides, below and above. What a surface just
// uncovered takes for its own bounce light: the room's mean, which own light may only darken (gi_fill), would make
// the strip behind him brighter than the surface it belongs to.
bool gi_beside(GiCtx c, uint2 at, float3 origin, float3 n, uint least, inout uint2 found)
{
    uint w;
    uint h;
    gi_z_last.GetDimensions(w, h);
    uint fw;
    uint fh;
    gi_frames_last.GetDimensions(fw, fh);
    if ((w == 0u) || (h == 0u) || !any(n != 0.0f))
    {
        return false;
    }
    [loop]
    for (uint k = 0u; k < 12u; k++)
    {
        int by = int(16u << (k >> 2u));
        by = ((k & 1u) != 0u) ? -by : by;
        int2 p = int2(at) + (((k & 2u) == 0u) ? int2(by, 0) : int2(0, by));
        if (any(p < 0) || any(p >= int2(c.dims)))
        {
            continue;
        }
        float2 uv = (float2(p) + 0.5f) / c.dims;
        float z = abs(gi_z_last.Load(int3(min(uint2(uv * float2(w, h)), uint2(w, h) - 1u), 0)).x);
        float3 s = float3(2.0f * uv.x - 1.0f, 1.0f - 2.0f * uv.y, 1.0f) * z;
        float3 q = float3(dot(c.m0, s), dot(c.m1, s), dot(c.m2, s));
        bool on = (z > 0.0f) && (abs(dot(n, q - origin)) < GI_BESIDE + 0.02f * z);
        if (on && (fw != 0u) && (fh != 0u))
        {
            on = (gi_frames_last.Load(int3(min(uint2(uv * float2(fw, fh)), uint2(fw, fh) - 1u), 0)).x & 15u) >= least;
        }
        if (on)
        {
            found = uint2(p);
            return true;
        }
    }
    return false;
}

#ifdef GI_ROOMS
// b48d (GI_ROOMS): whether the march looks for a step in front of a room's surface (GiHit::in_room), and whether
// the surface at a pixel is a room's (b48d's file reads the title's tables for it).
static bool gi_rooms_ask = false;
bool gi_room_px(uint2 px);
#endif

// lights77 (docs/topics/ray-tracing-off.md "The last frame's light"): a small bright thing (a traffic light's lens, a lamp's
// bulb, a lit sign) hit only by a step's sweep: the step's point lies behind its pixel by more than a surface's own
// least thickness, so the ray may have passed behind it. A step's sweep is metres long past a few metres (geometric
// steps to GI_T_LAST), so every ray passing that far behind the thing took its light: its glow on the road, the poles
// and a sign beside it was as large as the sweep (c3nort76play at 00:00 outdoors, 862-923 s: 06bb's hits 31-53 times
// the title's miss light of the same rays, 0.003-0.9 by day; a lit street under a dark sky gives that too: not proof, the
// code's reading). The title's rays meet the thing's own geometry. Such a hit, from a step before in front (gi_march),
// (its light over GI_BRIGHT_OVER times the light at the ray's origin) is taken only where GI_THIN_HALVINGS halvings
// between the step before and it find the crossing within the surface's own thickness (the bias and GI_THICK_BASE +
// GI_THICK_SLOPE x its depth): a wall, a floor or a window is crossed there and kept; a thing the ray passed behind is
// not, and the ray goes on. lo: the step before's t; qo: the origin in view space (gi_origin_luma).
#define GI_BRIGHT_OVER 8.0f    // a hit's light over this many times the light at the origin is a bright one
#define GI_THIN_HALVINGS 6u    // halvings of the sweep for a bright hit (a 15 m sweep to 0.23 m)

// The light at the origin's pixel in the cache (the surface the ray leaves), decoded; -1 off the screen.
float gi_origin_luma(GiCtx c, float3 qo)
{
    if (!(qo.z > GI_NEAR))
    {
        return -1.0f;
    }
    float2 uv = float2(qo.x / qo.z * 0.5f + 0.5f, 0.5f - 0.5f * (qo.y / qo.z));
    if (!(all(uv >= 0.0f) && all(uv < 1.0f)))
    {
        return -1.0f;
    }
    uint2 rp = min(uint2(uv * c.dims * 0.5f), c.rtex - 1u);
    float3 l = gi_radiance.Load(int3(rp, 0)).xyz * c.decode;
    return (all(l >= 0.0f) && !any(isnan(l)) && !any(isinf(l))) ? gi_luma(l) : -1.0f;
}

// Whether a step's hit at ht (its pixel hpx, uv huv, surface depth hzs) stands: true for a hit within the surface's own
// thickness, for one not brighter than GI_BRIGHT_OVER x the origin's light (-1: unknown, none is), and for a bright one
// whose crossing between lo and ht lies within that thickness (then ht, hpx, huv and hzs are the crossing's).
bool gi_thin_bright(GiCtx c, float3 origin, float3 qo, float3 dn, float lo, inout float ht, inout uint2 hpx,
                    inout float2 huv, inout float hzs)
{
    float3 p = origin + dn * ht;
    float hz = dot(c.r2, p);
    if (!(hz - hzs > GI_THICK_BASE + GI_THICK_SLOPE * hzs + GI_BIAS_BASE + GI_BIAS_SLOPE * hz))
    {
        return true;
    }
    uint2 rp = min(uint2(huv * c.dims * 0.5f), c.rtex - 1u);
    float lh = gi_luma(gi_radiance.Load(int3(rp, 0)).xyz * c.decode);
    float olum = gi_origin_luma(c, qo);
    if ((olum < 0.0f) || !(lh > GI_BRIGHT_OVER * olum))
    {
        return true;
    }
    float hi = ht;
    uint2 bpx = hpx;
    float2 buv = huv;
    float bzs = hzs;
    float bz = hz;
    [unroll]
    for (uint k = 0u; k < GI_THIN_HALVINGS; k++)
    {
        float tm = 0.5f * (lo + hi);
        float3 qm = float3(dot(c.r0, origin + dn * tm), dot(c.r1, origin + dn * tm), dot(c.r2, origin + dn * tm));
        float2 um = float2(qm.x / qm.z * 0.5f + 0.5f, 0.5f - 0.5f * (qm.y / qm.z));
        bool on = (qm.z > GI_NEAR) && all(um >= 0.0f) && all(um < 1.0f);
        uint2 pm = gi_pixel(c, saturate(um));
        float zm = gi_linear(c, gi_depth_at(c, pm));
        if (on && (qm.z - zm > GI_BIAS_BASE + GI_BIAS_SLOPE * qm.z))
        {
            hi = tm;
            bz = qm.z;
            bpx = pm;
            buv = um;
            bzs = zm;
        }
        else
        {
            lo = tm;
        }
    }
    if (bz - bzs < GI_THICK_BASE + GI_THICK_SLOPE * bzs + GI_BIAS_BASE + GI_BIAS_SLOPE * bz)
    {
        ht = hi;
        hpx = bpx;
        huv = buv;
        hzs = bzs;
        return true;
    }
    return false;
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
    r.refused_old = false;
    r.t = 0.0f;
    r.light = float3(0.0f, 0.0f, 0.0f);
    r.sky = false;
    r.in_room = false;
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
    bool behind = false;        // a step lay behind a surface (too far to count as a hit)
    bool over_sky = false;      // the last step on the screen lay over a pixel without a surface
    uint2 sky_px = uint2(0u, 0u);
    bool front_prev = false;    // the step before lay on the screen, not behind a surface (GI_REFINE, gi_thin_bright)
    float tprev = t0;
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
        float d = gi_depth_at(c, px);
        float zs = gi_linear(c, d);
        float dz = q.z - zs;
        float bias = GI_BIAS_BASE + GI_BIAS_SLOPE * q.z;
        float thick = max(GI_THICK_BASE + GI_THICK_SLOPE * zs, min(abs(q.z - zprev), GI_THICK_MAX * zs));
        bool take = (dz > bias) && (dz < thick);
        uint2 hpx = px;
        float2 huv = uv;
        float hzs = zs;
        float ht = t;
#ifdef GI_REFINE
        // A far step whose own depth extent made the thickness (refl72): the crossing lies somewhere between the last
        // step, in front, and this one. GI_REFINE halvings find the first point behind; a hit only where that point lies
        // within the thickness of the refined extent. Else the ray passed behind what is in front (an island's top
        // seen from the water: taken whole, its reflection smeared up to the step tens of metres on) and goes on. Only
        // the far half of the steps (refl-check, as the l71 water design: a room's near hits on a wall seen at a slant,
        // nearer at the later sample, could fail the refined thickness and were taken whole before).
        if (take && front_prev && (i >= GI_STEPS / 2u) && (abs(q.z - zprev) > GI_THICK_BASE + GI_THICK_SLOPE * zs))
        {
            float lo = tprev;
            float hi = t;
            float zlo = zprev;
            float hz = q.z;
            float hdz = dz;
            [unroll]
            for (uint k = 0u; k < GI_REFINE; k++)
            {
                float tm = 0.5f * (lo + hi);
                float3 qm = float3(dot(c.r0, origin + dn * tm), dot(c.r1, origin + dn * tm), dot(c.r2, origin + dn * tm));
                float2 um = float2(qm.x / qm.z * 0.5f + 0.5f, 0.5f - 0.5f * (qm.y / qm.z));
                bool on = (qm.z > GI_NEAR) && all(um >= 0.0f) && all(um < 1.0f);
                uint2 pm = gi_pixel(c, saturate(um));
                float zm = gi_linear(c, gi_depth_at(c, pm));
                if (on && (qm.z - zm > GI_BIAS_BASE + GI_BIAS_SLOPE * qm.z))
                {
                    hi = tm;
                    hz = qm.z;
                    hdz = qm.z - zm;
                    hpx = pm;
                    huv = um;
                    hzs = zm;
                }
                else
                {
                    lo = tm;
                    zlo = qm.z;
                }
            }
            // Within the extent of the last halving and the bias: a surface the ray goes into is always taken (the point
            // before it lay in front by the bias at most).
            ht = hi;
            take = hdz < max(GI_THICK_BASE + GI_THICK_SLOPE * hzs, min(abs(hz - zlo), GI_THICK_MAX * hzs)) + GI_BIAS_BASE + GI_BIAS_SLOPE * hz;
        }
#endif
        // lights77: a bright thing hit only by the step's sweep stands only where the ray crosses it (gi_thin_bright).
        // Only from a step before in front (or the ray's start): from one behind a surface the halvings would close on
        // that surface, and a ray that went on behind it into a wall would lose the wall (lights-check77).
        take = take && (!(front_prev || (i == 0u)) || gi_thin_bright(c, origin, qo, dn, tprev, ht, hpx, huv, hzs));
        if (take)
        {
            // The title's tests (EvaluateRayRequests): the surface must face the ray, and the hit moved by the
            // motion vectors to the last frame's picture must stay on the screen.
            float3 n = gi_normal(c, hpx);
            if (dot(n, dn) > 0.0f)
            {
                r.refused_face = true;
                r.t = ht;
                return r;
            }
            float2 uvp = huv;
            if (c.has_mv)
            {
                float2 mv = heap_Texture2D_float4(c.mv).Load(int3(hpx, 0)).xy;
                if (all(abs(mv) < c.dims))
                {
                    uvp = huv + mv / c.dims;
                }
            }
            if (!(all(uvp >= 0.0f) && all(uvp <= 1.0f)))
            {
                r.refused_off = true;
                r.t = ht;
                return r;
            }
            // The cache is at half the render size (CS_CacheScreenSpaceRadiance's texel covers 2 x 2 pixels).
            uint2 rp = min(uint2(uvp * c.dims * 0.5f), c.rtex - 1u);
            float3 l = gi_radiance.Load(int3(rp, 0)).xyz * c.decode;
            if (all(l >= 0.0f) && !any(isnan(l)) && !any(isinf(l)))
            {
                bool same = gi_same(c, rp, 2u, hzs);
                r.hit = same;
                r.refused_old = !same;
                r.t = ht;
                r.light = l;
            }
            return r;
        }
        behind = behind || (dz > bias);
#ifdef GI_ROOMS
        // At any step, not the last one: a ray may cross the room's wall on the screen and end over a glass door,
        // or at a refused hit (the returns above keep it).
        if (gi_rooms_ask && !r.in_room && (dz < -bias) && (d > 0.0f))
        {
            r.in_room = gi_room_px(px);
        }
#endif
        over_sky = d == 0.0f;   // reversed depth: cleared to 0, the sky writes none
        sky_px = px;
        zprev = q.z;
        front_prev = !(dz > bias);
        tprev = t;
        t = t * ratio;
    }
    if (over_sky && !behind)
    {
        float3 l = gi_radiance.Load(int3(min(sky_px / 2u, c.rtex - 1u), 0)).xyz * c.decode;
        if (all(l >= 0.0f) && !any(isnan(l)) && !any(isinf(l)) && any(l > 0.0f))
        {
            r.sky = true;
            r.light = l;
        }
    }
    return r;
}

// The bounce light an earlier frame gathered at the pixel of `origin` (camera-relative), decoded as the cache's
// light (before the pass's store scale); 0 where there is none (no picture yet, the origin off the screen). For a
// pixel of a room where the last frame showed another surface: that of the same plane beside it (gi_beside), or 0.
// test: 0 not tested, 1 the same surface, 2 another, 3 another and a place beside it was taken. young: of a room's
// pixel whose history is 1 or 2 frames long, its luma and that of a place beside it with 12 frames and more (else 0, 0):
// whether a surface just uncovered starts brighter than it settles.
float3 gi_guide(GiCtx c, float3 origin, bool room, out uint test, out float2 young)
{
    float3 none = float3(0.0f, 0.0f, 0.0f);
    test = 0u;
    young = float2(0.0f, 0.0f);
#ifdef GI_PLAIN
    return none;
#endif
    uint w;
    uint h;
    gi_bounce_last.GetDimensions(w, h);
    bool last = (w != 0u) && (h != 0u);
#ifndef GI_INSTANCES
    if (!last)
    {
        gi_bounce.GetDimensions(w, h);
    }
#endif
    if (!c.valid || (w == 0u) || (h == 0u) || any(isnan(origin)) || any(isinf(origin)))
    {
        return none;
    }
    float3 q = float3(dot(c.r0, origin), dot(c.r1, origin), dot(c.r2, origin));
    if (!(q.z > 0.0f))
    {
        return none;
    }
    float2 uv = float2(q.x / q.z * 0.5f + 0.5f, 0.5f - 0.5f * (q.y / q.z));
    if (!(all(uv >= 0.0f) && all(uv < 1.0f)))
    {
        return none;
    }
    if (c.has_mv)
    {
        float2 mv = heap_Texture2D_float4(c.mv).Load(int3(gi_pixel(c, uv), 0)).xy;
        float2 uvp = uv + mv / c.dims;
        if (all(uvp >= 0.0f) && all(uvp < 1.0f))
        {
            uv = uvp;
        }
    }
    uint2 at = min(uint2(uv * c.dims), uint2(w, h) - 1u);
    if (gi_tests())
    {
        test = gi_same(c, at, 1u, q.z) ? 1u : 2u;
        uint fw;
        uint fh;
        gi_frames_last.GetDimensions(fw, fh);
        uint frames = ((fw != 0u) && (fh != 0u)) ? (gi_frames_last.Load(int3(min(at, uint2(fw, fh) - 1u), 0)).x & 15u) : 0u;
        bool is_young = last && (test == 1u) && (frames >= 1u) && (frames <= 2u);
        if (room && ((test == 2u) || is_young))
        {
            uint2 px = gi_pixel(c, float2(q.x / q.z * 0.5f + 0.5f, 0.5f - 0.5f * (q.y / q.z)));
            uint2 place = at;
            bool beside = gi_beside(c, at, origin, gi_normal(c, px), is_young ? 12u : 4u, place);
            if (is_young && beside)
            {
                young = float2(gi_luma(gi_bounce_last.Load(int3(at, 0)).xyz), gi_luma(gi_bounce_last.Load(int3(place, 0)).xyz)) * c.decode;
                young = (all(young >= 0.0f) && (young.y > 0.0f) && !any(isinf(young))) ? young : float2(0.0f, 0.0f);
            }
            if (!is_young)
            {
                if (!beside)
                {
                    return none;
                }
                test = 3u;
                at = place;
            }
        }
    }
#ifdef GI_INSTANCES
    float3 l = gi_bounce_last.Load(int3(at, 0)).xyz * c.decode;
#else
    float3 l = (last ? gi_bounce_last.Load(int3(at, 0)).xyz : gi_bounce.Load(int3(at, 0)).xyz) * c.decode;
#endif
    bool ok = all(l >= 0.0f) && !any(isnan(l)) && !any(isinf(l));
    return ok ? l : none;
}

// 06bb: how open to the sky a pixel is (0 closed in, 1 open), by its bounce light over the sky's miss light.
float gi_openness(float bounce_luma, float sky_luma)
{
    return (sky_luma > 0.0f) ? smoothstep(GI_OPEN_LOW, GI_OPEN_HIGH, bounce_luma / sky_luma) : 1.0f;
}

// 36f0 (docs/topics/ray-tracing-off.md "Indoors", near the camera): the tint scale of a missed see-through cell within
// NORT_NEAR_ROOM of a camera in a room, a surface behind it (`near`): the light of that surface (`own`, the bounce
// picture's at the cell) over the sky's miss light, or that of the surface beside it (`beside`, the same picture a
// little off) where its own is not known, blended toward 1 by how open that light says it is (gi_openness): the
// scale a cell off a room's tile with that light known gets, so a near cell that kept its light before keeps the same.
// With ray tracing the cell's ray meets the room, and its record carries room-level light (the phone's glass, which
// carries its screen's picture). -1: the other rules stand (not near, no sky's light yet, or neither light known).
// All three lights in the bounce picture's units (gi_sky_get's).
float nort_near_tint(bool near, float own, float beside, float sky)
{
    if (!near || !(sky > 0.0f))
    {
        return -1.0f;
    }
    float l = (own > 0.0f) ? own : beside;
    return (l > 0.0f) ? lerp(clamp(l / sky, 0.0f, 1.0f), 1.0f, gi_openness(l, sky)) : -1.0f;
}

// Whether the pixel of `origin` (camera-relative) lies in a room's tile of the room map (roommap.hlsli; b48d's of the
// frame before), wherever the camera is: the surface's room decides, not the camera's (floor71: from the deck the
// room's floor through the door took the sky by its light, and where he had just stood, his). Nearer than
// NORT_NEAR_ROOM a camera in a room has it in its room whatever the map says (Jason, what he holds: the tile behind
// them is a frame late and theirs is neither, so their reflections took the open sky's miss value or the room's).
bool gi_in_room_tile(GiCtx c, float3 origin)
{
    bool known;
    bool cam = camera_in_room(known);
    float3 q = float3(dot(c.r0, origin), dot(c.r1, origin), dot(c.r2, origin));
    if (!c.valid || !(q.z > 0.0f))
    {
        return false;
    }
    if (cam && (q.z < NORT_NEAR_ROOM))
    {
        return true;
    }
    float2 uv = float2(q.x / q.z * 0.5f + 0.5f, 0.5f - 0.5f * (q.y / q.z));
    return all(uv >= 0.0f) && all(uv < 1.0f) && roommap_get(uv);
}

// 06bb (refl72, water): whether the reflecting surface at `origin` lies in front of what the depth buffer holds there
// by more than GI_OVER_LEAST m and GI_OVER_SHARE of its view depth (water over its bed, a pane over the room behind;
// the sky behind it too), at the nearest of the 3 x 3 pixels around (a half-size pixel's z at an edge is the nearer
// surface's). The bounce picture there is then another surface's and tells nothing of what closes this one in.
bool gi_over_depth(GiCtx c, float3 origin)
{
    float3 q = float3(dot(c.r0, origin), dot(c.r1, origin), dot(c.r2, origin));
    if (!c.valid || !(q.z > 0.0f) || any(isnan(origin)) || any(isinf(origin)))
    {
        return false;
    }
    float2 uv = float2(q.x / q.z * 0.5f + 0.5f, 0.5f - 0.5f * (q.y / q.z));
    if (!(all(uv >= 0.0f) && all(uv < 1.0f)))
    {
        return false;
    }
    int2 px = int2(gi_pixel(c, uv));
    int2 last = int2(min(uint2(c.dims), c.dtex) - 1u);
    float zs = 3.0e38f;
    [unroll]
    for (uint k = 0u; k < 9u; k++)
    {
        int2 p = clamp(px + int2(int(k % 3u) - 1, int(k / 3u) - 1), int2(0, 0), last);
        zs = min(zs, gi_linear(c, gi_depth_at(c, uint2(p))));
    }
    return zs - q.z > max(GI_OVER_LEAST, GI_OVER_SHARE * q.z);
}

// Whether the reflecting surface at `origin` lies over the depth buffer by its own pixel's depth alone, as
// gi_over_depth's margins (glass77; asked only under 06bb's gi_front, which is never a pane, it never ran). Not a pane
// test by itself: a sample's position is a full-size subpixel's but its depth the half-size pixel's, so at a silhouette
// an opaque sample's own pixel can hold the farther surface (gi_pane_own_depth asks this and more).
bool gi_over_own_depth(GiCtx c, float3 origin)
{
    float3 q = float3(dot(c.r0, origin), dot(c.r1, origin), dot(c.r2, origin));
    if (!c.valid || !(q.z > 0.0f) || any(isnan(origin)) || any(isinf(origin)))
    {
        return false;
    }
    float2 uv = float2(q.x / q.z * 0.5f + 0.5f, 0.5f - 0.5f * (q.y / q.z));
    if (!(all(uv >= 0.0f) && all(uv < 1.0f)))
    {
        return false;
    }
    return gi_surface_z(c, uv) - q.z > max(GI_OVER_LEAST, GI_OVER_SHARE * q.z);
}

// 06bb (round 78, bit 1 pane06bb): whether the reflecting surface at `origin` is a pane over the depth buffer: its own
// pixel lies behind it by gi_over_depth's margins (gi_over_own_depth) and no pixel of the 3 x 3 around holds its own
// depth (within GI_PANE_HELD m or GI_PANE_HELD_SHARE of its view depth): glass shows what lies behind it, so its depth is
// in none of them. The nearest of the 3 x 3 (gi_over_depth) took Jason's arm or the door's frame beside a glass pane, so
// the pane's sample there was marched against his lit edge or judged by the instance behind it (the white blotch at
// his arm, c3nort76play). `edge`: the own pixel lies behind but a pixel of the 3 x 3 holds the sample's depth: an opaque
// surface's sample at a silhouette (Jason, a table's rim, a frame) whose half-size pixel took the farther surface; not
// a pane, the caller judges it by the 3 x 3 (gi_over_depth). Where the 3 x 3 is over (water, a window seen from
// outside) none of the 9 holds the depth either: a pane too.
bool gi_pane_own_depth(GiCtx c, float3 origin, out bool edge)
{
    edge = false;
    if (!gi_over_own_depth(c, origin))
    {
        return false;
    }
    float3 q = float3(dot(c.r0, origin), dot(c.r1, origin), dot(c.r2, origin));
    float2 uv = float2(q.x / q.z * 0.5f + 0.5f, 0.5f - 0.5f * (q.y / q.z));
    int2 px = int2(gi_pixel(c, uv));
    int2 last = int2(min(uint2(c.dims), c.dtex) - 1u);
    float near = max(GI_PANE_HELD, GI_PANE_HELD_SHARE * q.z);
    bool held = false;
    [unroll]
    for (uint k = 0u; k < 9u; k++)
    {
        int2 p = clamp(px + int2(int(k % 3u) - 1, int(k / 3u) - 1), int2(0, 0), last);
        held = held || (abs(gi_linear(c, gi_depth_at(c, uint2(p))) - q.z) <= near);
    }
    edge = held;
    return !held;
}

// 06bb: how open a missed reflection's pixel is. A surface over the depth buffer (gi_over_depth) is open (the title's
// miss light: sky and probes, as a traced miss with ray tracing on) unless the camera and its tile are in a room (a
// pane seen from inside stays closed by the room); else a room's tile is closed in (floor71), elsewhere by light.
float gi_open_of(bool tile, bool cam, bool over, float by_light)
{
    return (over && !(tile && cam)) ? 1.0f : (tile ? 0.0f : by_light);
}

// 06bb (water76): whether the surface at `origin` (camera-relative), the camera in a room, lies beyond every room's
// pixel b48d shaded in its facade tile the last frame (roommap.hlsli room_beyond_inner): the outside's, seen through an
// opening (the bay through the bedroom's door), not the room's whatever its room map tile says. Never within
// NORT_NEAR_ROOM of the camera (what Jason holds is his room's).
bool gi_beyond_room(GiCtx c, float3 origin)
{
    float3 q = float3(dot(c.r0, origin), dot(c.r1, origin), dot(c.r2, origin));
    if (!c.valid || !(q.z >= NORT_NEAR_ROOM) || any(isnan(origin)) || any(isinf(origin)))
    {
        return false;
    }
    float2 uv = float2(q.x / q.z * 0.5f + 0.5f, 0.5f - 0.5f * (q.y / q.z));
    return room_beyond_inner(uv, q.z);
}

// 06bb (water76-check): whether the reflecting surface at `origin` (camera-relative) whose ray leaves along `dir` faces
// up (world z), by the half vector of the camera's and the ray's ways (the mirror's normal) within 60 degrees of up:
// water, not a pane. A window's or a glass door's pane seen from inside is over the depth buffer too, and where it
// fills a facade tile no room pixel lies there (-0: beyond): without this its middle tiles took the open sky's miss.
#define GI_FACES_UP 0.5f
bool gi_faces_up(float3 origin, float3 dir)
{
    float lo = length(origin);
    float ld = length(dir);
    if (!(lo > 0.0f) || !(ld > 0.0f) || any(isinf(origin)) || any(isinf(dir)))
    {
        return false;
    }
    float3 h = dir / ld - origin / lo;
    float lh = length(h);
    return (lh > 1.0e-4f) && (h.z > GI_FACES_UP * lh);
}

#if defined(GI_INSTANCES) && defined(LARP_COUNTS)
#define GI_NO_INSTANCE 65535u
static const int2 GI_WAYS[8] = { int2(1, 0), int2(-1, 0), int2(0, 1), int2(0, -1), int2(1, 1), int2(-1, 1), int2(1, -1), int2(-1, -1) };

// The title's instance at a place of the picture (t243, the G-buffer's picture b48d reads at table 4 +0xbe0: bytes z
// and w; this frame's), or GI_NO_INSTANCE.
uint gi_instance_at(float2 uv)
{
    uint w;
    uint h;
    gi_instances.GetDimensions(w, h);
    if ((w == 0u) || (h == 0u))
    {
        return GI_NO_INSTANCE;
    }
    float4 t = gi_instances.Load(int3(min(uint2(saturate(uv) * float2(w, h)), uint2(w, h) - 1u), 0));
    return (uint(255.0f * saturate(t.w) + 0.5f) << 8u) | uint(255.0f * saturate(t.z) + 0.5f);
}

// The room map's word on instance `own` (refl72): over the place itself and 8 ways at 1, 2 and 4 tiles, the tiles of
// places that show `own` this frame and showed the same surface the frame before (t245 within gi_same's share: the
// tile there was b48d's of that surface, not of him in front of it), +1 a room's, -1 the outside's.
int gi_instance_vote(GiCtx c, float2 uv, uint own)
{
    uint zw;
    uint zh;
    gi_z_last.GetDimensions(zw, zh);
    bool tests = (zw != 0u) && (zh != 0u);
    int vote = 0;
    [loop]
    for (uint k = 0u; k < 25u; k++)
    {
        uint way = (k - 1u) & 7u;
        float2 s = (k == 0u) ? uv : (uv + float2(GI_WAYS[way]) * float(1u << ((k - 1u) >> 3u)) / float2(ROOMMAP_W, ROOMMAP_H));
        if (!(all(s >= 0.0f) && all(s < 1.0f)) || (gi_instance_at(s) != own))
        {
            continue;
        }
        if (tests)
        {
            float z = gi_surface_z(c, s);
            float was = abs(gi_z_last.Load(int3(min(uint2(s * float2(zw, zh)), uint2(zw, zh) - 1u), 0)).x);
            if (!(abs(was - z) < max(GI_SAME * was, GI_SAME_LEAST)))
            {
                continue;
            }
        }
        vote += roommap_get(s) ? 1 : -1;
    }
    return vote;
}
#endif

// 06bb (refl72): whether the surface at `origin` is a room's, this frame. Its instance (the title's picture, this
// frame's) takes the room map's word where the same instance shows and showed (gi_instance_vote); the map's own tile
// at the place is b48d's of the frame before, so the floor Jason just uncovered read his, the outside's, and took the
// sky. The tile (gi_in_room_tile: `tile`) where the vote is even or not asked: within NORT_NEAR_ROOM of a camera in a
// room, no instance there (65535), without the picture, and for a surface over the depth buffer (`over`: the picture
// shows what lies behind it). `by_instance`: the vote decided, or (refl77) the depth.
// refl77: with the camera in a room the surface's own depth decides first (roommap.hlsli room_by_depth: within the
// farthest room pixel of its facade tile, the room's; beyond one, the outside's; a tile of none: the vote), where that depth is kept: a tile of the
// map and an instance's places are each a probe's last surface, so a mixed tile (the floor before the glass door and the
// deck behind it, the door's white frame against the bay) took the room's closed-in light one frame and the title's
// open sky the next (the user's white blotches on the door's frame at noon and flickering boxes, c3nort76play).
bool gi_in_room_px(GiCtx c, float3 origin, bool over, bool cam, out bool tile, out bool by_instance)
{
    tile = gi_in_room_tile(c, origin);
    by_instance = false;
#if defined(GI_INSTANCES) && defined(LARP_COUNTS)
    float3 q = float3(dot(c.r0, origin), dot(c.r1, origin), dot(c.r2, origin));
    if (over || !c.valid || !(q.z > 0.0f) || (cam && (q.z < NORT_NEAR_ROOM)))
    {
        return tile;
    }
    float2 uv = float2(q.x / q.z * 0.5f + 0.5f, 0.5f - 0.5f * (q.y / q.z));
    if (!(all(uv >= 0.0f) && all(uv < 1.0f)))
    {
        return tile;
    }
    bool kept;
    bool by_depth = room_by_depth(uv, q.z, kept);
    if (cam && kept)
    {
        by_instance = true;
        return by_depth;
    }
    uint own = gi_instance_at(uv);
    if (own == GI_NO_INSTANCE)
    {
        return tile;
    }
    int vote = gi_instance_vote(c, uv, own);
    by_instance = vote != 0;
    return (vote > 0) || ((vote == 0) && tile);
#else
    return tile;
#endif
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
// line: per pass at byte GI_COUNTS_AT (b48d 0, 06bb 256) of a RWByteAddressBuffer at
// u252 space1, eight 64-bit sums since the start: 0 rays the march ran for, 1 of them taking the march's light,
// 2 refused by the facing test, 3 refused off the screen, 4 the hits' luma (stored units, x1024), 5 the title's
// miss luma of the same rays (x1024; counted by neither pass since round 78: 06bb's word 5 is its room_closed_flag,
// and 06bb's word 4 is 34fb's seed_skipped),
// 6 the title's miss luma of all marched rays (x1024), 7 rays not marched (inputs not there yet, or 06bb's gi_front;
// counted by neither pass since refl77: 06bb's word 7 is b48d's room map flips). Self-check: 1 + 2 + 3 <= 0.
// b48d (GI_ROOMS) counts 0 to 2 only: its 3 to 7 are its day rays'.
#if defined(LARP_COUNTS) && !defined(GI_COUNTS)
#define GI_COUNTS
#endif
// (gi_counts, the buffer: roommap.hlsli.)
#ifdef GI_COUNTS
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
#ifdef GI_ROOMS
            // b48d: 3 to 7 are its day rays' (gi_count_day, gi_count_kept); its refused off the screen and not marched are
            // not counted (ghost59: no ray went unmarched once the inputs had come, c3nort59play).
            if (k >= 3u)
            {
                continue;
            }
#else
            // 06bb: 7 is `map_flips` (refl77: b48d's room map puts, roommap.hlsli ROOMMAP_FLIPS_AT); its rays not
            // marched (none once the inputs had come, c3nort76play from 70 s) are no longer counted. Round 78: 5 is
            // 06bb's `room_closed_flag` (its tail adds it), the title's luma of the hit rays no longer; 4 is 34fb's
            // `seed_skipped` (34fb51b8a0312e82 NORT_SEED_SKIPPED_AT), the hits' luma no longer.
            if ((k == 4u) || (k == 5u) || (k == 7u))
            {
                continue;
            }
#endif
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

// The sky's luma in the units of the bounce picture's texels (t243), a 32-bit float at byte GI_SKY_AT: 06bb's
// miss light, smoothed over waves; 36f0 reads it. No named sum lies there (06bb's end at 0x1b0, 36f0's begin at
// 0x200). Two waves at once may lose one's share: it is a running mean.
#define GI_SKY_AT 0x1f0u

void gi_sky_put(bool use, float luma)
{
    float n = WaveActiveSum(use ? 1.0f : 0.0f);
    float s = WaveActiveSum(use ? luma : 0.0f);
    if (WaveIsFirstLane() && (n > 0.0f))
    {
        float m = s / n;
        float o = asfloat(gi_counts.Load(GI_SKY_AT));
        bool old = (o > 0.0f) && !isinf(o) && !isnan(o);
        if ((m > 0.0f) && !isinf(m) && !isnan(m))
        {
            gi_counts.Store(GI_SKY_AT, asuint(old ? lerp(o, m, 0.02f) : m));
        }
    }
}

float gi_sky_get()
{
    // One load a wave, read by every lane (the same word for all; docs/topics/ray-tracing-off.md "Counters").
    uint w = 0u;
    if (WaveIsFirstLane())
    {
        w = gi_counts.Load(GI_SKY_AT);
    }
    float o = asfloat(WaveReadLaneFirst(w));
    return ((o > 0.0f) && !isinf(o) && !isnan(o)) ? o : 0.0f;
}

// How much of the view is in a room: the share of b48d's rays whose pixel the title gives a room (its _875)
// among those it gives a room or the outside, smoothed over waves as the sky's luma is; stored plus one at
// byte GI_INDOOR_AT (0: none yet). Read by gi_indoor_get and camera_in_room (roommap.hlsli).
void gi_indoor_put(bool room, bool outside)
{
    float r = float(WaveActiveCountBits(room));
    float a = r + float(WaveActiveCountBits(outside));
    if (WaveIsFirstLane() && (a > 0.0f))
    {
        float o = asfloat(gi_counts.Load(GI_INDOOR_AT));
        bool old = (o >= 1.0f) && (o <= 2.0f);
        float m = 1.0f + r / a;
        gi_counts.Store(GI_INDOOR_AT, asuint(old ? lerp(o, m, 0.02f) : m));
    }
}

// The mean light the rays of room pixels met, decoded (before the store scale): three 32-bit floats at byte
// GI_ROOM_AT. b48d writes and reads it. The waves add up their light (three 64-bit sums, x1024) and their rays
// (32 bits) at GI_ROOM_SUMS_AT; the one whose rays pass GI_ROOM_RAYS (GI_ROOM_FIRST while there is no mean)
// takes the sums, empties them and moves the mean. (Run c3nort18 had every wave move the mean itself: most of the moves were lost to each other, and the
// room took over 90 s to settle.)
#define GI_ROOM_AT 0x1e0u
#define GI_ROOM_SUMS_AT 0x1b0u
// b48d's sum of the mean's steps (its block, GI_COUNTS_AT 0): room_steps here; the 32 bytes after are b48d's own
// (gi_count_four), and 40 bytes on its day_kept_off (gi_count_kept). Its rays a step took were room_puts' own
// count over a window (ghost59): only a file without GI_ROOMS (the card test's) adds them there.
#define GI_ROOM_STEPS_AT 0xd0u

void gi_room_put(bool use, float3 light)
{
    bool ok = use && all(light >= 0.0f) && !any(isinf(light)) && !any(isnan(light));
    // Light and count in one sum. With `n = WaveActiveCountBits(ok)` dxc copied the count into both sides of the
    // branch on ok: a wave whose first lane had no ray put nothing in, and five rays in six were lost (runs to
    // c3nort44in; README "Wave operations").
    float4 sum = WaveActiveSum(ok ? float4(min(light, 1.0e5f), 1.0f) : float4(0.0f, 0.0f, 0.0f, 0.0f));
    float3 s = sum.xyz;
    uint n = uint(sum.w);
    if (WaveIsFirstLane() && (n > 0u))
    {
        uint64_t o;
        gi_counts.InterlockedAdd64(GI_ROOM_SUMS_AT, uint64_t(s.x * 1024.0f), o);
        gi_counts.InterlockedAdd64(GI_ROOM_SUMS_AT + 8u, uint64_t(s.y * 1024.0f), o);
        gi_counts.InterlockedAdd64(GI_ROOM_SUMS_AT + 16u, uint64_t(s.z * 1024.0f), o);
        uint had;
        gi_counts.InterlockedAdd(GI_ROOM_SUMS_AT + 24u, n, had);
        float3 old = asfloat(gi_counts.Load3(GI_ROOM_AT));
        bool had_mean = all(old >= 0.0f) && any(old > 0.0f) && !any(isinf(old)) && !any(isnan(old));
        uint need = had_mean ? GI_ROOM_RAYS : GI_ROOM_FIRST;
        // The wave that crosses the step's count takes it; a wave that finds the count a whole step past it
        // takes it too (late): a crossing that was not taken (a wave that read the mean as not there yet)
        // would otherwise hold the mean where it was for good (no late one in any run). Counted: the steps
        // (room_steps: docs/topics/ray-tracing-off.md "Indoors"), and without GI_ROOMS the rays they took.
        bool cross = (had < need) && (had + n >= need);
        bool late = !cross && (had >= need + GI_ROOM_RAYS);
        if (cross || late)
        {
            uint64_t x;
            uint64_t y;
            uint64_t z;
            uint rays;
            gi_counts.InterlockedExchange64(GI_ROOM_SUMS_AT, 0ull, x);
            gi_counts.InterlockedExchange64(GI_ROOM_SUMS_AT + 8u, 0ull, y);
            gi_counts.InterlockedExchange64(GI_ROOM_SUMS_AT + 16u, 0ull, z);
            gi_counts.InterlockedExchange(GI_ROOM_SUMS_AT + 24u, 0u, rays);
            uint64_t o;
            if (rays >= GI_ROOM_FIRST)
            {
                float3 m = float3(float(x), float(y), float(z)) / (1024.0f * float(rays));
                gi_counts.Store3(GI_ROOM_AT, asuint(had_mean ? lerp(old, m, GI_ROOM_STEP) : m));
                gi_counts.InterlockedAdd64(GI_ROOM_STEPS_AT, 1ull, o);
#ifndef GI_ROOMS
                gi_counts.InterlockedAdd64(GI_ROOM_STEPS_AT + 40u, uint64_t(rays), o);
#endif
            }
            else
            {
                // Another wave took the step a moment before: what came in since goes back for the next.
                gi_counts.InterlockedAdd64(GI_ROOM_SUMS_AT, x, o);
                gi_counts.InterlockedAdd64(GI_ROOM_SUMS_AT + 8u, y, o);
                gi_counts.InterlockedAdd64(GI_ROOM_SUMS_AT + 16u, z, o);
                uint b;
                gi_counts.InterlockedAdd(GI_ROOM_SUMS_AT + 24u, rays, b);
            }
        }
    }
}

float3 gi_room_get()
{
    // One load a wave, as gi_sky_get.
    uint3 w = uint3(0u, 0u, 0u);
    if (WaveIsFirstLane())
    {
        w = gi_counts.Load3(GI_ROOM_AT);
    }
    float3 o = asfloat(WaveReadLaneFirst(w));
    bool ok = all(o >= 0.0f) && !any(isinf(o)) && !any(isnan(o));
    return ok ? o : float3(0.0f, 0.0f, 0.0f);
}

// What a ray that missed the screen in a room takes, from the room's mean and the pixel's own bounce light.
float3 gi_fill(float3 room, float3 own)
{
    float most = GI_LOCAL_MOST * gi_luma(room);
    float l = gi_luma(own);
    float3 o = (l > most) ? (own * (most / l)) : own;
    return any(own > 0.0f) ? lerp(room, o, GI_LOCAL) : room;
}

uint64_t gi_fix(bool use, float3 l)
{
    return use ? uint64_t(clamp(gi_luma(l), 0.0f, 1.0e6f) * 1024.0f) : 0ull;
}

// Four sums from byte `first` of the pass's block on, added over the wave.
void gi_count_four(uint first, uint64_t a, uint64_t b, uint64_t c, uint64_t d)
{
    uint64_t s0 = WaveActiveSum(a);
    uint64_t s1 = WaveActiveSum(b);
    uint64_t s2 = WaveActiveSum(c);
    uint64_t s3 = WaveActiveSum(d);
    if (WaveIsFirstLane())
    {
        uint64_t o;
        gi_counts.InterlockedAdd64(GI_COUNTS_AT + first, s0, o);
        gi_counts.InterlockedAdd64(GI_COUNTS_AT + first + 8u, s1, o);
        gi_counts.InterlockedAdd64(GI_COUNTS_AT + first + 16u, s2, o);
        gi_counts.InterlockedAdd64(GI_COUNTS_AT + first + 24u, s3, o);
    }
}

// b48d: the rays that go out through an opening of their room (openings.hlsli), their light (x1024) and those
// whose opening the camera sees, in the places gi_count leaves free: the rays first, so that the check on those seen holds.
void gi_count_day(uint64_t rays, uint64_t luma, uint64_t seen)
{
    uint64_t s0 = WaveActiveSum(rays);
    uint64_t s1 = WaveActiveSum(luma);
    uint64_t s2 = WaveActiveSum(seen);
    if (WaveIsFirstLane())
    {
        uint64_t o;
        gi_counts.InterlockedAdd64(GI_COUNTS_AT + 40u, s0, o);
        gi_counts.InterlockedAdd64(GI_COUNTS_AT + 48u, s1, o);
        gi_counts.InterlockedAdd64(GI_COUNTS_AT + 32u, s2, o);
    }
}

// b48d (ghost59): the rays with the picture's daylight (day_own, r95, bit 12: a room without a light of its own; the word was
// day_edge, the day rays whose cone only partly goes through their opening), the rays switch bit 11
// switched (day_switched, r86: the word was day_kept, measured equal to day_rays; r87: bit 12 counts apart), and over
// the day rays that took the light kept by their opening and way out (roomcells.hlsli rc_day_kept) how far their own
// light (raw, stored) lay from the kept (held), |raw - held| / (raw + held) of luma, x1024 (day_kept_off_x1024): in the
// places gi_count leaves free, 3 and 7, and 40 bytes past room_steps.
void gi_count_kept(bool own, bool kept, bool switched, float3 raw, float3 held)
{
    float a = max(gi_luma(raw), 0.0f);
    float b = max(gi_luma(held), 0.0f);
    float off = (kept && (a + b > 0.0f)) ? min(abs(a - b) / (a + b), 1.0f) : 0.0f;
    uint64_t s0 = WaveActiveSum(uint64_t(own ? 1u : 0u));
    uint64_t s1 = WaveActiveSum(uint64_t(switched ? 1u : 0u));
    uint64_t s2 = WaveActiveSum(uint64_t(off * 1024.0f + 0.5f));
    if (WaveIsFirstLane())
    {
        uint64_t o;
        gi_counts.InterlockedAdd64(GI_COUNTS_AT + 24u, s0, o);
        gi_counts.InterlockedAdd64(GI_COUNTS_AT + 56u, s1, o);
        gi_counts.InterlockedAdd64(GI_ROOM_STEPS_AT + 40u, s2, o);
    }
}

// The sums from byte `first` of the pass's block on: `v`, added over the wave.
void gi_count_more(uint first, uint64_t v[8])
{
    uint64_t s[8];
    [unroll]
    for (uint j = 0u; j < 8u; j++)
    {
        s[j] = WaveActiveSum(v[j]);
    }
    if (WaveIsFirstLane())
    {
        [unroll]
        for (uint k = 0u; k < 8u; k++)
        {
            uint64_t o;
            gi_counts.InterlockedAdd64(GI_COUNTS_AT + first + 8u * k, s[k], o);
        }
    }
}

// The sums of "The last frame's light" from byte `at` of the buffer on (not of the pass's block: 06bb's `.inputs` file
// names them all): the first n of v, added over the wave.
void gi_count_at(uint at, uint64_t v[6], uint n)
{
    uint64_t s[6];
    [unroll]
    for (uint j = 0u; j < n; j++)
    {
        s[j] = WaveActiveSum(v[j]);
    }
    if (WaveIsFirstLane())
    {
        [unroll]
        for (uint k = 0u; k < n; k++)
        {
            uint64_t o;
            gi_counts.InterlockedAdd64(at + 8u * k, s[k], o);
        }
    }
}
#else
void gi_room_put(bool use, float3 light)
{
}

void gi_count_at(uint at, uint64_t v[6], uint n)
{
}

float3 gi_room_get()
{
    return float3(0.0f, 0.0f, 0.0f);
}

float3 gi_fill(float3 room, float3 own)
{
    return room;
}

void gi_sky_put(bool use, float luma)
{
}

float gi_sky_get()
{
    return 0.0f;
}

void gi_indoor_put(bool room, bool outside)
{
}

uint64_t gi_fix(bool use, float3 l)
{
    return 0ull;
}

void gi_count_more(uint first, uint64_t v[8])
{
}

void gi_count_four(uint first, uint64_t a, uint64_t b, uint64_t c, uint64_t d)
{
}

void gi_count_day(uint64_t rays, uint64_t luma, uint64_t seen)
{
}

void gi_count_kept(bool own, bool kept, bool switched, float3 raw, float3 held)
{
}

void gi_count(GiHit h, float3 stored_hit, float3 stored_title)
{
}

void gi_count_entry(bool with_ray)
{
}
#endif

#endif
