// b0095eb50222e808, compute: CS_ColorDownsample, the pass that ends at one texel, without ray tracing (CGBJ C3NORT;
// docs/topics/ray-tracing-off.md "Indoors").
//
// The title's white balance averages the picture down in steps of 16; its last step (one group, its constants' byte
// 0x8c set) also weighs the irradiance cache's primary probes around the camera, by the camera's room: byte 0xc0 of
// the same constants (table 5 +0x60) is set with the camera in an interior, byte 0xc4 is its room (8191 outside and
// in a doorway between rooms). The set's programs need that (is the camera indoors?), and no other pass they run
// in has it, so the last step stores both words for them (roommap.hlsli camera_room_put). The first steps' constants
// hold nothing there, so only the last one stores. The first step of the chain is another program (23d507cbb6a22e86,
// it makes the luma); the title never gives it the room. Counted at u252 0x768. Every result is the title's.
//
// The translation a run makes (its shader cache's entry, named by its PSV0; heap view 606783, null slot 999999)
// turned into HLSL (dxil-spirv, then SPIRV-Cross) with its bindings restored as the translation makes them (README
// "Bindings" of shaders/replace): heap views through ResourceDescriptorHeap typed as the translation's handles, at the
// slots it reads from the table lists (t252 space1) with the raw views' shifts (t253 space1); user data b0 space0 as
// the translation numbers it; the immediate samplers; [numthreads(16, 16, 1)] as its DXIL declares it
// (it names no wave size).
// Every name that is a number is the decompile's; those with nort_ are ours.

static uint _127;
static bool _2295;

static const uint _65[75] = { 1066179494u, 1065353216u, 1052127737u, 1064752927u, 1065353216u, 1062420726u, 1064628776u, 1065353216u, 1064036037u, 1064522240u, 1065353216u, 1066098376u, 1064509658u, 1065353216u, 1067252229u, 1065353216u, 1065353216u, 1065353216u, 1065216649u, 1065353216u, 1059882669u, 1064521234u, 1065353216u, 1066086968u, 1065433914u, 1065353216u, 1059372138u, 3212902400u, 3214868480u, 3214868480u, 3214868480u, 3214868480u, 3214868480u, 3214868480u, 3214868480u, 3214868480u, 3214868480u, 3214868480u, 3214868480u, 3214868480u, 3214868480u, 3214868480u, 3214868480u, 3214868480u, 3214868480u, 3214868480u, 3214868480u, 3214868480u, 3214868480u, 3214868480u, 3214868480u, 3214868480u, 3214868480u, 3214868480u, 3214868480u, 3214868480u, 3214868480u, 3214868480u, 3214868480u, 3214868480u, 3214868480u, 3214868480u, 3214868480u, 3214868480u, 3214868480u, 3214868480u, 3214868480u, 3214868480u, 3214868480u, 3214868480u, 3214868480u, 3214868480u, 3214868480u, 3214868480u, 3214868480u };

cbuffer _33_35 : register(b0, space0)
{
    float4 _35_m0[2] : packoffset(c0);
};

SamplerState _38 : register(s0, space0);
SamplerState _39 : register(s1, space0);

ByteAddressBuffer table_lists : register(t252, space1);
ByteAddressBuffer view_shifts : register(t253, space1);

// The views the code takes from the view heap by index, typed as the translation's handles.
ByteAddressBuffer heap_ByteAddressBuffer(uint i) { ByteAddressBuffer r = ResourceDescriptorHeap[i]; return r; }
Texture2D<float4> heap_Texture2D_float4(uint i) { Texture2D<float4> r = ResourceDescriptorHeap[i]; return r; }
RWTexture2D<float4> heap_RWTexture2D_float4(uint i) { RWTexture2D<float4> r = ResourceDescriptorHeap[i]; return r; }
Buffer<float4> heap_Buffer_float4(uint i) { Buffer<float4> r = ResourceDescriptorHeap[i]; return r; }
Texture2DArray<float4> heap_Texture2DArray_float4(uint i) { Texture2DArray<float4> r = ResourceDescriptorHeap[i]; return r; }

#include "roommap.hlsli"

// CGBJ C3NORT: the camera's room for the other programs of the set, once a dispatch (its first group; this thread
// alone gets here), and three 64-bit sums at u252 0x768: such dispatches; the camera in a room; outside. The rest is
// in an interior at no one room (camera_marks until r94, whose word, 0x780, is b48d's fills_unlearnt).
void nort_camera(uint room, bool inside)
{
    camera_room_put(room, inside);
#ifdef LARP_COUNTS
    uint64_t o;
    gi_counts.InterlockedAdd64(0x768u, 1ull, o);
    if (!inside || ((room & 8191u) < 8190u))
    {
        gi_counts.InterlockedAdd64(inside ? 0x770u : 0x778u, 1ull, o);
    }
#endif
}

static uint3 gl_WorkGroupID;
static uint3 gl_LocalInvocationID;
struct SPIRV_Cross_Input
{
    uint3 gl_WorkGroupID : SV_GroupID;
    uint3 gl_LocalInvocationID : SV_GroupThreadID;
};

