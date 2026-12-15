// openings.hlsli: the openings of the title's rooms to the outside (CGBJ C3NORT, docs/topics/ray-tracing-off.md
// "Indoors"), for b48d48f8304e5bd3: the title's own enabled portals between a room and room 0, which larp-hle's
// openings.rs reads from the title's interior instances and larp-gpu's openings.rs hands in at t244 space1 (the
// `openings` line of the .inputs file), in the space of the probes (relative to the camera). Layout: word 0 how
// many; from byte 16, 48 bytes each: a corner and the room's number; the edge from it and the opening's tag (a new
// one when its place is given to another portal); the other edge and the opening's place, 0 to 31.
// cross(edge, other edge) points out of the room.
//
// Whether an opening lets light through (a blind, a shut door) is seen where the camera sees it: rays through an
// opening on the screen add to its place in the counters' buffer, and rays through it later, when it is off the
// screen, take that share. One place an opening: what one window shows says nothing of another.
//
// Include after gi.hlsli (GiCtx, gi_counts) and with NORT_PORTAL_NEAR defined.

#ifndef C3NORT_OPENINGS_HLSLI
#define C3NORT_OPENINGS_HLSLI

ByteAddressBuffer nort_openings : register(t244, space1);

#define NORT_OPENINGS 32u
#define GI_OPEN_AT 0x300u       // 32 places of two words: rays that saw it open (high half) and all that saw it (low
                                //   half); its tag
#define GI_OPEN_KEEP 4096u      // rays seen from which on both halves are halved: what it showed lately counts most
#define GI_OPEN_PRIOR 256.0f    // the weight, in rays, of
#define GI_OPEN_UNSEEN 0.5f     //   what an opening never seen is taken to let through (no data: at most one stop off)

// A probe ray stands for a cone of a 64th of the sphere (4 pi / 64 = 2 pi (1 - cos a)): the tangent of its half-angle
// a, 0.2507 rad. Where it crosses an opening's plane t metres off it covers a disc of t times this (ghost59 D1).
#define NORT_CONE_TAN 0.2560f
#define NORT_THIN_NEAR 0.3f     // r95 (switch bit 12): how far from an opening's plane a thin surface is the blind in it

struct NortOpening
{
    float t;        // metres along the unit ray to it; 0: none crossed
    uint place;
    uint tag;
    float3 n;       // out of the room, not of unit length
    float c;        // how much of the ray's cone goes through it, 0 to 1 (1 for any ray through it without a cone)
    bool inside;    // the ray itself goes through it, not only its cone
    uint bin;       // the ray's way out, of 16 (nort_day_bin)
};

// Of a cone's footprint of radius r (metres) around the point at u (of the opening's width h, metres, 0 to 1 across
// it), the share within the opening across that width: 1 well inside, 0.5 on an edge, 0 r beyond it; without a cone
// 1 inside and 0 beyond.
float nort_cover(float u, float h, float r)
{
    if (!(r > 0.0f))
    {
        return ((u >= 0.0f) && (u <= 1.0f)) ? 1.0f : 0.0f;
    }
    float x = u * h;
    if ((x >= r) && (x + r <= h))
    {
        return 1.0f;
    }
    return saturate((min(x + r, h) - max(x - r, 0.0f)) / (2.0f * r));
}

// Which of 16 ways out of an opening the unit d goes: 4 x 4 bins over the half of the sphere out of the room
// (octahedral), on the axes of its first edge e0, of n x e0 and of its normal n (out of the room).
uint nort_day_bin(float3 d, float3 e0, float3 n)
{
    float3 z = n * rsqrt(max(dot(n, n), 1.0e-12f));
    float3 x = e0 * rsqrt(max(dot(e0, e0), 1.0e-12f));
    float3 y = cross(z, x);
    float3 l = float3(dot(d, x), dot(d, y), max(dot(d, z), 0.0f));
    float2 p = l.xy / max(abs(l.x) + abs(l.y) + l.z, 1.0e-6f);
    uint2 i = min(uint2(saturate(float2(p.x + p.y, p.x - p.y) * 0.5f + 0.5f) * 4.0f), 3u);
    return i.x + 4u * i.y;
}

