// meter.hlsli: the light on the screen, for a run's log with ray tracing off and on (C3NORT,
// docs/topics/ray-tracing-off.md "Counters"): b48d48f8304e5bd3's first group of a dispatch looks at 32 x 18 points of
// the picture and keeps geometric means at 0x2a0-0x2cf of the counters' buffer, which the layer logs once a second.
// Units: before the store scale (the bounce history t243 and the lit picture t240, each times word 0 of table 4
// +0x4c0), so the two modes compare whatever their exposure. Compiled alone (NORT_METER_ONLY) the file is the title's
// pass with this meter and nothing else changed, for a run with ray tracing on.
// Include after nort_rooms and nort_is_room.

#ifndef C3NORT_METER_HLSLI
#define C3NORT_METER_HLSLI

#define NORT_METER_AT 0x2a0u    // 12 floats: surfaces of rooms: bounce, lit; the outside's: bounce, lit; the sky: lit;
                                //   the store scale; then the points behind each mean, in the same order; dispatches

// `lane` 0-31: a column of the points. Every lane of the one wave takes part.
void nort_meter(uint table4, uint lane)
{
#ifdef LARP_COUNTS
    float luma_at = gi_table_word(table4, 1216u, 0u);
    uint bw, bh, lw, lh;
    gi_bounce.GetDimensions(bw, bh);
    gi_radiance.GetDimensions(lw, lh);
    float2 room_b = 0.0f;
    float2 room_l = 0.0f;
    float2 out_b = 0.0f;
    float2 out_l = 0.0f;
    float2 sky_l = 0.0f;
    if ((bw != 0u) && (bh != 0u) && (luma_at > 0.0f))
    {
        [loop]
        for (uint y = 0u; y < 18u; y++)
        {
            uint2 px = uint2((lane * 2u + 1u) * bw / 64u, (y * 2u + 1u) * bh / 36u);
            float4 t = heap_Texture2D_float4(min(gi_table_slot(table4, 3040u), GI_NULL_SLOT)).Load(int3(px, 0));
            uint instance = (uint(255.0f * t.w) << 8u) | uint(255.0f * t.z);
            bool sky = instance == 65535u;
            NortRooms r = nort_rooms(table4, instance);
            bool room = nort_is_room(r.a);
            float b = gi_luma(gi_bounce.Load(int3(px, 0)).xyz) * luma_at;
            float l = ((lw != 0u) && (lh != 0u)) ? (gi_luma(gi_radiance.Load(int3(min(px / 2u, uint2(lw, lh) - 1u), 0)).xyz) * luma_at) : 0.0f;
            float2 vb = ((b > 0.0f) && (b < 1.0e6f)) ? float2(log2(b), 1.0f) : float2(0.0f, 0.0f);
            float2 vl = ((l > 0.0f) && (l < 1.0e6f)) ? float2(log2(l), 1.0f) : float2(0.0f, 0.0f);
            if (sky)
            {
                sky_l += vl;
            }
            else if (room)
            {
                room_b += vb;
                room_l += vl;
            }
            else if (r.a == 0u)
            {
                out_b += vb;
                out_l += vl;
            }
        }
    }
    float4 s0 = WaveActiveSum(float4(room_b, room_l));
    float4 s1 = WaveActiveSum(float4(out_b, out_l));
    float2 s2 = WaveActiveSum(sky_l);
    if (WaveIsFirstLane())
    {
        float4 m = float4(exp2(s0.x / max(s0.y, 1.0f)), exp2(s0.z / max(s0.w, 1.0f)), exp2(s1.x / max(s1.y, 1.0f)), exp2(s1.z / max(s1.w, 1.0f)));
        m = float4((s0.y > 0.0f) ? m.x : 0.0f, (s0.w > 0.0f) ? m.y : 0.0f, (s1.y > 0.0f) ? m.z : 0.0f, (s1.w > 0.0f) ? m.w : 0.0f);
        gi_counts.Store4(NORT_METER_AT, asuint(m));
        gi_counts.Store4(NORT_METER_AT + 16u, asuint(float4((s2.y > 0.0f) ? exp2(s2.x / max(s2.y, 1.0f)) : 0.0f,
                                                            gi_table_word(table4, 736u, 4u), s0.y, s0.w)));
        gi_counts.Store3(NORT_METER_AT + 32u, asuint(float3(s1.y, s1.w, s2.y)));
        uint o;
        gi_counts.InterlockedAdd(NORT_METER_AT + 44u, 1u, o);
    }
#endif
}

