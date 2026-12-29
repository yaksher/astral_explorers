"""Sampling, chronology and coverage rules independent of production flags."""
from dataclasses import replace
from math import dist, isfinite
from geometry import Solid, add, dot, parallel_gap, scale

PAIR = 50e-6
GROUND = 180e-6
EPS_TIME = 2e-12  # CSV roundoff only, not the contact-time test


def timing(reference, lo, hi, speed):
    """T02 constant-speed translation only. Charge the worst bracket end."""
    if any(x is None for x in (reference, lo, hi, speed)):
        return "unknown"
    if not all(map(isfinite, (reference, lo, hi, speed))) or lo > hi or speed < 0:
        raise ValueError("invalid time interval or speed")
    error = max(abs(lo-reference), abs(hi-reference), hi-lo)
    return "within" if error <= 1e-6 and speed*error <= .001 else "outside"


def depth(gap):
    lo,hi = gap
    if not isfinite(lo) or not isfinite(hi) or lo > hi:
        raise ValueError("invalid gap interval")
    return max(0., -hi), max(0., -lo)


def classify(observed, normal=None):
    """Only report a pass for the supplied population of depth bounds."""
    low,high = observed
    if low < 0 or high < low or not isfinite(high):
        raise ValueError("invalid depth")
    if normal is not None:
        return "outside" if low > normal else "within" if high <= normal else "unknown"
    if low > .30:
        return "over-cap"
    if high <= .10:
        return "target"
    if high <= .30 and low > .10:
        return "temporary"
    return "unknown"


def span_depth(left, right, travel=None, continuous=True):
    """Enclose maximum depth given certified total surface motion.

    Signed gap can decrease by at most the motion from the left and
    increase by at most the motion to the right. Sum the inequalities.
    No motion budget can be inferred from a pair of sampled speeds.
    """
    if not continuous or travel is None or left is None or right is None:
        return None
    seen = max(depth(left)[0],depth(right)[0])
    if not isfinite(travel) or travel < max(0.,left[0]-right[1],right[0]-left[1]):
        raise ValueError("inconsistent travel budget")
    return seen,max(seen,(travel-left[0]-right[0])/2)


def checkpoints(origin, reached, samples):
    """Never interpolate across an unobserved target or replace it by publication."""
    if origin is None:
        return
    epochs = sorted(samples)
    for index in range(5):
        t = origin + index/120.
        matches = [s for s in epochs if abs(s-t) <= EPS_TIME]
        if reached < t-EPS_TIME:
            status = "unreached"
        elif not matches:
            status = "unsampled"
        elif samples[matches[-1]] is None:
            status = "incomplete"
        else:
            status = "observed"
        yield index,t,status,matches[-1] if status == "observed" else None


def eligibility(left,right,owners,initial):
    if any(key not in ledger for key in (left,right) for ledger in (owners,initial)):
        return "unknown"
    if owners[left] == owners[right]:
        return "welded"
    return "released" if initial[left] == initial[right] else "external"


def parallel_pass(a,b,v,duration):
    """First touch and minimum gap under fixed-orientation linear translation.

    The maximum of projected clearances is convex in translation. Minimize
    first, then bracket approach. Report grazing within 1 nm separately.
    """
    if not isinstance(a,Solid) or not isinstance(b,Solid):
        raise ValueError("requires round sections")
    if a.length and b.length:
        sign = 1 if dot(a.axis,b.axis) >= 0 else -1
        if dist(a.axis,scale(sign,b.axis)) > 1e-12:
            raise ValueError("misaligned")
    def gap(t):
        return parallel_gap(a,replace(b,center=add(b.center,scale(t,v))))
    l,r = 0.,duration
    for _ in range(86):
        p,q = (2*l+r)/3,(l+2*r)/3
        if gap(p) < gap(q):
            r = q
        else:
            l = p
    minimum,t = min((gap(x),x) for x in (0.,(l+r)/2,duration))
    if minimum >= -1e-9:
        return minimum,None
    l,r = 0.,t
    if gap(0) <= 0:
        return minimum,(0.,0.)
    for _ in range(60):
        p = (l+r)/2
        if gap(p) > 0:
            l = p
        else:
            r = p
    return minimum,(l,r)


def response_test(gap, first_touch, impulse, speed):
    """Compare a single translational prediction with an observed impulse time."""
    if first_touch is None:
        if gap < -1e-9:
            return "unknown"
        return "clear" if impulse is None else "spurious"
    if impulse is None:
        return "missed"
    return timing(first_touch,impulse,impulse,speed)
