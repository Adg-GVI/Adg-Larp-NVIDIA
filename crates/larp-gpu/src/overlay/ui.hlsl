// C3MENU3: the layer's interface (docs/topics/ui.md "Drawing"): one instance a shape of `larp_ui::draw::Prim`.
// The formulas are `larp_ui::soft`'s, which the card test holds them to.
struct Prim {
    float4 rect, clip, uv;
    float radius, border, soft, angle;
    uint from, to, kind, zero;
};
StructuredBuffer<Prim> prims : register(t0);
ByteAddressBuffer page : register(t1);
cbuffer Where : register(b0) { float2 size; uint mode; float nits; uint page_len; };

struct V {
    float4 pos : SV_Position;
    nointerpolation float4 rect : A;
    nointerpolation float4 uv : B;
    nointerpolation float4 how : C;
    nointerpolation float4 from : D;
    nointerpolation float4 to : E;
    nointerpolation uint kind : F;
};

float4 bytes(uint v) {
    return float4(v & 255, (v >> 8) & 255, (v >> 16) & 255, v >> 24) / 255.0;
}

V corner(uint v : SV_VertexID, uint i : SV_InstanceID) {
    Prim p = prims[i];
    float reach = 1.0 + (p.kind == 1 ? p.soft : 0.0);
    float2 lo = max(p.rect.xy - reach, p.clip.xy);
    float2 hi = max(min(p.rect.zw + reach, p.clip.zw), lo);
    float2 at = lerp(lo, hi, float2(v & 1, v >> 1));
    V o;
    o.pos = float4(at / size * float2(2, -2) + float2(-1, 1), 0, 1);
    o.rect = p.rect;
    o.uv = p.uv;
    o.how = float4(p.radius, p.border, p.soft, p.angle);
    o.from = bytes(p.from);
    o.to = bytes(p.to);
    o.kind = p.kind;
    return o;
}

float rounded(float2 p, float4 r, float radius) {
    float2 q = abs(p - (r.xy + r.zw) / 2) - (r.zw - r.xy) / 2 + radius;
    return length(max(q, 0)) + min(max(q.x, q.y), 0) - radius;
}

float cover(V i, float2 p) {
    static const float TAU = 6.283185307;
    float border = i.how.y;
    if (i.kind == 0) {
        float d = rounded(p, i.rect, i.how.x);
        float inside = saturate(0.5 - d);
        return border > 0 ? inside * saturate(0.5 + d + border) : inside;
    }
    if (i.kind == 1) {
        float v = 1 - smoothstep(-i.how.z, i.how.z, rounded(p, i.rect, i.how.x));
        return v * v;
    }
    if (i.kind == 2) {
        if (any(p < i.rect.xy) || any(p >= i.rect.zw))
            return 0;
        uint2 t = uint2(i.uv.xy + p - i.rect.xy);
        // Nothing checks a root descriptor's bounds: a read past the page could hang the card.
        uint at = min(t.y * 1024 + min(t.x, 1023u), page_len - 1);
        return ((page.Load(at & ~3u) >> (8 * (at & 3))) & 255) / 255.0;
    }
    if (i.kind == 3) {
        float2 q = p - (i.rect.xy + i.rect.zw) / 2;
        float half_ = border / 2;
        float mid = (i.rect.z - i.rect.x) / 2 - half_;
        float d = abs(length(q) - mid) - half_;
        if (i.uv.y < TAU - 1e-3) {
            float a = atan2(q.x, -q.y) - (i.uv.x + i.uv.y / 2);
            a -= TAU * round(a / TAU);
            if (abs(a) > i.uv.y / 2) {
                float end = i.uv.x + (a > 0 ? i.uv.y : 0);
                d = length(q - float2(sin(end), -cos(end)) * mid) - half_;
            }
        }
        return saturate(0.5 - d);
    }
    if (i.kind == 4) {
        float2 pa = p - i.uv.xy, ba = i.uv.zw - i.uv.xy;
        float t = saturate(dot(pa, ba) / max(dot(ba, ba), 1e-6));
        return saturate(0.5 - (length(pa - ba * t) - border / 2));
    }
    if (p.x < i.rect.x || p.x >= i.rect.z || p.y >= i.rect.w)
        return 0;
    float t = (p.x - i.rect.x) / max(i.rect.z - i.rect.x, 1e-6);
    return saturate(p.y + 0.5 - lerp(i.uv.x, i.uv.y, t));
}

float3 linear_of(float3 c) {
    return c <= 0.04045 ? c / 12.92 : pow(abs(c + 0.055) / 1.055, 2.4);
}

float4 texel(V i) : SV_Target {
    float2 p = i.pos.xy;
    float2 dir;
    sincos(i.how.w, dir.y, dir.x);
    float across = dot(abs((i.rect.zw - i.rect.xy) * dir), 1);
    float4 c = lerp(i.from, i.to, saturate(dot(p - (i.rect.xy + i.rect.zw) / 2, dir) / max(across, 1e-6) + 0.5));
    c.a *= cover(i, p);
    if (c.a <= 0)
        discard;
    if (mode == 1) {
        float3 l = linear_of(c.rgb);
        l = float3(dot(l, float3(0.6274040, 0.3292820, 0.0433136)),
                   dot(l, float3(0.0690970, 0.9195400, 0.0113612)),
                   dot(l, float3(0.0163916, 0.0880132, 0.8955950)));
        float3 y = pow(saturate(l * nits / 10000.0), 0.1593017578125);
        c.rgb = pow((0.8359375 + 18.8515625 * y) / (1.0 + 18.6875 * y), 78.84375);
    } else if (mode == 2) {
        c.rgb = linear_of(c.rgb) * nits / 80.0;
    }
    return c;
}
