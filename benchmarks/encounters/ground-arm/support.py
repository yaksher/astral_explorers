"""Replay a single rigid projected point and verify a weaker six-load certificate."""
import math

from field import (J, M, MU, R, a, add, anchor, b, basis, cross, dot, gap, magnitude, mul, n0,
                   normal, o, radial, rec, s, shift, sub, unit, vec, velocity, wall)


def solve(columns, rhs):
    """Small dense system with partial pivoting. Reject rank deficiency."""
    n = len(rhs)
    rows = [list(row) + [y] for row, y in zip(zip(*columns), rhs)]
    for i in range(n):
        pivot = max(range(i, n), key=lambda j: abs(rows[j][i]))
        rows[i], rows[pivot] = rows[pivot], rows[i]
        divisor = rows[i][i]
        assert abs(divisor) > 1e-8
        rows[i] = [x/divisor for x in rows[i]]
        for j in range(n):
            if j != i:
                f = rows[j][i]
                rows[j] = [x-f*y for x,y in zip(rows[j], rows[i])]
    return tuple(r[-1] for r in rows)


def product(cols, x):
    return tuple(sum(c*u for c, u in zip(row, x)) for row in zip(*cols))


def tensor(x, inverse=False):
    axes = basis(a)
    inertia = [vec(a[k]) for k in ('ix','iy','iz')]
    z = tuple(dot(x, axis) for axis in axes)
    return product(axes, (solve if inverse else product)(inertia, z))


def replay():
    """Shape::visit uses the translated sphere at the projected position."""
    origin = mul(n0, R+float(rec['height']))
    assert abs(magnitude(add(origin, anchor))-R-float(rec['gap'])) < 1e-7
    n = unit(add(add(origin, shift), anchor))
    inv = 1/float(a['mass'])

    def compliance(direction):
        axis = cross(anchor, direction)
        return dot(axis, tensor(axis, True))

    turn = compliance(n)
    trace = sum(compliance(u) for u in basis(a))
    mass_n = 1/(inv+turn)
    mass_t = 1/(inv+trace-turn)
    push, shear = 0., (0.,0.,0.)

    def at():
        load = add(mul(n, push), shear)
        spin = tensor(cross(anchor, load), True)
        return add(velocity(anchor), add(mul(load,inv), cross(spin,anchor)))

    for _ in range(24):
        push = max(0., push-dot(n, at())*mass_n)
        slip = sub(at(), mul(n,dot(n,at())))
        shear = sub(shear, mul(slip,mass_t))
        if magnitude(shear) > MU*push:
            shear = mul(unit(shear), MU*push)
    load = add(mul(n,push), shear)
    assert magnitude(sub(load, J)) < 1e-5
    assert magnitude(sub(at(), velocity(anchor, True))) < 1e-8
    return dict(normal=n, push_Ns=push, shear_Ns=shear, grip_used=magnitude(shear)/push,
                incoming_m_s=velocity(anchor), outgoing_m_s=at(), final_normal_m_s=dot(n,at()))


# These slots came from a positive-basis search, outside the verification.
# Specify axial location in metres, azimuth bracket and slip-plane direction
# index in 7.5 degree steps. Recompute each root and weight independently.
COMMON = ((.2,.19,.27,7), (.2,2.87,2.95,14), (3.,2.41,2.50,20), (5.,.91,1.,47))


def features(projected, full):
    if projected:
        extra = ((.4,1.7,1.80,13), (.4,1.32,1.41,12))
    elif full:
        extra = ((.3,1.7,1.80,13), (.4,1.32,1.41,12))
    else:
        extra = ((.5,1.7,1.80,12), (.3,1.32,1.41,11))
    return COMMON + extra


def intersect(h, lo, hi, full, origin):
    first = gap(wall(h, lo), full, origin)
    assert first * gap(wall(h, hi), full, origin) < 0
    for _ in range(32):
        mid = (lo+hi)/2
        if gap(wall(h, mid), full, origin) * first > 0:
            lo = mid
        else:
            hi = mid
    phi = (lo+hi)/2
    r = wall(h, phi)
    assert abs(gap(r, full, origin)) < 1e-7
    return phi, r


def patch(projected, full):
    """Construct positive loads with incoming and midpoint dissipation only."""
    origin = vec(b['center']) if projected else o
    cols, sites = [], []
    for h, lo, hi, j in features(projected, full):
        phi, r = intersect(h, lo, hi, full, origin)
        n = normal(r, full, origin)
        slope = normal(r, full, origin, .001)
        x = unit(cross(n, s.z))
        y = cross(n, x)
        angle = math.pi*j/24
        d = add(n, mul(add(mul(x, math.cos(angle)), mul(y, math.sin(angle))), .4))
        start, end = velocity(r), velocity(r, True)
        mid = mul(add(start, end), .5)
        assert dot(radial(phi), d) < 0 and dot(d, mid) < 0
        for axis in (n, slope):
            load = dot(d,axis)
            friction = sub(d, mul(axis,load))
            assert dot(axis, radial(phi)) < 0 and dot(axis,start) < 0
            assert magnitude(friction) < MU*load
            assert dot(friction, start) < 0 and dot(friction, mid) < 0
            assert dot(axis, mid) < 0
        cols.append(d + cross(r, d))
        sites.append(dict(h_m=h, phi_rad=phi, arm_m=r, direction_index=j, normal=n,
                          vn_in=dot(start,n), vn_out=dot(end,n),
                          slope_in=dot(start,slope), slope_out=dot(end,slope),
                          slope_grip=magnitude(cross(d,slope))/dot(d,slope)))
    weights = solve(cols, J+M)
    assert min(weights) > 0
    result = product(cols, weights)
    assert magnitude(sub(result[:3], J)) < 1e-6 and magnitude(sub(result[3:], M)) < 1e-5
    for site, load, col in zip(sites, weights, cols):
        r = site['arm_m']
        impulse = mul(col[:3], load)
        site.update(push_Ns=load, impulse_Ns=impulse,
                    work_J=.5*dot(impulse,add(velocity(r), velocity(r,True))))
    target = .5*dot(J, add(velocity(anchor), velocity(anchor, True)))
    assert abs(sum(p['work_J'] for p in sites)-target) < 1e-5
    return sites