// The opening of `room` that a ray from o along the unit d goes out through, its cone counted (cone: the tangent of its
// half-angle; 0 for the ray alone): of those its cone covers, the one it covers most, the nearest of equals. A ray whose
// cone only grazes one beside it has that one with its share.
NortOpening nort_opening_cone(uint room, float3 o, float3 d, float cone)
{
    NortOpening r;
    r.t = 0.0f;
    r.place = 0u;
    r.tag = 0u;
    r.n = float3(0.0f, 0.0f, 0.0f);
    r.c = 0.0f;
    r.inside = false;
    r.bin = 0u;
    uint count = min(nort_openings.Load(0), NORT_OPENINGS);
    [loop]
    for (uint k = 0u; k < count; k++)
    {
        uint at = 16u + 48u * k;
        uint4 a = nort_openings.Load4(at);
        if (a.w != room)
        {
            continue;
        }
        uint4 b = nort_openings.Load4(at + 16u);
        uint4 c = nort_openings.Load4(at + 32u);
        float3 e0 = asfloat(b.xyz);
        float3 e1 = asfloat(c.xyz);
        float3 n = cross(e0, e1);
        float nn = dot(n, n);
        float den = dot(n, d);
        float off = dot(n, asfloat(a.xyz) - o);
        // Out only: a ray that crosses the plane inward (from a surface of the room beyond it: a porch, the other
        // leg of an L) does not leave the room there. The side is the title's own (from and to room; the openings'
        // line checks it: against_centre).
        if (!(nn > 0.0f) || !(den > 1.0e-6f))
        {
            continue;
        }
        float t = off / den;
        if (!(t > 0.01f))
        {
            continue;
        }
        float3 w = o + d * t - asfloat(a.xyz);
        float u = dot(cross(w, e1), n) / nn;
        float v = dot(cross(e0, w), n) / nn;
        // The opening's widths across its edges: its area over the other edge's length.
        float l = sqrt(nn);
        float cover = nort_cover(u, l / max(length(e1), 1.0e-6f), t * cone) * nort_cover(v, l / max(length(e0), 1.0e-6f), t * cone);
        if ((cover > 0.0f) && ((cover > r.c) || ((cover == r.c) && (t < r.t))))
        {
            r.t = t;
            r.place = min(c.w, NORT_OPENINGS - 1u);
            r.tag = b.w;
            r.n = n;
            r.c = cover;
            r.inside = (u >= 0.0f) && (u <= 1.0f) && (v >= 0.0f) && (v <= 1.0f);
            r.bin = nort_day_bin(d, e0, n);
        }
    }
    return r;
}

// The nearest opening of `room` that a ray from o along the unit d goes out through (the ray alone: c 1).
NortOpening nort_opening_hit(uint room, float3 o, float3 d)
{
    return nort_opening_cone(room, o, d, 0.0f);
}

// r95 (b48d, switch bit 12 seenday, part B): the opening of `room` in which the thin surface at o stands, its ray along the
// unit d pointing out: o within NORT_THIN_NEAR of its plane on either side (a blind may hang in the plane or past it), inside
// its edges; the nearest plane's. t: metres along the ray to the plane, below 0 where o lies past it; none: inside false.
NortOpening nort_opening_at(uint room, float3 o, float3 d)
{
    NortOpening r = (NortOpening)0;
    float best = NORT_THIN_NEAR;
    uint count = min(nort_openings.Load(0), NORT_OPENINGS);
    [loop]
    for (uint k = 0u; k < count; k++)
    {
        uint at = 16u + 48u * k;
        uint4 a = nort_openings.Load4(at);
        if (a.w != room)
        {
            continue;
        }
        uint4 b = nort_openings.Load4(at + 16u);
        uint4 c = nort_openings.Load4(at + 32u);
        float3 e0 = asfloat(b.xyz);
        float3 e1 = asfloat(c.xyz);
        float3 n = cross(e0, e1);
        float nn = dot(n, n);
        float den = dot(n, d);
        if (!(nn > 0.0f) || !(den > 1.0e-6f))
        {
            continue;
        }
        float3 w = o - asfloat(a.xyz);
        float past = dot(w, n);
        float away = abs(past) * rsqrt(nn);
        float u = dot(cross(w, e1), n) / nn;
        float v = dot(cross(e0, w), n) / nn;
        if (!(away <= best) || (u < 0.0f) || (u > 1.0f) || (v < 0.0f) || (v > 1.0f))
        {
            continue;
        }
        best = away;
        r.t = -past / den;
        r.place = min(c.w, NORT_OPENINGS - 1u);
        r.tag = b.w;
        r.n = n;
        r.c = 1.0f;
        r.inside = true;
        r.bin = nort_day_bin(d, e0, n);
    }
    return r;
}

