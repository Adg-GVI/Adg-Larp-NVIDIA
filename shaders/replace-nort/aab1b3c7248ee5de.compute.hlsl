// aab1b3c7248ee5de, compute: CS_Alpha_Schedule, without ray tracing (CGBJ C3NORT; docs/topics/ray-tracing-off.md
// "Indoors").
//
// The title's schedule of the see-through things' light (particles, smoke, glass): one thread a cell of the volume
// between the camera and the scene. It stores for each cell a distance (table 5 +0xa0): -1 where the cell lies behind
// the scene's depth, -2 where primary probe entries lie around it (CS_ShadeAlpha b80cd30e37e3fa05 then lights it from
// the primary cache, without a ray); every other cell goes on the list of table 5 +0x40 (counted at byte 84 of the raw
// view at +0x80), which CS_GatherAlphaVBuffer (36f04a4ed0ad1d9b) traces.
// Without rays the primary probes of a room hold the open sky, so the -2 cells are lit by it. Taken to be the white
// specks over Jason's house (c3nort38: every missed cell of 36f0's list removed, and the specks there; inferred from
// the code, room_sent and the dots in a run decide). One change: with the
// camera in an interior, a cell before a room's surface (roommap.hlsli), or one whose slice middle lies within
// NORT_NEAR_ROOM (1 m) of the camera whatever its tile (what Jason holds), goes on the list where the title gives it
// -2, and 36f0 gives it no light (a near one the light of the surface behind it). Not a cell with the sky behind it (the scene's device depth at its middle 0: t241, else
// t242, read at the cell's place times the depth view's size; blocks58): 36f0 keeps such a cell's open sky, and over
// the sky the room map holds what a surface left there frames before (b48d writes no tile without a probe), so the
// glass before the sky switched its light tile by tile as the camera moved. Such a cell keeps the title's -2. Counted
// at u252 0x740 (the .inputs names the sums). Without LARP_COUNTS, or with the camera outside, every result is the
// title's.
//
// The translation a run makes (its shader cache's entry, named by its PSV0; heap view 606783, null slot 999999)
// turned into HLSL (dxil-spirv, then SPIRV-Cross) with its bindings restored as the translation makes them (README
// "Bindings" of shaders/replace): heap views through ResourceDescriptorHeap typed as the translation's handles, at the
// slots it reads from the table lists (t252 space1) with the raw views' shifts (t253 space1); user data b0 space0 as
// the translation numbers it; the immediate sampler; [WaveSize(32)] [numthreads(32, 1, 1)] as its DXIL
// declares them.
// Every name that is a number is the decompile's; those with nort_ are ours.

static bool _1048;

cbuffer _37_39 : register(b0, space0)
{
    float4 _39_m0[2] : packoffset(c0);
};

SamplerState _42 : register(s0, space0);

ByteAddressBuffer table_lists : register(t252, space1);
ByteAddressBuffer view_shifts : register(t253, space1);

// The views the code takes from the view heap by index, typed as the translation's handles.
ByteAddressBuffer heap_ByteAddressBuffer(uint i) { ByteAddressBuffer r = ResourceDescriptorHeap[i]; return r; }
RWBuffer<float4> heap_RWBuffer_float4(uint i) { RWBuffer<float4> r = ResourceDescriptorHeap[i]; return r; }
Texture2D<float4> heap_Texture2D_float4(uint i) { Texture2D<float4> r = ResourceDescriptorHeap[i]; return r; }
Buffer<float4> heap_Buffer_float4(uint i) { Buffer<float4> r = ResourceDescriptorHeap[i]; return r; }
RWByteAddressBuffer heap_RWByteAddressBuffer(uint i) { RWByteAddressBuffer r = ResourceDescriptorHeap[i]; return r; }
RWTexture3D<float4> heap_RWTexture3D_float4(uint i) { RWTexture3D<float4> r = ResourceDescriptorHeap[i]; return r; }

#include "roommap.hlsli"

#ifdef LARP_COUNTS
// CGBJ C3NORT blocks58: the scene's device depth (reversed: the sky writes none, 0), the views the .inputs file names
// (t242 where t241 is the null view: the title runs one variant by size).
Texture2D<float4> nort_depth_a : register(t241, space1);
Texture2D<float4> nort_depth_b : register(t242, space1);

