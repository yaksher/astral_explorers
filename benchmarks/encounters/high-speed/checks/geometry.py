"""Independent double-precision geometry for the high-speed capture checks."""
from dataclasses import dataclass
from heapq import heappop, heappush
from itertools import product
from math import dist, fsum, hypot, isfinite, sqrt


def add(a, b):
    return a[0]+b[0], a[1]+b[1], a[2]+b[2]


def sub(a, b):
    return a[0]-b[0], a[1]-b[1], a[2]-b[2]


def scale(s, v):
    return s*v[0], s*v[1], s*v[2]


def dot(a, b):
    return fsum((a[0]*b[0], a[1]*b[1], a[2]*b[2]))


def cross(a, b):
    return (a[1]*b[2]-a[2]*b[1], a[2]*b[0]-a[0]*b[2], a[0]*b[1]-a[1]*b[0])


def unit(a):
    size = hypot(*a)
    if not isfinite(size) or size == 0:
        raise ValueError("invalid direction")
    return scale(1/size, a)


@dataclass(frozen=True)
class Solid:
    center: tuple
    base: float
    top: float
    length: float
    axis: tuple

    @property
    def bound(self):
        return hypot(max(self.base,self.top), self.length/2)

    def minimum(self, normal):
        """Lower end of this solid's scalar projection about its centre."""
        if self.length == 0:
            return -self.base
        axial = dot(self.axis, normal)*self.length/2
        radial = hypot(*cross(self.axis, normal))
        return min(-axial-self.base*radial, axial-self.top*radial)

    def witness(self, n):
        """An extremal displacement attaining minimum(n)."""
        if not self.length:
            return scale(-self.base,n)
        radial = cross(self.axis,cross(n,self.axis))
        r = hypot(*radial)
        # If parallel, a cap centre is a valid witness.
        side = scale(-1/r,radial) if r > 1e-14 else (0.,0.,0.)
        h = self.length/2
        if dot(self.axis,n)*self.length >= r*(self.top-self.base):
            return add(scale(-h,self.axis),scale(self.base,side))
        return add(scale(h,self.axis),scale(self.top,side))

    def plane_gap(self, point, normal):
        return dot(sub(self.center,point),normal) + self.minimum(normal)


@dataclass(frozen=True)
class Box:
    center: tuple
    halves: tuple

    @property
    def bound(self):
        return sqrt(sum(dot(v,v) for v in self.halves))

    def minimum(self,n):
        return -sum(abs(dot(v,n)) for v in self.halves)

    def witness(self,n):
        return tuple(sum((-v[i] if dot(v,n)>0 else v[i]) for v in self.halves)
                     for i in range(3))

    def plane_gap(self, point, normal):
        return dot(sub(self.center,point),normal) + self.minimum(normal)


def sphere_pass(delta, velocity, radius, duration):
    """Minimum signed gap and entry time for a translating sphere pair.

    Tangency alone gives no closing response. Inputs are relative A minus B.
    """
    speed = hypot(*velocity)
    if speed == 0:
        return hypot(*delta)-radius, None
    direction = unit(velocity)
    along = -dot(delta, direction)
    side = hypot(*cross(delta, direction))
    travel = speed*duration
    gap = hypot(side, along-min(travel,max(0.,along)))-radius
    if side >= radius or along <= 0:
        return gap, None
    entry = along-sqrt((radius-side)*(radius+side))
    return gap, max(0.,entry/speed) if entry <= travel else None


def slab_pass(position, speed, radius, half_width, duration):
    """Signed separation from an infinite slab on the x axis."""
    finish = position + speed*duration
    nearest = 0. if position*finish <= 0. else min(abs(position),abs(finish))
    width = radius+half_width
    gap = nearest-width
    if position*speed >= 0 or gap > 0:
        return gap, None
    return gap, max(0.,(abs(position)-width)/abs(speed))


def cone_gap(axial, radial, levels):
    """Signed distance to a convex meridian of a solid of revolution.

    levels are axial location/radius pairs ordered from bottom to top.
    Concavity of radius makes the meridian convex. Distance to the axis
    between caps is not a candidate boundary.
    """
    start, finish = levels[0], levels[-1]
    best = min(hypot(axial-x, max(0.,radial-r)) for x,r in (start,finish))
    inside = start[0] <= axial <= finish[0]
    for (x,r),(y,s) in zip(levels,levels[1:]):
        dx, dr = y-x, s-r
        if dx <= 0:
            raise ValueError("non-increasing cross sections")
        u = ((axial-x)*dx + (radial-r)*dr)/(dx*dx+dr*dr)
        t = min(1.,max(0.,u))
        best = min(best,hypot(axial-x-t*dx,radial-r-t*dr))
        inside = inside and (radial-r)*dx <= (axial-x)*dr
    return -best if inside else best


