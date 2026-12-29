"""Read accepted production records in SI. No simulator imports or callbacks."""
import csv
import hashlib
from dataclasses import dataclass
from itertools import combinations, groupby
from math import dist, hypot, isfinite
from pathlib import Path

from geometry import Box, Solid, dot, gap_bounds, parallel_gap, scale, sub, unit
from oracle import EPS_TIME, depth
from sweep import transit


def records(path):
    with Path(path).open(newline='') as stream:
        for index,row in enumerate(csv.DictReader(stream),2):
            if None in row or any(v is None for v in row.values()):
                raise ValueError(f"{path}:{index} incomplete row")
            yield row


def digest(path):
    with path.open('rb') as stream:
        h = hashlib.sha256()
        for block in iter(lambda:stream.read(1024*1024),b''):
            h.update(block)
        return h.hexdigest()


def number(value):
    x = float(value)
    if not isfinite(x):
        raise ValueError("nonfinite measurement")
    return x


def vector(row,prefix=""):
    return tuple(number(row[prefix+k]) for k in "xyz")


def direction(row,prefix):
    v = vector(row,prefix)
    if abs(hypot(*v)-1) > 1e-8:
        raise ValueError(f"expected unit vector, got {v}")
    return unit(v)


def solid(row):
    center = vector(row)
    axis = direction(row,'a')
    length = number(row['length'])
    if row.get('shape') == 'box':
        halves = vector(row,'u'),scale(length/2,axis),vector(row,'w')
        if any(abs(dot(unit(a),unit(b))) > 1e-8 for a,b in combinations(halves,2)):
            raise ValueError("skew box")
        return Box(center,halves)
    radius = number(row['radius'])
    top = number(row['top'])
    if radius < -1e-12 or top < -1e-12 or length < 0:
        raise ValueError("negative dimension")
    if row.get('shape') == 'sphere':
        length = 0.
    return Solid(center,max(0.,radius),max(0.,top),length,axis)


@dataclass
class Piece:
    row: dict
    shape: object
    radius: float
    source: str
    owner: str

    @classmethod
    def parse(cls,row):
        s = solid(row)
        return cls(row,s,s.bound,row['source_id'],row['owner'])

    @property
    def label(self):
        r = self.row
        return f"{self.source}/{r['owner']}/{r['index']}"


def frames(path):
    """Keep zero-time samples distinct, even at the same stage."""
    last = -1
    for key,group in groupby(records(path),key=lambda r:r['sample']):
        if int(key) <= last:
            raise ValueError(f"out of order sample {key}")
        last = int(key)
        yield key,list(group)


def clock(rows):
    previous = 0.
    for row in rows:
        a,b,t = [number(row[k]) for k in ('start_s','end_s','requested_s')]
        if abs(a-previous)>EPS_TIME or b<a or b>t+EPS_TIME:
            raise ValueError(f"publication clock {a} -> {b}, requested {t} after {previous}")
        previous = b
    return previous


def bed(piece):
    """Exact filled solid vs supplied local bed sphere, plus rim distance."""
    row = piece.row
    radius = number(row['body_radius_m'])
    n = direction(row,'n')
    point = vector(row,'g')
    center = sub(point,scale(radius,n))
    geom = piece.shape
    sphere = Solid(center,radius,radius,0.,n)
    gap = parallel_gap(geom,sphere)
    witness = vector(row,'s')
    delta = sub(center,geom.center)
    axial = dot(delta,geom.axis)
    radial = hypot(*sub(delta,scale(axial,geom.axis)))
    h = geom.length/2
    rim = min(hypot(axial+h,radial-geom.base),hypot(axial-h,radial-geom.top))-radius
    return gap,rim,dist(center,witness)-radius


def free_pass(frame, duration):
    """All cross-owner pieces. No use of a solver-selected pair or onset."""
    first = last = None
    winner = None
    for a,b in combinations(frame,2):
        if a.owner == b.owner:
            continue
        v = sub(vector(b.row,'v'), vector(a.row,'v'))
        visit = transit(a.shape,b.shape,v,duration if last is None else last)
        if visit.earliest is not None and (first is None or visit.earliest < first):
            first = visit.earliest
        if visit.latest is not None and (last is None or visit.latest < last):
            last = visit.latest
            winner = (a.label,b.label,hypot(*v))
    return first,last,winner