// Where a ray from o along the unit d, out through the opening `by`, looks the outside's light up: beyond the opening's
// plane by as much as the eight probes around a point reach back from it (one `cell` of their grid on each axis), so
// that none of the eight stands on the room's side of the plane.
float3 nort_beyond(NortOpening by, float3 o, float3 d, float3 cell)
{
    float3 n = by.n * rsqrt(max(dot(by.n, by.n), 1.0e-12f));
    return o + d * by.t + n * dot(abs(n), cell);
}

// Whether a ray from o along d, o a surface of no room (a door's or a window's frame) at an opening, goes into the
// opening's room: o within NORT_PORTAL_NEAR of the plane and of the opening's edges, the nearest plane's side.
bool nort_frame_in(float3 o, float3 d)
{
    bool into = false;
    float best = NORT_PORTAL_NEAR;
    uint count = min(nort_openings.Load(0), NORT_OPENINGS);
    [loop]
    for (uint k = 0u; k < count; k++)
    {
        uint at = 16u + 48u * k;
        float3 w = o - asfloat(nort_openings.Load3(at));
        float3 e0 = asfloat(nort_openings.Load3(at + 16u));
        float3 e1 = asfloat(nort_openings.Load3(at + 32u));
        float3 n = cross(e0, e1);
        float l = length(n);
        if (!(l > 0.0f))
        {
            continue;
        }
        float away = abs(dot(w, n)) / l;
        if (!(away < best))
        {
            continue;
        }
        float u = dot(cross(w, e1), n) / (l * l);
        float v = dot(cross(e0, w), n) / (l * l);
        float gu = NORT_PORTAL_NEAR / max(length(e0), 1.0e-3f);
        float gv = NORT_PORTAL_NEAR / max(length(e1), 1.0e-3f);
        if ((u < -gu) || (u > 1.0f + gu) || (v < -gv) || (v > 1.0f + gv))
        {
            continue;
        }
        best = away;
        into = dot(d, n) < 0.0f;
    }
    return into;
}

// Where the surface at the point s lies that the camera sees in the direction of p, a point of an opening's plane with
// the normal n out of the room: 0 before the opening, 1 at it (a blind, a shut door), 2 beyond it. The camera, at 0,
// may be on either side of the plane: in the room, or outside it (the street, another wing of the house).
uint nort_opening_side(float3 s, float3 p, float3 n)
{
    float beyond = dot(s - p, n) / max(length(n), 1.0e-6f);
    if (dot(p, n) < 0.0f)
    {
        beyond = -beyond;
    }
    return (beyond < -NORT_PORTAL_NEAR) ? 0u : ((beyond <= NORT_PORTAL_NEAR) ? 1u : 2u);
}

// What the camera sees at the point p where a ray crosses an opening's plane: 0 nothing (off the screen, or
// something stands before it), 1 a surface at the opening (a blind, a shut door), 2 through it.
uint nort_opening_seen(GiCtx c, float3 p, float3 n)
{
    float3 q = float3(dot(c.r0, p), dot(c.r1, p), dot(c.r2, p));
    if (!c.valid || !(q.z > GI_NEAR))
    {
        return 0u;
    }
    float2 uv = float2(q.x / q.z * 0.5f + 0.5f, 0.5f - 0.5f * (q.y / q.z));
    if (!(all(uv >= 0.0f) && all(uv < 1.0f)))
    {
        return 0u;
    }
    uint2 px = gi_pixel(c, uv);
    if (gi_depth_at(c, px) == 0.0f)
    {
        return 2u;
    }
    return nort_opening_side(gi_position(c, px), p, n);
}