// Whether the sky lies behind the cell whose middle is at uv (0 to 1 over the picture). False without a view (an input
// not there yet, or switched off): the cell is sent as before.
bool nort_sky_behind(float2 uv)
{
    uint2 da;
    uint2 db;
    nort_depth_a.GetDimensions(da.x, da.y);
    nort_depth_b.GetDimensions(db.x, db.y);
    bool a = all(da != 0u);
    if (!a && !all(db != 0u))
    {
        return false;
    }
    uint2 size = a ? da : db;
    uint2 px = min(uint2(saturate(uv) * float2(size)), size - 1u);
    float d = a ? nort_depth_a.Load(int3(px, 0)).x : nort_depth_b.Load(int3(px, 0)).x;
    return d == 0.0f;
}
#else
bool nort_sky_behind(float2 uv)
{
    return false;
}
#endif

// What became of this thread's cell, for the counters (counted in main, under no branch).
static bool nort_visible = false;
static bool nort_probe_lit = false;
static bool nort_listed = false;
static bool nort_sent = false;
static bool nort_sky = false;

static uint3 gl_WorkGroupID;
static uint gl_LocalInvocationIndex;
struct SPIRV_Cross_Input
{
    uint3 gl_WorkGroupID : SV_GroupID;
    uint gl_LocalInvocationIndex : SV_GroupIndex;
};

