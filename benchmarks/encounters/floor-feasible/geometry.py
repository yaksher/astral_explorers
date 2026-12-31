"""Independent apron and swept separating-plane certificates for fixed orientations."""
import math
import struct
import sys

from capture import INPUT
sys.path.insert(0,str(INPUT/'cut-depth'))
import report
from hull import Solid, add, bounds, cross, dot, mul, sub, unit, vec
from bed import R, basis, direct, fixed, floor, smooth
from report import magnitude

PAD = 1.e-6     # m of outward rounding, never an engine threshold
BUDGET = .1


def solid(row):
    return Solid(row,8)


def pack(v):
    return ' '.join(map(str,v))


def point(row, local):
    p=vec(row['center'])
    for direction,value in zip(basis(row),local):
        p=add(p,mul(direction,value))
    return p


def transfer(row, arm):
    return tuple(dot(arm,d) for d in basis(row))


def wall(row, azimuth, ring):
    """One actual material point in the free shape's local frame."""
    s=solid(row)
    assert s.r==s.s
    angle=math.tau*azimuth/256
    side=add(mul(s.x,math.cos(angle)),mul(s.y,math.sin(angle)))
    x=add(s.offset,add(mul(s.z,s.h*(ring/32.-1)),mul(side,s.r)))
    return transfer(row,x)


class Bed:
    def __init__(self, payload):
        self.raw=payload
        self.bowls=report.bowls(payload)
        self.skids=[]
        data=bytes.fromhex(payload)
        self.count=struct.unpack_from('<I',data,4)[0]
        i=8
        while i<len(data):
            body,x,y,z,r,h,k=struct.unpack_from('<B5dB',data,i)
            assert body==0 and k in (1,2)
            i+=42
            if k==2:
                end=struct.unpack_from('<3d',data,i)
                self.skids.append(((x,y,z),end,r,h))
                i+=24
        assert self.count==len(self.bowls)+len(self.skids)

    def gaps(self,p,t):
        site=fixed(p,t)
        alt=magnitude(p)-R
        return alt-floor(site,self.bowls),alt-direct(site,self.bowls,self.raw)

    def skid_bound(self,site):
        """Enclose the great-circle arc with the whole chord and its sagitta."""
        def margin(stroke):
            a,b,r,h=stroke
            v=sub(b,a)
            d=sub(site,a)
            u=max(0.,min(1.,dot(v,d)/dot(v,v))) if dot(v,v)>0 else 0.
            # The minimum norm of the chord is a lower bound for the
            # radial coordinate of its points. Radial projection gives the arc.
            sag=R-magnitude(mul(add(a,b),.5))
            return magnitude(sub(d,mul(v,u)))-r-sag-PAD
        return [(margin(s),s[3]) for s in self.skids]

    def upper(self,p,t,radius,steps):
        """Upper clearance over every displacement in a 3-D ball, either bed.

        Bin by length of the tangential component. For every point in a bin,
        use the smallest possible floor and largest possible radial gain.
        Projecting the tangential line segment onto the sphere has Lipschitz
        constant <= R/(|p|-radius), including any radial component.
        """
        site=fixed(p,t)
        norm=magnitude(p)
        assert norm>radius
        reach=radius*R/(norm-radius)+PAD
        assert magnitude(sub(site,(0.,R,0.)))+reach<100.
        cuts=[(magnitude(sub(site,c)),r,h) for c,r,h in self.bowls]
        skids=self.skid_bound(site)
        submax=fullmax=-math.inf
        for j in range(steps):
            a=radius*j/steps
            b=radius*(j+1)/steps
            reach=b*R/(norm-radius)+PAD
            alt=norm-R+math.sqrt(max(radius**2-a*a,0.))+b*b/(2*(norm-radius))+PAD
            low=0.
            for d,r,h in cuts:
                lo=max(0.,(d-reach)/r)
                hi=(d+reach)/r
                low+=h*(.28*smooth((lo-.68)/.32)*(1-smooth((hi-1)*2))-max(0.,1-lo*lo)**2)
            # An upper trough cut is the largest reachable depression.
            # Discarding the lip can only decrease the lower floor bound.
            skid=max((1.1*h for distance,h in skids if distance<=reach),default=0.)
            submax=max(submax,alt-low)
            fullmax=max(fullmax,alt-low+skid)
        return submax,fullmax


def translated(row, delta, fraction):
    return dict(row,center=pack(add(vec(row['center']),mul(delta,fraction))))


def plane(a,b,n):
    """Clearance on n using analytic circular or box supports, including offsets."""
    first,second=solid(a),solid(b)
    offset=add(sub(second.com,first.com),sub(second.offset,first.offset))
    return dot(offset,n)+second.project(n,True)[0]-first.project(n,True)[1]


def sweep(a,b,end_a,end_b):
    """One valid separating direction for an entire straight translation."""
    assert a['shape']==end_a['shape'] and b['shape']==end_b['shape']
    _,_,n=bounds(a,b,16)
    return min(plane(a,b,n),plane(end_a,end_b,n))-PAD


def first_hit(a,b,end):
    """Certified prefix and first known overlap along a straight translation.

    A clear support plane at both ends excludes the whole prefix.
    An inner hull overlap at the far bracket proves real intrusion.
    """
    d=sub(vec(end['center']),vec(a['center']))
    assert bounds(a,b,64)[1]<-PAD and bounds(end,b,256)[0]>PAD
    lo,hi=0.,1.
    for _ in range(20):
        f=(lo+hi)/2
        probe=translated(a,d,f)
        inner,outer,n=bounds(probe,b,128)
        if outer<-PAD and plane(a,b,n)>PAD:
            lo=f
        elif inner>PAD:
            hi=f
        else:
            # Keep the last proved bracket. Never treat an inconclusive
            # inner/outer test as evidence of separation.
            break
    return lo*magnitude(d),hi*magnitude(d)


def cylinder_lower(row,t,bed):
    """Minimum radial support against a ceiling on all reachable positive relief."""
    s=solid(row)
    p=add(s.com,s.offset)
    low=magnitude(p)-R+s.project(unit(p),True)[0]-BUDGET
    site=fixed(p,t)
    radius=math.hypot(s.h,max(s.r,s.s))+BUDGET
    reach=radius*R/(magnitude(p)-radius)+PAD
    assert magnitude(sub(site,(0.,R,0.)))+reach<100.
    ceiling=sum(.28*h for c,r,h in bed.bowls if magnitude(sub(site,c))<=1.5*r+reach)
    lip=max((.1*h for margin,h in bed.skid_bound(site) if margin<=reach),default=0.)
    return low-ceiling-PAD,low-ceiling-lip-PAD