// The sun cascades' constants for the marched probes (cascade.hlsli, icmarch.hlsli, icact.hlsli), where
// CS_ShadowRenderTiledCascades 191ecaed66eea3b1 has not copied them since this pass last ran: indoors the title
// gives it no groups (runs c3nort45off: 191e 0 dispatches in six windows, every ray of 3592 and b58e `no_copy`).
// This pass binds the same constants (table 5 +0x1e0: the gate at byte 60, the light's columns at 0, 16 and 32, the
// cascades' scale from 144 and offset from 208, as 191e's table 1 +0xe0). The one wave of the dispatch's group 0.
#define NORT_CASC_AT 0xc00u
#define NORT_CASC_WORDS 116u
#define NORT_CASC_STAMP_AT 0xdfcu   // 191e's copies and these
#define NORT_CASC_SEEN_AT 0xdf8u    // that stamp as this pass left it
void nort_casc_copy(uint table5, uint lane)
{
#ifdef LARP_COUNTS
    uint2 w = uint2(0u, 0u);
    if (WaveIsFirstLane())
    {
        w = uint2(gi_counts.Load(NORT_CASC_STAMP_AT), gi_counts.Load(NORT_CASC_SEEN_AT));
    }
    w = WaveReadLaneFirst(w);
    uint e = gi_table_slot(table5, 480u);
    bool top = (e >> 31u) != 0u;
    uint slot = min(top ? GI_HEAP_VIEW : e, GI_NULL_SLOT);
    uint base = top ? (e << 4u) : 0u;
#ifdef LARP_DEV_COUNTS
    // C3HUNT: read b48d's own gate even when 191e supplied the copy. A null or short view
    // would read back zero as well. Split out the dispatches that must copy for themselves.
    if (WaveIsFirstLane())
    {
        const uint sums = 0x9b8d0u;
        uint bytes;
        heap_ByteAddressBuffer(slot).GetDimensions(bytes);
        bool readable = slot != GI_NULL_SLOT && base <= 2147483584u - 60u && bytes >= base + 64u;
        uint kind = 3u;
        if (readable) kind = heap_ByteAddressBuffer(slot).Load(base + 60u) != 0u ? 1u : 2u;
        uint64_t old;
        gi_counts.InterlockedAdd64(sums, 1ull, old);
        gi_counts.InterlockedAdd64(sums + 8u * kind, 1ull, old);
        if (w.x == w.y)
        {
            gi_counts.InterlockedAdd64(sums + 32u, 1ull, old);
            gi_counts.InterlockedAdd64(sums + 32u + 8u * kind, 1ull, old);
        }
    }
#endif
    if (w.x == w.y)
    {
        [unroll]
        for (uint k = 0u; k < 4u; k++)
        {
            uint i = lane + 32u * k;
            if (i < NORT_CASC_WORDS)
            {
                gi_counts.Store(NORT_CASC_AT + 4u * i, heap_ByteAddressBuffer(slot).Load(min(base + 4u * i, 2147483584u) & ~3u));
            }
        }
    }
    if (WaveIsFirstLane())
    {
        uint was = w.x;
        if (w.x == w.y)
        {
            gi_counts.InterlockedAdd(NORT_CASC_STAMP_AT, 1u, was);
            was = was + 1u;
        }
        gi_counts.Store(NORT_CASC_SEEN_AT, was);
    }
#endif
}

#endif
