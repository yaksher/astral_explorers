"""Real extension of the pinned, unedited lunar height function."""
from itertools import product
from pathlib import Path
from struct import unpack
import sys

from directed import I, ONE, Open, TAU, atan, dot, mul, need, norm, rat, sub

HERE = Path(__file__).resolve().parent
LOCAL = HERE.parent/'local'
sys.path.insert(0,str(LOCAL))
import footprint as src

R = 1737400
CORNERS = tuple(product((0,1),repeat=3))


def curve(x):
    return x.sq()*(3-2*x)


def smooth(a,b,x):
    # Monotone clamp followed by polynomial evaluation.
    if x.h<=a.l:
        return rat(0)
    if x.l>=b.h:
        return rat(1)
    u = (x-a)/(b-a)
    return curve(I(max(0,u.l),min(ONE,u.h)))


def cubic(grid,x):
    a,b,c,d = grid
    return b+x*(c-a+x*(2*a-5*b+4*c-d+x*(3*(b-c)+d-a)))/2


def branches(q):
    need(all(v.h//ONE-v.l//ONE<=1 for v in q),'cell-width')
    return list(product(*(range(v.l//ONE,v.h//ONE+1) for v in q)))


def noise(p,scale,seed,counts):
    q = tuple(x/scale for x in p)
    keys = branches(q)
    counts[0] += len(keys)
    results = []
    for cell in keys:
        weights = [curve(I(max(0,v.l-k*ONE),min(ONE,v.h-k*ONE))) for v,k in zip(q,cell)]
        values = [src.gradient_hash(*(i+j for i,j in zip(cell,c)),seed) for c in CORNERS]
        for w in reversed(weights):
            values = [a+w*(b-a) for a,b in zip(values[::2],values[1::2])]
        results.append(values[0])
    hull = I(min(a.l for a in results),max(a.h for a in results))
    return (hull*2/src.MASK-1)*scale*rat(21,1000)


A,B,C,D,E,F,G = [rat(n,100) for n in (16,74,100,140,23,52,19)]


def crater(p,u,scale,seed,counts):
    q = tuple(x/scale for x in p)
    # A site absent on the other side of a seam has zero support there.
    keys = {tuple(i+j for i,j in zip(cell,c)) for cell in branches(q) for c in CORNERS}
    counts[1] += len(keys)
    depth = rat(0)
    for key in sorted(keys):
        h = src.gradient_hash(*key,seed)
        site = tuple(i+rat(((h>>(8*j))&255)*55,25500)-rat(275,1000)
                     for j,i in enumerate(key))
        d = sub(site,q)
        # The squared-distance cut is redundant outside the support.
        if sum(x.sq() for x in d).l > rat(39,100).h:
            continue
        rad = dot(d,u)
        radius = rat(56,1000)+rat(184,1000)*rat(h>>24,255).sq()
        t = norm(sub(d,mul(u,rad)))/radius
        bowl = 1-smooth(A,C,t)
        lip = smooth(B,C,t)*(1-smooth(C,D,t))
        depth += radius*(1-smooth(E,F,abs(rad)))*(rat(49,1000)*lip-G*bowl)
    return depth*scale


class Field:
    def __init__(self,origin):
        center = tuple(x.mid() for x in origin)
        need(max(x.width() for x in origin)<1e-8,'origin')
        try:
            est,_,self.cell,self.bands = src.local(center,2.5001)
        except src.Outside as err:
            raise Open(str(err)) from err
        self.origin = origin
        self.counts = [0,0]
        # Use the accepted real-derivative hypotheses with additional slack.
        self.k = int(105*est.curvature)+1
        need(0<self.k<=6 and 1.05*est.slope<1.50,'derivatives')
        i,j = self.cell
        self.grid = []
        with (src.DATA/'moon.dem').open('rb') as f:
            for y in range(j-1,j+3):
                f.seek(12+2*(y*2048+i-1))
                self.grid.append(tuple(rat(v,2) for v in unpack('<4h',f.read(8))))

    def gap(self,x):
        need(norm(sub(x,self.origin)).h<rat(5,2).h,'footprint')
        rho = norm(x)
        u = mul(x,rat(1)/rho)
        p = mul(u,R)
        east = atan(x[0]/x[1])
        north = -atan(x[2]/norm(x[:2]))
        tx,ty = 2048*east/TAU+rat(2047,2),rat(1023,2)-2048*north/TAU
        i,j = tx.cell(),ty.cell()
        need((i,j)==self.cell,'atlas')
        height = cubic([cubic(row,tx-i) for row in self.grid],ty-j)
        for scale,seed in ((14000,43),(3150,83),(675,67),(155,23)):
            height += crater(p,u,scale,seed,self.counts)
        for scale,seed in ((6500,16),(1450,57),(330,114),(85,31),(21,19)):
            height += noise(p,scale,seed,self.counts)
        need(-12000*ONE<height.l and height.h<13000*ONE,'clamp')
        value = rho-R-height
        need((value.h-value.l)*10**9<=ONE,'width')
        return value
