// roomcells.hlsli: the light of the rooms' surfaces, kept where they are in the world (C3NORT,
// docs/topics/ray-tracing-off.md "Indoors"), for b48d48f8304e5bd3: what a room's ray that leaves the screen meets does
// not depend on where the camera looks.
//   - Every sixteenth ray of a pixel of the camera's interior, or of any room's with the camera outside (rc_learns),
//     puts that pixel's own light (the last frame's lit picture t240, moved by the motion vectors) into the cell of 1 m
//     its surface lies in, by room.
//   - A cell keeps two parts of its light: `day`, per unit of the outside's light, and `lamp`. Its light now is
//     day * outside + lamp, so a cell out of view follows the outside as it changes, a little every frame, and nothing
//     is dropped. New light goes to `day` while the outside is bright (RC_DAY of it against RC_NIGHT) and the light is
//     more than lamps give (RC_NIGHT), else to `lamp`.
//   - A cell keeps which way its surfaces face (six sides). A missed ray takes the light of the first cell of its room
//     on its way with a surface that faces it: not of the floor or the wall it leaves. Where it meets none, the room's
//     light: the mean of the cells' square roots, squared (their plain mean is mostly the lamp's own corner).
//   - A person leaves cells in mid-air. A cell the camera sees through RC_THROUGH frames running, at a point of it that
//     changes each frame, with no light from it, is given back.
//   - All of it is light before the store scale ("decoded"): the lit picture times word 0 of the exposure constants, as
//     the title decodes it, and the title's own miss light before word 1 multiplies it. Both go into the pass's output
//     by the same word 1, so they are one unit, and the exposure is in neither.
//   - A frame's light goes into one of two banks by turns; the pass's first 32 groups take the other one, which no
//     group writes, so that a sum and its count belong together. Group g owns the rooms whose low five bits are g.
//   - The outside's light b48d's day rays take (openings.hlsli) is kept the same way by opening place and way out
//     (rc_day_*, RC_DAY_AT): per unit of the outside's light, in banks by turns, group g owning place g, begun again
//     when another opening takes the place or the camera cuts far. A day ray then takes what its bin has settled at, not
//     one frame's lookup of the title's probes (ghost59 D2).
//   - The outside's light (sky74) is the sky dome's, not the view's: 06bb's upward rays put the title's miss light into
//     128 bins of way out over the upper sky (rc_sky_put); each bin keeps its light, a bin in view steps towards what it
//     is measured at, the bins out of view keep theirs (r90; but on a change of the whole sky), and the
//     outside's light is the mean over all 128 (rc_dome_step). Where the camera looks only says which bins are
//     measured, not what the mean is (c3nort72play: the view's mean swung 4560-6716 between 5 s windows in room 289,
//     its light with it). Narrow bins (32 sectors): a bin at the edge of the view's rays is measured over part of it;
//     with 8 sectors their part's slope moved the whole dome 1.13-1.34 times between views (sky-check's model).
//   - A cell remembers whether it got light by day (RC_LIT_BY_DAY, r94). One seen only at night has no `day` part, so at noon
//     it would give what the lamps gave (c3nortpf4: 0.5 a ray where a noon load has 135). With switch bit 7 (`daycells`) such
//     a cell gives the room's light by day (rc_fill_light) and has no part in the room's mean, until it is seen by day.
//     r97: with the camera inside `by day` is once the room's daylight has settled (RC_LIT_INSIDE, rc_settle), for a cell out
//     of view keeps what it was given last (c3nortpf1: the first seconds of a day load 600-780, then 12); and each cell
//     gets the light the room's openings bring to its place (rc_window), which no ray brings since bit 11.
//   - By night switch bits 4 (`flatfill`, a pin) and 15 (`lampcap`, r96) hold what a cell beside a lamp gives a ray.
//   - With switch bit 12 (`seenday`, r95) the day bins of the camera's room's openings hold what the camera's picture shows
//     through them, not the title's lookup (which indoors finds no probe of the outside): the daylight of a room with no
//     placed light (rc_day_ray) and behind a thin blind in a room with window lights (rc_thin_ray). RcFrame's `own`, `thin`.
// The frame's number, the camera's place and whether it jumped come behind the openings at t244 (openings.rs `step`).
// Include after gi.hlsli; after openings.hlsli (06bb6e728c7c99bf too since r97: rc_day_seen) for all but rc_sky_put, rc_dome_*
// and rc_mean. Nothing here is done without LARP_COUNTS.

#ifndef C3NORT_ROOMCELLS_HLSLI
#define C3NORT_ROOMCELLS_HLSLI

#define RC_TAIL_AT 1552u        // in t244: frame, hold, far hold, 1 where there is a camera; its place in the world's metres

#define RC_SUMS_AT 0x788u       // 15 sums of 64 bits, in the order of RC_*
#define RC_SAMPLES 0u           //   pixels whose light was asked for: held + unlit + dropped + those put
#define RC_HELD 1u              //     the camera or the outside's light had just jumped, or that is not known yet
#define RC_UNLIT 2u             //     no light there (off the last picture)
#define RC_DROPPED 3u           //     no place in the table
#define RC_MADE 4u              //   cells made
#define RC_FILLS 5u             //   rays that take the room's light: from a cell, from the room's, or the view's mean
#define RC_FILL_CELL 6u
#define RC_FILL_ROOM 7u
#define RC_FRAMES 8u            //   frames taken in
#define RC_EMPTY 9u             //   cells given back because the camera saw through them,
#define RC_FREED 10u            //     and all given back
#define RC_AGAIN 11u            //   cells seen for RC_SETTLED frames again after RC_AWAY or more out of view,
#define RC_AGAIN_SAME 12u       //     their light then within 1.25 times what they gave while out of view
#define RC_KNOWN 13u            //   the light (stored units x1024) of rays that hit the screen,
#define RC_GUESSED 14u          //     and what the cells would have given the same rays

#define RC_UNLEARNT_AT 0x780u   // r94, fills_unlearnt (b0095's word 3, was camera_marks): rays filled from a cell that gave less
                                //   than half of its own light (switch bit 7), of RC_FILL_CELL's

#define RC_ROOM_AT 0xe00u       // 32 rooms of four words: number | cells << 13 | cells seen now << 24; r, g; b, the
                                //   outside's light (halves); the frame
#define RC_HEAD_AT 0x1180u      // the store scale each bank was filled with; from +8 two turns of the outside's light
                                //   (a float) and the frame until which nothing is put
                                // 0x1198-0x119f: r87's day gate (switch bit 11, below); 0x11a0-0x11a3: RC_SETTLE_AT
                                //   (r97, switch bit 7; 06bb's sum of the view's rays until sky74)
#define NORT_DAYGATE_AT 0x1198u // b48d's latch: the room (bits 0-12) | the brightest light of its cache's L0 x 16 (13-31);
                                //   r95: of that field 0 is no light of its own there, 1 not known yet, a light 2 or more
#define NORT_DAYGATE_ACC_AT 0x119cu // b957ea3d24638c72's: bit 31 it ran | asuint of that L0, 1 for a light with none
                                //   (icroom.hlsli ICR_DAYGATE_ACC_AT)
#define NORT_DAYGATE_L0 20.0f   // the L0 (b957's unit, its SH band 0 x 0.886) from which a room's cache lights bring the
                                //   day in: ray tracing's living-room window lights 62-185 (c3nort82buf), its fill light 23.5
#define RC_USED_AT 0x11a4u      // the cells in use, four turns: one counted, one read, two emptied (a bind without a
                                //   dispatch skips one)
#define RC_HOLD_AT 0x11b4u      // bit 0 while the frame holds (rc_frame's hold: a camera's jump, the outside's light
                                //   unknown or just jumped), bit 1 while the camera's jump is a far one (openings.rs
                                //   FAR, not a quick turn about him) or the light unknown (`cut`), written each frame
                                //   b48d takes cells; 34fb's seed waits for bit 1 clear. 0x11b8-0x11bf: 6a62's kept lift
                                //   (lightmix.hlsli LM_KEPT_AT), nothing here touches it
#define RC_AT 0x11c0u           // the cells: key; day r, g; day b, lamp r; lamp g, b (halves); steps | sides << 4 | frame << 10;
#define RC_BYTES 64u            //   light at its return (half) | frames since << 16 | frames seen through << 24 (bits 24-28) |
                                //   RC_LIT_BY_DAY, RC_LIT_INSIDE; two banks of
#define RC_CELLS 4096u          //   sides; two of r, g, b (stored units x RC_FIX) and the count. shader_replace.rs
                                //   STATE_BYTES: 0x11c0 + 4096 * 64
#define RC_SHIFT 20u            // 32 less the bits of RC_CELLS
#define RC_FIX 8192.0f          // and a pixel at most RC_MOST: 21,800 pixels a frame in one cell stay below 2^32
#define RC_MOST 24.0f
#define RC_TRIES 8u             // places looked at: with 4, and 2048 cells, a house of 9 rooms lost 3 % of its cells
#define RC_FEW 6u               // cells from which a room has a light of its own
#define RC_WALK 16u             // cells a ray passes through, at most,
#define RC_FROM 1.25f           //   from this many metres on
#define RC_SIDE 0.5f            // a surface faces a side where its normal has more than this that way; a ray meets a
#define RC_FACING 0.2f          //   side it goes against by more than this (with 0.05 a wall at 45 degrees lights itself)
#define RC_FORGET 256u          // once in so many frames a cell forgets the sides it does not see then
#define RC_THROUGH 24u          // frames seen through after which a cell is empty: what stands there lies
#define RC_CLEAR 0.3f           //   this many metres behind the point looked at;
#define RC_SEES 12.0f           //   looked at as far as this (a cell further off may fall between the probes)
#define RC_STEP 0.1f            // a frame's share in a cell's light, and in the room's
#define RC_DAY 0.04f            // what a surface indoors may hold of the outside's light, against
#define RC_NIGHT 0.5f           //   what lamps give it: which of the two a cell's new light is put down to
#define RC_JUMP 0.7f           // e^0.7: a jump of it by day; the picture's light is not taken for
#define RC_QUIET 45u            //   this many frames after
#define RC_AWAY 150u            // frames unseen after which a cell's return is checked, after
#define RC_SETTLED 30u          //   this many frames in view
#define RC_LIT_BY_DAY 0x20000000u // the cell's word at +20, bit 29 (r94): it got light while the outside was RC_DAY_SEEN or more
#define RC_LIT_INSIDE 0x40000000u // bit 30 (r97): it got light by day with the camera inside and the room's daylight settled
#define RC_SETTLE_AT 0x11a0u    // r97: bits 0-1 the state (0 not known, 1 outside, 2 inside, the day gate shut, 3 open) | the frame
                                //   from which the rooms' daylight has settled << 2
