// Where a pixel of the lamps' shadow atlas finds what it had in the last frame: one place for the five traces, here and in
// ../replace-nort. C3HUNT; docs/topics/lamp-shadows.md "What a lamp's shadow remembers".
//
// The title goes back along the motion vector and takes ONE of the four pixels around that point, by a lot weighted as a
// bilinear read is, and keeps it if the line from there to here passes within 36 pixels' width of the line to the lamp (6 on
// what can move by itself: below). At a ray in eight pixels a frame a pixel lives on what it took for many frames:
// - each frame of a moving camera shifts every row of a shadow's slanted edge by a lot of its own, and the steps stay;
// - floor that comes out from behind a chair's leg takes the leg's own light: the leg stands between the floor and the lamp,
//   so the line passes, and the lit patch stays in the leg's shadow.
// Ours, by the word lamp_history_mode:
//   0  the title's rule (the programs' own code)
//   1  all four, each held to the title's test, by their bilinear weights
//   2  that, and what stands still in the world takes nothing from a point off its own surface
//   3  that, but only where the title does not mark the material as something that can move by itself. A person who walks
//      towards the camera or away from it stands still by the test of 2 (lamp_history_stands): where he is in the picture
//      hardly changes. His skin was off its own plane by what he walked, so 2 takes nothing. (No run has shown it yet.)
//   4  2, and a tile keeps its memory whatever moves (lamp_history_moves): not a rule to play by, a switch to look with
// The mark is the material's byte in the stencil plane. The title's code makes it of the kind of thing drawn (0x14008eee0,
// 0x144de6130): bit 6 with 1 a person, with 2 a vehicle, alone an object of its own (furniture, loose things). What belongs to
// the map has the map's own number without bit 6: 3 its leaves, 0 and 4 most of the rest, 2 here and there. The traces hand the
// depth on below 0 for bit 6, 1 and 2; so ground, walls and leaves are held to their surface by 3 as by 2.
// The rest is as the title has it: a pixel with a ray mixes it in by 1 / min(3, frames + 1), one without keeps what it took,
// one that found nothing says so and is filled from its neighbours' rays.
//
// Before the include: LAMP_HISTORY_LIST (the tables' lists, t252 space1) and LAMP_HISTORY_SAMPLER (the pass's s1), or the four
// reads below (the card test, crates/larp-gpu/src/shader_replace/lamp_tests.rs); after lamp_atlas.hlsli and the include that
// brings heap_tex2d, heap_srv_raw, shifted and table_cbv.

#ifndef LARP_LAMP_HISTORY_INCLUDED
#define LARP_LAMP_HISTORY_INCLUDED

#ifndef LAMP_HISTORY_TEXEL
uint lamp_history_entry(uint at) { return asuint(asfloat(LAMP_HISTORY_LIST.Load<uint>((at >> 5u) * 4u))); }
uint lamp_history_slot(uint at) { return min(lamp_history_entry(at), 999999u); }
uint lamp_history_raw(uint slot, uint byte) { return heap_srv_raw(slot).Load<uint>(shifted(slot, byte)); }
// By the byte of the view in the title's table: a texel, a sample's x, a word of a buffer, a row of constants.
#define LAMP_HISTORY_TEXEL(at, place) heap_tex2d(lamp_history_slot(at)).Load(int3(place, 0))
#define LAMP_HISTORY_SAMPLE(at, uv) heap_tex2d(lamp_history_slot(at)).SampleLevel(LAMP_HISTORY_SAMPLER, uv, 0.0f).x
#define LAMP_HISTORY_WORD(at, byte) lamp_history_raw(lamp_history_slot(at), byte)
#define LAMP_HISTORY_ROW(at, row) table_cbv(lamp_history_entry(at), row)
#endif