groupshared uint _43[1024];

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
    uint4 _87 = asuint(_35_m0[1u]);
    uint _88 = _87.y;
    uint _91 = (gl_LocalInvocationID.y << 4u) + gl_LocalInvocationID.x;
    uint _93 = (gl_WorkGroupID.x << 4u) + gl_LocalInvocationID.x;
    uint _95 = (gl_WorkGroupID.y << 4u) + gl_LocalInvocationID.y;
    uint _110 = asuint(asfloat(table_lists.Load<uint>((min((((_88 + 96u) >> 5u) << 2u), 2147483584u) >> 2u) * 4)));
    bool _114 = (_110 >> 31u) != 0u;
    uint _118 = _114 ? (_110 << 4u) : 0u;
    uint _119 = min((_114 ? 606783u : _110), 999999u);
    uint _126 = min((_118 + 48u), 2147483584u) >> 2u;
    float4 _136 = asfloat(uint4(_127, _127, heap_ByteAddressBuffer(_119).Load<uint>((_126 + 2u) * 4), heap_ByteAddressBuffer(_119).Load<uint>((_126 + 3u) * 4)));
    uint _145 = _87.x;
    uint _170;
    uint _171;
    uint _172;
    uint _173;
    if ((_136.w > float(_95)) ? (!(_136.z > float(_93))) : true)
    {
        _170 = 0u;
        _171 = 0u;
        _172 = 0u;
        _173 = 0u;
    }
    else
    {
        float4 _159 = heap_Texture2D_float4(min(asuint(asfloat(table_lists.Load<uint>((min(((_88 >> 5u) << 2u), 2147483584u) >> 2u) * 4))), 999999u)).Load(int3(uint2(_93, _95), 0u));
        _170 = asuint(_159.x);
        _171 = asuint(_159.y);
        _172 = asuint(_159.z);
        _173 = asuint(_159.w);
    }
    uint _174 = _91 << 4u;
    uint _177 = (_174 + 8u) >> 2u;
    _43[_177] = _172;
    uint _182 = (_174 + 12u) >> 2u;
    _43[_182] = _173;
    uint _184 = _174 >> 2u;
    _43[_184] = _170;
    uint _187 = (_174 + 4u) >> 2u;
    _43[_187] = _171;
    AllMemoryBarrierWithGroupSync();
    if (128u > _91)
    {
        uint _192 = 2048u + _174;
        uint _194 = 2056u + _174;
        precise float _216 = asfloat(_43[_184]) + asfloat(_43[_192 >> 2u]);
        precise float _220 = asfloat(_43[_187]) + asfloat(_43[(_192 + 4u) >> 2u]);
        precise float _224 = asfloat(_43[_177]) + asfloat(_43[_194 >> 2u]);
        precise float _228 = asfloat(_43[_182]) + asfloat(_43[(_194 + 4u) >> 2u]);
        _43[_184] = asuint(_216);
        _43[_187] = asuint(_220);
        _43[_177] = asuint(_224);
        _43[_182] = asuint(_228);
    }
    AllMemoryBarrierWithGroupSync();
    if (64u > _91)
    {
        uint _232 = 1024u + _174;
        uint _233 = 1032u + _174;
        precise float _255 = asfloat(_43[_184]) + asfloat(_43[_232 >> 2u]);
        precise float _259 = asfloat(_43[_187]) + asfloat(_43[(_232 + 4u) >> 2u]);
        precise float _263 = asfloat(_43[_177]) + asfloat(_43[_233 >> 2u]);
        precise float _267 = asfloat(_43[_182]) + asfloat(_43[(_233 + 4u) >> 2u]);
        _43[_184] = asuint(_255);
        _43[_187] = asuint(_259);
        _43[_177] = asuint(_263);
        _43[_182] = asuint(_267);
    }
    AllMemoryBarrierWithGroupSync();
    if (32u > _91)
    {
        precise float _297 = asfloat(_43[_184]) + asfloat(_43[(_174 + 512u) >> 2u]);
        precise float _301 = asfloat(_43[_187]) + asfloat(_43[(_174 + 516u) >> 2u]);
        precise float _305 = asfloat(_43[_177]) + asfloat(_43[(_174 + 520u) >> 2u]);
        precise float _309 = asfloat(_43[_182]) + asfloat(_43[(_174 + 524u) >> 2u]);
        _43[_184] = asuint(_297);
        _43[_187] = asuint(_301);
        _43[_177] = asuint(_305);
        _43[_182] = asuint(_309);
    }
    AllMemoryBarrierWithGroupSync();
    if (16u > _91)
    {
        precise float _339 = asfloat(_43[_184]) + asfloat(_43[(_174 + 256u) >> 2u]);
        precise float _343 = asfloat(_43[_187]) + asfloat(_43[(_174 + 260u) >> 2u]);
        precise float _347 = asfloat(_43[_177]) + asfloat(_43[(_174 + 264u) >> 2u]);
        precise float _351 = asfloat(_43[_182]) + asfloat(_43[(_174 + 268u) >> 2u]);
        _43[_184] = asuint(_339);
        _43[_187] = asuint(_343);
        _43[_177] = asuint(_347);
        _43[_182] = asuint(_351);
    }
    AllMemoryBarrierWithGroupSync();
    if (8u > _91)
    {
        precise float _379 = asfloat(_43[_184]) + asfloat(_43[(_174 + 128u) >> 2u]);
        precise float _383 = asfloat(_43[_187]) + asfloat(_43[(_174 + 132u) >> 2u]);
        precise float _387 = asfloat(_43[_177]) + asfloat(_43[(_174 + 136u) >> 2u]);
        precise float _391 = asfloat(_43[_182]) + asfloat(_43[(_174 + 140u) >> 2u]);
        _43[_184] = asuint(_379);
        _43[_187] = asuint(_383);
        _43[_177] = asuint(_387);
        _43[_182] = asuint(_391);
    }
    AllMemoryBarrierWithGroupSync();
    if (4u > _91)
    {
        precise float _419 = asfloat(_43[_184]) + asfloat(_43[(_174 + 64u) >> 2u]);
        precise float _423 = asfloat(_43[_187]) + asfloat(_43[(_174 + 68u) >> 2u]);
        precise float _427 = asfloat(_43[_177]) + asfloat(_43[(_174 + 72u) >> 2u]);
        precise float _431 = asfloat(_43[_182]) + asfloat(_43[(_174 + 76u) >> 2u]);
        _43[_184] = asuint(_419);
        _43[_187] = asuint(_423);
        _43[_177] = asuint(_427);
        _43[_182] = asuint(_431);
    }
    AllMemoryBarrierWithGroupSync();
    if (2u > _91)
    {
        precise float _459 = asfloat(_43[_184]) + asfloat(_43[(_174 + 32u) >> 2u]);
        precise float _463 = asfloat(_43[_187]) + asfloat(_43[(_174 + 36u) >> 2u]);
        precise float _467 = asfloat(_43[_177]) + asfloat(_43[(_174 + 40u) >> 2u]);
        precise float _471 = asfloat(_43[_182]) + asfloat(_43[(_174 + 44u) >> 2u]);
        _43[_184] = asuint(_459);
        _43[_187] = asuint(_463);
        _43[_177] = asuint(_467);
        _43[_182] = asuint(_471);
    }
    AllMemoryBarrierWithGroupSync();
    uint _508;
    if (0u == _91)
    {
        precise float _494 = asfloat(_43[0u]) + asfloat(_43[4u]);
        precise float _498 = asfloat(_43[2u]) + asfloat(_43[6u]);
        precise float _502 = asfloat(_43[3u]) + asfloat(_43[7u]);
        precise float _506 = asfloat(_43[1u]) + asfloat(_43[5u]);
        _43[2u] = asuint(_498);
        _43[3u] = asuint(_502);
        _43[0u] = asuint(_494);
        _43[1u] = asuint(_506);
        _508 = 4294967295u;
    }
    else
    {
        _508 = 0u;
    }
    AllMemoryBarrierWithGroupSync();
    if (4294967295u == _508)
    {
        if (asuint(asfloat(uint4(_127, _127, _127, heap_ByteAddressBuffer(_119).Load<uint>(((min((_118 + 128u), 2147483584u) >> 2u) + 3u) * 4))).w) == 0u)
        {
            heap_RWTexture2D_float4(min(asuint(asfloat(table_lists.Load<uint>((min((((_88 + 64u) >> 5u) << 2u), 2147483584u) >> 2u) * 4))), 999999u))[uint2(gl_WorkGroupID.x, gl_WorkGroupID.y)] = float4(asfloat(_43[0u]), asfloat(_43[1u]), asfloat(_43[2u]), asfloat(_43[3u]));
        }
        else
        {
            float _530 = asfloat(_43[3u]);
            precise float _531 = 1.0f / _530;
            float _533 = asfloat(_43[0u]);
            precise float _534 = _533 * _531;
            bool _537 = _531 == 0.0f;
            float _539 = ((_533 == 0.0f) || _537) ? 0.0f : _534;
            float _540 = asfloat(_43[1u]);
            precise float _541 = _540 * _531;
            float _544 = ((_540 == 0.0f) || _537) ? 0.0f : _541;
            float _545 = asfloat(_43[2u]);
            precise float _546 = _545 * _531;
            float _549 = ((_545 == 0.0f) || _537) ? 0.0f : _546;
            uint _558 = asuint(asfloat(table_lists.Load<uint>((min((((_145 + 128u) >> 5u) << 2u), 2147483584u) >> 2u) * 4)));
            bool _560 = (_558 >> 31u) != 0u;
            uint _563 = min((_560 ? 606783u : _558), 999999u);
            uint _575 = _560 ? (_558 << 4u) : asuint(asfloat(view_shifts.Load<uint>((min((min(_558, 2097151u) << 2u), 2147483584u) >> 2u) * 4)));
            float _580 = asfloat(heap_ByteAddressBuffer(_563).Load<uint>((min(_575, 2147483584u) >> 2u) * 4));
            uint _581 = 8u + _575;
            float _588 = asfloat(heap_ByteAddressBuffer(_563).Load<uint>((min(((_581 < _575) ? 8u : _581), 2147483584u) >> 2u) * 4));
            precise float _589 = _580 * _539;
            bool _590 = _580 == 0.0f;
            float _593 = (_590 || (_539 == 0.0f)) ? 0.0f : _589;
            uint _594 = asuint(_593);
            precise float _595 = _580 * _544;
            float _598 = (_590 || (_544 == 0.0f)) ? 0.0f : _595;
            uint _599 = asuint(_598);
            precise float _600 = _580 * _549;
            float _603 = (_590 || (_549 == 0.0f)) ? 0.0f : _600;
            uint _604 = asuint(_603);
            float _612 = (((_594 | _599) & 2147483647u) == 0u) ? asfloat(_594 & _599) : max(_593, _598);
            uint _614 = asuint(_612);
            float _620 = (((_614 | _604) & 2147483647u) == 0u) ? asfloat(_614 & _604) : max(_612, _603);
            uint _857;
            uint _859;
            if (9.9999999747524270787835121154785e-07f > _620)
            {
                _857 = 1170939904u;
                _859 = 0u;
            }
            else
            {
                precise float _623 = 1.0f / _620;
                precise float _624 = _593 * _623;
                bool _626 = _623 == 0.0f;
                float _628 = ((_593 == 0.0f) || _626) ? 0.0f : _624;
                precise float _629 = _598 * _623;
                float _632 = ((_598 == 0.0f) || _626) ? 0.0f : _629;
                precise float _633 = _603 * _623;
                float _636 = ((_603 == 0.0f) || _626) ? 0.0f : _633;
                precise float _637 = 0.41245639324188232421875f * _628;
                bool _639 = _628 == 0.0f;
                precise float _641 = 0.21267290413379669189453125f * _628;
                precise float _644 = 0.01933390088379383087158203125f * _628;
                float _653 = mad(0.180437505245208740234375f, _636, mad(0.3575761020183563232421875f, _632, _639 ? 0.0f : _637));
                float _655 = mad(0.072175003588199615478515625f, _636, mad(0.715152204036712646484375f, _632, _639 ? 0.0f : _641));
                precise float _659 = _655 + _653;
                precise float _660 = _659 + mad(0.950304090976715087890625f, _636, mad(0.119191996753215789794921875f, _632, _639 ? 0.0f : _644));
                uint _715;
                uint _716;
                if (0.0f >= _660)
                {
                    uint _677 = ((4884u + 36u) - 4884u) >> 2u;
                    uint _686 = ((4884u + 40u) - 4884u) >> 2u;
                    uint _693 = ((4884u + 44u) - 4884u) >> 2u;
                    float _698 = asfloat(_65[(_686 > 74u) ? 74u : _686]);
                    float _699 = asfloat(_65[(_677 > 74u) ? 74u : _677]);
                    precise float _700 = _698 + _699;
                    precise float _702 = asfloat(_65[(_693 > 74u) ? 74u : _693]) + _700;
                    precise float _703 = 1.0f / _702;
                    precise float _704 = _699 * _703;
                    bool _706 = _703 == 0.0f;
                    precise float _710 = _698 * _703;
                    _715 = asuint(((_699 == 0.0f) || _706) ? 0.0f : _704);
                    _716 = asuint(((_698 == 0.0f) || _706) ? 0.0f : _710);
                }
                else
                {
                    precise float _662 = 1.0f / _660;
                    precise float _663 = _653 * _662;
                    bool _665 = _662 == 0.0f;
                    precise float _669 = _655 * _662;
                    _715 = asuint(((_653 == 0.0f) || _665) ? 0.0f : _663);
                    _716 = asuint(((_655 == 0.0f) || _665) ? 0.0f : _669);
                }
                float _717 = asfloat(_715);
                precise float _718 = (-2.0f) * _717;
                precise float _720 = _718 + 3.0f;
                float _722 = asfloat(_716);
                precise float _723 = 9.0f * _722;
                precise float _727 = 4.0f * _717;
                precise float _731 = (-0.3319999873638153076171875f) + _717;
                precise float _735 = 0.18580000102519989013671875f - _722;
                precise float _737 = 1.0f / mad(12.0f, _722, _720);
                precise float _738 = 1.0f / _735;
                float _739 = mad((_722 == 0.0f) ? 0.0f : _723, _737, -0.23999999463558197021484375f);
                float _741 = mad((_717 == 0.0f) ? 0.0f : _727, _737, -0.291999995708465576171875f);
                precise float _743 = _739 * _739;
                precise float _744 = _731 * _738;
                float _748 = ((_731 == 0.0f) || (_738 == 0.0f)) ? 0.0f : _744;
                precise float _750 = _748 * _748;
                float _751 = sqrt(mad(_741, _741, _743));
                uint _752 = asuint(_751);
                float _760 = (((897988541u | _752) & 2147483647u) == 0u) ? asfloat(897988541u & _752) : max(9.9999999747524270787835121154785e-07f, _751);
                precise float _761 = 1.0f / _760;
                precise float _762 = 0.471105992794036865234375f + _760;
                precise float _764 = _741 * _761;
                float _768 = ((_741 == 0.0f) || (_761 == 0.0f)) ? 0.0f : _764;
                float _770 = min(_768, -1.0f);
                float _779 = ((asuint(_768) & 2147483647u) > 2139095040u) ? min(_770, 1.0f) : max(_770, min(max(_768, -1.0f), 1.0f));
                float _780 = abs(_779);
                precise float _784 = 1.0f - _780;
                float _788 = sqrt(_784);
                float _789 = mad(_780, mad(_780, mad(_780, -0.0187292993068695068359375f, 0.074261002242565155029296875f), -0.212114393711090087890625f), 1.570728778839111328125f);
                precise float _791 = _788 * _789;
                precise float _793 = (-0.0f) - _788;
                float _799 = asfloat((!(0.0f <= _779)) ? asuint(mad(_793, _789, 3.1415927410125732421875f)) : asuint(_791));
                precise float _800 = _799 * _799;
                precise float _803 = _800 * _799;
                bool _805 = _799 == 0.0f;
                float _807 = ((_800 == 0.0f) || _805) ? 0.0f : _803;
                precise float _810 = _807 * _799;
                float _813 = ((_807 == 0.0f) || _805) ? 0.0f : _810;
                precise float _816 = _813 * _799;
                float _819 = ((_813 == 0.0f) || _805) ? 0.0f : _816;
                precise float _828 = 0.0061679300852119922637939453125f * _799;
                float _833 = mad(_750, mad(_748, 437.0f, 3601.0f), mad(_748, 6861.0f, 5514.31005859375f));
                float _835 = mad(_805 ? 0.0f : _828, _819, mad(-0.089394398033618927001953125f, _819, mad(0.517972171306610107421875f, _813, mad(-1.53174030780792236328125f, _807, mad(2.4243786334991455078125f, _800, mad(-1.92586505413055419921875f, _799, _762))))));
                float _837 = min(_833, 1000.0f);
                float _848 = min(_835, -1.0f);
                _857 = asuint(((asuint(_833) & 2147483647u) > 2139095040u) ? min(_837, 40000.0f) : max(_837, min(max(_833, 1000.0f), 40000.0f)));
                _859 = asuint(((asuint(_835) & 2147483647u) > 2139095040u) ? min(_848, 1.0f) : max(_848, min(max(_835, -1.0f), 1.0f)));
            }
            uint _863 = min((_118 + 144u), 2147483584u) >> 2u;
            float3 _874 = asfloat(uint3(heap_ByteAddressBuffer(_119).Load<uint>((_863) * 4), heap_ByteAddressBuffer(_119).Load<uint>((_863 + 1u) * 4), heap_ByteAddressBuffer(_119).Load<uint>((_863 + 2u) * 4)));
            uint _876 = asuint(_874.x);
            float _877 = _874.y;
            float _878 = _874.z;
            uint _882 = min((_118 + 192u), 2147483584u) >> 2u;
            float2 _890 = asfloat(uint2(heap_ByteAddressBuffer(_119).Load<uint>((_882) * 4), heap_ByteAddressBuffer(_119).Load<uint>((_882 + 1u) * 4)));
            uint _894 = asuint(_890.y);
            if (all(gl_WorkGroupID.xy == 0u))
            {
                nort_camera(_894, asuint(_890.x) != 0u);
            }
            float _895 = asfloat(_857);
            float _896 = min(_895, 2500.0f);
            float _905 = log2(((_857 & 2147483647u) > 2139095040u) ? min(_896, 40000.0f) : max(_896, min(max(_895, 2500.0f), 40000.0f)));
            uint _915 = asuint(asfloat(table_lists.Load<uint>((min((((_145 + 160u) >> 5u) << 2u), 2147483584u) >> 2u) * 4)));
            bool _917 = (_915 >> 31u) != 0u;
            uint _920 = min((_917 ? 606783u : _915), 999999u);
            uint _931 = _917 ? (_915 << 4u) : asuint(asfloat(view_shifts.Load<uint>((min((min(_915, 2097151u) << 2u), 2147483584u) >> 2u) * 4)));
            uint _932 = 1200u + _931;
            uint _941 = asuint(asfloat(heap_ByteAddressBuffer(_920).Load<uint>((min(((_932 < _931) ? 1200u : _932), 2147483584u) >> 2u) * 4)));
            uint _942 = 1204u + _931;
            uint _951 = asuint(asfloat(heap_ByteAddressBuffer(_920).Load<uint>((min(((_942 < _931) ? 1204u : _942), 2147483584u) >> 2u) * 4)));
            uint _952 = 1208u + _931;
            uint _961 = asuint(asfloat(heap_ByteAddressBuffer(_920).Load<uint>((min(((_952 < _931) ? 1208u : _952), 2147483584u) >> 2u) * 4)));
            uint _971 = min(asuint(asfloat(table_lists.Load<uint>((min((((_88 + 32u) >> 5u) << 2u), 2147483584u) >> 2u) * 4))), 999999u);
            float4 _974 = heap_Texture2D_float4(_971).Load(int3(uint2(1u, 0u), 0u));
            float _976 = _974.x;
            precise float _980 = 0.693147182464599609375f * _905;
            float _983 = (_905 == 0.0f) ? 0.0f : _980;
            uint _984 = asuint(_983);
            bool _985 = _876 == 0u;
            bool _986 = _876 != 0u;
            float _987 = min(_976, 2500.0f);
            float _996 = log2(((asuint(_976) & 2147483647u) > 2139095040u) ? min(_987, 40000.0f) : max(_987, min(max(_976, 2500.0f), 40000.0f)));
            precise float _997 = (-0.0f) - _877;
            float _998 = asfloat(_986 ? _859 : asuint(_974.y));
            float _999 = mad(_878, _997, _998);
            uint _1000 = asuint(_999);
            float _1001 = asfloat(_859);
            precise float _1010 = 0.693147182464599609375f * _996;
            float _1015 = asfloat(_985 ? asuint((_996 == 0.0f) ? 0.0f : _1010) : _984);
            float _1016 = mad(_878, _877, _1015);
            float _1018 = mad(_878, _997, _1015);
            uint _1019 = asuint(_1018);
            uint _1022 = _984 | asuint(_1016);
            float _1037 = mad(_878, _877, _998);
            float _1040 = asfloat((_1015 < _983) ? asuint(((_1022 & 2147483647u) == 0u) ? asfloat(_1022) : min(_983, _1016)) : asuint((((_984 | _1019) & 2147483647u) == 0u) ? asfloat(_984 & _1019) : max(_983, _1018)));
            precise float _1041 = 1.44269502162933349609375f * _1040;
            uint _1046 = _859 | asuint(_1037);
            precise float _1054 = _877 * _878;
            float _1058 = ((_877 == 0.0f) || (_878 == 0.0f)) ? 0.0f : _1054;
            uint _1068 = min(asuint(asfloat(table_lists.Load<uint>((min((((_88 + 64u) >> 5u) << 2u), 2147483584u) >> 2u) * 4))), 999999u);
            heap_RWTexture2D_float4(_1068)[uint2(0u, 0u)] = float4(_593, _598, _603, _530);
            heap_RWTexture2D_float4(_1068)[uint2(1u, 0u)] = float4(exp2((_1040 == 0.0f) ? 0.0f : _1041), asfloat((_998 < _1001) ? asuint(((_1046 & 2147483647u) == 0u) ? asfloat(_1046) : min(_1001, _1037)) : asuint((((_859 | _1000) & 2147483647u) == 0u) ? asfloat(_859 & _1000) : max(_1001, _999))), _1015, _998);
            uint _1079;
            _1079 = 0u;
            bool _2294;
            uint _1077 = 0u;
            uint _1081 = _961;
            uint _1083 = _951;
            uint _1085 = _941;
            float _1087;
            float _1090;
            float _1093;
            uint _1096;
            uint _1097;
            uint _1098;
            bool _1100;
            for (;;)
            {
                _1087 = asfloat(_1085);
                _1090 = asfloat(_1083);
                _1093 = asfloat(_1081);
                _1096 = 2147483647u & _1085;
                _1097 = 2147483647u & _1083;
                _1098 = 2147483647u & _1081;
                _1100 = (abs(_1093) <= 1.0f) && ((abs(_1090) <= 1.0f) && (abs(_1087) <= 1.0f));
                uint _1114;
                if (_1100)
                {
                    _1114 = 0u;
                }
                else
                {
                    uint _1101 = 1836u + _931;
                    _1114 = ((asuint(asfloat(heap_ByteAddressBuffer(_920).Load<uint>((min(((_1101 < _931) ? 1836u : _1101), 2147483584u) >> 2u) * 4))) + 4294967295u) > _1079) ? 4294967295u : 0u;
                }
                if (4294967295u == _1114)
                {
                    uint _1080 = 1u + _1079;
                    uint _2201 = WaveReadLaneFirst(1200u + (_1080 << 4u));
                    uint _2202 = _2201 + _931;
                    uint _2210 = _2201 + 4u;
                    uint _2211 = _2210 + _931;
                    uint _2219 = _2201 + 8u;
                    uint _2220 = _2219 + _931;
                    uint _1078 = _1077 + 1u;
                    if (_1078 < 4096u)
                    {
                        _1077 = _1078;
                        _1079 = _1080;
                        _1081 = asuint(asfloat(heap_ByteAddressBuffer(_920).Load<uint>((min(((_2220 < _931) ? _2219 : _2220), 2147483584u) >> 2u) * 4)));
                        _1083 = asuint(asfloat(heap_ByteAddressBuffer(_920).Load<uint>((min(((_2211 < _931) ? _2210 : _2211), 2147483584u) >> 2u) * 4)));
                        _1085 = asuint(asfloat(heap_ByteAddressBuffer(_920).Load<uint>((min(((_2202 < _931) ? _2201 : _2202), 2147483584u) >> 2u) * 4)));
                        continue;
                    }
                    else
                    {
                        _2294 = false;
                        break;
                    }
                }
                else
                {
                    _2294 = true;
                    break;
                }
            }
            if (_2294)
            {
                uint _1116 = 1836u + _931;
                float _1135 = (((_1096 | _1097) & 2147483647u) == 0u) ? asfloat(_1096 & _1097) : max(asfloat(_1096), asfloat(_1097));
                uint _1137 = asuint(_1135);
                uint _1146 = WaveReadLaneFirst(uint(float(_1079)));
                float _1147 = float(int(asuint(_890.x)));
                float _1151 = asfloat((_1146 == (asuint(asfloat(heap_ByteAddressBuffer(_920).Load<uint>((min(((_1116 < _931) ? 1836u : _1116), 2147483584u) >> 2u) * 4))) + 4294967295u)) ? asuint((((_1137 | _1098) & 2147483647u) == 0u) ? asfloat(_1137 & _1098) : max(_1135, asfloat(_1098))) : 0u);
                uint _1768;
                uint _1769;
                uint _1770;
                uint _1771;
                if (1.0f <= _1151)
                {
                    _1768 = 0u;
                    _1769 = 0u;
                    _1770 = 0u;
                    _1771 = 0u;
                }
                else
                {
                    uint _1153 = 1032u + _931;
                    uint _1161 = asuint(asfloat(heap_ByteAddressBuffer(_920).Load<uint>((min(((_1153 < _931) ? 1032u : _1153), 2147483584u) >> 2u) * 4)));
                    uint _1162 = 1036u + _931;
                    uint _1171 = asuint(asfloat(heap_ByteAddressBuffer(_920).Load<uint>((min(((_1162 < _931) ? 1036u : _1162), 2147483584u) >> 2u) * 4)));
                    uint _1176 = _1146 << 4u;
                    precise float _1177 = 1.0f - _1147;
                    uint _1178 = _1176 + 1040u;
                    bool _1182 = _894 == 8191u;
                    uint _1184 = reversebits(1u);
                    bool _1185 = _894 == 8190u;
                    float _1187 = float(_1161);
                    float _1188 = float(_1171);
                    uint _1190 = (_1176 + 1120u) + 12u;
                    float _1192 = mad(_1187, mad(_1090, 0.5f, 0.5f), -0.5f);
                    float _1194 = mad(_1188, mad(_1093, 0.5f, 0.5f), -0.5f);
                    float _1195 = mad(_1187, mad(_1087, 0.5f, 0.5f), -0.5f);
                    uint _1196 = ((_1161 * _1146) * _1161) * _1171;
                    float _1197 = frac(_1192);
                    float _1199 = (_1197 >= 1.0f) ? 0.999999940395355224609375f : _1197;
                    uint _1201 = asuint(_1199);
                    float _1202 = frac(_1194);
                    float _1204 = (_1202 >= 1.0f) ? 0.999999940395355224609375f : _1202;
                    uint _1205 = asuint(_1204);
                    float _1206 = frac(_1195);
                    float _1208 = (_1206 >= 1.0f) ? 0.999999940395355224609375f : _1206;
                    uint _1209 = asuint(_1208);
                    precise float _1213 = 1.0f - _1199;
                    uint _1214 = asuint(_1213);
                    precise float _1215 = 1.0f - _1208;
                    uint _1216 = asuint(_1215);
                    precise float _1220 = 1.0f - _1204;
                    uint _1221 = asuint(_1220);
                    uint _1222 = WaveReadLaneFirst(uint(int(floor(_1194))));
                    uint _1223 = WaveReadLaneFirst(uint(int(floor(_1192))));
                    uint _1224 = WaveReadLaneFirst(uint(int(floor(_1195))));
                    uint _1228;
                    uint _1230;
                    uint _1232;
                    uint _1234;
                    uint _1225 = 0u;
                    uint _1227 = 0u;
                    uint _1229 = 0u;
                    uint _1231 = 0u;
                    uint _1233 = 0u;
                    bool _1236;
                    bool _1238;
                    bool _1241;
                    uint _1242;
                    uint _1243;
                    uint _1244;
                    bool _1247;
                    for (;;)
                    {
                        uint _1235 = _1225 >> 2u;
                        _1236 = _1235 != 0u;
                        uint _1237 = _1225 & 1u;
                        _1238 = _1237 != 0u;
                        uint _1240 = (_1225 >> 1u) & 1u;
                        _1241 = _1240 != 0u;
                        _1242 = _1235 + _1224;
                        _1243 = _1237 + _1222;
                        _1244 = _1240 + _1223;
                        _1247 = int((_1243 | _1242) | _1244) < int(0u);
                        if (_1247)
                        {
                            _1228 = _1227;
                            _1230 = _1229;
                            _1232 = _1231;
                            _1234 = _1233;
                        }
                        else
                        {
                            uint _1248 = 1420u + _931;
                            uint _1257 = asuint(asfloat(heap_ByteAddressBuffer(_920).Load<uint>((min(((_1248 < _931) ? 1420u : _1248), 2147483584u) >> 2u) * 4)));
                            uint _1258 = 1424u + _931;
                            uint _2297;
                            uint _2298;
                            uint _2299;
                            uint _2300;
                            if ((int(asuint(asfloat(heap_ByteAddressBuffer(_920).Load<uint>((min(((_1258 < _931) ? 1424u : _1258), 2147483584u) >> 2u) * 4)))) <= int(_1243)) || ((int(_1257) <= int(_1244)) || (int(_1257) <= int(_1242))))
                            {
                                _2297 = _1227;
                                _2298 = _1229;
                                _2299 = _1231;
                                _2300 = _1233;
                            }
                            else
                            {
                                uint _1298 = WaveReadLaneFirst(asuint(heap_Buffer_float4(min(asuint(asfloat(table_lists.Load<uint>((min((((_145 + 288u) >> 5u) << 2u), 2147483584u) >> 2u) * 4))), 999999u)).Load(min(((((_1171 * _1244) + _1243) + ((_1171 * _1242) * _1161)) + _1196), 134217727u)).x));
                                uint _1299 = _1298 >> 29u;
                                uint _1726;
                                uint _1727;
                                uint _1728;
                                uint _1729;
                                if (((1u & _1299) == 1u) || (_1298 == 4294967295u))
                                {
                                    _1726 = 0u;
                                    _1727 = 0u;
                                    _1728 = 0u;
                                    _1729 = 0u;
                                }
                                else
                                {
                                    uint _1306 = _1178 + _931;
                                    uint _1314 = _1178 + 4u;
                                    uint _1315 = _1314 + _931;
                                    uint _1323 = _1178 + 8u;
                                    uint _1324 = _1323 + _931;
                                    uint _1332 = _1178 + 12u;
                                    uint _1333 = _1332 + _931;
                                    float _1340 = asfloat(heap_ByteAddressBuffer(_920).Load<uint>((min(((_1333 < _931) ? _1332 : _1333), 2147483584u) >> 2u) * 4));
                                    precise float _1341 = 1.0f / _1187;
                                    precise float _1344 = 0.5f + float(_1244);
                                    uint _1345 = _1190 + _931;
                                    precise float _1353 = 1.0f / _1188;
                                    precise float _1354 = 0.5f + float(_1242);
                                    precise float _1358 = _1344 * _1341;
                                    bool _1360 = _1341 == 0.0f;
                                    precise float _1363 = _1354 * _1341;
                                    precise float _1367 = 0.5f + float(_1243);
                                    precise float _1371 = _1367 * _1353;
                                    float _1376 = mad(_1340, mad(((_1344 == 0.0f) || _1360) ? 0.0f : _1358, 2.0f, -1.0f), asfloat(heap_ByteAddressBuffer(_920).Load<uint>((min(((_1315 < _931) ? _1314 : _1315), 2147483584u) >> 2u) * 4)));
                                    float _1377 = mad(_1340, mad(((_1354 == 0.0f) || _1360) ? 0.0f : _1363, 2.0f, -1.0f), asfloat(heap_ByteAddressBuffer(_920).Load<uint>((min(((_1306 < _931) ? _1178 : _1306), 2147483584u) >> 2u) * 4)));
                                    precise float _1384 = _1376 * _1376;
                                    float _1385 = mad(asfloat(heap_ByteAddressBuffer(_920).Load<uint>((min(((_1345 < _931) ? _1190 : _1345), 2147483584u) >> 2u) * 4)), mad(((_1367 == 0.0f) || (_1353 == 0.0f)) ? 0.0f : _1371, 2.0f, -1.0f), asfloat(heap_ByteAddressBuffer(_920).Load<uint>((min(((_1324 < _931) ? _1323 : _1324), 2147483584u) >> 2u) * 4)));
                                    uint _1386 = 1360u + _931;
                                    float _1394 = asfloat(heap_ByteAddressBuffer(_920).Load<uint>((min(((_1386 < _931) ? 1360u : _1386), 2147483584u) >> 2u) * 4));
                                    uint _1395 = 1364u + _931;
                                    float _1403 = asfloat(heap_ByteAddressBuffer(_920).Load<uint>((min(((_1395 < _931) ? 1364u : _1395), 2147483584u) >> 2u) * 4));
                                    uint _1404 = 1416u + _931;
                                    uint _1413 = asuint(asfloat(heap_ByteAddressBuffer(_920).Load<uint>((min(((_1404 < _931) ? 1416u : _1404), 2147483584u) >> 2u) * 4)));
                                    float _1415 = mad(_1385, _1385, mad(_1377, _1377, _1384));
                                    float _1416 = rsqrt(_1415);
                                    float _1417 = sqrt(_1415);
                                    precise float _1418 = (-0.0f) - _1416;
                                    precise float _1419 = _1377 * _1418;
                                    bool _1421 = _1418 == 0.0f;
                                    precise float _1425 = _1376 * _1418;
                                    precise float _1430 = _1385 * _1416;
                                    float _1434 = ((_1385 == 0.0f) || (_1416 == 0.0f)) ? 0.0f : _1430;
                                    uint _1435 = WaveReadLaneFirst(asuint(((_1377 == 0.0f) || _1421) ? 0.0f : _1419));
                                    uint _1436 = WaveReadLaneFirst(asuint(((_1376 == 0.0f) || _1421) ? 0.0f : _1425));
                                    precise float _1438 = 1.0f - abs(_1434);
                                    float _1440 = abs(asfloat(_1435));
                                    float _1442 = abs(asfloat(_1436));
                                    uint _1444 = asuint(_1440);
                                    uint _1445 = asuint(_1442);
                                    uint _1446 = _1444 | _1445;
                                    bool _1448 = (_1446 & 2147483647u) == 0u;
                                    float _1454 = _1448 ? asfloat(_1446) : min(_1440, _1442);
                                    uint _1456 = ((_1299 & 4u) == 0u) ? ((_1298 >> 17u) & 4095u) : 8189u;
                                    precise float _1459 = 5.4210108624275221700372640043497e-20f + (_1448 ? asfloat(_1444 & _1445) : max(_1440, _1442));
                                    precise float _1462 = 1.0f / _1459;
                                    precise float _1463 = _1454 * _1462;
                                    float _1467 = ((_1454 == 0.0f) || (_1462 == 0.0f)) ? 0.0f : _1463;
                                    float _1477 = mad(mad(mad(mad(mad(-0.0251390971243381500244140625f, _1467, 0.0419038832187652587890625f), _1467, 0.08817707002162933349609375f), _1467, -0.2473337352275848388671875f), _1467, 0.006157201714813709259033203125f), _1467, 0.63622653484344482421875f);
                                    precise float _1479 = (-0.0f) - _1477;
                                    float _1486 = sqrt(_1438);
                                    bool _1488 = (-0.0f) < _1434;
                                    float _1489 = asfloat((_1440 < _1442) ? asuint(mad(_1479, _1467, 0.9999959468841552734375f)) : asuint(mad(_1477, _1467, 4.0675854506844189018011093139648e-06f)));
                                    precise float _1490 = (-0.0f) - _1489;
                                    float _1491 = mad(_1486, _1490, _1486);
                                    precise float _1495 = _1489 * _1486;
                                    precise float _1501 = 1.0f - _1491;
                                    float _1506 = float(_1413);
                                    uint _1507 = WaveReadLaneFirst(_1488 ? asuint(_1501) : asuint(((_1489 == 0.0f) || (_1486 == 0.0f)) ? 0.0f : _1495));
                                    uint _1512 = _1413 + 2u;
                                    float _1521 = mad(asfloat(WaveReadLaneFirst(_1488 ? asuint(mad(_1490, _1486, 1.0f)) : asuint(_1491)) ^ (_1435 & _1184)), 0.5f, 0.5f);
                                    float _1524 = mad(asfloat(_1507 ^ (_1436 & _1184)), 0.5f, 0.5f);
                                    uint _1526 = (_1298 & 131071u) * 56u;
                                    float _1528 = mad(_1521, _1506, float((_1512 * (_1298 & 127u)) + 1u));
                                    uint _1537 = asuint(asfloat(table_lists.Load<uint>((min((((_145 + 96u) >> 5u) << 2u), 2147483584u) >> 2u) * 4)));
                                    bool _1539 = (_1537 >> 31u) != 0u;
                                    uint _1542 = min((_1539 ? 606783u : _1537), 999999u);
                                    uint _1553 = _1539 ? (_1537 << 4u) : asuint(asfloat(view_shifts.Load<uint>((min((min(_1537, 2097151u) << 2u), 2147483584u) >> 2u) * 4)));
                                    uint _1554 = _1526 + _1553;
                                    uint _1562 = asuint(asfloat(heap_ByteAddressBuffer(_1542).Load<uint>((min(((_1554 < _1553) ? _1526 : _1554), 2147483584u) >> 2u) * 4)));
                                    uint _1563 = _1526 + 4u;
                                    uint _1564 = _1563 + _1553;
                                    float _1573 = mad(_1524, _1506, float((_1512 * ((_1298 >> 7u) & 1023u)) + 1u));
                                    precise float _1574 = _1394 * _1528;
                                    precise float _1579 = _1403 * _1573;
                                    float4 _1601 = heap_Texture2D_float4(min(asuint(asfloat(table_lists.Load<uint>((min((((_145 + 320u) >> 5u) << 2u), 2147483584u) >> 2u) * 4))), 999999u)).GatherRed(_38, float2(((_1394 == 0.0f) || (_1528 == 0.0f)) ? 0.0f : _1574, ((_1403 == 0.0f) || (_1573 == 0.0f)) ? 0.0f : _1579));
                                    float _1602 = _1601.x;
                                    float _1604 = _1601.y;
                                    float _1606 = _1601.z;
                                    float _1608 = _1601.w;
                                    float _1635 = frac(mad(_1521, _1506, -0.5f));
                                    float _1637 = (_1635 >= 1.0f) ? 0.999999940395355224609375f : _1635;
                                    float _1640 = asfloat(((((asuint(_1602) & 2147483647u) == 0u) ? 0.0f : max(0.0f, _1602)) >= _1417) ? 1065353216u : 0u);
                                    precise float _1641 = asfloat(((((asuint(_1604) & 2147483647u) == 0u) ? 0.0f : max(0.0f, _1604)) >= _1417) ? 1065353216u : 0u) - _1640;
                                    float _1645 = mad(spvUnpackHalf2x16(_1562 >> 16u).x, 0.886227548122406005859375f, 0.0f);
                                    float _1648 = asfloat(((((asuint(_1608) & 2147483647u) == 0u) ? 0.0f : max(0.0f, _1608)) >= _1417) ? 1065353216u : 0u);
                                    precise float _1649 = asfloat(((((asuint(_1606) & 2147483647u) == 0u) ? 0.0f : max(0.0f, _1606)) >= _1417) ? 1065353216u : 0u) - _1648;
                                    float _1651 = mad(_1649, _1637, _1648);
                                    float _1652 = frac(mad(_1524, _1506, -0.5f));
                                    float _1657 = mad(spvUnpackHalf2x16(_1562).x, 0.886227548122406005859375f, 0.0f);
                                    float _1660 = mad(spvUnpackHalf2x16(asuint(asfloat(heap_ByteAddressBuffer(_1542).Load<uint>((min(((_1564 < _1553) ? _1563 : _1564), 2147483584u) >> 2u) * 4)))).x, 0.886227548122406005859375f, 0.0f);
                                    precise float _1661 = mad(_1637, _1641, _1640) - _1651;
                                    precise float _1662 = _588 * _1657;
                                    bool _1663 = _588 == 0.0f;
                                    float _1668 = mad(_1661, (_1652 >= 1.0f) ? 0.999999940395355224609375f : _1652, _1651);
                                    precise float _1670 = _588 * _1660;
                                    precise float _1675 = _588 * _1645;
                                    float _1683 = ((asuint(_1668) & 2147483647u) == 0u) ? 0.0f : max(0.0f, _1668);
                                    uint _1710;
                                    if (_1182)
                                    {
                                        uint _2301;
                                        if ((8189u == _1456) || (_1456 == 0u))
                                        {
                                            precise float _1704 = _1683 * _1177;
                                            _2301 = asuint(((_1683 == 0.0f) || (_1177 == 0.0f)) ? 0.0f : _1704);
                                        }
                                        else
                                        {
                                            precise float _1698 = _1683 * _1147;
                                            _2301 = asuint(((_1683 == 0.0f) || (_1147 == 0.0f)) ? 0.0f : _1698);
                                        }
                                        _1710 = _2301;
                                    }
                                    else
                                    {
                                        float _1687 = asfloat((_894 == _1456) ? 1065353216u : 0u);
                                        precise float _1688 = _1687 * _1683;
                                        _1710 = _1185 ? asuint(_1683) : asuint(((_1687 == 0.0f) || (_1683 == 0.0f)) ? 0.0f : _1688);
                                    }
                                    float _1711 = asfloat(_1710);
                                    precise float _1712 = _1711 * _1711;
                                    precise float _1715 = 24.9999980926513671875f * _1712;
                                    float _1718 = (_1712 == 0.0f) ? 0.0f : _1715;
                                    precise float _1719 = _1718 * _1711;
                                    _1726 = asuint((_1663 || (_1660 == 0.0f)) ? 0.0f : _1670);
                                    _1727 = asuint((_1663 || (_1645 == 0.0f)) ? 0.0f : _1675);
                                    _1728 = asuint((_1663 || (_1657 == 0.0f)) ? 0.0f : _1662);
                                    _1729 = (0.20000000298023223876953125f > _1711) ? asuint(((_1718 == 0.0f) || (_1711 == 0.0f)) ? 0.0f : _1719) : _1710;
                                }
                                float _1732 = asfloat(_1238 ? _1205 : _1221);
                                float _1733 = asfloat(_1236 ? _1209 : _1216);
                                precise float _1734 = _1732 * _1733;
                                float _1738 = ((_1732 == 0.0f) || (_1733 == 0.0f)) ? 0.0f : _1734;
                                float _1740 = asfloat(_1241 ? _1201 : _1214);
                                precise float _1741 = _1738 * _1740;
                                float _1745 = ((_1738 == 0.0f) || (_1740 == 0.0f)) ? 0.0f : _1741;
                                float _1746 = asfloat(_1729);
                                precise float _1747 = _1745 * _1746;
                                float _1751 = ((_1745 == 0.0f) || (_1746 == 0.0f)) ? 0.0f : _1747;
                                _2297 = asuint(mad(_1751, asfloat(_1728), asfloat(_1227)));
                                _2298 = asuint(mad(_1751, asfloat(_1727), asfloat(_1229)));
                                _2299 = asuint(mad(_1751, asfloat(_1726), asfloat(_1231)));
                                _2300 = asuint(mad(_1745, _1746, asfloat(_1233)));
                            }
                            _1228 = _2297;
                            _1230 = _2298;
                            _1232 = _2299;
                            _1234 = _2300;
                        }
                        uint _1226 = _1225 + 1u;
                        if (_1226 == 8u)
                        {
                            break;
                        }
                        else
                        {
                            _1225 = _1226;
                            _1227 = _1228;
                            _1229 = _1230;
                            _1231 = _1232;
                            _1233 = _1234;
                            continue;
                        }
                    }
                    _1768 = _1228;
                    _1769 = _1230;
                    _1770 = _1232;
                    _1771 = _1234;
                }
                float _1772 = asfloat(_1771);
                uint _1794;
                uint _1795;
                uint _1796;
                if (0.0f >= _1772)
                {
                    _1794 = _1768;
                    _1795 = _1769;
                    _1796 = _1770;
                }
                else
                {
                    precise float _1774 = 1.0f / _1772;
                    float _1775 = asfloat(_1768);
                    precise float _1776 = _1774 * _1775;
                    bool _1777 = _1774 == 0.0f;
                    float _1782 = asfloat(_1769);
                    precise float _1783 = _1774 * _1782;
                    float _1788 = asfloat(_1770);
                    precise float _1789 = _1774 * _1788;
                    _1794 = asuint((_1777 || (_1775 == 0.0f)) ? 0.0f : _1776);
                    _1795 = asuint((_1777 || (_1782 == 0.0f)) ? 0.0f : _1783);
                    _1796 = asuint((_1777 || (_1788 == 0.0f)) ? 0.0f : _1789);
                }
                precise float _1797 = (-0.949999988079071044921875f) + _1151;
                precise float _1800 = 19.999996185302734375f * _1797;
                float _1804 = clamp((_1797 == 0.0f) ? 0.0f : _1800, 0.0f, 1.0f);
                uint _1881;
                uint _1882;
                uint _1883;
                if ((_894 != 0u) || ((!(0.0f < _1804)) || (!(1.0f > _1147))))
                {
                    _1881 = _1794;
                    _1882 = _1795;
                    _1883 = _1796;
                }
                else
                {
                    uint _1809 = 1996u + _931;
                    uint _1818 = 2000u + _931;
                    precise float _1827 = 1.0f - _1147;
                    precise float _1828 = 0.886227548122406005859375f * _1827;
                    float _1830 = (_1827 == 0.0f) ? 0.0f : _1828;
                    float4 _1848 = heap_Texture2DArray_float4(min(asuint(asfloat(table_lists.Load<uint>((min((((_145 + 448u) >> 5u) << 2u), 2147483584u) >> 2u) * 4))), 999999u)).SampleLevel(_39, float3(asfloat(heap_ByteAddressBuffer(_920).Load<uint>((min(((_1809 < _931) ? 1996u : _1809), 2147483584u) >> 2u) * 4)), asfloat(heap_ByteAddressBuffer(_920).Load<uint>((min(((_1818 < _931) ? 2000u : _1818), 2147483584u) >> 2u) * 4)), 0.0f), 0.0f);
                    float _1850 = _1848.x;
                    float _1851 = _1848.y;
                    float _1852 = _1848.z;
                    precise float _1853 = _1830 * _1850;
                    bool _1854 = _1830 == 0.0f;
                    float _1858 = asfloat(_1794);
                    precise float _1859 = (-0.0f) - _1858;
                    precise float _1863 = _1830 * _1851;
                    precise float _1867 = _1830 * _1852;
                    float _1871 = asfloat(_1795);
                    precise float _1872 = (-0.0f) - _1871;
                    float _1874 = asfloat(_1796);
                    precise float _1875 = (-0.0f) - _1874;
                    _1881 = asuint(mad(mad((_1854 || (_1850 == 0.0f)) ? 0.0f : _1853, _588, _1859), _1804, _1858));
                    _1882 = asuint(mad(mad((_1854 || (_1851 == 0.0f)) ? 0.0f : _1863, _588, _1872), _1804, _1871));
                    _1883 = asuint(mad(mad((_1854 || (_1852 == 0.0f)) ? 0.0f : _1867, _588, _1875), _1804, _1874));
                }
                float _1884 = asfloat(_1882);
                precise float _1885 = 0.3183098733425140380859375f * _1884;
                float _1888 = (_1884 == 0.0f) ? 0.0f : _1885;
                uint _1889 = asuint(_1888);
                float _1890 = asfloat(_1883);
                precise float _1891 = 0.3183098733425140380859375f * _1890;
                float _1893 = (_1890 == 0.0f) ? 0.0f : _1891;
                uint _1894 = asuint(_1893);
                float _1895 = asfloat(_1881);
                precise float _1896 = 0.3183098733425140380859375f * _1895;
                float _1898 = (_1895 == 0.0f) ? 0.0f : _1896;
                uint _1899 = asuint(_1898);
                float _1906 = (((_1899 | _1889) & 2147483647u) == 0u) ? asfloat(_1899 & _1889) : max(_1898, _1888);
                uint _1908 = asuint(_1906);
                float _1914 = (((_1908 | _1894) & 2147483647u) == 0u) ? asfloat(_1908 & _1894) : max(_1906, _1893);
                uint _2107;
                uint _2108;
                if (9.9999999747524270787835121154785e-07f > _1914)
                {
                    _2107 = 1170939904u;
                    _2108 = 0u;
                }
                else
                {
                    precise float _1916 = 1.0f / _1914;
                    precise float _1917 = _1898 * _1916;
                    bool _1919 = _1916 == 0.0f;
                    float _1921 = ((_1898 == 0.0f) || _1919) ? 0.0f : _1917;
                    precise float _1922 = _1888 * _1916;
                    float _1925 = ((_1888 == 0.0f) || _1919) ? 0.0f : _1922;
                    precise float _1926 = _1893 * _1916;
                    float _1929 = ((_1893 == 0.0f) || _1919) ? 0.0f : _1926;
                    precise float _1930 = 0.41245639324188232421875f * _1921;
                    bool _1931 = _1921 == 0.0f;
                    precise float _1933 = 0.21267290413379669189453125f * _1921;
                    precise float _1935 = 0.01933390088379383087158203125f * _1921;
                    float _1940 = mad(0.180437505245208740234375f, _1929, mad(0.3575761020183563232421875f, _1925, _1931 ? 0.0f : _1930));
                    float _1941 = mad(0.072175003588199615478515625f, _1929, mad(0.715152204036712646484375f, _1925, _1931 ? 0.0f : _1933));
                    precise float _1943 = _1941 + _1940;
                    precise float _1944 = _1943 + mad(0.950304090976715087890625f, _1929, mad(0.119191996753215789794921875f, _1925, _1931 ? 0.0f : _1935));
                    uint _1996;
                    uint _1997;
                    if (0.0f >= _1944)
                    {
                        uint _1960 = ((4884u + 36u) - 4884u) >> 2u;
                        uint _1967 = ((4884u + 40u) - 4884u) >> 2u;
                        uint _1974 = ((4884u + 44u) - 4884u) >> 2u;
                        float _1979 = asfloat(_65[(_1967 > 74u) ? 74u : _1967]);
                        float _1980 = asfloat(_65[(_1960 > 74u) ? 74u : _1960]);
                        precise float _1981 = _1979 + _1980;
                        precise float _1983 = asfloat(_65[(_1974 > 74u) ? 74u : _1974]) + _1981;
                        precise float _1984 = 1.0f / _1983;
                        precise float _1985 = _1980 * _1984;
                        bool _1987 = _1984 == 0.0f;
                        precise float _1991 = _1979 * _1984;
                        _1996 = asuint(((_1980 == 0.0f) || _1987) ? 0.0f : _1985);
                        _1997 = asuint(((_1979 == 0.0f) || _1987) ? 0.0f : _1991);
                    }
                    else
                    {
                        precise float _1946 = 1.0f / _1944;
                        precise float _1947 = _1940 * _1946;
                        bool _1949 = _1946 == 0.0f;
                        precise float _1953 = _1941 * _1946;
                        _1996 = asuint(((_1940 == 0.0f) || _1949) ? 0.0f : _1947);
                        _1997 = asuint(((_1941 == 0.0f) || _1949) ? 0.0f : _1953);
                    }
                    float _1998 = asfloat(_1996);
                    precise float _1999 = (-2.0f) * _1998;
                    precise float _2000 = _1999 + 3.0f;
                    float _2001 = asfloat(_1997);
                    precise float _2002 = 9.0f * _2001;
                    precise float _2005 = 4.0f * _1998;
                    precise float _2008 = (-0.3319999873638153076171875f) + _1998;
                    precise float _2010 = 0.18580000102519989013671875f - _2001;
                    precise float _2011 = 1.0f / mad(12.0f, _2001, _2000);
                    precise float _2012 = 1.0f / _2010;
                    float _2013 = mad((_2001 == 0.0f) ? 0.0f : _2002, _2011, -0.23999999463558197021484375f);
                    float _2014 = mad((_1998 == 0.0f) ? 0.0f : _2005, _2011, -0.291999995708465576171875f);
                    precise float _2015 = _2013 * _2013;
                    precise float _2016 = _2008 * _2012;
                    float _2020 = ((_2008 == 0.0f) || (_2012 == 0.0f)) ? 0.0f : _2016;
                    precise float _2022 = _2020 * _2020;
                    float _2023 = sqrt(mad(_2014, _2014, _2015));
                    uint _2024 = asuint(_2023);
                    float _2031 = (((897988541u | _2024) & 2147483647u) == 0u) ? asfloat(897988541u & _2024) : max(9.9999999747524270787835121154785e-07f, _2023);
                    precise float _2032 = 1.0f / _2031;
                    precise float _2033 = 0.471105992794036865234375f + _2031;
                    precise float _2034 = _2014 * _2032;
                    float _2038 = ((_2014 == 0.0f) || (_2032 == 0.0f)) ? 0.0f : _2034;
                    float _2040 = min(_2038, -1.0f);
                    float _2047 = ((asuint(_2038) & 2147483647u) > 2139095040u) ? min(_2040, 1.0f) : max(_2040, min(max(_2038, -1.0f), 1.0f));
                    float _2048 = abs(_2047);
                    precise float _2050 = 1.0f - _2048;
                    float _2053 = sqrt(_2050);
                    float _2054 = mad(_2048, mad(_2048, mad(_2048, -0.0187292993068695068359375f, 0.074261002242565155029296875f), -0.212114393711090087890625f), 1.570728778839111328125f);
                    precise float _2055 = _2053 * _2054;
                    precise float _2057 = (-0.0f) - _2053;
                    float _2061 = asfloat((!(0.0f <= _2047)) ? asuint(mad(_2057, _2054, 3.1415927410125732421875f)) : asuint(_2055));
                    precise float _2062 = _2061 * _2061;
                    precise float _2064 = _2062 * _2061;
                    bool _2066 = _2061 == 0.0f;
                    float _2068 = ((_2062 == 0.0f) || _2066) ? 0.0f : _2064;
                    precise float _2070 = _2068 * _2061;
                    float _2073 = ((_2068 == 0.0f) || _2066) ? 0.0f : _2070;
                    precise float _2075 = _2073 * _2061;
                    float _2078 = ((_2073 == 0.0f) || _2066) ? 0.0f : _2075;
                    precise float _2082 = 0.0061679300852119922637939453125f * _2061;
                    float _2085 = mad(_2022, mad(_2020, 437.0f, 3601.0f), mad(_2020, 6861.0f, 5514.31005859375f));
                    float _2087 = mad(_2066 ? 0.0f : _2082, _2078, mad(-0.089394398033618927001953125f, _2078, mad(0.517972171306610107421875f, _2073, mad(-1.53174030780792236328125f, _2068, mad(2.4243786334991455078125f, _2062, mad(-1.92586505413055419921875f, _2061, _2033))))));
                    float _2089 = min(_2085, 1000.0f);
                    float _2098 = min(_2087, -1.0f);
                    _2107 = asuint(((asuint(_2085) & 2147483647u) > 2139095040u) ? min(_2089, 40000.0f) : max(_2089, min(max(_2085, 1000.0f), 40000.0f)));
                    _2108 = asuint(((asuint(_2087) & 2147483647u) > 2139095040u) ? min(_2098, 1.0f) : max(_2098, min(max(_2087, -1.0f), 1.0f)));
                }
                float _2109 = asfloat(_2107);
                float _2110 = min(_2109, 2500.0f);
                float4 _2118 = heap_Texture2D_float4(_971).Load(int3(uint2(1u, 1u), 0u));
                float _2120 = _2118.x;
                float _2124 = log2(((_2107 & 2147483647u) > 2139095040u) ? min(_2110, 40000.0f) : max(_2110, min(max(_2109, 2500.0f), 40000.0f)));
                precise float _2125 = 0.693147182464599609375f * _2124;
                float _2127 = (_2124 == 0.0f) ? 0.0f : _2125;
                uint _2128 = asuint(_2127);
                float _2129 = min(_2120, 2500.0f);
                float _2138 = log2(((asuint(_2120) & 2147483647u) > 2139095040u) ? min(_2129, 40000.0f) : max(_2129, min(max(_2120, 2500.0f), 40000.0f)));
                precise float _2139 = 0.693147182464599609375f * _2138;
                float _2144 = asfloat(_985 ? asuint((_2138 == 0.0f) ? 0.0f : _2139) : _2128);
                precise float _2145 = _2144 + _1058;
                precise float _2147 = _2144 - _1058;
                uint _2148 = asuint(_2147);
                uint _2151 = _2128 | asuint(_2145);
                float _2166 = asfloat(_986 ? _2108 : asuint(_2118.y));
                precise float _2167 = _2166 + _1058;
                precise float _2169 = _2166 - _1058;
                uint _2170 = asuint(_2169);
                float _2171 = asfloat(_2108);
                float _2173 = asfloat((_2144 < _2127) ? asuint(((_2151 & 2147483647u) == 0u) ? asfloat(_2151) : min(_2127, _2145)) : asuint((((_2128 | _2148) & 2147483647u) == 0u) ? asfloat(_2128 & _2148) : max(_2127, _2147)));
                precise float _2174 = 1.44269502162933349609375f * _2173;
                uint _2178 = _2108 | asuint(_2167);
                heap_RWTexture2D_float4(_1068)[uint2(0u, 1u)] = float4(_1898, _1888, _1893, 0.0f);
                heap_RWTexture2D_float4(_1068)[uint2(1u, 1u)] = float4(exp2((_2173 == 0.0f) ? 0.0f : _2174), asfloat((_2166 < _2171) ? asuint(((_2178 & 2147483647u) == 0u) ? asfloat(_2178) : min(_2171, _2167)) : asuint((((_2108 | _2170) & 2147483647u) == 0u) ? asfloat(_2108 & _2170) : max(_2171, _2169))), _2144, _2166);
                return;
            }
            else
            {
                return;
            }
        }
    }
}

[numthreads(16, 16, 1)]
void main(SPIRV_Cross_Input stage_input)
{
    gl_WorkGroupID = stage_input.gl_WorkGroupID;
    gl_LocalInvocationID = stage_input.gl_LocalInvocationID;
    comp_main();
}