#define RC_SETTLE 480u          //   frames after a change (the hot first light of a load took about 11 s from the gate's opening, c3nortpf1)
// C3HUNT: behind the flags word, before ICR_AT. Dev frames blended, then the cold room and its exact settle tick.
#define RC_ARRIVAL_COUNT 0x4b1c4u
#define RC_ARRIVAL_AT 0x4b1c8u
#define RC_BLEND 120u
#define RC_EARLY_COUNT 0x9b910u // dev only, after the cascade counts: provisional fills and handovers from them
#define RC_WINDOW 0.04f         // r97: an opening's light into a cell, per unit of the outside's light and of rc_window's sum (fitted)
#define RC_CAP 4.0f             // r96, switch bit 15: by night a cell gives a ray this many times its room's mean luma at most (a guess)
#define RC_DAY_SEEN 300.0f      // noon 1400-12000, 08:00 1000-1700 (c3nort76play, 78play), 19:00 0.1; not rc_day_share (a
                                //   half of it is an outside of 12.5, deep twilight: a cell seen then is dark at noon too)
#define RC_DAY_ASKED 900.0f     // with switch bit 7 from here on a cell without the mark does not answer by day; smooth between
#define RC_KEEP 3600u           // frames unseen after which a cell of another interior goes,
#define RC_KEEP_FULL 300u       //   with the table three quarters full,
#define RC_KEEP_OWN 1800u       //   and then one of the camera's own interior

#define RC_DAY_AT 0x411c0u      // b48d's day rays' light (ghost59 D2), behind the cells: by opening place (32, openings.hlsli)
#define RC_DAY_BINS 16u         //   and way out (nort_day_bin), 80 bytes each: kept r, g; kept b | updates << 16 (halves, per
#define RC_DAY_BYTES 80u        //   unit of the outside's light); the opening's tag; the dome's word (sky74); two banks of r, g, b (64 bits each,
                                //   stored units x RC_DAY_FIX), the count and the facade's word (room73: a tile's,
                                //   emptied with the bank). shader_replace.rs STATE_BYTES: RC_DAY_AT +
                                //   32 * 16 * 80
#define RC_DAY_FIX 65536.0f     // a ray of 0.01 stored to 0.1 %; 64-bit sums: no frame's rays in one bin run over
#define RC_DAY_FROM 2u          // updates after which a bin's kept light stands in for a day ray's own
#define RC_DAY_OWN 0x80000000u  // r95, switch bit 12: in a bin's tag, its light is the picture's (RcFrame.own), not the title's
#define RC_DAY_OWN_MOST 1024.0f // such a ray's stored light at most (a noon's sky is about 65, RC_MOST would keep 24 of it;
                                //   32 rays of this stay below 2^32 in rc_day_put's sum)
#define RC_DAY_UNSEEN 0.5f      // where its bin has none: this share of the outside's light (the dome's)
#define RC_THIN_RAY 120u        // the rays from here on a thin surface's probe casts from its back (the title's, its flag bit 0)
// room73: a bank's last word (bank + 28, after the count) is the facade's (roommap.hlsli ROOM_FACADE_AT): one bin a tile.
#if (ROOM_FACADE_AT != RC_DAY_AT + 44u) || (ROOM_FACADE_STRIDE != RC_DAY_BYTES) || (ROOM_FACADE_W * ROOM_FACADE_H != 32u * RC_DAY_BINS)
#error the facade's words are not the day bins' free ones
#endif
#define RC_FACADE_LEAST 0.4f    // 06bb: a surface lies in the room beyond the facade by this many metres (a pane sits up
#define RC_FACADE_SHARE 0.02f   //   to a wall's depth off its portal's plane) and this share of its view depth

// sky74: the sky dome (rc_sky_put, rc_dome_step) in the day bins' free word (bin + 12, the fourth of a bin's first four:
// rc_day_take keeps it), bin k of the first 3 x RC_DOME: dome bin k's sum, then (RC_DOME + k) its rays, then
// (2 RC_DOME + k) its kept light (a float, log2 + 20; 0: never measured; its lowest bit (2^-23 of it) set while the bin
// was measured at the last step: dome76). A dome bin is a way out: RC_DOME_RINGS bands
// of equal height in z from RC_DOME_LOW (each the same solid angle) by RC_DOME_AZ sectors of the compass. Sectors of
// 11.25 degrees: the slope of the sky over the part of an edge bin the view's rays reach is what a turn may move the dome
// by (sky-check, a sun's sky of the test 1.6 times east over west: 8 sectors 1.13 times between views, 32 1.004).
#define RC_DOME_AZ 32u
#define RC_DOME_RINGS 4u
#define RC_DOME 128u
#define RC_DOME_LOW 0.1f        // 06bb's rays that go up (z over this) are the outside's
#define RC_DOME_FIX 32.0f       // a ray's log2 + 20 (0-63) x 32: 2.1 M rays in one bin in a frame stay below 2^32 (06bb
                                //   puts one pixel in four: 1147 x 480 a dispatch, two a frame in cap62off)
#define RC_DOME_LEAST 4u        // rays after which a bin's frame counts
#define RC_DOME_STEP 0.2f       // a measured bin's step towards what it is measured at (log2: an evening's 2 % a frame
                                //   lags 0.15),
#define RC_DOME_MOST 0.1f       //   at most this a frame (7 %)
#define RC_DOME_SKIP 2.0f       // every bin in view now and before measured off by more than this (log2; on a far cut every
#define RC_DOME_SKIP_CUT 1.0f   //   bin in view now, by more than this), all one way, at least
#define RC_DOME_FEW 4u          //   this many: the sky changed (a time skip, lightning), the bins out of view with it
#define RC_DOME_RAIL_AT 0xc0u   // r90: b48d's word 24, dome_rail_x1024 (its .inputs; a test holds it there)
#define RC_DOME_RAIL 1.5f       // a bin out of view is kept within this (log2, 2.8 times) of the kept light of the bins
                                //   measured now, where those are RC_DOME_FEW or more, back by RC_DOME_MOST a frame (the
                                //   sunlit sky of the tests spans 1.3)
#if (2u * RC_DOME + RC_DOME > 32u * RC_DAY_BINS) || (RC_DOME != RC_DOME_AZ * RC_DOME_RINGS) || (RC_DOME_RINGS != 4u)
#error the dome's words do not fit the day bins'
#endif

uint rc_dome_at(uint k) { return RC_DAY_AT + 12u + RC_DAY_BYTES * k; }

// The dome bin of way d (any length; z up), RC_DOME for one that does not go up.
uint rc_dome_bin(float3 d)
{
    float l = length(d);
    float z = (l > 0.0f) ? (d.z / l) : 0.0f;
    if (!(z > RC_DOME_LOW))
    {
        return RC_DOME;
    }
    uint ring = min(uint((z - RC_DOME_LOW) / (1.0f - RC_DOME_LOW) * float(RC_DOME_RINGS)), RC_DOME_RINGS - 1u);
    float a = atan2(d.y, d.x) * (0.5f / 3.14159265f) + 0.5f;
    uint az = min(uint(max(a, 0.0f) * float(RC_DOME_AZ)), RC_DOME_AZ - 1u);
    return ring * RC_DOME_AZ + az;
}

#ifdef LARP_COUNTS
// 06bb: the title's miss light (before the store scale) of a ray along d into its dome bin, if d goes up: the outside's
// light that way. A bin's mean is of logarithms: the sun's disc weighs no more than any other ray. The wave's rays of one
// bin in one sum: a bin by turns.
void rc_sky_put(bool use, float3 d, float luma)
{
    bool ok = use && (luma > 1.0e-5f) && (luma < 1.0e8f) && !any(isnan(d));
    uint key = ok ? rc_dome_bin(d) : RC_DOME;
    key = (key < RC_DOME) ? key : 0xffffffffu;
    // (Rounded by the lane's own share: the wave's rays of one light round to it on the mean, not to the nearest 1/32.)
    float dither = (float(WaveGetLaneIndex() & 31u) + 0.5f) / 32.0f;
    uint2 q = uint2(uint(clamp(log2(max(luma, 1.0e-5f)) + 20.0f, 0.0f, 63.0f) * RC_DOME_FIX + dither), 1u);
    [loop]
    for (uint k = 0u; k < RC_DOME; k++)
    {
        uint first = WaveActiveMin(key);
        if (first == 0xffffffffu)
        {
            break;
        }
        // A product, not a choice: no sum of a constant on one side (README "Wave operations").
        uint2 s = WaveActiveSum(q * uint(key == first));
        if (WaveIsFirstLane())
        {
            uint o;
            gi_counts.InterlockedAdd(rc_dome_at(first), s.x, o);
            gi_counts.InterlockedAdd(rc_dome_at(RC_DOME + first), s.y, o);
        }
        key = (key == first) ? 0xffffffffu : key;
    }
}

