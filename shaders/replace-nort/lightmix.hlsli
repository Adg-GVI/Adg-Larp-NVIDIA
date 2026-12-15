// lightmix.hlsli: the ambient light LightMixOutputCS_Scene_Emitters 6a62009bc6a4146e takes at an emitter, without ray
// tracing (CGBJ C3NORT phone65-67; docs/topics/ray-tracing-off.md "Indoors", the phone's screen).
//   - 6a62 writes the emitters' brightness palette that the G-buffer draw of a screen (PS_DeferredTextured 909d7b7af414d9e0)
//     multiplies the emissive by (.w). An adaptive emitter (record flag 0x100) takes base x max(floor, most x t(L)), L the
//     luma of the ambient light at it and t the title's curve (t(0) = 0): the irradiance cache's light at it (its cells' band
//     0 x 0.886, times word 2 of the light constants, x 1/pi: the light of a white surface) or b957's SH of it evaluated
//     at the emitter's normal (irradiance, times the same word 2). Indoors without rays the cache's cells hold about no
//     light, L is about 0 and a screen sits at the floor (the phone: 302x darker than with rays, cap62off/on).
//   - With the camera in a room, at any hour, each adaptive emitter's L becomes max(L, K x the lift), the lift the room's
//     luma: the room's light the room cells keep (roomcells.hlsli: rc_mean's, the camera's room's, once it has RC_FEW
//     cells; else the view's rooms' mean, gi.hlsli gi_room_get's), in the units of the title's probe light before the
//     store scale, which are those of the SH times word 2 (b48d's miss light is so made); K 1 for the cache's branch (a
//     radiance, as the room's), pi for the SH's (an irradiance: pi times the radiance about it).
//   - The room's light is the room's own at any hour, lamps included (phone67): the cells take the last frame's lit
//     picture at the room's pixels (b48d rc_own: t240, the title's lighting, lamps and sun), each as day x the outside's
//     light + lamp; the room's light is their mean (rc_take) at this frame's outside light, so by night the day part is
//     about gone and the lamps' stays (c3nort65play room 225: 3.0 at 12:00, 0.024-0.08 at 19:00 with lamps on).
//     phone65-66 multiplied it by the day's share (0 below 0.01): at 19:00 indoors with lamps the phone went back to the
//     title's dim value (the user, 2026-12-13). With rays the irradiance cache holds the lamps' light at night too.
//   - The lift is kept (LM_KEPT_AT, phone66: c3nort65play's phone flickered black, lm_floor_after / lm_floor_before 0.034
//     to 0.004 by day in room 225, frames whose own conditions failed). A frame whose conditions fail takes the kept lift
//     while the camera is not known outdoors (an unknown room, no room light): LM_KEEP frames, then it fades over LM_FADE;
//     known outdoors it fades over LM_FADE at once. A camera's jump (bit 1 of RC_HOLD_AT) does not change the light a
//     held phone needs: the lift does not read it.
//   - Never below the title's L; nothing kept at the start, or without LARP_COUNTS (larp binds no counters' buffer then):
//     the title's L, bit for bit.
//   - A screen is backlit (phone71; the user: the phone at 00:00 by lamps dimmer than at 12:00, "it has its own
//     backlight"): the picture shows weight x the exposure 2^EV (the title's 1 x 1 exposure texture at table 0 +3136:
//     x = 2^y, y the EV; cap62off 0.01658 = 2^-5.914), so a weight that follows the room's light dims the screen
//     wherever the exposure stops following it (c3nort70play: room 513 88.5 at 12:00 EV -7.34, 0.012 at 00:00 EV -0.66).
//     An adaptive emitter within LM_NEAR of the camera (what Jason holds, anywhere: the record's place plus table 1 +256
//     +192 is camera-relative, the space 6a62 asks the irradiance cache in), or any while the camera is in a room (TVs;
//     through gaps the kept lift's share), takes at least shown / e, shown noon's indoor weight (the title's curve at
//     K x LM_NOON_L, K of the emitter's branch as the lift's, this frame's constants) x noon's exposure LM_NOON_E; at
//     most the title's most (c.w). So the picture
//     shows it at noon's level at any hour (nort_lm_backlit). Never below the title's.
// Include after the translation's bindings. nort_lm_frame once at the start of main (whole waves; `first`: the
// dispatch's first group, whose first lane keeps the lift), nort_lm_count at its end.

