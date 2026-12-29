"""Conditional branch and bound on material cells. No reference or solver inputs."""
from dataclasses import dataclass
import heapq
from math import cos, hypot, isfinite, sin, sqrt, tau

BUDGETS = (20, 320, 5120, 81920)
WIDTH = 40e-6
FLOOR = 1e-6
HORIZON = .012


@dataclass(frozen=True)
class Frustum:
    key: int
    center: tuple
    axis: tuple
    right: tuple
    transverse: tuple
    height: float
    bottom: float
    top: float

    def section(self, band, u):
        if band == 0:
            return -self.height/2, self.bottom*u
        if band == 1:
            return self.height/2, self.top*u
        return self.height*(u-.5), (1-u)*self.bottom + u*self.top

    def point(self, z, r, a):
        x, y = r*cos(tau*a), r*sin(tau*a)
        return tuple(c + z*d + x*u + y*v for c, d, u, v in
                     zip(self.center, self.axis, self.right, self.transverse))


@dataclass(frozen=True)
class Domain:
    # Preconditions are supplied by the motion and terrain provider.
    speed: float
    edited: bool = False
    smooth: bool = True
    rigid: bool = True
    local: bool = True
    level: bool = False  # known affine plane, axes aligned, common translation
    acceleration: float = 7.  # bound on the material scalar gap second derivative


def first(a, b, x, y, curvature):
    """First possible nonpositive time for endpoint lower bounds x,y."""
    if x <= 0:
        return a
    c = curvature*(b-a)**2/2
    if y > 0 and (not c or min(x, y) > max(0., c-abs(x-y))**2/(4*c)):
        return float('inf')
    q = x-y+c
    s = 2*x/(q+sqrt(max(0., q*q-4*c*x)))
    return max(a, a+(b-a)*s-1e-9)  # round the prefix down


class StopSearch(Exception):
    pass


class Detector:
    def __init__(self, shapes, read, domain, cap, phase=0.):
        self.bodies = {s.key:s for s in shapes}
        self.shapes = sorted(self.bodies)
        self.read = read
        self.domain = domain
        self.cap = cap
        self.phase = phase
        self.queries = {}
        self.queue = []
        self.upper = (float('inf'), ())
        self.same_epoch = set()
        self.peak = self.discarded = self.children = 0
        self.split = [0, 0, 0]
        self.depth = 0

    def get(self, t, site):
        k = (t, site)
        if k not in self.queries:
            if len(self.queries) >= self.cap:
                raise StopSearch('budget')
            body, z, r, a = site
            value = self.read(t, self.bodies[body].point(z, r, a))
            if not isfinite(value):
                raise StopSearch('invalid')
            self.queries[k] = value
            if value < -FLOOR:
                if t < self.upper[0]:
                    self.same_epoch.clear()
                if t <= self.upper[0]:
                    self.same_epoch.add(site)
                    self.upper = min(self.upper, k)
                if not t:
                    raise StopSearch('initial-overlap')
        return self.queries[k]

    def sites(self, cell):
        body, band, u, v, p, q, a, b = cell
        f = self.bodies[body]
        if self.domain.level:
            # Known affine level support, all lower-cap points are tied.
            return [(body, -f.height/2, 0., 0.)], (0., 0.)
        z, r = f.section(band, u)
        w, s = f.section(band, v)
        sites = [(body, h, radius, (angle+self.phase)%1 if radius else 0.)
                 for h, radius in ((z,r),(w,s)) for angle in (p,q)]
        radius = max(r,s)
        mer = 16*((w-z)**2+(s-r)**2)/8
        az = (16*radius**2+64*radius)*(tau*(q-p))**2/8
        return sites, (mer, az)

    def evaluate(self, cell, level):
        a, b = cell[-2:]
        sites, (mer, az) = self.sites(cell)
        x = min(self.get(a, s) for s in sites)
        y = min(self.get(b, s) for s in sites)
        charge = mer+az+FLOOR
        k = self.domain.acceleration
        lo = first(a, b, x-charge, y-charge, k)
        self.children += 1
        self.depth = max(self.depth, level)
        if not isfinite(lo):
            self.discarded += 1
            return
        # A downward jump in the lower bound after subdivision is harmless,
        # but cannot invalidate the parent's previous exclusion.
        charges = (mer, az, k*(b-a)**2/8)
        choice = max(range(3), key=charges.__getitem__)
        heapq.heappush(self.queue, (lo, -charges[choice], cell, choice, level))
        self.peak = max(self.peak, len(self.queue))

    def tighten(self):
        # Probe the currently best actual material witness. The queue, never
        # this bisection, supplies the prefix. Another feature may arrive first.
        t, site = self.upper
        if not site:
            return
        a, b = 0., t
        while b-a > WIDTH/4:
            mid = (a+b)/2
            if self.get(mid, site) < -FLOOR:
                b = mid
            else:
                a = mid

    def result(self, status, why, lower):
        hi, site = self.upper
        label = ''
        if site:
            i, z, r, angle = site
            body = self.bodies[i]
            if z == -body.height/2:
                label = 'rim' if r == body.bottom else 'cap'
            elif z == body.height/2:
                label = 'top'
            else:
                label = 'side'
        return dict(status=status, reason=why, prefix_s=lower, witness_s=hi if site else '',
                    span_us=(hi-lower)*1e6 if site else '', body=site[0] if site else '',
                    feature=label, azimuth_deg=site[3]*360 if site else '',
                    radius_m=site[2] if site else '', ties_seen=len(self.same_epoch),
                    reads=len(self.queries), cells=self.children, excluded=self.discarded,
                    mer_splits=self.split[0], az_splits=self.split[1], time_splits=self.split[2],
                    depth=self.depth, heap_peak=self.peak, pending=len(self.queue))

    def search(self):
        d = self.domain
        if (not self.shapes or not d.local or not d.smooth or not d.rigid or d.edited
                or not 0 <= d.speed <= .53 or not 0 <= d.acceleration <= 7):
            return self.result('unresolved', 'unsupported', 0.)
        frontier = 0.
        try:
            # All roots must enter the ledger before claiming any prefix.
            for i in self.shapes:
                for band in range(1 if d.level else 3):
                    for j in range(1 if d.level else 4):
                        self.evaluate((i, band, 0., 1., j/4, (j+1)/4, 0., HORIZON), 0)
            tightened = float('inf')
            while self.queue:
                lo, cost, cell, choice, level = self.queue[0]
                frontier = max(frontier, lo)
                if self.upper[0] < tightened-WIDTH/4:
                    self.tighten()
                    tightened = self.upper[0]
                if frontier > 0 and self.upper[0]-frontier <= WIDTH:
                    assert 0 < frontier < self.upper[0]
                    return self.result('bracketed', 'width', frontier)
                if -cost < FLOOR/20 or level >= 64:
                    raise StopSearch('numerical-floor')
                heapq.heappop(self.queue)
                j = 2+choice*2
                mid = (cell[j]+cell[j+1])/2
                self.split[choice] += 1
                # Any exhaustion while splitting retains the parent frontier.
                for idx in (j+1, j):
                    other = cell[:idx]+(mid,)+cell[idx+1:]
                    self.evaluate(other, level+1)
            assert not self.upper[1]
            return self.result('clear', 'excluded', HORIZON)
        except StopSearch as stop:
            return self.result('unresolved', str(stop), frontier)