// Group 0's first lane (rc_sky_step): the frame's bins into the dome (dome76). A measured bin steps RC_DOME_STEP towards
// its measure, at most RC_DOME_MOST, at once on a far cut (or while the outside is not known: `cut`) or a change of the
// whole sky; one never measured takes its measure. A bin out of view keeps its light (r90), with two exceptions:
// - The whole sky changed: at least RC_DOME_FEW bins in view, now and at the step before (on a cut: now), all measured off
//   the same way by more than RC_DOME_SKIP (on a cut RC_DOME_SKIP_CUT: noon to 08:00 is 1.5 log2, a save loaded at another
//   hour). Then it moves by their mean change. A cut under the same sky moves no bin out of view.
// - The rail: where at least RC_DOME_FEW bins are measured it is held within RC_DOME_RAIL of what they keep (on a jump or a
//   cut, of what they measure), back by RC_DOME_MOST a frame and never further out (at once on a jump or a cut): an evening
//   watched from one window still brings the rest along, 2.8 times behind at most. Few bins' spread says nothing about the
//   sky (one bin of 4 rays had set the limits for all 128). RC_DOME_RAIL_AT sums what it moved them by, the mean over the
//   128 bins x 1024 a frame.
// Until r90 a bin out of view moved by the mean step of those in view (dome76; before it, sky74, by the rays' mean of
// measured - kept, at once: c3nort74play 3.3e3 -> 6.6e4 -> 192 in 15 s). That mean does not sum to nothing under a still
// sky: c3nort89room, the outside 3954 -> 4712 at the table and 2576 -> 10880 in the bathroom with the camera still and the
// title's own miss light flat, and flat itself with the step off (r88's switch bit 15, now the only rule). `dome`: the mean
// of log2 + 20 over the 128 bins, a ring's bins not yet measured counted at
// the mean of its measured ones (else of all); false while none is. Two passes (no arrays of 128 in one lane): the jump
// and the rail's limits from the sums as they are, then each bin's sums taken and emptied.
bool rc_dome_step(bool cut, out float dome)
{
    float2 jump = float2(0.0f, 0.0f);                  // bins in view now and before (on a cut: now): full changes, count
    float2 off = float2(1.0e9f, -1.0e9f);              // those full changes' least and most
    float seen = 0.0f;                                 // bins measured with a light kept
    float4 rail = float4(1.0e9f, -1.0e9f, 1.0e9f, -1.0e9f); // the kept light's least and most of those seen, their measures'
    uint rays = 0u;
    // (8 bins a turn, unrolled within it: one lane's loads and atomics go out together, not one wait each. Never an
    // unroll with a count on the 128: dxc 1.10 then emits that many turns and drops the rest; sky74's first build took
    // bins 0-7 only.)
    [loop]
    for (uint k8 = 0u; k8 < RC_DOME; k8 += 8u)
    [unroll]
    for (uint u = 0u; u < 8u; u++)
    {
        uint k = k8 + u;
        uint s = gi_counts.Load(rc_dome_at(k));
        uint c = gi_counts.Load(rc_dome_at(RC_DOME + k));
        uint bits = gi_counts.Load(rc_dome_at(2u * RC_DOME + k));
        float kept = asfloat(bits);
        rays |= c;
        if ((c >= RC_DOME_LEAST) && (kept > 0.0f))
        {
            float m = float(s) / (RC_DOME_FIX * float(c));
            float d = m - kept;
            seen += 1.0f;
            rail = float4(min(rail.x, kept), max(rail.y, kept), min(rail.z, m), max(rail.w, m));
            if (cut || ((bits & 1u) != 0u))
            {
                jump += float2(d, 1.0f);
                off = float2(min(off.x, d), max(off.y, d));
            }
        }
    }
    float skip = cut ? RC_DOME_SKIP_CUT : RC_DOME_SKIP;
    bool sky = (jump.y >= float(RC_DOME_FEW)) && ((off.x > skip) || (off.y < -skip));
    bool once = cut || sky;
    float moved = sky ? (jump.x / jump.y) : 0.0f;
    bool railed = seen >= float(RC_DOME_FEW);
    float2 lim = once ? rail.zw : rail.xy;
    float top = lim.y + RC_DOME_RAIL;
    float bottom = lim.x - RC_DOME_RAIL;
    float pulled = 0.0f;                               // what the rail moved the bins out of view by
    float4 rs = float4(0.0f, 0.0f, 0.0f, 0.0f);
    float4 rn = float4(0.0f, 0.0f, 0.0f, 0.0f);
    [loop]
    for (uint j8 = 0u; j8 < RC_DOME; j8 += 8u)
    [unroll]
    for (uint v = 0u; v < 8u; v++)
    {
        uint j = j8 + v;
        uint s;
        uint c;
        gi_counts.InterlockedExchange(rc_dome_at(j), 0u, s);
        gi_counts.InterlockedExchange(rc_dome_at(RC_DOME + j), 0u, c);
        uint at = rc_dome_at(2u * RC_DOME + j);
        uint bits = gi_counts.Load(at);
        float kept = asfloat(bits);
        bool measured = c >= RC_DOME_LEAST;
        float m = measured ? (float(s) / (RC_DOME_FIX * float(c))) : 0.0f;
        float d = m - kept;
        // Out of view: its own light, the whole sky's change, the rail.
        float free = kept + moved;
        float away = !railed ? free : (once ? clamp(free, bottom, top)
            : ((free > top) ? max(top, min(free, kept) - RC_DOME_MOST)
                            : ((free < bottom) ? min(bottom, max(free, kept) + RC_DOME_MOST) : free)));
        pulled += (!measured && (kept > 0.0f)) ? abs(away - free) : 0.0f;
        float now = measured ? ((kept > 0.0f) ? (kept + (once ? d : clamp(d * RC_DOME_STEP, -RC_DOME_MOST, RC_DOME_MOST))) : m)
                             : ((kept > 0.0f) ? away : 0.0f);
        now = ((kept > 0.0f) || measured) ? clamp(now, 1.0e-3f, 63.0f) : 0.0f;
        // A step without a ray (06bb not run since the last) leaves the dome as it is, which bins were measured too.
        uint was = (rays == 0u) ? bits : (((now > 0.0f) ? (asuint(now) & ~1u) : 0u) | (measured ? 1u : 0u));
        if (was != bits)
        {
            gi_counts.Store(at, was);
        }
        now = asfloat(was);
        float4 ring = float4(uint4(0u, 1u, 2u, 3u) == (j / RC_DOME_AZ).xxxx);
        rs += ring * now;
        rn += ring * ((now > 0.0f) ? 1.0f : 0.0f);
    }
    if (pulled > 0.0f)
    {
        uint64_t o;
        gi_counts.InterlockedAdd64(RC_DOME_RAIL_AT, uint64_t(pulled * (1024.0f / float(RC_DOME)) + 0.5f), o);
    }
    float all = rs.x + rs.y + rs.z + rs.w;
    float many = rn.x + rn.y + rn.z + rn.w;
    dome = 0.0f;
    if (!(many > 0.0f))
    {
        return false;
    }
    [unroll]
    for (uint r = 0u; r < RC_DOME_RINGS; r++)
    {
        dome += (rn[r] > 0.0f) ? (rs[r] / rn[r]) : (all / many);
    }
    dome /= float(RC_DOME_RINGS);
    return true;
}

// The room's light (before the store scale), once it has RC_FEW cells.
bool rc_mean(uint room, out float3 light)
{
    uint4 s = gi_counts.Load4(RC_ROOM_AT + 16u * (room & 31u));
    light = float3(f16tof32(s.y), f16tof32(s.y >> 16u), f16tof32(s.z));
    return ((s.x & 8191u) == room) && (((s.x >> 13u) & 2047u) >= RC_FEW);
}
#else
void rc_sky_put(bool use, float3 d, float luma) {}
bool rc_mean(uint room, out float3 light) { light = float3(0.0f, 0.0f, 0.0f); return false; }
#endif

#ifdef C3NORT_GI_HLSLI
#ifdef LARP_COUNTS
// room73 (06bb; b48d's rc_hit asks the same): a ray from o (camera-relative) along d met the screen's surface at t, and o
// lies behind the plane of that surface by more than the march's bias: no ray from o reaches that face. From outside a
// room's rays run behind the house's front, whose sunlit face the march meets (room72).
bool rc_behind_of(GiCtx c, float3 o, float3 d, float t)
{
    float3 p = o + normalize(d) * t;
    float3 q = float3(dot(c.r0, p), dot(c.r1, p), dot(c.r2, p));
    if (!c.valid || !(q.z > GI_NEAR) || any(isnan(p)))
    {
        return false;
    }
    float2 uv = float2(q.x / q.z * 0.5f + 0.5f, 0.5f - 0.5f * (q.y / q.z));
    if (!(all(uv >= 0.0f) && all(uv < 1.0f)))
    {
        return false;
    }
    uint2 px = gi_pixel(c, uv);
    float zs = gi_linear(c, gi_depth_at(c, px));
    return dot(gi_normal(c, px), o - gi_position(c, px)) < -(GI_BIAS_BASE + GI_BIAS_SLOPE * zs);
}

// room73 (06bb): whether the surface at o (camera-relative) lies in the room the camera, outside, looks into there: beyond
// the facade (roommap.hlsli room_beyond_facade) by RC_FACADE_LEAST and RC_FACADE_SHARE of its view depth.
bool rc_beyond_facade(GiCtx c, float3 o)
{
    float3 q = float3(dot(c.r0, o), dot(c.r1, o), dot(c.r2, o));
    if (!c.valid || !(q.z > 0.0f) || any(isnan(o)))
    {
        return false;
    }
    float2 uv = float2(q.x / q.z * 0.5f + 0.5f, 0.5f - 0.5f * (q.y / q.z));
    return room_beyond_facade(uv, q.z, RC_FACADE_LEAST, RC_FACADE_SHARE);
}
#else
bool rc_behind_of(GiCtx c, float3 o, float3 d, float t) { return false; }
bool rc_beyond_facade(GiCtx c, float3 o) { return false; }
#endif
#endif

#ifdef C3NORT_OPENINGS_HLSLI
struct RcFrame
{
    bool valid;
    bool hold;          // nothing is put: the last frame's picture is another view's, or has the light of before a jump
    bool cut;           // a camera's far jump (openings.rs FAR) or the outside's light not known: not a turn, not a jump of that light
    uint n;
    float3 at;
    float sky;          // the outside's light, 0 until it is known
    bool daycells;      // switch bit 7 (r94): a cell not yet lit by day does not answer by day. b48d sets it
    bool settled;       //   and (r97, rc_settle) whether the rooms' daylight has settled since the camera came in or the day gate opened
    uint ready;         // C3HUNT: first tick eligible for daylight, and the room fading from the view's mean (0 for none)
    uint arrival;
    uint mark;          //   the mark a cell answers by: RC_LIT_INSIDE with the camera inside, RC_LIT_BY_DAY outside
    bool flatfill;      // switch bit 4 (r96): by night a cell answers with its room's light. b48d sets it
    bool lampcap;       // switch bit 15 (r96): by night a cell answers with RC_CAP times its room's light at most. b48d sets it
    uint own;           // switch bit 12 (r95, rc_seenday): the room whose openings' bins hold the picture's light; 0 none
    bool thin;          //   and whether its window lights bring the day in: only thin surfaces take it (rc_thin_ray)
};

// The tag of a day bin of an opening of `room` with the tag `tag` (openings.rs: it counts from 1): whose light it holds.
uint rc_day_tag(RcFrame f, uint room, uint tag)
{
    return tag ^ (((f.own != 0u) && (room == f.own)) ? RC_DAY_OWN : 0u);
}

uint rc_room(uint key) { return (key >> 14u) & 8191u; }

// 1 while the outside is bright (noon), 0 in the evening and at night, smooth between.
float rc_day_share(float sky)
{
    float x = min(RC_DAY * sky / RC_NIGHT, 1.0e4f);
    x = x * x * x * x;
    return x / (1.0f + x);
}

// r94, switch bit 7: the share a cell never lit by day does not answer by: 0 up to an outside of RC_DAY_SEEN, 1 from
// RC_DAY_ASKED (icroom.hlsli icr_unlearnt_share is its copy).
float rc_unlearnt_share(float sky)
{
    float x = saturate(log2(max(sky, 1.0f) / RC_DAY_SEEN) / log2(RC_DAY_ASKED / RC_DAY_SEEN));
    return x * x * (3.0f - 2.0f * x);
}

