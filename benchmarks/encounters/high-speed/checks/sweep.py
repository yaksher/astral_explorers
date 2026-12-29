"""Free translation reference, independent of logged response and collision flags."""
from dataclasses import dataclass, replace
from math import dist, hypot

from geometry import Box, add, cross, dot, gap_bounds, scale, sub, unit
from oracle import parallel_pass


@dataclass(frozen=True)
class Transit:
    # None for both means proved clear. None for latest only means unresolved.
    earliest: float | None
    latest: float | None
    gap_floor: float | None = None


def axes(solid):
    return solid.halves if isinstance(solid,Box) else (solid.axis,)


def window(a,b,v,end):
    """Necessary time interval for overlapping projections on selected axes."""
    start = 0.
    delta = sub(b.center,a.center)
    normals = [*axes(a),*axes(b),v,cross(v,cross(delta,v))]
    normals.extend(cross(u,w) for u in axes(a) for w in axes(b))
    floor = -float('inf')
    for axis in normals:
        if hypot(*axis) < 1e-14:
            continue
        u = unit(axis)
        for n in (u,scale(-1,u)):
            gap = dot(delta,n)+a.minimum(scale(-1,n))+b.minimum(n)
            speed = dot(v,n)
            floor = max(floor,min(gap,gap+speed*end))
            # Never let roundoff discard a near tangent.
            if speed < 0:
                start = max(start,(gap-1e-10)/-speed)
            elif speed > 0:
                end = min(end,(1e-10-gap)/speed)
            elif gap > 1e-10:
                return None,None,gap
            if end < start:
                return None,None,None
    return start,end,floor


def transit(a,b,v,duration,limit=100):
    """Translate B relative to A by v for duration seconds.

    For skew solids keep an outer bracket around every unexcluded early
    leaf and the first sample with actual overlap. A grazing path with
    no interior witness is deliberately unresolved.
    """
    start,end,floor = window(a,b,v,duration)
    if start is None:
        return Transit(None,None,floor)
    if not isinstance(a,Box) and not isinstance(b,Box):
        sign = 1 if dot(a.axis,b.axis)>=0 else -1
        if not a.length or not b.length or dist(a.axis,scale(sign,b.axis)) < 1e-12:
            gap,hit = parallel_pass(a,b,v,duration)
            if hit is not None:
                return Transit(*hit,gap)
            if gap > 1e-9:
                return Transit(None,None,gap)
            return Transit(start,None,gap)

    speed = hypot(*v)
    stack = [(start,end)]
    earliest = latest = None
    while stack:
        lo,hi = stack.pop()
        if latest is not None and lo >= latest:
            continue
        if limit == 0:
            if earliest is None:
                earliest = lo
            break
        limit -= 1
        mid = (lo+hi)/2
        at = replace(b,center=add(b.center,scale(mid,v)))
        movement = speed*(hi-lo)/2
        low,high = gap_bounds(a,at)
        if low <= movement and high >= 0:
            low,high = gap_bounds(a,at,budget=80)
        if low > movement:
            continue
        if high < -1e-10:
            latest = mid
        if hi-lo <= 1e-9 and movement <= 1e-5:
            if earliest is None:
                earliest = lo
        else:
            if high >= -1e-10:
                stack.append((mid,hi))
            stack.append((lo,mid))
    if latest is not None and earliest is None:
        earliest = latest
    return Transit(earliest,latest)
