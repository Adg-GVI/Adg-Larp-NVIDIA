// 06bb6e728c7c99bf, compute: CS_RayMiss (the reflections' miss pass), without ray tracing (C3NORT, gi family).
//
// The set without ray tracing (README.md beside this file): the translation of the console program with a
// screen-space march of each reflection ray before its light is stored (gi.hlsli). The title's miss pass of
// the specular rays (effect sr_tracing, DAT_14876e9c8; its tracing runs from FUN_14359a320 only where
// FUN_144fd8550(0), the ray-tracing scene's readiness, holds): per thread one pixel's reflection ray from the
// ray lists of table 1, the pixel's packed normal at table 1 +0x160 and its view z (_564) at table 1 +0x180
// (Texture2D loads at the pixel), the camera constants at the raw view of table 1 +0x100 (bytes 8 and 12 the
// depth's linearisation, 16-48 the 3 x 3 matrix, 68 and 72 the render size), the pixel's position
// (_792, _797, _800) and the reflected direction (_787, _790, _785) the title samples its sky and probes by;
// it scales the light by word 1 of the exposure constants (raw view of table 0 +0x2c0) and stores it at
// table 1 +0x1a0 (RWTexture2D). Diffuse gather rays do not come here: the screen probes have their own miss pass
// (b48d48f8304e5bd3), the Primary_/IrradianceCache_ chains shade their own.
// The march (gi_march) walks the ray from 0.05 m (plus 0.4 % of the pixel's view z) to GI_T_LAST against the
// scene's depth larp hands in (t241/t242, the `.inputs` file beside this one). On a hit whose surface faces the
// ray, CS_CacheScreenSpaceRadiance's texel (t240, the last frame's lit picture) at the hit moved by the motion
// vectors (table 0 +0x840) is decoded as CS_ResolveScreenSpace (130d3d04172e5456, the same sr_tracing table
// layout) decodes its picture, times word 0 of table 0 +0x2c0, then scaled by word 1 as the miss light is: the
// reflection. Not marched where the title's material choice puts the reflecting surface in front of the depth
// buffer (gi_front: table 0 +0x980's depth in front of +0xfa0's, its class-31 pixels; round 78: never a glass pane,
// glass77's pane_edge under it counted 0 in a 19-minute play). Without the inputs every ray keeps the
// title's miss value. t243 is the title's picture of its instances this frame (the G-buffer's, as b48d reads it at
// its table 4 +0xbe0; refl72): a pixel's room by its instance (gi.hlsli gi_in_room_px).
// A run must show: this hash in the set's dispatch line, the t240/t241 input lines, and against c3nort4 at
// suburbs-south no black or white blocks on the shop windows (the same shot, bench-3-suburbs-south-look.png).
//
// The layer's translation (larp translate, LARP_EMIT_DUMP) turned into HLSL (dxil-spirv, then SPIRV-Cross) with
// its bindings restored as the translation makes them (README "Bindings" of shaders/replace): heap views through
// ResourceDescriptorHeap typed as the translation's handles, at the slots it reads from the table lists (t252
// space1) with the raw views' shifts (t253 space1); user data b0 space0 as the translation numbers it; the
// immediate samplers; [WaveSize(32)] [numthreads(32, 1, 1)] as the translation's DXIL declares them. Every name
// is a number of the decompile.
//
// C3THIRDS: the place of a pixel's record of three dwords is made in whole numbers, as its readers make it. The title
// makes it in floats, which hold no odd number past 2^24: from row 1456 of 3840 x 2160 on odd pixels' records were a
// dword aside (docs/topics/ray-reconstruction.md "Whole numbers past 2^24").

static uint _113;

cbuffer _46_48 : register(b0, space0)
{
    float4 _48_m0[3] : packoffset(c0);
};

SamplerState _51 : register(s0, space0);
SamplerState _52 : register(s1, space0);
SamplerState _53 : register(s2, space0);
SamplerComparisonState _54 : register(s3, space0);
SamplerState _55 : register(s4, space0);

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
RWTexture2D<float4> heap_RWTexture2D_float4(uint i) { RWTexture2D<float4> r = ResourceDescriptorHeap[i]; return r; }

#define GI_COUNTS_AT 256u
// refl72: t243 is the title's picture of its instances (gi.hlsli gi_in_room_px); a far step's hit is refined.
#define GI_INSTANCES
#define GI_REFINE 3u
#include "gi.hlsli"
// round 78 (room06bb): the title's openings of its rooms to the outside at t244 (the `openings` line of the .inputs
// file), for the camera's segment to a pixel (openings.hlsli nort_beyond_opening) and the reflected ray from it
// (nort_ray_out, r97: nort_look). roomcells.hlsli after it, as in b48d: rc_day_seen is the picture's light at an opening.
#define NORT_PORTAL_NEAR 0.5f  // metres past an opening's plane from which a surface lies beyond it (b48d's margin)
#include "openings.hlsli"
#include "roomcells.hlsli"
// round 78: the one runtime switch (LARP_NORT_FLAGS): bit 0 room06bb, bit 1 pane06bb; r91 bit 3 skyshare06bb; r94 bit 8
// paneroom; r97 bit 5 doorsees06bb; off keeps the old picture.
#include "flags.hlsli"

// C3NORT gi: set where the title's material choice finds the depth at table 4 +0x980 in front of the depth at
// +0xfa0 (its class-31 pixels with bit 26 of the normal word): the reflecting surface is not the depth buffer's,
// so the march, which walks from and against the depth buffer, is skipped there.
static bool gi_front = false;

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
    uint _68 = WaveReadLaneFirst(gl_LocalInvocationIndex);
    uint4 _80 = asuint(_48_m0[1u]);
    uint _81 = _80.y;
    uint _84 = (gl_WorkGroupID.x << 5u) + (((_68 & 4294967264u) + WaveGetLaneIndex()) % 32u);
    uint _98 = asuint(asfloat(table_lists.Load<uint>((min((((_81 + 512u) >> 5u) << 2u), 2147483584u) >> 2u) * 4)));
    bool _102 = (_98 >> 31u) != 0u;
    uint _157 = min(asuint(heap_Buffer_float4(min(asuint(asfloat(table_lists.Load<uint>((min((((_81 + 224u) >> 5u) << 2u), 2147483584u) >> 2u) * 4))), 999999u)).Load(min(((asuint(asfloat(uint4(_113, _113, _113, heap_ByteAddressBuffer(min(_102 ? 606783u : _98, 999999u)).Load<uint>(((min(((_102 ? (_98 << 4u) : 0u) + 64u), 2147483584u) >> 2u) + 3u) * 4))).w) * asuint(_48_m0[2u]).x) + gl_WorkGroupID.y), 134217727u)).x), 134217727u);
    uint _162 = _80.z;
    uint _163 = _80.x;
    uint _201;
    uint _202;
    uint _203;
    // C3NORT round 3: the title's first ray-count test, named, so the pass counts every thread and
    // those with a ray before any branch (gi.hlsli gi_count_entry).
    bool gi_with_ray = asuint(heap_Buffer_float4(min(asuint(asfloat(table_lists.Load<uint>((min((((_81 + 160u) >> 5u) << 2u), 2147483584u) >> 2u) * 4))), 999999u)).Load(_157).x) > _84;
    gi_count_entry(gi_with_ray);
    if (gi_with_ray)
    {
        uint _196 = asuint(heap_Buffer_float4(min(asuint(asfloat(table_lists.Load<uint>((min((((_81 + 320u) >> 5u) << 2u), 2147483584u) >> 2u) * 4))), 999999u)).Load(min((asuint(heap_Buffer_float4(min(asuint(asfloat(table_lists.Load<uint>((min((((_81 + 288u) >> 5u) << 2u), 2147483584u) >> 2u) * 4))), 999999u)).Load(_157).x) + _84), 134217727u)).x);
        _201 = 65535u & _196;
        _202 = _196 >> 16u;
        _203 = 4294967295u;
    }
    else
    {
        _201 = 0u;
        _202 = 0u;
        _203 = 0u;
    }
    if (4294967295u == _203)
    {
        uint _278;
        if (_162 != 0u)
        {
            uint _13441;
            if (_162 != 1u)
            {
                uint _263 = asuint(asfloat(table_lists.Load<uint>((min((((_163 + 4128u) >> 5u) << 2u), 2147483584u) >> 2u) * 4)));
                bool _265 = (_263 >> 31u) != 0u;
                _13441 = asuint(asfloat(heap_ByteAddressBuffer(min(_265 ? 606783u : _263, 999999u)).Load<uint>((min(((_265 ? (_263 << 4u) : 0u) + 32u), 2147483584u) >> 2u) * 4)));
            }
            else
            {
                uint _240 = asuint(asfloat(table_lists.Load<uint>((min((((_163 + 4128u) >> 5u) << 2u), 2147483584u) >> 2u) * 4)));
                bool _242 = (_240 >> 31u) != 0u;
                _13441 = asuint(asfloat(heap_ByteAddressBuffer(min(_242 ? 606783u : _240, 999999u)).Load<uint>((min(((_242 ? (_240 << 4u) : 0u) + 16u), 2147483584u) >> 2u) * 4)));
            }
            _278 = _13441;
        }
        else
        {
            uint _217 = asuint(asfloat(table_lists.Load<uint>((min((((_163 + 4128u) >> 5u) << 2u), 2147483584u) >> 2u) * 4)));
            bool _219 = (_217 >> 31u) != 0u;
            _278 = asuint(asfloat(heap_ByteAddressBuffer(min(_219 ? 606783u : _217, 999999u)).Load<uint>((min((_219 ? (_217 << 4u) : 0u), 2147483584u) >> 2u) * 4)));
        }
        uint _351;
        if (_162 == 0u)
        {
            uint _335 = asuint(asfloat(table_lists.Load<uint>((min((((_163 + 4128u) >> 5u) << 2u), 2147483584u) >> 2u) * 4)));
            bool _337 = (_335 >> 31u) != 0u;
            _351 = asuint(asfloat(heap_ByteAddressBuffer(min(_337 ? 606783u : _335, 999999u)).Load<uint>((min(((_337 ? (_335 << 4u) : 0u) + 48u), 2147483584u) >> 2u) * 4)));
        }
        else
        {
            uint _13440;
            if (_162 != 1u)
            {
                uint _311 = asuint(asfloat(table_lists.Load<uint>((min((((_163 + 4128u) >> 5u) << 2u), 2147483584u) >> 2u) * 4)));
                bool _313 = (_311 >> 31u) != 0u;
                _13440 = asuint(asfloat(heap_ByteAddressBuffer(min(_313 ? 606783u : _311, 999999u)).Load<uint>((min(((_313 ? (_311 << 4u) : 0u) + 80u), 2147483584u) >> 2u) * 4)));
            }
            else
            {
                uint _288 = asuint(asfloat(table_lists.Load<uint>((min((((_163 + 4128u) >> 5u) << 2u), 2147483584u) >> 2u) * 4)));
                bool _290 = (_288 >> 31u) != 0u;
                _13440 = asuint(asfloat(heap_ByteAddressBuffer(min(_290 ? 606783u : _288, 999999u)).Load<uint>((min(((_290 ? (_288 << 4u) : 0u) + 64u), 2147483584u) >> 2u) * 4)));
            }
            _351 = _13440;
        }
        uint _352 = _162 + 3u;
        uint _461;
        uint _462;
        if (asfloat(_278) == asfloat(_351))
        {
            _461 = _201;
            _462 = _202;
        }
        else
        {
            uint _357 = _352 << 4u;
            uint _358 = (_162 << 4u) | 8u;
            uint _368 = asuint(asfloat(table_lists.Load<uint>((min((((_163 + 4128u) >> 5u) << 2u), 2147483584u) >> 2u) * 4)));
            bool _370 = (_368 >> 31u) != 0u;
            uint _371 = min((_370 ? 606783u : _368), 999999u);
            uint _373 = _370 ? (_368 << 4u) : 0u;
            precise float _407 = asfloat(heap_ByteAddressBuffer(_371).Load<uint>((min((_373 + ((_358 + 4u) & 4294967292u)), 2147483584u) >> 2u) * 4)) * asfloat(heap_ByteAddressBuffer(_371).Load<uint>((min((_373 + ((_357 + 4u) & 4294967292u)), 2147483584u) >> 2u) * 4));
            precise float _408 = asfloat(heap_ByteAddressBuffer(_371).Load<uint>((min((_373 + (_358 & 4294967292u)), 2147483584u) >> 2u) * 4)) * asfloat(heap_ByteAddressBuffer(_371).Load<uint>((min((_373 + (_357 & 4294967292u)), 2147483584u) >> 2u) * 4));
            uint _412 = (_162 + 32u) << 4u;
            uint _432 = uint(round(_407)) * _202;
            uint _433 = uint(round(_408)) * _201;
            uint _436 = 1013904223u + (_432 * 1664525u);
            uint _440 = 1013904223u + ((_436 + _433) * 1664525u);
            uint _443 = (_440 * 1664525u) + _436;
            uint _445 = (_443 >> 16u) ^ _443;
            uint _448 = ((_440 >> 16u) ^ _440) + (_445 * 1664525u);
            uint _450 = (_448 * 1664525u) + _445;
            _461 = (1u & (((_448 >> 16u) ^ _448) + asuint(asfloat(heap_ByteAddressBuffer(_371).Load<uint>((min((_373 + (_412 & 4294967292u)), 2147483584u) >> 2u) * 4))))) + _433;
            _462 = (1u & (((_450 >> 16u) ^ _450) + asuint(asfloat(heap_ByteAddressBuffer(_371).Load<uint>((min((_373 + ((_412 + 4u) & 4294967292u)), 2147483584u) >> 2u) * 4))))) + _432;
        }
        uint _480 = asuint(heap_Texture2D_float4(min(asuint(asfloat(table_lists.Load<uint>((min((((_81 + 352u) >> 5u) << 2u), 2147483584u) >> 2u) * 4))), 999999u)).Load(int3(uint2(_201, _202), 0u)).x);
        uint _481 = _480 >> 30u;
        if (1u != _481)
        {
            uint _493 = asuint(asfloat(table_lists.Load<uint>((min((((_163 + 4128u) >> 5u) << 2u), 2147483584u) >> 2u) * 4)));
            bool _495 = (_493 >> 31u) != 0u;
            uint _496 = min((_495 ? 606783u : _493), 999999u);
            uint _498 = _495 ? (_493 << 4u) : 0u;
            uint _511 = (_352 << 4u) | 8u;
            float _535 = mad(0.0004884005174972116947174072265625f, float(4095u & _480), -1.0f);
            precise float _541 = 0.5f + float(_462);
            float _543 = mad(0.0004884005174972116947174072265625f, float((_480 >> 12u) & 4095u), -1.0f);
            precise float _545 = 1.0f - abs(_535);
            precise float _547 = 0.5f + float(_461);
            precise float _548 = asfloat(heap_ByteAddressBuffer(_496).Load<uint>((min((_498 + ((_162 << 4u) & 4294967292u)), 2147483584u) >> 2u) * 4)) * float(_202);
            precise float _549 = _548 + float(_201);
            float4 _562 = heap_Texture2D_float4(min(asuint(asfloat(table_lists.Load<uint>((min((((_81 + 384u) >> 5u) << 2u), 2147483584u) >> 2u) * 4))), 999999u)).Load(int3(uint2(_201, _202), 0u));
            float _564 = _562.x;
            uint _575 = asuint(asfloat(table_lists.Load<uint>((min((((_81 + 256u) >> 5u) << 2u), 2147483584u) >> 2u) * 4)));
            bool _577 = (_575 >> 31u) != 0u;
            uint _578 = min((_577 ? 606783u : _575), 999999u);
            uint _591 = _577 ? (_575 << 4u) : asuint(asfloat(view_shifts.Load<uint>((min((min(_575, 2097151u) << 2u), 2147483584u) >> 2u) * 4)));
            uint _592 = 16u + _591;
            uint _600 = 20u + _591;
            uint _609 = 24u + _591;
            uint _618 = 28u + _591;
            precise float _627 = _545 - abs(_543);
            uint _628 = 32u + _591;
            uint _636 = 36u + _591;
            uint _645 = 40u + _591;
            precise float _656 = asfloat(heap_ByteAddressBuffer(_496).Load<uint>((min((_498 + ((_511 + 4u) & 4294967292u)), 2147483584u) >> 2u) * 4)) * _541;
            uint _657 = 44u + _591;
            uint _666 = 48u + _591;
            precise float _674 = (-0.0f) - _627;
            float _683 = clamp(((asuint(_674) & 2147483647u) == 0u) ? _674 : max(_674, _674), 0.0f, 1.0f);
            precise float _686 = asfloat(heap_ByteAddressBuffer(_496).Load<uint>((min((_498 + (_511 & 4294967292u)), 2147483584u) >> 2u) * 4)) * _547;
            float _688 = mad(_656, -2.0f, 1.0f);
            precise float _690 = (-0.0f) - _683;
            uint _707 = asuint(heap_Buffer_float4(min(asuint(asfloat(table_lists.Load<uint>((min((((_81 + 96u) >> 5u) << 2u), 2147483584u) >> 2u) * 4))), 999999u)).Load(min((uint(_549) * 3u), 134217727u)).x);  // C3THIRDS: in whole numbers
            float _709 = mad(_686, 2.0f, -1.0f);
            precise float _713 = ((0.0f <= _543) ? _690 : _683) + _543;
            precise float _719 = ((0.0f <= _535) ? _690 : _683) + _535;
            float _721 = mad(asfloat(heap_ByteAddressBuffer(_578).Load<uint>((min(((_592 < _591) ? 16u : _592), 2147483584u) >> 2u) * 4)), _709, mad(_688, asfloat(heap_ByteAddressBuffer(_578).Load<uint>((min(((_600 < _591) ? 20u : _600), 2147483584u) >> 2u) * 4)), asfloat(heap_ByteAddressBuffer(_578).Load<uint>((min(((_609 < _591) ? 24u : _609), 2147483584u) >> 2u) * 4))));
            float _722 = mad(asfloat(heap_ByteAddressBuffer(_578).Load<uint>((min(((_618 < _591) ? 28u : _618), 2147483584u) >> 2u) * 4)), _709, mad(_688, asfloat(heap_ByteAddressBuffer(_578).Load<uint>((min(((_628 < _591) ? 32u : _628), 2147483584u) >> 2u) * 4)), asfloat(heap_ByteAddressBuffer(_578).Load<uint>((min(((_636 < _591) ? 36u : _636), 2147483584u) >> 2u) * 4))));
            precise float _723 = _713 * _713;
            uint _724 = 67108864u & _480;
            float _726 = mad(asfloat(heap_ByteAddressBuffer(_578).Load<uint>((min(((_645 < _591) ? 40u : _645), 2147483584u) >> 2u) * 4)), _709, mad(_688, asfloat(heap_ByteAddressBuffer(_578).Load<uint>((min(((_657 < _591) ? 44u : _657), 2147483584u) >> 2u) * 4)), asfloat(heap_ByteAddressBuffer(_578).Load<uint>((min(((_666 < _591) ? 48u : _666), 2147483584u) >> 2u) * 4))));
            bool _727 = 1u == (1u & (_480 >> 26u));
            precise float _728 = _722 * _722;
            float _734 = rsqrt(mad(_627, _627, mad(_719, _719, _723)));
            float _735 = rsqrt(mad(_726, _726, mad(_721, _721, _728)));
            precise float _736 = _713 * _734;
            bool _738 = _734 == 0.0f;
            float _740 = ((_713 == 0.0f) || _738) ? 0.0f : _736;
            precise float _741 = _719 * _734;
            float _744 = ((_719 == 0.0f) || _738) ? 0.0f : _741;
            precise float _745 = _734 * _627;
            float _748 = (_738 || (_627 == 0.0f)) ? 0.0f : _745;
            precise float _749 = _735 * _722;
            bool _750 = _735 == 0.0f;
            bool _751 = _722 == 0.0f;
            float _753 = (_750 || _751) ? 0.0f : _749;
            precise float _754 = _735 * _721;
            bool _755 = _721 == 0.0f;
            precise float _758 = _735 * _726;
            bool _759 = _726 == 0.0f;
            precise float _762 = _753 * _740;
            bool _764 = _740 == 0.0f;
            precise float _769 = mad((_750 || _759) ? 0.0f : _758, _748, mad((_750 || _755) ? 0.0f : _754, _744, ((_753 == 0.0f) || _764) ? 0.0f : _762)) * 2.0f;
            precise float _770 = _769 * _748;
            bool _771 = _769 == 0.0f;
            precise float _775 = _769 * _744;
            float _778 = (_771 || (_744 == 0.0f)) ? 0.0f : _775;
            precise float _780 = _740 * _769;
            float _782 = (_764 || _771) ? 0.0f : _780;
            precise float _784 = (-0.0f) - ((_771 || (_748 == 0.0f)) ? 0.0f : _770);
            float _785 = mad(_735, _726, _784);
            precise float _786 = (-0.0f) - _778;
            float _787 = mad(_735, _721, _786);
            uint _788 = asuint(_787);
            precise float _789 = (-0.0f) - _782;
            float _790 = mad(_735, _722, _789);
            uint _791 = asuint(_790);
            precise float _792 = _564 * _721;
            bool _793 = _564 == 0.0f;
            float _795 = (_793 || _755) ? 0.0f : _792;
            uint _796 = asuint(_795);
            precise float _797 = _564 * _722;
            float _799 = (_793 || _751) ? 0.0f : _797;
            precise float _800 = _564 * _726;
            float _802 = (_793 || _759) ? 0.0f : _800;
            uint _1046;
            if (0u == (2u & _481))
            {
                _1046 = _707;
            }
            else
            {
                uint _804 = _707 >> 27u;
                bool _806 = 31u == _804;
                uint _1005;
                uint _1006;
                if (_806)
                {
                    uint _13435;
                    uint _13439;
                    if (_727)
                    {
                        uint _13434;
                        uint _13438;
                        if (((-1.0f) != _656) ? (!((-1.0f) != _686)) : true)
                        {
                            _13434 = _804;
                            _13438 = 3296329728u;
                        }
                        else
                        {
                            uint _812 = 68u + _591;
                            uint _821 = 72u + _591;
                            uint _839 = asuint(asfloat(table_lists.Load<uint>((min((((_163 + 4224u) >> 5u) << 2u), 2147483584u) >> 2u) * 4)));
                            bool _841 = (_839 >> 31u) != 0u;
                            uint _842 = min((_841 ? 606783u : _839), 999999u);
                            uint _844 = _841 ? (_839 << 4u) : 0u;
                            precise float _858 = asfloat(heap_ByteAddressBuffer(_578).Load<uint>((min(((_812 < _591) ? 68u : _812), 2147483584u) >> 2u) * 4)) * _686;
                            precise float _859 = asfloat(heap_ByteAddressBuffer(_578).Load<uint>((min(((_821 < _591) ? 72u : _821), 2147483584u) >> 2u) * 4)) * _656;
                            uint _860 = uint(_858);
                            uint _861 = uint(_859);
                            uint _871;
                            if (asfloat(uint2(_113, heap_ByteAddressBuffer(_842).Load<uint>(((min((_844 + 2832u), 2147483584u) >> 2u) + 1u) * 4))).y == (-1.0f))
                            {
                                _871 = 3296329728u;
                            }
                            else
                            {
                                _871 = asuint(asfloat(heap_ByteAddressBuffer(_842).Load<uint>((min((_844 + 2352u), 2147483584u) >> 2u) * 4)));
                            }
                            float4 _885 = heap_Texture2D_float4(min(asuint(asfloat(table_lists.Load<uint>((min((((_163 + 4000u) >> 5u) << 2u), 2147483584u) >> 2u) * 4))), 999999u)).Load(int3(uint2(_860, _861), 0u));
                            float _887 = _885.x;
                            float4 _900 = heap_Texture2D_float4(min(asuint(asfloat(table_lists.Load<uint>((min((((_163 + 2432u) >> 5u) << 2u), 2147483584u) >> 2u) * 4))), 999999u)).Load(int3(uint2(_860, _861), 0u));
                            float _902 = _900.x;
                            uint _903 = asuint(_902);
                            uint _13433;
                            uint _13437;
                            if ((0.0f < _902) ? false : (!(0.0f < _887)))
                            {
                                _13433 = _903;
                                _13437 = _871;
                            }
                            else
                            {
                                bool _909 = _902 > _887;
                                gi_front = _909; // C3NORT gi: the surface at table 4 +0x980 lies in front of the one at +0xfa0
                                uint _946;
                                if (_909 ? false : true)
                                {
                                    _946 = _871;
                                }
                                else
                                {
                                    uint _920 = asuint(asfloat(table_lists.Load<uint>((min((((_163 + 896u) >> 5u) << 2u), 2147483584u) >> 2u) * 4)));
                                    bool _922 = (_920 >> 31u) != 0u;
                                    uint _935 = _922 ? (_920 << 4u) : asuint(asfloat(view_shifts.Load<uint>((min((min(_920, 2097151u) << 2u), 2147483584u) >> 2u) * 4)));
                                    uint _936 = 880u + _935;
                                    _946 = asuint(asfloat(heap_ByteAddressBuffer(min(_922 ? 606783u : _920, 999999u)).Load<uint>((min(((_936 < _935) ? 880u : _936), 2147483584u) >> 2u) * 4)));
                                }
                                uint _13432;
                                uint _13436;
                                if (_909)
                                {
                                    _13432 = _903;
                                    _13436 = _946;
                                }
                                else
                                {
                                    uint _947 = 8u + _591;
                                    float _954 = asfloat(heap_ByteAddressBuffer(_578).Load<uint>((min(((_947 < _591) ? 8u : _947), 2147483584u) >> 2u) * 4));
                                    uint _955 = 12u + _591;
                                    precise float _963 = asfloat(heap_ByteAddressBuffer(_578).Load<uint>((min(((_955 < _591) ? 12u : _955), 2147483584u) >> 2u) * 4)) + 1.0f;
                                    uint _974 = asuint(asfloat(table_lists.Load<uint>((min((((_81 + 480u) >> 5u) << 2u), 2147483584u) >> 2u) * 4)));
                                    bool _976 = (_974 >> 31u) != 0u;
                                    precise float _993 = _963 - _887;
                                    precise float _994 = 1.0f / _993;
                                    precise float _995 = _954 * _994;
                                    precise float _1000 = (-0.0f) - asfloat(uint3(_113, _113, heap_ByteAddressBuffer(min(_976 ? 606783u : _974, 999999u)).Load<uint>(((min(((_976 ? (_974 << 4u) : 0u) + 192u), 2147483584u) >> 2u) + 2u) * 4))).z;
                                    _13432 = asuint(_963);
                                    _13436 = asuint(mad(((_954 == 0.0f) || (_994 == 0.0f)) ? 0.0f : _995, _726, _1000));
                                }
                                _13433 = _13432;
                                _13437 = _13436;
                            }
                            _13434 = _13433;
                            _13438 = _13437;
                        }
                        _13435 = _13434;
                        _13439 = _13438;
                    }
                    else
                    {
                        _13435 = _804;
                        _13439 = 3296329728u;
                    }
                    _1005 = _13435;
                    _1006 = _13439;
                }
                else
                {
                    _1005 = _804;
                    _1006 = _707;
                }
                uint _13431;
                if (_806)
                {
                    _13431 = _1006;
                }
                else
                {
                    uint _1007 = _1005 * 4u;
                    uint _1017 = asuint(asfloat(table_lists.Load<uint>((min((((_163 + 640u) >> 5u) << 2u), 2147483584u) >> 2u) * 4)));
                    bool _1019 = (_1017 >> 31u) != 0u;
                    uint _1030 = _1019 ? (_1017 << 4u) : asuint(asfloat(view_shifts.Load<uint>((min((min(_1017, 2097151u) << 2u), 2147483584u) >> 2u) * 4)));
                    uint _1031 = _1007 + _1030;
                    _13431 = asuint(spvUnpackHalf2x16(asuint(asfloat(heap_ByteAddressBuffer(min(_1019 ? 606783u : _1017, 999999u)).Load<uint>((min(((_1031 < _1030) ? _1007 : _1031), 2147483584u) >> 2u) * 4))) & 65535u).x);
                }
                _1046 = _13431;
            }
            uint _1094;
            if (_162 != 2u)
            {
                uint _1068 = asuint(asfloat(table_lists.Load<uint>((min((((_163 + 800u) >> 5u) << 2u), 2147483584u) >> 2u) * 4)));
                bool _1070 = (_1068 >> 31u) != 0u;
                uint _1083 = _1070 ? (_1068 << 4u) : asuint(asfloat(view_shifts.Load<uint>((min((min(_1068, 2097151u) << 2u), 2147483584u) >> 2u) * 4)));
                uint _1084 = 1820u + _1083;
                _1094 = asuint(asfloat(heap_ByteAddressBuffer(min(_1070 ? 606783u : _1068, 999999u)).Load<uint>((min(((_1084 < _1083) ? 1820u : _1084), 2147483584u) >> 2u) * 4)));
            }
            else
            {
                _1094 = asuint(asfloat(uint4(_113, _113, _113, heap_ByteAddressBuffer(_496).Load<uint>(((min((_498 + 768u), 2147483584u) >> 2u) + 3u) * 4))).w);
            }
            uint _1103 = asuint(asfloat(table_lists.Load<uint>((min((((_81 + 480u) >> 5u) << 2u), 2147483584u) >> 2u) * 4)));
            bool _1105 = (_1103 >> 31u) != 0u;
            uint _1106 = min((_1105 ? 606783u : _1103), 999999u);
            uint _1113 = min(((_1105 ? (_1103 << 4u) : 0u) + 192u), 2147483584u) >> 2u;
            float3 _1123 = asfloat(uint3(heap_ByteAddressBuffer(_1106).Load<uint>((_1113) * 4), heap_ByteAddressBuffer(_1106).Load<uint>((_1113 + 1u) * 4), heap_ByteAddressBuffer(_1106).Load<uint>((_1113 + 2u) * 4)));
            float _1124 = _1123.x;
            float _1125 = _1123.y;
            float _1126 = _1123.z;
            uint _1135 = asuint(asfloat(table_lists.Load<uint>((min((((_163 + 4224u) >> 5u) << 2u), 2147483584u) >> 2u) * 4)));
            bool _1137 = (_1135 >> 31u) != 0u;
            uint _1138 = min((_1137 ? 606783u : _1135), 999999u);
            uint _1140 = _1137 ? (_1135 << 4u) : 0u;
            uint _1146 = min((_1140 + 992u), 2147483584u) >> 2u;
            float3 _1156 = asfloat(uint3(heap_ByteAddressBuffer(_1138).Load<uint>((_1146) * 4), heap_ByteAddressBuffer(_1138).Load<uint>((_1146 + 1u) * 4), heap_ByteAddressBuffer(_1138).Load<uint>((_1146 + 2u) * 4)));
            float _1157 = _1156.x;
            float _1159 = _1156.z;
            uint _1163 = min((_1140 + 2320u), 2147483584u) >> 2u;
            float4 _1171 = asfloat(uint4(_113, _113, heap_ByteAddressBuffer(_1138).Load<uint>((_1163 + 2u) * 4), heap_ByteAddressBuffer(_1138).Load<uint>((_1163 + 3u) * 4)));
            float _1172 = _1171.z;
            float _1173 = _1171.w;
            bool _1176 = 0.0f > _785;
            precise float _1177 = _802 - _1126;
            precise float _1179 = _795 - _1124;
            precise float _1180 = _799 - _1125;
            precise float _1181 = _1172 + _1177;
            precise float _1182 = _1181 * _1181;
            uint _1504;
            uint _1505;
            uint _1506;
            if (_1176)
            {
                precise float _1183 = (-0.0f) - _785;
                precise float _1184 = 1.0f / _1183;
                float _1188 = ((asuint(_1177) & 2147483647u) == 0u) ? 0.0f : max(0.0f, _1177);
                precise float _1189 = _1188 * _1184;
                float _1193 = ((_1188 == 0.0f) || (_1184 == 0.0f)) ? 0.0f : _1189;
                uint _1203 = asuint(asfloat(table_lists.Load<uint>((min((((_163 + 896u) >> 5u) << 2u), 2147483584u) >> 2u) * 4)));
                bool _1205 = (_1203 >> 31u) != 0u;
                uint _1206 = min((_1205 ? 606783u : _1203), 999999u);
                uint _1218 = _1205 ? (_1203 << 4u) : asuint(asfloat(view_shifts.Load<uint>((min((min(_1203, 2097151u) << 2u), 2147483584u) >> 2u) * 4)));
                uint _1219 = 1760u + _1218;
                uint _1228 = 1764u + _1218;
                uint _1237 = 1772u + _1218;
                uint _1246 = 1776u + _1218;
                uint _1264 = asuint(asfloat(table_lists.Load<uint>((min((((_163 + 800u) >> 5u) << 2u), 2147483584u) >> 2u) * 4)));
                bool _1266 = (_1264 >> 31u) != 0u;
                uint _1267 = min((_1266 ? 606783u : _1264), 999999u);
                uint _1279 = _1266 ? (_1264 << 4u) : asuint(asfloat(view_shifts.Load<uint>((min((min(_1264, 2097151u) << 2u), 2147483584u) >> 2u) * 4)));
                uint _1280 = 600u + _1279;
                uint _1289 = 604u + _1279;
                precise float _1299 = _1180 - asfloat(heap_ByteAddressBuffer(_1267).Load<uint>((min(((_1289 < _1279) ? 604u : _1289), 2147483584u) >> 2u) * 4));
                precise float _1300 = _1179 - asfloat(heap_ByteAddressBuffer(_1267).Load<uint>((min(((_1280 < _1279) ? 600u : _1280), 2147483584u) >> 2u) * 4));
                uint _1311 = asuint(asfloat(table_lists.Load<uint>((min((((_163 + 704u) >> 5u) << 2u), 2147483584u) >> 2u) * 4)));
                bool _1313 = (_1311 >> 31u) != 0u;
                uint _1326 = _1313 ? (_1311 << 4u) : asuint(asfloat(view_shifts.Load<uint>((min((min(_1311, 2097151u) << 2u), 2147483584u) >> 2u) * 4)));
                uint _1327 = 8u + _1326;
                float _1334 = asfloat(heap_ByteAddressBuffer(min(_1313 ? 606783u : _1311, 999999u)).Load<uint>((min(((_1327 < _1326) ? 8u : _1327), 2147483584u) >> 2u) * 4));
                float4 _1351 = heap_Texture2D_float4(min(asuint(asfloat(table_lists.Load<uint>((min((((_163 + 1728u) >> 5u) << 2u), 2147483584u) >> 2u) * 4))), 999999u)).SampleLevel(_51, float2(mad(asfloat(heap_ByteAddressBuffer(_1206).Load<uint>((min(((_1219 < _1218) ? 1760u : _1219), 2147483584u) >> 2u) * 4)), mad(_1193, _787, _1179), asfloat(heap_ByteAddressBuffer(_1206).Load<uint>((min(((_1237 < _1218) ? 1772u : _1237), 2147483584u) >> 2u) * 4))), mad(asfloat(heap_ByteAddressBuffer(_1206).Load<uint>((min(((_1228 < _1218) ? 1764u : _1228), 2147483584u) >> 2u) * 4)), mad(_1193, _790, _1180), asfloat(heap_ByteAddressBuffer(_1206).Load<uint>((min(((_1246 < _1218) ? 1776u : _1246), 2147483584u) >> 2u) * 4)))), 0.0f);
                float _1353 = _1351.x;
                float _1354 = _1351.y;
                float _1355 = _1351.z;
                precise float _1358 = sqrt(mad(_1300, _1300, mad(_1299, _1299, _1182))) - _1172;
                precise float _1359 = _1358 - _1157;
                precise float _1360 = _1359 * _1159;
                precise float _1366 = _1334 * _1353;
                bool _1367 = _1334 == 0.0f;
                float _1370 = (_1367 || (_1353 == 0.0f)) ? 0.0f : _1366;
                precise float _1372 = _1334 * _1354;
                float _1375 = (_1367 || (_1354 == 0.0f)) ? 0.0f : _1372;
                precise float _1377 = _1334 * _1355;
                float _1380 = (_1367 || (_1355 == 0.0f)) ? 0.0f : _1377;
                uint _13428;
                uint _13429;
                uint _13430;
                if (0.0f < clamp(((_1359 == 0.0f) || (_1159 == 0.0f)) ? 0.0f : _1360, 0.0f, 1.0f))
                {
                    float _1383 = abs(_787);
                    float _1384 = abs(_790);
                    float _1385 = abs(_785);
                    bool _1388 = (_1385 >= _1383) && (_1385 >= _1384);
                    bool _1389 = _1384 >= _1383;
                    precise float _1392 = (_1388 ? _785 : (_1389 ? _790 : _787)) * 2.0f;
                    bool _1393 = _790 < 0.0f;
                    precise float _1394 = (-0.0f) - _790;
                    precise float _1399 = 1.0f / abs(_1392);
                    bool _1400 = _785 < 0.0f;
                    bool _1401 = _787 < 0.0f;
                    precise float _1402 = (-0.0f) - _787;
                    precise float _1414 = (_1388 ? (_1400 ? _1402 : _787) : (_1389 ? _787 : (_1401 ? _785 : _1183))) * _1399;
                    precise float _1415 = _1414 + 1.5f;
                    precise float _1417 = (_1388 ? _1394 : (_1389 ? (_1393 ? _1183 : _785) : _1394)) * _1399;
                    precise float _1418 = _1417 + 1.5f;
                    precise float _1432 = _1415 * 2.0f;
                    precise float _1433 = _1432 - 3.0f;
                    precise float _1434 = _1418 * 2.0f;
                    precise float _1435 = _1434 - 3.0f;
                    precise float _1436 = (-0.0f) - _1433;
                    precise float _1437 = (-0.0f) - _1435;
                    uint _1438 = uint(_1388 ? (_1400 ? 5.0f : 4.0f) : (_1389 ? (_1393 ? 3.0f : 2.0f) : float(_1401)));
                    bool _1439 = _1438 == 1u;
                    bool _1441 = _1438 == 2u;
                    bool _1443 = _1438 == 3u;
                    bool _1445 = _1438 == 4u;
                    bool _1447 = _1438 == 5u;
                    float _1448 = _1447 ? _1436 : (_1445 ? _1433 : (_1443 ? _1433 : (_1441 ? _1433 : (_1439 ? (-1.0f) : 1.0f))));
                    float _1452 = _1447 ? _1437 : (_1445 ? _1437 : (_1443 ? (-1.0f) : (_1441 ? 1.0f : _1437)));
                    float _1457 = _1447 ? (-1.0f) : (_1445 ? 1.0f : (_1443 ? _1437 : (_1441 ? _1435 : (_1439 ? _1433 : _1436))));
                    float4 _1460 = heap_TextureCube_float4(min(asuint(asfloat(table_lists.Load<uint>((min((((_163 + 3328u) >> 5u) << 2u), 2147483584u) >> 2u) * 4))), 999999u)).SampleLevel(_51, float3(_1448, _1452, _1457), 0.0f);
                    float _1462 = _1460.x;
                    float _1463 = _1460.y;
                    float _1464 = _1460.z;
                    float4 _1478 = heap_TextureCube_float4(min(asuint(asfloat(table_lists.Load<uint>((min((((_163 + 3712u) >> 5u) << 2u), 2147483584u) >> 2u) * 4))), 999999u)).SampleLevel(_51, float3(_1448, _1452, _1457), 0.0f);
                    precise float _1483 = _1334 * _1462;
                    precise float _1487 = _1334 * _1463;
                    precise float _1491 = _1334 * _1464;
                    _13428 = asuint(mad(_1478.x, _1370, (_1367 || (_1462 == 0.0f)) ? 0.0f : _1483));
                    _13429 = asuint(mad(_1478.y, _1375, (_1367 || (_1463 == 0.0f)) ? 0.0f : _1487));
                    _13430 = asuint(mad(_1478.z, _1380, (_1367 || (_1464 == 0.0f)) ? 0.0f : _1491));
                }
                else
                {
                    _13428 = asuint(_1370);
                    _13429 = asuint(_1375);
                    _13430 = asuint(_1380);
                }
                _1504 = _13428;
                _1505 = _13429;
                _1506 = _13430;
            }
            else
            {
                _1504 = asuint(_564);
                _1505 = asuint(_778);
                _1506 = asuint(_782);
            }
            uint _2160;
            uint _2161;
            uint _2162;
            uint _2163;
            if (_1176)
            {
                _2160 = _1504;
                _2161 = _1505;
                _2162 = _1506;
                _2163 = 0u;
            }
            else
            {
                uint _1515 = asuint(asfloat(table_lists.Load<uint>((min((((_163 + 800u) >> 5u) << 2u), 2147483584u) >> 2u) * 4)));
                bool _1517 = (_1515 >> 31u) != 0u;
                uint _1518 = min((_1517 ? 606783u : _1515), 999999u);
                uint _1530 = _1517 ? (_1515 << 4u) : asuint(asfloat(view_shifts.Load<uint>((min((min(_1515, 2097151u) << 2u), 2147483584u) >> 2u) * 4)));
                uint _1531 = 600u + _1530;
                uint _1539 = 604u + _1530;
                precise float _1547 = _1180 - asfloat(heap_ByteAddressBuffer(_1518).Load<uint>((min(((_1539 < _1530) ? 604u : _1539), 2147483584u) >> 2u) * 4));
                precise float _1548 = _1179 - asfloat(heap_ByteAddressBuffer(_1518).Load<uint>((min(((_1531 < _1530) ? 600u : _1531), 2147483584u) >> 2u) * 4));
                precise float _1551 = _799 * _799;
                precise float _1555 = sqrt(mad(_1548, _1548, mad(_1547, _1547, _1182))) - _1172;
                precise float _1556 = _1555 - _1157;
                float _1557 = sqrt(mad(_802, _802, mad(_795, _795, _1551)));
                precise float _1558 = _1556 * _1159;
                bool _1564 = 0.0f >= clamp(((_1556 == 0.0f) || (_1159 == 0.0f)) ? 0.0f : _1558, 0.0f, 1.0f);
                precise float _1565 = (-100.0f) + _1557;
                float _1567 = _1564 ? _1565 : 0.0f;
                precise float _1568 = 0.0199999995529651641845703125f * _1567;
                float _1573 = _1564 ? clamp((_1567 == 0.0f) ? 0.0f : _1568, 0.0f, 1.0f) : 0.0f;
                uint _1916;
                uint _1917;
                uint _1918;
                uint _1919;
                if (0.0f < _1573)
                {
                    uint _1586 = asuint(asfloat(uint4(_113, _113, _113, heap_ByteAddressBuffer(_1138).Load<uint>(((min((_1140 + 2768u), 2147483584u) >> 2u) + 3u) * 4))).w);
                    float _1593 = asfloat(heap_ByteAddressBuffer(_1138).Load<uint>((min((_1140 + 2784u), 2147483584u) >> 2u) * 4));
                    float _1594 = float(_1586);
                    precise float _1595 = 1.0f / _1594;
                    float _1596 = mad(_1595, 0.5f, 1.0f);
                    precise float _1597 = _1593 * _1596;
                    float _1601 = ((_1593 == 0.0f) || (_1596 == 0.0f)) ? 0.0f : _1597;
                    uint _1893;
                    uint _1894;
                    uint _1895;
                    uint _1896;
                    if ((abs(_799) > _1601) || (abs(_795) > _1601))
                    {
                        _1893 = 0u;
                        _1894 = 0u;
                        _1895 = 0u;
                        _1896 = 0u;
                    }
                    else
                    {
                        precise float _1609 = abs(_787) + _785;
                        precise float _1610 = _790 + _787;
                        precise float _1611 = _1610 * 0.5f;
                        precise float _1612 = 1.0f / _1593;
                        precise float _1614 = _1609 + abs(_790);
                        precise float _1615 = 4294966784.0f * _1595;
                        uint _1622 = WaveReadLaneFirst(uint((_1595 == 0.0f) ? 0.0f : _1615));
                        float _1623 = mad(_1594, mad(_1179, _1612, 1.0f), -0.5f);
                        float _1625 = mad(_1594, mad(_1180, _1612, 1.0f), -0.5f);
                        uint _1627 = uint(int(_1623));
                        uint _1628 = uint(int(_1625));
                        float _1636 = frac(_1623);
                        float _1638 = (_1636 >= 1.0f) ? 0.999999940395355224609375f : _1636;
                        uint _1641 = 1u + _1627;
                        uint64_t _1643 = uint64_t(_1622 + uint((uint64_t(_1622) * uint64_t((-_1586) * _1622)) >> 32ull));
                        uint _1651 = 1u + _1628;
                        uint _1658 = asuint(asfloat(heap_ByteAddressBuffer(_1138).Load<uint>((min((_1140 + 2832u), 2147483584u) >> 2u) * 4)));
                        precise float _1669 = 1.0f - _1638;
                        uint _1671 = _1628 - (uint((uint64_t(_1628) * _1643) >> 32ull) * _1586);
                        uint _1672 = _1627 - (uint((uint64_t(_1627) * _1643) >> 32ull) * _1586);
                        precise float _1674 = 1.0f / _1614;
                        uint _1675 = _1641 - (uint((uint64_t(_1641) * _1643) >> 32ull) * _1586);
                        precise float _1680 = _787 - _790;
                        precise float _1681 = _1680 * 0.5f;
                        uint _1682 = _1651 - (uint((uint64_t(_1651) * _1643) >> 32ull) * _1586);
                        uint _1683 = (_1586 <= _1671) ? (_1671 - _1586) : _1671;
                        uint _1685 = (_1586 <= _1672) ? (_1672 - _1586) : _1672;
                        float _1687 = mad(_1611, _1674, 0.5f);
                        float _1688 = float(_1658);
                        float _1689 = mad(_1681, _1674, 0.5f);
                        uint _1691 = (_1586 <= _1675) ? (_1675 - _1586) : _1675;
                        uint _1698 = (_1586 <= _1682) ? (_1682 - _1586) : _1682;
                        precise float _1699 = _1689 * _1688;
                        bool _1701 = _1688 == 0.0f;
                        float _1703 = ((_1689 == 0.0f) || _1701) ? 0.0f : _1699;
                        precise float _1705 = (-0.5f) + _1688;
                        precise float _1707 = _1687 * _1688;
                        float _1710 = ((_1687 == 0.0f) || _1701) ? 0.0f : _1707;
                        float _1717 = min(_1710, 0.5f);
                        bool _1726 = (asuint(_1705) & 2147483647u) > 2139095040u;
                        float _1728 = (((asuint(_1710) & 2147483647u) > 2139095040u) || _1726) ? min(_1717, _1705) : max(_1717, min(max(_1710, 0.5f), _1705));
                        float _1729 = min(_1703, 0.5f);
                        float _1737 = (((asuint(_1703) & 2147483647u) > 2139095040u) || _1726) ? min(_1729, _1705) : max(_1729, min(max(_1703, 0.5f), _1705));
                        precise float _1741 = 1.0f / float(_1658 * _1586);
                        float _1744 = mad(_1688, float(int((_1586 <= _1685) ? (_1685 - _1586) : _1685)), _1728);
                        float _1745 = mad(_1688, float(int((_1586 <= _1683) ? (_1683 - _1586) : _1683)), _1737);
                        float _1747 = frac(_1625);
                        float _1749 = (_1747 >= 1.0f) ? 0.999999940395355224609375f : _1747;
                        uint _1759 = asuint(asfloat(table_lists.Load<uint>((min((((_163 + 704u) >> 5u) << 2u), 2147483584u) >> 2u) * 4)));
                        bool _1761 = (_1759 >> 31u) != 0u;
                        uint _1774 = _1761 ? (_1759 << 4u) : asuint(asfloat(view_shifts.Load<uint>((min((min(_1759, 2097151u) << 2u), 2147483584u) >> 2u) * 4)));
                        uint _1775 = 8u + _1774;
                        float _1782 = asfloat(heap_ByteAddressBuffer(min(_1761 ? 606783u : _1759, 999999u)).Load<uint>((min(((_1775 < _1774) ? 8u : _1775), 2147483584u) >> 2u) * 4));
                        float _1783 = mad(_1688, float(int((_1586 <= _1691) ? (_1691 - _1586) : _1691)), _1728);
                        precise float _1784 = _1744 * _1741;
                        bool _1786 = _1741 == 0.0f;
                        float _1788 = ((_1744 == 0.0f) || _1786) ? 0.0f : _1784;
                        precise float _1790 = _1745 * _1741;
                        float _1793 = ((_1745 == 0.0f) || _1786) ? 0.0f : _1790;
                        precise float _1794 = _1749 * _1638;
                        bool _1795 = _1749 == 0.0f;
                        bool _1796 = _1638 == 0.0f;
                        float _1798 = (_1795 || _1796) ? 0.0f : _1794;
                        precise float _1799 = _1783 * _1741;
                        float _1802 = ((_1783 == 0.0f) || _1786) ? 0.0f : _1799;
                        float _1803 = mad(_1688, float(int((_1586 <= _1698) ? (_1698 - _1586) : _1698)), _1737);
                        uint _1813 = asuint(asfloat(table_lists.Load<uint>((min((((_163 + 3136u) >> 5u) << 2u), 2147483584u) >> 2u) * 4)));
                        float4 _1818 = heap_Texture2D_float4(_1813).SampleLevel(_51, float2(_1788, _1793), 0.0f);
                        float _1820 = _1818.x;
                        float _1821 = _1818.y;
                        float _1822 = _1818.z;
                        float4 _1823 = heap_Texture2D_float4(_1813).SampleLevel(_51, float2(_1802, _1793), 0.0f);
                        precise float _1828 = _1803 * _1741;
                        float _1831 = ((_1803 == 0.0f) || _1786) ? 0.0f : _1828;
                        float4 _1832 = heap_Texture2D_float4(_1813).SampleLevel(_51, float2(_1788, _1831), 0.0f);
                        float4 _1837 = heap_Texture2D_float4(_1813).SampleLevel(_51, float2(_1802, _1831), 0.0f);
                        precise float _1842 = 1.0f - _1749;
                        precise float _1843 = _1669 * _1749;
                        bool _1844 = _1669 == 0.0f;
                        float _1846 = (_1844 || _1795) ? 0.0f : _1843;
                        precise float _1847 = _1842 * _1669;
                        bool _1848 = _1842 == 0.0f;
                        float _1850 = (_1848 || _1844) ? 0.0f : _1847;
                        precise float _1851 = _1842 * _1638;
                        float _1853 = (_1848 || _1796) ? 0.0f : _1851;
                        precise float _1854 = _1822 * _1850;
                        bool _1856 = _1850 == 0.0f;
                        precise float _1859 = _1821 * _1850;
                        precise float _1863 = _1820 * _1850;
                        float _1873 = mad(_1837.z, _1798, mad(_1832.z, _1846, mad(_1823.z, _1853, ((_1822 == 0.0f) || _1856) ? 0.0f : _1854)));
                        float _1875 = mad(_1837.y, _1798, mad(_1832.y, _1846, mad(_1823.y, _1853, ((_1821 == 0.0f) || _1856) ? 0.0f : _1859)));
                        float _1876 = mad(_1837.x, _1798, mad(_1832.x, _1846, mad(_1823.x, _1853, ((_1820 == 0.0f) || _1856) ? 0.0f : _1863)));
                        precise float _1877 = _1782 * _1873;
                        bool _1878 = _1782 == 0.0f;
                        precise float _1883 = _1782 * _1875;
                        precise float _1888 = _1782 * _1876;
                        _1893 = asuint((_1878 || (_1873 == 0.0f)) ? 0.0f : _1877);
                        _1894 = asuint((_1878 || (_1875 == 0.0f)) ? 0.0f : _1883);
                        _1895 = asuint((_1878 || (_1876 == 0.0f)) ? 0.0f : _1888);
                        _1896 = asuint(_1873);
                    }
                    float _1897 = asfloat(_1895);
                    precise float _1898 = _1897 * _1573;
                    bool _1900 = _1573 == 0.0f;
                    float _1904 = asfloat(_1894);
                    precise float _1905 = _1904 * _1573;
                    float _1910 = asfloat(_1893);
                    precise float _1911 = _1910 * _1573;
                    _1916 = asuint(((_1910 == 0.0f) || _1900) ? 0.0f : _1911);
                    _1917 = asuint(((_1904 == 0.0f) || _1900) ? 0.0f : _1905);
                    _1918 = asuint(((_1897 == 0.0f) || _1900) ? 0.0f : _1898);
                    _1919 = _1896;
                }
                else
                {
                    _1916 = 0u;
                    _1917 = 0u;
                    _1918 = 0u;
                    _1919 = 0u;
                }
                float _1920 = asfloat(_1918);
                float _1922 = asfloat(_1917);
                float _1924 = asfloat(_1916);
                float _1929 = asfloat(((0.0f == _1924) && ((0.0f == _1922) && (0.0f == _1920))) ? 0u : asuint(_1573));
                uint _2062;
                uint _2063;
                uint _2064;
                if (1.0f > _1929)
                {
                    float _1931 = abs(_787);
                    float _1932 = abs(_790);
                    float _1933 = abs(_785);
                    bool _1936 = (_1933 >= _1931) && (_1933 >= _1932);
                    bool _1937 = _1932 >= _1931;
                    precise float _1940 = (_1936 ? _785 : (_1937 ? _790 : _787)) * 2.0f;
                    bool _1941 = _790 < 0.0f;
                    precise float _1942 = (-0.0f) - _790;
                    precise float _1943 = (-0.0f) - _785;
                    precise float _1948 = 1.0f / abs(_1940);
                    bool _1949 = _785 < 0.0f;
                    bool _1950 = _787 < 0.0f;
                    precise float _1951 = (-0.0f) - _787;
                    precise float _1961 = 1.0f - _1929;
                    precise float _1962 = (_1936 ? (_1949 ? _1951 : _787) : (_1937 ? _787 : (_1950 ? _785 : _1943))) * _1948;
                    precise float _1963 = _1962 + 1.5f;
                    precise float _1964 = (_1936 ? _1942 : (_1937 ? (_1941 ? _1943 : _785) : _1942)) * _1948;
                    precise float _1965 = _1964 + 1.5f;
                    uint _1974 = asuint(asfloat(table_lists.Load<uint>((min((((_163 + 704u) >> 5u) << 2u), 2147483584u) >> 2u) * 4)));
                    bool _1976 = (_1974 >> 31u) != 0u;
                    uint _1989 = _1976 ? (_1974 << 4u) : asuint(asfloat(view_shifts.Load<uint>((min((min(_1974, 2097151u) << 2u), 2147483584u) >> 2u) * 4)));
                    uint _1990 = 8u + _1989;
                    float _1997 = asfloat(heap_ByteAddressBuffer(min(_1976 ? 606783u : _1974, 999999u)).Load<uint>((min(((_1990 < _1989) ? 8u : _1990), 2147483584u) >> 2u) * 4));
                    precise float _2011 = _1963 * 2.0f;
                    precise float _2012 = _2011 - 3.0f;
                    precise float _2013 = _1965 * 2.0f;
                    precise float _2014 = _2013 - 3.0f;
                    precise float _2015 = (-0.0f) - _2012;
                    precise float _2016 = (-0.0f) - _2014;
                    uint _2017 = uint(_1936 ? (_1949 ? 5.0f : 4.0f) : (_1937 ? (_1941 ? 3.0f : 2.0f) : float(_1950)));
                    bool _2018 = _2017 == 1u;
                    bool _2020 = _2017 == 2u;
                    bool _2022 = _2017 == 3u;
                    bool _2024 = _2017 == 4u;
                    bool _2026 = _2017 == 5u;
                    float4 _2038 = heap_TextureCube_float4(min(asuint(asfloat(table_lists.Load<uint>((min((((_163 + 4032u) >> 5u) << 2u), 2147483584u) >> 2u) * 4))), 999999u)).SampleLevel(_51, float3(_2026 ? _2015 : (_2024 ? _2012 : (_2022 ? _2012 : (_2020 ? _2012 : (_2018 ? (-1.0f) : 1.0f)))), _2026 ? _2016 : (_2024 ? _2016 : (_2022 ? (-1.0f) : (_2020 ? 1.0f : _2016))), _2026 ? (-1.0f) : (_2024 ? 1.0f : (_2022 ? _2016 : (_2020 ? _2014 : (_2018 ? _2012 : _2015))))), 0.0f);
                    float _2040 = _2038.x;
                    float _2041 = _2038.y;
                    float _2042 = _2038.z;
                    precise float _2043 = _2040 * _1961;
                    bool _2045 = _1961 == 0.0f;
                    precise float _2048 = _2041 * _1961;
                    precise float _2052 = _2042 * _1961;
                    _2062 = asuint(mad(_1997, ((_2042 == 0.0f) || _2045) ? 0.0f : _2052, _1924));
                    _2063 = asuint(mad(_1997, ((_2041 == 0.0f) || _2045) ? 0.0f : _2048, _1922));
                    _2064 = asuint(mad(_1997, ((_2040 == 0.0f) || _2045) ? 0.0f : _2043, _1920));
                }
                else
                {
                    _2062 = _1916;
                    _2063 = _1917;
                    _2064 = _1918;
                }
                float _2065 = asfloat(_1094);
                precise float _2066 = 1.0f - _2065;
                uint _2067 = 1824u + _1530;
                uint _2076 = 1832u + _1530;
                float _2084 = asfloat(heap_ByteAddressBuffer(_1518).Load<uint>((min(((_2076 < _1530) ? 1832u : _2076), 2147483584u) >> 2u) * 4));
                precise float _2085 = 1.0f / asfloat(heap_ByteAddressBuffer(_1518).Load<uint>((min(((_2067 < _1530) ? 1824u : _2067), 2147483584u) >> 2u) * 4));
                uint _2086 = asuint(_2085);
                uint _2090 = (_2086 >> 23u) & 255u;
                bool _2096 = _2090 == 255u;
                bool _2097 = (_2086 & 8388607u) == 0u;
                uint _2105 = _2096 ? 9u : ((_2090 == 0u) ? (_2097 ? 6u : 7u) : 8u);
                float _2120 = asfloat((((516u >> (((!_2097) && _2096) ? uint((_2086 & 4194304u) != 0u) : (((_2086 >> 31u) != 0u) ? (11u - _2105) : _2105))) & 1u) != 0u) ? (2147483647u & _2086) : _2086);
                precise float _2121 = _2120 * _1557;
                float _2127 = mad(clamp(((_2120 == 0.0f) || (_1557 == 0.0f)) ? 0.0f : _2121, 0.0f, 1.0f), _2066, _2065);
                float _2128 = asfloat(_2064);
                precise float _2129 = _2127 * _2128;
                bool _2130 = _2127 == 0.0f;
                float _2133 = (_2130 || (_2128 == 0.0f)) ? 0.0f : _2129;
                float _2134 = asfloat(_2063);
                precise float _2135 = _2127 * _2134;
                float _2138 = (_2130 || (_2134 == 0.0f)) ? 0.0f : _2135;
                float _2139 = asfloat(_2062);
                precise float _2140 = _2127 * _2139;
                float _2143 = (_2130 || (_2139 == 0.0f)) ? 0.0f : _2140;
                precise float _2144 = _2084 * _2133;
                bool _2145 = _2084 == 0.0f;
                precise float _2150 = _2084 * _2138;
                precise float _2155 = _2084 * _2143;
                _2160 = asuint((_2145 || (_2133 == 0.0f)) ? 0.0f : _2144);
                _2161 = asuint((_2145 || (_2138 == 0.0f)) ? 0.0f : _2150);
                _2162 = asuint((_2145 || (_2143 == 0.0f)) ? 0.0f : _2155);
                _2163 = _1919;
            }
            precise float _2164 = _799 * _799;
            precise float _2165 = 1.0f / _785;
            bool _2167 = 0.0f < _785;
            precise float _2169 = _1173 + _1173;
            uint _2170 = asuint(_2169);
            float _2175 = asfloat(_1046);
            precise float _2176 = _1126 + _2175;
            uint _2180 = min((_1140 + 2928u), 2147483584u) >> 2u;
            float4 _2193 = asfloat(uint4(heap_ByteAddressBuffer(_1138).Load<uint>((_2180) * 4), heap_ByteAddressBuffer(_1138).Load<uint>((_2180 + 1u) * 4), heap_ByteAddressBuffer(_1138).Load<uint>((_2180 + 2u) * 4), heap_ByteAddressBuffer(_1138).Load<uint>((_2180 + 3u) * 4)));
            precise float _2198 = _2176 - _802;
            float _2199 = asfloat((_2167 || _1176) ? asuint(_2165) : 0u);
            precise float _2200 = _2198 * _2199;
            float _2204 = ((_2198 == 0.0f) || (_2199 == 0.0f)) ? 0.0f : _2200;
            uint _2205 = asuint(_2204);
            float _2214 = (((953267991u | _2205) & 2147483647u) == 0u) ? asfloat(953267991u & _2205) : max(9.9999997473787516355514526367188e-05f, _2204);
            uint _2215 = asuint(_2214);
            float _2217 = clamp(mad(sqrt(mad(_802, _802, mad(_795, _795, _2164))), _2193.z, _2193.w), 0.0f, 1.0f);
            float _2219 = clamp(mad(_2169, _2193.x, _2193.y), 0.0f, 1.0f);
            precise float _2220 = _2217 * _2219;
            float _2224 = ((_2217 == 0.0f) || (_2219 == 0.0f)) ? 0.0f : _2220;
            uint _7047;
            uint _7048;
            uint _7049;
            uint _7050;
            uint _7051;
            uint _7052;
            uint _7053;
            uint _7054;
            if ((0.0f < _2224) || (0.0f > _2224))
            {
                bool _2228 = 0u == _724;
                uint _13323;
                uint _13327;
                uint _13331;
                uint _13335;
                uint _13339;
                uint _13343;
                uint _13347;
                uint _13351;
                if (_2228 ? _727 : (_1176 && _727))
                {
                    _13323 = 1065353216u;
                    _13327 = 0u;
                    _13331 = 1065353216u;
                    _13335 = 1065353216u;
                    _13339 = 0u;
                    _13343 = 0u;
                    _13347 = _796;
                    _13351 = _2163;
                }
                else
                {
                    bool _2232 = _2228 ? false : (_1176 ? false : _727);
                    float _2239 = _2232 ? mad(_2214, _787, _795) : _795;
                    bool _2241 = !_727;
                    uint _2243 = _2241 ? (_1176 ? _2215 : _2170) : (_2232 ? _2170 : 1065353216u);
                    precise float _2244 = _790 * _790;
                    precise float _2245 = _1157 + _1172;
                    float _2247 = mad(_785, _785, mad(_787, _787, _2244));
                    precise float _2248 = 4.0f * _2247;
                    float _2250 = (_2247 == 0.0f) ? 0.0f : _2248;
                    uint _2260 = asuint(asfloat(table_lists.Load<uint>((min((((_163 + 800u) >> 5u) << 2u), 2147483584u) >> 2u) * 4)));
                    bool _2262 = (_2260 >> 31u) != 0u;
                    uint _2263 = min((_2262 ? 606783u : _2260), 999999u);
                    uint _2275 = _2262 ? (_2260 << 4u) : asuint(asfloat(view_shifts.Load<uint>((min((min(_2260, 2097151u) << 2u), 2147483584u) >> 2u) * 4)));
                    uint _2276 = 600u + _2275;
                    float _2283 = asfloat(heap_ByteAddressBuffer(_2263).Load<uint>((min(((_2276 < _2275) ? 600u : _2276), 2147483584u) >> 2u) * 4));
                    uint _2284 = 604u + _2275;
                    float _2291 = asfloat(heap_ByteAddressBuffer(_2263).Load<uint>((min(((_2284 < _2275) ? 604u : _2284), 2147483584u) >> 2u) * 4));
                    precise float _2292 = _1180 - _2291;
                    precise float _2293 = _1179 - _2283;
                    precise float _2295 = _2292 * _790;
                    bool _2297 = _790 == 0.0f;
                    float _2300 = mad(_2293, _2293, mad(_2292, _2292, _1182));
                    precise float _2303 = (-0.0f) - _2245;
                    float _2304 = mad(_2303, _2245, _2300);
                    precise float _2306 = mad(_1181, _785, mad(_2293, _787, ((_2292 == 0.0f) || _2297) ? 0.0f : _2295)) * 2.0f;
                    precise float _2307 = _2250 * _2304;
                    bool _2308 = _2250 == 0.0f;
                    precise float _2312 = sqrt(_2300) - _1172;
                    precise float _2313 = (-0.0f) - ((_2308 || (_2304 == 0.0f)) ? 0.0f : _2307);
                    float _2314 = mad(_2306, _2306, _2313);
                    precise float _2315 = _2312 - _1157;
                    precise float _2317 = _2315 * _1159;
                    bool _2319 = _1159 == 0.0f;
                    bool _2324 = _2228 ? _2241 : (_1176 ? _2241 : true);
                    bool _2325 = (0.0f == _2247) ? false : _2324;
                    bool _2326 = (0.0f > _2314) ? false : _2325;
                    float _2328 = _2326 ? sqrt(_2314) : (-1.0f);
                    precise float _2329 = _2247 + _2247;
                    precise float _2331 = 1.0f / (_2326 ? _2329 : (-1.0f));
                    float _2332 = _2326 ? _2331 : _2314;
                    precise float _2333 = (-0.0f) - _2306;
                    precise float _2334 = _2333 - _2328;
                    float _2335 = _2326 ? _2334 : (-1.0f);
                    precise float _2336 = _2328 - _2306;
                    float _2337 = _2326 ? _2336 : _2292;
                    precise float _2338 = _2335 * _2332;
                    bool _2340 = _2332 == 0.0f;
                    float _2343 = _2326 ? (((_2335 == 0.0f) || _2340) ? 0.0f : _2338) : (-1.0f);
                    uint _2344 = asuint(_2343);
                    precise float _2345 = _2337 * _2332;
                    float _2349 = _2326 ? (((_2337 == 0.0f) || _2340) ? 0.0f : _2345) : (-1.0f);
                    uint _2350 = asuint(_2349);
                    bool _2351 = 0.0f < clamp(((_2315 == 0.0f) || _2319) ? 0.0f : _2317, 0.0f, 1.0f);
                    bool _2352 = _2351 && _2324;
                    uint _2354 = _2344 | _2350;
                    float _2359 = _2352 ? (((_2354 & 2147483647u) == 0u) ? asfloat(_2354) : min(_2343, _2349)) : _2337;
                    uint _2360 = asuint(_2359);
                    bool _2362 = _727 ? false : true;
                    bool _2364 = _2228 ? _2362 : (_1176 ? _2362 : true);
                    bool _2365 = _2351 && _2364;
                    uint _2368 = _2352 ? (((0.0f > _2359) && _2365) ? _2170 : _2360) : _2350;
                    bool _2370 = _2351 ? false : _2324;
                    uint _2382 = _2370 ? _2170 : _2368;
                    uint _2383 = _2365 ? _2243 : asuint(_2370 ? ((((_2344 | _2368) & 2147483647u) == 0u) ? asfloat(_2344 & _2368) : max(_2343, asfloat(_2368))) : asfloat(_2352 ? 0u : _2360));
                    float _2385 = asfloat(_2243);
                    uint _2387 = _2382 | _2243;
                    uint _2395 = _2383 | _2243;
                    float _2399 = ((_2395 & 2147483647u) == 0u) ? asfloat(_2395) : min(asfloat(_2383), _2385);
                    uint _2400 = asuint(_2399);
                    float _2402 = asfloat(_2365 ? asuint(((_2387 & 2147483647u) == 0u) ? asfloat(_2387) : min(asfloat(_2382), _2385)) : 0u);
                    bool _2403 = _2402 < _2399;
                    uint _13322;
                    uint _13326;
                    uint _13330;
                    uint _13334;
                    uint _13338;
                    uint _13342;
                    uint _13346;
                    uint _13350;
                    if (_2403 ? false : true)
                    {
                        _13322 = 1065353216u;
                        _13326 = 0u;
                        _13330 = 1065353216u;
                        _13334 = 1065353216u;
                        _13338 = 0u;
                        _13342 = 0u;
                        _13346 = asuint(_2239);
                        _13350 = _2163;
                    }
                    else
                    {
                        precise float _2405 = (_2232 ? mad(_2214, _790, _799) : _799) - _1125;
                        precise float _2406 = _2239 - _1124;
                        precise float _2407 = (_2232 ? mad(_2214, _785, _802) : _802) - _1126;
                        precise float _2408 = _1156.y + _1172;
                        precise float _2409 = _2405 - _2291;
                        precise float _2410 = _2406 - _2283;
                        precise float _2411 = _1172 + _2407;
                        precise float _2412 = _2409 * _2409;
                        precise float _2413 = _2409 * _790;
                        precise float _2421 = mad(_2411, _785, mad(_2410, _787, ((_2409 == 0.0f) || _2297) ? 0.0f : _2413)) * 2.0f;
                        precise float _2422 = (-0.0f) - _2408;
                        float _2423 = mad(_2422, _2408, mad(_2411, _2411, mad(_2410, _2410, _2412)));
                        precise float _2424 = _2250 * _2423;
                        precise float _2428 = (-0.0f) - ((_2308 || (_2423 == 0.0f)) ? 0.0f : _2424);
                        float _2429 = mad(_2421, _2421, _2428);
                        bool _2431 = (0.0f > _2429) ? false : _2325;
                        float _2433 = _2431 ? sqrt(_2429) : (-1.0f);
                        precise float _2435 = 1.0f / (_2431 ? _2329 : (-1.0f));
                        float _2436 = _2431 ? _2435 : _2429;
                        precise float _2437 = (-0.0f) - _2421;
                        precise float _2438 = _2437 - _2433;
                        float _2439 = _2431 ? _2438 : (-1.0f);
                        precise float _2440 = _2433 - _2421;
                        float _2441 = _2431 ? _2440 : (-1.0f);
                        precise float _2442 = _2439 * _2436;
                        bool _2444 = _2436 == 0.0f;
                        float _2447 = _2431 ? (((_2439 == 0.0f) || _2444) ? 0.0f : _2442) : (-1.0f);
                        uint _2448 = asuint(_2447);
                        precise float _2449 = _2441 * _2436;
                        float _2453 = _2431 ? (((_2441 == 0.0f) || _2444) ? 0.0f : _2449) : (-1.0f);
                        uint _2454 = asuint(_2453);
                        uint _2464 = asuint(asfloat(table_lists.Load<uint>((min((((_163 + 4096u) >> 5u) << 2u), 2147483584u) >> 2u) * 4)));
                        bool _2466 = (_2464 >> 31u) != 0u;
                        uint _2467 = min((_2466 ? 606783u : _2464), 999999u);
                        uint _2469 = _2466 ? (_2464 << 4u) : 0u;
                        uint _2474 = min((_2469 + 32u), 2147483584u) >> 2u;
                        float4 _2487 = asfloat(uint4(heap_ByteAddressBuffer(_2467).Load<uint>((_2474) * 4), heap_ByteAddressBuffer(_2467).Load<uint>((_2474 + 1u) * 4), heap_ByteAddressBuffer(_2467).Load<uint>((_2474 + 2u) * 4), heap_ByteAddressBuffer(_2467).Load<uint>((_2474 + 3u) * 4)));
                        float _2488 = _2487.x;
                        precise float _2492 = (-0.0f) - _2487.z;
                        float _2493 = mad(0.001000000047497451305389404296875f, _2405, _2492);
                        precise float _2495 = (-0.0f) - _2487.w;
                        precise float _2497 = (-0.0f) - _2487.y;
                        float _2498 = mad(0.001000000047497451305389404296875f, _2406, _2497);
                        precise float _2499 = _2493 * _2493;
                        precise float _2500 = _2488 + mad(0.001000000047497451305389404296875f, _2407, _2495);
                        precise float _2501 = _2493 * _790;
                        precise float _2509 = mad(_2500, _785, mad(_2498, _787, ((_2493 == 0.0f) || _2297) ? 0.0f : _2501)) * 2.0f;
                        precise float _2510 = (-0.0f) - _2488;
                        float _2511 = mad(_2510, _2488, mad(_2500, _2500, mad(_2498, _2498, _2499)));
                        precise float _2512 = _2250 * _2511;
                        precise float _2516 = (-0.0f) - ((_2308 || (_2511 == 0.0f)) ? 0.0f : _2512);
                        float _2517 = mad(_2509, _2509, _2516);
                        bool _2519 = (0.0f > _2517) ? false : _2325;
                        float _2521 = _2519 ? sqrt(_2517) : (-1.0f);
                        precise float _2523 = 1.0f / (_2519 ? _2329 : (-1.0f));
                        float _2524 = _2519 ? _2523 : _2517;
                        precise float _2525 = (-0.0f) - _2509;
                        precise float _2526 = _2525 - _2521;
                        float _2527 = _2519 ? _2526 : (-1.0f);
                        precise float _2528 = _2521 - _2509;
                        float _2529 = _2519 ? _2528 : (-1.0f);
                        precise float _2530 = _2527 * _2524;
                        bool _2532 = _2524 == 0.0f;
                        float _2535 = _2519 ? (((_2527 == 0.0f) || _2532) ? 0.0f : _2530) : (-1.0f);
                        precise float _2536 = _2529 * _2524;
                        float _2540 = _2519 ? (((_2529 == 0.0f) || _2532) ? 0.0f : _2536) : (-1.0f);
                        precise float _2541 = 1000.0f * _2535;
                        float _2544 = (_2535 == 0.0f) ? 0.0f : _2541;
                        uint _2545 = asuint(_2544);
                        precise float _2546 = 1000.0f * _2540;
                        float _2548 = (_2540 == 0.0f) ? 0.0f : _2546;
                        uint _2549 = asuint(_2548);
                        bool _2550 = 0.0f < _2544;
                        bool _2551 = 0.0f < _2548;
                        uint _2583;
                        uint _2584;
                        if (_2551 ? (_2550 ? false : true) : true)
                        {
                            _2583 = _2549;
                            _2584 = _2545;
                        }
                        else
                        {
                            uint _2554 = 56u + _591;
                            bool _2563 = asfloat(heap_ByteAddressBuffer(_578).Load<uint>((min(((_2554 < _591) ? 56u : _2554), 2147483584u) >> 2u) * 4)) < _2399;
                            bool _2564 = _2563 && _2324;
                            uint _2566 = _2400 | _2545;
                            float _2570 = ((_2566 & 2147483647u) == 0u) ? asfloat(_2566) : min(_2399, _2544);
                            uint _2573 = asuint(_2570) | _2549;
                            _2583 = asuint(_2564 ? (((_2573 & 2147483647u) == 0u) ? asfloat(_2573) : min(_2570, _2548)) : _2548);
                            _2584 = (_2563 ? false : _2324) ? 1u : (_2564 ? 0u : _2545);
                        }
                        bool _2588 = 0u != ((_2551 ? (_2550 ? false : _2324) : _2324) ? 1u : _2584);
                        bool _2589 = _2588 && _2324;
                        float _2598 = _2589 ? ((((_2448 | _2454) & 2147483647u) == 0u) ? asfloat(_2448 & _2454) : max(_2447, _2453)) : asfloat(_2583);
                        uint _2599 = asuint(_2598);
                        uint _2603 = _2400 | _2599;
                        bool _2610 = _2403 && _2364;
                        bool _2611 = _2588 && _2610;
                        uint _2615 = _2589 ? (((0.0f < _2447) ? _2611 : ((0.0f < _2453) && _2611)) ? asuint(_2589 ? (((_2603 & 2147483647u) == 0u) ? asfloat(_2603) : min(_2399, _2598)) : _2453) : 0u) : _2599;
                        uint _2618 = min((_2469 + 224u), 2147483584u) >> 2u;
                        float3 _2628 = asfloat(uint3(heap_ByteAddressBuffer(_2467).Load<uint>((_2618) * 4), heap_ByteAddressBuffer(_2467).Load<uint>((_2618 + 1u) * 4), heap_ByteAddressBuffer(_2467).Load<uint>((_2618 + 2u) * 4)));
                        float _2629 = _2628.x;
                        float _2630 = _2628.y;
                        float _2631 = _2628.z;
                        uint _2635 = min((_2469 + 176u), 2147483584u) >> 2u;
                        float4 _2646 = asfloat(uint4(_113, heap_ByteAddressBuffer(_2467).Load<uint>((_2635 + 1u) * 4), heap_ByteAddressBuffer(_2467).Load<uint>((_2635 + 2u) * 4), heap_ByteAddressBuffer(_2467).Load<uint>((_2635 + 3u) * 4)));
                        float _2648 = _2646.z;
                        float _2649 = _2646.w;
                        uint _2652 = min((_2469 + 192u), 2147483584u) >> 2u;
                        float2 _2659 = asfloat(uint2(heap_ByteAddressBuffer(_2467).Load<uint>((_2652) * 4), heap_ByteAddressBuffer(_2467).Load<uint>((_2652 + 1u) * 4)));
                        float _2660 = _2659.x;
                        float _2661 = rsqrt(_2247);
                        precise float _2662 = _2661 * _787;
                        bool _2663 = _2661 == 0.0f;
                        precise float _2667 = _2661 * _790;
                        float _2669 = (_2663 || _2297) ? 0.0f : _2667;
                        precise float _2670 = _2661 * _785;
                        uint _2677 = min((_1140 + 1168u), 2147483584u) >> 2u;
                        float3 _2687 = asfloat(uint3(heap_ByteAddressBuffer(_1138).Load<uint>((_2677) * 4), heap_ByteAddressBuffer(_1138).Load<uint>((_2677 + 1u) * 4), heap_ByteAddressBuffer(_1138).Load<uint>((_2677 + 2u) * 4)));
                        float _2689 = _2687.y;
                        float3 _2699 = asfloat(uint3(_113, _113, heap_ByteAddressBuffer(_1138).Load<uint>(((min((_1140 + 2048u), 2147483584u) >> 2u) + 2u) * 4)));
                        float _2700 = _2699.z;
                        precise float _2702 = _2629 * _2402;
                        bool _2703 = _2629 == 0.0f;
                        float _2707 = clamp((_2703 || (_2402 == 0.0f)) ? 0.0f : _2702, 0.0f, 1.0f);
                        precise float _2708 = _2648 - _2707;
                        precise float _2709 = _2649 * _2708;
                        bool _2710 = _2649 == 0.0f;
                        float _2713 = (_2710 || (_2708 == 0.0f)) ? 0.0f : _2709;
                        precise float _2714 = _2689 * _2669;
                        uint _2721 = asuint(_2700) | _2615;
                        float _2725 = ((_2721 & 2147483647u) == 0u) ? asfloat(_2721) : min(_2700, asfloat(_2615));
                        uint _2726 = asuint(_2725);
                        precise float _2728 = _2725 - _2402;
                        uint _2729 = asuint(_2728);
                        float _2730 = mad(_2687.z, (_2663 || (_785 == 0.0f)) ? 0.0f : _2670, mad(_2687.x, (_2663 || (_787 == 0.0f)) ? 0.0f : _2662, ((_2689 == 0.0f) || (_2669 == 0.0f)) ? 0.0f : _2714));
                        precise float _2732 = 0.004999999888241291046142578125f * _2728;
                        bool _2734 = _2728 == 0.0f;
                        float _2744 = (((1008981770u | _2729) & 2147483647u) == 0u) ? asfloat(1008981770u & _2729) : max(0.00999999977648258209228515625f, _2728);
                        float _2746 = min(_2730, -1.0f);
                        float _2753 = ((asuint(_2730) & 2147483647u) > 2139095040u) ? min(_2746, 1.0f) : max(_2746, min(max(_2730, -1.0f), 1.0f));
                        float _2754 = round(_2734 ? 0.0f : _2732);
                        uint _2755 = asuint(_2754);
                        precise float _2763 = 1.0f / ((((1065353216u | _2755) & 2147483647u) == 0u) ? asfloat(1065353216u & _2755) : max(1.0f, _2754));
                        precise float _2764 = _2728 * _2763;
                        float _2767 = (_2734 || (_2763 == 0.0f)) ? 0.0f : _2764;
                        uint _2768 = asuint(_2767);
                        float _2777 = (((897988541u | _2768) & 2147483647u) == 0u) ? asfloat(897988541u & _2768) : max(9.9999999747524270787835121154785e-07f, _2767);
                        uint _2780 = asuint(_2777) | asuint(_2744);
                        float _2784 = ((_2780 & 2147483647u) == 0u) ? asfloat(_2780) : min(_2777, _2744);
                        float _2785 = mad(0.5f, _2784, _2402);
                        uint _2788 = asuint(_2785) | _2726;
                        float _2792 = ((_2788 & 2147483647u) == 0u) ? asfloat(_2788) : min(_2785, _2725);
                        float _2793 = mad(_2792, _790, _2405);
                        float _2794 = mad(_2792, _787, _2406);
                        float _2795 = mad(_2792, _785, _2407);
                        precise float _2796 = _2793 - _2291;
                        precise float _2797 = _2794 - _2283;
                        precise float _2798 = _1172 + _2795;
                        precise float _2799 = _2796 * _2796;
                        float _2802 = sqrt(mad(_2798, _2798, mad(_2797, _2797, _2799)));
                        precise float _2803 = _2802 - _1172;
                        bool _2804 = _2648 > _2707;
                        bool _2805 = _2804 && _2324;
                        precise float _2806 = _2713 + _2707;
                        precise float _2808 = _2648 * _2707;
                        bool _2809 = _2648 == 0.0f;
                        float _2813 = _2805 ? ((_2809 || (_2707 == 0.0f)) ? 0.0f : _2808) : _2707;
                        precise float _2814 = 1.0f / (_2805 ? _2806 : _2713);
                        float _2815 = _2805 ? _2814 : _2713;
                        precise float _2816 = _2813 * _2815;
                        float _2821 = _2805 ? (((_2813 == 0.0f) || (_2815 == 0.0f)) ? 0.0f : _2816) : _2707;
                        bool _2822 = _2804 ? false : _2324;
                        precise float _2823 = 1.00000095367431640625f - _2821;
                        precise float _2826 = (-1.0f) + _2821;
                        float _2827 = _2822 ? _2826 : _2821;
                        precise float _2828 = (_2822 ? _2823 : _2797) - _2815;
                        precise float _2830 = 1.0f - _2648;
                        float _2831 = _2822 ? _2830 : _2797;
                        precise float _2832 = 1.0f / (_2822 ? _2828 : _2815);
                        precise float _2834 = _2827 * _2831;
                        float _2841 = _2822 ? mad(_2822 ? (((_2827 == 0.0f) || (_2831 == 0.0f)) ? 0.0f : _2834) : _2821, _2822 ? _2832 : _2815, 1.0f) : _2821;
                        precise float _2843 = 0.00025000001187436282634735107421875f * _2803;
                        precise float _2849 = log2(clamp((_2803 == 0.0f) ? 0.0f : _2843, 0.0f, 1.0f)) * 0.5f;
                        float _2857 = exp2(_2849);
                        uint _2866 = asuint(asfloat(table_lists.Load<uint>((min((((_163 + 896u) >> 5u) << 2u), 2147483584u) >> 2u) * 4)));
                        bool _2868 = (_2866 >> 31u) != 0u;
                        uint _2869 = min((_2868 ? 606783u : _2866), 999999u);
                        uint _2881 = _2868 ? (_2866 << 4u) : asuint(asfloat(view_shifts.Load<uint>((min((min(_2866, 2097151u) << 2u), 2147483584u) >> 2u) * 4)));
                        uint _2882 = 1756u + _2881;
                        float _2890 = asfloat(heap_ByteAddressBuffer(_2869).Load<uint>((min(((_2882 < _2881) ? 1756u : _2882), 2147483584u) >> 2u) * 4));
                        uint _2900 = asuint(asfloat(table_lists.Load<uint>((min((((_163 + 2208u) >> 5u) << 2u), 2147483584u) >> 2u) * 4)));
                        float4 _2906 = heap_Texture2D_float4(_2900).SampleLevel(_51, float2(_2857, 0.375f), 0.0f);
                        float _2908 = _2906.x;
                        float _2909 = _2906.y;
                        float _2910 = _2906.z;
                        float4 _2912 = heap_Texture2D_float4(_2900).SampleLevel(_51, float2(_2857, 0.125f), 0.0f);
                        float _2914 = _2912.x;
                        float _2915 = _2912.y;
                        float _2916 = _2912.z;
                        float4 _2918 = heap_Texture2D_float4(_2900).SampleLevel(_51, float2(_2857, 0.625f), 0.0f);
                        float _2920 = _2918.x;
                        float _2921 = _2918.y;
                        float _2922 = _2918.z;
                        precise float _2924 = _2646.y + (-1.0f);
                        uint _2929 = min((_1140 + 1152u), 2147483584u) >> 2u;
                        float2 _2936 = asfloat(uint2(heap_ByteAddressBuffer(_1138).Load<uint>((_2929) * 4), heap_ByteAddressBuffer(_1138).Load<uint>((_2929 + 1u) * 4)));
                        float _2937 = _2936.x;
                        float _2938 = _2936.y;
                        precise float _2939 = _2659.y - _2660;
                        uint _2941 = WaveReadLaneFirst(asuint(_2924));
                        uint _2942 = WaveReadLaneFirst(asuint(_2939));
                        float _2943 = asfloat(_2941);
                        float _2944 = mad(_2943, clamp(((asuint(_2841) & 2147483647u) == 0u) ? _2841 : max(_2841, _2841), 0.0f, 1.0f), 1.0f);
                        float _2945 = asfloat(_2942);
                        float _2946 = mad(_2945, clamp(mad(_2802, _2630, _2631), 0.0f, 1.0f), _2660);
                        precise float _2947 = _2946 * _2944;
                        float _2951 = ((_2946 == 0.0f) || (_2944 == 0.0f)) ? 0.0f : _2947;
                        precise float _2952 = _2910 * _2951;
                        bool _2954 = _2951 == 0.0f;
                        float _2956 = ((_2910 == 0.0f) || _2954) ? 0.0f : _2952;
                        uint _2957 = asuint(_2956);
                        precise float _2958 = _2909 * _2951;
                        float _2961 = ((_2909 == 0.0f) || _2954) ? 0.0f : _2958;
                        uint _2962 = asuint(_2961);
                        precise float _2963 = _2908 * _2951;
                        float _2966 = ((_2908 == 0.0f) || _2954) ? 0.0f : _2963;
                        uint _2967 = asuint(_2966);
                        precise float _2968 = _2916 * _2951;
                        float _2971 = ((_2916 == 0.0f) || _2954) ? 0.0f : _2968;
                        precise float _2972 = _2921 * _2951;
                        float _2975 = ((_2921 == 0.0f) || _2954) ? 0.0f : _2972;
                        uint _2976 = asuint(_2975);
                        float _2983 = (((_2967 | _2962) & 2147483647u) == 0u) ? asfloat(_2967 & _2962) : max(_2966, _2961);
                        uint _2985 = asuint(_2983);
                        float _2991 = (((_2985 | _2957) & 2147483647u) == 0u) ? asfloat(_2985 & _2957) : max(_2983, _2956);
                        precise float _2992 = _2922 * _2951;
                        float _2995 = ((_2922 == 0.0f) || _2954) ? 0.0f : _2992;
                        uint _2996 = asuint(_2995);
                        precise float _2997 = _2920 * _2951;
                        float _3000 = ((_2920 == 0.0f) || _2954) ? 0.0f : _2997;
                        uint _3001 = asuint(_3000);
                        precise float _3002 = _2915 * _2951;
                        float _3005 = ((_2915 == 0.0f) || _2954) ? 0.0f : _3002;
                        precise float _3007 = _2914 * _2951;
                        float _3010 = ((_2914 == 0.0f) || _2954) ? 0.0f : _3007;
                        precise float _3011 = _2937 * _2991;
                        bool _3012 = _2937 == 0.0f;
                        bool _3016 = _2890 > _2795;
                        uint _3178;
                        uint _3179;
                        uint _3180;
                        uint _3181;
                        uint _3182;
                        uint _3183;
                        uint _3184;
                        uint _3185;
                        if (_3016 ? false : true)
                        {
                            _3178 = _3001;
                            _3179 = _2996;
                            _3180 = _2976;
                            _3181 = 0u;
                            _3182 = 0u;
                            _3183 = 1065353216u;
                            _3184 = 0u;
                            _3185 = 0u;
                        }
                        else
                        {
                            uint _3021 = min((_1140 + 528u), 2147483584u) >> 2u;
                            float2 _3028 = asfloat(uint2(heap_ByteAddressBuffer(_1138).Load<uint>((_3021) * 4), heap_ByteAddressBuffer(_1138).Load<uint>((_3021 + 1u) * 4)));
                            uint _3034 = min((_1140 + 544u), 2147483584u) >> 2u;
                            float2 _3041 = asfloat(uint2(heap_ByteAddressBuffer(_1138).Load<uint>((_3034) * 4), heap_ByteAddressBuffer(_1138).Load<uint>((_3034 + 1u) * 4)));
                            precise float _3044 = 1.0f - _3041.y;
                            precise float _3046 = (-0.0f) - _3028.y;
                            float4 _3079 = heap_Texture2D_float4(min(asuint(asfloat(table_lists.Load<uint>((min((((_163 + 1984u) >> 5u) << 2u), 2147483584u) >> 2u) * 4))), 999999u)).SampleLevel(_52, float2(mad(_3028.x, _2794, _3041.x), mad(_3046, _2793, _3044)), 0.0f);
                            float _3083 = _3079.z;
                            precise float _3084 = 1.0000000116860974230803549289703e-07f + asfloat(uint4(_113, _113, _113, heap_ByteAddressBuffer(_1138).Load<uint>(((min((_1140 + 2672u), 2147483584u) >> 2u) + 3u) * 4))).w;
                            precise float _3086 = 1.0f / _3084;
                            precise float _3087 = _3079.x - _2795;
                            precise float _3088 = _3079.y - asfloat(heap_ByteAddressBuffer(_1138).Load<uint>((min((_1140 + 2864u), 2147483584u) >> 2u) * 4));
                            precise float _3089 = _3087 * _3086;
                            float _3094 = clamp(((_3087 == 0.0f) || (_3086 == 0.0f)) ? 0.0f : _3089, 0.0f, 1.0f);
                            precise float _3096 = _3094 * _3083;
                            float _3100 = ((_3094 == 0.0f) || (_3083 == 0.0f)) ? 0.0f : _3096;
                            uint _3103 = ((_2795 < _3088) && (_3016 && _2610)) ? 0u : 1065353216u;
                            uint _13420;
                            uint _13421;
                            uint _13422;
                            uint _13423;
                            uint _13424;
                            uint _13425;
                            uint _13426;
                            uint _13427;
                            if ((0.0f < _3100) ? false : true)
                            {
                                _13420 = _3001;
                                _13421 = _2996;
                                _13422 = _2976;
                                _13423 = 0u;
                                _13424 = 0u;
                                _13425 = _3103;
                                _13426 = 0u;
                                _13427 = 0u;
                            }
                            else
                            {
                                uint _3109 = min((_1140 + 816u), 2147483584u) >> 2u;
                                float3 _3119 = asfloat(uint3(heap_ByteAddressBuffer(_1138).Load<uint>((_3109) * 4), heap_ByteAddressBuffer(_1138).Load<uint>((_3109 + 1u) * 4), heap_ByteAddressBuffer(_1138).Load<uint>((_3109 + 2u) * 4)));
                                float _3120 = _3119.x;
                                float _3121 = _3119.y;
                                float _3122 = _3119.z;
                                uint _3126 = min((_1140 + 912u), 2147483584u) >> 2u;
                                float3 _3136 = asfloat(uint3(heap_ByteAddressBuffer(_1138).Load<uint>((_3126) * 4), heap_ByteAddressBuffer(_1138).Load<uint>((_3126 + 1u) * 4), heap_ByteAddressBuffer(_1138).Load<uint>((_3126 + 2u) * 4)));
                                precise float _3140 = _3120 * _3100;
                                bool _3142 = _3100 == 0.0f;
                                float _3144 = ((_3120 == 0.0f) || _3142) ? 0.0f : _3140;
                                uint _3145 = asuint(_3144);
                                precise float _3146 = _3121 * _3100;
                                float _3149 = ((_3121 == 0.0f) || _3142) ? 0.0f : _3146;
                                uint _3150 = asuint(_3149);
                                precise float _3151 = _3122 * _3100;
                                float _3154 = ((_3122 == 0.0f) || _3142) ? 0.0f : _3151;
                                uint _3155 = asuint(_3154);
                                float _3168 = (((_3145 | _3150) & 2147483647u) == 0u) ? asfloat(_3145 & _3150) : max(_3144, _3149);
                                uint _3170 = asuint(_3168);
                                _13420 = asuint(mad(_3136.x, _3100, _3000));
                                _13421 = asuint(mad(_3136.z, _3100, _2995));
                                _13422 = asuint(mad(_3136.y, _3100, _2975));
                                _13423 = _3145;
                                _13424 = _3150;
                                _13425 = _3103;
                                _13426 = _3155;
                                _13427 = asuint((((_3170 | _3155) & 2147483647u) == 0u) ? asfloat(_3170 & _3155) : max(_3168, _3154));
                            }
                            _3178 = _13420;
                            _3179 = _13421;
                            _3180 = _13422;
                            _3181 = _13423;
                            _3182 = _13424;
                            _3183 = _13425;
                            _3184 = _13426;
                            _3185 = _13427;
                        }
                        precise float _3186 = 1.0f / _1157;
                        precise float _3187 = (-0.0f) - _2803;
                        precise float _3188 = _3187 * _3186;
                        bool _3190 = _3186 == 0.0f;
                        precise float _3193 = (((_3187 == 0.0f) || _3190) ? 0.0f : _3188) + 1.0f;
                        float _3194 = clamp(_3193, 0.0f, 1.0f);
                        uint _3197 = min((_1140 + 800u), 2147483584u) >> 2u;
                        float3 _3207 = asfloat(uint3(heap_ByteAddressBuffer(_1138).Load<uint>((_3197) * 4), heap_ByteAddressBuffer(_1138).Load<uint>((_3197 + 1u) * 4), heap_ByteAddressBuffer(_1138).Load<uint>((_3197 + 2u) * 4)));
                        float _3208 = _3207.x;
                        float _3209 = _3207.y;
                        float _3210 = _3207.z;
                        uint _3214 = min((_1140 + 2112u), 2147483584u) >> 2u;
                        float4 _3222 = asfloat(uint4(_113, _113, heap_ByteAddressBuffer(_1138).Load<uint>((_3214 + 2u) * 4), heap_ByteAddressBuffer(_1138).Load<uint>((_3214 + 3u) * 4)));
                        float _3223 = _3222.z;
                        float _3224 = _3222.w;
                        float _3231 = asfloat(heap_ByteAddressBuffer(_1138).Load<uint>((min((_1140 + 1008u), 2147483584u) >> 2u) * 4));
                        uint _3235 = min((_1140 + 1056u), 2147483584u) >> 2u;
                        float3 _3245 = asfloat(uint3(heap_ByteAddressBuffer(_1138).Load<uint>((_3235) * 4), heap_ByteAddressBuffer(_1138).Load<uint>((_3235 + 1u) * 4), heap_ByteAddressBuffer(_1138).Load<uint>((_3235 + 2u) * 4)));
                        float _3246 = _3245.x;
                        float _3247 = _3245.y;
                        float _3248 = _3245.z;
                        uint _3252 = min((_1140 + 1072u), 2147483584u) >> 2u;
                        float3 _3262 = asfloat(uint3(heap_ByteAddressBuffer(_1138).Load<uint>((_3252) * 4), heap_ByteAddressBuffer(_1138).Load<uint>((_3252 + 1u) * 4), heap_ByteAddressBuffer(_1138).Load<uint>((_3252 + 2u) * 4)));
                        float _3263 = _3262.x;
                        float _3264 = _3262.y;
                        float _3265 = _3262.z;
                        uint _3268 = min((_1140 + 896u), 2147483584u) >> 2u;
                        float3 _3278 = asfloat(uint3(heap_ByteAddressBuffer(_1138).Load<uint>((_3268) * 4), heap_ByteAddressBuffer(_1138).Load<uint>((_3268 + 1u) * 4), heap_ByteAddressBuffer(_1138).Load<uint>((_3268 + 2u) * 4)));
                        float _3279 = _3278.x;
                        float _3280 = _3278.y;
                        float _3281 = _3278.z;
                        uint _3295 = asuint(asfloat(table_lists.Load<uint>((min((((_163 + 2176u) >> 5u) << 2u), 2147483584u) >> 2u) * 4)));
                        float4 _3300 = heap_Texture2D_float4(_3295).SampleLevel(_53, float2(mad(mad(_3223, _3194, _2794), _3231, 0.5f), mad(mad(_3224, _3194, _2793), _3231, 0.5f)), 0.0f);
                        float _3302 = _3300.x;
                        precise float _3303 = _2803 - _3246;
                        precise float _3304 = _2803 - _3263;
                        precise float _3305 = (-0.0f) - _3303;
                        precise float _3306 = _3305 * _3247;
                        bool _3308 = _3247 == 0.0f;
                        precise float _3311 = (((_3305 == 0.0f) || _3308) ? 0.0f : _3306) + 1.0f;
                        float _3312 = clamp(_3311, 0.0f, 1.0f);
                        precise float _3313 = (-0.0f) - _3304;
                        precise float _3314 = _3313 * _3264;
                        bool _3316 = _3264 == 0.0f;
                        precise float _3319 = (((_3313 == 0.0f) || _3316) ? 0.0f : _3314) + 1.0f;
                        float _3320 = clamp(_3319, 0.0f, 1.0f);
                        precise float _3321 = _3312 * _3312;
                        precise float _3322 = _3321 * _3312;
                        float _3326 = ((_3321 == 0.0f) || (_3312 == 0.0f)) ? 0.0f : _3322;
                        precise float _3327 = _3320 * _3320;
                        precise float _3328 = _3248 * _3326;
                        bool _3329 = _3248 == 0.0f;
                        precise float _3333 = _3327 * _3320;
                        float _3338 = mad(_3265, ((_3327 == 0.0f) || (_3320 == 0.0f)) ? 0.0f : _3333, (_3329 || (_3326 == 0.0f)) ? 0.0f : _3328);
                        precise float _3339 = _3208 * _3338;
                        bool _3340 = _3208 == 0.0f;
                        bool _3341 = _3338 == 0.0f;
                        float _3343 = (_3340 || _3341) ? 0.0f : _3339;
                        uint _3344 = asuint(_3343);
                        precise float _3345 = _3209 * _3338;
                        bool _3346 = _3209 == 0.0f;
                        float _3348 = (_3346 || _3341) ? 0.0f : _3345;
                        uint _3349 = asuint(_3348);
                        precise float _3350 = _3210 * _3338;
                        bool _3351 = _3210 == 0.0f;
                        float _3353 = (_3351 || _3341) ? 0.0f : _3350;
                        uint _3354 = asuint(_3353);
                        float _3369 = (((_3344 | _3349) & 2147483647u) == 0u) ? asfloat(_3344 & _3349) : max(_3343, _3348);
                        uint _3371 = asuint(_3369);
                        precise float _3383 = ((((_3371 | _3354) & 2147483647u) == 0u) ? asfloat(_3371 & _3354) : max(_3369, _3353)) + asfloat(_3185);
                        uint _3435;
                        if (((0.0f < _3302) || (0.0f > _3302)) ? false : true)
                        {
                            _3435 = 0u;
                        }
                        else
                        {
                            precise float _3388 = _2803 - _1157;
                            precise float _3389 = _3388 * _1159;
                            float4 _3412 = asfloat(uint4(_113, _113, _113, heap_ByteAddressBuffer(_1138).Load<uint>(((min((_1140 + 2704u), 2147483584u) >> 2u) + 3u) * 4)));
                            float _3413 = _3412.w;
                            precise float _3414 = (-0.0500000007450580596923828125f) + asfloat(uint4(_113, _113, _113, heap_ByteAddressBuffer(_1138).Load<uint>(((min((_1140 + 2096u), 2147483584u) >> 2u) + 3u) * 4))).w;
                            precise float _3416 = clamp(((_3388 == 0.0f) || _2319) ? 0.0f : _3389, 0.0f, 1.0f) - _3414;
                            precise float _3417 = (-0.0f) - _3416;
                            precise float _3418 = 20.0f * _3417;
                            precise float _3422 = ((_3417 == 0.0f) ? 0.0f : _3418) + 1.0f;
                            float _3423 = clamp(_3422, 0.0f, 1.0f);
                            precise float _3424 = _3423 * _3302;
                            float _3428 = ((_3423 == 0.0f) || (_3302 == 0.0f)) ? 0.0f : _3424;
                            precise float _3429 = _3413 * _3428;
                            _3435 = asuint(((_3413 == 0.0f) || (_3428 == 0.0f)) ? 0.0f : _3429);
                        }
                        precise float _3436 = _1124 + _2794;
                        precise float _3437 = _1125 + _2793;
                        precise float _3438 = _1126 + _2795;
                        uint _3448 = asuint(asfloat(table_lists.Load<uint>((min((((_163 + 4160u) >> 5u) << 2u), 2147483584u) >> 2u) * 4)));
                        bool _3450 = (_3448 >> 31u) != 0u;
                        uint _3451 = min((_3450 ? 606783u : _3448), 999999u);
                        uint _3453 = _3450 ? (_3448 << 4u) : 0u;
                        uint _3459 = min((_3453 + 23072u), 2147483584u) >> 2u;
                        float2 _3466 = asfloat(uint2(heap_ByteAddressBuffer(_3451).Load<uint>((_3459) * 4), heap_ByteAddressBuffer(_3451).Load<uint>((_3459 + 1u) * 4)));
                        float _3467 = _3466.x;
                        float _3468 = _3466.y;
                        uint _3472 = min((_1140 + 832u), 2147483584u) >> 2u;
                        float3 _3482 = asfloat(uint3(heap_ByteAddressBuffer(_1138).Load<uint>((_3472) * 4), heap_ByteAddressBuffer(_1138).Load<uint>((_3472 + 1u) * 4), heap_ByteAddressBuffer(_1138).Load<uint>((_3472 + 2u) * 4)));
                        float _3483 = _3482.x;
                        float _3484 = _3482.y;
                        float _3485 = _3482.z;
                        uint _3489 = min((_1140 + 928u), 2147483584u) >> 2u;
                        float3 _3499 = asfloat(uint3(heap_ByteAddressBuffer(_1138).Load<uint>((_3489) * 4), heap_ByteAddressBuffer(_1138).Load<uint>((_3489 + 1u) * 4), heap_ByteAddressBuffer(_1138).Load<uint>((_3489 + 2u) * 4)));
                        float _3500 = _3499.x;
                        float _3501 = _3499.y;
                        float _3502 = _3499.z;
                        precise float _3503 = _3468 * 0.5f;
                        float _3507 = asfloat(_3435);
                        precise float _3508 = _3483 * _3507;
                        bool _3509 = _3483 == 0.0f;
                        bool _3510 = _3507 == 0.0f;
                        float _3512 = (_3509 || _3510) ? 0.0f : _3508;
                        uint _3513 = asuint(_3512);
                        precise float _3514 = _3484 * _3507;
                        bool _3515 = _3484 == 0.0f;
                        float _3517 = (_3515 || _3510) ? 0.0f : _3514;
                        uint _3518 = asuint(_3517);
                        precise float _3519 = _3485 * _3507;
                        bool _3520 = _3485 == 0.0f;
                        float _3522 = (_3520 || _3510) ? 0.0f : _3519;
                        uint _3523 = asuint(_3522);
                        uint _3525 = asuint(mad(_3483, _3507, mad(_3208, _3338, asfloat(_3181))));
                        uint _3526 = WaveReadLaneFirst(asuint((_3468 == 0.0f) ? 0.0f : _3503));
                        uint _3528 = asuint(mad(_3484, _3507, mad(_3209, _3338, asfloat(_3182))));
                        uint _3530 = asuint(mad(_3485, _3507, mad(_3210, _3338, asfloat(_3184))));
                        float _3537 = (((_3513 | _3518) & 2147483647u) == 0u) ? asfloat(_3513 & _3518) : max(_3512, _3517);
                        uint _3539 = asuint(_3537);
                        uint _3547 = asuint(mad(_3500, _3507, mad(_3279, _3338, asfloat(_3178))));
                        precise float _3549 = 1.0f / asfloat(_3526);
                        uint _3551 = asuint(mad(_3501, _3507, mad(_3280, _3338, asfloat(_3180))));
                        uint _3553 = asuint(mad(_3502, _3507, mad(_3281, _3338, asfloat(_3179))));
                        precise float _3554 = _3383 + ((((_3539 | _3523) & 2147483647u) == 0u) ? asfloat(_3539 & _3523) : max(_3537, _3522));
                        precise float _3555 = _3554 + _2991;
                        uint _3556 = asuint(_3555);
                        uint _3558 = asuint(mad(_2938, _3554, (_3012 || (_2991 == 0.0f)) ? 0.0f : _3011));
                        precise float _3559 = _3437 * _3549;
                        bool _3561 = _3549 == 0.0f;
                        precise float _3564 = _3436 * _3549;
                        bool _3565 = _3436 == 0.0f;
                        precise float _3568 = _3438 * _3549;
                        float _3573 = clamp(mad(((_3437 == 0.0f) || _3561) ? 0.0f : _3559, 0.5f, 0.5f), 0.0f, 1.0f);
                        float _3575 = clamp(mad((_3565 || _3561) ? 0.0f : _3564, 0.5f, 0.5f), 0.0f, 1.0f);
                        float _3577 = clamp(mad(((_3438 == 0.0f) || _3561) ? 0.0f : _3568, 0.5f, 0.5f), 0.0f, 1.0f);
                        uint _4162;
                        uint _4163;
                        uint _4164;
                        uint _4165;
                        uint _4166;
                        uint _4167;
                        uint _4168;
                        uint _4169;
                        uint _4170;
                        uint _4171;
                        uint _4172;
                        uint _4173;
                        uint _4174;
                        bool _13226;
                        bool _13445;
                        if ((0.0f < _3577) ? ((0.0f < _3575) ? ((0.0f < _3573) ? false : true) : true) : true)
                        {
                            _4162 = _3547;
                            _4163 = _3553;
                            _4164 = _3551;
                            _4165 = _2957;
                            _4166 = _2962;
                            _4167 = _2967;
                            _4168 = _3525;
                            _4169 = _3528;
                            _4170 = _3530;
                            _4171 = _3558;
                            _4172 = _3556;
                            _4173 = 0u;
                            _4174 = _3556;
                            _13445 = false;
                            _13226 = true;
                        }
                        else
                        {
                            uint _13395;
                            uint _13397;
                            uint _13399;
                            uint _13401;
                            uint _13403;
                            uint _13405;
                            uint _13407;
                            uint _13409;
                            uint _13411;
                            uint _13413;
                            uint _13415;
                            uint _13417;
                            uint _13419;
                            bool _13444;
                            bool _13452;
                            if ((1.0f > _3577) ? ((1.0f > _3573) ? ((1.0f > _3575) ? false : true) : true) : true)
                            {
                                _13395 = _3547;
                                _13397 = _3553;
                                _13399 = _3551;
                                _13401 = _2957;
                                _13403 = _2962;
                                _13405 = _2967;
                                _13407 = _3525;
                                _13409 = _3528;
                                _13411 = _3530;
                                _13413 = _3558;
                                _13415 = _3556;
                                _13417 = 0u;
                                _13419 = _3556;
                                _13444 = false;
                                _13452 = true;
                            }
                            else
                            {
                                precise float _3590 = _3467 * _3575;
                                bool _3591 = _3467 == 0.0f;
                                precise float _3595 = _3467 * _3573;
                                precise float _3599 = _3467 * _3577;
                                precise float _3603 = _3467 + (-1.0f);
                                uint _3604 = asuint(_3603);
                                float _3608 = float(uint((_3591 || (_3575 == 0.0f)) ? 0.0f : _3590));
                                float _3610 = float(uint((_3591 || (_3573 == 0.0f)) ? 0.0f : _3595));
                                float _3612 = float(uint((_3591 || (_3577 == 0.0f)) ? 0.0f : _3599));
                                uint _3615 = _3604 | asuint(_3608);
                                uint _3621 = _3604 | asuint(_3610);
                                uint _3627 = _3604 | asuint(_3612);
                                precise float _3632 = (((_3627 & 2147483647u) == 0u) ? asfloat(_3627) : min(_3603, _3612)) * 2.0f;
                                uint _3633 = uint(((_3615 & 2147483647u) == 0u) ? asfloat(_3615) : min(_3603, _3608));
                                uint _3634 = uint(((_3621 & 2147483647u) == 0u) ? asfloat(_3621) : min(_3603, _3610));
                                uint _3635 = uint(_3632);
                                uint _3639;
                                uint _3641;
                                uint _3643;
                                uint _3645;
                                uint _3647;
                                uint _3649;
                                uint _3651;
                                uint _3653;
                                uint _3655;
                                uint _3657;
                                uint _3659;
                                uint _3661;
                                uint _3663;
                                bool _13228;
                                uint _13240;
                                uint _13242;
                                uint _13244;
                                uint _13246;
                                uint _13248;
                                uint _13250;
                                uint _13252;
                                uint _13254;
                                uint _13256;
                                uint _13258;
                                uint _13260;
                                uint _13262;
                                uint _13264;
                                bool _13443;
                                uint _3636 = 0u;
                                uint _3638 = _3547;
                                uint _3640 = _3553;
                                uint _3642 = _3551;
                                uint _3644 = _2957;
                                uint _3646 = _2962;
                                uint _3648 = _2967;
                                uint _3650 = _3525;
                                uint _3652 = _3528;
                                uint _3654 = _3530;
                                uint _3656 = _3558;
                                uint _3658 = _3556;
                                uint _3660 = 0u;
                                uint _3662 = _3556;
                                uint _3682;
                                bool _3683;
                                for (;;)
                                {
                                    _3682 = WaveActiveBitOr(asuint(heap_Texture3D_float4(min(asuint(asfloat(table_lists.Load<uint>((min((((_163 + 2944u) >> 5u) << 2u), 2147483584u) >> 2u) * 4))), 999999u)).Load(int4(uint3(_3633, _3634, _3636 + _3635), 0u)).x));
                                    _3683 = _3682 == 0u;
                                    if (_3683)
                                    {
                                        _3639 = _3638;
                                        _3641 = _3640;
                                        _3643 = _3642;
                                        _3645 = _3644;
                                        _3647 = _3646;
                                        _3649 = _3648;
                                        _3651 = _3650;
                                        _3653 = _3652;
                                        _3655 = _3654;
                                        _3657 = _3656;
                                        _3659 = _3658;
                                        _3661 = _3660;
                                        _3663 = _3662;
                                    }
                                    else
                                    {
                                        uint _3684 = _3636 << 5u;
                                        uint _3688;
                                        uint _3690;
                                        uint _3692;
                                        uint _3706;
                                        uint _3708;
                                        uint _3710;
                                        uint _3712;
                                        uint _3714;
                                        uint _3694;
                                        uint _3696;
                                        uint _3698;
                                        uint _3700;
                                        uint _3702;
                                        uint _3704;
                                        bool _13230;
                                        bool _13442;
                                        uint _3685 = 0u;
                                        uint _3687 = _3638;
                                        uint _3689 = _3640;
                                        uint _3691 = _3642;
                                        uint _3693 = _3644;
                                        uint _3695 = _3646;
                                        uint _3697 = _3648;
                                        uint _3699 = _3650;
                                        uint _3701 = _3652;
                                        uint _3703 = _3654;
                                        uint _3705 = _3656;
                                        uint _3707 = _3658;
                                        uint _3709 = _3660;
                                        uint _3711 = _3662;
                                        uint _3713 = _3682;
                                        uint _3715;
                                        uint _3719;
                                        float _3734;
                                        float _3735;
                                        float _3736;
                                        uint _3773;
                                        uint _3782;
                                        uint _3791;
                                        uint _3928;
                                        bool _3946;
                                        float _3952;
                                        float _3960;
                                        float _3967;
                                        for (;;)
                                        {
                                            _3715 = WaveReadLaneFirst(_3713);
                                            uint _3716 = firstbitlow(_3715);
                                            uint _3717 = _3716 + _3684;
                                            _3719 = _3717 * 9u;
                                            float4 _3733 = heap_Buffer_float4(min(asuint(asfloat(table_lists.Load<uint>((min((((_163 + 544u) >> 5u) << 2u), 2147483584u) >> 2u) * 4))), 999999u)).Load(min(((_3717 << 1u) | 1u), 134217727u));
                                            _3734 = _3733.x;
                                            _3735 = _3733.y;
                                            _3736 = _3733.z;
                                            uint _3739 = (_3719 + 1443u) << 4u;
                                            _3773 = asuint(asfloat(heap_ByteAddressBuffer(_3451).Load<uint>((min((_3453 + ((_3739 + 16u) & 4294967292u)), 2147483584u) >> 2u) * 4)));
                                            _3782 = asuint(asfloat(heap_ByteAddressBuffer(_3451).Load<uint>((min((_3453 + ((_3739 + 24u) & 4294967292u)), 2147483584u) >> 2u) * 4)));
                                            _3791 = asuint(asfloat(heap_ByteAddressBuffer(_3451).Load<uint>((min((_3453 + ((_3739 + 28u) & 4294967292u)), 2147483584u) >> 2u) * 4)));
                                            uint _3792 = (_3719 + 1448u) << 4u;
                                            float _3799 = asfloat(heap_ByteAddressBuffer(_3451).Load<uint>((min((_3453 + (_3792 & 4294967292u)), 2147483584u) >> 2u) * 4));
                                            float _3807 = asfloat(heap_ByteAddressBuffer(_3451).Load<uint>((min((_3453 + ((_3792 + 4u) & 4294967292u)), 2147483584u) >> 2u) * 4));
                                            float _3815 = asfloat(heap_ByteAddressBuffer(_3451).Load<uint>((min((_3453 + ((_3792 + 8u) & 4294967292u)), 2147483584u) >> 2u) * 4));
                                            float _3888 = asfloat(heap_ByteAddressBuffer(_3451).Load<uint>((min((_3453 + ((_3792 + 56u) & 4294967292u)), 2147483584u) >> 2u) * 4));
                                            precise float _3899 = _3436 - asfloat(heap_ByteAddressBuffer(_3451).Load<uint>((min((_3453 + (_3739 & 4294967292u)), 2147483584u) >> 2u) * 4));
                                            precise float _3900 = _3437 - asfloat(heap_ByteAddressBuffer(_3451).Load<uint>((min((_3453 + ((_3739 + 4u) & 4294967292u)), 2147483584u) >> 2u) * 4));
                                            precise float _3901 = _3438 - asfloat(heap_ByteAddressBuffer(_3451).Load<uint>((min((_3453 + ((_3739 + 8u) & 4294967292u)), 2147483584u) >> 2u) * 4));
                                            precise float _3905 = _3815 * _3899;
                                            bool _3907 = _3899 == 0.0f;
                                            precise float _3910 = _3807 * _3899;
                                            precise float _3914 = _3799 * _3899;
                                            uint _3923 = WaveReadLaneFirst(((_3888 < 0.0f) || (_3888 > 0.0f)) ? asuint(_3888) : 953267991u);
                                            float _3924 = mad(asfloat(heap_ByteAddressBuffer(_3451).Load<uint>((min((_3453 + ((_3792 + 40u) & 4294967292u)), 2147483584u) >> 2u) * 4)), _3901, mad(asfloat(heap_ByteAddressBuffer(_3451).Load<uint>((min((_3453 + ((_3792 + 24u) & 4294967292u)), 2147483584u) >> 2u) * 4)), _3900, ((_3815 == 0.0f) || _3907) ? 0.0f : _3905));
                                            float _3925 = mad(asfloat(heap_ByteAddressBuffer(_3451).Load<uint>((min((_3453 + ((_3792 + 36u) & 4294967292u)), 2147483584u) >> 2u) * 4)), _3901, mad(asfloat(heap_ByteAddressBuffer(_3451).Load<uint>((min((_3453 + ((_3792 + 20u) & 4294967292u)), 2147483584u) >> 2u) * 4)), _3900, ((_3807 == 0.0f) || _3907) ? 0.0f : _3910));
                                            float _3926 = mad(asfloat(heap_ByteAddressBuffer(_3451).Load<uint>((min((_3453 + ((_3792 + 32u) & 4294967292u)), 2147483584u) >> 2u) * 4)), _3901, mad(asfloat(heap_ByteAddressBuffer(_3451).Load<uint>((min((_3453 + ((_3792 + 16u) & 4294967292u)), 2147483584u) >> 2u) * 4)), _3900, ((_3799 == 0.0f) || _3907) ? 0.0f : _3914));
                                            _3928 = 1u << ((_3716 & 31u) & 31u);
                                            float _3929 = asfloat(_3923);
                                            precise float _3930 = _3929 + _3929;
                                            precise float _3933 = (-0.0f) - _3888;
                                            float _3934 = mad(_3933, _3925, mad(asfloat(heap_ByteAddressBuffer(_3451).Load<uint>((min((_3453 + ((_3792 + 52u) & 4294967292u)), 2147483584u) >> 2u) * 4)), _3924, 1.0f));
                                            precise float _3935 = 4.0f * _3925;
                                            precise float _3938 = _3934 * _3934;
                                            precise float _3943 = 1.0f / asfloat(WaveReadLaneFirst(asuint(_3930)));
                                            _3946 = ((_3791 >> 2u) & 1u) != 1u;
                                            precise float _3947 = sqrt(mad(_3929, (_3925 == 0.0f) ? 0.0f : _3935, _3938)) - _3934;
                                            precise float _3948 = _3947 * _3943;
                                            _3952 = ((_3947 == 0.0f) || (_3943 == 0.0f)) ? 0.0f : _3948;
                                            precise float _3955 = 1.0f / mad(_3952, _3888, 1.0f);
                                            precise float _3956 = _3924 * _3955;
                                            _3960 = ((_3924 == 0.0f) || (_3955 == 0.0f)) ? 0.0f : _3956;
                                            precise float _3962 = 1.0f / mad(asfloat(heap_ByteAddressBuffer(_3451).Load<uint>((min((_3453 + ((_3792 + 48u) & 4294967292u)), 2147483584u) >> 2u) * 4)), _3960, mad(_3952, asfloat(heap_ByteAddressBuffer(_3451).Load<uint>((min((_3453 + ((_3792 + 60u) & 4294967292u)), 2147483584u) >> 2u) * 4)), 1.0f));
                                            precise float _3963 = _3926 * _3962;
                                            _3967 = ((_3926 == 0.0f) || (_3962 == 0.0f)) ? 0.0f : _3963;
                                            uint _3983;
                                            uint _3984;
                                            uint _3985;
                                            if (_3946)
                                            {
                                                precise float _3977 = _3952 * _3952;
                                                uint _3982 = (1.0f > sqrt(mad(_3967, _3967, mad(_3960, _3960, _3977)))) ? 1065353216u : 0u;
                                                _3983 = _3982;
                                                _3984 = _3982;
                                                _3985 = _3982;
                                            }
                                            else
                                            {
                                                _3983 = (abs(_3960) < 1.0f) ? 1065353216u : 0u;
                                                _3984 = (abs(_3952) < 1.0f) ? 1065353216u : 0u;
                                                _3985 = (abs(_3967) < 1.0f) ? 1065353216u : 0u;
                                            }
                                            float _3989 = asfloat(_3985);
                                            precise float _3990 = 0.0039215688593685626983642578125f * _3989;
                                            float _3993 = (_3989 == 0.0f) ? 0.0f : _3990;
                                            float _3995 = asfloat(_3984);
                                            precise float _3996 = _3993 * _3995;
                                            float _4000 = ((_3993 == 0.0f) || (_3995 == 0.0f)) ? 0.0f : _3996;
                                            float _4001 = asfloat(_3983);
                                            precise float _4002 = _4000 * _4001;
                                            float _4006 = ((_4000 == 0.0f) || (_4001 == 0.0f)) ? 0.0f : _4002;
                                            float _4007 = asfloat(0u);
                                            float _4010 = mad(_4007, spvUnpackHalf2x16(_3773).x, 0.0f);
                                            float _4015 = mad(_4007, spvUnpackHalf2x16(_3782 >> 16u).x, 0.0f);
                                            float _4027 = float(asuint(asfloat(heap_ByteAddressBuffer(_3451).Load<uint>((min((_3453 + ((((_3719 + 1447u) << 4u) | 12u) & 4294967292u)), 2147483584u) >> 2u) * 4))) & 255u);
                                            precise float _4030 = _4006 * _4027;
                                            float _4034 = ((_4006 == 0.0f) || (_4027 == 0.0f)) ? 0.0f : _4030;
                                            precise float _4035 = _4034 * _3735;
                                            bool _4036 = _4034 == 0.0f;
                                            float _4039 = (_4036 || (_3735 == 0.0f)) ? 0.0f : _4035;
                                            precise float _4043 = _4034 * _3734;
                                            float _4046 = (_4036 || (_3734 == 0.0f)) ? 0.0f : _4043;
                                            precise float _4048 = _4034 * _3736;
                                            float _4051 = (_4036 || (_3736 == 0.0f)) ? 0.0f : _4048;
                                            _3714 = _3928 ^ _3715;
                                            uint _4126;
                                            uint _4127;
                                            uint _4128;
                                            uint _4129;
                                            uint _4130;
                                            uint _4131;
                                            if ((_3791 & 3u) == 0u)
                                            {
                                                _3694 = _3693;
                                                _3696 = _3695;
                                                _3698 = _3697;
                                                _3700 = _3699;
                                                _3702 = _3701;
                                                _3704 = _3703;
                                                _4126 = asuint(_4046);
                                                _4127 = asuint(_4051);
                                                _4128 = asuint(_4039);
                                                _4129 = asuint(_4010);
                                                _4130 = asuint(_4015);
                                                _4131 = 0u;
                                            }
                                            else
                                            {
                                                precise float _4054 = 1.0f - _4034;
                                                precise float _4056 = _4046 - asfloat(_3687);
                                                precise float _4058 = _4039 - asfloat(_3691);
                                                precise float _4060 = _4051 - asfloat(_3689);
                                                precise float _4062 = _4010 - asfloat(_3711);
                                                precise float _4064 = _4015 - asfloat(_3705);
                                                float _4065 = asfloat(_3697);
                                                precise float _4066 = _4054 * _4065;
                                                bool _4067 = _4054 == 0.0f;
                                                float _4072 = asfloat(_3695);
                                                precise float _4073 = _4054 * _4072;
                                                float _4078 = asfloat(_3693);
                                                precise float _4079 = _4054 * _4078;
                                                precise float _4085 = _4007 - asfloat(_3707);
                                                precise float _4086 = (-0.0f) - _4034;
                                                float _4087 = asfloat(_3699);
                                                float _4090 = asfloat(_3701);
                                                float _4093 = asfloat(_3703);
                                                precise float _4096 = _4056 * _4034;
                                                precise float _4101 = _4058 * _4034;
                                                precise float _4106 = _4060 * _4034;
                                                precise float _4111 = _4062 * _4034;
                                                precise float _4116 = _4064 * _4034;
                                                precise float _4121 = _4085 * _4034;
                                                _3694 = asuint((_4067 || (_4078 == 0.0f)) ? 0.0f : _4079);
                                                _3696 = asuint((_4067 || (_4072 == 0.0f)) ? 0.0f : _4073);
                                                _3698 = asuint((_4067 || (_4065 == 0.0f)) ? 0.0f : _4066);
                                                _3700 = asuint(mad(_4086, _4087, _4087));
                                                _3702 = asuint(mad(_4086, _4090, _4090));
                                                _3704 = asuint(mad(_4086, _4093, _4093));
                                                _4126 = asuint(((_4056 == 0.0f) || _4036) ? 0.0f : _4096);
                                                _4127 = asuint(((_4060 == 0.0f) || _4036) ? 0.0f : _4106);
                                                _4128 = asuint(((_4058 == 0.0f) || _4036) ? 0.0f : _4101);
                                                _4129 = asuint(((_4062 == 0.0f) || _4036) ? 0.0f : _4111);
                                                _4130 = asuint(((_4064 == 0.0f) || _4036) ? 0.0f : _4116);
                                                _4131 = asuint(((_4085 == 0.0f) || _4036) ? 0.0f : _4121);
                                            }
                                            float _4132 = asfloat(_3709);
                                            precise float _4133 = (-1.0f) + _4132;
                                            precise float _4134 = 1.0f - _4132;
                                            precise float _4137 = asfloat(_3711) + asfloat(_4129);
                                            _3712 = asuint(_4137);
                                            precise float _4140 = asfloat(_3705) + asfloat(_4130);
                                            _3706 = asuint(_4140);
                                            precise float _4143 = asfloat(_3689) + asfloat(_4127);
                                            _3690 = asuint(_4143);
                                            precise float _4144 = 0.0322580635547637939453125f * _4133;
                                            precise float _4150 = asfloat(_3691) + asfloat(_4128);
                                            _3692 = asuint(_4150);
                                            precise float _4153 = asfloat(_3687) + asfloat(_4126);
                                            _3688 = asuint(_4153);
                                            precise float _4156 = asfloat(_4131) + asfloat(_3707);
                                            _3708 = asuint(_4156);
                                            _3710 = asuint(mad(mad((_4133 == 0.0f) ? 0.0f : _4144, float(((_3791 >> 8u) & 31u) & 255u), _4134), _4034, _4132));
                                            if (_3715 == _3928)
                                            {
                                                _13442 = false;
                                                _13230 = false;
                                                break;
                                            }
                                            else
                                            {
                                                uint _3686 = _3685 + 1u;
                                                if (_3686 < 4096u)
                                                {
                                                    _3685 = _3686;
                                                    _3687 = _3688;
                                                    _3689 = _3690;
                                                    _3691 = _3692;
                                                    _3693 = _3694;
                                                    _3695 = _3696;
                                                    _3697 = _3698;
                                                    _3699 = _3700;
                                                    _3701 = _3702;
                                                    _3703 = _3704;
                                                    _3705 = _3706;
                                                    _3707 = _3708;
                                                    _3709 = _3710;
                                                    _3711 = _3712;
                                                    _3713 = _3714;
                                                    continue;
                                                }
                                                else
                                                {
                                                    _13442 = true;
                                                    _13230 = true;
                                                    break;
                                                }
                                            }
                                        }
                                        if (_13230)
                                        {
                                            _13443 = _13442;
                                            _13228 = false;
                                            _13240 = _113;
                                            _13242 = _113;
                                            _13244 = _113;
                                            _13246 = _113;
                                            _13248 = _113;
                                            _13250 = _113;
                                            _13252 = _113;
                                            _13254 = _113;
                                            _13256 = _113;
                                            _13258 = _113;
                                            _13260 = _113;
                                            _13262 = _113;
                                            _13264 = _113;
                                            break;
                                        }
                                        _3639 = _3688;
                                        _3641 = _3690;
                                        _3643 = _3692;
                                        _3645 = _3694;
                                        _3647 = _3696;
                                        _3649 = _3698;
                                        _3651 = _3700;
                                        _3653 = _3702;
                                        _3655 = _3704;
                                        _3657 = _3706;
                                        _3659 = _3708;
                                        _3661 = _3710;
                                        _3663 = _3712;
                                    }
                                    uint _3637 = _3636 + 1u;
                                    if (_3637 == 2u)
                                    {
                                        _13443 = false;
                                        _13228 = true;
                                        _13240 = _3639;
                                        _13242 = _3641;
                                        _13244 = _3643;
                                        _13246 = _3645;
                                        _13248 = _3647;
                                        _13250 = _3649;
                                        _13252 = _3651;
                                        _13254 = _3653;
                                        _13256 = _3655;
                                        _13258 = _3657;
                                        _13260 = _3659;
                                        _13262 = _3661;
                                        _13264 = _3663;
                                        break;
                                    }
                                    else
                                    {
                                        _3636 = _3637;
                                        _3638 = _3639;
                                        _3640 = _3641;
                                        _3642 = _3643;
                                        _3644 = _3645;
                                        _3646 = _3647;
                                        _3648 = _3649;
                                        _3650 = _3651;
                                        _3652 = _3653;
                                        _3654 = _3655;
                                        _3656 = _3657;
                                        _3658 = _3659;
                                        _3660 = _3661;
                                        _3662 = _3663;
                                        continue;
                                    }
                                }
                                uint _13394;
                                uint _13396;
                                uint _13398;
                                uint _13400;
                                uint _13402;
                                uint _13404;
                                uint _13406;
                                uint _13408;
                                uint _13410;
                                uint _13412;
                                uint _13414;
                                uint _13416;
                                uint _13418;
                                bool _13451;
                                if (_13228)
                                {
                                    _13394 = _13240;
                                    _13396 = _13242;
                                    _13398 = _13244;
                                    _13400 = _13246;
                                    _13402 = _13248;
                                    _13404 = _13250;
                                    _13406 = _13252;
                                    _13408 = _13254;
                                    _13410 = _13256;
                                    _13412 = _13258;
                                    _13414 = _13260;
                                    _13416 = _13262;
                                    _13418 = _13264;
                                    _13451 = true;
                                }
                                else
                                {
                                    _13394 = _113;
                                    _13396 = _113;
                                    _13398 = _113;
                                    _13400 = _113;
                                    _13402 = _113;
                                    _13404 = _113;
                                    _13406 = _113;
                                    _13408 = _113;
                                    _13410 = _113;
                                    _13412 = _113;
                                    _13414 = _113;
                                    _13416 = _113;
                                    _13418 = _113;
                                    _13451 = false;
                                }
                                _13395 = _13394;
                                _13397 = _13396;
                                _13399 = _13398;
                                _13401 = _13400;
                                _13403 = _13402;
                                _13405 = _13404;
                                _13407 = _13406;
                                _13409 = _13408;
                                _13411 = _13410;
                                _13413 = _13412;
                                _13415 = _13414;
                                _13417 = _13416;
                                _13419 = _13418;
                                _13444 = _13443;
                                _13452 = _13451;
                            }
                            _4162 = _13395;
                            _4163 = _13397;
                            _4164 = _13399;
                            _4165 = _13401;
                            _4166 = _13403;
                            _4167 = _13405;
                            _4168 = _13407;
                            _4169 = _13409;
                            _4170 = _13411;
                            _4171 = _13413;
                            _4172 = _13415;
                            _4173 = _13417;
                            _4174 = _13419;
                            _13445 = _13444;
                            _13226 = _13452;
                        }
                        bool _13224;
                        uint _13321;
                        uint _13325;
                        uint _13329;
                        uint _13333;
                        uint _13337;
                        uint _13341;
                        uint _13345;
                        uint _13349;
                        if (_13226)
                        {
                            bool _4176 = 0.0f == asfloat(_4173);
                            uint _4934;
                            uint _4935;
                            uint _4936;
                            uint _4937;
                            if (_4176 ? false : true)
                            {
                                _4934 = asuint(_3005);
                                _4935 = 0u;
                                _4936 = 0u;
                                _4937 = 0u;
                            }
                            else
                            {
                                float _4178 = asfloat(_4172);
                                precise float _4179 = 1.0f / _4178;
                                float _4181 = asfloat(_4171);
                                precise float _4182 = _4179 * _4181;
                                bool _4183 = _4179 == 0.0f;
                                float _4188 = asfloat(_4174);
                                precise float _4189 = _4179 * _4188;
                                uint _4193 = asuint((_4183 || (_4188 == 0.0f)) ? 0.0f : _4189);
                                uint _4203 = asuint(asfloat(table_lists.Load<uint>((min((((_81 + 448u) >> 5u) << 2u), 2147483584u) >> 2u) * 4)));
                                bool _4205 = (_4203 >> 31u) != 0u;
                                uint _4206 = min((_4205 ? 606783u : _4203), 999999u);
                                uint _4208 = _4205 ? (_4203 << 4u) : 0u;
                                uint _4213 = min((_4208 + 528u), 2147483584u) >> 2u;
                                float4 _4226 = asfloat(uint4(heap_ByteAddressBuffer(_4206).Load<uint>((_4213) * 4), heap_ByteAddressBuffer(_4206).Load<uint>((_4213 + 1u) * 4), heap_ByteAddressBuffer(_4206).Load<uint>((_4213 + 2u) * 4), heap_ByteAddressBuffer(_4206).Load<uint>((_4213 + 3u) * 4)));
                                float _4227 = _4226.x;
                                uint _4233 = min((_4208 + 544u), 2147483584u) >> 2u;
                                float4 _4246 = asfloat(uint4(heap_ByteAddressBuffer(_4206).Load<uint>((_4233) * 4), heap_ByteAddressBuffer(_4206).Load<uint>((_4233 + 1u) * 4), heap_ByteAddressBuffer(_4206).Load<uint>((_4233 + 2u) * 4), heap_ByteAddressBuffer(_4206).Load<uint>((_4233 + 3u) * 4)));
                                float _4247 = _4246.x;
                                uint _4254 = min((_4208 + 560u), 2147483584u) >> 2u;
                                float4 _4267 = asfloat(uint4(heap_ByteAddressBuffer(_4206).Load<uint>((_4254) * 4), heap_ByteAddressBuffer(_4206).Load<uint>((_4254 + 1u) * 4), heap_ByteAddressBuffer(_4206).Load<uint>((_4254 + 2u) * 4), heap_ByteAddressBuffer(_4206).Load<uint>((_4254 + 3u) * 4)));
                                float _4268 = _4267.x;
                                precise float _4272 = _4227 * _3436;
                                precise float _4276 = _4247 * _3436;
                                precise float _4280 = _4268 * _3436;
                                bool _4290 = _4176 && _2610;
                                bool _4291 = (0.0f < _4178) && _4290;
                                uint _4293 = _4291 ? _4193 : 1065353216u;
                                precise float _4294 = _4226.w + mad(_4226.z, _3438, mad(_4226.y, _3437, ((_4227 == 0.0f) || _3565) ? 0.0f : _4272));
                                precise float _4296 = _4246.w + mad(_4246.z, _3438, mad(_4246.y, _3437, ((_4247 == 0.0f) || _3565) ? 0.0f : _4276));
                                precise float _4298 = _4267.w + mad(_4267.z, _3438, mad(_4267.y, _3437, ((_4268 == 0.0f) || _3565) ? 0.0f : _4280));
                                float _4299 = mad(_4294, 2.0f, -1.0f);
                                uint _4300 = asuint(_4299);
                                float _4301 = mad(_4296, 2.0f, -1.0f);
                                bool _4304 = abs(_4299) > 1.0f;
                                bool _4306 = abs(_4301) > 1.0f;
                                uint _4307 = 2147483647u & _4300;
                                uint _4308 = 2147483647u & asuint(_4301);
                                bool _4310 = _4306 ? _2324 : (_4304 && _2324);
                                uint _4312 = _4310 ? 1065353216u : asuint(_4294);
                                uint _4313 = _4310 ? 0u : asuint(_4296);
                                uint _4356;
                                uint _4357;
                                uint _4358;
                                uint _4359;
                                if (_4306 || _4304)
                                {
                                    _4356 = _4312;
                                    _4357 = _4310 ? 0u : _4193;
                                    _4358 = _4313;
                                    _4359 = _4310 ? 0u : _4300;
                                }
                                else
                                {
                                    float4 _4331 = heap_Texture2D_float4(min(asuint(asfloat(table_lists.Load<uint>((min((((_163 + 3104u) >> 5u) << 2u), 2147483584u) >> 2u) * 4))), 999999u)).SampleLevel(_51, float2(asfloat(_4312), asfloat(_4313)), 1.0f);
                                    precise float _4348 = (-0.89999997615814208984375f) + ((((_4307 | _4308) & 2147483647u) == 0u) ? asfloat(_4307 & _4308) : max(asfloat(_4307), asfloat(_4308)));
                                    precise float _4350 = 10.0f * _4348;
                                    _4356 = asuint(clamp((_4348 == 0.0f) ? 0.0f : _4350, 0.0f, 1.0f));
                                    _4357 = asuint(_4331.x);
                                    _4358 = asuint(_4331.y);
                                    _4359 = asuint(_4331.z);
                                }
                                precise float _4360 = 0.00012500000593718141317367553710938f * _2795;
                                bool _4362 = _2795 == 0.0f;
                                float _4364 = log2(_4362 ? 0.0f : _4360);
                                precise float _4367 = (-0.0f) - asfloat(_4357);
                                float _4368 = mad(asfloat(_4358), _4298, _4367);
                                uint _4370 = 1224u + _2881;
                                float _4378 = asfloat(heap_ByteAddressBuffer(_2869).Load<uint>((min(((_4370 < _2881) ? 1224u : _4370), 2147483584u) >> 2u) * 4));
                                uint _4380 = 1996u + _2275;
                                uint _4389 = 2000u + _2275;
                                uint _4398 = 2004u + _2275;
                                float _4406 = asfloat(heap_ByteAddressBuffer(_2263).Load<uint>((min(((_4398 < _2275) ? 2004u : _4398), 2147483584u) >> 2u) * 4));
                                float _4407 = mad(_4406, _3436, asfloat(heap_ByteAddressBuffer(_2263).Load<uint>((min(((_4380 < _2275) ? 1996u : _4380), 2147483584u) >> 2u) * 4)));
                                float _4408 = mad(_4406, _3437, asfloat(heap_ByteAddressBuffer(_2263).Load<uint>((min(((_4389 < _2275) ? 2000u : _4389), 2147483584u) >> 2u) * 4)));
                                float4 _4424 = heap_Texture2DArray_float4(min(asuint(asfloat(table_lists.Load<uint>((min((((_163 + 2144u) >> 5u) << 2u), 2147483584u) >> 2u) * 4))), 999999u)).SampleLevel(_51, float3(_4407, _4408, 0.0f), 0.0f);
                                float4 _4442 = heap_Texture2DArray_float4(min(asuint(asfloat(table_lists.Load<uint>((min((((_163 + 2240u) >> 5u) << 2u), 2147483584u) >> 2u) * 4))), 999999u)).SampleLevel(_51, float3(_4407, _4408, 0.0f), 0.0f);
                                float _4444 = _4442.x;
                                float _4445 = _4442.y;
                                float _4446 = _4442.z;
                                precise float _4447 = 0.25f * _4364;
                                float4 _4467 = heap_Texture1D_float4(min(asuint(asfloat(table_lists.Load<uint>((min((((_163 + 3776u) >> 5u) << 2u), 2147483584u) >> 2u) * 4))), 999999u)).SampleLevel(_51, exp2((_4364 == 0.0f) ? 0.0f : _4447), 0.0f);
                                float _4468 = _4467.x;
                                float _4469 = _4467.y;
                                float _4470 = _4467.z;
                                float _4471 = asfloat(_4168);
                                float _4472 = asfloat(_4169);
                                float _4473 = asfloat(_4170);
                                float _4480 = (((_4168 | _4169) & 2147483647u) == 0u) ? asfloat(_4168 & _4169) : max(_4471, _4472);
                                uint _4482 = asuint(_4480);
                                float4 _4496 = asfloat(uint4(_113, _113, _113, heap_ByteAddressBuffer(_1138).Load<uint>(((min((_1140 + 2144u), 2147483584u) >> 2u) + 3u) * 4)));
                                float _4497 = _4496.w;
                                float4 _4516 = asfloat(uint4(_113, _113, _113, heap_ByteAddressBuffer(_1138).Load<uint>(((min((_1140 + 2592u), 2147483584u) >> 2u) + 3u) * 4)));
                                float _4517 = _4516.w;
                                float3 _4526 = asfloat(uint3(_113, _113, heap_ByteAddressBuffer(_1138).Load<uint>(((min((_1140 + 2576u), 2147483584u) >> 2u) + 2u) * 4)));
                                float _4527 = _4526.z;
                                precise float _4528 = _4497 * _2795;
                                float _4532 = clamp(((_4497 == 0.0f) || _4362) ? 0.0f : _4528, 0.0f, 1.0f);
                                float _4533 = mad(asfloat(uint3(_113, _113, heap_ByteAddressBuffer(_1138).Load<uint>(((min((_1140 + 2368u), 2147483584u) >> 2u) + 2u) * 4))).z, (((_4482 | _4170) & 2147483647u) == 0u) ? asfloat(_4482 & _4170) : max(_4480, _4473), -1.0f);
                                uint _4537 = min((_1140 + 1088u), 2147483584u) >> 2u;
                                float3 _4545 = asfloat(uint3(_113, heap_ByteAddressBuffer(_1138).Load<uint>((_4537 + 1u) * 4), heap_ByteAddressBuffer(_1138).Load<uint>((_4537 + 2u) * 4)));
                                uint _4556 = asuint(asfloat(table_lists.Load<uint>((min((((_163 + 704u) >> 5u) << 2u), 2147483584u) >> 2u) * 4)));
                                bool _4558 = (_4556 >> 31u) != 0u;
                                uint _4571 = _4558 ? (_4556 << 4u) : asuint(asfloat(view_shifts.Load<uint>((min((min(_4556, 2097151u) << 2u), 2147483584u) >> 2u) * 4)));
                                uint _4572 = 8u + _4571;
                                float _4579 = asfloat(heap_ByteAddressBuffer(min(_4558 ? 606783u : _4556, 999999u)).Load<uint>((min(((_4572 < _4571) ? 8u : _4572), 2147483584u) >> 2u) * 4));
                                uint _4583 = min((_1140 + 1104u), 2147483584u) >> 2u;
                                float3 _4593 = asfloat(uint3(heap_ByteAddressBuffer(_1138).Load<uint>((_4583) * 4), heap_ByteAddressBuffer(_1138).Load<uint>((_4583 + 1u) * 4), heap_ByteAddressBuffer(_1138).Load<uint>((_4583 + 2u) * 4)));
                                float _4594 = _4593.x;
                                float _4595 = _4593.y;
                                float _4596 = _4593.z;
                                float _4597 = asfloat(_4167);
                                precise float _4598 = _4517 * _4597;
                                bool _4599 = _4517 == 0.0f;
                                float _4602 = (_4599 || (_4597 == 0.0f)) ? 0.0f : _4598;
                                precise float _4603 = _4533 * (-2.0f);
                                float _4606 = clamp((_4533 == 0.0f) ? 0.0f : _4603, 0.0f, 1.0f);
                                float _4610 = ((asuint(_4368) & 2147483647u) == 0u) ? 0.0f : max(0.0f, _4368);
                                float _4612 = asfloat(_4166);
                                precise float _4613 = _4517 * _4612;
                                float _4616 = (_4599 || (_4612 == 0.0f)) ? 0.0f : _4613;
                                float _4617 = asfloat(_4165);
                                precise float _4618 = _4517 * _4617;
                                float _4621 = (_4599 || (_4617 == 0.0f)) ? 0.0f : _4618;
                                float _4622 = asfloat(_4291 ? asuint((_4183 || (_4181 == 0.0f)) ? 0.0f : _4182) : _4171);
                                precise float _4623 = _4606 * _4622;
                                float _4627 = ((_4606 == 0.0f) || (_4622 == 0.0f)) ? 0.0f : _4623;
                                uint _4630 = _4359 | asuint(_4610);
                                float _4634 = ((_4630 & 2147483647u) == 0u) ? asfloat(_4630) : min(asfloat(_4359), _4610);
                                precise float _4635 = _2753 + _2753;
                                precise float _4637 = (-1.44269502162933349609375f) * _4634;
                                precise float _4641 = (-0.0f) - _4635;
                                precise float _4644 = (-0.0f) - _4627;
                                float _4645 = mad(_4644, _4627, 1.0f);
                                float _4646 = log2(mad(_4641, _4627, mad(_4627, _4627, 1.0f)));
                                precise float _4647 = exp2((_4634 == 0.0f) ? 0.0f : _4637) + _4545.y;
                                float _4648 = clamp(_4647, 0.0f, 1.0f);
                                uint _4658 = asuint(asfloat(table_lists.Load<uint>((min((((_163 + 1024u) >> 5u) << 2u), 2147483584u) >> 2u) * 4)));
                                bool _4660 = (_4658 >> 31u) != 0u;
                                uint _4673 = _4660 ? (_4658 << 4u) : asuint(asfloat(view_shifts.Load<uint>((min((min(_4658, 2097151u) << 2u), 2147483584u) >> 2u) * 4)));
                                uint _4674 = 240u + _4673;
                                float _4682 = asfloat(heap_ByteAddressBuffer(min(_4660 ? 606783u : _4658, 999999u)).Load<uint>((min(((_4674 < _4673) ? 240u : _4674), 2147483584u) >> 2u) * 4));
                                precise float _4683 = 1.5f * _4646;
                                precise float _4686 = _4545.z - _4648;
                                float _4699 = mad(_4686, asfloat(_4356), _4648);
                                precise float _4700 = 1.0f / exp2((_4646 == 0.0f) ? 0.0f : _4683);
                                precise float _4702 = _4645 * _4700;
                                float _4706 = ((_4645 == 0.0f) || (_4700 == 0.0f)) ? 0.0f : _4702;
                                precise float _4707 = 0.079577468335628509521484375f * _4706;
                                float _4710 = (_4706 == 0.0f) ? 0.0f : _4707;
                                precise float _4711 = _4424.z - _4446;
                                precise float _4712 = _4424.y - _4445;
                                precise float _4713 = _4424.x - _4444;
                                precise float _4714 = 0.886227548122406005859375f * _4446;
                                float _4717 = (_4446 == 0.0f) ? 0.0f : _4714;
                                float _4718 = asfloat(_3183);
                                precise float _4719 = _4699 * _4718;
                                bool _4721 = _4718 == 0.0f;
                                float _4723 = ((_4699 == 0.0f) || _4721) ? 0.0f : _4719;
                                precise float _4724 = 0.886227548122406005859375f * _4711;
                                float _4726 = (_4711 == 0.0f) ? 0.0f : _4724;
                                precise float _4727 = 0.886227548122406005859375f * _4712;
                                float _4729 = (_4712 == 0.0f) ? 0.0f : _4727;
                                precise float _4730 = 0.886227548122406005859375f * _4713;
                                float _4732 = (_4713 == 0.0f) ? 0.0f : _4730;
                                precise float _4733 = 0.886227548122406005859375f * _4444;
                                float _4735 = (_4444 == 0.0f) ? 0.0f : _4733;
                                precise float _4736 = 0.886227548122406005859375f * _4445;
                                float _4738 = (_4445 == 0.0f) ? 0.0f : _4736;
                                precise float _4739 = _4579 * _4726;
                                bool _4740 = _4579 == 0.0f;
                                precise float _4744 = _4579 * _4717;
                                precise float _4748 = _4579 * _4729;
                                precise float _4752 = _4579 * _4732;
                                precise float _4756 = _4579 * _4738;
                                precise float _4760 = _4579 * _4735;
                                precise float _4764 = (-0.25f) + _4699;
                                float _4766 = mad((_4740 || (_4726 == 0.0f)) ? 0.0f : _4739, _4532, (_4740 || (_4717 == 0.0f)) ? 0.0f : _4744);
                                precise float _4767 = _4594 * _4723;
                                bool _4769 = _4723 == 0.0f;
                                float _4771 = ((_4594 == 0.0f) || _4769) ? 0.0f : _4767;
                                float _4772 = mad((_4740 || (_4729 == 0.0f)) ? 0.0f : _4748, _4532, (_4740 || (_4738 == 0.0f)) ? 0.0f : _4756);
                                float _4773 = mad((_4740 || (_4732 == 0.0f)) ? 0.0f : _4752, _4532, (_4740 || (_4735 == 0.0f)) ? 0.0f : _4760);
                                precise float _4774 = _4595 * _4723;
                                float _4777 = ((_4595 == 0.0f) || _4769) ? 0.0f : _4774;
                                precise float _4778 = _4596 * _4723;
                                float _4781 = ((_4596 == 0.0f) || _4769) ? 0.0f : _4778;
                                precise float _4782 = 1.33333337306976318359375f * _4764;
                                float _4786 = clamp((_4764 == 0.0f) ? 0.0f : _4782, 0.0f, 1.0f);
                                precise float _4787 = _4527 * _4718;
                                float _4790 = ((_4527 == 0.0f) || _4721) ? 0.0f : _4787;
                                float _4791 = asfloat(_4293);
                                precise float _4792 = _4772 * _4791;
                                bool _4794 = _4791 == 0.0f;
                                float _4796 = ((_4772 == 0.0f) || _4794) ? 0.0f : _4792;
                                precise float _4797 = _4777 * _4469;
                                float _4801 = ((_4777 == 0.0f) || (_4469 == 0.0f)) ? 0.0f : _4797;
                                precise float _4802 = _4781 * _4470;
                                float _4806 = ((_4781 == 0.0f) || (_4470 == 0.0f)) ? 0.0f : _4802;
                                precise float _4807 = _4771 * _4468;
                                float _4811 = ((_4771 == 0.0f) || (_4468 == 0.0f)) ? 0.0f : _4807;
                                precise float _4812 = _4766 * _4791;
                                float _4815 = ((_4766 == 0.0f) || _4794) ? 0.0f : _4812;
                                precise float _4816 = _4773 * _4791;
                                float _4819 = ((_4773 == 0.0f) || _4794) ? 0.0f : _4816;
                                precise float _4820 = _3010 * _4786;
                                bool _4822 = _4786 == 0.0f;
                                float _4824 = ((_3010 == 0.0f) || _4822) ? 0.0f : _4820;
                                precise float _4826 = _3005 * _4786;
                                float _4829 = ((_3005 == 0.0f) || _4822) ? 0.0f : _4826;
                                precise float _4831 = _2971 * _4786;
                                float _4834 = ((_2971 == 0.0f) || _4822) ? 0.0f : _4831;
                                precise float _4836 = _4682 * _4811;
                                bool _4837 = _4682 == 0.0f;
                                precise float _4841 = _4819 * _4790;
                                bool _4843 = _4790 == 0.0f;
                                float _4845 = ((_4819 == 0.0f) || _4843) ? 0.0f : _4841;
                                precise float _4846 = _4796 * _4790;
                                float _4849 = ((_4796 == 0.0f) || _4843) ? 0.0f : _4846;
                                precise float _4850 = _4682 * _4801;
                                precise float _4854 = _4682 * _4806;
                                precise float _4858 = _4815 * _4790;
                                float _4861 = ((_4815 == 0.0f) || _4843) ? 0.0f : _4858;
                                float _4862 = min(_4824, 0.0f);
                                bool _4870 = (asuint(_4378) & 2147483647u) > 2139095040u;
                                float _4872 = (((asuint(_4824) & 2147483647u) > 2139095040u) || _4870) ? min(_4862, _4378) : max(_4862, min(max(_4824, 0.0f), _4378));
                                float _4873 = min(_4834, 0.0f);
                                float _4881 = (((asuint(_4834) & 2147483647u) > 2139095040u) || _4870) ? min(_4873, _4378) : max(_4873, min(max(_4834, 0.0f), _4378));
                                precise float _4883 = _4616 * _4849;
                                float _4888 = min(_4829, 0.0f);
                                float _4896 = (((asuint(_4829) & 2147483647u) > 2139095040u) || _4870) ? min(_4888, _4378) : max(_4888, min(max(_4829, 0.0f), _4378));
                                precise float _4898 = _4602 * _4845;
                                precise float _4905 = _4621 * _4861;
                                precise float _4910 = _4872 * _4718;
                                precise float _4917 = _4896 * _4718;
                                precise float _4922 = _4881 * _4718;
                                float _4927 = asfloat(((asuint(asfloat(uint4(_113, _113, _113, heap_ByteAddressBuffer(_4206).Load<uint>(((min((_4208 + 48u), 2147483584u) >> 2u) + 3u) * 4))).w) == 0u) && _4290) ? _4293 : 1065353216u);
                                _4934 = asuint(_4896);
                                _4935 = asuint(mad(((_4881 == 0.0f) || _4721) ? 0.0f : _4922, _4927, mad(mad((_4837 || (_4806 == 0.0f)) ? 0.0f : _4854, _4710, _4861), _4473, ((_4621 == 0.0f) || (_4861 == 0.0f)) ? 0.0f : _4905)));
                                _4936 = asuint(mad(((_4896 == 0.0f) || _4721) ? 0.0f : _4917, _4927, mad(mad((_4837 || (_4801 == 0.0f)) ? 0.0f : _4850, _4710, _4849), _4472, ((_4616 == 0.0f) || (_4849 == 0.0f)) ? 0.0f : _4883)));
                                _4937 = asuint(mad(((_4872 == 0.0f) || _4721) ? 0.0f : _4910, _4927, mad(mad((_4837 || (_4811 == 0.0f)) ? 0.0f : _4836, _4710, _4845), _4471, ((_4602 == 0.0f) || (_4845 == 0.0f)) ? 0.0f : _4898)));
                            }
                            precise float _4938 = (-1.44269502162933349609375f) * _2784;
                            float _4940 = (_2784 == 0.0f) ? 0.0f : _4938;
                            float _4941 = asfloat(_4162);
                            precise float _4949 = _2399 - _2402;
                            float _4950 = asfloat(_4163);
                            precise float _4951 = _4940 * _4950;
                            bool _4952 = _4940 == 0.0f;
                            precise float _4956 = _4940 * _4941;
                            float _4960 = asfloat(_4164);
                            precise float _4961 = _4940 * _4960;
                            float _4979 = exp2((_4952 || (_4950 == 0.0f)) ? 0.0f : _4951);
                            float _4981 = exp2((_4952 || (_4941 == 0.0f)) ? 0.0f : _4956);
                            float _4983 = exp2((_4952 || (_4960 == 0.0f)) ? 0.0f : _4961);
                            precise float _4985 = 1.0f - _4979;
                            precise float _4986 = 1.0f / ((((897988541u | _4164) & 2147483647u) == 0u) ? asfloat(897988541u & _4164) : max(9.9999999747524270787835121154785e-07f, _4960));
                            float _4987 = asfloat(_4935);
                            precise float _4988 = _4985 * _4987;
                            float _4992 = ((_4985 == 0.0f) || (_4987 == 0.0f)) ? 0.0f : _4988;
                            precise float _4993 = (-200.0f) + _4949;
                            precise float _4996 = 1.0f / ((((897988541u | _4163) & 2147483647u) == 0u) ? asfloat(897988541u & _4163) : max(9.9999999747524270787835121154785e-07f, _4950));
                            precise float _4997 = 1.0f - _4981;
                            precise float _4998 = 1.0f - _4983;
                            precise float _4999 = 1.0f / ((((897988541u | _4162) & 2147483647u) == 0u) ? asfloat(897988541u & _4162) : max(9.9999999747524270787835121154785e-07f, _4941));
                            float _5000 = asfloat(_4937);
                            precise float _5001 = _4997 * _5000;
                            float _5005 = ((_4997 == 0.0f) || (_5000 == 0.0f)) ? 0.0f : _5001;
                            float _5006 = asfloat(_4936);
                            precise float _5007 = _4998 * _5006;
                            float _5011 = ((_4998 == 0.0f) || (_5006 == 0.0f)) ? 0.0f : _5007;
                            precise float _5012 = _4992 * _4996;
                            float _5016 = ((_4992 == 0.0f) || (_4996 == 0.0f)) ? 0.0f : _5012;
                            precise float _5018 = _5005 * _4999;
                            float _5022 = ((_5005 == 0.0f) || (_4999 == 0.0f)) ? 0.0f : _5018;
                            precise float _5024 = _5011 * _4986;
                            float _5028 = ((_5011 == 0.0f) || (_4986 == 0.0f)) ? 0.0f : _5024;
                            bool _5030 = 0.0f < _4993;
                            uint _7008;
                            uint _7009;
                            uint _7010;
                            uint _7011;
                            uint _7012;
                            uint _7013;
                            uint _7014;
                            uint _7015;
                            bool _13232;
                            bool _13450;
                            if (_5030 ? false : true)
                            {
                                _7008 = asuint(_5016);
                                _7009 = asuint(_4979);
                                _7010 = asuint(_4983);
                                _7011 = asuint(_4981);
                                _7012 = asuint(_5028);
                                _7013 = asuint(_5022);
                                _7014 = _4170;
                                _7015 = _4934;
                                _13450 = _13445;
                                _13232 = true;
                            }
                            else
                            {
                                precise float _5032 = 200.0f + _2402;
                                precise float _5034 = _2725 - _5032;
                                uint _5035 = asuint(_5034);
                                float _5042 = (((1008981770u | _5035) & 2147483647u) == 0u) ? asfloat(1008981770u & _5035) : max(0.00999999977648258209228515625f, _5034);
                                uint _5045 = asuint(_4993) | asuint(_5042);
                                float _5049 = ((_5045 & 2147483647u) == 0u) ? asfloat(_5045) : min(_4993, _5042);
                                float _5050 = mad(0.5f, _5049, _5032);
                                uint _5053 = asuint(_5050) | _2726;
                                float _5057 = ((_5053 & 2147483647u) == 0u) ? asfloat(_5053) : min(_5050, _2725);
                                float _5058 = mad(_5057, _790, _2405);
                                float _5059 = mad(_5057, _787, _2406);
                                float _5060 = mad(_5057, _785, _2407);
                                precise float _5061 = _5058 - _2291;
                                precise float _5062 = _5059 - _2283;
                                precise float _5063 = _1172 + _5060;
                                precise float _5064 = _5061 * _5061;
                                float _5067 = sqrt(mad(_5063, _5063, mad(_5062, _5062, _5064)));
                                precise float _5068 = _2629 * _5032;
                                float _5072 = clamp((_2703 || (_5032 == 0.0f)) ? 0.0f : _5068, 0.0f, 1.0f);
                                precise float _5073 = _2648 - _5072;
                                precise float _5074 = _5067 - _1172;
                                precise float _5075 = _2649 * _5073;
                                float _5078 = (_2710 || (_5073 == 0.0f)) ? 0.0f : _5075;
                                bool _5079 = _2648 > _5072;
                                bool _5080 = _5079 && _2324;
                                precise float _5081 = _5078 + _5072;
                                precise float _5083 = _2648 * _5072;
                                float _5087 = _5080 ? ((_2809 || (_5072 == 0.0f)) ? 0.0f : _5083) : _5072;
                                precise float _5088 = 1.0f / (_5080 ? _5081 : _5078);
                                float _5089 = _5080 ? _5088 : _5078;
                                precise float _5090 = _5087 * _5089;
                                float _5095 = _5080 ? (((_5087 == 0.0f) || (_5089 == 0.0f)) ? 0.0f : _5090) : _5072;
                                bool _5096 = _5079 ? false : _2324;
                                precise float _5097 = 1.00000095367431640625f - _5095;
                                precise float _5099 = (-1.0f) + _5095;
                                float _5100 = _5096 ? _5099 : _5095;
                                precise float _5101 = (_5096 ? _5097 : _5063) - _5089;
                                float _5103 = _5096 ? _2830 : _5063;
                                precise float _5104 = 1.0f / (_5096 ? _5101 : _5089);
                                precise float _5106 = _5100 * _5103;
                                float _5113 = _5096 ? mad(_5096 ? (((_5100 == 0.0f) || (_5103 == 0.0f)) ? 0.0f : _5106) : _5095, _5096 ? _5104 : _5089, 1.0f) : _5095;
                                precise float _5115 = 0.00025000001187436282634735107421875f * _5074;
                                precise float _5120 = log2(clamp((_5074 == 0.0f) ? 0.0f : _5115, 0.0f, 1.0f)) * 0.5f;
                                float _5128 = mad(_2943, clamp(((asuint(_5113) & 2147483647u) == 0u) ? _5113 : max(_5113, _5113), 0.0f, 1.0f), 1.0f);
                                float _5129 = exp2(_5120);
                                float _5130 = mad(_2945, clamp(mad(_5067, _2630, _2631), 0.0f, 1.0f), _2660);
                                precise float _5131 = _5130 * _5128;
                                float _5135 = ((_5130 == 0.0f) || (_5128 == 0.0f)) ? 0.0f : _5131;
                                float4 _5137 = heap_Texture2D_float4(_2900).SampleLevel(_51, float2(_5129, 0.375f), 0.0f);
                                float _5139 = _5137.x;
                                float _5140 = _5137.y;
                                float _5141 = _5137.z;
                                float4 _5142 = heap_Texture2D_float4(_2900).SampleLevel(_51, float2(_5129, 0.125f), 0.0f);
                                float _5144 = _5142.x;
                                float _5145 = _5142.y;
                                float _5146 = _5142.z;
                                float4 _5147 = heap_Texture2D_float4(_2900).SampleLevel(_51, float2(_5129, 0.625f), 0.0f);
                                float _5149 = _5147.x;
                                float _5150 = _5147.y;
                                float _5151 = _5147.z;
                                precise float _5152 = _5141 * _5135;
                                bool _5154 = _5135 == 0.0f;
                                float _5156 = ((_5141 == 0.0f) || _5154) ? 0.0f : _5152;
                                uint _5157 = asuint(_5156);
                                precise float _5158 = _5140 * _5135;
                                float _5161 = ((_5140 == 0.0f) || _5154) ? 0.0f : _5158;
                                uint _5162 = asuint(_5161);
                                precise float _5163 = _5139 * _5135;
                                float _5166 = ((_5139 == 0.0f) || _5154) ? 0.0f : _5163;
                                uint _5167 = asuint(_5166);
                                precise float _5168 = _5151 * _5135;
                                float _5171 = ((_5151 == 0.0f) || _5154) ? 0.0f : _5168;
                                uint _5172 = asuint(_5171);
                                float _5179 = (((_5167 | _5162) & 2147483647u) == 0u) ? asfloat(_5167 & _5162) : max(_5166, _5161);
                                uint _5181 = asuint(_5179);
                                float _5187 = (((_5181 | _5157) & 2147483647u) == 0u) ? asfloat(_5181 & _5157) : max(_5179, _5156);
                                precise float _5188 = _5150 * _5135;
                                float _5191 = ((_5150 == 0.0f) || _5154) ? 0.0f : _5188;
                                uint _5192 = asuint(_5191);
                                precise float _5193 = _5149 * _5135;
                                float _5196 = ((_5149 == 0.0f) || _5154) ? 0.0f : _5193;
                                uint _5197 = asuint(_5196);
                                precise float _5198 = _5146 * _5135;
                                float _5201 = ((_5146 == 0.0f) || _5154) ? 0.0f : _5198;
                                precise float _5202 = _5145 * _5135;
                                float _5205 = ((_5145 == 0.0f) || _5154) ? 0.0f : _5202;
                                precise float _5206 = _5144 * _5135;
                                float _5209 = ((_5144 == 0.0f) || _5154) ? 0.0f : _5206;
                                precise float _5211 = _2937 * _5187;
                                bool _5215 = _2890 > _5060;
                                uint _5370;
                                uint _5371;
                                uint _5372;
                                uint _5373;
                                uint _5374;
                                uint _5375;
                                uint _5376;
                                uint _5377;
                                if (_5215 ? false : true)
                                {
                                    _5370 = _5172;
                                    _5371 = _5192;
                                    _5372 = _5197;
                                    _5373 = 0u;
                                    _5374 = 0u;
                                    _5375 = 0u;
                                    _5376 = 1065353216u;
                                    _5377 = 0u;
                                }
                                else
                                {
                                    uint _5219 = min((_1140 + 528u), 2147483584u) >> 2u;
                                    float2 _5226 = asfloat(uint2(heap_ByteAddressBuffer(_1138).Load<uint>((_5219) * 4), heap_ByteAddressBuffer(_1138).Load<uint>((_5219 + 1u) * 4)));
                                    uint _5231 = min((_1140 + 544u), 2147483584u) >> 2u;
                                    float2 _5238 = asfloat(uint2(heap_ByteAddressBuffer(_1138).Load<uint>((_5231) * 4), heap_ByteAddressBuffer(_1138).Load<uint>((_5231 + 1u) * 4)));
                                    precise float _5241 = 1.0f - _5238.y;
                                    precise float _5243 = (-0.0f) - _5226.y;
                                    float4 _5273 = heap_Texture2D_float4(min(asuint(asfloat(table_lists.Load<uint>((min((((_163 + 1984u) >> 5u) << 2u), 2147483584u) >> 2u) * 4))), 999999u)).SampleLevel(_52, float2(mad(_5226.x, _5059, _5238.x), mad(_5243, _5058, _5241)), 0.0f);
                                    float _5277 = _5273.z;
                                    precise float _5278 = 1.0000000116860974230803549289703e-07f + asfloat(uint4(_113, _113, _113, heap_ByteAddressBuffer(_1138).Load<uint>(((min((_1140 + 2672u), 2147483584u) >> 2u) + 3u) * 4))).w;
                                    precise float _5279 = 1.0f / _5278;
                                    precise float _5280 = _5273.x - _5060;
                                    precise float _5281 = _5273.y - asfloat(heap_ByteAddressBuffer(_1138).Load<uint>((min((_1140 + 2864u), 2147483584u) >> 2u) * 4));
                                    precise float _5282 = _5280 * _5279;
                                    float _5287 = clamp(((_5280 == 0.0f) || (_5279 == 0.0f)) ? 0.0f : _5282, 0.0f, 1.0f);
                                    precise float _5289 = _5287 * _5277;
                                    float _5293 = ((_5287 == 0.0f) || (_5277 == 0.0f)) ? 0.0f : _5289;
                                    uint _5297 = ((_5060 < _5281) && (_5215 && (_5030 && _2610))) ? 0u : 1065353216u;
                                    uint _13386;
                                    uint _13387;
                                    uint _13388;
                                    uint _13389;
                                    uint _13390;
                                    uint _13391;
                                    uint _13392;
                                    uint _13393;
                                    if ((0.0f < _5293) ? false : true)
                                    {
                                        _13386 = _5172;
                                        _13387 = _5192;
                                        _13388 = _5197;
                                        _13389 = 0u;
                                        _13390 = 0u;
                                        _13391 = 0u;
                                        _13392 = _5297;
                                        _13393 = 0u;
                                    }
                                    else
                                    {
                                        uint _5302 = min((_1140 + 816u), 2147483584u) >> 2u;
                                        float3 _5312 = asfloat(uint3(heap_ByteAddressBuffer(_1138).Load<uint>((_5302) * 4), heap_ByteAddressBuffer(_1138).Load<uint>((_5302 + 1u) * 4), heap_ByteAddressBuffer(_1138).Load<uint>((_5302 + 2u) * 4)));
                                        float _5313 = _5312.x;
                                        float _5314 = _5312.y;
                                        float _5315 = _5312.z;
                                        uint _5318 = min((_1140 + 912u), 2147483584u) >> 2u;
                                        float3 _5328 = asfloat(uint3(heap_ByteAddressBuffer(_1138).Load<uint>((_5318) * 4), heap_ByteAddressBuffer(_1138).Load<uint>((_5318 + 1u) * 4), heap_ByteAddressBuffer(_1138).Load<uint>((_5318 + 2u) * 4)));
                                        precise float _5332 = _5313 * _5293;
                                        bool _5334 = _5293 == 0.0f;
                                        float _5336 = ((_5313 == 0.0f) || _5334) ? 0.0f : _5332;
                                        uint _5337 = asuint(_5336);
                                        precise float _5338 = _5314 * _5293;
                                        float _5341 = ((_5314 == 0.0f) || _5334) ? 0.0f : _5338;
                                        uint _5342 = asuint(_5341);
                                        precise float _5343 = _5315 * _5293;
                                        float _5346 = ((_5315 == 0.0f) || _5334) ? 0.0f : _5343;
                                        uint _5347 = asuint(_5346);
                                        float _5360 = (((_5337 | _5342) & 2147483647u) == 0u) ? asfloat(_5337 & _5342) : max(_5336, _5341);
                                        uint _5362 = asuint(_5360);
                                        _13386 = asuint(mad(_5328.z, _5293, _5171));
                                        _13387 = asuint(mad(_5328.y, _5293, _5191));
                                        _13388 = asuint(mad(_5328.x, _5293, _5196));
                                        _13389 = _5337;
                                        _13390 = _5342;
                                        _13391 = _5347;
                                        _13392 = _5297;
                                        _13393 = asuint((((_5362 | _5347) & 2147483647u) == 0u) ? asfloat(_5362 & _5347) : max(_5360, _5346));
                                    }
                                    _5370 = _13386;
                                    _5371 = _13387;
                                    _5372 = _13388;
                                    _5373 = _13389;
                                    _5374 = _13390;
                                    _5375 = _13391;
                                    _5376 = _13392;
                                    _5377 = _13393;
                                }
                                precise float _5378 = (-0.0f) - _5074;
                                precise float _5379 = _5378 * _3186;
                                precise float _5383 = (((_5378 == 0.0f) || _3190) ? 0.0f : _5379) + 1.0f;
                                float _5384 = clamp(_5383, 0.0f, 1.0f);
                                float4 _5390 = heap_Texture2D_float4(_3295).SampleLevel(_53, float2(mad(mad(_3223, _5384, _5059), _3231, 0.5f), mad(mad(_3224, _5384, _5058), _3231, 0.5f)), 0.0f);
                                float _5392 = _5390.x;
                                precise float _5393 = _5074 - _3246;
                                precise float _5394 = _5074 - _3263;
                                precise float _5395 = (-0.0f) - _5393;
                                precise float _5396 = _5395 * _3247;
                                precise float _5400 = (((_5395 == 0.0f) || _3308) ? 0.0f : _5396) + 1.0f;
                                float _5401 = clamp(_5400, 0.0f, 1.0f);
                                precise float _5402 = (-0.0f) - _5394;
                                precise float _5403 = _5402 * _3264;
                                precise float _5407 = (((_5402 == 0.0f) || _3316) ? 0.0f : _5403) + 1.0f;
                                float _5408 = clamp(_5407, 0.0f, 1.0f);
                                precise float _5409 = _5401 * _5401;
                                precise float _5410 = _5409 * _5401;
                                float _5414 = ((_5409 == 0.0f) || (_5401 == 0.0f)) ? 0.0f : _5410;
                                precise float _5415 = _5408 * _5408;
                                precise float _5416 = _3248 * _5414;
                                precise float _5420 = _5415 * _5408;
                                float _5425 = mad(_3265, ((_5415 == 0.0f) || (_5408 == 0.0f)) ? 0.0f : _5420, (_3329 || (_5414 == 0.0f)) ? 0.0f : _5416);
                                precise float _5426 = _3208 * _5425;
                                bool _5427 = _5425 == 0.0f;
                                float _5429 = (_3340 || _5427) ? 0.0f : _5426;
                                uint _5430 = asuint(_5429);
                                precise float _5431 = _3209 * _5425;
                                float _5433 = (_3346 || _5427) ? 0.0f : _5431;
                                uint _5434 = asuint(_5433);
                                precise float _5435 = _3210 * _5425;
                                float _5437 = (_3351 || _5427) ? 0.0f : _5435;
                                uint _5438 = asuint(_5437);
                                float _5453 = (((_5430 | _5434) & 2147483647u) == 0u) ? asfloat(_5430 & _5434) : max(_5429, _5433);
                                uint _5455 = asuint(_5453);
                                precise float _5467 = ((((_5455 | _5438) & 2147483647u) == 0u) ? asfloat(_5455 & _5438) : max(_5453, _5437)) + asfloat(_5377);
                                uint _5515;
                                if (((0.0f < _5392) || (0.0f > _5392)) ? false : true)
                                {
                                    _5515 = 0u;
                                }
                                else
                                {
                                    precise float _5472 = _5074 - _1157;
                                    precise float _5473 = _5472 * _1159;
                                    float4 _5494 = asfloat(uint4(_113, _113, _113, heap_ByteAddressBuffer(_1138).Load<uint>(((min((_1140 + 2704u), 2147483584u) >> 2u) + 3u) * 4)));
                                    float _5495 = _5494.w;
                                    precise float _5496 = (-0.0500000007450580596923828125f) + asfloat(uint4(_113, _113, _113, heap_ByteAddressBuffer(_1138).Load<uint>(((min((_1140 + 2096u), 2147483584u) >> 2u) + 3u) * 4))).w;
                                    precise float _5497 = clamp(((_5472 == 0.0f) || _2319) ? 0.0f : _5473, 0.0f, 1.0f) - _5496;
                                    precise float _5498 = (-0.0f) - _5497;
                                    precise float _5499 = 20.0f * _5498;
                                    precise float _5502 = ((_5498 == 0.0f) ? 0.0f : _5499) + 1.0f;
                                    float _5503 = clamp(_5502, 0.0f, 1.0f);
                                    precise float _5504 = _5503 * _5392;
                                    float _5508 = ((_5503 == 0.0f) || (_5392 == 0.0f)) ? 0.0f : _5504;
                                    precise float _5509 = _5495 * _5508;
                                    _5515 = asuint(((_5495 == 0.0f) || (_5508 == 0.0f)) ? 0.0f : _5509);
                                }
                                float _5516 = asfloat(_5515);
                                precise float _5517 = _3485 * _5516;
                                bool _5518 = _5516 == 0.0f;
                                float _5520 = (_3520 || _5518) ? 0.0f : _5517;
                                uint _5521 = asuint(_5520);
                                precise float _5522 = _3484 * _5516;
                                float _5524 = (_3515 || _5518) ? 0.0f : _5522;
                                uint _5525 = asuint(_5524);
                                precise float _5526 = _3483 * _5516;
                                float _5528 = (_3509 || _5518) ? 0.0f : _5526;
                                uint _5529 = asuint(_5528);
                                precise float _5530 = _1124 + _5059;
                                precise float _5531 = _1125 + _5058;
                                precise float _5532 = _1126 + _5060;
                                uint _5534 = asuint(mad(_3502, _5516, mad(_3281, _5425, asfloat(_5370))));
                                float _5541 = (((_5529 | _5525) & 2147483647u) == 0u) ? asfloat(_5529 & _5525) : max(_5528, _5524);
                                uint _5543 = asuint(_5541);
                                uint _5551 = asuint(mad(_3501, _5516, mad(_3280, _5425, asfloat(_5371))));
                                precise float _5552 = _5531 * _3549;
                                precise float _5556 = _5530 * _3549;
                                bool _5557 = _5530 == 0.0f;
                                precise float _5560 = _5532 * _3549;
                                precise float _5564 = _5467 + ((((_5543 | _5521) & 2147483647u) == 0u) ? asfloat(_5543 & _5521) : max(_5541, _5520));
                                uint _5566 = asuint(mad(_3500, _5516, mad(_3279, _5425, asfloat(_5372))));
                                float _5568 = clamp(mad(((_5531 == 0.0f) || _3561) ? 0.0f : _5552, 0.5f, 0.5f), 0.0f, 1.0f);
                                float _5570 = clamp(mad((_5557 || _3561) ? 0.0f : _5556, 0.5f, 0.5f), 0.0f, 1.0f);
                                float _5572 = clamp(mad(((_5532 == 0.0f) || _3561) ? 0.0f : _5560, 0.5f, 0.5f), 0.0f, 1.0f);
                                precise float _5573 = _5564 + _5187;
                                uint _5574 = asuint(_5573);
                                uint _5579 = asuint(mad(_3485, _5516, mad(_3210, _5425, asfloat(_5375))));
                                uint _5581 = asuint(mad(_3484, _5516, mad(_3209, _5425, asfloat(_5374))));
                                uint _5583 = asuint(mad(_3483, _5516, mad(_3208, _5425, asfloat(_5373))));
                                uint _5585 = asuint(mad(_2938, _5564, (_3012 || (_5187 == 0.0f)) ? 0.0f : _5211));
                                uint _6153;
                                uint _6154;
                                uint _6155;
                                uint _6156;
                                uint _6157;
                                uint _6158;
                                uint _6159;
                                uint _6160;
                                uint _6161;
                                uint _6162;
                                uint _6163;
                                uint _6164;
                                uint _6165;
                                bool _13234;
                                bool _13449;
                                if ((0.0f < _5572) ? ((0.0f < _5570) ? ((0.0f < _5568) ? false : true) : true) : true)
                                {
                                    _6153 = _5534;
                                    _6154 = _5551;
                                    _6155 = _5566;
                                    _6156 = _5583;
                                    _6157 = _5581;
                                    _6158 = _5579;
                                    _6159 = _5157;
                                    _6160 = _5162;
                                    _6161 = _5167;
                                    _6162 = _5585;
                                    _6163 = _5574;
                                    _6164 = _5574;
                                    _6165 = 0u;
                                    _13449 = _13445;
                                    _13234 = true;
                                }
                                else
                                {
                                    uint _13361;
                                    uint _13363;
                                    uint _13365;
                                    uint _13367;
                                    uint _13369;
                                    uint _13371;
                                    uint _13373;
                                    uint _13375;
                                    uint _13377;
                                    uint _13379;
                                    uint _13381;
                                    uint _13383;
                                    uint _13385;
                                    bool _13448;
                                    bool _13455;
                                    if ((1.0f > _5572) ? ((1.0f > _5568) ? ((1.0f > _5570) ? false : true) : true) : true)
                                    {
                                        _13361 = _5534;
                                        _13363 = _5551;
                                        _13365 = _5566;
                                        _13367 = _5583;
                                        _13369 = _5581;
                                        _13371 = _5579;
                                        _13373 = _5157;
                                        _13375 = _5162;
                                        _13377 = _5167;
                                        _13379 = _5585;
                                        _13381 = _5574;
                                        _13383 = _5574;
                                        _13385 = 0u;
                                        _13448 = _13445;
                                        _13455 = true;
                                    }
                                    else
                                    {
                                        precise float _5595 = _3467 * _5570;
                                        bool _5596 = _3467 == 0.0f;
                                        precise float _5600 = _3467 * _5568;
                                        precise float _5604 = _3467 * _5572;
                                        precise float _5608 = _3467 + (-1.0f);
                                        uint _5609 = asuint(_5608);
                                        float _5613 = float(uint((_5596 || (_5570 == 0.0f)) ? 0.0f : _5595));
                                        float _5615 = float(uint((_5596 || (_5568 == 0.0f)) ? 0.0f : _5600));
                                        float _5617 = float(uint((_5596 || (_5572 == 0.0f)) ? 0.0f : _5604));
                                        uint _5620 = _5609 | asuint(_5613);
                                        uint _5626 = _5609 | asuint(_5615);
                                        uint _5632 = _5609 | asuint(_5617);
                                        precise float _5637 = (((_5632 & 2147483647u) == 0u) ? asfloat(_5632) : min(_5608, _5617)) * 2.0f;
                                        uint _5638 = uint(((_5620 & 2147483647u) == 0u) ? asfloat(_5620) : min(_5608, _5613));
                                        uint _5639 = uint(((_5626 & 2147483647u) == 0u) ? asfloat(_5626) : min(_5608, _5615));
                                        uint _5640 = uint(_5637);
                                        uint _5644;
                                        uint _5646;
                                        uint _5648;
                                        uint _5650;
                                        uint _5652;
                                        uint _5654;
                                        uint _5656;
                                        uint _5658;
                                        uint _5660;
                                        uint _5662;
                                        uint _5664;
                                        uint _5666;
                                        uint _5668;
                                        bool _13236;
                                        uint _13266;
                                        uint _13268;
                                        uint _13270;
                                        uint _13272;
                                        uint _13274;
                                        uint _13276;
                                        uint _13278;
                                        uint _13280;
                                        uint _13282;
                                        uint _13284;
                                        uint _13286;
                                        uint _13288;
                                        uint _13290;
                                        bool _13447;
                                        uint _5641 = 0u;
                                        uint _5643 = _5534;
                                        uint _5645 = _5551;
                                        uint _5647 = _5566;
                                        uint _5649 = _5583;
                                        uint _5651 = _5581;
                                        uint _5653 = _5579;
                                        uint _5655 = _5157;
                                        uint _5657 = _5162;
                                        uint _5659 = _5167;
                                        uint _5661 = _5585;
                                        uint _5663 = _5574;
                                        uint _5665 = _5574;
                                        uint _5667 = 0u;
                                        uint _5685;
                                        bool _5686;
                                        for (;;)
                                        {
                                            _5685 = WaveActiveBitOr(asuint(heap_Texture3D_float4(min(asuint(asfloat(table_lists.Load<uint>((min((((_163 + 2944u) >> 5u) << 2u), 2147483584u) >> 2u) * 4))), 999999u)).Load(int4(uint3(_5638, _5639, _5641 + _5640), 0u)).x));
                                            _5686 = _5685 == 0u;
                                            if (_5686)
                                            {
                                                _5644 = _5643;
                                                _5646 = _5645;
                                                _5648 = _5647;
                                                _5650 = _5649;
                                                _5652 = _5651;
                                                _5654 = _5653;
                                                _5656 = _5655;
                                                _5658 = _5657;
                                                _5660 = _5659;
                                                _5662 = _5661;
                                                _5664 = _5663;
                                                _5666 = _5665;
                                                _5668 = _5667;
                                            }
                                            else
                                            {
                                                uint _5687 = _5641 << 5u;
                                                uint _5691;
                                                uint _5693;
                                                uint _5695;
                                                uint _5709;
                                                uint _5711;
                                                uint _5713;
                                                uint _5715;
                                                uint _5717;
                                                uint _5697;
                                                uint _5699;
                                                uint _5701;
                                                uint _5703;
                                                uint _5705;
                                                uint _5707;
                                                bool _13238;
                                                bool _13446;
                                                uint _5688 = 0u;
                                                uint _5690 = _5643;
                                                uint _5692 = _5645;
                                                uint _5694 = _5647;
                                                uint _5696 = _5649;
                                                uint _5698 = _5651;
                                                uint _5700 = _5653;
                                                uint _5702 = _5655;
                                                uint _5704 = _5657;
                                                uint _5706 = _5659;
                                                uint _5708 = _5661;
                                                uint _5710 = _5663;
                                                uint _5712 = _5665;
                                                uint _5714 = _5667;
                                                uint _5716 = _5685;
                                                uint _5718;
                                                uint _5722;
                                                float _5737;
                                                float _5738;
                                                float _5739;
                                                uint _5773;
                                                uint _5782;
                                                uint _5791;
                                                uint _5927;
                                                bool _5930;
                                                float _5947;
                                                float _5955;
                                                float _5962;
                                                for (;;)
                                                {
                                                    _5718 = WaveReadLaneFirst(_5716);
                                                    uint _5719 = firstbitlow(_5718);
                                                    uint _5720 = _5719 + _5687;
                                                    _5722 = _5720 * 9u;
                                                    float4 _5736 = heap_Buffer_float4(min(asuint(asfloat(table_lists.Load<uint>((min((((_163 + 544u) >> 5u) << 2u), 2147483584u) >> 2u) * 4))), 999999u)).Load(min(((_5720 << 1u) | 1u), 134217727u));
                                                    _5737 = _5736.x;
                                                    _5738 = _5736.y;
                                                    _5739 = _5736.z;
                                                    uint _5741 = (_5722 + 1443u) << 4u;
                                                    _5773 = asuint(asfloat(heap_ByteAddressBuffer(_3451).Load<uint>((min((_3453 + ((_5741 + 16u) & 4294967292u)), 2147483584u) >> 2u) * 4)));
                                                    _5782 = asuint(asfloat(heap_ByteAddressBuffer(_3451).Load<uint>((min((_3453 + ((_5741 + 24u) & 4294967292u)), 2147483584u) >> 2u) * 4)));
                                                    _5791 = asuint(asfloat(heap_ByteAddressBuffer(_3451).Load<uint>((min((_3453 + ((_5741 + 28u) & 4294967292u)), 2147483584u) >> 2u) * 4)));
                                                    uint _5793 = (_5722 + 1448u) << 4u;
                                                    float _5800 = asfloat(heap_ByteAddressBuffer(_3451).Load<uint>((min((_3453 + (_5793 & 4294967292u)), 2147483584u) >> 2u) * 4));
                                                    float _5808 = asfloat(heap_ByteAddressBuffer(_3451).Load<uint>((min((_3453 + ((_5793 + 4u) & 4294967292u)), 2147483584u) >> 2u) * 4));
                                                    float _5816 = asfloat(heap_ByteAddressBuffer(_3451).Load<uint>((min((_3453 + ((_5793 + 8u) & 4294967292u)), 2147483584u) >> 2u) * 4));
                                                    float _5888 = asfloat(heap_ByteAddressBuffer(_3451).Load<uint>((min((_3453 + ((_5793 + 56u) & 4294967292u)), 2147483584u) >> 2u) * 4));
                                                    precise float _5898 = _5530 - asfloat(heap_ByteAddressBuffer(_3451).Load<uint>((min((_3453 + (_5741 & 4294967292u)), 2147483584u) >> 2u) * 4));
                                                    precise float _5899 = _5531 - asfloat(heap_ByteAddressBuffer(_3451).Load<uint>((min((_3453 + ((_5741 + 4u) & 4294967292u)), 2147483584u) >> 2u) * 4));
                                                    precise float _5900 = _5532 - asfloat(heap_ByteAddressBuffer(_3451).Load<uint>((min((_3453 + ((_5741 + 8u) & 4294967292u)), 2147483584u) >> 2u) * 4));
                                                    precise float _5901 = _5816 * _5898;
                                                    bool _5903 = _5898 == 0.0f;
                                                    precise float _5906 = _5808 * _5898;
                                                    precise float _5913 = _5800 * _5898;
                                                    float _5922 = mad(asfloat(heap_ByteAddressBuffer(_3451).Load<uint>((min((_3453 + ((_5793 + 40u) & 4294967292u)), 2147483584u) >> 2u) * 4)), _5900, mad(asfloat(heap_ByteAddressBuffer(_3451).Load<uint>((min((_3453 + ((_5793 + 24u) & 4294967292u)), 2147483584u) >> 2u) * 4)), _5899, ((_5816 == 0.0f) || _5903) ? 0.0f : _5901));
                                                    float _5923 = mad(asfloat(heap_ByteAddressBuffer(_3451).Load<uint>((min((_3453 + ((_5793 + 36u) & 4294967292u)), 2147483584u) >> 2u) * 4)), _5900, mad(asfloat(heap_ByteAddressBuffer(_3451).Load<uint>((min((_3453 + ((_5793 + 20u) & 4294967292u)), 2147483584u) >> 2u) * 4)), _5899, ((_5808 == 0.0f) || _5903) ? 0.0f : _5906));
                                                    _5927 = 1u << ((_5719 & 31u) & 31u);
                                                    float _5928 = mad(asfloat(heap_ByteAddressBuffer(_3451).Load<uint>((min((_3453 + ((_5793 + 32u) & 4294967292u)), 2147483584u) >> 2u) * 4)), _5900, mad(asfloat(heap_ByteAddressBuffer(_3451).Load<uint>((min((_3453 + ((_5793 + 16u) & 4294967292u)), 2147483584u) >> 2u) * 4)), _5899, ((_5800 == 0.0f) || _5903) ? 0.0f : _5913));
                                                    _5930 = ((_5791 >> 2u) & 1u) != 1u;
                                                    precise float _5931 = (-0.0f) - _5888;
                                                    float _5932 = mad(_5931, _5923, mad(asfloat(heap_ByteAddressBuffer(_3451).Load<uint>((min((_3453 + ((_5793 + 52u) & 4294967292u)), 2147483584u) >> 2u) * 4)), _5922, 1.0f));
                                                    precise float _5933 = 4.0f * _5923;
                                                    precise float _5936 = _5932 * _5932;
                                                    float _5937 = asfloat(((_5888 < 0.0f) || (_5888 > 0.0f)) ? asuint(_5888) : 953267991u);
                                                    precise float _5939 = _5937 + _5937;
                                                    precise float _5941 = 1.0f / _5939;
                                                    precise float _5942 = sqrt(mad((_5923 == 0.0f) ? 0.0f : _5933, _5937, _5936)) - _5932;
                                                    precise float _5943 = _5942 * _5941;
                                                    _5947 = ((_5942 == 0.0f) || (_5941 == 0.0f)) ? 0.0f : _5943;
                                                    precise float _5950 = 1.0f / mad(_5947, _5888, 1.0f);
                                                    precise float _5951 = _5922 * _5950;
                                                    _5955 = ((_5922 == 0.0f) || (_5950 == 0.0f)) ? 0.0f : _5951;
                                                    precise float _5957 = 1.0f / mad(asfloat(heap_ByteAddressBuffer(_3451).Load<uint>((min((_3453 + ((_5793 + 48u) & 4294967292u)), 2147483584u) >> 2u) * 4)), _5955, mad(_5947, asfloat(heap_ByteAddressBuffer(_3451).Load<uint>((min((_3453 + ((_5793 + 60u) & 4294967292u)), 2147483584u) >> 2u) * 4)), 1.0f));
                                                    precise float _5958 = _5928 * _5957;
                                                    _5962 = ((_5928 == 0.0f) || (_5957 == 0.0f)) ? 0.0f : _5958;
                                                    uint _5978;
                                                    uint _5979;
                                                    uint _5980;
                                                    if (_5930)
                                                    {
                                                        precise float _5972 = _5947 * _5947;
                                                        uint _5977 = (1.0f > sqrt(mad(_5962, _5962, mad(_5955, _5955, _5972)))) ? 1065353216u : 0u;
                                                        _5978 = _5977;
                                                        _5979 = _5977;
                                                        _5980 = _5977;
                                                    }
                                                    else
                                                    {
                                                        _5978 = (abs(_5955) < 1.0f) ? 1065353216u : 0u;
                                                        _5979 = (abs(_5947) < 1.0f) ? 1065353216u : 0u;
                                                        _5980 = (abs(_5962) < 1.0f) ? 1065353216u : 0u;
                                                    }
                                                    float _5982 = asfloat(_5980);
                                                    precise float _5983 = 0.0039215688593685626983642578125f * _5982;
                                                    float _5985 = (_5982 == 0.0f) ? 0.0f : _5983;
                                                    float _5989 = mad(0.0f, spvUnpackHalf2x16(_5773).x, 0.0f);
                                                    float _5992 = asfloat(_5979);
                                                    precise float _5993 = _5985 * _5992;
                                                    float _5997 = ((_5985 == 0.0f) || (_5992 == 0.0f)) ? 0.0f : _5993;
                                                    float _6001 = mad(0.0f, spvUnpackHalf2x16(_5782 >> 16u).x, 0.0f);
                                                    float _6003 = asfloat(_5978);
                                                    precise float _6004 = _5997 * _6003;
                                                    float _6008 = ((_5997 == 0.0f) || (_6003 == 0.0f)) ? 0.0f : _6004;
                                                    float _6019 = float(asuint(asfloat(heap_ByteAddressBuffer(_3451).Load<uint>((min((_3453 + ((((_5722 + 1447u) << 4u) | 12u) & 4294967292u)), 2147483584u) >> 2u) * 4))) & 255u);
                                                    precise float _6022 = _6008 * _6019;
                                                    float _6026 = ((_6008 == 0.0f) || (_6019 == 0.0f)) ? 0.0f : _6022;
                                                    _5717 = _5927 ^ _5718;
                                                    precise float _6030 = _6026 * _5739;
                                                    bool _6031 = _6026 == 0.0f;
                                                    float _6034 = (_6031 || (_5739 == 0.0f)) ? 0.0f : _6030;
                                                    precise float _6036 = _6026 * _5738;
                                                    float _6039 = (_6031 || (_5738 == 0.0f)) ? 0.0f : _6036;
                                                    precise float _6041 = _6026 * _5737;
                                                    float _6044 = (_6031 || (_5737 == 0.0f)) ? 0.0f : _6041;
                                                    uint _6118;
                                                    uint _6119;
                                                    uint _6120;
                                                    uint _6121;
                                                    uint _6122;
                                                    uint _6123;
                                                    if ((_5791 & 3u) == 0u)
                                                    {
                                                        _5697 = _5696;
                                                        _5699 = _5698;
                                                        _5701 = _5700;
                                                        _5703 = _5702;
                                                        _5705 = _5704;
                                                        _5707 = _5706;
                                                        _6118 = asuint(_6044);
                                                        _6119 = asuint(_6039);
                                                        _6120 = asuint(_6034);
                                                        _6121 = asuint(_6001);
                                                        _6122 = asuint(_5989);
                                                        _6123 = 0u;
                                                    }
                                                    else
                                                    {
                                                        precise float _6046 = 1.0f - _6026;
                                                        precise float _6048 = _6044 - asfloat(_5694);
                                                        precise float _6050 = _6039 - asfloat(_5692);
                                                        precise float _6052 = _6034 - asfloat(_5690);
                                                        precise float _6054 = _5989 - asfloat(_5712);
                                                        precise float _6056 = _6001 - asfloat(_5708);
                                                        float _6057 = asfloat(_5706);
                                                        precise float _6058 = _6046 * _6057;
                                                        bool _6059 = _6046 == 0.0f;
                                                        float _6064 = asfloat(_5704);
                                                        precise float _6065 = _6046 * _6064;
                                                        float _6070 = asfloat(_5702);
                                                        precise float _6071 = _6046 * _6070;
                                                        precise float _6077 = 0.0f - asfloat(_5710);
                                                        precise float _6078 = (-0.0f) - _6026;
                                                        float _6079 = asfloat(_5696);
                                                        float _6082 = asfloat(_5698);
                                                        float _6085 = asfloat(_5700);
                                                        precise float _6088 = _6048 * _6026;
                                                        precise float _6093 = _6050 * _6026;
                                                        precise float _6098 = _6052 * _6026;
                                                        precise float _6103 = _6054 * _6026;
                                                        precise float _6108 = _6056 * _6026;
                                                        precise float _6113 = _6077 * _6026;
                                                        _5697 = asuint(mad(_6078, _6079, _6079));
                                                        _5699 = asuint(mad(_6078, _6082, _6082));
                                                        _5701 = asuint(mad(_6078, _6085, _6085));
                                                        _5703 = asuint((_6059 || (_6070 == 0.0f)) ? 0.0f : _6071);
                                                        _5705 = asuint((_6059 || (_6064 == 0.0f)) ? 0.0f : _6065);
                                                        _5707 = asuint((_6059 || (_6057 == 0.0f)) ? 0.0f : _6058);
                                                        _6118 = asuint(((_6048 == 0.0f) || _6031) ? 0.0f : _6088);
                                                        _6119 = asuint(((_6050 == 0.0f) || _6031) ? 0.0f : _6093);
                                                        _6120 = asuint(((_6052 == 0.0f) || _6031) ? 0.0f : _6098);
                                                        _6121 = asuint(((_6056 == 0.0f) || _6031) ? 0.0f : _6108);
                                                        _6122 = asuint(((_6054 == 0.0f) || _6031) ? 0.0f : _6103);
                                                        _6123 = asuint(((_6077 == 0.0f) || _6031) ? 0.0f : _6113);
                                                    }
                                                    float _6124 = asfloat(_5714);
                                                    precise float _6125 = (-1.0f) + _6124;
                                                    precise float _6126 = 1.0f - _6124;
                                                    precise float _6129 = asfloat(_5712) + asfloat(_6122);
                                                    _5713 = asuint(_6129);
                                                    precise float _6132 = asfloat(_5708) + asfloat(_6121);
                                                    _5709 = asuint(_6132);
                                                    precise float _6135 = asfloat(_5690) + asfloat(_6120);
                                                    _5691 = asuint(_6135);
                                                    precise float _6136 = 0.0322580635547637939453125f * _6125;
                                                    precise float _6141 = asfloat(_5692) + asfloat(_6119);
                                                    _5693 = asuint(_6141);
                                                    precise float _6144 = asfloat(_5694) + asfloat(_6118);
                                                    _5695 = asuint(_6144);
                                                    precise float _6147 = asfloat(_6123) + asfloat(_5710);
                                                    _5711 = asuint(_6147);
                                                    _5715 = asuint(mad(mad((_6125 == 0.0f) ? 0.0f : _6136, float(((_5791 >> 8u) & 31u) & 255u), _6126), _6026, _6124));
                                                    if (_5718 == _5927)
                                                    {
                                                        _13446 = false;
                                                        _13238 = false;
                                                        break;
                                                    }
                                                    else
                                                    {
                                                        uint _5689 = _5688 + 1u;
                                                        if (_5689 < 4096u)
                                                        {
                                                            _5688 = _5689;
                                                            _5690 = _5691;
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
                                                            continue;
                                                        }
                                                        else
                                                        {
                                                            _13446 = true;
                                                            _13238 = true;
                                                            break;
                                                        }
                                                    }
                                                }
                                                if (_13238)
                                                {
                                                    _13447 = _13446;
                                                    _13236 = false;
                                                    _13266 = _113;
                                                    _13268 = _113;
                                                    _13270 = _113;
                                                    _13272 = _113;
                                                    _13274 = _113;
                                                    _13276 = _113;
                                                    _13278 = _113;
                                                    _13280 = _113;
                                                    _13282 = _113;
                                                    _13284 = _113;
                                                    _13286 = _113;
                                                    _13288 = _113;
                                                    _13290 = _113;
                                                    break;
                                                }
                                                _5644 = _5691;
                                                _5646 = _5693;
                                                _5648 = _5695;
                                                _5650 = _5697;
                                                _5652 = _5699;
                                                _5654 = _5701;
                                                _5656 = _5703;
                                                _5658 = _5705;
                                                _5660 = _5707;
                                                _5662 = _5709;
                                                _5664 = _5711;
                                                _5666 = _5713;
                                                _5668 = _5715;
                                            }
                                            uint _5642 = _5641 + 1u;
                                            if (_5642 == 2u)
                                            {
                                                _13447 = _13445;
                                                _13236 = true;
                                                _13266 = _5644;
                                                _13268 = _5646;
                                                _13270 = _5648;
                                                _13272 = _5650;
                                                _13274 = _5652;
                                                _13276 = _5654;
                                                _13278 = _5656;
                                                _13280 = _5658;
                                                _13282 = _5660;
                                                _13284 = _5662;
                                                _13286 = _5664;
                                                _13288 = _5666;
                                                _13290 = _5668;
                                                break;
                                            }
                                            else
                                            {
                                                _5641 = _5642;
                                                _5643 = _5644;
                                                _5645 = _5646;
                                                _5647 = _5648;
                                                _5649 = _5650;
                                                _5651 = _5652;
                                                _5653 = _5654;
                                                _5655 = _5656;
                                                _5657 = _5658;
                                                _5659 = _5660;
                                                _5661 = _5662;
                                                _5663 = _5664;
                                                _5665 = _5666;
                                                _5667 = _5668;
                                                continue;
                                            }
                                        }
                                        uint _13360;
                                        uint _13362;
                                        uint _13364;
                                        uint _13366;
                                        uint _13368;
                                        uint _13370;
                                        uint _13372;
                                        uint _13374;
                                        uint _13376;
                                        uint _13378;
                                        uint _13380;
                                        uint _13382;
                                        uint _13384;
                                        bool _13454;
                                        if (_13236)
                                        {
                                            _13360 = _13266;
                                            _13362 = _13268;
                                            _13364 = _13270;
                                            _13366 = _13272;
                                            _13368 = _13274;
                                            _13370 = _13276;
                                            _13372 = _13278;
                                            _13374 = _13280;
                                            _13376 = _13282;
                                            _13378 = _13284;
                                            _13380 = _13286;
                                            _13382 = _13288;
                                            _13384 = _13290;
                                            _13454 = true;
                                        }
                                        else
                                        {
                                            _13360 = _113;
                                            _13362 = _113;
                                            _13364 = _113;
                                            _13366 = _113;
                                            _13368 = _113;
                                            _13370 = _113;
                                            _13372 = _113;
                                            _13374 = _113;
                                            _13376 = _113;
                                            _13378 = _113;
                                            _13380 = _113;
                                            _13382 = _113;
                                            _13384 = _113;
                                            _13454 = false;
                                        }
                                        _13361 = _13360;
                                        _13363 = _13362;
                                        _13365 = _13364;
                                        _13367 = _13366;
                                        _13369 = _13368;
                                        _13371 = _13370;
                                        _13373 = _13372;
                                        _13375 = _13374;
                                        _13377 = _13376;
                                        _13379 = _13378;
                                        _13381 = _13380;
                                        _13383 = _13382;
                                        _13385 = _13384;
                                        _13448 = _13447;
                                        _13455 = _13454;
                                    }
                                    _6153 = _13361;
                                    _6154 = _13363;
                                    _6155 = _13365;
                                    _6156 = _13367;
                                    _6157 = _13369;
                                    _6158 = _13371;
                                    _6159 = _13373;
                                    _6160 = _13375;
                                    _6161 = _13377;
                                    _6162 = _13379;
                                    _6163 = _13381;
                                    _6164 = _13383;
                                    _6165 = _13385;
                                    _13449 = _13448;
                                    _13234 = _13455;
                                }
                                uint _13352;
                                uint _13353;
                                uint _13354;
                                uint _13355;
                                uint _13356;
                                uint _13357;
                                uint _13358;
                                uint _13359;
                                bool _13453;
                                if (_13234)
                                {
                                    bool _6167 = 0.0f == asfloat(_6165);
                                    uint _6897;
                                    uint _6898;
                                    uint _6899;
                                    uint _6900;
                                    uint _6901;
                                    if (_6167 ? false : true)
                                    {
                                        _6897 = asuint(_5209);
                                        _6898 = _6159;
                                        _6899 = 0u;
                                        _6900 = 0u;
                                        _6901 = 0u;
                                    }
                                    else
                                    {
                                        float _6169 = asfloat(_6163);
                                        precise float _6170 = 1.0f / _6169;
                                        float _6172 = asfloat(_6164);
                                        precise float _6173 = _6170 * _6172;
                                        bool _6174 = _6170 == 0.0f;
                                        uint _6187 = asuint(asfloat(table_lists.Load<uint>((min((((_81 + 448u) >> 5u) << 2u), 2147483584u) >> 2u) * 4)));
                                        bool _6189 = (_6187 >> 31u) != 0u;
                                        uint _6190 = min((_6189 ? 606783u : _6187), 999999u);
                                        uint _6192 = _6189 ? (_6187 << 4u) : 0u;
                                        uint _6197 = min((_6192 + 528u), 2147483584u) >> 2u;
                                        float4 _6210 = asfloat(uint4(heap_ByteAddressBuffer(_6190).Load<uint>((_6197) * 4), heap_ByteAddressBuffer(_6190).Load<uint>((_6197 + 1u) * 4), heap_ByteAddressBuffer(_6190).Load<uint>((_6197 + 2u) * 4), heap_ByteAddressBuffer(_6190).Load<uint>((_6197 + 3u) * 4)));
                                        float _6211 = _6210.x;
                                        uint _6217 = min((_6192 + 544u), 2147483584u) >> 2u;
                                        float4 _6230 = asfloat(uint4(heap_ByteAddressBuffer(_6190).Load<uint>((_6217) * 4), heap_ByteAddressBuffer(_6190).Load<uint>((_6217 + 1u) * 4), heap_ByteAddressBuffer(_6190).Load<uint>((_6217 + 2u) * 4), heap_ByteAddressBuffer(_6190).Load<uint>((_6217 + 3u) * 4)));
                                        float _6231 = _6230.x;
                                        uint _6237 = min((_6192 + 560u), 2147483584u) >> 2u;
                                        float4 _6250 = asfloat(uint4(heap_ByteAddressBuffer(_6190).Load<uint>((_6237) * 4), heap_ByteAddressBuffer(_6190).Load<uint>((_6237 + 1u) * 4), heap_ByteAddressBuffer(_6190).Load<uint>((_6237 + 2u) * 4), heap_ByteAddressBuffer(_6190).Load<uint>((_6237 + 3u) * 4)));
                                        float _6251 = _6250.x;
                                        precise float _6255 = _6211 * _5530;
                                        precise float _6259 = _6231 * _5530;
                                        precise float _6263 = _6251 * _5530;
                                        precise float _6273 = _6210.w + mad(_6210.z, _5532, mad(_6210.y, _5531, ((_6211 == 0.0f) || _5557) ? 0.0f : _6255));
                                        precise float _6275 = _6230.w + mad(_6230.z, _5532, mad(_6230.y, _5531, ((_6231 == 0.0f) || _5557) ? 0.0f : _6259));
                                        float _6277 = asfloat(_6162);
                                        precise float _6278 = _6170 * _6277;
                                        uint _6282 = asuint((_6174 || (_6277 == 0.0f)) ? 0.0f : _6278);
                                        float _6283 = mad(_6273, 2.0f, -1.0f);
                                        uint _6284 = asuint(_6283);
                                        float _6285 = mad(_6275, 2.0f, -1.0f);
                                        bool _6288 = _6167 && (_5030 && _2610);
                                        bool _6289 = (0.0f < _6169) && _6288;
                                        uint _6291 = _6289 ? asuint((_6174 || (_6172 == 0.0f)) ? 0.0f : _6173) : 1065353216u;
                                        precise float _6292 = _6250.w + mad(_6250.z, _5532, mad(_6250.y, _5531, ((_6251 == 0.0f) || _5557) ? 0.0f : _6263));
                                        bool _6294 = abs(_6283) > 1.0f;
                                        bool _6296 = abs(_6285) > 1.0f;
                                        uint _6297 = 2147483647u & _6284;
                                        uint _6298 = 2147483647u & asuint(_6285);
                                        bool _6300 = _6296 ? _2324 : (_6294 && _2324);
                                        uint _6301 = _6300 ? 0u : asuint(_6275);
                                        uint _6302 = _6300 ? 1065353216u : asuint(_6273);
                                        uint _6343;
                                        uint _6344;
                                        uint _6345;
                                        uint _6346;
                                        if (_6296 || _6294)
                                        {
                                            _6343 = _6302;
                                            _6344 = _6301;
                                            _6345 = _6300 ? 0u : _6282;
                                            _6346 = _6300 ? 0u : _6284;
                                        }
                                        else
                                        {
                                            float4 _6320 = heap_Texture2D_float4(min(asuint(asfloat(table_lists.Load<uint>((min((((_163 + 3104u) >> 5u) << 2u), 2147483584u) >> 2u) * 4))), 999999u)).SampleLevel(_51, float2(asfloat(_6302), asfloat(_6301)), 1.0f);
                                            precise float _6337 = (-0.89999997615814208984375f) + ((((_6297 | _6298) & 2147483647u) == 0u) ? asfloat(_6297 & _6298) : max(asfloat(_6297), asfloat(_6298)));
                                            precise float _6338 = 10.0f * _6337;
                                            _6343 = asuint(clamp((_6337 == 0.0f) ? 0.0f : _6338, 0.0f, 1.0f));
                                            _6344 = asuint(_6320.x);
                                            _6345 = asuint(_6320.y);
                                            _6346 = asuint(_6320.z);
                                        }
                                        precise float _6347 = 0.00012500000593718141317367553710938f * _5060;
                                        bool _6348 = _5060 == 0.0f;
                                        precise float _6352 = (-0.0f) - asfloat(_6344);
                                        float _6353 = mad(asfloat(_6345), _6292, _6352);
                                        float _6355 = log2(_6348 ? 0.0f : _6347);
                                        float _6359 = ((asuint(_6353) & 2147483647u) == 0u) ? 0.0f : max(0.0f, _6353);
                                        float _6361 = asfloat(_6156);
                                        float _6362 = asfloat(_6157);
                                        float _6363 = asfloat(_6158);
                                        float _6370 = (((_6156 | _6157) & 2147483647u) == 0u) ? asfloat(_6156 & _6157) : max(_6361, _6362);
                                        uint _6372 = asuint(_6370);
                                        precise float _6379 = _2753 + _2753;
                                        uint _6382 = _6346 | asuint(_6359);
                                        float _6386 = ((_6382 & 2147483647u) == 0u) ? asfloat(_6382) : min(asfloat(_6346), _6359);
                                        float4 _6394 = asfloat(uint4(_113, _113, _113, heap_ByteAddressBuffer(_1138).Load<uint>(((min((_1140 + 2144u), 2147483584u) >> 2u) + 3u) * 4)));
                                        float _6395 = _6394.w;
                                        float3 _6412 = asfloat(uint3(_113, _113, heap_ByteAddressBuffer(_1138).Load<uint>(((min((_1140 + 2576u), 2147483584u) >> 2u) + 2u) * 4)));
                                        float _6413 = _6412.z;
                                        float4 _6421 = asfloat(uint4(_113, _113, _113, heap_ByteAddressBuffer(_1138).Load<uint>(((min((_1140 + 2592u), 2147483584u) >> 2u) + 3u) * 4)));
                                        float _6422 = _6421.w;
                                        uint _6423 = 1224u + _2881;
                                        float _6430 = asfloat(heap_ByteAddressBuffer(_2869).Load<uint>((min(((_6423 < _2881) ? 1224u : _6423), 2147483584u) >> 2u) * 4));
                                        uint _6432 = 1996u + _2275;
                                        uint _6440 = 2000u + _2275;
                                        uint _6448 = 2004u + _2275;
                                        float _6455 = asfloat(heap_ByteAddressBuffer(_2263).Load<uint>((min(((_6448 < _2275) ? 2004u : _6448), 2147483584u) >> 2u) * 4));
                                        precise float _6456 = 0.25f * _6355;
                                        precise float _6459 = (-1.44269502162933349609375f) * _6386;
                                        uint _6465 = min((_1140 + 1088u), 2147483584u) >> 2u;
                                        float3 _6473 = asfloat(uint3(_113, heap_ByteAddressBuffer(_1138).Load<uint>((_6465 + 1u) * 4), heap_ByteAddressBuffer(_1138).Load<uint>((_6465 + 2u) * 4)));
                                        uint _6478 = min((_1140 + 1104u), 2147483584u) >> 2u;
                                        float3 _6488 = asfloat(uint3(heap_ByteAddressBuffer(_1138).Load<uint>((_6478) * 4), heap_ByteAddressBuffer(_1138).Load<uint>((_6478 + 1u) * 4), heap_ByteAddressBuffer(_1138).Load<uint>((_6478 + 2u) * 4)));
                                        float _6489 = _6488.x;
                                        float _6490 = _6488.y;
                                        float _6491 = _6488.z;
                                        uint _6500 = asuint(asfloat(table_lists.Load<uint>((min((((_163 + 704u) >> 5u) << 2u), 2147483584u) >> 2u) * 4)));
                                        bool _6502 = (_6500 >> 31u) != 0u;
                                        uint _6515 = _6502 ? (_6500 << 4u) : asuint(asfloat(view_shifts.Load<uint>((min((min(_6500, 2097151u) << 2u), 2147483584u) >> 2u) * 4)));
                                        uint _6516 = 8u + _6515;
                                        float _6523 = asfloat(heap_ByteAddressBuffer(min(_6502 ? 606783u : _6500, 999999u)).Load<uint>((min(((_6516 < _6515) ? 8u : _6516), 2147483584u) >> 2u) * 4));
                                        uint _6532 = asuint(asfloat(table_lists.Load<uint>((min((((_163 + 1024u) >> 5u) << 2u), 2147483584u) >> 2u) * 4)));
                                        bool _6534 = (_6532 >> 31u) != 0u;
                                        uint _6547 = _6534 ? (_6532 << 4u) : asuint(asfloat(view_shifts.Load<uint>((min((min(_6532, 2097151u) << 2u), 2147483584u) >> 2u) * 4)));
                                        uint _6548 = 240u + _6547;
                                        float _6555 = asfloat(heap_ByteAddressBuffer(min(_6534 ? 606783u : _6532, 999999u)).Load<uint>((min(((_6548 < _6547) ? 240u : _6548), 2147483584u) >> 2u) * 4));
                                        precise float _6566 = _6395 * _5060;
                                        float _6570 = clamp(((_6395 == 0.0f) || _6348) ? 0.0f : _6566, 0.0f, 1.0f);
                                        float _6571 = mad(asfloat(uint3(_113, _113, heap_ByteAddressBuffer(_1138).Load<uint>(((min((_1140 + 2368u), 2147483584u) >> 2u) + 2u) * 4))).z, (((_6372 | _6158) & 2147483647u) == 0u) ? asfloat(_6372 & _6158) : max(_6370, _6363), -1.0f);
                                        float4 _6585 = heap_Texture1D_float4(min(asuint(asfloat(table_lists.Load<uint>((min((((_163 + 3776u) >> 5u) << 2u), 2147483584u) >> 2u) * 4))), 999999u)).SampleLevel(_51, exp2((_6355 == 0.0f) ? 0.0f : _6456), 0.0f);
                                        float _6586 = _6585.x;
                                        float _6587 = _6585.y;
                                        float _6588 = _6585.z;
                                        float _6589 = asfloat(_5376);
                                        precise float _6590 = _6413 * _6589;
                                        bool _6592 = _6589 == 0.0f;
                                        float _6594 = ((_6413 == 0.0f) || _6592) ? 0.0f : _6590;
                                        float _6595 = mad(_6455, _5530, asfloat(heap_ByteAddressBuffer(_2263).Load<uint>((min(((_6432 < _2275) ? 1996u : _6432), 2147483584u) >> 2u) * 4)));
                                        float _6596 = mad(_6455, _5531, asfloat(heap_ByteAddressBuffer(_2263).Load<uint>((min(((_6440 < _2275) ? 2000u : _6440), 2147483584u) >> 2u) * 4)));
                                        precise float _6597 = _6571 * (-2.0f);
                                        float _6600 = clamp((_6571 == 0.0f) ? 0.0f : _6597, 0.0f, 1.0f);
                                        float _6601 = asfloat(_6161);
                                        precise float _6602 = _6422 * _6601;
                                        bool _6603 = _6422 == 0.0f;
                                        float _6606 = (_6603 || (_6601 == 0.0f)) ? 0.0f : _6602;
                                        float _6607 = asfloat(_6160);
                                        precise float _6608 = _6422 * _6607;
                                        float _6611 = (_6603 || (_6607 == 0.0f)) ? 0.0f : _6608;
                                        float _6612 = asfloat(_6159);
                                        precise float _6613 = _6422 * _6612;
                                        float _6616 = (_6603 || (_6612 == 0.0f)) ? 0.0f : _6613;
                                        float4 _6630 = heap_Texture2DArray_float4(min(asuint(asfloat(table_lists.Load<uint>((min((((_163 + 2240u) >> 5u) << 2u), 2147483584u) >> 2u) * 4))), 999999u)).SampleLevel(_51, float3(_6595, _6596, 0.0f), 0.0f);
                                        float _6632 = _6630.x;
                                        float _6633 = _6630.y;
                                        float _6634 = _6630.z;
                                        float4 _6647 = heap_Texture2DArray_float4(min(asuint(asfloat(table_lists.Load<uint>((min((((_163 + 2144u) >> 5u) << 2u), 2147483584u) >> 2u) * 4))), 999999u)).SampleLevel(_51, float3(_6595, _6596, 0.0f), 0.0f);
                                        float _6652 = asfloat(_6289 ? _6282 : _6162);
                                        precise float _6653 = _6600 * _6652;
                                        float _6657 = ((_6600 == 0.0f) || (_6652 == 0.0f)) ? 0.0f : _6653;
                                        precise float _6658 = exp2((_6386 == 0.0f) ? 0.0f : _6459) + _6473.y;
                                        float _6659 = clamp(_6658, 0.0f, 1.0f);
                                        precise float _6662 = _6473.z - _6659;
                                        precise float _6663 = (-0.0f) - _6657;
                                        float _6664 = mad(_6663, _6657, 1.0f);
                                        precise float _6665 = (-0.0f) - _6379;
                                        float _6668 = mad(_6662, asfloat(_6343), _6659);
                                        float _6671 = log2(mad(_6665, _6657, mad(_6657, _6657, 1.0f)));
                                        precise float _6672 = _6668 * _6589;
                                        float _6675 = ((_6668 == 0.0f) || _6592) ? 0.0f : _6672;
                                        precise float _6676 = (-0.25f) + _6668;
                                        precise float _6677 = _6489 * _6675;
                                        bool _6679 = _6675 == 0.0f;
                                        float _6681 = ((_6489 == 0.0f) || _6679) ? 0.0f : _6677;
                                        precise float _6682 = 1.33333337306976318359375f * _6676;
                                        float _6685 = clamp((_6676 == 0.0f) ? 0.0f : _6682, 0.0f, 1.0f);
                                        precise float _6686 = _6490 * _6675;
                                        float _6689 = ((_6490 == 0.0f) || _6679) ? 0.0f : _6686;
                                        precise float _6690 = _6491 * _6675;
                                        float _6693 = ((_6491 == 0.0f) || _6679) ? 0.0f : _6690;
                                        precise float _6694 = 1.5f * _6671;
                                        precise float _6697 = _5209 * _6685;
                                        bool _6699 = _6685 == 0.0f;
                                        float _6701 = ((_5209 == 0.0f) || _6699) ? 0.0f : _6697;
                                        precise float _6703 = _5201 * _6685;
                                        float _6706 = ((_5201 == 0.0f) || _6699) ? 0.0f : _6703;
                                        precise float _6708 = _5205 * _6685;
                                        float _6711 = ((_5205 == 0.0f) || _6699) ? 0.0f : _6708;
                                        float _6714 = min(_6701, 0.0f);
                                        bool _6722 = (asuint(_6430) & 2147483647u) > 2139095040u;
                                        float _6724 = (((asuint(_6701) & 2147483647u) > 2139095040u) || _6722) ? min(_6714, _6430) : max(_6714, min(max(_6701, 0.0f), _6430));
                                        float _6725 = min(_6706, 0.0f);
                                        float _6733 = (((asuint(_6706) & 2147483647u) > 2139095040u) || _6722) ? min(_6725, _6430) : max(_6725, min(max(_6706, 0.0f), _6430));
                                        float _6734 = min(_6711, 0.0f);
                                        float _6742 = (((asuint(_6711) & 2147483647u) > 2139095040u) || _6722) ? min(_6734, _6430) : max(_6734, min(max(_6711, 0.0f), _6430));
                                        precise float _6743 = _6724 * _6589;
                                        float _6746 = ((_6724 == 0.0f) || _6592) ? 0.0f : _6743;
                                        precise float _6748 = _6733 * _6589;
                                        precise float _6752 = _6742 * _6589;
                                        precise float _6756 = 1.0f / exp2((_6671 == 0.0f) ? 0.0f : _6694);
                                        precise float _6757 = _6664 * _6756;
                                        float _6761 = ((_6664 == 0.0f) || (_6756 == 0.0f)) ? 0.0f : _6757;
                                        precise float _6762 = 0.079577468335628509521484375f * _6761;
                                        float _6764 = (_6761 == 0.0f) ? 0.0f : _6762;
                                        precise float _6765 = _6681 * _6586;
                                        float _6769 = ((_6681 == 0.0f) || (_6586 == 0.0f)) ? 0.0f : _6765;
                                        precise float _6770 = _6689 * _6587;
                                        float _6774 = ((_6689 == 0.0f) || (_6587 == 0.0f)) ? 0.0f : _6770;
                                        precise float _6775 = _6693 * _6588;
                                        float _6779 = ((_6693 == 0.0f) || (_6588 == 0.0f)) ? 0.0f : _6775;
                                        precise float _6780 = _6555 * _6769;
                                        bool _6781 = _6555 == 0.0f;
                                        precise float _6785 = _6555 * _6774;
                                        precise float _6789 = _6555 * _6779;
                                        precise float _6793 = 0.886227548122406005859375f * _6632;
                                        float _6795 = (_6632 == 0.0f) ? 0.0f : _6793;
                                        precise float _6796 = _6647.y - _6633;
                                        precise float _6797 = _6647.z - _6634;
                                        precise float _6798 = _6647.x - _6632;
                                        precise float _6799 = 0.886227548122406005859375f * _6633;
                                        float _6801 = (_6633 == 0.0f) ? 0.0f : _6799;
                                        precise float _6802 = 0.886227548122406005859375f * _6634;
                                        float _6804 = (_6634 == 0.0f) ? 0.0f : _6802;
                                        precise float _6805 = 0.886227548122406005859375f * _6796;
                                        float _6807 = (_6796 == 0.0f) ? 0.0f : _6805;
                                        precise float _6808 = 0.886227548122406005859375f * _6797;
                                        float _6810 = (_6797 == 0.0f) ? 0.0f : _6808;
                                        precise float _6811 = 0.886227548122406005859375f * _6798;
                                        float _6813 = (_6798 == 0.0f) ? 0.0f : _6811;
                                        precise float _6814 = _6523 * _6795;
                                        bool _6815 = _6523 == 0.0f;
                                        precise float _6819 = _6523 * _6801;
                                        precise float _6823 = _6523 * _6807;
                                        precise float _6827 = _6523 * _6804;
                                        precise float _6831 = _6523 * _6813;
                                        precise float _6835 = _6523 * _6810;
                                        float _6839 = mad((_6815 || (_6807 == 0.0f)) ? 0.0f : _6823, _6570, (_6815 || (_6801 == 0.0f)) ? 0.0f : _6819);
                                        float _6840 = mad((_6815 || (_6813 == 0.0f)) ? 0.0f : _6831, _6570, (_6815 || (_6795 == 0.0f)) ? 0.0f : _6814);
                                        float _6841 = mad((_6815 || (_6810 == 0.0f)) ? 0.0f : _6835, _6570, (_6815 || (_6804 == 0.0f)) ? 0.0f : _6827);
                                        float _6842 = asfloat(_6291);
                                        precise float _6843 = _6839 * _6842;
                                        bool _6845 = _6842 == 0.0f;
                                        float _6847 = ((_6839 == 0.0f) || _6845) ? 0.0f : _6843;
                                        precise float _6848 = _6840 * _6842;
                                        float _6851 = ((_6840 == 0.0f) || _6845) ? 0.0f : _6848;
                                        precise float _6852 = _6841 * _6842;
                                        float _6855 = ((_6841 == 0.0f) || _6845) ? 0.0f : _6852;
                                        precise float _6856 = _6847 * _6594;
                                        bool _6858 = _6594 == 0.0f;
                                        float _6860 = ((_6847 == 0.0f) || _6858) ? 0.0f : _6856;
                                        precise float _6861 = _6851 * _6594;
                                        float _6864 = ((_6851 == 0.0f) || _6858) ? 0.0f : _6861;
                                        precise float _6865 = _6855 * _6594;
                                        float _6868 = ((_6855 == 0.0f) || _6858) ? 0.0f : _6865;
                                        precise float _6870 = _6611 * _6860;
                                        precise float _6876 = _6606 * _6864;
                                        precise float _6881 = _6616 * _6868;
                                        float _6890 = asfloat(((asuint(asfloat(uint4(_113, _113, _113, heap_ByteAddressBuffer(_6190).Load<uint>(((min((_6192 + 48u), 2147483584u) >> 2u) + 3u) * 4))).w) == 0u) && _6288) ? _6291 : 1065353216u);
                                        _6897 = asuint(_6746);
                                        _6898 = asuint(_6616);
                                        _6899 = asuint(mad(((_6733 == 0.0f) || _6592) ? 0.0f : _6748, _6890, mad(mad((_6781 || (_6779 == 0.0f)) ? 0.0f : _6789, _6764, _6868), _6363, ((_6616 == 0.0f) || (_6868 == 0.0f)) ? 0.0f : _6881)));
                                        _6900 = asuint(mad(((_6742 == 0.0f) || _6592) ? 0.0f : _6752, _6890, mad(mad((_6781 || (_6774 == 0.0f)) ? 0.0f : _6785, _6764, _6860), _6362, ((_6611 == 0.0f) || (_6860 == 0.0f)) ? 0.0f : _6870)));
                                        _6901 = asuint(mad(_6746, _6890, mad(mad((_6781 || (_6769 == 0.0f)) ? 0.0f : _6780, _6764, _6864), _6361, ((_6606 == 0.0f) || (_6864 == 0.0f)) ? 0.0f : _6876)));
                                    }
                                    precise float _6902 = (-1.44269502162933349609375f) * _5049;
                                    float _6904 = (_5049 == 0.0f) ? 0.0f : _6902;
                                    float _6905 = asfloat(_6154);
                                    float _6913 = asfloat(_6153);
                                    precise float _6914 = _6904 * _6913;
                                    bool _6915 = _6904 == 0.0f;
                                    precise float _6919 = _6904 * _6905;
                                    float _6923 = asfloat(_6155);
                                    precise float _6924 = _6904 * _6923;
                                    float _6942 = exp2((_6915 || (_6913 == 0.0f)) ? 0.0f : _6914);
                                    float _6943 = exp2((_6915 || (_6923 == 0.0f)) ? 0.0f : _6924);
                                    float _6944 = exp2((_6915 || (_6905 == 0.0f)) ? 0.0f : _6919);
                                    precise float _6945 = 1.0f - _6942;
                                    precise float _6946 = 1.0f - _6943;
                                    precise float _6947 = 1.0f / ((((897988541u | _6155) & 2147483647u) == 0u) ? asfloat(897988541u & _6155) : max(9.9999999747524270787835121154785e-07f, _6923));
                                    float _6948 = asfloat(_6899);
                                    precise float _6949 = _6945 * _6948;
                                    float _6953 = ((_6945 == 0.0f) || (_6948 == 0.0f)) ? 0.0f : _6949;
                                    precise float _6954 = 1.0f - _6944;
                                    precise float _6955 = 1.0f / ((((897988541u | _6153) & 2147483647u) == 0u) ? asfloat(897988541u & _6153) : max(9.9999999747524270787835121154785e-07f, _6913));
                                    float _6956 = asfloat(_6901);
                                    precise float _6957 = _6946 * _6956;
                                    float _6961 = ((_6946 == 0.0f) || (_6956 == 0.0f)) ? 0.0f : _6957;
                                    float _6962 = asfloat(_6900);
                                    precise float _6963 = _6954 * _6962;
                                    float _6967 = ((_6954 == 0.0f) || (_6962 == 0.0f)) ? 0.0f : _6963;
                                    precise float _6968 = 1.0f / ((((897988541u | _6154) & 2147483647u) == 0u) ? asfloat(897988541u & _6154) : max(9.9999999747524270787835121154785e-07f, _6905));
                                    precise float _6969 = _6961 * _6947;
                                    precise float _6974 = _6953 * _6955;
                                    precise float _6981 = _6943 * _4981;
                                    precise float _6987 = _6967 * _6968;
                                    precise float _6994 = _6942 * _4979;
                                    precise float _7002 = _6944 * _4983;
                                    _13352 = asuint(mad(((_6953 == 0.0f) || (_6955 == 0.0f)) ? 0.0f : _6974, _4979, _5016));
                                    _13353 = asuint(((_6942 == 0.0f) || (_4979 == 0.0f)) ? 0.0f : _6994);
                                    _13354 = asuint(((_6944 == 0.0f) || (_4983 == 0.0f)) ? 0.0f : _7002);
                                    _13355 = asuint(((_6943 == 0.0f) || (_4981 == 0.0f)) ? 0.0f : _6981);
                                    _13356 = asuint(mad(((_6967 == 0.0f) || (_6968 == 0.0f)) ? 0.0f : _6987, _4983, _5028));
                                    _13357 = asuint(mad(((_6961 == 0.0f) || (_6947 == 0.0f)) ? 0.0f : _6969, _4981, _5022));
                                    _13358 = _6897;
                                    _13359 = _6898;
                                    _13453 = true;
                                }
                                else
                                {
                                    _13352 = _113;
                                    _13353 = _113;
                                    _13354 = _113;
                                    _13355 = _113;
                                    _13356 = _113;
                                    _13357 = _113;
                                    _13358 = _113;
                                    _13359 = _113;
                                    _13453 = false;
                                }
                                _7008 = _13352;
                                _7009 = _13353;
                                _7010 = _13354;
                                _7011 = _13355;
                                _7012 = _13356;
                                _7013 = _13357;
                                _7014 = _13358;
                                _7015 = _13359;
                                _13450 = _13449;
                                _13232 = _13453;
                            }
                            uint _13320;
                            uint _13324;
                            uint _13328;
                            uint _13332;
                            uint _13336;
                            uint _13340;
                            uint _13344;
                            uint _13348;
                            if (_13232)
                            {
                                precise float _7017 = (-1.0f) + asfloat(_7011);
                                precise float _7019 = (-1.0f) + asfloat(_7010);
                                precise float _7021 = (-1.0f) + asfloat(_7009);
                                float _7022 = asfloat(_7013);
                                precise float _7023 = _7022 * _2224;
                                bool _7025 = _2224 == 0.0f;
                                float _7029 = asfloat(_7012);
                                precise float _7030 = _7029 * _2224;
                                float _7041 = asfloat(_7008);
                                precise float _7042 = _7041 * _2224;
                                _13320 = asuint(mad(_7021, _2224, 1.0f));
                                _13324 = asuint(((_7041 == 0.0f) || _7025) ? 0.0f : _7042);
                                _13328 = asuint(mad(_7017, _2224, 1.0f));
                                _13332 = asuint(mad(_7019, _2224, 1.0f));
                                _13336 = asuint(((_7022 == 0.0f) || _7025) ? 0.0f : _7023);
                                _13340 = asuint(((_7029 == 0.0f) || _7025) ? 0.0f : _7030);
                                _13344 = _7014;
                                _13348 = _7015;
                            }
                            else
                            {
                                _13320 = _113;
                                _13324 = _113;
                                _13328 = _113;
                                _13332 = _113;
                                _13336 = _113;
                                _13340 = _113;
                                _13344 = _113;
                                _13348 = _113;
                            }
                            _13321 = _13320;
                            _13325 = _13324;
                            _13329 = _13328;
                            _13333 = _13332;
                            _13337 = _13336;
                            _13341 = _13340;
                            _13345 = _13344;
                            _13349 = _13348;
                            _13224 = _13450;
                        }
                        else
                        {
                            _13321 = _113;
                            _13325 = _113;
                            _13329 = _113;
                            _13333 = _113;
                            _13337 = _113;
                            _13341 = _113;
                            _13345 = _113;
                            _13349 = _113;
                            _13224 = _13445;
                        }
                        if (_13224)
                        {
                            return;
                        }
                        _13322 = _13321;
                        _13326 = _13325;
                        _13330 = _13329;
                        _13334 = _13333;
                        _13338 = _13337;
                        _13342 = _13341;
                        _13346 = _13345;
                        _13350 = _13349;
                    }
                    _13323 = _13322;
                    _13327 = _13326;
                    _13331 = _13330;
                    _13335 = _13334;
                    _13339 = _13338;
                    _13343 = _13342;
                    _13347 = _13346;
                    _13351 = _13350;
                }
                _7047 = _13323;
                _7048 = _13327;
                _7049 = _13331;
                _7050 = _13335;
                _7051 = _13339;
                _7052 = _13343;
                _7053 = _13347;
                _7054 = _13351;
            }
            else
            {
                _7047 = 1065353216u;
                _7048 = 0u;
                _7049 = 1065353216u;
                _7050 = 1065353216u;
                _7051 = 0u;
                _7052 = 0u;
                _7053 = _796;
                _7054 = _2163;
            }
            uint _7100;
            uint _7101;
            uint _7102;
            if (10000.0f <= _2169)
            {
                _7100 = _7047;
                _7101 = _7049;
                _7102 = _7050;
            }
            else
            {
                uint _7059 = min((_1140 + 2576u), 2147483584u) >> 2u;
                float2 _7066 = asfloat(uint2(heap_ByteAddressBuffer(_1138).Load<uint>((_7059) * 4), heap_ByteAddressBuffer(_1138).Load<uint>((_7059 + 1u) * 4)));
                float _7070 = clamp(mad(_2169, _7066.x, _7066.y), 0.0f, 1.0f);
                uint _7071 = asuint(_7070);
                float _7080 = (((1028443341u | _7071) & 2147483647u) == 0u) ? asfloat(1028443341u & _7071) : max(0.0500000007450580596923828125f, _7070);
                float _7081 = asfloat(_7049);
                precise float _7082 = _7080 * _7081;
                bool _7083 = _7080 == 0.0f;
                float _7088 = asfloat(_7050);
                precise float _7089 = _7080 * _7088;
                float _7094 = asfloat(_7047);
                precise float _7095 = _7080 * _7094;
                _7100 = asuint((_7083 || (_7094 == 0.0f)) ? 0.0f : _7095);
                _7101 = asuint((_7083 || (_7081 == 0.0f)) ? 0.0f : _7082);
                _7102 = asuint((_7083 || (_7088 == 0.0f)) ? 0.0f : _7089);
            }
            bool _7103 = !_727;
            uint _9310;
            uint _9311;
            uint _9312;
            uint _9313;
            uint _9314;
            uint _9315;
            uint _9316;
            uint _9317;
            if (_1176 ? false : _7103)
            {
                _9310 = 1065353216u;
                _9311 = 1065353216u;
                _9312 = 1065353216u;
                _9313 = 0u;
                _9314 = 0u;
                _9315 = 0u;
                _9316 = _7053;
                _9317 = _7054;
            }
            else
            {
                uint _7106 = _2170 | _2215;
                float _7111 = _727 ? (((_7106 & 2147483647u) == 0u) ? asfloat(_7106) : min(_2169, _2214)) : _2214;
                uint _7112 = asuint(_7111);
                bool _7117 = _1176 && _7103;
                float _7118 = asfloat(_727 ? 0u : _2170);
                precise float _7119 = _7118 - _7111;
                float _7120 = _7117 ? _7119 : _7118;
                uint _7121 = asuint(_7120);
                uint _7130 = asuint(_7117 ? ((((953267991u | _7121) & 2147483647u) == 0u) ? asfloat(953267991u & _7121) : max(9.9999997473787516355514526367188e-05f, _7120)) : _7118);
                uint _7132 = _7117 ? (_1176 ? _7130 : 0u) : (_727 ? ((_2167 && _727) ? _7112 : _2170) : 1065353216u);
                float _7135 = asfloat(_7117 ? (_1176 ? _7112 : 0u) : _7130);
                float _7136 = mad(_7135, _787, _1179);
                float _7137 = mad(_7135, _790, _1180);
                float _7138 = mad(_7135, _785, _1177);
                uint _7142 = min((_1140 + 1840u), 2147483584u) >> 2u;
                float4 _7155 = asfloat(uint4(heap_ByteAddressBuffer(_1138).Load<uint>((_7142) * 4), heap_ByteAddressBuffer(_1138).Load<uint>((_7142 + 1u) * 4), heap_ByteAddressBuffer(_1138).Load<uint>((_7142 + 2u) * 4), heap_ByteAddressBuffer(_1138).Load<uint>((_7142 + 3u) * 4)));
                float _7156 = _7155.x;
                float _7158 = _7155.y;
                float _7160 = _7155.z;
                uint _7163 = asuint(_7155.w);
                uint _7167 = min((_1140 + 1856u), 2147483584u) >> 2u;
                float3 _7177 = asfloat(uint3(heap_ByteAddressBuffer(_1138).Load<uint>((_7167) * 4), heap_ByteAddressBuffer(_1138).Load<uint>((_7167 + 1u) * 4), heap_ByteAddressBuffer(_1138).Load<uint>((_7167 + 2u) * 4)));
                float _7178 = _7177.x;
                float _7180 = _7177.y;
                float _7182 = _7177.z;
                uint _7187 = min((_1140 + 1872u), 2147483584u) >> 2u;
                float3 _7197 = asfloat(uint3(heap_ByteAddressBuffer(_1138).Load<uint>((_7187) * 4), heap_ByteAddressBuffer(_1138).Load<uint>((_7187 + 1u) * 4), heap_ByteAddressBuffer(_1138).Load<uint>((_7187 + 2u) * 4)));
                float _7198 = _7197.x;
                float _7199 = _7197.y;
                float _7200 = _7197.z;
                uint _7454;
                uint _7455;
                uint _7456;
                uint _7457;
                uint _7458;
                uint _7459;
                if ((_7163 & 8u) == 0u)
                {
                    _7454 = asuint(_7182);
                    _7455 = asuint(_7160);
                    _7456 = asuint(_7158);
                    _7457 = asuint(_7156);
                    _7458 = asuint(_7180);
                    _7459 = asuint(_7178);
                }
                else
                {
                    uint _7212 = asuint(asfloat(table_lists.Load<uint>((min((((_163 + 4288u) >> 5u) << 2u), 2147483584u) >> 2u) * 4)));
                    bool _7214 = (_7212 >> 31u) != 0u;
                    uint _7215 = min((_7214 ? 606783u : _7212), 999999u);
                    uint _7217 = _7214 ? (_7212 << 4u) : 0u;
                    uint _7221 = min(_7217, 2147483584u) >> 2u;
                    float4 _7234 = asfloat(uint4(heap_ByteAddressBuffer(_7215).Load<uint>((_7221) * 4), heap_ByteAddressBuffer(_7215).Load<uint>((_7221 + 1u) * 4), heap_ByteAddressBuffer(_7215).Load<uint>((_7221 + 2u) * 4), heap_ByteAddressBuffer(_7215).Load<uint>((_7221 + 3u) * 4)));
                    uint _7241 = min((_7217 + 16u), 2147483584u) >> 2u;
                    float4 _7254 = asfloat(uint4(heap_ByteAddressBuffer(_7215).Load<uint>((_7241) * 4), heap_ByteAddressBuffer(_7215).Load<uint>((_7241 + 1u) * 4), heap_ByteAddressBuffer(_7215).Load<uint>((_7241 + 2u) * 4), heap_ByteAddressBuffer(_7215).Load<uint>((_7241 + 3u) * 4)));
                    float _7255 = _7254.x;
                    float _7256 = _7254.y;
                    float _7257 = _7254.z;
                    float _7258 = _7254.w;
                    precise float _7259 = 1.0f / _7257;
                    precise float _7260 = _7136 - _7255;
                    precise float _7261 = _7137 - _7256;
                    precise float _7262 = _7136 - _7234.x;
                    precise float _7263 = _7137 - _7234.y;
                    precise float _7264 = 1.0f / _7258;
                    precise float _7266 = 1.0f / _7234.z;
                    precise float _7267 = _7260 * _7259;
                    float _7271 = ((_7260 == 0.0f) || (_7259 == 0.0f)) ? 0.0f : _7267;
                    precise float _7272 = mad(-0.5f, _7258, _7137) - _7256;
                    precise float _7273 = 1.0f / _7234.w;
                    precise float _7274 = (-0.0f) - _7261;
                    float _7275 = mad(_7274, _7264, 1.0f);
                    precise float _7276 = _7262 * _7266;
                    float _7280 = ((_7262 == 0.0f) || (_7266 == 0.0f)) ? 0.0f : _7276;
                    precise float _7282 = (-0.0f) - _7263;
                    float _7283 = mad(_7282, _7273, 1.0f);
                    float4 _7298 = heap_Texture2D_float4(min(asuint(asfloat(table_lists.Load<uint>((min((((_163 + 3072u) >> 5u) << 2u), 2147483584u) >> 2u) * 4))), 999999u)).SampleLevel(_51, float2(_7271, _7275), 0.0f);
                    float _7300 = _7298.x;
                    float _7301 = _7298.y;
                    float _7302 = _7298.z;
                    float _7303 = _7298.w;
                    precise float _7304 = mad(-0.5f, _7257, _7136) - _7255;
                    float4 _7317 = heap_Texture2D_float4(min(asuint(asfloat(table_lists.Load<uint>((min((((_163 + 2048u) >> 5u) << 2u), 2147483584u) >> 2u) * 4))), 999999u)).SampleLevel(_51, float2(_7280, _7283), 0.0f);
                    float4 _7336 = heap_Texture2D_float4(min(asuint(asfloat(table_lists.Load<uint>((min((((_163 + 3840u) >> 5u) << 2u), 2147483584u) >> 2u) * 4))), 999999u)).SampleLevel(_51, float2(_7271, _7275), 0.0f);
                    float _7338 = _7336.x;
                    float _7339 = _7336.y;
                    float _7340 = _7336.z;
                    float _7341 = _7336.w;
                    float4 _7354 = heap_Texture2D_float4(min(asuint(asfloat(table_lists.Load<uint>((min((((_163 + 1824u) >> 5u) << 2u), 2147483584u) >> 2u) * 4))), 999999u)).SampleLevel(_51, float2(_7280, _7283), 0.0f);
                    precise float _7360 = _7257 * 0.5f;
                    precise float _7363 = _7258 * 0.5f;
                    precise float _7366 = 1.0f / ((_7257 == 0.0f) ? 0.0f : _7360);
                    precise float _7367 = 1.0f / ((_7258 == 0.0f) ? 0.0f : _7363);
                    float _7368 = abs(_7304);
                    precise float _7369 = _7368 * _7366;
                    float _7374 = clamp(((_7368 == 0.0f) || (_7366 == 0.0f)) ? 0.0f : _7369, 0.0f, 1.0f);
                    uint _7375 = asuint(_7374);
                    float _7376 = abs(_7272);
                    precise float _7377 = _7376 * _7367;
                    float _7382 = clamp(((_7376 == 0.0f) || (_7367 == 0.0f)) ? 0.0f : _7377, 0.0f, 1.0f);
                    uint _7383 = asuint(_7382);
                    precise float _7391 = (-0.800000011920928955078125f) + ((((_7375 | _7383) & 2147483647u) == 0u) ? asfloat(_7375 & _7383) : max(_7374, _7382));
                    precise float _7393 = 5.000000476837158203125f * _7391;
                    float _7397 = clamp((_7391 == 0.0f) ? 0.0f : _7393, 0.0f, 1.0f);
                    precise float _7398 = (-2.0f) * _7397;
                    precise float _7399 = _7398 + 3.0f;
                    precise float _7400 = _7397 * _7397;
                    precise float _7401 = _7400 * _7399;
                    float _7405 = ((_7400 == 0.0f) || (_7399 == 0.0f)) ? 0.0f : _7401;
                    precise float _7406 = _7317.y - _7301;
                    precise float _7407 = _7317.x - _7300;
                    precise float _7408 = _7317.z - _7302;
                    precise float _7409 = _7317.w - _7303;
                    precise float _7410 = _7354.x - _7338;
                    precise float _7411 = _7354.y - _7339;
                    precise float _7412 = _7354.z - _7340;
                    precise float _7413 = _7354.w - _7341;
                    float _7414 = mad(_7405, _7406, _7301);
                    float _7415 = mad(_7405, _7408, _7302);
                    float _7416 = mad(_7405, _7409, _7303);
                    float _7417 = mad(_7405, _7407, _7300);
                    float _7418 = mad(_7405, _7410, _7338);
                    float _7419 = mad(_7405, _7411, _7339);
                    float _7420 = mad(_7405, _7413, _7341);
                    float _7421 = mad(_7405, _7412, _7340);
                    precise float _7422 = _7415 * _7416;
                    bool _7424 = _7416 == 0.0f;
                    precise float _7428 = _7417 * _7416;
                    precise float _7433 = _7414 * _7416;
                    precise float _7438 = _7418 * _7420;
                    bool _7440 = _7420 == 0.0f;
                    precise float _7444 = _7419 * _7420;
                    precise float _7449 = _7421 * _7420;
                    _7454 = asuint(((_7421 == 0.0f) || _7440) ? 0.0f : _7449);
                    _7455 = asuint(((_7415 == 0.0f) || _7424) ? 0.0f : _7422);
                    _7456 = asuint(((_7414 == 0.0f) || _7424) ? 0.0f : _7433);
                    _7457 = asuint(((_7417 == 0.0f) || _7424) ? 0.0f : _7428);
                    _7458 = asuint(((_7419 == 0.0f) || _7440) ? 0.0f : _7444);
                    _7459 = asuint(((_7418 == 0.0f) || _7440) ? 0.0f : _7438);
                }
                uint _7504;
                uint _7505;
                uint _7506;
                uint _7507;
                uint _7508;
                uint _7509;
                if ((_7163 & 40u) != 40u)
                {
                    _7504 = _7454;
                    _7505 = _7455;
                    _7506 = _7456;
                    _7507 = _7457;
                    _7508 = _7458;
                    _7509 = _7459;
                }
                else
                {
                    float _7462 = asfloat(_7457);
                    precise float _7463 = _7156 * _7462;
                    float _7469 = asfloat(_7456);
                    precise float _7470 = _7158 * _7469;
                    float _7476 = asfloat(_7455);
                    precise float _7477 = _7160 * _7476;
                    float _7483 = asfloat(_7459);
                    precise float _7484 = _7178 * _7483;
                    float _7490 = asfloat(_7458);
                    precise float _7491 = _7180 * _7490;
                    float _7497 = asfloat(_7454);
                    precise float _7498 = _7182 * _7497;
                    _7504 = asuint(((_7182 == 0.0f) || (_7497 == 0.0f)) ? 0.0f : _7498);
                    _7505 = asuint(((_7160 == 0.0f) || (_7476 == 0.0f)) ? 0.0f : _7477);
                    _7506 = asuint(((_7158 == 0.0f) || (_7469 == 0.0f)) ? 0.0f : _7470);
                    _7507 = asuint(((_7156 == 0.0f) || (_7462 == 0.0f)) ? 0.0f : _7463);
                    _7508 = asuint(((_7180 == 0.0f) || (_7490 == 0.0f)) ? 0.0f : _7491);
                    _7509 = asuint(((_7178 == 0.0f) || (_7483 == 0.0f)) ? 0.0f : _7484);
                }
                uint _7574;
                uint _7575;
                uint _7576;
                uint _7577;
                uint _7578;
                uint _7579;
                if ((_7163 & 16u) == 0u)
                {
                    _7574 = _7504;
                    _7575 = _7505;
                    _7576 = _7506;
                    _7577 = _7507;
                    _7578 = _7508;
                    _7579 = _7509;
                }
                else
                {
                    uint _7515 = min((_1140 + 1792u), 2147483584u) >> 2u;
                    float4 _7528 = asfloat(uint4(heap_ByteAddressBuffer(_1138).Load<uint>((_7515) * 4), heap_ByteAddressBuffer(_1138).Load<uint>((_7515 + 1u) * 4), heap_ByteAddressBuffer(_1138).Load<uint>((_7515 + 2u) * 4), heap_ByteAddressBuffer(_1138).Load<uint>((_7515 + 3u) * 4)));
                    float _7532 = _7528.w;
                    uint _7536 = min((_1140 + 1808u), 2147483584u) >> 2u;
                    float3 _7546 = asfloat(uint3(heap_ByteAddressBuffer(_1138).Load<uint>((_7536) * 4), heap_ByteAddressBuffer(_1138).Load<uint>((_7536 + 1u) * 4), heap_ByteAddressBuffer(_1138).Load<uint>((_7536 + 2u) * 4)));
                    float _7550 = asfloat(_7507);
                    precise float _7551 = _7528.x - _7550;
                    float _7552 = asfloat(_7506);
                    precise float _7553 = _7528.y - _7552;
                    float _7554 = asfloat(_7505);
                    precise float _7555 = _7528.z - _7554;
                    float _7556 = asfloat(_7509);
                    precise float _7557 = _7546.x - _7556;
                    float _7558 = asfloat(_7508);
                    precise float _7559 = _7546.y - _7558;
                    float _7560 = asfloat(_7504);
                    precise float _7561 = _7546.z - _7560;
                    _7574 = asuint(mad(_7532, _7561, _7560));
                    _7575 = asuint(mad(_7532, _7555, _7554));
                    _7576 = asuint(mad(_7532, _7553, _7552));
                    _7577 = asuint(mad(_7532, _7551, _7550));
                    _7578 = asuint(mad(_7532, _7559, _7558));
                    _7579 = asuint(mad(_7532, _7557, _7556));
                }
                float _7581 = asfloat(_7577);
                float _7588 = (((_7579 | _7577) & 2147483647u) == 0u) ? asfloat(_7579 & _7577) : max(asfloat(_7579), _7581);
                float _7590 = asfloat(_7576);
                float _7597 = (((_7578 | _7576) & 2147483647u) == 0u) ? asfloat(_7578 & _7576) : max(asfloat(_7578), _7590);
                float _7599 = asfloat(_7575);
                float _7606 = (((_7574 | _7575) & 2147483647u) == 0u) ? asfloat(_7574 & _7575) : max(asfloat(_7574), _7599);
                uint _7607 = _727 ? 3212836864u : 1065353216u;
                uint _7617 = asuint(asfloat(table_lists.Load<uint>((min((((_81 + 448u) >> 5u) << 2u), 2147483584u) >> 2u) * 4)));
                bool _7619 = (_7617 >> 31u) != 0u;
                uint _7620 = min((_7619 ? 606783u : _7617), 999999u);
                uint _7622 = _7619 ? (_7617 << 4u) : 0u;
                float4 _7632 = asfloat(uint4(_113, _113, _113, heap_ByteAddressBuffer(_7620).Load<uint>(((min((_7622 + 48u), 2147483584u) >> 2u) + 3u) * 4)));
                float _7633 = _7632.w;
                uint _7637 = min((_7622 + 560u), 2147483584u) >> 2u;
                float4 _7650 = asfloat(uint4(heap_ByteAddressBuffer(_7620).Load<uint>((_7637) * 4), heap_ByteAddressBuffer(_7620).Load<uint>((_7637 + 1u) * 4), heap_ByteAddressBuffer(_7620).Load<uint>((_7637 + 2u) * 4), heap_ByteAddressBuffer(_7620).Load<uint>((_7637 + 3u) * 4)));
                float _7651 = _7650.x;
                float _7652 = _7650.y;
                float _7653 = _7650.z;
                float _7654 = _7650.w;
                uint _8616;
                uint _8617;
                if (asuint(_7633) == 0u)
                {
                    uint _8436 = min((_7622 + 528u), 2147483584u) >> 2u;
                    float4 _8449 = asfloat(uint4(heap_ByteAddressBuffer(_7620).Load<uint>((_8436) * 4), heap_ByteAddressBuffer(_7620).Load<uint>((_8436 + 1u) * 4), heap_ByteAddressBuffer(_7620).Load<uint>((_8436 + 2u) * 4), heap_ByteAddressBuffer(_7620).Load<uint>((_8436 + 3u) * 4)));
                    float _8450 = _8449.x;
                    uint _8456 = min((_7622 + 544u), 2147483584u) >> 2u;
                    float4 _8469 = asfloat(uint4(heap_ByteAddressBuffer(_7620).Load<uint>((_8456) * 4), heap_ByteAddressBuffer(_7620).Load<uint>((_8456 + 1u) * 4), heap_ByteAddressBuffer(_7620).Load<uint>((_8456 + 2u) * 4), heap_ByteAddressBuffer(_7620).Load<uint>((_8456 + 3u) * 4)));
                    float _8470 = _8469.x;
                    precise float _8474 = _7651 * _7136;
                    bool _8476 = _7136 == 0.0f;
                    precise float _8481 = _7654 + mad(_7653, _7138, mad(_7652, _7137, ((_7651 == 0.0f) || _8476) ? 0.0f : _8474));
                    precise float _8482 = _8450 * _7136;
                    precise float _8486 = _8470 * _7136;
                    uint _8498 = asuint(asfloat(table_lists.Load<uint>((min((((_163 + 800u) >> 5u) << 2u), 2147483584u) >> 2u) * 4)));
                    bool _8500 = (_8498 >> 31u) != 0u;
                    uint _8501 = min((_8500 ? 606783u : _8498), 999999u);
                    uint _8513 = _8500 ? (_8498 << 4u) : asuint(asfloat(view_shifts.Load<uint>((min((min(_8498, 2097151u) << 2u), 2147483584u) >> 2u) * 4)));
                    uint _8514 = 580u + _8513;
                    uint _8522 = 584u + _8513;
                    precise float _8534 = _8449.w + mad(_8449.z, _7138, mad(_8449.y, _7137, ((_8450 == 0.0f) || _8476) ? 0.0f : _8482));
                    precise float _8535 = _8469.w + mad(_8469.z, _7138, mad(_8469.y, _7137, ((_8470 == 0.0f) || _8476) ? 0.0f : _8486));
                    float _8536 = mad(_8534, 2.0f, -1.0f);
                    float _8538 = mad(_8535, 2.0f, -1.0f);
                    uint _8544 = 2147483647u & asuint(_8536);
                    uint _8545 = 2147483647u & asuint(_8538);
                    uint _8583;
                    uint _8584;
                    uint _8585;
                    uint _8586;
                    if ((abs(_8538) > 1.0f) || (abs(_8536) > 1.0f))
                    {
                        _8583 = 0u;
                        _8584 = 0u;
                        _8585 = 0u;
                        _8586 = 1065353216u;
                    }
                    else
                    {
                        precise float _8556 = (-0.89999997615814208984375f) + ((((_8544 | _8545) & 2147483647u) == 0u) ? asfloat(_8544 & _8545) : max(asfloat(_8544), asfloat(_8545)));
                        precise float _8557 = 10.0f * _8556;
                        float4 _8575 = heap_Texture2D_float4(min(asuint(asfloat(table_lists.Load<uint>((min((((_163 + 3104u) >> 5u) << 2u), 2147483584u) >> 2u) * 4))), 999999u)).SampleLevel(_51, float2(_8534, _8535), 1.0f);
                        _8583 = asuint(_8575.x);
                        _8584 = asuint(_8575.y);
                        _8585 = asuint(_8575.z);
                        _8586 = asuint(clamp((_8556 == 0.0f) ? 0.0f : _8557, 0.0f, 1.0f));
                    }
                    precise float _8589 = (-0.0f) - asfloat(_8583);
                    float _8590 = mad(asfloat(_8584), _8481, _8589);
                    float _8595 = ((asuint(_8590) & 2147483647u) == 0u) ? 0.0f : max(0.0f, _8590);
                    uint _8599 = _8585 | asuint(_8595);
                    float _8603 = ((_8599 & 2147483647u) == 0u) ? asfloat(_8599) : min(asfloat(_8585), _8595);
                    precise float _8604 = 0.0f - _785;
                    precise float _8606 = (-1.44269502162933349609375f) * _8603;
                    precise float _8610 = exp2((_8603 == 0.0f) ? 0.0f : _8606) + asfloat(heap_ByteAddressBuffer(_8501).Load<uint>((min(((_8522 < _8513) ? 584u : _8522), 2147483584u) >> 2u) * 4));
                    float _8611 = clamp(_8610, 0.0f, 1.0f);
                    precise float _8612 = asfloat(heap_ByteAddressBuffer(_8501).Load<uint>((min(((_8514 < _8513) ? 580u : _8514), 2147483584u) >> 2u) * 4)) - _8611;
                    _8616 = asuint(_8604);
                    _8617 = asuint(mad(_8612, asfloat(_8586), _8611));
                }
                else
                {
                    uint _7658 = min((_7622 + 528u), 2147483584u) >> 2u;
                    float4 _7671 = asfloat(uint4(heap_ByteAddressBuffer(_7620).Load<uint>((_7658) * 4), heap_ByteAddressBuffer(_7620).Load<uint>((_7658 + 1u) * 4), heap_ByteAddressBuffer(_7620).Load<uint>((_7658 + 2u) * 4), heap_ByteAddressBuffer(_7620).Load<uint>((_7658 + 3u) * 4)));
                    float _7672 = _7671.x;
                    uint _7678 = min((_7622 + 544u), 2147483584u) >> 2u;
                    float4 _7691 = asfloat(uint4(heap_ByteAddressBuffer(_7620).Load<uint>((_7678) * 4), heap_ByteAddressBuffer(_7620).Load<uint>((_7678 + 1u) * 4), heap_ByteAddressBuffer(_7620).Load<uint>((_7678 + 2u) * 4), heap_ByteAddressBuffer(_7620).Load<uint>((_7678 + 3u) * 4)));
                    float _7692 = _7691.x;
                    precise float _7696 = _1124 + _7136;
                    precise float _7697 = _1125 + _7137;
                    precise float _7698 = _1126 + _7138;
                    precise float _7699 = 0.0f - _785;
                    precise float _7701 = _7651 * _7696;
                    bool _7703 = _7696 == 0.0f;
                    precise float _7708 = _7672 * _7696;
                    precise float _7712 = _7692 * _7696;
                    uint _7724 = asuint(asfloat(table_lists.Load<uint>((min((((_163 + 800u) >> 5u) << 2u), 2147483584u) >> 2u) * 4)));
                    bool _7726 = (_7724 >> 31u) != 0u;
                    uint _7727 = min((_7726 ? 606783u : _7724), 999999u);
                    uint _7739 = _7726 ? (_7724 << 4u) : asuint(asfloat(view_shifts.Load<uint>((min((min(_7724, 2097151u) << 2u), 2147483584u) >> 2u) * 4)));
                    uint _7740 = 580u + _7739;
                    uint _7749 = 584u + _7739;
                    precise float _7762 = _7671.w + mad(_7671.z, _7698, mad(_7671.y, _7697, ((_7672 == 0.0f) || _7703) ? 0.0f : _7708));
                    precise float _7763 = _7691.w + mad(_7691.z, _7698, mad(_7691.y, _7697, ((_7692 == 0.0f) || _7703) ? 0.0f : _7712));
                    precise float _7764 = _7654 + mad(_7653, _7698, mad(_7652, _7697, ((_7651 == 0.0f) || _7703) ? 0.0f : _7701));
                    float _7765 = mad(_7762, 2.0f, -1.0f);
                    float _7767 = mad(_7763, 2.0f, -1.0f);
                    uint _7773 = 2147483647u & asuint(_7767);
                    uint _7774 = 2147483647u & asuint(_7765);
                    uint _7812;
                    uint _7813;
                    uint _7814;
                    uint _7815;
                    if ((abs(_7767) > 1.0f) || (abs(_7765) > 1.0f))
                    {
                        _7812 = 1065353216u;
                        _7813 = 0u;
                        _7814 = 0u;
                        _7815 = 0u;
                    }
                    else
                    {
                        float4 _7789 = heap_Texture2D_float4(min(asuint(asfloat(table_lists.Load<uint>((min((((_163 + 3104u) >> 5u) << 2u), 2147483584u) >> 2u) * 4))), 999999u)).SampleLevel(_51, float2(_7762, _7763), 1.0f);
                        precise float _7806 = (-0.89999997615814208984375f) + ((((_7774 | _7773) & 2147483647u) == 0u) ? asfloat(_7774 & _7773) : max(asfloat(_7774), asfloat(_7773)));
                        precise float _7807 = 10.0f * _7806;
                        _7812 = asuint(clamp((_7806 == 0.0f) ? 0.0f : _7807, 0.0f, 1.0f));
                        _7813 = asuint(_7789.x);
                        _7814 = asuint(_7789.y);
                        _7815 = asuint(_7789.z);
                    }
                    precise float _7818 = (-0.0f) - asfloat(_7813);
                    float _7819 = mad(asfloat(_7814), _7764, _7818);
                    float _7824 = ((asuint(_7819) & 2147483647u) == 0u) ? 0.0f : max(0.0f, _7819);
                    uint _7828 = _7815 | asuint(_7824);
                    float _7832 = ((_7828 & 2147483647u) == 0u) ? asfloat(_7828) : min(asfloat(_7815), _7824);
                    precise float _7833 = (-1.44269502162933349609375f) * _7832;
                    uint _7837 = min(_7622, 2147483584u) >> 2u;
                    float3 _7847 = asfloat(uint3(heap_ByteAddressBuffer(_7620).Load<uint>((_7837) * 4), heap_ByteAddressBuffer(_7620).Load<uint>((_7837 + 1u) * 4), heap_ByteAddressBuffer(_7620).Load<uint>((_7837 + 2u) * 4)));
                    float _7848 = _7847.x;
                    float _7849 = _7847.y;
                    float _7850 = _7847.z;
                    uint _7853 = min((_7622 + 16u), 2147483584u) >> 2u;
                    float3 _7863 = asfloat(uint3(heap_ByteAddressBuffer(_7620).Load<uint>((_7853) * 4), heap_ByteAddressBuffer(_7620).Load<uint>((_7853 + 1u) * 4), heap_ByteAddressBuffer(_7620).Load<uint>((_7853 + 2u) * 4)));
                    uint _7869 = min((_7622 + 32u), 2147483584u) >> 2u;
                    float3 _7879 = asfloat(uint3(heap_ByteAddressBuffer(_7620).Load<uint>((_7869) * 4), heap_ByteAddressBuffer(_7620).Load<uint>((_7869 + 1u) * 4), heap_ByteAddressBuffer(_7620).Load<uint>((_7869 + 2u) * 4)));
                    uint _7886 = min((_7622 + 144u), 2147483584u) >> 2u;
                    float3 _7896 = asfloat(uint3(heap_ByteAddressBuffer(_7620).Load<uint>((_7886) * 4), heap_ByteAddressBuffer(_7620).Load<uint>((_7886 + 1u) * 4), heap_ByteAddressBuffer(_7620).Load<uint>((_7886 + 2u) * 4)));
                    uint _7902 = min((_7622 + 160u), 2147483584u) >> 2u;
                    float3 _7912 = asfloat(uint3(heap_ByteAddressBuffer(_7620).Load<uint>((_7902) * 4), heap_ByteAddressBuffer(_7620).Load<uint>((_7902 + 1u) * 4), heap_ByteAddressBuffer(_7620).Load<uint>((_7902 + 2u) * 4)));
                    uint _7918 = min((_7622 + 176u), 2147483584u) >> 2u;
                    float3 _7928 = asfloat(uint3(heap_ByteAddressBuffer(_7620).Load<uint>((_7918) * 4), heap_ByteAddressBuffer(_7620).Load<uint>((_7918 + 1u) * 4), heap_ByteAddressBuffer(_7620).Load<uint>((_7918 + 2u) * 4)));
                    uint _7934 = min((_7622 + 192u), 2147483584u) >> 2u;
                    float3 _7944 = asfloat(uint3(heap_ByteAddressBuffer(_7620).Load<uint>((_7934) * 4), heap_ByteAddressBuffer(_7620).Load<uint>((_7934 + 1u) * 4), heap_ByteAddressBuffer(_7620).Load<uint>((_7934 + 2u) * 4)));
                    uint _7951 = min((_7622 + 208u), 2147483584u) >> 2u;
                    float3 _7961 = asfloat(uint3(heap_ByteAddressBuffer(_7620).Load<uint>((_7951) * 4), heap_ByteAddressBuffer(_7620).Load<uint>((_7951 + 1u) * 4), heap_ByteAddressBuffer(_7620).Load<uint>((_7951 + 2u) * 4)));
                    uint _7967 = min((_7622 + 224u), 2147483584u) >> 2u;
                    float3 _7977 = asfloat(uint3(heap_ByteAddressBuffer(_7620).Load<uint>((_7967) * 4), heap_ByteAddressBuffer(_7620).Load<uint>((_7967 + 1u) * 4), heap_ByteAddressBuffer(_7620).Load<uint>((_7967 + 2u) * 4)));
                    uint _7983 = min((_7622 + 240u), 2147483584u) >> 2u;
                    float3 _7993 = asfloat(uint3(heap_ByteAddressBuffer(_7620).Load<uint>((_7983) * 4), heap_ByteAddressBuffer(_7620).Load<uint>((_7983 + 1u) * 4), heap_ByteAddressBuffer(_7620).Load<uint>((_7983 + 2u) * 4)));
                    uint _7999 = min((_7622 + 256u), 2147483584u) >> 2u;
                    float3 _8009 = asfloat(uint3(heap_ByteAddressBuffer(_7620).Load<uint>((_7999) * 4), heap_ByteAddressBuffer(_7620).Load<uint>((_7999 + 1u) * 4), heap_ByteAddressBuffer(_7620).Load<uint>((_7999 + 2u) * 4)));
                    precise float _8024 = _7848 * _7696;
                    precise float _8028 = _7849 * _7696;
                    precise float _8032 = _7850 * _7696;
                    precise float _8036 = exp2((_7832 == 0.0f) ? 0.0f : _7833) + asfloat(heap_ByteAddressBuffer(_7727).Load<uint>((min(((_7749 < _7739) ? 584u : _7749), 2147483584u) >> 2u) * 4));
                    float _8037 = clamp(_8036, 0.0f, 1.0f);
                    precise float _8041 = asfloat(heap_ByteAddressBuffer(_7727).Load<uint>((min(((_7740 < _7739) ? 580u : _7740), 2147483584u) >> 2u) * 4)) - _8037;
                    float _8042 = mad(asfloat(uint3(_113, _113, heap_ByteAddressBuffer(_7620).Load<uint>(((min((_7622 + 368u), 2147483584u) >> 2u) + 2u) * 4))).z, -0.5f, 0.5f);
                    float _8043 = mad(_7879.x, _7698, mad(_7863.x, _7697, ((_7848 == 0.0f) || _7703) ? 0.0f : _8024));
                    float _8044 = mad(_7879.y, _7698, mad(_7863.y, _7697, ((_7849 == 0.0f) || _7703) ? 0.0f : _8028));
                    float _8045 = mad(_7879.z, _7698, mad(_7863.z, _7697, ((_7850 == 0.0f) || _7703) ? 0.0f : _8032));
                    float _8047 = mad(_8041, asfloat(_7812), _8037);
                    float _8048 = mad(_7896.x, _8043, _7961.x);
                    float _8050 = mad(_7896.y, _8044, _7961.y);
                    float _8054 = abs(_8048);
                    float _8055 = abs(_8050);
                    uint _8057 = asuint(_8054);
                    uint _8058 = asuint(_8055);
                    float _8064 = (((_8057 | _8058) & 2147483647u) == 0u) ? asfloat(_8057 & _8058) : max(_8054, _8055);
                    uint _8104;
                    if ((_8064 < _8042) ? false : true)
                    {
                        _8104 = 8u;
                    }
                    else
                    {
                        uint _8076 = asuint(asfloat(table_lists.Load<uint>((min((((_163 + 896u) >> 5u) << 2u), 2147483584u) >> 2u) * 4)));
                        bool _8078 = (_8076 >> 31u) != 0u;
                        uint _8091 = _8078 ? (_8076 << 4u) : asuint(asfloat(view_shifts.Load<uint>((min((min(_8076, 2097151u) << 2u), 2147483584u) >> 2u) * 4)));
                        uint _8092 = 1324u + _8091;
                        _8104 = (asuint(asfloat(heap_ByteAddressBuffer(min(_8078 ? 606783u : _8076, 999999u)).Load<uint>((min(((_8092 < _8091) ? 1324u : _8092), 2147483584u) >> 2u) * 4))) == 1065353216u) ? 9u : 8u;
                    }
                    float _8106 = mad(_7912.y, _8044, _7977.y);
                    float _8108 = mad(_7912.x, _8043, _7977.x);
                    float _8110 = mad(_7928.y, _8044, _7993.y);
                    float _8112 = mad(_7928.x, _8043, _7993.x);
                    uint _8121 = asuint(asfloat(table_lists.Load<uint>((min(((_81 >> 5u) << 2u), 2147483584u) >> 2u) * 4)));
                    bool _8123 = (_8121 >> 31u) != 0u;
                    uint _8124 = min((_8123 ? 606783u : _8121), 999999u);
                    uint _8136 = _8123 ? (_8121 << 4u) : asuint(asfloat(view_shifts.Load<uint>((min((min(_8121, 2097151u) << 2u), 2147483584u) >> 2u) * 4)));
                    uint _8137 = 272u + _8136;
                    uint _8146 = 276u + _8136;
                    float _8154 = asfloat(heap_ByteAddressBuffer(_8124).Load<uint>((min(((_8146 < _8136) ? 276u : _8146), 2147483584u) >> 2u) * 4));
                    uint _8155 = 280u + _8136;
                    uint _8166 = min((_7622 + 272u), 2147483584u) >> 2u;
                    float4 _8179 = asfloat(uint4(heap_ByteAddressBuffer(_7620).Load<uint>((_8166) * 4), heap_ByteAddressBuffer(_7620).Load<uint>((_8166 + 1u) * 4), heap_ByteAddressBuffer(_7620).Load<uint>((_8166 + 2u) * 4), heap_ByteAddressBuffer(_7620).Load<uint>((_8166 + 3u) * 4)));
                    uint _8190 = min((_7622 + 288u), 2147483584u) >> 2u;
                    float4 _8203 = asfloat(uint4(heap_ByteAddressBuffer(_7620).Load<uint>((_8190) * 4), heap_ByteAddressBuffer(_7620).Load<uint>((_8190 + 1u) * 4), heap_ByteAddressBuffer(_7620).Load<uint>((_8190 + 2u) * 4), heap_ByteAddressBuffer(_7620).Load<uint>((_8190 + 3u) * 4)));
                    float _8212 = abs(_8108);
                    float _8213 = abs(_8106);
                    uint _8215 = asuint(_8212);
                    uint _8216 = asuint(_8213);
                    float _8222 = (((_8215 | _8216) & 2147483647u) == 0u) ? asfloat(_8215 & _8216) : max(_8212, _8213);
                    uint _8227 = min((_7622 + 304u), 2147483584u) >> 2u;
                    float4 _8240 = asfloat(uint4(heap_ByteAddressBuffer(_7620).Load<uint>((_8227) * 4), heap_ByteAddressBuffer(_7620).Load<uint>((_8227 + 1u) * 4), heap_ByteAddressBuffer(_7620).Load<uint>((_8227 + 2u) * 4), heap_ByteAddressBuffer(_7620).Load<uint>((_8227 + 3u) * 4)));
                    float _8261 = mad(_7944.y, _8044, _8009.y);
                    float _8263 = mad(_7944.x, _8043, _8009.x);
                    bool _8267 = _1176 ? true : _727;
                    uint _8269 = ((_8222 < _8042) && _8267) ? (2u | _8104) : _8104;
                    float _8270 = abs(_8112);
                    float _8271 = abs(_8110);
                    uint _8273 = asuint(_8270);
                    uint _8274 = asuint(_8271);
                    float _8280 = (((_8273 | _8274) & 2147483647u) == 0u) ? asfloat(_8273 & _8274) : max(_8270, _8271);
                    uint _8285 = asuint(_8064) | asuint(_8222);
                    float _8289 = ((_8285 & 2147483647u) == 0u) ? asfloat(_8285) : min(_8064, _8222);
                    uint _8292 = asuint(_8289) | asuint(_8280);
                    float _8296 = ((_8292 & 2147483647u) == 0u) ? asfloat(_8292) : min(_8289, _8280);
                    precise float _8300 = (-0.0f) - _790;
                    precise float _8301 = _8300 * _8154;
                    precise float _8306 = 1.0f / asfloat(heap_ByteAddressBuffer(_7620).Load<uint>((min((_7622 + 336u), 2147483584u) >> 2u) * 4));
                    uint _8307 = firstbitlow(((_8280 < _8042) && _8267) ? (4u | _8269) : _8269);
                    precise float _8308 = (-0.0f) - _787;
                    uint _8312 = 1065353216u | asuint(_8296);
                    float _8316 = ((_8312 & 2147483647u) == 0u) ? asfloat(_8312) : min(1.0f, _8296);
                    uint _8317 = asuint(_8316);
                    bool _8321 = (1u == _8307) && _8267;
                    precise float _8326 = mad(asfloat(heap_ByteAddressBuffer(_8124).Load<uint>((min(((_8155 < _8136) ? 280u : _8155), 2147483584u) >> 2u) * 4)), _7699, mad(_8308, asfloat(heap_ByteAddressBuffer(_8124).Load<uint>((min(((_8137 < _8136) ? 272u : _8137), 2147483584u) >> 2u) * 4)), ((_8300 == 0.0f) || (_8154 == 0.0f)) ? 0.0f : _8301)) + 1.0f;
                    float _8327 = clamp(_8326, 0.0f, 1.0f);
                    bool _8329 = (2u == _8307) && _8267;
                    bool _8338 = (3u == _8307) && _8267;
                    precise float _8341 = _8327 * _8306;
                    precise float _8348 = 0.5f + float(int(_8307));
                    float _8351 = asfloat(_8338 ? asuint(_8179.w) : (_8329 ? asuint(_8179.z) : (_8321 ? asuint(_8179.y) : asuint(_8179.x))));
                    float _8352 = mad(((_8327 == 0.0f) || (_8306 == 0.0f)) ? 0.0f : _8341, asfloat(_8338 ? asuint(_8203.w) : (_8329 ? asuint(_8203.z) : (_8321 ? asuint(_8203.y) : asuint(_8203.x)))), _8351);
                    uint _8354 = _8338 ? asuint(_8240.w) : (_8329 ? asuint(_8240.z) : (_8321 ? asuint(_8240.y) : asuint(_8240.x)));
                    precise float _8357 = asfloat(_8338 ? asuint(mad(_7944.z, _8045, _8009.z)) : (_8329 ? asuint(mad(_7928.z, _8045, _7993.z)) : (_8321 ? asuint(mad(_7912.z, _8045, _7977.z)) : asuint(mad(_7896.z, _8045, _7961.z))))) - _8351;
                    precise float _8359 = _8348 + asfloat(_8338 ? asuint(_8261) : (_8329 ? asuint(_8110) : (_8321 ? asuint(_8106) : asuint(_8050))));
                    uint _8362 = asuint(_8352) | _8354;
                    precise float _8368 = 0.5f + asfloat(_8338 ? asuint(_8263) : (_8329 ? asuint(_8112) : (_8321 ? asuint(_8108) : asuint(_8048))));
                    precise float _8369 = 0.25f * _8359;
                    uint _8413;
                    if ((3.0f == _7633) && (_1176 || _727))
                    {
                        _8413 = _8317;
                    }
                    else
                    {
                        float _8394 = abs(_8263);
                        float _8395 = abs(_8261);
                        uint _8397 = asuint(_8394);
                        uint _8398 = asuint(_8395);
                        float _8404 = (((_8397 | _8398) & 2147483647u) == 0u) ? asfloat(_8397 & _8398) : max(_8394, _8395);
                        uint _8407 = _8317 | asuint(_8404);
                        _8413 = asuint(((_8407 & 2147483647u) == 0u) ? asfloat(_8407) : min(_8316, _8404));
                    }
                    float _8418 = clamp(mad(asfloat(_8413), 16.666667938232421875f, -7.0f), 0.0f, 1.0f);
                    float _8420 = clamp(mad(_8418, _8418, heap_Texture2D_float4(min(asuint(asfloat(table_lists.Load<uint>((min((((_163 + 1856u) >> 5u) << 2u), 2147483584u) >> 2u) * 4))), 999999u)).SampleCmpLevelZero(_54, float2(_8368, (_8359 == 0.0f) ? 0.0f : _8369), mad(-0.25f, ((_8362 & 2147483647u) == 0u) ? asfloat(_8362) : min(_8352, asfloat(_8354)), _8357)).xxxx.x), 0.0f, 1.0f);
                    float _8422 = clamp(mad(_8418, _8418, 1.0f), 0.0f, 1.0f);
                    precise float _8423 = _8422 * _8420;
                    float _8427 = ((_8422 == 0.0f) || (_8420 == 0.0f)) ? 0.0f : _8423;
                    precise float _8428 = _8427 * _8047;
                    _8616 = asuint(_7699);
                    _8617 = asuint(((_8427 == 0.0f) || (_8047 == 0.0f)) ? 0.0f : _8428);
                }
                precise float _8618 = (-0.00012500000593718141317367553710938f) * _1126;
                precise float _8622 = _790 * _790;
                float _8623 = log2((_1126 == 0.0f) ? 0.0f : _8618);
                precise float _8626 = _2175 - _7138;
                precise float _8628 = 0.25f * _8623;
                precise float _8631 = (-1.44269502162933349609375f) * _7588;
                float _8633 = (_7588 == 0.0f) ? 0.0f : _8631;
                float _8634 = rsqrt(mad(_785, _785, mad(_787, _787, _8622)));
                uint _8638 = 1125515264u | _7132;
                float _8643 = ((_8638 & 2147483647u) == 0u) ? asfloat(_8638) : min(150.0f, asfloat(_7132));
                precise float _8644 = (-1.44269502162933349609375f) * _7597;
                float _8646 = (_7597 == 0.0f) ? 0.0f : _8644;
                precise float _8647 = (-1.44269502162933349609375f) * _7606;
                float _8649 = (_7606 == 0.0f) ? 0.0f : _8647;
                float _8653 = ((asuint(_8626) & 2147483647u) == 0u) ? 0.0f : max(0.0f, _8626);
                precise float _8656 = _8634 * _790;
                bool _8657 = _8634 == 0.0f;
                float _8660 = (_8657 || (_790 == 0.0f)) ? 0.0f : _8656;
                precise float _8661 = _8634 * _787;
                precise float _8665 = _8634 * _785;
                precise float _8669 = _7198 * 0.5f;
                bool _8670 = _7198 == 0.0f;
                float _8671 = _8670 ? 0.0f : _8669;
                uint _8680 = asuint(asfloat(table_lists.Load<uint>((min((((_163 + 800u) >> 5u) << 2u), 2147483584u) >> 2u) * 4)));
                bool _8682 = (_8680 >> 31u) != 0u;
                uint _8683 = min((_8682 ? 606783u : _8680), 999999u);
                uint _8695 = _8682 ? (_8680 << 4u) : asuint(asfloat(view_shifts.Load<uint>((min((min(_8680, 2097151u) << 2u), 2147483584u) >> 2u) * 4)));
                uint _8696 = 236u + _8695;
                uint _8705 = 240u + _8695;
                float _8712 = asfloat(heap_ByteAddressBuffer(_8683).Load<uint>((min(((_8705 < _8695) ? 240u : _8705), 2147483584u) >> 2u) * 4));
                uint _8713 = 244u + _8695;
                float _8721 = asfloat(heap_ByteAddressBuffer(_8683).Load<uint>((min(((_8713 < _8695) ? 244u : _8713), 2147483584u) >> 2u) * 4));
                uint _8722 = asuint(_8721);
                float4 _8736 = heap_Texture1D_float4(min(asuint(asfloat(table_lists.Load<uint>((min((((_163 + 3776u) >> 5u) << 2u), 2147483584u) >> 2u) * 4))), 999999u)).SampleLevel(_51, exp2((_8623 == 0.0f) ? 0.0f : _8628), 0.0f);
                float _8737 = _8736.x;
                float _8738 = _8736.y;
                float _8739 = _8736.z;
                uint _8747 = asuint(asfloat(table_lists.Load<uint>((min(((_81 >> 5u) << 2u), 2147483584u) >> 2u) * 4)));
                bool _8749 = (_8747 >> 31u) != 0u;
                uint _8750 = min((_8749 ? 606783u : _8747), 999999u);
                uint _8762 = _8749 ? (_8747 << 4u) : asuint(asfloat(view_shifts.Load<uint>((min((min(_8747, 2097151u) << 2u), 2147483584u) >> 2u) * 4)));
                uint _8763 = 300u + _8762;
                float _8771 = asfloat(heap_ByteAddressBuffer(_8750).Load<uint>((min(((_8763 < _8762) ? 300u : _8763), 2147483584u) >> 2u) * 4));
                uint _8772 = 304u + _8762;
                float _8779 = asfloat(heap_ByteAddressBuffer(_8750).Load<uint>((min(((_8772 < _8762) ? 304u : _8772), 2147483584u) >> 2u) * 4));
                uint _8780 = 308u + _8762;
                float _8788 = asfloat(heap_ByteAddressBuffer(_8750).Load<uint>((min(((_8780 < _8762) ? 308u : _8780), 2147483584u) >> 2u) * 4));
                precise float _8789 = _7199 * 0.5f;
                bool _8790 = _7199 == 0.0f;
                float _8791 = _8790 ? 0.0f : _8789;
                precise float _8792 = _7200 * 0.5f;
                bool _8793 = _7200 == 0.0f;
                float _8794 = _8793 ? 0.0f : _8792;
                precise float _8798 = 0.25f * _7200;
                float _8799 = _8793 ? 0.0f : _8798;
                precise float _8800 = 0.25f * _7198;
                float _8801 = _8670 ? 0.0f : _8800;
                precise float _8802 = 0.25f * _7199;
                float _8803 = _8790 ? 0.0f : _8802;
                precise float _8807 = 1.0f / _7588;
                precise float _8811 = (-0.0f) - _8671;
                float _8812 = mad(_8811, _8671, 1.0f);
                precise float _8813 = (-0.0f) - _8791;
                float _8814 = mad(_8813, _8791, 1.0f);
                precise float _8815 = _8712 * _8660;
                precise float _8827 = (-0.0f) - _7198;
                float _8828 = mad(_8827, _7198, 1.0f);
                precise float _8829 = (-0.0f) - _7199;
                float _8830 = mad(_8829, _7199, 1.0f);
                precise float _8831 = _7581 * _8807;
                float _8835 = ((_7581 == 0.0f) || (_8807 == 0.0f)) ? 0.0f : _8831;
                precise float _8837 = 1.0f / ((((953267991u | _8722) & 2147483647u) == 0u) ? asfloat(953267991u & _8722) : max(9.9999997473787516355514526367188e-05f, _8721));
                precise float _8838 = (-0.0f) - _8794;
                float _8839 = mad(_8838, _8794, 1.0f);
                precise float _8840 = (-0.0f) - _8801;
                float _8841 = mad(_8840, _8801, 1.0f);
                precise float _8842 = (-0.0f) - _7200;
                float _8843 = mad(_8842, _7200, 1.0f);
                precise float _8845 = mad(_8721, (_8657 || (_785 == 0.0f)) ? 0.0f : _8665, mad(asfloat(heap_ByteAddressBuffer(_8683).Load<uint>((min(((_8696 < _8695) ? 236u : _8696), 2147483584u) >> 2u) * 4)), (_8657 || (_787 == 0.0f)) ? 0.0f : _8661, ((_8712 == 0.0f) || (_8660 == 0.0f)) ? 0.0f : _8815)) * 2.0f;
                uint _8854 = asuint(asfloat(table_lists.Load<uint>((min((((_163 + 1024u) >> 5u) << 2u), 2147483584u) >> 2u) * 4)));
                bool _8856 = (_8854 >> 31u) != 0u;
                uint _8869 = _8856 ? (_8854 << 4u) : asuint(asfloat(view_shifts.Load<uint>((min((min(_8854, 2097151u) << 2u), 2147483584u) >> 2u) * 4)));
                uint _8870 = 84u + _8869;
                float _8878 = asfloat(heap_ByteAddressBuffer(min(_8856 ? 606783u : _8854, 999999u)).Load<uint>((min(((_8870 < _8869) ? 84u : _8870), 2147483584u) >> 2u) * 4));
                precise float _8879 = (-0.0f) - _8803;
                float _8880 = mad(_8879, _8803, 1.0f);
                precise float _8881 = (-0.0f) - _8799;
                float _8882 = mad(_8881, _8799, 1.0f);
                precise float _8883 = 1.0f / _7606;
                precise float _8884 = (-0.0f) - _8845;
                float _8890 = log2(mad(_8884, _7198, mad(_7198, _7198, 1.0f)));
                float _8895 = log2(mad(_8884, _7199, mad(_7199, _7199, 1.0f)));
                float _8896 = asfloat(_8616);
                float _8897 = mad(_8896, _8837, 1.0f);
                precise float _8898 = _8653 * _8837;
                float _8902 = ((_8653 == 0.0f) || (_8837 == 0.0f)) ? 0.0f : _8898;
                precise float _8903 = _7599 * _8883;
                float _8907 = ((_7599 == 0.0f) || (_8883 == 0.0f)) ? 0.0f : _8903;
                precise float _8908 = _8646 * _8643;
                bool _8909 = _8646 == 0.0f;
                bool _8910 = _8643 == 0.0f;
                float _8913 = log2(mad(_8884, _7200, mad(_7200, _7200, 1.0f)));
                precise float _8914 = 1.5f * _8890;
                precise float _8917 = _8633 * _8902;
                bool _8918 = _8633 == 0.0f;
                bool _8919 = _8902 == 0.0f;
                float _8922 = log2(mad(_8884, _8671, mad(_8671, _8671, 1.0f)));
                precise float _8923 = 1.5f * _8895;
                float _8926 = log2(mad(_8884, _8791, mad(_8791, _8791, 1.0f)));
                precise float _8927 = 1.5f * _8913;
                float _8930 = log2(mad(_8884, _8794, mad(_8794, _8794, 1.0f)));
                precise float _8931 = 1.5f * _8922;
                precise float _8934 = _8897 * _8643;
                float _8937 = ((_8897 == 0.0f) || _8910) ? 0.0f : _8934;
                float _8938 = log2(mad(_8884, _8801, mad(_8801, _8801, 1.0f)));
                precise float _8939 = 1.5f * _8926;
                precise float _8942 = _8633 * _8937;
                bool _8943 = _8937 == 0.0f;
                precise float _8946 = _8646 * _8937;
                precise float _8949 = _8649 * _8937;
                bool _8950 = _8649 == 0.0f;
                float _8953 = log2(mad(_8884, _8803, mad(_8803, _8803, 1.0f)));
                precise float _8954 = 1.5f * _8930;
                precise float _8957 = _8646 * _8902;
                precise float _8960 = _8649 * _8902;
                float _8963 = asfloat(_8617);
                precise float _8964 = _8779 * _8963;
                bool _8966 = _8963 == 0.0f;
                float _8968 = ((_8779 == 0.0f) || _8966) ? 0.0f : _8964;
                float _8969 = log2(mad(_8884, _8799, mad(_8799, _8799, 1.0f)));
                precise float _8970 = 1.5f * _8938;
                precise float _8973 = _8633 * _8643;
                precise float _8976 = _8649 * _8643;
                precise float _8980 = 1.5f * _8953;
                precise float _8984 = 1.5f * _8969;
                precise float _8991 = 1.0f / exp2((_8890 == 0.0f) ? 0.0f : _8914);
                precise float _8992 = 1.0f / exp2((_8895 == 0.0f) ? 0.0f : _8923);
                precise float _8993 = 1.0f / exp2((_8913 == 0.0f) ? 0.0f : _8927);
                precise float _8994 = _8828 * _8991;
                float _8998 = ((_8828 == 0.0f) || (_8991 == 0.0f)) ? 0.0f : _8994;
                precise float _8999 = _8771 * _8963;
                float _9002 = ((_8771 == 0.0f) || _8966) ? 0.0f : _8999;
                precise float _9003 = _8788 * _8963;
                float _9006 = ((_8788 == 0.0f) || _8966) ? 0.0f : _9003;
                precise float _9008 = _8830 * _8992;
                float _9012 = ((_8830 == 0.0f) || (_8992 == 0.0f)) ? 0.0f : _9008;
                precise float _9013 = 0.079577468335628509521484375f * _8998;
                precise float _9016 = _8878 * _9006;
                bool _9017 = _8878 == 0.0f;
                float _9020 = (_9017 || (_9006 == 0.0f)) ? 0.0f : _9016;
                precise float _9022 = _8843 * _8993;
                float _9026 = ((_8843 == 0.0f) || (_8993 == 0.0f)) ? 0.0f : _9022;
                precise float _9027 = 0.079577468335628509521484375f * _9012;
                precise float _9031 = 0.079577468335628509521484375f * _9026;
                precise float _9034 = 1.0f / exp2((_8922 == 0.0f) ? 0.0f : _8931);
                precise float _9035 = 1.0f / exp2((_8926 == 0.0f) ? 0.0f : _8939);
                precise float _9036 = 1.0f / exp2((_8930 == 0.0f) ? 0.0f : _8954);
                precise float _9037 = _8812 * _9034;
                precise float _9042 = 1.0f / exp2((_8938 == 0.0f) ? 0.0f : _8970);
                precise float _9043 = _8814 * _9035;
                precise float _9050 = 1.0f / exp2((_8953 == 0.0f) ? 0.0f : _8980);
                precise float _9051 = _8839 * _9036;
                precise float _9057 = 1.0f / exp2((_8969 == 0.0f) ? 0.0f : _8984);
                precise float _9058 = _8841 * _9042;
                precise float _9064 = _8878 * _9002;
                float _9067 = (_9017 || (_9002 == 0.0f)) ? 0.0f : _9064;
                precise float _9068 = _8878 * _8968;
                float _9071 = (_9017 || (_8968 == 0.0f)) ? 0.0f : _9068;
                precise float _9073 = _8880 * _9050;
                float _9078 = mad(0.01989436708390712738037109375f, ((_8841 == 0.0f) || (_9042 == 0.0f)) ? 0.0f : _9058, mad(0.0397887341678142547607421875f, ((_8812 == 0.0f) || (_9034 == 0.0f)) ? 0.0f : _9037, (_8998 == 0.0f) ? 0.0f : _9013));
                precise float _9081 = _8882 * _9057;
                float _9086 = mad(0.01989436708390712738037109375f, ((_8880 == 0.0f) || (_9050 == 0.0f)) ? 0.0f : _9073, mad(0.0397887341678142547607421875f, ((_8814 == 0.0f) || (_9035 == 0.0f)) ? 0.0f : _9043, (_9012 == 0.0f) ? 0.0f : _9027));
                float _9089 = mad(0.01989436708390712738037109375f, ((_8882 == 0.0f) || (_9057 == 0.0f)) ? 0.0f : _9081, mad(0.0397887341678142547607421875f, ((_8839 == 0.0f) || (_9036 == 0.0f)) ? 0.0f : _9051, (_9026 == 0.0f) ? 0.0f : _9031));
                precise float _9091 = 1.0f - exp2((_8918 || _8943) ? 0.0f : _8942);
                float _9092 = exp2((_8918 || _8919) ? 0.0f : _8917);
                precise float _9093 = 1.0f - exp2((_8950 || _8943) ? 0.0f : _8949);
                float _9094 = exp2((_8950 || _8919) ? 0.0f : _8960);
                precise float _9095 = 1.0f - exp2((_8909 || _8943) ? 0.0f : _8946);
                float _9096 = exp2((_8909 || _8919) ? 0.0f : _8957);
                precise float _9097 = _9092 * _9091;
                float _9101 = ((_9092 == 0.0f) || (_9091 == 0.0f)) ? 0.0f : _9097;
                precise float _9102 = 1.0f / _8897;
                precise float _9103 = _9094 * _9093;
                float _9107 = ((_9094 == 0.0f) || (_9093 == 0.0f)) ? 0.0f : _9103;
                precise float _9108 = 1.0f / _7597;
                precise float _9109 = _9096 * _9095;
                float _9113 = ((_9096 == 0.0f) || (_9095 == 0.0f)) ? 0.0f : _9109;
                float _9114 = exp2((_8909 || _8910) ? 0.0f : _8908);
                precise float _9116 = _9113 * _9102;
                bool _9118 = _9102 == 0.0f;
                float _9121 = clamp(((_9113 == 0.0f) || _9118) ? 0.0f : _9116, 0.0f, 1.0f);
                precise float _9122 = _9101 * _9102;
                float _9126 = clamp(((_9101 == 0.0f) || _9118) ? 0.0f : _9122, 0.0f, 1.0f);
                precise float _9127 = _9107 * _9102;
                float _9131 = clamp(((_9107 == 0.0f) || _9118) ? 0.0f : _9127, 0.0f, 1.0f);
                float _9133 = exp2((_8918 || _8910) ? 0.0f : _8973);
                precise float _9135 = _7590 * _9108;
                float _9139 = ((_7590 == 0.0f) || (_9108 == 0.0f)) ? 0.0f : _9135;
                float _9140 = exp2((_8950 || _8910) ? 0.0f : _8976);
                precise float _9142 = _9067 * _8737;
                float _9146 = ((_9067 == 0.0f) || (_8737 == 0.0f)) ? 0.0f : _9142;
                precise float _9147 = _9071 * _8738;
                float _9151 = ((_9071 == 0.0f) || (_8738 == 0.0f)) ? 0.0f : _9147;
                precise float _9152 = _9020 * _8739;
                float _9156 = ((_9020 == 0.0f) || (_8739 == 0.0f)) ? 0.0f : _9152;
                precise float _9157 = _9146 * _9078;
                float _9161 = ((_9146 == 0.0f) || (_9078 == 0.0f)) ? 0.0f : _9157;
                precise float _9162 = _9151 * _9086;
                float _9166 = ((_9151 == 0.0f) || (_9086 == 0.0f)) ? 0.0f : _9162;
                precise float _9167 = _9156 * _9089;
                float _9171 = ((_9156 == 0.0f) || (_9089 == 0.0f)) ? 0.0f : _9167;
                precise float _9172 = _9161 * _8835;
                float _9176 = ((_9161 == 0.0f) || (_8835 == 0.0f)) ? 0.0f : _9172;
                precise float _9178 = _9166 * _9139;
                float _9182 = ((_9166 == 0.0f) || (_9139 == 0.0f)) ? 0.0f : _9178;
                precise float _9183 = _9171 * _8907;
                float _9187 = ((_9171 == 0.0f) || (_8907 == 0.0f)) ? 0.0f : _9183;
                precise float _9188 = _9176 * _9126;
                float _9192 = ((_9176 == 0.0f) || (_9126 == 0.0f)) ? 0.0f : _9188;
                precise float _9193 = _9182 * _9121;
                float _9197 = ((_9182 == 0.0f) || (_9121 == 0.0f)) ? 0.0f : _9193;
                precise float _9198 = _9187 * _9131;
                float _9202 = ((_9187 == 0.0f) || (_9131 == 0.0f)) ? 0.0f : _9198;
                uint _9252;
                uint _9253;
                uint _9254;
                uint _9255;
                uint _9256;
                if ((0u == _724) || (_1176 || _7103))
                {
                    _9252 = asuint(_9131);
                    _9253 = asuint(_9176);
                    _9254 = asuint(_9140);
                    _9255 = asuint(_9114);
                    _9256 = asuint(_9133);
                }
                else
                {
                    float _9205 = asfloat(_7607);
                    precise float _9206 = (-0.0f) - _9205;
                    precise float _9207 = _8896 * _9206;
                    float _9211 = ((_8896 == 0.0f) || (_9206 == 0.0f)) ? 0.0f : _9207;
                    precise float _9212 = (-0.0f) - _9211;
                    float _9214 = mad(-1.3224999904632568359375f, mad(_9212, _9211, 1.0f), 1.0f);
                    float _9219 = mad(1.14999997615814208984375f, _9211, sqrt(_9214));
                    precise float _9221 = _9219 * _9205;
                    uint _9229 = (0.0f <= _9214) ? asuint(mad(-1.14999997615814208984375f, _785, ((_9219 == 0.0f) || (_9205 == 0.0f)) ? 0.0f : _9221)) : 0u;
                    float _9230 = asfloat(_9229);
                    float _9235 = asfloat(((0.0f < _9230) || (0.0f > _9230)) ? 1065353216u : 0u);
                    precise float _9236 = _9235 * _9133;
                    bool _9237 = _9235 == 0.0f;
                    precise float _9242 = _9235 * _9114;
                    precise float _9247 = _9235 * _9140;
                    _9252 = _9229;
                    _9253 = asuint(_9214);
                    _9254 = asuint((_9237 || (_9140 == 0.0f)) ? 0.0f : _9247);
                    _9255 = asuint((_9237 || (_9114 == 0.0f)) ? 0.0f : _9242);
                    _9256 = asuint((_9237 || (_9133 == 0.0f)) ? 0.0f : _9236);
                }
                float _9257 = asfloat(_7607);
                precise float _9258 = _9257 * _8896;
                float _9263 = asfloat(_9252);
                float _9264 = _7117 ? (((_9257 == 0.0f) || (_8896 == 0.0f)) ? 0.0f : _9258) : _9263;
                uint _9265 = asuint(_9264);
                precise float _9274 = 1.0f - (_7117 ? ((((953267991u | _9265) & 2147483647u) == 0u) ? asfloat(953267991u & _9265) : max(9.9999997473787516355514526367188e-05f, _9264)) : _9263);
                float _9275 = _7117 ? _9274 : _9263;
                precise float _9276 = _9275 * _9275;
                float _9277 = asfloat(_9253);
                float _9278 = _7117 ? _9276 : _9277;
                precise float _9279 = _9278 * _9278;
                float _9280 = _7117 ? _9279 : _9277;
                precise float _9281 = _9280 * _9275;
                float _9290 = _7117 ? mad(_7117 ? (((_9280 == 0.0f) || (_9275 == 0.0f)) ? 0.0f : _9281) : _9263, -0.980000019073486328125f, 0.980000019073486328125f) : _9263;
                precise float _9291 = _9290 * _9192;
                bool _9292 = _9290 == 0.0f;
                precise float _9298 = _9290 * _9197;
                precise float _9304 = _9290 * _9202;
                _9310 = _9254;
                _9311 = _9255;
                _9312 = _9256;
                _9313 = asuint(_7117 ? ((_9292 || (_9197 == 0.0f)) ? 0.0f : _9298) : _9197);
                _9314 = asuint(_7117 ? ((_9292 || (_9192 == 0.0f)) ? 0.0f : _9291) : _9192);
                _9315 = asuint(_7117 ? ((_9292 || (_9202 == 0.0f)) ? 0.0f : _9304) : _9202);
                _9316 = asuint(_9086);
                _9317 = asuint(_9089);
            }
            float _9318 = asfloat(_9312);
            float _9319 = asfloat(_7051);
            float _9320 = asfloat(_9314);
            float _9323 = asfloat(_9311);
            float _9324 = asfloat(_7052);
            float _9325 = asfloat(_9313);
            float _9328 = asfloat(_9310);
            float _9329 = asfloat(_7048);
            float _9330 = asfloat(_9315);
            float _9333 = asfloat(_7101);
            float _9336 = asfloat(_7102);
            float _9339 = asfloat(_7100);
            precise float _9342 = _9318 * _9333;
            float _9346 = ((_9318 == 0.0f) || (_9333 == 0.0f)) ? 0.0f : _9342;
            uint _9347 = asuint(_9346);
            precise float _9348 = _9328 * _9339;
            float _9352 = ((_9328 == 0.0f) || (_9339 == 0.0f)) ? 0.0f : _9348;
            uint _9353 = asuint(_9352);
            uint _9354 = _727 ? asuint(mad(_9318, _9319, _9320)) : asuint(mad(_9320, _9333, _9319));
            uint _9355 = _727 ? asuint(mad(_9323, _9324, _9325)) : asuint(mad(_9325, _9336, _9324));
            uint _9356 = _727 ? asuint(mad(_9328, _9329, _9330)) : asuint(mad(_9330, _9339, _9329));
            precise float _9357 = _9323 * _9336;
            float _9361 = ((_9323 == 0.0f) || (_9336 == 0.0f)) ? 0.0f : _9357;
            uint _9362 = asuint(_9361);
            uint _9584;
            uint _9585;
            uint _9586;
            uint _9587;
            uint _9588;
            uint _9589;
            if (_1176)
            {
                uint _9371 = asuint(asfloat(table_lists.Load<uint>((min((((_163 + 800u) >> 5u) << 2u), 2147483584u) >> 2u) * 4)));
                bool _9373 = (_9371 >> 31u) != 0u;
                uint _9374 = min((_9373 ? 606783u : _9371), 999999u);
                uint _9386 = _9373 ? (_9371 << 4u) : asuint(asfloat(view_shifts.Load<uint>((min((min(_9371, 2097151u) << 2u), 2147483584u) >> 2u) * 4)));
                uint _9387 = 600u + _9386;
                uint _9395 = 604u + _9386;
                precise float _9403 = _1180 - asfloat(heap_ByteAddressBuffer(_9374).Load<uint>((min(((_9395 < _9386) ? 604u : _9395), 2147483584u) >> 2u) * 4));
                precise float _9404 = _1179 - asfloat(heap_ByteAddressBuffer(_9374).Load<uint>((min(((_9387 < _9386) ? 600u : _9387), 2147483584u) >> 2u) * 4));
                precise float _9408 = sqrt(mad(_9404, _9404, mad(_9403, _9403, _1182))) - _1172;
                precise float _9409 = _9408 - _1157;
                precise float _9410 = _9409 * _1159;
                uint _13314;
                uint _13315;
                uint _13316;
                uint _13317;
                uint _13318;
                uint _13319;
                if (0.0f < clamp(((_9409 == 0.0f) || (_1159 == 0.0f)) ? 0.0f : _9410, 0.0f, 1.0f))
                {
                    float _9417 = abs(_787);
                    float _9418 = abs(_790);
                    float _9419 = abs(_785);
                    bool _9422 = (_9419 >= _9417) && (_9419 >= _9418);
                    bool _9423 = _9418 >= _9417;
                    precise float _9426 = (_9422 ? _785 : (_9423 ? _790 : _787)) * 2.0f;
                    bool _9427 = _790 < 0.0f;
                    precise float _9428 = (-0.0f) - _790;
                    precise float _9429 = (-0.0f) - _785;
                    precise float _9434 = 1.0f / abs(_9426);
                    bool _9435 = _785 < 0.0f;
                    bool _9436 = _787 < 0.0f;
                    precise float _9437 = (-0.0f) - _787;
                    precise float _9447 = (_9422 ? (_9435 ? _9437 : _787) : (_9423 ? _787 : (_9436 ? _785 : _9429))) * _9434;
                    precise float _9448 = _9447 + 1.5f;
                    precise float _9449 = (_9422 ? _9428 : (_9423 ? (_9427 ? _9429 : _785) : _9428)) * _9434;
                    precise float _9450 = _9449 + 1.5f;
                    uint _9459 = asuint(asfloat(table_lists.Load<uint>((min((((_163 + 704u) >> 5u) << 2u), 2147483584u) >> 2u) * 4)));
                    bool _9461 = (_9459 >> 31u) != 0u;
                    uint _9474 = _9461 ? (_9459 << 4u) : asuint(asfloat(view_shifts.Load<uint>((min((min(_9459, 2097151u) << 2u), 2147483584u) >> 2u) * 4)));
                    uint _9475 = 8u + _9474;
                    float _9482 = asfloat(heap_ByteAddressBuffer(min(_9461 ? 606783u : _9459, 999999u)).Load<uint>((min(((_9475 < _9474) ? 8u : _9475), 2147483584u) >> 2u) * 4));
                    precise float _9495 = _9448 * 2.0f;
                    precise float _9496 = _9495 - 3.0f;
                    precise float _9497 = _9450 * 2.0f;
                    precise float _9498 = _9497 - 3.0f;
                    precise float _9499 = (-0.0f) - _9496;
                    precise float _9500 = (-0.0f) - _9498;
                    uint _9501 = uint(_9422 ? (_9435 ? 5.0f : 4.0f) : (_9423 ? (_9427 ? 3.0f : 2.0f) : float(_9436)));
                    bool _9502 = _9501 == 1u;
                    bool _9504 = _9501 == 2u;
                    bool _9506 = _9501 == 3u;
                    bool _9508 = _9501 == 4u;
                    bool _9510 = _9501 == 5u;
                    float _9511 = _9510 ? _9499 : (_9508 ? _9496 : (_9506 ? _9496 : (_9504 ? _9496 : (_9502 ? (-1.0f) : 1.0f))));
                    float _9515 = _9510 ? _9500 : (_9508 ? _9500 : (_9506 ? (-1.0f) : (_9504 ? 1.0f : _9500)));
                    float _9520 = _9510 ? (-1.0f) : (_9508 ? 1.0f : (_9506 ? _9500 : (_9504 ? _9498 : (_9502 ? _9496 : _9499))));
                    float4 _9522 = heap_TextureCube_float4(min(asuint(asfloat(table_lists.Load<uint>((min((((_163 + 3328u) >> 5u) << 2u), 2147483584u) >> 2u) * 4))), 999999u)).SampleLevel(_51, float3(_9511, _9515, _9520), 0.0f);
                    float _9524 = _9522.x;
                    float _9525 = _9522.y;
                    float _9526 = _9522.z;
                    float4 _9539 = heap_TextureCube_float4(min(asuint(asfloat(table_lists.Load<uint>((min((((_163 + 3712u) >> 5u) << 2u), 2147483584u) >> 2u) * 4))), 999999u)).SampleLevel(_51, float3(_9511, _9515, _9520), 0.0f);
                    float _9541 = _9539.x;
                    float _9542 = _9539.y;
                    float _9543 = _9539.z;
                    precise float _9544 = _9482 * _9524;
                    bool _9545 = _9482 == 0.0f;
                    precise float _9549 = _9482 * _9525;
                    precise float _9553 = _9482 * _9526;
                    precise float _9557 = _9543 * _9352;
                    precise float _9563 = _9542 * _9361;
                    precise float _9578 = _9541 * _9346;
                    _13314 = asuint(mad(_9541, asfloat(_9354), (_9545 || (_9524 == 0.0f)) ? 0.0f : _9544));
                    _13315 = asuint(mad(_9542, asfloat(_9355), (_9545 || (_9525 == 0.0f)) ? 0.0f : _9549));
                    _13316 = asuint(mad(_9543, asfloat(_9356), (_9545 || (_9526 == 0.0f)) ? 0.0f : _9553));
                    _13317 = asuint(((_9543 == 0.0f) || (_9352 == 0.0f)) ? 0.0f : _9557);
                    _13318 = asuint(((_9542 == 0.0f) || (_9361 == 0.0f)) ? 0.0f : _9563);
                    _13319 = asuint(((_9541 == 0.0f) || (_9346 == 0.0f)) ? 0.0f : _9578);
                }
                else
                {
                    _13314 = _9354;
                    _13315 = _9355;
                    _13316 = _9356;
                    _13317 = _9353;
                    _13318 = _9362;
                    _13319 = _9347;
                }
                _9584 = _13314;
                _9585 = _13315;
                _9586 = _13316;
                _9587 = _13317;
                _9588 = _13318;
                _9589 = _13319;
            }
            else
            {
                _9584 = _9354;
                _9585 = _9355;
                _9586 = _9356;
                _9587 = _9353;
                _9588 = _9362;
                _9589 = _9347;
            }
            float _9593 = mad(asfloat(_9589), asfloat(_2160), asfloat(_9584));
            float _9598 = mad(asfloat(_9588), asfloat(_2161), asfloat(_9585));
            float _9602 = mad(asfloat(_9587), asfloat(_2162), asfloat(_9586));
            uint _9610 = asuint(asfloat(table_lists.Load<uint>((min(((_81 >> 5u) << 2u), 2147483584u) >> 2u) * 4)));
            bool _9612 = (_9610 >> 31u) != 0u;
            uint _9613 = min((_9612 ? 606783u : _9610), 999999u);
            uint _9625 = _9612 ? (_9610 << 4u) : asuint(asfloat(view_shifts.Load<uint>((min((min(_9610, 2097151u) << 2u), 2147483584u) >> 2u) * 4)));
            uint _9626 = 328u + _9625;
            uint _9635 = 332u + _9625;
            uint _9644 = 336u + _9625;
            precise float _9652 = asfloat(heap_ByteAddressBuffer(_9613).Load<uint>((min(((_9626 < _9625) ? 328u : _9626), 2147483584u) >> 2u) * 4)) + (-1.0f);
            precise float _9653 = asfloat(heap_ByteAddressBuffer(_9613).Load<uint>((min(((_9635 < _9625) ? 332u : _9635), 2147483584u) >> 2u) * 4)) + (-1.0f);
            precise float _9654 = asfloat(heap_ByteAddressBuffer(_9613).Load<uint>((min(((_9644 < _9625) ? 336u : _9644), 2147483584u) >> 2u) * 4)) + (-1.0f);
            float _9655 = asfloat((1u == (1u & (_480 >> 28u))) ? 1065353216u : 0u);
            float _9656 = mad(_9652, _9655, 1.0f);
            float _9657 = mad(_9653, _9655, 1.0f);
            float _9658 = mad(_9654, _9655, 1.0f);
            precise float _9659 = _9656 * _9593;
            float _9663 = ((_9656 == 0.0f) || (_9593 == 0.0f)) ? 0.0f : _9659;
            precise float _9665 = _9657 * _9598;
            float _9669 = ((_9657 == 0.0f) || (_9598 == 0.0f)) ? 0.0f : _9665;
            precise float _9671 = _9658 * _9602;
            float _9675 = ((_9658 == 0.0f) || (_9602 == 0.0f)) ? 0.0f : _9671;
            uint _10666;
            uint _10667;
            uint _10668;
            uint _10669;
            uint _10670;
            if (_1176 ? _727 : true)
            {
                _10666 = asuint(_9669);
                _10667 = asuint(_9675);
                _10668 = _7100;
                _10669 = _9588;
                _10670 = asuint(_9663);
            }
            else
            {
                precise float _9678 = 10000.0f - _1126;
                precise float _9680 = 10000.0f - _1124;
                uint _9681 = asuint(_9680);
                precise float _9682 = 10000.0f - _1125;
                uint _9683 = asuint(_9682);
                precise float _9684 = _1172 + _9678;
                precise float _9686 = _9684 * _9684;
                bool _9688 = (-0.0f) < _785;
                uint _9993;
                uint _9994;
                uint _9995;
                uint _9996;
                uint _9997;
                uint _9998;
                uint _9999;
                if (_9688)
                {
                    float _9692 = ((asuint(_9678) & 2147483647u) == 0u) ? 0.0f : max(0.0f, _9678);
                    precise float _9693 = _9692 * _2165;
                    float _9697 = ((_9692 == 0.0f) || (_2165 == 0.0f)) ? 0.0f : _9693;
                    uint _9706 = asuint(asfloat(table_lists.Load<uint>((min((((_163 + 896u) >> 5u) << 2u), 2147483584u) >> 2u) * 4)));
                    bool _9708 = (_9706 >> 31u) != 0u;
                    uint _9709 = min((_9708 ? 606783u : _9706), 999999u);
                    uint _9721 = _9708 ? (_9706 << 4u) : asuint(asfloat(view_shifts.Load<uint>((min((min(_9706, 2097151u) << 2u), 2147483584u) >> 2u) * 4)));
                    uint _9722 = 1760u + _9721;
                    uint _9730 = 1764u + _9721;
                    uint _9738 = 1772u + _9721;
                    uint _9746 = 1776u + _9721;
                    uint _9764 = asuint(asfloat(table_lists.Load<uint>((min((((_163 + 800u) >> 5u) << 2u), 2147483584u) >> 2u) * 4)));
                    bool _9766 = (_9764 >> 31u) != 0u;
                    uint _9767 = min((_9766 ? 606783u : _9764), 999999u);
                    uint _9779 = _9766 ? (_9764 << 4u) : asuint(asfloat(view_shifts.Load<uint>((min((min(_9764, 2097151u) << 2u), 2147483584u) >> 2u) * 4)));
                    uint _9780 = 600u + _9779;
                    uint _9788 = 604u + _9779;
                    uint _9804 = asuint(asfloat(table_lists.Load<uint>((min((((_163 + 704u) >> 5u) << 2u), 2147483584u) >> 2u) * 4)));
                    bool _9806 = (_9804 >> 31u) != 0u;
                    uint _9819 = _9806 ? (_9804 << 4u) : asuint(asfloat(view_shifts.Load<uint>((min((min(_9804, 2097151u) << 2u), 2147483584u) >> 2u) * 4)));
                    uint _9820 = 8u + _9819;
                    float _9827 = asfloat(heap_ByteAddressBuffer(min(_9806 ? 606783u : _9804, 999999u)).Load<uint>((min(((_9820 < _9819) ? 8u : _9820), 2147483584u) >> 2u) * 4));
                    precise float _9829 = _9682 - asfloat(heap_ByteAddressBuffer(_9767).Load<uint>((min(((_9788 < _9779) ? 604u : _9788), 2147483584u) >> 2u) * 4));
                    precise float _9830 = _9680 - asfloat(heap_ByteAddressBuffer(_9767).Load<uint>((min(((_9780 < _9779) ? 600u : _9780), 2147483584u) >> 2u) * 4));
                    float4 _9846 = heap_Texture2D_float4(min(asuint(asfloat(table_lists.Load<uint>((min((((_163 + 1728u) >> 5u) << 2u), 2147483584u) >> 2u) * 4))), 999999u)).SampleLevel(_51, float2(mad(asfloat(heap_ByteAddressBuffer(_9709).Load<uint>((min(((_9722 < _9721) ? 1760u : _9722), 2147483584u) >> 2u) * 4)), mad(_9697, _787, _9680), asfloat(heap_ByteAddressBuffer(_9709).Load<uint>((min(((_9738 < _9721) ? 1772u : _9738), 2147483584u) >> 2u) * 4))), mad(asfloat(heap_ByteAddressBuffer(_9709).Load<uint>((min(((_9730 < _9721) ? 1764u : _9730), 2147483584u) >> 2u) * 4)), mad(_9697, _790, _9682), asfloat(heap_ByteAddressBuffer(_9709).Load<uint>((min(((_9746 < _9721) ? 1776u : _9746), 2147483584u) >> 2u) * 4)))), 0.0f);
                    float _9848 = _9846.x;
                    float _9849 = _9846.y;
                    float _9850 = _9846.z;
                    float _9851 = mad(_9830, _9830, mad(_9829, _9829, _9686));
                    precise float _9854 = sqrt(_9851) - _1172;
                    precise float _9855 = _9854 - _1157;
                    precise float _9856 = _9855 * _1159;
                    precise float _9863 = _9827 * _9848;
                    bool _9864 = _9827 == 0.0f;
                    float _9867 = (_9864 || (_9848 == 0.0f)) ? 0.0f : _9863;
                    precise float _9869 = _9827 * _9849;
                    float _9872 = (_9864 || (_9849 == 0.0f)) ? 0.0f : _9869;
                    precise float _9874 = _9827 * _9850;
                    float _9877 = (_9864 || (_9850 == 0.0f)) ? 0.0f : _9874;
                    uint _13307;
                    uint _13308;
                    uint _13309;
                    uint _13310;
                    uint _13311;
                    uint _13312;
                    uint _13313;
                    if (0.0f >= clamp(((_9855 == 0.0f) || (_1159 == 0.0f)) ? 0.0f : _9856, 0.0f, 1.0f))
                    {
                        _13307 = _788;
                        _13308 = _791;
                        _13309 = asuint(_9877);
                        _13310 = asuint(_9867);
                        _13311 = asuint(_9872);
                        _13312 = _9683;
                        _13313 = asuint(_9851);
                    }
                    else
                    {
                        precise float _9879 = (-0.0f) - _785;
                        float _9880 = abs(_787);
                        float _9881 = abs(_790);
                        float _9882 = abs(_9879);
                        bool _9885 = (_9882 >= _9880) && (_9882 >= _9881);
                        bool _9886 = _9881 >= _9880;
                        precise float _9889 = (_9885 ? _9879 : (_9886 ? _790 : _787)) * 2.0f;
                        bool _9890 = _790 < 0.0f;
                        precise float _9891 = (-0.0f) - _790;
                        precise float _9892 = (-0.0f) - _9879;
                        precise float _9897 = 1.0f / abs(_9889);
                        bool _9898 = _9879 < 0.0f;
                        bool _9899 = _787 < 0.0f;
                        precise float _9900 = (-0.0f) - _787;
                        precise float _9910 = (_9885 ? (_9898 ? _9900 : _787) : (_9886 ? _787 : (_9899 ? _9879 : _9892))) * _9897;
                        precise float _9911 = _9910 + 1.5f;
                        precise float _9912 = (_9885 ? _9891 : (_9886 ? (_9890 ? _9892 : _9879) : _9891)) * _9897;
                        precise float _9913 = _9912 + 1.5f;
                        precise float _9925 = _9911 * 2.0f;
                        precise float _9926 = _9925 - 3.0f;
                        precise float _9927 = _9913 * 2.0f;
                        precise float _9928 = _9927 - 3.0f;
                        precise float _9929 = (-0.0f) - _9926;
                        precise float _9930 = (-0.0f) - _9928;
                        uint _9931 = uint(_9885 ? (_9898 ? 5.0f : 4.0f) : (_9886 ? (_9890 ? 3.0f : 2.0f) : float(_9899)));
                        bool _9932 = _9931 == 1u;
                        bool _9934 = _9931 == 2u;
                        bool _9936 = _9931 == 3u;
                        bool _9938 = _9931 == 4u;
                        bool _9940 = _9931 == 5u;
                        float _9941 = _9940 ? _9929 : (_9938 ? _9926 : (_9936 ? _9926 : (_9934 ? _9926 : (_9932 ? (-1.0f) : 1.0f))));
                        float _9945 = _9940 ? _9930 : (_9938 ? _9930 : (_9936 ? (-1.0f) : (_9934 ? 1.0f : _9930)));
                        float _9950 = _9940 ? (-1.0f) : (_9938 ? 1.0f : (_9936 ? _9930 : (_9934 ? _9928 : (_9932 ? _9926 : _9929))));
                        float4 _9952 = heap_TextureCube_float4(min(asuint(asfloat(table_lists.Load<uint>((min((((_163 + 3328u) >> 5u) << 2u), 2147483584u) >> 2u) * 4))), 999999u)).SampleLevel(_51, float3(_9941, _9945, _9950), 0.0f);
                        float _9954 = _9952.x;
                        float _9955 = _9952.y;
                        float _9956 = _9952.z;
                        float4 _9969 = heap_TextureCube_float4(min(asuint(asfloat(table_lists.Load<uint>((min((((_163 + 3712u) >> 5u) << 2u), 2147483584u) >> 2u) * 4))), 999999u)).SampleLevel(_51, float3(_9941, _9945, _9950), 0.0f);
                        float _9972 = _9969.y;
                        precise float _9975 = _9827 * _9954;
                        precise float _9979 = _9827 * _9955;
                        precise float _9983 = _9827 * _9956;
                        uint _9988 = asuint(mad(_9969.x, _9867, (_9864 || (_9954 == 0.0f)) ? 0.0f : _9975));
                        uint _9990 = asuint(mad(_9972, _9872, (_9864 || (_9955 == 0.0f)) ? 0.0f : _9979));
                        uint _9992 = asuint(mad(_9969.z, _9877, (_9864 || (_9956 == 0.0f)) ? 0.0f : _9983));
                        _13307 = _9988;
                        _13308 = _9990;
                        _13309 = _9992;
                        _13310 = _9988;
                        _13311 = _9990;
                        _13312 = _9992;
                        _13313 = asuint(_9972);
                    }
                    _9993 = _13307;
                    _9994 = _13308;
                    _9995 = _13309;
                    _9996 = _13310;
                    _9997 = _13311;
                    _9998 = _13312;
                    _9999 = _13313;
                }
                else
                {
                    _9993 = _788;
                    _9994 = _791;
                    _9995 = _1094;
                    _9996 = asuint(_9684);
                    _9997 = asuint(_9593);
                    _9998 = _9683;
                    _9999 = asuint(_9686);
                }
                uint _10630;
                uint _10631;
                uint _10632;
                uint _10633;
                uint _10634;
                if (_9688)
                {
                    _10630 = _9995;
                    _10631 = _9996;
                    _10632 = _9997;
                    _10633 = _7100;
                    _10634 = _9681;
                }
                else
                {
                    uint _10008 = asuint(asfloat(table_lists.Load<uint>((min((((_163 + 800u) >> 5u) << 2u), 2147483584u) >> 2u) * 4)));
                    bool _10010 = (_10008 >> 31u) != 0u;
                    uint _10011 = min((_10010 ? 606783u : _10008), 999999u);
                    uint _10023 = _10010 ? (_10008 << 4u) : asuint(asfloat(view_shifts.Load<uint>((min((min(_10008, 2097151u) << 2u), 2147483584u) >> 2u) * 4)));
                    uint _10024 = 600u + _10023;
                    uint _10032 = 604u + _10023;
                    float _10040 = asfloat(_9998);
                    precise float _10041 = _10040 - asfloat(heap_ByteAddressBuffer(_10011).Load<uint>((min(((_10032 < _10023) ? 604u : _10032), 2147483584u) >> 2u) * 4));
                    precise float _10042 = _9680 - asfloat(heap_ByteAddressBuffer(_10011).Load<uint>((min(((_10024 < _10023) ? 600u : _10024), 2147483584u) >> 2u) * 4));
                    precise float _10047 = sqrt(mad(_10042, _10042, mad(_10041, _10041, asfloat(_9999)))) - _1172;
                    precise float _10048 = _10047 - _1157;
                    precise float _10049 = _10048 * _1159;
                    bool _10057 = _1176 && (_727 ? false : true);
                    uint _10059 = ((0.0f < clamp(((_10048 == 0.0f) || (_1159 == 0.0f)) ? 0.0f : _10049, 0.0f, 1.0f)) && _10057) ? 0u : 1065353216u;
                    float _10060 = asfloat(_10059);
                    uint _10394;
                    uint _10395;
                    uint _10396;
                    uint _10397;
                    if (0.0f >= _10060)
                    {
                        _10394 = 0u;
                        _10395 = 0u;
                        _10396 = 0u;
                        _10397 = _9681;
                    }
                    else
                    {
                        uint _10071 = asuint(asfloat(uint4(_113, _113, _113, heap_ByteAddressBuffer(_1138).Load<uint>(((min((_1140 + 2768u), 2147483584u) >> 2u) + 3u) * 4))).w);
                        float _10077 = asfloat(heap_ByteAddressBuffer(_1138).Load<uint>((min((_1140 + 2784u), 2147483584u) >> 2u) * 4));
                        float _10078 = float(_10071);
                        precise float _10079 = 1.0f / _10078;
                        float _10080 = mad(_10079, 0.5f, 1.0f);
                        precise float _10081 = _10077 * _10080;
                        uint _10371;
                        uint _10372;
                        uint _10373;
                        uint _10374;
                        if (10000.0f > (((_10077 == 0.0f) || (_10080 == 0.0f)) ? 0.0f : _10081))
                        {
                            _10371 = 0u;
                            _10372 = 0u;
                            _10373 = _9681;
                            _10374 = 0u;
                        }
                        else
                        {
                            precise float _10088 = 1.0f / _10077;
                            precise float _10089 = 4294966784.0f * _10079;
                            float _10094 = mad(_10078, mad(_9680, _10088, 1.0f), -0.5f);
                            uint _10095 = WaveReadLaneFirst(uint((_10079 == 0.0f) ? 0.0f : _10089));
                            float _10099 = mad(_10078, mad(_10040, _10088, 1.0f), -0.5f);
                            uint _10105 = WaveReadLaneFirst(uint(int(_10094)));
                            float _10108 = asfloat(_9994);
                            float _10109 = asfloat(_9993);
                            precise float _10110 = _10108 + _10109;
                            precise float _10111 = _10110 * 0.5f;
                            precise float _10112 = _10109 - _10108;
                            precise float _10113 = _10112 * 0.5f;
                            uint64_t _10115 = uint64_t(_10095 + uint((uint64_t(_10095) * uint64_t((-_10071) * _10095)) >> 32ull));
                            float _10119 = frac(_10094);
                            float _10121 = (_10119 >= 1.0f) ? 0.999999940395355224609375f : _10119;
                            uint _10123 = WaveReadLaneFirst(uint(int(_10099)));
                            uint _10124 = _10105 - (uint((uint64_t(_10105) * _10115) >> 32ull) * _10071);
                            precise float _10126 = (-0.0f) - _785;
                            precise float _10127 = abs(_10109) + _10126;
                            uint _10134 = (_10071 <= _10124) ? (_10124 - _10071) : _10124;
                            precise float _10139 = _10127 + abs(_10108);
                            uint _10141 = _10123 - (uint((uint64_t(_10123) * _10115) >> 32ull) * _10071);
                            uint _10148 = asuint(asfloat(heap_ByteAddressBuffer(_1138).Load<uint>((min((_1140 + 2832u), 2147483584u) >> 2u) * 4)));
                            precise float _10151 = 1.0f / _10139;
                            uint _10152 = (_10071 <= _10141) ? (_10141 - _10071) : _10141;
                            float _10156 = frac(_10099);
                            float _10158 = (_10156 >= 1.0f) ? 0.999999940395355224609375f : _10156;
                            uint _10160 = _10105 + 1u;
                            precise float _10161 = 1.0f - _10121;
                            float _10166 = mad(_10113, _10151, 0.5f);
                            float _10168 = mad(_10111, _10151, 0.5f);
                            uint _10169 = _10160 - (uint((uint64_t(_10160) * _10115) >> 32ull) * _10071);
                            precise float _10170 = 1.0f - _10158;
                            float _10173 = float(_10148);
                            uint _10174 = (_10071 <= _10169) ? (_10169 - _10071) : _10169;
                            precise float _10178 = _10168 * _10173;
                            bool _10180 = _10173 == 0.0f;
                            float _10182 = ((_10168 == 0.0f) || _10180) ? 0.0f : _10178;
                            uint _10185 = _10123 + 1u;
                            precise float _10190 = _10166 * _10173;
                            float _10193 = ((_10166 == 0.0f) || _10180) ? 0.0f : _10190;
                            precise float _10196 = (-0.5f) + _10173;
                            uint _10200 = _10185 - (uint((uint64_t(_10185) * _10115) >> 32ull) * _10071);
                            precise float _10201 = 1.0f / float(_10148 * _10071);
                            float _10202 = min(_10193, 0.5f);
                            bool _10210 = (asuint(_10196) & 2147483647u) > 2139095040u;
                            float _10212 = (((asuint(_10193) & 2147483647u) > 2139095040u) || _10210) ? min(_10202, _10196) : max(_10202, min(max(_10193, 0.5f), _10196));
                            float _10213 = min(_10182, 0.5f);
                            float _10221 = (((asuint(_10182) & 2147483647u) > 2139095040u) || _10210) ? min(_10213, _10196) : max(_10213, min(max(_10182, 0.5f), _10196));
                            uint _10225 = (_10071 <= _10200) ? (_10200 - _10071) : _10200;
                            float _10226 = mad(_10173, float(int((_10071 <= _10134) ? (_10134 - _10071) : _10134)), _10221);
                            float _10227 = mad(_10173, float(int((_10071 <= _10152) ? (_10152 - _10071) : _10152)), _10212);
                            float _10230 = mad(_10173, float(int((_10071 <= _10174) ? (_10174 - _10071) : _10174)), _10221);
                            precise float _10232 = _10226 * _10201;
                            bool _10234 = _10201 == 0.0f;
                            float _10236 = ((_10226 == 0.0f) || _10234) ? 0.0f : _10232;
                            precise float _10238 = _10227 * _10201;
                            float _10241 = ((_10227 == 0.0f) || _10234) ? 0.0f : _10238;
                            float _10242 = mad(_10173, float(int((_10071 <= _10225) ? (_10225 - _10071) : _10225)), _10212);
                            precise float _10243 = _10230 * _10201;
                            float _10246 = ((_10230 == 0.0f) || _10234) ? 0.0f : _10243;
                            uint _10255 = asuint(asfloat(table_lists.Load<uint>((min((((_163 + 3136u) >> 5u) << 2u), 2147483584u) >> 2u) * 4)));
                            float4 _10260 = heap_Texture2D_float4(_10255).SampleLevel(_51, float2(_10236, _10241), 0.0f);
                            float _10262 = _10260.x;
                            float _10263 = _10260.y;
                            float _10264 = _10260.z;
                            precise float _10265 = _10170 * _10161;
                            bool _10266 = _10170 == 0.0f;
                            bool _10267 = _10161 == 0.0f;
                            float _10269 = (_10266 || _10267) ? 0.0f : _10265;
                            uint _10278 = asuint(asfloat(table_lists.Load<uint>((min((((_163 + 704u) >> 5u) << 2u), 2147483584u) >> 2u) * 4)));
                            bool _10280 = (_10278 >> 31u) != 0u;
                            uint _10293 = _10280 ? (_10278 << 4u) : asuint(asfloat(view_shifts.Load<uint>((min((min(_10278, 2097151u) << 2u), 2147483584u) >> 2u) * 4)));
                            uint _10294 = 8u + _10293;
                            float _10301 = asfloat(heap_ByteAddressBuffer(min(_10280 ? 606783u : _10278, 999999u)).Load<uint>((min(((_10294 < _10293) ? 8u : _10294), 2147483584u) >> 2u) * 4));
                            precise float _10302 = _10242 * _10201;
                            float _10305 = ((_10242 == 0.0f) || _10234) ? 0.0f : _10302;
                            float4 _10306 = heap_Texture2D_float4(_10255).SampleLevel(_51, float2(_10246, _10241), 0.0f);
                            precise float _10311 = _10170 * _10121;
                            bool _10312 = _10121 == 0.0f;
                            float _10314 = (_10266 || _10312) ? 0.0f : _10311;
                            precise float _10315 = _10161 * _10158;
                            bool _10316 = _10158 == 0.0f;
                            float _10318 = (_10267 || _10316) ? 0.0f : _10315;
                            float4 _10319 = heap_Texture2D_float4(_10255).SampleLevel(_51, float2(_10236, _10305), 0.0f);
                            float4 _10324 = heap_Texture2D_float4(_10255).SampleLevel(_51, float2(_10246, _10305), 0.0f);
                            float _10327 = _10324.y;
                            precise float _10330 = _10264 * _10269;
                            bool _10332 = _10269 == 0.0f;
                            precise float _10335 = _10263 * _10269;
                            precise float _10339 = _10262 * _10269;
                            precise float _10346 = _10158 * _10121;
                            float _10348 = (_10316 || _10312) ? 0.0f : _10346;
                            float _10352 = mad(_10324.z, _10348, mad(_10319.z, _10318, mad(_10306.z, _10314, ((_10264 == 0.0f) || _10332) ? 0.0f : _10330)));
                            float _10353 = mad(_10327, _10348, mad(_10319.y, _10318, mad(_10306.y, _10314, ((_10263 == 0.0f) || _10332) ? 0.0f : _10335)));
                            float _10354 = mad(_10324.x, _10348, mad(_10319.x, _10318, mad(_10306.x, _10314, ((_10262 == 0.0f) || _10332) ? 0.0f : _10339)));
                            precise float _10355 = _10301 * _10352;
                            bool _10356 = _10301 == 0.0f;
                            precise float _10361 = _10301 * _10353;
                            precise float _10366 = _10301 * _10354;
                            _10371 = asuint((_10356 || (_10354 == 0.0f)) ? 0.0f : _10366);
                            _10372 = asuint((_10356 || (_10352 == 0.0f)) ? 0.0f : _10355);
                            _10373 = asuint(_10327);
                            _10374 = asuint((_10356 || (_10353 == 0.0f)) ? 0.0f : _10361);
                        }
                        float _10375 = asfloat(_10371);
                        precise float _10376 = _10375 * _10060;
                        bool _10378 = _10060 == 0.0f;
                        float _10382 = asfloat(_10374);
                        precise float _10383 = _10382 * _10060;
                        float _10388 = asfloat(_10372);
                        precise float _10389 = _10388 * _10060;
                        _10394 = asuint(((_10388 == 0.0f) || _10378) ? 0.0f : _10389);
                        _10395 = asuint(((_10375 == 0.0f) || _10378) ? 0.0f : _10376);
                        _10396 = asuint(((_10382 == 0.0f) || _10378) ? 0.0f : _10383);
                        _10397 = _10373;
                    }
                    float _10398 = asfloat(_10395);
                    float _10400 = asfloat(_10396);
                    float _10402 = asfloat(_10394);
                    float _10408 = asfloat(((0.0f == _10402) && ((0.0f == _10400) && ((0.0f == _10398) && _10057))) ? 0u : _10059);
                    uint _10543;
                    uint _10544;
                    uint _10545;
                    if (1.0f > _10408)
                    {
                        float _10410 = asfloat(_9993);
                        float _10411 = asfloat(_9994);
                        precise float _10412 = (-0.0f) - _785;
                        float _10413 = abs(_10410);
                        float _10414 = abs(_10411);
                        float _10415 = abs(_10412);
                        bool _10418 = (_10415 >= _10413) && (_10415 >= _10414);
                        bool _10419 = _10414 >= _10413;
                        precise float _10422 = (_10418 ? _10412 : (_10419 ? _10411 : _10410)) * 2.0f;
                        bool _10423 = _10411 < 0.0f;
                        precise float _10424 = (-0.0f) - _10411;
                        precise float _10425 = (-0.0f) - _10412;
                        precise float _10430 = 1.0f / abs(_10422);
                        bool _10431 = _10412 < 0.0f;
                        bool _10432 = _10410 < 0.0f;
                        precise float _10433 = (-0.0f) - _10410;
                        precise float _10443 = (_10418 ? (_10431 ? _10433 : _10410) : (_10419 ? _10410 : (_10432 ? _10412 : _10425))) * _10430;
                        precise float _10444 = _10443 + 1.5f;
                        precise float _10445 = (_10418 ? _10424 : (_10419 ? (_10423 ? _10425 : _10412) : _10424)) * _10430;
                        precise float _10446 = _10445 + 1.5f;
                        precise float _10447 = 1.0f - _10408;
                        uint _10456 = asuint(asfloat(table_lists.Load<uint>((min((((_163 + 704u) >> 5u) << 2u), 2147483584u) >> 2u) * 4)));
                        bool _10458 = (_10456 >> 31u) != 0u;
                        uint _10471 = _10458 ? (_10456 << 4u) : asuint(asfloat(view_shifts.Load<uint>((min((min(_10456, 2097151u) << 2u), 2147483584u) >> 2u) * 4)));
                        uint _10472 = 8u + _10471;
                        float _10479 = asfloat(heap_ByteAddressBuffer(min(_10458 ? 606783u : _10456, 999999u)).Load<uint>((min(((_10472 < _10471) ? 8u : _10472), 2147483584u) >> 2u) * 4));
                        precise float _10492 = _10444 * 2.0f;
                        precise float _10493 = _10492 - 3.0f;
                        precise float _10494 = _10446 * 2.0f;
                        precise float _10495 = _10494 - 3.0f;
                        precise float _10496 = (-0.0f) - _10493;
                        precise float _10497 = (-0.0f) - _10495;
                        uint _10498 = uint(_10418 ? (_10431 ? 5.0f : 4.0f) : (_10419 ? (_10423 ? 3.0f : 2.0f) : float(_10432)));
                        bool _10499 = _10498 == 1u;
                        bool _10501 = _10498 == 2u;
                        bool _10503 = _10498 == 3u;
                        bool _10505 = _10498 == 4u;
                        bool _10507 = _10498 == 5u;
                        float4 _10519 = heap_TextureCube_float4(min(asuint(asfloat(table_lists.Load<uint>((min((((_163 + 4032u) >> 5u) << 2u), 2147483584u) >> 2u) * 4))), 999999u)).SampleLevel(_51, float3(_10507 ? _10496 : (_10505 ? _10493 : (_10503 ? _10493 : (_10501 ? _10493 : (_10499 ? (-1.0f) : 1.0f)))), _10507 ? _10497 : (_10505 ? _10497 : (_10503 ? (-1.0f) : (_10501 ? 1.0f : _10497))), _10507 ? (-1.0f) : (_10505 ? 1.0f : (_10503 ? _10497 : (_10501 ? _10495 : (_10499 ? _10493 : _10496))))), 0.0f);
                        float _10521 = _10519.x;
                        float _10522 = _10519.y;
                        float _10523 = _10519.z;
                        precise float _10524 = _10521 * _10447;
                        bool _10526 = _10447 == 0.0f;
                        precise float _10529 = _10522 * _10447;
                        precise float _10533 = _10523 * _10447;
                        _10543 = asuint(mad(_10479, ((_10523 == 0.0f) || _10526) ? 0.0f : _10533, _10402));
                        _10544 = asuint(mad(_10479, ((_10521 == 0.0f) || _10526) ? 0.0f : _10524, _10398));
                        _10545 = asuint(mad(_10479, ((_10522 == 0.0f) || _10526) ? 0.0f : _10529, _10400));
                    }
                    else
                    {
                        _10543 = _10394;
                        _10544 = _10395;
                        _10545 = _10396;
                    }
                    float _10546 = asfloat(_9995);
                    precise float _10547 = 1.0f - _10546;
                    uint _10548 = 1824u + _10023;
                    uint _10556 = 1832u + _10023;
                    float _10563 = asfloat(heap_ByteAddressBuffer(_10011).Load<uint>((min(((_10556 < _10023) ? 1832u : _10556), 2147483584u) >> 2u) * 4));
                    precise float _10564 = 1.0f / asfloat(heap_ByteAddressBuffer(_10011).Load<uint>((min(((_10548 < _10023) ? 1824u : _10548), 2147483584u) >> 2u) * 4));
                    uint _10565 = asuint(_10564);
                    uint _10568 = (_10565 >> 23u) & 255u;
                    bool _10572 = _10568 == 255u;
                    bool _10573 = (_10565 & 8388607u) == 0u;
                    uint _10578 = _10572 ? 9u : ((_10568 == 0u) ? (_10573 ? 6u : 7u) : 8u);
                    float _10591 = asfloat(((((516u >> (((!_10573) && _10572) ? uint((_10565 & 4194304u) != 0u) : (((_10565 >> 31u) != 0u) ? (11u - _10578) : _10578))) & 1u) != 0u) && _10057) ? (2147483647u & _10565) : _10565);
                    precise float _10592 = 17320.5078125f * _10591;
                    float _10597 = mad(clamp((_10591 == 0.0f) ? 0.0f : _10592, 0.0f, 1.0f), _10547, _10546);
                    float _10598 = asfloat(_10544);
                    precise float _10599 = _10597 * _10598;
                    bool _10600 = _10597 == 0.0f;
                    float _10603 = (_10600 || (_10598 == 0.0f)) ? 0.0f : _10599;
                    precise float _10604 = _10563 * _10603;
                    bool _10605 = _10563 == 0.0f;
                    float _10610 = asfloat(_10545);
                    precise float _10611 = _10597 * _10610;
                    float _10614 = (_10600 || (_10610 == 0.0f)) ? 0.0f : _10611;
                    precise float _10615 = _10563 * _10614;
                    float _10620 = asfloat(_10543);
                    precise float _10621 = _10597 * _10620;
                    float _10624 = (_10600 || (_10620 == 0.0f)) ? 0.0f : _10621;
                    precise float _10625 = _10563 * _10624;
                    _10630 = asuint((_10605 || (_10624 == 0.0f)) ? 0.0f : _10625);
                    _10631 = asuint((_10605 || (_10603 == 0.0f)) ? 0.0f : _10604);
                    _10632 = asuint((_10605 || (_10614 == 0.0f)) ? 0.0f : _10615);
                    _10633 = _10545;
                    _10634 = _10397;
                }
                precise float _10635 = (-0.0f) - _785;
                float _10636 = min(_10635, 9.9999997473787516355514526367188e-05f);
                precise float _10646 = asfloat(_10632) - _9669;
                precise float _10648 = asfloat(_10630) - _9675;
                precise float _10649 = 1.0f - (((asuint(_10635) & 2147483647u) > 2139095040u) ? min(_10636, 1.0f) : max(_10636, min(max(_10635, 9.9999997473787516355514526367188e-05f), 1.0f)));
                precise float _10650 = _10649 * _10649;
                precise float _10651 = _10650 * _10650;
                precise float _10652 = _10651 * _10649;
                precise float _10658 = asfloat(_10631) - _9663;
                float _10659 = mad(((_10651 == 0.0f) || (_10649 == 0.0f)) ? 0.0f : _10652, 0.980000019073486328125f, 0.0199999995529651641845703125f);
                _10666 = asuint(mad(_10659, _10646, _9669));
                _10667 = asuint(mad(_10659, _10648, _9675));
                _10668 = _10633;
                _10669 = _10634;
                _10670 = asuint(mad(_10659, _10658, _9663));
            }
            uint _12772;
            uint _12773;
            uint _12774;
            if (int(asuint(asfloat(uint3(_113, _113, heap_ByteAddressBuffer(_496).Load<uint>(((min((_498 + 608u), 2147483584u) >> 2u) + 2u) * 4))).z)) > int(4294967295u))
            {
                _12772 = _10666;
                _12773 = _10667;
                _12774 = _10670;
            }
            else
            {
                uint _10698 = asuint(heap_Buffer_float4(min(asuint(asfloat(table_lists.Load<uint>((min((((_81 + 32u) >> 5u) << 2u), 2147483584u) >> 2u) * 4))), 999999u)).Load(min(uint(_549), 134217727u)).x);
                uint _13292;
                uint _13294;
                uint _13296;
                if (1u == (1u & (_10698 >> 14u)))
                {
                    uint _10703 = 16383u & _10698;
                    uint _10705 = _10703 * 116u;
                    uint _10707 = _10705 + 12u;
                    uint _10717 = asuint(asfloat(table_lists.Load<uint>((min((((_163 + 576u) >> 5u) << 2u), 2147483584u) >> 2u) * 4)));
                    bool _10719 = (_10717 >> 31u) != 0u;
                    uint _10720 = min((_10719 ? 606783u : _10717), 999999u);
                    uint _10730 = _10719 ? (_10717 << 4u) : asuint(asfloat(view_shifts.Load<uint>((min((min(_10717, 2097151u) << 2u), 2147483584u) >> 2u) * 4)));
                    uint _10731 = _10707 + _10730;
                    uint _10742 = _10705 + _10730;
                    uint _10750 = asuint(asfloat(heap_ByteAddressBuffer(_10720).Load<uint>((min(((_10742 < _10730) ? _10705 : _10742), 2147483584u) >> 2u) * 4)));
                    uint _10751 = _10705 + 16u;
                    uint _10752 = _10751 + _10730;
                    uint _10762 = min((asuint(asfloat(heap_ByteAddressBuffer(_10720).Load<uint>((min(((_10731 < _10730) ? _10707 : _10731), 2147483584u) >> 2u) * 4))) << 5u) >> 5u, 606782u);
                    uint _10770 = asuint(asfloat(view_shifts.Load<uint>((min((min(_10762, 2097151u) << 2u), 2147483584u) >> 2u) * 4)));
                    uint _10774 = min(_10770, 2147483584u) >> 2u;
                    float2 _10781 = asfloat(uint2(heap_ByteAddressBuffer(NonUniformResourceIndex(min(_10762, 999999u))).Load<uint>((_10774) * 4), heap_ByteAddressBuffer(NonUniformResourceIndex(min(_10762, 999999u))).Load<uint>((_10774 + 1u) * 4)));
                    uint _10791 = ((asuint(_10781.x) << 4u) & 2097136u) | 12u;
                    uint _10794 = _10791 + (262140u & (_10698 >> 13u));
                    uint _10795 = _10794 + _10770;
                    uint _10803 = asuint(asfloat(heap_ByteAddressBuffer(NonUniformResourceIndex(min(_10762, 999999u))).Load<uint>((min(((_10795 < _10770) ? _10794 : _10795), 2147483584u) >> 2u) * 4)));
                    uint _10808 = 12u + (32752u & (_10803 >> 17u));
                    uint _10809 = _10808 + _10770;
                    uint _10813 = min(((_10809 < _10770) ? _10808 : _10809), 2147483584u) >> 2u;
                    float2 _10820 = asfloat(uint2(heap_ByteAddressBuffer(NonUniformResourceIndex(min(_10762, 999999u))).Load<uint>((_10813) * 4), heap_ByteAddressBuffer(NonUniformResourceIndex(min(_10762, 999999u))).Load<uint>((_10813 + 1u) * 4)));
                    uint _10836 = (_10791 + (asuint(_10781.y) << 2u)) + ((((asuint(_10820.x) << 2u) & 65536u) | (65535u & asuint(_10820.y))) << 1u);
                    uint _10837 = _10836 + (254u & (_10803 << 1u));
                    uint _10838 = 2147483644u & _10837;
                    uint _10840 = _10838 + _10770;
                    uint _10848 = asuint(asfloat(heap_ByteAddressBuffer(NonUniformResourceIndex(min(_10762, 999999u))).Load<uint>((min(((_10840 < _10770) ? _10838 : _10840), 2147483584u) >> 2u) * 4)));
                    uint _10855 = _10836 + (254u & (_10803 >> 6u));
                    uint _10857 = (1u == (1u & (_10837 >> 1u))) ? (_10848 >> 16u) : (65535u & _10848);
                    uint _10858 = 2147483644u & _10855;
                    uint _10859 = _10858 + _10770;
                    uint _10867 = asuint(asfloat(heap_ByteAddressBuffer(NonUniformResourceIndex(min(_10762, 999999u))).Load<uint>((min(((_10859 < _10770) ? _10858 : _10859), 2147483584u) >> 2u) * 4)));
                    uint _10874 = _10836 + (254u & (_10803 >> 13u));
                    uint _10876 = 2147483644u & _10874;
                    uint _10877 = (1u == (1u & (_10855 >> 1u))) ? (_10867 >> 16u) : (65535u & _10867);
                    uint _10878 = _10876 + _10770;
                    uint _10886 = asuint(asfloat(heap_ByteAddressBuffer(NonUniformResourceIndex(min(_10762, 999999u))).Load<uint>((min(((_10878 < _10770) ? _10876 : _10878), 2147483584u) >> 2u) * 4)));
                    uint _10891 = asuint(asfloat(heap_ByteAddressBuffer(_10720).Load<uint>((min(((_10752 < _10730) ? _10751 : _10752), 2147483584u) >> 2u) * 4))) << 5u;
                    uint _10894 = (1u == (1u & (_10874 >> 1u))) ? (_10886 >> 16u) : (65535u & _10886);
                    bool _10895 = 0u == (65536u & _10750);
                    uint _12202;
                    uint _12203;
                    uint _12204;
                    uint _12205;
                    uint _12206;
                    uint _12207;
                    uint _12208;
                    uint _12209;
                    uint _12210;
                    uint _12211;
                    if (_10895)
                    {
                        uint _10896 = _10705 + 68u;
                        uint _10897 = _10896 + _10730;
                        uint _10901 = min(((_10897 < _10730) ? _10896 : _10897), 2147483584u) >> 2u;
                        float3 _10911 = asfloat(uint3(heap_ByteAddressBuffer(_10720).Load<uint>((_10901) * 4), heap_ByteAddressBuffer(_10720).Load<uint>((_10901 + 1u) * 4), heap_ByteAddressBuffer(_10720).Load<uint>((_10901 + 2u) * 4)));
                        float _10912 = _10911.x;
                        uint _10917 = min(_10891 >> 5u, 606782u);
                        uint _10925 = asuint(asfloat(view_shifts.Load<uint>((min((min(_10917, 2097151u) << 2u), 2147483584u) >> 2u) * 4)));
                        uint _10926 = 48u + _10925;
                        uint _10936 = asuint(asfloat(heap_ByteAddressBuffer(NonUniformResourceIndex(min(_10917, 999999u))).Load<uint>((min(((_10926 < _10925) ? 48u : _10926), 2147483584u) >> 2u) * 4)));
                        uint _10940 = 33554428u & (_10936 >> 7u);
                        uint _10943 = ((60u & (_10936 >> 3u)) << 8u) >> 8u;
                        uint _10945 = (_10857 << 8u) >> 8u;
                        uint _10947 = (_10943 * _10945) + _10940;
                        uint _10948 = _10947 + _10925;
                        uint _10956 = asuint(asfloat(heap_ByteAddressBuffer(NonUniformResourceIndex(min(_10917, 999999u))).Load<uint>((min(((_10948 < _10925) ? _10947 : _10948), 2147483584u) >> 2u) * 4)));
                        uint _10960 = (_10877 << 8u) >> 8u;
                        uint _10962 = (_10943 * _10960) + _10940;
                        uint _10963 = _10962 + _10925;
                        uint _10971 = asuint(asfloat(heap_ByteAddressBuffer(NonUniformResourceIndex(min(_10917, 999999u))).Load<uint>((min(((_10963 < _10925) ? _10962 : _10963), 2147483584u) >> 2u) * 4)));
                        float _10973 = float(_10971 & 255u);
                        uint _10976 = (_10894 << 8u) >> 8u;
                        uint _10978 = (_10943 * _10976) + _10940;
                        precise float _10979 = _10973 + float(_10956 & 255u);
                        uint _10981 = _10978 + _10925;
                        uint _10989 = asuint(asfloat(heap_ByteAddressBuffer(NonUniformResourceIndex(min(_10917, 999999u))).Load<uint>((min(((_10981 < _10925) ? _10978 : _10981), 2147483584u) >> 2u) * 4)));
                        float _10991 = float(_10989 & 255u);
                        uint _10993 = 16384u & _10750;
                        precise float _10995 = _10979 + _10991;
                        uint _10996 = asuint(_10995);
                        bool _10997 = 0u == _10993;
                        uint _11689;
                        uint _11690;
                        uint _11691;
                        uint _11692;
                        uint _11693;
                        uint _11694;
                        uint _11695;
                        uint _11696;
                        uint _11697;
                        uint _11698;
                        if (_10997)
                        {
                            uint _13297;
                            uint _13298;
                            uint _13299;
                            uint _13300;
                            uint _13301;
                            uint _13302;
                            uint _13303;
                            uint _13304;
                            uint _13305;
                            uint _13306;
                            if (1u == (1u & (_10750 >> 15u)))
                            {
                                uint _11002 = 4u + _10925;
                                uint _11010 = asuint(asfloat(heap_ByteAddressBuffer(NonUniformResourceIndex(min(_10917, 999999u))).Load<uint>((min(((_11002 < _10925) ? 4u : _11002), 2147483584u) >> 2u) * 4)));
                                uint _11011 = 12u + _10925;
                                uint _11019 = asuint(asfloat(heap_ByteAddressBuffer(NonUniformResourceIndex(min(_10917, 999999u))).Load<uint>((min(((_11011 < _10925) ? 12u : _11011), 2147483584u) >> 2u) * 4)));
                                uint _11023 = 33554428u & (_11010 >> 7u);
                                uint _11025 = ((60u & (_11010 >> 3u)) << 8u) >> 8u;
                                uint _11027 = (_11025 * _10945) + _11023;
                                uint _11028 = _11027 + _10925;
                                uint _11041 = (_11025 * _10960) + _11023;
                                uint _11042 = _11041 + _10925;
                                uint _11055 = (_11025 * _10976) + _11023;
                                precise float _11056 = float((asuint(asfloat(heap_ByteAddressBuffer(NonUniformResourceIndex(min(_10917, 999999u))).Load<uint>((min(((_11042 < _10925) ? _11041 : _11042), 2147483584u) >> 2u) * 4))) >> 8u) & 255u) + float((asuint(asfloat(heap_ByteAddressBuffer(NonUniformResourceIndex(min(_10917, 999999u))).Load<uint>((min(((_11028 < _10925) ? _11027 : _11028), 2147483584u) >> 2u) * 4))) >> 8u) & 255u);
                                uint _11057 = _11055 + _10925;
                                uint _11066 = _10705 + 56u;
                                uint _11067 = _11066 + _10730;
                                float _11079 = mad(0.0052287583239376544952392578125f, _10995, -0.5f);
                                precise float _11083 = _11056 + float((asuint(asfloat(heap_ByteAddressBuffer(NonUniformResourceIndex(min(_10917, 999999u))).Load<uint>((min(((_11057 < _10925) ? _11055 : _11057), 2147483584u) >> 2u) * 4))) >> 8u) & 255u);
                                precise float _11088 = 0.082352943718433380126953125f * _11083;
                                uint _11092 = uint(((asuint(_11079) & 2147483647u) == 0u) ? 0.0f : max(0.0f, _11079));
                                uint _11096 = 1u + _11092;
                                bool _11098 = 2u == (15u & _11019);
                                uint _11103 = (3u < _11096) ? 3u : _11096;
                                uint _11104 = 33554428u & (_11019 >> 7u);
                                precise float _11105 = _11079 - float(_11092);
                                bool _11106 = 1u == _11103;
                                uint _11108 = 1936u + (asuint(asfloat(heap_ByteAddressBuffer(_10720).Load<uint>((min(((_11067 < _10730) ? _11066 : _11067), 2147483584u) >> 2u) * 4))) + ((uint((_11083 == 0.0f) ? 0.0f : _11088) << 4u) | 12u));
                                uint _11119 = asuint(asfloat(table_lists.Load<uint>((min((((_163 + 416u) >> 5u) << 2u), 2147483584u) >> 2u) * 4)));
                                bool _11121 = (_11119 >> 31u) != 0u;
                                uint _11132 = _11121 ? (_11119 << 4u) : asuint(asfloat(view_shifts.Load<uint>((min((min(_11119, 2097151u) << 2u), 2147483584u) >> 2u) * 4)));
                                uint _11133 = _11108 + _11132;
                                uint _11143 = asuint(asfloat(heap_ByteAddressBuffer(min(_11121 ? 606783u : _11119, 999999u)).Load<uint>((min(((_11133 < _11132) ? _11108 : _11133), 2147483584u) >> 2u) * 4)));
                                uint _11152 = asuint(asfloat(table_lists.Load<uint>((min((((_163 + 224u) >> 5u) << 2u), 2147483584u) >> 2u) * 4)));
                                bool _11154 = (_11152 >> 31u) != 0u;
                                uint _11155 = min((_11154 ? 606783u : _11152), 999999u);
                                uint _11165 = _11154 ? (_11152 << 4u) : asuint(asfloat(view_shifts.Load<uint>((min((min(_11152, 2097151u) << 2u), 2147483584u) >> 2u) * 4)));
                                uint _11166 = _11143 + _11165;
                                uint _11172 = min(((_11166 < _11165) ? _11143 : _11166), 2147483584u) >> 2u;
                                float4 _11185 = asfloat(uint4(heap_ByteAddressBuffer(_11155).Load<uint>((_11172) * 4), heap_ByteAddressBuffer(_11155).Load<uint>((_11172 + 1u) * 4), heap_ByteAddressBuffer(_11155).Load<uint>((_11172 + 2u) * 4), heap_ByteAddressBuffer(_11155).Load<uint>((_11172 + 3u) * 4)));
                                uint _11187 = asuint(_11185.x);
                                uint _11189 = asuint(_11185.y);
                                uint _11191 = asuint(_11185.z);
                                uint _11193 = asuint(_11185.w);
                                uint _11194 = 16u + _11143;
                                uint _11195 = _11194 + _11165;
                                uint _11199 = min(((_11195 < _11165) ? _11194 : _11195), 2147483584u) >> 2u;
                                float4 _11212 = asfloat(uint4(heap_ByteAddressBuffer(_11155).Load<uint>((_11199) * 4), heap_ByteAddressBuffer(_11155).Load<uint>((_11199 + 1u) * 4), heap_ByteAddressBuffer(_11155).Load<uint>((_11199 + 2u) * 4), heap_ByteAddressBuffer(_11155).Load<uint>((_11199 + 3u) * 4)));
                                uint _11214 = asuint(_11212.x);
                                uint _11216 = asuint(_11212.y);
                                uint _11218 = asuint(_11212.z);
                                uint _11220 = asuint(_11212.w);
                                uint _11221 = 32u + _11143;
                                uint _11222 = _11221 + _11165;
                                uint _11226 = min(((_11222 < _11165) ? _11221 : _11222), 2147483584u) >> 2u;
                                float4 _11239 = asfloat(uint4(heap_ByteAddressBuffer(_11155).Load<uint>((_11226) * 4), heap_ByteAddressBuffer(_11155).Load<uint>((_11226 + 1u) * 4), heap_ByteAddressBuffer(_11155).Load<uint>((_11226 + 2u) * 4), heap_ByteAddressBuffer(_11155).Load<uint>((_11226 + 3u) * 4)));
                                float _11240 = _11239.x;
                                float _11241 = _11239.y;
                                float _11242 = _11239.z;
                                float _11243 = _11239.w;
                                uint _11244 = 48u + _11143;
                                uint _11245 = _11244 + _11165;
                                float _11252 = asfloat(heap_ByteAddressBuffer(_11155).Load<uint>((min(((_11245 < _11165) ? _11244 : _11245), 2147483584u) >> 2u) * 4));
                                uint _11253 = 80u + _11143;
                                uint _11254 = _11253 + _11165;
                                uint _11258 = min(((_11254 < _11165) ? _11253 : _11254), 2147483584u) >> 2u;
                                float4 _11271 = asfloat(uint4(heap_ByteAddressBuffer(_11155).Load<uint>((_11258) * 4), heap_ByteAddressBuffer(_11155).Load<uint>((_11258 + 1u) * 4), heap_ByteAddressBuffer(_11155).Load<uint>((_11258 + 2u) * 4), heap_ByteAddressBuffer(_11155).Load<uint>((_11258 + 3u) * 4)));
                                float _11272 = _11271.x;
                                float _11273 = _11271.y;
                                float _11274 = _11271.z;
                                float _11275 = _11271.w;
                                bool _11276 = 1u == _11092;
                                bool _11277 = 2u == _11092;
                                bool _11278 = 2u == _11103;
                                bool _11279 = 3u == _11092;
                                bool _11284 = 3u == _11103;
                                uint _11289 = _11279 ? _11193 : (_11277 ? _11191 : (_11276 ? _11189 : _11187));
                                uint _11290 = _11284 ? _11193 : (_11278 ? _11191 : (_11106 ? _11189 : _11187));
                                uint _11291 = _11279 ? _11220 : (_11277 ? _11218 : (_11276 ? _11216 : _11214));
                                uint _11292 = _11284 ? _11220 : (_11278 ? _11218 : (_11106 ? _11216 : _11214));
                                float _11294 = float(_11289 & 255u);
                                float _11297 = float((_11289 >> 8u) & 255u);
                                float _11300 = float((_11289 >> 16u) & 255u);
                                float _11310 = float(_11291 & 255u);
                                float _11315 = float((_11291 >> 8u) & 255u);
                                float _11324 = float((_11291 >> 16u) & 255u);
                                precise float _11325 = float((_11290 >> 8u) & 255u) - _11297;
                                precise float _11327 = float(_11290 & 255u) - _11294;
                                precise float _11329 = float((_11290 >> 16u) & 255u) - _11300;
                                precise float _11330 = float(_11292 & 255u) - _11310;
                                precise float _11331 = float((_11292 >> 8u) & 255u) - _11315;
                                precise float _11332 = float((_11292 >> 16u) & 255u) - _11324;
                                float _11333 = mad(_11327, _11105, _11294);
                                float _11334 = mad(_11325, _11105, _11297);
                                float _11335 = mad(_11329, _11105, _11300);
                                float _11336 = mad(_11330, _11105, _11310);
                                float _11337 = mad(_11331, _11105, _11315);
                                float _11339 = mad(_11332, _11105, _11324);
                                uint _11341 = ((60u & (_11019 >> 3u)) << 8u) >> 8u;
                                uint _11343 = (_11341 * _10945) + _11104;
                                uint _11360;
                                uint _11361;
                                if (_11098)
                                {
                                    uint _11344 = _11343 + _10925;
                                    uint _11348 = min(((_11344 < _10925) ? _11343 : _11344), 2147483584u) >> 2u;
                                    float2 _11355 = asfloat(uint2(heap_ByteAddressBuffer(NonUniformResourceIndex(min(_10917, 999999u))).Load<uint>((_11348) * 4), heap_ByteAddressBuffer(NonUniformResourceIndex(min(_10917, 999999u))).Load<uint>((_11348 + 1u) * 4)));
                                    _11360 = asuint(_11355.x);
                                    _11361 = asuint(_11355.y);
                                }
                                else
                                {
                                    _11360 = asuint(_11327);
                                    _11361 = asuint(_11325);
                                }
                                uint _11406;
                                uint _11407;
                                uint _11408;
                                if (_11098)
                                {
                                    _11406 = _11360;
                                    _11407 = _11361;
                                    _11408 = _11220;
                                }
                                else
                                {
                                    uint _11362 = 124u + _10925;
                                    float _11370 = asfloat(heap_ByteAddressBuffer(NonUniformResourceIndex(min(_10917, 999999u))).Load<uint>((min(((_11362 < _10925) ? 124u : _11362), 2147483584u) >> 2u) * 4));
                                    uint _11371 = _11343 + _10925;
                                    uint _11379 = asuint(asfloat(heap_ByteAddressBuffer(NonUniformResourceIndex(min(_10917, 999999u))).Load<uint>((min(((_11371 < _10925) ? _11343 : _11371), 2147483584u) >> 2u) * 4)));
                                    precise float _11384 = float(int(uint(int((_11379 & 65535u) << 16u) >> int(16u)))) / 32767.0f;
                                    float _11386 = max(_11384, -1.0f);
                                    precise float _11393 = float(int(uint(int(((_11379 >> 16u) & 65535u) << 16u) >> int(16u)))) / 32767.0f;
                                    float _11394 = max(_11393, -1.0f);
                                    precise float _11395 = _11386 * _11370;
                                    bool _11397 = _11370 == 0.0f;
                                    precise float _11401 = _11394 * _11370;
                                    _11406 = asuint(((_11386 == 0.0f) || _11397) ? 0.0f : _11395);
                                    _11407 = asuint(((_11394 == 0.0f) || _11397) ? 0.0f : _11401);
                                    _11408 = asuint(_11386);
                                }
                                uint _11410 = (_11341 * _10960) + _11104;
                                uint _11427;
                                uint _11428;
                                if (_11098)
                                {
                                    uint _11411 = _11410 + _10925;
                                    uint _11415 = min(((_11411 < _10925) ? _11410 : _11411), 2147483584u) >> 2u;
                                    float2 _11422 = asfloat(uint2(heap_ByteAddressBuffer(NonUniformResourceIndex(min(_10917, 999999u))).Load<uint>((_11415) * 4), heap_ByteAddressBuffer(NonUniformResourceIndex(min(_10917, 999999u))).Load<uint>((_11415 + 1u) * 4)));
                                    _11427 = asuint(_11422.x);
                                    _11428 = asuint(_11422.y);
                                }
                                else
                                {
                                    _11427 = _9316;
                                    _11428 = _9317;
                                }
                                uint _11471;
                                uint _11472;
                                uint _11473;
                                if (_11098)
                                {
                                    _11471 = _11408;
                                    _11472 = _11427;
                                    _11473 = _11428;
                                }
                                else
                                {
                                    uint _11429 = 124u + _10925;
                                    float _11436 = asfloat(heap_ByteAddressBuffer(NonUniformResourceIndex(min(_10917, 999999u))).Load<uint>((min(((_11429 < _10925) ? 124u : _11429), 2147483584u) >> 2u) * 4));
                                    uint _11438 = _11410 + _10925;
                                    uint _11446 = asuint(asfloat(heap_ByteAddressBuffer(NonUniformResourceIndex(min(_10917, 999999u))).Load<uint>((min(((_11438 < _10925) ? _11410 : _11438), 2147483584u) >> 2u) * 4)));
                                    precise float _11451 = float(int(uint(int((_11446 & 65535u) << 16u) >> int(16u)))) / 32767.0f;
                                    float _11452 = max(_11451, -1.0f);
                                    precise float _11458 = float(int(uint(int(((_11446 >> 16u) & 65535u) << 16u) >> int(16u)))) / 32767.0f;
                                    float _11459 = max(_11458, -1.0f);
                                    precise float _11460 = _11452 * _11436;
                                    bool _11462 = _11436 == 0.0f;
                                    precise float _11466 = _11459 * _11436;
                                    _11471 = asuint(_11436);
                                    _11472 = asuint(((_11452 == 0.0f) || _11462) ? 0.0f : _11460);
                                    _11473 = asuint(((_11459 == 0.0f) || _11462) ? 0.0f : _11466);
                                }
                                precise float _11476 = asfloat(_11472) + asfloat(_11406);
                                precise float _11479 = asfloat(_11473) + asfloat(_11407);
                                uint _11481 = (_11341 * _10976) + _11104;
                                uint _11498;
                                uint _11499;
                                if (_11098)
                                {
                                    uint _11482 = _11481 + _10925;
                                    uint _11486 = min(((_11482 < _10925) ? _11481 : _11482), 2147483584u) >> 2u;
                                    float2 _11493 = asfloat(uint2(heap_ByteAddressBuffer(NonUniformResourceIndex(min(_10917, 999999u))).Load<uint>((_11486) * 4), heap_ByteAddressBuffer(NonUniformResourceIndex(min(_10917, 999999u))).Load<uint>((_11486 + 1u) * 4)));
                                    _11498 = asuint(_11493.x);
                                    _11499 = asuint(_11493.y);
                                }
                                else
                                {
                                    _11498 = _11410;
                                    _11499 = _11471;
                                }
                                uint _11541;
                                uint _11542;
                                if (_11098)
                                {
                                    _11541 = _11498;
                                    _11542 = _11499;
                                }
                                else
                                {
                                    uint _11500 = 124u + _10925;
                                    float _11507 = asfloat(heap_ByteAddressBuffer(NonUniformResourceIndex(min(_10917, 999999u))).Load<uint>((min(((_11500 < _10925) ? 124u : _11500), 2147483584u) >> 2u) * 4));
                                    uint _11508 = _11481 + _10925;
                                    uint _11516 = asuint(asfloat(heap_ByteAddressBuffer(NonUniformResourceIndex(min(_10917, 999999u))).Load<uint>((min(((_11508 < _10925) ? _11481 : _11508), 2147483584u) >> 2u) * 4)));
                                    precise float _11521 = float(int(uint(int((_11516 & 65535u) << 16u) >> int(16u)))) / 32767.0f;
                                    float _11522 = max(_11521, -1.0f);
                                    precise float _11528 = float(int(uint(int(((_11516 >> 16u) & 65535u) << 16u) >> int(16u)))) / 32767.0f;
                                    float _11529 = max(_11528, -1.0f);
                                    precise float _11530 = _11522 * _11507;
                                    bool _11532 = _11507 == 0.0f;
                                    precise float _11536 = _11529 * _11507;
                                    _11541 = asuint(((_11522 == 0.0f) || _11532) ? 0.0f : _11530);
                                    _11542 = asuint(((_11529 == 0.0f) || _11532) ? 0.0f : _11536);
                                }
                                uint _11543 = _10705 + 52u;
                                uint _11544 = _11543 + _10730;
                                precise float _11554 = _11476 + asfloat(_11541);
                                precise float _11556 = _11479 + asfloat(_11542);
                                precise float _11557 = 0.3333333432674407958984375f * _11554;
                                precise float _11561 = 0.3333333432674407958984375f * _11556;
                                float4 _11570 = heap_Texture2D_float4(NonUniformResourceIndex(min(min((asuint(asfloat(heap_ByteAddressBuffer(_10720).Load<uint>((min(((_11544 < _10730) ? _11543 : _11544), 2147483584u) >> 2u) * 4))) << 5u) >> 5u, 606782u), 999999u))).SampleLevel(_55, float2((_11554 == 0.0f) ? 0.0f : _11557, (_11556 == 0.0f) ? 0.0f : _11561), 0.0f);
                                float _11572 = _11570.x;
                                float _11573 = _11570.y;
                                float _11574 = _11570.z;
                                precise float _11575 = (-1.0f) + _11572;
                                precise float _11576 = 0.0039215688593685626983642578125f * _11272;
                                float _11578 = (_11272 == 0.0f) ? 0.0f : _11576;
                                precise float _11579 = (-1.0f) + _11573;
                                precise float _11580 = (-1.0f) + _11574;
                                precise float _11581 = 0.0039215688593685626983642578125f * _11274;
                                float _11583 = (_11274 == 0.0f) ? 0.0f : _11581;
                                float _11584 = mad(_11575, _11275, 1.0f);
                                precise float _11585 = _11578 * _11333;
                                float _11589 = ((_11578 == 0.0f) || (_11333 == 0.0f)) ? 0.0f : _11585;
                                precise float _11590 = 0.0039215688593685626983642578125f * _11241;
                                float _11592 = (_11241 == 0.0f) ? 0.0f : _11590;
                                precise float _11593 = 0.0039215688593685626983642578125f * _11273;
                                float _11595 = (_11273 == 0.0f) ? 0.0f : _11593;
                                float _11596 = mad(_11579, _11275, 1.0f);
                                float _11597 = mad(_11580, _11275, 1.0f);
                                precise float _11599 = _11589 * _11584;
                                precise float _11605 = 0.0039215688593685626983642578125f * _11240;
                                float _11607 = (_11240 == 0.0f) ? 0.0f : _11605;
                                precise float _11608 = 0.0039215688593685626983642578125f * _11242;
                                float _11610 = (_11242 == 0.0f) ? 0.0f : _11608;
                                precise float _11611 = _11595 * _11334;
                                float _11615 = ((_11595 == 0.0f) || (_11334 == 0.0f)) ? 0.0f : _11611;
                                precise float _11616 = _11583 * _11335;
                                float _11620 = ((_11583 == 0.0f) || (_11335 == 0.0f)) ? 0.0f : _11616;
                                precise float _11621 = (-0.0f) - _11572;
                                float _11622 = mad(_11621, _11243, 1.0f);
                                precise float _11623 = _11607 * _11336;
                                float _11627 = ((_11607 == 0.0f) || (_11336 == 0.0f)) ? 0.0f : _11623;
                                precise float _11628 = (-0.0f) - _11573;
                                float _11629 = mad(_11628, _11243, 1.0f);
                                precise float _11630 = (-0.0f) - _11574;
                                float _11631 = mad(_11630, _11243, 1.0f);
                                precise float _11632 = _11592 * _11337;
                                float _11636 = ((_11592 == 0.0f) || (_11337 == 0.0f)) ? 0.0f : _11632;
                                precise float _11637 = _11610 * _11339;
                                float _11641 = ((_11610 == 0.0f) || (_11339 == 0.0f)) ? 0.0f : _11637;
                                precise float _11643 = _11620 * _11597;
                                precise float _11649 = _11627 * _11622;
                                precise float _11655 = _11615 * _11596;
                                precise float _11661 = _11636 * _11629;
                                precise float _11667 = _11641 * _11631;
                                precise float _11673 = _11252 * _10912;
                                _13297 = asuint(((_11252 == 0.0f) || (_10912 == 0.0f)) ? 0.0f : _11673);
                                _13298 = asuint(((_11641 == 0.0f) || (_11631 == 0.0f)) ? 0.0f : _11667);
                                _13299 = asuint(((_11620 == 0.0f) || (_11597 == 0.0f)) ? 0.0f : _11643);
                                _13300 = asuint(((_11636 == 0.0f) || (_11629 == 0.0f)) ? 0.0f : _11661);
                                _13301 = asuint(((_11589 == 0.0f) || (_11584 == 0.0f)) ? 0.0f : _11599);
                                _13302 = asuint(((_11615 == 0.0f) || (_11596 == 0.0f)) ? 0.0f : _11655);
                                _13303 = asuint(((_11627 == 0.0f) || (_11622 == 0.0f)) ? 0.0f : _11649);
                                _13304 = asuint(_11597);
                                _13305 = asuint(_11641);
                                _13306 = asuint(_11337);
                            }
                            else
                            {
                                _13297 = 0u;
                                _13298 = 1065353216u;
                                _13299 = 1065353216u;
                                _13300 = 1065353216u;
                                _13301 = 1065353216u;
                                _13302 = 1065353216u;
                                _13303 = 1065353216u;
                                _13304 = _10971;
                                _13305 = _10996;
                                _13306 = _10989;
                            }
                            _11689 = _13297;
                            _11690 = _13298;
                            _11691 = _13299;
                            _11692 = _13300;
                            _11693 = _13301;
                            _11694 = _13302;
                            _11695 = _13303;
                            _11696 = _13304;
                            _11697 = _13305;
                            _11698 = _13306;
                        }
                        else
                        {
                            _11689 = asuint(_10911.y);
                            _11690 = asuint(_10911.z);
                            _11691 = asuint(_10991);
                            _11692 = _10993;
                            _11693 = _10956;
                            _11694 = asuint(_10979);
                            _11695 = asuint(_10973);
                            _11696 = _10971;
                            _11697 = _10996;
                            _11698 = _10989;
                        }
                        uint _12133;
                        uint _12134;
                        uint _12135;
                        uint _12136;
                        uint _12137;
                        uint _12138;
                        uint _12139;
                        uint _12140;
                        uint _12141;
                        uint _12142;
                        if (_10997)
                        {
                            _12133 = _10857;
                            _12134 = _11689;
                            _12135 = _11690;
                            _12136 = _11691;
                            _12137 = _11692;
                            _12138 = _11693;
                            _12139 = _11694;
                            _12140 = _11695;
                            _12141 = _11697;
                            _12142 = _11698;
                        }
                        else
                        {
                            uint _11699 = _10705 + 60u;
                            uint _11700 = _11699 + _10730;
                            uint _11709 = _10705 + 64u;
                            uint _11710 = _11709 + _10730;
                            uint _11718 = asuint(asfloat(heap_ByteAddressBuffer(_10720).Load<uint>((min(((_11710 < _10730) ? _11709 : _11710), 2147483584u) >> 2u) * 4)));
                            uint _11719 = _10705 + 92u;
                            uint _11721 = _11719 + _10730;
                            uint _11729 = asuint(asfloat(heap_ByteAddressBuffer(_10720).Load<uint>((min(((_11721 < _10730) ? _11719 : _11721), 2147483584u) >> 2u) * 4)));
                            uint _11730 = _10705 + 96u;
                            uint _11731 = _11730 + _10730;
                            uint _11740 = asuint(asfloat(heap_ByteAddressBuffer(_10720).Load<uint>((min(((_11700 < _10730) ? _11699 : _11700), 2147483584u) >> 2u) * 4))) * 48u;
                            uint _11741 = _11740 + 36u;
                            uint _11751 = asuint(asfloat(table_lists.Load<uint>((min((((_163 + 1472u) >> 5u) << 2u), 2147483584u) >> 2u) * 4)));
                            bool _11753 = (_11751 >> 31u) != 0u;
                            uint _11754 = min((_11753 ? 606783u : _11751), 999999u);
                            uint _11764 = _11753 ? (_11751 << 4u) : asuint(asfloat(view_shifts.Load<uint>((min((min(_11751, 2097151u) << 2u), 2147483584u) >> 2u) * 4)));
                            uint _11765 = _11741 + _11764;
                            uint _11776 = _11740 + 44u;
                            uint _11777 = _11776 + _11764;
                            uint _11787 = (asuint(asfloat(heap_ByteAddressBuffer(_11754).Load<uint>((min(((_11765 < _11764) ? _11741 : _11765), 2147483584u) >> 2u) * 4))) >> 16u) * 1580u;
                            uint _11789 = _11787 + 924u;
                            uint _11800 = asuint(asfloat(table_lists.Load<uint>((min((((_163 + 1248u) >> 5u) << 2u), 2147483584u) >> 2u) * 4)));
                            bool _11802 = (_11800 >> 31u) != 0u;
                            uint _11803 = min((_11802 ? 606783u : _11800), 999999u);
                            uint _11813 = _11802 ? (_11800 << 4u) : asuint(asfloat(view_shifts.Load<uint>((min((min(_11800, 2097151u) << 2u), 2147483584u) >> 2u) * 4)));
                            uint _11814 = _11789 + _11813;
                            uint _11825 = 52u + _10925;
                            uint _11833 = asuint(asfloat(heap_ByteAddressBuffer(NonUniformResourceIndex(min(_10917, 999999u))).Load<uint>((min(((_11825 < _10925) ? 52u : _11825), 2147483584u) >> 2u) * 4)));
                            uint _11837 = 33554428u & (_11833 >> 7u);
                            uint _11839 = ((60u & (_11833 >> 3u)) << 8u) >> 8u;
                            uint _11841 = (_11839 * _10945) + _11837;
                            uint _11842 = _11841 + _10925;
                            uint _11855 = (_11839 * _10960) + _11837;
                            uint _11856 = _11855 + _10925;
                            uint _11869 = (_11839 * _10976) + _11837;
                            precise float _11870 = float((asuint(asfloat(heap_ByteAddressBuffer(NonUniformResourceIndex(min(_10917, 999999u))).Load<uint>((min(((_11856 < _10925) ? _11855 : _11856), 2147483584u) >> 2u) * 4))) >> 24u) & 255u) + float((asuint(asfloat(heap_ByteAddressBuffer(NonUniformResourceIndex(min(_10917, 999999u))).Load<uint>((min(((_11842 < _10925) ? _11841 : _11842), 2147483584u) >> 2u) * 4))) >> 24u) & 255u);
                            uint _11871 = _11869 + _10925;
                            uint _11881 = (asuint(asfloat(heap_ByteAddressBuffer(_11754).Load<uint>((min(((_11777 < _11764) ? _11776 : _11777), 2147483584u) >> 2u) * 4))) >> 16u) * 8u;
                            uint _11890 = asuint(asfloat(table_lists.Load<uint>((min((((_163 + 160u) >> 5u) << 2u), 2147483584u) >> 2u) * 4)));
                            bool _11892 = (_11890 >> 31u) != 0u;
                            uint _11903 = _11892 ? (_11890 << 4u) : asuint(asfloat(view_shifts.Load<uint>((min((min(_11890, 2097151u) << 2u), 2147483584u) >> 2u) * 4)));
                            uint _11904 = _11881 + _11903;
                            float _11913 = asfloat(heap_ByteAddressBuffer(min(_11892 ? 606783u : _11890, 999999u)).Load<uint>((min(((_11904 < _11903) ? _11881 : _11904), 2147483584u) >> 2u) * 4));
                            precise float _11917 = _11870 + float((asuint(asfloat(heap_ByteAddressBuffer(NonUniformResourceIndex(min(_10917, 999999u))).Load<uint>((min(((_11871 < _10925) ? _11869 : _11871), 2147483584u) >> 2u) * 4))) >> 24u) & 255u);
                            precise float _11918 = 0.3333333432674407958984375f * _11917;
                            uint _11974;
                            uint _11975;
                            uint _11976;
                            uint _11977;
                            uint _11978;
                            uint _11979;
                            if (0.0f <= _11913)
                            {
                                uint _11923 = _10705 + 108u;
                                uint _11925 = _11923 + _10730;
                                float _11944 = mad(0.001307189580984413623809814453125f, asfloat(_11697), _11913);
                                precise float _11946 = float((_11696 >> 8u) & 255u) + float((_11693 >> 8u) & 255u);
                                precise float _11947 = _11946 + float((_11698 >> 8u) & 255u);
                                uint _11951 = min(min((asuint(asfloat(heap_ByteAddressBuffer(_10720).Load<uint>((min(((_11925 < _10730) ? _11923 : _11925), 2147483584u) >> 2u) * 4))) << 5u) >> 5u, 606782u), 999999u);
                                float4 _11956 = heap_Texture2D_float4(NonUniformResourceIndex(_11951)).SampleLevel(_51, float2(_11944, mad(_11947, 0.00032679739524610340595245361328125f, 0.125f)), 0.0f);
                                float4 _11966 = heap_Texture2D_float4(NonUniformResourceIndex(_11951)).SampleLevel(_51, float2(_11944, mad(_11947, 0.00032679739524610340595245361328125f, 0.625f)), 0.0f);
                                _11974 = asuint(_11956.x);
                                _11975 = asuint(_11956.y);
                                _11976 = asuint(_11956.z);
                                _11977 = asuint(_11966.x);
                                _11978 = asuint(_11966.y);
                                _11979 = asuint(_11966.z);
                            }
                            else
                            {
                                _11974 = 1065353216u;
                                _11975 = 1065353216u;
                                _11976 = 1065353216u;
                                _11977 = 1065353216u;
                                _11978 = 1065353216u;
                                _11979 = 1065353216u;
                            }
                            uint _11983 = ((uint((_11917 == 0.0f) ? 0.0f : _11918) + asuint(asfloat(heap_ByteAddressBuffer(_11803).Load<uint>((min(((_11814 < _11813) ? _11789 : _11814), 2147483584u) >> 2u) * 4)))) * 100u) + 96u;
                            uint _11993 = asuint(asfloat(table_lists.Load<uint>((min((((_163 + 1376u) >> 5u) << 2u), 2147483584u) >> 2u) * 4)));
                            bool _11995 = (_11993 >> 31u) != 0u;
                            uint _12006 = _11995 ? (_11993 << 4u) : asuint(asfloat(view_shifts.Load<uint>((min((min(_11993, 2097151u) << 2u), 2147483584u) >> 2u) * 4)));
                            uint _12007 = _11983 + _12006;
                            uint _12017 = asuint(asfloat(heap_ByteAddressBuffer(min(_11995 ? 606783u : _11993, 999999u)).Load<uint>((min(((_12007 < _12006) ? _11983 : _12007), 2147483584u) >> 2u) * 4)));
                            uint _12019 = 1u & (_11718 >> 16u);
                            uint _12081;
                            uint _12082;
                            uint _12083;
                            uint _12084;
                            uint _12085;
                            uint _12086;
                            uint _12087;
                            uint _12088;
                            uint _12089;
                            if ((0u == _12017) || (1u == _12019))
                            {
                                _12081 = _11974;
                                _12082 = _11975;
                                _12083 = _11976;
                                _12084 = _12019;
                                _12085 = _11697;
                                _12086 = _11698;
                                _12087 = _11977;
                                _12088 = _11978;
                                _12089 = _11979;
                            }
                            else
                            {
                                uint _12023 = _11787 + 32u;
                                uint _12024 = _12023 + _11813;
                                float _12031 = asfloat(heap_ByteAddressBuffer(_11803).Load<uint>((min(((_12024 < _11813) ? _12023 : _12024), 2147483584u) >> 2u) * 4));
                                float _12034 = float(_12017 & 255u);
                                float _12037 = float((_12017 >> 8u) & 255u);
                                float _12040 = float((_12017 >> 16u) & 255u);
                                float _12043 = float((_12017 >> 24u) & 255u);
                                precise float _12044 = 0.0039215688593685626983642578125f * _12034;
                                precise float _12050 = 0.0039215688593685626983642578125f * _12037;
                                precise float _12055 = 0.0039215688593685626983642578125f * _12040;
                                precise float _12060 = 0.0039215688593685626983642578125f * _12043;
                                float _12062 = (_12043 == 0.0f) ? 0.0f : _12060;
                                uint _12072 = asuint(mad(_12031, mad(-0.0039215688593685626983642578125f, _12037, asfloat(_11978)), (_12037 == 0.0f) ? 0.0f : _12050));
                                uint _12074 = asuint(mad(_12031, mad(-0.0039215688593685626983642578125f, _12040, asfloat(_11979)), (_12040 == 0.0f) ? 0.0f : _12055));
                                _12081 = asuint(mad(_12031, mad(-0.0039215688593685626983642578125f, _12043, asfloat(_11974)), _12062));
                                _12082 = asuint(mad(_12031, mad(-0.0039215688593685626983642578125f, _12043, asfloat(_11975)), _12062));
                                _12083 = asuint(mad(_12031, mad(-0.0039215688593685626983642578125f, _12043, asfloat(_11976)), _12062));
                                _12084 = asuint(_12031);
                                _12085 = _12072;
                                _12086 = _12074;
                                _12087 = asuint(mad(_12031, mad(-0.0039215688593685626983642578125f, _12034, asfloat(_11977)), (_12034 == 0.0f) ? 0.0f : _12044));
                                _12088 = _12072;
                                _12089 = _12074;
                            }
                            float _12106 = asfloat(_12088);
                            float _12107 = asfloat(_11689);
                            precise float _12108 = _12106 * _12107;
                            float _12114 = asfloat(_12087);
                            precise float _12115 = _12114 * _10912;
                            float _12121 = asfloat(_12089);
                            float _12122 = asfloat(_11690);
                            precise float _12123 = _12121 * _12122;
                            _12133 = _12084;
                            _12134 = asuint(spvUnpackHalf2x16(_11718 & 65535u).x);
                            _12135 = asuint(((_12121 == 0.0f) || (_12122 == 0.0f)) ? 0.0f : _12123);
                            _12136 = asuint(mad(spvUnpackHalf2x16(asuint(asfloat(heap_ByteAddressBuffer(_10720).Load<uint>((min(((_11731 < _10730) ? _11730 : _11731), 2147483584u) >> 2u) * 4)))).x, asfloat(_12083), 0.0f));
                            _12137 = asuint(((_12106 == 0.0f) || (_12107 == 0.0f)) ? 0.0f : _12108);
                            _12138 = asuint(mad(spvUnpackHalf2x16(_11729).x, asfloat(_12081), 0.0f));
                            _12139 = asuint(mad(spvUnpackHalf2x16(_11729 >> 16u).x, asfloat(_12082), 0.0f));
                            _12140 = asuint(((_12114 == 0.0f) || (_10912 == 0.0f)) ? 0.0f : _12115);
                            _12141 = _12085;
                            _12142 = _12086;
                        }
                        precise float _12145 = asfloat(_12140) + asfloat(_12138);
                        precise float _12148 = asfloat(_12137) + asfloat(_12139);
                        precise float _12151 = asfloat(_12135) + asfloat(_12136);
                        float _12152 = asfloat(_12134);
                        precise float _12153 = (-1.44269502162933349609375f) * _12152;
                        bool _12154 = _12152 == 0.0f;
                        float _12155 = _12154 ? 0.0f : _12153;
                        precise float _12157 = (-1.44269502162933349609375f) * _12145;
                        float _12159 = (_12145 == 0.0f) ? 0.0f : _12157;
                        precise float _12160 = (-1.44269502162933349609375f) * _12148;
                        float _12162 = (_12148 == 0.0f) ? 0.0f : _12160;
                        precise float _12163 = _12155 * _12151;
                        precise float _12168 = _12159 * _12152;
                        precise float _12172 = _12162 * _12152;
                        float _12176 = exp2(((_12155 == 0.0f) || (_12151 == 0.0f)) ? 0.0f : _12163);
                        float _12177 = exp2(((_12159 == 0.0f) || _12154) ? 0.0f : _12168);
                        float _12179 = exp2(((_12162 == 0.0f) || _12154) ? 0.0f : _12172);
                        float _12181 = asfloat(_10667);
                        precise float _12182 = _12176 * _12181;
                        float _12188 = asfloat(_10670);
                        precise float _12189 = _12177 * _12188;
                        float _12195 = asfloat(_10666);
                        precise float _12196 = _12179 * _12195;
                        _12202 = asuint(_12177);
                        _12203 = asuint(_12179);
                        _12204 = asuint(_12155);
                        _12205 = _12133;
                        _12206 = asuint(((_12179 == 0.0f) || (_12195 == 0.0f)) ? 0.0f : _12196);
                        _12207 = asuint(((_12176 == 0.0f) || (_12181 == 0.0f)) ? 0.0f : _12182);
                        _12208 = _12138;
                        _12209 = _12141;
                        _12210 = _12142;
                        _12211 = asuint(((_12177 == 0.0f) || (_12188 == 0.0f)) ? 0.0f : _12189);
                    }
                    else
                    {
                        _12202 = _10703;
                        _12203 = _10891;
                        _12204 = _10877;
                        _12205 = _10857;
                        _12206 = _10666;
                        _12207 = _10667;
                        _12208 = _10791;
                        _12209 = _10668;
                        _12210 = _10669;
                        _12211 = _10670;
                    }
                    uint _13291;
                    uint _13293;
                    uint _13295;
                    if (_10895)
                    {
                        _13291 = _12206;
                        _13293 = _12207;
                        _13295 = _12211;
                    }
                    else
                    {
                        uint _12212 = _12202 * 116u;
                        uint _12213 = _12212 + 108u;
                        uint _12214 = _12213 + _10730;
                        uint _12223 = asuint(asfloat(heap_ByteAddressBuffer(_10720).Load<uint>((min(((_12214 < _10730) ? _12213 : _12214), 2147483584u) >> 2u) * 4))) * 48u;
                        uint _12232 = asuint(asfloat(table_lists.Load<uint>((min((((_163 + 1472u) >> 5u) << 2u), 2147483584u) >> 2u) * 4)));
                        bool _12234 = (_12232 >> 31u) != 0u;
                        uint _12245 = _12234 ? (_12232 << 4u) : asuint(asfloat(view_shifts.Load<uint>((min((min(_12232, 2097151u) << 2u), 2147483584u) >> 2u) * 4)));
                        uint _12246 = _12223 + _12245;
                        uint _12258 = min(_12203 >> 5u, 606782u);
                        uint _12266 = asuint(asfloat(view_shifts.Load<uint>((min((min(_12258, 2097151u) << 2u), 2147483584u) >> 2u) * 4)));
                        uint _12267 = 12u + _12266;
                        uint _12277 = asuint(asfloat(heap_ByteAddressBuffer(NonUniformResourceIndex(min(_12258, 999999u))).Load<uint>((min(((_12267 < _12266) ? 12u : _12267), 2147483584u) >> 2u) * 4)));
                        uint _12279 = _12277 >> 7u;
                        uint _12280 = 15u & _12277;
                        uint _12282 = 33554428u & _12279;
                        bool _12283 = 2u == _12280;
                        uint _12285 = ((60u & (_12277 >> 3u)) << 8u) >> 8u;
                        uint _12287 = (_12205 << 8u) >> 8u;
                        uint _12289 = (_12285 * _12287) + _12282;
                        uint _12306;
                        uint _12307;
                        if (_12283)
                        {
                            uint _12290 = _12289 + _12266;
                            uint _12294 = min(((_12290 < _12266) ? _12289 : _12290), 2147483584u) >> 2u;
                            float2 _12301 = asfloat(uint2(heap_ByteAddressBuffer(NonUniformResourceIndex(min(_12258, 999999u))).Load<uint>((_12294) * 4), heap_ByteAddressBuffer(NonUniformResourceIndex(min(_12258, 999999u))).Load<uint>((_12294 + 1u) * 4)));
                            _12306 = asuint(_12301.x);
                            _12307 = asuint(_12301.y);
                        }
                        else
                        {
                            _12306 = _12279;
                            _12307 = _12280;
                        }
                        uint _12350;
                        uint _12351;
                        uint _12352;
                        if (_12283)
                        {
                            _12350 = _12306;
                            _12351 = _12307;
                            _12352 = _12208;
                        }
                        else
                        {
                            uint _12308 = 124u + _12266;
                            float _12315 = asfloat(heap_ByteAddressBuffer(NonUniformResourceIndex(min(_12258, 999999u))).Load<uint>((min(((_12308 < _12266) ? 124u : _12308), 2147483584u) >> 2u) * 4));
                            uint _12316 = _12289 + _12266;
                            uint _12324 = asuint(asfloat(heap_ByteAddressBuffer(NonUniformResourceIndex(min(_12258, 999999u))).Load<uint>((min(((_12316 < _12266) ? _12289 : _12316), 2147483584u) >> 2u) * 4)));
                            precise float _12329 = float(int(uint(int((_12324 & 65535u) << 16u) >> int(16u)))) / 32767.0f;
                            float _12330 = max(_12329, -1.0f);
                            precise float _12337 = float(int(uint(int(((_12324 >> 16u) & 65535u) << 16u) >> int(16u)))) / 32767.0f;
                            float _12338 = max(_12337, -1.0f);
                            precise float _12339 = _12330 * _12315;
                            bool _12341 = _12315 == 0.0f;
                            precise float _12345 = _12338 * _12315;
                            _12350 = asuint(((_12330 == 0.0f) || _12341) ? 0.0f : _12339);
                            _12351 = asuint(((_12338 == 0.0f) || _12341) ? 0.0f : _12345);
                            _12352 = asuint(_12330);
                        }
                        uint _12354 = (_12204 << 8u) >> 8u;
                        uint _12356 = (_12285 * _12354) + _12282;
                        uint _12373;
                        uint _12374;
                        if (_12283)
                        {
                            uint _12357 = _12356 + _12266;
                            uint _12361 = min(((_12357 < _12266) ? _12356 : _12357), 2147483584u) >> 2u;
                            float2 _12368 = asfloat(uint2(heap_ByteAddressBuffer(NonUniformResourceIndex(min(_12258, 999999u))).Load<uint>((_12361) * 4), heap_ByteAddressBuffer(NonUniformResourceIndex(min(_12258, 999999u))).Load<uint>((_12361 + 1u) * 4)));
                            _12373 = asuint(_12368.x);
                            _12374 = asuint(_12368.y);
                        }
                        else
                        {
                            _12373 = _12209;
                            _12374 = _12210;
                        }
                        uint _12417;
                        uint _12418;
                        uint _12419;
                        if (_12283)
                        {
                            _12417 = _12352;
                            _12418 = _12373;
                            _12419 = _12374;
                        }
                        else
                        {
                            uint _12375 = 124u + _12266;
                            float _12382 = asfloat(heap_ByteAddressBuffer(NonUniformResourceIndex(min(_12258, 999999u))).Load<uint>((min(((_12375 < _12266) ? 124u : _12375), 2147483584u) >> 2u) * 4));
                            uint _12384 = _12356 + _12266;
                            uint _12392 = asuint(asfloat(heap_ByteAddressBuffer(NonUniformResourceIndex(min(_12258, 999999u))).Load<uint>((min(((_12384 < _12266) ? _12356 : _12384), 2147483584u) >> 2u) * 4)));
                            precise float _12397 = float(int(uint(int((_12392 & 65535u) << 16u) >> int(16u)))) / 32767.0f;
                            float _12398 = max(_12397, -1.0f);
                            precise float _12404 = float(int(uint(int(((_12392 >> 16u) & 65535u) << 16u) >> int(16u)))) / 32767.0f;
                            float _12405 = max(_12404, -1.0f);
                            precise float _12406 = _12398 * _12382;
                            bool _12408 = _12382 == 0.0f;
                            precise float _12412 = _12405 * _12382;
                            _12417 = asuint(_12382);
                            _12418 = asuint(((_12398 == 0.0f) || _12408) ? 0.0f : _12406);
                            _12419 = asuint(((_12405 == 0.0f) || _12408) ? 0.0f : _12412);
                        }
                        precise float _12422 = asfloat(_12418) + asfloat(_12350);
                        precise float _12425 = asfloat(_12419) + asfloat(_12351);
                        uint _12427 = (_10894 << 8u) >> 8u;
                        uint _12429 = (_12285 * _12427) + _12282;
                        uint _12446;
                        uint _12447;
                        if (_12283)
                        {
                            uint _12430 = _12429 + _12266;
                            uint _12434 = min(((_12430 < _12266) ? _12429 : _12430), 2147483584u) >> 2u;
                            float2 _12441 = asfloat(uint2(heap_ByteAddressBuffer(NonUniformResourceIndex(min(_12258, 999999u))).Load<uint>((_12434) * 4), heap_ByteAddressBuffer(NonUniformResourceIndex(min(_12258, 999999u))).Load<uint>((_12434 + 1u) * 4)));
                            _12446 = asuint(_12441.x);
                            _12447 = asuint(_12441.y);
                        }
                        else
                        {
                            _12446 = _12356;
                            _12447 = _12417;
                        }
                        uint _12489;
                        uint _12490;
                        if (_12283)
                        {
                            _12489 = _12446;
                            _12490 = _12447;
                        }
                        else
                        {
                            uint _12448 = 124u + _12266;
                            float _12455 = asfloat(heap_ByteAddressBuffer(NonUniformResourceIndex(min(_12258, 999999u))).Load<uint>((min(((_12448 < _12266) ? 124u : _12448), 2147483584u) >> 2u) * 4));
                            uint _12456 = _12429 + _12266;
                            uint _12464 = asuint(asfloat(heap_ByteAddressBuffer(NonUniformResourceIndex(min(_12258, 999999u))).Load<uint>((min(((_12456 < _12266) ? _12429 : _12456), 2147483584u) >> 2u) * 4)));
                            precise float _12469 = float(int(uint(int((_12464 & 65535u) << 16u) >> int(16u)))) / 32767.0f;
                            float _12470 = max(_12469, -1.0f);
                            precise float _12476 = float(int(uint(int(((_12464 >> 16u) & 65535u) << 16u) >> int(16u)))) / 32767.0f;
                            float _12477 = max(_12476, -1.0f);
                            precise float _12478 = _12470 * _12455;
                            bool _12480 = _12455 == 0.0f;
                            precise float _12484 = _12477 * _12455;
                            _12489 = asuint(((_12470 == 0.0f) || _12480) ? 0.0f : _12478);
                            _12490 = asuint(((_12477 == 0.0f) || _12480) ? 0.0f : _12484);
                        }
                        uint _12491 = _12212 + 52u;
                        uint _12492 = _12491 + _10730;
                        precise float _12502 = _12422 + asfloat(_12489);
                        precise float _12504 = _12425 + asfloat(_12490);
                        precise float _12505 = 0.3333333432674407958984375f * _12502;
                        precise float _12508 = 0.3333333432674407958984375f * _12504;
                        float4 _12517 = heap_Texture2D_float4(NonUniformResourceIndex(min(min((asuint(asfloat(heap_ByteAddressBuffer(_10720).Load<uint>((min(((_12492 < _10730) ? _12491 : _12492), 2147483584u) >> 2u) * 4))) << 5u) >> 5u, 606782u), 999999u))).SampleLevel(_55, float2((_12502 == 0.0f) ? 0.0f : _12505, (_12504 == 0.0f) ? 0.0f : _12508), 0.0f);
                        float _12519 = _12517.x;
                        float _12520 = _12517.y;
                        float _12521 = _12517.z;
                        uint _12522 = (65535u & asuint(asfloat(heap_ByteAddressBuffer(min(_12234 ? 606783u : _12232, 999999u)).Load<uint>((min(((_12246 < _12245) ? _12223 : _12246), 2147483584u) >> 2u) * 4)))) * 8u;
                        uint _12532 = asuint(asfloat(table_lists.Load<uint>((min((((_163 + 1120u) >> 5u) << 2u), 2147483584u) >> 2u) * 4)));
                        bool _12534 = (_12532 >> 31u) != 0u;
                        uint _12545 = _12534 ? (_12532 << 4u) : asuint(asfloat(view_shifts.Load<uint>((min((min(_12532, 2097151u) << 2u), 2147483584u) >> 2u) * 4)));
                        uint _12546 = _12522 + _12545;
                        float _12555 = asfloat(heap_ByteAddressBuffer(min(_12534 ? 606783u : _12532, 999999u)).Load<uint>((min(((_12546 < _12545) ? _12522 : _12546), 2147483584u) >> 2u) * 4));
                        uint _12573;
                        if (0.0f > _12555)
                        {
                            uint _12558 = _12212 + 112u;
                            uint _12560 = _12558 + _10730;
                            _12573 = asuint(spvUnpackHalf2x16(asuint(asfloat(heap_ByteAddressBuffer(_10720).Load<uint>((min(((_12560 < _10730) ? _12558 : _12560), 2147483584u) >> 2u) * 4))) & 65535u).x);
                        }
                        else
                        {
                            _12573 = asuint(_12555);
                        }
                        uint _12574 = 4u + _12266;
                        uint _12582 = asuint(asfloat(heap_ByteAddressBuffer(NonUniformResourceIndex(min(_12258, 999999u))).Load<uint>((min(((_12574 < _12266) ? 4u : _12574), 2147483584u) >> 2u) * 4)));
                        uint _12586 = 33554428u & (_12582 >> 7u);
                        uint _12588 = ((60u & (_12582 >> 3u)) << 8u) >> 8u;
                        uint _12590 = (_12588 * _12287) + _12586;
                        uint _12591 = _12590 + _12266;
                        uint _12604 = (_12588 * _12354) + _12586;
                        uint _12605 = _12604 + _12266;
                        uint _12618 = (_12588 * _12427) + _12586;
                        uint _12619 = _12618 + _12266;
                        uint _12628 = _12212 + 60u;
                        uint _12629 = _12628 + _10730;
                        uint _12641 = asuint(asfloat(heap_ByteAddressBuffer(_10720).Load<uint>((min(((_12629 < _10730) ? _12628 : _12629), 2147483584u) >> 2u) * 4))) << 5u;
                        uint _12642 = 0u;
                        uint _12644 = _12618;
                        uint _12643;
                        uint _12645;
                        bool _12660;
                        for (;;)
                        {
                            uint _12646 = WaveReadLaneFirst(_12641);
                            bool _12647 = _12646 == _12641;
                            uint _12651_dummy_parameter;
                            uint _12652 = spvTextureSize(heap_Texture1D_float4(min(min(_12646 >> 5u, 606782u), 999999u)), 0u, _12651_dummy_parameter) - 1u;
                            _12645 = _12647 ? (((_12652 << 30u) >> 30u) | (((_12652 >> 2u) & 16383u) << 2u)) : _12644;
                            _12643 = _12642 + 1u;
                            _12660 = _12647 || (_12643 >= 4096u);
                            if (_12660)
                            {
                                break;
                            }
                            else
                            {
                                _12642 = _12643;
                                _12644 = _12645;
                                continue;
                            }
                        }
                        uint _12664 = 0u;
                        uint _12665;
                        uint _12677;
                        bool _12679;
                        for (;;)
                        {
                            uint _12666 = WaveReadLaneFirst(_12641);
                            uint _12671;
                            spvTextureSize(heap_Texture1D_float4(min(min(_12666 >> 5u, 606782u), 999999u)), 0u, _12671);
                            _12677 = ((2147487660u | ((_12671 - 1u) << 16u)) >> 12u) & 15u;
                            _12665 = _12664 + 1u;
                            _12679 = (_12666 == _12641) || (_12665 >= 4096u);
                            if (_12679)
                            {
                                break;
                            }
                            else
                            {
                                _12664 = _12665;
                                continue;
                            }
                        }
                        uint _12681 = (1u + ((_12645 << 16u) >> 16u)) >> (_12677 & 31u);
                        uint _12682 = _12681 & 7u;
                        uint _12684 = uint(asfloat(_12573));
                        precise float _12685 = 0.5f + float((asuint(asfloat(heap_ByteAddressBuffer(NonUniformResourceIndex(min(_12258, 999999u))).Load<uint>((min(((_12591 < _12266) ? _12590 : _12591), 2147483584u) >> 2u) * 4))) >> 16u) & 255u);
                        uint _12691 = _12681 >> ((8u - _12682) & 31u);
                        uint _12695 = ((_12684 >= _12691) ? (4294967295u + _12691) : _12684) * (256u >> (_12682 & 31u));
                        uint _12697 = min(min(_12641 >> 5u, 606782u), 999999u);
                        float4 _12700 = heap_Texture1D_float4(NonUniformResourceIndex(_12697)).Load(int2(_12695 + uint(_12685), 0u));
                        precise float _12704 = 0.5f + float((asuint(asfloat(heap_ByteAddressBuffer(NonUniformResourceIndex(min(_12258, 999999u))).Load<uint>((min(((_12605 < _12266) ? _12604 : _12605), 2147483584u) >> 2u) * 4))) >> 16u) & 255u);
                        float4 _12707 = heap_Texture1D_float4(NonUniformResourceIndex(_12697)).Load(int2(_12695 + uint(_12704), 0u));
                        precise float _12711 = 0.5f + float((asuint(asfloat(heap_ByteAddressBuffer(NonUniformResourceIndex(min(_12258, 999999u))).Load<uint>((min(((_12619 < _12266) ? _12618 : _12619), 2147483584u) >> 2u) * 4))) >> 16u) & 255u);
                        precise float _12712 = _12707.x + _12700.x;
                        precise float _12713 = _12707.y + _12700.y;
                        precise float _12714 = _12707.z + _12700.z;
                        float4 _12717 = heap_Texture1D_float4(NonUniformResourceIndex(_12697)).Load(int2(_12695 + uint(_12711), 0u));
                        float _12721 = asfloat(_12211);
                        precise float _12722 = 0.3333333432674407958984375f * _12721;
                        float _12724 = (_12721 == 0.0f) ? 0.0f : _12722;
                        float _12725 = asfloat(_12206);
                        precise float _12726 = 0.3333333432674407958984375f * _12725;
                        float _12728 = (_12725 == 0.0f) ? 0.0f : _12726;
                        float _12729 = asfloat(_12207);
                        precise float _12730 = 0.3333333432674407958984375f * _12729;
                        float _12732 = (_12729 == 0.0f) ? 0.0f : _12730;
                        precise float _12733 = _12712 + _12717.x;
                        precise float _12734 = _12713 + _12717.y;
                        precise float _12735 = _12724 * _12519;
                        float _12739 = ((_12724 == 0.0f) || (_12519 == 0.0f)) ? 0.0f : _12735;
                        precise float _12740 = _12728 * _12520;
                        float _12744 = ((_12728 == 0.0f) || (_12520 == 0.0f)) ? 0.0f : _12740;
                        precise float _12745 = _12714 + _12717.z;
                        precise float _12746 = _12732 * _12521;
                        float _12750 = ((_12732 == 0.0f) || (_12521 == 0.0f)) ? 0.0f : _12746;
                        precise float _12751 = _12739 * _12733;
                        precise float _12757 = _12744 * _12734;
                        precise float _12763 = _12750 * _12745;
                        _13291 = asuint(((_12744 == 0.0f) || (_12734 == 0.0f)) ? 0.0f : _12757);
                        _13293 = asuint(((_12750 == 0.0f) || (_12745 == 0.0f)) ? 0.0f : _12763);
                        _13295 = asuint(((_12739 == 0.0f) || (_12733 == 0.0f)) ? 0.0f : _12751);
                    }
                    _13292 = _13291;
                    _13294 = _13293;
                    _13296 = _13295;
                }
                else
                {
                    _13292 = _10666;
                    _13294 = _10667;
                    _13296 = _10670;
                }
                _12772 = _13292;
                _12773 = _13294;
                _12774 = _13296;
            }
            uint _12783 = asuint(asfloat(table_lists.Load<uint>((min((((_163 + 704u) >> 5u) << 2u), 2147483584u) >> 2u) * 4)));
            bool _12785 = (_12783 >> 31u) != 0u;
            uint _12798 = _12785 ? (_12783 << 4u) : asuint(asfloat(view_shifts.Load<uint>((min((min(_12783, 2097151u) << 2u), 2147483584u) >> 2u) * 4)));
            uint _12799 = 4u + _12798;
            float _12806 = asfloat(heap_ByteAddressBuffer(min(_12785 ? 606783u : _12783, 999999u)).Load<uint>((min(((_12799 < _12798) ? 4u : _12799), 2147483584u) >> 2u) * 4));
            float _12807 = asfloat(_12774);
            precise float _12808 = _12806 * _12807;
            bool _12809 = _12806 == 0.0f;
            float _12813 = asfloat(_12772);
            precise float _12814 = _12806 * _12813;
            float _12818 = asfloat(_12773);
            precise float _12819 = _12806 * _12818;
            // C3NORT gi: the reflection ray marched on the screen (gi.hlsli); on a hit the cache's light is the
            // reflection, else the title's miss value.
            float4 gi_title = float4((_12809 || (_12807 == 0.0f)) ? 0.0f : _12808, (_12809 || (_12813 == 0.0f)) ? 0.0f : _12814, (_12809 || (_12818 == 0.0f)) ? 0.0f : _12819, 0.0f);
            // The cache's light is decoded as CS_ResolveScreenSpace (130d3d04172e5456) decodes its picture (word 0 of
            // the raw view at table 4 +0x2c0, motion vectors at table 4 +0x840), then scaled by the word the title
            // scales its miss light by (_12806, word 1 of +0x2c0). Not marched where the title's material choice
            // puts the reflecting surface in front of the depth buffer (gi_front), nor (bit 1) where it is a pane over it
            // that the 3 x 3 rule did not find (gi_pane_own).
            GiCtx gi_ctx = gi_ctx_make(min(_578, 999999u), _591, _163, 2112u, gi_table_word(_163, 704u, 0u));
            bool gi_cam_known;
            bool gi_cam = camera_in_room(gi_cam_known);
            uint gi_cam_room = camera_room_number();
            // round 78, bit 0 (room06bb; docs/topics/ray-tracing-off.md "Indoors"): with the camera in a room, the room
            // of a reflecting surface is this frame's geometry and the title's portals, not the state b48d's probes left
            // (the room map, the instance vote over it, room_by_depth, gi_over_out, the openness by light). A surface is
            // the room's unless the camera's segment to it goes out through an opening of the camera's interior and it
            // lies past that opening's plane (openings.hlsli nort_beyond_opening): its missed ray is closed in by the room
            // unless the ray itself leaves through an opening of the camera's interior (nort_ray_out, below), a ray
            // beyond keeps the title's miss light (the bay through the door). Off: the old classification below.
            bool gi_by_room = nort_flag(NORT_FLAG_ROOM06BB) && gi_ctx.valid && gi_cam_known && gi_cam;
            bool gi_beyond_open = gi_by_room && nort_beyond_opening(gi_cam_room, float3(_792, _797, _800));
            // Over the depth buffer (refl72, water: the bounce picture there is another surface's): by the nearest of the
            // 3 x 3 pixels around (gi.hlsli gi_over_depth). round 78, bit 1 (pane06bb): also a pane (gi_pane_own_depth:
            // its own pixel lies behind it and no pixel of the 3 x 3 holds its depth): the 3 x 3 took Jason's arm or the
            // door's frame beside a glass pane, so the pane's sample there was not over, was marched against his lit
            // edge or judged by the instance behind it (the white blotch at his arm). A sample whose own pixel lies
            // behind but whose depth a pixel of the 3 x 3 holds is an opaque surface's at a silhouette (its position a
            // full-size subpixel's, its depth the half-size pixel's): refused as a pane (gi_pane_refused), judged by
            // the 3 x 3. Only the panes the 3 x 3 did not find (gi_pane_own) are not marched: their reflection has no
            // screen hit on what stands beside them, and room or sky is chosen as for the pane's other samples; water
            // and windows the 3 x 3 finds keep their march and screen reflections. (glass77's own-pixel rule sat under
            // gi_front, which is never a pane: removed.)
            bool gi_over_wide = gi_over_depth(gi_ctx, float3(_792, _797, _800));
            bool gi_by_own = nort_flag(NORT_FLAG_PANE06BB);
            bool gi_pane_refused = false;
            bool gi_pane = false;
            if (gi_by_own)
            {
                gi_pane = gi_pane_own_depth(gi_ctx, float3(_792, _797, _800), gi_pane_refused);
            }
            bool gi_over = gi_over_wide || gi_pane;
            bool gi_pane_own = gi_pane && !gi_over_wide;
            GiHit gi_hit = gi_march(gi_ctx, float3(_792, _797, _800), float3(_787, _790, _785), (gi_front || gi_pane_own) ? 0.0f : (0.05f + 0.004f * _564), GI_T_LAST, gi_jitter(_201, _202));
            // What the last frame showed at the hit (gi.hlsli gi_same): for a surface of a room, another one's light is
            // not its reflection. Bit 0 off: a room's surface is told by its instance this frame and the room map where
            // that instance shows, else its own tile, the camera in a room or not (floor71, refl72: gi_in_room_px). A
            // surface in front of the depth buffer (gi_front) is not the one the tile tells of: from outside it stays
            // the outside's, as before.
            bool gi_tile_map;
            bool gi_by_instance;
            bool gi_px_room = gi_in_room_px(gi_ctx, float3(_792, _797, _800), gi_over, gi_cam, gi_tile_map, gi_by_instance);
            // water76: with the camera in a room, a surface over the depth buffer (water: it reads its one room map tile,
            // no vote) beyond every room's pixel of its facade tile is the outside's seen through an opening: its miss
            // keeps the title's light, never closed in by a tile the map kept (gi.hlsli gi_beyond_room). Only a
            // surface facing up (gi_faces_up): a door's pane seen from inside stays closed in by the room (refl72).
            bool gi_over_out = gi_over && gi_cam && gi_px_room && gi_faces_up(float3(_792, _797, _800), float3(_787, _790, _785)) && gi_beyond_room(gi_ctx, float3(_792, _797, _800));
            gi_px_room = gi_px_room && !gi_over_out;
            // room73: with the camera outside, a room's class-31 surface in front of the depth buffer (gi_front: never a
            // glass pane, round 78) or a pane or water over it (gi_over) beyond where
            // the camera looks into its room (roomcells.hlsli rc_beyond_facade: a glass table, a terrarium) is judged as
            // from inside, closed in by the room; a window's pane at the facade stays the outside's.
            bool gi_glass_in = !gi_cam && (gi_front || gi_over) && gi_px_room && rc_beyond_facade(gi_ctx, float3(_792, _797, _800));
            bool gi_tile = gi_px_room && (gi_cam || !gi_front || gi_glass_in);
            // round 78, bit 0: where it applies the old classification above decides nothing: the
            // surface is the room's unless beyond an opening.
            gi_tile = gi_by_room ? !gi_beyond_open : gi_tile;
            bool gi_was = gi_old(gi_hit, gi_tile);
            // room73 (as b48d's rc_hit, room72): with the camera outside, a room's ray that met a face its surface lies
            // behind (the house's sunlit front) met none: the room closes it in.
            if (gi_tile && !gi_cam && gi_hit.hit && rc_behind_of(gi_ctx, float3(_792, _797, _800), float3(_787, _790, _785), gi_hit.t))
            {
                gi_hit.hit = false;
                gi_hit.sky = false;
                gi_hit.light = float3(0.0f, 0.0f, 0.0f);
            }
            float3 gi_stored = _12809 ? float3(0.0f, 0.0f, 0.0f) : (gi_hit.light * _12806);
            gi_count(gi_hit, gi_stored, gi_title.xyz);
            // Indoors (gi.hlsli): the title's miss light is the open sky's wherever the pixel is. Where the pixel's own
            // bounce light is far below it the pixel is closed in, and a ray that missed the screen met what closes it
            // in: GI_WALL of that bounce light, blended by how open the pixel is. A ray ending over the sky on the
            // screen keeps the sky. The bounce light judged is the pixel's own surface's, never what the last frame showed
            // in front of it (him, a moment ago: as bright as the outside, it opened a floor just uncovered to the sky;
            // floor71): another surface's gives the place beside on its plane, else none, on any tile.
            uint gi_own;
            float2 gi_young;
            float3 gi_bounced = gi_guide(gi_ctx, float3(_792, _797, _800), true, gi_own, gi_young);
            float3 gi_last = _12809 ? float3(0.0f, 0.0f, 0.0f) : (gi_bounced * _12806);
            float gi_miss_luma = gi_luma(gi_title.xyz);
            // A surface of a room is closed in however bright the room is: with daylight in it the test by light would
            // give the walls near a window the open sky's reflections. A surface over the depth buffer (water over its
            // bed: its bounce light is the bed's) is open, the title's miss light, unless the camera and its tile are in
            // a room (refl72: gi.hlsli gi_open_of).
            float gi_open_by_light = gi_openness(gi_luma(gi_last), gi_miss_luma);
            float gi_open = gi_open_of(gi_tile, gi_cam || gi_glass_in, gi_over, gi_open_by_light);
            // room73-check: the rays the room closes in (its tile's, not open): with the camera in a room every one of its
            // tile's; outside not a window's pane or water left the outside's, whose sky would count as the room's light.
            bool gi_room_in = gi_tile && (gi_open < 1.0f);
            // round 78, bit 0 (the review's ray-out test): a miss it would close in (neither a hit nor over the sky on the
            // screen, its surface not beyond an opening) whose reflected ray leaves through an opening of the camera's
            // interior (openings.hlsli nort_ray_out, from the surface along the ray) keeps the title's miss light: the
            // floor by the sliding door sees the outside through it, the door on the screen or not (ray_out).
            // r91, bit 3 (skyshare06bb): only its share of it by the ray's elevation (openings.hlsli nort_sky_share), the rest
            // the room's light as of a ray the room closes in; one too level for any (ray_low) is closed in (the squares in the
            // picture frame's glass: the sky's full light out of the sliding door, 3 to 7.5 degrees up). Off: the share is 1.
            bool gi_leaves = gi_by_room && !gi_beyond_open && !gi_hit.hit && !gi_hit.sky && nort_ray_out(gi_cam_room, float3(_792, _797, _800), float3(_787, _790, _785));
            float gi_sky_share = nort_flag(NORT_FLAG_SKYSHARE06BB) ? nort_sky_share(float3(_787, _790, _785)) : 1.0f;
            // r97, bit 5 (doorsees06bb): the title's portal is the whole door, its drawn blind and the stiles between its panes
            // with it. What the camera's picture shows in the opening where the ray crosses it says whether it leaves
            // (openings.hlsli nort_look): something stands there, the room closes it in (gi_shut, ray_shut) and it takes the last
            // lit picture's light of that place where there is one (gi_shut_light, the blind's own), else the room's light.
            NortLook gi_look = (NortLook)0;
            if (gi_leaves && nort_flag(NORT_FLAG_DOORSEES06BB))
            {
                gi_look = nort_look(gi_ctx, gi_cam_room, float3(_792, _797, _800), float3(_787, _790, _785));
            }
            bool gi_shut = gi_look.sees == 1u;
            float3 gi_shut_light = (-1.0f).xxx;
            if (gi_shut && gi_look.now)
            {
                gi_shut_light = rc_day_seen(gi_ctx, gi_look.p);
            }
            bool gi_shut_lit = all(gi_shut_light >= 0.0f);
            bool gi_ray_out = gi_leaves && !gi_shut && (gi_sky_share > 0.0f);
            bool gi_ray_low = gi_leaves && !gi_shut && !gi_ray_out;
            gi_room_in = gi_room_in && !gi_ray_out;
            bool gi_known = any(gi_last > 0.0f);
            float gi_unit = _12806 * gi_ctx.decode; // stored units per unit of the bounce picture
            gi_sky_put((gi_unit > 0.0f) && (gi_miss_luma > 0.0f), gi_miss_luma / max(gi_unit, 1.0e-30f));
            // The same light before the store scale, of the rays that go up, for the rooms' cells (roomcells.hlsli): no
            // exposure in it. sky74: into the sky dome's bin of the ray's way out, one pixel in four (the bins' 32-bit sums).
            rc_sky_put((((_201 + _202) & 3u) == 0u), float3(_787, _790, _785), gi_luma(float3(_12807, _12813, _12818)));
            bool gi_closed = !gi_by_room && !gi_hit.hit && !gi_hit.sky && gi_known && (gi_open < 1.0f);
            // A room's surface without bounce light (none beside it either): GI_WALL of the room's mean as of its own
            // light elsewhere, not the open sky's light; none while the view has no mean yet (floor71: never the sky).
            float3 gi_mean = _12809 ? float3(0.0f, 0.0f, 0.0f) : (GI_WALL * gi_room_get() * _12806);
            bool gi_roomed = gi_tile && gi_tests() && !gi_hit.hit && !gi_hit.sky && !gi_known && (gi_open < 1.0f);
            gi_roomed = gi_roomed && !gi_by_room;
            // round 78, bit 0: with the camera in a room every ray that is neither a hit nor over the sky on the screen is
            // closed in by the room (GI_WALL of the pixel's own bounce light where known, else of the room's mean), whatever
            // its light says of openness; only one beyond an opening or whose ray leaves through one (gi_ray_out; with
            // bit 3 its share of it) keeps the title's miss light. gi_closed and gi_roomed (and their counters) are the old rule's alone.
            bool gi_room_closed = gi_by_room && !gi_hit.hit && !gi_hit.sky && !gi_beyond_open && !gi_ray_out;
            bool gi_open_beyond = gi_by_room && !gi_hit.hit && !gi_hit.sky && gi_beyond_open;
            float3 gi_room_light = gi_known ? (GI_WALL * gi_last) : gi_mean;
            // r94, bit 8 (paneroom; docs/topics/ray-tracing-off.md "Indoors"): for a surface over the depth buffer (a pane) that
            // bounce light is no light of its own: what lies behind it is another surface, so gi_beside looks 16 to 64 px
            // beside along the surface behind, takes the door's own frame where it lands on it and the view's mean, with the
            // lamp in it, where it lands on none. At night the two lie 12 times apart and draw the frame's shifted copies on the
            // glass. The pane takes the camera's room's cells' mean instead (rc_mean; none yet, or a doorway: gi_mean): one
            // light for all of it. The cells hold what their surfaces give off, so no GI_WALL. r96: so for a standing pane (a door, a
            // window). One that lies (a glass table, water: gi_faces_up) keeps the light beside it where that is known
            // (gi_pane_kept: ray tracing's table top is dark green, the cells' mean drew it 2.3 times the wood beside it), else
            // takes GI_WALL of the cells' mean.
            bool gi_pane_in = nort_flag(NORT_FLAG_PANEROOM) && gi_over && gi_by_room;
            bool gi_pane_lies = gi_pane_in && gi_faces_up(float3(_792, _797, _800), float3(_787, _790, _785));
            bool gi_pane_kept = gi_pane_lies && gi_known;
            bool gi_pane_cells = false;
            if (gi_pane_in && !gi_pane_kept)
            {
                float3 gi_cells = float3(0.0f, 0.0f, 0.0f);
                gi_pane_cells = (gi_cam_room != 0u) && rc_mean(gi_cam_room, gi_cells);
                gi_cells *= gi_pane_lies ? GI_WALL : 1.0f;
                gi_room_light = gi_pane_cells ? (_12809 ? float3(0.0f, 0.0f, 0.0f) : (gi_cells * _12806)) : gi_mean;
            }
            bool gi_pane_closed = gi_pane_in && gi_room_closed;
            float4 gi_out = gi_hit.hit ? float4(gi_stored, 0.0f)
                : gi_shut_lit ? float4(_12809 ? float3(0.0f, 0.0f, 0.0f) : (gi_shut_light * _12806), 0.0f)
                : (gi_room_closed ? float4(gi_room_light, 0.0f)
                : ((gi_ray_out && (gi_sky_share < 1.0f)) ? float4(lerp(gi_room_light, gi_title.xyz, gi_sky_share), 0.0f)
                : (gi_closed ? float4(lerp(GI_WALL * gi_last, gi_title.xyz, gi_open), 0.0f)
                             : (gi_roomed ? float4(gi_mean, 0.0f) : gi_title))));
            gi_count_four(80u, gi_hit.hit ? 0ull : 1ull, (!gi_hit.hit && gi_hit.sky) ? 1ull : 0ull, (!gi_hit.hit && !gi_hit.sky && !gi_known) ? 1ull : 0ull, gi_closed ? 1ull : 0ull);
            // Round 78: words 14 to 16 (0x170-0x187), after misses and threads_with_ray (their checks' right sides): bit 0's
            // rays that leave through an opening (ray_out), of them apart those too level for any sky with bit 3 (ray_low,
            // r91: closed in; the word was bit 1's pane_edge_refused, its samples refused as a pane at a silhouette, not
            // counted now), and refl72's rays whose surface lies over the depth buffer's (over). The luma sums
            // there (closed_title_luma_x1024, closed_luma_x1024) retired, and word 17 (0x188, room_luma_x1024 until
            // then) is pane_cells, below.
            uint64_t gi_t[6];
            gi_t[0] = gi_ray_out ? 1ull : 0ull;
            gi_t[1] = gi_ray_low ? 1ull : 0ull;
            gi_t[2] = gi_over ? 1ull : 0ull;
            gi_t[3] = gi_t[4] = gi_t[5] = 0ull;
            gi_count_at(GI_COUNTS_AT + 112u, gi_t, 3u);
            // round 78, bit 0: the rays it closed in (room_closed_flag, where title_luma_hits_x1024 was; gi.hlsli gi_count
            // leaves that word to this pass), after misses (the check's right side) was added above and before bit 8's panes
            // (pane_closed's right side).
            uint64_t gi_l[6];
            gi_l[0] = gi_room_closed ? 1ull : 0ull;
            gi_l[1] = gi_l[2] = gi_l[3] = gi_l[4] = gi_l[5] = 0ull;
            gi_count_at(0x128u, gi_l, 1u);
            uint64_t gi_s[6];                   // r97, bit 5: ray_shut, of room_closed_flag
            gi_s[0] = gi_shut ? 1ull : 0ull;
            gi_s[1] = gi_s[2] = gi_s[3] = gi_s[4] = gi_s[5] = 0ull;
            gi_count_at(0x1d8u, gi_s, 1u);
            // The closed-in ones on a room's surface: how many. r94, bit 8: of the rays the room closes in those of a
            // surface over the depth buffer (pane_closed, 0x198, where over_out was). Apart: the misses of a pixel the last
            // frame showed another surface at (gi_guide's test 2 or 3: just uncovered, the floor behind him) whose light takes some of the title's miss
            // value (floor71: the streaks, where the map's tile was still his). Not a surface over the depth buffer: the
            // water's every pixel is "another" there (the bed's last depth) and open (refl72-check).
            bool gi_rc = gi_closed && gi_tile;
            // round 78: not the ones bit 0 closed in (they take no sky); the last word, where refl72's tile_overruled was,
            // is bit 0's rays beyond an opening that keep the title's light (open_beyond).
            bool gi_uncovered_sky = (gi_own >= 2u) && !gi_over && !gi_hit.hit && !gi_roomed && (!gi_closed || (gi_open > 0.0f)) && !gi_room_closed;
            gi_count_four(144u, gi_rc ? 1ull : 0ull, gi_pane_closed ? 1ull : 0ull, gi_uncovered_sky ? 1ull : 0ull, gi_open_beyond ? 1ull : 0ull);
            // r94: of pane_closed those that took the cells' mean (pane_cells, 0x188), and r96 those of a lying
            // pane that kept the light beside it (pane_kept, 0x600, in b58eb3ca6ee46427's line); the rest the view's mean: the room has
            // too few cells, or a doorway.
            gi_l[0] = (gi_pane_closed && gi_pane_cells) ? 1ull : 0ull;
            gi_count_at(0x188u, gi_l, 1u);
            gi_l[0] = (gi_pane_closed && gi_pane_kept) ? 1ull : 0ull;
            gi_count_at(0x600u, gi_l, 1u);
            // room73: the rays the room closes in; the rays that take the room's mean (docs/topics/ray-tracing-off.md).
            // The word after room_rays (0xdd8, room73's glass_in, the panes judged as from inside) is 34fb's
            // trail_unseeded since trail79 (flag bit 6): this pass adds one word here.
            gi_l[0] = gi_room_in ? 1ull : 0ull;
            gi_count_at(0xdd0u, gi_l, 1u);
            gi_l[0] = gi_roomed ? 1ull : 0ull;
            gi_count_at(0x2f8u, gi_l, 1u);
            // round 78, bit 1: the panes the 3 x 3 did not find, not marched (pane_own: the word glass77's dead pane_edge
            // had, in 34992's block, which names it).
            gi_l[0] = gi_pane_own ? 1ull : 0ull;
            gi_count_at(0x1030u, gi_l, 1u);
            heap_RWTexture2D_float4(min(asuint(asfloat(table_lists.Load<uint>((min((((_81 + 416u) >> 5u) << 2u), 2147483584u) >> 2u) * 4))), 999999u))[uint2(_201, _202)] = gi_out;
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
