// icroom.hlsli: the irradiance cache's rooms without ray tracing (CGBJ C3NORT, switch bit 9 `roomb58e`;
// docs/topics/ray-tracing-off.md "The irradiance cache's rooms"). Included by b58eb3ca6ee46427
// (IrradianceCache_GatherVBuffer_WithFar) and efc24eb5fd16cf7a (IrradianceCache_InsideGeometryCheck).
//
// The title (its ISA, dxc_xs -dumpbin): CS_IrradianceCache_Schedule 29cb081b31c4db70 empties two words per cache entry it
// schedules (its table +0xc0 a count, 0; +0x120 a nearest hit, -1); the irradiance cache's resolves (CS_RaytracingResolve,
// e.g. 535f8a954d8ec638) add 1 to the count for each traced hit on an instance of a room (its record's room not 0, 0x1ffd,
// 0x1ffe or 0x1fff) and keep the least (f16(t) << 16) | room; InsideGeometryCheck then gives the entry the room's low 12
// bits (bits 17-28 of the virtual table's word) where more than 31 of the entry's 64 rays did, else region 0. The light
// mixer's CS_LightMixer_SampleIrradianceCache b957ea3d24638c72 counts a cell for a light of a room only where the cell's
// region is that room. Without ray tracing no ray hits, no resolve runs, every cell keeps region 0, and every light of
// a room gets SH 0 (c3nort82buf: the window lights' L0 and palette weight exactly 0, ray tracing's 20-180 and 700-6000).
//
// With bit 9: b58e walks each of an entry's rays through the rooms' cells (roomcells.hlsli, the 1 m cells of a room's
// surfaces b48d keeps) of the camera's room, and counts the entry's rays that meet one with a surface facing the ray: a
// ray that meets the room's own surface, as the title's would hit its instance. InsideGeometryCheck takes the count (and
// empties it) and gives an entry the title's count would not tag (31 or fewer room hits: in our mode always) the camera's
// room where more than 31 of its rays met the room. Only the camera's room: its cells are what the camera has seen.
//
// The words: per cache entry a half word (two a word, the entry's low bit the half) at ICR_AT, behind the switch's word
// (shader_replace.rs IC_ROOM_AT, STATE_BYTES). The including file defines ICR_BUFFER as its declaration of the counters'
// buffer (u252 space1) before including this file. Nothing here without LARP_COUNTS.
//
// Switch bit 14 (closedprimary, iproom.hlsli; docs/topics/ray-tracing-off.md "The primary probes' rooms"): 3592 writes a
// ray of a probe of the camera's room that stays in it as a miss (distance 10000) whose record is the title's light form
// (bit 0 set, RGB as three 10-bit halves: icr_word), carrying the light of the room's cell it met (icr_light: the cell's
// light now, day x the outside's + lamp, as roomcells.hlsli rc_along gives it; else the room's, rc_mean); the shade pass
// 2fe078146e7045ff (in this set) gives such a miss that light in place of the sky. (r86-r87's bit 10, roomlightb58e, did
// the same for b58e's irradiance-cache rays with CS_IrradianceCache_Shade a53a7977fe762268: removed in r88.)

#ifndef C3NORT_ICROOM_HLSLI
#define C3NORT_ICROOM_HLSLI

#define ICR_AT 0x4b1d0u         // shader_replace.rs IC_ROOM_AT: NORT_FLAGS_AT + 16
#define ICR_PROBES 32768u       // the cache's entries: the title's count and nearest-hit buffers hold 32768 words each
#define ICR_MORE 31u            // InsideGeometryCheck: a cell takes the room where more than 31 of its 64 rays met it
#define ICR_WALK 16u            // cells a ray passes through, at most (roomcells.hlsli RC_WALK)
#define ICR_FACING 0.2f         // a cell's side the ray goes against by more than this faces it (RC_FACING)
#define ICR_CAMERA_AT 0x1f8u    // roommap.hlsli GI_CAMERA_ROOM_AT: bit 31 stored, bit 30 an interior, bits 0-12 the room
#define ICR_TAIL_AT 1552u       // roomcells.hlsli RC_TAIL_AT in t244: frame, hold, far hold, 1 where there is an origin;
                                //   the origin in the world's metres (openings.rs `step`; every reader's tail has it)