// round 78 (06bb, room06bb): whether the surface at p (camera-relative: the camera at 0) lies beyond an opening of the
// interior of the camera's room `camera` (its rooms share the number's bits from 5 up, as roomcells.hlsli rc_ours; 0, a
// doorway or not known: any opening): the camera's segment to p goes out through the opening (its plane crossed outward,
// within its edges) and p lies past that plane by more than NORT_PORTAL_NEAR (a blind, a shut door, a pane, a frame at
// the opening are the room's). This frame's geometry and the title's portals only: nothing a probe left.
// The camera's segment, not the reflected ray: nort_ray_out asks the ray.
bool nort_beyond_opening(uint camera, float3 p)
{
    float l = length(p);
    if (!(l > 0.0f) || any(isnan(p)) || any(isinf(p)))
    {
        return false;
    }
    float3 d = p / l;
    uint count = min(nort_openings.Load(0), NORT_OPENINGS);
    [loop]
    for (uint k = 0u; k < count; k++)
    {
        uint at = 16u + 48u * k;
        uint4 a = nort_openings.Load4(at);
        if ((camera != 0u) && ((a.w >> 5u) != (camera >> 5u)))
        {
            continue;
        }
        float3 c0 = asfloat(a.xyz);
        float3 e0 = asfloat(nort_openings.Load3(at + 16u));
        float3 e1 = asfloat(nort_openings.Load3(at + 32u));
        float3 n = cross(e0, e1);
        float nn = dot(n, n);
        float den = dot(n, d);
        // Out only, as nort_opening_cone: cross(e0, e1) points out of the room.
        if (!(nn > 0.0f) || !(den > 1.0e-6f))
        {
            continue;
        }
        float t = dot(n, c0) / den;
        if (!(t > 0.01f) || !(t < l))
        {
            continue;
        }
        float3 w = d * t - c0;
        float u = dot(cross(w, e1), n) / nn;
        float v = dot(cross(e0, w), n) / nn;
        if ((u < 0.0f) || (u > 1.0f) || (v < 0.0f) || (v > 1.0f))
        {
            continue;
        }
        if (dot(p - c0, n) * rsqrt(nn) > NORT_PORTAL_NEAR)
        {
            return true;
        }
    }
    return false;
}

// r91 (06bb, switch bit 3 skyshare06bb, with bit 0): the share of the title's miss light (the open sky's) that a ray
// leaving through an opening keeps, by its elevation. A level ray meets what stands outside (the deck's rail, trees,
// houses), in the picture frame's glass about 8 times dimmer than the sky with ray tracing on: the frame's rays rise 7.5
// degrees at most (c3nortpf2a view 2); the doorway floor's, 22 and up, see the sky as ray tracing does (c3nort82walk-rt,
// c3nort88walk-nort). Only those two ends are measured: the rise between them is chosen, smooth so that a floor has no line.
#define NORT_SKY_FROM 0.16f   // sine of the ray's elevation (9.2 degrees): up to it none of the sky,
#define NORT_SKY_FULL 0.34f   //   (19.9 degrees) from it on all of it
float nort_sky_share(float3 d)
{
    return smoothstep(NORT_SKY_FROM, NORT_SKY_FULL, d.z * rsqrt(max(dot(d, d), 1.0e-12f)));
}

// round 78 (06bb, room06bb, ray_out): whether a reflected ray from the surface at o (camera-relative) along d leaves
// through an opening of the interior of the camera's room `camera` (the room group compare of nort_beyond_opening; 0:
// any opening): nort_opening_cone's crossing test without a cone (its plane crossed outward, more than 0.01 m along the
// ray, within its edges). A floor by the sliding door whose ray goes out of the door while the door is off the screen
// sees the outside, as the traced ray does with ray tracing on: it keeps the title's miss light, not the room's.
bool nort_ray_out(uint camera, float3 o, float3 d)
{
    float dd = dot(d, d);
    if (!(dd > 0.0f) || any(isnan(o)) || any(isinf(o)) || any(isnan(d)) || any(isinf(d)))
    {
        return false;
    }
    d = d * rsqrt(dd);
    uint count = min(nort_openings.Load(0), NORT_OPENINGS);
    [loop]
    for (uint k = 0u; k < count; k++)
    {
        uint at = 16u + 48u * k;
        uint4 a = nort_openings.Load4(at);
        if ((camera != 0u) && ((a.w >> 5u) != (camera >> 5u)))
        {
            continue;
        }
        float3 c0 = asfloat(a.xyz);
        float3 e0 = asfloat(nort_openings.Load3(at + 16u));
        float3 e1 = asfloat(nort_openings.Load3(at + 32u));
        float3 n = cross(e0, e1);
        float nn = dot(n, n);
        float den = dot(n, d);
        // Out only, as nort_opening_cone: cross(e0, e1) points out of the room.
        if (!(nn > 0.0f) || !(den > 1.0e-6f))
        {
            continue;
        }
        float t = dot(n, c0 - o) / den;
        if (!(t > 0.01f))
        {
            continue;
        }
        float3 w = o + d * t - c0;
        float u = dot(cross(w, e1), n) / nn;
        float v = dot(cross(e0, w), n) / nn;
        if ((u >= 0.0f) && (u <= 1.0f) && (v >= 0.0f) && (v <= 1.0f))
        {
            return true;
        }
    }
    return false;
}

