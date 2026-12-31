// The title's temporal resolve of the bounced light, steadier (docs/topics/bounced-light.md "The light's memory"). Read in place of
// the translation unless LARP_GI_STEADY=0 (`crate::shader_replace` in larp-gpu); the set without ray tracing has a file of its own.
// GPL-3.0-or-later: the program, its floor, fill, clip and searches are Beer 0.15.5's (Beer-XOF) by way of LMB-Smoove 1.0.0. The
// memory in place of their hold is C3LIGHT's. That a thing's motion is told at its own place while the view moves (`hold_beside`) is
// Fidelity's (808squigg, 6363fa6), by way of Tequila (Ememas07).
//
// What it adds to the title's:
// - a floor of STEADY_FRAMES frames of history wherever the last frame can be found again, a fill from like pixels where there is
//   next to no history, and a clip that lets a trail go;
// - the memory: the matte, the glossy and the translucent light of a surface that does not move by itself are blended over
//   HOLD_FRAMES frames, over fewer the more the light around has lately differed from the history (`mem_lasting`). Nothing
//   decides whether a history is kept or thrown away. While it still grows, the later a frame the more it weighs (MEM_LATER);
// - a leaf (`is_leaf`) has the floor by its sway and not the memory, and does not count as something moving beside a wall.
//
// 34fb51b8a0312e82, compute: Temporal GI reprojection & accumulation (diffuse, specular, translucent, half-res RGB565).
// Runs every frame in 23/24 windows (0.207 ms avg / 0.318 ms max).
//
// Interface (matches translation 1:1):
// - b0, space0: UserData (8 dwords): ud[1].x = tab0, ud[1].y = tab1; ud[0].x is the host's own (MEM_LATER), the title reads none there
// - t252, space1: descriptor table slot lists
// - t253, space1: per-slot raw buffer view byte shifts
// - s0, s1, space0: immediate static samplers
// - ResourceDescriptorHeap: CBVs, raw SRVs, Texture2D<float4>, RWTexture2D<float4> via tab0 / tab1
//
// Optimizations vs translated DXIL (2,110 IR insts, 83 raw loads, 155 selects, 98 branches):
// - Native [WaveSize(32)] [numthreads(8, 4, 1)] (1 exact Ampere wave per thread group).
// - Coalesces tab1 descriptor table fetches into Load3/Load4 batches (28 scalar loads -> 9).
// - Vectorizes all 4 bilateral reprojection taps into branchless float4 SIMD + single uniform normal check.
// - Skips 5 history/AO texture gathers + HDR blend when disoccluded (wSum <= 0).
// - Replaces branchy gather/shift/surface-class logic with branchless select+dot4.
// - Eliminates redundant CBV/raw/texture re-loads (cbMain+32 4x->1x, cbMain+256 5x->1x,
//   prevExp 3x->1x, cbTonemap+672 3x->1x, expLut/cbTonemap+144 2x->1x).
// - Unifies early-clear path and lazily skips view-ray alignment math unless specular/translucent blends.

cbuffer UserData : register(b0, space0)
{
    uint4 ud[2];
};

ByteAddressBuffer t_tables : register(t252, space1);
ByteAddressBuffer t_shifts : register(t253, space1);

SamplerState s0 : register(s0, space0);
SamplerState s1 : register(s1, space0);

#ifdef LARP_COUNTS
// The replacements' counters (README.md "Counters").
RWByteAddressBuffer larp_counts : register(u252, space1);
#endif

// The heap's layout per compiled variant (the build gives LARP_VIEW_HEAP_SIZE): the
// same formula as `descriptor::host::title_end`.
// The view heap's slots (`crate::descriptor::host::title_end` in larp-gpu, whose test
// `c3light_a_replacement_s_heap_slots_are_the_host_s` reads them here).
static const uint NULL_SLOT = 999999u;
static const uint HEAP_VIEW_SLOT = 606783u;
static const uint NULL_VIEW_SLOT = NULL_SLOT;
static const uint SHIFT_MAX_SLOT = 2097151u;
static const uint RAW_MAX_OFFSET = 2147483584u;

// Frames of history kept wherever the reprojection holds (0: the title's own rule alone).
#ifndef STEADY_FRAMES
#define STEADY_FRAMES 8
#endif

static const float3 LUMA_WEIGHTS = float3(0.212500006f, 0.715399981f, 0.0720999986f);

uint table_word_at(uint table_dw_base, uint entry_byte_off)
{
    return t_tables.Load(table_dw_base + (entry_byte_off >> 3u));
}

ByteAddressBuffer open_cbv_word(uint w, out uint base_off)
{
    bool hi = (w >> 31u) != 0u;
    base_off = select(hi, w << 4u, 0u);
    uint slot = min(select(hi, HEAP_VIEW_SLOT, w), NULL_VIEW_SLOT);
    ByteAddressBuffer buf = ResourceDescriptorHeap[slot];
    return buf;
}

ByteAddressBuffer open_raw_word(uint w, out uint base_off)
{
    bool hi = (w >> 31u) != 0u;
    uint sh = t_shifts.Load(min(w, SHIFT_MAX_SLOT) << 2u);
    base_off = select(hi, w << 4u, sh);
    uint slot = min(select(hi, HEAP_VIEW_SLOT, w), NULL_VIEW_SLOT);
    ByteAddressBuffer buf = ResourceDescriptorHeap[slot];
    return buf;
}

uint raw_off(uint base_off, uint off)
{
    uint sum = base_off + off;
    return min(select(sum < base_off, off, sum), RAW_MAX_OFFSET);
}

float3 decode_oct(float2 e)
{
    float nz = 1.0f - abs(e.x) - abs(e.y);
    float t  = saturate(-nz);
    float2 xy = e + select(e >= 0.0f, -t, t);
    return normalize(float3(xy, nz));
}

float2 encode_oct_unorm(float3 n)
{
    float invL1 = 1.0f / (abs(n.x) + abs(n.y) + abs(n.z));
    float2 oct = n.xy * invL1;
    float negZ = saturate(-n.z * invL1);
    oct += select(oct >= 0.0f, negZ, -negZ);
    return oct * 0.5f + 0.5f;
}

uint pack_rgb9e5(float3 rgb)
{
    float3 c = min(max(rgb, 0.0f), 65408.0f);
    float maxC = max(1.52587891e-05f, max(c.x, max(c.y, c.z)));
    uint e = (asuint(maxC) + 125845504u) & 2139095040u;
    float bias = asfloat(e);
    uint r = asuint(bias + c.x) & 511u;
    uint g = asuint(bias + c.y);
    uint b = asuint(bias + c.z);
    return ((e << 4u) + 268435456u) | (b << 18u) | (g << 9u) | r;
}

// The frame's number: the word the final gather (2dc364df5d3278b8) takes its slice of the noise by, in the same constants.
#define FRAME cbMain32.z

// A number in [0, 1), the same for the whole picture, that goes round evenly from frame to frame (golden ratio).
float even_turn(uint frame)
{
    return (float)((frame * 2654435769u) >> 8u) * 5.96046448e-08f;
}

// The threshold a stored value is rounded up or down by: a start of its own for every pixel, then the even turn. A long
// blend moves a pixel by less than a step of the store a frame, so rounding to the nearest step would not move it at all, and
// a threshold drawn anew each frame leaves its own grain in the memory (some three steps at 96 frames). With the even turn the
// steps up and down come out right after a few frames, and what is left is under one step.
float round_at(uint2 p, uint salt, uint frame)
{
    uint h = (p.x * 2654435761u) ^ (p.y * 2246822519u) ^ salt;
    h ^= h >> 15u;
    h *= 739982445u;
    h ^= h >> 12u;
    h *= 695872825u;
    h ^= h >> 15u;
    return (float)((h + frame * 2654435769u) >> 8u) * 5.96046448e-08f;
}

// The history's length as the four bits of the store hold it. 1 to 7: a history still growing, of 1, 2, 3, 5, 9, 17 and 33
// frames; it steps up by the even turn, as often as its length asks, so it stands for a true mean over its frames and a few
// frames' grain is not kept for a hundred. From MEM_WHOLE on it is whole, and the store holds how the light has differed of
// late (`mem_lasting`), from -3.5 (darker) to 3.5.
#define MEM_WHOLE 8
#define MEM_MID 11.5f
float mem_frames(float state)
{
    return select(state < 2.0f, max(state, 1.0f), 1.0f + exp2(state - 2.0f));
}

float mem_state(float frames)
{
    return select(frames < 2.0f, max(frames, 1.0f), 2.0f + log2(max(frames - 1.0f, 1.0f)));
}

// pack_rgb9e5 that rounds up or down by the remainder against the threshold u instead of to the nearest
// step, so the mean over the frames is the unrounded value (a step is the 512th of the brightest colour's power of
// two; the largest value stays at 511 steps).
uint pack_rgb9e5_dice(float3 rgb, float u)
{
    float3 c = min(max(rgb, 0.0f), 65408.0f);
    float maxC = max(1.52587891e-05f, max(c.x, max(c.y, c.z)));
    uint e = (asuint(maxC) + 125845504u) & 2139095040u;
    float bias = asfloat(e);
    float step = bias * 1.1920929e-07f;
    c = clamp(mad(u - 0.5f, step, c), 0.0f, 511.25f * step);
    uint r = asuint(bias + c.x) & 511u;
    uint g = asuint(bias + c.y);
    uint b = asuint(bias + c.z);
    return ((e << 4u) + 268435456u) | (b << 18u) | (g << 9u) | r;
}

// A colour on the grid of the 11/11/10-bit picture (six, six and five digits under the leading one),
// rounded up or down by the remainder against the threshold u. The picture's own conversion cuts off downward; a
// value on its grid passes unchanged.
float3 hold_round_copy(float3 c, float u)
{
    float3 v = max(c, 0.0f);
    float3 ulp = asfloat(asuint(v) & 2139095040u) * float3(0.015625f, 0.015625f, 0.03125f);
    ulp = max(ulp, float3(9.53674316e-07f, 9.53674316e-07f, 1.90734863e-06f));
    return floor(v / ulp + u) * ulp;
}

float3 tonemap_fwd(float3 c, float s)
{
    return c / mad(s, dot(c, LUMA_WEIGHTS), 1.0f);
}

float3 tonemap_inv(float3 c, float s)
{
    return c / mad(-dot(c, LUMA_WEIGHTS), s, 1.0f);
}

