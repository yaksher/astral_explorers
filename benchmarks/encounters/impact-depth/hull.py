"""Independent separating-axis bounds for convex boxes and circular frusta."""
from itertools import chain
from math import cos, hypot, pi, sin, atan2, remainder


def vec(s):
    return tuple(map(float, s.split()))


def add(a, b):
    return (a[0]+b[0], a[1]+b[1], a[2]+b[2])


def sub(a, b):
    return (a[0]-b[0], a[1]-b[1], a[2]-b[2])


def mul(a, k):
    return (a[0]*k, a[1]*k, a[2]*k)


def dot(a, b):
    return a[0]*b[0]+a[1]*b[1]+a[2]*b[2]


def cross(a, b):
    return (a[1]*b[2]-b[1]*a[2], a[2]*b[0]-b[2]*a[0], a[0]*b[1]-b[0]*a[1])


def unit(v):
    return mul(v, 1 / hypot(*v))


class Solid:
    def __init__(self, row, sides):
        assert sides % 2 == 0 and sides >= 4
        kind, *values = row['shape'].split()
        v = tuple(map(float, values))
        self.com = vec(row['center'])
        self.offset = v[:3]
        self.box = kind == 'box'
        if self.box:
            self.edges = self.faces = [v[3:6], v[6:9], v[9:12]]
            self.half = v[12:15]
            return
        assert kind == 'taper'
        z = self.z = unit(v[3:6])
        self.h, self.r, self.s = v[6:]
        ref = (1, 0, 0) if abs(z[0]) < 0.7 else (0, 1, 0)
        x = self.x = unit(cross(z, ref))
        y = self.y = cross(z, x)
        step = self.step = 2*pi/sides

        def radial(angle):
            return add(mul(x, cos(angle)), mul(y, sin(angle)))

        self.faces = [z]
        self.edges = []
        slope = (self.r-self.s)/(2*self.h)
        for i in range(sides):
            mid = radial((i+0.5)*step)
            self.faces.append(add(mid, mul(z, slope*cos(step/2))))
            if i < sides//2:
                self.edges.append(cross(z, mid))
            if i == 0 or slope:
                self.edges.append(sub(z, mul(radial(i*step), slope)))

    def project(self, n, exact=False):
        """Signed extrema relative to the center. Even N pairs opposite corners."""
        if self.box:
            x, y, z = self.edges
            a, b, c = self.half
            d = a*abs(dot(x, n))+b*abs(dot(y, n))+c*abs(dot(z, n))
            return -d, d
        x, y = dot(self.x, n), dot(self.y, n)
        radius = hypot(x, y)
        if not exact:
            radius *= cos(remainder(atan2(y, x), self.step))
        h = self.h*dot(self.z, n)
        a, b = radius*self.r, radius*self.s
        return min(-h-a, h-b), max(-h+a, h+b)


def bounds(row_a, row_b, sides=64):
    """Return signed SAT depth of the inner hulls and a full-solid plane bound.

    A positive lower value certifies overlap. A negative upper value certifies
    separation, with at least its magnitude of *projected* clearance.
    """
    a, b = Solid(row_a, sides), Solid(row_b, sides)
    delta = add(sub(b.com, a.com), sub(b.offset, a.offset))
    directions = chain(a.faces, b.faces, (cross(i, j) for i in a.edges for j in b.edges))
    best = float('inf')
    for axis in directions:
        length = hypot(*axis)
        if length == 0:
            continue
        n = mul(axis, 1/length)
        x, y = a.project(n)
        u, v = b.project(n)
        d = dot(delta, n)
        if y-u-d < best:
            best, normal = y-u-d, n
        if v-x+d < best:
            best, normal = v-x+d, mul(n, -1)
    # Refine only the upper bound. A tangency to a circular generator
    # can lie between two polygon facets. Any tested direction is a
    # valid separating translation, independent of search convergence.
    def depth(n):
        return a.project(n, True)[1] - b.project(n, True)[0] - dot(delta, n)

    upper = depth(normal)
    step = 2*pi/sides
    for _ in range(100):
        if step < 1e-12:
            break
        old = upper
        ref = (1, 0, 0) if abs(normal[0]) < 0.7 else (0, 1, 0)
        x = unit(cross(normal, ref))
        tangent = [x, cross(normal, x)]
        for p in (a, b):
            if not p.box and p.r == p.s and abs(dot(p.z, normal)) < step*2:
                tangent.append(unit(cross(normal, p.z)))
                n = unit(sub(normal, mul(p.z, dot(p.z, normal))))
                value = depth(n)
                if value < upper:
                    upper, normal = value, n
        for axis in tangent:
            for h in [step, -step]:
                n = unit(add(normal, mul(axis, h)))
                value = depth(n)
                if value < upper:
                    upper, normal = value, n
        if upper == old:
            step *= 0.5
    # For disjoint polytopes these finite SAT axes suffice to establish
    # separation, but need not maximize the separating distance. Only a
    # positive inner depth is a lower bound on translation to separate.
    if best > 0:
        assert best <= upper+1e-11
    return best, upper, normal
