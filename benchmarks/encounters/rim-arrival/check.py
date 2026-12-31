"""Replay the isolated signed-crossing proof and the measured contact ledger."""
import argparse
import csv
import gzip
import io
from pathlib import Path
from geometry import c, r, baseline, expected, first, separation, CUT, END, OFF, HERE

ROOT = HERE/'results'


def histories(directory):
    old = c.ROOT
    try:
        c.ROOT = ROOT
        data = c.rows(directory)
    finally:
        c.ROOT = old
    for v in data.values():
        v['proof'] = []
    path = directory/'proof.csv'
    raw = gzip.decompress((ROOT/'proof.csv.gz').read_bytes()) if directory==ROOT else path.read_bytes()
    for row in csv.DictReader(io.StringIO(raw.decode())):
        key = tuple(row.pop(k) for k in c.KEY)
        data[key]['proof'].append({k:v if k=='decision' else float(v) for k,v in row.items()})
    return data


def planes(p):
    d,u,v = c.xyz(p,'d'),c.xyz(p,'na'),c.mul(c.xyz(p,'nb'),-1)
    base = c.H*(1+c.dot(u,v))+c.R*c.norm(c.cross(u,v))
    return base-c.dot(d,v),base-c.dot(d,u)


def finite(p):
    # In the reverse control the deepest point can fall off the receiver.
    # Also test material on both caps 250 µm inward from that extremum.
    low,high = c.geometry(p)
    if high-low>1e-11:
        d,u,v = c.xyz(p,'d'),c.xyz(p,'na'),c.mul(c.xyz(p,'nb'),-1)
        for x,y in ((u,v),(v,u)):
            toward = c.cross(c.cross(x,y),x)
            arm = c.add(c.mul(x,c.H),c.mul(toward,(c.R-OFF)/c.norm(toward)))
            b = c.sub(arm,d)
            far = c.H-c.dot(b,y)
            low = max(low,min(far,2*c.H-far,c.R-c.norm(c.cross(b,y))))
    assert low<=high+1e-12
    return low,high


def crossing(key, records):
    name,owner,sign,_,_,_,mode,_ = key
    proof, = records['proof']
    t0 = CUT if mode=='split' else 0.
    assert proof['start']==t0 and proof['dt']==END-t0
    assert proof['checks']==7 and proof['lower_mps']>.624
    assert 0<proof['seed_s']<proof['dt']
    assert abs(proof['seed_depth']+separation(t0+proof['seed_s']))<1e-14
    lo,hi = (t0+proof[k] for k in ('lo_s','hi_s'))
    assert t0<lo<first()<hi<END and hi-lo<=2.001e-12
    # The initial relative velocity is zero. Include the recorded gap
    # rounding and a tidal acceleration bound in the ideal plane test.
    start = records['poses'][0]
    assert c.xyz(start,'va')==c.xyz(start,'vb')
    error = abs(start['dx']-2*c.H-100e-6)+.5e-5*hi**2
    assert separation(lo)>error and separation(hi)<-error
    assert proof['lo_m'] < 0 < proof['hi_m']
    for time,field in ((lo,'lo_m'),(hi,'hi_m')):
        assert abs(proof[field]+separation(time))<1e-14
    offset = {'center':0., 'toward':OFF, 'reverse':-OFF}[name]
    assert abs(start['dy']+float(sign)*offset)<1e-9 and start['dz']==0
    margin,normal,loss = expected(offset,start['iax'])
    assert abs(proof['margin_m']-margin)<1e-9
    assert proof['decision']==('inside' if margin>0 else 'outside')
    if name=='reverse':
        assert proof['margin_m']<0
        return
    assert proof['margin_m']>0 and proof['seed_depth']<0
    proposed,actual,row = records['points']
    assert [p['kind'] for p in records['points']]==['proposed','actual','solved']
    assert proposed['at']==actual['at']==row['at']==hi
    assert proposed['toi']==actual['toi']==row['toi']==proof['hi_s']
    assert proposed['depth']==proof['hi_m'] and 0<=actual['depth']==row['depth']<1e-11
    assert c.xyz(actual,'n')==r.X and row['opening']<-.624
    before,after = [next(x for x in records['poses'] if x['phase']==k)
                    for k in ('before','transmitted')]
    assert before['time']==hi and before['events']==0.
    for prefix in ('n','a','b'):
        assert c.xyz(actual,prefix)==c.xyz(row,prefix)
        assert c.norm(c.sub(c.xyz(proposed,prefix),c.xyz(row,prefix)))<1e-8
    # Reconstruct actual material arms in the donor frame, reversing
    # both displacement and plane normal when body 1 supplies the rim.
    i,j = ('a','b') if owner=='0' else ('b','a')
    x = c.xyz(before,'n'+i)
    n = c.mul(c.xyz(before,'n'+j),-1.)
    assert n==c.mul(r.X,1 if i=='a' else -1)
    a,b = c.xyz(row,i),c.xyz(row,j)
    assert abs(c.dot(a,x)-c.H)<1e-13 and abs(c.norm(c.cross(a,x))-c.R)<1e-13
    assert abs(c.H+c.dot(b,n)-row['depth'])<1e-14
    assert abs(c.R-c.norm(c.cross(b,n))-proof['margin_m'])<1e-9
    assert abs(planes(before)[int(owner)]-row['depth'])<1e-14
    assert c.norm(c.sub(c.sub(c.xyz(row,'a'),c.xyz(row,'b')),c.xyz(before,'d')))<1e-13
    assert abs(row['jx']-normal)<1e-6 and abs(row['loss']-loss)<1e-6
    return before,after,row


