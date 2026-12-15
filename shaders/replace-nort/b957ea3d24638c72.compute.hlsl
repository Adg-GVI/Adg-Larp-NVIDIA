// b957ea3d24638c72, compute: CS_LightMixer_SampleIrradianceCache, without ray tracing (CGBJ C3NORT r87; switch bit 11
// nodayb48d's day gate, icroom.hlsli, roomcells.hlsli nort_daygate; docs/topics/ray-tracing-off.md "The day gate").
//
// The run's translation (the set's README "The translation a run makes": larp translate with LARP_VIEW_LIMIT=999999 and
// LARP_HOST_MAX_WAVE=32, as the card runs it: heap view 606783, clamps 999999 and 606782, [numthreads(32, 1, 1)] as its
// DXIL declares) turned into HLSL (dxil-spirv, then SPIRV-Cross) with its bindings restored as the translation makes them
// (README "Bindings" of shaders/replace): heap views through ResourceDescriptorHeap typed as the DXIL's handles (the raw
// views' word loads as ByteAddressBuffer, at byte = word x 4; the SH store a RWByteAddressBuffer), t252 and t253 raw,
// user data b0 space0, the immediate sampler. Every name that is a number is the decompile's; those with b957_ are ours.
// Without LARP_COUNTS this file is the translation.
//
// The pass lights the light mixer's lights from the irradiance cache: per lane one light record (table 0 +0x120, 28
// bytes: +0 its place, +12 its room, +16 the previous entry, +20 a blend, +24 flags, bit 0 skip), whose SH (56 bytes a
// light: band 0's R, G, B the first three halves) it writes to table 1 +0x60. A light of a room counts only the cache's
// cells of that room's region; without ray tracing no resolve tags a cell, so with switch bit 9 (b58e's walk, efc2's tag)
// only the camera's room's cells have one.
//
// With LARP_COUNTS (the .inputs: 3592426e3e9142d8's counters' block, declared alike) and switch bit 11: per light of the
// camera's room (icroom.hlsli icr_room) that reaches its store, its L0 (0.886 x band 0's luma) goes into the day gate
// (u252 ICR_DAYGATE_ACC_AT: bit 31 set, the brightest L0's bits; b48d48f8304e5bd3 takes it, roomcells.hlsli
// nort_daygate_latch) and the counts gate_lights, gate_over (L0 at ICR_DAYGATE_L0 or more) and gate_l0_x1024; each
// group's first lane sets bit 31 (it ran) before any early out. r88 switch bit 10 (placedgate): the camera's fill light
// (the record's +24 bit 1) goes into no gate, counted gate_fill instead (docs/topics/ray-tracing-off.md "The day gate").
// Without the bits, or without LARP_COUNTS, the translation's code.

static bool _3766;

cbuffer _29_31 : register(b0, space0)
{
    float4 _31_m0[4] : packoffset(c0);
};

ByteAddressBuffer table_lists : register(t252, space1);
ByteAddressBuffer view_shifts : register(t253, space1);

// The views the code takes from the view heap by index, typed as the translation's handles.
ByteAddressBuffer heap_ByteAddressBuffer(uint i) { ByteAddressBuffer r = ResourceDescriptorHeap[i]; return r; }
Buffer<float4> heap_Buffer_float4(uint i) { Buffer<float4> r = ResourceDescriptorHeap[i]; return r; }
Texture2D<float4> heap_Texture2D_float4(uint i) { Texture2D<float4> r = ResourceDescriptorHeap[i]; return r; }
RWByteAddressBuffer heap_RWByteAddressBuffer(uint i) { RWByteAddressBuffer r = ResourceDescriptorHeap[i]; return r; }
SamplerState _34 : register(s0, space0);

#ifdef LARP_COUNTS
// CGBJ C3NORT r87: the counters' buffer (u252 space1, the .inputs' counts line), the switch's word (flags.hlsli), the
// camera's room (icroom.hlsli).
globallycoherent RWByteAddressBuffer larp_counts : register(u252, space1);
#define NORT_FLAGS_BUFFER larp_counts
#include "flags.hlsli"
#define ICR_BUFFER larp_counts
#include "icroom.hlsli"
#define B957_LIGHTS_AT (0x640u + 8u * 4u)  // 3592's block (the .inputs alike): word 4, gate_lights
#define B957_FILL_AT (0x640u + 8u * 5u)    // word 5, gate_fill (r88; was gate_lit, equal to gate_over in every line of c3nort88room-nort)
#define B957_OVER_AT (0x640u + 8u * 28u)   // word 28, gate_over
#define B957_L0_AT (0x640u + 8u * 29u)     // word 29, gate_l0_x1024

// A light of `room` whose SH band 0 (halves 0-2: R, G, B of the store's words w0, w1) was just stored: of the camera's
// room `cam`, its L0 into the day gate and the counts. Right sides first (the checks read left early, right late).
// r88 switch bit 10 (placedgate): `fill` (the camera's fill light, the record's +24 bit 1, with the bit) goes into no
// gate: it follows the camera, so it has the camera's room in every room, and lit the bathroom's gate (c3nort88room-nort:
// one light a pass there, L0 about 303). It counts gate_fill alone; gate_over and gate_l0_x1024 are the gate's lights.
void b957_gate(uint room, uint w0, uint w1, uint cam, bool fill)
{
    if ((cam == 0u) || (room != cam))
    {
        return;
    }
    float3 sh0 = float3(f16tof32(w0), f16tof32(w0 >> 16u), f16tof32(w1));
    float l0 = 0.886f * dot(sh0, float3(0.2126f, 0.7152f, 0.0722f));
    l0 = (isfinite(l0) && (l0 > 0.0f)) ? min(l0, 32767.0f) : 0.0f;
    uint64_t o64;
    larp_counts.InterlockedAdd64(B957_LIGHTS_AT, 1ull, o64);
    if (fill)
    {
        larp_counts.InterlockedAdd64(B957_FILL_AT, 1ull, o64);
        return;
    }
    if (l0 > 0.0f)
    {
        uint o;
        larp_counts.InterlockedMax(ICR_DAYGATE_ACC_AT, 0x80000000u | asuint(l0), o);
        if (l0 >= ICR_DAYGATE_L0)
        {
            larp_counts.InterlockedAdd64(B957_OVER_AT, 1ull, o64);
        }
        larp_counts.InterlockedAdd64(B957_L0_AT, uint64_t(l0 * 1024.0f + 0.5f), o64);
    }
    else
    {
        // r95: a light with no L0 yet (its cells' light not gathered) is still the room's: 1, above none (roomcells.hlsli
        // nort_daygate_latch; as a float 1.4e-45, below any light's).
        uint o;
        larp_counts.InterlockedMax(ICR_DAYGATE_ACC_AT, 0x80000001u, o);
    }
}
#endif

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
#ifdef LARP_COUNTS
    // r87 switch bit 11: the camera's room, once a wave; each group's first lane marks that the pass ran.
    bool b957_on = nort_flag(NORT_FLAG_NODAYB48D);
    bool b957_placed = nort_flag(NORT_FLAG_PLACEDGATE);   // r88 bit 10: the fill light goes into no gate
    uint b957_cam = b957_on ? icr_room() : 0u;
    if (b957_on && (gl_LocalInvocationID.x == 0u))
    {
        uint b957_o;
        larp_counts.InterlockedOr(ICR_DAYGATE_ACC_AT, 0x80000000u, b957_o);
    }
