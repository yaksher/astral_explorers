"""Independent evaluation of accepted arcs. No contact search or response calls."""
from math import cos, sin, hypot
import re


def add(p, q):
    return tuple(a+b for a, b in zip(p, q))


def sub(p, q):
    return tuple(a-b for a, b in zip(p, q))


def mul(p, k):
    return tuple(a*k for a in p)


def dot(p, q):
    return sum(a*b for a, b in zip(p, q))


def norm(p):
    return hypot(*p)


def unit(p):
    return mul(p, 1/norm(p))


def cross(p, q):
    x, y, z = p
    u, v, w = q
    return y*w-z*v, z*u-x*w, x*v-y*u


def world(cols, v):
    return tuple(dot(row, v) for row in zip(*cols))


def vec(row, key=''):
    return tuple(float(row[key+k]) for k in 'xyz')


def carry(p, angle):
    x, y, z = p
    return x*cos(angle)-y*sin(angle), y*cos(angle)+x*sin(angle), z


def parse(file):
    arcs, parked = [], []
    current = None
    for line in file.read_text().splitlines():
        if not line.startswith('@'):
            continue
        a = line.split('[')[0].split()
        vs = [tuple(map(float, m)) for m in
              re.findall(r'Vec3 \{ x: ([^,]+), y: ([^,]+), z: ([^ ]+) \}', line)]
        if a[0] == '@arc':
            assert current is None and a[4] == '0' and len(vs) == 11
            current = Arc(*map(float, a[1:4]), vs)
        elif a[0] == '@flex':
            assert len(vs) == 7
            current.flex[int(a[3])].append((float(a[1]), float(a[2]), vs))
        elif a[0] == '@end':
            assert float(a[1]) == current.end-current.start
            current.check()
            arcs.append(current)
            current = None
        elif a[0] == '@park':
            assert a[3] == 'false' and current is None and len(vs) == 5
            parked.append((float(a[1]), float(a[2]), vs))
        else:
            raise ValueError(line)
    assert current is None
    return arcs, parked


def advance(state, h, ode):
    def shifted(grad, dt):
        return [add(x, mul(dx, dt)) for x, dx in zip(state, grad)]
    a = ode(state)
    b = ode(shifted(a, h/2))
    c = ode(shifted(b, h/2))
    d = ode(shifted(c, h))
    return shifted([add(add(w, z), mul(add(x, y), 2)) for w, x, y, z in zip(a, b, c, d)], h/6)


def deflect(piece, dt):
    _, x, r, v, w, a, b = piece
    return [add(p, mul(add(q, mul(s, dt/2)), dt)) for p, q, s in [(x, v, a), (r, w, b)]]


class Arc:
    def __init__(self, start, end, mu, vs):
        self.start, self.end, self.mu = start, end, mu
        r, v, x, y, self.center, torque, self.r_end, self.L, *self.inv = vs
        assert norm(torque) == 0 and mu == 4902800118000
        self.state = [r, v, x, y, cross(x, y)]
        self.flex = [[], []]

    def check(self):
        for member in self.flex:
            t = 0
            prev = None
            for s, h, piece in member:
                assert s == t and h > 0
                if prev:
                    for a, b in zip(prev, piece[1:3]):
                        assert norm(sub(a, b)) < 1e-13
                prev = deflect(piece, h)
                t += h
            assert abs(t-(self.end-self.start)) < 1e-14

    def ode(self, state):
        r, v, *basis = state
        spin = world(basis, world(self.inv, [dot(e, self.L) for e in basis]))
        return [v, mul(r, -self.mu/norm(r)**3)] + [cross(spin, e) for e in basis]

    def pose(self, t, n=1):
        assert self.start <= t <= self.end
        dt = t-self.start
        state = self.state
        for _ in range(n):
            state = advance(state, dt/n, self.ode)
        r, _, *basis = state
        s, h, piece = next(item for item in self.flex[1] if dt <= sum(item[:2])+1e-15)
        delta, bend = deflect(piece, dt-s)
        # Dry tank geometric center coincides with its structural node.
        center = add(r, world(basis, add(sub(piece[0], self.center), delta)))
        # Cayley transform of the member rotation on the cylinder axis.
        y = (0, 1, 0)
        w = mul(bend, .5)
        axis = mul(add(add(mul(y, 1-dot(w, w)), mul(w, 2*w[1])), mul(cross(w, y), 2)),
                   1/(1+dot(w, w)))
        return r, center, world(basis, axis)
