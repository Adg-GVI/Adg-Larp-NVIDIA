// From LMB-Smoove 1.0.0 (GPL-3.0-or-later), by way of Fidelity; docs/topics/lamp-shadows.md "The sun by rays".
//
// hair_receiver.hlsli: where a shadow ray starts on hair that is lit from behind. An addition of ours.
//
// What the console does (the sun's programs and the lamps'): on a surface light passes through (its
// translucency above 0) that faces away from the light, the ray does not start on the surface but behind it,
// pushed against the normal by the thickness of the thing: a profile's, or 0.1 (0.03 for one class of pixels),
// in metres. A leaf or an ear is so lit through. Hair takes the same path. From 0.1 behind a hair the ray has
// left the hair, and only the head stands in its way: the hair is lit as far as the outline of a bald head.
// The title's own rays meet no hair in the scenes of the sun and the lamps; the layer puts it there (apps/larp
// hair.rs), so here the start matters.
//
// What this does: on hair the push is HAIR_THROUGH at most. The ray then crosses the rest of the hair, whose
// strands stand in the scenes traced (opaque, both faces): thick hair shadows itself, and an edge thinner than
// that stays lit through.
//
// Hair is material 6, the low five bits of the material byte: the title's hair pass writes it
// (CS_ResolveToGBufferTiled_0, 1c8165626a581de4: s34 at 0x109c, stored at 0x2050), and its own shadow programs
// test it.
//
// Not established: the best length. 0.02 is a guess at what a lock of hair is, tried in play next.

#ifndef LARP_HAIR_RECEIVER_INCLUDED
#define LARP_HAIR_RECEIVER_INCLUDED

static const uint HAIR_MATERIAL = 6u;
static const float HAIR_THROUGH = 0.02f;

float hair_through(float through, uint material)
{
    return (material == HAIR_MATERIAL) ? min(through, HAIR_THROUGH) : through;
}

#endif
