// 34fb51b8a0312e82, compute: CS_ScreenProbes_TemporalResolve (_ReflectiveCaustics), without ray tracing (C3NORT,
// docs/topics/ray-tracing-off.md "The last frame's light").
//
// The title's temporal resolve of the screen probes' bounce light: per pixel the light the probes gathered this frame
// (table 5 +0x1e0, decoded by word 0 of the raw view at table 4 +0x2e0) is blended into the pixel's history (table 5
// +0x120, gathered at the place the motion vectors give, decoded by the word at table 4 +0x4c0) with weight 1/N, N the
// frames of history (one more than table 5 +0x80 holds, capped by words 0x84/0x88 of table 5's constants at +0x380),
// and stored for the next frame (table 5 +0x2e0 as RGB9E5, or +0x2c0 as four floats) times word 1 of table 4 +0x2e0.
// Where the history lies on the screen the title blends each channel above 1 in square roots and squares the result
// above 1. A mean of square roots, squared, lies below the mean: noisy light settles darker than it starts, by about
// 1 + var(sqrt n) / mean(sqrt n)^2, while the first frame of a pixel (N 1) takes the new light as it is. At noon in a
// room the bounce light is above 1 and the rare day rays make it noisy (c3nort47off: 5.7 % of a room's rays, the day
// rays, carried about 92 % of its light), so a surface just uncovered would start bright and darken over its frames of
// history: a candidate for the trail behind Jason (inferred, not shown by a run). Against it: young surfaces (gi.hlsli
// gi_guide, history 1-2 frames) were darker than settled ones beside them (0.41-0.82, c3nort50off), and a model of the
// run's rays gives neither the trail's height nor its flat first frames nor its grain.
//
// The one change (C3NORT ghost51): with the flag on, the camera in a room and the pixel's tile of the room map a
// room's (roommap.hlsli; refl77: by the pixel's own depth where the room's is kept, nort_room_at; "the pixel's tile"
// below means the same), history and new light are blended in linear light: the two square roots and the square of
// each channel are taken out, nothing else; outdoors and on tiles of no room the title's blend stays. The flag is the
// view at t245 space1 (the `.inputs` line beside this file: the last frame's view depth of the title's screen trace of
// the probe rays, cb6adcc6da2613ff table 5 +0xa0, which b48d48f8304e5bd3 reads too): its size not 0 = linear, 0 (the
// null view) = the title's blend. With LARP_REPLACE_INPUTS unset the inputs are on, so the change is on in every play
// with ray tracing off. LARP_REPLACE_INPUTS=alternate:<s> with LARP_REPLACE_INPUTS_ONLY=34fb51b8a0312e82 has it on
// in even windows and off in odd ones for this program only (every other consumer keeps its inputs all run); a
// LARP_REPLACE_INPUTS_REGISTERS list must then name t245 or be unset. Before cb6a's first dispatch the flag is off.
// With NORT_RESOLVE_TITLE defined the file is the translation alone (no flag, no counters); the build never compiles
// it so.
//
// The second change (C3NORT ghost57, ghost58: the shadow images behind Jason): with the same flag, the camera in a
// room and the pixel's tile a room's, a pixel whose history is NORT_SEED_YOUNG frames or fewer and below its class's
// most, growing or reset (not one its trust holds young for good), takes as its new light (prior * mean + new) /
// (prior + 1): mean the history of the places beside it (16-128 pixels to the sides, below, above, where none is of use
// 256, then 512; the last frame's depth at t245 within a tenth of the pixel's, the title's class of the pixel's own,
// NORT_SEED_LEAST frames of history or more), each weighted by its frames;
// prior the day's share of the outside's light the room cells keep times (most / N - 1), N the pixel's frames and most
// its class's (NORT_SEED_MOST at most): by full day its own new light then counts 1 / most in what is stored, as a
// settled pixel's does, and the rest of the frame's 1 / N comes from the mean (none below a day's share of
// NORT_SEED_LEAST_DAY: the evening's end and the night stay as they were): `nort_seed`. Where none is beside it the new
// light stays. Only a camera's far jump (bit 1 of b48d's hold word: over openings.rs FAR, 4 m) stops it, not a quick
// turn about him (a cut by openings.rs JUMP) nor a jump of the outside's light, which hold the cells alone. Why
// (c3nort57play, the user's F7 captures 4188/4735 OFF and 5075 ON): the copies of his outline lie
// on this pass's own frames contours, in its output first; each strip he uncovers keeps the new light of its first
// frames above a settled pixel's weight, and by day that light swings from frame to frame over regions of 16-200 pixels
// (contour steps at k = 1 0.09-0.15). ghost57's fixed prior of 3 left the first frames' own light at 1 / (4N) (a model
// at c3nort58play's 0.17-0.30 off the mean: k = 1-2 steps 0.04-0.05 against a floor of 0.01), and the cells' holds after
// a jump of the outside's light left 13-27 % of young pixels unseeded by day in c3nort58play2, with the title's steps.
// It replaces ghost53's `nort_cap`. ghost59 (c3nort59play, picture 11: copies again when the camera turns quickly): the
// cuts rose 1 -> 22 in an indoor play with no scene cut (quick turns over openings.rs JUMP), seeded / young was
// 0.87-0.97 in windows with new cuts and 0.95-1.00 without, and a pixel uncovered far inside his last outline has no
// place of its wall within 128 pixels. A place of another class than the pixel's (the title's history test; in the
// captures 1 Jason, 0 walls, 3 furniture) gave 7-19 % of a wall's seed. turn71 (the user, c3nort70play: after a fast
// turn of the mouse blotchy lighter patches of a few hundred pixels on the room's walls, an even darker wall once
// settled): the rings of 256 and 512 are only for a pixel the last frame hid behind something nearer (its history's
// place on the last screen, its last depth there under 0.9 of its own: him, a chair), as ghost59 meant them. A pixel the
// camera turned into view (that place off the last screen: the title's own test, _821 and _823) or whose history the
// title refused as the camera moved has no wall of its own 256-512 pixels off: there ghost59 took another surface's light
// at the same depth (the window's side, a sunlit floor), 14/15 of its first frame by day, and held it like a settled
// pixel's (1/15 a frame): the patches (inferred). It takes its new light as it came (settle73: this frame's mean), the
// title's first frame. Counters: the young pixels, those seeded and the share their new light lay off the mean
// (|n - m| / (n + m), x1024) (06bb's `more` line at 0xdd0).
//
// The fourth change (C3NORT settle73, the user after c3nort72play: after a fast turn the light on walls and floors
// is wrong and settles over a moment; "render correctly instantly"): a pixel the title gives no history (its place off
// the last screen, the strip a turn shows, or no history kept: it stores the new light as it came, one frame) and a young
// one as above take as their new light this frame's mean of their own and that of the places 16-128 pixels off in eight
// ways on their surface (this frame's depth within a tenth, normal within about 25 degrees, the material bits of table 4
// +0x740 alike; NORT_NOW_LEAST of them at least), at any hour (`nort_now`): the probes' single frame swings over 16-200
// pixels by day (seed_off 0.15-0.23 of the mean, c3nort72play), which the strip a turn shows kept for its first frames.
// A young pixel's seed (the places' history, nort_seed) is held within NORT_NOW_BAND of that mean's luma: a mean of
// another surface or of older light no longer stands in for 14/15 of its first frame.
//
// The switch (C3NORT fx78, bit 2 `seed34fb` of flags.hlsli; docs/topics/ray-tracing-off.md "The fixes' switch"): a pin
// switch, not a fix. With the bit on, every pixel the third and fourth changes would take (no history, or young, with the
// flag, the camera in a room and the pixel's tile a room's) takes neither `nort_now` nor `nort_seed`: it keeps the
// title's own new light and the title's 1/N weight (the linear blend of the first change stays). With the bit clear the
// code is as before (its DXIL without LARP_COUNTS is the same, byte for byte).
//
// The trail's fix (C3NORT trail79, bit 6 `trail34fb`; docs/topics/ray-tracing-off.md "The fixes' switch"): the title
// refuses the history of a floor pixel Jason just uncovered (its tap held his class) and starts it at N 1 from this
// frame's light; the seed put its neighbours' history in its place, (k + 1) / 30 of its own light at k frames, half at
// 15, then fading at 1/15 a frame: the light the place around him had as he left, held about a second (c3nort79walk:
// the floor's tail behind him 2.5 % for 0.86 s, 0.44 % for 0.22 s with this pass frozen). With the bit a young pixel
// takes no seed: this frame's mean of its surface (nort_now) at the title's 1/N, no history but its own (remove before
// adding: the seed is ours, the title has none). Bit 2 takes precedence (nort_now out as well). Counted:
// trail_unseeded (0xdd8), the young pixels by day the bit kept from the seed, 0 with it clear.
//
// Counters (LARP_COUNTS, the `.inputs` file's counts and more lines; README "Counters" of shaders/replace): the pixels
// `nort_now` was asked for (no history or young, as above) at u252 0x478 (`resolve_unsettled`), and at 0x638 those it
// answered from this frame's places (`resolve_now`); with 0xde0's young pixels: those of no history = unsettled - young.
// They replace turn71's far seeds refused and their share (c3nort72play: share / refused 0.48-0.66 by window).
// fx78 `seed_skipped` (06bb's counts line, word 4 at 0x120): the pixels nort_now would have been asked for that the bit
// kept from it, no history or young, each once; 0 with the bit clear. With the bit on nort_now is asked for none, so
// resolve_unsettled and resolve_now grow by 0, resolve_seeded and resolve_seed_off by 0, resolve_young still counts the
// young pixels, and seed_skipped takes resolve_unsettled's place: no history = seed_skipped - young (with the bit clear
// unsettled - young as above; the old "unsettled - young" would go negative in on windows, and the topic's check
// "young <= unsettled" holds only with the bit clear: with it on, young <= seed_skipped; now <= unsettled holds in both).
// In every counts line, whichever windows it spans: no history = unsettled + seed_skipped - young.
//
// A run must show: `shader replaced hash="34fb51b8a0312e82" ... without_ray_tracing=true inputs=t245=...`, a
// `replacement input: 34fb51b8a0312e82 t245 from cb6adcc6da2613ff...` line with a format and size, `null_switched_off`
// growing in odd windows only, and its counters' line.
//
// Made from the translation a run makes (the set's README "The translation a run makes"): its shader cache's entry
// (VSH1, DXIL 32,204 bytes, found by the program's PSV0; user data 4 the table at slot 0, 5 the table at slot 1; t252,
// t253; immediate samplers s0, s1; heap view 606783, null slot 999999) turned into HLSL (dxil-spirv, then SPIRV-Cross)
// with its bindings restored as the translation makes them (README "Bindings" of shaders/replace): heap views through
// ResourceDescriptorHeap typed as the translation's handles (raw buffers, Texture2D<float4>, RWTexture2D<float4>, none
// non-uniform), at the slots it reads from the table lists (t252 space1) with the raw views' shifts (t253 space1); user
// data b0 space0 (8 dwords) as the translation numbers it; the immediate samplers; [numthreads(8, 4, 1)] and no wave
// size, as its DXIL declares them. Every name that is a number is the decompile's; those with nort_ are ours.

static uint _142;

cbuffer _25_27 : register(b0, space0)
{
    float4 _27_m0[2] : packoffset(c0);
};

ByteAddressBuffer table_lists : register(t252, space1);
ByteAddressBuffer view_shifts : register(t253, space1);

// The views the code takes from the view heap by index, typed as the translation's handles.
ByteAddressBuffer heap_ByteAddressBuffer(uint i) { ByteAddressBuffer r = ResourceDescriptorHeap[i]; return r; }
Texture2D<float4> heap_Texture2D_float4(uint i) { Texture2D<float4> r = ResourceDescriptorHeap[i]; return r; }
RWTexture2D<float4> heap_RWTexture2D_float4(uint i) { RWTexture2D<float4> r = ResourceDescriptorHeap[i]; return r; }
SamplerState _30 : register(s0, space0);
SamplerState _31 : register(s1, space0);


#ifndef NORT_RESOLVE_TITLE
// The flag (the `.inputs` file's t245 line): a view there = blend in linear light.
Texture2D<float4> nort_flag : register(t245, space1);
#endif
static bool nort_linear = false;
// The camera in a room (roommap.hlsli camera_in_room; never without LARP_COUNTS, which the build defines for this file).
static bool nort_room = false;
// The day's share for the young pixels' seed (nort_seed), from the outside's light the room cells keep
// (roomcells.hlsli RC_HEAD_AT + 8, + 16: two turns); 0 on a camera's far jump (bit 1 of RC_HOLD_AT), until the light is
// known, and without LARP_COUNTS.
static float nort_day = 0.0f;

#include "roommap.hlsli"

#ifndef NORT_RESOLVE_TITLE
// C3NORT fx78: the run's switch (flags.hlsli, docs/topics/ray-tracing-off.md "The fixes' switch"), after roommap.hlsli
// (its gi_counts holds the word). This file's view at t245 above has been called nort_flag since ghost51 (the card tests
// pin that text) and the switch's function has the same name: the function is taken in as nort_switch_flag and asked
// through a macro with an argument, so `nort_flag(bit)` asks the switch and `nort_flag` alone is still the view.
#define nort_flag nort_switch_flag
#include "flags.hlsli"
#undef nort_flag
#define nort_flag(bit) nort_switch_flag(bit)
// fx78 seed_skipped's sum: word 4 of 06bb6e728c7c99bf's counts line (0x120, its hits' luma given up; gi.hlsli gi_count
// leaves it to this pass). The buffer has no free word: 0x1d0-0x1df are 559d's and 06bb's.
#define NORT_SEED_SKIPPED_AT 0x120u
#endif

// C3NORT refl77: whether the pixel at uv (linear depth z), the camera in a room (the callers' nort_room), is the
// room's: by its own depth against the room's farthest pixel of its facade tile where that is kept (roommap.hlsli
// room_by_depth), else by its tile of the room map. A tile of the map is b48d's last probe's surface there, so one
// showing the floor before the glass door and the deck behind it flipped as the probes moved, and with it the blend
// (linear or the title's roots), the seed and this frame's mean of a whole tile of 18 x 15 px (the user's flickering
// boxes by day, c3nort76play; docs/topics/ray-tracing-off.md "Indoors", the room map).
bool nort_room_at(float2 uv, float z)
{
    bool kept;
    bool room = room_by_depth(uv, z, kept);
    return kept ? room : roommap_get(uv);
}

#ifndef NORT_RESOLVE_TITLE
#define NORT_SEED_YOUNG 14u    // a pixel's frames of history at or below which its new light is seeded (ghost57),
#define NORT_SEED_LEAST 1u     //   by places beside it with this many frames of history or more, weighted by them (a
                               //   place uncovered and seeded a frame ago counts: in a turn the last frame's strip lies
                               //   between a new strip and any older place; ghost59),
#define NORT_SEED_DEPTH 0.1f   //   whose last depth lies within this share of the pixel's: their mean history counts
#define NORT_SEED_MOST 15u     //   day * (most / N - 1) times the new light, most its class's but at most this (the
                               //   frames' bits 0-3), N its frames (ghost58),
#define NORT_SEED_LEAST_DAY 0.01f // and not at all below this day's share (evening's end and night: as before; ghost57's
                               //   3 x share under 0.03)
#define NORT_SEED_RINGS 6u     // rings of four places: 16, 32, 64, 128 pixels, then 256 and 512 only where the nearer
                               //   gave none (ghost59: a pixel uncovered far inside his last outline) and the last
                               //   frame hid the pixel's place behind something nearer (turn71)
#define NORT_SEED_DAY 0.04f    // roomcells.hlsli's RC_DAY and RC_NIGHT (its rc_day_share is behind openings.hlsli, which
#define NORT_SEED_NIGHT 0.5f   //   this pass has not): what a surface indoors holds of the outside's light, what lamps give
#define NORT_NOW_RINGS 4u      // settle73: rings of eight places, 16, 32, 64 and 128 pixels off, whose new light of this
#define NORT_NOW_DEPTH 0.1f    //   frame counts with the pixel's own where it has no history or a young one: their depth
#define NORT_NOW_FACING 0.9f   //   within this share of its own, their normal within about 25 degrees of its own,
#define NORT_NOW_LEAST 4u      //   at least this many of them (else its own as it came);
#define NORT_NOW_BAND 1.25f    //   and a young pixel's seed is held within this factor of their mean's luma

// The share of full day by the outside's light (roomcells.hlsli rc_day_share: 1 at noon, 0 in the evening and at night).
float nort_day_share(float sky)
{
    float x = min(NORT_SEED_DAY * sky / NORT_SEED_NIGHT, 1.0e4f);
    x = x * x * x * x;
    return x / (1.0f + x);
}

