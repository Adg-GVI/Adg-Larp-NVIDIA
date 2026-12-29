// C3PT (docs/topics/path-tracing.md "Full"), pass 4 `time`: what a block's strikes send back; one of them is kept, by what it
// brings; and the strike the block kept in the last frame is weighed against it, so that a light once found is not lost again
// (a reservoir in time, after ReSTIR GI, Ouyang and others 2021).
//
// - A strike sends back its base colour times the light on it: the sun's and a lamp's of pass 3, and the title's irradiance
//   cache for the rest. The light on it goes into the radiance cache too, and where a cell of it is made of enough, its mean
//   stands for the single draw: which lamp was drawn no longer shows. Where it is not, the lamp's light is left out: a strike in a
//   hundred that a lamp near it lights would stand for its pixel until the next one, and that is what flickers.
// - The sky is the irradiance cache's light from the ray's direction, over pi: soft, and the same from frame to frame.
// - The last frame's block is found by the title's own motion vector: what stands still has its own again and again, and no
//   other's, since a strike may be out of sight of a point beside the one it was kept for. It counts only where its point lies on
//   the same surface, and at most as KEPT_MOST frames; a strike older than KEPT_OLD frames counts less, so that a light that went
//   out goes.
//
// From Tequila (GPL-3.0-or-later): `pt_gi_temporal.hlsl` and `pt_reservoir.hlsli`, by thefrizzynero and recompdev, after
// larp-more-better 0.9.0 (GPL-3.0-or-later). SPDX-License-Identifier: GPL-3.0-or-later

#include "path_tracing.hlsli"

static const uint KEPT_MOST = 20u;
static const uint KEPT_OLD = 24u;
static const uint KEPT_OLD_MOST = 4u;
// The most a lamp's light on one strike counts in its cell's mean, as the picture is exposed: some ten times a lit wall.
static const float LAMP_MOST = 16.0f;

// The camera of the last frame, relative to this one's. Its projection takes a place relative to this frame's camera to that
// frame's picture: its centre is the one place it takes to nothing.
float3 eye_before(out bool good)
{
    float4 r0 = asfloat(view_before.Load4(past(5u) + 416u));
    float4 r1 = asfloat(view_before.Load4(past(5u) + 432u));
    float4 r2 = asfloat(view_before.Load4(past(5u) + 448u));
    float4 r3 = asfloat(view_before.Load4(past(5u) + 464u));
    float3 a = r0.xyw;
    float3 b = r1.xyw;
    float3 c = r2.xyw;
    float3 d = -r3.xyw;
    float det = dot(a, cross(b, c));
    good = finite(det) && abs(det) > 1e-12f;
    float3 eye = good ? float3(dot(d, cross(b, c)), dot(a, cross(d, c)), dot(a, cross(b, d))) / det : 0.0f;
    good = good && finite(eye);
    return good ? eye : 0.0f;
}

// What the light on a strike is, and so what it sends back.
float3 sent_back(Struck s, float2 units, inout uint n[N_WORDS])
{
    float3 off = s.at + s.normal * max(0.05f, 0.0018f * length(s.at));
    float3 cached;
    uint found = ic_at(off, s.normal, cached);
    n[found == IC_LIT ? N_CACHED : found == IC_OUTSIDE ? N_OUTSIDE : N_UNLIT] += 1u;
    if (found == IC_LIT && !(most(cached) > 0.0f)) n[N_DARK] += 1u;
    if (found == IC_GONE) n[N_GONE] += 1u;
    if (found == IC_PAST) n[N_PAST] += 1u;
    float3 on_it = s.direct + units.y * cached;
    float bright = luma(s.lamp) * units.x;
    float3 lamp = bright > LAMP_MOST ? s.lamp * (LAMP_MOST / bright) : s.lamp;
    [branch] if (has(F_CACHE) && has(F_WORLD))
    {
        CacheKey key = cache_key(s.at, s.normal);
        cache_add(key, (on_it + lamp) * units.x);
        float3 mean;
        if (cache_mean(key, mean))
        {
            n[N_MEANS] += 1u;
            on_it = mean / units.x;
        }
        else if (bright > 0.0f)
        {
            n[N_WITHHELD] += 1u;
        }
    }
    else
    {
        on_it += lamp;
    }
    return on_it * s.albedo * (1.0f / PI);
}

