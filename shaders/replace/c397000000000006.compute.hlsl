// C3PT (docs/topics/path-tracing.md "Full"), pass 6 `write`: every pixel's light from the 3 x 3 blocks about it, by how close
// each lies to the pixel's own surface, into the texture the title's temporal resolve reads next. A pixel with no like block (a
// leaf, an edge, the sky) keeps the title's light.
//
// From Tequila (GPL-3.0-or-later): `pt_gi_write.hlsl`, by thefrizzynero and recompdev, after larp-more-better 0.9.0
// (GPL-3.0-or-later). SPDX-License-Identifier: GPL-3.0-or-later

#include "path_tracing.hlsli"

[numthreads(8, 8, 1)]
void main(uint3 id : SV_DispatchThreadID)
{
    uint2 at = id.xy;
    if (any(at >= size) || any(float2(at) >= screen.xy)) return;
    float depth = depth_at(int2(at));
    if (!(depth > 0.0f)) return;
    uint n[N_WORDS] = (uint[N_WORDS])0;
    float4 own = 0.0f;
    float3 stock;
    [branch] if (has(F_PLAIN))
    {
        own = plain[at];
        stock = own.xyz;
    }
    else
    {
        stock = unpacked(packed[at]);
    }
    float3 lit = max(stock, 0.0f);
    float unit_ = unit_of(4u);
    bool got = false;
    [branch] if (unit_ > 0.0f && !is_leaf(at))
    {
        Camera cam = the_camera();
        float z = far_of(cam, depth);
        float3 here = place(cam.rays, int2(at), z);
        float3 ns = shaded_normal(normal_tex.Load(int3(at, 0)).xyz);
        float3 sum = 0.0f;
        float total = 0.0f;
        int2 middle = int2(at >> 1u);
        float plane = max(0.025f, 0.015f * z);
        for (int y = -1; y <= 1; ++y)
        {
            for (int x = -1; x <= 1; ++x)
            {
                int2 block = middle + int2(x, y);
                if (any(block < 0) || any(block >= int2(blocks))) continue;
                uint light = work.Load(light_at(block_index(uint2(block))));
                if (light == 0xFFFFFFFFu) continue;
                Point q = point_of(uint2(block), cam.rays);
                if (!(q.z > 0.0f)) continue;
                float2 apart = abs(float2(pixel_of(uint2(block))) - float2(at));
                float weight = max(1.0f - apart.x * 0.25f, 0.0f) * max(1.0f - apart.y * 0.25f, 0.0f);
                weight *= saturate(1.0f - abs(dot(q.ng, here - q.here)) / plane);
                weight *= saturate((dot(ns, q.ns) - 0.8f) * 5.0f);
                sum += weight * unpacked_light(light);
                total += weight;
            }
        }
        [branch] if (total > 1e-3f)
        {
            float3 v = sum * (unit_ / total);
            if (finite(v))
            {
                lit = min(max(v, 0.0f), 65408.0f);
                got = true;
            }
        }
    }
    [branch] if (got)
    {
        [branch] if (has(F_PLAIN)) plain[at] = float4(lit, own.w);
        else packed[at] = repacked(lit);
    }
    [branch] if (counts_here(at))
    {
        n[got ? N_PIXELS : N_STOCK] = 1u;
        n[N_BEFORE] = uint(clamp(luma(max(stock, 0.0f)), 0.0f, 64.0f) * 256.0f);
        n[N_AFTER] = uint(clamp(luma(lit), 0.0f, 64.0f) * 256.0f);
        counted(n);
    }
}
