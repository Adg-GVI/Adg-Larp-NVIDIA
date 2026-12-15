// 34992f2b65a789a5, compute: CS_TemporalResolve1_Alpha, without ray tracing (CGBJ C3NORT phone63,
// docs/topics/ray-tracing-off.md "The phone's glass").
//
// The title's temporal resolve of the see-through layers' reflections: per full-size pixel with a layer (the layer's
// depth at the other table's +3744) it gathers the four half-size class words (table +192) and hit distances (+64)
// around it, takes the light of the 2 x 2's traced sample and a spatial filter of the half-size light (+448, held in
// LDS; samples of no light are skipped, as are words 0xFFFFFFFF), reprojects its history (+288) by the shortest of
// the four distances plus the layer's depth (_1257; a word 0xFFFFFFFF counts there as distance 0, a negative distance
// as 10000), clamps it to the filter's box and blends, and stores the light at +544 (four floats) or +608 (R9G9B9E5 as
// a word), as the material's word at +672 says. The glass a5d8f39892a63276 adds +608's view (its frame-table byte
// 0x1340) as its reflection.
//
// Why (capture cap61, frame 7345, ray tracing off; phone62): the black specks on Jason's phone are the glass pixels
// where this pass stored 0 (296 of 296 speck pixels; 4.1 % of the screen box; elsewhere 83.6 PNG units).
//
// Where the title stores 0 for a pixel with a layer (from the translation): its own rule `!(0 < _1257)` stores a packed
// 0 there, but _1257 is the layer's depth (above 0 wherever there is a layer) plus a distance of 0 or more, so that rule
// does not store for a pixel with a layer (it is counted, should it). The blend stores 0 where the light it starts from
// is 0 in all three channels: the traced sample and the filter have no sample with light (the half-size light is 0
// there: b7953a05b189dfc1's give-up writes light 0 at distance 0, and 06bb6e728c7c99bf shades our 6d7fe7745ab9c6d8's
// misses, distance -1) and the history is none or black. Which of these is the speck's is not measured yet.
//
// The one change: at a pixel with a layer (not _1019) where the title would store black (the four floats all 0, or the
// packed word 0; or its rule above), the pass stores instead this frame's light about it: the mean of the half-size
// samples with light of the same pane (a layer, its view depth within 10 % of the pixel's) on the nearest ring of 1,
// 2, 4, 8, 16 or 32 half-size texels about it that has any, in the stored units (the title's filter's scale _461
// times the store's _6604); with none, the history where the title reprojects the pixel to (its 2 x 2 with light, without
// its 16 x 16 blocks of last frame's layers), decoded and scaled (glass73: no longer halved). Never the history at the pixel's own place:
// with the camera moving it stayed on the screen while the door moved (glass: dark blocks trailing the door's frame,
// the user's pictures 17, 18, c3nort65play). Where neither has light the title's black stays (tr1fill.hlsli). The
// fill's rings end at 8 half-size texels (glass71: rings to 32 carried one far light over a 16 x 16 block, picture 19).
//
// glass71: where the pane lies 1 m or more off the camera, a miss reprojects at the pane (distance 0, as the title's
// give-up b795 does), not at 10000. With ray tracing off every traced sample is a miss (cap62off: 94 % of the layer's
// half-size samples at -1, 0.02 % above 0; cap62on 39 % and 57 %), so the shortest of the four was 10000 nearly
// everywhere: the history was looked up where the far scene, not the pane, was a frame before, and as the camera moved
// it fell off the pane into the title's 16 x 16 blocks without a layer, which lose it (the blocks). Nearer than 1 m
// (what Jason holds: the phone moves with the camera) the title's 10000 stays. tr1fill.hlsli nort_miss_t.
// glass73 (dark squares through windows, c3nort72play: after / before 0.53-0.91, the fill failing): the fill's rings
// take texels and uv by the title's half size (_129, _130), not the view's own size (larger under a render scale); and
// where the title stores a light lit but below a quarter of this frame's light of the same pane about the pixel (a
// rejected block, or one held dark), the pass stores that light (tr1fill.hlsli nort_floor).
// glass76 (sparkles on glass, c3nort74play: the floor took 0.4-4.4 % of the layer's pixels a window, a fresh set each
// frame): that light is the samples' mean as the title's filter weighs them (each by 1 / (1 + luma x _327), the mean
// turned back as its store turns its blend), the brightest of 3 or more left out, of 2 samples or more for the floor;
// a linear mean let one bright sample carry it, and the floor stored that as a speck. glass-check76: a lit store of the
// title's own over 4 times that light and over every sample of it but the brightest (a firefly its resolve passed) is
// scaled down to that sample's luma (tr1fill.hlsli nort_floor).
// glass77 (white squares where Jason uncovers glass, c3nort76play): a pixel with a layer whose history the title found
// none for (_6284: every candidate's taps rejected) stores its current light alone, of what samples its filter had;
// where that is a speck (a lone bright sample) it takes this frame's light of the same pane about it of 2 samples or
// more instead (tr1fill.hlsli nort_uncovered; glass-check77: only then, else the floor judges it as before), and a
// black store fills from 2 samples or more too, never from one (nort_fill).
// Everything else is the translation's, bit for bit: a pixel of any light, a pixel without a layer (the title's 0
// stays), the four distances (a sample of no light already counts as none in the filter, and as distance 0 in the
// reprojection, as a word 0xFFFFFFFF does). With ray tracing on this folder is not read.
//
// Counters (LARP_COUNTS, the `.inputs` file's counts line at u252 0x1000): the pixels with a layer (tr1_pixels); the
// title's dark stores (tr1_dark_before, glass73: black, or lit below a quarter of this frame's light about the pixel);
// the pixels the title would store black (tr1_zero_out_before), of them those left black (tr1_zero_out_after; the rest
// filled; the fills are no longer split by kind); the lit stores the title found no history for (tr1_no_history,
// glass-check77, where tr1_fill_now was); the title's own stores clamped as specks (tr1_specks, glass-check76).
// The word at 0x1030 is 06bb6e728c7c99bf's (pane_own since round 78: with LARP_NORT_FLAGS bit 1 the samples it judges a
// pane by their own pixel that the 3 x 3 rule did not find; glass77's pane_edge before it, which never ran; where
// tr1_spiked, glass73's specks, was); the last (where tr1_fill_history was) the specks without history that took
// the pane's light (tr1_uncovered: a lone bright sample where Jason uncovered the pane, the white squares). tr1_specks +
// tr1_uncovered is what c3nort76play's tr1_specks counted.
//
// Made from the translation a run makes (README "How a file here is made"): the play cache's entry for it
// (Cache\pipelines and Cache\shaders, read only; VSH1, DXIL 45,784 bytes, found by its code against `larp translate`'s:
// the same code but for the run's heap view 606783, its clamps to 999999 and its LDS barriers; user data 12 dwords at
// b0; t252, t253; immediate samplers s0, s1; groupshared 385 words; [numthreads(64, 1, 1)], wave size 32) turned into
// HLSL (dxil-spirv, then SPIRV-Cross) with its bindings restored as the translation makes them (README "Bindings" of
// shaders/replace): heap views through ResourceDescriptorHeap typed as the translation's handles (a typed buffer, raw
// buffers, Texture2D<float4>, RWTexture2D<float4>), at the slots it reads from the table lists (t252 space1) with the
// raw views' shifts (t253 space1). Every name that is a number is the decompile's; those with nort_ are ours.

static uint _4576;

cbuffer _29_31 : register(b0, space0)
{
    float4 _31_m0[3] : packoffset(c0);
};

ByteAddressBuffer table_lists : register(t252, space1);
ByteAddressBuffer view_shifts : register(t253, space1);

// The views the code takes from the view heap by index, typed as the translation's handles.
Buffer<float4> heap_Buffer_float4(uint i) { Buffer<float4> r = ResourceDescriptorHeap[i]; return r; }
ByteAddressBuffer heap_ByteAddressBuffer(uint i) { ByteAddressBuffer r = ResourceDescriptorHeap[i]; return r; }
Texture2D<float4> heap_Texture2D_float4(uint i) { Texture2D<float4> r = ResourceDescriptorHeap[i]; return r; }
RWTexture2D<float4> heap_RWTexture2D_float4(uint i) { RWTexture2D<float4> r = ResourceDescriptorHeap[i]; return r; }
SamplerState _34 : register(s0, space0);
SamplerState _35 : register(s1, space0);

#include "tr1fill.hlsli"

// CGBJ C3NORT phone63: what a lane saw, for the counters (nort_count).
static bool nort_px = false;
static bool nort_dim = false;
static bool nort_speck = false;
static bool nort_before = false;
static bool nort_after = false;
static bool nort_filled = false;
static bool nort_uncov = false;
static bool nort_fresh = false;

#ifdef LARP_COUNTS
// Seven 64-bit sums at u252 0x1000 (the .inputs names them), added once a wave at the end of the pass, the right side of
// each check before its left: the pixels, the title's dark stores (its black ones and glass73's dim ones, nort_dim), the
// title's black ones, then those left black, the lit stores of pixels the title found no history for (nort_fresh,
// glass-check77), the specks stored (nort_speck; glass76, nort_floor), and at 0x1038 those of the lit stores without
// history that were specks and took the pane's light about them (nort_uncov, glass77: tr1fill.hlsli nort_uncovered). A
// store is of one kind: black (filled or left), dim taken up, a speck without history taken, a speck clamped, or as the
// title's. The word at 0x1030 is 06bb6e728c7c99bf's (pane_own, round 78), not this pass's.
RWByteAddressBuffer nort_counts : register(u252, space1);

void nort_count()
{
    uint4 a = WaveActiveSum(uint4(nort_px ? 1u : 0u, (nort_before || nort_dim) ? 1u : 0u, nort_before ? 1u : 0u, nort_after ? 1u : 0u));
    uint3 b = WaveActiveSum(uint3(nort_fresh ? 1u : 0u, nort_speck ? 1u : 0u, nort_uncov ? 1u : 0u));
    if (WaveIsFirstLane() && (a.x > 0u))
    {
        uint64_t o;
        nort_counts.InterlockedAdd64(0x1000u, uint64_t(a.x), o);
        nort_counts.InterlockedAdd64(0x1008u, uint64_t(a.y), o);
        nort_counts.InterlockedAdd64(0x1010u, uint64_t(a.z), o);
        nort_counts.InterlockedAdd64(0x1018u, uint64_t(a.w), o);
        nort_counts.InterlockedAdd64(0x1020u, uint64_t(b.x), o);
        nort_counts.InterlockedAdd64(0x1028u, uint64_t(b.y), o);
        nort_counts.InterlockedAdd64(0x1038u, uint64_t(b.z), o);
    }
}
#endif

static uint3 gl_WorkGroupID;
static uint gl_LocalInvocationIndex;
struct SPIRV_Cross_Input
{
    uint3 gl_WorkGroupID : SV_GroupID;
    uint gl_LocalInvocationIndex : SV_GroupIndex;
};

