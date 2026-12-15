// tr1fill.hlsli: what CS_TemporalResolve1_Alpha 34992f2b65a789a5 without ray tracing adds to the title's code (CGBJ
// C3NORT phone63, glass; docs/topics/ray-tracing-off.md "The phone's glass"): the light it stores where the title would
// store black for a see-through layer, the title's RGB9E5 packing of the stored light, and the table words both read.
// Include after table_lists, view_shifts, heap_ByteAddressBuffer and heap_Texture2D_float4 (the translation's bindings).

#ifndef C3NORT_TR1FILL_HLSLI
#define C3NORT_TR1FILL_HLSLI

// The rings about the pixel's half-size texel the fill looks at in this frame's light, nearest first (half-size texels:
// out to 16 full-size pixels, one of the title's 16 x 16 history blocks), eight taps each. glass71: rings of 16 and 32
// carried one far sample's light over a whole block (the bright blocks on the glass door, picture 19, c3nort70play).
#define NORT_TR1_RINGS 4u
static const int nort_tr1_ring[4] = { 1, 2, 4, 8 };
static const int2 nort_tr1_dir[8] = { int2(-1, -1), int2(0, -1), int2(1, -1), int2(-1, 0), int2(1, 0), int2(-1, 1), int2(0, 1), int2(1, 1) };
// A sample's layer within this share of the pixel's view depth is the same pane.
#define NORT_TR1_SAME 0.1f
// A fill from the history the title reprojects to keeps this share of it. glass73: 1, not 0.5: with ray tracing off most
// samples carry no light (2.5-2.9 of a pixel's 4, c3nort72play), so halving stored a block at half its light, which the
// title's 0.98 history weight (where the 2 x 2 has none) then held for tens of frames (inferred: squares that settle).
#define NORT_TR1_DECAY 1.0f
// glass73: a stored light whose luma is below this share of this frame's light of the same pane about it (the ring's,
// nort_now_fill) is a dark store; it takes that light at once (nort_floor).
#define NORT_TR1_DARK 0.25f
// glass76: the floor's light about a pixel (glass77: the fill's and an uncovered pixel's too) is of at least this many
// samples (a neighbourhood, never one sample), and a stored light over NORT_TR1_SPECK times it is a speck (counted).
#define NORT_TR1_LEAST 2u
#define NORT_TR1_SPECK 4.0f
// glass71: a pane nearer than this (view depth, metres) is one Jason holds, which moves with the camera.
#define NORT_TR1_HELD 1.0f

// The distance (as the title's word) a missed sample counts as in the shortest of the four the title reprojects its
// history by (_1257 = shortest + the layer's view depth `z`). The title counts a miss as 10000: the history is looked up
// where the far scene, not the pane, was a frame before. With ray tracing off every traced sample misses, so the pane's
// history fell off it as the camera moved and the title's 16 x 16 blocks without a layer lost it (glass71). A pane 1 m
// or more off takes 0, the pane's own place, as the title does for a give-up (b7953a05b189dfc1's distance 0); a nearer
// one (the phone, held: it stays on the screen as the camera walks, as the far scene does) keeps 10000.
uint nort_miss_t(float z)
{
    return (z >= NORT_TR1_HELD) ? 0u : 1176256512u;
}

// The slot of the view the entry at byte `at` of the table at user-data place `table` names (the translation's read).
uint nort_table_slot(uint table, uint at)
{
    return min(asuint(asfloat(table_lists.Load<uint>((min((((table + at) >> 5u) << 2u), 2147483584u) >> 2u) * 4u))), 999999u);
}