// The new light n (per channel, before the store scale) of a young pixel at uv (the history's place, the motion vectors
// applied) and linear depth z, blended with the mean history of the places beside it on the same surface (depth) and
// of its class `cls` (the title's: bits 6-7 of the frames' word, as its own history test reads them) that have
// NORT_SEED_LEAST frames or more, each weighted by its frames: (prior * mean + n) / (prior + 1), prior day * (most /
// young - 1), so that what is stored, (1 - 1/young) h + this / young, takes n at 1 / most by full day as a settled pixel
// does and the rest of the frame's 1 / young from the mean; size: the render size. The places just uncovered beside it
// were seeded the frame before, so the seed reaches across a strip a frame however fast the camera moves. hist, frames:
// the heap's views of the history (decoded by `decode`) and of its frames (bits 0-3); zlast: the last frame's view depth
// in metres (its sign a mark); day: the day's share (below NORT_SEED_LEAST_DAY nothing is seeded); young: the pixel's
// frames (1: reset); most: its class's most; cls: its class; band: over 1, the mean's luma is held within luma(n) / band
// and luma(n) x band (settle73: n is then this frame's mean of its surface, nort_now), else as it is. off:
// |luma(n) - luma(mean)| / (luma(n) + luma(mean)) before that, a share bounded by 1;
// seeded: whether it was (else n as it came). far: where only the rings of 256 and 512 had places and the last frame did
// not hide the pixel's place (uv off its screen, or no nearer surface there), so that none was taken (turn71), their
// mean's luma over it and n's (0.5 as bright); else -1.
float3 nort_seed(float3 n, float2 uv, float z, float2 size, uint hist, uint frames, Texture2D<float4> zlast, float decode,
    float day, uint young, uint most, uint cls, float band, out float off, out bool seeded, out float far)
{
    const float3 luma = float3(0.2125f, 0.7154f, 0.0721f);
    float before = dot(n, luma);
    off = 0.0f;
    seeded = false;
    far = -1.0f;
    if (!(day >= NORT_SEED_LEAST_DAY) || !(day <= 1.0f) || (young == 0u))
    {
        return n;
    }
    uint hw;
    uint hh;
    heap_Texture2D_float4(hist).GetDimensions(hw, hh);
    uint fw;
    uint fh;
    heap_Texture2D_float4(frames).GetDimensions(fw, fh);
    uint zw;
    uint zh;
    zlast.GetDimensions(zw, zh);
    if ((hw == 0u) || (hh == 0u) || (fw == 0u) || (fh == 0u) || (zw == 0u) || (zh == 0u) || !(z > 0.0f)
        || !(before >= 0.0f) || !(before < 1.0e9f) || !(decode > 0.0f) || !all(size > 0.0f))
    {
        return n;
    }
    // Whether the last frame hid the pixel's place behind something nearer (him): that place on its screen (the title's
    // test of the history's place) and its last depth there under 1 - NORT_SEED_DEPTH of the pixel's. Only then does its
    // wall lie beyond the rings of 128 (turn71).
    bool hidden = false;
    if (all(abs(mad(uv, 2.0f, -1.0f)) < 1.0f))
    {
        float zu = abs(zlast.Load(int3(min(uint2(uv * float2(zw, zh)), uint2(zw, zh) - 1u), 0)).x);
        hidden = (zu > 0.0f) && (zu < (1.0f - NORT_SEED_DEPTH) * z);
    }
    float3 sum = float3(0.0f, 0.0f, 0.0f);
    float count = 0.0f;
    float3 far_sum = float3(0.0f, 0.0f, 0.0f);
    float far_count = 0.0f;
    [loop]
    for (uint k = 0u; k < 4u * NORT_SEED_RINGS; k++)
    {
        // The rings of 256 and 512 only where the nearer ones gave none (taken where hidden, else summed for `far`).
        if ((k >= 16u) && ((k & 3u) == 0u) && ((count + far_count) > 0.0f))
        {
            break;
        }
        float by = float(16u << (k >> 2u));
        by = ((k & 1u) != 0u) ? -by : by;
        float2 q = uv + (((k & 2u) == 0u) ? float2(by, 0.0f) : float2(0.0f, by)) / size;
        if (any(q < 0.0f) || any(q >= 1.0f))
        {
            continue;
        }
        float zq = abs(zlast.Load(int3(min(uint2(q * float2(zw, zh)), uint2(zw, zh) - 1u), 0)).x);
        if (!(abs(zq - z) < NORT_SEED_DEPTH * z))
        {
            continue;
        }
        uint fword = asuint(heap_Texture2D_float4(frames).Load(int3(min(uint2(q * float2(fw, fh)), uint2(fw, fh) - 1u), 0)).x);
        uint f = fword & 15u;
        // The title's class in bits 6-7 (its history test: `(_900 >> 6u) == _741`).
        if ((f < NORT_SEED_LEAST) || (((fword >> 6u) & 3u) != cls))
        {
            continue;
        }
        float3 h = decode * heap_Texture2D_float4(hist).Load(int3(min(uint2(q * float2(hw, hh)), uint2(hw, hh) - 1u), 0)).xyz;
        if (all(h >= 0.0f) && all(h < 1.0e9f) && ((k < 16u) || hidden))
        {
            sum += float(f) * h;
            count += float(f);
        }
        else if (all(h >= 0.0f) && all(h < 1.0e9f))
        {
            far_sum += float(f) * h;
            far_count += float(f);
        }
    }
    if (!(count > 0.0f))
    {
        if (far_count > 0.0f)
        {
            float mf = dot(far_sum / far_count, luma);
            far = ((mf + before) > 0.0f) ? (mf / (mf + before)) : 0.5f;
        }
        return n;
    }
    float3 mean = sum / count;
    float m = dot(mean, luma);
    seeded = true;
    off = ((before + m) > 0.0f) ? (abs(before - m) / (before + m)) : 0.0f;
    if (band > 1.0f)
    {
        float held = clamp(m, before / band, before * band);
        mean = (m > 0.0f) ? (mean * (held / m)) : (n * (held / max(before, 1.0e-30f)));
    }
    float prior = day * max(float(clamp(most, 1u, NORT_SEED_MOST)) / float(young) - 1.0f, 0.0f);
    return (prior * mean + n) / (prior + 1.0f);
}

// settle73: the material bits of table 4 +0x740's second word a place must share with the pixel (the title's bits 0-2,
// its shading kind, and bit 6, its history class), and the normals' decode as the title's (table 5 +0x40: three bytes,
// two 12-bit octahedral coordinates).
#define NORT_NOW_BITS 0x47u
float3 nort_octa(float4 t)
{
    uint r = uint((t.x == 0.0f) ? 0.0f : (255.0f * t.x));
    uint g = uint((t.y == 0.0f) ? 0.0f : (255.0f * t.y));
    uint b = uint((t.z == 0.0f) ? 0.0f : (255.0f * t.z));
    uint bits = r | (g << 8u) | (b << 16u);
    float x = mad(0.0004884005174972116947174072265625f, float(bits & 4095u), -1.0f);
    float y = mad(0.0004884005174972116947174072265625f, float((bits >> 12u) & 4095u), -1.0f);
    float z = 1.0f - abs(x) - abs(y);
    float s = saturate(-z);
    x += (x >= 0.0f) ? -s : s;
    y += (y >= 0.0f) ? -s : s;
    float l = dot(float3(x, y, z), float3(x, y, z));
    return (l > 0.0f) ? (float3(x, y, z) * rsqrt(l)) : float3(0.0f, 0.0f, 0.0f);
}

// This frame's new light n (decoded, before the store scale) of the pixel px (render size `size`) at linear depth z, as
// the mean of its own and that of the places on NORT_NOW_RINGS rings of eight (16-128 pixels off, the four sides and
// the diagonals) on its surface: this frame's depth (the view at `depth`, 0 the sky; linear zc / (zk - d) as the
// pixel's) within NORT_NOW_DEPTH of z, their normal (`normals`, nort_octa) within NORT_NOW_FACING of its own, their
// material bits (`classes`, NORT_NOW_BITS) its own, their light (`light` x decode) finite. With fewer than
// NORT_NOW_LEAST places n as it came. places: the places taken.
float3 nort_now(float3 n, uint2 px, float2 size, float z, float decode, float zc, float zk, uint light, uint depth,
    uint normals, uint classes, out uint places)
{
    places = 0u;
    uint w = uint(max(size.x, 0.0f));
    uint h = uint(max(size.y, 0.0f));
    if (!(z > 0.0f) || !(decode > 0.0f) || (w == 0u) || (h == 0u) || (px.x >= w) || (px.y >= h) || !all(n >= 0.0f)
        || !all(n < 1.0e9f))
    {
        return n;
    }
    float3 own = nort_octa(heap_Texture2D_float4(normals).Load(int3(px, 0)));
    uint mat = asuint(heap_Texture2D_float4(classes).Load(int3(px, 0)).y) & NORT_NOW_BITS;
    float3 sum = n;
    [loop]
    for (uint k = 0u; k < 8u * NORT_NOW_RINGS; k++)
    {
        int by = int(16u << (k >> 3u));
        uint way = k & 7u;
        int2 d = (way < 4u) ? (((way & 2u) == 0u) ? int2(1, 0) : int2(0, 1)) : (((way & 2u) == 0u) ? int2(1, 1) : int2(1, -1));
        int2 q = int2(px) + (((way & 1u) != 0u) ? -by : by) * d;
        if (any(q < 0) || (q.x >= int(w)) || (q.y >= int(h)))
        {
            continue;
        }
        float dq = heap_Texture2D_float4(depth).Load(int3(q, 0)).x;
        float zq = zc / (zk - dq);
        if ((dq == 0.0f) || !(abs(zq - z) < NORT_NOW_DEPTH * z))
        {
            continue;
        }
        if ((asuint(heap_Texture2D_float4(classes).Load(int3(q, 0)).y) & NORT_NOW_BITS) != mat)
        {
            continue;
        }
        if (!(dot(nort_octa(heap_Texture2D_float4(normals).Load(int3(q, 0))), own) >= NORT_NOW_FACING))
        {
            continue;
        }
        float3 l = decode * heap_Texture2D_float4(light).Load(int3(q, 0)).xyz;
        if (all(l >= 0.0f) && all(l < 1.0e9f))
        {
            sum += l;
            places++;
        }
    }
    return (places >= NORT_NOW_LEAST) ? (sum / float(places + 1u)) : n;
}
// The end of nort_seed (the card test takes the text above from the defines on).

// settle73's views for nort_now, read from the tables as the translation reads them: this frame's new light (table 5
// +0x1e0), the depth (table 4 +0xac0), the normals (table 5 +0x40), the material bits (table 4 +0x740).
uint nort_view(uint at)
{
    return min(asuint(table_lists.Load<float>((min(((at >> 5u) << 2u), 2147483584u) >> 2u) * 4u)), 999999u);
}

uint4 nort_now_views(uint t5, uint t4)
{
    return uint4(nort_view(t5 + 480u), nort_view(t4 + 2752u), nort_view(t5 + 64u), nort_view(t4 + 1856u));
}
#endif

#if defined(LARP_COUNTS) && !defined(NORT_RESOLVE_TITLE)
// The counters of this thread (counted in main, under no branch): settle73's pixel of no history or a young one for
// which nort_now was asked, and whether it answered from this frame's places.
static float nort_unsettled = 0.0f;
static float nort_now_taken = 0.0f;
// The young pixel (growing or reset, NORT_SEED_YOUNG frames or fewer, a room's): whether it was seeded (nort_seed), and
// how far its new light's luma lay from its neighbours' mean (a share bounded by 1, x1024).
static bool nort_young = false;
static bool nort_seeded = false;
static float nort_seed_off = 0.0f;
// fx78 seed34fb (flag bit 2): the pixel nort_now would have been asked for (no history, or young) took the title's own
// new light (no nort_now, no nort_seed) because the bit was on.
static bool nort_seed_skipped = false;
// trail79 trail34fb (flag bit 6): the young pixel by day (where nort_seed would have been tried) took no seed because
// the bit was on (trail_unseeded at 0xdd8; 0 with the bit clear, and with bit 2 on, which takes nort_now out as well).
static float nort_trail_unseeded = 0.0f;

float nort_title_blend(float n, float h, float w, bool on)
{
    float a = ((1.0f < n) && on) ? sqrt(n) : n;
    float b = ((1.0f < h) && on) ? sqrt(h) : h;
    float m = mad(b - a, w, a);
    return ((1.0f < m) && on) ? (m * m) : m;
}

float nort_sane(float l)
{
    return ((l >= 0.0f) && (l < 1.0e9f)) ? l : 0.0f;
}

// Two 64-bit sums: the pixels nort_now was asked for at u252 0x478, those it answered at 0x638 (the .inputs file's
// counts and more lines); then the young pixels, those seeded and their share off at 0xde0-0xdf7 (06bb's `more` line at
// 0xdd0), and fx78's seed_skipped at NORT_SEED_SKIPPED_AT; trail79's trail_unseeded at 0xdd8 (06bb's more line at 0xdd0
// names it; it was 06bb's room73 glass_in). The count is summed with its data in one vector (README "Wave operations").
// A pixel of trail_unseeded is one nort_now was asked for (unsettled), so the first sum's test holds for it.
void nort_count()
{
    float3 s = WaveActiveSum(float3(nort_unsettled, nort_now_taken, nort_trail_unseeded));
    if (WaveIsFirstLane() && (s.x > 0.0f))
    {
        uint64_t o;
        gi_counts.InterlockedAdd64(0x478u, uint64_t(s.x), o);
        gi_counts.InterlockedAdd64(0x638u, uint64_t(s.y), o);
        gi_counts.InterlockedAdd64(0xdd8u, uint64_t(s.z), o);
    }
    // fx78: seed_skipped (w) in the same sum. A skipped pixel of no history is not a young one, so the test asks both.
    float4 c = WaveActiveSum(float4(nort_young ? 1.0f : 0.0f, nort_seeded ? 1.0f : 0.0f, nort_seed_off, nort_seed_skipped ? 1.0f : 0.0f));
    if (WaveIsFirstLane() && ((c.x > 0.0f) || (c.w > 0.0f)))
    {
        uint64_t o;
        gi_counts.InterlockedAdd64(0xde0u, uint64_t(c.x), o);
        gi_counts.InterlockedAdd64(0xde8u, uint64_t(c.y), o);
        gi_counts.InterlockedAdd64(0xdf0u, uint64_t(1024.0f * c.z), o);
        gi_counts.InterlockedAdd64(NORT_SEED_SKIPPED_AT, uint64_t(c.w), o);
    }
}
#endif

#if defined(LARP_DEV_COUNTS) && !defined(NORT_RESOLVE_TITLE)
#include "resolve_pin.hlsli"
#define C3HUNT_RESOLVE_PIN
static bool pin_hold = true;
#endif

static uint3 gl_WorkGroupID;
static uint3 gl_LocalInvocationID;
struct SPIRV_Cross_Input
{
    uint3 gl_WorkGroupID : SV_GroupID;
    uint3 gl_LocalInvocationID : SV_GroupThreadID;
};

