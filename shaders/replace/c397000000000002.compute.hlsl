// C3PT (docs/topics/path-tracing.md "Full"), pass 2 `points`: the first pixel of each 2 x 2 block: how far it is, the normal
// it is shaded with and the normal of its surface. No program of the title's; path_tracing.hlsli has the
// rest and the credits. SPDX-License-Identifier: GPL-3.0-or-later

#include "path_tracing.hlsli"

[numthreads(8, 8, 1)]
void main(uint3 id : SV_DispatchThreadID)
{
    uint2 block = id.xy;
    if (any(block >= blocks)) return;
    uint4 w = 0u;
    uint2 at = pixel_of(block);
    [branch] if (all(float2(at) < screen.xy) && all(at < size))
    {
        float depth = depth_at(int2(at));
        [branch] if (depth > 0.0f && !is_leaf(at))
        {
            Camera cam = the_camera();
            float z = far_of(cam, depth);
            float3 here = place(cam.rays, int2(at), z);
            [branch] if (finite(z) && z > 0.0f && finite(here))
            {
                float3 ns = shaded_normal(normal_tex.Load(int3(at, 0)).xyz);
                float3 ng = flat_normal(cam, int2(at), z, here, ns);
                w = uint4(asuint(z), packed_normal(ns), packed_normal(ng), 0u);
            }
        }
    }
    work.Store4(point_at(block_index(block)), w);
}
