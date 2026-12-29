// The MSL entry point and the explicit, one-lane C++ control share the
// arithmetic. All work after upload up to (and including) damage runs here.
#ifdef __METAL_VERSION__
#include <metal_stdlib>
#define XYZ float3
using namespace metal;
#define D device
#define SYNC threadgroup_barrier(mem_flags::mem_device)
#define ATOMIC atomic_uint
#define LOAD(a) atomic_load_explicit(&(a), memory_order_relaxed)
#define INC(a) atomic_fetch_add_explicit(&(a), 1u, memory_order_relaxed)
#define FAIL(bit) atomic_fetch_or_explicit(&s->error, uint(bit), memory_order_relaxed)
#else
#include <simd/simd.h>
#define XYZ simd_make_float3
#include <cmath>
using simd::float3;
using std::fabs;
using std::fmax;
using std::fmin;
using std::isfinite;
using std::sqrt;
#define D
#define SYNC ((void)0)
#define ATOMIC uint
#define LOAD(a) (a)
#define INC(a) ((a)++)
#define FAIL(bit) (s->error |= bit)
#endif

// All lanes must finish sampling the error flag before one can set a
// fault from the next phase. Do not diverge around subsequent barriers.
#define CHECK                                                                                              \
    {                                                                                                      \
        bool failed = LOAD(s->error) != 0;                                                                 \
        SYNC;                                                                                              \
        if (failed)                                                                                        \
            return;                                                                                        \
    }
#define EACH(i, total) for (uint i = lane; i < (total); i += width)
enum { MaxDegree = 48, MaxTouch = 48, MaxNear = 96, MaxEpochs = 128 };
enum {
    JournalFull = 1,
    Dense = 2,
    Coincident = 4,
    Stalled = 8,
    Invalid = 16,
    Limit = 32,
    NeighborFull = 64,
    UnsafeDrift = 128
};

struct Config {
    uint n, m, floorOn, mode, substep, capacity, iterations, sequence;
    float h, gravity;
};
struct Node {
    float3 x, v;
    float mass, radius;
    uint craft, part;
};
struct Bond {
    uint a, b;
    float k, damping, yieldAt, crush, failAt;
    float original, rest, plastic, fracture;
    uint broken, yields;
    float3 normal;
    float gamma, bias, lambda, delta, damped;
};
struct Scratch {
    uint degree, edge[MaxDegree], count, touch[MaxTouch];
    uint checks, narrow, contacts, floors;
    float first, loss, depth, closing, kick, path, end;
    uint winner;
    float3 anchor, correction, external;
    float reach, padding;
    uint nearCount, nearId[MaxNear], outside;
};
struct Pair {
    uint bondPlusOne, active;
    float when, impulse, delta, gap, vn, den;
    float3 normal;
};
struct Event {
    uint step, order, kind, a;
    int b, bond;
    float elapsed, gap, vn, impulse, work;
    float3 normal;
};
struct Status {
    ATOMIC error, used;
    uint epochs, completed, refresh, builds;
    float earliest;
    uint culprit, prior, repeats;
    float remaining;
};

inline void journal(D Status *s, D Event *events, uint cap, Event e) {
    if (cap) {
        uint slot = INC(s->used);
        if (slot < cap)
            events[slot] = e;
        else
            FAIL(JournalFull);
    }
}
inline float sq(float x) { return x * x; }
inline float scalar(float3 a, float3 b) { return (a.x * b.x + a.y * b.y) + a.z * b.z; }
inline float norm(float3 a) { return sqrt(scalar(a, a)); }

// Stable smaller quadratic root. Compute the impact parameter from the
// cross product to avoid subtracting nearly equal squared path lengths.
inline float crossing(float3 x, float3 v, float r) {
    float u = scalar(x, v);
    if (u >= 0)
        return 1;
    float c = scalar(x, x) - r * r;
    if (c <= 0)
        return 0;
    float3 p = XYZ(x.y * v.z - x.z * v.y, x.z * v.x - x.x * v.z, x.x * v.y - x.y * v.x);
    float disc = scalar(v, v) * r * r - scalar(p, p);
    if (disc <= 0)
        return 1; // exact tangent requires no impulse
    return c / (sqrt(disc) - u);
}
// Subtract in the local frame *before* adding the carried residual.
// Reconstructing x + correction individually discards it again.
inline float3 relative(D Node *p, D Scratch *w, uint i, uint j) {
    return (p[i].x - p[j].x) + (w[i].correction - w[j].correction);
}
inline float planeGap(D Node *p, D Scratch *w, uint i) {
    return (p[i].x.y - p[i].radius) + w[i].correction.y;
}
inline uint key(uint i, uint j, uint n) { return i * (n + 1) + j; }

