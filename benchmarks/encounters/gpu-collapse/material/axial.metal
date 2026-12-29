// layout.h is prepended by dispatch.mm. Positive rate closes the pair.
// Total compression = q + set. After release q only tracks free motion.
#include <metal_stdlib>
using namespace metal;

struct Law {
    float mu, w2, alpha, beta, drag, onset;
};

// Exact subflow. The third component is this segment's plastic advance.
static float3 evolve(Law m, float q, float v, bool plateau, float t) {
    if (plateau) {
        float x = 2*m.alpha*t;
        // phi2 = (exp(-x) - 1 + x)/x^2. Avoid cancellation at x=0.
        float phi2 = x < .125f
            ? .5f - x*(1.f/6 - x*(1.f/24 - x*(1.f/120 - x*(1.f/720 - x/5040))))
            : (1 - (1 - exp(-x))/x)/x;
        float dv = -t*(m.w2*m.onset + 2*m.alpha*v);
        return float3(q, v + dv*(1 - x*phi2), t*(v + dv*phi2));
    }
    float c = cos(m.beta*t), s = sin(m.beta*t)/m.beta;
    float r = exp(-m.alpha*t);
    return float3(r*(q*c + (v + m.alpha*q)*s),
                  r*(v*c - (m.w2*q + m.alpha*v)*s), 0);
}

// Independent five-point Gauss-Legendre integral of c v^2. No residual
// is reclassified as material absorption or viscosity.
static float dissipation(Law m, float q, float v, bool flow, float t) {
    if (m.drag == 0) return 0;
    float h = .5f*t;
    float u = evolve(m, q, v, flow, h).y;
    float sum = .5688888889f*u*u;
    for (int i = 0; i < 2; ++i) {
        float dt = h*(i == 0 ? .5384693101f : .9061798459f);
        float a = evolve(m, q, v, flow, h-dt).y;
        float b = evolve(m, q, v, flow, h+dt).y;
        sum += (i == 0 ? .4786286705f : .2369268851f)*(a*a + b*b);
    }
    return m.drag*h*sum;
}

// Only bracket monotone intervals. Component 0 = displacement, 1 =
// speed, 2 = plastic travel. Bounds give < 0.1 ns at n >= 16.
static float root(Law m, float q, float v, bool flow, float high,
                  int component, float goal, bool increasing) {
    float low = 0;
    for (int i = 0; i < 24; ++i) {
        float mid = (low + high)*.5f;
        float x = evolve(m, q, v, flow, mid)[component];
        if (increasing ? x >= goal : x <= goal) high = mid;
        else low = mid;
    }
    return high;
}

static void releaseBond(Input p, thread Output &s, float now) {
    s.breakTime = now;
    s.fracture = .5f*p.k*s.q*s.q;
    if (1 - s.set - s.q < p.diameter) s.status = 3;
}

// Moving former neighbours are eligible immediately, including the
// unconsumed portion of the same substep. Perfectly inelastic, one axis.
static void freePair(Input p, Law m, thread Output &s, float now, float dt) {
    float gap = 1 - s.set - s.q - p.diameter;
    if (s.v > 0 && gap <= s.v*dt) {
        s.hitTime = now + gap/s.v;
        s.hitImpulse = m.mu*s.v;
        s.contact = .5f*m.mu*s.v*s.v;
        s.q = 1 - p.diameter - s.set;
        s.v = 0;
        s.hits++;
    } else {
        s.q += dt*s.v;
    }
    s.brokenDuration += dt;
}

// v2 control: implicit endpoint, then fixed-length plastic return and
// threshold check. projection is the excess over ideal plateau work.
static void backward(Input p, Law m, thread Output &s, float now, float h) {
    // Solve for the increment to avoid repeatedly scaling the full
    // incoming velocity by a denominator rounded near one.
    float d = 2*m.alpha + h*m.w2;
    float v = s.v - h*(m.w2*s.q+d*s.v)/(1+h*d);
    float dv = v - s.v, dq = h*v;
    s.numerical += .5f*(m.mu*dv*dv + p.k*dq*dq);
    s.viscous += m.drag*h*v*v;
    if (s.v > 0 && v <= 0 && s.peakTime < 0) {
        s.peakTime = now-h;
        s.peak = s.q+s.set;
    }
    if (s.q > 0 && s.q+dq <= 0 && s.unloadTime < 0) s.unloadTime = now;
    s.q += dq;
    s.v = v;
    if (p.mode == 2 && s.q > p.onset && s.set < p.cap) {
        float dp = min(p.cap-s.set, s.q-p.onset);
        if (s.yieldTime < 0) s.yieldTime = now;
        s.plastic += p.k*p.onset*dp;
        s.projection += p.k*dp*(s.q-p.onset-.5f*dp);
        if (dp >= p.cap-s.set) {
            s.capTime = now;
            s.set = p.cap;
            s.q -= dp;
        } else {
            s.set += dp;
            s.q = p.onset;
        }
    }
    if (p.mode && abs(s.q) >= p.failure) releaseBond(p, s, now);
}

enum Event { End, Reverse, Yield, Limit, Fracture, Unload };

