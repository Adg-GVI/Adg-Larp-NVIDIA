// 6a62009bc6a4146e, compute: LightMixOutputCS_Scene_Emitters, without ray tracing (CGBJ C3NORT phone65-67,
// docs/topics/ray-tracing-off.md "Indoors", the emitters).
//
// The title's pass that writes the emitters' brightness palette: one thread per emitter record (128 bytes, its table 1
// +64; a second list at +128), 16 bytes out per record (+192, +160): its colour and a weight that the G-buffer draw of a
// screen, PS_DeferredTextured 909d7b7af414d9e0, multiplies the emissive by (.w, at the instance's word +116 & 0xffff,
// times the instance's float +124). An adaptive emitter (record +64 flag 0x100) takes as its weight base x max(floor,
// most x t(L)): the floor and most the constants' first row's z and w at table 1 +288 (0.0002 and 2.2 in both
// captures), t the title's curve of L / (1 + L x exposure) against the row's x and y (t(0) = 0), L the luma of the
// ambient light at the emitter: with record +68 = 0xFFFFFFFF from the irradiance cache's cells about it (grid table 0
// +96, their band 0 x 0.886 x word 2 of the light constants at table 0 +672, weighed by the distance atlas, x 1/pi), else
// from b957ea3d24638c72's SH of it at index +68 (table 1 +32, 56 bytes) evaluated at the emitter's normal, times the
// same word 2. The ambient's colour feeds nothing but L.
//
// Why (captures cap62off / cap62on, phone64): Jason's phone's screen is dark indoors by day with ray tracing off. Its
// colour before the light constants is 0.17 off against 51.8 on (302x); its UI texture is the same; 909d's emissive
// takes the palette's .w. Without rays a room's cells of the irradiance cache hold about no light, L is about 0 and the
// phone's weight sits at the floor (2.2 x 0.027 / 0.0002 is about 300: inferred, the palette is not in the captures).
//
// The one change (lightmix.hlsli): at both lists' luma sites L becomes nort_lm_ambient(L): with the camera in a room, at
// any hour, max(L, K x the lift), the lift the room's luma, the room's light as the room cells keep it (the camera's
// room's, else the view's rooms' mean; by night its lamps', phone67), K 1 for the cache's branch and pi for the SH's (the
// cells' light is a radiance in the units of the title's probe light before the store scale, which are those of the SH
// times word 2; the cache's branch's L is a radiance (x 1/pi), the SH's an irradiance). Never below the title's L. The
// lift is kept (phone66: the phone flickered black in c3nort65play): a frame without its own (an unknown room, no room
// light) takes the kept one for about 2 s, then it fades over about 1 s; known outdoors it fades at once; a camera's
// jump changes nothing. Nothing kept, and without LARP_COUNTS: the title's L, so everything is the
// translation's, bit for bit; 6a62 writes only the palettes (and its first group's first lane the kept lift). With ray
// tracing on this folder is not read.
//
// phone71, a second change at both lists' weight max(c.z, c.w x t): nort_lm_backlit(weight, the exposure 2^EV, 1 / the
// second row's x, the first row, the record's place + table 1 +256 +192, the list's cache flag): a screen within 3 m of
// the camera (the phone in Jason's hand, anywhere), or any while the camera is in a room (TVs), takes at least noon's
// indoor weight on its branch x noon's
// exposure / this frame's exposure: the picture shows it as at noon at any hour (the user: "it has its own backlight").
//
// Counters (LARP_COUNTS, the `.inputs` file's counts line at u252 0x1040): the records (lm_emitters), the adaptive ones
// at their luma (lm_adaptive), of them those within 3 m of the camera (lm_near), raised (lm_raised), at the floor by
// the title's L (lm_floor_before) and of them still by our final weight (lm_floor_after), of the raised those raised by the kept lift
// (lm_held), and those the backlit rule raised (lm_backlit).
//
// Made from the translation a run makes (README "How a file here is made"): the play cache's entry for it (Cache\shaders
// f7\0abaf623..., read only; VSH1, DXIL 60,744 bytes, found by its PSV0, equal to `larp translate`'s; the same code but
// for the run's heap view 606783 and its clamps to 999999 and 606782; user data 8 dwords at b0, its tables at dwords 4
// and 5; t252, t253; immediate samplers s0, s1, s2; [numthreads(32, 1, 1)], no wave size) turned into HLSL (dxil-spirv,
// then SPIRV-Cross) with its bindings restored as the translation makes them (README "Bindings" of shaders/replace):
// heap views through ResourceDescriptorHeap typed as the translation's handles (raw buffers, a typed buffer of float4,
// Texture1D, Texture2D, Texture2DArray of float4, a raw buffer written), at the slots it reads from the table lists
// (t252 space1) with the raw views' shifts (t253 space1); four of them non-uniform, as in its DXIL. Every name that is a
// number is the decompile's; those with nort_ are ours.

static uint _8807;

cbuffer _37_39 : register(b0, space0)
{
    float4 _39_m0[2] : packoffset(c0);
};

ByteAddressBuffer table_lists : register(t252, space1);
ByteAddressBuffer view_shifts : register(t253, space1);

// The views the code takes from the view heap by index, typed as the translation's handles.
ByteAddressBuffer heap_ByteAddressBuffer(uint i) { ByteAddressBuffer r = ResourceDescriptorHeap[i]; return r; }
Buffer<float4> heap_Buffer_float4(uint i) { Buffer<float4> r = ResourceDescriptorHeap[i]; return r; }
Texture1D<float4> heap_Texture1D_float4(uint i) { Texture1D<float4> r = ResourceDescriptorHeap[i]; return r; }
Texture2D<float4> heap_Texture2D_float4(uint i) { Texture2D<float4> r = ResourceDescriptorHeap[i]; return r; }
Texture2DArray<float4> heap_Texture2DArray_float4(uint i) { Texture2DArray<float4> r = ResourceDescriptorHeap[i]; return r; }
RWByteAddressBuffer heap_RWByteAddressBuffer(uint i) { RWByteAddressBuffer r = ResourceDescriptorHeap[i]; return r; }
SamplerState _42 : register(s0, space0);
SamplerState _43 : register(s1, space0);
SamplerState _44 : register(s2, space0);

#include "lightmix.hlsli"