#ifndef C3NORT_LIGHTMIX_HLSLI
#define C3NORT_LIGHTMIX_HLSLI

#include "roommap.hlsli"
#include "roomcells.hlsli"

#define LM_ROOM_AT 0x1e0u       // gi.hlsli GI_ROOM_AT: the view's rooms' mean light, three floats (decoded)
#define LM_PI 3.14159265f       // K of the SH's branch
#define LM_KEPT_AT 0x11b8u      // in the rooms' cells' head (roomcells.hlsli), written by this file alone: the kept lift
                                //   (a float, 0 for none) and its word: the frame (bits 0-15), frames since the frame's
                                //   own lift (16-23) and frames faded (24-31), each at most 255
#define LM_CLOCK_AT (RC_ROOM_AT + 12u) // the frame: group 0's room slot's last word, b48d's bind (openings.rs `step`),
                                //   about one a frame, written each frame b48d takes cells
#define LM_KEEP 120u            // frames the kept lift stands in at full for frames without their own (about 2 s)
#define LM_FADE 60u             // frames over which it then fades, or at once outdoors (about 1 s)
#define LM_NEAR 3.0f            // metres from the camera within which an adaptive emitter is what Jason holds (phone71;
                                //   picture 22: the phone held fills most of the view's height, well within 1 m; any
                                //   other screen so near is backlit too)
#define LM_NOON_L 88.0f         // noon's indoor room luma (the lift; K x it per branch): c3nort70play room 513 at 12:00
#define LM_NOON_E 0.0061936f   //   (room_light 88.5) at EV -7.335 (2^EV), where the user's phone was right (picture 23)

// The frame: whether it raises, the lift (the room's luma, the kept one's share where the frame has none of its own),
// whether that is the frame's own, the frames the kept lift has faded, and the share of the backlit rule for screens
// away from the camera (1 in a room, the kept lift's share through gaps and outdoors, else 0).
static bool nort_lm_on = false;
static float nort_lm_room = 0.0f;
static bool nort_lm_own = false;
static uint nort_lm_faded = 0u;
static float nort_lm_screens = 0.0f;
// What a lane saw, for the counters.
static uint nort_lm_emitters = 0u;
static uint nort_lm_adaptive = 0u;
static uint nort_lm_near = 0u;
static uint nort_lm_raised = 0u;
static uint nort_lm_floor_before = 0u;
static uint nort_lm_floor_after = 0u;
static uint nort_lm_held = 0u;
static uint nort_lm_lit = 0u;
// Whether the emitter nort_lm_seen last saw was at the floor by the title's L: nort_lm_backlit counts it at the floor
// after only so (the title's weight and the port may part by an ulp at the floor's edge; after <= before each emitter).
static bool nort_lm_low = false;

float nort_lm_luma(float3 c)
{
    return dot(c, float3(0.2125f, 0.7154f, 0.0721f));
}

// The kept lift's word at frame `now` (LM_KEPT_AT + 4): from the stored one, whether the frame has a lift of its own,
// and whether the camera is known outdoors (`away`). The same in every wave of a frame whether it read
// the word before the keeper stored it or after (a second dispatch of the frame, or a later wave: no frame passed).
uint nort_lm_step(uint word, uint now, bool own, bool away)
{
    if (own)
    {
        return now & 0xffffu;
    }
    uint frames = min((now - word) & 0xffffu, 255u);
    uint gap = min(((word >> 16u) & 255u) + frames, 255u);
    uint more = away ? frames : ((gap > LM_KEEP) ? min(frames, gap - LM_KEEP) : 0u);
    return (now & 0xffffu) | (gap << 16u) | (min((word >> 24u) + more, 255u) << 24u);
}

// An adaptive emitter's ambient luma: the title's L, or K x the lift where that is more (K 1 for the cache's branch, pi
// for the SH's). Never less than L; L itself (NaN included) where the frame does not raise.
float nort_lm_ambient(float l, bool cache)
{
    float room = (cache ? 1.0f : LM_PI) * nort_lm_room;
    return (nort_lm_on && (room > l)) ? room : l;
}

