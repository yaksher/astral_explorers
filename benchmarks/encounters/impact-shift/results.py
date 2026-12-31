"""Independent pair and energy witnesses for the dry pilot and 9/31 birth."""
from collections import defaultdict
import csv
import re
from math import sqrt
from bracket import OUT, R
from bed import SPIN
from hull import bounds, cross, dot, sub, vec
from lab import sha
from screen import records

REFERENCE = {"stock2":"stock1","dry5":"dry4"}


def table(path, rows):
    rows=list(rows)
    with path.open('w') as f:
        w=csv.DictWriter(f,fieldnames=rows[0],lineterminator='\n')
        w.writeheader()
        w.writerows(rows)


def controls(source):
    for speed in ('500','250'):
        for trial in ('base','trial'):
            pin=REFERENCE.get(source,source) if trial=='base' else source
            d=OUT/pin/f'{trial}-witness-{speed}-1'
            markers=list(records(d,'markers'))
            assert len(markers)==181
            assert all(x['reversals']=='0' and x['limited']=='false' for x in markers)
            if trial=='base':
                baseline=markers
                key='before' if source.startswith('stock') else 'after'
                ref=next(x for x in records(OUT/'inputs/impact-depth/results','controls')
                         if x['arm']==key and x['speed']==speed)
                assert ref['markers']==sha(d/'markers.csv')
                if pin!=source:
                    continue
            c={x['seq']:x for x in records(d,'clock')}
            assert all(x['common']=='true' for x in c.values())
            peaks=defaultdict(float)
            for row in records(d,'near'):
                s=c[row['seq']]
                if s['phase'] in ('accepted','cut','publish'):
                    key=int(s['tick']),s['phase']
                    peaks[key]=max(peaks[key],-float(row['gap']))
            changed=next((x['tick'] for x,y in zip(markers,baseline) if x!=y),'')
            for tick in (0,1,2,31,32,33,34,35,36,37,38):
                yield dict(source=source,arm=trial,speed=speed,tick=tick,
                    first_change=changed,starts=sum(int(r['starts']) for r in markers),
                    **{phase:peaks[tick,phase] for phase in ('accepted','cut','publish')})


def long(out):
    for mode in ('game','common'):
        for speed in ('500','250','fly'):
            for trial in ('base','trial'):
                pin=OUT/REFERENCE.get(out.name,out.name) if trial=='base' else out
                d=pin/f'{trial}-{mode}-{speed}-1'
                rows=list(records(d,'calls'))
                events=list(records(d,'events'))
                if trial=='base':
                    baseline=rows
                    saved=events
                    if pin!=out:
                        continue
                first=next((x['tick'] for x,y in zip(rows,baseline) if x!=y),'')
                if speed!='500':
                    assert saved==events
                    assert len(baseline)==len(rows)
                    assert all(x[k]==y[k] for x,y in zip(rows,baseline) for k in x if k!='state')
                assert sum(int(r['starts']) for r in rows)==len(events)
                assert all(float(a['time'])<=float(b['time']) for a,b in zip(events,events[1:]))
                assert all(float(r['start'])<float(r['end'])<=float(r['request']) for r in rows)
                yield dict(source=out.name,mode=mode,case=speed,arm=trial,first_change=first,
                      calls=len(rows),different_calls=sum(x!=y for x,y in zip(rows,baseline))
                      if len(rows)==len(baseline) else '',starts=len(events),
                      late=sum(int(x['tick'])>=600 for x in events),
                      last=events[-1]['tick'],parked=rows[-1]['parked'],debris=rows[-1]['debris'],
                      **{k:sum(int(r[k]) for r in rows) for k in ('trials','refinements','casts','batches','candidates')})


def charges():
    for source in REFERENCE:
        for speed in ('500','250'):
            for workers in ('1','4'):
                d=OUT/source/f'trial-witness-{speed}-{workers}'
                found,=re.findall(r'checks/points/cells \[(\d+), (\d+), (\d+)\]',(d/'run.log').read_text())
                yield dict(source=source,speed=speed,workers=workers,
                           checks=found[0],probes=found[1],cells=found[2])


def energy(shape,mass):
    r,v=map(vec,(shape['center'],shape['velocity']))
    carry=cross((0.,0.,-SPIN),r)
    v=sub(v,carry)
    d=sqrt(dot(r,r))
    return (.5*mass*dot(v,v), mass*((d-R)*(398600.435507e9/R)/d - .5*dot(carry,carry)))


