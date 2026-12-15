// iproom.hlsli: the primary probes' rooms without ray tracing (CGBJ C3NORT r85, switch bit 13 `roomprimary`;
// docs/topics/ray-tracing-off.md "The primary probes' rooms"). Included by 3592426e3e9142d8 (Primary_GatherVBuffer_WithFar)
// and fb351395fc26d2d8 (CS_Primary_InsideGeometryCheck).
//
// The title (its ISA, dxc_xs -dumpbin of fb351395fc26d2d8): InsideGeometryCheck writes each primary entry's word of the
// virtual table (table 5 +0xc0): the entry's index (17 bits) with the room of its nearest hits (bits 17-28, from +0xa0)
// where at least half of its rays hit an instance of a room (+0x60, the resolves' count; the rays are the GI constants'
// word at table 4 +0x280 +0x588, squared), else region 0. The mirror's lighting PS_MIRROR_PBR_MATERIAL_STANDARD
// 6ae44005bc936404 (and CS_Primary_Shade 2fe078146e7045ff for the primary rays' hits) counts a primary cell only where
// its region equals the pixel's (the pixel's from its instance's room). Without ray tracing no resolve runs: every cell
// is region 0, and every pixel of a room's instance in the mirror (the door, the room beyond it) gets no indirect light.
//
// With bit 13: 3592 gives each probe it gathers (one lane a probe: its first group's first lane) the camera's room, or
// region 0 where the camera's segment to the probe goes out
// through an opening of the camera's interior and the probe lies past its plane by more than IPR_NEAR (ipr_beyond:
// openings.hlsli nort_beyond_opening, copied; a test holds the two equal); InsideGeometryCheck takes it (and empties it)
// and gives an entry the title's count leaves untagged (in our mode always) that room. The camera's room alone: the
// openings list holds the portals to the outside only, so a probe in another room of the house takes the camera's room.
//
// Whose entry (r90): the title builds the virtual table anew each frame (CS_Primary_UpdateVirtualTable 715da27a0501263f, its
// ISA: it reads last frame's table, table 4 +0xa0, and writes the other of two buffers, table 5 +0x180: the entry's index is
// its place in this frame's request list, bits 0-16, and the region, bits 17-28, is carried over by cell). Both files
// use that new index: the gather list's .y (321cc098721d9ca3 writes the list at table 5 +0x0 of 3592 and fb35 as
// (cell, new table's word & 0x1ffff)). r85-r89's 3592 put by its _859, last frame's word of the cell, so a probe's region went to
// whatever entry has that number now: the glass's flashing came and went with bit 13 (c3nortpf2a).
// (c3nortroom91 ran that path once more, r90's switch bit 12: removed in r95.)
//
// The words: per primary entry a half word (two a word, the entry's low bit the half) at IPR_AT, behind the irradiance
// cache's (shader_replace.rs PRIMARY_ROOM_AT, STATE_BYTES): IPR_SET | the region's 12 bits. The including file defines
// IPR_BUFFER as its declaration of the counters' buffer (u252 space1) and, for ipr_beyond, declares the openings
// (`nort_openings`, t244 space1; the .inputs' `openings` line), or defines IPR_NO_BEYOND (fb35: the take alone).
// Nothing here without LARP_COUNTS.

#ifndef C3NORT_IPROOM_HLSLI
#define C3NORT_IPROOM_HLSLI

#define IPR_AT 0x5b1d0u         // shader_replace.rs PRIMARY_ROOM_AT: IC_ROOM_AT + 2 x 32768
#define IPR_PROBES 131072u      // the virtual table's entry index: 17 bits
#define IPR_SET 0x8000u         // a half word 3592 wrote (with the region in its low 12 bits; 0 beyond an opening)
#define IPR_OPENINGS 32u        // openings.hlsli NORT_OPENINGS
#define IPR_NEAR 0.5f           // NORT_PORTAL_NEAR as b48d and 06bb define it

#ifdef LARP_COUNTS
#ifndef IPR_NO_BEYOND
// 3592: whether the probe at p (camera-relative, the space of the openings) lies beyond an opening of the interior of
// the camera's room `camera`: openings.hlsli nort_beyond_opening with this file's names (round 78; its comment there).
bool ipr_beyond(uint camera, float3 p)
{
    float l = length(p);
    if (!(l > 0.0f) || any(isnan(p)) || any(isinf(p)))
    {
        return false;
    }
    float3 d = p / l;
    uint count = min(nort_openings.Load(0), IPR_OPENINGS);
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
        if (dot(p - c0, n) * rsqrt(nn) > IPR_NEAR)
        {
            return true;
        }
    }
    return false;
}

// r87, switch bit 14 (closedprimary): whether the ray from o (camera-relative, the openings' space) along the unit d goes
// out through an opening of the interior of the camera's room `camera` before t_end (out only: cross(e0, e1) points out
// of the room), as ipr_beyond tests the camera's segment.
bool ipr_goes_out(uint camera, float3 o, float3 d, float t_end)
{
    uint count = min(nort_openings.Load(0), IPR_OPENINGS);
    [loop]
    for (uint k = 0u; k < count; k++)
    {
        uint at = 16u + 48u * k;
        uint4 a = nort_openings.Load4(at);
        if ((a.w >> 5u) != (camera >> 5u))
        {
            continue;
        }
        float3 c0 = asfloat(a.xyz) - o;
        float3 e0 = asfloat(nort_openings.Load3(at + 16u));
        float3 e1 = asfloat(nort_openings.Load3(at + 32u));
        float3 n = cross(e0, e1);
        float nn = dot(n, n);
        float den = dot(n, d);
        if (!(nn > 0.0f) || !(den > 1.0e-6f))
        {
            continue;
        }
        float t = dot(n, c0) / den;
        if (!(t > 0.01f) || !(t < t_end))
        {
            continue;
        }
        float3 w = d * t - c0;
        float u = dot(cross(w, e1), n) / nn;
        float v = dot(cross(e0, w), n) / nn;
        if ((u >= 0.0f) && (u <= 1.0f) && (v >= 0.0f) && (v <= 1.0f))
        {
            return true;
        }
    }
    return false;
}
#endif

// 3592: probe i's region (the camera's room, or 0 beyond an opening), in place of what its half word held.
void ipr_put(uint i, uint region)
{
    if (i < IPR_PROBES)
    {
        uint shift = 16u * (i & 1u);
        uint o;
        IPR_BUFFER.InterlockedAnd(IPR_AT + 4u * (i >> 1u), ~(0xffffu << shift), o);
        IPR_BUFFER.InterlockedOr(IPR_AT + 4u * (i >> 1u), (IPR_SET | (region & 4095u)) << shift, o);
    }
}

// fb35: entry i's half word since its last take (0: none); emptied.
uint ipr_take(uint i)
{
    if (i >= IPR_PROBES)
    {
        return 0u;
    }
    uint shift = 16u * (i & 1u);
    uint o;
    IPR_BUFFER.InterlockedAnd(IPR_AT + 4u * (i >> 1u), ~(0xffffu << shift), o);
    return (o >> shift) & 0xffffu;
}
#endif

#endif