// The rooms' cells as roomcells.hlsli keeps them (a test holds these equal to its RC_AT, RC_BYTES, RC_CELLS, RC_SHIFT,
// RC_TRIES and its rc_key and rc_place).
#define ICR_CELLS_AT 0x11c0u
#define ICR_CELL_BYTES 64u
#define ICR_CELLS 4096u
#define ICR_SHIFT 20u
#define ICR_TRIES 8u
// The outside's light and the rooms' lights as roomcells.hlsli keeps them (icr_light; a test holds these equal to its
// RC_HEAD_AT, RC_ROOM_AT and RC_FEW).
#define ICR_HEAD_AT 0x1180u     // RC_HEAD_AT: the outside's light by turns at +8 + 8 x (the tail's frame & 1)
#define ICR_ROOMS_AT 0xe00u     // RC_ROOM_AT: 32 rooms of four words
#define ICR_FEW_CELLS 6u        // RC_FEW: cells from which a room has a light of its own
// r94, switch bit 7 (daycells): the mark of a cell lit by day and the outside's light it is asked by (roomcells.hlsli
// RC_LIT_INSIDE, r97: icr_light is asked with the camera in a room alone; RC_DAY_SEEN, RC_DAY_ASKED, rc_unlearnt_share; the
// same test).
#define ICR_LIT_INSIDE 0x40000000u
#define ICR_DAY_SEEN 300.0f
#define ICR_DAY_ASKED 900.0f
#define ICR_DAYGATE_ACC_AT 0x119cu // r87 bit 11: b957ea3d24638c72's day gate word (roomcells.hlsli NORT_DAYGATE_ACC_AT)
#define ICR_DAYGATE_L0 20.0f    // roomcells.hlsli NORT_DAYGATE_L0 (b957's gate_over counts the lights at or above it)

#ifdef LARP_COUNTS
// The camera's room as the title's word stores it, where the camera is in an interior and it names one room (not 0 and
// none of the region marks 0x1ffd, 0x1ffe, 0x1fff, which the resolves take no room for); else 0. One load a wave.
uint icr_room()
{
    uint w = 0u;
    if (WaveIsFirstLane())
    {
        w = ICR_BUFFER.Load(ICR_CAMERA_AT);
    }
    w = WaveReadLaneFirst(w);
    uint room = w & 8191u;
    bool one = ((w >> 30u) == 3u) && (room != 0u) && (room != 0x1ffdu) && ((room & 0x1ffeu) != 0x1ffeu);
    return one ? room : 0u;
}

uint icr_key(uint room, int3 c)
{
    uint3 u = uint3(c);
    return 0x80000000u | (room << 14u) | ((u.x & 31u) << 9u) | ((u.y & 31u) << 4u) | (u.z & 15u);
}

uint icr_place(uint key, uint i) { return ICR_CELLS_AT + ICR_CELL_BYTES * ((((key * 0x9e3779b1u) >> ICR_SHIFT) + i) & (ICR_CELLS - 1u)); }

// The cell's byte, 0 for none (roomcells.hlsli rc_find).
uint icr_find(uint key)
{
    [loop]
    for (uint i = 0u; i < ICR_TRIES; i++)
    {
        uint at = icr_place(key, i);
        uint k = ICR_BUFFER.Load(at);
        if (k == key)
        {
            return at;
        }
        if (k == 0u)
        {
            break;
        }
    }
    return 0u;
}

// Whether the ray from w (the world's metres) along the unit d meets a cell of `room` with a surface that faces it, within
// ICR_WALK cells from the one the point `from` metres along it lies in; t: where it enters that cell (from w); cell: its
// byte (icr_light reads it). From cell to cell, as rc_along (roomcells.hlsli). Bit 9's count and bit 14's light walk from
// 0 (the probe's own cell). (r87's bit 10 walked its light from 1.25 m, as rc_along from RC_FROM: a 1 m cell holds the
// sides of every surface in it, so the probe's own cell faces most rays it sends.)
bool icr_meets(uint room, float3 w, float3 d, float from, out float t, out uint cell)
{
    t = 0.0f;
    cell = 0u;
    float3 o = w + d * from;
    float3 c = floor(o);
    bool3 up = d >= 0.0f;
    float3 inv = 1.0f / select(abs(d) > 1.0e-6f, d, select(up, 1.0e-6f, -1.0e-6f));
    float3 next = (c + select(up, 1.0f, 0.0f) - o) * inv;
    float3 g = -d;
    uint facing = (((g.x > ICR_FACING) ? 1u : 0u) | ((g.x < -ICR_FACING) ? 2u : 0u) | ((g.y > ICR_FACING) ? 4u : 0u)
        | ((g.y < -ICR_FACING) ? 8u : 0u) | ((g.z > ICR_FACING) ? 16u : 0u) | ((g.z < -ICR_FACING) ? 32u : 0u)) << 4u;
    float at_t = from;
    [loop]
    for (uint k = 0u; k < ICR_WALK; k++)
    {
        uint at = icr_find(icr_key(room, int3(c)));
        if (at != 0u)
        {
            // As rc_along: the cell's steps (bits 0-3, a cell with light now) and its surfaces' sides (bits 4-9).
            uint pw = ICR_BUFFER.Load(at + 16u);
            if (((pw & 15u) != 0u) && ((pw & facing) != 0u))
            {
                t = at_t;
                cell = at;
                return true;
            }
        }
        float n = min(next.x, min(next.y, next.z));
        float3 go = (next.x == n) ? float3(1.0f, 0.0f, 0.0f) : ((next.y == n) ? float3(0.0f, 1.0f, 0.0f) : float3(0.0f, 0.0f, 1.0f));
        c += go * select(up, 1.0f, -1.0f);
        next += go * abs(inv);
        at_t = from + n;
    }
    return false;
}