static const uint LAMP_HISTORY_SURFACE = 2u; // from this one on the surface counts
static const uint LAMP_HISTORY_MARKED = 3u;
static const uint LAMP_HISTORY_KEEPS = 4u;
// The word's other bits (crates/larp-gpu/src/lamphistory.rs): count what the rule does.
static const uint LAMP_HISTORY_RULE = 0xffu;
static const uint LAMP_HISTORY_COUNTED = 0x100u;
// A neighbour that weighs less is left out: with the camera still one is left, the pixel itself.
static const float LAMP_HISTORY_LEAST = 1.0f / 32.0f;
// A point is on the pixel's surface up to so many pixels' width off its plane, and one more as the two lie farther apart (a
// surface seen at a slant, whose normal is a bumpy one's).
static const float LAMP_HISTORY_OFF = 2.0f;
static const float LAMP_HISTORY_SLANT = 0.1f;

// Whether a pixel says that its tile forgets (all bits: yes, 0: no). The title's word for it is given when what casts the shadow, or the
// lamp, moves by more than so many pixels' width a frame (8 at a ray in eight, fewer with more rays), and at a cut.
uint lamp_history_moves(uint word, uint title)
{
    return ((word & LAMP_HISTORY_RULE) == LAMP_HISTORY_KEEPS) ? 0u : title;
}

// What a whole tile shares.
static uint lamp_history_mode = 0u;
static uint2 lamp_history_tables = 0u;  // the title's tables: user data 4 and 5
static uint4 lamp_history_lamp = 0u;    // the lamp's columns in the last frame, first and last; its place in the tiles' table
static float4 lamp_history_size = 0.0f; // the picture's size, and 1 / it
static float lamp_history_width = 0.0f; // a pixel's width at the depth of 1
static float3x3 lamp_history_now = 0.0f; // the rows from (x, y, 1) of the picture to the world, from the camera
static float3 lamp_history_moved = 0.0f; // how far the camera has moved
static float3x3 lamp_history_before = 0.0f; // the last frame's rows
static uint lamp_history_across = 1u;   // the atlas's tiles in a row

#ifdef LARP_DEV_COUNTS
// What the rule does, for a dev build alone (the `dev` lines of the traces' .inputs files), as sums of pixels with a block to each
// of the rules 1 to 3: what kept its memory, what lost it to the surface alone and what found nothing, of what the title marks and
// of all else; the first two again of all else from 30 m on. All that asked comes first: no copy has a part without it.
RWByteAddressBuffer larp_counts : register(u252, space1);
static const uint LAMP_HISTORY_SUMS_AT = 0x9b7e0u;
static const uint LAMP_HISTORY_SUMS = 9u;
static const float LAMP_HISTORY_FAR = 30.0f;
static bool lamp_history_counted = false;

void lamp_history_count(float depth, uint found)
{
    if (!lamp_history_counted)
    {
        return;
    }
    // (A byte a sum: a wave has fewer lanes than one holds.)
    const uint one = (1u << (8u * found)) | 0x1000000u;
    const uint3 made = WaveActiveSum(uint3((depth < 0.0f) ? one : 0u, (depth < 0.0f) ? 0u : one, (depth < LAMP_HISTORY_FAR) ? 0u : one));
    if (WaveIsFirstLane())
    {
        const uint3 kept = made & 0xffu, refused = (made >> 8u) & 0xffu, nothing = (made >> 16u) & 0xffu, asked = made >> 24u;
        const uint sums[LAMP_HISTORY_SUMS] = { asked.x + asked.y, kept.x, refused.x, nothing.x, kept.y, refused.y, nothing.y, kept.z, refused.z };
        const uint at = LAMP_HISTORY_SUMS_AT + 8u * LAMP_HISTORY_SUMS * (lamp_history_mode - 1u);
        [unroll] for (uint k = 0u; k < LAMP_HISTORY_SUMS; ++k)
        {
            if (sums[k] != 0u)
            {
                uint64_t before;
                larp_counts.InterlockedAdd64(at + 8u * k, uint64_t(sums[k]), before);
            }
        }
    }
}
#endif

