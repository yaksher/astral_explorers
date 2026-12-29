"""Recheck separation with conservative per-axis projections over accepted spans."""
import argparse
import sys
from itertools import combinations, groupby
from math import dist, hypot
from pathlib import Path

sys.path.insert(0,str(Path(__file__).resolve().parents[1]))
from audit import emit, require
from capture import Piece, number, records, vector
from deadline.evidence import PUBLICATION, collect, loaded, targets
from geometry import Solid, dot, scale, sub, unit

EPS = 1e-7  # arithmetic allowance in metres per solid


def flag(row,key):
    require(row[key] in ('true','false'),'invalid boolean')
    return row[key]=='true'


def projection(solid,k):
    axis = tuple(float(i==k) for i in range(3))
    return (solid.center[k]+solid.minimum(axis),
            solid.center[k]-solid.minimum(scale(-1,axis)))


def envelope(row,begin,finish):
    """Return axis bounds about one moving shape, or reject an unsupported span."""
    dt = number(row['end'])-number(row['start'])
    require(dt>0 and number(row['start'])<number(row['until'])<=number(row['end']),'bad epoch')
    require(begin.source==finish.source and begin.row['part']==finish.row['part'] and
            begin.owner==finish.owner==row['to']==row['owner'],'remap or break')
    require(begin.row['edited']==finish.row['edited'],'wear changed')
    require(not any(flag(row,k) for k in ('air','swinging','folded','projected','unloads')),
            'unmodelled discontinuity')
    require(number(row['burn'])==0.,'active thrust')
    require(flag(row,'coast') and row['mass_before']==row['mass_after'],'not a constant-mass coast')
    require(begin.row['slot']==finish.row['slot']==row['slot'],'part slot changed')
    require(all(number(row[k])>=0 for k in
                'radius bend excursion rotation_speed turn drift jump band epad sag ak bk ck'.split()),
            'negative displacement allowance')
    radius = number(row['radius'])
    bend = number(row['bend'])
    shift = number(row['excursion'])
    speed = vector(row,'v')
    # Bound both component spin and its quoted sweep speed. Use full
    # reach for the departure of a point from its pure-translation path.
    reach = max(radius,hypot(*vector(row,'r'))+begin.radius)
    rotation = max(number(row['rotation_speed']),hypot(*vector(row,'s'))*reach)*dt
    flex = number(row['drift']) + number(row['turn'])*reach if flag(row,'vibrating') else 0.
    mode = row['mode']
    require(mode in ('asymmetric','quadratic','symmetric') and
            flag(row,'asymmetric')==(mode=='asymmetric'),'unknown turn')
    if mode=='symmetric':
        rotation = max(rotation,number(row['bulk_spin'])*reach*dt)
    # The asymmetric angular correction at u=t/dt has coefficients
    # dt*u*(1-u)*(bend + a*u + b*u² + c*u³), each weight <= dt/4.
    angular = bend + sum(number(row[k]) for k in ('ak','bk','ck'))
    deviation = max(number(row['sag']),.25*dt*(angular*reach+flex))
    jump = number(row['jump'])
    pad = .25*dt*(hypot(*vector(row,'d'))+number(row['burn']))+number(row['band'])+jump
    wide = dt>number(row['step'])+2e-15
    require(not(wide and flag(row,'vibrating') and shift==0.),'unrecorded long excursion')
    require(shift>=number(row['shift_bound']),'lost excursion')
    if shift:
        # A multi-step excursion refers to the bulk chord. Transfer it
        # to the fitting chord by paying the velocity difference as well.
        bulk = (number(row['bulk_spin'])+2*bend)*radius*dt+2*shift
        extra = max(number(row['epad']),bulk)+dt*dist(speed,vector(row,'ev'))
    else:
        extra = number(row['epad'])
    # Static flex jump may displace both the reference centre and the
    # shape. No such jump occurs in the archived intervals.
    require(jump==0.,'static pose jump')
    margin = max(rotation+deviation,extra)+pad+EPS+PUBLICATION
    bounds = []
    for k,width in enumerate(vector(row,'h')):
        left,right = projection(begin.shape,k)
        # The proxy and the measured initial shape must describe the
        # same envelope, except for the explicitly charged flex jump.
        centre = begin.shape.center[k]
        require(centre-width-jump-EPS<=left<=right<=centre+width+jump+EPS,
                'initial solid outside proxy')
        l,h = projection(finish.shape,k)
        require(centre-width+dt*speed[k]-margin<=l<=h<=centre+width+dt*speed[k]+margin,
                'end outside charged envelope')
        bounds.append((centre-width,centre+width,speed[k]))
    return bounds,margin


def endpoints(rows,solid_count):
    def pose(group):
        pieces = [Piece.parse(row) for row in group]
        indexed = {(p.owner,p.row['index']):p for p in pieces}
        require(len(indexed)==len(pieces)==solid_count,'duplicate or missing shape')
        return indexed
    (start,left),(end,right) = [(number(t),pose(rr))
                               for t,rr in groupby(rows, key=lambda r:r['end_s'])]
    require(start<end and left.keys()==right.keys(),'topology change')
    require(all(left[k].source==right[k].source and
                left[k].row['part']==right[k].row['part'] and
                left[k].row['edited']==right[k].row['edited'] for k in left),'unstable identity')
    return start,left,end,right


