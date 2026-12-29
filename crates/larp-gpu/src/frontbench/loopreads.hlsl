// C4STEPREADS. SPDX-License-Identifier: GPL-3.0-or-later
// A loop as the title's ray march has after translation: each step picks views from a list by a place in the root constants, reads
// constants through them that are the same at every step, and then reads once where the ray is. BEFORE 0: all in the loop; 1: the
// views picked before it; 2: the constants read before it too. VIEWS: how many of them.
cbuffer K : register(b0) { uint4 k[4]; }
ByteAddressBuffer T : register(t1);
RWByteAddressBuffer U : register(u1);

float4 constants_of(uint view) {
  ByteAddressBuffer from = ResourceDescriptorHeap[view];
  return asfloat(from.Load4(k[1].x));
}

[numthreads(32, 1, 1)]
void main(uint3 i : SV_DispatchThreadID) {
  uint views[VIEWS];
  float4 c[VIEWS];
  uint n;
#if BEFORE >= 1
  [unroll] for (n = 0; n < VIEWS; n++) views[n] = T.Load(k[0].x + n * 4);
#endif
#if BEFORE >= 2
  [unroll] for (n = 0; n < VIEWS; n++) c[n] = constants_of(views[n]);
#endif
  precise float at = float(i.x & 63) * 0.01, sum = 0;
  uint step = 0;
  [loop] while (true) {
    if (at > 1e6 || step >= k[0].y) break;
#if BEFORE < 1
    [unroll] for (n = 0; n < VIEWS; n++) views[n] = T.Load(k[0].x + n * 4);
#endif
#if BEFORE < 2
    [unroll] for (n = 0; n < VIEWS; n++) c[n] = constants_of(views[n]);
#endif
    precise float4 all = 0;
    [unroll] for (n = 0; n < VIEWS; n++) all += c[n] * (at + n);
    ByteAddressBuffer field = ResourceDescriptorHeap[k[0].z];
    float here = asfloat(field.Load((asuint(at + dot(all, 0.001)) >> 7 & 4095) * 4));
    sum += here + all.w;
    at += 0.01 + here * 0.001;
    step++;
  }
  U.Store((i.x & 1023) * 4, asuint(sum + at));
}
