"""Conditional local derivative majorants for the unedited, zero-spacing Moon."""
from dataclasses import dataclass
from itertools import product
from math import asin, atan2, floor, hypot, sqrt, tau
from pathlib import Path
from struct import unpack

ROOT = Path(__file__).resolve().parents[4]
DATA = ROOT/'content/terrain'
R = 1737400.
MIN = 1730000.
P1, P2 = 1.005, 1.8e-6
MASK = (1 << 32)-1


class Outside(Exception):
    pass


def require(condition, reason):
    if not condition:
        raise Outside(reason)


def dot(x, y):
    return sum(a*b for a,b in zip(x,y))


def gradient_hash(i,j,k,seed):
    h = (i*0x8da6b343 ^ j*0xd8163841 ^ k*0xcb1ab31f ^ seed) & MASK
    for shift,n in [(16,0x7feb352d),(15,0x846ca68b)]:
        h = ((h ^ (h >> shift))*n) & MASK
    return h ^ (h >> 16)


def cubic(values, t):
    a,b,c,d = values
    return b+.5*t*(c-a+t*(2*a-5*b+4*c-d+t*(3*(b-c)+d-a)))


def smooth(a,b,x):
    t = max(0.,min(1.,(x-a)/(b-a)))
    return t*t*(3-2*t)


def smooth_bounds(a,b,lo,hi):
    if hi < a or lo > b:
        return 0.,0.
    x,y = max(0.,(lo-a)/(b-a)),min(1.,(hi-a)/(b-a))
    m = max(x,min(y,.5))
    return 6*m*(1-m)/(b-a), 6*max(abs(1-2*x),abs(1-2*y))/(b-a)**2


def cells(q,r):
    return product(*(range(floor(x-r),floor(x+r)+1) for x in q))


def atlas(u, reach):
    east, north = atan2(u[0],u[1]), -asin(u[2])
    delta = reach/1700000. + 1e-9
    require(abs(east)+delta < .2 and abs(north)+delta < .1,'angular-domain')
    with (DATA/'lunar-region.tile').open('rb') as fh:
        magic,w,last,scale,lon,lat,step = unpack('<4sHHdddd',fh.read(40))
    require(magic == b'TIL\1' and last==16 and
            max(abs(east-lon),abs(north-lat)) > delta+.4*w*step/R,'survey')
    with (DATA/'moon.dem').open('rb') as fh:
        magic,w,mask,gain = unpack('<4sHHf',fh.read(12))
        require((magic,w,mask,gain)==(b'DEM\1',2048,0,.5),'atlas')
        x = w*(1.5+east/tau)-.5
        y = w*(.25-north/tau)-.5
        r = delta*w/tau
        require(floor(x-r)==floor(x+r) and floor(y-r)==floor(y+r),'atlas-edge')
        i,j = floor(x),floor(y)
        grid = []
        for k in range(j-1,j+3):
            fh.seek(12+2*(k*w+i%w-1))
            grid.append([gain*p for p in unpack('<4h',fh.read(8))])
    height = cubic([cubic(row,x-i) for row in grid],y-j)
    base = grid[1][1]
    d = max(abs(v-base) for row in grid for v in row)
    # L1 norms of Catmull-Rom value, first, second weights <= 1.25, 3, 12.
    g = 2*1.25*3*d*.00020
    h = (2*1.25*12+2*3**2)*d*.00020**2 + 2*1.25*3*d*1e-9
    return (i%w,j),height,g,h


def noise(u, reach, size, seed):
    q = tuple(x*R/size for x in u)
    r = P1*reach/size+1e-8
    post = {}
    grad = hess = count = 0
    value = None
    for key in cells(q,r):
        count += 1
        bits = list(product((0,1),repeat=3))
        z = {}
        for bit in bits:
            k = tuple(a+b for a,b in zip(key,bit))
            if k not in post:
                post[k] = gradient_hash(*k,seed)*(2./MASK)-1
            z[bit] = post[k]
        rel = [x-i for x,i in zip(q,key)]
        if all(0 <= t < 1 for t in rel):
            def weight(bit):
                v = 1
                for t,k in zip(rel,bit):
                    s = smooth(0,1,t)
                    v *= s if k else 1-s
                return v
            value = sum(weight(b)*z[b] for b in bits)
        diff = [smooth_bounds(0.,1.,t-r,t+r) for t in rel]
        g,row = [],[]
        def flip(b,i):
            return b[:i]+(1,)+b[i+1:]
        for i,(a,b) in enumerate(diff):
            dx = max(abs(z[k]-z[flip(k,i)]) for k in bits if not k[i])
            g.append(a*dx)
            s = b*dx
            for j,(f,_) in enumerate(diff):
                if i != j:
                    dxy = max(abs(z[k]+z[flip(flip(k,i),j)]-z[flip(k,i)]-z[flip(k,j)])
                              for k in bits if not k[i] and not k[j])
                    s += dxy*a*f
            row.append(s)
        grad = max(grad,hypot(*g))
        hess = max(hess,max(row))
    require(value is not None,'noise')
    return count,len(post),size*.021*value,.021*grad*P1,.021*(hess*P1**2/size+grad*P2)