void comp_main()
{
    bool nort_known;
    bool nort_camera = camera_in_room(nort_known);
    uint _57 = WaveReadLaneFirst(gl_LocalInvocationIndex);
    uint _63 = (_57 & 4294967264u) + WaveGetLaneIndex();
    uint4 _74 = asuint(_39_m0[1u]);
    uint _75 = _74.y;
    uint _77 = (gl_WorkGroupID.x << 2u) + (_63 % 4u);
    uint _79 = (gl_WorkGroupID.y << 2u) + ((_63 / 4u) % 4u);
    uint _81 = (gl_WorkGroupID.z << 1u) + (_63 / 16u);
    uint _82 = _74.x;
    uint _96 = asuint(asfloat(table_lists.Load<uint>((min((((_82 + 640u) >> 5u) << 2u), 2147483584u) >> 2u) * 4)));
    bool _100 = (_96 >> 31u) != 0u;
    uint _104 = min((_100 ? 606783u : _96), 999999u);
    uint _118 = _100 ? (_96 << 4u) : asuint(asfloat(view_shifts.Load<uint>((min((min(_96, 2097151u) << 2u), 2147483584u) >> 2u) * 4)));
    uint _119 = 1004u + _118;
    uint _128 = asuint(asfloat(heap_ByteAddressBuffer(_104).Load<uint>((min(((_119 < _118) ? 1004u : _119), 2147483584u) >> 2u) * 4)));
    uint _129 = 1008u + _118;
    uint _138 = asuint(asfloat(heap_ByteAddressBuffer(_104).Load<uint>((min(((_129 < _118) ? 1008u : _129), 2147483584u) >> 2u) * 4)));
    uint _139 = 1012u + _118;
    uint _148 = asuint(asfloat(heap_ByteAddressBuffer(_104).Load<uint>((min(((_139 < _118) ? 1012u : _139), 2147483584u) >> 2u) * 4)));
    uint _149 = 1016u + _118;
    if (!((_148 <= _81) || ((_138 <= _79) || (_128 <= _77))))
    {
        uint _163 = ((_148 * _79) + _81) + ((_148 * _77) * _138);
        heap_RWBuffer_float4(min(asuint(asfloat(table_lists.Load<uint>((min((((_75 + 96u) >> 5u) << 2u), 2147483584u) >> 2u) * 4))), 999999u))[min(_163, 134217727u)] = 8.1723726439423331576271909297468e-41f.xxxx;
        precise float _186 = 1.0f / float(_128);
        precise float _188 = 1.0f / float(_138);
        precise float _189 = 0.5f + float(_77);
        precise float _191 = 0.5f + float(_79);
        float _195 = asfloat(heap_ByteAddressBuffer(_104).Load<uint>((min(((_149 < _118) ? 1016u : _149), 2147483584u) >> 2u) * 4));
        uint _196 = 1020u + _118;
        float _204 = asfloat(heap_ByteAddressBuffer(_104).Load<uint>((min(((_196 < _118) ? 1020u : _196), 2147483584u) >> 2u) * 4));
        float _205 = float(_81);
        precise float _206 = _189 * _186;
        float _211 = ((_189 == 0.0f) || (_186 == 0.0f)) ? 0.0f : _206;
        uint _212 = asuint(_211);
        precise float _213 = _191 * _188;
        float _217 = ((_191 == 0.0f) || (_188 == 0.0f)) ? 0.0f : _213;
        uint _218 = asuint(_217);
        precise float _219 = 1.0f + _205;
        uint _236 = WaveGetLaneIndex() & 4294967292u;
        float _246 = asfloat(QuadReadLaneAt(_212, 0u));
        float _247 = asfloat(QuadReadLaneAt(_218, 0u));
        precise float _252 = asfloat(QuadReadLaneAt(_212, 1u)) - _246;
        precise float _253 = asfloat(QuadReadLaneAt(_212, 2u)) - _246;
        precise float _254 = asfloat(QuadReadLaneAt(_218, 1u)) - _247;
        precise float _255 = asfloat(QuadReadLaneAt(_218, 2u)) - _247;
        precise float _264 = _204 * _219;
        bool _265 = _204 == 0.0f;
        precise float _270 = (-1.0f) + exp2((_265 || (_219 == 0.0f)) ? 0.0f : _264);
        precise float _272 = _195 * _270;
        bool _273 = _195 == 0.0f;
        uint _925;
        if (((_273 || (_270 == 0.0f)) ? 0.0f : _272) < heap_Texture2D_float4(min(asuint(asfloat(table_lists.Load<uint>((min((((_82 + 1856u) >> 5u) << 2u), 2147483584u) >> 2u) * 4))), 999999u)).SampleGrad(_42, float2(_211, _217), float2(_252, _254), float2(_253, _255)).y)
        {
            nort_visible = true;
            float _278 = mad(_211, 2.0f, -1.0f);
            float _280 = mad(_217, -2.0f, 1.0f);
            precise float _282 = 0.5f + _205;
            uint _283 = 1200u + _118;
            uint _292 = 1204u + _118;
            uint _301 = 1208u + _118;
            uint _310 = 1212u + _118;
            float _318 = asfloat(heap_ByteAddressBuffer(_104).Load<uint>((min(((_310 < _118) ? 1212u : _310), 2147483584u) >> 2u) * 4));
            uint _319 = 1292u + _118;
            precise float _328 = _204 * _282;
            uint _340 = asuint(asfloat(table_lists.Load<uint>((min(((_75 >> 5u) << 2u), 2147483584u) >> 2u) * 4)));
            bool _342 = (_340 >> 31u) != 0u;
            uint _345 = min((_342 ? 606783u : _340), 999999u);
            uint _356 = _342 ? (_340 << 4u) : asuint(asfloat(view_shifts.Load<uint>((min((min(_340, 2097151u) << 2u), 2147483584u) >> 2u) * 4)));
            uint _357 = 16u + _356;
            uint _365 = 20u + _356;
            uint _374 = 24u + _356;
            uint _383 = 28u + _356;
            uint _392 = 32u + _356;
            uint _401 = 36u + _356;
            uint _410 = 40u + _356;
            uint _419 = 44u + _356;
            uint _428 = 48u + _356;
            precise float _437 = (-1.0f) + exp2((_265 || (_282 == 0.0f)) ? 0.0f : _328);
            precise float _438 = _195 * _437;
            float _441 = (_273 || (_437 == 0.0f)) ? 0.0f : _438;
            float _445 = mad(asfloat(heap_ByteAddressBuffer(_345).Load<uint>((min(((_357 < _356) ? 16u : _357), 2147483584u) >> 2u) * 4)), _278, mad(_280, asfloat(heap_ByteAddressBuffer(_345).Load<uint>((min(((_365 < _356) ? 20u : _365), 2147483584u) >> 2u) * 4)), asfloat(heap_ByteAddressBuffer(_345).Load<uint>((min(((_374 < _356) ? 24u : _374), 2147483584u) >> 2u) * 4))));
            float _446 = mad(asfloat(heap_ByteAddressBuffer(_345).Load<uint>((min(((_383 < _356) ? 28u : _383), 2147483584u) >> 2u) * 4)), _278, mad(_280, asfloat(heap_ByteAddressBuffer(_345).Load<uint>((min(((_392 < _356) ? 32u : _392), 2147483584u) >> 2u) * 4)), asfloat(heap_ByteAddressBuffer(_345).Load<uint>((min(((_401 < _356) ? 36u : _401), 2147483584u) >> 2u) * 4))));
            float _447 = mad(asfloat(heap_ByteAddressBuffer(_345).Load<uint>((min(((_410 < _356) ? 40u : _410), 2147483584u) >> 2u) * 4)), _278, mad(_280, asfloat(heap_ByteAddressBuffer(_345).Load<uint>((min(((_419 < _356) ? 44u : _419), 2147483584u) >> 2u) * 4)), asfloat(heap_ByteAddressBuffer(_345).Load<uint>((min(((_428 < _356) ? 48u : _428), 2147483584u) >> 2u) * 4))));
            precise float _448 = _441 * _445;
            bool _449 = _441 == 0.0f;
            float _452 = (_449 || (_445 == 0.0f)) ? 0.0f : _448;
            precise float _453 = _441 * _446;
            float _456 = (_449 || (_446 == 0.0f)) ? 0.0f : _453;
            precise float _457 = _441 * _447;
            float _460 = (_449 || (_447 == 0.0f)) ? 0.0f : _457;
            uint _462 = asuint(mad(_318, _452, asfloat(heap_ByteAddressBuffer(_104).Load<uint>((min(((_283 < _118) ? 1200u : _283), 2147483584u) >> 2u) * 4))));
            uint _464 = asuint(mad(_318, _456, asfloat(heap_ByteAddressBuffer(_104).Load<uint>((min(((_292 < _118) ? 1204u : _292), 2147483584u) >> 2u) * 4))));
            uint _466 = asuint(mad(asfloat(heap_ByteAddressBuffer(_104).Load<uint>((min(((_319 < _118) ? 1292u : _319), 2147483584u) >> 2u) * 4)), _460, asfloat(heap_ByteAddressBuffer(_104).Load<uint>((min(((_301 < _118) ? 1208u : _301), 2147483584u) >> 2u) * 4))));
            uint _469;
            _469 = 0u;
            bool _1047;
            uint _467 = 0u;
            uint _471 = _462;
            uint _473 = _464;
            uint _475 = _466;
            float _477;
            float _480;
            float _483;
            bool _489;
            for (;;)
            {
                _477 = asfloat(_471);
                _480 = asfloat(_473);
                _483 = asfloat(_475);
                _489 = (abs(_483) > 1.0f) ? false : ((abs(_480) > 1.0f) ? false : (!(abs(_477) > 1.0f)));
                uint _504;
                if (_489)
                {
                    _504 = 0u;
                }
                else
                {
                    uint _490 = 1836u + _118;
                    _504 = ((asuint(asfloat(heap_ByteAddressBuffer(_104).Load<uint>((min(((_490 < _118) ? 1836u : _490), 2147483584u) >> 2u) * 4))) + 4294967295u) > _469) ? 4294967295u : 0u;
                }
                if (4294967295u == _504)
                {
                    uint _470 = _469 + 1u;
                    uint _971 = _470 << 4u;
                    uint _972 = _971 + 1200u;
                    uint _973 = _971 + 1292u;
                    uint _974 = _972 + _118;
                    uint _982 = _972 + 4u;
                    uint _983 = _982 + _118;
                    uint _991 = _972 + 8u;
                    uint _992 = _991 + _118;
                    uint _1000 = _972 + 12u;
                    uint _1002 = _1000 + _118;
                    float _1009 = asfloat(heap_ByteAddressBuffer(_104).Load<uint>((min(((_1002 < _118) ? _1000 : _1002), 2147483584u) >> 2u) * 4));
                    uint _1010 = _973 + _118;
                    uint _468 = _467 + 1u;
                    if (_468 < 4096u)
                    {
                        _467 = _468;
                        _469 = _470;
                        _471 = asuint(mad(_1009, _452, asfloat(heap_ByteAddressBuffer(_104).Load<uint>((min(((_974 < _118) ? _972 : _974), 2147483584u) >> 2u) * 4))));
                        _473 = asuint(mad(_1009, _456, asfloat(heap_ByteAddressBuffer(_104).Load<uint>((min(((_983 < _118) ? _982 : _983), 2147483584u) >> 2u) * 4))));
                        _475 = asuint(mad(asfloat(heap_ByteAddressBuffer(_104).Load<uint>((min(((_1010 < _118) ? _973 : _1010), 2147483584u) >> 2u) * 4)), _460, asfloat(heap_ByteAddressBuffer(_104).Load<uint>((min(((_992 < _118) ? _991 : _992), 2147483584u) >> 2u) * 4))));
                        continue;
                    }
                    else
                    {
                        _1047 = false;
                        break;
                    }
                }
                else
                {
                    _1047 = true;
                    break;
                }
            }
            uint _1049;
            if (_1047)
            {
                uint _506 = 1032u + _118;
                uint _515 = asuint(asfloat(heap_ByteAddressBuffer(_104).Load<uint>((min(((_506 < _118) ? 1032u : _506), 2147483584u) >> 2u) * 4)));
                uint _516 = 1036u + _118;
                uint _525 = asuint(asfloat(heap_ByteAddressBuffer(_104).Load<uint>((min(((_516 < _118) ? 1036u : _516), 2147483584u) >> 2u) * 4)));
                uint _530 = uint(float(_469));
                float _531 = float(_515);
                float _537 = floor(mad(_531, mad(_480, 0.5f, 0.5f), -0.5f));
                float _538 = floor(mad(float(_525), mad(_483, 0.5f, 0.5f), -0.5f));
                float _539 = floor(mad(_531, mad(_477, 0.5f, 0.5f), -0.5f));
                precise float _540 = 1.0f + _537;
                precise float _541 = 1.0f + _538;
                uint _542 = uint(int(_537));
                uint _543 = uint(int(_538));
                uint _544 = uint(int(_540));
                uint _545 = uint(int(_541));
                uint _749;
                uint _549;
                uint _551;
                uint _553;
                uint _546 = 0u;
                uint _548 = 0u;
                uint _550 = 0u;
                uint _552 = 0u;
                uint _557;
                uint _558;
                bool _560;
                for (;;)
                {
                    precise float _556 = float(_546 >> 2u) + _539;
                    _557 = uint(int(_556));
                    _558 = _543 | _557;
                    _560 = int(4294967295u) < int(_558 | _542);
                    uint _623;
                    uint _624;
                    if (_560)
                    {
                        uint _561 = 1420u + _118;
                        uint _570 = asuint(asfloat(heap_ByteAddressBuffer(_104).Load<uint>((min(((_561 < _118) ? 1420u : _561), 2147483584u) >> 2u) * 4)));
                        uint _571 = 1424u + _118;
                        uint _1056;
                        uint _1057;
                        if ((int(asuint(asfloat(heap_ByteAddressBuffer(_104).Load<uint>((min(((_571 < _118) ? 1424u : _571), 2147483584u) >> 2u) * 4)))) <= int(_543)) || ((int(_570) <= int(_542)) || (int(_570) <= int(_557))))
                        {
                            _1056 = _550;
                            _1057 = _552;
                        }
                        else
                        {
                            uint _612 = asuint(heap_Buffer_float4(min(asuint(asfloat(table_lists.Load<uint>((min((((_82 + 1184u) >> 5u) << 2u), 2147483584u) >> 2u) * 4))), 999999u)).Load(min(((((_525 * _542) + _543) + ((_525 * _557) * _515)) + (((_515 * _530) * _515) * _525)), 134217727u)).x);
                            bool _613 = 4294967295u != _612;
                            _1056 = _613 ? (1u + _550) : _550;
                            _1057 = _613 ? (((0u == (_613 ? (2684223488u & _612) : _612)) && _613) ? _552 : 1u) : _552;
                        }
                        _623 = _1056;
                        _624 = _1057;
                    }
                    else
                    {
                        _623 = _550;
                        _624 = _552;
                    }
                    uint _625 = _545 | _557;
                    uint _685;
                    uint _686;
                    if (int(4294967295u) < int(_625 | _542))
                    {
                        uint _628 = 1420u + _118;
                        uint _636 = asuint(asfloat(heap_ByteAddressBuffer(_104).Load<uint>((min(((_628 < _118) ? 1420u : _628), 2147483584u) >> 2u) * 4)));
                        uint _637 = 1424u + _118;
                        uint _1054;
                        uint _1055;
                        if ((int(asuint(asfloat(heap_ByteAddressBuffer(_104).Load<uint>((min(((_637 < _118) ? 1424u : _637), 2147483584u) >> 2u) * 4)))) <= int(_545)) || ((int(_636) <= int(_542)) || (int(_636) <= int(_557))))
                        {
                            _1054 = _548;
                            _1055 = _624;
                        }
                        else
                        {
                            uint _675 = asuint(heap_Buffer_float4(min(asuint(asfloat(table_lists.Load<uint>((min((((_82 + 1184u) >> 5u) << 2u), 2147483584u) >> 2u) * 4))), 999999u)).Load(min(((((_525 * _542) + _545) + ((_525 * _557) * _515)) + (((_515 * _530) * _515) * _525)), 134217727u)).x);
                            bool _676 = 4294967295u != _675;
                            _1054 = _676 ? (1u + _548) : _548;
                            _1055 = _676 ? (((0u == (_676 ? (2684223488u & _675) : _675)) && _676) ? _624 : 1u) : _624;
                        }
                        _685 = _1054;
                        _686 = _1055;
                    }
                    else
                    {
                        _685 = _548;
                        _686 = _624;
                    }
                    uint _747;
                    if (int(4294967295u) < int(_558 | _544))
                    {
                        uint _690 = 1420u + _118;
                        uint _698 = asuint(asfloat(heap_ByteAddressBuffer(_104).Load<uint>((min(((_690 < _118) ? 1420u : _690), 2147483584u) >> 2u) * 4)));
                        uint _699 = 1424u + _118;
                        uint _1052;
                        uint _1053;
                        if ((int(asuint(asfloat(heap_ByteAddressBuffer(_104).Load<uint>((min(((_699 < _118) ? 1424u : _699), 2147483584u) >> 2u) * 4)))) <= int(_543)) || ((int(_698) <= int(_544)) || (int(_698) <= int(_557))))
                        {
                            _1052 = _623;
                            _1053 = _686;
                        }
                        else
                        {
                            uint _737 = asuint(heap_Buffer_float4(min(asuint(asfloat(table_lists.Load<uint>((min((((_82 + 1184u) >> 5u) << 2u), 2147483584u) >> 2u) * 4))), 999999u)).Load(min(((((_525 * _544) + _543) + ((_525 * _557) * _515)) + (((_515 * _530) * _515) * _525)), 134217727u)).x);
                            bool _738 = 4294967295u != _737;
                            _1052 = _738 ? (1u + _623) : _623;
                            _1053 = _738 ? (((0u == (_738 ? (2684223488u & _737) : _737)) && _738) ? _686 : 1u) : _686;
                        }
                        _551 = _1052;
                        _747 = _1053;
                    }
                    else
                    {
                        _551 = _623;
                        _747 = _686;
                    }
                    _749 = (_546 + 1u) + 1u;
                    if (int(4294967295u) < int(_625 | _544))
                    {
                        uint _751 = 1420u + _118;
                        uint _759 = asuint(asfloat(heap_ByteAddressBuffer(_104).Load<uint>((min(((_751 < _118) ? 1420u : _751), 2147483584u) >> 2u) * 4)));
                        uint _760 = 1424u + _118;
                        uint _1050;
                        uint _1051;
                        if ((int(asuint(asfloat(heap_ByteAddressBuffer(_104).Load<uint>((min(((_760 < _118) ? 1424u : _760), 2147483584u) >> 2u) * 4)))) <= int(_545)) || ((int(_759) <= int(_544)) || (int(_759) <= int(_557))))
                        {
                            _1050 = _685;
                            _1051 = _747;
                        }
                        else
                        {
                            uint _798 = asuint(heap_Buffer_float4(min(asuint(asfloat(table_lists.Load<uint>((min((((_82 + 1184u) >> 5u) << 2u), 2147483584u) >> 2u) * 4))), 999999u)).Load(min(((((_525 * _544) + _545) + ((_525 * _557) * _515)) + (((_515 * _530) * _515) * _525)), 134217727u)).x);
                            bool _799 = 4294967295u != _798;
                            _1050 = _799 ? (1u + _685) : _685;
                            _1051 = _799 ? (((0u == (_799 ? (2684223488u & _798) : _798)) && _799) ? _747 : 1u) : _747;
                        }
                        _549 = _1050;
                        _553 = _1051;
                    }
                    else
                    {
                        _549 = _685;
                        _553 = _747;
                    }
                    uint _547 = (_749 + 1u) + 1u;
                    if (_547 == 8u)
                    {
                        break;
                    }
                    else
                    {
                        _546 = _547;
                        _548 = _549;
                        _550 = _551;
                        _552 = _553;
                        continue;
                    }
                }
                bool _811 = 0u == _553;
                uint _817 = _811 ? (((int(0u) < int(_549)) && ((int(0u) < int(_551)) && _811)) ? 4294967295u : 0u) : _549;
                bool _818 = !_811;
                bool nort_probes = 4294967295u == (_818 ? (((int(0u) < int(_818 ? (_817 + _551) : _817)) && _818) ? 4294967295u : 0u) : _817);
                // CGBJ C3NORT: a room's cell goes on the list all the same, unless the sky lies behind it (blocks58); so
                // does one whose slice middle (_441, view depth) lies within NORT_NEAR_ROOM of the camera, whatever its
                // tile (roommap.hlsli: what Jason holds is in his room; its primary probes hold the open sky).
                // room73: with the camera outside, a room's tile's cell beyond where the camera looks into the room
                // (roommap.hlsli room_beyond_facade) goes on the list as from inside; one at a window's pane stays.
                bool nort_near = (_441 > 0.0f) && (_441 < NORT_NEAR_ROOM);
                // refl77: with the camera in a room, the scene behind the cell (the view depth this pass's visibility
                // test reads at table +0x740 .y, in metres as the slices' are) judged by its own depth against the room's
                // farthest pixel of its facade tile where that is kept (roommap.hlsli room_by_depth), not by the map's
                // tile: a mixed tile (the floor before the glass door, the deck behind it) flipped as b48d's probes moved,
                // and its cells between the probes' sky and the list (the user's flickering boxes, c3nort76play).
                bool nort_kept;
                bool nort_by_depth = room_by_depth(float2(_211, _217), heap_Texture2D_float4(min(asuint(asfloat(table_lists.Load<uint>((min((((_82 + 1856u) >> 5u) << 2u), 2147483584u) >> 2u) * 4))), 999999u)).SampleGrad(_42, float2(_211, _217), float2(_252, _254), float2(_253, _255)).y, nort_kept);
                bool nort_room_tile = (nort_camera && nort_kept) ? nort_by_depth : roommap_get(float2(_211, _217));
                bool nort_past_facade = !nort_camera && nort_room_tile && room_beyond_facade(float2(_211, _217), _441, ROOM_FACADE_CELL, ROOM_FACADE_CELL_SHARE);
                bool nort_tile = nort_probes && ((nort_camera && (nort_near || nort_room_tile)) || nort_past_facade);
                nort_sky = nort_tile && nort_sky_behind(float2(_211, _217));
                nort_sent = nort_tile && !nort_sky;
                nort_probe_lit = nort_probes && !nort_sent;
                nort_listed = !nort_probe_lit;
                if (nort_probe_lit)
                {
                    _1049 = 3221225472u;
                }
                else
                {
                    uint _836 = (WaveGetLaneIndex() >= 32u) ? 4294967295u : ((1u << (WaveGetLaneIndex() & 31u)) - 1u);
                    uint4 _843 = WaveActiveBallot(true);
                    uint _844 = _843.x;
                    uint _906;
                    if (firstbitlow(_844) == countbits(_836))
                    {
                        uint _851 = countbits(_844);
                        uint _852 = WaveActiveSum(_851);
                        uint _899;
                        if (firstbitlow(WaveActiveBallot(true).x) == countbits((WaveGetLaneIndex() >= 32u) ? 4294967295u : ((1u << (WaveGetLaneIndex() & 31u)) - 1u)))
                        {
                            uint _873 = asuint(asfloat(table_lists.Load<uint>((min((((_75 + 128u) >> 5u) << 2u), 2147483584u) >> 2u) * 4)));
                            uint _885 = ((_873 >> 31u) != 0u) ? (_873 << 4u) : asuint(asfloat(view_shifts.Load<uint>((min((min(_873, 2097151u) << 2u), 2147483584u) >> 2u) * 4)));
                            uint _886 = 84u + _885;
                            uint _898;
                            heap_RWByteAddressBuffer(min(_873, 999999u)).InterlockedAdd((min(((_886 < _885) ? 84u : _886), 2147483584u) >> 2u) * 4, _852, _898);
                            _899 = _898;
                        }
                        else
                        {
                            _899 = 0u;
                        }
                        _906 = WaveReadLaneAt(_899, firstbitlow(WaveActiveBallot(true).x)) + WavePrefixSum(_851);
                    }
                    else
                    {
                        _906 = 0u;
                    }
                    heap_RWBuffer_float4(min(asuint(asfloat(table_lists.Load<uint>((min((((_75 + 64u) >> 5u) << 2u), 2147483584u) >> 2u) * 4))), 999999u))[min((WaveReadLaneFirst(_906) + countbits(_844 & _836)), 134217727u)] = asfloat(((1047552u & (_79 << 10u)) | (1023u & _77)) | (1072693248u & (_81 << 20u))).xxxx;
                    _1049 = 0u;
                }
            }
            else
            {
                return;
            }
            _925 = _1049;
        }
        else
        {
            _925 = 3212836864u;
        }
        float _928 = asfloat(_925);
        if (0.0f > _928)
        {
            uint _931 = (_163 << 1u) + _163;
            heap_RWTexture3D_float4(min(asuint(asfloat(table_lists.Load<uint>((min((((_75 + 160u) >> 5u) << 2u), 2147483584u) >> 2u) * 4))), 999999u))[uint3(_77, _79, _81)] = float4(_928, 0.0f, 0.0f, _928);
            uint _959 = min(asuint(asfloat(table_lists.Load<uint>((min((((_75 + 32u) >> 5u) << 2u), 2147483584u) >> 2u) * 4))), 999999u);
            heap_RWBuffer_float4(_959)[min(_931, 134217727u)] = (-1.0403608476073078698083443206521e+34f).xxxx;
            heap_RWBuffer_float4(_959)[min((1u + _931), 134217727u)] = asfloat(0xfffe03ffu /* nan */).xxxx;
            heap_RWBuffer_float4(_959)[min((2u + _931), 134217727u)] = 2.5240467479161358195810424524341e-29f.xxxx;
        }
    }
}