@dataclass
class Minimum:
    lower: float = float('inf')
    upper: float = float('inf')
    witness: str = ""

    def include(self,lo,hi,label):
        if hi < self.upper:
            self.witness = label
        self.lower = min(self.lower,lo)
        self.upper = min(self.upper,hi)

    def bounds(self):
        if not self.witness:
            return None
        return self.lower,self.upper

    def depth(self):
        return depth(self.bounds()) if self.witness else None


def pair_minima(pieces,initial,approach=False):
    """Separate newly eligible vs original opponents. Exclude welded only.

    The enclosing sphere lower bound quickly excludes remote pairs. The
    centre distance supplies a positive upper bound in that case. We only
    refine contenders close enough to affect the deepest penetration.
    """
    result = {key:Minimum() for key in ('external','released','unknown')}
    groups = {}
    for p in pieces:
        groups.setdefault(p.owner,[]).append(p)
    closer = []
    for left,right in combinations(groups.values(),2):
        for a in left:
            origin = initial.get(a.source)
            for b in right:
                other = initial.get(b.source)
                relation = ('unknown' if origin is None or other is None else
                            'released' if origin==other else 'external')
                target = result[relation]
                centers = dist(a.shape.center,b.shape.center)
                lo = centers-a.radius-b.radius
                if lo > .001:
                    if lo < target.upper:
                        target.include(lo,centers,a.label+' '+b.label)
                else:
                    closer.append((lo,target,a,b))
    for bound,target,a,b in sorted(closer,key=lambda x:x[0]):
        if bound >= target.upper:
            continue
        lo,hi = gap_bounds(a.shape,b.shape)
        if lo < min(target.upper,.001) and hi-lo > 2e-6:
            lo,hi = gap_bounds(a.shape,b.shape,precision=1e-7 if approach else 1e-6,budget=2048 if approach else 80)
        target.include(max(bound,lo),hi,a.label+' '+b.label)
    return result


def opening_seam(pieces,ground):
    """Track the original end joint even while both parts share an owner."""
    a,b = ('1','2') if ground else ('0-0-0','0-1-0')
    identified = [p for p in pieces if p.source in (a,b) and p.row['part'].endswith('-Whole')]
    if len({p.owner for p in identified})!=1 or len({p.source for p in identified})!=2:
        return None
    split = [Piece(p.row,p.shape,p.radius,p.source,p.source) for p in identified]
    return pair_minima(split,{a:0,b:0})['released']


def clear_plane(pieces):
    """Projection on inertial Y. Both dedicated misses have a positive shift."""
    axis = (0.,1.,0.)
    down = (0.,-1.,0.)
    a = max(p.shape.center[1]-p.shape.minimum(down) for p in pieces if p.owner=='0')
    b = min(p.shape.center[1]+p.shape.minimum(axis) for p in pieces if p.owner=='1')
    return b-a


def lunar_clear(path):
    """Lower bound on radial clearance over the unpowered lunar control.

    Charge the entire diameter of each piece from its observed terrain
    witness, then the total travel between two samples. Apply the endpoint
    inequality to every interval, including the longest initial one.
    """
    previous = {}
    minimum = float('inf')
    for row in records(path):
        p = Piece.parse(row)
        t = number(row['end_s'])
        if row['revision']!='0' or hypot(*vector(row,'v'))>8010 or t>.050001:
            raise ValueError("outside the unforced lunar clear control")
        lower = number(row['terrain_gap_m'])-52*(p.radius+dist(vector(row,'s'),p.shape.center))
        if row['index'] in previous:
            s,left = previous[row['index']]
            if t<s:
                raise ValueError("nonmonotone clearance samples")
            minimum = min(minimum,(left+lower-52*8010*(t-s))/2)
        elif t!=0:
            raise ValueError("missing initial piece")
        previous[row['index']] = t,lower
    if len(previous)!=3 or any(abs(t-.05)>EPS_TIME for t,_ in previous.values()):
        raise ValueError("incomplete lunar pass")
    return minimum


def orbital_clear(pieces,end):
    """Conditional interval bound for the two straight, engine-off misses."""
    velocities = {p.owner:vector(p.row,'v') for p in pieces}
    if end>1/6+EPS_TIME or any(abs(v[1])>1e-10 for v in velocities.values()):
        raise ValueError("unexpected miss fixture")
    # |Dg| <= 2 GM / r^3 < 4e-6/s^2 at r >= 6,000 km.
    return clear_plane(pieces)-.5*4e-6*2000*end*end