def balance(before,after,row,sign):
    j = c.xyz(row,'j')
    ratio = (1.,.45*sign,0.)
    assert c.norm(c.sub(j,c.mul(ratio,j[0])))<1e-9
    inverse = 2/c.MASS
    for side,direction in zip('ab',(-1.,1.)):
        arm = c.xyz(row,side)
        # All motion is in XY. Include friction in the normal response.
        assert arm[2]==0. and before['i'+side+'x']==before['i'+side+'z']
        inverse -= arm[1]*c.cross(arm,ratio)[2]/before['i'+side+'z']
        change = c.sub(c.xyz(after,'l'+side),c.xyz(before,'l'+side))
        assert c.norm(c.sub(change,c.mul(c.cross(arm,j),direction)))<1e-9
    u,v = r.relative(before,row),r.relative(after,row)
    assert j[1]*u[1]<0 and j[1]*v[1]<0 and abs(v[0])<1e-8
    assert abs(-u[0]/inverse-j[0])<1e-8
    assert abs(-.5*c.dot(j,c.add(u,v))-row['loss'])<1e-8
    return v[0]


def inspect(key,records):
    name,owner,sign,speed,gap,end,mode,arm = key
    target = name in ('center','toward') and arm=='arrival'
    poses,work,points = (records[n] for n in ('poses','work','points'))
    assert sorted(p['seq'] for group in records.values() for p in group)==list(
        range(sum(map(len, records.values()))))
    assert poses[0]['phase']=='start' and poses[0]['time']==0.
    assert abs(poses[0]['dx']-2*c.H-float(gap))<1e-14
    assert all(p['limited']=='false' and p['retries']==p['coupled']==0 for p in work)
    times=([CUT] if mode=='split' else [])+[END,c.TICK]
    assert [p['time'] for p in work]==times==[p['time'] for p in poses if p['phase']=='publish']
    assert poses[-1]['time']==float(end)==c.TICK
    pushes,rows,residual = c.ledger(poses,points)
    arcs = []
    for p,q in zip(poses,poses[1:]):
        if q['time']>p['time']:
            assert q['phase']=='commit'
            arcs.append(r.limits(p,q))
        if q['phase']=='publish':
            assert p['phase'] in ('commit','after') and c.unlabelled(p)==c.unlabelled(q)
    assert len(arcs)==len(records['casts'])-(name=='incoming')
    assert sum(w['starts'] for w in work)==poses[-1]['events']<=1
    previous=-1.
    for w in work:
        assert w['first_push']==min((t for t in pushes if previous<t<=w['time']),default=-1.)
        previous=w['time']
    low=max(finite(p)[0] for p in poses if p['phase']=='commit')
    bound=max(map(min,arcs))
    published=[finite(p) for p in poses if p['phase']=='publish']
    assert low<=bound and (low>c.LIMIT or bound<=c.LIMIT)
    assert (max(x for x,y in published)>c.POSE)==(max(y for x,y in published)>c.POSE)
    at250=next(p for p in poses if p['phase']=='publish' and p['time']==END)
    summary = dict(first_push=pushes[0] if pushes else -1., pushes=len(pushes),
                   starts=poses[-1]['events'],jx=c.vecsum(rows,'j')[0],loss_J=sum(x['loss'] for x in rows),
                   pre_m=low,upper_m=bound,plane_m=max(map(max,arcs)),
                   at250_low_m=finite(at250)[0],at250_high_m=finite(at250)[1],
                   publish_m=max(y for x,y in published),tick_delta_m=published[-1][1]-c.POSE,
                   trials=work[-2]['trials'],casts=work[-2]['casts'],
                   **dict(zip(c.METRICS[-5:],residual)))
    if target:
        before,after,row = crossing(key,records)
        summary['post_mps']=balance(before,after,row,float(sign))
        assert pushes==[row['at']] and residual[-1]==0 and len(rows)==1
        assert len(arcs)==len(times)+1
        assert bound<=c.LIMIT and summary['plane_m']<=c.LIMIT
        assert summary['publish_m']==0 and max(max(planes(p)) for p in poses if p['phase']=='publish')<=c.POSE
        assert all(p['event_time']==row['at'] and p['loss']==row['loss']
                   and c.xyz(p,'j')==c.xyz(row,'j') for p in (at250,poses[-1]))
        assert work[-2]['starts']==1 and work[-2]['trials']==2 and work[-2]['casts']==4
        assert all(w['casts']==w['trials']==1 for w in work if w['time']!=END)
        hits=[p for p in records['casts'] if p['kind']!='clear']
        assert len(hits)==1 and hits[0]['start']+hits[0]['toi']==row['at']
    elif name=='reverse' and arm=='arrival':
        crossing(key,records)
    else:
        assert not records['proof']
    return summary


