// roommap.hlsli: what the programs of the set without ray tracing tell each other about rooms (CGBJ C3NORT,
// docs/topics/ray-tracing-off.md "Indoors"), in the counters' buffer (u252 space1, "Counters" there):
//   - the camera's room, as the title hands it to CS_ColorDownsampleFinal (b0095eb50222e808, its constants' bytes
//     0xc0 and 0xc4); that file stores it once a frame;
//   - the room map: one bit a tile of 128 x 64 over the picture, set where the surface b48d48f8304e5bd3 last shaded
//     there belongs to a room, cleared where it belongs to the outside;
//     Its readers run before b48d in a frame, and b48d writes only the tiles its probes fall in: a tile may lag a few
//     frames after a turn of the camera, and one not written yet reads outside (the title's light);
//   - the share of b48d's pixels in a room, which decides only while the camera's room is not known;
//   - the facade (room73): where the camera, outside, looks into a room, so that a room's glass and see-through cells
//     beyond it are judged as from inside.
// Read by b48d, CS_RayMiss (06bb6e728c7c99bf: gi.hlsli gi_in_room_tile), CS_Alpha_Schedule (aab1b3c7248ee5de) and
// CS_GatherAlphaVBuffer (36f04a4ed0ad1d9b). Without LARP_COUNTS larp binds no such buffer: nothing is stored and
// nothing is a room. Within NORT_NEAR_ROOM of a camera in a room the map is not asked: the map's tile behind what the
// camera carries is a frame late and its own is neither (docs/topics/ray-tracing-off.md "Indoors", near the camera).

#ifndef C3NORT_ROOMMAP_HLSLI
#define C3NORT_ROOMMAP_HLSLI

#define GI_INDOOR_AT 0x1f4u        // the share of b48d's pixels in a room, plus one (gi.hlsli gi_indoor_put)
#define GI_INDOOR 0.5f             //   above which the camera counts as indoors while its room is not known
#define GI_CAMERA_ROOM_AT 0x1f8u   // bit 31: stored; bit 30: the camera is in an interior; bits 0-12: its room
                                   //   (8190 and 8191: no one room, a doorway's or the outside's mark)
#define ROOMMAP_AT 0x800u          // the map, to 0xbff
#define ROOMMAP_W 128u
#define ROOMMAP_H 64u
#define NORT_NEAR_ROOM 1.0f        // metres of view depth: a surface or see-through cell nearer a camera in a room is in
                                   //   that room whatever its tile (what Jason holds: 36f0, aab1, gi.hlsli gi_in_room_tile)
// room73, the facade (docs/topics/ray-tracing-off.md "Indoors", from outside): with the camera outside, per tile of
// ROOM_FACADE_W x ROOM_FACADE_H over the picture, the farthest view depth at which the camera's rays to b48d's room
// pixels came in through an opening of their room (roomcells.hlsli rc_facade_put). Kept in the one word of each of the
// day rays' bins' two banks that holds nothing else (roomcells.hlsli RC_DAY_AT: bank + 28), a bank by b48d's frames as
// the bins' sums are: rc_day_take empties the other bank once a frame. The readers (06bb, aab1, 36f0) run before b48d
// in a frame: one bank holds the last frame's, the other was emptied, so they take the greater.
#define ROOM_FACADE_AT 0x411ecu    // RC_DAY_AT + 16 + 28: bin 0's bank 0 (roomcells.hlsli checks the layout)
#define ROOM_FACADE_STRIDE 80u     //   a bin (RC_DAY_BYTES),
#define ROOM_FACADE_BANK 32u       //   the other bank
#define ROOM_FACADE_W 32u          // 512 tiles: the 32 x 16 bins
#define ROOM_FACADE_H 16u
#define ROOM_FACADE_CELL 0.5f      // a see-through cell (its slice's middle) lies in the room beyond it by this many metres
#define ROOM_FACADE_CELL_SHARE 0.1f //   and this share of its view depth (a slice's depth), whichever is more
// water76, the room's depth (docs/topics/ray-tracing-off.md "Indoors", reflections): with the camera in a room the
// facade's words hold instead, negated, the farthest view depth of a room's pixel b48d shaded in the tile (-0: the
// tile's pixels were none a room's), so room_facade_get (positive only) reads none. 06bb's surface over the depth buffer
// (water) beyond it is the outside's whatever the room map's tile says: such a surface reads its one tile, no vote, and
// the map keeps a tile b48d has no probe in for frames; a window frame's tile is the last probe's (inferred: the dark
// squares over the bay from inside, a tile 18 x 15 px at 2288 x 960). Only a surface
// facing up (gi.hlsli gi_faces_up): a door's pane seen from inside fills a tile with -0 too and stays the room's.
#define ROOM_INNER_LEAST 0.5f      // beyond the farthest room pixel by this many metres
#define ROOM_INNER_SHARE 0.1f      //   and this share of the surface's view depth, whichever is more
// refl77 (docs/topics/ray-tracing-off.md "Indoors", the room map): a tile of the map is the surface of the last probe
// pixel b48d put there, so one that shows both a room's floor and the outside through a glass door takes either as the
// probes move from frame to frame: every reader of it then switches a whole tile (18 x 15 render px) between a room's
// handling and the outside's (the user's flickering boxes, c3nort76play). Each change of a tile's bit is counted at
// ROOMMAP_FLIPS_AT (06bb's counts line, `map_flips`); with the camera in a room 06bb, 34fb, aab1 and 36f0 judge a pixel
// (a cell: the scene behind it) by its own depth against the room's (room_by_depth), not by its tile.
#define ROOMMAP_FLIPS_AT 0x138u

