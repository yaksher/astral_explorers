"""Account, once per accepted transition, for rotating-frame energy and terrain work."""
from collections import Counter, defaultdict
import csv
import math
from pathlib import Path
import sys

from check import table
from depth import sub, cross, dot

OMEGA = (0.,0.,-math.tau/86164.0905)


def stream(path):
    with path.open() as f:
        for r in csv.DictReader(f):
            assert None not in r and None not in r.values()
            yield r


def norm(v):
    return math.sqrt(dot(v,v))


def vec(r, prefix):
    return tuple(float(r[prefix+i]) for i in 'xyz')


def kinetic(r):
    return float(r['k']) + float(r['spin'])


def potential(r):
    return float(r['u']) + float(r['cf'])


def reduce_energy(root, out):
    previous, initial, last_hit = {}, {}, {}
    terms, detail = defaultdict(Counter), []
    samples = iter(stream(root/'bed.csv'))
    selected = iter(stream(root/'selection.csv'))
    maxima = Counter()
    for row in stream(root/'states.csv'):
        body = row['id']
        t = float(row['time'])
        phase = row['phase']
        tick = int(row['tick'])
        before = previous.get(body)
        previous[body] = row
        if before is None:
            assert phase == 'start' and tick == 600
            initial[body] = row
            continue
        assert before['mass'] == row['mass']
        assert row['parked'] == row['mode'] == row['gear'] == 'false'
        assert float(row['thrust']) == 0.
        dt = t-float(before['time'])
        assert (dt > 0. if phase == 'free' else dt == 0.), (before,row)
        changes = {k: float(row[k])-float(before[k]) for k in ('k','spin','u','cf')}
        dk = changes['k'] + changes['spin']
        du = changes['u'] + changes['cf']
        shift = sub(vec(row,''),vec(before,''))
        length = norm(shift)
        vel = vec(row,'v')
        speed = norm(vel)
        quiet = speed < .025 and norm(vec(row,'w')) < .01
        assert quiet == (row['quiet']=='true')
        # Hold inertial velocity fixed as the point used for the frame subtraction moves.
        frame = 0.
        if phase in ('bed','split'):
            at = sub(vec(before,'v'), cross(OMEGA,shift))
            frame = .5*float(row['mass'])*dot(at,at) - float(before['k'])
            if phase == 'split':
                assert before['phase']=='kick' and changes['spin']==0.
                assert norm(sub(at,vel)) < 2e-12
        if phase in ('start','publish','solve'):
            assert dk==du==length==0.
        if phase == 'bed':
            hit, sel = next(samples), next(selected)
            assert before['phase'] == 'free'
            assert all(sel[k]==hit[k]==row[k] for k in ['tick','call','time','id'])
            assert sel['full']=='true' and sel['high']==sel['same']=='false'
            assert hit['wall']=='false' and int(hit['buildings'])==0
            assert float(hit['restitution'])==0.
            if hit['touch']=='false':
                assert length==0.
            last = last_hit.get(body)
            switch = last and float(last['raw'])<0. and last['touch']=='false' and hit['touch']=='true'
            last_hit[body] = hit
            detail.append(dict(**hit, switch=int(bool(switch)), displacement=length,
                               dk=dk, du=du, net=dk+du, frame=frame))
        maxima[body] = max(maxima[body], kinetic(row))
        if phase in ('start','solve'):
            continue
        ts = terms[600 if tick<1800 else 1800, body, phase]
        ts.update(n=1, dt=dt, **changes, dk=dk, du=du, net=dk+du, frame=frame,
                  path=length, quiet=int(quiet), speed2=speed*speed)
        ts['max_step'] = max(ts['max_step'], length)
    assert next(samples,None) is next(selected,None) is None
    assert set(initial) == {'10','11'} and len(detail)==35159
    for body in initial:
        ledgers = [s for (_,b,_),s in terms.items() if b==body]
        assert abs(sum(s['dt'] for s in ledgers)-110.)<1e-9
        for k in changes:
            actual = float(previous[body][k])-float(initial[body][k])
            assert abs(actual - sum(s[k] for s in ledgers)) < 1e-6
        print('id',body,'peak sampled K',maxima[body])
        beds = [r for r in detail if r['id']==body]
        active = [r for r in beds if r['touch']=='true']
        print('beds',len(beds),'touch',len(active),'switch',sum(r['switch'] for r in beds),
              'switch net',math.fsum(r['net'] for r in beds if r['switch']),
              'clear direct on touch',sum(float(r['direct'])>0 for r in active))
        for key in ('raw','tangent','direct','substrate','displacement','dk','du','net'):
            vals = [float(r[key]) for r in active]
            print(key,min(vals),max(vals))
    table(out/'bed-work.csv',detail)
    table(out/'ledger.csv', (dict(first=start,stop=1800 if start==600 else 7200,
                                  id=body,phase=phase,**s)
                            for (start,body,phase),s in sorted(terms.items())))
    for phase in ('free','bed','kick','split','publish','all'):
        rows = [s for (_,_,p),s in terms.items() if phase in (p,'all')]
        print(phase, {k:math.fsum(s[k] for s in rows)
                      for k in ('k','spin','u','cf','dk','du','net','frame')})


if __name__=='__main__':
    reduce_energy(Path(sys.argv[1]),Path(sys.argv[2]))