def tank_floor(left,right,dt):
    """Two unpowered Ba tanks in vacuum, for the free coast without a trial."""
    require(len(left)==len(right)==2 and len({k[0] for k in left})==2,'wrong tanks')
    for p in (*left.values(),*right.values()):
        require(p.row['kind']=='66' and number(p.row['fuel'])==0 and
                number(p.row['dry'])==250 and p.row['section']=='Whole' and
                p.radius<1.06,'different free-coast fixture')
    # The maximum distance from a trajectory with acceleration <= A to
    # its endpoint chord is A*dt²/8. Charge each tank the full 11 m/s².
    pad = 2*(1.06+11.*dt*dt/8+EPS+PUBLICATION)
    axes = []
    i,j = left.keys()
    for k in range(3):
        a = left[i].shape.center[k]-left[j].shape.center[k]
        b = right[i].shape.center[k]-right[j].shape.center[k]
        axes.append(max(min(a,b),min(-a,-b))-pad)
    return [(max(axes),axes[0],left[i].label,left[j].label,pad,False)]


def axis_floors(spans,left,dt):
    """A single fixed axis over a whole interval suffices for each pair."""
    floors = []
    for i,j in combinations(spans,2):
        if i[0]==j[0]:
            continue
        a,am = spans[i]
        b,bm = spans[j]
        axes = []
        for k in range(3):
            l,h,v = a[k]
            p,q,w = b[k]
            move = (w-v)*dt
            # Both relative projections are affine with fixed margins.
            sep = max((p-h)+min(0.,move),(l-q)-max(0.,move))
            axes.append(sep-am-bm)
        # A round tank beside a separated jet can be clear diagonally
        # even when the three world-axis projections overlap. Use a
        # fixed radial plane on the original posed geometry as a fallback.
        radial = max(axes)<=0.
        if radial:
            x,y = left[i].shape,left[j].shape
            d = sub(y.center,x.center)
            dv = tuple(b[k][2]-a[k][2] for k in range(3))
            for shape in (x,y):
                if not isinstance(shape,Solid):
                    continue
                ray = sub(d,scale(dot(d,shape.axis),shape.axis))
                if hypot(*ray)>1e-10:
                    n = unit(ray)
                    initial = dot(n,d)+y.minimum(n)+x.minimum(scale(-1,n))
                    axes.append(initial+min(0.,dot(n,dv)*dt)-am-bm)
        floors.append((max(axes),axes[0],left[i].label,left[j].label,am+bm,radial))
    return floors


def check(case,goal,summary,rows,poses,tick_digest):
    start,left,end,right = endpoints(poses,int(summary['solids']))
    deadline = number(goal['requested_s'])
    require(start<deadline<=end and deadline==number(summary['free_hi_s'])+2/60,'wrong target')
    require(len({p.source for p in left.values()})==int(summary['sources']),'missing source')
    require(all(r['case']==case for r in poses),'wrong case')
    if not rows:
        require(case=='tank-glance','missing accepted motion')
        floors = tank_floor(left,right,end-start)
        method = 'dry coast'
    else:
        require(all(number(r['start'])==start and number(r['end'])==end and
                    number(r['until'])==deadline and r['case']==case and
                    r['source']=='accepted' for r in rows),'mismatched time or trial')
        observed = {(r['owner'],r['index']):r for r in rows}
        require(len(rows)==len(observed) and observed.keys()==left.keys(),'missing solid')
        offset = None
        for i,r in observed.items():
            v = sub(vector(r),left[i].shape.center)
            if offset is None:
                offset = v
            require(dist(offset,v)<=EPS,'different coordinate frames')
        spans = {i:envelope(r,left[i],right[i]) for i,r in observed.items()}
        floors = axis_floors(spans,left,end-start)
        method = 'sweep'
    floor,_,a,b,allowance,_ = min(floors)
    return dict(case=case,deadline_s=deadline,response_plus_2_s=number(summary['response_s'])+2/60,
                start_s=start,end_s=end,solids=len(left),pairs=len(floors),method=method,radial_tests=sum(x[5] for x in floors),
                status='conditional' if floor>0 else 'unresolved',
                min_gap_m=floor,min_x_gap_m=min(f[1] for f in floors),
                left=a,right=b,limiting_pair_pad_m=allowance,steps_sha256=tick_digest)


def calculate(report,evidence):
    motion = loaded(evidence/'motion.csv.gz')
    poses = loaded(evidence/'poses.csv.gz')
    cases = {r['case']:r for r in records(report/'summary.csv')}
    steps = {r['case']:r['sha256'] for r in records(report/'inputs.csv') if r['file']=='steps.csv'}
    goals = targets(report)
    require(poses.keys()==goals.keys() and motion.keys()<=poses.keys(),'wrong population')
    return [check(case,goal,cases[case],motion.get(case),poses[case],steps[case])
            for case,goal in goals.items()]


if __name__=='__main__':
    here = Path(__file__).resolve().parent
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--report',type=Path,default=here.parent/'split-v2')
    parser.add_argument('--evidence',type=Path,default=here)
    parser.add_argument('--pack',nargs=2,type=Path,metavar=('CONTROL','EXPORT'))
    options = parser.parse_args()
    if options.pack:
        control,export = options.pack
        collect(control,options.report,export,options.evidence)
    results = calculate(options.report,options.evidence)
    dest = options.evidence/'bounds.csv'
    if options.pack:
        emit(dest,results)
    else:
        expected = list(records(dest))
        require([{k:str(v) for k,v in row.items()} for row in results]==expected,
                'retained answers differ')
    for r in results:
        print(r['case'],r['pairs'],r['status'],f"{r['min_gap_m']*1000:.5f} mm")
