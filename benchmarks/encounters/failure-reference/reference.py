"""Independent free-member ODE. All planar translations and spins are live."""
from math import exp, sqrt

# Members 0,1 form the bottom row. 2,3 form the top row.
CENTRES = [(0., 0.), (1., 0.), (0., 1.), (1., 1.)]
# parent, child, socket arm from parent (negative from child)
EDGES = [(0, 1, .5, 0.), (0, 2, 0., .5), (2, 3, .5, 0.), (1, 3, 0., .5)]
END = .125
# q, v, plastic strain vector on #2, overload on #2, striker x and v,
# damping, plastic work, internal work, decay-adjusted cost and integral of J
P = 24
D, X, V, HEAT, PLASTIC, WORK, SPENT, DISPLACEMENT = range(27, 35)


def metric(x, y, r):
    return sqrt(x*x+y*y+.25*r*r)


def socket(s, start, edge):
    a, b, x, y = edge
    i, j = start+3*a, start+3*b
    spin = s[i+2]+s[j+2]
    return s[j]-s[i]+y*spin, s[j+1]-s[i+1]-x*spin, s[j+2]-s[i+2]


class Case:
    def __init__(self, hit, payload, k, impulse, speed):
        self.hit = hit
        self.m = [1., 1., 1., 1.+payload]
        self.mass = sum(self.m)
        self.c = (2.+payload)/self.mass
        self.inertia = sum(m*(1/6+(x-self.c)**2+(y-self.c)**2)
                           for (x, y), m in zip(CENTRES, self.m))
        self.arm = -.2 if hit else .2
        self.y = CENTRES[hit][1]+self.arm
        self.lever = self.c-self.y
        self.bulk = 1/self.mass + self.lever**2/self.inertia
        self.k, self.j, self.speed = k, impulse, speed
        self.credit = impulse*speed-.5*impulse**2*(4+self.bulk)

    def rhs(self, t, s, pulse):
        d = s[12:24]+[0.]*23
        for n, edge in enumerate(EDGES):
            a, b, x, y = edge
            dx, dy, r = socket(s, 0, edge)
            u, v, w = socket(s, 12, edge)
            if n == 1:
                dx -= s[P]
                dy -= s[P+1]
                r -= s[P+2]
                # Vertical fitting. Axial, transverse, bending weights 1, 3, 4.
                ratio = sqrt(3*(100*dx)**2+(100*dy)**2+4*(20*r)**2)
                if ratio > 1:
                    rate = (ratio-1)/(.045*ratio)
                    d[P:P+3] = [rate*dx, rate*dy, rate*r]
                    d[D] = (ratio-1)**2/.35
                    d[PLASTIC] = rate*(1000*(dx*dx+dy*dy)+100*r*r)
            fx, fy, mz = 1000*dx+1.5*u, 1000*dy+1.5*v, 100*r+.15*w
            d[HEAT] += 1.5*(u*u+v*v)+.15*w*w
            arm = x*fy-y*fx
            i, j = 12+3*a, 12+3*b
            d[i] += fx
            d[i+1] += fy
            d[i+2] += mz+arm
            d[j] -= fx
            d[j+1] -= fy
            d[j+2] += arm-mz
        b = 3*self.hit
        if pulse:
            # Bulk is already delivered. Apply equivalent inertia loads on all
            # members to keep only the vibration forced by the local wrench.
            f = self.j/.025*exp(-t/.025)
            speed = s[12+b]-self.arm*s[14+b]
            assert s[SPENT] < self.credit, 'pulse work cap is outside this independent comparison'
            d[WORK] = f*speed
            d[SPENT] = max(0., d[WORK])*exp(t/.025)
            alpha = f*self.lever/self.inertia
            for i, ((x, y), m) in enumerate(zip(CENTRES, self.m)):
                d[12+3*i] -= m*(f/self.mass-alpha*(y-self.c))
                d[13+3*i] -= m*alpha*(x-self.c)
                d[14+3*i] -= m/6*alpha
            d[DISPLACEMENT] = self.j
        else:
            f = self.k*max(0., s[X]-s[b]+self.arm*s[b+2])
            d[X], d[V] = s[V], -4*f
            d[DISPLACEMENT] = .25*(self.speed-s[V])
        d[12+b] += f
        d[14+b] -= self.arm*f
        for i, m in enumerate(self.m):
            d[12+3*i] /= m
            d[13+3*i] /= m
            d[14+3*i] *= 6/m
        return d

    def solve(self, h, pulse=False, calibrate=False):
        """Explicit midpoint with continuous flow, no projected solve or cut."""
        s = [0.]*35
        s[V] = self.speed-4*self.j if pulse else self.speed
        b = 3*self.hit
        for i in range(round(END/h)):
            t = i*h
            k1 = self.rhs(t, s, pulse)
            mid = [a+.5*h*b for a, b in zip(s, k1)]
            k2 = self.rhs(t+.5*h, mid, pulse)
            s = [a+h*b for a, b in zip(s, k2)]
            depth = s[X]-s[b]+self.arm*s[b+2] if not pulse else 0.
            if calibrate:
                if depth <= 0:
                    yield .25*(self.speed-s[V])
                    return
            else:
                yield (i+1)*h, s, max(depth, 0.)*self.k
                if metric(*socket(s, 0, EDGES[0])) >= .020 or s[D] >= 1.:
                    return