float3 weighted_gather_rgb(float4 w, float4 gR, float4 gG, float4 gB)
{
    bool4 pos = (w > 0.0f);
    return float3(
        dot(select(pos, gR, 0.0f), w),
        dot(select(pos, gG, 0.0f), w),
        dot(select(pos, gB, 0.0f), w));
}

// History length up to which a pixel's gather is averaged with its neighbours' (below).
#ifndef STEADY_FILL
#define STEADY_FILL 3
#endif
// The floor where the surface itself moves (motionFactor 1: a car's own pixels, not the road under a
// moving view, whose motion is the view's), and the motion below which the search runs.
#ifndef STEADY_MOVING
#define STEADY_MOVING 2
#endif
#ifndef STEADY_STILL
#define STEADY_STILL 0.5f
#endif
// Foliage: class 3 in the low three bits of the material's word (the stencil plane). The title's leaf programs write it by the
// stencil reference of their draws, and the title's own test below for foliage is `(word & 23) == 3`. Bit 8, which Beer's rules
// for leaves asked for, is "inside a room" (`crate::capture` in larp-gpu); the title does not read it here.
bool is_leaf(uint m)
{
    return (m & 7u) == 3u;
}

// What the rules below take for the surface's own motion. `motionFactor` is 1 from a thousandth of the screen a frame: 1.9 pixels
// across and 1.1 down at 1920x1080, and the rules shut at half of that. A leaf's motion carries its sway (by larp-shader's
// `by_hash/sway.rs`: the title's own programs leave it out), so by it a leaf in the wind is a moving surface like a car: no
// search, two frames of floor, and its light one sample of a grainy gather again.
// So a leaf is judged by its sway in thousandths of the screen's height per frame, the same across and down and at every render
// size, 1 at LEAF_SWAY (`steadyMotion`, where motionFactor is made): the rules stay open up to half of it and the floor falls over
// the whole of it. The history is fetched where the leaf's own motion puts it, and the tests of class, depth and normal and the
// clip hold as before. Every other surface and the title's own tests keep motionFactor. Too high a limit shows as light that lags
// on a frond swinging across the edge of a lamp's light, for the floor's frames.
//
// 6 keeps the rules open up to 3.2 pixels a frame at 1080 rows (2.9 at 960, 4.3 at 1440). By Beer's measurement (standing still at
// night, frames 20 to 30 ms apart) nine in ten leaf blocks of a near tree sway under 1.8 pixels a frame at 1080 rows.
#ifndef LEAF_SWAY
#define LEAF_SWAY 6.0f
#endif
#define STEADY_MOTION steadyMotion
// How far the floor's history may lie from this frame's light around the pixel before the title's own
// length is used there: STEADY_CLIP standard errors of the like pixels' mean (their spread over the
// root of their number: the mean of nine gathers is three times surer than one gather, and a range of
// whole spreads let a car's old shade through wherever the grain was strong), plus STEADY_CLIP_REL of
// that mean, in the blend's compressed space. And the like pixels the test needs: with fewer (thin cover such
// as foliage) the floor holds as before.
#ifndef STEADY_CLIP
#define STEADY_CLIP 2.5f
#endif
#ifndef STEADY_CLIP_REL
#define STEADY_CLIP_REL 0.1f
#endif
#ifndef STEADY_CLIP_MIN
#define STEADY_CLIP_MIN 5.0f
#endif

uint steady_class(uint m)
{
    uint id3 = m & 7u;
    return select((m & 3u) == 1u, 1u, select(id3 == 2u, 2u, select((id3 == 3u) | ((m & 64u) != 0u), 3u, 0u)));
}

// The blend's compressed space (one bright sample does not spread) and back.
float3 steady_comp(float3 c)
{
    return select(c > 1.0f, sqrt(c), c);
}

float3 steady_expand(float3 m)
{
    return select(m > 1.0f, m * m, m);
}

// The gather at `at` and eight neighbours two pixels apart (a 5 x 5 footprint), each taken only
// where it is the same class of surface at a like depth, in the compressed space: their mean, their
// spread (standard deviation) and how many were taken (the centre always is).
void steady_moments(Texture2D<float4> diffTex, Texture2D<float4> zTex, Texture2D<float4> matTex,
                    int2 at, int2 last, float3 centre, float z, float2 zParams, uint cls, float scale,
                    out float3 mean, out float3 spread, out float n)
{
    static const int2 OFFS[8] = {
        int2(-2, -2), int2(0, -2), int2(2, -2), int2(-2, 0),
        int2(2, 0),   int2(-2, 2), int2(0, 2),  int2(2, 2)
    };
    float3 c0 = steady_comp(centre);
    float3 sum = c0;
    float3 sq = c0 * c0;
    n = 1.0f;
    float  invZ = 1.0f / max(9.99999975e-06f, z);
    [unroll]
    for (uint i = 0u; i < 8u; i++)
    {
        int3  p = int3(clamp(at + OFFS[i], int2(0, 0), last), 0);
        float d = zTex.Load(p).x;
        float nz = zParams.x / ((zParams.y + 1.0f) - d);
        bool  ok = (d != 0.0f) & (abs(nz - z) * invZ < 0.0500000007f) &
                   (steady_class(asuint(matTex.Load(p).y)) == cls);
        float3 c = steady_comp(diffTex.Load(p).xyz * scale);
        sum += select(ok, c, 0.0f);
        sq += select(ok, c * c, 0.0f);
        n += select(ok, 1.0f, 0.0f);
    }
    mean = sum / n;
    spread = sqrt(max(sq / n - mean * mean, 0.0f));
}

// The gather at `at` averaged with its like neighbours (steady_moments). For pixels with next to no
// history, such as ground a vehicle has just uncovered: there the title's rule shows one sample.
float3 steady_fill(Texture2D<float4> diffTex, Texture2D<float4> zTex, Texture2D<float4> matTex,
                   int2 at, int2 last, float3 centre, float z, float2 zParams, uint cls, float scale)
{
    float3 mean;
    float3 spread;
    float  n;
    steady_moments(diffTex, zTex, matTex, at, last, centre, z, zParams, cls, scale, mean, spread, n);
    return steady_expand(mean);
}

// With none of the reprojection's four taps on this pixel's surface, the last frame's pixels around
// them are looked through for it: six by six, each put to the taps' own three tests (class of
// surface, depth, normal), and of those that pass the one taken that is nearest and has the most
// frames of history. Thin cover whose normal at one pixel turns from frame to frame, foliage above
// all, fails the normal test at its own pixel every frame or two while a like leaf is a pixel or two
// away. Left to the title's rule such a pixel starts over from one sample of the gather each time,
// and that sample is dark at most pixels and very bright at a few: lit foliage pulses.
bool steady_search(Texture2D<float4> zTex, Texture2D<float4> nTex, Texture2D<float4> mTex,
                   int2 base, float2 at, int2 last, float z, float3 N, uint cls,
                   float depthScale, float depthBias,
                   out int2 found, out float foundRelDz, out float foundNdot, out uint foundMeta)
{
    found = base;
    foundRelDz = 0.0f;
    foundNdot = 0.0f;
    foundMeta = 0u;
    float best = 0.0f;
    float invZ = 1.0f / max(9.99999975e-06f, z);
    [loop]
    for (int oy = -2; oy <= 3; oy++)
    {
        [loop]
        for (int ox = -2; ox <= 3; ox++)
        {
            int2 p = base + int2(ox, oy);
            [branch]
            if (all(p >= 0) & all(p < last))
            {
                float  d = abs(zTex.Load(int3(p, 0)).x);
                uint   m = asuint(mTex.Load(int3(p, 0)).x);
                float  dz = d - z;
                float  rel = min(abs(dz), abs(dz + depthBias)) * invZ;
                float2 off = float2(p) - at;
                float  score = (1.0f - saturate(rel * depthScale)) * (1.0f + min(mem_frames((float)(m & 15u)), 15.0f)) / (1.0f + dot(off, off));
                [branch]
                if ((d != 0.0f) & ((m >> 6u) == cls) & (score > best))
                {
                    float ndot = dot(decode_oct(mad(nTex.Load(int3(p, 0)).xy, 2.0f, -1.0f)), N);
                    if (ndot >= 0.75f)
                    {
                        best = score;
                        found = p;
                        foundRelDz = rel;
                        foundNdot = ndot;
                        foundMeta = m;
                    }
                }
            }
        }
    }
    return best > 0.0f;
}

#ifndef HOLD_VIEW
#define HOLD_VIEW 1.5f
#endif
#ifndef HOLD_OWN
#define HOLD_OWN 1.5f
#endif
#ifndef HOLD_ROUGH
#define HOLD_ROUGH 0.8f
#endif
// The glossy light of a smoother surface is held until the view has turned around the point by this much (radians, 14 degrees).
#ifndef HOLD_LAG
#define HOLD_LAG 0.24f
#endif
#ifndef HOLD_MOVING_FRAMES
#define HOLD_MOVING_FRAMES 32
#endif
#ifndef HOLD_TIER
#define HOLD_TIER 0.05f
#endif
// Beside something that moves by itself, on rings of up to HOLD_REACH metres: MEM_LEAST frames, and a memory still growing counts
// no more than HOLD_BESIDE.
#ifndef HOLD_BESIDE
#define HOLD_BESIDE 4.0f
#endif
#ifndef HOLD_REACH
#define HOLD_REACH 2.4f
#endif
// How far such a thing goes in a frame at the least, in pixels, more than the view does here.
#ifndef HOLD_MOVES
#define HOLD_MOVES 2.0f
#endif

// The view of this frame (cam8, cam24, cam40: a place on the screen and its depth to a point) and of the last (r0 to r3).
struct HoldView
{
    float4 cam8, cam24;
    float3 cam40;
    float4 r0, r1, r2, r3;
};