// r97 (06bb, switch bit 5 doorsees06bb, with bit 0): what a reflected ray that leaves through an opening meets in its plane.
// nort_ray_out takes the title's whole portal for open sky: the blind drawn over a third of the deck door and the stile
// between its panes lit the floor as the panes do (c3nortr94a, the blind's part of the floor's reflection 1.02 of the panes',
// ray tracing 0.46).
// The camera's picture of the plane says it (nort_opening_seen): at the crossing where the camera sees it, else at the nearest
// height above or below it that it sees (panes, stile and drawn blind stand upright), else what such rays learnt there before.
#define NORT_LOOK_SLIDES 16u    // places tried to each side, a 16th of the opening's height apart
#define NORT_LOOK_AT 0x9b1d0u   // 32 places (openings.rs) of 48 bytes: the opening's tag, 3 free; 4 words known; 4 words open: a bit
#define NORT_LOOK_BYTES 48u     //   a bin, 32 along x 4 up (shader_replace.rs LOOK_AT, STATE_BYTES)

struct NortLook
{
    bool crossed;   // the ray leaves through an opening
    uint sees;      // nort_opening_seen: 0 not known, 1 something stands in it there, 2 open
    bool now;       // the camera sees it this frame, at p; else learnt
    float3 p;
};

NortLook nort_look(GiCtx c, uint camera, float3 o, float3 d)
{
    NortLook r = (NortLook)0;
    float dd = dot(d, d);
    if (!(dd > 0.0f) || any(isnan(o)) || any(isinf(o)) || any(isnan(d)) || any(isinf(d)))
    {
        return r;
    }
    d = d * rsqrt(dd);
    uint count = min(nort_openings.Load(0), NORT_OPENINGS);
    float best = 1.0e30f;
    float3 c0 = float3(0.0f, 0.0f, 0.0f);
    float3 e0 = c0;
    float3 e1 = c0;
    float2 uv = float2(0.0f, 0.0f);
    uint2 id = uint2(0u, 0u);
    [loop]
    for (uint k = 0u; k < count; k++)           // the nearest opening crossed outward: nort_ray_out's tests
    {
        uint at = 16u + 48u * k;
        uint4 a = nort_openings.Load4(at);
        if ((camera != 0u) && ((a.w >> 5u) != (camera >> 5u)))
        {
            continue;
        }
        uint4 b = nort_openings.Load4(at + 16u);
        uint4 f = nort_openings.Load4(at + 32u);
        float3 m = cross(asfloat(b.xyz), asfloat(f.xyz));
        float nn = dot(m, m);
        float den = dot(m, d);
        if (!(nn > 0.0f) || !(den > 1.0e-6f))
        {
            continue;
        }
        float t = dot(m, asfloat(a.xyz) - o) / den;
        if (!(t > 0.01f) || !(t < best))
        {
            continue;
        }
        float3 w = o + d * t - asfloat(a.xyz);
        float u = dot(cross(w, asfloat(f.xyz)), m) / nn;
        float v = dot(cross(asfloat(b.xyz), w), m) / nn;
        if ((u >= 0.0f) && (u <= 1.0f) && (v >= 0.0f) && (v <= 1.0f))
        {
            best = t;
            c0 = asfloat(a.xyz);
            e0 = asfloat(b.xyz);
            e1 = asfloat(f.xyz);
            uv = float2(u, v);
            id = uint2(min(f.w, NORT_OPENINGS - 1u), b.w);
            r.crossed = true;
        }
    }
    if (!r.crossed)
    {
        return r;
    }
    // The edge nearer to upright is the height; an opening that lies (a skylight) has none: only its crossing is looked at.
    bool up1 = abs(e1.z) * length(e0) >= abs(e0.z) * length(e1);
    float3 eh = up1 ? e1 : e0;
    float3 ew = up1 ? e0 : e1;
    float h = up1 ? uv.y : uv.x;
    float along = up1 ? uv.x : uv.y;
    float3 n = cross(e0, e1);
    uint tries = (abs(eh.z) > 0.7f * length(eh)) ? (2u * NORT_LOOK_SLIDES + 1u) : 1u;
    [loop]
    for (uint i = 0u; i < tries; i++)
    {
        float s = h + (((i & 1u) != 0u) ? 1.0f : -1.0f) * float((i + 1u) >> 1u) / float(NORT_LOOK_SLIDES);
        if ((s < 0.0f) || (s > 1.0f))
        {
            continue;
        }
        float3 p = c0 + ew * along + eh * s;
        uint sees = nort_opening_seen(c, p, n);
        if (sees != 0u)
        {
            r.sees = sees;
            r.now = true;
            r.p = p;
            h = s;
            break;
        }
    }
#ifdef LARP_COUNTS
    // What was seen is learnt by the opening's place (its tag: a place given to another opening starts anew); a ray that sees
    // nothing of its column takes the nearest height learnt there. A word changes only where its bit does. Atomics of
    // the lane's own: no wave operation.
    uint base = NORT_LOOK_AT + NORT_LOOK_BYTES * id.x;
    uint bit = 1u << min(uint(along * 32.0f), 31u);
    uint row = min(uint(h * 4.0f), 3u);
    uint had = gi_counts.Load(base);
    uint was;
    if (r.now && (had != id.y))
    {
        gi_counts.InterlockedCompareExchange(base, had, id.y, was);
        if (was == had)
        {
            gi_counts.Store4(base + 16u, uint4(0u, 0u, 0u, 0u));
            gi_counts.Store4(base + 32u, uint4(0u, 0u, 0u, 0u));
        }
    }
    else if (r.now)
    {
        uint open = gi_counts.Load(base + 32u + 4u * row);
        if ((r.sees == 2u) && ((open & bit) == 0u))
        {
            gi_counts.InterlockedOr(base + 32u + 4u * row, bit, was);
        }
        else if ((r.sees == 1u) && ((open & bit) != 0u))
        {
            gi_counts.InterlockedAnd(base + 32u + 4u * row, ~bit, was);
        }
        if ((gi_counts.Load(base + 16u + 4u * row) & bit) == 0u)
        {
            gi_counts.InterlockedOr(base + 16u + 4u * row, bit, was);
        }
    }
    else if (had == id.y)
    {
        uint4 known = gi_counts.Load4(base + 16u);
        uint4 open = gi_counts.Load4(base + 32u);
        [loop]
        for (uint j = 0u; j < 8u; j++)
        {
            int y = int(row) + (((j & 1u) != 0u) ? 1 : -1) * int((j + 1u) >> 1u);
            if ((y >= 0) && (y < 4) && ((known[uint(y)] & bit) != 0u))
            {
                r.sees = ((open[uint(y)] & bit) != 0u) ? 2u : 1u;
                break;
            }
        }
    }
#endif
    return r;
}

