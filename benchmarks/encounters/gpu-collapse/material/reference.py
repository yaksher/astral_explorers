"""Whole-branch, double-precision references for initially relaxed, 1 m axial pairs."""
from dataclasses import dataclass
from math import atan2, cos, exp, expm1, log1p, pi, sin, sqrt


@dataclass(frozen=True)
class Case:
    speed: float
    ma: float = 1.
    mb: float = 1.
    k: float = 125000.
    damping: float = .1
    onset: float = .02
    cap: float = .35
    failure: float = .1
    diameter: float = .25
    mode: int = 2            # 0 elastic, 1 brittle, 2 crush
    ticks: int = 4
    reverse: bool = False

    @property
    def mu(self):
        return self.ma*self.mb/(self.ma+self.mb)

    @property
    def energy(self):
        return self.mu*self.speed**2/2


CASES = {
    "compress": Case(18),
    "elastic": Case(18, mode=0),
    "tension": Case(-120, damping=0, ticks=2),
    "recontact": Case(200, damping=0, mode=1, ticks=2),
    "same-step": Case(200, damping=0, mode=1, diameter=.8, ticks=2),
    "oscillator": Case(1, k=5000, damping=0, mode=0, ticks=6),
    "reverse": Case(1, k=5000, damping=0, mode=0, ticks=12, reverse=True),
    "under": Case(8),
    "brief": Case(11.62),
    "unequal": Case(16, mb=3),
    "heavy": Case(22, ma=2, mb=7, damping=.25),
    "cap-return": Case(64, damping=0),
    "cap-break": Case(140),
}
SUBDIVISIONS = (16, 32, 64, 128, 256, 1024)


def crossing(fn, target, end):
    """First rising crossing before a known maximum."""
    lo, hi = 0., end
    assert fn(lo) <= target <= fn(hi)
    for _ in range(70):
        t = (lo+hi)/2
        if fn(t) < target:
            lo = t
        else:
            hi = t
    return hi


def continuous(p):
    # For these free initial conditions only the first excursion can
    # produce plasticity or fracture. Propagate entire phases, never a grid.
    w = sqrt(p.k/p.mu)
    a = p.damping*w
    b = sqrt(w*w-a*a)
    end = p.ticks/60
    r = dict(yield_s=-1., cap_s=-1., peak_s=-1., unload_s=-1., break_s=-1., hit_s=-1.,
             peak=0., set=0., fracture=0., contact=0., hit_impulse=0., broken_s=0.,
             elapsed=end, projection=0., numerical=0.)
    if p.reverse:
        assert a == 0 and p.mode == 0
    sign = 1 if p.speed >= 0 else -1
    # Represent elastic compression as radius*sin(b*t+phase)*exp(-a*t).
    phase = 0.
    radius = abs(p.speed)/b
    start = 0.

    def value(t):
        return radius*sin(b*t+phase)*exp(-a*t)

    def rate(t):
        return radius*b*cos(b*t+phase)*exp(-a*t)-a*value(t)

    crest = atan2(b, a)
    peak = crest/b
    if sign > 0 and p.mode == 2 and value(peak) > p.onset:
        start = r["yield_s"] = crossing(value, p.onset, peak)
        vy = rate(start)
        f = w*w*p.onset
        if a == 0:
            stop = vy/f

            def travel(t):
                return t*(vy-f*t/2)

            def speed(t):
                return vy-f*t
        else:
            c = f/(2*a)
            stop = log1p(vy/c)/(2*a)

            def travel(t):
                return -(vy+c)*expm1(-2*a*t)/(2*a)-c*t

            def speed(t):
                return (vy+c)*exp(-2*a*t)-c

        if travel(stop) >= p.cap:
            t = crossing(travel, p.cap, stop)
            r["set"] = p.cap
            start += t
            r["cap_s"] = start
            v = speed(t)
        else:
            r["set"] = travel(stop)
            start += stop
            v = 0.
        phase = atan2(b*p.onset, v+a*p.onset)
        radius = p.onset/sin(phase)
        peak = (crest-phase)/b

    if p.mode and value(peak) >= p.failure:
        t = crossing(value, p.failure, peak)
        when = r["break_s"] = start+t
        assert when < end
        q, v = sign*p.failure, sign*rate(t)
        r["fracture"] = p.k*p.failure**2/2
        r["broken_s"] = end-when
        gap = 1-r["set"]-q-p.diameter
        assert gap >= 0
        if v > 0 and gap/v <= end-when:
            r["hit_s"] = when+gap/v
            r["hit_impulse"] = p.mu*v
            r["contact"] = p.mu*v*v/2
            q, v = 1-r["set"]-p.diameter, 0.
        else:
            q += v*(end-when)
        stored = 0.
    else:
        assert sign > 0
        r["peak_s"] = start+peak
        r["peak"] = r["set"]+value(peak)
        r["unload_s"] = start+(pi-phase)/b
        assert r["unload_s"] < end
        q, v = (0., -p.speed) if p.reverse else (value(end-start), rate(end-start))
        stored = p.k*q*q/2
    r.update(q=q, v=v, plastic=p.k*p.onset*r["set"])
    r["viscous"] = p.energy-stored-p.mu*v*v/2-r["plastic"]-r["fracture"]-r["contact"]
    return r


def endpoint(p, n):
    """Separate double-precision endpoint check in length and rest coordinates."""
    length, rest, rate = 1., 1., -p.speed
    h = 1/(60*n)
    drag = 2*p.damping*sqrt(p.k*p.mu)
    r = dict(plastic=0., projection=0., viscous=0., numerical=0., fracture=0.,
             contact=0., break_s=-1., hit_s=-1., hit_impulse=0.)
    for i in range(p.ticks*n):
        if p.reverse and i*2 == p.ticks*n:
            rate = -rate
        if r["break_s"] >= 0:
            if rate < 0 and length+h*rate <= p.diameter:
                r["hit_s"] = i*h+(p.diameter-length)/rate
                r["hit_impulse"] = -p.mu*rate
                r["contact"] = p.mu*rate**2/2
                length, rate = p.diameter, 0.
            else:
                length += h*rate
            continue
        new = (p.mu*rate-h*p.k*(length-rest))/(p.mu+h*drag+h*h*p.k)
        r["viscous"] += drag*h*new**2
        r["numerical"] += (p.mu*(new-rate)**2+p.k*(h*new)**2)/2
        length += h*new
        rate = new
        if p.mode == 2:
            shorter = max(1-p.cap, min(length+p.onset, rest))
            released = .5*p.k*((length-rest)**2-(length-shorter)**2)
            work = p.k*p.onset*(rest-shorter)
            r["plastic"] += work
            r["projection"] += released-work
            rest = shorter
        if p.mode and abs(length-rest) >= p.failure:
            r["fracture"] = .5*p.k*(length-rest)**2
            r["break_s"] = (i+1)*h
    r.update(q=rest-length, v=-rate, set=1-rest)
    return r