def movement(old, center, mass):
    """Hold inertial speed fixed during the positional part of a ground solve."""
    k,u=energy(old,mass)
    kn,un=energy(dict(old,center=center),mass)
    return kn-k,un-u


def birth(out):
    d=out/'trial-birth-500-1'
    clock={int(r['seq']):r for r in records(d,'clock')}
    assert list(records(d,'markers')) == list(records(out/'trial-witness-500-1','markers'))[:66]
    assert clock[2173]['bodies']=='31' and clock[2174]['bodies']=='32'
    assert clock[2174]['time']==clock[2173]['time']=='1.0339363292698276'
    assert not any(r['id'] in ('9','31') and 2174 <= int(r['seq']) <=2179 for r in records(d,'floor'))
    targets=[2171,2172,2173,2174,2177,2178,2179,2182,2183,2187]
    targets.extend(i for i,r in clock.items() if r['tick'] in ('62','63')
                   and r['phase'] in ('accepted','wear','settled','cut','publish'))
    shapes={(int(r['seq']),int(r['id']),int(r['i'])):r for r in records(d,'shapes')
            if r['id'] in ('9','31') and int(r['seq']) in targets}
    tanks={(int(r['seq']),int(r['id']),int(r['slot'])):r for r in records(d,'tanks')
           if r['id'] in ('9','31') and int(r['seq']) in targets}
    def mass(seq,id):
        return float(tanks[seq,id,0]['mass'])
    def fuel(seq,ids):
        return [sum(float(r[k]) for (s,i,_),r in tanks.items() if s==seq and i in ids)
                for k in ('fuel','oxidizer','local')]
    assert abs(mass(2173,9)-mass(2174,9)-mass(2174,31))<1e-8
    assert fuel(2173,[9])==fuel(2174,[9,31])
    assert any(r['seq']=='2173' and r['id']=='9' and r['slot_a']=='6' and r['slot_b']=='7'
               and r['damage']=='1' for r in records(d,'joints'))
    assert shapes[2173,9,10]['pose']==shapes[2174,9,14]['pose']
    assert shapes[2173,9,11]['pose']==shapes[2174,31,0]['pose']
    solves={int(r['seq']):r for r in records(d,'rows')
            if (r['a'],r['i'],r['b'],r['j'])==('9','14','31','0')}
    for seq in targets:
        state=clock[seq]
        old=seq<2174
        i,j=(10,11) if old else (14,0)
        b=9 if old else 31
        arow,brow=shapes[seq,9,i],shapes[seq,b,j]
        assert (arow['instance'],brow['instance'])==('13','14')
        assert (arow['damage'],brow['damage'])==('100','100')
        lo,hi,_=bounds(arow,brow,128 if seq<=2187 else 32)
        frame=lift=''
        if state['phase']=='settled':
            frame=lift=0.
            for id,index in [(9,i),(31,j)]:
                before,after=shapes[seq-1,id,index],shapes[seq,id,index]
                assert all(before[k]==after[k] for k in ('spin','velocity','nose','right','shape'))
                k,u=energy(before,mass(seq-1,id))
                kn,un=energy(after,mass(seq,id))
                frame+=kn-k
                lift+=un-u
        hit=solves[seq-1] if state['phase']=='wear' and seq in (2177,2182) else {}
        yield dict(seq=seq,tick=state['tick'],time=state['time'],phase=state['phase'],
            feature_a=f'9/{i}',feature_b=f'{b}/{j}',inner_m=lo,plane_m=hi,
            half_a=vec(arow['shape'][6:])[6],shift_frame_j=frame,shift_potential_j=lift,
            mass_9=mass(seq,9),mass_31='' if old else mass(seq,31),
            **{k:hit.get(k,'') for k in ('closing','push','loss')})


if __name__=='__main__':
    directory=OUT/'report'
    directory.mkdir(exist_ok=True)
    table(directory/'birth.csv',birth(OUT/'dry4'))
    table(directory/'series.csv',(r for arm in ('dry4','dry5') for r in long(OUT/arm)))
    table(directory/'work.csv',charges())
    table(directory/'early.csv',(r for arm in ['stock1','stock2','dry4','dry5'] for r in controls(arm)))
