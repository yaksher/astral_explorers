"""Cold, bounded search for rigid, parallel-axis frusta. No patch queries."""
import heapq
from math import hypot, isfinite, sqrt, tau

from footprint import Outside, dot, local, require

TIERS = (20, 320, 5120)
END = .012
EPS = 1e-6
GOAL = 40e-6
REACH = 2.5
PROBE = .05


def first(x, y, c):
    # Earliest possible fraction under the lower chord minus c*s*(1-s).
    if x <= 0:
        return 0.
    if y > 0 and (c <= 0 or min(x,y) > max(0.,c-abs(x-y))**2/(4*c)):
        return float('inf')
    q = x-y+c
    root = sqrt(max(0., q*q-4*c*x))
    return (q-root)/(2*c) if q < 0 else 2*x/(q+root)


def vec(a,b,k=1.):
    return tuple(x+k*y for x,y in zip(a,b))


def unit_frame(frame):
    return all(abs(dot(a,b)-(i==j)) < 1e-12
               for i,a in enumerate(frame) for j,b in enumerate(frame))


class Search:
    def __init__(self, bodies, read, origin, cap, phase=0., plane=None,
                 speed=.53, edited=False, rigid=True, local_moon=False):
        self.items = sorted(bodies,key=lambda f:f.key)
        self.bodies = {b.key:b for b in self.items}
        self.read, self.cap, self.phase = read,cap,phase
        self.origin, self.plane = origin,plane
        self.supported = (rigid and not edited and 0 <= speed <= .53
                          and (local_moon or plane is not None))
        self.cache, self.pending, self.sources = {}, [], []
        self.upper = (float('inf'), ())
        self.front = 0.
        self.source = self.probes = self.peak = self.skip = self.tested = self.pruned = 0
        self.splits = [0,0,0]
        self.bisects = self.axial = self.seed = 0
        self.height_error = None
        self.bound = None
        self.cell = None
        self.up = self.across = None

    def query(self,t,p):
        key = (t,p)
        if key not in self.cache:
            require(len(self.cache)+self.source < self.cap,'budget')
            v = self.read(t,p)
            require(isfinite(v),'invalid')
            self.cache[key] = v
        return self.cache[key]

    def prepare(self):
        require(self.supported and self.items and len(self.items)==len(self.bodies),'domain')
        b = self.items[0]
        frame = (b.axis,b.right,b.transverse)
        require(unit_frame(frame) and isfinite(self.phase),'basis')
        for f in self.items:
            require(all(isfinite(x) for x in (*f.center,f.height,f.bottom,f.top)) and
                    f.height>0 and f.bottom>0 and f.top>=0 and
                    (f.axis,f.right,f.transverse)==frame,'profile')
        if self.plane is not None:
            self.bound = self.plane
            require(0 <= self.bound.slope <= 1 and self.bound.curvature==0 and 0 <= self.bound.acceleration <= 2,'plane')
            return
        for f in self.items:
            for z,r in ((-.5*f.height,f.bottom),(.5*f.height,f.top)):
                d = vec(vec(f.center,f.axis,z),self.origin,-1)
                extent = hypot(dot(d,f.axis),hypot(dot(d,f.right),dot(d,f.transverse))+r)
                require(extent+.007 < REACH,'extent')
        require(self.cap>0,'budget')
        self.source = 1
        estimate,check,self.cell,self.sources = local(self.origin,REACH)
        require(estimate.slope<2 and estimate.curvature<.2,'slope')
        self.bound = estimate
        self.height_error = abs(check-self.query(0.,self.origin))
        require(self.height_error < EPS,'height-mismatch')
        diff = []
        for axis in frame:
            diff.append((self.query(0.,vec(self.origin,axis,PROBE))-
                         self.query(0.,vec(self.origin,axis,-PROBE)))/(2*PROBE))
        self.probes = len(self.cache)
        k = self.bound.curvature
        self.error = sqrt(3)*(k*PROBE/2+EPS/PROBE)
        # Lipschitz gradient across the entire rotating ball plus basis rotation.
        pad = self.error+k*REACH+self.bound.slope*4e-8
        self.up = diff[0]-pad
        self.across = hypot(*diff[1:])+pad
        self.gradient = tuple(sum(a*x[i] for a,x in zip(diff,frame)) for i in range(3))

    def disk(self,b):
        if self.plane is not None:
            # Synthetic source supplies the exact constant transverse derivative.
            self.up = 1.
            self.across = self.plane.slope
        require(self.up > abs(b.top-b.bottom)/b.height*self.across,'axial')
        self.axial += 1
        if self.plane is None:
            d = vec(b.point(-b.height/2,0.,0.),self.origin,-1)
            reach = hypot(*d)+b.bottom+.007
            lower = (self.query(0.,self.origin)+dot(self.gradient,d)
                     -self.across*b.bottom-.007*hypot(*self.gradient)
                     -self.error*reach-self.bound.curvature*reach**2/2-EPS)
            if lower>0:
                self.skip += 1
                return
        if self.across == 0.:
            self.push((b.key,0.,0.,0.,0.,0.,END))
        else:
            for j in range(4):
                self.push((b.key,0.,b.bottom,j/4,(j+1)/4,0.,END))

    def sample(self,t,s):
        i,r,v = s
        b = self.bodies[i]
        g = self.query(t,b.point(-b.height/2,r,v))
        if g < -EPS:
            self.upper = min(self.upper,(t,s))
            require(t>0,'initial-overlap')
        return g

    def push(self,cell):
        i,l,r,p,q,a,b = cell
        k = self.bound.curvature
        mer = k*(r-l)**2/8
        ang = (k*r*r+self.across*r)*(tau*(q-p))**2/8
        width = mer+ang+EPS
        c = self.bound.acceleration*(b-a)**2/2
        possible = float('inf')
        witness = (float('inf'),())
        for u in (l,r):
            for v in (p,q):
                s = (i,u,(v+self.phase)%1 if u else 0.)
                x,y = self.sample(a,s),self.sample(b,s)
                possible = min(possible,first(x-width,y-width,c))
                if x < -EPS or y < -EPS:
                    witness = min(witness,(first(x-EPS,y-EPS,c),s))
        self.tested += 1
        if not isfinite(possible):
            self.pruned += 1
            return
        lo = max(a,a+possible*(b-a)-1e-9)
        charges = (mer,ang,max(0.,c)/4)
        split = max(range(3),key=charges.__getitem__)
        heapq.heappush(self.pending,(lo,-charges[split],cell,split,witness))
        self.peak = max(self.peak,len(self.pending))

    def tighten(self,site,a,b):
        # Fixed-site bisection supplies only an upper bound, never a prefix.
        while b-a > GOAL/8:
            mid = (a+b)/2
            self.bisects += 1
            if self.sample(mid,site)<-EPS:
                b = mid
            else:
                a = mid

    def run(self):
        try:
            self.prepare()
            for f in self.items:
                self.disk(f)
            self.seed = len(self.cache)+self.source
            while self.pending:
                lo,neg,cell,split,(frac,site) = self.pending[0]
                self.front = max(self.front,lo)
                a,b = cell[-2:]
                if site and a+frac*(b-a) < self.upper[0]-GOAL/4:
                    self.tighten(site,a,b)
                if self.front>0 and self.upper[0]-self.front <= GOAL:
                    assert self.front < self.upper[0]
                    return self.report('bracketed','width')
                require(-neg > EPS/20,'numerical-floor')
                heapq.heappop(self.pending)
                j = 1+2*split
                mid = (cell[j]+cell[j+1])/2
                self.splits[split] += 1
                for i in (j+1,j):
                    self.push(cell[:i]+(mid,)+cell[i+1:])
            assert not self.upper[1]
            self.front = END
            return self.report('clear','excluded')
        except Outside as error:
            return self.report('unresolved',str(error))

    def report(self,status,reason):
        t,s = self.upper
        return dict(status=status,reason=reason,prefix_s=self.front,
                    upper_s=t if s else '',span_us=(t-self.front)*1e6 if s else '',
                    solid=s[0] if s else '',radius_m=s[1] if s else '',
                    azimuth_deg=s[2]*360 if s else '',reads=len(self.cache),
                    precomputes=self.source,total=len(self.cache)+self.source,seed=self.seed,
                    axial=self.axial,disk_clear=self.skip,cells=self.tested,excluded=self.pruned,
                    radial=self.splits[0],angular=self.splits[1],temporal=self.splits[2],
                    bisections=self.bisects,pending=len(self.pending),peak_cells=self.peak)