void comp_main()
{
    uint4 _51 = asuint(_27_m0[1u]);
    uint _52 = _51.y;
    uint _55 = (gl_WorkGroupID.x << 3u) + gl_LocalInvocationID.x;
    uint _57 = (gl_WorkGroupID.y << 2u) + gl_LocalInvocationID.y;
    float _58 = float(_55);
    float _60 = float(_57);
    uint _74 = asuint(table_lists.Load<float>((min((((_52 + 896u) >> 5u) << 2u), 2147483584u) >> 2u) * 4u));
    bool _78 = (_74 >> 31u) != 0u;
    uint _83 = _78 ? (_74 << 4u) : 0u;
    uint _84 = min((_78 ? 606783u : _74), 999999u);
    uint _91 = min((_83 + 16u), 2147483584u) >> 2u;
    float4 _104 = asfloat(asuint(heap_ByteAddressBuffer(_84).Load<float4>((_91) * 4u)));
    float _105 = _104.x;
    float _106 = _104.y;
    float _107 = _104.z;
    float _108 = _104.w;
    precise float _109 = _105 + (-1.0f);
    precise float _111 = _106 + (-1.0f);
    uint _115 = _51.x;
    if (!((_111 < _60) || (_109 < _58)))
    {
        float4 _131 = heap_Texture2D_float4(min(asuint(table_lists.Load<float>((min((((_115 + 2752u) >> 5u) << 2u), 2147483584u) >> 2u) * 4u)), 999999u)).Load(int3(uint2(_55, _57), 0u));
        float _134 = _131.x;
        bool _136 = 0.0f == _134;
        uint _276;
        uint _277;
        if (_136)
        {
            if (asuint(asfloat(asuint(heap_ByteAddressBuffer(_84).Load<float4>(((min((_83 + 32u), 2147483584u) >> 2u)) * 4u))).w) == 0u)
            {
                heap_RWTexture2D_float4(min(asuint(table_lists.Load<float>((min((((_52 + 704u) >> 5u) << 2u), 2147483584u) >> 2u) * 4u)), 999999u))[uint2(_55, _57)] = 0.0f.xxxx;
                heap_RWTexture2D_float4(min(asuint(table_lists.Load<float>((min((((_52 + 672u) >> 5u) << 2u), 2147483584u) >> 2u) * 4u)), 999999u))[uint2(_55, _57)] = 0.0f.xxxx;
            }
            else
            {
                heap_RWTexture2D_float4(min(asuint(table_lists.Load<float>((min((((_52 + 736u) >> 5u) << 2u), 2147483584u) >> 2u) * 4u)), 999999u))[uint2(_55, _57)] = 0.0f.xxxx;
                heap_RWTexture2D_float4(min(asuint(table_lists.Load<float>((min((((_52 + 640u) >> 5u) << 2u), 2147483584u) >> 2u) * 4u)), 999999u))[uint2(_55, _57)] = 0.0f.xxxx;
            }
            uint _219 = asuint(table_lists.Load<float>((min(((_52 >> 5u) << 2u), 2147483584u) >> 2u) * 4u));
            bool _221 = (_219 >> 31u) != 0u;
            uint _236 = _221 ? (_219 << 4u) : asuint(view_shifts.Load<float>((min((min(_219, 2097151u) << 2u), 2147483584u) >> 2u) * 4u));
            uint _237 = 56u + _236;
            heap_RWTexture2D_float4(min(asuint(table_lists.Load<float>((min((((_52 + 512u) >> 5u) << 2u), 2147483584u) >> 2u) * 4u)), 999999u))[uint2(_55, _57)] = asfloat(asuint(heap_ByteAddressBuffer(min((_221 ? 606783u : _219), 999999u)).Load<float>((min(((_237 < _236) ? 56u : _237), 2147483584u) >> 2u) * 4u))).xxxx;
            heap_RWTexture2D_float4(min(asuint(table_lists.Load<float>((min((((_52 + 576u) >> 5u) << 2u), 2147483584u) >> 2u) * 4u)), 999999u))[uint2(_55, _57)] = 0.0f.xxxx;
            _276 = 0u;
            _277 = 0u;
        }
        else
        {
            _276 = asuint(_134);
            _277 = asuint(_58);
        }
        if (!_136)
        {
            precise float _281 = 0.5f + asfloat(_277);
            precise float _283 = 0.5f + _60;
            precise float _286 = _107 * _281;
            bool _287 = _107 == 0.0f;
            float _292 = saturate((_287 || (_281 == 0.0f)) ? 0.0f : _286);
            precise float _293 = _108 * _283;
            bool _294 = _108 == 0.0f;
            float _298 = saturate((_294 || (_283 == 0.0f)) ? 0.0f : _293);
            uint _308 = asuint(table_lists.Load<float>((min((((_115 + 3936u) >> 5u) << 2u), 2147483584u) >> 2u) * 4u));
            bool _310 = (_308 >> 31u) != 0u;
            uint _314 = min((_310 ? 606783u : _308), 999999u);
            uint _320 = min(((_310 ? (_308 << 4u) : 0u) + 2512u), 2147483584u) >> 2u;
            float4 _328 = asfloat(asuint(heap_ByteAddressBuffer(_314).Load<float4>((_320) * 4u)));
            uint _357;
            if ((asuint(_328.w) == 0u) || (asuint(_328.z) == 0u))
            {
                _357 = 0u;
            }
            else
            {
                _357 = uint(0u != asuint(heap_Texture2D_float4(min(asuint(table_lists.Load<float>((min((((_115 + 1792u) >> 5u) << 2u), 2147483584u) >> 2u) * 4u)), 999999u)).Load(int3(uint2(_55 >> 4u, _57 >> 4u), 0u)).x));
            }
            bool _358 = 0u == _357;
            uint _4145;
            uint _4146;
            if (_358)
            {
                float _359 = mad(_298, -2.0f, 1.0f);
                float4 _374 = heap_Texture2D_float4(min(asuint(table_lists.Load<float>((min((((_52 + 64u) >> 5u) << 2u), 2147483584u) >> 2u) * 4u)), 999999u)).Load(int3(uint2(_55, _57), 0u));
                float _376 = _374.x;
                float _377 = _374.y;
                float _378 = _374.z;
                uint _395 = asuint(heap_Texture2D_float4(min(asuint(table_lists.Load<float>((min((((_52 + 192u) >> 5u) << 2u), 2147483584u) >> 2u) * 4u)), 999999u)).Load(int3(uint2(_55, _57), 0u)).x);
                uint _404 = asuint(table_lists.Load<float>((min((((_115 + 736u) >> 5u) << 2u), 2147483584u) >> 2u) * 4u));
                bool _406 = (_404 >> 31u) != 0u;
                uint _409 = min((_406 ? 606783u : _404), 999999u);
                uint _420 = _406 ? (_404 << 4u) : asuint(view_shifts.Load<float>((min((min(_404, 2097151u) << 2u), 2147483584u) >> 2u) * 4u));
                float _425 = asfloat(asuint(heap_ByteAddressBuffer(_409).Load<float>((min(_420, 2147483584u) >> 2u) * 4u)));
                uint _426 = 4u + _420;
                float _433 = asfloat(asuint(heap_ByteAddressBuffer(_409).Load<float>((min(((_426 < _420) ? 4u : _426), 2147483584u) >> 2u) * 4u)));
                uint _450 = asuint(heap_Texture2D_float4(min(asuint(table_lists.Load<float>((min((((_115 + 1856u) >> 5u) << 2u), 2147483584u) >> 2u) * 4u)), 999999u)).Load(int3(uint2(_55, _57), 0u)).y);
                float4 _464 = heap_Texture2D_float4(min(asuint(table_lists.Load<float>((min((((_52 + 480u) >> 5u) << 2u), 2147483584u) >> 2u) * 4u)), 999999u)).Load(int3(uint2(_55, _57), 0u));
                float _466 = _464.x;
                float _467 = _464.y;
                float _468 = _464.z;
                uint _476 = asuint(table_lists.Load<float>((min(((_52 >> 5u) << 2u), 2147483584u) >> 2u) * 4u));
                bool _478 = (_476 >> 31u) != 0u;
                uint _481 = min((_478 ? 606783u : _476), 999999u);
                uint _492 = _478 ? (_476 << 4u) : asuint(view_shifts.Load<float>((min((min(_476, 2097151u) << 2u), 2147483584u) >> 2u) * 4u));
                uint _493 = 8u + _492;
                float _501 = asfloat(asuint(heap_ByteAddressBuffer(_481).Load<float>((min(((_493 < _492) ? 8u : _493), 2147483584u) >> 2u) * 4u)));
                uint _502 = 12u + _492;
                uint _511 = 16u + _492;
                uint _519 = 20u + _492;
                uint _528 = 24u + _492;
                uint _537 = 28u + _492;
                uint _546 = 32u + _492;
                uint _554 = 36u + _492;
                uint _563 = 40u + _492;
                uint _572 = 44u + _492;
                uint _581 = 48u + _492;
                precise float _590 = asfloat(asuint(heap_ByteAddressBuffer(_481).Load<float>((min(((_502 < _492) ? 12u : _502), 2147483584u) >> 2u) * 4u))) + 1.0f;
                precise float _594 = _590 - asfloat(_276);
                precise float _595 = 1.0f / _594;
                precise float _596 = 255.0f * _376;
                precise float _600 = 255.0f * _377;
                precise float _603 = 255.0f * _378;
                uint _609 = (uint((_377 == 0.0f) ? 0.0f : _600) << 8u) | uint((_376 == 0.0f) ? 0.0f : _596);
                precise float _621 = _425 * _467;
                bool _622 = _425 == 0.0f;
                float _625 = (_622 || (_467 == 0.0f)) ? 0.0f : _621;
                uint _626 = asuint(_625);
                precise float _627 = _425 * _466;
                float _630 = (_622 || (_466 == 0.0f)) ? 0.0f : _627;
                uint _631 = asuint(_630);
                float _634 = float(((_395 >> 4u) & 7u) & 255u);
                float _636 = mad(0.0004884005174972116947174072265625f, float(4095u & _609), -1.0f);
                uint _638 = 7u & _450;
                precise float _639 = 0.14285714924335479736328125f * _634;
                bool _641 = _634 == 0.0f;
                float _642 = _641 ? 0.0f : _639;
                float _643 = mad(0.0004884005174972116947174072265625f, float((((uint((_378 == 0.0f) ? 0.0f : _603) << 16u) | _609) >> 12u) & 4095u), -1.0f);
                precise float _645 = 1.0f - abs(_636);
                precise float _648 = _645 - abs(_643);
                precise float _649 = (-0.0f) - _648;
                float _657 = saturate(((asuint(_649) & 2147483647u) == 0u) ? _649 : max(_649, _649));
                precise float _658 = (-0.0f) - _657;
                precise float _661 = ((0.0f <= _643) ? _658 : _657) + _643;
                precise float _666 = _661 * _661;
                precise float _667 = ((0.0f <= _636) ? _658 : _657) + _636;
                float _668 = mad(_292, 2.0f, -1.0f);
                precise float _672 = _501 * _595;
                float _676 = ((_501 == 0.0f) || (_595 == 0.0f)) ? 0.0f : _672;
                uint _677 = asuint(_676);
                float _679 = mad(asfloat(asuint(heap_ByteAddressBuffer(_481).Load<float>((min(((_511 < _492) ? 16u : _511), 2147483584u) >> 2u) * 4u))), _668, mad(asfloat(asuint(heap_ByteAddressBuffer(_481).Load<float>((min(((_519 < _492) ? 20u : _519), 2147483584u) >> 2u) * 4u))), _359, asfloat(asuint(heap_ByteAddressBuffer(_481).Load<float>((min(((_528 < _492) ? 24u : _528), 2147483584u) >> 2u) * 4u)))));
                uint _680 = 3u & _450;
                float _682 = float((15u & _395) & 255u);
                float _685 = mad(asfloat(asuint(heap_ByteAddressBuffer(_481).Load<float>((min(((_563 < _492) ? 40u : _563), 2147483584u) >> 2u) * 4u))), _668, mad(_359, asfloat(asuint(heap_ByteAddressBuffer(_481).Load<float>((min(((_572 < _492) ? 44u : _572), 2147483584u) >> 2u) * 4u))), asfloat(asuint(heap_ByteAddressBuffer(_481).Load<float>((min(((_581 < _492) ? 48u : _581), 2147483584u) >> 2u) * 4u)))));
                float _686 = mad(asfloat(asuint(heap_ByteAddressBuffer(_481).Load<float>((min(((_537 < _492) ? 28u : _537), 2147483584u) >> 2u) * 4u))), _668, mad(asfloat(asuint(heap_ByteAddressBuffer(_481).Load<float>((min(((_546 < _492) ? 32u : _546), 2147483584u) >> 2u) * 4u))), _359, asfloat(asuint(heap_ByteAddressBuffer(_481).Load<float>((min(((_554 < _492) ? 36u : _554), 2147483584u) >> 2u) * 4u)))));
                precise float _687 = _679 * _676;
                bool _689 = _676 == 0.0f;
                float _691 = ((_679 == 0.0f) || _689) ? 0.0f : _687;
                float _692 = rsqrt(mad(_648, _648, mad(_667, _667, _666)));
                precise float _693 = _685 * _676;
                float _696 = ((_685 == 0.0f) || _689) ? 0.0f : _693;
                precise float _697 = _425 * _468;
                float _700 = (_622 || (_468 == 0.0f)) ? 0.0f : _697;
                uint _701 = asuint(_700);
                precise float _702 = _686 * _676;
                float _705 = ((_686 == 0.0f) || _689) ? 0.0f : _702;
                bool _706 = 1u == _680;
                precise float _709 = 0.066666670143604278564453125f * _682;
                float _712 = (_682 == 0.0f) ? 0.0f : _709;
                uint _713 = asuint(_712);
                precise float _714 = _692 * _648;
                bool _715 = _692 == 0.0f;
                float _718 = (_715 || (_648 == 0.0f)) ? 0.0f : _714;
                precise float _719 = _661 * _692;
                float _722 = ((_661 == 0.0f) || _715) ? 0.0f : _719;
                precise float _723 = _667 * _692;
                float _726 = ((_667 == 0.0f) || _715) ? 0.0f : _723;
                bool _727 = 1u != _680;
                bool _730 = (2u != _638) && _727;
                uint _741 = _730 ? (((1u == (_730 ? (1u & (_730 ? (_450 >> 6u) : _680)) : _680)) ? _730 : ((3u == _638) && _730)) ? 3u : 0u) : (_727 ? 2u : 1u);
                uint _742 = 76u + _492;
                uint _751 = 80u + _492;
                uint _762 = min((_83 + 32u), 2147483584u) >> 2u;
                float4 _769 = asfloat(asuint(heap_ByteAddressBuffer(_84).Load<float4>((_762) * 4u)));
                uint _774 = reversebits(1u);
                float4 _791 = heap_Texture2D_float4(min(asuint(table_lists.Load<float>((min((((_115 + 2080u) >> 5u) << 2u), 2147483584u) >> 2u) * 4u)), 999999u)).SampleLevel(_30, float2(_292, _298), 0.0f);
                float _797 = mad(asfloat(asuint(heap_ByteAddressBuffer(_481).Load<float>((min(((_742 < _492) ? 76u : _742), 2147483584u) >> 2u) * 4u))), _791.x, _292);
                float _799 = mad(asfloat(asuint(heap_ByteAddressBuffer(_481).Load<float>((min(((_751 < _492) ? 80u : _751), 2147483584u) >> 2u) * 4u))), _791.y, _298);
                float _801 = mad(_105, _797, -0.5f);
                float _803 = mad(_106, _799, -0.5f);
                precise float _806 = 1.0f + floor(_801);
                precise float _807 = 1.0f + floor(_803);
                precise float _808 = _107 * _806;
                float _811 = (_287 || (_806 == 0.0f)) ? 0.0f : _808;
                precise float _813 = _108 * _807;
                float _816 = (_294 || (_807 == 0.0f)) ? 0.0f : _813;
                uint _2538;
                uint _2539;
                uint _2540;
                uint _2541;
                uint _2542;
                uint _2543;
                uint _2544;
                uint _2545;
                uint _2546;
                uint _2547;
                uint _2548;
                // C3NORT settle73: a pixel of no history (none kept, or its place off the last screen: the strip a
                // turn shows) stores this frame's mean of its surface (nort_now), not its own new light as it came; with
                // the flag on, the camera in a room and the pixel's tile a room's. The title's own new light elsewhere.
                uint nort_first_r = _631;
                uint nort_first_g = _626;
                uint nort_first_b = _701;
#ifndef NORT_RESOLVE_TITLE
                bool nort_none = (asuint(_769.x) == 0u) || !((abs(mad(_799, -2.0f, 1.0f)) < 1.0f) && (abs(mad(_797, 2.0f, -1.0f)) < 1.0f));
#ifdef C3HUNT_RESOLVE_PIN
                uint pin_mode = nort_flags() >> 20u;
                bool pin_meter = (pin_mode & 1u) != 0u;
                uint pin_roi = pin_meter ? pin_band(float2(_292, _298)) : 0u;
                bool pin_accept = false;
                if (pin_roi != 0u)
                    pin_add(pin_roi, 0u, uint4(1u, uint(nort_none), uint(!nort_none), uint(nort_room && nort_linear)));
#endif
                if (nort_none && nort_linear && nort_room && nort_room_at(float2(_292, _298), _676))
                {
                    // fx78 seed34fb (flag bit 2; docs/topics/ray-tracing-off.md "The fixes' switch"): the pixel of no history
                    // stores the title's own new light as it came, no nort_now (counted in seed_skipped, not in
                    // resolve_unsettled). Bit clear: nort_now as before (settle73).
                    if (nort_flag(2u))
                    {
#if defined(LARP_COUNTS)
                        nort_seed_skipped = true;
#endif
                    }
                    else
                    {
                        uint nort_places;
                        uint4 nort_views = nort_now_views(_52, _115);
                        float3 nort_first = nort_now(float3(_630, _625, _700), uint2(_55, _57), float2(_105, _106), _676, _425, _501, _590, nort_views.x, nort_views.y, nort_views.z, nort_views.w, nort_places);
                        nort_first_r = asuint(nort_first.x);
                        nort_first_g = asuint(nort_first.y);
                        nort_first_b = asuint(nort_first.z);
#if defined(LARP_COUNTS)
                        nort_unsettled = 1.0f;
                        nort_now_taken = (nort_places >= NORT_NOW_LEAST) ? 1.0f : 0.0f;
#endif
                    }
                }
#endif
                if (asuint(_769.x) == 0u)
                {
                    _2538 = 0u;
                    _2539 = nort_first_b;
                    _2540 = nort_first_g;
                    _2541 = nort_first_r;
                    _2542 = 0u;
                    _2543 = 0u;
                    _2544 = 0u;
                    _2545 = 0u;
                    _2546 = 1065353216u;
                    _2547 = 1u;
                    _2548 = _774;
                }
                else
                {
                    bool _821 = abs(mad(_797, 2.0f, -1.0f)) < 1.0f;
                    bool _823 = abs(mad(_799, -2.0f, 1.0f)) < 1.0f;
                    uint _4356;
                    uint _4357;
                    uint _4358;
                    uint _4359;
                    uint _4360;
                    uint _4361;
                    uint _4362;
                    uint _4363;
                    uint _4364;
                    uint _4365;
                    uint _4366;
                    if (_823 ? (!_821) : true)
                    {
                        _4356 = 0u;
                        _4357 = nort_first_b;
                        _4358 = nort_first_g;
                        _4359 = nort_first_r;
                        _4360 = 0u;
                        _4361 = 0u;
                        _4362 = 0u;
                        _4363 = 0u;
                        _4364 = 1065353216u;
                        _4365 = 1u;
                        _4366 = _774;
                    }
                    else
                    {
                        precise float _827 = (-0.5f) + _797;
                        float4 _842 = heap_Texture2D_float4(min(asuint(table_lists.Load<float>((min((((_52 + 32u) >> 5u) << 2u), 2147483584u) >> 2u) * 4u)), 999999u)).GatherRed(_30, float2(_811, _816));
                        float _845 = _842.y;
                        uint _861 = min(asuint(table_lists.Load<float>((min((((_52 + 448u) >> 5u) << 2u), 2147483584u) >> 2u) * 4u)), 999999u);
                        float4 _866 = heap_Texture2D_float4(_861).GatherRed(_30, float2(_811, _816));
                        float4 _872 = heap_Texture2D_float4(_861).GatherGreen(_30, float2(_811, _816));
                        float4 _892 = heap_Texture2D_float4(min(asuint(table_lists.Load<float>((min((((_52 + 128u) >> 5u) << 2u), 2147483584u) >> 2u) * 4u)), 999999u)).GatherRed(_30, float2(_811, _816));
                        uint _894 = asuint(_892.x);
                        uint _896 = asuint(_892.y);
                        uint _898 = asuint(_892.z);
                        uint _900 = asuint(_892.w);
                        uint _910 = asuint(table_lists.Load<float>((min((((_52 + 864u) >> 5u) << 2u), 2147483584u) >> 2u) * 4u));
                        bool _912 = (_910 >> 31u) != 0u;
                        uint _915 = _912 ? (_910 << 4u) : 0u;
                        uint _916 = min((_912 ? 606783u : _910), 999999u);
                        uint _922 = min((_915 + 416u), 2147483584u) >> 2u;
                        float4 _932 = asfloat(asuint(heap_ByteAddressBuffer(_916).Load<float4>((_922) * 4u)));
                        float _933 = _932.x;
                        float _934 = _932.y;
                        float _935 = _932.w;
                        uint _939 = min((_915 + 432u), 2147483584u) >> 2u;
                        float4 _949 = asfloat(asuint(heap_ByteAddressBuffer(_916).Load<float4>((_939) * 4u)));
                        uint _955 = min((_915 + 448u), 2147483584u) >> 2u;
                        float4 _965 = asfloat(asuint(heap_ByteAddressBuffer(_916).Load<float4>((_955) * 4u)));
                        uint _972 = min((_915 + 464u), 2147483584u) >> 2u;
                        float4 _982 = asfloat(asuint(heap_ByteAddressBuffer(_916).Load<float4>((_972) * 4u)));
                        precise float _986 = _935 * _691;
                        bool _988 = _691 == 0.0f;
                        precise float _991 = _934 * _691;
                        precise float _995 = _933 * _691;
                        precise float _1005 = _982.w + mad(_965.w, _696, mad(_949.w, _705, ((_935 == 0.0f) || _988) ? 0.0f : _986));
                        precise float _1006 = _982.y + mad(_965.y, _696, mad(_949.y, _705, ((_934 == 0.0f) || _988) ? 0.0f : _991));
                        precise float _1007 = _982.x + mad(_965.x, _696, mad(_949.x, _705, ((_933 == 0.0f) || _988) ? 0.0f : _995));
                        precise float _1008 = 1.0f / _1005;
                        precise float _1009 = _1006 * _1008;
                        bool _1011 = _1008 == 0.0f;
                        precise float _1014 = _1007 * _1008;
                        float _1019 = mad(-0.5f, ((_1007 == 0.0f) || _1011) ? 0.0f : _1014, _827);
                        precise float _1020 = _799 - mad(((_1006 == 0.0f) || _1011) ? 0.0f : _1009, -0.5f, 0.5f);
                        precise float _1021 = _1019 * _1019;
                        float _1022 = frac(_803);
                        float _1024 = (_1022 >= 1.0f) ? 0.999999940395355224609375f : _1022;
                        float _1027 = sqrt(mad(_1020, _1020, _1021));
                        uint _1028 = 2147483647u & asuint(_842.w);
                        uint _1029 = 2147483647u & asuint(_842.z);
                        uint _1030 = 2147483647u & asuint(_842.x);
                        float _1031 = frac(_801);
                        float _1033 = (_1031 >= 1.0f) ? 0.999999940395355224609375f : _1031;
                        precise float _1035 = 999.99993896484375f * _1027;
                        bool _1037 = _1027 == 0.0f;
                        float _1039 = saturate(_1037 ? 0.0f : _1035);
                        float _1040 = asfloat(_1028);
                        float _1041 = asfloat(_1029);
                        float _1042 = asfloat(_1030);
                        float _1049 = (((_1028 | _1029) & 2147483647u) == 0u) ? asfloat(_1028 & _1029) : max(_1040, _1041);
                        uint _1051 = asuint(_1049);
                        float _1057 = (((_1051 | _1030) & 2147483647u) == 0u) ? asfloat(_1051 & _1030) : max(_1049, _1042);
                        uint _1058 = asuint(_1057);
                        float _1059 = abs(_845);
                        uint _1061 = asuint(_1059);
                        bool _1068 = 0.5f < _1039;
                        uint _1081;
                        if (_1068)
                        {
                            _1081 = asuint(asfloat(asuint(heap_ByteAddressBuffer(_84).Load<float4>(((min((_83 + 256u), 2147483584u) >> 2u)) * 4u).xyz)).z);
                        }
                        else
                        {
                            _1081 = 0u;
                        }
                        uint _1093;
                        if (_1068)
                        {
                            _1093 = _1081;
                        }
                        else
                        {
                            _1093 = asuint(asfloat(asuint(heap_ByteAddressBuffer(_84).Load<float4>(((min((_83 + 112u), 2147483584u) >> 2u)) * 4u))).w);
                        }
                        uint _1096 = min((_83 + 128u), 2147483584u) >> 2u;
                        float4 _1107 = asfloat(asuint(heap_ByteAddressBuffer(_84).Load<float4>((_1096) * 4u)));
                        float _1112 = _1107.w;
                        uint _1113 = uint(int(_801));
                        uint _1114 = uint(int(_803));
                        uint _1115 = uint(int(_109));
                        precise float _1116 = 250.0f * _1027;
                        float _1119 = saturate(_1037 ? 0.0f : _1116);
                        uint _1120 = uint(int(_111));
                        bool _1122 = int(_1115) <= int(_1113);
                        bool _1123 = int(_1120) <= int(_1114);
                        precise float _1124 = 1.0f - _1033;
                        precise float _1126 = 1.0f - _1024;
                        precise float _1128 = _1124 * _1024;
                        bool _1129 = _1124 == 0.0f;
                        bool _1130 = _1024 == 0.0f;
                        float _1132 = (_1129 || _1130) ? 0.0f : _1128;
                        precise float _1133 = _1126 * _1033;
                        bool _1134 = _1126 == 0.0f;
                        bool _1135 = _1033 == 0.0f;
                        float _1137 = (_1134 || _1135) ? 0.0f : _1133;
                        precise float _1138 = _1112 * _1119;
                        float _1142 = ((_1112 == 0.0f) || (_1119 == 0.0f)) ? 0.0f : _1138;
                        precise float _1143 = _1024 * _1033;
                        float _1145 = (_1130 || _1135) ? 0.0f : _1143;
                        uint _1328;
                        uint _1329;
                        uint _1330;
                        uint _1331;
                        uint _1332;
                        if ((0.0f == _1040) || ((int(0u) > int(_1113 | _1114)) || (_1123 || _1122)))
                        {
                            _1328 = 0u;
                            _1329 = 0u;
                            _1330 = 0u;
                            _1331 = 0u;
                            _1332 = 0u;
                        }
                        else
                        {
                            precise float _1167 = _1040 - _676;
                            precise float _1169 = 1.0f / ((((925353388u | _677) & 2147483647u) == 0u) ? asfloat(925353388u & _677) : max(9.9999997473787516355514526367188e-06f, _676));
                            precise float _1170 = asfloat(asuint(heap_ByteAddressBuffer(_84).Load<float4>(((min((_83 + 256u), 2147483584u) >> 2u)) * 4u))).w + _1167;
                            float _1171 = abs(_1167);
                            precise float _1172 = _1171 * _1169;
                            bool _1174 = _1169 == 0.0f;
                            float _1176 = ((_1171 == 0.0f) || _1174) ? 0.0f : _1172;
                            float _1179 = abs(_1170);
                            precise float _1180 = _1179 * _1169;
                            float _1183 = ((_1179 == 0.0f) || _1174) ? 0.0f : _1180;
                            uint _1190 = asuint(_1176) | asuint(_1183);
                            float _1194 = ((_1190 & 2147483647u) == 0u) ? asfloat(_1190) : min(_1176, _1183);
                            float _1196 = float(((_900 >> 4u) & 3u) & 255u);
                            precise float _1197 = _1126 * _1124;
                            float _1199 = (_1134 || _1129) ? 0.0f : _1197;
                            float _1200 = asfloat(_1093);
                            precise float _1201 = _1194 * _1200;
                            bool _1202 = _1194 == 0.0f;
                            precise float _1208 = 0.3333333432674407958984375f * _1196;
                            bool _1213 = _823 && _821;
                            uint _1215 = (((_900 >> 6u) == _741) && _1213) ? asuint(saturate((_1202 || (_1200 == 0.0f)) ? 0.0f : _1201)) : 1065353216u;
                            uint _1297;
                            uint _1298;
                            if (_1112 <= 0.0f)
                            {
                                _1297 = 0u;
                                _1298 = _1215;
                            }
                            else
                            {
                                float _1216 = mad(_866.w, 2.0f, -1.0f);
                                float _1217 = mad(_872.w, 2.0f, -1.0f);
                                precise float _1219 = 1.0f - abs(_1216);
                                precise float _1222 = _1219 - abs(_1217);
                                precise float _1223 = (-0.0f) - _1222;
                                float _1229 = saturate(((asuint(_1223) & 2147483647u) == 0u) ? _1223 : max(_1223, _1223));
                                precise float _1231 = (-0.0f) - _1229;
                                precise float _1234 = (((0.0f <= _1217) && _1213) ? _1231 : _1229) + _1217;
                                precise float _1237 = (((0.0f <= _1216) && _1213) ? _1231 : _1229) + _1216;
                                precise float _1238 = _1234 * _1234;
                                float _1241 = rsqrt(mad(_1222, _1222, mad(_1237, _1237, _1238)));
                                precise float _1242 = _1234 * _1241;
                                bool _1244 = _1241 == 0.0f;
                                float _1246 = ((_1234 == 0.0f) || _1244) ? 0.0f : _1242;
                                precise float _1247 = _1237 * _1241;
                                precise float _1251 = _1246 * _722;
                                precise float _1256 = _1241 * _1222;
                                float _1259 = (_1244 || (_1222 == 0.0f)) ? 0.0f : _1256;
                                float _1263 = mad(_1259, _718, mad(((_1237 == 0.0f) || _1244) ? 0.0f : _1247, _726, ((_1246 == 0.0f) || (_722 == 0.0f)) ? 0.0f : _1251));
                                bool _1264 = 2u > (4294967295u + _741);
                                precise float _1265 = 0.00999999977648258209228515625f - _1142;
                                precise float _1268 = (_1264 ? _1265 : _1259) + _1263;
                                float _1269 = _1264 ? _1268 : _1259;
                                precise float _1270 = 100.0f * _1269;
                                float _1274 = _1264 ? ((_1269 == 0.0f) ? 0.0f : _1270) : _1259;
                                uint _1286 = ((0.75f > _1263) && _1213) ? 1065353216u : 0u;
                                _1297 = asuint(_1264 ? saturate(((asuint(_1274) & 2147483647u) == 0u) ? 0.0f : max(_1274, 0.0f)) : 1.0f);
                                _1298 = asuint((((_1215 | _1286) & 2147483647u) == 0u) ? asfloat(_1215 & _1286) : max(asfloat(_1215), asfloat(_1286)));
                            }
                            precise float _1299 = 64.0f * _1194;
                            float _1302 = saturate(_1202 ? 0.0f : _1299);
                            precise float _1304 = 1.0f - asfloat(_1298);
                            precise float _1305 = (-0.5f) * _1302;
                            precise float _1308 = _1199 * _1304;
                            float _1312 = ((_1199 == 0.0f) || (_1304 == 0.0f)) ? 0.0f : _1308;
                            float _1315 = float((15u & _900) & 255u);
                            float _1316 = mad((_1302 == 0.0f) ? 0.0f : _1305, _1039, 1.0f);
                            precise float _1317 = _1312 * _1315;
                            bool _1318 = _1312 == 0.0f;
                            precise float _1323 = _1316 * _1312;
                            _1328 = asuint(_1312);
                            _1329 = asuint((_1196 == 0.0f) ? 0.0f : _1208);
                            _1330 = _1297;
                            _1331 = asuint((_1318 || (_1315 == 0.0f)) ? 0.0f : _1317);
                            _1332 = asuint(((_1316 == 0.0f) || _1318) ? 0.0f : _1323);
                        }
                        uint _1333 = 1u + _1113;
                        bool _1336 = int(_1115) <= int(_1333);
                        uint _1511;
                        uint _1512;
                        uint _1513;
                        uint _1514;
                        uint _1515;
                        uint _1516;
                        if ((int(0u) > int(_1333 | _1114)) || (_1336 || ((0.0f == _1041) || _1123)))
                        {
                            _1511 = 0u;
                            _1512 = 0u;
                            _1513 = _1328;
                            _1514 = _1330;
                            _1515 = _1331;
                            _1516 = _1332;
                        }
                        else
                        {
                            precise float _1357 = _1041 - _676;
                            precise float _1359 = 1.0f / ((((925353388u | _677) & 2147483647u) == 0u) ? asfloat(925353388u & _677) : max(9.9999997473787516355514526367188e-06f, _676));
                            precise float _1361 = asfloat(asuint(heap_ByteAddressBuffer(_84).Load<float4>(((min((_83 + 256u), 2147483584u) >> 2u)) * 4u))).w + _1357;
                            float _1362 = abs(_1357);
                            precise float _1363 = _1362 * _1359;
                            bool _1365 = _1359 == 0.0f;
                            float _1367 = ((_1362 == 0.0f) || _1365) ? 0.0f : _1363;
                            float _1370 = abs(_1361);
                            precise float _1371 = _1370 * _1359;
                            float _1374 = ((_1370 == 0.0f) || _1365) ? 0.0f : _1371;
                            uint _1379 = asuint(_1367) | asuint(_1374);
                            float _1383 = ((_1379 & 2147483647u) == 0u) ? asfloat(_1379) : min(_1367, _1374);
                            float _1385 = float(((_898 >> 4u) & 3u) & 255u);
                            float _1387 = asfloat(_1093);
                            precise float _1388 = _1383 * _1387;
                            bool _1389 = _1383 == 0.0f;
                            precise float _1395 = 0.3333333432674407958984375f * _1385;
                            bool _1399 = _823 && _821;
                            uint _1401 = (((_898 >> 6u) == _741) && _1399) ? asuint(saturate((_1389 || (_1387 == 0.0f)) ? 0.0f : _1388)) : 1065353216u;
                            uint _1483;
                            uint _1484;
                            if (_1112 <= 0.0f)
                            {
                                _1483 = _1401;
                                _1484 = _1330;
                            }
                            else
                            {
                                float _1402 = mad(_866.z, 2.0f, -1.0f);
                                float _1403 = mad(_872.z, 2.0f, -1.0f);
                                precise float _1405 = 1.0f - abs(_1402);
                                precise float _1408 = _1405 - abs(_1403);
                                precise float _1409 = (-0.0f) - _1408;
                                float _1415 = saturate(((asuint(_1409) & 2147483647u) == 0u) ? _1409 : max(_1409, _1409));
                                precise float _1417 = (-0.0f) - _1415;
                                precise float _1420 = (((0.0f <= _1403) && _1399) ? _1417 : _1415) + _1403;
                                precise float _1423 = (((0.0f <= _1402) && _1399) ? _1417 : _1415) + _1402;
                                precise float _1424 = _1420 * _1420;
                                float _1427 = rsqrt(mad(_1408, _1408, mad(_1423, _1423, _1424)));
                                precise float _1428 = _1420 * _1427;
                                bool _1430 = _1427 == 0.0f;
                                float _1432 = ((_1420 == 0.0f) || _1430) ? 0.0f : _1428;
                                precise float _1433 = _1423 * _1427;
                                precise float _1437 = _1432 * _722;
                                precise float _1442 = _1427 * _1408;
                                float _1448 = mad((_1430 || (_1408 == 0.0f)) ? 0.0f : _1442, _718, mad(((_1423 == 0.0f) || _1430) ? 0.0f : _1433, _726, ((_1432 == 0.0f) || (_722 == 0.0f)) ? 0.0f : _1437));
                                bool _1449 = 2u > (4294967295u + _741);
                                precise float _1450 = 0.00999999977648258209228515625f - _1142;
                                precise float _1452 = (_1449 ? _1450 : 1.0f) + _1448;
                                float _1453 = _1449 ? _1452 : 1.0f;
                                precise float _1454 = 100.0f * _1453;
                                float _1458 = _1449 ? saturate((_1453 == 0.0f) ? 0.0f : _1454) : 1.0f;
                                uint _1459 = asuint(_1458);
                                uint _1472 = ((0.75f > _1448) && _1399) ? 1065353216u : 0u;
                                _1483 = asuint((((_1401 | _1472) & 2147483647u) == 0u) ? asfloat(_1401 & _1472) : max(asfloat(_1401), asfloat(_1472)));
                                _1484 = asuint(_1449 ? ((((_1330 | _1459) & 2147483647u) == 0u) ? asfloat(_1330 & _1459) : max(asfloat(_1330), _1458)) : 1.0f);
                            }
                            precise float _1485 = 64.0f * _1383;
                            float _1487 = saturate(_1389 ? 0.0f : _1485);
                            precise float _1489 = 1.0f - asfloat(_1483);
                            precise float _1492 = (-0.5f) * _1487;
                            precise float _1495 = _1137 * _1489;
                            float _1499 = ((_1137 == 0.0f) || (_1489 == 0.0f)) ? 0.0f : _1495;
                            _1511 = asuint(_1499);
                            _1512 = asuint((_1385 == 0.0f) ? 0.0f : _1395);
                            _1513 = asuint(mad(_1137, _1489, asfloat(_1328)));
                            _1514 = _1484;
                            _1515 = asuint(mad(_1499, float((15u & _898) & 255u), asfloat(_1331)));
                            _1516 = asuint(mad(mad((_1487 == 0.0f) ? 0.0f : _1492, _1039, 1.0f), _1499, asfloat(_1332)));
                        }
                        uint _1517 = 1u + _1114;
                        bool _1520 = int(_1120) <= int(_1517);
                        uint _1696;
                        uint _1697;
                        uint _1698;
                        uint _1699;
                        uint _1700;
                        uint _1701;
                        uint _1702;
                        if ((int(0u) > int(_1517 | _1113)) || (_1520 || ((0.0f == _1042) || _1122)))
                        {
                            _1696 = 0u;
                            _1697 = 0u;
                            _1698 = _1513;
                            _1699 = _894;
                            _1700 = _1514;
                            _1701 = _1515;
                            _1702 = _1516;
                        }
                        else
                        {
                            precise float _1541 = _1042 - _676;
                            precise float _1542 = 1.0f / ((((925353388u | _677) & 2147483647u) == 0u) ? asfloat(925353388u & _677) : max(9.9999997473787516355514526367188e-06f, _676));
                            precise float _1543 = asfloat(asuint(heap_ByteAddressBuffer(_84).Load<float4>(((min((_83 + 256u), 2147483584u) >> 2u)) * 4u))).w + _1541;
                            float _1544 = abs(_1541);
                            precise float _1545 = _1544 * _1542;
                            bool _1547 = _1542 == 0.0f;
                            float _1549 = ((_1544 == 0.0f) || _1547) ? 0.0f : _1545;
                            float _1552 = abs(_1543);
                            precise float _1553 = _1552 * _1542;
                            float _1556 = ((_1552 == 0.0f) || _1547) ? 0.0f : _1553;
                            uint _1561 = asuint(_1549) | asuint(_1556);
                            float _1565 = ((_1561 & 2147483647u) == 0u) ? asfloat(_1561) : min(_1549, _1556);
                            float _1567 = float(((_894 >> 4u) & 3u) & 255u);
                            float _1570 = asfloat(_1093);
                            precise float _1571 = _1565 * _1570;
                            bool _1572 = _1565 == 0.0f;
                            precise float _1578 = 0.3333333432674407958984375f * _1567;
                            bool _1583 = _823 && _821;
                            uint _1585 = (((_894 >> 6u) == _741) && _1583) ? asuint(saturate((_1572 || (_1570 == 0.0f)) ? 0.0f : _1571)) : 1065353216u;
                            uint _1667;
                            uint _1668;
                            if (_1112 <= 0.0f)
                            {
                                _1667 = _1585;
                                _1668 = _1514;
                            }
                            else
                            {
                                float _1586 = mad(_866.x, 2.0f, -1.0f);
                                float _1587 = mad(_872.x, 2.0f, -1.0f);
                                precise float _1589 = 1.0f - abs(_1586);
                                precise float _1592 = _1589 - abs(_1587);
                                precise float _1593 = (-0.0f) - _1592;
                                float _1599 = saturate(((asuint(_1593) & 2147483647u) == 0u) ? _1593 : max(_1593, _1593));
                                precise float _1601 = (-0.0f) - _1599;
                                precise float _1604 = (((0.0f <= _1587) && _1583) ? _1601 : _1599) + _1587;
                                precise float _1607 = (((0.0f <= _1586) && _1583) ? _1601 : _1599) + _1586;
                                precise float _1608 = _1604 * _1604;
                                float _1611 = rsqrt(mad(_1592, _1592, mad(_1607, _1607, _1608)));
                                precise float _1612 = _1604 * _1611;
                                bool _1614 = _1611 == 0.0f;
                                float _1616 = ((_1604 == 0.0f) || _1614) ? 0.0f : _1612;
                                precise float _1617 = _1607 * _1611;
                                precise float _1621 = _1616 * _722;
                                precise float _1626 = _1611 * _1592;
                                float _1632 = mad((_1614 || (_1592 == 0.0f)) ? 0.0f : _1626, _718, mad(((_1607 == 0.0f) || _1614) ? 0.0f : _1617, _726, ((_1616 == 0.0f) || (_722 == 0.0f)) ? 0.0f : _1621));
                                bool _1633 = 2u > (4294967295u + _741);
                                precise float _1634 = 0.00999999977648258209228515625f - _1142;
                                precise float _1636 = (_1633 ? _1634 : 1.0f) + _1632;
                                float _1637 = _1633 ? _1636 : 1.0f;
                                precise float _1638 = 100.0f * _1637;
                                float _1642 = _1633 ? saturate((_1637 == 0.0f) ? 0.0f : _1638) : 1.0f;
                                uint _1643 = asuint(_1642);
                                uint _1656 = ((0.75f > _1632) && _1583) ? 1065353216u : 0u;
                                _1667 = asuint((((_1585 | _1656) & 2147483647u) == 0u) ? asfloat(_1585 & _1656) : max(asfloat(_1585), asfloat(_1656)));
                                _1668 = asuint(_1633 ? ((((_1514 | _1643) & 2147483647u) == 0u) ? asfloat(_1514 & _1643) : max(asfloat(_1514), _1642)) : 1.0f);
                            }
                            precise float _1669 = 64.0f * _1565;
                            float _1671 = saturate(_1572 ? 0.0f : _1669);
                            precise float _1673 = 1.0f - asfloat(_1667);
                            float _1675 = float((15u & _894) & 255u);
                            precise float _1677 = (-0.5f) * _1671;
                            precise float _1680 = _1132 * _1673;
                            float _1684 = ((_1132 == 0.0f) || (_1673 == 0.0f)) ? 0.0f : _1680;
                            _1696 = asuint(_1684);
                            _1697 = asuint((_1567 == 0.0f) ? 0.0f : _1578);
                            _1698 = asuint(mad(_1132, _1673, asfloat(_1513)));
                            _1699 = asuint(_1675);
                            _1700 = _1668;
                            _1701 = asuint(mad(_1684, _1675, asfloat(_1515)));
                            _1702 = asuint(mad(mad((_1671 == 0.0f) ? 0.0f : _1677, _1039, 1.0f), _1684, asfloat(_1516)));
                        }
                        float _1704 = asfloat(2147483647u & asuint(_845));
                        uint _1881;
                        uint _1882;
                        uint _1883;
                        uint _1884;
                        uint _1885;
                        uint _1886;
                        uint _1887;
                        if ((int(0u) > int(_1333 | _1517)) || ((0.0f == _1704) || (_1520 || _1336)))
                        {
                            _1881 = 0u;
                            _1882 = 0u;
                            _1883 = _1698;
                            _1884 = _1699;
                            _1885 = _1700;
                            _1886 = _1701;
                            _1887 = _1702;
                        }
                        else
                        {
                            precise float _1726 = _1704 - _676;
                            precise float _1728 = 1.0f / ((((925353388u | _677) & 2147483647u) == 0u) ? asfloat(925353388u & _677) : max(9.9999997473787516355514526367188e-06f, _676));
                            precise float _1730 = asfloat(asuint(heap_ByteAddressBuffer(_84).Load<float4>(((min((_83 + 256u), 2147483584u) >> 2u)) * 4u))).w + _1726;
                            float _1731 = abs(_1726);
                            precise float _1732 = _1731 * _1728;
                            bool _1734 = _1728 == 0.0f;
                            float _1736 = ((_1731 == 0.0f) || _1734) ? 0.0f : _1732;
                            float _1739 = abs(_1730);
                            precise float _1740 = _1739 * _1728;
                            float _1743 = ((_1739 == 0.0f) || _1734) ? 0.0f : _1740;
                            uint _1748 = asuint(_1736) | asuint(_1743);
                            float _1752 = ((_1748 & 2147483647u) == 0u) ? asfloat(_1748) : min(_1736, _1743);
                            float _1754 = float(((_896 >> 4u) & 3u) & 255u);
                            float _1756 = asfloat(_1093);
                            precise float _1757 = _1752 * _1756;
                            bool _1758 = _1752 == 0.0f;
                            uint _1763 = asuint(saturate((_1758 || (_1756 == 0.0f)) ? 0.0f : _1757));
                            precise float _1764 = 0.3333333432674407958984375f * _1754;
                            bool _1768 = _823 && _821;
                            uint _1770 = (((_896 >> 6u) == _741) && _1768) ? _1763 : 1065353216u;
                            uint _1852;
                            uint _1853;
                            uint _1854;
                            if (_1112 <= 0.0f)
                            {
                                _1852 = _1770;
                                _1853 = _1763;
                                _1854 = _1700;
                            }
                            else
                            {
                                float _1771 = mad(_866.y, 2.0f, -1.0f);
                                float _1772 = mad(_872.y, 2.0f, -1.0f);
                                precise float _1774 = 1.0f - abs(_1771);
                                precise float _1777 = _1774 - abs(_1772);
                                precise float _1778 = (-0.0f) - _1777;
                                float _1784 = saturate(((asuint(_1778) & 2147483647u) == 0u) ? _1778 : max(_1778, _1778));
                                precise float _1786 = (-0.0f) - _1784;
                                precise float _1789 = (((0.0f <= _1772) && _1768) ? _1786 : _1784) + _1772;
                                precise float _1792 = _1789 * _1789;
                                precise float _1793 = (((0.0f <= _1771) && _1768) ? _1786 : _1784) + _1771;
                                float _1796 = rsqrt(mad(_1777, _1777, mad(_1793, _1793, _1792)));
                                precise float _1797 = _1789 * _1796;
                                bool _1799 = _1796 == 0.0f;
                                float _1801 = ((_1789 == 0.0f) || _1799) ? 0.0f : _1797;
                                precise float _1802 = _1793 * _1796;
                                precise float _1806 = _1796 * _1777;
                                uint _1810 = 4294967295u + _741;
                                precise float _1811 = _1801 * _722;
                                float _1817 = mad((_1799 || (_1777 == 0.0f)) ? 0.0f : _1806, _718, mad(((_1793 == 0.0f) || _1799) ? 0.0f : _1802, _726, ((_1801 == 0.0f) || (_722 == 0.0f)) ? 0.0f : _1811));
                                bool _1818 = 2u > _1810;
                                precise float _1819 = 0.00999999977648258209228515625f - _1142;
                                precise float _1821 = (_1818 ? _1819 : 1.0f) + _1817;
                                float _1822 = _1818 ? _1821 : 1.0f;
                                precise float _1823 = 100.0f * _1822;
                                float _1827 = _1818 ? saturate((_1822 == 0.0f) ? 0.0f : _1823) : 1.0f;
                                uint _1828 = asuint(_1827);
                                uint _1841 = ((0.75f > _1817) && _1768) ? 1065353216u : 0u;
                                _1852 = asuint((((_1770 | _1841) & 2147483647u) == 0u) ? asfloat(_1770 & _1841) : max(asfloat(_1770), asfloat(_1841)));
                                _1853 = _1810;
                                _1854 = asuint(_1818 ? ((((_1700 | _1828) & 2147483647u) == 0u) ? asfloat(_1700 & _1828) : max(asfloat(_1700), _1827)) : 1.0f);
                            }
                            precise float _1855 = 64.0f * _1752;
                            float _1857 = saturate(_1758 ? 0.0f : _1855);
                            precise float _1859 = 1.0f - asfloat(_1852);
                            precise float _1862 = (-0.5f) * _1857;
                            precise float _1865 = _1145 * _1859;
                            float _1869 = ((_1145 == 0.0f) || (_1859 == 0.0f)) ? 0.0f : _1865;
                            _1881 = asuint(_1869);
                            _1882 = asuint((_1754 == 0.0f) ? 0.0f : _1764);
                            _1883 = asuint(mad(_1145, _1859, asfloat(_1698)));
                            _1884 = _1853;
                            _1885 = _1854;
                            _1886 = asuint(mad(_1869, float((15u & _896) & 255u), asfloat(_1701)));
                            _1887 = asuint(mad(mad((_1857 == 0.0f) ? 0.0f : _1862, _1039, 1.0f), _1869, asfloat(_1702)));
                        }
                        float _1888 = asfloat(_1883);
                        bool _1889 = 0.0f < _1888;
                        precise float _1890 = 1.0f / _1888;
                        float _1892 = _1889 ? _1890 : asfloat(_1884);
                        float _1896 = _1889 ? mad(asfloat(_1886), _1892, 0.5f) : 1.4012984643248170709237295832899e-45f;
                        uint _1898 = asuint(_1896);
                        float _1899 = asfloat(_1887);
                        precise float _1900 = _1899 * _1892;
                        bool _1902 = _1892 == 0.0f;
                        float _1905 = _1889 ? (((_1899 == 0.0f) || _1902) ? 0.0f : _1900) : 1.0f;
                        float _1906 = asfloat(_1328);
                        precise float _1907 = _1906 * _1892;
                        float _1911 = _1889 ? (((_1906 == 0.0f) || _1902) ? 0.0f : _1907) : _1906;
                        float _1913 = asfloat(_1511);
                        precise float _1914 = _1913 * _1892;
                        float _1918 = _1889 ? (((_1913 == 0.0f) || _1902) ? 0.0f : _1914) : _1913;
                        float _1920 = asfloat(_1696);
                        precise float _1921 = _1920 * _1892;
                        float _1925 = _1889 ? (((_1920 == 0.0f) || _1902) ? 0.0f : _1921) : _1920;
                        float _1929 = asfloat(_1881);
                        precise float _1930 = _1929 * _1892;
                        float _1934 = _1889 ? (((_1929 == 0.0f) || _1902) ? 0.0f : _1930) : _1929;
                        float _1936 = asfloat(_1885);
                        precise float _1937 = _1905 * _1936;
                        float _1942 = _1889 ? (((_1905 == 0.0f) || (_1936 == 0.0f)) ? 0.0f : _1937) : 1.0f;
                        uint _1945 = _1889 ? (1u + (_1889 ? uint(int(_1896)) : _1898)) : _1898;
                        precise float _1959 = 1.0f / ((((981668463u | _677) & 2147483647u) == 0u) ? asfloat(981668463u & _677) : max(0.001000000047497451305389404296875f, _676));
                        uint _1969 = asuint(table_lists.Load<float>((min((((_115 + 1216u) >> 5u) << 2u), 2147483584u) >> 2u) * 4u));
                        bool _1971 = (_1969 >> 31u) != 0u;
                        float _1990 = asfloat(asuint(heap_ByteAddressBuffer(min((_1971 ? 606783u : _1969), 999999u)).Load<float>((min((_1971 ? (_1969 << 4u) : asuint(view_shifts.Load<float>((min((min(_1969, 2097151u) << 2u), 2147483584u) >> 2u) * 4u))), 2147483584u) >> 2u) * 4u)));
                        uint _2001 = min(asuint(table_lists.Load<float>((min((((_52 + 288u) >> 5u) << 2u), 2147483584u) >> 2u) * 4u)), 999999u);
                        float4 _2007 = heap_Texture2D_float4(_2001).GatherRed(_31, float2(_811, _816));
                        float4 _2017 = heap_Texture2D_float4(_2001).GatherGreen(_31, float2(_811, _816));
                        float4 _2027 = heap_Texture2D_float4(_2001).GatherBlue(_31, float2(_811, _816));
                        uint _2046 = min(asuint(table_lists.Load<float>((min((((_52 + 224u) >> 5u) << 2u), 2147483584u) >> 2u) * 4u)), 999999u);
                        float4 _2051 = heap_Texture2D_float4(_2046).GatherGreen(_31, float2(_292, _298));
                        uint _2058 = min((_83 + 512u), 2147483584u) >> 2u;
                        float3 _2068 = asfloat(asuint(heap_ByteAddressBuffer(_84).Load<float4>((_2058) * 4u).xyz));
                        float _2074 = frac(mad(_2068.x, _292, -0.5f));
                        float _2076 = (_2074 >= 1.0f) ? 0.999999940395355224609375f : _2074;
                        float _2077 = frac(mad(_2068.y, _298, -0.5f));
                        float _2079 = (_2077 >= 1.0f) ? 0.999999940395355224609375f : _2077;
                        precise float _2080 = 1.0f - _2076;
                        precise float _2081 = 1.0f - _2079;
                        bool _2082 = _823 && _821;
                        bool _2083 = (0.0f < _1918) && _2082;
                        bool _2086 = (0.0f < _1911) && _2082;
                        precise float _2088 = _2051.x - _676;
                        precise float _2089 = _2051.y - _676;
                        float _2090 = asfloat(_2083 ? asuint(_2007.z) : 0u);
                        precise float _2091 = _2090 * _1918;
                        bool _2093 = _1918 == 0.0f;
                        float _2096 = asfloat(_2083 ? asuint(_2017.z) : 0u);
                        precise float _2097 = _2096 * _1918;
                        float _2102 = abs(_2088);
                        precise float _2103 = _2102 * _1959;
                        bool _2105 = _1959 == 0.0f;
                        precise float _2109 = _2051.z - _676;
                        float _2110 = abs(_2089);
                        precise float _2111 = _2110 * _1959;
                        precise float _2115 = _2051.w - _676;
                        float _2120 = abs(_2109);
                        precise float _2121 = _2120 * _1959;
                        float _2126 = abs(_2115);
                        precise float _2127 = _2126 * _1959;
                        float _2136 = asfloat(_2083 ? asuint(_2027.z) : 0u);
                        precise float _2137 = _2136 * _1918;
                        bool _2141 = (0.0f < _1934) && _2082;
                        float _2151 = asfloat(((0.0500000007450580596923828125f > (((_2102 == 0.0f) || _2105) ? 0.0f : _2103)) && _2082) ? 1065353216u : 0u);
                        precise float _2152 = _2079 * _2151;
                        bool _2153 = _2079 == 0.0f;
                        float _2156 = (_2153 || (_2151 == 0.0f)) ? 0.0f : _2152;
                        float _2157 = asfloat(((0.0500000007450580596923828125f > (((_2110 == 0.0f) || _2105) ? 0.0f : _2111)) && _2082) ? 1065353216u : 0u);
                        precise float _2158 = _2076 * _2157;
                        bool _2159 = _2076 == 0.0f;
                        float _2162 = (_2159 || (_2157 == 0.0f)) ? 0.0f : _2158;
                        bool _2168 = (0.0f < _1925) && _2082;
                        float _2171 = asfloat(((0.0500000007450580596923828125f > (((_2120 == 0.0f) || _2105) ? 0.0f : _2121)) && _2082) ? 1065353216u : 0u);
                        precise float _2172 = _2076 * _2171;
                        float _2175 = (_2159 || (_2171 == 0.0f)) ? 0.0f : _2172;
                        precise float _2178 = _2162 * _2079;
                        float _2181 = ((_2162 == 0.0f) || _2153) ? 0.0f : _2178;
                        float _2183 = mad(asfloat(_2168 ? asuint(_2017.x) : 0u), _1925, mad(asfloat(_2141 ? asuint(_2017.y) : 0u), _1934, mad(asfloat(_2086 ? asuint(_2017.w) : 0u), _1911, ((_2096 == 0.0f) || _2093) ? 0.0f : _2097)));
                        precise float _2184 = _2156 * _2080;
                        bool _2186 = _2080 == 0.0f;
                        float _2188 = ((_2156 == 0.0f) || _2186) ? 0.0f : _2184;
                        float _2190 = asfloat(((0.0500000007450580596923828125f > (((_2126 == 0.0f) || _2105) ? 0.0f : _2127)) && _2082) ? 1065353216u : 0u);
                        precise float _2191 = _2080 * _2190;
                        float _2194 = (_2186 || (_2190 == 0.0f)) ? 0.0f : _2191;
                        precise float _2198 = _2175 * _2081;
                        bool _2200 = _2081 == 0.0f;
                        float _2202 = ((_2175 == 0.0f) || _2200) ? 0.0f : _2198;
                        precise float _2204 = _2194 * _2081;
                        float _2207 = ((_2194 == 0.0f) || _2200) ? 0.0f : _2204;
                        float _2210 = mad(asfloat(_2168 ? asuint(_2007.x) : 0u), _1925, mad(asfloat(_2141 ? asuint(_2007.y) : 0u), _1934, mad(asfloat(_2086 ? asuint(_2007.w) : 0u), _1911, ((_2090 == 0.0f) || _2093) ? 0.0f : _2091)));
                        float _2212 = mad(asfloat(_2168 ? asuint(_2027.x) : 0u), _1925, mad(asfloat(_2141 ? asuint(_2027.y) : 0u), _1934, mad(asfloat(_2086 ? asuint(_2027.w) : 0u), _1911, ((_2136 == 0.0f) || _2093) ? 0.0f : _2137)));
                        precise float _2215 = _1990 * _2210;
                        bool _2216 = _1990 == 0.0f;
                        float _2219 = (_2216 || (_2210 == 0.0f)) ? 0.0f : _2215;
                        precise float _2221 = _1990 * _2183;
                        float _2224 = (_2216 || (_2183 == 0.0f)) ? 0.0f : _2221;
                        precise float _2226 = _1990 * _2212;
                        float _2229 = (_2216 || (_2212 == 0.0f)) ? 0.0f : _2226;
                        uint _2261;
                        if ((0.0f < _2207) ? false : ((0.0f < _2202) ? false : ((0.0f < _2181) ? false : (!(0.0f < _2188)))))
                        {
                            _2261 = 1065353216u;
                        }
                        else
                        {
                            float4 _2238 = heap_Texture2D_float4(_2046).GatherRed(_31, float2(_292, _298));
                            float _2240 = _2238.y;
                            precise float _2243 = _2188 + _2181;
                            precise float _2244 = _2202 + _2207;
                            precise float _2245 = _2243 + _2244;
                            precise float _2246 = 1.0f / _2245;
                            precise float _2247 = _2240 * _2181;
                            float _2254 = mad(_2238.z, _2202, mad(_2238.w, _2207, mad(_2238.x, _2188, ((_2240 == 0.0f) || (_2181 == 0.0f)) ? 0.0f : _2247)));
                            precise float _2255 = _2254 * _2246;
                            _2261 = asuint(((_2254 == 0.0f) || (_2246 == 0.0f)) ? 0.0f : _2255);
                        }
                        uint _2265 = min((_83 + 176u), 2147483584u) >> 2u;
                        float4 _2273 = asfloat(asuint(heap_ByteAddressBuffer(_84).Load<float4>((_2265) * 4u)));
                        float _2275 = _2273.w;
                        float _2276 = asfloat(_1512);
                        precise float _2277 = _2276 * _1918;
                        bool _2294 = 0.5f > asfloat(_1889 ? 0u : 1065353216u);
                        float _2295 = asfloat(_2261);
                        float _2300 = saturate(((_2261 & 2147483647u) == 0u) ? _2295 : max(_2295, _2295));
                        precise float _2304 = (-1.0f) + _642;
                        precise float _2305 = _2300 * _2300;
                        float _2308 = mad(_2068.z, _2304, 1.0f);
                        precise float _2309 = _2305 * _2305;
                        precise float _2312 = _2273.z - _2275;
                        precise float _2313 = _642 - mad(asfloat(_1697), _1925, mad(asfloat(_1882), _1934, mad(asfloat(_1329), _1911, ((_2276 == 0.0f) || _2093) ? 0.0f : _2277)));
                        precise float _2314 = _2309 * _1942;
                        float _2318 = ((_2309 == 0.0f) || (_1942 == 0.0f)) ? 0.0f : _2314;
                        precise float _2320 = 1.0f / _2312;
                        precise float _2323 = abs(_2313) - _2275;
                        uint _2326 = WaveReadLaneFirst(asuint(_2320));
                        uint _2329 = (_2326 >> 23u) & 255u;
                        bool _2334 = _2329 == 255u;
                        bool _2335 = (_2326 & 8388607u) == 0u;
                        uint _2341 = _2334 ? 9u : ((_2329 == 0u) ? (_2335 ? 6u : 7u) : 8u);
                        float _2358 = asfloat(((((516u >> (((!_2335) && _2334) ? uint((_2326 & 4194304u) != 0u) : (((_2326 >> 31u) != 0u) ? (11u - _2341) : _2341))) & 1u) != 0u) && _2082) ? (_2326 & 2147483647u) : _2326);
                        precise float _2359 = _2358 * _2323;
                        float _2364 = saturate(((_2358 == 0.0f) || (_2323 == 0.0f)) ? 0.0f : _2359);
                        bool _2365 = 2u == _638;
                        precise float _2366 = _2318 * _2364;
                        float _2370 = ((_2318 == 0.0f) || (_2364 == 0.0f)) ? 0.0f : _2366;
                        precise float _2371 = _2370 * _2308;
                        uint _2407;
                        if (_2365 ? false : (!_706))
                        {
                            _2407 = _713;
                        }
                        else
                        {
                            uint _2388 = min((_83 + 400u), 2147483584u) >> 2u;
                            float2 _2395 = asfloat(asuint(heap_ByteAddressBuffer(_84).Load<float4>((_2388) * 4u).xy));
                            precise float _2398 = 1.0f - _712;
                            _2407 = ((_2395.x > 0.0f) && (_2365 ? _2082 : (_823 && (_821 && _706)))) ? asuint(mad(_2395.y, _2398, _712)) : _713;
                        }
                        float3 _2415 = asfloat(asuint(heap_ByteAddressBuffer(_84).Load<float4>(((min((_83 + 480u), 2147483584u) >> 2u)) * 4u).xyz));
                        float _2416 = _2415.z;
                        float _2417 = asfloat(_2407);
                        precise float _2418 = _2416 * _2417;
                        bool _2419 = _2416 == 0.0f;
                        bool _2420 = _2417 == 0.0f;
                        float _2424 = asfloat(((5u != _638) && ((0.0f < asfloat((1u == (1u & (_395 >> 7u))) ? 0u : 1065353216u)) && ((asfloat(asuint(heap_ByteAddressBuffer(_84).Load<float4>(((min((_83 + 208u), 2147483584u) >> 2u)) * 4u))).w > 0.0f) && ((3u != (23u & _450)) && (_2294 && _2082))))) ? asuint(((_2370 == 0.0f) || (_2308 == 0.0f)) ? 0.0f : _2371) : asuint(_1942));
                        precise float _2425 = 16.0f * _2424;
                        float _2429 = _2294 ? ((_2424 == 0.0f) ? 0.0f : _2425) : _2424;
                        precise float _2430 = _2429 * _2417;
                        float _2434 = _2294 ? (((_2429 == 0.0f) || _2420) ? 0.0f : _2430) : _2424;
                        precise float _2435 = _2416 * _2434;
                        float _2439 = _2294 ? ((_2419 || (_2434 == 0.0f)) ? 0.0f : _2435) : _2424;
                        uint _2440 = asuint(_2439);
                        float _2448 = _2294 ? ((((1065353216u | _2440) & 2147483647u) == 0u) ? asfloat(1065353216u & _2440) : max(1.0f, _2439)) : _2424;
                        uint _2451 = _2294 ? uint(int(_2448)) : asuint(_2448);
                        uint _2454 = _2294 ? ((int(_2451) < int(_1945)) ? _2451 : _1945) : 1u;
                        uint _2460 = (_2365 ? (_823 ? (_821 ? true : _706) : _706) : _706) ? asuint(_1107.z) : asuint(_1107.y);
                        precise float _2477 = 1.0f / float(int((int(_2460) < int(_2454)) ? _2460 : _2454));
                        precise float _2488 = 1.0f - _2477;
                        // C3NORT ghost51: the title blends in square roots where the history is on the screen
                        // (_2082); with the flag on, the camera in a room and the pixel's tile a room's, in linear light.
                        bool nort_roots = _2082 && !(nort_linear && nort_room && nort_room_at(float2(_292, _298), _676));
                        // C3NORT ghost57: with the flag on, the camera in a room and the pixel's tile a room's, a young
                        // pixel's new light seeded by its settled neighbours' (nort_seed); the title's new light elsewhere.
                        float3 nort_new = float3(_630, _625, _700);
#ifndef NORT_RESOLVE_TITLE
                        // Young: its frames (_2454: the reset, the trust, one more than the old place's) below its class's
                        // most (_2460, a title constant): a pixel kept at a class's most of 6 or fewer is settled, not held.
                        // Growing or reset: its history reset (_2294 false: N 1), or its frames set by its age (_1945, one
                        // more than the old place's), not held by its trust (_2451, which keeps a pixel young for good:
                        // about a fifth of a room's still pixels in c3nort57play's captures; the seed leaves those alone).
                        uint nort_n = _2454;
                        bool nort_grows = !_2294 || (int(_1945) <= int(_2451));
                        if (nort_linear && nort_room && nort_grows && (int(nort_n) < int(_2460)) && (nort_n <= NORT_SEED_YOUNG) && nort_room_at(float2(_292, _298), _676))
                        {
                            // fx78 seed34fb (flag bit 2; docs/topics/ray-tracing-off.md "The fixes' switch", the trails' rank 2): the
                            // young pixel keeps its own new light as the title gives it and the title's 1/N weight; neither
                            // this frame's mean of its surface (nort_now) nor its neighbours' history (nort_seed) lifts the
                            // floor Jason uncovers above its settled level (a pin switch for the seed, not a fix; the pixel of
                            // no history above likewise). Bit clear: the seed as before (ghost57, settle73).
                            if (nort_flag(2u))
                            {
#if defined(LARP_COUNTS)
                                nort_young = true;
                                nort_seed_skipped = true;
#endif
                            }
                            else
                            {
                                float nort_off;
                                bool nort_had;
                                float nort_far;
                                uint nort_frames = min(asuint(table_lists.Load<float>((min((((_52 + 128u) >> 5u) << 2u), 2147483584u) >> 2u) * 4u)), 999999u);
                                // settle73: its new light is this frame's mean of its surface; the seed is held near it.
                                uint nort_places;
                                uint4 nort_views = nort_now_views(_52, _115);
                                nort_new = nort_now(nort_new, uint2(_55, _57), float2(_105, _106), _676, _425, _501, _590, nort_views.x, nort_views.y, nort_views.z, nort_views.w, nort_places);
                                float nort_band = (nort_places >= NORT_NOW_LEAST) ? NORT_NOW_BAND : 0.0f;
                                // C3NORT trail79 (flag bit 6, trail34fb; docs/topics/ray-tracing-off.md "The fixes'
                                // switch"): the title refused this pixel's history (another class there, or none) or
                                // keeps a few frames of its own; the seed stood in for it with its neighbours' history,
                                // 1 - (k + 1) / 30 of what is stored at k frames and half at 15, old light that fades
                                // over about a second. With the bit no history but its own: this frame's mean of its
                                // surface (nort_now) at the title's 1/N. Bit clear: the seed as before (ghost57).
                                if (nort_flag(NORT_FLAG_TRAIL34FB))
                                {
                                    nort_off = 0.0f;
                                    nort_had = false;
#if defined(LARP_COUNTS)
                                    nort_trail_unseeded = ((nort_day >= NORT_SEED_LEAST_DAY) && (nort_day <= 1.0f)) ? 1.0f : 0.0f;
#endif
                                }
                                else
                                {
                                    nort_new = nort_seed(nort_new, float2(_797, _799), _676, float2(_105, _106), _2001, nort_frames, nort_flag, _1990, nort_day, nort_n, _2460, _741, nort_band, nort_off, nort_had, nort_far);
                                }
#if defined(LARP_COUNTS)
                                nort_young = true;
                                nort_seeded = nort_had;
                                nort_seed_off = nort_had ? nort_sane(nort_off) : 0.0f;
                                nort_unsettled = 1.0f;
                                nort_now_taken = (nort_places >= NORT_NOW_LEAST) ? 1.0f : 0.0f;
#endif
                            }
                        }
#endif
#ifdef C3HUNT_RESOLVE_PIN
                        precise float pin_original = _2488;
                        if (pin_meter)
                        {
                            bool valid = _2294 && _2082 && (_2488 > 0.0f) && (_2488 < 1.0f);
                            bool capped = int(_2454) >= int(_2460);
                            if (pin_roi != 0u)
                                pin_add(pin_roi, 32u, uint4(uint(!valid), uint(valid && capped),
                                    uint(valid && !capped && nort_grows), uint(valid && !capped && !nort_grows)));
                            float2 motion = (float2(_797, _799) - float2(_292, _298)) * float2(_105, _106);
                            // C3HUNT: _1942 is depth/normal reprojection confidence.
                            // _2454 also accounts for the title's age and material limits.
                            pin_accept = valid && !pin_hold && !nort_roots && nort_day >= NORT_SEED_LEAST_DAY
                                && _1942 >= 0.999f && _2454 >= 4u && all(abs(motion) <= 0.125f);
                            _2488 = pin_weight(pin_roi, 64u, pin_accept, (pin_mode & 2u) != 0u,
                                pin_original, nort_new, float3(_2219, _2224, _2229));
                        }
#endif
                        uint nort_new_r = asuint(nort_new.x);
                        uint nort_new_g = asuint(nort_new.y);
                        uint nort_new_b = asuint(nort_new.z);
                        float _2491 = asfloat(((1.0f < nort_new.x) && nort_roots) ? asuint(sqrt(nort_new.x)) : nort_new_r);
                        precise float _2492 = asfloat(((1.0f < _2219) && nort_roots) ? asuint(sqrt(_2219)) : asuint(_2219)) - _2491;
                        float _2496 = mad(_2492, _2488, _2491);
                        float _2499 = asfloat(((1.0f < nort_new.y) && nort_roots) ? asuint(sqrt(nort_new.y)) : nort_new_g);
                        precise float _2500 = asfloat(((1.0f < _2224) && nort_roots) ? asuint(sqrt(_2224)) : asuint(_2224)) - _2499;
                        float _2504 = mad(_2500, _2488, _2499);
                        float _2507 = asfloat(((1.0f < nort_new.z) && nort_roots) ? asuint(sqrt(nort_new.z)) : nort_new_b);
                        precise float _2508 = asfloat(((1.0f < _2229) && nort_roots) ? asuint(sqrt(_2229)) : asuint(_2229)) - _2507;
                        precise float _2509 = _2496 * _2496;
                        precise float _2511 = _2504 * _2504;
                        float _2513 = mad(_2508, _2488, _2507);
                        precise float _2518 = 0.0f - ((((_1058 | _1061) & 2147483647u) == 0u) ? asfloat(_1058 & _1061) : max(_1057, _1059));
                        precise float _2520 = _2513 * _2513;
                        _4356 = asuint(_1911);
                        _4357 = ((1.0f < _2513) && nort_roots) ? asuint(_2520) : asuint(_2513);
                        _4358 = ((1.0f < _2504) && nort_roots) ? asuint(_2511) : asuint(_2504);
                        _4359 = ((1.0f < _2496) && nort_roots) ? asuint(_2509) : asuint(_2496);
                        _4360 = asuint(_1918);
                        _4361 = asuint(_1925);
                        _4362 = asuint(_1934);
#ifdef C3HUNT_RESOLVE_PIN
                        _4363 = asuint(pin_original);
#else
                        _4363 = asuint(_2488);
#endif
                        _4364 = asuint((_2419 || _2420) ? 0.0f : _2418);
                        _4365 = _2454;
                        _4366 = asuint(_2518);
                    }
                    _2538 = _4356;
                    _2539 = _4357;
                    _2540 = _4358;
                    _2541 = _4359;
                    _2542 = _4360;
                    _2543 = _4361;
                    _2544 = _4362;
                    _2545 = _4363;
                    _2546 = _4364;
                    _2547 = _4365;
                    _2548 = _4366;
                }
                float _2549 = asfloat(_2539);
                precise float _2550 = _433 * _2549;
                bool _2551 = _433 == 0.0f;
                float _2554 = (_2551 || (_2549 == 0.0f)) ? 0.0f : _2550;
                uint _2555 = asuint(_2554);
                float _2556 = asfloat(_2540);
                precise float _2557 = _433 * _2556;
                float _2560 = (_2551 || (_2556 == 0.0f)) ? 0.0f : _2557;
                uint _2561 = asuint(_2560);
                float _2562 = asfloat(_2541);
                precise float _2563 = _433 * _2562;
                float _2566 = (_2551 || (_2562 == 0.0f)) ? 0.0f : _2563;
                uint _2567 = asuint(_2566);
                uint _2584 = asuint(heap_Texture2D_float4(min(asuint(table_lists.Load<float>((min((((_52 + 256u) >> 5u) << 2u), 2147483584u) >> 2u) * 4u)), 999999u)).Load(int3(uint2(_55, _57), 0u)).y);
                bool _2587 = 1u == (1u & (_2584 >> 2u));
                uint _2682;
                uint _2683;
                uint _2684;
                uint _2685;
                uint _2686;
                if (asuint(_769.w) == 0u)
                {
                    _2682 = _2567;
                    _2683 = _2561;
                    _2684 = _2555;
                    _2685 = 0u;
                    _2686 = asuint(table_lists.Load<float>((min((((_52 + 704u) >> 5u) << 2u), 2147483584u) >> 2u) * 4u));
                }
                else
                {
                    float _2588 = min(_2566, 0.0f);
                    float _2597 = ((_2567 & 2147483647u) > 2139095040u) ? min(_2588, 65408.0f) : max(_2588, min(max(_2566, 0.0f), 65408.0f));
                    uint _2598 = asuint(_2597);
                    float _2599 = min(_2560, 0.0f);
                    float _2606 = ((_2561 & 2147483647u) > 2139095040u) ? min(_2599, 65408.0f) : max(_2599, min(max(_2560, 0.0f), 65408.0f));
                    uint _2607 = asuint(_2606);
                    float _2608 = min(_2554, 0.0f);
                    float _2615 = ((_2555 & 2147483647u) > 2139095040u) ? min(_2608, 65408.0f) : max(_2608, min(max(_2554, 0.0f), 65408.0f));
                    uint _2616 = asuint(_2615);
                    float _2625 = (((931135488u | _2598) & 2147483647u) == 0u) ? asfloat(931135488u & _2598) : max(1.52587890625e-05f, _2597);
                    uint _2627 = asuint(_2625);
                    float _2633 = (((_2627 | _2607) & 2147483647u) == 0u) ? asfloat(_2627 & _2607) : max(_2625, _2606);
                    uint _2634 = asuint(_2633);
                    uint _2645 = 2139095040u & (125845504u + asuint((((_2634 | _2616) & 2147483647u) == 0u) ? asfloat(_2634 & _2616) : max(_2633, _2615)));
                    float _2646 = asfloat(_2645);
                    precise float _2647 = _2646 + _2606;
                    precise float _2649 = _2646 + _2597;
                    precise float _2651 = _2646 + _2615;
                    uint _2663 = (((asuint(_2651) << 18u) | ((_2645 << 4u) + 268435456u)) | (asuint(_2647) << 9u)) | (511u & asuint(_2649));
                    _2682 = _2663;
                    _2683 = _2663;
                    _2684 = _2663;
                    _2685 = _2663;
                    _2686 = asuint(table_lists.Load<float>((min((((_52 + 736u) >> 5u) << 2u), 2147483584u) >> 2u) * 4u));
                }
                uint _2690 = min((_83 + 336u), 2147483584u) >> 2u;
                float3 _2700 = asfloat(asuint(heap_ByteAddressBuffer(_84).Load<float4>((_2690) * 4u).xyz));
                uint _2707 = min((_83 + 352u), 2147483584u) >> 2u;
                float3 _2717 = asfloat(asuint(heap_ByteAddressBuffer(_84).Load<float4>((_2707) * 4u).xyz));
                uint _2724 = min((_83 + 368u), 2147483584u) >> 2u;
                float3 _2734 = asfloat(asuint(heap_ByteAddressBuffer(_84).Load<float4>((_2724) * 4u).xyz));
                float _2738 = mad(_799, -2.0f, 1.0f);
                heap_RWTexture2D_float4(min(_2686, 999999u))[uint2(_55, _57)] = float4(asfloat(_2682), asfloat(_2683), asfloat(_2684), asfloat(_2685));
                float _2748 = mad(_797, 2.0f, -1.0f);
                precise float _2749 = _691 * _691;
                precise float _2752 = abs(_722) + abs(_726);
                precise float _2753 = 0.4285714626312255859375f * _634;
                precise float _2758 = _2752 + abs(_718);
                precise float _2761 = 1.0f / _2758;
                float _2766 = mad(_2717.x, _2748, mad(_2717.y, _2738, _2717.z));
                float _2767 = mad(_2700.x, _2748, mad(_2700.y, _2738, _2700.z));
                float _2768 = mad(_2734.x, _2748, mad(_2734.y, _2738, _2734.z));
                precise float _2769 = _722 * _2761;
                bool _2771 = _2761 == 0.0f;
                float _2774 = asfloat(_2548);
                precise float _2775 = _2774 * _2766;
                bool _2776 = _2774 == 0.0f;
                float _2779 = (_2776 || (_2766 == 0.0f)) ? 0.0f : _2775;
                precise float _2780 = _2774 * _2767;
                float _2783 = (_2776 || (_2767 == 0.0f)) ? 0.0f : _2780;
                precise float _2784 = _2774 * _2768;
                float _2787 = (_2776 || (_2768 == 0.0f)) ? 0.0f : _2784;
                float _2788 = rsqrt(mad(_696, _696, mad(_705, _705, _2749)));
                precise float _2789 = _2779 * _2779;
                precise float _2790 = (-0.0f) - _2761;
                precise float _2791 = _718 * _2790;
                float _2796 = saturate(((_718 == 0.0f) || (_2790 == 0.0f)) ? 0.0f : _2791);
                precise float _2799 = _2788 * _705;
                bool _2800 = _2788 == 0.0f;
                float _2803 = (_2800 || (_705 == 0.0f)) ? 0.0f : _2799;
                precise float _2804 = (-0.0f) - _691;
                precise float _2805 = _2788 * _2804;
                precise float _2810 = _2788 * _696;
                precise float _2814 = (-0.0f) - _2796;
                float _2816 = rsqrt(mad(_2787, _2787, mad(_2783, _2783, _2789)));
                precise float _2818 = _2816 * _2779;
                bool _2819 = _2816 == 0.0f;
                float _2822 = (_2819 || (_2779 == 0.0f)) ? 0.0f : _2818;
                precise float _2823 = _2816 * _2783;
                precise float _2827 = _2816 * _2787;
                precise float _2833 = _2803 * _2822;
                precise float _2838 = _726 * _2761;
                float _2842 = asfloat(_2587 ? 3212836864u : 1065353216u);
                precise float _2843 = _2842 * _676;
                precise float _2847 = (-0.0f) - (((_2803 == 0.0f) || (_2822 == 0.0f)) ? 0.0f : _2833);
                precise float _2853 = (-0.0f) - ((_2800 || (_696 == 0.0f)) ? 0.0f : _2810);
                precise float _2858 = (-0.99500000476837158203125f) + mad(_2853, (_2819 || (_2787 == 0.0f)) ? 0.0f : _2827, mad((_2800 || (_2804 == 0.0f)) ? 0.0f : _2805, (_2819 || (_2783 == 0.0f)) ? 0.0f : _2823, _2847));
                precise float _2861 = 200.0001983642578125f * _2858;
                float _2865 = saturate((_2858 == 0.0f) ? 0.0f : _2861);
                heap_RWTexture2D_float4(min(asuint(table_lists.Load<float>((min((((_52 + 512u) >> 5u) << 2u), 2147483584u) >> 2u) * 4u)), 999999u))[uint2(_55, _57)] = (((_2842 == 0.0f) || _689) ? 0.0f : _2843).xxxx;
                heap_RWTexture2D_float4(min(asuint(table_lists.Load<float>((min((((_52 + 576u) >> 5u) << 2u), 2147483584u) >> 2u) * 4u)), 999999u))[uint2(_55, _57)] = float4(mad(mad(_726, _2761, (0.0f <= (((_726 == 0.0f) || _2771) ? 0.0f : _2838)) ? _2796 : _2814), 0.5f, 0.5f), mad(mad(_722, _2761, (0.0f <= (((_722 == 0.0f) || _2771) ? 0.0f : _2769)) ? _2796 : _2814), 0.5f, 0.5f), 0.0f, 0.0f);
                heap_RWTexture2D_float4(min(asuint(table_lists.Load<float>((min((((_52 + 544u) >> 5u) << 2u), 2147483584u) >> 2u) * 4u)), 999999u))[uint2(_55, _57)] = asfloat(((_741 << 6u) | (uint(_641 ? 0.0f : _2753) << 4u)) | ((int(15u) < int(_2547)) ? 15u : _2547)).xxxx;
                if (_2587)
                {
                    float4 _2925 = heap_Texture2D_float4(min(asuint(table_lists.Load<float>((min((((_52 + 352u) >> 5u) << 2u), 2147483584u) >> 2u) * 4u)), 999999u)).Load(int3(uint2(_55, _57), 0u));
                    float _2927 = _2925.x;
                    float _2928 = _2925.y;
                    float _2929 = _2925.z;
                    float4 _2943 = heap_Texture2D_float4(min(asuint(table_lists.Load<float>((min((((_115 + 2560u) >> 5u) << 2u), 2147483584u) >> 2u) * 4u)), 999999u)).Load(int3(uint2(0u, 0u), 0u));
                    float _2945 = _2943.x;
                    uint _2955 = asuint(table_lists.Load<float>((min((((_115 + 3840u) >> 5u) << 2u), 2147483584u) >> 2u) * 4u));
                    bool _2957 = (_2955 >> 31u) != 0u;
                    uint _2960 = _2957 ? (_2955 << 4u) : 0u;
                    uint _2961 = min((_2957 ? 606783u : _2955), 999999u);
                    float _2970 = asfloat(asuint(heap_ByteAddressBuffer(_2961).Load<float>((min((_2960 + 144u), 2147483584u) >> 2u) * 4u)));
                    precise float _2971 = _425 * _2928;
                    float _2974 = (_622 || (_2928 == 0.0f)) ? 0.0f : _2971;
                    precise float _2975 = _425 * _2927;
                    float _2978 = (_622 || (_2927 == 0.0f)) ? 0.0f : _2975;
                    precise float _2979 = _425 * _2929;
                    float _2982 = (_622 || (_2929 == 0.0f)) ? 0.0f : _2979;
                    precise float _2983 = _2970 * _2945;
                    float _2987 = ((_2970 == 0.0f) || (_2945 == 0.0f)) ? 0.0f : _2983;
                    precise float _2988 = 0.7153999805450439453125f * _2974;
                    bool _2990 = _2974 == 0.0f;
                    precise float _2997 = 1.0f / mad(_2987, mad(0.07209999859333038330078125f, _2982, mad(0.2125000059604644775390625f, _2978, _2990 ? 0.0f : _2988)), 1.0f);
                    precise float _2998 = _2997 * _2974;
                    bool _2999 = _2997 == 0.0f;
                    float _3001 = (_2999 || _2990) ? 0.0f : _2998;
                    precise float _3003 = _2997 * _2978;
                    float _3006 = (_2999 || (_2978 == 0.0f)) ? 0.0f : _3003;
                    precise float _3008 = _2997 * _2982;
                    float _3011 = (_2999 || (_2982 == 0.0f)) ? 0.0f : _3008;
                    float _3013 = asfloat(_2545);
                    uint _3187;
                    uint _3188;
                    uint _3189;
#ifdef C3HUNT_RESOLVE_PIN
                    float3 pin_old = 0.0f.xxx;
                    bool pin_gloss_ok = false;
#endif
                    if (0.0f < _3013)
                    {
                        float _3015 = asfloat(_2538);
                        bool _3016 = 0.0f < _3015;
                        uint _3027 = min(asuint(table_lists.Load<float>((min((((_52 + 160u) >> 5u) << 2u), 2147483584u) >> 2u) * 4u)), 999999u);
                        float4 _3033 = heap_Texture2D_float4(_3027).GatherRed(_31, float2(_811, _816));
                        float4 _3043 = heap_Texture2D_float4(_3027).GatherGreen(_31, float2(_811, _816));
                        float4 _3053 = heap_Texture2D_float4(_3027).GatherBlue(_31, float2(_811, _816));
                        float _3062 = asfloat(_2542);
                        bool _3063 = 0.0f < _3062;
                        float _3064 = asfloat(_2544);
                        bool _3065 = 0.0f < _3064;
                        float _3066 = asfloat(_2543);
                        bool _3067 = 0.0f < _3066;
                        float _3073 = asfloat(_3063 ? asuint(_3033.z) : 0u);
                        precise float _3074 = _3073 * _3062;
                        bool _3076 = _3062 == 0.0f;
                        float _3079 = asfloat(_3063 ? asuint(_3043.z) : 0u);
                        precise float _3080 = _3079 * _3062;
                        uint _3093 = asuint(table_lists.Load<float>((min((((_115 + 1216u) >> 5u) << 2u), 2147483584u) >> 2u) * 4u));
                        bool _3095 = (_3093 >> 31u) != 0u;
                        float _3114 = asfloat(asuint(heap_ByteAddressBuffer(min((_3095 ? 606783u : _3093), 999999u)).Load<float>((min((_3095 ? (_3093 << 4u) : asuint(view_shifts.Load<float>((min((min(_3093, 2097151u) << 2u), 2147483584u) >> 2u) * 4u))), 2147483584u) >> 2u) * 4u)));
                        float _3125 = asfloat(_3063 ? asuint(_3053.z) : 0u);
                        precise float _3126 = _3125 * _3062;
                        float _3134 = asfloat(_2546);
                        precise float _3135 = _3013 * _3134;
                        float _3139 = ((_3013 == 0.0f) || (_3134 == 0.0f)) ? 0.0f : _3135;
                        float _3143 = mad(asfloat(_3067 ? asuint(_3043.x) : 0u), _3066, mad(asfloat(_3065 ? asuint(_3043.y) : 0u), _3064, mad(asfloat(_3016 ? asuint(_3043.w) : 0u), _3015, ((_3079 == 0.0f) || _3076) ? 0.0f : _3080)));
                        float _3145 = mad(asfloat(_3067 ? asuint(_3033.x) : 0u), _3066, mad(asfloat(_3065 ? asuint(_3033.y) : 0u), _3064, mad(asfloat(_3016 ? asuint(_3033.w) : 0u), _3015, ((_3073 == 0.0f) || _3076) ? 0.0f : _3074)));
                        precise float _3146 = _3139 * _2865;
                        float _3150 = ((_3139 == 0.0f) || (_2865 == 0.0f)) ? 0.0f : _3146;
                        precise float _3153 = _3114 * _3143;
                        bool _3154 = _3114 == 0.0f;
                        float _3157 = (_3154 || (_3143 == 0.0f)) ? 0.0f : _3153;
                        precise float _3158 = _3114 * _3145;
                        float _3161 = (_3154 || (_3145 == 0.0f)) ? 0.0f : _3158;
                        float _3163 = mad(asfloat(_3067 ? asuint(_3053.x) : 0u), _3066, mad(asfloat(_3065 ? asuint(_3053.y) : 0u), _3064, mad(asfloat(_3016 ? asuint(_3053.w) : 0u), _3015, ((_3125 == 0.0f) || _3076) ? 0.0f : _3126)));
                        precise float _3164 = _3114 * _3163;
                        float _3167 = (_3154 || (_3163 == 0.0f)) ? 0.0f : _3164;
                        precise float _3168 = 0.7153999805450439453125f * _3157;
                        precise float _3174 = 1.0f / mad(mad(0.07209999859333038330078125f, _3167, mad(0.2125000059604644775390625f, _3161, (_3157 == 0.0f) ? 0.0f : _3168)), _2987, 1.0f);
                        precise float _3175 = (-0.0f) - _3006;
                        precise float _3177 = (-0.0f) - _3001;
                        precise float _3179 = (-0.0f) - _3011;
#ifdef C3HUNT_RESOLVE_PIN
                        // Decoded with the title's previous exposure, before compression.
                        pin_old = float3(_3161, _3157, _3167);
                        // C3HUNT: the wide lobe only. _395's low nibble is rough4,
                        // 12/15 at the other resolve's HOLD_ROUGH threshold (0.8).
                        // Keep the title's full response on the smoother surfaces.
                        pin_gloss_ok = pin_accept && (_395 & 15u) >= 12u
                            && _2865 >= 0.999f && _3150 > 0.0f && _3150 < 1.0f;
#endif
                        _3187 = asuint(mad(mad(_3167, _3174, _3179), _3150, _3011));
                        _3188 = asuint(mad(mad(_3157, _3174, _3177), _3150, _3001));
                        _3189 = asuint(mad(mad(_3161, _3174, _3175), _3150, _3006));
                    }
                    else
                    {
                        _3187 = asuint(_3011);
                        _3188 = asuint(_3001);
                        _3189 = asuint(_3006);
                    }
                    float _3190 = asfloat(_3188);
                    precise float _3191 = 0.7153999805450439453125f * _3190;
                    bool _3192 = _3190 == 0.0f;
                    float _3201 = asfloat(_3189);
                    float _3203 = asfloat(_3187);
                    precise float _3205 = (-0.0f) - mad(0.07209999859333038330078125f, _3203, mad(0.2125000059604644775390625f, _3201, _3192 ? 0.0f : _3191));
                    precise float _3207 = 1.0f / mad(_3205, _2987, 1.0f);
                    precise float _3209 = _3207 * _3201;
                    bool _3210 = _3207 == 0.0f;
                    float _3213 = (_3210 || (_3201 == 0.0f)) ? 0.0f : _3209;
                    precise float _3214 = _3207 * _3190;
                    float _3216 = (_3210 || _3192) ? 0.0f : _3214;
                    precise float _3217 = _3207 * _3203;
                    float _3220 = (_3210 || (_3203 == 0.0f)) ? 0.0f : _3217;
#ifdef C3HUNT_RESOLVE_PIN
                    if (pin_meter)
                    {
                        float3 result = pin_gloss(pin_roi, pin_gloss_ok, (pin_mode & 4u) != 0u,
                            float3(_3213, _3216, _3220), pin_old);
                        _3213 = result.x;
                        _3216 = result.y;
                        _3220 = result.z;
                    }
#endif
                    precise float _3221 = _433 * _3213;
                    float _3224 = (_2551 || (_3213 == 0.0f)) ? 0.0f : _3221;
                    precise float _3226 = _433 * _3216;
                    float _3229 = (_2551 || (_3216 == 0.0f)) ? 0.0f : _3226;
                    precise float _3231 = _433 * _3220;
                    float _3234 = (_2551 || (_3220 == 0.0f)) ? 0.0f : _3231;
                    if (asuint(heap_ByteAddressBuffer(_2961).Load<float>((min((_2960 + 672u), 2147483584u) >> 2u) * 4u)) == 0u)
                    {
                        heap_RWTexture2D_float4(min(asuint(table_lists.Load<float>((min((((_52 + 800u) >> 5u) << 2u), 2147483584u) >> 2u) * 4u)), 999999u))[uint2(_55, _57)] = float4(_3224, _3229, _3234, 0.0f);
                    }
                    else
                    {
                        float _3236 = min(_3224, 0.0f);
                        float _3243 = ((asuint(_3224) & 2147483647u) > 2139095040u) ? min(_3236, 65408.0f) : max(_3236, min(max(_3224, 0.0f), 65408.0f));
                        uint _3244 = asuint(_3243);
                        float _3245 = min(_3229, 0.0f);
                        float _3252 = ((asuint(_3229) & 2147483647u) > 2139095040u) ? min(_3245, 65408.0f) : max(_3245, min(max(_3229, 0.0f), 65408.0f));
                        uint _3253 = asuint(_3252);
                        float _3254 = min(_3234, 0.0f);
                        float _3261 = ((asuint(_3234) & 2147483647u) > 2139095040u) ? min(_3254, 65408.0f) : max(_3254, min(max(_3234, 0.0f), 65408.0f));
                        uint _3262 = asuint(_3261);
                        float _3269 = (((931135488u | _3244) & 2147483647u) == 0u) ? asfloat(931135488u & _3244) : max(1.52587890625e-05f, _3243);
                        uint _3271 = asuint(_3269);
                        float _3277 = (((_3271 | _3253) & 2147483647u) == 0u) ? asfloat(_3271 & _3253) : max(_3269, _3252);
                        uint _3278 = asuint(_3277);
                        uint _3288 = 2139095040u & (125845504u + asuint((((_3278 | _3262) & 2147483647u) == 0u) ? asfloat(_3278 & _3262) : max(_3277, _3261)));
                        float _3289 = asfloat(_3288);
                        precise float _3290 = _3289 + _3252;
                        precise float _3292 = _3289 + _3243;
                        precise float _3294 = _3289 + _3261;
                        heap_RWTexture2D_float4(min(asuint(table_lists.Load<float>((min((((_52 + 608u) >> 5u) << 2u), 2147483584u) >> 2u) * 4u)), 999999u))[uint2(_55, _57)] = asfloat((((asuint(_3294) << 18u) | ((_3288 << 4u) + 268435456u)) | (asuint(_3290) << 9u)) | (511u & asuint(_3292))).xxxx;
                    }
                    heap_RWTexture2D_float4(min(asuint(table_lists.Load<float>((min((((_52 + 768u) >> 5u) << 2u), 2147483584u) >> 2u) * 4u)), 999999u))[uint2(_55, _57)] = float4(_3224, _3229, _3234, 0.0f);
                }
                bool _3351 = 0u == (8u & _2584);
                uint _3450;
                uint _3451;
                uint _3452;
                uint _3453;
                if (_3351)
                {
                    uint _3360 = asuint(table_lists.Load<float>((min((((_115 + 3840u) >> 5u) << 2u), 2147483584u) >> 2u) * 4u));
                    bool _3362 = (_3360 >> 31u) != 0u;
                    uint _4352;
                    uint _4353;
                    uint _4354;
                    uint _4355;
                    if (asuint(heap_ByteAddressBuffer(min((_3362 ? 606783u : _3360), 999999u)).Load<float>((min(((_3362 ? (_3360 << 4u) : 0u) + 672u), 2147483584u) >> 2u) * 4u)) == 0u)
                    {
                        heap_RWTexture2D_float4(min(asuint(table_lists.Load<float>((min((((_52 + 672u) >> 5u) << 2u), 2147483584u) >> 2u) * 4u)), 999999u))[uint2(_55, _57)] = 0.0f.xxxx;
                        _4352 = 0u;
                        _4353 = 0u;
                        _4354 = 0u;
                        _4355 = 0u;
                    }
                    else
                    {
                        float _3380 = max(min(0.0f, 0.0f), min(max(0.0f, 0.0f), 65408.0f));
                        uint _3381 = asuint(_3380);
                        float _3388 = (((931135488u | _3381) & 2147483647u) == 0u) ? asfloat(931135488u & _3381) : max(1.52587890625e-05f, _3380);
                        uint _3390 = asuint(_3388);
                        float _3396 = (((_3390 | _3381) & 2147483647u) == 0u) ? asfloat(_3390 & _3381) : max(_3388, _3380);
                        uint _3397 = asuint(_3396);
                        uint _3408 = (WaveReadLaneFirst(asuint((((_3381 | _3397) & 2147483647u) == 0u) ? asfloat(_3381 & _3397) : max(_3380, _3396))) + 125845504u) & 2139095040u;
                        precise float _3410 = asfloat(_3408) + _3380;
                        uint _3414 = WaveReadLaneFirst(asuint(_3410));
                        uint _3420 = (((_3414 << 18u) | ((_3408 << 4u) + 268435456u)) | (_3414 << 9u)) | (_3414 & 511u);
                        heap_RWTexture2D_float4(min(asuint(table_lists.Load<float>((min((((_52 + 640u) >> 5u) << 2u), 2147483584u) >> 2u) * 4u)), 999999u))[uint2(_55, _57)] = asfloat(_3420).xxxx;
                        _4352 = _3420;
                        _4353 = _3420;
                        _4354 = _3420;
                        _4355 = _3420;
                    }
                    _3450 = _4352;
                    _3451 = _4353;
                    _3452 = _4354;
                    _3453 = _4355;
                }
                else
                {
                    _3450 = asuint(_811);
                    _3451 = asuint(_816);
                    _3452 = asuint(_2865);
                    _3453 = _2538;
                }
                if (!_3351)
                {
                    float4 _3467 = heap_Texture2D_float4(min(asuint(table_lists.Load<float>((min((((_52 + 96u) >> 5u) << 2u), 2147483584u) >> 2u) * 4u)), 999999u)).Load(int3(uint2(_55, _57), 0u));
                    float _3469 = _3467.x;
                    float _3470 = _3467.y;
                    float _3471 = _3467.z;
                    precise float _3472 = _425 * _3470;
                    float _3475 = (_622 || (_3470 == 0.0f)) ? 0.0f : _3472;
                    precise float _3477 = _425 * _3469;
                    float _3480 = (_622 || (_3469 == 0.0f)) ? 0.0f : _3477;
                    precise float _3482 = _425 * _3471;
                    float _3485 = (_622 || (_3471 == 0.0f)) ? 0.0f : _3482;
                    float _3487 = asfloat(_2545);
                    uint _3820;
                    uint _3821;
                    uint _3822;
                    if (0.0f < _3487)
                    {
                        uint _3498 = min(asuint(table_lists.Load<float>((min((((_52 + 416u) >> 5u) << 2u), 2147483584u) >> 2u) * 4u)), 999999u);
                        float _3502 = asfloat(_3450);
                        float _3503 = asfloat(_3451);
                        float4 _3506 = heap_Texture2D_float4(_3498).GatherGreen(_31, float2(_3502, _3503));
                        float _3507 = _3506.x;
                        float _3509 = _3506.y;
                        float _3511 = _3506.z;
                        float _3513 = _3506.w;
                        float4 _3516 = heap_Texture2D_float4(_3498).GatherRed(_31, float2(_3502, _3503));
                        float _3517 = _3516.x;
                        float _3519 = _3516.y;
                        float _3521 = _3516.z;
                        float _3523 = _3516.w;
                        float4 _3526 = heap_Texture2D_float4(_3498).GatherBlue(_31, float2(_3502, _3503));
                        float _3527 = _3526.x;
                        float _3529 = _3526.y;
                        float _3531 = _3526.z;
                        float _3533 = _3526.w;
                        uint _3543 = asuint(table_lists.Load<float>((min((((_115 + 3840u) >> 5u) << 2u), 2147483584u) >> 2u) * 4u));
                        bool _3545 = (_3543 >> 31u) != 0u;
                        float _3557 = asfloat(asuint(heap_ByteAddressBuffer(min((_3545 ? 606783u : _3543), 999999u)).Load<float>((min(((_3545 ? (_3543 << 4u) : 0u) + 144u), 2147483584u) >> 2u) * 4u)));
                        float4 _3570 = heap_Texture2D_float4(min(asuint(table_lists.Load<float>((min((((_115 + 2560u) >> 5u) << 2u), 2147483584u) >> 2u) * 4u)), 999999u)).Load(int3(uint2(0u, 0u), 0u));
                        float _3572 = _3570.x;
                        precise float _3573 = _3511 + _3521;
                        precise float _3574 = _3513 + _3523;
                        precise float _3575 = _3509 + _3519;
                        precise float _3576 = _3507 + _3517;
                        precise float _3577 = _3573 + _3531;
                        precise float _3578 = _3574 + _3533;
                        precise float _3579 = _3576 + _3527;
                        precise float _3581 = _3575 + _3529;
                        float _3584 = asfloat((0.0f < _3577) ? 1065353216u : 0u);
                        float _3585 = asfloat(_2542);
                        precise float _3586 = _3584 * _3585;
                        float _3590 = ((_3584 == 0.0f) || (_3585 == 0.0f)) ? 0.0f : _3586;
                        float _3593 = asfloat((0.0f < _3578) ? 1065353216u : 0u);
                        float _3594 = asfloat(_3453);
                        precise float _3595 = _3593 * _3594;
                        float _3599 = ((_3593 == 0.0f) || (_3594 == 0.0f)) ? 0.0f : _3595;
                        bool _3601 = 0.0f < _3590;
                        bool _3602 = 0.0f < _3599;
                        float _3603 = asfloat((0.0f < _3581) ? 1065353216u : 0u);
                        float _3604 = asfloat(_2544);
                        precise float _3605 = _3603 * _3604;
                        float _3609 = ((_3603 == 0.0f) || (_3604 == 0.0f)) ? 0.0f : _3605;
                        bool _3614 = 0.0f < _3609;
                        float _3615 = asfloat(_3601 ? asuint(_3511) : 0u);
                        precise float _3616 = _3615 * _3590;
                        bool _3618 = _3590 == 0.0f;
                        float _3622 = asfloat(_3601 ? asuint(_3521) : 0u);
                        precise float _3623 = _3622 * _3590;
                        float _3627 = asfloat(_3601 ? asuint(_3531) : 0u);
                        precise float _3628 = _3627 * _3590;
                        precise float _3646 = 0.7153999805450439453125f * _3475;
                        bool _3647 = _3475 == 0.0f;
                        float _3649 = asfloat((0.0f < _3579) ? 1065353216u : 0u);
                        float _3650 = asfloat(_2543);
                        precise float _3651 = _3649 * _3650;
                        float _3655 = ((_3649 == 0.0f) || (_3650 == 0.0f)) ? 0.0f : _3651;
                        bool _3663 = 0.0f < _3655;
                        precise float _3664 = _3557 * _3572;
                        float _3668 = ((_3557 == 0.0f) || (_3572 == 0.0f)) ? 0.0f : _3664;
                        precise float _3669 = mad(_3593, _3594, _3590) + mad(_3649, _3650, _3609);
                        precise float _3674 = 1.0f / _3669;
                        float _3677 = mad(asfloat(_3663 ? asuint(_3517) : 0u), _3655, mad(asfloat(_3614 ? asuint(_3519) : 0u), _3609, mad(asfloat(_3602 ? asuint(_3523) : 0u), _3599, ((_3622 == 0.0f) || _3618) ? 0.0f : _3623)));
                        float _3679 = mad(asfloat(_3663 ? asuint(_3507) : 0u), _3655, mad(asfloat(_3614 ? asuint(_3509) : 0u), _3609, mad(asfloat(_3602 ? asuint(_3513) : 0u), _3599, ((_3615 == 0.0f) || _3618) ? 0.0f : _3616)));
                        float _3681 = mad(asfloat(_3663 ? asuint(_3527) : 0u), _3655, mad(asfloat(_3614 ? asuint(_3529) : 0u), _3609, mad(asfloat(_3602 ? asuint(_3533) : 0u), _3599, ((_3627 == 0.0f) || _3618) ? 0.0f : _3628)));
                        precise float _3682 = 1.0f / mad(_3668, mad(0.07209999859333038330078125f, _3485, mad(0.2125000059604644775390625f, _3480, _3647 ? 0.0f : _3646)), 1.0f);
                        precise float _3683 = _3677 * _3674;
                        bool _3685 = _3674 == 0.0f;
                        float _3687 = ((_3677 == 0.0f) || _3685) ? 0.0f : _3683;
                        precise float _3688 = _3679 * _3674;
                        float _3691 = ((_3679 == 0.0f) || _3685) ? 0.0f : _3688;
                        precise float _3692 = _3681 * _3674;
                        float _3695 = ((_3681 == 0.0f) || _3685) ? 0.0f : _3692;
                        precise float _3699 = _3682 * _3485;
                        bool _3700 = _3682 == 0.0f;
                        float _3703 = (_3700 || (_3485 == 0.0f)) ? 0.0f : _3699;
                        precise float _3705 = _3682 * _3475;
                        float _3707 = (_3700 || _3647) ? 0.0f : _3705;
                        precise float _3709 = _3682 * _3480;
                        float _3712 = (_3700 || (_3480 == 0.0f)) ? 0.0f : _3709;
                        uint _3791;
                        uint _3792;
                        uint _3793;
                        if ((0.0f < _3695) ? false : ((0.0f < _3691) ? false : (!(0.0f < _3687))))
                        {
                            _3791 = asuint(_3707);
                            _3792 = asuint(_3703);
                            _3793 = asuint(_3712);
                        }
                        else
                        {
                            uint _3725 = asuint(table_lists.Load<float>((min((((_115 + 1216u) >> 5u) << 2u), 2147483584u) >> 2u) * 4u));
                            bool _3727 = (_3725 >> 31u) != 0u;
                            float _3746 = asfloat(asuint(heap_ByteAddressBuffer(min((_3727 ? 606783u : _3725), 999999u)).Load<float>((min((_3727 ? (_3725 << 4u) : asuint(view_shifts.Load<float>((min((min(_3725, 2097151u) << 2u), 2147483584u) >> 2u) * 4u))), 2147483584u) >> 2u) * 4u)));
                            float _3747 = asfloat(_2546);
                            precise float _3748 = _3487 * _3747;
                            float _3752 = ((_3487 == 0.0f) || (_3747 == 0.0f)) ? 0.0f : _3748;
                            float _3753 = asfloat(_3452);
                            precise float _3754 = _3752 * _3753;
                            float _3758 = ((_3752 == 0.0f) || (_3753 == 0.0f)) ? 0.0f : _3754;
                            precise float _3759 = _3746 * _3691;
                            bool _3760 = _3746 == 0.0f;
                            float _3763 = (_3760 || (_3691 == 0.0f)) ? 0.0f : _3759;
                            precise float _3764 = _3746 * _3687;
                            float _3767 = (_3760 || (_3687 == 0.0f)) ? 0.0f : _3764;
                            precise float _3768 = _3746 * _3695;
                            float _3771 = (_3760 || (_3695 == 0.0f)) ? 0.0f : _3768;
                            precise float _3772 = 0.7153999805450439453125f * _3763;
                            precise float _3778 = 1.0f / mad(mad(0.07209999859333038330078125f, _3771, mad(0.2125000059604644775390625f, _3767, (_3763 == 0.0f) ? 0.0f : _3772)), _3668, 1.0f);
                            precise float _3779 = (-0.0f) - _3707;
                            precise float _3781 = (-0.0f) - _3712;
                            precise float _3785 = (-0.0f) - _3703;
                            _3791 = asuint(mad(mad(_3763, _3778, _3779), _3758, _3707));
                            _3792 = asuint(mad(mad(_3771, _3778, _3785), _3758, _3703));
                            _3793 = asuint(mad(mad(_3767, _3778, _3781), _3758, _3712));
                        }
                        float _3794 = asfloat(_3791);
                        precise float _3795 = 0.7153999805450439453125f * _3794;
                        bool _3796 = _3794 == 0.0f;
                        float _3798 = asfloat(_3793);
                        float _3800 = asfloat(_3792);
                        precise float _3802 = (-0.0f) - mad(0.07209999859333038330078125f, _3800, mad(0.2125000059604644775390625f, _3798, _3796 ? 0.0f : _3795));
                        precise float _3804 = 1.0f / mad(_3802, _3668, 1.0f);
                        precise float _3805 = _3804 * _3798;
                        bool _3806 = _3804 == 0.0f;
                        precise float _3811 = _3804 * _3794;
                        precise float _3815 = _3804 * _3800;
                        _3820 = asuint((_3806 || _3796) ? 0.0f : _3811);
                        _3821 = asuint((_3806 || (_3798 == 0.0f)) ? 0.0f : _3805);
                        _3822 = asuint((_3806 || (_3800 == 0.0f)) ? 0.0f : _3815);
                    }
                    else
                    {
                        _3820 = asuint(_3475);
                        _3821 = asuint(_3480);
                        _3822 = asuint(_3485);
                    }
                    uint _3831 = asuint(table_lists.Load<float>((min((((_115 + 3840u) >> 5u) << 2u), 2147483584u) >> 2u) * 4u));
                    bool _3833 = (_3831 >> 31u) != 0u;
                    float _3847 = asfloat(_3821);
                    precise float _3848 = _433 * _3847;
                    float _3851 = (_2551 || (_3847 == 0.0f)) ? 0.0f : _3848;
                    float _3853 = asfloat(_3820);
                    precise float _3854 = _433 * _3853;
                    float _3857 = (_2551 || (_3853 == 0.0f)) ? 0.0f : _3854;
                    float _3859 = asfloat(_3822);
                    precise float _3860 = _433 * _3859;
                    float _3863 = (_2551 || (_3859 == 0.0f)) ? 0.0f : _3860;
                    if (asuint(heap_ByteAddressBuffer(min((_3833 ? 606783u : _3831), 999999u)).Load<float>((min(((_3833 ? (_3831 << 4u) : 0u) + 672u), 2147483584u) >> 2u) * 4u)) == 0u)
                    {
                        heap_RWTexture2D_float4(min(asuint(table_lists.Load<float>((min((((_52 + 672u) >> 5u) << 2u), 2147483584u) >> 2u) * 4u)), 999999u))[uint2(_55, _57)] = float4(_3851, _3857, _3863, 0.0f);
                    }
                    else
                    {
                        float _3866 = min(_3851, 0.0f);
                        float _3873 = ((asuint(_3851) & 2147483647u) > 2139095040u) ? min(_3866, 65408.0f) : max(_3866, min(max(_3851, 0.0f), 65408.0f));
                        uint _3874 = asuint(_3873);
                        float _3875 = min(_3857, 0.0f);
                        float _3882 = ((asuint(_3857) & 2147483647u) > 2139095040u) ? min(_3875, 65408.0f) : max(_3875, min(max(_3857, 0.0f), 65408.0f));
                        uint _3883 = asuint(_3882);
                        float _3884 = min(_3863, 0.0f);
                        float _3891 = ((asuint(_3863) & 2147483647u) > 2139095040u) ? min(_3884, 65408.0f) : max(_3884, min(max(_3863, 0.0f), 65408.0f));
                        uint _3892 = asuint(_3891);
                        float _3899 = (((931135488u | _3874) & 2147483647u) == 0u) ? asfloat(931135488u & _3874) : max(1.52587890625e-05f, _3873);
                        uint _3901 = asuint(_3899);
                        float _3907 = (((_3901 | _3883) & 2147483647u) == 0u) ? asfloat(_3901 & _3883) : max(_3899, _3882);
                        uint _3908 = asuint(_3907);
                        uint _3918 = 2139095040u & (125845504u + asuint((((_3908 | _3892) & 2147483647u) == 0u) ? asfloat(_3908 & _3892) : max(_3907, _3891)));
                        float _3919 = asfloat(_3918);
                        precise float _3920 = _3919 + _3882;
                        precise float _3922 = _3919 + _3873;
                        precise float _3924 = _3919 + _3891;
                        heap_RWTexture2D_float4(min(asuint(table_lists.Load<float>((min((((_52 + 640u) >> 5u) << 2u), 2147483584u) >> 2u) * 4u)), 999999u))[uint2(_55, _57)] = asfloat((((asuint(_3924) << 18u) | ((_3918 << 4u) + 268435456u)) | (asuint(_3920) << 9u)) | (511u & asuint(_3922))).xxxx;
                    }
                }
                uint _4350;
                uint _4351;
                if (0u == (1u & (_57 | _55)))
                {
                    uint _3995 = asuint(heap_Texture2D_float4(min(asuint(table_lists.Load<float>((min((((_52 + 384u) >> 5u) << 2u), 2147483584u) >> 2u) * 4u)), 999999u)).Load(int3(uint2(_55 >> 1u, _57 >> 1u), 0u)).x);
                    float _4004 = float((63u & _3995) & 255u);
                    float _4006 = float(((_3995 >> 6u) & 31u) & 255u);
                    float _4008 = float(((_3995 >> 11u) & 31u) & 255u);
                    precise float _4009 = 0.01587301678955554962158203125f * _4004;
                    float _4013 = saturate((_4004 == 0.0f) ? 0.0f : _4009);
                    precise float _4015 = 0.0322580635547637939453125f * _4006;
                    float _4019 = saturate((_4006 == 0.0f) ? 0.0f : _4015);
                    precise float _4021 = 0.0322580635547637939453125f * _4008;
                    float _4024 = saturate((_4008 == 0.0f) ? 0.0f : _4021);
                    uint _4088;
                    uint _4089;
                    uint _4090;
                    if ((saturate(((asuint(_799) & 2147483647u) == 0u) ? _799 : max(_799, _799)) == _799) ? (!(saturate(((asuint(_797) & 2147483647u) == 0u) ? _797 : max(_797, _797)) == _797)) : true)
                    {
                        _4088 = asuint(_4013);
                        _4089 = asuint(_4024);
                        _4090 = asuint(_4019);
                    }
                    else
                    {
                        precise float _4028 = 0.5f * _801;
                        precise float _4031 = 0.5f * _803;
                        uint _4054 = asuint(heap_Texture2D_float4(min(asuint(table_lists.Load<float>((min((((_52 + 320u) >> 5u) << 2u), 2147483584u) >> 2u) * 4u)), 999999u)).Load(int3(uint2(uint(round((_801 == 0.0f) ? 0.0f : _4028)), uint(round((_803 == 0.0f) ? 0.0f : _4031))), 0u)).x);
                        float _4061 = float(((_4054 >> 6u) & 31u) & 255u);
                        float _4063 = float(((_4054 >> 11u) & 31u) & 255u);
                        float _4065 = float((63u & _4054) & 255u);
                        precise float _4066 = 0.0322580635547637939453125f * _4061;
                        precise float _4070 = 0.0322580635547637939453125f * _4063;
                        precise float _4074 = 0.01587301678955554962158203125f * _4065;
                        precise float _4078 = saturate((_4061 == 0.0f) ? 0.0f : _4066) - _4019;
                        precise float _4079 = saturate((_4063 == 0.0f) ? 0.0f : _4070) - _4024;
                        precise float _4080 = saturate((_4065 == 0.0f) ? 0.0f : _4074) - _4013;
                        float _4081 = asfloat(_2545);
                        _4088 = asuint(mad(_4080, _4081, _4013));
                        _4089 = asuint(mad(_4079, _4081, _4024));
                        _4090 = asuint(mad(_4078, _4081, _4019));
                    }
                    float _4091 = asfloat(_4090);
                    float _4096 = saturate(((_4090 & 2147483647u) == 0u) ? _4091 : max(_4091, _4091));
                    float _4097 = asfloat(_4089);
                    float _4102 = saturate(((_4089 & 2147483647u) == 0u) ? _4097 : max(_4097, _4097));
                    float _4103 = asfloat(_4088);
                    float _4108 = saturate(((_4088 & 2147483647u) == 0u) ? _4103 : max(_4103, _4103));
                    precise float _4109 = 31.0f * _4096;
                    precise float _4113 = 31.0f * _4102;
                    precise float _4116 = 63.0f * _4108;
                    uint _4122 = uint((_4108 == 0.0f) ? 0.0f : _4116);
                    uint _4124 = uint((_4102 == 0.0f) ? 0.0f : _4113) << 11u;
                    heap_RWTexture2D_float4(min(asuint(table_lists.Load<float>((min((((_52 + 832u) >> 5u) << 2u), 2147483584u) >> 2u) * 4u)), 999999u))[uint2((1u + _55) >> 1u, (1u + _57) >> 1u)] = asfloat(((uint((_4096 == 0.0f) ? 0.0f : _4109) << 6u) | _4122) | _4124).xxxx;
                    _4350 = _4122;
                    _4351 = _4124;
                }
                else
                {
                    _4350 = _55;
                    _4351 = _57;
                }
                _4145 = _4350;
                _4146 = _4351;
            }
            else
            {
                _4145 = _55;
                _4146 = _57;
            }
            if (!_358)
            {
                if (asuint(asfloat(asuint(heap_ByteAddressBuffer(_84).Load<float4>(((min((_83 + 32u), 2147483584u) >> 2u)) * 4u))).w) == 0u)
                {
                    heap_RWTexture2D_float4(min(asuint(table_lists.Load<float>((min((((_52 + 704u) >> 5u) << 2u), 2147483584u) >> 2u) * 4u)), 999999u))[uint2(_4145, _4146)] = 0.0f.xxxx;
                    heap_RWTexture2D_float4(min(asuint(table_lists.Load<float>((min((((_52 + 672u) >> 5u) << 2u), 2147483584u) >> 2u) * 4u)), 999999u))[uint2(_4145, _4146)] = 0.0f.xxxx;
                }
                else
                {
                    heap_RWTexture2D_float4(min(asuint(table_lists.Load<float>((min((((_52 + 736u) >> 5u) << 2u), 2147483584u) >> 2u) * 4u)), 999999u))[uint2(_4145, _4146)] = 0.0f.xxxx;
                    heap_RWTexture2D_float4(min(asuint(table_lists.Load<float>((min((((_52 + 640u) >> 5u) << 2u), 2147483584u) >> 2u) * 4u)), 999999u))[uint2(_4145, _4146)] = 0.0f.xxxx;
                }
                uint _4221 = asuint(table_lists.Load<float>((min(((_52 >> 5u) << 2u), 2147483584u) >> 2u) * 4u));
                bool _4223 = (_4221 >> 31u) != 0u;
                uint _4237 = _4223 ? (_4221 << 4u) : asuint(view_shifts.Load<float>((min((min(_4221, 2097151u) << 2u), 2147483584u) >> 2u) * 4u));
                uint _4238 = 56u + _4237;
                heap_RWTexture2D_float4(min(asuint(table_lists.Load<float>((min((((_52 + 512u) >> 5u) << 2u), 2147483584u) >> 2u) * 4u)), 999999u))[uint2(_4145, _4146)] = asfloat(asuint(heap_ByteAddressBuffer(min((_4223 ? 606783u : _4221), 999999u)).Load<float>((min(((_4238 < _4237) ? 56u : _4238), 2147483584u) >> 2u) * 4u))).xxxx;
                heap_RWTexture2D_float4(min(asuint(table_lists.Load<float>((min((((_52 + 576u) >> 5u) << 2u), 2147483584u) >> 2u) * 4u)), 999999u))[uint2(_4145, _4146)] = 0.0f.xxxx;
            }
        }
    }
}