// The 32-bit word at byte `k` of the raw view named by the entry at byte `entry` of the table at user-data place
// `table`, read as the translation reads it (a word with bit 31 set: the host's view at 606783, its address << 4;
// else the slot, shifted by view_shifts). `k` 0 and 4 only.
float nort_table_word(uint table, uint entry, uint k)
{
    uint w = asuint(asfloat(table_lists.Load<uint>((min((((table + entry) >> 5u) << 2u), 2147483584u) >> 2u) * 4u)));
    bool own = (w >> 31u) != 0u;
    uint base = own ? (w << 4u) : asuint(asfloat(view_shifts.Load<uint>((min((min(w, 2097151u) << 2u), 2147483584u) >> 2u) * 4u)));
    uint at = base + k;
    return asfloat(heap_ByteAddressBuffer(min(own ? 606783u : w, 999999u)).Load<uint>((min(((at < base) ? k : at), 2147483584u) >> 2u) * 4u));
}

// The title's packing of the stored light (R9G9B9E5 as a 32-bit word: the translation's store into table +608): a light
// of 0 in all three channels packs to the word 0.
uint nort_pack(float3 c)
{
    float r = ((asuint(c.x) & 2147483647u) > 2139095040u) ? min(min(c.x, 0.0f), 65408.0f) : max(min(c.x, 0.0f), min(max(c.x, 0.0f), 65408.0f));
    uint ru = asuint(r);
    float g = ((asuint(c.y) & 2147483647u) > 2139095040u) ? min(min(c.y, 0.0f), 65408.0f) : max(min(c.y, 0.0f), min(max(c.y, 0.0f), 65408.0f));
    uint gu = asuint(g);
    float b = ((asuint(c.z) & 2147483647u) > 2139095040u) ? min(min(c.z, 0.0f), 65408.0f) : max(min(c.z, 0.0f), min(max(c.z, 0.0f), 65408.0f));
    uint bu = asuint(b);
    float m0 = (((931135488u | ru) & 2147483647u) == 0u) ? asfloat(931135488u & ru) : max(1.52587890625e-05f, r);
    uint m0u = asuint(m0);
    float m1 = (((m0u | gu) & 2147483647u) == 0u) ? asfloat(m0u & gu) : max(m0, g);
    uint m1u = asuint(m1);
    uint e = 2139095040u & (125845504u + asuint((((m1u | bu) & 2147483647u) == 0u) ? asfloat(m1u & bu) : max(m1, b)));
    float ef = asfloat(e);
    precise float gg = ef + g;
    precise float bb = ef + b;
    precise float rr = ef + r;
    return (((asuint(bb) << 18u) | ((e << 4u) + 268435456u)) | (asuint(gg) << 9u)) | (511u & asuint(rr));
}

// A light the packing keeps: none negative, none past its most, not NaN, some above 0.
bool nort_lit(float3 v)
{
    return all(v >= 0.0f) && all(v <= 65408.0f) && any(v > 0.0f);
}

// The view depth of a layer's device depth `d` as the title takes its own (_839 = _748 / (_821 - d): `a` _748, `c`
// _821); -1 where there is none.
float nort_layer_z(float d, float a, float c)
{
    float z = a / (c - d);
    return ((d > 0.0f) && (z > 0.0f) && !isinf(z) && !isnan(z)) ? z : -1.0f;
}

// The title's luma weights (its resolve's _6612, its filter's _614).
float nort_luma(float3 c)
{
    return dot(c, float3(0.2125000059604644775390625f, 0.7153999805450439453125f, 0.07209999859333038330078125f));
}