void lamp_history_begin(uint word, uint2 tables, uint lamp)
{
    lamp_history_mode = word & LAMP_HISTORY_RULE;
#ifdef LARP_DEV_COUNTS
    lamp_history_counted = (word & LAMP_HISTORY_COUNTED) != 0u && lamp_history_mode != 0u && lamp_history_mode < LAMP_HISTORY_KEEPS;
#endif
    [branch] if (lamp_history_mode != 0u)
    {
        const uint a = tables.x, b = tables.y, at = lamp * 8u;
        lamp_history_tables = tables;
        lamp_history_lamp = uint4(LAMP_HISTORY_WORD(b + 128u, at), LAMP_HISTORY_WORD(b + 128u, at + 4u), LAMP_HISTORY_WORD(b + 160u, at),
            LAMP_HISTORY_WORD(b + 160u, at + 4u));
        lamp_history_size = asfloat(uint4(LAMP_HISTORY_WORD(b + 192u, 68u), LAMP_HISTORY_WORD(b + 192u, 72u), LAMP_HISTORY_WORD(b + 192u, 76u),
            LAMP_HISTORY_WORD(b + 192u, 80u)));
        lamp_history_width = 2.0f * asfloat(LAMP_HISTORY_WORD(b + 192u, 4u)) / lamp_history_size.y;
        for (uint i = 0u; i < 3u; ++i)
        {
            const uint row = 16u + 12u * i;
            lamp_history_now[i] = asfloat(uint3(LAMP_HISTORY_WORD(b + 192u, row), LAMP_HISTORY_WORD(b + 192u, row + 4u), LAMP_HISTORY_WORD(b + 192u, row + 8u)));
            lamp_history_before[i] = LAMP_HISTORY_ROW(a + 5824u, i).xyz;
        }
        lamp_history_moved = LAMP_HISTORY_ROW(a + 5824u, 3u).xyz;
        lamp_history_across = max(asuint(LAMP_HISTORY_ROW(a + 5696u, 5u).x), 1u);
    }
}

// Whether what is seen at `here` (from the last frame's camera) stands still in the world: its motion vector then leads to
// `seen`, where the last frame's camera had that very point. (So does the vector of what comes straight at the camera.)
bool lamp_history_stands(float3 here, float2 seen)
{
    const float3x3 columns = transpose(lamp_history_before);
    const float2 at = float2(dot(here, cross(columns[1], columns[2])), dot(here, cross(columns[2], columns[0]))) / dot(here, cross(columns[0], columns[1]));
    const float2 off = float2(0.5f + 0.5f * at.x, 0.5f - 0.5f * at.y) * lamp_history_size.xy - seen;
    return all(abs(off) < 1.5f);
}

// The pixel's normal, as the traces take it from the title's picture of normals.
float3 lamp_history_normal(uint2 pixel)
{
    const float4 stored = LAMP_HISTORY_TEXEL(lamp_history_tables.x + 4672u, pixel);
    const uint3 bytes = uint3(255.0f * stored.yzw + 0.5f);
    const uint word = bytes.x | (bytes.y << 8u) | (bytes.z << 16u);
    const float2 flat = float2(word & 4095u, (word >> 12u) & 4095u) * (2.0f / 4095.0f) - 1.0f;
    const float up = 1.0f - abs(flat.x) - abs(flat.y);
    const float fold = saturate(-up);
    return normalize(float3(flat.x + ((0.0f <= flat.x) ? -fold : fold), flat.y + ((0.0f <= flat.y) ? -fold : fold), up));
}

struct LampHistory
{
    float visibility;
    float frames;
    uint missing; // all bits: nothing was found; a pixel without a ray is then filled from its neighbours
};