float3 from_sky(Point p, float3 dir, float2 units)
{
    float3 light;
    return ic_at(start_of(p), dir, light) == IC_LIT ? units.y * light * (1.0f / PI) : 0.0f;
}

// The light the title has for the pixel, in the scene's units.
float3 stock_at(uint2 at, float unit_)
{
    float3 v;
    [branch] if (has(F_PLAIN)) v = plain[at].xyz;
    else v = unpacked(packed[at]);
    return finite(v) ? max(v, 0.0f) / unit_ : 0.0f;
}

// The last frame's kept strike for this pixel, its places made relative to this frame's camera.
bool from_before(Point p, uint2 at, float3x3 rays_before, float3 eye, inout uint state, out Kept k, out Point q)
{
    k = no_strike();
    q = (Point)0;
    float2 uv = (float2(at) + 0.5f) * screen.zw;
    float2 scale = asfloat(camera.Load2(past(0u) + 76u));
    float2 before = (uv + scale * motion_tex.SampleLevel(s_linear, uv, 0.0f)) * screen.xy;
    if (!all(before >= 0.0f) || !all(before < screen.xy)) return false;
    // Where that is between two blocks' pixels, either, as often as it lies close to it: with the nearest always, a slow turn of the
    // camera would leave each strike standing on the picture while the surface goes by under it. Then the nearest.
    float2 between = (before - 0.5f) * 0.5f;
    float2 drawn_ = float2(next(state), next(state));
    for (uint i = 0u; i < 2u; ++i)
    {
        // (Up to a hundredth of a block is none: what stands still keeps its own.)
        int2 block = int2(floor(between + (i == 0u ? clamp(drawn_, 0.01f, 0.99f) : 0.5f)));
        if (any(block < 0) || any(block >= int2(blocks))) continue;
        Kept there_ = get_kept(kept_before, block_index(uint2(block)));
        if (there_.count == 0u || !(there_.z > 0.0f)) continue;
        float3 here = place(rays_before, 2 * block, there_.z) + eye;
        // (What moves by itself is found by its motion vector, but its point then lies elsewhere: it starts anew.)
        if (!alike(p.ng, p.z, there_.ng, here - p.here)) continue;
        k = there_;
        if (k.normal != SKY) k.at += eye;
        q.here = here;
        q.ns = there_.ng;
        q.ng = there_.ng;
        q.z = there_.z;
        return true;
    }
    return false;
}