// The title's weight factor of an ambient luma l (6a62's code after the luma, ported): max(c.z, c.w x t), t of l over
// the exposure e against c.x, both times inv (1 / the second row's x), c.y the curve's bend. For the counters alone.
float nort_lm_weight(float l, float e, float inv, float4 c)
{
    float lp = (l == 0.0f) ? 0.0f : (l / mad(0.99999994f * l, e, 1.0f));
    float a = saturate(c.x * inv);
    float b = saturate(lp * inv);
    float t;
    if (b < a)
    {
        t = (b * a) / mad(c.y, a - b, b);
    }
    else
    {
        float g = c.y * (a - b);
        t = mad((b - 1.0f) * (1.0f - a), 1.0f / ((1.00000095f - b) - g), 1.0f);
    }
    return max(c.z, c.w * saturate(t));
}

#ifdef LARP_COUNTS
// Once at the start of main, by every lane: the camera's room and whether it is in an interior (roommap.hlsli), the
// frame (LM_CLOCK_AT), the camera's room's slot (RC_ROOM_AT), the view's rooms' mean and the kept lift: one load a wave.
// first: the dispatch's first group; its first lane keeps the lift for the next frames.
void nort_lm_frame(bool first)
{
    bool known;
    bool inside = camera_in_room(known);
    uint2 a = uint2(0u, 0u);
    uint4 s = uint4(0u, 0u, 0u, 0u);
    uint3 v = uint3(0u, 0u, 0u);
    uint2 k = uint2(0u, 0u);
    if (WaveIsFirstLane())
    {
        a = uint2(gi_counts.Load(LM_CLOCK_AT), gi_counts.Load(GI_CAMERA_ROOM_AT));
        s = gi_counts.Load4(RC_ROOM_AT + 16u * (a.y & 31u));
        v = gi_counts.Load3(LM_ROOM_AT);
        k = gi_counts.Load2(LM_KEPT_AT);
    }
    a = WaveReadLaneFirst(a);
    s = WaveReadLaneFirst(s);
    v = WaveReadLaneFirst(v);
    k = WaveReadLaneFirst(k);
    // The camera's room (bits 0-12 of a stored word; 0, 8190 and 8191: none, a doorway's or the outside's mark) and
    // its light once it has RC_FEW cells (roomcells.hlsli rc_mean), else the view's rooms' mean (gi.hlsli gi_room_get).
    // At any hour: by night the lamps' light (phone67).
    uint room = a.y & 8191u;
    bool mine = ((a.y >> 31u) != 0u) && (room != 0u) && (room < 8190u) && ((s.x & 8191u) == room)
        && (((s.x >> 13u) & 2047u) >= RC_FEW);
    float3 light = mine ? float3(f16tof32(s.y), f16tof32(s.y >> 16u), f16tof32(s.z)) : asfloat(v);
    float luma = nort_lm_luma(light);
    bool lit = all(light >= 0.0f) && (luma > 0.0f) && (luma < 1.0e6f);
    nort_lm_own = inside && lit;
    // Known outdoors: the kept lift fades at once.
    bool away = known && !inside;
    float kept = asfloat(k.x);
    kept = nort_lm_own ? luma : (((kept > 0.0f) && (kept < 1.0e6f)) ? kept : 0.0f);
    uint word = nort_lm_step(k.y, a.x, nort_lm_own, away);
    nort_lm_faded = word >> 24u;
    kept = (nort_lm_faded >= LM_FADE) ? 0.0f : kept;
    float share = 1.0f - float(nort_lm_faded) / float(LM_FADE);
    nort_lm_room = kept * share;
    nort_lm_on = nort_lm_room > 0.0f;
    // Screens away from the camera are backlit in a room, lit or not (phone71), and by the kept lift's share where the
    // frame does not know it is in one.
    nort_lm_screens = inside ? 1.0f : (nort_lm_on ? share : 0.0f);
    if (first && WaveIsFirstLane() && ((word != k.y) || (asuint(kept) != k.x)))
    {
        gi_counts.Store2(LM_KEPT_AT, uint2(asuint(kept), word));
    }
}

void nort_lm_emitter()
{
    nort_lm_emitters += 1u;
}

