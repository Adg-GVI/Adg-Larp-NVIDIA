// b30b0ce52e51bc0c, pixel (vertex program 89f4093036398691, the translation's): the last copy. It brings the toned picture
// (table B +0, 10 bits a colour) to the display's buffer of 8 bits and adds the title's blue noise (table A +0x540, a tile of
// 64 x 64 at the pixel, its layer by the frame, table A +0xc0 byte 1520).
//
// C3LIGHT: the noise is added once (docs/topics/grain.md "Grain over the whole picture"). The tone mapping (7c649c422f6208e4
// and its kin) has added the same texels of the same tile already, by the strengths beside this one: the constants' row 384 (table B
// +0x80), its x, y and z there and its w here. With DLSS or Ray Reconstruction all four are 1/255, so the title's copy lays the
// noise a second time onto itself, and dark walls, shadows and the sky show a net. Here it adds what is left to its own strength: nothing
// where the tone mapping gave it all, all of it where that gave none.
//
// The interface is the translation's: user data b0 space0, 12 dwords (8: table A, 9: table B); t252 and t253 space1; the immediate
// sampler s0; views from the heap.

cbuffer UserData : register(b0, space0) { uint4 ud[3]; }
ByteAddressBuffer slots : register(t252, space1);
ByteAddressBuffer shifts : register(t253, space1);
SamplerState linear_clamp : register(s0, space0);

static const uint LAST_SLOT = 999999u;
// The slot of the copies of title memory, which a constant view above 2 GB of offsets names by its top bit.
static const uint TITLE_MEMORY = 606783u;

struct Input
{
    float4 position : SV_Position0;
    float2 uv : TEXCOORD0;
};

uint word(uint table, uint at) { return slots.Load(((table + at) >> 5u) << 2u); }
uint view(uint w) { return min(int(w) < 0 ? TITLE_MEMORY : w, LAST_SLOT); }

float4 main(Input i) : SV_Target0
{
    const uint a = ud[2].x, b = ud[2].y;

    Texture2D<float4> picture = ResourceDescriptorHeap[min(word(b, 0u), LAST_SLOT)];
    float4 colour = picture.Sample(linear_clamp, i.uv);

    // Which layer of the tile this frame takes.
    const uint f = word(a, 192u);
    ByteAddressBuffer frame = ResourceDescriptorHeap[view(f)];
    const uint shift = int(f) < 0 ? (f << 4u) & 0x7FFFFFF0u : shifts.Load(min(f, 2097151u) << 2u);
    const uint layer = frame.Load((1520u + shift) & ~3u) & 31u;

    const uint c = word(b, 64u);
    ByteAddressBuffer constants = ResourceDescriptorHeap[view(c)];
    const float4 strength = asfloat(constants.Load4(((int(c) < 0 ? (c << 4u) & 0x7FFFFFF0u : 0u) + 384u) & ~3u));

    Texture2DArray<float4> tile = ResourceDescriptorHeap[min(word(a, 672u), LAST_SLOT)];
    const float noise = mad(tile.Load(int4(uint2(i.position.xy) & 63u, layer, 0)).x, 2.0f, -1.0f);
    colour.rgb = mad(max(strength.w - strength.xyz, 0.0f), noise, colour.rgb);
    return colour;
}