[numthreads(8, 8, 1)]
void main(uint3 id : SV_DispatchThreadID)
{
    uint2 block = id.xy;
    if (any(block >= blocks)) return;
    uint n[N_WORDS] = (uint[N_WORDS])0;
    uint index = block_index(block);
    Camera cam = the_camera();
    // The view of this frame, for the next: behind the last block.
    [branch] if (index == 0u)
    {
        uint at = KEPT_BYTES * block_count();
        kept_now.Store4(at, asuint(float4(cam.rays[0], 0.0f)));
        kept_now.Store4(at + 16u, asuint(float4(cam.rays[1], 0.0f)));
        kept_now.Store4(at + 32u, asuint(float4(cam.rays[2], 0.0f)));
        kept_now.Store4(at + 48u, uint4(frame, 0u, 0u, 0u));
    }
    Point p = point_of(block, cam.rays);
    float2 units = float2(unit_of(4u), unit_of(8u));
    [branch] if (!(p.z > 0.0f) || !(units.x * units.y > 0.0f))
    {
        put_kept(kept_now, index, no_strike());
        return;
    }
    uint2 at = pixel_of(block);
    uint state = stream(block, 4u);
    float3 from = start_of(p);
    float3 stock = stock_at(at, units.x);
    // (A bright lamp's one strike beside a dark pixel is not to be seen as a spark: all is told in parts of the pixel's light.)
    float cap = firefly * max(luma(stock), 1e-6f / units.x);

    // This frame's strikes: one kept, drawn by what it brings. Their directions come as often as their cosine.
    Kept kept = no_strike();
    kept.z = p.z;
    kept.ng = p.ng;
    float total = 0.0f;
    float of_it = 0.0f;
    for (uint i = 0u; i < RAYS; ++i)
    {
        Struck s = get_struck(strike_at(index, i));
        if (s.kind == STRUCK_NONE) continue;
        float3 light = s.kind == STRUCK ? sent_back(s, units, n) : from_sky(p, s.at, units);
        if (!finite(light)) continue;
        float bright = luma(light);
        if (bright > cap)
        {
            light *= cap / bright;
            bright = cap;
            n[N_CLAMPED] += 1u;
        }
        total += bright;
        if (bright > 0.0f && next(state) * total <= bright)
        {
            kept.at = s.at;
            kept.normal = s.kind == STRUCK ? packed_normal(s.normal) : SKY;
            kept.light = light;
            of_it = bright;
        }
    }
    // What it brings to the point over the odds it was struck and kept at.
    float brings = target_of(kept, p);
    float apart;
    float cosine = max(dot(way_to(kept, p.here, apart), p.ns), 0.0f);
    kept.weight = of_it > 0.0f && cosine > 1e-4f ? (total / float(RAYS)) / of_it * (PI / cosine) : 0.0f;
    kept.count = 1u;
    kept.age = 0u;

    [branch] if (has(F_TIME) && has(F_HISTORY))
    {
        uint view = KEPT_BYTES * block_count();
        float3x3 rays_before = float3x3(asfloat(kept_before.Load3(view)), asfloat(kept_before.Load3(view + 16u)),
                                        asfloat(kept_before.Load3(view + 32u)));
        bool good;
        float3 eye = eye_before(good);
        Kept old;
        Point q;
        [branch] if (good && kept_before.Load(view + 48u) == frame - 1u && from_before(p, at, rays_before, eye, state, old, q))
        {
            n[N_KEPT] += 1u;
            uint count = min(old.count, KEPT_MOST - 1u);
            if (old.age >= KEPT_OLD) count = min(count, KEPT_OLD_MOST);
            n[N_AGE] += count;
            float moved = seen_from(old, q.here, p.here);
            float old_here = moved > 0.0f ? target_of(old, p) : 0.0f;
            // Each strike by how likely either frame was to choose it (the balance heuristic).
            float mine_there = 0.0f;
            float back = seen_from(kept, p.here, q.here);
            if (back > 0.0f) mine_there = target_of(kept, q) * back;
            float mine = brings / max(brings + float(count) * mine_there, 1e-20f) * brings * kept.weight;
            float old_there = target_of(old, q);
            float theirs = float(count) * old_there / max(float(count) * old_there + old_here * moved, 1e-20f)
                         * old_here * moved * old.weight;
            if (!(theirs > 0.0f) || !finite(theirs)) theirs = 0.0f;
            if (!(mine > 0.0f) || !finite(mine)) mine = 0.0f;
            float sum = mine + theirs;
            bool take = theirs > 0.0f && next(state) * sum < theirs;
            if (take)
            {
                kept.at = old.at;
                kept.normal = old.normal;
                kept.light = old.light;
                kept.age = old.age + 1u;
            }
            float chosen = take ? old_here : brings;
            kept.weight = chosen > 0.0f ? sum / chosen : 0.0f;
            kept.count = count + 1u;
        }
        else
        {
            n[N_NEW] += 1u;
        }
    }
    if (!finite(kept.weight)) kept.weight = 0.0f;
    put_kept(kept_now, index, kept);
    [branch] if (counts_here(block)) counted(n);
}
