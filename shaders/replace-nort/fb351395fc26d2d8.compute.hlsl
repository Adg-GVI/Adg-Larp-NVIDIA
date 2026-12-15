// fb351395fc26d2d8, compute: CS_Primary_InsideGeometryCheck, without ray tracing (CGBJ C3NORT r85; switch bit 13
// roomprimary, iproom.hlsli; docs/topics/ray-tracing-off.md "The primary probes' rooms").
//
// The set without ray tracing (README.md beside this file): no ray query; the translation's code (larp translate of the
// play cache's container, dxil-spirv, SPIRV-Cross; its bindings restored as the run makes them, README "How a file here
// is made": heap view 606783, slots clamped to 999999, the raw view's shift from t253), the program's ISA read alongside
// (dxc_xs -dumpbin: the same loads, compares and two stores; efc24eb5fd16cf7a's twin for the primary probes).
// Per primary entry the probes updated (table 5 +0x0, its count in +0x20's word 5): the virtual table's word (+0xc0, at
// the entry's cell: the cell's index plus its level times +0xe0's word 4) becomes the entry's index (17 bits) with the
// room of its nearest hits (bits 17-28: the low 12 bits of +0xa0's word, the resolves' least (f16(t) << 16) | room)
// where at least half of its rays hit a room's instance (+0x60, the resolves' count; the rays: the GI constants' word
// at table 4 +0x280 +0x588, squared), else region 0; bit 29 (inside) where +0x80 (the back faces' count by 2 x the rays,
// against the rest's eighth) says so, bit 31 where +0x40 is over half of the rest; otherwise bit 30 of the word before is
// kept.
// Without ray tracing no resolve runs (no ray hits), so +0x60 stays 0 and every entry region 0: the mirror's lighting
// (PS_MIRROR_PBR_MATERIAL_STANDARD 6ae44005bc936404) then gives every pixel of a room's instance no indirect light. With
// LARP_COUNTS (the .inputs: 3592's counters' block, declared alike) and switch bit 13, an entry the title's count leaves
// untagged takes the region 3592426e3e9142d8 found for its probe (iproom.hlsli ipr_take, which empties the entry's half
// word either way) where that is a room; counted in primary_tagged. r90: with the bit, every entry handled is counted
// (tag_takes), and of them those whose region differs from the one the new table's word holds (715da27a0501263f carries it
// over from last frame's table by cell) (tag_turned): with the camera still a probe's region stays, so near 0 once both
// files use one index. Without LARP_COUNTS this file is the translation's code.

ByteAddressBuffer table_lists : register(t252, space1);
ByteAddressBuffer view_shifts : register(t253, space1);
cbuffer _29_31 : register(b0, space0)
{
    float4 _31_m0[3] : packoffset(c0);
};

#ifdef LARP_COUNTS
globallycoherent RWByteAddressBuffer larp_counts : register(u252, space1);
#define NORT_FLAGS_BUFFER larp_counts
#include "flags.hlsli"
#define IPR_BUFFER larp_counts
#define IPR_NO_BEYOND             // the take alone: no openings here
#include "iproom.hlsli"
#define FB35_TAGGED_AT (0x640u + 8u * 3u)   // 3592's block (both .inputs alike): word 3, primary_tagged
#define FB35_TURNED_AT (0x640u + 8u * 14u)  // r90: word 14, tag_turned (was open_share_x1024)
#define FB35_TAKES_AT (0x640u + 8u * 23u)   // r90: word 23, tag_takes (was closed_other)
#endif

// The views the code takes from the view heap by index, typed as the translation's handles.
Buffer<float4> heap_Buffer_float4(uint i) { Buffer<float4> r = ResourceDescriptorHeap[i]; return r; }
ByteAddressBuffer heap_ByteAddressBuffer(uint i) { ByteAddressBuffer r = ResourceDescriptorHeap[i]; return r; }
RWBuffer<float4> heap_RWBuffer_float4(uint i) { RWBuffer<float4> r = ResourceDescriptorHeap[i]; return r; }
RWBuffer<float> heap_RWBuffer_float(uint i) { RWBuffer<float> r = ResourceDescriptorHeap[i]; return r; }

static uint3 gl_WorkGroupID;
static uint gl_LocalInvocationIndex;
struct SPIRV_Cross_Input
{
    uint3 gl_WorkGroupID : SV_GroupID;
    uint gl_LocalInvocationIndex : SV_GroupIndex;
};

// The heap slot of the view at byte `b` of the table at user-data dword `table` (README "Descriptors").
uint fb35_slot(uint table, uint b)
{
    return asuint(asfloat(table_lists.Load<uint>((min((((table + b) >> 5u) << 2u), 2147483584u) >> 2u) * 4 + 0)));
}