static uint3 gl_WorkGroupID;
static uint3 gl_LocalInvocationID;
struct SPIRV_Cross_Input
{
    uint3 gl_WorkGroupID : SV_GroupID;
    uint3 gl_LocalInvocationID : SV_GroupThreadID;
};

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
    uint4 _57 = asuint(_39_m0[1u]);
    uint _63 = _57.y;
    uint _66 = ((gl_WorkGroupID.x + _57.w) << 5u) + gl_LocalInvocationID.x;
    uint _79 = asuint(asfloat(table_lists.Load<uint>((min((((_63 + 96u) >> 5u) << 2u), 2147483584u) >> 2u) * 4)));
    bool _83 = (_79 >> 31u) != 0u;
    uint _88 = min((_83 ? 606783u : _79), 999999u);
    uint _102 = _83 ? (_79 << 4u) : asuint(asfloat(view_shifts.Load<uint>((min((min(_79, 2097151u) << 2u), 2147483584u) >> 2u) * 4)));
    uint _109 = 4u + _102;
    uint _119 = _57.x;
    uint _4359;
    uint _4360;
    uint _4361;
    uint _4362;
    uint _4363;
    bool _8783;
    if (int(asuint(asfloat(heap_ByteAddressBuffer(_88).Load<uint>((min(_102, 2147483584u) >> 2u) * 4)))) > int(_66))
    {
        nort_lm_emitter();
        uint _120 = _66 * 128u;
        uint _122 = _120 + 88u;
        uint _133 = asuint(asfloat(table_lists.Load<uint>((min((((_63 + 64u) >> 5u) << 2u), 2147483584u) >> 2u) * 4)));
        bool _135 = (_133 >> 31u) != 0u;
        uint _146 = _135 ? (_133 << 4u) : asuint(asfloat(view_shifts.Load<uint>((min((min(_133, 2097151u) << 2u), 2147483584u) >> 2u) * 4)));
        uint _147 = _122 + _146;
        uint _150 = min((_135 ? 606783u : _133), 999999u);
        uint _154 = min(((_147 < _146) ? _122 : _147), 2147483584u) >> 2u;
        uint _166 = _120 + 112u;
        uint _168 = _166 + _146;
        uint _176 = asuint(asfloat(heap_ByteAddressBuffer(_150).Load<uint>((min(((_168 < _146) ? _166 : _168), 2147483584u) >> 2u) * 4)));
        uint _177 = _120 + 116u;
        uint _179 = _177 + _146;
        uint _188 = _120 + 120u;
        uint _190 = _188 + _146;
        uint _199 = _120 + _146;
        uint _203 = min(((_199 < _146) ? _120 : _199), 2147483584u) >> 2u;
        float3 _214 = asfloat(uint3(heap_ByteAddressBuffer(_150).Load<uint>((_203) * 4), heap_ByteAddressBuffer(_150).Load<uint>((_203 + 1u) * 4), heap_ByteAddressBuffer(_150).Load<uint>((_203 + 2u) * 4)));
        float _215 = _214.x;
        uint _216 = asuint(_215);
        float _217 = _214.y;
        uint _218 = asuint(_217);
        float _219 = _214.z;
        uint _220 = asuint(_219);
        uint _221 = _120 + 16u;
        uint _223 = _221 + _146;
        uint _227 = min(((_223 < _146) ? _221 : _223), 2147483584u) >> 2u;
        float3 _237 = asfloat(uint3(heap_ByteAddressBuffer(_150).Load<uint>((_227) * 4), heap_ByteAddressBuffer(_150).Load<uint>((_227 + 1u) * 4), heap_ByteAddressBuffer(_150).Load<uint>((_227 + 2u) * 4)));
        float _238 = _237.x;
        float _239 = _237.y;
        float _240 = _237.z;
        uint _241 = _120 + 32u;
        uint _243 = _241 + _146;
        uint _247 = min(((_243 < _146) ? _241 : _243), 2147483584u) >> 2u;
        float3 _257 = asfloat(uint3(heap_ByteAddressBuffer(_150).Load<uint>((_247) * 4), heap_ByteAddressBuffer(_150).Load<uint>((_247 + 1u) * 4), heap_ByteAddressBuffer(_150).Load<uint>((_247 + 2u) * 4)));
        float _258 = _257.x;
        float _259 = _257.y;
        float _260 = _257.z;
        uint _261 = _120 + 44u;
        uint _263 = _261 + _146;
        float _270 = asfloat(heap_ByteAddressBuffer(_150).Load<uint>((min(((_263 < _146) ? _261 : _263), 2147483584u) >> 2u) * 4));
        uint _271 = _120 + 64u;
        uint _272 = _271 + _146;
        uint _280 = asuint(asfloat(heap_ByteAddressBuffer(_150).Load<uint>((min(((_272 < _146) ? _271 : _272), 2147483584u) >> 2u) * 4)));
        uint _281 = _120 + 80u;
        uint _283 = _281 + _146;
        uint _287 = min(((_283 < _146) ? _281 : _283), 2147483584u) >> 2u;
        precise float _313 = (-1.0f) + heap_Texture2D_float4(NonUniformResourceIndex(min(min(((asuint(asfloat(heap_ByteAddressBuffer(_150).Load<uint>((min(((_190 < _146) ? _188 : _190), 2147483584u) >> 2u) * 4))) << 5u) >> 5u), 606782u), 999999u))).SampleLevel(_42, float2(asfloat(uint2(heap_ByteAddressBuffer(_150).Load<uint>((_154) * 4), heap_ByteAddressBuffer(_150).Load<uint>((_154 + 1u) * 4)))), 0.0f).x;
        uint _324 = asuint(asfloat(table_lists.Load<uint>((min((((_63 + 288u) >> 5u) << 2u), 2147483584u) >> 2u) * 4)));
        bool _326 = (_324 >> 31u) != 0u;
        uint _329 = _326 ? (_324 << 4u) : 0u;
        uint _330 = min((_326 ? 606783u : _324), 999999u);
        uint _335 = min((_329 + 16u), 2147483584u) >> 2u;
        float3 _345 = asfloat(uint3(heap_ByteAddressBuffer(_330).Load<uint>((_335) * 4), heap_ByteAddressBuffer(_330).Load<uint>((_335 + 1u) * 4), heap_ByteAddressBuffer(_330).Load<uint>((_335 + 2u) * 4)));
        float _347 = _345.y;
        float _349 = mad(_345.z, _313, 1.0f);
        precise float _351 = _349 * _270;
        float _355 = ((_349 == 0.0f) || (_270 == 0.0f)) ? 0.0f : _351;
        uint _356 = asuint(_355);
        float4 _363 = heap_Texture2D_float4(NonUniformResourceIndex(min(min(((asuint(asfloat(heap_ByteAddressBuffer(_150).Load<uint>((min(((_179 < _146) ? _177 : _179), 2147483584u) >> 2u) * 4))) << 5u) >> 5u), 606782u), 999999u))).SampleLevel(_42, float2(asfloat(uint2(heap_ByteAddressBuffer(_150).Load<uint>((_287) * 4), heap_ByteAddressBuffer(_150).Load<uint>((_287 + 1u) * 4)))), 0.0f);
        precise float _368 = (-1.0f) + _363.x;
        precise float _369 = (-1.0f) + _363.y;
        precise float _370 = (-1.0f) + _363.z;
        float _372 = mad(_347, _368, 1.0f);
        float _373 = mad(_347, _369, 1.0f);
        float _374 = mad(_347, _370, 1.0f);
        bool _376 = 0u == (64u & _280);
        precise float _377 = _374 * _260;
        float _382 = _376 ? (((_374 == 0.0f) || (_260 == 0.0f)) ? 0.0f : _377) : _260;
        uint _383 = asuint(_382);
        precise float _384 = _372 * _258;
        float _389 = _376 ? (((_372 == 0.0f) || (_258 == 0.0f)) ? 0.0f : _384) : _258;
        uint _390 = asuint(_389);
        precise float _391 = _373 * _259;
        bool _392 = _373 == 0.0f;
        float _396 = _376 ? ((_392 || (_259 == 0.0f)) ? 0.0f : _391) : _259;
        uint _397 = asuint(_396);
        bool _400 = !_376;
        precise float _401 = 0.7153999805450439453125f * _373;
        float _408 = asfloat(_376 ? 1065353216u : asuint(_374));
        float _411 = _400 ? mad(0.07209999859333038330078125f, _408, _400 ? mad(0.2125000059604644775390625f, _372, _400 ? (_392 ? 0.0f : _401) : _373) : _373) : _373;
        uint _412 = asuint(_411);
        precise float _424 = 1.0f / (_400 ? ((((1036831949u | _412) & 2147483647u) == 0u) ? asfloat(1036831949u & _412) : max(0.100000001490116119384765625f, _411)) : _372);
        float _425 = _400 ? _424 : _408;
        uint _426 = 256u & _280;
        bool _428 = 0u == _426;
        uint _2794;
        uint _2795;
        uint _2796;
        uint _2797;
        uint _2798;
        uint _2799;
        uint _2800;
        uint _2801;
        uint _2802;
        uint _2803;
        uint _2804;
        bool _8785;
        if (_428)
        {
            uint _429 = 128u & _280;
            bool _430 = 0u == _429;
            precise float _431 = _425 * _355;
            bool _432 = _425 == 0.0f;
            bool _433 = _355 == 0.0f;
            uint _8892;
            uint _8894;
            uint _8896;
            uint _8898;
            uint _8900;
            uint _8902;
            uint _8904;
            uint _8906;
            uint _8908;
            uint _8910;
            uint _8912;
            bool _8932;
            if (_430)
            {
                _8892 = _390;
                _8894 = _397;
                _8896 = _383;
                _8898 = asuint(_430 ? ((_432 || _433) ? 0.0f : _431) : asfloat(_429));
                _8900 = _356;
                _8902 = _176;
                _8904 = _216;
                _8906 = _218;
                _8908 = _220;
                _8910 = 0u;
                _8912 = _280;
                _8932 = true;
            }
            else
            {
                uint _448 = asuint(asfloat(table_lists.Load<uint>((min((((_119 + 704u) >> 5u) << 2u), 2147483584u) >> 2u) * 4)));
                bool _450 = (_448 >> 31u) != 0u;
                uint _453 = min((_450 ? 606783u : _448), 999999u);
                uint _464 = _450 ? (_448 << 4u) : asuint(asfloat(view_shifts.Load<uint>((min((min(_448, 2097151u) << 2u), 2147483584u) >> 2u) * 4)));
                uint _465 = 580u + _464;
                uint _474 = 584u + _464;
                uint _492 = asuint(asfloat(table_lists.Load<uint>((min((((_63 + 224u) >> 5u) << 2u), 2147483584u) >> 2u) * 4)));
                bool _494 = (_492 >> 31u) != 0u;
                uint _497 = _494 ? (_492 << 4u) : 0u;
                uint _498 = min((_494 ? 606783u : _492), 999999u);
                uint _504 = min((_497 + 560u), 2147483584u) >> 2u;
                float4 _518 = asfloat(uint4(heap_ByteAddressBuffer(_498).Load<uint>((_504) * 4), heap_ByteAddressBuffer(_498).Load<uint>((_504 + 1u) * 4), heap_ByteAddressBuffer(_498).Load<uint>((_504 + 2u) * 4), heap_ByteAddressBuffer(_498).Load<uint>((_504 + 3u) * 4)));
                float _519 = _518.x;
                uint _531 = asuint(asfloat(table_lists.Load<uint>((min((((_63 + 256u) >> 5u) << 2u), 2147483584u) >> 2u) * 4)));
                bool _533 = (_531 >> 31u) != 0u;
                uint _537 = min((_533 ? 606783u : _531), 999999u);
                uint _543 = min(((_533 ? (_531 << 4u) : 0u) + 192u), 2147483584u) >> 2u;
                float3 _553 = asfloat(uint3(heap_ByteAddressBuffer(_537).Load<uint>((_543) * 4), heap_ByteAddressBuffer(_537).Load<uint>((_543 + 1u) * 4), heap_ByteAddressBuffer(_537).Load<uint>((_543 + 2u) * 4)));
                uint _560 = min((_497 + 528u), 2147483584u) >> 2u;
                float4 _573 = asfloat(uint4(heap_ByteAddressBuffer(_498).Load<uint>((_560) * 4), heap_ByteAddressBuffer(_498).Load<uint>((_560 + 1u) * 4), heap_ByteAddressBuffer(_498).Load<uint>((_560 + 2u) * 4), heap_ByteAddressBuffer(_498).Load<uint>((_560 + 3u) * 4)));
                float _574 = _573.x;
                uint _581 = min((_497 + 544u), 2147483584u) >> 2u;
                float4 _594 = asfloat(uint4(heap_ByteAddressBuffer(_498).Load<uint>((_581) * 4), heap_ByteAddressBuffer(_498).Load<uint>((_581 + 1u) * 4), heap_ByteAddressBuffer(_498).Load<uint>((_581 + 2u) * 4), heap_ByteAddressBuffer(_498).Load<uint>((_581 + 3u) * 4)));
                float _595 = _594.x;
                precise float _599 = _553.x + _215;
                precise float _600 = _553.y + _217;
                precise float _601 = _553.z + _219;
                precise float _602 = _574 * _599;
                bool _604 = _599 == 0.0f;
                precise float _607 = _595 * _599;
                precise float _611 = _519 * _599;
                float _620 = mad(_518.z, _601, mad(_518.y, _600, ((_519 == 0.0f) || _604) ? 0.0f : _611));
                precise float _622 = _573.w + mad(_573.z, _601, mad(_573.y, _600, ((_574 == 0.0f) || _604) ? 0.0f : _602));
                precise float _623 = _594.w + mad(_594.z, _601, mad(_594.y, _600, ((_595 == 0.0f) || _604) ? 0.0f : _607));
                precise float _624 = _518.w + _620;
                float _625 = mad(_622, 2.0f, -1.0f);
                uint _627 = asuint(_625);
                float _628 = mad(_623, 2.0f, -1.0f);
                uint _629 = asuint(_628);
                uint _634 = 2147483647u & _627;
                uint _635 = 2147483647u & _629;
                bool _636 = (abs(_628) > 1.0f) || (abs(_625) > 1.0f);
                uint _680;
                uint _681;
                uint _682;
                uint _683;
                if (_636)
                {
                    _680 = _636 ? 1065353216u : asuint(_620);
                    _681 = _636 ? 0u : _627;
                    _682 = _636 ? 0u : _629;
                    _683 = 0u;
                }
                else
                {
                    float4 _655 = heap_Texture2D_float4(min(asuint(asfloat(table_lists.Load<uint>((min((((_119 + 3744u) >> 5u) << 2u), 2147483584u) >> 2u) * 4))), 999999u)).SampleLevel(_43, float2(_622, _623), 1.0f);
                    precise float _672 = (-0.89999997615814208984375f) + ((((_634 | _635) & 2147483647u) == 0u) ? asfloat(_634 & _635) : max(asfloat(_634), asfloat(_635)));
                    precise float _674 = 10.0f * _672;
                    _680 = asuint(clamp((_672 == 0.0f) ? 0.0f : _674, 0.0f, 1.0f));
                    _681 = asuint(_655.x);
                    _682 = asuint(_655.y);
                    _683 = asuint(_655.z);
                }
                uint _693 = asuint(asfloat(table_lists.Load<uint>((min((((_119 + 672u) >> 5u) << 2u), 2147483584u) >> 2u) * 4)));
                bool _695 = (_693 >> 31u) != 0u;
                uint _709 = _695 ? (_693 << 4u) : asuint(asfloat(view_shifts.Load<uint>((min((min(_693, 2097151u) << 2u), 2147483584u) >> 2u) * 4)));
                uint _710 = 8u + _709;
                float _718 = asfloat(heap_ByteAddressBuffer(min((_695 ? 606783u : _693), 999999u)).Load<uint>((min(((_710 < _709) ? 8u : _710), 2147483584u) >> 2u) * 4));
                uint _719 = 248u + _464;
                float _727 = asfloat(heap_ByteAddressBuffer(_453).Load<uint>((min(((_719 < _464) ? 248u : _719), 2147483584u) >> 2u) * 4));
                uint _728 = 1996u + _464;
                uint _737 = 2000u + _464;
                uint _746 = 2004u + _464;
                float _754 = asfloat(heap_ByteAddressBuffer(_453).Load<uint>((min(((_746 < _464) ? 2004u : _746), 2147483584u) >> 2u) * 4));
                uint _755 = _120 + 60u;
                uint _757 = _755 + _146;
                float _764 = asfloat(heap_ByteAddressBuffer(_150).Load<uint>((min(((_757 < _146) ? _755 : _757), 2147483584u) >> 2u) * 4));
                uint _765 = _120 + 108u;
                uint _767 = _765 + _146;
                float _774 = asfloat(heap_ByteAddressBuffer(_150).Load<uint>((min(((_767 < _146) ? _765 : _767), 2147483584u) >> 2u) * 4));
                precise float _777 = (-0.0f) - asfloat(_681);
                float _779 = mad(asfloat(_682), _624, _777);
                precise float _781 = 0.00012500000593718141317367553710938f * _219;
                float _788 = ((asuint(_779) & 2147483647u) == 0u) ? 0.0f : max(0.0f, _779);
                float _790 = log2((_219 == 0.0f) ? 0.0f : _781);
                uint _793 = _683 | asuint(_788);
                float _797 = ((_793 & 2147483647u) == 0u) ? asfloat(_793) : min(asfloat(_683), _788);
                float _798 = mad(_754, _600, asfloat(heap_ByteAddressBuffer(_453).Load<uint>((min(((_737 < _464) ? 2000u : _737), 2147483584u) >> 2u) * 4)));
                float _799 = mad(_754, _599, asfloat(heap_ByteAddressBuffer(_453).Load<uint>((min(((_728 < _464) ? 1996u : _728), 2147483584u) >> 2u) * 4)));
                precise float _800 = (-1.44269502162933349609375f) * _797;
                uint _814 = min(asuint(asfloat(table_lists.Load<uint>((min((((_119 + 2304u) >> 5u) << 2u), 2147483584u) >> 2u) * 4))), 999999u);
                float4 _821 = heap_Texture2DArray_float4(_814).SampleLevel(_43, float3(_799, _798, 0.0f), 0.0f);
                float _824 = _821.y;
                float _825 = _821.z;
                float _826 = _821.w;
                precise float _827 = 0.25f * _790;
                float4 _849 = heap_Texture1D_float4(min(asuint(asfloat(table_lists.Load<uint>((min((((_119 + 4896u) >> 5u) << 2u), 2147483584u) >> 2u) * 4))), 999999u)).SampleLevel(_43, exp2((_790 == 0.0f) ? 0.0f : _827), 0.0f);
                float _850 = _849.x;
                float _851 = _849.y;
                float _852 = _849.z;
                precise float _853 = exp2((_797 == 0.0f) ? 0.0f : _800) + asfloat(heap_ByteAddressBuffer(_453).Load<uint>((min(((_474 < _464) ? 584u : _474), 2147483584u) >> 2u) * 4));
                float _854 = clamp(_853, 0.0f, 1.0f);
                uint _855 = _120 + 28u;
                uint _857 = _855 + _146;
                float _864 = asfloat(heap_ByteAddressBuffer(_150).Load<uint>((min(((_857 < _146) ? _855 : _857), 2147483584u) >> 2u) * 4));
                precise float _865 = _764 * _238;
                bool _866 = _764 == 0.0f;
                float _869 = (_866 || (_238 == 0.0f)) ? 0.0f : _865;
                precise float _870 = _764 * _239;
                float _873 = (_866 || (_239 == 0.0f)) ? 0.0f : _870;
                precise float _874 = _764 * _240;
                float _877 = (_866 || (_240 == 0.0f)) ? 0.0f : _874;
                precise float _878 = 1.02332770824432373046875f * _869;
                bool _880 = _869 == 0.0f;
                float _881 = _880 ? 0.0f : _878;
                precise float _882 = 1.02332770824432373046875f * _873;
                bool _883 = _873 == 0.0f;
                float _884 = _883 ? 0.0f : _882;
                precise float _885 = _873 * _873;
                float4 _887 = heap_Texture2DArray_float4(_814).SampleLevel(_43, float3(_799, _798, 3.0f), 0.0f);
                precise float _893 = (-0.0f) - _885;
                float _894 = mad(_869, _869, _893);
                precise float _895 = 0.858085215091705322265625f * _873;
                float _897 = _883 ? 0.0f : _895;
                precise float _898 = _826 * _881;
                float4 _903 = heap_Texture2DArray_float4(_814).SampleLevel(_43, float3(_799, _798, 1.0f), 0.0f);
                float4 _909 = heap_Texture2DArray_float4(_814).SampleLevel(_43, float3(_799, _798, 2.0f), 0.0f);
                precise float _915 = 0.886227548122406005859375f * _824;
                precise float _919 = 0.886227548122406005859375f * _825;
                precise float _923 = 1.02332770824432373046875f * _877;
                bool _924 = _877 == 0.0f;
                float _925 = _924 ? 0.0f : _923;
                precise float _927 = 0.858085215091705322265625f * _869;
                float _928 = _880 ? 0.0f : _927;
                precise float _929 = _928 * _877;
                float _932 = ((_928 == 0.0f) || _924) ? 0.0f : _929;
                precise float _940 = 0.4290426075458526611328125f * _894;
                float _943 = (_894 == 0.0f) ? 0.0f : _940;
                uint _946 = _120 + 56u;
                uint _948 = _946 + _146;
                float _955 = asfloat(heap_ByteAddressBuffer(_150).Load<uint>((min(((_948 < _146) ? _946 : _948), 2147483584u) >> 2u) * 4));
                float4 _958 = heap_Texture2DArray_float4(_814).SampleLevel(_43, float3(_799, _798, 5.0f), 0.0f);
                float4 _965 = heap_Texture2DArray_float4(_814).SampleLevel(_43, float3(_799, _798, 4.0f), 0.0f);
                float4 _972 = heap_Texture2DArray_float4(_814).SampleLevel(_43, float3(_799, _798, 6.0f), 0.0f);
                precise float _979 = _897 * _869;
                bool _980 = _897 == 0.0f;
                float _982 = (_980 || _880) ? 0.0f : _979;
                precise float _984 = _897 * _877;
                float _986 = (_980 || _924) ? 0.0f : _984;
                uint _996 = asuint(asfloat(table_lists.Load<uint>((min(((_63 >> 5u) << 2u), 2147483584u) >> 2u) * 4)));
                bool _998 = (_996 >> 31u) != 0u;
                uint _1001 = min((_998 ? 606783u : _996), 999999u);
                uint _1012 = _998 ? (_996 << 4u) : asuint(asfloat(view_shifts.Load<uint>((min((min(_996, 2097151u) << 2u), 2147483584u) >> 2u) * 4)));
                uint _1013 = 300u + _1012;
                float _1021 = asfloat(heap_ByteAddressBuffer(_1001).Load<uint>((min(((_1013 < _1012) ? 300u : _1013), 2147483584u) >> 2u) * 4));
                uint _1022 = 304u + _1012;
                float _1030 = asfloat(heap_ByteAddressBuffer(_1001).Load<uint>((min(((_1022 < _1012) ? 304u : _1022), 2147483584u) >> 2u) * 4));
                uint _1031 = 308u + _1012;
                float _1039 = asfloat(heap_ByteAddressBuffer(_1001).Load<uint>((min(((_1031 < _1012) ? 308u : _1031), 2147483584u) >> 2u) * 4));
                precise float _1040 = _877 * _877;
                precise float _1041 = asfloat(heap_ByteAddressBuffer(_453).Load<uint>((min(((_465 < _464) ? 580u : _465), 2147483584u) >> 2u) * 4)) - _854;
                bool _1042 = 1.0f > _864;
                float _1043 = mad(_1040, 0.743124902248382568359375f, -0.2477082908153533935546875f);
                float _1047 = mad(_1041, asfloat(_680), _854);
                precise float _1048 = _727 * _1047;
                float _1052 = ((_727 == 0.0f) || (_1047 == 0.0f)) ? 0.0f : _1048;
                precise float _1053 = _1030 * _1052;
                bool _1055 = _1052 == 0.0f;
                float _1057 = ((_1030 == 0.0f) || _1055) ? 0.0f : _1053;
                precise float _1058 = _1021 * _1052;
                float _1061 = ((_1021 == 0.0f) || _1055) ? 0.0f : _1058;
                precise float _1062 = _1039 * _1052;
                float _1065 = ((_1039 == 0.0f) || _1055) ? 0.0f : _1062;
                bool _1066 = 0.0f < _955;
                float _1074 = mad(_972.x, _1043, mad(_958.x, _982, mad(_965.x, _986, mad(_887.w, _943, mad(_887.x, _932, mad(_909.x, _925, mad(_903.x, _884, mad(0.886227548122406005859375f, _821.x, ((_826 == 0.0f) || (_881 == 0.0f)) ? 0.0f : _898))))))));
                precise float _1076 = _1057 * _851;
                float _1080 = ((_1057 == 0.0f) || (_851 == 0.0f)) ? 0.0f : _1076;
                uint _1081 = 3u & _280;
                float _1082 = mad(_972.y, _1043, mad(_958.y, _982, mad(_965.w, _943, mad(_965.y, _986, mad(_887.y, _932, mad(_909.y, _925, mad(_903.w, _881, mad(_903.y, _884, (_824 == 0.0f) ? 0.0f : _915))))))));
                precise float _1083 = _718 * _1074;
                bool _1084 = _718 == 0.0f;
                float _1087 = (_1084 || (_1074 == 0.0f)) ? 0.0f : _1083;
                float _1089 = mad(_972.z, _1043, mad(_958.w, _943, mad(_958.z, _982, mad(_965.z, _986, mad(_887.z, _932, mad(_909.w, _881, mad(_909.z, _925, mad(_903.z, _884, (_825 == 0.0f) ? 0.0f : _919))))))));
                bool _1090 = 2u == _1081;
                precise float _1091 = _718 * _1082;
                float _1094 = (_1084 || (_1082 == 0.0f)) ? 0.0f : _1091;
                float _1099 = ((asuint(_1087) & 2147483647u) == 0u) ? 0.0f : max(0.0f, _1087);
                precise float _1100 = _718 * _1089;
                float _1103 = (_1084 || (_1089 == 0.0f)) ? 0.0f : _1100;
                precise float _1105 = _1061 * _850;
                float _1109 = ((_1061 == 0.0f) || (_850 == 0.0f)) ? 0.0f : _1105;
                precise float _1110 = _1080 * _1080;
                float _1114 = ((asuint(_1094) & 2147483647u) == 0u) ? 0.0f : max(0.0f, _1094);
                precise float _1115 = _1099 * _1099;
                float _1119 = ((asuint(_1103) & 2147483647u) == 0u) ? 0.0f : max(0.0f, _1103);
                precise float _1120 = _1065 * _852;
                float _1124 = ((_1065 == 0.0f) || (_852 == 0.0f)) ? 0.0f : _1120;
                float _1129 = sqrt(mad(_1124, _1124, mad(_1109, _1109, _1110)));
                uint _1130 = asuint(_1129);
                float _1131 = sqrt(mad(_1119, _1119, mad(_1114, _1114, _1115)));
                precise float _1132 = _1131 * _774;
                bool _1134 = _774 == 0.0f;
                float _1136 = ((_1131 == 0.0f) || _1134) ? 0.0f : _1132;
                uint _1137 = asuint(_1136);
                precise float _1154 = 1.0f / ((((953267991u | _1130) & 2147483647u) == 0u) ? asfloat(953267991u & _1130) : max(9.9999997473787516355514526367188e-05f, _1129));
                precise float _1155 = 1.0f / ((((953267991u | _1137) & 2147483647u) == 0u) ? asfloat(953267991u & _1137) : max(9.9999997473787516355514526367188e-05f, _1136));
                precise float _1156 = _1080 * _1154;
                bool _1158 = _1154 == 0.0f;
                float _1160 = ((_1080 == 0.0f) || _1158) ? 0.0f : _1156;
                precise float _1162 = _1109 * _1154;
                precise float _1167 = _1124 * _1154;
                float _1170 = ((_1124 == 0.0f) || _1158) ? 0.0f : _1167;
                uint _1171 = asuint(_1170);
                precise float _1172 = _1119 * _1155;
                bool _1174 = _1155 == 0.0f;
                precise float _1178 = _1114 * _1155;
                precise float _1183 = _1099 * _1155;
                uint _2292;
                uint _2293;
                uint _2294;
                uint _2295;
                bool _8787;
                if (_1090 ? (_1066 ? false : (!_1042)) : (!_1066))
                {
                    _2292 = _280;
                    _2293 = 0u;
                    _2294 = 0u;
                    _2295 = 0u;
                    _8787 = true;
                }
                else
                {
                    uint _1193 = 1000u + _464;
                    float _1201 = asfloat(heap_ByteAddressBuffer(_453).Load<uint>((min(((_1193 < _464) ? 1000u : _1193), 2147483584u) >> 2u) * 4));
                    uint _1202 = 1600u + _464;
                    float _1210 = asfloat(heap_ByteAddressBuffer(_453).Load<uint>((min(((_1202 < _464) ? 1600u : _1202), 2147483584u) >> 2u) * 4));
                    uint _1211 = 1668u + _464;
                    uint _1220 = 1672u + _464;
                    uint _1229 = 1676u + _464;
                    uint _1238 = 1680u + _464;
                    uint _1247 = 512u & _280;
                    precise float _1249 = _1201 * _869;
                    bool _1250 = _1201 == 0.0f;
                    precise float _1253 = _1201 * _877;
                    uint _1257 = asuint(mad(_1210, _599, asfloat(heap_ByteAddressBuffer(_453).Load<uint>((min(((_1211 < _464) ? 1668u : _1211), 2147483584u) >> 2u) * 4))));
                    uint _1259 = asuint(mad(_1210, _600, asfloat(heap_ByteAddressBuffer(_453).Load<uint>((min(((_1220 < _464) ? 1672u : _1220), 2147483584u) >> 2u) * 4))));
                    uint _1261 = asuint(mad(asfloat(heap_ByteAddressBuffer(_453).Load<uint>((min(((_1238 < _464) ? 1680u : _1238), 2147483584u) >> 2u) * 4)), _601, asfloat(heap_ByteAddressBuffer(_453).Load<uint>((min(((_1229 < _464) ? 1676u : _1229), 2147483584u) >> 2u) * 4))));
                    uint _1264;
                    _1264 = 0u;
                    bool _8789;
                    uint _1262 = 0u;
                    uint _1266 = _1261;
                    uint _1268 = _1259;
                    uint _1270 = _1257;
                    float _1272;
                    float _1275;
                    float _1278;
                    uint _1281;
                    uint _1282;
                    uint _1283;
                    bool _1286;
                    for (;;)
                    {
                        _1272 = asfloat(_1270);
                        _1275 = asfloat(_1268);
                        _1278 = asfloat(_1266);
                        _1281 = 2147483647u & _1270;
                        _1282 = 2147483647u & _1268;
                        _1283 = 2147483647u & _1266;
                        _1286 = (abs(_1278) >= 1.0f) ? false : ((abs(_1275) >= 1.0f) ? false : (!(abs(_1272) >= 1.0f)));
                        uint _1301;
                        if (_1286)
                        {
                            _1301 = 0u;
                        }
                        else
                        {
                            uint _1287 = 1840u + _464;
                            _1301 = ((asuint(asfloat(heap_ByteAddressBuffer(_453).Load<uint>((min(((_1287 < _464) ? 1840u : _1287), 2147483584u) >> 2u) * 4))) + 4294967295u) > _1264) ? 4294967295u : 0u;
                        }
                        if (4294967295u == _1301)
                        {
                            uint _1265 = _1264 + 1u;
                            uint _2241 = _1265 << 4u;
                            uint _2242 = _2241 + 1600u;
                            uint _2243 = _2241 + 1668u;
                            uint _2244 = _2242 + _464;
                            float _2251 = asfloat(heap_ByteAddressBuffer(_453).Load<uint>((min(((_2244 < _464) ? _2242 : _2244), 2147483584u) >> 2u) * 4));
                            uint _2252 = _2243 + _464;
                            uint _2260 = _2243 + 4u;
                            uint _2261 = _2260 + _464;
                            uint _2269 = _2243 + 8u;
                            uint _2270 = _2269 + _464;
                            uint _2278 = _2243 + 12u;
                            uint _2279 = _2278 + _464;
                            uint _1263 = _1262 + 1u;
                            if (_1263 < 4096u)
                            {
                                _1262 = _1263;
                                _1264 = _1265;
                                _1266 = asuint(mad(asfloat(heap_ByteAddressBuffer(_453).Load<uint>((min(((_2279 < _464) ? _2278 : _2279), 2147483584u) >> 2u) * 4)), _601, asfloat(heap_ByteAddressBuffer(_453).Load<uint>((min(((_2270 < _464) ? _2269 : _2270), 2147483584u) >> 2u) * 4))));
                                _1268 = asuint(mad(_2251, _600, asfloat(heap_ByteAddressBuffer(_453).Load<uint>((min(((_2261 < _464) ? _2260 : _2261), 2147483584u) >> 2u) * 4))));
                                _1270 = asuint(mad(_2251, _599, asfloat(heap_ByteAddressBuffer(_453).Load<uint>((min(((_2252 < _464) ? _2243 : _2252), 2147483584u) >> 2u) * 4))));
                                continue;
                            }
                            else
                            {
                                _8789 = false;
                                break;
                            }
                        }
                        else
                        {
                            _8789 = true;
                            break;
                        }
                    }
                    uint _8919;
                    uint _8920;
                    uint _8921;
                    uint _8922;
                    bool _8933;
                    if (_8789)
                    {
                        uint _1303 = 1840u + _464;
                        float _1323 = (((_1281 | _1282) & 2147483647u) == 0u) ? asfloat(_1281 & _1282) : max(asfloat(_1281), asfloat(_1282));
                        uint _1325 = asuint(_1323);
                        uint _1333 = uint(float(_1264));
                        bool _1336 = _1090 ? (_1066 ? true : _1042) : _1066;
                        uint _1338 = ((0u != _1247) && _1336) ? 1065353216u : 0u;
                        float _1343 = asfloat((((asuint(asfloat(heap_ByteAddressBuffer(_453).Load<uint>((min(((_1303 < _464) ? 1840u : _1303), 2147483584u) >> 2u) * 4))) + 4294967295u) == _1333) && _1336) ? asuint((((_1325 | _1283) & 2147483647u) == 0u) ? asfloat(_1325 & _1283) : max(_1323, asfloat(_1283))) : 0u);
                        bool _1344 = 1.0f > _1343;
                        uint _2153;
                        uint _2154;
                        uint _2155;
                        uint _2156;
                        uint _2157;
                        if (_1344 ? false : true)
                        {
                            _2153 = 0u;
                            _2154 = 0u;
                            _2155 = 0u;
                            _2156 = 0u;
                            _2157 = 1u;
                        }
                        else
                        {
                            uint _1346 = 1420u + _464;
                            uint _1355 = asuint(asfloat(heap_ByteAddressBuffer(_453).Load<uint>((min(((_1346 < _464) ? 1420u : _1346), 2147483584u) >> 2u) * 4)));
                            uint _1356 = 1424u + _464;
                            uint _1365 = asuint(asfloat(heap_ByteAddressBuffer(_453).Load<uint>((min(((_1356 < _464) ? 1424u : _1356), 2147483584u) >> 2u) * 4)));
                            uint _1366 = _1333 << 4u;
                            bool _1367 = 8190u == _176;
                            bool _1369 = 8191u == _176;
                            precise float _1371 = (-0.0f) - _601;
                            precise float _1372 = _1371 - ((_1250 || _924) ? 0.0f : _1253);
                            uint _1373 = 1508u + _1366;
                            uint _1375 = 1428u + _1366;
                            precise float _1377 = (-0.0f) - _1201;
                            precise float _1378 = (-0.0f) - _600;
                            float _1379 = mad(_1377, _873, _1378);
                            precise float _1380 = (-0.0f) - _599;
                            precise float _1381 = _1380 - ((_1250 || _880) ? 0.0f : _1249);
                            float _1382 = mad(_1278, 0.5f, 0.5f);
                            float _1384 = mad(_1275, 0.5f, 0.5f);
                            float _1385 = mad(_1272, 0.5f, 0.5f);
                            float _1386 = float(_1355);
                            float _1387 = float(_1365);
                            uint _1391;
                            uint _1393;
                            uint _1395;
                            uint _1397;
                            uint _1399;
                            uint _1388 = 0u;
                            uint _1390 = 0u;
                            uint _1392 = 0u;
                            uint _1394 = 0u;
                            uint _1396 = 0u;
                            uint _1398 = 1u;
                            float _1400;
                            bool _1403;
                            bool _1405;
                            bool _1408;
                            uint _1411;
                            float _1412;
                            uint _1415;
                            float _1416;
                            uint _1419;
                            bool _1422;
                            for (;;)
                            {
                                _1400 = mad(_1387, _1382, -0.5f);
                                uint _1402 = _1388 & 1u;
                                _1403 = _1402 != 0u;
                                uint _1404 = _1388 >> 2u;
                                _1405 = _1404 != 0u;
                                uint _1407 = (_1388 >> 1u) & 1u;
                                _1408 = _1407 != 0u;
                                _1411 = _1402 + uint(int(floor(_1400)));
                                _1412 = mad(_1386, _1385, -0.5f);
                                _1415 = _1404 + uint(int(floor(_1412)));
                                _1416 = mad(_1386, _1384, -0.5f);
                                _1419 = _1407 + uint(int(floor(_1416)));
                                _1422 = int(4294967295u) < int((_1411 | _1415) | _1419);
                                if (_1422)
                                {
                                    uint _8923;
                                    uint _8924;
                                    uint _8925;
                                    uint _8926;
                                    uint _8927;
                                    if ((int(_1365) <= int(_1411)) || ((int(_1355) <= int(_1419)) || (int(_1355) <= int(_1415))))
                                    {
                                        _8923 = _1390;
                                        _8924 = _1392;
                                        _8925 = _1394;
                                        _8926 = _1396;
                                        _8927 = _1398;
                                    }
                                    else
                                    {
                                        uint _1454 = asuint(heap_Buffer_float4(min(asuint(asfloat(table_lists.Load<uint>((min((((_119 + 96u) >> 5u) << 2u), 2147483584u) >> 2u) * 4))), 999999u)).Load(min(((((_1365 * _1419) + _1411) + ((_1365 * _1415) * _1355)) + (((_1355 * _1355) * _1365) * _1333)), 134217727u)).x);
                                        uint _1455 = _1454 >> 29u;
                                        bool _1457 = 4294967295u == _1454;
                                        uint _2090;
                                        uint _2091;
                                        uint _2092;
                                        uint _2093;
                                        if ((1u == (1u & _1455)) || _1457)
                                        {
                                            _2090 = 0u;
                                            _2091 = 0u;
                                            _2092 = 0u;
                                            _2093 = 0u;
                                        }
                                        else
                                        {
                                            precise float _1463 = 1.0f / _1386;
                                            precise float _1466 = 0.5f + float(_1411);
                                            precise float _1467 = 0.5f + float(_1419);
                                            uint _1470 = 12u + _1375;
                                            uint _1472 = _1470 + _464;
                                            float _1479 = asfloat(heap_ByteAddressBuffer(_453).Load<uint>((min(((_1472 < _464) ? _1470 : _1472), 2147483584u) >> 2u) * 4));
                                            precise float _1480 = 0.5f + float(_1415);
                                            uint _1481 = 1748u + _464;
                                            float _1489 = asfloat(heap_ByteAddressBuffer(_453).Load<uint>((min(((_1481 < _464) ? 1748u : _1481), 2147483584u) >> 2u) * 4));
                                            uint _1490 = 1752u + _464;
                                            float _1498 = asfloat(heap_ByteAddressBuffer(_453).Load<uint>((min(((_1490 < _464) ? 1752u : _1490), 2147483584u) >> 2u) * 4));
                                            precise float _1499 = _1467 * _1463;
                                            bool _1501 = _1463 == 0.0f;
                                            precise float _1504 = _1480 * _1463;
                                            precise float _1509 = 1.0f / _1387;
                                            precise float _1511 = _1466 * _1509;
                                            precise float _1525 = 4.0f + float(1u | (10u * (((127u & _1454) << 8u) >> 8u)));
                                            precise float _1539 = 4.0f + float(1u | (10u * ((((_1454 >> 7u) & 1023u) << 8u) >> 8u)));
                                            uint _1540 = (131071u & _1454) * 56u;
                                            uint _1541 = _1540 + 48u;
                                            uint _1552 = asuint(asfloat(table_lists.Load<uint>((min((((_119 + 1184u) >> 5u) << 2u), 2147483584u) >> 2u) * 4)));
                                            bool _1554 = (_1552 >> 31u) != 0u;
                                            uint _1565 = _1554 ? (_1552 << 4u) : asuint(asfloat(view_shifts.Load<uint>((min((min(_1552, 2097151u) << 2u), 2147483584u) >> 2u) * 4)));
                                            uint _1566 = _1541 + _1565;
                                            uint _1569 = min((_1554 ? 606783u : _1552), 999999u);
                                            uint _1573 = min(((_1566 < _1565) ? _1541 : _1566), 2147483584u) >> 2u;
                                            float2 _1580 = asfloat(uint2(heap_ByteAddressBuffer(_1569).Load<uint>((_1573) * 4), heap_ByteAddressBuffer(_1569).Load<uint>((_1573 + 1u) * 4)));
                                            uint _1582 = asuint(_1580.x);
                                            uint _1585 = _1373 + _464;
                                            uint _1589 = min(((_1585 < _464) ? _1373 : _1585), 2147483584u) >> 2u;
                                            float4 _1602 = asfloat(uint4(heap_ByteAddressBuffer(_453).Load<uint>((_1589) * 4), heap_ByteAddressBuffer(_453).Load<uint>((_1589 + 1u) * 4), heap_ByteAddressBuffer(_453).Load<uint>((_1589 + 2u) * 4), heap_ByteAddressBuffer(_453).Load<uint>((_1589 + 3u) * 4)));
                                            float _1607 = mad(_1479, mad(((_1467 == 0.0f) || _1501) ? 0.0f : _1499, 2.0f, -1.0f), _1602.y);
                                            float _1608 = mad(_1479, mad(((_1480 == 0.0f) || _1501) ? 0.0f : _1504, 2.0f, -1.0f), _1602.x);
                                            float _1609 = mad(_1602.w, mad(((_1466 == 0.0f) || (_1509 == 0.0f)) ? 0.0f : _1511, 2.0f, -1.0f), _1602.z);
                                            precise float _1610 = _1379 + _1607;
                                            precise float _1611 = _1381 + _1608;
                                            precise float _1612 = _1372 + _1609;
                                            precise float _1613 = _1610 * _1610;
                                            float _1615 = mad(_1612, _1612, mad(_1611, _1611, _1613));
                                            float _1616 = rsqrt(_1615);
                                            float _1617 = sqrt(_1615);
                                            precise float _1618 = (-0.0f) - _1616;
                                            precise float _1619 = _1610 * _1618;
                                            bool _1621 = _1618 == 0.0f;
                                            float _1623 = ((_1610 == 0.0f) || _1621) ? 0.0f : _1619;
                                            precise float _1625 = _1611 * _1618;
                                            float _1628 = ((_1611 == 0.0f) || _1621) ? 0.0f : _1625;
                                            precise float _1630 = _1612 * _1616;
                                            float _1634 = ((_1612 == 0.0f) || (_1616 == 0.0f)) ? 0.0f : _1630;
                                            float _1637 = abs(_1628);
                                            float _1638 = abs(_1623);
                                            uint _1640 = asuint(_1637);
                                            uint _1641 = asuint(_1638);
                                            uint _1642 = _1640 | _1641;
                                            bool _1644 = (_1642 & 2147483647u) == 0u;
                                            float _1650 = _1644 ? asfloat(_1642) : min(_1637, _1638);
                                            bool _1651 = (-0.0f) < _1634;
                                            precise float _1653 = 1.0f - abs(_1634);
                                            precise float _1654 = 5.4210108624275221700372640043497e-20f + (_1644 ? asfloat(_1640 & _1641) : max(_1637, _1638));
                                            float _1656 = sqrt(_1653);
                                            precise float _1657 = 1.0f / _1654;
                                            precise float _1658 = _1650 * _1657;
                                            float _1662 = ((_1650 == 0.0f) || (_1657 == 0.0f)) ? 0.0f : _1658;
                                            float _1674 = mad(mad(mad(mad(mad(_1662, -0.0251390971243381500244140625f, 0.0419038832187652587890625f), _1662, 0.08817707002162933349609375f), _1662, -0.2473337352275848388671875f), _1662, 0.006157201714813709259033203125f), _1662, 0.63622653484344482421875f);
                                            precise float _1679 = (-0.0f) - _1674;
                                            float _1684 = asfloat((_1637 < _1638) ? asuint(mad(_1679, _1662, 0.9999959468841552734375f)) : asuint(mad(_1674, _1662, 4.0675854506844189018011093139648e-06f)));
                                            precise float _1685 = (-0.0f) - _1684;
                                            float _1686 = mad(_1656, _1685, _1656);
                                            precise float _1690 = _1684 * _1656;
                                            precise float _1697 = 1.0f - _1686;
                                            float _1701 = asfloat((_1651 ? asuint(mad(_1685, _1656, 1.0f)) : asuint(_1686)) ^ (2147483648u & asuint(_1628)));
                                            float _1702 = mad(4.0f, _1701, _1525);
                                            precise float _1704 = _1489 * _1702;
                                            float _1709 = asfloat((_1651 ? asuint(_1697) : asuint(((_1684 == 0.0f) || (_1656 == 0.0f)) ? 0.0f : _1690)) ^ (2147483648u & asuint(_1623)));
                                            float _1710 = mad(4.0f, _1709, _1539);
                                            precise float _1711 = _1498 * _1710;
                                            float4 _1732 = heap_Texture2D_float4(min(asuint(asfloat(table_lists.Load<uint>((min((((_119 + 3328u) >> 5u) << 2u), 2147483584u) >> 2u) * 4))), 999999u)).GatherRed(_44, float2(((_1489 == 0.0f) || (_1702 == 0.0f)) ? 0.0f : _1704, ((_1498 == 0.0f) || (_1710 == 0.0f)) ? 0.0f : _1711));
                                            uint _1745 = _1540 + _1565;
                                            uint _1749 = min(((_1745 < _1565) ? _1540 : _1745), 2147483584u) >> 2u;
                                            float4 _1762 = asfloat(uint4(heap_ByteAddressBuffer(_1569).Load<uint>((_1749) * 4), heap_ByteAddressBuffer(_1569).Load<uint>((_1749 + 1u) * 4), heap_ByteAddressBuffer(_1569).Load<uint>((_1749 + 2u) * 4), heap_ByteAddressBuffer(_1569).Load<uint>((_1749 + 3u) * 4)));
                                            uint _1764 = asuint(_1762.x);
                                            uint _1766 = asuint(_1762.y);
                                            uint _1768 = asuint(_1762.z);
                                            uint _1770 = asuint(_1762.w);
                                            uint _1771 = _1540 + 16u;
                                            uint _1772 = _1771 + _1565;
                                            uint _1776 = min(((_1772 < _1565) ? _1771 : _1772), 2147483584u) >> 2u;
                                            float4 _1789 = asfloat(uint4(heap_ByteAddressBuffer(_1569).Load<uint>((_1776) * 4), heap_ByteAddressBuffer(_1569).Load<uint>((_1776 + 1u) * 4), heap_ByteAddressBuffer(_1569).Load<uint>((_1776 + 2u) * 4), heap_ByteAddressBuffer(_1569).Load<uint>((_1776 + 3u) * 4)));
                                            uint _1791 = asuint(_1789.x);
                                            uint _1793 = asuint(_1789.y);
                                            uint _1795 = asuint(_1789.z);
                                            uint _1797 = asuint(_1789.w);
                                            uint _1854 = _1540 + 32u;
                                            uint _1855 = _1854 + _1565;
                                            uint _1859 = min(((_1855 < _1565) ? _1854 : _1855), 2147483584u) >> 2u;
                                            float4 _1872 = asfloat(uint4(heap_ByteAddressBuffer(_1569).Load<uint>((_1859) * 4), heap_ByteAddressBuffer(_1569).Load<uint>((_1859 + 1u) * 4), heap_ByteAddressBuffer(_1569).Load<uint>((_1859 + 2u) * 4), heap_ByteAddressBuffer(_1569).Load<uint>((_1859 + 3u) * 4)));
                                            uint _1874 = asuint(_1872.x);
                                            uint _1876 = asuint(_1872.y);
                                            uint _1878 = asuint(_1872.z);
                                            uint _1880 = asuint(_1872.w);
                                            float _1916 = mad(spvUnpackHalf2x16(_1582).x, _1043, mad(spvUnpackHalf2x16(_1878).x, _982, mad(spvUnpackHalf2x16(_1874).x, _986, mad(spvUnpackHalf2x16(_1797 >> 16u).x, _943, mad(spvUnpackHalf2x16(_1795).x, _932, mad(spvUnpackHalf2x16(_1791).x, _925, mad(spvUnpackHalf2x16(_1768).x, _884, mad(spvUnpackHalf2x16(_1766 >> 16u).x, _881, mad(spvUnpackHalf2x16(_1764).x, 0.886227548122406005859375f, 0.0f)))))))));
                                            float _1921 = mad(spvUnpackHalf2x16(_1582 >> 16u).x, _1043, mad(spvUnpackHalf2x16(_1878 >> 16u).x, _982, mad(spvUnpackHalf2x16(_1876 >> 16u).x, _943, mad(spvUnpackHalf2x16(_1874 >> 16u).x, _986, mad(spvUnpackHalf2x16(_1795 >> 16u).x, _932, mad(spvUnpackHalf2x16(_1791 >> 16u).x, _925, mad(spvUnpackHalf2x16(_1770 >> 16u).x, _881, mad(spvUnpackHalf2x16(_1768 >> 16u).x, _884, mad(spvUnpackHalf2x16(_1764 >> 16u).x, 0.886227548122406005859375f, 0.0f)))))))));
                                            float _1925 = mad(spvUnpackHalf2x16(asuint(_1580.y)).x, _1043, mad(spvUnpackHalf2x16(_1880 >> 16u).x, _943, mad(spvUnpackHalf2x16(_1880).x, _982, mad(spvUnpackHalf2x16(_1876).x, _986, mad(spvUnpackHalf2x16(_1797).x, _932, mad(spvUnpackHalf2x16(_1793 >> 16u).x, _881, mad(spvUnpackHalf2x16(_1793).x, _925, mad(spvUnpackHalf2x16(_1770).x, _884, mad(spvUnpackHalf2x16(_1766).x, 0.886227548122406005859375f, 0.0f)))))))));
                                            float _1927 = frac(mad(_1701, 4.0f, 3.5f));
                                            float _1929 = (_1927 >= 1.0f) ? 0.999999940395355224609375f : _1927;
                                            float _1932 = asfloat((abs(_1732.x) >= _1617) ? 1065353216u : 0u);
                                            precise float _1933 = asfloat((abs(_1732.y) >= _1617) ? 1065353216u : 0u) - _1932;
                                            float _1937 = ((asuint(_1916) & 2147483647u) == 0u) ? 0.0f : max(0.0f, _1916);
                                            float _1941 = ((asuint(_1921) & 2147483647u) == 0u) ? 0.0f : max(0.0f, _1921);
                                            float _1945 = ((asuint(_1925) & 2147483647u) == 0u) ? 0.0f : max(0.0f, _1925);
                                            precise float _1948 = _718 * _1937;
                                            precise float _1952 = _718 * _1945;
                                            precise float _1956 = _718 * _1941;
                                            float _1962 = asfloat((abs(_1732.w) >= _1617) ? 1065353216u : 0u);
                                            precise float _1963 = asfloat((abs(_1732.z) >= _1617) ? 1065353216u : 0u) - _1962;
                                            precise float _1965 = log2((_1084 || (_1937 == 0.0f)) ? 0.0f : _1948) * 0.5f;
                                            uint _1966 = (0u == (4u & _1455)) ? ((_1454 >> 17u) & 4095u) : 8189u;
                                            float _1968 = mad(_1963, _1929, _1962);
                                            precise float _1970 = _1609 - _601;
                                            precise float _1972 = log2((_1084 || (_1945 == 0.0f)) ? 0.0f : _1952) * 0.5f;
                                            precise float _1973 = mad(_1929, _1933, _1932) - _1968;
                                            float _1974 = frac(mad(_1709, 4.0f, 3.5f));
                                            float _1977 = mad(_1973, (_1974 >= 1.0f) ? 0.999999940395355224609375f : _1974, _1968);
                                            precise float _1979 = _1607 - _600;
                                            precise float _1980 = _1608 - _599;
                                            precise float _1983 = _1979 * _1979;
                                            float _1986 = rsqrt(mad(_1970, _1970, mad(_1980, _1980, _1983)));
                                            precise float _1987 = _1986 * _1979;
                                            bool _1988 = _1986 == 0.0f;
                                            float _1991 = (_1988 || (_1979 == 0.0f)) ? 0.0f : _1987;
                                            precise float _1992 = _1986 * _1980;
                                            precise float _1996 = _1986 * _1970;
                                            precise float _2000 = _1991 * _873;
                                            float _2008 = ((asuint(_1977) & 2147483647u) == 0u) ? 0.0f : max(0.0f, _1977);
                                            float _2009 = mad((_1988 || (_1970 == 0.0f)) ? 0.0f : _1996, _877, mad((_1988 || (_1980 == 0.0f)) ? 0.0f : _1992, _869, ((_1991 == 0.0f) || _883) ? 0.0f : _2000));
                                            float _2014 = ((asuint(_2009) & 2147483647u) == 0u) ? 0.0f : max(0.0f, _2009);
                                            precise float _2015 = _2008 * _2014;
                                            float _2019 = ((_2008 == 0.0f) || (_2014 == 0.0f)) ? 0.0f : _2015;
                                            precise float _2022 = log2((_1084 || (_1941 == 0.0f)) ? 0.0f : _1956) * 0.5f;
                                            bool _2027 = _1369 ? false : true;
                                            uint _2052;
                                            if (_2027)
                                            {
                                                _2052 = _1966;
                                            }
                                            else
                                            {
                                                bool _2028 = 0u != _1966;
                                                bool _2029 = 8189u != _1966;
                                                bool _2031 = _1090 ? (_1066 || _1042) : _1066;
                                                float _2034 = asfloat(_1338);
                                                precise float _2035 = _2019 * _2034;
                                                bool _2036 = _2019 == 0.0f;
                                                float _2041 = (_2029 && (_2028 && _2031)) ? ((_2036 || (_2034 == 0.0f)) ? 0.0f : _2035) : asfloat(_1966);
                                                bool _2043 = _2029 ? (_2028 ? false : _2031) : _2031;
                                                precise float _2044 = 1.0f - _2034;
                                                float _2045 = _2043 ? _2044 : _2041;
                                                precise float _2046 = _2019 * _2045;
                                                _2052 = asuint(_2043 ? ((_2036 || (_2045 == 0.0f)) ? 0.0f : _2046) : _2041);
                                            }
                                            float _2063 = asfloat(_2027 ? (((_2052 == _176) && (_1369 ? (_1344 ? (_1090 ? (_1066 ? false : (_1042 ? false : true)) : (_1066 ? false : true)) : true) : true)) ? 1065353216u : 0u) : _2052);
                                            precise float _2064 = _2019 * _2063;
                                            uint _2070 = asuint(_2027 ? (((_2019 == 0.0f) || (_2063 == 0.0f)) ? 0.0f : _2064) : _2063);
                                            uint _2074 = _2027 ? ((_1367 && (_1344 && _1336)) ? asuint(_2019) : _2070) : _2070;
                                            float _2075 = asfloat(_2074);
                                            precise float _2076 = _2075 * _2075;
                                            precise float _2079 = 24.9999980926513671875f * _2076;
                                            float _2082 = (_2076 == 0.0f) ? 0.0f : _2079;
                                            precise float _2083 = _2082 * _2075;
                                            _2090 = asuint(exp2(_2022));
                                            _2091 = asuint(exp2(_1965));
                                            _2092 = asuint(exp2(_1972));
                                            _2093 = (0.20000000298023223876953125f > _2075) ? asuint(((_2082 == 0.0f) || (_2075 == 0.0f)) ? 0.0f : _2083) : _2074;
                                        }
                                        float _2095 = frac(_1400);
                                        float _2097 = (_2095 >= 1.0f) ? 0.999999940395355224609375f : _2095;
                                        float _2099 = frac(_1412);
                                        float _2101 = (_2099 >= 1.0f) ? 0.999999940395355224609375f : _2099;
                                        float _2103 = frac(_1416);
                                        float _2105 = (_2103 >= 1.0f) ? 0.999999940395355224609375f : _2103;
                                        precise float _2107 = 1.0f - _2101;
                                        precise float _2109 = 1.0f - _2097;
                                        precise float _2111 = 1.0f - _2105;
                                        float _2116 = asfloat(_1403 ? asuint(_2097) : asuint(_2109));
                                        float _2117 = asfloat(_1405 ? asuint(_2101) : asuint(_2107));
                                        precise float _2118 = _2116 * _2117;
                                        float _2122 = ((_2116 == 0.0f) || (_2117 == 0.0f)) ? 0.0f : _2118;
                                        float _2123 = asfloat(_1408 ? asuint(_2105) : asuint(_2111));
                                        precise float _2124 = _2122 * _2123;
                                        float _2128 = ((_2122 == 0.0f) || (_2123 == 0.0f)) ? 0.0f : _2124;
                                        float _2131 = asfloat(_2093);
                                        precise float _2132 = _2131 * _2128;
                                        float _2136 = ((_2131 == 0.0f) || (_2128 == 0.0f)) ? 0.0f : _2132;
                                        _8923 = asuint(mad(_2136, asfloat(_2092), asfloat(_1390)));
                                        _8924 = asuint(mad(_2136, asfloat(_2090), asfloat(_1392)));
                                        _8925 = asuint(mad(_2136, asfloat(_2091), asfloat(_1394)));
                                        _8926 = asuint(mad(_2131, _2128, asfloat(_1396)));
                                        _8927 = uint((0u != _1398) && _1457);
                                    }
                                    _1391 = _8923;
                                    _1393 = _8924;
                                    _1395 = _8925;
                                    _1397 = _8926;
                                    _1399 = _8927;
                                }
                                else
                                {
                                    _1391 = _1390;
                                    _1393 = _1392;
                                    _1395 = _1394;
                                    _1397 = _1396;
                                    _1399 = _1398;
                                }
                                uint _1389 = _1388 + 1u;
                                if (_1389 == 8u)
                                {
                                    break;
                                }
                                else
                                {
                                    _1388 = _1389;
                                    _1390 = _1391;
                                    _1392 = _1393;
                                    _1394 = _1395;
                                    _1396 = _1397;
                                    _1398 = _1399;
                                    continue;
                                }
                            }
                            _2153 = _1391;
                            _2154 = _1393;
                            _2155 = _1395;
                            _2156 = _1397;
                            _2157 = _1399;
                        }
                        float _2158 = asfloat(_2156);
                        bool _2161 = _1090 ? (_1066 || _1042) : _1066;
                        bool _2162 = (0.0f < _2158) && _2161;
                        precise float _2163 = 1.0f / _2158;
                        float _2164 = _2162 ? _2163 : _599;
                        float _2165 = asfloat(_2155);
                        precise float _2166 = _2164 * _2165;
                        bool _2167 = _2164 == 0.0f;
                        float _2171 = _2162 ? ((_2167 || (_2165 == 0.0f)) ? 0.0f : _2166) : _2165;
                        float _2172 = asfloat(_2154);
                        precise float _2173 = _2164 * _2172;
                        float _2177 = _2162 ? ((_2167 || (_2172 == 0.0f)) ? 0.0f : _2173) : _2172;
                        float _2178 = asfloat(_2153);
                        precise float _2179 = _2164 * _2178;
                        float _2183 = _2162 ? ((_2167 || (_2178 == 0.0f)) ? 0.0f : _2179) : _2178;
                        precise float _2184 = (-0.949999988079071044921875f) + _1343;
                        precise float _2189 = _2171 * _2171;
                        precise float _2190 = 19.999996185302734375f * _2184;
                        precise float _2195 = _2177 * _2177;
                        precise float _2197 = _2183 * _2183;
                        uint _2200 = ((0u != _2157) && ((0u == _176) && _1336)) ? 1065353216u : asuint((_2184 == 0.0f) ? 0.0f : _2190);
                        float _2201 = asfloat(_2200);
                        float _2206 = clamp(((_2200 & 2147483647u) == 0u) ? _2201 : max(_2201, _2201), 0.0f, 1.0f);
                        bool _2209 = (!(0.0f < _2206)) ? false : ((0u != (_176 | _1247)) ? false : _2161);
                        precise float _2211 = 1.0f - asfloat(_1338);
                        float _2212 = _2209 ? _2211 : _869;
                        precise float _2213 = (-0.0f) - _2189;
                        precise float _2216 = (-0.0f) - _2195;
                        precise float _2219 = (-0.0f) - _2197;
                        float _2223 = _2209 ? mad(_2209 ? mad(_1099, _2212, _2213) : _881, _2206, _2189) : _2189;
                        float _2225 = _2209 ? mad(_2209 ? mad(_1114, _2212, _2216) : _873, _2206, _2195) : _2195;
                        float _2227 = _2209 ? mad(_2209 ? mad(_1119, _2212, _2219) : _869, _2206, _2197) : _2197;
                        precise float _2228 = 0.3183098733425140380859375f * _2223;
                        precise float _2233 = 0.3183098733425140380859375f * _2225;
                        precise float _2237 = 0.3183098733425140380859375f * _2227;
                        _8919 = _1247;
                        _8920 = asuint((_2227 == 0.0f) ? 0.0f : _2237);
                        _8921 = asuint((_2223 == 0.0f) ? 0.0f : _2228);
                        _8922 = asuint((_2225 == 0.0f) ? 0.0f : _2233);
                        _8933 = true;
                    }
                    else
                    {
                        _8919 = _8807;
                        _8920 = _8807;
                        _8921 = _8807;
                        _8922 = _8807;
                        _8933 = false;
                    }
                    _2292 = _8919;
                    _2293 = _8920;
                    _2294 = _8921;
                    _2295 = _8922;
                    _8787 = _8933;
                }
                uint _8891;
                uint _8893;
                uint _8895;
                uint _8897;
                uint _8899;
                uint _8901;
                uint _8903;
                uint _8905;
                uint _8907;
                uint _8909;
                uint _8911;
                bool _8931;
                if (_8787)
                {
                    uint _2296 = _120 + 12u;
                    uint _2297 = _2296 + _146;
                    float _2304 = asfloat(heap_ByteAddressBuffer(_150).Load<uint>((min(((_2297 < _146) ? _2296 : _2297), 2147483584u) >> 2u) * 4));
                    uint _2306 = _120 + 48u;
                    uint _2307 = _2306 + _146;
                    float _2314 = asfloat(heap_ByteAddressBuffer(_150).Load<uint>((min(((_2307 < _146) ? _2306 : _2307), 2147483584u) >> 2u) * 4));
                    uint _2316 = _120 + 52u;
                    uint _2318 = _2316 + _146;
                    float _2325 = asfloat(heap_ByteAddressBuffer(_150).Load<uint>((min(((_2318 < _146) ? _2316 : _2318), 2147483584u) >> 2u) * 4));
                    uint _2327 = _120 + 72u;
                    uint _2329 = _2327 + _146;
                    float _2336 = asfloat(heap_ByteAddressBuffer(_150).Load<uint>((min(((_2329 < _146) ? _2327 : _2329), 2147483584u) >> 2u) * 4));
                    uint _2338 = _120 + 76u;
                    uint _2340 = _2338 + _146;
                    float _2347 = asfloat(heap_ByteAddressBuffer(_150).Load<uint>((min(((_2340 < _146) ? _2338 : _2340), 2147483584u) >> 2u) * 4));
                    float _2349 = asfloat(_2294);
                    precise float _2350 = _2349 * _2349;
                    float _2351 = asfloat(_2295);
                    float _2353 = asfloat(_2293);
                    float _2355 = sqrt(mad(_2353, _2353, mad(_2351, _2351, _2350)));
                    precise float _2356 = _2355 * _774;
                    float _2359 = ((_2355 == 0.0f) || _1134) ? 0.0f : _2356;
                    uint _2360 = asuint(_2359);
                    precise float _2361 = _1129 * _774;
                    float _2364 = ((_1129 == 0.0f) || _1134) ? 0.0f : _2361;
                    precise float _2373 = 1.0f / ((((953267991u | _2360) & 2147483647u) == 0u) ? asfloat(953267991u & _2360) : max(9.9999997473787516355514526367188e-05f, _2359));
                    precise float _2374 = _2349 * _2373;
                    bool _2376 = _2373 == 0.0f;
                    float _2378 = ((_2349 == 0.0f) || _2376) ? 0.0f : _2374;
                    precise float _2380 = _2351 * _2373;
                    float _2383 = ((_2351 == 0.0f) || _2376) ? 0.0f : _2380;
                    precise float _2385 = _2353 * _2373;
                    float _2388 = ((_2353 == 0.0f) || _2376) ? 0.0f : _2385;
                    uint _2473;
                    uint _2474;
                    uint _2475;
                    uint _2476;
                    uint _2477;
                    uint _2478;
                    uint _2479;
                    uint _2480;
                    uint _2481;
                    uint _2482;
                    uint _2483;
                    uint _2484;
                    uint _2485;
                    uint _2486;
                    if (_1090)
                    {
                        uint _2390 = _120 + 96u;
                        uint _2391 = _2390 + _146;
                        float _2398 = asfloat(heap_ByteAddressBuffer(_150).Load<uint>((min(((_2391 < _146) ? _2390 : _2391), 2147483584u) >> 2u) * 4));
                        uint _2400 = _120 + 100u;
                        uint _2402 = _2400 + _146;
                        float _2409 = asfloat(heap_ByteAddressBuffer(_150).Load<uint>((min(((_2402 < _146) ? _2400 : _2402), 2147483584u) >> 2u) * 4));
                        uint _2411 = _120 + 104u;
                        uint _2413 = _2411 + _146;
                        float _2420 = asfloat(heap_ByteAddressBuffer(_150).Load<uint>((min(((_2413 < _146) ? _2411 : _2413), 2147483584u) >> 2u) * 4));
                        precise float _2422 = (-0.0f) - _2304;
                        precise float _2424 = _2347 - _2336;
                        precise float _2426 = (-0.0f) - _2383;
                        float _2427 = mad(_2383, _396, _2426);
                        precise float _2430 = (-0.0f) - _2378;
                        float _2431 = mad(_2378, _389, _2430);
                        float _2433 = mad(_2359, _955, mad(_1136, _2325, mad(_2364, _2314, _2422)));
                        precise float _2435 = _2409 - _2304;
                        float _2436 = mad(_2427, _2420, _2383);
                        float _2437 = mad(_2431, _2420, _2378);
                        precise float _2438 = 1.0f / _2435;
                        precise float _2439 = _396 - _2436;
                        precise float _2443 = _2433 * _2438;
                        float _2449 = log2(clamp(((_2433 == 0.0f) || (_2438 == 0.0f)) ? 0.0f : _2443, 0.0f, 1.0f));
                        precise float _2450 = _2449 * _2398;
                        float _2456 = mad(exp2(((_2449 == 0.0f) || (_2398 == 0.0f)) ? 0.0f : _2450), _2424, _2336);
                        precise float _2457 = _389 - _2437;
                        precise float _2459 = _2456 * _355;
                        precise float _2464 = (-0.0f) - _2388;
                        float _2468 = mad(mad(_2388, _382, _2464), _2420, _2388);
                        precise float _2469 = _382 - _2468;
                        _2473 = asuint(_2424);
                        _2474 = asuint(_2457);
                        _2475 = asuint(_2427);
                        _2476 = asuint(_2469);
                        _2477 = asuint(_2439);
                        _2478 = asuint(mad(_2439, _864, _2436));
                        _2479 = asuint(_2431);
                        _2480 = asuint(_2398);
                        _2481 = asuint(_2420);
                        _2482 = asuint(((_2456 == 0.0f) || _433) ? 0.0f : _2459);
                        _2483 = asuint(_2409);
                        _2484 = asuint(_2433);
                        _2485 = asuint(mad(_2469, _864, _2468));
                        _2486 = asuint(mad(_2457, _864, _2437));
                    }
                    else
                    {
                        _2473 = asuint(_2347);
                        _2474 = asuint(_955);
                        _2475 = asuint(_2364);
                        _2476 = asuint(_2336);
                        _2477 = asuint(_2304);
                        _2478 = asuint(_2383);
                        _2479 = _1137;
                        _2480 = asuint(((_1099 == 0.0f) || _1174) ? 0.0f : _1183);
                        _2481 = asuint(((_1114 == 0.0f) || _1174) ? 0.0f : _1178);
                        _2482 = asuint(((_1119 == 0.0f) || _1174) ? 0.0f : _1172);
                        _2483 = _1081;
                        _2484 = asuint(((_1109 == 0.0f) || _1158) ? 0.0f : _1162);
                        _2485 = asuint(_2388);
                        _2486 = asuint(_2378);
                    }
                    uint _2770;
                    uint _2771;
                    uint _2772;
                    uint _2773;
                    uint _2774;
                    uint _2775;
                    uint _2776;
                    if (_1090)
                    {
                        _2770 = _356;
                        _2771 = _2478;
                        _2772 = _2479;
                        _2773 = _2482;
                        _2774 = _1171;
                        _2775 = _2485;
                        _2776 = _2486;
                    }
                    else
                    {
                        bool _2487 = 0u == _2483;
                        uint _2556;
                        uint _2557;
                        uint _2558;
                        uint _2559;
                        uint _2560;
                        uint _2561;
                        uint _2562;
                        uint _2563;
                        uint _2564;
                        if (_2487)
                        {
                            precise float _2488 = _2325 + _2314;
                            float _2489 = asfloat(_2484);
                            precise float _2490 = _2489 * _2314;
                            bool _2492 = _2314 == 0.0f;
                            precise float _2495 = _1160 * _2314;
                            precise float _2499 = _1170 * _2314;
                            float _2503 = asfloat(_2475);
                            precise float _2504 = _2503 * _2314;
                            float _2508 = asfloat(_2474);
                            precise float _2509 = _2488 + _2508;
                            uint _2510 = asuint(_2509);
                            float _2525 = (((953267991u | _2510) & 2147483647u) == 0u) ? asfloat(953267991u & _2510) : max(9.9999997473787516355514526367188e-05f, _2509);
                            float _2528 = mad(asfloat(_2486), _2508, mad(asfloat(_2480), _2325, ((_2489 == 0.0f) || _2492) ? 0.0f : _2490));
                            float _2531 = mad(asfloat(_2478), _2508, mad(asfloat(_2481), _2325, ((_1160 == 0.0f) || _2492) ? 0.0f : _2495));
                            float _2534 = mad(asfloat(_2485), _2508, mad(asfloat(_2482), _2325, ((_1170 == 0.0f) || _2492) ? 0.0f : _2499));
                            precise float _2538 = 1.0f / _2525;
                            precise float _2540 = _2528 * _2538;
                            bool _2542 = _2538 == 0.0f;
                            precise float _2546 = _2531 * _2538;
                            precise float _2551 = _2534 * _2538;
                            _2556 = asuint(_2538);
                            _2557 = asuint(_2534);
                            _2558 = asuint(_2525);
                            _2559 = asuint(_2528);
                            _2560 = asuint(_2531);
                            _2561 = asuint(mad(_2359, _2508, mad(asfloat(_2479), _2325, ((_2503 == 0.0f) || _2492) ? 0.0f : _2504)));
                            _2562 = asuint(((_2528 == 0.0f) || _2542) ? 0.0f : _2540);
                            _2563 = asuint(((_2531 == 0.0f) || _2542) ? 0.0f : _2546);
                            _2564 = asuint(((_2534 == 0.0f) || _2542) ? 0.0f : _2551);
                        }
                        else
                        {
                            _2556 = _2480;
                            _2557 = _1171;
                            _2558 = _2483;
                            _2559 = _2484;
                            _2560 = asuint(_1160);
                            _2561 = asuint(_925);
                            _2562 = asuint(_932);
                            _2563 = _1130;
                            _2564 = asuint(_943);
                        }
                        uint _2682;
                        uint _2683;
                        uint _2684;
                        uint _2685;
                        uint _2686;
                        uint _2687;
                        if (_2487)
                        {
                            _2682 = _2479;
                            _2683 = _2557;
                            _2684 = _2561;
                            _2685 = _2562;
                            _2686 = _2563;
                            _2687 = _2564;
                        }
                        else
                        {
                            uint _8913;
                            uint _8914;
                            uint _8915;
                            uint _8916;
                            uint _8917;
                            uint _8918;
                            if (1u == _2558)
                            {
                                float _2570 = clamp(((asuint(_2314) & 2147483647u) == 0u) ? _2314 : max(_2314, _2314), 0.0f, 1.0f);
                                precise float _2572 = (-1.0f) + asfloat(_2559);
                                precise float _2574 = (-1.0f) + asfloat(_2560);
                                precise float _2576 = (-1.0f) + asfloat(_2557);
                                precise float _2578 = (-1.0f) + asfloat(_2475);
                                float _2579 = asfloat(_2474);
                                float _2584 = clamp(((_2474 & 2147483647u) == 0u) ? _2579 : max(_2579, _2579), 0.0f, 1.0f);
                                precise float _2586 = (-1.0f) + asfloat(_2478);
                                precise float _2588 = (-1.0f) + asfloat(_2485);
                                float _2589 = mad(_2570, _2576, 1.0f);
                                float _2590 = mad(_2570, _2572, 1.0f);
                                float _2591 = mad(_2570, _2574, 1.0f);
                                float _2592 = mad(_2570, _2578, 1.0f);
                                precise float _2594 = (-1.0f) + asfloat(_2486);
                                precise float _2595 = _2589 * _382;
                                float _2599 = ((_2589 == 0.0f) || (_382 == 0.0f)) ? 0.0f : _2595;
                                precise float _2600 = _2590 * _389;
                                float _2604 = ((_2590 == 0.0f) || (_389 == 0.0f)) ? 0.0f : _2600;
                                precise float _2605 = _2591 * _396;
                                float _2609 = ((_2591 == 0.0f) || (_396 == 0.0f)) ? 0.0f : _2605;
                                float _2610 = mad(_2584, _2586, 1.0f);
                                float _2611 = mad(_2584, _2588, 1.0f);
                                precise float _2612 = (-1.0f) + _2359;
                                float _2613 = mad(_2584, _2594, 1.0f);
                                precise float _2614 = _2592 * _355;
                                float _2617 = ((_2592 == 0.0f) || _433) ? 0.0f : _2614;
                                precise float _2618 = _2609 * _2610;
                                float _2622 = ((_2609 == 0.0f) || (_2610 == 0.0f)) ? 0.0f : _2618;
                                precise float _2623 = _2599 * _2611;
                                float _2627 = ((_2599 == 0.0f) || (_2611 == 0.0f)) ? 0.0f : _2623;
                                float _2629 = mad(_2584, _2612, 1.0f);
                                float _2634 = clamp(((asuint(_2325) & 2147483647u) == 0u) ? _2325 : max(_2325, _2325), 0.0f, 1.0f);
                                precise float _2636 = (-1.0f) + asfloat(_2479);
                                precise float _2638 = (-1.0f) + asfloat(_2556);
                                precise float _2640 = (-1.0f) + asfloat(_2481);
                                precise float _2642 = (-1.0f) + asfloat(_2482);
                                precise float _2643 = _2617 * _2629;
                                float _2647 = ((_2617 == 0.0f) || (_2629 == 0.0f)) ? 0.0f : _2643;
                                float _2648 = mad(_2634, _2636, 1.0f);
                                float _2650 = mad(_2634, _2638, 1.0f);
                                precise float _2651 = _2604 * _2613;
                                float _2655 = ((_2604 == 0.0f) || (_2613 == 0.0f)) ? 0.0f : _2651;
                                float _2656 = mad(_2634, _2640, 1.0f);
                                float _2657 = mad(_2634, _2642, 1.0f);
                                precise float _2658 = _2647 * _2648;
                                precise float _2664 = _2655 * _2650;
                                precise float _2670 = _2622 * _2656;
                                precise float _2676 = _2627 * _2657;
                                _8913 = asuint(_2648);
                                _8914 = asuint(_2627);
                                _8915 = asuint(((_2647 == 0.0f) || (_2648 == 0.0f)) ? 0.0f : _2658);
                                _8916 = asuint(((_2655 == 0.0f) || (_2650 == 0.0f)) ? 0.0f : _2664);
                                _8917 = asuint(((_2622 == 0.0f) || (_2656 == 0.0f)) ? 0.0f : _2670);
                                _8918 = asuint(((_2627 == 0.0f) || (_2657 == 0.0f)) ? 0.0f : _2676);
                            }
                            else
                            {
                                _8913 = _2479;
                                _8914 = _2557;
                                _8915 = 0u;
                                _8916 = 0u;
                                _8917 = 0u;
                                _8918 = 0u;
                            }
                            _2682 = _8913;
                            _2683 = _8914;
                            _2684 = _8915;
                            _2685 = _8916;
                            _2686 = _8917;
                            _2687 = _8918;
                        }
                        float _2688 = asfloat(_2686);
                        float _2689 = asfloat(_2687);
                        float _2696 = (((_2686 | _2687) & 2147483647u) == 0u) ? asfloat(_2686 & _2687) : max(_2688, _2689);
                        uint _2697 = asuint(_2696);
                        float _2704 = (((_390 | _397) & 2147483647u) == 0u) ? asfloat(_390 & _397) : max(_389, _396);
                        uint _2706 = asuint(_2704);
                        float _2712 = (((_2706 | _383) & 2147483647u) == 0u) ? asfloat(_2706 & _383) : max(_2704, _382);
                        float _2713 = asfloat(_2685);
                        float _2720 = (((_2685 | _2697) & 2147483647u) == 0u) ? asfloat(_2685 & _2697) : max(_2713, _2696);
                        uint _2722 = asuint(_2720);
                        precise float _2729 = 1.0f / ((((_2722 | 953267991u) & 2147483647u) == 0u) ? asfloat(_2722 & 953267991u) : max(_2720, 9.9999997473787516355514526367188e-05f));
                        precise float _2730 = _2712 * _2729;
                        float _2734 = ((_2712 == 0.0f) || (_2729 == 0.0f)) ? 0.0f : _2730;
                        precise float _2736 = asfloat(_2684) - _355;
                        precise float _2737 = (-0.0f) - _382;
                        precise float _2739 = (-0.0f) - _396;
                        precise float _2741 = (-0.0f) - _389;
                        float _2744 = mad(_2736, asfloat(_2477), _355);
                        uint _2745 = asuint(_2744);
                        float _2752 = asfloat(_2476);
                        float _2753 = asfloat(_2473);
                        float _2754 = min(_2744, _2752);
                        _2770 = _2745;
                        _2771 = asuint(mad(mad(_2734, _2688, _2739), _864, _396));
                        _2772 = _2682;
                        _2773 = asuint(((((_2745 & 2147483647u) > 2139095040u) || ((_2476 & 2147483647u) > 2139095040u)) || ((_2473 & 2147483647u) > 2139095040u)) ? min(_2754, _2753) : max(_2754, min(max(_2744, _2752), _2753)));
                        _2774 = _2683;
                        _2775 = asuint(mad(mad(_2734, _2689, _2737), _864, _382));
                        _2776 = asuint(mad(mad(_2734, _2713, _2741), _864, _389));
                    }
                    float _2777 = asfloat(_2773);
                    precise float _2778 = _2777 * _425;
                    _8891 = _2776;
                    _8893 = _2771;
                    _8895 = _2775;
                    _8897 = asuint(((_2777 == 0.0f) || _432) ? 0.0f : _2778);
                    _8899 = _2770;
                    _8901 = _2473;
                    _8903 = _2477;
                    _8905 = _2771;
                    _8907 = _2772;
                    _8909 = _2774;
                    _8911 = _2292;
                    _8931 = true;
                }
                else
                {
                    _8891 = _8807;
                    _8893 = _8807;
                    _8895 = _8807;
                    _8897 = _8807;
                    _8899 = _8807;
                    _8901 = _8807;
                    _8903 = _8807;
                    _8905 = _8807;
                    _8907 = _8807;
                    _8909 = _8807;
                    _8911 = _8807;
                    _8931 = false;
                }
                _8892 = _8891;
                _8894 = _8893;
                _8896 = _8895;
                _8898 = _8897;
                _8900 = _8899;
                _8902 = _8901;
                _8904 = _8903;
                _8906 = _8905;
                _8908 = _8907;
                _8910 = _8909;
                _8912 = _8911;
                _8932 = _8931;
            }
            _2794 = _8892;
            _2795 = _8894;
            _2796 = _8896;
            _2797 = _8898;
            _2798 = _8900;
            _2799 = _8902;
            _2800 = _8904;
            _2801 = _8906;
            _2802 = _8908;
            _2803 = _8910;
            _2804 = _8912;
            _8785 = _8932;
        }
        else
        {
            _2794 = _390;
            _2795 = _397;
            _2796 = _383;
            _2797 = _426;
            _2798 = _356;
            _2799 = _176;
            _2800 = _216;
            _2801 = _218;
            _2802 = _220;
            _2803 = 0u;
            _2804 = _280;
            _8785 = true;
        }
        uint _8866;
        uint _8869;
        uint _8872;
        uint _8875;
        uint _8878;
        bool _8930;
        if (_8785)
        {
            uint _8865;
            uint _8868;
            uint _8871;
            uint _8874;
            uint _8877;
            bool _8929;
            if (_428)
            {
                _8865 = _2794;
                _8868 = _2795;
                _8871 = _2796;
                _8874 = _2797;
                _8877 = _2803;
                _8929 = true;
            }
            else
            {
                precise float _2805 = _239 * _239;
                uint _2817 = asuint(asfloat(table_lists.Load<uint>((min((((_63 + 256u) >> 5u) << 2u), 2147483584u) >> 2u) * 4)));
                bool _2819 = (_2817 >> 31u) != 0u;
                uint _2823 = min((_2819 ? 606783u : _2817), 999999u);
                uint _2828 = min(((_2819 ? (_2817 << 4u) : 0u) + 192u), 2147483584u) >> 2u;
                float3 _2838 = asfloat(uint3(heap_ByteAddressBuffer(_2823).Load<uint>((_2828) * 4), heap_ByteAddressBuffer(_2823).Load<uint>((_2828 + 1u) * 4), heap_ByteAddressBuffer(_2823).Load<uint>((_2828 + 2u) * 4)));
                float _2842 = asfloat(_2800);
                precise float _2843 = _2838.x + _2842;
                precise float _2846 = _2838.y + asfloat(_2801);
                uint _2847 = asuint(_2846);
                precise float _2849 = _2838.z + asfloat(_2802);
                bool _2850 = 0.0f >= sqrt(mad(_240, _240, mad(_238, _238, _2805)));
                precise float _2851 = _2846 * _2846;
                float _2858 = _2850 ? rsqrt(_2850 ? mad(_2849, _2849, _2850 ? mad(_2843, _2843, _2850 ? _2851 : _238) : _238) : _238) : _2842;
                precise float _2859 = _2858 * _2843;
                bool _2860 = _2858 == 0.0f;
                float _2864 = _2850 ? ((_2860 || (_2843 == 0.0f)) ? 0.0f : _2859) : _238;
                precise float _2866 = _2858 * _2846;
                float _2870 = _2850 ? ((_2860 || (_2846 == 0.0f)) ? 0.0f : _2866) : _239;
                precise float _2872 = _2858 * _2849;
                float _2876 = _2850 ? ((_2860 || (_2849 == 0.0f)) ? 0.0f : _2872) : _240;
                uint _2877 = asuint(_2876);
                uint _2878 = _120 + 68u;
                uint _2880 = _2878 + _146;
                uint _2888 = asuint(asfloat(heap_ByteAddressBuffer(_150).Load<uint>((min(((_2880 < _146) ? _2878 : _2880), 2147483584u) >> 2u) * 4)));
                bool _2889 = 4294967295u == _2888;
                uint _3841;
                uint _3842;
                uint _3843;
                uint _3844;
                uint _3845;
                uint _3846;
                uint _3847;
                bool _8791;
                if (_2889)
                {
                    uint _2898 = asuint(asfloat(table_lists.Load<uint>((min((((_119 + 704u) >> 5u) << 2u), 2147483584u) >> 2u) * 4)));
                    bool _2900 = (_2898 >> 31u) != 0u;
                    uint _2903 = min((_2900 ? 606783u : _2898), 999999u);
                    uint _2914 = _2900 ? (_2898 << 4u) : asuint(asfloat(view_shifts.Load<uint>((min((min(_2898, 2097151u) << 2u), 2147483584u) >> 2u) * 4)));
                    uint _2915 = 1000u + _2914;
                    float _2922 = asfloat(heap_ByteAddressBuffer(_2903).Load<uint>((min(((_2915 < _2914) ? 1000u : _2915), 2147483584u) >> 2u) * 4));
                    uint _2923 = 1600u + _2914;
                    float _2930 = asfloat(heap_ByteAddressBuffer(_2903).Load<uint>((min(((_2923 < _2914) ? 1600u : _2923), 2147483584u) >> 2u) * 4));
                    uint _2931 = 1668u + _2914;
                    uint _2939 = 1672u + _2914;
                    uint _2947 = 1676u + _2914;
                    uint _2955 = 1680u + _2914;
                    uint _2963 = 512u & _2804;
                    precise float _2964 = _2922 * _2864;
                    bool _2965 = _2922 == 0.0f;
                    precise float _2969 = _2922 * _2876;
                    uint _2974 = asuint(mad(_2930, _2843, asfloat(heap_ByteAddressBuffer(_2903).Load<uint>((min(((_2931 < _2914) ? 1668u : _2931), 2147483584u) >> 2u) * 4))));
                    uint _2978 = asuint(mad(asfloat(heap_ByteAddressBuffer(_2903).Load<uint>((min(((_2955 < _2914) ? 1680u : _2955), 2147483584u) >> 2u) * 4)), _2849, asfloat(heap_ByteAddressBuffer(_2903).Load<uint>((min(((_2947 < _2914) ? 1676u : _2947), 2147483584u) >> 2u) * 4))));
                    uint _2981;
                    uint _2985;
                    _2981 = 0u;
                    _2985 = asuint(mad(_2930, _2846, asfloat(heap_ByteAddressBuffer(_2903).Load<uint>((min(((_2939 < _2914) ? 1672u : _2939), 2147483584u) >> 2u) * 4))));
                    bool _8793;
                    uint _2979 = 0u;
                    uint _2983 = _2974;
                    uint _2987 = _2978;
                    float _2989;
                    float _2992;
                    float _2995;
                    uint _2998;
                    uint _2999;
                    uint _3000;
                    bool _3003;
                    for (;;)
                    {
                        _2989 = asfloat(_2983);
                        _2992 = asfloat(_2985);
                        _2995 = asfloat(_2987);
                        _2998 = 2147483647u & _2983;
                        _2999 = 2147483647u & _2985;
                        _3000 = 2147483647u & _2987;
                        _3003 = (abs(_2995) >= 1.0f) ? false : ((abs(_2992) >= 1.0f) ? false : (!(abs(_2989) >= 1.0f)));
                        uint _3016;
                        if (_3003)
                        {
                            _3016 = 0u;
                        }
                        else
                        {
                            uint _3004 = 1840u + _2914;
                            _3016 = ((asuint(asfloat(heap_ByteAddressBuffer(_2903).Load<uint>((min(((_3004 < _2914) ? 1840u : _3004), 2147483584u) >> 2u) * 4))) + 4294967295u) > _2981) ? 4294967295u : 0u;
                        }
                        if (4294967295u == _3016)
                        {
                            uint _2982 = _2981 + 1u;
                            uint _4309 = _2982 << 4u;
                            uint _4310 = _4309 + 1600u;
                            uint _4311 = _4309 + 1668u;
                            uint _4312 = _4310 + _2914;
                            float _4319 = asfloat(heap_ByteAddressBuffer(_2903).Load<uint>((min(((_4312 < _2914) ? _4310 : _4312), 2147483584u) >> 2u) * 4));
                            uint _4320 = _4311 + _2914;
                            uint _4328 = _4311 + 4u;
                            uint _4329 = _4328 + _2914;
                            uint _4337 = _4311 + 8u;
                            uint _4338 = _4337 + _2914;
                            uint _4346 = _4311 + 12u;
                            uint _4347 = _4346 + _2914;
                            uint _2980 = _2979 + 1u;
                            if (_2980 < 4096u)
                            {
                                _2979 = _2980;
                                _2981 = _2982;
                                _2983 = asuint(mad(_4319, _2843, asfloat(heap_ByteAddressBuffer(_2903).Load<uint>((min(((_4320 < _2914) ? _4311 : _4320), 2147483584u) >> 2u) * 4))));
                                _2985 = asuint(mad(_4319, _2846, asfloat(heap_ByteAddressBuffer(_2903).Load<uint>((min(((_4329 < _2914) ? _4328 : _4329), 2147483584u) >> 2u) * 4))));
                                _2987 = asuint(mad(asfloat(heap_ByteAddressBuffer(_2903).Load<uint>((min(((_4347 < _2914) ? _4346 : _4347), 2147483584u) >> 2u) * 4)), _2849, asfloat(heap_ByteAddressBuffer(_2903).Load<uint>((min(((_4338 < _2914) ? _4337 : _4338), 2147483584u) >> 2u) * 4))));
                                continue;
                            }
                            else
                            {
                                _8793 = false;
                                break;
                            }
                        }
                        else
                        {
                            _8793 = true;
                            break;
                        }
                    }
                    uint _8879;
                    uint _8880;
                    uint _8881;
                    uint _8882;
                    uint _8883;
                    uint _8884;
                    uint _8885;
                    bool _8934;
                    if (_8793)
                    {
                        uint _3018 = 1840u + _2914;
                        float _3038 = (((_2998 | _2999) & 2147483647u) == 0u) ? asfloat(_2998 & _2999) : max(asfloat(_2998), asfloat(_2999));
                        uint _3040 = asuint(_3038);
                        uint _3048 = uint(float(_2981));
                        uint _3049 = (0u != _2963) ? 1065353216u : 0u;
                        float _3053 = asfloat(((asuint(asfloat(heap_ByteAddressBuffer(_2903).Load<uint>((min(((_3018 < _2914) ? 1840u : _3018), 2147483584u) >> 2u) * 4))) + 4294967295u) == _3048) ? asuint((((_3040 | _3000) & 2147483647u) == 0u) ? asfloat(_3040 & _3000) : max(_3038, asfloat(_3000))) : 0u);
                        uint _3659;
                        uint _3660;
                        uint _3661;
                        uint _3662;
                        uint _3663;
                        uint _3664;
                        if (1.0f > _3053)
                        {
                            uint _3055 = 1420u + _2914;
                            uint _3063 = asuint(asfloat(heap_ByteAddressBuffer(_2903).Load<uint>((min(((_3055 < _2914) ? 1420u : _3055), 2147483584u) >> 2u) * 4)));
                            uint _3064 = 1424u + _2914;
                            uint _3072 = asuint(asfloat(heap_ByteAddressBuffer(_2903).Load<uint>((min(((_3064 < _2914) ? 1424u : _3064), 2147483584u) >> 2u) * 4)));
                            uint _3076 = _3048 << 4u;
                            float _3077 = asfloat(_3049);
                            precise float _3078 = 1.0f - _3077;
                            bool _3079 = 8190u == _2799;
                            bool _3080 = 8191u == _2799;
                            uint _3081 = 1508u + _3076;
                            uint _3082 = 1428u + _3076;
                            precise float _3083 = (-0.0f) - _2849;
                            precise float _3084 = _3083 - ((_2965 || (_2876 == 0.0f)) ? 0.0f : _2969);
                            precise float _3085 = (-0.0f) - _2922;
                            precise float _3086 = (-0.0f) - _2846;
                            float _3087 = mad(_3085, _2870, _3086);
                            precise float _3088 = (-0.0f) - _2843;
                            precise float _3089 = _3088 - ((_2965 || (_2864 == 0.0f)) ? 0.0f : _2964);
                            float _3090 = float(_3063);
                            float _3091 = float(_3072);
                            uint _3094 = (_3063 * _3063) * _3072;
                            float _3095 = mad(_3090, mad(_2992, 0.5f, 0.5f), -0.5f);
                            float _3096 = mad(_3091, mad(_2995, 0.5f, 0.5f), -0.5f);
                            float _3097 = mad(_3090, mad(_2989, 0.5f, 0.5f), -0.5f);
                            float _3099 = frac(_3095);
                            float _3101 = (_3099 >= 1.0f) ? 0.999999940395355224609375f : _3099;
                            uint _3102 = asuint(_3101);
                            float _3104 = frac(_3097);
                            float _3106 = (_3104 >= 1.0f) ? 0.999999940395355224609375f : _3104;
                            uint _3107 = asuint(_3106);
                            float _3109 = frac(_3096);
                            float _3111 = (_3109 >= 1.0f) ? 0.999999940395355224609375f : _3109;
                            uint _3112 = asuint(_3111);
                            uint _3113 = uint(int(floor(_3096)));
                            uint _3114 = uint(int(floor(_3095)));
                            uint _3115 = uint(int(floor(_3097)));
                            precise float _3116 = 1.0f - _3111;
                            uint _3117 = asuint(_3116);
                            precise float _3118 = 1.0f - _3101;
                            uint _3119 = asuint(_3118);
                            precise float _3120 = 1.0f - _3106;
                            uint _3121 = asuint(_3120);
                            uint _3125;
                            uint _3127;
                            uint _3129;
                            uint _3131;
                            uint _3133;
                            uint _3122 = 0u;
                            uint _3124 = 0u;
                            uint _3126 = 0u;
                            uint _3128 = 0u;
                            uint _3130 = 0u;
                            uint _3132 = 1u;
                            bool _3135;
                            bool _3138;
                            bool _3140;
                            uint _3141;
                            uint _3142;
                            uint _3143;
                            bool _3146;
                            for (;;)
                            {
                                uint _3134 = _3122 >> 2u;
                                _3135 = _3134 != 0u;
                                uint _3137 = (_3122 >> 1u) & 1u;
                                _3138 = _3137 != 0u;
                                uint _3139 = _3122 & 1u;
                                _3140 = _3139 != 0u;
                                _3141 = _3134 + _3115;
                                _3142 = _3137 + _3114;
                                _3143 = _3139 + _3113;
                                _3146 = int(4294967295u) < int((_3143 | _3141) | _3142);
                                if (_3146)
                                {
                                    uint _8886;
                                    uint _8887;
                                    uint _8888;
                                    uint _8889;
                                    uint _8890;
                                    if ((int(_3072) <= int(_3143)) || ((int(_3063) <= int(_3142)) || (int(_3063) <= int(_3141))))
                                    {
                                        _8886 = _3124;
                                        _8887 = _3126;
                                        _8888 = _3128;
                                        _8889 = _3130;
                                        _8890 = _3132;
                                    }
                                    else
                                    {
                                        uint _3174 = asuint(heap_Buffer_float4(min(asuint(asfloat(table_lists.Load<uint>((min((((_119 + 96u) >> 5u) << 2u), 2147483584u) >> 2u) * 4))), 999999u)).Load(min(((((_3072 * _3142) + _3143) + ((_3072 * _3141) * _3063)) + (_3094 * _3048)), 134217727u)).x);
                                        uint _3175 = _3174 >> 29u;
                                        bool _3176 = 4294967295u == _3174;
                                        uint _3614;
                                        uint _3615;
                                        uint _3616;
                                        uint _3617;
                                        if ((1u == (1u & _3175)) || _3176)
                                        {
                                            _3614 = 0u;
                                            _3615 = 0u;
                                            _3616 = 0u;
                                            _3617 = 0u;
                                        }
                                        else
                                        {
                                            uint _3180 = 12u + _3082;
                                            uint _3181 = _3180 + _2914;
                                            float _3188 = asfloat(heap_ByteAddressBuffer(_2903).Load<uint>((min(((_3181 < _2914) ? _3180 : _3181), 2147483584u) >> 2u) * 4));
                                            uint _3189 = _3081 + _2914;
                                            uint _3193 = min(((_3189 < _2914) ? _3081 : _3189), 2147483584u) >> 2u;
                                            float4 _3206 = asfloat(uint4(heap_ByteAddressBuffer(_2903).Load<uint>((_3193) * 4), heap_ByteAddressBuffer(_2903).Load<uint>((_3193 + 1u) * 4), heap_ByteAddressBuffer(_2903).Load<uint>((_3193 + 2u) * 4), heap_ByteAddressBuffer(_2903).Load<uint>((_3193 + 3u) * 4)));
                                            precise float _3212 = 1.0f / _3090;
                                            precise float _3215 = 0.5f + float(_3142);
                                            precise float _3216 = 1.0f / _3091;
                                            precise float _3217 = 0.5f + float(_3141);
                                            precise float _3218 = 0.5f + float(_3143);
                                            uint _3228 = asuint(asfloat(table_lists.Load<uint>((min((((_119 + 672u) >> 5u) << 2u), 2147483584u) >> 2u) * 4)));
                                            bool _3230 = (_3228 >> 31u) != 0u;
                                            uint _3244 = _3230 ? (_3228 << 4u) : asuint(asfloat(view_shifts.Load<uint>((min((min(_3228, 2097151u) << 2u), 2147483584u) >> 2u) * 4)));
                                            uint _3245 = 8u + _3244;
                                            float _3252 = asfloat(heap_ByteAddressBuffer(min((_3230 ? 606783u : _3228), 999999u)).Load<uint>((min(((_3245 < _3244) ? 8u : _3245), 2147483584u) >> 2u) * 4));
                                            precise float _3253 = _3215 * _3212;
                                            bool _3255 = _3212 == 0.0f;
                                            precise float _3258 = _3217 * _3212;
                                            uint _3262 = 1748u + _2914;
                                            float _3269 = asfloat(heap_ByteAddressBuffer(_2903).Load<uint>((min(((_3262 < _2914) ? 1748u : _3262), 2147483584u) >> 2u) * 4));
                                            uint _3270 = 1752u + _2914;
                                            float _3277 = asfloat(heap_ByteAddressBuffer(_2903).Load<uint>((min(((_3270 < _2914) ? 1752u : _3270), 2147483584u) >> 2u) * 4));
                                            precise float _3281 = _3218 * _3216;
                                            float _3286 = mad(_3188, mad(((_3215 == 0.0f) || _3255) ? 0.0f : _3253, 2.0f, -1.0f), _3206.y);
                                            float _3287 = mad(_3188, mad(((_3217 == 0.0f) || _3255) ? 0.0f : _3258, 2.0f, -1.0f), _3206.x);
                                            precise float _3289 = _3087 + _3286;
                                            precise float _3290 = _3089 + _3287;
                                            float _3291 = mad(_3206.w, mad(((_3218 == 0.0f) || (_3216 == 0.0f)) ? 0.0f : _3281, 2.0f, -1.0f), _3206.z);
                                            precise float _3292 = _3286 - _2846;
                                            precise float _3293 = _3287 - _2843;
                                            precise float _3294 = _3289 * _3289;
                                            precise float _3295 = _3084 + _3291;
                                            precise float _3296 = _3292 * _3292;
                                            precise float _3297 = _3291 - _2849;
                                            float _3300 = mad(_3295, _3295, mad(_3290, _3290, _3294));
                                            float _3302 = rsqrt(_3300);
                                            float _3303 = sqrt(_3300);
                                            precise float _3304 = (-0.0f) - _3302;
                                            precise float _3305 = _3289 * _3304;
                                            bool _3307 = _3304 == 0.0f;
                                            float _3309 = ((_3289 == 0.0f) || _3307) ? 0.0f : _3305;
                                            precise float _3311 = _3290 * _3304;
                                            float _3314 = ((_3290 == 0.0f) || _3307) ? 0.0f : _3311;
                                            precise float _3316 = _3295 * _3302;
                                            float _3320 = ((_3295 == 0.0f) || (_3302 == 0.0f)) ? 0.0f : _3316;
                                            float _3321 = rsqrt(mad(_3297, _3297, mad(_3293, _3293, _3296)));
                                            float _3322 = abs(_3314);
                                            float _3323 = abs(_3309);
                                            uint _3325 = asuint(_3322);
                                            uint _3326 = asuint(_3323);
                                            uint _3327 = _3325 | _3326;
                                            bool _3329 = (_3327 & 2147483647u) == 0u;
                                            float _3335 = _3329 ? asfloat(_3327) : min(_3322, _3323);
                                            precise float _3336 = 5.4210108624275221700372640043497e-20f + (_3329 ? asfloat(_3325 & _3326) : max(_3322, _3323));
                                            precise float _3337 = _3321 * _3292;
                                            bool _3338 = _3321 == 0.0f;
                                            float _3341 = (_3338 || (_3292 == 0.0f)) ? 0.0f : _3337;
                                            precise float _3342 = _3321 * _3293;
                                            precise float _3346 = 1.0f / _3336;
                                            precise float _3347 = _3341 * _2870;
                                            precise float _3353 = _3335 * _3346;
                                            float _3357 = ((_3335 == 0.0f) || (_3346 == 0.0f)) ? 0.0f : _3353;
                                            precise float _3366 = 1.0f - abs(_3320);
                                            float _3367 = mad(mad(mad(mad(mad(_3357, -0.0251390971243381500244140625f, 0.0419038832187652587890625f), _3357, 0.08817707002162933349609375f), _3357, -0.2473337352275848388671875f), _3357, 0.006157201714813709259033203125f), _3357, 0.63622653484344482421875f);
                                            float _3368 = sqrt(_3366);
                                            precise float _3369 = (-0.0f) - _3367;
                                            bool _3383 = (-0.0f) < _3320;
                                            float _3384 = asfloat((_3322 < _3323) ? asuint(mad(_3369, _3357, 0.9999959468841552734375f)) : asuint(mad(_3367, _3357, 4.0675854506844189018011093139648e-06f)));
                                            precise float _3385 = (-0.0f) - _3384;
                                            float _3386 = mad(_3368, _3385, _3368);
                                            precise float _3390 = _3384 * _3368;
                                            precise float _3398 = 1.0f - _3386;
                                            precise float _3404 = 4.0f + float(1u | (10u * (((127u & _3174) << 8u) >> 8u)));
                                            precise float _3405 = 4.0f + float(1u | (10u * ((((_3174 >> 7u) & 1023u) << 8u) >> 8u)));
                                            float _3408 = asfloat((_3383 ? asuint(mad(_3385, _3368, 1.0f)) : asuint(_3386)) ^ (2147483648u & asuint(_3314)));
                                            float _3409 = mad(4.0f, _3408, _3404);
                                            float _3410 = asfloat((_3383 ? asuint(_3398) : asuint(((_3384 == 0.0f) || (_3368 == 0.0f)) ? 0.0f : _3390)) ^ (2147483648u & asuint(_3309)));
                                            float _3411 = mad(4.0f, _3410, _3405);
                                            precise float _3412 = _3269 * _3409;
                                            precise float _3417 = _3277 * _3411;
                                            float4 _3440 = heap_Texture2D_float4(min(asuint(asfloat(table_lists.Load<uint>((min((((_119 + 3328u) >> 5u) << 2u), 2147483584u) >> 2u) * 4))), 999999u)).GatherRed(_44, float2(((_3269 == 0.0f) || (_3409 == 0.0f)) ? 0.0f : _3412, ((_3277 == 0.0f) || (_3411 == 0.0f)) ? 0.0f : _3417));
                                            uint _3445 = (131071u & _3174) * 56u;
                                            uint _3454 = asuint(asfloat(table_lists.Load<uint>((min((((_119 + 1184u) >> 5u) << 2u), 2147483584u) >> 2u) * 4)));
                                            bool _3456 = (_3454 >> 31u) != 0u;
                                            uint _3467 = _3456 ? (_3454 << 4u) : asuint(asfloat(view_shifts.Load<uint>((min((min(_3454, 2097151u) << 2u), 2147483584u) >> 2u) * 4)));
                                            uint _3468 = _3445 + _3467;
                                            uint _3471 = min((_3456 ? 606783u : _3454), 999999u);
                                            uint _3475 = min(((_3468 < _3467) ? _3445 : _3468), 2147483584u) >> 2u;
                                            float2 _3482 = asfloat(uint2(heap_ByteAddressBuffer(_3471).Load<uint>((_3475) * 4), heap_ByteAddressBuffer(_3471).Load<uint>((_3475 + 1u) * 4)));
                                            uint _3484 = asuint(_3482.x);
                                            float _3500 = frac(mad(_3408, 4.0f, 3.5f));
                                            float _3502 = (_3500 >= 1.0f) ? 0.999999940395355224609375f : _3500;
                                            float _3505 = asfloat((abs(_3440.x) >= _3303) ? 1065353216u : 0u);
                                            precise float _3506 = asfloat((abs(_3440.y) >= _3303) ? 1065353216u : 0u) - _3505;
                                            float _3508 = asfloat((abs(_3440.w) >= _3303) ? 1065353216u : 0u);
                                            precise float _3509 = asfloat((abs(_3440.z) >= _3303) ? 1065353216u : 0u) - _3508;
                                            float _3511 = mad(_3509, _3502, _3508);
                                            precise float _3512 = _3321 * _3297;
                                            float _3516 = frac(mad(_3410, 4.0f, 3.5f));
                                            precise float _3519 = mad(_3502, _3506, _3505) - _3511;
                                            float _3520 = mad((_3338 || (_3297 == 0.0f)) ? 0.0f : _3512, _2876, mad((_3338 || (_3293 == 0.0f)) ? 0.0f : _3342, _2864, ((_3341 == 0.0f) || (_2870 == 0.0f)) ? 0.0f : _3347));
                                            float _3524 = mad(spvUnpackHalf2x16(_3484).x, 0.886227548122406005859375f, 0.0f);
                                            float _3525 = mad(_3519, (_3516 >= 1.0f) ? 0.999999940395355224609375f : _3516, _3511);
                                            float _3529 = mad(spvUnpackHalf2x16(asuint(_3482.y)).x, 0.886227548122406005859375f, 0.0f);
                                            float _3533 = mad(spvUnpackHalf2x16(_3484 >> 16u).x, 0.886227548122406005859375f, 0.0f);
                                            float _3538 = ((asuint(_3520) & 2147483647u) == 0u) ? 0.0f : max(0.0f, _3520);
                                            float _3542 = ((asuint(_3525) & 2147483647u) == 0u) ? 0.0f : max(0.0f, _3525);
                                            precise float _3543 = _3252 * _3529;
                                            bool _3544 = _3252 == 0.0f;
                                            precise float _3549 = _3252 * _3533;
                                            uint _3554 = (0u == (4u & _3175)) ? ((_3174 >> 17u) & 4095u) : 8189u;
                                            precise float _3555 = _3252 * _3524;
                                            precise float _3560 = _3542 * _3538;
                                            float _3564 = ((_3542 == 0.0f) || (_3538 == 0.0f)) ? 0.0f : _3560;
                                            uint _3584;
                                            if (_3080)
                                            {
                                                bool _3566 = 0u != _3554;
                                                bool _3567 = 8189u != _3554;
                                                precise float _3569 = _3564 * _3077;
                                                bool _3570 = _3564 == 0.0f;
                                                precise float _3578 = _3564 * _3078;
                                                _3584 = asuint((_3567 ? (!_3566) : true) ? ((_3570 || (_3078 == 0.0f)) ? 0.0f : _3578) : ((_3567 && _3566) ? ((_3570 || (_3077 == 0.0f)) ? 0.0f : _3569) : asfloat(_3554)));
                                            }
                                            else
                                            {
                                                _3584 = _3554;
                                            }
                                            bool _3586 = !_3080;
                                            float _3591 = asfloat(_3586 ? (((_3584 == _2799) && (_3080 ? false : true)) ? 1065353216u : 0u) : _3584);
                                            precise float _3592 = _3564 * _3591;
                                            uint _3598 = asuint(_3586 ? (((_3564 == 0.0f) || (_3591 == 0.0f)) ? 0.0f : _3592) : _3591);
                                            uint _3600 = _3586 ? (_3079 ? asuint(_3564) : _3598) : _3598;
                                            float _3601 = asfloat(_3600);
                                            precise float _3602 = _3601 * _3601;
                                            precise float _3604 = 24.9999980926513671875f * _3602;
                                            float _3606 = (_3602 == 0.0f) ? 0.0f : _3604;
                                            precise float _3607 = _3606 * _3601;
                                            _3614 = asuint((_3544 || (_3524 == 0.0f)) ? 0.0f : _3555);
                                            _3615 = asuint((_3544 || (_3533 == 0.0f)) ? 0.0f : _3549);
                                            _3616 = asuint((_3544 || (_3529 == 0.0f)) ? 0.0f : _3543);
                                            _3617 = (0.20000000298023223876953125f > _3601) ? asuint(((_3606 == 0.0f) || (_3601 == 0.0f)) ? 0.0f : _3607) : _3600;
                                        }
                                        float _3622 = asfloat(_3140 ? _3112 : _3117);
                                        float _3623 = asfloat(_3135 ? _3107 : _3121);
                                        precise float _3624 = _3622 * _3623;
                                        float _3628 = ((_3622 == 0.0f) || (_3623 == 0.0f)) ? 0.0f : _3624;
                                        float _3629 = asfloat(_3138 ? _3102 : _3119);
                                        precise float _3630 = _3628 * _3629;
                                        float _3634 = ((_3628 == 0.0f) || (_3629 == 0.0f)) ? 0.0f : _3630;
                                        float _3637 = asfloat(_3617);
                                        precise float _3638 = _3637 * _3634;
                                        float _3642 = ((_3637 == 0.0f) || (_3634 == 0.0f)) ? 0.0f : _3638;
                                        _8886 = asuint(mad(_3642, asfloat(_3616), asfloat(_3124)));
                                        _8887 = asuint(mad(_3642, asfloat(_3615), asfloat(_3126)));
                                        _8888 = asuint(mad(_3642, asfloat(_3614), asfloat(_3128)));
                                        _8889 = asuint(mad(_3637, _3634, asfloat(_3130)));
                                        _8890 = uint((0u != _3132) && _3176);
                                    }
                                    _3125 = _8886;
                                    _3127 = _8887;
                                    _3129 = _8888;
                                    _3131 = _8889;
                                    _3133 = _8890;
                                }
                                else
                                {
                                    _3125 = _3124;
                                    _3127 = _3126;
                                    _3129 = _3128;
                                    _3131 = _3130;
                                    _3133 = _3132;
                                }
                                uint _3123 = _3122 + 1u;
                                if (_3123 == 8u)
                                {
                                    break;
                                }
                                else
                                {
                                    _3122 = _3123;
                                    _3124 = _3125;
                                    _3126 = _3127;
                                    _3128 = _3129;
                                    _3130 = _3131;
                                    _3132 = _3133;
                                    continue;
                                }
                            }
                            _3659 = _3125;
                            _3660 = _3127;
                            _3661 = _3129;
                            _3662 = _3131;
                            _3663 = asuint(_3091);
                            _3664 = _3133;
                        }
                        else
                        {
                            _3659 = 0u;
                            _3660 = 0u;
                            _3661 = 0u;
                            _3662 = 0u;
                            _3663 = _2985;
                            _3664 = 1u;
                        }
                        float _3665 = asfloat(_3662);
                        bool _3666 = 0.0f < _3665;
                        precise float _3667 = 1.0f / _3665;
                        float _3669 = _3666 ? _3667 : asfloat(_3663);
                        float _3670 = asfloat(_3661);
                        precise float _3671 = _3669 * _3670;
                        bool _3672 = _3669 == 0.0f;
                        float _3676 = _3666 ? ((_3672 || (_3670 == 0.0f)) ? 0.0f : _3671) : _3670;
                        float _3678 = asfloat(_3660);
                        precise float _3679 = _3669 * _3678;
                        float _3683 = _3666 ? ((_3672 || (_3678 == 0.0f)) ? 0.0f : _3679) : _3678;
                        float _3685 = asfloat(_3659);
                        precise float _3686 = _3669 * _3685;
                        float _3690 = _3666 ? ((_3672 || (_3685 == 0.0f)) ? 0.0f : _3686) : _3685;
                        precise float _3692 = (-0.949999988079071044921875f) + _3053;
                        precise float _3696 = 19.999996185302734375f * _3692;
                        uint _3701 = ((0u == _2799) && (0u != _3664)) ? 1065353216u : asuint((_3692 == 0.0f) ? 0.0f : _3696);
                        float _3703 = asfloat(_3701);
                        float _3708 = clamp(((_3701 & 2147483647u) == 0u) ? _3703 : max(_3703, _3703), 0.0f, 1.0f);
                        uint _3821;
                        uint _3822;
                        uint _3823;
                        uint _3824;
                        uint _3825;
                        if ((!(0.0f < _3708)) || (0u != (_2799 | _2963)))
                        {
                            _3821 = _2877;
                            _3822 = _2847;
                            _3823 = asuint(_3690);
                            _3824 = asuint(_3683);
                            _3825 = asuint(_3676);
                        }
                        else
                        {
                            uint _3719 = asuint(asfloat(table_lists.Load<uint>((min((((_119 + 672u) >> 5u) << 2u), 2147483584u) >> 2u) * 4)));
                            bool _3721 = (_3719 >> 31u) != 0u;
                            uint _3735 = _3721 ? (_3719 << 4u) : asuint(asfloat(view_shifts.Load<uint>((min((min(_3719, 2097151u) << 2u), 2147483584u) >> 2u) * 4)));
                            uint _3736 = 8u + _3735;
                            float _3743 = asfloat(heap_ByteAddressBuffer(min((_3721 ? 606783u : _3719), 999999u)).Load<uint>((min(((_3736 < _3735) ? 8u : _3736), 2147483584u) >> 2u) * 4));
                            uint _3744 = 1996u + _2914;
                            uint _3752 = 2000u + _2914;
                            uint _3760 = 2004u + _2914;
                            float _3767 = asfloat(heap_ByteAddressBuffer(_2903).Load<uint>((min(((_3760 < _2914) ? 2004u : _3760), 2147483584u) >> 2u) * 4));
                            precise float _3771 = 1.0f - asfloat(_3049);
                            float4 _3786 = heap_Texture2DArray_float4(min(asuint(asfloat(table_lists.Load<uint>((min((((_119 + 2304u) >> 5u) << 2u), 2147483584u) >> 2u) * 4))), 999999u)).SampleLevel(_43, float3(mad(_3767, _2843, asfloat(heap_ByteAddressBuffer(_2903).Load<uint>((min(((_3744 < _2914) ? 1996u : _3744), 2147483584u) >> 2u) * 4))), mad(_3767, _2846, asfloat(heap_ByteAddressBuffer(_2903).Load<uint>((min(((_3752 < _2914) ? 2000u : _3752), 2147483584u) >> 2u) * 4))), 0.0f), 0.0f);
                            float _3788 = _3786.x;
                            float _3789 = _3786.y;
                            float _3790 = _3786.z;
                            precise float _3791 = 0.886227548122406005859375f * _3771;
                            float _3793 = (_3771 == 0.0f) ? 0.0f : _3791;
                            precise float _3795 = _3793 * _3788;
                            bool _3796 = _3793 == 0.0f;
                            precise float _3800 = _3793 * _3789;
                            precise float _3804 = _3793 * _3790;
                            precise float _3808 = (-0.0f) - _3676;
                            precise float _3810 = (-0.0f) - _3683;
                            precise float _3812 = (-0.0f) - _3690;
                            float _3813 = mad((_3796 || (_3790 == 0.0f)) ? 0.0f : _3804, _3743, _3812);
                            _3821 = asuint(_3813);
                            _3822 = asuint(_3793);
                            _3823 = asuint(mad(_3813, _3708, _3690));
                            _3824 = asuint(mad(mad((_3796 || (_3789 == 0.0f)) ? 0.0f : _3800, _3743, _3810), _3708, _3683));
                            _3825 = asuint(mad(mad((_3796 || (_3788 == 0.0f)) ? 0.0f : _3795, _3743, _3808), _3708, _3676));
                        }
                        float _3826 = asfloat(_3825);
                        precise float _3827 = 0.3183098733425140380859375f * _3826;
                        float _3831 = asfloat(_3824);
                        precise float _3832 = 0.3183098733425140380859375f * _3831;
                        float _3836 = asfloat(_3823);
                        precise float _3837 = 0.3183098733425140380859375f * _3836;
                        _8879 = asuint((_3826 == 0.0f) ? 0.0f : _3827);
                        _8880 = asuint((_3836 == 0.0f) ? 0.0f : _3837);
                        _8881 = asuint((_3831 == 0.0f) ? 0.0f : _3832);
                        _8882 = _3821;
                        _8883 = _3822;
                        _8884 = _2963;
                        _8885 = _3662;
                        _8934 = true;
                    }
                    else
                    {
                        _8879 = _8807;
                        _8880 = _8807;
                        _8881 = _8807;
                        _8882 = _8807;
                        _8883 = _8807;
                        _8884 = _8807;
                        _8885 = _8807;
                        _8934 = false;
                    }
                    _3841 = _8879;
                    _3842 = _8880;
                    _3843 = _8881;
                    _3844 = _8882;
                    _3845 = _8883;
                    _3846 = _8884;
                    _3847 = _8885;
                    _8791 = _8934;
                }
                else
                {
                    _3841 = asuint(_2843);
                    _3842 = asuint(_2864);
                    _3843 = asuint(_2870);
                    _3844 = _2877;
                    _3845 = _2847;
                    _3846 = _2888;
                    _3847 = _2803;
                    _8791 = true;
                }
                uint _8864;
                uint _8867;
                uint _8870;
                uint _8873;
                uint _8876;
                bool _8928;
                if (_8791)
                {
                    uint _4164;
                    uint _4165;
                    uint _4166;
                    uint _4167;
                    uint _4168;
                    if (_2889)
                    {
                        _4164 = _3841;
                        _4165 = _3842;
                        _4166 = _3843;
                        _4167 = _3845;
                        _4168 = _3847;
                    }
                    else
                    {
                        float _3848 = asfloat(_3843);
                        precise float _3849 = 1.02332770824432373046875f * _3848;
                        bool _3850 = _3848 == 0.0f;
                        float _3851 = _3850 ? 0.0f : _3849;
                        float _3852 = asfloat(_3844);
                        precise float _3853 = 1.02332770824432373046875f * _3852;
                        bool _3854 = _3852 == 0.0f;
                        float _3855 = _3854 ? 0.0f : _3853;
                        precise float _3856 = _3848 * _3848;
                        precise float _3857 = 0.858085215091705322265625f * _3848;
                        float _3858 = _3850 ? 0.0f : _3857;
                        uint _3859 = _3846 * 56u;
                        uint _3868 = asuint(asfloat(table_lists.Load<uint>((min((((_63 + 32u) >> 5u) << 2u), 2147483584u) >> 2u) * 4)));
                        bool _3870 = (_3868 >> 31u) != 0u;
                        uint _3881 = _3870 ? (_3868 << 4u) : asuint(asfloat(view_shifts.Load<uint>((min((min(_3868, 2097151u) << 2u), 2147483584u) >> 2u) * 4)));
                        uint _3882 = _3859 + _3881;
                        uint _3885 = min((_3870 ? 606783u : _3868), 999999u);
                        uint _3889 = min(((_3882 < _3881) ? _3859 : _3882), 2147483584u) >> 2u;
                        float4 _3902 = asfloat(uint4(heap_ByteAddressBuffer(_3885).Load<uint>((_3889) * 4), heap_ByteAddressBuffer(_3885).Load<uint>((_3889 + 1u) * 4), heap_ByteAddressBuffer(_3885).Load<uint>((_3889 + 2u) * 4), heap_ByteAddressBuffer(_3885).Load<uint>((_3889 + 3u) * 4)));
                        uint _3904 = asuint(_3902.x);
                        uint _3906 = asuint(_3902.y);
                        uint _3908 = asuint(_3902.z);
                        uint _3910 = asuint(_3902.w);
                        uint _3911 = _3859 + 16u;
                        uint _3912 = _3911 + _3881;
                        uint _3916 = min(((_3912 < _3881) ? _3911 : _3912), 2147483584u) >> 2u;
                        float4 _3929 = asfloat(uint4(heap_ByteAddressBuffer(_3885).Load<uint>((_3916) * 4), heap_ByteAddressBuffer(_3885).Load<uint>((_3916 + 1u) * 4), heap_ByteAddressBuffer(_3885).Load<uint>((_3916 + 2u) * 4), heap_ByteAddressBuffer(_3885).Load<uint>((_3916 + 3u) * 4)));
                        uint _3931 = asuint(_3929.x);
                        uint _3933 = asuint(_3929.y);
                        uint _3935 = asuint(_3929.z);
                        uint _3937 = asuint(_3929.w);
                        uint _3938 = _3859 + 32u;
                        uint _3939 = _3938 + _3881;
                        uint _3943 = min(((_3939 < _3881) ? _3938 : _3939), 2147483584u) >> 2u;
                        float4 _3956 = asfloat(uint4(heap_ByteAddressBuffer(_3885).Load<uint>((_3943) * 4), heap_ByteAddressBuffer(_3885).Load<uint>((_3943 + 1u) * 4), heap_ByteAddressBuffer(_3885).Load<uint>((_3943 + 2u) * 4), heap_ByteAddressBuffer(_3885).Load<uint>((_3943 + 3u) * 4)));
                        uint _3958 = asuint(_3956.x);
                        uint _3960 = asuint(_3956.y);
                        uint _3962 = asuint(_3956.z);
                        uint _3964 = asuint(_3956.w);
                        uint _3965 = _3859 + 48u;
                        uint _3966 = _3965 + _3881;
                        uint _3970 = min(((_3966 < _3881) ? _3965 : _3966), 2147483584u) >> 2u;
                        float2 _3977 = asfloat(uint2(heap_ByteAddressBuffer(_3885).Load<uint>((_3970) * 4), heap_ByteAddressBuffer(_3885).Load<uint>((_3970 + 1u) * 4)));
                        uint _3979 = asuint(_3977.x);
                        uint _3981 = asuint(_3977.y);
                        float _3982 = asfloat(_3842);
                        precise float _3983 = 1.02332770824432373046875f * _3982;
                        bool _3984 = _3982 == 0.0f;
                        float _3985 = _3984 ? 0.0f : _3983;
                        uint _4004 = asuint(asfloat(table_lists.Load<uint>((min((((_119 + 672u) >> 5u) << 2u), 2147483584u) >> 2u) * 4)));
                        bool _4006 = (_4004 >> 31u) != 0u;
                        uint _4020 = _4006 ? (_4004 << 4u) : asuint(asfloat(view_shifts.Load<uint>((min((min(_4004, 2097151u) << 2u), 2147483584u) >> 2u) * 4)));
                        uint _4021 = 8u + _4020;
                        float _4028 = asfloat(heap_ByteAddressBuffer(min((_4006 ? 606783u : _4004), 999999u)).Load<uint>((min(((_4021 < _4020) ? 8u : _4021), 2147483584u) >> 2u) * 4));
                        precise float _4040 = 0.858085215091705322265625f * _3982;
                        float _4041 = _3984 ? 0.0f : _4040;
                        precise float _4042 = (-0.0f) - _3856;
                        float _4043 = mad(_3982, _3982, _4042);
                        precise float _4054 = _4041 * _3852;
                        bool _4055 = _4041 == 0.0f;
                        float _4057 = (_4055 || _3854) ? 0.0f : _4054;
                        precise float _4058 = 0.4290426075458526611328125f * _4043;
                        float _4060 = (_4043 == 0.0f) ? 0.0f : _4058;
                        precise float _4072 = _3858 * _3852;
                        float _4075 = ((_3858 == 0.0f) || _3854) ? 0.0f : _4072;
                        precise float _4076 = _3852 * _3852;
                        precise float _4087 = _4041 * _3848;
                        float _4089 = (_4055 || _3850) ? 0.0f : _4087;
                        float _4090 = mad(_4076, 0.743124902248382568359375f, -0.2477082908153533935546875f);
                        float _4125 = mad(spvUnpackHalf2x16(_3979).x, _4090, mad(spvUnpackHalf2x16(_3962).x, _4089, mad(spvUnpackHalf2x16(_3958).x, _4075, mad(spvUnpackHalf2x16(_3937 >> 16u).x, _4060, mad(spvUnpackHalf2x16(_3935).x, _4057, mad(spvUnpackHalf2x16(_3931).x, _3855, mad(spvUnpackHalf2x16(_3908).x, _3851, mad(spvUnpackHalf2x16(_3906 >> 16u).x, _3985, mad(spvUnpackHalf2x16(_3904).x, 0.886227548122406005859375f, 0.0f)))))))));
                        float _4130 = mad(spvUnpackHalf2x16(_3979 >> 16u).x, _4090, mad(spvUnpackHalf2x16(_3962 >> 16u).x, _4089, mad(spvUnpackHalf2x16(_3960 >> 16u).x, _4060, mad(spvUnpackHalf2x16(_3958 >> 16u).x, _4075, mad(spvUnpackHalf2x16(_3935 >> 16u).x, _4057, mad(spvUnpackHalf2x16(_3931 >> 16u).x, _3855, mad(spvUnpackHalf2x16(_3910 >> 16u).x, _3985, mad(spvUnpackHalf2x16(_3908 >> 16u).x, _3851, mad(spvUnpackHalf2x16(_3904 >> 16u).x, 0.886227548122406005859375f, 0.0f)))))))));
                        float _4134 = mad(spvUnpackHalf2x16(_3981).x, _4090, mad(spvUnpackHalf2x16(_3964 >> 16u).x, _4060, mad(spvUnpackHalf2x16(_3964).x, _4089, mad(spvUnpackHalf2x16(_3960).x, _4075, mad(spvUnpackHalf2x16(_3937).x, _4057, mad(spvUnpackHalf2x16(_3933 >> 16u).x, _3985, mad(spvUnpackHalf2x16(_3933).x, _3855, mad(spvUnpackHalf2x16(_3910).x, _3851, mad(spvUnpackHalf2x16(_3906).x, 0.886227548122406005859375f, 0.0f)))))))));
                        float _4139 = ((asuint(_4125) & 2147483647u) == 0u) ? 0.0f : max(0.0f, _4125);
                        float _4143 = ((asuint(_4130) & 2147483647u) == 0u) ? 0.0f : max(0.0f, _4130);
                        float _4147 = ((asuint(_4134) & 2147483647u) == 0u) ? 0.0f : max(0.0f, _4134);
                        precise float _4148 = _4028 * _4139;
                        bool _4149 = _4028 == 0.0f;
                        precise float _4154 = _4028 * _4143;
                        precise float _4159 = _4028 * _4147;
                        _4164 = asuint((_4149 || (_4139 == 0.0f)) ? 0.0f : _4148);
                        _4165 = asuint((_4149 || (_4147 == 0.0f)) ? 0.0f : _4159);
                        _4166 = asuint((_4149 || (_4143 == 0.0f)) ? 0.0f : _4154);
                        _4167 = _3981;
                        _4168 = _3937;
                    }
                    float _4169 = asfloat(_4166);
                    precise float _4170 = 0.7153999805450439453125f * _4169;
                    float nort_l1 = mad(0.07209999859333038330078125f, asfloat(_4165), mad(0.2125000059604644775390625f, asfloat(_4164), (_4169 == 0.0f) ? 0.0f : _4170));
                    float _4176 = nort_lm_ambient(nort_l1, _2889);
                    precise float _4177 = 1.0f / _345.x;
                    precise float _4178 = 0.999999940395355224609375f * _4176;
                    bool _4179 = _4176 == 0.0f;
                    float4 _4194 = heap_Texture2D_float4(min(asuint(asfloat(table_lists.Load<uint>((min((((_119 + 3136u) >> 5u) << 2u), 2147483584u) >> 2u) * 4))), 999999u)).Load(int3(uint2(0u, 0u), 0u));
                    float _4196 = _4194.x;
                    uint _4198 = min(_329, 2147483584u) >> 2u;
                    float4 _4211 = asfloat(uint4(heap_ByteAddressBuffer(_330).Load<uint>((_4198) * 4), heap_ByteAddressBuffer(_330).Load<uint>((_4198 + 1u) * 4), heap_ByteAddressBuffer(_330).Load<uint>((_4198 + 2u) * 4), heap_ByteAddressBuffer(_330).Load<uint>((_4198 + 3u) * 4)));
                    float _4212 = _4211.x;
                    float _4213 = _4211.y;
                    float _4214 = _4211.z;
                    uint _4215 = asuint(_4214);
                    float _4216 = _4211.w;
                    nort_lm_seen(nort_l1, _4176, _2889, _4196, _4177, _4211);
                    precise float _4218 = 1.0f / mad(_4179 ? 0.0f : _4178, _4196, 1.0f);
                    precise float _4219 = _4218 * _4176;
                    float _4222 = ((_4218 == 0.0f) || _4179) ? 0.0f : _4219;
                    precise float _4223 = _4212 * _4177;
                    bool _4225 = _4177 == 0.0f;
                    float _4228 = clamp(((_4212 == 0.0f) || _4225) ? 0.0f : _4223, 0.0f, 1.0f);
                    precise float _4229 = _4222 * _4177;
                    float _4233 = clamp(((_4222 == 0.0f) || _4225) ? 0.0f : _4229, 0.0f, 1.0f);
                    precise float _4234 = _4228 - _4233;
                    precise float _4235 = _4213 * _4234;
                    float _4239 = ((_4213 == 0.0f) || (_4234 == 0.0f)) ? 0.0f : _4235;
                    bool _4240 = _4233 < _4228;
                    precise float _4241 = _4239 + _4233;
                    float _4242 = _4240 ? _4241 : _4239;
                    precise float _4243 = _4233 * _4228;
                    float _4248 = _4240 ? (((_4233 == 0.0f) || (_4228 == 0.0f)) ? 0.0f : _4243) : _4228;
                    precise float _4249 = 1.0f / _4242;
                    float _4251 = _4240 ? _4249 : asfloat(_4167);
                    precise float _4252 = _4248 * _4251;
                    float _4257 = _4240 ? (((_4248 == 0.0f) || (_4251 == 0.0f)) ? 0.0f : _4252) : _4228;
                    bool _4258 = !_4240;
                    precise float _4259 = 1.00000095367431640625f - _4233;
                    precise float _4262 = 1.0f - _4257;
                    float _4263 = _4258 ? _4262 : _4257;
                    precise float _4264 = (-1.0f) + _4233;
                    float _4265 = _4258 ? _4264 : _4233;
                    precise float _4266 = (_4258 ? _4259 : _4196) - _4242;
                    precise float _4268 = _4265 * _4263;
                    precise float _4274 = 1.0f / (_4258 ? _4266 : _4242);
                    float _4277 = _4258 ? mad(_4258 ? (((_4265 == 0.0f) || (_4263 == 0.0f)) ? 0.0f : _4268) : _4257, _4258 ? _4274 : _4251, 1.0f) : _4257;
                    float _4283 = clamp(((asuint(_4277) & 2147483647u) == 0u) ? _4277 : max(_4277, _4277), 0.0f, 1.0f);
                    float _4284 = asfloat(_2798);
                    precise float _4285 = _425 * _4284;
                    float _4289 = ((_425 == 0.0f) || (_4284 == 0.0f)) ? 0.0f : _4285;
                    precise float _4290 = _4216 * _4283;
                    float _4294 = ((_4216 == 0.0f) || (_4283 == 0.0f)) ? 0.0f : _4290;
                    uint _4295 = asuint(_4294);
                    float _4302 = nort_lm_backlit((((_4215 | _4295) & 2147483647u) == 0u) ? asfloat(_4215 & _4295) : max(_4214, _4294), _4196, _4177, _4211, float3(_2843, _2846, _2849), _2889);
                    precise float _4303 = _4289 * _4302;
                    _8864 = _2794;
                    _8867 = _2795;
                    _8870 = _2796;
                    _8873 = asuint(((_4289 == 0.0f) || (_4302 == 0.0f)) ? 0.0f : _4303);
                    _8876 = _4168;
                    _8928 = true;
                }
                else
                {
                    _8864 = _8807;
                    _8867 = _8807;
                    _8870 = _8807;
                    _8873 = _8807;
                    _8876 = _8807;
                    _8928 = false;
                }
                _8865 = _8864;
                _8868 = _8867;
                _8871 = _8870;
                _8874 = _8873;
                _8877 = _8876;
                _8929 = _8928;
            }
            _8866 = _8865;
            _8869 = _8868;
            _8872 = _8871;
            _8875 = _8874;
            _8878 = _8877;
            _8930 = _8929;
        }
        else
        {
            _8866 = _8807;
            _8869 = _8807;
            _8872 = _8807;
            _8875 = _8807;
            _8878 = _8807;
            _8930 = false;
        }
        _4359 = _8866;
        _4360 = _8869;
        _4361 = _8872;
        _4362 = _8875;
        _4363 = _8878;
        _8783 = _8930;
    }
    else
    {
        _4359 = 0u;
        _4360 = 0u;
        _4361 = 0u;
        _4362 = 0u;
        _4363 = 0u;
        _8783 = true;
    }
    if (_8783)
    {
        uint _4364 = _66 * 16u;
        uint _4373 = asuint(asfloat(table_lists.Load<uint>((min((((_63 + 192u) >> 5u) << 2u), 2147483584u) >> 2u) * 4)));
        uint _4385 = ((_4373 >> 31u) != 0u) ? (_4373 << 4u) : asuint(asfloat(view_shifts.Load<uint>((min((min(_4373, 2097151u) << 2u), 2147483584u) >> 2u) * 4)));
        uint _4386 = _4364 + _4385;
        uint _4389 = min(_4373, 999999u);
        uint _4394 = min(((_4386 < _4385) ? _4364 : _4386), 2147483584u) >> 2u;
        heap_RWByteAddressBuffer(_4389).Store((_4394) * 4, _4359.x);
        heap_RWByteAddressBuffer(_4389).Store((_4394 + 1u) * 4, _4360.x);
        heap_RWByteAddressBuffer(_4389).Store((_4394 + 2u) * 4, _4361.x);
        heap_RWByteAddressBuffer(_4389).Store((_4394 + 3u) * 4, _4362.x);
        uint _8483;
        uint _8484;
        uint _8485;
        uint _8486;
        bool _8795;
        if (int(asuint(asfloat(heap_ByteAddressBuffer(_88).Load<uint>((min(((_109 < _102) ? 4u : _109), 2147483584u) >> 2u) * 4)))) > int(_66))
        {
            nort_lm_emitter();
            uint _4403 = _66 * 128u;
            uint _4404 = _4403 + 88u;
            uint _4413 = asuint(asfloat(table_lists.Load<uint>((min((((_63 + 128u) >> 5u) << 2u), 2147483584u) >> 2u) * 4)));
            bool _4415 = (_4413 >> 31u) != 0u;
            uint _4426 = _4415 ? (_4413 << 4u) : asuint(asfloat(view_shifts.Load<uint>((min((min(_4413, 2097151u) << 2u), 2147483584u) >> 2u) * 4)));
            uint _4427 = _4404 + _4426;
            uint _4430 = min((_4415 ? 606783u : _4413), 999999u);
            uint _4434 = min(((_4427 < _4426) ? _4404 : _4427), 2147483584u) >> 2u;
            uint _4444 = _4403 + 112u;
            uint _4445 = _4444 + _4426;
            uint _4453 = asuint(asfloat(heap_ByteAddressBuffer(_4430).Load<uint>((min(((_4445 < _4426) ? _4444 : _4445), 2147483584u) >> 2u) * 4)));
            uint _4454 = _4403 + 116u;
            uint _4455 = _4454 + _4426;
            uint _4464 = _4403 + 120u;
            uint _4465 = _4464 + _4426;
            uint _4474 = _4403 + _4426;
            uint _4478 = min(((_4474 < _4426) ? _4403 : _4474), 2147483584u) >> 2u;
            float3 _4488 = asfloat(uint3(heap_ByteAddressBuffer(_4430).Load<uint>((_4478) * 4), heap_ByteAddressBuffer(_4430).Load<uint>((_4478 + 1u) * 4), heap_ByteAddressBuffer(_4430).Load<uint>((_4478 + 2u) * 4)));
            float _4489 = _4488.x;
            uint _4490 = asuint(_4489);
            float _4491 = _4488.y;
            uint _4492 = asuint(_4491);
            float _4493 = _4488.z;
            uint _4494 = asuint(_4493);
            uint _4495 = _4403 + 16u;
            uint _4496 = _4495 + _4426;
            uint _4500 = min(((_4496 < _4426) ? _4495 : _4496), 2147483584u) >> 2u;
            float3 _4510 = asfloat(uint3(heap_ByteAddressBuffer(_4430).Load<uint>((_4500) * 4), heap_ByteAddressBuffer(_4430).Load<uint>((_4500 + 1u) * 4), heap_ByteAddressBuffer(_4430).Load<uint>((_4500 + 2u) * 4)));
            float _4511 = _4510.x;
            float _4512 = _4510.y;
            float _4513 = _4510.z;
            uint _4514 = _4403 + 32u;
            uint _4515 = _4514 + _4426;
            uint _4519 = min(((_4515 < _4426) ? _4514 : _4515), 2147483584u) >> 2u;
            float3 _4529 = asfloat(uint3(heap_ByteAddressBuffer(_4430).Load<uint>((_4519) * 4), heap_ByteAddressBuffer(_4430).Load<uint>((_4519 + 1u) * 4), heap_ByteAddressBuffer(_4430).Load<uint>((_4519 + 2u) * 4)));
            float _4530 = _4529.x;
            float _4531 = _4529.y;
            float _4532 = _4529.z;
            uint _4533 = _4403 + 44u;
            uint _4534 = _4533 + _4426;
            float _4541 = asfloat(heap_ByteAddressBuffer(_4430).Load<uint>((min(((_4534 < _4426) ? _4533 : _4534), 2147483584u) >> 2u) * 4));
            uint _4542 = _4403 + 64u;
            uint _4543 = _4542 + _4426;
            uint _4551 = asuint(asfloat(heap_ByteAddressBuffer(_4430).Load<uint>((min(((_4543 < _4426) ? _4542 : _4543), 2147483584u) >> 2u) * 4)));
            uint _4552 = _4403 + 80u;
            uint _4553 = _4552 + _4426;
            uint _4557 = min(((_4553 < _4426) ? _4552 : _4553), 2147483584u) >> 2u;
            precise float _4579 = (-1.0f) + heap_Texture2D_float4(NonUniformResourceIndex(min(min(((asuint(asfloat(heap_ByteAddressBuffer(_4430).Load<uint>((min(((_4465 < _4426) ? _4464 : _4465), 2147483584u) >> 2u) * 4))) << 5u) >> 5u), 606782u), 999999u))).SampleLevel(_42, float2(asfloat(uint2(heap_ByteAddressBuffer(_4430).Load<uint>((_4434) * 4), heap_ByteAddressBuffer(_4430).Load<uint>((_4434 + 1u) * 4)))), 0.0f).x;
            uint _4588 = asuint(asfloat(table_lists.Load<uint>((min((((_63 + 288u) >> 5u) << 2u), 2147483584u) >> 2u) * 4)));
            bool _4590 = (_4588 >> 31u) != 0u;
            uint _4593 = _4590 ? (_4588 << 4u) : 0u;
            uint _4594 = min((_4590 ? 606783u : _4588), 999999u);
            uint _4599 = min((_4593 + 16u), 2147483584u) >> 2u;
            float3 _4609 = asfloat(uint3(heap_ByteAddressBuffer(_4594).Load<uint>((_4599) * 4), heap_ByteAddressBuffer(_4594).Load<uint>((_4599 + 1u) * 4), heap_ByteAddressBuffer(_4594).Load<uint>((_4599 + 2u) * 4)));
            float _4611 = _4609.y;
            float _4613 = mad(_4609.z, _4579, 1.0f);
            precise float _4614 = _4613 * _4541;
            float _4618 = ((_4613 == 0.0f) || (_4541 == 0.0f)) ? 0.0f : _4614;
            uint _4619 = asuint(_4618);
            float4 _4626 = heap_Texture2D_float4(NonUniformResourceIndex(min(min(((asuint(asfloat(heap_ByteAddressBuffer(_4430).Load<uint>((min(((_4455 < _4426) ? _4454 : _4455), 2147483584u) >> 2u) * 4))) << 5u) >> 5u), 606782u), 999999u))).SampleLevel(_42, float2(asfloat(uint2(heap_ByteAddressBuffer(_4430).Load<uint>((_4557) * 4), heap_ByteAddressBuffer(_4430).Load<uint>((_4557 + 1u) * 4)))), 0.0f);
            precise float _4631 = (-1.0f) + _4626.y;
            precise float _4632 = (-1.0f) + _4626.x;
            precise float _4633 = (-1.0f) + _4626.z;
            float _4635 = mad(_4611, _4631, 1.0f);
            float _4636 = mad(_4611, _4632, 1.0f);
            float _4637 = mad(_4611, _4633, 1.0f);
            bool _4639 = 0u == (64u & _4551);
            precise float _4640 = _4637 * _4532;
            float _4645 = _4639 ? (((_4637 == 0.0f) || (_4532 == 0.0f)) ? 0.0f : _4640) : _4532;
            uint _4646 = asuint(_4645);
            precise float _4647 = _4636 * _4530;
            float _4652 = _4639 ? (((_4636 == 0.0f) || (_4530 == 0.0f)) ? 0.0f : _4647) : _4530;
            uint _4653 = asuint(_4652);
            precise float _4654 = _4635 * _4531;
            bool _4655 = _4635 == 0.0f;
            float _4659 = _4639 ? ((_4655 || (_4531 == 0.0f)) ? 0.0f : _4654) : _4531;
            uint _4660 = asuint(_4659);
            bool _4662 = !_4639;
            precise float _4663 = 0.7153999805450439453125f * _4635;
            float _4668 = asfloat(_4639 ? 1065353216u : asuint(_4637));
            float _4670 = _4662 ? mad(0.07209999859333038330078125f, _4668, _4662 ? mad(0.2125000059604644775390625f, _4636, _4662 ? (_4655 ? 0.0f : _4663) : _4635) : _4635) : _4635;
            uint _4671 = asuint(_4670);
            precise float _4680 = 1.0f / (_4662 ? ((((1036831949u | _4671) & 2147483647u) == 0u) ? asfloat(1036831949u & _4671) : max(0.100000001490116119384765625f, _4670)) : _4668);
            float _4681 = _4662 ? _4680 : _4668;
            bool _4683 = 0u == (256u & _4551);
            uint _6928;
            uint _6929;
            uint _6930;
            uint _6931;
            uint _6932;
            uint _6933;
            uint _6934;
            uint _6935;
            uint _6936;
            uint _6937;
            bool _8797;
            if (_4683)
            {
                bool _4685 = 0u == (128u & _4551);
                precise float _4686 = _4681 * _4618;
                bool _4687 = _4681 == 0.0f;
                bool _4688 = _4618 == 0.0f;
                uint _8831;
                uint _8833;
                uint _8835;
                uint _8837;
                uint _8839;
                uint _8841;
                uint _8843;
                uint _8845;
                uint _8847;
                uint _8849;
                bool _8939;
                if (_4685)
                {
                    _8831 = _4619;
                    _8833 = _4453;
                    _8835 = _4653;
                    _8837 = _4660;
                    _8839 = _4646;
                    _8841 = asuint(_4685 ? ((_4687 || _4688) ? 0.0f : _4686) : _4670);
                    _8843 = _4490;
                    _8845 = _4492;
                    _8847 = _4494;
                    _8849 = _4551;
                    _8939 = true;
                }
                else
                {
                    uint _4701 = asuint(asfloat(table_lists.Load<uint>((min((((_119 + 704u) >> 5u) << 2u), 2147483584u) >> 2u) * 4)));
                    bool _4703 = (_4701 >> 31u) != 0u;
                    uint _4706 = min((_4703 ? 606783u : _4701), 999999u);
                    uint _4717 = _4703 ? (_4701 << 4u) : asuint(asfloat(view_shifts.Load<uint>((min((min(_4701, 2097151u) << 2u), 2147483584u) >> 2u) * 4)));
                    uint _4718 = 580u + _4717;
                    uint _4726 = 584u + _4717;
                    uint _4742 = asuint(asfloat(table_lists.Load<uint>((min((((_63 + 224u) >> 5u) << 2u), 2147483584u) >> 2u) * 4)));
                    bool _4744 = (_4742 >> 31u) != 0u;
                    uint _4747 = _4744 ? (_4742 << 4u) : 0u;
                    uint _4748 = min((_4744 ? 606783u : _4742), 999999u);
                    uint _4753 = min((_4747 + 560u), 2147483584u) >> 2u;
                    float4 _4766 = asfloat(uint4(heap_ByteAddressBuffer(_4748).Load<uint>((_4753) * 4), heap_ByteAddressBuffer(_4748).Load<uint>((_4753 + 1u) * 4), heap_ByteAddressBuffer(_4748).Load<uint>((_4753 + 2u) * 4), heap_ByteAddressBuffer(_4748).Load<uint>((_4753 + 3u) * 4)));
                    float _4767 = _4766.x;
                    uint _4779 = asuint(asfloat(table_lists.Load<uint>((min((((_63 + 256u) >> 5u) << 2u), 2147483584u) >> 2u) * 4)));
                    bool _4781 = (_4779 >> 31u) != 0u;
                    uint _4785 = min((_4781 ? 606783u : _4779), 999999u);
                    uint _4790 = min(((_4781 ? (_4779 << 4u) : 0u) + 192u), 2147483584u) >> 2u;
                    float3 _4800 = asfloat(uint3(heap_ByteAddressBuffer(_4785).Load<uint>((_4790) * 4), heap_ByteAddressBuffer(_4785).Load<uint>((_4790 + 1u) * 4), heap_ByteAddressBuffer(_4785).Load<uint>((_4790 + 2u) * 4)));
                    uint _4806 = min((_4747 + 528u), 2147483584u) >> 2u;
                    float4 _4819 = asfloat(uint4(heap_ByteAddressBuffer(_4748).Load<uint>((_4806) * 4), heap_ByteAddressBuffer(_4748).Load<uint>((_4806 + 1u) * 4), heap_ByteAddressBuffer(_4748).Load<uint>((_4806 + 2u) * 4), heap_ByteAddressBuffer(_4748).Load<uint>((_4806 + 3u) * 4)));
                    float _4820 = _4819.x;
                    uint _4826 = min((_4747 + 544u), 2147483584u) >> 2u;
                    float4 _4839 = asfloat(uint4(heap_ByteAddressBuffer(_4748).Load<uint>((_4826) * 4), heap_ByteAddressBuffer(_4748).Load<uint>((_4826 + 1u) * 4), heap_ByteAddressBuffer(_4748).Load<uint>((_4826 + 2u) * 4), heap_ByteAddressBuffer(_4748).Load<uint>((_4826 + 3u) * 4)));
                    float _4840 = _4839.x;
                    precise float _4844 = _4800.x + _4489;
                    precise float _4845 = _4800.y + _4491;
                    precise float _4846 = _4800.z + _4493;
                    precise float _4847 = _4820 * _4844;
                    bool _4849 = _4844 == 0.0f;
                    precise float _4852 = _4840 * _4844;
                    precise float _4856 = _4767 * _4844;
                    float _4865 = mad(_4766.z, _4846, mad(_4766.y, _4845, ((_4767 == 0.0f) || _4849) ? 0.0f : _4856));
                    precise float _4867 = _4819.w + mad(_4819.z, _4846, mad(_4819.y, _4845, ((_4820 == 0.0f) || _4849) ? 0.0f : _4847));
                    precise float _4868 = _4839.w + mad(_4839.z, _4846, mad(_4839.y, _4845, ((_4840 == 0.0f) || _4849) ? 0.0f : _4852));
                    precise float _4869 = _4766.w + _4865;
                    float _4870 = mad(_4867, 2.0f, -1.0f);
                    uint _4871 = asuint(_4870);
                    float _4872 = mad(_4868, 2.0f, -1.0f);
                    uint _4873 = asuint(_4872);
                    uint _4878 = 2147483647u & _4871;
                    uint _4879 = 2147483647u & _4873;
                    bool _4880 = (abs(_4872) > 1.0f) || (abs(_4870) > 1.0f);
                    uint _4922;
                    uint _4923;
                    uint _4924;
                    uint _4925;
                    if (_4880)
                    {
                        _4922 = _4880 ? 1065353216u : asuint(_4865);
                        _4923 = _4880 ? 0u : _4871;
                        _4924 = _4880 ? 0u : _4873;
                        _4925 = _4880 ? 0u : _4363;
                    }
                    else
                    {
                        float4 _4899 = heap_Texture2D_float4(min(asuint(asfloat(table_lists.Load<uint>((min((((_119 + 3744u) >> 5u) << 2u), 2147483584u) >> 2u) * 4))), 999999u)).SampleLevel(_43, float2(_4867, _4868), 1.0f);
                        precise float _4916 = (-0.89999997615814208984375f) + ((((_4878 | _4879) & 2147483647u) == 0u) ? asfloat(_4878 & _4879) : max(asfloat(_4878), asfloat(_4879)));
                        precise float _4917 = 10.0f * _4916;
                        _4922 = asuint(clamp((_4916 == 0.0f) ? 0.0f : _4917, 0.0f, 1.0f));
                        _4923 = asuint(_4899.x);
                        _4924 = asuint(_4899.y);
                        _4925 = asuint(_4899.z);
                    }
                    uint _4934 = asuint(asfloat(table_lists.Load<uint>((min((((_119 + 672u) >> 5u) << 2u), 2147483584u) >> 2u) * 4)));
                    bool _4936 = (_4934 >> 31u) != 0u;
                    uint _4950 = _4936 ? (_4934 << 4u) : asuint(asfloat(view_shifts.Load<uint>((min((min(_4934, 2097151u) << 2u), 2147483584u) >> 2u) * 4)));
                    uint _4951 = 8u + _4950;
                    float _4958 = asfloat(heap_ByteAddressBuffer(min((_4936 ? 606783u : _4934), 999999u)).Load<uint>((min(((_4951 < _4950) ? 8u : _4951), 2147483584u) >> 2u) * 4));
                    uint _4959 = 248u + _4717;
                    float _4966 = asfloat(heap_ByteAddressBuffer(_4706).Load<uint>((min(((_4959 < _4717) ? 248u : _4959), 2147483584u) >> 2u) * 4));
                    uint _4967 = 1996u + _4717;
                    uint _4975 = 2000u + _4717;
                    uint _4983 = 2004u + _4717;
                    float _4990 = asfloat(heap_ByteAddressBuffer(_4706).Load<uint>((min(((_4983 < _4717) ? 2004u : _4983), 2147483584u) >> 2u) * 4));
                    uint _4991 = _4403 + 60u;
                    uint _4992 = _4991 + _4426;
                    float _4999 = asfloat(heap_ByteAddressBuffer(_4430).Load<uint>((min(((_4992 < _4426) ? _4991 : _4992), 2147483584u) >> 2u) * 4));
                    uint _5000 = _4403 + 108u;
                    uint _5001 = _5000 + _4426;
                    float _5008 = asfloat(heap_ByteAddressBuffer(_4430).Load<uint>((min(((_5001 < _4426) ? _5000 : _5001), 2147483584u) >> 2u) * 4));
                    precise float _5011 = (-0.0f) - asfloat(_4923);
                    float _5012 = mad(asfloat(_4924), _4869, _5011);
                    precise float _5014 = 0.00012500000593718141317367553710938f * _4493;
                    float _5020 = ((asuint(_5012) & 2147483647u) == 0u) ? 0.0f : max(0.0f, _5012);
                    float _5022 = log2((_4493 == 0.0f) ? 0.0f : _5014);
                    uint _5025 = _4925 | asuint(_5020);
                    float _5029 = ((_5025 & 2147483647u) == 0u) ? asfloat(_5025) : min(asfloat(_4925), _5020);
                    float _5030 = mad(_4990, _4844, asfloat(heap_ByteAddressBuffer(_4706).Load<uint>((min(((_4967 < _4717) ? 1996u : _4967), 2147483584u) >> 2u) * 4)));
                    float _5031 = mad(_4990, _4845, asfloat(heap_ByteAddressBuffer(_4706).Load<uint>((min(((_4975 < _4717) ? 2000u : _4975), 2147483584u) >> 2u) * 4)));
                    precise float _5032 = (-1.44269502162933349609375f) * _5029;
                    uint _5044 = min(asuint(asfloat(table_lists.Load<uint>((min((((_119 + 2304u) >> 5u) << 2u), 2147483584u) >> 2u) * 4))), 999999u);
                    float4 _5049 = heap_Texture2DArray_float4(_5044).SampleLevel(_43, float3(_5030, _5031, 0.0f), 0.0f);
                    float _5052 = _5049.y;
                    float _5053 = _5049.z;
                    float _5054 = _5049.w;
                    precise float _5055 = 0.25f * _5022;
                    float4 _5073 = heap_Texture1D_float4(min(asuint(asfloat(table_lists.Load<uint>((min((((_119 + 4896u) >> 5u) << 2u), 2147483584u) >> 2u) * 4))), 999999u)).SampleLevel(_43, exp2((_5022 == 0.0f) ? 0.0f : _5055), 0.0f);
                    float _5074 = _5073.x;
                    float _5075 = _5073.y;
                    float _5076 = _5073.z;
                    precise float _5077 = exp2((_5029 == 0.0f) ? 0.0f : _5032) + asfloat(heap_ByteAddressBuffer(_4706).Load<uint>((min(((_4726 < _4717) ? 584u : _4726), 2147483584u) >> 2u) * 4));
                    float _5078 = clamp(_5077, 0.0f, 1.0f);
                    uint _5079 = _4403 + 28u;
                    uint _5080 = _5079 + _4426;
                    float _5087 = asfloat(heap_ByteAddressBuffer(_4430).Load<uint>((min(((_5080 < _4426) ? _5079 : _5080), 2147483584u) >> 2u) * 4));
                    precise float _5088 = _4999 * _4511;
                    bool _5089 = _4999 == 0.0f;
                    float _5092 = (_5089 || (_4511 == 0.0f)) ? 0.0f : _5088;
                    precise float _5093 = _4999 * _4512;
                    float _5096 = (_5089 || (_4512 == 0.0f)) ? 0.0f : _5093;
                    precise float _5097 = _4999 * _4513;
                    float _5100 = (_5089 || (_4513 == 0.0f)) ? 0.0f : _5097;
                    precise float _5101 = 1.02332770824432373046875f * _5092;
                    bool _5102 = _5092 == 0.0f;
                    float _5103 = _5102 ? 0.0f : _5101;
                    precise float _5104 = 1.02332770824432373046875f * _5096;
                    bool _5105 = _5096 == 0.0f;
                    float _5106 = _5105 ? 0.0f : _5104;
                    precise float _5107 = _5096 * _5096;
                    float4 _5108 = heap_Texture2DArray_float4(_5044).SampleLevel(_43, float3(_5030, _5031, 3.0f), 0.0f);
                    precise float _5114 = (-0.0f) - _5107;
                    float _5115 = mad(_5092, _5092, _5114);
                    precise float _5116 = 0.858085215091705322265625f * _5096;
                    float _5117 = _5105 ? 0.0f : _5116;
                    precise float _5118 = _5054 * _5103;
                    float4 _5123 = heap_Texture2DArray_float4(_5044).SampleLevel(_43, float3(_5030, _5031, 1.0f), 0.0f);
                    float4 _5129 = heap_Texture2DArray_float4(_5044).SampleLevel(_43, float3(_5030, _5031, 2.0f), 0.0f);
                    precise float _5135 = 0.886227548122406005859375f * _5052;
                    precise float _5138 = 0.886227548122406005859375f * _5053;
                    precise float _5142 = 1.02332770824432373046875f * _5100;
                    bool _5143 = _5100 == 0.0f;
                    float _5144 = _5143 ? 0.0f : _5142;
                    precise float _5146 = 0.858085215091705322265625f * _5092;
                    float _5147 = _5102 ? 0.0f : _5146;
                    precise float _5148 = _5147 * _5100;
                    float _5151 = ((_5147 == 0.0f) || _5143) ? 0.0f : _5148;
                    precise float _5159 = 0.4290426075458526611328125f * _5115;
                    float _5161 = (_5115 == 0.0f) ? 0.0f : _5159;
                    uint _5164 = _4403 + 56u;
                    uint _5165 = _5164 + _4426;
                    float _5172 = asfloat(heap_ByteAddressBuffer(_4430).Load<uint>((min(((_5165 < _4426) ? _5164 : _5165), 2147483584u) >> 2u) * 4));
                    float4 _5174 = heap_Texture2DArray_float4(_5044).SampleLevel(_43, float3(_5030, _5031, 5.0f), 0.0f);
                    float4 _5180 = heap_Texture2DArray_float4(_5044).SampleLevel(_43, float3(_5030, _5031, 4.0f), 0.0f);
                    float4 _5186 = heap_Texture2DArray_float4(_5044).SampleLevel(_43, float3(_5030, _5031, 6.0f), 0.0f);
                    precise float _5193 = _5117 * _5092;
                    bool _5194 = _5117 == 0.0f;
                    float _5196 = (_5194 || _5102) ? 0.0f : _5193;
                    precise float _5198 = _5117 * _5100;
                    float _5200 = (_5194 || _5143) ? 0.0f : _5198;
                    uint _5210 = asuint(asfloat(table_lists.Load<uint>((min(((_63 >> 5u) << 2u), 2147483584u) >> 2u) * 4)));
                    bool _5212 = (_5210 >> 31u) != 0u;
                    uint _5215 = min((_5212 ? 606783u : _5210), 999999u);
                    uint _5226 = _5212 ? (_5210 << 4u) : asuint(asfloat(view_shifts.Load<uint>((min((min(_5210, 2097151u) << 2u), 2147483584u) >> 2u) * 4)));
                    uint _5227 = 300u + _5226;
                    float _5234 = asfloat(heap_ByteAddressBuffer(_5215).Load<uint>((min(((_5227 < _5226) ? 300u : _5227), 2147483584u) >> 2u) * 4));
                    uint _5235 = 304u + _5226;
                    float _5242 = asfloat(heap_ByteAddressBuffer(_5215).Load<uint>((min(((_5235 < _5226) ? 304u : _5235), 2147483584u) >> 2u) * 4));
                    uint _5243 = 308u + _5226;
                    float _5250 = asfloat(heap_ByteAddressBuffer(_5215).Load<uint>((min(((_5243 < _5226) ? 308u : _5243), 2147483584u) >> 2u) * 4));
                    precise float _5251 = _5100 * _5100;
                    precise float _5252 = asfloat(heap_ByteAddressBuffer(_4706).Load<uint>((min(((_4718 < _4717) ? 580u : _4718), 2147483584u) >> 2u) * 4)) - _5078;
                    uint _5253 = 3u & _4551;
                    bool _5254 = 1.0f > _5087;
                    float _5255 = mad(_5251, 0.743124902248382568359375f, -0.2477082908153533935546875f);
                    float _5257 = mad(_5252, asfloat(_4922), _5078);
                    bool _5258 = 2u == _5253;
                    precise float _5259 = _4966 * _5257;
                    float _5263 = ((_4966 == 0.0f) || (_5257 == 0.0f)) ? 0.0f : _5259;
                    precise float _5264 = _5242 * _5263;
                    bool _5266 = _5263 == 0.0f;
                    float _5268 = ((_5242 == 0.0f) || _5266) ? 0.0f : _5264;
                    precise float _5269 = _5234 * _5263;
                    float _5272 = ((_5234 == 0.0f) || _5266) ? 0.0f : _5269;
                    precise float _5273 = _5250 * _5263;
                    float _5276 = ((_5250 == 0.0f) || _5266) ? 0.0f : _5273;
                    bool _5277 = 0.0f < _5172;
                    float _5285 = mad(_5186.x, _5255, mad(_5174.x, _5196, mad(_5180.x, _5200, mad(_5108.w, _5161, mad(_5108.x, _5151, mad(_5129.x, _5144, mad(_5123.x, _5106, mad(0.886227548122406005859375f, _5049.x, ((_5054 == 0.0f) || (_5103 == 0.0f)) ? 0.0f : _5118))))))));
                    precise float _5287 = _5268 * _5075;
                    float _5291 = ((_5268 == 0.0f) || (_5075 == 0.0f)) ? 0.0f : _5287;
                    float _5292 = mad(_5186.y, _5255, mad(_5174.y, _5196, mad(_5180.w, _5161, mad(_5180.y, _5200, mad(_5108.y, _5151, mad(_5129.y, _5144, mad(_5123.w, _5103, mad(_5123.y, _5106, (_5052 == 0.0f) ? 0.0f : _5135))))))));
                    precise float _5293 = _4958 * _5285;
                    bool _5294 = _4958 == 0.0f;
                    float _5297 = (_5294 || (_5285 == 0.0f)) ? 0.0f : _5293;
                    float _5299 = mad(_5186.z, _5255, mad(_5174.w, _5161, mad(_5174.z, _5196, mad(_5180.z, _5200, mad(_5108.z, _5151, mad(_5129.w, _5103, mad(_5129.z, _5144, mad(_5123.z, _5106, (_5053 == 0.0f) ? 0.0f : _5138))))))));
                    precise float _5300 = _4958 * _5292;
                    float _5303 = (_5294 || (_5292 == 0.0f)) ? 0.0f : _5300;
                    float _5308 = ((asuint(_5297) & 2147483647u) == 0u) ? 0.0f : max(0.0f, _5297);
                    precise float _5309 = _4958 * _5299;
                    float _5312 = (_5294 || (_5299 == 0.0f)) ? 0.0f : _5309;
                    precise float _5314 = _5272 * _5074;
                    float _5318 = ((_5272 == 0.0f) || (_5074 == 0.0f)) ? 0.0f : _5314;
                    precise float _5319 = _5291 * _5291;
                    float _5323 = ((asuint(_5303) & 2147483647u) == 0u) ? 0.0f : max(0.0f, _5303);
                    precise float _5324 = _5308 * _5308;
                    float _5328 = ((asuint(_5312) & 2147483647u) == 0u) ? 0.0f : max(0.0f, _5312);
                    precise float _5329 = _5276 * _5076;
                    float _5333 = ((_5276 == 0.0f) || (_5076 == 0.0f)) ? 0.0f : _5329;
                    float _5338 = sqrt(mad(_5333, _5333, mad(_5318, _5318, _5319)));
                    uint _5339 = asuint(_5338);
                    float _5340 = sqrt(mad(_5328, _5328, mad(_5323, _5323, _5324)));
                    precise float _5341 = _5340 * _5008;
                    bool _5343 = _5008 == 0.0f;
                    float _5345 = ((_5340 == 0.0f) || _5343) ? 0.0f : _5341;
                    uint _5346 = asuint(_5345);
                    precise float _5361 = 1.0f / ((((953267991u | _5339) & 2147483647u) == 0u) ? asfloat(953267991u & _5339) : max(9.9999997473787516355514526367188e-05f, _5338));
                    precise float _5362 = 1.0f / ((((953267991u | _5346) & 2147483647u) == 0u) ? asfloat(953267991u & _5346) : max(9.9999997473787516355514526367188e-05f, _5345));
                    precise float _5363 = _5333 * _5361;
                    bool _5365 = _5361 == 0.0f;
                    precise float _5369 = _5291 * _5361;
                    precise float _5374 = _5318 * _5361;
                    precise float _5379 = _5328 * _5362;
                    bool _5381 = _5362 == 0.0f;
                    precise float _5385 = _5323 * _5362;
                    precise float _5390 = _5308 * _5362;
                    float _5393 = ((_5308 == 0.0f) || _5381) ? 0.0f : _5390;
                    uint _6440;
                    uint _6441;
                    uint _6442;
                    uint _6443;
                    bool _8799;
                    if (_5277 ? false : (_5258 ? (!_5254) : true))
                    {
                        _6440 = _4551;
                        _6441 = 0u;
                        _6442 = 0u;
                        _6443 = 0u;
                        _8799 = true;
                    }
                    else
                    {
                        uint _5397 = 1000u + _4717;
                        float _5404 = asfloat(heap_ByteAddressBuffer(_4706).Load<uint>((min(((_5397 < _4717) ? 1000u : _5397), 2147483584u) >> 2u) * 4));
                        uint _5405 = 1600u + _4717;
                        float _5412 = asfloat(heap_ByteAddressBuffer(_4706).Load<uint>((min(((_5405 < _4717) ? 1600u : _5405), 2147483584u) >> 2u) * 4));
                        uint _5413 = 1668u + _4717;
                        uint _5421 = 1672u + _4717;
                        uint _5429 = 1676u + _4717;
                        uint _5437 = 1680u + _4717;
                        uint _5445 = 512u & _4551;
                        precise float _5446 = _5404 * _5092;
                        bool _5447 = _5404 == 0.0f;
                        precise float _5450 = _5404 * _5100;
                        uint _5454 = asuint(mad(_5412, _4844, asfloat(heap_ByteAddressBuffer(_4706).Load<uint>((min(((_5413 < _4717) ? 1668u : _5413), 2147483584u) >> 2u) * 4))));
                        uint _5456 = asuint(mad(_5412, _4845, asfloat(heap_ByteAddressBuffer(_4706).Load<uint>((min(((_5421 < _4717) ? 1672u : _5421), 2147483584u) >> 2u) * 4))));
                        uint _5458 = asuint(mad(asfloat(heap_ByteAddressBuffer(_4706).Load<uint>((min(((_5437 < _4717) ? 1680u : _5437), 2147483584u) >> 2u) * 4)), _4846, asfloat(heap_ByteAddressBuffer(_4706).Load<uint>((min(((_5429 < _4717) ? 1676u : _5429), 2147483584u) >> 2u) * 4))));
                        uint _5461;
                        _5461 = 0u;
                        bool _8801;
                        uint _5459 = 0u;
                        uint _5463 = _5458;
                        uint _5465 = _5456;
                        uint _5467 = _5454;
                        float _5469;
                        float _5472;
                        float _5475;
                        uint _5478;
                        uint _5479;
                        uint _5480;
                        bool _5483;
                        for (;;)
                        {
                            _5469 = asfloat(_5467);
                            _5472 = asfloat(_5465);
                            _5475 = asfloat(_5463);
                            _5478 = 2147483647u & _5467;
                            _5479 = 2147483647u & _5465;
                            _5480 = 2147483647u & _5463;
                            _5483 = (abs(_5475) >= 1.0f) ? false : ((abs(_5472) >= 1.0f) ? false : (!(abs(_5469) >= 1.0f)));
                            uint _5496;
                            if (_5483)
                            {
                                _5496 = 0u;
                            }
                            else
                            {
                                uint _5484 = 1840u + _4717;
                                _5496 = ((asuint(asfloat(heap_ByteAddressBuffer(_4706).Load<uint>((min(((_5484 < _4717) ? 1840u : _5484), 2147483584u) >> 2u) * 4))) + 4294967295u) > _5461) ? 4294967295u : 0u;
                            }
                            if (4294967295u == _5496)
                            {
                                uint _5462 = _5461 + 1u;
                                uint _6390 = _5462 << 4u;
                                uint _6391 = _6390 + 1600u;
                                uint _6392 = _6390 + 1668u;
                                uint _6393 = _6391 + _4717;
                                float _6400 = asfloat(heap_ByteAddressBuffer(_4706).Load<uint>((min(((_6393 < _4717) ? _6391 : _6393), 2147483584u) >> 2u) * 4));
                                uint _6401 = _6392 + _4717;
                                uint _6409 = _6392 + 4u;
                                uint _6410 = _6409 + _4717;
                                uint _6418 = _6392 + 8u;
                                uint _6419 = _6418 + _4717;
                                uint _6427 = _6392 + 12u;
                                uint _6428 = _6427 + _4717;
                                uint _5460 = _5459 + 1u;
                                if (_5460 < 4096u)
                                {
                                    _5459 = _5460;
                                    _5461 = _5462;
                                    _5463 = asuint(mad(asfloat(heap_ByteAddressBuffer(_4706).Load<uint>((min(((_6428 < _4717) ? _6427 : _6428), 2147483584u) >> 2u) * 4)), _4846, asfloat(heap_ByteAddressBuffer(_4706).Load<uint>((min(((_6419 < _4717) ? _6418 : _6419), 2147483584u) >> 2u) * 4))));
                                    _5465 = asuint(mad(_6400, _4845, asfloat(heap_ByteAddressBuffer(_4706).Load<uint>((min(((_6410 < _4717) ? _6409 : _6410), 2147483584u) >> 2u) * 4))));
                                    _5467 = asuint(mad(_6400, _4844, asfloat(heap_ByteAddressBuffer(_4706).Load<uint>((min(((_6401 < _4717) ? _6392 : _6401), 2147483584u) >> 2u) * 4))));
                                    continue;
                                }
                                else
                                {
                                    _8801 = false;
                                    break;
                                }
                            }
                            else
                            {
                                _8801 = true;
                                break;
                            }
                        }
                        uint _8855;
                        uint _8856;
                        uint _8857;
                        uint _8858;
                        bool _8940;
                        if (_8801)
                        {
                            uint _5498 = 1840u + _4717;
                            float _5518 = (((_5478 | _5479) & 2147483647u) == 0u) ? asfloat(_5478 & _5479) : max(asfloat(_5478), asfloat(_5479));
                            uint _5520 = asuint(_5518);
                            uint _5528 = uint(float(_5461));
                            bool _5529 = _5258 && _5254;
                            bool _5530 = _5277 ? true : _5529;
                            uint _5532 = ((0u != _5445) && _5530) ? 1065353216u : 0u;
                            float _5537 = asfloat((((asuint(asfloat(heap_ByteAddressBuffer(_4706).Load<uint>((min(((_5498 < _4717) ? 1840u : _5498), 2147483584u) >> 2u) * 4))) + 4294967295u) == _5528) && _5530) ? asuint((((_5520 | _5480) & 2147483647u) == 0u) ? asfloat(_5520 & _5480) : max(_5518, asfloat(_5480))) : 0u);
                            bool _5538 = 1.0f > _5537;
                            uint _6306;
                            uint _6307;
                            uint _6308;
                            uint _6309;
                            uint _6310;
                            if (_5538 ? false : true)
                            {
                                _6306 = 0u;
                                _6307 = 0u;
                                _6308 = 0u;
                                _6309 = 0u;
                                _6310 = 1u;
                            }
                            else
                            {
                                uint _5540 = 1420u + _4717;
                                uint _5548 = asuint(asfloat(heap_ByteAddressBuffer(_4706).Load<uint>((min(((_5540 < _4717) ? 1420u : _5540), 2147483584u) >> 2u) * 4)));
                                uint _5549 = 1424u + _4717;
                                uint _5557 = asuint(asfloat(heap_ByteAddressBuffer(_4706).Load<uint>((min(((_5549 < _4717) ? 1424u : _5549), 2147483584u) >> 2u) * 4)));
                                uint _5558 = _5528 << 4u;
                                bool _5559 = 8190u == _4453;
                                bool _5560 = 8191u == _4453;
                                precise float _5561 = (-0.0f) - _4846;
                                precise float _5562 = _5561 - ((_5447 || _5143) ? 0.0f : _5450);
                                uint _5563 = 1508u + _5558;
                                uint _5564 = 1428u + _5558;
                                precise float _5565 = (-0.0f) - _5404;
                                precise float _5566 = (-0.0f) - _4845;
                                float _5567 = mad(_5565, _5096, _5566);
                                precise float _5568 = (-0.0f) - _4844;
                                precise float _5569 = _5568 - ((_5447 || _5102) ? 0.0f : _5446);
                                float _5570 = mad(_5475, 0.5f, 0.5f);
                                float _5571 = mad(_5472, 0.5f, 0.5f);
                                float _5572 = mad(_5469, 0.5f, 0.5f);
                                float _5573 = float(_5548);
                                float _5574 = float(_5557);
                                uint _5578;
                                uint _5580;
                                uint _5582;
                                uint _5584;
                                uint _5586;
                                uint _5575 = 0u;
                                uint _5577 = 0u;
                                uint _5579 = 0u;
                                uint _5581 = 0u;
                                uint _5583 = 0u;
                                uint _5585 = 1u;
                                float _5587;
                                bool _5589;
                                bool _5591;
                                bool _5594;
                                uint _5597;
                                float _5598;
                                uint _5601;
                                float _5602;
                                uint _5605;
                                bool _5608;
                                for (;;)
                                {
                                    _5587 = mad(_5574, _5570, -0.5f);
                                    uint _5588 = _5575 & 1u;
                                    _5589 = _5588 != 0u;
                                    uint _5590 = _5575 >> 2u;
                                    _5591 = _5590 != 0u;
                                    uint _5593 = (_5575 >> 1u) & 1u;
                                    _5594 = _5593 != 0u;
                                    _5597 = _5588 + uint(int(floor(_5587)));
                                    _5598 = mad(_5573, _5572, -0.5f);
                                    _5601 = _5590 + uint(int(floor(_5598)));
                                    _5602 = mad(_5573, _5571, -0.5f);
                                    _5605 = _5593 + uint(int(floor(_5602)));
                                    _5608 = int(4294967295u) < int((_5597 | _5601) | _5605);
                                    if (_5608)
                                    {
                                        uint _8859;
                                        uint _8860;
                                        uint _8861;
                                        uint _8862;
                                        uint _8863;
                                        if ((int(_5557) <= int(_5597)) || ((int(_5548) <= int(_5605)) || (int(_5548) <= int(_5601))))
                                        {
                                            _8859 = _5577;
                                            _8860 = _5579;
                                            _8861 = _5581;
                                            _8862 = _5583;
                                            _8863 = _5585;
                                        }
                                        else
                                        {
                                            uint _5638 = asuint(heap_Buffer_float4(min(asuint(asfloat(table_lists.Load<uint>((min((((_119 + 96u) >> 5u) << 2u), 2147483584u) >> 2u) * 4))), 999999u)).Load(min(((((_5557 * _5605) + _5597) + ((_5557 * _5601) * _5548)) + (((_5548 * _5548) * _5557) * _5528)), 134217727u)).x);
                                            uint _5639 = _5638 >> 29u;
                                            bool _5640 = 4294967295u == _5638;
                                            uint _6243;
                                            uint _6244;
                                            uint _6245;
                                            uint _6246;
                                            if ((1u == (1u & _5639)) || _5640)
                                            {
                                                _6243 = 0u;
                                                _6244 = 0u;
                                                _6245 = 0u;
                                                _6246 = 0u;
                                            }
                                            else
                                            {
                                                precise float _5646 = 1.0f / _5573;
                                                precise float _5649 = 0.5f + float(_5597);
                                                precise float _5650 = 0.5f + float(_5605);
                                                uint _5652 = 12u + _5564;
                                                uint _5653 = _5652 + _4717;
                                                float _5660 = asfloat(heap_ByteAddressBuffer(_4706).Load<uint>((min(((_5653 < _4717) ? _5652 : _5653), 2147483584u) >> 2u) * 4));
                                                precise float _5661 = 0.5f + float(_5601);
                                                uint _5662 = 1748u + _4717;
                                                float _5669 = asfloat(heap_ByteAddressBuffer(_4706).Load<uint>((min(((_5662 < _4717) ? 1748u : _5662), 2147483584u) >> 2u) * 4));
                                                uint _5670 = 1752u + _4717;
                                                float _5677 = asfloat(heap_ByteAddressBuffer(_4706).Load<uint>((min(((_5670 < _4717) ? 1752u : _5670), 2147483584u) >> 2u) * 4));
                                                precise float _5678 = _5650 * _5646;
                                                bool _5680 = _5646 == 0.0f;
                                                precise float _5683 = _5661 * _5646;
                                                precise float _5688 = 1.0f / _5574;
                                                precise float _5690 = _5649 * _5688;
                                                precise float _5702 = 4.0f + float(1u | (10u * (((127u & _5638) << 8u) >> 8u)));
                                                precise float _5712 = 4.0f + float(1u | (10u * ((((_5638 >> 7u) & 1023u) << 8u) >> 8u)));
                                                uint _5713 = (131071u & _5638) * 56u;
                                                uint _5714 = _5713 + 48u;
                                                uint _5723 = asuint(asfloat(table_lists.Load<uint>((min((((_119 + 1184u) >> 5u) << 2u), 2147483584u) >> 2u) * 4)));
                                                bool _5725 = (_5723 >> 31u) != 0u;
                                                uint _5736 = _5725 ? (_5723 << 4u) : asuint(asfloat(view_shifts.Load<uint>((min((min(_5723, 2097151u) << 2u), 2147483584u) >> 2u) * 4)));
                                                uint _5737 = _5714 + _5736;
                                                uint _5740 = min((_5725 ? 606783u : _5723), 999999u);
                                                uint _5744 = min(((_5737 < _5736) ? _5714 : _5737), 2147483584u) >> 2u;
                                                float2 _5751 = asfloat(uint2(heap_ByteAddressBuffer(_5740).Load<uint>((_5744) * 4), heap_ByteAddressBuffer(_5740).Load<uint>((_5744 + 1u) * 4)));
                                                uint _5753 = asuint(_5751.x);
                                                uint _5756 = _5563 + _4717;
                                                uint _5760 = min(((_5756 < _4717) ? _5563 : _5756), 2147483584u) >> 2u;
                                                float4 _5773 = asfloat(uint4(heap_ByteAddressBuffer(_4706).Load<uint>((_5760) * 4), heap_ByteAddressBuffer(_4706).Load<uint>((_5760 + 1u) * 4), heap_ByteAddressBuffer(_4706).Load<uint>((_5760 + 2u) * 4), heap_ByteAddressBuffer(_4706).Load<uint>((_5760 + 3u) * 4)));
                                                float _5778 = mad(_5660, mad(((_5650 == 0.0f) || _5680) ? 0.0f : _5678, 2.0f, -1.0f), _5773.y);
                                                float _5779 = mad(_5660, mad(((_5661 == 0.0f) || _5680) ? 0.0f : _5683, 2.0f, -1.0f), _5773.x);
                                                float _5780 = mad(_5773.w, mad(((_5649 == 0.0f) || (_5688 == 0.0f)) ? 0.0f : _5690, 2.0f, -1.0f), _5773.z);
                                                precise float _5781 = _5567 + _5778;
                                                precise float _5782 = _5569 + _5779;
                                                precise float _5783 = _5562 + _5780;
                                                precise float _5784 = _5781 * _5781;
                                                float _5786 = mad(_5783, _5783, mad(_5782, _5782, _5784));
                                                float _5787 = rsqrt(_5786);
                                                float _5788 = sqrt(_5786);
                                                precise float _5789 = (-0.0f) - _5787;
                                                precise float _5790 = _5781 * _5789;
                                                bool _5792 = _5789 == 0.0f;
                                                float _5794 = ((_5781 == 0.0f) || _5792) ? 0.0f : _5790;
                                                precise float _5796 = _5782 * _5789;
                                                float _5799 = ((_5782 == 0.0f) || _5792) ? 0.0f : _5796;
                                                precise float _5801 = _5783 * _5787;
                                                float _5805 = ((_5783 == 0.0f) || (_5787 == 0.0f)) ? 0.0f : _5801;
                                                float _5807 = abs(_5799);
                                                float _5808 = abs(_5794);
                                                uint _5810 = asuint(_5807);
                                                uint _5811 = asuint(_5808);
                                                uint _5812 = _5810 | _5811;
                                                bool _5814 = (_5812 & 2147483647u) == 0u;
                                                float _5820 = _5814 ? asfloat(_5812) : min(_5807, _5808);
                                                bool _5821 = (-0.0f) < _5805;
                                                precise float _5823 = 1.0f - abs(_5805);
                                                precise float _5824 = 5.4210108624275221700372640043497e-20f + (_5814 ? asfloat(_5810 & _5811) : max(_5807, _5808));
                                                float _5825 = sqrt(_5823);
                                                precise float _5826 = 1.0f / _5824;
                                                precise float _5827 = _5820 * _5826;
                                                float _5831 = ((_5820 == 0.0f) || (_5826 == 0.0f)) ? 0.0f : _5827;
                                                float _5838 = mad(mad(mad(mad(mad(_5831, -0.0251390971243381500244140625f, 0.0419038832187652587890625f), _5831, 0.08817707002162933349609375f), _5831, -0.2473337352275848388671875f), _5831, 0.006157201714813709259033203125f), _5831, 0.63622653484344482421875f);
                                                precise float _5841 = (-0.0f) - _5838;
                                                float _5845 = asfloat((_5807 < _5808) ? asuint(mad(_5841, _5831, 0.9999959468841552734375f)) : asuint(mad(_5838, _5831, 4.0675854506844189018011093139648e-06f)));
                                                precise float _5846 = (-0.0f) - _5845;
                                                float _5847 = mad(_5825, _5846, _5825);
                                                precise float _5851 = _5845 * _5825;
                                                precise float _5858 = 1.0f - _5847;
                                                float _5862 = asfloat((_5821 ? asuint(mad(_5846, _5825, 1.0f)) : asuint(_5847)) ^ (2147483648u & asuint(_5799)));
                                                float _5863 = mad(4.0f, _5862, _5702);
                                                precise float _5865 = _5669 * _5863;
                                                float _5870 = asfloat((_5821 ? asuint(_5858) : asuint(((_5845 == 0.0f) || (_5825 == 0.0f)) ? 0.0f : _5851)) ^ (2147483648u & asuint(_5794)));
                                                float _5871 = mad(4.0f, _5870, _5712);
                                                precise float _5872 = _5677 * _5871;
                                                float4 _5892 = heap_Texture2D_float4(min(asuint(asfloat(table_lists.Load<uint>((min((((_119 + 3328u) >> 5u) << 2u), 2147483584u) >> 2u) * 4))), 999999u)).GatherRed(_44, float2(((_5669 == 0.0f) || (_5863 == 0.0f)) ? 0.0f : _5865, ((_5677 == 0.0f) || (_5871 == 0.0f)) ? 0.0f : _5872));
                                                uint _5905 = _5713 + _5736;
                                                uint _5909 = min(((_5905 < _5736) ? _5713 : _5905), 2147483584u) >> 2u;
                                                float4 _5922 = asfloat(uint4(heap_ByteAddressBuffer(_5740).Load<uint>((_5909) * 4), heap_ByteAddressBuffer(_5740).Load<uint>((_5909 + 1u) * 4), heap_ByteAddressBuffer(_5740).Load<uint>((_5909 + 2u) * 4), heap_ByteAddressBuffer(_5740).Load<uint>((_5909 + 3u) * 4)));
                                                uint _5924 = asuint(_5922.x);
                                                uint _5926 = asuint(_5922.y);
                                                uint _5928 = asuint(_5922.z);
                                                uint _5930 = asuint(_5922.w);
                                                uint _5931 = _5713 + 16u;
                                                uint _5932 = _5931 + _5736;
                                                uint _5936 = min(((_5932 < _5736) ? _5931 : _5932), 2147483584u) >> 2u;
                                                float4 _5949 = asfloat(uint4(heap_ByteAddressBuffer(_5740).Load<uint>((_5936) * 4), heap_ByteAddressBuffer(_5740).Load<uint>((_5936 + 1u) * 4), heap_ByteAddressBuffer(_5740).Load<uint>((_5936 + 2u) * 4), heap_ByteAddressBuffer(_5740).Load<uint>((_5936 + 3u) * 4)));
                                                uint _5951 = asuint(_5949.x);
                                                uint _5953 = asuint(_5949.y);
                                                uint _5955 = asuint(_5949.z);
                                                uint _5957 = asuint(_5949.w);
                                                uint _6014 = _5713 + 32u;
                                                uint _6015 = _6014 + _5736;
                                                uint _6019 = min(((_6015 < _5736) ? _6014 : _6015), 2147483584u) >> 2u;
                                                float4 _6032 = asfloat(uint4(heap_ByteAddressBuffer(_5740).Load<uint>((_6019) * 4), heap_ByteAddressBuffer(_5740).Load<uint>((_6019 + 1u) * 4), heap_ByteAddressBuffer(_5740).Load<uint>((_6019 + 2u) * 4), heap_ByteAddressBuffer(_5740).Load<uint>((_6019 + 3u) * 4)));
                                                uint _6034 = asuint(_6032.x);
                                                uint _6036 = asuint(_6032.y);
                                                uint _6038 = asuint(_6032.z);
                                                uint _6040 = asuint(_6032.w);
                                                float _6075 = mad(spvUnpackHalf2x16(_5753).x, _5255, mad(spvUnpackHalf2x16(_6038).x, _5196, mad(spvUnpackHalf2x16(_6034).x, _5200, mad(spvUnpackHalf2x16(_5957 >> 16u).x, _5161, mad(spvUnpackHalf2x16(_5955).x, _5151, mad(spvUnpackHalf2x16(_5951).x, _5144, mad(spvUnpackHalf2x16(_5928).x, _5106, mad(spvUnpackHalf2x16(_5926 >> 16u).x, _5103, mad(spvUnpackHalf2x16(_5924).x, 0.886227548122406005859375f, 0.0f)))))))));
                                                float _6080 = mad(spvUnpackHalf2x16(_5753 >> 16u).x, _5255, mad(spvUnpackHalf2x16(_6038 >> 16u).x, _5196, mad(spvUnpackHalf2x16(_6036 >> 16u).x, _5161, mad(spvUnpackHalf2x16(_6034 >> 16u).x, _5200, mad(spvUnpackHalf2x16(_5955 >> 16u).x, _5151, mad(spvUnpackHalf2x16(_5951 >> 16u).x, _5144, mad(spvUnpackHalf2x16(_5930 >> 16u).x, _5103, mad(spvUnpackHalf2x16(_5928 >> 16u).x, _5106, mad(spvUnpackHalf2x16(_5924 >> 16u).x, 0.886227548122406005859375f, 0.0f)))))))));
                                                float _6084 = mad(spvUnpackHalf2x16(asuint(_5751.y)).x, _5255, mad(spvUnpackHalf2x16(_6040 >> 16u).x, _5161, mad(spvUnpackHalf2x16(_6040).x, _5196, mad(spvUnpackHalf2x16(_6036).x, _5200, mad(spvUnpackHalf2x16(_5957).x, _5151, mad(spvUnpackHalf2x16(_5953 >> 16u).x, _5103, mad(spvUnpackHalf2x16(_5953).x, _5144, mad(spvUnpackHalf2x16(_5930).x, _5106, mad(spvUnpackHalf2x16(_5926).x, 0.886227548122406005859375f, 0.0f)))))))));
                                                float _6086 = frac(mad(_5862, 4.0f, 3.5f));
                                                float _6088 = (_6086 >= 1.0f) ? 0.999999940395355224609375f : _6086;
                                                float _6090 = asfloat((abs(_5892.x) >= _5788) ? 1065353216u : 0u);
                                                precise float _6091 = asfloat((abs(_5892.y) >= _5788) ? 1065353216u : 0u) - _6090;
                                                float _6095 = ((asuint(_6075) & 2147483647u) == 0u) ? 0.0f : max(0.0f, _6075);
                                                float _6099 = ((asuint(_6080) & 2147483647u) == 0u) ? 0.0f : max(0.0f, _6080);
                                                float _6103 = ((asuint(_6084) & 2147483647u) == 0u) ? 0.0f : max(0.0f, _6084);
                                                precise float _6106 = _4958 * _6095;
                                                precise float _6110 = _4958 * _6103;
                                                precise float _6114 = _4958 * _6099;
                                                float _6120 = asfloat((abs(_5892.w) >= _5788) ? 1065353216u : 0u);
                                                precise float _6121 = asfloat((abs(_5892.z) >= _5788) ? 1065353216u : 0u) - _6120;
                                                precise float _6123 = log2((_5294 || (_6095 == 0.0f)) ? 0.0f : _6106) * 0.5f;
                                                uint _6124 = (0u == (4u & _5639)) ? ((_5638 >> 17u) & 4095u) : 8189u;
                                                float _6125 = mad(_6121, _6088, _6120);
                                                precise float _6127 = _5780 - _4846;
                                                precise float _6129 = log2((_5294 || (_6103 == 0.0f)) ? 0.0f : _6110) * 0.5f;
                                                precise float _6130 = mad(_6088, _6091, _6090) - _6125;
                                                float _6131 = frac(mad(_5870, 4.0f, 3.5f));
                                                float _6134 = mad(_6130, (_6131 >= 1.0f) ? 0.999999940395355224609375f : _6131, _6125);
                                                precise float _6136 = _5778 - _4845;
                                                precise float _6137 = _5779 - _4844;
                                                precise float _6140 = _6136 * _6136;
                                                float _6143 = rsqrt(mad(_6127, _6127, mad(_6137, _6137, _6140)));
                                                precise float _6144 = _6143 * _6136;
                                                bool _6145 = _6143 == 0.0f;
                                                float _6148 = (_6145 || (_6136 == 0.0f)) ? 0.0f : _6144;
                                                precise float _6149 = _6143 * _6137;
                                                precise float _6153 = _6143 * _6127;
                                                precise float _6157 = _6148 * _5096;
                                                float _6165 = ((asuint(_6134) & 2147483647u) == 0u) ? 0.0f : max(0.0f, _6134);
                                                float _6166 = mad((_6145 || (_6127 == 0.0f)) ? 0.0f : _6153, _5100, mad((_6145 || (_6137 == 0.0f)) ? 0.0f : _6149, _5092, ((_6148 == 0.0f) || _5105) ? 0.0f : _6157));
                                                float _6171 = ((asuint(_6166) & 2147483647u) == 0u) ? 0.0f : max(0.0f, _6166);
                                                precise float _6172 = _6165 * _6171;
                                                float _6176 = ((_6165 == 0.0f) || (_6171 == 0.0f)) ? 0.0f : _6172;
                                                precise float _6179 = log2((_5294 || (_6099 == 0.0f)) ? 0.0f : _6114) * 0.5f;
                                                bool _6184 = _5560 ? false : true;
                                                uint _6208;
                                                if (_6184)
                                                {
                                                    _6208 = _6124;
                                                }
                                                else
                                                {
                                                    bool _6185 = 0u != _6124;
                                                    bool _6186 = 8189u != _6124;
                                                    bool _6187 = _5277 || _5529;
                                                    float _6190 = asfloat(_5532);
                                                    precise float _6191 = _6176 * _6190;
                                                    bool _6192 = _6176 == 0.0f;
                                                    float _6197 = (_6186 && (_6185 && _6187)) ? ((_6192 || (_6190 == 0.0f)) ? 0.0f : _6191) : asfloat(_6124);
                                                    bool _6199 = _6186 ? (_6185 ? false : _6187) : _6187;
                                                    precise float _6200 = 1.0f - _6190;
                                                    float _6201 = _6199 ? _6200 : _6197;
                                                    precise float _6202 = _6176 * _6201;
                                                    _6208 = asuint(_6199 ? ((_6192 || (_6201 == 0.0f)) ? 0.0f : _6202) : _6197);
                                                }
                                                float _6218 = asfloat(_6184 ? (((_6208 == _4453) && (_5560 ? (_5538 ? (_5277 ? false : (_5258 ? (_5254 ? false : true) : true)) : true) : true)) ? 1065353216u : 0u) : _6208);
                                                precise float _6219 = _6176 * _6218;
                                                uint _6225 = asuint(_6184 ? (((_6176 == 0.0f) || (_6218 == 0.0f)) ? 0.0f : _6219) : _6218);
                                                uint _6229 = _6184 ? ((_5559 && (_5538 && _5530)) ? asuint(_6176) : _6225) : _6225;
                                                float _6230 = asfloat(_6229);
                                                precise float _6231 = _6230 * _6230;
                                                precise float _6233 = 24.9999980926513671875f * _6231;
                                                float _6235 = (_6231 == 0.0f) ? 0.0f : _6233;
                                                precise float _6236 = _6235 * _6230;
                                                _6243 = asuint(exp2(_6179));
                                                _6244 = asuint(exp2(_6123));
                                                _6245 = asuint(exp2(_6129));
                                                _6246 = (0.20000000298023223876953125f > _6230) ? asuint(((_6235 == 0.0f) || (_6230 == 0.0f)) ? 0.0f : _6236) : _6229;
                                            }
                                            float _6248 = frac(_5587);
                                            float _6250 = (_6248 >= 1.0f) ? 0.999999940395355224609375f : _6248;
                                            float _6252 = frac(_5598);
                                            float _6254 = (_6252 >= 1.0f) ? 0.999999940395355224609375f : _6252;
                                            float _6256 = frac(_5602);
                                            float _6258 = (_6256 >= 1.0f) ? 0.999999940395355224609375f : _6256;
                                            precise float _6260 = 1.0f - _6254;
                                            precise float _6262 = 1.0f - _6250;
                                            precise float _6264 = 1.0f - _6258;
                                            float _6269 = asfloat(_5589 ? asuint(_6250) : asuint(_6262));
                                            float _6270 = asfloat(_5591 ? asuint(_6254) : asuint(_6260));
                                            precise float _6271 = _6269 * _6270;
                                            float _6275 = ((_6269 == 0.0f) || (_6270 == 0.0f)) ? 0.0f : _6271;
                                            float _6276 = asfloat(_5594 ? asuint(_6258) : asuint(_6264));
                                            precise float _6277 = _6275 * _6276;
                                            float _6281 = ((_6275 == 0.0f) || (_6276 == 0.0f)) ? 0.0f : _6277;
                                            float _6284 = asfloat(_6246);
                                            precise float _6285 = _6284 * _6281;
                                            float _6289 = ((_6284 == 0.0f) || (_6281 == 0.0f)) ? 0.0f : _6285;
                                            _8859 = asuint(mad(_6289, asfloat(_6245), asfloat(_5577)));
                                            _8860 = asuint(mad(_6289, asfloat(_6243), asfloat(_5579)));
                                            _8861 = asuint(mad(_6289, asfloat(_6244), asfloat(_5581)));
                                            _8862 = asuint(mad(_6284, _6281, asfloat(_5583)));
                                            _8863 = uint((0u != _5585) && _5640);
                                        }
                                        _5578 = _8859;
                                        _5580 = _8860;
                                        _5582 = _8861;
                                        _5584 = _8862;
                                        _5586 = _8863;
                                    }
                                    else
                                    {
                                        _5578 = _5577;
                                        _5580 = _5579;
                                        _5582 = _5581;
                                        _5584 = _5583;
                                        _5586 = _5585;
                                    }
                                    uint _5576 = _5575 + 1u;
                                    if (_5576 == 8u)
                                    {
                                        break;
                                    }
                                    else
                                    {
                                        _5575 = _5576;
                                        _5577 = _5578;
                                        _5579 = _5580;
                                        _5581 = _5582;
                                        _5583 = _5584;
                                        _5585 = _5586;
                                        continue;
                                    }
                                }
                                _6306 = _5578;
                                _6307 = _5580;
                                _6308 = _5582;
                                _6309 = _5584;
                                _6310 = _5586;
                            }
                            float _6311 = asfloat(_6309);
                            bool _6313 = _5277 || _5529;
                            bool _6314 = (0.0f < _6311) && _6313;
                            precise float _6315 = 1.0f / _6311;
                            float _6316 = _6314 ? _6315 : _4844;
                            float _6317 = asfloat(_6308);
                            precise float _6318 = _6316 * _6317;
                            bool _6319 = _6316 == 0.0f;
                            float _6323 = _6314 ? ((_6319 || (_6317 == 0.0f)) ? 0.0f : _6318) : _6317;
                            float _6324 = asfloat(_6307);
                            precise float _6325 = _6316 * _6324;
                            float _6329 = _6314 ? ((_6319 || (_6324 == 0.0f)) ? 0.0f : _6325) : _6324;
                            float _6330 = asfloat(_6306);
                            precise float _6331 = _6316 * _6330;
                            float _6335 = _6314 ? ((_6319 || (_6330 == 0.0f)) ? 0.0f : _6331) : _6330;
                            precise float _6336 = (-0.949999988079071044921875f) + _5537;
                            precise float _6340 = _6323 * _6323;
                            precise float _6341 = 19.999996185302734375f * _6336;
                            precise float _6345 = _6329 * _6329;
                            precise float _6347 = _6335 * _6335;
                            uint _6350 = ((0u != _6310) && ((0u == _4453) && _5530)) ? 1065353216u : asuint((_6336 == 0.0f) ? 0.0f : _6341);
                            float _6351 = asfloat(_6350);
                            float _6356 = clamp(((_6350 & 2147483647u) == 0u) ? _6351 : max(_6351, _6351), 0.0f, 1.0f);
                            bool _6359 = (!(0.0f < _6356)) ? false : ((0u != (_4453 | _5445)) ? false : _6313);
                            precise float _6361 = 1.0f - asfloat(_5532);
                            float _6362 = _6359 ? _6361 : _5092;
                            precise float _6363 = (-0.0f) - _6340;
                            precise float _6366 = (-0.0f) - _6345;
                            precise float _6369 = (-0.0f) - _6347;
                            float _6373 = _6359 ? mad(_6359 ? mad(_5308, _6362, _6363) : _5103, _6356, _6340) : _6340;
                            float _6375 = _6359 ? mad(_6359 ? mad(_5323, _6362, _6366) : _5096, _6356, _6345) : _6345;
                            float _6377 = _6359 ? mad(_6359 ? mad(_5328, _6362, _6369) : _5092, _6356, _6347) : _6347;
                            precise float _6378 = 0.3183098733425140380859375f * _6373;
                            precise float _6382 = 0.3183098733425140380859375f * _6375;
                            precise float _6386 = 0.3183098733425140380859375f * _6377;
                            _8855 = _5445;
                            _8856 = asuint((_6377 == 0.0f) ? 0.0f : _6386);
                            _8857 = asuint((_6373 == 0.0f) ? 0.0f : _6378);
                            _8858 = asuint((_6375 == 0.0f) ? 0.0f : _6382);
                            _8940 = true;
                        }
                        else
                        {
                            _8855 = _8807;
                            _8856 = _8807;
                            _8857 = _8807;
                            _8858 = _8807;
                            _8940 = false;
                        }
                        _6440 = _8855;
                        _6441 = _8856;
                        _6442 = _8857;
                        _6443 = _8858;
                        _8799 = _8940;
                    }
                    uint _8830;
                    uint _8832;
                    uint _8834;
                    uint _8836;
                    uint _8838;
                    uint _8840;
                    uint _8842;
                    uint _8844;
                    uint _8846;
                    uint _8848;
                    bool _8938;
                    if (_8799)
                    {
                        uint _6444 = _4403 + 12u;
                        uint _6445 = _6444 + _4426;
                        float _6452 = asfloat(heap_ByteAddressBuffer(_4430).Load<uint>((min(((_6445 < _4426) ? _6444 : _6445), 2147483584u) >> 2u) * 4));
                        uint _6454 = _4403 + 48u;
                        uint _6455 = _6454 + _4426;
                        float _6462 = asfloat(heap_ByteAddressBuffer(_4430).Load<uint>((min(((_6455 < _4426) ? _6454 : _6455), 2147483584u) >> 2u) * 4));
                        uint _6464 = _4403 + 52u;
                        uint _6465 = _6464 + _4426;
                        float _6472 = asfloat(heap_ByteAddressBuffer(_4430).Load<uint>((min(((_6465 < _4426) ? _6464 : _6465), 2147483584u) >> 2u) * 4));
                        uint _6474 = _4403 + 72u;
                        uint _6475 = _6474 + _4426;
                        float _6482 = asfloat(heap_ByteAddressBuffer(_4430).Load<uint>((min(((_6475 < _4426) ? _6474 : _6475), 2147483584u) >> 2u) * 4));
                        uint _6484 = _4403 + 76u;
                        uint _6485 = _6484 + _4426;
                        float _6492 = asfloat(heap_ByteAddressBuffer(_4430).Load<uint>((min(((_6485 < _4426) ? _6484 : _6485), 2147483584u) >> 2u) * 4));
                        float _6494 = asfloat(_6442);
                        precise float _6495 = _6494 * _6494;
                        float _6496 = asfloat(_6443);
                        float _6498 = asfloat(_6441);
                        float _6500 = sqrt(mad(_6498, _6498, mad(_6496, _6496, _6495)));
                        precise float _6501 = _6500 * _5008;
                        float _6504 = ((_6500 == 0.0f) || _5343) ? 0.0f : _6501;
                        uint _6505 = asuint(_6504);
                        precise float _6506 = _5338 * _5008;
                        float _6509 = ((_5338 == 0.0f) || _5343) ? 0.0f : _6506;
                        precise float _6518 = 1.0f / ((((953267991u | _6505) & 2147483647u) == 0u) ? asfloat(953267991u & _6505) : max(9.9999997473787516355514526367188e-05f, _6504));
                        precise float _6519 = _6494 * _6518;
                        bool _6521 = _6518 == 0.0f;
                        float _6523 = ((_6494 == 0.0f) || _6521) ? 0.0f : _6519;
                        precise float _6525 = _6496 * _6518;
                        float _6528 = ((_6496 == 0.0f) || _6521) ? 0.0f : _6525;
                        precise float _6530 = _6498 * _6518;
                        float _6533 = ((_6498 == 0.0f) || _6521) ? 0.0f : _6530;
                        uint _6615;
                        uint _6616;
                        uint _6617;
                        uint _6618;
                        uint _6619;
                        uint _6620;
                        uint _6621;
                        uint _6622;
                        uint _6623;
                        uint _6624;
                        uint _6625;
                        uint _6626;
                        uint _6627;
                        if (_5258)
                        {
                            uint _6535 = _4403 + 96u;
                            uint _6536 = _6535 + _4426;
                            float _6543 = asfloat(heap_ByteAddressBuffer(_4430).Load<uint>((min(((_6536 < _4426) ? _6535 : _6536), 2147483584u) >> 2u) * 4));
                            uint _6545 = _4403 + 100u;
                            uint _6546 = _6545 + _4426;
                            float _6553 = asfloat(heap_ByteAddressBuffer(_4430).Load<uint>((min(((_6546 < _4426) ? _6545 : _6546), 2147483584u) >> 2u) * 4));
                            uint _6555 = _4403 + 104u;
                            uint _6556 = _6555 + _4426;
                            float _6563 = asfloat(heap_ByteAddressBuffer(_4430).Load<uint>((min(((_6556 < _4426) ? _6555 : _6556), 2147483584u) >> 2u) * 4));
                            precise float _6565 = (-0.0f) - _6452;
                            precise float _6567 = _6492 - _6482;
                            precise float _6568 = (-0.0f) - _6523;
                            float _6569 = mad(_6523, _4652, _6568);
                            precise float _6571 = (-0.0f) - _6533;
                            float _6574 = mad(_6504, _5172, mad(_5345, _6472, mad(_6509, _6462, _6565)));
                            precise float _6576 = _6553 - _6452;
                            float _6577 = mad(mad(_6533, _4645, _6571), _6563, _6533);
                            float _6578 = mad(_6569, _6563, _6523);
                            precise float _6579 = 1.0f / _6576;
                            precise float _6580 = _4645 - _6577;
                            precise float _6584 = _6574 * _6579;
                            float _6590 = log2(clamp(((_6574 == 0.0f) || (_6579 == 0.0f)) ? 0.0f : _6584, 0.0f, 1.0f));
                            precise float _6591 = _6590 * _6543;
                            precise float _6597 = _4652 - _6578;
                            float _6601 = mad(exp2(((_6590 == 0.0f) || (_6543 == 0.0f)) ? 0.0f : _6591), _6567, _6482);
                            precise float _6602 = (-0.0f) - _6528;
                            float _6603 = mad(_6528, _4659, _6602);
                            precise float _6605 = _6601 * _4618;
                            float _6610 = mad(_6603, _6563, _6528);
                            precise float _6611 = _4659 - _6610;
                            _6615 = asuint(((_6601 == 0.0f) || _4688) ? 0.0f : _6605);
                            _6616 = asuint(_6597);
                            _6617 = asuint(_6603);
                            _6618 = asuint(_6580);
                            _6619 = asuint(_6611);
                            _6620 = asuint(mad(_6580, _5087, _6577));
                            _6621 = asuint(_6543);
                            _6622 = asuint(_6563);
                            _6623 = asuint(_6569);
                            _6624 = asuint(_6553);
                            _6625 = asuint(_6574);
                            _6626 = asuint(mad(_6597, _5087, _6578));
                            _6627 = asuint(mad(_6611, _5087, _6610));
                        }
                        else
                        {
                            _6615 = asuint(_6482);
                            _6616 = asuint(_5172);
                            _6617 = asuint(_6509);
                            _6618 = asuint(_6492);
                            _6619 = asuint(_6452);
                            _6620 = asuint(_6533);
                            _6621 = asuint(((_5323 == 0.0f) || _5381) ? 0.0f : _5385);
                            _6622 = asuint(((_5328 == 0.0f) || _5381) ? 0.0f : _5379);
                            _6623 = asuint(((_5333 == 0.0f) || _5365) ? 0.0f : _5363);
                            _6624 = asuint(((_5318 == 0.0f) || _5365) ? 0.0f : _5374);
                            _6625 = asuint(((_5291 == 0.0f) || _5365) ? 0.0f : _5369);
                            _6626 = asuint(_6523);
                            _6627 = asuint(_6528);
                        }
                        uint _6906;
                        uint _6907;
                        uint _6908;
                        uint _6909;
                        uint _6910;
                        uint _6911;
                        if (_5258)
                        {
                            _6906 = _4619;
                            _6907 = _6615;
                            _6908 = _6620;
                            _6909 = _5346;
                            _6910 = _6626;
                            _6911 = _6627;
                        }
                        else
                        {
                            bool _6628 = 0u == _5253;
                            uint _6697;
                            uint _6698;
                            uint _6699;
                            uint _6700;
                            uint _6701;
                            uint _6702;
                            uint _6703;
                            uint _6704;
                            uint _6705;
                            if (_6628)
                            {
                                precise float _6629 = _6472 + _6462;
                                float _6630 = asfloat(_6624);
                                precise float _6631 = _6630 * _6462;
                                bool _6633 = _6462 == 0.0f;
                                float _6636 = asfloat(_6625);
                                precise float _6637 = _6636 * _6462;
                                float _6641 = asfloat(_6623);
                                precise float _6642 = _6641 * _6462;
                                float _6646 = asfloat(_6617);
                                precise float _6647 = _6646 * _6462;
                                float _6651 = asfloat(_6616);
                                precise float _6652 = _6629 + _6651;
                                uint _6653 = asuint(_6652);
                                float _6666 = (((953267991u | _6653) & 2147483647u) == 0u) ? asfloat(953267991u & _6653) : max(9.9999997473787516355514526367188e-05f, _6652);
                                float _6669 = mad(asfloat(_6626), _6651, mad(_5393, _6472, ((_6630 == 0.0f) || _6633) ? 0.0f : _6631));
                                float _6672 = mad(asfloat(_6627), _6651, mad(asfloat(_6621), _6472, ((_6636 == 0.0f) || _6633) ? 0.0f : _6637));
                                float _6675 = mad(asfloat(_6620), _6651, mad(asfloat(_6622), _6472, ((_6641 == 0.0f) || _6633) ? 0.0f : _6642));
                                precise float _6679 = 1.0f / _6666;
                                precise float _6681 = _6669 * _6679;
                                bool _6683 = _6679 == 0.0f;
                                precise float _6687 = _6672 * _6679;
                                precise float _6692 = _6675 * _6679;
                                _6697 = asuint(_6679);
                                _6698 = asuint(_6675);
                                _6699 = asuint(_6669);
                                _6700 = asuint(_6672);
                                _6701 = asuint(_6666);
                                _6702 = asuint(mad(_6504, _6651, mad(_5345, _6472, ((_6646 == 0.0f) || _6633) ? 0.0f : _6647)));
                                _6703 = asuint(((_6669 == 0.0f) || _6683) ? 0.0f : _6681);
                                _6704 = asuint(((_6672 == 0.0f) || _6683) ? 0.0f : _6687);
                                _6705 = asuint(((_6675 == 0.0f) || _6683) ? 0.0f : _6692);
                            }
                            else
                            {
                                _6697 = _6617;
                                _6698 = _6623;
                                _6699 = _6624;
                                _6700 = _6625;
                                _6701 = _5253;
                                _6702 = asuint(_5144);
                                _6703 = asuint(_5151);
                                _6704 = _5339;
                                _6705 = asuint(_5161);
                            }
                            uint _6820;
                            uint _6821;
                            uint _6822;
                            uint _6823;
                            uint _6824;
                            if (_6628)
                            {
                                _6820 = _5346;
                                _6821 = _6702;
                                _6822 = _6703;
                                _6823 = _6704;
                                _6824 = _6705;
                            }
                            else
                            {
                                uint _8850;
                                uint _8851;
                                uint _8852;
                                uint _8853;
                                uint _8854;
                                if (1u == _6701)
                                {
                                    float _6711 = clamp(((asuint(_6462) & 2147483647u) == 0u) ? _6462 : max(_6462, _6462), 0.0f, 1.0f);
                                    precise float _6713 = (-1.0f) + asfloat(_6698);
                                    precise float _6715 = (-1.0f) + asfloat(_6699);
                                    precise float _6717 = (-1.0f) + asfloat(_6700);
                                    precise float _6719 = (-1.0f) + asfloat(_6697);
                                    float _6720 = asfloat(_6616);
                                    float _6725 = clamp(((_6616 & 2147483647u) == 0u) ? _6720 : max(_6720, _6720), 0.0f, 1.0f);
                                    float _6726 = mad(_6711, _6713, 1.0f);
                                    precise float _6728 = (-1.0f) + asfloat(_6620);
                                    float _6729 = mad(_6711, _6715, 1.0f);
                                    float _6730 = mad(_6711, _6717, 1.0f);
                                    float _6731 = mad(_6711, _6719, 1.0f);
                                    precise float _6733 = (-1.0f) + asfloat(_6626);
                                    precise float _6735 = (-1.0f) + asfloat(_6627);
                                    precise float _6736 = _6726 * _4645;
                                    float _6740 = ((_6726 == 0.0f) || (_4645 == 0.0f)) ? 0.0f : _6736;
                                    float _6741 = mad(_6725, _6728, 1.0f);
                                    precise float _6742 = (-1.0f) + _6504;
                                    precise float _6743 = _6729 * _4652;
                                    float _6747 = ((_6729 == 0.0f) || (_4652 == 0.0f)) ? 0.0f : _6743;
                                    float _6748 = mad(_6725, _6733, 1.0f);
                                    float _6749 = mad(_6725, _6735, 1.0f);
                                    precise float _6750 = _6730 * _4659;
                                    float _6754 = ((_6730 == 0.0f) || (_4659 == 0.0f)) ? 0.0f : _6750;
                                    precise float _6755 = _6740 * _6741;
                                    float _6759 = ((_6740 == 0.0f) || (_6741 == 0.0f)) ? 0.0f : _6755;
                                    precise float _6760 = _6731 * _4618;
                                    float _6763 = ((_6731 == 0.0f) || _4688) ? 0.0f : _6760;
                                    float _6764 = mad(_6725, _6742, 1.0f);
                                    float _6769 = clamp(((asuint(_6472) & 2147483647u) == 0u) ? _6472 : max(_6472, _6472), 0.0f, 1.0f);
                                    precise float _6771 = (-1.0f) + asfloat(_6621);
                                    precise float _6773 = (-1.0f) + asfloat(_6622);
                                    precise float _6774 = (-1.0f) + _5345;
                                    precise float _6775 = (-1.0f) + _5393;
                                    precise float _6776 = _6763 * _6764;
                                    float _6780 = ((_6763 == 0.0f) || (_6764 == 0.0f)) ? 0.0f : _6776;
                                    precise float _6781 = _6747 * _6748;
                                    float _6785 = ((_6747 == 0.0f) || (_6748 == 0.0f)) ? 0.0f : _6781;
                                    float _6786 = mad(_6769, _6773, 1.0f);
                                    float _6787 = mad(_6769, _6774, 1.0f);
                                    float _6789 = mad(_6769, _6775, 1.0f);
                                    precise float _6790 = _6754 * _6749;
                                    float _6794 = ((_6754 == 0.0f) || (_6749 == 0.0f)) ? 0.0f : _6790;
                                    float _6795 = mad(_6769, _6771, 1.0f);
                                    precise float _6796 = _6759 * _6786;
                                    precise float _6802 = _6780 * _6787;
                                    precise float _6808 = _6785 * _6789;
                                    precise float _6814 = _6794 * _6795;
                                    _8850 = asuint(_6787);
                                    _8851 = asuint(((_6780 == 0.0f) || (_6787 == 0.0f)) ? 0.0f : _6802);
                                    _8852 = asuint(((_6785 == 0.0f) || (_6789 == 0.0f)) ? 0.0f : _6808);
                                    _8853 = asuint(((_6794 == 0.0f) || (_6795 == 0.0f)) ? 0.0f : _6814);
                                    _8854 = asuint(((_6759 == 0.0f) || (_6786 == 0.0f)) ? 0.0f : _6796);
                                }
                                else
                                {
                                    _8850 = _5346;
                                    _8851 = 0u;
                                    _8852 = 0u;
                                    _8853 = 0u;
                                    _8854 = 0u;
                                }
                                _6820 = _8850;
                                _6821 = _8851;
                                _6822 = _8852;
                                _6823 = _8853;
                                _6824 = _8854;
                            }
                            float _6825 = asfloat(_6823);
                            float _6826 = asfloat(_6824);
                            float _6833 = (((_6823 | _6824) & 2147483647u) == 0u) ? asfloat(_6823 & _6824) : max(_6825, _6826);
                            uint _6834 = asuint(_6833);
                            float _6841 = (((_4653 | _4660) & 2147483647u) == 0u) ? asfloat(_4653 & _4660) : max(_4652, _4659);
                            uint _6843 = asuint(_6841);
                            float _6849 = (((_6843 | _4646) & 2147483647u) == 0u) ? asfloat(_6843 & _4646) : max(_6841, _4645);
                            float _6850 = asfloat(_6822);
                            float _6857 = (((_6822 | _6834) & 2147483647u) == 0u) ? asfloat(_6822 & _6834) : max(_6850, _6833);
                            uint _6859 = asuint(_6857);
                            precise float _6866 = 1.0f / ((((_6859 | 953267991u) & 2147483647u) == 0u) ? asfloat(_6859 & 953267991u) : max(_6857, 9.9999997473787516355514526367188e-05f));
                            precise float _6867 = _6849 * _6866;
                            float _6871 = ((_6849 == 0.0f) || (_6866 == 0.0f)) ? 0.0f : _6867;
                            precise float _6873 = asfloat(_6821) - _4618;
                            precise float _6874 = (-0.0f) - _4645;
                            precise float _6876 = (-0.0f) - _4659;
                            precise float _6878 = (-0.0f) - _4652;
                            float _6881 = mad(_6873, asfloat(_6619), _4618);
                            uint _6882 = asuint(_6881);
                            float _6889 = asfloat(_6615);
                            float _6890 = asfloat(_6618);
                            float _6891 = min(_6881, _6889);
                            _6906 = _6882;
                            _6907 = asuint(((((_6882 & 2147483647u) > 2139095040u) || ((_6615 & 2147483647u) > 2139095040u)) || ((_6618 & 2147483647u) > 2139095040u)) ? min(_6891, _6890) : max(_6891, min(max(_6881, _6889), _6890)));
                            _6908 = asuint(mad(mad(_6871, _6826, _6874), _5087, _4645));
                            _6909 = _6820;
                            _6910 = asuint(mad(mad(_6871, _6850, _6878), _5087, _4652));
                            _6911 = asuint(mad(mad(_6871, _6825, _6876), _5087, _4659));
                        }
                        float _6912 = asfloat(_6907);
                        precise float _6913 = _6912 * _4681;
                        _8830 = _6906;
                        _8832 = _6907;
                        _8834 = _6910;
                        _8836 = _6911;
                        _8838 = _6908;
                        _8840 = asuint(((_6912 == 0.0f) || _4687) ? 0.0f : _6913);
                        _8842 = _6619;
                        _8844 = _6908;
                        _8846 = _6909;
                        _8848 = _6440;
                        _8938 = true;
                    }
                    else
                    {
                        _8830 = _8807;
                        _8832 = _8807;
                        _8834 = _8807;
                        _8836 = _8807;
                        _8838 = _8807;
                        _8840 = _8807;
                        _8842 = _8807;
                        _8844 = _8807;
                        _8846 = _8807;
                        _8848 = _8807;
                        _8938 = false;
                    }
                    _8831 = _8830;
                    _8833 = _8832;
                    _8835 = _8834;
                    _8837 = _8836;
                    _8839 = _8838;
                    _8841 = _8840;
                    _8843 = _8842;
                    _8845 = _8844;
                    _8847 = _8846;
                    _8849 = _8848;
                    _8939 = _8938;
                }
                _6928 = _8831;
                _6929 = _8833;
                _6930 = _8835;
                _6931 = _8837;
                _6932 = _8839;
                _6933 = _8841;
                _6934 = _8843;
                _6935 = _8845;
                _6936 = _8847;
                _6937 = _8849;
                _8797 = _8939;
            }
            else
            {
                _6928 = _4619;
                _6929 = _4453;
                _6930 = _4653;
                _6931 = _4660;
                _6932 = _4646;
                _6933 = _4671;
                _6934 = _4490;
                _6935 = _4492;
                _6936 = _4494;
                _6937 = _4551;
                _8797 = true;
            }
            uint _8809;
            uint _8812;
            uint _8815;
            uint _8818;
            bool _8937;
            if (_8797)
            {
                uint _8808;
                uint _8811;
                uint _8814;
                uint _8817;
                bool _8936;
                if (_4683)
                {
                    _8808 = _6930;
                    _8811 = _6931;
                    _8814 = _6932;
                    _8817 = _6933;
                    _8936 = true;
                }
                else
                {
                    precise float _6938 = _4512 * _4512;
                    uint _6950 = asuint(asfloat(table_lists.Load<uint>((min((((_63 + 256u) >> 5u) << 2u), 2147483584u) >> 2u) * 4)));
                    bool _6952 = (_6950 >> 31u) != 0u;
                    uint _6956 = min((_6952 ? 606783u : _6950), 999999u);
                    uint _6961 = min(((_6952 ? (_6950 << 4u) : 0u) + 192u), 2147483584u) >> 2u;
                    float3 _6971 = asfloat(uint3(heap_ByteAddressBuffer(_6956).Load<uint>((_6961) * 4), heap_ByteAddressBuffer(_6956).Load<uint>((_6961 + 1u) * 4), heap_ByteAddressBuffer(_6956).Load<uint>((_6961 + 2u) * 4)));
                    precise float _6976 = _6971.x + asfloat(_6934);
                    float _6978 = asfloat(_6935);
                    precise float _6979 = _6971.y + _6978;
                    precise float _6981 = _6971.z + asfloat(_6936);
                    bool _6982 = 0.0f >= sqrt(mad(_4513, _4513, mad(_4511, _4511, _6938)));
                    precise float _6983 = _6979 * _6979;
                    float _6990 = _6982 ? rsqrt(_6982 ? mad(_6981, _6981, _6982 ? mad(_6976, _6976, _6982 ? _6983 : _6978) : _6978) : _6978) : _4513;
                    precise float _6991 = _6990 * _6976;
                    bool _6992 = _6990 == 0.0f;
                    float _6996 = _6982 ? ((_6992 || (_6976 == 0.0f)) ? 0.0f : _6991) : _4511;
                    precise float _6998 = _6990 * _6979;
                    float _7002 = _6982 ? ((_6992 || (_6979 == 0.0f)) ? 0.0f : _6998) : _4512;
                    uint _7003 = asuint(_7002);
                    precise float _7004 = _6990 * _6981;
                    float _7008 = _6982 ? ((_6992 || (_6981 == 0.0f)) ? 0.0f : _7004) : _4513;
                    uint _7010 = _4403 + 68u;
                    uint _7011 = _7010 + _4426;
                    uint _7019 = asuint(asfloat(heap_ByteAddressBuffer(_4430).Load<uint>((min(((_7011 < _4426) ? _7010 : _7011), 2147483584u) >> 2u) * 4)));
                    bool _7020 = 4294967295u == _7019;
                    uint _7971;
                    uint _7972;
                    uint _7973;
                    uint _7974;
                    uint _7975;
                    uint _7976;
                    bool _8803;
                    if (_7020)
                    {
                        uint _7029 = asuint(asfloat(table_lists.Load<uint>((min((((_119 + 704u) >> 5u) << 2u), 2147483584u) >> 2u) * 4)));
                        bool _7031 = (_7029 >> 31u) != 0u;
                        uint _7034 = min((_7031 ? 606783u : _7029), 999999u);
                        uint _7045 = _7031 ? (_7029 << 4u) : asuint(asfloat(view_shifts.Load<uint>((min((min(_7029, 2097151u) << 2u), 2147483584u) >> 2u) * 4)));
                        uint _7046 = 1000u + _7045;
                        float _7053 = asfloat(heap_ByteAddressBuffer(_7034).Load<uint>((min(((_7046 < _7045) ? 1000u : _7046), 2147483584u) >> 2u) * 4));
                        uint _7054 = 1600u + _7045;
                        float _7061 = asfloat(heap_ByteAddressBuffer(_7034).Load<uint>((min(((_7054 < _7045) ? 1600u : _7054), 2147483584u) >> 2u) * 4));
                        uint _7062 = 1668u + _7045;
                        uint _7070 = 1672u + _7045;
                        uint _7078 = 1676u + _7045;
                        uint _7086 = 1680u + _7045;
                        uint _7094 = 512u & _6937;
                        precise float _7095 = _7053 * _6996;
                        bool _7096 = _7053 == 0.0f;
                        precise float _7100 = _7053 * _7008;
                        uint _7105 = asuint(mad(_7061, _6976, asfloat(heap_ByteAddressBuffer(_7034).Load<uint>((min(((_7062 < _7045) ? 1668u : _7062), 2147483584u) >> 2u) * 4))));
                        uint _7107 = asuint(mad(_7061, _6979, asfloat(heap_ByteAddressBuffer(_7034).Load<uint>((min(((_7070 < _7045) ? 1672u : _7070), 2147483584u) >> 2u) * 4))));
                        uint _7109 = asuint(mad(asfloat(heap_ByteAddressBuffer(_7034).Load<uint>((min(((_7086 < _7045) ? 1680u : _7086), 2147483584u) >> 2u) * 4)), _6981, asfloat(heap_ByteAddressBuffer(_7034).Load<uint>((min(((_7078 < _7045) ? 1676u : _7078), 2147483584u) >> 2u) * 4))));
                        uint _7112;
                        _7112 = 0u;
                        bool _8805;
                        uint _7110 = 0u;
                        uint _7114 = _7105;
                        uint _7116 = _7107;
                        uint _7118 = _7109;
                        float _7120;
                        float _7123;
                        float _7126;
                        uint _7129;
                        uint _7130;
                        uint _7131;
                        bool _7134;
                        for (;;)
                        {
                            _7120 = asfloat(_7114);
                            _7123 = asfloat(_7116);
                            _7126 = asfloat(_7118);
                            _7129 = 2147483647u & _7114;
                            _7130 = 2147483647u & _7116;
                            _7131 = 2147483647u & _7118;
                            _7134 = (abs(_7126) >= 1.0f) ? false : ((abs(_7123) >= 1.0f) ? false : (!(abs(_7120) >= 1.0f)));
                            uint _7147;
                            if (_7134)
                            {
                                _7147 = 0u;
                            }
                            else
                            {
                                uint _7135 = 1840u + _7045;
                                _7147 = ((asuint(asfloat(heap_ByteAddressBuffer(_7034).Load<uint>((min(((_7135 < _7045) ? 1840u : _7135), 2147483584u) >> 2u) * 4))) + 4294967295u) > _7112) ? 4294967295u : 0u;
                            }
                            if (4294967295u == _7147)
                            {
                                uint _7113 = _7112 + 1u;
                                uint _8433 = _7113 << 4u;
                                uint _8434 = _8433 + 1600u;
                                uint _8435 = _8433 + 1668u;
                                uint _8436 = _8434 + _7045;
                                float _8443 = asfloat(heap_ByteAddressBuffer(_7034).Load<uint>((min(((_8436 < _7045) ? _8434 : _8436), 2147483584u) >> 2u) * 4));
                                uint _8444 = _8435 + _7045;
                                uint _8452 = _8435 + 4u;
                                uint _8453 = _8452 + _7045;
                                uint _8461 = _8435 + 8u;
                                uint _8462 = _8461 + _7045;
                                uint _8470 = _8435 + 12u;
                                uint _8471 = _8470 + _7045;
                                uint _7111 = _7110 + 1u;
                                if (_7111 < 4096u)
                                {
                                    _7110 = _7111;
                                    _7112 = _7113;
                                    _7114 = asuint(mad(_8443, _6976, asfloat(heap_ByteAddressBuffer(_7034).Load<uint>((min(((_8444 < _7045) ? _8435 : _8444), 2147483584u) >> 2u) * 4))));
                                    _7116 = asuint(mad(_8443, _6979, asfloat(heap_ByteAddressBuffer(_7034).Load<uint>((min(((_8453 < _7045) ? _8452 : _8453), 2147483584u) >> 2u) * 4))));
                                    _7118 = asuint(mad(asfloat(heap_ByteAddressBuffer(_7034).Load<uint>((min(((_8471 < _7045) ? _8470 : _8471), 2147483584u) >> 2u) * 4)), _6981, asfloat(heap_ByteAddressBuffer(_7034).Load<uint>((min(((_8462 < _7045) ? _8461 : _8462), 2147483584u) >> 2u) * 4))));
                                    continue;
                                }
                                else
                                {
                                    _8805 = false;
                                    break;
                                }
                            }
                            else
                            {
                                _8805 = true;
                                break;
                            }
                        }
                        uint _8819;
                        uint _8820;
                        uint _8821;
                        uint _8822;
                        uint _8823;
                        uint _8824;
                        bool _8941;
                        if (_8805)
                        {
                            uint _7149 = 1840u + _7045;
                            float _7169 = (((_7129 | _7130) & 2147483647u) == 0u) ? asfloat(_7129 & _7130) : max(asfloat(_7129), asfloat(_7130));
                            uint _7171 = asuint(_7169);
                            uint _7179 = uint(float(_7112));
                            uint _7180 = (0u != _7094) ? 1065353216u : 0u;
                            float _7184 = asfloat(((asuint(asfloat(heap_ByteAddressBuffer(_7034).Load<uint>((min(((_7149 < _7045) ? 1840u : _7149), 2147483584u) >> 2u) * 4))) + 4294967295u) == _7179) ? asuint((((_7171 | _7131) & 2147483647u) == 0u) ? asfloat(_7171 & _7131) : max(_7169, asfloat(_7131))) : 0u);
                            uint _7789;
                            uint _7790;
                            uint _7791;
                            uint _7792;
                            uint _7793;
                            if (1.0f > _7184)
                            {
                                uint _7186 = 1420u + _7045;
                                uint _7194 = asuint(asfloat(heap_ByteAddressBuffer(_7034).Load<uint>((min(((_7186 < _7045) ? 1420u : _7186), 2147483584u) >> 2u) * 4)));
                                uint _7195 = 1424u + _7045;
                                uint _7203 = asuint(asfloat(heap_ByteAddressBuffer(_7034).Load<uint>((min(((_7195 < _7045) ? 1424u : _7195), 2147483584u) >> 2u) * 4)));
                                uint _7207 = _7179 << 4u;
                                float _7208 = asfloat(_7180);
                                precise float _7209 = 1.0f - _7208;
                                bool _7210 = 8190u == _6929;
                                bool _7211 = 8191u == _6929;
                                uint _7212 = 1508u + _7207;
                                uint _7213 = 1428u + _7207;
                                precise float _7214 = (-0.0f) - _6981;
                                precise float _7215 = _7214 - ((_7096 || (_7008 == 0.0f)) ? 0.0f : _7100);
                                precise float _7216 = (-0.0f) - _7053;
                                precise float _7217 = (-0.0f) - _6979;
                                float _7218 = mad(_7216, _7002, _7217);
                                precise float _7219 = (-0.0f) - _6976;
                                precise float _7220 = _7219 - ((_7096 || (_6996 == 0.0f)) ? 0.0f : _7095);
                                float _7221 = float(_7194);
                                float _7222 = float(_7203);
                                uint _7224 = (_7194 * _7194) * _7203;
                                float _7225 = mad(_7221, mad(_7123, 0.5f, 0.5f), -0.5f);
                                float _7226 = mad(_7222, mad(_7126, 0.5f, 0.5f), -0.5f);
                                float _7227 = mad(_7221, mad(_7120, 0.5f, 0.5f), -0.5f);
                                float _7229 = frac(_7225);
                                float _7231 = (_7229 >= 1.0f) ? 0.999999940395355224609375f : _7229;
                                uint _7232 = asuint(_7231);
                                float _7234 = frac(_7227);
                                float _7236 = (_7234 >= 1.0f) ? 0.999999940395355224609375f : _7234;
                                uint _7237 = asuint(_7236);
                                float _7239 = frac(_7226);
                                float _7241 = (_7239 >= 1.0f) ? 0.999999940395355224609375f : _7239;
                                uint _7242 = asuint(_7241);
                                uint _7243 = uint(int(floor(_7226)));
                                uint _7244 = uint(int(floor(_7225)));
                                uint _7245 = uint(int(floor(_7227)));
                                precise float _7246 = 1.0f - _7241;
                                uint _7247 = asuint(_7246);
                                precise float _7248 = 1.0f - _7231;
                                uint _7249 = asuint(_7248);
                                precise float _7250 = 1.0f - _7236;
                                uint _7251 = asuint(_7250);
                                uint _7255;
                                uint _7257;
                                uint _7259;
                                uint _7261;
                                uint _7263;
                                uint _7252 = 0u;
                                uint _7254 = 0u;
                                uint _7256 = 0u;
                                uint _7258 = 0u;
                                uint _7260 = 0u;
                                uint _7262 = 1u;
                                bool _7265;
                                bool _7268;
                                bool _7270;
                                uint _7271;
                                uint _7272;
                                uint _7273;
                                bool _7276;
                                for (;;)
                                {
                                    uint _7264 = _7252 >> 2u;
                                    _7265 = _7264 != 0u;
                                    uint _7267 = (_7252 >> 1u) & 1u;
                                    _7268 = _7267 != 0u;
                                    uint _7269 = _7252 & 1u;
                                    _7270 = _7269 != 0u;
                                    _7271 = _7264 + _7245;
                                    _7272 = _7267 + _7244;
                                    _7273 = _7269 + _7243;
                                    _7276 = int(4294967295u) < int((_7273 | _7271) | _7272);
                                    if (_7276)
                                    {
                                        uint _8825;
                                        uint _8826;
                                        uint _8827;
                                        uint _8828;
                                        uint _8829;
                                        if ((int(_7203) <= int(_7273)) || ((int(_7194) <= int(_7272)) || (int(_7194) <= int(_7271))))
                                        {
                                            _8825 = _7254;
                                            _8826 = _7256;
                                            _8827 = _7258;
                                            _8828 = _7260;
                                            _8829 = _7262;
                                        }
                                        else
                                        {
                                            uint _7304 = asuint(heap_Buffer_float4(min(asuint(asfloat(table_lists.Load<uint>((min((((_119 + 96u) >> 5u) << 2u), 2147483584u) >> 2u) * 4))), 999999u)).Load(min(((((_7203 * _7272) + _7273) + ((_7203 * _7271) * _7194)) + (_7224 * _7179)), 134217727u)).x);
                                            uint _7305 = _7304 >> 29u;
                                            bool _7306 = 4294967295u == _7304;
                                            uint _7744;
                                            uint _7745;
                                            uint _7746;
                                            uint _7747;
                                            if ((1u == (1u & _7305)) || _7306)
                                            {
                                                _7744 = 0u;
                                                _7745 = 0u;
                                                _7746 = 0u;
                                                _7747 = 0u;
                                            }
                                            else
                                            {
                                                uint _7310 = 12u + _7213;
                                                uint _7311 = _7310 + _7045;
                                                float _7318 = asfloat(heap_ByteAddressBuffer(_7034).Load<uint>((min(((_7311 < _7045) ? _7310 : _7311), 2147483584u) >> 2u) * 4));
                                                uint _7319 = _7212 + _7045;
                                                uint _7323 = min(((_7319 < _7045) ? _7212 : _7319), 2147483584u) >> 2u;
                                                float4 _7336 = asfloat(uint4(heap_ByteAddressBuffer(_7034).Load<uint>((_7323) * 4), heap_ByteAddressBuffer(_7034).Load<uint>((_7323 + 1u) * 4), heap_ByteAddressBuffer(_7034).Load<uint>((_7323 + 2u) * 4), heap_ByteAddressBuffer(_7034).Load<uint>((_7323 + 3u) * 4)));
                                                precise float _7342 = 1.0f / _7221;
                                                precise float _7346 = 0.5f + float(_7272);
                                                precise float _7347 = 1.0f / _7222;
                                                precise float _7348 = 0.5f + float(_7271);
                                                precise float _7349 = 0.5f + float(_7273);
                                                uint _7358 = asuint(asfloat(table_lists.Load<uint>((min((((_119 + 672u) >> 5u) << 2u), 2147483584u) >> 2u) * 4)));
                                                bool _7360 = (_7358 >> 31u) != 0u;
                                                uint _7374 = _7360 ? (_7358 << 4u) : asuint(asfloat(view_shifts.Load<uint>((min((min(_7358, 2097151u) << 2u), 2147483584u) >> 2u) * 4)));
                                                uint _7375 = 8u + _7374;
                                                float _7382 = asfloat(heap_ByteAddressBuffer(min((_7360 ? 606783u : _7358), 999999u)).Load<uint>((min(((_7375 < _7374) ? 8u : _7375), 2147483584u) >> 2u) * 4));
                                                uint _7383 = 1748u + _7045;
                                                float _7390 = asfloat(heap_ByteAddressBuffer(_7034).Load<uint>((min(((_7383 < _7045) ? 1748u : _7383), 2147483584u) >> 2u) * 4));
                                                uint _7391 = 1752u + _7045;
                                                float _7398 = asfloat(heap_ByteAddressBuffer(_7034).Load<uint>((min(((_7391 < _7045) ? 1752u : _7391), 2147483584u) >> 2u) * 4));
                                                precise float _7399 = _7346 * _7342;
                                                bool _7401 = _7342 == 0.0f;
                                                precise float _7404 = _7348 * _7342;
                                                precise float _7411 = _7349 * _7347;
                                                float _7416 = mad(_7318, mad(((_7346 == 0.0f) || _7401) ? 0.0f : _7399, 2.0f, -1.0f), _7336.y);
                                                float _7417 = mad(_7318, mad(((_7348 == 0.0f) || _7401) ? 0.0f : _7404, 2.0f, -1.0f), _7336.x);
                                                precise float _7419 = _7218 + _7416;
                                                precise float _7420 = _7220 + _7417;
                                                float _7421 = mad(_7336.w, mad(((_7349 == 0.0f) || (_7347 == 0.0f)) ? 0.0f : _7411, 2.0f, -1.0f), _7336.z);
                                                precise float _7422 = _7416 - _6979;
                                                precise float _7423 = _7417 - _6976;
                                                precise float _7424 = _7419 * _7419;
                                                precise float _7425 = _7215 + _7421;
                                                precise float _7426 = _7422 * _7422;
                                                precise float _7427 = _7421 - _6981;
                                                float _7430 = mad(_7425, _7425, mad(_7420, _7420, _7424));
                                                float _7432 = rsqrt(_7430);
                                                float _7433 = sqrt(_7430);
                                                precise float _7434 = (-0.0f) - _7432;
                                                precise float _7435 = _7419 * _7434;
                                                bool _7437 = _7434 == 0.0f;
                                                float _7439 = ((_7419 == 0.0f) || _7437) ? 0.0f : _7435;
                                                precise float _7441 = _7420 * _7434;
                                                float _7444 = ((_7420 == 0.0f) || _7437) ? 0.0f : _7441;
                                                precise float _7446 = _7425 * _7432;
                                                float _7450 = ((_7425 == 0.0f) || (_7432 == 0.0f)) ? 0.0f : _7446;
                                                float _7451 = rsqrt(mad(_7427, _7427, mad(_7423, _7423, _7426)));
                                                float _7452 = abs(_7444);
                                                float _7453 = abs(_7439);
                                                uint _7455 = asuint(_7452);
                                                uint _7456 = asuint(_7453);
                                                uint _7457 = _7455 | _7456;
                                                bool _7459 = (_7457 & 2147483647u) == 0u;
                                                float _7465 = _7459 ? asfloat(_7457) : min(_7452, _7453);
                                                precise float _7469 = 5.4210108624275221700372640043497e-20f + (_7459 ? asfloat(_7455 & _7456) : max(_7452, _7453));
                                                precise float _7470 = _7451 * _7422;
                                                bool _7471 = _7451 == 0.0f;
                                                float _7474 = (_7471 || (_7422 == 0.0f)) ? 0.0f : _7470;
                                                precise float _7475 = _7451 * _7423;
                                                precise float _7479 = 1.0f / _7469;
                                                precise float _7480 = _7474 * _7002;
                                                precise float _7486 = _7465 * _7479;
                                                float _7490 = ((_7465 == 0.0f) || (_7479 == 0.0f)) ? 0.0f : _7486;
                                                precise float _7496 = 1.0f - abs(_7450);
                                                float _7497 = mad(mad(mad(mad(mad(_7490, -0.0251390971243381500244140625f, 0.0419038832187652587890625f), _7490, 0.08817707002162933349609375f), _7490, -0.2473337352275848388671875f), _7490, 0.006157201714813709259033203125f), _7490, 0.63622653484344482421875f);
                                                float _7498 = sqrt(_7496);
                                                precise float _7499 = (-0.0f) - _7497;
                                                bool _7513 = (-0.0f) < _7450;
                                                float _7514 = asfloat((_7452 < _7453) ? asuint(mad(_7499, _7490, 0.9999959468841552734375f)) : asuint(mad(_7497, _7490, 4.0675854506844189018011093139648e-06f)));
                                                precise float _7515 = (-0.0f) - _7514;
                                                float _7516 = mad(_7498, _7515, _7498);
                                                precise float _7520 = _7514 * _7498;
                                                precise float _7528 = 1.0f - _7516;
                                                precise float _7534 = 4.0f + float(1u | (10u * (((127u & _7304) << 8u) >> 8u)));
                                                precise float _7535 = 4.0f + float(1u | (10u * ((((_7304 >> 7u) & 1023u) << 8u) >> 8u)));
                                                float _7538 = asfloat((_7513 ? asuint(mad(_7515, _7498, 1.0f)) : asuint(_7516)) ^ (2147483648u & asuint(_7444)));
                                                float _7539 = mad(4.0f, _7538, _7534);
                                                float _7540 = asfloat((_7513 ? asuint(_7528) : asuint(((_7514 == 0.0f) || (_7498 == 0.0f)) ? 0.0f : _7520)) ^ (2147483648u & asuint(_7439)));
                                                float _7541 = mad(4.0f, _7540, _7535);
                                                precise float _7542 = _7390 * _7539;
                                                precise float _7547 = _7398 * _7541;
                                                float4 _7570 = heap_Texture2D_float4(min(asuint(asfloat(table_lists.Load<uint>((min((((_119 + 3328u) >> 5u) << 2u), 2147483584u) >> 2u) * 4))), 999999u)).GatherRed(_44, float2(((_7390 == 0.0f) || (_7539 == 0.0f)) ? 0.0f : _7542, ((_7398 == 0.0f) || (_7541 == 0.0f)) ? 0.0f : _7547));
                                                uint _7575 = (131071u & _7304) * 56u;
                                                uint _7584 = asuint(asfloat(table_lists.Load<uint>((min((((_119 + 1184u) >> 5u) << 2u), 2147483584u) >> 2u) * 4)));
                                                bool _7586 = (_7584 >> 31u) != 0u;
                                                uint _7597 = _7586 ? (_7584 << 4u) : asuint(asfloat(view_shifts.Load<uint>((min((min(_7584, 2097151u) << 2u), 2147483584u) >> 2u) * 4)));
                                                uint _7598 = _7575 + _7597;
                                                uint _7601 = min((_7586 ? 606783u : _7584), 999999u);
                                                uint _7605 = min(((_7598 < _7597) ? _7575 : _7598), 2147483584u) >> 2u;
                                                float2 _7612 = asfloat(uint2(heap_ByteAddressBuffer(_7601).Load<uint>((_7605) * 4), heap_ByteAddressBuffer(_7601).Load<uint>((_7605 + 1u) * 4)));
                                                uint _7614 = asuint(_7612.x);
                                                float _7630 = frac(mad(_7538, 4.0f, 3.5f));
                                                float _7632 = (_7630 >= 1.0f) ? 0.999999940395355224609375f : _7630;
                                                float _7636 = asfloat((abs(_7570.x) >= _7433) ? 1065353216u : 0u);
                                                precise float _7637 = asfloat((abs(_7570.y) >= _7433) ? 1065353216u : 0u) - _7636;
                                                float _7639 = asfloat((abs(_7570.w) >= _7433) ? 1065353216u : 0u);
                                                precise float _7640 = asfloat((abs(_7570.z) >= _7433) ? 1065353216u : 0u) - _7639;
                                                uint _7641 = (0u == (4u & _7305)) ? ((_7304 >> 17u) & 4095u) : 8189u;
                                                float _7643 = mad(_7640, _7632, _7639);
                                                precise float _7644 = _7451 * _7427;
                                                float _7648 = frac(mad(_7540, 4.0f, 3.5f));
                                                precise float _7651 = mad(_7632, _7637, _7636) - _7643;
                                                float _7652 = mad((_7471 || (_7427 == 0.0f)) ? 0.0f : _7644, _7008, mad((_7471 || (_7423 == 0.0f)) ? 0.0f : _7475, _6996, ((_7474 == 0.0f) || (_7002 == 0.0f)) ? 0.0f : _7480));
                                                float _7656 = mad(spvUnpackHalf2x16(_7614).x, 0.886227548122406005859375f, 0.0f);
                                                float _7657 = mad(_7651, (_7648 >= 1.0f) ? 0.999999940395355224609375f : _7648, _7643);
                                                float _7661 = mad(spvUnpackHalf2x16(asuint(_7612.y)).x, 0.886227548122406005859375f, 0.0f);
                                                float _7665 = mad(spvUnpackHalf2x16(_7614 >> 16u).x, 0.886227548122406005859375f, 0.0f);
                                                float _7669 = ((asuint(_7652) & 2147483647u) == 0u) ? 0.0f : max(0.0f, _7652);
                                                precise float _7670 = _7382 * _7656;
                                                bool _7671 = _7382 == 0.0f;
                                                float _7679 = ((asuint(_7657) & 2147483647u) == 0u) ? 0.0f : max(0.0f, _7657);
                                                precise float _7680 = _7382 * _7661;
                                                precise float _7685 = _7382 * _7665;
                                                precise float _7690 = _7679 * _7669;
                                                float _7694 = ((_7679 == 0.0f) || (_7669 == 0.0f)) ? 0.0f : _7690;
                                                uint _7714;
                                                if (_7211)
                                                {
                                                    bool _7696 = 0u != _7641;
                                                    bool _7697 = 8189u != _7641;
                                                    precise float _7699 = _7694 * _7208;
                                                    bool _7700 = _7694 == 0.0f;
                                                    precise float _7708 = _7694 * _7209;
                                                    _7714 = asuint((_7697 ? (!_7696) : true) ? ((_7700 || (_7209 == 0.0f)) ? 0.0f : _7708) : ((_7697 && _7696) ? ((_7700 || (_7208 == 0.0f)) ? 0.0f : _7699) : asfloat(_7641)));
                                                }
                                                else
                                                {
                                                    _7714 = _7641;
                                                }
                                                bool _7716 = !_7211;
                                                float _7721 = asfloat(_7716 ? (((_7714 == _6929) && (_7211 ? false : true)) ? 1065353216u : 0u) : _7714);
                                                precise float _7722 = _7694 * _7721;
                                                uint _7728 = asuint(_7716 ? (((_7694 == 0.0f) || (_7721 == 0.0f)) ? 0.0f : _7722) : _7721);
                                                uint _7730 = _7716 ? (_7210 ? asuint(_7694) : _7728) : _7728;
                                                float _7731 = asfloat(_7730);
                                                precise float _7732 = _7731 * _7731;
                                                precise float _7734 = 24.9999980926513671875f * _7732;
                                                float _7736 = (_7732 == 0.0f) ? 0.0f : _7734;
                                                precise float _7737 = _7736 * _7731;
                                                _7744 = asuint((_7671 || (_7656 == 0.0f)) ? 0.0f : _7670);
                                                _7745 = asuint((_7671 || (_7665 == 0.0f)) ? 0.0f : _7685);
                                                _7746 = asuint((_7671 || (_7661 == 0.0f)) ? 0.0f : _7680);
                                                _7747 = (0.20000000298023223876953125f > _7731) ? asuint(((_7736 == 0.0f) || (_7731 == 0.0f)) ? 0.0f : _7737) : _7730;
                                            }
                                            float _7752 = asfloat(_7270 ? _7242 : _7247);
                                            float _7753 = asfloat(_7265 ? _7237 : _7251);
                                            precise float _7754 = _7752 * _7753;
                                            float _7758 = ((_7752 == 0.0f) || (_7753 == 0.0f)) ? 0.0f : _7754;
                                            float _7759 = asfloat(_7268 ? _7232 : _7249);
                                            precise float _7760 = _7758 * _7759;
                                            float _7764 = ((_7758 == 0.0f) || (_7759 == 0.0f)) ? 0.0f : _7760;
                                            float _7767 = asfloat(_7747);
                                            precise float _7768 = _7767 * _7764;
                                            float _7772 = ((_7767 == 0.0f) || (_7764 == 0.0f)) ? 0.0f : _7768;
                                            _8825 = asuint(mad(_7772, asfloat(_7746), asfloat(_7254)));
                                            _8826 = asuint(mad(_7772, asfloat(_7745), asfloat(_7256)));
                                            _8827 = asuint(mad(_7772, asfloat(_7744), asfloat(_7258)));
                                            _8828 = asuint(mad(_7767, _7764, asfloat(_7260)));
                                            _8829 = uint((0u != _7262) && _7306);
                                        }
                                        _7255 = _8825;
                                        _7257 = _8826;
                                        _7259 = _8827;
                                        _7261 = _8828;
                                        _7263 = _8829;
                                    }
                                    else
                                    {
                                        _7255 = _7254;
                                        _7257 = _7256;
                                        _7259 = _7258;
                                        _7261 = _7260;
                                        _7263 = _7262;
                                    }
                                    uint _7253 = _7252 + 1u;
                                    if (_7253 == 8u)
                                    {
                                        break;
                                    }
                                    else
                                    {
                                        _7252 = _7253;
                                        _7254 = _7255;
                                        _7256 = _7257;
                                        _7258 = _7259;
                                        _7260 = _7261;
                                        _7262 = _7263;
                                        continue;
                                    }
                                }
                                _7789 = _7255;
                                _7790 = _7257;
                                _7791 = _7259;
                                _7792 = _7261;
                                _7793 = _7263;
                            }
                            else
                            {
                                _7789 = 0u;
                                _7790 = 0u;
                                _7791 = 0u;
                                _7792 = 0u;
                                _7793 = 1u;
                            }
                            float _7794 = asfloat(_7792);
                            bool _7795 = 0.0f < _7794;
                            precise float _7796 = 1.0f / _7794;
                            float _7797 = _7795 ? _7796 : _7008;
                            float _7799 = asfloat(_7791);
                            precise float _7800 = _7797 * _7799;
                            bool _7801 = _7797 == 0.0f;
                            float _7805 = _7795 ? ((_7801 || (_7799 == 0.0f)) ? 0.0f : _7800) : _7799;
                            float _7807 = asfloat(_7790);
                            precise float _7808 = _7797 * _7807;
                            float _7812 = _7795 ? ((_7801 || (_7807 == 0.0f)) ? 0.0f : _7808) : _7807;
                            float _7814 = asfloat(_7789);
                            precise float _7815 = _7797 * _7814;
                            float _7819 = _7795 ? ((_7801 || (_7814 == 0.0f)) ? 0.0f : _7815) : _7814;
                            precise float _7821 = (-0.949999988079071044921875f) + _7184;
                            precise float _7825 = 19.999996185302734375f * _7821;
                            uint _7830 = ((0u != _7793) && (0u == _6929)) ? 1065353216u : asuint((_7821 == 0.0f) ? 0.0f : _7825);
                            float _7832 = asfloat(_7830);
                            float _7837 = clamp(((_7830 & 2147483647u) == 0u) ? _7832 : max(_7832, _7832), 0.0f, 1.0f);
                            uint _7950;
                            uint _7951;
                            uint _7952;
                            uint _7953;
                            uint _7954;
                            uint _7955;
                            if ((!(0.0f < _7837)) || (0u != (_6929 | _7094)))
                            {
                                _7950 = _7003;
                                _7951 = asuint(_7797);
                                _7952 = _7094;
                                _7953 = asuint(_7819);
                                _7954 = asuint(_7812);
                                _7955 = asuint(_7805);
                            }
                            else
                            {
                                uint _7848 = asuint(asfloat(table_lists.Load<uint>((min((((_119 + 672u) >> 5u) << 2u), 2147483584u) >> 2u) * 4)));
                                bool _7850 = (_7848 >> 31u) != 0u;
                                uint _7864 = _7850 ? (_7848 << 4u) : asuint(asfloat(view_shifts.Load<uint>((min((min(_7848, 2097151u) << 2u), 2147483584u) >> 2u) * 4)));
                                uint _7865 = 8u + _7864;
                                float _7872 = asfloat(heap_ByteAddressBuffer(min((_7850 ? 606783u : _7848), 999999u)).Load<uint>((min(((_7865 < _7864) ? 8u : _7865), 2147483584u) >> 2u) * 4));
                                uint _7873 = 1996u + _7045;
                                uint _7881 = 2000u + _7045;
                                uint _7889 = 2004u + _7045;
                                float _7896 = asfloat(heap_ByteAddressBuffer(_7034).Load<uint>((min(((_7889 < _7045) ? 2004u : _7889), 2147483584u) >> 2u) * 4));
                                precise float _7898 = 1.0f - asfloat(_7180);
                                precise float _7899 = 0.886227548122406005859375f * _7898;
                                float _7901 = (_7898 == 0.0f) ? 0.0f : _7899;
                                float4 _7918 = heap_Texture2DArray_float4(min(asuint(asfloat(table_lists.Load<uint>((min((((_119 + 2304u) >> 5u) << 2u), 2147483584u) >> 2u) * 4))), 999999u)).SampleLevel(_43, float3(mad(_7896, _6976, asfloat(heap_ByteAddressBuffer(_7034).Load<uint>((min(((_7873 < _7045) ? 1996u : _7873), 2147483584u) >> 2u) * 4))), mad(_7896, _6979, asfloat(heap_ByteAddressBuffer(_7034).Load<uint>((min(((_7881 < _7045) ? 2000u : _7881), 2147483584u) >> 2u) * 4))), 0.0f), 0.0f);
                                float _7920 = _7918.x;
                                float _7921 = _7918.y;
                                float _7922 = _7918.z;
                                precise float _7923 = _7901 * _7922;
                                bool _7924 = _7901 == 0.0f;
                                precise float _7928 = _7901 * _7921;
                                float _7931 = (_7924 || (_7921 == 0.0f)) ? 0.0f : _7928;
                                precise float _7933 = _7901 * _7920;
                                precise float _7937 = (-0.0f) - _7819;
                                precise float _7939 = (-0.0f) - _7812;
                                float _7940 = mad(_7931, _7872, _7939);
                                precise float _7942 = (-0.0f) - _7805;
                                _7950 = asuint(_7940);
                                _7951 = asuint(_7931);
                                _7952 = 0u;
                                _7953 = asuint(mad(mad((_7924 || (_7922 == 0.0f)) ? 0.0f : _7923, _7872, _7937), _7837, _7819));
                                _7954 = asuint(mad(_7940, _7837, _7812));
                                _7955 = asuint(mad(mad((_7924 || (_7920 == 0.0f)) ? 0.0f : _7933, _7872, _7942), _7837, _7805));
                            }
                            float _7956 = asfloat(_7955);
                            precise float _7957 = 0.3183098733425140380859375f * _7956;
                            float _7961 = asfloat(_7954);
                            precise float _7962 = 0.3183098733425140380859375f * _7961;
                            float _7966 = asfloat(_7953);
                            precise float _7967 = 0.3183098733425140380859375f * _7966;
                            _8819 = asuint((_7956 == 0.0f) ? 0.0f : _7957);
                            _8820 = asuint((_7966 == 0.0f) ? 0.0f : _7967);
                            _8821 = asuint((_7961 == 0.0f) ? 0.0f : _7962);
                            _8822 = _7950;
                            _8823 = _7951;
                            _8824 = _7952;
                            _8941 = true;
                        }
                        else
                        {
                            _8819 = _8807;
                            _8820 = _8807;
                            _8821 = _8807;
                            _8822 = _8807;
                            _8823 = _8807;
                            _8824 = _8807;
                            _8941 = false;
                        }
                        _7971 = _8819;
                        _7972 = _8820;
                        _7973 = _8821;
                        _7974 = _8822;
                        _7975 = _8823;
                        _7976 = _8824;
                        _8803 = _8941;
                    }
                    else
                    {
                        _7971 = _6929;
                        _7972 = asuint(_6976);
                        _7973 = asuint(_6996);
                        _7974 = _7003;
                        _7975 = asuint(_7008);
                        _7976 = _7019;
                        _8803 = true;
                    }
                    uint _8806;
                    uint _8810;
                    uint _8813;
                    uint _8816;
                    bool _8935;
                    if (_8803)
                    {
                        uint _8293;
                        uint _8294;
                        uint _8295;
                        if (_7020)
                        {
                            _8293 = _7971;
                            _8294 = _7972;
                            _8295 = _7973;
                        }
                        else
                        {
                            float _7977 = asfloat(_7974);
                            precise float _7978 = 1.02332770824432373046875f * _7977;
                            bool _7979 = _7977 == 0.0f;
                            float _7980 = _7979 ? 0.0f : _7978;
                            float _7981 = asfloat(_7975);
                            precise float _7982 = 1.02332770824432373046875f * _7981;
                            bool _7983 = _7981 == 0.0f;
                            float _7984 = _7983 ? 0.0f : _7982;
                            precise float _7985 = _7977 * _7977;
                            precise float _7986 = 0.858085215091705322265625f * _7977;
                            float _7987 = _7979 ? 0.0f : _7986;
                            uint _7988 = _7976 * 56u;
                            uint _7997 = asuint(asfloat(table_lists.Load<uint>((min((((_63 + 32u) >> 5u) << 2u), 2147483584u) >> 2u) * 4)));
                            bool _7999 = (_7997 >> 31u) != 0u;
                            uint _8010 = _7999 ? (_7997 << 4u) : asuint(asfloat(view_shifts.Load<uint>((min((min(_7997, 2097151u) << 2u), 2147483584u) >> 2u) * 4)));
                            uint _8011 = _7988 + _8010;
                            uint _8014 = min((_7999 ? 606783u : _7997), 999999u);
                            uint _8018 = min(((_8011 < _8010) ? _7988 : _8011), 2147483584u) >> 2u;
                            float4 _8031 = asfloat(uint4(heap_ByteAddressBuffer(_8014).Load<uint>((_8018) * 4), heap_ByteAddressBuffer(_8014).Load<uint>((_8018 + 1u) * 4), heap_ByteAddressBuffer(_8014).Load<uint>((_8018 + 2u) * 4), heap_ByteAddressBuffer(_8014).Load<uint>((_8018 + 3u) * 4)));
                            uint _8033 = asuint(_8031.x);
                            uint _8035 = asuint(_8031.y);
                            uint _8037 = asuint(_8031.z);
                            uint _8039 = asuint(_8031.w);
                            uint _8040 = _7988 + 16u;
                            uint _8041 = _8040 + _8010;
                            uint _8045 = min(((_8041 < _8010) ? _8040 : _8041), 2147483584u) >> 2u;
                            float4 _8058 = asfloat(uint4(heap_ByteAddressBuffer(_8014).Load<uint>((_8045) * 4), heap_ByteAddressBuffer(_8014).Load<uint>((_8045 + 1u) * 4), heap_ByteAddressBuffer(_8014).Load<uint>((_8045 + 2u) * 4), heap_ByteAddressBuffer(_8014).Load<uint>((_8045 + 3u) * 4)));
                            uint _8060 = asuint(_8058.x);
                            uint _8062 = asuint(_8058.y);
                            uint _8064 = asuint(_8058.z);
                            uint _8066 = asuint(_8058.w);
                            uint _8067 = _7988 + 32u;
                            uint _8068 = _8067 + _8010;
                            uint _8072 = min(((_8068 < _8010) ? _8067 : _8068), 2147483584u) >> 2u;
                            float4 _8085 = asfloat(uint4(heap_ByteAddressBuffer(_8014).Load<uint>((_8072) * 4), heap_ByteAddressBuffer(_8014).Load<uint>((_8072 + 1u) * 4), heap_ByteAddressBuffer(_8014).Load<uint>((_8072 + 2u) * 4), heap_ByteAddressBuffer(_8014).Load<uint>((_8072 + 3u) * 4)));
                            uint _8087 = asuint(_8085.x);
                            uint _8089 = asuint(_8085.y);
                            uint _8091 = asuint(_8085.z);
                            uint _8093 = asuint(_8085.w);
                            uint _8094 = _7988 + 48u;
                            uint _8095 = _8094 + _8010;
                            uint _8099 = min(((_8095 < _8010) ? _8094 : _8095), 2147483584u) >> 2u;
                            float2 _8106 = asfloat(uint2(heap_ByteAddressBuffer(_8014).Load<uint>((_8099) * 4), heap_ByteAddressBuffer(_8014).Load<uint>((_8099 + 1u) * 4)));
                            uint _8108 = asuint(_8106.x);
                            float _8111 = asfloat(_7973);
                            precise float _8112 = 1.02332770824432373046875f * _8111;
                            bool _8113 = _8111 == 0.0f;
                            float _8114 = _8113 ? 0.0f : _8112;
                            uint _8133 = asuint(asfloat(table_lists.Load<uint>((min((((_119 + 672u) >> 5u) << 2u), 2147483584u) >> 2u) * 4)));
                            bool _8135 = (_8133 >> 31u) != 0u;
                            uint _8149 = _8135 ? (_8133 << 4u) : asuint(asfloat(view_shifts.Load<uint>((min((min(_8133, 2097151u) << 2u), 2147483584u) >> 2u) * 4)));
                            uint _8150 = 8u + _8149;
                            float _8157 = asfloat(heap_ByteAddressBuffer(min((_8135 ? 606783u : _8133), 999999u)).Load<uint>((min(((_8150 < _8149) ? 8u : _8150), 2147483584u) >> 2u) * 4));
                            precise float _8169 = 0.858085215091705322265625f * _8111;
                            float _8170 = _8113 ? 0.0f : _8169;
                            precise float _8171 = (-0.0f) - _7985;
                            float _8172 = mad(_8111, _8111, _8171);
                            precise float _8183 = _8170 * _7981;
                            bool _8184 = _8170 == 0.0f;
                            float _8186 = (_8184 || _7983) ? 0.0f : _8183;
                            precise float _8187 = _8170 * _7977;
                            float _8189 = (_8184 || _7979) ? 0.0f : _8187;
                            precise float _8201 = _7987 * _7981;
                            float _8204 = ((_7987 == 0.0f) || _7983) ? 0.0f : _8201;
                            precise float _8205 = 0.4290426075458526611328125f * _8172;
                            float _8207 = (_8172 == 0.0f) ? 0.0f : _8205;
                            precise float _8218 = _7981 * _7981;
                            float _8230 = mad(_8218, 0.743124902248382568359375f, -0.2477082908153533935546875f);
                            float _8254 = mad(spvUnpackHalf2x16(_8108).x, _8230, mad(spvUnpackHalf2x16(_8091).x, _8189, mad(spvUnpackHalf2x16(_8087).x, _8204, mad(spvUnpackHalf2x16(_8066 >> 16u).x, _8207, mad(spvUnpackHalf2x16(_8064).x, _8186, mad(spvUnpackHalf2x16(_8060).x, _7984, mad(spvUnpackHalf2x16(_8037).x, _7980, mad(spvUnpackHalf2x16(_8035 >> 16u).x, _8114, mad(spvUnpackHalf2x16(_8033).x, 0.886227548122406005859375f, 0.0f)))))))));
                            float _8259 = mad(spvUnpackHalf2x16(_8108 >> 16u).x, _8230, mad(spvUnpackHalf2x16(_8091 >> 16u).x, _8189, mad(spvUnpackHalf2x16(_8089 >> 16u).x, _8207, mad(spvUnpackHalf2x16(_8087 >> 16u).x, _8204, mad(spvUnpackHalf2x16(_8064 >> 16u).x, _8186, mad(spvUnpackHalf2x16(_8060 >> 16u).x, _7984, mad(spvUnpackHalf2x16(_8039 >> 16u).x, _8114, mad(spvUnpackHalf2x16(_8037 >> 16u).x, _7980, mad(spvUnpackHalf2x16(_8033 >> 16u).x, 0.886227548122406005859375f, 0.0f)))))))));
                            float _8263 = mad(spvUnpackHalf2x16(asuint(_8106.y)).x, _8230, mad(spvUnpackHalf2x16(_8093 >> 16u).x, _8207, mad(spvUnpackHalf2x16(_8093).x, _8189, mad(spvUnpackHalf2x16(_8089).x, _8204, mad(spvUnpackHalf2x16(_8066).x, _8186, mad(spvUnpackHalf2x16(_8062 >> 16u).x, _8114, mad(spvUnpackHalf2x16(_8062).x, _7984, mad(spvUnpackHalf2x16(_8039).x, _7980, mad(spvUnpackHalf2x16(_8035).x, 0.886227548122406005859375f, 0.0f)))))))));
                            float _8268 = ((asuint(_8254) & 2147483647u) == 0u) ? 0.0f : max(0.0f, _8254);
                            float _8272 = ((asuint(_8259) & 2147483647u) == 0u) ? 0.0f : max(0.0f, _8259);
                            float _8276 = ((asuint(_8263) & 2147483647u) == 0u) ? 0.0f : max(0.0f, _8263);
                            precise float _8277 = _8157 * _8268;
                            bool _8278 = _8157 == 0.0f;
                            precise float _8283 = _8157 * _8272;
                            precise float _8288 = _8157 * _8276;
                            _8293 = asuint((_8278 || (_8268 == 0.0f)) ? 0.0f : _8277);
                            _8294 = asuint((_8278 || (_8276 == 0.0f)) ? 0.0f : _8288);
                            _8295 = asuint((_8278 || (_8272 == 0.0f)) ? 0.0f : _8283);
                        }
                        float _8296 = asfloat(_8295);
                        precise float _8297 = 0.7153999805450439453125f * _8296;
                        precise float _8300 = 1.0f / _4609.x;
                        float nort_l2 = mad(0.07209999859333038330078125f, asfloat(_8294), mad(0.2125000059604644775390625f, asfloat(_8293), (_8296 == 0.0f) ? 0.0f : _8297));
                        float _8304 = nort_lm_ambient(nort_l2, _7020);
                        precise float _8305 = 0.999999940395355224609375f * _8304;
                        bool _8306 = _8304 == 0.0f;
                        float4 _8320 = heap_Texture2D_float4(min(asuint(asfloat(table_lists.Load<uint>((min((((_119 + 3136u) >> 5u) << 2u), 2147483584u) >> 2u) * 4))), 999999u)).Load(int3(uint2(0u, 0u), 0u));
                        float _8322 = _8320.x;
                        uint _8324 = min(_4593, 2147483584u) >> 2u;
                        float4 _8337 = asfloat(uint4(heap_ByteAddressBuffer(_4594).Load<uint>((_8324) * 4), heap_ByteAddressBuffer(_4594).Load<uint>((_8324 + 1u) * 4), heap_ByteAddressBuffer(_4594).Load<uint>((_8324 + 2u) * 4), heap_ByteAddressBuffer(_4594).Load<uint>((_8324 + 3u) * 4)));
                        float _8338 = _8337.x;
                        float _8339 = _8337.y;
                        float _8340 = _8337.z;
                        uint _8341 = asuint(_8340);
                        float _8342 = _8337.w;
                        nort_lm_seen(nort_l2, _8304, _7020, _8322, _8300, _8337);
                        precise float _8344 = 1.0f / mad(_8306 ? 0.0f : _8305, _8322, 1.0f);
                        precise float _8345 = _8344 * _8304;
                        float _8348 = ((_8344 == 0.0f) || _8306) ? 0.0f : _8345;
                        precise float _8349 = _8338 * _8300;
                        bool _8351 = _8300 == 0.0f;
                        float _8354 = clamp(((_8338 == 0.0f) || _8351) ? 0.0f : _8349, 0.0f, 1.0f);
                        precise float _8355 = _8348 * _8300;
                        float _8359 = clamp(((_8348 == 0.0f) || _8351) ? 0.0f : _8355, 0.0f, 1.0f);
                        precise float _8360 = _8354 - _8359;
                        precise float _8361 = _8339 * _8360;
                        float _8365 = ((_8339 == 0.0f) || (_8360 == 0.0f)) ? 0.0f : _8361;
                        bool _8366 = _8359 < _8354;
                        precise float _8367 = _8365 + _8359;
                        precise float _8369 = _8359 * _8354;
                        float _8374 = _8366 ? (((_8359 == 0.0f) || (_8354 == 0.0f)) ? 0.0f : _8369) : _8354;
                        precise float _8375 = 1.0f / (_8366 ? _8367 : _8360);
                        float _8376 = _8366 ? _8375 : _8360;
                        precise float _8377 = _8374 * _8376;
                        float _8382 = _8366 ? (((_8374 == 0.0f) || (_8376 == 0.0f)) ? 0.0f : _8377) : _8354;
                        bool _8383 = !_8366;
                        precise float _8384 = 1.00000095367431640625f - _8359;
                        precise float _8386 = 1.0f - _8382;
                        float _8387 = _8383 ? _8386 : _8382;
                        precise float _8388 = (-1.0f) + _8359;
                        float _8389 = _8383 ? _8388 : _8359;
                        precise float _8390 = (_8383 ? _8384 : _8322) - _8365;
                        precise float _8392 = _8389 * _8387;
                        precise float _8398 = 1.0f / (_8383 ? _8390 : _8376);
                        float _8401 = _8383 ? mad(_8383 ? (((_8389 == 0.0f) || (_8387 == 0.0f)) ? 0.0f : _8392) : _8382, _8383 ? _8398 : _8376, 1.0f) : _8382;
                        float _8407 = clamp(((asuint(_8401) & 2147483647u) == 0u) ? _8401 : max(_8401, _8401), 0.0f, 1.0f);
                        float _8408 = asfloat(_6928);
                        precise float _8409 = _4681 * _8408;
                        float _8413 = ((_4681 == 0.0f) || (_8408 == 0.0f)) ? 0.0f : _8409;
                        precise float _8414 = _8342 * _8407;
                        float _8418 = ((_8342 == 0.0f) || (_8407 == 0.0f)) ? 0.0f : _8414;
                        uint _8419 = asuint(_8418);
                        float _8426 = nort_lm_backlit((((_8341 | _8419) & 2147483647u) == 0u) ? asfloat(_8341 & _8419) : max(_8340, _8418), _8322, _8300, _8337, float3(_6976, _6979, _6981), _7020);
                        precise float _8427 = _8413 * _8426;
                        _8806 = _6930;
                        _8810 = _6931;
                        _8813 = _6932;
                        _8816 = asuint(((_8413 == 0.0f) || (_8426 == 0.0f)) ? 0.0f : _8427);
                        _8935 = true;
                    }
                    else
                    {
                        _8806 = _8807;
                        _8810 = _8807;
                        _8813 = _8807;
                        _8816 = _8807;
                        _8935 = false;
                    }
                    _8808 = _8806;
                    _8811 = _8810;
                    _8814 = _8813;
                    _8817 = _8816;
                    _8936 = _8935;
                }
                _8809 = _8808;
                _8812 = _8811;
                _8815 = _8814;
                _8818 = _8817;
                _8937 = _8936;
            }
            else
            {
                _8809 = _8807;
                _8812 = _8807;
                _8815 = _8807;
                _8818 = _8807;
                _8937 = false;
            }
            _8483 = _8809;
            _8484 = _8812;
            _8485 = _8815;
            _8486 = _8818;
            _8795 = _8937;
        }
        else
        {
            _8483 = 0u;
            _8484 = 0u;
            _8485 = 0u;
            _8486 = 0u;
            _8795 = true;
        }
        if (_8795)
        {
            uint _8496 = asuint(asfloat(table_lists.Load<uint>((min((((_63 + 160u) >> 5u) << 2u), 2147483584u) >> 2u) * 4)));
            uint _8508 = ((_8496 >> 31u) != 0u) ? (_8496 << 4u) : asuint(asfloat(view_shifts.Load<uint>((min((min(_8496, 2097151u) << 2u), 2147483584u) >> 2u) * 4)));
            uint _8509 = _4364 + _8508;
            uint _8512 = min(_8496, 999999u);
            uint _8516 = min(((_8509 < _8508) ? _4364 : _8509), 2147483584u) >> 2u;
            heap_RWByteAddressBuffer(_8512).Store((_8516) * 4, _8483.x);
            heap_RWByteAddressBuffer(_8512).Store((_8516 + 1u) * 4, _8484.x);
            heap_RWByteAddressBuffer(_8512).Store((_8516 + 2u) * 4, _8485.x);
            heap_RWByteAddressBuffer(_8512).Store((_8516 + 3u) * 4, _8486.x);
            return;
        }
    }
}

[numthreads(32, 1, 1)]
void main(SPIRV_Cross_Input stage_input)
{
    gl_WorkGroupID = stage_input.gl_WorkGroupID;
    gl_LocalInvocationID = stage_input.gl_LocalInvocationID;
    nort_lm_frame(all(gl_WorkGroupID == 0u));
    comp_main();
    nort_lm_count();
}