// Whether something that moves by itself lies beside this pixel. `metre`: a metre here, in pixels. `rests`: the view does. Where it
// moves, each place's motion is held against the view's own step at that place, not at this pixel: what stands still nearer or
// farther off passes at another speed, and beside it a wall or the ground lost its memory.
bool hold_beside(Texture2D<float4> mvTex, Texture2D<float4> zTex, Texture2D<float4> matTex, SamplerState s, int2 pix, int2 last,
                 float2 texel, float2 toPixels, float2 viewStep, float z, float metre, bool rests, HoldView v)
{
    static const float2 AT[8] = { float2(1.0f, 0.0f), float2(0.7071f, 0.7071f), float2(0.0f, 1.0f), float2(-0.7071f, 0.7071f),
                                  float2(-1.0f, 0.0f), float2(-0.7071f, -0.7071f), float2(0.0f, -1.0f), float2(0.7071f, -0.7071f) };
    static const float RING[3] = { 0.2f, 0.5f, 1.0f };
    // Far away the whole reach is a few pixels: one ring sees it. The motion first, the rest only where something moves.
    uint rings = (HOLD_REACH * metre < 6.0f) ? 8u : 24u;
    bool beside = false;
    [loop]
    for (uint i = 0u; (i < rings) & !beside; i++)
    {
        float  reach = clamp(RING[i / 8u] * HOLD_REACH * metre, 2.0f + 2.0f * (float)(i / 8u), 160.0f);
        int2   p = clamp(pix + int2(round(AT[i & 7u] * reach)), 0, last);
        float2 at = (float2(p) + 0.5f) * texel;
        float2 step = mvTex.SampleLevel(s, at, 0.0f).xy * toPixels;
        float2 own = step - viewStep;
        [branch]
        if (!rests | (dot(own, own) > HOLD_MOVES * HOLD_MOVES))
        {
            float d = zTex.Load(int3(p, 0)).x;
            float there = v.cam8.x / ((v.cam8.y + 1.0f) - d);
            bool  near = (d != 0.0f) & (abs(there - z) < 1.5f * HOLD_REACH);
            [branch]
            if (near & !rests)
            {
                float2 ndc = float2(mad(at.x, 2.0f, -1.0f), mad(at.y, -2.0f, 1.0f));
                float3 pos = there * float3(mad(v.cam8.z, ndc.x, mad(v.cam8.w, ndc.y, v.cam24.x)),
                                            mad(v.cam24.y, ndc.x, mad(v.cam24.z, ndc.y, v.cam24.w)),
                                            mad(v.cam40.x, ndc.x, mad(v.cam40.y, ndc.y, v.cam40.z)));
                float3 clip = pos.x * v.r0.xyw + pos.y * v.r1.xyw + pos.z * v.r2.xyw + v.r3.xyw;
                near = clip.z > 0.0f;
                float2 before = clip.xy / max(clip.z, 9.99999975e-06f);
                own = step - (float2(mad(0.5f, before.x, 0.5f), mad(-0.5f, before.y, 0.5f)) - at) / texel;
            }
            // (leaves sway all the time)
            beside = near & (dot(own, own) > HOLD_MOVES * HOLD_MOVES) & !is_leaf(asuint(matTex.Load(int3(p, 0)).y));
        }
    }
    return beside;
}

// As steady_search, but the best like pixel of each quarter of the six by six is kept (x: left, right; y: upper,
// lower), with its score as its weight.
bool hold_search(Texture2D<float4> zTex, Texture2D<float4> nTex, Texture2D<float4> mTex,
                 int2 base, float2 at, int2 last, float z, float3 N, uint cls,
                 float depthScale, float depthBias,
                 out int4 foundX, out int4 foundY, out float4 foundW, out float4 foundRelDz, out float4 foundNdot,
                 out uint4 foundMeta)
{
    // (a quarter with no like pixel keeps a place inside the picture and no weight)
    foundX = clamp(base.x, 0, last.x);
    foundY = clamp(base.y, 0, last.y);
    foundW = 0.0f;
    foundRelDz = 0.0f;
    foundNdot = 0.0f;
    foundMeta = 0u;
    float invZ = 1.0f / max(9.99999975e-06f, z);
    [loop]
    for (int oy = -2; oy <= 3; oy++)
    {
        [loop]
        for (int ox = -2; ox <= 3; ox++)
        {
            int2 p = base + int2(ox, oy);
            [branch]
            if (all(p >= 0) & all(p < last))
            {
                float  d = abs(zTex.Load(int3(p, 0)).x);
                uint   m = asuint(mTex.Load(int3(p, 0)).x);
                float  dz = d - z;
                float  rel = min(abs(dz), abs(dz + depthBias)) * invZ;
                float2 off = float2(p) - at;
                float  score = (1.0f - saturate(rel * depthScale)) * (1.0f + min(mem_frames((float)(m & 15u)), 15.0f)) / (1.0f + dot(off, off));
                bool4  quarter = (int4(0, 1, 2, 3) == (select(ox >= 1, 1, 0) + select(oy >= 1, 2, 0)));
                float  best = dot(select(quarter, foundW, 0.0f), 1.0f);
                [branch]
                if ((d != 0.0f) & ((m >> 6u) == cls) & (score > best))
                {
                    float ndot = dot(decode_oct(mad(nTex.Load(int3(p, 0)).xy, 2.0f, -1.0f)), N);
                    score = select(ndot >= 0.75f, score, score * HOLD_TIER);
                    if (score > best)
                    {
                        foundW = select(quarter, score, foundW);
                        foundX = select(quarter, p.x, foundX);
                        foundY = select(quarter, p.y, foundY);
                        foundRelDz = select(quarter, rel, foundRelDz);
                        foundNdot = select(quarter, ndot, foundNdot);
                        foundMeta = select(quarter, m, foundMeta);
                    }
                }
            }
        }
    }
    return any(foundW > 0.0f);
}

// A history's four values: of the reprojection's four pixels (a gather), or of the four the search found.
void hold_taps(Texture2D<float4> tex, float2 gatherUV, bool spread, int4 x, int4 y,
               out float4 r, out float4 g, out float4 b)
{
    [branch]
    if (spread)
    {
        float3 t0 = tex.Load(int3(x.x, y.x, 0)).xyz;
        float3 t1 = tex.Load(int3(x.y, y.y, 0)).xyz;
        float3 t2 = tex.Load(int3(x.z, y.z, 0)).xyz;
        float3 t3 = tex.Load(int3(x.w, y.w, 0)).xyz;
        r = float4(t0.x, t1.x, t2.x, t3.x);
        g = float4(t0.y, t1.y, t2.y, t3.y);
        b = float4(t0.z, t1.z, t2.z, t3.z);
    }
    else
    {
        r = tex.GatherRed(s1, gatherUV);
        g = tex.GatherGreen(s1, gatherUV);
        b = tex.GatherBlue(s1, gatherUV);
    }
}

// A light's level in the space the matte light is blended in.
float hold_level(float3 c)
{
    return dot(steady_comp(c), LUMA_WEIGHTS);
}

// The like neighbours of a pixel with next to no history, two pixels away.
#define HOLD_NEAR 8
static const int2 HOLD_OFFS[8] = {
    int2(-2, -2), int2(2, -2), int2(-2, 2), int2(2, 2),
    int2(0, -2),  int2(-2, 0), int2(2, 0),  int2(0, 2)
};

// The new light's mean over this pixel and the like neighbours (compressed), and a bit in `mask` for each of them.
void near_mean(Texture2D<float4> diffTex, Texture2D<float4> zTex, Texture2D<float4> matTex, int2 at, int2 last, float3 centre,
               float z, float2 zParams, uint cls, float scale, out float3 mean, out uint mask)
{
    float3 sum = steady_comp(centre);
    float  n = 1.0f;
    mask = 0u;
    [unroll]
    for (uint i = 0u; i < (uint)HOLD_NEAR; i++)
    {
        int3  p = int3(clamp(at + HOLD_OFFS[i], int2(0, 0), last), 0);
        float d = zTex.Load(p).x;
        float nz = zParams.x / ((zParams.y + 1.0f) - d);
        bool  ok = (d != 0.0f) & (abs(nz - z) < 0.05f * z) & (steady_class(asuint(matTex.Load(p).y)) == cls);
        sum += select(ok, steady_comp(diffTex.Load(p).xyz * scale), 0.0f);
        n += select(ok, 1.0f, 0.0f);
        mask |= select(ok, 1u << i, 0u);
    }
    mean = sum / n;
}

// The memory: one rule for the matte, the glossy and the translucent light of a surface that does not move by itself.
//
// A whole history is blended over HOLD_FRAMES frames where the view rests, over HOLD_MOVING_FRAMES where it moves (each such
// frame reads the history between four pixels, which spreads it a little). What makes it follow a light that really changes is
// one number a pixel, `lasting`, and there is no point at which a history is kept or thrown away:
// - over a disc of MEM_REACH pixels (a probe's tile is 32) the new light's mean is held against the history's at the same
//   pixels, so what differs from pixel to pixel by the surface cancels, and neighbours look at nearly the same disc;
// - the difference counts by what it exceeds its own standard error by, taken from the disc: the probes' grain has a wide one;
// - it is summed with its sign, MEM_LEAK of the sum lost each frame, and shared with the nearest pixels of the disc: grain
//   turns its sign from frame to frame and cancels, a real change adds up in four frames or so;
// - the new light's share of the frame rises with the sum's fourth power, from one in HOLD_FRAMES to one in MEM_LEAST, and
//   falls again as the history comes near. So a small change is followed slowly and a large one fast, side by side alike.
#ifndef HOLD_FRAMES
#define HOLD_FRAMES 96
#endif
#ifndef MEM_LEAST
#define MEM_LEAST 4.0f
#endif
#ifndef MEM_TAPS
#define MEM_TAPS 8
#endif
#ifndef MEM_REACH
#define MEM_REACH 36.0f
#endif
#ifndef MEM_LEAK
#define MEM_LEAK 0.15f
#endif
// A memory still growing (C3HUNT) is whole after 26 to 59 frames whatever the light does: nothing it could take for a change holds it
// short. As a plain mean of its frames the road a car had just uncovered carried the shade from under it for as long, in steps one
// frame's drive apart. So the later a frame, the more it weighs: against those before it MEM_LATER times what it would in the mean (of the
// whole 1.6 to 3.1 times the share it has there), and what the first frames brought fades with that power of the time. From the tenth frame to the last 4 times eases to 2.5, as
// the memory comes to hold the grain of a hundred frames down. The host says how much (user data 0, `crate::lightlater`); 1 is the plain mean.
#ifndef MEM_LATER
#define MEM_LATER max(asfloat(ud[0].x), 1.0f)
#endif
// The difference, as a share of the light, that counts one whole a frame.
#ifndef MEM_UNIT
#define MEM_UNIT 0.2f
#endif
static const float MEM_MOST = 3.5f;

// Whether the gather wrote the translucent light at a pixel this frame. It writes it there alone (the glossy one it clears elsewhere):
// at any other pixel the picture holds what its memory held before, another picture's or buffer's values among them (C3HUNT).
bool has_trans(Texture2D<float4> flagsTex, int3 p)
{
    return (asuint(flagsTex.Load(p).y) & 8u) != 0u;
}