void comp_main()
{
    uint4 _53 = asuint(_31_m0[1u]);
    uint _54 = _53.y;
    uint _57 = ((gl_WorkGroupID.x + asuint(_31_m0[2u]).z) << 5u) + gl_LocalInvocationIndex;
#ifdef LARP_COUNTS
    // Switch bit 13, once a wave, before the branch.
    bool ipr_on = nort_flag(NORT_FLAG_ROOMPRIMARY);
#endif
    if (asuint(heap_Buffer_float4(min(fb35_slot(_54, 32u), 999999u)).Load(min(5u, 134217727u)).x) > _57)
    {
        float4 _94 = heap_Buffer_float4(min(fb35_slot(_54, 0u), 999999u)).Load(min(_57, 134217727u));
        uint _96 = asuint(_94.x);
        uint _98 = asuint(_94.y);
        uint _111 = min(_98, 134217727u);
        uint _144 = asuint(heap_Buffer_float4(min(fb35_slot(_54, 128u), 999999u)).Load(_111).x);
        // The rays of a probe: the GI constants' word at byte 0x588 (table at user-data dword 4, +0x280; a raw view, or
        // with its top bit set the heap view), squared.
        uint _169 = fb35_slot(_53.x, 640u);
        bool _172 = (_169 >> 31u) != 0u;
        uint _187 = _172 ? (_169 << 4u) : asuint(asfloat(view_shifts.Load<uint>((min((min(_169, 2097151u) << 2u), 2147483584u) >> 2u) * 4 + 0)));
        uint _188 = 1416u + _187;
        uint _197 = asuint(asfloat(heap_ByteAddressBuffer(min((_172 ? 606783u : _169), 999999u)).Load<uint>((min(((_188 < _187) ? 1416u : _188), 2147483584u) >> 2u) * 4 + 0)));
        uint _198 = _197 * _197;
        uint _199 = _198 << 1u;
        precise float _202 = 1.0f / float(_199);
        precise float _204 = 4294966784.0f * _202;
        uint _210 = WaveReadLaneFirst(uint((_202 == 0.0f) ? 0.0f : _204));
        uint _226 = uint((uint64_t(_144) * uint64_t(_210 + uint((uint64_t(_210) * uint64_t((-_199) * _210)) >> 32ull))) >> 32ull);
        uint _231 = _144 - (_226 * _199);
        bool _232 = _199 <= _231;
        uint _242 = fb35_slot(_54, 224u);
        bool _244 = (_242 >> 31u) != 0u;
        uint _258 = _232 ? (1u + _226) : _226;
        uint _263 = (_199 <= (_232 ? (_231 - _199) : _231)) ? (1u + _258) : _258;
        uint _270 = _144 - ((_263 * _198) << 1u);
        bool _277 = asuint(heap_Buffer_float4(min(fb35_slot(_54, 64u), 999999u)).Load(_111).x) > (_270 >> 1u);
        bool _278 = _263 > (_270 >> 3u);
        // The level's stride: word 4 of the constant view at byte 224 (raw; with its top bit set, in the heap view).
        uint _279 = (asuint(asfloat(heap_ByteAddressBuffer(min((_244 ? 606783u : _242), 999999u)).Load<uint>((min(((_244 ? (_242 << 4u) : 0u) + 16u), 2147483584u) >> 2u) * 4 + 0))) * (_96 >> 29u)) + (268435455u & _96);
        uint fb35_hits = asuint(heap_Buffer_float4(min(fb35_slot(_54, 96u), 999999u)).Load(_111).x);
        uint fb35_nearest = asuint(heap_Buffer_float4(min(fb35_slot(_54, 160u), 999999u)).Load(_111).x);
        uint _282 = (_98 & 131071u) | (((_198 >> 1u) <= fb35_hits) ? (536739840u & (fb35_nearest << 17u)) : 0u);
#ifdef LARP_COUNTS
        // Switch bit 13 (iproom.hlsli): the region 3592 found for the entry's probe, taken (emptied) whether or not the
        // bit is on; where the title's count tags nothing and 3592 gave it a room, the room.
        uint ipr_w = ipr_take(_98 & 131071u);
        if (ipr_on)
        {
            // Right sides before left (the checks tag_turned <= tag_takes, primary_tagged <= tag_takes).
            uint64_t t;
            larp_counts.InterlockedAdd64(FB35_TAKES_AT, 1ull, t);
        }
        if (ipr_on && !((_198 >> 1u) <= fb35_hits) && ((ipr_w & IPR_SET) != 0u) && ((ipr_w & 4095u) != 0u))
        {
            _282 = (_98 & 131071u) | (536739840u & (ipr_w << 17u));
            uint64_t o;
            larp_counts.InterlockedAdd64(FB35_TAGGED_AT, 1ull, o);
        }
        if (ipr_on)
        {
            // The region the new table's word holds before this pass's stores, carried over from last frame's table.
            uint ipr_was = (asuint(heap_RWBuffer_float(min(fb35_slot(_54, 192u), 999999u))[min(_279, 134217727u)]) >> 17u) & 4095u;
            if (ipr_was != ((_282 >> 17u) & 4095u))
            {
                uint64_t t;
                larp_counts.InterlockedAdd64(FB35_TURNED_AT, 1ull, t);
            }
        }
#endif
        uint _307;
        if (_278 ? false : (!_277))
        {
            _307 = _282;
        }
        else
        {
            uint _290 = ((uint(_278) | (_277 ? 4u : 0u)) << 29u) | _282;
            heap_RWBuffer_float4(min(fb35_slot(_54, 192u), 999999u))[min(_279, 134217727u)] = asfloat(_290).xxxx;
            _307 = _290;
        }
        if (!(_278 || _277))
        {
            uint _317 = min(fb35_slot(_54, 192u), 999999u);
            uint _321 = min(_279, 134217727u);
            heap_RWBuffer_float(_317)[_321] = asfloat((asuint(heap_RWBuffer_float(_317)[_321]) & 1073741824u) | _307);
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
