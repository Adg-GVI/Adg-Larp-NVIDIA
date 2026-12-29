// From LMB-Smoove 1.0.0 (GPL-3.0-or-later), by way of Fidelity; docs/topics/lamp-shadows.md "The sun by rays".
//
// sun_hair.hlsli: the sun's near rays and characters' hair. An addition of ours.
//
// What the title does: the near walk's mask (0xE5) takes hair (one instance, the only one under mask 0x01,
// its triangles opaque and culled on neither face), but the scene it walks is the sun's own, made without
// hair, and the far walk, over a list of the main scene, leaves hair out by its mask (0xA0). So no sun ray
// meets hair, and the title lays its cascaded shadow maps over the tiles around hair instead
// (CS_ShadowRenderTiledMiscHair*). The layer puts hair in the sun's scene (apps/larp hair.rs,
// LARP_HAIR_SUN_SHADOWS) and leaves those maps out (larp-shader `by_hash.rs` SUN_TILES).
//
// What this adds: a ray from a hair, or from the skin under it, meets the strand it stands on. As with the
// lamps' rays (trace_shadow_rays.hlsli, HAIR_GAP), a hair hit nearer than SUN_HAIR_GAP (metres) is not taken.
// Every near walk stands in a loop of up to three:
//   0: the title's mask. Only a hit nearer than the gap goes on, hair or not: the walk ends at the first
//      hit it finds, and what kind of thing it was needs no look at its record.
//   1: without hair. A hit is the ray's; none goes on.
//   2: hair alone, from the gap on.
// A ray that meets nothing, or something farther than the gap, is walked once, as before.
//
// What the scene holds (CSGenerateHairVB): each strand a thin opaque strip where the strand is, no hull. So the
// sunny side's outer strands stand free and stay lit, and what lies under them goes dark strand by strand.
//
// The gap is the lamps'. 0, 1 and 3 cm made no difference on a head close up (c3light18: flicker 0.57 to 0.58, light
// 36.2 to 36.8).

#ifndef LARP_SUN_HAIR_INCLUDED
#define LARP_SUN_HAIR_INCLUDED

static const float SUN_HAIR_GAP = 0.01f;

uint sun_hair_mask(uint pass)
{
    return (pass == 0u) ? 0xE5u : ((pass == 1u) ? 0xE4u : 0x01u);
}

// Whether the ray is walked once more after walk `pass`, and from where (`tmin`). `count`: the walk's
// candidates; past 0xfffe it was stopped, which the program takes for a shadow, and stays so.
bool sun_hair_again(uint pass, bool hit, float t, uint count, inout float tmin)
{
    if (pass == 0u)
    {
        return hit && (t < SUN_HAIR_GAP);
    }
    if ((pass == 1u) && !hit && (count <= 65534u))
    {
        tmin = max(tmin, SUN_HAIR_GAP);
        return true;
    }
    return false;
}

#endif