// The three lights' level at a pixel, together (the glossy and the translucent one only where this pixel has them), each in the
// space it is blended in: in another one a grainy light's mean would lie off its history's for good.
float mem_level(Texture2D<float4> matte, Texture2D<float4> gloss, Texture2D<float4> trans, bool hasGloss, bool hasTrans, int3 p, float scale,
                float tonemapScale)
{
    float level = hold_level(matte.Load(p).xyz * scale);
    [branch]
    if (hasGloss)
    {
        level += dot(tonemap_fwd(gloss.Load(p).xyz * scale, tonemapScale), LUMA_WEIGHTS);
    }
    [branch]
    if (hasTrans)
    {
        level += dot(tonemap_fwd(trans.Load(p).xyz * scale, tonemapScale), LUMA_WEIGHTS);
    }
    return level;
}

// How the light around this pixel has differed from its history of late: the last frame's sum (`was`, shared with the nearest
// like pixels), less its leak, and this frame's part.
float mem_lasting(Texture2D<float4> matte, Texture2D<float4> gloss, Texture2D<float4> trans, Texture2D<float4> flagsTex, bool hasGloss, bool hasTrans,
                  Texture2D<float4> matteWas, Texture2D<float4> glossWas, Texture2D<float4> transWas,
                  Texture2D<float4> zTex, Texture2D<float4> matTex, Texture2D<float4> zWas, Texture2D<float4> metaWas,
                  int2 at, int2 last, int2 shift, float z, float2 zParams, uint cls, float scale, float scaleWas,
                  float tonemapScale, float was, float turn)
{
    float now0 = mem_level(matte, gloss, trans, hasGloss, hasTrans, int3(at, 0), scale, tonemapScale);
    float was0 = mem_level(matteWas, glossWas, transWas, hasGloss, hasTrans, int3(clamp(at + shift, 0, last), 0), scaleWas,
                             tonemapScale);
    float2 sum = float2(now0, was0);
    float  sq = (now0 - was0) * (now0 - was0);
    float  n = 1.0f;
    float  states = was;
    float  sharers = 1.0f;
    [loop]
    for (uint i = 0u; i < (uint)MEM_TAPS; i++)
    {
        float reach = MEM_REACH * sqrt(((float)i + 0.5f) / (float)MEM_TAPS);
        float2 dir;
        sincos((float)i * 2.39996323f + turn * 6.28318531f, dir.y, dir.x);
        int2  to = at + int2(round(dir * reach));
        int3  p = int3(clamp(to, 0, last), 0);
        int3  q = int3(clamp(to + shift, 0, last), 0);
        float d = zTex.Load(p).x;
        float nz = zParams.x / ((zParams.y + 1.0f) - d);
        bool  ok = all(to == p.xy) & (d != 0.0f) & (abs(nz - z) < (0.05f + 0.004f * reach) * z) &
                   (steady_class(asuint(matTex.Load(p).y)) == cls) & (abs(abs(zWas.Load(q).x) - nz) < 0.05f * nz);
        [branch]
        if (ok)
        {
            bool   transHere = false;
            [branch]
            if (hasTrans)
            {
                transHere = has_trans(flagsTex, p);
            }
            float2 level = float2(mem_level(matte, gloss, trans, hasGloss, transHere, p, scale, tonemapScale),
                                  mem_level(matteWas, glossWas, transWas, hasGloss, hasTrans, q, scaleWas, tonemapScale));
            sum += level;
            sq += (level.x - level.y) * (level.x - level.y);
            n += 1.0f;
            uint state = asuint(metaWas.Load(q).x) & 15u;
            bool near = (i < 4u) & (state >= (uint)MEM_WHOLE);
            states += select(near, (float)state - MEM_MID, 0.0f);
            sharers += select(near, 1.0f, 0.0f);
        }
    }
    float level = max(max(sum.x, sum.y) / n, 0.0001f);
    float differs = (sum.x - sum.y) / n;
    // (0.3 of the light stands for the grain where next to no pixel around is like this one)
    float error = sqrt((max(sq - n * differs * differs, 0.0f) + 0.09f * level * level) / (n * max(n - 1.0f, 1.0f)));
    float part = clamp(sign(differs) * max(abs(differs) - error, 0.0f) / (level * MEM_UNIT), -1.0f, 1.0f);
    return clamp(mad(states / sharers, 1.0f - MEM_LEAK, part), -MEM_MOST, MEM_MOST);
}

// Over how many frames the newest is blended into a memory still growing, `count` frames long with it.
float mem_growing(float count)
{
    float later = 1.0f + (MEM_LATER - 1.0f) * saturate((58.0f - count) / 48.0f);
    return (count - 1.0f + later) / later;
}

// The like neighbours in `mask` that the gather wrote the translucent light for.
uint trans_mask(Texture2D<float4> flagsTex, int2 at, int2 last, uint mask)
{
    uint have = 0u;
    [unroll]
    for (uint i = 0u; i < (uint)HOLD_NEAR; i++)
    {
        have |= select(has_trans(flagsTex, int3(clamp(at + HOLD_OFFS[i], int2(0, 0), last), 0)), 1u << i, 0u);
    }
    return mask & have;
}

// The mean of `tex` over this pixel (`centre`, already in the blend's space) and the like neighbours in `mask` that
// have this light at all, in the space the glossy and the translucent light are blended in.
float3 hold_fill(Texture2D<float4> tex, int2 at, int2 last, float3 centre, uint mask, float scale, float tonemapScale)
{
    float3 sum = centre;
    float  n = 1.0f;
    [unroll]
    for (uint i = 0u; i < (uint)HOLD_NEAR; i++)
    {
        float3 c = tex.Load(int3(clamp(at + HOLD_OFFS[i], int2(0, 0), last), 0)).xyz * scale;
        bool   ok = (((mask >> i) & 1u) != 0u) & ((c.x + c.y + c.z) > 0.0f);
        sum += select(ok, tonemap_fwd(c, tonemapScale), 0.0f);
        n += select(ok, 1.0f, 0.0f);
    }
    return sum / n;
}