def audit(table):
    assert len(table)==84
    results = {key:inspect(key,records) for key,records in table.items()}
    active,controls,delta = [],[],[]
    for key,stats in results.items():
        name,owner,sign,speed,gap,end,mode,arm = key
        if arm=='stock':
            if mode=='split':
                before=next(p for p in table[key]['poses'] if p['phase']=='before')
                assert min(planes(before))<0  # at least one face still separates
            continue
        stock=key[:-1]+('stock',)
        if name not in ('center','toward'):
            controls.append(key)
            # Same physical history and work, including known misses. Only the
            # signed proof log and a single charged seed on reverse may differ.
            for field in ('poses','points','casts','work'):
                def comparable(row):
                    return {k:v for k,v in row.items() if k not in ('seq','casts')}
                assert list(map(comparable,table[key][field]))==list(map(comparable,table[stock][field]))
            for a,b in zip(table[key]['work'],table[stock]['work'],strict=True):
                assert a['casts']==b['casts']+int(name=='reverse' and a['time']==END)
            continue
        active.append(key)
        reference=results[(name,'0','1')+key[3:]]
        for field in ('first_push','jx','loss_J','upper_m','plane_m'):
            assert abs(stats[field]-reference[field])<1e-9
        assert results[stock]['casts']==(3 if mode=='split' else 1)
        if mode=='split':
            direct=key[:6]+('direct',arm)
            for field,eps in [('first_push',1e-16),('jx',1e-11),('loss_J',1e-11)]:
                assert abs(stats[field]-results[direct][field])<eps
            delta.append(r.end_delta(table[direct]['poses'][-1],table[key]['poses'][-1]))
    assert len(active)==16 and len(controls)==26 and len(delta)==8
    assert sum(len(table[k]['casts']) for k in active)==56
    changes=list(map(max,zip(*delta)))
    assert max(changes)<1e-12
    print('84 histories | 16 selected | 56 arcs | 26 preserved controls')
    print('split maxima m m/s rad/s', *changes)
    for field in ('first_push','pre_m','upper_m','plane_m','publish_m','post_mps',*c.METRICS[-5:]):
        values=[results[k][field] for k in active]
        print(field,min(values),max(values))
    for group in (active,controls):
        stock=[k[:-1]+('stock',) for k in group]
        for keys in (stock,group):
            interval=sum(results[k]['pre_m']>c.LIMIT for k in keys)
            pose=sum(results[k]['publish_m']>c.POSE for k in keys)
            print('selected' if group is active else 'controls',keys[0][7],
                  'interval and strict pose misses',interval,pose)
    return results


if __name__=='__main__':
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--raw',type=Path)
    args=parser.parse_args()
    baseline()
    if args.raw:
        for stream in (*c.FILES,'proof'):
            source=gzip.decompress((ROOT/(stream+'.csv.gz')).read_bytes())
            for n in (1,4):
                assert source==(args.raw/f'workers-{n}'/(stream+'.csv')).read_bytes()
    assert r.summary(audit(histories(ROOT)))==(ROOT/'summary.csv').read_text()
    print('arrival evidence verified')
