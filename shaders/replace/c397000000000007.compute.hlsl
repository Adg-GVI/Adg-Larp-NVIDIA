// C3PT (docs/topics/path-tracing.md "Full"), pass 7 `cache`: what the frame's strikes added to each cell of the radiance cache
// goes into the cell's mean, which remembers as many as CELL_MOST of them; a cell nothing strikes any more is given up.
//
// From Tequila (GPL-3.0-or-later): `pt_radiance_cache_resolve.hlsl`, by thefrizzynero and recompdev, after larp-more-better
// 0.9.0 (GPL-3.0-or-later). SPDX-License-Identifier: GPL-3.0-or-later

#include "path_tracing.hlsli"

static const uint CELL_MOST = 256u;
static const uint CELL_OLD = 60u;    // frames

[numthreads(64, 1, 1)]
void main(uint3 id : SV_DispatchThreadID)
{
    uint at = id.x * CACHE_BYTES;
    if (id.x >= CACHE_ENTRIES) return;
    uint4 a = cache.Load4(at);
    if (a.x == 0u) return;
    uint4 b = cache.Load4(at + 16u);
    uint count = min(b.x, 4096u);
    uint had = b.z & 0xFFFFu;
    uint age = b.z >> 16u;
    if (count == 0u)
    {
        if (age >= CELL_OLD)
        {
            cache.Store4(at, 0u);
            cache.Store4(at + 16u, 0u);
        }
        else
        {
            cache.Store(at + 24u, had | ((age + 1u) << 16u));
        }
        return;
    }
    float3 fresh = float3(a.yzw) * (1.0f / (CACHE_UNIT * float(count)));
    float3 mean = lerp(unpacked_light(b.y), fresh, float(count) / float(count + had));
    cache.Store3(at + 4u, 0u);
    cache.Store4(at + 16u, uint4(0u, packed_light(mean), min(had + count, CELL_MOST), 0u));
}