def craters(u, reach, size, seed):
    q = tuple(x*R/size for x in u)
    delta = P1*reach/size+1e-8
    keys = list(cells(q,delta))
    sites = {tuple(a+b for a,b in zip(key,bit)) for key in keys for bit in product((0,1),repeat=3)}
    value = grad = hess = 0.
    active = 0
    for key in sorted(sites):
        h = gradient_hash(*key,seed)
        d = tuple(i+((h >> (8*j)) & 255)*(.55/255)-.275-x for j,(i,x) in enumerate(zip(key,q)))
        if hypot(*d) > sqrt(.39)+delta:
            continue
        rad = dot(d,u)
        v = hypot(*(x-rad*y for x,y in zip(d,u)))
        radius = .056+.184*((h >> 24)/255.)**2
        # All offsets in this surviving neighborhood are shorter than .70.
        require(hypot(*d)+delta < .70,'crater-offset')
        d1 = .70/MIN
        d2 = 3*(R/size+.70)/MIN**2
        v1 = (R/size+1.4)/MIN
        v2 = 8*(R/size+.70)/MIN**2
        spread = d1*reach+1e-8
        lo,hi = max(0.,abs(rad)-spread),abs(rad)+spread
        t = v/radius
        width = (v1*reach+1e-8)/radius
        x,y = max(0.,t-width),t+width
        if x>1.4 or lo>.52:
            continue
        active += 1
        bowl = 1-smooth(.16,1,t)
        rim = smooth(.74,1,t)*(1-smooth(1,1.4,t))
        value += size*radius*(1-smooth(.23,.52,abs(rad)))*(.049*rim-.19*bowl)
        s1,s2 = smooth_bounds(.23,.52,lo,hi)
        s = 1-smooth(.23,.52,lo)
        # The rim's two transitions have disjoint interiors.
        b1,b2 = smooth_bounds(.16,1.,x,y)
        r1,r2 = map(max,zip(smooth_bounds(.74,1.,x,y),smooth_bounds(1.,1.4,x,y)))
        p1 = .19*b1+.049*r1
        p2 = max(.19*b2+.049*r2,p1/max(.16,x))
        g = p1*v1/radius
        j = p2*(v1/radius)**2+p1*v2/radius
        grad += size*radius*(s*g+.19*s1*d1)
        hess += size*radius*(s*j+2*g*s1*d1+.19*(s2*d1*d1+s1*d2))
    return len(keys),len(sites),active,value,grad,hess


@dataclass(frozen=True)
class Bound:
    slope: float
    curvature: float
    acceleration: float


def local(center,reach):
    rho = hypot(*center)
    require(0 < reach <= 5 and rho-reach > MIN and rho+reach < 1740000.,'domain')
    u = tuple(x/rho for x in center)
    cell,height,g,h = atlas(u,reach)
    rows = [(0,1,16,0,height,g,h)]
    for size,seed in [(14000,43),(3150,83),(675,67),(155,23)]:
        rows.append((size,*craters(u,reach,size,seed)))
    for size,seed in [(6500,16),(1450,57),(330,114),(85,31),(21,19)]:
        cells,posts,z,a,b = noise(u,reach,size,seed)
        rows.append((size,cells,posts,0,z,a,b))
    raw,dh,d2h = map(sum,zip(*(r[4:] for r in rows)))
    require(-12000.+1+reach*dh < raw < 13000.-1-reach*dh,'height-clamp')
    # Padded analytic majorants. Keep the independent numerical floor too.
    s = 1.001*dh+1e-7
    k = 1.001*(d2h+1/MIN)+1e-7
    return Bound(hypot(1.,s),k,-1.5), rho-R-raw,cell,rows
