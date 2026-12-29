"""Independent finite cylinder witnesses against the public terrain height API."""
from math import atan2, cos, sin, tau, degrees
import subprocess

from motion import add, sub, norm, unit, dot, mul, cross

Z = (0, 0, 1)
R = 1737400.
H = 1.700000047683716 / 2
B = .625


class Terrain:
    def __init__(self, reader, folder, origin):
        self.origin = origin
        self.omega = -float(subprocess.check_output([reader, folder, 'omega']))
        self.pipe = subprocess.Popen([reader, folder, 'query'], text=True,
                                     stdin=subprocess.PIPE, stdout=subprocess.PIPE)

    def gaps(self, t, points):
        result = []
        for i in range(0, len(points), 128):
            lines = ['0 {} {} {} {}\n'.format(t, *sub(p, self.origin))
                     for p in points[i:i+128]]
            self.pipe.stdin.writelines(lines)
            self.pipe.stdin.flush()
            result.extend(float(self.pipe.stdout.readline()) for _ in lines)
        return result

    def gap(self, t, p):
        return self.gaps(t, [p])[0]

    def close(self):
        self.pipe.stdin.close()
        assert self.pipe.wait() == 0
        self.pipe.stdout.close()


def patch(field, t, com):
    up = unit(com)
    ground = sub(com, mul(up, field.gap(t, com)))
    east = unit(cross(up, Z))
    dirs = [east, cross(up, east)]
    pts = [add(ground, mul(d, s)) for d in dirs for s in (-1, 1)]
    heights = [norm(p)-R-gap for p, gap in zip(pts, field.gaps(t, pts))]
    n = up
    for d, lo, hi in zip(dirs, heights[::2], heights[1::2]):
        n = sub(n, mul(d, (hi-lo)/2))
    return ground, unit(n)


def closest(offset, center, axis):
    v = sub(offset, center)
    h = dot(v, axis)
    arm = sub(v, mul(axis, h))
    return add(add(center, mul(axis, max(-H, min(H, h)))), mul(arm, B/max(B, norm(arm))))


def gradient(field, t, p, step=.001):
    pts = [add(p, mul(a, k)) for a in [(1,0,0), (0,1,0), Z] for k in (-step, step)]
    gaps = field.gaps(t, pts)
    return tuple((b-a)/(2*step) for a, b in zip(gaps[::2], gaps[1::2]))


def measure(field, t, com, center, axis, dense=256):
    g, n = patch(field, t, com)
    offset = sub(g, mul(n, R))
    foot = closest(offset, center, axis)
    gap = norm(sub(foot, offset))-R
    u = unit(cross(axis, Z))
    v = cross(axis, u)
    base = sub(center, mul(axis, H))

    def ring(a, r=B):
        return add(base, add(mul(u, r*cos(a)), mul(v, r*sin(a))))

    # Interior rings and an extra strip right next to the lip.
    sites = [(0., 0.)] + [(tau*i/dense, r*B) for r in (.25,.5,.75,.95,.999,1.)
                          for i in range(dense)]
    values = field.gaps(t, [ring(a,r) for a,r in sites])
    best = min(zip(values, sites))
    value, (angle, rad) = best
    width = tau/dense
    for _ in range(6):
        candidates = [angle + width*i/4 for i in range(-4, 5)]
        value, angle = min(zip(field.gaps(t, [ring(a,rad) for a in candidates]), candidates))
        width /= 4
    q = ring(angle, rad)
    # Move 20 um inside both the face and side. A negative value proves
    # actual interior occupation at a finite witness, even without a minimum.
    inset = add(ring(angle, max(0, rad-.00002)), mul(axis, .00002))
    foot_gap, inside = field.gaps(t, [foot, inset])
    sphere = norm(sub(q, offset))-R
    plane = dot(sub(q,g), n)
    linear = dot(sub(q,g), gradient(field,t,g))
    grad = gradient(field,t,q)
    normal = unit(grad)
    distance = value
    for _ in range(3):
        distance += field.gap(t, sub(q,mul(normal,distance))) / norm(grad)
    assert abs(field.gap(t, sub(q,mul(normal,distance)))) < 1e-8
    slope = degrees(atan2(norm(cross(n, unit(g))), dot(n, unit(g))))
    return dict(patch=gap, radial=value, radius=rad, angle=degrees(angle), inset=inside,
                radial_at_foot=foot_gap, foot_distance=norm(sub(q, foot)),
                local_normal=distance, slope_deg=slope, feature=sphere-gap,
                curvature=plane-sphere, stencil=linear-plane, relief=value-linear), q, foot


def envelope(field, t, c, axis, length, bottom, top, tank):
    """Conditional lower bound on the entire surface at release, including both caps."""
    u = unit(cross(axis, Z))
    v = cross(axis, u)
    worst, floor, calls = 10., 10., 0
    # Surface coordinates are meridian distance and azimuth. The side has
    # a finer first strip where it meets the large lower face.
    base = sub(c, mul(axis, length/2))
    tip = add(c, mul(axis, length/2))
    bands = [(base, 0, base, bottom, 128 if tank else 8, 2048 if tank else 64),
             (tip, 0, tip, top, 8, 64)]
    if tank:
        for lo, hi, count, angles in [(0,.005,1,2048),(.005,.05,3,512),(.05,length,32,128)]:
            bands.append((add(base,mul(axis,lo)),bottom,add(base,mul(axis,hi)),top,count,angles))
    else:
        bands.append((base,bottom,tip,top,16,64))
    for x, a, y, b, count, angles in bands:
        ds2 = (norm(sub(x,y))**2+(b-a)**2)/count**2
        r = max(a,b)
        err = (16*ds2 + (16*r*r+64*r)*(tau/angles)**2)/8 + 1e-6
        rays = [add(mul(u,cos(tau*i/angles)),mul(v,sin(tau*i/angles))) for i in range(angles)]
        for i in range(count+1):
            p = add(x, mul(sub(y,x),i/count))
            rho = a+(b-a)*i/count
            pts = [add(p,mul(ray,rho)) for ray in rays] if rho else [p]
            gaps = field.gaps(t,pts)
            calls += len(gaps)
            worst = min(worst,min(gaps))
            floor = min(floor,min(gaps)-err)
    assert floor > 0, (worst,floor)
    return calls, worst, floor


def sparse(field, t, center, axis, reference):
    base = sub(center, mul(axis,H))
    u = unit(cross(axis, Z))
    v = cross(axis, u)
    angles = [tau*i/2048 for i in range(2048)]
    gaps = field.gaps(t, [add(base,add(mul(u,B*cos(a)),mul(v,B*sin(a)))) for a in angles])
    result = []
    for count in [4,8,16]:
        stride = len(gaps)//count
        found = [min(gaps[offset::stride]) for offset in range(stride)]
        errors = sorted(g-reference for g in found)
        assert errors[0] >= -1e-8, errors[0]
        result.append(dict(queries=count, phases=stride, best_mm=errors[0]*1000,
                           worst_mm=errors[-1]*1000, zero_mm=1000*(found[0]-reference),
                           false_clear=sum(g >= 0 > reference for g in found),
                           false_within=sum(g >= -.00018 > reference for g in found)))
    return result