uint rc_key(uint room, int3 c)
{
    uint3 u = uint3(c);
    return 0x80000000u | (room << 14u) | ((u.x & 31u) << 9u) | ((u.y & 31u) << 4u) | (u.z & 15u);
}

#ifdef LARP_COUNTS
// The frame's words behind the openings and the outside's light: one load a wave.
RcFrame rc_frame()
{
    uint4 a = uint4(0u, 0u, 0u, 0u);
    uint4 b = uint4(0u, 0u, 0u, 0u);
    uint2 h = uint2(0u, 0u);
    if (WaveIsFirstLane())
    {
        a = nort_openings.Load4(RC_TAIL_AT);
        b = nort_openings.Load4(RC_TAIL_AT + 16u);
        h = gi_counts.Load2(RC_HEAD_AT + 8u + 8u * (a.x & 1u));
    }
    a = WaveReadLaneFirst(a);
    b = WaveReadLaneFirst(b);
    h = WaveReadLaneFirst(h);
    RcFrame f;
    f.n = a.x & 0xffffffu;
    f.at = asfloat(b.xyz);
    f.valid = a.w == 1u;
    float sky = asfloat(h.x);
    f.sky = ((sky > 0.0f) && (sky < 1.0e8f)) ? sky : 0.0f;
    f.hold = (a.y != 0u) || !(f.sky > 0.0f) || ((h.y > f.n) && (h.y - f.n <= RC_QUIET));
    f.cut = (a.z != 0u) || !(f.sky > 0.0f);
    f.daycells = false;
    f.settled = true;
    f.ready = 0u;
    f.arrival = 0u;
    f.mark = RC_LIT_BY_DAY;
    f.flatfill = false;
    f.lampcap = false;
    f.own = 0u;
    f.thin = false;
    return f;
}

// The camera's room (roommap.hlsli), 0 for none: outside, or a doorway.
uint rc_camera()
{
    uint w = 0u;
    if (WaveIsFirstLane())
    {
        w = gi_counts.Load(GI_CAMERA_ROOM_AT);
    }
    uint room = WaveReadLaneFirst(w) & 8191u;
    return (room < 8190u) ? room : 0u;
}

// r87, switch bit 11 (nodayb48d; docs/topics/ray-tracing-off.md "The day gate"): the day gate. CS_LightMixer_
// SampleIrradianceCache b957ea3d24638c72 (in the set) keeps at NORT_DAYGATE_ACC_AT the brightest L0 of the lights of the
// camera's room it lit since b48d last took it (bit 31: it ran). b48d's first lane of group 0 takes it once a dispatch
// (`cam`: rc_camera) into the latch: the room and that L0 x 16; where b957 did not run since, the latch stays, unless the
// camera's room changed (then no gate until b957 runs: the day kept).
// r95: the field's low values tell a room without a light of its own (0: b957 ran and met none; with bit 10 the camera's fill
// light is none) from one not known yet (1). In the frame of a change b957 may still have had the room before, so none met
// then is not known yet; a light is 2 at least. The gate itself is at 320: these values are below it as the 0 of before was.
void nort_daygate_latch(uint cam)
{
    uint acc;
    gi_counts.InterlockedExchange(NORT_DAYGATE_ACC_AT, 0u, acc);
    uint g = gi_counts.Load(NORT_DAYGATE_AT);
    uint met = acc & 0x7fffffffu;
    float l0 = asfloat(met);
    l0 = (isfinite(l0) && (l0 > 0.0f)) ? l0 : 0.0f;
    bool changed = (g & 8191u) != (cam & 8191u);
    if ((acc >> 31u) != 0u)
    {
        uint field = (met != 0u) ? max(min(uint(min(l0, 32767.0f) * 16.0f), 0x7ffffu), 2u) : (changed ? 1u : 0u);
        g = (cam & 8191u) | (field << 13u);
    }
    else if (changed)
    {
        g = (cam & 8191u) | (1u << 13u);
    }
    gi_counts.Store(NORT_DAYGATE_AT, g);
}

// Whether the camera's room `cam` (not 0) has cache lights that bring the day in: the latch names it with an L0 of
// NORT_DAYGATE_L0 or more. One load a wave. none (r95): b957 ran for the room and met no light of its own.
bool nort_daygate(uint cam, out bool none)
{
    uint w = 0u;
    if (WaveIsFirstLane())
    {
        w = gi_counts.Load(NORT_DAYGATE_AT);
    }
    uint g = WaveReadLaneFirst(w);
    bool ours = (cam != 0u) && ((g & 8191u) == cam);
    none = ours && ((g >> 13u) == 0u);
    return ours && (float(g >> 13u) >= NORT_DAYGATE_L0 * 16.0f);
}

// r95, switch bit 12 (seenday; docs/topics/ray-tracing-off.md "The seen day"): `on`, the camera inside in its room `cam`.
// Where the room's window lights pass the gate only its thin surfaces take the picture's light (f.thin); where it has no light
// of its own (`none`, and bit 10, `placed`, else the camera's fill light would be one) its day rays do. A room whose lights
// lie below the gate (dawn, a lamp) and one not known yet: neither. Nor, r95's review, a room without a light while the
// outside is below RC_DAY_SEEN: at night b957 meets none of the living room's window lights either (c3nort93night: the fill
// light alone, 1.00 a pass), so `none` tells the bathroom from it by day only. From there rc_day_ray eases the light in.
void rc_seenday(inout RcFrame f, bool on, bool inside, uint cam, bool gate, bool none, bool placed)
{
    bool act = on && f.valid && inside && (cam != 0u);
    f.thin = act && gate;
    f.own = (act && (gate || (none && placed && (f.sky > RC_DAY_SEEN)))) ? cam : 0u;
}


// r97, switch bit 7: RC_SETTLE_AT's word, stepped by b48d's first lane (`first`) once a frame, behind the latch (nort_daygate_latch),
// and what it says. A doorway (no one room) and a room the gate does not know yet leave it as it is; from the open gate to
// a shut one (into the bathroom, dusk) nothing waits. While not settled no cell takes the inside's mark.
void rc_settle(inout RcFrame f, bool first, bool known, bool inside, uint cam)
{
    if (first && f.valid && known && (!inside || (cam != 0u)))
    {
        uint g = gi_counts.Load(NORT_DAYGATE_AT);
        uint field = g >> 13u;
        uint now = !inside ? 1u : (((g & 8191u) != cam) || (field == 1u)) ? 0u : ((float(field) >= NORT_DAYGATE_L0 * 16.0f) ? 3u : 2u);
        uint was = gi_counts.Load(RC_SETTLE_AT);
        if ((now != 0u) && (now != (was & 3u)))
        {
            bool waits = inside && !((now == 2u) && ((was & 3u) == 3u));
            gi_counts.Store(RC_SETTLE_AT, now | ((waits ? (f.n + RC_SETTLE) : (was >> 2u)) << 2u));
        }
    }
    uint w = 0u;
    if (WaveIsFirstLane())
    {
        w = gi_counts.Load(RC_SETTLE_AT);
    }
    w = WaveReadLaneFirst(w);
    f.settled = !inside || (((w & 3u) >= 2u) && (f.n >= (w >> 2u)));
    f.mark = inside ? RC_LIT_INSIDE : RC_LIT_BY_DAY;
    // C3HUNT: the first marked cells can replace the whole view's fill at once. Only a room seen cold by rc_take
    // before this deadline may fade in. A warm room, another room or a missed observation keeps its usual light.
    f.ready = w >> 2u;
    if (inside && known && f.valid && (cam != 0u) && (f.sky >= RC_DAY_ASKED) && (f.ready >= RC_SETTLE))
    {
        // C3HUNT: the camera's own room may use a surface still being seen before the inside mark.
        // A warm room keeps its own mean. rc_take's samples and marking rules stay the same.
        if (!f.settled && !f.hold && !f.cut && ((w & 3u) >= 2u) && (f.ready - f.n < RC_SETTLE - RC_QUIET))
            f.arrival = cam;
        if (f.settled && (f.n - f.ready < RC_BLEND))
        {
            uint2 cold = 0u;
            if (WaveIsFirstLane())
                cold = gi_counts.Load2(RC_ARRIVAL_AT);
            cold = WaveReadLaneFirst(cold);
            if (all(cold == uint2(cam, f.ready)))
            {
                f.arrival = cam;
#ifdef LARP_DEV_COUNTS
                if (first)
                {
                    uint old;
                    gi_counts.InterlockedAdd(RC_ARRIVAL_COUNT, 1u, old);
                }
#endif
            }
        }
    }
}

// r97, switch bit 7: the light of the openings of `room` on a surface at o (camera-relative) facing n, per unit of the outside's
// light, less RC_WINDOW: the sum over them of A cos cos / (pi d2 + A), from their middles. Place and normal alone: no ray, no
// picture, so it is the same after any history and cannot run away.
float rc_window(uint room, float3 o, float3 n)
{
    float sum = 0.0f;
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
        float3 e0 = asfloat(nort_openings.Load3(at + 16u));
        float3 e1 = asfloat(nort_openings.Load3(at + 32u));
        float3 m = cross(e0, e1);
        float area = length(m);
        float3 v = asfloat(a.xyz) + 0.5f * (e0 + e1) - o;
        float d2 = dot(v, v);
        if (!(area > 0.0f) || !(d2 > 0.0f))
        {
            continue;
        }
        v *= rsqrt(d2);
        sum += area * saturate(dot(v, m) / area) * saturate(dot(v, n)) / (3.14159265f * d2 + area);
    }
    return sum;
}

// Whether `room` is of the interior the camera is in (inside: camera_in_room). In a doorway that is not known: any.
bool rc_ours(bool inside, uint camera, uint room)
{
    return inside && ((camera == 0u) || ((camera >> 5u) == (room >> 5u)));
}

uint rc_place(uint key, uint i) { return RC_AT + RC_BYTES * ((((key * 0x9e3779b1u) >> RC_SHIFT) + i) & (RC_CELLS - 1u)); }

// The sides a vector goes to by more than `least`: +x, -x, +y, -y, +z, -z.
uint rc_sides(float3 v, float least)
{
    return ((v.x > least) ? 1u : 0u) | ((v.x < -least) ? 2u : 0u) | ((v.y > least) ? 4u : 0u) | ((v.y < -least) ? 8u : 0u)
        | ((v.z > least) ? 16u : 0u) | ((v.z < -least) ? 32u : 0u);
}