// An adaptive emitter at its luma: the title's l, ours (nort_lm_ambient's), and what the title's curve takes after it
// (e the exposure, inv, c: nort_lm_weight).
void nort_lm_seen(float l, float ours, bool cache, float e, float inv, float4 c)
{
    nort_lm_adaptive += 1u;
    bool raised = ours > l;
    nort_lm_raised += raised ? 1u : 0u;
    nort_lm_low = !(nort_lm_weight(l, e, inv, c) > c.z);
    nort_lm_floor_before += nort_lm_low ? 1u : 0u;
    // Raised by the kept lift (the frame has none of its own), at full or fading.
    nort_lm_held += (raised && !nort_lm_own) ? 1u : 0u;
}

// phone71: an adaptive emitter's weight w (the title's max(c.z, c.w x t), after our L), the frame's exposure e (2^EV),
// inv and c as nort_lm_weight's, p its place relative to the camera, cache its branch (K of the lift: 1 the cache's, pi
// the SH's): at least the backlit screen's, shown / e, where it is backlit (near the camera, or the screens' share).
// Never below w; w itself (NaN included) elsewhere. Counts the near ones, those it raises (by more than 0.1 %), and of
// those at the floor by the title's L (nort_lm_seen's) those still there.
float nort_lm_backlit(float w, float e, float inv, float4 c, float3 p, bool cache)
{
    bool near = dot(p, p) < (LM_NEAR * LM_NEAR);
    float share = near ? 1.0f : nort_lm_screens;
    // Noon's indoor weight on the emitter's branch (the lift's K x noon's room luma) times noon's exposure: what the
    // picture showed of the screen at noon, per unit of emissive.
    float shown = nort_lm_weight((cache ? 1.0f : LM_PI) * LM_NOON_L, LM_NOON_E, inv, c) * LM_NOON_E;
    bool ok = (e > 0.0f) && (e < 1.0e30f) && (share > 0.0f) && (shown > 0.0f) && (c.w > 0.0f);
    float want = ok ? (min(c.w, shown / e) * share) : 0.0f;
    bool up = want > w;
    float r = up ? want : w;
    nort_lm_near += near ? 1u : 0u;
    nort_lm_lit += (want > (1.001f * w)) ? 1u : 0u;
    nort_lm_floor_after += (nort_lm_low && !(r > c.z)) ? 1u : 0u;
    return r;
}

// Once at the end of main, by every lane: eight 64-bit sums at u252 0x1040..0x107f (the `.inputs` file's counts line:
// emitters, adaptive, near the camera, raised, at the floor before, after, raised by the kept lift, raised by the
// backlit rule), the right side of each check before its left (emitters, adaptive, then those of them, the floor
// before then after, the raised before the kept's).
void nort_lm_count()
{
    uint4 p = WaveActiveSum(uint4(nort_lm_emitters, nort_lm_adaptive, nort_lm_near, nort_lm_raised));
    uint4 q = WaveActiveSum(uint4(nort_lm_floor_before, nort_lm_floor_after, nort_lm_held, nort_lm_lit));
    if (WaveIsFirstLane() && (p.x > 0u))
    {
        uint64_t o;
        gi_counts.InterlockedAdd64(0x1040u, uint64_t(p.x), o);
        gi_counts.InterlockedAdd64(0x1048u, uint64_t(p.y), o);
        gi_counts.InterlockedAdd64(0x1050u, uint64_t(p.z), o);
        gi_counts.InterlockedAdd64(0x1058u, uint64_t(p.w), o);
        gi_counts.InterlockedAdd64(0x1060u, uint64_t(q.x), o);
        gi_counts.InterlockedAdd64(0x1068u, uint64_t(q.y), o);
        gi_counts.InterlockedAdd64(0x1070u, uint64_t(q.z), o);
        gi_counts.InterlockedAdd64(0x1078u, uint64_t(q.w), o);
    }
}
#else
void nort_lm_frame(bool first) {}
void nort_lm_emitter() {}
void nort_lm_seen(float l, float ours, bool cache, float e, float inv, float4 c) {}
float nort_lm_backlit(float w, float e, float inv, float4 c, float3 p, bool cache) { return w; }
void nort_lm_count() {}
#endif

#endif
