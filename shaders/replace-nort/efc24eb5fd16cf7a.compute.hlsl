// efc24eb5fd16cf7a, compute: CS_IrradianceCache_InsideGeometryCheck, without ray tracing (CGBJ C3NORT; switch bit 9
// roomb58e, icroom.hlsli; docs/topics/ray-tracing-off.md "The irradiance cache's rooms").
//
// The set without ray tracing (README.md beside this file): no ray query; the translation's code (larp translate of the
// play cache's container, dxil-spirv, SPIRV-Cross; its bindings restored as the run makes them, README "How a file here
// is made": heap view 606783, slots clamped to 999999), the program's ISA read alongside (dxc_xs -dumpbin: the same
// loads, compares and two stores).
// Per cache entry the irradiance cache updated (table +0x0, its count in +0x20's word 13): the virtual table's word
// (+0xc0, at the entry's cell: the cell's index plus its level times +0xe0's word 5) becomes the entry's index (17 bits)
// with the room of its nearest hits (bits 17-28: the low 12 bits of +0xa0's word, the resolves' least
// (f16(t) << 16) | room) where more than 31 of its rays hit a room's instance (+0x60, the resolves' count), else region
// 0; bit 29 (inside) where b58e's count at +0x80 says more than a sixteenth of its rays met a back face (its bits 7 up
// against bits 0-6 >> 4), bit 31 where +0x40 (b58e's other count) is over half of the rays (bits 0-6 >> 1); otherwise
// bit 30 of the word before is kept.
// Without ray tracing no resolve runs (no ray hits), so +0x60 stays 0 and every entry region 0: every light of a room
// then gets SH 0 from CS_LightMixer_SampleIrradianceCache b957ea3d24638c72 (c3nort82buf). With LARP_COUNTS (the .inputs:
// b58e's counters' block, declared alike) and switch bit 9, an entry the title's count leaves untagged takes the camera's
// room where more than 31 of its rays met that room's cells in b58e (icroom.hlsli icr_take, which empties the entry's
// count either way); counted in room_probes. Without LARP_COUNTS this file is the translation's code.

ByteAddressBuffer table_lists : register(t252, space1);
cbuffer _28_30 : register(b0, space0)
{
    float4 _30_m0[3] : packoffset(c0);
};

#ifdef LARP_COUNTS
globallycoherent RWByteAddressBuffer larp_counts : register(u252, space1);
#define NORT_FLAGS_BUFFER larp_counts
#include "flags.hlsli"
#define ICR_BUFFER larp_counts
#include "icroom.hlsli"
#define EFC2_ROOM_PROBES_AT (0x580u + 8u * 12u)   // b58e's block (both .inputs alike): word 12, room_probes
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

// The heap slot of the view at byte `b` of the table at user-data dword 5 (README "Descriptors").
uint efc2_slot(uint table, uint b)
{
    return asuint(asfloat(table_lists.Load<uint>((min((((table + b) >> 5u) << 2u), 2147483584u) >> 2u) * 4 + 0)));
}

void comp_main()
{
    uint4 _52 = asuint(_30_m0[1u]);
    uint _53 = _52.y;
    uint _56 = ((gl_WorkGroupID.x + asuint(_30_m0[2u]).z) << 5u) + gl_LocalInvocationIndex;
#ifdef LARP_COUNTS
    // Switch bit 9: the camera's room (0: none, or the bit off), once a wave, before the branch.
    uint icr_r = nort_flag(NORT_FLAG_ROOMB58E) ? icr_room() : 0u;
#endif
    if (asuint(heap_Buffer_float4(min(efc2_slot(_53, 32u), 999999u)).Load(min(13u, 134217727u)).x) > _56)
    {
        float4 _92 = heap_Buffer_float4(min(efc2_slot(_53, 0u), 999999u)).Load(min(_56, 134217727u));
        uint _94 = asuint(_92.x);
        uint _96 = asuint(_92.y);
        uint _109 = min(_96, 134217727u);
        uint _112 = asuint(heap_Buffer_float4(min(efc2_slot(_53, 128u), 999999u)).Load(_109).x);
        uint _171 = efc2_slot(_53, 224u);
        bool _174 = (_171 >> 31u) != 0u;
        uint _195 = _112 >> 7u;
        uint _203 = _112 - (_195 << 7u);
        uint efc2_hits = asuint(heap_Buffer_float4(min(efc2_slot(_53, 96u), 999999u)).Load(_109).x);
        uint efc2_nearest = asuint(heap_Buffer_float4(min(efc2_slot(_53, 160u), 999999u)).Load(_109).x);
        uint _210 = (_96 & 131071u) | ((31u < efc2_hits) ? (536739840u & (efc2_nearest << 17u)) : 0u);
#ifdef LARP_COUNTS
        // Switch bit 9 (icroom.hlsli): the entry's rays that met the camera's room in b58e, taken (emptied) whether or
        // not the bit is on; where the title's count tags nothing and more than 31 met the room, the room.
        uint icr_n = icr_take(_96);
        if ((icr_r != 0u) && !(31u < efc2_hits) && (icr_n > ICR_MORE))
        {
            _210 = (_96 & 131071u) | (536739840u & (icr_r << 17u));
            uint64_t o;
            larp_counts.InterlockedAdd64(EFC2_ROOM_PROBES_AT, 1ull, o);
        }
#endif
        // The level's stride: word 5 of the constant view at byte 224 (raw; with its top bit set, in the heap view).
        uint _211 = (asuint(heap_ByteAddressBuffer(min((_174 ? 606783u : _171), 999999u)).Load<uint>(((min(((_174 ? (_171 << 4u) : 0u) + 16u), 2147483584u) >> 2u) + 1u) * 4 + 0)) * (_94 >> 29u)) + (268435455u & _94);
        bool _212 = _195 > (_203 >> 4u);
        bool _213 = asuint(heap_Buffer_float4(min(efc2_slot(_53, 64u), 999999u)).Load(_109).x) > (_203 >> 1u);
        uint _238;
        if (_213 ? false : (!_212))
        {
            _238 = _210;
        }
        else
        {
            uint _221 = ((uint(_212) | (_213 ? 4u : 0u)) << 29u) | _210;
            heap_RWBuffer_float4(min(efc2_slot(_53, 192u), 999999u))[min(_211, 134217727u)] = asfloat(_221).xxxx;
            _238 = _221;
        }
        if (!(_213 || _212))
        {
            uint _248 = min(efc2_slot(_53, 192u), 999999u);
            uint _252 = min(_211, 134217727u);
            heap_RWBuffer_float(_248)[_252] = asfloat((asuint(heap_RWBuffer_float(_248)[_252]) & 1073741824u) | _238);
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
