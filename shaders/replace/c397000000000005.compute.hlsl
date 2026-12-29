// C3PT (docs/topics/path-tracing.md "Full"), pass 5 `space`: two blocks beside each are asked for the strikes they kept, and
// what the three bring, each by its share, is the light of the block (a reservoir in space). A strike of another block's counts
// only where a ray from this one's point reaches it. The history of the next frame stays what pass 4 kept: what is shared here
// would come back to itself frame after frame and stand as patches.
//
// - The two are the same in every frame, and all are shaded, none drawn: what the last pass keeps from frame to frame is not to
//   change here with a new choice each time.
//
// From Tequila (GPL-3.0-or-later): `pt_gi_spatial.hlsl` and `pt_reservoir.hlsli`, by thefrizzynero and recompdev, after
// larp-more-better 0.9.0 (GPL-3.0-or-later). SPDX-License-Identifier: GPL-3.0-or-later

#include "path_tracing.hlsli"

static const uint NEIGHBOURS = 2u;
static const float NEIGHBOUR_REACH = 8.0f;   // blocks

// (Leaves let it through: pass 3 asked them for their alpha.)
bool reaches(Point p, Kept k)
{
    float3 from = start_of(p);
    float apart;
    float3 dir = way_to(k, from, apart);
    if (!(dot(dir, p.ng) > 0.0f)) return false;
    float end = min(min(apart * 0.98f - 0.01f, reach), leaves_sphere(from, dir, near_radius()));
    if (!(end > 0.0f)) return true;
    RayDesc ray = { from, 0.0f, dir, end };
    RayQuery<RAY_FLAG_SKIP_PROCEDURAL_PRIMITIVES | RAY_FLAG_CULL_NON_OPAQUE | RAY_FLAG_ACCEPT_FIRST_HIT_AND_END_SEARCH> q;
    q.TraceRayInline(near_scene, RAY_FLAG_CULL_BACK_FACING_TRIANGLES, 0x58u, ray);
    q.Proceed();
    return q.CommittedStatus() != COMMITTED_TRIANGLE_HIT;
}

[numthreads(8, 8, 1)]
void main(uint3 id : SV_DispatchThreadID)
{
    uint2 block = id.xy;
    if (any(block >= blocks)) return;
    uint n[N_WORDS] = (uint[N_WORDS])0;
    uint index = block_index(block);
    Camera cam = the_camera();
    Point p = point_of(block, cam.rays);
    [branch] if (!(p.z > 0.0f))
    {
        work.Store(light_at(index), 0xFFFFFFFFu);
        return;
    }
    Kept own = get_kept(kept_now, index);
    float3 light = brought(own, p) * own.weight;
    [branch] if (has(F_SPACE))
    {
        Kept ks[NEIGHBOURS + 1u];
        Point ps[NEIGHBOURS + 1u];
        ks[0] = own;
        ps[0] = p;
        uint found = 1u;
        uint state = still_stream(block, 5u);
        float turned = next(state) * TWO_PI;
        for (uint i = 0u; i < NEIGHBOURS; ++i)
        {
            float angle = turned + PI * float(i) + (next(state) - 0.5f);
            float away = NEIGHBOUR_REACH * sqrt(next(state));
            int2 beside = int2(block) + int2(round(away * float2(cos(angle), sin(angle))));
            if (any(beside < 0) || any(beside >= int2(blocks)) || all(beside == int2(block))) continue;
            Point q = point_of(uint2(beside), cam.rays);
            if (!(q.z > 0.0f) || !alike(p.ng, p.z, q.ng, q.here - p.here)) continue;
            ks[found] = get_kept(kept_now, block_index(uint2(beside)));
            ps[found] = q;
            if (ks[found].count == 0u) continue;
            n[N_NEIGHBOURS] += 1u;
            ++found;
        }
        // Each strike by how likely any of the points was to choose it.
        float3 alone = light;
        light = 0.0f;
        float lost = 0.0f;
        float asked = 0.0f;
        for (uint j = 0u; j < found; ++j)
        {
            asked += float(ks[j].count);
            float moved = j == 0u ? 1.0f : seen_from(ks[j], ps[j].here, p.here);
            float3 here = moved > 0.0f ? brought(ks[j], p) : 0.0f;
            if (!(luma(here) > 0.0f)) continue;
            float all_ = 0.0f;
            float there_ = 0.0f;
            for (uint m = 0u; m < found; ++m)
            {
                float j_to_m = m == j ? 1.0f : seen_from(ks[j], ps[j].here, ps[m].here);
                float t = j_to_m > 0.0f ? float(ks[m].count) * target_of(ks[j], ps[m]) * j_to_m : 0.0f;
                all_ += t;
                if (m == j) there_ = t;
            }
            float weight = there_ / max(all_, 1e-20f) * moved * ks[j].weight;
            if (!(weight > 0.0f) || !finite(weight)) continue;
            if (j == 0u || reaches(p, ks[j]))
            {
                light += here * weight;
                continue;
            }
            // (Not dark for it: the block's own strike alone has its part.)
            lost += float(ks[j].count);
            n[N_BLOCKED] += 1u;
        }
        light += alone * (lost / max(asked, 1.0f));
    }
    work.Store(light_at(index), min(packed_light(light), 0xFFFFFFFEu));
    [branch] if (counts_here(block)) counted(n);
}