#ifdef LARP_COUNTS
// Five 64-bit sums at u252 0x740: cells before the scene's depth, those left to the primary probes (-2), those on the
// list, those of them that are there only for our change, and those our change leaves at -2 for the sky behind them.
void nort_count()
{
    uint4 n = WaveActiveSum(uint4(nort_visible ? 1u : 0u, nort_probe_lit ? 1u : 0u, nort_listed ? 1u : 0u, nort_sent ? 1u : 0u));
    uint s = WaveActiveSum(nort_sky ? 1u : 0u);
    if (WaveIsFirstLane() && (n.x > 0u))
    {
        uint64_t o;
        gi_counts.InterlockedAdd64(0x740u, uint64_t(n.x), o);
        gi_counts.InterlockedAdd64(0x748u, uint64_t(n.y), o);
        gi_counts.InterlockedAdd64(0x750u, uint64_t(n.z), o);
        gi_counts.InterlockedAdd64(0x758u, uint64_t(n.w), o);
        gi_counts.InterlockedAdd64(0x760u, uint64_t(s), o);
    }
}
#endif

[WaveSize(32)]
[numthreads(32, 1, 1)]
void main(SPIRV_Cross_Input stage_input)
{
    gl_WorkGroupID = stage_input.gl_WorkGroupID;
    gl_LocalInvocationIndex = stage_input.gl_LocalInvocationIndex;
    comp_main();
#ifdef LARP_COUNTS
    nort_count();
#endif
}