// Whether the camera sees through a cell at a point of it (another one each frame): what it sees there lies behind.
bool rc_through(GiCtx c, RcFrame f, uint key, uint k)
{
    float3 wrap = float3(32.0f, 32.0f, 16.0f);
    float3 p = float3((key >> 9u) & 31u, (key >> 4u) & 31u, key & 15u)
        + frac(0.5f + float((f.n + 37u * k) & 1023u) * float3(0.81917251f, 0.67104361f, 0.54970048f)) - f.at;
    p -= wrap * round(p / wrap);        // the copy nearest the camera
    float3 q = float3(dot(c.r0, p), dot(c.r1, p), dot(c.r2, p));
    if (!c.valid || !(q.z > GI_NEAR) || (q.z > RC_SEES))
    {
        return false;
    }
    float2 uv = float2(q.x / q.z * 0.5f + 0.5f, 0.5f - 0.5f * (q.y / q.z));
    return all(uv >= 0.0f) && all(uv < 1.0f) && (gi_surface_z(c, uv) > q.z + RC_CLEAR);
}

// The cell's byte, 0 for none. A key of 0 was never used, 1 was given back.
uint rc_find(uint key)
{
    [loop]
    for (uint i = 0u; i < RC_TRIES; i++)
    {
        uint at = rc_place(key, i);
        uint k = gi_counts.Load(at);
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

uint rc_make(uint key, out bool made)
{
    made = false;
    uint at = rc_find(key);
    [loop]
    for (uint i = 0u; (i < RC_TRIES) && (at == 0u); i++)
    {
        uint to = rc_place(key, i);
        uint k = gi_counts.Load(to);
        if (k < 2u)
        {
            uint was;
            gi_counts.InterlockedCompareExchange(to, k, key, was);
            made = was == k;
            k = was;
        }
        at = (made || (k == key)) ? to : 0u;
    }
    return at;
}

// A cell's two parts, from its words 1 to 3.
void rc_parts(uint3 c, out float3 day, out float3 lamp)
{
    day = float3(f16tof32(c.x), f16tof32(c.x >> 16u), f16tof32(c.y));
    lamp = float3(f16tof32(c.y >> 16u), f16tof32(c.z), f16tof32(c.z >> 16u));
}

// The last frame's lit picture at uv, moved by the motion vectors, before the store scale; below 0: none there, or of
// another surface (gi.hlsli gi_same). test: 0 not tested, 1 the same surface, 2 another.
float3 rc_own(GiCtx c, float2 uv, out uint test)
{
    float3 none = float3(-1.0f, -1.0f, -1.0f);
    test = 0u;
    if (!c.valid || !c.has_mv)
    {
        return none;
    }
    float2 at = uv + heap_Texture2D_float4(c.mv).Load(int3(gi_pixel(c, uv), 0)).xy / c.dims;
    if (!(all(at >= 0.0f) && all(at < 1.0f)))
    {
        return none;
    }
    uint2 texel = min(uint2(at * c.dims * 0.5f), c.rtex - 1u);
    if (gi_tests())
    {
        test = gi_same(c, texel, 2u, gi_surface_z(c, uv)) ? 1u : 2u;
        if (test == 2u)
        {
            return none;
        }
    }
    float3 l = gi_radiance.Load(int3(texel, 0)).xyz * c.decode;
    return (all(l >= 0.0f) && !any(isnan(l)) && !any(isinf(l))) ? l : none;
}

// A pixel's light into the cell at w; n: its normal. stored: in stored units (the light times the store scale: rc_take
// divides by it).
// 0 put, 1 put into a new cell, 2 no place.
uint rc_put(RcFrame f, uint room, float3 w, float3 n, float3 stored)
{
    bool made;
    uint at = rc_make(rc_key(room, int3(floor(w))), made);
    if (at == 0u)
    {
        return 2u;
    }
    uint o;
    uint sides = rc_sides(n, RC_SIDE);
    gi_counts.InterlockedOr(at + 24u + 4u * (f.n & 1u), (sides != 0u) ? sides : 63u, o);
    at += 32u + 16u * (f.n & 1u);
    uint3 q = uint3(min(stored, RC_MOST) * RC_FIX + 0.5f);
    gi_counts.InterlockedAdd(at, q.x, o);
    gi_counts.InterlockedAdd(at + 4u, q.y, o);
    gi_counts.InterlockedAdd(at + 8u, q.z, o);
    gi_counts.InterlockedAdd(at + 12u, 1u, o);
    return made ? 1u : 0u;
}

// The first cell of `room` on the way from w along the unit d, up to `most` metres, with a surface that faces the ray: its
// light now (before the store scale). From cell to cell, not by steps: steps of 1 m walked past one wall cell in four.
// known: 1, less for a cell without the frame's mark (f.mark: never lit by day), by day, with switch bit 7 (rc_unlearnt_share).
bool rc_along(RcFrame f, uint room, float3 w, float3 d, float most, out float3 light, out float known, out float recent)
{
    light = float3(0.0f, 0.0f, 0.0f);
    known = 1.0f;
    recent = 0.0f;
    float unlearnt = f.daycells ? rc_unlearnt_share(f.sky) : 0.0f;
    float3 o = w + d * RC_FROM;
    float3 c = floor(o);
    bool3 up = d >= 0.0f;
    float3 inv = 1.0f / select(abs(d) > 1.0e-6f, d, select(up, 1.0e-6f, -1.0e-6f));
    float3 t = (c + select(up, 1.0f, 0.0f) - o) * inv;
    float at_t = RC_FROM;
    uint facing = rc_sides(-d, RC_FACING) << 4u;
    [loop]
    for (uint k = 0u; (k < RC_WALK) && (at_t < most); k++)
    {
        uint at = rc_find(rc_key(room, int3(c)));
        if (at != 0u)
        {
            uint4 p = gi_counts.Load4(at + 4u);
            if (((p.w & 15u) != 0u) && ((p.w & facing) != 0u))
            {
                float3 day;
                float3 lamp;
                rc_parts(p.xyz, day, lamp);
                light = day * f.sky + lamp;
                if (unlearnt > 0.0f)
                {
                    uint data = gi_counts.Load(at + 20u);
                    if ((data & f.mark) == 0u)
                        known = 1.0f - unlearnt;
                    // C3HUNT: only the facing surface being refreshed. A cell back after RC_AWAY can retain
                    // a load's hot light, so wait for its return check. The first inside mark resets steps to 1.
                    [branch] if ((room != 0u) && (room == f.arrival) && (f.settled || (known < 1.0f)))
                    {
                        uint age = (f.n - (p.w >> 10u)) & 0x3fffffu;
                        if (((data & RC_LIT_BY_DAY) != 0u) && (((data >> 16u) & 255u) == 0u)
                            && (f.settled || ((p.w & 15u) == 15u)))
                        {
                            // A load's first light can exceed a room's share of the sky even while in view.
                            float limit = RC_DAY * f.sky;
                            recent = (1.0f - smoothstep(1.0f, 8.0f, float(age)))
                                * (1.0f - smoothstep(0.5f * limit, limit, gi_luma(light)));
                        }
                    }
                }
                return true;
            }
        }
        float next = min(t.x, min(t.y, t.z));
        float3 go = (t.x == next) ? float3(1.0f, 0.0f, 0.0f) : ((t.y == next) ? float3(0.0f, 1.0f, 0.0f) : float3(0.0f, 0.0f, 1.0f));
        c += go * select(up, 1.0f, -1.0f);
        t += go * abs(inv);
        at_t = RC_FROM + next;
    }
    return false;
}

// What a room's ray that met nothing on the screen takes (b48d; before the store scale): the light of the first cell on its
// way (`cell`), else the room's (`typical`), else `view_mean`, the mean of the view's own rays. Switch bit 7 (f.daycells): a
// cell never lit by day gives the room's light, or the view's mean, by the share it is not known by (its own where both are
// 0); `unlearnt`: it gave less than half of its own. r96: by night (rc_day_share) a cell gives its room's mean with bit 4
// (f.flatfill), RC_CAP times its luma at most with bit 15 (f.lampcap); nothing where the room has no light of its own.
static bool rc_capped = false;  // the last call's cell held more than those bits let it give, at night (b48d's fills_capped)
float3 rc_fill_light(RcFrame f, uint room, float3 w, float3 d, float most, float3 view_mean, out bool cell, out bool typical, out bool unlearnt)
{
    float3 light;
    float known;
    float recent;
    cell = rc_along(f, room, w, d, most, light, known, recent);
    typical = false;
    unlearnt = cell && (known < 0.5f);
    if (!cell || (known < 1.0f))
    {
        float3 mean;
        bool has = rc_mean(room, mean);
        float3 other = has ? mean : view_mean;
        // Only replace the view fallback. The provisional light has no weight in the room's slots or in the cache.
        [branch] if (!f.settled && !has && (recent > 0.0f) && any(view_mean > 0.0f))
        {
            float elapsed = float(RC_SETTLE - (f.ready - f.n));
            float share = recent * smoothstep(float(RC_QUIET), float(RC_QUIET + RC_BLEND), elapsed);
#ifdef LARP_DEV_COUNTS
            uint count = WaveActiveCountBits(share > known);
            if (WaveIsFirstLane() && (count != 0u))
            {
                uint64_t old;
                gi_counts.InterlockedAdd64(RC_EARLY_COUNT, uint64_t(count), old);
            }
#endif
            known = max(known, share);
            unlearnt = known < 0.5f;
        }
        typical = !cell && has;
        light = !cell ? other : (any(other > 0.0f) ? lerp(other, light, known) : light);
    }
    rc_capped = false;
    float3 own_room;
    if (cell && (f.flatfill || f.lampcap) && rc_mean(room, own_room))
    {
        float l = gi_luma(light);
        float top = gi_luma(own_room) * (f.flatfill ? 1.0f : RC_CAP);
        float by_day = rc_day_share(f.sky);
        rc_capped = (l > top) && (by_day < 0.5f);
        float3 held = f.flatfill ? own_room : ((l > top) ? (light * (top / l)) : light);
        light = lerp(held, light, by_day);
    }
    // Keep learning at full strength. Fade only the answer, from the same fallback an unmarked cell used.
    [branch] if (f.settled && (f.arrival != 0u) && (room == f.arrival) && any(view_mean > 0.0f))
    {
        float progress = smoothstep(0.0f, float(RC_BLEND), float(f.n - f.ready));
        // Carry the provisional share across the first mark. A current surface never fades back to the view.
        light = lerp(view_mean, light, lerp(recent, 1.0f, progress));
#ifdef LARP_DEV_COUNTS
        uint count = WaveActiveCountBits(recent > 0.0f);
        if (WaveIsFirstLane() && (count != 0u))
        {
            uint64_t old;
            gi_counts.InterlockedAdd64(RC_EARLY_COUNT + 8u, uint64_t(count), old);
        }
#endif
    }
    return light;
}

// Group 0, its first lane: the outside's light for the next frame, the sky dome's (rc_dome_step) with 06bb's rays of
// this one in it: the same wherever the camera looks (sky74; until then the mean of the rays the view cast, eased 0.2 a
// frame outside e^0.18 of it and 0.002 inside, so a turn moved the whole room's light, then it settled), at most 7 % a
// frame but on a far cut or a change of the whole sky (dome76).
void rc_sky_step(RcFrame f, float scale)
{
    gi_counts.Store(RC_HEAD_AT + 4u * (f.n & 1u), asuint(scale));
    gi_counts.Store(RC_USED_AT + 4u * ((f.n + 1u) & 3u), 0u);
    gi_counts.Store(RC_USED_AT + 4u * ((f.n + 2u) & 3u), 0u);
    uint2 h = gi_counts.Load2(RC_HEAD_AT + 8u + 8u * (f.n & 1u));
    float dome;
    if (rc_dome_step(f.cut, dome))
    {
        float m = exp2(dome - 20.0f);
        float sky = f.sky;
        if ((sky > 0.0f) && (abs(log(m / sky)) > RC_JUMP) && (RC_DAY * max(m, sky) > 0.1f))
        {
            h.y = f.n + RC_QUIET;
        }
        h.x = asuint(m);
    }
    gi_counts.Store2(RC_HEAD_AT + 8u + 8u * ((f.n + 1u) & 1u), h);
}

uint rc_day_at(uint place, uint bin)
{
    return RC_DAY_AT + RC_DAY_BYTES * (RC_DAY_BINS * min(place, NORT_OPENINGS - 1u) + (bin & (RC_DAY_BINS - 1u)));
}

// A day ray's light (stored units: the title's lookup, or the picture's, r95; `most` at most) into this frame's bank of its
// opening's place and way out; not while the frame holds. The wave's rays of one bin in one sum: a bin by turns, as many
// turns as bins.
void rc_day_put(RcFrame f, bool use, uint place, uint bin, float3 stored, float most)
{
    bool ok = use && f.valid && !f.hold && !any(isnan(stored));
    uint key = ok ? (RC_DAY_BINS * min(place, NORT_OPENINGS - 1u) + (bin & (RC_DAY_BINS - 1u))) : 0xffffffffu;
    uint4 q = uint4(uint3(clamp(stored, 0.0f, most) * RC_DAY_FIX + 0.5f), 1u);
    [loop]
    for (uint k = 0u; k < 32u; k++)
    {
        uint first = WaveActiveMin(key);
        if (first == 0xffffffffu)
        {
            break;
        }
        // A product, not a choice: no sum of a constant on one side (README "Wave operations").
        // (32 rays of RC_DAY_OWN_MOST stay below 2^32 in the wave's sum.)
        uint4 s = WaveActiveSum(q * uint(key == first));
        if (WaveIsFirstLane())
        {
            uint at = RC_DAY_AT + RC_DAY_BYTES * first + 16u + 32u * (f.n & 1u);
            uint64_t o;
            uint n;
            gi_counts.InterlockedAdd64(at, uint64_t(s.x), o);
            gi_counts.InterlockedAdd64(at + 8u, uint64_t(s.y), o);
            gi_counts.InterlockedAdd64(at + 16u, uint64_t(s.z), o);
            gi_counts.InterlockedAdd(at + 24u, s.w, n);
        }
        key = (key == first) ? 0xffffffffu : key;
    }
}

// What a day ray of opening `tag` through `place` along way `bin` takes from the bin: its kept light (before the store
// scale), once it was updated RC_DAY_FROM times for that opening; not on a far cut or before the outside's light is known.
bool rc_day_kept(RcFrame f, uint place, uint bin, uint tag, out float3 light)
{
    light = float3(0.0f, 0.0f, 0.0f);
    if (!f.valid || f.cut)
    {
        return false;
    }
    uint3 w = gi_counts.Load3(rc_day_at(place, bin));
    if ((w.z != tag) || ((w.y >> 16u) < RC_DAY_FROM))
    {
        return false;
    }
    light = float3(f16tof32(w.x), f16tof32(w.x >> 16u), f16tof32(w.y)) * f.sky;
    return true;
}

// r95, switch bit 12: the last frame's lit picture where the camera sees p (camera-relative), a point of an opening seen
// open (nort_opening_seen 2), before the store scale; below 0: none. Moved by the motion vectors, the sky as the march takes
// it (gi_march), a surface only where the last frame showed it too (gi_same: not Jason's light where he stood).
float3 rc_day_seen(GiCtx c, float3 p)
{
    float3 none = float3(-1.0f, -1.0f, -1.0f);
    float3 q = float3(dot(c.r0, p), dot(c.r1, p), dot(c.r2, p));
    if (!c.valid || !(q.z > GI_NEAR))
    {
        return none;
    }
    float2 uv = float2(q.x / q.z * 0.5f + 0.5f, 0.5f - 0.5f * (q.y / q.z));
    if (!(all(uv >= 0.0f) && all(uv < 1.0f)))
    {
        return none;
    }
    uint2 px = gi_pixel(c, uv);
    float d = gi_depth_at(c, px);
    if (c.has_mv)
    {
        float2 mv = heap_Texture2D_float4(c.mv).Load(int3(px, 0)).xy;
        uv += all(abs(mv) < c.dims) ? (mv / c.dims) : float2(0.0f, 0.0f);
        if (!(all(uv >= 0.0f) && all(uv < 1.0f)))
        {
            return none;
        }
    }
    uint2 texel = min(uint2(uv * c.dims * 0.5f), c.rtex - 1u);
    if ((d != 0.0f) && !gi_same(c, texel, 2u, gi_linear(c, d)))
    {
        return none;
    }
    float3 l = gi_radiance.Load(int3(texel, 0)).xyz * c.decode;
    return (all(l >= 0.0f) && any(l > 0.0f) && !any(isnan(l)) && !any(isinf(l))) ? l : none;
}

// What a ray of `room`'s pixel at o along the unit d, out through the opening `by`, takes for the outside's light (stored
// units), and what it puts into the bin of its way out. day: a day ray; moved: looked up beyond its opening; back: by the
// title's second try at the pixel; off: taken off the day (bit 11); seen: what the camera sees at its crossing, asked for a
// day ray (nort_opening_seen); scale: the store scale; title: the title's lookup.
// The title's light: every moved day ray puts its own, and once the bin has settled takes the bin's, by this frame's outside;
// with the camera outside it puts nothing and takes the bin as kept from inside (room73).
// r95, switch bit 12, in the room rc_seenday names (f.own): the bins hold the picture's light. Every ray whose crossing the
// camera sees open puts what it sees there, one taken off the day too; a day ray of the second try takes its bin, else
// RC_DAY_UNSEEN of the outside's (`own`), from an outside of RC_DAY_SEEN up to all of it at RC_DAY_ASKED (rc_unlearnt_share),
// the title's for the rest; one whose first try found probes keeps the title's.
struct RcDayRay
{
    float3 light;
    bool kept;          // the light is the bin's
    bool own;           // the picture's bin or the outside's share, not the title's lookup
};

RcDayRay rc_day_ray(RcFrame f, GiCtx c, NortOpening by, uint room, float3 o, float3 d, bool inside, bool day, bool moved, bool back,
    bool off, uint seen, float scale, float3 title)
{
    bool ours = (f.own != 0u) && (room == f.own);
    bool can = !(scale == 0.0f);
    bool keeps = day && moved && can;
    // (Below 0: none. Not a constant, so that no copy of the put's wave operations stands on the side without one: README
    // "Wave operations".)
    float3 picture = (-1.0f - abs(scale)).xxx;
    if (ours && can && by.inside && !f.hold && (keeps || off))
    {
        float3 p = o + d * by.t;
        uint open = day ? seen : nort_opening_seen(c, p, by.n);
        if (open == 2u)
        {
            picture = rc_day_seen(c, p);
        }
    }
    bool sees = all(picture >= 0.0f);
    rc_day_put(f, ours ? sees : keeps, by.place, by.bin, ours ? (picture * scale) : title, ours ? RC_DAY_OWN_MOST : RC_MOST);
    RcDayRay r;
    r.own = ours && keeps && back;
    float3 l;
    r.kept = (r.own || (!ours && (keeps || (day && !inside && can)))) && rc_day_kept(f, by.place, by.bin, rc_day_tag(f, room, by.tag), l);
    r.light = r.kept ? (l * scale) : (r.own ? (RC_DAY_UNSEEN * f.sky * scale).xxx : title);
    float by_day = rc_unlearnt_share(f.sky);
    if (r.own && (by_day < 1.0f))
    {
        r.light = lerp(title, r.light, by_day);
    }
    return r;
}

// r95, switch bit 12, part B: whether the ray `ray` of a probe at o along the unit d is one from the back of a thin surface
// (`flag`, the title's: such a probe casts its rays from RC_THIN_RAY on about the negated normal) standing in an opening of
// the camera's room, and the daylight behind it (stored units): its opening's bin, else RC_DAY_UNSEEN of the outside's. Of the
// camera's room's pixels and those of no room, only where the room's window lights bring the day in (f.thin: no day ray is
// left to bring it there). What the march met past the plane by more than NORT_THIN_NEAR, or the sky, stands; what it met
// nearer is the blind itself.
bool rc_thin_ray(RcFrame f, uint room, bool flag, uint ray, float3 o, float3 d, GiHit h, bool sky, float scale, out float3 light)
{
    light = float3(0.0f, 0.0f, 0.0f);
    bool asks = f.thin && flag && (ray >= RC_THIN_RAY) && !sky && !(scale == 0.0f) && (f.sky > 0.0f)
        && ((room == f.own) || (room == 0u) || (room >= 8190u));
    if (!asks)
    {
        return false;
    }
    NortOpening by = nort_opening_at(f.own, o, d);
    if (!by.inside || (h.hit && ((h.t - by.t) * dot(by.n, d) * rsqrt(max(dot(by.n, by.n), 1.0e-12f)) > NORT_THIN_NEAR)))
    {
        return false;
    }
    float3 l;
    bool kept = rc_day_kept(f, by.place, by.bin, rc_day_tag(f, f.own, by.tag), l);
    light = (kept ? l : (RC_DAY_UNSEEN * f.sky).xxx) * scale;
    return true;
}

// One of the pass's first 32 groups (rc_take): the last frame's bank of the 16 bins of place `group` into their kept
// light, as a cell's: a step of RC_STEP, more in the first frames. put_with: the store scale that bank was filled with.
// All of the place's bins begin again where its opening is another (its tag), it has none, or the camera cut far (or
// the outside's light is not known): no light of another place or opening carries over. r95: or where its light is another
// source's (rc_day_tag: the title's lookup, the picture), so that one bin holds one source.
void rc_day_take(RcFrame f, uint group, uint lane, float put_with)
{
    uint old = (f.n & 1u) ^ 1u;
    // The opening in the place now: lane k reads the list's k-th.
    uint count = min(nort_openings.Load(0), NORT_OPENINGS);
    bool here = false;
    uint tag = 0u;
    if (lane < count)
    {
        uint at = 16u + 48u * lane;
        here = min(nort_openings.Load(at + 44u), NORT_OPENINGS - 1u) == group;
        tag = rc_day_tag(f, nort_openings.Load(at + 12u), nort_openings.Load(at + 28u));
    }
    bool has = WaveActiveAnyTrue(here);
    uint from = WaveActiveMin(here ? lane : 31u);
    uint now = has ? WaveReadLaneAt(tag, from) : 0u;
    if (lane < RC_DAY_BINS)
    {
        uint at = RC_DAY_AT + RC_DAY_BYTES * (RC_DAY_BINS * group + lane);
        uint3 k = gi_counts.Load3(at);      // (the fourth word is the dome's: rc_dome_at)
        uint bank = at + 16u + 32u * old;
        uint4 a = gi_counts.Load4(bank);
        uint4 b = gi_counts.Load4(bank + 16u);
        uint rays = b.z;
        if (!has || f.cut || (k.z != now))
        {
            uint3 none = uint3(0u, 0u, now);
            if (any(k != none))
            {
                gi_counts.Store3(at, none);
            }
        }
        else if ((rays != 0u) && (put_with > 0.0f) && (f.sky > 0.0f))
        {
            uint frames = k.y >> 16u;
            float3 kept = float3(f16tof32(k.x), f16tof32(k.x >> 16u), f16tof32(k.y));
            float3 sum = float3(float(uint64_t(a.x) | (uint64_t(a.y) << 32u)), float(uint64_t(a.z) | (uint64_t(a.w) << 32u)),
                float(uint64_t(b.x) | (uint64_t(b.y) << 32u)));
            float3 mean = sum / (RC_DAY_FIX * float(rays) * put_with * f.sky);
            kept = clamp(kept + (mean - kept) * max(RC_STEP, 1.0f / float(frames + 1u)), 0.0f, 65000.0f);
            frames = min(frames + 1u, 255u);
            gi_counts.Store2(at, uint2(f32tof16(kept.x) | (f32tof16(kept.y) << 16u), f32tof16(kept.z) | (frames << 16u)));
        }
        if (any(a != 0u) || any(b != 0u))
        {
            gi_counts.Store4(bank, uint4(0u, 0u, 0u, 0u));
            gi_counts.Store4(bank + 16u, uint4(0u, 0u, 0u, 0u));
        }
    }
}

// One of the pass's first 32 groups: the last frame's light into the cells of the rooms it owns, those rooms' light, and
// the day rays' bins of place `group` (rc_day_take).
// scale: the store scale now; view: the camera, for the cells it sees through. Every lane of the group's one wave takes
// part; the branch around the call is the group's.
void rc_take(RcFrame f, GiCtx view, uint group, uint lane, float scale, bool inside, uint camera)
{
    uint old = (f.n & 1u) ^ 1u;
    uint4 slot = uint4(0u, 0u, 0u, 0u);
    float put_with = 0.0f;
    uint used = 0u;
    if (WaveIsFirstLane())
    {
        slot = gi_counts.Load4(RC_ROOM_AT + 16u * group);
        put_with = asfloat(gi_counts.Load(RC_HEAD_AT + 4u * old));
        used = gi_counts.Load(RC_USED_AT + 4u * ((f.n + 3u) & 3u));
    }
    slot = WaveReadLaneFirst(slot);
    put_with = WaveReadLaneFirst(put_with);
    bool full = WaveReadLaneFirst(used) > RC_CELLS / 4u * 3u;
    uint room = slot.x & 8191u;
    float by_day = rc_day_share(f.sky);
    float unlearnt = f.daycells ? rc_unlearnt_share(f.sky) : 0.0f;
    float4 roots = float4(0.0f, 0.0f, 0.0f, 0.0f);
    uint4 n = uint4(0u, 0u, 0u, 0u);     // seen through; in use; freed; of the slot's room seen now
    uint2 again = uint2(0u, 0u);
    uint other = 0u;                     // a room of this group's seen now that is not the slot's
    [loop]
    for (uint i = 0u; i < RC_CELLS / 32u; i++)
    {
        uint cell = lane + 32u * i;
        uint at = RC_AT + RC_BYTES * cell;
        uint4 c = gi_counts.Load4(at);
        // A place given back before one never used is as one never used: else, after hours, each look for a cell that is
        // not there reads all RC_TRIES places. A cell made in the next place between the two looks is a `twin` (below).
        if ((c.x == 1u) && ((i & 31u) == group) && (gi_counts.Load(RC_AT + RC_BYTES * ((cell + 1u) & (RC_CELLS - 1u))) == 0u))
        {
            uint was;
            gi_counts.InterlockedCompareExchange(at, 1u, 0u, was);
        }
        if (((c.x >> 31u) == 0u) || ((rc_room(c.x) & 31u) != group))
        {
            continue;
        }
        uint4 w = gi_counts.Load4(at + 16u);
        uint4 s = gi_counts.Load4(at + 32u + 16u * old);
        // r94: the marks apart from the word's counts; both stores of the word below put them back. r97: the inside's beside
        // the day's; f.mark is the one that counts.
        uint marks = w.y & (RC_LIT_BY_DAY | RC_LIT_INSIDE);
        w.y &= ~(RC_LIT_BY_DAY | RC_LIT_INSIDE);
        float3 day;
        float3 lamp;
        rc_parts(c.yzw, day, lamp);
        uint steps = w.x & 15u;
        uint away = (f.n - (w.x >> 10u)) & 0x3fffffu;
        bool mine = rc_room(c.x) == room;
        if ((s.w != 0u) && (put_with > 0.0f) && (f.sky > 0.0f))
        {
            float3 kept = day * f.sky + lamp;
            float3 now = float3(s.xyz) / (RC_FIX * float(s.w) * put_with);
            // r94: a cell's first light by day marks it, whatever the switch; with bit 7 it takes that light whole, as a new
            // cell does (a step of RC_STEP would leave it known and nine tenths a night's). Not while the frame holds: the
            // outside jumped (a time skip) and the bank still has the light of the frame before, a night's. r97: with bit 7 and
            // the camera inside the first light once settled does so (RC_LIT_INSIDE), not a load's hot first seconds'.
            uint due = (!f.hold && (f.sky >= RC_DAY_SEEN)) ? (RC_LIT_BY_DAY | ((inside && f.settled && f.daycells) ? RC_LIT_INSIDE : 0u)) : 0u;
            bool first = f.daycells && ((marks & f.mark) == 0u) && ((due & f.mark) != 0u);
            marks |= due;
            float3 e = (now - kept) * (first ? 1.0f : max(RC_STEP, 1.0f / float(steps + 1u)));
            // By day, light no more than lamps give is put down to them: else a room lit by lamps alone, learnt at noon, is
            // black at night. At most half of RC_NIGHT of a noon's light stays that way.
            float l = gi_luma(now);
            float to_day = by_day * l * l / (l * l + RC_NIGHT * RC_NIGHT);
            // What one part cannot give up, the other does.
            float3 d = day + e * (to_day / f.sky);
            float3 m = lamp + e * (1.0f - to_day);
            day = max(d + min(m, 0.0f) / f.sky, 0.0f);
            lamp = max(m + min(d, 0.0f) * f.sky, 0.0f);
            uint sides = (((f.n + cell) % RC_FORGET) != 0u) ? ((w.x >> 4u) & 63u) : 0u;
            sides |= (old == 0u) ? w.z : w.w;
            w.y &= 0xffffffu;
            // A cell back in view: is its light what it gave while it was away?
            if ((steps != 0u) && (away >= RC_AWAY))
            {
                w.y = f32tof16(gi_luma(kept)) | (1u << 16u);
            }
            else if ((w.y >> 16u) != 0u)
            {
                w.y += 1u << 16u;
                if ((w.y >> 16u) > RC_SETTLED)
                {
                    float a = f16tof32(w.y);
                    float b = gi_luma(day * f.sky + lamp);
                    again += uint2(1u, (max(a, b) <= 1.25f * min(a, b)) ? 1u : 0u);
                    w.y = 0u;
                }
            }
            steps = first ? 1u : min(steps + 1u, 15u);
            gi_counts.Store4(at + 4u, uint4(f32tof16(day.x) | (f32tof16(day.y) << 16u), f32tof16(day.z) | (f32tof16(lamp.x) << 16u),
                f32tof16(lamp.y) | (f32tof16(lamp.z) << 16u), steps | (sides << 4u) | (f.n << 10u)));
            gi_counts.Store(at + 20u, w.y | marks);
            gi_counts.Store(at + 24u + 4u * old, 0u);
            gi_counts.Store4(at + 32u + 16u * old, uint4(0u, 0u, 0u, 0u));
            n.w += mine ? 1u : 0u;
            other = mine ? other : rc_room(c.x);
        }
        else
        {
            bool ours = rc_ours(inside, camera, rc_room(c.x));
            bool gone = (steps != 0u) && (away > (ours ? (full ? RC_KEEP_OWN : 0xffffffu) : (full ? RC_KEEP_FULL : RC_KEEP)));
            bool empty = false;
            if (ours && (steps != 0u) && !f.hold)       // held: no cell gets light, seen or not
            {
                uint seen = rc_through(view, f, c.x, cell) ? ((w.y >> 24u) + 1u) : 0u;
                empty = seen >= RC_THROUGH;
                if (seen != (w.y >> 24u))
                {
                    gi_counts.Store(at + 20u, (w.y & 0xffffffu) | (seen << 24u) | marks);
                }
            }
            // Two lanes may have made one cell twice (a place before it was given back between their looks): the later one
            // is never found again.
            bool twin = (((f.n + cell) & 127u) == 0u) && (rc_find(c.x) != at);
            if (gone || empty || twin)
            {
                [unroll]
                for (uint k = 1u; k < 4u; k++)
                {
                    gi_counts.Store4(at + 16u * k, uint4(0u, 0u, 0u, 0u));
                }
                gi_counts.Store4(at, uint4(1u, 0u, 0u, 0u));
                n.x += empty ? 1u : 0u;
                n.z += 1u;
                continue;
            }
        }
        n.y += 1u;
        if (mine && (steps != 0u))
        {
            // r94, bit 7: a cell without the frame's mark counts by the share it is known by (1 without the bit and at night).
            float known = ((marks & f.mark) != 0u) ? 1.0f : (1.0f - unlearnt);
            roots += float4(sqrt(day * f.sky + lamp), 1.0f) * known;
        }
    }
    float4 r = WaveActiveSum(roots);
    uint4 t = WaveActiveSum(n);
    uint2 g = WaveActiveSum(again);
    uint next = WaveActiveMax(other);
    if (WaveIsFirstLane())
    {
        uint cells = uint(r.w + 0.5f);      // (below half a cell: none, and no division by 0)
        float3 mean = float3(f16tof32(slot.y), f16tof32(slot.y >> 16u), f16tof32(slot.z));
        bool had = ((slot.x >> 13u) & 2047u) != 0u;
        if ((next != 0u) && (t.w == 0u))
        {
            // Another interior's room of the same low bits is the one seen: the slot is its from now on.
            room = next;
            cells = 0u;
            mean = float3(0.0f, 0.0f, 0.0f);
        }
        else if (cells != 0u)
        {
            float3 m = r.xyz / r.w;
            m *= m;
            // sky74: the outside's light changed since the slot's mean (its own half beside it) by more than 2 %: the
            // cells' mean at once (time of day, weather), as each cell's day part takes it; else a step (cells come and go).
            float was = f16tof32(slot.z >> 16u);
            bool changed = !(was > 0.0f) || !(f.sky > 0.0f) || (abs(log(f.sky / was)) > 0.02f);
            mean = (had && !changed) ? lerp(mean, m, RC_STEP) : m;
        }
        // The openings' clock is 24 bits. Group zero has its last dispatched tick, even across skipped binds.
        if ((group == 0u) && (slot.w > f.n))
            gi_counts.Store2(RC_ARRIVAL_AT, uint2(0u, 0u));
        // C3HUNT: this slot's own wave knows both counts. Remember the last observation in the eight ticks before
        // the first mark, so a skipped bind at the deadline cannot lose it. Never write during the fade.
        if (inside && (camera != 0u) && (group == (camera & 31u)) && (f.ready > f.n) && (f.ready - f.n <= 8u))
        {
            bool cold = (room == camera) && (t.w != 0u) && (cells == 0u) && !f.hold && (f.sky >= RC_DAY_ASKED);
            gi_counts.Store2(RC_ARRIVAL_AT, uint2(cold ? camera : 0u, f.ready));
        }
        gi_counts.Store4(RC_ROOM_AT + 16u * group, uint4(room | (min(cells, 2047u) << 13u) | (min(t.w, 255u) << 24u),
            f32tof16(mean.x) | (f32tof16(mean.y) << 16u), f32tof16(mean.z) | (f32tof16(f.sky) << 16u), f.n));
        uint64_t o;
        uint u;
        gi_counts.InterlockedAdd(RC_USED_AT + 4u * (f.n & 3u), t.y, u);
        gi_counts.InterlockedAdd64(RC_SUMS_AT + 8u * RC_FREED, uint64_t(t.z), o);
        gi_counts.InterlockedAdd64(RC_SUMS_AT + 8u * RC_EMPTY, uint64_t(t.x), o);
        gi_counts.InterlockedAdd64(RC_SUMS_AT + 8u * RC_AGAIN, uint64_t(g.x), o);
        gi_counts.InterlockedAdd64(RC_SUMS_AT + 8u * RC_AGAIN_SAME, uint64_t(g.y), o);
        if (group == 0u)
        {
            gi_counts.Store(RC_HOLD_AT, (f.hold ? 1u : 0u) | (f.cut ? 2u : 0u));
            rc_sky_step(f, scale);
            gi_counts.InterlockedAdd64(RC_SUMS_AT + 8u * RC_FRAMES, 1ull, o);
        }
    }
    rc_day_take(f, group, lane, put_with);
}

// The wave's pixels and fills, in one sum each. s: asked for, held, unlit, dropped; r: made, fills, from a cell, from the
// room's light; unlearnt: of the fills from a cell those whose cell gave less than half of its own light (switch bit 7);
// known, guessed: the light of rays that hit the screen and the cells' for the same rays (x1024).
void rc_count(uint4 s, uint4 r, uint unlearnt, uint64_t known, uint64_t guessed)
{
    uint4 a = WaveActiveSum(s);
    uint4 b = WaveActiveSum(r);
    uint u = WaveActiveSum(unlearnt);
    uint64_t c = WaveActiveSum(known);
    uint64_t d = WaveActiveSum(guessed);
    if (WaveIsFirstLane())
    {
        uint64_t o;
        [unroll]
        for (uint k = 0u; k < 4u; k++)
        {
            gi_counts.InterlockedAdd64(RC_SUMS_AT + 8u * (RC_SAMPLES + k), uint64_t(a[k]), o);
            gi_counts.InterlockedAdd64(RC_SUMS_AT + 8u * (RC_MADE + k), uint64_t(b[k]), o);
        }
        gi_counts.InterlockedAdd64(RC_UNLEARNT_AT, uint64_t(u), o);     // after fills_cell, its check's right side
        gi_counts.InterlockedAdd64(RC_SUMS_AT + 8u * RC_KNOWN, c, o);
        gi_counts.InterlockedAdd64(RC_SUMS_AT + 8u * RC_GUESSED, d, o);
    }
}

// room73: a room's pixel at o (camera-relative; view depth z, at uv over the picture) of `room`, the camera outside: the
// view depth at which the camera's ray to it came in through an opening of its room goes into this frame's bank of its
// facade tile, the farthest of the tile's (roommap.hlsli room_facade_get). rc_day_take empties the other bank. Atomics
// of the lane's own: no wave operation.
void rc_facade_put(RcFrame f, bool use, uint room, float3 o, float z, float2 uv)
{
    float l = length(o);
    if (!use || !f.valid || !(l > 0.0f) || !(z > 0.0f) || !(all(uv >= 0.0f) && all(uv < 1.0f)))
    {
        return;
    }
    NortOpening by = nort_opening_hit(room, o, -o / l);
    if (!(by.t > 0.0f) || !(by.t < l))
    {
        return;
    }
    uint was;
    gi_counts.InterlockedMax(room_facade_at(uv, f.n), asuint(z * (1.0f - by.t / l)), was);
}
#else
RcFrame rc_frame()
{
    RcFrame f;
    f.valid = false;
    f.hold = true;
    f.cut = true;
    f.n = 0u;
    f.at = float3(0.0f, 0.0f, 0.0f);
    f.sky = 0.0f;
    f.daycells = false;
    f.settled = true;
    f.ready = 0u;
    f.arrival = 0u;
    f.mark = RC_LIT_BY_DAY;
    f.flatfill = false;
    f.lampcap = false;
    f.own = 0u;
    f.thin = false;
    return f;
}
uint rc_camera() { return 0u; }
void nort_daygate_latch(uint cam) {}
bool nort_daygate(uint cam, out bool none) { none = false; return false; }
void rc_seenday(inout RcFrame f, bool on, bool inside, uint cam, bool gate, bool none, bool placed) {}
bool rc_ours(bool inside, uint camera, uint room) { return false; }
void rc_settle(inout RcFrame f, bool first, bool known, bool inside, uint cam) {}
float rc_window(uint room, float3 o, float3 n) { return 0.0f; }
static bool rc_capped = false;
float3 rc_day_seen(GiCtx c, float3 p) { return (-1.0f).xxx; }
float3 rc_own(GiCtx c, float2 uv, out uint test) { test = 0u; return float3(-1.0f, -1.0f, -1.0f); }
uint rc_put(RcFrame f, uint room, float3 w, float3 n, float3 stored) { return 0u; }
bool rc_along(RcFrame f, uint room, float3 w, float3 d, float most, out float3 light, out float known, out float recent) { light = float3(0.0f, 0.0f, 0.0f); known = 1.0f; recent = 0.0f; return false; }
float3 rc_fill_light(RcFrame f, uint room, float3 w, float3 d, float most, float3 view_mean, out bool cell, out bool typical, out bool unlearnt) { cell = false; typical = false; unlearnt = false; return view_mean; }
void rc_take(RcFrame f, GiCtx view, uint group, uint lane, float scale, bool inside, uint camera) {}
void rc_count(uint4 s, uint4 r, uint unlearnt, uint64_t known, uint64_t guessed) {}
struct RcDayRay { float3 light; bool kept; bool own; };
RcDayRay rc_day_ray(RcFrame f, GiCtx c, NortOpening by, uint room, float3 o, float3 d, bool inside, bool day, bool moved, bool back,
    bool off, uint seen, float scale, float3 title) { RcDayRay r; r.light = title; r.kept = false; r.own = false; return r; }
bool rc_thin_ray(RcFrame f, uint room, bool flag, uint ray, float3 o, float3 d, GiHit h, bool sky, float scale, out float3 light)
{ light = float3(0.0f, 0.0f, 0.0f); return false; }
void rc_facade_put(RcFrame f, bool use, uint room, float3 o, float z, float2 uv) {}
#endif

// room72 (docs/topics/ray-tracing-off.md "Indoors"): whether a room's pixel puts its light into its room's cells: one of
// the camera's interior (rc_ours), and with the camera outside one of any room seen through its windows, but not of an
// instance with a portal (a street door's face lies outside its room). `portal`: asked only with the camera outside.
bool rc_learns(bool inside, uint camera, uint room, bool portal)
{
    return rc_ours(inside, camera, room) || (!inside && !portal);
}

// room72: what a room's pixel's ray met on the screen at t (from o along d, camera-relative). `behind`: o lies behind
// the plane of that surface by more than the march's bias: no ray from o reaches that face. From outside a room's rays
// run behind the house's front, and the march took the front's sunlit face (c3nort70play, camera outside: hits 4 % of
// the rooms' bounce light, the fills from the mean they fed 32 %, day rays 64 %); b48d gives such a ray the room's light.
// `room`: the surface is a room's (gi_room_px), the only hits the view's mean of the room takes.
struct RcHit
{
    bool behind;
    bool room;
};

RcHit rc_hit(bool ask, GiCtx c, float3 o, float3 d, float t)
{
    RcHit h;
    h.behind = false;
    h.room = false;
#if defined(LARP_COUNTS) && defined(GI_ROOMS)
    float3 p = o + normalize(d) * t;
    float3 q = float3(dot(c.r0, p), dot(c.r1, p), dot(c.r2, p));
    if (!ask || !c.valid || !(q.z > GI_NEAR))
    {
        return h;
    }
    float2 uv = float2(q.x / q.z * 0.5f + 0.5f, 0.5f - 0.5f * (q.y / q.z));
    if (!(all(uv >= 0.0f) && all(uv < 1.0f)))
    {
        return h;
    }
    uint2 px = gi_pixel(c, uv);
    float zs = gi_linear(c, gi_depth_at(c, px));
    h.behind = dot(gi_normal(c, px), o - gi_position(c, px)) < -(GI_BIAS_BASE + GI_BIAS_SLOPE * zs);
    h.room = gi_room_px(px);
#endif
    return h;
}
#endif

#endif
