"""Join asynchronous member histories without collapsing same-epoch discontinuities."""
from collections import Counter
from itertools import combinations, groupby
from math import dist
from pathlib import Path
import subprocess
import sys

from controls import records
from audit import emit, require
from bounds import motion
from capture import vector
from geometry import gap_bounds
from review import identity


def separating_floor(a, b, left, right):
    # Any two endpoint shapes give a static separation floor. At a common
    # time, discount each shape by its distance budget from THAT endpoint.
    # The sum of absolute time differences is convex on a closed interval.
    ta, tb = a[0], b[0]
    x, y = a[1], b[1]
    def floor(i, j):
        d = max(a[2]*abs(t-ta[i]) + b[2]*abs(t-tb[j]) for t in (left,right)) + 4e-6
        sphere = dist(x[i].center,y[j].center) - x[i].bound - y[j].bound - d
        if sphere > 0:
            return sphere
        return gap_bounds(x[i], y[j])[0] - d
    best = floor(0,0)
    if best <= 0:
        best = max(best, floor(1,1), floor(0,1), floor(1,0))
    return best


def overlap(a, b, start, end):
    i = j = 0
    time = start
    while i < len(a) and j < len(b):
        x, y = a[i], b[j]
        left = max(x[0][0], y[0][0])
        right = min(x[0][1], y[0][1])
        require(left == time and right > left, 'unobserved external span')
        yield left, right, separating_floor(x, y, left, right)
        time = right
        i += int(x[0][1] == right)
        j += int(y[0][1] == right)
    require(time == end and i==len(a) and j==len(b), 'incomplete external coverage')


def segment(a,b,origin,omega):
    (p,f),(q,g) = a,b
    start = float(p['end_s'])
    end = float(q['end_s'])
    if start==end:
        return None  # keep the two limits on adjacent spans, no implied drift
    require(q['stage'] in ('motion','arrival') and g['frozen']=='true' and
            abs(float(q['start_s'])-start)<=2e-12, 'missing accepted interval')
    require(all(p[k]==q[k] for k in ('source_id','part','mass','owner','index')),
            'remap within interval')
    speed, shapes = motion(p, f, q, g, origin, omega)
    return (start,end), shapes, 1.25*speed


def groups(path):
    stream = zip(records(path/'path.csv'), records(path/'frames.csv'), strict=True)
    for _, rows in groupby(stream, lambda r: r[0]['step']):
        group = [(p,f,None) for p,f in rows]
        p = group[0][0]
        if p['stage']=='target' or p['scope']=='free':
            continue
        identity(group)
        yield p['scope']=='world', {(p['owner'],p['index']):(p,f) for p,f,_ in group}


def check(reader,path,label):
    info, = records(path/'frame.csv')
    origin = vector(info, 'origin_')
    omega = float(subprocess.check_output([reader,path,'omega'],timeout=5))
    count = Counter(world_spans=0,unknown=0,products=0,open_products=0)
    open_rows = []
    previous = None
    frames = []
    minimum = None
    for world, frame in groups(path):
        if not world:
            frames.append(frame)
            continue
        end = float(next(iter(frame.values()))[0]['end_s'])
        if previous is not None and end > start:
            pairs = [(a,b) for a,b in combinations(previous,2) if a[0]!=b[0]]
            if pairs:
                count['world_spans'] += 1
                try:
                    require(set(previous)==set(frame),'changed world')
                    segments = {}
                    for key in previous:
                        poses = [previous[key], *(r[key] for r in frames if key in r), frame[key]]
                        spans = [segment(a,b,origin,omega) for a,b in zip(poses,poses[1:])]
                        segments[key] = [s for s in spans if s]
                    tests = [(a,b,l,r,d) for a,b in pairs
                             for l,r,d in overlap(segments[a],segments[b],start,end)]
                except ValueError as err:
                    count['unknown'] += 1
                    open_rows.append(dict(case=label,left_s=start,right_s=end,status=str(err)))
                else:
                    for a,b,l,r,d in tests:
                        count['products'] += 1
                        if minimum is None or d < minimum:
                            minimum = d
                        if d<=0:
                            count['open_products'] += 1
                            open_rows.append(dict(case=label,left_s=l,right_s=r,status='open',
                                a='/'.join(a), b='/'.join(b), lower_m=d))
        previous = frame
        frames = []
        start = end
    require(not frames,'unpublished end state')
    return dict(case=label,**count,smallest_floor_m=minimum),open_rows


if __name__=='__main__':
    reader,folder,out = map(Path,sys.argv[1:4])
    extras = sys.argv[4:] == ['--extras']
    results,issues = [],[]
    for path in sorted(folder.glob('*/ground-*' if extras else 'ground-*')):
        result, rows = check(reader,path,path.parent.name if extras else path.name)
        results.append(result)
        issues.extend(rows)
    emit(out/'spans.csv',results)
    if issues:
        emit(out/'unresolved.csv',issues)