def parallel_gap(a, b):
    """Signed translation distance for spheres or parallel frusta."""
    if not a.length and not b.length:
        return dist(a.center,b.center)-a.base-b.base
    if not a.length:
        a,b = b,a
    offset = sub(b.center,a.center)
    axial = dot(offset,a.axis)
    radial = hypot(*cross(offset,a.axis))
    if not b.length:
        return cone_gap(axial,radial,[(-a.length/2,a.base),(a.length/2,a.top)])-b.base

    # A minus B is itself a solid of revolution. Allocate axial travel
    # first to the frustum with larger radius slope in the sum.
    bottom,top = (b.top,b.base) if dot(a.axis,b.axis) >= 0 else (b.base,b.top)
    half = (a.length+b.length)/2
    if (a.top-a.base)*b.length >= (top-bottom)*a.length:
        mid = (-half+a.length, a.top+bottom)
    else:
        mid = (-half+b.length, a.base+top)
    return cone_gap(axial,radial,[(-half,a.base+bottom),mid,(half,a.top+top)])


def _coarse(a, b):
    """Enclose signed separation, including nonparallel poses.

    Rotating each frustum about its centre through the shortest angle
    needed for parallel axes costs at most its enclosing radius times
    the chord between those unit axes. Choose the cheaper rotation.
    Supplement the resulting lower bound with exact separating planes.
    """
    if isinstance(a,Box) or isinstance(b,Box):
        offset = sub(b.center,a.center)
        axes = lambda s: s.halves if isinstance(s,Box) else (s.axis,)
        vectors = [*axes(a),*axes(b),offset]
        vectors.extend(cross(u,v) for u in axes(a) for v in axes(b))
        lo = -float('inf')
        for d in vectors:
            if hypot(*d) < 1e-14:
                continue
            n = unit(d)
            for v in (n,scale(-1,n)):
                lo = max(lo,dot(offset,v)+b.minimum(v)+a.minimum(scale(-1,v)))
        if isinstance(a,Box) and isinstance(b,Box) and lo <= 0:
            return lo,lo  # all face axes and edge cross products
        return lo, hypot(*offset)
    if not a.length or not b.length:
        d = parallel_gap(a,b)
        return d,d
    sign = 1 if dot(a.axis,b.axis) >= 0 else -1
    if a.bound < b.bound:
        a,b = b,a
    rotation = dist(a.axis,scale(sign,b.axis))*b.bound
    aligned = parallel_gap(a,b)
    lo,hi = aligned-rotation,aligned+rotation
    offset = sub(b.center,a.center)
    for normal in (a.axis,b.axis,offset,cross(a.axis,b.axis),
                   cross(a.axis,cross(offset,a.axis)),cross(b.axis,cross(offset,b.axis))):
        if hypot(*normal) < 1e-14:
            continue
        n = unit(normal)
        for direction in (n,scale(-1,n)):
            lo = max(lo,dot(offset,direction)+a.minimum(scale(-1,direction))+b.minimum(direction))
    if lo > hi+1e-8:
        raise ArithmeticError("inconsistent gap bounds")
    return min(lo,hi),hi


def gap_bounds(a, b, precision=1e-6, budget=0):
    """Bound maximum separating gap over unit directions, optional refinement.

    Every point q of B-A bounds the minimum projection from above. For
    directions inside a spherical triangle, write n = w/|w| for a convex
    combination w of its three unit corners. Dot(q,w) is no larger than
    the largest corner value. For a positive numerator use an independent
    lower bound on |w|. For a negative numerator use |w| <= 1 instead.
    Exhausting the budget leaves a wider interval, never a forced answer.
    """
    lo,hi = _coarse(a,b)
    if not budget or hi-lo <= precision:
        return lo,hi
    offset = sub(b.center,a.center)
    queue = []

    def witness(n):
        return add(offset,sub(b.witness(n),a.witness(scale(-1,n))))

    def triangle(p,q,r):
        nonlocal lo
        n = unit(add(p,add(q,r)))
        denom = min(dot(n,v) for v in (p,q,r))
        w = witness(n)
        lo = max(lo,dot(offset,n)+a.minimum(scale(-1,n))+b.minimum(n))
        upper = max(dot(w,v) for v in (p,q,r))
        upper = upper/denom if upper > 0 else upper
        if upper > lo:
            heappush(queue,(-upper,p,q,r))

    for x,y,z in product((-1.,1.),repeat=3):
        triangle((x,0.,0.),(0.,y,0.),(0.,0.,z))
    for _ in range(budget):
        if not queue or min(hi,-queue[0][0])-lo <= precision:
            break
        _,p,q,r = heappop(queue)
        u,v,w = unit(add(p,q)),unit(add(q,r)),unit(add(r,p))
        for corners in ((p,u,w),(q,v,u),(r,w,v),(u,v,w)):
            triangle(*corners)
    upper = min(hi,-queue[0][0]) if queue else lo
    return lo,max(lo,upper)