#ifdef LARP_COUNTS
globallycoherent RWByteAddressBuffer gi_counts : register(u252, space1);

uint roommap_tile(float2 uv)
{
    uint2 t = min(uint2(saturate(uv) * float2(ROOMMAP_W, ROOMMAP_H)), uint2(ROOMMAP_W - 1u, ROOMMAP_H - 1u));
    return t.y * ROOMMAP_W + t.x;
}

// uv: the pixel's place in the picture, 0 to 1. A surface of neither (the title's marks) leaves the tile as it is.
void roommap_put(float2 uv, bool room, bool outside)
{
    if (!(room || outside) || !(all(uv >= 0.0f) && all(uv < 1.0f)))
    {
        return;
    }
    uint tile = roommap_tile(uv);
    uint at = ROOMMAP_AT + 4u * (tile >> 5u);
    uint mask = 1u << (tile & 31u);
    if (((gi_counts.Load(at) & mask) != 0u) == room)
    {
        return;
    }
    uint was;
    if (room)
    {
        gi_counts.InterlockedOr(at, mask, was);
    }
    else
    {
        gi_counts.InterlockedAnd(at, ~mask, was);
    }
    // refl77: the bit this put changed (another lane may have changed it first: then not this one). The lane's own
    // atomic: no wave operation.
    if (((was & mask) != 0u) != room)
    {
        uint64_t o;
        gi_counts.InterlockedAdd64(ROOMMAP_FLIPS_AT, 1ull, o);
    }
}

bool roommap_get(float2 uv)
{
    uint tile = roommap_tile(uv);
    return (gi_counts.Load(ROOMMAP_AT + 4u * (tile >> 5u)) & (1u << (tile & 31u))) != 0u;
}

// room73: the byte of the facade's tile at uv (0 to 1) in bank `bank` (its low bit).
uint room_facade_at(float2 uv, uint bank)
{
    uint2 t = min(uint2(saturate(uv) * float2(ROOM_FACADE_W, ROOM_FACADE_H)), uint2(ROOM_FACADE_W - 1u, ROOM_FACADE_H - 1u));
    return ROOM_FACADE_AT + ROOM_FACADE_STRIDE * (t.y * ROOM_FACADE_W + t.x) + ROOM_FACADE_BANK * (bank & 1u);
}

// The view depth at which the camera, outside, looked into a room at uv the last frame; 0 where none is known.
float room_facade_get(float2 uv)
{
    if (!(all(uv >= 0.0f) && all(uv < 1.0f)))
    {
        return 0.0f;
    }
    uint w = max(gi_counts.Load(room_facade_at(uv, 0u)), gi_counts.Load(room_facade_at(uv, 1u)));
    float z = asfloat(w);
    return ((z > 0.0f) && (z < 1.0e6f)) ? z : 0.0f;
}

// Whether what lies at uv at view depth z is beyond that by `least` metres and `share` of z, whichever is more: in the
// room the camera looks into from outside, to be judged as from inside (06bb's glass, aab1's and 36f0's cells).
bool room_beyond_facade(float2 uv, float z, float least, float share)
{
    float f = room_facade_get(uv);
    return (f > 0.0f) && (z > f + max(least, share * z));
}

// water76: b48d's pixel at uv (view depth z), the camera in a room: the farthest view depth of a room's pixel goes into
// this frame's bank (`bank`, its low bit) of its facade tile as -z; a pixel of no room leaves -0 there, so the tile
// tells the camera was in a room. As uints a negative float is above every positive one and grows with its size. Atomics
// of the lane's own: no wave operation.
void room_inner_put(uint bank, bool use, bool room, float z, float2 uv)
{
    if (!use || !(all(uv >= 0.0f) && all(uv < 1.0f)))
    {
        return;
    }
    uint v = (room && (z > 0.0f) && (z < 1.0e6f)) ? asuint(-z) : 0x80000000u;
    uint was;
    gi_counts.InterlockedMax(room_facade_at(uv, bank), v, was);
}

