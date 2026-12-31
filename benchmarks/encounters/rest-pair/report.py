"""Reduce one uninterrupted common-500 export. Keep the original strict geometry failures."""
from collections import Counter, defaultdict
import math
from pathlib import Path
import sys

from check import table
from depth import measure
from impulse import observe
from ledger import reduce_energy, stream

SLOP = 0.00005


def geometry(source, out):
    depths = list(measure(source/'shapes.txt'))
    table(out/'depth.csv', depths)
    examined = [r for r in depths if r['lower']!='']
    failures = [r for r in examined if r['lower']>SLOP]
    uncertain = [r for r in examined if r['lower']<=SLOP<r['upper']]
    assert len(depths)==6594 and len(examined)==6072
    assert sum(r['depth']>SLOP for r in depths)==3437
    assert (len(failures),len(uncertain))==(1552,18)
    assert max(depths,key=lambda r:r['depth'])['tick']=='4820'
    assert max(examined,key=lambda r:r['upper'])['tick']=='3660'
    table(out/'extremes.csv', (r for r in examined if r['upper']<0 or r['tick'] in ('3660','4820')))
    phase_depths = defaultdict(list)
    initial = {}
    with (source/'shapes.txt').open() as f:
        next(f)
        for line in f:
            tick,call,_,phase,count,gap,_ = line.split(',',6)
            assert int(count)==6
            phase_depths[phase].append(-float(gap))
            if phase=='start':
                initial[tick,call]=float(gap)
    print('peak sampled depths', {k:max(v) for k,v in phase_depths.items()})
    return initial


def terrain(source, out):
    grid = defaultdict(list)
    for r in stream(source/'grid.csv'):
        assert r['id']=='11' and r['tick']=='2679'
        grid[r['time'],r['phase']].append(r)
    assert len(grid)==4 and all(len(group)==576 for group in grid.values())
    minima = []
    for (time,phase),group in grid.items():
        for key in ('direct','substrate','tangent'):
            p = min(group,key=lambda r:float(r[key]))
            minima.append(dict(minimum=key,**p))
    table(out/'wall.csv',minima)
    floors = list(stream(source/'floor.csv'))
    limits = list(stream(source/'limits.csv'))
    assert len(floors)==24461 and len(limits)==16358
    for body in ('10','11'):
        pushed = [r for r in floors if r['id']==body and float(r['push'])>0]
        free = [r for r in limits if r['id']==body and r['supported']=='false']
        print('id',body,'loaded floor rows',len(pushed),'clear',
              sum(float(r['direct'])>0 for r in pushed),'no floor rows during split',
              len(free),'opposite tangent gap signs',
              sum(float(r['full'])*float(r['substrate'])<0 for r in free))
    transition = [r for r in stream(out/'bed-work.csv') if r['tick']=='2679' and r['id']=='11']
    assert len(transition)==2 and transition[1]['switch']=='1'
    table(out/'transition.csv',transition)


def impulses(source, out, initial):
    runs = list(observe(source))
    table(out/'impulse.csv',runs)
    events = [r for r in runs if r['event']]
    assert len(events)==4136
    print('starts by tick', Counter(Counter(r['tick'] for r in events).values()))
    print('already overlapped at request start',sum(initial[r['tick'],r['call']]<0 for r in events))
    print('previous positive push within a tick',
          sum(y['event'] and x['push']>0 and float(y['time'])-float(x['time'])<=1/60+1e-12
              for x,y in zip(runs,runs[1:])))
    by_window = []
    for lo,hi in ((600,1800),(1800,7200),(600,7200)):
        batch = [r for r in runs if lo<=int(r['tick'])<hi]
        starts = [r for r in batch if r['event']]
        totals = {k:math.fsum(r[k] for r in batch) for k in ('signed_pair','loss','work','dk','du')}
        maxima = {k:max(r[k] for r in batch) for k in ('energy_error','momentum_error','slip_error')}
        by_window.append(dict(first=lo,stop=hi,solves=len(batch),
            pushed=sum(r['push']>0 for r in batch),quiet=sum(r['quiet'] for r in batch),
            starts=len(starts),epochs=len({r['time'] for r in starts}),
            endpoint=sum(r['endpoint']=='true' for r in starts),
            need_spin=sum(r['centre']<=.25 for r in starts),quiet_starts=sum(r['quiet'] for r in starts),
            allocated_at_starts=math.fsum(r['loss'] for r in starts),
            work_at_starts=math.fsum(r['work'] for r in starts),
            positive_du=sum(r['du']>0 for r in batch),
            with_floor=sum(r['floor']>0 for r in batch),
            du_with_floor=math.fsum(r['du'] for r in batch if r['floor']), **totals, **maxima))
    table(out/'impulses.csv',by_window)


if __name__=='__main__':
    source, out = map(Path,sys.argv[1:])
    out.mkdir()
    reduce_energy(source,out)
    terrain(source,out)
    impulses(source,out,geometry(source,out))
