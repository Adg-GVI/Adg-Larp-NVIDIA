// The card test's program for roomcells.hlsli (rooms_tests.rs). One dispatch is one step of a frame, in the passes'
// order: op 3 (06bb: the outside's light, by its rays' ways), op 1 (b48d's first 32 groups), op 0 (b48d's pixels), op 2 (a ray); for the
// day rays' table op 4 (b48d's day rays) in place of op 0, op 5 (what a day ray takes) in place of op 2; op 6 a ray that
// marches the screen first (room72). r95: op 7 the day gate's latch, op 8 a wave of one ray of b48d (rc_day_ray, rc_thin_ray).
// Light comes in as the pictures hold it: `light` and `lamp` are texels of the lit picture, taken times `decode` (word 0
// of the exposure constants), and the pass stores by `scale` (word 1). With decode * scale = 1, as the title has them, a
// test can change the exposure from frame to frame and nothing kept may move.
cbuffer C : register(b0, space0) { uint op_count; uint room; float x; float y; float light; float lamp; float decode; float sky; };
RWByteAddressBuffer out_words : register(u0, space0);
ByteAddressBuffer table_lists : register(t252, space1);
ByteAddressBuffer view_shifts : register(t253, space1);
ByteAddressBuffer heap_ByteAddressBuffer(uint i) { ByteAddressBuffer r = ResourceDescriptorHeap[i]; return r; }
Texture2D<float4> heap_Texture2D_float4(uint i) { Texture2D<float4> r = ResourceDescriptorHeap[i]; return r; }
#define GI_COUNTS_AT 0u
#define GI_ROOMS
#define NORT_PORTAL_NEAR 0.5f
#include "gi.hlsli"
#include "openings.hlsli"
#include "roomcells.hlsli"
// The title's picture of the rooms (b48d reads its instances' rooms) stands at t243: x > 0 a room's surface.
bool gi_room_px(uint2 px) { return gi_bounce.Load(int3(px, 0)).x > 0.0f; }
// op_count: the op in bits 0-7, bit 8: the camera is outside; bits 16-31: cells in a row (at most 32) a frame puts into,
// the first three with `lamp`. The camera's room is `room` unless bit 9 is set: then room 0x2c1, of another interior.
// Bit 10: the surfaces face up (a floor), else east, towards the rays of op 2, which go west. Bit 11: the camera sees the
// scene: it looks along +y, what it sees stands at one over t241's depth. Bit 12 (op 6): the camera looks along -x.
// Bit 13: the pixels are of an instance with a portal (op 0); a tinted half of the sky's rays (op 3, dome76). Bit 31: the
// switch's bit 7, daycells (r94: b48d sets RcFrame's from it). Bits 22 and 23 (r95): the switch's bits 12 and 10 (with 11), the
// camera's room 0x123, its lights by the latch; bit 24 (op 8): the day ray by r94's steps. So the cells are bits 16-21.
// Bit 25 (r97, with bit 31): the settled daylight and the mark a cell answers by, stepped in op 1 as b48d steps it (rc_settle);
// bits 26 and 27 (r96): the switch's bits 4 and 15 (flatfill, lampcap). Op 9 (r97): rc_window at (x, y, 0.2), the normal at the
// angle `lamp` from +x.
[WaveSize(32)] [numthreads(32, 1, 1)] void main(uint3 g : SV_GroupID)
{
    uint op = op_count & 255u;
    bool inside = (op_count & 256u) == 0u;
    uint camera = !inside ? 0u : (((op_count & 512u) != 0u) ? 0x2c1u : room);
    uint cells = (op_count >> 16u) & 63u;
    RcFrame f = rc_frame();
    f.daycells = (op_count >> 31u) != 0u;
    if ((op_count & (1u << 22u)) != 0u)
    {
        bool none;
        uint cam = inside ? 0x123u : 0u;
        bool gate = nort_daygate(cam, none);
        rc_seenday(f, true, inside, cam, gate, none, (op_count & (1u << 23u)) != 0u);
    }
    uint lane = WaveGetLaneIndex();
    f.flatfill = (op_count & (1u << 26u)) != 0u;
    f.lampcap = (op_count & (1u << 27u)) != 0u;
    if ((op_count & (1u << 25u)) != 0u)
    {
        rc_settle(f, (op == 1u) && (g.x == 0u) && (lane == 0u), true, inside, camera);
    }
    float scale = 1.0f / decode;
    float3 w = float3(x, y, 0.5f) + f.at;       // relative to the camera, as the probes are; z 0.5 of the camera's metre
    if (op == 0u)
    {
        uint r = 0u;
        if (!f.hold && (lane < cells) && rc_learns(inside, camera, room, !inside && ((op_count & 8192u) != 0u)))
        {
            r = rc_put(f, room, w + float3(float(lane), float(g.x), 0.0f), ((op_count & 1024u) != 0u) ? float3(0.0f, 0.0f, 1.0f) : float3(1.0f, 0.0f, 0.0f),
                ((lane < 3u) ? lamp : light).xxx * decode * scale);
        }
        // No sum of a constant (README "Counters"): what this test does not use is 0 by a value of the constants'.
        uint none = min(op, lane);
        rc_count(uint4((lane < cells) ? 1u : 0u, (f.hold && (lane < cells)) ? 1u : 0u, none, (r == 2u) ? 1u : 0u),
            uint4((r == 1u) ? 1u : 0u, none, none, none), none, uint64_t(none), uint64_t(none));
    }
    if ((op == 1u) && f.valid)
    {
        GiCtx c = (GiCtx)0;
        c.valid = (op_count & 2048u) != 0u;
        c.m0 = c.r0 = float3(1.0f, 0.0f, 0.0f);
        c.m1 = float3(0.0f, 0.0f, 1.0f);
        c.m2 = float3(0.0f, 1.0f, 0.0f);
        c.r1 = float3(0.0f, 0.0f, 1.0f);
        c.r2 = float3(0.0f, 1.0f, 0.0f);
        c.c8 = 1.0f;
        c.depth = 1u;
        c.dims = float2(16.0f, 16.0f);
        c.dtex = uint2(16u, 16u);
        rc_take(f, c, g.x, lane, scale, inside, camera);
    }
    if ((op == 2u) && (lane == 0u))
    {
        // r94: as b48d takes it (rc_fill_light), `light` times `decode` standing for the mean of the view's own rays.
        bool cell;
        bool fallen;
        bool unlearnt;
        float3 a = rc_fill_light(f, room, w, float3(-1.0f, 0.0f, 0.0f), 12.0f, (light * decode).xxx, cell, fallen, unlearnt);
        float3 m;
        bool typical = rc_mean(room, m);
        out_words.Store2(32, uint2(unlearnt ? 1u : 2u, fallen ? 1u : 2u));
        out_words.Store4(0, uint4(cell ? 1u : 2u, asuint(a.x), typical ? 1u : 2u, asuint(m.x)));
        out_words.Store4(16, uint4(asuint(f.sky), f.hold ? 1u : 2u, gi_counts.Load(RC_HOLD_AT), rc_capped ? 1u : 2u));
    }
    if ((op == 6u) && (lane == 0u))
    {
        // room72: a room pixel's ray at w along (light, lamp, 0) as b48d takes it: the march on the screen (64 x 64, depth
        // one over t241's, lit as t240 holds it at half that, times `decode`; `sky` the steps' jitter), a hit on a face
        // its pixel lies behind none (rc_hit), else the hit's light; without a hit the first cell of `room` on its way.
        GiCtx c = (GiCtx)0;
        c.valid = true;
        bool west = (op_count & 4096u) != 0u;
        c.m0 = west ? float3(0.0f, 0.0f, -1.0f) : float3(1.0f, 0.0f, 0.0f);
        c.m1 = west ? float3(1.0f, 0.0f, 0.0f) : float3(0.0f, 0.0f, 1.0f);
        c.m2 = float3(0.0f, 1.0f, 0.0f);
        c.r0 = west ? float3(0.0f, 1.0f, 0.0f) : float3(1.0f, 0.0f, 0.0f);
        c.r1 = float3(0.0f, 0.0f, 1.0f);
        c.r2 = west ? float3(-1.0f, 0.0f, 0.0f) : float3(0.0f, 1.0f, 0.0f);
        c.c8 = 1.0f;
        c.depth = 1u;
        c.dims = float2(64.0f, 64.0f);
        c.dtex = uint2(64u, 64u);
        c.rtex = uint2(32u, 32u);
        c.decode = decode;
        float3 o = w - f.at;
        float3 d = normalize(float3(light, lamp, 0.0f));
        GiHit h = gi_march(c, o, d, 0.1f, 12.0f, sky);
        RcHit m = rc_hit(h.hit, c, o, d, h.t);
        float3 a;
        float known;
        bool cell = rc_along(f, room, w, d, 12.0f, a, known);
        bool hit = h.hit && !m.behind;
        float3 l = hit ? h.light : (cell ? a : float3(-1.0f, -1.0f, -1.0f));
        out_words.Store4(0, uint4(h.hit ? 1u : 2u, m.behind ? 1u : 2u, m.room ? 1u : 2u, asuint(l.x)));
        out_words.Store(16, asuint(h.light.x));
    }
    if (op == 3u)
    {
        // 06bb's: `sky` is the title's miss light before the store scale; lanes 0-7 look down, at a ground 50 times darker,
        // lanes 8-31 up, in a fan over half the compass about where the camera looks (bits 12 and 15: 0 east, 1 west, 2
        // north, 3 south), at heights by group and lane (sky74: the dome's bins). Bit 14: a sun in the east, the sky
        // 2^(0.5 cos(way) + 0.4 z) times `sky`. The fan turned 20 degrees on (sky-check): its edges fall inside the dome's
        // sectors, as a view's do, not on their bounds (where every bin is either seen whole or not at all).
        uint look = ((op_count >> 12u) & 1u) | (((op_count >> 15u) & 1u) << 1u);
        float face = float(look & 1u) * 3.14159265f + float(look >> 1u) * 1.57079633f + 0.34906585f;
        float a = face + ((float(lane) - 7.5f) / 24.0f - 0.5f) * 3.14159265f;
        float z = 0.12f + 0.86f * (float((g.x * 7u + lane) & 15u) + 0.5f) / 16.0f;
        float r = sqrt(1.0f - z * z);
        float3 d = float3(r * cos(a), r * sin(a), (lane >= 8u) ? z : -z);
        float shape = ((op_count & 16384u) != 0u) ? exp2(0.5f * cos(a) + 0.4f * z) : 1.0f;
        // Bit 13 with the camera inside (dome76; outside it is op 0's portal): a tinted half of the fan, by the frame's
        // parity: lanes 8-19 one frame, 20-31 the next, put their rays twice and twice as bright, the other half's half as
        // bright (rays and light of a bin go together).
        bool tinted = inside && ((op_count & 8192u) != 0u);
        bool bright = tinted && (lane >= 8u) && ((lane < 20u) == ((f.n & 1u) == 0u));
        shape *= !tinted ? 1.0f : (bright ? 2.0f : 0.5f);
        rc_sky_put(true, d, (lane >= 8u) ? (sky * shape) : (0.02f * sky));
        rc_sky_put(bright, d, sky * shape);
    }
    // The day rays' table (rc_day_*): `room` is an opening's place | way out << 8 | its tag << 16.
    uint place = room & 255u;
    uint bin = (room >> 8u) & 255u;
    if (op == 4u)
    {
        // b48d's day rays of `light`: lanes 0-15 out along the way, 16-31 along the next.
        rc_day_put(f, true, place, (lane < 16u) ? bin : (bin + 1u), (light * decode * scale).xxx, RC_MOST);
    }
    if ((op == 7u) && (lane == 0u))
    {
        nort_daygate_latch(0x123u);
    }
    if (op == 8u)
    {
        // A wave of one ray at (x, y, 0.2) out along the angle `lamp`: room bits 0-12 the pixel's room, 13 day, 14 moved, 15 the
        // second try, 16 off the day, 17 the probe's flag, 18-24 the ray's number, 25 the march ended in the sky; `sky` the
        // march's hit, metres (0: none); `light` the title's lookup. The camera at 0 looks along +x (bit 12: -x).
        bool west = (op_count & 4096u) != 0u;
        GiCtx c = (GiCtx)0;
        c.valid = true;
        c.r0 = west ? float3(0.0f, 1.0f, 0.0f) : float3(0.0f, -1.0f, 0.0f);
        c.r1 = float3(0.0f, 0.0f, 1.0f);
        c.r2 = west ? float3(-1.0f, 0.0f, 0.0f) : float3(1.0f, 0.0f, 0.0f);
        c.m0 = west ? float3(0.0f, 0.0f, -1.0f) : float3(0.0f, 0.0f, 1.0f);
        c.m1 = west ? float3(1.0f, 0.0f, 0.0f) : float3(-1.0f, 0.0f, 0.0f);
        c.m2 = float3(0.0f, 1.0f, 0.0f);
        c.c8 = 1.0f;
        c.depth = 1u;
        c.dims = float2(16.0f, 16.0f);
        c.dtex = uint2(16u, 16u);
        c.rtex = uint2(8u, 8u);
        c.decode = decode;
        uint own_room = room & 8191u;
        float3 o = float3(x, y, 0.2f);
        float3 d = float3(cos(lamp), sin(lamp), 0.0f);
        bool day = ((room >> 13u) & 1u) != 0u;
        bool moved = ((room >> 14u) & 1u) != 0u;
        bool back = ((room >> 15u) & 1u) != 0u;
        bool off = ((room >> 16u) & 1u) != 0u;
        NortOpening by = nort_opening_cone(own_room, o, d, NORT_CONE_TAN);
        uint seen = (day && by.inside) ? nort_opening_seen(c, o + d * by.t, by.n) : 0u;
        RcDayRay r;
        [branch]
        if ((op_count & (1u << 24u)) == 0u)
        {
            r = rc_day_ray(f, c, by, own_room, o, d, inside, day, moved, back, off, seen, scale, light.xxx);
        }
        else
        {
            // r94's: every moved day ray puts the title's and takes its bin's, from outside the bin's alone.
            bool keeps = day && moved && !(scale == 0.0f);
            rc_day_put(f, keeps, by.place, by.bin, light.xxx, RC_MOST);
            float3 k;
            r.kept = (keeps || (day && !inside && !(scale == 0.0f))) && rc_day_kept(f, by.place, by.bin, by.tag, k);
            r.light = r.kept ? (k * scale) : light.xxx;
            r.own = false;
        }
        GiHit h = (GiHit)0;
        h.hit = sky > 0.0f;
        h.t = sky;
        float3 thin;
        bool takes = rc_thin_ray(f, own_room, ((room >> 17u) & 1u) != 0u, (room >> 18u) & 127u, o, d, h, ((room >> 25u) & 1u) != 0u, scale, thin);
        if (lane == 0u)
        {
            out_words.Store4(0, uint4(asuint(r.light.x), r.kept ? 1u : 2u, r.own ? 1u : 2u, takes ? 1u : 2u));
            out_words.Store(16, asuint(thin.x));
        }
    }
    if ((op == 9u) && (lane == 0u))
    {
        out_words.Store(0, asuint(rc_window(room, float3(x, y, 0.2f), float3(cos(lamp), sin(lamp), 0.0f))));
    }
    if ((op == 5u) && (lane == 0u))
    {
        // What a day ray of tag `room >> 16` takes, and the bin's updates, its tag and the two banks' counts.
        float3 k;
        bool kept = rc_day_kept(f, place, bin, room >> 16u, k);
        uint at = RC_DAY_AT + RC_DAY_BYTES * (RC_DAY_BINS * place + bin);
        out_words.Store4(0, uint4(kept ? 1u : 2u, asuint(k.x), gi_counts.Load(at + 4u) >> 16u, gi_counts.Load(at + 8u)));
        out_words.Store2(16, uint2(gi_counts.Load(at + 40u), gi_counts.Load(at + 72u)));
    }
}
