// One independent sphere / three-node sheet sweep per lane. SI, local frame.
// Read-only queries, candidate results only. No shared-node scatter.
#include <metal_stdlib>
using namespace metal;

struct Query {
    float4 x[4];              // projectile first, w = radius
    float4 v[4];              // w = mass
    float4 window;            // duration, cut times for AB, BC, CA
    uint enabled, budget;
    float skin;               // optional isotropic material reach in metres
    uint queryOnly;
};
struct Result {
    uint4 state;              // disposition, intervals visited, pruned, feature/why
    float4 event;             // lower bound, inside witness, response time, impulse
    float4 axis;              // outward normal, pre-impact relative speed
    float4 bary;              // weights, inverse effective mass
    float4 after[4];          // candidate velocities
};
constant uint CLEAR = 1, HIT = 2, REFINE = 3, DISABLED = 4;
constant uint START = 4, BUDGET = 5, UNCERTAIN = 6, ILL_CONDITIONED = 7;

struct Sweep {
    float3 a, b, c, va, vb, vc; // projectile minus each node
};
struct Witness {
    float3 weights, offset;
    float altitude2;
};

inline void edge(float3 a, float3 b, float3 wa, float3 wb, thread Witness &w) {
    float3 ab = b - a;
    float den = dot(ab, ab);
    float u = den > 0 ? saturate(-dot(a, ab) / den) : 0.f;
    float3 d = a + u * ab;
    if (dot(d, d) < dot(w.offset, w.offset)) {
        w.offset = d;
        w.weights = mix(wa, wb, u);
    }
}

// An interior projection or the closest of three finite segments. Even a poor
// direction from a sliver must pass the independent six support tests below.
inline Witness closest(thread const Sweep &s, float t) {
    float3 a = fma(s.va, t, s.a), b = fma(s.vb, t, s.b), c = fma(s.vc, t, s.c);
    float3 ab = b - a, ac = c - a, n = cross(ab, ac);
    float den = dot(n, n);
    float3 wa(1,0,0), wb(0,1,0), wc(0,0,1);
    float longest2 = max(dot(b-c,b-c), max(dot(ab,ab), dot(ac,ac)));
    Witness w = {wa, a, longest2 > 0 ? den / longest2 : 0.f};
    if (den > 0) {
        float y = dot(cross(-a, ac), n) / den;
        float z = dot(cross(ab, -a), n) / den;
        if (min(y,z) >= 0 && y + z < 1.f) {
            w.weights = float3(1.f - (y + z), y, z);
            w.offset = a + ab * y + ac * z;
            return w;
        }
    }
    edge(a, b, wa, wb, w);
    edge(b, c, wb, wc, w);
    edge(c, a, wc, wa, w);
    return w;
}

inline float support(float3 d, float3 v, float3 n, float lo, float hi) {
    return min(dot(n, fma(v, lo, d)), dot(n, fma(v, hi, d)));
}

inline float lower(thread const Sweep &s, float3 n, float lo, float hi) {
    return min(support(s.a, s.va, n, lo, hi),
           min(support(s.b, s.vb, n, lo, hi), support(s.c, s.vc, n, lo, hi)));
}