groupshared uint _39[385];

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
    uint _54 = gl_WorkGroupID.x + asuint(_31_m0[2u]).z;
    uint _57 = gl_LocalInvocationIndex % 8u;
    uint _60 = (gl_LocalInvocationIndex / 8u) % 8u;
    uint4 _64 = asuint(_31_m0[1u]);
    uint _65 = _64.y;
    uint _93 = _64.x;
    uint _103 = asuint(asfloat(table_lists.Load<uint>((min((((_93 + 4128u) >> 5u) << 2u), 2147483584u) >> 2u) * 4u)));
    bool _107 = (_103 >> 31u) != 0u;
    uint _112 = _107 ? (_103 << 4u) : 0u;
    uint _113 = min((_107 ? 606783u : _103), 999999u);
    uint _119 = min((_112 + 16u), 2147483584u) >> 2u;
    float2 _128 = asfloat(uint2(heap_ByteAddressBuffer(_113).Load<uint>((_119) * 4u), heap_ByteAddressBuffer(_113).Load<uint>((_119 + 1u) * 4u)));
    float _129 = _128.x;
    float _130 = _128.y;
    uint _134 = min((_112 + 64u), 2147483584u) >> 2u;
    float4 _147 = asfloat(uint4(heap_ByteAddressBuffer(_113).Load<uint>((_134) * 4u), heap_ByteAddressBuffer(_113).Load<uint>((_134 + 1u) * 4u), heap_ByteAddressBuffer(_113).Load<uint>((_134 + 2u) * 4u), heap_ByteAddressBuffer(_113).Load<uint>((_134 + 3u) * 4u)));
    float _148 = _147.x;
    uint _153 = WaveReadLaneFirst(asuint(heap_Buffer_float4(min(asuint(asfloat(table_lists.Load<uint>((min(((_65 >> 5u) << 2u), 2147483584u) >> 2u) * 4u))), 999999u)).Load(min((_54 >> 2u), 134217727u)).x));
    uint _159 = ((_153 & 65535u) + ((_54 << 3u) & 8u)) + _57;
    uint _160 = ((_153 >> 16u) + ((_54 << 2u) & 8u)) + _60;
    float _161 = float(int(_159));
    uint _162 = asuint(_161);
    float _163 = float(int(_160));
    uint _164 = asuint(_163);
    precise float _165 = 0.5f + _161;
    precise float _167 = 0.5f + _163;
    precise float _168 = _147.z * _165;
    precise float _170 = _147.w * _167;
    uint _172 = _60 | _57;
    precise float _173 = _129 * _168;
    precise float _179 = _130 * _170;
    bool _184 = 0u == _172;
    uint _185 = uint(int(((_129 == 0.0f) || (_168 == 0.0f)) ? 0.0f : _173));
    uint _186 = uint(int(((_130 == 0.0f) || (_170 == 0.0f)) ? 0.0f : _179));
    uint _187 = _184 ? 0u : _172;
    GroupMemoryBarrierWithGroupSync();
    if (_184)
    {
        _39[_187 >> 2u] = _187;
    }
    uint _203 = min(asuint(asfloat(table_lists.Load<uint>((min((((_65 + 192u) >> 5u) << 2u), 2147483584u) >> 2u) * 4u))), 999999u);
    uint _211 = 536870912u & asuint(heap_Texture2D_float4(_203).Load(int3(uint2(_185, _186), 0u)).x);
    bool _213 = 0u == _211;
    GroupMemoryBarrierWithGroupSync();
    if (_213)
    {
        uint _227;
        InterlockedOr(_39[0u], _213 ? (1u << ((_213 ? ((_213 ? (28u & (_213 ? (_57 << 1u) : _211)) : _211) + (_213 ? (_60 >> 1u) : 0u)) : _211) & 31u)) : _211, _227);
    }
    uint _228 = uint(_213);
    precise float _229 = 1.0f / _129;
    float _237 = asfloat(heap_ByteAddressBuffer(_113).Load<uint>((min((_112 + 144u), 2147483584u) >> 2u) * 4u));
    float4 _251 = heap_Texture2D_float4(min(asuint(asfloat(table_lists.Load<uint>((min((((_93 + 2752u) >> 5u) << 2u), 2147483584u) >> 2u) * 4u))), 999999u)).Load(int3(uint2(0u, 0u), 0u));
    float _253 = _251.x;
    GroupMemoryBarrierWithGroupSync();
    uint _254 = _39[0u];
    precise float _255 = _148 * _229;
    uint _260 = countbits(_254);
    bool _262 = 5u > _260;
    uint _265 = WaveReadLaneFirst(uint(round(((_148 == 0.0f) || (_229 == 0.0f)) ? 0.0f : _255)));
    uint _266 = WaveReadLaneFirst(_262 ? 2u : 1u);
    uint _267 = 4294967288u & _160;
    uint _269 = _265 * _266;
    precise float _272 = 1.0f / float(_269);
    precise float _273 = 4294966784.0f * _272;
    uint _278 = WaveReadLaneFirst(uint((_272 == 0.0f) ? 0.0f : _273));
    uint _279 = 4294967288u & _159;
    uint64_t _290 = uint64_t(_278 + uint((uint64_t(_278) * uint64_t((-_269) * _278)) >> 32ull));
    uint _293 = uint((uint64_t(_267) * _290) >> 32ull);
    uint _297 = uint((uint64_t(_279) * _290) >> 32ull);
    uint _300 = _267 - (_293 * _269);
    uint _301 = _279 - (_297 * _269);
    bool _304 = _269 <= _300;
    bool _305 = _269 <= _301;
    uint _306 = _304 ? (1u + _293) : _293;
    uint _308 = _305 ? (1u + _297) : _297;
    uint _316 = (_60 << 3u) + _57;
    uint _320 = 4294967294u + ((_269 <= (_305 ? (_301 - _269) : _301)) ? (1u + _308) : _308);
    uint _322 = 4294967294u + ((_269 <= (_304 ? (_300 - _269) : _300)) ? (1u + _306) : _306);
    precise float _323 = _237 * _253;
    float _327 = ((_237 == 0.0f) || (_253 == 0.0f)) ? 0.0f : _323;
    uint _328 = asuint(_327);
    GroupMemoryBarrierWithGroupSync();
    bool _6886;
    if (64u > _316)
    {
        uint _337 = asuint(asfloat(heap_ByteAddressBuffer(_113).Load<uint>((min((_112 + 384u), 2147483584u) >> 2u) * 4u)));
        precise float _338 = _130 + (-1.0f);
        uint _340 = asuint(_338);
        precise float _341 = _129 + (-1.0f);
        uint _342 = asuint(_341);
        uint _344 = (_337 >> 2u) & 1u;
        uint _346 = (_337 >> 3u) & 1u;
        uint _350;
        bool _6888;
        uint _347 = 0u;
        uint _349 = _316;
        uint _351;
        uint _353;
        uint _390;
        uint _391;
        uint _395;
        bool _396;
        for (;;)
        {
            _351 = 7u & _349;
            _353 = _349 >> 3u;
            uint _356 = (_351 + _320) * _266;
            uint _357 = (_353 + _322) * _266;
            float _362 = float(int(_262 ? (_344 + _356) : _356));
            float _364 = float(int(_262 ? (_346 + _357) : _357));
            float _366 = min(_362, 0.0f);
            float _379 = min(_364, 0.0f);
            _390 = uint(int((((asuint(_362) & 2147483647u) > 2139095040u) || ((_342 & 2147483647u) > 2139095040u)) ? min(_366, _341) : max(_366, min(max(_362, 0.0f), _341))));
            _391 = uint(int((((asuint(_364) & 2147483647u) > 2139095040u) || ((_340 & 2147483647u) > 2139095040u)) ? min(_379, _338) : max(_379, min(max(_364, 0.0f), _338))));
            _395 = asuint(heap_Texture2D_float4(_203).Load(int3(uint2(_390, _391), 0u)).x);
            _396 = 4294967295u != _395;
            uint _425;
            uint _426;
            uint _427;
            uint _428;
            uint _429;
            if (_396)
            {
                float4 _411 = heap_Texture2D_float4(min(asuint(asfloat(table_lists.Load<uint>((min((((_65 + 448u) >> 5u) << 2u), 2147483584u) >> 2u) * 4u))), 999999u)).Load(int3(uint2(_390, _391), 0u));
                _425 = asuint(_411.x);
                _426 = asuint(_411.y);
                _427 = asuint(_411.z);
                _428 = (_395 >> 25u) & 1u;
                _429 = (_395 >> 24u) & 1u;
            }
            else
            {
                _425 = 0u;
                _426 = 0u;
                _427 = 0u;
                _428 = 0u;
                _429 = 0u;
            }
            uint _439 = asuint(asfloat(table_lists.Load<uint>((min((((_93 + 704u) >> 5u) << 2u), 2147483584u) >> 2u) * 4u)));
            bool _441 = (_439 >> 31u) != 0u;
            float _461 = asfloat(heap_ByteAddressBuffer(min((_441 ? 606783u : _439), 999999u)).Load<uint>((min((_441 ? (_439 << 4u) : asuint(asfloat(view_shifts.Load<uint>((min((min(_439, 2097151u) << 2u), 2147483584u) >> 2u) * 4u)))), 2147483584u) >> 2u) * 4u));
            uint _465 = (_351 << 3u) + _353;
            float _466 = asfloat(_427);
            float _467 = asfloat(_425);
            precise float _468 = _466 + _467;
            float _470 = asfloat(_426);
            precise float _471 = _461 * _470;
            bool _472 = _461 == 0.0f;
            float _475 = (_472 || (_470 == 0.0f)) ? 0.0f : _471;
            precise float _476 = _461 * _467;
            float _479 = (_472 || (_467 == 0.0f)) ? 0.0f : _476;
            precise float _480 = _461 * _466;
            float _483 = (_472 || (_466 == 0.0f)) ? 0.0f : _480;
            precise float _484 = _467 - _466;
            precise float _485 = _484 * 0.5f;
            precise float _487 = 0.7153999805450439453125f * _475;
            bool _489 = _475 == 0.0f;
            uint _492 = asuint(float(_429 + (_390 * _265)));
            precise float _493 = _461 * _468;
            float _496 = (_472 || (_468 == 0.0f)) ? 0.0f : _493;
            uint _497 = _465 << 2u;
            uint _499 = asuint(float(_428 + (_391 * _265)));
            precise float _502 = _461 * _485;
            float _505 = (_472 || (_485 == 0.0f)) ? 0.0f : _502;
            uint _509 = _492 & 2147483647u;
            uint _510 = _509 - 939524096u;
            uint _518 = ((_510 + 4095u) + ((_510 >> 13u) & 1u)) >> 13u;
            uint _524 = _509 >> 23u;
            uint _526 = 126u - _524;
            uint _529 = (_526 > 31u) ? 31u : _526;
            uint _535 = (_524 == 0u) ? 0u : ((_509 & 8388607u) | 8388608u);
            uint _536 = _535 >> _529;
            uint _537 = _529 - 1u;
            uint _566 = _499 & 2147483647u;
            uint _567 = _566 - 939524096u;
            uint _572 = ((_567 + 4095u) + ((_567 >> 13u) & 1u)) >> 13u;
            uint _577 = _566 >> 23u;
            uint _578 = 126u - _577;
            uint _580 = (_578 > 31u) ? 31u : _578;
            uint _584 = (_577 == 0u) ? 0u : ((_566 & 8388607u) | 8388608u);
            uint _585 = _584 >> _580;
            uint _586 = _580 - 1u;
            uint _612 = (_465 << 3u) + _497;
            _350 = 64u + _349;
            precise float _614 = 1.0f / mad(mad(0.07209999859333038330078125f, _483, mad(0.2125000059604644775390625f, _479, _489 ? 0.0f : _487)), _327, 1.0f);
            precise float _615 = _479 * _614;
            bool _617 = _614 == 0.0f;
            float _619 = ((_479 == 0.0f) || _617) ? 0.0f : _615;
            precise float _620 = _475 * _614;
            float _622 = (_489 || _617) ? 0.0f : _620;
            precise float _623 = _483 * _614;
            precise float _627 = _614 * _496;
            precise float _631 = 0.25f * _619;
            precise float _635 = 0.5f * _622;
            precise float _638 = (-0.0f) - ((_619 == 0.0f) ? 0.0f : _631);
            precise float _643 = _505 * _614;
            _39[(_612 + 260u) >> 2u] = asuint(mad(0.25f, (_617 || (_496 == 0.0f)) ? 0.0f : _627, (_622 == 0.0f) ? 0.0f : _635));
            _39[(_612 + 264u) >> 2u] = asuint(((_505 == 0.0f) || _617) ? 0.0f : _643);
            _39[(_612 + 268u) >> 2u] = asuint(mad(-0.25f, ((_483 == 0.0f) || _617) ? 0.0f : _623, mad(_622, 0.5f, _638)));
            _39[(_497 + 4u) >> 2u] = (((_492 & 4294901760u) | ((((_509 > 2139095040u) ? (((_509 >> 13u) & 1023u) | 32256u) : ((_509 < 947912704u) ? (_536 + (((_535 >> _537) & 1u) & (uint((_535 & ((1u << _537) - 1u)) != 0u) | (_536 & 1u)))) : ((_509 == 2139095040u) ? 31744u : ((_518 >= 31744u) ? 31744u : _518)))) | ((_492 >> 16u) & 32768u)) & 65535u)) & 65535u) | ((((_499 & 4294901760u) | ((((_566 > 2139095040u) ? (((_566 >> 13u) & 1023u) | 32256u) : ((_566 < 947912704u) ? (_585 + (((_584 >> _586) & 1u) & (uint((_584 & ((1u << _586) - 1u)) != 0u) | (_585 & 1u)))) : ((_566 == 2139095040u) ? 31744u : ((_572 >= 31744u) ? 31744u : _572)))) | ((_499 >> 16u) & 32768u)) & 65535u)) & 65535u) << 16u);
            if (4294967232u > _349)
            {
                _6888 = true;
                break;
            }
            else
            {
                uint _348 = _347 + 1u;
                if (_348 < 4096u)
                {
                    _347 = _348;
                    _349 = _350;
                    continue;
                }
                else
                {
                    _6888 = false;
                    break;
                }
            }
        }
        bool _6971;
        if (_6888)
        {
            _6971 = true;
        }
        else
        {
            _6971 = false;
        }
        _6886 = _6971;
    }
    else
    {
        _6886 = true;
    }
    if (_6886)
    {
        GroupMemoryBarrierWithGroupSync();
        bool _675 = int(uint(int(_148))) > int(_159);
        bool _676 = int(uint(int(_147.y))) > int(_160);
        bool _677 = !_184;
        bool _6890;
        if (_676 ? (_675 ? false : _677) : _677)
        {
            _6890 = true;
        }
        else
        {
            uint _684 = min((_112 + 96u), 2147483584u) >> 2u;
            float2 _691 = asfloat(uint2(heap_ByteAddressBuffer(_113).Load<uint>((_684) * 4u), heap_ByteAddressBuffer(_113).Load<uint>((_684 + 1u) * 4u)));
            precise float _694 = _691.x * _168;
            precise float _695 = _691.y * _170;
            float4 _711 = heap_Texture2D_float4(min(asuint(asfloat(table_lists.Load<uint>((min((((_93 + 3744u) >> 5u) << 2u), 2147483584u) >> 2u) * 4u))), 999999u)).Load(int3(uint2(uint(_694), uint(_695)), 0u));
            float _713 = _711.y;
            uint _724 = asuint(asfloat(table_lists.Load<uint>((min((((_65 + 32u) >> 5u) << 2u), 2147483584u) >> 2u) * 4u)));
            bool _726 = (_724 >> 31u) != 0u;
            uint _729 = min((_726 ? 606783u : _724), 999999u);
            uint _740 = _726 ? (_724 << 4u) : asuint(asfloat(view_shifts.Load<uint>((min((min(_724, 2097151u) << 2u), 2147483584u) >> 2u) * 4u)));
            uint _741 = 8u + _740;
            float _748 = asfloat(heap_ByteAddressBuffer(_729).Load<uint>((min(((_741 < _740) ? 8u : _741), 2147483584u) >> 2u) * 4u));
            uint _749 = 12u + _740;
            uint _767 = asuint(asfloat(table_lists.Load<uint>((min((((_93 + 896u) >> 5u) << 2u), 2147483584u) >> 2u) * 4u)));
            bool _769 = (_767 >> 31u) != 0u;
            uint _772 = min((_769 ? 606783u : _767), 999999u);
            uint _783 = _769 ? (_767 << 4u) : asuint(asfloat(view_shifts.Load<uint>((min((min(_767, 2097151u) << 2u), 2147483584u) >> 2u) * 4u)));
            uint _784 = 1312u + _783;
            uint _793 = 1316u + _783;
            uint _802 = 1320u + _783;
            uint _811 = 1324u + _783;
            float _819 = asfloat(heap_ByteAddressBuffer(_772).Load<uint>((min(((_811 < _783) ? 1324u : _811), 2147483584u) >> 2u) * 4u));
            precise float _821 = asfloat(heap_ByteAddressBuffer(_729).Load<uint>((min(((_749 < _740) ? 12u : _749), 2147483584u) >> 2u) * 4u)) + 1.0f;
            uint _835;
            if (asuint(_819) == 1065353216u)
            {
                _835 = asuint(_713);
            }
            else
            {
                bool _824 = _819 < _713;
                bool _826 = _676 ? (_675 || _184) : _184;
                precise float _828 = _713 * asfloat(heap_ByteAddressBuffer(_772).Load<uint>((min(((_793 < _783) ? 1316u : _793), 2147483584u) >> 2u) * 4u));
                precise float _829 = _828 + asfloat(heap_ByteAddressBuffer(_772).Load<uint>((min(((_802 < _783) ? 1320u : _802), 2147483584u) >> 2u) * 4u));
                float _830 = (_824 && _826) ? _829 : _713;
                precise float _832 = asfloat(heap_ByteAddressBuffer(_772).Load<uint>((min(((_784 < _783) ? 1312u : _784), 2147483584u) >> 2u) * 4u)) * _830;
                _835 = asuint((_824 ? false : _826) ? _832 : _830);
            }
            precise float _837 = _821 - asfloat(_835);
            precise float _838 = 1.0f / _837;
            precise float _839 = _748 * _838;
            uint _849 = asuint(asfloat(table_lists.Load<uint>((min((((_93 + 800u) >> 5u) << 2u), 2147483584u) >> 2u) * 4u)));
            bool _851 = (_849 >> 31u) != 0u;
            uint _854 = min((_851 ? 606783u : _849), 999999u);
            uint _865 = _851 ? (_849 << 4u) : asuint(asfloat(view_shifts.Load<uint>((min((min(_849, 2097151u) << 2u), 2147483584u) >> 2u) * 4u)));
            uint _866 = 1872u + _865;
            uint _875 = 1876u + _865;
            uint _884 = 1880u + _865;
            uint _893 = 1884u + _865;
            bool _904 = _676 ? (_675 || _184) : _184;
            float _907 = asfloat(((0.0f <= _839) && _904) ? _835 : 0u);
            precise float _908 = _821 - _907;
            precise float _909 = 1.0f / _908;
            precise float _910 = _748 * _909;
            precise float _912 = asfloat(heap_ByteAddressBuffer(_854).Load<uint>((min(((_866 < _865) ? 1872u : _866), 2147483584u) >> 2u) * 4u)) * _910;
            precise float _913 = _912 + asfloat(heap_ByteAddressBuffer(_854).Load<uint>((min(((_875 < _865) ? 1876u : _875), 2147483584u) >> 2u) * 4u));
            precise float _915 = asfloat(heap_ByteAddressBuffer(_854).Load<uint>((min(((_884 < _865) ? 1880u : _884), 2147483584u) >> 2u) * 4u)) * clamp(_913, 0.0f, 1.0f);
            precise float _916 = _915 + asfloat(heap_ByteAddressBuffer(_854).Load<uint>((min(((_893 < _865) ? 1884u : _893), 2147483584u) >> 2u) * 4u));
            bool _917 = 0.0f == _916;
            uint _1013;
            uint _1014;
            uint _1015;
            uint _1016;
            uint _1017;
            uint _1018;
            if (_917 ? false : true)
            {
                _1013 = _328;
                _1014 = _320;
                _1015 = asuint(_170);
                _1016 = asuint(_168);
                _1017 = asuint(_910);
                _1018 = _185;
            }
            else
            {
                uint _6965;
                uint _6966;
                uint _6967;
                uint _6968;
                uint _6969;
                uint _6970;
                if (asuint(asfloat(heap_ByteAddressBuffer(_113).Load<uint>((min((_112 + 672u), 2147483584u) >> 2u) * 4u))) == 0u)
                {
                    heap_RWTexture2D_float4(min(asuint(asfloat(table_lists.Load<uint>((min((((_65 + 544u) >> 5u) << 2u), 2147483584u) >> 2u) * 4u))), 999999u))[uint2(_159, _160)] = 0.0f.xxxx;
                    _6965 = _328;
                    _6966 = _320;
                    _6967 = 0u;
                    _6968 = 0u;
                    _6969 = 0u;
                    _6970 = 0u;
                }
                else
                {
                    float _933 = max(min(0.0f, 0.0f), min(max(0.0f, 0.0f), 65408.0f));
                    uint _934 = asuint(_933);
                    float _943 = (((931135488u | _934) & 2147483647u) == 0u) ? asfloat(931135488u & _934) : max(1.52587890625e-05f, _933);
                    uint _945 = asuint(_943);
                    float _951 = (((_945 | _934) & 2147483647u) == 0u) ? asfloat(_945 & _934) : max(_943, _933);
                    uint _952 = asuint(_951);
                    uint _960 = asuint((((_952 | _934) & 2147483647u) == 0u) ? asfloat(_952 & _934) : max(_951, _933));
                    uint _964 = (WaveReadLaneFirst(_960) + 125845504u) & 2139095040u;
                    precise float _966 = asfloat(_964) + _933;
                    uint _967 = asuint(_966);
                    uint _971 = WaveReadLaneFirst(_967);
                    uint _980 = (((_971 << 18u) | ((_964 << 4u) + 268435456u)) | (_971 << 9u)) | (_971 & 511u);
                    heap_RWTexture2D_float4(min(asuint(asfloat(table_lists.Load<uint>((min((((_65 + 608u) >> 5u) << 2u), 2147483584u) >> 2u) * 4u))), 999999u))[uint2(_159, _160)] = asfloat(_980).xxxx;
                    _6965 = _967;
                    _6966 = _960;
                    _6967 = _980;
                    _6968 = _980;
                    _6969 = _980;
                    _6970 = _980;
                }
                _1013 = _6965;
                _1014 = _6966;
                _1015 = _6967;
                _1016 = _6968;
                _1017 = _6969;
                _1018 = _6970;
            }
            bool _6975;
            if (_917)
            {
                _6975 = true;
            }
            else
            {
                bool _1019 = 0.0f == _907;
                uint _1104;
                uint _1105;
                uint _1106;
                uint _1107;
                uint _1108;
                uint _1109;
                if (_1019 ? (_676 ? (_675 ? _184 : true) : true) : true)
                {
                    _1104 = _1013;
                    _1105 = _1014;
                    _1106 = _1015;
                    _1107 = _1016;
                    _1108 = _1017;
                    _1109 = _1018;
                }
                else
                {
                    uint _6959;
                    uint _6960;
                    uint _6961;
                    uint _6962;
                    uint _6963;
                    uint _6964;
                    if (asuint(asfloat(heap_ByteAddressBuffer(_113).Load<uint>((min((_112 + 672u), 2147483584u) >> 2u) * 4u))) == 0u)
                    {
                        heap_RWTexture2D_float4(min(asuint(asfloat(table_lists.Load<uint>((min((((_65 + 544u) >> 5u) << 2u), 2147483584u) >> 2u) * 4u))), 999999u))[uint2(_159, _160)] = 0.0f.xxxx;
                        _6959 = _1013;
                        _6960 = _1014;
                        _6961 = 0u;
                        _6962 = 0u;
                        _6963 = 0u;
                        _6964 = 0u;
                    }
                    else
                    {
                        float _1034 = max(min(0.0f, 0.0f), min(max(0.0f, 0.0f), 65408.0f));
                        uint _1035 = asuint(_1034);
                        float _1042 = (((931135488u | _1035) & 2147483647u) == 0u) ? asfloat(931135488u & _1035) : max(1.52587890625e-05f, _1034);
                        uint _1044 = asuint(_1042);
                        float _1050 = (((_1044 | _1035) & 2147483647u) == 0u) ? asfloat(_1044 & _1035) : max(_1042, _1034);
                        uint _1051 = asuint(_1050);
                        uint _1059 = asuint((((_1051 | _1035) & 2147483647u) == 0u) ? asfloat(_1051 & _1035) : max(_1050, _1034));
                        uint _1062 = (WaveReadLaneFirst(_1059) + 125845504u) & 2139095040u;
                        precise float _1064 = asfloat(_1062) + _1034;
                        uint _1065 = asuint(_1064);
                        uint _1068 = WaveReadLaneFirst(_1065);
                        uint _1074 = (((_1068 << 18u) | ((_1062 << 4u) + 268435456u)) | (_1068 << 9u)) | (_1068 & 511u);
                        heap_RWTexture2D_float4(min(asuint(asfloat(table_lists.Load<uint>((min((((_65 + 608u) >> 5u) << 2u), 2147483584u) >> 2u) * 4u))), 999999u))[uint2(_159, _160)] = asfloat(_1074).xxxx;
                        _6959 = _1065;
                        _6960 = _1059;
                        _6961 = _1074;
                        _6962 = _1074;
                        _6963 = _1074;
                        _6964 = _1074;
                    }
                    _1104 = _6959;
                    _1105 = _6960;
                    _1106 = _6961;
                    _1107 = _6962;
                    _1108 = _6963;
                    _1109 = _6964;
                }
                bool _6974;
                if (_1019 ? _677 : false)
                {
                    _6974 = true;
                }
                else
                {
                    uint _1111 = 4294967294u & _160;
                    float _1113 = asfloat(_1107);
                    float _1114 = asfloat(_1106);
                    float4 _1118 = heap_Texture2D_float4(_203).GatherRed(_34, float2(_1113, _1114));
                    uint _1127 = 4294967294u & _159;
                    uint _1131 = min((_112 + 528u), 2147483584u) >> 2u;
                    float2 _1138 = asfloat(uint2(heap_ByteAddressBuffer(_113).Load<uint>((_1131) * 4u), heap_ByteAddressBuffer(_113).Load<uint>((_1131 + 1u) * 4u)));
                    uint _1146 = uint(_262) & 31u;
                    uint _1149 = 1013904223u + (_1111 * 1664525u);
                    float4 _1165 = heap_Texture2D_float4(min(asuint(asfloat(table_lists.Load<uint>((min((((_65 + 64u) >> 5u) << 2u), 2147483584u) >> 2u) * 4u))), 999999u)).GatherRed(_34, float2(_1113, _1114));
                    uint _1174 = (_1109 >> _1146) - _1105;
                    uint _1175 = (_186 >> _1146) - _322;
                    uint _1178 = 1013904223u + ((_1149 + _1127) * 1664525u);
                    uint _1181 = (_1178 * 1664525u) + _1149;
                    uint _1183 = (_1181 >> 16u) ^ _1181;
                    uint _1186 = ((_1178 >> 16u) ^ _1178) + (_1183 * 1664525u);
                    bool _1189 = _148 == _129;
                    uint _1192 = (_1186 * 1664525u) + _1183;
                    bool _1197 = _1019 ? _184 : _904;
                    uint _1199 = ((4294967295u != asuint(_1118.x)) && _1197) ? asuint(_1165.x) : 0u;
                    uint _1204 = ((4294967295u != asuint(_1118.y)) && _1197) ? asuint(_1165.y) : 0u;
                    bool _1208 = _160 == (((((_1192 >> 16u) ^ _1192) + asuint(_1138.y)) & 1u) | _1111);
                    uint _1210 = ((4294967295u != asuint(_1118.z)) && _1197) ? asuint(_1165.z) : 0u;
                    uint _1213 = ((4294967295u != asuint(_1118.w)) && _1197) ? asuint(_1165.w) : 0u;
                    // CGBJ C3NORT glass71: a miss (a distance below 0) reprojects at the pane, not at 10000, where the pane
                    // lies 1 m or more off (tr1fill.hlsli nort_miss_t); a sample of no layer or none valid as the title.
                    uint _1217 = _1197 ? ((0.0f <= asfloat(_1199)) ? _1199 : nort_miss_t(asfloat(_1108))) : 1176256512u;
                    uint _1222 = _1197 ? ((0.0f <= asfloat(_1204)) ? _1204 : nort_miss_t(asfloat(_1108))) : 1176256512u;
                    uint _1226 = _1197 ? ((0.0f <= asfloat(_1210)) ? _1210 : nort_miss_t(asfloat(_1108))) : 1176256512u;
                    uint _1233 = _1217 | _1222;
                    float _1237 = ((_1233 & 2147483647u) == 0u) ? asfloat(_1233) : min(asfloat(_1217), asfloat(_1222));
                    uint _1240 = asuint(_1237) | _1226;
                    float _1244 = ((_1240 & 2147483647u) == 0u) ? asfloat(_1240) : min(_1237, asfloat(_1226));
                    uint _1247 = _1197 ? ((0.0f <= asfloat(_1213)) ? _1213 : nort_miss_t(asfloat(_1108))) : 1176256512u;
                    bool _1248 = _159 == (((((_1186 >> 16u) ^ _1186) + asuint(_1138.x)) & 1u) | _1127);
                    uint _1251 = asuint(_1244) | _1247;
                    float _1256 = asfloat(_1108);
                    precise float _1257 = (((_1251 & 2147483647u) == 0u) ? asfloat(_1251) : min(_1244, asfloat(_1247))) + _1256;
                    bool _1258 = _1189 ? false : true;
                    uint _1301;
                    uint _1302;
                    uint _1303;
                    if (_1248 ? (_1208 ? false : _1258) : _1258)
                    {
                        _1301 = 0u;
                        _1302 = 0u;
                        _1303 = 0u;
                    }
                    else
                    {
                        bool _1261 = _262 ? false : _184;
                        bool _1265 = _1019 ? _1261 : (_676 ? (_675 ? (!_262) : _1261) : _1261);
                        bool _1266 = _1189 && _1265;
                        bool _1277;
                        if (_1248 ? (_1208 ? _1265 : _1266) : _1266)
                        {
                            bool _1274 = _1189 && _1197;
                            _1277 = _1248 ? (_1208 ? _1197 : _1274) : _1274;
                        }
                        else
                        {
                            bool _1270 = _1189 && _1197;
                            _1277 = (0u != _228) && (_1248 ? (_1208 ? _1197 : _1270) : _1270);
                        }
                        uint _1280 = _1277 ? ((_1174 << 3u) + _1175) : _228;
                        uint _1285 = _1277 ? ((_1280 << 3u) + (_1277 ? (_1280 << 2u) : 0u)) : _228;
                        _1301 = _1277 ? _39[(_1285 + 260u) >> 2u] : 0u;
                        _1302 = _1277 ? _39[(_1285 + 264u) >> 2u] : 0u;
                        _1303 = _1277 ? _39[(_1285 + 268u) >> 2u] : 0u;
                    }
                    uint _1304 = 40u + _740;
                    uint _1313 = 44u + _740;
                    uint _1322 = 48u + _740;
                    uint _1331 = 16u + _740;
                    uint _1339 = 20u + _740;
                    uint _1348 = 24u + _740;
                    uint _1356 = 28u + _740;
                    uint _1364 = 32u + _740;
                    uint _1372 = 36u + _740;
                    precise float _1381 = 1.0f - _1114;
                    float _1384 = mad(_1113, 2.0f, -1.0f);
                    float _1386 = asfloat(_1302);
                    bool _1389 = (0.0f < _1386) || (0.0f > _1386);
                    float _1390 = asfloat(_1301);
                    bool _1393 = (0.0f < _1390) || (0.0f > _1390);
                    float _1394 = mad(_1381, 2.0f, -1.0f);
                    float _1396 = asfloat(_1303);
                    bool _1399 = (0.0f < _1396) || (0.0f > _1396);
                    float _1403 = mad(asfloat(heap_ByteAddressBuffer(_729).Load<uint>((min(((_1331 < _740) ? 16u : _1331), 2147483584u) >> 2u) * 4u)), _1384, mad(asfloat(heap_ByteAddressBuffer(_729).Load<uint>((min(((_1339 < _740) ? 20u : _1339), 2147483584u) >> 2u) * 4u)), _1394, asfloat(heap_ByteAddressBuffer(_729).Load<uint>((min(((_1348 < _740) ? 24u : _1348), 2147483584u) >> 2u) * 4u))));
                    float _1404 = mad(asfloat(heap_ByteAddressBuffer(_729).Load<uint>((min(((_1356 < _740) ? 28u : _1356), 2147483584u) >> 2u) * 4u)), _1384, mad(asfloat(heap_ByteAddressBuffer(_729).Load<uint>((min(((_1364 < _740) ? 32u : _1364), 2147483584u) >> 2u) * 4u)), _1394, asfloat(heap_ByteAddressBuffer(_729).Load<uint>((min(((_1372 < _740) ? 36u : _1372), 2147483584u) >> 2u) * 4u))));
                    float _1405 = mad(asfloat(heap_ByteAddressBuffer(_729).Load<uint>((min(((_1304 < _740) ? 40u : _1304), 2147483584u) >> 2u) * 4u)), _1384, mad(_1394, asfloat(heap_ByteAddressBuffer(_729).Load<uint>((min(((_1313 < _740) ? 44u : _1313), 2147483584u) >> 2u) * 4u)), asfloat(heap_ByteAddressBuffer(_729).Load<uint>((min(((_1322 < _740) ? 48u : _1322), 2147483584u) >> 2u) * 4u))));
                    uint _4489;
                    uint _4490;
                    uint _4491;
                    uint _4492;
                    uint _4493;
                    uint _4494;
                    uint _4495;
                    bool _6892;
                    if ((3u < (4294967291u + _260)) ? false : true)
                    {
                        uint _3049 = _164 & 2147483647u;
                        uint _3050 = _3049 - 939524096u;
                        uint _3055 = ((_3050 + 4095u) + ((_3050 >> 13u) & 1u)) >> 13u;
                        uint _3060 = _3049 >> 23u;
                        uint _3061 = 126u - _3060;
                        uint _3063 = (_3061 > 31u) ? 31u : _3061;
                        uint _3067 = (_3060 == 0u) ? 0u : ((_3049 & 8388607u) | 8388608u);
                        uint _3068 = _3067 >> _3063;
                        uint _3069 = _3063 - 1u;
                        uint _3094 = _162 & 2147483647u;
                        uint _3095 = _3094 - 939524096u;
                        uint _3100 = ((_3095 + 4095u) + ((_3095 >> 13u) & 1u)) >> 13u;
                        uint _3105 = _3094 >> 23u;
                        uint _3106 = 126u - _3105;
                        uint _3108 = (_3106 > 31u) ? 31u : _3106;
                        uint _3112 = (_3105 == 0u) ? 0u : ((_3094 & 8388607u) | 8388608u);
                        uint _3113 = _3112 >> _3108;
                        uint _3114 = _3108 - 1u;
                        uint _3140 = (((_1247 & 4294901760u) | ((((_3094 > 2139095040u) ? (((_3094 >> 13u) & 1023u) | 32256u) : ((_3094 < 947912704u) ? (_3113 + (((_3112 >> _3114) & 1u) & (uint((_3112 & ((1u << _3114) - 1u)) != 0u) | (_3113 & 1u)))) : ((_3094 == 2139095040u) ? 31744u : ((_3100 >= 31744u) ? 31744u : _3100)))) | ((_162 >> 16u) & 32768u)) & 65535u)) & 65535u) | ((((_164 & 4294901760u) | ((((_3049 > 2139095040u) ? (((_3049 >> 13u) & 1023u) | 32256u) : ((_3049 < 947912704u) ? (_3068 + (((_3067 >> _3069) & 1u) & (uint((_3067 & ((1u << _3069) - 1u)) != 0u) | (_3068 & 1u)))) : ((_3049 == 2139095040u) ? 31744u : ((_3055 >= 31744u) ? 31744u : _3055)))) | ((_164 >> 16u) & 32768u)) & 65535u)) & 65535u) << 16u);
                        uint _3142;
                        uint _3144;
                        uint _3146;
                        uint _3148;
                        uint _3150;
                        uint _3152;
                        uint _3154;
                        uint _3156;
                        uint _3166;
                        uint _3168;
                        uint _3170;
                        uint _3172;
                        uint _3174;
                        uint _3176;
                        uint _3178;
                        uint _3180;
                        uint _3182;
                        bool _6894;
                        uint _3141 = 4294967295u;
                        uint _3143 = 0u;
                        uint _3145 = 0u;
                        uint _3147 = 0u;
                        uint _3149 = 0u;
                        uint _3151 = 0u;
                        uint _3153 = 0u;
                        uint _3155 = 0u;
                        uint _3157;
                        uint _3159;
                        bool _3163;
                        uint _3164;
                        uint _3165;
                        for (;;)
                        {
                            _3157 = _3141 + _1174;
                            _3159 = (_3141 << 1u) + _1174;
                            _3163 = int((int(_3141) < int(0u)) ? (-_3141) : _3141) > int(0u);
                            _3164 = _3157 << 3u;
                            _3165 = _3159 << 3u;
                            _3166 = 0u;
                            _3168 = 4294967295u;
                            _3170 = _3143;
                            _3172 = _3145;
                            _3174 = _3147;
                            _3176 = _3149;
                            _3178 = _3151;
                            _3180 = _3153;
                            _3182 = _3155;
                            uint _3835;
                            uint _3171;
                            uint _3173;
                            uint _3175;
                            uint _3177;
                            uint _3179;
                            uint _3181;
                            uint _3183;
                            bool _6896;
                            uint _3184;
                            bool _3188;
                            uint _3196;
                            uint _3200;
                            uint _3204;
                            bool _3205;
                            bool _3206;
                            for (;;)
                            {
                                _3184 = _3168 + _1175;
                                _3188 = int((int(_3168) < int(0u)) ? (-_3168) : _3168) > int(0u);
                                uint _3189 = _3184 + _3164;
                                uint _3192 = (_3189 << 3u) + (_3189 << 2u);
                                _3196 = _39[(_3192 + 260u) >> 2u];
                                _3200 = _39[(_3192 + 264u) >> 2u];
                                _3204 = _39[(_3192 + 268u) >> 2u];
                                _3205 = !_3163;
                                _3206 = _3188 ? _3205 : true;
                                uint _3369;
                                uint _3370;
                                uint _3371;
                                uint _3372;
                                uint _3373;
                                if (_3206)
                                {
                                    uint _6954;
                                    uint _6955;
                                    uint _6956;
                                    uint _6957;
                                    uint _6958;
                                    if (_3188 ? false : _3205)
                                    {
                                        _6954 = _3184;
                                        _6955 = _3196;
                                        _6956 = _3200;
                                        _6957 = _3204;
                                        _6958 = _3157;
                                    }
                                    else
                                    {
                                        float _3328 = asfloat(_3200);
                                        float _3332 = asfloat(_3196);
                                        float _3336 = asfloat(_3204);
                                        bool _3342 = ((0.0f < _3336) || (0.0f > _3336)) ? false : (((0.0f < _3332) || (0.0f > _3332)) ? false : (!((0.0f < _3328) || (0.0f > _3328))));
                                        uint _3345 = _3342 ? ((_3168 << 1u) + _1175) : _3184;
                                        uint _3348 = _3342 ? (_3345 + _3165) : _3196;
                                        uint _3353 = _3342 ? ((_3348 << 3u) + (_3342 ? (_3348 << 2u) : _3200)) : _3204;
                                        _6954 = _3345;
                                        _6955 = _3342 ? _39[(_3353 + 260u) >> 2u] : _3196;
                                        _6956 = _3342 ? _39[(_3353 + 264u) >> 2u] : _3200;
                                        _6957 = _3342 ? _39[(_3353 + 268u) >> 2u] : _3204;
                                        _6958 = _3342 ? _3159 : _3157;
                                    }
                                    _3369 = _6954;
                                    _3370 = _6955;
                                    _3371 = _6956;
                                    _3372 = _6957;
                                    _3373 = _6958;
                                }
                                else
                                {
                                    float _3207 = asfloat(_3200);
                                    float _3211 = asfloat(_3196);
                                    float _3215 = asfloat(_3204);
                                    bool _3221 = ((0.0f < _3215) || (0.0f > _3215)) ? false : (((0.0f < _3211) || (0.0f > _3211)) ? false : (!((0.0f < _3207) || (0.0f > _3207))));
                                    uint _3224 = _3221 ? ((_3168 << 1u) + _1175) : _3184;
                                    uint _3227 = _3221 ? (_3224 + _3165) : _3196;
                                    uint _3232 = _3221 ? ((_3227 << 3u) + (_3221 ? (_3227 << 2u) : _3200)) : _3204;
                                    uint _3237 = _3221 ? _39[(_3232 + 260u) >> 2u] : _3196;
                                    uint _3242 = _3221 ? _39[(_3232 + 264u) >> 2u] : _3200;
                                    uint _3247 = _3221 ? _39[(_3232 + 268u) >> 2u] : _3204;
                                    float _3248 = asfloat(_3237);
                                    float _3252 = asfloat(_3242);
                                    float _3256 = asfloat(_3247);
                                    bool _3262 = ((0.0f < _3256) || (0.0f > _3256)) ? false : (((0.0f < _3252) || (0.0f > _3252)) ? false : (!((0.0f < _3248) || (0.0f > _3248))));
                                    uint _3264 = _3262 ? (_3184 + _3165) : _3237;
                                    uint _3271 = _3262 ? ((_3264 << 3u) + (_3262 ? (_3264 << 2u) : _3242)) : _3247;
                                    uint _3276 = _3262 ? _39[(_3271 + 260u) >> 2u] : _3237;
                                    uint _3281 = _3262 ? _39[(_3271 + 264u) >> 2u] : _3242;
                                    uint _3286 = _3262 ? _39[(_3271 + 268u) >> 2u] : _3247;
                                    float _3287 = asfloat(_3276);
                                    float _3291 = asfloat(_3281);
                                    float _3295 = asfloat(_3286);
                                    bool _3301 = ((0.0f < _3295) || (0.0f > _3295)) ? false : (((0.0f < _3291) || (0.0f > _3291)) ? false : (!((0.0f < _3287) || (0.0f > _3287))));
                                    uint _3303 = _3301 ? (_3168 + _3184) : (_3262 ? _3184 : _3224);
                                    uint _3306 = _3301 ? (_3303 + _3164) : _3184;
                                    uint _3311 = _3301 ? ((_3306 << 3u) + (_3301 ? (_3306 << 2u) : _3276)) : _3184;
                                    _3369 = _3303;
                                    _3370 = _3301 ? _39[(_3311 + 260u) >> 2u] : _3276;
                                    _3371 = _3301 ? _39[(_3311 + 264u) >> 2u] : _3281;
                                    _3372 = _3301 ? _39[(_3311 + 268u) >> 2u] : _3286;
                                    _3373 = _3301 ? _3157 : (_3262 ? _3159 : (_3221 ? _3159 : _3157));
                                }
                                float _3374 = asfloat(_3370);
                                float _3378 = asfloat(_3371);
                                float _3382 = asfloat(_3372);
                                if (((0.0f < _3382) || (0.0f > _3382)) ? false : (((0.0f < _3378) || (0.0f > _3378)) ? false : (!((0.0f < _3374) || (0.0f > _3374)))))
                                {
                                    _3144 = _3170;
                                    _3146 = _3172;
                                    _3148 = _3174;
                                    _3150 = _3176;
                                    _3152 = _3178;
                                    _3154 = _3180;
                                    _3156 = _3182;
                                }
                                else
                                {
                                    precise float _3390 = _3378 * _3378;
                                    precise float _3391 = _3382 * _3382;
                                    precise float _3394 = _3374 * _3374;
                                    uint _3396 = (((_3369 + (_3373 << 3u)) << 2u) + 4u) >> 2u;
                                    precise float _3405 = (-0.0f) - spvUnpackHalf2x16(_3140 & 65535u).x;
                                    precise float _3406 = spvUnpackHalf2x16(_39[_3396] & 65535u).x + _3405;
                                    uint _3407 = asuint(_3406);
                                    uint _3410 = _3407 & 2147483647u;
                                    uint _3411 = _3410 - 939524096u;
                                    uint _3416 = ((_3411 + 4095u) + ((_3411 >> 13u) & 1u)) >> 13u;
                                    uint _3421 = _3410 >> 23u;
                                    uint _3422 = 126u - _3421;
                                    uint _3424 = (_3422 > 31u) ? 31u : _3422;
                                    uint _3428 = (_3421 == 0u) ? 0u : ((_3410 & 8388607u) | 8388608u);
                                    uint _3429 = _3428 >> _3424;
                                    uint _3430 = _3424 - 1u;
                                    precise float _3459 = (-0.0f) - spvUnpackHalf2x16((_3140 >> 16u) & 65535u).x;
                                    precise float _3460 = spvUnpackHalf2x16((_39[_3396] >> 16u) & 65535u).x + _3459;
                                    uint _3461 = asuint(_3460);
                                    uint _3464 = _3461 & 2147483647u;
                                    uint _3465 = _3464 - 939524096u;
                                    uint _3470 = ((_3465 + 4095u) + ((_3465 >> 13u) & 1u)) >> 13u;
                                    uint _3475 = _3464 >> 23u;
                                    uint _3476 = 126u - _3475;
                                    uint _3478 = (_3476 > 31u) ? 31u : _3476;
                                    uint _3482 = (_3475 == 0u) ? 0u : ((_3464 & 8388607u) | 8388608u);
                                    uint _3483 = _3482 >> _3478;
                                    uint _3484 = _3478 - 1u;
                                    uint _3506 = ((((_3410 > 2139095040u) ? (((_3410 >> 13u) & 1023u) | 32256u) : ((_3410 < 947912704u) ? (_3429 + (((_3428 >> _3430) & 1u) & (uint((_3428 & ((1u << _3430) - 1u)) != 0u) | (_3429 & 1u)))) : ((_3410 == 2139095040u) ? 31744u : ((_3416 >= 31744u) ? 31744u : _3416)))) | ((_3407 >> 16u) & 32768u)) & 65535u) | (((((_3464 > 2139095040u) ? (((_3464 >> 13u) & 1023u) | 32256u) : ((_3464 < 947912704u) ? (_3483 + (((_3482 >> _3484) & 1u) & (uint((_3482 & ((1u << _3484) - 1u)) != 0u) | (_3483 & 1u)))) : ((_3464 == 2139095040u) ? 31744u : ((_3470 >= 31744u) ? 31744u : _3470)))) | ((_3461 >> 16u) & 32768u)) & 65535u) << 16u);
                                    float2 _3508 = spvUnpackHalf2x16(_3506 & 65535u);
                                    float _3509 = _3508.x;
                                    precise float _3510 = _3509 * _3509;
                                    uint _3511 = asuint(_3510);
                                    uint _3514 = _3511 & 2147483647u;
                                    uint _3515 = _3514 - 939524096u;
                                    uint _3520 = ((_3515 + 4095u) + ((_3515 >> 13u) & 1u)) >> 13u;
                                    uint _3525 = _3514 >> 23u;
                                    uint _3526 = 126u - _3525;
                                    uint _3528 = (_3526 > 31u) ? 31u : _3526;
                                    uint _3532 = (_3525 == 0u) ? 0u : ((_3514 & 8388607u) | 8388608u);
                                    uint _3533 = _3532 >> _3528;
                                    uint _3534 = _3528 - 1u;
                                    float2 _3557 = spvUnpackHalf2x16((_3506 >> 16u) & 65535u);
                                    float _3558 = _3557.x;
                                    precise float _3559 = _3558 * _3558;
                                    uint _3560 = asuint(_3559);
                                    uint _3563 = _3560 & 2147483647u;
                                    uint _3564 = _3563 - 939524096u;
                                    uint _3569 = ((_3564 + 4095u) + ((_3564 >> 13u) & 1u)) >> 13u;
                                    uint _3574 = _3563 >> 23u;
                                    uint _3575 = 126u - _3574;
                                    uint _3577 = (_3575 > 31u) ? 31u : _3575;
                                    uint _3581 = (_3574 == 0u) ? 0u : ((_3563 & 8388607u) | 8388608u);
                                    uint _3582 = _3581 >> _3577;
                                    uint _3583 = _3577 - 1u;
                                    uint _3605 = ((((_3514 > 2139095040u) ? (((_3514 >> 13u) & 1023u) | 32256u) : ((_3514 < 947912704u) ? (_3533 + (((_3532 >> _3534) & 1u) & (uint((_3532 & ((1u << _3534) - 1u)) != 0u) | (_3533 & 1u)))) : ((_3514 == 2139095040u) ? 31744u : ((_3520 >= 31744u) ? 31744u : _3520)))) | ((_3511 >> 16u) & 32768u)) & 65535u) | (((((_3563 > 2139095040u) ? (((_3563 >> 13u) & 1023u) | 32256u) : ((_3563 < 947912704u) ? (_3582 + (((_3581 >> _3583) & 1u) & (uint((_3581 & ((1u << _3583) - 1u)) != 0u) | (_3582 & 1u)))) : ((_3563 == 2139095040u) ? 31744u : ((_3569 >= 31744u) ? 31744u : _3569)))) | ((_3560 >> 16u) & 32768u)) & 65535u) << 16u);
                                    precise float _3613 = spvUnpackHalf2x16(_3605 & 65535u).x + spvUnpackHalf2x16((_3605 >> 16u) & 65535u).x;
                                    uint _3614 = asuint(_3613);
                                    uint _3617 = _3614 & 2147483647u;
                                    uint _3618 = _3617 - 939524096u;
                                    uint _3623 = ((_3618 + 4095u) + ((_3618 >> 13u) & 1u)) >> 13u;
                                    uint _3628 = _3617 >> 23u;
                                    uint _3629 = 126u - _3628;
                                    uint _3631 = (_3629 > 31u) ? 31u : _3629;
                                    uint _3635 = (_3628 == 0u) ? 0u : ((_3617 & 8388607u) | 8388608u);
                                    uint _3636 = _3635 >> _3631;
                                    uint _3637 = _3631 - 1u;
                                    uint _3657 = (((_3617 > 2139095040u) ? (((_3617 >> 13u) & 1023u) | 32256u) : ((_3617 < 947912704u) ? (_3636 + (((_3635 >> _3637) & 1u) & (uint((_3635 & ((1u << _3637) - 1u)) != 0u) | (_3636 & 1u)))) : ((_3617 == 2139095040u) ? 31744u : ((_3623 >= 31744u) ? 31744u : _3623)))) | ((_3614 >> 16u) & 32768u)) & 65535u;
                                    uint _3666 = asuint(mad(spvUnpackHalf2x16(_3657 & 65535u).x, spvUnpackHalf2x16(17664u).x, spvUnpackHalf2x16(15360u).x));
                                    uint _3669 = _3666 & 2147483647u;
                                    uint _3670 = _3669 - 939524096u;
                                    uint _3675 = ((_3670 + 4095u) + ((_3670 >> 13u) & 1u)) >> 13u;
                                    uint _3680 = _3669 >> 23u;
                                    uint _3681 = 126u - _3680;
                                    uint _3683 = (_3681 > 31u) ? 31u : _3681;
                                    uint _3687 = (_3680 == 0u) ? 0u : ((_3669 & 8388607u) | 8388608u);
                                    uint _3688 = _3687 >> _3683;
                                    uint _3689 = _3683 - 1u;
                                    uint _3711 = (_3657 & 4294901760u) | ((((_3669 > 2139095040u) ? (((_3669 >> 13u) & 1023u) | 32256u) : ((_3669 < 947912704u) ? (_3688 + (((_3687 >> _3689) & 1u) & (uint((_3687 & ((1u << _3689) - 1u)) != 0u) | (_3688 & 1u)))) : ((_3669 == 2139095040u) ? 31744u : ((_3675 >= 31744u) ? 31744u : _3675)))) | ((_3666 >> 16u) & 32768u)) & 65535u);
                                    precise float _3715 = 1.0f / spvUnpackHalf2x16(_3711 & 65535u).x;
                                    uint _3716 = asuint(_3715);
                                    uint _3719 = _3716 & 2147483647u;
                                    uint _3720 = _3719 - 939524096u;
                                    uint _3725 = ((_3720 + 4095u) + ((_3720 >> 13u) & 1u)) >> 13u;
                                    uint _3730 = _3719 >> 23u;
                                    uint _3731 = 126u - _3730;
                                    uint _3733 = (_3731 > 31u) ? 31u : _3731;
                                    uint _3737 = (_3730 == 0u) ? 0u : ((_3719 & 8388607u) | 8388608u);
                                    uint _3738 = _3737 >> _3733;
                                    uint _3739 = _3733 - 1u;
                                    uint _3761 = (_3711 & 4294901760u) | ((((_3719 > 2139095040u) ? (((_3719 >> 13u) & 1023u) | 32256u) : ((_3719 < 947912704u) ? (_3738 + (((_3737 >> _3739) & 1u) & (uint((_3737 & ((1u << _3739) - 1u)) != 0u) | (_3738 & 1u)))) : ((_3719 == 2139095040u) ? 31744u : ((_3725 >= 31744u) ? 31744u : _3725)))) | ((_3716 >> 16u) & 32768u)) & 65535u);
                                    float2 _3762 = spvUnpackHalf2x16(_3761);
                                    float _3763 = _3762.x;
                                    precise float _3788 = spvUnpackHalf2x16(_3761 & 65535u).x + spvUnpackHalf2x16(_3182 & 65535u).x;
                                    uint _3789 = asuint(_3788);
                                    uint _3792 = _3789 & 2147483647u;
                                    uint _3793 = _3792 - 939524096u;
                                    uint _3798 = ((_3793 + 4095u) + ((_3793 >> 13u) & 1u)) >> 13u;
                                    uint _3803 = _3792 >> 23u;
                                    uint _3804 = 126u - _3803;
                                    uint _3806 = (_3804 > 31u) ? 31u : _3804;
                                    uint _3810 = (_3803 == 0u) ? 0u : ((_3792 & 8388607u) | 8388608u);
                                    uint _3811 = _3810 >> _3806;
                                    uint _3812 = _3806 - 1u;
                                    _3144 = asuint(mad(_3391, _3763, asfloat(_3170)));
                                    _3146 = asuint(mad(_3763, _3382, asfloat(_3172)));
                                    _3148 = asuint(mad(_3763, _3378, asfloat(_3174)));
                                    _3150 = asuint(mad(_3390, _3763, asfloat(_3176)));
                                    _3152 = asuint(mad(_3394, _3763, asfloat(_3178)));
                                    _3154 = asuint(mad(_3763, _3374, asfloat(_3180)));
                                    _3156 = (_3182 & 4294901760u) | ((((_3792 > 2139095040u) ? (((_3792 >> 13u) & 1023u) | 32256u) : ((_3792 < 947912704u) ? (_3811 + (((_3810 >> _3812) & 1u) & (uint((_3810 & ((1u << _3812) - 1u)) != 0u) | (_3811 & 1u)))) : ((_3792 == 2139095040u) ? 31744u : ((_3798 >= 31744u) ? 31744u : _3798)))) | ((_3789 >> 16u) & 32768u)) & 65535u);
                                }
                                _3835 = _3168 + 1u;
                                if (_3835 == 2u)
                                {
                                    _6896 = false;
                                    break;
                                }
                                uint _3837 = _3835 + _1175;
                                bool _3841 = int((int(_3835) < int(0u)) ? (-_3835) : _3835) > int(0u);
                                uint _3842 = _3837 + _3164;
                                uint _3845 = (_3842 << 3u) + (_3842 << 2u);
                                uint _3847 = (_3845 + 260u) >> 2u;
                                uint _3851 = (_3845 + 264u) >> 2u;
                                uint _3855 = (_3845 + 268u) >> 2u;
                                uint _4021;
                                uint _4022;
                                uint _4023;
                                uint _4024;
                                uint _4025;
                                if (_3841 ? _3205 : true)
                                {
                                    uint _6949;
                                    uint _6950;
                                    uint _6951;
                                    uint _6952;
                                    uint _6953;
                                    if (_3841 ? false : _3205)
                                    {
                                        _6949 = _3837;
                                        _6950 = _39[_3847];
                                        _6951 = _39[_3851];
                                        _6952 = _39[_3855];
                                        _6953 = _3157;
                                    }
                                    else
                                    {
                                        float _3980 = asfloat(_39[_3851]);
                                        float _3984 = asfloat(_39[_3847]);
                                        float _3988 = asfloat(_39[_3855]);
                                        bool _3994 = ((0.0f < _3988) || (0.0f > _3988)) ? false : (((0.0f < _3984) || (0.0f > _3984)) ? false : (!((0.0f < _3980) || (0.0f > _3980))));
                                        uint _3997 = _3994 ? ((_3835 << 1u) + _1175) : _3837;
                                        uint _4000 = _3994 ? (_3997 + _3165) : _39[_3847];
                                        uint _4005 = _3994 ? ((_4000 << 3u) + (_3994 ? (_4000 << 2u) : _39[_3851])) : _39[_3855];
                                        _6949 = _3997;
                                        _6950 = _3994 ? _39[(_4005 + 260u) >> 2u] : _39[_3847];
                                        _6951 = _3994 ? _39[(_4005 + 264u) >> 2u] : _39[_3851];
                                        _6952 = _3994 ? _39[(_4005 + 268u) >> 2u] : _39[_3855];
                                        _6953 = _3994 ? _3159 : _3157;
                                    }
                                    _4021 = _6949;
                                    _4022 = _6950;
                                    _4023 = _6951;
                                    _4024 = _6952;
                                    _4025 = _6953;
                                }
                                else
                                {
                                    float _3859 = asfloat(_39[_3851]);
                                    float _3863 = asfloat(_39[_3847]);
                                    float _3867 = asfloat(_39[_3855]);
                                    bool _3873 = ((0.0f < _3867) || (0.0f > _3867)) ? false : (((0.0f < _3863) || (0.0f > _3863)) ? false : (!((0.0f < _3859) || (0.0f > _3859))));
                                    uint _3876 = _3873 ? ((_3835 << 1u) + _1175) : _3837;
                                    uint _3879 = _3873 ? (_3876 + _3165) : _39[_3847];
                                    uint _3884 = _3873 ? ((_3879 << 3u) + (_3873 ? (_3879 << 2u) : _39[_3851])) : _39[_3855];
                                    uint _3889 = _3873 ? _39[(_3884 + 260u) >> 2u] : _39[_3847];
                                    uint _3894 = _3873 ? _39[(_3884 + 264u) >> 2u] : _39[_3851];
                                    uint _3899 = _3873 ? _39[(_3884 + 268u) >> 2u] : _39[_3855];
                                    float _3900 = asfloat(_3889);
                                    float _3904 = asfloat(_3894);
                                    float _3908 = asfloat(_3899);
                                    bool _3914 = ((0.0f < _3908) || (0.0f > _3908)) ? false : (((0.0f < _3904) || (0.0f > _3904)) ? false : (!((0.0f < _3900) || (0.0f > _3900))));
                                    uint _3916 = _3914 ? (_3837 + _3165) : _3889;
                                    uint _3923 = _3914 ? ((_3916 << 3u) + (_3914 ? (_3916 << 2u) : _3894)) : _3899;
                                    uint _3928 = _3914 ? _39[(_3923 + 260u) >> 2u] : _3889;
                                    uint _3933 = _3914 ? _39[(_3923 + 264u) >> 2u] : _3894;
                                    uint _3938 = _3914 ? _39[(_3923 + 268u) >> 2u] : _3899;
                                    float _3939 = asfloat(_3928);
                                    float _3943 = asfloat(_3933);
                                    float _3947 = asfloat(_3938);
                                    bool _3953 = ((0.0f < _3947) || (0.0f > _3947)) ? false : (((0.0f < _3943) || (0.0f > _3943)) ? false : (!((0.0f < _3939) || (0.0f > _3939))));
                                    uint _3955 = _3953 ? (_3835 + _3837) : (_3914 ? _3837 : _3876);
                                    uint _3958 = _3953 ? (_3955 + _3164) : _3837;
                                    uint _3963 = _3953 ? ((_3958 << 3u) + (_3953 ? (_3958 << 2u) : _3928)) : _3837;
                                    _4021 = _3955;
                                    _4022 = _3953 ? _39[(_3963 + 260u) >> 2u] : _3928;
                                    _4023 = _3953 ? _39[(_3963 + 264u) >> 2u] : _3933;
                                    _4024 = _3953 ? _39[(_3963 + 268u) >> 2u] : _3938;
                                    _4025 = _3953 ? _3157 : (_3914 ? _3159 : (_3873 ? _3159 : _3157));
                                }
                                float _4026 = asfloat(_4022);
                                float _4030 = asfloat(_4023);
                                float _4034 = asfloat(_4024);
                                if (((0.0f < _4034) || (0.0f > _4034)) ? false : (((0.0f < _4030) || (0.0f > _4030)) ? false : (!((0.0f < _4026) || (0.0f > _4026)))))
                                {
                                    _3171 = _3144;
                                    _3173 = _3146;
                                    _3175 = _3148;
                                    _3177 = _3150;
                                    _3179 = _3152;
                                    _3181 = _3154;
                                    _3183 = _3156;
                                }
                                else
                                {
                                    precise float _4042 = _4030 * _4030;
                                    precise float _4043 = _4034 * _4034;
                                    precise float _4046 = _4026 * _4026;
                                    uint _4048 = (((_4021 + (_4025 << 3u)) << 2u) + 4u) >> 2u;
                                    precise float _4057 = (-0.0f) - spvUnpackHalf2x16(_3140 & 65535u).x;
                                    precise float _4058 = spvUnpackHalf2x16(_39[_4048] & 65535u).x + _4057;
                                    uint _4059 = asuint(_4058);
                                    uint _4062 = _4059 & 2147483647u;
                                    uint _4063 = _4062 - 939524096u;
                                    uint _4068 = ((_4063 + 4095u) + ((_4063 >> 13u) & 1u)) >> 13u;
                                    uint _4073 = _4062 >> 23u;
                                    uint _4074 = 126u - _4073;
                                    uint _4076 = (_4074 > 31u) ? 31u : _4074;
                                    uint _4080 = (_4073 == 0u) ? 0u : ((_4062 & 8388607u) | 8388608u);
                                    uint _4081 = _4080 >> _4076;
                                    uint _4082 = _4076 - 1u;
                                    precise float _4111 = (-0.0f) - spvUnpackHalf2x16((_3140 >> 16u) & 65535u).x;
                                    precise float _4112 = spvUnpackHalf2x16((_39[_4048] >> 16u) & 65535u).x + _4111;
                                    uint _4113 = asuint(_4112);
                                    uint _4116 = _4113 & 2147483647u;
                                    uint _4117 = _4116 - 939524096u;
                                    uint _4122 = ((_4117 + 4095u) + ((_4117 >> 13u) & 1u)) >> 13u;
                                    uint _4127 = _4116 >> 23u;
                                    uint _4128 = 126u - _4127;
                                    uint _4130 = (_4128 > 31u) ? 31u : _4128;
                                    uint _4134 = (_4127 == 0u) ? 0u : ((_4116 & 8388607u) | 8388608u);
                                    uint _4135 = _4134 >> _4130;
                                    uint _4136 = _4130 - 1u;
                                    uint _4158 = ((((_4062 > 2139095040u) ? (((_4062 >> 13u) & 1023u) | 32256u) : ((_4062 < 947912704u) ? (_4081 + (((_4080 >> _4082) & 1u) & (uint((_4080 & ((1u << _4082) - 1u)) != 0u) | (_4081 & 1u)))) : ((_4062 == 2139095040u) ? 31744u : ((_4068 >= 31744u) ? 31744u : _4068)))) | ((_4059 >> 16u) & 32768u)) & 65535u) | (((((_4116 > 2139095040u) ? (((_4116 >> 13u) & 1023u) | 32256u) : ((_4116 < 947912704u) ? (_4135 + (((_4134 >> _4136) & 1u) & (uint((_4134 & ((1u << _4136) - 1u)) != 0u) | (_4135 & 1u)))) : ((_4116 == 2139095040u) ? 31744u : ((_4122 >= 31744u) ? 31744u : _4122)))) | ((_4113 >> 16u) & 32768u)) & 65535u) << 16u);
                                    float2 _4160 = spvUnpackHalf2x16(_4158 & 65535u);
                                    float _4161 = _4160.x;
                                    precise float _4162 = _4161 * _4161;
                                    uint _4163 = asuint(_4162);
                                    uint _4166 = _4163 & 2147483647u;
                                    uint _4167 = _4166 - 939524096u;
                                    uint _4172 = ((_4167 + 4095u) + ((_4167 >> 13u) & 1u)) >> 13u;
                                    uint _4177 = _4166 >> 23u;
                                    uint _4178 = 126u - _4177;
                                    uint _4180 = (_4178 > 31u) ? 31u : _4178;
                                    uint _4184 = (_4177 == 0u) ? 0u : ((_4166 & 8388607u) | 8388608u);
                                    uint _4185 = _4184 >> _4180;
                                    uint _4186 = _4180 - 1u;
                                    float2 _4209 = spvUnpackHalf2x16((_4158 >> 16u) & 65535u);
                                    float _4210 = _4209.x;
                                    precise float _4211 = _4210 * _4210;
                                    uint _4212 = asuint(_4211);
                                    uint _4215 = _4212 & 2147483647u;
                                    uint _4216 = _4215 - 939524096u;
                                    uint _4221 = ((_4216 + 4095u) + ((_4216 >> 13u) & 1u)) >> 13u;
                                    uint _4226 = _4215 >> 23u;
                                    uint _4227 = 126u - _4226;
                                    uint _4229 = (_4227 > 31u) ? 31u : _4227;
                                    uint _4233 = (_4226 == 0u) ? 0u : ((_4215 & 8388607u) | 8388608u);
                                    uint _4234 = _4233 >> _4229;
                                    uint _4235 = _4229 - 1u;
                                    uint _4257 = ((((_4166 > 2139095040u) ? (((_4166 >> 13u) & 1023u) | 32256u) : ((_4166 < 947912704u) ? (_4185 + (((_4184 >> _4186) & 1u) & (uint((_4184 & ((1u << _4186) - 1u)) != 0u) | (_4185 & 1u)))) : ((_4166 == 2139095040u) ? 31744u : ((_4172 >= 31744u) ? 31744u : _4172)))) | ((_4163 >> 16u) & 32768u)) & 65535u) | (((((_4215 > 2139095040u) ? (((_4215 >> 13u) & 1023u) | 32256u) : ((_4215 < 947912704u) ? (_4234 + (((_4233 >> _4235) & 1u) & (uint((_4233 & ((1u << _4235) - 1u)) != 0u) | (_4234 & 1u)))) : ((_4215 == 2139095040u) ? 31744u : ((_4221 >= 31744u) ? 31744u : _4221)))) | ((_4212 >> 16u) & 32768u)) & 65535u) << 16u);
                                    precise float _4265 = spvUnpackHalf2x16(_4257 & 65535u).x + spvUnpackHalf2x16((_4257 >> 16u) & 65535u).x;
                                    uint _4266 = asuint(_4265);
                                    uint _4269 = _4266 & 2147483647u;
                                    uint _4270 = _4269 - 939524096u;
                                    uint _4275 = ((_4270 + 4095u) + ((_4270 >> 13u) & 1u)) >> 13u;
                                    uint _4280 = _4269 >> 23u;
                                    uint _4281 = 126u - _4280;
                                    uint _4283 = (_4281 > 31u) ? 31u : _4281;
                                    uint _4287 = (_4280 == 0u) ? 0u : ((_4269 & 8388607u) | 8388608u);
                                    uint _4288 = _4287 >> _4283;
                                    uint _4289 = _4283 - 1u;
                                    uint _4309 = (((_4269 > 2139095040u) ? (((_4269 >> 13u) & 1023u) | 32256u) : ((_4269 < 947912704u) ? (_4288 + (((_4287 >> _4289) & 1u) & (uint((_4287 & ((1u << _4289) - 1u)) != 0u) | (_4288 & 1u)))) : ((_4269 == 2139095040u) ? 31744u : ((_4275 >= 31744u) ? 31744u : _4275)))) | ((_4266 >> 16u) & 32768u)) & 65535u;
                                    uint _4318 = asuint(mad(spvUnpackHalf2x16(_4309 & 65535u).x, spvUnpackHalf2x16(17664u).x, spvUnpackHalf2x16(15360u).x));
                                    uint _4321 = _4318 & 2147483647u;
                                    uint _4322 = _4321 - 939524096u;
                                    uint _4327 = ((_4322 + 4095u) + ((_4322 >> 13u) & 1u)) >> 13u;
                                    uint _4332 = _4321 >> 23u;
                                    uint _4333 = 126u - _4332;
                                    uint _4335 = (_4333 > 31u) ? 31u : _4333;
                                    uint _4339 = (_4332 == 0u) ? 0u : ((_4321 & 8388607u) | 8388608u);
                                    uint _4340 = _4339 >> _4335;
                                    uint _4341 = _4335 - 1u;
                                    uint _4363 = (_4309 & 4294901760u) | ((((_4321 > 2139095040u) ? (((_4321 >> 13u) & 1023u) | 32256u) : ((_4321 < 947912704u) ? (_4340 + (((_4339 >> _4341) & 1u) & (uint((_4339 & ((1u << _4341) - 1u)) != 0u) | (_4340 & 1u)))) : ((_4321 == 2139095040u) ? 31744u : ((_4327 >= 31744u) ? 31744u : _4327)))) | ((_4318 >> 16u) & 32768u)) & 65535u);
                                    precise float _4367 = 1.0f / spvUnpackHalf2x16(_4363 & 65535u).x;
                                    uint _4368 = asuint(_4367);
                                    uint _4371 = _4368 & 2147483647u;
                                    uint _4372 = _4371 - 939524096u;
                                    uint _4377 = ((_4372 + 4095u) + ((_4372 >> 13u) & 1u)) >> 13u;
                                    uint _4382 = _4371 >> 23u;
                                    uint _4383 = 126u - _4382;
                                    uint _4385 = (_4383 > 31u) ? 31u : _4383;
                                    uint _4389 = (_4382 == 0u) ? 0u : ((_4371 & 8388607u) | 8388608u);
                                    uint _4390 = _4389 >> _4385;
                                    uint _4391 = _4385 - 1u;
                                    uint _4413 = (_4363 & 4294901760u) | ((((_4371 > 2139095040u) ? (((_4371 >> 13u) & 1023u) | 32256u) : ((_4371 < 947912704u) ? (_4390 + (((_4389 >> _4391) & 1u) & (uint((_4389 & ((1u << _4391) - 1u)) != 0u) | (_4390 & 1u)))) : ((_4371 == 2139095040u) ? 31744u : ((_4377 >= 31744u) ? 31744u : _4377)))) | ((_4368 >> 16u) & 32768u)) & 65535u);
                                    float2 _4414 = spvUnpackHalf2x16(_4413);
                                    float _4415 = _4414.x;
                                    precise float _4440 = spvUnpackHalf2x16(_4413 & 65535u).x + spvUnpackHalf2x16(_3156 & 65535u).x;
                                    uint _4441 = asuint(_4440);
                                    uint _4444 = _4441 & 2147483647u;
                                    uint _4445 = _4444 - 939524096u;
                                    uint _4450 = ((_4445 + 4095u) + ((_4445 >> 13u) & 1u)) >> 13u;
                                    uint _4455 = _4444 >> 23u;
                                    uint _4456 = 126u - _4455;
                                    uint _4458 = (_4456 > 31u) ? 31u : _4456;
                                    uint _4462 = (_4455 == 0u) ? 0u : ((_4444 & 8388607u) | 8388608u);
                                    uint _4463 = _4462 >> _4458;
                                    uint _4464 = _4458 - 1u;
                                    _3171 = asuint(mad(_4043, _4415, asfloat(_3144)));
                                    _3173 = asuint(mad(_4415, _4034, asfloat(_3146)));
                                    _3175 = asuint(mad(_4415, _4030, asfloat(_3148)));
                                    _3177 = asuint(mad(_4042, _4415, asfloat(_3150)));
                                    _3179 = asuint(mad(_4046, _4415, asfloat(_3152)));
                                    _3181 = asuint(mad(_4415, _4026, asfloat(_3154)));
                                    _3183 = (_3156 & 4294901760u) | ((((_4444 > 2139095040u) ? (((_4444 >> 13u) & 1023u) | 32256u) : ((_4444 < 947912704u) ? (_4463 + (((_4462 >> _4464) & 1u) & (uint((_4462 & ((1u << _4464) - 1u)) != 0u) | (_4463 & 1u)))) : ((_4444 == 2139095040u) ? 31744u : ((_4450 >= 31744u) ? 31744u : _4450)))) | ((_4441 >> 16u) & 32768u)) & 65535u);
                                }
                                uint _3167 = _3166 + 1u;
                                if (_3167 < 4096u)
                                {
                                    _3166 = _3167;
                                    _3168 = _3835 + 1u;
                                    _3170 = _3171;
                                    _3172 = _3173;
                                    _3174 = _3175;
                                    _3176 = _3177;
                                    _3178 = _3179;
                                    _3180 = _3181;
                                    _3182 = _3183;
                                    continue;
                                }
                                else
                                {
                                    _6896 = true;
                                    break;
                                }
                            }
                            if (_6896)
                            {
                                _6894 = false;
                                break;
                            }
                            _3142 = _3141 + 1u;
                            if (_3142 == 2u)
                            {
                                _6894 = true;
                                break;
                            }
                            else
                            {
                                _3141 = _3142;
                                _3143 = _3144;
                                _3145 = _3146;
                                _3147 = _3148;
                                _3149 = _3150;
                                _3151 = _3152;
                                _3153 = _3154;
                                _3155 = _3156;
                                continue;
                            }
                        }
                        uint _6942;
                        uint _6943;
                        uint _6944;
                        uint _6945;
                        uint _6946;
                        uint _6947;
                        uint _6948;
                        bool _6976;
                        if (_6894)
                        {
                            _6942 = _3144;
                            _6943 = _3146;
                            _6944 = _3148;
                            _6945 = _3150;
                            _6946 = _3152;
                            _6947 = _3154;
                            _6948 = _3156;
                            _6976 = true;
                        }
                        else
                        {
                            _6942 = _4576;
                            _6943 = _4576;
                            _6944 = _4576;
                            _6945 = _4576;
                            _6946 = _4576;
                            _6947 = _4576;
                            _6948 = _4576;
                            _6976 = false;
                        }
                        _4489 = _6942;
                        _4490 = _6943;
                        _4491 = _6944;
                        _4492 = _6945;
                        _4493 = _6946;
                        _4494 = _6947;
                        _4495 = _6948;
                        _6892 = _6976;
                    }
                    else
                    {
                        uint _1416 = _164 & 2147483647u;
                        uint _1417 = _1416 - 939524096u;
                        uint _1422 = ((_1417 + 4095u) + ((_1417 >> 13u) & 1u)) >> 13u;
                        uint _1427 = _1416 >> 23u;
                        uint _1428 = 126u - _1427;
                        uint _1430 = (_1428 > 31u) ? 31u : _1428;
                        uint _1434 = (_1427 == 0u) ? 0u : ((_1416 & 8388607u) | 8388608u);
                        uint _1435 = _1434 >> _1430;
                        uint _1436 = _1430 - 1u;
                        float _1464 = float((63u & (asuint(asfloat(heap_ByteAddressBuffer(_113).Load<uint>((min((_112 + 384u), 2147483584u) >> 2u) * 4u))) + _159)) & 255u);
                        float _1465 = mad(5.588237762451171875f, _1464, -1.0f);
                        precise float _1467 = 5.588237762451171875f * _1464;
                        bool _1468 = _1464 == 0.0f;
                        float _1469 = _1468 ? 0.0f : _1467;
                        precise float _1470 = 0.0326193831861019134521484375f * _1464;
                        float _1472 = _1468 ? 0.0f : _1470;
                        float _1473 = mad(5.588237762451171875f, _1464, 1.0f);
                        precise float _1474 = 0.005837149918079376220703125f * _1465;
                        float _1477 = (_1465 == 0.0f) ? 0.0f : _1474;
                        precise float _1478 = 0.005837149918079376220703125f * _1473;
                        float _1480 = (_1473 == 0.0f) ? 0.0f : _1478;
                        uint _1483 = _162 & 2147483647u;
                        uint _1484 = _1483 - 939524096u;
                        uint _1489 = ((_1484 + 4095u) + ((_1484 >> 13u) & 1u)) >> 13u;
                        uint _1494 = _1483 >> 23u;
                        uint _1495 = 126u - _1494;
                        uint _1497 = (_1495 > 31u) ? 31u : _1495;
                        uint _1501 = (_1494 == 0u) ? 0u : ((_1483 & 8388607u) | 8388608u);
                        uint _1502 = _1501 >> _1497;
                        uint _1503 = _1497 - 1u;
                        uint _1529 = (((_162 & 4294901760u) | ((((_1483 > 2139095040u) ? (((_1483 >> 13u) & 1023u) | 32256u) : ((_1483 < 947912704u) ? (_1502 + (((_1501 >> _1503) & 1u) & (uint((_1501 & ((1u << _1503) - 1u)) != 0u) | (_1502 & 1u)))) : ((_1483 == 2139095040u) ? 31744u : ((_1489 >= 31744u) ? 31744u : _1489)))) | ((_162 >> 16u) & 32768u)) & 65535u)) & 65535u) | ((((_164 & 4294901760u) | ((((_1416 > 2139095040u) ? (((_1416 >> 13u) & 1023u) | 32256u) : ((_1416 < 947912704u) ? (_1435 + (((_1434 >> _1436) & 1u) & (uint((_1434 & ((1u << _1436) - 1u)) != 0u) | (_1435 & 1u)))) : ((_1416 == 2139095040u) ? 31744u : ((_1422 >= 31744u) ? 31744u : _1422)))) | ((_164 >> 16u) & 32768u)) & 65535u)) & 65535u) << 16u);
                        uint _1533;
                        uint _1535;
                        uint _1537;
                        uint _1539;
                        uint _1541;
                        uint _1543;
                        uint _1545;
                        uint _1530 = 4294967295u;
                        uint _1532 = 0u;
                        uint _1534 = 0u;
                        uint _1536 = 0u;
                        uint _1538 = 0u;
                        uint _1540 = 0u;
                        uint _1542 = 0u;
                        uint _1544 = 0u;
                        for (;;)
                        {
                            uint _1565;
                            uint _1566;
                            if (_262)
                            {
                                precise float _1547 = _1469 + float(int(_1530));
                                float _1550 = frac(mad(0.067110560834407806396484375f, _1547, _1477));
                                float _1552 = (_1550 >= 1.0f) ? 0.999999940395355224609375f : _1550;
                                precise float _1554 = 52.98291778564453125f * _1552;
                                float _1558 = frac((_1552 == 0.0f) ? 0.0f : _1554);
                                uint _1562 = (0.5f < ((_1558 >= 1.0f) ? 0.999999940395355224609375f : _1558)) ? 1u : 2u;
                                _1565 = _1562 * _1530;
                                _1566 = -_1562;
                            }
                            else
                            {
                                _1565 = _1530;
                                _1566 = 4294967295u;
                            }
                            uint _1570 = (_1566 + _1175) + ((_1565 + _1174) << 3u);
                            uint _1571 = _1570 << 2u;
                            uint _1573 = (_1570 << 3u) + _1571;
                            float _1586 = asfloat(_39[(_1573 + 260u) >> 2u]);
                            float _1590 = asfloat(_39[(_1573 + 264u) >> 2u]);
                            float _1594 = asfloat(_39[(_1573 + 268u) >> 2u]);
                            uint _2046;
                            uint _2047;
                            uint _2048;
                            uint _2049;
                            uint _2050;
                            uint _2051;
                            uint _2052;
                            if (((0.0f < _1594) || (0.0f > _1594)) ? false : (((0.0f < _1590) || (0.0f > _1590)) ? false : (!((0.0f < _1586) || (0.0f > _1586)))))
                            {
                                _2046 = _1532;
                                _2047 = _1534;
                                _2048 = _1536;
                                _2049 = _1538;
                                _2050 = _1540;
                                _2051 = _1542;
                                _2052 = _1544;
                            }
                            else
                            {
                                precise float _1601 = _1586 * _1586;
                                precise float _1602 = _1590 * _1590;
                                precise float _1603 = _1594 * _1594;
                                uint _1605 = (_1571 + 4u) >> 2u;
                                precise float _1614 = (-0.0f) - spvUnpackHalf2x16(_1529 & 65535u).x;
                                precise float _1615 = spvUnpackHalf2x16(_39[_1605] & 65535u).x + _1614;
                                uint _1616 = asuint(_1615);
                                uint _1619 = _1616 & 2147483647u;
                                uint _1620 = _1619 - 939524096u;
                                uint _1625 = ((_1620 + 4095u) + ((_1620 >> 13u) & 1u)) >> 13u;
                                uint _1630 = _1619 >> 23u;
                                uint _1631 = 126u - _1630;
                                uint _1633 = (_1631 > 31u) ? 31u : _1631;
                                uint _1637 = (_1630 == 0u) ? 0u : ((_1619 & 8388607u) | 8388608u);
                                uint _1638 = _1637 >> _1633;
                                uint _1639 = _1633 - 1u;
                                precise float _1668 = (-0.0f) - spvUnpackHalf2x16((_1529 >> 16u) & 65535u).x;
                                precise float _1669 = spvUnpackHalf2x16((_39[_1605] >> 16u) & 65535u).x + _1668;
                                uint _1670 = asuint(_1669);
                                uint _1673 = _1670 & 2147483647u;
                                uint _1674 = _1673 - 939524096u;
                                uint _1679 = ((_1674 + 4095u) + ((_1674 >> 13u) & 1u)) >> 13u;
                                uint _1684 = _1673 >> 23u;
                                uint _1685 = 126u - _1684;
                                uint _1687 = (_1685 > 31u) ? 31u : _1685;
                                uint _1691 = (_1684 == 0u) ? 0u : ((_1673 & 8388607u) | 8388608u);
                                uint _1692 = _1691 >> _1687;
                                uint _1693 = _1687 - 1u;
                                uint _1715 = ((((_1619 > 2139095040u) ? (((_1619 >> 13u) & 1023u) | 32256u) : ((_1619 < 947912704u) ? (_1638 + (((_1637 >> _1639) & 1u) & (uint((_1637 & ((1u << _1639) - 1u)) != 0u) | (_1638 & 1u)))) : ((_1619 == 2139095040u) ? 31744u : ((_1625 >= 31744u) ? 31744u : _1625)))) | ((_1616 >> 16u) & 32768u)) & 65535u) | (((((_1673 > 2139095040u) ? (((_1673 >> 13u) & 1023u) | 32256u) : ((_1673 < 947912704u) ? (_1692 + (((_1691 >> _1693) & 1u) & (uint((_1691 & ((1u << _1693) - 1u)) != 0u) | (_1692 & 1u)))) : ((_1673 == 2139095040u) ? 31744u : ((_1679 >= 31744u) ? 31744u : _1679)))) | ((_1670 >> 16u) & 32768u)) & 65535u) << 16u);
                                float2 _1717 = spvUnpackHalf2x16(_1715 & 65535u);
                                float _1718 = _1717.x;
                                precise float _1719 = _1718 * _1718;
                                uint _1720 = asuint(_1719);
                                uint _1723 = _1720 & 2147483647u;
                                uint _1724 = _1723 - 939524096u;
                                uint _1729 = ((_1724 + 4095u) + ((_1724 >> 13u) & 1u)) >> 13u;
                                uint _1734 = _1723 >> 23u;
                                uint _1735 = 126u - _1734;
                                uint _1737 = (_1735 > 31u) ? 31u : _1735;
                                uint _1741 = (_1734 == 0u) ? 0u : ((_1723 & 8388607u) | 8388608u);
                                uint _1742 = _1741 >> _1737;
                                uint _1743 = _1737 - 1u;
                                float2 _1766 = spvUnpackHalf2x16((_1715 >> 16u) & 65535u);
                                float _1767 = _1766.x;
                                precise float _1768 = _1767 * _1767;
                                uint _1769 = asuint(_1768);
                                uint _1772 = _1769 & 2147483647u;
                                uint _1773 = _1772 - 939524096u;
                                uint _1778 = ((_1773 + 4095u) + ((_1773 >> 13u) & 1u)) >> 13u;
                                uint _1783 = _1772 >> 23u;
                                uint _1784 = 126u - _1783;
                                uint _1786 = (_1784 > 31u) ? 31u : _1784;
                                uint _1790 = (_1783 == 0u) ? 0u : ((_1772 & 8388607u) | 8388608u);
                                uint _1791 = _1790 >> _1786;
                                uint _1792 = _1786 - 1u;
                                uint _1814 = ((((_1723 > 2139095040u) ? (((_1723 >> 13u) & 1023u) | 32256u) : ((_1723 < 947912704u) ? (_1742 + (((_1741 >> _1743) & 1u) & (uint((_1741 & ((1u << _1743) - 1u)) != 0u) | (_1742 & 1u)))) : ((_1723 == 2139095040u) ? 31744u : ((_1729 >= 31744u) ? 31744u : _1729)))) | ((_1720 >> 16u) & 32768u)) & 65535u) | (((((_1772 > 2139095040u) ? (((_1772 >> 13u) & 1023u) | 32256u) : ((_1772 < 947912704u) ? (_1791 + (((_1790 >> _1792) & 1u) & (uint((_1790 & ((1u << _1792) - 1u)) != 0u) | (_1791 & 1u)))) : ((_1772 == 2139095040u) ? 31744u : ((_1778 >= 31744u) ? 31744u : _1778)))) | ((_1769 >> 16u) & 32768u)) & 65535u) << 16u);
                                precise float _1822 = spvUnpackHalf2x16(_1814 & 65535u).x + spvUnpackHalf2x16((_1814 >> 16u) & 65535u).x;
                                uint _1823 = asuint(_1822);
                                uint _1826 = _1823 & 2147483647u;
                                uint _1827 = _1826 - 939524096u;
                                uint _1832 = ((_1827 + 4095u) + ((_1827 >> 13u) & 1u)) >> 13u;
                                uint _1837 = _1826 >> 23u;
                                uint _1838 = 126u - _1837;
                                uint _1840 = (_1838 > 31u) ? 31u : _1838;
                                uint _1844 = (_1837 == 0u) ? 0u : ((_1826 & 8388607u) | 8388608u);
                                uint _1845 = _1844 >> _1840;
                                uint _1846 = _1840 - 1u;
                                uint _1866 = (((_1826 > 2139095040u) ? (((_1826 >> 13u) & 1023u) | 32256u) : ((_1826 < 947912704u) ? (_1845 + (((_1844 >> _1846) & 1u) & (uint((_1844 & ((1u << _1846) - 1u)) != 0u) | (_1845 & 1u)))) : ((_1826 == 2139095040u) ? 31744u : ((_1832 >= 31744u) ? 31744u : _1832)))) | ((_1823 >> 16u) & 32768u)) & 65535u;
                                uint _1877 = asuint(mad(spvUnpackHalf2x16(_1866 & 65535u).x, spvUnpackHalf2x16(17664u).x, spvUnpackHalf2x16(15360u).x));
                                uint _1880 = _1877 & 2147483647u;
                                uint _1881 = _1880 - 939524096u;
                                uint _1886 = ((_1881 + 4095u) + ((_1881 >> 13u) & 1u)) >> 13u;
                                uint _1891 = _1880 >> 23u;
                                uint _1892 = 126u - _1891;
                                uint _1894 = (_1892 > 31u) ? 31u : _1892;
                                uint _1898 = (_1891 == 0u) ? 0u : ((_1880 & 8388607u) | 8388608u);
                                uint _1899 = _1898 >> _1894;
                                uint _1900 = _1894 - 1u;
                                uint _1922 = (_1866 & 4294901760u) | ((((_1880 > 2139095040u) ? (((_1880 >> 13u) & 1023u) | 32256u) : ((_1880 < 947912704u) ? (_1899 + (((_1898 >> _1900) & 1u) & (uint((_1898 & ((1u << _1900) - 1u)) != 0u) | (_1899 & 1u)))) : ((_1880 == 2139095040u) ? 31744u : ((_1886 >= 31744u) ? 31744u : _1886)))) | ((_1877 >> 16u) & 32768u)) & 65535u);
                                precise float _1926 = 1.0f / spvUnpackHalf2x16(_1922 & 65535u).x;
                                uint _1927 = asuint(_1926);
                                uint _1930 = _1927 & 2147483647u;
                                uint _1931 = _1930 - 939524096u;
                                uint _1936 = ((_1931 + 4095u) + ((_1931 >> 13u) & 1u)) >> 13u;
                                uint _1941 = _1930 >> 23u;
                                uint _1942 = 126u - _1941;
                                uint _1944 = (_1942 > 31u) ? 31u : _1942;
                                uint _1948 = (_1941 == 0u) ? 0u : ((_1930 & 8388607u) | 8388608u);
                                uint _1949 = _1948 >> _1944;
                                uint _1950 = _1944 - 1u;
                                uint _1972 = (_1922 & 4294901760u) | ((((_1930 > 2139095040u) ? (((_1930 >> 13u) & 1023u) | 32256u) : ((_1930 < 947912704u) ? (_1949 + (((_1948 >> _1950) & 1u) & (uint((_1948 & ((1u << _1950) - 1u)) != 0u) | (_1949 & 1u)))) : ((_1930 == 2139095040u) ? 31744u : ((_1936 >= 31744u) ? 31744u : _1936)))) | ((_1927 >> 16u) & 32768u)) & 65535u);
                                float2 _1973 = spvUnpackHalf2x16(_1972);
                                float _1974 = _1973.x;
                                precise float _1999 = spvUnpackHalf2x16(_1972 & 65535u).x + spvUnpackHalf2x16(_1544 & 65535u).x;
                                uint _2000 = asuint(_1999);
                                uint _2003 = _2000 & 2147483647u;
                                uint _2004 = _2003 - 939524096u;
                                uint _2009 = ((_2004 + 4095u) + ((_2004 >> 13u) & 1u)) >> 13u;
                                uint _2014 = _2003 >> 23u;
                                uint _2015 = 126u - _2014;
                                uint _2017 = (_2015 > 31u) ? 31u : _2015;
                                uint _2021 = (_2014 == 0u) ? 0u : ((_2003 & 8388607u) | 8388608u);
                                uint _2022 = _2021 >> _2017;
                                uint _2023 = _2017 - 1u;
                                _2046 = asuint(mad(_1603, _1974, asfloat(_1532)));
                                _2047 = asuint(mad(_1974, _1594, asfloat(_1534)));
                                _2048 = asuint(mad(_1974, _1590, asfloat(_1536)));
                                _2049 = asuint(mad(_1602, _1974, asfloat(_1538)));
                                _2050 = asuint(mad(_1601, _1974, asfloat(_1540)));
                                _2051 = asuint(mad(_1974, _1586, asfloat(_1542)));
                                _2052 = (_1544 & 4294901760u) | ((((_2003 > 2139095040u) ? (((_2003 >> 13u) & 1023u) | 32256u) : ((_2003 < 947912704u) ? (_2022 + (((_2021 >> _2023) & 1u) & (uint((_2021 & ((1u << _2023) - 1u)) != 0u) | (_2022 & 1u)))) : ((_2003 == 2139095040u) ? 31744u : ((_2009 >= 31744u) ? 31744u : _2009)))) | ((_2000 >> 16u) & 32768u)) & 65535u);
                            }
                            uint _2068;
                            if (_262)
                            {
                                precise float _2054 = _1469 + float(int(_1530));
                                float _2056 = frac(mad(0.067110560834407806396484375f, _2054, _1472));
                                float _2058 = (_2056 >= 1.0f) ? 0.999999940395355224609375f : _2056;
                                precise float _2059 = 52.98291778564453125f * _2058;
                                float _2062 = frac((_2058 == 0.0f) ? 0.0f : _2059);
                                _2068 = ((0.5f < ((_2062 >= 1.0f) ? 0.999999940395355224609375f : _2062)) ? 1u : 2u) * _1530;
                            }
                            else
                            {
                                _2068 = _1530;
                            }
                            uint _2071 = ((_2068 + _1174) << 3u) + _1175;
                            uint _2072 = _2071 << 2u;
                            uint _2074 = (_2071 << 3u) + _2072;
                            float _2087 = asfloat(_39[(_2074 + 260u) >> 2u]);
                            float _2091 = asfloat(_39[(_2074 + 264u) >> 2u]);
                            float _2095 = asfloat(_39[(_2074 + 268u) >> 2u]);
                            uint _2545;
                            uint _2546;
                            uint _2547;
                            uint _2548;
                            uint _2549;
                            uint _2550;
                            uint _2551;
                            if (((0.0f < _2095) || (0.0f > _2095)) ? false : (((0.0f < _2091) || (0.0f > _2091)) ? false : (!((0.0f < _2087) || (0.0f > _2087)))))
                            {
                                _2545 = _2046;
                                _2546 = _2047;
                                _2547 = _2048;
                                _2548 = _2049;
                                _2549 = _2050;
                                _2550 = _2051;
                                _2551 = _2052;
                            }
                            else
                            {
                                precise float _2102 = _2087 * _2087;
                                precise float _2103 = _2091 * _2091;
                                precise float _2104 = _2095 * _2095;
                                uint _2106 = (_2072 + 4u) >> 2u;
                                precise float _2115 = (-0.0f) - spvUnpackHalf2x16(_1529 & 65535u).x;
                                precise float _2116 = spvUnpackHalf2x16(_39[_2106] & 65535u).x + _2115;
                                uint _2117 = asuint(_2116);
                                uint _2120 = _2117 & 2147483647u;
                                uint _2121 = _2120 - 939524096u;
                                uint _2126 = ((_2121 + 4095u) + ((_2121 >> 13u) & 1u)) >> 13u;
                                uint _2131 = _2120 >> 23u;
                                uint _2132 = 126u - _2131;
                                uint _2134 = (_2132 > 31u) ? 31u : _2132;
                                uint _2138 = (_2131 == 0u) ? 0u : ((_2120 & 8388607u) | 8388608u);
                                uint _2139 = _2138 >> _2134;
                                uint _2140 = _2134 - 1u;
                                precise float _2169 = (-0.0f) - spvUnpackHalf2x16((_1529 >> 16u) & 65535u).x;
                                precise float _2170 = spvUnpackHalf2x16((_39[_2106] >> 16u) & 65535u).x + _2169;
                                uint _2171 = asuint(_2170);
                                uint _2174 = _2171 & 2147483647u;
                                uint _2175 = _2174 - 939524096u;
                                uint _2180 = ((_2175 + 4095u) + ((_2175 >> 13u) & 1u)) >> 13u;
                                uint _2185 = _2174 >> 23u;
                                uint _2186 = 126u - _2185;
                                uint _2188 = (_2186 > 31u) ? 31u : _2186;
                                uint _2192 = (_2185 == 0u) ? 0u : ((_2174 & 8388607u) | 8388608u);
                                uint _2193 = _2192 >> _2188;
                                uint _2194 = _2188 - 1u;
                                uint _2216 = ((((_2120 > 2139095040u) ? (((_2120 >> 13u) & 1023u) | 32256u) : ((_2120 < 947912704u) ? (_2139 + (((_2138 >> _2140) & 1u) & (uint((_2138 & ((1u << _2140) - 1u)) != 0u) | (_2139 & 1u)))) : ((_2120 == 2139095040u) ? 31744u : ((_2126 >= 31744u) ? 31744u : _2126)))) | ((_2117 >> 16u) & 32768u)) & 65535u) | (((((_2174 > 2139095040u) ? (((_2174 >> 13u) & 1023u) | 32256u) : ((_2174 < 947912704u) ? (_2193 + (((_2192 >> _2194) & 1u) & (uint((_2192 & ((1u << _2194) - 1u)) != 0u) | (_2193 & 1u)))) : ((_2174 == 2139095040u) ? 31744u : ((_2180 >= 31744u) ? 31744u : _2180)))) | ((_2171 >> 16u) & 32768u)) & 65535u) << 16u);
                                float2 _2218 = spvUnpackHalf2x16(_2216 & 65535u);
                                float _2219 = _2218.x;
                                precise float _2220 = _2219 * _2219;
                                uint _2221 = asuint(_2220);
                                uint _2224 = _2221 & 2147483647u;
                                uint _2225 = _2224 - 939524096u;
                                uint _2230 = ((_2225 + 4095u) + ((_2225 >> 13u) & 1u)) >> 13u;
                                uint _2235 = _2224 >> 23u;
                                uint _2236 = 126u - _2235;
                                uint _2238 = (_2236 > 31u) ? 31u : _2236;
                                uint _2242 = (_2235 == 0u) ? 0u : ((_2224 & 8388607u) | 8388608u);
                                uint _2243 = _2242 >> _2238;
                                uint _2244 = _2238 - 1u;
                                float2 _2267 = spvUnpackHalf2x16((_2216 >> 16u) & 65535u);
                                float _2268 = _2267.x;
                                precise float _2269 = _2268 * _2268;
                                uint _2270 = asuint(_2269);
                                uint _2273 = _2270 & 2147483647u;
                                uint _2274 = _2273 - 939524096u;
                                uint _2279 = ((_2274 + 4095u) + ((_2274 >> 13u) & 1u)) >> 13u;
                                uint _2284 = _2273 >> 23u;
                                uint _2285 = 126u - _2284;
                                uint _2287 = (_2285 > 31u) ? 31u : _2285;
                                uint _2291 = (_2284 == 0u) ? 0u : ((_2273 & 8388607u) | 8388608u);
                                uint _2292 = _2291 >> _2287;
                                uint _2293 = _2287 - 1u;
                                uint _2315 = ((((_2224 > 2139095040u) ? (((_2224 >> 13u) & 1023u) | 32256u) : ((_2224 < 947912704u) ? (_2243 + (((_2242 >> _2244) & 1u) & (uint((_2242 & ((1u << _2244) - 1u)) != 0u) | (_2243 & 1u)))) : ((_2224 == 2139095040u) ? 31744u : ((_2230 >= 31744u) ? 31744u : _2230)))) | ((_2221 >> 16u) & 32768u)) & 65535u) | (((((_2273 > 2139095040u) ? (((_2273 >> 13u) & 1023u) | 32256u) : ((_2273 < 947912704u) ? (_2292 + (((_2291 >> _2293) & 1u) & (uint((_2291 & ((1u << _2293) - 1u)) != 0u) | (_2292 & 1u)))) : ((_2273 == 2139095040u) ? 31744u : ((_2279 >= 31744u) ? 31744u : _2279)))) | ((_2270 >> 16u) & 32768u)) & 65535u) << 16u);
                                precise float _2323 = spvUnpackHalf2x16(_2315 & 65535u).x + spvUnpackHalf2x16((_2315 >> 16u) & 65535u).x;
                                uint _2324 = asuint(_2323);
                                uint _2327 = _2324 & 2147483647u;
                                uint _2328 = _2327 - 939524096u;
                                uint _2333 = ((_2328 + 4095u) + ((_2328 >> 13u) & 1u)) >> 13u;
                                uint _2338 = _2327 >> 23u;
                                uint _2339 = 126u - _2338;
                                uint _2341 = (_2339 > 31u) ? 31u : _2339;
                                uint _2345 = (_2338 == 0u) ? 0u : ((_2327 & 8388607u) | 8388608u);
                                uint _2346 = _2345 >> _2341;
                                uint _2347 = _2341 - 1u;
                                uint _2367 = (((_2327 > 2139095040u) ? (((_2327 >> 13u) & 1023u) | 32256u) : ((_2327 < 947912704u) ? (_2346 + (((_2345 >> _2347) & 1u) & (uint((_2345 & ((1u << _2347) - 1u)) != 0u) | (_2346 & 1u)))) : ((_2327 == 2139095040u) ? 31744u : ((_2333 >= 31744u) ? 31744u : _2333)))) | ((_2324 >> 16u) & 32768u)) & 65535u;
                                uint _2376 = asuint(mad(spvUnpackHalf2x16(_2367 & 65535u).x, spvUnpackHalf2x16(17664u).x, spvUnpackHalf2x16(15360u).x));
                                uint _2379 = _2376 & 2147483647u;
                                uint _2380 = _2379 - 939524096u;
                                uint _2385 = ((_2380 + 4095u) + ((_2380 >> 13u) & 1u)) >> 13u;
                                uint _2390 = _2379 >> 23u;
                                uint _2391 = 126u - _2390;
                                uint _2393 = (_2391 > 31u) ? 31u : _2391;
                                uint _2397 = (_2390 == 0u) ? 0u : ((_2379 & 8388607u) | 8388608u);
                                uint _2398 = _2397 >> _2393;
                                uint _2399 = _2393 - 1u;
                                uint _2421 = (_2367 & 4294901760u) | ((((_2379 > 2139095040u) ? (((_2379 >> 13u) & 1023u) | 32256u) : ((_2379 < 947912704u) ? (_2398 + (((_2397 >> _2399) & 1u) & (uint((_2397 & ((1u << _2399) - 1u)) != 0u) | (_2398 & 1u)))) : ((_2379 == 2139095040u) ? 31744u : ((_2385 >= 31744u) ? 31744u : _2385)))) | ((_2376 >> 16u) & 32768u)) & 65535u);
                                precise float _2425 = 1.0f / spvUnpackHalf2x16(_2421 & 65535u).x;
                                uint _2426 = asuint(_2425);
                                uint _2429 = _2426 & 2147483647u;
                                uint _2430 = _2429 - 939524096u;
                                uint _2435 = ((_2430 + 4095u) + ((_2430 >> 13u) & 1u)) >> 13u;
                                uint _2440 = _2429 >> 23u;
                                uint _2441 = 126u - _2440;
                                uint _2443 = (_2441 > 31u) ? 31u : _2441;
                                uint _2447 = (_2440 == 0u) ? 0u : ((_2429 & 8388607u) | 8388608u);
                                uint _2448 = _2447 >> _2443;
                                uint _2449 = _2443 - 1u;
                                uint _2471 = (_2421 & 4294901760u) | ((((_2429 > 2139095040u) ? (((_2429 >> 13u) & 1023u) | 32256u) : ((_2429 < 947912704u) ? (_2448 + (((_2447 >> _2449) & 1u) & (uint((_2447 & ((1u << _2449) - 1u)) != 0u) | (_2448 & 1u)))) : ((_2429 == 2139095040u) ? 31744u : ((_2435 >= 31744u) ? 31744u : _2435)))) | ((_2426 >> 16u) & 32768u)) & 65535u);
                                float2 _2472 = spvUnpackHalf2x16(_2471);
                                float _2473 = _2472.x;
                                precise float _2498 = spvUnpackHalf2x16(_2471 & 65535u).x + spvUnpackHalf2x16(_2052 & 65535u).x;
                                uint _2499 = asuint(_2498);
                                uint _2502 = _2499 & 2147483647u;
                                uint _2503 = _2502 - 939524096u;
                                uint _2508 = ((_2503 + 4095u) + ((_2503 >> 13u) & 1u)) >> 13u;
                                uint _2513 = _2502 >> 23u;
                                uint _2514 = 126u - _2513;
                                uint _2516 = (_2514 > 31u) ? 31u : _2514;
                                uint _2520 = (_2513 == 0u) ? 0u : ((_2502 & 8388607u) | 8388608u);
                                uint _2521 = _2520 >> _2516;
                                uint _2522 = _2516 - 1u;
                                _2545 = asuint(mad(_2104, _2473, asfloat(_2046)));
                                _2546 = asuint(mad(_2473, _2095, asfloat(_2047)));
                                _2547 = asuint(mad(_2473, _2091, asfloat(_2048)));
                                _2548 = asuint(mad(_2103, _2473, asfloat(_2049)));
                                _2549 = asuint(mad(_2102, _2473, asfloat(_2050)));
                                _2550 = asuint(mad(_2473, _2087, asfloat(_2051)));
                                _2551 = (_2052 & 4294901760u) | ((((_2502 > 2139095040u) ? (((_2502 >> 13u) & 1023u) | 32256u) : ((_2502 < 947912704u) ? (_2521 + (((_2520 >> _2522) & 1u) & (uint((_2520 & ((1u << _2522) - 1u)) != 0u) | (_2521 & 1u)))) : ((_2502 == 2139095040u) ? 31744u : ((_2508 >= 31744u) ? 31744u : _2508)))) | ((_2499 >> 16u) & 32768u)) & 65535u);
                            }
                            uint _2567;
                            uint _2568;
                            if (_262)
                            {
                                precise float _2553 = _1469 + float(int(_1530));
                                float _2555 = frac(mad(0.067110560834407806396484375f, _2553, _1480));
                                float _2557 = (_2555 >= 1.0f) ? 0.999999940395355224609375f : _2555;
                                precise float _2558 = 52.98291778564453125f * _2557;
                                float _2561 = frac((_2557 == 0.0f) ? 0.0f : _2558);
                                uint _2565 = (0.5f < ((_2561 >= 1.0f) ? 0.999999940395355224609375f : _2561)) ? 1u : 2u;
                                _2567 = _2565;
                                _2568 = _2565 * _1530;
                            }
                            else
                            {
                                _2567 = 1u;
                                _2568 = _1530;
                            }
                            uint _2572 = (_2567 + _1175) + ((_2568 + _1174) << 3u);
                            uint _2573 = _2572 << 2u;
                            uint _2575 = (_2572 << 3u) + _2573;
                            float _2588 = asfloat(_39[(_2575 + 260u) >> 2u]);
                            float _2592 = asfloat(_39[(_2575 + 264u) >> 2u]);
                            float _2596 = asfloat(_39[(_2575 + 268u) >> 2u]);
                            if (((0.0f < _2596) || (0.0f > _2596)) ? false : (((0.0f < _2592) || (0.0f > _2592)) ? false : (!((0.0f < _2588) || (0.0f > _2588)))))
                            {
                                _1533 = _2545;
                                _1535 = _2546;
                                _1537 = _2547;
                                _1539 = _2548;
                                _1541 = _2549;
                                _1543 = _2550;
                                _1545 = _2551;
                            }
                            else
                            {
                                precise float _2603 = _2588 * _2588;
                                precise float _2604 = _2592 * _2592;
                                precise float _2605 = _2596 * _2596;
                                uint _2607 = (_2573 + 4u) >> 2u;
                                precise float _2616 = (-0.0f) - spvUnpackHalf2x16(_1529 & 65535u).x;
                                precise float _2617 = spvUnpackHalf2x16(_39[_2607] & 65535u).x + _2616;
                                uint _2618 = asuint(_2617);
                                uint _2621 = _2618 & 2147483647u;
                                uint _2622 = _2621 - 939524096u;
                                uint _2627 = ((_2622 + 4095u) + ((_2622 >> 13u) & 1u)) >> 13u;
                                uint _2632 = _2621 >> 23u;
                                uint _2633 = 126u - _2632;
                                uint _2635 = (_2633 > 31u) ? 31u : _2633;
                                uint _2639 = (_2632 == 0u) ? 0u : ((_2621 & 8388607u) | 8388608u);
                                uint _2640 = _2639 >> _2635;
                                uint _2641 = _2635 - 1u;
                                precise float _2670 = (-0.0f) - spvUnpackHalf2x16((_1529 >> 16u) & 65535u).x;
                                precise float _2671 = spvUnpackHalf2x16((_39[_2607] >> 16u) & 65535u).x + _2670;
                                uint _2672 = asuint(_2671);
                                uint _2675 = _2672 & 2147483647u;
                                uint _2676 = _2675 - 939524096u;
                                uint _2681 = ((_2676 + 4095u) + ((_2676 >> 13u) & 1u)) >> 13u;
                                uint _2686 = _2675 >> 23u;
                                uint _2687 = 126u - _2686;
                                uint _2689 = (_2687 > 31u) ? 31u : _2687;
                                uint _2693 = (_2686 == 0u) ? 0u : ((_2675 & 8388607u) | 8388608u);
                                uint _2694 = _2693 >> _2689;
                                uint _2695 = _2689 - 1u;
                                uint _2717 = ((((_2621 > 2139095040u) ? (((_2621 >> 13u) & 1023u) | 32256u) : ((_2621 < 947912704u) ? (_2640 + (((_2639 >> _2641) & 1u) & (uint((_2639 & ((1u << _2641) - 1u)) != 0u) | (_2640 & 1u)))) : ((_2621 == 2139095040u) ? 31744u : ((_2627 >= 31744u) ? 31744u : _2627)))) | ((_2618 >> 16u) & 32768u)) & 65535u) | (((((_2675 > 2139095040u) ? (((_2675 >> 13u) & 1023u) | 32256u) : ((_2675 < 947912704u) ? (_2694 + (((_2693 >> _2695) & 1u) & (uint((_2693 & ((1u << _2695) - 1u)) != 0u) | (_2694 & 1u)))) : ((_2675 == 2139095040u) ? 31744u : ((_2681 >= 31744u) ? 31744u : _2681)))) | ((_2672 >> 16u) & 32768u)) & 65535u) << 16u);
                                float2 _2719 = spvUnpackHalf2x16(_2717 & 65535u);
                                float _2720 = _2719.x;
                                precise float _2721 = _2720 * _2720;
                                uint _2722 = asuint(_2721);
                                uint _2725 = _2722 & 2147483647u;
                                uint _2726 = _2725 - 939524096u;
                                uint _2731 = ((_2726 + 4095u) + ((_2726 >> 13u) & 1u)) >> 13u;
                                uint _2736 = _2725 >> 23u;
                                uint _2737 = 126u - _2736;
                                uint _2739 = (_2737 > 31u) ? 31u : _2737;
                                uint _2743 = (_2736 == 0u) ? 0u : ((_2725 & 8388607u) | 8388608u);
                                uint _2744 = _2743 >> _2739;
                                uint _2745 = _2739 - 1u;
                                float2 _2768 = spvUnpackHalf2x16((_2717 >> 16u) & 65535u);
                                float _2769 = _2768.x;
                                precise float _2770 = _2769 * _2769;
                                uint _2771 = asuint(_2770);
                                uint _2774 = _2771 & 2147483647u;
                                uint _2775 = _2774 - 939524096u;
                                uint _2780 = ((_2775 + 4095u) + ((_2775 >> 13u) & 1u)) >> 13u;
                                uint _2785 = _2774 >> 23u;
                                uint _2786 = 126u - _2785;
                                uint _2788 = (_2786 > 31u) ? 31u : _2786;
                                uint _2792 = (_2785 == 0u) ? 0u : ((_2774 & 8388607u) | 8388608u);
                                uint _2793 = _2792 >> _2788;
                                uint _2794 = _2788 - 1u;
                                uint _2816 = ((((_2725 > 2139095040u) ? (((_2725 >> 13u) & 1023u) | 32256u) : ((_2725 < 947912704u) ? (_2744 + (((_2743 >> _2745) & 1u) & (uint((_2743 & ((1u << _2745) - 1u)) != 0u) | (_2744 & 1u)))) : ((_2725 == 2139095040u) ? 31744u : ((_2731 >= 31744u) ? 31744u : _2731)))) | ((_2722 >> 16u) & 32768u)) & 65535u) | (((((_2774 > 2139095040u) ? (((_2774 >> 13u) & 1023u) | 32256u) : ((_2774 < 947912704u) ? (_2793 + (((_2792 >> _2794) & 1u) & (uint((_2792 & ((1u << _2794) - 1u)) != 0u) | (_2793 & 1u)))) : ((_2774 == 2139095040u) ? 31744u : ((_2780 >= 31744u) ? 31744u : _2780)))) | ((_2771 >> 16u) & 32768u)) & 65535u) << 16u);
                                precise float _2824 = spvUnpackHalf2x16(_2816 & 65535u).x + spvUnpackHalf2x16((_2816 >> 16u) & 65535u).x;
                                uint _2825 = asuint(_2824);
                                uint _2828 = _2825 & 2147483647u;
                                uint _2829 = _2828 - 939524096u;
                                uint _2834 = ((_2829 + 4095u) + ((_2829 >> 13u) & 1u)) >> 13u;
                                uint _2839 = _2828 >> 23u;
                                uint _2840 = 126u - _2839;
                                uint _2842 = (_2840 > 31u) ? 31u : _2840;
                                uint _2846 = (_2839 == 0u) ? 0u : ((_2828 & 8388607u) | 8388608u);
                                uint _2847 = _2846 >> _2842;
                                uint _2848 = _2842 - 1u;
                                uint _2868 = (((_2828 > 2139095040u) ? (((_2828 >> 13u) & 1023u) | 32256u) : ((_2828 < 947912704u) ? (_2847 + (((_2846 >> _2848) & 1u) & (uint((_2846 & ((1u << _2848) - 1u)) != 0u) | (_2847 & 1u)))) : ((_2828 == 2139095040u) ? 31744u : ((_2834 >= 31744u) ? 31744u : _2834)))) | ((_2825 >> 16u) & 32768u)) & 65535u;
                                uint _2877 = asuint(mad(spvUnpackHalf2x16(_2868 & 65535u).x, spvUnpackHalf2x16(17664u).x, spvUnpackHalf2x16(15360u).x));
                                uint _2880 = _2877 & 2147483647u;
                                uint _2881 = _2880 - 939524096u;
                                uint _2886 = ((_2881 + 4095u) + ((_2881 >> 13u) & 1u)) >> 13u;
                                uint _2891 = _2880 >> 23u;
                                uint _2892 = 126u - _2891;
                                uint _2894 = (_2892 > 31u) ? 31u : _2892;
                                uint _2898 = (_2891 == 0u) ? 0u : ((_2880 & 8388607u) | 8388608u);
                                uint _2899 = _2898 >> _2894;
                                uint _2900 = _2894 - 1u;
                                uint _2922 = (_2868 & 4294901760u) | ((((_2880 > 2139095040u) ? (((_2880 >> 13u) & 1023u) | 32256u) : ((_2880 < 947912704u) ? (_2899 + (((_2898 >> _2900) & 1u) & (uint((_2898 & ((1u << _2900) - 1u)) != 0u) | (_2899 & 1u)))) : ((_2880 == 2139095040u) ? 31744u : ((_2886 >= 31744u) ? 31744u : _2886)))) | ((_2877 >> 16u) & 32768u)) & 65535u);
                                precise float _2926 = 1.0f / spvUnpackHalf2x16(_2922 & 65535u).x;
                                uint _2927 = asuint(_2926);
                                uint _2930 = _2927 & 2147483647u;
                                uint _2931 = _2930 - 939524096u;
                                uint _2936 = ((_2931 + 4095u) + ((_2931 >> 13u) & 1u)) >> 13u;
                                uint _2941 = _2930 >> 23u;
                                uint _2942 = 126u - _2941;
                                uint _2944 = (_2942 > 31u) ? 31u : _2942;
                                uint _2948 = (_2941 == 0u) ? 0u : ((_2930 & 8388607u) | 8388608u);
                                uint _2949 = _2948 >> _2944;
                                uint _2950 = _2944 - 1u;
                                uint _2972 = (_2922 & 4294901760u) | ((((_2930 > 2139095040u) ? (((_2930 >> 13u) & 1023u) | 32256u) : ((_2930 < 947912704u) ? (_2949 + (((_2948 >> _2950) & 1u) & (uint((_2948 & ((1u << _2950) - 1u)) != 0u) | (_2949 & 1u)))) : ((_2930 == 2139095040u) ? 31744u : ((_2936 >= 31744u) ? 31744u : _2936)))) | ((_2927 >> 16u) & 32768u)) & 65535u);
                                float2 _2973 = spvUnpackHalf2x16(_2972);
                                float _2974 = _2973.x;
                                precise float _2999 = spvUnpackHalf2x16(_2972 & 65535u).x + spvUnpackHalf2x16(_2551 & 65535u).x;
                                uint _3000 = asuint(_2999);
                                uint _3003 = _3000 & 2147483647u;
                                uint _3004 = _3003 - 939524096u;
                                uint _3009 = ((_3004 + 4095u) + ((_3004 >> 13u) & 1u)) >> 13u;
                                uint _3014 = _3003 >> 23u;
                                uint _3015 = 126u - _3014;
                                uint _3017 = (_3015 > 31u) ? 31u : _3015;
                                uint _3021 = (_3014 == 0u) ? 0u : ((_3003 & 8388607u) | 8388608u);
                                uint _3022 = _3021 >> _3017;
                                uint _3023 = _3017 - 1u;
                                _1533 = asuint(mad(_2605, _2974, asfloat(_2545)));
                                _1535 = asuint(mad(_2974, _2596, asfloat(_2546)));
                                _1537 = asuint(mad(_2974, _2592, asfloat(_2547)));
                                _1539 = asuint(mad(_2604, _2974, asfloat(_2548)));
                                _1541 = asuint(mad(_2603, _2974, asfloat(_2549)));
                                _1543 = asuint(mad(_2974, _2588, asfloat(_2550)));
                                _1545 = (_2551 & 4294901760u) | ((((_3003 > 2139095040u) ? (((_3003 >> 13u) & 1023u) | 32256u) : ((_3003 < 947912704u) ? (_3022 + (((_3021 >> _3023) & 1u) & (uint((_3021 & ((1u << _3023) - 1u)) != 0u) | (_3022 & 1u)))) : ((_3003 == 2139095040u) ? 31744u : ((_3009 >= 31744u) ? 31744u : _3009)))) | ((_3000 >> 16u) & 32768u)) & 65535u);
                            }
                            uint _1531 = _1530 + 1u;
                            if (_1531 == 2u)
                            {
                                break;
                            }
                            else
                            {
                                _1530 = _1531;
                                _1532 = _1533;
                                _1534 = _1535;
                                _1536 = _1537;
                                _1538 = _1539;
                                _1540 = _1541;
                                _1542 = _1543;
                                _1544 = _1545;
                                continue;
                            }
                        }
                        _4489 = _1533;
                        _4490 = _1535;
                        _4491 = _1537;
                        _4492 = _1539;
                        _4493 = _1541;
                        _4494 = _1543;
                        _4495 = _1545;
                        _6892 = true;
                    }
                    bool _6973;
                    if (_6892)
                    {
                        precise float _4496 = _1403 * _1257;
                        bool _4498 = _1257 == 0.0f;
                        float _4500 = ((_1403 == 0.0f) || _4498) ? 0.0f : _4496;
                        precise float _4501 = _1404 * _1257;
                        float _4504 = ((_1404 == 0.0f) || _4498) ? 0.0f : _4501;
                        precise float _4505 = _1405 * _1257;
                        float _4508 = ((_1405 == 0.0f) || _4498) ? 0.0f : _4505;
                        float2 _4511 = spvUnpackHalf2x16(_4495 & 65535u);
                        float _4512 = _4511.x;
                        uint _4513 = (_64.z + 3u) << 4u;
                        float _4524 = asfloat(heap_ByteAddressBuffer(_113).Load<uint>((min((_112 + (_4513 & 4294967292u)), 2147483584u) >> 2u) * 4u));
                        float _4532 = asfloat(heap_ByteAddressBuffer(_113).Load<uint>((min((_112 + ((_4513 + 4u) & 4294967292u)), 2147483584u) >> 2u) * 4u));
                        float _4540 = asfloat(heap_ByteAddressBuffer(_113).Load<uint>((min((_112 + ((_4513 + 8u) & 4294967292u)), 2147483584u) >> 2u) * 4u));
                        float _4548 = asfloat(heap_ByteAddressBuffer(_113).Load<uint>((min((_112 + ((_4513 + 12u) & 4294967292u)), 2147483584u) >> 2u) * 4u));
                        uint _4558 = asuint(asfloat(table_lists.Load<uint>((min((((_65 + 640u) >> 5u) << 2u), 2147483584u) >> 2u) * 4u)));
                        bool _4560 = (_4558 >> 31u) != 0u;
                        uint _4563 = _4560 ? (_4558 << 4u) : 0u;
                        uint _4564 = min((_4560 ? 606783u : _4558), 999999u);
                        uint _4570 = min((_4563 + 416u), 2147483584u) >> 2u;
                        float4 _4581 = asfloat(uint4(heap_ByteAddressBuffer(_4564).Load<uint>((_4570) * 4u), heap_ByteAddressBuffer(_4564).Load<uint>((_4570 + 1u) * 4u), _4576, heap_ByteAddressBuffer(_4564).Load<uint>((_4570 + 3u) * 4u)));
                        float _4582 = _4581.x;
                        float _4583 = _4581.y;
                        float _4584 = _4581.w;
                        uint _4588 = min((_4563 + 432u), 2147483584u) >> 2u;
                        float4 _4598 = asfloat(uint4(heap_ByteAddressBuffer(_4564).Load<uint>((_4588) * 4u), heap_ByteAddressBuffer(_4564).Load<uint>((_4588 + 1u) * 4u), _4576, heap_ByteAddressBuffer(_4564).Load<uint>((_4588 + 3u) * 4u)));
                        uint _4604 = min((_4563 + 448u), 2147483584u) >> 2u;
                        float4 _4614 = asfloat(uint4(heap_ByteAddressBuffer(_4564).Load<uint>((_4604) * 4u), heap_ByteAddressBuffer(_4564).Load<uint>((_4604 + 1u) * 4u), _4576, heap_ByteAddressBuffer(_4564).Load<uint>((_4604 + 3u) * 4u)));
                        uint _4621 = min((_4563 + 464u), 2147483584u) >> 2u;
                        float4 _4631 = asfloat(uint4(heap_ByteAddressBuffer(_4564).Load<uint>((_4621) * 4u), heap_ByteAddressBuffer(_4564).Load<uint>((_4621 + 1u) * 4u), _4576, heap_ByteAddressBuffer(_4564).Load<uint>((_4621 + 3u) * 4u)));
                        precise float _4635 = _4584 * _4500;
                        bool _4637 = _4500 == 0.0f;
                        precise float _4640 = _4582 * _4500;
                        precise float _4644 = _4583 * _4500;
                        precise float _4654 = _4631.w + mad(_4614.w, _4508, mad(_4598.w, _4504, ((_4584 == 0.0f) || _4637) ? 0.0f : _4635));
                        precise float _4655 = _4631.x + mad(_4614.x, _4508, mad(_4598.x, _4504, ((_4582 == 0.0f) || _4637) ? 0.0f : _4640));
                        precise float _4656 = _4631.y + mad(_4614.y, _4508, mad(_4598.y, _4504, ((_4583 == 0.0f) || _4637) ? 0.0f : _4644));
                        precise float _4657 = 1.0f / _4654;
                        precise float _4658 = 1.0f / _4512;
                        precise float _4659 = _4655 * _4657;
                        bool _4661 = _4657 == 0.0f;
                        float _4663 = ((_4655 == 0.0f) || _4661) ? 0.0f : _4659;
                        precise float _4664 = _4656 * _4657;
                        float _4667 = ((_4656 == 0.0f) || _4661) ? 0.0f : _4664;
                        float _4668 = asfloat(_4494);
                        precise float _4669 = _4658 * _4668;
                        bool _4670 = _4658 == 0.0f;
                        float _4673 = (_4670 || (_4668 == 0.0f)) ? 0.0f : _4669;
                        uint _4674 = asuint(_4673);
                        float _4675 = asfloat(_4491);
                        precise float _4676 = _4658 * _4675;
                        float _4679 = (_4670 || (_4675 == 0.0f)) ? 0.0f : _4676;
                        uint _4680 = asuint(_4679);
                        float _4681 = asfloat(_4490);
                        precise float _4682 = _4658 * _4681;
                        float _4685 = (_4670 || (_4681 == 0.0f)) ? 0.0f : _4682;
                        uint _4686 = asuint(_4685);
                        float _4687 = mad(_4663, 0.5f, 0.5f);
                        uint _4688 = asuint(_4687);
                        float _4689 = mad(_4667, -0.5f, 0.5f);
                        uint _4691 = asuint(_4689);
                        precise float _4692 = _4673 * _4673;
                        precise float _4693 = _4679 * _4679;
                        precise float _4694 = _4685 * _4685;
                        float _4695 = mad(_4524, _4687, -0.5f);
                        float _4697 = mad(_4532, _4689, -0.5f);
                        precise float _4700 = (-0.0f) - _4692;
                        precise float _4703 = (-0.0f) - _4693;
                        precise float _4706 = (-0.0f) - _4694;
                        float _4711 = ((asuint(_4695) & 2147483647u) == 0u) ? 0.0f : max(0.0f, _4695);
                        float _4715 = ((asuint(_4697) & 2147483647u) == 0u) ? 0.0f : max(0.0f, _4697);
                        float _4721 = sqrt(abs(mad(_4658, asfloat(_4493), _4700)));
                        bool _4727 = (spvUnpackHalf2x16(0u).x < _4512) && (_1399 ? false : (_1393 ? false : (_1389 ? false : true)));
                        float _4731 = sqrt(abs(mad(_4658, asfloat(_4492), _4703)));
                        precise float _4732 = 1.0f + floor(_4711);
                        precise float _4733 = 1.0f + floor(_4715);
                        float _4736 = sqrt(abs(mad(_4658, asfloat(_4489), _4706)));
                        precise float _4737 = _4540 * _4732;
                        bool _4738 = _4540 == 0.0f;
                        float _4742 = clamp((_4738 || (_4732 == 0.0f)) ? 0.0f : _4737, 0.0f, 1.0f);
                        precise float _4743 = _4548 * _4733;
                        bool _4744 = _4548 == 0.0f;
                        float _4748 = clamp((_4744 || (_4733 == 0.0f)) ? 0.0f : _4743, 0.0f, 1.0f);
                        uint _4922;
                        uint _4923;
                        uint _4924;
                        uint _4925;
                        if ((abs(_4667) > 1.0f) || (abs(_4663) > 1.0f))
                        {
                            _4922 = 0u;
                            _4923 = 0u;
                            _4924 = 0u;
                            _4925 = 0u;
                        }
                        else
                        {
                            precise float _4750 = 1.0f + _4715;
                            precise float _4751 = 1.0f + _4711;
                            uint _4752 = uint(int(_4711));
                            uint _4753 = uint(int(_4715));
                            float _4754 = frac(_4711);
                            float _4756 = (_4754 >= 1.0f) ? 0.999999940395355224609375f : _4754;
                            uint _4757 = uint(int(_4750));
                            uint _4758 = uint(int(_4751));
                            float _4761 = frac(_4715);
                            float _4763 = (_4761 >= 1.0f) ? 0.999999940395355224609375f : _4761;
                            precise float _4768 = 1.0f - _4763;
                            precise float _4773 = _4763 * _4756;
                            bool _4774 = _4763 == 0.0f;
                            bool _4775 = _4756 == 0.0f;
                            float _4777 = (_4774 || _4775) ? 0.0f : _4773;
                            uint _4780 = uint(int(_4752 + (uint(int(_4752) >> int(31u)) >> 28u)) >> int(4u));
                            uint _4781 = uint(int(_4753 + (uint(int(_4753) >> int(31u)) >> 28u)) >> int(4u));
                            uint _4782 = uint(int(_4757 + (uint(int(_4757) >> int(31u)) >> 28u)) >> int(4u));
                            uint _4783 = uint(int(_4758 + (uint(int(_4758) >> int(31u)) >> 28u)) >> int(4u));
                            uint _4784 = _4780 >> 3u;
                            uint _4785 = _4781 >> 2u;
                            uint _4787 = _4782 >> 2u;
                            uint _4788 = _4783 >> 3u;
                            uint _4790 = 7u & _4780;
                            uint _4791 = 7u & _4783;
                            uint _4801 = min(asuint(asfloat(table_lists.Load<uint>((min((((_65 + 96u) >> 5u) << 2u), 2147483584u) >> 2u) * 4u))), 999999u);
                            uint _4820 = 24u & (_4782 << 3u);
                            uint _4821 = 24u & (_4781 << 3u);
                            precise float _4822 = 1.0f - _4756;
                            precise float _4823 = _4768 * _4756;
                            bool _4824 = _4768 == 0.0f;
                            float _4826 = (_4824 || _4775) ? 0.0f : _4823;
                            precise float _4831 = _4822 * _4763;
                            bool _4832 = _4822 == 0.0f;
                            float _4834 = (_4832 || _4774) ? 0.0f : _4831;
                            precise float _4843 = _4768 * _4822;
                            float _4845 = (_4824 || _4832) ? 0.0f : _4843;
                            float _4855 = asfloat((0u == (asuint(heap_Texture2D_float4(_4801).Load(int3(uint2(_4788, _4787), 0u)).x) & (1u << ((_4820 | _4791) & 31u)))) ? 0u : 1065353216u);
                            precise float _4856 = _4855 * _4777;
                            float _4860 = ((_4855 == 0.0f) || (_4777 == 0.0f)) ? 0.0f : _4856;
                            float _4863 = asfloat((0u == (asuint(heap_Texture2D_float4(_4801).Load(int3(uint2(_4784, _4787), 0u)).x) & (1u << ((_4820 | _4790) & 31u)))) ? 0u : 1065353216u);
                            precise float _4864 = _4863 * _4834;
                            float _4868 = ((_4863 == 0.0f) || (_4834 == 0.0f)) ? 0.0f : _4864;
                            float _4870 = asfloat((0u == (asuint(heap_Texture2D_float4(_4801).Load(int3(uint2(_4788, _4785), 0u)).x) & (1u << ((_4821 | _4791) & 31u)))) ? 0u : 1065353216u);
                            precise float _4871 = _4870 * _4826;
                            float _4875 = ((_4870 == 0.0f) || (_4826 == 0.0f)) ? 0.0f : _4871;
                            float _4879 = asfloat((0u == (asuint(heap_Texture2D_float4(_4801).Load(int3(uint2(_4784, _4785), 0u)).x) & (1u << ((_4821 | _4790) & 31u)))) ? 0u : 1065353216u);
                            precise float _4880 = _4879 * _4845;
                            float _4884 = ((_4879 == 0.0f) || (_4845 == 0.0f)) ? 0.0f : _4880;
                            bool _4888 = (0.0f < _4884) || ((0.0f < _4875) || ((0.0f < _4868) || (0.0f < _4860)));
                            precise float _4889 = _4860 + _4868;
                            precise float _4891 = (_4888 ? _4889 : _4855) + _4875;
                            precise float _4893 = (_4888 ? _4891 : _4855) + _4884;
                            precise float _4895 = 1.0f / (_4888 ? _4893 : _4855);
                            float _4896 = _4888 ? _4895 : _4855;
                            precise float _4897 = _4868 * _4896;
                            bool _4899 = _4896 == 0.0f;
                            precise float _4904 = _4860 * _4896;
                            precise float _4910 = _4875 * _4896;
                            precise float _4916 = _4884 * _4896;
                            _4922 = asuint(_4888 ? (((_4868 == 0.0f) || _4899) ? 0.0f : _4897) : _4868);
                            _4923 = asuint(_4888 ? (((_4875 == 0.0f) || _4899) ? 0.0f : _4910) : _4875);
                            _4924 = asuint(_4888 ? (((_4860 == 0.0f) || _4899) ? 0.0f : _4904) : _4860);
                            _4925 = asuint(_4888 ? (((_4884 == 0.0f) || _4899) ? 0.0f : _4916) : _4884);
                        }
                        float _4926 = asfloat(_4924);
                        bool _4927 = 0.0f < _4926;
                        float _4928 = asfloat(_4922);
                        bool _4929 = 0.0f < _4928;
                        float _4930 = asfloat(_4923);
                        bool _4931 = 0.0f < _4930;
                        float _4932 = asfloat(_4925);
                        bool _4933 = 0.0f < _4932;
                        uint _5182;
                        uint _5183;
                        uint _5184;
                        uint _5185;
                        if (_4933 ? false : (_4931 ? false : (_4929 ? false : (!_4927))))
                        {
                            _5182 = 0u;
                            _5183 = 0u;
                            _5184 = 0u;
                            _5185 = 1065353216u;
                        }
                        else
                        {
                            uint _4948 = min(asuint(asfloat(table_lists.Load<uint>((min((((_65 + 288u) >> 5u) << 2u), 2147483584u) >> 2u) * 4u))), 999999u);
                            float4 _4954 = heap_Texture2D_float4(_4948).GatherRed(_35, float2(_4742, _4748));
                            float _4955 = _4954.x;
                            float _4956 = _4954.y;
                            float _4957 = _4954.z;
                            float _4958 = _4954.w;
                            float4 _4960 = heap_Texture2D_float4(_4948).GatherGreen(_35, float2(_4742, _4748));
                            float _4961 = _4960.x;
                            float _4962 = _4960.y;
                            float _4963 = _4960.z;
                            float _4964 = _4960.w;
                            float4 _4966 = heap_Texture2D_float4(_4948).GatherBlue(_35, float2(_4742, _4748));
                            float _4967 = _4966.x;
                            float _4968 = _4966.y;
                            float _4969 = _4966.z;
                            float _4970 = _4966.w;
                            uint _4980 = asuint(asfloat(table_lists.Load<uint>((min((((_93 + 1088u) >> 5u) << 2u), 2147483584u) >> 2u) * 4u)));
                            bool _4982 = (_4980 >> 31u) != 0u;
                            float _5001 = asfloat(heap_ByteAddressBuffer(min((_4982 ? 606783u : _4980), 999999u)).Load<uint>((min((_4982 ? (_4980 << 4u) : asuint(asfloat(view_shifts.Load<uint>((min((min(_4980, 2097151u) << 2u), 2147483584u) >> 2u) * 4u)))), 2147483584u) >> 2u) * 4u));
                            precise float _5002 = _4962 + _4956;
                            precise float _5003 = _4961 + _4955;
                            precise float _5004 = _4964 + _4958;
                            precise float _5005 = _5002 + _4968;
                            precise float _5006 = _5003 + _4967;
                            precise float _5007 = _5004 + _4970;
                            bool _5011 = _4933 || (_4931 || (_4929 || _4927));
                            float _5015 = asfloat(((0.0f < _5005) && _5011) ? 1065353216u : 0u);
                            precise float _5016 = _5015 * _4926;
                            float _5020 = ((_5015 == 0.0f) || (_4926 == 0.0f)) ? 0.0f : _5016;
                            precise float _5021 = _4963 + _4957;
                            precise float _5025 = _4956 * _5020;
                            bool _5027 = _5020 == 0.0f;
                            precise float _5030 = _5021 + _4969;
                            float _5031 = asfloat(((0.0f < _5006) && _5011) ? 1065353216u : 0u);
                            precise float _5032 = _5031 * _4928;
                            float _5036 = ((_5031 == 0.0f) || (_4928 == 0.0f)) ? 0.0f : _5032;
                            precise float _5039 = _4962 * _5020;
                            precise float _5043 = _4968 * _5020;
                            float _5049 = asfloat(((0.0f < _5007) && _5011) ? 1065353216u : 0u);
                            precise float _5050 = _5049 * _4932;
                            float _5054 = ((_5049 == 0.0f) || (_4932 == 0.0f)) ? 0.0f : _5050;
                            float _5063 = asfloat(((0.0f < _5030) && _5011) ? 1065353216u : 0u);
                            precise float _5065 = _5063 * _4930;
                            float _5069 = ((_5063 == 0.0f) || (_4930 == 0.0f)) ? 0.0f : _5065;
                            precise float _5070 = mad(_5031, _4928, _5020) + mad(_5063, _4930, _5054);
                            float _5071 = mad(_4957, _5069, mad(_4958, _5054, mad(_4955, _5036, ((_4956 == 0.0f) || _5027) ? 0.0f : _5025)));
                            float _5073 = mad(_4963, _5069, mad(_4964, _5054, mad(_4961, _5036, ((_4962 == 0.0f) || _5027) ? 0.0f : _5039)));
                            float _5075 = mad(_4969, _5069, mad(_4970, _5054, mad(_4967, _5036, ((_4968 == 0.0f) || _5027) ? 0.0f : _5043)));
                            precise float _5077 = 1.0f / _5070;
                            precise float _5079 = _5071 * _5077;
                            bool _5081 = _5077 == 0.0f;
                            precise float _5085 = _5073 * _5077;
                            precise float _5090 = _5075 * _5077;
                            bool _5095 = (0.0f < _5070) && _5011;
                            float _5099 = asfloat(_5095 ? asuint(((_5071 == 0.0f) || _5081) ? 0.0f : _5079) : asuint(_5071));
                            precise float _5100 = _5001 * _5099;
                            bool _5101 = _5001 == 0.0f;
                            float _5104 = (_5101 || (_5099 == 0.0f)) ? 0.0f : _5100;
                            float _5106 = asfloat(_5095 ? asuint(((_5073 == 0.0f) || _5081) ? 0.0f : _5085) : asuint(_5073));
                            precise float _5107 = _5001 * _5106;
                            float _5110 = (_5101 || (_5106 == 0.0f)) ? 0.0f : _5107;
                            float _5112 = asfloat(_5095 ? asuint(((_5075 == 0.0f) || _5081) ? 0.0f : _5090) : asuint(_5075));
                            precise float _5113 = _5001 * _5112;
                            float _5116 = (_5101 || (_5112 == 0.0f)) ? 0.0f : _5113;
                            uint _6938;
                            uint _6939;
                            uint _6940;
                            uint _6941;
                            if (((0.0f < _5116) || (0.0f > _5116)) ? false : (((0.0f < _5110) || (0.0f > _5110)) ? false : (((0.0f < _5104) || (0.0f > _5104)) ? false : true)))
                            {
                                _6938 = asuint(_5116);
                                _6939 = asuint(_5110);
                                _6940 = asuint(_5104);
                                _6941 = 1065353216u;
                            }
                            else
                            {
                                precise float _5130 = 0.7153999805450439453125f * _5110;
                                bool _5131 = _5110 == 0.0f;
                                precise float _5133 = _5112 + _5099;
                                precise float _5134 = _5099 - _5112;
                                precise float _5135 = _5134 * 0.5f;
                                precise float _5137 = _5001 * _5133;
                                float _5140 = (_5101 || (_5133 == 0.0f)) ? 0.0f : _5137;
                                precise float _5141 = _5001 * _5135;
                                float _5144 = (_5101 || (_5135 == 0.0f)) ? 0.0f : _5141;
                                precise float _5148 = 1.0f / mad(mad(0.07209999859333038330078125f, _5116, mad(0.2125000059604644775390625f, _5104, _5131 ? 0.0f : _5130)), asfloat(_1104), 1.0f);
                                precise float _5149 = _5148 * _5104;
                                bool _5150 = _5148 == 0.0f;
                                float _5153 = (_5150 || (_5104 == 0.0f)) ? 0.0f : _5149;
                                precise float _5154 = _5148 * _5110;
                                float _5156 = (_5150 || _5131) ? 0.0f : _5154;
                                precise float _5157 = _5148 * _5116;
                                precise float _5161 = _5148 * _5140;
                                precise float _5165 = 0.25f * _5153;
                                precise float _5168 = 0.5f * _5156;
                                precise float _5171 = (-0.0f) - ((_5153 == 0.0f) ? 0.0f : _5165);
                                precise float _5173 = _5144 * _5148;
                                _6938 = asuint(mad(-0.25f, (_5150 || (_5116 == 0.0f)) ? 0.0f : _5157, mad(_5156, 0.5f, _5171)));
                                _6939 = asuint(((_5144 == 0.0f) || _5150) ? 0.0f : _5173);
                                _6940 = asuint(mad(0.25f, (_5150 || (_5140 == 0.0f)) ? 0.0f : _5161, (_5156 == 0.0f) ? 0.0f : _5168));
                                _6941 = 0u;
                            }
                            _5182 = _6938;
                            _5183 = _6939;
                            _5184 = _6940;
                            _5185 = _6941;
                        }
                        precise float _5187 = asfloat(_5184) - _4673;
                        precise float _5188 = 1.0f / _4721;
                        precise float _5190 = abs(_5187) - _4721;
                        precise float _5191 = _5190 * _5188;
                        bool _5193 = _5188 == 0.0f;
                        float _5195 = ((_5190 == 0.0f) || _5193) ? 0.0f : _5191;
                        float _5200 = ((asuint(_5195) & 2147483647u) == 0u) ? 0.0f : max(0.0f, _5195);
                        precise float _5217 = (-10.0f) * _5200;
                        float _5221 = exp2((_5200 == 0.0f) ? 0.0f : _5217);
                        precise float _5222 = _821 - heap_Texture2D_float4(min(asuint(asfloat(table_lists.Load<uint>((min((((_93 + 3008u) >> 5u) << 2u), 2147483584u) >> 2u) * 4u))), 999999u)).Load(int3(uint2(_159, _160), 0u)).x;
                        precise float _5223 = 1.0f / _5222;
                        precise float _5224 = _748 * _5223;
                        float _5228 = ((_748 == 0.0f) || (_5223 == 0.0f)) ? 0.0f : _5224;
                        uint _5229 = asuint(_5228);
                        precise float _5230 = (-0.0f) - _1256;
                        precise float _5241 = 1.0f / ((((981668463u | _5229) & 2147483647u) == 0u) ? asfloat(981668463u & _5229) : max(0.001000000047497451305389404296875f, _5228));
                        float _5242 = abs(mad(_748, _5223, _5230));
                        precise float _5243 = _5242 * _5241;
                        bool _5249 = 0.125f > clamp(((_5242 == 0.0f) || (_5241 == 0.0f)) ? 0.0f : _5243, 0.0f, 1.0f);
                        bool _5251 = 0.5f > _5221;
                        uint _5763;
                        uint _5764;
                        uint _5765;
                        uint _5766;
                        uint _5767;
                        uint _5768;
                        if (_5251)
                        {
                            uint _6922;
                            uint _6925;
                            uint _6928;
                            uint _6931;
                            uint _6934;
                            uint _6937;
                            if (_5249)
                            {
                                uint _5252 = 76u + _740;
                                uint _5261 = 80u + _740;
                                float4 _5283 = heap_Texture2D_float4(min(asuint(asfloat(table_lists.Load<uint>((min((((_93 + 2112u) >> 5u) << 2u), 2147483584u) >> 2u) * 4u))), 999999u)).Load(int3(uint2(_159, _160), 0u));
                                float _5287 = mad(asfloat(heap_ByteAddressBuffer(_729).Load<uint>((min(((_5252 < _740) ? 76u : _5252), 2147483584u) >> 2u) * 4u)), _5283.x, _1113);
                                float _5289 = mad(_5287, _4524, -0.5f);
                                float _5294 = ((asuint(_5289) & 2147483647u) == 0u) ? 0.0f : max(0.0f, _5289);
                                precise float _5296 = 1.0f + floor(_5294);
                                precise float _5297 = _4540 * _5296;
                                float _5301 = clamp((_4738 || (_5296 == 0.0f)) ? 0.0f : _5297, 0.0f, 1.0f);
                                bool _5304 = abs(mad(_5287, 2.0f, -1.0f)) <= 1.0f;
                                float _5305 = mad(asfloat(heap_ByteAddressBuffer(_729).Load<uint>((min(((_5261 < _740) ? 80u : _5261), 2147483584u) >> 2u) * 4u)), _5283.y, _1114);
                                float _5307 = mad(_5305, _4532, -0.5f);
                                float _5313 = ((asuint(_5307) & 2147483647u) == 0u) ? 0.0f : max(0.0f, _5307);
                                bool _5315 = abs(mad(_5305, 2.0f, -1.0f)) <= 1.0f;
                                precise float _5317 = 1.0f + floor(_5313);
                                precise float _5318 = _4548 * _5317;
                                float _5322 = clamp((_4744 || (_5317 == 0.0f)) ? 0.0f : _5318, 0.0f, 1.0f);
                                uint _5502;
                                uint _5503;
                                uint _5504;
                                uint _5505;
                                if (_5315 ? (!_5304) : true)
                                {
                                    _5502 = 0u;
                                    _5503 = 0u;
                                    _5504 = 0u;
                                    _5505 = 0u;
                                }
                                else
                                {
                                    precise float _5325 = 1.0f + _5313;
                                    precise float _5326 = 1.0f + _5294;
                                    uint _5327 = uint(int(_5294));
                                    uint _5328 = uint(int(_5313));
                                    float _5329 = frac(_5294);
                                    float _5331 = (_5329 >= 1.0f) ? 0.999999940395355224609375f : _5329;
                                    uint _5332 = uint(int(_5325));
                                    uint _5333 = uint(int(_5326));
                                    float _5336 = frac(_5313);
                                    float _5338 = (_5336 >= 1.0f) ? 0.999999940395355224609375f : _5336;
                                    precise float _5343 = 1.0f - _5338;
                                    precise float _5348 = _5338 * _5331;
                                    bool _5349 = _5338 == 0.0f;
                                    bool _5350 = _5331 == 0.0f;
                                    float _5352 = (_5349 || _5350) ? 0.0f : _5348;
                                    uint _5355 = uint(int(_5327 + (uint(int(_5327) >> int(31u)) >> 28u)) >> int(4u));
                                    uint _5356 = uint(int(_5328 + (uint(int(_5328) >> int(31u)) >> 28u)) >> int(4u));
                                    uint _5357 = uint(int(_5332 + (uint(int(_5332) >> int(31u)) >> 28u)) >> int(4u));
                                    uint _5358 = uint(int(_5333 + (uint(int(_5333) >> int(31u)) >> 28u)) >> int(4u));
                                    uint _5359 = _5355 >> 3u;
                                    uint _5360 = _5356 >> 2u;
                                    uint _5362 = _5357 >> 2u;
                                    uint _5363 = _5358 >> 3u;
                                    uint _5365 = 7u & _5355;
                                    uint _5366 = 7u & _5358;
                                    uint _5376 = min(asuint(asfloat(table_lists.Load<uint>((min((((_65 + 96u) >> 5u) << 2u), 2147483584u) >> 2u) * 4u))), 999999u);
                                    uint _5395 = 24u & (_5357 << 3u);
                                    uint _5396 = 24u & (_5356 << 3u);
                                    precise float _5397 = 1.0f - _5331;
                                    precise float _5398 = _5343 * _5331;
                                    bool _5399 = _5343 == 0.0f;
                                    float _5401 = (_5399 || _5350) ? 0.0f : _5398;
                                    precise float _5406 = _5397 * _5338;
                                    bool _5407 = _5397 == 0.0f;
                                    float _5409 = (_5407 || _5349) ? 0.0f : _5406;
                                    precise float _5418 = _5343 * _5397;
                                    float _5420 = (_5399 || _5407) ? 0.0f : _5418;
                                    bool _5426 = _5315 && _5304;
                                    float _5430 = asfloat(((0u == (asuint(heap_Texture2D_float4(_5376).Load(int3(uint2(_5359, _5362), 0u)).x) & (1u << ((_5395 | _5365) & 31u)))) && _5426) ? 0u : 1065353216u);
                                    precise float _5431 = _5430 * _5409;
                                    float _5435 = ((_5430 == 0.0f) || (_5409 == 0.0f)) ? 0.0f : _5431;
                                    float _5439 = asfloat(((0u == (asuint(heap_Texture2D_float4(_5376).Load(int3(uint2(_5363, _5362), 0u)).x) & (1u << ((_5395 | _5366) & 31u)))) && _5426) ? 0u : 1065353216u);
                                    precise float _5440 = _5439 * _5352;
                                    float _5444 = ((_5439 == 0.0f) || (_5352 == 0.0f)) ? 0.0f : _5440;
                                    float _5449 = asfloat(((0u == (asuint(heap_Texture2D_float4(_5376).Load(int3(uint2(_5363, _5360), 0u)).x) & (1u << ((_5396 | _5366) & 31u)))) && _5426) ? 0u : 1065353216u);
                                    precise float _5450 = _5449 * _5401;
                                    float _5454 = ((_5449 == 0.0f) || (_5401 == 0.0f)) ? 0.0f : _5450;
                                    float _5459 = asfloat(((0u == (asuint(heap_Texture2D_float4(_5376).Load(int3(uint2(_5359, _5360), 0u)).x) & (1u << ((_5396 | _5365) & 31u)))) && _5426) ? 0u : 1065353216u);
                                    precise float _5460 = _5459 * _5420;
                                    float _5464 = ((_5459 == 0.0f) || (_5420 == 0.0f)) ? 0.0f : _5460;
                                    bool _5468 = (0.0f < _5464) || ((0.0f < _5454) || ((0.0f < _5435) || (0.0f < _5444)));
                                    precise float _5469 = _5444 + _5435;
                                    precise float _5471 = (_5468 ? _5469 : _5401) + _5454;
                                    precise float _5473 = (_5468 ? _5471 : _5401) + _5464;
                                    precise float _5475 = 1.0f / (_5468 ? _5473 : _5401);
                                    float _5476 = _5468 ? _5475 : _5401;
                                    precise float _5477 = _5435 * _5476;
                                    bool _5479 = _5476 == 0.0f;
                                    precise float _5484 = _5444 * _5476;
                                    precise float _5490 = _5454 * _5476;
                                    precise float _5496 = _5464 * _5476;
                                    _5502 = asuint(_5468 ? (((_5435 == 0.0f) || _5479) ? 0.0f : _5477) : _5435);
                                    _5503 = asuint(_5468 ? (((_5454 == 0.0f) || _5479) ? 0.0f : _5490) : _5454);
                                    _5504 = asuint(_5468 ? (((_5464 == 0.0f) || _5479) ? 0.0f : _5496) : _5464);
                                    _5505 = asuint(_5468 ? (((_5444 == 0.0f) || _5479) ? 0.0f : _5484) : _5444);
                                }
                                float _5506 = asfloat(_5502);
                                bool _5507 = 0.0f < _5506;
                                float _5508 = asfloat(_5505);
                                bool _5509 = 0.0f < _5508;
                                float _5510 = asfloat(_5503);
                                bool _5511 = 0.0f < _5510;
                                float _5512 = asfloat(_5504);
                                bool _5513 = 0.0f < _5512;
                                uint _6921;
                                uint _6924;
                                uint _6927;
                                uint _6930;
                                uint _6933;
                                uint _6936;
                                if (_5513 ? false : (_5511 ? false : (_5509 ? false : (!_5507))))
                                {
                                    _6921 = _4691;
                                    _6924 = _4688;
                                    _6927 = _5182;
                                    _6930 = _5183;
                                    _6933 = _5184;
                                    _6936 = _5185;
                                }
                                else
                                {
                                    uint _5527 = min(asuint(asfloat(table_lists.Load<uint>((min((((_65 + 288u) >> 5u) << 2u), 2147483584u) >> 2u) * 4u))), 999999u);
                                    float4 _5533 = heap_Texture2D_float4(_5527).GatherRed(_35, float2(_5301, _5322));
                                    float _5534 = _5533.x;
                                    float _5535 = _5533.y;
                                    float _5536 = _5533.z;
                                    float _5537 = _5533.w;
                                    float4 _5539 = heap_Texture2D_float4(_5527).GatherGreen(_35, float2(_5301, _5322));
                                    float _5540 = _5539.x;
                                    float _5541 = _5539.y;
                                    float _5542 = _5539.z;
                                    float _5543 = _5539.w;
                                    float4 _5545 = heap_Texture2D_float4(_5527).GatherBlue(_35, float2(_5301, _5322));
                                    float _5546 = _5545.x;
                                    float _5547 = _5545.y;
                                    float _5548 = _5545.z;
                                    float _5549 = _5545.w;
                                    precise float _5550 = _5542 + _5536;
                                    precise float _5551 = _5543 + _5537;
                                    precise float _5552 = _5550 + _5548;
                                    precise float _5553 = _5551 + _5549;
                                    precise float _5555 = _5541 + _5535;
                                    precise float _5556 = _5555 + _5547;
                                    bool _5560 = _5513 ? true : (_5511 ? true : (_5509 ? true : _5507));
                                    float _5564 = asfloat(((0.0f < _5556) && _5560) ? 1065353216u : 0u);
                                    precise float _5565 = _5564 * _5508;
                                    float _5569 = ((_5564 == 0.0f) || (_5508 == 0.0f)) ? 0.0f : _5565;
                                    precise float _5572 = _5541 * _5569;
                                    bool _5574 = _5569 == 0.0f;
                                    float _5577 = asfloat(((0.0f < _5553) && _5560) ? 1065353216u : 0u);
                                    precise float _5578 = _5577 * _5512;
                                    float _5582 = ((_5577 == 0.0f) || (_5512 == 0.0f)) ? 0.0f : _5578;
                                    precise float _5583 = _5540 + _5534;
                                    precise float _5584 = _5535 * _5569;
                                    precise float _5588 = _5583 + _5546;
                                    uint _5600 = asuint(asfloat(table_lists.Load<uint>((min((((_93 + 1088u) >> 5u) << 2u), 2147483584u) >> 2u) * 4u)));
                                    bool _5602 = (_5600 >> 31u) != 0u;
                                    float _5621 = asfloat(heap_ByteAddressBuffer(min((_5602 ? 606783u : _5600), 999999u)).Load<uint>((min((_5602 ? (_5600 << 4u) : asuint(asfloat(view_shifts.Load<uint>((min((min(_5600, 2097151u) << 2u), 2147483584u) >> 2u) * 4u)))), 2147483584u) >> 2u) * 4u));
                                    float _5622 = asfloat(((0.0f < _5588) && _5560) ? 1065353216u : 0u);
                                    precise float _5623 = _5622 * _5506;
                                    float _5627 = ((_5622 == 0.0f) || (_5506 == 0.0f)) ? 0.0f : _5623;
                                    float _5633 = asfloat(((0.0f < _5552) && _5560) ? 1065353216u : 0u);
                                    precise float _5634 = _5633 * _5510;
                                    float _5638 = ((_5633 == 0.0f) || (_5510 == 0.0f)) ? 0.0f : _5634;
                                    float _5640 = mad(_5542, _5638, mad(_5543, _5582, mad(_5540, _5627, ((_5541 == 0.0f) || _5574) ? 0.0f : _5572)));
                                    precise float _5642 = _5547 * _5569;
                                    float _5647 = mad(_5536, _5638, mad(_5537, _5582, mad(_5534, _5627, ((_5535 == 0.0f) || _5574) ? 0.0f : _5584)));
                                    float _5652 = mad(_5548, _5638, mad(_5549, _5582, mad(_5546, _5627, ((_5547 == 0.0f) || _5574) ? 0.0f : _5642)));
                                    precise float _5654 = mad(_5622, _5506, _5569) + mad(_5633, _5510, _5582);
                                    precise float _5655 = 1.0f / _5654;
                                    precise float _5657 = _5640 * _5655;
                                    bool _5659 = _5655 == 0.0f;
                                    precise float _5663 = _5647 * _5655;
                                    precise float _5668 = _5652 * _5655;
                                    bool _5673 = (0.0f < _5654) && _5560;
                                    float _5677 = asfloat(_5673 ? asuint(((_5640 == 0.0f) || _5659) ? 0.0f : _5657) : asuint(_5640));
                                    precise float _5678 = _5621 * _5677;
                                    bool _5679 = _5621 == 0.0f;
                                    float _5682 = (_5679 || (_5677 == 0.0f)) ? 0.0f : _5678;
                                    float _5683 = asfloat(_5673 ? asuint(((_5647 == 0.0f) || _5659) ? 0.0f : _5663) : asuint(_5647));
                                    precise float _5684 = _5621 * _5683;
                                    float _5687 = (_5679 || (_5683 == 0.0f)) ? 0.0f : _5684;
                                    float _5688 = asfloat(_5673 ? asuint(((_5652 == 0.0f) || _5659) ? 0.0f : _5668) : asuint(_5652));
                                    precise float _5689 = _5621 * _5688;
                                    float _5692 = (_5679 || (_5688 == 0.0f)) ? 0.0f : _5689;
                                    precise float _5693 = _5688 + _5683;
                                    precise float _5694 = 0.7153999805450439453125f * _5682;
                                    bool _5695 = _5682 == 0.0f;
                                    precise float _5697 = _5621 * _5693;
                                    float _5700 = (_5679 || (_5693 == 0.0f)) ? 0.0f : _5697;
                                    precise float _5705 = 1.0f / mad(mad(0.07209999859333038330078125f, _5692, mad(0.2125000059604644775390625f, _5687, _5695 ? 0.0f : _5694)), asfloat(_1104), 1.0f);
                                    precise float _5706 = _5682 * _5705;
                                    bool _5707 = _5705 == 0.0f;
                                    precise float _5710 = ((_5695 || _5707) ? 0.0f : _5706) * 0.5f;
                                    precise float _5711 = _5705 * _5700;
                                    float _5715 = mad(0.25f, (_5707 || (_5700 == 0.0f)) ? 0.0f : _5711, _5710);
                                    precise float _5717 = _5715 - _4673;
                                    precise float _5719 = abs(_5717) - _4721;
                                    precise float _5720 = _5719 * _5188;
                                    float _5723 = ((_5719 == 0.0f) || _5193) ? 0.0f : _5720;
                                    float _5728 = ((asuint(_5723) & 2147483647u) == 0u) ? 0.0f : max(0.0f, _5723);
                                    precise float _5729 = (-10.0f) * _5728;
                                    uint _6920;
                                    uint _6923;
                                    uint _6926;
                                    uint _6929;
                                    uint _6932;
                                    uint _6935;
                                    if ((exp2((_5728 == 0.0f) ? 0.0f : _5729) > _5221) ? false : true)
                                    {
                                        _6920 = _4691;
                                        _6923 = _4688;
                                        _6926 = _5182;
                                        _6929 = _5183;
                                        _6932 = _5184;
                                        _6935 = _5185;
                                    }
                                    else
                                    {
                                        precise float _5735 = _5687 * _5705;
                                        precise float _5739 = _5692 * _5705;
                                        precise float _5746 = _5683 - _5688;
                                        precise float _5747 = _5746 * 0.5f;
                                        precise float _5748 = _5621 * _5747;
                                        float _5751 = (_5679 || (_5747 == 0.0f)) ? 0.0f : _5748;
                                        precise float _5752 = _5751 * _5705;
                                        _6920 = asuint(_5305);
                                        _6923 = asuint(_5287);
                                        _6926 = asuint(mad(-0.25f, ((_5692 == 0.0f) || _5707) ? 0.0f : _5739, mad(-0.25f, ((_5687 == 0.0f) || _5707) ? 0.0f : _5735, _5710)));
                                        _6929 = asuint(((_5751 == 0.0f) || _5707) ? 0.0f : _5752);
                                        _6932 = asuint(_5715);
                                        _6935 = 0u;
                                    }
                                    _6921 = _6920;
                                    _6924 = _6923;
                                    _6927 = _6926;
                                    _6930 = _6929;
                                    _6933 = _6932;
                                    _6936 = _6935;
                                }
                                _6922 = _6921;
                                _6925 = _6924;
                                _6928 = _6927;
                                _6931 = _6930;
                                _6934 = _6933;
                                _6937 = _6936;
                            }
                            else
                            {
                                _6922 = _4691;
                                _6925 = _4688;
                                _6928 = _5182;
                                _6931 = _5183;
                                _6934 = _5184;
                                _6937 = _5185;
                            }
                            _5763 = _6922;
                            _5764 = _6925;
                            _5765 = _6928;
                            _5766 = _6931;
                            _5767 = _6934;
                            _5768 = _6937;
                        }
                        else
                        {
                            _5763 = _4691;
                            _5764 = _4688;
                            _5765 = _5182;
                            _5766 = _5183;
                            _5767 = _5184;
                            _5768 = _5185;
                        }
                        uint _6279;
                        uint _6280;
                        uint _6281;
                        uint _6282;
                        uint _6283;
                        uint _6284;
                        if (_5251)
                        {
                            _6279 = _5763;
                            _6280 = _5764;
                            _6281 = _5765;
                            _6282 = _5766;
                            _6283 = _5767;
                            _6284 = _5768;
                        }
                        else
                        {
                            bool _5770 = 0.0f < asfloat(_5768);
                            uint _6904;
                            uint _6907;
                            uint _6910;
                            uint _6913;
                            uint _6916;
                            uint _6919;
                            if (_5770 ? (!_5249) : true)
                            {
                                _6904 = _5763;
                                _6907 = _5764;
                                _6910 = _5765;
                                _6913 = _5766;
                                _6916 = _5767;
                                _6919 = _5768;
                            }
                            else
                            {
                                float4 _5785 = heap_Texture2D_float4(min(asuint(asfloat(table_lists.Load<uint>((min((((_93 + 2112u) >> 5u) << 2u), 2147483584u) >> 2u) * 4u))), 999999u)).Load(int3(uint2(_159, _160), 0u));
                                uint _5789 = 76u + _740;
                                uint _5797 = 80u + _740;
                                float _5805 = mad(asfloat(heap_ByteAddressBuffer(_729).Load<uint>((min(((_5789 < _740) ? 76u : _5789), 2147483584u) >> 2u) * 4u)), _5785.x, _1113);
                                float _5807 = mad(_5805, _4524, -0.5f);
                                float _5812 = ((asuint(_5807) & 2147483647u) == 0u) ? 0.0f : max(0.0f, _5807);
                                precise float _5814 = 1.0f + floor(_5812);
                                precise float _5815 = _4540 * _5814;
                                float _5819 = clamp((_4738 || (_5814 == 0.0f)) ? 0.0f : _5815, 0.0f, 1.0f);
                                bool _5822 = abs(mad(_5805, 2.0f, -1.0f)) <= 1.0f;
                                float _5823 = mad(asfloat(heap_ByteAddressBuffer(_729).Load<uint>((min(((_5797 < _740) ? 80u : _5797), 2147483584u) >> 2u) * 4u)), _5785.y, _1114);
                                float _5825 = mad(_5823, _4532, -0.5f);
                                float _5831 = ((asuint(_5825) & 2147483647u) == 0u) ? 0.0f : max(0.0f, _5825);
                                bool _5833 = abs(mad(_5823, 2.0f, -1.0f)) <= 1.0f;
                                precise float _5835 = 1.0f + floor(_5831);
                                precise float _5836 = _4548 * _5835;
                                float _5840 = clamp((_4744 || (_5835 == 0.0f)) ? 0.0f : _5836, 0.0f, 1.0f);
                                uint _6022;
                                uint _6023;
                                uint _6024;
                                uint _6025;
                                if (_5833 ? (!_5822) : true)
                                {
                                    _6022 = 0u;
                                    _6023 = 0u;
                                    _6024 = 0u;
                                    _6025 = 0u;
                                }
                                else
                                {
                                    precise float _5843 = 1.0f + _5831;
                                    precise float _5844 = 1.0f + _5812;
                                    uint _5845 = uint(int(_5812));
                                    uint _5846 = uint(int(_5831));
                                    float _5847 = frac(_5812);
                                    float _5849 = (_5847 >= 1.0f) ? 0.999999940395355224609375f : _5847;
                                    uint _5850 = uint(int(_5843));
                                    uint _5851 = uint(int(_5844));
                                    float _5854 = frac(_5831);
                                    float _5856 = (_5854 >= 1.0f) ? 0.999999940395355224609375f : _5854;
                                    precise float _5861 = 1.0f - _5856;
                                    precise float _5866 = _5856 * _5849;
                                    bool _5867 = _5856 == 0.0f;
                                    bool _5868 = _5849 == 0.0f;
                                    float _5870 = (_5867 || _5868) ? 0.0f : _5866;
                                    uint _5873 = uint(int(_5845 + (uint(int(_5845) >> int(31u)) >> 28u)) >> int(4u));
                                    uint _5874 = uint(int(_5846 + (uint(int(_5846) >> int(31u)) >> 28u)) >> int(4u));
                                    uint _5875 = uint(int(_5850 + (uint(int(_5850) >> int(31u)) >> 28u)) >> int(4u));
                                    uint _5876 = uint(int(_5851 + (uint(int(_5851) >> int(31u)) >> 28u)) >> int(4u));
                                    uint _5877 = _5873 >> 3u;
                                    uint _5878 = _5874 >> 2u;
                                    uint _5880 = _5875 >> 2u;
                                    uint _5881 = _5876 >> 3u;
                                    uint _5883 = 7u & _5873;
                                    uint _5884 = 7u & _5876;
                                    uint _5894 = min(asuint(asfloat(table_lists.Load<uint>((min((((_65 + 96u) >> 5u) << 2u), 2147483584u) >> 2u) * 4u))), 999999u);
                                    uint _5913 = 24u & (_5875 << 3u);
                                    uint _5914 = 24u & (_5874 << 3u);
                                    precise float _5915 = 1.0f - _5849;
                                    precise float _5916 = _5861 * _5849;
                                    bool _5917 = _5861 == 0.0f;
                                    float _5919 = (_5917 || _5868) ? 0.0f : _5916;
                                    precise float _5924 = _5915 * _5856;
                                    bool _5925 = _5915 == 0.0f;
                                    float _5927 = (_5925 || _5867) ? 0.0f : _5924;
                                    precise float _5936 = _5861 * _5915;
                                    float _5938 = (_5917 || _5925) ? 0.0f : _5936;
                                    bool _5946 = _5833 && (_5822 && (_5770 && _5249));
                                    float _5950 = asfloat(((0u == (asuint(heap_Texture2D_float4(_5894).Load(int3(uint2(_5877, _5880), 0u)).x) & (1u << ((_5913 | _5883) & 31u)))) && _5946) ? 0u : 1065353216u);
                                    precise float _5951 = _5950 * _5927;
                                    float _5955 = ((_5950 == 0.0f) || (_5927 == 0.0f)) ? 0.0f : _5951;
                                    float _5959 = asfloat(((0u == (asuint(heap_Texture2D_float4(_5894).Load(int3(uint2(_5881, _5880), 0u)).x) & (1u << ((_5913 | _5884) & 31u)))) && _5946) ? 0u : 1065353216u);
                                    precise float _5960 = _5959 * _5870;
                                    float _5964 = ((_5959 == 0.0f) || (_5870 == 0.0f)) ? 0.0f : _5960;
                                    float _5969 = asfloat(((0u == (asuint(heap_Texture2D_float4(_5894).Load(int3(uint2(_5881, _5878), 0u)).x) & (1u << ((_5914 | _5884) & 31u)))) && _5946) ? 0u : 1065353216u);
                                    precise float _5970 = _5969 * _5919;
                                    float _5974 = ((_5969 == 0.0f) || (_5919 == 0.0f)) ? 0.0f : _5970;
                                    float _5979 = asfloat(((0u == (asuint(heap_Texture2D_float4(_5894).Load(int3(uint2(_5877, _5878), 0u)).x) & (1u << ((_5914 | _5883) & 31u)))) && _5946) ? 0u : 1065353216u);
                                    precise float _5980 = _5979 * _5938;
                                    float _5984 = ((_5979 == 0.0f) || (_5938 == 0.0f)) ? 0.0f : _5980;
                                    bool _5988 = (0.0f < _5984) || ((0.0f < _5974) || ((0.0f < _5955) || (0.0f < _5964)));
                                    precise float _5989 = _5964 + _5955;
                                    precise float _5991 = (_5988 ? _5989 : _5919) + _5974;
                                    precise float _5993 = (_5988 ? _5991 : _5919) + _5984;
                                    precise float _5995 = 1.0f / (_5988 ? _5993 : _5919);
                                    float _5996 = _5988 ? _5995 : _5919;
                                    precise float _5997 = _5955 * _5996;
                                    bool _5999 = _5996 == 0.0f;
                                    precise float _6004 = _5964 * _5996;
                                    precise float _6010 = _5974 * _5996;
                                    precise float _6016 = _5984 * _5996;
                                    _6022 = asuint(_5988 ? (((_5955 == 0.0f) || _5999) ? 0.0f : _5997) : _5955);
                                    _6023 = asuint(_5988 ? (((_5974 == 0.0f) || _5999) ? 0.0f : _6010) : _5974);
                                    _6024 = asuint(_5988 ? (((_5984 == 0.0f) || _5999) ? 0.0f : _6016) : _5984);
                                    _6025 = asuint(_5988 ? (((_5964 == 0.0f) || _5999) ? 0.0f : _6004) : _5964);
                                }
                                float _6026 = asfloat(_6022);
                                bool _6027 = 0.0f < _6026;
                                float _6028 = asfloat(_6025);
                                bool _6029 = 0.0f < _6028;
                                float _6030 = asfloat(_6023);
                                bool _6031 = 0.0f < _6030;
                                float _6032 = asfloat(_6024);
                                bool _6033 = 0.0f < _6032;
                                uint _6903;
                                uint _6906;
                                uint _6909;
                                uint _6912;
                                uint _6915;
                                uint _6918;
                                if (_6033 ? false : (_6031 ? false : (_6029 ? false : (!_6027))))
                                {
                                    _6903 = _5763;
                                    _6906 = _5764;
                                    _6909 = _5765;
                                    _6912 = _5766;
                                    _6915 = _5767;
                                    _6918 = _5768;
                                }
                                else
                                {
                                    uint _6046 = asuint(asfloat(table_lists.Load<uint>((min((((_93 + 1088u) >> 5u) << 2u), 2147483584u) >> 2u) * 4u)));
                                    bool _6048 = (_6046 >> 31u) != 0u;
                                    float _6067 = asfloat(heap_ByteAddressBuffer(min((_6048 ? 606783u : _6046), 999999u)).Load<uint>((min((_6048 ? (_6046 << 4u) : asuint(asfloat(view_shifts.Load<uint>((min((min(_6046, 2097151u) << 2u), 2147483584u) >> 2u) * 4u)))), 2147483584u) >> 2u) * 4u));
                                    uint _6077 = min(asuint(asfloat(table_lists.Load<uint>((min((((_65 + 288u) >> 5u) << 2u), 2147483584u) >> 2u) * 4u))), 999999u);
                                    float4 _6083 = heap_Texture2D_float4(_6077).GatherRed(_35, float2(_5819, _5840));
                                    float _6084 = _6083.x;
                                    float _6085 = _6083.y;
                                    float _6086 = _6083.z;
                                    float _6087 = _6083.w;
                                    float4 _6089 = heap_Texture2D_float4(_6077).GatherGreen(_35, float2(_5819, _5840));
                                    float _6090 = _6089.x;
                                    float _6091 = _6089.y;
                                    float _6092 = _6089.z;
                                    float _6093 = _6089.w;
                                    float4 _6095 = heap_Texture2D_float4(_6077).GatherBlue(_35, float2(_5819, _5840));
                                    float _6096 = _6095.x;
                                    float _6097 = _6095.y;
                                    float _6098 = _6095.z;
                                    float _6099 = _6095.w;
                                    precise float _6100 = _6092 + _6086;
                                    precise float _6101 = _6093 + _6087;
                                    precise float _6102 = _6100 + _6098;
                                    precise float _6103 = _6101 + _6099;
                                    precise float _6105 = _6091 + _6085;
                                    precise float _6106 = _6105 + _6097;
                                    bool _6108 = _5770 && _5249;
                                    bool _6112 = _6033 ? _6108 : (_6031 ? _6108 : (_6029 ? _6108 : (_6027 && _6108)));
                                    float _6116 = asfloat(((0.0f < _6106) && _6112) ? 1065353216u : 0u);
                                    precise float _6117 = _6116 * _6028;
                                    float _6121 = ((_6116 == 0.0f) || (_6028 == 0.0f)) ? 0.0f : _6117;
                                    precise float _6124 = _6091 * _6121;
                                    bool _6126 = _6121 == 0.0f;
                                    float _6129 = asfloat(((0.0f < _6103) && _6112) ? 1065353216u : 0u);
                                    precise float _6130 = _6129 * _6032;
                                    float _6134 = ((_6129 == 0.0f) || (_6032 == 0.0f)) ? 0.0f : _6130;
                                    precise float _6135 = _6090 + _6084;
                                    precise float _6136 = _6085 * _6121;
                                    precise float _6140 = _6135 + _6096;
                                    float _6144 = asfloat(((0.0f < _6140) && _6112) ? 1065353216u : 0u);
                                    precise float _6145 = _6144 * _6026;
                                    float _6149 = ((_6144 == 0.0f) || (_6026 == 0.0f)) ? 0.0f : _6145;
                                    float _6155 = asfloat(((0.0f < _6102) && _6112) ? 1065353216u : 0u);
                                    precise float _6156 = _6155 * _6030;
                                    float _6160 = ((_6155 == 0.0f) || (_6030 == 0.0f)) ? 0.0f : _6156;
                                    float _6162 = mad(_6092, _6160, mad(_6093, _6134, mad(_6090, _6149, ((_6091 == 0.0f) || _6126) ? 0.0f : _6124)));
                                    precise float _6164 = _6097 * _6121;
                                    float _6169 = mad(_6086, _6160, mad(_6087, _6134, mad(_6084, _6149, ((_6085 == 0.0f) || _6126) ? 0.0f : _6136)));
                                    float _6174 = mad(_6098, _6160, mad(_6099, _6134, mad(_6096, _6149, ((_6097 == 0.0f) || _6126) ? 0.0f : _6164)));
                                    precise float _6176 = mad(_6144, _6026, _6121) + mad(_6155, _6030, _6134);
                                    precise float _6177 = 1.0f / _6176;
                                    precise float _6179 = _6162 * _6177;
                                    bool _6181 = _6177 == 0.0f;
                                    precise float _6185 = _6169 * _6177;
                                    precise float _6190 = _6174 * _6177;
                                    bool _6195 = (0.0f < _6176) && _6112;
                                    float _6199 = asfloat(_6195 ? asuint(((_6162 == 0.0f) || _6181) ? 0.0f : _6179) : asuint(_6162));
                                    precise float _6200 = _6067 * _6199;
                                    bool _6201 = _6067 == 0.0f;
                                    float _6204 = (_6201 || (_6199 == 0.0f)) ? 0.0f : _6200;
                                    float _6205 = asfloat(_6195 ? asuint(((_6169 == 0.0f) || _6181) ? 0.0f : _6185) : asuint(_6169));
                                    precise float _6206 = _6067 * _6205;
                                    float _6209 = (_6201 || (_6205 == 0.0f)) ? 0.0f : _6206;
                                    float _6210 = asfloat(_6195 ? asuint(((_6174 == 0.0f) || _6181) ? 0.0f : _6190) : asuint(_6174));
                                    precise float _6211 = _6067 * _6210;
                                    float _6214 = (_6201 || (_6210 == 0.0f)) ? 0.0f : _6211;
                                    precise float _6215 = _6210 + _6205;
                                    precise float _6216 = 0.7153999805450439453125f * _6204;
                                    bool _6217 = _6204 == 0.0f;
                                    precise float _6219 = _6067 * _6215;
                                    float _6222 = (_6201 || (_6215 == 0.0f)) ? 0.0f : _6219;
                                    precise float _6227 = 1.0f / mad(mad(0.07209999859333038330078125f, _6214, mad(0.2125000059604644775390625f, _6209, _6217 ? 0.0f : _6216)), asfloat(_1104), 1.0f);
                                    precise float _6228 = _6204 * _6227;
                                    bool _6229 = _6227 == 0.0f;
                                    precise float _6232 = ((_6217 || _6229) ? 0.0f : _6228) * 0.5f;
                                    precise float _6233 = _6227 * _6222;
                                    float _6237 = mad(0.25f, (_6229 || (_6222 == 0.0f)) ? 0.0f : _6233, _6232);
                                    precise float _6239 = _6237 - _4673;
                                    precise float _6241 = abs(_6239) - _4721;
                                    precise float _6242 = _6241 * _5188;
                                    float _6245 = ((_6241 == 0.0f) || _5193) ? 0.0f : _6242;
                                    float _6250 = ((asuint(_6245) & 2147483647u) == 0u) ? 0.0f : max(0.0f, _6245);
                                    precise float _6251 = (-10.0f) * _6250;
                                    uint _6902;
                                    uint _6905;
                                    uint _6908;
                                    uint _6911;
                                    uint _6914;
                                    uint _6917;
                                    if ((exp2((_6250 == 0.0f) ? 0.0f : _6251) > _5221) ? false : true)
                                    {
                                        _6902 = _5763;
                                        _6905 = _5764;
                                        _6908 = _5765;
                                        _6911 = _5766;
                                        _6914 = _5767;
                                        _6917 = _5768;
                                    }
                                    else
                                    {
                                        precise float _6257 = _6209 * _6227;
                                        precise float _6261 = _6214 * _6227;
                                        precise float _6268 = _6205 - _6210;
                                        precise float _6269 = _6268 * 0.5f;
                                        precise float _6270 = _6067 * _6269;
                                        float _6273 = (_6201 || (_6269 == 0.0f)) ? 0.0f : _6270;
                                        precise float _6274 = _6273 * _6227;
                                        _6902 = asuint(_5823);
                                        _6905 = asuint(_5805);
                                        _6908 = asuint(mad(-0.25f, ((_6214 == 0.0f) || _6229) ? 0.0f : _6261, mad(-0.25f, ((_6209 == 0.0f) || _6229) ? 0.0f : _6257, _6232)));
                                        _6911 = asuint(((_6273 == 0.0f) || _6229) ? 0.0f : _6274);
                                        _6914 = asuint(_6237);
                                        _6917 = 0u;
                                    }
                                    _6903 = _6902;
                                    _6906 = _6905;
                                    _6909 = _6908;
                                    _6912 = _6911;
                                    _6915 = _6914;
                                    _6918 = _6917;
                                }
                                _6904 = _6903;
                                _6907 = _6906;
                                _6910 = _6909;
                                _6913 = _6912;
                                _6916 = _6915;
                                _6919 = _6918;
                            }
                            _6279 = _6904;
                            _6280 = _6907;
                            _6281 = _6910;
                            _6282 = _6913;
                            _6283 = _6916;
                            _6284 = _6919;
                        }
                        uint _6472;
                        uint _6473;
                        uint _6474;
                        if (1.0f > asfloat(_6284))
                        {
                            uint _6899;
                            uint _6900;
                            uint _6901;
                            if (asuint(asfloat(uint2(_4576, heap_ByteAddressBuffer(_113).Load<uint>(((min((_112 + 624u), 2147483584u) >> 2u) + 1u) * 4u))).y) == 0u)
                            {
                                _6899 = _4680;
                                _6900 = _4686;
                                _6901 = _4674;
                            }
                            else
                            {
                                uint _6302 = min((_112 + 128u), 2147483584u) >> 2u;
                                float3 _6310 = asfloat(uint3(heap_ByteAddressBuffer(_113).Load<uint>((_6302) * 4u), _4576, heap_ByteAddressBuffer(_113).Load<uint>((_6302 + 2u) * 4u)));
                                uint _6312 = asuint(_6310.x);
                                precise float _6313 = _4721 + _4721;
                                float _6314 = asfloat(_6283);
                                precise float _6315 = _6314 - _4673;
                                precise float _6324 = 1.0f / _6313;
                                precise float _6328 = (-0.0f) - mad(_4721, -2.0f, abs(_6315));
                                precise float _6329 = _6328 * _6324;
                                precise float _6334 = (((_6328 == 0.0f) || (_6324 == 0.0f)) ? 0.0f : _6329) + 1.0f;
                                float _6335 = clamp(_6334, 0.0f, 1.0f);
                                uint _6337 = (int(_6312) < int(31u)) ? _6312 : 31u;
                                uint _6341 = 1u << (((_6337 + 4294967295u) & 31u) & 31u);
                                precise float _6346 = 1.0f / float(int((int(_6337) < int(_6341)) ? _6337 : _6341));
                                precise float _6347 = 1.0f - _6346;
                                precise float _6348 = _6335 * _6347;
                                bool _6349 = _6335 == 0.0f;
                                float _6352 = (_6349 || (_6347 == 0.0f)) ? 0.0f : _6348;
                                uint _6353 = asuint(_6352);
                                uint _6453;
                                uint _6454;
                                uint _6455;
                                if (asuint(asfloat(heap_ByteAddressBuffer(_113).Load<uint>((min((_112 + 160u), 2147483584u) >> 2u) * 4u))) == 0u)
                                {
                                    _6453 = _6281;
                                    _6454 = _6282;
                                    _6455 = _6283;
                                }
                                else
                                {
                                    precise float _6369 = asfloat(_6280) - _1113;
                                    float _6370 = _6310.z;
                                    precise float _6372 = asfloat(_6279) - _1114;
                                    precise float _6373 = _6369 * _6369;
                                    float _6376 = mad(_6370, _4736, _4685);
                                    float _6378 = mad(_6370, _4731, _4679);
                                    float _6380 = mad(_6370, _4721, _4673);
                                    precise float _6382 = (-0.0f) - _6370;
                                    float _6383 = mad(_6382, _4736, _4685);
                                    float _6385 = mad(_6382, _4731, _4679);
                                    float _6387 = mad(_6382, _4721, _4673);
                                    precise float _6389 = (-0.0f) - sqrt(mad(_6372, _6372, _6373));
                                    precise float _6390 = 50.0f * _6389;
                                    precise float _6394 = ((_6389 == 0.0f) ? 0.0f : _6390) + 1.0f;
                                    float _6395 = clamp(_6394, 0.0f, 1.0f);
                                    float _6396 = asfloat(_6281);
                                    float _6397 = min(_6396, _6383);
                                    float _6410 = ((((_6281 & 2147483647u) > 2139095040u) || ((asuint(_6383) & 2147483647u) > 2139095040u)) || ((asuint(_6376) & 2147483647u) > 2139095040u)) ? min(_6397, _6376) : max(_6397, min(max(_6396, _6383), _6376));
                                    float _6411 = asfloat(_6282);
                                    float _6412 = min(_6411, _6385);
                                    float _6425 = ((((_6282 & 2147483647u) > 2139095040u) || ((asuint(_6385) & 2147483647u) > 2139095040u)) || ((asuint(_6378) & 2147483647u) > 2139095040u)) ? min(_6412, _6378) : max(_6412, min(max(_6411, _6385), _6378));
                                    float _6426 = min(_6314, _6387);
                                    float _6439 = ((((_6283 & 2147483647u) > 2139095040u) || ((asuint(_6387) & 2147483647u) > 2139095040u)) || ((asuint(_6380) & 2147483647u) > 2139095040u)) ? min(_6426, _6380) : max(_6426, min(max(_6314, _6387), _6380));
                                    precise float _6440 = _6395 * _6335;
                                    float _6443 = ((_6395 == 0.0f) || _6349) ? 0.0f : _6440;
                                    precise float _6444 = _6396 - _6410;
                                    precise float _6445 = _6411 - _6425;
                                    precise float _6446 = _6314 - _6439;
                                    _6453 = asuint(mad(_6444, _6443, _6410));
                                    _6454 = asuint(mad(_6445, _6443, _6425));
                                    _6455 = asuint(mad(_6443, _6446, _6439));
                                }
                                float _6457 = asfloat(_4727 ? _4686 : _1303);
                                precise float _6458 = asfloat(_6453) - _6457;
                                float _6460 = asfloat(_4727 ? _4680 : _1302);
                                precise float _6461 = asfloat(_6454) - _6460;
                                float _6463 = asfloat(_4727 ? _4674 : _1301);
                                precise float _6464 = asfloat(_6455) - _6463;
                                float _6465 = asfloat((_1399 ? _1197 : (_1393 ? _1197 : (_1389 && _1197))) ? asuint((((1048576000u | _6353) & 2147483647u) == 0u) ? asfloat(1048576000u & _6353) : max(0.25f, _6352)) : 1065017672u);
                                _6899 = asuint(mad(_6461, _6465, _6460));
                                _6900 = asuint(mad(_6458, _6465, _6457));
                                _6901 = asuint(mad(_6464, _6465, _6463));
                            }
                            _6472 = _6899;
                            _6473 = _6900;
                            _6474 = _6901;
                        }
                        else
                        {
                            _6472 = _4680;
                            _6473 = _4686;
                            _6474 = _4674;
                        }
                        bool _6482 = !(0.0f < _1257);
                        bool _6483 = asuint(asfloat(heap_ByteAddressBuffer(_113).Load<uint>((min((_112 + 672u), 2147483584u) >> 2u) * 4u))) == 0u;
                        // CGBJ C3NORT phone63, glass: a pixel with a layer (not _1019) whose stored light the title would leave black takes
                        // this frame's light about it, else the history the title reprojects it to (tr1fill.hlsli); without a layer the
                        // title's 0 stays.
                        bool nort_layer = !_1019;
                        if (nort_layer)
                        {
                            nort_px = true;
                        }
                        uint _6562;
                        uint _6563;
                        if (_6482 ? false : (_1019 ? false : true))
                        {
                            _6562 = _1104;
                            _6563 = _6472;
                        }
                        else
                        {
                            uint _6897;
                            uint _6898;
                            if (_6483 && (_6482 || (_1019 && _904)))
                            {
                                heap_RWTexture2D_float4(min(asuint(asfloat(table_lists.Load<uint>((min((((_65 + 544u) >> 5u) << 2u), 2147483584u) >> 2u) * 4u))), 999999u))[uint2(_159, _160)] = 0.0f.xxxx;
                                _6897 = _1104;
                                _6898 = 0u;
                            }
                            else
                            {
                                float _6492 = max(min(0.0f, 0.0f), min(max(0.0f, 0.0f), 65408.0f));
                                uint _6493 = asuint(_6492);
                                float _6500 = (((931135488u | _6493) & 2147483647u) == 0u) ? asfloat(931135488u & _6493) : max(1.52587890625e-05f, _6492);
                                uint _6502 = asuint(_6500);
                                float _6508 = (((_6502 | _6493) & 2147483647u) == 0u) ? asfloat(_6502 & _6493) : max(_6500, _6492);
                                uint _6509 = asuint(_6508);
                                uint _6520 = (WaveReadLaneFirst(asuint((((_6509 | _6493) & 2147483647u) == 0u) ? asfloat(_6509 & _6493) : max(_6508, _6492))) + 125845504u) & 2139095040u;
                                precise float _6522 = asfloat(_6520) + _6492;
                                uint _6523 = asuint(_6522);
                                uint _6526 = WaveReadLaneFirst(_6523);
                                uint _6532 = (((_6526 << 18u) | ((_6520 << 4u) + 268435456u)) | (_6526 << 9u)) | (_6526 & 511u);
                                heap_RWTexture2D_float4(min(asuint(asfloat(table_lists.Load<uint>((min((((_65 + 608u) >> 5u) << 2u), 2147483584u) >> 2u) * 4u))), 999999u))[uint2(_159, _160)] = asfloat(_6532).xxxx;
                                _6897 = _6523;
                                _6898 = _6532;
                            }
                            if (_6482 && nort_layer)
                            {
                                nort_before = true;
                                float3 nort_c;
                                uint nort_from;
                                nort_filled = nort_fill(_65, _93, float2(_1113, _1114), float2(_129, _130), nort_table_slot(_93, 3744u), _691, _713, _748, _821, _327, float2(_4711, _4715), !((abs(_4667) > 1.0f) || (abs(_4663) > 1.0f)), nort_c, nort_from);
                                nort_after = !nort_filled;
                                if (nort_filled && _6483)
                                {
                                    heap_RWTexture2D_float4(min(asuint(asfloat(table_lists.Load<uint>((min((((_65 + 544u) >> 5u) << 2u), 2147483584u) >> 2u) * 4u))), 999999u))[uint2(_159, _160)] = float4(nort_c, 0.0f);
                                }
                                if (nort_filled && !_6483)
                                {
                                    heap_RWTexture2D_float4(min(asuint(asfloat(table_lists.Load<uint>((min((((_65 + 608u) >> 5u) << 2u), 2147483584u) >> 2u) * 4u))), 999999u))[uint2(_159, _160)] = asfloat(nort_pack(nort_c)).xxxx;
                                }
                            }
                            _6562 = _6897;
                            _6563 = _6898;
                        }
                        if (!(_6482 || (_1019 && _904)))
                        {
                            float _6566 = asfloat(_6563);
                            float _6567 = asfloat(_6474);
                            precise float _6568 = _6566 + _6567;
                            float _6569 = asfloat(_6473);
                            precise float _6570 = _6569 + _6567;
                            precise float _6571 = _6567 - _6566;
                            uint _6580 = asuint(asfloat(table_lists.Load<uint>((min((((_93 + 704u) >> 5u) << 2u), 2147483584u) >> 2u) * 4u)));
                            bool _6582 = (_6580 >> 31u) != 0u;
                            uint _6596 = _6582 ? (_6580 << 4u) : asuint(asfloat(view_shifts.Load<uint>((min((min(_6580, 2097151u) << 2u), 2147483584u) >> 2u) * 4u)));
                            uint _6597 = 4u + _6596;
                            float _6604 = asfloat(heap_ByteAddressBuffer(min((_6582 ? 606783u : _6580), 999999u)).Load<uint>((min(((_6597 < _6596) ? 4u : _6597), 2147483584u) >> 2u) * 4u));
                            precise float _6605 = _6568 - _6569;
                            precise float _6606 = 0.7153999805450439453125f * _6570;
                            bool _6607 = _6570 == 0.0f;
                            precise float _6609 = _6571 - _6569;
                            precise float _6612 = (-0.0f) - mad(0.07209999859333038330078125f, _6609, mad(0.2125000059604644775390625f, _6605, _6607 ? 0.0f : _6606));
                            precise float _6615 = 1.0f / mad(_6612, asfloat(_6562), 1.0f);
                            precise float _6616 = _6615 * _6605;
                            bool _6617 = _6615 == 0.0f;
                            float _6620 = (_6617 || (_6605 == 0.0f)) ? 0.0f : _6616;
                            precise float _6621 = _6615 * _6570;
                            float _6623 = (_6617 || _6607) ? 0.0f : _6621;
                            precise float _6624 = _6615 * _6609;
                            float _6627 = (_6617 || (_6609 == 0.0f)) ? 0.0f : _6624;
                            precise float _6628 = _6604 * _6620;
                            bool _6629 = _6604 == 0.0f;
                            float _6632 = (_6629 || (_6620 == 0.0f)) ? 0.0f : _6628;
                            precise float _6634 = _6604 * _6623;
                            float _6637 = (_6629 || (_6623 == 0.0f)) ? 0.0f : _6634;
                            precise float _6639 = _6604 * _6627;
                            float _6642 = (_6629 || (_6627 == 0.0f)) ? 0.0f : _6639;
                            if (_6483)
                            {
                                float4 nort_v = float4(_6632, _6637, _6642, 0.0f);
                                if (nort_layer && (_6632 == 0.0f) && (_6637 == 0.0f) && (_6642 == 0.0f))
                                {
                                    nort_before = true;
                                    float3 nort_c;
                                    uint nort_from;
                                    nort_filled = nort_fill(_65, _93, float2(_1113, _1114), float2(_129, _130), nort_table_slot(_93, 3744u), _691, _713, _748, _821, _327, float2(_4711, _4715), !((abs(_4667) > 1.0f) || (abs(_4663) > 1.0f)), nort_c, nort_from);
                                    nort_after = !nort_filled;
                                    nort_v = nort_filled ? float4(nort_c, 0.0f) : nort_v;
                                }
                                else if (nort_layer)
                                {
                                    // glass73: a lit store far below this frame's light about the pixel takes that light.
                                    // glass77: one whose history the title found none for (_6284: Jason uncovered the pane) and that is
                                    // a speck takes the pane's light about it of 2 samples or more (tr1fill.hlsli nort_uncovered).
                                    float3 nort_c = nort_v.xyz;
                                    uint nort_seen = 0u;
                                    nort_fresh = !(1.0f > asfloat(_6284));
                                    nort_uncov = nort_fresh && nort_uncovered(_65, _93, float2(_1113, _1114), float2(_129, _130), nort_table_slot(_93, 3744u), _691, _713, _748, _821, _327, nort_c);
                                    nort_dim = !nort_uncov && nort_floor(_65, _93, float2(_1113, _1114), float2(_129, _130), nort_table_slot(_93, 3744u), _691, _713, _748, _821, _327, nort_c, nort_seen);
                                    nort_speck = (nort_seen & 1u) != 0u;
                                    nort_v = float4(nort_c, 0.0f);
                                }
                                heap_RWTexture2D_float4(min(asuint(asfloat(table_lists.Load<uint>((min((((_65 + 544u) >> 5u) << 2u), 2147483584u) >> 2u) * 4u))), 999999u))[uint2(_159, _160)] = nort_v;
                            }
                            else
                            {
                                float _6644 = min(_6632, 0.0f);
                                float _6651 = ((asuint(_6632) & 2147483647u) > 2139095040u) ? min(_6644, 65408.0f) : max(_6644, min(max(_6632, 0.0f), 65408.0f));
                                uint _6652 = asuint(_6651);
                                float _6653 = min(_6637, 0.0f);
                                float _6660 = ((asuint(_6637) & 2147483647u) > 2139095040u) ? min(_6653, 65408.0f) : max(_6653, min(max(_6637, 0.0f), 65408.0f));
                                uint _6661 = asuint(_6660);
                                float _6662 = min(_6642, 0.0f);
                                float _6669 = ((asuint(_6642) & 2147483647u) > 2139095040u) ? min(_6662, 65408.0f) : max(_6662, min(max(_6642, 0.0f), 65408.0f));
                                uint _6670 = asuint(_6669);
                                float _6677 = (((931135488u | _6652) & 2147483647u) == 0u) ? asfloat(931135488u & _6652) : max(1.52587890625e-05f, _6651);
                                uint _6679 = asuint(_6677);
                                float _6685 = (((_6679 | _6661) & 2147483647u) == 0u) ? asfloat(_6679 & _6661) : max(_6677, _6660);
                                uint _6686 = asuint(_6685);
                                uint _6696 = 2139095040u & (125845504u + asuint((((_6686 | _6670) & 2147483647u) == 0u) ? asfloat(_6686 & _6670) : max(_6685, _6669)));
                                float _6697 = asfloat(_6696);
                                precise float _6698 = _6697 + _6660;
                                precise float _6700 = _6697 + _6669;
                                precise float _6704 = _6697 + _6651;
                                uint nort_w = (((asuint(_6700) << 18u) | ((_6696 << 4u) + 268435456u)) | (asuint(_6698) << 9u)) | (511u & asuint(_6704));
                                if (nort_layer && (nort_w == 0u))
                                {
                                    nort_before = true;
                                    float3 nort_c;
                                    uint nort_from;
                                    nort_filled = nort_fill(_65, _93, float2(_1113, _1114), float2(_129, _130), nort_table_slot(_93, 3744u), _691, _713, _748, _821, _327, float2(_4711, _4715), !((abs(_4667) > 1.0f) || (abs(_4663) > 1.0f)), nort_c, nort_from);
                                    nort_after = !nort_filled;
                                    nort_w = nort_filled ? nort_pack(nort_c) : nort_w;
                                }
                                else if (nort_layer)
                                {
                                    // glass73: a lit store far below this frame's light about the pixel takes that light.
                                    // glass77: a speck without history takes the pane's light about it (nort_uncovered).
                                    float3 nort_c = float3(_6632, _6637, _6642);
                                    uint nort_seen = 0u;
                                    nort_fresh = !(1.0f > asfloat(_6284));
                                    nort_uncov = nort_fresh && nort_uncovered(_65, _93, float2(_1113, _1114), float2(_129, _130), nort_table_slot(_93, 3744u), _691, _713, _748, _821, _327, nort_c);
                                    nort_dim = !nort_uncov && nort_floor(_65, _93, float2(_1113, _1114), float2(_129, _130), nort_table_slot(_93, 3744u), _691, _713, _748, _821, _327, nort_c, nort_seen);
                                    nort_speck = (nort_seen & 1u) != 0u;
                                    nort_w = (nort_uncov || nort_dim || nort_speck) ? nort_pack(nort_c) : nort_w;
                                }
                                heap_RWTexture2D_float4(min(asuint(asfloat(table_lists.Load<uint>((min((((_65 + 608u) >> 5u) << 2u), 2147483584u) >> 2u) * 4u))), 999999u))[uint2(_159, _160)] = asfloat(nort_w).xxxx;
                                return;
                            }
                        }
                        _6973 = true;
                    }
                    else
                    {
                        _6973 = false;
                    }
                    _6974 = _6973;
                }
                _6975 = _6974;
            }
            _6890 = _6975;
        }
        if (_6890)
        {
            return;
        }
    }
}

[WaveSize(32)]
[numthreads(64, 1, 1)]
void main(SPIRV_Cross_Input stage_input)
{
    gl_WorkGroupID = stage_input.gl_WorkGroupID;
    gl_LocalInvocationIndex = stage_input.gl_LocalInvocationIndex;
    comp_main();
#ifdef LARP_COUNTS
    nort_count();
#endif
}
