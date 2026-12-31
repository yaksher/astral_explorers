"""Audit delivered world impulses against independent changes in ground-relative motion."""
from collections import defaultdict
from itertools import groupby
import math

from depth import add, sub, cross, dot, mul
from ledger import stream, kinetic, potential, norm, vec

def velocity(body, arm):
    return add(vec(body,'v'),cross(vec(body,'w'),arm))

def slips(states, row):
    # The witness is a common point. Reconstruct both lever arms locally,
    # including the primary's spin at the contact, without the solver's frame.
    arm = vec(row,'')
    b = states[row['b']]
    contact = velocity(b,arm)
    if row['kind']=='floor':
        return contact
    a = states[row['a']]
    return sub(contact,velocity(a,add(arm,sub(vec(b,''),vec(a,'')))))

def observe(root):
    snapshots = defaultdict(list)
    for r in stream(root/'states.csv'):
        if r['phase'] in ('solve','kick','split'):
            snapshots[r['id'],r['phase']].append(r)
    batches = groupby(stream(root/'rows.csv'), key=lambda r:(r['tick'],r['call'],r['time'],r['dt']))
    events = [r for r in stream(root/'events.csv') if int(r['tick'])>=600]
    matched = 0
    count = 0
    for idx,((tick,call,time,dt),group) in enumerate(batches):
        count+=1
        rows = list(group)
        def state(phase):
            s={k:snapshots[k,phase][idx] for k in ('10','11')}
            assert all(x['time']==time and x['tick']==tick and x['call']==call for x in s.values()), (idx,tick,time)
            return s
        start,end,corrected=map(state,('solve','kick','split'))
        def change(a,b,fn):
            return sum(fn(b[k])-fn(a[k]) for k in a)
        dk = change(start,end,kinetic)
        du = change(end,corrected,potential)
        work = slip_error = 0.
        total = dict.fromkeys(start,(0.,0.,0.))
        impulse = (0.,0.,0.)
        pair=[]
        for r in rows:
            assert all(float(r[k])==0. for k in ('drive','mode_a','mode_b'))
            assert float(r['rebound'])<=0.
            j = vec(r,'j')
            assert math.isclose(dot(j,vec(r,'n')),float(r['push']),rel_tol=1e-11,abs_tol=1e-8)
            a,b = r['a'],r['b']
            if r['kind']=='pair':
                assert (a,b)==('10','11')
                total[a]=sub(total[a],j)
                impulse=add(impulse,j)
                pair.append(r)
            total[b]=add(total[b],j)
            v0,v1=slips(start,r),slips(end,r)
            work-=0.5*dot(j,add(v0,v1))
            slip_error=max(slip_error,norm(sub(v0,vec(r,'b'))),norm(sub(v1,vec(r,'a'))))
        def momentum_error(k):
            dv = sub(vec(end[k],'v'),vec(start[k],'v'))
            return norm(sub(mul(float(start[k]['mass']),dv),total[k]))
        residual = max(map(momentum_error,start))
        eligible = [r for r in pair if float(r['closing'])>.25 and float(r['push'])>0]
        row, = pair
        assert row['i']==row['j']=='0'
        closing = float(row['closing'])
        centre = dot(sub(vec(start['10'],'v'),vec(start['11'],'v')),vec(row,'n'))
        assert abs(closing + dot(slips(start,row),vec(row,'n'))) < 2e-10
        assert abs(work+dk)<1e-6 and residual<1e-8 and slip_error<2e-10 and dk<=1e-7
        loss = sum(float(r['loss']) for r in pair)
        if eligible:
            ev=events[matched]
            assert (ev['a'],ev['b'])==('10','11')
            assert (ev['tick'],ev['call'],ev['time'])==(tick,call,time), (ev,idx,tick,time,rows)
            assert any(float(r['closing'])==float(ev['closing']) for r in eligible)
            assert math.isclose(norm(impulse),float(ev['impulse']),rel_tol=1e-12)
            assert math.isclose(loss,float(ev['joules']),rel_tol=1e-12,abs_tol=1e-8)
            matched+=1
        yield dict(tick=tick,call=call,time=time,dt=dt,pair=len(pair),floor=len(rows)-len(pair),
                   event=int(bool(eligible)),closing=closing,centre=centre,spin=closing-centre,
                   endpoint=row['sustained'],push=float(row['push']),impulse=norm(impulse),loss=loss,
                   signed_pair=float(row['work']),
                   work=work,dk=dk,du=du,energy_error=abs(work+dk),momentum_error=residual,
                   slip_error=slip_error,quiet=int(all(s['quiet']=='true' for s in corrected.values())))
    assert count==9123 and all(len(s)==count for s in snapshots.values())
    assert matched==len(events)==4136