#endif
    uint _55 = ((gl_WorkGroupID.x + asuint(_31_m0[3u]).x) << 5u) + gl_LocalInvocationID.x;
    uint4 _59 = asuint(_31_m0[1u]);
    uint _60 = _59.y;
    uint _64 = _59.x;
    if (_59.z > _55)
    {
        uint _67 = _55 * 28u;
        uint _69 = _67 + 24u;
        uint _83 = asuint(asfloat(table_lists.Load<uint>((min((((_64 + 288u) >> 5u) << 2u), 2147483584u) >> 2u) * 4u)));
        bool _86 = (_83 >> 31u) != 0u;
        uint _99 = _86 ? (_83 << 4u) : asuint(asfloat(view_shifts.Load<uint>((min((min(_83, 2097151u) << 2u), 2147483584u) >> 2u) * 4u)));
        uint _100 = _69 + _99;
        uint _103 = min((_86 ? 606783u : _83), 999999u);
        uint _112 = asuint(asfloat(heap_ByteAddressBuffer(_103).Load<uint>((min(((_100 < _99) ? _69 : _100), 2147483584u) >> 2u) * 4u)));
        if (0u == (1u & _112))
        {
            uint _115 = _67 + _99;
            uint _119 = min(((_115 < _99) ? _67 : _115), 2147483584u) >> 2u;
            float3 _130 = asfloat(uint3(heap_ByteAddressBuffer(_103).Load<uint>((_119) * 4u), heap_ByteAddressBuffer(_103).Load<uint>((_119 + 1u) * 4u), heap_ByteAddressBuffer(_103).Load<uint>((_119 + 2u) * 4u)));
            float _131 = _130.x;
            float _132 = _130.y;
            float _133 = _130.z;
            uint _134 = _67 + 12u;
            uint _136 = _134 + _99;
            uint _144 = asuint(asfloat(heap_ByteAddressBuffer(_103).Load<uint>((min(((_136 < _99) ? _134 : _136), 2147483584u) >> 2u) * 4u)));
            uint _145 = _67 + 16u;
            uint _147 = _145 + _99;
            uint _155 = asuint(asfloat(heap_ByteAddressBuffer(_103).Load<uint>((min(((_147 < _99) ? _145 : _147), 2147483584u) >> 2u) * 4u)));
            uint _156 = _67 + 20u;
            uint _158 = _156 + _99;
            float _165 = asfloat(heap_ByteAddressBuffer(_103).Load<uint>((min(((_158 < _99) ? _156 : _158), 2147483584u) >> 2u) * 4u));
            bool _168 = 1u == (1u & (_112 >> 1u));
            uint _169 = _168 ? 0u : 981668463u;
            uint _180 = asuint(asfloat(table_lists.Load<uint>((min((((_64 + 640u) >> 5u) << 2u), 2147483584u) >> 2u) * 4u)));
            bool _182 = (_180 >> 31u) != 0u;
            uint _185 = min((_182 ? 606783u : _180), 999999u);
            uint _196 = _182 ? (_180 << 4u) : asuint(asfloat(view_shifts.Load<uint>((min((min(_180, 2097151u) << 2u), 2147483584u) >> 2u) * 4u)));
            uint _197 = 1588u + _196;
            uint _206 = 1592u + _196;
            uint _215 = 1596u + _196;
            uint _224 = 1600u + _196;
            float _232 = asfloat(heap_ByteAddressBuffer(_185).Load<uint>((min(((_224 < _196) ? 1600u : _224), 2147483584u) >> 2u) * 4u));
            uint _233 = 1680u + _196;
            uint _243 = asuint(mad(_232, _131, asfloat(heap_ByteAddressBuffer(_185).Load<uint>((min(((_197 < _196) ? 1588u : _197), 2147483584u) >> 2u) * 4u))));
            bool _244 = 0u != _144;
            uint _246 = asuint(mad(_232, _132, asfloat(heap_ByteAddressBuffer(_185).Load<uint>((min(((_206 < _196) ? 1592u : _206), 2147483584u) >> 2u) * 4u))));
            uint _248 = asuint(mad(asfloat(heap_ByteAddressBuffer(_185).Load<uint>((min(((_233 < _196) ? 1680u : _233), 2147483584u) >> 2u) * 4u)), _133, asfloat(heap_ByteAddressBuffer(_185).Load<uint>((min(((_215 < _196) ? 1596u : _215), 2147483584u) >> 2u) * 4u))));
            uint _251;
            _251 = 0u;
            bool _3765;
            uint _249 = 0u;
            uint _253 = _243;
            uint _255 = _246;
            uint _257 = _248;
            float _259;
            float _263;
            float _266;
            uint _269;
            uint _271;
            uint _272;
            bool _276;
            for (;;)
            {
                _259 = asfloat(_253);
                _263 = asfloat(_255);
                _266 = asfloat(_257);
                _269 = 2147483647u & _253;
                _271 = 2147483647u & _255;
                _272 = 2147483647u & _257;
                _276 = (abs(_266) >= 1.0f) ? false : ((abs(_263) >= 1.0f) ? false : (!(abs(_259) >= 1.0f)));
                uint _291;
                if (_276)
                {
                    _291 = 0u;
                }
                else
                {
                    uint _277 = 1840u + _196;
                    _291 = ((asuint(asfloat(heap_ByteAddressBuffer(_185).Load<uint>((min(((_277 < _196) ? 1840u : _277), 2147483584u) >> 2u) * 4u))) + 4294967295u) > _251) ? 4294967295u : 0u;
                }
                if (4294967295u == _291)
                {
                    uint _252 = _251 + 1u;
                    uint _3531 = _252 << 4u;
                    uint _3532 = _3531 + 1588u;
                    uint _3533 = _3531 + 1680u;
                    uint _3534 = _3532 + _196;
                    uint _3542 = _3532 + 4u;
                    uint _3543 = _3542 + _196;
                    uint _3551 = _3532 + 8u;
                    uint _3552 = _3551 + _196;
                    uint _3560 = _3532 + 12u;
                    uint _3561 = _3560 + _196;
                    float _3568 = asfloat(heap_ByteAddressBuffer(_185).Load<uint>((min(((_3561 < _196) ? _3560 : _3561), 2147483584u) >> 2u) * 4u));
                    uint _3569 = _3533 + _196;
                    uint _250 = _249 + 1u;
                    if (_250 < 4096u)
                    {
                        _249 = _250;
                        _251 = _252;
                        _253 = asuint(mad(_3568, _131, asfloat(heap_ByteAddressBuffer(_185).Load<uint>((min(((_3534 < _196) ? _3532 : _3534), 2147483584u) >> 2u) * 4u))));
                        _255 = asuint(mad(_3568, _132, asfloat(heap_ByteAddressBuffer(_185).Load<uint>((min(((_3543 < _196) ? _3542 : _3543), 2147483584u) >> 2u) * 4u))));
                        _257 = asuint(mad(asfloat(heap_ByteAddressBuffer(_185).Load<uint>((min(((_3569 < _196) ? _3533 : _3569), 2147483584u) >> 2u) * 4u)), _133, asfloat(heap_ByteAddressBuffer(_185).Load<uint>((min(((_3552 < _196) ? _3551 : _3552), 2147483584u) >> 2u) * 4u))));
                        continue;
                    }
                    else
                    {
                        _3765 = false;
                        break;
                    }
                }
                else
                {
                    _3765 = true;
                    break;
                }
            }
            if (_3765)
            {
                uint _293 = 1840u + _196;
                uint _303 = uint(float(_251));
                float _313 = (((_269 | _271) & 2147483647u) == 0u) ? asfloat(_269 & _271) : max(asfloat(_269), asfloat(_271));
                uint _315 = asuint(_313);
                bool _323 = 1.0f > ((((_315 | _272) & 2147483647u) == 0u) ? asfloat(_315 & _272) : max(_313, asfloat(_272)));
                bool _324 = (asuint(asfloat(heap_ByteAddressBuffer(_185).Load<uint>((min(((_293 < _196) ? 1840u : _293), 2147483584u) >> 2u) * 4u))) + 4294967295u) != _303;
                uint _1282;
                uint _1283;
                uint _1284;
                uint _1285;
                uint _1286;
                uint _1287;
                uint _1288;
                uint _1289;
                uint _1290;
                uint _1291;
                uint _1292;
                uint _1293;
                uint _1294;
                uint _1295;
                uint _1296;
                uint _1297;
                uint _1298;
                uint _1299;
                uint _1300;
                uint _1301;
                uint _1302;
                uint _1303;
                uint _1304;
                uint _1305;
                uint _1306;
                uint _1307;
                uint _1308;
                uint _1309;
                uint _1310;
                if (_324 ? false : (!_323))
                {
                    _1282 = 0u;
                    _1283 = 0u;
                    _1284 = 0u;
                    _1285 = 0u;
                    _1286 = 0u;
                    _1287 = 0u;
                    _1288 = 0u;
                    _1289 = 0u;
                    _1290 = 0u;
                    _1291 = 0u;
                    _1292 = 0u;
                    _1293 = 0u;
                    _1294 = 0u;
                    _1295 = 0u;
                    _1296 = 0u;
                    _1297 = 0u;
                    _1298 = 0u;
                    _1299 = 0u;
                    _1300 = 0u;
                    _1301 = 0u;
                    _1302 = 0u;
                    _1303 = 0u;
                    _1304 = 0u;
                    _1305 = 0u;
                    _1306 = 0u;
                    _1307 = 0u;
                    _1308 = 0u;
                    _1309 = 0u;
                    _1310 = 0u;
                }
                else
                {
                    uint _327 = 1420u + _196;
                    uint _336 = asuint(asfloat(heap_ByteAddressBuffer(_185).Load<uint>((min(((_327 < _196) ? 1420u : _327), 2147483584u) >> 2u) * 4u)));
                    uint _337 = 1424u + _196;
                    uint _346 = asuint(asfloat(heap_ByteAddressBuffer(_185).Load<uint>((min(((_337 < _196) ? 1424u : _337), 2147483584u) >> 2u) * 4u)));
                    uint _347 = _168 ? 1048576000u : 0u;
                    float _349 = mad(_259, 0.5f, 0.5f);
                    float _351 = mad(_263, 0.5f, 0.5f);
                    float _352 = mad(_266, 0.5f, 0.5f);
                    bool _353 = 8191u == _144;
                    uint _357 = WaveReadLaneFirst(asuint(float(_336)));
                    uint _360 = WaveReadLaneFirst(asuint(float(_346)));
                    uint _361 = _303 << 4u;
                    uint _362 = 1428u + _361;
                    uint _364 = 1508u + _361;
                    uint _369;
                    uint _371;
                    uint _373;
                    uint _375;
                    uint _377;
                    uint _379;
                    uint _381;
                    uint _383;
                    uint _385;
                    uint _387;
                    uint _389;
                    uint _391;
                    uint _393;
                    uint _395;
                    uint _397;
                    uint _399;
                    uint _401;
                    uint _403;
                    uint _405;
                    uint _407;
                    uint _409;
                    uint _411;
                    uint _413;
                    uint _415;
                    uint _417;
                    uint _419;
                    uint _421;
                    uint _423;
                    uint _425;
                    uint _366 = 0u;
                    uint _368 = 0u;
                    uint _370 = 0u;
                    uint _372 = 0u;
                    uint _374 = 0u;
                    uint _376 = 0u;
                    uint _378 = 0u;
                    uint _380 = 0u;
                    uint _382 = 0u;
                    uint _384 = 0u;
                    uint _386 = 0u;
                    uint _388 = 0u;
                    uint _390 = 0u;
                    uint _392 = 0u;
                    uint _394 = 0u;
                    uint _396 = 0u;
                    uint _398 = 0u;
                    uint _400 = 0u;
                    uint _402 = 0u;
                    uint _404 = 0u;
                    uint _406 = 0u;
                    uint _408 = 0u;
                    uint _410 = 0u;
                    uint _412 = 0u;
                    uint _414 = 0u;
                    uint _416 = 0u;
                    uint _418 = 0u;
                    uint _420 = 0u;
                    uint _422 = 0u;
                    uint _424 = 0u;
                    float _426;
                    float _427;
                    bool _430;
                    bool _432;
                    bool _435;
                    uint _438;
                    float _439;
                    float _440;
                    uint _443;
                    float _444;
                    uint _447;
                    bool _450;
                    for (;;)
                    {
                        _426 = asfloat(_360);
                        _427 = mad(_426, _352, -0.5f);
                        uint _429 = _366 & 1u;
                        _430 = _429 != 0u;
                        uint _431 = _366 >> 2u;
                        _432 = _431 != 0u;
                        uint _434 = (_366 >> 1u) & 1u;
                        _435 = _434 != 0u;
                        _438 = _429 + uint(int(floor(_427)));
                        _439 = asfloat(_357);
                        _440 = mad(_439, _349, -0.5f);
                        _443 = _431 + uint(int(floor(_440)));
                        _444 = mad(_439, _351, -0.5f);
                        _447 = _434 + uint(int(floor(_444)));
                        _450 = int(4294967295u) < int((_438 | _443) | _447);
                        if (_450)
                        {
                            uint _3767;
                            uint _3768;
                            uint _3769;
                            uint _3770;
                            uint _3771;
                            uint _3772;
                            uint _3773;
                            uint _3774;
                            uint _3775;
                            uint _3776;
                            uint _3777;
                            uint _3778;
                            uint _3779;
                            uint _3780;
                            uint _3781;
                            uint _3782;
                            uint _3783;
                            uint _3784;
                            uint _3785;
                            uint _3786;
                            uint _3787;
                            uint _3788;
                            uint _3789;
                            uint _3790;
                            uint _3791;
                            uint _3792;
                            uint _3793;
                            uint _3794;
                            uint _3795;
                            if ((int(_346) <= int(_438)) || ((int(_336) <= int(_447)) || (int(_336) <= int(_443))))
                            {
                                _3767 = _368;
                                _3768 = _370;
                                _3769 = _372;
                                _3770 = _374;
                                _3771 = _376;
                                _3772 = _378;
                                _3773 = _380;
                                _3774 = _382;
                                _3775 = _384;
                                _3776 = _386;
                                _3777 = _388;
                                _3778 = _390;
                                _3779 = _392;
                                _3780 = _394;
                                _3781 = _396;
                                _3782 = _398;
                                _3783 = _400;
                                _3784 = _402;
                                _3785 = _404;
                                _3786 = _406;
                                _3787 = _408;
                                _3788 = _410;
                                _3789 = _412;
                                _3790 = _414;
                                _3791 = _416;
                                _3792 = _418;
                                _3793 = _420;
                                _3794 = _422;
                                _3795 = _424;
                            }
                            else
                            {
                                uint _483 = asuint(heap_Buffer_float4(min(asuint(asfloat(table_lists.Load<uint>((min((((_64 + 704u) >> 5u) << 2u), 2147483584u) >> 2u) * 4u))), 999999u)).Load(min(((((_346 * _447) + _438) + ((_346 * _443) * _336)) + (((_336 * _336) * _346) * _303)), 134217727u)).x);
                                uint _484 = _483 >> 29u;
                                uint _1097;
                                uint _1098;
                                uint _1099;
                                uint _1100;
                                uint _1101;
                                uint _1102;
                                uint _1103;
                                uint _1104;
                                uint _1105;
                                uint _1106;
                                uint _1107;
                                uint _1108;
                                uint _1109;
                                uint _1110;
                                uint _1111;
                                uint _1112;
                                uint _1113;
                                uint _1114;
                                uint _1115;
                                uint _1116;
                                uint _1117;
                                uint _1118;
                                uint _1119;
                                uint _1120;
                                uint _1121;
                                uint _1122;
                                uint _1123;
                                uint _1124;
                                uint _1125;
                                if ((1u == (1u & _484)) || (4294967295u == _483))
                                {
                                    _1097 = 0u;
                                    _1098 = 0u;
                                    _1099 = 0u;
                                    _1100 = 0u;
                                    _1101 = 0u;
                                    _1102 = 0u;
                                    _1103 = 0u;
                                    _1104 = 0u;
                                    _1105 = 0u;
                                    _1106 = 0u;
                                    _1107 = 0u;
                                    _1108 = 0u;
                                    _1109 = 0u;
                                    _1110 = 0u;
                                    _1111 = 0u;
                                    _1112 = 0u;
                                    _1113 = 0u;
                                    _1114 = 0u;
                                    _1115 = 0u;
                                    _1116 = 0u;
                                    _1117 = 0u;
                                    _1118 = 0u;
                                    _1119 = 0u;
                                    _1120 = 0u;
                                    _1121 = 0u;
                                    _1122 = 0u;
                                    _1123 = 0u;
                                    _1124 = 0u;
                                    _1125 = 0u;
                                }
                                else
                                {
                                    uint _490 = _362 + _196;
                                    uint _494 = min(((_490 < _196) ? _362 : _490), 2147483584u) >> 2u;
                                    float4 _507 = asfloat(uint4(heap_ByteAddressBuffer(_185).Load<uint>((_494) * 4u), heap_ByteAddressBuffer(_185).Load<uint>((_494 + 1u) * 4u), heap_ByteAddressBuffer(_185).Load<uint>((_494 + 2u) * 4u), heap_ByteAddressBuffer(_185).Load<uint>((_494 + 3u) * 4u)));
                                    float _511 = _507.w;
                                    uint _512 = 12u + _364;
                                    uint _513 = _512 + _196;
                                    precise float _522 = 1.0f / _439;
                                    uint _525 = 1748u + _196;
                                    float _533 = asfloat(heap_ByteAddressBuffer(_185).Load<uint>((min(((_525 < _196) ? 1748u : _525), 2147483584u) >> 2u) * 4u));
                                    uint _534 = 1752u + _196;
                                    float _542 = asfloat(heap_ByteAddressBuffer(_185).Load<uint>((min(((_534 < _196) ? 1752u : _534), 2147483584u) >> 2u) * 4u));
                                    precise float _543 = 0.5f + float(_447);
                                    precise float _544 = 1.0f / _426;
                                    precise float _545 = 0.5f + float(_443);
                                    precise float _546 = 0.5f + float(_438);
                                    precise float _547 = _543 * _522;
                                    bool _550 = _522 == 0.0f;
                                    precise float _553 = _545 * _522;
                                    precise float _562 = _546 * _544;
                                    uint _571 = (131071u & _483) * 56u;
                                    uint _582 = asuint(asfloat(table_lists.Load<uint>((min((((_64 + 256u) >> 5u) << 2u), 2147483584u) >> 2u) * 4u)));
                                    bool _584 = (_582 >> 31u) != 0u;
                                    uint _595 = _584 ? (_582 << 4u) : asuint(asfloat(view_shifts.Load<uint>((min((min(_582, 2097151u) << 2u), 2147483584u) >> 2u) * 4u)));
                                    uint _596 = _571 + _595;
                                    uint _599 = min((_584 ? 606783u : _582), 999999u);
                                    uint _603 = min(((_596 < _595) ? _571 : _596), 2147483584u) >> 2u;
                                    float4 _616 = asfloat(uint4(heap_ByteAddressBuffer(_599).Load<uint>((_603) * 4u), heap_ByteAddressBuffer(_599).Load<uint>((_603 + 1u) * 4u), heap_ByteAddressBuffer(_599).Load<uint>((_603 + 2u) * 4u), heap_ByteAddressBuffer(_599).Load<uint>((_603 + 3u) * 4u)));
                                    uint _618 = asuint(_616.x);
                                    uint _620 = asuint(_616.y);
                                    uint _622 = asuint(_616.z);
                                    uint _624 = asuint(_616.w);
                                    precise float _625 = (-0.0f) - _132;
                                    precise float _628 = (-0.0f) - _131;
                                    precise float _630 = (-0.0f) - _133;
                                    precise float _632 = mad(_511, mad(((_543 == 0.0f) || _550) ? 0.0f : _547, 2.0f, -1.0f), _625) + _507.y;
                                    precise float _633 = mad(_511, mad(((_545 == 0.0f) || _550) ? 0.0f : _553, 2.0f, -1.0f), _628) + _507.x;
                                    precise float _634 = mad(asfloat(heap_ByteAddressBuffer(_185).Load<uint>((min(((_513 < _196) ? _512 : _513), 2147483584u) >> 2u) * 4u)), mad(((_546 == 0.0f) || (_544 == 0.0f)) ? 0.0f : _562, 2.0f, -1.0f), _630) + _507.z;
                                    precise float _635 = _632 * _632;
                                    float _637 = mad(_634, _634, mad(_633, _633, _635));
                                    float _638 = rsqrt(_637);
                                    precise float _650 = (-0.0f) - _638;
                                    precise float _651 = _632 * _650;
                                    bool _653 = _650 == 0.0f;
                                    float _655 = ((_632 == 0.0f) || _653) ? 0.0f : _651;
                                    precise float _657 = _633 * _650;
                                    float _660 = ((_633 == 0.0f) || _653) ? 0.0f : _657;
                                    precise float _662 = _634 * _638;
                                    float _666 = ((_634 == 0.0f) || (_638 == 0.0f)) ? 0.0f : _662;
                                    precise float _668 = sqrt(_637) + asfloat(_347);
                                    float _669 = abs(_660);
                                    float _670 = abs(_655);
                                    uint _672 = asuint(_669);
                                    uint _673 = asuint(_670);
                                    uint _674 = _672 | _673;
                                    bool _676 = (_674 & 2147483647u) == 0u;
                                    float _682 = _676 ? asfloat(_674) : min(_669, _670);
                                    precise float _687 = 5.4210108624275221700372640043497e-20f + (_676 ? asfloat(_672 & _673) : max(_669, _670));
                                    precise float _689 = 1.0f / _687;
                                    precise float _690 = _682 * _689;
                                    float _694 = ((_682 == 0.0f) || (_689 == 0.0f)) ? 0.0f : _690;
                                    precise float _705 = 1.0f - abs(_666);
                                    float _706 = mad(mad(mad(mad(mad(_694, -0.0251390971243381500244140625f, 0.0419038832187652587890625f), _694, 0.08817707002162933349609375f), _694, -0.2473337352275848388671875f), _694, 0.006157201714813709259033203125f), _694, 0.63622653484344482421875f);
                                    float _708 = sqrt(_705);
                                    precise float _709 = (-0.0f) - _706;
                                    bool _733 = (-0.0f) < _666;
                                    float _734 = asfloat((_669 < _670) ? asuint(mad(_709, _694, 0.9999959468841552734375f)) : asuint(mad(_706, _694, 4.0675854506844189018011093139648e-06f)));
                                    precise float _735 = (-0.0f) - _734;
                                    float _736 = mad(_708, _735, _708);
                                    precise float _740 = _734 * _708;
                                    precise float _748 = 1.0f - _736;
                                    precise float _754 = 4.0f + float(1u | (10u * (((127u & _483) << 8u) >> 8u)));
                                    precise float _756 = 4.0f + float(1u | (10u * ((((_483 >> 7u) & 1023u) << 8u) >> 8u)));
                                    float _759 = asfloat((_733 ? asuint(mad(_735, _708, 1.0f)) : asuint(_736)) ^ (2147483648u & asuint(_660)));
                                    float _760 = mad(4.0f, _759, _754);
                                    float _761 = asfloat((_733 ? asuint(_748) : asuint(((_734 == 0.0f) || (_708 == 0.0f)) ? 0.0f : _740)) ^ (2147483648u & asuint(_655)));
                                    float _762 = mad(4.0f, _761, _756);
                                    precise float _765 = _533 * _760;
                                    precise float _770 = _542 * _762;
                                    float _775 = frac(mad(_761, 4.0f, 3.5f));
                                    float4 _801 = heap_Texture2D_float4(min(asuint(asfloat(table_lists.Load<uint>((min((((_64 + 2080u) >> 5u) << 2u), 2147483584u) >> 2u) * 4u))), 999999u)).GatherRed(_34, float2(((_533 == 0.0f) || (_760 == 0.0f)) ? 0.0f : _765, ((_542 == 0.0f) || (_762 == 0.0f)) ? 0.0f : _770));
                                    uint _806 = _571 + 16u;
                                    uint _807 = _806 + _595;
                                    uint _811 = min(((_807 < _595) ? _806 : _807), 2147483584u) >> 2u;
                                    float4 _824 = asfloat(uint4(heap_ByteAddressBuffer(_599).Load<uint>((_811) * 4u), heap_ByteAddressBuffer(_599).Load<uint>((_811 + 1u) * 4u), heap_ByteAddressBuffer(_599).Load<uint>((_811 + 2u) * 4u), heap_ByteAddressBuffer(_599).Load<uint>((_811 + 3u) * 4u)));
                                    uint _826 = asuint(_824.x);
                                    uint _828 = asuint(_824.y);
                                    uint _830 = asuint(_824.z);
                                    uint _832 = asuint(_824.w);
                                    uint _833 = _571 + 32u;
                                    uint _835 = _833 + _595;
                                    uint _839 = min(((_835 < _595) ? _833 : _835), 2147483584u) >> 2u;
                                    float4 _852 = asfloat(uint4(heap_ByteAddressBuffer(_599).Load<uint>((_839) * 4u), heap_ByteAddressBuffer(_599).Load<uint>((_839 + 1u) * 4u), heap_ByteAddressBuffer(_599).Load<uint>((_839 + 2u) * 4u), heap_ByteAddressBuffer(_599).Load<uint>((_839 + 3u) * 4u)));
                                    uint _854 = asuint(_852.x);
                                    uint _856 = asuint(_852.y);
                                    uint _858 = asuint(_852.z);
                                    uint _860 = asuint(_852.w);
                                    uint _861 = _571 + 48u;
                                    uint _863 = _861 + _595;
                                    uint _867 = min(((_863 < _595) ? _861 : _863), 2147483584u) >> 2u;
                                    float2 _875 = asfloat(uint2(heap_ByteAddressBuffer(_599).Load<uint>((_867) * 4u), heap_ByteAddressBuffer(_599).Load<uint>((_867 + 1u) * 4u)));
                                    uint _877 = asuint(_875.x);
                                    uint _879 = asuint(_875.y);
                                    float _894 = frac(mad(_759, 4.0f, 3.5f));
                                    float _896 = (_894 >= 1.0f) ? 0.999999940395355224609375f : _894;
                                    float _908 = asfloat((abs(_801.x) >= _668) ? 1065353216u : 0u);
                                    precise float _909 = asfloat((abs(_801.y) >= _668) ? 1065353216u : 0u) - _908;
                                    float _911 = asfloat((abs(_801.w) >= _668) ? 1065353216u : 0u);
                                    precise float _912 = asfloat((abs(_801.z) >= _668) ? 1065353216u : 0u) - _911;
                                    float _927 = mad(_912, _896, _911);
                                    precise float _942 = mad(_896, _909, _908) - _927;
                                    float _958 = mad(_942, (_775 >= 1.0f) ? 0.999999940395355224609375f : _775, _927);
                                    uint _959 = asuint(_958);
                                    uint _960 = (0u == (4u & _484)) ? ((_483 >> 17u) & 4095u) : 8189u;
                                    float _1033 = (((_959 | _169) & 2147483647u) == 0u) ? asfloat(_959 & _169) : max(_958, asfloat(_169));
                                    bool _1035 = _353 ? false : true;
                                    uint _1061;
                                    if (_1035)
                                    {
                                        _1061 = _960;
                                    }
                                    else
                                    {
                                        bool _1037 = 0u != _960;
                                        bool _1038 = 8189u != _960;
                                        bool _1040 = _324 || _323;
                                        float _1043 = asfloat(_244 ? 1065353216u : 0u);
                                        precise float _1044 = _1033 * _1043;
                                        bool _1045 = _1033 == 0.0f;
                                        float _1050 = (_1038 && (_1037 && _1040)) ? ((_1045 || (_1043 == 0.0f)) ? 0.0f : _1044) : asfloat(_960);
                                        bool _1052 = _1038 ? (_1037 ? false : _1040) : _1040;
                                        precise float _1053 = 1.0f - _1043;
                                        float _1054 = _1052 ? _1053 : _1050;
                                        precise float _1055 = _1033 * _1054;
                                        _1061 = asuint(_1052 ? ((_1045 || (_1054 == 0.0f)) ? 0.0f : _1055) : _1050);
                                    }
                                    bool _1065 = _353 ? (_324 ? false : (_323 ? false : true)) : true;
                                    float _1071 = asfloat(_1035 ? (((_1061 == _144) && _1065) ? 1065353216u : 0u) : _1061);
                                    precise float _1072 = _1033 * _1071;
                                    uint _1078 = asuint(_1035 ? (((_1033 == 0.0f) || (_1071 == 0.0f)) ? 0.0f : _1072) : _1071);
                                    uint _1081 = _1035 ? (((8190u == _144) && _1065) ? asuint(_1033) : _1078) : _1078;
                                    float _1082 = asfloat(_1081);
                                    precise float _1083 = _1082 * _1082;
                                    precise float _1086 = 24.9999980926513671875f * _1083;
                                    float _1089 = (_1083 == 0.0f) ? 0.0f : _1086;
                                    precise float _1090 = _1089 * _1082;
                                    _1097 = asuint(spvUnpackHalf2x16((_620 >> 16u) & 65535u).x);
                                    _1098 = asuint(spvUnpackHalf2x16((_624 >> 16u) & 65535u).x);
                                    _1099 = asuint(spvUnpackHalf2x16((_828 >> 16u) & 65535u).x);
                                    _1100 = asuint(spvUnpackHalf2x16((_832 >> 16u) & 65535u).x);
                                    _1101 = asuint(spvUnpackHalf2x16((_856 >> 16u) & 65535u).x);
                                    _1102 = asuint(spvUnpackHalf2x16((_860 >> 16u) & 65535u).x);
                                    _1103 = asuint(spvUnpackHalf2x16(_624 & 65535u).x);
                                    _1104 = asuint(spvUnpackHalf2x16((_879 >> 16u) & 65535u).x);
                                    _1105 = asuint(spvUnpackHalf2x16(_828 & 65535u).x);
                                    _1106 = asuint(spvUnpackHalf2x16(_620 & 65535u).x);
                                    _1107 = asuint(spvUnpackHalf2x16(_832 & 65535u).x);
                                    _1108 = asuint(spvUnpackHalf2x16(_856 & 65535u).x);
                                    _1109 = asuint(spvUnpackHalf2x16(_860 & 65535u).x);
                                    _1110 = asuint(spvUnpackHalf2x16((_622 >> 16u) & 65535u).x);
                                    _1111 = asuint(spvUnpackHalf2x16((_618 >> 16u) & 65535u).x);
                                    _1112 = asuint(spvUnpackHalf2x16((_826 >> 16u) & 65535u).x);
                                    _1113 = asuint(spvUnpackHalf2x16((_830 >> 16u) & 65535u).x);
                                    _1114 = asuint(spvUnpackHalf2x16((_854 >> 16u) & 65535u).x);
                                    _1115 = asuint(spvUnpackHalf2x16((_858 >> 16u) & 65535u).x);
                                    _1116 = asuint(spvUnpackHalf2x16(_622 & 65535u).x);
                                    _1117 = asuint(spvUnpackHalf2x16(_618 & 65535u).x);
                                    _1118 = asuint(spvUnpackHalf2x16(_826 & 65535u).x);
                                    _1119 = asuint(spvUnpackHalf2x16(_830 & 65535u).x);
                                    _1120 = asuint(spvUnpackHalf2x16(_854 & 65535u).x);
                                    _1121 = asuint(spvUnpackHalf2x16(_858 & 65535u).x);
                                    _1122 = asuint(spvUnpackHalf2x16(_879 & 65535u).x);
                                    _1123 = asuint(spvUnpackHalf2x16((_877 >> 16u) & 65535u).x);
                                    _1124 = asuint(spvUnpackHalf2x16(_877 & 65535u).x);
                                    _1125 = (0.20000000298023223876953125f > _1082) ? asuint(((_1089 == 0.0f) || (_1082 == 0.0f)) ? 0.0f : _1090) : _1081;
                                }
                                float _1126 = frac(_427);
                                float _1128 = (_1126 >= 1.0f) ? 0.999999940395355224609375f : _1126;
                                float _1130 = frac(_440);
                                float _1132 = (_1130 >= 1.0f) ? 0.999999940395355224609375f : _1130;
                                float _1134 = frac(_444);
                                float _1136 = (_1134 >= 1.0f) ? 0.999999940395355224609375f : _1134;
                                precise float _1138 = 1.0f - _1132;
                                precise float _1140 = 1.0f - _1128;
                                precise float _1142 = 1.0f - _1136;
                                float _1146 = asfloat(_430 ? asuint(_1128) : asuint(_1140));
                                float _1147 = asfloat(_432 ? asuint(_1132) : asuint(_1138));
                                precise float _1148 = _1146 * _1147;
                                float _1152 = ((_1146 == 0.0f) || (_1147 == 0.0f)) ? 0.0f : _1148;
                                float _1154 = asfloat(_435 ? asuint(_1136) : asuint(_1142));
                                precise float _1155 = _1152 * _1154;
                                float _1159 = ((_1152 == 0.0f) || (_1154 == 0.0f)) ? 0.0f : _1155;
                                float _1160 = asfloat(_1125);
                                precise float _1161 = _1160 * _1159;
                                float _1165 = ((_1160 == 0.0f) || (_1159 == 0.0f)) ? 0.0f : _1161;
                                _3767 = asuint(mad(_1165, asfloat(_1104), asfloat(_368)));
                                _3768 = asuint(mad(_1165, asfloat(_1122), asfloat(_370)));
                                _3769 = asuint(mad(_1165, asfloat(_1123), asfloat(_372)));
                                _3770 = asuint(mad(_1165, asfloat(_1124), asfloat(_374)));
                                _3771 = asuint(mad(_1165, asfloat(_1102), asfloat(_376)));
                                _3772 = asuint(mad(_1165, asfloat(_1109), asfloat(_378)));
                                _3773 = asuint(mad(_1165, asfloat(_1115), asfloat(_380)));
                                _3774 = asuint(mad(_1165, asfloat(_1121), asfloat(_382)));
                                _3775 = asuint(mad(_1165, asfloat(_1101), asfloat(_384)));
                                _3776 = asuint(mad(_1165, asfloat(_1108), asfloat(_386)));
                                _3777 = asuint(mad(_1165, asfloat(_1114), asfloat(_388)));
                                _3778 = asuint(mad(_1165, asfloat(_1120), asfloat(_390)));
                                _3779 = asuint(mad(_1165, asfloat(_1100), asfloat(_392)));
                                _3780 = asuint(mad(_1165, asfloat(_1107), asfloat(_394)));
                                _3781 = asuint(mad(_1165, asfloat(_1113), asfloat(_396)));
                                _3782 = asuint(mad(_1165, asfloat(_1119), asfloat(_398)));
                                _3783 = asuint(mad(_1165, asfloat(_1099), asfloat(_400)));
                                _3784 = asuint(mad(_1165, asfloat(_1105), asfloat(_402)));
                                _3785 = asuint(mad(_1165, asfloat(_1112), asfloat(_404)));
                                _3786 = asuint(mad(_1165, asfloat(_1118), asfloat(_406)));
                                _3787 = asuint(mad(_1165, asfloat(_1098), asfloat(_408)));
                                _3788 = asuint(mad(_1165, asfloat(_1103), asfloat(_410)));
                                _3789 = asuint(mad(_1165, asfloat(_1110), asfloat(_412)));
                                _3790 = asuint(mad(_1165, asfloat(_1116), asfloat(_414)));
                                _3791 = asuint(mad(_1165, asfloat(_1097), asfloat(_416)));
                                _3792 = asuint(mad(_1165, asfloat(_1106), asfloat(_418)));
                                _3793 = asuint(mad(_1165, asfloat(_1111), asfloat(_420)));
                                _3794 = asuint(mad(_1165, asfloat(_1117), asfloat(_422)));
                                _3795 = asuint(mad(_1160, _1159, asfloat(_424)));
                            }
                            _369 = _3767;
                            _371 = _3768;
                            _373 = _3769;
                            _375 = _3770;
                            _377 = _3771;
                            _379 = _3772;
                            _381 = _3773;
                            _383 = _3774;
                            _385 = _3775;
                            _387 = _3776;
                            _389 = _3777;
                            _391 = _3778;
                            _393 = _3779;
                            _395 = _3780;
                            _397 = _3781;
                            _399 = _3782;
                            _401 = _3783;
                            _403 = _3784;
                            _405 = _3785;
                            _407 = _3786;
                            _409 = _3787;
                            _411 = _3788;
                            _413 = _3789;
                            _415 = _3790;
                            _417 = _3791;
                            _419 = _3792;
                            _421 = _3793;
                            _423 = _3794;
                            _425 = _3795;
                        }
                        else
                        {
                            _369 = _368;
                            _371 = _370;
                            _373 = _372;
                            _375 = _374;
                            _377 = _376;
                            _379 = _378;
                            _381 = _380;
                            _383 = _382;
                            _385 = _384;
                            _387 = _386;
                            _389 = _388;
                            _391 = _390;
                            _393 = _392;
                            _395 = _394;
                            _397 = _396;
                            _399 = _398;
                            _401 = _400;
                            _403 = _402;
                            _405 = _404;
                            _407 = _406;
                            _409 = _408;
                            _411 = _410;
                            _413 = _412;
                            _415 = _414;
                            _417 = _416;
                            _419 = _418;
                            _421 = _420;
                            _423 = _422;
                            _425 = _424;
                        }
                        uint _367 = _366 + 1u;
                        if (_367 == 8u)
                        {
                            break;
                        }
                        else
                        {
                            _366 = _367;
                            _368 = _369;
                            _370 = _371;
                            _372 = _373;
                            _374 = _375;
                            _376 = _377;
                            _378 = _379;
                            _380 = _381;
                            _382 = _383;
                            _384 = _385;
                            _386 = _387;
                            _388 = _389;
                            _390 = _391;
                            _392 = _393;
                            _394 = _395;
                            _396 = _397;
                            _398 = _399;
                            _400 = _401;
                            _402 = _403;
                            _404 = _405;
                            _406 = _407;
                            _408 = _409;
                            _410 = _411;
                            _412 = _413;
                            _414 = _415;
                            _416 = _417;
                            _418 = _419;
                            _420 = _421;
                            _422 = _423;
                            _424 = _425;
                            continue;
                        }
                    }
                    _1282 = _369;
                    _1283 = _371;
                    _1284 = _373;
                    _1285 = _375;
                    _1286 = _377;
                    _1287 = _379;
                    _1288 = _381;
                    _1289 = _383;
                    _1290 = _385;
                    _1291 = _387;
                    _1292 = _389;
                    _1293 = _391;
                    _1294 = _393;
                    _1295 = _395;
                    _1296 = _397;
                    _1297 = _399;
                    _1298 = _401;
                    _1299 = _403;
                    _1300 = _405;
                    _1301 = _407;
                    _1302 = _409;
                    _1303 = _411;
                    _1304 = _413;
                    _1305 = _415;
                    _1306 = _417;
                    _1307 = _419;
                    _1308 = _421;
                    _1309 = _423;
                    _1310 = _425;
                }
                float _1311 = asfloat(_1310);
                uint _1483;
                uint _1484;
                uint _1485;
                uint _1486;
                uint _1487;
                uint _1488;
                uint _1489;
                uint _1490;
                uint _1491;
                uint _1492;
                uint _1493;
                uint _1494;
                uint _1495;
                uint _1496;
                uint _1497;
                uint _1498;
                uint _1499;
                uint _1500;
                uint _1501;
                uint _1502;
                uint _1503;
                uint _1504;
                uint _1505;
                uint _1506;
                uint _1507;
                uint _1508;
                uint _1509;
                uint _1510;
                if (0.0f < _1311)
                {
                    precise float _1313 = 1.0f / _1311;
                    float _1314 = asfloat(_1309);
                    precise float _1315 = _1313 * _1314;
                    bool _1316 = _1313 == 0.0f;
                    float _1321 = asfloat(_1308);
                    precise float _1322 = _1313 * _1321;
                    float _1327 = asfloat(_1307);
                    precise float _1328 = _1313 * _1327;
                    float _1333 = asfloat(_1306);
                    precise float _1334 = _1313 * _1333;
                    float _1339 = asfloat(_1305);
                    precise float _1340 = _1313 * _1339;
                    float _1345 = asfloat(_1304);
                    precise float _1346 = _1313 * _1345;
                    float _1351 = asfloat(_1303);
                    precise float _1352 = _1313 * _1351;
                    float _1357 = asfloat(_1302);
                    precise float _1358 = _1313 * _1357;
                    float _1363 = asfloat(_1301);
                    precise float _1364 = _1313 * _1363;
                    float _1369 = asfloat(_1300);
                    precise float _1370 = _1313 * _1369;
                    float _1375 = asfloat(_1299);
                    precise float _1376 = _1313 * _1375;
                    float _1381 = asfloat(_1298);
                    precise float _1382 = _1313 * _1381;
                    float _1387 = asfloat(_1297);
                    precise float _1388 = _1313 * _1387;
                    float _1393 = asfloat(_1296);
                    precise float _1394 = _1313 * _1393;
                    float _1399 = asfloat(_1295);
                    precise float _1400 = _1313 * _1399;
                    float _1405 = asfloat(_1294);
                    precise float _1406 = _1313 * _1405;
                    float _1411 = asfloat(_1293);
                    precise float _1412 = _1313 * _1411;
                    float _1417 = asfloat(_1292);
                    precise float _1418 = _1313 * _1417;
                    float _1423 = asfloat(_1291);
                    precise float _1424 = _1313 * _1423;
                    float _1429 = asfloat(_1290);
                    precise float _1430 = _1313 * _1429;
                    float _1435 = asfloat(_1289);
                    precise float _1436 = _1313 * _1435;
                    float _1441 = asfloat(_1288);
                    precise float _1442 = _1313 * _1441;
                    float _1447 = asfloat(_1287);
                    precise float _1448 = _1313 * _1447;
                    float _1453 = asfloat(_1286);
                    precise float _1454 = _1313 * _1453;
                    float _1459 = asfloat(_1285);
                    precise float _1460 = _1313 * _1459;
                    float _1465 = asfloat(_1284);
                    precise float _1466 = _1313 * _1465;
                    float _1471 = asfloat(_1283);
                    precise float _1472 = _1313 * _1471;
                    float _1477 = asfloat(_1282);
                    precise float _1478 = _1313 * _1477;
                    _1483 = asuint((_1316 || (_1477 == 0.0f)) ? 0.0f : _1478);
                    _1484 = asuint((_1316 || (_1471 == 0.0f)) ? 0.0f : _1472);
                    _1485 = asuint((_1316 || (_1465 == 0.0f)) ? 0.0f : _1466);
                    _1486 = asuint((_1316 || (_1459 == 0.0f)) ? 0.0f : _1460);
                    _1487 = asuint((_1316 || (_1453 == 0.0f)) ? 0.0f : _1454);
                    _1488 = asuint((_1316 || (_1447 == 0.0f)) ? 0.0f : _1448);
                    _1489 = asuint((_1316 || (_1441 == 0.0f)) ? 0.0f : _1442);
                    _1490 = asuint((_1316 || (_1435 == 0.0f)) ? 0.0f : _1436);
                    _1491 = asuint((_1316 || (_1429 == 0.0f)) ? 0.0f : _1430);
                    _1492 = asuint((_1316 || (_1423 == 0.0f)) ? 0.0f : _1424);
                    _1493 = asuint((_1316 || (_1417 == 0.0f)) ? 0.0f : _1418);
                    _1494 = asuint((_1316 || (_1411 == 0.0f)) ? 0.0f : _1412);
                    _1495 = asuint((_1316 || (_1405 == 0.0f)) ? 0.0f : _1406);
                    _1496 = asuint((_1316 || (_1399 == 0.0f)) ? 0.0f : _1400);
                    _1497 = asuint((_1316 || (_1393 == 0.0f)) ? 0.0f : _1394);
                    _1498 = asuint((_1316 || (_1387 == 0.0f)) ? 0.0f : _1388);
                    _1499 = asuint((_1316 || (_1381 == 0.0f)) ? 0.0f : _1382);
                    _1500 = asuint((_1316 || (_1375 == 0.0f)) ? 0.0f : _1376);
                    _1501 = asuint((_1316 || (_1369 == 0.0f)) ? 0.0f : _1370);
                    _1502 = asuint((_1316 || (_1363 == 0.0f)) ? 0.0f : _1364);
                    _1503 = asuint((_1316 || (_1357 == 0.0f)) ? 0.0f : _1358);
                    _1504 = asuint((_1316 || (_1351 == 0.0f)) ? 0.0f : _1352);
                    _1505 = asuint((_1316 || (_1345 == 0.0f)) ? 0.0f : _1346);
                    _1506 = asuint((_1316 || (_1339 == 0.0f)) ? 0.0f : _1340);
                    _1507 = asuint((_1316 || (_1333 == 0.0f)) ? 0.0f : _1334);
                    _1508 = asuint((_1316 || (_1327 == 0.0f)) ? 0.0f : _1328);
                    _1509 = asuint((_1316 || (_1321 == 0.0f)) ? 0.0f : _1322);
                    _1510 = asuint((_1316 || (_1314 == 0.0f)) ? 0.0f : _1315);
                }
                else
                {
                    _1483 = _1282;
                    _1484 = _1283;
                    _1485 = _1284;
                    _1486 = _1285;
                    _1487 = _1286;
                    _1488 = _1287;
                    _1489 = _1288;
                    _1490 = _1289;
                    _1491 = _1290;
                    _1492 = _1291;
                    _1493 = _1292;
                    _1494 = _1293;
                    _1495 = _1294;
                    _1496 = _1295;
                    _1497 = _1296;
                    _1498 = _1297;
                    _1499 = _1298;
                    _1500 = _1299;
                    _1501 = _1300;
                    _1502 = _1301;
                    _1503 = _1302;
                    _1504 = _1303;
                    _1505 = _1304;
                    _1506 = _1305;
                    _1507 = _1306;
                    _1508 = _1307;
                    _1509 = _1308;
                    _1510 = _1309;
                }
                uint _1847;
                uint _1848;
                uint _1849;
                uint _1850;
                uint _1851;
                uint _1852;
                uint _1853;
                uint _1854;
                uint _1855;
                uint _1856;
                uint _1857;
                uint _1858;
                uint _1859;
                uint _1860;
                uint _1861;
                uint _1862;
                uint _1863;
                uint _1864;
                uint _1865;
                uint _1866;
                uint _1867;
                uint _1868;
                uint _1869;
                uint _1870;
                uint _1871;
                uint _1872;
                uint _1873;
                uint _1874;
                if ((4294967295u != _155) ? (!(0.0f < _165)) : true)
                {
                    _1847 = _1483;
                    _1848 = _1484;
                    _1849 = _1485;
                    _1850 = _1486;
                    _1851 = _1487;
                    _1852 = _1488;
                    _1853 = _1489;
                    _1854 = _1490;
                    _1855 = _1491;
                    _1856 = _1492;
                    _1857 = _1493;
                    _1858 = _1494;
                    _1859 = _1495;
                    _1860 = _1496;
                    _1861 = _1497;
                    _1862 = _1498;
                    _1863 = _1499;
                    _1864 = _1500;
                    _1865 = _1501;
                    _1866 = _1502;
                    _1867 = _1503;
                    _1868 = _1504;
                    _1869 = _1505;
                    _1870 = _1506;
                    _1871 = _1507;
                    _1872 = _1508;
                    _1873 = _1509;
                    _1874 = _1510;
                }
                else
                {
                    uint _1515 = _155 * 56u;
                    uint _1523 = asuint(asfloat(table_lists.Load<uint>((min(((_60 >> 5u) << 2u), 2147483584u) >> 2u) * 4u)));
                    bool _1525 = (_1523 >> 31u) != 0u;
                    uint _1536 = _1525 ? (_1523 << 4u) : asuint(asfloat(view_shifts.Load<uint>((min((min(_1523, 2097151u) << 2u), 2147483584u) >> 2u) * 4u)));
                    uint _1537 = _1515 + _1536;
                    uint _1540 = min((_1525 ? 606783u : _1523), 999999u);
                    uint _1544 = min(((_1537 < _1536) ? _1515 : _1537), 2147483584u) >> 2u;
                    float4 _1557 = asfloat(uint4(heap_ByteAddressBuffer(_1540).Load<uint>((_1544) * 4u), heap_ByteAddressBuffer(_1540).Load<uint>((_1544 + 1u) * 4u), heap_ByteAddressBuffer(_1540).Load<uint>((_1544 + 2u) * 4u), heap_ByteAddressBuffer(_1540).Load<uint>((_1544 + 3u) * 4u)));
                    uint _1559 = asuint(_1557.x);
                    uint _1561 = asuint(_1557.y);
                    uint _1563 = asuint(_1557.z);
                    uint _1565 = asuint(_1557.w);
                    uint _1566 = _1515 + 16u;
                    uint _1567 = _1566 + _1536;
                    uint _1571 = min(((_1567 < _1536) ? _1566 : _1567), 2147483584u) >> 2u;
                    float4 _1584 = asfloat(uint4(heap_ByteAddressBuffer(_1540).Load<uint>((_1571) * 4u), heap_ByteAddressBuffer(_1540).Load<uint>((_1571 + 1u) * 4u), heap_ByteAddressBuffer(_1540).Load<uint>((_1571 + 2u) * 4u), heap_ByteAddressBuffer(_1540).Load<uint>((_1571 + 3u) * 4u)));
                    uint _1586 = asuint(_1584.x);
                    uint _1588 = asuint(_1584.y);
                    uint _1590 = asuint(_1584.z);
                    uint _1592 = asuint(_1584.w);
                    uint _1593 = _1515 + 32u;
                    uint _1594 = _1593 + _1536;
                    uint _1598 = min(((_1594 < _1536) ? _1593 : _1594), 2147483584u) >> 2u;
                    float4 _1611 = asfloat(uint4(heap_ByteAddressBuffer(_1540).Load<uint>((_1598) * 4u), heap_ByteAddressBuffer(_1540).Load<uint>((_1598 + 1u) * 4u), heap_ByteAddressBuffer(_1540).Load<uint>((_1598 + 2u) * 4u), heap_ByteAddressBuffer(_1540).Load<uint>((_1598 + 3u) * 4u)));
                    uint _1613 = asuint(_1611.x);
                    uint _1615 = asuint(_1611.y);
                    uint _1617 = asuint(_1611.z);
                    uint _1619 = asuint(_1611.w);
                    uint _1620 = _1515 + 48u;
                    uint _1621 = _1620 + _1536;
                    uint _1625 = min(((_1621 < _1536) ? _1620 : _1621), 2147483584u) >> 2u;
                    float2 _1632 = asfloat(uint2(heap_ByteAddressBuffer(_1540).Load<uint>((_1625) * 4u), heap_ByteAddressBuffer(_1540).Load<uint>((_1625 + 1u) * 4u)));
                    uint _1634 = asuint(_1632.x);
                    uint _1636 = asuint(_1632.y);
                    float _1639 = asfloat(_1510);
                    precise float _1640 = (-0.0f) - _1639;
                    float _1645 = asfloat(_1509);
                    precise float _1646 = (-0.0f) - _1645;
                    float _1650 = asfloat(_1504);
                    precise float _1651 = (-0.0f) - _1650;
                    float _1656 = asfloat(_1503);
                    precise float _1657 = (-0.0f) - _1656;
                    float _1661 = asfloat(_1508);
                    precise float _1662 = (-0.0f) - _1661;
                    float _1668 = asfloat(_1506);
                    precise float _1669 = (-0.0f) - _1668;
                    float _1676 = asfloat(_1505);
                    precise float _1677 = (-0.0f) - _1676;
                    float _1684 = asfloat(_1499);
                    precise float _1685 = (-0.0f) - _1684;
                    float _1691 = asfloat(_1502);
                    precise float _1692 = (-0.0f) - _1691;
                    float _1699 = asfloat(_1501);
                    precise float _1700 = (-0.0f) - _1699;
                    float _1704 = asfloat(_1500);
                    precise float _1705 = (-0.0f) - _1704;
                    float _1710 = asfloat(_1487);
                    precise float _1711 = (-0.0f) - _1710;
                    float _1717 = asfloat(_1498);
                    precise float _1718 = (-0.0f) - _1717;
                    float _1725 = asfloat(_1497);
                    precise float _1726 = (-0.0f) - _1725;
                    float _1732 = asfloat(_1496);
                    precise float _1733 = (-0.0f) - _1732;
                    float _1739 = asfloat(_1494);
                    precise float _1740 = (-0.0f) - _1739;
                    float _1747 = asfloat(_1493);
                    precise float _1748 = (-0.0f) - _1747;
                    float _1755 = asfloat(_1495);
                    precise float _1756 = (-0.0f) - _1755;
                    float _1762 = asfloat(_1492);
                    precise float _1763 = (-0.0f) - _1762;
                    float _1769 = asfloat(_1490);
                    precise float _1770 = (-0.0f) - _1769;
                    float _1777 = asfloat(_1489);
                    precise float _1778 = (-0.0f) - _1777;
                    float _1783 = asfloat(_1507);
                    precise float _1784 = (-0.0f) - _1783;
                    float _1790 = asfloat(_1488);
                    precise float _1791 = (-0.0f) - _1790;
                    float _1798 = asfloat(_1491);
                    precise float _1799 = (-0.0f) - _1798;
                    float _1806 = asfloat(_1483);
                    precise float _1807 = (-0.0f) - _1806;
                    float _1813 = asfloat(_1486);
                    precise float _1814 = (-0.0f) - _1813;
                    float _1820 = asfloat(_1484);
                    precise float _1821 = (-0.0f) - _1820;
                    float _1828 = asfloat(_1485);
                    precise float _1829 = (-0.0f) - _1828;
                    _1847 = asuint(mad(mad(spvUnpackHalf2x16(_1636 >> 16u).x, 1.0f, _1807), _165, _1806));
                    _1848 = asuint(mad(mad(spvUnpackHalf2x16(_1636).x, 1.0f, _1821), _165, _1820));
                    _1849 = asuint(mad(mad(spvUnpackHalf2x16(_1634 >> 16u).x, 1.0f, _1829), _165, _1828));
                    _1850 = asuint(mad(mad(spvUnpackHalf2x16(_1634).x, 1.0f, _1814), _165, _1813));
                    _1851 = asuint(mad(mad(spvUnpackHalf2x16(_1619 >> 16u).x, 1.0f, _1711), _165, _1710));
                    _1852 = asuint(mad(mad(spvUnpackHalf2x16(_1619).x, 1.0f, _1791), _165, _1790));
                    _1853 = asuint(mad(mad(spvUnpackHalf2x16(_1617 >> 16u).x, 1.0f, _1778), _165, _1777));
                    _1854 = asuint(mad(mad(spvUnpackHalf2x16(_1617).x, 1.0f, _1770), _165, _1769));
                    _1855 = asuint(mad(mad(spvUnpackHalf2x16(_1615 >> 16u).x, 1.0f, _1799), _165, _1798));
                    _1856 = asuint(mad(mad(spvUnpackHalf2x16(_1615).x, 1.0f, _1763), _165, _1762));
                    _1857 = asuint(mad(mad(spvUnpackHalf2x16(_1613 >> 16u).x, 1.0f, _1748), _165, _1747));
                    _1858 = asuint(mad(mad(spvUnpackHalf2x16(_1613).x, 1.0f, _1740), _165, _1739));
                    _1859 = asuint(mad(mad(spvUnpackHalf2x16(_1592 >> 16u).x, 1.0f, _1756), _165, _1755));
                    _1860 = asuint(mad(mad(spvUnpackHalf2x16(_1592).x, 1.0f, _1733), _165, _1732));
                    _1861 = asuint(mad(mad(spvUnpackHalf2x16(_1590 >> 16u).x, 1.0f, _1726), _165, _1725));
                    _1862 = asuint(mad(mad(spvUnpackHalf2x16(_1590).x, 1.0f, _1718), _165, _1717));
                    _1863 = asuint(mad(mad(spvUnpackHalf2x16(_1588 >> 16u).x, 1.0f, _1685), _165, _1684));
                    _1864 = asuint(mad(mad(spvUnpackHalf2x16(_1588).x, 1.0f, _1705), _165, _1704));
                    _1865 = asuint(mad(mad(spvUnpackHalf2x16(_1586 >> 16u).x, 1.0f, _1700), _165, _1699));
                    _1866 = asuint(mad(mad(spvUnpackHalf2x16(_1586).x, 1.0f, _1692), _165, _1691));
                    _1867 = asuint(mad(mad(spvUnpackHalf2x16(_1565 >> 16u).x, 1.0f, _1657), _165, _1656));
                    _1868 = asuint(mad(mad(spvUnpackHalf2x16(_1565).x, 1.0f, _1651), _165, _1650));
                    _1869 = asuint(mad(mad(spvUnpackHalf2x16(_1563 >> 16u).x, 1.0f, _1677), _165, _1676));
                    _1870 = asuint(mad(mad(spvUnpackHalf2x16(_1563).x, 1.0f, _1669), _165, _1668));
                    _1871 = asuint(mad(mad(spvUnpackHalf2x16(_1561 >> 16u).x, 1.0f, _1784), _165, _1783));
                    _1872 = asuint(mad(mad(spvUnpackHalf2x16(_1561).x, 1.0f, _1662), _165, _1661));
                    _1873 = asuint(mad(mad(spvUnpackHalf2x16(_1559 >> 16u).x, 1.0f, _1646), _165, _1645));
                    _1874 = asuint(mad(mad(spvUnpackHalf2x16(_1559).x, 1.0f, _1640), _165, _1639));
                }
                float _1875 = asfloat(_1874);
                float _1876 = min(_1875, -65504.0f);
                uint _1887 = asuint(((_1874 & 2147483647u) > 2139095040u) ? min(_1876, 65504.0f) : max(_1876, min(max(_1875, -65504.0f), 65504.0f)));
                float _1888 = asfloat(_1873);
                float _1889 = min(_1888, -65504.0f);
                uint _1897 = asuint(((_1873 & 2147483647u) > 2139095040u) ? min(_1889, 65504.0f) : max(_1889, min(max(_1888, -65504.0f), 65504.0f)));
                float _1898 = asfloat(_1851);
                float _1899 = min(_1898, -65504.0f);
                uint _1907 = asuint(((_1851 & 2147483647u) > 2139095040u) ? min(_1899, 65504.0f) : max(_1899, min(max(_1898, -65504.0f), 65504.0f)));
                float _1908 = asfloat(_1849);
                float _1909 = min(_1908, -65504.0f);
                uint _1917 = asuint(((_1849 & 2147483647u) > 2139095040u) ? min(_1909, 65504.0f) : max(_1909, min(max(_1908, -65504.0f), 65504.0f)));
                float _1918 = asfloat(_1848);
                float _1919 = min(_1918, -65504.0f);
                uint _1927 = asuint(((_1848 & 2147483647u) > 2139095040u) ? min(_1919, 65504.0f) : max(_1919, min(max(_1918, -65504.0f), 65504.0f)));
                uint _1931 = _1887 & 2147483647u;
                uint _1932 = _1931 - 939524096u;
                uint _1939 = ((_1932 + 4095u) + ((_1932 >> 13u) & 1u)) >> 13u;
                uint _1945 = _1931 >> 23u;
                uint _1947 = 126u - _1945;
                uint _1950 = (_1947 > 31u) ? 31u : _1947;
                uint _1956 = (_1945 == 0u) ? 0u : ((_1931 & 8388607u) | 8388608u);
                uint _1957 = _1956 >> _1950;
                uint _1958 = _1950 - 1u;
                uint _1986 = _1897 & 2147483647u;
                uint _1987 = _1986 - 939524096u;
                uint _1992 = ((_1987 + 4095u) + ((_1987 >> 13u) & 1u)) >> 13u;
                uint _1997 = _1986 >> 23u;
                uint _1998 = 126u - _1997;
                uint _2000 = (_1998 > 31u) ? 31u : _1998;
                uint _2004 = (_1997 == 0u) ? 0u : ((_1986 & 8388607u) | 8388608u);
                uint _2005 = _2004 >> _2000;
                uint _2006 = _2000 - 1u;
                uint _2030 = _1907 & 2147483647u;
                uint _2031 = _2030 - 939524096u;
                uint _2036 = ((_2031 + 4095u) + ((_2031 >> 13u) & 1u)) >> 13u;
                uint _2041 = _2030 >> 23u;
                uint _2042 = 126u - _2041;
                uint _2044 = (_2042 > 31u) ? 31u : _2042;
                uint _2048 = (_2041 == 0u) ? 0u : ((_2030 & 8388607u) | 8388608u);
                uint _2049 = _2048 >> _2044;
                uint _2050 = _2044 - 1u;
                float _2072 = asfloat(_1847);
                float _2073 = min(_2072, -65504.0f);
                uint _2081 = asuint(((_1847 & 2147483647u) > 2139095040u) ? min(_2073, 65504.0f) : max(_2073, min(max(_2072, -65504.0f), 65504.0f)));
                uint _2084 = _1917 & 2147483647u;
                uint _2085 = _2084 - 939524096u;
                uint _2090 = ((_2085 + 4095u) + ((_2085 >> 13u) & 1u)) >> 13u;
                uint _2095 = _2084 >> 23u;
                uint _2096 = 126u - _2095;
                uint _2098 = (_2096 > 31u) ? 31u : _2096;
                uint _2102 = (_2095 == 0u) ? 0u : ((_2084 & 8388607u) | 8388608u);
                uint _2103 = _2102 >> _2098;
                uint _2104 = _2098 - 1u;
                uint _2128 = _1927 & 2147483647u;
                uint _2129 = _2128 - 939524096u;
                uint _2134 = ((_2129 + 4095u) + ((_2129 >> 13u) & 1u)) >> 13u;
                uint _2139 = _2128 >> 23u;
                uint _2140 = 126u - _2139;
                uint _2142 = (_2140 > 31u) ? 31u : _2140;
                uint _2146 = (_2139 == 0u) ? 0u : ((_2128 & 8388607u) | 8388608u);
                uint _2147 = _2146 >> _2142;
                uint _2148 = _2142 - 1u;
                float _2174 = asfloat(_1872);
                float _2175 = min(_2174, -65504.0f);
                uint _2183 = asuint(((_1872 & 2147483647u) > 2139095040u) ? min(_2175, 65504.0f) : max(_2175, min(max(_2174, -65504.0f), 65504.0f)));
                float _2184 = asfloat(_1871);
                float _2185 = min(_2184, -65504.0f);
                uint _2193 = asuint(((_1871 & 2147483647u) > 2139095040u) ? min(_2185, 65504.0f) : max(_2185, min(max(_2184, -65504.0f), 65504.0f)));
                uint _2196 = _2081 & 2147483647u;
                uint _2197 = _2196 - 939524096u;
                uint _2202 = ((_2197 + 4095u) + ((_2197 >> 13u) & 1u)) >> 13u;
                uint _2207 = _2196 >> 23u;
                uint _2208 = 126u - _2207;
                uint _2210 = (_2208 > 31u) ? 31u : _2208;
                uint _2214 = (_2207 == 0u) ? 0u : ((_2196 & 8388607u) | 8388608u);
                uint _2215 = _2214 >> _2210;
                uint _2216 = _2210 - 1u;
                uint _2240 = _2183 & 2147483647u;
                uint _2241 = _2240 - 939524096u;
                uint _2246 = ((_2241 + 4095u) + ((_2241 >> 13u) & 1u)) >> 13u;
                uint _2251 = _2240 >> 23u;
                uint _2252 = 126u - _2251;
                uint _2254 = (_2252 > 31u) ? 31u : _2252;
                uint _2258 = (_2251 == 0u) ? 0u : ((_2240 & 8388607u) | 8388608u);
                uint _2259 = _2258 >> _2254;
                uint _2260 = _2254 - 1u;
                uint _2285 = _2193 & 2147483647u;
                uint _2286 = _2285 - 939524096u;
                uint _2291 = ((_2286 + 4095u) + ((_2286 >> 13u) & 1u)) >> 13u;
                uint _2296 = _2285 >> 23u;
                uint _2297 = 126u - _2296;
                uint _2299 = (_2297 > 31u) ? 31u : _2297;
                uint _2303 = (_2296 == 0u) ? 0u : ((_2285 & 8388607u) | 8388608u);
                uint _2304 = _2303 >> _2299;
                uint _2305 = _2299 - 1u;
                float _2333 = asfloat(_1870);
                float _2334 = min(_2333, -65504.0f);
                uint _2342 = asuint(((_1870 & 2147483647u) > 2139095040u) ? min(_2334, 65504.0f) : max(_2334, min(max(_2333, -65504.0f), 65504.0f)));
                float _2343 = asfloat(_1869);
                float _2344 = min(_2343, -65504.0f);
                uint _2352 = asuint(((_1869 & 2147483647u) > 2139095040u) ? min(_2344, 65504.0f) : max(_2344, min(max(_2343, -65504.0f), 65504.0f)));
                uint _2355 = _2342 & 2147483647u;
                uint _2356 = _2355 - 939524096u;
                uint _2361 = ((_2356 + 4095u) + ((_2356 >> 13u) & 1u)) >> 13u;
                uint _2366 = _2355 >> 23u;
                uint _2367 = 126u - _2366;
                uint _2369 = (_2367 > 31u) ? 31u : _2367;
                uint _2373 = (_2366 == 0u) ? 0u : ((_2355 & 8388607u) | 8388608u);
                uint _2374 = _2373 >> _2369;
                uint _2375 = _2369 - 1u;
                uint _2400 = _2352 & 2147483647u;
                uint _2401 = _2400 - 939524096u;
                uint _2406 = ((_2401 + 4095u) + ((_2401 >> 13u) & 1u)) >> 13u;
                uint _2411 = _2400 >> 23u;
                uint _2412 = 126u - _2411;
                uint _2414 = (_2412 > 31u) ? 31u : _2412;
                uint _2418 = (_2411 == 0u) ? 0u : ((_2400 & 8388607u) | 8388608u);
                uint _2419 = _2418 >> _2414;
                uint _2420 = _2414 - 1u;
                float _2445 = asfloat(_1868);
                float _2446 = min(_2445, -65504.0f);
                uint _2454 = asuint(((_1868 & 2147483647u) > 2139095040u) ? min(_2446, 65504.0f) : max(_2446, min(max(_2445, -65504.0f), 65504.0f)));
                float _2455 = asfloat(_1867);
                float _2456 = min(_2455, -65504.0f);
                uint _2464 = asuint(((_1867 & 2147483647u) > 2139095040u) ? min(_2456, 65504.0f) : max(_2456, min(max(_2455, -65504.0f), 65504.0f)));
                uint _2467 = _2454 & 2147483647u;
                uint _2468 = _2467 - 939524096u;
                uint _2473 = ((_2468 + 4095u) + ((_2468 >> 13u) & 1u)) >> 13u;
                uint _2478 = _2467 >> 23u;
                uint _2479 = 126u - _2478;
                uint _2481 = (_2479 > 31u) ? 31u : _2479;
                uint _2485 = (_2478 == 0u) ? 0u : ((_2467 & 8388607u) | 8388608u);
                uint _2486 = _2485 >> _2481;
                uint _2487 = _2481 - 1u;
                uint _2512 = _2464 & 2147483647u;
                uint _2513 = _2512 - 939524096u;
                uint _2518 = ((_2513 + 4095u) + ((_2513 >> 13u) & 1u)) >> 13u;
                uint _2523 = _2512 >> 23u;
                uint _2524 = 126u - _2523;
                uint _2526 = (_2524 > 31u) ? 31u : _2524;
                uint _2530 = (_2523 == 0u) ? 0u : ((_2512 & 8388607u) | 8388608u);
                uint _2531 = _2530 >> _2526;
                uint _2532 = _2526 - 1u;
                float _2557 = asfloat(_1866);
                float _2558 = min(_2557, -65504.0f);
                uint _2566 = asuint(((_1866 & 2147483647u) > 2139095040u) ? min(_2558, 65504.0f) : max(_2558, min(max(_2557, -65504.0f), 65504.0f)));
                float _2567 = asfloat(_1865);
                float _2568 = min(_2567, -65504.0f);
                uint _2576 = asuint(((_1865 & 2147483647u) > 2139095040u) ? min(_2568, 65504.0f) : max(_2568, min(max(_2567, -65504.0f), 65504.0f)));
                uint _2579 = _2566 & 2147483647u;
                uint _2580 = _2579 - 939524096u;
                uint _2585 = ((_2580 + 4095u) + ((_2580 >> 13u) & 1u)) >> 13u;
                uint _2590 = _2579 >> 23u;
                uint _2591 = 126u - _2590;
                uint _2593 = (_2591 > 31u) ? 31u : _2591;
                uint _2597 = (_2590 == 0u) ? 0u : ((_2579 & 8388607u) | 8388608u);
                uint _2598 = _2597 >> _2593;
                uint _2599 = _2593 - 1u;
                uint _2624 = _2576 & 2147483647u;
                uint _2625 = _2624 - 939524096u;
                uint _2630 = ((_2625 + 4095u) + ((_2625 >> 13u) & 1u)) >> 13u;
                uint _2635 = _2624 >> 23u;
                uint _2636 = 126u - _2635;
                uint _2638 = (_2636 > 31u) ? 31u : _2636;
                uint _2642 = (_2635 == 0u) ? 0u : ((_2624 & 8388607u) | 8388608u);
                uint _2643 = _2642 >> _2638;
                uint _2644 = _2638 - 1u;
                float _2669 = asfloat(_1864);
                float _2670 = min(_2669, -65504.0f);
                uint _2678 = asuint(((_1864 & 2147483647u) > 2139095040u) ? min(_2670, 65504.0f) : max(_2670, min(max(_2669, -65504.0f), 65504.0f)));
                float _2679 = asfloat(_1863);
                float _2680 = min(_2679, -65504.0f);
                uint _2688 = asuint(((_1863 & 2147483647u) > 2139095040u) ? min(_2680, 65504.0f) : max(_2680, min(max(_2679, -65504.0f), 65504.0f)));
                uint _2691 = _2678 & 2147483647u;
                uint _2692 = _2691 - 939524096u;
                uint _2697 = ((_2692 + 4095u) + ((_2692 >> 13u) & 1u)) >> 13u;
                uint _2702 = _2691 >> 23u;
                uint _2703 = 126u - _2702;
                uint _2705 = (_2703 > 31u) ? 31u : _2703;
                uint _2709 = (_2702 == 0u) ? 0u : ((_2691 & 8388607u) | 8388608u);
                uint _2710 = _2709 >> _2705;
                uint _2711 = _2705 - 1u;
                uint _2736 = _2688 & 2147483647u;
                uint _2737 = _2736 - 939524096u;
                uint _2742 = ((_2737 + 4095u) + ((_2737 >> 13u) & 1u)) >> 13u;
                uint _2747 = _2736 >> 23u;
                uint _2748 = 126u - _2747;
                uint _2750 = (_2748 > 31u) ? 31u : _2748;
                uint _2754 = (_2747 == 0u) ? 0u : ((_2736 & 8388607u) | 8388608u);
                uint _2755 = _2754 >> _2750;
                uint _2756 = _2750 - 1u;
                float _2781 = asfloat(_1862);
                float _2782 = min(_2781, -65504.0f);
                uint _2790 = asuint(((_1862 & 2147483647u) > 2139095040u) ? min(_2782, 65504.0f) : max(_2782, min(max(_2781, -65504.0f), 65504.0f)));
                float _2791 = asfloat(_1861);
                float _2792 = min(_2791, -65504.0f);
                uint _2800 = asuint(((_1861 & 2147483647u) > 2139095040u) ? min(_2792, 65504.0f) : max(_2792, min(max(_2791, -65504.0f), 65504.0f)));
                uint _2803 = _2790 & 2147483647u;
                uint _2804 = _2803 - 939524096u;
                uint _2809 = ((_2804 + 4095u) + ((_2804 >> 13u) & 1u)) >> 13u;
                uint _2814 = _2803 >> 23u;
                uint _2815 = 126u - _2814;
                uint _2817 = (_2815 > 31u) ? 31u : _2815;
                uint _2821 = (_2814 == 0u) ? 0u : ((_2803 & 8388607u) | 8388608u);
                uint _2822 = _2821 >> _2817;
                uint _2823 = _2817 - 1u;
                uint _2848 = _2800 & 2147483647u;
                uint _2849 = _2848 - 939524096u;
                uint _2854 = ((_2849 + 4095u) + ((_2849 >> 13u) & 1u)) >> 13u;
                uint _2859 = _2848 >> 23u;
                uint _2860 = 126u - _2859;
                uint _2862 = (_2860 > 31u) ? 31u : _2860;
                uint _2866 = (_2859 == 0u) ? 0u : ((_2848 & 8388607u) | 8388608u);
                uint _2867 = _2866 >> _2862;
                uint _2868 = _2862 - 1u;
                float _2893 = asfloat(_1860);
                float _2894 = min(_2893, -65504.0f);
                uint _2902 = asuint(((_1860 & 2147483647u) > 2139095040u) ? min(_2894, 65504.0f) : max(_2894, min(max(_2893, -65504.0f), 65504.0f)));
                float _2903 = asfloat(_1859);
                float _2904 = min(_2903, -65504.0f);
                uint _2912 = asuint(((_1859 & 2147483647u) > 2139095040u) ? min(_2904, 65504.0f) : max(_2904, min(max(_2903, -65504.0f), 65504.0f)));
                uint _2915 = _2902 & 2147483647u;
                uint _2916 = _2915 - 939524096u;
                uint _2921 = ((_2916 + 4095u) + ((_2916 >> 13u) & 1u)) >> 13u;
                uint _2926 = _2915 >> 23u;
                uint _2927 = 126u - _2926;
                uint _2929 = (_2927 > 31u) ? 31u : _2927;
                uint _2933 = (_2926 == 0u) ? 0u : ((_2915 & 8388607u) | 8388608u);
                uint _2934 = _2933 >> _2929;
                uint _2935 = _2929 - 1u;
                uint _2960 = _2912 & 2147483647u;
                uint _2961 = _2960 - 939524096u;
                uint _2966 = ((_2961 + 4095u) + ((_2961 >> 13u) & 1u)) >> 13u;
                uint _2971 = _2960 >> 23u;
                uint _2972 = 126u - _2971;
                uint _2974 = (_2972 > 31u) ? 31u : _2972;
                uint _2978 = (_2971 == 0u) ? 0u : ((_2960 & 8388607u) | 8388608u);
                uint _2979 = _2978 >> _2974;
                uint _2980 = _2974 - 1u;
                float _3005 = asfloat(_1858);
                float _3006 = min(_3005, -65504.0f);
                uint _3014 = asuint(((_1858 & 2147483647u) > 2139095040u) ? min(_3006, 65504.0f) : max(_3006, min(max(_3005, -65504.0f), 65504.0f)));
                float _3015 = asfloat(_1857);
                float _3016 = min(_3015, -65504.0f);
                uint _3024 = asuint(((_1857 & 2147483647u) > 2139095040u) ? min(_3016, 65504.0f) : max(_3016, min(max(_3015, -65504.0f), 65504.0f)));
                uint _3025 = _55 * 56u;
                uint _3035 = asuint(asfloat(table_lists.Load<uint>((min((((_60 + 96u) >> 5u) << 2u), 2147483584u) >> 2u) * 4u)));
                uint _3047 = ((_3035 >> 31u) != 0u) ? (_3035 << 4u) : asuint(asfloat(view_shifts.Load<uint>((min((min(_3035, 2097151u) << 2u), 2147483584u) >> 2u) * 4u)));
                uint _3048 = _3025 + _3047;
                uint _3051 = min(_3035, 999999u);
                uint _3056 = min(((_3048 < _3047) ? _3025 : _3048), 2147483584u) >> 2u;
                uint4 _3057 = ((((((_1986 > 2139095040u) ? (((_1986 >> 13u) & 1023u) | 32256u) : ((_1986 < 947912704u) ? (_2005 + (((_2004 >> _2006) & 1u) & (uint((_2004 & ((1u << _2006) - 1u)) != 0u) | (_2005 & 1u)))) : ((_1986 == 2139095040u) ? 31744u : ((_1992 >= 31744u) ? 31744u : _1992)))) | ((_1897 >> 16u) & 32768u)) & 65535u) << 16u) | ((((_1887 & 4294901760u) | ((((_1931 > 2139095040u) ? (((_1931 >> 13u) & 1023u) | 32256u) : ((_1931 < 947912704u) ? (_1957 + (((_1956 >> _1958) & 1u) & (uint((_1956 & ((1u << _1958) - 1u)) != 0u) | (_1957 & 1u)))) : ((_1931 == 2139095040u) ? 31744u : ((_1939 >= 31744u) ? 31744u : _1939)))) | ((_1887 >> 16u) & 32768u)) & 65535u)) << 16u) >> 16u)).xxxx;
                heap_RWByteAddressBuffer(_3051).Store((_3056) * 4u, _3057.x);
                uint4 _3058 = ((((((_2285 > 2139095040u) ? (((_2285 >> 13u) & 1023u) | 32256u) : ((_2285 < 947912704u) ? (_2304 + (((_2303 >> _2305) & 1u) & (uint((_2303 & ((1u << _2305) - 1u)) != 0u) | (_2304 & 1u)))) : ((_2285 == 2139095040u) ? 31744u : ((_2291 >= 31744u) ? 31744u : _2291)))) | ((_2193 >> 16u) & 32768u)) & 65535u) << 16u) | ((((_2183 & 4294901760u) | ((((_2240 > 2139095040u) ? (((_2240 >> 13u) & 1023u) | 32256u) : ((_2240 < 947912704u) ? (_2259 + (((_2258 >> _2260) & 1u) & (uint((_2258 & ((1u << _2260) - 1u)) != 0u) | (_2259 & 1u)))) : ((_2240 == 2139095040u) ? 31744u : ((_2246 >= 31744u) ? 31744u : _2246)))) | ((_2183 >> 16u) & 32768u)) & 65535u)) << 16u) >> 16u)).xxxx;
                heap_RWByteAddressBuffer(_3051).Store((_3056 + 1u) * 4u, _3058.x);
#ifdef LARP_COUNTS
                // r87 bit 11: band 0's R, G (_3057) and B (_3058's low half) of a light of room _144 (its record's +12).
                // r88 bit 10 (placedgate): _168 is the record's +24 bit 1, the camera's fill light.
                if (b957_on)
                {
                    b957_gate(_144, _3057.x, _3058.x, b957_cam, b957_placed && _168);
                }
#endif
                uint4 _3060 = ((((((_2400 > 2139095040u) ? (((_2400 >> 13u) & 1023u) | 32256u) : ((_2400 < 947912704u) ? (_2419 + (((_2418 >> _2420) & 1u) & (uint((_2418 & ((1u << _2420) - 1u)) != 0u) | (_2419 & 1u)))) : ((_2400 == 2139095040u) ? 31744u : ((_2406 >= 31744u) ? 31744u : _2406)))) | ((_2352 >> 16u) & 32768u)) & 65535u) << 16u) | ((((_2342 & 4294901760u) | ((((_2355 > 2139095040u) ? (((_2355 >> 13u) & 1023u) | 32256u) : ((_2355 < 947912704u) ? (_2374 + (((_2373 >> _2375) & 1u) & (uint((_2373 & ((1u << _2375) - 1u)) != 0u) | (_2374 & 1u)))) : ((_2355 == 2139095040u) ? 31744u : ((_2361 >= 31744u) ? 31744u : _2361)))) | ((_2342 >> 16u) & 32768u)) & 65535u)) << 16u) >> 16u)).xxxx;
                heap_RWByteAddressBuffer(_3051).Store((_3056 + 2u) * 4u, _3060.x);
                uint4 _3062 = ((((((_2512 > 2139095040u) ? (((_2512 >> 13u) & 1023u) | 32256u) : ((_2512 < 947912704u) ? (_2531 + (((_2530 >> _2532) & 1u) & (uint((_2530 & ((1u << _2532) - 1u)) != 0u) | (_2531 & 1u)))) : ((_2512 == 2139095040u) ? 31744u : ((_2518 >= 31744u) ? 31744u : _2518)))) | ((_2464 >> 16u) & 32768u)) & 65535u) << 16u) | ((((_2454 & 4294901760u) | ((((_2467 > 2139095040u) ? (((_2467 >> 13u) & 1023u) | 32256u) : ((_2467 < 947912704u) ? (_2486 + (((_2485 >> _2487) & 1u) & (uint((_2485 & ((1u << _2487) - 1u)) != 0u) | (_2486 & 1u)))) : ((_2467 == 2139095040u) ? 31744u : ((_2473 >= 31744u) ? 31744u : _2473)))) | ((_2454 >> 16u) & 32768u)) & 65535u)) << 16u) >> 16u)).xxxx;
                heap_RWByteAddressBuffer(_3051).Store((_3056 + 3u) * 4u, _3062.x);
                uint _3066 = _3014 & 2147483647u;
                uint _3067 = _3066 - 939524096u;
                uint _3072 = ((_3067 + 4095u) + ((_3067 >> 13u) & 1u)) >> 13u;
                uint _3077 = _3066 >> 23u;
                uint _3078 = 126u - _3077;
                uint _3080 = (_3078 > 31u) ? 31u : _3078;
                uint _3084 = (_3077 == 0u) ? 0u : ((_3066 & 8388607u) | 8388608u);
                uint _3085 = _3084 >> _3080;
                uint _3086 = _3080 - 1u;
                uint _3111 = _3024 & 2147483647u;
                uint _3112 = _3111 - 939524096u;
                uint _3117 = ((_3112 + 4095u) + ((_3112 >> 13u) & 1u)) >> 13u;
                uint _3122 = _3111 >> 23u;
                uint _3123 = 126u - _3122;
                uint _3125 = (_3123 > 31u) ? 31u : _3123;
                uint _3129 = (_3122 == 0u) ? 0u : ((_3111 & 8388607u) | 8388608u);
                uint _3130 = _3129 >> _3125;
                uint _3131 = _3125 - 1u;
                float _3156 = asfloat(_1856);
                float _3157 = min(_3156, -65504.0f);
                uint _3165 = asuint(((_1856 & 2147483647u) > 2139095040u) ? min(_3157, 65504.0f) : max(_3157, min(max(_3156, -65504.0f), 65504.0f)));
                float _3166 = asfloat(_1855);
                float _3167 = min(_3166, -65504.0f);
                uint _3175 = asuint(((_1855 & 2147483647u) > 2139095040u) ? min(_3167, 65504.0f) : max(_3167, min(max(_3166, -65504.0f), 65504.0f)));
                uint _3178 = _3165 & 2147483647u;
                uint _3179 = _3178 - 939524096u;
                uint _3184 = ((_3179 + 4095u) + ((_3179 >> 13u) & 1u)) >> 13u;
                uint _3189 = _3178 >> 23u;
                uint _3190 = 126u - _3189;
                uint _3192 = (_3190 > 31u) ? 31u : _3190;
                uint _3196 = (_3189 == 0u) ? 0u : ((_3178 & 8388607u) | 8388608u);
                uint _3197 = _3196 >> _3192;
                uint _3198 = _3192 - 1u;
                uint _3223 = _3175 & 2147483647u;
                uint _3224 = _3223 - 939524096u;
                uint _3229 = ((_3224 + 4095u) + ((_3224 >> 13u) & 1u)) >> 13u;
                uint _3234 = _3223 >> 23u;
                uint _3235 = 126u - _3234;
                uint _3237 = (_3235 > 31u) ? 31u : _3235;
                uint _3241 = (_3234 == 0u) ? 0u : ((_3223 & 8388607u) | 8388608u);
                uint _3242 = _3241 >> _3237;
                uint _3243 = _3237 - 1u;
                float _3268 = asfloat(_1854);
                float _3269 = min(_3268, -65504.0f);
                uint _3277 = asuint(((_1854 & 2147483647u) > 2139095040u) ? min(_3269, 65504.0f) : max(_3269, min(max(_3268, -65504.0f), 65504.0f)));
                float _3278 = asfloat(_1853);
                float _3279 = min(_3278, -65504.0f);
                uint _3287 = asuint(((_1853 & 2147483647u) > 2139095040u) ? min(_3279, 65504.0f) : max(_3279, min(max(_3278, -65504.0f), 65504.0f)));
                uint _3290 = _3277 & 2147483647u;
                uint _3291 = _3290 - 939524096u;
                uint _3296 = ((_3291 + 4095u) + ((_3291 >> 13u) & 1u)) >> 13u;
                uint _3301 = _3290 >> 23u;
                uint _3302 = 126u - _3301;
                uint _3304 = (_3302 > 31u) ? 31u : _3302;
                uint _3308 = (_3301 == 0u) ? 0u : ((_3290 & 8388607u) | 8388608u);
                uint _3309 = _3308 >> _3304;
                uint _3310 = _3304 - 1u;
                uint _3335 = _3287 & 2147483647u;
                uint _3336 = _3335 - 939524096u;
                uint _3341 = ((_3336 + 4095u) + ((_3336 >> 13u) & 1u)) >> 13u;
                uint _3346 = _3335 >> 23u;
                uint _3347 = 126u - _3346;
                uint _3349 = (_3347 > 31u) ? 31u : _3347;
                uint _3353 = (_3346 == 0u) ? 0u : ((_3335 & 8388607u) | 8388608u);
                uint _3354 = _3353 >> _3349;
                uint _3355 = _3349 - 1u;
                float _3380 = asfloat(_1852);
                float _3381 = min(_3380, -65504.0f);
                uint _3389 = asuint(((_1852 & 2147483647u) > 2139095040u) ? min(_3381, 65504.0f) : max(_3381, min(max(_3380, -65504.0f), 65504.0f)));
                uint _3392 = _3389 & 2147483647u;
                uint _3393 = _3392 - 939524096u;
                uint _3398 = ((_3393 + 4095u) + ((_3393 >> 13u) & 1u)) >> 13u;
                uint _3403 = _3392 >> 23u;
                uint _3404 = 126u - _3403;
                uint _3406 = (_3404 > 31u) ? 31u : _3404;
                uint _3410 = (_3403 == 0u) ? 0u : ((_3392 & 8388607u) | 8388608u);
                uint _3411 = _3410 >> _3406;
                uint _3412 = _3406 - 1u;
                float _3438 = asfloat(_1850);
                float _3439 = min(_3438, -65504.0f);
                uint _3447 = asuint(((_1850 & 2147483647u) > 2139095040u) ? min(_3439, 65504.0f) : max(_3439, min(max(_3438, -65504.0f), 65504.0f)));
                uint _3448 = _3025 + 16u;
                uint _3449 = _3448 + _3047;
                uint _3453 = min(((_3449 < _3047) ? _3448 : _3449), 2147483584u) >> 2u;
                uint4 _3454 = ((((((_2624 > 2139095040u) ? (((_2624 >> 13u) & 1023u) | 32256u) : ((_2624 < 947912704u) ? (_2643 + (((_2642 >> _2644) & 1u) & (uint((_2642 & ((1u << _2644) - 1u)) != 0u) | (_2643 & 1u)))) : ((_2624 == 2139095040u) ? 31744u : ((_2630 >= 31744u) ? 31744u : _2630)))) | ((_2576 >> 16u) & 32768u)) & 65535u) << 16u) | ((((_2566 & 4294901760u) | ((((_2579 > 2139095040u) ? (((_2579 >> 13u) & 1023u) | 32256u) : ((_2579 < 947912704u) ? (_2598 + (((_2597 >> _2599) & 1u) & (uint((_2597 & ((1u << _2599) - 1u)) != 0u) | (_2598 & 1u)))) : ((_2579 == 2139095040u) ? 31744u : ((_2585 >= 31744u) ? 31744u : _2585)))) | ((_2566 >> 16u) & 32768u)) & 65535u)) << 16u) >> 16u)).xxxx;
                heap_RWByteAddressBuffer(_3051).Store((_3453) * 4u, _3454.x);
                uint4 _3455 = ((((((_2736 > 2139095040u) ? (((_2736 >> 13u) & 1023u) | 32256u) : ((_2736 < 947912704u) ? (_2755 + (((_2754 >> _2756) & 1u) & (uint((_2754 & ((1u << _2756) - 1u)) != 0u) | (_2755 & 1u)))) : ((_2736 == 2139095040u) ? 31744u : ((_2742 >= 31744u) ? 31744u : _2742)))) | ((_2688 >> 16u) & 32768u)) & 65535u) << 16u) | ((((_2678 & 4294901760u) | ((((_2691 > 2139095040u) ? (((_2691 >> 13u) & 1023u) | 32256u) : ((_2691 < 947912704u) ? (_2710 + (((_2709 >> _2711) & 1u) & (uint((_2709 & ((1u << _2711) - 1u)) != 0u) | (_2710 & 1u)))) : ((_2691 == 2139095040u) ? 31744u : ((_2697 >= 31744u) ? 31744u : _2697)))) | ((_2678 >> 16u) & 32768u)) & 65535u)) << 16u) >> 16u)).xxxx;
                heap_RWByteAddressBuffer(_3051).Store((_3453 + 1u) * 4u, _3455.x);
                uint4 _3457 = ((((((_2848 > 2139095040u) ? (((_2848 >> 13u) & 1023u) | 32256u) : ((_2848 < 947912704u) ? (_2867 + (((_2866 >> _2868) & 1u) & (uint((_2866 & ((1u << _2868) - 1u)) != 0u) | (_2867 & 1u)))) : ((_2848 == 2139095040u) ? 31744u : ((_2854 >= 31744u) ? 31744u : _2854)))) | ((_2800 >> 16u) & 32768u)) & 65535u) << 16u) | ((((_2790 & 4294901760u) | ((((_2803 > 2139095040u) ? (((_2803 >> 13u) & 1023u) | 32256u) : ((_2803 < 947912704u) ? (_2822 + (((_2821 >> _2823) & 1u) & (uint((_2821 & ((1u << _2823) - 1u)) != 0u) | (_2822 & 1u)))) : ((_2803 == 2139095040u) ? 31744u : ((_2809 >= 31744u) ? 31744u : _2809)))) | ((_2790 >> 16u) & 32768u)) & 65535u)) << 16u) >> 16u)).xxxx;
                heap_RWByteAddressBuffer(_3051).Store((_3453 + 2u) * 4u, _3457.x);
                uint4 _3459 = ((((((_2960 > 2139095040u) ? (((_2960 >> 13u) & 1023u) | 32256u) : ((_2960 < 947912704u) ? (_2979 + (((_2978 >> _2980) & 1u) & (uint((_2978 & ((1u << _2980) - 1u)) != 0u) | (_2979 & 1u)))) : ((_2960 == 2139095040u) ? 31744u : ((_2966 >= 31744u) ? 31744u : _2966)))) | ((_2912 >> 16u) & 32768u)) & 65535u) << 16u) | ((((_2902 & 4294901760u) | ((((_2915 > 2139095040u) ? (((_2915 >> 13u) & 1023u) | 32256u) : ((_2915 < 947912704u) ? (_2934 + (((_2933 >> _2935) & 1u) & (uint((_2933 & ((1u << _2935) - 1u)) != 0u) | (_2934 & 1u)))) : ((_2915 == 2139095040u) ? 31744u : ((_2921 >= 31744u) ? 31744u : _2921)))) | ((_2902 >> 16u) & 32768u)) & 65535u)) << 16u) >> 16u)).xxxx;
                heap_RWByteAddressBuffer(_3051).Store((_3453 + 3u) * 4u, _3459.x);
                uint _3463 = _3447 & 2147483647u;
                uint _3464 = _3463 - 939524096u;
                uint _3469 = ((_3464 + 4095u) + ((_3464 >> 13u) & 1u)) >> 13u;
                uint _3474 = _3463 >> 23u;
                uint _3475 = 126u - _3474;
                uint _3477 = (_3475 > 31u) ? 31u : _3475;
                uint _3481 = (_3474 == 0u) ? 0u : ((_3463 & 8388607u) | 8388608u);
                uint _3482 = _3481 >> _3477;
                uint _3483 = _3477 - 1u;
                uint _3509 = _3025 + 32u;
                uint _3510 = _3509 + _3047;
                uint _3514 = min(((_3510 < _3047) ? _3509 : _3510), 2147483584u) >> 2u;
                uint4 _3515 = ((((((_3111 > 2139095040u) ? (((_3111 >> 13u) & 1023u) | 32256u) : ((_3111 < 947912704u) ? (_3130 + (((_3129 >> _3131) & 1u) & (uint((_3129 & ((1u << _3131) - 1u)) != 0u) | (_3130 & 1u)))) : ((_3111 == 2139095040u) ? 31744u : ((_3117 >= 31744u) ? 31744u : _3117)))) | ((_3024 >> 16u) & 32768u)) & 65535u) << 16u) | ((((_3014 & 4294901760u) | ((((_3066 > 2139095040u) ? (((_3066 >> 13u) & 1023u) | 32256u) : ((_3066 < 947912704u) ? (_3085 + (((_3084 >> _3086) & 1u) & (uint((_3084 & ((1u << _3086) - 1u)) != 0u) | (_3085 & 1u)))) : ((_3066 == 2139095040u) ? 31744u : ((_3072 >= 31744u) ? 31744u : _3072)))) | ((_3014 >> 16u) & 32768u)) & 65535u)) << 16u) >> 16u)).xxxx;
                heap_RWByteAddressBuffer(_3051).Store((_3514) * 4u, _3515.x);
                uint4 _3516 = ((((((_3223 > 2139095040u) ? (((_3223 >> 13u) & 1023u) | 32256u) : ((_3223 < 947912704u) ? (_3242 + (((_3241 >> _3243) & 1u) & (uint((_3241 & ((1u << _3243) - 1u)) != 0u) | (_3242 & 1u)))) : ((_3223 == 2139095040u) ? 31744u : ((_3229 >= 31744u) ? 31744u : _3229)))) | ((_3175 >> 16u) & 32768u)) & 65535u) << 16u) | ((((_3165 & 4294901760u) | ((((_3178 > 2139095040u) ? (((_3178 >> 13u) & 1023u) | 32256u) : ((_3178 < 947912704u) ? (_3197 + (((_3196 >> _3198) & 1u) & (uint((_3196 & ((1u << _3198) - 1u)) != 0u) | (_3197 & 1u)))) : ((_3178 == 2139095040u) ? 31744u : ((_3184 >= 31744u) ? 31744u : _3184)))) | ((_3165 >> 16u) & 32768u)) & 65535u)) << 16u) >> 16u)).xxxx;
                heap_RWByteAddressBuffer(_3051).Store((_3514 + 1u) * 4u, _3516.x);
                uint4 _3518 = ((((((_3335 > 2139095040u) ? (((_3335 >> 13u) & 1023u) | 32256u) : ((_3335 < 947912704u) ? (_3354 + (((_3353 >> _3355) & 1u) & (uint((_3353 & ((1u << _3355) - 1u)) != 0u) | (_3354 & 1u)))) : ((_3335 == 2139095040u) ? 31744u : ((_3341 >= 31744u) ? 31744u : _3341)))) | ((_3287 >> 16u) & 32768u)) & 65535u) << 16u) | ((((_3277 & 4294901760u) | ((((_3290 > 2139095040u) ? (((_3290 >> 13u) & 1023u) | 32256u) : ((_3290 < 947912704u) ? (_3309 + (((_3308 >> _3310) & 1u) & (uint((_3308 & ((1u << _3310) - 1u)) != 0u) | (_3309 & 1u)))) : ((_3290 == 2139095040u) ? 31744u : ((_3296 >= 31744u) ? 31744u : _3296)))) | ((_3277 >> 16u) & 32768u)) & 65535u)) << 16u) >> 16u)).xxxx;
                heap_RWByteAddressBuffer(_3051).Store((_3514 + 2u) * 4u, _3518.x);
                uint4 _3520 = ((((((_2030 > 2139095040u) ? (((_2030 >> 13u) & 1023u) | 32256u) : ((_2030 < 947912704u) ? (_2049 + (((_2048 >> _2050) & 1u) & (uint((_2048 & ((1u << _2050) - 1u)) != 0u) | (_2049 & 1u)))) : ((_2030 == 2139095040u) ? 31744u : ((_2036 >= 31744u) ? 31744u : _2036)))) | ((_1907 >> 16u) & 32768u)) & 65535u) << 16u) | ((((_3389 & 4294901760u) | ((((_3392 > 2139095040u) ? (((_3392 >> 13u) & 1023u) | 32256u) : ((_3392 < 947912704u) ? (_3411 + (((_3410 >> _3412) & 1u) & (uint((_3410 & ((1u << _3412) - 1u)) != 0u) | (_3411 & 1u)))) : ((_3392 == 2139095040u) ? 31744u : ((_3398 >= 31744u) ? 31744u : _3398)))) | ((_3389 >> 16u) & 32768u)) & 65535u)) << 16u) >> 16u)).xxxx;
                heap_RWByteAddressBuffer(_3051).Store((_3514 + 3u) * 4u, _3520.x);
                uint _3522 = _3025 + 48u;
                uint _3523 = _3522 + _3047;
                uint _3527 = min(((_3523 < _3047) ? _3522 : _3523), 2147483584u) >> 2u;
                uint4 _3528 = ((((((_2084 > 2139095040u) ? (((_2084 >> 13u) & 1023u) | 32256u) : ((_2084 < 947912704u) ? (_2103 + (((_2102 >> _2104) & 1u) & (uint((_2102 & ((1u << _2104) - 1u)) != 0u) | (_2103 & 1u)))) : ((_2084 == 2139095040u) ? 31744u : ((_2090 >= 31744u) ? 31744u : _2090)))) | ((_1917 >> 16u) & 32768u)) & 65535u) << 16u) | ((((_3447 & 4294901760u) | ((((_3463 > 2139095040u) ? (((_3463 >> 13u) & 1023u) | 32256u) : ((_3463 < 947912704u) ? (_3482 + (((_3481 >> _3483) & 1u) & (uint((_3481 & ((1u << _3483) - 1u)) != 0u) | (_3482 & 1u)))) : ((_3463 == 2139095040u) ? 31744u : ((_3469 >= 31744u) ? 31744u : _3469)))) | ((_3447 >> 16u) & 32768u)) & 65535u)) << 16u) >> 16u)).xxxx;
                heap_RWByteAddressBuffer(_3051).Store((_3527) * 4u, _3528.x);
                uint4 _3529 = ((((((_2196 > 2139095040u) ? (((_2196 >> 13u) & 1023u) | 32256u) : ((_2196 < 947912704u) ? (_2215 + (((_2214 >> _2216) & 1u) & (uint((_2214 & ((1u << _2216) - 1u)) != 0u) | (_2215 & 1u)))) : ((_2196 == 2139095040u) ? 31744u : ((_2202 >= 31744u) ? 31744u : _2202)))) | ((_2081 >> 16u) & 32768u)) & 65535u) << 16u) | ((((_1927 & 4294901760u) | ((((_2128 > 2139095040u) ? (((_2128 >> 13u) & 1023u) | 32256u) : ((_2128 < 947912704u) ? (_2147 + (((_2146 >> _2148) & 1u) & (uint((_2146 & ((1u << _2148) - 1u)) != 0u) | (_2147 & 1u)))) : ((_2128 == 2139095040u) ? 31744u : ((_2134 >= 31744u) ? 31744u : _2134)))) | ((_1927 >> 16u) & 32768u)) & 65535u)) << 16u) >> 16u)).xxxx;
                heap_RWByteAddressBuffer(_3051).Store((_3527 + 1u) * 4u, _3529.x);
            }
            else
            {
                return;
            }
        }
    }
}

[numthreads(32, 1, 1)]
void main(SPIRV_Cross_Input stage_input)
{
    gl_WorkGroupID = stage_input.gl_WorkGroupID;
    gl_LocalInvocationID = stage_input.gl_LocalInvocationID;
    comp_main();
}
