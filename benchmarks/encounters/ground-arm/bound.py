"""Cover cylinders of possible action lines without sampling contact normals."""
import math

from field import (MU, J, M, R, add, anchor, bed, dot, fixed, journal, magnitude, mul, o, s,
                   shift, sub, t, unit, v2, velocity, w_hit)
from bed import smooth


def clearance(mid, radius):
    # Project the bounding ball to the rotating reference sphere.
    assert abs(magnitude(mid)-R) + radius < 100.
    reach = radius*1.0001 + 1e-7
    here = fixed(mid, t)
    assert abs(here[0])+reach < 100 and abs(here[2])+reach < 100
    # A skid can add at most the maximum lip. All other skid relief is negative.
    upper = .032
    for site, width, depth in bed:
        dist = magnitude(sub(here, site))
        lo = max(0., dist-reach) / width
        hi = (dist+reach) / width
        lip = .28*smooth((hi-.68)/.32)*(1-smooth((lo-1)*2))
        excavation = max(0., 1-hi*hi)**2
        upper += depth*(lip-excavation)
    return magnitude(mid)-R-radius-upper-1e-6


def tube(axis, radius, filled=False):
    """Prove clearance in a tube through the proxy, including the pose shift."""
    reach = math.hypot(s.h, s.r) + magnitude(s.offset)
    assert reach + magnitude(anchor) + 1e-5 < 24. and abs(magnitude(axis)-1) < 1e-12
    assert max(h for _, _, h, end in journal('7') if end) <= .32
    base = add(o, mul(shift, .5))
    cells = [(-24., 24.)]
    margin = float('inf')
    count = 0
    while cells:
        lo, hi = cells.pop()
        mid = .5*(lo+hi)
        center = add(anchor, mul(axis, mid))
        delta = sub(center, s.offset)
        axial = dot(delta, s.z)
        radial = magnitude(sub(delta, mul(s.z, axial)))
        r = radius + (hi-lo)*.5 + 1e-5
        # Reject only if the whole ball misses the requested geometry.
        count += 1
        if radial > s.r+r or abs(axial) > s.h+r:
            continue
        if not filled and radial < s.r-r and abs(axial) < s.h-r:
            continue
        lower = clearance(add(base, center), r+.5*magnitude(shift))
        if lower > .001:
            margin = min(lower, margin)
            continue
        assert hi-lo > 1e-5, (lo, hi, lower)
        cells.extend([(lo,mid), (mid,hi)])
    assert math.isfinite(margin)
    return dict(cells=count, radius_m=radius, gap_lower_m=margin)


def certificates():
    force = tube(unit(J), .1, filled=True)
    # Any slow material point lies in this tube through the recorded arm.
    speed, tolerance = .8, .02
    slow = tube(unit(w_hit), (speed + magnitude(velocity(anchor, True)))/magnitude(w_hit))
    slip = math.sqrt(speed**2-tolerance**2)
    # A relaxed necessary condition, independent of normal direction and load count.
    minimum = (.4*slip-tolerance)*magnitude(J)/math.hypot(1., MU)
    observed = -(dot(v2, J)+dot(w_hit, M))
    assert minimum > 142000 and observed < 0
    return dict(force_line=force, slow_surface=slow, single_moment_error_Nms=.1*magnitude(J),
                final_negative_dot_J=observed, relaxed_min_J=minimum)