# Deliberately selected near both thresholds. The light elastic and the
# higher-impulse fracture cases bracket these exploratory counterexamples.
FIXTURES = [
    ("elastic", 0, 0, .2),
    ("latch", 0, 0, .85),
    ("seam", 0, 0, 1.125),
    ("hard", 0, 0, 1.7),
    ("moved", 2, 0, 1.7),
    ("payload", 2, 2, 1.7),
]


def calibrate(path):
    """Shoot for a specified final impulse without using any game samples."""
    with path.open("w") as out:
        print("shot,hit,payload_kg,k_N_m,impulse_Ns,speed_m_s", file=out)
        for name, hit, payload, j in FIXTURES:
            for label, k in [("short", 1000000), ("long", 6000)]:
                v = 2.62*j
                for _ in range(6):
                    c = Case(hit, payload, k, j, v)
                    observed = next(c.solve(2.5e-6, calibrate=True))
                    if abs(observed-j) < 1e-11:
                        break
                    v *= j/observed
                assert abs(observed-j) < 1e-11
                print(f"{name}-{label},{hit},{payload},{k},{j},{v}", file=out)


def shots(path):
    for line in path.read_text().splitlines()[1:]:
        name, hit, *values = line.split(",")
        yield name, Case(int(hit), *map(float, values))


def observations(case, hz, pulse):
    """Reduce actual free-member state. No game data is read here."""
    b = 3*case.hit
    for t, s, f in case.solve(1/hz, pulse):
        px = py = angular = kinetic = elastic = 0.
        for i, ((x, y), m) in enumerate(zip(CENTRES, case.m)):
            u, v, w = s[12+3*i:15+3*i]
            px += m*u
            py += m*v
            angular += m*(x*v-y*u+w/6)
            kinetic += .5*m*(u*u+v*v+w*w/6)
        j = .25*(case.speed-s[V])
        # Pulse members carry only internal velocities. The two free bulk
        # modes received the full impulse once at t = 0.
        if pulse:
            px += j
            angular -= case.y*j
        else:
            kinetic -= .5*j*j*case.bulk
        row = dict(step=round(t*hz), load=case.j/.025*exp(-t/.025) if pulse else f,
                   gap=0. if pulse else s[b]-case.arm*s[b+2]-s[X],
                   j=j, integral=s[DISPLACEMENT])
        for i, edge in enumerate(EDGES, 1):
            x, y, r = socket(s, 0, edge)
            if i == 1:
                travel = metric(x, y, r)
            if i == 2:
                x -= s[P]
                y -= s[P+1]
                r -= s[P+2]
                ratio = sqrt(3*(100*x)**2+(100*y)**2+4*(20*r)**2)
            row[f"f{i}x"], row[f"f{i}y"], row[f"m{i}"] = 1000*x, 1000*y, 100*r
            elastic += 500*(x*x+y*y)+50*r*r
        rest = metric(*s[P:P+3])
        remain = (case.credit-s[SPENT])*exp(-t/.025) if pulse else 0.
        row.update(travel=travel, set=rest, ratio=ratio, overload=s[D],
                   jammed=rest >= .004, broken=travel >= .02, vibration=kinetic, elastic=elastic,
                   plastic=s[PLASTIC], damping=s[HEAT], work=s[WORK],
                   loss=case.credit-remain-s[WORK] if pulse else 0., remaining=remain,
                   internal_p=sqrt((px-j)**2+py*py), internal_l=abs(angular+case.y*j))
        yield row