// This frame's light of the layer about the full-size pixel at `uv` (its centre over the render size, the title's
// _1113, _1114): the pass's half-size light (table +448) on the nearest ring of nort_tr1_ring about the pixel's
// half-size texel with a sample of light, of a layer (its class word at table +192 not 0xFFFFFFFF) within NORT_TR1_SAME
// of the pixel's view depth (the layers' device depths .y of the view `layers`, read at `scale_d` x the sample's uv as
// the title reads the pixel's; the pixel's own `d`), their mean in the title's own conversion of a half-size sample:
// word 0 of the other table's +704 (`filt`, its filter's _461, into the resolve's units), word 1 of it (`store`, the
// store's scale, _6604). False, and `c` 0, where the rings have fewer than `least`.
// glass73: texels and the samples' uv by the title's half size `hsize` (_129, _130: its texel of a pixel is
// int(hsize x uv), _185), never the view's own size: where the views are larger (a render scale: DLSS 67 % since fg68)
// the rings read other places than the pixel's (c3nort74play: the views were the half size in every window, 0 of 3.6G).
// glass76 (sparkles on glass, c3nort74play): the mean as the title's filter takes its samples' (its _614): each sample
// u = v x `filt` (the filter's scale _461) weighed down to u / (1 + luma(u) x `k`) (`k` its _327: the constant at +144
// times the exposure), the mean of those turned back as the title's store turns its blend (_6615: m / (1 - luma(m) x
// k)), times `store` (_6604). A linear mean let one bright sample carry the ring (glass73's floor then stored it as a
// speck where the title's filter had not). With 3 or more samples the brightest is left out (a firefly never carries
// the light). The rings add up, nearest first, until `least` samples are in (1: the nearest ring with one, as before).
// `lin` is glass73's light (the nearest ring with one, its linear mean x filt x store), for the counters.
// glass-check76: `top` the brightest sample the mean kept (with 3 or more the second brightest), x filt x store: what a
// store may reach before it stands alone over the pane's light about it (nort_floor's speck clamp).
bool nort_now_fill(uint table, float2 uv, float2 hsize, float filt, float store, float k, uint least, uint layers, float2 scale_d, float d, float a, float cz, out float3 c, out float3 lin, out float3 top)
{
    c = float3(0.0f, 0.0f, 0.0f);
    lin = float3(0.0f, 0.0f, 0.0f);
    top = float3(0.0f, 0.0f, 0.0f);
    Texture2D<float4> light = heap_Texture2D_float4(nort_table_slot(table, 448u));
    Texture2D<float4> words = heap_Texture2D_float4(nort_table_slot(table, 192u));
    Texture2D<float4> depth = heap_Texture2D_float4(layers);
    int2 size = int2(hsize);
    float z = nort_layer_z(d, a, cz);
    float kk = (k > 0.0f) && !isinf(k) ? k : 0.0f;
    if (any(size <= 0) || !(filt * store > 0.0f) || !(z > 0.0f))
    {
        return false;
    }
    int2 at = int2(uv * hsize);
    float3 s = float3(0.0f, 0.0f, 0.0f);
    float3 hi = float3(0.0f, 0.0f, 0.0f);
    float3 hv = float3(0.0f, 0.0f, 0.0f);
    float3 hv2 = float3(0.0f, 0.0f, 0.0f);
    float n = 0.0f;
    [loop]
    for (uint r = 0u; r < NORT_TR1_RINGS; r++)
    {
        float3 sl = float3(0.0f, 0.0f, 0.0f);
        float nl = 0.0f;
        [unroll]
        for (uint t = 0u; t < 8u; t++)
        {
            int2 q = at + nort_tr1_dir[t] * nort_tr1_ring[r];
            if (any(q < 0) || any(q >= size))
            {
                continue;
            }
            if (asuint(words.Load(int3(q, 0)).x) == 4294967295u)
            {
                continue;
            }
            float2 quv = (float2(q) + 0.5f) / hsize;
            float zs = nort_layer_z(depth.Load(int3(int2(scale_d * quv), 0)).y, a, cz);
            float3 v = light.Load(int3(q, 0)).xyz;
            bool take = (zs > 0.0f) && (abs(zs - z) <= NORT_TR1_SAME * z) && nort_lit(v);
            float3 u = v * filt;
            float3 w = u / (1.0f + nort_luma(u) * kk);
            bool first = take && (nort_luma(w) > nort_luma(hi));
            bool second = take && !first && (nort_luma(v) > nort_luma(hv2));
            hv2 = first ? hv : (second ? v : hv2);
            hv = first ? v : hv;
            hi = first ? w : hi;
            s += take ? w : float3(0.0f, 0.0f, 0.0f);
            sl += take ? v : float3(0.0f, 0.0f, 0.0f);
            nl += take ? 1.0f : 0.0f;
        }
        lin = ((n == 0.0f) && (nl > 0.0f)) ? (sl / nl) * (filt * store) : lin;
        n += nl;
        if (n >= float(max(least, 1u)))
        {
            break;
        }
    }
    lin = nort_lit(lin) ? lin : float3(0.0f, 0.0f, 0.0f);
    if (n < float(max(least, 1u)))
    {
        return false;
    }
    float3 m = (n >= 3.0f) ? (s - hi) / (n - 1.0f) : s / n;
    float back = 1.0f - nort_luma(m) * kk;
    float3 o = (back > 0.0f) ? (m / back) * store : float3(0.0f, 0.0f, 0.0f);
    if (!nort_lit(o))
    {
        return false;
    }
    c = o;
    top = ((n >= 3.0f) ? hv2 : hv) * (filt * store);
    return true;
}

