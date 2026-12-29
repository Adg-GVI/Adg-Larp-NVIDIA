// C3FIDELITY: sharpening of the picture DLSS made (`crate::sharpen`): AMD's RCAS (Robust Contrast Adaptive
// Sharpening, `FsrRcasF` of FidelityFX Super Resolution 1, v1.20210629) with its own damping of what may be noise.
// `LIGHT` 1: on light, which the title maps to the screen behind it; 0: on colours from 0 to 1.
//
// RCAS takes from each texel what its four neighbours have, only as much as leaves all five between 0 and 1. So light is
// brought there first and back again behind it. Four things round it are from Fidelity-Hustler (accd9dc, by 808squigg,
// GPL-3.0-or-later):
// - the hold: what comes out stays near the darkest and the brightest of the five. A thin bright line would have a dark
//   and a glaring rim otherwise, which break it into beads where it is not quite level;
// - the even scale (sharpen.rs `words`): half the strength is half of the most;
// - the hue: only how bright a texel is changes, or grey beside a yellow line would turn blue;
// - the root of the light brought there, as an eye tells darkness.
// Ours is what light is measured against: the brightest of its own five texels, L / (L + brightest). Fidelity's is
// x / (1 + x), which stands at 1 for all the light of a day (thousands here): there only the hue would be left, and a
// yellow line would count as darker than grey road. This one has no scale: twice the light gives twice the result, at any
// hour.
//
// RCAS is AMD's:
//
// Copyright (c) 2021 Advanced Micro Devices, Inc. All rights reserved.
//
// Permission is hereby granted, free of charge, to any person obtaining a copy of this software and associated
// documentation files (the "Software"), to deal in the Software without restriction, including without limitation the
// rights to use, copy, modify, merge, publish, distribute, sublicense, and/or sell copies of the Software, and to permit
// persons to whom the Software is furnished to do so, subject to the following conditions:
//
// The above copyright notice and this permission notice shall be included in all copies or substantial portions of the
// Software.
//
// THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED TO THE
// WARRANTIES OF MERCHANTABILITY, FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE AUTHORS OR
// COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR
// OTHERWISE, ARISING FROM, OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE SOFTWARE.

#ifndef LIGHT
#define LIGHT 1
#endif

cbuffer Words : register(b0) {
    uint2 size;
    // The share of AMD's strongest lobe.
    float strength;
    // How far light may go past the darkest and the brightest of the five, as a share of them.
    float past;
};
Texture2D<float4> made : register(t0);
RWTexture2D<float4> shown : register(u0);

// Where AMD ends the lobe: more looks unnatural (`FSR_RCAS_LIMIT`).
static const float LIMIT = 0.25 - 1.0 / 16.0;
static const float3 LUMA = float3(0.2126, 0.7152, 0.0722);
#if LIGHT
// The most a half float holds.
static const float MOST = 65504.0;
#else
static const float MOST = 1.0;
#endif

// (The larger of it and 0 first: what is no number becomes 0.)
float3 number(float3 c) { return min(max(c, 0.0), MOST); }
float bright(int2 at) { return dot(number(made[clamp(at, int2(0, 0), int2(size) - 1)].rgb), LUMA); }

[numthreads(8, 8, 1)]
void main(uint3 id : SV_DispatchThreadID) {
    if (any(id.xy >= size)) return;
    int2 at = int2(id.xy);
    float4 texel = made[at];
    float3 colour = number(texel.rgb);
    // The four round it (above, left, right, below), and its own.
    float4 ring = float4(bright(at + int2(0, -1)), bright(at + int2(-1, 0)), bright(at + int2(1, 0)), bright(at + int2(0, 1)));
    float own = dot(colour, LUMA);
    float least = min(own, min(min(ring.x, ring.y), min(ring.z, ring.w)));
    float most = max(own, max(max(ring.x, ring.y), max(ring.z, ring.w)));
    // Nothing asked, black, or all five alike: as it is.
    if (strength <= 0.0 || own <= 0.0 || most <= least) {
        shown[id.xy] = float4(colour, texel.a);
        return;
    }
#if LIGHT
    // Between 0 and 1 against the brightest of the five, and the root of it, as an eye tells darkness: 0.71 at the most.
    float4 r = sqrt(ring / (ring + most));
    float e = sqrt(own / (own + most));
#else
    float4 r = ring;
    float e = own;
#endif
    float lo = min(min(r.x, r.y), min(r.z, r.w));
    float hi = max(max(r.x, r.y), max(r.z, r.w));
    // As much as takes nothing below 0 or above 1.
    float to_min = min(lo, e) / max(4.0 * hi, 1e-6);
    float to_max = (1.0 - max(hi, e)) / min(4.0 * lo - 4.0, -1e-6);
    float lobe = clamp(max(-to_min, to_max), -LIMIT, 0.0) * strength;
    // A texel that is unlike all round it may be noise: half as much.
    lobe *= 1.0 - 0.5 * saturate(abs(dot(r, 0.25) - e) / max(max(hi, e) - min(lo, e), 1e-6));
    float s = saturate((lobe * (r.x + r.y + r.z + r.w) + e) / (4.0 * lobe + 1.0));
#if LIGHT
    s = min(s, 0.999);
    s = most * s * s / (1.0 - s * s);
#endif
    float now = clamp(s, least / (1.0 + past), min(most * (1.0 + past), MOST));
    shown[id.xy] = float4(min(colour * (now / own), MOST), texel.a);
}