inline void resolve(device const Query &q, thread const Sweep &s, float pad,
                    thread Result &r) {
    // Search only inside a small bracket that already has a verified interior
    // witness. This bisection improves reaction geometry, it never clears time.
    float lo = r.event.x, hi = r.event.y, radius = q.x[0].w + q.skin;
    for (int k = 0; k < 12; ++k) {
        float t = (lo + hi) * .5f;
        if (length(closest(s,t).offset) <= radius) hi = t;
        else lo = t;
    }
    Witness w = closest(s,hi);
    float d = length(w.offset);
    float3 n = w.offset / max(d, pad);
    float3 b = w.weights;
    float vn = dot(n, b.x*s.va + b.y*s.vb + b.z*s.vc);
    float inv = q.queryOnly ? 0.f : 1.f/q.v[0].w + b.x*b.x/q.v[1].w + b.y*b.y/q.v[2].w + b.z*b.z/q.v[3].w;
    // A coincident, nearly collapsed, opening or inconsistent witness cannot
    // select an impulse. The caller must retry from the unmodified sweep.
    if (!(d > pad && abs(d-radius) <= pad && w.altitude2 > pad*pad &&
          lower(s,n,hi,hi) >= d-pad && vn < 0 && (q.queryOnly || (isfinite(inv) && inv > 0)))) {
        r.state.w = ILL_CONDITIONED;
        return;
    }
    float j = q.queryOnly ? 0.f : -vn / inv;
    r.state.x = HIT;
    r.state.w = uint(b.x > 1e-6f) + uint(b.y > 1e-6f) + uint(b.z > 1e-6f);
    r.event.zw = float2(hi, j);
    r.axis = float4(n, vn);
    r.bary = float4(b, inv);
    if (q.queryOnly) return; // Virtual corners have no defined masses or impulse map.
    r.after[0].xyz += (j / q.v[0].w) * n;
    for (uint i = 1; i <= 3; ++i)
        r.after[i].xyz -= (b[i-1] * j / q.v[i].w) * n;
}

inline Result sweep(device const Query &q) {
    Result r = {};
    r.state = uint4(REFINE, 0, 0, START);
    for (uint i = 0; i < 4; ++i) r.after[i].xyz = q.v[i].xyz;
    float end = min(min(q.window.x,q.window.y), min(q.window.z,q.window.w));
    if (!q.enabled || end <= 0) {
        r.state = uint4(DISABLED,0,0,0);
        return r;
    }
    Sweep s;
    s.a = q.x[0].xyz - q.x[1].xyz;
    s.b = q.x[0].xyz - q.x[2].xyz;
    s.c = q.x[0].xyz - q.x[3].xyz;
    s.va = q.v[0].xyz - q.v[1].xyz;
    s.vb = q.v[0].xyz - q.v[2].xyz;
    s.vc = q.v[0].xyz - q.v[3].xyz;
    float radius = q.x[0].w + q.skin;
    float scale = max(radius, 1.f);
    for (uint i = 0; i < 4; ++i)
        scale = max(scale, length(q.x[i].xyz) + end * length(q.v[i].xyz));
    float pad = 2e-6f * scale;
    float speed = max(length(s.va), max(length(s.vb),length(s.vc)));
    float span = min(9e-7f, 9e-4f / max(speed, 1.f));
    if (!(pad < min(radius*.1f, 2e-4f) && length(closest(s,0).offset) > radius+pad))
        return r;

    // Earliest-first, stackless dyadic traversal. Since all three relative
    // trajectories are affine, one separating plane at both endpoints bounds
    // every convex combination for the entire interval.
    uint level = 0, index = 0;
    bool pending = false;
    while (r.state.y < q.budget) {
        r.state.y++;
        float width = end / float(1u << level);
        float lo = float(index)*width, hi = float(index+1)*width;
        float mid = (lo+hi)*.5f;
        Witness w = closest(s,mid);
        float d = length(w.offset);
        float3 n = w.offset / max(pad,d);
        if (lower(s,n,lo,hi) > radius * length(n) + pad) {
            r.state.z++;
        } else if (width > span/16.f && level < 23) {
            ++level;
            index *= 2;
            continue;
        } else {
            if (!pending) r.event.x = lo;
            pending = true;
            r.state.w = UNCERTAIN;
            if (mid - r.event.x > span) return r;
            if (d < radius - pad && mid < end) {
                r.event.y = mid;
                resolve(q, s, pad, r);
                return r;
            }
        }
        // Skip completed right subtrees, then enter the next sibling.
        while (index & 1u) { index >>= 1; --level; }
        if (level == 0) {
            if (!pending) {
                r.state.xw = uint2(CLEAR,0);
                r.event.x = end;
            }
            return r;
        }
        ++index;
        if (!pending) r.event.x = hi;
    }
    r.state.w = BUDGET;
    return r;
}

kernel void panel_contact(device const Query *queries [[buffer(0)]],
                          device Result *results [[buffer(1)]],
                          uint i [[thread_position_in_grid]]) {
    results[i] = sweep(queries[i]);
}