[numthreads(8, 4, 1)]
void main(SPIRV_Cross_Input stage_input)
{
    gl_WorkGroupID = stage_input.gl_WorkGroupID;
    gl_LocalInvocationID = stage_input.gl_LocalInvocationID;
#ifndef NORT_RESOLVE_TITLE
    uint nort_w;
    uint nort_h;
    nort_flag.GetDimensions(nort_w, nort_h);
    nort_linear = nort_w != 0u;
    bool nort_known;
    nort_room = camera_in_room(nort_known);
#if defined(LARP_COUNTS)
    // The outside's light of the two turns the room cells keep (roomcells.hlsli RC_HEAD_AT 0x1180: + 8 and + 16; b48d's
    // rc_sky_step, the sky dome's since sky74, not the view's): their mean where both are known. No seed on a camera's
    // far jump (bit 1 of RC_HOLD_AT 0x11b4, b48d's this frame, openings.rs FAR: the last frame's places are another
    // place's; or the outside's light not known). A quick turn about him and a jump of the outside's light hold b48d's
    // cells (bit 0) and not the seed (ghost58, ghost59). The title's own frame without history skips the seed's branch.
    uint3 nort_sky = uint3(0u, 0u, 0u);
    if (WaveIsFirstLane())
    {
        nort_sky = uint3(gi_counts.Load(0x1188u), gi_counts.Load(0x1190u), gi_counts.Load(0x11b4u));
    }
    nort_sky = WaveReadLaneFirst(nort_sky);
    float nort_sky_a = asfloat(nort_sky.x);
    float nort_sky_b = asfloat(nort_sky.y);
    bool nort_a = (nort_sky_a > 0.0f) && (nort_sky_a < 1.0e8f);
    bool nort_b = (nort_sky_b > 0.0f) && (nort_sky_b < 1.0e8f);
    float nort_outside = (nort_a && nort_b) ? (0.5f * (nort_sky_a + nort_sky_b)) : (nort_a ? nort_sky_a : (nort_b ? nort_sky_b : 0.0f));
    nort_day = ((nort_sky.z & 2u) != 0u) ? 0.0f : nort_day_share(nort_outside);
#ifdef C3HUNT_RESOLVE_PIN
    // Both the quick-turn/light-change bit and the far-jump bit veto a weight trial.
    pin_hold = (nort_sky.z & 3u) != 0u;
#endif
#endif
#endif
    comp_main();
#if defined(LARP_COUNTS) && !defined(NORT_RESOLVE_TITLE)
    nort_count();
#endif
}