// `back`: where the motion vector leads, in pixels less a half; `depth`: along the view, below 0 on what the title marks as
// something that can move by itself; `centre`: the pixel's own; `to_lamp`: of length 1; `ray`: this frame's answer at the pixel
// or beside it; `traced`: at it. `found`: 0 what it had, 1 nothing, for the surface's sake alone, 2 nothing.
LampHistory lamp_history_find(float2 back, float depth, float2 centre, float3 to_lamp, float ray, bool traced, out uint found)
{
    LampHistory got;
    got.visibility = ray;
    got.frames = 1.0f;
    got.missing = 0u;
    found = 2u;
    // (The title's test, a column of the lamp's: whoever fails it is new and is not filled.)
    const uint column = uint(max(back.x, 0.0f));
    if (column < lamp_history_lamp.x || column > lamp_history_lamp.y)
    {
        return got;
    }
    const float far = abs(depth);
    const float width = lamp_history_width * far;
    const float3 on = float3(2.0f * centre.x * lamp_history_size.z - 1.0f, 1.0f - 2.0f * centre.y * lamp_history_size.w, 1.0f);
    const float3 here = lamp_history_moved + mul(lamp_history_now, on) * far;
    const bool holds = lamp_history_mode >= LAMP_HISTORY_SURFACE && !(lamp_history_mode == LAMP_HISTORY_MARKED && depth < 0.0f) &&
        lamp_history_stands(here, back + 0.5f);
    float3 normal = 0.0f;
    [branch] if (holds)
    {
        normal = lamp_history_normal(uint2(centre));
    }
    const float2 whole = floor(back);
    const float2 part = back - whole;
    const int2 first = int2(whole);
    float light = 0.0f, weight = 0.0f, most = 0.0f, frames = 0.0f;
    [loop] for (uint k = 0u; k < 4u; ++k)
    {
        const int2 by = int2(k & 1u, k >> 1u);
        const float2 share = lerp(1.0f - part, part, float2(by));
        const float w = share.x * share.y;
        const int2 at = first + by;
        const float2 uv = (float2(at) + 0.5f) * lamp_history_size.zw;
        if (w < LAMP_HISTORY_LEAST || uint(at.x) < lamp_history_lamp.x || uint(at.x) > lamp_history_lamp.y || any(abs(uv * 2.0f - 1.0f) >= 1.0f))
        {
            continue;
        }
        const int2 inside = (first & 7) + by;
        const int2 tile = ((int2(lamp_history_lamp.zw) + first) >> 3) + (inside >> 3);
        const uint entry = asuint(LAMP_HISTORY_TEXEL(lamp_history_tables.y + 320u, tile).x);
        if (entry == 0xffffffffu)
        {
            continue;
        }
        float had;
        uint count;
        [branch] if (entry > 255u)
        {
            const uint place = entry - 256u;
            const uint2 corner = uint2(place % lamp_history_across, place / lamp_history_across) * 8u;
            const uint byte = asuint(LAMP_HISTORY_TEXEL(lamp_history_tables.y + 224u, corner + uint2(inside & 7)).x);
            had = lamp_atlas_visibility(byte);
            count = lamp_atlas_history(byte);
        }
        else
        {
            had = float(entry) * (1.0f / 255.0f);
            count = asuint(LAMP_HISTORY_TEXEL(lamp_history_tables.y + 352u, tile).x);
        }
        if (count == 0u)
        {
            continue;
        }
        const float3 then = float3(uv.x * 2.0f - 1.0f, 1.0f - 2.0f * uv.y, 1.0f);
        const float3 from = here - mul(lamp_history_before, then) * abs(LAMP_HISTORY_SAMPLE(lamp_history_tables.y + 256u, uv));
        const float along = dot(from, to_lamp);
        const float apart = dot(from, from);
        if (!(sqrt(max(apart - along * along, 0.0f)) < width * ((depth < 0.0f) ? 6.0f : 36.0f)))
        {
            continue;
        }
        if (holds && abs(dot(from, normal)) > width * LAMP_HISTORY_OFF + min(sqrt(apart) * LAMP_HISTORY_SLANT, width))
        {
            found = 1u;
            continue;
        }
        light += w * had;
        weight += w;
        if (w > most)
        {
            most = w;
            frames = float(count);
        }
    }
    if (weight > 0.0f)
    {
        const float had = light / weight;
        got.frames = traced ? min(3.0f, frames + 1.0f) : frames;
        got.visibility = traced ? had + (ray - had) / got.frames : had;
        found = 0u;
    }
    else
    {
        got.missing = 0xffffffffu;
    }
    return got;
}

LampHistory lamp_history_take(float2 back, float depth, float2 centre, float3 to_lamp, float ray, bool traced)
{
    uint found;
    const LampHistory got = lamp_history_find(back, depth, centre, to_lamp, ray, traced, found);
#ifdef LARP_DEV_COUNTS
    lamp_history_count(depth, found);
#endif
    return got;
}

#endif