// The farthest view depth of a room's pixel at uv the last frame, the camera in a room (0: none a room's); -1 where
// the last frame's camera was outside or none of b48d's pixels lay there.
float room_inner_get(float2 uv)
{
    if (!(all(uv >= 0.0f) && all(uv < 1.0f)))
    {
        return -1.0f;
    }
    uint w = max(gi_counts.Load(room_facade_at(uv, 0u)), gi_counts.Load(room_facade_at(uv, 1u)));
    float z = -asfloat(w);
    return ((w >= 0x80000000u) && (z >= 0.0f) && (z < 1.0e6f)) ? z : -1.0f;
}

// Whether what lies at uv at view depth z lies beyond every room's pixel of its tile by ROOM_INNER_LEAST and
// ROOM_INNER_SHARE: outside the room the camera is in (water seen through its door). Nothing where it is not known.
bool room_beyond_inner(float2 uv, float z)
{
    float f = room_inner_get(uv);
    return (f >= 0.0f) && (z > f + max(ROOM_INNER_LEAST, ROOM_INNER_SHARE * z));
}

void camera_room_put(uint room, bool inside)
{
    gi_counts.Store(GI_CAMERA_ROOM_AT, 0x80000000u | (inside ? 0x40000000u : 0u) | (room & 8191u));
}

// The share, or -1 before any.
float gi_indoor_get()
{
    // One load a wave, read by every lane (the same word for all; docs/topics/ray-tracing-off.md "Counters").
    uint w = 0u;
    if (WaveIsFirstLane())
    {
        w = gi_counts.Load(GI_INDOOR_AT);
    }
    float o = asfloat(WaveReadLaneFirst(w));
    return ((o >= 1.0f) && (o <= 2.0f)) ? (o - 1.0f) : -1.0f;
}

// Whether the camera is in an interior, a doorway between two rooms included. known: the title's own word decides;
// without it the share does.
bool camera_in_room(out bool known)
{
    uint w = 0u;
    if (WaveIsFirstLane())
    {
        w = gi_counts.Load(GI_CAMERA_ROOM_AT);
    }
    w = WaveReadLaneFirst(w);
    float share = gi_indoor_get();
    known = (w >> 31u) != 0u;
    return known ? ((w & 0x40000000u) != 0u) : (share > GI_INDOOR);
}

// The camera's room as the title's word stores it (b0095eb50222e808), 0 where not known or no one room (8190 and 8191:
// a doorway's or the outside's mark): as roomcells.hlsli rc_camera, for a pass without the cells (06bb, round 78).
uint camera_room_number()
{
    uint w = 0u;
    if (WaveIsFirstLane())
    {
        w = gi_counts.Load(GI_CAMERA_ROOM_AT);
    }
    w = WaveReadLaneFirst(w);
    uint room = w & 8191u;
    return (((w >> 31u) != 0u) && (room < 8190u)) ? room : 0u;
}
#else
void roommap_put(float2 uv, bool room, bool outside)
{
}

bool roommap_get(float2 uv)
{
    return false;
}

float room_facade_get(float2 uv)
{
    return 0.0f;
}

bool room_beyond_facade(float2 uv, float z, float least, float share)
{
    return false;
}

void room_inner_put(uint bank, bool use, bool room, float z, float2 uv)
{
}

float room_inner_get(float2 uv)
{
    return -1.0f;
}

bool room_beyond_inner(float2 uv, float z)
{
    return false;
}

void camera_room_put(uint room, bool inside)
{
}

float gi_indoor_get()
{
    return -1.0f;
}

bool camera_in_room(out bool known)
{
    known = false;
    return false;
}

uint camera_room_number()
{
    return 0u;
}
#endif

// refl77: with the camera in a room (the caller's test), whether what lies at uv (0 to 1) at view depth z is the room's
// by its own depth: nearer than NORT_NEAR_ROOM, or not beyond the farthest room pixel b48d shaded in its facade tile the
// last frame (room_beyond_inner's margin). known: the room's, or beyond a room's pixel of the tile; else (no depth kept:
// the last frame's camera was outside; or a tile of no room's pixel, 0: him or the bay through the door filled it the
// last frame) the caller asks the map and the instance (refl72: the floor he uncovers is the room's by its places, and
// the title's sky there is 30-50x the closed light). A tile 71 x 60 render px of some 20 probes' maximum, not the last
// probe's surface: a mixed tile's floor and the bay through the door each keep their own side frame to frame.
bool room_by_depth(float2 uv, float z, out bool known)
{
    known = false;
    if (!(z > 0.0f) || !(z < 1.0e6f))
    {
        return false;
    }
    float f = room_inner_get(uv);
    bool within = (f >= 0.0f) && ((z < NORT_NEAR_ROOM) || !(z > f + max(ROOM_INNER_LEAST, ROOM_INNER_SHARE * z)));
    known = within || (f > 0.0f);
    return within;
}

#endif