#ifdef LARP_COUNTS
// A ray saw opening `place` (tag `tag`) open or shut. Atomics of the lane's own: no wave operation.
void nort_open_put(uint place, uint tag, bool open)
{
    uint at = GI_OPEN_AT + 8u * place;
    uint had = gi_counts.Load(at + 4u);
    if (had != tag)
    {
        uint was;
        gi_counts.InterlockedCompareExchange(at + 4u, had, tag, was);
        if (was == had)
        {
            uint old;
            gi_counts.InterlockedExchange(at, 0u, old);
        }
    }
    uint one = open ? 0x10001u : 1u;
    uint v;
    gi_counts.InterlockedAdd(at, one, v);
    v += one;
    if ((v & 0xffffu) >= GI_OPEN_KEEP)
    {
        // Halves both, unless another ray changed the word since: that one is past the limit as well and tries in
        // its turn, so of many at once the last one always halves.
        uint o;
        gi_counts.InterlockedCompareExchange(at, v, ((v >> 17u) << 16u) | ((v & 0xffffu) >> 1u), o);
    }
}

// The share of rays opening `place` lets through, as it was last seen.
float nort_open_get(uint place, uint tag)
{
    uint2 w = gi_counts.Load2(GI_OPEN_AT + 8u * place);
    if (w.y != tag)
    {
        return GI_OPEN_UNSEEN;
    }
    float seen = float(w.x & 0xffffu);
    float open = min(float(w.x >> 16u), seen);
    return (open + GI_OPEN_UNSEEN * GI_OPEN_PRIOR) / (seen + GI_OPEN_PRIOR);
}
#else
void nort_open_put(uint place, uint tag, bool open)
{
}

float nort_open_get(uint place, uint tag)
{
    return GI_OPEN_UNSEEN;
}
#endif

#endif