// The history where the title reprojects the pixel to (table +288; `t` its place in history texels, the title's
// _4711, _4715 before the floor; `on` the title's test that the place is on the view), without the title's 16 x 16
// blocks of the layers of the frame before (table +96): the mean of the 2 x 2's texels with light, in the stored units
// (the history's decode, word 0 at the other table's +1088, times the store's scale, word 1 at its +704: the title's
// own conversion of a history that passes through unblended), times NORT_TR1_DECAY. False, `c` 0, where none has light.
bool nort_moved_fill(uint table, uint other, float2 t, bool on, out float3 c)
{
    c = float3(0.0f, 0.0f, 0.0f);
    float scale = nort_table_word(other, 1088u, 0u) * nort_table_word(other, 704u, 4u) * NORT_TR1_DECAY;
    if (!on || !(scale > 0.0f) || any(isnan(t)) || any(t < 0.0f) || any(t > 65535.0f))
    {
        return false;
    }
    Texture2D<float4> hist = heap_Texture2D_float4(nort_table_slot(table, 288u));
    int2 p = int2(t);
    float3 s = float3(0.0f, 0.0f, 0.0f);
    float n = 0.0f;
    [unroll]
    for (uint k = 0u; k < 4u; k++)
    {
        // Off the view a load gives 0: no light.
        float3 v = hist.Load(int3(p + int2(k & 1u, k >> 1u), 0)).xyz;
        bool lit = nort_lit(v);
        s += lit ? v : float3(0.0f, 0.0f, 0.0f);
        n += lit ? 1.0f : 0.0f;
    }
    float3 m = (n > 0.0f) ? (s / n) * scale : float3(0.0f, 0.0f, 0.0f);
    bool ok = nort_lit(m);
    c = ok ? m : float3(0.0f, 0.0f, 0.0f);
    return ok;
}

// What the pass stores where the title would store black for a pixel with a layer: this frame's light about it
// (nort_now_fill), else the history the title reprojects it to (nort_moved_fill). Never the history at the
// pixel's own place: that stays on the screen as the scene moves under it (the trails beside the door's frame, glass).
// `from` 1 this frame's, 2 the history's, 0 none (the title's black stays, `c` 0). `hsize` the title's half size.
// glass76: `k` the title's weight of a sample's luma (_327, nort_now_fill).
// glass77: this frame's light of NORT_TR1_LEAST samples or more, never one: a pane just uncovered beside Jason filled a
// block of pixels from the one sample its rings found (white squares at his edge, c3nort76play).
bool nort_fill(uint table, uint other, float2 uv, float2 hsize, uint layers, float2 scale_d, float d, float a, float cz, float k, float2 t, bool on, out float3 c, out uint from)
{
    from = 0u;
    float3 lin;
    float3 top;
    if (nort_now_fill(table, uv, hsize, nort_table_word(other, 704u, 0u), nort_table_word(other, 704u, 4u), k, NORT_TR1_LEAST, layers, scale_d, d, a, cz, c, lin, top))
    {
        from = 1u;
        return true;
    }
    if (nort_moved_fill(table, other, t, on, c))
    {
        from = 2u;
        return true;
    }
    return false;
}