[WaveSize(32)]
[numthreads(8, 4, 1)]
void main(uint3 dtid : SV_DispatchThreadID)
{
    const uint2 pix = dtid.xy;
    const float2 pixF = float2(pix);
    const uint t0Base = (ud[1].x >> 5u) << 2u;
    const uint t1Base = (ud[1].y >> 5u) << 2u;

    // 1. Load main CBV and screen-bounds early-out.
    uint cbMainBase;
    ByteAddressBuffer cbMain = open_cbv_word(table_word_at(t1Base, 896u), cbMainBase);
    float4 screenParams = asfloat(cbMain.Load4(min(cbMainBase + 16u, RAW_MAX_OFFSET)));
    float2 maxCoord = screenParams.xy - 1.0f;
    if ((pixF.x > maxCoord.x) | (pixF.y > maxCoord.y))
    {
        return;
    }

    uint4 cbMain32 = cbMain.Load4(min(cbMainBase + 32u, RAW_MAX_OFFSET));
    const uint enableReproj = cbMain32.x;
    const uint packFlag     = cbMain32.w;

    uint camBase;
    ByteAddressBuffer camBuf = open_raw_word(table_word_at(t1Base, 0u), camBase);

    // 2. Depth == 0 or optional 16x16 tile skip mask -> unified early clear.
    Texture2D<float4> depthTex = ResourceDescriptorHeap[min(table_word_at(t0Base, 2752u), NULL_VIEW_SLOT)];
    float depth = depthTex.Load(int3(pix, 0)).x;
    bool doClear = (depth == 0.0f);
    if (!doClear)
    {
        uint cbTileBase;
        ByteAddressBuffer cbTile = open_cbv_word(table_word_at(t0Base, 3936u), cbTileBase);
        uint2 tileEnable = cbTile.Load2(min(cbTileBase + 2520u, RAW_MAX_OFFSET)); // +2512 .zw
        if ((tileEnable.x != 0u) & (tileEnable.y != 0u))
        {
            Texture2D<float4> tileMaskTex = ResourceDescriptorHeap[min(table_word_at(t0Base, 1792u), NULL_VIEW_SLOT)];
            doClear = (asuint(tileMaskTex.Load(int3(pix >> 4u, 0)).x) != 0u);
        }
    }

    if (doClear)
    {
        uint4 uavPack = t_tables.Load4(t1Base + 80u); // tab1 + 640, 672, 704, 736
        if (packFlag != 0u)
        {
            RWTexture2D<float4> outDiffP = ResourceDescriptorHeap[min(uavPack.w, NULL_VIEW_SLOT)];
            RWTexture2D<float4> outSpecP = ResourceDescriptorHeap[min(uavPack.x, NULL_VIEW_SLOT)];
            outDiffP[pix] = 0.0f;
            outSpecP[pix] = 0.0f;
        }
        else
        {
            RWTexture2D<float4> outDiffU = ResourceDescriptorHeap[min(uavPack.z, NULL_VIEW_SLOT)];
            RWTexture2D<float4> outSpecU = ResourceDescriptorHeap[min(uavPack.y, NULL_VIEW_SLOT)];
            outDiffU[pix] = 0.0f;
            outSpecU[pix] = 0.0f;
        }

        float clearDepth = asfloat(camBuf.Load(raw_off(camBase, 56u)));
        uint3 uavGbuf = t_tables.Load3(t1Base + 64u); // tab1 + 512, 544, 576
        RWTexture2D<float4> outLinearDepth = ResourceDescriptorHeap[min(uavGbuf.x, NULL_VIEW_SLOT)];
        RWTexture2D<float4> outNormalOct   = ResourceDescriptorHeap[min(uavGbuf.z, NULL_VIEW_SLOT)];
        outLinearDepth[pix] = clearDepth.xxxx;
        outNormalOct[pix]   = 0.0f;
        return;
    }

    // 3. Batch-load tab1 descriptor slots (6 Load4 + 1 Load3 replaces 27 scalar table loads).
    uint3 tab1_032 = t_tables.Load3(t1Base + 4u);  // +32 prevDepth, +64 gbufNorm, +96 curTrans
    uint4 tab1_128 = t_tables.Load4(t1Base + 16u); // +128 prevMeta, +160 prevSpec, +192 gbufRough, +224 halfDepthAo
    uint4 tab1_256 = t_tables.Load4(t1Base + 32u); // +256 giFlags,  +288 prevDiff, +320 prevHalf,  +352 curSpec
    uint4 tab1_384 = t_tables.Load4(t1Base + 48u); // +384 curHalf,  +416 prevTrans,+448 prevNorm,  +480 curDiff
    uint4 tab1_512 = t_tables.Load4(t1Base + 64u); // +512 outZ,     +544 outMeta,  +576 outNorm,   +608 outSpec2P
    uint4 tab1_640 = t_tables.Load4(t1Base + 80u); // +640 outSpecP, +672 outSpecU, +704 outDiffU,  +736 outDiffP
    uint4 tab1_768 = t_tables.Load4(t1Base + 96u); // +768 outSpecA, +800 outSpec2U,+832 outHalf,   +864 cbPrevVP

    const float2 uv = saturate((pixF + 0.5f) * screenParams.zw);

    // 4. Load current G-buffer, exposure, camera basis, and motion vector.
    Texture2D<float4> gbufNormTex  = ResourceDescriptorHeap[min(tab1_032.y, NULL_VIEW_SLOT)];
    Texture2D<float4> gbufRoughTex = ResourceDescriptorHeap[min(tab1_128.z, NULL_VIEW_SLOT)];
    Texture2D<float4> curDiffTex   = ResourceDescriptorHeap[min(tab1_384.w, NULL_VIEW_SLOT)];
    Texture2D<float4> gbufMatTex   = ResourceDescriptorHeap[min(table_word_at(t0Base, 1856u), NULL_VIEW_SLOT)];
    Texture2D<float4> mvTex        = ResourceDescriptorHeap[min(table_word_at(t0Base, 2080u), NULL_VIEW_SLOT)];

    uint expBase;
    ByteAddressBuffer expBuf = open_raw_word(table_word_at(t0Base, 736u), expBase);
    float2 expCur = asfloat(expBuf.Load2(raw_off(expBase, 0u)));

    float3 normRGB   = gbufNormTex.Load(int3(pix, 0)).xyz;
    uint   roughWord = asuint(gbufRoughTex.Load(int3(pix, 0)).x);
    uint   matFlags  = asuint(gbufMatTex.Load(int3(pix, 0)).y);
    float3 curDiff   = curDiffTex.Load(int3(pix, 0)).xyz * expCur.x;
    float2 mv        = mvTex.SampleLevel(s0, uv, 0.0f).xy;

    float4 cam8    = asfloat(camBuf.Load4(raw_off(camBase, 8u)));
    float4 cam24   = asfloat(camBuf.Load4(raw_off(camBase, 24u)));
    float3 cam40   = asfloat(camBuf.Load3(raw_off(camBase, 40u)));
    float2 mvScale = asfloat(camBuf.Load2(raw_off(camBase, 76u)));

    // Decode 24-bit packed 12+12 octahedral normal.
    uint3 n8 = uint3(255.0f * normRGB);
    uint n24 = n8.x | (n8.y << 8u) | (n8.z << 16u);
    float2 octRaw = mad(0.000488400517f, float2(n24 & 4095u, (n24 >> 12u) & 4095u), -1.0f);
    float3 N = decode_oct(octRaw);

    // Decode roughness and material surface class (branchless).
    uint roughBits3 = (roughWord >> 4u) & 7u;
    uint roughBits4 = roughWord & 15u;
    bool roughBit7  = ((roughWord >> 7u) & 1u) != 0u;
    float rough3 = (float)roughBits3 * 0.142857149f;
    float rough4 = (float)roughBits4 * 0.0666666701f;

    uint matId3 = matFlags & 7u;
    uint matId2 = matFlags & 3u;
    bool isMat1 = (matId2 == 1u);
    bool isMat2 = (matId3 == 2u);
    bool isMat1Or2 = isMat1 | isMat2;
    uint surfaceClass = select(isMat1, 1u,
        select(isMat2, 2u,
        select((matId3 == 3u) | ((matFlags & 64u) != 0u), 3u, 0u)));

    // Reconstruct linear depth and view/world-relative position.
    float2 ndc = float2(mad(uv.x, 2.0f, -1.0f), mad(uv.y, -2.0f, 1.0f));
    float linearZ = cam8.x / ((cam8.y + 1.0f) - depth);
    float3 rayDir = float3(
        mad(cam8.z,  ndc.x, mad(cam8.w,  ndc.y, cam24.x)),
        mad(cam24.y, ndc.x, mad(cam24.z, ndc.y, cam24.w)),
        mad(cam40.x, ndc.x, mad(cam40.y, ndc.y, cam40.z)));
    float3 pos = rayDir * linearZ;

    // Reprojected UV and gather coordinates.
    float2 prevUV = mad(mvScale, mv, uv);
    float2 prevPixF = mad(screenParams.xy, prevUV, -0.5f);
    float2 gatherUV = (floor(prevPixF) + 1.0f) * screenParams.zw;

    // 5. Temporal reprojection and diffuse GI accumulation.
    float4 reprojW = 0.0f;
    float3 diffOut = curDiff;
    bool   steadyBlended = false;
    bool   held = false;
    bool   beside = false;
    // The view rests on this pixel (HOLD_VIEW); where it moves, how far the last frame's pixels lie from this one's.
    bool   holdRests = true;
    int2   holdShift = int2(0, 0);
    bool   holdSpread = false;
    int4   holdX = 0;
    int4   holdY = 0;
    int    holdStored = 1;
    // For the counters: a memory still growing, and one whose newest frame weighs more than the plain mean gives it (C3HUNT).
    bool   grows = false;
    bool   leans = false;
    uint   holdMask = 0u;
    float  holdBlend = 0.0f;
    // The pixel's own part in the new light: less where the history is short, its like neighbours have the rest.
    float  holdOwn = 1.0f;
    float  blendFactor = 0.0f;
    float  specHistFactor = 1.0f;
    int    effHistCount = 1;
    float  negMaxPrevDepth = asfloat(0x80000000u);
    float  prevExp = 0.0f;

    bool reprojInBounds = (enableReproj != 0u) &
        (abs(mad(prevUV.x, 2.0f, -1.0f)) < 1.0f) &
        (abs(mad(prevUV.y, -2.0f, 1.0f)) < 1.0f);

    if (reprojInBounds)
    {
        Texture2D<float4> prevDepthTex = ResourceDescriptorHeap[min(tab1_032.x, NULL_VIEW_SLOT)];
        Texture2D<float4> prevNormTex  = ResourceDescriptorHeap[min(tab1_384.z, NULL_VIEW_SLOT)];
        Texture2D<float4> prevMetaTex  = ResourceDescriptorHeap[min(tab1_128.x, NULL_VIEW_SLOT)];

        float4 gPrevDepth = abs(prevDepthTex.GatherRed(s0, gatherUV));
        float4 gPrevNormX = prevNormTex.GatherRed(s0, gatherUV);
        float4 gPrevNormY = prevNormTex.GatherGreen(s0, gatherUV);
        uint4  gPrevMeta  = asuint(prevMetaTex.GatherRed(s0, gatherUV));

        // Reproject current position through previous view-projection to gauge parallax speed.
        uint cbPrevVPBase;
        ByteAddressBuffer cbPrevVP = open_cbv_word(tab1_768.w, cbPrevVPBase);
        float4 r0 = asfloat(cbPrevVP.Load4(min(cbPrevVPBase + 416u, RAW_MAX_OFFSET)));
        float4 r1 = asfloat(cbPrevVP.Load4(min(cbPrevVPBase + 432u, RAW_MAX_OFFSET)));
        float4 r2 = asfloat(cbPrevVP.Load4(min(cbPrevVPBase + 448u, RAW_MAX_OFFSET)));
        float4 r3 = asfloat(cbPrevVP.Load4(min(cbPrevVPBase + 464u, RAW_MAX_OFFSET)));

        float3 clipXYW = pos.x * r0.xyw + pos.y * r1.xyw + pos.z * r2.xyw + r3.xyw;
        float2 clipNdc = clipXYW.xy / clipXYW.z;
        float du = mad(-0.5f, clipNdc.x, prevUV.x - 0.5f);
        float dv = prevUV.y - mad(clipNdc.y, -0.5f, 0.5f);
        float uvDiff = sqrt(du * du + dv * dv);
        float motionFactor = saturate(999.999939f * uvDiff);
        float normalMotionTerm = saturate(250.0f * uvDiff);
        // A leaf by its sway in thousandths of the screen's height (see STEADY_MOTION above); never stricter than
        // motionFactor.
        float swayRows = length(float2(du, dv) * screenParams.xy) * screenParams.w;
        const bool leaf = is_leaf(matFlags);
        float steadyMotion = select(leaf,
                                    min(motionFactor, saturate(swayRows * (1000.0f / LEAF_SWAY))), motionFactor);
        // The view rests on this pixel: by the camera's matrices its point lay within HOLD_VIEW pixels of it in the
        // last frame, and the motion vector puts it within HOLD_OWN pixels of where the matrices do.
        float2 viewStep = (float2(mad(0.5f, clipNdc.x, 0.5f), mad(clipNdc.y, -0.5f, 0.5f)) - uv) * screenParams.xy;
        float2 ownStep = float2(du, dv) * screenParams.xy;
        holdRests = dot(viewStep, viewStep) < HOLD_VIEW * HOLD_VIEW;
        held = (dot(ownStep, ownStep) < HOLD_OWN * HOLD_OWN) & !leaf;
        holdShift = select(holdRests, int2(0, 0), int2(round(prevPixF - pixF)));
        [branch]
        if (held)
        {
            // (a metre in pixels: the view ray's change over one row, times the depth, is what one pixel covers)
            float covers = 2.0f * screenParams.w * length(float3(cam8.w, cam24.z, cam40.y)) * linearZ;
            HoldView view = { cam8, cam24, cam40, r0, r1, r2, r3 };
            beside = hold_beside(mvTex, depthTex, gbufMatTex, s0, int2(pix), int2(maxCoord), screenParams.zw, mvScale * screenParams.xy,
                                 viewStep, linearZ, 1.0f / max(covers, 1.0e-5f), holdRests, view);
        }

        float maxPrevDepth = max(max(gPrevDepth.w, gPrevDepth.z), max(gPrevDepth.x, gPrevDepth.y));
        negMaxPrevDepth = -maxPrevDepth;

        float2 cbMain256 = asfloat(cbMain.Load2(min(cbMainBase + 264u, RAW_MAX_OFFSET))); // +256 .zw
        float  depthRejSlow = asfloat(cbMain.Load(min(cbMainBase + 124u, RAW_MAX_OFFSET))); // +112 .w
        float  depthRejScale = select(motionFactor > 0.5f, cbMain256.x, depthRejSlow);
        float  depthBias = cbMain256.y;

        uint3 cbMain128 = cbMain.Load3(min(cbMainBase + 132u, RAW_MAX_OFFSET)); // +128 .yzw
        int   maxHistA = asint(cbMain128.x);
        int   maxHistB = asint(cbMain128.y);
        float normalRejParam = asfloat(cbMain128.z);

        // Vectorized 4-tap bilateral reprojection weights (Gather order: .w=(0,0), .z=(1,0), .x=(0,1), .y=(1,1)).
        int2 basePos = int2(prevPixF);
        int2 maxCoordI = int2(maxCoord);
        bool x0Ok = (basePos.x >= 0) & (basePos.x < maxCoordI.x);
        bool x1Ok = ((basePos.x + 1) >= 0) & ((basePos.x + 1) < maxCoordI.x);
        bool y0Ok = (basePos.y >= 0) & (basePos.y < maxCoordI.y);
        bool y1Ok = ((basePos.y + 1) >= 0) & ((basePos.y + 1) < maxCoordI.y);
        bool4 tapValid = and(bool4(x0Ok & y1Ok, x1Ok & y1Ok, x1Ok & y0Ok, x0Ok & y0Ok), (gPrevDepth != 0.0f));

        float invSafeZ = 1.0f / max(9.99999975e-06f, linearZ);
        float4 dz = gPrevDepth - linearZ;
        float4 relDz = min(abs(dz), abs(dz + depthBias)) * invSafeZ;
        uint4  tapClass = gPrevMeta >> 6u;
        float4 tapRough2 = (float4)((gPrevMeta >> 4u) & 3u) * 0.333333343f;
        float4 tapHist = (float4)(gPrevMeta & 15u);

        float4 disocc = select(tapClass == surfaceClass, saturate(relDz * depthRejScale), 1.0f);
        float accNormalConf = 0.0f;

        if (normalRejParam > 0.0f)
        {
            float4 ex = mad(gPrevNormX, 2.0f, -1.0f);
            float4 ey = mad(gPrevNormY, 2.0f, -1.0f);
            float4 nz = 1.0f - abs(ex) - abs(ey);
            float4 t  = saturate(-nz);
            float4 ox = ex + select(ex >= 0.0f, -t, t);
            float4 oy = ey + select(ey >= 0.0f, -t, t);
            float4 invL = rsqrt(ox * ox + oy * oy + nz * nz);
            float4 ndot = (ox * N.x + oy * N.y + nz * N.z) * invL;
            disocc = select(ndot < 0.75f, 1.0f, disocc);

            float normalMotionScale = normalRejParam * normalMotionTerm;
            float4 nConf = select(tapValid, saturate(100.0f * ((0.00999999978f - normalMotionScale) + ndot)), 0.0f);
            float maxNConf = max(max(nConf.x, nConf.y), max(nConf.z, nConf.w));
            accNormalConf = select((surfaceClass - 1u) < 2u, maxNConf, select(any(tapValid), 1.0f, 0.0f));
        }

        float2 f = frac(prevPixF);
        float2 omf = 1.0f - f;
        float4 bilinW = float4(omf.x * f.y, f.x * f.y, f.x * omf.y, omf.x * omf.y);
        reprojW = select(tapValid, bilinW * (1.0f - disocc), 0.0f);

        float wSum = reprojW.x + reprojW.y + reprojW.z + reprojW.w;
        // None of the four taps is this surface: the pixels around them are looked through
        // (steady_search). The one found stands in for the taps: the gathers below move to it with
        // all their weight on it, so the diffuse, specular and translucent histories and the
        // history's length are all that pixel's own.
        bool searched = false;
        // Not while the view moves on (driving): the road a car has just uncovered would take
        // the history of the shade beside it, and the shade would trail behind the car.
        // Where the memory holds, the like pixels of all four quarters stand in for the taps (hold_search): the gathers below
        // read these four pixels, weighed by their scores.
        [branch]
        if (held & holdRests & (wSum <= 0.0f) & (normalRejParam > 0.0f))
        {
            float4 foundW;
            float4 foundRelDz;
            float4 foundNdot;
            uint4  foundMeta;
            if (hold_search(prevDepthTex, prevNormTex, prevMetaTex, basePos, prevPixF, maxCoordI, linearZ, N, surfaceClass,
                            depthRejScale, depthBias, holdX, holdY, foundW, foundRelDz, foundNdot, foundMeta))
            {
                holdSpread = true;
                reprojW = foundW;
                wSum = foundW.x + foundW.y + foundW.z + foundW.w;
                relDz = foundRelDz;
                tapHist = (float4)(foundMeta & 15u);
                tapRough2 = (float4)((foundMeta >> 4u) & 3u) * 0.333333343f;
                float4 foundNConf = select(foundW > 0.0f,
                                           saturate(100.0f * ((0.00999999978f - normalRejParam * normalMotionTerm) + foundNdot)), 0.0f);
                accNormalConf = select((surfaceClass - 1u) < 2u,
                                       max(max(foundNConf.x, foundNConf.y), max(foundNConf.z, foundNConf.w)), 1.0f);
                negMaxPrevDepth = min(negMaxPrevDepth, -1.0f);
            }
        }
        [branch]
        if (!(held & holdRests) & (wSum <= 0.0f) & (normalRejParam > 0.0f) & (STEADY_MOTION < STEADY_STILL))
        {
            int2  foundAt;
            float foundRelDz;
            float foundNdot;
            uint  foundMeta;
            searched = steady_search(prevDepthTex, prevNormTex, prevMetaTex, basePos, prevPixF, maxCoordI, linearZ, N, surfaceClass,
                                     depthRejScale, depthBias, foundAt, foundRelDz, foundNdot, foundMeta);
            if (searched)
            {
                gatherUV = (float2(foundAt) + 1.0f) * screenParams.zw;
                reprojW = float4(0.0f, 0.0f, 0.0f, 1.0f);
                wSum = 1.0f;
                relDz = foundRelDz;
                tapHist = (float)(foundMeta & 15u);
                tapRough2 = (float)((foundMeta >> 4u) & 3u) * 0.333333343f;
                float foundNConf = saturate(100.0f * ((0.00999999978f - normalRejParam * normalMotionTerm) + foundNdot));
                accNormalConf = select((surfaceClass - 1u) < 2u, foundNConf, 1.0f);
                // (only its direction is used, by the view alignment below: never a zero length)
                negMaxPrevDepth = min(negMaxPrevDepth, -1.0f);
            }
        }
        if (wSum > 0.0f)
        {
            float invWSum = 1.0f / wSum;
            reprojW *= invWSum;

            // A count cannot be averaged over the four pixels: the one with the most weight gives it.
            float  topW = max(max(reprojW.x, reprojW.y), max(reprojW.z, reprojW.w));
            int    holdTop = (int)select(reprojW.w == topW, tapHist.w,
                                  select(reprojW.z == topW, tapHist.z, select(reprojW.x == topW, tapHist.x, tapHist.y)));
            int    histCount = (int)min(mem_frames((float)holdTop) + 1.5f, 15.0f);

            float4 depthPenalty = mad(-0.5f * saturate(64.0f * relDz), motionFactor, 1.0f);
            float reprojConf = dot(reprojW, depthPenalty) * accNormalConf;

            // Load previous exposure, previous diffuse history, and half-res bilateral AO.
            uint prevExpBase;
            ByteAddressBuffer prevExpBuf = open_raw_word(table_word_at(t0Base, 1216u), prevExpBase);
            prevExp = asfloat(prevExpBuf.Load(raw_off(prevExpBase, 0u)));

            Texture2D<float4> prevDiffTex = ResourceDescriptorHeap[min(tab1_256.y, NULL_VIEW_SLOT)];
            float4 gDiffR;
            float4 gDiffG;
            float4 gDiffB;
            hold_taps(prevDiffTex, gatherUV, holdSpread, holdX, holdY, gDiffR, gDiffG, gDiffB);
            float3 prevDiff = weighted_gather_rgb(reprojW, gDiffR, gDiffG, gDiffB) * prevExp;

            float3 cbMain512 = asfloat(cbMain.Load3(min(cbMainBase + 512u, RAW_MAX_OFFSET)));
            float  useRoughDisocc = asfloat(cbMain.Load(min(cbMainBase + 220u, RAW_MAX_OFFSET))); // +208 .w
            float  specHistScale  = asfloat(cbMain.Load(min(cbMainBase + 488u, RAW_MAX_OFFSET))); // +480 .z

            float conf = reprojConf;
            if (((matFlags & 23u) != 3u) & (useRoughDisocc > 0.0f) & !roughBit7 & (matId3 != 5u))
            {
                Texture2D<float4> halfDepthAoTex = ResourceDescriptorHeap[min(tab1_128.w, NULL_VIEW_SLOT)];
                float4 gHalfZ = halfDepthAoTex.GatherGreen(s1, uv);
                float2 halfF = frac(mad(cbMain512.xy, uv, -0.5f));
                float2 halfOmf = 1.0f - halfF;
                float invSafeZ2 = 1.0f / max(0.00100000005f, linearZ);

                float4 halfPass = select(abs(gHalfZ - linearZ) * invSafeZ2 < 0.0500000007f, 1.0f, 0.0f);
                float4 hw = halfPass * float4(
                    halfF.y * halfOmf.x,
                    halfF.x * halfF.y,
                    halfF.x * halfOmf.y,
                    halfOmf.x * halfOmf.y);

                float halfAo = 1.0f;
                if (any(hw > 0.0f))
                {
                    float4 gHalfAo = halfDepthAoTex.GatherRed(s1, uv);
                    halfAo = dot(gHalfAo, hw) / (hw.x + hw.y + hw.z + hw.w);
                }

                float ao1 = saturate(halfAo);
                float ao2 = ao1 * ao1;
                float ao4 = ao2 * ao2;
                float prevRough2 = dot(reprojW, tapRough2);
                float2 cbMain176 = asfloat(cbMain.Load2(min(cbMainBase + 184u, RAW_MAX_OFFSET))); // +176 .zw
                float invDenom = 1.0f / (cbMain176.x - cbMain176.y);
                invDenom = select(isinf(invDenom), abs(invDenom), invDenom);
                float roughRamp = saturate((abs(rough3 - prevRough2) - cbMain176.y) * invDenom);
                float roughMod = mad(cbMain512.z, rough3 - 1.0f, 1.0f);
                conf = (reprojConf * ao4) * roughRamp * roughMod;
            }

            float2 cbMain400 = asfloat(cbMain.Load2(min(cbMainBase + 400u, RAW_MAX_OFFSET)));
            float roughMod4 = select(isMat1Or2 & (cbMain400.x > 0.0f), mad(cbMain400.y, 1.0f - rough4, rough4), rough4);

            specHistFactor = specHistScale * roughMod4;
            effHistCount = min((int)max(1.0f, 16.0f * conf * specHistFactor), histCount);
            // Steadier indirect light: where the last frame reprojects onto this surface, at least
            // STEADY_FRAMES frames of it are kept (scaled by how well it reprojects, and never more
            // than the frames there are). The title's own rule leaves a frame or two beside vehicles
            // (probe responsiveness, occlusion change), and its one-sample gather shows as grain there.
            // On a surface that itself moves (a car), only STEADY_MOVING frames.
            int titleHist = effHistCount;
            float steadyFrames = lerp((float)STEADY_FRAMES, (float)STEADY_MOVING, saturate(STEADY_MOTION));
            int steady = (int)(steadyFrames * saturate(reprojConf));
            effHistCount = max(effHistCount, min(histCount, steady));
            // A history the search found is a pixel or two off: the floor's frames of it at most.
            effHistCount = select(searched, min(effHistCount, STEADY_FRAMES), effHistCount);
            // The floor holds only a history that still matches this frame's light. The title shortens
            // the history where the light changes, and on the road a moving car's shade has just left
            // the floor kept the old shade as a trail: the road is still while the car drives on, so
            // its own motion cannot tell this. Where the history lies outside the like pixels' gathers
            // around this one (their mean, give or take STEADY_CLIP of its standard errors), the title's own length
            // is used, with the history drawn into that range. A grainy gather has a wide spread, so
            // the grain the floor is for is not taken for a change.
            steadyBlended = true;
            float3 curUse = curDiff;
            float3 prevUse = prevDiff;
            bool floorUp = effHistCount > titleHist;
            [branch]
            if (!held & (floorUp | (effHistCount <= STEADY_FILL)))
            {
                float3 mean;
                float3 spread;
                float  n;
                steady_moments(curDiffTex, depthTex, gbufMatTex, int2(pix), int2(maxCoord), curDiff, linearZ, cam8.xy, surfaceClass, expCur.x,
                               mean, spread, n);
                float3 prevC = steady_comp(prevDiff);
                float3 room = mad(STEADY_CLIP * rsqrt(n), spread, mad(STEADY_CLIP_REL, mean, 9.99999975e-05f));
                if (floorUp & (n >= STEADY_CLIP_MIN) & any(abs(prevC - mean) > room))
                {
                    effHistCount = titleHist;
                    prevUse = steady_expand(clamp(prevC, mean - room, mean + room));
                }
                // With next to no history even so, the gather is averaged over its neighbours.
                if (effHistCount <= STEADY_FILL)
                {
                    curUse = steady_expand(mean);
                }
            }
            float frames = (float)effHistCount;
            const float turn = even_turn(FRAME);
            [branch]
            if (held)
            {
                [branch]
                if (holdTop >= MEM_WHOLE)
                {
                    Texture2D<float4> flagsTex = ResourceDescriptorHeap[min(tab1_256.x, NULL_VIEW_SLOT)];
                    uint flags = asuint(flagsTex.Load(int3(pix, 0)).y);
                    Texture2D<float4> glossTex = ResourceDescriptorHeap[min(tab1_256.w, NULL_VIEW_SLOT)];
                    Texture2D<float4> glossWas = ResourceDescriptorHeap[min(tab1_128.y, NULL_VIEW_SLOT)];
                    Texture2D<float4> transTex = ResourceDescriptorHeap[min(tab1_032.z, NULL_VIEW_SLOT)];
                    Texture2D<float4> transWas = ResourceDescriptorHeap[min(tab1_384.y, NULL_VIEW_SLOT)];
                    uint toneBase;
                    ByteAddressBuffer tone = open_cbv_word(table_word_at(t0Base, 3840u), toneBase);
                    Texture2D<float4> toneTex = ResourceDescriptorHeap[min(table_word_at(t0Base, 2560u), NULL_VIEW_SLOT)];
                    float toneScale = asfloat(tone.Load(min(toneBase + 144u, RAW_MAX_OFFSET))) * toneTex.Load(int3(0, 0, 0)).x;
                    float lasting = mem_lasting(curDiffTex, glossTex, transTex, flagsTex, (flags & 4u) != 0u, (flags & 8u) != 0u,
                                                prevDiffTex, glossWas, transWas, depthTex, gbufMatTex, prevDepthTex, prevMetaTex,
                                                int2(pix), int2(maxCoord), holdShift, linearZ, cam8.xy, surfaceClass, expCur.x, prevExp, toneScale,
                                                (float)holdTop - MEM_MID, turn);
                    // Beside something that moves by itself the light is taken as changing.
                    lasting = select(beside, select(lasting < 0.0f, -MEM_MOST, MEM_MOST), lasting);
                    float least = 1.0f / lerp((float)HOLD_FRAMES, (float)HOLD_MOVING_FRAMES, saturate(length(viewStep) / HOLD_VIEW));
                    float share = abs(lasting) / MEM_MOST;
                    share *= share;
                    frames = 1.0f / lerp(least, 1.0f / MEM_LEAST, share * share);
                    holdStored = clamp((int)floor(MEM_MID + lasting + turn), MEM_WHOLE, 15);
                }
                else
                {
                    // Still growing: its count goes on as the plain mean's, the later frames weigh more (C3HUNT).
                    float count = mem_frames((float)holdTop) + 1.0f;
                    count = select(beside, min(count, HOLD_BESIDE), count);
                    frames = mem_growing(count);
                    holdStored = (int)floor(mem_state(count) + turn);
                    holdStored = select(holdStored >= MEM_WHOLE, (int)floor(MEM_MID + turn), holdStored);
                    grows = true;
                    leans = frames < count;
                }
                // A history off by a pixel or two (the view moves) counts the floor's frames at the most.
                frames = select(searched, min(frames, (float)STEADY_FRAMES), frames);
                effHistCount = (int)min(frames + 0.5f, 15.0f);
                prevUse = prevDiff;
                curUse = curDiff;
                holdOwn = saturate((frames - 1.0f) / (float)STEADY_FILL);
                [branch]
                if (holdOwn < 1.0f)
                {
                    float3 mean;
                    near_mean(curDiffTex, depthTex, gbufMatTex, int2(pix), int2(maxCoord), curDiff, linearZ, cam8.xy, surfaceClass, expCur.x,
                              mean, holdMask);
                    curUse = lerp(steady_expand(mean), curDiff, holdOwn);
                }
            }
            else
            {
                holdStored = (int)floor(mem_state((float)effHistCount) + turn);
            }
            int clampedHist = min(select(isMat1Or2, maxHistB, maxHistA), effHistCount);
            blendFactor = 1.0f - (1.0f / (float)clampedHist);
            // The half-size picture of section 9 keeps this length.
            holdBlend = blendFactor;
            blendFactor = select(held, 1.0f - 1.0f / frames, blendFactor);

            // Perceptually compressed HDR temporal blend for diffuse GI.
            float3 prevComp = select(prevUse  > 1.0f, sqrt(prevUse),  prevUse);
            float3 curComp  = select(curUse   > 1.0f, sqrt(curUse),   curUse);
            float3 blended  = lerp(curComp, prevComp, blendFactor);
            diffOut = select(blended > 1.0f, blended * blended, blended);
        }
    }

#ifdef LARP_COUNTS
    // (the .inputs file's two sums; a wave is a group, and most groups have none)
    const uint growing = WaveActiveCountBits(grows);
    [branch]
    if (growing != 0u)
    {
        const uint leaning = WaveActiveCountBits(leans);
        if (WaveIsFirstLane())
        {
            uint64_t before;
            larp_counts.InterlockedAdd64(0x9b8b8u, uint64_t(growing), before);
            [branch]
            if (leaning != 0u)
            {
                larp_counts.InterlockedAdd64(0x9b8c0u, uint64_t(leaning), before);
            }
        }
    }
#endif

    // No history at all (off screen last frame, or just uncovered): the same average.
    [branch]
    if (!steadyBlended)
    {
        diffOut = steady_fill(curDiffTex, depthTex, gbufMatTex, int2(pix), int2(maxCoord), curDiff, linearZ, cam8.xy, surfaceClass, expCur.x);
    }

    // 6. Store diffuse GI, signed linear depth, octahedral normal, and packed history metadata.
    float3 diffFinal = diffOut * expCur.y;
    Texture2D<float4> giFlagsTex = ResourceDescriptorHeap[min(tab1_256.x, NULL_VIEW_SLOT)];
    uint giFlags = asuint(giFlagsTex.Load(int3(pix, 0)).y);
    bool hasSpec  = ((giFlags >> 2u) & 1u) != 0u;
    bool hasTrans = (giFlags & 8u) != 0u;

    if (packFlag != 0u)
    {
        RWTexture2D<float4> outDiffP = ResourceDescriptorHeap[min(tab1_640.w, NULL_VIEW_SLOT)];
        // Where held: up or down by the remainder, so that a move of less than half a step a frame is not lost.
        outDiffP[pix] = asfloat(select(held, pack_rgb9e5_dice(diffFinal, round_at(uint2(pix), 0u, FRAME)),
                                       pack_rgb9e5(diffFinal))).xxxx;
    }
    else
    {
        RWTexture2D<float4> outDiffU = ResourceDescriptorHeap[min(tab1_640.z, NULL_VIEW_SLOT)];
        outDiffU[pix] = float4(diffFinal, 0.0f);
    }

    RWTexture2D<float4> outLinearDepth = ResourceDescriptorHeap[min(tab1_512.x, NULL_VIEW_SLOT)];
    RWTexture2D<float4> outMeta        = ResourceDescriptorHeap[min(tab1_512.y, NULL_VIEW_SLOT)];
    RWTexture2D<float4> outNormalOct   = ResourceDescriptorHeap[min(tab1_512.z, NULL_VIEW_SLOT)];

    outLinearDepth[pix] = select(hasSpec, -linearZ, linearZ).xxxx;
    outNormalOct[pix]   = float4(encode_oct_unorm(N), 0.0f, 0.0f);

    uint rough2Packed = (uint)(0.428571463f * (float)roughBits3);
    uint metaWord = (surfaceClass << 6u) | (rough2Packed << 4u) | (uint)clamp(holdStored, 1, 15);
    outMeta[pix] = asfloat(metaWord).xxxx;

    // Lazily compute shared tonemap parameters and view-ray alignment only when needed.
    uint cbTonemapBase;
    ByteAddressBuffer cbTonemap = open_cbv_word(table_word_at(t0Base, 3840u), cbTonemapBase);
    uint packSpecFlag = cbTonemap.Load(min(cbTonemapBase + 672u, RAW_MAX_OFFSET));

    float tonemapScale = 0.0f;
    float viewAlign = 0.0f;
    // How far the view turned around this point since the last frame, in radians.
    float viewTurn = 1.0f;
    if (hasSpec | (hasTrans & (blendFactor > 0.0f)))
    {
        Texture2D<float4> expLutTex = ResourceDescriptorHeap[min(table_word_at(t0Base, 2560u), NULL_VIEW_SLOT)];
        tonemapScale = asfloat(cbTonemap.Load(min(cbTonemapBase + 144u, RAW_MAX_OFFSET))) * expLutTex.Load(int3(0, 0, 0)).x;

        if (blendFactor > 0.0f)
        {
            float3 pr0 = asfloat(cbMain.Load3(min(cbMainBase + 336u, RAW_MAX_OFFSET)));
            float3 pr1 = asfloat(cbMain.Load3(min(cbMainBase + 352u, RAW_MAX_OFFSET)));
            float3 pr2 = asfloat(cbMain.Load3(min(cbMainBase + 368u, RAW_MAX_OFFSET)));
            float2 prevNdc = float2(mad(prevUV.x, 2.0f, -1.0f), mad(prevUV.y, -2.0f, 1.0f));
            float3 prevRay = float3(
                mad(pr0.x, prevNdc.x, mad(pr0.y, prevNdc.y, pr0.z)),
                mad(pr1.x, prevNdc.x, mad(pr1.y, prevNdc.y, pr1.z)),
                mad(pr2.x, prevNdc.x, mad(pr2.y, prevNdc.y, pr2.z)));
            float3 prevDir = normalize(prevRay * negMaxPrevDepth);
            float3 curDir  = normalize(pos);
            viewAlign = saturate((-dot(curDir, prevDir) - 0.995000005f) * 200.000198f);
            viewTurn = length(curDir + prevDir);
        }
    }

    // 7. Specular GI temporal accumulation.
    if (hasSpec)
    {
        Texture2D<float4> curSpecTex = ResourceDescriptorHeap[min(tab1_256.w, NULL_VIEW_SLOT)];
        float3 curSpec = curSpecTex.Load(int3(pix, 0)).xyz * expCur.x;
        float3 tmSpec  = tonemap_fwd(curSpec, tonemapScale);

        // Where the memory holds: the like neighbours' mean while the history is short, as the matte light.
        [branch]
        if ((holdOwn < 1.0f) & (holdMask != 0u))
        {
            tmSpec = lerp(hold_fill(curSpecTex, int2(pix), int2(maxCoord), tmSpec, holdMask, expCur.x, tonemapScale), tmSpec, holdOwn);
        }
        if (blendFactor > 0.0f)
        {
            Texture2D<float4> prevSpecTex = ResourceDescriptorHeap[min(tab1_128.y, NULL_VIEW_SLOT)];
            float4 gSpecR;
            float4 gSpecG;
            float4 gSpecB;
            hold_taps(prevSpecTex, gatherUV, holdSpread, holdX, holdY, gSpecR, gSpecG, gSpecB);
            float3 prevSpec = weighted_gather_rgb(reprojW, gSpecR, gSpecG, gSpecB) * prevExp;
            float3 tmPrevSpec = tonemap_fwd(prevSpec, tonemapScale);
            // The matte light's own length, not cut by the title's factor for the glossy history.
            float specKeep = (holdBlend * specHistFactor) * viewAlign;
            // Under a wide lobe as long as the matte light, else until the view has turned by HOLD_LAG.
            float glossFrames = clamp(HOLD_LAG / max(viewTurn, 0.0000099999997f), 1.0f, (float)HOLD_MOVING_FRAMES);
            float glossKeep = select(rough4 >= HOLD_ROUGH, blendFactor, min(blendFactor, 1.0f - 1.0f / glossFrames));
            specKeep = select(held, max(specKeep, glossKeep * viewAlign), specKeep);
            tmSpec = lerp(tmSpec, tmPrevSpec, specKeep);
        }

        float3 specFinal = tonemap_inv(tmSpec, tonemapScale) * expCur.y;
        // Where the glossy light is held: onto the 11/11/10-bit copy's grid by the remainder. The copy is what comes
        // back as next frame's history, and its own conversion would cut the value off downward every frame.
        specFinal = select(held, hold_round_copy(specFinal, round_at(uint2(pix), 2869860233u, FRAME)), specFinal);

        if (packSpecFlag != 0u)
        {
            RWTexture2D<float4> outSpec2P = ResourceDescriptorHeap[min(tab1_512.w, NULL_VIEW_SLOT)];
            outSpec2P[pix] = asfloat(pack_rgb9e5(specFinal)).xxxx;
        }
        else
        {
            RWTexture2D<float4> outSpec2U = ResourceDescriptorHeap[min(tab1_768.y, NULL_VIEW_SLOT)];
            outSpec2U[pix] = float4(specFinal, 0.0f);
        }

        RWTexture2D<float4> outSpecAlways = ResourceDescriptorHeap[min(tab1_768.x, NULL_VIEW_SLOT)];
        outSpecAlways[pix] = float4(specFinal, 0.0f);
    }

    // 8. Secondary specular / translucent GI temporal accumulation.
    float3 transFinal = 0.0f;
    float  transDice = 0.5f;
    if (hasTrans)
    {
        Texture2D<float4> curTransTex = ResourceDescriptorHeap[min(tab1_032.z, NULL_VIEW_SLOT)];
        float3 transVal = curTransTex.Load(int3(pix, 0)).xyz * expCur.x;
        transDice = round_at(uint2(pix), 1181783497u, FRAME);

        [branch]
        if ((holdOwn < 1.0f) & (holdMask != 0u) & (blendFactor > 0.0f))
        {
            uint   transMask = trans_mask(giFlagsTex, int2(pix), int2(maxCoord), holdMask);
            float3 tmOwn = tonemap_fwd(transVal, tonemapScale);
            transVal = tonemap_inv(lerp(hold_fill(curTransTex, int2(pix), int2(maxCoord), tmOwn, transMask, expCur.x, tonemapScale), tmOwn, holdOwn),
                                   tonemapScale);
        }
        if (blendFactor > 0.0f)
        {
            Texture2D<float4> prevTransTex = ResourceDescriptorHeap[min(tab1_384.y, NULL_VIEW_SLOT)];
            float4 gTR;
            float4 gTG;
            float4 gTB;
            hold_taps(prevTransTex, gatherUV, holdSpread, holdX, holdY, gTR, gTG, gTB);
            float4 tw = select((gTR + gTG + gTB) > 0.0f, reprojW, 0.0f);
            float twSum = tw.x + tw.y + tw.z + tw.w;
            if (twSum > 0.0f)
            {
                float3 prevTransRaw = weighted_gather_rgb(tw, gTR, gTG, gTB) / twSum;
                if (any(prevTransRaw > 0.0f))
                {
                    float3 tmTrans     = tonemap_fwd(transVal, tonemapScale);
                    float3 tmPrevTrans = tonemap_fwd(prevTransRaw * prevExp, tonemapScale);
                    float transKeep = (holdBlend * specHistFactor) * viewAlign;
                    tmTrans = lerp(tmTrans, tmPrevTrans, select(held, max(transKeep, blendFactor * viewAlign), transKeep));
                    transVal = tonemap_inv(tmTrans, tonemapScale);
                }
            }
        }

        transFinal = transVal * expCur.y;
    }

    if (packSpecFlag != 0u)
    {
        RWTexture2D<float4> outSpecP = ResourceDescriptorHeap[min(tab1_640.x, NULL_VIEW_SLOT)];
        // Where held: by the remainder, as the matte light.
        uint transPacked = select(held, pack_rgb9e5_dice(transFinal, transDice), pack_rgb9e5(transFinal));
        outSpecP[pix] = select(hasTrans, asfloat(transPacked).xxxx, 0.0f);
    }
    else
    {
        RWTexture2D<float4> outSpecU = ResourceDescriptorHeap[min(tab1_640.y, NULL_VIEW_SLOT)];
        outSpecU[pix] = float4(transFinal, 0.0f);
    }

    // 9. Half-resolution 6-5-5 temporal accumulation (even pixels only).
    if (((pix.x | pix.y) & 1u) == 0u)
    {
        uint2 halfPix = pix >> 1u;
        Texture2D<float4> curHalfTex = ResourceDescriptorHeap[min(tab1_384.x, NULL_VIEW_SLOT)];
        uint cur16 = asuint(curHalfTex.Load(int3(halfPix, 0)).x);
        float3 c = float3(
            saturate((float)(cur16 & 63u) * 0.0158730168f),
            saturate((float)((cur16 >> 6u) & 31u) * 0.0322580636f),
            saturate((float)((cur16 >> 11u) & 31u) * 0.0322580636f));

        if ((saturate(prevUV.x) == prevUV.x) & (saturate(prevUV.y) == prevUV.y))
        {
            uint2 prevHalfPix = uint2(round(prevPixF * 0.5f));
            Texture2D<float4> prevHalfTex = ResourceDescriptorHeap[min(tab1_256.z, NULL_VIEW_SLOT)];
            uint prev16 = asuint(prevHalfTex.Load(int3(prevHalfPix, 0)).x);
            float3 p = float3(
                saturate((float)(prev16 & 63u) * 0.0158730168f),
                saturate((float)((prev16 >> 6u) & 31u) * 0.0322580636f),
                saturate((float)((prev16 >> 11u) & 31u) * 0.0322580636f));
            c = lerp(c, p, holdBlend);
        }

        uint p0 = (uint)(63.0f * saturate(c.x));
        uint p1 = (uint)(31.0f * saturate(c.y));
        uint p2 = (uint)(31.0f * saturate(c.z));
        uint packed16 = p0 | (p1 << 6u) | (p2 << 11u);

        RWTexture2D<float4> outHalfTex = ResourceDescriptorHeap[min(tab1_768.z, NULL_VIEW_SLOT)];
        outHalfTex[halfPix] = asfloat(packed16).xxxx;
    }
}