#ifdef __METAL_VERSION__
kernel void advance(constant Config &c [[buffer(0)]], D Node *nodes [[buffer(1)]],
                    D Bond *edges [[buffer(2)]], D Scratch *scratch [[buffer(3)]],
                    D Pair *pairs [[buffer(4)]], D Event *history [[buffer(5)]],
                    D Status *status [[buffer(6)]], uint lane [[thread_index_in_threadgroup]],
                    uint3 size [[threads_per_threadgroup]], uint3 group [[threadgroup_position_in_grid]]) {
    uint batch = group.x, width = size.x;
#else
inline void advance(Config c, Node *nodes, Bond *edges, Scratch *scratch, Pair *pairs, Event *history,
                    Status *status, uint batch) {
    uint lane = 0, width = 1;
#endif
    uint n = c.n;
    D Node *p = nodes + batch * n;
    D Bond *b = edges + batch * c.m;
    D Scratch *w = scratch + batch * n;
    D Pair *q = pairs + batch * n * (n + 1);
    D Event *log = history + batch * c.capacity;
    D Status *s = status + batch;
    CHECK;

    EACH(i, n) {
        // External impulse and moment about the fixed local origin.
        // The floor and gravity have only a Y component in this model.
        w[i].external += XYZ(1.0f, -p[i].x.z, p[i].x.x) * (-p[i].mass * c.h * c.gravity);
        float before = p[i].v.y;
        p[i].v.y -= c.gravity * c.h;
        w[i].kick += 0.5f * p[i].mass * (p[i].v.y - before) * (p[i].v.y + before);
    }
    SYNC;
    // Linearized backward Euler. Positive lambda pushes endpoints apart.
    // Damping is specified as a fraction of critical for one free pair.
    EACH(e, c.m) {
        D Bond &r = b[e];
        if (r.broken)
            continue;
        float3 d = relative(p, w, r.a, r.b);
        float len = norm(d);
        if (len <= 0) {
            FAIL(Coincident);
            continue;
        }
        r.normal = d / len;
        float kdt = r.k * c.h + r.damping;
        r.gamma = 1.0f / (c.h * kdt);
        r.bias = r.k * (len - r.rest) / kdt;
        r.lambda = 0;
    }
    SYNC;
    CHECK;
    if (c.m)
        for (uint itr = 0; itr < c.iterations; itr++) {
            EACH(e, c.m) {
                D Bond &r = b[e];
                if (r.broken)
                    continue;
                uint i = r.a, j = r.b;
                float speed = scalar(p[i].v - p[j].v, r.normal);
                // Degree bound majorizes all off-diagonal couplings by Cauchy.
                float den = w[i].degree / p[i].mass + w[j].degree / p[j].mass + r.gamma;
                r.delta = -(speed + r.bias + r.gamma * r.lambda) / den;
                r.lambda += r.delta;
            }
            SYNC;
            EACH(i, n) {
                float3 impulse = XYZ(0, 0, 0);
                for (uint j = 0; j < w[i].degree; j++) {
                    D Bond &r = b[w[i].edge[j]];
                    if (!r.broken)
                        impulse += r.normal * (i == r.a ? r.delta : -r.delta);
                }
                p[i].v += impulse / p[i].mass;
            }
            SYNC;
        }

    EACH(e, c.m) {
        D Bond &r = b[e];
        if (!r.broken)
            r.damped += c.h * r.damping * sq(scalar(p[r.a].v - p[r.b].v, r.normal));
    }
    if (!lane)
        s->refresh = 1;
    SYNC;
    if (!lane) {
        s->prior = 0;
        s->repeats = 0;
    }
    float left = c.h, debit = 0;
    uint epoch = 0;
    while (left > 0) {
        // Swept neighborhood. The predicted center path must lie inside
        // this box, including after each change of velocity. If any endpoint
        // would leave, rebuild before even the next short query.
        if (s->refresh) {
            EACH(i, n) {
                w[i].anchor = p[i].x;
                w[i].reach = 0.20f + 1.25f * left * norm(p[i].v);
                w[i].padding = 0.00005f + 2e-6f * (norm(p[i].x) + w[i].reach + p[i].radius);
            }
            SYNC;
            EACH(i, n) {
                uint count = 0;
                for (uint j = 0; j < n; j++)
                    if (j != i) {
                        float bound = p[i].radius + p[j].radius + w[i].reach + w[j].reach + w[i].padding +
                                      w[j].padding;
                        float3 d = relative(p, w, i, j);
                        if (fabs(d.x) > bound || fabs(d.y) > bound || fabs(d.z) > bound)
                            continue;
                        uint k = i < j ? key(i, j, n) : key(j, i, n);
                        if (q[k].bondPlusOne && !b[q[k].bondPlusOne - 1].broken)
                            continue;
                        if (count == MaxNear) {
                            FAIL(NeighborFull);
                            break;
                        }
                        w[i].nearId[count++] = j;
                    }
                w[i].nearCount = count;
            }
            if (!lane)
                s->builds++;
            SYNC;
            CHECK;
        }
        // Single owner per unordered pair. With constant post-kick velocities
        // separation is affine, so a solved touching row cannot leave and
        // return before the next impulse. Every impulse rebuilds the query.
        EACH(i, n) {
            float soon = 1;
            for (uint t = 0; t < w[i].nearCount + c.floorOn; t++) {
                uint j = t == w[i].nearCount ? n : w[i].nearId[t];
                if (j < i)
                    continue;
                D Pair &row = q[key(i, j, n)];
                bool justSolved = epoch && row.active == c.sequence * 256 + epoch;
                row.when = 1;
                if (j == n) {
                    float gap = planeGap(p, w, i);
                    w[i].depth = fmax(w[i].depth, -gap);
                    if (!justSolved && p[i].v.y < 0)
                        row.when = fmax(0.0f, -gap / p[i].v.y);
                } else {
                    w[i].checks++;
                    float3 x = relative(p, w, i, j), v = p[i].v - p[j].v;
                    float r = p[i].radius + p[j].radius;
                    // Outward padding covers routine local float roundoff
                    // here only. It does not enter the contact predicate.
                    float bound = r + w[i].padding + w[j].padding;
                    if (fabs(x.x) > bound + left * fabs(v.x) || fabs(x.y) > bound + left * fabs(v.y) ||
                        fabs(x.z) > bound + left * fabs(v.z))
                        continue;
                    w[i].narrow++;
                    w[i].depth = fmax(w[i].depth, r - norm(x));
                    if (!justSolved)
                        row.when = crossing(x, v, r);
                }
                if (row.when < soon) {
                    soon = row.when;
                    w[i].winner = key(i, j, n);
                }
            }
            w[i].first = soon;
        }
        SYNC;
        if (!lane) {
            float first = 1;
            for (uint i = 0; i < n; i++)
                if (w[i].first < first) {
                    first = w[i].first;
                    s->culprit = w[i].winner;
                }
            s->remaining = left;
            s->repeats = s->prior == s->culprit + 1 ? s->repeats + 1 : 1;
            s->prior = s->culprit + 1;
            s->earliest = first;
            if (first <= left)
                s->epochs++;
        }
        SYNC;
        float dt = fmin(s->earliest, left);
        if (s->earliest <= left && epoch >= MaxEpochs) {
            if (!lane)
                FAIL(Limit);
            return;
        }
        if (dt < 0 || !isfinite(dt)) {
            if (!lane)
                FAIL(Stalled);
            return;
        }
        // Exact minimum distance of every admitted segment. Fail closed
        // before a residual could carry a center through another center or
        // through the plane. Check committed endpoints separately below.
        EACH(i, n) {
            if (c.floorOn) {
                float low = planeGap(p, w, i) + fmin(dt * p[i].v.y, 0.0f);
                w[i].path = fmax(w[i].path, -low);
                if (low <= -p[i].radius)
                    FAIL(UnsafeDrift);
            }
            for (uint t = 0; t < w[i].nearCount; t++) {
                uint j = w[i].nearId[t];
                if (j < i)
                    continue;
                float3 x = relative(p, w, i, j), v = p[i].v - p[j].v;
                float vv = scalar(v, v);
                float closest = vv > 0 ? fmax(0.0f, fmin(dt, -scalar(x, v) / vv)) : 0;
                float dist = norm(x + closest * v);
                w[i].path = fmax(w[i].path, p[i].radius + p[j].radius - dist);
                if (dist < 0.5f * (p[i].radius + p[j].radius) && dist < norm(x))
                    FAIL(UnsafeDrift);
            }
        }
        SYNC;
        CHECK;
        EACH(i, n) {
            float3 add = dt * p[i].v + w[i].correction;
            float3 next = p[i].x + add;
            w[i].correction = add - (next - p[i].x);
            p[i].x = next;
        }
        SYNC;
        // Sub-ulp flight to a nearly supported floor can be real. Keep
        // its time debit until representable, just like position drift.
        float charge = dt + debit;
        float remainder = left - charge;
        debit = charge - (left - remainder);
        left = dt == left ? 0.0f : fmax(remainder, 0.0f);
        if (s->earliest > dt)
            break;
        ++epoch;

        // Rebuild actual touching rows, including a collision exactly on
        // the terminal boundary. Only the analytic winner(s) can qualify
        // with a positive rounded gap. Save that signed gap for auditing.
        EACH(i, n) {
            for (uint t = 0; t < w[i].nearCount + c.floorOn; t++) {
                uint j = t == w[i].nearCount ? n : w[i].nearId[t];
                if (j < i)
                    continue;
                D Pair &r = q[key(i, j, n)];
                r.active = 0;
                float3 d = j < n ? relative(p, w, i, j) : XYZ(0, 1, 0);
                float len = norm(d);
                float gap = j < n ? len - (p[i].radius + p[j].radius) : planeGap(p, w, i);
                if (gap > 0 && r.when != dt)
                    continue;
                if (len <= 0) {
                    FAIL(Coincident);
                    continue;
                }
                if (gap > 0.001f) {
                    FAIL(Invalid);
                    continue;
                }
                r.active = c.sequence * 256 + epoch;
                r.normal = d / len;
                r.gap = gap;
                r.vn = scalar(j < n ? p[i].v - p[j].v : p[i].v, r.normal);
                r.impulse = 0;
            }
        }
        SYNC;
        EACH(i, n) {
            uint count = 0;
            for (uint t = 0; t < w[i].nearCount + c.floorOn; t++) {
                uint j = t == w[i].nearCount ? n : w[i].nearId[t];
                uint k = i < j ? key(i, j, n) : key(j, i, n);
                if (q[k].active) {
                    if (count == MaxTouch) {
                        FAIL(Dense);
                        break;
                    }
                    w[i].touch[count++] = k;
                }
            }
            w[i].count = count;
        }
        SYNC;
        CHECK;
        // Row-sum diagonal majorizer of J M^-1 J^T. Orthogonal
        // neighbors do not reduce the step length of a normal row.
        EACH(i, n) for (uint u = 0; u < w[i].count; u++) {
            uint k = w[i].touch[u];
            if (k < key(i, 0, n))
                continue;
            uint j = k % (n + 1);
            float den = 0;
            for (uint v = 0; v < w[i].count; v++)
                den += fabs(scalar(q[k].normal, q[w[i].touch[v]].normal)) / p[i].mass;
            if (j < n)
                for (uint v = 0; v < w[j].count; v++)
                    den += fabs(scalar(q[k].normal, q[w[j].touch[v]].normal)) / p[j].mass;
            q[k].den = den;
        }
        SYNC;
        for (uint itr = 0; itr < c.iterations; itr++) {
            EACH(i, n) for (uint u = 0; u < w[i].count; u++) {
                uint k = w[i].touch[u];
                if (k < key(i, 0, n))
                    continue;
                uint j = k % (n + 1);
                D Pair &r = q[k];
                float speed = scalar(j < n ? p[i].v - p[j].v : p[i].v, r.normal);
                float den = r.den;
                float impulse = fmax(0.0f, r.impulse - speed / den);
                r.delta = impulse - r.impulse;
                r.impulse = impulse;
            }
            SYNC;
            EACH(i, n) {
                float3 impulse = XYZ(0, 0, 0);
                for (uint u = 0; u < w[i].count; u++) {
                    uint k = w[i].touch[u];
                    impulse += q[k].normal * (k < key(i, 0, n) ? -q[k].delta : q[k].delta);
                }
                p[i].v += impulse / p[i].mass;
            }
            SYNC;
        }
        EACH(i, n) for (uint u = 0; u < w[i].count; u++) {
            uint k = w[i].touch[u];
            if (k < key(i, 0, n))
                continue;
            uint j = k % (n + 1);
            D Pair &r = q[k];
            float after = scalar(j < n ? p[i].v - p[j].v : p[i].v, r.normal);
            w[i].closing = fmax(w[i].closing, -after);
            if (r.impulse <= 0)
                continue;
            if (j == n) {
                w[i].floors++;
                w[i].external += XYZ(1.0f, -p[i].x.z, p[i].x.x) * r.impulse;
            } else
                w[i].contacts++;
            float work = -0.5f * r.impulse * (r.vn + after);
            w[i].loss += work;
            journal(s, log, c.capacity,
                    {c.substep, epoch, j < n ? 0u : 1u, i, j < n ? int(j) : -1, -1, c.h - left, r.gap, r.vn,
                     r.impulse, work, r.normal});
        }
        EACH(i, n) {
            float3 d = p[i].x - w[i].anchor;
            w[i].outside = norm(d) > w[i].reach || norm(d + left * p[i].v) > w[i].reach;
        }
        SYNC;
        CHECK;
        if (!lane) {
            s->refresh = 0;
            for (uint i = 0; i < n; i++)
                s->refresh |= w[i].outside;
        }
        SYNC;
    }
    // One irreversible update at the accepted endpoint, independent of
    // iterations and contact epochs. Plastic return precedes rupture.
    EACH(e, c.m) {
        D Bond &r = b[e];
        if (r.broken || !c.mode)
            continue;
        float3 d = relative(p, w, r.a, r.b);
        float len = norm(d);
        if (len <= 0) {
            FAIL(Coincident);
            continue;
        }
        float3 normal = d / len;
        float speed = scalar(p[r.a].v - p[r.b].v, normal);
        if (c.mode == 2) {
            float target = fmax(r.original * (1.0f - r.crush), len + r.original * r.yieldAt);
            if (target < r.rest) {
                float paid = 0.5f * r.k * (sq(len - r.rest) - sq(len - target));
                journal(s, log, c.capacity,
                        {c.substep, epoch + 1, 2, r.a, int(r.b), int(e), c.h, len - r.rest, speed, 0, paid,
                         normal});
                r.rest = target;
                r.plastic += paid;
                r.yields++;
            }
        }
        if (fabs(len - r.rest) >= r.original * r.failAt) {
            r.fracture = 0.5f * r.k * sq(len - r.rest);
            r.broken = 1;
            journal(s, log, c.capacity,
                    {c.substep, epoch + 2, 3, r.a, int(r.b), int(e), c.h, len - r.rest, speed, 0,
                     r.fracture, normal});
        }
    }
    SYNC;
    EACH(i, n) {
        // All final nonbonded pairs are either in the swept list or
        // a just-opened bond, which was excluded while material was intact.
        float depth = c.floorOn ? fmax(0.0f, -planeGap(p, w, i)) : 0;
        for (uint t = 0; t < w[i].nearCount; t++) {
            uint j = w[i].nearId[t];
            if (j > i)
                depth = fmax(depth, p[i].radius + p[j].radius - norm(relative(p, w, i, j)));
        }
        for (uint u = 0; u < w[i].degree; u++) {
            D Bond &r = b[w[i].edge[u]];
            if (r.broken && r.a == i)
                depth = fmax(depth, p[i].radius + p[r.b].radius - norm(relative(p, w, i, r.b)));
        }
        w[i].end = depth;
        w[i].depth = fmax(w[i].depth, depth);
        if (!isfinite(scalar(p[i].x, p[i].x) + scalar(p[i].v, p[i].v)))
            FAIL(Invalid);
    }
    SYNC;
    if (!lane && !LOAD(s->error))
        s->completed++;
}
#undef CHECK
#undef EACH
#undef SYNC
#undef D
#undef LOAD
#undef INC
#undef FAIL
#undef ATOMIC
