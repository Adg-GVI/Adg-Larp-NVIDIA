// C3HUNT: isolate the two inputs of 48e7 in a held view. Only the dev
// flavor of 34fb includes this file. NORT_FLAGS_AT bits 20..22 are
// meter, diffuse, glossy. Title rejection, metadata and age stay intact.
// The two bands measure the doorway mat and wood in the 3440 x 1440
// reference picture. They never select where to change a weight.
uint pin_band(float2 uv)
{
    float2 px = uv * float2(3440.0f, 1440.0f);
    if (px.x < 1984.0f || px.x >= 2192.0f || px.y < 912.0f || px.y >= 1152.0f)
        return 0u;
    return px.y < 960.0f ? 1u : 2u;
}

void pin_add(uint band, uint offset, uint4 counts)
{
    // Both bands can be in one wave. Never let the first lane choose
    // the destination of a different lane's contribution.
    [unroll] for (uint i = 1u; i <= 2u; ++i)
    {
        uint4 sums = WaveActiveSum(band == i ? counts : uint4(0u, 0u, 0u, 0u));
        if (WaveIsFirstLane() && any(sums))
        {
            uint at = 0x9b920u + (i - 1u) * 128u + offset;
            uint64_t before;
            [unroll] for (uint j = 0u; j < 4u; ++j)
                if (sums[j] > 0u) gi_counts.InterlockedAdd64(at + 8u * j, uint64_t(sums[j]), before);
        }
    }
}

// The diffuse resolve is linear. Reduce its new light to a quarter.
float pin_weight(uint band, uint offset, bool eligible, bool change,
                 float weight, float3 now, float3 old)
{
    eligible = eligible && weight > 0.0f && weight < 1.0f;
    float result = eligible && change ? 0.75f + weight * 0.25f : weight;
    if (band != 0u)
    {
        const float3 rgb = float3(0.2125f, 0.7154f, 0.0721f);
        float a = dot(now, rgb);
        float b = dot(old, rgb);
        float step = eligible && a >= 0.0f && b >= 0.0f && a + b > 0.0f && a + b < 1.0e20f
            ? 65536.0f * (abs(a - b) / (a + b)) : 0.0f;
        uint before = uint(round(step * (1.0f - weight)));
        uint after = (result > weight) ? uint(round(step * (1.0f - result))) : before;
        pin_add(band, offset, uint4(uint(eligible), uint(result > weight), before, after));
    }
    return result;
}

// The glossy resolve maps new and old light with different reciprocals
// A and B before blending with history weight w. After its inverse, the
// linear update is (new-old) * (1-w)*A / ((1-w)*A + w*B). Scaling 1-w
// inside that quotient instead biases the result for unequal luminances.
// Keep the title's entire resolve, then scale only the linear update.
// Both inputs here are scene light, before the next storage exposure.
float3 pin_gloss(uint band, bool eligible, bool change, float3 resolved, float3 old)
{
    const float3 rgb = float3(0.2125f, 0.7154f, 0.0721f);
    eligible = eligible && all(old >= 0.0f) && all(resolved >= 0.0f)
        && any(old > 0.0f) && all(old + resolved < 1.0e20f);
    bool adjust = eligible && change;
    precise float3 delta = resolved - old;
    precise float3 update = adjust ? delta * 0.25f : delta;
    if (band != 0u)
    {
        float total = dot(old + resolved, rgb);
        float scale = (eligible && total > 0.0f) ? 65536.0f / total : 0.0f;
        uint before = eligible ? uint(round(abs(dot(delta, rgb)) * scale)) : 0u;
        uint after = adjust ? uint(round(abs(dot(update, rgb)) * scale)) : before;
        pin_add(band, 96u, uint4(uint(eligible), uint(adjust), before, after));
    }
    return adjust ? old + update : resolved;
}
