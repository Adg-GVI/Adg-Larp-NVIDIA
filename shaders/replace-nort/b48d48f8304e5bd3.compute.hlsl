// b48d48f8304e5bd3, compute: CS_ScreenProbe_RayMiss, without ray tracing (CGBJ C3NORT, gi family).
//
// The set without ray tracing (README.md beside this file): the translation of the console program with a
// screen-space march of each ray before its light is stored (gi.hlsli). The title's miss pass of the screen
// probes (effect indirect_diffuse_lighting): per thread one probe ray from the ray lists of table 1, the probe's
// record at the raw view of table 1 +0x180 (12 bytes: pixel x and y in 13 bits each and flags; the probe's view
// z; its normal in three bytes), the ray's direction (equal-area octahedral, 13 + 13 bits) at table 0 +0xe0 by
// probe * 128 + ray, decoded to (_581, _595, _563), the camera constants at the raw view of table 1 +0x120
// (bytes 16-48 the 3 x 3 matrix, 76 and 80 one over the render size, as sunshadows.hlsli reads them), the
// probe's position (_460, _464, _448) = view z * M * (2u - 1, 1 - 2v, 1). It gives a missed ray its light from
// what it samples by the direction and at the ray's end (P + _943 * direction, _943 the word at byte 160 of the
// raw view of table 1 +0x240: the rays' length), scales it by word 1 of the exposure constants (raw view of
// table 0 +0x2e0) and stores it as RGB9E5 at table 1 +0x1c0 (RWBuffer), with a second word at +0x1a0.
// With ray tracing off every probe ray comes here (the trace programs of the set miss). The march
// (gi_march) walks the ray from 0.1 m (plus 0.4 % of the probe's view z) to its length (at most GI_T_LAST)
// against the scene's depth larp hands in (t241/t242, the `.inputs` file beside this one). On a hit whose
// surface faces the ray, CS_CacheScreenSpaceRadiance's texel (t240, the last frame's lit picture) at the hit
// moved by the motion vectors (table 0 +0x820) is decoded as the title's own screen trace of the probe rays,
// CS_ScreenProbes_EvaluateRayRequests (aff1236477734c5c), decodes its screen hits: times word 0 of the raw view
// at table 0 +0x4c0, then times word 1 of +0x2e0 as the miss light is; that stands in for the three scaled
// values before the RGB9E5 packing; the second word is the title's. A hit moved off the screen keeps the
// title's miss value, as do all rays without the inputs (before their sources dispatched).
// A run must show: this hash in the set's dispatch line, the t240/t241 input lines, and at suburbs-south
// dark pixels near the ray-traced run's (c3conx2 2.62 %, c3nort4 14.04 %) with walls in shade not black.
//
// The layer's translation (larp translate, LARP_EMIT_DUMP) turned into HLSL (dxil-spirv, then SPIRV-Cross) with
// its bindings restored as the translation makes them (README "Bindings" of shaders/replace): heap views through
// ResourceDescriptorHeap typed as the translation's handles, at the slots it reads from the table lists (t252
// space1) with the raw views' shifts (t253 space1); user data b0 space0 as the translation numbers it; the
// immediate samplers; [WaveSize(32)] [numthreads(32, 1, 1)] as the translation's DXIL declares them. Every name
// is a number of the decompile.

static uint _114;

cbuffer _46_48 : register(b0, space0)
{
    float4 _48_m0[2] : packoffset(c0);
};

SamplerState _51 : register(s0, space0);
SamplerState _52 : register(s1, space0);
SamplerState _53 : register(s2, space0);
SamplerState _54 : register(s3, space0);
SamplerState _55 : register(s4, space0);
SamplerComparisonState _56 : register(s5, space0);

ByteAddressBuffer table_lists : register(t252, space1);
ByteAddressBuffer view_shifts : register(t253, space1);
ByteAddressBuffer slot_strides : register(t255, space1);

// The views the code takes from the view heap by index, typed as the translation's handles.
ByteAddressBuffer heap_ByteAddressBuffer(uint i) { ByteAddressBuffer r = ResourceDescriptorHeap[i]; return r; }
Buffer<float4> heap_Buffer_float4(uint i) { Buffer<float4> r = ResourceDescriptorHeap[i]; return r; }
Texture2D<float4> heap_Texture2D_float4(uint i) { Texture2D<float4> r = ResourceDescriptorHeap[i]; return r; }
TextureCube<float4> heap_TextureCube_float4(uint i) { TextureCube<float4> r = ResourceDescriptorHeap[i]; return r; }
Texture3D<float4> heap_Texture3D_float4(uint i) { Texture3D<float4> r = ResourceDescriptorHeap[i]; return r; }
Texture2DArray<float4> heap_Texture2DArray_float4(uint i) { Texture2DArray<float4> r = ResourceDescriptorHeap[i]; return r; }
Texture1D<float4> heap_Texture1D_float4(uint i) { Texture1D<float4> r = ResourceDescriptorHeap[i]; return r; }
RWBuffer<float4> heap_RWBuffer_float4(uint i) { RWBuffer<float4> r = ResourceDescriptorHeap[i]; return r; }

#define GI_COUNTS_AT 0u
#define GI_ROOMS
#include "gi.hlsli"

// CGBJ C3NORT: the rooms of an instance, read as the title reads them for the probe's own pixel (its _875 below):
// the instance (48 bytes at table 4 +0x620, its word 12's high half a record of 32 bytes at +0x100, word 8: bits
// 8-20 a room, 21-31 a portal, 2047 none); the portal (20 bytes at +0x520: a point in the probes' space, the
// room on its normal's far side, the normal octahedral in two 16-bit halves). Room 0 is the outside.
struct NortRooms
{
    bool portal;
    uint a;             // the instance's room; with a portal the room behind its normal
    uint b;             // the room the portal's normal points to
    float3 at;
    float3 n;
};

NortRooms nort_rooms(uint table4, uint instance)
{
    NortRooms r;
    r.portal = false;
    r.a = 0u;
    r.b = 0u;
    r.at = float3(0.0f, 0.0f, 0.0f);
    r.n = float3(0.0f, 0.0f, 0.0f);
    if (instance == 65535u)
    {
        return r;
    }
    uint record = (asuint(gi_table_word(table4, 1568u, instance * 48u + 12u)) >> 16u) * 32u;
    uint w = asuint(gi_table_word(table4, 256u, record + 8u));
    r.a = (w >> 8u) & 8191u;
    uint p = w >> 21u;
    if (p != 2047u)
    {
        uint at = p * 20u;
        r.portal = true;
        r.at = float3(gi_table_word(table4, 1312u, at), gi_table_word(table4, 1312u, at + 4u), gi_table_word(table4, 1312u, at + 8u));
        r.b = asuint(gi_table_word(table4, 1312u, at + 12u)) & 8191u;
        uint o = asuint(gi_table_word(table4, 1312u, at + 16u));
        float u = 3.05180437862873077392578125e-05f * float(o & 65535u) - 1.0f;
        float v = 3.05180437862873077392578125e-05f * float(o >> 16u) - 1.0f;
        float z = 1.0f - abs(u) - abs(v);
        float f = saturate(-z);
        r.n = normalize(float3(u + ((u >= 0.0f) ? -f : f), v + ((v >= 0.0f) ? -f : f), z));
    }
    return r;
}

bool nort_is_room(uint room)
{
    return (room != 0u) && (room < 8190u);
}

static uint nort_table4 = 0u;   // the pass's user-data dword 4, for gi_room_px

// Whether the surface at a pixel is a room's: its instance's (the title's picture of them, table 4 +0xbe0), and with
// a portal a room on both sides (a street door's faces look outside too).
bool gi_room_px(uint2 px)
{
    float4 t = heap_Texture2D_float4(min(gi_table_slot(nort_table4, 3040u), GI_NULL_SLOT)).Load(int3(px, 0));
    NortRooms r = nort_rooms(nort_table4, (uint(255.0f * t.w) << 8u) | uint(255.0f * t.z));
    return nort_is_room(r.a) && (!r.portal || nort_is_room(r.b));
}

#define NORT_PORTAL_NEAR 0.5f  // metres from its portal's plane within which a pixel's ray is judged by the plane

// Whether a ray from p along d goes to the side of its instance's portal that is a room.
bool nort_by_portal(uint table4, uint instance, float3 p, float3 d)
{
    NortRooms own = nort_rooms(table4, instance);
    return own.portal && (abs(dot(own.at - p, own.n)) < NORT_PORTAL_NEAR) && nort_is_room((dot(d, own.n) < 0.0f) ? own.a : own.b);
}

#ifndef NORT_METER_ONLY
#include "openings.hlsli"
#include "roomcells.hlsli"
// CGBJ C3NORT fill80: the run's switch (flags.hlsli, docs/topics/ray-tracing-off.md "The fixes' switch"), after gi.hlsli
// (its gi_counts): bit 11 (nodayb48d, with r87's day gate); r88's bit 15 (stilldome) is roomcells.hlsli rc_dome_step's
// only rule since r90. fill80's bits 7 and 8, removals of the room's fill and the day rays' lookup beyond, are retired
// (r87: neither is in the base; bit 7 is r94's daycells: a cell of the rooms never lit by day does not answer by day,
// roomcells.hlsli rc_fill_light, rc_take; r97: once settled, rc_settle, and the openings' light in the cells, rc_window); r96:
// bits 4 and 15 (flatfill, lampcap) hold a cell's light by night; r86's bit 12 (shareb48d, the seen day ray's learned share) is removed in r88; bit 12
// is r95's seenday (with bits 10 and 11): the camera's picture through an opening lights a room without a light of its own
// (rc_day_ray) and the thin surfaces in it (rc_thin_ray; docs/topics/ray-tracing-off.md "The seen day").
#include "flags.hlsli"

// The size of a cell of the title's primary probes' grid at p (the raw view at table 4 +0x380, as the lookup below reads
// it): the finest level that holds p, twice its half extents over its cells.
float3 nort_probe_cell(uint table4, float3 p)
{
    uint levels = clamp(asuint(gi_table_word(table4, 896u, 1836u)), 1u, 8u);
    uint at = 0u;
    [loop]
    for (uint l = 0u; l < levels; l++)
    {
        at = 16u * l;
        float k = gi_table_word(table4, 896u, 1212u + at);
        float3 u = float3(mad(k, p.x, gi_table_word(table4, 896u, 1200u + at)), mad(k, p.y, gi_table_word(table4, 896u, 1204u + at)),
            mad(gi_table_word(table4, 896u, 1292u + at), p.z, gi_table_word(table4, 896u, 1208u + at)));
        if (all(abs(u) <= 1.0f))
        {
            break;
        }
    }
    float2 half_size = float2(gi_table_word(table4, 896u, 1052u + at), gi_table_word(table4, 896u, 1132u + at));
    float2 cells = float2(float(asuint(gi_table_word(table4, 896u, 1032u))), float(asuint(gi_table_word(table4, 896u, 1036u))));
    return (2.0f * half_size / max(cells, 1.0f)).xxy;
}

// Where the title's second try looks where its first found no probe to weigh (its point 1.73 half cells on along the
// ray). For a day ray looked up beyond its opening (CGBJ C3NORT ghost51): the pixel plus one half-cell step along the
// ray, the point the title's first try at the pixel weighs the probes' direction and stored distance from (its cells it
// takes at the pixel itself; the second try takes both at one point). Beyond an opening the camera does not face the
// cells may not be asked for, so hold no probe (inferred from CS_Primary_ResetVirtualTable da2f's code), and the try 1.73
// half cells further out finds none either (c3nort50off, camera in room 225: 0.08-0.63 stored a day ray moved, 3.5-12.6
// kept at the pixel, b48d's counters). Unlike the title's lookup at the pixel no try follows: where this one finds no
// probe either, the ray takes 0 (the title would go on 1.73 half cells).
float3 nort_again(bool moved, float3 pixel, float3 at, float3 half_cell)
{
    return moved ? (pixel + half_cell) : float3(mad(1.73205077648162841796875f, half_cell.x, at.x),
        mad(1.73205077648162841796875f, half_cell.y, at.y), mad(1.73205077648162841796875f, half_cell.z, at.z));
}

// Where the title's code below looks the probes' light up (its _460, _464, _448 with ray tracing on).
#define NORT_X nort_from.x
#define NORT_Y nort_from.y
#define NORT_Z nort_from.z
#else
#define NORT_X _460
#define NORT_Y _464
#define NORT_Z _448
#endif
#include "meter.hlsli"

static uint3 gl_WorkGroupID;
static uint gl_LocalInvocationIndex;
struct SPIRV_Cross_Input
{
    uint3 gl_WorkGroupID : SV_GroupID;
    uint gl_LocalInvocationIndex : SV_GroupIndex;
};

uint spvTextureSize(Texture1D<float4> Tex, uint Level, out uint Param)
{
    uint ret;
    Tex.GetDimensions(Level, ret.x, Param);
    return ret;
}

uint spvPackHalf2x16(float2 value)
{
    uint2 Packed = f32tof16(value);
    return Packed.x | (Packed.y << 16);
}

float2 spvUnpackHalf2x16(uint value)
{
    return f16tof32(uint2(value & 0xffff, value >> 16));
}

void comp_main()
{
    uint _69 = WaveReadLaneFirst(gl_LocalInvocationIndex);
    uint4 _82 = asuint(_48_m0[1u]);
    uint _83 = _82.y;
    uint _86 = (gl_WorkGroupID.x << 5u) + (((_69 & 4294967264u) + WaveGetLaneIndex()) % 32u);
    uint _99 = asuint(asfloat(table_lists.Load<uint>((min((((_83 + 544u) >> 5u) << 2u), 2147483584u) >> 2u) * 4)));
    bool _103 = (_99 >> 31u) != 0u;
    uint _155 = min(asuint(heap_Buffer_float4(min(asuint(asfloat(table_lists.Load<uint>((min((((_83 + 256u) >> 5u) << 2u), 2147483584u) >> 2u) * 4))), 999999u)).Load(min(((asuint(asfloat(uint4(_114, _114, _114, heap_ByteAddressBuffer(min(_103 ? 606783u : _99, 999999u)).Load<uint>(((min(((_103 ? (_99 << 4u) : 0u) + 64u), 2147483584u) >> 2u) + 3u) * 4))).w) * _82.z) + gl_WorkGroupID.y), 134217727u)).x), 134217727u);
    uint _160 = _82.x;
    uint _198;
    uint _199;
    uint _200;
    // CGBJ C3NORT round 3: the title's first ray-count test, named, so the pass counts every thread and
    // those with a ray before any branch (gi.hlsli gi_count_entry).
    bool gi_with_ray = asuint(heap_Buffer_float4(min(asuint(asfloat(table_lists.Load<uint>((min((((_83 + 192u) >> 5u) << 2u), 2147483584u) >> 2u) * 4))), 999999u)).Load(_155).x) > _86;
    gi_count_entry(gi_with_ray);
    if (all(gl_WorkGroupID == 0u))
    {
        nort_meter(_160, _86);
#ifndef NORT_METER_ONLY
        nort_casc_copy(_83, _86);
#endif
    }
#ifndef NORT_METER_ONLY
    // The rooms' cells (roomcells.hlsli): the last frame's light taken in by the first 32 groups, 32 rooms' numbers each.
    RcFrame rc = rc_frame();
#ifdef LARP_COUNTS
    rc.daycells = nort_flag(NORT_FLAG_DAYCELLS);       // r94, switch bit 7
    rc.flatfill = nort_flag(NORT_FLAG_FLATFILL);       // r96, switch bits 4 and 15
    rc.lampcap = nort_flag(NORT_FLAG_LAMPCAP);
#endif
    uint rc_cam = rc_camera();
    bool rc_inside_known;
    bool rc_inside = camera_in_room(rc_inside_known);
    // r87, switch bit 11 (roomcells.hlsli nort_daygate): the first lane of group 0 takes b957's L0 of the camera's room's
    // lights into the latch; every wave reads whether the camera's room passes (the day off with bit 11).
    bool nort_day_gate = false;
    bool nort_day_none = false;                        // r95: the room has no light of its own
#ifdef LARP_COUNTS
    if (nort_flag(NORT_FLAG_NODAYB48D))
    {
        if (all(gl_WorkGroupID == 0u) && (gl_LocalInvocationIndex == 0u))
        {
            nort_daygate_latch(rc_cam);
        }
        nort_day_gate = nort_daygate(rc_cam, nort_day_none);
        // r97, switch bit 7: whether the room's daylight has settled, and the mark a cell answers by.
        if (rc.daycells)
        {
            rc_settle(rc, all(gl_WorkGroupID == 0u) && (gl_LocalInvocationIndex == 0u), rc_inside_known, rc_inside, rc_cam);
        }
        // r95, switch bit 12 (with 11, and 10 where the room has no light of its own): whose light the day bins hold.
        rc_seenday(rc, nort_flag(NORT_FLAG_SEENDAY), rc_inside, rc_cam, nort_day_gate, nort_day_none, nort_flag(NORT_FLAG_PLACEDGATE));
    }
#endif
    if (rc.valid && (gl_WorkGroupID.y == 0u) && (gl_WorkGroupID.x < 32u))
    {
        // The camera's constants as the pass reads them below (_280), for the cells the camera sees through.
        uint rc_e = gi_table_slot(_83, 288u);
        bool rc_top = (rc_e >> 31u) != 0u;
        uint rc_shift = rc_top ? (rc_e << 4u) : view_shifts.Load<uint>((min((min(rc_e, 2097151u) << 2u), 2147483584u) >> 2u) * 4);
        GiCtx rc_view = gi_ctx_make(rc_top ? GI_HEAP_VIEW : rc_e, rc_shift, _160, 2080u, gi_table_word(_160, 1216u, 0u));
        rc_take(rc, rc_view, gl_WorkGroupID.x, WaveGetLaneIndex(), gi_table_word(_160, 736u, 4u), rc_inside, rc_cam);
    }
#endif
    if (gi_with_ray)
    {
        uint _193 = asuint(heap_Buffer_float4(min(asuint(asfloat(table_lists.Load<uint>((min((((_83 + 352u) >> 5u) << 2u), 2147483584u) >> 2u) * 4))), 999999u)).Load(min((asuint(heap_Buffer_float4(min(asuint(asfloat(table_lists.Load<uint>((min((((_83 + 320u) >> 5u) << 2u), 2147483584u) >> 2u) * 4))), 999999u)).Load(_155).x) + _86), 134217727u)).x);
        _198 = _193 >> 16u;
        _199 = 65535u & _193;
        _200 = 4294967295u;
    }
    else
    {
        _198 = 0u;
        _199 = 0u;
        _200 = 0u;
    }
    if (4294967295u == _200)
    {
        uint _205 = (_199 << 7u) + _198;
        uint _218 = min(_205, 134217727u);
        uint _221 = asuint(heap_Buffer_float4(min(asuint(asfloat(table_lists.Load<uint>((min((((_160 + 224u) >> 5u) << 2u), 2147483584u) >> 2u) * 4))), 999999u)).Load(_218).x);
        uint _222 = _199 * 12u;
        uint _233 = asuint(asfloat(table_lists.Load<uint>((min((((_83 + 384u) >> 5u) << 2u), 2147483584u) >> 2u) * 4)));
        bool _235 = (_233 >> 31u) != 0u;
        uint _236 = min((_235 ? 606783u : _233), 999999u);
        uint _247 = _235 ? (_233 << 4u) : asuint(asfloat(view_shifts.Load<uint>((min((min(_233, 2097151u) << 2u), 2147483584u) >> 2u) * 4)));
        uint _248 = _222 + _247;
        uint _254 = min(((_248 < _247) ? _222 : _248), 2147483584u) >> 2u;
        float3 _265 = asfloat(uint3(heap_ByteAddressBuffer(_236).Load<uint>((_254) * 4), heap_ByteAddressBuffer(_236).Load<uint>((_254 + 1u) * 4), heap_ByteAddressBuffer(_236).Load<uint>((_254 + 2u) * 4)));
        uint _267 = asuint(_265.x);
        float _268 = _265.y;
        uint _270 = asuint(_265.z);
        uint _280 = asuint(asfloat(table_lists.Load<uint>((min((((_83 + 288u) >> 5u) << 2u), 2147483584u) >> 2u) * 4)));
        bool _282 = (_280 >> 31u) != 0u;
        uint _283 = min((_282 ? 606783u : _280), 999999u);
        uint _295 = _282 ? (_280 << 4u) : asuint(asfloat(view_shifts.Load<uint>((min((min(_280, 2097151u) << 2u), 2147483584u) >> 2u) * 4)));
        uint _296 = 76u + _295;
        float _304 = asfloat(heap_ByteAddressBuffer(_283).Load<uint>((min(((_296 < _295) ? 76u : _296), 2147483584u) >> 2u) * 4));
        uint _305 = 80u + _295;
        float _313 = asfloat(heap_ByteAddressBuffer(_283).Load<uint>((min(((_305 < _295) ? 80u : _305), 2147483584u) >> 2u) * 4));
        uint _314 = 40u + _295;
        uint _323 = 44u + _295;
        uint _332 = 48u + _295;
        precise float _341 = _304 + _304;
        precise float _342 = _313 + _313;
        uint _345 = 8191u & _267;
        float _357 = mad(0.007843137718737125396728515625f, float(_270 & 255u), -1.0f);
        float _360 = mad(0.007843137718737125396728515625f, float((_270 >> 16u) & 255u), -1.0f);
        float _362 = mad(0.0002441704273223876953125f, float(8191u & _221), -1.0f);
        precise float _365 = 0.5f + float(_345);
        uint _367 = _267 >> 26u;
        float _369 = mad(0.0002441704273223876953125f, float((_221 >> 13u) & 8191u), -1.0f);
        precise float _372 = 1.0f - abs(_362);
        float _374 = mad(_341, _365, -1.0f);
        uint _376 = (_267 >> 13u) & 8191u;
        precise float _381 = _372 - abs(_369);
        precise float _384 = 1.0f - abs(_381);
        precise float _385 = 0.5f + float(_376);
        precise float _386 = (-0.0f) - _342;
        float _388 = mad(_386, _385, 1.0f);
        float _390 = mad(asfloat(heap_ByteAddressBuffer(_283).Load<uint>((min(((_314 < _295) ? 40u : _314), 2147483584u) >> 2u) * 4)), _374, mad(_388, asfloat(heap_ByteAddressBuffer(_283).Load<uint>((min(((_323 < _295) ? 44u : _323), 2147483584u) >> 2u) * 4)), asfloat(heap_ByteAddressBuffer(_283).Load<uint>((min(((_332 < _295) ? 48u : _332), 2147483584u) >> 2u) * 4))));
        uint _391 = 16u + _295;
        uint _399 = 20u + _295;
        uint _408 = 24u + _295;
        uint _417 = 28u + _295;
        uint _426 = 32u + _295;
        uint _434 = 36u + _295;
        precise float _443 = _390 * _268;
        bool _446 = _268 == 0.0f;
        float _448 = ((_390 == 0.0f) || _446) ? 0.0f : _443;
        float _451 = mad(asfloat(heap_ByteAddressBuffer(_283).Load<uint>((min(((_391 < _295) ? 16u : _391), 2147483584u) >> 2u) * 4)), _374, mad(_388, asfloat(heap_ByteAddressBuffer(_283).Load<uint>((min(((_399 < _295) ? 20u : _399), 2147483584u) >> 2u) * 4)), asfloat(heap_ByteAddressBuffer(_283).Load<uint>((min(((_408 < _295) ? 24u : _408), 2147483584u) >> 2u) * 4))));
        float _452 = mad(asfloat(heap_ByteAddressBuffer(_283).Load<uint>((min(((_417 < _295) ? 28u : _417), 2147483584u) >> 2u) * 4)), _374, mad(_388, asfloat(heap_ByteAddressBuffer(_283).Load<uint>((min(((_426 < _295) ? 32u : _426), 2147483584u) >> 2u) * 4)), asfloat(heap_ByteAddressBuffer(_283).Load<uint>((min(((_434 < _295) ? 36u : _434), 2147483584u) >> 2u) * 4))));
        precise float _457 = _451 * _268;
        float _460 = ((_451 == 0.0f) || _446) ? 0.0f : _457;
        precise float _461 = _452 * _268;
        float _464 = ((_452 == 0.0f) || _446) ? 0.0f : _461;
        float _465 = mad(0.007843137718737125396728515625f, float((_270 >> 8u) & 255u), -1.0f);
        precise float _466 = _465 * _465;
        float _469 = rsqrt(mad(_360, _360, mad(_357, _357, _466)));
        precise float _470 = _469 * _357;
        bool _471 = _469 == 0.0f;
        float _474 = (_471 || (_357 == 0.0f)) ? 0.0f : _470;
        precise float _475 = _469 * _465;
        float _478 = (_471 || (_465 == 0.0f)) ? 0.0f : _475;
        precise float _479 = _360 * _469;
        float _482 = ((_360 == 0.0f) || _471) ? 0.0f : _479;
        bool _485 = (0.0f < _384) || (0.0f > _384);
        precise float _486 = 1.0f / _384;
        precise float _490 = asfloat(2147483647u & asuint(_369)) - asfloat(2147483647u & asuint(_362));
        float _493 = _485 ? mad(_485 ? _490 : _360, _485 ? _486 : 0.0f, 1.0f) : 0.0f;
        precise float _494 = 0.785398185253143310546875f * _493;
        float _498 = _485 ? ((_493 == 0.0f) ? 0.0f : _494) : 0.0f;
        precise float _499 = 0.15915493667125701904296875f * _498;
        precise float _503 = (-0.0f) - _384;
        float _510 = sqrt(mad(_503, _384, 2.0f));
        uint _512 = 2u & _367;
        precise float _513 = (-0.0f) - trunc((_498 == 0.0f) ? 0.0f : _499);
        float _514 = mad(_498, 0.15915493667125701904296875f, _513);
        float _515 = mad(_503, _384, 1.0f);
        precise float _518 = _514 - round(_514);
        float _520 = (_514 == 0.0f) ? _514 : _518;
        precise float _521 = _520 * 6.283185482025146484375f;
        float _524 = abs(_520);
        float _527 = (_524 == 0.25f) ? 0.0f : cos(_521);
        precise float _530 = _510 * _384;
        float _534 = ((_510 == 0.0f) || (_384 == 0.0f)) ? 0.0f : _530;
        float4 _549 = heap_Texture2D_float4(min(asuint(asfloat(table_lists.Load<uint>((min((((_160 + 3040u) >> 5u) << 2u), 2147483584u) >> 2u) * 4))), 999999u)).Load(int3(uint2(_345, _376), 0u));
        float _552 = _549.z;
        float _553 = _549.w;
        float _557 = (_524 == 0.5f) ? 0.0f : sin(_521);
        precise float _562 = (-0.0f) - abs(_515);
        float _563 = (0.0f > _381) ? _562 : asfloat(2147483647u & asuint(_515));
        bool _568 = 1u == (1u & (_367 >> 1u));
        precise float _571 = (-0.0f) - abs(_527);
        float _572 = (0.0f > _362) ? _571 : asfloat(2147483647u & asuint(_527));
        bool _576 = 1u == (1u & (_367 >> 2u));
        precise float _577 = _572 * _534;
        bool _579 = _534 == 0.0f;
        float _581 = ((_572 == 0.0f) || _579) ? 0.0f : _577;
        uint _582 = asuint(_581);
        precise float _585 = (-0.0f) - abs(_557);
        float _586 = (0.0f > _369) ? _585 : asfloat(2147483647u & asuint(_557));
        bool _588 = 1u == (1u & _367);
        precise float _592 = _586 * _534;
        float _595 = ((_586 == 0.0f) || _579) ? 0.0f : _592;
        uint _596 = asuint(_595);
        precise float _597 = 255.0f * _553;
        precise float _601 = 255.0f * _552;
        uint _607 = (uint((_553 == 0.0f) ? 0.0f : _597) << 8u) | uint((_552 == 0.0f) ? 0.0f : _601);
        uint _873;
        uint _874;
        uint _875;
        if (65535u != _607)
        {
            uint _610 = (_607 * 48u) + 12u;
            uint _620 = asuint(asfloat(table_lists.Load<uint>((min((((_160 + 1568u) >> 5u) << 2u), 2147483584u) >> 2u) * 4)));
            bool _622 = (_620 >> 31u) != 0u;
            uint _633 = _622 ? (_620 << 4u) : asuint(asfloat(view_shifts.Load<uint>((min((min(_620, 2097151u) << 2u), 2147483584u) >> 2u) * 4)));
            uint _634 = _610 + _633;
            uint _646 = (asuint(asfloat(heap_ByteAddressBuffer(min(_622 ? 606783u : _620, 999999u)).Load<uint>((min(((_634 < _633) ? _610 : _634), 2147483584u) >> 2u) * 4))) >> 16u) * 32u;
            uint _647 = _646 + 8u;
            uint _656 = asuint(asfloat(table_lists.Load<uint>((min((((_160 + 256u) >> 5u) << 2u), 2147483584u) >> 2u) * 4)));
            bool _658 = (_656 >> 31u) != 0u;
            uint _659 = min((_658 ? 606783u : _656), 999999u);
            uint _669 = _658 ? (_656 << 4u) : asuint(asfloat(view_shifts.Load<uint>((min((min(_656, 2097151u) << 2u), 2147483584u) >> 2u) * 4)));
            uint _670 = _647 + _669;
            uint _680 = asuint(asfloat(heap_ByteAddressBuffer(_659).Load<uint>((min(((_670 < _669) ? _647 : _670), 2147483584u) >> 2u) * 4)));
            uint _681 = _680 >> 21u;
            bool _683 = 2047u == _681;
            uint _685 = _680 >> 8u;
            uint _686 = _683 ? _685 : _681;
            uint _855;
            if (_683)
            {
                _855 = _686;
            }
            else
            {
                precise float _687 = _464 * _464;
                float _689 = mad(_448, _448, mad(_460, _460, _687));
                float _690 = sqrt(_689);
                uint _691 = _686 * 20u;
                uint _692 = _691 + 16u;
                uint _702 = asuint(asfloat(table_lists.Load<uint>((min((((_160 + 1312u) >> 5u) << 2u), 2147483584u) >> 2u) * 4)));
                bool _704 = (_702 >> 31u) != 0u;
                uint _705 = min((_704 ? 606783u : _702), 999999u);
                uint _715 = _704 ? (_702 << 4u) : asuint(asfloat(view_shifts.Load<uint>((min((min(_702, 2097151u) << 2u), 2147483584u) >> 2u) * 4)));
                uint _716 = _692 + _715;
                uint _726 = asuint(asfloat(heap_ByteAddressBuffer(_705).Load<uint>((min(((_716 < _715) ? _692 : _716), 2147483584u) >> 2u) * 4)));
                uint _727 = _691 + _715;
                uint _731 = min(((_727 < _715) ? _691 : _727), 2147483584u) >> 2u;
                float3 _741 = asfloat(uint3(heap_ByteAddressBuffer(_705).Load<uint>((_731) * 4), heap_ByteAddressBuffer(_705).Load<uint>((_731 + 1u) * 4), heap_ByteAddressBuffer(_705).Load<uint>((_731 + 2u) * 4)));
                uint _745 = _691 + 12u;
                uint _746 = _745 + _715;
                float _755 = rsqrt(_689);
                precise float _756 = 0.03125f * _690;
                float _760 = clamp((_690 == 0.0f) ? 0.0f : _756, 0.0f, 1.0f);
                precise float _761 = 0.0500000007450580596923828125f * _760;
                float _764 = (_760 == 0.0f) ? 0.0f : _761;
                precise float _765 = _755 * _464;
                bool _766 = _755 == 0.0f;
                precise float _770 = _755 * _460;
                precise float _774 = _755 * _448;
                precise float _778 = (-0.0f) - ((_766 || (_464 == 0.0f)) ? 0.0f : _765);
                precise float _780 = (-0.0f) - ((_766 || (_460 == 0.0f)) ? 0.0f : _770);
                precise float _782 = (-0.0f) - ((_766 || (_448 == 0.0f)) ? 0.0f : _774);
                precise float _789 = _741.y - mad(_764, _778, _464);
                precise float _790 = _741.x - mad(_764, _780, _460);
                precise float _791 = _741.z - mad(_764, _782, _448);
                float _792 = mad(3.05180437862873077392578125e-05f, float((_726 << 16u) >> 16u), -1.0f);
                float _794 = mad(3.05180437862873077392578125e-05f, float(_726 >> 16u), -1.0f);
                precise float _795 = _789 * _789;
                precise float _797 = 1.0f - abs(_792);
                precise float _801 = _797 - abs(_794);
                precise float _803 = (-0.0f) - _801;
                float _809 = clamp(((asuint(_803) & 2147483647u) == 0u) ? _803 : max(_803, _803), 0.0f, 1.0f);
                precise float _810 = (-0.0f) - _809;
                precise float _813 = ((0.0f <= _794) ? _810 : _809) + _794;
                precise float _815 = _813 * _813;
                precise float _816 = ((0.0f <= _792) ? _810 : _809) + _792;
                float _819 = rsqrt(mad(_801, _801, mad(_816, _816, _815)));
                float _820 = rsqrt(mad(_791, _791, mad(_790, _790, _795)));
                precise float _821 = _813 * _819;
                bool _823 = _819 == 0.0f;
                float _825 = ((_813 == 0.0f) || _823) ? 0.0f : _821;
                precise float _826 = _816 * _819;
                precise float _830 = _789 * _820;
                bool _832 = _820 == 0.0f;
                float _834 = ((_789 == 0.0f) || _832) ? 0.0f : _830;
                precise float _835 = _790 * _820;
                precise float _839 = _791 * _820;
                precise float _843 = _834 * _825;
                precise float _848 = _819 * _801;
                uint _17981;
                if (0.0f <= mad(((_791 == 0.0f) || _832) ? 0.0f : _839, (_823 || (_801 == 0.0f)) ? 0.0f : _848, mad(((_790 == 0.0f) || _832) ? 0.0f : _835, ((_816 == 0.0f) || _823) ? 0.0f : _826, ((_834 == 0.0f) || (_825 == 0.0f)) ? 0.0f : _843)))
                {
                    _17981 = _685;
                }
                else
                {
                    _17981 = asuint(asfloat(heap_ByteAddressBuffer(_705).Load<uint>((min(((_746 < _715) ? _745 : _746), 2147483584u) >> 2u) * 4)));
                }
                _855 = _17981;
            }
            uint _856 = _646 + 24u;
            uint _857 = _856 + _669;
            uint _865 = asuint(asfloat(heap_ByteAddressBuffer(_659).Load<uint>((min(((_857 < _669) ? _856 : _857), 2147483584u) >> 2u) * 4)));
            _873 = (_865 >> 18u) & 1u;
            _874 = (_865 >> 23u) & 1u;
            _875 = 8191u & _855;
        }
        else
        {
            _873 = 0u;
            _874 = 0u;
            _875 = _576 ? 8191u : 0u;
        }
        uint _878 = 3u * ((_205 << 8u) >> 8u);
        uint _890 = asuint(asfloat(table_lists.Load<uint>((min((((_83 + 128u) >> 5u) << 2u), 2147483584u) >> 2u) * 4)));
        bool _907 = 0u == (268435456u & asuint(heap_Buffer_float4(_890).Load(min((_878 + 2u), 134217727u)).x));
        uint _914;
        if (_907)
        {
            _914 = uint((1u == (1u & (_367 >> 4u))) && (0u != _873));
        }
        else
        {
            _914 = _873;
        }
#ifndef NORT_METER_ONLY
        // CGBJ C3NORT: a room pixel's ray that goes out through an opening of its room to the outside takes the title's
        // light of the outside: region 0, as a pixel outside has it. The ray stands for its cone (a 64th of the sphere):
        // one whose cone the opening covers in part takes that share of the outside's light (ghost59 D1), so an
        // opening's edge does not flip a probe's rays from fill to day as the title turns their directions each frame.
        NortOpening nort_day;
        nort_day.t = 0.0f;
        nort_day.place = 0u;
        nort_day.tag = 0u;
        nort_day.n = float3(0.0f, 0.0f, 0.0f);
        nort_day.c = 0.0f;
        nort_day.inside = false;
        nort_day.bin = 0u;
        if (nort_is_room(_875))
        {
            nort_day = nort_opening_cone(_875, float3(_460, _464, _448), float3(_581, _595, _563), NORT_CONE_TAN);
        }
        bool nort_out = nort_day.t > 0.0f;
        // r86, switch bit 11 (nodayb48d; docs/topics/ray-tracing-off.md "The day gate"): with the camera in a room no
        // ray of a room's pixel is a day ray: no lookup beyond its opening, no second try at the pixel. Such a ray keeps
        // the title's region and takes the fill along it (the room's cells to GI_T_LAST, else the room's light) or its
        // hit, as a room ray that leaves through no opening (hits through the glass still bring the outdoors in); the
        // daylight comes from the window lights (bit 9). Counted: day_switched (word 7). r87: only where the camera's
        // room's cache lights bring the day in (nort_day_gate: b957's L0 of its lights, roomcells.hlsli nort_daygate);
        // where they do not (the bathroom: its day rays are its only daylight, c3nort86room) the day rays stay.
        // Counted: day_gated (word 15).
        bool nort_day_off = false;
        bool nort_day_gated = false;
#ifdef LARP_COUNTS
        bool nort_day_asked = nort_out && rc_inside && nort_flag(NORT_FLAG_NODAYB48D);
        nort_day_off = nort_day_asked && nort_day_gate;
        nort_day_gated = nort_day_asked && !nort_day_gate;
        nort_out = nort_out && !nort_day_off;
#endif
        uint _918 = nort_out ? 0u : ((0u != ((!_907) ? 1u : _914)) ? 8189u : _875);
        // By day the probes around a point beyond the opening give it. Around the pixel the house's own probes count too
        // (without ray tracing every cell has region 0), and their rays, marched through the sun's cascades, know the
        // roof but no wall and no window.
        // Every day ray is looked up the same way: no ray carries another lookup's light for a measurement (one in 64 kept
        // the pixel's, about 100 times the others' light in the kitchen of c3nort50off: fireflies). Where the probes beyond
        // give none, the title's second try looks from the pixel's first-try point (nort_again).
        // room73: only with the camera in a room. From outside the probes beyond an opening are those the camera sees
        // outdoors, not those it would see through the opening from the room (c3nort72play from the deck: day_moved_back /
        // day_moved 0.22-0.32 against 0.5-0.92 inside, the room's bounce 5-7 times inside's): the day ray takes its bin's
        // light kept from inside (rc_day_kept below), else the title's lookup at the pixel.
        float3 nort_from = float3(_460, _464, _448);
        bool nort_moved = false;
        bool nort_back = false;
        if (nort_out && rc.valid && rc_inside && (rc_day_share(rc.sky) > max(gi_jitter(_198, _199), 0.01f)))
        {
            float3 nort_at = nort_from + float3(_581, _595, _563) * nort_day.t;
            nort_from = nort_beyond(nort_day, nort_from, float3(_581, _595, _563), nort_probe_cell(_160, nort_at));
            nort_moved = true;
        }
#else
        uint _918 = (0u != ((!_907) ? 1u : _914)) ? 8189u : _875;
#endif
        uint _929 = asuint(asfloat(table_lists.Load<uint>((min((((_83 + 576u) >> 5u) << 2u), 2147483584u) >> 2u) * 4)));
        bool _931 = (_929 >> 31u) != 0u;
        uint _932 = min((_931 ? 606783u : _929), 999999u);
        uint _934 = _931 ? (_929 << 4u) : 0u;
        float _943 = asfloat(heap_ByteAddressBuffer(_932).Load<uint>((min((_934 + 160u), 2147483584u) >> 2u) * 4));
        uint _953 = asuint(asfloat(table_lists.Load<uint>((min((((_160 + 896u) >> 5u) << 2u), 2147483584u) >> 2u) * 4)));
        bool _955 = (_953 >> 31u) != 0u;
        uint _956 = min((_955 ? 606783u : _953), 999999u);
        uint _968 = _955 ? (_953 << 4u) : asuint(asfloat(view_shifts.Load<uint>((min((min(_953, 2097151u) << 2u), 2147483584u) >> 2u) * 4)));
        uint _969 = 1200u + _968;
        float _977 = asfloat(heap_ByteAddressBuffer(_956).Load<uint>((min(((_969 < _968) ? 1200u : _969), 2147483584u) >> 2u) * 4));
        uint _978 = 1204u + _968;
        float _986 = asfloat(heap_ByteAddressBuffer(_956).Load<uint>((min(((_978 < _968) ? 1204u : _978), 2147483584u) >> 2u) * 4));
        uint _987 = 1208u + _968;
        float _995 = asfloat(heap_ByteAddressBuffer(_956).Load<uint>((min(((_987 < _968) ? 1208u : _987), 2147483584u) >> 2u) * 4));
        uint _996 = 1212u + _968;
        float _1004 = asfloat(heap_ByteAddressBuffer(_956).Load<uint>((min(((_996 < _968) ? 1212u : _996), 2147483584u) >> 2u) * 4));
        uint _1005 = 1292u + _968;
        float _1013 = asfloat(heap_ByteAddressBuffer(_956).Load<uint>((min(((_1005 < _968) ? 1292u : _1005), 2147483584u) >> 2u) * 4));
        float _1014 = mad(_943, _595, _464);
        float _1015 = mad(_943, _581, _460);
        float _1016 = mad(_943, _563, _448);
        uint _1018 = asuint(mad(_1004, _1014, _986));
        uint _1020 = asuint(mad(_1004, _1015, _977));
        uint _1022 = asuint(mad(_1013, _1016, _995));
        uint _1025;
        _1025 = 0u;
        bool _17738;
        bool _17982;
        uint _1023 = 0u;
        uint _1027 = _1018;
        uint _1029 = _1022;
        uint _1031 = _1020;
        float _1033;
        float _1036;
        float _1039;
        bool _1045;
        for (;;)
        {
            _1033 = asfloat(_1031);
            _1036 = asfloat(_1027);
            _1039 = asfloat(_1029);
            _1045 = (abs(_1039) > 1.0f) ? false : ((abs(_1036) > 1.0f) ? false : (!(abs(_1033) > 1.0f)));
            uint _1059;
            if (_1045)
            {
                _1059 = 0u;
            }
            else
            {
                uint _1046 = 1836u + _968;
                _1059 = ((asuint(asfloat(heap_ByteAddressBuffer(_956).Load<uint>((min(((_1046 < _968) ? 1836u : _1046), 2147483584u) >> 2u) * 4))) + 4294967295u) > _1025) ? 4294967295u : 0u;
            }
            if (4294967295u == _1059)
            {
                uint _1026 = _1025 + 1u;
                uint _17181 = _1026 << 4u;
                uint _17182 = _17181 + 1200u;
                uint _17183 = _17181 + 1292u;
                uint _17184 = _17182 + _968;
                uint _17192 = _17182 + 4u;
                uint _17193 = _17192 + _968;
                uint _17201 = _17182 + 8u;
                uint _17202 = _17201 + _968;
                uint _17210 = _17182 + 12u;
                uint _17211 = _17210 + _968;
                float _17218 = asfloat(heap_ByteAddressBuffer(_956).Load<uint>((min(((_17211 < _968) ? _17210 : _17211), 2147483584u) >> 2u) * 4));
                uint _17219 = _17183 + _968;
                uint _1024 = _1023 + 1u;
                if (_1024 < 4096u)
                {
                    _1023 = _1024;
                    _1025 = _1026;
                    _1027 = asuint(mad(_17218, _1014, asfloat(heap_ByteAddressBuffer(_956).Load<uint>((min(((_17193 < _968) ? _17192 : _17193), 2147483584u) >> 2u) * 4))));
                    _1029 = asuint(mad(asfloat(heap_ByteAddressBuffer(_956).Load<uint>((min(((_17219 < _968) ? _17183 : _17219), 2147483584u) >> 2u) * 4)), _1016, asfloat(heap_ByteAddressBuffer(_956).Load<uint>((min(((_17202 < _968) ? _17201 : _17202), 2147483584u) >> 2u) * 4))));
                    _1031 = asuint(mad(_17218, _1015, asfloat(heap_ByteAddressBuffer(_956).Load<uint>((min(((_17184 < _968) ? _17182 : _17184), 2147483584u) >> 2u) * 4))));
                    continue;
                }
                else
                {
                    _17982 = true;
                    _17738 = false;
                    break;
                }
            }
            else
            {
                _17982 = false;
                _17738 = true;
                break;
            }
        }
        bool _17736;
        if (_17738)
        {
            uint _1061 = 1032u + _968;
            uint _1070 = asuint(asfloat(heap_ByteAddressBuffer(_956).Load<uint>((min(((_1061 < _968) ? 1032u : _1061), 2147483584u) >> 2u) * 4)));
            uint _1071 = 1036u + _968;
            uint _1080 = asuint(asfloat(heap_ByteAddressBuffer(_956).Load<uint>((min(((_1071 < _968) ? 1036u : _1071), 2147483584u) >> 2u) * 4)));
            float _1086 = float(_1070);
            uint _1087 = asuint(_1086);
            float _1089 = float(_1080);
            uint _1096 = uint(int(mad(_1086, mad(_1033, 0.5f, 0.5f), -0.5f)));
            uint _1097 = uint(int(mad(_1086, mad(_1036, 0.5f, 0.5f), -0.5f)));
            uint _1098 = uint(int(mad(_1089, mad(_1039, 0.5f, 0.5f), -0.5f)));
            uint _1099 = _1097 | _1096;
            uint _1100 = ((_1070 * uint(int(float(_1025)))) * _1070) * _1080;
            uint _1139;
            uint _1140;
            if (int(4294967295u) < int(_1099 | _1098))
            {
                uint _17979;
                uint _17980;
                if ((_1080 <= _1098) || ((_1070 <= _1097) || (_1070 <= _1096)))
                {
                    _17979 = 4294967295u;
                    _17980 = 0u;
                }
                else
                {
                    uint _1129 = asuint(heap_Buffer_float4(min(asuint(asfloat(table_lists.Load<uint>((min((((_160 + 1600u) >> 5u) << 2u), 2147483584u) >> 2u) * 4))), 999999u)).Load(min((((_1098 + _1100) + (_1080 * _1097)) + ((_1080 * _1096) * _1070)), 134217727u)).x);
                    uint _1134 = (_1129 >> 17u) & 4095u;
                    bool _1136 = 0u == (536870912u & _1129);
                    _17979 = _1136 ? _1134 : 4294967295u;
                    _17980 = _1136 ? _1134 : 0u;
                }
                _1139 = _17979;
                _1140 = _17980;
            }
            else
            {
                _1139 = 4294967295u;
                _1140 = 0u;
            }
            uint _1141 = 1u + _1098;
            uint _1181;
            uint _1182;
            if (int(4294967295u) < int(_1099 | _1141))
            {
                uint _17977;
                uint _17978;
                if ((_1080 <= _1141) || ((_1070 <= _1097) || (_1070 <= _1096)))
                {
                    _17977 = _1139;
                    _17978 = _1140;
                }
                else
                {
                    uint _1169 = asuint(heap_Buffer_float4(min(asuint(asfloat(table_lists.Load<uint>((min((((_160 + 1600u) >> 5u) << 2u), 2147483584u) >> 2u) * 4))), 999999u)).Load(min((((_1141 + _1100) + (_1080 * _1097)) + ((_1080 * _1096) * _1070)), 134217727u)).x);
                    bool _1171 = 0u == (536870912u & _1169);
                    uint _1174 = _1171 ? ((_1169 >> 17u) & 4095u) : _1169;
                    _17977 = _1171 ? ((_1139 < _1174) ? _1139 : _1174) : _1139;
                    _17978 = _1171 ? ((_1140 > _1174) ? _1140 : _1174) : _1140;
                }
                _1181 = _17977;
                _1182 = _17978;
            }
            else
            {
                _1181 = _1139;
                _1182 = _1140;
            }
            uint _1183 = 1u + _1097;
            uint _1184 = _1183 | _1096;
            uint _1224;
            uint _1225;
            if (int(4294967295u) < int(_1184 | _1098))
            {
                uint _17975;
                uint _17976;
                if ((_1080 <= _1098) || ((_1070 <= _1183) || (_1070 <= _1096)))
                {
                    _17975 = _1181;
                    _17976 = _1182;
                }
                else
                {
                    uint _1212 = asuint(heap_Buffer_float4(min(asuint(asfloat(table_lists.Load<uint>((min((((_160 + 1600u) >> 5u) << 2u), 2147483584u) >> 2u) * 4))), 999999u)).Load(min((((_1098 + _1100) + (_1080 * _1183)) + ((_1080 * _1096) * _1070)), 134217727u)).x);
                    bool _1214 = 0u == (536870912u & _1212);
                    uint _1217 = _1214 ? ((_1212 >> 17u) & 4095u) : _1212;
                    _17975 = _1214 ? ((_1181 < _1217) ? _1181 : _1217) : _1181;
                    _17976 = _1214 ? ((_1182 > _1217) ? _1182 : _1217) : _1182;
                }
                _1224 = _17975;
                _1225 = _17976;
            }
            else
            {
                _1224 = _1181;
                _1225 = _1182;
            }
            uint _1265;
            uint _1266;
            if (int(4294967295u) < int(_1184 | _1141))
            {
                uint _17973;
                uint _17974;
                if ((_1080 <= _1141) || ((_1070 <= _1183) || (_1070 <= _1096)))
                {
                    _17973 = _1224;
                    _17974 = _1225;
                }
                else
                {
                    uint _1253 = asuint(heap_Buffer_float4(min(asuint(asfloat(table_lists.Load<uint>((min((((_160 + 1600u) >> 5u) << 2u), 2147483584u) >> 2u) * 4))), 999999u)).Load(min((((_1141 + _1100) + (_1080 * _1183)) + ((_1080 * _1096) * _1070)), 134217727u)).x);
                    bool _1255 = 0u == (536870912u & _1253);
                    uint _1258 = _1255 ? ((_1253 >> 17u) & 4095u) : _1253;
                    _17973 = _1255 ? ((_1224 < _1258) ? _1224 : _1258) : _1224;
                    _17974 = _1255 ? ((_1225 > _1258) ? _1225 : _1258) : _1225;
                }
                _1265 = _17973;
                _1266 = _17974;
            }
            else
            {
                _1265 = _1224;
                _1266 = _1225;
            }
            uint _1267 = 1u + _1096;
            uint _1268 = _1097 | _1267;
            uint _1308;
            uint _1309;
            if (int(4294967295u) < int(_1268 | _1098))
            {
                uint _17971;
                uint _17972;
                if ((_1080 <= _1098) || ((_1070 <= _1097) || (_1070 <= _1267)))
                {
                    _17971 = _1265;
                    _17972 = _1266;
                }
                else
                {
                    uint _1296 = asuint(heap_Buffer_float4(min(asuint(asfloat(table_lists.Load<uint>((min((((_160 + 1600u) >> 5u) << 2u), 2147483584u) >> 2u) * 4))), 999999u)).Load(min((((_1098 + _1100) + (_1080 * _1097)) + ((_1080 * _1267) * _1070)), 134217727u)).x);
                    bool _1298 = 0u == (536870912u & _1296);
                    uint _1301 = _1298 ? ((_1296 >> 17u) & 4095u) : _1296;
                    _17971 = _1298 ? ((_1265 < _1301) ? _1265 : _1301) : _1265;
                    _17972 = _1298 ? ((_1266 > _1301) ? _1266 : _1301) : _1266;
                }
                _1308 = _17971;
                _1309 = _17972;
            }
            else
            {
                _1308 = _1265;
                _1309 = _1266;
            }
            uint _1349;
            uint _1350;
            if (int(4294967295u) < int(_1268 | _1141))
            {
                uint _17969;
                uint _17970;
                if ((_1080 <= _1141) || ((_1070 <= _1097) || (_1070 <= _1267)))
                {
                    _17969 = _1308;
                    _17970 = _1309;
                }
                else
                {
                    uint _1319 = _1141 + _1100;
                    uint _1337 = asuint(heap_Buffer_float4(min(asuint(asfloat(table_lists.Load<uint>((min((((_160 + 1600u) >> 5u) << 2u), 2147483584u) >> 2u) * 4))), 999999u)).Load(min(((_1319 + (_1080 * _1097)) + ((_1080 * _1267) * _1070)), 134217727u)).x);
                    bool _1339 = 0u == (536870912u & _1337);
                    uint _1342 = _1339 ? ((_1337 >> 17u) & 4095u) : _1319;
                    _17969 = _1339 ? ((_1308 < _1342) ? _1308 : _1342) : _1308;
                    _17970 = _1339 ? ((_1309 > _1342) ? _1309 : _1342) : _1309;
                }
                _1349 = _17969;
                _1350 = _17970;
            }
            else
            {
                _1349 = _1308;
                _1350 = _1309;
            }
            uint _1351 = _1183 | _1267;
            uint _1391;
            uint _1392;
            if (int(4294967295u) < int(_1351 | _1098))
            {
                uint _17967;
                uint _17968;
                if ((_1080 <= _1098) || ((_1070 <= _1183) || (_1070 <= _1267)))
                {
                    _17967 = _1349;
                    _17968 = _1350;
                }
                else
                {
                    uint _1379 = asuint(heap_Buffer_float4(min(asuint(asfloat(table_lists.Load<uint>((min((((_160 + 1600u) >> 5u) << 2u), 2147483584u) >> 2u) * 4))), 999999u)).Load(min((((_1098 + _1100) + (_1080 * _1183)) + ((_1080 * _1267) * _1070)), 134217727u)).x);
                    bool _1381 = 0u == (536870912u & _1379);
                    uint _1384 = _1381 ? ((_1379 >> 17u) & 4095u) : _1379;
                    _17967 = _1381 ? ((_1349 < _1384) ? _1349 : _1384) : _1349;
                    _17968 = _1381 ? ((_1350 > _1384) ? _1350 : _1384) : _1350;
                }
                _1391 = _17967;
                _1392 = _17968;
            }
            else
            {
                _1391 = _1349;
                _1392 = _1350;
            }
            uint _1432;
            uint _1433;
            if (int(4294967295u) < int(_1351 | _1141))
            {
                uint _17965;
                uint _17966;
                if ((_1080 <= _1141) || ((_1070 <= _1183) || (_1070 <= _1267)))
                {
                    _17965 = _1391;
                    _17966 = _1392;
                }
                else
                {
                    uint _1420 = asuint(heap_Buffer_float4(min(asuint(asfloat(table_lists.Load<uint>((min((((_160 + 1600u) >> 5u) << 2u), 2147483584u) >> 2u) * 4))), 999999u)).Load(min((((_1141 + _1100) + (_1080 * _1183)) + ((_1080 * _1267) * _1070)), 134217727u)).x);
                    bool _1422 = 0u == (536870912u & _1420);
                    uint _1425 = _1422 ? ((_1420 >> 17u) & 4095u) : _1420;
                    _17965 = _1422 ? ((_1391 < _1425) ? _1391 : _1425) : _1391;
                    _17966 = _1422 ? ((_1392 > _1425) ? _1392 : _1425) : _1392;
                }
                _1432 = _17965;
                _1433 = _17966;
            }
            else
            {
                _1432 = _1391;
                _1433 = _1392;
            }
            uint _1435 = asuint(mad(_1004, NORT_Y, _986));
            uint _1437 = asuint(mad(_1004, NORT_X, _977));
            uint _1439 = asuint(mad(_1013, NORT_Z, _995));
            uint _1443;
            _1443 = 0u;
            bool _17740;
            bool _17983;
            uint _1441 = 0u;
            uint _1445 = _1439;
            uint _1447 = _1435;
            uint _1449 = _1437;
            bool _1462;
            for (;;)
            {
                _1462 = (abs(asfloat(_1445)) > 1.0f) ? false : ((abs(asfloat(_1449)) > 1.0f) ? false : (!(abs(asfloat(_1447)) > 1.0f)));
                uint _1475;
                if (_1462)
                {
                    _1475 = 0u;
                }
                else
                {
                    uint _1463 = 1836u + _968;
                    _1475 = ((asuint(asfloat(heap_ByteAddressBuffer(_956).Load<uint>((min(((_1463 < _968) ? 1836u : _1463), 2147483584u) >> 2u) * 4))) + 4294967295u) > _1443) ? 4294967295u : 0u;
                }
                if (4294967295u == _1475)
                {
                    uint _1444 = _1443 + 1u;
                    uint _17131 = _1444 << 4u;
                    uint _17132 = _17131 + 1200u;
                    uint _17133 = _17131 + 1292u;
                    uint _17134 = _17132 + _968;
                    uint _17142 = _17132 + 4u;
                    uint _17143 = _17142 + _968;
                    uint _17151 = _17132 + 8u;
                    uint _17152 = _17151 + _968;
                    uint _17160 = _17132 + 12u;
                    uint _17161 = _17160 + _968;
                    float _17168 = asfloat(heap_ByteAddressBuffer(_956).Load<uint>((min(((_17161 < _968) ? _17160 : _17161), 2147483584u) >> 2u) * 4));
                    uint _17169 = _17133 + _968;
                    uint _1442 = _1441 + 1u;
                    if (_1442 < 4096u)
                    {
                        _1441 = _1442;
                        _1443 = _1444;
                        _1445 = asuint(mad(asfloat(heap_ByteAddressBuffer(_956).Load<uint>((min(((_17169 < _968) ? _17133 : _17169), 2147483584u) >> 2u) * 4)), NORT_Z, asfloat(heap_ByteAddressBuffer(_956).Load<uint>((min(((_17152 < _968) ? _17151 : _17152), 2147483584u) >> 2u) * 4))));
                        _1447 = asuint(mad(_17168, NORT_Y, asfloat(heap_ByteAddressBuffer(_956).Load<uint>((min(((_17143 < _968) ? _17142 : _17143), 2147483584u) >> 2u) * 4))));
                        _1449 = asuint(mad(_17168, NORT_X, asfloat(heap_ByteAddressBuffer(_956).Load<uint>((min(((_17134 < _968) ? _17132 : _17134), 2147483584u) >> 2u) * 4))));
                        continue;
                    }
                    else
                    {
                        _17983 = true;
                        _17740 = false;
                        break;
                    }
                }
                else
                {
                    _17983 = false;
                    _17740 = true;
                    break;
                }
            }
            bool _18004;
            if (_17740)
            {
                uint _1478 = 2028u + _968;
                uint _1487 = asuint(asfloat(heap_ByteAddressBuffer(_956).Load<uint>((min(((_1478 < _968) ? 2028u : _1478), 2147483584u) >> 2u) * 4)));
                precise float _1488 = 1.0f / _1086;
                bool _1490 = _588 && (119u < _198);
                uint _1494 = ((1u == (1u & (asuint(heap_Buffer_float4(_890).Load(min(_878, 134217727u)).x) >> 15u))) ? true : ((0u != _874) && _1490)) ? (_576 ? _1432 : _1433) : _918;
                uint _1496 = 1052u + (uint(float(_1443)) << 4u);
                uint _1498 = _1496 + _968;
                float _1505 = asfloat(heap_ByteAddressBuffer(_956).Load<uint>((min(((_1498 < _968) ? _1496 : _1498), 2147483584u) >> 2u) * 4));
                bool _1506 = _1487 != 0u;
                precise float _1507 = _1505 * _581;
                bool _1508 = _1505 == 0.0f;
                bool _1509 = _581 == 0.0f;
                float _1511 = (_1508 || _1509) ? 0.0f : _1507;
                precise float _1512 = _1505 * _595;
                bool _1513 = _595 == 0.0f;
                float _1515 = (_1508 || _1513) ? 0.0f : _1512;
                precise float _1516 = _1505 * _563;
                bool _1517 = _563 == 0.0f;
                float _1519 = (_1508 || _1517) ? 0.0f : _1516;
                precise float _1520 = _1511 * _1488;
                bool _1522 = _1488 == 0.0f;
                float _1524 = ((_1511 == 0.0f) || _1522) ? 0.0f : _1520;
                precise float _1525 = _1515 * _1488;
                float _1528 = ((_1515 == 0.0f) || _1522) ? 0.0f : _1525;
                precise float _1529 = _1519 * _1488;
                float _1532 = ((_1519 == 0.0f) || _1522) ? 0.0f : _1529;
                uint _1681;
                if (_1506 ? _568 : true)
                {
                    _1681 = 1065353216u;
                }
                else
                {
                    uint _1543 = asuint(asfloat(table_lists.Load<uint>((min((((_83 + 512u) >> 5u) << 2u), 2147483584u) >> 2u) * 4)));
                    bool _1545 = (_1543 >> 31u) != 0u;
                    uint _1546 = min((_1545 ? 606783u : _1543), 999999u);
                    uint _1553 = min(((_1545 ? (_1543 << 4u) : 0u) + 192u), 2147483584u) >> 2u;
                    float3 _1563 = asfloat(uint3(heap_ByteAddressBuffer(_1546).Load<uint>((_1553) * 4), heap_ByteAddressBuffer(_1546).Load<uint>((_1553 + 1u) * 4), heap_ByteAddressBuffer(_1546).Load<uint>((_1553 + 2u) * 4)));
                    uint _1577 = asuint(asfloat(table_lists.Load<uint>((min((((_160 + 3936u) >> 5u) << 2u), 2147483584u) >> 2u) * 4)));
                    bool _1579 = (_1577 >> 31u) != 0u;
                    uint _1580 = min((_1579 ? 606783u : _1577), 999999u);
                    uint _1582 = _1579 ? (_1577 << 4u) : 0u;
                    uint _1588 = min((_1582 + 528u), 2147483584u) >> 2u;
                    float2 _1596 = asfloat(uint2(heap_ByteAddressBuffer(_1580).Load<uint>((_1588) * 4), heap_ByteAddressBuffer(_1580).Load<uint>((_1588 + 1u) * 4)));
                    uint _1601 = min((_1582 + 544u), 2147483584u) >> 2u;
                    float2 _1608 = asfloat(uint2(heap_ByteAddressBuffer(_1580).Load<uint>((_1601) * 4), heap_ByteAddressBuffer(_1580).Load<uint>((_1601 + 1u) * 4)));
                    precise float _1611 = _460 - _1563.x;
                    precise float _1612 = _464 - _1563.y;
                    float _1619 = asfloat(heap_ByteAddressBuffer(_1580).Load<uint>((min((_1582 + 2864u), 2147483584u) >> 2u) * 4));
                    precise float _1620 = 1.0f - _1608.y;
                    precise float _1622 = (-0.0f) - _1612;
                    precise float _1624 = 1.0f / _1619;
                    precise float _1625 = _1624 * 2.0f;
                    uint _1636 = WaveReadLaneFirst(asuint(_1625));
                    precise float _1637 = _448 - _1563.z;
                    uint _1640 = (_1636 >> 23u) & 255u;
                    bool _1645 = _1640 == 255u;
                    bool _1646 = (_1636 & 8388607u) == 0u;
                    uint _1653 = _1645 ? 9u : ((_1640 == 0u) ? (_1646 ? 6u : 7u) : 8u);
                    precise float _1671 = _1637 - heap_Texture2D_float4(min(min((_1487 << 5u) >> 5u, 606782u), 999999u)).SampleLevel(_51, float2(mad(_1596.x, _1611, _1608.x), mad(_1622, _1596.y, _1620)), 0.0f).x;
                    precise float _1672 = _1619 + _1671;
                    float _1673 = asfloat(((((516u >> (((!_1646) && _1645) ? uint((_1636 & 4194304u) != 0u) : (((_1636 >> 31u) != 0u) ? (11u - _1653) : _1653))) & 1u) != 0u) && (_1506 && (_568 ? false : true))) ? (_1636 & 2147483647u) : _1636);
                    precise float _1674 = _1673 * _1672;
                    _1681 = asuint(clamp(((_1673 == 0.0f) || (_1672 == 0.0f)) ? 0.0f : _1674, 0.0f, 1.0f));
                }
                float _1682 = abs(_581);
                float _1683 = abs(_595);
                uint _1685 = asuint(_1682);
                uint _1686 = asuint(_1683);
                uint _1687 = _1685 | _1686;
                bool _1689 = (_1687 & 2147483647u) == 0u;
                float _1695 = _1689 ? asfloat(_1687) : min(_1682, _1683);
                float _1696 = abs(_563);
                precise float _1697 = 1.0f - _1696;
                precise float _1700 = 5.4210108624275221700372640043497e-20f + (_1689 ? asfloat(_1685 & _1686) : max(_1682, _1683));
                float _1702 = asfloat(_576 ? 1065353216u : 0u);
                precise float _1703 = 1.0f - _1702;
                precise float _1704 = (-0.0f) - _478;
                float _1705 = _1490 ? _1704 : _478;
                float _1706 = sqrt(_1697);
                uint _1707 = 2147483647u & _582;
                precise float _1708 = 0.001000000047497451305389404296875f * _1703;
                bool _1710 = _1703 == 0.0f;
                precise float _1713 = 1.0f / _1700;
                precise float _1714 = _1695 * _1713;
                float _1718 = ((_1695 == 0.0f) || (_1713 == 0.0f)) ? 0.0f : _1714;
                float _1729 = mad(mad(mad(mad(mad(_1718, -0.0251390971243381500244140625f, 0.0419038832187652587890625f), _1718, 0.08817707002162933349609375f), _1718, -0.2473337352275848388671875f), _1718, 0.006157201714813709259033203125f), _1718, 0.63622653484344482421875f);
                precise float _1734 = (-0.0f) - _1729;
                bool _1739 = 0.0f > _563;
                float _1740 = asfloat((_1682 < _1683) ? asuint(mad(_1734, _1718, 0.9999959468841552734375f)) : asuint(mad(_1729, _1718, 4.0675854506844189018011093139648e-06f)));
                precise float _1741 = (-0.0f) - _1740;
                float _1742 = mad(_1706, _1741, _1706);
                precise float _1746 = _1740 * _1706;
                uint _1754 = 2147483647u & _596;
                float _1756 = mad(asfloat((_1739 ? asuint(mad(_1741, _1706, 1.0f)) : asuint(_1742)) ^ (2147483648u & _582)), 0.5f, 0.5f);
                uint _1759;
                _1759 = 0u;
                bool _17742;
                bool _17984;
                uint _1757 = 0u;
                uint _1761 = _1435;
                uint _1763 = _1437;
                uint _1765 = _1439;
                float _1767;
                float _1770;
                float _1773;
                uint _1776;
                uint _1777;
                uint _1778;
                bool _1781;
                for (;;)
                {
                    _1767 = asfloat(_1763);
                    _1770 = asfloat(_1761);
                    _1773 = asfloat(_1765);
                    _1776 = 2147483647u & _1763;
                    _1777 = 2147483647u & _1761;
                    _1778 = 2147483647u & _1765;
                    _1781 = (abs(_1773) > 1.0f) ? false : ((abs(_1770) > 1.0f) ? false : (!(abs(_1767) > 1.0f)));
                    uint _1794;
                    if (_1781)
                    {
                        _1794 = 0u;
                    }
                    else
                    {
                        uint _1782 = 1836u + _968;
                        _1794 = ((asuint(asfloat(heap_ByteAddressBuffer(_956).Load<uint>((min(((_1782 < _968) ? 1836u : _1782), 2147483584u) >> 2u) * 4))) + 4294967295u) > _1759) ? 4294967295u : 0u;
                    }
                    if (4294967295u == _1794)
                    {
                        uint _1760 = _1759 + 1u;
                        uint _17081 = _1760 << 4u;
                        uint _17082 = _17081 + 1200u;
                        uint _17083 = _17081 + 1292u;
                        uint _17084 = _17082 + _968;
                        uint _17092 = _17082 + 4u;
                        uint _17093 = _17092 + _968;
                        uint _17101 = _17082 + 8u;
                        uint _17102 = _17101 + _968;
                        uint _17110 = _17082 + 12u;
                        uint _17111 = _17110 + _968;
                        float _17118 = asfloat(heap_ByteAddressBuffer(_956).Load<uint>((min(((_17111 < _968) ? _17110 : _17111), 2147483584u) >> 2u) * 4));
                        uint _17119 = _17083 + _968;
                        uint _1758 = _1757 + 1u;
                        if (_1758 < 4096u)
                        {
                            _1757 = _1758;
                            _1759 = _1760;
                            _1761 = asuint(mad(_17118, NORT_Y, asfloat(heap_ByteAddressBuffer(_956).Load<uint>((min(((_17093 < _968) ? _17092 : _17093), 2147483584u) >> 2u) * 4))));
                            _1763 = asuint(mad(_17118, NORT_X, asfloat(heap_ByteAddressBuffer(_956).Load<uint>((min(((_17084 < _968) ? _17082 : _17084), 2147483584u) >> 2u) * 4))));
                            _1765 = asuint(mad(asfloat(heap_ByteAddressBuffer(_956).Load<uint>((min(((_17119 < _968) ? _17083 : _17119), 2147483584u) >> 2u) * 4)), NORT_Z, asfloat(heap_ByteAddressBuffer(_956).Load<uint>((min(((_17102 < _968) ? _17101 : _17102), 2147483584u) >> 2u) * 4))));
                            continue;
                        }
                        else
                        {
                            _17984 = true;
                            _17742 = false;
                            break;
                        }
                    }
                    else
                    {
                        _17984 = false;
                        _17742 = true;
                        break;
                    }
                }
                bool _18003;
                if (_17742)
                {
                    precise float _1796 = 1.0f - _1742;
                    uint _1798 = 1836u + _968;
                    float _1811 = mad(asfloat((_1739 ? asuint(_1796) : asuint(((_1740 == 0.0f) || (_1706 == 0.0f)) ? 0.0f : _1746)) ^ (2147483648u & _596)), 0.5f, 0.5f);
                    uint _1813 = asuint(asfloat(heap_ByteAddressBuffer(_956).Load<uint>((min(((_1798 < _968) ? 1836u : _1798), 2147483584u) >> 2u) * 4))) + 4294967295u;
                    uint _1814 = uint(float(_1759));
                    float _1824 = (((_1776 | _1777) & 2147483647u) == 0u) ? asfloat(_1776 & _1777) : max(asfloat(_1776), asfloat(_1777));
                    uint _1826 = asuint(_1824);
                    uint _1835 = (_1813 == _1814) ? asuint((((_1826 | _1778) & 2147483647u) == 0u) ? asfloat(_1826 & _1778) : max(_1824, asfloat(_1778))) : 0u;
                    uint _2469;
                    uint _2470;
                    uint _2471;
                    uint _2472;
                    uint _2473;
                    if (1.0f > asfloat(_1835))
                    {
                        precise float _1841 = (-0.0f) - _474;
                        float _1842 = _1490 ? _1841 : _474;
                        float _1843 = mad(_1086, mad(_1770, 0.5f, 0.5f), -0.5f);
                        float _1844 = mad(_1089, mad(_1773, 0.5f, 0.5f), -0.5f);
                        float _1845 = mad(_1086, mad(_1767, 0.5f, 0.5f), -0.5f);
                        precise float _1846 = (-0.0f) - _482;
                        float _1847 = _1490 ? _1846 : _482;
                        uint _1848 = _588 ? asuint(_1710 ? 0.0f : _1708) : 0u;
                        float _1849 = frac(_1843);
                        float _1851 = (_1849 >= 1.0f) ? 0.999999940395355224609375f : _1849;
                        uint _1853 = asuint(_1851);
                        float _1854 = frac(_1844);
                        float _1856 = (_1854 >= 1.0f) ? 0.999999940395355224609375f : _1854;
                        uint _1857 = asuint(_1856);
                        float _1858 = frac(_1845);
                        float _1860 = (_1858 >= 1.0f) ? 0.999999940395355224609375f : _1858;
                        uint _1861 = asuint(_1860);
                        float _1862 = floor(_1845);
                        float _1863 = floor(_1843);
                        float _1864 = floor(_1844);
                        precise float _1865 = 1.0f - _1851;
                        uint _1866 = asuint(_1865);
                        precise float _1867 = 1.0f - _1860;
                        uint _1868 = asuint(_1867);
                        precise float _1869 = 1.0f - _1856;
                        uint _1870 = asuint(_1869);
                        uint _1874;
                        uint _1876;
                        uint _1878;
                        uint _1880;
                        uint _1882;
                        uint _1871 = 0u;
                        uint _1873 = 0u;
                        uint _1875 = 0u;
                        uint _1877 = 0u;
                        uint _1879 = 0u;
                        uint _1881 = 0u;
                        bool _1887;
                        bool _1890;
                        bool _1892;
                        uint _1893;
                        uint _1894;
                        uint _1895;
                        bool _1898;
                        for (;;)
                        {
                            uint _1886 = _1871 >> 2u;
                            _1887 = _1886 != 0u;
                            uint _1889 = (_1871 >> 1u) & 1u;
                            _1890 = _1889 != 0u;
                            uint _1891 = _1871 & 1u;
                            _1892 = _1891 != 0u;
                            _1893 = _1886 + uint(int(_1862));
                            _1894 = _1889 + uint(int(_1863));
                            _1895 = _1891 + uint(int(_1864));
                            _1898 = int(4294967295u) < int((_1895 | _1893) | _1894);
                            if (_1898)
                            {
                                uint _1899 = 1420u + _968;
                                uint _1908 = asuint(asfloat(heap_ByteAddressBuffer(_956).Load<uint>((min(((_1899 < _968) ? 1420u : _1899), 2147483584u) >> 2u) * 4)));
                                uint _1909 = 1424u + _968;
                                uint _17960;
                                uint _17961;
                                uint _17962;
                                uint _17963;
                                uint _17964;
                                if ((int(asuint(asfloat(heap_ByteAddressBuffer(_956).Load<uint>((min(((_1909 < _968) ? 1424u : _1909), 2147483584u) >> 2u) * 4)))) <= int(_1895)) || ((int(_1908) <= int(_1894)) || (int(_1908) <= int(_1893))))
                                {
                                    _17960 = _1873;
                                    _17961 = _1875;
                                    _17962 = _1877;
                                    _17963 = _1879;
                                    _17964 = _1881;
                                }
                                else
                                {
                                    uint _1947 = asuint(heap_Buffer_float4(min(asuint(asfloat(table_lists.Load<uint>((min((((_160 + 1600u) >> 5u) << 2u), 2147483584u) >> 2u) * 4))), 999999u)).Load(min(((((_1080 * _1894) + _1895) + ((_1080 * _1893) * _1070)) + (((_1070 * _1814) * _1070) * _1080)), 134217727u)).x);
                                    uint _1948 = _1947 >> 29u;
                                    uint _2422;
                                    uint _2423;
                                    uint _2424;
                                    uint _2425;
                                    uint _2426;
                                    if ((1u == (1u & _1948)) || (4294967295u == _1947))
                                    {
                                        _2422 = 0u;
                                        _2423 = 0u;
                                        _2424 = 0u;
                                        _2425 = 0u;
                                        _2426 = 0u;
                                    }
                                    else
                                    {
                                        uint _1954 = _1814 << 4u;
                                        precise float _1958 = 0.5f + float(_1894);
                                        precise float _1959 = 1.0f / _1089;
                                        precise float _1960 = 0.5f + float(_1893);
                                        precise float _1961 = 0.5f + float(_1895);
                                        precise float _1965 = _1958 * _1488;
                                        precise float _1969 = _1960 * _1488;
                                        precise float _1973 = (-0.0f) - NORT_Y;
                                        precise float _1974 = _1973 - _1528;
                                        precise float _1976 = _1961 * _1959;
                                        uint _1981 = 1040u + _1954;
                                        uint _1983 = _1981 + _968;
                                        uint _1987 = min(((_1983 < _968) ? _1981 : _1983), 2147483584u) >> 2u;
                                        float4 _2000 = asfloat(uint4(heap_ByteAddressBuffer(_956).Load<uint>((_1987) * 4), heap_ByteAddressBuffer(_956).Load<uint>((_1987 + 1u) * 4), heap_ByteAddressBuffer(_956).Load<uint>((_1987 + 2u) * 4), heap_ByteAddressBuffer(_956).Load<uint>((_1987 + 3u) * 4)));
                                        float _2004 = _2000.w;
                                        uint _2005 = 1132u + _1954;
                                        uint _2007 = _2005 + _968;
                                        uint _2025 = asuint(asfloat(table_lists.Load<uint>((min((((_160 + 736u) >> 5u) << 2u), 2147483584u) >> 2u) * 4)));
                                        bool _2027 = (_2025 >> 31u) != 0u;
                                        uint _2040 = _2027 ? (_2025 << 4u) : asuint(asfloat(view_shifts.Load<uint>((min((min(_2025, 2097151u) << 2u), 2147483584u) >> 2u) * 4)));
                                        uint _2041 = 8u + _2040;
                                        float _2048 = asfloat(heap_ByteAddressBuffer(min(_2027 ? 606783u : _2025, 999999u)).Load<uint>((min(((_2041 < _2040) ? 8u : _2041), 2147483584u) >> 2u) * 4));
                                        float _2050 = mad(_2004, mad(((_1958 == 0.0f) || _1522) ? 0.0f : _1965, 2.0f, -1.0f), _2000.y);
                                        float _2051 = mad(_2004, mad(((_1960 == 0.0f) || _1522) ? 0.0f : _1969, 2.0f, -1.0f), _2000.x);
                                        precise float _2052 = (-0.0f) - NORT_X;
                                        precise float _2053 = _2052 - _1524;
                                        precise float _2054 = (-0.0f) - NORT_Z;
                                        precise float _2055 = _2054 - _1532;
                                        float _2056 = mad(asfloat(heap_ByteAddressBuffer(_956).Load<uint>((min(((_2007 < _968) ? _2005 : _2007), 2147483584u) >> 2u) * 4)), mad(((_1961 == 0.0f) || (_1959 == 0.0f)) ? 0.0f : _1976, 2.0f, -1.0f), _2000.z);
                                        precise float _2057 = _1974 + _2050;
                                        precise float _2058 = _2050 - NORT_Y;
                                        precise float _2059 = _2053 + _2051;
                                        precise float _2060 = _2051 - NORT_X;
                                        precise float _2061 = _2055 + _2056;
                                        precise float _2062 = _2057 * _2057;
                                        precise float _2063 = _2056 - NORT_Z;
                                        float _2065 = mad(_2061, _2061, mad(_2059, _2059, _2062));
                                        float _2066 = rsqrt(_2065);
                                        float _2067 = sqrt(_2065);
                                        precise float _2068 = (-0.0f) - _2066;
                                        precise float _2069 = _2057 * _2068;
                                        bool _2071 = _2068 == 0.0f;
                                        float _2073 = ((_2057 == 0.0f) || _2071) ? 0.0f : _2069;
                                        precise float _2075 = _2059 * _2068;
                                        float _2078 = ((_2059 == 0.0f) || _2071) ? 0.0f : _2075;
                                        precise float _2080 = _2061 * _2066;
                                        float _2084 = ((_2061 == 0.0f) || (_2066 == 0.0f)) ? 0.0f : _2080;
                                        float _2085 = abs(_2078);
                                        float _2086 = abs(_2073);
                                        uint _2088 = asuint(_2085);
                                        uint _2089 = asuint(_2086);
                                        uint _2090 = _2088 | _2089;
                                        bool _2092 = (_2090 & 2147483647u) == 0u;
                                        float _2098 = _2092 ? asfloat(_2090) : min(_2085, _2086);
                                        precise float _2102 = 5.4210108624275221700372640043497e-20f + (_2092 ? asfloat(_2088 & _2089) : max(_2085, _2086));
                                        precise float _2103 = 1.0f / _2102;
                                        precise float _2104 = _2098 * _2103;
                                        float _2108 = ((_2098 == 0.0f) || (_2103 == 0.0f)) ? 0.0f : _2104;
                                        uint _2110 = 1384u + _968;
                                        uint _2120 = 1360u + _968;
                                        float _2128 = asfloat(heap_ByteAddressBuffer(_956).Load<uint>((min(((_2120 < _968) ? 1360u : _2120), 2147483584u) >> 2u) * 4));
                                        uint _2129 = 1364u + _968;
                                        float _2137 = asfloat(heap_ByteAddressBuffer(_956).Load<uint>((min(((_2129 < _968) ? 1364u : _2129), 2147483584u) >> 2u) * 4));
                                        uint _2138 = 1416u + _968;
                                        uint _2147 = asuint(asfloat(heap_ByteAddressBuffer(_956).Load<uint>((min(((_2138 < _968) ? 1416u : _2138), 2147483584u) >> 2u) * 4)));
                                        precise float _2152 = 1.0f - abs(_2084);
                                        float _2153 = mad(mad(mad(mad(mad(_2108, -0.0251390971243381500244140625f, 0.0419038832187652587890625f), _2108, 0.08817707002162933349609375f), _2108, -0.2473337352275848388671875f), _2108, 0.006157201714813709259033203125f), _2108, 0.63622653484344482421875f);
                                        float _2154 = sqrt(_2152);
                                        uint _2156 = _2147 + 2u;
                                        float _2157 = float(_2147);
                                        precise float _2158 = (-0.0f) - _2153;
                                        bool _2168 = (-0.0f) < _2084;
                                        float _2171 = asfloat((_2085 < _2086) ? asuint(mad(_2158, _2108, 0.9999959468841552734375f)) : asuint(mad(_2153, _2108, 4.0675854506844189018011093139648e-06f)));
                                        precise float _2172 = (-0.0f) - _2171;
                                        float _2173 = mad(_2154, _2172, _2154);
                                        precise float _2175 = _2171 * _2154;
                                        precise float _2184 = 1.0f - _2173;
                                        float _2192 = float(1u + (_2156 * ((_1947 >> 7u) & 1023u)));
                                        float _2194 = mad(asfloat((_2168 ? asuint(mad(_2172, _2154, 1.0f)) : asuint(_2173)) ^ (2147483648u & asuint(_2078))), 0.5f, 0.5f);
                                        float _2195 = float(1u + (_2156 * (127u & _1947)));
                                        float _2197 = mad(asfloat((_2168 ? asuint(_2184) : asuint(((_2171 == 0.0f) || (_2154 == 0.0f)) ? 0.0f : _2175)) ^ (2147483648u & asuint(_2073))), 0.5f, 0.5f);
                                        float _2198 = mad(_2157, _1811, _2192);
                                        float _2199 = mad(_2157, _1756, _2195);
                                        float _2200 = mad(_2157, _2194, _2195);
                                        float _2201 = mad(_2157, _2197, _2192);
                                        precise float _2202 = _2137 * _2198;
                                        bool _2203 = _2137 == 0.0f;
                                        float _2206 = (_2203 || (_2198 == 0.0f)) ? 0.0f : _2202;
                                        precise float _2207 = _2128 * _2199;
                                        bool _2208 = _2128 == 0.0f;
                                        float _2211 = (_2208 || (_2199 == 0.0f)) ? 0.0f : _2207;
                                        precise float _2212 = _2128 * _2200;
                                        precise float _2216 = _2137 * _2201;
                                        uint _2229 = asuint(asfloat(table_lists.Load<uint>((min((((_160 + 1824u) >> 5u) << 2u), 2147483584u) >> 2u) * 4)));
                                        float4 _2235 = heap_Texture2D_float4(_2229).GatherRed(_52, float2((_2208 || (_2200 == 0.0f)) ? 0.0f : _2212, (_2203 || (_2201 == 0.0f)) ? 0.0f : _2216));
                                        float _2236 = _2235.x;
                                        float _2238 = _2235.y;
                                        float _2240 = _2235.z;
                                        float _2242 = _2235.w;
                                        float4 _2249 = heap_Texture2D_float4(min(min((asuint(asfloat(heap_ByteAddressBuffer(_956).Load<uint>((min(((_2110 < _968) ? 1384u : _2110), 2147483584u) >> 2u) * 4))) << 5u) >> 5u, 606782u), 999999u)).SampleLevel(_53, float2(_2211, _2206), 0.0f);
                                        float _2251 = _2249.x;
                                        float _2252 = _2249.y;
                                        float _2253 = _2249.z;
                                        float4 _2255 = heap_Texture2D_float4(_2229).SampleLevel(_53, float2(_2211, _2206), 0.0f);
                                        float _2257 = _2255.x;
                                        precise float _2259 = _2058 * _2058;
                                        float _2262 = rsqrt(mad(_2063, _2063, mad(_2060, _2060, _2259)));
                                        precise float _2263 = _2262 * _2058;
                                        bool _2264 = _2262 == 0.0f;
                                        float _2267 = (_2264 || (_2058 == 0.0f)) ? 0.0f : _2263;
                                        precise float _2268 = _2262 * _2060;
                                        precise float _2272 = _2267 * _1705;
                                        float _2303 = frac(mad(_2194, _2157, -0.5f));
                                        float _2305 = (_2303 >= 1.0f) ? 0.999999940395355224609375f : _2303;
                                        float _2308 = asfloat(((((asuint(_2242) & 2147483647u) == 0u) ? 0.0f : max(0.0f, _2242)) >= _2067) ? 1065353216u : 0u);
                                        precise float _2309 = asfloat(((((asuint(_2240) & 2147483647u) == 0u) ? 0.0f : max(0.0f, _2240)) >= _2067) ? 1065353216u : 0u) - _2308;
                                        float _2312 = asfloat(((((asuint(_2236) & 2147483647u) == 0u) ? 0.0f : max(0.0f, _2236)) >= _2067) ? 1065353216u : 0u);
                                        precise float _2313 = asfloat(((((asuint(_2238) & 2147483647u) == 0u) ? 0.0f : max(0.0f, _2238)) >= _2067) ? 1065353216u : 0u) - _2312;
                                        float _2314 = mad(_2309, _2305, _2308);
                                        float _2315 = frac(mad(_2197, _2157, -0.5f));
                                        precise float _2319 = _2262 * _2063;
                                        uint _2323 = (0u == (4u & _1948)) ? ((_1947 >> 17u) & 4095u) : 8189u;
                                        precise float _2324 = mad(_2305, _2313, _2312) - _2314;
                                        float _2325 = mad((_2264 || (_2063 == 0.0f)) ? 0.0f : _2319, _1847, mad((_2264 || (_2060 == 0.0f)) ? 0.0f : _2268, _1842, ((_2267 == 0.0f) || (_1705 == 0.0f)) ? 0.0f : _2272));
                                        precise float _2327 = _2048 * _2251;
                                        bool _2328 = _2048 == 0.0f;
                                        float _2333 = mad(_2324, (_2315 >= 1.0f) ? 0.999999940395355224609375f : _2315, _2314);
                                        uint _2334 = asuint(_2333);
                                        float _2338 = ((asuint(_2325) & 2147483647u) == 0u) ? 0.0f : max(0.0f, _2325);
                                        precise float _2339 = _2048 * _2253;
                                        float _2356 = (((_2334 | _1848) & 2147483647u) == 0u) ? asfloat(_2334 & _1848) : max(_2333, asfloat(_1848));
                                        precise float _2357 = _2048 * _2252;
                                        precise float _2362 = _2356 * _2338;
                                        float _2366 = ((_2356 == 0.0f) || (_2338 == 0.0f)) ? 0.0f : _2362;
                                        bool _2367 = 8191u == _918;
                                        uint _2385;
                                        if (_2367)
                                        {
                                            bool _2368 = 0u != _2323;
                                            bool _2369 = 8189u != _2323;
                                            precise float _2371 = _2366 * _1702;
                                            bool _2372 = _2366 == 0.0f;
                                            precise float _2380 = _2366 * _1703;
                                            _2385 = asuint((_2369 ? (!_2368) : true) ? ((_2372 || _1710) ? 0.0f : _2380) : ((_2369 && _2368) ? ((_2372 || (_1702 == 0.0f)) ? 0.0f : _2371) : asfloat(_2323)));
                                        }
                                        else
                                        {
                                            _2385 = _2323;
                                        }
                                        bool _2386 = 8190u != _918;
                                        bool _2390 = !_2367;
                                        bool _2391 = _2386 && _2390;
                                        bool _2393 = _2386 && (_2367 ? false : true);
                                        uint _2397 = _2391 ? (((_2385 == _1494) ? _2393 : ((_2385 == _918) && _2393)) ? 1065353216u : 0u) : _2385;
                                        float _2398 = asfloat(_2397);
                                        precise float _2399 = _2366 * _2398;
                                        uint _2406 = _2390 ? asuint(_2391 ? (((_2366 == 0.0f) || (_2398 == 0.0f)) ? 0.0f : _2399) : _2366) : _2397;
                                        float _2407 = asfloat(_2406);
                                        precise float _2408 = _2407 * _2407;
                                        precise float _2411 = 24.9999980926513671875f * _2408;
                                        float _2414 = (_2408 == 0.0f) ? 0.0f : _2411;
                                        precise float _2415 = _2414 * _2407;
                                        _2422 = asuint((_2328 || (_2251 == 0.0f)) ? 0.0f : _2327);
                                        _2423 = asuint((_2328 || (_2252 == 0.0f)) ? 0.0f : _2357);
                                        _2424 = asuint((_2328 || (_2253 == 0.0f)) ? 0.0f : _2339);
                                        _2425 = asuint(((asuint(_2257) & 2147483647u) == 0u) ? 0.0f : max(0.0f, _2257));
                                        _2426 = (0.20000000298023223876953125f > _2407) ? asuint(((_2414 == 0.0f) || (_2407 == 0.0f)) ? 0.0f : _2415) : _2406;
                                    }
                                    float _2430 = asfloat(_1892 ? _1857 : _1870);
                                    float _2431 = asfloat(_1887 ? _1861 : _1868);
                                    precise float _2432 = _2430 * _2431;
                                    float _2436 = ((_2430 == 0.0f) || (_2431 == 0.0f)) ? 0.0f : _2432;
                                    float _2437 = asfloat(_1890 ? _1853 : _1866);
                                    precise float _2438 = _2436 * _2437;
                                    float _2442 = ((_2436 == 0.0f) || (_2437 == 0.0f)) ? 0.0f : _2438;
                                    float _2443 = asfloat(_2426);
                                    precise float _2444 = _2442 * _2443;
                                    float _2448 = ((_2442 == 0.0f) || (_2443 == 0.0f)) ? 0.0f : _2444;
                                    _17960 = asuint(mad(_2448, asfloat(_2425), asfloat(_1873)));
                                    _17961 = asuint(mad(_2448, asfloat(_2424), asfloat(_1875)));
                                    _17962 = asuint(mad(_2448, asfloat(_2423), asfloat(_1877)));
                                    _17963 = asuint(mad(_2448, asfloat(_2422), asfloat(_1879)));
                                    _17964 = asuint(mad(_2442, _2443, asfloat(_1881)));
                                }
                                _1874 = _17960;
                                _1876 = _17961;
                                _1878 = _17962;
                                _1880 = _17963;
                                _1882 = _17964;
                            }
                            else
                            {
                                _1874 = _1873;
                                _1876 = _1875;
                                _1878 = _1877;
                                _1880 = _1879;
                                _1882 = _1881;
                            }
                            uint _1872 = _1871 + 1u;
                            if (_1872 == 8u)
                            {
                                break;
                            }
                            else
                            {
                                _1871 = _1872;
                                _1873 = _1874;
                                _1875 = _1876;
                                _1877 = _1878;
                                _1879 = _1880;
                                _1881 = _1882;
                                continue;
                            }
                        }
                        _2469 = _1874;
                        _2470 = _1876;
                        _2471 = _1878;
                        _2472 = _1880;
                        _2473 = _1882;
                    }
                    else
                    {
                        _2469 = 0u;
                        _2470 = 0u;
                        _2471 = 0u;
                        _2472 = 0u;
                        _2473 = 0u;
                    }
                    float _2474 = asfloat(_2473);
                    bool _2475 = 0.0f < _2474;
                    precise float _2476 = 1.0f / _2474;
                    float _2477 = _2475 ? _2476 : _1705;
                    float _2478 = asfloat(_2472);
                    precise float _2479 = _2477 * _2478;
                    bool _2480 = _2477 == 0.0f;
                    float _2486 = asfloat(_2471);
                    precise float _2487 = _2477 * _2486;
                    float _2493 = asfloat(_2470);
                    precise float _2494 = _2477 * _2493;
                    float _2500 = asfloat(_2469);
                    precise float _2501 = _2477 * _2500;
                    uint _3193;
                    uint _3194;
                    uint _3195;
                    uint _3196;
                    uint _3197;
                    bool _17744;
                    bool _17986;
                    if (0.0f == _2474)
                    {
#ifndef NORT_METER_ONLY
                        // CGBJ C3NORT ghost51: a day ray whose probes beyond its opening gave nothing takes its pixel's.
                        float3 nort_next = nort_again(nort_moved, float3(_460, _464, _448), nort_from, float3(_1524, _1528, _1532));
                        nort_back = nort_moved;
                        float _2508 = nort_next.x;
                        float _2510 = nort_next.y;
                        float _2511 = nort_next.z;
#else
                        float _2508 = mad(1.73205077648162841796875f, _1524, NORT_X);
                        float _2510 = mad(1.73205077648162841796875f, _1528, NORT_Y);
                        float _2511 = mad(1.73205077648162841796875f, _1532, NORT_Z);
#endif
                        uint _2513 = asuint(mad(_1004, _2508, _977));
                        uint _2515 = asuint(mad(_1004, _2510, _986));
                        uint _2517 = asuint(mad(_1013, _2511, _995));
                        uint _2520;
                        _2520 = 0u;
                        bool _17746;
                        bool _17985;
                        uint _2518 = 0u;
                        uint _2522 = _2517;
                        uint _2524 = _2513;
                        uint _2526 = _2515;
                        float _2528;
                        float _2531;
                        float _2534;
                        uint _2537;
                        uint _2538;
                        uint _2539;
                        bool _2544;
                        for (;;)
                        {
                            _2528 = asfloat(_2524);
                            _2531 = asfloat(_2526);
                            _2534 = asfloat(_2522);
                            _2537 = 2147483647u & _2524;
                            _2538 = 2147483647u & _2526;
                            _2539 = 2147483647u & _2522;
                            _2544 = (_1813 <= _2520) ? false : ((abs(_2534) <= 1.0f) ? ((abs(_2531) <= 1.0f) ? (!(abs(_2528) <= 1.0f)) : true) : true);
                            if (_2544)
                            {
                                uint _2521 = _2520 + 1u;
                                uint _17031 = _2521 << 4u;
                                uint _17032 = _17031 + 1200u;
                                uint _17033 = _17031 + 1292u;
                                uint _17034 = _17032 + _968;
                                uint _17042 = _17032 + 4u;
                                uint _17043 = _17042 + _968;
                                uint _17051 = _17032 + 8u;
                                uint _17052 = _17051 + _968;
                                uint _17060 = _17032 + 12u;
                                uint _17061 = _17060 + _968;
                                float _17068 = asfloat(heap_ByteAddressBuffer(_956).Load<uint>((min(((_17061 < _968) ? _17060 : _17061), 2147483584u) >> 2u) * 4));
                                uint _17069 = _17033 + _968;
                                uint _2519 = _2518 + 1u;
                                if (_2519 < 4096u)
                                {
                                    _2518 = _2519;
                                    _2520 = _2521;
                                    _2522 = asuint(mad(asfloat(heap_ByteAddressBuffer(_956).Load<uint>((min(((_17069 < _968) ? _17033 : _17069), 2147483584u) >> 2u) * 4)), _2511, asfloat(heap_ByteAddressBuffer(_956).Load<uint>((min(((_17052 < _968) ? _17051 : _17052), 2147483584u) >> 2u) * 4))));
                                    _2524 = asuint(mad(_17068, _2508, asfloat(heap_ByteAddressBuffer(_956).Load<uint>((min(((_17034 < _968) ? _17032 : _17034), 2147483584u) >> 2u) * 4))));
                                    _2526 = asuint(mad(_17068, _2510, asfloat(heap_ByteAddressBuffer(_956).Load<uint>((min(((_17043 < _968) ? _17042 : _17043), 2147483584u) >> 2u) * 4))));
                                    continue;
                                }
                                else
                                {
                                    _17985 = true;
                                    _17746 = false;
                                    break;
                                }
                            }
                            else
                            {
                                _17985 = false;
                                _17746 = true;
                                break;
                            }
                        }
                        uint _17950;
                        uint _17951;
                        uint _17952;
                        uint _17953;
                        uint _17954;
                        bool _18005;
                        if (_17746)
                        {
                            float _2555 = (((_2537 | _2538) & 2147483647u) == 0u) ? asfloat(_2537 & _2538) : max(asfloat(_2537), asfloat(_2538));
                            uint _2557 = asuint(_2555);
                            uint _2565 = uint(float(_2520));
                            uint _2567 = (_1813 == _2565) ? asuint((((_2557 | _2539) & 2147483647u) == 0u) ? asfloat(_2557 & _2539) : max(_2555, asfloat(_2539))) : 0u;
                            uint _3155;
                            uint _3156;
                            uint _3157;
                            uint _3158;
                            uint _3159;
                            if (1.0f > asfloat(_2567))
                            {
                                float _2573 = mad(_1086, mad(_2531, 0.5f, 0.5f), -0.5f);
                                float _2574 = mad(_1089, mad(_2534, 0.5f, 0.5f), -0.5f);
                                float _2575 = mad(_1086, mad(_2528, 0.5f, 0.5f), -0.5f);
                                float _2576 = frac(_2573);
                                float _2578 = (_2576 >= 1.0f) ? 0.999999940395355224609375f : _2576;
                                uint _2579 = asuint(_2578);
                                float _2580 = frac(_2574);
                                float _2582 = (_2580 >= 1.0f) ? 0.999999940395355224609375f : _2580;
                                uint _2583 = asuint(_2582);
                                float _2584 = frac(_2575);
                                float _2586 = (_2584 >= 1.0f) ? 0.999999940395355224609375f : _2584;
                                uint _2587 = asuint(_2586);
                                float _2588 = floor(_2575);
                                float _2589 = floor(_2573);
                                float _2590 = floor(_2574);
                                precise float _2591 = 1.0f - _2578;
                                uint _2592 = asuint(_2591);
                                precise float _2593 = 1.0f - _2586;
                                uint _2594 = asuint(_2593);
                                precise float _2595 = 1.0f - _2582;
                                uint _2596 = asuint(_2595);
                                uint _2600;
                                uint _2602;
                                uint _2604;
                                uint _2606;
                                uint _2608;
                                uint _2597 = 0u;
                                uint _2599 = 0u;
                                uint _2601 = 0u;
                                uint _2603 = 0u;
                                uint _2605 = 0u;
                                uint _2607 = 0u;
                                bool _2613;
                                bool _2616;
                                bool _2618;
                                uint _2619;
                                uint _2620;
                                uint _2621;
                                bool _2624;
                                for (;;)
                                {
                                    uint _2612 = _2597 >> 2u;
                                    _2613 = _2612 != 0u;
                                    uint _2615 = (_2597 >> 1u) & 1u;
                                    _2616 = _2615 != 0u;
                                    uint _2617 = _2597 & 1u;
                                    _2618 = _2617 != 0u;
                                    _2619 = _2612 + uint(int(_2588));
                                    _2620 = _2615 + uint(int(_2589));
                                    _2621 = _2617 + uint(int(_2590));
                                    _2624 = int(4294967295u) < int((_2621 | _2619) | _2620);
                                    if (_2624)
                                    {
                                        uint _2625 = 1420u + _968;
                                        uint _2633 = asuint(asfloat(heap_ByteAddressBuffer(_956).Load<uint>((min(((_2625 < _968) ? 1420u : _2625), 2147483584u) >> 2u) * 4)));
                                        uint _2634 = 1424u + _968;
                                        uint _17955;
                                        uint _17956;
                                        uint _17957;
                                        uint _17958;
                                        uint _17959;
                                        if ((int(asuint(asfloat(heap_ByteAddressBuffer(_956).Load<uint>((min(((_2634 < _968) ? 1424u : _2634), 2147483584u) >> 2u) * 4)))) <= int(_2621)) || ((int(_2633) <= int(_2620)) || (int(_2633) <= int(_2619))))
                                        {
                                            _17955 = _2599;
                                            _17956 = _2601;
                                            _17957 = _2603;
                                            _17958 = _2605;
                                            _17959 = _2607;
                                        }
                                        else
                                        {
                                            uint _2671 = asuint(heap_Buffer_float4(min(asuint(asfloat(table_lists.Load<uint>((min((((_160 + 1600u) >> 5u) << 2u), 2147483584u) >> 2u) * 4))), 999999u)).Load(min(((((_1080 * _2620) + _2621) + ((_1080 * _2619) * _1070)) + (((_1070 * _2565) * _1070) * _1080)), 134217727u)).x);
                                            uint _2672 = _2671 >> 29u;
                                            uint _3108;
                                            uint _3109;
                                            uint _3110;
                                            uint _3111;
                                            uint _3112;
                                            if ((1u == (1u & _2672)) || (4294967295u == _2671))
                                            {
                                                _3108 = 0u;
                                                _3109 = 0u;
                                                _3110 = 0u;
                                                _3111 = 0u;
                                                _3112 = 0u;
                                            }
                                            else
                                            {
                                                uint _2677 = _2565 << 4u;
                                                precise float _2681 = 0.5f + float(_2620);
                                                precise float _2682 = 1.0f / _1089;
                                                precise float _2683 = 0.5f + float(_2619);
                                                precise float _2684 = 0.5f + float(_2621);
                                                precise float _2686 = _2681 * _1488;
                                                precise float _2690 = _2683 * _1488;
                                                precise float _2695 = _2684 * _2682;
                                                uint _2700 = 1040u + _2677;
                                                uint _2701 = _2700 + _968;
                                                uint _2705 = min(((_2701 < _968) ? _2700 : _2701), 2147483584u) >> 2u;
                                                float4 _2718 = asfloat(uint4(heap_ByteAddressBuffer(_956).Load<uint>((_2705) * 4), heap_ByteAddressBuffer(_956).Load<uint>((_2705 + 1u) * 4), heap_ByteAddressBuffer(_956).Load<uint>((_2705 + 2u) * 4), heap_ByteAddressBuffer(_956).Load<uint>((_2705 + 3u) * 4)));
                                                float _2722 = _2718.w;
                                                uint _2723 = 1132u + _2677;
                                                uint _2724 = _2723 + _968;
                                                uint _2741 = asuint(asfloat(table_lists.Load<uint>((min((((_160 + 736u) >> 5u) << 2u), 2147483584u) >> 2u) * 4)));
                                                bool _2743 = (_2741 >> 31u) != 0u;
                                                uint _2756 = _2743 ? (_2741 << 4u) : asuint(asfloat(view_shifts.Load<uint>((min((min(_2741, 2097151u) << 2u), 2147483584u) >> 2u) * 4)));
                                                uint _2757 = 8u + _2756;
                                                float _2764 = asfloat(heap_ByteAddressBuffer(min(_2743 ? 606783u : _2741, 999999u)).Load<uint>((min(((_2757 < _2756) ? 8u : _2757), 2147483584u) >> 2u) * 4));
                                                precise float _2769 = mad(_2722, mad(((_2681 == 0.0f) || _1522) ? 0.0f : _2686, 2.0f, -1.0f), _2718.y) - _2510;
                                                precise float _2771 = mad(_2722, mad(((_2683 == 0.0f) || _1522) ? 0.0f : _2690, 2.0f, -1.0f), _2718.x) - _2508;
                                                precise float _2772 = _2769 * _2769;
                                                precise float _2773 = mad(asfloat(heap_ByteAddressBuffer(_956).Load<uint>((min(((_2724 < _968) ? _2723 : _2724), 2147483584u) >> 2u) * 4)), mad(((_2684 == 0.0f) || (_2682 == 0.0f)) ? 0.0f : _2695, 2.0f, -1.0f), _2718.z) - _2511;
                                                float _2775 = mad(_2773, _2773, mad(_2771, _2771, _2772));
                                                float _2776 = rsqrt(_2775);
                                                float _2777 = sqrt(_2775);
                                                precise float _2778 = (-0.0f) - _2776;
                                                precise float _2779 = _2769 * _2778;
                                                bool _2780 = _2769 == 0.0f;
                                                bool _2781 = _2778 == 0.0f;
                                                float _2783 = (_2780 || _2781) ? 0.0f : _2779;
                                                precise float _2785 = _2771 * _2778;
                                                bool _2786 = _2771 == 0.0f;
                                                float _2788 = (_2786 || _2781) ? 0.0f : _2785;
                                                precise float _2790 = _2773 * _2776;
                                                bool _2792 = _2776 == 0.0f;
                                                float _2794 = ((_2773 == 0.0f) || _2792) ? 0.0f : _2790;
                                                precise float _2795 = _2776 * _2769;
                                                float _2797 = (_2792 || _2780) ? 0.0f : _2795;
                                                precise float _2798 = _2776 * _2771;
                                                float _2801 = abs(_2788);
                                                float _2802 = abs(_2783);
                                                uint _2804 = asuint(_2801);
                                                uint _2805 = asuint(_2802);
                                                uint _2806 = _2804 | _2805;
                                                bool _2808 = (_2806 & 2147483647u) == 0u;
                                                float _2814 = _2808 ? asfloat(_2806) : min(_2801, _2802);
                                                precise float _2818 = 5.4210108624275221700372640043497e-20f + (_2808 ? asfloat(_2804 & _2805) : max(_2801, _2802));
                                                precise float _2819 = _2797 * _478;
                                                precise float _2824 = 1.0f / _2818;
                                                float _2826 = mad(_2794, _482, mad((_2792 || _2786) ? 0.0f : _2798, _474, ((_2797 == 0.0f) || (_478 == 0.0f)) ? 0.0f : _2819));
                                                precise float _2828 = _2814 * _2824;
                                                float _2832 = ((_2814 == 0.0f) || (_2824 == 0.0f)) ? 0.0f : _2828;
                                                float _2836 = ((asuint(_2826) & 2147483647u) == 0u) ? 0.0f : max(0.0f, _2826);
                                                uint _2838 = 1384u + _968;
                                                uint _2847 = 1360u + _968;
                                                float _2854 = asfloat(heap_ByteAddressBuffer(_956).Load<uint>((min(((_2847 < _968) ? 1360u : _2847), 2147483584u) >> 2u) * 4));
                                                uint _2855 = 1364u + _968;
                                                float _2862 = asfloat(heap_ByteAddressBuffer(_956).Load<uint>((min(((_2855 < _968) ? 1364u : _2855), 2147483584u) >> 2u) * 4));
                                                uint _2863 = 1416u + _968;
                                                uint _2871 = asuint(asfloat(heap_ByteAddressBuffer(_956).Load<uint>((min(((_2863 < _968) ? 1416u : _2863), 2147483584u) >> 2u) * 4)));
                                                precise float _2876 = 1.0f - abs(_2794);
                                                float _2877 = mad(mad(mad(mad(mad(_2832, -0.0251390971243381500244140625f, 0.0419038832187652587890625f), _2832, 0.08817707002162933349609375f), _2832, -0.2473337352275848388671875f), _2832, 0.006157201714813709259033203125f), _2832, 0.63622653484344482421875f);
                                                float _2878 = sqrt(_2876);
                                                uint _2880 = _2871 + 2u;
                                                precise float _2881 = (-0.0f) - _2877;
                                                bool _2890 = (-0.0f) < _2794;
                                                float _2893 = asfloat((_2801 < _2802) ? asuint(mad(_2881, _2832, 0.9999959468841552734375f)) : asuint(mad(_2877, _2832, 4.0675854506844189018011093139648e-06f)));
                                                precise float _2894 = (-0.0f) - _2893;
                                                float _2895 = mad(_2878, _2894, _2878);
                                                precise float _2897 = _2893 * _2878;
                                                precise float _2906 = 1.0f - _2895;
                                                float _2913 = float(_2871);
                                                float _2915 = float(1u + (_2880 * ((_2671 >> 7u) & 1023u)));
                                                float _2917 = mad(asfloat((_2890 ? asuint(mad(_2894, _2878, 1.0f)) : asuint(_2895)) ^ (2147483648u & asuint(_2788))), 0.5f, 0.5f);
                                                float _2918 = float(1u + (_2880 * (127u & _2671)));
                                                float _2920 = mad(asfloat((_2890 ? asuint(_2906) : asuint(((_2893 == 0.0f) || (_2878 == 0.0f)) ? 0.0f : _2897)) ^ (2147483648u & asuint(_2783))), 0.5f, 0.5f);
                                                float _2921 = mad(_2913, _1811, _2915);
                                                float _2922 = mad(_2913, _1756, _2918);
                                                float _2923 = mad(_2913, _2917, _2918);
                                                float _2924 = mad(_2913, _2920, _2915);
                                                precise float _2925 = _2862 * _2921;
                                                bool _2926 = _2862 == 0.0f;
                                                float _2929 = (_2926 || (_2921 == 0.0f)) ? 0.0f : _2925;
                                                precise float _2931 = _2854 * _2922;
                                                bool _2932 = _2854 == 0.0f;
                                                float _2935 = (_2932 || (_2922 == 0.0f)) ? 0.0f : _2931;
                                                precise float _2936 = _2854 * _2923;
                                                precise float _2940 = _2862 * _2924;
                                                uint _2952 = asuint(asfloat(table_lists.Load<uint>((min((((_160 + 1824u) >> 5u) << 2u), 2147483584u) >> 2u) * 4)));
                                                float4 _2958 = heap_Texture2D_float4(_2952).GatherRed(_52, float2((_2932 || (_2923 == 0.0f)) ? 0.0f : _2936, (_2926 || (_2924 == 0.0f)) ? 0.0f : _2940));
                                                float _2959 = _2958.x;
                                                float _2961 = _2958.y;
                                                float _2963 = _2958.z;
                                                float _2965 = _2958.w;
                                                float4 _2972 = heap_Texture2D_float4(min(min((asuint(asfloat(heap_ByteAddressBuffer(_956).Load<uint>((min(((_2838 < _968) ? 1384u : _2838), 2147483584u) >> 2u) * 4))) << 5u) >> 5u, 606782u), 999999u)).SampleLevel(_53, float2(_2935, _2929), 0.0f);
                                                float _2974 = _2972.x;
                                                float _2975 = _2972.y;
                                                float _2976 = _2972.z;
                                                float4 _2978 = heap_Texture2D_float4(_2952).SampleLevel(_53, float2(_2935, _2929), 0.0f);
                                                float _2980 = _2978.x;
                                                float _3007 = frac(mad(_2917, _2913, -0.5f));
                                                float _3009 = (_3007 >= 1.0f) ? 0.999999940395355224609375f : _3007;
                                                float _3012 = asfloat(((((asuint(_2965) & 2147483647u) == 0u) ? 0.0f : max(0.0f, _2965)) >= _2777) ? 1065353216u : 0u);
                                                precise float _3013 = asfloat(((((asuint(_2963) & 2147483647u) == 0u) ? 0.0f : max(0.0f, _2963)) >= _2777) ? 1065353216u : 0u) - _3012;
                                                float _3015 = asfloat(((((asuint(_2959) & 2147483647u) == 0u) ? 0.0f : max(0.0f, _2959)) >= _2777) ? 1065353216u : 0u);
                                                precise float _3016 = asfloat(((((asuint(_2961) & 2147483647u) == 0u) ? 0.0f : max(0.0f, _2961)) >= _2777) ? 1065353216u : 0u) - _3015;
                                                uint _3017 = (0u == (4u & _2672)) ? ((_2671 >> 17u) & 4095u) : 8189u;
                                                float _3018 = mad(_3013, _3009, _3012);
                                                float _3020 = frac(mad(_2920, _2913, -0.5f));
                                                precise float _3028 = mad(_3009, _3016, _3015) - _3018;
                                                float _3029 = mad(_3028, (_3020 >= 1.0f) ? 0.999999940395355224609375f : _3020, _3018);
                                                precise float _3031 = _2764 * _2976;
                                                bool _3032 = _2764 == 0.0f;
                                                precise float _3037 = _2764 * _2974;
                                                float _3045 = ((asuint(_3029) & 2147483647u) == 0u) ? 0.0f : max(0.0f, _3029);
                                                precise float _3046 = _2764 * _2975;
                                                precise float _3051 = _3045 * _2836;
                                                float _3055 = ((_3045 == 0.0f) || (_2836 == 0.0f)) ? 0.0f : _3051;
                                                bool _3056 = 8191u == _918;
                                                uint _3074;
                                                if (_3056)
                                                {
                                                    bool _3057 = 0u != _3017;
                                                    bool _3058 = 8189u != _3017;
                                                    precise float _3060 = _3055 * _1702;
                                                    bool _3061 = _3055 == 0.0f;
                                                    precise float _3069 = _3055 * _1703;
                                                    _3074 = asuint((_3058 ? (!_3057) : true) ? ((_3061 || _1710) ? 0.0f : _3069) : ((_3058 && _3057) ? ((_3061 || (_1702 == 0.0f)) ? 0.0f : _3060) : asfloat(_3017)));
                                                }
                                                else
                                                {
                                                    _3074 = _3017;
                                                }
                                                bool _3075 = 8190u != _918;
                                                bool _3078 = !_3056;
                                                bool _3079 = _3075 && _3078;
                                                bool _3081 = _3075 && (_3056 ? false : true);
                                                uint _3085 = _3079 ? (((_3074 == _1494) ? _3081 : ((_3074 == _918) && _3081)) ? 1065353216u : 0u) : _3074;
                                                float _3086 = asfloat(_3085);
                                                precise float _3087 = _3055 * _3086;
                                                uint _3094 = _3078 ? asuint(_3079 ? (((_3055 == 0.0f) || (_3086 == 0.0f)) ? 0.0f : _3087) : _3055) : _3085;
                                                float _3095 = asfloat(_3094);
                                                precise float _3096 = _3095 * _3095;
                                                precise float _3098 = 24.9999980926513671875f * _3096;
                                                float _3100 = (_3096 == 0.0f) ? 0.0f : _3098;
                                                precise float _3101 = _3100 * _3095;
                                                _3108 = asuint((_3032 || (_2974 == 0.0f)) ? 0.0f : _3037);
                                                _3109 = asuint((_3032 || (_2975 == 0.0f)) ? 0.0f : _3046);
                                                _3110 = asuint((_3032 || (_2976 == 0.0f)) ? 0.0f : _3031);
                                                _3111 = asuint(((asuint(_2980) & 2147483647u) == 0u) ? 0.0f : max(0.0f, _2980));
                                                _3112 = (0.20000000298023223876953125f > _3095) ? asuint(((_3100 == 0.0f) || (_3095 == 0.0f)) ? 0.0f : _3101) : _3094;
                                            }
                                            float _3116 = asfloat(_2618 ? _2583 : _2596);
                                            float _3117 = asfloat(_2613 ? _2587 : _2594);
                                            precise float _3118 = _3116 * _3117;
                                            float _3122 = ((_3116 == 0.0f) || (_3117 == 0.0f)) ? 0.0f : _3118;
                                            float _3123 = asfloat(_2616 ? _2579 : _2592);
                                            precise float _3124 = _3122 * _3123;
                                            float _3128 = ((_3122 == 0.0f) || (_3123 == 0.0f)) ? 0.0f : _3124;
                                            float _3129 = asfloat(_3112);
                                            precise float _3130 = _3128 * _3129;
                                            float _3134 = ((_3128 == 0.0f) || (_3129 == 0.0f)) ? 0.0f : _3130;
                                            _17955 = asuint(mad(_3134, asfloat(_3111), asfloat(_2599)));
                                            _17956 = asuint(mad(_3134, asfloat(_3110), asfloat(_2601)));
                                            _17957 = asuint(mad(_3134, asfloat(_3109), asfloat(_2603)));
                                            _17958 = asuint(mad(_3134, asfloat(_3108), asfloat(_2605)));
                                            _17959 = asuint(mad(_3128, _3129, asfloat(_2607)));
                                        }
                                        _2600 = _17955;
                                        _2602 = _17956;
                                        _2604 = _17957;
                                        _2606 = _17958;
                                        _2608 = _17959;
                                    }
                                    else
                                    {
                                        _2600 = _2599;
                                        _2602 = _2601;
                                        _2604 = _2603;
                                        _2606 = _2605;
                                        _2608 = _2607;
                                    }
                                    uint _2598 = _2597 + 1u;
                                    if (_2598 == 8u)
                                    {
                                        break;
                                    }
                                    else
                                    {
                                        _2597 = _2598;
                                        _2599 = _2600;
                                        _2601 = _2602;
                                        _2603 = _2604;
                                        _2605 = _2606;
                                        _2607 = _2608;
                                        continue;
                                    }
                                }
                                _3155 = _2600;
                                _3156 = _2602;
                                _3157 = _2604;
                                _3158 = _2606;
                                _3159 = _2608;
                            }
                            else
                            {
                                _3155 = 0u;
                                _3156 = 0u;
                                _3157 = 0u;
                                _3158 = 0u;
                                _3159 = 0u;
                            }
                            float _3160 = asfloat(_3159);
                            bool _3161 = 0.0f < _3160;
                            precise float _3162 = 1.0f / _3160;
                            float _3163 = _3161 ? _3162 : _474;
                            float _3164 = asfloat(_3158);
                            precise float _3165 = _3163 * _3164;
                            bool _3166 = _3163 == 0.0f;
                            float _3172 = asfloat(_3157);
                            precise float _3173 = _3163 * _3172;
                            float _3179 = asfloat(_3156);
                            precise float _3180 = _3163 * _3179;
                            float _3186 = asfloat(_3155);
                            precise float _3187 = _3163 * _3186;
                            _17950 = asuint(_3161 ? ((_3166 || (_3186 == 0.0f)) ? 0.0f : _3187) : _3186);
                            _17951 = asuint(_3161 ? ((_3166 || (_3179 == 0.0f)) ? 0.0f : _3180) : _3179);
                            _17952 = asuint(_3161 ? ((_3166 || (_3172 == 0.0f)) ? 0.0f : _3173) : _3172);
                            _17953 = asuint(_3161 ? ((_3166 || (_3164 == 0.0f)) ? 0.0f : _3165) : _3164);
                            _17954 = _2567;
                            _18005 = true;
                        }
                        else
                        {
                            _17950 = _114;
                            _17951 = _114;
                            _17952 = _114;
                            _17953 = _114;
                            _17954 = _114;
                            _18005 = false;
                        }
                        _3193 = _17950;
                        _3194 = _17951;
                        _3195 = _17952;
                        _3196 = _17953;
                        _3197 = _17954;
                        _17986 = _17985;
                        _17744 = _18005;
                    }
                    else
                    {
                        _3193 = asuint(_2475 ? ((_2480 || (_2500 == 0.0f)) ? 0.0f : _2501) : _2500);
                        _3194 = asuint(_2475 ? ((_2480 || (_2493 == 0.0f)) ? 0.0f : _2494) : _2493);
                        _3195 = asuint(_2475 ? ((_2480 || (_2486 == 0.0f)) ? 0.0f : _2487) : _2486);
                        _3196 = asuint(_2475 ? ((_2480 || (_2478 == 0.0f)) ? 0.0f : _2479) : _2478);
                        _3197 = _1835;
                        _17986 = _17984;
                        _17744 = true;
                    }
                    bool _18002;
                    if (_17744)
                    {
                        uint _3208;
                        if (_943 < 0.0f)
                        {
                            _3208 = 1065353216u;
                        }
                        else
                        {
                            precise float _3200 = (-0.949999988079071044921875f) + asfloat(_3197);
                            precise float _3202 = 19.999996185302734375f * _3200;
                            _3208 = asuint(clamp((_3200 == 0.0f) ? 0.0f : _3202, 0.0f, 1.0f));
                        }
                        uint _3212 = (1u == (1u & (_367 >> 3u))) ? _3208 : 1065353216u;
                        float _3213 = asfloat(_3212);
                        uint _14780;
                        uint _14781;
                        uint _14782;
                        uint _14783;
                        uint _14784;
                        uint _14785;
                        bool _17748;
                        bool _18001;
                        if (0.0f < _3213)
                        {
                            uint _3223 = asuint(asfloat(table_lists.Load<uint>((min((((_83 + 512u) >> 5u) << 2u), 2147483584u) >> 2u) * 4)));
                            bool _3225 = (_3223 >> 31u) != 0u;
                            uint _3226 = min((_3225 ? 606783u : _3223), 999999u);
                            uint _3233 = min(((_3225 ? (_3223 << 4u) : 0u) + 192u), 2147483584u) >> 2u;
                            float3 _3243 = asfloat(uint3(heap_ByteAddressBuffer(_3226).Load<uint>((_3233) * 4), heap_ByteAddressBuffer(_3226).Load<uint>((_3233 + 1u) * 4), heap_ByteAddressBuffer(_3226).Load<uint>((_3233 + 2u) * 4)));
                            float _3244 = _3243.x;
                            float _3245 = _3243.y;
                            float _3246 = _3243.z;
                            uint _3255 = asuint(asfloat(table_lists.Load<uint>((min((((_160 + 3936u) >> 5u) << 2u), 2147483584u) >> 2u) * 4)));
                            bool _3257 = (_3255 >> 31u) != 0u;
                            uint _3258 = min((_3257 ? 606783u : _3255), 999999u);
                            uint _3260 = _3257 ? (_3255 << 4u) : 0u;
                            uint _3266 = min((_3260 + 2320u), 2147483584u) >> 2u;
                            float4 _3274 = asfloat(uint4(_114, _114, heap_ByteAddressBuffer(_3258).Load<uint>((_3266 + 2u) * 4), heap_ByteAddressBuffer(_3258).Load<uint>((_3266 + 3u) * 4)));
                            float _3275 = _3274.z;
                            float _3276 = _3274.w;
                            uint _3277 = 1820u + _968;
                            float _3285 = asfloat(heap_ByteAddressBuffer(_956).Load<uint>((min(((_3277 < _968) ? 1820u : _3277), 2147483584u) >> 2u) * 4));
                            uint _3289 = min((_3260 + 992u), 2147483584u) >> 2u;
                            float3 _3299 = asfloat(uint3(heap_ByteAddressBuffer(_3258).Load<uint>((_3289) * 4), heap_ByteAddressBuffer(_3258).Load<uint>((_3289 + 1u) * 4), heap_ByteAddressBuffer(_3258).Load<uint>((_3289 + 2u) * 4)));
                            float _3300 = _3299.x;
                            float _3302 = _3299.z;
                            precise float _3303 = _448 - _3246;
                            precise float _3305 = _464 - _3245;
                            precise float _3306 = _460 - _3244;
                            precise float _3307 = _3275 + _3303;
                            precise float _3308 = _3307 * _3307;
                            uint _3601;
                            uint _3602;
                            uint _3603;
                            if (_1739)
                            {
                                precise float _3309 = (-0.0f) - _563;
                                precise float _3310 = 1.0f / _3309;
                                float _3314 = ((asuint(_3303) & 2147483647u) == 0u) ? 0.0f : max(0.0f, _3303);
                                precise float _3315 = _3314 * _3310;
                                float _3319 = ((_3314 == 0.0f) || (_3310 == 0.0f)) ? 0.0f : _3315;
                                uint _3329 = asuint(asfloat(table_lists.Load<uint>((min((((_160 + 992u) >> 5u) << 2u), 2147483584u) >> 2u) * 4)));
                                bool _3331 = (_3329 >> 31u) != 0u;
                                uint _3332 = min((_3331 ? 606783u : _3329), 999999u);
                                uint _3344 = _3331 ? (_3329 << 4u) : asuint(asfloat(view_shifts.Load<uint>((min((min(_3329, 2097151u) << 2u), 2147483584u) >> 2u) * 4)));
                                uint _3345 = 1772u + _3344;
                                uint _3354 = 1776u + _3344;
                                uint _3363 = 1760u + _3344;
                                uint _3372 = 1764u + _3344;
                                uint _3383 = 600u + _968;
                                uint _3392 = 604u + _968;
                                uint _3409 = asuint(asfloat(table_lists.Load<uint>((min((((_160 + 736u) >> 5u) << 2u), 2147483584u) >> 2u) * 4)));
                                bool _3411 = (_3409 >> 31u) != 0u;
                                uint _3424 = _3411 ? (_3409 << 4u) : asuint(asfloat(view_shifts.Load<uint>((min((min(_3409, 2097151u) << 2u), 2147483584u) >> 2u) * 4)));
                                uint _3425 = 8u + _3424;
                                float _3432 = asfloat(heap_ByteAddressBuffer(min(_3411 ? 606783u : _3409, 999999u)).Load<uint>((min(((_3425 < _3424) ? 8u : _3425), 2147483584u) >> 2u) * 4));
                                float4 _3447 = heap_Texture2D_float4(min(asuint(asfloat(table_lists.Load<uint>((min((((_160 + 1760u) >> 5u) << 2u), 2147483584u) >> 2u) * 4))), 999999u)).SampleLevel(_54, float2(mad(asfloat(heap_ByteAddressBuffer(_3332).Load<uint>((min(((_3363 < _3344) ? 1760u : _3363), 2147483584u) >> 2u) * 4)), mad(_3319, _581, _3306), asfloat(heap_ByteAddressBuffer(_3332).Load<uint>((min(((_3345 < _3344) ? 1772u : _3345), 2147483584u) >> 2u) * 4))), mad(asfloat(heap_ByteAddressBuffer(_3332).Load<uint>((min(((_3372 < _3344) ? 1764u : _3372), 2147483584u) >> 2u) * 4)), mad(_3319, _595, _3305), asfloat(heap_ByteAddressBuffer(_3332).Load<uint>((min(((_3354 < _3344) ? 1776u : _3354), 2147483584u) >> 2u) * 4)))), 0.0f);
                                float _3449 = _3447.x;
                                float _3450 = _3447.y;
                                float _3451 = _3447.z;
                                precise float _3452 = _3305 - asfloat(heap_ByteAddressBuffer(_956).Load<uint>((min(((_3392 < _968) ? 604u : _3392), 2147483584u) >> 2u) * 4));
                                precise float _3453 = _3306 - asfloat(heap_ByteAddressBuffer(_956).Load<uint>((min(((_3383 < _968) ? 600u : _3383), 2147483584u) >> 2u) * 4));
                                precise float _3457 = sqrt(mad(_3453, _3453, mad(_3452, _3452, _3308))) - _3275;
                                precise float _3458 = _3457 - _3300;
                                precise float _3459 = _3458 * _3302;
                                precise float _3465 = _3432 * _3449;
                                bool _3466 = _3432 == 0.0f;
                                float _3469 = (_3466 || (_3449 == 0.0f)) ? 0.0f : _3465;
                                precise float _3471 = _3432 * _3450;
                                float _3474 = (_3466 || (_3450 == 0.0f)) ? 0.0f : _3471;
                                precise float _3476 = _3432 * _3451;
                                float _3479 = (_3466 || (_3451 == 0.0f)) ? 0.0f : _3476;
                                uint _17947;
                                uint _17948;
                                uint _17949;
                                if (0.0f < clamp(((_3458 == 0.0f) || (_3302 == 0.0f)) ? 0.0f : _3459, 0.0f, 1.0f))
                                {
                                    bool _3484 = (_1696 >= _1682) && (_1696 >= _1683);
                                    bool _3485 = _1683 >= _1682;
                                    precise float _3488 = (_3484 ? _563 : (_3485 ? _595 : _581)) * 2.0f;
                                    bool _3489 = _595 < 0.0f;
                                    precise float _3490 = (-0.0f) - _595;
                                    precise float _3495 = 1.0f / abs(_3488);
                                    bool _3496 = _563 < 0.0f;
                                    bool _3497 = _581 < 0.0f;
                                    precise float _3498 = (-0.0f) - _581;
                                    precise float _3511 = (_3484 ? (_3496 ? _3498 : _581) : (_3485 ? _581 : (_3497 ? _563 : _3309))) * _3495;
                                    precise float _3512 = _3511 + 1.5f;
                                    precise float _3514 = (_3484 ? _3490 : (_3485 ? (_3489 ? _3309 : _563) : _3490)) * _3495;
                                    precise float _3515 = _3514 + 1.5f;
                                    precise float _3529 = _3512 * 2.0f;
                                    precise float _3530 = _3529 - 3.0f;
                                    precise float _3531 = _3515 * 2.0f;
                                    precise float _3532 = _3531 - 3.0f;
                                    precise float _3533 = (-0.0f) - _3530;
                                    precise float _3534 = (-0.0f) - _3532;
                                    uint _3535 = uint(_3484 ? (_3496 ? 5.0f : 4.0f) : (_3485 ? (_3489 ? 3.0f : 2.0f) : float(_3497)));
                                    bool _3536 = _3535 == 1u;
                                    bool _3538 = _3535 == 2u;
                                    bool _3540 = _3535 == 3u;
                                    bool _3542 = _3535 == 4u;
                                    bool _3544 = _3535 == 5u;
                                    float _3545 = _3544 ? _3533 : (_3542 ? _3530 : (_3540 ? _3530 : (_3538 ? _3530 : (_3536 ? (-1.0f) : 1.0f))));
                                    float _3549 = _3544 ? _3534 : (_3542 ? _3534 : (_3540 ? (-1.0f) : (_3538 ? 1.0f : _3534)));
                                    float _3554 = _3544 ? (-1.0f) : (_3542 ? 1.0f : (_3540 ? _3534 : (_3538 ? _3532 : (_3536 ? _3530 : _3533))));
                                    float4 _3557 = heap_TextureCube_float4(min(asuint(asfloat(table_lists.Load<uint>((min((((_160 + 3136u) >> 5u) << 2u), 2147483584u) >> 2u) * 4))), 999999u)).SampleLevel(_54, float3(_3545, _3549, _3554), 0.0f);
                                    float _3559 = _3557.x;
                                    float _3560 = _3557.y;
                                    float _3561 = _3557.z;
                                    float4 _3575 = heap_TextureCube_float4(min(asuint(asfloat(table_lists.Load<uint>((min((((_160 + 3488u) >> 5u) << 2u), 2147483584u) >> 2u) * 4))), 999999u)).SampleLevel(_54, float3(_3545, _3549, _3554), 0.0f);
                                    precise float _3580 = _3432 * _3559;
                                    precise float _3584 = _3432 * _3560;
                                    precise float _3588 = _3432 * _3561;
                                    _17947 = asuint(mad(_3575.x, _3469, (_3466 || (_3559 == 0.0f)) ? 0.0f : _3580));
                                    _17948 = asuint(mad(_3575.y, _3474, (_3466 || (_3560 == 0.0f)) ? 0.0f : _3584));
                                    _17949 = asuint(mad(_3575.z, _3479, (_3466 || (_3561 == 0.0f)) ? 0.0f : _3588));
                                }
                                else
                                {
                                    _17947 = asuint(_3469);
                                    _17948 = asuint(_3474);
                                    _17949 = asuint(_3479);
                                }
                                _3601 = _17947;
                                _3602 = _17948;
                                _3603 = _17949;
                            }
                            else
                            {
                                _3601 = _918;
                                _3602 = _1087;
                                _3603 = asuint(_1089);
                            }
                            uint _4226;
                            uint _4227;
                            uint _4228;
                            if (_1739)
                            {
                                _4226 = _3601;
                                _4227 = _3602;
                                _4228 = _3603;
                            }
                            else
                            {
                                uint _3604 = 600u + _968;
                                uint _3612 = 604u + _968;
                                precise float _3620 = _3305 - asfloat(heap_ByteAddressBuffer(_956).Load<uint>((min(((_3612 < _968) ? 604u : _3612), 2147483584u) >> 2u) * 4));
                                precise float _3621 = _3306 - asfloat(heap_ByteAddressBuffer(_956).Load<uint>((min(((_3604 < _968) ? 600u : _3604), 2147483584u) >> 2u) * 4));
                                precise float _3624 = _460 * _460;
                                precise float _3628 = sqrt(mad(_3621, _3621, mad(_3620, _3620, _3308))) - _3275;
                                precise float _3629 = _3628 - _3300;
                                float _3630 = sqrt(mad(_448, _448, mad(_464, _464, _3624)));
                                precise float _3631 = _3629 * _3302;
                                bool _3637 = 0.0f >= clamp(((_3629 == 0.0f) || (_3302 == 0.0f)) ? 0.0f : _3631, 0.0f, 1.0f);
                                precise float _3638 = (-100.0f) + _3630;
                                float _3640 = _3637 ? _3638 : 0.0f;
                                precise float _3641 = 0.0199999995529651641845703125f * _3640;
                                float _3646 = _3637 ? clamp((_3640 == 0.0f) ? 0.0f : _3641, 0.0f, 1.0f) : 0.0f;
                                uint _3996;
                                uint _3997;
                                uint _3998;
                                if (0.0f < _3646)
                                {
                                    uint _3659 = asuint(asfloat(uint4(_114, _114, _114, heap_ByteAddressBuffer(_3258).Load<uint>(((min((_3260 + 2768u), 2147483584u) >> 2u) + 3u) * 4))).w);
                                    float _3666 = asfloat(heap_ByteAddressBuffer(_3258).Load<uint>((min((_3260 + 2784u), 2147483584u) >> 2u) * 4));
                                    float _3667 = float(_3659);
                                    precise float _3668 = 1.0f / _3667;
                                    precise float _3669 = _3668 * 0.5f;
                                    precise float _3670 = 1.0f + _3669;
                                    precise float _3671 = _3666 * _3670;
                                    float _3675 = ((_3666 == 0.0f) || (_3670 == 0.0f)) ? 0.0f : _3671;
                                    uint _3974;
                                    uint _3975;
                                    uint _3976;
                                    if ((abs(_464) > _3675) || (abs(_460) > _3675))
                                    {
                                        _3974 = 0u;
                                        _3975 = 0u;
                                        _3976 = 0u;
                                    }
                                    else
                                    {
                                        precise float _3682 = asfloat(_1707) + _563;
                                        precise float _3683 = _572 - _586;
                                        precise float _3684 = 0.5f * _534;
                                        float _3685 = _579 ? 0.0f : _3684;
                                        precise float _3687 = 1.0f / _3666;
                                        precise float _3689 = _3682 + asfloat(_1754);
                                        precise float _3690 = _586 + _572;
                                        precise float _3691 = 4294966784.0f * _3668;
                                        precise float _3695 = _3685 * _3690;
                                        bool _3696 = _3685 == 0.0f;
                                        uint _3703 = WaveReadLaneFirst(uint((_3668 == 0.0f) ? 0.0f : _3691));
                                        float _3704 = mad(_3667, mad(_3306, _3687, 1.0f), -0.5f);
                                        float _3705 = mad(_3667, mad(_3305, _3687, 1.0f), -0.5f);
                                        precise float _3706 = 1.0f / _3689;
                                        precise float _3707 = _3685 * _3683;
                                        uint _3712 = uint(int(_3704));
                                        uint _3720 = uint(int(_3705));
                                        float _3722 = frac(_3704);
                                        float _3724 = (_3722 >= 1.0f) ? 0.999999940395355224609375f : _3722;
                                        uint64_t _3726 = uint64_t(_3703 + uint((uint64_t(_3703) * uint64_t((-_3659) * _3703)) >> 32ull));
                                        uint _3730 = 1u + _3712;
                                        uint _3735 = 1u + _3720;
                                        float _3736 = frac(_3705);
                                        float _3738 = (_3736 >= 1.0f) ? 0.999999940395355224609375f : _3736;
                                        float _3739 = mad((_3696 || (_3690 == 0.0f)) ? 0.0f : _3695, _3706, 0.5f);
                                        float _3744 = mad((_3696 || (_3683 == 0.0f)) ? 0.0f : _3707, _3706, 0.5f);
                                        precise float _3750 = 1.0f - _3724;
                                        precise float _3751 = 1.0f - _3738;
                                        uint _3760 = asuint(asfloat(heap_ByteAddressBuffer(_3258).Load<uint>((min((_3260 + 2832u), 2147483584u) >> 2u) * 4)));
                                        precise float _3762 = _3750 * _3738;
                                        bool _3763 = _3750 == 0.0f;
                                        bool _3764 = _3738 == 0.0f;
                                        float _3766 = (_3763 || _3764) ? 0.0f : _3762;
                                        precise float _3767 = _3751 * _3750;
                                        bool _3768 = _3751 == 0.0f;
                                        float _3770 = (_3768 || _3763) ? 0.0f : _3767;
                                        uint _3771 = _3712 - (uint((uint64_t(_3712) * _3726) >> 32ull) * _3659);
                                        precise float _3773 = _3751 * _3724;
                                        bool _3774 = _3724 == 0.0f;
                                        float _3776 = (_3768 || _3774) ? 0.0f : _3773;
                                        uint _3777 = _3720 - (uint((uint64_t(_3720) * _3726) >> 32ull) * _3659);
                                        uint _3778 = _3730 - (uint((uint64_t(_3730) * _3726) >> 32ull) * _3659);
                                        uint _3782 = _3735 - (uint((uint64_t(_3735) * _3726) >> 32ull) * _3659);
                                        uint _3785 = (_3659 <= _3771) ? (_3771 - _3659) : _3771;
                                        uint _3788 = (_3659 <= _3777) ? (_3777 - _3659) : _3777;
                                        float _3789 = float(_3760);
                                        uint _3791 = (_3659 <= _3778) ? (_3778 - _3659) : _3778;
                                        precise float _3796 = (-0.5f) + _3789;
                                        precise float _3800 = _3789 * _3739;
                                        bool _3801 = _3789 == 0.0f;
                                        float _3804 = (_3801 || (_3739 == 0.0f)) ? 0.0f : _3800;
                                        precise float _3808 = _3789 * _3744;
                                        float _3811 = (_3801 || (_3744 == 0.0f)) ? 0.0f : _3808;
                                        uint _3813 = (_3659 <= _3782) ? (_3782 - _3659) : _3782;
                                        float _3816 = min(_3804, 0.5f);
                                        bool _3825 = (asuint(_3796) & 2147483647u) > 2139095040u;
                                        float _3827 = (((asuint(_3804) & 2147483647u) > 2139095040u) || _3825) ? min(_3816, _3796) : max(_3816, min(max(_3804, 0.5f), _3796));
                                        float _3828 = min(_3811, 0.5f);
                                        float _3836 = (((asuint(_3811) & 2147483647u) > 2139095040u) || _3825) ? min(_3828, _3796) : max(_3828, min(max(_3811, 0.5f), _3796));
                                        precise float _3840 = 1.0f / float(_3760 * _3659);
                                        float _3843 = mad(_3789, float(int((_3659 <= _3785) ? (_3785 - _3659) : _3785)), _3827);
                                        float _3844 = mad(_3789, float(int((_3659 <= _3788) ? (_3788 - _3659) : _3788)), _3836);
                                        precise float _3847 = _3843 * _3840;
                                        bool _3849 = _3840 == 0.0f;
                                        float _3851 = ((_3843 == 0.0f) || _3849) ? 0.0f : _3847;
                                        precise float _3852 = _3844 * _3840;
                                        float _3855 = ((_3844 == 0.0f) || _3849) ? 0.0f : _3852;
                                        float _3857 = mad(_3789, float(int((_3659 <= _3791) ? (_3791 - _3659) : _3791)), _3827);
                                        uint _3866 = asuint(asfloat(table_lists.Load<uint>((min((((_160 + 736u) >> 5u) << 2u), 2147483584u) >> 2u) * 4)));
                                        bool _3868 = (_3866 >> 31u) != 0u;
                                        uint _3881 = _3868 ? (_3866 << 4u) : asuint(asfloat(view_shifts.Load<uint>((min((min(_3866, 2097151u) << 2u), 2147483584u) >> 2u) * 4)));
                                        uint _3882 = 8u + _3881;
                                        float _3889 = asfloat(heap_ByteAddressBuffer(min(_3868 ? 606783u : _3866, 999999u)).Load<uint>((min(((_3882 < _3881) ? 8u : _3882), 2147483584u) >> 2u) * 4));
                                        precise float _3890 = _3738 * _3724;
                                        float _3892 = (_3764 || _3774) ? 0.0f : _3890;
                                        uint _3902 = asuint(asfloat(table_lists.Load<uint>((min((((_160 + 2880u) >> 5u) << 2u), 2147483584u) >> 2u) * 4)));
                                        float4 _3907 = heap_Texture2D_float4(_3902).SampleLevel(_54, float2(_3851, _3855), 0.0f);
                                        float _3909 = _3907.x;
                                        float _3910 = _3907.y;
                                        float _3911 = _3907.z;
                                        float _3912 = mad(_3789, float(int((_3659 <= _3813) ? (_3813 - _3659) : _3813)), _3836);
                                        precise float _3913 = _3857 * _3840;
                                        float _3916 = ((_3857 == 0.0f) || _3849) ? 0.0f : _3913;
                                        precise float _3917 = _3912 * _3840;
                                        float _3920 = ((_3912 == 0.0f) || _3849) ? 0.0f : _3917;
                                        float4 _3921 = heap_Texture2D_float4(_3902).SampleLevel(_54, float2(_3916, _3855), 0.0f);
                                        float4 _3926 = heap_Texture2D_float4(_3902).SampleLevel(_54, float2(_3851, _3920), 0.0f);
                                        float4 _3931 = heap_Texture2D_float4(_3902).SampleLevel(_54, float2(_3916, _3920), 0.0f);
                                        precise float _3936 = _3909 * _3770;
                                        bool _3938 = _3770 == 0.0f;
                                        precise float _3941 = _3910 * _3770;
                                        precise float _3945 = _3911 * _3770;
                                        float _3955 = mad(_3931.x, _3892, mad(_3926.x, _3766, mad(_3921.x, _3776, ((_3909 == 0.0f) || _3938) ? 0.0f : _3936)));
                                        float _3956 = mad(_3931.y, _3892, mad(_3926.y, _3766, mad(_3921.y, _3776, ((_3910 == 0.0f) || _3938) ? 0.0f : _3941)));
                                        float _3957 = mad(_3931.z, _3892, mad(_3926.z, _3766, mad(_3921.z, _3776, ((_3911 == 0.0f) || _3938) ? 0.0f : _3945)));
                                        precise float _3958 = _3889 * _3955;
                                        bool _3959 = _3889 == 0.0f;
                                        precise float _3964 = _3889 * _3956;
                                        precise float _3969 = _3889 * _3957;
                                        _3974 = asuint((_3959 || (_3956 == 0.0f)) ? 0.0f : _3964);
                                        _3975 = asuint((_3959 || (_3955 == 0.0f)) ? 0.0f : _3958);
                                        _3976 = asuint((_3959 || (_3957 == 0.0f)) ? 0.0f : _3969);
                                    }
                                    float _3977 = asfloat(_3975);
                                    precise float _3978 = _3977 * _3646;
                                    bool _3980 = _3646 == 0.0f;
                                    float _3984 = asfloat(_3974);
                                    precise float _3985 = _3984 * _3646;
                                    float _3990 = asfloat(_3976);
                                    precise float _3991 = _3990 * _3646;
                                    _3996 = asuint(((_3990 == 0.0f) || _3980) ? 0.0f : _3991);
                                    _3997 = asuint(((_3984 == 0.0f) || _3980) ? 0.0f : _3985);
                                    _3998 = asuint(((_3977 == 0.0f) || _3980) ? 0.0f : _3978);
                                }
                                else
                                {
                                    _3996 = 0u;
                                    _3997 = 0u;
                                    _3998 = 0u;
                                }
                                float _3999 = asfloat(_3998);
                                float _4001 = asfloat(_3997);
                                float _4003 = asfloat(_3996);
                                float _4008 = asfloat(((0.0f == _4003) && ((0.0f == _4001) && (0.0f == _3999))) ? 0u : asuint(_3646));
                                uint _4138;
                                uint _4139;
                                uint _4140;
                                if (1.0f > _4008)
                                {
                                    bool _4012 = (_1696 >= _1682) && (_1696 >= _1683);
                                    bool _4013 = _1683 >= _1682;
                                    precise float _4016 = (_4012 ? _563 : (_4013 ? _595 : _581)) * 2.0f;
                                    bool _4017 = _595 < 0.0f;
                                    precise float _4018 = (-0.0f) - _595;
                                    precise float _4019 = (-0.0f) - _563;
                                    bool _4023 = _563 < 0.0f;
                                    bool _4024 = _581 < 0.0f;
                                    precise float _4025 = (-0.0f) - _581;
                                    precise float _4036 = 1.0f / abs(_4016);
                                    precise float _4037 = 1.0f - _4008;
                                    precise float _4038 = (_4012 ? (_4023 ? _4025 : _581) : (_4013 ? _581 : (_4024 ? _563 : _4019))) * _4036;
                                    precise float _4039 = _4038 + 1.5f;
                                    precise float _4040 = (_4012 ? _4018 : (_4013 ? (_4017 ? _4019 : _563) : _4018)) * _4036;
                                    precise float _4041 = _4040 + 1.5f;
                                    uint _4050 = asuint(asfloat(table_lists.Load<uint>((min((((_160 + 736u) >> 5u) << 2u), 2147483584u) >> 2u) * 4)));
                                    bool _4052 = (_4050 >> 31u) != 0u;
                                    uint _4065 = _4052 ? (_4050 << 4u) : asuint(asfloat(view_shifts.Load<uint>((min((min(_4050, 2097151u) << 2u), 2147483584u) >> 2u) * 4)));
                                    uint _4066 = 8u + _4065;
                                    float _4073 = asfloat(heap_ByteAddressBuffer(min(_4052 ? 606783u : _4050, 999999u)).Load<uint>((min(((_4066 < _4065) ? 8u : _4066), 2147483584u) >> 2u) * 4));
                                    precise float _4087 = _4039 * 2.0f;
                                    precise float _4088 = _4087 - 3.0f;
                                    precise float _4089 = _4041 * 2.0f;
                                    precise float _4090 = _4089 - 3.0f;
                                    precise float _4091 = (-0.0f) - _4088;
                                    precise float _4092 = (-0.0f) - _4090;
                                    uint _4093 = uint(_4012 ? (_4023 ? 5.0f : 4.0f) : (_4013 ? (_4017 ? 3.0f : 2.0f) : float(_4024)));
                                    bool _4094 = _4093 == 1u;
                                    bool _4096 = _4093 == 2u;
                                    bool _4098 = _4093 == 3u;
                                    bool _4100 = _4093 == 4u;
                                    bool _4102 = _4093 == 5u;
                                    float4 _4114 = heap_TextureCube_float4(min(asuint(asfloat(table_lists.Load<uint>((min((((_160 + 3744u) >> 5u) << 2u), 2147483584u) >> 2u) * 4))), 999999u)).SampleLevel(_54, float3(_4102 ? _4091 : (_4100 ? _4088 : (_4098 ? _4088 : (_4096 ? _4088 : (_4094 ? (-1.0f) : 1.0f)))), _4102 ? _4092 : (_4100 ? _4092 : (_4098 ? (-1.0f) : (_4096 ? 1.0f : _4092))), _4102 ? (-1.0f) : (_4100 ? 1.0f : (_4098 ? _4092 : (_4096 ? _4090 : (_4094 ? _4088 : _4091))))), 0.0f);
                                    float _4116 = _4114.x;
                                    float _4117 = _4114.y;
                                    float _4118 = _4114.z;
                                    precise float _4119 = _4116 * _4037;
                                    bool _4121 = _4037 == 0.0f;
                                    precise float _4124 = _4117 * _4037;
                                    precise float _4128 = _4118 * _4037;
                                    _4138 = asuint(mad(_4073, ((_4118 == 0.0f) || _4121) ? 0.0f : _4128, _4003));
                                    _4139 = asuint(mad(_4073, ((_4117 == 0.0f) || _4121) ? 0.0f : _4124, _4001));
                                    _4140 = asuint(mad(_4073, ((_4116 == 0.0f) || _4121) ? 0.0f : _4119, _3999));
                                }
                                else
                                {
                                    _4138 = _3996;
                                    _4139 = _3997;
                                    _4140 = _3998;
                                }
                                precise float _4141 = 1.0f - _3285;
                                uint _4142 = 1824u + _968;
                                uint _4150 = 1832u + _968;
                                float _4158 = asfloat(heap_ByteAddressBuffer(_956).Load<uint>((min(((_4150 < _968) ? 1832u : _4150), 2147483584u) >> 2u) * 4));
                                precise float _4159 = 1.0f / asfloat(heap_ByteAddressBuffer(_956).Load<uint>((min(((_4142 < _968) ? 1824u : _4142), 2147483584u) >> 2u) * 4));
                                uint _4161 = WaveReadLaneFirst(asuint(_4159));
                                uint _4164 = (_4161 >> 23u) & 255u;
                                bool _4168 = _4164 == 255u;
                                bool _4169 = (_4161 & 8388607u) == 0u;
                                uint _4174 = _4168 ? 9u : ((_4164 == 0u) ? (_4169 ? 6u : 7u) : 8u);
                                float _4186 = asfloat((((516u >> (((!_4169) && _4168) ? uint((_4161 & 4194304u) != 0u) : (((_4161 >> 31u) != 0u) ? (11u - _4174) : _4174))) & 1u) != 0u) ? (_4161 & 2147483647u) : _4161);
                                precise float _4187 = _4186 * _3630;
                                float _4193 = mad(clamp(((_4186 == 0.0f) || (_3630 == 0.0f)) ? 0.0f : _4187, 0.0f, 1.0f), _4141, _3285);
                                float _4194 = asfloat(_4138);
                                precise float _4195 = _4193 * _4194;
                                bool _4196 = _4193 == 0.0f;
                                float _4199 = (_4196 || (_4194 == 0.0f)) ? 0.0f : _4195;
                                float _4200 = asfloat(_4140);
                                precise float _4201 = _4193 * _4200;
                                float _4204 = (_4196 || (_4200 == 0.0f)) ? 0.0f : _4201;
                                float _4205 = asfloat(_4139);
                                precise float _4206 = _4193 * _4205;
                                float _4209 = (_4196 || (_4205 == 0.0f)) ? 0.0f : _4206;
                                precise float _4210 = _4158 * _4199;
                                bool _4211 = _4158 == 0.0f;
                                precise float _4216 = _4158 * _4204;
                                precise float _4221 = _4158 * _4209;
                                _4226 = asuint((_4211 || (_4204 == 0.0f)) ? 0.0f : _4216);
                                _4227 = asuint((_4211 || (_4209 == 0.0f)) ? 0.0f : _4221);
                                _4228 = asuint((_4211 || (_4199 == 0.0f)) ? 0.0f : _4210);
                            }
                            precise float _4229 = _464 * _464;
                            precise float _4230 = 1.0f / _563;
                            precise float _4232 = _3276 + _3276;
                            uint _4233 = asuint(_4232);
                            bool _4234 = 0.0f < _563;
                            uint _4243 = min((_3260 + 1856u), 2147483584u) >> 2u;
                            float4 _4256 = asfloat(uint4(heap_ByteAddressBuffer(_3258).Load<uint>((_4243) * 4), heap_ByteAddressBuffer(_3258).Load<uint>((_4243 + 1u) * 4), heap_ByteAddressBuffer(_3258).Load<uint>((_4243 + 2u) * 4), heap_ByteAddressBuffer(_3258).Load<uint>((_4243 + 3u) * 4)));
                            float _4257 = _4256.x;
                            float _4259 = _4256.y;
                            float _4261 = _4256.z;
                            float _4263 = _4256.w;
                            uint _4267 = min((_3260 + 2928u), 2147483584u) >> 2u;
                            float4 _4280 = asfloat(uint4(heap_ByteAddressBuffer(_3258).Load<uint>((_4267) * 4), heap_ByteAddressBuffer(_3258).Load<uint>((_4267 + 1u) * 4), heap_ByteAddressBuffer(_3258).Load<uint>((_4267 + 2u) * 4), heap_ByteAddressBuffer(_3258).Load<uint>((_4267 + 3u) * 4)));
                            float _4281 = _4280.x;
                            precise float _4285 = _3246 + _4263;
                            precise float _4286 = _4285 - _448;
                            float _4287 = asfloat((_4234 || _1739) ? asuint(_4230) : 0u);
                            precise float _4288 = _4286 * _4287;
                            float _4292 = ((_4286 == 0.0f) || (_4287 == 0.0f)) ? 0.0f : _4288;
                            uint _4293 = asuint(_4292);
                            precise float _4294 = _4281 * _4232;
                            bool _4296 = _4232 == 0.0f;
                            float _4300 = clamp(mad(sqrt(mad(_448, _448, mad(_460, _460, _4229))), _4280.z, _4280.w), 0.0f, 1.0f);
                            precise float _4301 = _4280.y + (((_4281 == 0.0f) || _4296) ? 0.0f : _4294);
                            float _4307 = clamp(((asuint(_4301) & 2147483647u) == 0u) ? _4301 : max(_4301, _4301), 0.0f, 1.0f);
                            precise float _4308 = _4307 * _4300;
                            float _4312 = ((_4307 == 0.0f) || (_4300 == 0.0f)) ? 0.0f : _4308;
                            float _4321 = (((953267991u | _4293) & 2147483647u) == 0u) ? asfloat(953267991u & _4293) : max(9.9999997473787516355514526367188e-05f, _4292);
                            uint _4322 = asuint(_4321);
                            uint _9109;
                            uint _9110;
                            uint _9111;
                            uint _9112;
                            uint _9113;
                            uint _9114;
                            bool _17750;
                            bool _17994;
                            if ((0.0f < _4312) || (0.0f > _4312))
                            {
                                bool _4326 = 0u == _512;
                                uint _17870;
                                uint _17873;
                                uint _17876;
                                uint _17879;
                                uint _17882;
                                uint _17885;
                                bool _17993;
                                bool _18010;
                                if (_4326 ? _568 : (_1739 && _568))
                                {
                                    _17870 = 1065353216u;
                                    _17873 = 0u;
                                    _17876 = 1065353216u;
                                    _17879 = 1065353216u;
                                    _17882 = 0u;
                                    _17885 = 0u;
                                    _17993 = _17986;
                                    _18010 = true;
                                }
                                else
                                {
                                    bool _4330 = _4326 ? false : (_1739 ? false : _568);
                                    bool _4338 = !_568;
                                    uint _4340 = _4338 ? (_1739 ? _4322 : _4233) : (_4330 ? _4233 : 1065353216u);
                                    precise float _4341 = _595 * _595;
                                    precise float _4342 = _3300 + _3275;
                                    precise float _4344 = _4342 * _4342;
                                    float _4345 = mad(_563, _563, mad(_581, _581, _4341));
                                    precise float _4346 = 4.0f * _4345;
                                    float _4348 = (_4345 == 0.0f) ? 0.0f : _4346;
                                    uint _4350 = 600u + _968;
                                    float _4357 = asfloat(heap_ByteAddressBuffer(_956).Load<uint>((min(((_4350 < _968) ? 600u : _4350), 2147483584u) >> 2u) * 4));
                                    uint _4358 = 604u + _968;
                                    float _4365 = asfloat(heap_ByteAddressBuffer(_956).Load<uint>((min(((_4358 < _968) ? 604u : _4358), 2147483584u) >> 2u) * 4));
                                    precise float _4366 = _3305 - _4365;
                                    precise float _4367 = _3306 - _4357;
                                    precise float _4369 = _4366 * _595;
                                    float _4373 = mad(_4367, _4367, mad(_4366, _4366, _3308));
                                    precise float _4375 = _4373 - _4344;
                                    precise float _4378 = mad(_3307, _563, mad(_4367, _581, ((_4366 == 0.0f) || _1513) ? 0.0f : _4369)) * 2.0f;
                                    precise float _4379 = _4348 * _4375;
                                    bool _4380 = _4348 == 0.0f;
                                    precise float _4384 = (-0.0f) - ((_4380 || (_4375 == 0.0f)) ? 0.0f : _4379);
                                    float _4385 = mad(_4378, _4378, _4384);
                                    precise float _4386 = sqrt(_4373) - _3275;
                                    precise float _4388 = _4386 - _3300;
                                    precise float _4389 = _4388 * _3302;
                                    bool _4391 = _3302 == 0.0f;
                                    bool _4396 = _4326 ? _4338 : (_1739 ? _4338 : true);
                                    bool _4397 = (0.0f == _4345) ? false : _4396;
                                    bool _4398 = (0.0f > _4385) ? false : _4397;
                                    float _4400 = _4398 ? sqrt(_4385) : (-1.0f);
                                    precise float _4401 = _4345 + _4345;
                                    precise float _4403 = 1.0f / (_4398 ? _4401 : (-1.0f));
                                    float _4404 = _4398 ? _4403 : _4385;
                                    precise float _4405 = (-0.0f) - _4378;
                                    precise float _4406 = _4405 - _4400;
                                    float _4407 = _4398 ? _4406 : _4292;
                                    precise float _4408 = _4400 - _4378;
                                    float _4409 = _4398 ? _4408 : (-1.0f);
                                    precise float _4410 = _4407 * _4404;
                                    bool _4412 = _4404 == 0.0f;
                                    float _4415 = _4398 ? (((_4407 == 0.0f) || _4412) ? 0.0f : _4410) : (-1.0f);
                                    uint _4416 = asuint(_4415);
                                    precise float _4417 = _4409 * _4404;
                                    float _4421 = _4398 ? (((_4409 == 0.0f) || _4412) ? 0.0f : _4417) : (-1.0f);
                                    uint _4422 = asuint(_4421);
                                    bool _4423 = 0.0f < clamp(((_4388 == 0.0f) || _4391) ? 0.0f : _4389, 0.0f, 1.0f);
                                    bool _4424 = _4423 && _4396;
                                    uint _4426 = _4416 | _4422;
                                    float _4431 = _4424 ? (((_4426 & 2147483647u) == 0u) ? asfloat(_4426) : min(_4415, _4421)) : _4378;
                                    uint _4433 = _4424 ? 0u : _4422;
                                    bool _4435 = _568 ? false : true;
                                    bool _4437 = _4326 ? _4435 : (_1739 ? _4435 : true);
                                    bool _4438 = _4423 && _4437;
                                    uint _4441 = _4424 ? (((0.0f > _4431) && _4438) ? _4233 : asuint(_4431)) : _4233;
                                    float _4443 = asfloat(_4433);
                                    float _4454 = asfloat(_4340);
                                    uint _4456 = _4441 | _4340;
                                    uint _4462 = _4438 ? _4340 : asuint((_4423 ? false : _4396) ? ((((_4416 | _4433) & 2147483647u) == 0u) ? asfloat(_4416 & _4433) : max(_4415, _4443)) : _4443);
                                    uint _4466 = _4462 | _4340;
                                    float _4470 = ((_4466 & 2147483647u) == 0u) ? asfloat(_4466) : min(asfloat(_4462), _4454);
                                    uint _4471 = asuint(_4470);
                                    float _4472 = asfloat(_4438 ? asuint(((_4456 & 2147483647u) == 0u) ? asfloat(_4456) : min(asfloat(_4441), _4454)) : 0u);
                                    bool _4473 = _4472 < _4470;
                                    uint _17869;
                                    uint _17872;
                                    uint _17875;
                                    uint _17878;
                                    uint _17881;
                                    uint _17884;
                                    bool _17992;
                                    bool _18009;
                                    if (_4473 ? false : true)
                                    {
                                        _17869 = 1065353216u;
                                        _17872 = 0u;
                                        _17875 = 1065353216u;
                                        _17878 = 1065353216u;
                                        _17881 = 0u;
                                        _17884 = 0u;
                                        _17992 = _17986;
                                        _18009 = true;
                                    }
                                    else
                                    {
                                        precise float _4475 = (_4330 ? mad(_4321, _595, _464) : _464) - _3245;
                                        precise float _4476 = (_4330 ? mad(_4321, _581, _460) : _460) - _3244;
                                        precise float _4477 = (_4330 ? mad(_4321, _563, _448) : _448) - _3246;
                                        precise float _4478 = _3299.y + _3275;
                                        precise float _4479 = _4475 - _4365;
                                        precise float _4480 = _4476 - _4357;
                                        precise float _4481 = _3275 + _4477;
                                        precise float _4482 = _4478 * _4478;
                                        precise float _4483 = _4479 * _4479;
                                        precise float _4484 = _4479 * _595;
                                        precise float _4492 = mad(_4481, _563, mad(_4480, _581, ((_4479 == 0.0f) || _1513) ? 0.0f : _4484)) * 2.0f;
                                        precise float _4493 = mad(_4481, _4481, mad(_4480, _4480, _4483)) - _4482;
                                        precise float _4494 = _4348 * _4493;
                                        precise float _4498 = (-0.0f) - ((_4380 || (_4493 == 0.0f)) ? 0.0f : _4494);
                                        float _4499 = mad(_4492, _4492, _4498);
                                        bool _4501 = (0.0f > _4499) ? false : _4397;
                                        float _4503 = _4501 ? sqrt(_4499) : (-1.0f);
                                        precise float _4505 = 1.0f / (_4501 ? _4401 : (-1.0f));
                                        float _4506 = _4501 ? _4505 : _4499;
                                        precise float _4507 = (-0.0f) - _4492;
                                        precise float _4508 = _4507 - _4503;
                                        float _4509 = _4501 ? _4508 : (-1.0f);
                                        precise float _4510 = _4503 - _4492;
                                        float _4511 = _4501 ? _4510 : (-1.0f);
                                        precise float _4512 = _4509 * _4506;
                                        bool _4514 = _4506 == 0.0f;
                                        float _4517 = _4501 ? (((_4509 == 0.0f) || _4514) ? 0.0f : _4512) : (-1.0f);
                                        uint _4518 = asuint(_4517);
                                        precise float _4519 = _4511 * _4506;
                                        float _4523 = _4501 ? (((_4511 == 0.0f) || _4514) ? 0.0f : _4519) : (-1.0f);
                                        uint _4524 = asuint(_4523);
                                        uint _4534 = asuint(asfloat(table_lists.Load<uint>((min((((_160 + 3808u) >> 5u) << 2u), 2147483584u) >> 2u) * 4)));
                                        bool _4536 = (_4534 >> 31u) != 0u;
                                        uint _4537 = min((_4536 ? 606783u : _4534), 999999u);
                                        uint _4539 = _4536 ? (_4534 << 4u) : 0u;
                                        uint _4544 = min((_4539 + 32u), 2147483584u) >> 2u;
                                        float4 _4557 = asfloat(uint4(heap_ByteAddressBuffer(_4537).Load<uint>((_4544) * 4), heap_ByteAddressBuffer(_4537).Load<uint>((_4544 + 1u) * 4), heap_ByteAddressBuffer(_4537).Load<uint>((_4544 + 2u) * 4), heap_ByteAddressBuffer(_4537).Load<uint>((_4544 + 3u) * 4)));
                                        float _4558 = _4557.x;
                                        precise float _4562 = (-0.0f) - _4557.z;
                                        float _4563 = mad(0.001000000047497451305389404296875f, _4475, _4562);
                                        precise float _4564 = (-0.0f) - _4557.w;
                                        precise float _4566 = (-0.0f) - _4557.y;
                                        float _4567 = mad(0.001000000047497451305389404296875f, _4476, _4566);
                                        precise float _4568 = _4563 * _595;
                                        precise float _4572 = _4563 * _4563;
                                        precise float _4573 = _4558 + mad(0.001000000047497451305389404296875f, _4477, _4564);
                                        precise float _4576 = _4558 * _4558;
                                        precise float _4578 = mad(_4573, _563, mad(_4567, _581, ((_4563 == 0.0f) || _1513) ? 0.0f : _4568)) * 2.0f;
                                        precise float _4580 = mad(_4573, _4573, mad(_4567, _4567, _4572)) - _4576;
                                        precise float _4581 = _4348 * _4580;
                                        precise float _4585 = (-0.0f) - ((_4380 || (_4580 == 0.0f)) ? 0.0f : _4581);
                                        float _4586 = mad(_4578, _4578, _4585);
                                        bool _4588 = (0.0f > _4586) ? false : _4397;
                                        float _4590 = _4588 ? sqrt(_4586) : (-1.0f);
                                        precise float _4592 = 1.0f / (_4588 ? _4401 : (-1.0f));
                                        float _4593 = _4588 ? _4592 : _4586;
                                        precise float _4594 = (-0.0f) - _4578;
                                        precise float _4595 = _4594 - _4590;
                                        float _4596 = _4588 ? _4595 : (-1.0f);
                                        precise float _4597 = _4590 - _4578;
                                        float _4598 = _4588 ? _4597 : (-1.0f);
                                        precise float _4599 = _4596 * _4593;
                                        bool _4601 = _4593 == 0.0f;
                                        float _4604 = _4588 ? (((_4596 == 0.0f) || _4601) ? 0.0f : _4599) : (-1.0f);
                                        uint _4605 = asuint(_4604);
                                        precise float _4606 = _4598 * _4593;
                                        float _4610 = _4588 ? (((_4598 == 0.0f) || _4601) ? 0.0f : _4606) : (-1.0f);
                                        precise float _4611 = 1000.0f * _4604;
                                        float _4614 = (_4604 == 0.0f) ? 0.0f : _4611;
                                        precise float _4616 = 1000.0f * _4610;
                                        float _4618 = (_4610 == 0.0f) ? 0.0f : _4616;
                                        uint _4619 = asuint(_4618);
                                        bool _4620 = 0.0f < _4614;
                                        bool _4621 = 0.0f < _4618;
                                        uint _4653;
                                        uint _4654;
                                        if (_4621 ? (_4620 ? false : true) : true)
                                        {
                                            _4653 = _4619;
                                            _4654 = _4605;
                                        }
                                        else
                                        {
                                            uint _4624 = 56u + _295;
                                            bool _4633 = asfloat(heap_ByteAddressBuffer(_283).Load<uint>((min(((_4624 < _295) ? 56u : _4624), 2147483584u) >> 2u) * 4)) < _4470;
                                            bool _4634 = _4633 && _4396;
                                            uint _4636 = _4471 | asuint(_4614);
                                            float _4640 = ((_4636 & 2147483647u) == 0u) ? asfloat(_4636) : min(_4470, _4614);
                                            uint _4643 = asuint(_4640) | _4619;
                                            _4653 = asuint(_4634 ? (((_4643 & 2147483647u) == 0u) ? asfloat(_4643) : min(_4640, _4618)) : _4618);
                                            _4654 = (_4633 ? false : _4396) ? 1u : (_4634 ? 0u : _4605);
                                        }
                                        bool _4658 = 0u != ((_4621 ? (_4620 ? false : _4396) : _4396) ? 1u : _4654);
                                        bool _4659 = _4658 && _4396;
                                        float _4668 = _4659 ? ((((_4518 | _4524) & 2147483647u) == 0u) ? asfloat(_4518 & _4524) : max(_4517, _4523)) : asfloat(_4653);
                                        uint _4669 = asuint(_4668);
                                        uint _4673 = _4471 | _4669;
                                        bool _4680 = _4473 && _4437;
                                        bool _4681 = _4658 && _4680;
                                        uint _4685 = _4659 ? (((0.0f < _4517) ? _4681 : ((0.0f < _4523) && _4681)) ? asuint(_4659 ? (((_4673 & 2147483647u) == 0u) ? asfloat(_4673) : min(_4470, _4668)) : _4523) : 0u) : _4669;
                                        float _4686 = rsqrt(_4345);
                                        uint _4689 = min((_4539 + 224u), 2147483584u) >> 2u;
                                        float3 _4699 = asfloat(uint3(heap_ByteAddressBuffer(_4537).Load<uint>((_4689) * 4), heap_ByteAddressBuffer(_4537).Load<uint>((_4689 + 1u) * 4), heap_ByteAddressBuffer(_4537).Load<uint>((_4689 + 2u) * 4)));
                                        float _4700 = _4699.x;
                                        float _4701 = _4699.y;
                                        float _4702 = _4699.z;
                                        uint _4706 = min((_4539 + 176u), 2147483584u) >> 2u;
                                        float4 _4717 = asfloat(uint4(_114, heap_ByteAddressBuffer(_4537).Load<uint>((_4706 + 1u) * 4), heap_ByteAddressBuffer(_4537).Load<uint>((_4706 + 2u) * 4), heap_ByteAddressBuffer(_4537).Load<uint>((_4706 + 3u) * 4)));
                                        float _4719 = _4717.z;
                                        float _4720 = _4717.w;
                                        uint _4723 = min((_4539 + 192u), 2147483584u) >> 2u;
                                        float2 _4730 = asfloat(uint2(heap_ByteAddressBuffer(_4537).Load<uint>((_4723) * 4), heap_ByteAddressBuffer(_4537).Load<uint>((_4723 + 1u) * 4)));
                                        float _4731 = _4730.x;
                                        precise float _4732 = _4686 * _595;
                                        bool _4733 = _4686 == 0.0f;
                                        float _4735 = (_4733 || _1513) ? 0.0f : _4732;
                                        precise float _4736 = _4686 * _581;
                                        precise float _4739 = _4686 * _563;
                                        float3 _4750 = asfloat(uint3(_114, _114, heap_ByteAddressBuffer(_3258).Load<uint>(((min((_3260 + 2048u), 2147483584u) >> 2u) + 2u) * 4)));
                                        float _4751 = _4750.z;
                                        uint _4756 = min((_3260 + 1168u), 2147483584u) >> 2u;
                                        float3 _4766 = asfloat(uint3(heap_ByteAddressBuffer(_3258).Load<uint>((_4756) * 4), heap_ByteAddressBuffer(_3258).Load<uint>((_4756 + 1u) * 4), heap_ByteAddressBuffer(_3258).Load<uint>((_4756 + 2u) * 4)));
                                        float _4768 = _4766.y;
                                        uint _4772 = asuint(_4751) | _4685;
                                        float _4776 = ((_4772 & 2147483647u) == 0u) ? asfloat(_4772) : min(_4751, asfloat(_4685));
                                        uint _4777 = asuint(_4776);
                                        precise float _4778 = _4768 * _4735;
                                        float _4784 = mad(_4766.z, (_4733 || _1517) ? 0.0f : _4739, mad(_4766.x, (_4733 || _1509) ? 0.0f : _4736, ((_4768 == 0.0f) || (_4735 == 0.0f)) ? 0.0f : _4778));
                                        float _4786 = min(_4784, -1.0f);
                                        float _4793 = ((asuint(_4784) & 2147483647u) > 2139095040u) ? min(_4786, 1.0f) : max(_4786, min(max(_4784, -1.0f), 1.0f));
                                        precise float _4794 = _4776 - _4472;
                                        uint _4795 = asuint(_4794);
                                        precise float _4796 = 0.004999999888241291046142578125f * _4794;
                                        bool _4798 = _4794 == 0.0f;
                                        float _4800 = round(_4798 ? 0.0f : _4796);
                                        uint _4801 = asuint(_4800);
                                        precise float _4809 = 1.0f / ((((1065353216u | _4801) & 2147483647u) == 0u) ? asfloat(1065353216u & _4801) : max(1.0f, _4800));
                                        precise float _4810 = _4794 * _4809;
                                        float _4813 = (_4798 || (_4809 == 0.0f)) ? 0.0f : _4810;
                                        uint _4814 = asuint(_4813);
                                        float _4823 = (((1008981770u | _4795) & 2147483647u) == 0u) ? asfloat(1008981770u & _4795) : max(0.00999999977648258209228515625f, _4794);
                                        float _4833 = (((897988541u | _4814) & 2147483647u) == 0u) ? asfloat(897988541u & _4814) : max(9.9999999747524270787835121154785e-07f, _4813);
                                        uint _4836 = asuint(_4833) | asuint(_4823);
                                        float _4840 = ((_4836 & 2147483647u) == 0u) ? asfloat(_4836) : min(_4833, _4823);
                                        float _4841 = mad(0.5f, _4840, _4472);
                                        uint _4844 = asuint(_4841) | _4777;
                                        float _4848 = ((_4844 & 2147483647u) == 0u) ? asfloat(_4844) : min(_4841, _4776);
                                        float _4849 = mad(_4848, _595, _4475);
                                        float _4850 = mad(_4848, _581, _4476);
                                        float _4851 = mad(_4848, _563, _4477);
                                        precise float _4852 = _4849 - _4365;
                                        precise float _4853 = _4850 - _4357;
                                        precise float _4854 = _3275 + _4851;
                                        precise float _4855 = _4852 * _4852;
                                        float _4858 = sqrt(mad(_4854, _4854, mad(_4853, _4853, _4855)));
                                        precise float _4859 = _4700 * _4472;
                                        bool _4860 = _4700 == 0.0f;
                                        float _4864 = clamp((_4860 || (_4472 == 0.0f)) ? 0.0f : _4859, 0.0f, 1.0f);
                                        precise float _4865 = _4719 - _4864;
                                        precise float _4866 = _4858 - _3275;
                                        precise float _4867 = _4720 * _4865;
                                        bool _4868 = _4720 == 0.0f;
                                        float _4871 = (_4868 || (_4865 == 0.0f)) ? 0.0f : _4867;
                                        bool _4872 = _4719 > _4864;
                                        bool _4873 = _4872 && _4396;
                                        precise float _4874 = _4871 + _4864;
                                        precise float _4876 = _4719 * _4864;
                                        bool _4877 = _4719 == 0.0f;
                                        float _4881 = _4873 ? ((_4877 || (_4864 == 0.0f)) ? 0.0f : _4876) : _4864;
                                        precise float _4882 = 1.0f / (_4873 ? _4874 : _4871);
                                        float _4883 = _4873 ? _4882 : _4871;
                                        precise float _4884 = _4881 * _4883;
                                        float _4889 = _4873 ? (((_4881 == 0.0f) || (_4883 == 0.0f)) ? 0.0f : _4884) : _4864;
                                        bool _4890 = _4872 ? false : _4396;
                                        precise float _4891 = 1.00000095367431640625f - _4889;
                                        precise float _4894 = 1.0f - _4719;
                                        float _4895 = _4890 ? _4894 : _4576;
                                        precise float _4896 = (-1.0f) + _4889;
                                        float _4897 = _4890 ? _4896 : _4889;
                                        precise float _4898 = (_4890 ? _4891 : _4348) - _4883;
                                        precise float _4900 = _4895 * _4897;
                                        precise float _4906 = 1.0f / (_4890 ? _4898 : _4883);
                                        float _4909 = _4890 ? mad(_4890 ? (((_4895 == 0.0f) || (_4897 == 0.0f)) ? 0.0f : _4900) : _4889, _4890 ? _4906 : _4883, 1.0f) : _4889;
                                        precise float _4911 = 0.00025000001187436282634735107421875f * _4866;
                                        precise float _4917 = log2(clamp((_4866 == 0.0f) ? 0.0f : _4911, 0.0f, 1.0f)) * 0.5f;
                                        precise float _4925 = _4717.y + (-1.0f);
                                        float _4926 = exp2(_4917);
                                        float _4927 = mad(_4925, clamp(((asuint(_4909) & 2147483647u) == 0u) ? _4909 : max(_4909, _4909), 0.0f, 1.0f), 1.0f);
                                        uint _4936 = asuint(asfloat(table_lists.Load<uint>((min((((_160 + 992u) >> 5u) << 2u), 2147483584u) >> 2u) * 4)));
                                        bool _4938 = (_4936 >> 31u) != 0u;
                                        uint _4939 = min((_4938 ? 606783u : _4936), 999999u);
                                        uint _4951 = _4938 ? (_4936 << 4u) : asuint(asfloat(view_shifts.Load<uint>((min((min(_4936, 2097151u) << 2u), 2147483584u) >> 2u) * 4)));
                                        uint _4952 = 1756u + _4951;
                                        float _4960 = asfloat(heap_ByteAddressBuffer(_4939).Load<uint>((min(((_4952 < _4951) ? 1756u : _4952), 2147483584u) >> 2u) * 4));
                                        uint _4970 = asuint(asfloat(table_lists.Load<uint>((min((((_160 + 2176u) >> 5u) << 2u), 2147483584u) >> 2u) * 4)));
                                        float4 _4976 = heap_Texture2D_float4(_4970).SampleLevel(_54, float2(_4926, 0.375f), 0.0f);
                                        float _4978 = _4976.x;
                                        float _4979 = _4976.y;
                                        float _4980 = _4976.z;
                                        float4 _4982 = heap_Texture2D_float4(_4970).SampleLevel(_54, float2(_4926, 0.125f), 0.0f);
                                        float _4984 = _4982.x;
                                        float _4985 = _4982.y;
                                        float _4986 = _4982.z;
                                        float4 _4988 = heap_Texture2D_float4(_4970).SampleLevel(_54, float2(_4926, 0.625f), 0.0f);
                                        float _4990 = _4988.x;
                                        float _4991 = _4988.y;
                                        float _4992 = _4988.z;
                                        uint _4997 = min((_3260 + 1152u), 2147483584u) >> 2u;
                                        float2 _5004 = asfloat(uint2(heap_ByteAddressBuffer(_3258).Load<uint>((_4997) * 4), heap_ByteAddressBuffer(_3258).Load<uint>((_4997 + 1u) * 4)));
                                        float _5005 = _5004.x;
                                        float _5006 = _5004.y;
                                        precise float _5007 = _4730.y - _4731;
                                        float _5008 = mad(_5007, clamp(mad(_4858, _4701, _4702), 0.0f, 1.0f), _4731);
                                        precise float _5009 = _5008 * _4927;
                                        float _5013 = ((_5008 == 0.0f) || (_4927 == 0.0f)) ? 0.0f : _5009;
                                        precise float _5014 = _4980 * _5013;
                                        bool _5016 = _5013 == 0.0f;
                                        float _5018 = ((_4980 == 0.0f) || _5016) ? 0.0f : _5014;
                                        uint _5019 = asuint(_5018);
                                        precise float _5020 = _4979 * _5013;
                                        float _5023 = ((_4979 == 0.0f) || _5016) ? 0.0f : _5020;
                                        uint _5024 = asuint(_5023);
                                        precise float _5025 = _4978 * _5013;
                                        float _5028 = ((_4978 == 0.0f) || _5016) ? 0.0f : _5025;
                                        uint _5029 = asuint(_5028);
                                        precise float _5030 = _4986 * _5013;
                                        float _5033 = ((_4986 == 0.0f) || _5016) ? 0.0f : _5030;
                                        precise float _5034 = _4991 * _5013;
                                        float _5037 = ((_4991 == 0.0f) || _5016) ? 0.0f : _5034;
                                        uint _5038 = asuint(_5037);
                                        float _5045 = (((_5029 | _5024) & 2147483647u) == 0u) ? asfloat(_5029 & _5024) : max(_5028, _5023);
                                        uint _5047 = asuint(_5045);
                                        float _5053 = (((_5047 | _5019) & 2147483647u) == 0u) ? asfloat(_5047 & _5019) : max(_5045, _5018);
                                        precise float _5054 = _4992 * _5013;
                                        float _5057 = ((_4992 == 0.0f) || _5016) ? 0.0f : _5054;
                                        uint _5058 = asuint(_5057);
                                        precise float _5059 = _4990 * _5013;
                                        float _5062 = ((_4990 == 0.0f) || _5016) ? 0.0f : _5059;
                                        uint _5063 = asuint(_5062);
                                        precise float _5064 = _4985 * _5013;
                                        float _5067 = ((_4985 == 0.0f) || _5016) ? 0.0f : _5064;
                                        precise float _5068 = _4984 * _5013;
                                        float _5071 = ((_4984 == 0.0f) || _5016) ? 0.0f : _5068;
                                        precise float _5072 = _5005 * _5053;
                                        bool _5073 = _5005 == 0.0f;
                                        bool _5077 = _4960 > _4851;
                                        uint _5236;
                                        uint _5237;
                                        uint _5238;
                                        uint _5239;
                                        uint _5240;
                                        uint _5241;
                                        uint _5242;
                                        uint _5243;
                                        if (_5077 ? false : true)
                                        {
                                            _5236 = _5063;
                                            _5237 = _5058;
                                            _5238 = _5038;
                                            _5239 = 0u;
                                            _5240 = 0u;
                                            _5241 = 1065353216u;
                                            _5242 = 0u;
                                            _5243 = 0u;
                                        }
                                        else
                                        {
                                            uint _5081 = min((_3260 + 528u), 2147483584u) >> 2u;
                                            float2 _5088 = asfloat(uint2(heap_ByteAddressBuffer(_3258).Load<uint>((_5081) * 4), heap_ByteAddressBuffer(_3258).Load<uint>((_5081 + 1u) * 4)));
                                            uint _5093 = min((_3260 + 544u), 2147483584u) >> 2u;
                                            float2 _5100 = asfloat(uint2(heap_ByteAddressBuffer(_3258).Load<uint>((_5093) * 4), heap_ByteAddressBuffer(_3258).Load<uint>((_5093 + 1u) * 4)));
                                            precise float _5103 = 1.0f - _5100.y;
                                            precise float _5105 = (-0.0f) - _5088.y;
                                            float4 _5137 = heap_Texture2D_float4(min(asuint(asfloat(table_lists.Load<uint>((min((((_160 + 1984u) >> 5u) << 2u), 2147483584u) >> 2u) * 4))), 999999u)).SampleLevel(_51, float2(mad(_5088.x, _4850, _5100.x), mad(_5105, _4849, _5103)), 0.0f);
                                            float _5141 = _5137.z;
                                            precise float _5142 = 1.0000000116860974230803549289703e-07f + asfloat(uint4(_114, _114, _114, heap_ByteAddressBuffer(_3258).Load<uint>(((min((_3260 + 2672u), 2147483584u) >> 2u) + 3u) * 4))).w;
                                            precise float _5144 = 1.0f / _5142;
                                            precise float _5145 = _5137.x - _4851;
                                            precise float _5146 = _5145 * _5144;
                                            float _5151 = clamp(((_5145 == 0.0f) || (_5144 == 0.0f)) ? 0.0f : _5146, 0.0f, 1.0f);
                                            precise float _5152 = _5137.y - asfloat(heap_ByteAddressBuffer(_3258).Load<uint>((min((_3260 + 2864u), 2147483584u) >> 2u) * 4));
                                            precise float _5153 = _5151 * _5141;
                                            float _5157 = ((_5151 == 0.0f) || (_5141 == 0.0f)) ? 0.0f : _5153;
                                            uint _5161 = ((_4851 < _5152) && (_5077 && _4680)) ? 0u : 1065353216u;
                                            uint _17939;
                                            uint _17940;
                                            uint _17941;
                                            uint _17942;
                                            uint _17943;
                                            uint _17944;
                                            uint _17945;
                                            uint _17946;
                                            if ((0.0f < _5157) ? false : true)
                                            {
                                                _17939 = _5063;
                                                _17940 = _5058;
                                                _17941 = _5038;
                                                _17942 = 0u;
                                                _17943 = 0u;
                                                _17944 = _5161;
                                                _17945 = 0u;
                                                _17946 = 0u;
                                            }
                                            else
                                            {
                                                uint _5167 = min((_3260 + 816u), 2147483584u) >> 2u;
                                                float3 _5177 = asfloat(uint3(heap_ByteAddressBuffer(_3258).Load<uint>((_5167) * 4), heap_ByteAddressBuffer(_3258).Load<uint>((_5167 + 1u) * 4), heap_ByteAddressBuffer(_3258).Load<uint>((_5167 + 2u) * 4)));
                                                float _5178 = _5177.x;
                                                float _5179 = _5177.y;
                                                float _5180 = _5177.z;
                                                uint _5184 = min((_3260 + 912u), 2147483584u) >> 2u;
                                                float3 _5194 = asfloat(uint3(heap_ByteAddressBuffer(_3258).Load<uint>((_5184) * 4), heap_ByteAddressBuffer(_3258).Load<uint>((_5184 + 1u) * 4), heap_ByteAddressBuffer(_3258).Load<uint>((_5184 + 2u) * 4)));
                                                precise float _5198 = _5178 * _5157;
                                                bool _5200 = _5157 == 0.0f;
                                                float _5202 = ((_5178 == 0.0f) || _5200) ? 0.0f : _5198;
                                                uint _5203 = asuint(_5202);
                                                precise float _5204 = _5179 * _5157;
                                                float _5207 = ((_5179 == 0.0f) || _5200) ? 0.0f : _5204;
                                                uint _5208 = asuint(_5207);
                                                precise float _5209 = _5180 * _5157;
                                                float _5212 = ((_5180 == 0.0f) || _5200) ? 0.0f : _5209;
                                                uint _5213 = asuint(_5212);
                                                float _5226 = (((_5203 | _5208) & 2147483647u) == 0u) ? asfloat(_5203 & _5208) : max(_5202, _5207);
                                                uint _5228 = asuint(_5226);
                                                _17939 = asuint(mad(_5194.x, _5157, _5062));
                                                _17940 = asuint(mad(_5194.z, _5157, _5057));
                                                _17941 = asuint(mad(_5194.y, _5157, _5037));
                                                _17942 = _5203;
                                                _17943 = _5208;
                                                _17944 = _5161;
                                                _17945 = _5213;
                                                _17946 = asuint((((_5228 | _5213) & 2147483647u) == 0u) ? asfloat(_5228 & _5213) : max(_5226, _5212));
                                            }
                                            _5236 = _17939;
                                            _5237 = _17940;
                                            _5238 = _17941;
                                            _5239 = _17942;
                                            _5240 = _17943;
                                            _5241 = _17944;
                                            _5242 = _17945;
                                            _5243 = _17946;
                                        }
                                        precise float _5244 = 1.0f / _3300;
                                        precise float _5245 = (-0.0f) - _4866;
                                        precise float _5246 = _5245 * _5244;
                                        bool _5248 = _5244 == 0.0f;
                                        precise float _5251 = (((_5245 == 0.0f) || _5248) ? 0.0f : _5246) + 1.0f;
                                        float _5252 = clamp(_5251, 0.0f, 1.0f);
                                        uint _5256 = min((_3260 + 800u), 2147483584u) >> 2u;
                                        float3 _5266 = asfloat(uint3(heap_ByteAddressBuffer(_3258).Load<uint>((_5256) * 4), heap_ByteAddressBuffer(_3258).Load<uint>((_5256 + 1u) * 4), heap_ByteAddressBuffer(_3258).Load<uint>((_5256 + 2u) * 4)));
                                        float _5267 = _5266.x;
                                        float _5268 = _5266.y;
                                        float _5269 = _5266.z;
                                        uint _5273 = min((_3260 + 2112u), 2147483584u) >> 2u;
                                        float4 _5281 = asfloat(uint4(_114, _114, heap_ByteAddressBuffer(_3258).Load<uint>((_5273 + 2u) * 4), heap_ByteAddressBuffer(_3258).Load<uint>((_5273 + 3u) * 4)));
                                        float _5282 = _5281.z;
                                        float _5283 = _5281.w;
                                        float _5290 = asfloat(heap_ByteAddressBuffer(_3258).Load<uint>((min((_3260 + 1008u), 2147483584u) >> 2u) * 4));
                                        uint _5293 = min((_3260 + 1056u), 2147483584u);
                                        uint _5294 = _5293 >> 2u;
                                        float3 _5304 = asfloat(uint3(heap_ByteAddressBuffer(_3258).Load<uint>((_5294) * 4), heap_ByteAddressBuffer(_3258).Load<uint>((_5294 + 1u) * 4), heap_ByteAddressBuffer(_3258).Load<uint>((_5294 + 2u) * 4)));
                                        float _5306 = _5304.y;
                                        float _5307 = _5304.z;
                                        uint _5310 = min((_3260 + 1072u), 2147483584u);
                                        uint _5311 = _5310 >> 2u;
                                        float3 _5321 = asfloat(uint3(heap_ByteAddressBuffer(_3258).Load<uint>((_5311) * 4), heap_ByteAddressBuffer(_3258).Load<uint>((_5311 + 1u) * 4), heap_ByteAddressBuffer(_3258).Load<uint>((_5311 + 2u) * 4)));
                                        float _5323 = _5321.y;
                                        uint _5327 = min((_3260 + 896u), 2147483584u) >> 2u;
                                        float3 _5337 = asfloat(uint3(heap_ByteAddressBuffer(_3258).Load<uint>((_5327) * 4), heap_ByteAddressBuffer(_3258).Load<uint>((_5327 + 1u) * 4), heap_ByteAddressBuffer(_3258).Load<uint>((_5327 + 2u) * 4)));
                                        float _5338 = _5337.x;
                                        float _5339 = _5337.y;
                                        float _5340 = _5337.z;
                                        uint _5354 = asuint(asfloat(table_lists.Load<uint>((min((((_160 + 2144u) >> 5u) << 2u), 2147483584u) >> 2u) * 4)));
                                        float4 _5359 = heap_Texture2D_float4(_5354).SampleLevel(_55, float2(mad(mad(_5282, _5252, _4850), _5290, 0.5f), mad(mad(_5283, _5252, _4849), _5290, 0.5f)), 0.0f);
                                        float _5361 = _5359.x;
                                        precise float _5362 = _4866 - _5304.x;
                                        precise float _5363 = _4866 - _5321.x;
                                        precise float _5364 = (-0.0f) - _5362;
                                        precise float _5365 = _5364 * _5306;
                                        precise float _5370 = (((_5364 == 0.0f) || (_5306 == 0.0f)) ? 0.0f : _5365) + 1.0f;
                                        float _5371 = clamp(_5370, 0.0f, 1.0f);
                                        precise float _5372 = (-0.0f) - _5363;
                                        precise float _5373 = _5372 * _5323;
                                        precise float _5378 = (((_5372 == 0.0f) || (_5323 == 0.0f)) ? 0.0f : _5373) + 1.0f;
                                        float _5379 = clamp(_5378, 0.0f, 1.0f);
                                        precise float _5380 = _5371 * _5371;
                                        precise float _5381 = _5380 * _5371;
                                        float _5385 = ((_5380 == 0.0f) || (_5371 == 0.0f)) ? 0.0f : _5381;
                                        precise float _5386 = _5379 * _5379;
                                        precise float _5387 = _5307 * _5385;
                                        precise float _5392 = _5386 * _5379;
                                        float _5397 = mad(_5321.z, ((_5386 == 0.0f) || (_5379 == 0.0f)) ? 0.0f : _5392, ((_5307 == 0.0f) || (_5385 == 0.0f)) ? 0.0f : _5387);
                                        precise float _5398 = _5267 * _5397;
                                        bool _5399 = _5267 == 0.0f;
                                        bool _5400 = _5397 == 0.0f;
                                        float _5402 = (_5399 || _5400) ? 0.0f : _5398;
                                        uint _5403 = asuint(_5402);
                                        precise float _5404 = _5268 * _5397;
                                        bool _5405 = _5268 == 0.0f;
                                        float _5407 = (_5405 || _5400) ? 0.0f : _5404;
                                        uint _5408 = asuint(_5407);
                                        precise float _5409 = _5269 * _5397;
                                        bool _5410 = _5269 == 0.0f;
                                        float _5412 = (_5410 || _5400) ? 0.0f : _5409;
                                        uint _5413 = asuint(_5412);
                                        float _5428 = (((_5403 | _5408) & 2147483647u) == 0u) ? asfloat(_5403 & _5408) : max(_5402, _5407);
                                        uint _5430 = asuint(_5428);
                                        precise float _5442 = ((((_5430 | _5413) & 2147483647u) == 0u) ? asfloat(_5430 & _5413) : max(_5428, _5412)) + asfloat(_5243);
                                        uint _5494;
                                        if (((0.0f < _5361) || (0.0f > _5361)) ? false : true)
                                        {
                                            _5494 = 0u;
                                        }
                                        else
                                        {
                                            precise float _5447 = _4866 - _3300;
                                            precise float _5448 = _5447 * _3302;
                                            float4 _5471 = asfloat(uint4(_114, _114, _114, heap_ByteAddressBuffer(_3258).Load<uint>(((min((_3260 + 2704u), 2147483584u) >> 2u) + 3u) * 4)));
                                            float _5472 = _5471.w;
                                            precise float _5473 = (-0.0500000007450580596923828125f) + asfloat(uint4(_114, _114, _114, heap_ByteAddressBuffer(_3258).Load<uint>(((min((_3260 + 2096u), 2147483584u) >> 2u) + 3u) * 4))).w;
                                            precise float _5475 = clamp(((_5447 == 0.0f) || _4391) ? 0.0f : _5448, 0.0f, 1.0f) - _5473;
                                            precise float _5476 = (-0.0f) - _5475;
                                            precise float _5477 = 20.0f * _5476;
                                            precise float _5481 = ((_5476 == 0.0f) ? 0.0f : _5477) + 1.0f;
                                            float _5482 = clamp(_5481, 0.0f, 1.0f);
                                            precise float _5483 = _5482 * _5361;
                                            float _5487 = ((_5482 == 0.0f) || (_5361 == 0.0f)) ? 0.0f : _5483;
                                            precise float _5488 = _5472 * _5487;
                                            _5494 = asuint(((_5472 == 0.0f) || (_5487 == 0.0f)) ? 0.0f : _5488);
                                        }
                                        precise float _5495 = _3244 + _4850;
                                        precise float _5496 = _3245 + _4849;
                                        precise float _5497 = _3246 + _4851;
                                        uint _5507 = asuint(asfloat(table_lists.Load<uint>((min((((_160 + 3872u) >> 5u) << 2u), 2147483584u) >> 2u) * 4)));
                                        bool _5509 = (_5507 >> 31u) != 0u;
                                        uint _5510 = min((_5509 ? 606783u : _5507), 999999u);
                                        uint _5512 = _5509 ? (_5507 << 4u) : 0u;
                                        uint _5518 = min((_5512 + 23072u), 2147483584u) >> 2u;
                                        float2 _5525 = asfloat(uint2(heap_ByteAddressBuffer(_5510).Load<uint>((_5518) * 4), heap_ByteAddressBuffer(_5510).Load<uint>((_5518 + 1u) * 4)));
                                        float _5526 = _5525.x;
                                        float _5527 = _5525.y;
                                        uint _5531 = min((_3260 + 832u), 2147483584u) >> 2u;
                                        float3 _5541 = asfloat(uint3(heap_ByteAddressBuffer(_3258).Load<uint>((_5531) * 4), heap_ByteAddressBuffer(_3258).Load<uint>((_5531 + 1u) * 4), heap_ByteAddressBuffer(_3258).Load<uint>((_5531 + 2u) * 4)));
                                        float _5542 = _5541.x;
                                        float _5543 = _5541.y;
                                        float _5544 = _5541.z;
                                        uint _5548 = min((_3260 + 928u), 2147483584u) >> 2u;
                                        float3 _5558 = asfloat(uint3(heap_ByteAddressBuffer(_3258).Load<uint>((_5548) * 4), heap_ByteAddressBuffer(_3258).Load<uint>((_5548 + 1u) * 4), heap_ByteAddressBuffer(_3258).Load<uint>((_5548 + 2u) * 4)));
                                        float _5559 = _5558.x;
                                        float _5560 = _5558.y;
                                        float _5561 = _5558.z;
                                        precise float _5562 = _5527 * 0.5f;
                                        precise float _5565 = 1.0f / ((_5527 == 0.0f) ? 0.0f : _5562);
                                        float _5566 = asfloat(_5494);
                                        precise float _5567 = _5542 * _5566;
                                        bool _5568 = _5542 == 0.0f;
                                        bool _5569 = _5566 == 0.0f;
                                        float _5571 = (_5568 || _5569) ? 0.0f : _5567;
                                        uint _5572 = asuint(_5571);
                                        precise float _5573 = _5543 * _5566;
                                        bool _5574 = _5543 == 0.0f;
                                        float _5576 = (_5574 || _5569) ? 0.0f : _5573;
                                        uint _5577 = asuint(_5576);
                                        precise float _5578 = _5544 * _5566;
                                        bool _5579 = _5544 == 0.0f;
                                        float _5581 = (_5579 || _5569) ? 0.0f : _5578;
                                        uint _5582 = asuint(_5581);
                                        uint _5584 = asuint(mad(_5542, _5566, mad(_5267, _5397, asfloat(_5239))));
                                        uint _5586 = asuint(mad(_5543, _5566, mad(_5268, _5397, asfloat(_5240))));
                                        uint _5588 = asuint(mad(_5544, _5566, mad(_5269, _5397, asfloat(_5242))));
                                        uint _5590 = asuint(mad(_5559, _5566, mad(_5338, _5397, asfloat(_5236))));
                                        float _5597 = (((_5572 | _5577) & 2147483647u) == 0u) ? asfloat(_5572 & _5577) : max(_5571, _5576);
                                        uint _5599 = asuint(_5597);
                                        uint _5607 = asuint(mad(_5560, _5566, mad(_5339, _5397, asfloat(_5238))));
                                        precise float _5608 = _5496 * _5565;
                                        bool _5610 = _5565 == 0.0f;
                                        precise float _5613 = _5495 * _5565;
                                        bool _5614 = _5495 == 0.0f;
                                        precise float _5617 = _5497 * _5565;
                                        precise float _5621 = _5442 + ((((_5599 | _5582) & 2147483647u) == 0u) ? asfloat(_5599 & _5582) : max(_5597, _5581));
                                        uint _5623 = asuint(mad(_5561, _5566, mad(_5340, _5397, asfloat(_5237))));
                                        float _5625 = clamp(mad(((_5496 == 0.0f) || _5610) ? 0.0f : _5608, 0.5f, 0.5f), 0.0f, 1.0f);
                                        float _5627 = clamp(mad((_5614 || _5610) ? 0.0f : _5613, 0.5f, 0.5f), 0.0f, 1.0f);
                                        float _5629 = clamp(mad(((_5497 == 0.0f) || _5610) ? 0.0f : _5617, 0.5f, 0.5f), 0.0f, 1.0f);
                                        precise float _5630 = _5621 + _5053;
                                        uint _5631 = asuint(_5630);
                                        uint _5633 = asuint(mad(_5006, _5621, (_5073 || (_5053 == 0.0f)) ? 0.0f : _5072));
                                        uint _6203;
                                        uint _6204;
                                        uint _6205;
                                        uint _6206;
                                        uint _6207;
                                        uint _6208;
                                        uint _6209;
                                        uint _6210;
                                        uint _6211;
                                        uint _6212;
                                        uint _6213;
                                        uint _6214;
                                        uint _6215;
                                        if ((0.0f < _5629) ? ((0.0f < _5627) ? ((0.0f < _5625) ? false : true) : true) : true)
                                        {
                                            _6203 = _5590;
                                            _6204 = _5623;
                                            _6205 = _5607;
                                            _6206 = _5019;
                                            _6207 = _5024;
                                            _6208 = _5029;
                                            _6209 = _5584;
                                            _6210 = _5586;
                                            _6211 = _5588;
                                            _6212 = _5633;
                                            _6213 = _5631;
                                            _6214 = 0u;
                                            _6215 = _5631;
                                        }
                                        else
                                        {
                                            uint _17926;
                                            uint _17927;
                                            uint _17928;
                                            uint _17929;
                                            uint _17930;
                                            uint _17931;
                                            uint _17932;
                                            uint _17933;
                                            uint _17934;
                                            uint _17935;
                                            uint _17936;
                                            uint _17937;
                                            uint _17938;
                                            if ((1.0f > _5629) ? ((1.0f > _5625) ? ((1.0f > _5627) ? false : true) : true) : true)
                                            {
                                                _17926 = _5590;
                                                _17927 = _5623;
                                                _17928 = _5607;
                                                _17929 = _5019;
                                                _17930 = _5024;
                                                _17931 = _5029;
                                                _17932 = _5584;
                                                _17933 = _5586;
                                                _17934 = _5588;
                                                _17935 = _5633;
                                                _17936 = _5631;
                                                _17937 = 0u;
                                                _17938 = _5631;
                                            }
                                            else
                                            {
                                                precise float _5646 = _5526 * _5627;
                                                bool _5647 = _5526 == 0.0f;
                                                precise float _5651 = _5526 * _5625;
                                                precise float _5655 = _5526 * _5629;
                                                precise float _5659 = _5526 + (-1.0f);
                                                uint _5660 = asuint(_5659);
                                                float _5664 = float(uint((_5647 || (_5627 == 0.0f)) ? 0.0f : _5646));
                                                float _5666 = float(uint((_5647 || (_5625 == 0.0f)) ? 0.0f : _5651));
                                                float _5668 = float(uint((_5647 || (_5629 == 0.0f)) ? 0.0f : _5655));
                                                uint _5671 = _5660 | asuint(_5664);
                                                uint _5677 = _5660 | asuint(_5666);
                                                uint _5683 = _5660 | asuint(_5668);
                                                precise float _5688 = (((_5683 & 2147483647u) == 0u) ? asfloat(_5683) : min(_5659, _5668)) * 2.0f;
                                                uint _5689 = uint(((_5671 & 2147483647u) == 0u) ? asfloat(_5671) : min(_5659, _5664));
                                                uint _5690 = uint(((_5677 & 2147483647u) == 0u) ? asfloat(_5677) : min(_5659, _5666));
                                                uint _5691 = uint(_5688);
                                                uint _5695;
                                                uint _5697;
                                                uint _5699;
                                                uint _5701;
                                                uint _5703;
                                                uint _5705;
                                                uint _5707;
                                                uint _5709;
                                                uint _5711;
                                                uint _5713;
                                                uint _5715;
                                                uint _5717;
                                                uint _5719;
                                                uint _5692 = 0u;
                                                uint _5694 = _5590;
                                                uint _5696 = _5623;
                                                uint _5698 = _5607;
                                                uint _5700 = _5019;
                                                uint _5702 = _5024;
                                                uint _5704 = _5029;
                                                uint _5706 = _5584;
                                                uint _5708 = _5586;
                                                uint _5710 = _5588;
                                                uint _5712 = _5633;
                                                uint _5714 = _5631;
                                                uint _5716 = 0u;
                                                uint _5718 = _5631;
                                                uint _5738;
                                                bool _5739;
                                                for (;;)
                                                {
                                                    _5738 = WaveActiveBitOr(asuint(heap_Texture3D_float4(min(asuint(asfloat(table_lists.Load<uint>((min((((_160 + 2688u) >> 5u) << 2u), 2147483584u) >> 2u) * 4))), 999999u)).Load(int4(uint3(_5689, _5690, _5692 + _5691), 0u)).x));
                                                    _5739 = _5738 == 0u;
                                                    if (_5739)
                                                    {
                                                        _5695 = _5694;
                                                        _5697 = _5696;
                                                        _5699 = _5698;
                                                        _5701 = _5700;
                                                        _5703 = _5702;
                                                        _5705 = _5704;
                                                        _5707 = _5706;
                                                        _5709 = _5708;
                                                        _5711 = _5710;
                                                        _5713 = _5712;
                                                        _5715 = _5714;
                                                        _5717 = _5716;
                                                        _5719 = _5718;
                                                    }
                                                    else
                                                    {
                                                        uint _5743;
                                                        uint _5745;
                                                        uint _5747;
                                                        uint _5749;
                                                        uint _5763;
                                                        uint _5765;
                                                        uint _5767;
                                                        uint _5769;
                                                        float _6065;
                                                        float _6072;
                                                        uint _5751;
                                                        uint _5753;
                                                        uint _5755;
                                                        uint _5757;
                                                        uint _5759;
                                                        uint _5761;
                                                        uint _6165;
                                                        uint _6166;
                                                        uint _6167;
                                                        uint _6168;
                                                        uint _6169;
                                                        uint _6170;
                                                        uint _5740 = 0u;
                                                        uint _5742 = _5738;
                                                        uint _5744 = _5694;
                                                        uint _5746 = _5696;
                                                        uint _5748 = _5698;
                                                        uint _5750 = _5700;
                                                        uint _5752 = _5702;
                                                        uint _5754 = _5704;
                                                        uint _5756 = _5706;
                                                        uint _5758 = _5708;
                                                        uint _5760 = _5710;
                                                        uint _5762 = _5712;
                                                        uint _5764 = _5714;
                                                        uint _5766 = _5716;
                                                        uint _5768 = _5718;
                                                        uint _5771;
                                                        uint _5775;
                                                        uint _5828;
                                                        float _5987;
                                                        float _5995;
                                                        uint _5998;
                                                        bool _5999;
                                                        float _6005;
                                                        uint _6006;
                                                        uint _6007;
                                                        uint _6008;
                                                        for (;;)
                                                        {
                                                            _5771 = WaveReadLaneFirst(_5742);
                                                            uint _5772 = firstbitlow(_5771);
                                                            uint _5773 = _5772 + (_5692 << 5u);
                                                            _5775 = _5773 * 9u;
                                                            float4 _5789 = heap_Buffer_float4(min(asuint(asfloat(table_lists.Load<uint>((min((((_160 + 576u) >> 5u) << 2u), 2147483584u) >> 2u) * 4))), 999999u)).Load(min(((_5773 << 1u) | 1u), 134217727u));
                                                            uint _5798 = (_5775 + 1443u) << 4u;
                                                            _5828 = min((_5512 + ((_5798 + 28u) & 4294967292u)), 2147483584u);
                                                            uint _5834 = (_5775 + 1448u) << 4u;
                                                            float _5841 = asfloat(heap_ByteAddressBuffer(_5510).Load<uint>((min((_5512 + (_5834 & 4294967292u)), 2147483584u) >> 2u) * 4));
                                                            float _5849 = asfloat(heap_ByteAddressBuffer(_5510).Load<uint>((min((_5512 + ((_5834 + 4u) & 4294967292u)), 2147483584u) >> 2u) * 4));
                                                            float _5857 = asfloat(heap_ByteAddressBuffer(_5510).Load<uint>((min((_5512 + ((_5834 + 8u) & 4294967292u)), 2147483584u) >> 2u) * 4));
                                                            float _5930 = asfloat(heap_ByteAddressBuffer(_5510).Load<uint>((min((_5512 + ((_5834 + 56u) & 4294967292u)), 2147483584u) >> 2u) * 4));
                                                            precise float _5941 = _5495 - asfloat(heap_ByteAddressBuffer(_5510).Load<uint>((min((_5512 + (_5798 & 4294967292u)), 2147483584u) >> 2u) * 4));
                                                            precise float _5942 = _5496 - asfloat(heap_ByteAddressBuffer(_5510).Load<uint>((min((_5512 + ((_5798 + 4u) & 4294967292u)), 2147483584u) >> 2u) * 4));
                                                            precise float _5943 = _5497 - asfloat(heap_ByteAddressBuffer(_5510).Load<uint>((min((_5512 + ((_5798 + 8u) & 4294967292u)), 2147483584u) >> 2u) * 4));
                                                            precise float _5947 = _5857 * _5941;
                                                            bool _5949 = _5941 == 0.0f;
                                                            precise float _5952 = _5849 * _5941;
                                                            precise float _5956 = _5841 * _5941;
                                                            float _5964 = asfloat(((_5930 < 0.0f) || (_5930 > 0.0f)) ? asuint(_5930) : 953267991u);
                                                            precise float _5965 = _5964 + _5964;
                                                            float _5966 = mad(asfloat(heap_ByteAddressBuffer(_5510).Load<uint>((min((_5512 + ((_5834 + 40u) & 4294967292u)), 2147483584u) >> 2u) * 4)), _5943, mad(asfloat(heap_ByteAddressBuffer(_5510).Load<uint>((min((_5512 + ((_5834 + 24u) & 4294967292u)), 2147483584u) >> 2u) * 4)), _5942, ((_5857 == 0.0f) || _5949) ? 0.0f : _5947));
                                                            float _5967 = mad(asfloat(heap_ByteAddressBuffer(_5510).Load<uint>((min((_5512 + ((_5834 + 36u) & 4294967292u)), 2147483584u) >> 2u) * 4)), _5943, mad(asfloat(heap_ByteAddressBuffer(_5510).Load<uint>((min((_5512 + ((_5834 + 20u) & 4294967292u)), 2147483584u) >> 2u) * 4)), _5942, ((_5849 == 0.0f) || _5949) ? 0.0f : _5952));
                                                            float _5972 = mad(asfloat(heap_ByteAddressBuffer(_5510).Load<uint>((min((_5512 + ((_5834 + 32u) & 4294967292u)), 2147483584u) >> 2u) * 4)), _5943, mad(asfloat(heap_ByteAddressBuffer(_5510).Load<uint>((min((_5512 + ((_5834 + 16u) & 4294967292u)), 2147483584u) >> 2u) * 4)), _5942, ((_5841 == 0.0f) || _5949) ? 0.0f : _5956));
                                                            precise float _5973 = (-0.0f) - _5930;
                                                            float _5974 = mad(_5973, _5967, mad(asfloat(heap_ByteAddressBuffer(_5510).Load<uint>((min((_5512 + ((_5834 + 52u) & 4294967292u)), 2147483584u) >> 2u) * 4)), _5966, 1.0f));
                                                            precise float _5975 = 4.0f * _5967;
                                                            precise float _5978 = _5974 * _5974;
                                                            precise float _5981 = 1.0f / _5965;
                                                            precise float _5982 = sqrt(mad(_5964, (_5967 == 0.0f) ? 0.0f : _5975, _5978)) - _5974;
                                                            precise float _5983 = _5982 * _5981;
                                                            _5987 = ((_5982 == 0.0f) || (_5981 == 0.0f)) ? 0.0f : _5983;
                                                            precise float _5990 = 1.0f / mad(_5987, _5930, 1.0f);
                                                            precise float _5991 = _5966 * _5990;
                                                            _5995 = ((_5966 == 0.0f) || (_5990 == 0.0f)) ? 0.0f : _5991;
                                                            _5998 = 1u << ((_5772 & 31u) & 31u);
                                                            _5999 = ((asuint(asfloat(heap_ByteAddressBuffer(_5510).Load<uint>((_5828 >> 2u) * 4))) >> 2u) & 1u) != 1u;
                                                            precise float _6000 = 1.0f / mad(asfloat(heap_ByteAddressBuffer(_5510).Load<uint>((min((_5512 + ((_5834 + 48u) & 4294967292u)), 2147483584u) >> 2u) * 4)), _5995, mad(_5987, asfloat(heap_ByteAddressBuffer(_5510).Load<uint>((min((_5512 + ((_5834 + 60u) & 4294967292u)), 2147483584u) >> 2u) * 4)), 1.0f));
                                                            precise float _6001 = _5972 * _6000;
                                                            _6005 = ((_5972 == 0.0f) || (_6000 == 0.0f)) ? 0.0f : _6001;
                                                            _6006 = WaveReadLaneFirst(asuint(_5789.z));
                                                            _6007 = WaveReadLaneFirst(asuint(_5789.y));
                                                            _6008 = WaveReadLaneFirst(asuint(_5789.x));
                                                            uint _6024;
                                                            uint _6025;
                                                            uint _6026;
                                                            if (_5999)
                                                            {
                                                                precise float _6018 = _5987 * _5987;
                                                                uint _6023 = (1.0f > sqrt(mad(_6005, _6005, mad(_5995, _5995, _6018)))) ? 1065353216u : 0u;
                                                                _6024 = _6023;
                                                                _6025 = _6023;
                                                                _6026 = _6023;
                                                            }
                                                            else
                                                            {
                                                                _6024 = (abs(_5995) < 1.0f) ? 1065353216u : 0u;
                                                                _6025 = (abs(_5987) < 1.0f) ? 1065353216u : 0u;
                                                                _6026 = (abs(_6005) < 1.0f) ? 1065353216u : 0u;
                                                            }
                                                            float _6029 = asfloat(_6026);
                                                            precise float _6030 = 0.0039215688593685626983642578125f * _6029;
                                                            float _6033 = (_6029 == 0.0f) ? 0.0f : _6030;
                                                            uint _6040 = asuint(asfloat(heap_ByteAddressBuffer(_5510).Load<uint>((_5828 >> 2u) * 4)));
                                                            float _6041 = asfloat(_6025);
                                                            precise float _6042 = _6033 * _6041;
                                                            float _6046 = ((_6033 == 0.0f) || (_6041 == 0.0f)) ? 0.0f : _6042;
                                                            float _6047 = asfloat(_6024);
                                                            precise float _6048 = _6046 * _6047;
                                                            float _6052 = ((_6046 == 0.0f) || (_6047 == 0.0f)) ? 0.0f : _6048;
                                                            _6065 = float(((_6040 >> 8u) & 31u) & 255u);
                                                            float _6067 = float(asuint(asfloat(heap_ByteAddressBuffer(_5510).Load<uint>((min((_5512 + ((((_5775 + 1447u) << 4u) | 12u) & 4294967292u)), 2147483584u) >> 2u) * 4))) & 255u);
                                                            precise float _6068 = _6067 * _6052;
                                                            _6072 = ((_6067 == 0.0f) || (_6052 == 0.0f)) ? 0.0f : _6068;
                                                            _5743 = _5998 ^ _5771;
                                                            float _6074 = asfloat(_6006);
                                                            precise float _6075 = _6074 * _6072;
                                                            bool _6077 = _6072 == 0.0f;
                                                            float _6079 = ((_6074 == 0.0f) || _6077) ? 0.0f : _6075;
                                                            float _6081 = asfloat(_6007);
                                                            precise float _6082 = _6081 * _6072;
                                                            float _6085 = ((_6081 == 0.0f) || _6077) ? 0.0f : _6082;
                                                            float _6087 = asfloat(_6008);
                                                            precise float _6088 = _6087 * _6072;
                                                            float _6091 = ((_6087 == 0.0f) || _6077) ? 0.0f : _6088;
                                                            if ((_6040 & 3u) == 0u)
                                                            {
                                                                _5751 = _5750;
                                                                _5753 = _5752;
                                                                _5755 = _5754;
                                                                _5757 = _5756;
                                                                _5759 = _5758;
                                                                _5761 = _5760;
                                                                _6165 = asuint(_6079);
                                                                _6166 = asuint(_6085);
                                                                _6167 = asuint(_6091);
                                                                _6168 = 0u;
                                                                _6169 = 0u;
                                                                _6170 = 0u;
                                                            }
                                                            else
                                                            {
                                                                precise float _6093 = 1.0f - _6072;
                                                                precise float _6095 = _6091 - asfloat(_5744);
                                                                precise float _6097 = _6085 - asfloat(_5748);
                                                                precise float _6099 = _6079 - asfloat(_5746);
                                                                precise float _6101 = 0.0f - asfloat(_5762);
                                                                float _6102 = asfloat(_5754);
                                                                precise float _6103 = _6093 * _6102;
                                                                bool _6104 = _6093 == 0.0f;
                                                                float _6109 = asfloat(_5752);
                                                                precise float _6110 = _6093 * _6109;
                                                                float _6115 = asfloat(_5750);
                                                                precise float _6116 = _6093 * _6115;
                                                                precise float _6122 = 0.0f - asfloat(_5768);
                                                                precise float _6124 = 0.0f - asfloat(_5764);
                                                                precise float _6125 = (-0.0f) - _6072;
                                                                float _6126 = asfloat(_5756);
                                                                float _6129 = asfloat(_5758);
                                                                float _6132 = asfloat(_5760);
                                                                precise float _6135 = _6122 * _6072;
                                                                precise float _6140 = _6095 * _6072;
                                                                precise float _6145 = _6097 * _6072;
                                                                precise float _6150 = _6099 * _6072;
                                                                precise float _6155 = _6101 * _6072;
                                                                precise float _6160 = _6124 * _6072;
                                                                _5751 = asuint((_6104 || (_6115 == 0.0f)) ? 0.0f : _6116);
                                                                _5753 = asuint((_6104 || (_6109 == 0.0f)) ? 0.0f : _6110);
                                                                _5755 = asuint((_6104 || (_6102 == 0.0f)) ? 0.0f : _6103);
                                                                _5757 = asuint(mad(_6125, _6126, _6126));
                                                                _5759 = asuint(mad(_6125, _6129, _6129));
                                                                _5761 = asuint(mad(_6125, _6132, _6132));
                                                                _6165 = asuint(((_6099 == 0.0f) || _6077) ? 0.0f : _6150);
                                                                _6166 = asuint(((_6097 == 0.0f) || _6077) ? 0.0f : _6145);
                                                                _6167 = asuint(((_6095 == 0.0f) || _6077) ? 0.0f : _6140);
                                                                _6168 = asuint(((_6124 == 0.0f) || _6077) ? 0.0f : _6160);
                                                                _6169 = asuint(((_6122 == 0.0f) || _6077) ? 0.0f : _6135);
                                                                _6170 = asuint(((_6101 == 0.0f) || _6077) ? 0.0f : _6155);
                                                            }
                                                            float _6171 = asfloat(_5766);
                                                            precise float _6172 = (-1.0f) + _6171;
                                                            precise float _6173 = 1.0f - _6171;
                                                            precise float _6176 = asfloat(_5768) + asfloat(_6169);
                                                            _5769 = asuint(_6176);
                                                            precise float _6179 = asfloat(_5762) + asfloat(_6170);
                                                            _5763 = asuint(_6179);
                                                            precise float _6182 = asfloat(_5746) + asfloat(_6165);
                                                            _5747 = asuint(_6182);
                                                            precise float _6183 = 0.0322580635547637939453125f * _6172;
                                                            precise float _6189 = asfloat(_5748) + asfloat(_6166);
                                                            _5749 = asuint(_6189);
                                                            precise float _6192 = asfloat(_5744) + asfloat(_6167);
                                                            _5745 = asuint(_6192);
                                                            precise float _6195 = asfloat(_6168) + asfloat(_5764);
                                                            _5765 = asuint(_6195);
                                                            _5767 = asuint(mad(mad(_6065, (_6172 == 0.0f) ? 0.0f : _6183, _6173), _6072, _6171));
                                                            uint _5741 = _5740 + 1u;
                                                            if ((_5771 == _5998) || (_5741 >= 4096u))
                                                            {
                                                                break;
                                                            }
                                                            else
                                                            {
                                                                _5740 = _5741;
                                                                _5742 = _5743;
                                                                _5744 = _5745;
                                                                _5746 = _5747;
                                                                _5748 = _5749;
                                                                _5750 = _5751;
                                                                _5752 = _5753;
                                                                _5754 = _5755;
                                                                _5756 = _5757;
                                                                _5758 = _5759;
                                                                _5760 = _5761;
                                                                _5762 = _5763;
                                                                _5764 = _5765;
                                                                _5766 = _5767;
                                                                _5768 = _5769;
                                                                continue;
                                                            }
                                                        }
                                                        _5695 = _5745;
                                                        _5697 = _5747;
                                                        _5699 = _5749;
                                                        _5701 = _5751;
                                                        _5703 = _5753;
                                                        _5705 = _5755;
                                                        _5707 = _5757;
                                                        _5709 = _5759;
                                                        _5711 = _5761;
                                                        _5713 = _5763;
                                                        _5715 = _5765;
                                                        _5717 = _5767;
                                                        _5719 = _5769;
                                                    }
                                                    uint _5693 = _5692 + 1u;
                                                    if (_5693 == 2u)
                                                    {
                                                        break;
                                                    }
                                                    else
                                                    {
                                                        _5692 = _5693;
                                                        _5694 = _5695;
                                                        _5696 = _5697;
                                                        _5698 = _5699;
                                                        _5700 = _5701;
                                                        _5702 = _5703;
                                                        _5704 = _5705;
                                                        _5706 = _5707;
                                                        _5708 = _5709;
                                                        _5710 = _5711;
                                                        _5712 = _5713;
                                                        _5714 = _5715;
                                                        _5716 = _5717;
                                                        _5718 = _5719;
                                                        continue;
                                                    }
                                                }
                                                _17926 = _5695;
                                                _17927 = _5697;
                                                _17928 = _5699;
                                                _17929 = _5701;
                                                _17930 = _5703;
                                                _17931 = _5705;
                                                _17932 = _5707;
                                                _17933 = _5709;
                                                _17934 = _5711;
                                                _17935 = _5713;
                                                _17936 = _5715;
                                                _17937 = _5717;
                                                _17938 = _5719;
                                            }
                                            _6203 = _17926;
                                            _6204 = _17927;
                                            _6205 = _17928;
                                            _6206 = _17929;
                                            _6207 = _17930;
                                            _6208 = _17931;
                                            _6209 = _17932;
                                            _6210 = _17933;
                                            _6211 = _17934;
                                            _6212 = _17935;
                                            _6213 = _17936;
                                            _6214 = _17937;
                                            _6215 = _17938;
                                        }
                                        bool _6217 = 0.0f == asfloat(_6214);
                                        uint _6986;
                                        uint _6987;
                                        uint _6988;
                                        if (_6217 ? false : true)
                                        {
                                            _6986 = 0u;
                                            _6987 = 0u;
                                            _6988 = 0u;
                                        }
                                        else
                                        {
                                            float _6219 = asfloat(_6213);
                                            precise float _6220 = 1.0f / _6219;
                                            float _6222 = asfloat(_6212);
                                            precise float _6223 = _6220 * _6222;
                                            bool _6224 = _6220 == 0.0f;
                                            float _6229 = asfloat(_6215);
                                            precise float _6230 = _6220 * _6229;
                                            uint _6234 = asuint((_6224 || (_6229 == 0.0f)) ? 0.0f : _6230);
                                            uint _6244 = asuint(asfloat(table_lists.Load<uint>((min((((_83 + 480u) >> 5u) << 2u), 2147483584u) >> 2u) * 4)));
                                            bool _6246 = (_6244 >> 31u) != 0u;
                                            uint _6247 = min((_6246 ? 606783u : _6244), 999999u);
                                            uint _6249 = _6246 ? (_6244 << 4u) : 0u;
                                            uint _6254 = min((_6249 + 528u), 2147483584u) >> 2u;
                                            float4 _6267 = asfloat(uint4(heap_ByteAddressBuffer(_6247).Load<uint>((_6254) * 4), heap_ByteAddressBuffer(_6247).Load<uint>((_6254 + 1u) * 4), heap_ByteAddressBuffer(_6247).Load<uint>((_6254 + 2u) * 4), heap_ByteAddressBuffer(_6247).Load<uint>((_6254 + 3u) * 4)));
                                            float _6268 = _6267.x;
                                            uint _6274 = min((_6249 + 544u), 2147483584u) >> 2u;
                                            float4 _6287 = asfloat(uint4(heap_ByteAddressBuffer(_6247).Load<uint>((_6274) * 4), heap_ByteAddressBuffer(_6247).Load<uint>((_6274 + 1u) * 4), heap_ByteAddressBuffer(_6247).Load<uint>((_6274 + 2u) * 4), heap_ByteAddressBuffer(_6247).Load<uint>((_6274 + 3u) * 4)));
                                            float _6288 = _6287.x;
                                            uint _6295 = min((_6249 + 560u), 2147483584u) >> 2u;
                                            float4 _6308 = asfloat(uint4(heap_ByteAddressBuffer(_6247).Load<uint>((_6295) * 4), heap_ByteAddressBuffer(_6247).Load<uint>((_6295 + 1u) * 4), heap_ByteAddressBuffer(_6247).Load<uint>((_6295 + 2u) * 4), heap_ByteAddressBuffer(_6247).Load<uint>((_6295 + 3u) * 4)));
                                            float _6309 = _6308.x;
                                            precise float _6313 = _6268 * _5495;
                                            precise float _6317 = _6288 * _5495;
                                            precise float _6321 = _6309 * _5495;
                                            bool _6331 = _6217 && _4680;
                                            bool _6332 = (0.0f < _6219) && _6331;
                                            uint _6334 = _6332 ? _6234 : 1065353216u;
                                            precise float _6335 = _6267.w + mad(_6267.z, _5497, mad(_6267.y, _5496, ((_6268 == 0.0f) || _5614) ? 0.0f : _6313));
                                            precise float _6337 = _6287.w + mad(_6287.z, _5497, mad(_6287.y, _5496, ((_6288 == 0.0f) || _5614) ? 0.0f : _6317));
                                            precise float _6339 = _6308.w + mad(_6308.z, _5497, mad(_6308.y, _5496, ((_6309 == 0.0f) || _5614) ? 0.0f : _6321));
                                            float _6340 = mad(_6335, 2.0f, -1.0f);
                                            uint _6341 = asuint(_6340);
                                            float _6342 = mad(_6337, 2.0f, -1.0f);
                                            bool _6345 = abs(_6340) > 1.0f;
                                            bool _6347 = abs(_6342) > 1.0f;
                                            uint _6348 = 2147483647u & _6341;
                                            uint _6349 = 2147483647u & asuint(_6342);
                                            bool _6351 = _6347 ? _4396 : (_6345 && _4396);
                                            uint _6353 = _6351 ? 1065353216u : asuint(_6335);
                                            uint _6354 = _6351 ? 0u : asuint(_6337);
                                            uint _6397;
                                            uint _6398;
                                            uint _6399;
                                            uint _6400;
                                            if (_6347 || _6345)
                                            {
                                                _6397 = _6353;
                                                _6398 = _6351 ? 0u : _6234;
                                                _6399 = _6354;
                                                _6400 = _6351 ? 0u : _6341;
                                            }
                                            else
                                            {
                                                float4 _6372 = heap_Texture2D_float4(min(asuint(asfloat(table_lists.Load<uint>((min((((_160 + 2848u) >> 5u) << 2u), 2147483584u) >> 2u) * 4))), 999999u)).SampleLevel(_54, float2(asfloat(_6353), asfloat(_6354)), 1.0f);
                                                precise float _6389 = (-0.89999997615814208984375f) + ((((_6348 | _6349) & 2147483647u) == 0u) ? asfloat(_6348 & _6349) : max(asfloat(_6348), asfloat(_6349)));
                                                precise float _6391 = 10.0f * _6389;
                                                _6397 = asuint(clamp((_6389 == 0.0f) ? 0.0f : _6391, 0.0f, 1.0f));
                                                _6398 = asuint(_6372.x);
                                                _6399 = asuint(_6372.y);
                                                _6400 = asuint(_6372.z);
                                            }
                                            precise float _6401 = 0.00012500000593718141317367553710938f * _4851;
                                            bool _6403 = _4851 == 0.0f;
                                            float _6405 = log2(_6403 ? 0.0f : _6401);
                                            uint _6406 = 1996u + _968;
                                            uint _6415 = 2000u + _968;
                                            uint _6424 = 2004u + _968;
                                            float _6432 = asfloat(heap_ByteAddressBuffer(_956).Load<uint>((min(((_6424 < _968) ? 2004u : _6424), 2147483584u) >> 2u) * 4));
                                            float _6433 = mad(_6432, _5495, asfloat(heap_ByteAddressBuffer(_956).Load<uint>((min(((_6406 < _968) ? 1996u : _6406), 2147483584u) >> 2u) * 4)));
                                            float _6434 = mad(_6432, _5496, asfloat(heap_ByteAddressBuffer(_956).Load<uint>((min(((_6415 < _968) ? 2000u : _6415), 2147483584u) >> 2u) * 4)));
                                            float4 _6449 = heap_Texture2DArray_float4(min(asuint(asfloat(table_lists.Load<uint>((min((((_160 + 2112u) >> 5u) << 2u), 2147483584u) >> 2u) * 4))), 999999u)).SampleLevel(_54, float3(_6433, _6434, 0.0f), 0.0f);
                                            float4 _6467 = heap_Texture2DArray_float4(min(asuint(asfloat(table_lists.Load<uint>((min((((_160 + 2208u) >> 5u) << 2u), 2147483584u) >> 2u) * 4))), 999999u)).SampleLevel(_54, float3(_6433, _6434, 0.0f), 0.0f);
                                            float _6469 = _6467.x;
                                            float _6470 = _6467.y;
                                            float _6471 = _6467.z;
                                            precise float _6472 = 0.25f * _6405;
                                            float _6475 = asfloat(_6209);
                                            float _6476 = asfloat(_6210);
                                            float _6477 = asfloat(_6211);
                                            float _6484 = (((_6209 | _6210) & 2147483647u) == 0u) ? asfloat(_6209 & _6210) : max(_6475, _6476);
                                            uint _6486 = asuint(_6484);
                                            precise float _6494 = 1.0f + 0.0f;
                                            float4 _6510 = heap_Texture1D_float4(min(asuint(asfloat(table_lists.Load<uint>((min((((_160 + 3520u) >> 5u) << 2u), 2147483584u) >> 2u) * 4))), 999999u)).SampleLevel(_54, exp2((_6405 == 0.0f) ? 0.0f : _6472), 0.0f);
                                            float _6511 = _6510.x;
                                            float _6512 = _6510.y;
                                            float _6513 = _6510.z;
                                            precise float _6516 = (-0.0f) - asfloat(_6398);
                                            float _6517 = mad(asfloat(_6399), _6339, _6516);
                                            float4 _6526 = asfloat(uint4(_114, _114, _114, heap_ByteAddressBuffer(_3258).Load<uint>(((min((_3260 + 2144u), 2147483584u) >> 2u) + 3u) * 4)));
                                            float _6527 = _6526.w;
                                            float _6541 = ((asuint(_6517) & 2147483647u) == 0u) ? 0.0f : max(0.0f, _6517);
                                            float4 _6551 = asfloat(uint4(_114, _114, _114, heap_ByteAddressBuffer(_3258).Load<uint>(((min((_3260 + 2592u), 2147483584u) >> 2u) + 3u) * 4)));
                                            float _6552 = _6551.w;
                                            float3 _6561 = asfloat(uint3(_114, _114, heap_ByteAddressBuffer(_3258).Load<uint>(((min((_3260 + 2576u), 2147483584u) >> 2u) + 2u) * 4)));
                                            float _6562 = _6561.z;
                                            uint _6565 = _6400 | asuint(_6541);
                                            float _6569 = ((_6565 & 2147483647u) == 0u) ? asfloat(_6565) : min(asfloat(_6400), _6541);
                                            precise float _6570 = (-1.44269502162933349609375f) * _6569;
                                            precise float _6585 = _6527 * _4851;
                                            float _6589 = clamp(((_6527 == 0.0f) || _6403) ? 0.0f : _6585, 0.0f, 1.0f);
                                            float _6590 = mad(asfloat(uint3(_114, _114, heap_ByteAddressBuffer(_3258).Load<uint>(((min((_3260 + 2368u), 2147483584u) >> 2u) + 2u) * 4))).z, (((_6486 | _6211) & 2147483647u) == 0u) ? asfloat(_6486 & _6211) : max(_6484, _6477), -1.0f);
                                            uint _6594 = min((_3260 + 1088u), 2147483584u) >> 2u;
                                            float3 _6602 = asfloat(uint3(_114, heap_ByteAddressBuffer(_3258).Load<uint>((_6594 + 1u) * 4), heap_ByteAddressBuffer(_3258).Load<uint>((_6594 + 2u) * 4)));
                                            uint _6608 = min((_3260 + 1104u), 2147483584u) >> 2u;
                                            float3 _6618 = asfloat(uint3(heap_ByteAddressBuffer(_3258).Load<uint>((_6608) * 4), heap_ByteAddressBuffer(_3258).Load<uint>((_6608 + 1u) * 4), heap_ByteAddressBuffer(_3258).Load<uint>((_6608 + 2u) * 4)));
                                            float _6619 = _6618.x;
                                            float _6620 = _6618.y;
                                            float _6621 = _6618.z;
                                            uint _6630 = asuint(asfloat(table_lists.Load<uint>((min((((_160 + 736u) >> 5u) << 2u), 2147483584u) >> 2u) * 4)));
                                            bool _6632 = (_6630 >> 31u) != 0u;
                                            uint _6645 = _6632 ? (_6630 << 4u) : asuint(asfloat(view_shifts.Load<uint>((min((min(_6630, 2097151u) << 2u), 2147483584u) >> 2u) * 4)));
                                            uint _6646 = 8u + _6645;
                                            float _6653 = asfloat(heap_ByteAddressBuffer(min(_6632 ? 606783u : _6630, 999999u)).Load<uint>((min(((_6646 < _6645) ? 8u : _6646), 2147483584u) >> 2u) * 4));
                                            float _6654 = asfloat(_6208);
                                            precise float _6655 = _6552 * _6654;
                                            bool _6656 = _6552 == 0.0f;
                                            float _6659 = (_6656 || (_6654 == 0.0f)) ? 0.0f : _6655;
                                            precise float _6660 = _6590 * (-2.0f);
                                            float _6664 = clamp((_6590 == 0.0f) ? 0.0f : _6660, 0.0f, 1.0f);
                                            float _6665 = asfloat(_6207);
                                            precise float _6666 = _6552 * _6665;
                                            float _6669 = (_6656 || (_6665 == 0.0f)) ? 0.0f : _6666;
                                            float _6670 = asfloat(_6206);
                                            precise float _6671 = _6552 * _6670;
                                            float _6674 = (_6656 || (_6670 == 0.0f)) ? 0.0f : _6671;
                                            float _6675 = asfloat(_6332 ? asuint((_6224 || (_6222 == 0.0f)) ? 0.0f : _6223) : _6212);
                                            precise float _6676 = _6664 * _6675;
                                            float _6680 = ((_6664 == 0.0f) || (_6675 == 0.0f)) ? 0.0f : _6676;
                                            precise float _6681 = _4793 + _4793;
                                            precise float _6684 = (-0.0f) - _6681;
                                            precise float _6686 = exp2((_6569 == 0.0f) ? 0.0f : _6570) + _6602.y;
                                            float _6687 = clamp(_6686, 0.0f, 1.0f);
                                            uint _6696 = asuint(asfloat(table_lists.Load<uint>((min((((_160 + 1152u) >> 5u) << 2u), 2147483584u) >> 2u) * 4)));
                                            bool _6698 = (_6696 >> 31u) != 0u;
                                            uint _6711 = _6698 ? (_6696 << 4u) : asuint(asfloat(view_shifts.Load<uint>((min((min(_6696, 2097151u) << 2u), 2147483584u) >> 2u) * 4)));
                                            uint _6712 = 240u + _6711;
                                            float _6720 = asfloat(heap_ByteAddressBuffer(min(_6698 ? 606783u : _6696, 999999u)).Load<uint>((min(((_6712 < _6711) ? 240u : _6712), 2147483584u) >> 2u) * 4));
                                            precise float _6721 = (-0.0f) - _6680;
                                            float _6722 = mad(_6721, _6680, 1.0f);
                                            float _6723 = log2(mad(_6684, _6680, mad(_6680, _6680, 1.0f)));
                                            precise float _6724 = _6602.z - _6687;
                                            uint _6725 = 1224u + _4951;
                                            float _6733 = asfloat(heap_ByteAddressBuffer(_4939).Load<uint>((min(((_6725 < _4951) ? 1224u : _6725), 2147483584u) >> 2u) * 4));
                                            float _6736 = mad(_6724, asfloat(_6397), _6687);
                                            precise float _6737 = 1.5f * _6723;
                                            float _6740 = asfloat(_5241);
                                            precise float _6741 = _6736 * _6740;
                                            bool _6743 = _6740 == 0.0f;
                                            float _6745 = ((_6736 == 0.0f) || _6743) ? 0.0f : _6741;
                                            precise float _6746 = (-0.25f) + _6736;
                                            precise float _6749 = _6621 * _6745;
                                            bool _6751 = _6745 == 0.0f;
                                            float _6753 = ((_6621 == 0.0f) || _6751) ? 0.0f : _6749;
                                            precise float _6754 = 1.33333337306976318359375f * _6746;
                                            float _6758 = clamp((_6746 == 0.0f) ? 0.0f : _6754, 0.0f, 1.0f);
                                            precise float _6759 = _6494 * _6753;
                                            bool _6760 = _6494 == 0.0f;
                                            float _6763 = (_6760 || (_6753 == 0.0f)) ? 0.0f : _6759;
                                            precise float _6764 = _5071 * _6758;
                                            bool _6766 = _6758 == 0.0f;
                                            float _6768 = ((_5071 == 0.0f) || _6766) ? 0.0f : _6764;
                                            precise float _6770 = _5067 * _6758;
                                            float _6773 = ((_5067 == 0.0f) || _6766) ? 0.0f : _6770;
                                            precise float _6775 = _5033 * _6758;
                                            float _6778 = ((_5033 == 0.0f) || _6766) ? 0.0f : _6775;
                                            precise float _6780 = 1.0f / exp2((_6723 == 0.0f) ? 0.0f : _6737);
                                            float _6781 = min(_6768, 0.0f);
                                            bool _6789 = (asuint(_6733) & 2147483647u) > 2139095040u;
                                            float _6791 = (((asuint(_6768) & 2147483647u) > 2139095040u) || _6789) ? min(_6781, _6733) : max(_6781, min(max(_6768, 0.0f), _6733));
                                            float _6792 = min(_6773, 0.0f);
                                            float _6800 = (((asuint(_6773) & 2147483647u) > 2139095040u) || _6789) ? min(_6792, _6733) : max(_6792, min(max(_6773, 0.0f), _6733));
                                            float _6801 = min(_6778, 0.0f);
                                            float _6809 = (((asuint(_6778) & 2147483647u) > 2139095040u) || _6789) ? min(_6801, _6733) : max(_6801, min(max(_6778, 0.0f), _6733));
                                            precise float _6810 = _6722 * _6780;
                                            float _6814 = ((_6722 == 0.0f) || (_6780 == 0.0f)) ? 0.0f : _6810;
                                            precise float _6815 = 0.079577468335628509521484375f * _6814;
                                            float _6818 = (_6814 == 0.0f) ? 0.0f : _6815;
                                            precise float _6819 = _6449.z - _6471;
                                            precise float _6820 = _6449.y - _6470;
                                            precise float _6821 = _6449.x - _6469;
                                            precise float _6822 = 0.886227548122406005859375f * _6469;
                                            float _6825 = (_6469 == 0.0f) ? 0.0f : _6822;
                                            precise float _6826 = 0.886227548122406005859375f * _6470;
                                            float _6828 = (_6470 == 0.0f) ? 0.0f : _6826;
                                            precise float _6829 = 0.886227548122406005859375f * _6819;
                                            float _6831 = (_6819 == 0.0f) ? 0.0f : _6829;
                                            precise float _6832 = 0.886227548122406005859375f * _6820;
                                            float _6834 = (_6820 == 0.0f) ? 0.0f : _6832;
                                            precise float _6835 = 0.886227548122406005859375f * _6821;
                                            float _6837 = (_6821 == 0.0f) ? 0.0f : _6835;
                                            precise float _6838 = 0.886227548122406005859375f * _6471;
                                            float _6840 = (_6471 == 0.0f) ? 0.0f : _6838;
                                            precise float _6841 = _6620 * _6745;
                                            float _6844 = ((_6620 == 0.0f) || _6751) ? 0.0f : _6841;
                                            precise float _6845 = _6619 * _6745;
                                            float _6848 = ((_6619 == 0.0f) || _6751) ? 0.0f : _6845;
                                            precise float _6849 = _6653 * _6831;
                                            bool _6850 = _6653 == 0.0f;
                                            precise float _6854 = _6653 * _6834;
                                            precise float _6858 = _6653 * _6840;
                                            precise float _6862 = _6653 * _6828;
                                            precise float _6866 = _6653 * _6837;
                                            precise float _6870 = _6653 * _6825;
                                            precise float _6874 = _6494 * _6848;
                                            float _6877 = (_6760 || (_6848 == 0.0f)) ? 0.0f : _6874;
                                            precise float _6878 = _6494 * _6844;
                                            float _6881 = (_6760 || (_6844 == 0.0f)) ? 0.0f : _6878;
                                            float _6882 = mad((_6850 || (_6834 == 0.0f)) ? 0.0f : _6854, _6589, (_6850 || (_6828 == 0.0f)) ? 0.0f : _6862);
                                            float _6883 = mad((_6850 || (_6831 == 0.0f)) ? 0.0f : _6849, _6589, (_6850 || (_6840 == 0.0f)) ? 0.0f : _6858);
                                            float _6884 = mad((_6850 || (_6837 == 0.0f)) ? 0.0f : _6866, _6589, (_6850 || (_6825 == 0.0f)) ? 0.0f : _6870);
                                            precise float _6885 = _6763 * _6513;
                                            float _6889 = ((_6763 == 0.0f) || (_6513 == 0.0f)) ? 0.0f : _6885;
                                            precise float _6890 = _6881 * _6512;
                                            float _6894 = ((_6881 == 0.0f) || (_6512 == 0.0f)) ? 0.0f : _6890;
                                            precise float _6895 = _6877 * _6511;
                                            float _6899 = ((_6877 == 0.0f) || (_6511 == 0.0f)) ? 0.0f : _6895;
                                            precise float _6900 = _6562 * _6740;
                                            float _6903 = ((_6562 == 0.0f) || _6743) ? 0.0f : _6900;
                                            float _6904 = asfloat(_6334);
                                            precise float _6905 = _6883 * _6904;
                                            bool _6907 = _6904 == 0.0f;
                                            float _6909 = ((_6883 == 0.0f) || _6907) ? 0.0f : _6905;
                                            precise float _6910 = _6882 * _6904;
                                            float _6913 = ((_6882 == 0.0f) || _6907) ? 0.0f : _6910;
                                            precise float _6914 = _6884 * _6904;
                                            float _6917 = ((_6884 == 0.0f) || _6907) ? 0.0f : _6914;
                                            precise float _6918 = _6720 * _6899;
                                            bool _6919 = _6720 == 0.0f;
                                            precise float _6923 = _6720 * _6894;
                                            precise float _6927 = _6720 * _6889;
                                            precise float _6931 = _6917 * _6903;
                                            bool _6933 = _6903 == 0.0f;
                                            float _6935 = ((_6917 == 0.0f) || _6933) ? 0.0f : _6931;
                                            precise float _6936 = _6913 * _6903;
                                            float _6939 = ((_6913 == 0.0f) || _6933) ? 0.0f : _6936;
                                            precise float _6940 = _6909 * _6903;
                                            float _6943 = ((_6909 == 0.0f) || _6933) ? 0.0f : _6940;
                                            precise float _6944 = _6659 * _6935;
                                            precise float _6950 = _6669 * _6939;
                                            precise float _6956 = _6674 * _6943;
                                            precise float _6964 = _6791 * _6740;
                                            precise float _6968 = _6800 * _6740;
                                            precise float _6974 = _6809 * _6740;
                                            float _6979 = asfloat(((asuint(asfloat(uint4(_114, _114, _114, heap_ByteAddressBuffer(_6247).Load<uint>(((min((_6249 + 48u), 2147483584u) >> 2u) + 3u) * 4))).w) == 0u) && _6331) ? _6334 : 1065353216u);
                                            _6986 = asuint(mad(((_6809 == 0.0f) || _6743) ? 0.0f : _6974, _6979, mad(mad((_6919 || (_6889 == 0.0f)) ? 0.0f : _6927, _6818, _6943), _6477, ((_6674 == 0.0f) || (_6943 == 0.0f)) ? 0.0f : _6956)));
                                            _6987 = asuint(mad(((_6800 == 0.0f) || _6743) ? 0.0f : _6968, _6979, mad(mad((_6919 || (_6894 == 0.0f)) ? 0.0f : _6923, _6818, _6939), _6476, ((_6669 == 0.0f) || (_6939 == 0.0f)) ? 0.0f : _6950)));
                                            _6988 = asuint(mad(((_6791 == 0.0f) || _6743) ? 0.0f : _6964, _6979, mad(mad((_6919 || (_6899 == 0.0f)) ? 0.0f : _6918, _6818, _6935), _6475, ((_6659 == 0.0f) || (_6935 == 0.0f)) ? 0.0f : _6944)));
                                        }
                                        precise float _6989 = (-1.44269502162933349609375f) * _4840;
                                        float _6991 = (_4840 == 0.0f) ? 0.0f : _6989;
                                        float _6992 = asfloat(_6203);
                                        precise float _7000 = _4470 - _4472;
                                        precise float _7001 = _6991 * _6992;
                                        bool _7002 = _6991 == 0.0f;
                                        float _7006 = asfloat(_6205);
                                        precise float _7007 = _6991 * _7006;
                                        float _7011 = asfloat(_6204);
                                        precise float _7012 = _6991 * _7011;
                                        float _7030 = exp2((_7002 || (_6992 == 0.0f)) ? 0.0f : _7001);
                                        float _7032 = exp2((_7002 || (_7006 == 0.0f)) ? 0.0f : _7007);
                                        float _7034 = exp2((_7002 || (_7011 == 0.0f)) ? 0.0f : _7012);
                                        precise float _7036 = 1.0f / ((((897988541u | _6205) & 2147483647u) == 0u) ? asfloat(897988541u & _6205) : max(9.9999999747524270787835121154785e-07f, _7006));
                                        precise float _7037 = 1.0f - _7032;
                                        precise float _7038 = 1.0f / ((((897988541u | _6204) & 2147483647u) == 0u) ? asfloat(897988541u & _6204) : max(9.9999999747524270787835121154785e-07f, _7011));
                                        precise float _7039 = 1.0f - _7030;
                                        precise float _7040 = 1.0f - _7034;
                                        float _7041 = asfloat(_6987);
                                        precise float _7042 = _7037 * _7041;
                                        float _7046 = ((_7037 == 0.0f) || (_7041 == 0.0f)) ? 0.0f : _7042;
                                        precise float _7047 = 1.0f / ((((897988541u | _6203) & 2147483647u) == 0u) ? asfloat(897988541u & _6203) : max(9.9999999747524270787835121154785e-07f, _6992));
                                        float _7048 = asfloat(_6988);
                                        precise float _7049 = _7039 * _7048;
                                        float _7053 = ((_7039 == 0.0f) || (_7048 == 0.0f)) ? 0.0f : _7049;
                                        float _7054 = asfloat(_6986);
                                        precise float _7055 = _7040 * _7054;
                                        float _7059 = ((_7040 == 0.0f) || (_7054 == 0.0f)) ? 0.0f : _7055;
                                        precise float _7060 = (-200.0f) + _7000;
                                        precise float _7063 = _7059 * _7038;
                                        float _7067 = ((_7059 == 0.0f) || (_7038 == 0.0f)) ? 0.0f : _7063;
                                        precise float _7069 = _7053 * _7047;
                                        float _7073 = ((_7053 == 0.0f) || (_7047 == 0.0f)) ? 0.0f : _7069;
                                        precise float _7075 = _7046 * _7036;
                                        float _7079 = ((_7046 == 0.0f) || (_7036 == 0.0f)) ? 0.0f : _7075;
                                        bool _7081 = 0.0f < _7060;
                                        uint _9072;
                                        uint _9073;
                                        uint _9074;
                                        uint _9075;
                                        uint _9076;
                                        uint _9077;
                                        bool _17752;
                                        bool _17991;
                                        if (_7081 ? false : true)
                                        {
                                            _9072 = asuint(_7034);
                                            _9073 = asuint(_7032);
                                            _9074 = asuint(_7030);
                                            _9075 = asuint(_7079);
                                            _9076 = asuint(_7067);
                                            _9077 = asuint(_7073);
                                            _17991 = _17986;
                                            _17752 = true;
                                        }
                                        else
                                        {
                                            precise float _7083 = 200.0f + _4472;
                                            precise float _7085 = _4776 - _7083;
                                            uint _7086 = asuint(_7085);
                                            float _7093 = (((1008981770u | _7086) & 2147483647u) == 0u) ? asfloat(1008981770u & _7086) : max(0.00999999977648258209228515625f, _7085);
                                            uint _7096 = asuint(_7060) | asuint(_7093);
                                            float _7100 = ((_7096 & 2147483647u) == 0u) ? asfloat(_7096) : min(_7060, _7093);
                                            float _7101 = mad(0.5f, _7100, _7083);
                                            uint _7104 = asuint(_7101) | _4777;
                                            float _7108 = ((_7104 & 2147483647u) == 0u) ? asfloat(_7104) : min(_7101, _4776);
                                            float _7109 = mad(_7108, _595, _4475);
                                            float _7110 = mad(_7108, _581, _4476);
                                            float _7111 = mad(_7108, _563, _4477);
                                            precise float _7112 = _7109 - _4365;
                                            precise float _7113 = _7110 - _4357;
                                            precise float _7114 = _3275 + _7111;
                                            precise float _7115 = _7112 * _7112;
                                            float _7118 = sqrt(mad(_7114, _7114, mad(_7113, _7113, _7115)));
                                            precise float _7119 = _4700 * _7083;
                                            float _7123 = clamp((_4860 || (_7083 == 0.0f)) ? 0.0f : _7119, 0.0f, 1.0f);
                                            precise float _7124 = _4719 - _7123;
                                            precise float _7125 = _7118 - _3275;
                                            precise float _7126 = _4720 * _7124;
                                            float _7129 = (_4868 || (_7124 == 0.0f)) ? 0.0f : _7126;
                                            bool _7130 = _4719 > _7123;
                                            bool _7131 = _7130 && _4396;
                                            precise float _7132 = _7129 + _7123;
                                            precise float _7134 = _4719 * _7123;
                                            float _7138 = _7131 ? ((_4877 || (_7123 == 0.0f)) ? 0.0f : _7134) : _7123;
                                            precise float _7139 = 1.0f / (_7131 ? _7132 : _7129);
                                            float _7140 = _7131 ? _7139 : _7129;
                                            precise float _7141 = _7138 * _7140;
                                            float _7146 = _7131 ? (((_7138 == 0.0f) || (_7140 == 0.0f)) ? 0.0f : _7141) : _7123;
                                            bool _7147 = _7130 ? false : _4396;
                                            precise float _7148 = 1.00000095367431640625f - _7146;
                                            float _7150 = _7147 ? _4894 : _7113;
                                            precise float _7151 = (-1.0f) + _7146;
                                            float _7152 = _7147 ? _7151 : _7146;
                                            precise float _7153 = (_7147 ? _7148 : _7114) - _7140;
                                            precise float _7155 = _7150 * _7152;
                                            precise float _7161 = 1.0f / (_7147 ? _7153 : _7140);
                                            float _7164 = _7147 ? mad(_7147 ? (((_7150 == 0.0f) || (_7152 == 0.0f)) ? 0.0f : _7155) : _7146, _7147 ? _7161 : _7140, 1.0f) : _7146;
                                            precise float _7166 = 0.00025000001187436282634735107421875f * _7125;
                                            precise float _7171 = log2(clamp((_7125 == 0.0f) ? 0.0f : _7166, 0.0f, 1.0f)) * 0.5f;
                                            float _7179 = exp2(_7171);
                                            float4 _7181 = heap_Texture2D_float4(_4970).SampleLevel(_54, float2(_7179, 0.375f), 0.0f);
                                            float _7183 = _7181.x;
                                            float _7184 = _7181.y;
                                            float _7185 = _7181.z;
                                            float4 _7186 = heap_Texture2D_float4(_4970).SampleLevel(_54, float2(_7179, 0.125f), 0.0f);
                                            float _7188 = _7186.x;
                                            float _7189 = _7186.y;
                                            float _7190 = _7186.z;
                                            float4 _7191 = heap_Texture2D_float4(_4970).SampleLevel(_54, float2(_7179, 0.625f), 0.0f);
                                            float _7193 = _7191.x;
                                            float _7194 = _7191.y;
                                            float _7195 = _7191.z;
                                            float _7196 = mad(_5007, clamp(mad(_7118, _4701, _4702), 0.0f, 1.0f), _4731);
                                            float _7197 = mad(_4925, clamp(((asuint(_7164) & 2147483647u) == 0u) ? _7164 : max(_7164, _7164), 0.0f, 1.0f), 1.0f);
                                            precise float _7198 = _7196 * _7197;
                                            float _7202 = ((_7196 == 0.0f) || (_7197 == 0.0f)) ? 0.0f : _7198;
                                            precise float _7203 = _7185 * _7202;
                                            bool _7205 = _7202 == 0.0f;
                                            float _7207 = ((_7185 == 0.0f) || _7205) ? 0.0f : _7203;
                                            uint _7208 = asuint(_7207);
                                            precise float _7209 = _7184 * _7202;
                                            float _7212 = ((_7184 == 0.0f) || _7205) ? 0.0f : _7209;
                                            uint _7213 = asuint(_7212);
                                            precise float _7214 = _7183 * _7202;
                                            float _7217 = ((_7183 == 0.0f) || _7205) ? 0.0f : _7214;
                                            uint _7218 = asuint(_7217);
                                            precise float _7219 = _7195 * _7202;
                                            float _7222 = ((_7195 == 0.0f) || _7205) ? 0.0f : _7219;
                                            uint _7223 = asuint(_7222);
                                            float _7230 = (((_7218 | _7213) & 2147483647u) == 0u) ? asfloat(_7218 & _7213) : max(_7217, _7212);
                                            uint _7232 = asuint(_7230);
                                            float _7238 = (((_7232 | _7208) & 2147483647u) == 0u) ? asfloat(_7232 & _7208) : max(_7230, _7207);
                                            precise float _7239 = _7194 * _7202;
                                            float _7242 = ((_7194 == 0.0f) || _7205) ? 0.0f : _7239;
                                            uint _7243 = asuint(_7242);
                                            precise float _7244 = _7193 * _7202;
                                            float _7247 = ((_7193 == 0.0f) || _7205) ? 0.0f : _7244;
                                            uint _7248 = asuint(_7247);
                                            precise float _7249 = _7190 * _7202;
                                            float _7252 = ((_7190 == 0.0f) || _7205) ? 0.0f : _7249;
                                            precise float _7253 = _7189 * _7202;
                                            float _7256 = ((_7189 == 0.0f) || _7205) ? 0.0f : _7253;
                                            precise float _7257 = _7188 * _7202;
                                            float _7260 = ((_7188 == 0.0f) || _7205) ? 0.0f : _7257;
                                            precise float _7261 = _5005 * _7238;
                                            bool _7265 = _4960 > _7111;
                                            uint _7420;
                                            uint _7421;
                                            uint _7422;
                                            uint _7423;
                                            uint _7424;
                                            uint _7425;
                                            uint _7426;
                                            uint _7427;
                                            if (_7265 ? false : true)
                                            {
                                                _7420 = _7223;
                                                _7421 = _7243;
                                                _7422 = _7248;
                                                _7423 = 0u;
                                                _7424 = 0u;
                                                _7425 = 0u;
                                                _7426 = 1065353216u;
                                                _7427 = 0u;
                                            }
                                            else
                                            {
                                                uint _7269 = min((_3260 + 528u), 2147483584u) >> 2u;
                                                float2 _7276 = asfloat(uint2(heap_ByteAddressBuffer(_3258).Load<uint>((_7269) * 4), heap_ByteAddressBuffer(_3258).Load<uint>((_7269 + 1u) * 4)));
                                                uint _7281 = min((_3260 + 544u), 2147483584u) >> 2u;
                                                float2 _7288 = asfloat(uint2(heap_ByteAddressBuffer(_3258).Load<uint>((_7281) * 4), heap_ByteAddressBuffer(_3258).Load<uint>((_7281 + 1u) * 4)));
                                                precise float _7291 = 1.0f - _7288.y;
                                                precise float _7293 = (-0.0f) - _7276.y;
                                                float4 _7323 = heap_Texture2D_float4(min(asuint(asfloat(table_lists.Load<uint>((min((((_160 + 1984u) >> 5u) << 2u), 2147483584u) >> 2u) * 4))), 999999u)).SampleLevel(_51, float2(mad(_7276.x, _7110, _7288.x), mad(_7293, _7109, _7291)), 0.0f);
                                                float _7327 = _7323.z;
                                                precise float _7328 = 1.0000000116860974230803549289703e-07f + asfloat(uint4(_114, _114, _114, heap_ByteAddressBuffer(_3258).Load<uint>(((min((_3260 + 2672u), 2147483584u) >> 2u) + 3u) * 4))).w;
                                                precise float _7329 = 1.0f / _7328;
                                                precise float _7330 = _7323.x - _7111;
                                                precise float _7331 = _7323.y - asfloat(heap_ByteAddressBuffer(_3258).Load<uint>((min((_3260 + 2864u), 2147483584u) >> 2u) * 4));
                                                precise float _7332 = _7330 * _7329;
                                                float _7337 = clamp(((_7330 == 0.0f) || (_7329 == 0.0f)) ? 0.0f : _7332, 0.0f, 1.0f);
                                                precise float _7339 = _7337 * _7327;
                                                float _7343 = ((_7337 == 0.0f) || (_7327 == 0.0f)) ? 0.0f : _7339;
                                                uint _7347 = ((_7111 < _7331) && (_7265 && (_7081 && _4680))) ? 0u : 1065353216u;
                                                uint _17918;
                                                uint _17919;
                                                uint _17920;
                                                uint _17921;
                                                uint _17922;
                                                uint _17923;
                                                uint _17924;
                                                uint _17925;
                                                if ((0.0f < _7343) ? false : true)
                                                {
                                                    _17918 = _7223;
                                                    _17919 = _7243;
                                                    _17920 = _7248;
                                                    _17921 = 0u;
                                                    _17922 = 0u;
                                                    _17923 = 0u;
                                                    _17924 = _7347;
                                                    _17925 = 0u;
                                                }
                                                else
                                                {
                                                    uint _7352 = min((_3260 + 816u), 2147483584u) >> 2u;
                                                    float3 _7362 = asfloat(uint3(heap_ByteAddressBuffer(_3258).Load<uint>((_7352) * 4), heap_ByteAddressBuffer(_3258).Load<uint>((_7352 + 1u) * 4), heap_ByteAddressBuffer(_3258).Load<uint>((_7352 + 2u) * 4)));
                                                    float _7363 = _7362.x;
                                                    float _7364 = _7362.y;
                                                    float _7365 = _7362.z;
                                                    uint _7368 = min((_3260 + 912u), 2147483584u) >> 2u;
                                                    float3 _7378 = asfloat(uint3(heap_ByteAddressBuffer(_3258).Load<uint>((_7368) * 4), heap_ByteAddressBuffer(_3258).Load<uint>((_7368 + 1u) * 4), heap_ByteAddressBuffer(_3258).Load<uint>((_7368 + 2u) * 4)));
                                                    precise float _7382 = _7363 * _7343;
                                                    bool _7384 = _7343 == 0.0f;
                                                    float _7386 = ((_7363 == 0.0f) || _7384) ? 0.0f : _7382;
                                                    uint _7387 = asuint(_7386);
                                                    precise float _7388 = _7364 * _7343;
                                                    float _7391 = ((_7364 == 0.0f) || _7384) ? 0.0f : _7388;
                                                    uint _7392 = asuint(_7391);
                                                    precise float _7393 = _7365 * _7343;
                                                    float _7396 = ((_7365 == 0.0f) || _7384) ? 0.0f : _7393;
                                                    uint _7397 = asuint(_7396);
                                                    float _7410 = (((_7387 | _7392) & 2147483647u) == 0u) ? asfloat(_7387 & _7392) : max(_7386, _7391);
                                                    uint _7412 = asuint(_7410);
                                                    _17918 = asuint(mad(_7378.z, _7343, _7222));
                                                    _17919 = asuint(mad(_7378.y, _7343, _7242));
                                                    _17920 = asuint(mad(_7378.x, _7343, _7247));
                                                    _17921 = _7387;
                                                    _17922 = _7392;
                                                    _17923 = _7397;
                                                    _17924 = _7347;
                                                    _17925 = asuint((((_7412 | _7397) & 2147483647u) == 0u) ? asfloat(_7412 & _7397) : max(_7410, _7396));
                                                }
                                                _7420 = _17918;
                                                _7421 = _17919;
                                                _7422 = _17920;
                                                _7423 = _17921;
                                                _7424 = _17922;
                                                _7425 = _17923;
                                                _7426 = _17924;
                                                _7427 = _17925;
                                            }
                                            precise float _7428 = (-0.0f) - _7125;
                                            precise float _7429 = _7428 * _5244;
                                            precise float _7433 = (((_7428 == 0.0f) || _5248) ? 0.0f : _7429) + 1.0f;
                                            float _7434 = clamp(_7433, 0.0f, 1.0f);
                                            float4 _7440 = heap_Texture2D_float4(_5354).SampleLevel(_55, float2(mad(mad(_5282, _7434, _7110), _5290, 0.5f), mad(mad(_5283, _7434, _7109), _5290, 0.5f)), 0.0f);
                                            float _7442 = _7440.x;
                                            uint _7443 = _5293 >> 2u;
                                            float3 _7453 = asfloat(uint3(heap_ByteAddressBuffer(_3258).Load<uint>((_7443) * 4), heap_ByteAddressBuffer(_3258).Load<uint>((_7443 + 1u) * 4), heap_ByteAddressBuffer(_3258).Load<uint>((_7443 + 2u) * 4)));
                                            float _7455 = _7453.y;
                                            float _7456 = _7453.z;
                                            uint _7457 = _5310 >> 2u;
                                            float3 _7467 = asfloat(uint3(heap_ByteAddressBuffer(_3258).Load<uint>((_7457) * 4), heap_ByteAddressBuffer(_3258).Load<uint>((_7457 + 1u) * 4), heap_ByteAddressBuffer(_3258).Load<uint>((_7457 + 2u) * 4)));
                                            float _7469 = _7467.y;
                                            precise float _7471 = _7125 - _7453.x;
                                            precise float _7472 = _7125 - _7467.x;
                                            precise float _7473 = (-0.0f) - _7471;
                                            precise float _7474 = _7473 * _7455;
                                            precise float _7479 = (((_7473 == 0.0f) || (_7455 == 0.0f)) ? 0.0f : _7474) + 1.0f;
                                            float _7480 = clamp(_7479, 0.0f, 1.0f);
                                            precise float _7481 = (-0.0f) - _7472;
                                            precise float _7482 = _7481 * _7469;
                                            precise float _7487 = (((_7481 == 0.0f) || (_7469 == 0.0f)) ? 0.0f : _7482) + 1.0f;
                                            float _7488 = clamp(_7487, 0.0f, 1.0f);
                                            precise float _7489 = _7480 * _7480;
                                            precise float _7490 = _7489 * _7480;
                                            float _7494 = ((_7489 == 0.0f) || (_7480 == 0.0f)) ? 0.0f : _7490;
                                            precise float _7495 = _7488 * _7488;
                                            precise float _7496 = _7456 * _7494;
                                            precise float _7501 = _7495 * _7488;
                                            float _7506 = mad(_7467.z, ((_7495 == 0.0f) || (_7488 == 0.0f)) ? 0.0f : _7501, ((_7456 == 0.0f) || (_7494 == 0.0f)) ? 0.0f : _7496);
                                            precise float _7507 = _5267 * _7506;
                                            bool _7508 = _7506 == 0.0f;
                                            float _7510 = (_5399 || _7508) ? 0.0f : _7507;
                                            uint _7511 = asuint(_7510);
                                            precise float _7512 = _5268 * _7506;
                                            float _7514 = (_5405 || _7508) ? 0.0f : _7512;
                                            uint _7515 = asuint(_7514);
                                            precise float _7516 = _5269 * _7506;
                                            float _7518 = (_5410 || _7508) ? 0.0f : _7516;
                                            uint _7519 = asuint(_7518);
                                            float _7534 = (((_7511 | _7515) & 2147483647u) == 0u) ? asfloat(_7511 & _7515) : max(_7510, _7514);
                                            uint _7536 = asuint(_7534);
                                            precise float _7548 = ((((_7536 | _7519) & 2147483647u) == 0u) ? asfloat(_7536 & _7519) : max(_7534, _7518)) + asfloat(_7427);
                                            uint _7596;
                                            if (((0.0f < _7442) || (0.0f > _7442)) ? false : true)
                                            {
                                                _7596 = 0u;
                                            }
                                            else
                                            {
                                                precise float _7553 = _7125 - _3300;
                                                precise float _7554 = _7553 * _3302;
                                                float4 _7575 = asfloat(uint4(_114, _114, _114, heap_ByteAddressBuffer(_3258).Load<uint>(((min((_3260 + 2704u), 2147483584u) >> 2u) + 3u) * 4)));
                                                float _7576 = _7575.w;
                                                precise float _7577 = (-0.0500000007450580596923828125f) + asfloat(uint4(_114, _114, _114, heap_ByteAddressBuffer(_3258).Load<uint>(((min((_3260 + 2096u), 2147483584u) >> 2u) + 3u) * 4))).w;
                                                precise float _7578 = clamp(((_7553 == 0.0f) || _4391) ? 0.0f : _7554, 0.0f, 1.0f) - _7577;
                                                precise float _7579 = (-0.0f) - _7578;
                                                precise float _7580 = 20.0f * _7579;
                                                precise float _7583 = ((_7579 == 0.0f) ? 0.0f : _7580) + 1.0f;
                                                float _7584 = clamp(_7583, 0.0f, 1.0f);
                                                precise float _7585 = _7584 * _7442;
                                                float _7589 = ((_7584 == 0.0f) || (_7442 == 0.0f)) ? 0.0f : _7585;
                                                precise float _7590 = _7576 * _7589;
                                                _7596 = asuint(((_7576 == 0.0f) || (_7589 == 0.0f)) ? 0.0f : _7590);
                                            }
                                            float _7597 = asfloat(_7596);
                                            precise float _7598 = _5544 * _7597;
                                            bool _7599 = _7597 == 0.0f;
                                            float _7601 = (_5579 || _7599) ? 0.0f : _7598;
                                            uint _7602 = asuint(_7601);
                                            precise float _7603 = _5543 * _7597;
                                            float _7605 = (_5574 || _7599) ? 0.0f : _7603;
                                            uint _7606 = asuint(_7605);
                                            precise float _7607 = _5542 * _7597;
                                            float _7609 = (_5568 || _7599) ? 0.0f : _7607;
                                            uint _7610 = asuint(_7609);
                                            precise float _7611 = _3244 + _7110;
                                            precise float _7612 = _3245 + _7109;
                                            precise float _7613 = _3246 + _7111;
                                            uint _7615 = asuint(mad(_5561, _7597, mad(_5340, _7506, asfloat(_7420))));
                                            float _7622 = (((_7610 | _7606) & 2147483647u) == 0u) ? asfloat(_7610 & _7606) : max(_7609, _7605);
                                            uint _7624 = asuint(_7622);
                                            uint _7632 = asuint(mad(_5560, _7597, mad(_5339, _7506, asfloat(_7421))));
                                            precise float _7633 = _7612 * _5565;
                                            precise float _7637 = _7611 * _5565;
                                            bool _7638 = _7611 == 0.0f;
                                            precise float _7641 = _7613 * _5565;
                                            precise float _7645 = _7548 + ((((_7624 | _7602) & 2147483647u) == 0u) ? asfloat(_7624 & _7602) : max(_7622, _7601));
                                            uint _7647 = asuint(mad(_5559, _7597, mad(_5338, _7506, asfloat(_7422))));
                                            float _7649 = clamp(mad(((_7612 == 0.0f) || _5610) ? 0.0f : _7633, 0.5f, 0.5f), 0.0f, 1.0f);
                                            float _7651 = clamp(mad((_7638 || _5610) ? 0.0f : _7637, 0.5f, 0.5f), 0.0f, 1.0f);
                                            float _7653 = clamp(mad(((_7613 == 0.0f) || _5610) ? 0.0f : _7641, 0.5f, 0.5f), 0.0f, 1.0f);
                                            precise float _7654 = _7645 + _7238;
                                            uint _7655 = asuint(_7654);
                                            uint _7660 = asuint(mad(_5544, _7597, mad(_5269, _7506, asfloat(_7425))));
                                            uint _7662 = asuint(mad(_5543, _7597, mad(_5268, _7506, asfloat(_7424))));
                                            uint _7664 = asuint(mad(_5542, _7597, mad(_5267, _7506, asfloat(_7423))));
                                            uint _7666 = asuint(mad(_5006, _7645, (_5073 || (_7238 == 0.0f)) ? 0.0f : _7261));
                                            uint _8207;
                                            uint _8208;
                                            uint _8209;
                                            uint _8210;
                                            uint _8211;
                                            uint _8212;
                                            uint _8213;
                                            uint _8214;
                                            uint _8215;
                                            uint _8216;
                                            uint _8217;
                                            uint _8218;
                                            uint _8219;
                                            bool _17754;
                                            bool _17990;
                                            if ((0.0f < _7653) ? ((0.0f < _7651) ? ((0.0f < _7649) ? false : true) : true) : true)
                                            {
                                                _8207 = _7615;
                                                _8208 = _7632;
                                                _8209 = _7647;
                                                _8210 = _7664;
                                                _8211 = _7662;
                                                _8212 = _7660;
                                                _8213 = _7208;
                                                _8214 = _7213;
                                                _8215 = _7218;
                                                _8216 = _7666;
                                                _8217 = _7655;
                                                _8218 = _7655;
                                                _8219 = 0u;
                                                _17990 = _17986;
                                                _17754 = true;
                                            }
                                            else
                                            {
                                                uint _17893;
                                                uint _17895;
                                                uint _17897;
                                                uint _17899;
                                                uint _17901;
                                                uint _17903;
                                                uint _17905;
                                                uint _17907;
                                                uint _17909;
                                                uint _17911;
                                                uint _17913;
                                                uint _17915;
                                                uint _17917;
                                                bool _17989;
                                                bool _18013;
                                                if ((1.0f > _7653) ? ((1.0f > _7649) ? ((1.0f > _7651) ? false : true) : true) : true)
                                                {
                                                    _17893 = _7615;
                                                    _17895 = _7632;
                                                    _17897 = _7647;
                                                    _17899 = _7664;
                                                    _17901 = _7662;
                                                    _17903 = _7660;
                                                    _17905 = _7208;
                                                    _17907 = _7213;
                                                    _17909 = _7218;
                                                    _17911 = _7666;
                                                    _17913 = _7655;
                                                    _17915 = _7655;
                                                    _17917 = 0u;
                                                    _17989 = _17986;
                                                    _18013 = true;
                                                }
                                                else
                                                {
                                                    precise float _7676 = _5526 * _7651;
                                                    bool _7677 = _5526 == 0.0f;
                                                    precise float _7681 = _5526 * _7649;
                                                    precise float _7685 = _5526 * _7653;
                                                    precise float _7689 = _5526 + (-1.0f);
                                                    uint _7690 = asuint(_7689);
                                                    float _7694 = float(uint((_7677 || (_7651 == 0.0f)) ? 0.0f : _7676));
                                                    float _7696 = float(uint((_7677 || (_7649 == 0.0f)) ? 0.0f : _7681));
                                                    float _7698 = float(uint((_7677 || (_7653 == 0.0f)) ? 0.0f : _7685));
                                                    uint _7701 = _7690 | asuint(_7694);
                                                    uint _7707 = _7690 | asuint(_7696);
                                                    uint _7713 = _7690 | asuint(_7698);
                                                    precise float _7718 = (((_7713 & 2147483647u) == 0u) ? asfloat(_7713) : min(_7689, _7698)) * 2.0f;
                                                    uint _7719 = uint(((_7701 & 2147483647u) == 0u) ? asfloat(_7701) : min(_7689, _7694));
                                                    uint _7720 = uint(((_7707 & 2147483647u) == 0u) ? asfloat(_7707) : min(_7689, _7696));
                                                    uint _7721 = uint(_7718);
                                                    uint _7725;
                                                    uint _7727;
                                                    uint _7729;
                                                    uint _7731;
                                                    uint _7733;
                                                    uint _7735;
                                                    uint _7737;
                                                    uint _7739;
                                                    uint _7741;
                                                    uint _7743;
                                                    uint _7745;
                                                    uint _7747;
                                                    uint _7749;
                                                    bool _17756;
                                                    uint _17770;
                                                    uint _17772;
                                                    uint _17774;
                                                    uint _17776;
                                                    uint _17778;
                                                    uint _17780;
                                                    uint _17782;
                                                    uint _17784;
                                                    uint _17786;
                                                    uint _17788;
                                                    uint _17790;
                                                    uint _17792;
                                                    uint _17794;
                                                    bool _17988;
                                                    uint _7722 = 0u;
                                                    uint _7724 = _7615;
                                                    uint _7726 = _7632;
                                                    uint _7728 = _7647;
                                                    uint _7730 = _7664;
                                                    uint _7732 = _7662;
                                                    uint _7734 = _7660;
                                                    uint _7736 = _7208;
                                                    uint _7738 = _7213;
                                                    uint _7740 = _7218;
                                                    uint _7742 = _7666;
                                                    uint _7744 = _7655;
                                                    uint _7746 = _7655;
                                                    uint _7748 = 0u;
                                                    uint _7766;
                                                    bool _7767;
                                                    for (;;)
                                                    {
                                                        _7766 = WaveActiveBitOr(asuint(heap_Texture3D_float4(min(asuint(asfloat(table_lists.Load<uint>((min((((_160 + 2688u) >> 5u) << 2u), 2147483584u) >> 2u) * 4))), 999999u)).Load(int4(uint3(_7719, _7720, _7722 + _7721), 0u)).x));
                                                        _7767 = _7766 == 0u;
                                                        if (_7767)
                                                        {
                                                            _7725 = _7724;
                                                            _7727 = _7726;
                                                            _7729 = _7728;
                                                            _7731 = _7730;
                                                            _7733 = _7732;
                                                            _7735 = _7734;
                                                            _7737 = _7736;
                                                            _7739 = _7738;
                                                            _7741 = _7740;
                                                            _7743 = _7742;
                                                            _7745 = _7744;
                                                            _7747 = _7746;
                                                            _7749 = _7748;
                                                        }
                                                        else
                                                        {
                                                            uint _7771;
                                                            uint _7773;
                                                            uint _7775;
                                                            uint _7789;
                                                            uint _7791;
                                                            uint _7793;
                                                            uint _7795;
                                                            uint _7797;
                                                            uint _7777;
                                                            uint _7779;
                                                            uint _7781;
                                                            uint _7783;
                                                            uint _7785;
                                                            uint _7787;
                                                            bool _17758;
                                                            bool _17987;
                                                            uint _7768 = 0u;
                                                            uint _7770 = _7724;
                                                            uint _7772 = _7726;
                                                            uint _7774 = _7728;
                                                            uint _7776 = _7730;
                                                            uint _7778 = _7732;
                                                            uint _7780 = _7734;
                                                            uint _7782 = _7736;
                                                            uint _7784 = _7738;
                                                            uint _7786 = _7740;
                                                            uint _7788 = _7742;
                                                            uint _7790 = _7744;
                                                            uint _7792 = _7746;
                                                            uint _7794 = _7748;
                                                            uint _7796 = _7766;
                                                            uint _7798;
                                                            uint _7804;
                                                            uint _7807;
                                                            float _7821;
                                                            float _7822;
                                                            float _7823;
                                                            uint _7857;
                                                            bool _7994;
                                                            float _8010;
                                                            float _8018;
                                                            float _8025;
                                                            for (;;)
                                                            {
                                                                _7798 = WaveReadLaneFirst(_7796);
                                                                uint _7800 = firstbitlow(_7798);
                                                                uint _7801 = _7800 + (_7722 << 5u);
                                                                _7804 = _7801 * 9u;
                                                                _7807 = 1u << ((_7800 & 31u) & 31u);
                                                                float4 _7820 = heap_Buffer_float4(min(asuint(asfloat(table_lists.Load<uint>((min((((_160 + 576u) >> 5u) << 2u), 2147483584u) >> 2u) * 4))), 999999u)).Load(min(((_7801 << 1u) | 1u), 134217727u));
                                                                _7821 = _7820.x;
                                                                _7822 = _7820.y;
                                                                _7823 = _7820.z;
                                                                uint _7825 = (_7804 + 1443u) << 4u;
                                                                _7857 = asuint(asfloat(heap_ByteAddressBuffer(_5510).Load<uint>((min((_5512 + ((_7825 + 28u) & 4294967292u)), 2147483584u) >> 2u) * 4)));
                                                                uint _7859 = (_7804 + 1448u) << 4u;
                                                                float _7866 = asfloat(heap_ByteAddressBuffer(_5510).Load<uint>((min((_5512 + (_7859 & 4294967292u)), 2147483584u) >> 2u) * 4));
                                                                float _7874 = asfloat(heap_ByteAddressBuffer(_5510).Load<uint>((min((_5512 + ((_7859 + 4u) & 4294967292u)), 2147483584u) >> 2u) * 4));
                                                                float _7882 = asfloat(heap_ByteAddressBuffer(_5510).Load<uint>((min((_5512 + ((_7859 + 8u) & 4294967292u)), 2147483584u) >> 2u) * 4));
                                                                float _7954 = asfloat(heap_ByteAddressBuffer(_5510).Load<uint>((min((_5512 + ((_7859 + 56u) & 4294967292u)), 2147483584u) >> 2u) * 4));
                                                                precise float _7964 = _7611 - asfloat(heap_ByteAddressBuffer(_5510).Load<uint>((min((_5512 + (_7825 & 4294967292u)), 2147483584u) >> 2u) * 4));
                                                                precise float _7965 = _7612 - asfloat(heap_ByteAddressBuffer(_5510).Load<uint>((min((_5512 + ((_7825 + 4u) & 4294967292u)), 2147483584u) >> 2u) * 4));
                                                                precise float _7966 = _7613 - asfloat(heap_ByteAddressBuffer(_5510).Load<uint>((min((_5512 + ((_7825 + 8u) & 4294967292u)), 2147483584u) >> 2u) * 4));
                                                                precise float _7967 = _7882 * _7964;
                                                                bool _7969 = _7964 == 0.0f;
                                                                precise float _7972 = _7874 * _7964;
                                                                precise float _7979 = _7866 * _7964;
                                                                float _7988 = mad(asfloat(heap_ByteAddressBuffer(_5510).Load<uint>((min((_5512 + ((_7859 + 40u) & 4294967292u)), 2147483584u) >> 2u) * 4)), _7966, mad(asfloat(heap_ByteAddressBuffer(_5510).Load<uint>((min((_5512 + ((_7859 + 24u) & 4294967292u)), 2147483584u) >> 2u) * 4)), _7965, ((_7882 == 0.0f) || _7969) ? 0.0f : _7967));
                                                                float _7989 = mad(asfloat(heap_ByteAddressBuffer(_5510).Load<uint>((min((_5512 + ((_7859 + 36u) & 4294967292u)), 2147483584u) >> 2u) * 4)), _7966, mad(asfloat(heap_ByteAddressBuffer(_5510).Load<uint>((min((_5512 + ((_7859 + 20u) & 4294967292u)), 2147483584u) >> 2u) * 4)), _7965, ((_7874 == 0.0f) || _7969) ? 0.0f : _7972));
                                                                float _7990 = asfloat(((_7954 < 0.0f) || (_7954 > 0.0f)) ? asuint(_7954) : 953267991u);
                                                                precise float _7991 = _7990 + _7990;
                                                                _7994 = ((_7857 >> 2u) & 1u) != 1u;
                                                                float _7995 = mad(asfloat(heap_ByteAddressBuffer(_5510).Load<uint>((min((_5512 + ((_7859 + 32u) & 4294967292u)), 2147483584u) >> 2u) * 4)), _7966, mad(asfloat(heap_ByteAddressBuffer(_5510).Load<uint>((min((_5512 + ((_7859 + 16u) & 4294967292u)), 2147483584u) >> 2u) * 4)), _7965, ((_7866 == 0.0f) || _7969) ? 0.0f : _7979));
                                                                precise float _7996 = (-0.0f) - _7954;
                                                                float _7997 = mad(_7996, _7989, mad(asfloat(heap_ByteAddressBuffer(_5510).Load<uint>((min((_5512 + ((_7859 + 52u) & 4294967292u)), 2147483584u) >> 2u) * 4)), _7988, 1.0f));
                                                                precise float _7998 = 4.0f * _7989;
                                                                precise float _8001 = _7997 * _7997;
                                                                precise float _8004 = 1.0f / _7991;
                                                                precise float _8005 = sqrt(mad(_7990, (_7989 == 0.0f) ? 0.0f : _7998, _8001)) - _7997;
                                                                precise float _8006 = _8005 * _8004;
                                                                _8010 = ((_8005 == 0.0f) || (_8004 == 0.0f)) ? 0.0f : _8006;
                                                                precise float _8013 = 1.0f / mad(_8010, _7954, 1.0f);
                                                                precise float _8014 = _7988 * _8013;
                                                                _8018 = ((_7988 == 0.0f) || (_8013 == 0.0f)) ? 0.0f : _8014;
                                                                precise float _8020 = 1.0f / mad(asfloat(heap_ByteAddressBuffer(_5510).Load<uint>((min((_5512 + ((_7859 + 48u) & 4294967292u)), 2147483584u) >> 2u) * 4)), _8018, mad(_8010, asfloat(heap_ByteAddressBuffer(_5510).Load<uint>((min((_5512 + ((_7859 + 60u) & 4294967292u)), 2147483584u) >> 2u) * 4)), 1.0f));
                                                                precise float _8021 = _7995 * _8020;
                                                                _8025 = ((_7995 == 0.0f) || (_8020 == 0.0f)) ? 0.0f : _8021;
                                                                uint _8041;
                                                                uint _8042;
                                                                uint _8043;
                                                                if (_7994)
                                                                {
                                                                    precise float _8035 = _8010 * _8010;
                                                                    uint _8040 = (1.0f > sqrt(mad(_8025, _8025, mad(_8018, _8018, _8035)))) ? 1065353216u : 0u;
                                                                    _8041 = _8040;
                                                                    _8042 = _8040;
                                                                    _8043 = _8040;
                                                                }
                                                                else
                                                                {
                                                                    _8041 = (abs(_8018) < 1.0f) ? 1065353216u : 0u;
                                                                    _8042 = (abs(_8010) < 1.0f) ? 1065353216u : 0u;
                                                                    _8043 = (abs(_8025) < 1.0f) ? 1065353216u : 0u;
                                                                }
                                                                float _8045 = asfloat(_8043);
                                                                precise float _8046 = 0.0039215688593685626983642578125f * _8045;
                                                                float _8048 = (_8045 == 0.0f) ? 0.0f : _8046;
                                                                float _8051 = asfloat(_8042);
                                                                precise float _8052 = _8048 * _8051;
                                                                float _8056 = ((_8048 == 0.0f) || (_8051 == 0.0f)) ? 0.0f : _8052;
                                                                float _8057 = asfloat(_8041);
                                                                precise float _8058 = _8056 * _8057;
                                                                float _8062 = ((_8056 == 0.0f) || (_8057 == 0.0f)) ? 0.0f : _8058;
                                                                float _8077 = float(asuint(asfloat(heap_ByteAddressBuffer(_5510).Load<uint>((min((_5512 + ((((_7804 + 1447u) << 4u) | 12u) & 4294967292u)), 2147483584u) >> 2u) * 4))) & 255u);
                                                                _7797 = _7807 ^ _7798;
                                                                precise float _8079 = _8077 * _8062;
                                                                float _8083 = ((_8077 == 0.0f) || (_8062 == 0.0f)) ? 0.0f : _8079;
                                                                precise float _8084 = _7821 * _8083;
                                                                bool _8086 = _8083 == 0.0f;
                                                                float _8088 = ((_7821 == 0.0f) || _8086) ? 0.0f : _8084;
                                                                precise float _8090 = _7822 * _8083;
                                                                float _8093 = ((_7822 == 0.0f) || _8086) ? 0.0f : _8090;
                                                                precise float _8095 = _7823 * _8083;
                                                                float _8098 = ((_7823 == 0.0f) || _8086) ? 0.0f : _8095;
                                                                uint _8172;
                                                                uint _8173;
                                                                uint _8174;
                                                                uint _8175;
                                                                uint _8176;
                                                                uint _8177;
                                                                if ((_7857 & 3u) == 0u)
                                                                {
                                                                    _7777 = _7776;
                                                                    _7779 = _7778;
                                                                    _7781 = _7780;
                                                                    _7783 = _7782;
                                                                    _7785 = _7784;
                                                                    _7787 = _7786;
                                                                    _8172 = asuint(_8088);
                                                                    _8173 = asuint(_8093);
                                                                    _8174 = asuint(_8098);
                                                                    _8175 = 0u;
                                                                    _8176 = 0u;
                                                                    _8177 = 0u;
                                                                }
                                                                else
                                                                {
                                                                    precise float _8100 = 1.0f - _8083;
                                                                    precise float _8102 = _8088 - asfloat(_7774);
                                                                    precise float _8104 = _8093 - asfloat(_7772);
                                                                    precise float _8106 = _8098 - asfloat(_7770);
                                                                    precise float _8108 = 0.0f - asfloat(_7792);
                                                                    precise float _8110 = 0.0f - asfloat(_7788);
                                                                    precise float _8112 = 0.0f - asfloat(_7790);
                                                                    precise float _8113 = (-0.0f) - _8083;
                                                                    float _8114 = asfloat(_7776);
                                                                    float _8117 = asfloat(_7778);
                                                                    float _8120 = asfloat(_7780);
                                                                    float _8123 = asfloat(_7786);
                                                                    precise float _8124 = _8100 * _8123;
                                                                    bool _8125 = _8100 == 0.0f;
                                                                    float _8130 = asfloat(_7784);
                                                                    precise float _8131 = _8100 * _8130;
                                                                    float _8136 = asfloat(_7782);
                                                                    precise float _8137 = _8100 * _8136;
                                                                    precise float _8142 = _8102 * _8083;
                                                                    precise float _8147 = _8104 * _8083;
                                                                    precise float _8152 = _8106 * _8083;
                                                                    precise float _8157 = _8108 * _8083;
                                                                    precise float _8162 = _8110 * _8083;
                                                                    precise float _8167 = _8112 * _8083;
                                                                    _7777 = asuint(mad(_8113, _8114, _8114));
                                                                    _7779 = asuint(mad(_8113, _8117, _8117));
                                                                    _7781 = asuint(mad(_8113, _8120, _8120));
                                                                    _7783 = asuint((_8125 || (_8136 == 0.0f)) ? 0.0f : _8137);
                                                                    _7785 = asuint((_8125 || (_8130 == 0.0f)) ? 0.0f : _8131);
                                                                    _7787 = asuint((_8125 || (_8123 == 0.0f)) ? 0.0f : _8124);
                                                                    _8172 = asuint(((_8102 == 0.0f) || _8086) ? 0.0f : _8142);
                                                                    _8173 = asuint(((_8104 == 0.0f) || _8086) ? 0.0f : _8147);
                                                                    _8174 = asuint(((_8106 == 0.0f) || _8086) ? 0.0f : _8152);
                                                                    _8175 = asuint(((_8112 == 0.0f) || _8086) ? 0.0f : _8167);
                                                                    _8176 = asuint(((_8108 == 0.0f) || _8086) ? 0.0f : _8157);
                                                                    _8177 = asuint(((_8110 == 0.0f) || _8086) ? 0.0f : _8162);
                                                                }
                                                                float _8178 = asfloat(_7794);
                                                                precise float _8179 = (-1.0f) + _8178;
                                                                precise float _8180 = 1.0f - _8178;
                                                                precise float _8183 = asfloat(_7792) + asfloat(_8176);
                                                                _7793 = asuint(_8183);
                                                                precise float _8186 = asfloat(_7788) + asfloat(_8177);
                                                                _7789 = asuint(_8186);
                                                                precise float _8189 = asfloat(_7770) + asfloat(_8174);
                                                                _7771 = asuint(_8189);
                                                                precise float _8190 = 0.0322580635547637939453125f * _8179;
                                                                precise float _8195 = asfloat(_7772) + asfloat(_8173);
                                                                _7773 = asuint(_8195);
                                                                precise float _8198 = asfloat(_7774) + asfloat(_8172);
                                                                _7775 = asuint(_8198);
                                                                precise float _8201 = asfloat(_8175) + asfloat(_7790);
                                                                _7791 = asuint(_8201);
                                                                _7795 = asuint(mad(mad(float(((_7857 >> 8u) & 31u) & 255u), (_8179 == 0.0f) ? 0.0f : _8190, _8180), _8083, _8178));
                                                                if (_7798 == _7807)
                                                                {
                                                                    _17987 = false;
                                                                    _17758 = false;
                                                                    break;
                                                                }
                                                                else
                                                                {
                                                                    uint _7769 = _7768 + 1u;
                                                                    if (_7769 < 4096u)
                                                                    {
                                                                        _7768 = _7769;
                                                                        _7770 = _7771;
                                                                        _7772 = _7773;
                                                                        _7774 = _7775;
                                                                        _7776 = _7777;
                                                                        _7778 = _7779;
                                                                        _7780 = _7781;
                                                                        _7782 = _7783;
                                                                        _7784 = _7785;
                                                                        _7786 = _7787;
                                                                        _7788 = _7789;
                                                                        _7790 = _7791;
                                                                        _7792 = _7793;
                                                                        _7794 = _7795;
                                                                        _7796 = _7797;
                                                                        continue;
                                                                    }
                                                                    else
                                                                    {
                                                                        _17987 = true;
                                                                        _17758 = true;
                                                                        break;
                                                                    }
                                                                }
                                                            }
                                                            if (_17758)
                                                            {
                                                                _17988 = _17987;
                                                                _17756 = false;
                                                                _17770 = _114;
                                                                _17772 = _114;
                                                                _17774 = _114;
                                                                _17776 = _114;
                                                                _17778 = _114;
                                                                _17780 = _114;
                                                                _17782 = _114;
                                                                _17784 = _114;
                                                                _17786 = _114;
                                                                _17788 = _114;
                                                                _17790 = _114;
                                                                _17792 = _114;
                                                                _17794 = _114;
                                                                break;
                                                            }
                                                            _7725 = _7771;
                                                            _7727 = _7773;
                                                            _7729 = _7775;
                                                            _7731 = _7777;
                                                            _7733 = _7779;
                                                            _7735 = _7781;
                                                            _7737 = _7783;
                                                            _7739 = _7785;
                                                            _7741 = _7787;
                                                            _7743 = _7789;
                                                            _7745 = _7791;
                                                            _7747 = _7793;
                                                            _7749 = _7795;
                                                        }
                                                        uint _7723 = _7722 + 1u;
                                                        if (_7723 == 2u)
                                                        {
                                                            _17988 = _17986;
                                                            _17756 = true;
                                                            _17770 = _7725;
                                                            _17772 = _7727;
                                                            _17774 = _7729;
                                                            _17776 = _7731;
                                                            _17778 = _7733;
                                                            _17780 = _7735;
                                                            _17782 = _7737;
                                                            _17784 = _7739;
                                                            _17786 = _7741;
                                                            _17788 = _7743;
                                                            _17790 = _7745;
                                                            _17792 = _7747;
                                                            _17794 = _7749;
                                                            break;
                                                        }
                                                        else
                                                        {
                                                            _7722 = _7723;
                                                            _7724 = _7725;
                                                            _7726 = _7727;
                                                            _7728 = _7729;
                                                            _7730 = _7731;
                                                            _7732 = _7733;
                                                            _7734 = _7735;
                                                            _7736 = _7737;
                                                            _7738 = _7739;
                                                            _7740 = _7741;
                                                            _7742 = _7743;
                                                            _7744 = _7745;
                                                            _7746 = _7747;
                                                            _7748 = _7749;
                                                            continue;
                                                        }
                                                    }
                                                    uint _17892;
                                                    uint _17894;
                                                    uint _17896;
                                                    uint _17898;
                                                    uint _17900;
                                                    uint _17902;
                                                    uint _17904;
                                                    uint _17906;
                                                    uint _17908;
                                                    uint _17910;
                                                    uint _17912;
                                                    uint _17914;
                                                    uint _17916;
                                                    bool _18012;
                                                    if (_17756)
                                                    {
                                                        _17892 = _17770;
                                                        _17894 = _17772;
                                                        _17896 = _17774;
                                                        _17898 = _17776;
                                                        _17900 = _17778;
                                                        _17902 = _17780;
                                                        _17904 = _17782;
                                                        _17906 = _17784;
                                                        _17908 = _17786;
                                                        _17910 = _17788;
                                                        _17912 = _17790;
                                                        _17914 = _17792;
                                                        _17916 = _17794;
                                                        _18012 = true;
                                                    }
                                                    else
                                                    {
                                                        _17892 = _114;
                                                        _17894 = _114;
                                                        _17896 = _114;
                                                        _17898 = _114;
                                                        _17900 = _114;
                                                        _17902 = _114;
                                                        _17904 = _114;
                                                        _17906 = _114;
                                                        _17908 = _114;
                                                        _17910 = _114;
                                                        _17912 = _114;
                                                        _17914 = _114;
                                                        _17916 = _114;
                                                        _18012 = false;
                                                    }
                                                    _17893 = _17892;
                                                    _17895 = _17894;
                                                    _17897 = _17896;
                                                    _17899 = _17898;
                                                    _17901 = _17900;
                                                    _17903 = _17902;
                                                    _17905 = _17904;
                                                    _17907 = _17906;
                                                    _17909 = _17908;
                                                    _17911 = _17910;
                                                    _17913 = _17912;
                                                    _17915 = _17914;
                                                    _17917 = _17916;
                                                    _17989 = _17988;
                                                    _18013 = _18012;
                                                }
                                                _8207 = _17893;
                                                _8208 = _17895;
                                                _8209 = _17897;
                                                _8210 = _17899;
                                                _8211 = _17901;
                                                _8212 = _17903;
                                                _8213 = _17905;
                                                _8214 = _17907;
                                                _8215 = _17909;
                                                _8216 = _17911;
                                                _8217 = _17913;
                                                _8218 = _17915;
                                                _8219 = _17917;
                                                _17990 = _17989;
                                                _17754 = _18013;
                                            }
                                            uint _17886;
                                            uint _17887;
                                            uint _17888;
                                            uint _17889;
                                            uint _17890;
                                            uint _17891;
                                            bool _18011;
                                            if (_17754)
                                            {
                                                bool _8221 = 0.0f == asfloat(_8219);
                                                uint _8963;
                                                uint _8964;
                                                uint _8965;
                                                if (_8221 ? false : true)
                                                {
                                                    _8963 = 0u;
                                                    _8964 = 0u;
                                                    _8965 = 0u;
                                                }
                                                else
                                                {
                                                    float _8223 = asfloat(_8217);
                                                    precise float _8224 = 1.0f / _8223;
                                                    float _8226 = asfloat(_8218);
                                                    precise float _8227 = _8224 * _8226;
                                                    bool _8228 = _8224 == 0.0f;
                                                    uint _8241 = asuint(asfloat(table_lists.Load<uint>((min((((_83 + 480u) >> 5u) << 2u), 2147483584u) >> 2u) * 4)));
                                                    bool _8243 = (_8241 >> 31u) != 0u;
                                                    uint _8244 = min((_8243 ? 606783u : _8241), 999999u);
                                                    uint _8246 = _8243 ? (_8241 << 4u) : 0u;
                                                    uint _8251 = min((_8246 + 528u), 2147483584u) >> 2u;
                                                    float4 _8264 = asfloat(uint4(heap_ByteAddressBuffer(_8244).Load<uint>((_8251) * 4), heap_ByteAddressBuffer(_8244).Load<uint>((_8251 + 1u) * 4), heap_ByteAddressBuffer(_8244).Load<uint>((_8251 + 2u) * 4), heap_ByteAddressBuffer(_8244).Load<uint>((_8251 + 3u) * 4)));
                                                    float _8265 = _8264.x;
                                                    uint _8271 = min((_8246 + 544u), 2147483584u) >> 2u;
                                                    float4 _8284 = asfloat(uint4(heap_ByteAddressBuffer(_8244).Load<uint>((_8271) * 4), heap_ByteAddressBuffer(_8244).Load<uint>((_8271 + 1u) * 4), heap_ByteAddressBuffer(_8244).Load<uint>((_8271 + 2u) * 4), heap_ByteAddressBuffer(_8244).Load<uint>((_8271 + 3u) * 4)));
                                                    float _8285 = _8284.x;
                                                    uint _8291 = min((_8246 + 560u), 2147483584u) >> 2u;
                                                    float4 _8304 = asfloat(uint4(heap_ByteAddressBuffer(_8244).Load<uint>((_8291) * 4), heap_ByteAddressBuffer(_8244).Load<uint>((_8291 + 1u) * 4), heap_ByteAddressBuffer(_8244).Load<uint>((_8291 + 2u) * 4), heap_ByteAddressBuffer(_8244).Load<uint>((_8291 + 3u) * 4)));
                                                    float _8305 = _8304.x;
                                                    precise float _8309 = _8265 * _7611;
                                                    precise float _8313 = _8285 * _7611;
                                                    precise float _8317 = _8305 * _7611;
                                                    precise float _8327 = _8264.w + mad(_8264.z, _7613, mad(_8264.y, _7612, ((_8265 == 0.0f) || _7638) ? 0.0f : _8309));
                                                    precise float _8329 = _8284.w + mad(_8284.z, _7613, mad(_8284.y, _7612, ((_8285 == 0.0f) || _7638) ? 0.0f : _8313));
                                                    float _8331 = asfloat(_8216);
                                                    precise float _8332 = _8224 * _8331;
                                                    uint _8336 = asuint((_8228 || (_8331 == 0.0f)) ? 0.0f : _8332);
                                                    float _8337 = mad(_8327, 2.0f, -1.0f);
                                                    uint _8338 = asuint(_8337);
                                                    float _8339 = mad(_8329, 2.0f, -1.0f);
                                                    bool _8342 = _8221 && (_7081 && _4680);
                                                    bool _8343 = (0.0f < _8223) && _8342;
                                                    uint _8345 = _8343 ? asuint((_8228 || (_8226 == 0.0f)) ? 0.0f : _8227) : 1065353216u;
                                                    precise float _8346 = _8304.w + mad(_8304.z, _7613, mad(_8304.y, _7612, ((_8305 == 0.0f) || _7638) ? 0.0f : _8317));
                                                    bool _8348 = abs(_8337) > 1.0f;
                                                    bool _8350 = abs(_8339) > 1.0f;
                                                    uint _8351 = 2147483647u & _8338;
                                                    uint _8352 = 2147483647u & asuint(_8339);
                                                    bool _8354 = _8350 ? _4396 : (_8348 && _4396);
                                                    uint _8355 = _8354 ? 0u : asuint(_8329);
                                                    uint _8356 = _8354 ? 1065353216u : asuint(_8327);
                                                    uint _8397;
                                                    uint _8398;
                                                    uint _8399;
                                                    uint _8400;
                                                    if (_8350 || _8348)
                                                    {
                                                        _8397 = _8356;
                                                        _8398 = _8355;
                                                        _8399 = _8354 ? 0u : _8336;
                                                        _8400 = _8354 ? 0u : _8338;
                                                    }
                                                    else
                                                    {
                                                        float4 _8374 = heap_Texture2D_float4(min(asuint(asfloat(table_lists.Load<uint>((min((((_160 + 2848u) >> 5u) << 2u), 2147483584u) >> 2u) * 4))), 999999u)).SampleLevel(_54, float2(asfloat(_8356), asfloat(_8355)), 1.0f);
                                                        precise float _8391 = (-0.89999997615814208984375f) + ((((_8351 | _8352) & 2147483647u) == 0u) ? asfloat(_8351 & _8352) : max(asfloat(_8351), asfloat(_8352)));
                                                        precise float _8392 = 10.0f * _8391;
                                                        _8397 = asuint(clamp((_8391 == 0.0f) ? 0.0f : _8392, 0.0f, 1.0f));
                                                        _8398 = asuint(_8374.x);
                                                        _8399 = asuint(_8374.y);
                                                        _8400 = asuint(_8374.z);
                                                    }
                                                    precise float _8401 = 0.00012500000593718141317367553710938f * _7111;
                                                    bool _8402 = _7111 == 0.0f;
                                                    precise float _8406 = (-0.0f) - asfloat(_8398);
                                                    float _8407 = mad(asfloat(_8399), _8346, _8406);
                                                    float _8409 = log2(_8402 ? 0.0f : _8401);
                                                    precise float _8410 = _4793 + _4793;
                                                    float _8411 = asfloat(_8210);
                                                    float _8412 = asfloat(_8211);
                                                    float _8413 = asfloat(_8212);
                                                    float _8420 = (((_8210 | _8211) & 2147483647u) == 0u) ? asfloat(_8210 & _8211) : max(_8411, _8412);
                                                    uint _8422 = asuint(_8420);
                                                    float _8432 = ((asuint(_8407) & 2147483647u) == 0u) ? 0.0f : max(0.0f, _8407);
                                                    uint _8436 = _8400 | asuint(_8432);
                                                    float _8440 = ((_8436 & 2147483647u) == 0u) ? asfloat(_8436) : min(asfloat(_8400), _8432);
                                                    precise float _8441 = 0.25f * _8409;
                                                    float4 _8451 = asfloat(uint4(_114, _114, _114, heap_ByteAddressBuffer(_3258).Load<uint>(((min((_3260 + 2144u), 2147483584u) >> 2u) + 3u) * 4)));
                                                    float _8452 = _8451.w;
                                                    float3 _8469 = asfloat(uint3(_114, _114, heap_ByteAddressBuffer(_3258).Load<uint>(((min((_3260 + 2576u), 2147483584u) >> 2u) + 2u) * 4)));
                                                    float _8470 = _8469.z;
                                                    float4 _8478 = asfloat(uint4(_114, _114, _114, heap_ByteAddressBuffer(_3258).Load<uint>(((min((_3260 + 2592u), 2147483584u) >> 2u) + 3u) * 4)));
                                                    float _8479 = _8478.w;
                                                    uint _8480 = 1996u + _968;
                                                    uint _8488 = 2000u + _968;
                                                    uint _8496 = 2004u + _968;
                                                    float _8503 = asfloat(heap_ByteAddressBuffer(_956).Load<uint>((min(((_8496 < _968) ? 2004u : _8496), 2147483584u) >> 2u) * 4));
                                                    uint _8507 = min((_3260 + 1088u), 2147483584u) >> 2u;
                                                    float3 _8515 = asfloat(uint3(_114, heap_ByteAddressBuffer(_3258).Load<uint>((_8507 + 1u) * 4), heap_ByteAddressBuffer(_3258).Load<uint>((_8507 + 2u) * 4)));
                                                    uint _8520 = min((_3260 + 1104u), 2147483584u) >> 2u;
                                                    float3 _8530 = asfloat(uint3(heap_ByteAddressBuffer(_3258).Load<uint>((_8520) * 4), heap_ByteAddressBuffer(_3258).Load<uint>((_8520 + 1u) * 4), heap_ByteAddressBuffer(_3258).Load<uint>((_8520 + 2u) * 4)));
                                                    float _8531 = _8530.x;
                                                    float _8532 = _8530.y;
                                                    float _8533 = _8530.z;
                                                    precise float _8534 = 1.0f + 0.0f;
                                                    uint _8543 = asuint(asfloat(table_lists.Load<uint>((min((((_160 + 736u) >> 5u) << 2u), 2147483584u) >> 2u) * 4)));
                                                    bool _8545 = (_8543 >> 31u) != 0u;
                                                    uint _8558 = _8545 ? (_8543 << 4u) : asuint(asfloat(view_shifts.Load<uint>((min((min(_8543, 2097151u) << 2u), 2147483584u) >> 2u) * 4)));
                                                    uint _8559 = 8u + _8558;
                                                    float _8566 = asfloat(heap_ByteAddressBuffer(min(_8545 ? 606783u : _8543, 999999u)).Load<uint>((min(((_8559 < _8558) ? 8u : _8559), 2147483584u) >> 2u) * 4));
                                                    float4 _8589 = heap_Texture1D_float4(min(asuint(asfloat(table_lists.Load<uint>((min((((_160 + 3520u) >> 5u) << 2u), 2147483584u) >> 2u) * 4))), 999999u)).SampleLevel(_54, exp2((_8409 == 0.0f) ? 0.0f : _8441), 0.0f);
                                                    float _8590 = _8589.x;
                                                    float _8591 = _8589.y;
                                                    float _8592 = _8589.z;
                                                    precise float _8593 = (-1.44269502162933349609375f) * _8440;
                                                    precise float _8596 = _8452 * _7111;
                                                    float _8600 = clamp(((_8452 == 0.0f) || _8402) ? 0.0f : _8596, 0.0f, 1.0f);
                                                    float _8601 = mad(asfloat(uint3(_114, _114, heap_ByteAddressBuffer(_3258).Load<uint>(((min((_3260 + 2368u), 2147483584u) >> 2u) + 2u) * 4))).z, (((_8422 | _8212) & 2147483647u) == 0u) ? asfloat(_8422 & _8212) : max(_8420, _8413), -1.0f);
                                                    float _8603 = asfloat(_7426);
                                                    precise float _8604 = _8470 * _8603;
                                                    bool _8606 = _8603 == 0.0f;
                                                    float _8608 = ((_8470 == 0.0f) || _8606) ? 0.0f : _8604;
                                                    float _8609 = mad(_8503, _7611, asfloat(heap_ByteAddressBuffer(_956).Load<uint>((min(((_8480 < _968) ? 1996u : _8480), 2147483584u) >> 2u) * 4)));
                                                    float _8610 = mad(_8503, _7612, asfloat(heap_ByteAddressBuffer(_956).Load<uint>((min(((_8488 < _968) ? 2000u : _8488), 2147483584u) >> 2u) * 4)));
                                                    precise float _8611 = _8601 * (-2.0f);
                                                    float _8614 = clamp((_8601 == 0.0f) ? 0.0f : _8611, 0.0f, 1.0f);
                                                    float _8615 = asfloat(_8215);
                                                    precise float _8616 = _8479 * _8615;
                                                    bool _8617 = _8479 == 0.0f;
                                                    float _8620 = (_8617 || (_8615 == 0.0f)) ? 0.0f : _8616;
                                                    float _8621 = asfloat(_8214);
                                                    precise float _8622 = _8479 * _8621;
                                                    float _8625 = (_8617 || (_8621 == 0.0f)) ? 0.0f : _8622;
                                                    uint _8626 = 1224u + _4951;
                                                    float _8633 = asfloat(heap_ByteAddressBuffer(_4939).Load<uint>((min(((_8626 < _4951) ? 1224u : _8626), 2147483584u) >> 2u) * 4));
                                                    float4 _8647 = heap_Texture2DArray_float4(min(asuint(asfloat(table_lists.Load<uint>((min((((_160 + 2208u) >> 5u) << 2u), 2147483584u) >> 2u) * 4))), 999999u)).SampleLevel(_54, float3(_8609, _8610, 0.0f), 0.0f);
                                                    float _8649 = _8647.x;
                                                    float _8650 = _8647.y;
                                                    float _8651 = _8647.z;
                                                    float4 _8664 = heap_Texture2DArray_float4(min(asuint(asfloat(table_lists.Load<uint>((min((((_160 + 2112u) >> 5u) << 2u), 2147483584u) >> 2u) * 4))), 999999u)).SampleLevel(_54, float3(_8609, _8610, 0.0f), 0.0f);
                                                    float _8669 = asfloat(_8343 ? _8336 : _8216);
                                                    precise float _8670 = _8614 * _8669;
                                                    float _8674 = ((_8614 == 0.0f) || (_8669 == 0.0f)) ? 0.0f : _8670;
                                                    precise float _8675 = exp2((_8440 == 0.0f) ? 0.0f : _8593) + _8515.y;
                                                    float _8676 = clamp(_8675, 0.0f, 1.0f);
                                                    uint _8685 = asuint(asfloat(table_lists.Load<uint>((min((((_160 + 1152u) >> 5u) << 2u), 2147483584u) >> 2u) * 4)));
                                                    bool _8687 = (_8685 >> 31u) != 0u;
                                                    uint _8700 = _8687 ? (_8685 << 4u) : asuint(asfloat(view_shifts.Load<uint>((min((min(_8685, 2097151u) << 2u), 2147483584u) >> 2u) * 4)));
                                                    uint _8701 = 240u + _8700;
                                                    float _8708 = asfloat(heap_ByteAddressBuffer(min(_8687 ? 606783u : _8685, 999999u)).Load<uint>((min(((_8701 < _8700) ? 240u : _8701), 2147483584u) >> 2u) * 4));
                                                    float _8710 = asfloat(_8213);
                                                    precise float _8711 = _8479 * _8710;
                                                    float _8714 = (_8617 || (_8710 == 0.0f)) ? 0.0f : _8711;
                                                    precise float _8716 = _8515.z - _8676;
                                                    precise float _8717 = (-0.0f) - _8674;
                                                    float _8718 = mad(_8717, _8674, 1.0f);
                                                    precise float _8719 = (-0.0f) - _8410;
                                                    float _8722 = mad(_8716, asfloat(_8397), _8676);
                                                    float _8725 = log2(mad(_8719, _8674, mad(_8674, _8674, 1.0f)));
                                                    precise float _8726 = _8722 * _8603;
                                                    float _8729 = ((_8722 == 0.0f) || _8606) ? 0.0f : _8726;
                                                    precise float _8730 = (-0.25f) + _8722;
                                                    precise float _8731 = _8531 * _8729;
                                                    bool _8733 = _8729 == 0.0f;
                                                    float _8735 = ((_8531 == 0.0f) || _8733) ? 0.0f : _8731;
                                                    precise float _8736 = 1.33333337306976318359375f * _8730;
                                                    float _8739 = clamp((_8730 == 0.0f) ? 0.0f : _8736, 0.0f, 1.0f);
                                                    precise float _8740 = _8532 * _8729;
                                                    float _8743 = ((_8532 == 0.0f) || _8733) ? 0.0f : _8740;
                                                    precise float _8744 = _8533 * _8729;
                                                    float _8747 = ((_8533 == 0.0f) || _8733) ? 0.0f : _8744;
                                                    precise float _8748 = 1.5f * _8725;
                                                    precise float _8751 = _8534 * _8735;
                                                    bool _8752 = _8534 == 0.0f;
                                                    float _8755 = (_8752 || (_8735 == 0.0f)) ? 0.0f : _8751;
                                                    precise float _8756 = _7260 * _8739;
                                                    bool _8758 = _8739 == 0.0f;
                                                    float _8760 = ((_7260 == 0.0f) || _8758) ? 0.0f : _8756;
                                                    precise float _8762 = _7256 * _8739;
                                                    float _8765 = ((_7256 == 0.0f) || _8758) ? 0.0f : _8762;
                                                    precise float _8767 = _7252 * _8739;
                                                    float _8770 = ((_7252 == 0.0f) || _8758) ? 0.0f : _8767;
                                                    precise float _8773 = _8534 * _8743;
                                                    float _8776 = (_8752 || (_8743 == 0.0f)) ? 0.0f : _8773;
                                                    float _8777 = min(_8760, 0.0f);
                                                    bool _8785 = (asuint(_8633) & 2147483647u) > 2139095040u;
                                                    float _8787 = (((asuint(_8760) & 2147483647u) > 2139095040u) || _8785) ? min(_8777, _8633) : max(_8777, min(max(_8760, 0.0f), _8633));
                                                    float _8788 = min(_8765, 0.0f);
                                                    float _8796 = (((asuint(_8765) & 2147483647u) > 2139095040u) || _8785) ? min(_8788, _8633) : max(_8788, min(max(_8765, 0.0f), _8633));
                                                    float _8797 = min(_8770, 0.0f);
                                                    float _8805 = (((asuint(_8770) & 2147483647u) > 2139095040u) || _8785) ? min(_8797, _8633) : max(_8797, min(max(_8770, 0.0f), _8633));
                                                    precise float _8806 = _8534 * _8747;
                                                    float _8809 = (_8752 || (_8747 == 0.0f)) ? 0.0f : _8806;
                                                    precise float _8810 = _8787 * _8603;
                                                    precise float _8814 = _8796 * _8603;
                                                    precise float _8818 = _8805 * _8603;
                                                    precise float _8822 = 1.0f / exp2((_8725 == 0.0f) ? 0.0f : _8748);
                                                    precise float _8823 = _8718 * _8822;
                                                    float _8827 = ((_8718 == 0.0f) || (_8822 == 0.0f)) ? 0.0f : _8823;
                                                    precise float _8828 = 0.079577468335628509521484375f * _8827;
                                                    float _8830 = (_8827 == 0.0f) ? 0.0f : _8828;
                                                    precise float _8831 = _8755 * _8590;
                                                    float _8835 = ((_8755 == 0.0f) || (_8590 == 0.0f)) ? 0.0f : _8831;
                                                    precise float _8836 = 0.886227548122406005859375f * _8649;
                                                    float _8838 = (_8649 == 0.0f) ? 0.0f : _8836;
                                                    precise float _8839 = _8664.x - _8649;
                                                    precise float _8840 = _8664.y - _8650;
                                                    precise float _8841 = 0.886227548122406005859375f * _8651;
                                                    float _8843 = (_8651 == 0.0f) ? 0.0f : _8841;
                                                    precise float _8844 = _8664.z - _8651;
                                                    precise float _8845 = 0.886227548122406005859375f * _8650;
                                                    float _8847 = (_8650 == 0.0f) ? 0.0f : _8845;
                                                    precise float _8848 = 0.886227548122406005859375f * _8839;
                                                    float _8850 = (_8839 == 0.0f) ? 0.0f : _8848;
                                                    precise float _8851 = 0.886227548122406005859375f * _8840;
                                                    float _8853 = (_8840 == 0.0f) ? 0.0f : _8851;
                                                    precise float _8854 = _8566 * _8838;
                                                    bool _8855 = _8566 == 0.0f;
                                                    precise float _8859 = 0.886227548122406005859375f * _8844;
                                                    float _8861 = (_8844 == 0.0f) ? 0.0f : _8859;
                                                    precise float _8862 = _8566 * _8847;
                                                    precise float _8866 = _8566 * _8850;
                                                    precise float _8870 = _8566 * _8853;
                                                    precise float _8874 = _8566 * _8843;
                                                    precise float _8878 = _8566 * _8861;
                                                    float _8882 = mad((_8855 || (_8850 == 0.0f)) ? 0.0f : _8866, _8600, (_8855 || (_8838 == 0.0f)) ? 0.0f : _8854);
                                                    float _8883 = mad((_8855 || (_8853 == 0.0f)) ? 0.0f : _8870, _8600, (_8855 || (_8847 == 0.0f)) ? 0.0f : _8862);
                                                    precise float _8884 = _8776 * _8591;
                                                    float _8888 = ((_8776 == 0.0f) || (_8591 == 0.0f)) ? 0.0f : _8884;
                                                    float _8889 = mad((_8855 || (_8861 == 0.0f)) ? 0.0f : _8878, _8600, (_8855 || (_8843 == 0.0f)) ? 0.0f : _8874);
                                                    precise float _8890 = _8809 * _8592;
                                                    float _8894 = ((_8809 == 0.0f) || (_8592 == 0.0f)) ? 0.0f : _8890;
                                                    float _8895 = asfloat(_8345);
                                                    precise float _8896 = _8882 * _8895;
                                                    bool _8898 = _8895 == 0.0f;
                                                    float _8900 = ((_8882 == 0.0f) || _8898) ? 0.0f : _8896;
                                                    precise float _8901 = _8883 * _8895;
                                                    float _8904 = ((_8883 == 0.0f) || _8898) ? 0.0f : _8901;
                                                    precise float _8905 = _8708 * _8835;
                                                    bool _8906 = _8708 == 0.0f;
                                                    precise float _8910 = _8889 * _8895;
                                                    float _8913 = ((_8889 == 0.0f) || _8898) ? 0.0f : _8910;
                                                    precise float _8914 = _8708 * _8888;
                                                    precise float _8918 = _8900 * _8608;
                                                    bool _8920 = _8608 == 0.0f;
                                                    float _8922 = ((_8900 == 0.0f) || _8920) ? 0.0f : _8918;
                                                    precise float _8923 = _8904 * _8608;
                                                    float _8926 = ((_8904 == 0.0f) || _8920) ? 0.0f : _8923;
                                                    precise float _8927 = _8708 * _8894;
                                                    precise float _8931 = _8913 * _8608;
                                                    float _8934 = ((_8913 == 0.0f) || _8920) ? 0.0f : _8931;
                                                    precise float _8936 = _8620 * _8922;
                                                    precise float _8942 = _8625 * _8926;
                                                    precise float _8947 = _8714 * _8934;
                                                    float _8956 = asfloat(((asuint(asfloat(uint4(_114, _114, _114, heap_ByteAddressBuffer(_8244).Load<uint>(((min((_8246 + 48u), 2147483584u) >> 2u) + 3u) * 4))).w) == 0u) && _8342) ? _8345 : 1065353216u);
                                                    _8963 = asuint(mad(((_8805 == 0.0f) || _8606) ? 0.0f : _8818, _8956, mad(mad((_8906 || (_8894 == 0.0f)) ? 0.0f : _8927, _8830, _8934), _8413, ((_8714 == 0.0f) || (_8934 == 0.0f)) ? 0.0f : _8947)));
                                                    _8964 = asuint(mad(((_8796 == 0.0f) || _8606) ? 0.0f : _8814, _8956, mad(mad((_8906 || (_8888 == 0.0f)) ? 0.0f : _8914, _8830, _8926), _8412, ((_8625 == 0.0f) || (_8926 == 0.0f)) ? 0.0f : _8942)));
                                                    _8965 = asuint(mad(((_8787 == 0.0f) || _8606) ? 0.0f : _8810, _8956, mad(mad((_8906 || (_8835 == 0.0f)) ? 0.0f : _8905, _8830, _8922), _8411, ((_8620 == 0.0f) || (_8922 == 0.0f)) ? 0.0f : _8936)));
                                                }
                                                precise float _8966 = (-1.44269502162933349609375f) * _7100;
                                                float _8968 = (_7100 == 0.0f) ? 0.0f : _8966;
                                                float _8969 = asfloat(_8209);
                                                float _8977 = asfloat(_8208);
                                                precise float _8985 = _8968 * _8977;
                                                bool _8986 = _8968 == 0.0f;
                                                precise float _8990 = _8968 * _8969;
                                                float _8994 = asfloat(_8207);
                                                precise float _8995 = _8968 * _8994;
                                                precise float _9006 = 1.0f / ((((897988541u | _8209) & 2147483647u) == 0u) ? asfloat(897988541u & _8209) : max(9.9999999747524270787835121154785e-07f, _8969));
                                                float _9007 = exp2((_8986 || (_8969 == 0.0f)) ? 0.0f : _8990);
                                                float _9008 = exp2((_8986 || (_8977 == 0.0f)) ? 0.0f : _8985);
                                                float _9009 = exp2((_8986 || (_8994 == 0.0f)) ? 0.0f : _8995);
                                                precise float _9010 = 1.0f - _9007;
                                                precise float _9011 = 1.0f - _9008;
                                                precise float _9012 = 1.0f / ((((897988541u | _8208) & 2147483647u) == 0u) ? asfloat(897988541u & _8208) : max(9.9999999747524270787835121154785e-07f, _8977));
                                                float _9013 = asfloat(_8965);
                                                precise float _9014 = _9010 * _9013;
                                                float _9018 = ((_9010 == 0.0f) || (_9013 == 0.0f)) ? 0.0f : _9014;
                                                precise float _9019 = 1.0f - _9009;
                                                precise float _9020 = 1.0f / ((((897988541u | _8207) & 2147483647u) == 0u) ? asfloat(897988541u & _8207) : max(9.9999999747524270787835121154785e-07f, _8994));
                                                float _9021 = asfloat(_8964);
                                                precise float _9022 = _9011 * _9021;
                                                float _9026 = ((_9011 == 0.0f) || (_9021 == 0.0f)) ? 0.0f : _9022;
                                                precise float _9027 = _9018 * _9006;
                                                float _9032 = asfloat(_8963);
                                                precise float _9033 = _9019 * _9032;
                                                float _9037 = ((_9019 == 0.0f) || (_9032 == 0.0f)) ? 0.0f : _9033;
                                                precise float _9038 = _9026 * _9012;
                                                precise float _9045 = _9007 * _7030;
                                                precise float _9051 = _9037 * _9020;
                                                precise float _9058 = _9008 * _7032;
                                                precise float _9066 = _9009 * _7034;
                                                _17886 = asuint(((_9009 == 0.0f) || (_7034 == 0.0f)) ? 0.0f : _9066);
                                                _17887 = asuint(((_9008 == 0.0f) || (_7032 == 0.0f)) ? 0.0f : _9058);
                                                _17888 = asuint(((_9007 == 0.0f) || (_7030 == 0.0f)) ? 0.0f : _9045);
                                                _17889 = asuint(mad(((_9026 == 0.0f) || (_9012 == 0.0f)) ? 0.0f : _9038, _7032, _7079));
                                                _17890 = asuint(mad(((_9037 == 0.0f) || (_9020 == 0.0f)) ? 0.0f : _9051, _7034, _7067));
                                                _17891 = asuint(mad(((_9018 == 0.0f) || (_9006 == 0.0f)) ? 0.0f : _9027, _7030, _7073));
                                                _18011 = true;
                                            }
                                            else
                                            {
                                                _17886 = _114;
                                                _17887 = _114;
                                                _17888 = _114;
                                                _17889 = _114;
                                                _17890 = _114;
                                                _17891 = _114;
                                                _18011 = false;
                                            }
                                            _9072 = _17886;
                                            _9073 = _17887;
                                            _9074 = _17888;
                                            _9075 = _17889;
                                            _9076 = _17890;
                                            _9077 = _17891;
                                            _17991 = _17990;
                                            _17752 = _18011;
                                        }
                                        uint _17868;
                                        uint _17871;
                                        uint _17874;
                                        uint _17877;
                                        uint _17880;
                                        uint _17883;
                                        bool _18008;
                                        if (_17752)
                                        {
                                            precise float _9079 = (-1.0f) + asfloat(_9073);
                                            precise float _9081 = (-1.0f) + asfloat(_9074);
                                            precise float _9083 = (-1.0f) + asfloat(_9072);
                                            float _9084 = asfloat(_9077);
                                            precise float _9085 = _9084 * _4312;
                                            bool _9087 = _4312 == 0.0f;
                                            float _9091 = asfloat(_9075);
                                            precise float _9092 = _9091 * _4312;
                                            float _9103 = asfloat(_9076);
                                            precise float _9104 = _9103 * _4312;
                                            _17868 = asuint(mad(_9083, _4312, 1.0f));
                                            _17871 = asuint(((_9103 == 0.0f) || _9087) ? 0.0f : _9104);
                                            _17874 = asuint(mad(_9081, _4312, 1.0f));
                                            _17877 = asuint(mad(_9079, _4312, 1.0f));
                                            _17880 = asuint(((_9084 == 0.0f) || _9087) ? 0.0f : _9085);
                                            _17883 = asuint(((_9091 == 0.0f) || _9087) ? 0.0f : _9092);
                                            _18008 = true;
                                        }
                                        else
                                        {
                                            _17868 = _114;
                                            _17871 = _114;
                                            _17874 = _114;
                                            _17877 = _114;
                                            _17880 = _114;
                                            _17883 = _114;
                                            _18008 = false;
                                        }
                                        _17869 = _17868;
                                        _17872 = _17871;
                                        _17875 = _17874;
                                        _17878 = _17877;
                                        _17881 = _17880;
                                        _17884 = _17883;
                                        _17992 = _17991;
                                        _18009 = _18008;
                                    }
                                    _17870 = _17869;
                                    _17873 = _17872;
                                    _17876 = _17875;
                                    _17879 = _17878;
                                    _17882 = _17881;
                                    _17885 = _17884;
                                    _17993 = _17992;
                                    _18010 = _18009;
                                }
                                _9109 = _17870;
                                _9110 = _17873;
                                _9111 = _17876;
                                _9112 = _17879;
                                _9113 = _17882;
                                _9114 = _17885;
                                _17994 = _17993;
                                _17750 = _18010;
                            }
                            else
                            {
                                _9109 = 1065353216u;
                                _9110 = 0u;
                                _9111 = 1065353216u;
                                _9112 = 1065353216u;
                                _9113 = 0u;
                                _9114 = 0u;
                                _17994 = _17986;
                                _17750 = true;
                            }
                            uint _17817;
                            uint _17819;
                            uint _17821;
                            uint _17823;
                            uint _17825;
                            uint _17827;
                            bool _18000;
                            bool _18007;
                            if (_17750)
                            {
                                uint _9168;
                                uint _9169;
                                uint _9170;
                                if (10000.0f <= _4232)
                                {
                                    _9168 = _9109;
                                    _9169 = _9111;
                                    _9170 = _9112;
                                }
                                else
                                {
                                    uint _9119 = min((_3260 + 2576u), 2147483584u) >> 2u;
                                    float2 _9126 = asfloat(uint2(heap_ByteAddressBuffer(_3258).Load<uint>((_9119) * 4), heap_ByteAddressBuffer(_3258).Load<uint>((_9119 + 1u) * 4)));
                                    float _9127 = _9126.x;
                                    precise float _9129 = _9127 * _4232;
                                    precise float _9133 = _9126.y + (((_9127 == 0.0f) || _4296) ? 0.0f : _9129);
                                    float _9139 = clamp(((asuint(_9133) & 2147483647u) == 0u) ? _9133 : max(_9133, _9133), 0.0f, 1.0f);
                                    uint _9140 = asuint(_9139);
                                    float _9148 = (((1028443341u | _9140) & 2147483647u) == 0u) ? asfloat(1028443341u & _9140) : max(0.0500000007450580596923828125f, _9139);
                                    float _9149 = asfloat(_9111);
                                    precise float _9150 = _9148 * _9149;
                                    bool _9151 = _9148 == 0.0f;
                                    float _9156 = asfloat(_9112);
                                    precise float _9157 = _9148 * _9156;
                                    float _9162 = asfloat(_9109);
                                    precise float _9163 = _9148 * _9162;
                                    _9168 = asuint((_9151 || (_9162 == 0.0f)) ? 0.0f : _9163);
                                    _9169 = asuint((_9151 || (_9149 == 0.0f)) ? 0.0f : _9150);
                                    _9170 = asuint((_9151 || (_9156 == 0.0f)) ? 0.0f : _9157);
                                }
                                bool _9171 = !_568;
                                uint _13396;
                                uint _13397;
                                uint _13398;
                                uint _13399;
                                uint _13400;
                                uint _13401;
                                bool _17760;
                                bool _17999;
                                if (_1739 ? false : _9171)
                                {
                                    _13396 = 0u;
                                    _13397 = 1065353216u;
                                    _13398 = 1065353216u;
                                    _13399 = 1065353216u;
                                    _13400 = 0u;
                                    _13401 = 0u;
                                    _17999 = _17994;
                                    _17760 = true;
                                }
                                else
                                {
                                    uint _9174 = _4233 | _4322;
                                    uint _9180 = asuint(_568 ? (((_9174 & 2147483647u) == 0u) ? asfloat(_9174) : min(_4232, _4321)) : 0.0f);
                                    bool _9185 = _1739 && _9171;
                                    precise float _9186 = _4232 - _4321;
                                    float _9187 = asfloat(_568 ? 0u : _9180);
                                    float _9188 = _9185 ? _9186 : _9187;
                                    uint _9189 = asuint(_9188);
                                    uint _9198 = asuint(_9185 ? ((((953267991u | _9189) & 2147483647u) == 0u) ? asfloat(953267991u & _9189) : max(9.9999997473787516355514526367188e-05f, _9188)) : _9187);
                                    uint _9200 = _9185 ? (_1739 ? _9198 : 0u) : (_568 ? ((_4234 && _568) ? _9180 : _4233) : 1065353216u);
                                    float _9203 = asfloat(_9185 ? (_1739 ? _4322 : 0u) : _9198);
                                    float _9204 = mad(_9203, _563, _3303);
                                    float _9205 = mad(_9203, _595, _3305);
                                    float _9206 = mad(_9203, _581, _3306);
                                    uint _9210 = min((_3260 + 1840u), 2147483584u) >> 2u;
                                    float4 _9223 = asfloat(uint4(heap_ByteAddressBuffer(_3258).Load<uint>((_9210) * 4), heap_ByteAddressBuffer(_3258).Load<uint>((_9210 + 1u) * 4), heap_ByteAddressBuffer(_3258).Load<uint>((_9210 + 2u) * 4), heap_ByteAddressBuffer(_3258).Load<uint>((_9210 + 3u) * 4)));
                                    float _9224 = _9223.x;
                                    float _9226 = _9223.y;
                                    float _9228 = _9223.z;
                                    uint _9231 = asuint(_9223.w);
                                    uint _9487;
                                    uint _9488;
                                    uint _9489;
                                    uint _9490;
                                    uint _9491;
                                    uint _9492;
                                    if ((_9231 & 8u) == 0u)
                                    {
                                        _9487 = asuint(_9226);
                                        _9488 = asuint(_9228);
                                        _9489 = asuint(_4257);
                                        _9490 = asuint(_4259);
                                        _9491 = asuint(_4261);
                                        _9492 = asuint(_9224);
                                    }
                                    else
                                    {
                                        uint _9243 = asuint(asfloat(table_lists.Load<uint>((min((((_160 + 4000u) >> 5u) << 2u), 2147483584u) >> 2u) * 4)));
                                        bool _9245 = (_9243 >> 31u) != 0u;
                                        uint _9246 = min((_9245 ? 606783u : _9243), 999999u);
                                        uint _9248 = _9245 ? (_9243 << 4u) : 0u;
                                        uint _9252 = min(_9248, 2147483584u) >> 2u;
                                        float4 _9265 = asfloat(uint4(heap_ByteAddressBuffer(_9246).Load<uint>((_9252) * 4), heap_ByteAddressBuffer(_9246).Load<uint>((_9252 + 1u) * 4), heap_ByteAddressBuffer(_9246).Load<uint>((_9252 + 2u) * 4), heap_ByteAddressBuffer(_9246).Load<uint>((_9252 + 3u) * 4)));
                                        uint _9272 = min((_9248 + 16u), 2147483584u) >> 2u;
                                        float4 _9285 = asfloat(uint4(heap_ByteAddressBuffer(_9246).Load<uint>((_9272) * 4), heap_ByteAddressBuffer(_9246).Load<uint>((_9272 + 1u) * 4), heap_ByteAddressBuffer(_9246).Load<uint>((_9272 + 2u) * 4), heap_ByteAddressBuffer(_9246).Load<uint>((_9272 + 3u) * 4)));
                                        float _9286 = _9285.x;
                                        float _9287 = _9285.y;
                                        float _9288 = _9285.z;
                                        float _9289 = _9285.w;
                                        precise float _9290 = 1.0f / _9288;
                                        precise float _9291 = _9206 - _9286;
                                        precise float _9292 = _9205 - _9287;
                                        precise float _9293 = _9206 - _9265.x;
                                        precise float _9294 = _9205 - _9265.y;
                                        precise float _9295 = 1.0f / _9289;
                                        precise float _9296 = 1.0f / _9265.z;
                                        precise float _9297 = _9291 * _9290;
                                        float _9301 = ((_9291 == 0.0f) || (_9290 == 0.0f)) ? 0.0f : _9297;
                                        precise float _9302 = 1.0f / _9265.w;
                                        precise float _9303 = (-0.0f) - _9292;
                                        float _9304 = mad(_9303, _9295, 1.0f);
                                        precise float _9305 = _9293 * _9296;
                                        float _9309 = ((_9293 == 0.0f) || (_9296 == 0.0f)) ? 0.0f : _9305;
                                        precise float _9310 = (-0.0f) - _9294;
                                        float _9311 = mad(_9310, _9302, 1.0f);
                                        float4 _9326 = heap_Texture2D_float4(min(asuint(asfloat(table_lists.Load<uint>((min((((_160 + 2816u) >> 5u) << 2u), 2147483584u) >> 2u) * 4))), 999999u)).SampleLevel(_54, float2(_9301, _9304), 0.0f);
                                        float _9328 = _9326.x;
                                        float _9329 = _9326.y;
                                        float _9330 = _9326.z;
                                        float _9331 = _9326.w;
                                        float4 _9345 = heap_Texture2D_float4(min(asuint(asfloat(table_lists.Load<uint>((min((((_160 + 2016u) >> 5u) << 2u), 2147483584u) >> 2u) * 4))), 999999u)).SampleLevel(_54, float2(_9309, _9311), 0.0f);
                                        float4 _9364 = heap_Texture2D_float4(min(asuint(asfloat(table_lists.Load<uint>((min((((_160 + 3584u) >> 5u) << 2u), 2147483584u) >> 2u) * 4))), 999999u)).SampleLevel(_54, float2(_9301, _9304), 0.0f);
                                        float _9366 = _9364.x;
                                        float _9367 = _9364.y;
                                        float _9368 = _9364.z;
                                        float _9369 = _9364.w;
                                        float4 _9383 = heap_Texture2D_float4(min(asuint(asfloat(table_lists.Load<uint>((min((((_160 + 1888u) >> 5u) << 2u), 2147483584u) >> 2u) * 4))), 999999u)).SampleLevel(_54, float2(_9309, _9311), 0.0f);
                                        precise float _9389 = _9288 * 0.5f;
                                        float _9391 = (_9288 == 0.0f) ? 0.0f : _9389;
                                        precise float _9392 = _9289 * 0.5f;
                                        float _9394 = (_9289 == 0.0f) ? 0.0f : _9392;
                                        precise float _9395 = 1.0f / _9391;
                                        precise float _9396 = _9206 - _9391;
                                        precise float _9397 = 1.0f / _9394;
                                        precise float _9398 = _9205 - _9394;
                                        precise float _9399 = _9396 - _9286;
                                        precise float _9400 = _9398 - _9287;
                                        float _9401 = abs(_9399);
                                        precise float _9402 = _9401 * _9395;
                                        float _9407 = clamp(((_9401 == 0.0f) || (_9395 == 0.0f)) ? 0.0f : _9402, 0.0f, 1.0f);
                                        uint _9408 = asuint(_9407);
                                        float _9409 = abs(_9400);
                                        precise float _9410 = _9409 * _9397;
                                        float _9415 = clamp(((_9409 == 0.0f) || (_9397 == 0.0f)) ? 0.0f : _9410, 0.0f, 1.0f);
                                        uint _9416 = asuint(_9415);
                                        precise float _9424 = (-0.800000011920928955078125f) + ((((_9408 | _9416) & 2147483647u) == 0u) ? asfloat(_9408 & _9416) : max(_9407, _9415));
                                        precise float _9426 = 5.000000476837158203125f * _9424;
                                        float _9430 = clamp((_9424 == 0.0f) ? 0.0f : _9426, 0.0f, 1.0f);
                                        precise float _9431 = (-2.0f) * _9430;
                                        precise float _9432 = _9431 + 3.0f;
                                        precise float _9433 = _9430 * _9430;
                                        precise float _9434 = _9433 * _9432;
                                        float _9438 = ((_9433 == 0.0f) || (_9432 == 0.0f)) ? 0.0f : _9434;
                                        precise float _9439 = _9345.x - _9328;
                                        precise float _9440 = _9345.y - _9329;
                                        precise float _9441 = _9345.z - _9330;
                                        precise float _9442 = _9345.w - _9331;
                                        precise float _9443 = _9383.x - _9366;
                                        precise float _9444 = _9383.y - _9367;
                                        precise float _9445 = _9383.z - _9368;
                                        precise float _9446 = _9383.w - _9369;
                                        float _9447 = mad(_9438, _9439, _9328);
                                        float _9448 = mad(_9438, _9440, _9329);
                                        float _9449 = mad(_9438, _9442, _9331);
                                        float _9450 = mad(_9438, _9441, _9330);
                                        float _9451 = mad(_9438, _9443, _9366);
                                        float _9452 = mad(_9438, _9444, _9367);
                                        float _9453 = mad(_9438, _9446, _9369);
                                        float _9454 = mad(_9438, _9445, _9368);
                                        precise float _9455 = _9447 * _9449;
                                        bool _9457 = _9449 == 0.0f;
                                        precise float _9461 = _9448 * _9449;
                                        precise float _9466 = _9450 * _9449;
                                        precise float _9471 = _9451 * _9453;
                                        bool _9473 = _9453 == 0.0f;
                                        precise float _9477 = _9452 * _9453;
                                        precise float _9482 = _9454 * _9453;
                                        _9487 = asuint(((_9448 == 0.0f) || _9457) ? 0.0f : _9461);
                                        _9488 = asuint(((_9450 == 0.0f) || _9457) ? 0.0f : _9466);
                                        _9489 = asuint(((_9451 == 0.0f) || _9473) ? 0.0f : _9471);
                                        _9490 = asuint(((_9452 == 0.0f) || _9473) ? 0.0f : _9477);
                                        _9491 = asuint(((_9454 == 0.0f) || _9473) ? 0.0f : _9482);
                                        _9492 = asuint(((_9447 == 0.0f) || _9457) ? 0.0f : _9455);
                                    }
                                    uint _9537;
                                    uint _9538;
                                    uint _9539;
                                    uint _9540;
                                    uint _9541;
                                    uint _9542;
                                    if ((_9231 & 40u) != 40u)
                                    {
                                        _9537 = _9487;
                                        _9538 = _9488;
                                        _9539 = _9489;
                                        _9540 = _9490;
                                        _9541 = _9491;
                                        _9542 = _9492;
                                    }
                                    else
                                    {
                                        float _9495 = asfloat(_9492);
                                        precise float _9496 = _9224 * _9495;
                                        float _9502 = asfloat(_9487);
                                        precise float _9503 = _9226 * _9502;
                                        float _9509 = asfloat(_9488);
                                        precise float _9510 = _9228 * _9509;
                                        float _9516 = asfloat(_9489);
                                        precise float _9517 = _4257 * _9516;
                                        float _9523 = asfloat(_9490);
                                        precise float _9524 = _4259 * _9523;
                                        float _9530 = asfloat(_9491);
                                        precise float _9531 = _4261 * _9530;
                                        _9537 = asuint(((_9226 == 0.0f) || (_9502 == 0.0f)) ? 0.0f : _9503);
                                        _9538 = asuint(((_9228 == 0.0f) || (_9509 == 0.0f)) ? 0.0f : _9510);
                                        _9539 = asuint(((_4257 == 0.0f) || (_9516 == 0.0f)) ? 0.0f : _9517);
                                        _9540 = asuint(((_4259 == 0.0f) || (_9523 == 0.0f)) ? 0.0f : _9524);
                                        _9541 = asuint(((_4261 == 0.0f) || (_9530 == 0.0f)) ? 0.0f : _9531);
                                        _9542 = asuint(((_9224 == 0.0f) || (_9495 == 0.0f)) ? 0.0f : _9496);
                                    }
                                    uint _9607;
                                    uint _9608;
                                    uint _9609;
                                    uint _9610;
                                    uint _9611;
                                    uint _9612;
                                    if ((_9231 & 16u) == 0u)
                                    {
                                        _9607 = _9537;
                                        _9608 = _9538;
                                        _9609 = _9539;
                                        _9610 = _9540;
                                        _9611 = _9541;
                                        _9612 = _9542;
                                    }
                                    else
                                    {
                                        uint _9548 = min((_3260 + 1792u), 2147483584u) >> 2u;
                                        float4 _9561 = asfloat(uint4(heap_ByteAddressBuffer(_3258).Load<uint>((_9548) * 4), heap_ByteAddressBuffer(_3258).Load<uint>((_9548 + 1u) * 4), heap_ByteAddressBuffer(_3258).Load<uint>((_9548 + 2u) * 4), heap_ByteAddressBuffer(_3258).Load<uint>((_9548 + 3u) * 4)));
                                        float _9565 = _9561.w;
                                        uint _9569 = min((_3260 + 1808u), 2147483584u) >> 2u;
                                        float3 _9579 = asfloat(uint3(heap_ByteAddressBuffer(_3258).Load<uint>((_9569) * 4), heap_ByteAddressBuffer(_3258).Load<uint>((_9569 + 1u) * 4), heap_ByteAddressBuffer(_3258).Load<uint>((_9569 + 2u) * 4)));
                                        float _9583 = asfloat(_9542);
                                        precise float _9584 = _9561.x - _9583;
                                        float _9585 = asfloat(_9537);
                                        precise float _9586 = _9561.y - _9585;
                                        float _9587 = asfloat(_9538);
                                        precise float _9588 = _9561.z - _9587;
                                        float _9589 = asfloat(_9539);
                                        precise float _9590 = _9579.x - _9589;
                                        float _9591 = asfloat(_9540);
                                        precise float _9592 = _9579.y - _9591;
                                        float _9593 = asfloat(_9541);
                                        precise float _9594 = _9579.z - _9593;
                                        _9607 = asuint(mad(_9565, _9586, _9585));
                                        _9608 = asuint(mad(_9565, _9588, _9587));
                                        _9609 = asuint(mad(_9565, _9590, _9589));
                                        _9610 = asuint(mad(_9565, _9592, _9591));
                                        _9611 = asuint(mad(_9565, _9594, _9593));
                                        _9612 = asuint(mad(_9565, _9584, _9583));
                                    }
                                    float _9614 = asfloat(_9607);
                                    float _9621 = (((_9610 | _9607) & 2147483647u) == 0u) ? asfloat(_9610 & _9607) : max(asfloat(_9610), _9614);
                                    float _9623 = asfloat(_9612);
                                    float _9630 = (((_9609 | _9612) & 2147483647u) == 0u) ? asfloat(_9609 & _9612) : max(asfloat(_9609), _9623);
                                    float _9632 = asfloat(_9608);
                                    float _9639 = (((_9611 | _9608) & 2147483647u) == 0u) ? asfloat(_9611 & _9608) : max(asfloat(_9611), _9632);
                                    precise float _9640 = _3244 + _9206;
                                    precise float _9641 = _3245 + _9205;
                                    precise float _9642 = _3246 + _9204;
                                    uint _9643 = _568 ? 3212836864u : 1065353216u;
                                    uint _11714;
                                    uint _11715;
                                    uint _11716;
                                    bool _17762;
                                    bool _17998;
                                    if (_568)
                                    {
                                        uint _9645 = 1756u + _968;
                                        uint _9653 = 1760u + _968;
                                        uint _9661 = 1764u + _968;
                                        uint _9669 = 1792u + _968;
                                        float _9676 = asfloat(heap_ByteAddressBuffer(_956).Load<uint>((min(((_9669 < _968) ? 1792u : _9669), 2147483584u) >> 2u) * 4));
                                        precise float _9677 = _9640 - asfloat(heap_ByteAddressBuffer(_956).Load<uint>((min(((_9645 < _968) ? 1756u : _9645), 2147483584u) >> 2u) * 4));
                                        precise float _9679 = _9641 - asfloat(heap_ByteAddressBuffer(_956).Load<uint>((min(((_9653 < _968) ? 1760u : _9653), 2147483584u) >> 2u) * 4));
                                        precise float _9681 = _9642 - asfloat(heap_ByteAddressBuffer(_956).Load<uint>((min(((_9661 < _968) ? 1764u : _9661), 2147483584u) >> 2u) * 4));
                                        uint _9683 = 2147483647u & asuint(_9677);
                                        uint _9684 = 2147483647u & asuint(_9679);
                                        uint _9685 = 2147483647u & asuint(_9681);
                                        float _9695 = (((_9683 | _9684) & 2147483647u) == 0u) ? asfloat(_9683 & _9684) : max(asfloat(_9683), asfloat(_9684));
                                        uint _9697 = asuint(_9695);
                                        float _9703 = (((_9697 | _9685) & 2147483647u) == 0u) ? asfloat(_9697 & _9685) : max(_9695, asfloat(_9685));
                                        precise float _9704 = _9641 * _9641;
                                        precise float _9705 = _9676 * _9703;
                                        float _9713 = sqrt(mad(_9642, _9642, mad(_9640, _9640, _9704)));
                                        uint _9714 = uint(log2(((_9676 == 0.0f) || (_9703 == 0.0f)) ? 0.0f : _9705));
                                        uint _9785;
                                        if (6u > _9714)
                                        {
                                            float _9718 = float(1u << (_9714 & 31u));
                                            uint _9719 = 1784u + _968;
                                            float _9727 = asfloat(heap_ByteAddressBuffer(_956).Load<uint>((min(((_9719 < _968) ? 1784u : _9719), 2147483584u) >> 2u) * 4));
                                            precise float _9728 = 0.03125f * _9727;
                                            float _9730 = (_9727 == 0.0f) ? 0.0f : _9728;
                                            uint _9731 = 1772u + _968;
                                            uint _9739 = asuint(asfloat(heap_ByteAddressBuffer(_956).Load<uint>((min(((_9731 < _968) ? 1772u : _9731), 2147483584u) >> 2u) * 4)));
                                            precise float _9740 = _9730 * _9718;
                                            precise float _9745 = 1.0f / (((_9730 == 0.0f) || (_9718 == 0.0f)) ? 0.0f : _9740);
                                            precise float _9746 = _9677 * _9745;
                                            bool _9748 = _9745 == 0.0f;
                                            float _9751 = float(int(_9739));
                                            precise float _9753 = _9679 * _9745;
                                            precise float _9757 = _9681 * _9745;
                                            float _9761 = mad(((_9677 == 0.0f) || _9748) ? 0.0f : _9746, 0.5f, 0.5f);
                                            float _9762 = mad(((_9679 == 0.0f) || _9748) ? 0.0f : _9753, 0.5f, 0.5f);
                                            float _9763 = mad(((_9681 == 0.0f) || _9748) ? 0.0f : _9757, 0.5f, 0.5f);
                                            precise float _9764 = _9751 * _9761;
                                            bool _9765 = _9751 == 0.0f;
                                            precise float _9769 = _9751 * _9762;
                                            precise float _9773 = _9751 * _9763;
                                            _9785 = (((((_9739 * _9714) + uint((_9765 || (_9761 == 0.0f)) ? 0.0f : _9764)) * _9739) + uint((_9765 || (_9762 == 0.0f)) ? 0.0f : _9769)) * _9739) + uint((_9765 || (_9763 == 0.0f)) ? 0.0f : _9773);
                                        }
                                        else
                                        {
                                            _9785 = 4294967295u;
                                        }
                                        bool _9786 = 4294967295u != _9785;
                                        uint _9788 = _9786 ? (_9785 << 3u) : 4294967295u;
                                        uint _9812;
                                        uint _9813;
                                        uint _9814;
                                        if (_9786)
                                        {
                                            uint _9804 = asuint(heap_Buffer_float4(min(asuint(asfloat(table_lists.Load<uint>((min((((_160 + 1408u) >> 5u) << 2u), 2147483584u) >> 2u) * 4))), 999999u)).Load(min(_9788, 134217727u)).x);
                                            _9812 = 4294967040u & _9804;
                                            _9813 = 255u & _9804;
                                            _9814 = uint(0u != (4294967167u & _9804));
                                        }
                                        else
                                        {
                                            _9812 = 0u;
                                            _9813 = 0u;
                                            _9814 = 0u;
                                        }
                                        uint _17851;
                                        uint _17853;
                                        uint _17855;
                                        bool _17997;
                                        bool _18016;
                                        if (0u != _9814)
                                        {
                                            uint _9819;
                                            uint _9821;
                                            uint _9823;
                                            bool _17764;
                                            uint _17796;
                                            uint _17798;
                                            uint _17800;
                                            bool _17996;
                                            uint _9816 = 0u;
                                            uint _9818 = 0u;
                                            uint _9820 = 0u;
                                            uint _9822 = 0u;
                                            bool _9824;
                                            for (;;)
                                            {
                                                _9824 = _9816 == 0u;
                                                uint _9848;
                                                if (_9824)
                                                {
                                                    _9848 = _9812;
                                                }
                                                else
                                                {
                                                    uint _17867;
                                                    if (0u != ((1u << (((_9816 + 4294967295u) & 31u) & 31u)) & _9813))
                                                    {
                                                        _17867 = asuint(heap_Buffer_float4(min(asuint(asfloat(table_lists.Load<uint>((min((((_160 + 1408u) >> 5u) << 2u), 2147483584u) >> 2u) * 4))), 999999u)).Load(min((_9816 + _9788), 134217727u)).x);
                                                    }
                                                    else
                                                    {
                                                        _17867 = 0u;
                                                    }
                                                    _9848 = _17867;
                                                }
                                                uint _9849 = WaveActiveBitOr(_9848);
                                                if (_9849 == 0u)
                                                {
                                                    _9819 = _9818;
                                                    _9821 = _9820;
                                                    _9823 = _9822;
                                                }
                                                else
                                                {
                                                    uint _9860;
                                                    uint _9854;
                                                    uint _9856;
                                                    uint _9858;
                                                    bool _17768;
                                                    bool _17995;
                                                    uint _9851 = 0u;
                                                    uint _9853 = _9818;
                                                    uint _9855 = _9820;
                                                    uint _9857 = _9822;
                                                    uint _9859 = _9849;
                                                    uint _9861;
                                                    uint _9862;
                                                    uint _9865;
                                                    bool _9867;
                                                    for (;;)
                                                    {
                                                        _9861 = WaveReadLaneFirst(_9859);
                                                        _9862 = firstbitlow(_9861);
                                                        _9865 = 1u << ((_9862 & 31u) & 31u);
                                                        _9867 = 0u != (_9865 & _9848);
                                                        if (_9867)
                                                        {
                                                            uint _9872 = (((_9816 << 5u) + _9862) + 4294967288u) << 9u;
                                                            uint _9873 = _9872 | 32u;
                                                            uint _9882 = asuint(asfloat(table_lists.Load<uint>((min((((_160 + 1088u) >> 5u) << 2u), 2147483584u) >> 2u) * 4)));
                                                            bool _9884 = (_9882 >> 31u) != 0u;
                                                            uint _9885 = min((_9884 ? 606783u : _9882), 999999u);
                                                            uint _9897 = _9884 ? (_9882 << 4u) : asuint(asfloat(view_shifts.Load<uint>((min((min(_9882, 2097151u) << 2u), 2147483584u) >> 2u) * 4)));
                                                            uint _9898 = _9872 + _9897;
                                                            uint _9901 = min(((_9898 < _9897) ? _9872 : _9898), 2147483584u);
                                                            uint _9906 = _9872 + 4u;
                                                            uint _9907 = _9906 + _9897;
                                                            uint _9910 = min(((_9907 < _9897) ? _9906 : _9907), 2147483584u);
                                                            uint _9915 = _9872 + 8u;
                                                            uint _9916 = _9915 + _9897;
                                                            uint _9919 = min(((_9916 < _9897) ? _9915 : _9916), 2147483584u);
                                                            uint _9924 = _9872 + 12u;
                                                            uint _9925 = _9924 + _9897;
                                                            uint _9929 = _9872 + 16u;
                                                            uint _9930 = _9929 + _9897;
                                                            uint _9933 = min(((_9930 < _9897) ? _9929 : _9930), 2147483584u);
                                                            uint _9934 = _9872 + 20u;
                                                            uint _9935 = _9934 + _9897;
                                                            uint _9943 = asuint(asfloat(heap_ByteAddressBuffer(_9885).Load<uint>((min(((_9935 < _9897) ? _9934 : _9935), 2147483584u) >> 2u) * 4)));
                                                            uint _9944 = _9872 + 24u;
                                                            uint _9945 = _9944 + _9897;
                                                            uint _9948 = min(((_9945 < _9897) ? _9944 : _9945), 2147483584u);
                                                            uint _9953 = asuint(asfloat(heap_ByteAddressBuffer(_9885).Load<uint>((_9948 >> 2u) * 4)));
                                                            uint _9954 = _9872 + 28u;
                                                            uint _9955 = _9954 + _9897;
                                                            uint _9958 = min(((_9955 < _9897) ? _9954 : _9955), 2147483584u);
                                                            uint _9959 = _9873 + _9897;
                                                            uint _9967 = asuint(asfloat(heap_ByteAddressBuffer(_9885).Load<uint>((min(((_9959 < _9897) ? _9873 : _9959), 2147483584u) >> 2u) * 4)));
                                                            uint _9968 = _9873 + 4u;
                                                            uint _9969 = _9968 + _9897;
                                                            uint _9978 = _9873 + 8u;
                                                            uint _9979 = _9978 + _9897;
                                                            uint _9987 = asuint(asfloat(heap_ByteAddressBuffer(_9885).Load<uint>((min(((_9979 < _9897) ? _9978 : _9979), 2147483584u) >> 2u) * 4)));
                                                            uint _9988 = _9873 + 12u;
                                                            uint _9989 = _9988 + _9897;
                                                            uint _9997 = asuint(asfloat(heap_ByteAddressBuffer(_9885).Load<uint>((min(((_9989 < _9897) ? _9988 : _9989), 2147483584u) >> 2u) * 4)));
                                                            float2 _9999 = spvUnpackHalf2x16(_9943 & 65535u);
                                                            float _10000 = _9999.x;
                                                            float2 _10003 = spvUnpackHalf2x16((_9943 >> 16u) & 65535u);
                                                            float _10004 = _10003.x;
                                                            float2 _10007 = spvUnpackHalf2x16(_9953 & 65535u);
                                                            float _10008 = _10007.x;
                                                            float2 _10010 = spvUnpackHalf2x16((_9967 >> 16u) & 65535u);
                                                            float _10011 = _10010.x;
                                                            float2 _10013 = spvUnpackHalf2x16(_9967 & 65535u);
                                                            float _10014 = _10013.x;
                                                            precise float _10015 = _10000 * _10000;
                                                            precise float _10016 = _10004 * _10004;
                                                            float2 _10018 = spvUnpackHalf2x16(asuint(asfloat(heap_ByteAddressBuffer(_9885).Load<uint>((min(((_9969 < _9897) ? _9968 : _9969), 2147483584u) >> 2u) * 4))) & 65535u);
                                                            float _10019 = _10018.x;
                                                            precise float _10020 = _10011 * _10011;
                                                            precise float _10021 = _10014 * _10014;
                                                            precise float _10022 = _10008 * _10008;
                                                            precise float _10023 = _10016 + _10015;
                                                            precise float _10024 = _10019 * _10019;
                                                            precise float _10028 = _10020 + _10021;
                                                            precise float _10030 = _10022 + _10023;
                                                            precise float _10031 = asfloat(heap_ByteAddressBuffer(_9885).Load<uint>((_9910 >> 2u) * 4)) - _9641;
                                                            uint _10032 = asuint(_10031);
                                                            precise float _10033 = _10024 + _10028;
                                                            precise float _10034 = asfloat(heap_ByteAddressBuffer(_9885).Load<uint>((_9901 >> 2u) * 4)) - _9640;
                                                            float _10035 = rsqrt(_10030);
                                                            precise float _10036 = _10031 * _10031;
                                                            float2 _10038 = spvUnpackHalf2x16(_9997 & 65535u);
                                                            float _10039 = _10038.x;
                                                            float2 _10042 = spvUnpackHalf2x16((_9997 >> 16u) & 65535u);
                                                            float _10043 = _10042.x;
                                                            float _10046 = rsqrt(_10033);
                                                            precise float _10047 = asfloat(heap_ByteAddressBuffer(_9885).Load<uint>((_9919 >> 2u) * 4)) - _9642;
                                                            precise float _10048 = _10000 * _10035;
                                                            bool _10050 = _10035 == 0.0f;
                                                            float _10052 = ((_10000 == 0.0f) || _10050) ? 0.0f : _10048;
                                                            precise float _10053 = _10004 * _10035;
                                                            float _10056 = ((_10004 == 0.0f) || _10050) ? 0.0f : _10053;
                                                            precise float _10057 = _10008 * _10035;
                                                            float _10060 = ((_10008 == 0.0f) || _10050) ? 0.0f : _10057;
                                                            float _10061 = mad(_10047, _10047, mad(_10034, _10034, _10036));
                                                            precise float _10062 = _10019 * _10046;
                                                            bool _10064 = _10046 == 0.0f;
                                                            float _10066 = ((_10019 == 0.0f) || _10064) ? 0.0f : _10062;
                                                            float _10067 = rsqrt(_10061);
                                                            precise float _10068 = _10014 * _10046;
                                                            float _10071 = ((_10014 == 0.0f) || _10064) ? 0.0f : _10068;
                                                            precise float _10072 = _10011 * _10046;
                                                            float _10075 = ((_10011 == 0.0f) || _10064) ? 0.0f : _10072;
                                                            precise float _10076 = _10056 * _10066;
                                                            bool _10077 = _10056 == 0.0f;
                                                            bool _10078 = _10066 == 0.0f;
                                                            precise float _10081 = _10060 * _10071;
                                                            bool _10082 = _10060 == 0.0f;
                                                            bool _10083 = _10071 == 0.0f;
                                                            precise float _10086 = _10060 * _10075;
                                                            bool _10087 = _10075 == 0.0f;
                                                            precise float _10090 = _10052 * _10066;
                                                            bool _10091 = _10052 == 0.0f;
                                                            precise float _10094 = ((_10077 || _10078) ? 0.0f : _10076) - ((_10082 || _10087) ? 0.0f : _10086);
                                                            precise float _10095 = ((_10082 || _10083) ? 0.0f : _10081) - ((_10091 || _10078) ? 0.0f : _10090);
                                                            precise float _10096 = _10067 * _10034;
                                                            bool _10097 = _10067 == 0.0f;
                                                            precise float _10101 = _10067 * _10031;
                                                            bool _10102 = _10031 == 0.0f;
                                                            float _10104 = (_10097 || _10102) ? 0.0f : _10101;
                                                            precise float _10105 = _10067 * _10047;
                                                            precise float _10109 = _10052 * _10075;
                                                            precise float _10112 = _10056 * _10071;
                                                            precise float _10115 = ((_10091 || _10087) ? 0.0f : _10109) - ((_10077 || _10083) ? 0.0f : _10112);
                                                            uint _10657;
                                                            if ((_9953 & 131072u) != 0u)
                                                            {
                                                                _10657 = 0u;
                                                            }
                                                            else
                                                            {
                                                                uint _10116 = _9872 + 192u;
                                                                uint _10117 = _10116 + _9897;
                                                                uint _10125 = asuint(asfloat(heap_ByteAddressBuffer(_9885).Load<uint>((min(((_10117 < _9897) ? _10116 : _10117), 2147483584u) >> 2u) * 4)));
                                                                uint _10126 = _10116 + 4u;
                                                                uint _10127 = _10126 + _9897;
                                                                uint _10135 = asuint(asfloat(heap_ByteAddressBuffer(_9885).Load<uint>((min(((_10127 < _9897) ? _10126 : _10127), 2147483584u) >> 2u) * 4)));
                                                                uint _10136 = _10116 + 8u;
                                                                uint _10137 = _10136 + _9897;
                                                                uint _10145 = asuint(asfloat(heap_ByteAddressBuffer(_9885).Load<uint>((min(((_10137 < _9897) ? _10136 : _10137), 2147483584u) >> 2u) * 4)));
                                                                uint _10146 = _10116 + 12u;
                                                                uint _10147 = _10146 + _9897;
                                                                uint _10155 = asuint(asfloat(heap_ByteAddressBuffer(_9885).Load<uint>((min(((_10147 < _9897) ? _10146 : _10147), 2147483584u) >> 2u) * 4)));
                                                                uint _10156 = _9872 + 224u;
                                                                uint _10157 = _10156 + _9897;
                                                                uint _10165 = asuint(asfloat(heap_ByteAddressBuffer(_9885).Load<uint>((min(((_10157 < _9897) ? _10156 : _10157), 2147483584u) >> 2u) * 4)));
                                                                uint _10166 = _10156 + 4u;
                                                                uint _10167 = _10166 + _9897;
                                                                uint _10175 = asuint(asfloat(heap_ByteAddressBuffer(_9885).Load<uint>((min(((_10167 < _9897) ? _10166 : _10167), 2147483584u) >> 2u) * 4)));
                                                                uint _10176 = _10156 + 8u;
                                                                uint _10177 = _10176 + _9897;
                                                                uint _10185 = asuint(asfloat(heap_ByteAddressBuffer(_9885).Load<uint>((min(((_10177 < _9897) ? _10176 : _10177), 2147483584u) >> 2u) * 4)));
                                                                uint _10186 = _10156 + 12u;
                                                                uint _10187 = _10186 + _9897;
                                                                uint _10195 = asuint(asfloat(heap_ByteAddressBuffer(_9885).Load<uint>((min(((_10187 < _9897) ? _10186 : _10187), 2147483584u) >> 2u) * 4)));
                                                                uint _10196 = _9872 + 256u;
                                                                uint _10197 = _10196 + _9897;
                                                                uint _10205 = asuint(asfloat(heap_ByteAddressBuffer(_9885).Load<uint>((min(((_10197 < _9897) ? _10196 : _10197), 2147483584u) >> 2u) * 4)));
                                                                uint _10206 = _10196 + 4u;
                                                                uint _10207 = _10206 + _9897;
                                                                uint _10215 = asuint(asfloat(heap_ByteAddressBuffer(_9885).Load<uint>((min(((_10207 < _9897) ? _10206 : _10207), 2147483584u) >> 2u) * 4)));
                                                                uint _10216 = _10196 + 8u;
                                                                uint _10217 = _10216 + _9897;
                                                                uint _10225 = asuint(asfloat(heap_ByteAddressBuffer(_9885).Load<uint>((min(((_10217 < _9897) ? _10216 : _10217), 2147483584u) >> 2u) * 4)));
                                                                uint _10226 = _10196 + 12u;
                                                                uint _10227 = _10226 + _9897;
                                                                uint _10235 = asuint(asfloat(heap_ByteAddressBuffer(_9885).Load<uint>((min(((_10227 < _9897) ? _10226 : _10227), 2147483584u) >> 2u) * 4)));
                                                                uint _10236 = _9872 + 288u;
                                                                uint _10237 = _10236 + _9897;
                                                                uint _10245 = asuint(asfloat(heap_ByteAddressBuffer(_9885).Load<uint>((min(((_10237 < _9897) ? _10236 : _10237), 2147483584u) >> 2u) * 4)));
                                                                uint _10246 = _10236 + 4u;
                                                                uint _10247 = _10246 + _9897;
                                                                uint _10255 = asuint(asfloat(heap_ByteAddressBuffer(_9885).Load<uint>((min(((_10247 < _9897) ? _10246 : _10247), 2147483584u) >> 2u) * 4)));
                                                                uint _10256 = _10236 + 8u;
                                                                uint _10257 = _10256 + _9897;
                                                                uint _10265 = asuint(asfloat(heap_ByteAddressBuffer(_9885).Load<uint>((min(((_10257 < _9897) ? _10256 : _10257), 2147483584u) >> 2u) * 4)));
                                                                uint _10266 = _10236 + 12u;
                                                                uint _10267 = _10266 + _9897;
                                                                uint _10275 = asuint(asfloat(heap_ByteAddressBuffer(_9885).Load<uint>((min(((_10267 < _9897) ? _10266 : _10267), 2147483584u) >> 2u) * 4)));
                                                                uint _10276 = _9872 + 320u;
                                                                uint _10277 = _10276 + _9897;
                                                                uint _10285 = asuint(asfloat(heap_ByteAddressBuffer(_9885).Load<uint>((min(((_10277 < _9897) ? _10276 : _10277), 2147483584u) >> 2u) * 4)));
                                                                uint _10286 = _10276 + 4u;
                                                                uint _10287 = _10286 + _9897;
                                                                uint _10295 = asuint(asfloat(heap_ByteAddressBuffer(_9885).Load<uint>((min(((_10287 < _9897) ? _10286 : _10287), 2147483584u) >> 2u) * 4)));
                                                                uint _10296 = _10276 + 8u;
                                                                uint _10297 = _10296 + _9897;
                                                                uint _10305 = asuint(asfloat(heap_ByteAddressBuffer(_9885).Load<uint>((min(((_10297 < _9897) ? _10296 : _10297), 2147483584u) >> 2u) * 4)));
                                                                uint _10306 = _10276 + 12u;
                                                                uint _10307 = _10306 + _9897;
                                                                uint _10315 = asuint(asfloat(heap_ByteAddressBuffer(_9885).Load<uint>((min(((_10307 < _9897) ? _10306 : _10307), 2147483584u) >> 2u) * 4)));
                                                                uint _10316 = _9872 + 352u;
                                                                uint _10317 = _10316 + _9897;
                                                                uint _10325 = asuint(asfloat(heap_ByteAddressBuffer(_9885).Load<uint>((min(((_10317 < _9897) ? _10316 : _10317), 2147483584u) >> 2u) * 4)));
                                                                uint _10326 = _10316 + 4u;
                                                                uint _10327 = _10326 + _9897;
                                                                uint _10335 = asuint(asfloat(heap_ByteAddressBuffer(_9885).Load<uint>((min(((_10327 < _9897) ? _10326 : _10327), 2147483584u) >> 2u) * 4)));
                                                                uint _10336 = _10316 + 8u;
                                                                uint _10337 = _10336 + _9897;
                                                                uint _10345 = asuint(asfloat(heap_ByteAddressBuffer(_9885).Load<uint>((min(((_10337 < _9897) ? _10336 : _10337), 2147483584u) >> 2u) * 4)));
                                                                uint _10346 = _10316 + 12u;
                                                                uint _10347 = _10346 + _9897;
                                                                uint _10355 = asuint(asfloat(heap_ByteAddressBuffer(_9885).Load<uint>((min(((_10347 < _9897) ? _10346 : _10347), 2147483584u) >> 2u) * 4)));
                                                                uint _10356 = _9872 + 384u;
                                                                uint _10357 = _10356 + _9897;
                                                                uint _10365 = asuint(asfloat(heap_ByteAddressBuffer(_9885).Load<uint>((min(((_10357 < _9897) ? _10356 : _10357), 2147483584u) >> 2u) * 4)));
                                                                uint _10366 = _10356 + 4u;
                                                                uint _10367 = _10366 + _9897;
                                                                uint _10375 = asuint(asfloat(heap_ByteAddressBuffer(_9885).Load<uint>((min(((_10367 < _9897) ? _10366 : _10367), 2147483584u) >> 2u) * 4)));
                                                                uint _10376 = _10356 + 8u;
                                                                uint _10377 = _10376 + _9897;
                                                                uint _10385 = asuint(asfloat(heap_ByteAddressBuffer(_9885).Load<uint>((min(((_10377 < _9897) ? _10376 : _10377), 2147483584u) >> 2u) * 4)));
                                                                uint _10386 = _10356 + 12u;
                                                                uint _10387 = _10386 + _9897;
                                                                uint _10395 = asuint(asfloat(heap_ByteAddressBuffer(_9885).Load<uint>((min(((_10387 < _9897) ? _10386 : _10387), 2147483584u) >> 2u) * 4)));
                                                                uint _10404 = asuint(asfloat(table_lists.Load<uint>((min((((_160 + 992u) >> 5u) << 2u), 2147483584u) >> 2u) * 4)));
                                                                bool _10406 = (_10404 >> 31u) != 0u;
                                                                uint _10419 = _10406 ? (_10404 << 4u) : asuint(asfloat(view_shifts.Load<uint>((min((min(_10404, 2097151u) << 2u), 2147483584u) >> 2u) * 4)));
                                                                uint _10420 = 1804u + _10419;
                                                                uint _10447;
                                                                if ((asuint(asfloat(heap_ByteAddressBuffer(min(_10406 ? 606783u : _10404, 999999u)).Load<uint>((min(((_10420 < _10419) ? 1804u : _10420), 2147483584u) >> 2u) * 4))) & 2097152u) == 0u)
                                                                {
                                                                    _10447 = 1065353216u;
                                                                }
                                                                else
                                                                {
                                                                    uint _10437 = asuint(asfloat(heap_ByteAddressBuffer(_9885).Load<uint>((_9948 >> 2u) * 4)));
                                                                    _10447 = ((_10437 & 8388608u) == 0u) ? (((1u & (_10437 >> 22u)) == 1u) ? 0u : 1065353216u) : 1065353216u;
                                                                }
                                                                uint _10452 = asuint(asfloat(heap_ByteAddressBuffer(_9885).Load<uint>((_9948 >> 2u) * 4)));
                                                                uint _10456 = ((_10452 & 1048576u) == 0u) ? _10447 : 0u;
                                                                uint _10614;
                                                                if ((_10452 & 16777216u) == 0u)
                                                                {
                                                                    _10614 = _10456;
                                                                }
                                                                else
                                                                {
                                                                    uint _10460 = _9872 + 60u;
                                                                    uint _10461 = _10460 + _9897;
                                                                    uint _10469 = asuint(asfloat(heap_ByteAddressBuffer(_9885).Load<uint>((min(((_10461 < _9897) ? _10460 : _10461), 2147483584u) >> 2u) * 4)));
                                                                    uint _10592;
                                                                    if (_10469 < 16777216u)
                                                                    {
                                                                        _10592 = 1065353216u;
                                                                    }
                                                                    else
                                                                    {
                                                                        uint _10471 = _9872 + 160u;
                                                                        uint _10472 = _10469 >> 24u;
                                                                        uint _10474 = _10471 + _9897;
                                                                        float _10481 = asfloat(heap_ByteAddressBuffer(_9885).Load<uint>((min(((_10474 < _9897) ? _10471 : _10474), 2147483584u) >> 2u) * 4));
                                                                        uint _10482 = asuint(_10481);
                                                                        uint _10483 = _10471 + 4u;
                                                                        uint _10484 = _10483 + _9897;
                                                                        float _10491 = asfloat(heap_ByteAddressBuffer(_9885).Load<uint>((min(((_10484 < _9897) ? _10483 : _10484), 2147483584u) >> 2u) * 4));
                                                                        uint _10492 = asuint(_10491);
                                                                        uint _10493 = _10471 + 8u;
                                                                        uint _10494 = _10493 + _9897;
                                                                        float _10501 = asfloat(heap_ByteAddressBuffer(_9885).Load<uint>((min(((_10494 < _9897) ? _10493 : _10494), 2147483584u) >> 2u) * 4));
                                                                        uint _10502 = asuint(_10501);
                                                                        uint _10503 = _10471 + 12u;
                                                                        uint _10504 = _10503 + _9897;
                                                                        float _10511 = asfloat(heap_ByteAddressBuffer(_9885).Load<uint>((min(((_10504 < _9897) ? _10503 : _10504), 2147483584u) >> 2u) * 4));
                                                                        uint _10512 = asuint(_10511);
                                                                        precise float _10513 = _10491 * _10031;
                                                                        precise float _10517 = (-0.0f) - _10034;
                                                                        precise float _10518 = (-0.0f) - (((_10491 == 0.0f) || _10102) ? 0.0f : _10513);
                                                                        precise float _10520 = (-0.0f) - _10501;
                                                                        precise float _10522 = mad(_10520, _10047, mad(_10481, _10517, _10518)) + _10511;
                                                                        float _10523 = clamp(_10522, 0.0f, 1.0f);
                                                                        precise float _10524 = _10523 * _10523;
                                                                        uint _10525 = asuint(_10524);
                                                                        uint _17866;
                                                                        if (_10472 < 2u)
                                                                        {
                                                                            _17866 = _10525;
                                                                        }
                                                                        else
                                                                        {
                                                                            uint _10526 = 0u;
                                                                            uint _10528 = 1u;
                                                                            uint _10530 = _10525;
                                                                            uint _10527;
                                                                            uint _10529;
                                                                            uint _10531;
                                                                            bool _10591;
                                                                            for (;;)
                                                                            {
                                                                                bool _10532 = _10528 == 1u;
                                                                                bool _10537 = _10528 == 2u;
                                                                                bool _10539 = _10528 == 3u;
                                                                                bool _10541 = _10528 == 4u;
                                                                                bool _10543 = _10528 == 5u;
                                                                                bool _10545 = _10528 == 6u;
                                                                                bool _10547 = _10528 == 7u;
                                                                                precise float _10555 = (-0.0f) - _10031;
                                                                                float _10556 = asfloat(_10547 ? _10375 : (_10545 ? _10335 : (_10543 ? _10295 : (_10541 ? _10255 : (_10539 ? _10215 : (_10537 ? _10175 : (_10532 ? _10135 : _10492)))))));
                                                                                precise float _10557 = _10555 * _10556;
                                                                                precise float _10570 = (-0.0f) - _10047;
                                                                                _10529 = _10528 + 1u;
                                                                                precise float _10580 = mad(_10570, asfloat(_10547 ? _10385 : (_10545 ? _10345 : (_10543 ? _10305 : (_10541 ? _10265 : (_10539 ? _10225 : (_10537 ? _10185 : (_10532 ? _10145 : _10502))))))), mad(_10517, asfloat(_10547 ? _10365 : (_10545 ? _10325 : (_10543 ? _10285 : (_10541 ? _10245 : (_10539 ? _10205 : (_10537 ? _10165 : (_10532 ? _10125 : _10482))))))), ((_10555 == 0.0f) || (_10556 == 0.0f)) ? 0.0f : _10557)) + asfloat(_10547 ? _10395 : (_10545 ? _10355 : (_10543 ? _10315 : (_10541 ? _10275 : (_10539 ? _10235 : (_10537 ? _10195 : (_10532 ? _10155 : _10512)))))));
                                                                                float _10581 = clamp(_10580, 0.0f, 1.0f);
                                                                                precise float _10583 = _10581 * _10581;
                                                                                float _10584 = asfloat(_10530);
                                                                                precise float _10585 = _10583 * _10584;
                                                                                _10531 = asuint(((_10583 == 0.0f) || (_10584 == 0.0f)) ? 0.0f : _10585);
                                                                                _10527 = _10526 + 1u;
                                                                                _10591 = (_10529 >= _10472) || (_10527 >= 4096u);
                                                                                if (_10591)
                                                                                {
                                                                                    break;
                                                                                }
                                                                                else
                                                                                {
                                                                                    _10526 = _10527;
                                                                                    _10528 = _10529;
                                                                                    _10530 = _10531;
                                                                                    continue;
                                                                                }
                                                                            }
                                                                            _17866 = _10531;
                                                                        }
                                                                        _10592 = _17866;
                                                                    }
                                                                    precise float _10594 = 1.0f - asfloat(_10592);
                                                                    float _10606 = asfloat(_10456);
                                                                    float _10607 = asfloat(((1u & (asuint(asfloat(heap_ByteAddressBuffer(_9885).Load<uint>((_9948 >> 2u) * 4))) >> 27u)) == 1u) ? asuint(_10594) : _10592);
                                                                    precise float _10608 = _10606 * _10607;
                                                                    _10614 = asuint(((_10606 == 0.0f) || (_10607 == 0.0f)) ? 0.0f : _10608);
                                                                }
                                                                precise float _10615 = 4.9999998736893758177757263183594e-06f * _9713;
                                                                float _10618 = (_9713 == 0.0f) ? 0.0f : _10615;
                                                                uint _10619 = asuint(_10618);
                                                                precise float _10632 = 1.0f / ((((953267991u | _10619) & 2147483647u) == 0u) ? asfloat(953267991u & _10619) : max(9.9999997473787516355514526367188e-05f, _10618));
                                                                precise float _10633 = _10039 * _10632;
                                                                float _10638 = clamp(((_10039 == 0.0f) || (_10632 == 0.0f)) ? 0.0f : _10633, 0.0f, 1.0f);
                                                                float2 _10643 = spvUnpackHalf2x16((32736u & (asuint(asfloat(heap_ByteAddressBuffer(_9885).Load<uint>((_9933 >> 2u) * 4))) >> 17u)) & 65535u);
                                                                float _10644 = _10643.x;
                                                                float _10645 = asfloat(_10614);
                                                                precise float _10646 = _10644 * _10645;
                                                                float _10650 = ((_10644 == 0.0f) || (_10645 == 0.0f)) ? 0.0f : _10646;
                                                                precise float _10651 = _10650 * _10638;
                                                                _10657 = asuint(((_10650 == 0.0f) || (_10638 == 0.0f)) ? 0.0f : _10651);
                                                            }
                                                            uint _10663 = asuint(asfloat(heap_ByteAddressBuffer(_9885).Load<uint>((_9948 >> 2u) * 4))) >> 30u;
                                                            float _10666 = asfloat(_10657);
                                                            uint _11684;
                                                            uint _11685;
                                                            uint _11686;
                                                            uint _11687;
                                                            uint _11688;
                                                            if ((0.0f < _10666) || (0.0f > _10666))
                                                            {
                                                                uint _10670 = _9872 + 56u;
                                                                precise float _10671 = _10056 * _10031;
                                                                precise float _10674 = 0.02500000037252902984619140625f * _9713;
                                                                float _10677 = (_9713 == 0.0f) ? 0.0f : _10674;
                                                                precise float _10678 = _10039 * _10039;
                                                                float _10680 = mad(_10060, _10047, mad(_10052, _10034, (_10077 || _10102) ? 0.0f : _10671));
                                                                uint _10681 = _10670 + _9897;
                                                                float _10688 = asfloat(heap_ByteAddressBuffer(_9885).Load<uint>((min(((_10681 < _9897) ? _10670 : _10681), 2147483584u) >> 2u) * 4));
                                                                uint _10689 = _10670 + 4u;
                                                                uint _10690 = _10689 + _9897;
                                                                uint _10699 = _9872 + 88u;
                                                                uint _10701 = _10699 + _9897;
                                                                float _10708 = asfloat(heap_ByteAddressBuffer(_9885).Load<uint>((min(((_10701 < _9897) ? _10699 : _10701), 2147483584u) >> 2u) * 4));
                                                                uint _10709 = _10699 + 4u;
                                                                uint _10710 = _10709 + _9897;
                                                                uint _10718 = asuint(asfloat(heap_ByteAddressBuffer(_9885).Load<uint>((min(((_10710 < _9897) ? _10709 : _10710), 2147483584u) >> 2u) * 4)));
                                                                float2 _10726 = spvUnpackHalf2x16(asuint(asfloat(heap_ByteAddressBuffer(_9885).Load<uint>((min(((_10690 < _9897) ? _10689 : _10690), 2147483584u) >> 2u) * 4))) & 65535u);
                                                                float _10727 = _10726.x;
                                                                float2 _10729 = spvUnpackHalf2x16(asuint(asfloat(heap_ByteAddressBuffer(_9885).Load<uint>((min(((_9925 < _9897) ? _9924 : _9925), 2147483584u) >> 2u) * 4))) & 65535u);
                                                                float _10730 = _10729.x;
                                                                uint _11598;
                                                                uint _11599;
                                                                if (_10663 != 1u)
                                                                {
                                                                    uint _11045;
                                                                    uint _11046;
                                                                    bool _17766;
                                                                    uint _17858;
                                                                    uint _17862;
                                                                    if (_10663 != 0u)
                                                                    {
                                                                        uint _17857;
                                                                        uint _17861;
                                                                        uint _17864;
                                                                        uint _17865;
                                                                        bool _18017;
                                                                        if (_10663 != 2u)
                                                                        {
                                                                            uint _17856;
                                                                            uint _17860;
                                                                            if ((-0.0f) > _10680)
                                                                            {
                                                                                precise float _11061 = _10075 * _10031;
                                                                                precise float _11064 = _10095 * _10031;
                                                                                bool _11065 = _10095 == 0.0f;
                                                                                precise float _11068 = 0.0f - _10039;
                                                                                precise float _11070 = _10730 * _10061;
                                                                                float _11074 = ((_10730 == 0.0f) || (_10061 == 0.0f)) ? 0.0f : _11070;
                                                                                precise float _11075 = (-0.0f) - _10034;
                                                                                precise float _11076 = (-0.0f) - ((_10087 || _10102) ? 0.0f : _11061);
                                                                                precise float _11078 = (-0.0f) - ((_11065 || _10102) ? 0.0f : _11064);
                                                                                float _11081 = clamp(mad(_10061, _10727, _10688), 0.0f, 1.0f);
                                                                                precise float _11083 = (-0.0f) - _10047;
                                                                                float _11084 = mad(_11083, _10066, mad(_11075, _10071, _11076));
                                                                                float _11085 = mad(_11083, _10115, mad(_11075, _10094, _11078));
                                                                                uint _11090 = asuint(asfloat(heap_ByteAddressBuffer(_9885).Load<uint>((_9958 >> 2u) * 4)));
                                                                                bool _11097 = 0.0f <= _11084;
                                                                                precise float _11098 = (-0.0f) - _11085;
                                                                                precise float _11099 = (-0.0f) - _10031;
                                                                                precise float _11102 = _10039 * _10075;
                                                                                bool _11103 = _10039 == 0.0f;
                                                                                float _11105 = (_11103 || _10087) ? 0.0f : _11102;
                                                                                precise float _11109 = (-0.0f) - asfloat(_11097 ? asuint(_10039) : asuint(_11068));
                                                                                float _11110 = mad(_11109, _10075, mad(_11098, _10095, _11099));
                                                                                float _11111 = mad(_11109, _10071, mad(_11098, _10094, _11075));
                                                                                float _11112 = mad(_11109, _10066, mad(_11098, _10115, _11083));
                                                                                precise float _11113 = _10708 * _10666;
                                                                                float _11117 = ((_10708 == 0.0f) || (_10666 == 0.0f)) ? 0.0f : _11113;
                                                                                precise float _11118 = (-0.0f) - _11074;
                                                                                precise float _11121 = _11110 * _11110;
                                                                                precise float _11130 = _11117 * _11081;
                                                                                float _11134 = ((_11117 == 0.0f) || (_11081 == 0.0f)) ? 0.0f : _11130;
                                                                                float _11136 = rsqrt(mad(_11112, _11112, mad(_11111, _11111, _11121)));
                                                                                precise float _11137 = _11136 * _11110;
                                                                                bool _11138 = _11136 == 0.0f;
                                                                                float _11141 = (_11138 || (_11110 == 0.0f)) ? 0.0f : _11137;
                                                                                precise float _11142 = _11136 * _11111;
                                                                                precise float _11146 = _11136 * _11112;
                                                                                precise float _11150 = (-0.0f) - _11084;
                                                                                precise float _11152 = _10075 * _11141;
                                                                                float _11157 = mad(_10066, (_11138 || (_11112 == 0.0f)) ? 0.0f : _11146, mad(_10071, (_11138 || (_11111 == 0.0f)) ? 0.0f : _11142, (_10087 || (_11141 == 0.0f)) ? 0.0f : _11152));
                                                                                precise float _11158 = (-0.0f) - _11157;
                                                                                bool _11160 = 0.0f <= _11085;
                                                                                precise float _11161 = 0.0f - _10043;
                                                                                float _11164 = clamp(mad(_11097 ? _11158 : _11157, spvUnpackHalf2x16(_11090 & 65535u).x, spvUnpackHalf2x16((_11090 >> 16u) & 65535u).x), 0.0f, 1.0f);
                                                                                precise float _11165 = _10039 * _10071;
                                                                                float _11167 = (_11103 || _10083) ? 0.0f : _11165;
                                                                                precise float _11171 = _10043 * _10094;
                                                                                bool _11172 = _10043 == 0.0f;
                                                                                float _11175 = (_11172 || (_10094 == 0.0f)) ? 0.0f : _11171;
                                                                                precise float _11177 = (-0.0f) - asfloat(_11160 ? asuint(_10043) : asuint(_11161));
                                                                                float _11178 = mad(_11177, _10095, mad(_11150, _10075, _11099));
                                                                                float _11179 = mad(_11177, _10094, mad(_11150, _10071, _11075));
                                                                                float _11180 = mad(_11177, _10115, mad(_11150, _10066, _11083));
                                                                                precise float _11181 = (-2.0f) * _11164;
                                                                                precise float _11182 = _11181 + 3.0f;
                                                                                precise float _11183 = _11178 * _11178;
                                                                                precise float _11184 = _11134 * _11182;
                                                                                float _11188 = ((_11134 == 0.0f) || (_11182 == 0.0f)) ? 0.0f : _11184;
                                                                                float _11191 = rsqrt(mad(_11180, _11180, mad(_11179, _11179, _11183)));
                                                                                precise float _11192 = _11191 * _11178;
                                                                                bool _11193 = _11191 == 0.0f;
                                                                                float _11196 = (_11193 || (_11178 == 0.0f)) ? 0.0f : _11192;
                                                                                precise float _11197 = _11191 * _11179;
                                                                                precise float _11201 = _11191 * _11180;
                                                                                precise float _11205 = _10095 * _11196;
                                                                                precise float _11209 = _10031 - _11105;
                                                                                precise float _11211 = _10034 - _11167;
                                                                                float _11212 = mad(_10115, (_11193 || (_11180 == 0.0f)) ? 0.0f : _11201, mad(_10094, (_11193 || (_11179 == 0.0f)) ? 0.0f : _11197, (_11065 || (_11196 == 0.0f)) ? 0.0f : _11205));
                                                                                precise float _11213 = _11211 - _11175;
                                                                                precise float _11214 = (-0.0f) - _11212;
                                                                                float _11217 = clamp(mad(_11160 ? _11214 : _11212, spvUnpackHalf2x16(_9987 & 65535u).x, spvUnpackHalf2x16((_9987 >> 16u) & 65535u).x), 0.0f, 1.0f);
                                                                                precise float _11218 = _10039 * _10066;
                                                                                float _11220 = (_11103 || _10078) ? 0.0f : _11218;
                                                                                precise float _11221 = _11167 - _11175;
                                                                                precise float _11222 = _11167 + _10034;
                                                                                precise float _11223 = _10043 * _10095;
                                                                                float _11225 = (_11172 || _11065) ? 0.0f : _11223;
                                                                                precise float _11226 = _11209 - _11225;
                                                                                precise float _11227 = _10043 * _10115;
                                                                                float _11230 = (_11172 || (_10115 == 0.0f)) ? 0.0f : _11227;
                                                                                precise float _11231 = _11175 + _11222;
                                                                                precise float _11232 = _11105 + _10031;
                                                                                precise float _11233 = _11220 - _11230;
                                                                                precise float _11234 = _10047 - _11220;
                                                                                precise float _11235 = _11105 - _11225;
                                                                                precise float _11236 = _11225 + _11232;
                                                                                precise float _11237 = _11220 + _10047;
                                                                                precise float _11238 = _11233 + _10047;
                                                                                precise float _11239 = _10047 - _11233;
                                                                                precise float _11240 = _11226 * _11226;
                                                                                precise float _11241 = _11234 - _11230;
                                                                                precise float _11242 = _11235 + _10031;
                                                                                precise float _11244 = _11221 + _10034;
                                                                                precise float _11245 = _11230 + _11237;
                                                                                precise float _11246 = _10031 - _11235;
                                                                                precise float _11247 = _10034 - _11221;
                                                                                float _11249 = mad(_11217, -2.0f, 3.0f);
                                                                                float _11250 = rsqrt(mad(_11241, _11241, mad(_11213, _11213, _11240)));
                                                                                precise float _11251 = _11188 * _11249;
                                                                                float _11255 = ((_11188 == 0.0f) || (_11249 == 0.0f)) ? 0.0f : _11251;
                                                                                precise float _11256 = _11250 * _11213;
                                                                                bool _11257 = _11250 == 0.0f;
                                                                                float _11260 = (_11257 || (_11213 == 0.0f)) ? 0.0f : _11256;
                                                                                precise float _11261 = _11250 * _11226;
                                                                                float _11264 = (_11257 || (_11226 == 0.0f)) ? 0.0f : _11261;
                                                                                precise float _11265 = _11250 * _11241;
                                                                                float _11268 = (_11257 || (_11241 == 0.0f)) ? 0.0f : _11265;
                                                                                precise float _11269 = _11242 * _11242;
                                                                                float _11272 = rsqrt(mad(_11238, _11238, mad(_11244, _11244, _11269)));
                                                                                precise float _11273 = _11272 * _11244;
                                                                                bool _11274 = _11272 == 0.0f;
                                                                                float _11277 = (_11274 || (_11244 == 0.0f)) ? 0.0f : _11273;
                                                                                precise float _11278 = _11272 * _11238;
                                                                                float _11281 = (_11274 || (_11238 == 0.0f)) ? 0.0f : _11278;
                                                                                precise float _11282 = _11272 * _11242;
                                                                                float _11285 = (_11274 || (_11242 == 0.0f)) ? 0.0f : _11282;
                                                                                precise float _11286 = _11236 * _11236;
                                                                                precise float _11287 = _11277 * _11264;
                                                                                bool _11288 = _11277 == 0.0f;
                                                                                bool _11289 = _11264 == 0.0f;
                                                                                precise float _11292 = _11281 * _11260;
                                                                                bool _11293 = _11281 == 0.0f;
                                                                                bool _11294 = _11260 == 0.0f;
                                                                                precise float _11298 = (-0.0f) - ((_11288 || _11289) ? 0.0f : _11287);
                                                                                float _11299 = mad(_11285, _11260, _11298);
                                                                                precise float _11300 = (-0.0f) - ((_11293 || _11294) ? 0.0f : _11292);
                                                                                float _11301 = mad(_11277, _11268, _11300);
                                                                                precise float _11303 = _11301 * _11301;
                                                                                float _11304 = rsqrt(mad(_11245, _11245, mad(_11231, _11231, _11286)));
                                                                                precise float _11305 = _11304 * _11245;
                                                                                bool _11306 = _11304 == 0.0f;
                                                                                float _11309 = (_11306 || (_11245 == 0.0f)) ? 0.0f : _11305;
                                                                                precise float _11310 = _11304 * _11231;
                                                                                float _11313 = (_11306 || (_11231 == 0.0f)) ? 0.0f : _11310;
                                                                                precise float _11314 = _11304 * _11236;
                                                                                float _11317 = (_11306 || (_11236 == 0.0f)) ? 0.0f : _11314;
                                                                                precise float _11318 = _11246 * _11246;
                                                                                precise float _11319 = _11309 * _11277;
                                                                                bool _11320 = _11309 == 0.0f;
                                                                                float _11325 = rsqrt(mad(_11239, _11239, mad(_11247, _11247, _11318)));
                                                                                precise float _11326 = _11325 * _11247;
                                                                                bool _11327 = _11325 == 0.0f;
                                                                                float _11330 = (_11327 || (_11247 == 0.0f)) ? 0.0f : _11326;
                                                                                precise float _11331 = _11325 * _11246;
                                                                                float _11334 = (_11327 || (_11246 == 0.0f)) ? 0.0f : _11331;
                                                                                precise float _11335 = _11325 * _11239;
                                                                                float _11338 = (_11327 || (_11239 == 0.0f)) ? 0.0f : _11335;
                                                                                precise float _11339 = _11285 * _11268;
                                                                                bool _11340 = _11285 == 0.0f;
                                                                                bool _11341 = _11268 == 0.0f;
                                                                                precise float _11344 = (-0.0f) - ((_11340 || _11341) ? 0.0f : _11339);
                                                                                float _11345 = mad(_11281, _11264, _11344);
                                                                                float _11348 = rsqrt(mad(_11299, _11299, mad(_11345, _11345, _11303)));
                                                                                precise float _11349 = _11348 * _11345;
                                                                                bool _11350 = _11348 == 0.0f;
                                                                                float _11353 = (_11350 || (_11345 == 0.0f)) ? 0.0f : _11349;
                                                                                precise float _11354 = _11348 * _11301;
                                                                                float _11357 = (_11350 || (_11301 == 0.0f)) ? 0.0f : _11354;
                                                                                precise float _11358 = _11348 * _11299;
                                                                                float _11361 = (_11350 || (_11299 == 0.0f)) ? 0.0f : _11358;
                                                                                precise float _11362 = _11317 * _11281;
                                                                                bool _11363 = _11317 == 0.0f;
                                                                                precise float _11366 = (-0.0f) - ((_11320 || _11288) ? 0.0f : _11319);
                                                                                float _11367 = mad(_11313, _11281, _11366);
                                                                                precise float _11368 = _11338 * _11313;
                                                                                bool _11369 = _11338 == 0.0f;
                                                                                bool _11370 = _11313 == 0.0f;
                                                                                precise float _11373 = (-0.0f) - ((_11363 || _11293) ? 0.0f : _11362);
                                                                                float _11374 = mad(_11309, _11285, _11373);
                                                                                precise float _11375 = _11313 * _11285;
                                                                                precise float _11378 = (-0.0f) - ((_11370 || _11340) ? 0.0f : _11375);
                                                                                float _11379 = mad(_11317, _11277, _11378);
                                                                                precise float _11380 = _11367 * _11367;
                                                                                float _11383 = rsqrt(mad(_11379, _11379, mad(_11374, _11374, _11380)));
                                                                                precise float _11384 = _11383 * _11374;
                                                                                bool _11385 = _11383 == 0.0f;
                                                                                float _11388 = (_11385 || (_11374 == 0.0f)) ? 0.0f : _11384;
                                                                                precise float _11389 = _11383 * _11367;
                                                                                float _11392 = (_11385 || (_11367 == 0.0f)) ? 0.0f : _11389;
                                                                                precise float _11393 = _11383 * _11379;
                                                                                float _11396 = (_11385 || (_11379 == 0.0f)) ? 0.0f : _11393;
                                                                                precise float _11397 = _11334 * _11309;
                                                                                bool _11398 = _11334 == 0.0f;
                                                                                precise float _11401 = (-0.0f) - ((_11369 || _11370) ? 0.0f : _11368);
                                                                                float _11402 = mad(_11330, _11309, _11401);
                                                                                precise float _11403 = (-0.0f) - ((_11398 || _11320) ? 0.0f : _11397);
                                                                                float _11404 = mad(_11338, _11317, _11403);
                                                                                precise float _11405 = _11330 * _11317;
                                                                                bool _11406 = _11330 == 0.0f;
                                                                                precise float _11409 = (-0.0f) - ((_11406 || _11363) ? 0.0f : _11405);
                                                                                float _11410 = mad(_11334, _11313, _11409);
                                                                                precise float _11411 = _11402 * _11402;
                                                                                float _11414 = rsqrt(mad(_11410, _11410, mad(_11404, _11404, _11411)));
                                                                                precise float _11415 = _11414 * _11404;
                                                                                bool _11416 = _11414 == 0.0f;
                                                                                float _11419 = (_11416 || (_11404 == 0.0f)) ? 0.0f : _11415;
                                                                                precise float _11420 = _11414 * _11402;
                                                                                float _11423 = (_11416 || (_11402 == 0.0f)) ? 0.0f : _11420;
                                                                                precise float _11424 = _11414 * _11410;
                                                                                float _11427 = (_11416 || (_11410 == 0.0f)) ? 0.0f : _11424;
                                                                                precise float _11428 = _11338 * _11264;
                                                                                precise float _11431 = (-0.0f) - ((_11369 || _11289) ? 0.0f : _11428);
                                                                                float _11432 = mad(_11334, _11268, _11431);
                                                                                precise float _11433 = _11330 * _11268;
                                                                                precise float _11436 = _11334 * _11260;
                                                                                precise float _11439 = (-0.0f) - ((_11406 || _11341) ? 0.0f : _11433);
                                                                                float _11440 = mad(_11338, _11260, _11439);
                                                                                precise float _11441 = (-0.0f) - ((_11398 || _11294) ? 0.0f : _11436);
                                                                                float _11442 = mad(_11330, _11264, _11441);
                                                                                precise float _11443 = _11440 * _11440;
                                                                                float _11446 = rsqrt(mad(_11442, _11442, mad(_11432, _11432, _11443)));
                                                                                precise float _11447 = _11446 * _11432;
                                                                                bool _11448 = _11446 == 0.0f;
                                                                                float _11451 = (_11448 || (_11432 == 0.0f)) ? 0.0f : _11447;
                                                                                precise float _11452 = _11446 * _11440;
                                                                                float _11455 = (_11448 || (_11440 == 0.0f)) ? 0.0f : _11452;
                                                                                precise float _11456 = _11446 * _11442;
                                                                                float _11459 = (_11448 || (_11442 == 0.0f)) ? 0.0f : _11456;
                                                                                precise float _11460 = _11357 * _11392;
                                                                                bool _11461 = _11357 == 0.0f;
                                                                                bool _11462 = _11392 == 0.0f;
                                                                                float _11466 = mad(_11361, _11396, mad(_11353, _11388, (_11461 || _11462) ? 0.0f : _11460));
                                                                                float _11467 = abs(_11466);
                                                                                precise float _11471 = 1.0f - _11467;
                                                                                float _11475 = sqrt(_11471);
                                                                                float _11480 = mad(mad(mad(mad(mad(-0.0043601323850452899932861328125f, _11467, 0.01946746744215488433837890625f), _11467, -0.04513026773929595947265625f), _11467, 0.0879730880260467529296875f), _11467, -0.21453292667865753173828125f), _11467, 1.57079637050628662109375f);
                                                                                precise float _11482 = _11480 * _11475;
                                                                                precise float _11488 = (-0.0f) - _11480;
                                                                                precise float _11492 = _11392 * _11423;
                                                                                bool _11493 = _11423 == 0.0f;
                                                                                float _11498 = mad(_11396, _11427, mad(_11388, _11419, (_11462 || _11493) ? 0.0f : _11492));
                                                                                float _11499 = abs(_11498);
                                                                                precise float _11501 = 1.0f - _11499;
                                                                                float _11504 = sqrt(_11501);
                                                                                float _11507 = mad(mad(mad(mad(mad(-0.0043601323850452899932861328125f, _11499, 0.01946746744215488433837890625f), _11499, -0.04513026773929595947265625f), _11499, 0.0879730880260467529296875f), _11499, -0.21453292667865753173828125f), _11499, 1.57079637050628662109375f);
                                                                                precise float _11508 = _11507 * _11504;
                                                                                precise float _11514 = (-0.0f) - _11507;
                                                                                precise float _11517 = _11423 * _11455;
                                                                                bool _11518 = _11455 == 0.0f;
                                                                                precise float _11521 = _11455 * _11357;
                                                                                float _11527 = mad(_11427, _11459, mad(_11419, _11451, (_11493 || _11518) ? 0.0f : _11517));
                                                                                float _11528 = mad(_11459, _11361, mad(_11451, _11353, (_11518 || _11461) ? 0.0f : _11521));
                                                                                float _11529 = abs(_11527);
                                                                                precise float _11531 = 1.0f - _11529;
                                                                                float _11532 = abs(_11528);
                                                                                precise float _11534 = 1.0f - _11532;
                                                                                float _11537 = sqrt(_11531);
                                                                                float _11540 = sqrt(_11534);
                                                                                float _11544 = mad(mad(mad(mad(mad(-0.0043601323850452899932861328125f, _11529, 0.01946746744215488433837890625f), _11529, -0.04513026773929595947265625f), _11529, 0.0879730880260467529296875f), _11529, -0.21453292667865753173828125f), _11529, 1.57079637050628662109375f);
                                                                                float _11545 = mad(mad(mad(mad(mad(-0.0043601323850452899932861328125f, _11532, 0.01946746744215488433837890625f), _11532, -0.04513026773929595947265625f), _11532, 0.0879730880260467529296875f), _11532, -0.21453292667865753173828125f), _11532, 1.57079637050628662109375f);
                                                                                precise float _11546 = _11544 * _11537;
                                                                                precise float _11552 = (-0.0f) - _11544;
                                                                                precise float _11555 = _11545 * _11540;
                                                                                precise float _11561 = (-0.0f) - _11545;
                                                                                precise float _11567 = (-6.283185482025146484375f) + asfloat(((-0.0f) > _11466) ? asuint(((_11480 == 0.0f) || (_11475 == 0.0f)) ? 0.0f : _11482) : asuint(mad(_11488, _11475, 3.1415927410125732421875f)));
                                                                                precise float _11571 = _11567 + asfloat(((-0.0f) > _11498) ? asuint(((_11507 == 0.0f) || (_11504 == 0.0f)) ? 0.0f : _11508) : asuint(mad(_11514, _11504, 3.1415927410125732421875f)));
                                                                                precise float _11573 = _11571 + asfloat(((-0.0f) > _11527) ? asuint(((_11544 == 0.0f) || (_11537 == 0.0f)) ? 0.0f : _11546) : asuint(mad(_11552, _11537, 3.1415927410125732421875f)));
                                                                                precise float _11575 = _11573 + asfloat(((-0.0f) > _11528) ? asuint(((_11545 == 0.0f) || (_11540 == 0.0f)) ? 0.0f : _11555) : asuint(mad(_11561, _11540, 3.1415927410125732421875f)));
                                                                                precise float _11577 = clamp(mad(_11118, _11074, 1.0f), 0.0f, 1.0f) * _11164;
                                                                                float _11581 = ((asuint(_11575) & 2147483647u) == 0u) ? 0.0f : max(0.0f, _11575);
                                                                                precise float _11583 = _11577 * _11217;
                                                                                precise float _11584 = _11583 * _11583;
                                                                                precise float _11585 = _11255 * _11584;
                                                                                float _11589 = ((_11255 == 0.0f) || (_11584 == 0.0f)) ? 0.0f : _11585;
                                                                                precise float _11590 = _11589 * _11581;
                                                                                _17856 = asuint(_11581);
                                                                                _17860 = asuint(((_11589 == 0.0f) || (_11581 == 0.0f)) ? 0.0f : _11590);
                                                                            }
                                                                            else
                                                                            {
                                                                                _17856 = _10032;
                                                                                _17860 = 0u;
                                                                            }
                                                                            _17857 = _17856;
                                                                            _17861 = _17860;
                                                                            _17864 = _114;
                                                                            _17865 = _114;
                                                                            _18017 = false;
                                                                        }
                                                                        else
                                                                        {
                                                                            precise float _10959 = 0.5f * _10043;
                                                                            bool _10960 = _10043 == 0.0f;
                                                                            float _10961 = _10960 ? 0.0f : _10959;
                                                                            precise float _10962 = _10052 * _10043;
                                                                            float _10964 = (_10091 || _10960) ? 0.0f : _10962;
                                                                            precise float _10965 = _10056 * _10043;
                                                                            float _10967 = (_10077 || _10960) ? 0.0f : _10965;
                                                                            precise float _10968 = _10060 * _10043;
                                                                            float _10970 = (_10082 || _10960) ? 0.0f : _10968;
                                                                            precise float _10971 = _10056 * _10961;
                                                                            bool _10972 = _10961 == 0.0f;
                                                                            precise float _10975 = _10052 * _10961;
                                                                            precise float _10978 = _10964 * _10964;
                                                                            precise float _10979 = _10967 * _10967;
                                                                            precise float _10980 = _10060 * _10961;
                                                                            precise float _10983 = _10970 * _10970;
                                                                            precise float _10984 = _10979 + _10978;
                                                                            precise float _10985 = _10983 + _10984;
                                                                            precise float _10986 = asfloat(heap_ByteAddressBuffer(_9885).Load<uint>((_9910 >> 2u) * 4)) - ((_10077 || _10972) ? 0.0f : _10971);
                                                                            precise float _10987 = asfloat(heap_ByteAddressBuffer(_9885).Load<uint>((_9901 >> 2u) * 4)) - ((_10091 || _10972) ? 0.0f : _10975);
                                                                            precise float _10988 = asfloat(heap_ByteAddressBuffer(_9885).Load<uint>((_9919 >> 2u) * 4)) - ((_10082 || _10972) ? 0.0f : _10980);
                                                                            precise float _10989 = 1.0f / _10985;
                                                                            precise float _10990 = _9641 - _10986;
                                                                            precise float _10991 = _9640 - _10987;
                                                                            precise float _10992 = _9642 - _10988;
                                                                            precise float _10993 = _10986 - _9641;
                                                                            precise float _10994 = _10987 - _9640;
                                                                            precise float _10995 = _10967 * _10990;
                                                                            precise float _11000 = _10988 - _9642;
                                                                            float _11002 = mad(_10970, _10992, mad(_10964, _10991, ((_10967 == 0.0f) || (_10990 == 0.0f)) ? 0.0f : _10995));
                                                                            precise float _11003 = _11002 * _10989;
                                                                            float _11008 = clamp(((_11002 == 0.0f) || (_10989 == 0.0f)) ? 0.0f : _11003, 0.0f, 1.0f);
                                                                            float _11009 = mad(_10967, _11008, _10993);
                                                                            float _11010 = mad(_10964, _11008, _10994);
                                                                            float _11011 = mad(_10970, _11008, _11000);
                                                                            precise float _11012 = _11009 * _11009;
                                                                            float _11014 = mad(_11011, _11011, mad(_11010, _11010, _11012));
                                                                            precise float _11015 = _10730 * _11014;
                                                                            float _11019 = ((_10730 == 0.0f) || (_11014 == 0.0f)) ? 0.0f : _11015;
                                                                            precise float _11020 = _11014 + _10677;
                                                                            float _11022 = clamp(mad(_10727, _11014, _10688), 0.0f, 1.0f);
                                                                            precise float _11023 = (-0.0f) - _11019;
                                                                            float _11025 = clamp(mad(_11023, _11019, 1.0f), 0.0f, 1.0f);
                                                                            precise float _11026 = 1.0f / _11020;
                                                                            precise float _11027 = _11025 * _11025;
                                                                            precise float _11028 = _11027 * _10666;
                                                                            float _11032 = ((_11027 == 0.0f) || (_10666 == 0.0f)) ? 0.0f : _11028;
                                                                            precise float _11033 = _10678 * _11026;
                                                                            precise float _11039 = _11032 * _11022;
                                                                            _17857 = _114;
                                                                            _17861 = _114;
                                                                            _17864 = asuint(((_11032 == 0.0f) || (_11022 == 0.0f)) ? 0.0f : _11039);
                                                                            _17865 = asuint(((_10678 == 0.0f) || (_11026 == 0.0f)) ? 0.0f : _11033);
                                                                            _18017 = true;
                                                                        }
                                                                        _17858 = _17857;
                                                                        _17862 = _17861;
                                                                        _11045 = _17864;
                                                                        _11046 = _17865;
                                                                        _17766 = _18017;
                                                                    }
                                                                    else
                                                                    {
                                                                        precise float _10916 = _10730 * _10061;
                                                                        float _10920 = ((_10730 == 0.0f) || (_10061 == 0.0f)) ? 0.0f : _10916;
                                                                        precise float _10921 = _10061 + _10677;
                                                                        float _10923 = clamp(mad(_10061, _10727, _10688), 0.0f, 1.0f);
                                                                        precise float _10924 = (-0.0f) - _10920;
                                                                        float _10926 = clamp(mad(_10924, _10920, 1.0f), 0.0f, 1.0f);
                                                                        precise float _10927 = 1.0f / _10921;
                                                                        precise float _10928 = _10926 * _10926;
                                                                        precise float _10929 = _10928 * _10666;
                                                                        float _10933 = ((_10928 == 0.0f) || (_10666 == 0.0f)) ? 0.0f : _10929;
                                                                        precise float _10934 = _10678 * _10927;
                                                                        precise float _10940 = _10933 * _10923;
                                                                        _17858 = _114;
                                                                        _17862 = _114;
                                                                        _11045 = asuint(((_10933 == 0.0f) || (_10923 == 0.0f)) ? 0.0f : _10940);
                                                                        _11046 = asuint(((_10678 == 0.0f) || (_10927 == 0.0f)) ? 0.0f : _10934);
                                                                        _17766 = true;
                                                                    }
                                                                    uint _17859;
                                                                    uint _17863;
                                                                    if (_17766)
                                                                    {
                                                                        float _11047 = asfloat(_11046);
                                                                        precise float _11048 = _10708 * _11047;
                                                                        float _11052 = ((_10708 == 0.0f) || (_11047 == 0.0f)) ? 0.0f : _11048;
                                                                        float _11053 = asfloat(_11045);
                                                                        precise float _11054 = _11052 * _11053;
                                                                        _17859 = _11045;
                                                                        _17863 = asuint(((_11052 == 0.0f) || (_11053 == 0.0f)) ? 0.0f : _11054);
                                                                    }
                                                                    else
                                                                    {
                                                                        _17859 = _17858;
                                                                        _17863 = _17862;
                                                                    }
                                                                    _11598 = _17859;
                                                                    _11599 = _17863;
                                                                }
                                                                else
                                                                {
                                                                    uint _10731 = _9872 + 64u;
                                                                    precise float _10732 = _10730 * _10061;
                                                                    float _10736 = ((_10730 == 0.0f) || (_10061 == 0.0f)) ? 0.0f : _10732;
                                                                    precise float _10737 = (-0.0f) - _10031;
                                                                    float _10738 = mad(_10056, _10680, _10737);
                                                                    float _10740 = clamp(mad(_10061, _10727, _10688), 0.0f, 1.0f);
                                                                    float2 _10743 = spvUnpackHalf2x16(_10718 & 65535u);
                                                                    float _10744 = _10743.x;
                                                                    precise float _10745 = _10056 * _10104;
                                                                    precise float _10752 = (-0.0f) - _10034;
                                                                    float _10753 = mad(_10052, _10680, _10752);
                                                                    precise float _10754 = _10738 * _10738;
                                                                    precise float _10755 = (-0.0f) - _10047;
                                                                    float _10756 = mad(_10060, _10680, _10755);
                                                                    precise float _10757 = (-0.0f) - ((_10097 || (_10034 == 0.0f)) ? 0.0f : _10096);
                                                                    precise float _10758 = (-0.0f) - ((_10077 || (_10104 == 0.0f)) ? 0.0f : _10745);
                                                                    precise float _10760 = (-0.0f) - _10736;
                                                                    float _10762 = clamp(mad(_10760, _10736, 1.0f), 0.0f, 1.0f);
                                                                    precise float _10764 = (-0.0f) - _10060;
                                                                    precise float _10767 = (-0.0f) - _10680;
                                                                    precise float _10768 = _10767 - spvUnpackHalf2x16((_10718 >> 16u) & 65535u).x;
                                                                    uint _10770 = _10731 + _9897;
                                                                    uint _10779 = _10731 + 4u;
                                                                    uint _10780 = _10779 + _9897;
                                                                    uint _10788 = asuint(asfloat(heap_ByteAddressBuffer(_9885).Load<uint>((min(((_10780 < _9897) ? _10779 : _10780), 2147483584u) >> 2u) * 4)));
                                                                    float _10793 = ((asuint(_10768) & 2147483647u) == 0u) ? 0.0f : max(0.0f, _10768);
                                                                    float _10794 = sqrt(mad(_10756, _10756, mad(_10753, _10753, _10754)));
                                                                    precise float _10795 = _10793 * _10744;
                                                                    float _10800 = clamp(((_10793 == 0.0f) || (_10744 == 0.0f)) ? 0.0f : _10795, 0.0f, 1.0f);
                                                                    float _10804 = float((asuint(asfloat(heap_ByteAddressBuffer(_9885).Load<uint>((min(((_10770 < _9897) ? _10731 : _10770), 2147483584u) >> 2u) * 4))) >> 24u) & 255u);
                                                                    uint _10809 = asuint(asfloat(heap_ByteAddressBuffer(_9885).Load<uint>((_9958 >> 2u) * 4)));
                                                                    precise float _10810 = 0.0039215688593685626983642578125f * _10804;
                                                                    float _10812 = (_10804 == 0.0f) ? 0.0f : _10810;
                                                                    precise float _10813 = _10056 * _10812;
                                                                    bool _10814 = _10812 == 0.0f;
                                                                    precise float _10817 = ((_10077 || _10814) ? 0.0f : _10813) + _10031;
                                                                    float2 _10822 = spvUnpackHalf2x16((_10788 >> 16u) & 65535u);
                                                                    float _10823 = _10822.x;
                                                                    precise float _10824 = _10052 * _10812;
                                                                    precise float _10827 = spvUnpackHalf2x16(_10788 & 65535u).x - _10823;
                                                                    precise float _10828 = _10060 * _10812;
                                                                    precise float _10831 = ((_10091 || _10814) ? 0.0f : _10824) + _10034;
                                                                    precise float _10832 = _10817 * _10817;
                                                                    precise float _10833 = _10762 * _10762;
                                                                    precise float _10834 = _10800 * _10800;
                                                                    precise float _10835 = ((_10082 || _10814) ? 0.0f : _10828) + _10047;
                                                                    precise float _10845 = _10833 * _10666;
                                                                    float _10849 = ((_10833 == 0.0f) || (_10666 == 0.0f)) ? 0.0f : _10845;
                                                                    precise float _10851 = _10678 + _10677;
                                                                    float _10853 = clamp(mad(clamp(mad(_10764, (_10097 || (_10047 == 0.0f)) ? 0.0f : _10105, mad(_10052, _10757, _10758)), 0.0f, 1.0f), spvUnpackHalf2x16(_10809 & 65535u).x, spvUnpackHalf2x16((_10809 >> 16u) & 65535u).x), 0.0f, 1.0f);
                                                                    precise float _10854 = _10827 * _10834;
                                                                    precise float _10859 = _10849 * _10740;
                                                                    float _10863 = ((_10849 == 0.0f) || (_10740 == 0.0f)) ? 0.0f : _10859;
                                                                    precise float _10864 = _10851 + mad(_10835, _10835, mad(_10831, _10831, _10832));
                                                                    precise float _10865 = _10853 * _10853;
                                                                    precise float _10866 = (-0.0f) - _10853;
                                                                    float _10868 = mad(((_10827 == 0.0f) || (_10834 == 0.0f)) ? 0.0f : _10854, mad(_10800, -2.0f, 3.0f), _10823);
                                                                    precise float _10870 = 1.0f / _10864;
                                                                    precise float _10871 = _10865 * _10865;
                                                                    precise float _10873 = _10868 * _10794;
                                                                    float _10878 = clamp(((_10868 == 0.0f) || (_10794 == 0.0f)) ? 0.0f : _10873, 0.0f, 1.0f);
                                                                    precise float _10879 = _10863 * _10853;
                                                                    float _10883 = ((_10863 == 0.0f) || (_10853 == 0.0f)) ? 0.0f : _10879;
                                                                    float _10884 = mad(_10871, mad(_10866, _10853, mad(_10866, _10853, 3.0f)), mad(_10853, _10866, _10853));
                                                                    precise float _10885 = _10878 * _10878;
                                                                    precise float _10887 = _10678 * _10870;
                                                                    float _10891 = ((_10678 == 0.0f) || (_10870 == 0.0f)) ? 0.0f : _10887;
                                                                    precise float _10892 = _10883 * _10884;
                                                                    float _10896 = ((_10883 == 0.0f) || (_10884 == 0.0f)) ? 0.0f : _10892;
                                                                    precise float _10897 = (-0.0f) - _10885;
                                                                    float _10898 = mad(_10897, mad(_10878, -2.0f, 3.0f), 1.0f);
                                                                    precise float _10899 = _10708 * _10891;
                                                                    float _10903 = ((_10708 == 0.0f) || (_10891 == 0.0f)) ? 0.0f : _10899;
                                                                    precise float _10905 = _10896 * _10898;
                                                                    float _10909 = ((_10896 == 0.0f) || (_10898 == 0.0f)) ? 0.0f : _10905;
                                                                    precise float _10910 = _10903 * _10909;
                                                                    _11598 = asuint(_10903);
                                                                    _11599 = asuint(((_10903 == 0.0f) || (_10909 == 0.0f)) ? 0.0f : _10910);
                                                                }
                                                                uint _11607 = (asuint(asfloat(heap_ByteAddressBuffer(_9885).Load<uint>((_9933 >> 2u) * 4))) & 511u) << 4u;
                                                                uint _11617 = asuint(asfloat(table_lists.Load<uint>((min((((_160 + 1184u) >> 5u) << 2u), 2147483584u) >> 2u) * 4)));
                                                                bool _11619 = (_11617 >> 31u) != 0u;
                                                                uint _11620 = min((_11619 ? 606783u : _11617), 999999u);
                                                                uint _11632 = _11619 ? (_11617 << 4u) : asuint(asfloat(view_shifts.Load<uint>((min((min(_11617, 2097151u) << 2u), 2147483584u) >> 2u) * 4)));
                                                                uint _11633 = _11607 + _11632;
                                                                float _11640 = asfloat(heap_ByteAddressBuffer(_11620).Load<uint>((min(((_11633 < _11632) ? _11607 : _11633), 2147483584u) >> 2u) * 4));
                                                                uint _11641 = _11607 + 4u;
                                                                uint _11642 = _11641 + _11632;
                                                                float _11649 = asfloat(heap_ByteAddressBuffer(_11620).Load<uint>((min(((_11642 < _11632) ? _11641 : _11642), 2147483584u) >> 2u) * 4));
                                                                uint _11650 = _11607 + 8u;
                                                                uint _11651 = _11650 + _11632;
                                                                float _11658 = asfloat(heap_ByteAddressBuffer(_11620).Load<uint>((min(((_11651 < _11632) ? _11650 : _11651), 2147483584u) >> 2u) * 4));
                                                                uint _11659 = _11607 + 12u;
                                                                uint _11660 = _11659 + _11632;
                                                                float _11667 = asfloat(heap_ByteAddressBuffer(_11620).Load<uint>((min(((_11660 < _11632) ? _11659 : _11660), 2147483584u) >> 2u) * 4));
                                                                precise float _11668 = _11658 * _11667;
                                                                bool _11670 = _11667 == 0.0f;
                                                                precise float _11674 = _11649 * _11667;
                                                                precise float _11679 = _11640 * _11667;
                                                                _11684 = _11598;
                                                                _11685 = _11599;
                                                                _11686 = asuint(((_11658 == 0.0f) || _11670) ? 0.0f : _11668);
                                                                _11687 = asuint(((_11649 == 0.0f) || _11670) ? 0.0f : _11674);
                                                                _11688 = asuint(((_11640 == 0.0f) || _11670) ? 0.0f : _11679);
                                                            }
                                                            else
                                                            {
                                                                _11684 = _10032;
                                                                _11685 = 0u;
                                                                _11686 = 0u;
                                                                _11687 = 0u;
                                                                _11688 = 0u;
                                                            }
                                                            float _11689 = asfloat(_11685);
                                                            bool _11690 = 0.0f < _11689;
                                                            precise float _11691 = 0.079577468335628509521484375f * _11689;
                                                            float _11695 = _11690 ? ((_11689 == 0.0f) ? 0.0f : _11691) : asfloat(_11684);
                                                            float _11697 = asfloat(_9857);
                                                            float _11702 = asfloat(_9855);
                                                            float _11707 = asfloat(_9853);
                                                            _9854 = asuint(_11690 ? mad(_11695, asfloat(_11686), _11707) : _11707);
                                                            _9856 = asuint(_11690 ? mad(_11695, asfloat(_11687), _11702) : _11702);
                                                            _9858 = asuint(_11690 ? mad(_11695, asfloat(_11688), _11697) : _11697);
                                                        }
                                                        else
                                                        {
                                                            _9854 = _9853;
                                                            _9856 = _9855;
                                                            _9858 = _9857;
                                                        }
                                                        _9860 = _9865 ^ _9861;
                                                        if (_9861 == _9865)
                                                        {
                                                            _17995 = false;
                                                            _17768 = false;
                                                            break;
                                                        }
                                                        else
                                                        {
                                                            uint _9852 = _9851 + 1u;
                                                            if (_9852 < 4096u)
                                                            {
                                                                _9851 = _9852;
                                                                _9853 = _9854;
                                                                _9855 = _9856;
                                                                _9857 = _9858;
                                                                _9859 = _9860;
                                                                continue;
                                                            }
                                                            else
                                                            {
                                                                _17995 = true;
                                                                _17768 = true;
                                                                break;
                                                            }
                                                        }
                                                    }
                                                    if (_17768)
                                                    {
                                                        _17996 = _17995;
                                                        _17764 = false;
                                                        _17796 = _114;
                                                        _17798 = _114;
                                                        _17800 = _114;
                                                        break;
                                                    }
                                                    _9819 = _9854;
                                                    _9821 = _9856;
                                                    _9823 = _9858;
                                                }
                                                uint _9817 = _9816 + 1u;
                                                if (_9817 == 8u)
                                                {
                                                    _17996 = _17994;
                                                    _17764 = true;
                                                    _17796 = _9819;
                                                    _17798 = _9821;
                                                    _17800 = _9823;
                                                    break;
                                                }
                                                else
                                                {
                                                    _9816 = _9817;
                                                    _9818 = _9819;
                                                    _9820 = _9821;
                                                    _9822 = _9823;
                                                    continue;
                                                }
                                            }
                                            uint _17850;
                                            uint _17852;
                                            uint _17854;
                                            bool _18015;
                                            if (_17764)
                                            {
                                                _17850 = _17796;
                                                _17852 = _17798;
                                                _17854 = _17800;
                                                _18015 = true;
                                            }
                                            else
                                            {
                                                _17850 = _114;
                                                _17852 = _114;
                                                _17854 = _114;
                                                _18015 = false;
                                            }
                                            _17851 = _17850;
                                            _17853 = _17852;
                                            _17855 = _17854;
                                            _17997 = _17996;
                                            _18016 = _18015;
                                        }
                                        else
                                        {
                                            _17851 = 0u;
                                            _17853 = 0u;
                                            _17855 = 0u;
                                            _17997 = _17994;
                                            _18016 = true;
                                        }
                                        _11714 = _17851;
                                        _11715 = _17853;
                                        _11716 = _17855;
                                        _17998 = _17997;
                                        _17762 = _18016;
                                    }
                                    else
                                    {
                                        _11714 = 0u;
                                        _11715 = 0u;
                                        _11716 = 0u;
                                        _17998 = _17994;
                                        _17762 = true;
                                    }
                                    uint _17844;
                                    uint _17845;
                                    uint _17846;
                                    uint _17847;
                                    uint _17848;
                                    uint _17849;
                                    bool _18014;
                                    if (_17762)
                                    {
                                        uint _11720 = min((_3260 + 1872u), 2147483584u) >> 2u;
                                        float3 _11730 = asfloat(uint3(heap_ByteAddressBuffer(_3258).Load<uint>((_11720) * 4), heap_ByteAddressBuffer(_3258).Load<uint>((_11720 + 1u) * 4), heap_ByteAddressBuffer(_3258).Load<uint>((_11720 + 2u) * 4)));
                                        float _11731 = _11730.x;
                                        float _11732 = _11730.y;
                                        float _11733 = _11730.z;
                                        uint _11742 = asuint(asfloat(table_lists.Load<uint>((min((((_83 + 480u) >> 5u) << 2u), 2147483584u) >> 2u) * 4)));
                                        bool _11744 = (_11742 >> 31u) != 0u;
                                        uint _11745 = min((_11744 ? 606783u : _11742), 999999u);
                                        uint _11747 = _11744 ? (_11742 << 4u) : 0u;
                                        float4 _11757 = asfloat(uint4(_114, _114, _114, heap_ByteAddressBuffer(_11745).Load<uint>(((min((_11747 + 48u), 2147483584u) >> 2u) + 3u) * 4)));
                                        float _11758 = _11757.w;
                                        uint _11762 = min((_11747 + 560u), 2147483584u) >> 2u;
                                        float4 _11775 = asfloat(uint4(heap_ByteAddressBuffer(_11745).Load<uint>((_11762) * 4), heap_ByteAddressBuffer(_11745).Load<uint>((_11762 + 1u) * 4), heap_ByteAddressBuffer(_11745).Load<uint>((_11762 + 2u) * 4), heap_ByteAddressBuffer(_11745).Load<uint>((_11762 + 3u) * 4)));
                                        float _11776 = _11775.x;
                                        float _11777 = _11775.y;
                                        float _11778 = _11775.z;
                                        float _11779 = _11775.w;
                                        uint _12694;
                                        uint _12695;
                                        if (asuint(_11758) == 0u)
                                        {
                                            uint _12538 = min((_11747 + 528u), 2147483584u) >> 2u;
                                            float4 _12551 = asfloat(uint4(heap_ByteAddressBuffer(_11745).Load<uint>((_12538) * 4), heap_ByteAddressBuffer(_11745).Load<uint>((_12538 + 1u) * 4), heap_ByteAddressBuffer(_11745).Load<uint>((_12538 + 2u) * 4), heap_ByteAddressBuffer(_11745).Load<uint>((_12538 + 3u) * 4)));
                                            float _12552 = _12551.x;
                                            uint _12558 = min((_11747 + 544u), 2147483584u) >> 2u;
                                            float4 _12571 = asfloat(uint4(heap_ByteAddressBuffer(_11745).Load<uint>((_12558) * 4), heap_ByteAddressBuffer(_11745).Load<uint>((_12558 + 1u) * 4), heap_ByteAddressBuffer(_11745).Load<uint>((_12558 + 2u) * 4), heap_ByteAddressBuffer(_11745).Load<uint>((_12558 + 3u) * 4)));
                                            float _12572 = _12571.x;
                                            precise float _12576 = _11776 * _9206;
                                            bool _12578 = _9206 == 0.0f;
                                            precise float _12583 = _11779 + mad(_11778, _9204, mad(_11777, _9205, ((_11776 == 0.0f) || _12578) ? 0.0f : _12576));
                                            precise float _12584 = _12552 * _9206;
                                            precise float _12588 = _12572 * _9206;
                                            uint _12592 = 580u + _968;
                                            uint _12600 = 584u + _968;
                                            precise float _12612 = _12551.w + mad(_12551.z, _9204, mad(_12551.y, _9205, ((_12552 == 0.0f) || _12578) ? 0.0f : _12584));
                                            precise float _12613 = _12571.w + mad(_12571.z, _9204, mad(_12571.y, _9205, ((_12572 == 0.0f) || _12578) ? 0.0f : _12588));
                                            float _12614 = mad(_12612, 2.0f, -1.0f);
                                            float _12616 = mad(_12613, 2.0f, -1.0f);
                                            uint _12622 = 2147483647u & asuint(_12614);
                                            uint _12623 = 2147483647u & asuint(_12616);
                                            uint _12661;
                                            uint _12662;
                                            uint _12663;
                                            uint _12664;
                                            if ((abs(_12616) > 1.0f) || (abs(_12614) > 1.0f))
                                            {
                                                _12661 = 1065353216u;
                                                _12662 = 0u;
                                                _12663 = 0u;
                                                _12664 = 0u;
                                            }
                                            else
                                            {
                                                precise float _12634 = (-0.89999997615814208984375f) + ((((_12622 | _12623) & 2147483647u) == 0u) ? asfloat(_12622 & _12623) : max(asfloat(_12622), asfloat(_12623)));
                                                precise float _12635 = 10.0f * _12634;
                                                float4 _12653 = heap_Texture2D_float4(min(asuint(asfloat(table_lists.Load<uint>((min((((_160 + 2848u) >> 5u) << 2u), 2147483584u) >> 2u) * 4))), 999999u)).SampleLevel(_54, float2(_12612, _12613), 1.0f);
                                                _12661 = asuint(clamp((_12634 == 0.0f) ? 0.0f : _12635, 0.0f, 1.0f));
                                                _12662 = asuint(_12653.x);
                                                _12663 = asuint(_12653.y);
                                                _12664 = asuint(_12653.z);
                                            }
                                            precise float _12667 = (-0.0f) - asfloat(_12662);
                                            float _12668 = mad(asfloat(_12663), _12583, _12667);
                                            float _12673 = ((asuint(_12668) & 2147483647u) == 0u) ? 0.0f : max(0.0f, _12668);
                                            uint _12677 = _12664 | asuint(_12673);
                                            float _12681 = ((_12677 & 2147483647u) == 0u) ? asfloat(_12677) : min(asfloat(_12664), _12673);
                                            precise float _12682 = (-1.44269502162933349609375f) * _12681;
                                            precise float _12686 = exp2((_12681 == 0.0f) ? 0.0f : _12682) + asfloat(heap_ByteAddressBuffer(_956).Load<uint>((min(((_12600 < _968) ? 584u : _12600), 2147483584u) >> 2u) * 4));
                                            float _12687 = clamp(_12686, 0.0f, 1.0f);
                                            precise float _12688 = asfloat(heap_ByteAddressBuffer(_956).Load<uint>((min(((_12592 < _968) ? 580u : _12592), 2147483584u) >> 2u) * 4)) - _12687;
                                            precise float _12692 = 0.0f - _563;
                                            _12694 = asuint(_12692);
                                            _12695 = asuint(mad(_12688, asfloat(_12661), _12687));
                                        }
                                        else
                                        {
                                            uint _11783 = min((_11747 + 528u), 2147483584u) >> 2u;
                                            float4 _11796 = asfloat(uint4(heap_ByteAddressBuffer(_11745).Load<uint>((_11783) * 4), heap_ByteAddressBuffer(_11745).Load<uint>((_11783 + 1u) * 4), heap_ByteAddressBuffer(_11745).Load<uint>((_11783 + 2u) * 4), heap_ByteAddressBuffer(_11745).Load<uint>((_11783 + 3u) * 4)));
                                            float _11797 = _11796.x;
                                            uint _11803 = min((_11747 + 544u), 2147483584u) >> 2u;
                                            float4 _11816 = asfloat(uint4(heap_ByteAddressBuffer(_11745).Load<uint>((_11803) * 4), heap_ByteAddressBuffer(_11745).Load<uint>((_11803 + 1u) * 4), heap_ByteAddressBuffer(_11745).Load<uint>((_11803 + 2u) * 4), heap_ByteAddressBuffer(_11745).Load<uint>((_11803 + 3u) * 4)));
                                            float _11817 = _11816.x;
                                            precise float _11821 = _11776 * _9640;
                                            bool _11823 = _9640 == 0.0f;
                                            precise float _11828 = _11779 + mad(_11778, _9642, mad(_11777, _9641, ((_11776 == 0.0f) || _11823) ? 0.0f : _11821));
                                            precise float _11829 = _11797 * _9640;
                                            precise float _11833 = _11817 * _9640;
                                            uint _11837 = 580u + _968;
                                            uint _11846 = 584u + _968;
                                            precise float _11859 = _11796.w + mad(_11796.z, _9642, mad(_11796.y, _9641, ((_11797 == 0.0f) || _11823) ? 0.0f : _11829));
                                            precise float _11860 = _11816.w + mad(_11816.z, _9642, mad(_11816.y, _9641, ((_11817 == 0.0f) || _11823) ? 0.0f : _11833));
                                            precise float _11861 = 0.0f - _563;
                                            float _11863 = mad(_11859, 2.0f, -1.0f);
                                            float _11865 = mad(_11860, 2.0f, -1.0f);
                                            uint _11871 = 2147483647u & asuint(_11863);
                                            uint _11872 = 2147483647u & asuint(_11865);
                                            uint _11910;
                                            uint _11911;
                                            uint _11912;
                                            uint _11913;
                                            if ((abs(_11865) > 1.0f) || (abs(_11863) > 1.0f))
                                            {
                                                _11910 = 0u;
                                                _11911 = 0u;
                                                _11912 = 0u;
                                                _11913 = 1065353216u;
                                            }
                                            else
                                            {
                                                float4 _11887 = heap_Texture2D_float4(min(asuint(asfloat(table_lists.Load<uint>((min((((_160 + 2848u) >> 5u) << 2u), 2147483584u) >> 2u) * 4))), 999999u)).SampleLevel(_54, float2(_11859, _11860), 1.0f);
                                                precise float _11904 = (-0.89999997615814208984375f) + ((((_11871 | _11872) & 2147483647u) == 0u) ? asfloat(_11871 & _11872) : max(asfloat(_11871), asfloat(_11872)));
                                                precise float _11905 = 10.0f * _11904;
                                                _11910 = asuint(_11887.x);
                                                _11911 = asuint(_11887.y);
                                                _11912 = asuint(_11887.z);
                                                _11913 = asuint(clamp((_11904 == 0.0f) ? 0.0f : _11905, 0.0f, 1.0f));
                                            }
                                            precise float _11916 = (-0.0f) - asfloat(_11910);
                                            float _11917 = mad(asfloat(_11911), _11828, _11916);
                                            float _11922 = ((asuint(_11917) & 2147483647u) == 0u) ? 0.0f : max(0.0f, _11917);
                                            uint _11926 = _11912 | asuint(_11922);
                                            float _11930 = ((_11926 & 2147483647u) == 0u) ? asfloat(_11926) : min(asfloat(_11912), _11922);
                                            precise float _11931 = (-1.44269502162933349609375f) * _11930;
                                            uint _11935 = min(_11747, 2147483584u) >> 2u;
                                            float3 _11945 = asfloat(uint3(heap_ByteAddressBuffer(_11745).Load<uint>((_11935) * 4), heap_ByteAddressBuffer(_11745).Load<uint>((_11935 + 1u) * 4), heap_ByteAddressBuffer(_11745).Load<uint>((_11935 + 2u) * 4)));
                                            float _11946 = _11945.x;
                                            float _11947 = _11945.y;
                                            float _11948 = _11945.z;
                                            uint _11951 = min((_11747 + 16u), 2147483584u) >> 2u;
                                            float3 _11961 = asfloat(uint3(heap_ByteAddressBuffer(_11745).Load<uint>((_11951) * 4), heap_ByteAddressBuffer(_11745).Load<uint>((_11951 + 1u) * 4), heap_ByteAddressBuffer(_11745).Load<uint>((_11951 + 2u) * 4)));
                                            uint _11968 = min((_11747 + 32u), 2147483584u) >> 2u;
                                            float3 _11978 = asfloat(uint3(heap_ByteAddressBuffer(_11745).Load<uint>((_11968) * 4), heap_ByteAddressBuffer(_11745).Load<uint>((_11968 + 1u) * 4), heap_ByteAddressBuffer(_11745).Load<uint>((_11968 + 2u) * 4)));
                                            uint _11985 = min((_11747 + 144u), 2147483584u) >> 2u;
                                            float3 _11995 = asfloat(uint3(heap_ByteAddressBuffer(_11745).Load<uint>((_11985) * 4), heap_ByteAddressBuffer(_11745).Load<uint>((_11985 + 1u) * 4), heap_ByteAddressBuffer(_11745).Load<uint>((_11985 + 2u) * 4)));
                                            precise float _12005 = exp2((_11930 == 0.0f) ? 0.0f : _11931) + asfloat(heap_ByteAddressBuffer(_956).Load<uint>((min(((_11846 < _968) ? 584u : _11846), 2147483584u) >> 2u) * 4));
                                            float _12006 = clamp(_12005, 0.0f, 1.0f);
                                            float3 _12015 = asfloat(uint3(_114, _114, heap_ByteAddressBuffer(_11745).Load<uint>(((min((_11747 + 368u), 2147483584u) >> 2u) + 2u) * 4)));
                                            float _12016 = _12015.z;
                                            precise float _12017 = asfloat(heap_ByteAddressBuffer(_956).Load<uint>((min(((_11837 < _968) ? 580u : _11837), 2147483584u) >> 2u) * 4)) - _12006;
                                            precise float _12018 = _11948 * _9640;
                                            float _12023 = mad(_12017, asfloat(_11913), _12006);
                                            precise float _12024 = _11947 * _9640;
                                            precise float _12028 = _11946 * _9640;
                                            uint _12038 = min((_11747 + 208u), 2147483584u) >> 2u;
                                            float3 _12048 = asfloat(uint3(heap_ByteAddressBuffer(_11745).Load<uint>((_12038) * 4), heap_ByteAddressBuffer(_11745).Load<uint>((_12038 + 1u) * 4), heap_ByteAddressBuffer(_11745).Load<uint>((_12038 + 2u) * 4)));
                                            uint _12054 = min((_11747 + 224u), 2147483584u) >> 2u;
                                            float3 _12064 = asfloat(uint3(heap_ByteAddressBuffer(_11745).Load<uint>((_12054) * 4), heap_ByteAddressBuffer(_11745).Load<uint>((_12054 + 1u) * 4), heap_ByteAddressBuffer(_11745).Load<uint>((_12054 + 2u) * 4)));
                                            uint _12070 = min((_11747 + 240u), 2147483584u) >> 2u;
                                            float3 _12080 = asfloat(uint3(heap_ByteAddressBuffer(_11745).Load<uint>((_12070) * 4), heap_ByteAddressBuffer(_11745).Load<uint>((_12070 + 1u) * 4), heap_ByteAddressBuffer(_11745).Load<uint>((_12070 + 2u) * 4)));
                                            uint _12086 = min((_11747 + 256u), 2147483584u) >> 2u;
                                            float3 _12096 = asfloat(uint3(heap_ByteAddressBuffer(_11745).Load<uint>((_12086) * 4), heap_ByteAddressBuffer(_11745).Load<uint>((_12086 + 1u) * 4), heap_ByteAddressBuffer(_11745).Load<uint>((_12086 + 2u) * 4)));
                                            float _12100 = mad(_11978.z, _9642, mad(_11961.z, _9641, ((_11948 == 0.0f) || _11823) ? 0.0f : _12018));
                                            precise float _12101 = _12016 * 0.5f;
                                            float _12104 = mad(_11978.y, _9642, mad(_11961.y, _9641, ((_11947 == 0.0f) || _11823) ? 0.0f : _12024));
                                            float _12105 = mad(_11978.x, _9642, mad(_11961.x, _9641, ((_11946 == 0.0f) || _11823) ? 0.0f : _12028));
                                            precise float _12106 = 0.5f - ((_12016 == 0.0f) ? 0.0f : _12101);
                                            float _12107 = mad(_11995.y, _12104, _12048.y);
                                            float _12109 = mad(_11995.x, _12105, _12048.x);
                                            float _12113 = abs(_12109);
                                            float _12114 = abs(_12107);
                                            uint _12116 = asuint(_12113);
                                            uint _12117 = asuint(_12114);
                                            float _12123 = (((_12116 | _12117) & 2147483647u) == 0u) ? asfloat(_12116 & _12117) : max(_12113, _12114);
                                            uint _12163;
                                            if ((_12106 > _12123) ? false : true)
                                            {
                                                _12163 = 8u;
                                            }
                                            else
                                            {
                                                uint _12135 = asuint(asfloat(table_lists.Load<uint>((min((((_160 + 992u) >> 5u) << 2u), 2147483584u) >> 2u) * 4)));
                                                bool _12137 = (_12135 >> 31u) != 0u;
                                                uint _12150 = _12137 ? (_12135 << 4u) : asuint(asfloat(view_shifts.Load<uint>((min((min(_12135, 2097151u) << 2u), 2147483584u) >> 2u) * 4)));
                                                uint _12151 = 1324u + _12150;
                                                _12163 = (asuint(asfloat(heap_ByteAddressBuffer(min(_12137 ? 606783u : _12135, 999999u)).Load<uint>((min(((_12151 < _12150) ? 1324u : _12151), 2147483584u) >> 2u) * 4))) == 1065353216u) ? 9u : 8u;
                                            }
                                            uint _12164 = min((_11747 + 160u), 2147483584u) >> 2u;
                                            float3 _12174 = asfloat(uint3(heap_ByteAddressBuffer(_11745).Load<uint>((_12164) * 4), heap_ByteAddressBuffer(_11745).Load<uint>((_12164 + 1u) * 4), heap_ByteAddressBuffer(_11745).Load<uint>((_12164 + 2u) * 4)));
                                            uint _12178 = min((_11747 + 176u), 2147483584u) >> 2u;
                                            float3 _12188 = asfloat(uint3(heap_ByteAddressBuffer(_11745).Load<uint>((_12178) * 4), heap_ByteAddressBuffer(_11745).Load<uint>((_12178 + 1u) * 4), heap_ByteAddressBuffer(_11745).Load<uint>((_12178 + 2u) * 4)));
                                            uint _12192 = min((_11747 + 192u), 2147483584u) >> 2u;
                                            float3 _12202 = asfloat(uint3(heap_ByteAddressBuffer(_11745).Load<uint>((_12192) * 4), heap_ByteAddressBuffer(_11745).Load<uint>((_12192 + 1u) * 4), heap_ByteAddressBuffer(_11745).Load<uint>((_12192 + 2u) * 4)));
                                            float _12207 = mad(_12174.y, _12104, _12064.y);
                                            float _12209 = mad(_12174.x, _12105, _12064.x);
                                            float _12211 = mad(_12188.y, _12104, _12080.y);
                                            float _12213 = mad(_12188.x, _12105, _12080.x);
                                            uint _12222 = asuint(asfloat(table_lists.Load<uint>((min(((_83 >> 5u) << 2u), 2147483584u) >> 2u) * 4)));
                                            bool _12224 = (_12222 >> 31u) != 0u;
                                            uint _12225 = min((_12224 ? 606783u : _12222), 999999u);
                                            uint _12237 = _12224 ? (_12222 << 4u) : asuint(asfloat(view_shifts.Load<uint>((min((min(_12222, 2097151u) << 2u), 2147483584u) >> 2u) * 4)));
                                            uint _12238 = 272u + _12237;
                                            uint _12247 = 276u + _12237;
                                            float _12255 = asfloat(heap_ByteAddressBuffer(_12225).Load<uint>((min(((_12247 < _12237) ? 276u : _12247), 2147483584u) >> 2u) * 4));
                                            uint _12256 = 280u + _12237;
                                            uint _12267 = min((_11747 + 272u), 2147483584u) >> 2u;
                                            float4 _12280 = asfloat(uint4(heap_ByteAddressBuffer(_11745).Load<uint>((_12267) * 4), heap_ByteAddressBuffer(_11745).Load<uint>((_12267 + 1u) * 4), heap_ByteAddressBuffer(_11745).Load<uint>((_12267 + 2u) * 4), heap_ByteAddressBuffer(_11745).Load<uint>((_12267 + 3u) * 4)));
                                            uint _12291 = min((_11747 + 288u), 2147483584u) >> 2u;
                                            float4 _12304 = asfloat(uint4(heap_ByteAddressBuffer(_11745).Load<uint>((_12291) * 4), heap_ByteAddressBuffer(_11745).Load<uint>((_12291 + 1u) * 4), heap_ByteAddressBuffer(_11745).Load<uint>((_12291 + 2u) * 4), heap_ByteAddressBuffer(_11745).Load<uint>((_12291 + 3u) * 4)));
                                            float _12313 = abs(_12209);
                                            float _12314 = abs(_12207);
                                            uint _12316 = asuint(_12313);
                                            uint _12317 = asuint(_12314);
                                            float _12323 = (((_12316 | _12317) & 2147483647u) == 0u) ? asfloat(_12316 & _12317) : max(_12313, _12314);
                                            uint _12328 = min((_11747 + 304u), 2147483584u) >> 2u;
                                            float4 _12341 = asfloat(uint4(heap_ByteAddressBuffer(_11745).Load<uint>((_12328) * 4), heap_ByteAddressBuffer(_11745).Load<uint>((_12328 + 1u) * 4), heap_ByteAddressBuffer(_11745).Load<uint>((_12328 + 2u) * 4), heap_ByteAddressBuffer(_11745).Load<uint>((_12328 + 3u) * 4)));
                                            float _12364 = mad(_12202.y, _12104, _12096.y);
                                            bool _12366 = _1739 ? true : _568;
                                            uint _12368 = ((_12106 > _12323) && _12366) ? (2u | _12163) : _12163;
                                            float _12369 = abs(_12213);
                                            float _12370 = abs(_12211);
                                            uint _12372 = asuint(_12369);
                                            uint _12373 = asuint(_12370);
                                            float _12379 = (((_12372 | _12373) & 2147483647u) == 0u) ? asfloat(_12372 & _12373) : max(_12369, _12370);
                                            uint _12384 = asuint(_12123) | asuint(_12323);
                                            float _12388 = ((_12384 & 2147483647u) == 0u) ? asfloat(_12384) : min(_12123, _12323);
                                            uint _12391 = asuint(_12388) | asuint(_12379);
                                            float _12395 = ((_12391 & 2147483647u) == 0u) ? asfloat(_12391) : min(_12388, _12379);
                                            precise float _12397 = (-0.0f) - _595;
                                            precise float _12398 = _12397 * _12255;
                                            precise float _12405 = (-0.0f) - _581;
                                            precise float _12407 = 1.0f / asfloat(heap_ByteAddressBuffer(_11745).Load<uint>((min((_11747 + 336u), 2147483584u) >> 2u) * 4));
                                            uint _12408 = firstbitlow(((_12106 > _12379) && _12366) ? (4u | _12368) : _12368);
                                            uint _12412 = 1065353216u | asuint(_12395);
                                            float _12416 = ((_12412 & 2147483647u) == 0u) ? asfloat(_12412) : min(1.0f, _12395);
                                            uint _12417 = asuint(_12416);
                                            precise float _12420 = mad(asfloat(heap_ByteAddressBuffer(_12225).Load<uint>((min(((_12256 < _12237) ? 280u : _12256), 2147483584u) >> 2u) * 4)), _11861, mad(_12405, asfloat(heap_ByteAddressBuffer(_12225).Load<uint>((min(((_12238 < _12237) ? 272u : _12238), 2147483584u) >> 2u) * 4)), ((_12397 == 0.0f) || (_12255 == 0.0f)) ? 0.0f : _12398)) + 1.0f;
                                            float _12421 = clamp(_12420, 0.0f, 1.0f);
                                            bool _12424 = (1u == _12408) && _12366;
                                            bool _12431 = (2u == _12408) && _12366;
                                            bool _12437 = (3u == _12408) && _12366;
                                            precise float _12440 = _12421 * _12407;
                                            float _12446 = mad(_12202.x, _12105, _12096.x);
                                            precise float _12449 = 0.5f + float(int(_12408));
                                            float _12452 = asfloat(_12437 ? asuint(_12280.w) : (_12431 ? asuint(_12280.z) : (_12424 ? asuint(_12280.y) : asuint(_12280.x))));
                                            float _12453 = mad(((_12421 == 0.0f) || (_12407 == 0.0f)) ? 0.0f : _12440, asfloat(_12437 ? asuint(_12304.w) : (_12431 ? asuint(_12304.z) : (_12424 ? asuint(_12304.y) : asuint(_12304.x)))), _12452);
                                            uint _12455 = _12437 ? asuint(_12341.w) : (_12431 ? asuint(_12341.z) : (_12424 ? asuint(_12341.y) : asuint(_12341.x)));
                                            precise float _12458 = asfloat(_12437 ? asuint(mad(_12202.z, _12100, _12096.z)) : (_12431 ? asuint(mad(_12188.z, _12100, _12080.z)) : (_12424 ? asuint(mad(_12174.z, _12100, _12064.z)) : asuint(mad(_11995.z, _12100, _12048.z))))) - _12452;
                                            precise float _12460 = _12449 + asfloat(_12437 ? asuint(_12364) : (_12431 ? asuint(_12211) : (_12424 ? asuint(_12207) : asuint(_12107))));
                                            uint _12463 = asuint(_12453) | _12455;
                                            precise float _12469 = 0.5f + asfloat(_12437 ? asuint(_12446) : (_12431 ? asuint(_12213) : (_12424 ? asuint(_12209) : asuint(_12109))));
                                            precise float _12470 = 0.25f * _12460;
                                            uint _12515;
                                            if ((3.0f == _11758) && (_1739 || _568))
                                            {
                                                _12515 = _12417;
                                            }
                                            else
                                            {
                                                float _12496 = abs(_12446);
                                                float _12497 = abs(_12364);
                                                uint _12499 = asuint(_12496);
                                                uint _12500 = asuint(_12497);
                                                float _12506 = (((_12499 | _12500) & 2147483647u) == 0u) ? asfloat(_12499 & _12500) : max(_12496, _12497);
                                                uint _12509 = _12417 | asuint(_12506);
                                                _12515 = asuint(((_12509 & 2147483647u) == 0u) ? asfloat(_12509) : min(_12416, _12506));
                                            }
                                            float _12520 = clamp(mad(asfloat(_12515), 16.666667938232421875f, -7.0f), 0.0f, 1.0f);
                                            float _12522 = clamp(mad(_12520, _12520, heap_Texture2D_float4(min(asuint(asfloat(table_lists.Load<uint>((min((((_160 + 1920u) >> 5u) << 2u), 2147483584u) >> 2u) * 4))), 999999u)).SampleCmpLevelZero(_56, float2(_12469, (_12460 == 0.0f) ? 0.0f : _12470), mad(-0.25f, ((_12463 & 2147483647u) == 0u) ? asfloat(_12463) : min(_12453, asfloat(_12455)), _12458)).xxxx.x), 0.0f, 1.0f);
                                            float _12524 = clamp(mad(_12520, _12520, 1.0f), 0.0f, 1.0f);
                                            precise float _12525 = _12524 * _12522;
                                            float _12529 = ((_12524 == 0.0f) || (_12522 == 0.0f)) ? 0.0f : _12525;
                                            precise float _12530 = _12529 * _12023;
                                            _12694 = asuint(_11861);
                                            _12695 = asuint(((_12529 == 0.0f) || (_12023 == 0.0f)) ? 0.0f : _12530);
                                        }
                                        precise float _12696 = (-0.00012500000593718141317367553710938f) * _3246;
                                        precise float _12700 = _595 * _595;
                                        float _12701 = log2((_3246 == 0.0f) ? 0.0f : _12696);
                                        precise float _12703 = _11731 * 0.5f;
                                        precise float _12707 = _11732 * 0.5f;
                                        uint _12712 = WaveReadLaneFirst(asuint((_11731 == 0.0f) ? 0.0f : _12703));
                                        precise float _12713 = 0.25f * _12701;
                                        float _12716 = rsqrt(mad(_563, _563, mad(_581, _581, _12700)));
                                        uint _12717 = WaveReadLaneFirst(asuint((_11732 == 0.0f) ? 0.0f : _12707));
                                        uint _12721 = 1125515264u | _9200;
                                        float _12726 = ((_12721 & 2147483647u) == 0u) ? asfloat(_12721) : min(150.0f, asfloat(_9200));
                                        uint _12727 = 236u + _968;
                                        uint _12736 = 240u + _968;
                                        float _12743 = asfloat(heap_ByteAddressBuffer(_956).Load<uint>((min(((_12736 < _968) ? 240u : _12736), 2147483584u) >> 2u) * 4));
                                        uint _12744 = 244u + _968;
                                        float _12752 = asfloat(heap_ByteAddressBuffer(_956).Load<uint>((min(((_12744 < _968) ? 244u : _12744), 2147483584u) >> 2u) * 4));
                                        uint _12753 = asuint(_12752);
                                        precise float _12754 = _11733 * _11733;
                                        uint _12764 = asuint(asfloat(table_lists.Load<uint>((min((((_160 + 1152u) >> 5u) << 2u), 2147483584u) >> 2u) * 4)));
                                        bool _12766 = (_12764 >> 31u) != 0u;
                                        uint _12779 = _12766 ? (_12764 << 4u) : asuint(asfloat(view_shifts.Load<uint>((min((min(_12764, 2097151u) << 2u), 2147483584u) >> 2u) * 4)));
                                        uint _12780 = 84u + _12779;
                                        float _12788 = asfloat(heap_ByteAddressBuffer(min(_12766 ? 606783u : _12764, 999999u)).Load<uint>((min(((_12780 < _12779) ? 84u : _12780), 2147483584u) >> 2u) * 4));
                                        uint _12796 = asuint(asfloat(table_lists.Load<uint>((min(((_83 >> 5u) << 2u), 2147483584u) >> 2u) * 4)));
                                        bool _12798 = (_12796 >> 31u) != 0u;
                                        uint _12799 = min((_12798 ? 606783u : _12796), 999999u);
                                        uint _12811 = _12798 ? (_12796 << 4u) : asuint(asfloat(view_shifts.Load<uint>((min((min(_12796, 2097151u) << 2u), 2147483584u) >> 2u) * 4)));
                                        uint _12812 = 300u + _12811;
                                        float _12820 = asfloat(heap_ByteAddressBuffer(_12799).Load<uint>((min(((_12812 < _12811) ? 300u : _12812), 2147483584u) >> 2u) * 4));
                                        uint _12821 = 304u + _12811;
                                        float _12828 = asfloat(heap_ByteAddressBuffer(_12799).Load<uint>((min(((_12821 < _12811) ? 304u : _12821), 2147483584u) >> 2u) * 4));
                                        uint _12829 = 308u + _12811;
                                        float _12837 = asfloat(heap_ByteAddressBuffer(_12799).Load<uint>((min(((_12829 < _12811) ? 308u : _12829), 2147483584u) >> 2u) * 4));
                                        precise float _12838 = _11731 * _11731;
                                        precise float _12839 = _11732 * _11732;
                                        precise float _12840 = _12716 * _595;
                                        bool _12841 = _12716 == 0.0f;
                                        float _12843 = (_12841 || _1513) ? 0.0f : _12840;
                                        precise float _12844 = _12716 * _581;
                                        precise float _12847 = _12716 * _563;
                                        precise float _12850 = 1.0f / _9630;
                                        precise float _12851 = 1.0f - _12754;
                                        precise float _12853 = 1.0f + _12838;
                                        precise float _12854 = 1.0f + _12839;
                                        precise float _12855 = 1.0f - _12838;
                                        precise float _12857 = 1.0f / _9621;
                                        precise float _12858 = (-1.44269502162933349609375f) * _9621;
                                        float _12860 = (_9621 == 0.0f) ? 0.0f : _12858;
                                        precise float _12861 = _12743 * _12843;
                                        float4 _12879 = heap_Texture1D_float4(min(asuint(asfloat(table_lists.Load<uint>((min((((_160 + 3520u) >> 5u) << 2u), 2147483584u) >> 2u) * 4))), 999999u)).SampleLevel(_54, exp2((_12701 == 0.0f) ? 0.0f : _12713), 0.0f);
                                        float _12880 = _12879.x;
                                        float _12881 = _12879.y;
                                        float _12882 = _12879.z;
                                        precise float _12883 = 1.0f - _12839;
                                        precise float _12885 = _11733 * 0.5f;
                                        float _12887 = (_11733 == 0.0f) ? 0.0f : _12885;
                                        precise float _12888 = _12860 * _12726;
                                        bool _12889 = _12860 == 0.0f;
                                        bool _12890 = _12726 == 0.0f;
                                        float _12894 = asfloat(_12717);
                                        precise float _12895 = _12894 * 0.5f;
                                        float _12897 = (_12894 == 0.0f) ? 0.0f : _12895;
                                        precise float _12898 = _12887 * _12887;
                                        precise float _12899 = _12894 * _12894;
                                        precise float _12900 = _12897 * _12897;
                                        uint _12901 = WaveReadLaneFirst(asuint(_12851));
                                        precise float _12902 = 1.0f - _12898;
                                        float _12904 = asfloat(_12712);
                                        precise float _12905 = _12904 * _12904;
                                        precise float _12906 = _12904 * 0.5f;
                                        float _12908 = (_12904 == 0.0f) ? 0.0f : _12906;
                                        precise float _12909 = 1.0f - _12900;
                                        precise float _12910 = (-1.44269502162933349609375f) * _9639;
                                        float _12912 = (_9639 == 0.0f) ? 0.0f : _12910;
                                        precise float _12913 = _9623 * _12850;
                                        float _12917 = ((_9623 == 0.0f) || (_12850 == 0.0f)) ? 0.0f : _12913;
                                        float _12918 = exp2((_12889 || _12890) ? 0.0f : _12888);
                                        uint _12920 = WaveReadLaneFirst(asuint(_12855));
                                        uint _12921 = WaveReadLaneFirst(asuint(_12883));
                                        precise float _12922 = 1.0f + _12899;
                                        precise float _12923 = 1.0f - _12899;
                                        precise float _12925 = 1.0f + _12900;
                                        precise float _12926 = 1.0f - _12905;
                                        float _12928 = asfloat(_12695);
                                        precise float _12929 = _12828 * _12928;
                                        bool _12931 = _12928 == 0.0f;
                                        float _12933 = ((_12828 == 0.0f) || _12931) ? 0.0f : _12929;
                                        precise float _12935 = mad(_12752, (_12841 || _1517) ? 0.0f : _12847, mad(asfloat(heap_ByteAddressBuffer(_956).Load<uint>((min(((_12727 < _968) ? 236u : _12727), 2147483584u) >> 2u) * 4)), (_12841 || _1509) ? 0.0f : _12844, ((_12743 == 0.0f) || (_12843 == 0.0f)) ? 0.0f : _12861)) * 2.0f;
                                        precise float _12936 = _12908 * _12908;
                                        precise float _12937 = 1.0f - _12936;
                                        uint _12938 = WaveReadLaneFirst(asuint(_12902));
                                        precise float _12939 = 1.0f + _12936;
                                        precise float _12947 = 1.0f + _12754;
                                        precise float _12948 = (-0.0f) - _12935;
                                        precise float _12950 = _12912 * _12726;
                                        bool _12951 = _12912 == 0.0f;
                                        precise float _12954 = _12788 * _12933;
                                        bool _12955 = _12788 == 0.0f;
                                        float _12958 = (_12955 || (_12933 == 0.0f)) ? 0.0f : _12954;
                                        uint _12960 = WaveReadLaneFirst(asuint(_12926));
                                        precise float _12962 = 1.0f / ((((953267991u | _12753) & 2147483647u) == 0u) ? asfloat(953267991u & _12753) : max(9.9999997473787516355514526367188e-05f, _12752));
                                        precise float _12963 = 1.0f + _12905;
                                        precise float _12964 = 1.0f + _12898;
                                        precise float _12965 = _4263 - _9204;
                                        uint _12967 = WaveReadLaneFirst(asuint(_12923));
                                        float _12969 = log2(mad(_12948, _11731, _12853));
                                        precise float _12971 = 0.5f * _12887;
                                        float _12973 = (_12887 == 0.0f) ? 0.0f : _12971;
                                        precise float _12974 = _12973 * _12973;
                                        precise float _12975 = 1.0f + _12974;
                                        float _12976 = log2(mad(_12948, _11732, _12854));
                                        float _12980 = ((asuint(_12965) & 2147483647u) == 0u) ? 0.0f : max(0.0f, _12965);
                                        precise float _12982 = (-1.44269502162933349609375f) * _9630;
                                        float _12984 = (_9630 == 0.0f) ? 0.0f : _12982;
                                        float _12986 = log2(mad(_12948, _11733, _12947));
                                        precise float _12987 = 1.5f * _12969;
                                        precise float _12990 = 1.5f * _12976;
                                        precise float _12993 = _12980 * _12962;
                                        float _12997 = ((_12980 == 0.0f) || (_12962 == 0.0f)) ? 0.0f : _12993;
                                        precise float _12998 = _12820 * _12928;
                                        float _13001 = ((_12820 == 0.0f) || _12931) ? 0.0f : _12998;
                                        float _13002 = exp2((_12951 || _12890) ? 0.0f : _12950);
                                        float _13006 = asfloat(_12694);
                                        float _13007 = mad(_13006, _12962, 1.0f);
                                        precise float _13008 = _12860 * _12997;
                                        bool _13009 = _12997 == 0.0f;
                                        float _13012 = log2(mad(_12948, _12894, _12922));
                                        precise float _13013 = 1.5f * _12986;
                                        precise float _13016 = _12837 * _12928;
                                        float _13019 = ((_12837 == 0.0f) || _12931) ? 0.0f : _13016;
                                        precise float _13020 = 1.0f - _12974;
                                        precise float _13021 = _12788 * _13001;
                                        float _13024 = (_12955 || (_13001 == 0.0f)) ? 0.0f : _13021;
                                        float _13025 = log2(mad(_12948, _12904, _12963));
                                        precise float _13026 = _12788 * _13019;
                                        float _13029 = (_12955 || (_13019 == 0.0f)) ? 0.0f : _13026;
                                        precise float _13030 = 1.5f * _13012;
                                        float _13034 = log2(mad(_12948, _12887, _12964));
                                        precise float _13035 = 1.5f * _13025;
                                        float _13038 = log2(mad(_12897, _12948, _12925));
                                        float _13039 = log2(mad(_12908, _12948, _12939));
                                        precise float _13040 = 1.5f * _13034;
                                        float _13043 = log2(mad(_12948, _12973, _12975));
                                        precise float _13044 = 1.5f * _13038;
                                        precise float _13047 = 1.0f / _9639;
                                        precise float _13048 = _12984 * _12726;
                                        bool _13049 = _12984 == 0.0f;
                                        precise float _13052 = _13007 * _12726;
                                        float _13055 = ((_13007 == 0.0f) || _12890) ? 0.0f : _13052;
                                        precise float _13056 = 1.5f * _13039;
                                        precise float _13060 = 1.5f * _13043;
                                        precise float _13063 = _12860 * _13055;
                                        bool _13064 = _13055 == 0.0f;
                                        precise float _13069 = 1.0f / _13007;
                                        precise float _13070 = _12984 * _12997;
                                        precise float _13073 = _12984 * _13055;
                                        precise float _13076 = _12912 * _13055;
                                        precise float _13079 = _12912 * _12997;
                                        precise float _13088 = 1.0f - exp2((_12951 || _13064) ? 0.0f : _13076);
                                        float _13089 = exp2((_12951 || _13009) ? 0.0f : _13079);
                                        precise float _13092 = _13089 * _13088;
                                        float _13096 = ((_13089 == 0.0f) || (_13088 == 0.0f)) ? 0.0f : _13092;
                                        precise float _13097 = 1.0f / exp2((_12969 == 0.0f) ? 0.0f : _12987);
                                        precise float _13098 = _13096 * _13069;
                                        bool _13100 = _13069 == 0.0f;
                                        float _13103 = clamp(((_13096 == 0.0f) || _13100) ? 0.0f : _13098, 0.0f, 1.0f);
                                        precise float _13104 = 1.0f / exp2((_12976 == 0.0f) ? 0.0f : _12990);
                                        precise float _13105 = 1.0f - exp2((_13049 || _13064) ? 0.0f : _13073);
                                        precise float _13106 = 1.0f / exp2((_12986 == 0.0f) ? 0.0f : _13013);
                                        float _13107 = asfloat(_12920);
                                        precise float _13108 = _13107 * _13097;
                                        float _13112 = ((_13107 == 0.0f) || (_13097 == 0.0f)) ? 0.0f : _13108;
                                        float _13113 = exp2((_13049 || _13009) ? 0.0f : _13070);
                                        float _13114 = asfloat(_12921);
                                        precise float _13115 = _13114 * _13104;
                                        float _13119 = ((_13114 == 0.0f) || (_13104 == 0.0f)) ? 0.0f : _13115;
                                        precise float _13120 = 0.079577468335628509521484375f * _13112;
                                        precise float _13123 = 1.0f / exp2((_13025 == 0.0f) ? 0.0f : _13035);
                                        float _13124 = asfloat(_12901);
                                        precise float _13125 = _13124 * _13106;
                                        float _13129 = ((_13124 == 0.0f) || (_13106 == 0.0f)) ? 0.0f : _13125;
                                        precise float _13130 = 0.079577468335628509521484375f * _13119;
                                        precise float _13133 = 1.0f / exp2((_13012 == 0.0f) ? 0.0f : _13030);
                                        precise float _13134 = _13113 * _13105;
                                        float _13138 = ((_13113 == 0.0f) || (_13105 == 0.0f)) ? 0.0f : _13134;
                                        precise float _13139 = 0.079577468335628509521484375f * _13129;
                                        precise float _13142 = 1.0f / exp2((_13034 == 0.0f) ? 0.0f : _13040);
                                        float _13143 = asfloat(_12960);
                                        precise float _13144 = _13143 * _13123;
                                        precise float _13149 = _13138 * _13069;
                                        float _13153 = clamp(((_13138 == 0.0f) || _13100) ? 0.0f : _13149, 0.0f, 1.0f);
                                        float _13155 = asfloat(_12967);
                                        precise float _13156 = _13155 * _13133;
                                        precise float _13163 = 1.0f / exp2((_13038 == 0.0f) ? 0.0f : _13044);
                                        float _13164 = asfloat(_12938);
                                        precise float _13165 = _13164 * _13142;
                                        precise float _13171 = 1.0f / exp2((_13043 == 0.0f) ? 0.0f : _13060);
                                        precise float _13172 = 1.0f - exp2((_12889 || _13064) ? 0.0f : _13063);
                                        precise float _13174 = 1.0f / exp2((_13039 == 0.0f) ? 0.0f : _13056);
                                        precise float _13175 = _12909 * _13163;
                                        float _13180 = exp2((_12889 || _13009) ? 0.0f : _13008);
                                        precise float _13181 = _13020 * _13171;
                                        float _13186 = mad(0.01989436708390712738037109375f, ((_12909 == 0.0f) || (_13163 == 0.0f)) ? 0.0f : _13175, mad(0.0397887341678142547607421875f, ((_13155 == 0.0f) || (_13133 == 0.0f)) ? 0.0f : _13156, (_13119 == 0.0f) ? 0.0f : _13130));
                                        precise float _13188 = _12937 * _13174;
                                        float _13193 = exp2((_13049 || _12890) ? 0.0f : _13048);
                                        float _13195 = mad(0.01989436708390712738037109375f, ((_13020 == 0.0f) || (_13171 == 0.0f)) ? 0.0f : _13181, mad(0.0397887341678142547607421875f, ((_13164 == 0.0f) || (_13142 == 0.0f)) ? 0.0f : _13165, (_13129 == 0.0f) ? 0.0f : _13139));
                                        precise float _13196 = _13180 * _13172;
                                        float _13200 = ((_13180 == 0.0f) || (_13172 == 0.0f)) ? 0.0f : _13196;
                                        float _13201 = mad(0.01989436708390712738037109375f, ((_12937 == 0.0f) || (_13174 == 0.0f)) ? 0.0f : _13188, mad(0.0397887341678142547607421875f, ((_13143 == 0.0f) || (_13123 == 0.0f)) ? 0.0f : _13144, (_13112 == 0.0f) ? 0.0f : _13120));
                                        precise float _13202 = _13200 * _13069;
                                        float _13206 = clamp(((_13200 == 0.0f) || _13100) ? 0.0f : _13202, 0.0f, 1.0f);
                                        precise float _13207 = 1.0f - _13193;
                                        precise float _13209 = _12880 * _13024;
                                        float _13213 = ((_12880 == 0.0f) || (_13024 == 0.0f)) ? 0.0f : _13209;
                                        precise float _13214 = _12882 * _13029;
                                        float _13218 = ((_12882 == 0.0f) || (_13029 == 0.0f)) ? 0.0f : _13214;
                                        precise float _13219 = _12881 * _12958;
                                        float _13223 = ((_12881 == 0.0f) || (_12958 == 0.0f)) ? 0.0f : _13219;
                                        precise float _13224 = 1.0f - _12918;
                                        precise float _13226 = 1.0f - _13002;
                                        precise float _13228 = _13213 * _13201;
                                        float _13232 = ((_13213 == 0.0f) || (_13201 == 0.0f)) ? 0.0f : _13228;
                                        precise float _13233 = _13218 * _13195;
                                        float _13237 = ((_13218 == 0.0f) || (_13195 == 0.0f)) ? 0.0f : _13233;
                                        precise float _13238 = _13223 * _13186;
                                        float _13242 = ((_13223 == 0.0f) || (_13186 == 0.0f)) ? 0.0f : _13238;
                                        precise float _13243 = _13232 * _13153;
                                        precise float _13248 = _13242 * _13206;
                                        precise float _13253 = _13237 * _13103;
                                        precise float _13258 = _9614 * _12857;
                                        float _13262 = ((_9614 == 0.0f) || (_12857 == 0.0f)) ? 0.0f : _13258;
                                        float _13265 = mad(clamp(_13207, 0.0f, 1.0f), asfloat(_11716), ((_13232 == 0.0f) || (_13153 == 0.0f)) ? 0.0f : _13243);
                                        precise float _13266 = _9632 * _13047;
                                        float _13270 = ((_9632 == 0.0f) || (_13047 == 0.0f)) ? 0.0f : _13266;
                                        float _13272 = mad(clamp(_13224, 0.0f, 1.0f), asfloat(_11715), ((_13242 == 0.0f) || (_13206 == 0.0f)) ? 0.0f : _13248);
                                        float _13274 = mad(clamp(_13226, 0.0f, 1.0f), asfloat(_11714), ((_13237 == 0.0f) || (_13103 == 0.0f)) ? 0.0f : _13253);
                                        precise float _13275 = _13265 * _12917;
                                        float _13279 = ((_13265 == 0.0f) || (_12917 == 0.0f)) ? 0.0f : _13275;
                                        precise float _13280 = _13272 * _13262;
                                        float _13284 = ((_13272 == 0.0f) || (_13262 == 0.0f)) ? 0.0f : _13280;
                                        precise float _13285 = _13274 * _13270;
                                        float _13289 = ((_13274 == 0.0f) || (_13270 == 0.0f)) ? 0.0f : _13285;
                                        uint _13338;
                                        uint _13339;
                                        uint _13340;
                                        uint _13341;
                                        uint _13342;
                                        if ((0u == _512) || (_1739 || _9171))
                                        {
                                            _13338 = _512;
                                            _13339 = asuint(_13262);
                                            _13340 = asuint(_13002);
                                            _13341 = asuint(_12918);
                                            _13342 = asuint(_13193);
                                        }
                                        else
                                        {
                                            float _13292 = asfloat(_9643);
                                            precise float _13293 = (-0.0f) - _13292;
                                            precise float _13294 = _13006 * _13293;
                                            float _13298 = ((_13006 == 0.0f) || (_13293 == 0.0f)) ? 0.0f : _13294;
                                            precise float _13299 = (-0.0f) - _13298;
                                            float _13301 = mad(-1.3224999904632568359375f, mad(_13299, _13298, 1.0f), 1.0f);
                                            float _13305 = mad(1.14999997615814208984375f, _13298, sqrt(_13301));
                                            precise float _13307 = _13305 * _13292;
                                            uint _13315 = (0.0f <= _13301) ? asuint(mad(-1.14999997615814208984375f, _563, ((_13305 == 0.0f) || (_13292 == 0.0f)) ? 0.0f : _13307)) : 0u;
                                            float _13316 = asfloat(_13315);
                                            uint _13320 = ((0.0f < _13316) || (0.0f > _13316)) ? 1065353216u : 0u;
                                            float _13321 = asfloat(_13320);
                                            precise float _13322 = _13321 * _13193;
                                            bool _13323 = _13321 == 0.0f;
                                            precise float _13328 = _13321 * _12918;
                                            precise float _13333 = _13321 * _13002;
                                            _13338 = _13315;
                                            _13339 = _13320;
                                            _13340 = asuint((_13323 || (_13002 == 0.0f)) ? 0.0f : _13333);
                                            _13341 = asuint((_13323 || (_12918 == 0.0f)) ? 0.0f : _13328);
                                            _13342 = asuint((_13323 || (_13193 == 0.0f)) ? 0.0f : _13322);
                                        }
                                        float _13343 = asfloat(_9643);
                                        precise float _13344 = _13343 * _13006;
                                        float _13349 = asfloat(_13338);
                                        float _13350 = _9185 ? (((_13343 == 0.0f) || (_13006 == 0.0f)) ? 0.0f : _13344) : _13349;
                                        uint _13351 = asuint(_13350);
                                        precise float _13360 = 1.0f - (_9185 ? ((((953267991u | _13351) & 2147483647u) == 0u) ? asfloat(953267991u & _13351) : max(9.9999997473787516355514526367188e-05f, _13350)) : _13349);
                                        float _13361 = _9185 ? _13360 : _13349;
                                        precise float _13362 = _13361 * _13361;
                                        float _13363 = asfloat(_13339);
                                        float _13364 = _9185 ? _13362 : _13363;
                                        precise float _13365 = _13364 * _13364;
                                        float _13366 = _9185 ? _13365 : _13363;
                                        precise float _13367 = _13366 * _13361;
                                        float _13376 = _9185 ? mad(_9185 ? (((_13366 == 0.0f) || (_13361 == 0.0f)) ? 0.0f : _13367) : _13349, -0.980000019073486328125f, 0.980000019073486328125f) : _13343;
                                        precise float _13377 = _13376 * _13279;
                                        bool _13378 = _13376 == 0.0f;
                                        precise float _13384 = _13376 * _13284;
                                        precise float _13390 = _13376 * _13289;
                                        _17844 = asuint(_9185 ? ((_13378 || (_13279 == 0.0f)) ? 0.0f : _13377) : _13279);
                                        _17845 = _13340;
                                        _17846 = _13341;
                                        _17847 = _13342;
                                        _17848 = asuint(_9185 ? ((_13378 || (_13284 == 0.0f)) ? 0.0f : _13384) : _13284);
                                        _17849 = asuint(_9185 ? ((_13378 || (_13289 == 0.0f)) ? 0.0f : _13390) : _13289);
                                        _18014 = true;
                                    }
                                    else
                                    {
                                        _17844 = _114;
                                        _17845 = _114;
                                        _17846 = _114;
                                        _17847 = _114;
                                        _17848 = _114;
                                        _17849 = _114;
                                        _18014 = false;
                                    }
                                    _13396 = _17844;
                                    _13397 = _17845;
                                    _13398 = _17846;
                                    _13399 = _17847;
                                    _13400 = _17848;
                                    _13401 = _17849;
                                    _17999 = _17998;
                                    _17760 = _18014;
                                }
                                uint _17816;
                                uint _17818;
                                uint _17820;
                                uint _17822;
                                uint _17824;
                                uint _17826;
                                bool _18006;
                                if (_17760)
                                {
                                    float _13402 = asfloat(_13399);
                                    float _13403 = asfloat(_9113);
                                    float _13404 = asfloat(_13396);
                                    uint _13406 = asuint(mad(_13402, _13403, _13404));
                                    float _13407 = asfloat(_13398);
                                    float _13408 = asfloat(_9114);
                                    float _13409 = asfloat(_13400);
                                    float _13412 = asfloat(_13397);
                                    float _13413 = asfloat(_9110);
                                    float _13414 = asfloat(_13401);
                                    float _13417 = asfloat(_9169);
                                    float _13420 = asfloat(_9170);
                                    float _13423 = asfloat(_9168);
                                    precise float _13426 = _13407 * _13420;
                                    float _13430 = ((_13407 == 0.0f) || (_13420 == 0.0f)) ? 0.0f : _13426;
                                    uint _13431 = asuint(_13430);
                                    precise float _13432 = _13412 * _13423;
                                    float _13436 = ((_13412 == 0.0f) || (_13423 == 0.0f)) ? 0.0f : _13432;
                                    uint _13437 = asuint(_13436);
                                    uint _13438 = _568 ? _13406 : asuint(mad(_13404, _13417, _13403));
                                    uint _13439 = _568 ? asuint(mad(_13407, _13408, _13409)) : asuint(mad(_13409, _13420, _13408));
                                    uint _13440 = _568 ? asuint(mad(_13412, _13413, _13414)) : asuint(mad(_13414, _13423, _13413));
                                    precise float _13441 = _13402 * _13417;
                                    float _13445 = ((_13402 == 0.0f) || (_13417 == 0.0f)) ? 0.0f : _13441;
                                    uint _13446 = asuint(_13445);
                                    uint _13641;
                                    uint _13642;
                                    uint _13643;
                                    uint _13644;
                                    uint _13645;
                                    uint _13646;
                                    if (_1739)
                                    {
                                        uint _13447 = 600u + _968;
                                        uint _13455 = 604u + _968;
                                        precise float _13463 = _3305 - asfloat(heap_ByteAddressBuffer(_956).Load<uint>((min(((_13455 < _968) ? 604u : _13455), 2147483584u) >> 2u) * 4));
                                        precise float _13464 = _3306 - asfloat(heap_ByteAddressBuffer(_956).Load<uint>((min(((_13447 < _968) ? 600u : _13447), 2147483584u) >> 2u) * 4));
                                        precise float _13468 = sqrt(mad(_13464, _13464, mad(_13463, _13463, _3308))) - _3275;
                                        precise float _13469 = _13468 - _3300;
                                        precise float _13470 = _13469 * _3302;
                                        uint _17838;
                                        uint _17839;
                                        uint _17840;
                                        uint _17841;
                                        uint _17842;
                                        uint _17843;
                                        if (0.0f < clamp(((_13469 == 0.0f) || (_3302 == 0.0f)) ? 0.0f : _13470, 0.0f, 1.0f))
                                        {
                                            bool _13479 = (_1696 >= _1682) && (_1696 >= _1683);
                                            bool _13480 = _1683 >= _1682;
                                            precise float _13483 = (_13479 ? _563 : (_13480 ? _595 : _581)) * 2.0f;
                                            bool _13484 = _595 < 0.0f;
                                            precise float _13485 = (-0.0f) - _595;
                                            precise float _13486 = (-0.0f) - _563;
                                            bool _13490 = _563 < 0.0f;
                                            bool _13491 = _581 < 0.0f;
                                            precise float _13492 = (-0.0f) - _581;
                                            precise float _13498 = 1.0f / abs(_13483);
                                            precise float _13504 = (_13479 ? (_13490 ? _13492 : _581) : (_13480 ? _581 : (_13491 ? _563 : _13486))) * _13498;
                                            precise float _13505 = _13504 + 1.5f;
                                            precise float _13506 = (_13479 ? _13485 : (_13480 ? (_13484 ? _13486 : _563) : _13485)) * _13498;
                                            precise float _13507 = _13506 + 1.5f;
                                            uint _13516 = asuint(asfloat(table_lists.Load<uint>((min((((_160 + 736u) >> 5u) << 2u), 2147483584u) >> 2u) * 4)));
                                            bool _13518 = (_13516 >> 31u) != 0u;
                                            uint _13531 = _13518 ? (_13516 << 4u) : asuint(asfloat(view_shifts.Load<uint>((min((min(_13516, 2097151u) << 2u), 2147483584u) >> 2u) * 4)));
                                            uint _13532 = 8u + _13531;
                                            float _13539 = asfloat(heap_ByteAddressBuffer(min(_13518 ? 606783u : _13516, 999999u)).Load<uint>((min(((_13532 < _13531) ? 8u : _13532), 2147483584u) >> 2u) * 4));
                                            precise float _13552 = _13505 * 2.0f;
                                            precise float _13553 = _13552 - 3.0f;
                                            precise float _13554 = _13507 * 2.0f;
                                            precise float _13555 = _13554 - 3.0f;
                                            precise float _13556 = (-0.0f) - _13553;
                                            precise float _13557 = (-0.0f) - _13555;
                                            uint _13558 = uint(_13479 ? (_13490 ? 5.0f : 4.0f) : (_13480 ? (_13484 ? 3.0f : 2.0f) : float(_13491)));
                                            bool _13559 = _13558 == 1u;
                                            bool _13561 = _13558 == 2u;
                                            bool _13563 = _13558 == 3u;
                                            bool _13565 = _13558 == 4u;
                                            bool _13567 = _13558 == 5u;
                                            float _13568 = _13567 ? _13556 : (_13565 ? _13553 : (_13563 ? _13553 : (_13561 ? _13553 : (_13559 ? (-1.0f) : 1.0f))));
                                            float _13572 = _13567 ? _13557 : (_13565 ? _13557 : (_13563 ? (-1.0f) : (_13561 ? 1.0f : _13557)));
                                            float _13577 = _13567 ? (-1.0f) : (_13565 ? 1.0f : (_13563 ? _13557 : (_13561 ? _13555 : (_13559 ? _13553 : _13556))));
                                            float4 _13579 = heap_TextureCube_float4(min(asuint(asfloat(table_lists.Load<uint>((min((((_160 + 3136u) >> 5u) << 2u), 2147483584u) >> 2u) * 4))), 999999u)).SampleLevel(_54, float3(_13568, _13572, _13577), 0.0f);
                                            float _13581 = _13579.x;
                                            float _13582 = _13579.y;
                                            float _13583 = _13579.z;
                                            float4 _13596 = heap_TextureCube_float4(min(asuint(asfloat(table_lists.Load<uint>((min((((_160 + 3488u) >> 5u) << 2u), 2147483584u) >> 2u) * 4))), 999999u)).SampleLevel(_54, float3(_13568, _13572, _13577), 0.0f);
                                            float _13598 = _13596.x;
                                            float _13599 = _13596.y;
                                            float _13600 = _13596.z;
                                            precise float _13601 = _13539 * _13581;
                                            bool _13602 = _13539 == 0.0f;
                                            precise float _13606 = _13539 * _13582;
                                            precise float _13610 = _13539 * _13583;
                                            precise float _13614 = _13600 * _13436;
                                            precise float _13620 = _13599 * _13430;
                                            precise float _13635 = _13598 * _13445;
                                            _17838 = asuint(mad(_13600, asfloat(_13440), (_13602 || (_13583 == 0.0f)) ? 0.0f : _13610));
                                            _17839 = asuint(((_13599 == 0.0f) || (_13430 == 0.0f)) ? 0.0f : _13620);
                                            _17840 = asuint(((_13600 == 0.0f) || (_13436 == 0.0f)) ? 0.0f : _13614);
                                            _17841 = asuint(((_13598 == 0.0f) || (_13445 == 0.0f)) ? 0.0f : _13635);
                                            _17842 = asuint(mad(_13598, asfloat(_13438), (_13602 || (_13581 == 0.0f)) ? 0.0f : _13601));
                                            _17843 = asuint(mad(_13599, asfloat(_13439), (_13602 || (_13582 == 0.0f)) ? 0.0f : _13606));
                                        }
                                        else
                                        {
                                            _17838 = _13440;
                                            _17839 = _13431;
                                            _17840 = _13437;
                                            _17841 = _13446;
                                            _17842 = _13438;
                                            _17843 = _13439;
                                        }
                                        _13641 = _17838;
                                        _13642 = _17839;
                                        _13643 = _17840;
                                        _13644 = _17841;
                                        _13645 = _17842;
                                        _13646 = _17843;
                                    }
                                    else
                                    {
                                        _13641 = _13440;
                                        _13642 = _13431;
                                        _13643 = _13437;
                                        _13644 = _13446;
                                        _13645 = _13438;
                                        _13646 = _13439;
                                    }
                                    float _13650 = mad(asfloat(_13643), asfloat(_4228), asfloat(_13641));
                                    float _13654 = mad(asfloat(_13644), asfloat(_4226), asfloat(_13645));
                                    float _13658 = mad(asfloat(_13642), asfloat(_4227), asfloat(_13646));
                                    uint _13666 = asuint(asfloat(table_lists.Load<uint>((min(((_83 >> 5u) << 2u), 2147483584u) >> 2u) * 4)));
                                    bool _13668 = (_13666 >> 31u) != 0u;
                                    uint _13669 = min((_13668 ? 606783u : _13666), 999999u);
                                    uint _13681 = _13668 ? (_13666 << 4u) : asuint(asfloat(view_shifts.Load<uint>((min((min(_13666, 2097151u) << 2u), 2147483584u) >> 2u) * 4)));
                                    uint _13682 = 328u + _13681;
                                    uint _13691 = 332u + _13681;
                                    uint _13700 = 336u + _13681;
                                    precise float _13708 = asfloat(heap_ByteAddressBuffer(_13669).Load<uint>((min(((_13691 < _13681) ? 332u : _13691), 2147483584u) >> 2u) * 4)) + (-1.0f);
                                    precise float _13709 = asfloat(heap_ByteAddressBuffer(_13669).Load<uint>((min(((_13682 < _13681) ? 328u : _13682), 2147483584u) >> 2u) * 4)) + (-1.0f);
                                    precise float _13710 = asfloat(heap_ByteAddressBuffer(_13669).Load<uint>((min(((_13700 < _13681) ? 336u : _13700), 2147483584u) >> 2u) * 4)) + (-1.0f);
                                    float _13712 = mad(_13708, _1702, 1.0f);
                                    float _13713 = mad(_13709, _1702, 1.0f);
                                    float _13714 = mad(_13710, _1702, 1.0f);
                                    precise float _13715 = _13712 * _13658;
                                    float _13719 = ((_13712 == 0.0f) || (_13658 == 0.0f)) ? 0.0f : _13715;
                                    precise float _13721 = _13713 * _13654;
                                    float _13725 = ((_13713 == 0.0f) || (_13654 == 0.0f)) ? 0.0f : _13721;
                                    precise float _13727 = _13714 * _13650;
                                    float _13731 = ((_13714 == 0.0f) || (_13650 == 0.0f)) ? 0.0f : _13727;
                                    uint _14752;
                                    uint _14753;
                                    uint _14754;
                                    uint _14755;
                                    uint _14756;
                                    if (_1739 ? _568 : true)
                                    {
                                        _14752 = asuint(_13731);
                                        _14753 = _4226;
                                        _14754 = _4227;
                                        _14755 = asuint(_13719);
                                        _14756 = asuint(_13725);
                                    }
                                    else
                                    {
                                        precise float _13734 = 10000.0f - _3246;
                                        uint _13735 = asuint(_13734);
                                        precise float _13736 = 10000.0f - _3244;
                                        precise float _13737 = 10000.0f - _3245;
                                        precise float _13738 = _3275 + _13734;
                                        precise float _13739 = _13738 * _13738;
                                        bool _13740 = (-0.0f) < _563;
                                        uint _14031;
                                        uint _14032;
                                        uint _14033;
                                        uint _14034;
                                        uint _14035;
                                        uint _14036;
                                        uint _14037;
                                        uint _14038;
                                        uint _14039;
                                        uint _14040;
                                        if (_13740)
                                        {
                                            float _13744 = ((_13735 & 2147483647u) == 0u) ? 0.0f : max(0.0f, _13734);
                                            precise float _13745 = _13744 * _4230;
                                            float _13749 = ((_13744 == 0.0f) || (_4230 == 0.0f)) ? 0.0f : _13745;
                                            uint _13759 = asuint(asfloat(table_lists.Load<uint>((min((((_160 + 992u) >> 5u) << 2u), 2147483584u) >> 2u) * 4)));
                                            bool _13761 = (_13759 >> 31u) != 0u;
                                            uint _13762 = min((_13761 ? 606783u : _13759), 999999u);
                                            uint _13774 = _13761 ? (_13759 << 4u) : asuint(asfloat(view_shifts.Load<uint>((min((min(_13759, 2097151u) << 2u), 2147483584u) >> 2u) * 4)));
                                            uint _13775 = 1772u + _13774;
                                            uint _13783 = 1776u + _13774;
                                            uint _13791 = 1760u + _13774;
                                            uint _13799 = 1764u + _13774;
                                            uint _13809 = 600u + _968;
                                            uint _13817 = 604u + _968;
                                            uint _13833 = asuint(asfloat(table_lists.Load<uint>((min((((_160 + 736u) >> 5u) << 2u), 2147483584u) >> 2u) * 4)));
                                            bool _13835 = (_13833 >> 31u) != 0u;
                                            uint _13848 = _13835 ? (_13833 << 4u) : asuint(asfloat(view_shifts.Load<uint>((min((min(_13833, 2097151u) << 2u), 2147483584u) >> 2u) * 4)));
                                            uint _13849 = 8u + _13848;
                                            float _13856 = asfloat(heap_ByteAddressBuffer(min(_13835 ? 606783u : _13833, 999999u)).Load<uint>((min(((_13849 < _13848) ? 8u : _13849), 2147483584u) >> 2u) * 4));
                                            float4 _13871 = heap_Texture2D_float4(min(asuint(asfloat(table_lists.Load<uint>((min((((_160 + 1760u) >> 5u) << 2u), 2147483584u) >> 2u) * 4))), 999999u)).SampleLevel(_54, float2(mad(asfloat(heap_ByteAddressBuffer(_13762).Load<uint>((min(((_13791 < _13774) ? 1760u : _13791), 2147483584u) >> 2u) * 4)), mad(_13749, _581, _13736), asfloat(heap_ByteAddressBuffer(_13762).Load<uint>((min(((_13775 < _13774) ? 1772u : _13775), 2147483584u) >> 2u) * 4))), mad(asfloat(heap_ByteAddressBuffer(_13762).Load<uint>((min(((_13799 < _13774) ? 1764u : _13799), 2147483584u) >> 2u) * 4)), mad(_13749, _595, _13737), asfloat(heap_ByteAddressBuffer(_13762).Load<uint>((min(((_13783 < _13774) ? 1776u : _13783), 2147483584u) >> 2u) * 4)))), 0.0f);
                                            float _13873 = _13871.x;
                                            float _13874 = _13871.y;
                                            uint _13875 = asuint(_13874);
                                            float _13876 = _13871.z;
                                            uint _13877 = asuint(_13876);
                                            precise float _13878 = _13736 - asfloat(heap_ByteAddressBuffer(_956).Load<uint>((min(((_13809 < _968) ? 600u : _13809), 2147483584u) >> 2u) * 4));
                                            precise float _13879 = _13737 - asfloat(heap_ByteAddressBuffer(_956).Load<uint>((min(((_13817 < _968) ? 604u : _13817), 2147483584u) >> 2u) * 4));
                                            precise float _13880 = _13878 * _13878;
                                            precise float _13881 = _13879 * _13879;
                                            precise float _13883 = _13881 + _13880;
                                            precise float _13885 = _13739 + _13883;
                                            precise float _13887 = sqrt(_13885) - _3275;
                                            precise float _13888 = _13887 - _3300;
                                            precise float _13889 = _3302 * _13888;
                                            float _13893 = ((_3302 == 0.0f) || (_13888 == 0.0f)) ? 0.0f : _13889;
                                            float _13899 = clamp(((asuint(_13893) & 2147483647u) == 0u) ? _13893 : max(_13893, _13893), 0.0f, 1.0f);
                                            precise float _13902 = _13856 * _13873;
                                            bool _13903 = _13856 == 0.0f;
                                            float _13906 = (_13903 || (_13873 == 0.0f)) ? 0.0f : _13902;
                                            precise float _13908 = _13856 * _13874;
                                            float _13911 = (_13903 || (_13874 == 0.0f)) ? 0.0f : _13908;
                                            precise float _13913 = _13856 * _13876;
                                            float _13916 = (_13903 || (_13876 == 0.0f)) ? 0.0f : _13913;
                                            uint _17828;
                                            uint _17829;
                                            uint _17830;
                                            uint _17831;
                                            uint _17832;
                                            uint _17833;
                                            uint _17834;
                                            uint _17835;
                                            uint _17836;
                                            uint _17837;
                                            if (0.0f >= _13899)
                                            {
                                                _17828 = _582;
                                                _17829 = _596;
                                                _17830 = asuint(_13911);
                                                _17831 = _13875;
                                                _17832 = _13877;
                                                _17833 = asuint(_13916);
                                                _17834 = asuint(_13899);
                                                _17835 = asuint(_13881);
                                                _17836 = asuint(_13883);
                                                _17837 = asuint(_13906);
                                            }
                                            else
                                            {
                                                precise float _13918 = (-0.0f) - _563;
                                                float _13919 = abs(_13918);
                                                bool _13922 = (_13919 >= _1682) && (_13919 >= _1683);
                                                bool _13923 = _1683 >= _1682;
                                                precise float _13926 = (_13922 ? _13918 : (_13923 ? _595 : _581)) * 2.0f;
                                                bool _13927 = _595 < 0.0f;
                                                precise float _13928 = (-0.0f) - _595;
                                                precise float _13929 = (-0.0f) - _13918;
                                                float _13932 = _13922 ? _13928 : (_13923 ? (_13927 ? _13929 : _13918) : _13928);
                                                precise float _13935 = 1.0f / abs(_13926);
                                                bool _13937 = _13918 < 0.0f;
                                                bool _13938 = _581 < 0.0f;
                                                precise float _13939 = (-0.0f) - _581;
                                                precise float _13949 = (_13922 ? (_13937 ? _13939 : _581) : (_13923 ? _581 : (_13938 ? _13918 : _13929))) * _13935;
                                                precise float _13950 = _13949 + 1.5f;
                                                precise float _13951 = _13932 * _13935;
                                                precise float _13952 = _13951 + 1.5f;
                                                precise float _13964 = _13950 * 2.0f;
                                                precise float _13965 = _13964 - 3.0f;
                                                precise float _13966 = _13952 * 2.0f;
                                                precise float _13967 = _13966 - 3.0f;
                                                precise float _13968 = (-0.0f) - _13965;
                                                precise float _13969 = (-0.0f) - _13967;
                                                uint _13970 = uint(_13922 ? (_13937 ? 5.0f : 4.0f) : (_13923 ? (_13927 ? 3.0f : 2.0f) : float(_13938)));
                                                bool _13971 = _13970 == 1u;
                                                bool _13973 = _13970 == 2u;
                                                bool _13975 = _13970 == 3u;
                                                bool _13977 = _13970 == 4u;
                                                bool _13979 = _13970 == 5u;
                                                float _13980 = _13979 ? _13968 : (_13977 ? _13965 : (_13975 ? _13965 : (_13973 ? _13965 : (_13971 ? (-1.0f) : 1.0f))));
                                                float _13984 = _13979 ? _13969 : (_13977 ? _13969 : (_13975 ? (-1.0f) : (_13973 ? 1.0f : _13969)));
                                                float _13989 = _13979 ? (-1.0f) : (_13977 ? 1.0f : (_13975 ? _13969 : (_13973 ? _13967 : (_13971 ? _13965 : _13968))));
                                                float4 _13991 = heap_TextureCube_float4(min(asuint(asfloat(table_lists.Load<uint>((min((((_160 + 3136u) >> 5u) << 2u), 2147483584u) >> 2u) * 4))), 999999u)).SampleLevel(_54, float3(_13980, _13984, _13989), 0.0f);
                                                float _13993 = _13991.x;
                                                float _13994 = _13991.y;
                                                float _13995 = _13991.z;
                                                float4 _14008 = heap_TextureCube_float4(min(asuint(asfloat(table_lists.Load<uint>((min((((_160 + 3488u) >> 5u) << 2u), 2147483584u) >> 2u) * 4))), 999999u)).SampleLevel(_54, float3(_13980, _13984, _13989), 0.0f);
                                                precise float _14013 = _13856 * _13993;
                                                precise float _14017 = _13856 * _13994;
                                                precise float _14021 = _13856 * _13995;
                                                uint _14026 = asuint(mad(_14008.x, _13906, (_13903 || (_13993 == 0.0f)) ? 0.0f : _14013));
                                                uint _14028 = asuint(mad(_14008.y, _13911, (_13903 || (_13994 == 0.0f)) ? 0.0f : _14017));
                                                uint _14030 = asuint(mad(_14008.z, _13916, (_13903 || (_13995 == 0.0f)) ? 0.0f : _14021));
                                                _17828 = _14026;
                                                _17829 = _14028;
                                                _17830 = _14028;
                                                _17831 = _13875;
                                                _17832 = _13877;
                                                _17833 = _14030;
                                                _17834 = asuint(_13935);
                                                _17835 = asuint(_13932);
                                                _17836 = _14030;
                                                _17837 = _14026;
                                            }
                                            _14031 = _17828;
                                            _14032 = _17829;
                                            _14033 = _17830;
                                            _14034 = _17831;
                                            _14035 = _17832;
                                            _14036 = _17833;
                                            _14037 = _17834;
                                            _14038 = _17835;
                                            _14039 = _17836;
                                            _14040 = _17837;
                                        }
                                        else
                                        {
                                            _14031 = _582;
                                            _14032 = _596;
                                            _14033 = asuint(_572);
                                            _14034 = asuint(_534);
                                            _14035 = asuint(_586);
                                            _14036 = _13406;
                                            _14037 = _1754;
                                            _14038 = _1707;
                                            _14039 = _13735;
                                            _14040 = asuint(_13710);
                                        }
                                        uint _14716;
                                        uint _14717;
                                        uint _14718;
                                        uint _14719;
                                        uint _14720;
                                        if (_13740)
                                        {
                                            _14716 = _14033;
                                            _14717 = _14036;
                                            _14718 = _4226;
                                            _14719 = _14039;
                                            _14720 = _14040;
                                        }
                                        else
                                        {
                                            uint _14041 = 600u + _968;
                                            uint _14049 = 604u + _968;
                                            precise float _14057 = _13736 - asfloat(heap_ByteAddressBuffer(_956).Load<uint>((min(((_14041 < _968) ? 600u : _14041), 2147483584u) >> 2u) * 4));
                                            precise float _14058 = _13737 - asfloat(heap_ByteAddressBuffer(_956).Load<uint>((min(((_14049 < _968) ? 604u : _14049), 2147483584u) >> 2u) * 4));
                                            precise float _14059 = _14057 * _14057;
                                            precise float _14060 = _14058 * _14058;
                                            precise float _14061 = _14060 + _14059;
                                            precise float _14062 = _13739 + _14061;
                                            precise float _14064 = sqrt(_14062) - _3275;
                                            precise float _14065 = _14064 - _3300;
                                            precise float _14066 = _3302 * _14065;
                                            float _14070 = ((_3302 == 0.0f) || (_14065 == 0.0f)) ? 0.0f : _14066;
                                            bool _14079 = _1739 && (_568 ? false : true);
                                            uint _14081 = ((0.0f < clamp(((asuint(_14070) & 2147483647u) == 0u) ? _14070 : max(_14070, _14070), 0.0f, 1.0f)) && _14079) ? 0u : 1065353216u;
                                            float _14082 = asfloat(_14081);
                                            uint _14462;
                                            uint _14463;
                                            uint _14464;
                                            uint _14465;
                                            if (0.0f >= _14082)
                                            {
                                                _14462 = _4226;
                                                _14463 = 0u;
                                                _14464 = 0u;
                                                _14465 = 0u;
                                            }
                                            else
                                            {
                                                uint _14093 = asuint(asfloat(uint4(_114, _114, _114, heap_ByteAddressBuffer(_3258).Load<uint>(((min((_3260 + 2768u), 2147483584u) >> 2u) + 3u) * 4))).w);
                                                float _14099 = asfloat(heap_ByteAddressBuffer(_3258).Load<uint>((min((_3260 + 2784u), 2147483584u) >> 2u) * 4));
                                                float _14100 = float(_14093);
                                                precise float _14101 = 1.0f / _14100;
                                                precise float _14102 = _14101 * 0.5f;
                                                precise float _14103 = 1.0f + _14102;
                                                precise float _14104 = _14099 * _14103;
                                                uint _14439;
                                                uint _14440;
                                                uint _14441;
                                                uint _14442;
                                                if (10000.0f > (((_14099 == 0.0f) || (_14103 == 0.0f)) ? 0.0f : _14104))
                                                {
                                                    _14439 = _4226;
                                                    _14440 = 0u;
                                                    _14441 = 0u;
                                                    _14442 = 0u;
                                                }
                                                else
                                                {
                                                    precise float _14110 = 1.0f / _14099;
                                                    precise float _14112 = (-0.0f) - _563;
                                                    precise float _14114 = _14112 + asfloat(_14038);
                                                    float _14115 = asfloat(_14034);
                                                    precise float _14116 = 0.5f * _14115;
                                                    float _14118 = (_14115 == 0.0f) ? 0.0f : _14116;
                                                    precise float _14120 = _14114 + asfloat(_14037);
                                                    float _14121 = asfloat(_14033);
                                                    float _14122 = asfloat(_14035);
                                                    precise float _14123 = _14121 - _14122;
                                                    precise float _14124 = _14122 + _14121;
                                                    precise float _14125 = _13736 * _14110;
                                                    bool _14127 = _14110 == 0.0f;
                                                    precise float _14130 = _13737 * _14110;
                                                    precise float _14134 = 1.0f / _14120;
                                                    precise float _14135 = _14118 * _14124;
                                                    bool _14136 = _14118 == 0.0f;
                                                    precise float _14140 = 1.0f + (((_13736 == 0.0f) || _14127) ? 0.0f : _14125);
                                                    precise float _14141 = 4294966784.0f * _14101;
                                                    precise float _14144 = 1.0f + (((_13737 == 0.0f) || _14127) ? 0.0f : _14130);
                                                    precise float _14145 = _14118 * _14123;
                                                    precise float _14149 = _14140 * _14100;
                                                    bool _14151 = _14100 == 0.0f;
                                                    precise float _14154 = _14144 * _14100;
                                                    float _14158 = mad((_14136 || (_14123 == 0.0f)) ? 0.0f : _14145, _14134, 0.5f);
                                                    float _14159 = mad((_14136 || (_14124 == 0.0f)) ? 0.0f : _14135, _14134, 0.5f);
                                                    precise float _14160 = (-0.5f) + (((_14140 == 0.0f) || _14151) ? 0.0f : _14149);
                                                    precise float _14162 = (-0.5f) + (((_14144 == 0.0f) || _14151) ? 0.0f : _14154);
                                                    uint _14164 = WaveReadLaneFirst(uint((_14101 == 0.0f) ? 0.0f : _14141));
                                                    uint _14165 = WaveReadLaneFirst(uint(int(_14160)));
                                                    uint64_t _14175 = uint64_t(_14164 + uint((uint64_t(_14164) * uint64_t((-_14093) * _14164)) >> 32ull));
                                                    uint _14179 = WaveReadLaneFirst(uint(int(_14162)));
                                                    uint _14181 = _14165 - (uint((uint64_t(_14165) * _14175) >> 32ull) * _14093);
                                                    uint _14188 = (_14093 <= _14181) ? (_14181 - _14093) : _14181;
                                                    uint _14193 = _14179 - (uint((uint64_t(_14179) * _14175) >> 32ull) * _14093);
                                                    float _14194 = float(int((_14093 <= _14188) ? (_14188 - _14093) : _14188));
                                                    uint _14203 = asuint(asfloat(heap_ByteAddressBuffer(_3258).Load<uint>((min((_3260 + 2832u), 2147483584u) >> 2u) * 4)));
                                                    uint _14204 = (_14093 <= _14193) ? (_14193 - _14093) : _14193;
                                                    uint _14208 = _14165 + 1u;
                                                    float _14209 = float(int((_14093 <= _14204) ? (_14204 - _14093) : _14204));
                                                    uint _14215 = _14208 - (uint((uint64_t(_14208) * _14175) >> 32ull) * _14093);
                                                    uint _14218 = (_14093 <= _14215) ? (_14215 - _14093) : _14215;
                                                    float _14221 = float(_14203);
                                                    uint _14223 = _14179 + 1u;
                                                    precise float _14231 = (-0.5f) + _14221;
                                                    uint _14233 = _14223 - (uint((uint64_t(_14223) * _14175) >> 32ull) * _14093);
                                                    precise float _14234 = _14221 * _14159;
                                                    bool _14235 = _14221 == 0.0f;
                                                    float _14238 = (_14235 || (_14159 == 0.0f)) ? 0.0f : _14234;
                                                    precise float _14242 = _14221 * _14158;
                                                    float _14245 = (_14235 || (_14158 == 0.0f)) ? 0.0f : _14242;
                                                    uint _14247 = (_14093 <= _14233) ? (_14233 - _14093) : _14233;
                                                    float _14248 = float(int((_14093 <= _14218) ? (_14218 - _14093) : _14218));
                                                    float _14251 = min(_14245, 0.5f);
                                                    bool _14259 = (asuint(_14231) & 2147483647u) > 2139095040u;
                                                    float _14261 = (((asuint(_14245) & 2147483647u) > 2139095040u) || _14259) ? min(_14251, _14231) : max(_14251, min(max(_14245, 0.5f), _14231));
                                                    precise float _14263 = _14194 * _14221;
                                                    precise float _14267 = _14209 * _14221;
                                                    precise float _14271 = 1.0f / float(_14203 * _14093);
                                                    float _14272 = min(_14238, 0.5f);
                                                    float _14280 = (((asuint(_14238) & 2147483647u) > 2139095040u) || _14259) ? min(_14272, _14231) : max(_14272, min(max(_14238, 0.5f), _14231));
                                                    precise float _14281 = _14248 * _14221;
                                                    float _14285 = float(int((_14093 <= _14247) ? (_14247 - _14093) : _14247));
                                                    precise float _14286 = (((_14209 == 0.0f) || _14235) ? 0.0f : _14267) + _14261;
                                                    precise float _14287 = (((_14194 == 0.0f) || _14235) ? 0.0f : _14263) + _14280;
                                                    float _14288 = frac(_14162);
                                                    float _14290 = (_14288 >= 1.0f) ? 0.999999940395355224609375f : _14288;
                                                    precise float _14291 = _14285 * _14221;
                                                    precise float _14295 = _14286 * _14271;
                                                    bool _14297 = _14271 == 0.0f;
                                                    float _14299 = ((_14286 == 0.0f) || _14297) ? 0.0f : _14295;
                                                    precise float _14300 = (((_14248 == 0.0f) || _14235) ? 0.0f : _14281) + _14280;
                                                    precise float _14301 = _14287 * _14271;
                                                    float _14304 = ((_14287 == 0.0f) || _14297) ? 0.0f : _14301;
                                                    precise float _14305 = (((_14285 == 0.0f) || _14235) ? 0.0f : _14291) + _14261;
                                                    precise float _14306 = 1.0f - _14290;
                                                    precise float _14307 = _14300 * _14271;
                                                    float _14310 = ((_14300 == 0.0f) || _14297) ? 0.0f : _14307;
                                                    uint _14319 = asuint(asfloat(table_lists.Load<uint>((min((((_160 + 2880u) >> 5u) << 2u), 2147483584u) >> 2u) * 4)));
                                                    float4 _14324 = heap_Texture2D_float4(_14319).SampleLevel(_54, float2(_14304, _14299), 0.0f);
                                                    float _14326 = _14324.x;
                                                    float _14327 = _14324.y;
                                                    float _14328 = _14324.z;
                                                    uint _14337 = asuint(asfloat(table_lists.Load<uint>((min((((_160 + 736u) >> 5u) << 2u), 2147483584u) >> 2u) * 4)));
                                                    bool _14339 = (_14337 >> 31u) != 0u;
                                                    uint _14352 = _14339 ? (_14337 << 4u) : asuint(asfloat(view_shifts.Load<uint>((min((min(_14337, 2097151u) << 2u), 2147483584u) >> 2u) * 4)));
                                                    uint _14353 = 8u + _14352;
                                                    float _14360 = asfloat(heap_ByteAddressBuffer(min(_14339 ? 606783u : _14337, 999999u)).Load<uint>((min(((_14353 < _14352) ? 8u : _14353), 2147483584u) >> 2u) * 4));
                                                    float4 _14361 = heap_Texture2D_float4(_14319).SampleLevel(_54, float2(_14310, _14299), 0.0f);
                                                    float _14364 = _14361.y;
                                                    precise float _14367 = _14305 * _14271;
                                                    float _14370 = ((_14305 == 0.0f) || _14297) ? 0.0f : _14367;
                                                    float _14371 = frac(_14160);
                                                    float _14373 = (_14371 >= 1.0f) ? 0.999999940395355224609375f : _14371;
                                                    float4 _14374 = heap_Texture2D_float4(_14319).SampleLevel(_54, float2(_14304, _14370), 0.0f);
                                                    float4 _14379 = heap_Texture2D_float4(_14319).SampleLevel(_54, float2(_14310, _14370), 0.0f);
                                                    precise float _14384 = 1.0f - _14373;
                                                    precise float _14385 = _14373 * _14306;
                                                    bool _14386 = _14373 == 0.0f;
                                                    bool _14387 = _14306 == 0.0f;
                                                    float _14389 = (_14386 || _14387) ? 0.0f : _14385;
                                                    precise float _14390 = _14384 * _14306;
                                                    bool _14391 = _14384 == 0.0f;
                                                    float _14393 = (_14391 || _14387) ? 0.0f : _14390;
                                                    precise float _14394 = _14290 * _14384;
                                                    bool _14395 = _14290 == 0.0f;
                                                    float _14397 = (_14395 || _14391) ? 0.0f : _14394;
                                                    precise float _14398 = _14373 * _14290;
                                                    float _14400 = (_14386 || _14395) ? 0.0f : _14398;
                                                    precise float _14401 = _14393 * _14328;
                                                    bool _14402 = _14393 == 0.0f;
                                                    precise float _14406 = _14393 * _14327;
                                                    precise float _14410 = _14393 * _14326;
                                                    float _14420 = mad(_14400, _14379.z, mad(_14397, _14374.z, mad(_14389, _14361.z, (_14402 || (_14328 == 0.0f)) ? 0.0f : _14401)));
                                                    float _14421 = mad(_14400, _14379.y, mad(_14397, _14374.y, mad(_14389, _14364, (_14402 || (_14327 == 0.0f)) ? 0.0f : _14406)));
                                                    float _14422 = mad(_14400, _14379.x, mad(_14397, _14374.x, mad(_14389, _14361.x, (_14402 || (_14326 == 0.0f)) ? 0.0f : _14410)));
                                                    precise float _14423 = _14360 * _14420;
                                                    bool _14424 = _14360 == 0.0f;
                                                    precise float _14429 = _14360 * _14421;
                                                    precise float _14434 = _14360 * _14422;
                                                    _14439 = asuint(_14364);
                                                    _14440 = asuint((_14424 || (_14420 == 0.0f)) ? 0.0f : _14423);
                                                    _14441 = asuint((_14424 || (_14422 == 0.0f)) ? 0.0f : _14434);
                                                    _14442 = asuint((_14424 || (_14421 == 0.0f)) ? 0.0f : _14429);
                                                }
                                                float _14443 = asfloat(_14441);
                                                precise float _14444 = _14082 * _14443;
                                                bool _14445 = _14082 == 0.0f;
                                                float _14450 = asfloat(_14442);
                                                precise float _14451 = _14082 * _14450;
                                                float _14456 = asfloat(_14440);
                                                precise float _14457 = _14082 * _14456;
                                                _14462 = _14439;
                                                _14463 = asuint((_14445 || (_14456 == 0.0f)) ? 0.0f : _14457);
                                                _14464 = asuint((_14445 || (_14450 == 0.0f)) ? 0.0f : _14451);
                                                _14465 = asuint((_14445 || (_14443 == 0.0f)) ? 0.0f : _14444);
                                            }
                                            float _14466 = asfloat(_14465);
                                            float _14468 = asfloat(_14464);
                                            float _14470 = asfloat(_14463);
                                            float _14476 = asfloat(((0.0f == _14470) && ((0.0f == _14468) && ((0.0f == _14466) && _14079))) ? 0u : _14081);
                                            uint _14612;
                                            uint _14613;
                                            uint _14614;
                                            uint _14615;
                                            if (1.0f > _14476)
                                            {
                                                float _14478 = asfloat(_14031);
                                                float _14479 = asfloat(_14032);
                                                precise float _14480 = (-0.0f) - _563;
                                                float _14481 = abs(_14478);
                                                float _14482 = abs(_14479);
                                                float _14483 = abs(_14480);
                                                bool _14486 = (_14483 >= _14481) && (_14483 >= _14482);
                                                bool _14487 = _14482 >= _14481;
                                                precise float _14490 = (_14486 ? _14480 : (_14487 ? _14479 : _14478)) * 2.0f;
                                                bool _14491 = _14479 < 0.0f;
                                                precise float _14492 = (-0.0f) - _14479;
                                                precise float _14493 = (-0.0f) - _14480;
                                                precise float _14498 = 1.0f / abs(_14490);
                                                bool _14499 = _14480 < 0.0f;
                                                bool _14500 = _14478 < 0.0f;
                                                precise float _14501 = (-0.0f) - _14478;
                                                precise float _14506 = (_14486 ? (_14499 ? _14501 : _14478) : (_14487 ? _14478 : (_14500 ? _14480 : _14493))) * _14498;
                                                precise float _14507 = _14506 + 1.5f;
                                                precise float _14508 = (_14486 ? _14492 : (_14487 ? (_14491 ? _14493 : _14480) : _14492)) * _14498;
                                                precise float _14509 = _14508 + 1.5f;
                                                precise float _14515 = 1.0f - _14476;
                                                uint _14524 = asuint(asfloat(table_lists.Load<uint>((min((((_160 + 736u) >> 5u) << 2u), 2147483584u) >> 2u) * 4)));
                                                bool _14526 = (_14524 >> 31u) != 0u;
                                                uint _14539 = _14526 ? (_14524 << 4u) : asuint(asfloat(view_shifts.Load<uint>((min((min(_14524, 2097151u) << 2u), 2147483584u) >> 2u) * 4)));
                                                uint _14540 = 8u + _14539;
                                                float _14547 = asfloat(heap_ByteAddressBuffer(min(_14526 ? 606783u : _14524, 999999u)).Load<uint>((min(((_14540 < _14539) ? 8u : _14540), 2147483584u) >> 2u) * 4));
                                                precise float _14560 = _14507 * 2.0f;
                                                precise float _14561 = _14560 - 3.0f;
                                                precise float _14562 = _14509 * 2.0f;
                                                precise float _14563 = _14562 - 3.0f;
                                                precise float _14564 = (-0.0f) - _14561;
                                                precise float _14565 = (-0.0f) - _14563;
                                                uint _14566 = uint(_14486 ? (_14499 ? 5.0f : 4.0f) : (_14487 ? (_14491 ? 3.0f : 2.0f) : float(_14500)));
                                                bool _14567 = _14566 == 1u;
                                                bool _14569 = _14566 == 2u;
                                                bool _14571 = _14566 == 3u;
                                                bool _14573 = _14566 == 4u;
                                                bool _14575 = _14566 == 5u;
                                                float4 _14587 = heap_TextureCube_float4(min(asuint(asfloat(table_lists.Load<uint>((min((((_160 + 3744u) >> 5u) << 2u), 2147483584u) >> 2u) * 4))), 999999u)).SampleLevel(_54, float3(_14575 ? _14564 : (_14573 ? _14561 : (_14571 ? _14561 : (_14569 ? _14561 : (_14567 ? (-1.0f) : 1.0f)))), _14575 ? _14565 : (_14573 ? _14565 : (_14571 ? (-1.0f) : (_14569 ? 1.0f : _14565))), _14575 ? (-1.0f) : (_14573 ? 1.0f : (_14571 ? _14565 : (_14569 ? _14563 : (_14567 ? _14561 : _14564))))), 0.0f);
                                                float _14589 = _14587.x;
                                                float _14590 = _14587.y;
                                                float _14591 = _14587.z;
                                                precise float _14593 = _14589 * _14515;
                                                bool _14595 = _14515 == 0.0f;
                                                precise float _14598 = _14590 * _14515;
                                                precise float _14602 = _14591 * _14515;
                                                _14612 = asuint(_14591);
                                                _14613 = asuint(mad(_14547, ((_14591 == 0.0f) || _14595) ? 0.0f : _14602, _14470));
                                                _14614 = asuint(mad(_14547, ((_14590 == 0.0f) || _14595) ? 0.0f : _14598, _14468));
                                                _14615 = asuint(mad(_14547, ((_14589 == 0.0f) || _14595) ? 0.0f : _14593, _14466));
                                            }
                                            else
                                            {
                                                _14612 = _14462;
                                                _14613 = _14463;
                                                _14614 = _14464;
                                                _14615 = _14465;
                                            }
                                            precise float _14616 = 1.0f - _3285;
                                            uint _14617 = 1824u + _968;
                                            uint _14625 = 1832u + _968;
                                            float _14632 = asfloat(heap_ByteAddressBuffer(_956).Load<uint>((min(((_14625 < _968) ? 1832u : _14625), 2147483584u) >> 2u) * 4));
                                            precise float _14633 = 1.0f / asfloat(heap_ByteAddressBuffer(_956).Load<uint>((min(((_14617 < _968) ? 1824u : _14617), 2147483584u) >> 2u) * 4));
                                            uint _14635 = WaveReadLaneFirst(asuint(_14633));
                                            uint _14638 = (_14635 >> 23u) & 255u;
                                            bool _14642 = _14638 == 255u;
                                            bool _14643 = (_14635 & 8388607u) == 0u;
                                            uint _14648 = _14642 ? 9u : ((_14638 == 0u) ? (_14643 ? 6u : 7u) : 8u);
                                            float _14661 = asfloat(((((516u >> (((!_14643) && _14642) ? uint((_14635 & 4194304u) != 0u) : (((_14635 >> 31u) != 0u) ? (11u - _14648) : _14648))) & 1u) != 0u) && _14079) ? (_14635 & 2147483647u) : _14635);
                                            precise float _14662 = 17320.5078125f * _14661;
                                            float _14665 = (_14661 == 0.0f) ? 0.0f : _14662;
                                            float _14670 = ((asuint(_14665) & 2147483647u) == 0u) ? 0.0f : max(0.0f, _14665);
                                            uint _14673 = 1065353216u | asuint(_14670);
                                            float _14677 = ((_14673 & 2147483647u) == 0u) ? asfloat(_14673) : min(1.0f, _14670);
                                            precise float _14678 = _14616 * _14677;
                                            precise float _14683 = _3285 + (((_14616 == 0.0f) || (_14677 == 0.0f)) ? 0.0f : _14678);
                                            float _14684 = asfloat(_14615);
                                            precise float _14685 = _14683 * _14684;
                                            bool _14686 = _14683 == 0.0f;
                                            float _14689 = (_14686 || (_14684 == 0.0f)) ? 0.0f : _14685;
                                            float _14690 = asfloat(_14613);
                                            precise float _14691 = _14683 * _14690;
                                            float _14694 = (_14686 || (_14690 == 0.0f)) ? 0.0f : _14691;
                                            float _14695 = asfloat(_14614);
                                            precise float _14696 = _14683 * _14695;
                                            float _14699 = (_14686 || (_14695 == 0.0f)) ? 0.0f : _14696;
                                            precise float _14700 = _14632 * _14689;
                                            bool _14701 = _14632 == 0.0f;
                                            precise float _14706 = _14632 * _14694;
                                            precise float _14711 = _14632 * _14699;
                                            _14716 = asuint((_14701 || (_14699 == 0.0f)) ? 0.0f : _14711);
                                            _14717 = asuint((_14701 || (_14694 == 0.0f)) ? 0.0f : _14706);
                                            _14718 = _14612;
                                            _14719 = _14613;
                                            _14720 = asuint((_14701 || (_14689 == 0.0f)) ? 0.0f : _14700);
                                        }
                                        precise float _14721 = (-0.0f) - _563;
                                        float _14722 = min(_14721, 9.9999997473787516355514526367188e-05f);
                                        precise float _14732 = asfloat(_14716) - _13719;
                                        precise float _14734 = asfloat(_14717) - _13731;
                                        precise float _14735 = 1.0f - (((asuint(_14721) & 2147483647u) > 2139095040u) ? min(_14722, 1.0f) : max(_14722, min(max(_14721, 9.9999997473787516355514526367188e-05f), 1.0f)));
                                        precise float _14736 = _14735 * _14735;
                                        precise float _14737 = _14736 * _14736;
                                        precise float _14738 = _14737 * _14735;
                                        precise float _14744 = asfloat(_14720) - _13725;
                                        float _14745 = mad(((_14737 == 0.0f) || (_14735 == 0.0f)) ? 0.0f : _14738, 0.980000019073486328125f, 0.0199999995529651641845703125f);
                                        _14752 = asuint(mad(_14745, _14734, _13731));
                                        _14753 = _14718;
                                        _14754 = _14719;
                                        _14755 = asuint(mad(_14745, _14732, _13719));
                                        _14756 = asuint(mad(_14745, _14744, _13725));
                                    }
                                    float _14758 = asfloat(_1681);
                                    float _14759 = asfloat(_3194);
                                    precise float _14760 = (-0.0f) - _14759;
                                    float _14763 = asfloat(_3196);
                                    precise float _14764 = (-0.0f) - _14763;
                                    float _14767 = asfloat(_3195);
                                    precise float _14768 = (-0.0f) - _14767;
                                    float _14770 = asfloat(_3193);
                                    precise float _14771 = 1000.0f - _14770;
                                    _17816 = asuint(mad(_3213, _14771, _14770));
                                    _17818 = asuint(mad(mad(asfloat(_14752), _14758, _14760), _3213, _14759));
                                    _17820 = asuint(mad(mad(asfloat(_14755), _14758, _14768), _3213, _14767));
                                    _17822 = asuint(mad(mad(asfloat(_14756), _14758, _14764), _3213, _14763));
                                    _17824 = _14753;
                                    _17826 = _14754;
                                    _18006 = true;
                                }
                                else
                                {
                                    _17816 = _114;
                                    _17818 = _114;
                                    _17820 = _114;
                                    _17822 = _114;
                                    _17824 = _114;
                                    _17826 = _114;
                                    _18006 = false;
                                }
                                _17817 = _17816;
                                _17819 = _17818;
                                _17821 = _17820;
                                _17823 = _17822;
                                _17825 = _17824;
                                _17827 = _17826;
                                _18000 = _17999;
                                _18007 = _18006;
                            }
                            else
                            {
                                _17817 = _114;
                                _17819 = _114;
                                _17821 = _114;
                                _17823 = _114;
                                _17825 = _114;
                                _17827 = _114;
                                _18000 = _17994;
                                _18007 = false;
                            }
                            _14780 = _17817;
                            _14781 = _17819;
                            _14782 = _17821;
                            _14783 = _17823;
                            _14784 = _17825;
                            _14785 = _17827;
                            _18001 = _18000;
                            _17748 = _18007;
                        }
                        else
                        {
                            _14780 = _3193;
                            _14781 = _3194;
                            _14782 = _3195;
                            _14783 = _3196;
                            _14784 = _918;
                            _14785 = _1087;
                            _18001 = _17986;
                            _17748 = true;
                        }
                        if (_17748)
                        {
                            uint _16877;
                            uint _16878;
                            uint _16879;
                            if ((asuint(asfloat(uint2(_114, heap_ByteAddressBuffer(_932).Load<uint>(((min((_934 + 320u), 2147483584u) >> 2u) + 1u) * 4))).y) & 2u) == 0u)
                            {
                                _16877 = _14781;
                                _16878 = _14782;
                                _16879 = _14783;
                            }
                            else
                            {
                                uint _14811 = asuint(heap_Buffer_float4(min(asuint(asfloat(table_lists.Load<uint>((min((((_83 + 32u) >> 5u) << 2u), 2147483584u) >> 2u) * 4))), 999999u)).Load(_218).x);
                                uint _17802;
                                uint _17804;
                                uint _17806;
                                if (1u == (1u & (_14811 >> 14u)))
                                {
                                    uint _14816 = 16383u & _14811;
                                    uint _14818 = _14816 * 116u;
                                    uint _14820 = _14818 + 12u;
                                    uint _14830 = asuint(asfloat(table_lists.Load<uint>((min((((_160 + 608u) >> 5u) << 2u), 2147483584u) >> 2u) * 4)));
                                    bool _14832 = (_14830 >> 31u) != 0u;
                                    uint _14833 = min((_14832 ? 606783u : _14830), 999999u);
                                    uint _14843 = _14832 ? (_14830 << 4u) : asuint(asfloat(view_shifts.Load<uint>((min((min(_14830, 2097151u) << 2u), 2147483584u) >> 2u) * 4)));
                                    uint _14844 = _14820 + _14843;
                                    uint _14855 = _14818 + _14843;
                                    uint _14863 = asuint(asfloat(heap_ByteAddressBuffer(_14833).Load<uint>((min(((_14855 < _14843) ? _14818 : _14855), 2147483584u) >> 2u) * 4)));
                                    uint _14864 = _14818 + 16u;
                                    uint _14865 = _14864 + _14843;
                                    uint _14875 = min((asuint(asfloat(heap_ByteAddressBuffer(_14833).Load<uint>((min(((_14844 < _14843) ? _14820 : _14844), 2147483584u) >> 2u) * 4))) << 5u) >> 5u, 606782u);
                                    uint _14883 = asuint(asfloat(view_shifts.Load<uint>((min((min(_14875, 2097151u) << 2u), 2147483584u) >> 2u) * 4)));
                                    uint _14887 = min(_14883, 2147483584u) >> 2u;
                                    float2 _14894 = asfloat(uint2(heap_ByteAddressBuffer(NonUniformResourceIndex(min(_14875, 999999u))).Load<uint>((_14887) * 4), heap_ByteAddressBuffer(NonUniformResourceIndex(min(_14875, 999999u))).Load<uint>((_14887 + 1u) * 4)));
                                    uint _14903 = ((asuint(_14894.x) << 4u) & 2097136u) | 12u;
                                    uint _14906 = _14903 + (262140u & (_14811 >> 13u));
                                    uint _14907 = _14906 + _14883;
                                    uint _14915 = asuint(asfloat(heap_ByteAddressBuffer(NonUniformResourceIndex(min(_14875, 999999u))).Load<uint>((min(((_14907 < _14883) ? _14906 : _14907), 2147483584u) >> 2u) * 4)));
                                    uint _14919 = 12u + (32752u & (_14915 >> 17u));
                                    uint _14920 = _14919 + _14883;
                                    uint _14924 = min(((_14920 < _14883) ? _14919 : _14920), 2147483584u) >> 2u;
                                    float2 _14931 = asfloat(uint2(heap_ByteAddressBuffer(NonUniformResourceIndex(min(_14875, 999999u))).Load<uint>((_14924) * 4), heap_ByteAddressBuffer(NonUniformResourceIndex(min(_14875, 999999u))).Load<uint>((_14924 + 1u) * 4)));
                                    uint _14945 = (_14903 + (asuint(_14894.y) << 2u)) + ((((asuint(_14931.x) << 2u) & 65536u) | (65535u & asuint(_14931.y))) << 1u);
                                    uint _14948 = _14945 + (254u & (_14915 << 1u));
                                    uint _14949 = 2147483644u & _14948;
                                    uint _14951 = _14949 + _14883;
                                    uint _14959 = asuint(asfloat(heap_ByteAddressBuffer(NonUniformResourceIndex(min(_14875, 999999u))).Load<uint>((min(((_14951 < _14883) ? _14949 : _14951), 2147483584u) >> 2u) * 4)));
                                    uint _14966 = _14945 + (254u & (_14915 >> 6u));
                                    uint _14968 = (1u == (1u & (_14948 >> 1u))) ? (_14959 >> 16u) : (65535u & _14959);
                                    uint _14969 = 2147483644u & _14966;
                                    uint _14970 = _14969 + _14883;
                                    uint _14978 = asuint(asfloat(heap_ByteAddressBuffer(NonUniformResourceIndex(min(_14875, 999999u))).Load<uint>((min(((_14970 < _14883) ? _14969 : _14970), 2147483584u) >> 2u) * 4)));
                                    uint _14985 = _14945 + (254u & (_14915 >> 13u));
                                    uint _14987 = 2147483644u & _14985;
                                    uint _14988 = (1u == (1u & (_14966 >> 1u))) ? (_14978 >> 16u) : (65535u & _14978);
                                    uint _14989 = _14987 + _14883;
                                    uint _14997 = asuint(asfloat(heap_ByteAddressBuffer(NonUniformResourceIndex(min(_14875, 999999u))).Load<uint>((min(((_14989 < _14883) ? _14987 : _14989), 2147483584u) >> 2u) * 4)));
                                    uint _15002 = asuint(asfloat(heap_ByteAddressBuffer(_14833).Load<uint>((min(((_14865 < _14843) ? _14864 : _14865), 2147483584u) >> 2u) * 4))) << 5u;
                                    uint _15005 = (1u == (1u & (_14985 >> 1u))) ? (_14997 >> 16u) : (65535u & _14997);
                                    bool _15006 = 0u == (65536u & _14863);
                                    uint _16308;
                                    uint _16309;
                                    uint _16310;
                                    uint _16311;
                                    uint _16312;
                                    uint _16313;
                                    uint _16314;
                                    uint _16315;
                                    uint _16316;
                                    if (_15006)
                                    {
                                        uint _15007 = _14818 + 68u;
                                        uint _15009 = _15007 + _14843;
                                        uint _15013 = min(((_15009 < _14843) ? _15007 : _15009), 2147483584u) >> 2u;
                                        float3 _15023 = asfloat(uint3(heap_ByteAddressBuffer(_14833).Load<uint>((_15013) * 4), heap_ByteAddressBuffer(_14833).Load<uint>((_15013 + 1u) * 4), heap_ByteAddressBuffer(_14833).Load<uint>((_15013 + 2u) * 4)));
                                        float _15024 = _15023.x;
                                        uint _15029 = min(_15002 >> 5u, 606782u);
                                        uint _15037 = asuint(asfloat(view_shifts.Load<uint>((min((min(_15029, 2097151u) << 2u), 2147483584u) >> 2u) * 4)));
                                        uint _15038 = 48u + _15037;
                                        uint _15048 = asuint(asfloat(heap_ByteAddressBuffer(NonUniformResourceIndex(min(_15029, 999999u))).Load<uint>((min(((_15038 < _15037) ? 48u : _15038), 2147483584u) >> 2u) * 4)));
                                        uint _15052 = 33554428u & (_15048 >> 7u);
                                        uint _15055 = ((60u & (_15048 >> 3u)) << 8u) >> 8u;
                                        uint _15057 = (_14968 << 8u) >> 8u;
                                        uint _15059 = (_15055 * _15057) + _15052;
                                        uint _15060 = _15059 + _15037;
                                        uint _15068 = asuint(asfloat(heap_ByteAddressBuffer(NonUniformResourceIndex(min(_15029, 999999u))).Load<uint>((min(((_15060 < _15037) ? _15059 : _15060), 2147483584u) >> 2u) * 4)));
                                        uint _15072 = (_14988 << 8u) >> 8u;
                                        uint _15074 = (_15055 * _15072) + _15052;
                                        uint _15075 = _15074 + _15037;
                                        uint _15083 = asuint(asfloat(heap_ByteAddressBuffer(NonUniformResourceIndex(min(_15029, 999999u))).Load<uint>((min(((_15075 < _15037) ? _15074 : _15075), 2147483584u) >> 2u) * 4)));
                                        uint _15087 = (_15005 << 8u) >> 8u;
                                        uint _15089 = (_15055 * _15087) + _15052;
                                        precise float _15090 = float(_15083 & 255u) + float(_15068 & 255u);
                                        uint _15092 = _15089 + _15037;
                                        uint _15100 = asuint(asfloat(heap_ByteAddressBuffer(NonUniformResourceIndex(min(_15029, 999999u))).Load<uint>((min(((_15092 < _15037) ? _15089 : _15092), 2147483584u) >> 2u) * 4)));
                                        float _15102 = float(_15100 & 255u);
                                        uint _15104 = 16384u & _14863;
                                        precise float _15106 = _15090 + _15102;
                                        uint _15107 = asuint(_15106);
                                        bool _15108 = 0u == _15104;
                                        uint _15799;
                                        uint _15800;
                                        uint _15801;
                                        uint _15802;
                                        uint _15803;
                                        uint _15804;
                                        uint _15805;
                                        uint _15806;
                                        uint _15807;
                                        if (_15108)
                                        {
                                            uint _17807;
                                            uint _17808;
                                            uint _17809;
                                            uint _17810;
                                            uint _17811;
                                            uint _17812;
                                            uint _17813;
                                            uint _17814;
                                            uint _17815;
                                            if (1u == (1u & (_14863 >> 15u)))
                                            {
                                                uint _15112 = 4u + _15037;
                                                uint _15120 = asuint(asfloat(heap_ByteAddressBuffer(NonUniformResourceIndex(min(_15029, 999999u))).Load<uint>((min(((_15112 < _15037) ? 4u : _15112), 2147483584u) >> 2u) * 4)));
                                                uint _15121 = 12u + _15037;
                                                uint _15129 = asuint(asfloat(heap_ByteAddressBuffer(NonUniformResourceIndex(min(_15029, 999999u))).Load<uint>((min(((_15121 < _15037) ? 12u : _15121), 2147483584u) >> 2u) * 4)));
                                                uint _15133 = 33554428u & (_15120 >> 7u);
                                                uint _15135 = ((60u & (_15120 >> 3u)) << 8u) >> 8u;
                                                uint _15137 = (_15135 * _15057) + _15133;
                                                uint _15138 = _15137 + _15037;
                                                uint _15151 = (_15135 * _15072) + _15133;
                                                uint _15152 = _15151 + _15037;
                                                uint _15165 = (_15135 * _15087) + _15133;
                                                precise float _15166 = float((asuint(asfloat(heap_ByteAddressBuffer(NonUniformResourceIndex(min(_15029, 999999u))).Load<uint>((min(((_15152 < _15037) ? _15151 : _15152), 2147483584u) >> 2u) * 4))) >> 8u) & 255u) + float((asuint(asfloat(heap_ByteAddressBuffer(NonUniformResourceIndex(min(_15029, 999999u))).Load<uint>((min(((_15138 < _15037) ? _15137 : _15138), 2147483584u) >> 2u) * 4))) >> 8u) & 255u);
                                                uint _15167 = _15165 + _15037;
                                                uint _15176 = _14818 + 56u;
                                                uint _15177 = _15176 + _14843;
                                                float _15189 = mad(0.0052287583239376544952392578125f, _15106, -0.5f);
                                                precise float _15193 = _15166 + float((asuint(asfloat(heap_ByteAddressBuffer(NonUniformResourceIndex(min(_15029, 999999u))).Load<uint>((min(((_15167 < _15037) ? _15165 : _15167), 2147483584u) >> 2u) * 4))) >> 8u) & 255u);
                                                precise float _15198 = 0.082352943718433380126953125f * _15193;
                                                uint _15202 = uint(((asuint(_15189) & 2147483647u) == 0u) ? 0.0f : max(0.0f, _15189));
                                                uint _15206 = 1u + _15202;
                                                bool _15208 = 2u == (15u & _15129);
                                                uint _15213 = (3u < _15206) ? 3u : _15206;
                                                uint _15214 = 33554428u & (_15129 >> 7u);
                                                precise float _15215 = _15189 - float(_15202);
                                                bool _15216 = 1u == _15213;
                                                uint _15218 = 1936u + (asuint(asfloat(heap_ByteAddressBuffer(_14833).Load<uint>((min(((_15177 < _14843) ? _15176 : _15177), 2147483584u) >> 2u) * 4))) + ((uint((_15193 == 0.0f) ? 0.0f : _15198) << 4u) | 12u));
                                                uint _15229 = asuint(asfloat(table_lists.Load<uint>((min((((_160 + 416u) >> 5u) << 2u), 2147483584u) >> 2u) * 4)));
                                                bool _15231 = (_15229 >> 31u) != 0u;
                                                uint _15242 = _15231 ? (_15229 << 4u) : asuint(asfloat(view_shifts.Load<uint>((min((min(_15229, 2097151u) << 2u), 2147483584u) >> 2u) * 4)));
                                                uint _15243 = _15218 + _15242;
                                                uint _15253 = asuint(asfloat(heap_ByteAddressBuffer(min(_15231 ? 606783u : _15229, 999999u)).Load<uint>((min(((_15243 < _15242) ? _15218 : _15243), 2147483584u) >> 2u) * 4)));
                                                uint _15262 = asuint(asfloat(table_lists.Load<uint>((min((((_160 + 192u) >> 5u) << 2u), 2147483584u) >> 2u) * 4)));
                                                bool _15264 = (_15262 >> 31u) != 0u;
                                                uint _15265 = min((_15264 ? 606783u : _15262), 999999u);
                                                uint _15275 = _15264 ? (_15262 << 4u) : asuint(asfloat(view_shifts.Load<uint>((min((min(_15262, 2097151u) << 2u), 2147483584u) >> 2u) * 4)));
                                                uint _15276 = _15253 + _15275;
                                                uint _15282 = min(((_15276 < _15275) ? _15253 : _15276), 2147483584u) >> 2u;
                                                float4 _15295 = asfloat(uint4(heap_ByteAddressBuffer(_15265).Load<uint>((_15282) * 4), heap_ByteAddressBuffer(_15265).Load<uint>((_15282 + 1u) * 4), heap_ByteAddressBuffer(_15265).Load<uint>((_15282 + 2u) * 4), heap_ByteAddressBuffer(_15265).Load<uint>((_15282 + 3u) * 4)));
                                                uint _15297 = asuint(_15295.x);
                                                uint _15299 = asuint(_15295.y);
                                                uint _15301 = asuint(_15295.z);
                                                uint _15303 = asuint(_15295.w);
                                                uint _15304 = 16u + _15253;
                                                uint _15305 = _15304 + _15275;
                                                uint _15309 = min(((_15305 < _15275) ? _15304 : _15305), 2147483584u) >> 2u;
                                                float4 _15322 = asfloat(uint4(heap_ByteAddressBuffer(_15265).Load<uint>((_15309) * 4), heap_ByteAddressBuffer(_15265).Load<uint>((_15309 + 1u) * 4), heap_ByteAddressBuffer(_15265).Load<uint>((_15309 + 2u) * 4), heap_ByteAddressBuffer(_15265).Load<uint>((_15309 + 3u) * 4)));
                                                uint _15324 = asuint(_15322.x);
                                                uint _15326 = asuint(_15322.y);
                                                uint _15328 = asuint(_15322.z);
                                                uint _15330 = asuint(_15322.w);
                                                uint _15331 = 32u + _15253;
                                                uint _15332 = _15331 + _15275;
                                                uint _15336 = min(((_15332 < _15275) ? _15331 : _15332), 2147483584u) >> 2u;
                                                float4 _15349 = asfloat(uint4(heap_ByteAddressBuffer(_15265).Load<uint>((_15336) * 4), heap_ByteAddressBuffer(_15265).Load<uint>((_15336 + 1u) * 4), heap_ByteAddressBuffer(_15265).Load<uint>((_15336 + 2u) * 4), heap_ByteAddressBuffer(_15265).Load<uint>((_15336 + 3u) * 4)));
                                                float _15350 = _15349.x;
                                                float _15351 = _15349.y;
                                                float _15352 = _15349.z;
                                                float _15353 = _15349.w;
                                                uint _15354 = 48u + _15253;
                                                uint _15355 = _15354 + _15275;
                                                float _15362 = asfloat(heap_ByteAddressBuffer(_15265).Load<uint>((min(((_15355 < _15275) ? _15354 : _15355), 2147483584u) >> 2u) * 4));
                                                uint _15363 = 80u + _15253;
                                                uint _15364 = _15363 + _15275;
                                                uint _15368 = min(((_15364 < _15275) ? _15363 : _15364), 2147483584u) >> 2u;
                                                float4 _15381 = asfloat(uint4(heap_ByteAddressBuffer(_15265).Load<uint>((_15368) * 4), heap_ByteAddressBuffer(_15265).Load<uint>((_15368 + 1u) * 4), heap_ByteAddressBuffer(_15265).Load<uint>((_15368 + 2u) * 4), heap_ByteAddressBuffer(_15265).Load<uint>((_15368 + 3u) * 4)));
                                                float _15382 = _15381.x;
                                                float _15383 = _15381.y;
                                                float _15384 = _15381.z;
                                                float _15385 = _15381.w;
                                                bool _15386 = 1u == _15202;
                                                bool _15387 = 2u == _15202;
                                                bool _15388 = 2u == _15213;
                                                bool _15389 = 3u == _15202;
                                                bool _15394 = 3u == _15213;
                                                uint _15399 = _15389 ? _15303 : (_15387 ? _15301 : (_15386 ? _15299 : _15297));
                                                uint _15400 = _15394 ? _15303 : (_15388 ? _15301 : (_15216 ? _15299 : _15297));
                                                uint _15401 = _15389 ? _15330 : (_15387 ? _15328 : (_15386 ? _15326 : _15324));
                                                uint _15402 = _15394 ? _15330 : (_15388 ? _15328 : (_15216 ? _15326 : _15324));
                                                float _15404 = float(_15399 & 255u);
                                                float _15407 = float((_15399 >> 8u) & 255u);
                                                float _15410 = float((_15399 >> 16u) & 255u);
                                                float _15418 = float((_15400 >> 16u) & 255u);
                                                float _15421 = float(_15401 & 255u);
                                                float _15426 = float((_15401 >> 8u) & 255u);
                                                float _15435 = float((_15401 >> 16u) & 255u);
                                                precise float _15436 = float((_15400 >> 8u) & 255u) - _15407;
                                                precise float _15438 = float(_15400 & 255u) - _15404;
                                                precise float _15440 = _15418 - _15410;
                                                precise float _15441 = float(_15402 & 255u) - _15421;
                                                precise float _15442 = float((_15402 >> 8u) & 255u) - _15426;
                                                precise float _15443 = float((_15402 >> 16u) & 255u) - _15435;
                                                float _15445 = mad(_15438, _15215, _15404);
                                                float _15446 = mad(_15436, _15215, _15407);
                                                float _15447 = mad(_15440, _15215, _15410);
                                                float _15448 = mad(_15441, _15215, _15421);
                                                float _15449 = mad(_15442, _15215, _15426);
                                                float _15451 = mad(_15443, _15215, _15435);
                                                uint _15453 = ((60u & (_15129 >> 3u)) << 8u) >> 8u;
                                                uint _15455 = (_15453 * _15057) + _15214;
                                                uint _15472;
                                                uint _15473;
                                                if (_15208)
                                                {
                                                    uint _15456 = _15455 + _15037;
                                                    uint _15460 = min(((_15456 < _15037) ? _15455 : _15456), 2147483584u) >> 2u;
                                                    float2 _15467 = asfloat(uint2(heap_ByteAddressBuffer(NonUniformResourceIndex(min(_15029, 999999u))).Load<uint>((_15460) * 4), heap_ByteAddressBuffer(NonUniformResourceIndex(min(_15029, 999999u))).Load<uint>((_15460 + 1u) * 4)));
                                                    _15472 = asuint(_15467.x);
                                                    _15473 = asuint(_15467.y);
                                                }
                                                else
                                                {
                                                    _15472 = asuint(_15438);
                                                    _15473 = asuint(_15436);
                                                }
                                                uint _15518;
                                                uint _15519;
                                                uint _15520;
                                                if (_15208)
                                                {
                                                    _15518 = _15472;
                                                    _15519 = _15473;
                                                    _15520 = _15330;
                                                }
                                                else
                                                {
                                                    uint _15474 = 124u + _15037;
                                                    float _15482 = asfloat(heap_ByteAddressBuffer(NonUniformResourceIndex(min(_15029, 999999u))).Load<uint>((min(((_15474 < _15037) ? 124u : _15474), 2147483584u) >> 2u) * 4));
                                                    uint _15483 = _15455 + _15037;
                                                    uint _15491 = asuint(asfloat(heap_ByteAddressBuffer(NonUniformResourceIndex(min(_15029, 999999u))).Load<uint>((min(((_15483 < _15037) ? _15455 : _15483), 2147483584u) >> 2u) * 4)));
                                                    precise float _15496 = float(int(uint(int((_15491 & 65535u) << 16u) >> int(16u)))) / 32767.0f;
                                                    float _15498 = max(_15496, -1.0f);
                                                    precise float _15505 = float(int(uint(int(((_15491 >> 16u) & 65535u) << 16u) >> int(16u)))) / 32767.0f;
                                                    float _15506 = max(_15505, -1.0f);
                                                    precise float _15507 = _15498 * _15482;
                                                    bool _15509 = _15482 == 0.0f;
                                                    precise float _15513 = _15506 * _15482;
                                                    _15518 = asuint(((_15498 == 0.0f) || _15509) ? 0.0f : _15507);
                                                    _15519 = asuint(((_15506 == 0.0f) || _15509) ? 0.0f : _15513);
                                                    _15520 = asuint(_15498);
                                                }
                                                uint _15522 = (_15453 * _15072) + _15214;
                                                uint _15539;
                                                uint _15540;
                                                if (_15208)
                                                {
                                                    uint _15523 = _15522 + _15037;
                                                    uint _15527 = min(((_15523 < _15037) ? _15522 : _15523), 2147483584u) >> 2u;
                                                    float2 _15534 = asfloat(uint2(heap_ByteAddressBuffer(NonUniformResourceIndex(min(_15029, 999999u))).Load<uint>((_15527) * 4), heap_ByteAddressBuffer(NonUniformResourceIndex(min(_15029, 999999u))).Load<uint>((_15527 + 1u) * 4)));
                                                    _15539 = asuint(_15534.x);
                                                    _15540 = asuint(_15534.y);
                                                }
                                                else
                                                {
                                                    _15539 = asuint(_15418);
                                                    _15540 = asuint(_15443);
                                                }
                                                uint _15583;
                                                uint _15584;
                                                uint _15585;
                                                if (_15208)
                                                {
                                                    _15583 = _15539;
                                                    _15584 = _15540;
                                                    _15585 = _15520;
                                                }
                                                else
                                                {
                                                    uint _15541 = 124u + _15037;
                                                    float _15548 = asfloat(heap_ByteAddressBuffer(NonUniformResourceIndex(min(_15029, 999999u))).Load<uint>((min(((_15541 < _15037) ? 124u : _15541), 2147483584u) >> 2u) * 4));
                                                    uint _15550 = _15522 + _15037;
                                                    uint _15558 = asuint(asfloat(heap_ByteAddressBuffer(NonUniformResourceIndex(min(_15029, 999999u))).Load<uint>((min(((_15550 < _15037) ? _15522 : _15550), 2147483584u) >> 2u) * 4)));
                                                    precise float _15563 = float(int(uint(int((_15558 & 65535u) << 16u) >> int(16u)))) / 32767.0f;
                                                    float _15564 = max(_15563, -1.0f);
                                                    precise float _15570 = float(int(uint(int(((_15558 >> 16u) & 65535u) << 16u) >> int(16u)))) / 32767.0f;
                                                    float _15571 = max(_15570, -1.0f);
                                                    precise float _15572 = _15564 * _15548;
                                                    bool _15574 = _15548 == 0.0f;
                                                    precise float _15578 = _15571 * _15548;
                                                    _15583 = asuint(((_15564 == 0.0f) || _15574) ? 0.0f : _15572);
                                                    _15584 = asuint(((_15571 == 0.0f) || _15574) ? 0.0f : _15578);
                                                    _15585 = asuint(_15548);
                                                }
                                                precise float _15588 = asfloat(_15583) + asfloat(_15518);
                                                precise float _15591 = asfloat(_15584) + asfloat(_15519);
                                                uint _15593 = (_15453 * _15087) + _15214;
                                                uint _15610;
                                                uint _15611;
                                                if (_15208)
                                                {
                                                    uint _15594 = _15593 + _15037;
                                                    uint _15598 = min(((_15594 < _15037) ? _15593 : _15594), 2147483584u) >> 2u;
                                                    float2 _15605 = asfloat(uint2(heap_ByteAddressBuffer(NonUniformResourceIndex(min(_15029, 999999u))).Load<uint>((_15598) * 4), heap_ByteAddressBuffer(NonUniformResourceIndex(min(_15029, 999999u))).Load<uint>((_15598 + 1u) * 4)));
                                                    _15610 = asuint(_15605.x);
                                                    _15611 = asuint(_15605.y);
                                                }
                                                else
                                                {
                                                    _15610 = _15522;
                                                    _15611 = _15585;
                                                }
                                                uint _15653;
                                                uint _15654;
                                                if (_15208)
                                                {
                                                    _15653 = _15610;
                                                    _15654 = _15611;
                                                }
                                                else
                                                {
                                                    uint _15612 = 124u + _15037;
                                                    float _15619 = asfloat(heap_ByteAddressBuffer(NonUniformResourceIndex(min(_15029, 999999u))).Load<uint>((min(((_15612 < _15037) ? 124u : _15612), 2147483584u) >> 2u) * 4));
                                                    uint _15620 = _15593 + _15037;
                                                    uint _15628 = asuint(asfloat(heap_ByteAddressBuffer(NonUniformResourceIndex(min(_15029, 999999u))).Load<uint>((min(((_15620 < _15037) ? _15593 : _15620), 2147483584u) >> 2u) * 4)));
                                                    precise float _15633 = float(int(uint(int((_15628 & 65535u) << 16u) >> int(16u)))) / 32767.0f;
                                                    float _15634 = max(_15633, -1.0f);
                                                    precise float _15640 = float(int(uint(int(((_15628 >> 16u) & 65535u) << 16u) >> int(16u)))) / 32767.0f;
                                                    float _15641 = max(_15640, -1.0f);
                                                    precise float _15642 = _15634 * _15619;
                                                    bool _15644 = _15619 == 0.0f;
                                                    precise float _15648 = _15641 * _15619;
                                                    _15653 = asuint(((_15634 == 0.0f) || _15644) ? 0.0f : _15642);
                                                    _15654 = asuint(((_15641 == 0.0f) || _15644) ? 0.0f : _15648);
                                                }
                                                uint _15655 = _14818 + 52u;
                                                uint _15656 = _15655 + _14843;
                                                precise float _15666 = _15588 + asfloat(_15653);
                                                precise float _15668 = _15591 + asfloat(_15654);
                                                precise float _15669 = 0.3333333432674407958984375f * _15666;
                                                precise float _15673 = 0.3333333432674407958984375f * _15668;
                                                float4 _15682 = heap_Texture2D_float4(NonUniformResourceIndex(min(min((asuint(asfloat(heap_ByteAddressBuffer(_14833).Load<uint>((min(((_15656 < _14843) ? _15655 : _15656), 2147483584u) >> 2u) * 4))) << 5u) >> 5u, 606782u), 999999u))).SampleLevel(_52, float2((_15666 == 0.0f) ? 0.0f : _15669, (_15668 == 0.0f) ? 0.0f : _15673), 0.0f);
                                                float _15684 = _15682.x;
                                                float _15685 = _15682.y;
                                                float _15686 = _15682.z;
                                                precise float _15687 = (-1.0f) + _15684;
                                                precise float _15688 = 0.0039215688593685626983642578125f * _15382;
                                                float _15690 = (_15382 == 0.0f) ? 0.0f : _15688;
                                                precise float _15691 = (-1.0f) + _15685;
                                                precise float _15692 = (-1.0f) + _15686;
                                                precise float _15693 = 0.0039215688593685626983642578125f * _15384;
                                                float _15695 = (_15384 == 0.0f) ? 0.0f : _15693;
                                                float _15696 = mad(_15687, _15385, 1.0f);
                                                precise float _15697 = _15690 * _15445;
                                                float _15701 = ((_15690 == 0.0f) || (_15445 == 0.0f)) ? 0.0f : _15697;
                                                precise float _15702 = 0.0039215688593685626983642578125f * _15351;
                                                float _15704 = (_15351 == 0.0f) ? 0.0f : _15702;
                                                precise float _15705 = 0.0039215688593685626983642578125f * _15383;
                                                float _15707 = (_15383 == 0.0f) ? 0.0f : _15705;
                                                float _15708 = mad(_15691, _15385, 1.0f);
                                                float _15709 = mad(_15692, _15385, 1.0f);
                                                precise float _15710 = _15701 * _15696;
                                                precise float _15716 = 0.0039215688593685626983642578125f * _15350;
                                                float _15718 = (_15350 == 0.0f) ? 0.0f : _15716;
                                                precise float _15719 = 0.0039215688593685626983642578125f * _15352;
                                                float _15721 = (_15352 == 0.0f) ? 0.0f : _15719;
                                                precise float _15722 = _15707 * _15446;
                                                float _15726 = ((_15707 == 0.0f) || (_15446 == 0.0f)) ? 0.0f : _15722;
                                                precise float _15727 = _15695 * _15447;
                                                float _15731 = ((_15695 == 0.0f) || (_15447 == 0.0f)) ? 0.0f : _15727;
                                                precise float _15732 = (-0.0f) - _15684;
                                                float _15733 = mad(_15732, _15353, 1.0f);
                                                precise float _15734 = _15718 * _15448;
                                                float _15738 = ((_15718 == 0.0f) || (_15448 == 0.0f)) ? 0.0f : _15734;
                                                precise float _15739 = (-0.0f) - _15685;
                                                float _15740 = mad(_15739, _15353, 1.0f);
                                                precise float _15741 = (-0.0f) - _15686;
                                                float _15742 = mad(_15741, _15353, 1.0f);
                                                precise float _15743 = _15704 * _15449;
                                                float _15747 = ((_15704 == 0.0f) || (_15449 == 0.0f)) ? 0.0f : _15743;
                                                precise float _15748 = _15721 * _15451;
                                                float _15752 = ((_15721 == 0.0f) || (_15451 == 0.0f)) ? 0.0f : _15748;
                                                precise float _15754 = _15731 * _15709;
                                                precise float _15760 = _15738 * _15733;
                                                precise float _15766 = _15726 * _15708;
                                                precise float _15772 = _15747 * _15740;
                                                precise float _15778 = _15752 * _15742;
                                                precise float _15784 = _15362 * _15024;
                                                _17807 = asuint(((_15362 == 0.0f) || (_15024 == 0.0f)) ? 0.0f : _15784);
                                                _17808 = asuint(((_15752 == 0.0f) || (_15742 == 0.0f)) ? 0.0f : _15778);
                                                _17809 = asuint(((_15731 == 0.0f) || (_15709 == 0.0f)) ? 0.0f : _15754);
                                                _17810 = asuint(((_15747 == 0.0f) || (_15740 == 0.0f)) ? 0.0f : _15772);
                                                _17811 = asuint(((_15701 == 0.0f) || (_15696 == 0.0f)) ? 0.0f : _15710);
                                                _17812 = asuint(((_15726 == 0.0f) || (_15708 == 0.0f)) ? 0.0f : _15766);
                                                _17813 = asuint(((_15738 == 0.0f) || (_15733 == 0.0f)) ? 0.0f : _15760);
                                                _17814 = asuint(_15752);
                                                _17815 = asuint(_15449);
                                            }
                                            else
                                            {
                                                _17807 = 0u;
                                                _17808 = 1065353216u;
                                                _17809 = 1065353216u;
                                                _17810 = 1065353216u;
                                                _17811 = 1065353216u;
                                                _17812 = 1065353216u;
                                                _17813 = 1065353216u;
                                                _17814 = _15107;
                                                _17815 = _15100;
                                            }
                                            _15799 = _17807;
                                            _15800 = _17808;
                                            _15801 = _17809;
                                            _15802 = _17810;
                                            _15803 = _17811;
                                            _15804 = _17812;
                                            _15805 = _17813;
                                            _15806 = _17814;
                                            _15807 = _17815;
                                        }
                                        else
                                        {
                                            _15799 = asuint(_15023.y);
                                            _15800 = asuint(_15023.z);
                                            _15801 = asuint(_15102);
                                            _15802 = _15104;
                                            _15803 = _15068;
                                            _15804 = asuint(_15090);
                                            _15805 = _15083;
                                            _15806 = _15107;
                                            _15807 = _15100;
                                        }
                                        uint _16241;
                                        uint _16242;
                                        uint _16243;
                                        uint _16244;
                                        uint _16245;
                                        uint _16246;
                                        uint _16247;
                                        uint _16248;
                                        uint _16249;
                                        if (_15108)
                                        {
                                            _16241 = _14968;
                                            _16242 = _15799;
                                            _16243 = _15800;
                                            _16244 = _15801;
                                            _16245 = _15802;
                                            _16246 = _15803;
                                            _16247 = _15804;
                                            _16248 = _15805;
                                            _16249 = _15806;
                                        }
                                        else
                                        {
                                            uint _15808 = _14818 + 60u;
                                            uint _15809 = _15808 + _14843;
                                            uint _15818 = _14818 + 64u;
                                            uint _15819 = _15818 + _14843;
                                            uint _15827 = asuint(asfloat(heap_ByteAddressBuffer(_14833).Load<uint>((min(((_15819 < _14843) ? _15818 : _15819), 2147483584u) >> 2u) * 4)));
                                            uint _15828 = _14818 + 92u;
                                            uint _15830 = _15828 + _14843;
                                            uint _15838 = asuint(asfloat(heap_ByteAddressBuffer(_14833).Load<uint>((min(((_15830 < _14843) ? _15828 : _15830), 2147483584u) >> 2u) * 4)));
                                            uint _15839 = _14818 + 96u;
                                            uint _15841 = _15839 + _14843;
                                            uint _15850 = asuint(asfloat(heap_ByteAddressBuffer(_14833).Load<uint>((min(((_15809 < _14843) ? _15808 : _15809), 2147483584u) >> 2u) * 4))) * 48u;
                                            uint _15851 = _15850 + 36u;
                                            uint _15860 = asuint(asfloat(table_lists.Load<uint>((min((((_160 + 1568u) >> 5u) << 2u), 2147483584u) >> 2u) * 4)));
                                            bool _15862 = (_15860 >> 31u) != 0u;
                                            uint _15863 = min((_15862 ? 606783u : _15860), 999999u);
                                            uint _15873 = _15862 ? (_15860 << 4u) : asuint(asfloat(view_shifts.Load<uint>((min((min(_15860, 2097151u) << 2u), 2147483584u) >> 2u) * 4)));
                                            uint _15874 = _15851 + _15873;
                                            uint _15885 = _15850 + 44u;
                                            uint _15886 = _15885 + _15873;
                                            uint _15896 = (asuint(asfloat(heap_ByteAddressBuffer(_15863).Load<uint>((min(((_15874 < _15873) ? _15851 : _15874), 2147483584u) >> 2u) * 4))) >> 16u) * 1580u;
                                            uint _15898 = _15896 + 924u;
                                            uint _15909 = asuint(asfloat(table_lists.Load<uint>((min((((_160 + 1376u) >> 5u) << 2u), 2147483584u) >> 2u) * 4)));
                                            bool _15911 = (_15909 >> 31u) != 0u;
                                            uint _15912 = min((_15911 ? 606783u : _15909), 999999u);
                                            uint _15922 = _15911 ? (_15909 << 4u) : asuint(asfloat(view_shifts.Load<uint>((min((min(_15909, 2097151u) << 2u), 2147483584u) >> 2u) * 4)));
                                            uint _15923 = _15898 + _15922;
                                            uint _15934 = 52u + _15037;
                                            uint _15942 = asuint(asfloat(heap_ByteAddressBuffer(NonUniformResourceIndex(min(_15029, 999999u))).Load<uint>((min(((_15934 < _15037) ? 52u : _15934), 2147483584u) >> 2u) * 4)));
                                            uint _15946 = 33554428u & (_15942 >> 7u);
                                            uint _15948 = ((60u & (_15942 >> 3u)) << 8u) >> 8u;
                                            uint _15950 = (_15948 * _15057) + _15946;
                                            uint _15951 = _15950 + _15037;
                                            uint _15964 = (_15948 * _15072) + _15946;
                                            uint _15965 = _15964 + _15037;
                                            uint _15978 = (_15948 * _15087) + _15946;
                                            precise float _15979 = float((asuint(asfloat(heap_ByteAddressBuffer(NonUniformResourceIndex(min(_15029, 999999u))).Load<uint>((min(((_15965 < _15037) ? _15964 : _15965), 2147483584u) >> 2u) * 4))) >> 24u) & 255u) + float((asuint(asfloat(heap_ByteAddressBuffer(NonUniformResourceIndex(min(_15029, 999999u))).Load<uint>((min(((_15951 < _15037) ? _15950 : _15951), 2147483584u) >> 2u) * 4))) >> 24u) & 255u);
                                            uint _15980 = _15978 + _15037;
                                            uint _15990 = (asuint(asfloat(heap_ByteAddressBuffer(_15863).Load<uint>((min(((_15886 < _15873) ? _15885 : _15886), 2147483584u) >> 2u) * 4))) >> 16u) * 8u;
                                            uint _15999 = asuint(asfloat(table_lists.Load<uint>((min((((_160 + 128u) >> 5u) << 2u), 2147483584u) >> 2u) * 4)));
                                            bool _16001 = (_15999 >> 31u) != 0u;
                                            uint _16012 = _16001 ? (_15999 << 4u) : asuint(asfloat(view_shifts.Load<uint>((min((min(_15999, 2097151u) << 2u), 2147483584u) >> 2u) * 4)));
                                            uint _16013 = _15990 + _16012;
                                            float _16022 = asfloat(heap_ByteAddressBuffer(min(_16001 ? 606783u : _15999, 999999u)).Load<uint>((min(((_16013 < _16012) ? _15990 : _16013), 2147483584u) >> 2u) * 4));
                                            precise float _16026 = _15979 + float((asuint(asfloat(heap_ByteAddressBuffer(NonUniformResourceIndex(min(_15029, 999999u))).Load<uint>((min(((_15980 < _15037) ? _15978 : _15980), 2147483584u) >> 2u) * 4))) >> 24u) & 255u);
                                            precise float _16027 = 0.3333333432674407958984375f * _16026;
                                            uint _16083;
                                            uint _16084;
                                            uint _16085;
                                            uint _16086;
                                            uint _16087;
                                            uint _16088;
                                            if (0.0f <= _16022)
                                            {
                                                uint _16032 = _14818 + 108u;
                                                uint _16034 = _16032 + _14843;
                                                float _16053 = mad(0.001307189580984413623809814453125f, asfloat(_15806), _16022);
                                                precise float _16055 = float((_15805 >> 8u) & 255u) + float((_15803 >> 8u) & 255u);
                                                precise float _16056 = _16055 + float((_15807 >> 8u) & 255u);
                                                uint _16060 = min(min((asuint(asfloat(heap_ByteAddressBuffer(_14833).Load<uint>((min(((_16034 < _14843) ? _16032 : _16034), 2147483584u) >> 2u) * 4))) << 5u) >> 5u, 606782u), 999999u);
                                                float4 _16065 = heap_Texture2D_float4(NonUniformResourceIndex(_16060)).SampleLevel(_54, float2(_16053, mad(_16056, 0.00032679739524610340595245361328125f, 0.125f)), 0.0f);
                                                float4 _16075 = heap_Texture2D_float4(NonUniformResourceIndex(_16060)).SampleLevel(_54, float2(_16053, mad(_16056, 0.00032679739524610340595245361328125f, 0.625f)), 0.0f);
                                                _16083 = asuint(_16065.x);
                                                _16084 = asuint(_16065.y);
                                                _16085 = asuint(_16065.z);
                                                _16086 = asuint(_16075.x);
                                                _16087 = asuint(_16075.y);
                                                _16088 = asuint(_16075.z);
                                            }
                                            else
                                            {
                                                _16083 = 1065353216u;
                                                _16084 = 1065353216u;
                                                _16085 = 1065353216u;
                                                _16086 = 1065353216u;
                                                _16087 = 1065353216u;
                                                _16088 = 1065353216u;
                                            }
                                            uint _16092 = ((uint((_16026 == 0.0f) ? 0.0f : _16027) + asuint(asfloat(heap_ByteAddressBuffer(_15912).Load<uint>((min(((_15923 < _15922) ? _15898 : _15923), 2147483584u) >> 2u) * 4)))) * 100u) + 96u;
                                            uint _16102 = asuint(asfloat(table_lists.Load<uint>((min((((_160 + 1504u) >> 5u) << 2u), 2147483584u) >> 2u) * 4)));
                                            bool _16104 = (_16102 >> 31u) != 0u;
                                            uint _16115 = _16104 ? (_16102 << 4u) : asuint(asfloat(view_shifts.Load<uint>((min((min(_16102, 2097151u) << 2u), 2147483584u) >> 2u) * 4)));
                                            uint _16116 = _16092 + _16115;
                                            uint _16126 = asuint(asfloat(heap_ByteAddressBuffer(min(_16104 ? 606783u : _16102, 999999u)).Load<uint>((min(((_16116 < _16115) ? _16092 : _16116), 2147483584u) >> 2u) * 4)));
                                            uint _16128 = 1u & (_15827 >> 16u);
                                            uint _16190;
                                            uint _16191;
                                            uint _16192;
                                            uint _16193;
                                            uint _16194;
                                            uint _16195;
                                            uint _16196;
                                            uint _16197;
                                            if ((0u == _16126) || (1u == _16128))
                                            {
                                                _16190 = _16083;
                                                _16191 = _16084;
                                                _16192 = _16085;
                                                _16193 = _16128;
                                                _16194 = _15806;
                                                _16195 = _16086;
                                                _16196 = _16087;
                                                _16197 = _16088;
                                            }
                                            else
                                            {
                                                uint _16132 = _15896 + 32u;
                                                uint _16133 = _16132 + _15922;
                                                float _16140 = asfloat(heap_ByteAddressBuffer(_15912).Load<uint>((min(((_16133 < _15922) ? _16132 : _16133), 2147483584u) >> 2u) * 4));
                                                float _16143 = float(_16126 & 255u);
                                                float _16146 = float((_16126 >> 8u) & 255u);
                                                float _16149 = float((_16126 >> 16u) & 255u);
                                                float _16152 = float((_16126 >> 24u) & 255u);
                                                precise float _16153 = 0.0039215688593685626983642578125f * _16143;
                                                precise float _16159 = 0.0039215688593685626983642578125f * _16146;
                                                precise float _16164 = 0.0039215688593685626983642578125f * _16149;
                                                precise float _16169 = 0.0039215688593685626983642578125f * _16152;
                                                float _16171 = (_16152 == 0.0f) ? 0.0f : _16169;
                                                uint _16181 = asuint(mad(_16140, mad(-0.0039215688593685626983642578125f, _16146, asfloat(_16087)), (_16146 == 0.0f) ? 0.0f : _16159));
                                                _16190 = asuint(mad(_16140, mad(-0.0039215688593685626983642578125f, _16152, asfloat(_16083)), _16171));
                                                _16191 = asuint(mad(_16140, mad(-0.0039215688593685626983642578125f, _16152, asfloat(_16084)), _16171));
                                                _16192 = asuint(mad(_16140, mad(-0.0039215688593685626983642578125f, _16152, asfloat(_16085)), _16171));
                                                _16193 = asuint(_16140);
                                                _16194 = _16181;
                                                _16195 = asuint(mad(_16140, mad(-0.0039215688593685626983642578125f, _16143, asfloat(_16086)), (_16143 == 0.0f) ? 0.0f : _16153));
                                                _16196 = _16181;
                                                _16197 = asuint(mad(_16140, mad(-0.0039215688593685626983642578125f, _16149, asfloat(_16088)), (_16149 == 0.0f) ? 0.0f : _16164));
                                            }
                                            float _16203 = asfloat(_16196);
                                            float _16204 = asfloat(_15799);
                                            precise float _16205 = _16203 * _16204;
                                            float _16222 = asfloat(_16195);
                                            precise float _16223 = _16222 * _15024;
                                            float _16229 = asfloat(_16197);
                                            float _16230 = asfloat(_15800);
                                            precise float _16231 = _16229 * _16230;
                                            _16241 = _16193;
                                            _16242 = asuint(spvUnpackHalf2x16(_15827 & 65535u).x);
                                            _16243 = asuint(((_16229 == 0.0f) || (_16230 == 0.0f)) ? 0.0f : _16231);
                                            _16244 = asuint(mad(spvUnpackHalf2x16(asuint(asfloat(heap_ByteAddressBuffer(_14833).Load<uint>((min(((_15841 < _14843) ? _15839 : _15841), 2147483584u) >> 2u) * 4)))).x, asfloat(_16192), 0.0f));
                                            _16245 = asuint(((_16203 == 0.0f) || (_16204 == 0.0f)) ? 0.0f : _16205);
                                            _16246 = asuint(mad(spvUnpackHalf2x16(_15838).x, asfloat(_16190), 0.0f));
                                            _16247 = asuint(mad(spvUnpackHalf2x16(_15838 >> 16u).x, asfloat(_16191), 0.0f));
                                            _16248 = asuint(((_16222 == 0.0f) || (_15024 == 0.0f)) ? 0.0f : _16223);
                                            _16249 = _16194;
                                        }
                                        precise float _16252 = asfloat(_16248) + asfloat(_16246);
                                        precise float _16255 = asfloat(_16245) + asfloat(_16247);
                                        precise float _16258 = asfloat(_16243) + asfloat(_16244);
                                        float _16259 = asfloat(_16242);
                                        precise float _16260 = (-1.44269502162933349609375f) * _16259;
                                        bool _16261 = _16259 == 0.0f;
                                        float _16262 = _16261 ? 0.0f : _16260;
                                        precise float _16263 = (-1.44269502162933349609375f) * _16252;
                                        float _16265 = (_16252 == 0.0f) ? 0.0f : _16263;
                                        precise float _16266 = (-1.44269502162933349609375f) * _16255;
                                        float _16268 = (_16255 == 0.0f) ? 0.0f : _16266;
                                        precise float _16269 = _16262 * _16258;
                                        precise float _16274 = _16265 * _16259;
                                        precise float _16278 = _16268 * _16259;
                                        float _16282 = exp2(((_16262 == 0.0f) || (_16258 == 0.0f)) ? 0.0f : _16269);
                                        float _16283 = exp2(((_16265 == 0.0f) || _16261) ? 0.0f : _16274);
                                        float _16285 = exp2(((_16268 == 0.0f) || _16261) ? 0.0f : _16278);
                                        float _16287 = asfloat(_14781);
                                        precise float _16288 = _16282 * _16287;
                                        float _16294 = asfloat(_14783);
                                        precise float _16295 = _16283 * _16294;
                                        float _16301 = asfloat(_14782);
                                        precise float _16302 = _16285 * _16301;
                                        _16308 = asuint(((_16282 == 0.0f) || (_16287 == 0.0f)) ? 0.0f : _16288);
                                        _16309 = asuint(((_16285 == 0.0f) || (_16301 == 0.0f)) ? 0.0f : _16302);
                                        _16310 = asuint(((_16283 == 0.0f) || (_16294 == 0.0f)) ? 0.0f : _16295);
                                        _16311 = asuint(_16283);
                                        _16312 = asuint(_16285);
                                        _16313 = _16241;
                                        _16314 = _16246;
                                        _16315 = _16249;
                                        _16316 = _15807;
                                    }
                                    else
                                    {
                                        _16308 = _14781;
                                        _16309 = _14782;
                                        _16310 = _14783;
                                        _16311 = _14816;
                                        _16312 = _15002;
                                        _16313 = _14968;
                                        _16314 = _3212;
                                        _16315 = _14784;
                                        _16316 = _14785;
                                    }
                                    uint _17801;
                                    uint _17803;
                                    uint _17805;
                                    if (_15006)
                                    {
                                        _17801 = _16308;
                                        _17803 = _16309;
                                        _17805 = _16310;
                                    }
                                    else
                                    {
                                        uint _16317 = _16311 * 116u;
                                        uint _16318 = _16317 + 108u;
                                        uint _16319 = _16318 + _14843;
                                        uint _16328 = asuint(asfloat(heap_ByteAddressBuffer(_14833).Load<uint>((min(((_16319 < _14843) ? _16318 : _16319), 2147483584u) >> 2u) * 4))) * 48u;
                                        uint _16337 = asuint(asfloat(table_lists.Load<uint>((min((((_160 + 1568u) >> 5u) << 2u), 2147483584u) >> 2u) * 4)));
                                        bool _16339 = (_16337 >> 31u) != 0u;
                                        uint _16350 = _16339 ? (_16337 << 4u) : asuint(asfloat(view_shifts.Load<uint>((min((min(_16337, 2097151u) << 2u), 2147483584u) >> 2u) * 4)));
                                        uint _16351 = _16328 + _16350;
                                        uint _16363 = min(_16312 >> 5u, 606782u);
                                        uint _16371 = asuint(asfloat(view_shifts.Load<uint>((min((min(_16363, 2097151u) << 2u), 2147483584u) >> 2u) * 4)));
                                        uint _16372 = 12u + _16371;
                                        uint _16382 = asuint(asfloat(heap_ByteAddressBuffer(NonUniformResourceIndex(min(_16363, 999999u))).Load<uint>((min(((_16372 < _16371) ? 12u : _16372), 2147483584u) >> 2u) * 4)));
                                        uint _16384 = _16382 >> 7u;
                                        uint _16385 = 15u & _16382;
                                        uint _16387 = 33554428u & _16384;
                                        bool _16388 = 2u == _16385;
                                        uint _16390 = ((60u & (_16382 >> 3u)) << 8u) >> 8u;
                                        uint _16392 = (_16313 << 8u) >> 8u;
                                        uint _16394 = (_16390 * _16392) + _16387;
                                        uint _16411;
                                        uint _16412;
                                        if (_16388)
                                        {
                                            uint _16395 = _16394 + _16371;
                                            uint _16399 = min(((_16395 < _16371) ? _16394 : _16395), 2147483584u) >> 2u;
                                            float2 _16406 = asfloat(uint2(heap_ByteAddressBuffer(NonUniformResourceIndex(min(_16363, 999999u))).Load<uint>((_16399) * 4), heap_ByteAddressBuffer(NonUniformResourceIndex(min(_16363, 999999u))).Load<uint>((_16399 + 1u) * 4)));
                                            _16411 = asuint(_16406.x);
                                            _16412 = asuint(_16406.y);
                                        }
                                        else
                                        {
                                            _16411 = _16384;
                                            _16412 = _16385;
                                        }
                                        uint _16455;
                                        uint _16456;
                                        uint _16457;
                                        if (_16388)
                                        {
                                            _16455 = _16411;
                                            _16456 = _16412;
                                            _16457 = _16314;
                                        }
                                        else
                                        {
                                            uint _16413 = 124u + _16371;
                                            float _16420 = asfloat(heap_ByteAddressBuffer(NonUniformResourceIndex(min(_16363, 999999u))).Load<uint>((min(((_16413 < _16371) ? 124u : _16413), 2147483584u) >> 2u) * 4));
                                            uint _16421 = _16394 + _16371;
                                            uint _16429 = asuint(asfloat(heap_ByteAddressBuffer(NonUniformResourceIndex(min(_16363, 999999u))).Load<uint>((min(((_16421 < _16371) ? _16394 : _16421), 2147483584u) >> 2u) * 4)));
                                            precise float _16434 = float(int(uint(int((_16429 & 65535u) << 16u) >> int(16u)))) / 32767.0f;
                                            float _16435 = max(_16434, -1.0f);
                                            precise float _16442 = float(int(uint(int(((_16429 >> 16u) & 65535u) << 16u) >> int(16u)))) / 32767.0f;
                                            float _16443 = max(_16442, -1.0f);
                                            precise float _16444 = _16435 * _16420;
                                            bool _16446 = _16420 == 0.0f;
                                            precise float _16450 = _16443 * _16420;
                                            _16455 = asuint(((_16435 == 0.0f) || _16446) ? 0.0f : _16444);
                                            _16456 = asuint(((_16443 == 0.0f) || _16446) ? 0.0f : _16450);
                                            _16457 = asuint(_16435);
                                        }
                                        uint _16459 = (_14988 << 8u) >> 8u;
                                        uint _16461 = (_16390 * _16459) + _16387;
                                        uint _16478;
                                        uint _16479;
                                        if (_16388)
                                        {
                                            uint _16462 = _16461 + _16371;
                                            uint _16466 = min(((_16462 < _16371) ? _16461 : _16462), 2147483584u) >> 2u;
                                            float2 _16473 = asfloat(uint2(heap_ByteAddressBuffer(NonUniformResourceIndex(min(_16363, 999999u))).Load<uint>((_16466) * 4), heap_ByteAddressBuffer(NonUniformResourceIndex(min(_16363, 999999u))).Load<uint>((_16466 + 1u) * 4)));
                                            _16478 = asuint(_16473.x);
                                            _16479 = asuint(_16473.y);
                                        }
                                        else
                                        {
                                            _16478 = _16315;
                                            _16479 = _16316;
                                        }
                                        uint _16522;
                                        uint _16523;
                                        uint _16524;
                                        if (_16388)
                                        {
                                            _16522 = _16457;
                                            _16523 = _16478;
                                            _16524 = _16479;
                                        }
                                        else
                                        {
                                            uint _16480 = 124u + _16371;
                                            float _16487 = asfloat(heap_ByteAddressBuffer(NonUniformResourceIndex(min(_16363, 999999u))).Load<uint>((min(((_16480 < _16371) ? 124u : _16480), 2147483584u) >> 2u) * 4));
                                            uint _16489 = _16461 + _16371;
                                            uint _16497 = asuint(asfloat(heap_ByteAddressBuffer(NonUniformResourceIndex(min(_16363, 999999u))).Load<uint>((min(((_16489 < _16371) ? _16461 : _16489), 2147483584u) >> 2u) * 4)));
                                            precise float _16502 = float(int(uint(int((_16497 & 65535u) << 16u) >> int(16u)))) / 32767.0f;
                                            float _16503 = max(_16502, -1.0f);
                                            precise float _16509 = float(int(uint(int(((_16497 >> 16u) & 65535u) << 16u) >> int(16u)))) / 32767.0f;
                                            float _16510 = max(_16509, -1.0f);
                                            precise float _16511 = _16503 * _16487;
                                            bool _16513 = _16487 == 0.0f;
                                            precise float _16517 = _16510 * _16487;
                                            _16522 = asuint(_16487);
                                            _16523 = asuint(((_16503 == 0.0f) || _16513) ? 0.0f : _16511);
                                            _16524 = asuint(((_16510 == 0.0f) || _16513) ? 0.0f : _16517);
                                        }
                                        precise float _16527 = asfloat(_16523) + asfloat(_16455);
                                        precise float _16530 = asfloat(_16524) + asfloat(_16456);
                                        uint _16532 = (_15005 << 8u) >> 8u;
                                        uint _16534 = (_16390 * _16532) + _16387;
                                        uint _16551;
                                        uint _16552;
                                        if (_16388)
                                        {
                                            uint _16535 = _16534 + _16371;
                                            uint _16539 = min(((_16535 < _16371) ? _16534 : _16535), 2147483584u) >> 2u;
                                            float2 _16546 = asfloat(uint2(heap_ByteAddressBuffer(NonUniformResourceIndex(min(_16363, 999999u))).Load<uint>((_16539) * 4), heap_ByteAddressBuffer(NonUniformResourceIndex(min(_16363, 999999u))).Load<uint>((_16539 + 1u) * 4)));
                                            _16551 = asuint(_16546.x);
                                            _16552 = asuint(_16546.y);
                                        }
                                        else
                                        {
                                            _16551 = _16461;
                                            _16552 = _16522;
                                        }
                                        uint _16594;
                                        uint _16595;
                                        if (_16388)
                                        {
                                            _16594 = _16551;
                                            _16595 = _16552;
                                        }
                                        else
                                        {
                                            uint _16553 = 124u + _16371;
                                            float _16560 = asfloat(heap_ByteAddressBuffer(NonUniformResourceIndex(min(_16363, 999999u))).Load<uint>((min(((_16553 < _16371) ? 124u : _16553), 2147483584u) >> 2u) * 4));
                                            uint _16561 = _16534 + _16371;
                                            uint _16569 = asuint(asfloat(heap_ByteAddressBuffer(NonUniformResourceIndex(min(_16363, 999999u))).Load<uint>((min(((_16561 < _16371) ? _16534 : _16561), 2147483584u) >> 2u) * 4)));
                                            precise float _16574 = float(int(uint(int((_16569 & 65535u) << 16u) >> int(16u)))) / 32767.0f;
                                            float _16575 = max(_16574, -1.0f);
                                            precise float _16581 = float(int(uint(int(((_16569 >> 16u) & 65535u) << 16u) >> int(16u)))) / 32767.0f;
                                            float _16582 = max(_16581, -1.0f);
                                            precise float _16583 = _16575 * _16560;
                                            bool _16585 = _16560 == 0.0f;
                                            precise float _16589 = _16582 * _16560;
                                            _16594 = asuint(((_16575 == 0.0f) || _16585) ? 0.0f : _16583);
                                            _16595 = asuint(((_16582 == 0.0f) || _16585) ? 0.0f : _16589);
                                        }
                                        uint _16596 = _16317 + 52u;
                                        uint _16597 = _16596 + _14843;
                                        precise float _16607 = _16527 + asfloat(_16594);
                                        precise float _16609 = _16530 + asfloat(_16595);
                                        precise float _16610 = 0.3333333432674407958984375f * _16607;
                                        precise float _16613 = 0.3333333432674407958984375f * _16609;
                                        float4 _16622 = heap_Texture2D_float4(NonUniformResourceIndex(min(min((asuint(asfloat(heap_ByteAddressBuffer(_14833).Load<uint>((min(((_16597 < _14843) ? _16596 : _16597), 2147483584u) >> 2u) * 4))) << 5u) >> 5u, 606782u), 999999u))).SampleLevel(_52, float2((_16607 == 0.0f) ? 0.0f : _16610, (_16609 == 0.0f) ? 0.0f : _16613), 0.0f);
                                        float _16624 = _16622.x;
                                        float _16625 = _16622.y;
                                        float _16626 = _16622.z;
                                        uint _16627 = (65535u & asuint(asfloat(heap_ByteAddressBuffer(min(_16339 ? 606783u : _16337, 999999u)).Load<uint>((min(((_16351 < _16350) ? _16328 : _16351), 2147483584u) >> 2u) * 4)))) * 8u;
                                        uint _16637 = asuint(asfloat(table_lists.Load<uint>((min((((_160 + 1248u) >> 5u) << 2u), 2147483584u) >> 2u) * 4)));
                                        bool _16639 = (_16637 >> 31u) != 0u;
                                        uint _16650 = _16639 ? (_16637 << 4u) : asuint(asfloat(view_shifts.Load<uint>((min((min(_16637, 2097151u) << 2u), 2147483584u) >> 2u) * 4)));
                                        uint _16651 = _16627 + _16650;
                                        float _16660 = asfloat(heap_ByteAddressBuffer(min(_16639 ? 606783u : _16637, 999999u)).Load<uint>((min(((_16651 < _16650) ? _16627 : _16651), 2147483584u) >> 2u) * 4));
                                        uint _16678;
                                        if (0.0f > _16660)
                                        {
                                            uint _16663 = _16317 + 112u;
                                            uint _16665 = _16663 + _14843;
                                            _16678 = asuint(spvUnpackHalf2x16(asuint(asfloat(heap_ByteAddressBuffer(_14833).Load<uint>((min(((_16665 < _14843) ? _16663 : _16665), 2147483584u) >> 2u) * 4))) & 65535u).x);
                                        }
                                        else
                                        {
                                            _16678 = asuint(_16660);
                                        }
                                        uint _16679 = 4u + _16371;
                                        uint _16687 = asuint(asfloat(heap_ByteAddressBuffer(NonUniformResourceIndex(min(_16363, 999999u))).Load<uint>((min(((_16679 < _16371) ? 4u : _16679), 2147483584u) >> 2u) * 4)));
                                        uint _16691 = 33554428u & (_16687 >> 7u);
                                        uint _16693 = ((60u & (_16687 >> 3u)) << 8u) >> 8u;
                                        uint _16695 = (_16693 * _16392) + _16691;
                                        uint _16696 = _16695 + _16371;
                                        uint _16709 = (_16693 * _16459) + _16691;
                                        uint _16710 = _16709 + _16371;
                                        uint _16723 = (_16693 * _16532) + _16691;
                                        uint _16724 = _16723 + _16371;
                                        uint _16733 = _16317 + 60u;
                                        uint _16734 = _16733 + _14843;
                                        uint _16746 = asuint(asfloat(heap_ByteAddressBuffer(_14833).Load<uint>((min(((_16734 < _14843) ? _16733 : _16734), 2147483584u) >> 2u) * 4))) << 5u;
                                        uint _16747 = 0u;
                                        uint _16749 = _16723;
                                        uint _16748;
                                        uint _16750;
                                        bool _16765;
                                        for (;;)
                                        {
                                            uint _16751 = WaveReadLaneFirst(_16746);
                                            bool _16752 = _16751 == _16746;
                                            uint _16756_dummy_parameter;
                                            uint _16757 = spvTextureSize(heap_Texture1D_float4(min(min(_16751 >> 5u, 606782u), 999999u)), 0u, _16756_dummy_parameter) - 1u;
                                            _16750 = _16752 ? (((_16757 << 30u) >> 30u) | (((_16757 >> 2u) & 16383u) << 2u)) : _16749;
                                            _16748 = _16747 + 1u;
                                            _16765 = _16752 || (_16748 >= 4096u);
                                            if (_16765)
                                            {
                                                break;
                                            }
                                            else
                                            {
                                                _16747 = _16748;
                                                _16749 = _16750;
                                                continue;
                                            }
                                        }
                                        uint _16769 = 0u;
                                        uint _16770;
                                        uint _16782;
                                        bool _16784;
                                        for (;;)
                                        {
                                            uint _16771 = WaveReadLaneFirst(_16746);
                                            uint _16776;
                                            spvTextureSize(heap_Texture1D_float4(min(min(_16771 >> 5u, 606782u), 999999u)), 0u, _16776);
                                            _16782 = ((2147487660u | ((_16776 - 1u) << 16u)) >> 12u) & 15u;
                                            _16770 = _16769 + 1u;
                                            _16784 = (_16771 == _16746) || (_16770 >= 4096u);
                                            if (_16784)
                                            {
                                                break;
                                            }
                                            else
                                            {
                                                _16769 = _16770;
                                                continue;
                                            }
                                        }
                                        uint _16786 = (1u + ((_16750 << 16u) >> 16u)) >> (_16782 & 31u);
                                        uint _16787 = _16786 & 7u;
                                        uint _16789 = uint(asfloat(_16678));
                                        precise float _16790 = 0.5f + float((asuint(asfloat(heap_ByteAddressBuffer(NonUniformResourceIndex(min(_16363, 999999u))).Load<uint>((min(((_16696 < _16371) ? _16695 : _16696), 2147483584u) >> 2u) * 4))) >> 16u) & 255u);
                                        uint _16796 = _16786 >> ((8u - _16787) & 31u);
                                        uint _16800 = ((_16789 >= _16796) ? (4294967295u + _16796) : _16789) * (256u >> (_16787 & 31u));
                                        uint _16802 = min(min(_16746 >> 5u, 606782u), 999999u);
                                        float4 _16805 = heap_Texture1D_float4(NonUniformResourceIndex(_16802)).Load(int2(_16800 + uint(_16790), 0u));
                                        precise float _16809 = 0.5f + float((asuint(asfloat(heap_ByteAddressBuffer(NonUniformResourceIndex(min(_16363, 999999u))).Load<uint>((min(((_16710 < _16371) ? _16709 : _16710), 2147483584u) >> 2u) * 4))) >> 16u) & 255u);
                                        float4 _16812 = heap_Texture1D_float4(NonUniformResourceIndex(_16802)).Load(int2(_16800 + uint(_16809), 0u));
                                        precise float _16816 = 0.5f + float((asuint(asfloat(heap_ByteAddressBuffer(NonUniformResourceIndex(min(_16363, 999999u))).Load<uint>((min(((_16724 < _16371) ? _16723 : _16724), 2147483584u) >> 2u) * 4))) >> 16u) & 255u);
                                        precise float _16817 = _16812.x + _16805.x;
                                        precise float _16818 = _16812.z + _16805.z;
                                        precise float _16820 = _16812.y + _16805.y;
                                        float4 _16822 = heap_Texture1D_float4(NonUniformResourceIndex(_16802)).Load(int2(_16800 + uint(_16816), 0u));
                                        float _16826 = asfloat(_16310);
                                        precise float _16827 = 0.3333333432674407958984375f * _16826;
                                        float _16829 = (_16826 == 0.0f) ? 0.0f : _16827;
                                        float _16830 = asfloat(_16309);
                                        precise float _16831 = 0.3333333432674407958984375f * _16830;
                                        float _16833 = (_16830 == 0.0f) ? 0.0f : _16831;
                                        float _16834 = asfloat(_16308);
                                        precise float _16835 = 0.3333333432674407958984375f * _16834;
                                        float _16837 = (_16834 == 0.0f) ? 0.0f : _16835;
                                        precise float _16838 = _16817 + _16822.x;
                                        precise float _16839 = _16820 + _16822.y;
                                        precise float _16840 = _16829 * _16624;
                                        float _16844 = ((_16829 == 0.0f) || (_16624 == 0.0f)) ? 0.0f : _16840;
                                        precise float _16845 = _16833 * _16625;
                                        float _16849 = ((_16833 == 0.0f) || (_16625 == 0.0f)) ? 0.0f : _16845;
                                        precise float _16850 = _16818 + _16822.z;
                                        precise float _16851 = _16837 * _16626;
                                        float _16855 = ((_16837 == 0.0f) || (_16626 == 0.0f)) ? 0.0f : _16851;
                                        precise float _16856 = _16844 * _16838;
                                        precise float _16862 = _16849 * _16839;
                                        precise float _16868 = _16855 * _16850;
                                        _17801 = asuint(((_16855 == 0.0f) || (_16850 == 0.0f)) ? 0.0f : _16868);
                                        _17803 = asuint(((_16849 == 0.0f) || (_16839 == 0.0f)) ? 0.0f : _16862);
                                        _17805 = asuint(((_16844 == 0.0f) || (_16838 == 0.0f)) ? 0.0f : _16856);
                                    }
                                    _17802 = _17801;
                                    _17804 = _17803;
                                    _17806 = _17805;
                                }
                                else
                                {
                                    _17802 = _14781;
                                    _17804 = _14782;
                                    _17806 = _14783;
                                }
                                _16877 = _17802;
                                _16878 = _17804;
                                _16879 = _17806;
                            }
                            uint _16888 = asuint(asfloat(table_lists.Load<uint>((min((((_160 + 736u) >> 5u) << 2u), 2147483584u) >> 2u) * 4)));
                            bool _16890 = (_16888 >> 31u) != 0u;
                            uint _16903 = _16890 ? (_16888 << 4u) : asuint(asfloat(view_shifts.Load<uint>((min((min(_16888, 2097151u) << 2u), 2147483584u) >> 2u) * 4)));
                            uint _16904 = 4u + _16903;
                            float _16911 = asfloat(heap_ByteAddressBuffer(min(_16890 ? 606783u : _16888, 999999u)).Load<uint>((min(((_16904 < _16903) ? 4u : _16904), 2147483584u) >> 2u) * 4));
                            float _16912 = asfloat(_16879);
                            precise float _16913 = _16911 * _16912;
                            bool _16914 = _16911 == 0.0f;
                            float _16917_title = (_16914 || (_16912 == 0.0f)) ? 0.0f : _16913;
                            float _16919 = asfloat(_16878);
                            precise float _16920 = _16911 * _16919;
                            float _16923_title = (_16914 || (_16919 == 0.0f)) ? 0.0f : _16920;
                            float _16925 = asfloat(_16877);
                            precise float _16926 = _16911 * _16925;
                            float _16929_title = (_16914 || (_16925 == 0.0f)) ? 0.0f : _16926;
#ifdef NORT_METER_ONLY
                            float3 gi_out = float3(_16917_title, _16923_title, _16929_title);
#else
                            // CGBJ C3NORT gi: the probe ray marched on the screen (gi.hlsli); on a hit the bounce from the
                            // cache, decoded as CS_ScreenProbes_EvaluateRayRequests decodes its screen hits (word 0 of the
                            // raw view at table 4 +0x4c0, motion vectors at table 4 +0x820), then scaled by the word the
                            // title scales its miss light by (_16911, word 1 of table 4 +0x2e0).
                            GiCtx gi_ctx = gi_ctx_make(min(_283, 999999u), _295, _160, 2080u, gi_table_word(_160, 1216u, 0u));
                            // The pixel's room (_875: 0 outside, 8190 and 8191 the title's own marks). With the camera in a
                            // room the march of a pixel of no room also looks for a room's surface behind its steps.
                            bool gi_room = (_875 != 0u) && (_875 < 8190u);
                            bool gi_cam_known;
                            bool gi_cam = camera_in_room(gi_cam_known);
                            nort_table4 = _160;
                            gi_rooms_ask = gi_cam && !gi_room;
                            GiHit gi_hit = gi_march(gi_ctx, float3(_460, _464, _448), float3(_581, _595, _563), 0.1f + 0.004f * _268, (_943 > 0.0f) ? _943 : GI_T_LAST, gi_jitter(_198, _199));
                            // What the last frame showed at the hit (gi.hlsli gi_same): a wall he stood before a moment ago
                            // does not take his light; the room's stands in.
                            bool gi_read = gi_room && gi_tests() && (gi_hit.hit || gi_hit.refused_old);
                            bool gi_was = gi_old(gi_hit, gi_room);
                            // room72 (roomcells.hlsli rc_hit): a room's ray that met a face its pixel lies behind (from
                            // outside, the house's sunlit front) met none: the room's light stands in, wherever the camera is.
                            RcHit rc_met = rc_hit(gi_room && gi_hit.hit, gi_ctx, float3(_460, _464, _448), float3(_581, _595, _563), gi_hit.t);
                            bool rc_behind = rc_met.behind;
                            if (rc_behind)
                            {
                                gi_hit.hit = false;
                                gi_hit.light = float3(0.0f, 0.0f, 0.0f);
                            }
                            float3 gi_stored = _16914 ? float3(0.0f, 0.0f, 0.0f) : (gi_hit.light * _16911);
                            gi_count(gi_hit, gi_stored, float3(_16917_title, _16923_title, _16929_title));
                            // Indoors (gi.hlsli): a pixel in a room takes the sky the camera sees where its ray ends there,
                            // else the room's mean light with a share of its own.
                            uint gi_own;
                            float2 gi_young;
                            float3 gi_bounced = gi_guide(gi_ctx, float3(_460, _464, _448), gi_room, gi_own, gi_young);
                            float3 gi_last = _16914 ? float3(0.0f, 0.0f, 0.0f) : (gi_bounced * _16911);
                            bool gi_sky = gi_room && !gi_hit.hit && gi_hit.sky;
                            // r95, switch bit 12 (roomcells.hlsli rc_thin_ray): a ray from the back of a thin surface in an opening of the
                            // camera's room (the blind at the deck's door; _588 and 119 < _198, the title's own test) takes the daylight
                            // behind it in full: no cone, no test of what the camera sees there (it sees the blind).
                            float3 nort_thin_light;
                            bool nort_thin = rc_thin_ray(rc, _875, _588, _198, float3(_460, _464, _448), float3(_581, _595, _563), gi_hit, gi_sky, _16911, nort_thin_light);
                            // A ray through an opening of its room (openings.hlsli): blocked before it by what the march
                            // met, through it where the march ended beyond it, else a day ray. Blocked and through only a ray
                            // that itself goes through it: one whose cone alone reaches it meets the wall beside it.
                            bool gi_blocked = nort_out && nort_day.inside && (gi_hit.refused_face || gi_hit.refused_off) && (gi_hit.t < nort_day.t);
                            bool gi_day = nort_out && !gi_hit.hit && !gi_hit.sky && !gi_blocked && !((gi_was || rc_behind) && (gi_hit.t < nort_day.t));
                            // r86 review: a ray switch bit 11 (nodayb48d) took off the day still goes through its opening:
                            // a hit or the sky beyond it is the outside's (not in the room's mean, not a room cell's test).
                            bool gi_through = (nort_out || nort_day_off) && nort_day.inside && (gi_hit.sky || (gi_hit.hit && (gi_hit.t > nort_day.t)));
                            // The mean is the light of the room's own surfaces: what lies beyond an opening comes in by the rays
                            // that go there, not by every ray that leaves the screen. Only hits on a room's surface (room72: from
                            // outside the sky and the street a room's rays met made the mean the outside's, 517-1377 against 2-30).
                            bool gi_put = gi_room && gi_hit.hit && rc_met.room && !gi_through;
                            gi_room_put(gi_put, gi_hit.light);
                            gi_indoor_put(gi_room, _875 == 0u);
                            roommap_put(float2(_365 * _304, _385 * _313), gi_room, _875 == 0u);
                            // room73: with the camera outside, where the camera's ray to a room's pixel came in through an
                            // opening of its room (the facade, roomcells.hlsli rc_facade_put): one ray in sixteen of a pixel.
                            // 06bb, aab1 and 36f0 judge what lies beyond it as from inside.
                            rc_facade_put(rc, gi_room && !rc_inside && ((_198 & 15u) == 2u), _875, float3(_460, _464, _448),
                                dot(gi_ctx.r2, float3(_460, _464, _448)), float2(_365 * _304, _385 * _313));
                            // water76: with the camera in a room, the same words take the farthest view depth of a room's
                            // pixel (roommap.hlsli room_inner_put): two rays of a pixel. 06bb's water beyond it is the outside's.
                            room_inner_put(rc.n, rc.valid && rc_inside && ((_198 & 63u) == 2u), gi_room,
                                dot(gi_ctx.r2, float3(_460, _464, _448)), float2(_365 * _304, _385 * _313));
                            // What the ray meets off the screen (roomcells.hlsli): the first cell of the room that faces it, else the
                            // room's light; the mean of the view's own rays only until the room has cells (rc_fill_light; with
                            // switch bit 7 a cell never lit by day gives the room's light by day). A pixel of no room looks
                            // in the camera's room. Pixels of another interior put nothing in; with the camera outside every room's
                            // do, but an instance with a portal (room72: roomcells.hlsli rc_learns).
                            float3 gi_old = gi_room_get();
                            uint rc_own_room = gi_room ? _875 : (gi_cam ? rc_cam : 0u);
                            float3 rc_at = float3(_460, _464, _448) + rc.at;
                            uint4 rc_s = uint4(0u, 0u, 0u, 0u);
                            uint rc_made = 0u;
                            float rc_win = 0.0f;
                            uint rc_test = 0u;
                            if (rc.valid && gi_room && !_16914 && ((_198 & 15u) == 0u) && rc_learns(rc_inside, rc_cam, _875, !rc_inside && nort_rooms(_160, _607).portal))
                            {
                                float3 rc_l = rc_own(gi_ctx, float2(_365 * _304, _385 * _313), rc_test);
                                bool rc_lit = all(rc_l >= 0.0f);
                                uint rc_r = 0u;
                                if (!rc.hold && rc_lit)
                                {
                                    float3 rc_n = float3(_474, _478, _482);
#ifdef LARP_COUNTS
                                    // r97, switch bit 7: what the day rays bit 11 took off would have brought by one bounce.
                                    if (rc.daycells && nort_day_gate && rc_inside && (_875 == rc_cam))
                                    {
                                        rc_win = RC_WINDOW * rc.sky * rc_window(_875, float3(_460, _464, _448), rc_n);
                                        rc_l += rc_win;
                                    }
#endif
                                    rc_r = rc_put(rc, _875, rc_at + 0.05f * rc_n, rc_n, rc_l * _16911);
                                }
                                rc_made = (rc_r == 1u) ? 1u : 0u;
                                rc_s = uint4(1u, rc.hold ? 1u : 0u, (!rc.hold && !rc_lit) ? 1u : 0u, (rc_r == 2u) ? 1u : 0u);
                            }
                            bool rc_asks = (rc_own_room != 0u) && (gi_room || gi_rooms_ask) && !gi_hit.hit && !gi_hit.sky && !_16914;
                            // One ray in sixteen that did meet the screen, past the walk's first metres: what the cells would have given
                            // it, for the counters.
                            bool rc_tests = gi_room && gi_hit.hit && !gi_through && !_16914 && ((_198 & 15u) == 1u) && (gi_hit.t > RC_FROM + 0.25f);
                            float3 rc_light = gi_old;
                            bool rc_cell = false;
                            bool rc_typical = false;
                            bool rc_unlearnt = false;
                            if (rc.valid && (rc_asks || rc_tests))
                            {
                                rc_light = rc_fill_light(rc, rc_own_room, rc_at, float3(_581, _595, _563), nort_out ? nort_day.t : GI_T_LAST, gi_old,
                                    rc_cell, rc_typical, rc_unlearnt);
                            }
                            float3 gi_mean = _16914 ? float3(0.0f, 0.0f, 0.0f) : (rc_light * _16911);
                            bool rc_knows = rc_cell || rc_typical || any(gi_mean > 0.0f);   // a room known to be black stays black
                            bool gi_filled = gi_room && !gi_hit.hit && !gi_hit.sky && !gi_day && !nort_thin && rc_knows;
                            float3 gi_title = float3(_16917_title, _16923_title, _16929_title);
                            // A pixel of no room (a door's or a window's frame) seen from inside: its missed ray goes into the
                            // room where a step passed before a room's surface, or by the side of its own portal it goes to.
                            // With ray tracing it meets the room's walls, so it takes their light, not the open sky's.
                            bool gi_miss_out = gi_rooms_ask && !gi_hit.hit && !gi_hit.sky && !nort_thin && rc_knows;
                            bool gi_in_portal = false;
                            if (gi_miss_out)
                            {
                                gi_in_portal = nort_by_portal(_160, _607, float3(_460, _464, _448), float3(_581, _595, _563))
                                    || nort_frame_in(float3(_460, _464, _448), float3(_581, _595, _563));
                            }
                            bool gi_in = gi_miss_out && (gi_hit.in_room || gi_in_portal);
                            float3 gi_filling = rc_cell ? gi_mean : gi_fill(gi_mean, gi_last);
                            bool rc_fills = rc_asks && (gi_filled || gi_in || gi_day);
                            bool rc_tested = rc_tests && rc_cell;
                            uint64_t rc_w[6];           // r97, switch bit 7: win_luma_x1024, the openings' light put in the cells
                            rc_w[0] = gi_fix(rc_win > 0.0f, rc_win.xxx);
                            rc_w[1] = rc_w[2] = rc_w[3] = rc_w[4] = rc_w[5] = 0ull;
                            gi_count_at(0x598u, rc_w, 1u);
                            rc_count(rc_s, uint4(rc_made, rc_fills ? 1u : 0u, (rc_fills && rc_cell) ? 1u : 0u, (rc_fills && rc_typical) ? 1u : 0u),
                                (rc_fills && rc_unlearnt) ? 1u : 0u, gi_fix(rc_tested, gi_stored), gi_fix(rc_tested, gi_mean));
                            // A day ray takes the title's light of the outside where the camera sees through the opening there,
                            // the room's where it sees a blind or a shut door, and the share the opening last let through
                            // where the camera does not see the place or the ray's cone alone reaches it (the wall beside it
                            // is no blind); of that its cone's share (nort_day.c), the rest the fill.
                            uint gi_seen = 0u;
                            float gi_share = 0.0f;
                            if (gi_day)
                            {
                                if (nort_day.inside)
                                {
                                    gi_seen = nort_opening_seen(gi_ctx, float3(_460, _464, _448) + float3(_581, _595, _563) * nort_day.t, nort_day.n);
                                }
                                if (gi_seen != 0u)
                                {
                                    nort_open_put(nort_day.place, nort_day.tag, gi_seen == 2u);
                                }
                                // (r86's switch bit 12, shareb48d, the learned share for a seen crossing too, is removed
                                // in r88: no effect in c3nort88room, the stile's steps 0 % with bit 11.)
                                gi_share = (gi_seen == 0u) ? nort_open_get(nort_day.place, nort_day.tag) : ((gi_seen == 2u) ? 1.0f : 0.0f);
                            }
                            // The outside's light of a day ray looked up beyond its opening, kept by the opening and the ray's
                            // way out (roomcells.hlsli rc_day_*, ghost59 D2): the title's probes there are gathered anew each
                            // frame, so one frame's lookup swings, and a young pixel (Jason's always are) shows that swing.
                            // Every such ray puts its own; once its bin has settled it takes the bin's, by this frame's outside.
                            // room73: with the camera outside a day ray puts nothing and takes its bin's light as kept from
                            // inside, so the room's light is the one it has with the camera in it.
                            // r95, switch bit 12: in the room rc_seenday names the bins hold what the camera's picture shows through the
                            // opening (put by the rays bit 11 took off the day too), and the second try's rays take it.
                            RcDayRay gi_dr = rc_day_ray(rc, gi_ctx, nort_day, _875, float3(_460, _464, _448), float3(_581, _595, _563), rc_inside,
                                gi_day, nort_moved, nort_back, nort_day_off, gi_seen, _16911, gi_title);
                            float3 gi_daylight = gi_dr.light;
                            float3 gi_out = nort_thin ? nort_thin_light : (gi_hit.hit || gi_sky) ? gi_stored
                                : (gi_day ? lerp(gi_filling, gi_daylight, gi_share * nort_day.c)
                                          : ((gi_filled || gi_in) ? gi_filling : (gi_blocked ? float3(0.0f, 0.0f, 0.0f) : gi_title)));
                            uint64_t gi_a[8];
                            gi_a[0] = gi_room ? 1ull : 0ull;
                            gi_a[1] = (gi_room && gi_hit.hit) ? 1ull : 0ull;
                            gi_a[2] = gi_sky ? 1ull : 0ull;
                            gi_a[3] = gi_filled ? 1ull : 0ull;
                            gi_a[4] = (_875 == 0u) ? 1ull : 0ull;
                            gi_a[5] = nort_day_gated ? 1ull : 0ull;  // r87: day_gated (bit 11's gate kept the day; was fill80's room_unfilled)
                            gi_a[6] = rc_behind ? 1ull : 0ull;     // room72: room_behind (was goes_in_title_luma_x1024)
                            gi_a[7] = gi_fix(gi_filled, gi_out);
                            gi_count_more(80u, gi_a);
                            gi_count_day(gi_day ? 1ull : 0ull, gi_fix(gi_day, gi_out), (gi_day && (gi_seen != 0u)) ? 1ull : 0ull);
                            // The day rays whose probes beyond gave nothing (the second try at the pixel, nort_again) and
                            // those rays' light (stored, as day_luma counts it): day_back_luma / day_moved_back is the second
                            // try's light a ray. r88: word 22 (day_moved, the day rays looked up beyond: equal to day_rays in
                            // every line of c3nort88room-nort) is fill_room_luma_x1024, the light of the filled rays whose
                            // fill came from the room's mean (rc_typical: no cell met; after fill_luma, its right side), so a
                            // run tells their light a ray (/ 0x768's fills_room) from the fills from a cell. Word 24 (r87's
                            // day_shared, bit 12, removed) is roomcells.hlsli's dome_rail_x1024 (r90), not summed here.
                            // r95: words 21 and 23 (outside_luma_x1024 and room_hit_luma_x1024, the light of the pixels of no room and of
                            // the room's hits, until then) are thin_rays and thin_luma_x1024, bit 12's rays from the back of a blind.
                            uint64_t gi_b[6];
                            gi_b[0] = gi_fix(gi_in, gi_out);
                            gi_b[1] = gi_fix(gi_day && nort_back, gi_out);
                            gi_b[2] = gi_in ? 1ull : 0ull;
                            gi_b[3] = nort_thin ? 1ull : 0ull;
                            gi_b[4] = gi_fix(gi_filled && rc_typical, gi_out);
                            gi_b[5] = gi_fix(nort_thin, gi_out);
                            gi_count_at(GI_COUNTS_AT + 144u, gi_b, 6u);
                            uint64_t gi_c[6];
                            gi_c[0] = (gi_day && (gi_seen == 2u)) ? 1ull : 0ull;
                            gi_c[1] = 0ull;
                            gi_c[2] = 0ull;
                            gi_c[3] = 0ull;
                            gi_c[4] = 0ull;
                            gi_c[5] = 0ull;
                            gi_count_at(GI_COUNTS_AT + 200u, gi_c, 1u);
                            // The day rays whose probes beyond gave nothing, the rays that ended beyond an opening, and what went
                            // into the room's mean (stored units; docs/topics/ray-tracing-off.md "Indoors"). Bytes 0xd8-0xf0;
                            // room_steps (gi_room_put) before them, day_kept_off (gi_count_kept) after.
                            gi_count_four(0xd8u, (gi_day && nort_back) ? 1ull : 0ull, gi_through ? 1ull : 0ull, gi_fix(gi_put, gi_stored), gi_put ? 1ull : 0ull);
                            // The rays with the picture's daylight (r95, day_own; word 3 was day_edge) and how far the day rays that took
                            // their bin's kept light of the title's lay from it (ghost59): after day_moved_back, the right side of
                            // their check, as the counters' copies read them. r86: word 7 (day_kept, MEASURED equal to day_rays) is day_switched: the rays switch bit
                            // 11 took off the day (nort_day_off).
                            gi_count_kept(gi_dr.own, gi_dr.kept && !gi_dr.own, nort_day_off, gi_title, gi_daylight);
                            // A room's pixels' reads of the last frame's light that were tested, and those refused: the
                            // marched hits', their own bounce light's and those of them a place beside stood in for
                            // (docs/topics/ray-tracing-off.md "The last frame's light"; 06bb's `.inputs` file names them). The
                            // young histories' count that followed is retired: 34fb counts its young and seeded pixels there (ghost57).
                            uint64_t gi_l[6];
                            gi_l[0] = gi_read ? 1ull : 0ull;
                            gi_l[1] = gi_was ? 1ull : 0ull;
                            gi_l[2] = (gi_room && (gi_own != 0u)) ? 1ull : 0ull;
                            gi_l[3] = (gi_room && (gi_own >= 2u)) ? 1ull : 0ull;
                            gi_l[4] = (gi_room && (gi_own == 3u)) ? 1ull : 0ull;
                            gi_l[5] = 0ull;
                            gi_count_at(0x2d0u, gi_l, 5u);
                            // r96, switch bits 4 and 15: fills_capped, of b48d's rays filled from a cell (fills_cell, above) those
                            // whose cell held more than the switch let it give.
                            gi_l[0] = (rc_fills && rc_capped) ? 1ull : 0ull;
                            gi_count_at(0x5a0u, gi_l, 1u);
#endif
                            float _16917 = gi_out.x;
                            float _16923 = gi_out.y;
                            float _16929 = gi_out.z;
                            float _16931 = min(_16917, 0.0f);
                            float _16939 = ((asuint(_16917) & 2147483647u) > 2139095040u) ? min(_16931, 65408.0f) : max(_16931, min(max(_16917, 0.0f), 65408.0f));
                            uint _16940 = asuint(_16939);
                            float _16941 = min(_16923, 0.0f);
                            float _16948 = ((asuint(_16923) & 2147483647u) > 2139095040u) ? min(_16941, 65408.0f) : max(_16941, min(max(_16923, 0.0f), 65408.0f));
                            uint _16949 = asuint(_16948);
                            float _16950 = min(_16929, 0.0f);
                            float _16957 = ((asuint(_16929) & 2147483647u) > 2139095040u) ? min(_16950, 65408.0f) : max(_16950, min(max(_16929, 0.0f), 65408.0f));
                            uint _16958 = asuint(_16957);
                            float _16967 = (((931135488u | _16940) & 2147483647u) == 0u) ? asfloat(931135488u & _16940) : max(1.52587890625e-05f, _16939);
                            uint _16969 = asuint(_16967);
                            float _16975 = (((_16969 | _16949) & 2147483647u) == 0u) ? asfloat(_16969 & _16949) : max(_16967, _16948);
                            uint _16976 = asuint(_16975);
                            uint _16987 = 2139095040u & (125845504u + asuint((((_16976 | _16958) & 2147483647u) == 0u) ? asfloat(_16976 & _16958) : max(_16975, _16957)));
                            float _16988 = asfloat(_16987);
                            precise float _16989 = _16988 + _16948;
                            precise float _16991 = _16988 + _16939;
                            precise float _16993 = _16988 + _16957;
                            heap_RWBuffer_float4(min(asuint(asfloat(table_lists.Load<uint>((min((((_83 + 448u) >> 5u) << 2u), 2147483584u) >> 2u) * 4))), 999999u))[_218] = asfloat((((asuint(_16993) << 18u) | ((_16987 << 4u) + 268435456u)) | (asuint(_16989) << 9u)) | (511u & asuint(_16991))).xxxx;
                            heap_RWBuffer_float4(min(asuint(asfloat(table_lists.Load<uint>((min((((_83 + 416u) >> 5u) << 2u), 2147483584u) >> 2u) * 4))), 999999u))[_218] = asfloat(_14780).xxxx;
                        }
                        _18002 = _18001;
                    }
                    else
                    {
                        _18002 = _17986;
                    }
                    _18003 = _18002;
                }
                else
                {
                    _18003 = _17984;
                }
                _18004 = _18003;
            }
            else
            {
                _18004 = _17983;
            }
            _17736 = _18004;
        }
        else
        {
            _17736 = _17982;
        }
        if (_17736)
        {
            return;
        }
    }
}

[WaveSize(32)]
[numthreads(32, 1, 1)]
void main(SPIRV_Cross_Input stage_input)
{
    gl_WorkGroupID = stage_input.gl_WorkGroupID;
    gl_LocalInvocationIndex = stage_input.gl_LocalInvocationIndex;
    comp_main();
}