// glass73: a light `c` the title stores lit for a pixel with a layer: where its luma is below NORT_TR1_DARK of this
// frame's light of the same pane about it (nort_now_fill), that light, at once (true); else `c` as it is. A block whose
// history the title rejected, or held dark by its 0.98 weight, so never stays a dark square beside this frame's light.
// glass76: that light is of NORT_TR1_LEAST samples or more, weighed as the title's filter weighs them (`k`,
// nort_now_fill); one sample alone is no neighbourhood (the store stays). `seen` for the counters: bit 1 glass73's
// floor (the nearest lit ring's linear mean, `lin`) would have stored a light over NORT_TR1_SPECK times that light
// about the pixel, or, with none, its own store (the specks glass73 made).
// glass-check76: the floor never stores a speck (it stores that light), so the title's own lit store is the one that
// can stand alone: over NORT_TR1_SPECK times that light and over every sample of it but the brightest (`top`: a half-
// size firefly the title's resolve passed, the see-through cells' sky among a room's). It is scaled down to `top`'s luma
// (its hue kept) and counted (bit 0); a highlight of 2 samples or more stays. Returns a dim store taken up; `c` changed
// where that or bit 0 is set.
bool nort_floor(uint table, uint other, float2 uv, float2 hsize, uint layers, float2 scale_d, float d, float a, float cz, float k, inout float3 c, out uint seen)
{
    float3 now;
    float3 lin;
    float3 top;
    bool have = nort_now_fill(table, uv, hsize, nort_table_word(other, 704u, 0u), nort_table_word(other, 704u, 4u), k, NORT_TR1_LEAST, layers, scale_d, d, a, cz, now, lin, top);
    float ref = have ? nort_luma(now) : nort_luma(c);
    bool old = nort_lit(lin) && (nort_luma(c) < NORT_TR1_DARK * nort_luma(lin));
    seen = (old && (nort_luma(lin) > NORT_TR1_SPECK * ref)) ? 2u : 0u;
    bool dim = have && (nort_luma(c) < NORT_TR1_DARK * nort_luma(now));
    bool speck = have && (nort_luma(c) > NORT_TR1_SPECK * ref) && (nort_luma(c) > nort_luma(top));
    c = dim ? now : (speck ? c * (nort_luma(top) / nort_luma(c)) : c);
    seen |= speck ? 1u : 0u;
    return dim;
}

// glass77 (white squares where Jason uncovers glass, c3nort76play): a light `c` the title stores lit for a pixel with a
// layer whose history it found none for (no candidate's taps passed: the pane was not there a frame before). That store
// is the 2 x 2's traced sample or the filter of what samples it had, one bright sample alone at an edge. Where it is a
// speck by nort_floor's test (over NORT_TR1_SPECK times this frame's light of the same pane about the pixel and over
// every sample of that light but the brightest: the white square) it takes that light (nort_now_fill: NORT_TR1_LEAST
// samples or more within NORT_TR1_SAME of its depth, weighed as the title's filter weighs them, the brightest of 3 or
// more left out) at once (true), not nort_floor's clamp to that sample. glass-check77: any other store stays (false;
// the caller's floor then judges it): that is this frame's own filtered light, and a highlight of 2 samples or more is
// the pane's (taking the ring's mean dimmed it, and the title's history weight then held it dim).
bool nort_uncovered(uint table, uint other, float2 uv, float2 hsize, uint layers, float2 scale_d, float d, float a, float cz, float k, inout float3 c)
{
    float3 now;
    float3 lin;
    float3 top;
    bool have = nort_now_fill(table, uv, hsize, nort_table_word(other, 704u, 0u), nort_table_word(other, 704u, 4u), k, NORT_TR1_LEAST, layers, scale_d, d, a, cz, now, lin, top);
    bool speck = have && (nort_luma(c) > NORT_TR1_SPECK * nort_luma(now)) && (nort_luma(c) > nort_luma(top));
    c = speck ? now : c;
    return speck;
}

#endif