static float split(Input p, Law m, thread Output &s, float now, float dt) {
    float q = s.q, v = s.v;
    bool loading = v > 0 || (v == 0 && q < 0);
    bool soft = p.mode == 2 && s.set < p.cap;
    bool flow = soft && q == p.onset && loading;
    Event event = End;
    float3 trial = evolve(m, q, v, flow, dt);
    // With omega*h <= 1 an elastic step contains at most one turning
    // point. Cut there first, even if both endpoints miss a threshold.
    if ((v > 0 && trial.y <= 0) || (v < 0 && trial.y >= 0)) {
        dt = root(m, q, v, flow, dt, 1, 0, v < 0);
        event = Reverse;
        trial = evolve(m, q, v, flow, dt);
    }
    if (flow && trial.z >= p.cap-s.set) {
        dt = root(m, q, v, true, dt, 2, p.cap-s.set, true);
        event = Limit;
    } else if (!loading && q > 0 && trial.x <= 0 && s.unloadTime < 0) {
        dt = root(m, q, v, false, dt, 0, 0, false);
        event = Unload;
    } else if (!flow && p.mode) {
        float bound = loading ? (soft ? p.onset : p.failure) : -p.failure;
        if (loading ? trial.x >= bound : trial.x <= bound) {
            dt = root(m, q, v, false, dt, 0, bound, loading);
            event = loading && soft ? Yield : Fracture;
        }
    }
    float3 next = evolve(m, q, v, flow, dt);
    float dp = event == Limit ? p.cap-s.set : next.z;
    if (!all(isfinite(next)) || !(dt > 0) || dp < 0 || dp > p.cap-s.set) {
        s.status = 4;
        return 0;
    }
    s.viscous += dissipation(m, q, v, flow, dt);
    s.plastic += p.k*p.onset*dp;
    s.set = event == Limit ? p.cap : s.set+dp;
    s.q = next.x;
    s.v = next.y;
    float when = now+dt;
    if (event == Yield) {
        if (s.yieldTime < 0) s.yieldTime = when;
        s.q = p.onset;
    } else if (event == Limit) {
        s.capTime = when;
    } else if (event == Fracture) {
        s.q = loading ? p.failure : -p.failure;
        releaseBond(p, s, when);
    } else if (event == Reverse) {
        s.v = 0;
        if (loading && s.peakTime < 0) {
            s.peakTime = when;
            s.peak = s.q+s.set;
        }
    } else if (event == Unload) {
        s.q = 0;
        s.unloadTime = when;
    }
    return dt;
}

static Output run(Input p) {
    Output s = {};
    s.yieldTime = s.capTime = s.peakTime = s.unloadTime = s.breakTime = s.hitTime = -1;
    s.v = p.speed;
    if (!(p.ma > 0 && p.mb > 0 && p.k > 0 && p.onset > 0 && p.failure > p.onset &&
          p.cap > 0 && p.cap+p.failure < 1 && p.diameter > 0 && p.diameter < 1 &&
          p.damping >= 0 && p.damping <= .5f && p.ticks > 0 && p.ticks <= 12 &&
          p.subdivisions > 0 && p.subdivisions <= 2048 && p.mode >= 0 && p.mode <= 2 &&
          p.budget > 0 && p.budget <= 12 && isfinite(p.speed) && isfinite(p.ma) &&
          isfinite(p.mb) && (p.reverse == 0 || (p.reverse == 1 && p.mode == 0 &&
          p.damping == 0 && p.ticks % 2 == 0)) && (p.exact == 0 || p.exact == 1))) {
        s.status = 1;
        return s;
    }
    float h = 1.f/(60*p.subdivisions);
    float mu = 1/(1/p.ma + 1/p.mb);
    float w2 = p.k/mu, alpha = p.damping*sqrt(w2);
    Law m = {mu, w2, alpha, sqrt(w2-alpha*alpha), 2*mu*alpha, p.onset};
    if (!(sqrt(w2)*h <= 1 && m.beta > 0 && isfinite(mu))) {
        s.status = 1;
        return s;
    }
    for (int i = 0; i < p.ticks*p.subdivisions; ++i) {
        if (p.reverse && 2*i == p.ticks*p.subdivisions) s.v = -s.v;
        float left = h;
        for (int part = 0; part < p.budget && left > 0; ++part) {
            float now = i*h+(h-left);
            float used = left;
            if (s.breakTime >= 0) freePair(p, m, s, now, left);
            else if (p.exact) used = split(p, m, s, now, left);
            else backward(p, m, s, now+left, left);
            s.segments++;
            if (s.status) return s;
            if (!(left-used < left && isfinite(s.v) && isfinite(s.q))) {
                s.status = 4;
                return s;
            }
            left -= used;
            s.elapsed = now+used;
        }
        if (left > 0) {
            s.status = 2;
            return s;
        }
    }
    return s;
}

kernel void axial(device const Input *inputs [[buffer(0)]],
                  device Output *outputs [[buffer(1)]],
                  uint id [[thread_position_in_grid]]) {
    outputs[id] = run(inputs[id]);
}
