"""Integer-nanosecond fronts for spatial cells on strictly monotone gaps."""
from heapq import heappop, heappush

from directed import ONE, Open, TAU, need, rat
from model import END, NS

TIERS = (20,320,5120)
GOAL = 1000


class Count:
    def __init__(self,limit):
        self.limit = limit
        self.source = self.probe = self.material = 0

    def total(self):
        return self.source+self.probe+self.material

    def take(self,kind):
        need(self.total()<self.limit,'budget')
        setattr(self,kind,getattr(self,kind)+1)


def front(t,lower):
    # Strictly descending with closing speed 0.35 to 1 m/s.
    return max(0,t+(lower*NS//ONE if lower>0 else lower*20*NS//(7*ONE))-1)


class Search:
    def __init__(self,model,budget):
        self.m = model
        self.count = Count(budget)
        self.q,self.values = [],{}
        self.upper = (END+1,())
        self.lo = self.peak = self.cells = self.radial = self.angular = self.bisects = 0

    def get(self,t,site):
        key = (t,site)
        if key not in self.values:
            v = self.m.gap(t,site,self.count)
            self.values[key] = v
            if v.h<0:
                self.upper = min(self.upper,(t,site))
                need(t>0,'initial-overlap')
        return self.values[key]

    def tighten(self,t,site,value):
        # Only the observed sign supplies a witness.
        if value.h>=0:
            t = min(END,t+700)
            if self.get(t,site).h>=0:
                return
        a,b = front(t,self.get(t,site).l),t
        while b-a>80:
            mid = (a+b)//2
            self.bisects += 1
            if self.get(mid,site).h<0:
                b = mid
            else:
                a = mid

    def visit(self,cell):
        key,l,r,p,q = cell
        m = self.m
        t = 0 if m.increasing else (END if not self.upper[1] else max(0,self.upper[0]-990))
        sites = sorted({(key,x,(y+m.phase)%1 if x else 0.) for x in (l,r) for y in (p,q)})
        sample,site = min(((self.get(t,s),s) for s in sites),key=lambda z:(z[0].h,z[1]))
        if not m.increasing and sample.h*10**9 < 150*ONE and t>0 and self.upper[0]>=t:
            self.tighten(t,site,sample)
        b = m.shapes[key].radius
        dr = b*rat(*(r-l).as_integer_ratio())
        outer = b*rat(*r.as_integer_ratio())
        da = TAU*rat(*(q-p).as_integer_ratio())
        radial = (m.k*dr.sq()/8).h
        angle = ((m.k*outer.sq()+m.across*outer)*da.sq()/8).h
        low = min(self.values[t,s].l for s in sites)-radial-angle
        self.cells += 1
        if low>0 and (m.increasing or t==END):
            return
        earliest = 0 if m.increasing else front(t,low)
        heappush(self.q,(earliest,-max(radial,angle),cell,radial>=angle,t))
        self.peak = max(self.peak,len(self.q))

    def run(self):
        try:
            self.m.setup(self.count)
            for s in self.m.shapes:
                for j in range(4):
                    self.visit((s.key,0.,1.,j/4,(j+1)/4))
            while self.q:
                t,charge,cell,radial,epoch = self.q[0]
                self.lo = max(self.lo,t)
                if self.upper[1] and self.lo and self.upper[0]-self.lo<=GOAL:
                    need(self.lo<self.upper[0],'inconsistent')
                    return self.report('bracket','width')
                # A zero spatial charge may still use a stale time from before
                # the first bisection. Refresh only at a strictly earlier target.
                if -charge*10**12<=ONE:
                    need(self.upper[1] and epoch>max(0,self.upper[0]-990),'floor')
                    heappop(self.q)
                    self.visit(cell)
                    continue
                heappop(self.q)
                self.radial += int(radial)
                self.angular += int(not radial)
                i = 1 if radial else 3
                mid = (cell[i]+cell[i+1])/2
                need(cell[i]<mid<cell[i+1] and cell[i+1]-cell[i]>=2**-40,'depth')
                for j in (i+1,i):
                    self.visit(cell[:j]+(mid,)+cell[j+1:])
            need(not self.upper[1],'inconsistent')
            self.lo = END
            return self.report('clear','excluded')
        except Open as err:
            return self.report('open',str(err))

    def report(self,status,reason):
        t,site = self.upper
        c = self.count
        v = self.values.get(self.upper)
        return dict(status=status,reason=reason,prefix_ns=self.lo,upper_ns=t if site else '',
                    span_ns=t-self.lo if site else '',solid=site[0] if site else '',
                    radius_fraction=site[1] if site else '',degrees=site[2]*360 if site else '',
                    lo_nm=v.l*NS/ONE if v else '',hi_nm=v.h*NS/ONE if v else '',
                    total=c.total(),source=c.source,probe=c.probe,material=c.material,
                    cells=self.cells,radial=self.radial,angular=self.angular,
                    bisect=self.bisects,peak=self.peak,pending=len(self.q),
                    max_width_pm=getattr(self.m,'width',0)*10**12/ONE)