// The share a cell never lit by day does not answer by (roomcells.hlsli rc_unlearnt_share).
float icr_unlearnt_share(float sky)
{
    float x = saturate(log2(max(sky, 1.0f) / ICR_DAY_SEEN) / log2(ICR_DAY_ASKED / ICR_DAY_SEEN));
    return x * x * (3.0f - 2.0f * x);
}

// The room's light (roomcells.hlsli rc_mean): false, 0, where it has none of its own.
bool icr_room_light(uint room, out float3 light)
{
    uint4 s = ICR_BUFFER.Load4(ICR_ROOMS_AT + 16u * (room & 31u));
    light = float3(f16tof32(s.y), f16tof32(s.y >> 16u), f16tof32(s.z));
    bool ok = ((s.x & 8191u) == room) && (((s.x >> 13u) & 2047u) >= ICR_FEW_CELLS) && all(isfinite(light)) && all(light >= 0.0f);
    light = ok ? light : float3(0.0f, 0.0f, 0.0f);
    return ok;
}

// Bit 14: the light of the cell at byte `at` of `room` (icr_meets) before the store scale: day x the outside's light
// of the tail's frame `frame` + lamp, as rc_along gives it; where the cell has none, the room's (rc_mean: RC_FEW cells
// or more). False where the outside's light is not known yet, or neither has a light. daycells (switch bit 7, r94): a
// cell never lit by the settled day (r97) gives the room's light by day, its own where the room has none (as rc_fill_light).
bool icr_light(uint at, uint frame, uint room, bool daycells, out float3 light)
{
    light = float3(0.0f, 0.0f, 0.0f);
    float sky = asfloat(ICR_BUFFER.Load(ICR_HEAD_AT + 8u + 8u * (frame & 1u)));
    if (!(sky > 0.0f) || !(sky < 1.0e8f))
    {
        return false;
    }
    if (at != 0u)
    {
        uint3 p = ICR_BUFFER.Load3(at + 4u);
        light = float3(f16tof32(p.x), f16tof32(p.x >> 16u), f16tof32(p.y)) * sky
            + float3(f16tof32(p.y >> 16u), f16tof32(p.z), f16tof32(p.z >> 16u));
        if (all(isfinite(light)) && all(light >= 0.0f) && (dot(light, float3(1.0f, 1.0f, 1.0f)) > 0.0f))
        {
            float unlearnt = daycells ? icr_unlearnt_share(sky) : 0.0f;
            float3 mean;
            if ((unlearnt > 0.0f) && ((ICR_BUFFER.Load(at + 20u) & ICR_LIT_INSIDE) == 0u) && icr_room_light(room, mean) && any(mean > 0.0f))
            {
                light = lerp(light, mean, unlearnt);
            }
            return true;
        }
    }
    return icr_room_light(room, light);
}

// Bit 14: the title's light-form record word as CS_IrradianceCache_Shade a53a7977fe762268 and CS_Primary_Shade
// 2fe078146e7045ff decode it (f16 of 0x7fe0 & (w >> 17), (w >> 7), (w << 3): R in bits 22-31, G 12-21, B 2-11, each the
// half's bits 5-14, rounded; bit 0 set): below the halves' infinity (an exponent of 30 at most).
uint icr_word(float3 l)
{
    uint3 h = min((f32tof16(max(l, 0.0f)) + 16u) >> 5u, 0x3dfu);
    return 1u | (h.z << 2u) | (h.y << 12u) | (h.x << 22u);
}

// One more of entry i's rays met the room.
void icr_add(uint i)
{
    if (i < ICR_PROBES)
    {
        uint o;
        ICR_BUFFER.InterlockedAdd(ICR_AT + 4u * (i >> 1u), 1u << (16u * (i & 1u)), o);
    }
}

// Entry i's rays that met the room since its last take; emptied.
uint icr_take(uint i)
{
    if (i >= ICR_PROBES)
    {
        return 0u;
    }
    uint shift = 16u * (i & 1u);
    uint o;
    ICR_BUFFER.InterlockedAnd(ICR_AT + 4u * (i >> 1u), ~(0xffffu << shift), o);
    return (o >> shift) & 0xffffu;
}
#endif

#endif
